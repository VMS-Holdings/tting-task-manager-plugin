//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::book::Base;
use crate::host::Host;
use crate::journal::{Pen, STOP};
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s, user};
use crate::text::Texts;
use crate::views::id;
use crate::{advise, dates, db, edit, export, journal, reader, sample, tools, views};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    /// The plugin's folder. Files for the person are made here, and the app copies them to Downloads.
    pub data: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
}

pub const METHODS: &[&str] = &[
    "state", "brief", "rev", "keep", "report", "cell", "budget", "changes", "change", "orders", "order", "spends", "preview", "vendor", "find",
    "budget.save", "spend.save", "spends.move", "order.save", "order.state", "change.save", "change.approve", "change.unapprove",
    "project.save", "fund.save", "account.save", "accounts.starter", "place", "delete", "undo", "currency", "sample.load", "sample.clear",
    "read", "save_many", "ask", "fill", "export.text", "export",
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App { host, env: Mutex::default() })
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
        let data = std::env::temp_dir().join(format!("project_budget-{}", crate::rpc::batch()));
        *lock(&app.env) = Env { db: data.join("test.sqlite"), data, lang: lang.into(), config: json!({}), texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))) };
        app
    }

    pub fn env(&self) -> Env {
        lock(&self.env).clone()
    }

    pub fn db(&self) -> Out<Connection> {
        let path = lock(&self.env).db.clone();
        let mut c = db::open(&path)?;
        if db::count(&c, "SELECT EXISTS (SELECT 1 FROM funds)", [])? == 0 {
            sample::begin(&mut c, &self.env())?;
        }
        Ok(c)
    }

    pub fn lang(&self) -> String {
        lock(&self.env).lang.clone()
    }

    pub fn model(&self) -> String {
        lock(&self.env).config["model"].as_str().unwrap_or("auto").to_string()
    }

    /// Off: nothing the person writes goes to the model.
    pub fn ai(&self) -> bool {
        lock(&self.env).config["ai"].as_bool().unwrap_or(true)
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
        let mut out = tools::contract();
        for (k, v) in [("methods", json!(METHODS)), ("tick", json!(false)), ("page", json!(false)), ("events", json!(false))] {
            out[k] = v;
        }
        Ok(out)
    }

    /// One transaction. Where the person has to decide first, the answer says what, and nothing is saved.
    pub fn tx(&self, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        match work(&tx) {
            Err(Fault(STOP, answer)) => serde_json::from_str(&answer).map_err(|_| user("error.failed")),
            out => {
                let out = out?;
                tx.commit()?;
                Ok(out)
            }
        }
    }

    /// One batch that can be taken back.
    pub fn write(&self, work: impl FnOnce(&Pen) -> Rpc) -> Rpc {
        self.tx(|c| journal::write(c, work))
    }

    pub fn call(&self, name: &str, a: &Value) -> Rpc {
        let row = || id(a, "id").ok_or_else(|| user("error.gone"));
        match name {
            "state" => views::state(&self.db()?, &self.lang(), self.ai(), a),
            "brief" => views::brief(&self.db()?, &self.lang()),
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)?, "today": dates::today() })),
            "keep" => {
                db::put_setting(&self.db()?, "ui", &a["ui"])?;
                Ok(json!({}))
            }
            "report" => views::report(&self.db()?, a),
            "cell" => views::cell(&self.db()?, a),
            "budget" => views::budget(&self.db()?, a),
            "changes" => views::change_list(&self.db()?, a),
            "change" => {
                let c = self.db()?;
                let h = views::change(&c, row()?)?.ok_or_else(|| user("error.gone"))?;
                views::detail(&c, &Base::load(&c)?, &h)
            }
            "orders" => views::order_list(&self.db()?, a),
            "order" => views::order_view(&self.db()?, row()?),
            "spends" => views::spend_list(&self.db()?, a),
            // Never committed: see `views::preview`.
            "preview" => views::preview(&*self.db()?.transaction()?, a),
            "vendor" => views::vendor(&self.db()?, a),
            "find" => views::find(&self.db()?, a),
            "budget.save" => self.write(|pen| edit::budget_save(pen, a)),
            "spend.save" => self.write(|pen| edit::spend_save(pen, a)),
            "spends.move" => self.write(|pen| edit::spends_move(pen, a)),
            "order.save" => self.write(|pen| edit::order_save(pen, a)),
            "order.state" => self.write(|pen| edit::order_state(pen, a)),
            "change.save" => self.write(|pen| edit::change_save(pen, a)),
            "change.approve" => self.write(|pen| edit::change_approve(pen, a)),
            "change.unapprove" => self.write(|pen| edit::change_unapprove(pen, a)),
            "project.save" => self.write(|pen| edit::project_save(pen, a)),
            "fund.save" => self.write(|pen| edit::fund_save(pen, a)),
            "account.save" => self.write(|pen| edit::account_save(pen, a)),
            "accounts.starter" => self.write(|pen| edit::starter(pen, &self.env())),
            "place" => self.write(|pen| edit::shift(pen, a)),
            "delete" => self.write(|pen| edit::delete(pen, a)),
            "undo" => self.tx(|c| journal::undo(c, &s(a, "batch"))),
            "currency" => self.tx(|c| edit::currency(c, a)),
            "sample.load" => self.write(|pen| sample::load(pen, &self.env(), &dates::today())),
            "sample.clear" => self.write(|pen| sample::clear(pen, a)),
            "save_many" => edit::save_many(self, a),
            "read" => reader::read(self, a),
            "ask" => advise::ask(self, a),
            "fill" => advise::fill(self, a),
            "export.text" => advise::story(self, a),
            "export" => export::make(self, a),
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
