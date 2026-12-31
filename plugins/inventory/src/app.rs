//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s, user};
use crate::text::Texts;
use crate::{attrs, clock, codes, db, drafts, export, files, glance, history, import, items, partners, reader, safety, sample, summary, tools, txs};
use rusqlite::Connection;
use serde_json::{Value, json};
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

/// What every action works with: the file, the moment, the language.
pub struct Cx<'a> {
    pub c: &'a Connection,
    pub now: i64,
    pub env: &'a Env,
}

impl Cx<'_> {
    pub fn say(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.env.texts.t(&self.env.lang, key, vars)
    }
}

/// An answer that asks or refuses instead of saving. Nothing of it stays.
pub fn refused(answer: &Value) -> bool {
    ["errors", "conflict", "dup", "ask", "blocked", "already", "changed"].iter().any(|k| answer.get(k).is_some())
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
}

pub const METHODS: [&str; 51] = [
    "state", "rev", "photos", "item.get", "item.save", "item.codes", "items.delete", "items.restore",
    "items.deleted", "item.log", "items.bulk_set", "items.add_many", "attrs.save", "attrs.order", "attrs.delete", "partner.save",
    "partners.delete", "partners.restore", "files.add", "file.data", "file.save", "tx.list", "tx.get", "tx.check",
    "tx.save", "tx.delete", "tx.revert", "drafts.list", "draft.save", "drafts.delete", "drafts.finish", "summary",
    "safety.save", "safety.suggest", "alarm.save", "alarm.test", "read.text", "import.read", "import.map", "import.check",
    "import.apply", "import.template", "fill.suggest", "fill.apply", "export", "export.pdf", "ui.save", "sample.load",
    "sample.info", "sample.clear", "glance",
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
        if let Err(e) = app.quietly(clock::now(), sample::first_open) {
            eprintln!("first open: {e:?}");
        }
        app
    }

    /// With a file and a folder of its own.
    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        let app = App::new(Host::new(false));
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let data = std::env::temp_dir().join(format!("inventory-{}", std::process::id())).join(n.to_string());
        let _ = std::fs::remove_dir_all(&data);
        *lock(&app.env) = Env { db: data.join("test.sqlite"), data, lang: lang.into(), config: json!({}), texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))) };
        app.quietly(clock::now(), sample::first_open).unwrap();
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

    pub fn read(&self, work: impl FnOnce(&Cx) -> Rpc) -> Rpc {
        let env = self.env();
        work(&Cx { c: &self.db()?, now: clock::now(), env: &env })
    }

    /// One transaction. Counted as a change, unless the answer refuses.
    pub fn write(&self, work: impl FnOnce(&Cx) -> Rpc) -> Rpc {
        let env = self.env();
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&Cx { c: &tx, now: clock::now(), env: &env })?;
        if !refused(&out) {
            db::bump(&tx)?;
            tx.commit()?;
        }
        Ok(out)
    }

    /// One transaction for what the screen does not show.
    pub fn quietly<T>(&self, now: i64, work: impl FnOnce(&Cx) -> Out<T>) -> Out<T> {
        let env = self.env();
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&Cx { c: &tx, now, env: &env })?;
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
            e.lang = h["lang"].as_str().unwrap_or("en").into();
            e.config = h["config"].clone();
            e.data = data;
            e.texts = Texts::load(&h["dir"].as_str().map_or_else(crate::plugin_dir, PathBuf::from));
        }
        self.keep();
        self.quietly(clock::now(), |cx| {
            sample::first_open(cx)?;
            files::sweep(cx)
        })?;
        let methods = [&METHODS[..], &tools::GIVES[..]].concat();
        let mut answer = tools::contract();
        for (k, v) in [("methods", json!(methods)), ("tick", json!(true)), ("page", json!(false)), ("events", json!(false)), ("tools", json!(tools::list(false)))] {
            answer[k] = v;
        }
        Ok(answer)
    }

    pub fn call(&self, name: &str, a: &Value) -> Rpc {
        match name {
            "state" => self.read(state),
            "rev" => self.read(|cx| Ok(json!({ "rev": db::rev(cx.c)?, "today": clock::day(cx.now).to_string() }))),
            "photos" => self.read(|cx| items::photos(cx, a)),
            "item.get" => self.read(|cx| items::get(cx, a)),
            "item.save" => self.write(|cx| items::save(cx, a)),
            "item.codes" => self.read(|cx| codes::give(cx, a)),
            "items.delete" => self.write(|cx| items::delete(cx, a)),
            "items.restore" => self.write(|cx| items::restore(cx, a)),
            "items.deleted" => self.read(items::deleted),
            "item.log" => self.read(|cx| items::log(cx, a)),
            "items.bulk_set" => self.write(|cx| items::bulk_set(cx, a)),
            "items.add_many" => self.write(|cx| items::add_many(cx, a, items::MANY)),
            "attrs.save" => self.write(|cx| attrs::save(cx, a)),
            "attrs.order" => self.write(|cx| attrs::order(cx, a)),
            "attrs.delete" => self.write(|cx| attrs::delete(cx, a)),
            "partner.save" => self.write(|cx| partners::save(cx, a)),
            "partners.delete" => self.write(|cx| partners::mark(cx, a, Some(cx.now))),
            "partners.restore" => self.write(|cx| partners::mark(cx, a, None)),
            "files.add" => self.quietly(clock::now(), |cx| files::add(cx, a)),
            "file.data" => self.read(|cx| files::data(cx, a)),
            "file.save" => self.read(|cx| files::take_out(cx, a)),
            "tx.list" => self.read(|cx| history::list(cx, a)),
            "tx.get" => self.read(|cx| txs::view(cx, a["id"].as_i64().unwrap_or_default(), a["version"].as_i64())),
            "tx.check" => self.read(|cx| txs::check(cx, a)),
            "tx.save" => self.write(|cx| txs::save(cx, a)),
            "tx.delete" => self.write(|cx| txs::delete(cx, a)),
            "tx.revert" => self.write(|cx| txs::revert(cx, a)),
            "drafts.list" => self.read(|cx| drafts::list(cx, a)),
            "draft.save" => self.write(|cx| drafts::save(cx, a)),
            "drafts.delete" => self.write(|cx| drafts::delete(cx, a)),
            "drafts.finish" => self.write(|cx| drafts::finish(cx, a)),
            "summary" => self.read(|cx| summary::make(cx, a)),
            "safety.save" => self.write(|cx| safety::save(cx, a)),
            "safety.suggest" => self.read(|cx| safety::suggest(self, cx, a)),
            "alarm.save" => self.write(|cx| safety::save_alarm(cx, a)),
            "alarm.test" => self.read(|cx| safety::test_alarm(self, cx)),
            "read.text" => self.read(|cx| reader::read(self, cx, a)),
            "import.read" => self.read(|cx| import::read(cx, a)),
            "import.map" => self.read(|cx| import::map(self, cx, a)),
            "import.check" => self.read(|cx| import::check(cx, a)),
            "import.apply" => self.write(|cx| import::apply(cx, a)),
            "import.template" => self.read(|cx| import::template(cx, a)),
            "fill.suggest" => self.read(|cx| reader::fill(self, cx, a)),
            "fill.apply" => self.write(|cx| reader::fill_apply(cx, a)),
            "export" => self.read(|cx| export::make(cx, a)),
            "export.pdf" => self.read(|cx| export::paper(cx, a)),
            "ui.save" => self.quietly(clock::now(), |cx| save_ui(cx, a)),
            "sample.load" => self.write(sample::load),
            "sample.info" => self.read(sample::info),
            "sample.clear" => self.write(sample::clear),
            "glance" => self.read(glance::make),
            _ if tools::GIVES.contains(&name) => tools::call(self, name, a, None, false),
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
            "tick" => {
                safety::tick(self, clock::now())?;
                Ok(Value::Null)
            }
            "page" => Ok(Value::Null),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {method}"))),
        }
    }
}

/// Everything the pages stand on, read in one go.
fn state(cx: &Cx) -> Rpc {
    let c = cx.c;
    let shelf = items::Shelf::load(cx, items::Which::Live)?;
    let mut used = std::collections::HashMap::new();
    shelf.items.iter().flat_map(|i| i.values.keys()).for_each(|a| *used.entry(*a).or_insert(0) += 1);
    let attrs: Vec<Value> = shelf.attrs.iter().map(|a| json!({ "id": a.id, "name": a.name, "kind": a.kind, "pos": a.pos, "used": used.get(&a.id).copied().unwrap_or(0) })).collect();
    let mut counts = safety::counts(&shelf);
    counts["txs"] = json!(db::count(c, "SELECT COUNT(*) FROM txs WHERE deleted_at IS NULL", [])?);
    counts["drafts"] = json!({ "in": 0, "out": 0, "adjust": 0 });
    for (kind, n) in db::all(c, "SELECT kind, COUNT(*) FROM drafts GROUP BY kind", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        counts["drafts"][kind] = json!(n);
    }
    let ui = db::setting(c, "ui")?;
    Ok(json!({
        "rev": db::rev(c)?, "items": shelf.items.iter().map(|i| shelf.json(i)).collect::<Vec<_>>(), "attrs": attrs, "partners": partners::list(c)?, "tags": history::tags(c)?, "counts": counts,
        "sample": sample::there(cx)?, "ui": if ui.is_object() { ui } else { json!({}) }, "alarm": safety::alarm(c)?,
    }))
}

/// How a person left the screen: columns, rows on a page, the menu.
fn save_ui(cx: &Cx, args: &Value) -> Rpc {
    let key = s(args, "key");
    if key.is_empty() || key.len() > 40 || args["value"].to_string().len() > 20_000 {
        return Err(user("error.failed"));
    }
    let mut ui = db::setting(cx.c, "ui")?;
    if !ui.is_object() {
        ui = json!({});
    }
    ui[key] = args["value"].clone();
    db::put_setting(cx.c, "ui", &ui)?;
    Ok(json!({}))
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
