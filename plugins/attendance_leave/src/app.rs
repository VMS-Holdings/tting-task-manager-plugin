//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::book::Stage;
use crate::host::Host;
use crate::record::{self, Rec};
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, user};
use crate::text::Texts;
use crate::{book, contract, day, db, draft, export, form, hr, leave, reader, review, sample, setup, staff, state, tools};
use chrono::NaiveDateTime;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Default, Clone)]
pub struct Env {
    /// The plugin's own folder.
    pub data: PathBuf,
    pub db: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    /// The readings that have a thread in this process.
    pub reading: Mutex<HashSet<String>>,
    /// By month: the run on its way, or none for one that failed.
    pub reviews: Mutex<HashMap<String, Option<String>>>,
    /// In place of the computer's clock.
    #[cfg(test)]
    pub clock: Mutex<Option<NaiveDateTime>>,
}

pub const METHODS: &[&str] = &[
    "state", "rev", "record.save", "record.delete", "record.restore", "staff.save", "staff.peek", "staff.delete", "leave.check", "leave.save", "leave.approve", "leave.decide", "adjust.save",
    "adjust.delete", "adjust.restore", "holiday.save", "holiday.delete", "seen", "settings.save", "input.save", "read", "read.file", "read.stop", "read.resume", "draft.set",
    "draft.link", "draft.drop", "draft.clear", "draft.apply", "undo", "review", "export", "sample.load", "sample.clear", "hr.read", "hr.take",
];

/// `rev` is what the screen was drawn from. When something was changed since, nothing is done: the screen reads again and brings it in.
fn since(c: &Connection, args: &Value, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
    if args["rev"].is_i64() && args["rev"] != db::rev(c)? { Ok(json!({ "stale": true })) } else { work(c) }
}

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App {
            host,
            env: Mutex::default(),
            reading: Mutex::default(),
            reviews: Mutex::default(),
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
        *lock(&app.env) = Env { data, db: path, lang, config, texts: Texts::load(dir) };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let data = std::env::temp_dir().join(format!("attendance_leave-{}", day::batch()));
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

    /// Read once for each request and handed on, so that nothing changes at midnight halfway through.
    pub fn now(&self) -> NaiveDateTime {
        #[cfg(test)]
        if let Some(t) = *lock(&self.clock) {
            return t;
        }
        day::now()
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
        let mut out = contract::all();
        out["methods"] = json!([METHODS, &contract::GIVES[..]].concat());
        for (k, v) in [("tick", false), ("page", false), ("events", false)] {
            out[k] = json!(v);
        }
        Ok(out)
    }

    /// One change in one transaction. An open screen learns of it, unless nothing was changed.
    pub fn write(&self, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&tx)?;
        if out["bad"].is_null() && out["stale"].is_null() {
            db::bump(&tx)?;
        }
        tx.commit()?;
        Ok(out)
    }

    /// A change that can be looked at before it is made: with `dry` nothing is kept.
    fn weigh(&self, args: &Value, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        if args["dry"] == true { since(&self.db()?, args, work) } else { self.write(|c| since(c, args, work)) }
    }

    fn rev(&self, now: NaiveDateTime) -> Rpc {
        let c = self.db()?;
        Ok(json!({ "rev": db::rev(&c)?, "today": day::write(now.date()), "reading": reader::is_reading(self, &c)?, "reviewing": review::is_running(self) }))
    }

    pub fn call(self: &Arc<Self>, name: &str, args: &Value) -> Rpc {
        let now = self.now();
        let e = self.env();
        let say = |key: &str| e.texts.t(&e.lang, key, &[]);
        let id = |k: &str| args[k].as_i64().ok_or(user("error.gone"));
        let ok = || Ok(json!({ "ok": true }));
        match name {
            "state" => state::read(self, args, now),
            "rev" => self.rev(now),
            "record.save" => self.write(|c| since(c, args, |c| save_record(c, args, now))),
            "record.delete" => self.write(|c| {
                let was = form::date(&args["day"]).map_or(Ok(None), |d| record::get(c, id("staff")?, d))?.ok_or(user("error.gone"))?;
                record::delete(c, was.staff, was.day)?;
                Ok(json!({ "removed": was.raw() }))
            }),
            "record.restore" => self.write(|c| {
                let r = Rec::from_raw(&args["removed"]).ok_or(user("error.failed"))?;
                // What was written there since then stays.
                if book::Book::load(c)?.person(r.staff).is_none() || record::get(c, r.staff, r.day)?.is_some() {
                    return Err(user("error.gone"));
                }
                record::put(c, &r)?;
                ok()
            }),
            "staff.save" => self.weigh(args, |c| staff::save(c, args, now, &say("sample.used_note"))),
            "staff.peek" => staff::peek(&self.db()?, args, now),
            "staff.delete" => self.write(|c| staff::delete(c, id("id")?)),
            "leave.check" => leave::peek(&self.db()?, args, now),
            "leave.save" => self.write(|c| since(c, args, |c| leave::save(c, args, now, Stage::Pending))),
            // A method of its own: the assistant may ask for leave on the screen, and a person says yes to it.
            "leave.approve" => self.write(|c| since(c, args, |c| leave::save(c, args, now, Stage::Approved))),
            "leave.decide" => self.write(|c| since(c, args, |c| leave::decide_all(c, args))),
            "adjust.save" => self.write(|c| setup::save_adjustment(c, args)),
            "adjust.delete" => self.write(|c| setup::delete_adjustment(c, id("id")?)),
            "adjust.restore" => self.write(|c| setup::restore_adjustment(c, &args["removed"])),
            "holiday.save" => self.weigh(args, |c| setup::save_holidays(c, args, now, &e.lang)),
            "holiday.delete" => self.weigh(args, |c| setup::delete_holiday(c, args, now)),
            "seen" => self.write(|c| setup::seen(c, args["id"].as_str().unwrap_or_default(), args["on"] != false)),
            "settings.save" => self.weigh(args, |c| setup::save_rules(c, args, now)),
            // Not told to the screen: it is what the person is typing there.
            "input.save" => reader::save_box(self, args),
            "read" => reader::read(self, args, now),
            "read.file" => reader::read_file(self, args, now),
            "read.stop" => self.write(reader::stop),
            "read.resume" => reader::resume(self, now),
            "draft.set" => self.write(|c| draft::set(c, args)),
            "draft.link" => self.write(|c| draft::link(c, args)),
            "draft.drop" => self.write(|c| draft::drop_rows(c, args)),
            "draft.clear" => self.write(draft::clear),
            "draft.apply" => self.write(|c| {
                reader::not_reading(self, c)?;
                draft::apply(c, args, now)
            }),
            "undo" => self.write(draft::undo),
            "review" => review::start(self, args),
            "export" => export::write(self, args, now),
            "sample.load" => self.write(|c| sample::load(c, &e.texts, &e.lang, now)),
            "sample.clear" => self.clear_sample(),
            "hr.read" => hr::read(self, now),
            "hr.take" => self.weigh(args, |c| hr::take(c, args, now)),
            _ if contract::GIVES.contains(&name) => tools::call(self, name, args, None, false),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
        }
    }

    pub fn clear_sample(&self) -> Rpc {
        // First, so that an answer on its way does not come in after the clearing.
        review::forget(self);
        self.write(sample::clear)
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

/// The whole day as it stands in the panel.
fn save_record(c: &Connection, args: &Value, now: NaiveDateTime) -> Rpc {
    let b = book::Book::load(c)?;
    let staff = args["staff"].as_i64().filter(|id| b.person(*id).is_some()).ok_or(user("error.gone"))?;
    match record::read(staff, args, now) {
        Err(bad) => Ok(json!({ "bad": bad })),
        Ok(r) => {
            let sample = record::get(c, staff, r.day)?.is_some_and(|w| w.sample);
            record::put(c, &Rec { sample, ..r })?;
            Ok(json!({ "ok": true }))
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
