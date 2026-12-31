//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::host::Host;
use crate::model::Data;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock};
use crate::text::Texts;
use crate::{dates, db, expenses, export, journal, lines, money, rates, receipts, reports, review, sample, setup, state, suggest, tools, web};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashSet;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    pub data: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Arc<Texts>,
    /// A fixed day in place of the clock's, for tests.
    pub today: String,
}

impl Env {
    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.texts.t(&self.lang, key, vars)
    }

    pub fn money(&self, n: i64, currency: &str) -> String {
        money::written(n, currency, &self.lang)
    }

    pub fn money_with(&self, n: i64, currency: &str) -> String {
        money::signed(n, currency, &self.lang)
    }
}

/// A line of the history. Amounts are written as their integer and ways to pay as their name in the contract: the screen words them.
#[derive(Default)]
pub struct Log<'a> {
    pub report: Option<i64>,
    pub expense: Option<i64>,
    pub what: &'a str,
    pub field: &'a str,
    pub before: &'a str,
    pub after: &'a str,
    pub shop: &'a str,
}

/// One turn of work on storage: inside a transaction when it writes.
pub struct Act<'a> {
    pub c: &'a Connection,
    pub env: &'a Env,
    /// `person`, `ai` or `rule`, as the history has it.
    pub who: &'static str,
    pub today: String,
    pub now: i64,
    /// Files to delete from the disk once the change is kept.
    pub gone: Rc<RefCell<Vec<PathBuf>>>,
}

impl<'a> Act<'a> {
    pub fn new(c: &'a Connection, env: &'a Env, who: &'static str) -> Out<Self> {
        let today = if env.today.is_empty() { c.query_row("SELECT date('now', 'localtime')", [], |r| r.get(0))? } else { env.today.clone() };
        Ok(Act { c, env, who, today, now: now_ms(), gone: Rc::default() })
    }

    pub fn data(&self) -> Out<Data> {
        Data::load(self.c, &self.today)
    }

    pub fn log(&self, l: Log<'_>) -> Out<()> {
        self.c.prepare_cached("INSERT INTO history (report, expense, at, who, what, field, before, after, shop) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)")?.execute((
            l.report, l.expense, self.now, self.who, l.what, l.field, l.before, l.after, l.shop,
        ))?;
        Ok(())
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

pub struct App {
    pub host: Host,
    pub reading: receipts::Queue,
    env: Mutex<Env>,
    /// Years whose public holidays were asked for since the start.
    asked_years: Mutex<HashSet<i64>>,
    started: AtomicBool,
    this: Weak<App>,
}

pub const METHODS: [&str; 77] = ["state", "overview", "rev", "sample.load", "sample.clear", "ai_notice.seen", "expense.save", "expense.preview", "expense.split", "expense.bulk", "expense.trash", "expense.restore", "expense.purge", "expense.pair", "expense.suggest", "rate.get", "receipt.add", "receipt.sample", "receipt.answer", "receipt.again", "receipt.drop", "receipt.attach", "receipt.detach", "file.put", "file.get", "file.thumb", "file.save", "table.read", "table.columns", "table.check", "table.save", "line.convert", "line.delete", "report.create", "report.get", "report.save", "report.put", "report.take", "report.delete", "report.check", "report.submit", "report.recall", "report.reopen", "report.approve", "report.return", "report.comment", "report.attach", "report.detach", "review.rules", "review.run", "review.fine", "usage", "category.save", "category.order", "category.delete", "category.csv", "category.csv_read", "category.csv_save", "policy.save", "policy.read", "policy.apply", "rule.save", "rule.delete", "person.save", "person.delete", "wallet.save", "wallet.delete", "field.save", "field.delete", "field.order", "form.save", "form.delete", "settings.save", "journal", "export", "export.done", "pdf.make"];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new_cyclic(|this| App { host, reading: receipts::Queue::default(), env: Mutex::default(), asked_years: Mutex::default(), started: AtomicBool::new(false), this: this.clone() })
    }

    /// For the MCP server: the same data, no app to ask. The app's language and settings were kept when it last ran.
    pub fn alone(data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let path = db::db_path(&data, None);
        let kept = |key: &str| db::open(&path).ok().and_then(|c| db::setting(&c, key).ok()).unwrap_or(Value::Null);
        let lang = kept("lang").as_str().map(String::from).or_else(|| crate::app_env("LANG")).unwrap_or_else(|| "en".into());
        let config = kept("config");
        *lock(&app.env) = Env { db: path, data, lang, config, texts: Arc::new(Texts::load(dir)), today: String::new() };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let app = App::new(Host::new(false));
        let data = std::env::temp_dir().join(format!("expense_report-{}-{n}", now_ms()));
        let texts = Arc::new(Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))));
        *lock(&app.env) = Env { db: data.join("test.sqlite"), data, lang: lang.into(), config: json!({}), texts, today: "2026-12-30".into() };
        app
    }

    #[cfg(test)]
    pub fn change_env(&self, f: impl FnOnce(&mut Env)) {
        f(&mut lock(&self.env));
    }

    pub fn env(&self) -> Env {
        lock(&self.env).clone()
    }

    pub fn db(&self) -> Out<Connection> {
        let path = lock(&self.env).db.clone();
        Ok(db::open(&path)?)
    }

    /// For work that goes on after the answer.
    pub fn later(&self, work: impl FnOnce(Arc<App>) + Send + 'static) {
        if let Some(app) = self.this.upgrade() {
            thread::spawn(move || {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(app)));
            });
        }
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
        self.later(|app| {
            let _ = app.act("rule", |a| receipts::tidy(a).map(|()| Value::Null));
        });
        let mut told = tools::contract();
        for (k, v) in [("methods", json!(METHODS.to_vec())), ("tick", json!(false)), ("page", json!(false)), ("events", json!(false)), ("tools", json!(tools::list(false)))] {
            told[k] = v;
        }
        Ok(told)
    }

    /// Reads without holding anyone up.
    pub fn read<T>(&self, work: impl FnOnce(&Act<'_>) -> Out<T>) -> Out<T> {
        self.start()?;
        let (mut c, env) = (self.db()?, self.env());
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Deferred)?;
        work(&Act::new(&tx, &env, "person")?)
    }

    /// One change in one transaction. A conflict changes nothing.
    pub fn act(&self, who: &'static str, work: impl FnOnce(&Act<'_>) -> Rpc) -> Rpc {
        self.start()?;
        let (mut c, env) = (self.db()?, self.env());
        let tx = c.transaction()?;
        let act = Act::new(&tx, &env, who)?;
        let gone = act.gone.clone();
        let out = work(&act)?;
        if out.get("conflict").is_none() {
            db::bump(&tx)?;
            tx.commit()?;
            for path in gone.borrow().iter() {
                let _ = std::fs::remove_file(path);
            }
        }
        Ok(out)
    }

    /// Does the work and undoes it, to tell in `lang` what it would do.
    pub fn try_out(&self, who: &'static str, lang: &str, work: impl FnOnce(&Act<'_>) -> Rpc) -> Rpc {
        self.start()?;
        let (mut c, mut env) = (self.db()?, self.env());
        env.lang = lang.into();
        let tx = c.transaction()?;
        work(&Act::new(&tx, &env, who)?)
    }

    /// The first start: the person, the categories and the rest that is there from the beginning.
    fn start(&self) -> Out<()> {
        if self.started.load(Ordering::Relaxed) {
            return Ok(());
        }
        let mut c = self.db()?;
        if db::setting(&c, "started")? == true {
            self.started.store(true, Ordering::Relaxed);
            return Ok(());
        }
        let (country, env) = (self.host.country().unwrap_or_else(|| "KR".into()), self.env());
        let tx = c.transaction()?;
        if db::setting(&tx, "started")? != true {
            setup::start(&Act::new(&tx, &env, "rule")?, &country)?;
            db::put_setting(&tx, "started", &json!(true))?;
            db::bump(&tx)?;
            tx.commit()?;
        }
        Ok(())
    }

    /// Public holidays of the years there are expenses in, asked for once and kept.
    fn holidays(&self, state: &Value) {
        let Some(this_year) = state["today"].as_str().and_then(dates::parse).map(|n| dates::civil(n).0) else { return };
        let dates_of = |key: &str| state[key].as_array().into_iter().flatten().filter_map(|e| e["date"].as_str()?.get(..4)?.parse::<i64>().ok()).collect::<Vec<_>>();
        let years: HashSet<i64> = dates_of("expenses").into_iter().chain(dates_of("lines")).chain([this_year]).filter(|y| (this_year - 5..=this_year + 1).contains(y)).collect();
        let missing: Vec<i64> = {
            let mut asked = lock(&self.asked_years);
            years.into_iter().filter(|y| asked.insert(*y)).collect()
        };
        if !missing.is_empty() && cfg!(not(test)) {
            self.later(move |app| {
                for year in missing {
                    let _ = app.fetch_holidays(year);
                }
            });
        }
    }

    pub fn fetch_holidays(&self, year: i64) -> Out<()> {
        let (country, known) = self.read(|a| {
            let country = db::setting(a.c, "country")?.as_str().unwrap_or("KR").to_string();
            let known = db::count(a.c, "SELECT COUNT(*) FROM holidays WHERE country = ?1 AND year = ?2", (&country, year))?;
            Ok((country, known > 0))
        })?;
        if known {
            return Ok(());
        }
        let Some(days) = web::holidays(&country, year) else { return Ok(()) };
        self.act("rule", |a| {
            a.c.execute("INSERT OR REPLACE INTO holidays (country, year, days) VALUES (?1, ?2, ?3)", (&country, year, json!(days).to_string()))?;
            Ok(Value::Null)
        })?;
        Ok(())
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        self.call_as("person", name, args)
    }

    /// What the screen and the tools both go through.
    pub fn call_as(&self, who: &'static str, name: &str, args: &Value) -> Rpc {
        let write = |work: fn(&Act<'_>, &Value) -> Rpc| self.act(who, |a| work(a, args));
        let read = |work: fn(&Act<'_>, &Value) -> Rpc| self.read(|a| work(a, args));
        match name {
            "state" => {
                let state = self.read(state::state)?;
                self.holidays(&state);
                Ok(state)
            }
            "overview" => self.read(state::overview),
            "rev" => self.read(|a| Ok(json!({ "rev": db::rev(a.c)?, "today": a.today }))),
            "sample.load" => {
                sample::before(self)?;
                write(sample::load)
            }
            "sample.clear" => write(sample::clear),
            "ai_notice.seen" => write(|a, _| {
                db::put_setting(a.c, "ai_notice", &json!(true))?;
                Ok(Value::Null)
            }),
            "expense.save" => write(expenses::save),
            "expense.preview" => read(expenses::preview),
            "expense.split" => write(expenses::split),
            "expense.bulk" => write(expenses::bulk),
            "expense.trash" => write(expenses::trash),
            "expense.restore" => write(expenses::restore),
            "expense.purge" => write(expenses::purge),
            "expense.pair" => write(expenses::pair),
            "expense.suggest" => suggest::suggest(self, args),
            "rate.get" => rates::get(self, args),
            "receipt.add" => receipts::add(self, args),
            "receipt.sample" => receipts::sample(self, args),
            "receipt.answer" => receipts::answer(self, who, args),
            "receipt.again" => receipts::again(self, args),
            "receipt.drop" => write(receipts::forget),
            "receipt.attach" => receipts::attach(self, args),
            "receipt.detach" => write(receipts::detach),
            "file.put" => receipts::put(self, args),
            "file.get" => read(receipts::get),
            "file.thumb" => receipts::thumb(self, args),
            "file.save" => read(receipts::save_out),
            "table.read" => lines::read(self, args),
            "table.columns" => lines::columns(self, args),
            "table.check" => lines::check(self, args),
            "table.save" => lines::save(self, who, args),
            "line.convert" => lines::convert(self, who, args),
            "line.delete" => write(lines::delete),
            "report.create" => write(reports::create),
            "report.get" => read(reports::get),
            "report.save" => write(reports::save),
            "report.put" => write(reports::put),
            "report.take" => write(reports::take),
            "report.delete" => write(reports::delete),
            "report.check" => read(reports::check),
            "report.submit" => write(reports::submit),
            "report.recall" => write(reports::recall),
            "report.reopen" => write(reports::reopen),
            "report.approve" => write(reports::approve),
            "report.return" => write(reports::give_back),
            "report.comment" => write(reports::comment),
            "review.rules" => read(review::rules),
            "review.run" => review::run(self, args),
            "review.fine" => write(review::fine),
            "category.save" => write(setup::category_save),
            "category.order" => write(setup::category_order),
            "category.delete" => write(setup::category_delete),
            "category.csv" => setup::category_csv(self),
            "category.csv_read" => setup::category_csv_read(self, args),
            "category.csv_save" => write(setup::category_csv_save),
            "policy.save" => write(setup::policy_save),
            "policy.read" => setup::policy_read(self, args),
            "policy.apply" => write(setup::policy_apply),
            "rule.save" => write(setup::rule_save),
            "rule.delete" => write(setup::rule_delete),
            "person.save" => write(setup::person_save),
            "person.delete" => write(setup::person_delete),
            "wallet.save" => write(setup::wallet_save),
            "wallet.delete" => write(setup::wallet_delete),
            "field.save" => write(setup::field_save),
            "field.delete" => write(setup::field_delete),
            "field.order" => write(setup::field_order),
            "form.save" => write(setup::form_save),
            "form.delete" => write(setup::form_delete),
            "settings.save" => write(setup::settings_save),
            "usage" => read(setup::usage),
            "report.attach" => receipts::attach_report(self, args),
            "report.detach" => write(receipts::detach_report),
            "journal" => read(journal::list),
            "export" => write(export::make),
            "export.done" => write(export::done),
            "pdf.make" => export::pdf(self, args),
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
