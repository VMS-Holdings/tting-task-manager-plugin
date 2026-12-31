//! The running plugin: what every section can reach, and which section answers a call.
use crate::db::{self, count};
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock};
use crate::text::Texts;
use crate::{app_env, companies, inbox, requests, samples, tools};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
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

#[derive(Default)]
struct Reading {
    turn: u64,
    text: Option<i64>,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    reading: Mutex<Reading>,
    /// Requests whose evidence is being summed up (`busy`) or could not be (`failed`).
    summing: Mutex<HashMap<i64, &'static str>>,
}

pub const METHODS: &[(&str, &[&str])] = &[("base", &["meta", "rev"]), ("requests", requests::METHODS), ("inbox", inbox::METHODS), ("companies", companies::METHODS), ("samples", samples::METHODS)];

impl App {
    fn with(host: Host, env: Env) -> Arc<Self> {
        Arc::new(App { host, env: Mutex::new(env), reading: Mutex::default(), summing: Mutex::default() })
    }

    /// For the MCP server: the same data, no app to ask.
    pub fn alone(data: &Path, dir: &Path) -> Arc<Self> {
        let lang = app_env("LANG").unwrap_or_else(|| "en".into());
        App::with(Host::new(false), Env { db: db::db_path(data, None, app_env), lang, config: Value::Null, texts: Texts::load(dir) })
    }

    /// Keeps the app's language and settings for the MCP server.
    fn keep(&self) {
        let e = self.env();
        if let Ok(c) = self.db() {
            let _ = db::put_setting(&c, "lang", &json!(e.lang));
            let _ = db::put_setting(&c, "config", &e.config);
        }
    }

    /// Takes what the app kept. The MCP server does so at every call: the app can change it meanwhile.
    pub fn recall(&self) {
        let Ok(c) = self.db() else { return };
        let kept = |key: &str| db::setting(&c, key).unwrap_or(Value::Null);
        let (lang, config) = (kept("lang"), kept("config"));
        let mut e = lock(&self.env);
        if let Some(lang) = lang.as_str() {
            e.lang = lang.into();
        }
        e.config = config;
    }

    #[cfg(test)]
    pub fn test() -> Arc<Self> {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let db = std::env::temp_dir().join(format!("feature-requests-{}-{n}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&db);
        App::with(Host::new(false), Env { db, lang: "ko".into(), config: Value::Null, texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))) })
    }

    #[cfg(test)]
    pub fn speak(&self, lang: &str) {
        lock(&self.env).lang = lang.into();
    }

    pub fn env(&self) -> Env {
        lock(&self.env).clone()
    }

    pub fn db(&self) -> Out<Connection> {
        let path = lock(&self.env).db.clone();
        Ok(db::open(&path)?)
    }

    pub fn lang(&self) -> String {
        lock(&self.env).lang.clone()
    }

    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        let e = lock(&self.env);
        e.texts.t(&e.lang, key, vars)
    }

    pub fn model(&self) -> String {
        lock(&self.env).config["model"].as_str().unwrap_or("auto").to_string()
    }

    /// The currency amounts are shown in. It never converts them.
    pub fn currency(&self) -> String {
        let e = lock(&self.env);
        match e.config["currency"].as_str() {
            Some(c) if c != "auto" => c.into(),
            _ => match e.lang.as_str() {
                "ko" => "KRW",
                "ja" => "JPY",
                "zh-Hans" => "CNY",
                "es" | "fr" => "EUR",
                "pt-BR" => "BRL",
                _ => "USD",
            }
            .into(),
        }
    }

    /// The turn and the text of the reading that goes on.
    pub fn reading(&self) -> Option<(u64, i64)> {
        let r = lock(&self.reading);
        r.text.map(|t| (r.turn, t))
    }

    /// `None` when another text is being read.
    pub fn begin_reading(&self, text: i64) -> Option<u64> {
        let mut r = lock(&self.reading);
        if r.text.is_some() {
            return None;
        }
        r.turn += 1;
        r.text = Some(text);
        Some(r.turn)
    }

    /// Does `f` unless this reading was stopped, and nobody can stop it meanwhile.
    pub fn while_reading<T>(&self, turn: u64, f: impl FnOnce() -> T) -> Option<T> {
        let r = lock(&self.reading);
        (r.turn == turn && r.text.is_some()).then(f)
    }

    pub fn end_reading(&self, turn: u64, f: impl FnOnce()) {
        let mut r = lock(&self.reading);
        if r.turn == turn && r.text.is_some() {
            f();
            r.text = None;
        }
    }

    pub fn summing(&self, request: i64) -> Option<&'static str> {
        lock(&self.summing).get(&request).copied()
    }

    /// False when it was busy already.
    pub fn set_summing(&self, request: i64, state: Option<&'static str>) -> bool {
        let mut all = lock(&self.summing);
        let was = match state {
            Some(s) => all.insert(request, s),
            None => all.remove(&request),
        };
        was != Some("busy")
    }

    fn meta(&self) -> Rpc {
        let c = self.db()?;
        let n = |sql: &str| count(&c, sql, []);
        let reading = self.reading().and_then(|x| c.query_row("SELECT done, total FROM texts WHERE id = ?1", [x.1], |r| Ok(json!({ "id": x.1, "done": r.get::<_, i64>(0)?, "total": r.get::<_, i64>(1)? }))).ok());
        Ok(json!({
            "currency": self.currency(), "waiting": n("SELECT count(*) FROM proposals WHERE state = 'waiting'")?, "requests": n("SELECT count(*) FROM requests")?,
            "companies": n("SELECT count(*) FROM companies")?, "texts": n("SELECT count(*) FROM texts")?, "areas": requests::areas(&c)?, "reading": reading, "samples": samples::count_all(&c)?,
        }))
    }

    /// Another word once something the widget shows has changed.
    fn rev(&self) -> Rpc {
        let c = self.db()?;
        let top = requests::list(&c, &json!({ "limit": 8 }))?;
        let mut h = DefaultHasher::new();
        (top.to_string(), count(&c, "SELECT count(*) FROM proposals WHERE state = 'waiting'", [])?, count(&c, "SELECT count(*) FROM requests", [])?).hash(&mut h);
        Ok(json!(format!("{:x}", h.finish())))
    }

    fn activate(&self, h: &Value) -> Rpc {
        {
            let mut e = lock(&self.env);
            let data = PathBuf::from(h["data_dir"].as_str().ok_or(Fault(-32602, "host.data_dir is required".into()))?);
            e.db = db::db_path(&data, h["db_path"].as_str(), app_env);
            e.lang = h["lang"].as_str().unwrap_or("en").into();
            e.config = h["config"].clone();
            e.texts = Texts::load(&h["dir"].as_str().map(PathBuf::from).unwrap_or_else(crate::plugin_dir));
        }
        self.keep();
        // The app closed while a text was being read: it can go on from the piece it stopped at.
        self.db()?.execute("UPDATE texts SET state = 'stopped' WHERE state IN ('reading', 'waiting')", [])?;
        let methods: Vec<String> = METHODS.iter().flat_map(|(s, m)| m.iter().map(move |m| format!("{s}.{m}"))).collect();
        let mut said = tools::contract();
        for (k, v) in [("methods", json!(methods)), ("tick", json!(false)), ("page", json!(false)), ("events", json!(false))] {
            said[k] = v;
        }
        Ok(said)
    }

    pub fn call(self: &Arc<Self>, name: &str, args: &Value) -> Rpc {
        let missing = || Fault(NOT_FOUND, format!("method not found: {name}"));
        let (section, m) = name.split_once('.').ok_or_else(missing)?;
        if !METHODS.iter().any(|(s, list)| *s == section && list.contains(&m)) {
            return Err(missing());
        }
        match section {
            "base" if m == "rev" => self.rev(),
            "base" => self.meta(),
            "requests" => requests::call(self, m, args),
            "inbox" => inbox::call(self, m, args),
            "companies" => companies::call(self, m, args),
            _ => samples::call(self, m),
        }
    }

    pub fn handle(self: &Arc<Self>, method: &str, p: &Value) -> Rpc {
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
