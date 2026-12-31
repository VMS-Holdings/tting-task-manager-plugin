//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::book::Book;
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, user};
use crate::text::Texts;
use crate::{db, export, files, finish, hours, notice, plan, queries, reader, report, sample, spread, tools, writes};
use chrono::{NaiveDate, NaiveTime};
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
    /// The folder of the plugin's own files.
    pub data: PathBuf,
    /// Tests set the day and the time. Otherwise they are this computer's.
    pub today: Option<NaiveDate>,
    pub time: Option<NaiveTime>,
}

/// Who changes something. What the assistant does is marked in the list of changes.
#[derive(Clone)]
pub struct Who {
    pub name: String,
    pub ai: bool,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    /// What `book` read last.
    pub kept: Mutex<Option<Arc<Book>>>,
}

pub const METHODS: [&str; 81] = [
    "state", "rev", "overview", "view.save", "settings.save", "ranks.save", "depts.save", "sample.load", "sample.preview", "sample.clear",
    "jobs.list", "job.get", "job.save", "job.delete", "due.preview", "complete.preview", "complete", "completion.get", "completion.edit", "completion.undo",
    "completion.approve", "completion.back", "move.ask", "move.decide", "history.list", "hours.list", "hours.get", "hours.monthly", "hours.save", "hours.delete",
    "vessel.save", "vessel.delete", "parts.tree", "part.get", "part.save", "part.move", "part.flags", "part.delete", "copy.parts", "defs.list",
    "def.get", "def.save", "def.apply", "def.delete", "delete.preview", "plan.year", "plan.month", "stay.save", "stay.delete", "stay.restore",
    "comment.add", "comment.delete", "comment.restore", "file.put", "file.add", "file.get", "file.delete", "file.restore", "report.overdue", "report.critical",
    "report.conditions", "changes.list", "export", "print", "read.log", "log.save", "read.sheet", "sheet.save", "sheet.undo", "read.order",
    "read.summary", "read.checklist", "stay.list", "vessel.get", "comments.list", "apply.preview", "copy.preview", "flags.preview", "hours.check", "move.preview",
    "notice.check",
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App { host, env: Mutex::default(), kept: Mutex::default() })
    }

    /// For the MCP server: the same data, no app to ask. The app's language and settings were kept when it last ran.
    pub fn alone(data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let path = db::db_path(&data, None);
        let kept = |key: &str| db::open(&path).ok().and_then(|c| db::setting(&c, key).ok()).unwrap_or(Value::Null);
        let lang = kept("lang").as_str().map(String::from).or_else(|| crate::app_env("LANG")).unwrap_or_else(|| "en".into());
        let config = kept("config");
        *lock(&app.env) = Env { db: path, lang, config, texts: Texts::load(dir), data, today: None, time: None };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let data = std::env::temp_dir().join(format!("planned_maintenance-{}", crate::store::batch()));
        let texts = Texts::load(Path::new(env!("CARGO_MANIFEST_DIR")));
        *lock(&app.env) = Env { db: data.join("test.sqlite"), lang: lang.into(), config: json!({}), texts, data, today: NaiveDate::from_ymd_opt(2026, 12, 30), time: None };
        app
    }

    pub fn env(&self) -> Env {
        lock(&self.env).clone()
    }

    pub fn db(&self) -> Out<Connection> {
        let path = lock(&self.env).db.clone();
        let mut c = db::open(&path)?;
        crate::store::begin(&mut c)?;
        Ok(c)
    }

    pub fn model(&self) -> String {
        lock(&self.env).config["model"].as_str().unwrap_or("auto").to_string()
    }

    pub fn today(&self) -> NaiveDate {
        lock(&self.env).today.unwrap_or_else(|| chrono::Local::now().date_naive())
    }

    pub fn time(&self) -> NaiveTime {
        lock(&self.env).time.unwrap_or_else(|| chrono::Local::now().time())
    }

    #[cfg(test)]
    pub fn set_now(&self, today: NaiveDate, time: NaiveTime) {
        let mut e = lock(&self.env);
        (e.today, e.time) = (Some(today), Some(time));
    }

    /// Does the work and forgets it: what a change would do, or what is wrong with it.
    pub fn dry(&self, work: impl FnOnce(&Connection, &Who) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let who = Who { name: String::new(), ai: false };
        work(&tx, &who)
    }

    /// One change in one transaction. `args._ai`: the assistant does it. `args._rev`: only if nothing was saved since.
    /// An answer with `bad`, `conflict` or `gone` saves nothing.
    pub fn write(&self, args: &Value, work: impl FnOnce(&Connection, &Who) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        if args["_rev"].as_i64().is_some_and(|rev| db::rev(&tx).unwrap_or(-1) != rev) {
            return Err(user("error.changed"));
        }
        let who = Who { name: crate::store::me(&tx, &self.env())?, ai: args["_ai"] == true };
        let out = work(&tx, &who)?;
        if ["bad", "conflict", "gone"].iter().any(|k| !out[*k].is_null()) {
            return Ok(out);
        }
        db::bump(&tx)?;
        tx.commit()?;
        // Reads it anew, which also keeps the numbers of the day.
        let _ = self.book();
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
        *lock(&self.kept) = None;
        self.keep();
        let mut out = tools::told_to_app();
        (out["methods"], out["tick"], out["page"], out["events"]) = (json!(METHODS.as_slice()), json!(true), json!(false), json!(false));
        Ok(out)
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        match name {
            "file.put" => files::put(self, args),
            "file.add" => files::add(self, args),
            "file.get" => files::get(self, args),
            "file.delete" => files::delete(self, args),
            "file.restore" => files::restore(self, args),
            "export" => export::xlsx(self, args),
            "print" => export::print(self, args),
            "read.log" => reader::log(self, args),
            "read.sheet" => reader::sheet(self, args),
            "read.order" => reader::order(self, args),
            "read.summary" => reader::summary(self, args),
            "read.checklist" => reader::checklist(self, args),
            "state" => queries::state(self),
            "rev" => queries::rev(self),
            "overview" => queries::overview(self),
            "vessel.get" => queries::vessel(self, args),
            "jobs.list" => queries::jobs(self, args),
            "job.get" => queries::job(self, args),
            "parts.tree" => queries::parts(self, args),
            "part.get" => queries::part(self, args),
            "defs.list" => queries::defs(self, args),
            "def.get" => queries::def(self, args),
            "comments.list" => queries::comments(self, args),
            "flags.preview" => queries::flags_preview(self, args),
            "delete.preview" => queries::delete_preview(self, args),
            "history.list" => report::history(self, args),
            "completion.get" => report::completion(self, args),
            "report.overdue" => report::overdue(self, args),
            "report.critical" => report::critical(self, args),
            "report.conditions" => report::conditions(self, args),
            "changes.list" => report::changes(self, args),
            "plan.year" => plan::year(self, args),
            "plan.month" => plan::month(self, args),
            "stay.list" => plan::stays(self, args),
            "due.preview" => plan::due_preview(self, args),
            "hours.list" => hours::list(self, args),
            "hours.get" => hours::get(self, args),
            "hours.monthly" => hours::monthly(self, args),
            "hours.check" => hours::check(self, args),
            "hours.save" => hours::save(self, args),
            "hours.delete" => hours::delete(self, args),
            "complete.preview" => finish::complete_preview(self, args),
            "complete" => finish::complete(self, args),
            "completion.edit" => finish::edit(self, args),
            "completion.undo" => finish::undo(self, args),
            "completion.approve" => finish::approve(self, args),
            "completion.back" => finish::send_back(self, args),
            "move.preview" => finish::move_preview(self, args),
            "move.ask" => finish::ask_move(self, args),
            "move.decide" => finish::decide_move(self, args),
            "log.save" => finish::log(self, args),
            "apply.preview" => spread::preview(self, args),
            "def.apply" => spread::apply(self, args),
            "copy.preview" => spread::copy_preview(self, args),
            "copy.parts" => spread::copy(self, args),
            "sheet.save" => spread::sheet(self, args),
            "sheet.undo" => spread::undo(self, args),
            "vessel.save" => writes::save_vessel(self, args),
            "vessel.delete" => writes::delete_vessel(self, args),
            "part.save" => writes::save_part(self, args),
            "part.move" => writes::move_part(self, args),
            "part.flags" => writes::spread_flags(self, args),
            "part.delete" => writes::delete_part(self, args),
            "def.save" => writes::save_def(self, args),
            "def.delete" => writes::delete_def(self, args),
            "job.save" => writes::save_job(self, args),
            "job.delete" => writes::delete_job(self, args),
            "stay.save" => writes::save_stay(self, args),
            "stay.delete" => writes::delete_stay(self, args),
            "stay.restore" => writes::restore_stay(self, args),
            "comment.add" => writes::add_comment(self, args),
            "comment.delete" => writes::delete_comment(self, args),
            "comment.restore" => writes::restore_comment(self, args),
            "settings.save" => writes::save_settings(self, args),
            "ranks.save" => writes::save_ranks(self, args),
            "depts.save" => writes::save_depts(self, args),
            "view.save" => writes::save_view(self, args),
            "sample.load" => sample::load(self, args),
            "sample.preview" => sample::preview(self),
            "sample.clear" => sample::clear(self, args),
            "notice.check" => notice::check(self),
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
            "tick" => notice::check(self).map(|_| Value::Null),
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
