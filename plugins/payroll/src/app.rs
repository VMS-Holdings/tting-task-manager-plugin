//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::book::{self, Book};
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s};
use crate::say::Say;
use crate::text::Texts;
use crate::{contract, day, db, draft, export, hours, hr, item, ledger, reader, review, roster, sample, slip, state, tools};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::thread;

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    /// The plugin's own folder. Files for the person to save go in its `tmp/`.
    pub data: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
}

/// Work that goes on after its call was answered.
struct Job {
    token: String,
    /// It stopped with this locale key.
    failed: Option<String>,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    /// By what it does and for which month: `read:2026-12`.
    jobs: Mutex<HashMap<String, Job>>,
    me: Weak<App>,
}

/// What only reads.
const READS: [&str; 21] = [
    "state", "rev", "basis", "compare", "people", "setup", "estimate", "trial", "ledger.preview", "ledger.reopen_check", "staff.delete_check", "sample.clear_check", "roster.read", "slip", "slip.text", "export", "read.stop",
    "review.stop", "hr.read", "hours.read", "glance",
];
/// What asks the model and goes on by itself.
const JOBS: [&str; 2] = ["read", "review"];
/// What changes the storage, each in one transaction. `trial` can run any of them without keeping it.
const CHANGES: [&str; 30] = [
    "ledger.new", "ledger.save", "ledger.close", "ledger.reopen", "ledger.delete", "record.set", "amount.set", "issue.see", "draft.row", "draft.columns", "draft.apply", "draft.clear", "undo", "review.save", "staff.save", "staff.delete",
    "terms.save", "terms.delete", "roster.apply", "item.save", "item.delete", "item.order", "rate.save", "rate.delete", "settings.save", "sample.load", "sample.clear", "hr.take", "hours.take", "hours.match",
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new_cyclic(|me| App { host, env: Mutex::default(), jobs: Mutex::default(), me: me.clone() })
    }

    /// For the MCP server: the same data, no app to ask. The app's language and settings were kept when it last ran.
    pub fn alone(data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let path = db::db_path(&data, None);
        let kept = |key: &str| db::open(&path).ok().and_then(|c| db::setting(&c, key).ok()).unwrap_or(Value::Null);
        let lang = kept("lang").as_str().map(String::from).or_else(|| crate::app_env("LANG")).unwrap_or_else(|| "en".into());
        let config = kept("config");
        *lock(&app.env) = Env { db: path, data, lang, config, texts: Texts::load(dir) };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let data = std::env::temp_dir().join(format!("payroll-{}", day::batch()));
        let db = data.join("test.sqlite");
        *lock(&app.env) = Env { db, data, lang: lang.into(), config: json!({}), texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))) };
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

    pub fn say(&self) -> Say {
        let e = lock(&self.env);
        Say { texts: e.texts.clone(), lang: e.lang.clone() }
    }

    // ---------- jobs ----------

    /// Runs `work` on its own thread. False: the same is running already.
    pub fn start(&self, what: &str, month: &str, work: impl FnOnce(&App, &str) -> Result<(), String> + Send + 'static) -> bool {
        let key = format!("{what}:{month}");
        let token = day::batch();
        {
            let mut jobs = lock(&self.jobs);
            if jobs.get(&key).is_some_and(|j| j.failed.is_none()) {
                return false;
            }
            jobs.insert(key.clone(), Job { token: token.clone(), failed: None });
        }
        let Some(app) = self.me.upgrade() else { return false };
        thread::spawn(move || {
            let run = std::panic::AssertUnwindSafe(|| work(&app, &token));
            let result = std::panic::catch_unwind(run).unwrap_or_else(|_| Err("error.failed".into()));
            {
                let mut jobs = lock(&app.jobs);
                if jobs.get(&key).is_some_and(|j| j.token == token) {
                    match result {
                        Ok(()) => drop(jobs.remove(&key)),
                        Err(e) => drop(jobs.insert(key, Job { token, failed: Some(e) })),
                    }
                }
            }
            // The screen looks at the count of changes.
            if let Ok(c) = app.db() {
                let _ = db::bump(&c);
            }
        });
        true
    }

    /// The person has not stopped it: what it found may still be kept.
    pub fn wanted(&self, what: &str, month: &str, token: &str) -> bool {
        lock(&self.jobs).get(&format!("{what}:{month}")).is_some_and(|j| j.token == token && j.failed.is_none())
    }

    pub fn stop(&self, what: &str, month: &str) -> Rpc {
        lock(&self.jobs).remove(&format!("{what}:{month}"));
        db::bump(&self.db()?)?;
        Ok(json!({ "ok": true }))
    }

    /// Once a change is saved. An answer still on its way for a ledger that is gone would go into one made anew for that month.
    pub fn after(&self, change: &str) {
        if !["ledger.delete", "sample.clear"].contains(&change) {
            return;
        }
        if let Ok(c) = self.db() {
            lock(&self.jobs).retain(|key, _| key.split_once(':').is_some_and(|(_, month)| !matches!(ledger::find(&c, month), Ok(None))));
        }
    }

    /// Null, `{ busy: true }` or `{ error }`.
    pub fn job(&self, what: &str, month: Option<&str>) -> Value {
        match lock(&self.jobs).get(&format!("{what}:{}", month.unwrap_or_default())) {
            None => Value::Null,
            Some(Job { failed: None, .. }) => json!({ "busy": true }),
            Some(Job { failed: Some(e), .. }) => json!({ "busy": false, "error": e }),
        }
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
            e.data = data;
            e.lang = h["lang"].as_str().unwrap_or("en").into();
            e.config = h["config"].clone();
            e.texts = Texts::load(&h["dir"].as_str().map_or_else(crate::plugin_dir, PathBuf::from));
        }
        self.keep();
        let mut told = contract::all();
        told["methods"] = json!([&READS[..], &JOBS, &CHANGES, &contract::GIVES].concat());
        (told["tick"], told["page"], told["events"]) = (json!(false), json!(false), json!(false));
        Ok(told)
    }

    /// One change inside the transaction of the caller. The screen, the tools and `trial` all come through here.
    pub fn change(&self, c: &Connection, name: &str, v: &Value) -> Rpc {
        let month = s(v, "month");
        let id = |k: &str| v[k].as_i64().unwrap_or(0);
        match name {
            "ledger.new" => ledger::create(c, v, false),
            "ledger.save" => ledger::save(c, v),
            "ledger.close" => ledger::close(c, v),
            "ledger.reopen" => ledger::reopen(c, &month),
            "ledger.delete" => ledger::delete(c, &month),
            "record.set" => ledger::set_record(c, v),
            "amount.set" => ledger::set_amount(c, v),
            "issue.see" => ledger::see(c, v),
            "draft.row" => draft::row(c, v),
            "draft.columns" => draft::columns(c, v, &self.say()),
            "draft.apply" => draft::apply(c, v),
            "draft.clear" => draft::clear(c, v),
            "undo" => draft::undo(c, &month),
            "review.save" => review::save(c, v),
            "staff.save" => book::save_staff(c, v, false),
            "staff.delete" => book::delete_staff(c, id("id")),
            "terms.save" => book::save_terms(c, id("staff"), v),
            "terms.delete" => book::delete_terms(c, id("staff"), &s(v, "since")),
            "roster.apply" => roster::apply(c, v, &self.say()),
            "item.save" => item::save(c, v, &self.say()),
            "item.delete" => item::delete(c, id("id")),
            "item.order" => item::order(c, v),
            "rate.save" => item::save_rate(c, v),
            "rate.delete" => if v["all"] == true { item::reset_rates(c) } else { item::delete_rate(c, &s(v, "since")) },
            "settings.save" => book::save_settings(c, v),
            "sample.load" => sample::load(c, &self.say(), day::today()),
            "sample.clear" => sample::clear(c),
            "hr.take" => hr::take(c, v),
            "hours.take" => hours::take(c, v, &self.say()),
            "hours.match" => hours::matched(c, &s(v, "id"), &s(v, "name"), id("staff")),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
        }
    }

    /// What `args.method` with `args.args` would do to the ledgers that are open. Nothing is kept.
    pub fn trial(&self, v: &Value) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let sheets = |c: &Connection| -> Out<Vec<crate::calc::Sheet>> {
            let book = Book::load(c)?;
            ledger::open_months(c)?.iter().map(|m| ledger::sheet(c, &book, &ledger::get(c, m)?)).collect()
        };
        let was = sheets(&tx)?;
        let result = self.change(&tx, &s(v, "method"), &v["args"])?;
        let now = sheets(&tx)?;
        let months: Vec<Value> = now
            .iter()
            .filter_map(|n| {
                let w = was.iter().find(|w| w.month == n.month)?;
                let lines = ledger::moved(w, n);
                (!lines.is_empty()).then(|| json!({ "month": n.month, "from": w.totals().net, "to": n.totals().net, "lines": lines }))
            })
            .collect();
        Ok(json!({ "result": result, "months": months }))
    }

    pub fn call(&self, name: &str, v: &Value) -> Rpc {
        let month = s(v, "month");
        if CHANGES.contains(&name) {
            let mut c = self.db()?;
            let tx = c.transaction()?;
            let out = self.change(&tx, name, v)?;
            tx.commit()?;
            self.after(name);
            return Ok(out);
        }
        match name {
            "state" => state::state(self, v),
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)? })),
            "people" => state::people(self),
            "setup" => state::setup(self),
            "trial" => self.trial(v),
            "read" => reader::read(self, v),
            "hr.read" => hr::read(self),
            "hours.read" => hours::read(self, v),
            "glance" => state::glance(self),
            _ if contract::GIVES.contains(&name) => tools::call(self, name, v, None, false),
            "read.stop" => self.stop("read", &month),
            "review" => review::write(self, &month),
            "review.stop" => self.stop("review", &month),
            "export" => export::write(self, v),
            _ => {
                let c = self.db()?;
                let (book, say) = (Book::load(&c)?, self.say());
                match name {
                    "basis" => state::basis(&c, &book, v, &say),
                    "compare" => state::compare(&c, &book, &month, &say),
                    "estimate" => book::estimate(&book, v, &day::month_of(day::today()).max(item::FIRST_MONTH.into()), &say),
                    "ledger.preview" => ledger::preview(&c, v),
                    "ledger.reopen_check" => ledger::reopen_preview(&c, &month),
                    "staff.delete_check" => book::delete_check(&c, v["id"].as_i64().unwrap_or(0)),
                    "sample.clear_check" => sample::clear_check(&c),
                    "roster.read" => roster::read(&c, &book, v, &say),
                    "slip" => slip::view(&c, &book, &month, v["staff"].as_i64().unwrap_or(0), &say),
                    "slip.text" => slip::text(&c, &book, &month, v["staff"].as_i64().unwrap_or(0), &say),
                    _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
                }
            }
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
