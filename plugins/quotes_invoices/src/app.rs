//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s};
use crate::text::Texts;
use crate::{answers, ask, db, docs, notes, pays, people, prints, report, sample, save, settings, tools};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long a page to print from stays open.
const PRINT_FOR: Duration = Duration::from_secs(10 * 60);

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    /// The plugin's own folder, where files are kept and made.
    pub data: PathBuf,
    /// Where the app serves the plugin's pages.
    pub page_base: String,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    /// PDFs opened in the browser to print: the name in the address, the file, and when it was made.
    prints: Mutex<HashMap<String, (PathBuf, Instant)>>,
    #[cfg(test)]
    pub day: Mutex<Option<String>>,
}

/// One piece of work on the data: the connection, whose language and folder, and the day it is.
pub struct Cx<'a> {
    pub c: &'a Connection,
    pub env: &'a Env,
    pub today: String,
    /// The app's assistant does it, not the person.
    pub ai: bool,
}

impl Cx<'_> {
    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.env.texts.t(&self.env.lang, key, vars)
    }
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// A name nobody can guess.
pub fn token() -> String {
    use std::hash::{BuildHasher, RandomState};
    (0..2).map(|_| format!("{:016x}", RandomState::new().hash_one(now()))).collect()
}

pub const METHODS: [&str; 60] = [
    "aging",
    "ai.describe",
    "ai.message",
    "ai.read",
    "bank.read",
    "bank.save",
    "boot",
    "calc",
    "care.hide",
    "care.list",
    "care.think",
    "contact.delete",
    "contact.get",
    "contact.hide",
    "contact.save",
    "doc.delete",
    "doc.edit",
    "doc.expect",
    "doc.get",
    "doc.mark",
    "doc.new",
    "doc.paper",
    "doc.reminded",
    "doc.save",
    "doc.save_sent",
    "doc.unwriteoff",
    "doc.void",
    "doc.writeoff",
    "docs.list",
    "draft.drop",
    "draft.get",
    "draft.keep",
    "due",
    "export",
    "file.add",
    "file.remove",
    "file.save",
    "glance",
    "history",
    "home",
    "item.delete",
    "item.save",
    "message",
    "note.add",
    "note.delete",
    "past_rates",
    "payment.delete",
    "payment.new",
    "payment.save",
    "payments.list",
    "pdf",
    "print",
    "rev",
    "sample.clear",
    "sample.load",
    "settings.save",
    "statement",
    "tax.delete",
    "tax.save",
    "undo",
];

fn id(args: &Value) -> i64 {
    args["id"].as_i64().unwrap_or(0)
}

/// What only reads. None: no such method.
fn read(x: &Cx, name: &str, args: &Value) -> Option<Rpc> {
    Some(match name {
        "boot" => boot(x),
        "rev" => db::rev(x.c).map(|rev| json!({ "rev": rev, "today": x.today })).map_err(Fault::from),
        "home" => report::home(x, args),
        "glance" => answers::glance(x),
        "care.list" => report::care_list(x, args),
        "docs.list" => docs::list(x, args),
        "doc.get" => docs::get(x, id(args)),
        "doc.new" => docs::new(x, args),
        "doc.edit" => docs::form(x, id(args)).and_then(|d| d.ok_or_else(|| crate::rpc::user("error.gone"))),
        "calc" => docs::sums(x, args),
        "due" => Ok(json!({ "due": crate::calc::due(&s(args, "date"), &s(args, "terms")).unwrap_or_default() })),
        "doc.paper" => prints::paper(x, args),
        "past_rates" => docs::past_rates(x, args),
        "pdf" => prints::pdf(x, args),
        "export" => prints::export(x, args),
        "payments.list" => pays::list(x, args),
        "payment.new" => pays::new(x, args),
        "contact.get" => people::contact_page(x, args),
        "aging" => report::aging(x, args),
        "statement" => prints::statement(x, args),
        "history" => notes::history(x, args),
        "file.save" => notes::take_file(x, args),
        "draft.get" => notes::draft(x, args),
        "message" => ask::message(x, args),
        _ => return None,
    })
}

/// What changes something. None: no such method.
fn write(x: &Cx, name: &str, args: &Value) -> Option<Rpc> {
    Some(match name {
        "care.hide" => report::hide_care(x, args),
        "doc.save" | "doc.save_sent" => save::save(x, args),
        "doc.mark" => save::mark(x, args),
        "undo" => save::undo(x, args),
        "doc.delete" => save::delete(x, args),
        "doc.void" => save::void(x, args),
        "doc.writeoff" => save::write_off(x, args),
        "doc.unwriteoff" => save::unwrite_off(x, args),
        "doc.expect" => save::expect(x, args),
        "doc.reminded" => save::reminded(x, args),
        "payment.save" => pays::save(x, args),
        "payment.delete" => pays::delete(x, args),
        "contact.save" => people::save_contact(x, args),
        "contact.delete" => people::delete_contacts(x, args),
        "contact.hide" => people::hide_contacts(x, args),
        "item.save" => people::save_item(x, args),
        "item.delete" => people::delete_items(x, args),
        "tax.save" => people::save_tax(x, args),
        "tax.delete" => people::delete_tax(x, args),
        "settings.save" => settings::save(x, args),
        "note.add" => notes::add_note(x, args),
        "note.delete" => notes::delete_note(x, args),
        "file.add" => notes::add_file(x, args),
        "file.remove" => notes::remove_file(x, args),
        "draft.keep" => notes::keep_draft(x, args),
        "draft.drop" => notes::drop_draft(x, args),
        "bank.save" => pays::save_bank(x, args),
        "sample.load" => sample::load(x),
        "sample.clear" => sample::clear(x),
        _ => return None,
    })
}

fn boot(x: &Cx) -> Rpc {
    let there = |sql: &str| db::count(x.c, sql, []).map(|n| n > 0);
    let docs = there("SELECT count(*) FROM docs")?;
    let contacts = people::contacts(x)?;
    let draft = |kind: &str| db::count(x.c, "SELECT count(*) FROM drafts WHERE kind = ?1", [kind]).map(|n| n > 0);
    Ok(json!({
        "rev": db::rev(x.c)?, "today": x.today, "empty": !docs && contacts.is_empty(), "sample": sample::there(x)?, "settings": settings::shown(x)?, "contacts": contacts,
        "items": people::items(x)?, "taxes": people::taxes(x)?, "drafts": { "quote": draft("quote")?, "invoice": draft("invoice")? },
    }))
}

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App {
            host,
            env: Mutex::default(),
            prints: Mutex::default(),
            #[cfg(test)]
            day: Mutex::default(),
        })
    }

    /// For the MCP server: the same data, no app to ask. The app's language and settings were kept when it last ran.
    pub fn alone(data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let path = db::db_path(&data, None);
        let kept = |key: &str| db::open(&path).ok().and_then(|c| db::setting(&c, key).ok()).unwrap_or(Value::Null);
        let lang = kept("lang").as_str().map(String::from).or_else(|| crate::app_env("LANG")).unwrap_or_else(|| "en".into());
        let config = kept("config");
        *lock(&app.env) = Env { db: path, data, page_base: String::new(), lang, config, texts: Texts::load(dir) };
        app
    }

    /// An empty plugin of its own for one test, on 2026-12-29.
    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let data = std::env::temp_dir().join(format!("quotes_invoices-{}", std::process::id())).join(token());
        *lock(&app.day) = Some("2026-12-29".into());
        *lock(&app.env) =
            Env { db: data.join("test.sqlite"), data, page_base: "http://127.0.0.1/p".into(), lang: lang.into(), config: json!({}), texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))) };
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

    /// The day on this computer's calendar.
    pub fn today(&self) -> String {
        #[cfg(test)]
        if let Some(day) = lock(&self.day).clone() {
            return day;
        }
        chrono::Local::now().date_naive().to_string()
    }

    pub fn cx<'a>(&self, c: &'a Connection, env: &'a Env, ai: bool) -> Cx<'a> {
        Cx { c, env, today: self.today(), ai }
    }

    /// Reads. Nothing holds the data file afterwards.
    pub fn look<T>(&self, f: impl FnOnce(&Cx) -> Out<T>) -> Out<T> {
        self.begin()?;
        let (c, env) = (self.db()?, self.env());
        f(&self.cx(&c, &env, false))
    }

    /// Changes, all of it or nothing: an answer with `ok: false` leaves everything as it was. `seen` tells open screens to read again.
    pub fn work(&self, seen: bool, f: impl FnOnce(&Cx) -> Rpc) -> Rpc {
        self.begin()?;
        let (mut c, env) = (self.db()?, self.env());
        let tx = c.transaction()?;
        let out = f(&self.cx(&tx, &env, false))?;
        if out["ok"] != false {
            if seen {
                db::bump(&tx)?;
            }
            tx.commit()?;
        }
        Ok(out)
    }

    /// The first time, asks the app for the country to choose a currency and taxes by.
    pub fn begin(&self) -> Out<()> {
        let env = self.env();
        if settings::ready(&self.cx(&self.db()?, &env, false))? {
            return Ok(());
        }
        let country = self.host.country();
        let mut c = self.db()?;
        let tx = c.transaction()?;
        settings::begin(&self.cx(&tx, &env, false), &country)?;
        Ok(tx.commit()?)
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
            e.data = PathBuf::from(h["data_dir"].as_str().ok_or(Fault(-32602, "host.data_dir is required".into()))?);
            e.db = db::db_path(&e.data, h["db_path"].as_str());
            e.page_base = h["page_base_url"].as_str().unwrap_or_default().trim_end_matches('/').into();
            e.lang = h["lang"].as_str().unwrap_or("en").into();
            e.config = h["config"].clone();
            e.texts = Texts::load(&h["dir"].as_str().map_or_else(crate::plugin_dir, PathBuf::from));
        }
        self.keep();
        let methods = [&METHODS[..], &tools::GIVES[..]].concat();
        let mut out = json!({ "methods": methods, "tick": true, "page": true, "events": false, "tools": tools::list(false) });
        for (k, v) in tools::contract().as_object().into_iter().flatten() {
            out[k] = v.clone();
        }
        Ok(out)
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        match name {
            "ai.read" => return ask::read(self, args),
            "ai.describe" => return ask::describe(self, args),
            "ai.message" => return ask::write(self, args),
            "bank.read" => return ask::bank(self, args),
            "care.think" => return ask::care(self, args),
            "print" => return self.print(args),
            _ if tools::GIVES.contains(&name) => return tools::call(self, name, args, None, false),
            _ => {}
        }
        let unknown = || Err(Fault(NOT_FOUND, format!("method not found: {name}")));
        if let Some(out) = self.look(|x| Ok(read(x, name, args)))? {
            return out;
        }
        // What only the screen that did it needs to know.
        let quiet = ["draft.keep", "draft.drop", "care.hide"].contains(&name);
        let out = self.work(!quiet, |x| write(x, name, args).unwrap_or_else(unknown))?;
        if ["doc.delete", "file.remove", "sample.clear"].contains(&name) {
            self.look(notes::sweep_files)?;
        }
        Ok(out)
    }

    // ---------- printing in the browser ----------
    fn print(&self, args: &Value) -> Rpc {
        let mut once = args.clone();
        once["each"] = json!(false);
        let made = self.look(|x| prints::pdfs(x, &once))?.remove(0);
        // The same document may be made again under its name while this one is open, and the app may still be saving that one.
        let name = token();
        let kept = made.0.with_file_name(format!("{name}.pdf"));
        std::fs::copy(&made.0, &kept).map_err(|_| crate::rpc::user("error.pdf"))?;
        lock(&self.prints).insert(name.clone(), (kept, Instant::now()));
        Ok(json!({ "url": format!("{}/print/{name}", lock(&self.env).page_base) }))
    }

    /// Answers the browser. An address that is too old, or was never made, is not found.
    fn page(&self, p: &Value) -> Rpc {
        self.close_prints(PRINT_FOR);
        let path = p["path"].as_str().unwrap_or_default();
        let found = path.strip_prefix("/print/").and_then(|name| lock(&self.prints).get(name).map(|f| f.0.clone()));
        Ok(found.map_or(Value::Null, |file| json!({ "status": 200, "content_type": "application/pdf", "file": file })))
    }

    pub fn close_prints(&self, after: Duration) {
        lock(&self.prints).retain(|_, (file, at)| {
            let open = at.elapsed() < after;
            if !open {
                let _ = std::fs::remove_file(file);
            }
            open
        });
    }

    /// Every minute or so: the notice of the day, and cleaning up.
    fn tick(&self) -> Rpc {
        self.close_prints(PRINT_FOR);
        let late = self.work(false, |x| {
            save::sweep(x)?;
            notes::sweep_files(x)?;
            Ok(report::notice(x)?.unwrap_or_default())
        })?;
        if late.is_object() {
            self.host.notify("notice.overdue", late.clone());
        }
        Ok(late)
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
            "page" => self.page(p),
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
            app.close_prints(Duration::ZERO);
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
