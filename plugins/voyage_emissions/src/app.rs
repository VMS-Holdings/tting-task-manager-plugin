//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::checks::Check;
use crate::host::Host;
use crate::ports::{self, Port};
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s, user};
use crate::text::Texts;
use crate::{annual, contract, csv, db, edit, export, mail, paper, reader, sample, store, time, tools, view};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

/// Reports given at a time.
pub const PAGE: usize = 200;

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    /// Files opened to be read in, the latest last.
    pub files: Mutex<Vec<Arc<csv::File>>>,
}

pub const METHODS: &[&str] = &[
    "boot", "rev", "overview", "ship", "voyages", "voyage", "reports", "report", "report.blank", "report.preview", "report.save", "report.delete", "range.count", "range.delete", "voyage.save",
    "ports", "port.ask", "ship.save", "ship.count", "ship.delete", "year.save", "offhire.save", "offhire.delete", "party.save", "party.delete", "fuels", "fuel.save", "fuel.delete",
    "checks", "check.confirm", "check.fix", "mail", "read", "rows.save", "csv.open", "csv.ask", "csv.preview", "csv.save",
    "statements", "statement", "statement.preview", "statement.create", "statement.set", "statement.renew", "statement.explain", "statement.summary", "statement.delete",
    "annual", "export", "undo", "sample.load", "sample.clear",
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App { host, env: Mutex::default(), files: Mutex::default() })
    }

    /// For the MCP server: the same data, no app to ask. The app's language and settings were kept when it last ran.
    pub fn alone(data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let path = db::db_path(&data, None);
        let kept = |key: &str| db::open(&path).ok().and_then(|c| db::setting(&c, key).ok()).unwrap_or(Value::Null);
        let lang = kept("lang").as_str().map(String::from).or_else(|| crate::app_env("LANG")).unwrap_or_else(|| "en".into());
        let config = kept("config");
        *lock(&app.env) = Env { db: path, lang, config, texts: Texts::load(dir) };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let db = std::env::temp_dir().join(format!("voyage_emissions-{}", store::batch())).join("test.sqlite");
        *lock(&app.env) = Env { db, lang: lang.into(), config: json!({}), texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))) };
        app
    }

    pub fn env(&self) -> Env {
        lock(&self.env).clone()
    }

    pub fn db(&self) -> Out<Connection> {
        let path = lock(&self.env).db.clone();
        Ok(db::open(&path)?)
    }

    pub fn model(&self) -> String {
        lock(&self.env).config["model"].as_str().unwrap_or("auto").to_string()
    }

    fn keep(&self) {
        let e = self.env();
        if let Ok(c) = self.db() {
            let _ = db::put_setting(&c, "lang", &json!(e.lang));
            let _ = db::put_setting(&c, "config", &e.config);
        }
    }

    fn activate(&self, h: &Value) -> Rpc {
        {
            let mut e = lock(&self.env);
            let data = PathBuf::from(h["data_dir"].as_str().ok_or(Fault(-32602, "host.data_dir is required".into()))?);
            e.db = db::db_path(&data, h["db_path"].as_str());
            e.lang = h["lang"].as_str().unwrap_or("en").into();
            e.config = h["config"].clone();
            e.texts = Texts::load(&h["dir"].as_str().map_or_else(crate::plugin_dir, PathBuf::from));
        }
        self.keep();
        let mut told = contract::all();
        (told["methods"], told["tick"], told["page"], told["events"]) = (json!(METHODS), json!(false), json!(false), json!(false));
        Ok(told)
    }

    /// One change in one transaction.
    fn write(&self, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    fn boot(&self) -> Rpc {
        let c = self.db()?;
        let ships = store::ships(&c)?;
        let (years, last) = view::years(&c)?;
        let mut left = 0;
        for s in &ships {
            left += view::look(&c, s.id)?.checks.len();
        }
        Ok(json!({ "rev": db::rev(&c)?, "now": time::now(), "years": years, "year": last, "checks": left, "sample": ships.iter().any(|s| s.sample), "ships": ships.iter().map(store::Ship::json).collect::<Vec<_>>(),
            "fuels": store::fuels(&c)?.iter().map(crate::model::Fuel::json).collect::<Vec<_>>(), "settings": self.prices(), "statements": db::count(&c, "SELECT count(*) FROM statements", [])? }))
    }

    /// The person's company and allowance prices from the app's settings. A price that is not a number is not given.
    pub fn prices(&self) -> Value {
        let e = self.env();
        let price = |k: &str| e.config[k].as_f64().or_else(|| e.config[k].as_str().and_then(|s| s.trim().replace(',', ".").parse().ok())).filter(|p: &f64| *p > 0.0 && p.is_finite());
        json!({ "company": s(&e.config, "company"), "eua": price("eua_price"), "uka": price("uka_price") })
    }

    fn reports(&self, a: &Value) -> Rpc {
        let c = self.db()?;
        let (mut rows, mut last) = (vec![], vec![]);
        for ship in store::ships(&c)? {
            let list = store::reports(&c, ship.id)?;
            last.push(json!({ "ship": ship.id, "name": ship.name, "at": list.last().map(|r| r.at), "n": list.len() }));
            if a["ship"].as_i64().is_none_or(|id| id == ship.id) {
                rows.extend(list.into_iter().filter(|r| a["year"].as_i64().is_none_or(|y| time::year(r.at) == y)));
            }
        }
        rows.sort_by_key(|r| (-r.at, r.ship));
        let skip = a["offset"].as_u64().unwrap_or(0) as usize;
        Ok(json!({ "total": rows.len(), "last": last, "rows": rows.iter().skip(skip).take(PAGE).map(store::Report::json).collect::<Vec<_>>() }))
    }

    fn checks(&self, a: &Value) -> Rpc {
        let c = self.db()?;
        let mut out = vec![];
        for ship in store::ships(&c)?.into_iter().filter(|s| a["ship"].as_i64().is_none_or(|id| id == s.id)) {
            let l = view::look(&c, ship.id)?;
            if l.checks.is_empty() {
                continue;
            }
            let name = |p: &Option<Port>| p.as_ref().map(|p| p.name.clone());
            let item = |k: &Check| {
                let mut v = k.json();
                v["event"] = json!(l.book.reports.iter().find(|r| r.id == k.report).map(|r| &r.kind));
                let voyage = l.book.voyages.iter().find(|x| x.id == k.voyage);
                v["from_name"] = json!(voyage.and_then(|x| name(&x.from)));
                v["to_name"] = json!(voyage.and_then(|x| name(&x.to)));
                v
            };
            out.push(json!({ "ship": ship.id, "name": ship.name, "items": l.checks.iter().map(item).collect::<Vec<_>>() }));
        }
        Ok(json!({ "ships": out }))
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        let id = args["id"].as_i64().unwrap_or(0);
        match name {
            "boot" => self.boot(),
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)? })),
            "overview" => view::overview(&self.db()?, args["year"].as_i64().unwrap_or_else(|| time::year(time::now()))),
            "ship" => view::ship(&self.db()?, args["ship"].as_i64().unwrap_or(0), args["year"].as_i64().unwrap_or_else(|| time::year(time::now()))),
            "voyages" => view::voyages(&self.db()?, args),
            "voyage" => view::voyage(&self.db()?, &s(args, "id")),
            "reports" => self.reports(args),
            "report" => store::report(&self.db()?, args["id"].as_i64().unwrap_or(0))?.map(|r| r.json()).ok_or_else(|| user("error.no_report")),
            "checks" => self.checks(args),
            "fuels" => Ok(json!({ "fuels": store::fuels(&self.db()?)?.iter().map(crate::model::Fuel::json).collect::<Vec<_>>() })),
            "ports" => Ok(json!({ "ports": ports::search(&s(args, "q"), 8) })),
            "undo" => self.write(|c| Ok(json!({ "ok": store::undo(c, &s(args, "undo"))? }))),
            "sample.load" => self.write(|c| Ok(json!({ "added": sample::load(c, time::now())? }))),
            "sample.clear" => self.write(|c| Ok(json!({ "undo": sample::clear(c)? }))),
            "report.blank" => edit::blank(&self.db()?, args["ship"].as_i64().unwrap_or(0)),
            "report.preview" => edit::preview(&self.db()?, args),
            "report.save" => self.write(|c| edit::report_save(c, args, "form")),
            "report.delete" => self.write(|c| edit::report_delete(c, id)),
            "range.count" => Ok(json!({ "n": edit::range(&self.db()?, args)?.len() })),
            "range.delete" => self.write(|c| edit::reports_delete(c, &edit::range(c, args)?.iter().map(|r| r.id).collect::<Vec<_>>())),
            "voyage.save" => self.write(|c| edit::voyage_save(c, args)),
            "ship.save" => self.write(|c| edit::ship_save(c, args)),
            "ship.count" => edit::ship_count(&self.db()?, id),
            "ship.delete" => self.write(|c| edit::ship_delete(c, id)),
            "year.save" => self.write(|c| edit::year_save(c, args)),
            "offhire.save" => self.write(|c| edit::offhire_save(c, args)),
            "offhire.delete" => self.write(|c| edit::offhire_delete(c, id)),
            "party.save" => self.write(|c| edit::party_save(c, args)),
            "party.delete" => self.write(|c| edit::party_delete(c, id)),
            "fuel.save" => self.write(|c| edit::fuel_save(c, args)),
            "fuel.delete" => self.write(|c| edit::fuel_delete(c, &s(args, "id"))),
            "check.confirm" => self.write(|c| edit::check_confirm(c, args)),
            "check.fix" => self.write(|c| edit::check_fix(c, &s(args, "key"))),
            "read" => reader::read(self, args),
            "rows.save" => self.write(|c| edit::rows_save(c, args, "text")),
            "csv.open" => csv::open(self, args),
            "csv.ask" => csv::ask(self, args),
            "csv.preview" => csv::preview(self, args),
            "csv.save" => self.write(|c| csv::save(self, c, args)),
            "statements" => paper::rows(self, &self.db()?, args),
            "statement" => paper::one(self, &self.db()?, id),
            "statement.preview" => paper::preview(self, &self.db()?, args),
            "statement.create" => self.write(|c| paper::create(self, c, args)),
            "statement.set" => self.write(|c| paper::set(self, c, args)),
            "statement.renew" => self.write(|c| paper::renew(self, c, id)),
            "statement.explain" => paper::explain(self, id),
            "statement.summary" => paper::summary(self, &self.db()?, id),
            "statement.delete" => self.write(|c| paper::delete(c, id)),
            "annual" => annual::show(self, &self.db()?, args),
            "export" => export::export(self, args),
            "mail" => mail::write(self, args),
            "port.ask" => reader::ask_port(self, args),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
        }
    }

    pub fn handle(&self, method: &str, p: &Value) -> Rpc {
        match method {
            "activate" => self.activate(&p["host"]),
            "call" => self.call(p["method"].as_str().unwrap_or_default(), &p["args"]),
            "tool" => tools::call(self, p["name"].as_str().unwrap_or_default(), &p["args"], p.get("stamp"), false),
            "tool_card" => tools::card(self, p["name"].as_str().unwrap_or_default(), &p["args"], p["lang"].as_str().unwrap_or("en")),
            "config_changed" => {
                lock(&self.env).config = p["config"].clone();
                self.keep();
                Ok(Value::Null)
            }
            "lang_changed" => {
                lock(&self.env).lang = p["lang"].as_str().unwrap_or("en").into();
                self.keep();
                Ok(Value::Null)
            }
            "tick" | "page" => Ok(Value::Null),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {method}"))),
        }
    }
}

fn response(id: Value, result: Rpc) -> Value {
    match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(Fault(code, message)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
    }
}

/// Each request runs on its own thread, so a slow answer of the model does not hold up the screen.
pub fn serve() {
    let app = App::new(Host::new(true));
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(method) = msg["method"].as_str().map(str::to_string) else {
            app.host.deliver(msg);
            continue;
        };
        if method == "dispose" {
            if let Some(id) = msg.get("id") {
                app.host.send(&response(id.clone(), Ok(Value::Null)));
            }
            break;
        }
        let app = app.clone();
        thread::spawn(move || {
            let run = std::panic::AssertUnwindSafe(|| app.handle(&method, &msg["params"]));
            let result = std::panic::catch_unwind(run).unwrap_or_else(|_| Err(Fault(USER_ERROR, "error.failed".into())));
            if let Some(id) = msg.get("id") {
                app.host.send(&response(id.clone(), result));
            }
        });
    }
}
