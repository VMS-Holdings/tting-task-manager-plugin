//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::amount::{CURRENCIES, Money};
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s, user};
use crate::text::Texts;
use crate::view::{Say, View};
use crate::{book, contract, day, db, draft, edit, look, others, reader, sample, tools};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::BTreeSet;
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
    /// In place of the computer's date, for pictures and tests.
    pub today: Option<NaiveDate>,
}

/// Months the model looks at now, and those where it failed last.
#[derive(Default)]
struct Looks {
    now: BTreeSet<String>,
    failed: BTreeSet<String>,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    looks: Mutex<Looks>,
    /// Hands work to a thread that outlives the call.
    me: Weak<App>,
}

pub const METHODS: [&str; 34] = [
    "state", "rev", "clock.set", "draft.save", "read", "read.stop", "draft.update", "draft.drop", "apply", "undo", "month.get", "month.check", "month.save", "month.delete",
    "none.set", "receivable.save", "receivable.delete", "stock.save", "stock.delete", "as_of.set", "item.set", "look", "look.keep", "todo.add", "todo.update", "todo.delete",
    "settings.save", "summary", "table", "sample.load", "sample.clear", "others.read", "others.take", "others.decline",
];

fn span(args: &Value) -> i32 {
    args["span"].as_i64().filter(|n| [3, 6, 12].contains(n)).unwrap_or(6) as i32
}

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new_cyclic(|me| App { host, env: Mutex::default(), looks: Mutex::default(), me: me.clone() })
    }

    /// For the MCP server: the same data, no app to ask. The app's language and settings were kept when it last ran.
    pub fn alone(data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let path = db::db_path(&data, None);
        let kept = |key: &str| db::open(&path).ok().and_then(|c| db::setting(&c, key).ok()).unwrap_or(Value::Null);
        let lang = kept("lang").as_str().map(String::from).or_else(|| crate::app_env("LANG")).unwrap_or_else(|| "en".into());
        let config = kept("config");
        *lock(&app.env) = Env { db: path, lang, config, texts: Texts::load(dir), today: None };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str, today: &str) -> Arc<Self> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let app = App::new(Host::new(false));
        let name = format!("business_overview-{}-{}-{}", std::process::id(), day::now_ms(), SEQ.fetch_add(1, Ordering::Relaxed));
        let db = std::env::temp_dir().join(name).join("test.sqlite");
        *lock(&app.env) = Env { db, lang: lang.into(), config: json!({}), texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))), today: day::read(today) };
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
        lock(&self.env).today.unwrap_or_else(day::today)
    }

    /// The numbers up to `month`, or up to the latest month with data, in the app's language.
    pub fn view(&self, c: &Connection, month: Option<&str>) -> Out<View> {
        let lang = lock(&self.env).lang.clone();
        self.view_in(c, month, &lang)
    }

    pub fn view_in(&self, c: &Connection, month: Option<&str>, lang: &str) -> Out<View> {
        let money = Money { cur: book::currency(c, lang)?, lang: lang.into() };
        let say = Say { texts: lock(&self.env).texts.clone(), lang: lang.into() };
        View::read(c, money, say, self.today(), month)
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
        // A reading that was cut off when the plugin stopped.
        self.write(|c| {
            let mut d = db::setting(c, "draft")?;
            if d["status"] == "reading" {
                d["status"] = json!("failed");
                draft::keep(c, &d)?;
            }
            Ok(Value::Null)
        })?;
        let mut out = contract::all();
        for (k, v) in [("methods", json!(&METHODS[..])), ("tick", json!(false)), ("page", json!(false)), ("events", json!(false))] {
            out[k] = v;
        }
        Ok(out)
    }

    /// One change in one transaction.
    fn write(&self, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    fn change(&self, month: Option<&str>, work: impl FnOnce(&View, &Connection) -> Rpc) -> Rpc {
        self.write(|c| work(&self.view(c, month)?, c))
    }

    fn spawn(&self, work: impl FnOnce(&App) + Send + 'static) {
        if let Some(app) = self.me.upgrade() {
            thread::spawn(move || work(&app));
        }
    }

    fn state(&self, args: &Value) -> Rpc {
        let c = self.db()?;
        let v = self.view(&c, args["month"].as_str())?;
        let mut out = v.state(&c, span(args))?;
        let (on, own) = sample::count(&c)?;
        let undo = db::setting(&c, "undo")?;
        let looks = lock(&self.looks);
        let more = json!({ "rev": db::rev(&c)?, "today": day::write(v.today), "this_month": day::month_of(v.today), "currency": v.money.cur, "places": v.money.places(), "currencies": CURRENCIES,
            "currency_fixed": book::has_amounts(&c)?, "old_days": v.old_days, "empty": v.known.is_empty(), "sample": { "on": on, "own": own }, "todos": edit::todos(&c)?, "look": look::kept(&c, &v)?,
            "looking": looks.now.contains(&v.month), "look_failed": looks.failed.contains(&v.month), "draft": draft::shown(&v, &c, &draft::kept(&c)?)?, "others": others::of(&v, &c)?.json(), "from": others::origins(&v, &c)?,
            "undo": if undo.is_null() { Value::Null } else { json!({ "month": undo["month"] }) } });
        for (k, x) in more.as_object().into_iter().flatten() {
            out[k] = x.clone();
        }
        Ok(out)
    }

    fn save_text(&self, args: &Value) -> Rpc {
        let text = args["text"].as_str().unwrap_or_default();
        self.write(|c| {
            let d = draft::kept(c)?;
            if d["status"] != "reading" && d["status"] != "ready" {
                let new = if text.trim().is_empty() { Value::Null } else { json!({ "text": text, "csv": args["csv"] == true, "sample": sample::is_sample(c, text)?, "status": "text" }) };
                draft::keep(c, &new)?;
            }
            Ok(json!({}))
        })
    }

    fn read(&self, args: &Value) -> Rpc {
        let text = args["text"].as_str().unwrap_or_default().to_string();
        let csv = args["csv"] == true;
        reader::check_size(&text)?;
        let job = self.write(|c| {
            if draft::kept(c)?["status"] == "reading" {
                return Err(user("error.busy"));
            }
            let job = db::setting(c, "job")?.as_i64().unwrap_or(0) + 1;
            db::put_setting(c, "job", &json!(job))?;
            draft::keep(c, &json!({ "text": text, "csv": csv, "sample": sample::is_sample(c, &text)?, "status": "reading", "job": job, "at": day::now_ms() }))?;
            db::bump(c)?;
            Ok(json!(job))
        })?;
        self.spawn(move |app| {
            if let Err(e) = app.read_through(&text, csv, &job) {
                eprintln!("read: {e:?}");
            }
        });
        Ok(json!({}))
    }

    /// Asks the model, and leaves what it read unless it was stopped or read again meanwhile.
    fn read_through(&self, text: &str, csv: bool, job: &Value) -> Out<()> {
        let work = || -> Out<Value> {
            let c = self.db()?;
            let v = self.view(&c, None)?;
            let names = reader::names(v.now());
            let answer = reader::ask(self, &reader::input(&v, &names, text, csv)).map_err(|e| {
                eprintln!("model: {e}");
                user("error.failed")
            })?;
            Ok(reader::assemble(&v, &names, text, csv, &answer))
        };
        // A panic in here would leave the screen reading for minutes.
        let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|_| Err(user("error.failed")));
        self.write(|c| {
            let mut d = draft::kept(c)?;
            if d["status"] != "reading" || d["job"] != *job {
                return Ok(Value::Null);
            }
            match &read {
                Ok(parts) => {
                    d["status"] = json!("ready");
                    for k in ["cards", "totals", "skipped"] {
                        d[k] = parts[k].clone();
                    }
                }
                Err(_) => d["status"] = json!("failed"),
            }
            draft::keep(c, &d)?;
            db::bump(c)?;
            Ok(Value::Null)
        })?;
        Ok(())
    }

    /// Back to the text, without what was read.
    fn to_text(&self, keep: bool) -> Rpc {
        self.write(|c| {
            let d = draft::kept(c)?;
            let new = if keep && !d.is_null() { json!({ "text": d["text"], "csv": d["csv"], "sample": d["sample"], "status": "text" }) } else { Value::Null };
            draft::keep(c, &new)?;
            db::bump(c)?;
            Ok(json!({}))
        })
    }

    /// Looks at the month now. The screen shows that it goes on, and the result.
    pub fn look(&self, month: &str) -> Out<Option<Value>> {
        lock(&self.looks).now.insert(month.into());
        let bump = || self.write(|c| Ok(json!(db::bump(c)?)));
        let out = bump().and_then(|_| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| look::make(self, month))).unwrap_or_else(|_| Err(user("error.failed"))));
        {
            let mut looks = lock(&self.looks);
            looks.now.remove(month);
            if out.is_err() { looks.failed.insert(month.into()) } else { looks.failed.remove(month) };
        }
        bump()?;
        out
    }

    fn start_look(&self, args: &Value) -> Rpc {
        let month = self.view(&self.db()?, args["month"].as_str())?.month;
        if lock(&self.looks).now.insert(month.clone()) {
            self.spawn(move |app| {
                if let Err(e) = app.look(&month) {
                    eprintln!("look: {e:?}");
                }
            });
        }
        Ok(json!({}))
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        let month = args["month"].as_str();
        match name {
            "state" => self.state(args),
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)?, "today": day::write(self.today()) })),
            "clock.set" => {
                lock(&self.env).today = day::read(&s(args, "date"));
                Ok(json!({}))
            }
            "draft.save" => self.save_text(args),
            "read" => self.read(args),
            "read.stop" => self.to_text(true),
            "draft.update" => self.change(month, |v, c| Ok(json!({ "draft": draft::update(v, c, &args["cards"])? }))),
            "draft.drop" => self.to_text(args["keep_text"] == true),
            "apply" => self.change(month, |v, c| draft::apply(v, c, &args["cards"])),
            "undo" => self.change(month, draft::undo),
            "month.get" => self.change(month, |v, c| edit::month_get(v, c, &s(args, "month"))),
            "month.check" => edit::month_check(&self.view(&self.db()?, None)?, args),
            "month.save" => self.change(None, |v, c| edit::month_save(v, c, args)),
            "month.delete" => self.change(None, |v, c| edit::month_delete(v, c, args)),
            "none.set" => self.change(None, |v, c| edit::none_set(v, c, args)),
            "receivable.save" => self.change(None, |v, c| edit::owed_save(v, c, args)),
            "receivable.delete" => self.change(None, |v, c| edit::row_delete(v, c, "receivables", args)),
            "stock.save" => self.change(None, |v, c| edit::stock_save(v, c, args)),
            "stock.delete" => self.change(None, |v, c| edit::row_delete(v, c, "stock", args)),
            "as_of.set" => self.change(None, |v, c| edit::as_of_set(v, c, args)),
            "item.set" => self.change(None, |v, c| edit::item_set(v, c, args)),
            "look" => self.start_look(args),
            "look.keep" => self.write(|c| look::keep_act(c, &s(args, "month"), args["n"].as_u64().unwrap_or(0) as usize)),
            "todo.add" => self.change(None, |v, c| edit::todo_add(v, c, args)),
            "todo.update" => self.write(|c| edit::todo_update(c, args)),
            "todo.delete" => self.write(|c| edit::todo_delete(c, &args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect::<Vec<_>>())),
            "settings.save" => self.change(None, |v, c| edit::settings_save(v, c, args)),
            "summary" => {
                let c = self.db()?;
                Ok(json!({ "text": self.summary(&c, &self.view(&c, month)?)? }))
            }
            "table" => {
                let c = self.db()?;
                Ok(json!({ "text": self.view(&c, month)?.table(&c, &s(args, "what"), span(args))? }))
            }
            "others.read" => {
                let c = self.db()?;
                let month = self.view(&c, month)?.month;
                others::refresh(self, &month)?;
                Ok(json!({ "month": month, "others": others::of(&self.view(&c, Some(&month))?, &c)?.json() }))
            }
            "others.take" => self.change(month, |v, c| others::take(v, c, args)),
            "others.decline" => self.change(month, |v, c| {
                others::decline(c, &v.month, &s(args, "list"), args["on"] == true)?;
                db::bump(c)?;
                Ok(json!({}))
            }),
            "sample.load" => self.change(None, |v, c| sample::load(c, &v.say, &v.money, v.today, true).map(|_| json!({}))),
            "sample.clear" => self.change(None, |v, c| sample::clear(c, &v.money).map(|_| json!({}))),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {name}"))),
        }
    }

    pub fn summary(&self, c: &Connection, v: &View) -> Out<String> {
        let look = look::kept(c, v)?;
        Ok(v.summary(Some(&look).filter(|l| !l.is_null() && l["old"] != true)))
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
                let lang = p["lang"].as_str().unwrap_or("en");
                self.change(None, |v, c| draft::translate(c, &v.money, lang).map(|_| Value::Null))?;
                lock(&self.env).lang = lang.into();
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
