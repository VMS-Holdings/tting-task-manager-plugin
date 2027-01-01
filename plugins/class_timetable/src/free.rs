//! Free time: the hours one can study, without classes, exams and preparations.
use crate::course::Course;
use crate::day::{Now, plus, weekday, write, write_time};
use crate::item::Item;
use crate::semester::Semester;
use crate::week::classes;
use chrono::NaiveDate;
use serde_json::{Value, json};
use std::cmp::Reverse;

const SHORTEST: i64 = 30;
const MOST: usize = 60;
/// How long before a deadline it looks.
const DAYS_BEFORE: i64 = 21;
/// An exam without an end.
const EXAM: i64 = 60;

#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub date: NaiveDate,
    pub start: i64,
    pub end: i64,
}

impl Slot {
    pub fn minutes(&self) -> i64 {
        self.end - self.start
    }

    pub fn json(&self, n: usize) -> Value {
        json!({ "n": n, "date": write(self.date), "day": weekday(self.date), "start": write_time(self.start), "end": write_time(self.end), "minutes": self.minutes() })
    }
}

pub fn json(slots: &[Slot]) -> Vec<Value> {
    slots.iter().enumerate().map(|(n, s)| s.json(n + 1)).collect()
}

fn of_day(s: &Semester, courses: &[Course], items: &[Item], date: NaiveDate, from: i64, to: i64) -> Vec<Slot> {
    let mut taken: Vec<(i64, i64)> = classes(s, courses, date).iter().map(|(_, t)| (t.start, t.end)).collect();
    for i in items.iter().filter(|i| i.date == Some(date) && i.kind != "task") {
        if let Some(start) = i.time {
            taken.push((start, i.end.unwrap_or(start + EXAM)));
        }
    }
    taken.sort_unstable();
    taken.push((to, to));
    let mut at = from;
    let mut free = vec![];
    for (start, end) in taken {
        let until = start.min(to);
        if until - at >= SHORTEST {
            free.push(Slot { date, start: at, end: until });
        }
        at = at.max(end);
    }
    free
}

/// From one day to another, never before now. `until`: the last minute of the last day.
pub fn between(s: &Semester, courses: &[Course], items: &[Item], from: NaiveDate, to: NaiveDate, until: Option<i64>, now: &Now) -> Vec<Slot> {
    let mut all = vec![];
    let mut date = from.max(now.day);
    while date <= to {
        let mut start = s.study_from;
        if date == now.day {
            start = start.max((now.secs + 1799) / 1800 * 30);
        }
        let end = until.filter(|_| date == to).map_or(s.study_to, |u| u.min(s.study_to));
        all.extend(of_day(s, courses, items, date, start, end));
        date = plus(date, 1);
    }
    all
}

/// At most `MOST` of them, in the order of time.
pub fn longest(mut all: Vec<Slot>) -> Vec<Slot> {
    if all.len() > MOST {
        all.sort_by_key(|x| (Reverse(x.minutes()), x.date, x.start));
        all.truncate(MOST);
        all.sort_by_key(|x| (x.date, x.start));
    }
    all
}

/// Before the deadline of an assignment or the start of an exam.
pub fn before(s: &Semester, courses: &[Course], items: &[Item], of: &Item, now: &Now) -> Vec<Slot> {
    let Some(date) = of.date else { return vec![] };
    let from = plus(date, -DAYS_BEFORE);
    longest(match (of.kind.as_str(), of.time) {
        ("exam", None) => between(s, courses, items, from, plus(date, -1), None, now),
        (_, until) => between(s, courses, items, from, date, until, now),
    })
}
