//! What the tools that change something do. The card and the work are one plan, made again when it runs: when what it would touch is
//! no longer what the card showed, nothing happens.
use crate::answers::{class_if, class_of, done, on_screen, rows_of, said, student_of};
use crate::app::App;
use crate::reports::{self, Facts, Form};
use crate::rpc::{Fault, Out, Rpc, USER_ERROR};
use crate::store::{self, clean, num, tenths};
use crate::text::Texts;
use crate::tools::{EDIT_ATTENDANCE, EDIT_CLASS, EDIT_EXAM, EDIT_REPORT, EDIT_STUDENT, IMPORT, SAMPLE, tell};
use crate::{db, drafts, files, import, sample};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Things named on a card.
const NAMED: usize = 5;
/// The app gives up on a call after two minutes.
const DRAFTING: Duration = Duration::from_secs(100);

/// The students that rows of a call name, each once.
fn named(c: &Connection, class: i64, rows: Vec<Value>) -> Out<Vec<(i64, String, Value)>> {
    let mut seen = HashSet::new();
    let mut found = vec![];
    for row in rows {
        let (id, name) = student_of(c, Some(class), if row.is_object() { &row["student"] } else { &row })?;
        if !seen.insert(id) {
            return Err(tell(format!("{name} is in the call twice. Nothing was done.")));
        }
        found.push((id, name, row));
    }
    Ok(found)
}

fn past_day<'a>(args: &'a Value, today: &str) -> Out<&'a str> {
    let day = args["day"].as_str().unwrap_or_default();
    if day > today { Err(tell(format!("{day} is after today ({today}). Nothing was done."))) } else { Ok(day) }
}

fn mark_in(row: &Value) -> Out<(&'static str, &'static str)> {
    store::unword(row["state"].as_str().unwrap_or_default()).ok_or_else(|| tell("`state` is no kind of attendance"))
}

fn id_in(args: &Value, k: &str) -> i64 {
    args[k].as_i64().unwrap_or(0)
}

// ---------- importing ----------

fn table(args: &Value) -> Out<&str> {
    args["text"].as_str().filter(|t| !t.trim().is_empty()).ok_or_else(|| tell("`text` must hold the table"))
}

fn class_word(c: &Connection, args: &Value) -> Out<Option<String>> {
    let asked = said(&args["class"]);
    let by_id = asked.parse().ok().map(|id| store::class_name(c, id)).transpose()?.flatten();
    Ok(by_id.or(Some(asked)).filter(|n| !n.is_empty()))
}

fn stopped(texts: &Texts, seen: &Value) -> Option<String> {
    let open = seen["decide"].as_array().is_some_and(|d| !d.is_empty());
    let Some(key) = seen["stop"]["key"].as_str() else {
        return open.then(|| "the user has to say what `decide` asks".to_string());
    };
    // The screen's text for a count is a plural form, which only the screen can write out.
    let n = &seen["stop"]["n"];
    Some(match key {
        "import.stop.signs" => format!("the meaning of {n} signs is not clear"),
        "import.stop.over" => format!("{n} scores are higher than the highest score possible"),
        "import.stop.exam_day" => format!("{n} exams have no day"),
        _ => texts.t("en", key, &[]),
    })
}

fn read_table(app: &Arc<App>, args: &Value, save: bool) -> Rpc {
    let text = table(args)?;
    let class = class_word(&app.db()?, args)?;
    let seen = import::from_text(app, text, class.as_deref(), false, true, &args["settle"])?;
    if let Some(why) = stopped(&app.env().texts, &seen) {
        return done(format!("Nothing was saved: {why}."), seen);
    }
    if !save {
        return done("This is what would be saved. Nothing was saved yet.", seen);
    }
    let changed = seen["counts"]["changed"].as_i64().unwrap_or(0);
    if changed > 0 {
        return done(format!("Nothing was saved: {changed} records that are there already would change. The user can write over them in the app: `replace` with the same text shows a card there."), seen);
    }
    saved(import::from_text(app, text, class.as_deref(), true, false, &args["settle"])?)
}

fn saved(out: Value) -> Rpc {
    let said = if out["saved"] == true { "The table was saved." } else { "Nothing was saved: the records changed meanwhile. Read the table again." };
    done(said, out)
}

// ---------- changing ----------

pub type InTx = dyn FnOnce(&Connection) -> Rpc;
pub type OnItsOwn = dyn FnOnce(&Arc<App>) -> Rpc;

pub enum Work {
    /// In the transaction the plan was made in.
    Within(Box<InTx>),
    /// With its own transactions, because it takes long or opens the file itself.
    Alone(Box<OnItsOwn>),
}

pub struct Plan {
    pub rows: Vec<(String, String)>,
    /// Changes when what the work would touch changes.
    pub stamp: String,
    pub work: Work,
}

/// Actions whose work is `Alone`.
pub fn is_alone(tool: &str, action: &str) -> bool {
    matches!((tool, action), (IMPORT, "check" | "save" | "replace") | (EDIT_REPORT, "draft_comments"))
}

fn alone(work: impl FnOnce(&Arc<App>) -> Rpc + 'static) -> Plan {
    Plan { rows: vec![], stamp: String::new(), work: Work::Alone(Box::new(work)) }
}

fn stamp(of: &impl Hash) -> String {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    format!("{:x}", h.finish())
}

fn quiet(work: impl FnOnce(&Connection) -> Rpc + 'static) -> Plan {
    Plan { rows: vec![], stamp: String::new(), work: Work::Within(Box::new(work)) }
}

fn within(rows: Vec<(String, String)>, stamp: String, work: impl FnOnce(&Connection) -> Rpc + 'static) -> Plan {
    Plan { rows, stamp, work: Work::Within(Box::new(work)) }
}

/// What an action would do now. The card is in `lang`, the language the person reads.
pub fn plan(app: &Arc<App>, c: &Connection, (tool, action): (&str, &str), args: &Value, lang: &str, now: i64) -> Out<Plan> {
    let e = app.env();
    let today = store::day_of(now);
    let say = |key: &str, vars: &[(&str, String)]| e.texts.t(lang, key, vars);
    let row = |key: &str, value: &dyn std::fmt::Display| (say(&format!("card.{key}"), &[]), value.to_string());
    let some = |lines: Vec<String>| {
        let left = lines.len().saturating_sub(NAMED);
        let mut lines: Vec<String> = lines.into_iter().take(NAMED).collect();
        if left > 0 {
            lines.push(say("card.more", &[("n", left.to_string())]));
        }
        lines.join("\n")
    };
    let from_to = |name: &str, from: String, to: String| say("card.from_to", &[("name", name.to_string()), ("from", from), ("to", to)]);
    let name = args["name"].as_str().unwrap_or_default().to_string();
    let names: Vec<String> = rows_of(args, "names").iter().map(said).collect();
    Ok(match (tool, action) {
        (EDIT_CLASS, "add") => quiet(move |c| {
            let id = store::add_class(c, &name)?;
            done("The class was made. It has no students yet.", json!({ "class_id": id }))
        }),
        (EDIT_STUDENT, "add") => {
            let (class, class_name) = class_of(c, &args["class"])?;
            quiet(move |c| {
                let (added, skipped) = store::add_students(c, class, &names)?;
                done(format!("{added} students added to {class_name}. {} were there already.", skipped.len()), json!({ "class_id": class, "added": added, "skipped": skipped }))
            })
        }
        (EDIT_CLASS, "rename") => {
            let (class, was) = class_of(c, &args["class"])?;
            quiet(move |c| {
                store::rename_class(c, class, &name)?;
                done("The class was renamed.", json!({ "class_id": class, "before": was }))
            })
        }
        (EDIT_STUDENT, "rename") => {
            let (student, was) = student_of(c, class_if(c, args)?, &args["student"])?;
            quiet(move |c| {
                store::rename_student(c, student, &name)?;
                done("The student was renamed.", json!({ "student_id": student, "before": was }))
            })
        }
        (EDIT_ATTENDANCE, "mark") => {
            let (class, _) = class_of(c, &args["class"])?;
            let day = past_day(args, &today)?.to_string();
            let given = named(c, class, rows_of(args, "marks"))?;
            let rest = if args["rest"].is_null() { None } else { Some(mark_in(&json!({ "state": args["rest"] }))?) };
            if given.is_empty() && rest.is_none() {
                return Err(tell("`mark` needs `marks`, `rest` or both"));
            }
            let mut wanted: HashMap<i64, (&str, &str)> = HashMap::new();
            for (id, _, row) in &given {
                wanted.insert(*id, mark_in(row)?);
            }
            let (mut puts, mut kept) = (vec![], vec![]);
            for (id, name, state, tag) in store::day_marks(c, class, &day)? {
                match (wanted.get(&id).copied(), rest) {
                    (Some(to), _) if !state.is_empty() && to != (&state, &tag) => kept.push(json!({ "student_id": id, "student": name, "state": store::word(&state, &tag) })),
                    (Some(to), _) if state.is_empty() => puts.push((id, to)),
                    (None, Some(to)) if state.is_empty() => puts.push((id, to)),
                    _ => {}
                }
            }
            quiet(move |c| {
                for (id, (state, tag)) in &puts {
                    store::put_mark(c, *id, &day, state, tag)?;
                }
                if !puts.is_empty() {
                    db::bump(c)?;
                }
                let more = if kept.is_empty() { String::new() } else { format!(" {} students have another record that day, left as it is: use `change` for them.", kept.len()) };
                done(format!("{} students marked on {day}.{more}", puts.len()), json!({ "day": day, "marked": puts.len(), "left": kept }))
            })
        }
        (EDIT_EXAM, "add" | "update") => save_exam(c, args, &today)?,
        (EDIT_REPORT, "add" | "update") => save_report(c, args, now)?,
        (EDIT_REPORT, "draft_comments") => {
            let report = id_in(args, "report");
            if reports::load(c, report)?.done_at.is_some() {
                return Err(Fault(USER_ERROR, "error.done".into()));
            }
            alone(move |app| draft_comments(app, report))
        }
        (SAMPLE, "load") => quiet(move |c| {
            let added = sample::load(c, &e.texts, &e.lang, now)?;
            done(if added { "Two made-up classes were added." } else { "The made-up classes are there already." }, json!({ "added": added }))
        }),
        (IMPORT, "check" | "save") => {
            let (args, save) = (args.clone(), action == "save");
            alone(move |app| read_table(app, &args, save))
        }
        (IMPORT, "undo") => {
            let sql = "SELECT id, name, counts FROM imports WHERE ?1 = 0 OR id = ?1 ORDER BY id DESC LIMIT 1";
            let found: Option<(i64, String, String)> = db::one(c, sql, [id_in(args, "import")], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            let (id, file, counts) = found.ok_or_else(|| tell("There is no imported table to take back."))?;
            let counts: Value = serde_json::from_str(&counts).unwrap_or_default();
            let n = |k: &str| counts[k].as_i64().unwrap_or(0);
            let mut rows = vec![row("file", &file)];
            rows.extend([("people", "students"), ("marks", "marks"), ("exams", "exams"), ("scores", "scores")].into_iter().filter(|(_, k)| n(k) > 0).map(|(label, k)| row(label, &n(k))));
            within(rows, stamp(&(id, file)), move |c| {
                let undone = import::undo(c, id)?;
                done(format!("The table was taken back. {} records were changed after it and stay.", undone["kept"].as_i64().unwrap_or(0)), undone)
            })
        }
        (IMPORT, "replace") => {
            let (text, settle) = (table(args)?.to_string(), args["settle"].clone());
            let class = class_word(c, args)?;
            let seen = import::from_text(app, &text, class.as_deref(), false, true, &settle)?;
            if let Some(why) = stopped(&e.texts, &seen) {
                return Err(tell(format!("Nothing was saved: {why}. To settle: {}", seen["decide"])));
            }
            let n = |k: &str| seen["counts"][k].as_i64().unwrap_or(0);
            let mut rows: Vec<_> = class.iter().map(|class| row("class", class)).collect();
            rows.extend([row("new", &n("new")), row("changed", &n("changed"))]);
            let stamp = stamp(&(&text, &class, settle.to_string(), seen["counts"].to_string()));
            Plan { rows, stamp, work: Work::Alone(Box::new(move |app| saved(import::from_text(app, &text, class.as_deref(), true, true, &settle)?))) }
        }
        (EDIT_ATTENDANCE, "change" | "clear") => {
            let (class, class_name) = class_of(c, &args["class"])?;
            let day = past_day(args, &today)?.to_string();
            let clear = action == "clear";
            let mut puts: Vec<(i64, String, String, (&str, &str))> = vec![];
            for (id, name, row) in named(c, class, rows_of(args, if clear { "names" } else { "marks" }))? {
                let to = if clear { ("", "") } else { mark_in(&row)? };
                let (state, tag) = store::mark_of(c, id, &day)?;
                if (state.as_str(), tag.as_str()) != to {
                    puts.push((id, name, store::word(&state, &tag).to_string(), to));
                }
            }
            if puts.is_empty() {
                return Err(tell("Nothing would change: the records say this already."));
            }
            let state = |word: &str| say(&format!("mark.{word}"), &[]);
            let lines = puts.iter().map(|(_, name, from, (s, t))| from_to(name, state(from), state(store::word(s, t)))).collect();
            let rows = vec![row("class", &class_name), row("day", &day), row("count", &puts.len()), row("change", &some(lines))];
            within(rows, stamp(&(class_name, &day, &puts)), move |c| {
                for (id, _, _, (state, tag)) in &puts {
                    store::put_mark(c, *id, &day, state, tag)?;
                }
                db::bump(c)?;
                let before: Vec<Value> = puts.iter().map(|(id, name, was, _)| json!({ "student_id": id, "student": name, "state": was })).collect();
                done(format!("{} records changed.", puts.len()), json!({ "changed": puts.len(), "before": before }))
            })
        }
        (EDIT_EXAM, "change_scores") => {
            let mut exam = store::exam(c, id_in(args, "exam"))?;
            let shown = |kid: &Value| match &kid["score"] {
                Value::Null => say("mark.none", &[]),
                score => score.to_string(),
            };
            let (mut lines, mut before) = (vec![], vec![]);
            for (id, name, row) in named(c, exam["class_id"].as_i64().unwrap_or(0), rows_of(args, "scores"))? {
                let Some(kid) = exam["students"].as_array_mut().into_iter().flatten().find(|k| k["student_id"] == id) else { continue };
                let was = kid.clone();
                if row["remove"] == true {
                    (kid["on"], kid["score"], kid["comment"]) = (json!(false), Value::Null, json!(""));
                } else {
                    put_score(kid, &row);
                }
                if *kid != was {
                    before.push(json!({ "student_id": id, "student": name, "score": was["score"], "comment": was["comment"] }));
                    if was["score"] != kid["score"] || row["remove"] == true {
                        lines.push(from_to(&name, shown(&was), shown(kid)));
                    } else {
                        lines.push(from_to(&name, clip(&was["comment"]), clip(&kid["comment"])));
                    }
                }
            }
            let count = before.len();
            if count == 0 {
                return Err(tell("Nothing would change: the scores say this already."));
            }
            let rows = vec![row("exam", &said(&exam["name"])), row("class", &said(&exam["class"])), row("day", &said(&exam["day"])), row("count", &count), row("change", &some(lines))];
            within(rows, stamp(&exam.to_string()), move |c| {
                let saved = store::save_exam(c, &exam, false)?;
                done(format!("{count} scores changed."), json!({ "exam": saved["id"], "changed": count, "before": before }))
            })
        }
        (EDIT_REPORT, "finish") => {
            let opened = reports::open(c, id_in(args, "report"))?;
            let form = &opened["form"];
            if !form["done_at"].is_null() {
                return Err(tell("This report is finished already."));
            }
            let left = reports::left(c, form["id"].as_i64().unwrap_or(0))?;
            let rows = vec![row("report", &said(&form["name"])), row("class", &said(&form["class"])), row("period", &period(form)), row("people", &left.people),
                row("blank_opinions", &left.blank), row("unread", &left.unread)];
            let (form, buttons) = (form.clone(), on_screen(app));
            within(rows, stamp(&opened.to_string()), move |c| {
                let saved = reports::save(c, &form, true, false, now)?;
                done("The report is finished. `reopen` makes it a draft again, for a minute.", json!({ "report": saved["id"], "on_screen": buttons }))
            })
        }
        (EDIT_REPORT, "reopen") => {
            let id = id_in(args, "report");
            if reports::load(c, id)?.done_at.is_none() {
                return Err(tell("This report is a draft already."));
            }
            quiet(move |c| {
                reports::reopen(c, id, now)?;
                done("The report is a draft again.", json!({ "report": id }))
            })
        }
        (EDIT_REPORT, "delete") => {
            let form = reports::load(c, id_in(args, "report"))?;
            if form.done_at.is_some() {
                return Err(tell("A finished report cannot be removed. It goes only with its whole class."));
            }
            let (id, form) = (form.id.unwrap_or(0), form.json());
            let rows = vec![row("report", &said(&form["name"])), row("class", &said(&form["class"])), row("period", &period(&form)),
                row("people", &rows_of(&form, "students").iter().filter(|k| k["on"] == true).count())];
            within(rows, stamp(&form.to_string()), move |c| {
                reports::delete(c, id)?;
                done("The draft was removed.", json!({ "report": id }))
            })
        }
        (EDIT_EXAM, "delete") => {
            let exam = store::exam(c, id_in(args, "exam"))?;
            let id = exam["id"].as_i64().unwrap_or(0);
            let took = rows_of(&exam, "students").iter().filter(|k| k["on"] == true).count();
            let rows = vec![row("exam", &said(&exam["name"])), row("class", &said(&exam["class"])), row("day", &said(&exam["day"])), row("scores", &took)];
            within(rows, stamp(&exam.to_string()), move |c| {
                store::delete_exam(c, id)?;
                done("The exam and its scores were removed.", json!({ "exam": id }))
            })
        }
        (EDIT_STUDENT, "delete") => {
            let (id, name) = student_of(c, class_if(c, args)?, &args["student"])?;
            let class: String = db::one(c, "SELECT c.name FROM students s JOIN classes c ON c.id = s.class_id WHERE s.id = ?1", [id], |r| r.get(0))?.unwrap_or_default();
            let marks = db::count(c, "SELECT COUNT(*) FROM marks WHERE student_id = ?1", [id])?;
            let scores = db::count(c, "SELECT COUNT(*) FROM scores WHERE student_id = ?1", [id])?;
            let rows = vec![row("student", &name), row("class", &class), row("marks", &marks), row("scores", &scores)];
            within(rows, stamp(&(id, name, class, marks, scores)), move |c| {
                store::delete_student(c, id)?;
                done("The student was removed. Finished reports stay.", json!({ "student_id": id }))
            })
        }
        (EDIT_CLASS, "delete") => {
            let (id, name) = class_of(c, &args["class"])?;
            let n = store::count_class(c, id)?;
            let rows = vec![row("class", &name), row("people", &n["students"]), row("marks", &n["marks"]), row("exams", &n["exams"]), row("reports", &n["reports"]), row("done", &n["done"])];
            within(rows, stamp(&(id, name, n.to_string())), move |c| {
                store::delete_class(c, id)?;
                done("The class and everything in it was removed.", json!({ "class_id": id }))
            })
        }
        _ => {
            let classes: Vec<(i64, String)> = db::all(c, "SELECT id, name FROM classes WHERE sample = 1 ORDER BY name", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
            if classes.is_empty() {
                return Err(tell("There are no made-up classes to remove."));
            }
            let extra = sample::extra(c)?;
            let rows = vec![row("class", &some(classes.iter().map(|(_, name)| name.clone()).collect())), row("extra", &extra)];
            within(rows, stamp(&(classes, extra)), |c| {
                sample::clear(c)?;
                done("The made-up classes were removed.", json!({}))
            })
        }
    })
}

fn clip(v: &Value) -> String {
    let text = clean(v.as_str().unwrap_or_default(), 30);
    if text.is_empty() { "-".into() } else { text }
}

fn period(form: &Value) -> String {
    format!("{} ~ {}", said(&form["start"]), said(&form["end"]))
}

/// Puts what a row of `scores` gives into the line of a student in an exam form.
fn put_score(kid: &mut Value, row: &Value) {
    if let Some(t) = tenths(&row["score"]) {
        kid["score"] = num(t, 10);
    } else if !row["score"].is_null() {
        kid["score"] = Value::Null;
    }
    if row["comment"].is_string() {
        kid["comment"] = json!(store::prose(row["comment"].as_str().unwrap_or_default(), store::NOTE_TOP));
    }
    kid["on"] = json!(true);
}

fn save_exam(c: &Connection, args: &Value, today: &str) -> Out<Plan> {
    let fresh = args["exam"].is_null();
    let mut exam = if fresh {
        store::new_exam(c, Some(class_of(c, &args["class"])?.0), today)?
    } else {
        store::exam(c, id_in(args, "exam"))?
    };
    let class = exam["class_id"].as_i64().unwrap_or(0);
    if fresh {
        exam["day"] = Value::Null;
        for kid in exam["students"].as_array_mut().into_iter().flatten() {
            kid["on"] = json!(false);
        }
    }
    let scored = rows_of(&exam, "students").iter().filter(|k| !k["score"].is_null()).count();
    if args["graded"] == false && scored > 0 {
        return Err(tell(format!("{scored} scores would be lost. Nothing was changed.")));
    }
    for k in ["name", "day", "kind", "graded", "unit", "full", "items", "scope", "note", "hidden"] {
        if !args[k].is_null() {
            exam[k] = args[k].clone();
        }
    }
    let mut over = vec![];
    let mut put = 0;
    for (id, name, row) in named(c, class, rows_of(args, "scores"))? {
        let Some(kid) = exam["students"].as_array_mut().into_iter().flatten().find(|k| k["student_id"] == id) else { continue };
        let was = kid.clone();
        put_score(kid, &row);
        let same = |k: &str| was[k] == kid[k] || was[k].is_null() || was[k] == "";
        if !same("score") || !same("comment") || row["remove"] == true {
            over.push(name);
        }
        put += 1;
    }
    if !over.is_empty() {
        return Err(tell(format!("These students have another score or comment already: {}. Nothing was saved. Use `change_scores` for them.", over.join(", "))));
    }
    Ok(quiet(move |c| {
        let saved = store::save_exam(c, &exam, false)?;
        done(format!("The exam was saved with {put} rows of scores."), json!({ "exam": saved["id"], "saved": put }))
    }))
}

fn save_report(c: &Connection, args: &Value, now: i64) -> Out<Plan> {
    let today = store::day_of(now);
    let fresh = args["report"].is_null();
    let mut f: Form = if fresh {
        let (start, end) = reports::this_month(&today);
        let mut f = reports::new_form(c, class_of(c, &args["class"])?.0, &start, &end)?;
        (f.with_marks, f.with_scores) = (true, true);
        f
    } else {
        reports::load(c, id_in(args, "report"))?
    };
    if f.done_at.is_some() {
        return Err(Fault(USER_ERROR, "error.done".into()));
    }
    let text = |k: &str| args[k].as_str().map(String::from);
    let flag = |k: &str, was: bool| args[k].as_bool().unwrap_or(was);
    let had_scores = f.with_scores && !fresh;
    let was = (f.start.clone(), f.end.clone());
    f.name = text("name").unwrap_or(f.name);
    f.writer = text("writer").unwrap_or(f.writer);
    f.start = text("start").unwrap_or(f.start);
    f.end = text("end").unwrap_or(f.end);
    f.with_marks = flag("with_attendance", f.with_marks);
    f.with_scores = flag("with_scores", f.with_scores);
    f.with_average = flag("with_average", f.with_average);

    let facts = Facts::load(c, f.class_id, &f.start, &f.end)?;
    if let Some(ids) = args["exams"].as_array() {
        f.exams = ids.iter().filter_map(Value::as_i64).collect();
        if let Some(id) = f.exams.iter().find(|id| !facts.exams.iter().any(|e| e.id == **id)) {
            return Err(tell(format!("Exam {id} is not one of this class in the period, or is for the school only. Nothing was saved.")));
        }
    } else if (f.with_scores && !had_scores) || was != (f.start.clone(), f.end.clone()) {
        f.exams = facts.exams.iter().map(|e| e.id).collect();
    }

    let replace = args["replace_text"] == true;
    let (mut before, mut kept) = (vec![], vec![]);
    if let Some(summary) = text("summary").filter(|s| *s != f.opinion) {
        if !f.opinion.is_empty() {
            before.push(json!({ "summary": f.opinion }));
            if !replace {
                kept.push("the summary".to_string());
            }
        }
        f.opinion = summary;
    }
    for (id, name, row) in named(c, f.class_id, rows_of(args, "students"))? {
        let at = f.kids.iter().position(|k| k.student == Some(id));
        let at = at.unwrap_or_else(|| {
            f.kids.extend(Form::read(&json!({ "students": [{ "student_id": id, "name": name, "on": true }] })).kids);
            f.kids.len() - 1
        });
        let comment = row["comment"].as_str().map(|s| store::prose(s, reports::OPINION_TOP));
        let doubt = comment.as_ref().is_some_and(|s| drafts::doubtful(s, &drafts::sources(&f, &facts, id)));
        let kid = &mut f.kids[at];
        if let Some(ids) = row["files"].as_array() {
            kid.files = files::known(c, &ids.iter().map(|id| json!({ "id": id })).collect::<Vec<_>>())?;
            if kid.files.len() < ids.len() {
                return Err(tell(format!("One of the `files` of {name} is not kept here. Nothing was saved. `files` holds ids of attachments that are in a report; a new one is attached on the screen.")));
            }
        }
        kid.on = row["include"].as_bool().unwrap_or(kid.on);
        if let Some(phrase) = row["phrase"].as_i64() {
            (kid.phrase, kid.touched) = (phrase, true);
        }
        let Some(comment) = comment.filter(|s| *s != kid.opinion) else { continue };
        if !kid.opinion.is_empty() {
            before.push(json!({ "student": name, "comment": kid.opinion }));
            if kid.draft.is_empty() && !replace {
                kept.push(name);
            }
        }
        kid.draft = if comment.is_empty() { String::new() } else { "ai".into() };
        (kid.opinion, kid.doubt) = (comment, doubt);
    }
    if !kept.is_empty() {
        return Err(tell(format!("The teacher wrote these already: {}. Nothing was saved. Show the user the words of now and of the change, and send `replace_text: true` when the user agrees.", kept.join(", "))));
    }
    let form = f.json();
    Ok(quiet(move |c| {
        let saved = reports::save(c, &form, false, false, now)?;
        let opened = reports::load(c, saved["id"].as_i64().unwrap_or(0))?;
        done("The draft was saved. The user finishes it after reading.", json!({ "report": saved["id"], "name": opened.name, "class": opened.class, "start": opened.start, "end": opened.end,
            "students": opened.kids.iter().filter(|k| k.on).count(), "exams": opened.exams, "before": before }))
    }))
}

/// Fills the empty comments of a saved draft, as many as fit in one call.
fn draft_comments(app: &Arc<App>, report: i64) -> Rpc {
    let form = reports::load(&app.db()?, report)?.json();
    let job = drafts::start(app, &form, None)?;
    let began = Instant::now();
    while job.poll()["finished"] != true && began.elapsed() < DRAFTING {
        std::thread::sleep(Duration::from_millis(100));
    }
    job.stop();
    let made = rows_of(&job.poll(), "items");
    let (mut written, mut plain) = (0, 0);
    app.write(|c| {
        // The person may have written, left a student out or finished the report while the model was at it.
        let sql = "UPDATE report_students SET opinion = ?3, phrase = CASE WHEN touched THEN phrase ELSE ?4 END, draft = ?5, doubt = ?6
            WHERE report_id = ?1 AND student_id = ?2 AND included = 1 AND opinion = '' AND (SELECT done_at FROM reports WHERE id = ?1) IS NULL";
        for x in &made {
            let n = c.execute(sql, (report, x["student_id"].as_i64(), x["opinion"].as_str(), x["phrase"].as_i64(), x["draft"].as_str(), x["doubt"] == true))?;
            written += n;
            plain += if x["draft"] == "numbers" { n } else { 0 };
        }
        if written > 0 {
            c.execute("UPDATE reports SET rev = rev + 1, saved_at = ?2 WHERE id = ?1", (report, store::now()))?;
            db::bump(c)?;
        }
        Ok(())
    })?;
    let left = job.total - made.len();
    let more = if plain > 0 { format!(" For {plain} of them the model gave nothing usable, so they only state the numbers.") } else { String::new() };
    done(format!("{written} comments written, {left} left.{more} The teacher has to read them before finishing."), json!({ "written": written, "only_numbers": plain, "left": left, "no_records": job.skipped }))
}

