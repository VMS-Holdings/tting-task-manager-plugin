//! Courses and their times. No two classes of a semester overlap.
use crate::day::write_time;
use crate::form::{self, Checked, Wrong, same, text};
use crate::rpc::{Out, Rpc};
use crate::semester::Semester;
use crate::{db, item};
use rusqlite::{Connection, Row};
use serde_json::{Value, json};

pub const COLORS: [&str; 8] = ["blue", "coral", "green", "amber", "teal", "rose", "slate", "ink"];
pub const TIMES: usize = 14;
pub const NAME: usize = 80;
pub const TEACHER: usize = 60;
pub const GRADING: usize = 300;
pub const ROOM: usize = 40;
const MEMO: usize = 2000;
const COLS: &str = "id, semester, name, teacher, credits, color, grading, memo";

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Time {
    pub day: i64,
    pub start: i64,
    pub end: i64,
    pub room: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Course {
    pub id: i64,
    pub semester: i64,
    pub name: String,
    pub teacher: String,
    pub credits: Option<f64>,
    pub color: String,
    pub grading: String,
    pub memo: String,
    pub times: Vec<Time>,
}

impl Time {
    /// Touching is not overlapping.
    pub fn hits(&self, other: &Time) -> bool {
        self.day == other.day && self.start < other.end && other.start < self.end
    }

    pub fn json(&self) -> Value {
        json!({ "day": self.day, "start": write_time(self.start), "end": write_time(self.end), "room": self.room })
    }
}

/// Which class is in the way.
pub fn hit(name: &str, t: &Time) -> Value {
    json!({ "name": name, "day": t.day, "start": write_time(t.start), "end": write_time(t.end) })
}

/// When it is, whatever the room and the order.
pub fn when(times: &[Time]) -> Vec<(i64, i64, i64)> {
    let mut all: Vec<_> = times.iter().map(|t| (t.day, t.start, t.end)).collect();
    all.sort_unstable();
    all.dedup();
    all
}

pub fn read_time(row: usize, v: &Value) -> Checked<Time> {
    let day = v["day"].as_i64().filter(|d| (1..=7).contains(d));
    let (Some(day), Ok(Some(start)), Ok(Some(end))) = (day, form::time(&v["start"]), form::time(&v["end"])) else {
        return Err(vec![Wrong::new("times", "bad.time").row(row)]);
    };
    if end <= start {
        return Err(vec![Wrong::new("times", "bad.time_order").row(row)]);
    }
    Ok(Time { day, start, end, room: text(v, "room", ROOM) })
}

pub fn read_times(v: &Value) -> Checked<Vec<Time>> {
    if !v.is_null() && !v.is_array() {
        return Err(vec![Wrong::new("times", "bad.time")]);
    }
    let rows = v.as_array().map(Vec::as_slice).unwrap_or_default();
    if rows.len() > TIMES {
        return Err(vec![Wrong::new("times", "bad.times_many")]);
    }
    let (mut times, mut wrong) = (vec![], vec![]);
    for (n, row) in rows.iter().enumerate() {
        match read_time(n, row) {
            Ok(t) => times.push(t),
            Err(w) => wrong.extend(w),
        }
    }
    if wrong.is_empty() { Ok(times) } else { Err(wrong) }
}

/// Overlaps of `times` with each other and with `others`.
pub fn overlaps(name: &str, times: &[Time], others: &[Course]) -> Vec<Wrong> {
    let mut wrong = vec![];
    for (n, t) in times.iter().enumerate() {
        let own = times[..n].iter().find(|o| o.hits(t)).map(|o| hit(name, o));
        let other = || others.iter().find_map(|c| c.times.iter().find(|o| o.hits(t)).map(|o| hit(&c.name, o)));
        if let Some(vars) = own.or_else(other) {
            wrong.push(Wrong { vars, ..Wrong::new("times", "bad.overlap").row(n) });
        }
    }
    wrong
}

impl Course {
    pub fn fields(&self) -> Value {
        json!({ "name": self.name, "teacher": self.teacher, "credits": self.credits, "color": self.color, "grading": self.grading, "memo": self.memo,
            "times": self.times.iter().map(Time::json).collect::<Vec<_>>() })
    }

    pub fn json(&self, c: &Connection) -> Out<Value> {
        Ok(form::over(self.fields(), &json!({ "id": self.id, "items": of_course(c, self.id)?.len() })))
    }

    pub fn is(&self, name: &str) -> bool {
        same(&self.name) == same(name)
    }
}

fn from_row(r: &Row) -> rusqlite::Result<Course> {
    Ok(Course { id: r.get(0)?, semester: r.get(1)?, name: r.get(2)?, teacher: r.get(3)?, credits: r.get(4)?, color: r.get(5)?, grading: r.get(6)?, memo: r.get(7)?, times: vec![] })
}

fn times_of(c: &Connection, id: i64) -> rusqlite::Result<Vec<Time>> {
    db::all(c, "SELECT day, from_min, to_min, room FROM times WHERE course = ?1 ORDER BY day, from_min, id", [id], |r| {
        Ok(Time { day: r.get(0)?, start: r.get(1)?, end: r.get(2)?, room: r.get(3)? })
    })
}

pub fn list(c: &Connection, semester: i64) -> Out<Vec<Course>> {
    let mut all = db::all(c, &format!("SELECT {COLS} FROM courses WHERE semester = ?1 ORDER BY id"), [semester], from_row)?;
    for one in &mut all {
        one.times = times_of(c, one.id)?;
    }
    Ok(all)
}

pub fn get(c: &Connection, id: i64) -> Out<Option<Course>> {
    let Some(mut one) = db::one(c, &format!("SELECT {COLS} FROM courses WHERE id = ?1"), [id], from_row)? else { return Ok(None) };
    one.times = times_of(c, id)?;
    Ok(Some(one))
}

/// The color used least, the first of them.
pub fn next_color(all: &[Course]) -> &'static str {
    COLORS.into_iter().min_by_key(|x| all.iter().filter(|c| c.color == *x).count()).unwrap_or(COLORS[0])
}

pub fn blank(semester: &Semester, all: &[Course]) -> Course {
    let text = String::new;
    Course { id: 0, semester: semester.id, name: text(), teacher: text(), credits: None, color: next_color(all).into(), grading: text(), memo: text(), times: vec![] }
}

/// `base` with what `args` gives, among `all` courses of the semester.
pub fn read(base: &Course, args: &Value, all: &[Course]) -> Checked<Course> {
    let mut args = args.clone();
    if args.get("color").is_some_and(form::empty) {
        args["color"] = json!(base.color);
    }
    let v = form::over(base.fields(), &args);
    let others: Vec<Course> = all.iter().filter(|c| c.id != base.id).cloned().collect();
    let mut wrong = vec![];
    let name = text(&v, "name", NAME);
    if name.is_empty() {
        wrong.push(Wrong::new("name", "bad.name"));
    } else if others.iter().any(|c| c.is(&name)) {
        wrong.push(Wrong::new("name", "bad.same_name"));
    }
    let credits = form::credits(&v["credits"]).unwrap_or_else(|()| {
        wrong.push(Wrong::new("credits", "bad.credits"));
        None
    });
    let color = text(&v, "color", 20);
    if !COLORS.contains(&color.as_str()) {
        wrong.push(Wrong::new("color", "bad.color"));
    }
    let times = read_times(&v["times"]).unwrap_or_else(|w| {
        wrong.extend(w);
        vec![]
    });
    wrong.extend(overlaps(&name, &times, &others));
    if !wrong.is_empty() {
        return Err(wrong);
    }
    Ok(Course { name, credits, color, times, teacher: text(&v, "teacher", TEACHER), grading: text(&v, "grading", GRADING), memo: text(&v, "memo", MEMO), ..base.clone() })
}

pub fn put_times(c: &Connection, id: i64, times: &[Time]) -> Out<()> {
    c.execute("DELETE FROM times WHERE course = ?1", [id])?;
    for t in times {
        c.execute("INSERT INTO times (course, day, from_min, to_min, room) VALUES (?1, ?2, ?3, ?4, ?5)", (id, t.day, t.start, t.end, &t.room))?;
    }
    Ok(())
}

/// Saves a new one (`id` 0) or a changed one.
pub fn save(c: &Connection, x: &Course) -> Out<i64> {
    let id = if x.id > 0 { x.id } else { db::new_id(c)? };
    c.execute(
        "INSERT INTO courses (id, semester, name, same, teacher, credits, color, grading, memo) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT (id) DO UPDATE SET name = ?3, same = ?4, teacher = ?5, credits = ?6, color = ?7, grading = ?8, memo = ?9",
        (id, x.semester, &x.name, same(&x.name), &x.teacher, x.credits, &x.color, &x.grading, &x.memo),
    )?;
    put_times(c, id, &x.times)?;
    db::bump(c)?;
    Ok(id)
}

/// What goes with the course: its assignments and exams, and the preparations for them.
pub fn of_course(c: &Connection, id: i64) -> Out<Vec<i64>> {
    Ok(db::all(c, "SELECT id FROM items WHERE course = ?1 OR prep_of IN (SELECT id FROM items WHERE course = ?1) ORDER BY id", [id], |r| r.get(0))?)
}

pub fn delete(c: &Connection, id: i64) -> Out<usize> {
    form::there(get(c, id)?)?;
    let n = item::delete(c, &of_course(c, id)?)?;
    c.execute("DELETE FROM courses WHERE id = ?1", [id])?;
    db::bump(c)?;
    Ok(n)
}

pub fn create(c: &Connection, semester: &Semester, args: &Value) -> Rpc {
    let all = list(c, semester.id)?;
    form::answer(read(&blank(semester, &all), args, &all), |x| Ok(json!({ "id": save(c, &x)? })))
}

pub fn update(c: &Connection, id: i64, args: &Value) -> Rpc {
    let was = form::there(get(c, id)?)?;
    let moved = form::moved(&was.fields(), args);
    if !moved.is_empty() {
        return Ok(json!({ "moved": moved }));
    }
    form::answer(read(&was, args, &list(c, was.semester)?), |x| Ok(json!({ "id": save(c, &x)? })))
}

/// Credits together. One without counts as 0.
pub fn credits(all: &[Course]) -> f64 {
    all.iter().filter_map(|c| c.credits).sum()
}
