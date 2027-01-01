//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::engine::{Job, Now, Phase, Who, get, post};
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s, user};
use crate::text::Texts;
use crate::{db, tools};
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Once};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
pub struct Env {
    pub dir: PathBuf,
    pub data: PathBuf,
    pub db: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    pub now: Mutex<Now>,
    pub job: Mutex<Option<Job>>,
    /// Held while Sellbird is turned on or off.
    pub turn: Mutex<()>,
    pub changing: AtomicUsize,
    beating: Once,
    /// Counts what changed, for the widget.
    changes: AtomicU64,
    /// What waited at the last look, and when a widget last asked.
    pub seen: Mutex<Value>,
    watched: Mutex<Option<Instant>>,
}

/// A widget asks every few seconds. Without one for this long, nobody looks.
const WATCHED: Duration = Duration::from_secs(120);

/// Methods that change nothing of what waits for the person.
const QUIET: [&str; 12] = ["state", "rev", "waits", "today", "open", "job.seen", "company.get", "signals.get", "emails.list", "replies.list", "find.state", "find.look"];

pub const METHODS: [&str; 30] = [
    "state", "rev", "waits", "turn_on", "turn_off", "job.seen", "today", "open", "work.start", "work.stop", "sending.pause", "sending.resume", "company.get", "company.save", "company.train", "mailbox.save",
    "checker.save", "signals.get", "signals.save", "emails.list", "emails.approve", "emails.edit", "emails.reject", "replies.list", "replies.mark", "find.state", "find.look", "find.run", "find.stop", "people.add",
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App { host, env: Mutex::default(), now: Mutex::default(), job: Mutex::default(), turn: Mutex::default(), changing: AtomicUsize::new(0), beating: Once::new(), changes: AtomicU64::new(0), seen: Mutex::default(), watched: Mutex::default() })
    }

    #[cfg(test)]
    pub fn test() -> Arc<Self> {
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let app = App::new(Host::default());
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let data = std::env::temp_dir().join(format!("sellbird-test-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::SeqCst)));
        let _ = std::fs::remove_dir_all(&data);
        *lock(&app.env) = Env { db: data.join("test.sqlite"), data, lang: "en".into(), config: json!({}), texts: Texts::load(&dir), dir };
        app
    }

    pub fn env(&self) -> Env {
        lock(&self.env).clone()
    }

    pub fn setting(&self, key: &str) -> Value {
        db::open(&lock(&self.env).db.clone()).and_then(|c| db::setting(&c, key)).unwrap_or_else(|e| {
            eprintln!("storage: {e}");
            Value::Null
        })
    }

    pub fn put(&self, key: &str, value: Value) -> Out<()> {
        let c = db::open(&lock(&self.env).db.clone())?;
        Ok(db::put_setting(&c, key, &value)?)
    }

    pub fn wants(&self, toggle: &str) -> bool {
        lock(&self.env).config[toggle] != false
    }

    fn activate(self: &Arc<Self>, h: &Value) -> Rpc {
        {
            let mut e = lock(&self.env);
            e.data = PathBuf::from(h["data_dir"].as_str().ok_or(Fault(-32602, "host.data_dir is required".into()))?);
            e.db = db::db_path(&e.data, h["db_path"].as_str());
            e.lang = h["lang"].as_str().unwrap_or("en").into();
            e.config = h["config"].clone();
            e.dir = h["dir"].as_str().map_or_else(crate::plugin_dir, PathBuf::from);
            e.texts = Texts::load(&e.dir);
        }
        self.beating.call_once(|| self.keep_beating());
        if self.wants("start_with_app") && self.setting("on") == true {
            self.turn_on(String::new());
        }
        Ok(json!({ "methods": METHODS, "tick": true, "page": false, "events": false, "tools": tools::list(), "asks": tools::asked(), "left_out": tools::left_out(), "data": tools::data() }))
    }

    /// The long job that runs, or the last one and how it ended.
    pub fn last_job(&self) -> Value {
        let job = lock(&self.job).clone().map(|j| {
            let (error, result) = match j.done {
                None => (Value::Null, Value::Null),
                Some(Ok(v)) => (Value::Null, v),
                Some(Err(e)) => (json!(e.1), Value::Null),
            };
            json!({ "kind": j.kind, "running": error.is_null() && result.is_null(), "error": error, "result": result, "step": if j.kind == "train" { self.train_step() } else { 0 } })
        });
        json!(job)
    }

    fn state(&self) -> Value {
        self.look();
        let now = lock(&self.now).clone();
        let job = if lock(&self.job).as_ref().is_some_and(|j| j.seen) { Value::Null } else { self.last_job() };
        json!({ "phase": now.phase.name(), "step": now.step, "error": now.error.map(|e| e.1), "ai": now.ai, "installed": self.installed(), "working": self.setting("working") == true, "mailbox": self.mailbox(), "job": job })
    }

    pub fn changed(&self) {
        self.changes.fetch_add(1, Ordering::SeqCst);
    }

    /// Another value means that something may be different. It asks Sellbird nothing.
    pub fn rev(&self) -> String {
        self.look();
        format!("{} {}", self.phase().name(), self.changes.load(Ordering::SeqCst))
    }

    /// Turns Sellbird's own loop on: find people, write to them, send what was approved, read the answers.
    fn work(&self) -> Rpc {
        if self.company(Who::Person)?["known"] != true {
            return Err(user("error.need_company"));
        }
        if !self.setting("mail")["address"].is_string() {
            return Err(user("error.need_mail"));
        }
        if self.one(Who::Person, get("/api/sellbird/status"))?["running"] != true {
            self.one(Who::Person, post("/api/sellbird/start", json!({})))?;
        }
        self.put("working", json!(true))?;
        Ok(json!({}))
    }

    fn rest(&self) -> Rpc {
        self.put("working", json!(false))?;
        if self.one(Who::Person, get("/api/sellbird/status"))?["running"] == true {
            self.one(Who::Person, post("/api/sellbird/stop", json!({})))?;
        }
        Ok(json!({}))
    }

    pub fn call(self: &Arc<Self>, name: &str, args: &Value) -> Rpc {
        let out = self.answer(name, args);
        if !QUIET.contains(&name) {
            self.changed();
        }
        out
    }

    fn answer(self: &Arc<Self>, name: &str, args: &Value) -> Rpc {
        match name {
            "state" => Ok(self.state()),
            "rev" => {
                *lock(&self.watched) = Some(Instant::now());
                Ok(json!({ "rev": self.rev() }))
            }
            "waits" => self.waits(),
            "turn_on" => {
                self.turn_on(s(args, "timezone"));
                Ok(self.state())
            }
            "turn_off" => {
                self.turn_off()?;
                Ok(self.state())
            }
            "job.seen" => {
                self.idle()?;
                if let Some(job) = lock(&self.job).as_mut() {
                    job.seen = true;
                }
                Ok(json!({}))
            }
            "today" => self.today(Who::Person),
            "open" => self.dashboard(),
            "work.start" => self.work(),
            "work.stop" => self.rest(),
            "sending.pause" => self.one(Who::Person, post("/api/sending/pause", json!({}))),
            "sending.resume" => self.one(Who::Person, post("/api/sending/resume", json!({}))),
            "company.get" => self.company(Who::Person),
            "company.save" => self.save_company(args),
            "company.train" => self.train(&s(args, "url")),
            "mailbox.save" => self.save_mailbox(args),
            "checker.save" => self.save_checker(args),
            "signals.get" => self.signals(Who::Person),
            "signals.save" => self.save_signals(args),
            "emails.list" => self.emails(Who::Person),
            "emails.approve" => self.approve(args),
            "emails.edit" => self.rewrite(args),
            "emails.reject" => self.reject(args),
            "replies.list" => self.replies(Who::Person),
            "replies.mark" => self.mark(args),
            "find.state" => self.found(Who::Person),
            "find.look" => self.look_up(Who::Person, args),
            "find.run" => self.find(args),
            "find.stop" => self.one(Who::Person, post("/api/discover/stop", json!({}))),
            "people.add" => self.add_people(args),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
        }
    }

    pub fn handle(self: &Arc<Self>, method: &str, p: &Value) -> Rpc {
        match method {
            "activate" => self.activate(&p["host"]),
            "call" => self.call(p["method"].as_str().unwrap_or_default(), &p["args"]),
            "tool" => tools::call(self, p["name"].as_str().unwrap_or_default(), &p["args"], p.get("stamp")),
            "tool_card" => tools::card(self, p["name"].as_str().unwrap_or_default(), &p["args"], p["lang"].as_str().unwrap_or("en")),
            "config_changed" => {
                lock(&self.env).config = p["config"].clone();
                Ok(Value::Null)
            }
            "lang_changed" => {
                lock(&self.env).lang = p["lang"].as_str().unwrap_or("en").into();
                Ok(Value::Null)
            }
            "tick" => {
                if self.phase() == Phase::On && (self.wants("notify") || lock(&self.watched).is_some_and(|at| at.elapsed() < WATCHED)) {
                    self.tell_new()?;
                }
                Ok(Value::Null)
            }
            "page" => Ok(Value::Null),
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

/// Each request runs on its own thread, so a slow one does not hold up the screen.
pub fn serve() {
    let app = App::new(Host::default());
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(method) = msg["method"].as_str().map(str::to_string) else {
            app.host.deliver(msg);
            continue;
        };
        if method == "dispose" {
            app.leave();
            if let Some(id) = msg.get("id") {
                app.host.send(&response(id.clone(), Ok(Value::Null)));
            }
            return;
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
    app.leave();
}
