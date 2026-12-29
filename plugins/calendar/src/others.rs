//! Dates of the app and of other plugins. They are only read, and only remembered while the plugin runs.
//! A new place is one row of `SOURCES`, its id in `requires.plugins`, and a function that reads its answer.
use crate::host::Host;
use crate::rpc::{Out, lock};
use crate::{day, db};
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

/// How long one place may take to answer.
const LIMIT: Duration = if cfg!(test) { Duration::from_millis(300) } else { Duration::from_secs(5) };
/// More than the screen or a tool ever shows at once.
const MONTHS: i64 = 100;
const TITLE: usize = 200;

pub struct Source {
    pub id: &'static str,
    /// Its dates can be deadlines to get ready for.
    pub deadlines: bool,
    /// Where a person changes them, for the assistant.
    pub home: &'static str,
    /// It gives one month at a time.
    by_month: bool,
    read: fn(&Asker, &str) -> Result<Found, String>,
}

/// In the order of the screen.
pub const SOURCES: [Source; 4] = [
    Source { id: "tasks", deadlines: true, home: "the app's own task list", by_month: false, read: tasks },
    Source { id: "subscriptions", deadlines: false, home: "the Subscriptions plugin", by_month: true, read: subscriptions },
    Source { id: "work_notes", deadlines: true, home: "the Work notes plugin", by_month: false, read: work_notes },
    Source { id: "class_timetable", deadlines: true, home: "the Class timetable plugin", by_month: false, read: class_timetable },
];

pub fn source(id: &str) -> Option<&'static Source> {
    SOURCES.iter().find(|x| x.id == id)
}

/// The place a key such as `tasks|task:T-3` is of.
pub fn of_key(key: &str) -> Option<&'static Source> {
    let (id, rest) = key.split_once('|')?;
    source(id).filter(|_| !rest.is_empty() && key.len() <= 400)
}

/// One date of another place.
#[derive(Debug, Clone, PartialEq)]
pub struct Dated {
    pub key: String,
    pub title: String,
    pub date: NaiveDate,
    pub time: Option<(i64, i64)>,
    /// The time of day when there is only one.
    pub at: Option<i64>,
    pub kind: &'static str,
    pub deadline: bool,
    pub amount: Option<i64>,
    pub currency: Option<String>,
    pub place: String,
    pub open: Value,
}

impl Dated {
    pub fn new(source: &Source, key: String, title: String, date: NaiveDate, from: Option<i64>, to: Option<i64>) -> Self {
        let time = from.zip(to).filter(|t| t.1 > t.0);
        let kind = match (source.deadlines, time) {
            (_, Some(_)) => "class",
            (true, None) => "due",
            (false, None) => "pay",
        };
        let at = if time.is_some() { None } else { from };
        let open = json!({ "kind": "go", "route": { "screen": "plugin", "key": source.id } });
        Dated { key, title, date, time, at, kind, deadline: source.deadlines, amount: None, currency: None, place: String::new(), open }
    }
}

struct Found {
    dates: Vec<Dated>,
    /// The place itself held some back.
    partial: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Status {
    Ok,
    None,
    Failed,
}

#[derive(Debug, Clone, PartialEq)]
struct Kept {
    status: Status,
    partial: bool,
    /// By month, or all under an empty name.
    parts: BTreeMap<String, Vec<Dated>>,
}

#[derive(Default)]
pub struct Memory(Mutex<HashMap<&'static str, Kept>>);

impl Memory {
    pub fn status(&self, id: &str) -> &'static str {
        match lock(&self.0).get(id).map(|k| k.status) {
            None => "waiting",
            Some(Status::Ok) => "ok",
            Some(Status::None) => "none",
            Some(Status::Failed) => "failed",
        }
    }

    pub fn partial(&self, id: &str) -> bool {
        lock(&self.0).get(id).is_some_and(|k| k.partial)
    }

    /// Has it never given an answer since the plugin started?
    pub fn unread(&self, id: &str) -> bool {
        lock(&self.0).get(id).is_none_or(|k| k.status == Status::Failed && k.parts.is_empty())
    }

    pub fn between(&self, id: &str, from: NaiveDate, to: NaiveDate) -> Vec<Dated> {
        let memory = lock(&self.0);
        let all = memory.get(id).into_iter().flat_map(|k| k.parts.values().flatten());
        all.filter(|d| (from..=to).contains(&d.date)).cloned().collect()
    }

    /// Reads one place again. Whether anything differs from before.
    pub fn read(&self, host: &Host, source: &'static Source, ranges: &[(NaiveDate, NaiveDate)]) -> bool {
        let ask = Asker { host, until: Instant::now() + LIMIT };
        let mut parts: Vec<String> = vec![String::new()];
        if source.by_month {
            parts = ranges.iter().flat_map(|(from, to)| day::months(*from, day::plus(*from, MONTHS).min(*to))).collect();
            parts.sort();
            parts.dedup();
        }
        let answers: Vec<Result<Found, String>> = thread::scope(|scope| {
            let runs: Vec<_> = parts.iter().map(|part| scope.spawn(|| (source.read)(&ask, part))).collect();
            runs.into_iter().map(|r| r.join().unwrap_or_else(|_| Err("stopped".into()))).collect()
        });
        let found = answers.into_iter().collect::<Result<Vec<Found>, String>>();
        let mut memory = lock(&self.0);
        let was = memory.get(source.id).cloned();
        let mut now = was.clone().unwrap_or(Kept { status: Status::Ok, partial: false, parts: BTreeMap::new() });
        match found {
            Ok(found) => {
                now.status = Status::Ok;
                now.partial = found.iter().any(|f| f.partial);
                for (part, f) in parts.into_iter().zip(found) {
                    let mut seen = HashSet::new();
                    now.parts.insert(part, f.dates.into_iter().filter(|d| seen.insert(d.key.clone())).collect());
                }
            }
            Err(e) if not_there(&e) => now = Kept { status: Status::None, partial: false, parts: BTreeMap::new() },
            Err(e) => {
                eprintln!("{} not read: {e}", source.id);
                now.status = Status::Failed;
            }
        }
        let changed = was.as_ref() != Some(&now);
        memory.insert(source.id, now);
        changed
    }

    /// Reads every place that is on, at the same time.
    pub fn read_all(&self, host: &Host, off: &[&str], from: NaiveDate, to: NaiveDate) {
        thread::scope(|scope| {
            for source in SOURCES.iter().filter(|x| !off.contains(&x.id)) {
                scope.spawn(move || self.read(host, source, &[(from, to)]));
            }
        });
    }
}

/// Not installed, turned off, or an app that cannot ask other plugins.
fn not_there(e: &str) -> bool {
    e.contains("is not running") || e.contains("not in the app") || e.trim_end().ends_with("host.plugins.call")
}

/// The places the person turned off.
pub fn off(c: &Connection) -> Out<Vec<&'static str>> {
    let kept = db::setting(c, "off")?;
    Ok(SOURCES.iter().map(|x| x.id).filter(|id| kept.as_array().is_some_and(|a| a.iter().any(|v| v == id))).collect())
}

struct Asker<'a> {
    host: &'a Host,
    until: Instant,
}

impl Asker<'_> {
    fn left(&self) -> Duration {
        self.until.saturating_duration_since(Instant::now())
    }

    fn app(&self, method: &str, args: Value) -> Result<Value, String> {
        self.host.call(method, args, self.left())
    }

    fn plugin(&self, id: &str, args: Value) -> Result<Value, String> {
        self.host.plugin(id, "state", args, self.left())
    }
}

fn list<'a>(v: &'a Value, what: &str) -> Result<&'a Vec<Value>, String> {
    v.as_array().ok_or_else(|| format!("{what} is not a list"))
}

fn words(v: &Value) -> Option<String> {
    let text = v.as_str()?.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then(|| text.chars().take(TITLE).collect())
}

fn id(v: &Value) -> Option<String> {
    let id = v.as_str().map(String::from).or_else(|| v.as_i64().map(|n| n.to_string()))?;
    (!id.is_empty() && id.len() <= 200).then_some(id)
}

fn date(v: &Value) -> Option<NaiveDate> {
    day::read(v.as_str()?)
}

/// None: not a time at all. Some(None): no time.
fn time(v: &Value) -> Option<Option<i64>> {
    if v.is_null() { Some(None) } else { day::read_time(v.as_str()?).map(Some) }
}

fn tasks(ask: &Asker, _: &str) -> Result<Found, String> {
    let spaces = ask.app("workspaces.list", json!({}))?;
    if spaces.is_null() {
        return Ok(Found { dates: vec![], partial: false });
    }
    let names: Vec<&str> = list(&spaces["items"], "workspaces.list items")?.iter().filter_map(|w| w["name"].as_str()).collect();
    let answers: Vec<Result<Value, String>> = thread::scope(|scope| {
        let runs: Vec<_> = names.iter().map(|name| scope.spawn(move || ask.app("app.tasks", json!({ "workspace": name, "status": "open", "limit": 2000 })))).collect();
        runs.into_iter().map(|r| r.join().unwrap_or_else(|_| Err("stopped".into()))).collect()
    });
    let mut dates = vec![];
    for answer in answers {
        let answer = answer?;
        if answer.is_null() {
            continue;
        }
        let row = |v: &Value| {
            let key = id(&v["ref"])?;
            let open = json!({ "kind": "open_task", "ref": key });
            Some(Dated { open, ..Dated::new(source("tasks")?, key, words(&v["title"])?, date(&v["due"])?, None, None) })
        };
        dates.extend(list(&answer["items"], "app.tasks items")?.iter().filter_map(row));
    }
    Ok(Found { dates, partial: false })
}

fn subscriptions(ask: &Asker, month: &str) -> Result<Found, String> {
    let answer = ask.plugin("subscriptions", json!({ "month": month }))?;
    let row = |v: &Value| {
        let date = date(&v["date"])?;
        // One subscription can be paid several times in a month.
        let key = format!("{}:{}", id(&v["id"])?, day::write(date));
        let amount = v["amount"].as_i64().filter(|n| *n >= 0)?;
        let currency = v["currency"].as_str().filter(|c| c.len() == 3 && c.bytes().all(|b| b.is_ascii_uppercase()))?;
        Some(Dated { amount: Some(amount), currency: Some(currency.into()), ..Dated::new(source("subscriptions")?, key, words(&v["name"])?, date, None, None) })
    };
    let dates = list(&answer["due"]["list"], "due.list")?.iter().filter_map(row).filter(|d| day::write(d.date).starts_with(month)).collect();
    Ok(Found { dates, partial: false })
}

fn work_notes(ask: &Asker, _: &str) -> Result<Found, String> {
    let answer = ask.plugin("work_notes", json!({}))?;
    let rows = list(&answer["tasks"]["rows"], "tasks.rows")?;
    let row = |v: &Value| {
        let open = v["status"].as_str().is_some_and(|s| s != "done");
        let made = Dated::new(source("work_notes")?, id(&v["id"])?, words(&v["text"])?, date(&v["due"])?, None, None);
        open.then_some(made)
    };
    let partial = answer["tasks"]["all"].as_u64().is_some_and(|all| (rows.len() as u64) < all);
    Ok(Found { dates: rows.iter().filter_map(row).collect(), partial })
}

fn class_timetable(ask: &Asker, _: &str) -> Result<Found, String> {
    let answer = ask.plugin("class_timetable", json!({}))?;
    let courses = answer["courses"].as_array().map(Vec::as_slice).unwrap_or_default();
    let row = |v: &Value| {
        let kind = v["kind"].as_str().filter(|k| ["exam", "task", "prep"].contains(k))?;
        if !v["done"].is_null() && v["done"] != false {
            return None;
        }
        let course = courses.iter().find(|c| !c["id"].is_null() && c["id"] == v["course"]).and_then(|c| words(&c["name"]));
        let title = [course, words(&v["title"])].into_iter().flatten().collect::<Vec<_>>().join(" · ");
        let made = Dated::new(source("class_timetable")?, id(&v["id"])?, title, date(&v["date"])?, time(&v["time"])?, time(&v["end_time"])?);
        let prep = kind == "prep";
        let made = Dated { kind: if prep { "class" } else { made.kind }, deadline: !prep, place: words(&v["place"]).unwrap_or_default(), ..made };
        (!made.title.is_empty()).then_some(made)
    };
    Ok(Found { dates: list(&answer["items"], "items")?.iter().filter_map(row).collect(), partial: false })
}
