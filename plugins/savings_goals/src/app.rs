//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::acts::{self, Act};
use crate::goals::{self, Book};
use crate::host::Host;
use crate::ledger::{self, Asked};
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s, user};
use crate::text::Texts;
use crate::{budget, day, db, order, reader, replan, sample, split, tools, undo};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
    /// Another day in place of today, for checks.
    pub today: Option<NaiveDate>,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    /// Counts the readings of a text, so that the answer to one that was stopped is thrown away.
    reading: AtomicU64,
}

pub const METHODS: [&str; 33] = [
    "state", "rev", "read", "read.stop", "read.sum", "draft.save", "goals.add", "goal.preview", "goal.save", "goal.pause", "goal.shift", "goal.end", "goal.reopen", "goal.delete", "goal.records", //
    "split.plan", "split.save", "money.move", "move.preview", "money.spend", "spend.preview", "money.out", "budget.read", "capacity.set", "currency.set", "replan.run", "replan.calc", "replan.save", //
    "records", "record.cancel", "undo", "sample.load", "sample.clear",
];

fn batch() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!("{:x}-{:x}-{}", day::now_ms(), std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed) + 1)
}

fn int(args: &Value, k: &str) -> i64 {
    args[k].as_i64().unwrap_or(0)
}

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App { host, env: Mutex::default(), reading: AtomicU64::new(0) })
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
        let app = App::new(Host::new(false));
        let db = std::env::temp_dir().join(format!("savings_goals-{}", batch())).join("test.sqlite");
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
        let set = lock(&self.env).today;
        set.unwrap_or_else(day::today)
    }

    #[cfg(test)]
    pub fn set_today(&self, today: &str) {
        lock(&self.env).today = day::read(today);
    }

    pub fn book(&self, c: &Connection) -> Out<Book> {
        let lang = lock(&self.env).lang.clone();
        Book::read(c, &lang, self.today())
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
        let mut told = tools::contract();
        (told["methods"], told["tools"]) = (json!(METHODS[..]), json!(tools::list(false)));
        (told["tick"], told["page"], told["events"]) = (json!(false), json!(false), json!(false));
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

    /// One save that can be taken back: the answer carries the word for it in `undo` when something changed.
    pub fn save(&self, c: &Connection, work: impl FnOnce(&Act) -> Rpc) -> Rpc {
        let was = undo::before(c)?;
        let act = Act { app: self, c, batch: batch() };
        // The currency follows the language only until something is saved in it.
        let cur = self.book(c)?.money.cur;
        let mut out = work(&act)?;
        if db::setting(c, "currency")?.is_null() {
            db::put_setting(c, "currency", &json!(cur))?;
        }
        if undo::keep(c, &was, &act.batch)? {
            db::bump(c)?;
            out["undo"] = json!(act.batch);
        }
        Ok(out)
    }

    fn act(&self, work: impl FnOnce(&Act) -> Rpc) -> Rpc {
        self.write(|c| self.save(c, work))
    }

    /// A save made from a plan that may be out of date by now.
    fn planned(&self, args: &Value, work: impl FnOnce(&Act) -> Rpc) -> Rpc {
        self.act(|a| if a.book()?.token() == s(args, "token") { work(a) } else { Ok(json!({ "stale": true })) })
    }

    fn look(&self, work: impl FnOnce(&Connection, &Book) -> Rpc) -> Rpc {
        let c = self.db()?;
        let book = self.book(&c)?;
        work(&c, &book)
    }

    fn read(&self, text: &str) -> Rpc {
        let turn = self.reading.fetch_add(1, Ordering::SeqCst) + 1;
        let (money, now, names) = {
            let c = self.db()?;
            let book = self.book(&c)?;
            (book.money.clone(), book.now, book.active().map(|g| g.name.clone()).collect::<Vec<_>>())
        };
        let preview = reader::read(self, &money, now, &names, text)?;
        // Kept here, so that it is there when the person has left the screen meanwhile.
        if self.reading.load(Ordering::SeqCst) == turn {
            db::put_setting(&self.db()?, "draft", &json!({ "text": text, "preview": preview }))?;
        }
        Ok(preview)
    }

    /// The model is asked outside of any transaction.
    fn replan(&self, args: &Value) -> Rpc {
        let capacity = args["capacity"].as_i64().filter(|n| *n >= 0).ok_or_else(|| user("error.capacity"))?;
        let (facts, short) = {
            let c = self.db()?;
            let book = self.book(&c)?;
            (replan::facts(&book), book.needed() - capacity)
        };
        let (by, order) = order::make(self, &facts, capacity, short, &s(args, "text"))?;
        let plan = self.look(|_, book| Ok(replan::plan(book, capacity, &order, &Default::default()).json(self, book)))?;
        Ok(json!({ "by": by, "order": replan::order_json(&order), "plan": plan }))
    }

    fn records(&self, args: &Value, goal: Option<i64>) -> Rpc {
        let groups = ledger::groups(&self.db()?, &Asked { goal, ..Asked::default() })?;
        Ok(ledger::groups_json(&groups, int(args, "limit").clamp(1, 10_000) as usize))
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        let id = int(args, "id");
        match name {
            "state" => self.look(|c, book| book.json(c)),
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)?, "month": day::month_of(self.today()) })),
            "read" => self.read(args["text"].as_str().unwrap_or_default()),
            "read.stop" => {
                self.reading.fetch_add(1, Ordering::SeqCst);
                Ok(Value::Null)
            }
            "read.sum" => self.look(|_, book| Ok(goals::sum_rows(book, args))),
            "draft.save" => {
                db::put_setting(&self.db()?, "draft", &json!({ "text": args["text"], "preview": args["preview"] }))?;
                Ok(Value::Null)
            }
            "goals.add" => self.act(|a| {
                let items = args["items"].as_array().cloned().unwrap_or_default();
                let out = acts::add(a, &items, args["capacity"].as_i64(), args["pool"].as_i64())?;
                if args["keep_draft"] != true {
                    db::put_setting(a.c, "draft", &Value::Null)?;
                }
                Ok(out)
            }),
            "goal.preview" => self.look(|_, book| goals::preview(book, args)),
            "goal.save" => self.act(|a| acts::update(a, id, args["fields"].as_object().unwrap_or(&Default::default()), Some(&args["seen"]))),
            "goal.pause" => self.act(|a| acts::pause(a, id, args["on"] == true)),
            "goal.shift" => self.act(|a| acts::shift(a, id, int(args, "by"))),
            "goal.end" => self.act(|a| acts::end(a, id)),
            "goal.reopen" => self.act(|a| acts::reopen(a, id)),
            "goal.delete" => self.act(|a| acts::delete(a, &[id], args["keep"] != false)),
            "goal.records" => self.records(args, Some(id)),
            "split.plan" => self.look(|_, book| Ok(split::plan(book, split::fresh(args)?, &split::amounts(&args["hand"])?).json(book))),
            "split.save" => self.planned(args, |a| split::save(a, split::fresh(args)?, &split::amounts(&args["rows"])?)),
            "money.move" => self.act(|a| acts::transfer(a, args)),
            "move.preview" => self.look(|_, book| acts::transfer_preview(book, args)),
            "money.spend" => self.act(|a| acts::spend(a, args)),
            "spend.preview" => self.look(|_, book| acts::spend_preview(book, args)),
            "money.out" => self.act(|a| acts::take_out(a, args)),
            "budget.read" => budget::suggestion(self),
            "capacity.set" => self.act(|a| acts::set_capacity(a, args["amount"].as_i64())),
            "currency.set" => self.act(|a| acts::set_currency(a, &s(args, "currency"))),
            "replan.run" => self.replan(args),
            "replan.calc" => self.look(|_, book| {
                let capacity = args["capacity"].as_i64().ok_or_else(|| user("error.capacity"))?;
                Ok(replan::plan(book, capacity, &replan::order_of(&args["order"]), &replan::hand(book, &args["hand"])?).json(self, book))
            }),
            "replan.save" => self.planned(args, |a| {
                let capacity = args["capacity"].as_i64().ok_or_else(|| user("error.capacity"))?;
                let rows = replan::hand(&a.book()?, &args["rows"])?;
                replan::save(a, capacity, &rows)
            }),
            "records" => self.records(args, None),
            "record.cancel" => self.act(|a| ledger::cancel(a.c, &s(args, "batch")).map(|()| json!({}))),
            "undo" => self.write(|c| {
                undo::back(c, &s(args, "token"))?;
                db::bump(c)?;
                Ok(json!({}))
            }),
            "sample.load" => self.act(sample::load),
            "sample.clear" => self.act(sample::clear),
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
