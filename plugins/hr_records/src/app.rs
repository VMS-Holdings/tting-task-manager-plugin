//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::book::{Book, COMPANY};
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock};
use crate::text::Texts;
use crate::words::Say;
use crate::{contract, day, db, draft, edit, export, notice, sample, state, tools};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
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
    /// For work that goes on after its request was answered.
    pub me: Weak<App>,
    pub reading: Mutex<Option<draft::Reading>>,
    pub table: Mutex<Option<draft::Held>>,
}

pub const METHODS: &[&str] = &[
    "state",
    "rev",
    "counts",
    "org.view",
    "person.view",
    "person.at",
    "moves",
    "input.save",
    "read",
    "read.stop",
    "file.read",
    "table.map",
    "table.drop",
    "draft.get",
    "draft.add",
    "draft.row",
    "draft.rows",
    "draft.remove",
    "draft.head",
    "draft.who",
    "draft.org",
    "draft.new_org",
    "draft.clear",
    "draft.commit",
    "move.edit",
    "cancel",
    "batch.edit",
    "person.edit",
    "person.delete",
    "org.add",
    "org.edit",
    "org.shift",
    "org.delete",
    "notice.open",
    "notice.write",
    "notice.plain",
    "notice.save",
    "export",
    "settings.set",
    "sample.load",
    "sample.clear",
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new_cyclic(|me| App { host, env: Mutex::default(), me: me.clone(), reading: Mutex::default(), table: Mutex::default() })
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
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let app = App::new(Host::new(false));
        let name = format!("hr_records-{}-{}-{}", std::process::id(), crate::day::now_ms(), SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        let db = std::env::temp_dir().join(name).join("test.sqlite");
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
        let mut out = contract::all();
        out["methods"] = json!([METHODS, &contract::GIVES[..]].concat());
        (out["tick"], out["page"], out["events"]) = (json!(false), json!(false), json!(false));
        Ok(out)
    }

    pub fn say(&self) -> Say {
        let e = self.env();
        Say { texts: e.texts, lang: e.lang }
    }

    /// Everything saved, with the company's name filled in when it has none yet.
    pub fn book(&self, c: &Connection) -> Out<Book> {
        let mut book = Book::load(c)?;
        for o in book.orgs.iter_mut().filter(|o| o.id == COMPANY && o.name.is_empty()) {
            o.name = self.say().w("company.default");
        }
        Ok(book)
    }

    /// One change in one transaction. An answer of `ok: false` leaves everything as it was.
    pub fn write(&self, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        self.change(false, work)
    }

    /// `write`, and with `dry` the same work is taken back whatever it answers.
    pub fn change(&self, dry: bool, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&tx)?;
        if !dry && out["ok"] != json!(false) {
            db::bump(&tx)?;
            tx.commit()?;
        }
        Ok(out)
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        match name {
            "state" => state::state(self, args),
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)?, "today": day::write(day::today()), "reading": lock(&self.reading).is_some() })),
            "counts" => state::counts(self),
            "org.view" => state::org(self, args),
            "person.view" => state::person(self, args),
            "person.at" => state::at(self, args),
            "moves" => state::moves(self, args),
            "input.save" => draft::input(self, args),
            "read" => draft::read(self, args),
            "file.read" => draft::file(self, args),
            "read.stop" => draft::stop(self),
            "table.map" => draft::map(self, args),
            "table.drop" => draft::unmap(self),
            "draft.get" => draft::get(self),
            "draft.add" => draft::add(self, args),
            "draft.row" => draft::row(self, args),
            "draft.rows" => draft::rows(self, args),
            "draft.remove" => draft::remove(self, args),
            "draft.head" => draft::head(self, args),
            "draft.who" => draft::who(self, args),
            "draft.org" => draft::org(self, args),
            "draft.new_org" => draft::new_org(self, args),
            "draft.clear" => draft::clear(self),
            "draft.commit" => draft::commit(self),
            // Not on the list of the screen: the tools register without the draft.
            "register" => draft::register(self, args),
            "move.edit" => edit::one(self, args),
            "cancel" => edit::cancel(self, args),
            "batch.edit" => edit::batch(self, args),
            "person.edit" => edit::person(self, args),
            "person.delete" => edit::person_delete(self, args),
            "org.add" => edit::org_add(self, args),
            "org.edit" => edit::org(self, args),
            "org.shift" => edit::org_shift(self, args),
            "org.delete" => edit::org_delete(self, args),
            "settings.set" => edit::settings(self, args),
            "notice.open" => notice::open(self, args),
            "notice.write" => notice::write(self, args),
            "notice.plain" => notice::plain(self, args),
            "notice.save" => notice::save(self, args),
            "export" => export::export(self, args),
            "sample.load" => sample::load(self),
            "sample.clear" => sample::clear(self, args),
            _ if contract::GIVES.contains(&name) => tools::call(self, name, args, None, false),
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
