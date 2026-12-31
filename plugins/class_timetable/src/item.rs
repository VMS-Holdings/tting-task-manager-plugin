//! Assignments, exams and preparations: what is right, how soon each is due and in what order they are shown.
use crate::course::{Course, Time, hit};
use crate::day::{self, Now, json_day, json_time, monday, plus, weekday};
use crate::form::{self, Checked, Wrong, clip, over, text};
use crate::rpc::{Out, Rpc, user};
use crate::semester::{self, Semester};
use crate::{course, db};
use chrono::NaiveDate;
use rusqlite::{Connection, Row};
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::HashMap;

pub const KINDS: [&str; 3] = ["task", "exam", "prep"];
pub const TITLE: usize = 120;
pub const PLACE: usize = 40;
pub const SCOPE: usize = 1000;
pub const MEMO: usize = 2000;
pub const AT_ONCE: usize = 50;
pub const GROUPS: [&str; 6] = ["overdue", "this_week", "next_week", "later", "undated", "ended"];
const COLS: &str = "id, semester, course, prep_of, kind, title, date, from_min, to_min, place, scope, weight, memo, done_at";

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: i64,
    pub semester: i64,
    pub course: Option<i64>,
    pub prep_of: Option<i64>,
    pub kind: String,
    pub title: String,
    /// None: an assignment without a deadline. Kept as an empty text.
    pub date: Option<NaiveDate>,
    /// The deadline of an assignment, the start of the others.
    pub time: Option<i64>,
    pub end: Option<i64>,
    pub place: String,
    pub scope: String,
    pub weight: Option<f64>,
    pub memo: String,
    pub done_at: Option<i64>,
}

fn from_row(r: &Row) -> rusqlite::Result<Item> {
    Ok(Item {
        id: r.get(0)?,
        semester: r.get(1)?,
        course: r.get(2)?,
        prep_of: r.get(3)?,
        kind: r.get(4)?,
        title: r.get(5)?,
        date: day::read(&r.get::<_, String>(6)?),
        time: r.get(7)?,
        end: r.get(8)?,
        place: r.get(9)?,
        scope: r.get(10)?,
        weight: r.get(11)?,
        memo: r.get(12)?,
        done_at: r.get(13)?,
    })
}

/// In the order they were entered.
pub fn list(c: &Connection, semester: i64) -> Out<Vec<Item>> {
    Ok(db::all(c, &format!("SELECT {COLS} FROM items WHERE semester = ?1 ORDER BY id"), [semester], from_row)?)
}

pub fn get(c: &Connection, id: i64) -> Out<Option<Item>> {
    Ok(db::one(c, &format!("SELECT {COLS} FROM items WHERE id = ?1"), [id], from_row)?)
}

impl Item {
    pub fn blank(semester: i64) -> Self {
        let text = String::new;
        Item { id: 0, semester, course: None, prep_of: None, kind: "task".into(), title: text(), date: None, time: None, end: None, place: text(), scope: text(), weight: None, memo: text(), done_at: None }
    }

    pub fn fields(&self) -> Value {
        json!({ "kind": self.kind, "title": self.title, "course": self.course, "date": json_day(self.date), "time": json_time(self.time), "end_time": json_time(self.end),
            "place": self.place, "scope": self.scope, "weight": self.weight, "memo": self.memo, "prep_of": self.prep_of })
    }

    /// One of `GROUPS`.
    pub fn group(&self, now: &Now) -> &'static str {
        if self.done_at.is_some() {
            return "ended";
        }
        let Some(date) = self.date else { return "undated" };
        let exam = self.kind == "exam";
        let over = match (self.kind.as_str(), self.time, self.end) {
            ("exam", _, Some(end)) => now.reached(date, end),
            ("task", Some(due), _) => now.past(date, due),
            ("prep", _, Some(end)) => now.past(date, end),
            _ => date < now.day,
        };
        let sunday = plus(monday(now.day), 6);
        match () {
            _ if over && exam => "ended",
            _ if over => "overdue",
            _ if date <= sunday => "this_week",
            _ if date <= plus(sunday, 7) => "next_week",
            _ => "later",
        }
    }

    /// An assignment without a deadline counts as of the day it was done.
    fn shown_day(&self) -> Option<NaiveDate> {
        self.date.or_else(|| self.done_at.and_then(day::day_of))
    }

    pub fn json(&self, now: &Now, preps: usize) -> Value {
        over(self.fields(), &json!({ "id": self.id, "done": self.done_at.is_some(), "group": self.group(now), "days_left": self.date.map(|d| (d - now.day).num_days()), "preps": preps }))
    }
}

/// By group, then by day and time. What is over goes from the latest to the first.
pub fn sort(items: &mut [Item], now: &Now) {
    items.sort_by_cached_key(|i| {
        let group = i.group(now);
        let rank = GROUPS.iter().position(|g| *g == group).unwrap_or(0);
        let day = i.shown_day().map_or(0, |d| (d - NaiveDate::default()).num_days());
        let time = i.time.unwrap_or(24 * 60);
        let when = match group {
            "undated" => (Reverse(i.id), Reverse(0), 0, 0),
            "ended" => (Reverse(day), Reverse(time), 0, 0),
            _ => (Reverse(0), Reverse(0), day, time),
        };
        let kind = ["exam", "task", "prep"].iter().position(|k| *k == i.kind);
        (rank, when, kind, i.title.clone(), i.id)
    });
}

/// How many preparations each one has.
pub fn preps(items: &[Item]) -> HashMap<i64, usize> {
    let mut n = HashMap::new();
    for of in items.iter().filter_map(|i| i.prep_of) {
        *n.entry(of).or_insert(0) += 1;
    }
    n
}

/// `base` with what `args` gives. The ids it points to are checked by `linked`.
pub fn read(base: &Item, args: &Value) -> Checked<Item> {
    let v = over(base.fields(), args);
    let mut wrong = vec![];
    let kind = if form::empty(&v["kind"]) { "task".into() } else { text(&v, "kind", 20) };
    if !KINDS.contains(&kind.as_str()) {
        wrong.push(Wrong::new("kind", "bad.kind"));
    }
    let title = text(&v, "title", TITLE);
    if title.is_empty() {
        wrong.push(Wrong::new("title", "bad.title"));
    }
    let date = form::date(&v["date"]);
    if date.is_err() || (date == Ok(None) && ["exam", "prep"].contains(&kind.as_str())) {
        wrong.push(Wrong::new("date", "bad.date"));
    }
    let (mut time, mut end) = (None, None);
    if date != Ok(None) {
        let mut read = |field: &'static str, must: bool| match form::time(&v[field]) {
            Ok(None) if must => Err(Wrong::new(field, "bad.time")),
            Err(()) => Err(Wrong::new(field, "bad.time")),
            Ok(t) => Ok(t),
        }
        .unwrap_or_else(|w| {
            wrong.push(w);
            None
        });
        // An end alone says nothing about when an exam starts.
        let ends = kind != "task" && !form::empty(&v["end_time"]);
        time = read("time", kind == "prep" || ends);
        end = if kind == "task" { None } else { read("end_time", kind == "prep") };
        if time.zip(end).is_some_and(|(a, b)| b <= a) {
            wrong.push(Wrong::new("end_time", "bad.time_order"));
        }
    }
    let weight = form::number(&v["weight"], 100.0).unwrap_or_else(|()| {
        wrong.push(Wrong::new("weight", "bad.weight"));
        None
    });
    if !wrong.is_empty() {
        return Err(wrong);
    }
    let of_exam = |k: &str, most: usize| if kind == "exam" { text(&v, k, most) } else { String::new() };
    Ok(Item {
        course: form::id(&v["course"]),
        prep_of: form::id(&v["prep_of"]).filter(|_| kind == "prep"),
        place: of_exam("place", PLACE),
        scope: of_exam("scope", SCOPE),
        memo: text(&v, "memo", MEMO),
        done_at: base.done_at.filter(|_| kind != "exam"),
        title: clip(&title, TITLE),
        date: date.unwrap_or(None),
        time,
        end,
        weight,
        kind,
        ..base.clone()
    })
}

/// The course and what it prepares for are of the same semester. A preparation without a course takes the one of what it prepares for.
/// A course that is not there is a wrong value: `error.gone` would say that the item itself went.
pub fn linked(c: &Connection, mut i: Item, args: &Value) -> Out<Checked<Item>> {
    if let Some(of) = i.prep_of {
        let of = form::there(get(c, of)?.filter(|o| o.semester == i.semester && o.kind != "prep" && o.id != i.id))?;
        if i.id == 0 && args.get("course").is_none() {
            i.course = of.course;
        }
    }
    if let Some(id) = i.course
        && course::get(c, id)?.is_none_or(|x| x.semester != i.semester)
    {
        return Ok(Err(vec![Wrong::new("course", "bad.course")]));
    }
    Ok(Ok(i))
}

/// Classes a preparation is placed on. It is saved all the same.
pub fn over_classes(i: &Item, semester: &Semester, courses: &[Course]) -> Vec<Value> {
    let (Some(date), Some(start), Some(end), "prep") = (i.date, i.time, i.end, i.kind.as_str()) else { return vec![] };
    let own = Time { day: weekday(date), start, end, room: String::new() };
    if !semester.holds_day(date) {
        return vec![];
    }
    courses.iter().flat_map(|c| c.times.iter().filter(|t| t.hits(&own)).map(|t| hit(&c.name, t))).collect()
}

/// Saves a new one (`id` 0) or a changed one.
pub fn save(c: &Connection, i: &Item) -> Out<i64> {
    let id = if i.id > 0 { i.id } else { db::new_id(c)? };
    c.execute(
        "INSERT INTO items (id, semester, course, prep_of, kind, title, date, from_min, to_min, place, scope, weight, memo, done_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
         ON CONFLICT (id) DO UPDATE SET course = ?3, prep_of = ?4, kind = ?5, title = ?6, date = ?7, from_min = ?8, to_min = ?9, place = ?10, scope = ?11, weight = ?12, memo = ?13, done_at = ?14",
        (id, i.semester, i.course, i.prep_of, &i.kind, &i.title, i.date.map(day::write).unwrap_or_default(), i.time, i.end, &i.place, &i.scope, i.weight, &i.memo, i.done_at),
    )?;
    if i.kind == "prep" {
        // A preparation has none of its own.
        c.execute("UPDATE items SET prep_of = NULL WHERE prep_of = ?1", [id])?;
    }
    db::bump(c)?;
    Ok(id)
}

/// Marks assignments and preparations. An exam is over by itself.
pub fn mark(c: &Connection, ids: &[i64], done: bool, now: &Now) -> Out<usize> {
    let mut n = 0;
    for id in ids {
        form::there(get(c, *id)?)?;
        n += c.execute(
            "UPDATE items SET done_at = ?2 WHERE id = ?1 AND kind <> 'exam' AND (done_at IS NULL) <> (?2 IS NULL)",
            (id, done.then_some(now.ms)),
        )?;
    }
    db::bump(c)?;
    Ok(n)
}

/// The ones that are there, each with its preparations.
pub fn with_preps(c: &Connection, ids: &[i64]) -> Out<Vec<i64>> {
    let mut all = vec![];
    for id in ids {
        all.extend(db::all(c, "SELECT id FROM items WHERE id = ?1 OR prep_of = ?1", [id], |r| r.get::<_, i64>(0))?);
    }
    all.sort_unstable();
    all.dedup();
    Ok(all)
}

/// How many went, preparations included.
pub fn delete(c: &Connection, ids: &[i64]) -> Out<usize> {
    let all = with_preps(c, ids)?;
    for id in &all {
        c.execute("DELETE FROM items WHERE id = ?1", [id])?;
    }
    db::bump(c)?;
    Ok(all.len())
}

fn overlaps(all: &[Item], semester: &Semester, courses: &[Course]) -> Vec<Value> {
    let of = |(n, i): (usize, &Item)| over_classes(i, semester, courses).into_iter().map(move |v| over(v, &json!({ "index": n }))).collect::<Vec<_>>();
    all.iter().enumerate().flat_map(of).collect()
}

/// Saves all of them or none.
pub fn create(c: &Connection, semester: &Semester, rows: &[Value]) -> Rpc {
    if rows.is_empty() || rows.len() > AT_ONCE {
        return Err(user("error.failed"));
    }
    let (mut all, mut wrong) = (vec![], vec![]);
    for (n, args) in rows.iter().enumerate() {
        let found = match read(&Item::blank(semester.id), args) {
            Ok(i) => linked(c, i, args)?,
            Err(w) => Err(w),
        };
        match found {
            Ok(i) => all.push(i),
            Err(w) => wrong.extend(w.into_iter().map(|w| Wrong { index: Some(n), ..w })),
        }
    }
    form::answer(if wrong.is_empty() { Ok(all) } else { Err(wrong) }, |all| {
        let ids = all.iter().map(|i| save(c, i)).collect::<Out<Vec<i64>>>()?;
        Ok(json!({ "ids": ids, "overlaps": overlaps(&all, semester, &course::list(c, semester.id)?) }))
    })
}

pub fn update(c: &Connection, id: i64, args: &Value) -> Rpc {
    let was = form::there(get(c, id)?)?;
    let moved = form::moved(&was.fields(), args);
    if !moved.is_empty() {
        return Ok(json!({ "moved": moved }));
    }
    let found = match read(&was, args) {
        Ok(i) => linked(c, i, args)?,
        Err(w) => Err(w),
    };
    form::answer(found, |i| {
        let semester = form::there(semester::get(c, i.semester)?)?;
        save(c, &i)?;
        Ok(json!({ "id": id, "overlaps": overlaps(&[i], &semester, &course::list(c, semester.id)?) }))
    })
}
