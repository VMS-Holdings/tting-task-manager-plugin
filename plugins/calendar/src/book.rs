//! The person's own calendars and events: what may be saved, and taking it back.
use crate::repeat::{Repeat, Unit};
use crate::rpc::{Out, s, user};
use crate::text::Texts;
use crate::{day, db, others};
use chrono::NaiveDate;
use rusqlite::{Connection, Row, params};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

pub const COLORS: [&str; 8] = ["blue", "green", "amber", "coral", "rose", "violet", "teal", "slate"];
pub const MOST_LISTS: usize = 12;
/// Saved in one go.
pub const MOST: usize = 50;
const TITLE: usize = 80;
const PLACE: usize = 80;
const NOTE: usize = 1000;
const LIST_NAME: usize = 20;
const LONGEST: i64 = 366;
const EVERY: i64 = 99;

/// The box to correct and the text key of the reason.
pub type Bad = Map<String, Value>;

#[derive(Debug, Clone, Hash)]
pub struct List {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub shown: bool,
    pub kind: String,
    /// How many events it holds.
    pub n: i64,
}

impl List {
    pub fn json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "color": self.color, "shown": self.shown, "kind": self.kind, "n": self.n })
    }
}

/// The first is where an event goes unless something else is said.
pub fn lists(c: &Connection) -> Out<Vec<List>> {
    let sql = "SELECT id, name, color, shown, kind, (SELECT COUNT(*) FROM events WHERE list_id = lists.id) FROM lists ORDER BY pos, id";
    Ok(db::all(c, sql, [], |r| Ok(List { id: r.get(0)?, name: r.get(1)?, color: r.get(2)?, shown: r.get(3)?, kind: r.get(4)?, n: r.get(5)? }))?)
}

pub fn no_lists(c: &Connection) -> Out<bool> {
    Ok(db::count(c, "SELECT COUNT(*) FROM lists", [])? == 0)
}

/// The three calendars there are from the start. Runs in a writing transaction, so two requests at once make one set.
pub fn seed(c: &Connection, texts: &Texts, lang: &str) -> Out<()> {
    if no_lists(c)? {
        for (kind, color) in [("personal", "blue"), ("work", "green"), ("leave", "amber")] {
            add_list(c, &texts.t(lang, &format!("list.{kind}"), &[]), color, kind)?;
        }
    }
    Ok(())
}

fn add_list(c: &Connection, name: &str, color: &str, kind: &str) -> Out<i64> {
    c.execute("INSERT INTO lists (name, color, kind, pos) VALUES (?1, ?2, ?3, (SELECT COALESCE(MAX(pos), 0) + 1 FROM lists))", (name, color, kind))?;
    Ok(c.last_insert_rowid())
}

fn long(text: &str, most: usize) -> bool {
    text.chars().count() > most
}

fn bad(k: &str, key: &str) -> Bad {
    Map::from_iter([(k.to_string(), json!(key))])
}

pub fn save_list(c: &Connection, id: Option<i64>, name: &str, color: &str) -> Out<Result<i64, Bad>> {
    let all = lists(c)?;
    if !COLORS.contains(&color) || id.is_some_and(|id| !all.iter().any(|l| l.id == id)) {
        return Err(user("error.failed"));
    }
    let name = name.trim();
    let wrong = if name.is_empty() {
        Some("bad.list_name")
    } else if long(name, LIST_NAME) {
        Some("bad.list_long")
    } else if all.iter().any(|l| Some(l.id) != id && plain(&l.name) == plain(name)) {
        Some("bad.list_same")
    } else if id.is_none() && all.len() >= MOST_LISTS {
        Some("bad.list_most")
    } else {
        None
    };
    if let Some(key) = wrong {
        return Ok(Err(bad("name", key)));
    }
    let Some(id) = id else { return Ok(Ok(add_list(c, name, color, "")?)) };
    c.execute("UPDATE lists SET name = ?2, color = ?3 WHERE id = ?1", (id, name, color))?;
    Ok(Ok(id))
}

/// Its events go to another calendar. How many went.
pub fn delete_list(c: &Connection, id: i64, to: i64) -> Out<usize> {
    let all = lists(c)?;
    if all.len() < 2 {
        return Err(user("list.last"));
    }
    if id == to || ![id, to].iter().all(|x| all.iter().any(|l| l.id == *x)) {
        return Err(user("error.failed"));
    }
    let moved = c.execute("UPDATE events SET list_id = ?2 WHERE list_id = ?1", (id, to))?;
    c.execute("DELETE FROM lists WHERE id = ?1", [id])?;
    if db::setting(c, "last_list")? == json!(id) {
        db::put_setting(c, "last_list", &json!(to))?;
    }
    Ok(moved)
}

/// The calendar used last, else the first.
pub fn last_list(c: &Connection, lists: &[List]) -> Out<Option<i64>> {
    let last = db::setting(c, "last_list")?.as_i64().filter(|id| lists.iter().any(|l| l.id == *id));
    Ok(last.or_else(|| lists.first().map(|l| l.id)))
}

/// Shows or hides a calendar by id, another place by name, or `all` of them. Whether there is one.
pub fn show(c: &Connection, which: &Value, on: bool) -> Out<bool> {
    if let Some(id) = which.as_i64() {
        return Ok(c.execute("UPDATE lists SET shown = ?2 WHERE id = ?1", (id, on))? > 0);
    }
    let all = which == "all";
    let mut off = others::off(c)?;
    let found: Vec<&str> = others::SOURCES.iter().map(|x| x.id).filter(|id| all || which == id).collect();
    off.retain(|id| !found.contains(id));
    if !on {
        off.extend(&found);
    }
    db::put_setting(c, "off", &json!(off))?;
    if all {
        c.execute("UPDATE lists SET shown = ?1", [on])?;
    }
    Ok(!found.is_empty())
}

#[derive(Debug, Clone, PartialEq, Hash)]
pub struct Event {
    /// 0 before it is saved.
    pub id: i64,
    pub list: i64,
    pub title: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// Minutes from midnight of the first and of the last day. None: all day.
    pub time: Option<(i64, i64)>,
    pub place: String,
    pub note: String,
    pub repeat: Option<Repeat>,
    /// First days of the occurrences taken out.
    pub skip: Vec<NaiveDate>,
    pub prepares: Option<String>,
    pub sample: bool,
    pub batch: String,
}

impl Event {
    pub fn json(&self) -> Value {
        json!({
            "id": self.id, "title": self.title, "list": self.list, "start": day::write(self.start), "end": day::write(self.end),
            "start_time": self.time.map(|t| day::write_time(t.0)), "end_time": self.time.map(|t| day::write_time(t.1)), "place": self.place, "note": self.note,
            "repeat": self.repeat.as_ref().map(Repeat::json), "prepares": self.prepares, "sample": self.sample,
        })
    }

    /// First days of the occurrences that touch the days from `from` to `to`.
    pub fn starts(&self, from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
        let from = day::plus(from, -day::days(self.start, self.end));
        match &self.repeat {
            None => Some(self.start).filter(|d| (from..=to).contains(d)).into_iter().collect(),
            Some(r) => r.starts(self.start, from, to).into_iter().filter(|d| !self.skip.contains(d)).collect(),
        }
    }

    pub fn starts_on(&self, d: NaiveDate) -> bool {
        match &self.repeat {
            None => self.start == d,
            Some(r) => !self.skip.contains(&d) && !r.starts(self.start, d, d).is_empty(),
        }
    }

    /// The first day it is really on. None: every occurrence was taken out, or the rule never meets a day.
    pub fn first(&self) -> Option<NaiveDate> {
        let Some(r) = &self.repeat else { return Some(self.start) };
        let turn = r.every * if r.unit == Unit::Week { 7 } else { 1 } + 7;
        let near = day::plus(self.start, turn * (self.skip.len() as i64 + 1));
        let until = r.until.unwrap_or(day::LAST);
        let of = |to| r.starts(self.start, self.start, to).into_iter().find(|d| !self.skip.contains(d));
        of(near).or_else(|| of(until))
    }
}

fn read_day(v: &Value) -> Result<NaiveDate, &'static str> {
    let text = v.as_str().unwrap_or_default();
    match day::read(text) {
        Some(d) => Ok(d),
        None if NaiveDate::parse_from_str(text, "%Y-%m-%d").is_ok() => Err("bad.date_range"),
        None => Err("bad.date"),
    }
}

fn read_repeat(v: &Value, start: NaiveDate, wrong: &mut Bad) -> Option<Repeat> {
    let mut miss = |k: &str| {
        wrong.insert(k.into(), json!(format!("bad.{k}")));
    };
    let every = v["every"].as_i64().filter(|n| (1..=EVERY).contains(n));
    let unit = v["unit"].as_str().and_then(Unit::read);
    if every.is_none() || unit.is_none() {
        miss("every");
    }
    let mut days = vec![];
    if unit == Some(Unit::Week) {
        days = match &v["days"] {
            Value::Null => vec![day::weekday(start)],
            given => given.as_array().into_iter().flatten().filter_map(Value::as_i64).filter(|n| (1..=7).contains(n)).collect(),
        };
        days.sort_unstable();
        days.dedup();
        if days.is_empty() {
            miss("days");
        }
    }
    let until = match v["until"].as_str().map(str::trim).filter(|u| !u.is_empty()) {
        None if v["until"].is_null() || v["until"].is_string() => None,
        given => {
            let last = given.and_then(day::read).filter(|u| *u >= start);
            if last.is_none() {
                miss("until");
            }
            last
        }
    };
    let r = Repeat { every: every?, unit: unit?, days, until };
    // An event that never comes round could not be seen or corrected.
    if until.is_some_and(|u| !r.days.is_empty() && r.starts(start, start, u).is_empty()) {
        miss("until");
    }
    Some(r)
}

/// Checks an event as the screen, a found row or a tool gives it.
pub fn read(v: &Value, lists: &[List]) -> Result<Event, Bad> {
    let mut wrong = Bad::new();
    let mut miss = |k: &str, key: &str| {
        wrong.entry(k).or_insert(json!(key));
    };
    let (title, place, note) = (s(v, "title"), s(v, "place"), s(v, "note"));
    if title.is_empty() {
        miss("title", "bad.title");
    }
    for (k, text, most, key) in [("title", &title, TITLE, "bad.title_long"), ("place", &place, PLACE, "bad.place"), ("note", &note, NOTE, "bad.note")] {
        if long(text, most) {
            miss(k, key);
        }
    }
    let list = v["list"].as_i64().filter(|id| lists.iter().any(|l| l.id == *id));
    if list.is_none() {
        miss("list", "bad.list");
    }
    let start = read_day(&v["start"]).map_err(|key| miss("start", key)).ok();
    let end = if v["end"].is_null() { start } else { read_day(&v["end"]).map_err(|key| miss("end", key)).ok() };
    let time = if v["start_time"].is_null() && v["end_time"].is_null() {
        None
    } else {
        let mut at = |k: &str| {
            let t = v[k].as_str().and_then(day::read_time);
            if t.is_none() {
                miss(k, "bad.time");
            }
            t
        };
        let (a, b) = (at("start_time"), at("end_time"));
        a.zip(b)
    };
    if let (Some(a), Some(b)) = (start, end) {
        if b < a {
            miss("end", "bad.end_before");
        } else if day::days(a, b) > LONGEST {
            miss("end", "bad.too_long");
        } else if a == b && time.is_some_and(|t| t.1 <= t.0) {
            miss("end_time", "bad.end_before");
        }
    }
    let repeat = if v["repeat"].is_null() { None } else { start.and_then(|d| read_repeat(&v["repeat"], d, &mut wrong)) };
    match (list, start, end) {
        (Some(list), Some(start), Some(end)) if wrong.is_empty() => {
            Ok(Event { id: 0, list, title, start, end, time, place, note, repeat, skip: vec![], prepares: None, sample: false, batch: String::new() })
        }
        _ => Err(wrong),
    }
}

const COLUMNS: &str = "id, list_id, title, start_date, end_date, start_time, end_time, place, note, repeat, skip, prepares, sample, batch";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Option<Event>> {
    let text = |n: usize| r.get::<_, Option<String>>(n);
    let time = |n: usize| Ok::<_, rusqlite::Error>(text(n)?.and_then(|t| day::read_time(&t)));
    let (Some(start), Some(end)) = (day::read(&r.get::<_, String>(3)?), day::read(&r.get::<_, String>(4)?)) else { return Ok(None) };
    let json = |n: usize| Ok::<_, rusqlite::Error>(text(n)?.and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or(Value::Null));
    let repeat = json(9)?;
    Ok(Some(Event {
        id: r.get(0)?,
        list: r.get(1)?,
        title: r.get(2)?,
        start,
        end,
        time: time(5)?.zip(time(6)?),
        place: r.get(7)?,
        note: r.get(8)?,
        repeat: if repeat.is_null() { None } else { read_repeat(&repeat, start, &mut Bad::new()) },
        skip: days_of(&json(10)?),
        prepares: r.get(11)?,
        sample: r.get(12)?,
        batch: r.get(13)?,
    }))
}

fn days_of(v: &Value) -> Vec<NaiveDate> {
    v.as_array().into_iter().flatten().filter_map(|d| day::read(d.as_str()?)).collect()
}

fn find(c: &Connection, rest: &str, p: impl rusqlite::Params) -> Out<Vec<Event>> {
    Ok(db::all(c, &format!("SELECT {COLUMNS} FROM events {rest}"), p, from_row)?.into_iter().flatten().collect())
}

pub fn get(c: &Connection, id: i64) -> Out<Event> {
    find(c, "WHERE id = ?1", [id])?.pop().ok_or_else(|| user("error.gone"))
}

/// Events of the shown calendars that may touch the days.
pub fn between(c: &Connection, from: NaiveDate, to: NaiveDate) -> Out<Vec<Event>> {
    let sql = "WHERE start_date <= ?2 AND (end_date >= ?1 OR repeat IS NOT NULL) AND list_id IN (SELECT id FROM lists WHERE shown = 1)";
    find(c, sql, (day::write(from), day::write(to)))
}

pub fn all(c: &Connection) -> Out<Vec<Event>> {
    find(c, "ORDER BY start_date, id", [])
}

pub fn samples(c: &Connection) -> Out<Vec<Event>> {
    find(c, "WHERE sample = 1 ORDER BY id", [])
}

pub fn count(c: &Connection) -> Out<i64> {
    Ok(db::count(c, "SELECT COUNT(*) FROM events", [])?)
}

/// Keys of the deadlines that have time set aside.
pub fn prepared(c: &Connection) -> Out<Vec<String>> {
    Ok(db::all(c, "SELECT DISTINCT prepares FROM events WHERE prepares IS NOT NULL", [], |r| r.get(0))?)
}

/// Writes an event over the one with its id, or as a new one.
pub fn put(c: &Connection, e: &Event) -> Out<i64> {
    let (start, end) = (day::write(e.start), day::write(e.end));
    let time = |t: Option<i64>| t.map(day::write_time);
    let skip = json!(e.skip.iter().map(|d| day::write(*d)).collect::<Vec<_>>()).to_string();
    c.prepare_cached(&format!("INSERT OR REPLACE INTO events ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)"))?.execute(params![
        (e.id > 0).then_some(e.id),
        e.list,
        e.title,
        start,
        end,
        time(e.time.map(|t| t.0)),
        time(e.time.map(|t| t.1)),
        e.place,
        e.note,
        e.repeat.as_ref().map(|r| r.json().to_string()),
        skip,
        e.prepares,
        e.sample,
        e.batch,
    ])?;
    Ok(c.last_insert_rowid())
}

/// Adds events that belong together, so they can be taken back together.
pub fn add(c: &Connection, events: Vec<Event>) -> Out<(Vec<i64>, String)> {
    let batch = day::batch();
    let last = events.last().map(|e| e.list);
    let ids = events.into_iter().map(|e| put(c, &Event { id: 0, batch: batch.clone(), ..e })).collect::<Out<Vec<i64>>>()?;
    if let Some(list) = last {
        db::put_setting(c, "last_list", &json!(list))?;
    }
    Ok((ids, batch))
}

/// Takes one occurrence out. The event itself goes with its last occurrence.
fn take_out(c: &Connection, mut e: Event, only: NaiveDate) -> Out<()> {
    e.skip.push(only);
    if e.first().is_some() {
        put(c, &e)?;
    } else {
        c.execute("DELETE FROM events WHERE id = ?1", [e.id])?;
    }
    Ok(())
}

/// The event, and the occurrence meant when only one of several is.
pub fn pick(c: &Connection, id: i64, only: Option<NaiveDate>) -> Out<(Event, Option<NaiveDate>)> {
    let e = get(c, id)?;
    if only.is_some_and(|d| !e.starts_on(d)) {
        return Err(user("error.gone"));
    }
    let only = only.filter(|_| e.repeat.is_some());
    Ok((e, only))
}

/// Puts changed fields in place of the old ones, for one occurrence or for all. What a person changed is no longer a sample.
pub fn change(c: &Connection, id: i64, only: Option<NaiveDate>, new: Event) -> Out<i64> {
    let (old, only) = pick(c, id, only)?;
    db::put_setting(c, "last_list", &json!(new.list))?;
    if let Some(d) = only {
        let prepares = old.prepares.clone();
        take_out(c, old, d)?;
        return put(c, &Event { id: 0, repeat: None, skip: vec![], prepares, sample: false, batch: String::new(), ..new });
    }
    let moved = day::days(old.start, new.start);
    let mut e = Event { id, prepares: old.prepares, sample: false, batch: old.batch, ..new };
    e.skip = old.skip.into_iter().map(|d| if e.starts_on(d) { d } else { day::plus(d, moved) }).collect();
    if e.repeat.is_none() || e.first().is_none() {
        e.skip.clear();
    }
    put(c, &e)
}

/// What came off, to be given to `restore` as it is.
pub fn delete(c: &Connection, id: i64, only: Option<NaiveDate>) -> Out<Value> {
    let (e, only) = pick(c, id, only)?;
    let mut was = e.json();
    was["skip"] = json!(e.skip.iter().map(|d| day::write(*d)).collect::<Vec<_>>());
    was["batch"] = json!(e.batch);
    was["only"] = json!(only.map(day::write));
    match only {
        Some(d) => take_out(c, e, d)?,
        None => {
            c.execute("DELETE FROM events WHERE id = ?1", [id])?;
        }
    }
    Ok(was)
}

pub fn restore(c: &Connection, was: &Value) -> Out<i64> {
    if !was.is_object() {
        return Err(user("error.failed"));
    }
    let lists = lists(c)?;
    let id = was["id"].as_i64().unwrap_or(0).max(0);
    let there = find(c, "WHERE id = ?1", [id])?.pop();
    if let Some(mut e) = there {
        if let Some(only) = was["only"].as_str().and_then(day::read) {
            e.skip.retain(|d| *d != only);
            put(c, &e)?;
        }
        return Ok(id);
    }
    let mut v = was.clone();
    if !lists.iter().any(|l| v["list"] == json!(l.id)) {
        v["list"] = json!(lists.first().map(|l| l.id));
    }
    let e = read(&v, &lists).map_err(|_| user("error.failed"))?;
    let batch = s(was, "batch");
    put(c, &Event { id, skip: days_of(&was["skip"]), prepares: was["prepares"].as_str().map(String::from), sample: was["sample"] == true, batch, ..e })
}

pub fn undo(c: &Connection, batch: &str) -> Out<usize> {
    if batch.is_empty() {
        return Ok(0);
    }
    Ok(c.execute("DELETE FROM events WHERE batch = ?1", [batch])?)
}

fn plain(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect()
}

/// Finds an event that is there already.
pub struct Known(HashMap<String, Vec<Event>>);

impl Known {
    pub fn load(c: &Connection) -> Out<Self> {
        let mut by: HashMap<String, Vec<Event>> = HashMap::new();
        for e in find(c, "", [])? {
            by.entry(plain(&e.title)).or_default().push(e);
        }
        Ok(Known(by))
    }

    pub fn have(&self, title: &str, date: NaiveDate, time: Option<&str>) -> bool {
        self.0.get(&plain(title)).into_iter().flatten().any(|e| e.time.map(|t| day::write_time(t.0)).as_deref() == time && e.starts_on(date))
    }

    pub fn has(&self, e: &Event) -> bool {
        self.have(&e.title, e.first().unwrap_or(e.start), e.time.map(|t| day::write_time(t.0)).as_deref())
    }

    pub fn learn(&mut self, e: &Event) {
        self.0.entry(plain(&e.title)).or_default().push(e.clone());
    }
}
