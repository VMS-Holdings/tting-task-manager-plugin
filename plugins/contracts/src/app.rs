//! The running plugin: what the screen reads and does. `METHODS` is the whole list of what the screen can ask for.
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock};
use crate::text::Texts;
use crate::{db, jobs, tools};
use chrono::{Local, NaiveDate, Utc};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    /// The plugin's data folder.
    pub data: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
}

/// One call: everything it writes is saved together or not at all.
pub struct Cx<'a> {
    pub app: &'a Arc<App>,
    pub c: &'a Connection,
    pub env: Env,
    pub now: i64,
    pub today: NaiveDate,
    /// Who is doing this: `me` on the screen, `app` for an assistant.
    pub by: &'static str,
    later: RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl Cx<'_> {
    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.env.texts.t(&self.env.lang, key, vars)
    }

    /// Runs once what is being written is saved.
    pub fn after(&self, work: impl FnOnce() + 'static) {
        self.later.borrow_mut().push(Box::new(work));
    }
}

/// Reads: no lock on the data, and no new `rev`.
const READS: [&str; 35] = [
    "state", "rev", "home", "glance", "jobs.get", "contracts.list", "contracts.get", "files.get", "files.page", "files.find", "imports.list", "search", "parties", "calendar",
    "guides.get", "alerts.list", "alerts.preview", "rules.list", "rules.preview", "works.list", "works.get", "chats.list", "chats.get", "reviews.list", "reviews.get",
    "reviews.version", "reviews.compare", "reviews.comments", "forms.list", "forms.get", "drafts.list", "drafts.get", "settings.get", "fields.common", "types.get",
];
const WRITES: [&str; 88] = [
    "jobs.stop", "sample.load", "sample.clear", "settings.set",
    "contracts.add", "contracts.write", "contracts.set", "contracts.move", "contracts.type", "contracts.back", "contracts.confirm", "contracts.delete",
    "files.write", "files.attach", "files.set", "files.order", "files.delete", "files.text", "files.save",
    "up.start", "up.part", "up.done", "up.path", "imports.start", "imports.retry",
    "folders.add", "folders.set", "folders.delete", "types.add", "types.set", "types.order", "types.delete",
    "fields.add", "fields.set", "fields.order", "fields.delete", "guides.set",
    "read.start", "read.apply", "fields.try", "fields.suggest", "fields.fill", "guides.try", "sort.start", "sort.apply",
    "alerts.save", "alerts.toggle", "alerts.delete", "alerts.test", "rules.save", "rules.toggle", "rules.delete", "rules.bring",
    "works.make", "works.opinion", "works.settle",
    "ask", "chats.delete",
    "reviews.start", "reviews.answer", "reviews.run", "reviews.restart", "reviews.set", "reviews.doc", "reviews.check", "reviews.save", "reviews.new", "reviews.rename",
    "reviews.keep", "reviews.delete", "reviews.export",
    "issues.add", "issues.confirm", "issues.skip", "issues.reopen", "issues.note", "issues.word", "issues.reword",
    "drafts.start", "drafts.fill", "drafts.set", "drafts.copy", "drafts.review", "drafts.keep", "drafts.reset", "drafts.delete", "drafts.say", "drafts.export",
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
        *lock(&app.env) = Env { db: path, data, lang, config, texts: Texts::load(dir) };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let data = std::env::temp_dir().join(format!("contracts-{}-{:?}", Utc::now().timestamp_nanos_opt().unwrap_or(0), thread::current().id()).replace(['(', ')'], ""));
        *lock(&app.env) = Env { db: data.join("test.sqlite"), data, lang: lang.into(), config: json!({}), texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))) };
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

    fn keep(&self) {
        let e = self.env();
        if let Ok(c) = self.db() {
            let _ = db::put_setting(&c, "lang", &json!(e.lang));
            let _ = db::put_setting(&c, "config", &e.config);
        }
    }

    fn activate(self: &Arc<Self>, h: &Value) -> Rpc {
        {
            let mut e = lock(&self.env);
            let data = PathBuf::from(h["data_dir"].as_str().ok_or(Fault(-32602, "host.data_dir is required".into()))?);
            e.db = db::db_path(&data, h["db_path"].as_str());
            e.data = data;
            e.lang = h["lang"].as_str().unwrap_or("en").into();
            e.config = h["config"].clone();
            e.texts = Texts::load(&h["dir"].as_str().map_or_else(crate::plugin_dir, PathBuf::from));
        }
        self.keep();
        self.write(|x| {
            jobs::lose(x.c)?;
            crate::settings::first(x)?;
            Ok(Value::Null)
        })?;
        let methods: Vec<&str> = READS.iter().chain(&WRITES).copied().collect();
        let mut told = tools::contract();
        (told["methods"], told["tools"]) = (json!(methods), json!(tools::list(false)));
        (told["tick"], told["page"], told["events"]) = (json!(true), json!(false), json!(false));
        Ok(told)
    }

    fn cx<'a>(self: &'a Arc<Self>, c: &'a Connection, by: &'static str) -> Cx<'a> {
        Cx { app: self, c, env: self.env(), now: Utc::now().timestamp_millis(), today: Local::now().date_naive(), by, later: RefCell::default() }
    }

    /// One change in one transaction. What waits for it to be saved runs after it.
    pub fn write(self: &Arc<Self>, work: impl FnOnce(&Cx) -> Rpc) -> Rpc {
        self.write_by("me", work)
    }

    pub fn write_by(self: &Arc<Self>, by: &'static str, work: impl FnOnce(&Cx) -> Rpc) -> Rpc {
        self.change(by, true, work)
    }

    /// `seen`: open screens read again after it.
    fn change(self: &Arc<Self>, by: &'static str, seen: bool, work: impl FnOnce(&Cx) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let (out, later) = {
            let x = self.cx(&tx, by);
            let out = work(&x)?;
            (out, x.later.take())
        };
        if seen {
            db::bump(&tx)?;
        }
        tx.commit()?;
        later.into_iter().for_each(|f| f());
        Ok(out)
    }

    pub fn read(self: &Arc<Self>, work: impl FnOnce(&Cx) -> Rpc) -> Rpc {
        let c = self.db()?;
        work(&self.cx(&c, "me"))
    }

    pub fn call(self: &Arc<Self>, name: &str, args: &Value) -> Rpc {
        if READS.contains(&name) {
            return self.read(|x| route(x, name, args));
        }
        if WRITES.contains(&name) {
            return self.change("me", !name.starts_with("up."), |x| route(x, name, args));
        }
        Err(Fault(NOT_FOUND, format!("method not found: {name}")))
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
            "tick" => crate::clock::tick(self),
            "page" => Ok(Value::Null),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {method}"))),
        }
    }
}

/// Every method, from the screen and from the tools alike.
pub fn route(x: &Cx, name: &str, a: &Value) -> Rpc {
    match name.split('.').next().unwrap_or_default() {
        "jobs" => match name {
            "jobs.stop" => jobs::stop(x.c, a["id"].as_i64().unwrap_or(0)),
            _ => jobs::get(x.c, a["id"].as_i64().unwrap_or(0)),
        },
        "state" | "rev" | "home" | "glance" | "parties" => crate::home::call(x, name, a),
        "sample" => crate::sample::call(x, name),
        "contracts" => crate::contracts::call(x, name, a),
        "files" | "up" => crate::files::call(x, name, a),
        "imports" => crate::imports::call(x, name, a),
        "folders" | "types" => crate::fields::call(x, name, a),
        "fields" if ["fields.add", "fields.set", "fields.order", "fields.delete"].contains(&name) => crate::fields::call(x, name, a),
        "guides" if name != "guides.try" => crate::fields::call(x, name, a),
        "works" if name != "works.opinion" => crate::works::call(x, name, a),
        "read" | "sort" | "fields" | "guides" | "works" => crate::read::call(x, name, a),
        "search" => crate::search::call(x, a),
        "settings" => crate::settings::call(x, name, a),
        "alerts" => crate::alerts::call(x, name, a),
        "rules" => crate::rules::call(x, name, a),
        "calendar" => crate::calendar::call(x, a),
        "forms" => crate::forms::call(x, name, a),
        "drafts" => crate::drafts::call(x, name, a),
        "reviews" => crate::review::call(x, name, a),
        "issues" => crate::issues::call(x, name, a),
        "ask" | "chats" => crate::ask::call(x, name, a),
        _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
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
