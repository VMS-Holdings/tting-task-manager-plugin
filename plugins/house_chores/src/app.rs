//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::host::Host;
use crate::house::Desk;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock};
use crate::text::Texts;
use crate::time::day_of;
use crate::{db, done, edit, log, notices, reader, sample, schedule, tools};
use chrono::Local;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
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
    /// Stands still at this moment.
    #[cfg(test)]
    pub clock: Mutex<Option<i64>>,
}

pub const METHODS: &[&str] = &[
    "state",
    "rev",
    "day",
    "suggest",
    "records",
    "board",
    "waiting",
    "start",
    "view.set",
    "sample.load",
    "sample.clear",
    "member.add",
    "member.update",
    "member.delete",
    "member.points",
    "member.alarm",
    "room.add",
    "room.copy",
    "room.update",
    "room.delete",
    "task.add",
    "task.update",
    "task.delete",
    "done",
    "record.delete",
    "review",
    "plan.give",
    "plan.add",
    "plan.remove",
    "plan.restore",
    "plan.pin",
    "plan.remind",
    "plan.replan",
    "plan.text",
    "bulk.read",
    "bulk.add",
    "split.read",
    "split.apply",
    "split.undo",
    "tell.read",
    "tell.apply",
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App {
            host,
            env: Mutex::default(),
            #[cfg(test)]
            clock: Mutex::default(),
        })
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
        static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let db = std::env::temp_dir().join(format!("house_chores-{}-{}", std::process::id(), Local::now().timestamp_millis())).join(format!("{n}.sqlite"));
        *lock(&app.env) = Env { db, lang: lang.into(), config: json!({}), texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))) };
        app
    }

    pub fn now(&self) -> i64 {
        #[cfg(test)]
        if let Some(at) = *lock(&self.clock) {
            return at;
        }
        Local::now().timestamp_millis()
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
        let mut told = tools::contract();
        for (k, v) in [("methods", json!(METHODS)), ("tick", json!(true)), ("page", json!(false)), ("events", json!(false)), ("tools", json!(tools::list(false)))] {
            told[k] = v;
        }
        Ok(told)
    }

    /// One change in one transaction, on a plan that is up to date. `by`: who does it, else the one who uses the screen.
    pub fn write(&self, by: Option<i64>, work: impl FnOnce(&Desk) -> Rpc) -> Rpc {
        let (env, mut c) = (self.env(), self.db()?);
        let before = c.total_changes();
        let tx = c.transaction()?;
        let desk = Desk { c: &tx, env: &env, now: self.now(), by };
        schedule::catch_up(&desk)?;
        let out = work(&desk)?;
        if tx.total_changes() > before {
            db::bump(&tx)?;
        }
        tx.commit()?;
        Ok(out)
    }

    /// Reading comes after the plan is up to date: the day may have changed since the last look.
    pub fn read(&self, by: Option<i64>, work: impl FnOnce(&Desk) -> Rpc) -> Rpc {
        let (env, c) = (self.env(), self.db()?);
        let now = self.now();
        if schedule::behind(&c, day_of(now))? {
            self.write(None, |_| Ok(Value::Null))?;
        }
        work(&Desk { c: &c, env: &env, now, by })
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        match name {
            "suggest" => Ok(reader::suggested()),
            "rev" => self.read(None, |d| Ok(json!({ "rev": db::rev(d.c)?, "today": d.today().to_string() }))),
            "state" => self.read(None, |d| d.state()),
            "day" => self.read(None, |d| schedule::day(d, args)),
            "plan.text" => self.read(None, |d| schedule::text(d, args)),
            "records" => self.read(None, |d| log::records(d, args)),
            "board" => self.read(None, |d| log::board(d, args)),
            "waiting" => self.read(None, log::waiting),
            "bulk.read" | "split.read" | "tell.read" => {
                self.read(None, |_| Ok(Value::Null))?;
                reader::read(self, None, name, args)
            }
            _ if METHODS.contains(&name) => self.write(None, |d| change(d, name, args)),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
        }
    }

    fn tick(&self) -> Rpc {
        let told = self.write(None, |d| Ok(notices::due(d)?.into_iter().map(|(key, vars)| json!([key, vars])).collect()))?;
        for x in told.as_array().into_iter().flatten() {
            self.host.notify(x[0].as_str().unwrap_or_default(), x[1].clone());
        }
        Ok(Value::Null)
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
            "tick" => self.tick(),
            "page" => Ok(Value::Null),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {method}"))),
        }
    }
}

/// Every change the screen and the tools can make.
pub fn change(d: &Desk, name: &str, args: &Value) -> Rpc {
    match name {
        "sample.load" => sample::load(d),
        "sample.clear" => sample::clear(d),
        "done" | "review" | "record.delete" => done::change(d, name, args),
        "bulk.add" | "split.apply" | "split.undo" | "tell.apply" => reader::change(d, name, args),
        _ if name.starts_with("plan.") => schedule::change(d, name, args),
        _ => edit::change(d, name, args),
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
