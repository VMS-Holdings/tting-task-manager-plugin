//! The running plugin: takes what the app and the screen ask, and holds the transaction while `desk` does it.
use crate::cx::Cx;
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s};
use crate::text::Texts;
use crate::{chase, contract, day, db, desk, draft, files, reader, tools};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    pub data: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Arc<Texts>,
    /// Another day in place of today, for pictures and checks.
    pub today: Option<NaiveDate>,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
}

/// Asked of the app itself: these start work that waits for the model.
const OWN: [&str; 3] = ["clock.set", "draft.read", "chase.write"];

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
        *lock(&app.env) = Env { db: path, data, lang, config, texts: Arc::new(Texts::load(dir)), today: None };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str, today: &str) -> Arc<Self> {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let app = App::new(Host::new(false));
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let data = std::env::temp_dir().join(format!("sales-ledger-{}-{}-{n}", std::process::id(), day::now_ms()));
        let texts = Arc::new(Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))));
        *lock(&app.env) = Env { db: data.join("test.sqlite"), data, lang: lang.into(), config: Value::Null, texts, today: day::read(today) };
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

    fn cx<'a>(&self, c: &'a Connection, lang: Option<&str>) -> Out<Cx<'a>> {
        let e = self.env();
        let mut cx = Cx::new(c, &e.lang, e.today.unwrap_or_else(day::today), e.texts, e.data)?;
        if let Some(lang) = lang {
            cx.lang = lang.into();
        }
        Ok(cx)
    }

    /// Looks without changing anything. `lang`: another language than the app's, for a card.
    pub fn read<T>(&self, lang: Option<&str>, work: impl FnOnce(&Cx) -> Out<T>) -> Out<T> {
        let c = self.db()?;
        work(&self.cx(&c, lang)?)
    }

    /// One change in one transaction: an error takes all of it back.
    pub fn write<T>(&self, work: impl FnOnce(&Cx) -> Out<T>) -> Out<T> {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let cx = self.cx(&tx, None)?;
        // Amounts have no meaning without their currency, so it no longer follows the language once something is kept.
        if db::setting(&tx, "currency")?.is_null() {
            db::put_setting(&tx, "currency", &json!(cx.cur))?;
        }
        let out = work(&cx)?;
        drop(cx);
        tx.commit()?;
        Ok(out)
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
            e.data = PathBuf::from(h["data_dir"].as_str().ok_or(Fault(-32602, "host.data_dir is required".into()))?);
            e.db = db::db_path(&e.data, h["db_path"].as_str());
            e.lang = h["lang"].as_str().unwrap_or("en").into();
            e.config = h["config"].clone();
            e.texts = Arc::new(Texts::load(&h["dir"].as_str().map_or_else(crate::plugin_dir, PathBuf::from)));
        }
        self.keep();
        // What was waiting for the model when the app closed will get no answer.
        let c = self.db()?;
        draft::settle(&c)?;
        chase::settle(&c)?;
        files::sweep(&self.env().data);
        let methods: Vec<&str> = OWN.iter().chain(&desk::READS).chain(&desk::WRITES).chain(&contract::GIVES).copied().collect();
        let mut out = contract::contract();
        (out["methods"], out["tick"], out["page"], out["events"]) = (json!(methods), json!(false), json!(false), json!(false));
        Ok(out)
    }

    pub fn call(self: &Arc<Self>, name: &str, args: &Value) -> Rpc {
        match name {
            "clock.set" => {
                lock(&self.env).today = day::read(&s(args, "date"));
                Ok(Value::Null)
            }
            "draft.read" => {
                let (id, run) = self.write(|cx| draft::begin(cx, args))?;
                let app = self.clone();
                thread::spawn(move || reader::work(&app, id, &run));
                self.read(None, |cx| draft::get(cx, &json!({ "id": id })))
            }
            "chase.write" => {
                let run = self.write(|cx| chase::begin(cx, args))?;
                let app = self.clone();
                thread::spawn(move || chase::work(&app, &run));
                self.read(None, chase::shown)
            }
            _ if desk::READS.contains(&name) => self.read(None, |cx| desk::run(cx, name, args)),
            _ if desk::WRITES.contains(&name) => self.write(|cx| desk::run(cx, name, args)),
            _ if contract::GIVES.contains(&name) => tools::call(self, name, args, None, false),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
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
