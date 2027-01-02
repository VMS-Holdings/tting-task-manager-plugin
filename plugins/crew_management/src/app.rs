//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::cx::Cx;
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock};
use crate::rules::Day;
use crate::text::Texts;
use crate::{certs, cx, db, docs, files, people, plan, reader, sample, sheet, stints, todo, tools, vessels};
use chrono::{NaiveDateTime, Timelike};
use rusqlite::{Connection, TransactionBehavior};
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    /// The plugin's own folder. Every path the screen sees starts here.
    pub data: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
}

impl Env {
    /// How long a stay usually is. A setting can come as text.
    pub fn months(&self) -> u32 {
        let v = &self.config["months"];
        let n = v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).filter(|n| n.is_finite());
        n.map_or(6, |n| n.round().clamp(1.0, 11.0) as u32)
    }

    pub fn daily(&self) -> bool {
        match &self.config["daily"] {
            Value::Bool(b) => *b,
            Value::Number(n) => n.as_f64() != Some(0.0),
            Value::String(s) => !matches!(s.trim().to_lowercase().as_str(), "false" | "0" | "off" | "no"),
            _ => true,
        }
    }
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    /// When the app's process last looked for files nobody needs.
    tidied: Mutex<Option<std::time::Instant>>,
    #[cfg(test)]
    pub clock: Mutex<Option<NaiveDateTime>>,
}

pub const METHODS: &[&str] = &[
    "state",
    "rev",
    "today",
    "board",
    "chart",
    "past",
    "stint",
    "stint.save",
    "stint.add",
    "stint.on",
    "stint.off",
    "due.set",
    "next.set",
    "next.clear",
    "candidates",
    "carry.list",
    "carry.out",
    "plan.seats",
    "plan.make",
    "plan.save",
    "certs",
    "stats",
    "cert",
    "cert.save",
    "cert.renew",
    "cert.delete",
    "type.save",
    "type.delete",
    "upload",
    "upload.take",
    "copy.add",
    "copy.read",
    "copy.delete",
    "copy.export",
    "photo.set",
    "people",
    "person",
    "person.save",
    "person.delete",
    "vessel.save",
    "vessel.delete",
    "doc.preview",
    "doc.notice_text",
    "doc.save",
    "export",
    "read",
    "read.check",
    "read.save",
    "todo.make",
    "todo.done",
    "undo",
    "sample.load",
    "sample.clear",
    "alert.seen",
    "settings.company",
];

/// Each test has its own folder, gone when it ends.
#[cfg(test)]
impl Drop for App {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&lock(&self.env).data);
    }
}

const TIDY_EVERY: std::time::Duration = std::time::Duration::from_secs(600);

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App {
            host,
            env: Mutex::default(),
            tidied: Mutex::default(),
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
        // Without the app's variable the files are where the database is.
        let data = if data.as_os_str().is_empty() { path.parent().map(Path::to_path_buf).unwrap_or_default() } else { data };
        *lock(&app.env) = Env { db: path, data, lang, config, texts: Texts::load(dir) };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let app = App::new(Host::new(false));
        let data = std::env::temp_dir().join(format!("crew_management-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&data);
        let texts = Texts::load(Path::new(env!("CARGO_MANIFEST_DIR")));
        *lock(&app.env) = Env { db: data.join("test.sqlite"), data, lang: lang.into(), config: json!({}), texts };
        app
    }

    #[cfg(test)]
    pub fn at(&self, day: &str) {
        *lock(&self.clock) = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").ok().and_then(|d| d.and_hms_opt(12, 0, 0));
    }

    /// The date and time of this computer.
    pub fn now(&self) -> NaiveDateTime {
        #[cfg(test)]
        if let Some(t) = *lock(&self.clock) {
            return t;
        }
        chrono::Local::now().naive_local()
    }

    pub fn today(&self) -> Day {
        self.now().date()
    }

    pub fn env(&self) -> Env {
        lock(&self.env).clone()
    }

    #[cfg(test)]
    pub fn set_config(&self, config: Value) {
        lock(&self.env).config = config;
    }

    pub fn db(&self) -> Out<Connection> {
        let path = lock(&self.env).db.clone();
        Ok(db::open(&path)?)
    }

    pub fn model(&self) -> String {
        lock(&self.env).config["model"].as_str().unwrap_or("auto").to_string()
    }

    /// Reads from one moment of the data, whatever else is written meanwhile.
    pub fn read<T>(&self, f: impl FnOnce(&Cx) -> Out<T>) -> Out<T> {
        self.read_in(&self.env(), f)
    }

    pub fn read_in<T>(&self, env: &Env, f: impl FnOnce(&Cx) -> Out<T>) -> Out<T> {
        let mut c = self.db()?;
        let tx = c.transaction_with_behavior(TransactionBehavior::Deferred)?;
        f(&Cx::new(&tx, env, self.today()))
    }

    /// All of a change or nothing of it. An answer with `ok: false` keeps nothing.
    pub fn write(&self, f: impl FnOnce(&Cx) -> Rpc) -> Rpc {
        let env = self.env();
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let x = Cx::new(&tx, &env, self.today());
        let mut out = f(&x)?;
        if out["ok"] == false {
            return Ok(out);
        }
        if let (Some(token), true) = (x.finish()?, out.is_object()) {
            out["undo"] = json!(token);
        }
        db::bump(&tx)?;
        drop(x);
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
            let data = PathBuf::from(h["data_dir"].as_str().ok_or(Fault(-32602, "host.data_dir is required".into()))?);
            e.db = db::db_path(&data, h["db_path"].as_str());
            e.data = data;
            e.lang = h["lang"].as_str().unwrap_or("en").into();
            e.config = h["config"].clone();
            e.texts = Texts::load(&h["dir"].as_str().map_or_else(crate::plugin_dir, PathBuf::from));
        }
        self.keep();
        let mut out = tools::contract();
        out["methods"] = json!(METHODS);
        out["tick"] = json!(true);
        out["page"] = json!(false);
        out["events"] = json!(false);
        Ok(out)
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        match name {
            "state" => self.read(todo::state),
            "rev" => self.read(|x| Ok(json!({ "rev": db::rev(x.c)?, "today": x.today.to_string() }))),
            "today" => self.read(todo::today),
            "board" => self.read(|x| stints::board(x, args)),
            "chart" => self.read(|x| stints::chart(x, args)),
            "past" => self.read(|x| stints::past(x, args)),
            "stint" => self.read(|x| stints::one(x, args)),
            "stint.save" => self.write(|x| stints::save(x, args)),
            "stint.add" => self.write(|x| stints::add(x, args)),
            "stint.on" => self.write(|x| stints::sign_on(x, args)),
            "stint.off" => self.write(|x| stints::sign_off(x, args)),
            "due.set" => self.write(|x| stints::set_due(x, args)),
            "next.set" => self.write(|x| stints::set_next(x, args)),
            "next.clear" => self.write(|x| stints::clear_next(x, args)),
            "candidates" => self.read(|x| plan::candidates(x, args)),
            "carry.list" => self.read(|x| Ok(json!({ "groups": stints::groups(&crate::book::Book::load(x)?, args["vessel"].as_i64()) }))),
            "carry.out" => self.write(|x| stints::carry_out(x, args)),
            "plan.seats" => self.read(|x| plan::by_rules(x, args)),
            "plan.make" => plan::make(self, args),
            "plan.save" => self.write(|x| stints::save_plan(x, args)),
            "certs" => self.read(|x| certs::list(x, args)),
            "stats" => self.read(certs::stats),
            "cert" => self.read(|x| certs::one(x, args)),
            "cert.save" => self.write(|x| certs::save(x, args)),
            "cert.renew" => self.write(|x| certs::renew(x, args)),
            "cert.delete" => self.write(|x| certs::delete(x, args)),
            "type.save" => self.write(|x| certs::save_type(x, args)),
            "type.delete" => self.write(|x| certs::delete_type(x, args)),
            "upload" => files::upload(&self.env(), args),
            "upload.take" => files::take(&self.env(), args),
            "copy.add" => self.write(|x| certs::add_copies(x, args)),
            "copy.read" => self.read(|x| certs::read_copy(x, args)),
            "copy.delete" => self.write(|x| certs::delete_copy(x, args)),
            "copy.export" => self.read(|x| certs::export_copy(x, args)),
            "photo.set" => self.write(|x| people::set_photo(x, args)),
            "people" => self.read(|x| people::list(x, args)),
            "person" => self.read(|x| people::one(x, args)),
            "person.save" => self.write(|x| people::save(x, args)),
            "person.delete" => self.write(|x| people::delete(x, args)),
            "vessel.save" => self.write(|x| vessels::save(x, args)),
            "vessel.delete" => self.write(|x| vessels::delete(x, args)),
            "doc.preview" => docs::preview(self, args),
            "doc.notice_text" => docs::notice_text(self, args),
            "doc.save" => docs::save(self, args),
            "export" => self.read(|x| sheet::export(x, args)),
            "read" => reader::read(self, args),
            "read.check" => self.read(|x| reader::check(x, args)),
            "read.save" => self.write(|x| reader::save(x, args)),
            "todo.make" => todo::make(self),
            "todo.done" => self.write(|x| todo::done(x, args)),
            "undo" => self.write(|x| cx::undo(x, args["token"].as_str().unwrap_or_default())),
            "sample.load" => self.write(sample::load),
            "sample.clear" => self.write(sample::clear),
            "alert.seen" => self.write(|x| {
                db::put_setting(x.c, "alert_seen", &json!(x.today.to_string()))?;
                Ok(json!({ "ok": true }))
            }),
            "settings.company" => self.write(|x| {
                let company: String = args["company"].as_str().unwrap_or_default().trim().chars().take(60).collect();
                db::put_setting(x.c, "company", &json!(company))?;
                Ok(json!({ "ok": true }))
            }),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
        }
    }

    /// Comes every minute. The day's notice goes out once, at the first one after 9 o'clock.
    fn tick(&self) -> Rpc {
        let due = !lock(&self.tidied).is_some_and(|t| t.elapsed() < TIDY_EVERY);
        if due {
            *lock(&self.tidied) = Some(std::time::Instant::now());
            files::tidy(self)?;
        }
        if self.now().hour() < 9 || !self.env().daily() {
            return Ok(Value::Null);
        }
        let day = self.today().to_string();
        let told = |x: &Cx| Ok(db::setting(x.c, "notice_day")? == json!(day));
        if self.read(told)? {
            return Ok(Value::Null);
        }
        let (certs, people) = self.read(todo::notice)?;
        if certs + people > 0 {
            db::put_setting(&self.db()?, "notice_day", &json!(day))?;
            self.host.notify("notice.daily", json!({ "certs": certs, "people": people }));
        }
        Ok(Value::Null)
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
            "tick" => self.tick(),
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
