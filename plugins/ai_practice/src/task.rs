//! Tasks: what is being written, what was handed in, how it was graded, and the time it may take.
use crate::app::Cx;
use crate::calc;
use crate::catalog::{self, Task};
use crate::db::{all, count, one};
use crate::jobs;
use crate::learn::{self, Info, here, set_unit};
use crate::rpc::{Out, Rpc, s, user};
use crate::{ai, files, made, practice};
use rusqlite::Row;
use serde_json::{Value, json};

pub const LETTERS: usize = 20_000;
/// The newest answer and the six before it.
const SHOWN: usize = 7;
const MOST_MINUTES: i64 = 600;

pub fn of(x: &Cx, course: &str, unit: &str) -> Out<Option<Task>> {
    match catalog::get(course) {
        Some(c) => Ok(c.unit(unit).filter(|u| u.kind == "task").map(|u| catalog::task(x, course, u))),
        None => made::task(x, course),
    }
}

/// The course and the unit of a call, which has to be a task that can be worked on.
fn task_unit(x: &Cx, a: &Value) -> Out<(Info, String, Task)> {
    let (info, unit) = here(x, a)?;
    let u = info.unit(&unit)?;
    if u.kind != "task" {
        return Err(user("error.bad_value"));
    }
    if !u.open {
        return Err(user("error.locked"));
    }
    let task = of(x, &info.key, &unit)?.ok_or_else(|| user("error.gone"))?;
    Ok((info, unit, task))
}

// ---------- the time ----------
#[derive(Default)]
struct Time {
    limit: Option<i64>,
    due: Option<String>,
    due_time: Option<String>,
    ends: Option<String>,
    started: Option<i64>,
}

impl Time {
    fn due_at(&self) -> Option<i64> {
        calc::due_at(self.due.as_deref()?, self.due_time.as_deref())
    }

    fn end(&self) -> Option<i64> {
        calc::end_at(self.limit, self.started, self.due_at())
    }

    fn ends(&self) -> &str {
        self.ends.as_deref().unwrap_or("graded")
    }

    /// What ended the time: `due` or `limit`. The last moment itself still counts.
    fn over(&self, now: i64) -> Option<&'static str> {
        if self.due_at().is_some_and(|d| now > d) { Some("due") } else { self.end().filter(|e| now > *e).map(|_| "limit") }
    }

    fn json(&self, now: i64) -> Value {
        let end = self.end().map(|e| calc::end_shown(e, self.limit.filter(|_| self.started.is_some()), now));
        json!({ "limit": self.limit, "due": self.due, "due_time": self.due_time, "ends": self.ends(), "started_at": self.started, "end_at": end, "over": self.over(now) })
    }
}

const TIME: &str = "limit_min, due, due_time, ends, started_at";

fn time_row(r: &Row<'_>) -> rusqlite::Result<Time> {
    Ok(Time { limit: r.get(0)?, due: r.get(1)?, due_time: r.get(2)?, ends: r.get(3)?, started: r.get(4)? })
}

fn time(x: &Cx, course: &str, unit: &str) -> Out<Time> {
    Ok(one(x.c, &format!("SELECT {TIME} FROM task_time WHERE course = ?1 AND unit = ?2"), (course, unit), time_row)?.unwrap_or_default())
}

/// The time of a task as a tool tells it.
pub fn time_of(x: &Cx, course: &str, unit: &str) -> Rpc {
    Ok(time(x, course, unit)?.json(x.now))
}

pub fn set_time(x: &Cx, a: &Value) -> Rpc {
    let (info, unit, _) = task_unit(x, a)?;
    let old = time(x, &info.key, &unit)?;
    let limit = a["limit"].as_i64();
    if !a["limit"].is_null() && limit.is_none_or(|m| !(1..=MOST_MINUTES).contains(&m)) {
        return Err(user("error.bad_value"));
    }
    let word = |k: &str| Some(s(a, k)).filter(|v| !v.is_empty());
    let ends = if s(a, "ends") == "sent" { "sent" } else { "graded" };
    let mut new = Time { limit, due: word("due"), due_time: word("due_time"), ends: Some(ends.into()), started: old.started };
    if new.due.is_none() {
        new.due_time = None;
    } else if new.due_at().is_none() {
        return Err(user("error.bad_value"));
    }
    if new.due_at().is_some_and(|d| d < x.now) {
        return Err(user("error.past_due"));
    }
    if new.limit != old.limit || new.over(x.now).is_some() {
        new.started = None;
    }
    x.c.execute(
        "INSERT OR REPLACE INTO task_time (course, unit, limit_min, due, due_time, ends, started_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        (&info.key, &unit, new.limit, &new.due, &new.due_time, ends, new.started),
    )?;
    Ok(json!({}))
}

pub fn start(x: &Cx, a: &Value) -> Rpc {
    let (info, unit, _) = task_unit(x, a)?;
    let t = time(x, &info.key, &unit)?;
    if t.limit.is_none() {
        return Err(user("error.bad_value"));
    }
    match t.over(x.now) {
        Some("due") => return Err(user("error.past_due")),
        None if t.started.is_some() => return Ok(json!({})),
        _ => {}
    }
    learn::join(x, &info.key)?;
    x.c.execute("UPDATE task_time SET started_at = ?3, closed_at = NULL WHERE course = ?1 AND unit = ?2", (&info.key, &unit, x.now))?;
    if last(x, &info.key, &unit)?.is_none() {
        set_unit(x, &info.key, &unit, "doing", None, false)?;
    }
    Ok(json!({}))
}

/// Tasks whose time has run out and that nobody has looked after yet.
fn over(x: &Cx) -> Out<Vec<(String, String, Time)>> {
    let sql = format!("SELECT {TIME}, course, unit FROM task_time WHERE closed_at IS NULL AND (due IS NOT NULL OR started_at IS NOT NULL)");
    let rows = all(x.c, &sql, [], |r| Ok((r.get(5)?, r.get(6)?, time_row(r)?)))?;
    Ok(rows.into_iter().filter(|(_, _, t): &(String, String, Time)| t.over(x.now).is_some()).collect())
}

pub fn any_over(x: &Cx) -> Out<bool> {
    Ok(!over(x)?.is_empty())
}

/// Hands in what was being written when the time ran out. With nothing written and nothing handed in, the task is not passed.
pub fn close_over(x: &Cx) -> Out<()> {
    for (course, unit, t) in over(x)? {
        x.c.execute("UPDATE task_time SET closed_at = ?3 WHERE course = ?1 AND unit = ?2", (&course, &unit, x.now))?;
        let Some(task) = of(x, &course, &unit)? else { continue };
        if learn::rows(x, &course)?.get(&unit).is_some_and(|r| r.status == "done") {
            continue;
        }
        let end = t.end().unwrap_or(x.now);
        let sent = last(x, &course, &unit)?;
        let draft: Option<(String, i64)> = one(x.c, "SELECT text, at FROM drafts WHERE course = ?1 AND unit = ?2", (&course, &unit), |r| Ok((r.get(0)?, r.get(1)?)))?;
        match draft.filter(|(text, at)| !text.trim().is_empty() && sent.as_ref().is_none_or(|s| s.at < *at)) {
            Some((text, _)) => {
                hand_in(x, &course, &unit, &task, Answer { kind: "text", text, at: end, auto: true, ..Answer::default() })?;
                x.app.host.notify("notice.auto", json!({ "title": task.title }));
            }
            None if sent.is_none_or(|s| t.started.is_some_and(|at| s.at < at)) => set_unit(x, &course, &unit, "failed", None, false)?,
            None => {}
        }
    }
    Ok(())
}

// ---------- what is being written ----------
pub fn draft(x: &Cx, course: &str, unit: &str) -> Out<(String, i64)> {
    Ok(one(x.c, "SELECT text, rev FROM drafts WHERE course = ?1 AND unit = ?2", (course, unit), |r| Ok((r.get(0)?, r.get(1)?)))?.unwrap_or_default())
}

pub fn put_draft(x: &Cx, course: &str, unit: &str, text: &str, rev: i64) -> Out<()> {
    x.c.execute("INSERT OR REPLACE INTO drafts (course, unit, text, rev, at) VALUES (?1, ?2, ?3, ?4, ?5)", (course, unit, text, rev, x.now))?;
    Ok(())
}

/// Saves only over what the writer has seen: `rev` is the number it was read with.
pub fn save_draft(x: &Cx, a: &Value) -> Rpc {
    let (info, unit) = here(x, a)?;
    let text = a["text"].as_str().unwrap_or_default();
    if text.chars().count() > LETTERS {
        return Err(user("error.too_long"));
    }
    let (kept, rev) = draft(x, &info.key, &unit)?;
    if a["force"] != true && a["rev"].as_i64().unwrap_or(0) != rev && kept != text {
        return Ok(json!({ "rev": rev, "clash": true, "text": kept }));
    }
    if kept != text {
        put_draft(x, &info.key, &unit, text, rev + 1)?;
        return Ok(json!({ "rev": rev + 1, "clash": false }));
    }
    Ok(json!({ "rev": rev, "clash": false }))
}

// ---------- what was handed in ----------
pub struct Sub {
    pub id: i64,
    pub course: String,
    pub unit: String,
    pub kind: String,
    pub text: String,
    pub file: Option<i64>,
    pub session: Option<i64>,
    pub at: i64,
    pub state: String,
    pub goals: Value,
    pub score: Option<i64>,
    pub comment: String,
    pub pass: Option<bool>,
    pub by: Option<String>,
    auto: bool,
    sample: bool,
}

const SUB: &str = "SELECT id, course, unit, kind, text, file, session, at, state, goals, score, comment, pass, by_who, auto, sample FROM subs";

fn sub_row(r: &Row<'_>) -> rusqlite::Result<Sub> {
    let goals: Option<String> = r.get(9)?;
    Ok(Sub {
        id: r.get(0)?,
        course: r.get(1)?,
        unit: r.get(2)?,
        kind: r.get(3)?,
        text: r.get(4)?,
        file: r.get(5)?,
        session: r.get(6)?,
        at: r.get(7)?,
        state: r.get(8)?,
        goals: goals.and_then(|g| serde_json::from_str(&g).ok()).unwrap_or(json!([])),
        score: r.get(10)?,
        comment: r.get(11)?,
        pass: r.get(12)?,
        by: r.get(13)?,
        auto: r.get(14)?,
        sample: r.get(15)?,
    })
}

fn key(id: i64) -> String {
    format!("sub:{id}")
}

pub fn get(x: &Cx, id: i64) -> Out<Sub> {
    one(x.c, &format!("{SUB} WHERE id = ?1"), [id], sub_row)?.ok_or_else(|| user("error.gone"))
}

fn last(x: &Cx, course: &str, unit: &str) -> Out<Option<Sub>> {
    Ok(one(x.c, &format!("{SUB} WHERE course = ?1 AND unit = ?2 ORDER BY id DESC LIMIT 1"), (course, unit), sub_row)?)
}

fn sub_json(x: &Cx, s: &Sub) -> Rpc {
    let job = jobs::of(x, &key(s.id))?;
    let busy = job.as_ref().is_some_and(|j| j.running());
    let file = match s.file {
        Some(id) => files::view(x, id)?,
        None => Value::Null,
    };
    Ok(json!({ "id": s.id, "kind": s.kind, "text": s.text, "file": file, "session": s.session, "at": s.at, "state": s.state, "score": s.score, "comment": s.comment, "pass": s.pass, "by": s.by,
        "auto": s.auto, "goals": s.goals, "error": job.is_some() && !busy, "busy": busy, "slow": busy && job.is_some_and(|j| j.slow), "sample": s.sample }))
}

fn subs(x: &Cx, course: &str, unit: &str, before: i64) -> Out<Vec<Value>> {
    let sql = format!("{SUB} WHERE course = ?1 AND unit = ?2 AND id < ?3 ORDER BY id DESC LIMIT {SHOWN}");
    all(x.c, &sql, (course, unit, before), sub_row)?.iter().map(|s| sub_json(x, s)).collect()
}

pub fn older(x: &Cx, a: &Value) -> Rpc {
    let (info, unit) = here(x, a)?;
    Ok(json!({ "subs": subs(x, &info.key, &unit, a["before"].as_i64().unwrap_or(i64::MAX))? }))
}

/// One of them with all there is, the words of a file too.
pub fn one_sub(x: &Cx, id: i64) -> Rpc {
    let sub = get(x, id)?;
    let mut v = sub_json(x, &sub)?;
    (v["course"], v["unit"]) = (json!(sub.course), json!(sub.unit));
    if let Some(file) = sub.file {
        v["file"]["text"] = json!(files::text(x, file)?);
    }
    Ok(v)
}

/// The tasks of the person's own courses, with the time they may take.
pub fn list(x: &Cx, _: &Value) -> Rpc {
    let mut rows = vec![];
    for course in learn::keys(x)? {
        let info = learn::info(x, &course)?;
        for u in info.units.iter().filter(|u| u.kind == "task" && info.enrolled_at.is_some()) {
            let task = of(x, &course, &u.key)?;
            let handed = count(x.c, "SELECT count(*) FROM subs WHERE course = ?1 AND unit = ?2", (&course, &u.key))?;
            rows.push(json!({ "course": course, "course_title": info.title, "unit": u.key, "title": task.as_ref().map_or(&u.title, |t| &t.title), "ready": task.is_some(), "open": u.open,
                "status": u.status, "score": u.score.map(calc::num), "time": time(x, &course, &u.key)?.json(x.now), "draft": !draft(x, &course, &u.key)?.0.trim().is_empty(), "handed_in": handed }));
        }
    }
    Ok(json!({ "rev": crate::db::rev(x.c)?, "now": x.now, "rows": rows }))
}

pub fn view(x: &Cx, info: &Info, unit: &str) -> Rpc {
    let course = &info.key;
    let Some(task) = of(x, course, unit)? else {
        return Ok(json!({ "task": null, "state": info.unit(unit)?.state.unwrap_or("failed"), "error": info.unit(unit)?.state == Some("failed") }));
    };
    let (text, rev) = draft(x, course, unit)?;
    let tries = all(
        x.c,
        "SELECT id, state, at, score FROM sessions WHERE course = ?1 AND unit = ?2 AND state IN ('scoring', 'done') ORDER BY id DESC LIMIT 20",
        (course, unit),
        |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "state": r.get::<_, String>(1)?, "at": r.get::<_, i64>(2)?, "score": r.get::<_, Option<i64>>(3)? })),
    )?;
    let open: Option<i64> = one(x.c, "SELECT id FROM sessions WHERE course = ?1 AND unit = ?2 AND state = 'live' ORDER BY id DESC LIMIT 1", (course, unit), |r| r.get(0))?;
    let total = count(x.c, "SELECT count(*) FROM subs WHERE course = ?1 AND unit = ?2", (course, unit))?;
    Ok(json!({ "task": task.json(), "time": time(x, course, unit)?.json(x.now), "draft": { "text": text, "rev": rev }, "tries": tries, "open_try": open,
        "subs": subs(x, course, unit, i64::MAX)?, "subs_total": total }))
}

/// The unit follows what was handed in: one pass finishes it, or handing in at all when the person chose so. Else the last answer counts.
pub fn settle(x: &Cx, course: &str, unit: &str) -> Out<()> {
    let Some(last) = last(x, course, unit)? else { return Ok(()) };
    let both = (course, unit);
    let passed = count(x.c, "SELECT count(*) FROM subs WHERE course = ?1 AND unit = ?2 AND (pass = 1 OR ends = 'sent')", both)? > 0;
    let score: Option<Option<f64>> = one(x.c, "SELECT CAST(score AS REAL) FROM subs WHERE course = ?1 AND unit = ?2 AND by_who IS NOT NULL ORDER BY id DESC LIMIT 1", both, |r| r.get(0))?;
    let own = count(x.c, "SELECT count(*) FROM subs WHERE course = ?1 AND unit = ?2 AND sample = 0", both)?;
    let status = if passed { "done" } else if last.state == "done" { "failed" } else { "wait" };
    set_unit(x, course, unit, status, score.flatten(), own == 0)
}

#[derive(Default)]
struct Answer<'a> {
    kind: &'a str,
    text: String,
    file: Option<i64>,
    session: Option<i64>,
    at: i64,
    auto: bool,
}

fn hand_in(x: &Cx, course: &str, unit: &str, task: &Task, answer: Answer) -> Out<i64> {
    // An earlier answer that is still being graded gives way to this one.
    for id in all(x.c, "SELECT id FROM subs WHERE course = ?1 AND unit = ?2 AND state = 'wait'", (course, unit), |r| r.get::<_, i64>(0))? {
        jobs::forget(x, &key(id))?;
        lost(x, id)?;
    }
    let ends = time(x, course, unit)?.ends().to_string();
    x.c.execute(
        "INSERT INTO subs (course, unit, kind, text, file, session, at, state, auto, ends) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'wait', ?8, ?9)",
        (course, unit, answer.kind, &answer.text, answer.file, answer.session, answer.at, answer.auto, ends),
    )?;
    let id = x.c.last_insert_rowid();
    let result = match answer.session {
        Some(session) => practice::result_of(x, session)?,
        None => None,
    };
    match result {
        // The talk already has its result. It is not judged a second time.
        Some((score, by, result)) => {
            let pass = score as f64 >= calc::PASS;
            put_grade(x, id, &result["goals"], Some(score), result["analysis"].as_str().unwrap_or_default(), pass, &by)?;
        }
        None => ask(x, id, task)?,
    }
    if answer.kind == "text" {
        let (_, rev) = draft(x, course, unit)?;
        put_draft(x, course, unit, "", rev + 1)?;
    }
    learn::join(x, course)?;
    settle(x, course, unit)?;
    Ok(id)
}

pub fn send(x: &Cx, a: &Value) -> Rpc {
    let (info, unit, task) = task_unit(x, a)?;
    let t = time(x, &info.key, &unit)?;
    if t.over(x.now).is_some() {
        return Err(user("error.past_due"));
    }
    if t.limit.is_some() && t.started.is_none() && info.unit(&unit)?.status != "done" {
        return Err(user("error.bad_value"));
    }
    let mut answer = Answer { at: x.now, ..Answer::default() };
    match s(a, "kind").as_str() {
        "text" => {
            answer.kind = "text";
            answer.text = s(a, "text");
            if answer.text.is_empty() {
                return Err(user("error.nothing"));
            }
            if answer.text.chars().count() > LETTERS {
                return Err(user("error.too_long"));
            }
        }
        "chat" => {
            let id = a["session"].as_i64().unwrap_or(0);
            answer.kind = "chat";
            answer.text = practice::to_hand_in(x, id, &info.key, &unit)?;
            answer.session = Some(id);
        }
        "file" => {
            let id = a["file"].as_i64().unwrap_or(0);
            files::view(x, id)?;
            answer.kind = "file";
            answer.file = Some(id);
        }
        _ => return Err(user("error.bad_value")),
    }
    Ok(json!({ "id": hand_in(x, &info.key, &unit, &task, answer)? }))
}

// ---------- grading ----------
fn put_grade(x: &Cx, id: i64, goals: &Value, score: Option<i64>, comment: &str, pass: bool, by: &str) -> Out<()> {
    jobs::forget(x, &key(id))?;
    x.c.execute(
        "UPDATE subs SET state = 'done', goals = ?2, score = ?3, comment = ?4, pass = ?5, by_who = ?6 WHERE id = ?1",
        (id, goals.to_string(), score, comment, pass, by),
    )?;
    let sub = get(x, id)?;
    settle(x, &sub.course, &sub.unit)
}

fn score_of(goals: &Value) -> i64 {
    let marks: Vec<String> = goals.as_array().into_iter().flatten().map(|g| s(g, "v")).collect();
    calc::goal_score(&marks)
}

/// Asks the model to grade. A file it cannot read waits for the person.
fn ask(x: &Cx, id: i64, task: &Task) -> Out<()> {
    let sub = get(x, id)?;
    let (answer, own) = match (sub.file, sub.session) {
        (Some(file), _) => match files::text(x, file)? {
            Some(text) => (text.clone(), text),
            None => return Ok(()),
        },
        (_, Some(session)) => (sub.text.clone(), practice::own_words(x, session)?.unwrap_or(sub.text)),
        _ => (sub.text.clone(), sub.text),
    };
    let (goals, lang) = (task.goals.clone(), x.env.lang.clone());
    let ask = ai::grade(&lang, &task.scene, &task.todo, &goals, &ai::clip(&answer, LETTERS));
    jobs::start(x, &key(id), "score", ask, Box::new(move |x, v| {
        let (marks, comment) = ai::read_grade(v, &goals, &own, &lang)?;
        let score = score_of(&marks);
        put_grade(x, id, &marks, Some(score), &comment, score as f64 >= calc::PASS, "ai")
    }))
}

/// Without a new grade, the one an answer had before counts again.
pub fn lost(x: &Cx, id: i64) -> Out<()> {
    x.c.execute("UPDATE subs SET state = 'done' WHERE id = ?1 AND by_who IS NOT NULL", [id])?;
    let sub = get(x, id)?;
    settle(x, &sub.course, &sub.unit)
}

pub fn regrade(x: &Cx, a: &Value) -> Rpc {
    let sub = get(x, a["id"].as_i64().unwrap_or(0))?;
    if let Some(file) = sub.file
        && files::text(x, file)?.is_none()
    {
        return Err(user("error.file_kind"));
    }
    let task = of(x, &sub.course, &sub.unit)?.ok_or_else(|| user("error.gone"))?;
    x.c.execute("UPDATE subs SET state = 'wait' WHERE id = ?1", [sub.id])?;
    ask(x, sub.id, &task)?;
    settle(x, &sub.course, &sub.unit)?;
    Ok(json!({}))
}

pub fn grade(x: &Cx, a: &Value) -> Rpc {
    let sub = get(x, a["id"].as_i64().unwrap_or(0))?;
    let pass = a["pass"].as_bool().ok_or_else(|| user("error.bad_value"))?;
    let score = match &a["score"] {
        Value::Null => pass.then_some(100),
        v => Some(v.as_i64().filter(|n| (0..=100).contains(n)).ok_or_else(|| user("error.bad_value"))?),
    };
    put_grade(x, sub.id, &sub.goals, score, &ai::clip(a["comment"].as_str().unwrap_or_default(), 2000), pass, "me")?;
    Ok(json!({}))
}

/// `goals` as the person marked them: `[{goal, v, quote}]`.
pub fn own_marks(goals: &[String], marks: &Value) -> Out<(Value, i64)> {
    let given: Vec<String> = marks.as_array().into_iter().flatten().filter_map(|m| m.as_str().filter(|m| ["yes", "some", "no"].contains(m)).map(String::from)).collect();
    if given.is_empty() || given.len() != goals.len() {
        return Err(user("error.bad_value"));
    }
    let list = goals.iter().zip(&given).map(|(goal, v)| json!({ "goal": goal, "v": v, "quote": "" })).collect();
    Ok((list, calc::goal_score(&given)))
}

pub fn grade_self(x: &Cx, a: &Value) -> Rpc {
    let sub = get(x, a["id"].as_i64().unwrap_or(0))?;
    let task = of(x, &sub.course, &sub.unit)?.ok_or_else(|| user("error.gone"))?;
    let (goals, score) = own_marks(&task.goals, &a["goals"])?;
    put_grade(x, sub.id, &goals, Some(score), &sub.comment, score as f64 >= calc::PASS, "me")?;
    Ok(json!({}))
}

/// Tasks with something handed in, for their units to follow after some were removed.
pub fn units_with_subs(x: &Cx) -> Out<Vec<(String, String)>> {
    Ok(all(x.c, "SELECT DISTINCT course, unit FROM subs", [], |r| Ok((r.get(0)?, r.get(1)?)))?)
}
