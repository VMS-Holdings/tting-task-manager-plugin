//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::day::{self, Ctx};
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s, user};
use crate::text::Texts;
use crate::{db, draft, habits, records, remind, review, sample, tools, undo, view};
use chrono::NaiveDateTime;
use rusqlite::{Connection, TransactionBehavior};
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
    /// Another moment in place of now, for tests.
    pub now: Option<NaiveDateTime>,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    pub reminding: AtomicBool,
    /// Reviews begun or stopped, so a late answer finds it is not wanted any more.
    pub runs: AtomicU64,
}

pub const METHODS: [&str; 24] = [
    "state", "rev", "week", "habit", "record", "day.save", "undo", "habit.save", "habit.archive", "habit.restore", "habit.delete", "read", "read.look", "read.pick", "read.save", "text.keep",
    "review.get", "review.run", "review.stop", "review.apply", "review.keep", "sample.load", "sample.clear", "week_start",
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App { host, env: Mutex::default(), reminding: AtomicBool::new(false), runs: AtomicU64::new(0) })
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

    /// An empty plugin at a set moment, such as `2026-12-29T10:00`.
    #[cfg(test)]
    pub fn test(lang: &str, now: &str) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let db = std::env::temp_dir().join(format!("habit_tracker-{}", day::batch())).join("test.sqlite");
        *lock(&app.env) = Env { db, lang: lang.into(), config: json!({}), texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))), now: None };
        app.set_now(now);
        app
    }

    #[cfg(test)]
    pub fn set_now(&self, now: &str) {
        lock(&self.env).now = Some(NaiveDateTime::parse_from_str(now, "%Y-%m-%dT%H:%M").unwrap());
    }

    /// The moment, the language and the settings for one call.
    pub fn ctx(&self, c: &Connection) -> Out<Ctx> {
        let e = self.env();
        let now = e.now.unwrap_or_else(|| day::local(day::now_ms()));
        Ok(Ctx { now, lang: e.lang, texts: e.texts, sunday_first: db::setting(c, "week_start")? == "sunday" })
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
        let mut ready = tools::contract();
        for (k, v) in [("methods", json!(METHODS)), ("tools", json!(tools::list(false))), ("tick", json!(false)), ("page", json!(false)), ("events", json!(false))] {
            ready[k] = v;
        }
        Ok(ready)
    }

    /// One change in one transaction.
    pub fn write(&self, work: impl FnOnce(&Connection, &Ctx) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let ctx = self.ctx(&c)?;
        let tx = c.transaction()?;
        let out = work(&tx, &ctx)?;
        tx.commit()?;
        Ok(out)
    }

    /// All of it from one moment, whoever writes meanwhile.
    pub fn look<T>(&self, work: impl FnOnce(&Connection, &Ctx) -> Out<T>) -> Out<T> {
        let mut c = self.db()?;
        let ctx = self.ctx(&c)?;
        work(&*c.transaction_with_behavior(TransactionBehavior::Deferred)?, &ctx)
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        let id = &args["id"];
        match name {
            "state" => self.look(|c, ctx| view::state(c, ctx, args)),
            "rev" => self.look(|c, ctx| Ok(json!({ "rev": db::rev(c)?, "today": day::write(ctx.today()), "early": ctx.minute() < 240 }))),
            "week" => self.look(|c, ctx| view::week(c, ctx, args)),
            "habit" => self.look(|c, ctx| view::habit(c, ctx, args)),
            "record" => self.write(|c, ctx| records::press(c, ctx, args)),
            "day.save" => self.write(|c, ctx| records::save_day(c, ctx, args)),
            "undo" => self.write(|c, ctx| undo::back(c, ctx, &s(args, "batch"))),
            "habit.save" => self.write(|c, ctx| habits::save(c, ctx, args)),
            "habit.archive" | "habit.restore" => self.write(|c, ctx| {
                let (kept, mut batch) = (records::find(c, id)?, undo::Batch::default());
                let act = if name == "habit.archive" { habits::archive } else { habits::restore };
                act(c, ctx, &mut batch, &kept)?;
                Ok(json!({ "batch": batch.keep(c)? }))
            }),
            "habit.delete" => self.write(|c, _| {
                let kept = records::find(c, id)?;
                habits::delete(c, kept.habit.id)?;
                Ok(json!({ "name": kept.habit.set.name, "records": kept.life.records.len() }))
            }),
            "read" => draft::read(self, args),
            "read.look" => self.look(|c, ctx| draft::look_again(c, ctx, args)),
            "read.pick" => self.look(|c, ctx| draft::pick(c, ctx, args)),
            "read.save" => self.write(|c, ctx| draft::save(c, ctx, args)),
            "text.keep" => {
                db::put_setting(&self.db()?, "text", &json!(s(args, "text")))?;
                Ok(json!({}))
            }
            "review.get" => self.look(review::get),
            "review.run" => review::run(self),
            "review.stop" => {
                self.runs.fetch_add(1, Ordering::Relaxed);
                Ok(json!({}))
            }
            "review.apply" => self.write(|c, ctx| review::apply(c, ctx, &args["habit_id"])),
            "review.keep" => self.write(|c, _| review::keep(c, &args["habit_id"])),
            "sample.load" => self.write(sample::load),
            "sample.clear" => self.write(sample::clear),
            "week_start" => self.write(|c, _| {
                let day = args["day"].as_str().filter(|d| ["monday", "sunday"].contains(d)).ok_or_else(|| user("error.failed"))?;
                db::put_setting(c, "week_start", &json!(day))?;
                db::bump(c)?;
                Ok(json!({}))
            }),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
        }
    }

    pub fn handle(self: &Arc<Self>, method: &str, p: &Value) -> Rpc {
        match method {
            "activate" => {
                let ready = self.activate(&p["host"])?;
                remind::start(self);
                Ok(ready)
            }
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
