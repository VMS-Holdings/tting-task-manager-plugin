//! The running plugin: what the screen reads and does. `call` is the whole list of what the screen can ask for.
use crate::book::{Bad, Known};
use crate::host::Host;
use crate::item::Item;
use crate::look::Week;
use crate::others::{Memory, SOURCES};
use crate::reader::{Ask, Ctx};
use crate::rpc::{Fault, NOT_FOUND, Out, Rpc, USER_ERROR, lock, s, user};
use crate::text::Texts;
use crate::{book, day, db, facts, layout, look, others, reader, sample, tools};
use chrono::{NaiveDate, NaiveDateTime};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

/// How long finding events may take before the screen stops waiting for it.
const READING: i64 = 90_000;
/// The same for the next 7 days, which reads the other places first.
const LOOKING: i64 = 100_000;
/// More than a widget has room for.
const GLANCED: usize = 30;
/// Marks under a day of the small month.
const MARKS: usize = 3;

#[derive(Default, Clone)]
pub struct Env {
    pub db: PathBuf,
    pub lang: String,
    pub config: Value,
    pub texts: Texts,
    /// Another moment in place of now, for pictures and checks.
    pub now: Option<NaiveDateTime>,
}

pub struct App {
    pub host: Host,
    pub others: Memory,
    env: Mutex<Env>,
}

pub const METHODS: [&str; 24] = [
    "state", "glance", "rev", "clock.set", "others.read", "event.get", "event.save", "event.delete", "event.restore", "list.save", "list.delete", "show", "read", "read.stop", "draft.save", "save", "undo",
    "look.run", "look.stop", "look.add", "look.undo", "sample.load", "sample.clear", "sample.text",
];

impl App {
    pub fn new(host: Host) -> Arc<Self> {
        Arc::new(App { host, others: Memory::default(), env: Mutex::default() })
    }

    /// For the MCP server: the same data, no app to ask. The app's language and settings were kept when it last ran.
    pub fn alone(data: PathBuf, dir: &Path) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let path = db::db_path(&data, None);
        let kept = |key: &str| db::open(&path).ok().and_then(|c| db::setting(&c, key).ok()).unwrap_or(Value::Null);
        let lang = kept("lang").as_str().map(String::from).or_else(|| crate::app_env("LANG")).unwrap_or_else(|| "en".into());
        let config = kept("config");
        *lock(&app.env) = Env { db: path, lang, config, texts: Texts::load(dir), now: None };
        app
    }

    #[cfg(test)]
    pub fn test(lang: &str) -> Arc<Self> {
        let app = App::new(Host::new(false));
        let db = std::env::temp_dir().join(format!("calendar-{}", day::batch())).join("test.sqlite");
        *lock(&app.env) = Env { db, lang: lang.into(), config: json!({}), texts: Texts::load(Path::new(env!("CARGO_MANIFEST_DIR"))), now: day::read_moment("2026-12-29T13:00") };
        app
    }

    pub fn env(&self) -> Env {
        lock(&self.env).clone()
    }

    pub fn db(&self) -> Out<Connection> {
        let path = lock(&self.env).db.clone();
        let mut c = db::open(&path)?;
        if book::no_lists(&c)? {
            let e = self.env();
            let tx = c.transaction()?;
            book::seed(&tx, &e.texts, &e.lang)?;
            tx.commit()?;
        }
        Ok(c)
    }

    pub fn model(&self) -> String {
        lock(&self.env).config["model"].as_str().unwrap_or("auto").to_string()
    }

    pub fn now(&self) -> NaiveDateTime {
        let set = lock(&self.env).now;
        set.unwrap_or_else(day::now)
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
        for (k, v) in [("methods", json!(METHODS)), ("tick", json!(false)), ("page", json!(false)), ("events", json!(false)), ("tools", json!(tools::list(false)))] {
            told[k] = v;
        }
        Ok(told)
    }

    /// One change in one transaction. An open screen sees it by the raised `rev`.
    pub fn change(&self, work: impl FnOnce(&Connection) -> Rpc) -> Rpc {
        let mut c = self.db()?;
        let tx = c.transaction()?;
        let before = tx.total_changes();
        let out = work(&tx)?;
        if tx.total_changes() > before {
            db::bump(&tx)?;
        }
        tx.commit()?;
        Ok(out)
    }

    fn sunday_first(&self) -> bool {
        let e = lock(&self.env);
        match e.config["week_start"].as_str() {
            Some("sunday") => true,
            Some("monday") => false,
            _ => ["ko", "ja", "en", "pt-BR"].contains(&e.lang.as_str()),
        }
    }

    /// Everything shown that touches the days.
    pub fn items(&self, c: &Connection, from: NaiveDate, to: NaiveDate) -> Out<Vec<Item>> {
        let mut out = vec![];
        for e in book::between(c, from, to)? {
            out.extend(e.starts(from, to).into_iter().map(|d| Item::own(&e, d)).filter(|i| i.last() >= from));
        }
        let off = others::off(c)?;
        out.extend(sample::dates(c, from, to)?.into_iter().filter(|(source, _)| !off.contains(source)).map(|(source, d)| Item::other(source, d, true)));
        for source in SOURCES.iter().filter(|x| !off.contains(&x.id)) {
            out.extend(self.others.between(source.id, from, to).into_iter().map(|d| Item::other(source.id, d, false)));
        }
        Ok(out)
    }

    fn state(&self, args: &Value) -> Rpc {
        let c = self.db()?;
        let now = self.now();
        let today = now.date();
        let mut view = db::setting(&c, "view")?.as_str().unwrap_or("month").to_string();
        if let Some(asked) = args["view"].as_str().filter(|v| ["month", "week"].contains(v) && *v != view) {
            view = asked.into();
            db::put_setting(&c, "view", &json!(view))?;
        }
        let date = args["date"].as_str().and_then(day::read).unwrap_or(today);
        let (month, sunday) = (view == "month", self.sunday_first());
        let (from, to) = layout::range(date, month, sunday);
        let items = self.items(&c, from, to)?;
        let (events, dates) = sample::count(&c)?;
        let (off, sampled) = (others::off(&c)?, sample::sources(&c)?);
        let other = |id: &'static str| {
            let shown = !off.contains(&id);
            json!({ "id": id, "shown": shown, "status": if shown { self.others.status(id) } else { "off" }, "n": items.iter().filter(|i| i.source == id).count(),
                "partial": shown && self.others.partial(id), "sample": sampled.iter().any(|x| x == id) })
        };
        let lists = book::lists(&c)?;
        let week = Week::read(self, &c)?;
        let (first, last) = look::ahead(today);
        Ok(json!({
            "rev": db::rev(&c)?, "today": day::write(today), "now": day::write_time(day::minutes(now)), "week_start": i64::from(!sunday), "view": view, "date": day::write(date),
            "from": day::write(from), "to": day::write(to), "own": book::count(&c)?, "sample": events + dates, "last_list": book::last_list(&c, &lists)?,
            "lists": lists.iter().map(book::List::json).collect::<Vec<_>>(), "others": SOURCES.iter().map(|x| other(x.id)).collect::<Vec<_>>(),
            "days": layout::days(&items, from, to), "weeks": month.then(|| layout::weeks(&items, from, to)), "week": (!month).then(|| layout::week(&items, from)),
            "next": { "from": day::write(first), "to": day::write(last), "n": week.n(), "running": running(&db::setting(&c, "look_job")?, LOOKING), "look": look::kept(self, &c, &week)? },
            "draft": draft(&c)?, "items": items.into_iter().map(|i| (i.key.clone(), i.json())).collect::<Map<_, _>>(),
        }))
    }

    /// For the widgets: what comes next in the 7 days, and this month in marks. Unlike `state` it leaves the view of the window alone.
    fn glance(&self) -> Rpc {
        let c = self.db()?;
        let now = self.now();
        let today = now.date();
        let sunday = self.sunday_first();
        let (from, to) = layout::range(today, true, sunday);
        let (first, last) = look::ahead(today);
        let items = self.items(&c, from.min(first), to.max(last))?;
        let lists = book::lists(&c)?;
        let color = |i: &Item| lists.iter().find(|l| Some(l.id) == i.list).map(|l| l.color.clone());
        let mark = |i: &Item| json!({ "color": color(i), "source": i.source });
        let next: Vec<(NaiveDate, &Item)> = facts::ahead(&items, now).into_iter().filter(|(on, _)| *on <= last).collect();
        let row = |(on, i): &(NaiveDate, &Item)| {
            let mut v = i.json();
            let (d, minutes) = facts::over(i);
            v["on"] = json!(day::write(*on));
            v["over"] = json!(format!("{}T{:02}:{:02}", day::write(d), minutes / 60, minutes % 60));
            v["color"] = json!(color(i));
            v
        };
        let on = |d: NaiveDate| {
            let mut of: Vec<&Item> = items.iter().filter(|i| i.touches(d)).collect();
            of.sort_by(|a, b| a.order(b, d));
            json!({ "date": day::write(d), "n": of.len(), "marks": of.iter().take(MARKS).map(|i| mark(i)).collect::<Vec<_>>() })
        };
        let off = others::off(&c)?;
        let places: Vec<&str> = SOURCES.iter().map(|x| x.id).filter(|id| !off.contains(id)).collect();
        let any = |status: &str| places.iter().any(|id| self.others.status(id) == status);
        Ok(json!({
            "rev": db::rev(&c)?, "news": self.others.news(), "today": day::write(today), "now": day::write_time(day::minutes(now)), "from": day::write(from), "to": day::write(to),
            "own": book::count(&c)?, "next": next.iter().take(GLANCED).map(row).collect::<Vec<_>>(), "days": (0..=day::days(from, to)).map(|n| on(day::plus(from, n))).collect::<Vec<_>>(),
            "places": places, "waiting": any("waiting"), "failed": any("failed"), "off": places.is_empty() && lists.iter().all(|l| !l.shown),
        }))
    }

    fn read_other(&self, args: &Value) -> Rpc {
        let source = others::source(&s(args, "id")).ok_or_else(|| user("error.failed"))?;
        if others::off(&self.db()?)?.contains(&source.id) {
            return Ok(json!({ "status": "off", "changed": false }));
        }
        let today = self.now().date();
        let from = args["from"].as_str().and_then(day::read).unwrap_or(today);
        let to = args["to"].as_str().and_then(day::read).unwrap_or(from);
        let changed = self.others.read(self, source, &[(from, to), look::ahead(today)]);
        Ok(json!({ "status": self.others.status(source.id), "changed": changed }))
    }

    fn save_event(&self, args: &Value) -> Rpc {
        let prepares = [&args["prepares"], &args["event"]["prepares"]].into_iter().find_map(Value::as_str).filter(|k| others::of_key(k).is_some_and(|x| x.deadlines));
        self.change(|c| {
            let new = match book::read(&args["event"], &book::lists(c)?) {
                Ok(e) => e,
                Err(bad) => return Ok(json!({ "bad": bad })),
            };
            if let Some(id) = args["id"].as_i64() {
                return Ok(json!({ "id": book::change(c, id, only(args)?, new)?, "batch": null }));
            }
            let (ids, batch) = book::add(c, vec![book::Event { prepares: prepares.map(String::from), ..new }])?;
            Ok(json!({ "id": ids[0], "batch": batch }))
        })
    }

    /// Saves every row or none. Rows that cannot be saved come back with the boxes to correct.
    fn save_rows(&self, args: &Value) -> Rpc {
        let rows = args["rows"].as_array().filter(|a| !a.is_empty()).ok_or_else(|| user("error.nothing"))?;
        if rows.len() > book::MOST {
            return Err(user("error.too_many"));
        }
        self.change(|c| {
            let lists = book::lists(c)?;
            let (mut events, mut bad) = (vec![], Bad::new());
            for (n, row) in rows.iter().enumerate() {
                match book::read(row, &lists) {
                    Ok(e) => events.push(e),
                    Err(b) => drop(bad.insert(n.to_string(), Value::Object(b))),
                }
            }
            if !bad.is_empty() {
                return Ok(json!({ "bad": bad }));
            }
            let first = events.iter().filter_map(book::Event::first).min().map(day::write);
            let (ids, batch) = book::add(c, events)?;
            db::forget(c, "draft")?;
            Ok(json!({ "ids": ids, "batch": batch, "first": first }))
        })
    }

    /// Finds events in a text. The preview is kept, so it is there when the person comes back; an answer after `read.stop` is dropped.
    pub fn read_with(&self, text: &str, work: impl FnOnce(&Ctx, Ask) -> Rpc) -> Rpc {
        let c = self.db()?;
        let job = day::batch();
        db::put_setting(&c, "draft", &json!({ "text": text, "preview": null, "job": job, "at": day::now_ms() }))?;
        let known = Known::load(&c)?;
        let have = |title: &str, date: NaiveDate, time: Option<&str>| known.have(title, date, time);
        let lists = book::lists(&c)?.into_iter().map(|l| (l.id, l.name)).collect();
        let ctx = Ctx { today: self.now().date(), lang: self.env().lang, lists, have: &have };
        let model = self.model();
        let preview = work(&ctx, &|system, input, schema, timeout| self.host.model_json(&model, system, input, schema, timeout));
        self.change(|c| {
            if db::setting(c, "draft")?["job"] != json!(job) {
                return Ok(json!({ "stopped": true }));
            }
            db::put_setting(c, "draft", &json!({ "text": text, "preview": preview.as_ref().ok() }))?;
            Ok(json!({}))
        })
        .and_then(|out| if out["stopped"] == true { Ok(out) } else { Ok(json!({ "preview": preview? })) })
    }

    fn save_draft(&self, args: &Value) -> Rpc {
        let (text, preview) = (args["text"].as_str().unwrap_or_default(), &args["preview"]);
        let c = self.db()?;
        let was = db::setting(&c, "draft")?;
        // The screen saves what was typed a moment late, when finding may have begun on that very text.
        if was["text"] == text && running(&was, READING) {
            return Ok(json!({}));
        }
        if text.trim().is_empty() && preview.is_null() {
            db::forget(&c, "draft")?;
        } else {
            db::put_setting(&c, "draft", &json!({ "text": text, "preview": preview }))?;
        }
        Ok(json!({}))
    }

    fn run_look(&self) -> Rpc {
        let c = self.db()?;
        let job = day::batch();
        db::put_setting(&c, "look_job", &json!({ "job": job, "at": day::now_ms() }))?;
        let (from, to) = look::ahead(self.now().date());
        let made = others::off(&c).and_then(|off| {
            self.others.read_all(self, &off, from, to);
            look::make(self)
        });
        let out = self.change(|c| {
            if db::setting(c, "look_job")?["job"] != json!(job) {
                return Ok(json!({ "stopped": true }));
            }
            db::forget(c, "look_job")?;
            if let Ok(look) = &made {
                db::put_setting(c, "look", look)?;
            }
            Ok(json!({}))
        })?;
        if out["stopped"] == true {
            return Ok(out);
        }
        made?;
        Ok(json!({ "look": look::kept(self, &c, &Week::read(self, &c)?)? }))
    }

    pub fn call(&self, name: &str, args: &Value) -> Rpc {
        let id = |k: &str| args[k].as_i64().unwrap_or(0);
        match name {
            "state" => self.state(args),
            "glance" => self.glance(),
            "rev" => {
                let now = self.now();
                Ok(json!({ "rev": db::rev(&self.db()?)?, "news": self.others.news(), "today": day::write(now.date()), "now": day::write_time(day::minutes(now)) }))
            }
            "clock.set" => {
                lock(&self.env).now = day::read_moment(&s(args, "now"));
                Ok(Value::Null)
            }
            "others.read" => self.read_other(args),
            "event.get" => {
                let mut event = book::get(&self.db()?, id("id"))?.json();
                event["day"] = json!(args["day"].as_str());
                Ok(json!({ "event": event }))
            }
            "event.save" => self.save_event(args),
            "event.delete" => self.change(|c| Ok(json!({ "removed": book::delete(c, id("id"), only(args)?)? }))),
            "event.restore" => self.change(|c| Ok(json!({ "id": book::restore(c, &args["removed"])? }))),
            "list.save" => self.change(|c| match book::save_list(c, args["id"].as_i64(), &s(args, "name"), &s(args, "color"))? {
                Ok(id) => Ok(json!({ "id": id })),
                Err(bad) => Ok(json!({ "bad": bad })),
            }),
            "list.delete" => self.change(|c| Ok(json!({ "moved": book::delete_list(c, id("id"), id("to"))? }))),
            "show" => self.change(|c| {
                book::show(c, &args["id"], args["on"].as_bool().unwrap_or(true))?;
                Ok(json!({}))
            }),
            "read" => {
                let text = args["text"].as_str().unwrap_or_default();
                reader::check_size(text)?;
                self.read_with(text, |ctx, ask| reader::read(ctx, ask, text))
            }
            "read.stop" => self.change(|c| {
                let was = db::setting(c, "draft")?;
                if was["job"].is_string() {
                    db::put_setting(c, "draft", &json!({ "text": was["text"], "preview": null }))?;
                }
                Ok(json!({}))
            }),
            "draft.save" => self.save_draft(args),
            "save" => self.save_rows(args),
            "undo" => self.change(|c| {
                let n = book::undo(c, &s(args, "batch"))?;
                if args["draft"].is_object() {
                    db::put_setting(c, "draft", &json!({ "text": args["draft"]["text"].as_str().unwrap_or_default(), "preview": args["draft"]["preview"] }))?;
                }
                Ok(json!({ "n": n }))
            }),
            "look.run" => self.run_look(),
            "look.stop" => self.change(|c| {
                db::forget(c, "look_job")?;
                Ok(json!({}))
            }),
            "look.add" => self.change(|c| look::add(self, c, &s(args, "card"))),
            "look.undo" => self.change(|c| look::undo(c, &s(args, "card"))),
            "sample.load" => {
                let e = self.env();
                self.change(|c| Ok(json!({ "added": sample::load(c, &e.texts, &e.lang, self.now().date())? })))
            }
            "sample.clear" => self.change(|c| Ok(json!({ "n": sample::clear(c)? }))),
            "sample.text" => {
                let e = self.env();
                Ok(json!({ "text": sample::text(&e.texts, &e.lang, self.now().date()) }))
            }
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

/// The occurrence meant, when it is only one.
fn only(args: &Value) -> Out<Option<NaiveDate>> {
    match &args["only"] {
        Value::Null => Ok(None),
        v => v.as_str().and_then(day::read).map(Some).ok_or_else(|| user("error.gone")),
    }
}

/// A job whose process went away does not run for ever.
fn running(job: &Value, most: i64) -> bool {
    job["job"].is_string() && job["at"].as_i64().is_some_and(|at| (0..most).contains(&day::now_ms().saturating_sub(at)))
}

fn draft(c: &Connection) -> Rpc {
    let v = db::setting(c, "draft")?;
    Ok(if v.is_null() { v } else { json!({ "text": v["text"], "preview": v["preview"], "reading": running(&v, READING) }) })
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
