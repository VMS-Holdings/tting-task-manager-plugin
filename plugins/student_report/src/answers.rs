//! What the tools that only read answer, and how a call names a class or a student.
use crate::app::App;
use crate::reports::{self, Facts};
use crate::rpc::{Out, Rpc};
use crate::store::{self, clean, num};
use crate::tools::{ATTENDANCE, CLASSES, EXAMS, IMPORTS, MOST, REPORTS, STUDENTS, tell};
use crate::{db, import};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashMap;

pub fn done(said: impl Into<String>, result: Value) -> Rpc {
    Ok(json!({ "summary": said.into(), "result": result }))
}

/// Where the buttons are for what no tool does, in the words on the user's screen.
pub fn on_screen(app: &App) -> String {
    let e = app.env();
    let t = |key: &str| e.texts.t(&e.lang, key, &[]);
    format!(
        "Pictures and attachments are made on the screen only. One student's picture: open the report, press \"{}\" next to the student, then \"{}\". Pictures of everybody: open a finished report and press \"{}\". A file for a student: open a draft and press \"{}\" under the student's comment.",
        t("report.preview"), t("paper.save"), t("report.save_all"), t("report.attach")
    )
}

// ---------- who is meant ----------

pub fn said(v: &Value) -> String {
    v.as_str().map(|s| clean(s, 200)).unwrap_or_else(|| if v.is_i64() { v.to_string() } else { String::new() })
}

pub fn rows_of(args: &Value, k: &str) -> Vec<Value> {
    args[k].as_array().cloned().unwrap_or_default()
}

/// The one thing that is asked for: by its whole name, its id, or a part of the name only it has.
fn pick(what: &str, asked: &Value, all: Vec<(i64, String, String)>) -> Out<(i64, String)> {
    let asked = said(asked);
    if asked.is_empty() {
        return Err(tell(format!("Name a {what}, or give its id.")));
    }
    let part = asked.to_lowercase();
    let whole: Vec<_> = all.iter().filter(|(_, name, _)| *name == asked).collect();
    let by_id: Vec<_> = all.iter().filter(|(id, ..)| id.to_string() == asked).collect();
    let partly: Vec<_> = all.iter().filter(|(_, name, _)| name.to_lowercase().contains(&part)).collect();
    let hits = [whole, by_id, partly].into_iter().find(|h| !h.is_empty()).unwrap_or_default();
    match hits[..] {
        [(id, name, _)] => Ok((*id, name.clone())),
        [] => Err(tell(format!("There is no {what} \"{asked}\". Nothing was done."))),
        _ => {
            let some: Vec<String> = hits.iter().take(10).map(|(id, name, place)| format!("{name}{place} (id {id})")).collect();
            Err(tell(format!("\"{asked}\" fits {} {what}{}: {}. Nothing was done. Ask which one, and give its id.", hits.len(), if what == "class" { "es" } else { "s" }, some.join(", "))))
        }
    }
}

pub fn class_of(c: &Connection, asked: &Value) -> Out<(i64, String)> {
    pick("class", asked, db::all(c, "SELECT id, name, '' FROM classes ORDER BY name", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?)
}

pub fn class_if(c: &Connection, args: &Value) -> Out<Option<i64>> {
    if args["class"].is_null() { Ok(None) } else { Ok(Some(class_of(c, &args["class"])?.0)) }
}

pub fn student_of(c: &Connection, class: Option<i64>, asked: &Value) -> Out<(i64, String)> {
    let sql = "SELECT s.id, s.name, ' in ' || c.name FROM students s JOIN classes c ON c.id = s.class_id WHERE ?1 IS NULL OR s.class_id = ?1 ORDER BY s.name, s.id";
    pick("student", asked, db::all(c, sql, [class], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?)
}

// ---------- finding ----------

/// The rows of one answer, and whether there are more. `rows` holds one row more than fits when there are.
fn page(what: &str, mut rows: Vec<Value>) -> (String, Value) {
    let more = rows.len() > MOST;
    rows.truncate(MOST);
    (format!("{}{} {what}.", rows.len(), if more { "+" } else { "" }), json!({ "rows": rows, "more": more }))
}

const IS_STUDENT: &str = "(?2 = '' OR CAST(s.id AS TEXT) = ?2 OR instr(lower(s.name), lower(?2)))";

struct Asked<'a> {
    args: &'a Value,
    class: Option<i64>,
    student: String,
    from: &'a str,
    to: &'a str,
    skip: usize,
}

impl Asked<'_> {
    fn text(&self, k: &str) -> &str {
        self.args[k].as_str().unwrap_or_default()
    }

    fn page_of(&self, rows: impl IntoIterator<Item = Value>) -> Vec<Value> {
        rows.into_iter().skip(self.skip).take(MOST + 1).collect()
    }
}

pub fn look(app: &App, name: &str, args: &Value, today: &str) -> Rpc {
    let c = app.db()?;
    let text = |k: &str, or: &'static str| args[k].as_str().unwrap_or(or);
    let asked = Asked { args, class: class_if(&c, args)?, student: said(&args["student"]), from: text("from", "0000-00-00"), to: text("to", "9999-99-99"), skip: args["skip"].as_u64().unwrap_or(0) as usize };
    match name {
        CLASSES => classes(&c, &asked, today),
        STUDENTS => {
            let sql = format!("SELECT s.id, s.name, s.class_id, c.name FROM students s JOIN classes c ON c.id = s.class_id WHERE (?1 IS NULL OR s.class_id = ?1) AND {IS_STUDENT} ORDER BY c.name, s.name, s.id LIMIT ?3 OFFSET ?4");
            let rows = db::all(&c, &sql, (asked.class, &asked.student, MOST as i64 + 1, asked.skip as i64), |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "class_id": r.get::<_, i64>(2)?, "class": r.get::<_, String>(3)? })))?;
            let (summary, answer) = page("students", rows);
            done(summary, answer)
        }
        ATTENDANCE => attendance(&c, &asked),
        EXAMS => exams(&c, &asked),
        REPORTS if !args["report"].is_null() => report(app, &c, &asked, today),
        REPORTS => {
            let student = student_name(&c, asked.class, &asked.student)?;
            let find = json!({ "class_id": asked.class, "status": args["status"], "student": student, "from": args["from"], "to": args["to"], "offset": asked.skip });
            let mut found = reports::list(&c, &find, MOST)?;
            found["writer"] = db::setting(&c, "writer")?;
            done(format!("{}{} reports.", found["rows"].as_array().map_or(0, Vec::len), if found["more"] == true { "+" } else { "" }), found)
        }
        IMPORTS => done("The last tables that were put in.", import::list(&c)?),
        _ => period(&c, &asked, today),
    }
}

fn classes(c: &Connection, asked: &Asked, today: &str) -> Rpc {
    let days: HashMap<i64, Value> = store::today(c, today)?.into_iter().filter_map(|d| Some((d["class_id"].as_i64()?, d))).collect();
    let mut rows = asked.page_of(store::classes(c)?);
    for row in &mut rows {
        let id = row["id"].as_i64().unwrap_or(0);
        let day = days.get(&id).unwrap_or(&Value::Null);
        row["today"] = json!({ "present": day["present"], "early": day["early"], "absent": day["absent"], "blank": day["blank"] });
        let holds = store::count_class(c, id)?;
        for (k, n) in [("attendance_records", "marks"), ("exams", "exams"), ("reports", "reports"), ("finished_reports", "done")] {
            row[k] = holds[n].clone();
        }
    }
    let (summary, answer) = page("classes", rows);
    done(summary, answer)
}

fn attendance(c: &Connection, asked: &Asked) -> Rpc {
    let Asked { class, student, from, to, .. } = asked;
    if asked.text("state") == "none" {
        let (Some(class), false) = (class, asked.args["from"].is_null()) else { return Err(tell("`state: none` needs `class`, and the day in `from`")) };
        let is = |id: i64, name: &str| student.is_empty() || id.to_string() == *student || name.to_lowercase().contains(&student.to_lowercase());
        let blank = store::day_marks(c, *class, from)?.into_iter().filter(|(id, name, state, _)| state.is_empty() && is(*id, name));
        let (summary, answer) = page("students", asked.page_of(blank.map(|(id, name, ..)| json!({ "student_id": id, "student": name, "day": from, "state": null }))));
        return done(summary, answer);
    }
    let tables = format!("FROM students s JOIN classes c ON c.id = s.class_id JOIN marks m ON m.student_id = s.id
        WHERE (?1 IS NULL OR s.class_id = ?1) AND {IS_STUDENT} AND m.day BETWEEN ?3 AND ?4");
    let sql = format!("SELECT s.id, s.name, c.name, SUM(m.state = 'present'), SUM(m.tag = 'late'), SUM(m.tag = 'makeup'), SUM(m.state = 'early'), SUM(m.state = 'absent') {tables} GROUP BY s.id ORDER BY c.name, s.name, s.id LIMIT ?5");
    let mut totals = db::all(c, &sql, (class, student, from, to, MOST as i64 + 1), |r| {
        Ok(json!({ "student_id": r.get::<_, i64>(0)?, "student": r.get::<_, String>(1)?, "class": r.get::<_, String>(2)?, "present": r.get::<_, i64>(3)?,
            "late": r.get::<_, i64>(4)?, "makeup": r.get::<_, i64>(5)?, "early": r.get::<_, i64>(6)?, "absent": r.get::<_, i64>(7)? }))
    })?;
    let sql = format!("SELECT s.id, s.name, c.name, m.day, m.state, m.tag {tables} AND (?5 = '' OR m.tag = ?5 OR m.state = ?5) ORDER BY m.day DESC, c.name, s.name, s.id LIMIT ?6 OFFSET ?7");
    let rows = db::all(c, &sql, (class, student, from, to, asked.text("state"), MOST as i64 + 1, asked.skip as i64), |r| {
        let word = store::word(&r.get::<_, String>(4)?, &r.get::<_, String>(5)?);
        Ok(json!({ "student_id": r.get::<_, i64>(0)?, "student": r.get::<_, String>(1)?, "class": r.get::<_, String>(2)?, "day": r.get::<_, String>(3)?, "state": word }))
    })?;
    let (summary, mut answer) = page("records", rows);
    answer["more_totals"] = json!(totals.len() > MOST);
    totals.truncate(MOST);
    answer["totals"] = json!(totals);
    done(summary, answer)
}

fn alone(args: &Value, key: &str, with: &[&str]) -> Out<()> {
    match args.as_object().into_iter().flatten().find(|(k, v)| !v.is_null() && *k != key && !with.contains(&k.as_str())) {
        Some((k, _)) => Err(tell(format!("`{key}` opens one, so it does not go with `{k}`."))),
        None => Ok(()),
    }
}

fn exams(c: &Connection, asked: &Asked) -> Rpc {
    if let Some(id) = asked.args["exam"].as_i64() {
        alone(asked.args, "exam", &[])?;
        let exam = store::exam(c, id)?;
        return done(format!("The exam {}.", exam["name"]), exam);
    }
    let all = store::exams(c, asked.class, asked.text("kind"))?.into_iter().filter(|e| e["day"].as_str().is_some_and(|d| asked.from <= d && d <= asked.to));
    let (summary, answer) = page("exams", asked.page_of(all));
    done(summary, answer)
}

/// A report is searched by name, so an id becomes one first.
fn student_name(c: &Connection, class: Option<i64>, asked: &str) -> Out<String> {
    let by_id = asked.parse::<i64>().is_ok().then(|| student_of(c, class, &json!(asked)));
    Ok(by_id.transpose()?.map_or(asked.to_string(), |(_, name)| name))
}

fn report(app: &App, c: &Connection, asked: &Asked, today: &str) -> Rpc {
    let args = asked.args;
    alone(args, "report", &["student"])?;
    let id = args["report"].as_i64().unwrap_or(0);
    let mut opened = reports::open(c, id)?;
    if args["student"].is_null() {
        let of: HashMap<i64, Value> = rows_of(&opened["material"], "students").into_iter().filter_map(|s| Some((s["row"].as_i64()?, s))).collect();
        for kid in opened["form"]["students"].as_array_mut().into_iter().flatten() {
            let numbers = kid["row"].as_i64().and_then(|row| of.get(&row));
            kid["attendance"] = numbers.map_or(Value::Null, |s| s["marks"].clone());
            kid["took"] = numbers.map_or(Value::Null, |s| s["took"].clone());
        }
        let result = json!({ "report": opened["form"], "exams_in_period": opened["material"]["exams"], "not_in_report": opened["missing"], "on_screen": on_screen(app) });
        return done(format!("The report {}.", opened["form"]["name"]), result);
    }
    let kids = rows_of(&opened["form"].take(), "students").into_iter().filter_map(|k| Some((k["row"].as_i64()?, k["student_id"].as_i64(), k["name"].as_str()?.to_string())));
    // Ids of students and lines differ, so an id is turned into a line here.
    let kids: Vec<(i64, Option<i64>, String)> = kids.collect();
    let (student, _) = pick("student", &args["student"], kids.iter().map(|(row, id, name)| (id.unwrap_or(-row), name.clone(), String::new())).collect())?;
    let row = kids.iter().find(|(row, id, _)| id.unwrap_or(-row) == student).map_or(0, |k| k.0);
    let paper = reports::paper_at(c, id, row, today)?;
    done(format!("The page of {}.", paper["student"]), paper)
}

// ---------- a period ----------

fn period(c: &Connection, asked: &Asked, today: &str) -> Rpc {
    let args = asked.args;
    let (class, class_name) = class_of(c, &args["class"])?;
    let end = args["end"].as_str().unwrap_or(today);
    let (first, _) = reports::this_month(end);
    let start = args["start"].as_str().unwrap_or(&first);
    let facts = Facts::load(c, class, start, end)?;
    let all: Vec<i64> = facts.exams.iter().map(|e| e.id).collect();
    if !args["student"].is_null() {
        let (student, name) = student_of(c, Some(class), &args["student"])?;
        let mut form = reports::new_form(c, class, start, end)?;
        (form.with_marks, form.with_scores, form.exams) = (true, true, all);
        return done(format!("The page {name} would get. Nothing was saved."), reports::paper_of(c, &form.json(), student, today)?);
    }
    let kid = |(id, name): &(i64, String)| {
        let scores: Vec<Value> = facts.taken(*id, &all).map(|(e, score, comment)| json!({ "exam_id": e.id, "score": score.map(|s| num(s, 10)), "comment": comment })).collect();
        json!({ "student_id": id, "student": name, "attendance": facts.tally(*id).json(), "scores": scores })
    };
    let exam = |e: &reports::Exam| json!({ "id": e.id, "day": e.day, "name": e.name, "kind": e.kind, "graded": e.graded, "unit": e.unit, "full": e.full, "took": e.took, "average": e.average.map(|a| num(a, 100)) });
    done(format!("{class_name}, {start} to {end}."), json!({ "class_id": class, "class": class_name, "start": start, "end": end,
        "exams": facts.exams.iter().map(exam).collect::<Vec<_>>(), "students": facts.kids.iter().map(kid).collect::<Vec<_>>() }))
}

