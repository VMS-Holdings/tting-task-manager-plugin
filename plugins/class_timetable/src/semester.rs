//! Semesters. One is chosen, and the screen shows that one.
use crate::day::{self, monday, plus, read_time, write_time};
use crate::form::{Checked, Wrong, date, empty, text};
use crate::rpc::{Out, Rpc};
use crate::{db, form};
use chrono::{Months, NaiveDate};
use rusqlite::{Connection, Row};
use serde_json::{Value, json};

/// Friday of week 16.
const USUAL_DAYS: i64 = 15 * 7 + 4;
const COLS: &str = "id, name, first_day, last_day, period_start, period_minutes, study_from, study_to, sample";

#[derive(Debug, Clone, PartialEq)]
pub struct Semester {
    pub id: i64,
    pub name: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub period_start: i64,
    pub period_minutes: i64,
    pub study_from: i64,
    pub study_to: i64,
    pub sample: bool,
}

/// How much a semester holds.
#[derive(Debug, Clone, Copy, Hash, PartialEq)]
pub struct Holds {
    pub courses: i64,
    pub items: i64,
    pub drafts: i64,
}

fn from_row(r: &Row) -> rusqlite::Result<Semester> {
    let day = |n: usize| r.get::<_, String>(n).map(|s| day::read(&s).unwrap_or_default());
    Ok(Semester {
        id: r.get(0)?,
        name: r.get(1)?,
        start: day(2)?,
        end: day(3)?,
        period_start: r.get(4)?,
        period_minutes: r.get(5)?,
        study_from: r.get(6)?,
        study_to: r.get(7)?,
        sample: r.get(8)?,
    })
}

impl Semester {
    /// What a new one starts from.
    pub fn usual(today: NaiveDate) -> Self {
        let start = monday(today);
        Semester { id: 0, name: String::new(), start, end: plus(start, USUAL_DAYS), period_start: 540, period_minutes: 60, study_from: 540, study_to: 1320, sample: false }
    }

    pub fn holds_day(&self, d: NaiveDate) -> bool {
        (self.start..=self.end).contains(&d)
    }

    /// Monday of week 1.
    pub fn first_monday(&self) -> NaiveDate {
        monday(self.start)
    }

    pub fn fields(&self) -> Value {
        json!({ "name": self.name, "start": day::write(self.start), "end": day::write(self.end), "period_start": write_time(self.period_start),
            "period_minutes": self.period_minutes, "study_from": write_time(self.study_from), "study_to": write_time(self.study_to) })
    }

    pub fn json(&self, c: &Connection) -> Out<Value> {
        let n = holds(c, self.id)?;
        Ok(form::over(self.fields(), &json!({ "id": self.id, "sample": self.sample, "courses": n.courses, "items": n.items, "drafts": n.drafts })))
    }
}

pub fn holds(c: &Connection, id: i64) -> Out<Holds> {
    let n = |table: &str| db::count(c, &format!("SELECT count(*) FROM {table} WHERE semester = ?1"), [id]);
    Ok(Holds { courses: n("courses")?, items: n("items")?, drafts: n("drafts")? })
}

/// The latest first.
pub fn list(c: &Connection) -> Out<Vec<Semester>> {
    Ok(db::all(c, &format!("SELECT {COLS} FROM semesters ORDER BY first_day DESC, id DESC"), [], from_row)?)
}

pub fn get(c: &Connection, id: i64) -> Out<Option<Semester>> {
    Ok(db::one(c, &format!("SELECT {COLS} FROM semesters WHERE id = ?1"), [id], from_row)?)
}

/// The chosen one. When it is gone, the one that starts last.
pub fn chosen(c: &Connection) -> Out<Option<Semester>> {
    let id = db::setting(c, "semester")?.as_i64().unwrap_or(0);
    Ok(match get(c, id)? {
        Some(s) => Some(s),
        None => list(c)?.into_iter().next(),
    })
}

pub fn choose(c: &Connection, id: i64) -> Out<()> {
    form::there(get(c, id)?)?;
    db::put_setting(c, "semester", &json!(id))?;
    Ok(db::bump(c)?)
}

/// `base` with what `args` gives.
pub fn read(base: &Semester, args: &Value) -> Checked<Semester> {
    let v = form::over(base.fields(), args);
    let mut wrong = vec![];
    let mut s = base.clone();
    s.name = text(&v, "name", 40);
    if s.name.is_empty() {
        wrong.push(Wrong::new("name", "bad.name"));
    }
    let days = [("start", date(&v["start"])), ("end", date(&v["end"]))];
    for (field, d) in &days {
        if !matches!(d, Ok(Some(_))) {
            wrong.push(Wrong::new(field, "bad.date"));
        }
    }
    if let (Ok(Some(start)), Ok(Some(end))) = (days[0].1, days[1].1) {
        (s.start, s.end) = (start, end);
        if end < start {
            wrong.push(Wrong::new("end", "bad.date_order"));
        } else if start.checked_add_months(Months::new(12)).is_some_and(|most| end > most) {
            wrong.push(Wrong::new("end", "bad.date_long"));
        }
    }
    match form::number(&v["period_minutes"], 180.0) {
        Ok(Some(n)) if n >= 30.0 && n.fract() == 0.0 => s.period_minutes = n as i64,
        _ => wrong.push(Wrong::new("period_minutes", "bad.period")),
    }
    let before = wrong.len();
    for (field, to) in [("period_start", &mut s.period_start), ("study_from", &mut s.study_from), ("study_to", &mut s.study_to)] {
        match v[field].as_str().filter(|_| !empty(&v[field])).and_then(read_time) {
            Some(n) => *to = n,
            None => wrong.push(Wrong::new(field, "bad.time")),
        }
    }
    if wrong.len() == before && s.study_to <= s.study_from {
        wrong.push(Wrong::new("study_to", "bad.time_order"));
    }
    if wrong.is_empty() { Ok(s) } else { Err(wrong) }
}

/// Saves a new one (`id` 0) or a changed one.
pub fn save(c: &Connection, s: &Semester) -> Out<i64> {
    let id = if s.id > 0 { s.id } else { db::new_id(c)? };
    c.execute(
        "INSERT INTO semesters (id, name, first_day, last_day, period_start, period_minutes, study_from, study_to, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT (id) DO UPDATE SET name = ?2, first_day = ?3, last_day = ?4, period_start = ?5, period_minutes = ?6, study_from = ?7, study_to = ?8",
        (id, &s.name, day::write(s.start), day::write(s.end), s.period_start, s.period_minutes, s.study_from, s.study_to, s.sample),
    )?;
    db::bump(c)?;
    Ok(id)
}

pub fn delete(c: &Connection, id: i64) -> Out<()> {
    form::there(get(c, id)?)?;
    let was = chosen(c)?.map(|s| s.id);
    c.execute("DELETE FROM semesters WHERE id = ?1", [id])?;
    // Settled now: a semester added later must not take over by its start day alone.
    if was == Some(id) {
        db::put_setting(c, "semester", &json!(list(c)?.first().map(|s| s.id)))?;
    }
    Ok(db::bump(c)?)
}

/// Makes one and chooses it.
pub fn create(c: &Connection, args: &Value, today: NaiveDate) -> Rpc {
    form::answer(read(&Semester::usual(today), args), |s| {
        let id = save(c, &s)?;
        choose(c, id)?;
        Ok(json!({ "id": id }))
    })
}

pub fn update(c: &Connection, id: i64, args: &Value) -> Rpc {
    let was = form::there(get(c, id)?)?;
    let moved = form::moved(&was.fields(), args);
    if !moved.is_empty() {
        return Ok(json!({ "moved": moved }));
    }
    form::answer(read(&was, args), |s| Ok(json!({ "id": save(c, &s)? })))
}
