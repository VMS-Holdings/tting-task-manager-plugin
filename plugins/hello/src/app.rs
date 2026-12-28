//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::greet::{self, NAME_MAX, TEXT_MAX};
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s, user};
use crate::text::Texts;
use crate::{db, reader, tools};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

/// Rows on the screen.
const SHOWN: usize = 200;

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

pub const METHODS: [&str; 9] = ["state", "rev", "read", "add", "delete", "restore", "undo", "sample.load", "sample.clear"];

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
        let db = std::env::temp_dir().join(format!("hello-{}", greet::batch())).join("test.sqlite");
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

    pub fn words(&self, name: &str) -> String {
        let e = self.env();
        greet::words(&e.config, &e.texts, &e.lang, name)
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
        Ok(json!({ "methods": METHODS, "tick": false, "page": false, "events": false, "tools": tools::list(false) }))
    }

    /// One change in one transaction.
    fn write(&self, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    fn state(&self) -> Rpc {
        let c = self.db()?;
        let rows: Vec<Value> = greet::list(&c, SHOWN)?.iter().map(greet::Greeting::json).collect();
        Ok(json!({ "rev": db::rev(&c)?, "count": greet::count(&c, false)?, "sample": greet::count(&c, true)?, "rows": rows }))
    }

    /// Saves every row or none.
    fn add(&self, args: &Value) -> Rpc {
        let rows: Vec<(String, String)> = args["rows"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|r| (greet::clip(&s(r, "name"), NAME_MAX), greet::clip(&s(r, "text"), TEXT_MAX)))
            .map(|(name, text)| if text.is_empty() { (name.clone(), self.words(&name)) } else { (name, text) })
            .collect();
        if rows.is_empty() {
            return Err(user("error.nothing"));
        }
        let batch = greet::batch();
        self.write(|c| Ok(json!({ "ids": greet::add(c, &rows, &batch, false)?, "batch": batch })))
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        match name {
            "state" => self.state(),
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)? })),
            "read" => reader::read(self, args["text"].as_str().unwrap_or_default()),
            "add" => self.add(args),
            "delete" => self.write(|c| {
                let ids: Vec<i64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
                Ok(json!({ "removed": greet::delete(c, &ids)?.iter().map(greet::Greeting::json).collect::<Vec<_>>() }))
            }),
            "restore" => self.write(|c| Ok(json!({ "n": greet::restore(c, &args["removed"])? }))),
            "undo" => self.write(|c| Ok(json!({ "n": greet::undo(c, &s(args, "batch"))? }))),
            "sample.load" => {
                let e = self.env();
                self.write(|c| Ok(json!({ "added": greet::load_sample(c, &e.config, &e.texts, &e.lang)? })))
            }
            "sample.clear" => self.write(|c| Ok(json!({ "n": greet::clear_sample(c)? }))),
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
