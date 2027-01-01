//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::clock::{self, Ctx};
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, ids, lock, s};
use crate::text::Texts;
use crate::{db, draft, entries, review, sample, stats, subjects, tools};
use rusqlite::{Connection, TransactionBehavior};
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::thread;

/// Seconds one call of the model may take.
const MODEL_TIME: u64 = 60;

#[derive(Default)]
pub struct Env {
    pub db: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
    /// Another moment in place of now, for tests.
    pub now: Option<i64>,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    me: Weak<App>,
}

pub const METHODS: [&str; 29] = [
    "state", "rev", "timer.start", "timer.continue", "timer.stop", "timer.update", "timer.keep", "timer.discard", "entry.defaults", "entry.check", "entry.save", "entries.list",
    "entries.delete", "entries.restore", "subject.save", "subject.archive", "subject.delete", "stats", "draft.text", "draft.read", "draft.stop", "draft.update", "draft.apply",
    "draft.discard", "draft.undo", "review.write", "review.stop", "sample.add", "sample.remove",
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new_cyclic(|me| App { host, env: Mutex::default(), me: me.clone() })
    }

    /// For the MCP server: the same data, no app to ask. The app's language and settings were kept when it last ran.
    pub fn alone(data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let path = db::db_path(&data, None);
        let kept = |key: &str| db::open(&path).ok().and_then(|c| db::setting(&c, key).ok()).unwrap_or(Value::Null);
        let lang = kept("lang").as_str().map(String::from).or_else(|| crate::app_env("LANG")).unwrap_or_else(|| "en".into());
        let config = kept("config");
        *lock(&app.env) = Env { db: path, lang, config, texts: Texts::load(dir), now: None };
        app
    }

    /// An empty plugin at a set moment, such as `2026-12-30T10:00`.
    #[cfg(test)]
    pub fn test(lang: &str, now: &str) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let db = std::env::temp_dir().join(format!("study-timer-{}", clock::batch())).join("test.sqlite");
        *lock(&app.env) = Env { db, lang: lang.into(), config: json!({}), texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))), now: None };
        app.set_now(now);
        app
    }

    #[cfg(test)]
    pub fn set_now(&self, now: &str) {
        let (day, time) = now.split_once('T').unwrap();
        lock(&self.env).now = Some(clock::at(clock::read_day(day).unwrap(), clock::read_time(time).unwrap()));
    }

    pub fn now(&self) -> i64 {
        lock(&self.env).now.unwrap_or_else(clock::now)
    }

    /// The moment, the language and the settings for one call.
    pub fn ctx(&self) -> Ctx {
        let now = self.now();
        let e = lock(&self.env);
        Ctx { now, lang: e.lang.clone(), texts: e.texts.clone(), sunday_first: e.config["week_start"] == "sunday" }
    }

    pub fn db(&self) -> Out<Connection> {
        let path = lock(&self.env).db.clone();
        Ok(db::open(&path)?)
    }

    pub fn model(&self) -> String {
        lock(&self.env).config["model"].as_str().unwrap_or("auto").to_string()
    }

    /// Asks the model, and once more when nothing of use comes back. `read` takes what is of use out of an answer.
    pub fn ask<T>(&self, system: &str, input: &Value, schema: &Value, read: impl Fn(&Value) -> Option<T>) -> Option<T> {
        (0..2).find_map(|_| match self.host.model_json(&self.model(), system, input, schema, MODEL_TIME) {
            Ok(answer) => read(&answer),
            Err(e) => {
                eprintln!("model: {e}");
                None
            }
        })
    }

    /// The model works behind the screen. Outside the app and in tests the caller waits for it.
    pub fn background(&self, work: impl FnOnce(&App) + Send + 'static) {
        match self.me.upgrade() {
            Some(me) if self.host.in_app() => {
                thread::spawn(move || work(&me));
            }
            _ => work(self),
        }
    }

    fn keep(&self) {
        let (lang, config) = {
            let e = lock(&self.env);
            (json!(e.lang), e.config.clone())
        };
        let kept = self.write(|c| {
            db::put_setting(c, "lang", &lang)?;
            db::put_setting(c, "config", &config)?;
            // An open screen shows what depends on them anew.
            db::bump(c)?;
            Ok(Value::Null)
        });
        if let Err(e) = kept {
            eprintln!("settings: {}", e.1);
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
        let ctx = self.ctx();
        self.write(|c| {
            draft::recover(c)?;
            review::recover(c, &ctx)?;
            Ok(Value::Null)
        })?;
        Ok(json!({ "methods": METHODS, "tick": false, "page": false, "events": false, "tools": tools::list(false), "asks": tools::asking(), "left_out": tools::left_out(), "data": tools::data() }))
    }

    /// One change in one transaction.
    pub fn write(&self, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    /// One look at what is saved: nothing changes between its first line and its last.
    fn look(&self, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction_with_behavior(TransactionBehavior::Deferred)?;
        work(&tx)
    }

    /// Starts to read a text. `confirm` holds how many rows of a waiting draft would be lost.
    pub fn read_text(&self, text: &str, replace: bool) -> Rpc {
        let mut begun = Err(0);
        self.write(|c| {
            begun = draft::begin(c, text, replace)?;
            Ok(Value::Null)
        })?;
        match begun {
            Err(n) => Ok(json!({ "confirm": n })),
            Ok(job) => {
                let text = text.to_string();
                self.background(move |app| draft::read(app, &job, &text));
                Ok(json!({ "started": true }))
            }
        }
    }

    pub fn write_review(&self, args: &Value) -> Rpc {
        let mut begun = None;
        self.write(|c| {
            begun = Some(review::begin(c, args)?);
            Ok(Value::Null)
        })?;
        if let Some(job) = begun {
            self.background(move |app| review::write(app, &job));
        }
        Ok(json!({ "started": true }))
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        let ctx = &self.ctx();
        let id = args["id"].as_i64().unwrap_or(0);
        match name {
            "state" => self.look(|c| stats::state(c, ctx, args)),
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)?, "today": ctx.today().to_string() })),
            "timer.start" => self.write(|c| entries::start(c, ctx, args)),
            "timer.continue" => self.write(|c| entries::go_on(c, ctx, id)),
            "timer.stop" => self.write(|c| entries::stop(c, ctx, args)),
            "timer.update" => self.write(|c| entries::update_running(c, ctx, args)),
            "timer.keep" => self.write(|c| entries::keep(c, ctx)),
            "timer.discard" => self.write(|c| entries::discard(c, args)),
            "entry.defaults" => self.look(|c| entries::defaults(c, ctx, args)),
            "entry.check" => self.look(|c| entries::check(c, ctx, args)),
            "entry.save" => self.write(|c| entries::save(c, ctx, args)),
            "entries.list" => self.look(|c| entries::list(c, ctx, args)),
            "entries.delete" => self.write(|c| entries::delete(c, &ids(args, "ids"))),
            "entries.restore" => self.write(|c| entries::restore(c, &args["removed"])),
            "subject.save" => self.write(|c| subjects::save(c, ctx, args)),
            "subject.archive" => self.write(|c| subjects::archive(c, ctx, id, args["on"] == true)),
            "subject.delete" => self.write(|c| subjects::delete(c, ctx, id, args["with_entries"] == true)),
            "stats" => self.look(|c| stats::stats(c, ctx, args)),
            "draft.text" => self.write(|c| draft::keep_text(c, args["text"].as_str().unwrap_or_default())),
            "draft.read" => self.read_text(args["text"].as_str().unwrap_or_default(), args["replace"] == true),
            "draft.stop" => self.write(draft::stop),
            "draft.update" => self.write(|c| draft::update(c, ctx, args["row"].as_u64(), &args["set"])),
            "draft.apply" => self.write(|c| draft::apply(c, ctx)),
            "draft.discard" => self.write(draft::discard),
            "draft.undo" => self.write(|c| draft::undo(c, &s(args, "batch"))),
            "review.write" => self.write_review(args),
            "review.stop" => self.write(review::stop),
            "sample.add" => self.write(|c| sample::add(c, ctx)),
            "sample.remove" => self.write(|c| sample::remove(c, ctx)),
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
