//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock};
use crate::text::Texts;
use crate::time::{self, Now};
use crate::{cause, contract, db, edit, export, job, reader, sample, tools, view};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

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
}

/// Everything the screen can ask for.
pub const METHODS: &[&str] = &[
    "boot", "rev", "undo", "sample.load", "sample.clear", "ship.save", "now", "sheet", "days.save", "days.revert", "days.clear", "days.fill", "note.save", "cause.save", "clock.start", "clock.stop", "clock.drop",
    "recent", "record", "record.save", "schedule", "schedule.check", "schedule.save", "team", "team.pick", "try", "try.read", "try.find", "try.safe", "log.read", "log.preview", "log.save", "violations", "causes.fill", "causes.save", "explain",
    "violations.save", "crew", "crew.save", "crew.delete", "assignment.save", "assignment.delete", "rules", "rule.check", "rule.save", "rule.delete", "rule.apply",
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
        *lock(&app.env) = Env { db: path, lang, config, texts: Texts::load(dir) };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let db = std::env::temp_dir().join(format!("rest_hours-{}", batch())).join("test.sqlite");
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

    pub fn now(&self) -> Now {
        time::now()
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
    pub fn write(&self, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        let read = |f: fn(&Connection, &Value) -> Rpc| f(&self.db()?, args);
        let write = |f: fn(&Connection, &Value) -> Rpc| self.write(|c| f(c, args));
        match name {
            "boot" => view::boot(&self.db()?),
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)? })),
            "now" => view::now(&self.db()?),
            "sheet" => read(view::sheet),
            "recent" => read(view::recent),
            "record" => view::record(self, &self.db()?, args),
            "schedule" => read(view::schedule),
            "schedule.check" => read(edit::schedule_check),
            "team" => read(view::team),
            "try" => read(view::try_hours),
            "violations" => view::violations(self, &self.db()?, args),
            "crew" => read(view::crew),
            "rules" => view::rules(&self.db()?),
            "rule.check" => read(edit::rule_check),
            "days.fill" if args["preview"] == true => read(edit::fill),
            "rule.apply" if args["preview"] == true => edit::rule_apply(self, &self.db()?, args),

            "undo" => write(edit::undo),
            "sample.load" => self.write(|c| sample::load(self, c)),
            "sample.clear" => self.write(sample::clear),
            "ship.save" => write(edit::ship),
            "days.save" => write(edit::days_save),
            "days.revert" => write(edit::revert),
            "days.clear" => write(edit::clear),
            "days.fill" => write(edit::fill),
            "note.save" => write(edit::note),
            "cause.save" => write(edit::cause),
            "clock.start" => write(edit::clock_start),
            "clock.stop" => write(edit::clock_stop),
            "clock.drop" => write(edit::clock_drop),
            "schedule.save" => write(edit::schedule_save),
            "team.pick" => write(edit::team_pick),
            "crew.save" => self.write(|c| edit::crew_save(self, c, args)),
            "crew.delete" => write(edit::crew_delete),
            "assignment.save" => self.write(|c| edit::assignment_save(self, c, args)),
            "assignment.delete" => write(edit::assignment_delete),
            "rule.save" => write(edit::rule_save),
            "rule.delete" => write(edit::rule_delete),
            "rule.apply" => self.write(|c| edit::rule_apply(self, c, args)),

            "record.save" => export::record(self, args),
            "violations.save" => export::violations(self, args),
            "try.read" => job::read(self, args),
            "try.find" => job::find(self, args),
            "try.safe" => job::safe(self, args),
            "log.read" => reader::read(self, args),
            "log.preview" => reader::preview(self, args),
            "log.save" => reader::save(self, args),
            "causes.fill" => cause::fill(self, args),
            "causes.save" => cause::save(self, args),
            "explain" => cause::explain(self, args),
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

/// Unlike any batch before, in this process or another.
pub fn batch() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!("{:x}-{:x}-{}", time::now().ms, std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed) + 1)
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
