//! The running plugin: what the screen reads and does.
use crate::amount::Money;
use crate::host::Host;
use crate::ledger::{self, Bad, Entry};
use crate::month::{ENOUGH, Month, Own};
use crate::reader::{self, Ctx};
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, opt, s, user};
use crate::text::Texts;
use crate::{cats, day, db, look, offers, sample, tools};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

/// How long a reading may stay unanswered before the screen stops waiting for it.
const READING_MS: i64 = 75_000;
/// Text files only: a larger one holds more than one reading takes.
const FILE_BYTES: u64 = 256 * 1024;

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    pub data: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
    /// Another day in place of today, for pictures and checks.
    pub today: Option<NaiveDate>,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    looking: Mutex<HashSet<String>>,
}

pub const METHODS: [&str; 22] = [
    "state", "rev", "clock.set", "read", "read.stop", "draft.save", "file.read", "entries.add", "entries.update", "entries.delete", "entries.restore", "entries.undo", "budgets.save",
    "currency.set", "sample.load", "sample.clear", "look", "last_month", "share.month_total", "share.period_total", "offers.read", "offers.mark",
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App { host, env: Mutex::default(), looking: Mutex::default() })
    }

    /// For the MCP server: the same data, no app to ask. The app's language was kept when it last ran.
    pub fn alone(data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let path = db::db_path(&data, None);
        let kept = db::open(&path).ok().and_then(|c| db::setting(&c, "lang").ok()).and_then(|v| v.as_str().map(String::from));
        *lock(&app.env) =
            Env { db: path, data, lang: kept.or_else(|| crate::app_env("LANG")).unwrap_or_else(|| "en".into()), texts: Texts::load(dir), ..Env::default() };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str, today: &str) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let data = std::env::temp_dir().join(format!("household-budget-{}", ledger::batch()));
        *lock(&app.env) =
            Env { db: data.join("test.sqlite"), data, lang: lang.into(), config: Value::Null, texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))), today: day::read(today) };
        app
    }

    pub fn env(&self) -> Env {
        lock(&self.env).clone()
    }

    pub fn db(&self) -> Out<Connection> {
        let path = lock(&self.env).db.clone();
        Ok(db::open(&path)?)
    }

    pub fn today(&self) -> NaiveDate {
        let set = lock(&self.env).today;
        set.unwrap_or_else(day::today)
    }

    pub fn model(&self) -> String {
        lock(&self.env).config["model"].as_str().unwrap_or("auto").to_string()
    }

    pub fn money(&self, c: &Connection) -> Out<Money> {
        let lang = lock(&self.env).lang.clone();
        Ok(Money { cur: ledger::currency(c, &lang)?, lang })
    }

    /// The month asked for, or this one.
    pub fn month(&self, c: &Connection, asked: Option<&str>) -> Out<Month> {
        let today = self.today();
        let first = match asked {
            Some(m) => day::month(m).ok_or_else(|| user("bad.month"))?.0,
            None => day::month(&day::month_of(today)).map(|x| x.0).unwrap_or(today),
        };
        Month::read(c, first, today)
    }

    fn keep_lang(&self) {
        let lang = lock(&self.env).lang.clone();
        if let Ok(c) = self.db() {
            let _ = db::put_setting(&c, "lang", &json!(lang));
        }
    }

    fn activate(&self, h: &Value) -> Rpc {
        {
            let mut e = lock(&self.env);
            e.data = PathBuf::from(h["data_dir"].as_str().ok_or(Fault(-32602, "host.data_dir is required".into()))?);
            e.db = db::db_path(&e.data, h["db_path"].as_str());
            e.lang = h["lang"].as_str().unwrap_or("en").into();
            e.config = h["config"].clone();
            e.texts = Texts::load(&h["dir"].as_str().map_or_else(crate::plugin_dir, PathBuf::from));
        }
        self.keep_lang();
        let methods = [&METHODS[..], &tools::GIVES[..]].concat();
        Ok(json!({ "methods": methods, "tick": false, "page": false, "events": false, "tools": tools::list(false) }))
    }

    /// What a person's own entries of a month add up to, without the sample.
    pub fn month_total(&self, args: &Value) -> Rpc {
        let c = self.db()?;
        let m = self.month(&c, opt(args, "month").as_deref())?;
        let own = Own::of(&m.entries);
        Ok(json!({ "month": m.name, "currency": self.money(&c)?.cur, "income": own.income, "expense": own.expense }))
    }

    /// The same for the days from `from` to `to`.
    pub fn period_total(&self, args: &Value) -> Rpc {
        let c = self.db()?;
        let date = |k: &str| day::read(&s(args, k)).ok_or_else(|| user("bad.date"));
        let (from, to) = (date("from")?, date("to")?);
        let own = Own::of(&ledger::between(&c, from, to)?);
        Ok(json!({ "from": day::write(from), "to": day::write(to), "currency": self.money(&c)?.cur, "income": own.income, "expense": own.expense, "entries": own.entries }))
    }

    fn state(&self, args: &Value) -> Rpc {
        let c = self.db()?;
        let money = self.money(&c)?;
        let m = self.month(&c, opt(args, "month").as_deref())?;
        let (entries, budgets) = sample::count(&c)?;
        Ok(json!({
            "rev": db::rev(&c)?, "today": day::write(self.today()), "this_month": day::month_of(self.today()), "currency": money.cur, "places": money.places(),
            "empty": ledger::is_empty(&c)?, "sample": { "entries": entries, "budgets": budgets }, "month": m.json(), "entries": m.entries.iter().map(Entry::json).collect::<Vec<_>>(),
            "look": look::kept(&c, &m)?, "looking": lock(&self.looking).contains(&m.name), "enough": m.spendings() >= ENOUGH, "enough_at": ENOUGH,
            "draft": draft(&c)?, "offers": offers::of(&c, &money, &m, self.today())?.json(), "expense": cats::EXPENSE, "income": cats::INCOME,
        }))
    }

    /// Reads the text into a preview. The preview is kept, so it is there when the person comes back; an answer after `read.stop` is dropped.
    fn read(&self, args: &Value) -> Rpc {
        let text = args["text"].as_str().unwrap_or_default().to_string();
        reader::check_size(&text)?;
        let c = self.db()?;
        let job = ledger::batch();
        db::put_setting(&c, "draft", &json!({ "text": text, "job": job, "at": day::now_ms() }))?;
        let texts = self.env().texts;
        let ctx = Ctx { money: self.money(&c)?, today: self.today(), texts: &texts };
        let preview = reader::preview(self, &c, &ctx, &text);
        let mut c = c;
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

    /// Saves every row or none. Rows that cannot be saved come back with the box to correct.
    fn add(&self, args: &Value) -> Rpc {
        let mut c = self.db()?;
        let money = self.money(&c)?;
        let rows = args["items"].as_array().filter(|a| !a.is_empty()).ok_or_else(|| user("error.nothing"))?;
        let mut entries = vec![];
        let mut wrong = vec![];
        for (n, v) in rows.iter().enumerate() {
            match ledger::read(v, &money) {
                Ok(e) => entries.push(e),
                Err(bad) => wrong.push(json!({ "row": n, "bad": told(&bad) })),
            }
        }
        if !wrong.is_empty() {
            return Ok(json!({ "wrong": wrong }));
        }
        let batch = ledger::batch();
        let tx = c.transaction()?;
        let ids = ledger::add(&tx, &money, &entries, &batch)?;
        for (e, _) in entries.iter().zip(rows).filter(|(_, v)| v["learn"] == true) {
            ledger::learn(&tx, e)?;
        }
        for (id, v) in ids.iter().zip(rows).filter(|(_, v)| v["from"].is_object()) {
            offers::take(&tx, &v["from"], *id)?;
        }
        if args["close_draft"] == true {
            db::put_setting(&tx, "draft", &Value::Null)?;
        }
        tx.commit()?;
        Ok(json!({ "ids": ids, "batch": batch, "months": entries.iter().map(|e| &e.date[..7]).collect::<Vec<_>>() }))
    }

    fn update(&self, args: &Value) -> Rpc {
        let mut c = self.db()?;
        let money = self.money(&c)?;
        let id = args["id"].as_i64().unwrap_or(0);
        let e = match ledger::read(&args["item"], &money) {
            Ok(e) => e,
            Err(bad) => return Ok(json!({ "wrong": [{ "row": 0, "bad": told(&bad) }] })),
        };
        let tx = c.transaction()?;
        let was = ledger::get(&tx, id)?.ok_or_else(|| user("error.gone"))?;
        ledger::update(&tx, id, &e)?;
        if was.kind == e.kind && was.category != e.category {
            ledger::learn(&tx, &e)?;
        }
        tx.commit()?;
        Ok(json!({ "ids": [id], "months": [&e.date[..7]] }))
    }

    fn save_budgets(&self, args: &Value) -> Rpc {
        let mut c = self.db()?;
        let money = self.money(&c)?;
        let mut set = vec![];
        let mut wrong = vec![];
        for (target, v) in args["items"].as_object().into_iter().flatten().filter(|(t, _)| ledger::is_target(t)) {
            let text = v.as_str().unwrap_or_default().trim();
            match (text.is_empty(), money.typed(text).filter(|n| *n > 0)) {
                (true, _) => set.push((target, None)),
                (_, Some(n)) => set.push((target, Some(n))),
                _ => wrong.push(json!({ "target": target, "key": "bad.budget" })),
            }
        }
        if !wrong.is_empty() {
            return Ok(json!({ "wrong": wrong }));
        }
        let tx = c.transaction()?;
        for (target, amount) in set {
            ledger::set_budget(&tx, &money, target, amount, false)?;
        }
        tx.commit()?;
        Ok(json!({}))
    }

    fn look(&self, args: &Value) -> Rpc {
        let c = self.db()?;
        let m = self.month(&c, opt(args, "month").as_deref())?;
        if !lock(&self.looking).insert(m.name.clone()) {
            return Ok(json!({ "running": true }));
        }
        let made = self.money(&c).and_then(|money| look::make(self, &c, &money, &m));
        lock(&self.looking).remove(&m.name);
        made.map(|_| json!({}))
    }

    /// One change in one transaction.
    fn write(&self, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        match name {
            "state" => self.state(args),
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)?, "today": day::write(self.today()) })),
            "clock.set" => {
                lock(&self.env).today = day::read(&s(args, "date"));
                Ok(Value::Null)
            }
            "read" => self.read(args),
            "read.stop" => self.write(|c| {
                let text = db::setting(c, "draft")?["text"].clone();
                db::put_setting(c, "draft", &json!({ "text": text }))?;
                Ok(Value::Null)
            }),
            "draft.save" => self.write(|c| {
                let empty = opt(args, "text").is_none() && args["preview"].is_null();
                db::put_setting(c, "draft", &if empty { Value::Null } else { json!({ "text": args["text"], "preview": args["preview"] }) })?;
                Ok(Value::Null)
            }),
            "file.read" => self.read_file(args),
            "entries.add" => self.add(args),
            "entries.update" => self.update(args),
            "entries.delete" => self.write(|c| {
                let ids: Vec<i64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
                let removed = ledger::removed(c, &self.money(c)?, &ids)?;
                Ok(json!({ "n": ledger::delete(c, &ids)?, "removed": removed }))
            }),
            "entries.restore" => self.write(|c| Ok(json!({ "ids": ledger::restore(c, &args["removed"])? }))),
            "entries.undo" => self.write(|c| Ok(json!({ "n": ledger::undo(c, &s(args, "batch"))? }))),
            "budgets.save" => self.save_budgets(args),
            "currency.set" => self.write(|c| {
                ledger::set_currency(c, &s(args, "currency"))?;
                // Amounts of a waiting preview are in the smallest unit of the currency before.
                let text = db::setting(c, "draft")?["text"].clone();
                db::put_setting(c, "draft", &json!({ "text": text }))?;
                Ok(Value::Null)
            }),
            "sample.load" => {
                let texts = self.env().texts;
                self.write(|c| Ok(json!({ "added": sample::load(c, &self.money(c)?, &texts, self.today())? })))
            }
            "sample.clear" => self.write(|c| sample::clear(c).map(|_| Value::Null)),
            "look" => self.look(args),
            "share.month_total" => self.month_total(args),
            "share.period_total" => self.period_total(args),
            "offers.read" => {
                let month = self.month(&self.db()?, opt(args, "month").as_deref())?.name;
                offers::refresh(self, &month)?;
                let c = self.db()?;
                Ok(offers::of(&c, &self.money(&c)?, &self.month(&c, Some(&month))?, self.today())?.json())
            }
            "offers.mark" => self.write(|c| offers::mark(c, args["offers"].as_array().map_or(&[], Vec::as_slice), &s(args, "mark")).map(|()| Value::Null)),
            "last_month" => {
                let c = self.db()?;
                Ok(json!(self.month(&c, None)?.last))
            }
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
                Ok(Value::Null)
            }
            "lang_changed" => {
                lock(&self.env).lang = p["lang"].as_str().unwrap_or("en").into();
                self.keep_lang();
                Ok(Value::Null)
            }
            "tick" | "page" => Ok(Value::Null),
            _ => Err(Fault(NOT_FOUND, format!("method not found: {method}"))),
        }
    }
}

fn told(bad: &[Bad]) -> Vec<Value> {
    bad.iter().map(|Bad(field, key)| json!({ "field": field, "key": key })).collect()
}

/// What the person was writing. A reading that never came back is a text again.
fn draft(c: &Connection) -> Rpc {
    let mut v = db::setting(c, "draft")?;
    if v["job"].is_string() {
        let running = day::now_ms() - v["at"].as_i64().unwrap_or(0) < READING_MS;
        v = json!({ "text": v["text"], "reading": running });
    }
    Ok(v)
}

fn response(id: Value, result: Rpc) -> Value {
    match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(Fault(code, message)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
    }
}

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
