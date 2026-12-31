//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::amount::Money;
use crate::cycle::round;
use crate::host::Host;
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, opt, s, user};
use crate::subs::{self, Book, Save, Saved};
use crate::text::Texts;
use crate::{cats, day, db, finder, remind, review, sample, tools};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::thread;

const FILE_BYTES: u64 = 2 * 1024 * 1024;
/// Past the time the model has. After it the screen no longer waits for an answer that never came.
const JOB_MS: i64 = (review::TIMEOUT as i64 + 10) * 1000;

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

/// One question to the model at a time. A newer one or a stop makes the answer to the last one worthless.
#[derive(Default)]
pub struct Job(Mutex<(u64, Option<i64>)>);

impl Job {
    pub fn start(&self) -> u64 {
        let mut j = lock(&self.0);
        *j = (j.0 + 1, Some(day::now_ms()));
        j.0
    }

    pub fn stop(&self) {
        let mut j = lock(&self.0);
        *j = (j.0 + 1, None);
    }

    pub fn running(&self) -> bool {
        lock(&self.0).1.is_some_and(|at| day::now_ms() - at < JOB_MS)
    }

    /// Ends the job and keeps its answer, unless it was stopped or replaced. A stop waits until the answer is kept.
    pub fn settle<T>(&self, id: u64, keep: impl FnOnce() -> Out<T>) -> Out<Option<T>> {
        let mut j = lock(&self.0);
        if j.0 != id {
            return Ok(None);
        }
        j.1 = None;
        keep().map(Some)
    }
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    finding: Job,
    pub reviewing: Job,
    /// The last save of the screen, for its undo.
    saved: Mutex<Option<Saved>>,
    pub reminding: AtomicBool,
}

pub const METHODS: [&str; 24] = [
    "state", "rev", "clock.set", "find", "find.stop", "draft.save", "line.take", "file.read", "sum", "subs.save", "subs.undo", "subs.update", "subs.delete", "subs.decide",
    "subs.undecide", "subs.usage", "review.run", "review.stop", "currency.set", "rates.save", "sample.text", "sample.load", "sample.clear", "share.month_payments",
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App { host, env: Mutex::default(), finding: Job::default(), reviewing: Job::default(), saved: Mutex::default(), reminding: AtomicBool::new(false) })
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
        let data = std::env::temp_dir().join(format!("subscriptions-{}-{}-{n}", day::now_ms(), std::process::id()));
        *lock(&app.env) = Env { db: data.join("test.sqlite"), data, lang: lang.into(), config: json!({}), texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))), today: day::read(today) };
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

    pub fn money(&self, c: &Connection) -> Out<Money> {
        let lang = lock(&self.env).lang.clone();
        Ok(Money { cur: subs::currency(c, &lang)?.into(), lang })
    }

    pub fn book(&self, c: &Connection) -> Out<Book> {
        Book::read(c, self.money(c)?, self.today())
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
        Ok(json!({ "methods": methods, "tick": false, "page": false, "events": false, "tools": tools::list(false) }))
    }

    /// One change in one transaction.
    pub fn write(&self, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let out = work(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    fn state(&self, args: &Value) -> Rpc {
        let c = self.db()?;
        let book = self.book(&c)?;
        let (year, so_far) = book.saved();
        let lang = &book.money.lang;
        let shares = book.shares();
        let draft = db::setting(&c, "draft")?;
        Ok(json!({
            "rev": db::rev(&c)?, "today": day::write(book.today), "currency": book.money.cur, "currencies": crate::amount::CURRENCIES, "categories": cats::ALL,
            "empty": book.subs.is_empty(), "sample": book.subs.iter().filter(|x| x.sample).count(),
            "subs": book.in_order().into_iter().map(|x| book.sub_json(x)).collect::<Vec<_>>(), "top": book.top_json(),
            "shares": shares.iter().map(|(id, month, percent)| json!({ "category": id, "month": month, "percent": percent })).collect::<Vec<_>>(),
            "due": book.due_json(opt(args, "month").as_deref())?,
            "rates": book.others().iter().map(|(cur, rate, used)| json!({ "currency": cur, "rate": rate.map_or(String::new(), |n| subs::rate_text(n, lang)), "used": used })).collect::<Vec<_>>(),
            "review": review::state(self, &c, &book)?, "saved": { "year": year, "so_far": so_far },
            "draft": { "text": s_raw(&draft, "text"), "preview": draft["preview"], "finding": self.finding.running() },
        }))
    }

    /// For other plugins: the payments of one month, without the sample.
    pub fn month_payments(&self, args: &Value) -> Rpc {
        let month = s(args, "month");
        let (first, last) = day::month(&month).ok_or_else(|| user("bad.date"))?;
        let book = self.book(&self.db()?)?;
        let row = |p: &subs::Payment| json!({ "id": format!("{}:{}", p.sub.id, day::write(p.date)), "name": p.sub.name, "date": day::write(p.date), "amount": p.sub.amount, "currency": p.sub.currency });
        let rows: Vec<Value> = book.payments(first, last).iter().filter(|p| !p.sub.sample).map(row).collect();
        Ok(json!({ "month": month, "rows": rows }))
    }

    /// Finds the subscriptions in a text. The preview is kept, so it is there when the person comes back.
    fn find(&self, args: &Value) -> Rpc {
        let text = s_raw(args, "text");
        if text.trim().is_empty() {
            return Err(user("error.nothing"));
        }
        finder::check_size(text)?;
        let texts = self.env().texts;
        let (job, book) = {
            let c = self.db()?;
            let book = self.book(&c)?;
            // Asked again about the same text: a stop leaves the preview the person had.
            let was = db::setting(&c, "draft")?;
            let preview = if was["text"] == text { was["preview"].clone() } else { Value::Null };
            let job = self.finding.start();
            db::put_setting(&c, "draft", &json!({ "text": text, "preview": preview }))?;
            (job, book)
        };
        let ask = |system: &str, input: &Value, schema: &Value, timeout: u64| self.host.model_json(&self.model(), system, input, schema, timeout);
        let found = finder::preview(&self.finder(&book, &texts, &book.have()), &ask, text).map(|mut p| {
            p["sample"] = json!(sample::is(text, &sample::text(&book.money, &texts, book.today)));
            p
        });
        let kept = self.finding.settle(job, || {
            let preview = found?;
            self.write(|c| {
                db::put_setting(c, "draft", &json!({ "text": text, "preview": preview }))?;
                db::bump(c)?;
                Ok(json!({ "preview": preview }))
            })
        })?;
        Ok(kept.unwrap_or_else(|| json!({ "stopped": true })))
    }

    fn finder<'a>(&self, book: &Book, texts: &'a Texts, have: &'a [finder::Have]) -> finder::Ctx<'a> {
        finder::Ctx { currency: book.money.cur.clone(), lang: book.money.lang.clone(), today: book.today, texts, have }
    }

    fn take(&self, args: &Value) -> Rpc {
        let book = self.book(&self.db()?)?;
        let lines: Vec<String> = args["lines"].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(String::from)).collect();
        if lines.is_empty() {
            return Err(user("error.nothing"));
        }
        Ok(json!({ "row": finder::take(&self.finder(&book, &self.env().texts, &book.have()), &lines)? }))
    }

    fn read_file(&self, args: &Value) -> Rpc {
        let root = self.env().data.canonicalize().map_err(|_| user("error.file"))?;
        let path = PathBuf::from(s(args, "path")).canonicalize().map_err(|_| user("error.file"))?;
        let meta = path.metadata().ok().filter(|m| m.is_file() && path.starts_with(&root)).ok_or_else(|| user("error.file"))?;
        let bytes = if meta.len() <= FILE_BYTES { std::fs::read(&path).map_err(|_| user("error.file")) } else { Err(user("error.file_big")) };
        // The app copied the file here for this one reading.
        let _ = std::fs::remove_file(&path);
        Ok(json!({ "bytes": bytes? }))
    }

    /// What rows that are not saved yet come to.
    fn sum(&self, args: &Value) -> Rpc {
        let mut book = self.book(&self.db()?)?;
        book.subs.clear();
        let mut rows = vec![];
        for v in items(args) {
            let amount = subs::amount_of(v, &book.money);
            rows.push(match subs::read(v, &book.money, book.today, None) {
                Ok(sub) => {
                    let next = sub.next(book.today).map(day::write);
                    book.subs.push(sub);
                    json!({ "next": next, "amount": amount, "bad": [] })
                }
                Err(bad) => json!({ "next": null, "amount": amount, "bad": subs::told(&bad) }),
            });
        }
        let totals = book.totals();
        Ok(json!({ "month": round(totals.month), "year": round(totals.month * 12.0), "no_rate": totals.no_rate.len(), "rows": rows }))
    }

    fn save(&self, args: &Value) -> Rpc {
        if items(args).is_empty() {
            return Err(user("error.nothing"));
        }
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let mut book = self.book(&tx)?;
        let mut saved = match subs::save(&tx, &book, items(args), args["sample"] == true)? {
            Save::Done(saved) => saved,
            Save::Wrong(wrong) => return Ok(json!({ "wrong": wrong })),
        };
        if args["close_draft"] == true {
            saved.draft = Some(db::setting(&tx, "draft")?);
            db::put_setting(&tx, "draft", &Value::Null)?;
        }
        book.subs = subs::all(&tx)?.into_iter().filter(|x| saved.ids.contains(&x.id)).collect();
        tx.commit()?;
        let out = json!({ "ids": saved.ids, "batch": saved.batch, "year": round(book.totals().month * 12.0) });
        if saved.draft.is_some() {
            self.finding.stop();
        }
        *lock(&self.saved) = Some(saved);
        Ok(out)
    }

    fn undo(&self, args: &Value) -> Rpc {
        let mut last = lock(&self.saved);
        let saved = last.as_ref().filter(|x| args["batch"] == x.batch.as_str()).ok_or_else(|| user("error.too_far"))?;
        self.write(|c| {
            subs::undo(c, saved)?;
            if let Some(draft) = &saved.draft {
                db::put_setting(c, "draft", draft)?;
            }
            Ok(Value::Null)
        })?;
        *last = None;
        Ok(Value::Null)
    }

    /// Saves every rate or none.
    fn save_rates(&self, args: &Value) -> Rpc {
        self.write(|c| {
            let money = self.money(c)?;
            let mut set = vec![];
            let mut wrong = vec![];
            for (cur, v) in args["rates"].as_object().into_iter().flatten() {
                let known = subs::pick(&crate::amount::CURRENCIES, cur).filter(|x| *x != money.cur);
                let empty = v.is_null() || v.as_str().is_some_and(|t| t.trim().is_empty());
                match (known, subs::read_rate(v, &money.lang)) {
                    (None, _) => wrong.push(json!({ "currency": cur, "key": "bad.currency" })),
                    (Some(cur), rate) if empty || rate.is_some() => set.push((cur, rate)),
                    _ => wrong.push(json!({ "currency": cur, "key": "bad.rate" })),
                }
            }
            if !wrong.is_empty() {
                return Ok(json!({ "wrong": wrong }));
            }
            for (cur, rate) in set {
                subs::set_rate(c, &money, cur, rate)?;
            }
            Ok(json!({}))
        })
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        match name {
            "state" => self.state(args),
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)?, "today": day::write(self.today()) })),
            "clock.set" => {
                lock(&self.env).today = day::read(&s(args, "today"));
                Ok(Value::Null)
            }
            "find" => self.find(args),
            "find.stop" => {
                self.finding.stop();
                Ok(Value::Null)
            }
            "draft.save" => {
                let empty = opt(args, "text").is_none() && args["preview"].is_null();
                if empty {
                    self.finding.stop();
                }
                self.write(|c| {
                    db::put_setting(c, "draft", &if empty { Value::Null } else { json!({ "text": args["text"], "preview": args["preview"] }) })?;
                    Ok(Value::Null)
                })
            }
            "line.take" => self.take(args),
            "file.read" => self.read_file(args),
            "sum" => self.sum(args),
            "subs.save" => self.save(args),
            "subs.undo" => self.undo(args),
            "subs.update" => self.write(|c| {
                Ok(match subs::update(c, &self.money(c)?, self.today(), args)? {
                    Ok((_, sub)) => json!({ "ids": [sub.id] }),
                    Err(bad) => json!({ "wrong": [{ "row": 0, "bad": subs::told(&bad) }] }),
                })
            }),
            "subs.delete" => self.write(|c| Ok(json!({ "n": subs::delete(c, &ids(args))? }))),
            "subs.decide" => self.write(|c| {
                let (before, subs) = subs::decide(c, &ids(args), &s(args, "to"), self.today())?;
                Ok(json!({ "before": before, "year": self.book(c)?.cut_of(&subs) }))
            }),
            "subs.undecide" => self.write(|c| subs::undecide(c, &args["before"]).map(|_| Value::Null)),
            "subs.usage" => self.write(|c| {
                subs::set_usage(c, args["id"].as_i64().unwrap_or(0), subs::pick(&subs::USAGES, &s(args, "usage")))?;
                Ok(Value::Null)
            }),
            "review.run" => review::run(self),
            "review.stop" => {
                self.reviewing.stop();
                Ok(Value::Null)
            }
            "currency.set" => self.write(|c| subs::set_currency(c, &self.money(c)?, &s(args, "currency")).map(|_| Value::Null)),
            "rates.save" => self.save_rates(args),
            "sample.text" => Ok(json!({ "text": sample::text(&self.money(&self.db()?)?, &self.env().texts, self.today()) })),
            "sample.load" => self.write(|c| sample::load(c, &self.money(c)?, &self.env().texts, self.today()).map(|_| Value::Null)),
            "sample.clear" => self.write(|c| Ok(json!({ "n": sample::clear(c)? }))),
            "share.month_payments" => self.month_payments(args),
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

/// As it was written, blanks and all.
fn s_raw<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}

fn items(args: &Value) -> &[Value] {
    args["items"].as_array().map_or(&[], Vec::as_slice)
}

fn ids(args: &Value) -> Vec<i64> {
    let mut out: Vec<i64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    let mut seen = std::collections::HashSet::new();
    out.retain(|id| seen.insert(*id));
    out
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
            let ready = method == "activate" && result.is_ok();
            if let Some(id) = msg.get("id") {
                app.host.send(&response(id.clone(), result));
            }
            if ready {
                remind::start(&app);
            }
        });
    }
}
