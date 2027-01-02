//! Made-up classes to look around in.
use crate::app::App;
use crate::rpc::{Out, Rpc};
use crate::store::{self, day_of};
use crate::text::Texts;
use crate::{db, reports};
use chrono::{Datelike, Days, Local, NaiveDate, TimeZone, Weekday};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::sync::Arc;

struct Exam {
    kind: &'static str,
    graded: bool,
    unit: &'static str,
    full: i64,
    /// Which class day of its month.
    nth: usize,
}

const fn exam(kind: &'static str, graded: bool, unit: &'static str, full: i64, nth: usize) -> Exam {
    Exam { kind, graded, unit, full, nth }
}

struct Class {
    /// The end of its keys: `class_a`, `students_a`, …
    key: &'static str,
    days: &'static [Weekday],
    exams: [Exam; 3],
}

const CLASSES: [Class; 2] = [
    Class { key: "a", days: &[Weekday::Mon, Weekday::Wed, Weekday::Fri], exams: [exam("achievement", true, "point", 100, 1), exam("quiz", true, "count", 20, 5), exam("monthly", true, "point", 100, 10)] },
    Class { key: "b", days: &[Weekday::Tue, Weekday::Thu], exams: [exam("weekly", true, "count", 20, 1), exam("quiz", true, "count", 20, 4), exam("other", false, "point", 100, 6)] },
];

/// Of a hundred, by student.
const LEVELS: [i64; 8] = [88, 92, 76, 61, 81, 95, 70, 84];
const PHRASES: [i64; 8] = [5, 3, 2, 10, 7, 1, 9, 4];

/// Marks and scores that look like a real class, always the same.
fn mark(student: usize, class_day: usize) -> &'static str {
    match (student % 4, class_day) {
        (3, 2) => "absent",
        _ => match (student * 5 + class_day * 3) % 23 {
            0 if student > 0 => "absent",
            4 => "late",
            9 => "makeup",
            14 => "early",
            _ => "present",
        },
    }
}

fn free_name(c: &Connection, name: &str) -> Out<String> {
    let names = std::iter::once(name.to_string()).chain((2..).map(|n| format!("{name} {n}")));
    for name in names {
        if db::count(c, "SELECT COUNT(*) FROM classes WHERE name = ?1", [&name])? == 0 {
            return Ok(name);
        }
    }
    Ok(name.to_string())
}

/// Adds the made-up classes, with days from the first of last month to the day of `now`. False when they are there already.
pub fn load(c: &Connection, texts: &Texts, lang: &str, now: i64) -> Out<bool> {
    if db::count(c, "SELECT COUNT(*) FROM classes WHERE sample = 1", [])? > 0 {
        return Ok(false);
    }
    let writer = db::setting(c, "writer")?;
    let today: NaiveDate = day_of(now).parse().unwrap_or_default();
    let (last_start, last_end) = reports::last_month(today);
    let month_start = last_end + Days::new(1);
    let t = |key: &str| texts.t(lang, &format!("sample.{key}"), &[]);
    let list = |key: &str| t(key).split('|').map(|s| s.trim().to_string()).collect::<Vec<_>>();

    let mut ids = vec![];
    for class in &CLASSES {
        let of = |key: &str| list(&format!("{key}_{}", class.key));
        let id = store::add_class(c, &free_name(c, &t(&format!("class_{}", class.key)))?)?;
        store::add_students(c, id, &of("students"))?;
        let mut kids = vec![];
        for name in of("students") {
            kids.extend(db::one(c, "SELECT id, name FROM students WHERE class_id = ?1 AND name = ?2", (id, name), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?);
        }
        let days: Vec<NaiveDate> = last_start.iter_days().take(62).filter(|d| class.days.contains(&d.weekday())).collect();
        for (n, day) in days.iter().take_while(|d| **d <= today).enumerate() {
            for (i, (student, _)) in kids.iter().enumerate() {
                let (state, tag) = store::unword(mark(i, n % 13)).unwrap_or_default();
                store::put_mark(c, *student, &day.to_string(), state, tag)?;
            }
        }
        let comments = of("comments");
        for (first, round) in [(last_start, 0), (month_start, 1)] {
            let month: Vec<&NaiveDate> = days.iter().filter(|d| d.month() == first.month()).collect();
            for (n, (exam, name)) in class.exams.iter().zip(of("exams")).enumerate() {
                let Some(day) = month.get(exam.nth).filter(|d| ***d <= today) else { continue };
                let scored = |(i, (student, name)): (usize, &(i64, String))| {
                    let level = (LEVELS[i % 8] + [0, -4, 3, 2, -2, 5][n + round * 3]).min(100);
                    let score = if exam.unit == "count" { level * exam.full / 100 } else { level };
                    let says = !exam.graded || (i + n) % 4 == 0;
                    json!({ "student_id": student, "name": name, "on": i != (n * 2 + round + 4) % 8, "score": exam.graded.then_some(score),
                        "comment": says.then(|| comments[(i + n) % comments.len()].as_str()) })
                };
                let form = json!({ "class_id": id, "day": day.to_string(), "kind": exam.kind, "name": name, "graded": exam.graded, "unit": exam.unit, "full": exam.full,
                    "scope": of("scope"), "students": kids.iter().enumerate().map(scored).collect::<Vec<_>>() });
                store::save_exam(c, &form, false)?;
            }
        }
        ids.push(id);
    }
    save_reports(c, texts, lang, now, &ids, (last_start, last_end))?;
    for table in ["classes", "students", "exams", "reports"] {
        let of = if table == "classes" { "id" } else { "class_id" };
        c.execute(&format!("UPDATE {table} SET sample = 1 WHERE {of} IN (?1, ?2)"), (ids[0], ids[1]))?;
    }
    // The made-up teacher is not who writes the next report.
    db::put_setting(c, "writer", &writer)?;
    Ok(true)
}

/// Last month's report is finished. This month's is a draft with words for some; early in a month, when there is little to
/// write about, the draft is the other class's report of last month.
fn save_reports(c: &Connection, texts: &Texts, lang: &str, now: i64, classes: &[i64], last: (NaiveDate, NaiveDate)) -> Out<()> {
    let t = |key: &str| texts.t(lang, &format!("sample.{key}"), &[]);
    let opinions = t("opinions");
    let opinions: Vec<&str> = opinions.split('|').collect();
    let write = |class: i64, key: &str, start: NaiveDate, end: NaiveDate, words: usize, done: Option<i64>| -> Out<()> {
        let month = texts.t(lang, &format!("month.{}", start.month()), &[]);
        let facts = reports::Facts::load(c, class, &start.to_string(), &end.to_string())?;
        let names = t(&format!("students_{key}"));
        let kid = |(i, name): (usize, &str)| {
            let id = facts.kids.iter().find(|(_, n)| n == name).map(|(id, _)| *id);
            let said = if i < words { opinions[i % opinions.len()] } else { "" };
            json!({ "student_id": id, "name": name, "on": true, "phrase": if said.is_empty() { 1 } else { PHRASES[i % 8] }, "touched": !said.is_empty(), "opinion": said })
        };
        let form = json!({ "class_id": class, "name": texts.t(lang, "sample.report", &[("month", month)]), "start": start.to_string(), "end": end.to_string(),
            "with_marks": true, "with_scores": true, "with_average": true, "exams": facts.exams.iter().map(|e| e.id).collect::<Vec<_>>(),
            "opinion": if words > 0 { t("summary") } else { String::new() }, "writer": t(&format!("writer_{key}")), "students": names.split('|').enumerate().map(kid).collect::<Vec<_>>() });
        reports::save(c, &form, done.is_some(), false, done.unwrap_or(now))?;
        Ok(())
    };
    let today: NaiveDate = day_of(now).parse().unwrap_or_default();
    let month_start = last.1 + Days::new(1);
    let evening = (month_start + Days::new(1)).and_hms_opt(18, 0, 0).and_then(|t| Local.from_local_datetime(&t).earliest()).map_or(now, |t| t.timestamp_millis());
    write(classes[0], "a", last.0, last.1, 8, Some(evening.min(now - 120_000)))?;
    if reports::Facts::load(c, classes[0], &month_start.to_string(), &today.to_string())?.exams.is_empty() {
        write(classes[1], "b", last.0, last.1, 0, None)
    } else {
        write(classes[0], "a", month_start, today, 3, None)
    }
}

/// What a person added to the made-up classes, which goes with them.
pub fn extra(c: &Connection) -> Out<i64> {
    let of = |table: &str| format!("(SELECT COUNT(*) FROM {table} x JOIN classes c ON c.id = x.class_id WHERE c.sample = 1 AND x.sample = 0)");
    Ok(db::count(c, &format!("SELECT {} + {} + {}", of("students"), of("exams"), of("reports")), [])?)
}

pub fn clear(c: &Connection) -> Out<()> {
    c.execute("DELETE FROM classes WHERE sample = 1", [])?;
    Ok(db::bump(c)?)
}

pub fn call(app: &Arc<App>, name: &str, _args: &Value) -> Rpc {
    match name {
        "sample.load" => {
            let e = app.env();
            Ok(json!({ "added": app.write(|c| load(c, &e.texts, &e.lang, store::now()))? }))
        }
        "sample.count" => Ok(json!({ "extra": extra(&app.db()?)? })),
        _ => app.write(clear).map(|()| json!({})),
    }
}
