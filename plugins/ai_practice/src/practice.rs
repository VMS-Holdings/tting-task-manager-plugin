//! Practice with the model: a talk (inside a task, or a role-play), endless questions, and a story to choose through.
use crate::ai::{self, Talk};
use crate::app::Cx;
use crate::calc;
use crate::catalog::{self, Task};
use crate::db::{self, all, count, one};
use crate::jobs;
use crate::learn;
use crate::rpc::{Out, Rpc, s, user};
use crate::{files, made, task, topics};
use rusqlite::Row;
use serde_json::{Value, json};
use std::collections::HashSet;

pub const TOPIC: usize = 2000;
const WORDS: usize = 2000;
/// How many times the person can speak in one talk.
const TURNS: i64 = 40;
/// After `go on`, how many more words of the person before the screen may ask again.
const QUIET: i64 = 3;
const SCENES: usize = 6;
const PAGE: i64 = 20;
const GOALS: usize = 5;
/// Questions the model must not repeat.
const RECENT: usize = 20;

#[derive(Default, Clone)]
struct Session {
    id: i64,
    kind: String,
    state: String,
    topic: String,
    person: String,
    title: String,
    intro: String,
    scene: String,
    goals: Vec<String>,
    me: String,
    ai: String,
    prompt: String,
    opening: String,
    first: String,
    course: Option<String>,
    unit: Option<String>,
    secs: i64,
    quiet_until: i64,
    score: Option<i64>,
    result: Value,
    by: Option<String>,
    mastery: f64,
    hits: i64,
    total: i64,
    streak: i64,
    waiting: bool,
    at: i64,
    done_at: Option<i64>,
    sample: bool,
}

const SESSION: &str = "SELECT id, kind, state, topic, title, intro, scene, goals, me, ai, prompt, opening, first, course, unit, secs, quiet_until, score, result, by_who, mastery, hits, total, streak, waiting, at, done_at, sample, person FROM sessions";

fn session_row(r: &Row<'_>) -> rusqlite::Result<Session> {
    let result: Option<String> = r.get(18)?;
    Ok(Session {
        id: r.get(0)?,
        kind: r.get(1)?,
        state: r.get(2)?,
        topic: r.get(3)?,
        title: r.get(4)?,
        intro: r.get(5)?,
        scene: r.get(6)?,
        goals: serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or_default(),
        me: r.get(8)?,
        ai: r.get(9)?,
        prompt: r.get(10)?,
        opening: r.get(11)?,
        first: r.get(12)?,
        course: r.get(13)?,
        unit: r.get(14)?,
        secs: r.get(15)?,
        quiet_until: r.get(16)?,
        score: r.get(17)?,
        result: result.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or(Value::Null),
        by: r.get(19)?,
        mastery: r.get(20)?,
        hits: r.get(21)?,
        total: r.get(22)?,
        streak: r.get(23)?,
        waiting: r.get(24)?,
        at: r.get(25)?,
        done_at: r.get(26)?,
        sample: r.get(27)?,
        person: r.get(28)?,
    })
}

fn get(x: &Cx, id: i64) -> Out<Session> {
    one(x.c, &format!("{SESSION} WHERE id = ?1"), [id], session_row)?.ok_or_else(|| user("error.gone"))
}

fn the(x: &Cx, a: &Value) -> Out<Session> {
    get(x, a["id"].as_i64().unwrap_or(0))
}

fn key(id: i64) -> String {
    format!("session:{id}")
}

impl Session {
    fn talks(&self) -> bool {
        matches!(self.kind.as_str(), "try" | "role")
    }

    fn live(self) -> Out<Self> {
        if self.state == "live" { Ok(self) } else { Err(user("error.over")) }
    }

    fn set(&self, x: &Cx, state: &str) -> Out<()> {
        x.c.execute("UPDATE sessions SET state = ?2 WHERE id = ?1", (self.id, state))?;
        Ok(())
    }

    /// Keeps the situation as a new practice and gives its id.
    fn insert(&self, x: &Cx) -> Out<i64> {
        x.c.execute(
            "INSERT INTO sessions (kind, state, topic, title, intro, scene, goals, me, ai, prompt, opening, first, course, unit, waiting, at, person) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
            rusqlite::params![self.kind, self.state, self.topic, self.title, self.intro, self.scene, json!(self.goals).to_string(), self.me, self.ai, self.prompt, self.opening, self.first, self.course, self.unit, self.waiting, x.now, self.person],
        )?;
        Ok(x.c.last_insert_rowid())
    }

    /// The same situation from its start, without anything that was done in it.
    fn fresh(&self) -> Session {
        Session {
            kind: self.kind.clone(),
            state: if self.talks() { "ready" } else { "live" }.into(),
            topic: self.topic.clone(),
            person: self.person.clone(),
            title: self.title.clone(),
            intro: self.intro.clone(),
            scene: self.scene.clone(),
            goals: self.goals.clone(),
            me: self.me.clone(),
            ai: self.ai.clone(),
            prompt: self.prompt.clone(),
            opening: self.opening.clone(),
            first: self.first.clone(),
            course: self.course.clone(),
            unit: self.unit.clone(),
            waiting: self.kind == "drill",
            ..Session::default()
        }
    }
}

// ---------- what was said ----------
struct Said {
    id: i64,
    who: String,
    text: String,
    failed: bool,
    off: bool,
    at: i64,
}

fn said(x: &Cx, id: i64) -> Out<Vec<Said>> {
    let row = |r: &Row<'_>| Ok(Said { id: r.get(0)?, who: r.get(1)?, text: r.get(2)?, failed: r.get(3)?, off: r.get(4)?, at: r.get(5)? });
    Ok(all(x.c, "SELECT id, who, text, failed, off, at FROM messages WHERE session = ?1 ORDER BY id", [id], row)?)
}

pub fn speak(x: &Cx, id: i64, who: &str, text: &str, off: bool, at: i64) -> Out<()> {
    x.c.execute("INSERT INTO messages (session, who, text, off, at) VALUES (?1, ?2, ?3, ?4, ?5)", (id, who, text, off, at))?;
    Ok(())
}

fn turns(x: &Cx, id: i64) -> Out<i64> {
    Ok(count(x.c, "SELECT count(*) FROM messages WHERE session = ?1 AND who = 'me'", [id])?)
}

fn pairs(list: &[Said]) -> Vec<(String, String)> {
    list.iter().map(|m| (m.who.clone(), m.text.clone())).collect()
}

fn own(list: &[Said]) -> String {
    list.iter().filter(|m| m.who == "me").map(|m| m.text.as_str()).collect::<Vec<_>>().join("\n")
}

/// What the person said in a talk, or nothing when it was removed.
pub fn own_words(x: &Cx, id: i64) -> Out<Option<String>> {
    let list = said(x, id)?;
    Ok((!list.is_empty()).then(|| own(&list)))
}

fn transcript(x: &Cx, s: &Session) -> Out<String> {
    let me = x.t("play.me");
    Ok(said(x, s.id)?.iter().map(|m| format!("{}: {}", if m.who == "me" { &me } else { &s.ai }, m.text)).collect::<Vec<_>>().join("\n\n"))
}

// ---------- lists and views ----------
const LIST: &str = "SELECT id, NULL AS course, kind, title, topic, at, state, score, mastery, sample FROM sessions WHERE state <> 'closed' AND NOT (kind = 'try' AND state = 'ready')
    UNION ALL SELECT NULL, 'm' || id, 'learn', title, topic, at, '', NULL, NULL, sample FROM made";

pub fn total(x: &Cx, kind: Option<&str>) -> Out<i64> {
    Ok(count(x.c, &format!("SELECT count(*) FROM ({LIST}) WHERE ?1 IS NULL OR kind = ?1"), [kind])?)
}

pub fn list(x: &Cx, a: &Value) -> Rpc {
    let kind = Some(s(a, "kind")).filter(|k| !k.is_empty());
    let sql = format!("SELECT * FROM ({LIST}) WHERE ?1 IS NULL OR kind = ?1 ORDER BY at DESC, id DESC LIMIT {PAGE} OFFSET ?2");
    type Found = (Option<i64>, Option<String>, String, String, String, i64, String, Option<i64>, Option<f64>, bool);
    let row = |r: &Row<'_>| -> rusqlite::Result<Found> { Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?)) };
    let found = all(x.c, &sql, (&kind, a["offset"].as_i64().unwrap_or(0).max(0)), row)?;
    let mut rows = vec![];
    for (id, course, kind, title, topic, at, mut state, score, mastery, sample) in found {
        let mut progress = None;
        let mut cut = false;
        if let Some(key) = &course {
            let info = learn::info(x, key)?;
            state = made::state_of(&info).into();
            progress = Some(info.progress as i64);
        } else if let Some(id) = id {
            cut = jobs::of(x, &key(id))?.is_some_and(|j| j.state == "cut");
        }
        let mastery = mastery.filter(|_| kind == "drill").map(|m| m.round() as i64);
        rows.push(json!({ "id": id, "course": course, "kind": kind, "title": if title.is_empty() { ai::clip(&topic, 80) } else { title }, "at": at, "state": state, "score": score, "mastery": mastery, "progress": progress, "sample": sample, "cut": cut }));
    }
    Ok(json!({ "rev": db::rev(x.c)?, "total": total(x, kind.as_deref())?, "rows": rows }))
}

pub fn view(x: &Cx, a: &Value) -> Rpc {
    let s = the(x, a)?;
    let list = said(x, s.id)?;
    let mine = list.iter().filter(|m| m.who == "me").count() as i64;
    let msgs: Vec<Value> = list
        .iter()
        .map(|m| json!({ "id": m.id, "who": m.who, "text": m.text, "blocks": if m.who == "ai" { json!(ai::blocks(&m.text)) } else { Value::Null }, "failed": m.failed, "at": m.at }))
        .collect();
    let from = match (&s.course, &s.unit) {
        (Some(course), Some(unit)) => json!({ "course": course, "unit": unit, "title": task::of(x, course, unit)?.map_or_else(|| s.title.clone(), |t| t.title) }),
        _ => Value::Null,
    };
    let job = jobs::of(x, &key(s.id))?;
    // The question after the one on the screen is made without a word about it.
    let job = job.filter(|j| !(j.what == "question" && !s.waiting));
    let busy = job.as_ref().filter(|j| j.running());
    let lost = job.as_ref().filter(|j| !j.running());
    let result = if s.state == "done" && s.result.is_object() {
        let r = &s.result;
        json!({ "score": s.score, "analysis": r["analysis"], "good": r["good"], "better": r["better"], "goals": r["goals"], "by": s.by })
    } else {
        Value::Null
    };
    let submitted: Option<i64> = one(x.c, "SELECT id FROM subs WHERE session = ?1 ORDER BY id DESC LIMIT 1", [s.id], |r| r.get(0))?;
    Ok(json!({ "rev": db::rev(x.c)?, "now": x.now, "id": s.id, "kind": s.kind, "state": s.state, "topic": s.topic, "person": s.person, "title": s.title, "intro": s.intro, "scene": s.scene, "goals": s.goals, "me": s.me, "ai": s.ai,
        "prompt": s.prompt, "first": s.first, "from": from, "secs": s.secs, "left": (TURNS - mine).max(0), "at": s.at, "done_at": s.done_at, "msgs": msgs,
        "busy": busy.map(|j| &j.what), "slow": busy.is_some_and(|j| j.slow), "error": lost.map(|j| &j.what), "cut": lost.is_some_and(|j| j.state == "cut"),
        "off": s.state == "live" && mine >= s.quiet_until && list.last().is_some_and(|m| m.off), "result": result, "submitted": submitted,
        "drill": if s.kind == "drill" { drill_view(x, &s)? } else { Value::Null }, "story": if s.kind == "story" { story_view(x, &s)? } else { Value::Null }, "sample": s.sample }))
}

// ---------- beginnings ----------
pub fn start(x: &Cx, a: &Value) -> Rpc {
    let (kind, topic) = (s(a, "kind"), s(a, "topic"));
    if !["role", "drill", "story"].contains(&kind.as_str()) {
        return Err(user("error.bad_value"));
    }
    if topic.is_empty() {
        return Err(user("error.nothing"));
    }
    if topic.chars().count() > TOPIC {
        return Err(user("error.too_long"));
    }
    topics::used(x, &kind, &topic)?;
    let drill = kind == "drill";
    let new = Session {
        state: if drill { "live" } else { "making" }.into(),
        title: if drill { ai::clip(&topic, 80) } else { String::new() },
        first: "ai".into(),
        waiting: drill,
        kind,
        topic,
        person: ai::clip(&s(a, "person"), ai::PERSON),
        ..Session::default()
    };
    let id = new.insert(x)?;
    resume(x, id)?;
    Ok(json!({ "id": id }))
}

fn from_task(t: &Task, course: &str, unit: &str) -> Session {
    Session {
        kind: "try".into(),
        state: "ready".into(),
        topic: t.title.clone(),
        title: t.title.clone(),
        scene: t.scene.clone(),
        goals: t.goals.clone(),
        me: t.me.clone(),
        ai: t.ai.clone(),
        prompt: t.prompt.join("\n\n"),
        opening: t.opening.clone(),
        first: t.first.clone(),
        course: Some(course.into()),
        unit: Some(unit.into()),
        ..Session::default()
    }
}

pub fn try_start(x: &Cx, a: &Value) -> Rpc {
    let (info, unit) = learn::here(x, a)?;
    if !info.unit(&unit)?.open {
        return Err(user("error.locked"));
    }
    let t = task::of(x, &info.key, &unit)?.ok_or_else(|| user("error.gone"))?;
    let unended = "SELECT id FROM sessions WHERE course = ?1 AND unit = ?2 AND state IN ('live', 'ready') ORDER BY state = 'live' DESC, id DESC LIMIT 1";
    let open: Option<i64> = one(x.c, unended, (&info.key, &unit), |r| r.get(0))?;
    if let Some(id) = open.filter(|_| a["fresh"] != true) {
        return Ok(json!({ "id": id }));
    }
    x.c.execute("DELETE FROM sessions WHERE course = ?1 AND unit = ?2 AND state = 'ready'", (&info.key, &unit))?;
    learn::join(x, &info.key)?;
    Ok(json!({ "id": from_task(&t, &info.key, &unit).insert(x)? }))
}

/// The situation as the person wants it. A new opening is made when who the other side is, or what happened, changed.
fn edited(mut s: Session, a: &Value) -> Out<Session> {
    let field = |k: &str, old: &str, most: usize| a[k].as_str().map_or_else(|| old.to_string(), |v| ai::clip(v, most));
    if a["goals"].is_array() {
        s.goals = a["goals"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|g| ai::clip(g, 200)).filter(|g| !g.is_empty()).take(GOALS).collect();
    }
    if s.goals.is_empty() {
        return Err(user("error.no_goals"));
    }
    let title = field("title", &s.title, 120);
    if !title.is_empty() {
        s.title = title;
    }
    let (scene, ai_role, prompt) = (field("scene", &s.scene, 2000), field("ai", &s.ai, 200), field("prompt", &s.prompt, 8000));
    if scene != s.scene || ai_role != s.ai || prompt != s.prompt {
        s.opening = String::new();
    }
    (s.scene, s.ai, s.prompt) = (scene, ai_role, prompt);
    s.me = field("me", &s.me, 200);
    Ok(s)
}

pub fn edit(x: &Cx, a: &Value) -> Rpc {
    let s = the(x, a)?;
    if s.state != "ready" {
        return Ok(json!({ "started": true }));
    }
    let id = s.id;
    let s = edited(s, a)?;
    x.c.execute(
        "UPDATE sessions SET title = ?2, goals = ?3, scene = ?4, me = ?5, ai = ?6, prompt = ?7, opening = ?8 WHERE id = ?1",
        (id, s.title, json!(s.goals).to_string(), s.scene, s.me, s.ai, s.prompt, s.opening),
    )?;
    Ok(json!({ "started": false }))
}

pub fn copy(x: &Cx, a: &Value) -> Rpc {
    let s = the(x, a)?;
    if !s.talks() {
        return Err(user("error.bad_value"));
    }
    Ok(json!({ "id": edited(s.fresh(), a)?.insert(x)? }))
}

pub fn begin(x: &Cx, a: &Value) -> Rpc {
    let s = the(x, a)?;
    match s.state.as_str() {
        "ready" => {}
        "live" => return Ok(json!({})),
        _ => return Err(user("error.over")),
    }
    s.set(x, "live")?;
    x.c.execute("UPDATE sessions SET at = ?2 WHERE id = ?1", (s.id, x.now))?;
    if s.first == "ai" {
        if s.opening.is_empty() {
            resume(x, s.id)?;
        } else {
            speak(x, s.id, "ai", &s.opening, false, x.now)?;
        }
    }
    Ok(json!({}))
}

pub fn again(x: &Cx, a: &Value) -> Rpc {
    let s = the(x, a)?;
    let id = s.fresh().insert(x)?;
    if s.kind == "story" {
        x.c.execute("INSERT INTO scenes (session, text, art, options, at) SELECT ?2, text, art, options, ?3 FROM scenes WHERE session = ?1 ORDER BY id LIMIT 1", (s.id, id, x.now))?;
    }
    if !s.talks() {
        resume(x, id)?;
    }
    Ok(json!({ "id": id }))
}

// ---------- the work of the model ----------
/// Starts whatever a practice waits for: its beginning, an answer, a question, the next scene or the result.
fn resume(x: &Cx, id: i64) -> Out<()> {
    let s = get(x, id)?;
    match (s.state.as_str(), s.kind.as_str()) {
        ("failed" | "making", "role") => {
            s.set(x, "making")?;
            make_role(x, &s)
        }
        ("failed" | "making", _) => {
            s.set(x, "making")?;
            make_scene(x, &s)
        }
        ("live", "drill") => if s.waiting { make_question(x, &s) } else { Ok(()) },
        ("live", "story") => {
            let list = scenes(x, id)?;
            if list.last().is_none_or(|n| n.picked.is_some()) && list.len() < SCENES { make_scene(x, &s) } else { Ok(()) }
        }
        ("live", _) => {
            let list = said(x, id)?;
            if list.last().map_or(s.first == "ai", |m| m.who == "me") { answer(x, &s, &list) } else { Ok(()) }
        }
        ("scoring", _) => judge(x, &s),
        _ => Ok(()),
    }
}

fn make_role(x: &Cx, s: &Session) -> Out<()> {
    let (id, lang) = (s.id, x.env.lang.clone());
    jobs::start(x, &key(id), "make", ai::role(&lang, &s.topic).in_work_of(&s.person), Box::new(move |x, v| {
        let r = ai::read_role(v, &lang)?;
        x.c.execute(
            "UPDATE sessions SET state = 'ready', title = ?2, scene = ?3, goals = ?4, me = ?5, ai = ?6, prompt = ?7, opening = ?8 WHERE id = ?1",
            (id, r.title, r.scene, json!(r.goals).to_string(), r.me, r.ai, r.prompt, r.opening),
        )?;
        Ok(())
    }))
}

fn talk<'a>(x: &'a Cx, s: &'a Session, said: &'a [(String, String)]) -> Talk<'a> {
    Talk { lang: &x.env.lang, scene: &s.scene, goals: &s.goals, me: &s.me, ai: &s.ai, prompt: &s.prompt, helps: s.first == "me", said }
}

fn answer(x: &Cx, s: &Session, list: &[Said]) -> Out<()> {
    x.c.execute("UPDATE messages SET failed = 0 WHERE session = ?1", [s.id])?;
    let id = s.id;
    jobs::start(x, &key(id), "say", ai::talk(&talk(x, s, &pairs(list))), Box::new(move |x, v| {
        let (reply, off) = ai::read_talk(v)?;
        speak(x, id, "ai", &reply, off, x.now)?;
        if turns(x, id)? >= TURNS { finish(x, id).map(|_| ()) } else { Ok(()) }
    }))
}

fn judge(x: &Cx, s: &Session) -> Out<()> {
    let id = s.id;
    let lang = x.env.lang.clone();
    if s.kind == "story" {
        let list = scenes(x, id)?;
        let score = calc::story_score(&picked_scores(&list));
        return jobs::start(x, &key(id), "score", ai::story_notes(&lang, &s.title, &past(&list)), Box::new(move |x, v| {
            let mut notes = ai::read_story_notes(v, &lang)?;
            notes["goals"] = json!([]);
            keep_result(x, id, score, &notes, "ai")
        }));
    }
    let list = said(x, id)?;
    let (goals, own) = (s.goals.clone(), own(&list));
    jobs::start(x, &key(id), "score", ai::score(&talk(x, s, &pairs(&list))), Box::new(move |x, v| {
        let result = ai::read_score(v, &goals, &own, &lang)?;
        let marks: Vec<String> = result["goals"].as_array().into_iter().flatten().map(|g| crate::rpc::s(g, "v")).collect();
        keep_result(x, id, Some(calc::goal_score(&marks)), &result, "ai")
    }))
}

fn keep_result(x: &Cx, id: i64, score: Option<i64>, result: &Value, by: &str) -> Out<()> {
    x.c.execute(
        "UPDATE sessions SET state = 'done', score = ?2, result = ?3, by_who = ?4, done_at = coalesce(done_at, ?5) WHERE id = ?1",
        (id, score, result.to_string(), by, x.now),
    )?;
    Ok(())
}

/// What becomes of a practice when the model did not answer.
pub fn lost(x: &Cx, id: i64, what: &str) -> Out<()> {
    let s = get(x, id)?;
    match what {
        "make" => s.set(x, "failed"),
        "say" => {
            x.c.execute("UPDATE messages SET failed = 1 WHERE id = (SELECT max(id) FROM messages WHERE session = ?1) AND who = 'me'", [id])?;
            Ok(())
        }
        // Questions go on with the ones that came with the plugin.
        "question" => {
            let cut = jobs::of(x, &key(id))?.is_some_and(|j| j.state == "cut");
            if cut && s.waiting {
                return Ok(());
            }
            jobs::forget(x, &key(id))?;
            if cut { Ok(()) } else { ready_question(x, &s) }
        }
        // A story has its score without the model. Only the words about it are missing.
        "score" if s.kind == "story" => {
            jobs::forget(x, &key(id))?;
            let score = calc::story_score(&picked_scores(&scenes(x, id)?));
            keep_result(x, id, score, &json!({ "analysis": "", "good": [], "better": [], "goals": [] }), "ai")
        }
        _ => Ok(()),
    }
}

pub fn retry(x: &Cx, a: &Value) -> Rpc {
    let s = the(x, a)?;
    resume(x, s.id)?;
    Ok(json!({}))
}

pub fn stop(x: &Cx, a: &Value) -> Rpc {
    jobs::stop(x, &key(the(x, a)?.id))?;
    Ok(json!({}))
}

// ---------- talking ----------
pub fn say(x: &Cx, a: &Value) -> Rpc {
    let s = the(x, a)?.live()?;
    if !s.talks() {
        return Err(user("error.bad_value"));
    }
    let text = crate::rpc::s(a, "text");
    if text.is_empty() {
        return Err(user("error.nothing"));
    }
    if text.chars().count() > WORDS {
        return Err(user("error.too_long"));
    }
    if jobs::running(x, &key(s.id))? {
        let same = said(x, s.id)?.last().is_some_and(|m| m.who == "me" && m.text == text);
        return if same { Ok(json!({})) } else { Err(user("error.busy")) };
    }
    if turns(x, s.id)? >= TURNS {
        return Err(user("error.over"));
    }
    speak(x, s.id, "me", &text, false, x.now)?;
    answer(x, &s, &said(x, s.id)?)?;
    Ok(json!({}))
}

/// Seconds the person had the practice in view. A jump of more than a minute is a computer that slept.
pub fn tick(x: &Cx, a: &Value) -> Rpc {
    let secs = a["secs"].as_i64().unwrap_or(0);
    if (1..=60).contains(&secs) {
        x.c.execute("UPDATE sessions SET secs = min(secs + ?2, ?3) WHERE id = ?1 AND state = 'live'", (a["id"].as_i64(), secs, calc::MOST_SECS))?;
    }
    Ok(json!({}))
}

pub fn go_on(x: &Cx, a: &Value) -> Rpc {
    let s = the(x, a)?;
    x.c.execute("UPDATE sessions SET quiet_until = ?2 WHERE id = ?1", (s.id, turns(x, s.id)? + QUIET))?;
    Ok(json!({}))
}

fn finish(x: &Cx, id: i64) -> Out<&'static str> {
    let s = get(x, id)?;
    if s.kind == "drill" {
        return Ok("live");
    }
    jobs::forget(x, &key(id))?;
    let any = if s.kind == "story" { !picked_scores(&scenes(x, id)?).is_empty() } else { turns(x, id)? > 0 };
    if !any {
        s.set(x, "closed")?;
        return Ok("closed");
    }
    x.c.execute("UPDATE sessions SET state = 'scoring', done_at = ?2 WHERE id = ?1", (id, x.now))?;
    resume(x, id)?;
    Ok("scoring")
}

pub fn end(x: &Cx, a: &Value) -> Rpc {
    let s = the(x, a)?;
    let state = match s.state.as_str() {
        "live" | "ready" | "making" | "failed" => finish(x, s.id)?.to_string(),
        _ => s.state,
    };
    Ok(json!({ "state": state }))
}

pub fn grade_self(x: &Cx, a: &Value) -> Rpc {
    let s = the(x, a)?;
    if !s.talks() || !matches!(s.state.as_str(), "scoring" | "done") {
        return Err(user("error.bad_value"));
    }
    let (goals, score) = task::own_marks(&s.goals, &a["goals"])?;
    jobs::forget(x, &key(s.id))?;
    let mut result = if s.result.is_object() { s.result } else { json!({ "analysis": "", "good": [], "better": [] }) };
    result["goals"] = goals;
    keep_result(x, s.id, Some(score), &result, "me")?;
    Ok(json!({}))
}

// ---------- questions ----------
struct Question {
    id: i64,
    ask: String,
    options: Value,
    answer: usize,
    ready: bool,
    picked: Option<usize>,
}

/// The question on the screen: the last one that was shown.
fn current(x: &Cx, id: i64) -> Out<Option<Question>> {
    let row = |r: &Row<'_>| {
        Ok(Question {
            id: r.get(0)?,
            ask: r.get(1)?,
            options: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or(Value::Null),
            answer: r.get::<_, u8>(3)?.into(),
            ready: r.get::<_, Option<String>>(4)?.is_some(),
            picked: r.get::<_, Option<u8>>(5)?.map(usize::from),
        })
    };
    Ok(one(x.c, "SELECT id, ask, options, answer, ready, picked FROM questions WHERE session = ?1 AND shown = 1 ORDER BY id DESC LIMIT 1", [id], row)?)
}

fn drill_view(x: &Cx, s: &Session) -> Rpc {
    let place = |n: usize| (n + 1).to_string();
    let question = current(x, s.id)?.filter(|_| !s.waiting).map(|q| {
        let told = q.picked.is_some();
        let options: Vec<Value> = q.options.as_array().into_iter().flatten().enumerate().map(|(i, o)| json!({ "id": place(i), "text": o["text"], "why": if told { o["why"].clone() } else { Value::Null } })).collect();
        json!({ "id": q.id, "ask": q.ask, "options": options, "picked": q.picked.map(place), "answer": q.picked.map(|_| place(q.answer)), "ready": q.ready })
    });
    Ok(json!({ "mastery": s.mastery.round() as i64, "hits": s.hits, "total": s.total, "streak": s.streak, "question": question }))
}

pub fn add_question(x: &Cx, id: i64, q: &ai::Question, level: &str, ready: Option<&str>, shown: bool) -> Out<i64> {
    let options: Vec<Value> = q.options.iter().map(|(text, why)| json!({ "text": text, "why": why })).collect();
    x.c.execute(
        "INSERT INTO questions (session, ask, options, answer, level, ready, shown, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        (id, &q.ask, json!(options).to_string(), q.answer as i64, level, ready, shown, x.now),
    )?;
    Ok(x.c.last_insert_rowid())
}

/// Puts a new question where it belongs: on the screen when the person waits for it, else behind the one that is there.
fn deliver(x: &Cx, id: i64, q: &ai::Question, level: &str, ready: Option<&str>) -> Out<()> {
    let waiting = get(x, id)?.waiting;
    add_question(x, id, q, level, ready, waiting)?;
    x.c.execute("UPDATE sessions SET waiting = 0 WHERE id = ?1", [id])?;
    Ok(())
}

fn make_question(x: &Cx, s: &Session) -> Out<()> {
    let sql = format!("SELECT ask FROM questions WHERE session = ?1 ORDER BY id DESC LIMIT {RECENT}");
    let asked: Vec<String> = all(x.c, &sql, [s.id], |r| r.get(0))?;
    let (id, lang, level, first) = (s.id, x.env.lang.clone(), calc::level(s.mastery), s.intro.is_empty());
    jobs::start(x, &key(id), "question", ai::question(&lang, &s.topic, level, &asked, first).in_work_of(&s.person), Box::new(move |x, v| {
        let q = ai::read_question(v, &lang, &asked)?;
        if first {
            let (title, intro) = ai::read_title(v)?;
            x.c.execute("UPDATE sessions SET title = ?2, intro = ?3 WHERE id = ?1", (id, title, intro))?;
        }
        deliver(x, id, &q, level, None)
    }))
}

/// Words of a topic worth looking for.
pub fn terms(text: &str) -> Vec<String> {
    let mut out: Vec<String> = text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() >= 2).map(String::from).collect();
    out.dedup();
    out
}

/// A question that came with the plugin: of the course whose words are nearest to the topic, not used yet, else the one used longest ago.
fn ready_question(x: &Cx, s: &Session) -> Out<()> {
    let used: Vec<String> = all(x.c, "SELECT ready FROM questions WHERE session = ?1 AND ready IS NOT NULL ORDER BY id DESC", [s.id], |r| r.get(0))?;
    let terms = terms(&s.topic);
    let near = |course: &str| {
        let text = ["title", "about"].map(|k| x.t(&format!("course.{course}.{k}"))).join(" ").to_lowercase();
        terms.iter().filter(|t| text.contains(*t)).count()
    };
    let mut keys = catalog::ready_keys();
    keys.sort_by_cached_key(|(course, _)| std::cmp::Reverse(near(course)));
    let fresh = keys.iter().find(|(_, k)| !used.contains(k));
    let mut seen = HashSet::new();
    let oldest = used.iter().filter(|k| seen.insert(*k)).last();
    let Some(at) = fresh.map(|(_, k)| k).or(oldest) else { return Err(user("error.failed")) };
    let q = catalog::ask(x, at).ok_or_else(|| user("error.failed"))?;
    let options = q.options.iter().map(|o| (o.clone(), q.why.clone())).collect();
    deliver(x, s.id, &ai::mix(q.ask, options), calc::level(s.mastery), Some(at))
}

/// Marks an answer at once and lets the next question be made. The first answer to a question is the one that counts.
pub fn pick_answer(x: &Cx, a: &Value) -> Rpc {
    let s = the(x, a)?.live()?;
    let q = current(x, s.id)?.filter(|q| a["question"] == q.id).ok_or_else(|| user("error.gone"))?;
    if let Some(n) = q.picked {
        return Ok(json!({ "ok": n == q.answer }));
    }
    let place = crate::rpc::s(a, "option").parse::<usize>().ok().filter(|n| (1..=4).contains(n)).ok_or_else(|| user("error.bad_value"))? - 1;
    let ok = place == q.answer;
    let mastery = calc::mastery(s.mastery, ok);
    x.c.execute("UPDATE questions SET picked = ?2, mastery = ?3 WHERE id = ?1", (q.id, place as i64, mastery))?;
    x.c.execute("UPDATE sessions SET mastery = ?2, hits = hits + ?3, total = total + 1, streak = CASE WHEN ?3 THEN streak + 1 ELSE 0 END WHERE id = ?1", (s.id, mastery, ok))?;
    make_question(x, &get(x, s.id)?)?;
    Ok(json!({ "ok": ok }))
}

pub fn next_question(x: &Cx, a: &Value) -> Rpc {
    let s = the(x, a)?.live()?;
    if s.waiting || current(x, s.id)?.is_some_and(|q| q.picked.is_none()) {
        return Ok(json!({}));
    }
    let shown = x.c.execute("UPDATE questions SET shown = 1 WHERE id = (SELECT min(id) FROM questions WHERE session = ?1 AND shown = 0)", [s.id])?;
    if shown == 0 {
        x.c.execute("UPDATE sessions SET waiting = 1 WHERE id = ?1", [s.id])?;
        make_question(x, &get(x, s.id)?)?;
    }
    Ok(json!({}))
}

// ---------- stories ----------
struct Turn {
    text: String,
    art: String,
    options: Value,
    picked: Option<usize>,
}

fn scenes(x: &Cx, id: i64) -> Out<Vec<Turn>> {
    let row = |r: &Row<'_>| Ok(Turn { text: r.get(0)?, art: r.get(1)?, options: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or(Value::Null), picked: r.get::<_, Option<u8>>(3)?.map(usize::from) });
    Ok(all(x.c, "SELECT text, art, options, picked FROM scenes WHERE session = ?1 ORDER BY id", [id], row)?)
}

fn picked_scores(list: &[Turn]) -> Vec<i64> {
    list.iter().filter_map(|t| t.options[t.picked?]["score"].as_i64()).collect()
}

/// The story so far, for the model.
fn past(list: &[Turn]) -> Vec<Value> {
    let turn = |t: &Turn| {
        let chosen = t.picked.map(|p| &t.options[p]);
        let others: Vec<&Value> = t.options.as_array().into_iter().flatten().enumerate().filter(|(i, _)| Some(*i) != t.picked).map(|(_, o)| &o["title"]).collect();
        json!({ "scene": t.text, "chosen": chosen.map(|o| json!([o["title"], o["line"]])), "caused": chosen.map(|o| &o["remark"]), "not_chosen": others })
    };
    list.iter().filter(|t| t.picked.is_some()).map(turn).collect()
}

fn story_view(x: &Cx, s: &Session) -> Rpc {
    let list = scenes(x, s.id)?;
    let scene = |(i, t): (usize, &Turn)| {
        let options: Vec<Value> = t.options.as_array().into_iter().flatten().map(|o| json!({ "title": o["title"], "line": o["line"] })).collect();
        json!({ "n": i + 1, "text": t.text, "art": t.art, "show_art": i == 0 || list[i - 1].art != t.art, "options": options, "picked": t.picked, "remark": t.picked.map(|p| &t.options[p]["remark"]) })
    };
    Ok(json!({ "n": list.len(), "scenes": list.iter().enumerate().map(scene).collect::<Vec<_>>() }))
}

pub fn add_scene(x: &Cx, id: i64, text: &str, art: &str, options: &Value, picked: Option<usize>) -> Out<()> {
    x.c.execute("INSERT INTO scenes (session, text, art, options, picked, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", (id, text, art, options.to_string(), picked.map(|p| p as i64), x.now))?;
    Ok(())
}

fn make_scene(x: &Cx, s: &Session) -> Out<()> {
    let list = scenes(x, s.id)?;
    let (id, lang, first) = (s.id, x.env.lang.clone(), list.is_empty());
    let ask = ai::scene(&lang, &s.topic, &s.title, &past(&list), list.len() + 1 == SCENES).in_work_of(&s.person);
    jobs::start(x, &key(id), if s.state == "live" { "scene" } else { "make" }, ask, Box::new(move |x, v| {
        let scene = ai::read_scene(v, &lang)?;
        if first {
            let (title, intro) = ai::read_title(v)?;
            x.c.execute("UPDATE sessions SET title = ?2, intro = ?3, state = 'live' WHERE id = ?1", (id, title, intro))?;
        }
        add_scene(x, id, &scene.text, &scene.art, &scene.options, None)
    }))
}

pub fn pick_turn(x: &Cx, a: &Value) -> Rpc {
    let s = the(x, a)?.live()?;
    let list = scenes(x, s.id)?;
    let n = a["n"].as_u64().unwrap_or(0) as usize;
    let option = a["option"].as_u64().filter(|o| *o < 3).ok_or_else(|| user("error.bad_value"))?;
    let turn = n.checked_sub(1).and_then(|i| list.get(i)).ok_or_else(|| user("error.bad_value"))?;
    if turn.picked.is_some() {
        return Ok(json!({}));
    }
    x.c.execute("UPDATE scenes SET picked = ?3 WHERE id = (SELECT id FROM scenes WHERE session = ?1 ORDER BY id LIMIT 1 OFFSET ?2)", (s.id, n as i64 - 1, option as i64))?;
    if n >= SCENES {
        finish(x, s.id)?;
    } else {
        resume(x, s.id)?;
    }
    Ok(json!({}))
}

// ---------- after the end ----------
pub fn save(x: &Cx, a: &Value) -> Rpc {
    let s = the(x, a)?;
    let line = |label: &str, v: &str| if v.is_empty() { String::new() } else { format!("{}: {v}\n", x.t(label)) };
    let me = x.t("play.me_role").replace("{who}", &s.me);
    let other = x.t("play.ai_role").replace("{who}", &s.ai);
    let mut text = line("result.topic", &s.title) + &line("result.date", &files::when(s.done_at.unwrap_or(s.at))) + &line("result.time", &calc::clock(s.secs));
    if s.talks() {
        text += &line("play.scene", &s.scene);
        text += &format!("{me}\n{other}\n");
    } else {
        text += &line("play.intro", &s.intro);
    }
    text.push('\n');
    if s.kind == "story" {
        for (i, t) in scenes(x, s.id)?.iter().enumerate() {
            text += &format!("{}. {}\n", i + 1, t.text);
            if let Some(o) = t.picked.map(|p| &t.options[p]) {
                let word = |k: &str| o[k].as_str().unwrap_or_default();
                text += &format!("> {}: {}\n{}\n", word("title"), word("line"), word("remark"));
            }
            text.push('\n');
        }
    } else {
        text += &transcript(x, &s)?;
        text.push('\n');
    }
    files::out(x, &s.title, "txt", &text)
}

pub fn remove(x: &Cx, id: i64) -> Out<usize> {
    jobs::forget(x, &key(id))?;
    x.c.execute("UPDATE subs SET session = NULL WHERE session = ?1", [id])?;
    for table in ["messages", "questions", "scenes"] {
        x.c.execute(&format!("DELETE FROM {table} WHERE session = ?1"), [id])?;
    }
    Ok(x.c.execute("DELETE FROM sessions WHERE id = ?1", [id])?)
}

pub fn delete(x: &Cx, a: &Value) -> Rpc {
    let mut n = 0;
    for id in a["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64) {
        n += remove(x, id)?;
    }
    Ok(json!({ "n": n }))
}

/// Removes the talks held in the tasks of a course.
pub fn remove_of(x: &Cx, course: &str) -> Out<()> {
    for id in all(x.c, "SELECT id FROM sessions WHERE course = ?1", [course], |r| r.get::<_, i64>(0))? {
        remove(x, id)?;
    }
    Ok(())
}

/// The words of an ended talk of this task, to hand in.
pub fn to_hand_in(x: &Cx, id: i64, course: &str, unit: &str) -> Out<String> {
    let s = get(x, id)?;
    if s.course.as_deref() != Some(course) || s.unit.as_deref() != Some(unit) || !matches!(s.state.as_str(), "scoring" | "done") {
        return Err(user("error.bad_value"));
    }
    transcript(x, &s)
}

/// (score, by whom, result) of a talk that has one.
pub fn result_of(x: &Cx, id: i64) -> Out<Option<(i64, String, Value)>> {
    let s = get(x, id)?;
    Ok(s.score.filter(|_| s.state == "done").map(|score| (score, s.by.unwrap_or_else(|| "ai".into()), s.result)))
}

/// What a card says of a practice before it is removed: its title, and words that change when it goes on.
pub fn told(x: &Cx, id: i64) -> Out<Option<(String, String)>> {
    let Some(s) = one(x.c, &format!("{SESSION} WHERE id = ?1"), [id], session_row)? else { return Ok(None) };
    let said = count(x.c, "SELECT count(*) FROM messages WHERE session = ?1", [id])?;
    let stamp = format!("{id} {} {said} {} {}", s.state, s.total, picked_scores(&scenes(x, id)?).len());
    Ok(Some((if s.title.is_empty() { s.topic } else { s.title }, stamp)))
}
