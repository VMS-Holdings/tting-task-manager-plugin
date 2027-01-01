//! The running plugin: what every section can reach, and which section answers a call.
use crate::db;
use crate::host::Host;
use crate::look::{self, Seen, Snapshot};
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock};
use crate::text::Texts;
use crate::{app_env, history, tools};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, Once};
use std::thread;
use std::time::Duration;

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
    /// The last look, to compare the next one with.
    pub seen: Mutex<Option<Arc<Seen>>>,
    /// CPU times milliseconds, and milliseconds, since the past was last written.
    pub cpu: Mutex<(f64, f64)>,
    /// What the next row of the past compares with.
    pub minute: Mutex<Option<Snapshot>>,
    /// The app refused the last look for the past.
    pub refused: AtomicBool,
    recorder: Once,
}

pub const METHODS: [&str; 8] = ["base.meta", "processes.list", "processes.detail", "ports.list", "files.users", "history.line", "history.at", "history.last"];

impl App {
    fn with(host: Host, env: Env) -> Arc<Self> {
        Arc::new(App { host, env: Mutex::new(env), seen: Mutex::default(), cpu: Mutex::default(), minute: Mutex::default(), refused: AtomicBool::new(false), recorder: Once::new() })
    }

    /// For the MCP server: the same data, no app to ask.
    pub fn alone(data: &Path, dir: &Path) -> Arc<Self> {
        let lang = app_env("LANG").unwrap_or_else(|| "en".into());
        App::with(Host::new(false), Env { db: db::db_path(data, None, app_env), lang, config: Value::Null, texts: Texts::load(dir) })
    }

    /// Keeps the app's settings for the MCP server.
    fn share(&self) {
        if let Ok(c) = self.db() {
            let _ = db::put_setting(&c, "config", &self.env().config);
        }
    }

    /// Takes what the app kept. The MCP server does so at every call: the app can change it meanwhile.
    pub fn recall(&self) {
        let Ok(c) = self.db() else { return };
        lock(&self.env).config = db::setting(&c, "config").unwrap_or(Value::Null);
    }

    #[cfg(test)]
    pub fn test() -> Arc<Self> {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let db = std::env::temp_dir().join(format!("process-manager-{}-{n}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&db);
        App::with(Host::new(false), Env { db, lang: "ko".into(), config: Value::Null, texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))) })
    }

    pub fn env(&self) -> Env {
        lock(&self.env).clone()
    }

    pub fn db(&self) -> Out<Connection> {
        let path = lock(&self.env).db.clone();
        Ok(db::open(&path)?)
    }

    fn setting(&self, key: &str) -> Option<String> {
        lock(&self.env).config[key].as_str().map(str::to_string)
    }

    /// How many days of the past are kept. `None`: none.
    pub fn keep_days(&self) -> Option<i64> {
        match self.setting("history_days").as_deref() {
            Some("off") => None,
            Some(n) => Some(n.parse().unwrap_or(30)),
            None => Some(30),
        }
    }

    fn meta(&self) -> Rpc {
        let refresh: u64 = self.setting("refresh").and_then(|s| s.parse().ok()).unwrap_or(2);
        Ok(json!({ "refresh": refresh, "days": self.keep_days() }))
    }

    fn activate(self: &Arc<Self>, h: &Value) -> Rpc {
        {
            let mut e = lock(&self.env);
            let data = PathBuf::from(h["data_dir"].as_str().ok_or(Fault(-32602, "host.data_dir is required".into()))?);
            e.db = db::db_path(&data, h["db_path"].as_str(), app_env);
            e.lang = h["lang"].as_str().unwrap_or("en").into();
            e.config = h["config"].clone();
            e.texts = Texts::load(&h["dir"].as_str().map(PathBuf::from).unwrap_or_else(crate::plugin_dir));
        }
        self.share();
        self.recorder.call_once(|| history::soon(self.clone(), history::FIRST_READ));
        // No method ends a process: the screen asks the app for it (`process.end`), and the app lets a person allow what the assistant presses.
        Ok(json!({ "methods": METHODS, "tick": true, "page": false, "events": false, "tools": tools::list(false), "asks": [], "left_out": tools::left_out(), "data": tools::data() }))
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        match name {
            "base.meta" => self.meta(),
            "processes.list" => look::list(self),
            "processes.detail" => look::detail(self, args),
            "ports.list" => look::ports(self),
            "files.users" => look::file_users(self, args),
            "history.line" => history::call(self, "line", args),
            "history.at" => history::call(self, "at", args),
            "history.last" => history::last(self),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
        }
    }

    pub fn handle(self: &Arc<Self>, method: &str, p: &Value) -> Rpc {
        let name = p["name"].as_str().unwrap_or_default();
        match method {
            "activate" => self.activate(&p["host"]),
            "call" => self.call(p["method"].as_str().unwrap_or_default(), &p["args"]),
            "tick" => {
                history::record(self);
                Ok(Value::Null)
            }
            "tool" => tools::call(self, name, &p["args"], p.get("stamp"), false),
            "tool_card" => tools::card(self, name, &p["args"], p["lang"].as_str().unwrap_or("en")),
            "config_changed" => {
                lock(&self.env).config = p["config"].clone();
                self.share();
                history::soon(self.clone(), Duration::ZERO);
                Ok(Value::Null)
            }
            "lang_changed" => {
                lock(&self.env).lang = p["lang"].as_str().unwrap_or("en").into();
                Ok(Value::Null)
            }
            _ => Err(Fault(NOT_FOUND, format!("method not found: {method}"))),
        }
    }
}

fn response(id: &Value, result: Rpc) -> Value {
    match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(Fault(code, message)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
    }
}

pub fn serve() {
    let app = App::with(Host::new(true), Env::default());
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(method) = msg["method"].as_str().map(str::to_string) else {
            app.host.deliver(msg);
            continue;
        };
        if method == "dispose" {
            if let Some(id) = msg.get("id") {
                app.host.send(&response(id, Ok(Value::Null)));
            }
            break;
        }
        // Each on its own thread: an answer of the app has to get through while a call waits for it.
        let app = app.clone();
        thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.handle(&method, &msg["params"]))).unwrap_or_else(|_| Err(Fault(USER_ERROR, "error.failed".into())));
            if let Some(id) = msg.get("id") {
                app.host.send(&response(id, result));
            }
        });
    }
}
