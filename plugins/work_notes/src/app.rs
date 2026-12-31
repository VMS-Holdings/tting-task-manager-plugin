//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::host::Host;
use crate::notes::{self, Book};
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, ids, list, lock, opt, s, user};
use crate::text::Texts;
use crate::{ask, body, day, db, find, organize, sample, tools};
use chrono::{Datelike, Duration, NaiveDate};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

/// How long a reading may stay unanswered before the screen stops waiting for it.
const READING_MS: i64 = (organize::TIMEOUT as i64 + 10) * 1000;
/// Text files only: a larger one holds more than one reading takes.
const FILE_BYTES: u64 = 256 * 1024;
/// More tasks than the largest widget has lines for.
const GLANCE: usize = 24;

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
    pub data: PathBuf,
    /// Another day in place of today, for pictures and checks.
    pub today: Option<NaiveDate>,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
}

pub const METHODS: [&str; 28] = [
    "state", "glance", "rev", "clock.set", "view.set", "draft.save", "read", "read.stop", "file.read", "save", "undo", "note.get", "note.add", "note.update", "note.trash", "note.restore",
    "note.purge", "note.copy", "trash.list", "task.get", "task.add", "task.update", "task.delete", "task.restore", "find", "ask", "sample.load", "sample.clear",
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
        *lock(&app.env) = Env { db: path, data, lang, config, texts: Texts::load(dir), today: None };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str, today: &str) -> Arc<Self> {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let app = App::new(Host::new(false));
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let data = std::env::temp_dir().join(format!("work_notes-{:x}-{n}-{}", day::now_ms(), std::process::id()));
        *lock(&app.env) =
            Env { db: data.join("test.sqlite"), data, lang: lang.into(), config: json!({}), texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))), today: day::read(today) };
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

    pub fn today(&self) -> NaiveDate {
        let set = lock(&self.env).today;
        set.unwrap_or_else(day::today)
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
        let methods = [&METHODS[..], &tools::GIVES[..]].concat();
        let mut told = json!({ "methods": methods, "tick": false, "page": false, "events": false, "tools": tools::list(false) });
        if let (Some(a), Value::Object(b)) = (told.as_object_mut(), tools::contract()) {
            a.extend(b);
        }
        Ok(told)
    }

    /// One change in one transaction.
    fn write(&self, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    fn state(&self) -> Rpc {
        let today = self.today();
        let mut c = self.db()?;
        let old: Vec<i64> = notes::trashed(&c)?.iter().filter(|n| notes::left(n, today) <= 0).map(|n| n.id).collect();
        if !old.is_empty() {
            let tx = c.transaction()?;
            notes::purge(&tx, &old)?;
            tx.commit()?;
        }
        let book = Book::read(&c, today)?;
        let view = book.view(&db::setting(&c, "view")?);
        let (shown, tasks) = (book.notes_in(&view["notes"]), book.tasks_in(&view["tasks"]));
        let trash = notes::trashed(&c)?.len();
        let (sample_notes, sample_tasks) = sample::count(&c)?;
        Ok(json!({
            "rev": db::rev(&c)?, "today": day::write(today), "empty": book.notes.is_empty() && book.tasks.is_empty() && trash == 0,
            "sample": { "notes": sample_notes, "tasks": sample_tasks }, "example": self.example(), "view": view,
            "notes": { "all": book.notes.len(), "rows": shown.iter().map(|n| book.note_row(n)).collect::<Vec<_>>() },
            "tasks": { "all": book.tasks.len(), "open": book.tasks.iter().filter(|t| t.status != "done").count(), "rows": tasks.iter().map(|t| book.task_row(t)).collect::<Vec<_>>(),
                "sum": book.sum(&tasks) },
            "tags": notes::counted(book.tags()), "people": notes::counted(book.people()), "owners": notes::counted(book.owners()), "trash": trash, "draft": draft(&c)?,
        }))
    }

    /// The tasks still to do, whatever the screen is filtered by, for the widget.
    fn glance(&self) -> Rpc {
        let (c, today) = (self.db()?, self.today());
        let book = Book::read(&c, today)?;
        let open: Vec<&notes::Task> = book.tasks.iter().filter(|t| t.status != "done").collect();
        let on = day::write(today);
        Ok(json!({
            "rev": db::rev(&c)?, "today": on, "tasks": book.tasks.len(), "open": open.len(), "late": open.iter().filter(|t| book.late(t)).count(),
            "due_today": open.iter().filter(|t| t.due.as_ref() == Some(&on)).count(), "rows": open.iter().take(GLANCE).map(|t| book.task_row(t)).collect::<Vec<_>>(),
        }))
    }

    /// The memo to try, with days as people of the app's language write them.
    fn example(&self) -> String {
        let e = self.env();
        let written = |d: NaiveDate| if ["es", "fr", "pt-BR"].contains(&e.lang.as_str()) { format!("{}/{}", d.day(), d.month()) } else { format!("{}/{}", d.month(), d.day()) };
        e.texts.t(&e.lang, "example.memo", &[("today", written(self.today())), ("in_ten", written(self.today() + Duration::days(10)))])
    }

    /// Reads the text into a preview. The preview is kept, so it is there when the person comes back.
    fn read(&self, args: &Value) -> Rpc {
        let text = args["text"].as_str().unwrap_or_default().to_string();
        organize::check_size(&text)?;
        let mut c = self.db()?;
        let job = organize::begin(&c, &text)?;
        let preview = organize::preview(self, &c, &text);
        let tx = c.transaction()?;
        if db::setting(&tx, "draft")?["job"] != json!(job) {
            return Ok(json!({ "stopped": true }));
        }
        db::put_setting(&tx, "draft", &json!({ "text": text, "preview": preview.as_ref().ok() }))?;
        db::bump(&tx)?;
        tx.commit()?;
        Ok(json!({ "preview": preview? }))
    }

    fn read_file(&self, args: &Value) -> Rpc {
        let root = self.env().data.canonicalize().map_err(|_| user("error.file"))?;
        let path = PathBuf::from(s(args, "path")).canonicalize().map_err(|_| user("error.file"))?;
        let meta = path.metadata().ok().filter(|m| m.is_file() && path.starts_with(&root)).ok_or_else(|| user("error.file"))?;
        let bytes = if meta.len() <= FILE_BYTES { std::fs::read(&path).map_err(|_| user("error.file")) } else { Err(user("error.too_long")) };
        // The app copied the file here for this one reading.
        let _ = std::fs::remove_file(&path);
        Ok(json!({ "bytes": bytes? }))
    }

    fn save(&self, args: &Value) -> Rpc {
        let (given, loose) = (list(args, "notes"), list(args, "tasks"));
        if given.is_empty() && loose.is_empty() {
            return Err(user("error.nothing"));
        }
        self.write(|c| {
            let made = notes::save(c, args["text"].as_str().unwrap_or_default(), given, loose, self.today()).map_err(|e| e.1)?;
            db::put_setting(c, "draft", &Value::Null)?;
            Ok(json!({ "batch": made.batch, "note_ids": made.notes, "task_ids": made.tasks, "moved": made.moved }))
        })
    }

    fn update_note(&self, args: &Value) -> Rpc {
        let id = args["id"].as_i64().unwrap_or(0);
        self.write(|c| {
            let was = notes::open(c, id)?;
            let new = args["set"]["body"].as_str().map(body::unix);
            if new.is_some_and(|new| new != was.body) && args["seen"]["body"].as_str().map(body::unix).is_some_and(|seen| seen != was.body) {
                return Ok(json!({ "conflict": true, "body": was.body }));
            }
            let now = json!({ "title": was.title, "kind": was.kind, "date": was.date, "people": was.people, "tags": was.tags, "summary": was.summary });
            let (set, theirs) = notes::settle(&args["set"], &args["seen"], &now);
            let moved = notes::update(c, id, &set, self.today())?;
            Ok(json!({ "note": notes::whole(c, id, self.today())?, "moved": moved, "theirs": theirs }))
        })
    }

    fn update_task(&self, args: &Value) -> Rpc {
        let id = args["id"].as_i64().unwrap_or(0);
        self.write(|c| {
            let was = notes::open_task(c, id)?;
            let now = json!({ "text": was.text, "status": was.status, "owner": was.owner, "due": was.due });
            let (set, theirs) = notes::settle(&args["set"], &args["seen"], &now);
            notes::update_task(c, id, &set)?;
            Ok(json!({ "theirs": theirs }))
        })
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        let today = self.today();
        let n = |n: usize| json!({ "n": n });
        match name {
            "state" => self.state(),
            "glance" => self.glance(),
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)?, "today": day::write(today) })),
            "clock.set" => {
                lock(&self.env).today = day::read(&s(args, "date"));
                Ok(Value::Null)
            }
            "view.set" => self.write(|c| Ok(db::put_setting(c, "view", &args["view"]).map(|_| Value::Null)?)),
            "draft.save" => self.write(|c| {
                let (text, preview) = (&args["text"], &args["preview"]);
                let kept = db::setting(c, "draft")?;
                // The screen may keep the same text once more while it is being read.
                if !(preview.is_null() && kept["job"].is_string() && kept["text"] == *text) {
                    let empty = opt(args, "text").is_none() && preview.is_null();
                    db::put_setting(c, "draft", &if empty { Value::Null } else { json!({ "text": text, "preview": preview }) })?;
                }
                Ok(Value::Null)
            }),
            "read" => self.read(args),
            "read.stop" => self.write(|c| {
                let kept = db::setting(c, "draft")?;
                if kept["job"].is_string() {
                    db::put_setting(c, "draft", &json!({ "text": kept["text"] }))?;
                }
                Ok(Value::Null)
            }),
            "file.read" => self.read_file(args),
            "save" => self.save(args),
            "undo" => self.write(|c| {
                let undone = notes::undo(c, &s(args, "batch"), today)?;
                if args["draft"].is_object() {
                    db::put_setting(c, "draft", &json!({ "text": args["draft"]["text"], "preview": args["draft"]["preview"] }))?;
                }
                Ok(n(undone))
            }),
            "note.get" => notes::whole(&self.db()?, args["id"].as_i64().unwrap_or(0), today)?.ok_or_else(|| user("error.gone")),
            "note.add" => self.write(|c| {
                let made = notes::save(c, "", &[args["note"].clone()], &[], today).map_err(|e| e.1)?;
                Ok(json!({ "id": made.notes[0], "batch": made.batch, "moved": made.moved }))
            }),
            "note.update" => self.update_note(args),
            "note.trash" => self.write(|c| notes::trash(c, &ids(args), today).map(n)),
            "note.restore" => self.write(|c| notes::restore(c, &ids(args)).map(n)),
            "note.purge" => self.write(|c| notes::purge(c, &ids(args)).map(n)),
            "note.copy" => {
                let e = self.env();
                Ok(json!({ "text": notes::copy(&self.db()?, args["id"].as_i64().unwrap_or(0), &e.texts, &e.lang)? }))
            }
            "trash.list" => {
                let row = |n: &notes::Note| json!({ "id": n.id, "title": n.title, "kind": n.kind, "trashed_on": n.trashed_on, "left": notes::left(n, today) });
                Ok(json!({ "rows": notes::trashed(&self.db()?)?.iter().map(row).collect::<Vec<_>>() }))
            }
            "task.add" => self.write(|c| Ok(json!({ "ids": notes::add_tasks(c, list(args, "items")).map_err(|e| e.1)? }))),
            "task.get" => {
                let c = self.db()?;
                let t = notes::open_task(&c, args["id"].as_i64().unwrap_or(0))?;
                Ok(Book::read(&c, self.today())?.task_row(&t))
            }
            "task.update" => self.update_task(args),
            "task.delete" => self.write(|c| Ok(json!({ "removed": notes::delete_tasks(c, &ids(args))? }))),
            "task.restore" => self.write(|c| Ok(json!({ "ids": notes::restore_tasks(c, list(args, "removed"))? }))),
            "find" => {
                let c = self.db()?;
                let look = if args["question"] == true { find::for_question } else { find::find };
                look(&c, &Book::read(&c, today)?, args["text"].as_str().unwrap_or_default())
            }
            "ask" => ask::ask(self, &self.db()?, args),
            "sample.load" => {
                let e = self.env();
                self.write(|c| Ok(json!({ "added": sample::load(c, &e.texts, &e.lang, today)? })))
            }
            "sample.clear" => self.write(|c| sample::clear(c).map(|(notes, tasks)| json!({ "notes": notes, "tasks": tasks }))),
            _ if tools::GIVES.contains(&name) => tools::call(self, name, args, None, false),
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

fn draft(c: &Connection) -> Rpc {
    let d = db::setting(c, "draft")?;
    if d.is_null() {
        return Ok(d);
    }
    let reading = d["job"].is_string() && day::now_ms() - d["at"].as_i64().unwrap_or(0) < READING_MS;
    Ok(json!({ "text": d["text"], "preview": d["preview"], "reading": reading }))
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
