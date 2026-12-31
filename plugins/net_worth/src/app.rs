//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::budget;
use crate::changes::{self, Changes};
use crate::host::Host;
use crate::look::{self, Key};
use crate::money::{CURRENCIES, places};
use crate::records::{self, Book, Record};
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, opt, s, user};
use crate::sums::{self, Sums};
use crate::text::Texts;
use crate::{day, db, dec, edits, money, preview, reader, sample, tools, undo};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

/// How long a reading may stay unanswered before the screen stops waiting for it.
const READING_MS: i64 = 105_000;
const FILE_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    pub data: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Arc<Texts>,
    /// Another day in place of today, for pictures and checks.
    pub today: Option<NaiveDate>,
}

/// What every piece of work needs to know: whose language, which day.
pub struct Ctx {
    pub lang: String,
    pub today: NaiveDate,
    pub texts: Arc<Texts>,
}

pub struct App {
    pub host: Host,
    env: Mutex<Env>,
    /// The looks being made, each with the number of its run.
    looking: Mutex<HashMap<Key, u64>>,
    runs: AtomicU64,
}

pub const METHODS: [&str; 31] = [
    "state", "rev", "clock.set", "read", "read.stop", "draft.save", "file.read", "preview.calc", "preview.move", "preview.save", "undo", "item.check", "item.merge", "item.save", "item.trade", "item.close",
    "item.reopen", "item.delete", "bulk.check", "bulk.save", "rates.save", "currency.set", "record.delete", "look", "look.stop", "budget.read", "hide.set", "sample.load", "sample.clear", "sample.text",
    "sample.keep",
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App { host, env: Mutex::default(), looking: Mutex::default(), runs: AtomicU64::new(0) })
    }

    /// For the MCP server: the same data, no app to ask. The app's language and settings were kept when it last ran.
    pub fn alone(data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let path = db::db_path(&data, None);
        let kept = |key: &str| db::open(&path).ok().and_then(|c| db::setting(&c, key).ok()).unwrap_or(Value::Null);
        let lang = kept("lang").as_str().map(String::from).or_else(|| crate::app_env("LANG")).unwrap_or_else(|| "en".into());
        let config = kept("config");
        *lock(&app.env) = Env { db: path, data, lang, config, texts: Arc::new(Texts::load(dir)), today: None };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str, today: &str) -> Arc<Self> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let app = App::new(Host::new(false));
        let data = std::env::temp_dir().join(format!("net-worth-{}-{}-{}", std::process::id(), day::now_ms(), SEQ.fetch_add(1, Ordering::Relaxed)));
        let texts = Arc::new(Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))));
        *lock(&app.env) = Env { db: data.join("test.sqlite"), data, lang: lang.into(), config: Value::Null, texts, today: day::read(today) };
        app
    }

    fn env(&self) -> Env {
        lock(&self.env).clone()
    }

    pub fn ctx(&self) -> Ctx {
        let e = self.env();
        Ctx { today: e.today.unwrap_or_else(day::today), lang: e.lang, texts: e.texts }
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
            e.data = PathBuf::from(h["data_dir"].as_str().ok_or(Fault(-32602, "host.data_dir is required".into()))?);
            e.db = db::db_path(&e.data, h["db_path"].as_str());
            e.lang = h["lang"].as_str().unwrap_or("en").into();
            e.config = h["config"].clone();
            e.texts = Arc::new(Texts::load(&h["dir"].as_str().map_or_else(crate::plugin_dir, PathBuf::from)));
        }
        self.keep();
        let mut told = tools::contract();
        (told["methods"], told["tools"]) = (json!(METHODS), json!(tools::list(false)));
        (told["tick"], told["page"], told["events"]) = (json!(false), json!(false), json!(false));
        Ok(told)
    }

    fn state(&self, args: &Value) -> Rpc {
        let (c, ctx) = (self.db()?, self.ctx());
        let book = Book::read(&c, &ctx.lang)?;
        let base = &book.rates.base;
        let records = records::all(&c, base)?;
        let sums = book.sums();
        let of = |x: Option<_>| x.map(|(a, b)| Changes::new(&book, a, b));
        let changes = of(changes::pick(&records, asked(args, "a"), asked(args, "b"))?);
        let delta = of(changes::pick(&records, None, None)?).map(|d| json!({ "from": day::write(d.a.date), "amount": d.diff() }));
        let look = changes.as_ref().map_or(Ok(Value::Null), |ch| look::kept(&c, ch, &ch.facts(&book, ctx.today), budget::kept(&c, ch)?.as_ref()))?;
        let looking = changes.as_ref().is_some_and(|ch| lock(&self.looking).contains_key(&look::key(ch)));
        let shown = |i| sums::shown(i, &sums, &book.rates, &ctx.lang, ctx.today);
        let mut closed: Vec<_> = book.items.iter().filter(|i| !i.open()).collect();
        closed.sort_by_key(|i| (std::cmp::Reverse(i.closed_on), i.id));
        Ok(json!({
            "rev": db::rev(&c)?, "today": day::write(ctx.today), "base": base, "places": CURRENCIES.iter().map(|x| (x.to_string(), json!(places(x)))).collect::<serde_json::Map<_, _>>(), "currencies": CURRENCIES,
            "empty": book.items.is_empty(), "hide": db::setting(&c, "hide")? == true, "sample": sample::state(&c)?, "draft": self.draft(&c, &ctx, &book)?,
            "sum": sum_json(&sums, delta), "mix": sums::mix(&sums), "items": book.open().map(shown).collect::<Vec<_>>(), "closed": closed.into_iter().map(shown).collect::<Vec<_>>(),
            "fx": fx(&book, &ctx.lang), "records": records::shown(&book, &records), "changes": changes.as_ref().map(Changes::json), "look": look, "looking": looking,
        }))
    }

    /// What the person was writing. A reading that never came back is a text again.
    fn draft(&self, c: &Connection, ctx: &Ctx, book: &Book) -> Rpc {
        let v = db::setting(c, "draft")?;
        if v.is_null() {
            return Ok(v);
        }
        let reading = v["job"].is_string() && day::now_ms() - v["at"].as_i64().unwrap_or(0) < READING_MS;
        let preview = if v["preview"].is_object() { preview::with_calc(ctx, book, v["preview"].clone()) } else { Value::Null };
        Ok(json!({ "text": v["text"], "reading": reading, "preview": preview }))
    }

    /// Reads the text into a preview. The preview is kept, so it is there when the person comes back; an answer after `read.stop` is dropped.
    fn read(&self, args: &Value) -> Rpc {
        let text = args["text"].as_str().unwrap_or_default().to_string();
        reader::check_size(&text)?;
        let (mut c, ctx) = (self.db()?, self.ctx());
        let job = json!(format!("{}-{}", day::now_ms(), self.runs.fetch_add(1, Ordering::Relaxed)));
        db::put_setting(&c, "draft", &json!({ "text": text, "job": job, "at": day::now_ms() }))?;
        let preview = reader::preview(self, &ctx, &Book::read(&c, &ctx.lang)?, &text);
        let tx = c.transaction()?;
        if db::setting(&tx, "draft")?["job"] != job {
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
        let bytes = if meta.len() <= FILE_BYTES { std::fs::read(&path).map_err(|_| user("error.file")) } else { Err(user("error.file_size")) };
        // The app copied the file here for this one reading.
        let _ = std::fs::remove_file(&path);
        Ok(json!({ "bytes": bytes? }))
    }

    fn read_budget(&self, args: &Value) -> Rpc {
        let (book, records) = self.compared()?;
        let Some((a, b)) = changes::pick(&records, asked(args, "a"), asked(args, "b"))? else { return Ok(Value::Null) };
        let seen = budget::read(self, &Changes::new(&book, a, b))?;
        Ok(seen.map_or(Value::Null, |x| json!({ "a": day::write(a.date), "b": day::write(b.date), "budget": x.json() })))
    }

    fn compared(&self) -> Out<(Book, Vec<Record>)> {
        let c = self.db()?;
        let book = Book::read(&c, &self.ctx().lang)?;
        let records = records::all(&c, &book.rates.base)?;
        Ok((book, records))
    }

    fn look(&self, args: &Value) -> Rpc {
        let (c, ctx) = (self.db()?, self.ctx());
        let (book, records) = self.compared()?;
        let Some((a, b)) = changes::pick(&records, asked(args, "a"), asked(args, "b"))? else { return Ok(json!({})) };
        let changes = Changes::new(&book, a, b);
        let (key, run) = (look::key(&changes), self.runs.fetch_add(1, Ordering::Relaxed));
        {
            let mut looking = lock(&self.looking);
            if looking.contains_key(&key) {
                return Ok(json!({ "running": true }));
            }
            looking.insert(key.clone(), run);
        }
        let made = look::make(self, &ctx, &book, &changes);
        {
            let mut looking = lock(&self.looking);
            if looking.get(&key) != Some(&run) {
                return Ok(json!({ "stopped": true }));
            }
            looking.remove(&key);
        }
        look::keep(&c, &key, &made)?;
        Ok(json!({}))
    }

    /// One change in one transaction: all of it or nothing.
    fn write(&self, work: impl FnOnce(&Ctx, &Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let ctx = self.ctx();
        let tx = c.transaction()?;
        let out = work(&ctx, &tx)?;
        tx.commit()?;
        Ok(out)
    }

    fn set(&self, key: &str, value: Value) -> Rpc {
        self.write(|_, c| {
            db::put_setting(c, key, &value)?;
            db::bump(c)?;
            Ok(Value::Null)
        })
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        let id = args["id"].as_i64().unwrap_or(0);
        let book = |ctx: &Ctx| Book::read(&self.db()?, &ctx.lang);
        let ctx = || self.ctx();
        match name {
            "state" => self.state(args),
            "rev" => Ok(json!({ "rev": db::rev(&self.db()?)?, "today": day::write(ctx().today) })),
            "clock.set" => {
                lock(&self.env).today = day::read(&s(args, "date"));
                Ok(Value::Null)
            }
            "read" => self.read(args),
            "read.stop" => self.write(|_, c| {
                let text = db::setting(c, "draft")?["text"].clone();
                db::put_setting(c, "draft", &json!({ "text": text }))?;
                Ok(Value::Null)
            }),
            "draft.save" => self.write(|_, c| {
                let empty = opt(args, "text").is_none() && args["preview"].is_null();
                db::put_setting(c, "draft", &if empty { Value::Null } else { json!({ "text": args["text"], "preview": args["preview"] }) })?;
                Ok(Value::Null)
            }),
            "file.read" => self.read_file(args),
            "preview.calc" => Ok(preview::calc(&ctx(), &book(&ctx())?, &args["preview"])),
            "preview.move" => preview::move_row(&ctx(), &book(&ctx())?, args),
            "preview.save" => self.write(|x, c| preview::save(x, c, &args["preview"])),
            "undo" => self.write(|_, c| undo::back(c, &s(args, "undo"))),
            "item.check" => edits::check(&ctx(), &self.db()?, args),
            "item.merge" => edits::merge(&ctx(), &self.db()?, args),
            "item.save" => self.write(|x, c| edits::save(x, c, args)),
            "item.trade" => self.write(|x, c| edits::trade(x, c, args)),
            "item.close" => self.write(|x, c| Ok(json!({ "undo": edits::close(x, c, id)? }))),
            "item.reopen" => self.write(|x, c| Ok(json!({ "undo": edits::reopen(x, c, id)? }))),
            "item.delete" => self.write(|x, c| Ok(json!({ "n": edits::delete(x, c, &ids(args))? }))),
            "bulk.check" => edits::bulk_check(&ctx(), &self.db()?, args),
            "bulk.save" => self.write(|x, c| edits::bulk_save(x, c, args)),
            "rates.save" => self.write(|x, c| edits::save_rates(x, c, args)),
            "currency.set" => self.write(|_, c| {
                records::set_base(c, &s(args, "currency"))?;
                // A waiting preview was read in the currency before.
                let text = db::setting(c, "draft")?["text"].clone();
                db::put_setting(c, "draft", &if text.is_null() { Value::Null } else { json!({ "text": text }) })?;
                Ok(Value::Null)
            }),
            "record.delete" => self.write(|_, c| records::delete(c, &s(args, "date")).map(|_| Value::Null)),
            "look" => self.look(args),
            "budget.read" => self.read_budget(args),
            "look.stop" => {
                lock(&self.looking).clear();
                Ok(Value::Null)
            }
            "hide.set" => self.set("hide", json!(args["on"] == true)),
            "sample.load" => self.write(|x, c| Ok(json!({ "added": sample::load(x, c)? }))),
            "sample.clear" => self.write(|x, c| sample::clear(x, c).map(|_| Value::Null)),
            "sample.text" => Ok(json!({ "text": sample::text(&ctx(), &records::base(&self.db()?, &ctx().lang)?) })),
            "sample.keep" => self.set("sample_offer", json!("done")),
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

fn asked(args: &Value, key: &str) -> Option<NaiveDate> {
    opt(args, key).and_then(|d| day::read(&d))
}

pub fn ids(args: &Value) -> Vec<i64> {
    let mut ids: Vec<i64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn sum_json(s: &Sums, delta: Option<Value>) -> Value {
    let interest = (s.with_interest > 0).then(|| json!({ "month": s.interest, "missing": s.interest_missing }));
    let gain = (s.invests > 0).then(|| json!({ "amount": s.gain(), "pct": s.gain_pct().map(dec::json), "skipped": s.skipped, "foreign": s.gain_foreign }));
    json!({ "net": s.net(), "assets": s.assets, "loans": s.loans, "delta": delta, "interest": interest, "gain": gain, "no_rate": s.no_rate, "no_price": s.no_price })
}

/// The foreign currencies that items use or that have a rate.
fn fx(book: &Book, lang: &str) -> Vec<Value> {
    let used = |cur: &str| book.items.iter().any(|i| i.cur == cur);
    let some = CURRENCIES.into_iter().filter(|cur| *cur != book.rates.base && (used(cur) || book.rates.of.contains_key(*cur)));
    some.map(|cur| json!({ "currency": cur, "value": book.rates.of.get(cur).map_or(String::new(), |d| money::write(*d, 0, lang)), "on": book.rates_on.get(cur), "used": used(cur) })).collect()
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
