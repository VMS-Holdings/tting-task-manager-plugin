//! Dates of the app and of other plugins. They are only read, and only remembered while the plugin runs.
//! A new place is one row of `SOURCES`, its id in `requires.plugins`, and a function that reads its answer.
use crate::app::App;
use crate::rpc::{Out, lock};
use crate::{day, db};
use chrono::{Local, NaiveDate};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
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
pub const SOURCES: [Source; 7] = [
    Source { id: "tasks", deadlines: true, home: "the app's own task list", by_month: false, read: tasks },
    Source { id: "subscriptions", deadlines: false, home: "the Subscriptions plugin", by_month: true, read: subscriptions },
    Source { id: "work_notes", deadlines: true, home: "the Work notes plugin", by_month: false, read: work_notes },
    Source { id: "class_timetable", deadlines: true, home: "the Class timetable plugin", by_month: false, read: class_timetable },
    Source { id: "job_applications", deadlines: true, home: "the Job applications plugin", by_month: false, read: job_applications },
    Source { id: "quotes_invoices", deadlines: false, home: "the Quotes and Invoices plugin", by_month: false, read: quotes_invoices },
    Source { id: "content_calendar", deadlines: false, home: "the Content calendar plugin", by_month: true, read: content_calendar },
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
    /// The time of day when there is only one: when it starts for the kind `start`, else until when.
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
pub struct Memory {
    kept: Mutex<HashMap<&'static str, Kept>>,
    /// Counts what came back different, so a widget sees what the window read.
    news: AtomicU64,
}

impl Memory {
    pub fn news(&self) -> u64 {
        self.news.load(Ordering::Relaxed)
    }

    pub fn status(&self, id: &str) -> &'static str {
        match lock(&self.kept).get(id).map(|k| k.status) {
            None => "waiting",
            Some(Status::Ok) => "ok",
            Some(Status::None) => "none",
            Some(Status::Failed) => "failed",
        }
    }

    pub fn partial(&self, id: &str) -> bool {
        lock(&self.kept).get(id).is_some_and(|k| k.partial)
    }

    /// Has it never given an answer since the plugin started?
    pub fn unread(&self, id: &str) -> bool {
        lock(&self.kept).get(id).is_none_or(|k| k.status == Status::Failed && k.parts.is_empty())
    }

    pub fn between(&self, id: &str, from: NaiveDate, to: NaiveDate) -> Vec<Dated> {
        let memory = lock(&self.kept);
        let all = memory.get(id).into_iter().flat_map(|k| k.parts.values().flatten());
        all.filter(|d| (from..=to).contains(&d.date)).cloned().collect()
    }

    /// Reads one place again. Whether anything differs from before.
    pub fn read(&self, app: &App, source: &'static Source, ranges: &[(NaiveDate, NaiveDate)]) -> bool {
        let ask = Asker { app, until: Instant::now() + LIMIT };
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
        let mut memory = lock(&self.kept);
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
        if changed {
            self.news.fetch_add(1, Ordering::Relaxed);
        }
        changed
    }

    /// Reads every place that is on, at the same time.
    pub fn read_all(&self, app: &App, off: &[&str], from: NaiveDate, to: NaiveDate) {
        thread::scope(|scope| {
            for source in SOURCES.iter().filter(|x| !off.contains(&x.id)) {
                scope.spawn(move || self.read(app, source, &[(from, to)]));
            }
        });
    }
}

/// The words of a refusal when a place is not installed, turned off or too old, or when the app cannot ask other plugins.
const NOT_THERE: [&str; 6] = ["is not running", "not in the app", "requires.plugins", "is not in range", "does not provide", "method not found"];

fn not_there(e: &str) -> bool {
    NOT_THERE.iter().any(|w| e.contains(w))
}

/// The places the person turned off.
pub fn off(c: &Connection) -> Out<Vec<&'static str>> {
    let kept = db::setting(c, "off")?;
    Ok(SOURCES.iter().map(|x| x.id).filter(|id| kept.as_array().is_some_and(|a| a.iter().any(|v| v == id))).collect())
}

struct Asker<'a> {
    app: &'a App,
    until: Instant,
}

impl Asker<'_> {
    fn left(&self) -> Duration {
        self.until.saturating_duration_since(Instant::now())
    }

    fn app(&self, method: &str, args: Value) -> Result<Value, String> {
        self.app.host.call(method, args, self.left())
    }

    fn plugin(&self, id: &str, method: &str, args: Value) -> Result<Value, String> {
        self.app.host.plugin(id, method, args, self.left())
    }

    /// A tool of another plugin answers with a sentence and, in `result`, what was asked for.
    fn tool(&self, id: &str, name: &str, args: Value) -> Result<Value, String> {
        Ok(self.plugin(id, name, args)?["result"].take())
    }

    fn title(&self, key: &str, name: String) -> String {
        let e = self.app.env();
        e.texts.t(&e.lang, key, &[("name", name)])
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

fn money(v: &Value) -> Option<(i64, String)> {
    let currency = v["currency"].as_str().filter(|c| c.len() == 3 && c.bytes().all(|b| b.is_ascii_uppercase()))?;
    Some((v["amount"].as_i64().filter(|n| *n >= 0)?, currency.into()))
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
    let answer = ask.tool("subscriptions", "subscriptions_month_payments", json!({ "month": month }))?;
    let today = ask.app.now().date();
    let row = |v: &Value| {
        let (amount, currency) = money(v)?;
        Some(Dated { amount: Some(amount), currency: Some(currency), ..Dated::new(source("subscriptions")?, id(&v["id"])?, words(&v["name"])?, date(&v["date"])?, None, None) })
    };
    let dates = list(&answer["rows"], "rows")?.iter().filter_map(row).filter(|d| d.date >= today && day::write(d.date).starts_with(month)).collect();
    Ok(Found { dates, partial: false })
}

fn quotes_invoices(ask: &Asker, _: &str) -> Result<Found, String> {
    let answer = ask.tool("quotes_invoices", "quotes_invoices_money_due", json!({}))?;
    let row = |v: &Value| {
        let (amount, currency) = money(v)?;
        let title = ask.title("from.owes", words(&v["name"])?);
        Some(Dated { amount: Some(amount), currency: Some(currency), ..Dated::new(source("quotes_invoices")?, id(&v["id"])?, title, date(&v["date"])?, None, None) })
    };
    Ok(Found { dates: list(&answer["rows"], "rows")?.iter().filter_map(row).collect(), partial: false })
}

fn job_applications(ask: &Asker, _: &str) -> Result<Found, String> {
    let answer = ask.tool("job_applications", "job_applications_open_dates", json!({}))?;
    let row = |v: &Value| {
        let company = words(&v["company"])?;
        let made = |title| Some(Dated::new(source("job_applications")?, id(&v["id"])?, title, date(&v["date"])?, time(&v["time"])?, None));
        match v["kind"].as_str()? {
            "deadline" => made(ask.title("from.apply", company)),
            kind => Some(Dated { kind: "start", deadline: ["test", "interview"].contains(&kind), ..made(format!("{company} · {}", words(&v["title"])?))? }),
        }
    };
    Ok(Found { dates: list(&answer["dates"], "dates")?.iter().filter_map(row).collect(), partial: false })
}

fn content_calendar(ask: &Asker, month: &str) -> Result<Found, String> {
    let first = day::read(&format!("{month}-01")).ok_or("not a month")?;
    let next = day::in_month(day::month_index(first) + 1, 1).ok_or("not a month")?;
    // A day more on each side holds the month in every time zone.
    let edge = |d: NaiveDate, by: i64| format!("{}T00:00:00Z", day::write(day::plus(d, by)));
    let answer = ask.tool("content_calendar", "content_calendar_planned_posts", json!({ "from": edge(first, -1), "to": edge(next, 1) }))?;
    let row = |v: &Value| {
        let at = day::wall(v["at"].as_str()?, &Local)?;
        let name = words(&v["title"]).unwrap_or_else(|| ask.title("from.untitled", String::new()));
        let title = if v["draft"] == true { ask.title("from.draft", name) } else { name };
        let place = v["channels"].as_array().into_iter().flatten().filter_map(words).collect::<Vec<_>>().join(", ");
        Some(Dated { kind: "start", place, ..Dated::new(source("content_calendar")?, id(&v["id"])?, title, at.date(), Some(day::minutes(at)), None) })
    };
    let dates = list(&answer["dates"], "dates")?.iter().filter_map(row).filter(|d| day::write(d.date).starts_with(month)).collect();
    Ok(Found { dates, partial: answer["more"] == true })
}

fn work_notes(ask: &Asker, _: &str) -> Result<Found, String> {
    let answer = ask.tool("work_notes", "work_notes_due_tasks", json!({}))?;
    let row = |v: &Value| Some(Dated::new(source("work_notes")?, id(&v["id"])?, words(&v["text"])?, date(&v["due"])?, None, None));
    Ok(Found { dates: list(&answer["tasks"], "tasks")?.iter().filter_map(row).collect(), partial: false })
}

fn class_timetable(ask: &Asker, _: &str) -> Result<Found, String> {
    let answer = ask.plugin("class_timetable", "state", json!({}))?;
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
