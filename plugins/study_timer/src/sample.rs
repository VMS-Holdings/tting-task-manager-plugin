//! Two made-up weeks to look around with. Subjects and entries carry a mark, so they can be taken away in one go.
use crate::clock::{self, Ctx, MINUTE};
use crate::rpc::{Out, Rpc};
use crate::{LANGS, db, entries, review, subjects};
use rusqlite::Connection;
use serde_json::{Value, json};

/// Name and weekly goal in hours.
const SUBJECTS: [(&str, i64); 4] = [("math", 6), ("english", 4), ("history", 3), ("science", 2)];

/// Days ago, subject, start as hour and minute, minutes, memo.
type Made = (i64, &'static str, (i64, i64), i64, &'static str);

const ENTRIES: [Made; 18] = [
    (1, "math", (16, 0), 70, "book2"),
    (1, "english", (17, 30), 40, "words11"),
    (2, "math", (19, 0), 90, "book2"),
    (2, "history", (21, 0), 40, "chapter1"),
    (3, "english", (18, 30), 45, "listening"),
    (3, "science", (23, 20), 50, "formulas"),
    (4, "math", (19, 10), 50, "mistakes"),
    (4, "math", (20, 15), 45, "mistakes"),
    (5, "english", (19, 0), 50, "text4"),
    (6, "math", (10, 0), 90, "book1"),
    (6, "science", (14, 0), 60, "lab"),
    (7, "english", (19, 0), 30, "words10"),
    (8, "math", (19, 0), 80, "concepts"),
    (9, "history", (20, 0), 90, "timeline"),
    (10, "science", (19, 0), 70, "concepts"),
    (11, "math", (18, 0), 90, "book1"),
    (12, "english", (19, 0), 60, "text3"),
    (13, "history", (15, 0), 90, "summary"),
];

/// Sample subjects that the person measures or added study in. They stay with it.
const USED: &str = "sample AND id IN (SELECT subject_id FROM entries WHERE NOT sample AND subject_id IS NOT NULL)";

/// What `remove` would take away, how many entries of the person's own stay in sample subjects, and whether to point at writing as text.
pub fn count(c: &Connection) -> Rpc {
    let subjects = db::count(c, &format!("SELECT count(*) FROM subjects WHERE sample AND NOT ({USED})"), [])?;
    let entries = db::count(c, "SELECT count(*) FROM entries WHERE sample", [])?;
    let mine = db::count(c, "SELECT count(*) FROM entries WHERE NOT sample AND subject_id IN (SELECT id FROM subjects WHERE sample)", [])?;
    let hint = subjects + entries > 0 && db::setting(c, "wrote")? != true;
    Ok(json!({ "subjects": subjects, "entries": entries, "mine": mine, "hint": hint }))
}

/// Only into an empty plugin: the names could be taken.
pub fn add(c: &Connection, ctx: &Ctx) -> Rpc {
    let text = ctx.t("sample.text", &[]);
    if db::count(c, "SELECT (SELECT count(*) FROM subjects) + (SELECT count(*) FROM entries)", [])? > 0 {
        return Ok(json!({ "added": false, "text": text }));
    }
    let mut ids = vec![];
    for (key, hours) in SUBJECTS {
        ids.push((key, subjects::add(c, &ctx.t(&format!("sample.subject.{key}"), &[]), None, Some(hours * 60), true, "")?));
    }
    let put = |subject: &str, start: i64, minutes: i64, memo: &str| -> Out<i64> {
        let id = ids.iter().find(|(key, _)| *key == subject).map(|x| x.1);
        entries::add(c, id, &ctx.t(&format!("sample.memo.{memo}"), &[]), (start, Some(start + minutes * MINUTE)), "timer", true, "")
    };
    for (ago, subject, (h, m), minutes, memo) in ENTRIES {
        put(subject, clock::at(clock::shift(ctx.today(), -ago), h * 60 + m), minutes, memo)?;
    }
    if clock::minute_of(ctx.now) >= 60 {
        put("english", ctx.minute() - 40 * MINUTE, 25, "words12")?;
    }
    db::put_setting(c, "wrote", &json!(false))?;
    db::bump(c)?;
    Ok(json!({ "added": true, "text": text }))
}

/// Everything of the person's own stays: entries, what runs, the subjects of both, and a draft of another text.
pub fn remove(c: &Connection, ctx: &Ctx) -> Rpc {
    let n = count(c)?;
    c.execute("DELETE FROM entries WHERE sample", [])?;
    c.execute(&format!("UPDATE subjects SET sample = 0 WHERE {USED}"), [])?;
    c.execute("DELETE FROM subjects WHERE sample", [])?;
    review::clear(c)?;
    let text = db::setting(c, "draft")?["text"].as_str().unwrap_or_default().trim().to_string();
    if LANGS.iter().any(|lang| ctx.texts.t(lang, "sample.text", &[]).trim() == text) {
        db::put_setting(c, "draft", &Value::Null)?;
    }
    db::bump(c)?;
    Ok(json!({ "subjects": n["subjects"], "entries": n["entries"], "mine": n["mine"] }))
}
