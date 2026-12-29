//! One week of the timetable, and the class that is on now or comes next.
use crate::course::{Course, Time};
use crate::day::{Now, monday, plus, weekday, write, write_time};
use crate::item::Item;
use crate::semester::Semester;
use chrono::NaiveDate;
use serde_json::{Value, json};

/// Classes of a day by their start. There are none outside the semester.
pub fn classes<'a>(s: &Semester, courses: &'a [Course], date: NaiveDate) -> Vec<(&'a Course, &'a Time)> {
    if !s.holds_day(date) {
        return vec![];
    }
    let day = weekday(date);
    let mut all: Vec<_> = courses.iter().flat_map(|c| c.times.iter().filter(|t| t.day == day).map(move |t| (c, t))).collect();
    all.sort_by_key(|(_, t)| t.start);
    all
}

pub fn class_json(date: NaiveDate, (c, t): (&Course, &Time)) -> Value {
    json!({ "course": c.id, "date": write(date), "day": t.day, "start": write_time(t.start), "end": write_time(t.end), "room": t.room })
}

pub fn today(s: &Semester, courses: &[Course], now: &Now) -> Vec<Value> {
    classes(s, courses, now.day).into_iter().map(|x| class_json(now.day, x)).collect()
}

/// The class that is on, with its minutes left, rounded up.
pub fn now_class(s: &Semester, courses: &[Course], now: &Now) -> Value {
    let on = classes(s, courses, now.day).into_iter().find(|(_, t)| t.start * 60 <= now.secs && now.secs < t.end * 60);
    on.map_or(Value::Null, |x| {
        let mut v = class_json(now.day, x);
        v["minutes_left"] = json!((x.1.end * 60 - now.secs + 59) / 60);
        v
    })
}

/// The next class today, else the first one within 7 days.
pub fn next_class(s: &Semester, courses: &[Course], now: &Now) -> Value {
    for days in 0..=7 {
        let date = plus(now.day, days);
        if let Some(x) = classes(s, courses, date).into_iter().find(|(_, t)| days > 0 || t.start * 60 > now.secs) {
            let mut v = class_json(date, x);
            v["days_left"] = json!(days);
            return v;
        }
    }
    Value::Null
}

/// `before`, `in` or `after` the semester, and the number of the week while in it.
pub fn phase(s: &Semester, date: NaiveDate) -> (&'static str, Option<i64>) {
    let first = monday(date);
    match () {
        _ if plus(first, 6) < s.start => ("before", None),
        _ if first > s.end => ("after", None),
        _ => ("in", Some((first - s.first_monday()).num_days() / 7 + 1)),
    }
}

/// The week `date` is in. `items` are in the order they are shown.
pub fn week(s: &Semester, courses: &[Course], items: &[Item], date: NaiveDate, now: &Now) -> Value {
    let first = monday(date);
    let (phase, number) = phase(s, date);
    let (mut from, mut to) = (9, 18);
    let mut fit = |start: i64, end: i64| {
        from = from.min(start / 60);
        to = to.max((end + 59) / 60);
    };
    if phase == "in" {
        courses.iter().flat_map(|c| &c.times).for_each(|t| fit(t.start, t.end));
    }
    let mut days = vec![];
    for n in 0..7 {
        let date = plus(first, n);
        let mut here: Vec<&Item> = items.iter().filter(|i| i.date == Some(date)).collect();
        here.sort_by_key(|i| i.time.unwrap_or(24 * 60));
        let (preps, due): (Vec<&Item>, Vec<&Item>) = here.into_iter().partition(|i| i.kind == "prep");
        preps.iter().for_each(|p| fit(p.time.unwrap_or(540), p.end.unwrap_or(540)));
        let classes: Vec<Value> = classes(s, courses, date).into_iter().map(|x| class_json(date, x)).collect();
        let ids = |of: &[&Item]| of.iter().map(|i| i.id).collect::<Vec<_>>();
        days.push(json!({ "date": write(date), "day": n + 1, "shown": n < 5 || !(classes.is_empty() && preps.is_empty() && due.is_empty()), "today": date == now.day,
            "classes": classes, "due": ids(&due), "preps": ids(&preps) }));
    }
    json!({ "monday": write(first), "sunday": write(plus(first, 6)), "phase": phase, "number": number, "today_in": monday(now.day) == first,
        "from_hour": from, "to_hour": to, "days": days })
}
