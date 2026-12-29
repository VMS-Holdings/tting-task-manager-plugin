//! Made-up notes and tasks, so a first look is not an empty page. The words are in the locale files, the rest is here.
use crate::notes::{self, Note, Task};
use crate::rpc::Out;
use crate::text::Texts;
use crate::{day, db};
use chrono::{Datelike, Duration, NaiveDate};
use rusqlite::Connection;
use serde_json::json;

/// Kind, days from today, people and tag of each note.
const NOTES: [(&str, i64, &[&str], &str); 7] = [
    ("guide", -40, &["b"], "joining"),
    ("guide", -20, &["c"], "support"),
    ("meeting", -8, &["a", "c"], "event"),
    ("memo", -5, &[], "event"),
    ("log", -3, &[], "gift"),
    ("meeting", -1, &["a", "b", "c"], "gift"),
    ("log", -1, &[], "stock"),
];

/// Text key, note counted from 1, owner, days until it is due, status.
const TASKS: [(&str, usize, &str, Option<i64>, &str); 8] = [
    ("account", 1, "b", Some(-30), "done"),
    ("returns", 3, "a", Some(-4), "done"),
    ("survey", 3, "c", Some(-2), "todo"),
    ("proofread", 5, "c", Some(1), "doing"),
    ("quotes", 6, "b", Some(QUOTES_DUE), "doing"),
    ("photos", 6, "c", Some(10), "todo"),
    ("shipping", 6, "a", None, "todo"),
    ("call", 7, "", Some(0), "todo"),
];
const QUOTES_DUE: i64 = 3;
const WITH_SOURCE: usize = 6;
/// Lines of the source behind the list items of that note, in order.
const LINKS: [i64; 3] = [2, 5, 5];

/// Made-up notes and tasks, those in the trash too.
pub fn count(c: &Connection) -> Out<(i64, i64)> {
    Ok((db::count(c, "SELECT count(*) FROM notes WHERE sample = 1", [])?, db::count(c, "SELECT count(*) FROM tasks WHERE sample = 1", [])?))
}

pub fn load(c: &Connection, texts: &Texts, lang: &str, today: NaiveDate) -> Out<bool> {
    if count(c)? != (0, 0) {
        return Ok(false);
    }
    let t = |key: &str| texts.t(lang, &format!("sample.{key}"), &[]);
    let date = |n: i64| day::write(today + Duration::days(n));
    let batch = notes::batch();
    let mut ids = vec![];
    for (i, (kind, days, who, tag)) in NOTES.iter().enumerate() {
        let n = i + 1;
        let body = t(&format!("n{n}.body"));
        let mut links = if n == WITH_SOURCE { LINKS.to_vec() } else { vec![] }.into_iter();
        let links = body.split('\n').map(|l| if l.starts_with("- ") { links.next().into_iter().collect() } else { vec![] }).collect();
        let source_id = if n == WITH_SOURCE {
            let on = (today + Duration::days(QUOTES_DUE)).weekday().num_days_from_monday() as usize;
            let weekday = texts.t(lang, &format!("weekday.{}", ["mon", "tue", "wed", "thu", "fri", "sat", "sun"][on]), &[]);
            Some(notes::put_source(c, &t("n6.source").replace("{weekday}", &weekday))?)
        } else {
            None
        };
        let people = who.iter().map(|w| t(&format!("who.{w}"))).collect();
        let note = notes::check_note(c, &json!({ "kind": kind, "date": date(*days), "title": t(&format!("n{n}.title")), "summary": t(&format!("n{n}.summary")) }), None, today)?;
        ids.push(notes::put_note(c, &Note { people, tags: vec![t(&format!("tag.{tag}"))], body, links, source_id, sample: true, ..note }, &batch)?);
    }
    for (key, note, who, due, status) in TASKS {
        let owner = if who.is_empty() { String::new() } else { t(&format!("who.{who}")) };
        let text = notes::clip(&t(&format!("task.{key}")), notes::TASK);
        notes::put_task(c, &Task { id: 0, note_id: Some(ids[note - 1]), text, status: status.into(), owner, due: due.map(date), sample: true }, &batch)?;
    }
    db::bump(c)?;
    Ok(true)
}

/// Removes only what the sample put in and the person did not change.
pub fn clear(c: &Connection) -> Out<(i64, i64)> {
    let n = count(c)?;
    c.execute_batch("DELETE FROM tasks WHERE sample = 1; DELETE FROM notes WHERE sample = 1;")?;
    notes::drop_sources(c)?;
    db::bump(c)?;
    Ok(n)
}
