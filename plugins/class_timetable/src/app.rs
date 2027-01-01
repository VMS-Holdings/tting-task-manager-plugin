//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::day::Now;
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock};
use crate::text::Texts;
use crate::{contract, course, db, draft, file, form, item, plan, sample, semester, state, tools};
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
    /// What time it is in a test.
    #[cfg(test)]
    pub clock: Mutex<Option<chrono::NaiveDateTime>>,
}

pub const METHODS: [&str; 28] = [
    "state",
    "rev",
    "semester.create",
    "semester.update",
    "semester.select",
    "semester.delete",
    "course.create",
    "course.update",
    "course.delete",
    "item.create",
    "item.update",
    "item.done",
    "item.delete",
    "plan",
    "file.text",
    "draft.read",
    "draft.again",
    "draft.stop",
    "draft.update",
    "draft.apply",
    "draft.discard",
    "draft.restore",
    "draft.delete",
    "draft.undo",
    "draft.undo_check",
    "draft.text",
    "sample.load",
    "sample.clear",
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
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let db = std::env::temp_dir().join(format!("class_timetable-{}-{n}", std::process::id())).join("test.sqlite");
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

    /// Everything `f` writes, or nothing.
    pub fn write<T>(&self, f: impl FnOnce(&Connection) -> Out<T>) -> Out<T> {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = f(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    pub fn now(&self) -> Now {
        #[cfg(test)]
        if let Some(t) = *lock(&self.clock) {
            return Now::at(t);
        }
        Now::read()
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
        if let Err(e) = self.write(draft::close_left) {
            eprintln!("drafts: {e:?}");
        }
        let methods = [&METHODS[..], &contract::GIVES[..]].concat();
        Ok(form::over(contract::all(), &json!({ "methods": methods, "tick": false, "page": false, "events": false })))
    }

    pub fn call(self: &Arc<Self>, name: &str, args: &Value) -> Rpc {
        let id = args["id"].as_i64().unwrap_or(0);
        let now = self.now();
        // The screen says for which semester a thing is new: another one may have been chosen since.
        let of = |c: &Connection| form::there(match args["semester"].as_i64() {
            Some(id) => semester::get(c, id)?,
            None => semester::chosen(c)?,
        });
        let nothing = |()| json!({});
        match name {
            "state" => state::state(self, &self.db()?, args),
            // With the clock: what is shown changes by itself when a class ends or a day begins.
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)?, "today": crate::day::write(now.day), "time": crate::day::write_time(now.secs / 60) })),
            "semester.create" => self.write(|c| semester::create(c, args, now.day)),
            "semester.update" => self.write(|c| semester::update(c, id, args)),
            "semester.select" => self.write(|c| semester::choose(c, id)).map(nothing),
            "semester.delete" => self.write(|c| semester::delete(c, id)).map(nothing),
            "course.create" => self.write(|c| course::create(c, &of(c)?, args)),
            "course.update" => self.write(|c| course::update(c, id, args)),
            "course.delete" => Ok(json!({ "items": self.write(|c| course::delete(c, id))? })),
            "item.create" => self.write(|c| item::create(c, &of(c)?, args["items"].as_array().map(Vec::as_slice).unwrap_or_default())),
            "item.update" => self.write(|c| item::update(c, id, args)),
            "item.done" => Ok(json!({ "n": self.write(|c| item::mark(c, &form::ids(&args["ids"]), args["done"] == true, &now))? })),
            "item.delete" => Ok(json!({ "items": self.write(|c| item::delete(c, &form::ids(&args["ids"])))? })),
            "plan" => plan::plan(self, id, args["minutes"].as_i64().unwrap_or(plan::LEAST)),
            "file.text" => file::text(args),
            "draft.read" => {
                let semester = of(&self.db()?)?.id;
                Ok(json!({ "id": draft::start(self, semester, args["text"].as_str().unwrap_or_default(), args["cut"] == true)? }))
            }
            "draft.again" => Ok(json!({ "id": draft::again(self, id)? })),
            "draft.stop" => Ok(json!({ "id": self.write(|c| draft::stop(c, id))? })),
            "draft.update" => self.write(|c| draft::update(c, id, args)),
            "draft.apply" => self.write(|c| draft::apply(c, id, &now)),
            "draft.discard" => self.write(|c| draft::discard(c, id)).map(nothing),
            "draft.restore" => self.write(|c| draft::restore(c, id)).map(nothing),
            "draft.delete" => self.write(|c| draft::delete(c, id)).map(nothing),
            "draft.undo_check" => Ok(db::peek(&self.db()?, |c| draft::undo(c, id))?.json()),
            "draft.undo" => Ok(self.write(|c| draft::undo(c, id))?.json()),
            "draft.text" => Ok(json!({ "text": form::there(draft::get(&self.db()?, id)?)?.text })),
            "sample.load" => {
                let e = self.env();
                Ok(json!({ "id": self.write(|c| sample::load(c, &e.texts, &e.lang, &now))?.0 }))
            }
            "sample.clear" => self.write(sample::clear).map(nothing),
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

#[cfg(test)]
impl Drop for App {
    fn drop(&mut self) {
        if let Some(dir) = lock(&self.env).db.parent().filter(|d| d.starts_with(std::env::temp_dir())) {
            let _ = std::fs::remove_dir_all(dir);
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
