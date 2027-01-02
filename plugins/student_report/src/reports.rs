//! Reports: the list, the form, and the one page a student gets.
use crate::app::App;
use crate::rpc::{Out, Rpc, user};
use crate::store::{self, average, clean, day_of, is_day, num, prose};
use crate::text::Texts;
use crate::{db, files};
use chrono::{Datelike, Days, Months, NaiveDate, Weekday};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub const NAME_TOP: usize = 100;
pub const OPINION_TOP: usize = 2000;
pub const WRITER_TOP: usize = 40;
const PAGE: usize = 50;
/// How long a finished report can be taken back.
const REOPEN_MS: i64 = 60_000;

// ---------- what the records say about a period ----------

pub struct Exam {
    pub id: i64,
    pub day: String,
    pub kind: String,
    pub name: String,
    pub graded: bool,
    pub unit: String,
    pub full: i64,
    pub scope: Vec<String>,
    /// Of everybody who took it, times a hundred.
    pub average: Option<i64>,
    pub took: i64,
}

#[derive(Default, Clone, Copy, PartialEq)]
pub struct Tally {
    pub present: i64,
    pub late: i64,
    pub makeup: i64,
    pub early: i64,
    pub absent: i64,
}

impl Tally {
    pub fn all(&self) -> i64 {
        self.present + self.early + self.absent
    }

    pub fn json(&self) -> Value {
        json!({ "present": self.present, "late": self.late, "makeup": self.makeup, "early": self.early, "absent": self.absent })
    }
}

/// The records of one class from `start` to `end`, both included.
pub struct Facts {
    pub kids: Vec<(i64, String)>,
    /// By day, then in the order they were added. Exams kept for the school are not here.
    pub exams: Vec<Exam>,
    /// (day, state, tag) by day.
    marks: HashMap<i64, Vec<(String, String, String)>>,
    /// (exam, student) → score times ten, comment.
    scores: HashMap<(i64, i64), (Option<i64>, String)>,
}

impl Facts {
    pub fn load(c: &Connection, class: i64, start: &str, end: &str) -> Out<Facts> {
        let within = (class, start, end);
        let mut marks: HashMap<i64, Vec<_>> = HashMap::new();
        let sql = "SELECT m.student_id, m.day, m.state, m.tag FROM students s JOIN marks m ON m.student_id = s.id WHERE s.class_id = ?1 AND m.day BETWEEN ?2 AND ?3 ORDER BY m.day";
        for (id, mark) in db::all(c, sql, within, |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))? {
            marks.entry(id).or_default().push(mark);
        }
        let sql = "SELECT x.exam_id, x.student_id, x.tenths, x.comment FROM exams e JOIN scores x ON x.exam_id = e.id WHERE e.class_id = ?1 AND e.day BETWEEN ?2 AND ?3 AND e.hidden = 0";
        let scores = db::all(c, sql, within, |r| Ok(((r.get(0)?, r.get(1)?), (r.get(2)?, r.get(3)?))))?.into_iter().collect();
        let sql = "SELECT e.id, e.day, e.kind, e.name, e.graded, e.unit, e.full, e.scope, COALESCE(SUM(x.tenths), 0), COUNT(x.tenths), COUNT(x.student_id)
            FROM exams e LEFT JOIN scores x ON x.exam_id = e.id WHERE e.class_id = ?1 AND e.day BETWEEN ?2 AND ?3 AND e.hidden = 0 GROUP BY e.id ORDER BY e.day, e.id";
        let exams = db::all(c, sql, within, |r| {
            Ok(Exam {
                id: r.get(0)?,
                day: r.get(1)?,
                kind: r.get(2)?,
                name: r.get(3)?,
                graded: r.get(4)?,
                unit: r.get(5)?,
                full: r.get(6)?,
                scope: serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or_default(),
                average: average(r.get(8)?, r.get(9)?),
                took: r.get(10)?,
            })
        })?;
        Ok(Facts { kids: store::students(c, class)?, exams, marks, scores })
    }

    pub fn name(&self, student: i64) -> Option<&str> {
        self.kids.iter().find(|(id, _)| *id == student).map(|(_, name)| name.as_str())
    }

    pub fn tally(&self, student: i64) -> Tally {
        let mut t = Tally::default();
        for (_, state, tag) in self.marks.get(&student).into_iter().flatten() {
            match state.as_str() {
                "present" => t.present += 1,
                "early" => t.early += 1,
                _ => t.absent += 1,
            }
            t.late += i64::from(tag == "late");
            t.makeup += i64::from(tag == "makeup");
        }
        t
    }

    /// The chosen exams the student took, with the score times ten and the comment.
    pub fn taken<'a>(&'a self, student: i64, chosen: &'a [i64]) -> impl Iterator<Item = (&'a Exam, Option<i64>, &'a str)> {
        self.exams.iter().filter(|e| chosen.contains(&e.id)).filter_map(move |e| self.scores.get(&(e.id, student)).map(|(score, comment)| (e, *score, comment.as_str())))
    }

    /// `rows`: the numbers of the report's lines by student.
    fn material(&self, rows: &HashMap<i64, i64>, only: impl Fn(i64) -> bool, exam: impl Fn(i64) -> bool) -> Value {
        let exams: Vec<&Exam> = self.exams.iter().filter(|e| exam(e.id)).collect();
        let kid = |(id, name): &(i64, String)| {
            let took: Vec<i64> = exams.iter().map(|e| e.id).filter(|e| self.scores.contains_key(&(*e, *id))).collect();
            json!({ "student_id": id, "row": rows.get(id), "name": name, "marks": self.tally(*id).json(), "took": took })
        };
        let line = |e: &&Exam| json!({ "id": e.id, "day": e.day, "kind": e.kind, "name": e.name, "graded": e.graded, "unit": e.unit, "full": e.full, "took": e.took });
        json!({ "students": self.kids.iter().filter(|k| only(k.0)).map(kid).collect::<Vec<_>>(), "exams": exams.iter().map(line).collect::<Vec<_>>() })
    }
}

// ---------- the form ----------

pub struct Kid {
    pub row: Option<i64>,
    pub student: Option<i64>,
    pub name: String,
    pub on: bool,
    pub phrase: i64,
    pub touched: bool,
    pub opinion: String,
    pub draft: String,
    pub doubt: bool,
    pub files: Vec<Value>,
}

pub struct Form {
    pub id: Option<i64>,
    pub rev: i64,
    pub class_id: i64,
    pub class: String,
    pub name: String,
    pub start: String,
    pub end: String,
    pub with_marks: bool,
    pub with_scores: bool,
    pub with_average: bool,
    pub exams: Vec<i64>,
    pub opinion: String,
    pub writer: String,
    /// Milliseconds.
    pub done_at: Option<i64>,
    pub kids: Vec<Kid>,
}

impl Form {
    /// As the screen or a tool sent it, cut to what can be saved.
    pub fn read(v: &Value) -> Form {
        let text = |k: &str| v[k].as_str().unwrap_or_default();
        let day = |k: &str| Some(text(k)).filter(|d| is_day(d)).unwrap_or_default().to_string();
        let kid = |s: &Value| {
            let text = |k: &str| s[k].as_str().unwrap_or_default();
            Kid {
                row: s["row"].as_i64(),
                student: s["student_id"].as_i64(),
                name: clean(text("name"), store::STUDENT_TOP),
                on: s["on"] == true,
                phrase: s["phrase"].as_i64().filter(|p| (1..=10).contains(p)).unwrap_or(1),
                touched: s["touched"] == true,
                opinion: prose(text("opinion"), OPINION_TOP),
                draft: Some(text("draft")).filter(|d| ["ai", "numbers"].contains(d)).unwrap_or_default().to_string(),
                doubt: s["doubt"] == true,
                files: s["files"].as_array().cloned().unwrap_or_default(),
            }
        };
        let mut seen = HashSet::new();
        Form {
            id: v["id"].as_i64(),
            rev: v["rev"].as_i64().unwrap_or(0),
            class_id: v["class_id"].as_i64().unwrap_or(0),
            class: String::new(),
            name: clean(text("name"), NAME_TOP),
            start: day("start"),
            end: day("end"),
            with_marks: v["with_marks"] == true,
            with_scores: v["with_scores"] == true,
            with_average: v["with_average"] != false,
            exams: v["exams"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect(),
            opinion: prose(text("opinion"), OPINION_TOP),
            writer: clean(text("writer"), WRITER_TOP),
            done_at: None,
            kids: v["students"].as_array().into_iter().flatten().map(kid).filter(|k| k.student.is_none_or(|id| seen.insert(id))).collect(),
        }
    }

    pub fn json(&self) -> Value {
        let kid = |k: &Kid| {
            json!({ "row": k.row, "student_id": k.student, "name": k.name, "on": k.on, "phrase": k.phrase, "touched": k.touched, "opinion": k.opinion,
                "draft": k.draft, "doubt": k.doubt, "files": k.files })
        };
        json!({ "id": self.id, "rev": self.rev, "class_id": self.class_id, "class": self.class, "name": self.name, "start": self.start, "end": self.end,
            "with_marks": self.with_marks, "with_scores": self.with_scores, "with_average": self.with_average, "exams": self.exams, "opinion": self.opinion,
            "writer": self.writer, "done_at": self.done_at.map(day_of), "students": self.kids.iter().map(kid).collect::<Vec<_>>() })
    }

    /// The one page of a student.
    fn paper(&self, kid: &Kid, facts: &Facts, day: &str) -> Value {
        let id = kid.student.unwrap_or(0);
        let marks = self.with_marks.then(|| {
            let mut m = facts.tally(id).json();
            m["days"] = facts.marks.get(&id).into_iter().flatten().map(|(day, state, tag)| json!({ "day": day, "state": state, "tag": tag })).collect();
            m
        });
        let scores = self.with_scores.then(|| {
            let line = |(e, score, _): (&Exam, Option<i64>, &str)| {
                json!({ "id": e.id, "day": e.day, "kind": e.kind, "name": e.name, "graded": e.graded, "unit": e.unit, "full": e.full,
                    "score": score.map(|s| num(s, 10)), "average": e.average.filter(|_| self.with_average).map(|a| num(a, 100)) })
            };
            json!({ "average": self.with_average, "exams": facts.taken(id, &self.exams).map(line).collect::<Vec<_>>() })
        });
        json!({ "student": facts.name(id).unwrap_or(&kid.name), "class": self.class, "name": self.name, "start": self.start, "end": self.end, "marks": marks, "scores": scores,
            "phrase": kid.phrase, "opinion": kid.opinion, "day": day, "writer": self.writer, "summary": self.opinion, "files": kid.files })
    }
}

/// A form with the days in it, and nobody left out: what a new report starts from.
pub fn new_form(c: &Connection, class: i64, start: &str, end: &str) -> Out<Form> {
    let kids: Vec<Value> = store::students(c, class)?.into_iter().map(|(id, name)| json!({ "student_id": id, "name": name, "on": true, "phrase": 1 })).collect();
    let mut f = Form::read(&json!({ "class_id": class, "start": start, "end": end, "writer": db::setting(c, "writer")?, "students": kids }));
    f.class = store::class_name(c, class)?.ok_or_else(|| user("error.gone"))?;
    Ok(f)
}

/// A saved report. A finished one comes from what was kept when it was finished.
pub fn load(c: &Connection, id: i64) -> Out<Form> {
    let sql = "SELECT r.rev, r.class_id, c.name, r.class_name, r.name, r.start, r.end, r.with_marks, r.with_scores, r.with_average, r.opinion, r.writer, r.done_at
        FROM reports r JOIN classes c ON c.id = r.class_id WHERE r.id = ?1";
    let mut f = db::one(c, sql, [id], |r| {
        let done_at: Option<i64> = r.get(12)?;
        Ok(Form {
            id: Some(id),
            rev: r.get(0)?,
            class_id: r.get(1)?,
            class: r.get(if done_at.is_some() { 3 } else { 2 })?,
            name: r.get(4)?,
            start: r.get(5)?,
            end: r.get(6)?,
            with_marks: r.get(7)?,
            with_scores: r.get(8)?,
            with_average: r.get(9)?,
            exams: vec![],
            opinion: r.get(10)?,
            writer: r.get(11)?,
            done_at,
            kids: vec![],
        })
    })?
    .ok_or_else(|| user("error.gone"))?;
    let done = f.done_at.is_some();
    f.exams = if done {
        frozen(c, id)?["exams"].as_array().into_iter().flatten().filter_map(|e| e["id"].as_i64()).collect()
    } else {
        let sql = "SELECT e.id FROM report_exams x JOIN exams e ON e.id = x.exam_id WHERE x.report_id = ?1 AND e.hidden = 0 AND e.day BETWEEN ?2 AND ?3 ORDER BY e.day, e.id";
        db::all(c, sql, (id, &f.start, &f.end), |r| r.get(0))?
    };
    let sql = "SELECT id, student_id, name, included, phrase, touched, opinion, draft, doubt, files FROM report_students WHERE report_id = ?1 AND (included = 1 OR ?2 = 0) ORDER BY name, id";
    f.kids = db::all(c, sql, (id, done), |r| {
        Ok(Kid {
            row: r.get(0)?,
            student: r.get(1)?,
            name: r.get(2)?,
            on: r.get(3)?,
            phrase: r.get(4)?,
            touched: r.get(5)?,
            opinion: r.get(6)?,
            draft: if done { String::new() } else { r.get(7)? },
            doubt: !done && r.get(8)?,
            files: serde_json::from_str(&r.get::<_, String>(9)?).unwrap_or_default(),
        })
    })?;
    Ok(f)
}

fn frozen(c: &Connection, id: i64) -> Rpc {
    let kept: Option<String> = db::one(c, "SELECT material FROM reports WHERE id = ?1", [id], |r| r.get(0))?.flatten();
    Ok(kept.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(json!({ "students": [], "exams": [] })))
}

pub fn material(c: &Connection, class: i64, start: &str, end: &str) -> Rpc {
    Ok(Facts::load(c, class, start, end)?.material(&HashMap::new(), |_| true, |_| true))
}

/// A report with the numbers of its period, and the students who joined the class after it was saved.
pub fn open(c: &Connection, id: i64) -> Rpc {
    let f = load(c, id)?;
    let rows: HashMap<i64, i64> = f.kids.iter().filter_map(|k| Some((k.student?, k.row?))).collect();
    if f.done_at.is_some() {
        let mut m = frozen(c, id)?;
        for s in m["students"].as_array_mut().into_iter().flatten() {
            let row = s["row"].as_i64();
            s["student_id"] = json!(f.kids.iter().find(|k| k.row == row).and_then(|k| k.student));
        }
        return Ok(json!({ "form": f.json(), "material": m, "missing": [] }));
    }
    let facts = Facts::load(c, f.class_id, &f.start, &f.end)?;
    let missing: Vec<Value> = facts.kids.iter().filter(|(id, _)| !rows.contains_key(id)).map(|(id, name)| json!({ "student_id": id, "name": name })).collect();
    Ok(json!({ "form": f.json(), "material": facts.material(&rows, |_| true, |_| true), "missing": missing }))
}

// ---------- saving ----------

/// Saves a form, and finishes it when `finish` is set: then every page is kept as it is now.
pub fn save(c: &Connection, form: &Value, finish: bool, force: bool, now: i64) -> Rpc {
    let mut f = Form::read(form);
    let sql = "SELECT class_id, rev, done_at IS NOT NULL FROM reports WHERE id = ?1";
    let found: Option<(i64, i64, bool)> = db::one(c, sql, [f.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let done = found.is_some_and(|r| r.2).then_some("done");
    if let Some(conflict) = done.or(store::conflict(form, found.map(|r| r.1), force)) {
        return Ok(json!({ "conflict": conflict }));
    }
    match found {
        Some((class, ..)) => f.class_id = class,
        None => f.id = None,
    }
    f.class = store::class_name(c, f.class_id)?.ok_or_else(|| user("bad.class"))?;
    let facts = Facts::load(c, f.class_id, &f.start, &f.end)?;
    let (kids, gone): (Vec<Kid>, Vec<Kid>) = std::mem::take(&mut f.kids).into_iter().partition(|k| k.student.is_some_and(|id| facts.name(id).is_some()));
    f.kids = kids;
    let bad = [
        (f.start.is_empty(), "bad.start"),
        (f.end.is_empty(), "bad.end"),
        (f.end < f.start, "bad.order"),
        (f.name.is_empty(), "bad.name"),
        (!f.kids.iter().any(|k| k.on), "bad.nobody"),
    ];
    if let Some((_, key)) = bad.into_iter().find(|(is, _)| *is) {
        return Err(user(key));
    }
    f.exams.retain(|id| facts.exams.iter().any(|e| e.id == *id));

    let id = match f.id {
        Some(id) => {
            c.execute(
                "UPDATE reports SET name = ?2, start = ?3, end = ?4, with_marks = ?5, with_scores = ?6, with_average = ?7, opinion = ?8, writer = ?9, saved_at = ?10, rev = rev + 1 WHERE id = ?1",
                (id, &f.name, &f.start, &f.end, f.with_marks, f.with_scores, f.with_average, &f.opinion, &f.writer, now),
            )?;
            id
        }
        None => {
            c.execute(
                "INSERT INTO reports (class_id, name, start, end, with_marks, with_scores, with_average, opinion, writer, created_at, saved_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
                (f.class_id, &f.name, &f.start, &f.end, f.with_marks, f.with_scores, f.with_average, &f.opinion, &f.writer, now),
            )?;
            c.last_insert_rowid()
        }
    };
    c.execute("DELETE FROM report_exams WHERE report_id = ?1", [id])?;
    for exam in &f.exams {
        c.execute("INSERT OR IGNORE INTO report_exams (report_id, exam_id) VALUES (?1, ?2)", (id, exam))?;
    }
    save_kids(c, id, &mut f.kids, &facts)?;
    c.execute("UPDATE reports SET done_at = ?2 WHERE id = ?1 AND ?3", (id, now, finish))?;
    if finish {
        freeze(c, id, &f, &facts, &day_of(now))?;
    }
    db::put_setting(c, "writer", &json!(f.writer))?;
    db::bump(c)?;
    let rev = db::count(c, "SELECT rev FROM reports WHERE id = ?1", [id])?;
    Ok(json!({ "id": id, "rev": rev, "dropped": gone.iter().filter(|k| k.on).map(|k| &k.name).collect::<Vec<_>>() }))
}

/// A student who was never in the report and is not chosen now gets no line. One who was keeps the words written.
fn save_kids(c: &Connection, report: i64, kids: &mut [Kid], facts: &Facts) -> Out<()> {
    let mut left: HashMap<i64, i64> = db::all(c, "SELECT student_id, id FROM report_students WHERE report_id = ?1", [report], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    for k in kids {
        let student = k.student.unwrap_or(0);
        k.name = facts.name(student).unwrap_or_default().to_string();
        k.files = files::known(c, &k.files)?;
        k.row = left.remove(&student);
        let files = json!(k.files).to_string();
        let line = (report, student, &k.name, k.on, k.phrase, k.touched, &k.opinion, &k.draft, k.doubt, files);
        if k.row.is_some() || k.on {
            c.execute(
                "INSERT INTO report_students (report_id, student_id, name, included, phrase, touched, opinion, draft, doubt, files) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT (report_id, student_id) DO UPDATE SET name = excluded.name, included = excluded.included, phrase = excluded.phrase, touched = excluded.touched,
                 opinion = excluded.opinion, draft = excluded.draft, doubt = excluded.doubt, files = excluded.files",
                line,
            )?;
            k.row = Some(k.row.unwrap_or_else(|| c.last_insert_rowid()));
        }
    }
    for row in left.values() {
        c.execute("DELETE FROM report_students WHERE id = ?1", [row])?;
    }
    Ok(())
}

fn freeze(c: &Connection, id: i64, f: &Form, facts: &Facts, day: &str) -> Out<()> {
    let on: Vec<&Kid> = f.kids.iter().filter(|k| k.on).collect();
    for k in &on {
        c.execute("UPDATE report_students SET paper = ?2 WHERE id = ?1", (k.row, f.paper(k, facts, day).to_string()))?;
    }
    let rows: HashMap<i64, i64> = on.iter().filter_map(|k| Some((k.student?, k.row?))).collect();
    let material = facts.material(&rows, |id| rows.contains_key(&id), |id| f.exams.contains(&id));
    c.execute("UPDATE reports SET class_name = ?2, material = ?3 WHERE id = ?1", (id, &f.class, material.to_string()))?;
    Ok(())
}

pub fn reopen(c: &Connection, id: i64, now: i64) -> Out<()> {
    let done: Option<i64> = db::one(c, "SELECT done_at FROM reports WHERE id = ?1", [id], |r| r.get(0))?.ok_or_else(|| user("error.gone"))?;
    let Some(done) = done else { return Ok(()) };
    if now - done > REOPEN_MS {
        return Err(user("error.too_late"));
    }
    c.execute("UPDATE reports SET done_at = NULL, class_name = '', material = NULL, rev = rev + 1 WHERE id = ?1", [id])?;
    c.execute("DELETE FROM report_students WHERE report_id = ?1 AND student_id IS NULL", [id])?;
    c.execute("UPDATE report_students SET paper = NULL, name = (SELECT s.name FROM students s WHERE s.id = student_id) WHERE report_id = ?1", [id])?;
    Ok(db::bump(c)?)
}

/// Only a draft: a finished report goes with its class.
pub fn delete(c: &Connection, id: i64) -> Out<()> {
    if load(c, id)?.done_at.is_some() {
        return Err(user("error.done"));
    }
    c.execute("DELETE FROM reports WHERE id = ?1", [id])?;
    Ok(db::bump(c)?)
}

// ---------- reading ----------

pub struct Left {
    pub people: i64,
    /// Students without a comment.
    pub blank: i64,
    /// Students with an AI draft nobody has read.
    pub unread: i64,
}

/// Who is in a saved report, and what a draft still waits for.
pub fn left(c: &Connection, id: i64) -> Out<Left> {
    let sql = "SELECT COUNT(*), COALESCE(SUM(s.opinion = ''), 0), COALESCE(SUM(s.draft <> '' AND r.done_at IS NULL), 0) FROM report_students s JOIN reports r ON r.id = s.report_id WHERE r.id = ?1 AND s.included = 1";
    let left = db::one(c, sql, [id], |r| Ok(Left { people: r.get(0)?, blank: r.get(1)?, unread: r.get(2)? }))?;
    left.ok_or_else(|| user("error.gone"))
}

pub fn list(c: &Connection, args: &Value, most: usize) -> Rpc {
    let sql = "SELECT r.id, r.name, r.done_at IS NOT NULL, r.class_id, CASE WHEN r.done_at IS NULL THEN c.name ELSE r.class_name END,
            r.writer, COALESCE(r.done_at, r.saved_at) AS at, r.start, r.end
        FROM reports r JOIN classes c ON c.id = r.class_id
        WHERE (?1 IS NULL OR r.class_id = ?1) AND (?2 NOT IN ('done', 'draft') OR (r.done_at IS NULL) = (?2 = 'draft'))
            AND (?3 = '' OR EXISTS (SELECT 1 FROM report_students s WHERE s.report_id = r.id AND s.included = 1 AND instr(lower(s.name), lower(?3))))
            AND r.start <= ?6 AND r.end >= ?7
        ORDER BY at DESC, r.id DESC LIMIT ?4 OFFSET ?5";
    let student = clean(args["student"].as_str().unwrap_or_default(), store::STUDENT_TOP);
    let find = (args["class_id"].as_i64(), args["status"].as_str().unwrap_or("all"), student, most as i64 + 1, args["offset"].as_i64().unwrap_or(0).max(0),
        args["to"].as_str().unwrap_or("9999-99-99"), args["from"].as_str().unwrap_or("0000-00-00"));
    let mut rows = db::all(c, sql, find, |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "done": r.get::<_, bool>(2)?, "class_id": r.get::<_, i64>(3)?, "class": r.get::<_, String>(4)?,
            "writer": r.get::<_, String>(5)?, "day": day_of(r.get(6)?), "start": r.get::<_, String>(7)?, "end": r.get::<_, String>(8)? }))
    })?;
    let more = rows.len() > most;
    rows.truncate(most);
    for row in &mut rows {
        let left = left(c, row["id"].as_i64().unwrap_or(0))?;
        (row["count"], row["blank"], row["unread"]) = (json!(left.people), json!(left.blank), json!(left.unread));
    }
    Ok(json!({ "rows": rows, "more": more }))
}

/// The page a student would get from an unsaved form.
pub fn paper_of(c: &Connection, form: &Value, student: i64, today: &str) -> Rpc {
    let mut f = Form::read(form);
    f.class = store::class_name(c, f.class_id)?.ok_or_else(|| user("error.gone"))?;
    let facts = Facts::load(c, f.class_id, &f.start, &f.end)?;
    let kid = f.kids.iter().find(|k| k.student == Some(student)).ok_or_else(|| user("error.gone"))?;
    Ok(f.paper(kid, &facts, today))
}

/// The page on one line of a saved report.
pub fn paper_at(c: &Connection, id: i64, row: i64, today: &str) -> Rpc {
    let sql = "SELECT paper FROM report_students WHERE id = ?1 AND report_id = ?2";
    let kept: Option<String> = db::one(c, sql, (row, id), |r| r.get(0))?.ok_or_else(|| user("error.gone"))?;
    if let Some(paper) = kept.and_then(|p| serde_json::from_str(&p).ok()) {
        return Ok(paper);
    }
    let f = load(c, id)?;
    let kid = f.kids.iter().find(|k| k.row == Some(row)).ok_or_else(|| user("error.gone"))?;
    Ok(f.paper(kid, &Facts::load(c, f.class_id, &f.start, &f.end)?, today))
}

/// A made-up page of the month before `today`, so every card has something to show on any day.
pub fn example(texts: &Texts, lang: &str, today: NaiveDate) -> Value {
    let t = |key: &str| texts.t(lang, &format!("paper.example_{key}"), &[]);
    let end = today.with_day(1).unwrap_or(today) - Days::new(1);
    let start = end.with_day(1).unwrap_or(end);
    let at = |day: u32| start.with_day(day).unwrap_or(start).to_string();
    let states = ["present", "late", "present", "absent", "makeup", "present", "present", "early", "late", "present", "present", "present"];
    let class_days = start.iter_days().filter(|d| [Weekday::Mon, Weekday::Wed, Weekday::Fri].contains(&d.weekday()));
    let days: Vec<Value> = class_days.zip(states).filter_map(|(d, w)| store::unword(w).map(|(state, tag)| json!({ "day": d.to_string(), "state": state, "tag": tag }))).collect();
    let names = t("exams");
    let numbers = [("achievement", "point", 100, 820, 7800, 6), ("quiz", "count", 20, 180, 1550, 13), ("monthly", "point", 100, 915, 7888, 24), ("achievement", "point", 100, 880, 7425, 27)];
    let mut exams = vec![];
    for (name, (kind, unit, full, score, average, day)) in names.split('|').zip(numbers) {
        exams.push(json!({ "id": exams.len() + 1, "day": at(day), "kind": kind, "name": name, "graded": true, "unit": unit, "full": full, "score": num(score, 10), "average": num(average, 100) }));
    }
    json!({
        "student": t("student"), "class": t("class"), "name": t("name"), "start": start.to_string(), "end": end.to_string(),
        "marks": { "present": 10, "late": 2, "makeup": 1, "early": 1, "absent": 1, "days": days },
        "scores": { "average": true, "exams": exams },
        "phrase": 5, "opinion": t("opinion"), "day": today.to_string(), "writer": t("writer"), "summary": t("summary"), "files": [],
    })
}

/// The first day of the month of `day`, and `day`.
pub fn this_month(day: &str) -> (String, String) {
    (format!("{}01", &day[..8]), day.to_string())
}

/// The whole month before the one of `day`.
pub fn last_month(day: NaiveDate) -> (NaiveDate, NaiveDate) {
    let first = day.with_day(1).unwrap_or(day);
    (first - Months::new(1), first - Days::new(1))
}

// ---------- the screen ----------

fn state(c: &Connection, today: &str) -> Rpc {
    let classes = store::classes(c)?;
    let there = |f: &Value| classes.iter().any(|k| k["id"] == f["class_id"]) || f["class_id"].is_null();
    let form = Some(db::setting(c, "form")?).filter(|f| f.is_object() && there(f));
    Ok(json!({ "rev": db::rev(c)?, "today": today, "empty": classes.is_empty(), "sample": classes.iter().any(|k| k["sample"] == true),
        "writer": db::setting(c, "writer")?.as_str().unwrap_or_default(), "form": form, "classes": classes }))
}

pub fn call(app: &Arc<App>, name: &str, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or(0);
    let now = store::now();
    let today = day_of(now);
    let text = |k: &str| args[k].as_str().unwrap_or_default();
    let nothing = |_: ()| json!({});
    let c = app.db()?;
    match name {
        "state" => state(&c, &today),
        "reports" => list(&c, args, PAGE),
        "report" => open(&c, id),
        "material" => material(&c, args["class_id"].as_i64().unwrap_or(0), text("start"), text("end")),
        "report.save" | "report.finish" => app.write(|c| {
            let saved = save(c, &args["form"], name == "report.finish", args["force"] == true, now)?;
            if saved["conflict"].is_null() {
                c.execute("DELETE FROM settings WHERE key = 'form'", [])?;
            }
            Ok(saved)
        }),
        "report.reopen" => app.write(|c| reopen(c, id, now)).map(nothing),
        "report.delete" => app.write(|c| delete(c, id)).map(nothing),
        "paper" if args["example"] == true => {
            let e = app.env();
            Ok(example(&e.texts, &e.lang, today.parse().unwrap_or_default()))
        }
        "paper" if args["form"].is_object() => paper_of(&c, &args["form"], args["student_id"].as_i64().unwrap_or(0), &today),
        "paper" => paper_at(&c, id, args["row"].as_i64().unwrap_or(0), &today),
        _ => app.write(|c| Ok(db::put_setting(c, "form", &args["form"])?)).map(nothing),
    }
}
