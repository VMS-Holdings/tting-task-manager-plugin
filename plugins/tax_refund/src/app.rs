//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::calc::{self, Names};
use crate::host::Host;
use crate::model::*;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s, user};
use crate::text::Texts;
use crate::{answers, cards, claims, day, db, explain, finds, preview, reader, sample, simulate, store, tools};
use rusqlite::{Connection, TransactionBehavior};
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    /// Where the app puts files dropped on the screen.
    pub data: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Arc<Texts>,
}

/// The search for missed deductions that is running, and those the person stopped.
#[derive(Default)]
struct Turns {
    now: Option<String>,
    stopped: Vec<String>,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    turns: Mutex<Turns>,
}

/// Bytes of a file the person drops.
const FILE_BYTES: u64 = 2 * 1024 * 1024;

pub const METHODS: [&str; 26] = [
    "state", "rev", "read", "read.line", "preview.look", "preview.save", "draft.save", "panel.look", "record.save", "record.delete", "me.save", "doc.set",
    "note.save", "undo", "sample.load", "sample.clear", "sample.keep", "hide.set", "finds.run", "finds.stop", "finds.dismiss", "finds.restore",
    "simulate", "todos.keep", "todo.done", "file.read",
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App { host, env: Mutex::default(), turns: Mutex::default() })
    }

    /// For the MCP server: the same data, no app to ask. The app's language and settings were kept when it last ran.
    pub fn alone(data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let path = db::db_path(&data, None);
        let kept = |key: &str| db::open(&path).ok().and_then(|c| db::setting(&c, key).ok()).unwrap_or(Value::Null);
        let lang = kept("lang").as_str().map(String::from).or_else(|| crate::app_env("LANG")).unwrap_or_else(|| "en".into());
        let config = kept("config");
        *lock(&app.env) = Env { db: path, data, lang, config, texts: Arc::new(Texts::load(dir)) };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let app = App::new(Host::new(false));
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let db = std::env::temp_dir().join(format!("tax_refund-{}-{}-{n}", std::process::id(), day::now_ms())).join("test.sqlite");
        *lock(&app.env) = Env { data: db.parent().map(PathBuf::from).unwrap_or_default(), db, lang: lang.into(), config: json!({}), texts: Arc::new(Texts::load(Path::new(env!("CARGO_MANIFEST_DIR")))) };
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
            e.data = data;
            e.lang = h["lang"].as_str().unwrap_or("en").into();
            e.config = h["config"].clone();
            e.texts = Arc::new(Texts::load(&h["dir"].as_str().map_or_else(crate::plugin_dir, PathBuf::from)));
        }
        self.keep();
        Ok(json!({ "methods": METHODS, "tick": false, "page": false, "events": false, "tools": tools::list(false) }))
    }

    fn read_file(&self, args: &Value) -> Rpc {
        let root = self.env().data.canonicalize().map_err(|_| user("error.file"))?;
        let path = PathBuf::from(s(args, "path")).canonicalize().map_err(|_| user("error.file"))?;
        // Only what can be read as text: the plugin's own data is in the same folder.
        let text = path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["txt", "csv"].contains(&e.to_lowercase().as_str()));
        if !text {
            return Err(user("error.file_kind"));
        }
        let meta = path.metadata().ok().filter(|m| m.is_file() && path.starts_with(&root)).ok_or_else(|| user("error.file"))?;
        let bytes = if meta.len() <= FILE_BYTES { std::fs::read(&path).map_err(|_| user("error.file")) } else { Err(user("error.file_big")) };
        // The app copied the file here for this one reading.
        let _ = std::fs::remove_file(&path);
        Ok(json!({ "bytes": bytes? }))
    }

    /// What each person is called, me included, in the app's language.
    pub fn names(&self, d: &Data) -> Names {
        let e = self.env();
        calc::people(d, &e.texts, &e.lang)
    }

    /// One change in one transaction.
    pub fn write(&self, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    fn set(&self, key: &str, value: Value) -> Rpc {
        self.write(|c| {
            db::put_setting(c, key, &value)?;
            db::bump(c)?;
            Ok(Value::Null)
        })
    }

    pub fn data(&self) -> Out<Data> {
        store::load(&self.db()?)
    }

    fn state(&self) -> Rpc {
        let (e, today) = (self.env(), day::today());
        let mut db = self.db()?;
        // One moment for everything read here, though another window or a tool may be writing.
        let c = db.transaction_with_behavior(TransactionBehavior::Deferred)?;
        let mut out = json!({ "rev": db::rev(&c)?, "empty": sample::empty(&c)?, "hide": db::setting(&c, "hide")? == true, "me": store::me(&c)?, "note": store::note(&c)? });
        for (k, v) in sample::band(&c)? {
            out[k] = v;
        }
        let (d, todos) = (store::load(&c)?, store::todos(&c)?);
        let (found, fresh, dismissed, draft) = (db::setting(&c, "finds")?, cards::mark(&c)?, db::setting(&c, "dismissed")?, db::setting(&c, "draft")?);
        c.commit()?;

        let names = self.names(&d);
        let tax = calc::calc(&d);
        let say = |key: &str| e.texts.t(&e.lang, key, &[]);
        out["today"] = json!(today.to_string());
        out["phase"] = json!(day::phase(today));
        out["days_left"] = json!(day::days_left(today));
        out["result"] = explain::result(&d, &names);
        out["tax_zero"] = json!(out["result"]["tax"] == 0);
        out["me"]["unknown"] = json!(claims::unknown(&d));
        out["jobs"] = d.jobs.iter().map(|r| with(r.json(), json!({ "gross": calc::job_gross(&r.body), "held": calc::job_held(&r.body) }))).collect();
        out["sides"] = d.sides.iter().map(|r| with(r.json(), json!({ "held": calc::side_held(r.body.gross) }))).collect();
        out["side"] = calc::side_sum(&d);
        out["family"] = d.family.iter().map(|r| {
            let (basic, note) = claims::basic(&d, r.id, &names);
            with(r.json(), json!({ "label": names.get(&r.id), "basic": basic, "note": note }))
        }).collect();
        out["spends"] = d.spends.iter().map(|r| {
            let (counted, notes) = claims::spend_seen(&d, &tax, &r.body, &names);
            let label = if r.body.title.is_empty() { say(&format!("cat.{}", r.body.category.key())) } else { r.body.title.clone() };
            with(r.json(), json!({ "label": label, "who": names.get(&r.body.person), "counted": counted, "notes": notes }))
        }).collect();
        out["areas"] = claims::areas(&d);
        out["people"] = names.iter().map(|(id, name)| (id.to_string(), json!(name))).collect::<serde_json::Map<_, _>>().into();
        out["same_people"] = json!(claims::same_people(&d, &names));
        out["claims"] = json!(claims::list(&d, today, &names));
        out["docs"] = json!(claims::docs(&d, &names));
        out["todos"] = todos.iter().map(|r| {
            let late = !r.body.done && r.body.due.as_deref().and_then(day::read).is_some_and(|due| due < today);
            let saves = r.body.category.zip(r.body.amount).filter(|_| !r.body.done).map(|(cat, n)| simulate::saves(&d, cat, n));
            with(r.json(), json!({ "late": late, "saves": saves }))
        }).collect();
        out["finds"] = self.found(&d, &names, &found, &fresh);
        out["dismissed"] = dismissed.as_array().into_iter().flatten().map(|x| json!({ "claim": x["claim"], "text": x["text"] })).collect();
        out["draft"] = draft.clone();
        if draft["preview"].is_object() {
            out["draft"]["preview"] = with(draft["preview"].clone(), preview::look(self, &d, &draft["preview"]["items"]));
        }
        out["can_find"] = json!(!d.spends.is_empty() || out["note"]["text"].as_str().is_some_and(|t| !t.trim().is_empty()));
        Ok(out)
    }

    fn found(&self, d: &Data, names: &Names, found: &Value, fresh: &str) -> Value {
        let Some(cards) = found["cards"].as_array() else { return Value::Null };
        let there = |id: i64| ["job", "side", "family", "spend"].iter().any(|kind| store::body_of(d, kind, id).is_some());
        let cards = cards.iter().map(|card| {
            let mut card = card.clone();
            // What was saved for it was removed since: it can be answered again.
            if card["rec"].as_i64().is_some_and(|id| !there(id)) {
                card["done"] = json!(false);
            }
            finds::view(d, names, &card)
        });
        json!({ "by": found["by"], "stale": found["mark"] != fresh, "cards": cards.collect::<Vec<_>>() })
    }

    /// Reads without holding the database, since the model may take a while. What is saved by then is what the reading is laid over.
    fn read(&self, text: &str) -> Rpc {
        let read = reader::read(self, &self.data()?, text)?;
        Ok(preview::dress(self, &self.data()?, read))
    }

    fn look(&self, items: &Value) -> Rpc {
        let out = preview::look(self, &self.data()?, items);
        self.write(|c| {
            // Saved or thrown away while this was on its way: it does not come back.
            let mut draft = db::setting(c, "draft")?;
            if draft["preview"].is_object() {
                draft["preview"] = with(draft["preview"].take(), out.clone());
                db::put_setting(c, "draft", &draft)?;
            }
            Ok(Value::Null)
        })?;
        Ok(out)
    }

    fn find(&self, turn: String) -> Rpc {
        {
            let mut turns = lock(&self.turns);
            if turns.stopped.contains(&turn) {
                return Ok(Value::Null);
            }
            turns.now = Some(turn.clone());
        }
        let (d, note, dismissed, mark) = {
            let c = self.db()?;
            (store::load(&c)?, store::note(&c)?, db::setting(&c, "dismissed")?, cards::mark(&c)?)
        };
        let found = finds::run(self, &d, note["text"].as_str().unwrap_or_default(), &dismissed);
        let mut turns = lock(&self.turns);
        if turns.now.as_ref() != Some(&turn) {
            return Ok(Value::Null);
        }
        turns.now = None;
        let found = found?;
        self.write(|c| cards::keep_finds(c, &found, &mark))
    }

    fn stop(&self, turn: String) {
        let mut turns = lock(&self.turns);
        if turns.now.as_ref() == Some(&turn) {
            turns.now = None;
        }
        if turns.stopped.len() > 50 {
            turns.stopped.clear();
        }
        turns.stopped.push(turn);
    }

    pub fn load_sample(&self) -> Rpc {
        let e = self.env();
        self.write(|c| sample::load(c, &e.texts, &e.lang))
    }

    /// Before the sample goes: what a search still running would find is made up as well. Not inside a transaction, since a search
    /// that ends holds its turn while it writes.
    pub fn drop_find(&self) {
        lock(&self.turns).now = None;
    }

    pub fn keep_todos(&self, c: &Connection, add: &Value) -> Rpc {
        let e = self.env();
        store::keep_todos(c, add, |cat, amount| {
            let name = e.texts.t(&e.lang, &format!("cat.{}", cat.key()), &[]);
            e.texts.t(&e.lang, "todo.put", &[("name", name), ("amount", answers::won(&e.texts, &e.lang, amount))])
        })
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        match name {
            "state" => self.state(),
            "file.read" => self.read_file(args),
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)?, "today": day::today().to_string() })),
            "read" => self.read(args["text"].as_str().unwrap_or_default()),
            "read.line" => {
                let line = reader::line(self, args["line"].as_i64().unwrap_or(0), args["text"].as_str().unwrap_or_default());
                Ok(preview::dress(self, &self.data()?, json!({ "items": [line] }))["items"][0].clone())
            }
            "preview.look" => self.look(&args["items"]),
            "preview.save" => {
                let e = self.env();
                self.write(|c| preview::save(c, &e.texts, |d| self.names(d), args))
            }
            "draft.save" => self.write(|c| {
                let none = s(args, "text").is_empty() && args["preview"].is_null();
                db::put_setting(c, "draft", &if none { Value::Null } else { json!({ "text": args["text"], "preview": args["preview"] }) })?;
                Ok(Value::Null)
            }),
            "panel.look" => preview::panel(self, &self.data()?, args),
            "record.save" => self.write(|c| store::save(c, args)),
            "record.delete" => self.write(|c| store::delete(c, &store::ids(args))),
            "me.save" => self.write(|c| store::save_me(c, args)),
            "doc.set" => self.write(|c| store::set_doc(c, args)),
            "note.save" => self.write(|c| store::save_note(c, args)),
            "undo" => self.write(|c| store::undo(c, &s(args, "token"))),
            "sample.load" => self.load_sample(),
            "sample.clear" => {
                self.drop_find();
                let e = self.env();
                self.write(|c| Ok(json!({ "n": sample::clear(c, &e.texts)? })))
            }
            "sample.keep" => self.set("offer", json!("done")),
            "hide.set" => self.set("hide", json!(args["on"] == true)),
            "finds.run" => self.find(s(args, "turn")),
            "finds.stop" => {
                self.stop(s(args, "turn"));
                Ok(Value::Null)
            }
            "finds.dismiss" => self.write(|c| cards::dismiss(c, &s(args, "key"))),
            "finds.restore" => self.write(|c| cards::restore(c, args["n"].as_u64().map(|n| n as usize))),
            "simulate" => Ok(simulate::run(&self.data()?, &args["add"], day::today())),
            "todos.keep" => self.write(|c| self.keep_todos(c, &args["add"])),
            "todo.done" => self.write(|c| store::finish_todo(c, args["id"].as_i64().unwrap_or(0), args["on"] == true, args["record"] == true)),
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

/// One object over another.
pub fn with(mut under: Value, over: Value) -> Value {
    if let (Some(under), Value::Object(over)) = (under.as_object_mut(), over) {
        under.extend(over);
    }
    under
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
