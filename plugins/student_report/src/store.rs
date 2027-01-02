//! Classes, students, attendance and exams.
use crate::app::App;
use crate::db;
use crate::rpc::{Out, Rpc, user};
use chrono::{Local, NaiveDate, TimeZone};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub const CLASS_TOP: usize = 60;
pub const STUDENT_TOP: usize = 40;
pub const EXAM_TOP: usize = 80;
pub const NOTE_TOP: usize = 500;
pub const SCOPE_TOP: usize = 40;
pub const SCOPES: usize = 5;
pub const KINDS: [&str; 5] = ["achievement", "monthly", "weekly", "quiz", "other"];
/// A state and its tag in one word.
pub const WORDS: [&str; 5] = ["present", "late", "makeup", "early", "absent"];

// ---------- values ----------

/// One line: no spaces around it, single ones inside, at most `max` characters.
pub fn clean(text: &str, max: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().filter(|c| !c.is_control()).take(max).collect::<String>().trim_end().to_string()
}

/// Several lines, as written, at most `max` characters.
pub fn prose(text: &str, max: usize) -> String {
    let text = text.replace("\r\n", "\n");
    text.trim().chars().filter(|c| *c == '\n' || !c.is_control()).take(max).collect::<String>().trim_end().to_string()
}

/// `v / per` without zeros at its end.
pub fn num(v: i64, per: i64) -> Value {
    if v % per == 0 { json!(v / per) } else { json!(v as f64 / per as f64) }
}

/// A score times ten. What comes after the first decimal is cut off.
pub fn tenths(v: &Value) -> Option<i64> {
    let n = v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())?;
    (0.0..100_000.0).contains(&n).then(|| (n * 10.0 + 1e-6).floor() as i64)
}

/// The mean of `n` scores times ten, times a hundred, a half rounded up.
pub fn average(sum: i64, n: i64) -> Option<i64> {
    (n > 0).then(|| (sum * 20 + n) / (2 * n))
}

pub fn is_day(day: &str) -> bool {
    day.len() == 10 && NaiveDate::parse_from_str(day, "%Y-%m-%d").is_ok()
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// The day a moment falls on, by the clock of this computer.
pub fn day_of(ms: i64) -> String {
    Local.timestamp_millis_opt(ms).earliest().unwrap_or_default().format("%Y-%m-%d").to_string()
}

pub fn word(state: &str, tag: &str) -> &'static str {
    let one = if tag.is_empty() { state } else { tag };
    WORDS.into_iter().find(|w| *w == one).unwrap_or("none")
}

pub fn unword(word: &str) -> Option<(&'static str, &'static str)> {
    match word {
        "present" => Some(("present", "")),
        "late" => Some(("present", "late")),
        "makeup" => Some(("present", "makeup")),
        "early" => Some(("early", "")),
        "absent" => Some(("absent", "")),
        _ => None,
    }
}

// ---------- classes and students ----------

pub fn class_name(c: &Connection, id: i64) -> Out<Option<String>> {
    Ok(db::one(c, "SELECT name FROM classes WHERE id = ?1", [id], |r| r.get(0))?)
}

pub fn classes(c: &Connection) -> Out<Vec<Value>> {
    let sql = "SELECT c.id, c.name, (SELECT COUNT(*) FROM students s WHERE s.class_id = c.id), c.sample FROM classes c ORDER BY c.name, c.id";
    Ok(db::all(c, sql, [], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "students": r.get::<_, i64>(2)?, "sample": r.get::<_, bool>(3)? })))?)
}

/// The students of a class by name.
pub fn students(c: &Connection, class: i64) -> Out<Vec<(i64, String)>> {
    Ok(db::all(c, "SELECT id, name FROM students WHERE class_id = ?1 ORDER BY name, id", [class], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

fn free_class_name(c: &Connection, name: &str, but: i64) -> Out<String> {
    let name = clean(name, CLASS_TOP);
    if name.is_empty() {
        return Err(user("bad.class_name"));
    }
    if db::count(c, "SELECT COUNT(*) FROM classes WHERE name = ?1 AND id <> ?2", (&name, but))? > 0 {
        return Err(user("bad.class_same"));
    }
    Ok(name)
}

pub fn add_class(c: &Connection, name: &str) -> Out<i64> {
    let name = free_class_name(c, name, 0)?;
    c.execute("INSERT INTO classes (name, at) VALUES (?1, ?2)", (name, now()))?;
    let id = c.last_insert_rowid();
    db::bump(c)?;
    Ok(id)
}

pub fn rename_class(c: &Connection, id: i64, name: &str) -> Out<()> {
    let name = free_class_name(c, name, id)?;
    if c.execute("UPDATE classes SET name = ?2 WHERE id = ?1", (id, name))? == 0 {
        return Err(user("error.gone"));
    }
    Ok(db::bump(c)?)
}

pub fn count_class(c: &Connection, id: i64) -> Rpc {
    class_name(c, id)?.ok_or_else(|| user("error.gone"))?;
    let n = |sql: &str| db::count(c, sql, [id]);
    Ok(json!({
        "students": n("SELECT COUNT(*) FROM students WHERE class_id = ?1")?,
        "marks": n("SELECT COUNT(*) FROM students s JOIN marks m ON m.student_id = s.id WHERE s.class_id = ?1")?,
        "exams": n("SELECT COUNT(*) FROM exams WHERE class_id = ?1")?,
        "reports": n("SELECT COUNT(*) FROM reports WHERE class_id = ?1")?,
        "done": n("SELECT COUNT(*) FROM reports WHERE class_id = ?1 AND done_at IS NOT NULL")?,
    }))
}

pub fn delete_class(c: &Connection, id: i64) -> Out<()> {
    if c.execute("DELETE FROM classes WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    Ok(db::bump(c)?)
}

/// Adds the names the class does not have yet: how many were added, and the names left out.
pub fn add_students(c: &Connection, class: i64, names: &[String]) -> Out<(usize, Vec<String>)> {
    class_name(c, class)?.ok_or_else(|| user("error.gone"))?;
    let (mut added, mut skipped) = (0, vec![]);
    for name in names.iter().map(|n| clean(n, STUDENT_TOP)).filter(|n| !n.is_empty()) {
        match c.execute("INSERT INTO students (class_id, name, at) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING", (class, &name, now()))? {
            0 => skipped.push(name),
            _ => added += 1,
        }
    }
    if added > 0 {
        db::bump(c)?;
    }
    Ok((added, skipped))
}

pub fn rename_student(c: &Connection, id: i64, name: &str) -> Out<()> {
    let name = clean(name, STUDENT_TOP);
    if name.is_empty() {
        return Err(user("bad.student_name"));
    }
    let class: i64 = db::one(c, "SELECT class_id FROM students WHERE id = ?1", [id], |r| r.get(0))?.ok_or_else(|| user("error.gone"))?;
    if db::count(c, "SELECT COUNT(*) FROM students WHERE class_id = ?1 AND name = ?2 AND id <> ?3", (class, &name, id))? > 0 {
        return Err(user("bad.student_same"));
    }
    c.execute("UPDATE students SET name = ?2 WHERE id = ?1", (id, &name))?;
    c.execute("UPDATE report_students SET name = ?2 WHERE student_id = ?1 AND report_id IN (SELECT id FROM reports WHERE done_at IS NULL)", (id, &name))?;
    Ok(db::bump(c)?)
}

/// A finished report keeps the student by name.
pub fn delete_student(c: &Connection, id: i64) -> Out<()> {
    c.execute("DELETE FROM report_students WHERE student_id = ?1 AND (included = 0 OR report_id IN (SELECT id FROM reports WHERE done_at IS NULL))", [id])?;
    if c.execute("DELETE FROM students WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    Ok(db::bump(c)?)
}

// ---------- attendance ----------

/// The state and tag of a day. Empty: nothing recorded.
pub fn mark_of(c: &Connection, student: i64, day: &str) -> Out<(String, String)> {
    Ok(db::one(c, "SELECT state, tag FROM marks WHERE student_id = ?1 AND day = ?2", (student, day), |r| Ok((r.get(0)?, r.get(1)?)))?.unwrap_or_default())
}

/// An empty `state` takes the record away.
pub fn put_mark(c: &Connection, student: i64, day: &str, state: &str, tag: &str) -> Out<()> {
    if state.is_empty() {
        c.execute("DELETE FROM marks WHERE student_id = ?1 AND day = ?2", (student, day))?;
    } else {
        c.execute(
            "INSERT INTO marks (student_id, day, state, tag) VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO UPDATE SET state = excluded.state, tag = excluded.tag",
            (student, day, state, tag),
        )?;
    }
    Ok(())
}

fn state_json(state: &str) -> Value {
    if state.is_empty() { Value::Null } else { json!(state) }
}

/// A state with its tag as the screen sent it.
fn read_mark(v: &Value) -> Out<(String, String)> {
    let state = v["state"].as_str().unwrap_or_default();
    let tag = v["tag"].as_str().filter(|_| state == "present").unwrap_or_default();
    if !["", "present", "early", "absent"].contains(&state) || !["", "late", "makeup"].contains(&tag) {
        return Err(user("error.failed"));
    }
    Ok((state.into(), tag.into()))
}

fn day_arg(args: &Value) -> Out<&str> {
    args["day"].as_str().filter(|d| is_day(d)).ok_or_else(|| user("error.failed"))
}

/// [(student, name, state, tag)] by name.
pub fn day_marks(c: &Connection, class: i64, day: &str) -> Out<Vec<(i64, String, String, String)>> {
    let sql = "SELECT s.id, s.name, COALESCE(m.state, ''), COALESCE(m.tag, '') FROM students s LEFT JOIN marks m ON m.student_id = s.id AND m.day = ?2
        WHERE s.class_id = ?1 ORDER BY s.name, s.id";
    Ok(db::all(c, sql, (class, day), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?)
}

/// How the attendance of a day stands in every class, by name. `blank`: nothing is recorded yet.
pub fn today(c: &Connection, day: &str) -> Out<Vec<Value>> {
    let sql = "SELECT c.id, c.name, COUNT(s.id), COALESCE(SUM(m.state = 'present'), 0), COALESCE(SUM(m.state = 'early'), 0), COALESCE(SUM(m.state = 'absent'), 0)
        FROM classes c LEFT JOIN students s ON s.class_id = c.id LEFT JOIN marks m ON m.student_id = s.id AND m.day = ?1 GROUP BY c.id ORDER BY c.name, c.id";
    Ok(db::all(c, sql, [day], |r| {
        let (all, present, early, absent): (i64, i64, i64, i64) = (r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?);
        Ok(json!({ "class_id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "all": all, "present": present, "early": early, "absent": absent, "blank": all - present - early - absent }))
    })?)
}

fn mark(c: &Connection, args: &Value) -> Rpc {
    let student = args["student_id"].as_i64().unwrap_or(0);
    let day = day_arg(args)?;
    let to = read_mark(args)?;
    if db::count(c, "SELECT COUNT(*) FROM students WHERE id = ?1", [student])? == 0 {
        return Err(user("error.gone"));
    }
    let now = mark_of(c, student, day)?;
    if now != read_mark(&args["was"])? {
        return Ok(json!({ "conflict": true, "state": state_json(&now.0), "tag": now.1 }));
    }
    if now != to {
        put_mark(c, student, day, &to.0, &to.1)?;
        db::bump(c)?;
    }
    Ok(json!({ "ok": true }))
}

fn mark_all(c: &Connection, class: i64, day: &str) -> Rpc {
    let was = day_marks(c, class, day)?;
    for (id, ..) in &was {
        put_mark(c, *id, day, "present", "")?;
    }
    db::bump(c)?;
    let undo: Vec<Value> = was.iter().map(|(id, _, state, tag)| json!({ "student_id": id, "state": state_json(state), "tag": tag })).collect();
    Ok(json!({ "n": was.len(), "undo": undo }))
}

fn mark_restore(c: &Connection, day: &str, undo: &Value) -> Rpc {
    let there = db::all(c, "SELECT id FROM students", [], |r| r.get::<_, i64>(0))?.into_iter().collect::<HashSet<_>>();
    for m in undo.as_array().into_iter().flatten() {
        let (state, tag) = read_mark(m)?;
        if let Some(id) = m["student_id"].as_i64().filter(|id| there.contains(id)) {
            put_mark(c, id, day, &state, &tag)?;
        }
    }
    db::bump(c)?;
    Ok(json!({}))
}

// ---------- exams ----------

pub fn exams(c: &Connection, class: Option<i64>, kind: &str) -> Out<Vec<Value>> {
    let sql = "SELECT e.id, e.name, e.kind, e.class_id, c.name, e.day, e.hidden, (SELECT COUNT(*) FROM scores s WHERE s.exam_id = e.id)
        FROM exams e JOIN classes c ON c.id = e.class_id WHERE (?1 IS NULL OR e.class_id = ?1) AND (?2 = '' OR e.kind = ?2) ORDER BY e.day DESC, e.id DESC";
    Ok(db::all(c, sql, (class, kind), |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "class_id": r.get::<_, i64>(3)?, "class": r.get::<_, String>(4)?,
            "day": r.get::<_, String>(5)?, "hidden": r.get::<_, bool>(6)?, "took": r.get::<_, i64>(7)? }))
    })?)
}

pub fn exam(c: &Connection, id: i64) -> Rpc {
    let sql = "SELECT e.rev, e.class_id, c.name, e.day, e.kind, e.name, e.graded, e.unit, e.full, e.items, e.scope, e.note, e.hidden FROM exams e JOIN classes c ON c.id = e.class_id WHERE e.id = ?1";
    let mut exam = db::one(c, sql, [id], |r| {
        Ok(json!({ "id": id, "rev": r.get::<_, i64>(0)?, "class_id": r.get::<_, i64>(1)?, "class": r.get::<_, String>(2)?, "day": r.get::<_, String>(3)?, "kind": r.get::<_, String>(4)?,
            "name": r.get::<_, String>(5)?, "graded": r.get::<_, bool>(6)?, "unit": r.get::<_, String>(7)?, "full": r.get::<_, i64>(8)?, "items": r.get::<_, Option<i64>>(9)?,
            "scope": serde_json::from_str::<Value>(&r.get::<_, String>(10)?).unwrap_or(json!([])), "note": r.get::<_, String>(11)?, "hidden": r.get::<_, bool>(12)? }))
    })?
    .ok_or_else(|| user("error.gone"))?;
    let (sum, n) = db::one(c, "SELECT COALESCE(SUM(tenths), 0), COUNT(tenths) FROM scores WHERE exam_id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?.unwrap_or((0, 0));
    exam["average"] = average(sum, n).map_or(Value::Null, |a| num(a, 100));
    let sql = "SELECT s.id, s.name, x.exam_id IS NOT NULL, x.tenths, COALESCE(x.comment, '') FROM students s LEFT JOIN scores x ON x.student_id = s.id AND x.exam_id = ?1
        WHERE s.class_id = ?2 ORDER BY s.name, s.id";
    let rows = db::all(c, sql, (id, exam["class_id"].as_i64()), |r| {
        let score = r.get::<_, Option<i64>>(3)?.map(|t| num(t, 10));
        Ok(json!({ "student_id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "on": r.get::<_, bool>(2)?, "score": score, "comment": r.get::<_, String>(4)? }))
    })?;
    exam["students"] = json!(rows);
    Ok(exam)
}

/// The empty form of a new exam. Everybody took it until somebody says otherwise.
pub fn new_exam(c: &Connection, class: Option<i64>, today: &str) -> Rpc {
    let (name, kids) = match class {
        Some(id) => (class_name(c, id)?.ok_or_else(|| user("error.gone"))?, students(c, id)?),
        None => Default::default(),
    };
    let kids: Vec<Value> = kids.into_iter().map(|(id, name)| json!({ "student_id": id, "name": name, "on": true, "score": null, "comment": "" })).collect();
    Ok(json!({ "id": null, "rev": 0, "class_id": class, "class": name, "day": today, "kind": "", "name": "", "graded": true, "unit": "point", "full": 100, "items": null,
        "scope": [], "note": "", "hidden": false, "average": null, "students": kids }))
}

/// What stops a form from being saved over what it was opened on. `rev`: of what is there now.
pub fn conflict(form: &Value, rev: Option<i64>, force: bool) -> Option<&'static str> {
    match rev {
        _ if force || form["id"].is_null() => None,
        None => Some("gone"),
        rev => (rev != form["rev"].as_i64()).then_some("changed"),
    }
}

pub fn save_exam(c: &Connection, exam: &Value, force: bool) -> Rpc {
    let found: Option<(i64, i64, i64)> = db::one(c, "SELECT id, class_id, rev FROM exams WHERE id = ?1", [exam["id"].as_i64()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    if let Some(conflict) = conflict(exam, found.map(|f| f.2), force) {
        return Ok(json!({ "conflict": conflict }));
    }
    let class = found.map(|f| f.1).or(exam["class_id"].as_i64()).unwrap_or(0);
    class_name(c, class)?.ok_or_else(|| user("bad.exam_class"))?;
    let there: HashMap<i64, String> = students(c, class)?.into_iter().collect();
    let text = |k: &str| exam[k].as_str().unwrap_or_default();
    let (graded, day, kind) = (exam["graded"] != false, text("day"), text("kind"));
    let points = text("unit") != "count";
    let full = exam["full"].as_i64().filter(|n| (1..=9999).contains(n));
    let items = exam["items"].as_i64().filter(|_| graded && points);
    let name = clean(text("name"), EXAM_TOP);
    let bad = [
        (there.is_empty(), "bad.exam_empty_class"),
        (!is_day(day), "bad.exam_day"),
        (graded && full.is_none(), "bad.exam_full"),
        (items.is_some_and(|n| !(1..=999).contains(&n)), "bad.exam_items"),
        (!KINDS.contains(&kind), "bad.exam_kind"),
        (name.is_empty(), "bad.exam_name"),
    ];
    if let Some((_, key)) = bad.into_iter().find(|(is, _)| *is) {
        return Err(user(key));
    }
    let full = full.unwrap_or(100);

    let mut dropped = vec![];
    let mut rows = HashMap::new();
    for s in exam["students"].as_array().into_iter().flatten() {
        let id = s["student_id"].as_i64().unwrap_or(0);
        let on = s["on"] == true;
        if there.contains_key(&id) {
            rows.insert(id, on.then(|| (tenths(&s["score"]).filter(|_| graded), prose(s["comment"].as_str().unwrap_or_default(), NOTE_TOP))));
        } else if on {
            dropped.push(s["name"].as_str().unwrap_or_default().to_string());
        }
    }
    let scores = || rows.values().flatten().map(|(score, _)| *score);
    if graded && scores().any(|s| s.is_none()) {
        return Err(user("bad.exam_score"));
    }
    if scores().flatten().any(|s| s > full * 10) {
        return Err(user("bad.exam_over"));
    }

    let scope: Vec<String> = exam["scope"].as_array().into_iter().flatten().filter_map(|t| Some(clean(t.as_str()?, SCOPE_TOP))).filter(|t| !t.is_empty()).take(SCOPES).collect();
    let (unit, scope, note) = (if points { "point" } else { "count" }, json!(scope).to_string(), prose(text("note"), NOTE_TOP));
    let hidden = exam["hidden"] == true;
    let id = match found {
        Some((id, ..)) => {
            c.execute(
                "UPDATE exams SET day = ?2, kind = ?3, name = ?4, graded = ?5, unit = ?6, full = ?7, items = ?8, scope = ?9, note = ?10, hidden = ?11, rev = rev + 1 WHERE id = ?1",
                (id, day, kind, &name, graded, unit, full, items, scope, note, hidden),
            )?;
            id
        }
        None => {
            c.execute(
                "INSERT INTO exams (class_id, day, kind, name, graded, unit, full, items, scope, note, hidden, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                (class, day, kind, &name, graded, unit, full, items, scope, note, hidden, now()),
            )?;
            c.last_insert_rowid()
        }
    };
    for (student, row) in &rows {
        match row {
            Some((score, comment)) => c.execute(
                "INSERT INTO scores (exam_id, student_id, tenths, comment) VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO UPDATE SET tenths = excluded.tenths, comment = excluded.comment",
                (id, student, score, comment),
            )?,
            None => c.execute("DELETE FROM scores WHERE exam_id = ?1 AND student_id = ?2", (id, student))?,
        };
    }
    // A draft lets go of an exam that left its period.
    c.execute("DELETE FROM report_exams WHERE exam_id = ?1 AND report_id IN (SELECT id FROM reports WHERE done_at IS NULL AND (?2 OR ?3 NOT BETWEEN start AND end))", (id, hidden, day))?;
    db::bump(c)?;
    Ok(json!({ "id": id, "dropped": dropped }))
}

pub fn delete_exam(c: &Connection, id: i64) -> Out<()> {
    if c.execute("DELETE FROM exams WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    Ok(db::bump(c)?)
}

// ---------- the screen ----------

pub fn call(app: &Arc<App>, name: &str, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or(0);
    let class = args["class_id"].as_i64();
    let named = args["name"].as_str().unwrap_or_default();
    let nothing = |_: ()| json!({});
    let c = app.db()?;
    match name {
        "today" => Ok(json!({ "rows": today(&c, &day_of(now()))? })),
        "day" => {
            let row = |(id, name, state, tag): (i64, String, String, String)| json!({ "student_id": id, "name": name, "state": state_json(&state), "tag": tag });
            Ok(json!({ "rows": day_marks(&c, class.unwrap_or(0), day_arg(args)?)?.into_iter().map(row).collect::<Vec<_>>() }))
        }
        "mark" => app.write(|c| mark(c, args)),
        "mark.all" => app.write(|c| mark_all(c, class.unwrap_or(0), day_arg(args)?)),
        "mark.restore" => app.write(|c| mark_restore(c, day_arg(args)?, &args["undo"])),
        "exams" => Ok(json!({ "rows": exams(&c, class, args["kind"].as_str().unwrap_or_default())? })),
        "exam" if args["id"].is_null() => new_exam(&c, class, &day_of(now())),
        "exam" => exam(&c, id),
        "exam.save" => app.write(|c| save_exam(c, &args["exam"], args["force"] == true)),
        "exam.delete" => app.write(|c| delete_exam(c, id)).map(nothing),
        "students" => Ok(json!({ "rows": students(&c, class.unwrap_or(0))?.into_iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>() })),
        "class.add" => Ok(json!({ "id": app.write(|c| add_class(c, named))? })),
        "class.rename" => app.write(|c| rename_class(c, id, named)).map(|()| json!({ "id": id })),
        "class.count" => count_class(&c, id),
        "class.delete" => app.write(|c| delete_class(c, id)).map(nothing),
        "students.add" => {
            let names: Vec<String> = args["names"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(String::from)).collect();
            let (added, skipped) = app.write(|c| add_students(c, class.unwrap_or(0), &names))?;
            Ok(json!({ "added": added, "skipped": skipped }))
        }
        "student.rename" => app.write(|c| rename_student(c, id, named)).map(nothing),
        _ => app.write(|c| delete_student(c, id)).map(nothing),
    }
}
