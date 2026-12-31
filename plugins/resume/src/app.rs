//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::edit::{self, Edit, No};
use crate::host::Host;
use crate::ops::{self, How, PLAIN};
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s, user};
use crate::text::Texts;
use crate::{ai, chat, dates, db, exchange, export, import, lint, paper, show, store, tools};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    pub data: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
}

pub const METHODS: &[&str] = &[
    "rev", "state", "view.set", "thumbs", "create", "about.save", "duplicate", "delete", "sample.load", "sample.clear", "open", "contact.save", "summary.save",
    "entry.save", "entry.move", "entry.hide", "entry.delete", "section.save", "order.save", "look.save", "fit", "undo", "redo", "draft.put", "draft.drop",
    "date.read", "date.check", "lint", "paper", "templates", "versions", "version.restore", "photo.get", "photo.put", "photo.delete", "export.check", "export",
    "import.read", "import.save", "ai.next", "ai.many", "ai.rewrite", "ai.summary", "ai.skills", "ai.chat", "ai.apply", "ai.spell", "experiences.read", "experiences.take",
    "glance",
];

/// What was typed and not saved, as the form keeps it.
const DRAFT_MAX: usize = 300_000;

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
        paper::init(dir);
        *lock(&app.env) = Env { db: path, data, lang, config, texts: Texts::load(dir) };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let data = std::env::temp_dir().join(format!("resume-{}-{}-{n}", std::process::id(), store::now()));
        std::fs::create_dir_all(&data).unwrap();
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let app = App::new(Host::new(false));
        crate::tests::fonts();
        *lock(&app.env) = Env { db: data.join("test.sqlite"), data, lang: lang.into(), config: json!({}), texts: Texts::load(dir) };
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
            export::sweep(&data);
            e.db = db::db_path(&data, h["db_path"].as_str());
            e.data = data;
            e.lang = h["lang"].as_str().unwrap_or("en").into();
            e.config = h["config"].clone();
            let dir = h["dir"].as_str().map_or_else(crate::plugin_dir, PathBuf::from);
            paper::init(&dir);
            e.texts = Texts::load(&dir);
        }
        self.keep();
        let methods = [METHODS, &tools::GIVES[..]].concat();
        let mut told = tools::contract();
        told["methods"] = json!(methods);
        told["tools"] = json!(tools::list(false));
        for no in ["tick", "page", "events"] {
            told[no] = json!(false);
        }
        Ok(told)
    }

    /// One change in one transaction.
    pub fn write<T>(&self, work: impl FnOnce(&Connection) -> Edit<T>) -> Edit<T> {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    /// The resume after a change, the way every saving method answers.
    fn saved(&self, id: i64, new: Option<i64>) -> Edit<Value> {
        let mut out = json!({ "ok": true, "open": show::open(&self.db()?, id, &self.env().texts)? });
        if let Some(n) = new {
            out["id"] = json!(n);
        }
        Ok(out)
    }

    /// One change of one resume.
    fn edit(&self, args: &Value, how: How, work: impl FnOnce(&mut crate::doc::Doc) -> Edit<ops::Did>) -> Edit<Value> {
        let id = number(args, "id");
        let (_, new) = self.write(|c| ops::change(c, id, how, work))?;
        self.saved(id, new)
    }

    /// A form saved: what was typed there is no draft any more.
    fn form(&self, args: &Value, draft: &str, work: impl FnOnce(&mut crate::doc::Doc) -> Edit<ops::Did>) -> Edit<Value> {
        let id = number(args, "id");
        let (_, new) = self.write(|c| {
            let did = ops::change(c, id, PLAIN, work)?;
            store::drop_draft(c, id, draft)?;
            Ok(did)
        })?;
        self.saved(id, new)
    }

    fn list_call(&self, name: &str, args: &Value) -> Edit<Value> {
        let id = number(args, "id");
        let env = self.env();
        Ok(match name {
            "rev" => {
                let c = self.db()?;
                json!({ "rev": db::rev(&c)?, "typed": store::typed(&c)? })
            }
            "glance" => show::glance(&self.db()?)?,
            "state" => show::state(&self.db()?)?,
            "view.set" => self.write(|c| {
                let mut view = store::view(c)?;
                view.insert(s(args, "key"), args["value"].clone());
                db::put_setting(c, "view", &view.into())?;
                Ok(json!({}))
            })?,
            "thumbs" => {
                let ids: Vec<i64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
                show::thumbs(&self.db()?, &ids)?
            }
            "create" => json!({ "ok": true, "id": self.write(|c| ops::create(c, args, &env.lang))? }),
            "duplicate" => json!({ "ok": true, "id": self.write(|c| ops::duplicate(c, id, &env))? }),
            "delete" => {
                self.write(|c| Ok(store::delete(c, id)?))?;
                json!({ "ok": true })
            }
            "sample.load" => json!({ "id": self.write(|c| ops::load_sample(c, &env))?.0 }),
            "sample.clear" => json!({ "n": self.write(|c| Ok(ops::clear_sample(c)?))? }),
            _ => return Err(Fault(NOT_FOUND, format!("method not found: {name}")).into()),
        })
    }

    fn edit_call(&self, name: &str, args: &Value) -> Edit<Value> {
        let id = number(args, "id");
        let (kind, entry) = (s(args, "section"), number(args, "entry"));
        let part = format!("{kind}/{entry}");
        match name {
            "about.save" => self.edit(args, PLAIN, |d| edit::save_about(d, args).map(|()| ("about".into(), None))),
            "contact.save" => self.form(args, "contact", |d| edit::save_contact(d, args).map(|()| ("contact".into(), None))),
            "summary.save" => self.form(args, "summary", |d| edit::save_summary(d, args).map(|()| ("summary".into(), None))),
            "entry.save" => {
                let draft = args["entry"].as_i64().map_or_else(|| format!("{kind}/new"), |_| part);
                self.form(args, &draft, |d| edit::save_entry(d, args).map(|id| (format!("{kind}/{id}"), args["entry"].is_null().then_some(id))))
            }
            "entry.move" => self.edit(args, PLAIN, |d| edit::move_entry(d, &kind, entry, number(args, "to").max(0) as usize).map(|()| (part, None))),
            "entry.hide" => self.edit(args, PLAIN, |d| {
                edit::entry(d, &kind, entry)?.hidden = args["hidden"].as_bool().unwrap_or(true);
                Ok((part, None))
            }),
            "entry.delete" => self.form(args, &part, |d| edit::delete_entry(d, &kind, entry).map(|()| (part.clone(), None))),
            "experiences.take" => {
                let kept = exchange::kept(&self.db()?)?;
                self.edit(args, PLAIN, |d| exchange::take(d, &kept, &args["rows"]).map(|new| (format!("experience/{}", new[0]), Some(new[0]))))
            }
            "section.save" => self.edit(args, PLAIN, |d| {
                let usual = self.env().texts.t(&d.about.lang, &format!("paper.{kind}"), &[]);
                edit::save_section(d, &kind, args, &usual).map(|()| (kind.clone(), None))
            }),
            "order.save" => self.edit(args, PLAIN, |d| {
                if args["reset"] == true {
                    edit::usual_order(d);
                } else {
                    edit::order(d, &args["order"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>());
                }
                Ok(("order".into(), None))
            }),
            "look.save" => {
                self.write(|c| ops::look(c, id, &args["look"], args["group"].as_str().unwrap_or_default()))?;
                self.saved(id, None)
            }
            "fit" => match self.write(|c| ops::fit(c, id))? {
                Some(pages) => {
                    let mut out = self.saved(id, None)?;
                    out["pages"] = json!(pages);
                    Ok(out)
                }
                None => Ok(json!({ "ok": false })),
            },
            "undo" | "redo" => {
                let part = self.write(|c| Ok(store::step(c, id, name)?))?;
                let mut out = self.saved(id, None)?;
                out["part"] = json!(part);
                Ok(out)
            }
            "version.restore" => {
                self.write(|c| ops::restore(c, id, number(args, "version")))?;
                self.saved(id, None)
            }
            "photo.put" => {
                let jpg = B64.decode(s(args, "jpg")).map_err(|_| user("error.photo"))?;
                self.write(|c| ops::put_photo(c, id, &jpg))?;
                self.saved(id, None)
            }
            "photo.delete" => {
                self.write(|c| ops::drop_photo(c, id))?;
                self.saved(id, None)
            }
            _ => self.list_call(name, args),
        }
    }

    fn read_call(&self, name: &str, args: &Value) -> Edit<Value> {
        let id = number(args, "id");
        Ok(match name {
            "open" => show::open(&self.db()?, id, &self.env().texts)?,
            "draft.put" => {
                let body = &args["body"];
                if body.to_string().len() > DRAFT_MAX {
                    return Err(user("error.too_long").into());
                }
                self.write(|c| Ok(store::put_draft(c, id, &s(args, "part"), number(args, "base"), body)?))?;
                json!({})
            }
            "draft.drop" => {
                self.write(|c| Ok(store::drop_draft(c, id, &s(args, "part"))?))?;
                json!({})
            }
            "date.read" => {
                let (text, lang) = (s(args, "text"), s(args, "lang"));
                let (a, b) = dates::split(&text);
                let read = dates::read(&text);
                let mut out = json!({ "value": dates::value(&text), "shown": dates::shown(&text, &lang), "ok": read.is_some(), "now": read == Some(dates::Date::Now) });
                if read.is_none() && !a.is_empty() && !b.is_empty() {
                    out["split"] = json!([dates::value(&a), dates::value(&b)]);
                }
                out
            }
            "date.check" => json!({ "late": dates::late(&s(args, "start"), &s(args, "end")) }),
            "lint" => {
                let r = store::load(&self.db()?, id)?;
                let mut e = crate::doc::Entry::default();
                edit::fill(&s(args, "section"), &mut e, args);
                lint::one(&r.doc, &e)
            }
            "paper" => show::page(&self.db()?, args)?,
            "templates" => show::templates(&self.db()?, args, &self.env())?,
            "versions" => json!(store::versions(&self.db()?, id)?),
            "photo.get" => json!({ "jpg": store::photo(&self.db()?, id)?.map(|b| B64.encode(b)) }),
            "export.check" => {
                let c = self.db()?;
                show::before_export(&c, &store::load(&c, id)?)?
            }
            "export" => json!({ "file": export::make(self, id, &s(args, "kind"))? }),
            "experiences.read" => exchange::experiences(self)?,
            _ => return self.edit_call(name, args),
        })
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        let out = match name {
            "import.read" => import::read(self, args).map_err(No::from),
            "import.save" => import::save(self, args),
            "ai.chat" => chat::chat(self, args),
            "ai.apply" => chat::apply(self, args),
            "ai.spell" => chat::spell(self, args),
            _ if name.starts_with("ai.") => ai::call(self, name, args),
            _ if tools::GIVES.contains(&name) => tools::call(self, name, args, None, false).map_err(No::from),
            _ => self.read_call(name, args),
        };
        match out {
            Ok(v) => Ok(v),
            Err(No::Problem(p)) => Ok(json!({ "ok": false, "problem": p })),
            Err(No::Fault(f)) => Err(f),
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

fn number(args: &Value, key: &str) -> i64 {
    args[key].as_i64().unwrap_or(0)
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
