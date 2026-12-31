//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::day::{self, Now};
use crate::goods::Goods;
use crate::host::Host;
use crate::list::{By, Patch};
use crate::reader::Stops;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s, user};
use crate::store::{Change, Ctx, Item};
use crate::text::Texts;
use crate::{aisles, check, db, due, list, pick, reader, sample, tools, undo};
use chrono::NaiveDateTime;
use rusqlite::{Connection, Transaction, TransactionBehavior};
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

/// Letters of an unfinished text that are kept. Far more than can be sorted, so nothing somebody wrote is cut off.
const DRAFT_MAX: usize = 100_000;

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Arc<Texts>,
    pub goods: Arc<Goods>,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    /// Set in tests: what time it is.
    pub clock: Mutex<Option<NaiveDateTime>>,
    began: Instant,
    pub stops: Stops,
}

fn load(dir: &Path) -> (Arc<Texts>, Arc<Goods>) {
    let texts = Texts::load(dir);
    let goods = Goods::load(&texts);
    (texts.into(), goods.into())
}

/// A key is matched as it was given out.
fn key(args: &Value) -> String {
    args["key"].as_str().unwrap_or_default().to_string()
}

pub const METHODS: &[&str] = &[
    "state", "rev", "undo", "draft.save", "sort", "cancel", "preview.save", "preview.line", "preview.put", "preview.discard", "add", "add.items", "suggest",
    "goods", "buy", "unbuy", "item", "edit", "remove", "find", "due.later", "due.never", "due.again", "bought.hide", "bought.forget", "aisles.add",
    "aisles.rename", "aisles.order", "aisles.delete", "aisles.reset", "sample.load", "sample.clear",
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App { host, env: Mutex::default(), clock: Mutex::default(), began: Instant::now(), stops: Stops::default() })
    }

    /// For the MCP server: the same data, no app to ask. The app's language and settings were kept when it last ran.
    pub fn alone(data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let path = db::db_path(&data, None);
        let kept = |key: &str| db::open(&path).ok().and_then(|c| db::setting(&c, key).ok()).unwrap_or(Value::Null);
        let lang = kept("lang").as_str().map(String::from).or_else(|| crate::app_env("LANG")).unwrap_or_else(|| "en".into());
        let config = kept("config");
        let (texts, goods) = load(dir);
        *lock(&app.env) = Env { db: path, lang, config, texts, goods };
        app
    }

    /// At nine in the morning of 2026-12-29.
    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let db = std::env::temp_dir().join(format!("grocery_list-{}", undo::batch())).join("test.sqlite");
        let (texts, goods) = load(Path::new(env!("CARGO_MANIFEST_DIR")));
        *lock(&app.env) = Env { db, lang: lang.into(), config: json!({}), texts, goods };
        *lock(&app.clock) = day::read_time("2026-12-29T09:00");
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
            (e.texts, e.goods) = load(&h["dir"].as_str().map_or_else(crate::plugin_dir, PathBuf::from));
        }
        self.keep();
        let methods = [METHODS, &tools::GIVES[..]].concat();
        let mut told = tools::contract();
        for (k, v) in [("methods", json!(methods)), ("tick", json!(false)), ("page", json!(false)), ("events", json!(false)), ("tools", json!(tools::list(false)))] {
            told[k] = v;
        }
        Ok(told)
    }

    pub fn now(&self) -> Now {
        lock(&self.clock).map_or_else(|| Now::read(self.began.elapsed()), Now::at)
    }

    /// One look at the file, in which nothing changes while it is read.
    pub fn read<T>(&self, look: impl FnOnce(&Ctx) -> Out<T>) -> Out<T> {
        let (c, e) = (self.db()?, self.env());
        let tx = Transaction::new_unchecked(&c, TransactionBehavior::Deferred)?;
        look(&Ctx { c: &tx, e: &e, now: self.now() })
    }

    /// One change in one transaction.
    pub fn write(&self, work: impl FnOnce(&Ctx) -> Rpc) -> Rpc {
        let (mut c, e) = (self.db()?, self.env());
        let tx = c.transaction()?;
        let out = work(&Ctx { c: &tx, e: &e, now: self.now() })?;
        tx.commit()?;
        Ok(out)
    }

    /// One change that can be taken back: the answer's `undo` becomes the batch to do it with.
    pub fn change(&self, work: impl FnOnce(&mut Change) -> Rpc) -> Rpc {
        let (mut c, e) = (self.db()?, self.env());
        let tx = c.transaction()?;
        let x = Ctx { c: &tx, e: &e, now: self.now() };
        let mut ch = Change::new(&x);
        let mut out = work(&mut ch)?;
        if ch.void {
            return Ok(out);
        }
        let batch = ch.finish()?;
        if let Some(undo) = out.get_mut("undo") {
            *undo = json!(batch);
        }
        tx.commit()?;
        Ok(out)
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        let several = |done: Vec<Item>| json!({ "n": done.len(), "name": done.first().map_or("", |i| &i.name), "undo": null });
        match name {
            "state" => self.read(list::state).map_err(|e| if e.1 == "error.storage" { user("error.load") } else { e }),
            "rev" => self.read(|x| Ok(json!({ "rev": db::rev(x.c)?, "today": day::write(x.now.today) }))),
            "undo" => self.write(|x| undo::undo(x, &s(args, "batch"))),
            "draft.save" => self.write(|x| {
                let text: String = args["text"].as_str().unwrap_or_default().chars().take(DRAFT_MAX).collect();
                x.put_draft(&text, &x.draft()?.1)?;
                Ok(json!({}))
            }),
            "sort" => reader::sort(self, args),
            "find" => reader::find(self, args),
            "cancel" => {
                self.stops.stop(&s(args, "req"));
                Ok(json!({}))
            }
            "preview.save" => self.write(|x| check::save(x, args)),
            "preview.line" => self.write(|x| check::line(x, args)),
            "preview.put" => self.change(|ch| check::put(ch, args)),
            "preview.discard" => self.write(|x| {
                x.put_draft(&x.draft()?.0, &Value::Null)?;
                db::bump(x.c)?;
                Ok(json!({}))
            }),
            "add" => self.change(|ch| list::add_text(ch, args["text"].as_str().unwrap_or_default())),
            "add.items" => self.change(|ch| list::add_items(ch, &args["items"])),
            "suggest" => self.read(|x| pick::suggest(x, args["text"].as_str().unwrap_or_default())),
            "goods" => self.read(pick::goods),
            "buy" => self.change(|ch| Ok(several(list::buy(ch, &list::ids(&args["ids"]))?))),
            "unbuy" => self.change(|ch| Ok(json!({ "name": list::unbuy(ch, list::id(args)?)?, "undo": null }))),
            "item" => self.read(|x| list::detail(x, list::id(args)?)),
            "edit" => self.change(|ch| {
                let rev = args["rev"].as_i64().filter(|_| args["force"] != true);
                Ok(list::edit(ch, list::id(args)?, rev, &Patch::read(args), args["merge"] == true, By::User)?.json())
            }),
            "remove" => self.change(|ch| Ok(several(list::remove(ch, &list::ids(&args["ids"]))?))),
            "due.later" => self.change(|ch| due::refill(ch, &key(args), "later")),
            "due.never" => self.change(|ch| due::refill(ch, &key(args), "never")),
            "due.again" => self.change(|ch| due::refill(ch, &key(args), "on")),
            "bought.hide" => self.change(|ch| Ok(json!({ "n": list::hide_bought(ch)?, "undo": null }))),
            "bought.forget" => self.write(|x| list::forget(x, &key(args)).map(|(n, name)| json!({ "n": n, "name": name }))),
            "aisles.add" => self.write(|x| aisles::add(x, &s(args, "name"))),
            "aisles.rename" => self.write(|x| aisles::rename_seen(x, &s(args, "id"), args["was"].as_str(), &s(args, "name"))),
            "aisles.order" => self.write(|x| aisles::reorder(x, &args["ids"])),
            "aisles.delete" => self.write(|x| aisles::delete(x, &s(args, "id"))),
            "aisles.reset" => self.write(aisles::reset),
            "sample.load" => self.write(sample::load),
            "sample.clear" => self.write(sample::clear),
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
