//! Courses the model writes from a topic or a file: four chapters, six questions and a task.
use crate::ai::{self, Plan};
use crate::app::Cx;
use crate::calc::{self, CHAPTERS};
use crate::catalog::Task;
use crate::db::{all, one};
use crate::jobs;
use crate::learn::{self, Info, Row, UnitInfo, set_unit};
use crate::practice::TOPIC;
use crate::rpc::{Out, Rpc, lock, s, user};
use crate::{files, practice, topics};
use serde_json::{Value, json};
use std::collections::HashMap;

/// How much of a file the model reads.
const SOURCE: usize = 24_000;

/// What the screen last read, to know whether the person is looking at a course when it is finished.
#[derive(Default, Clone)]
pub struct Seen {
    pub course: String,
    pub unit: i64,
    pub state: i64,
    pub asked: i64,
}

struct Made {
    id: i64,
    topic: String,
    person: String,
    title: String,
    about: String,
    way: String,
    prefs: Value,
    file: Option<i64>,
    lang: String,
    at: i64,
    quiz: Vec<Value>,
    picks: Vec<Value>,
    task: Option<Value>,
    told: bool,
}

struct Chapter {
    title: String,
    covers: String,
    text: Option<String>,
    art: String,
    read: bool,
}

pub fn ids(x: &Cx) -> Out<Vec<i64>> {
    Ok(all(x.c, "SELECT id FROM made ORDER BY id", [], |r| r.get(0))?)
}

fn id_of(course: &str) -> i64 {
    course.strip_prefix('m').and_then(|n| n.parse().ok()).unwrap_or(0)
}

fn get(x: &Cx, course: &str) -> Out<Made> {
    let list = |v: Option<String>| v.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default();
    let row = |r: &rusqlite::Row<'_>| {
        Ok(Made {
            id: r.get(0)?,
            topic: r.get(1)?,
            title: r.get(2)?,
            about: r.get(3)?,
            way: r.get(4)?,
            prefs: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or(Value::Null),
            file: r.get(6)?,
            lang: r.get(7)?,
            at: r.get(8)?,
            quiz: list(r.get(9)?),
            picks: list(r.get(10)?),
            task: r.get::<_, Option<String>>(11)?.and_then(|v| serde_json::from_str(&v).ok()),
            told: r.get(12)?,
            person: r.get(13)?,
        })
    };
    one(x.c, "SELECT id, topic, title, about, way, prefs, file, lang, at, quiz, picks, task, told, person FROM made WHERE id = ?1", [id_of(course)], row)?.ok_or_else(|| user("error.gone"))
}

fn chapters(x: &Cx, id: i64) -> Out<Vec<Chapter>> {
    let row = |r: &rusqlite::Row<'_>| Ok(Chapter { title: r.get(0)?, covers: r.get(1)?, text: r.get(2)?, art: r.get(3)?, read: r.get::<_, Option<i64>>(4)?.is_some() });
    Ok(all(x.c, "SELECT title, covers, text, art, read_at FROM chapters WHERE made = ?1 ORDER BY n", [id], row)?)
}

fn key(id: i64, part: &str) -> String {
    format!("made:{id}:{part}")
}

impl Made {
    fn title(&self) -> String {
        if self.title.is_empty() { ai::clip(&self.topic, 80) } else { self.title.clone() }
    }
}

// ---------- views ----------
pub fn info(x: &Cx, course: &str, rows: &HashMap<String, Row>) -> Out<Info> {
    let m = get(x, course)?;
    let list = chapters(x, m.id)?;
    let busy = jobs::any_running(x, &key(m.id, ""))?;
    let state = |ready: bool, part: &str| -> Out<&'static str> {
        let coming = jobs::running(x, &key(m.id, "outline"))? || jobs::running(x, &key(m.id, part))?;
        Ok(if coming { "making" } else if ready { "ready" } else { "failed" })
    };
    let mut units = vec![];
    for (i, c) in list.iter().enumerate() {
        let state = state(c.text.is_some(), &(i + 1).to_string())?;
        units.push(unit(&format!("ch{}", i + 1), "chapter", "chapters", c.title.clone(), true, state));
    }
    let writing = units.iter().any(|u| u.state == Some("making"));
    let quiz = state(!m.quiz.is_empty(), "quiz")?;
    units.push(unit("quiz", "quiz", "quiz", x.t("made.quiz"), false, if writing && quiz == "failed" { "making" } else { quiz }));
    units.push(unit("task", "task", "extras", x.t("made.task"), false, state(m.task.is_some(), "task")?));
    let status = |u: &UnitInfo| rows.get(&u.key).map_or("none", |r| r.status.as_str()).to_string();
    units.iter_mut().for_each(|u| u.status = status(u));
    Ok(Info {
        key: course.into(),
        made: true,
        cat: "made".into(),
        art: "made".into(),
        shape: 0,
        title: m.title(),
        about: m.about,
        find: m.topic,
        person: m.person,
        minutes: 12,
        at: m.at,
        units,
        enrolled_at: None,
        fav: false,
        seq: false,
        last: None,
        status: "none",
        progress: 0.0,
        score: None,
        sample: false,
        busy,
    })
}

fn unit(key: &str, kind: &str, group: &str, title: String, need: bool, state: &'static str) -> UnitInfo {
    UnitInfo { key: key.into(), kind: kind.into(), group: group.into(), title, status: "none".into(), score: None, open: state == "ready", need, state: Some(state) }
}

/// A made course among the past practices.
pub fn state_of(info: &Info) -> &'static str {
    let any = |state: &str| info.units.iter().filter(|u| u.need).any(|u| u.state == Some(state));
    if any("making") {
        "making"
    } else if any("failed") {
        "failed"
    } else if info.status == "done" {
        "done"
    } else {
        "live"
    }
}

/// What the person asked for when the course was written.
pub fn wish(x: &Cx, course: &str) -> Rpc {
    let m = get(x, course)?;
    let source = match m.file {
        Some(id) => files::view(x, id)?["name"].take(),
        None => Value::Null,
    };
    Ok(json!({ "topic": m.topic, "person": m.person, "way": m.way, "prefs": m.prefs, "source": source }))
}

/// A part that is there already: its name, what a card tells of it, and what changes when it does.
pub fn part(x: &Cx, course: &str, part: &str) -> Out<Option<(String, String)>> {
    let m = get(x, course)?;
    Ok(match part {
        "quiz" => (!m.quiz.is_empty()).then(|| (x.t("made.quiz"), json!([m.quiz, m.picks]).to_string())),
        "task" => m.task.map(|t| (s(&t, "title"), t.to_string())),
        n => chapters(x, m.id)?.into_iter().nth(n.parse::<usize>().unwrap_or(1) - 1).and_then(|c| Some((c.title, c.text?))),
    })
}

/// How many questions were answered, and of how many.
pub fn answered(x: &Cx, course: &str) -> Out<(usize, usize)> {
    let m = get(x, course)?;
    Ok((m.picks.iter().filter(|p| p.is_u64()).count(), m.quiz.len()))
}

pub fn chapter(x: &Cx, info: &Info, unit: &str) -> Rpc {
    let n: usize = unit.trim_start_matches("ch").parse().unwrap_or(1);
    let list = chapters(x, id_of(&info.key))?;
    let c = list.get(n - 1).ok_or_else(|| user("error.gone"))?;
    let state = info.unit(unit)?.state;
    Ok(json!({ "n": n, "state": state, "title": c.title, "art": c.art, "blocks": c.text.as_deref().map(ai::blocks).unwrap_or_default(), "error": state == Some("failed") }))
}

pub fn chapter_text(x: &Cx, course: &str, unit: &str) -> Out<String> {
    let n: usize = unit.trim_start_matches("ch").parse().unwrap_or(1);
    Ok(chapters(x, id_of(course))?.into_iter().nth(n - 1).and_then(|c| c.text).unwrap_or_default())
}

fn place(n: u64) -> String {
    (n + 1).to_string()
}

fn hits(m: &Made) -> usize {
    m.quiz.iter().zip(&m.picks).filter(|(q, p)| p.is_u64() && q["answer"] == **p).count()
}

fn all_picked(m: &Made) -> bool {
    !m.quiz.is_empty() && m.picks.iter().filter(|p| p.is_u64()).count() == m.quiz.len()
}

fn quiz_score(m: &Made) -> i64 {
    calc::share(hits(m), m.quiz.len()).round() as i64
}

pub fn quiz(x: &Cx, info: &Info) -> Rpc {
    let m = get(x, &info.key)?;
    let state = info.unit("quiz")?.state;
    let item = |(n, q): (usize, &Value)| {
        let picked = m.picks.get(n).and_then(Value::as_u64);
        let options: Vec<Value> = q["options"].as_array().into_iter().flatten().enumerate().map(|(i, o)| json!({ "id": place(i as u64), "text": o })).collect();
        let told = |v: Value| if picked.is_some() { v } else { Value::Null };
        json!({ "n": n, "ask": q["ask"], "options": options, "picked": picked.map(place), "answer": told(json!(place(q["answer"].as_u64().unwrap_or(0)))), "ok": picked.map(|p| q["answer"] == p), "why": told(q["why"].clone()) })
    };
    let done = all_picked(&m);
    let items: Vec<Value> = if state == Some("ready") { m.quiz.iter().enumerate().map(item).collect() } else { vec![] };
    Ok(json!({ "state": state, "error": state == Some("failed"), "items": items, "done": done, "score": done.then(|| quiz_score(&m)) }))
}

pub fn task(x: &Cx, course: &str) -> Out<Option<Task>> {
    let Some(t) = get(x, course)?.task else { return Ok(None) };
    let list = |k: &str| t[k].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect();
    Ok(Some(Task {
        title: s(&t, "title"),
        scene: s(&t, "scene"),
        todo: s(&t, "todo"),
        prompt: list("prompt"),
        goals: list("goals"),
        how: s(&t, "how"),
        first: s(&t, "first"),
        me: s(&t, "me"),
        ai: s(&t, "ai"),
        opening: s(&t, "opening"),
    }))
}

// ---------- writing a course ----------
pub fn start(x: &Cx, a: &Value) -> Rpc {
    let file = a["file"].as_i64();
    let mut topic = s(a, "topic");
    if topic.chars().count() > TOPIC {
        return Err(user("error.too_long"));
    }
    if let Some(id) = file {
        files::text(x, id)?.ok_or_else(|| user("error.file_kind"))?;
        if topic.is_empty() {
            let name = s(&files::view(x, id)?, "name");
            topic = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem).to_string();
        }
    }
    if topic.is_empty() {
        return Err(user("error.nothing"));
    }
    let way = Some(s(a, "way")).filter(|w| ["brief", "deep", "custom"].contains(&w.as_str())).unwrap_or_else(|| "brief".into());
    let prefs = if a["prefs"].is_object() { a["prefs"].clone() } else { json!({}) };
    topics::used(x, "learn", &topic)?;
    x.c.execute("INSERT INTO made (topic, way, prefs, file, lang, at, person) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", (&topic, &way, prefs.to_string(), file, &x.env.lang, x.now, ai::clip(&s(a, "person"), ai::PERSON)))?;
    let id = x.c.last_insert_rowid();
    for n in 1..=CHAPTERS {
        x.c.execute("INSERT INTO chapters (made, n) VALUES (?1, ?2)", (id, n as i64))?;
    }
    let course = format!("m{id}");
    learn::join(x, &course)?;
    write(x, &course, "all")?;
    Ok(json!({ "key": course }))
}

/// Starts what is missing. `what`: `all`, a chapter by its number (written anew when it is there), `quiz` or `task`.
fn write(x: &Cx, course: &str, what: &str) -> Out<()> {
    let m = get(x, course)?;
    let source = match m.file {
        Some(id) => ai::clip(&files::text(x, id)?.unwrap_or_default(), SOURCE),
        None => String::new(),
    };
    let plan = Plan { lang: &m.lang, topic: &m.topic, way: &m.way, prefs: &m.prefs, file: &source };
    let list = chapters(x, m.id)?;
    if list.iter().any(|c| c.title.is_empty()) {
        return outline(x, m.id, ai::outline(&plan).in_work_of(&m.person), &m.lang);
    }
    let chapters: Value = list.iter().map(|c| json!({ "title": c.title, "covers": c.covers })).collect();
    for (i, c) in list.iter().enumerate() {
        let n = i + 1;
        if what == n.to_string() || c.text.is_none() && matches!(what, "all" | "quiz") {
            chapter_job(x, m.id, n, ai::chapter(&plan, &m.title, &chapters, n).in_work_of(&m.person), &m.lang)?;
        }
    }
    if matches!(what, "quiz") || what == "all" && m.quiz.is_empty() {
        quiz_job(x, &m)?;
    }
    if what == "task" || what == "all" && m.task.is_none() {
        let (id, lang) = (m.id, m.lang.clone());
        jobs::start(x, &key(id, "task"), "task", ai::made_task(&plan, &m.title, &chapters).in_work_of(&m.person), Box::new(move |x, v| {
            x.c.execute("UPDATE made SET task = ?2 WHERE id = ?1", (id, ai::read_made_task(v, &lang)?.to_string()))?;
            Ok(())
        }))?;
    }
    Ok(())
}

fn outline(x: &Cx, id: i64, ask: jobs::Ask, lang: &str) -> Out<()> {
    let lang = lang.to_string();
    jobs::start(x, &key(id, "outline"), "outline", ask, Box::new(move |x, v| {
        let o = ai::read_outline(v, &lang)?;
        x.c.execute("UPDATE made SET title = ?2, about = ?3 WHERE id = ?1", (id, o.title, o.about))?;
        for (i, (title, covers, art)) in o.chapters.iter().enumerate() {
            x.c.execute("UPDATE chapters SET title = ?3, covers = ?4, art = ?5 WHERE made = ?1 AND n = ?2", (id, i as i64 + 1, title, covers, art))?;
        }
        write(x, &format!("m{id}"), "all")
    }))
}

fn chapter_job(x: &Cx, id: i64, n: usize, ask: jobs::Ask, lang: &str) -> Out<()> {
    let lang = lang.to_string();
    jobs::start(x, &key(id, &n.to_string()), "chapter", ask, Box::new(move |x, v| {
        x.c.execute("UPDATE chapters SET text = ?3 WHERE made = ?1 AND n = ?2", (id, n as i64, ai::read_chapter(v, &lang)?))?;
        let m = get(x, &format!("m{id}"))?;
        if m.quiz.is_empty() { quiz_job(x, &m) } else { Ok(()) }
    }))
}

/// The questions are written once all four chapters are there.
fn quiz_job(x: &Cx, m: &Made) -> Out<()> {
    let texts: Vec<String> = chapters(x, m.id)?.into_iter().filter_map(|c| Some(format!("## {}\n{}", c.title, c.text?))).collect();
    if texts.len() < CHAPTERS {
        return Ok(());
    }
    let (id, lang) = (m.id, m.lang.clone());
    jobs::start(x, &key(id, "quiz"), "quiz", ai::quiz(&lang, &m.title, &texts.join("\n\n")), Box::new(move |x, v| {
        x.c.execute("UPDATE made SET quiz = ?2, picks = '[]' WHERE id = ?1", (id, ai::read_quiz(v, &lang)?.to_string()))?;
        tell(x, &format!("m{id}"))
    }))
}

/// Says once that a course is ready to read, unless the person is looking at it.
fn tell(x: &Cx, course: &str) -> Out<()> {
    let m = get(x, course)?;
    let seen = lock(&x.app.seen).clone();
    let looking = seen.course == course && seen.state - seen.unit < 2000 && x.now - seen.asked < 4000;
    if !m.told && !looking {
        x.app.host.notify("notice.made", json!({ "title": m.title() }));
    }
    x.c.execute("UPDATE made SET told = 1 WHERE id = ?1", [m.id])?;
    Ok(())
}

pub fn retry(x: &Cx, a: &Value) -> Rpc {
    let what = a["what"].as_i64().map_or_else(|| s(a, "what"), |n| n.to_string());
    if !["all", "1", "2", "3", "4", "quiz", "task"].contains(&what.as_str()) {
        return Err(user("error.bad_value"));
    }
    write(x, &s(a, "course"), &what)?;
    Ok(json!({}))
}

// ---------- learning from it ----------
pub fn read(x: &Cx, a: &Value) -> Rpc {
    let course = s(a, "course");
    let m = get(x, &course)?;
    let n = a["n"].as_u64().unwrap_or(0) as usize;
    let list = chapters(x, m.id)?;
    let c = n.checked_sub(1).and_then(|i| list.get(i)).filter(|c| c.text.is_some()).ok_or_else(|| user("error.bad_value"))?;
    let unit = format!("ch{n}");
    if !c.read {
        x.c.execute("UPDATE chapters SET read_at = ?3 WHERE made = ?1 AND n = ?2", (m.id, n as i64, x.now))?;
    }
    if learn::rows(x, &course)?.get(&unit).is_none_or(|r| r.status != "done") {
        set_unit(x, &course, &unit, "done", None, false)?;
    }
    learn::join(x, &course)?;
    Ok(json!({ "next": if n < CHAPTERS { format!("ch{}", n + 1) } else { "quiz".into() } }))
}

pub fn pick(x: &Cx, a: &Value) -> Rpc {
    let course = s(a, "course");
    let mut m = get(x, &course)?;
    let n = a["n"].as_u64().unwrap_or(u64::MAX) as usize;
    let answer = m.quiz.get(n).ok_or_else(|| user("error.bad_value"))?["answer"].clone();
    m.picks.resize(m.quiz.len(), Value::Null);
    if m.picks[n].is_null() {
        let option = s(a, "option").parse::<u64>().ok().filter(|o| (1..=4).contains(o)).ok_or_else(|| user("error.bad_value"))?;
        m.picks[n] = json!(option - 1);
        x.c.execute("UPDATE made SET picks = ?2 WHERE id = ?1", (m.id, json!(m.picks).to_string()))?;
        let done = all_picked(&m);
        set_unit(x, &course, "quiz", if done { "done" } else { "doing" }, done.then(|| quiz_score(&m) as f64), false)?;
    }
    Ok(json!({ "ok": m.picks[n] == answer }))
}

pub fn again(x: &Cx, a: &Value) -> Rpc {
    let course = s(a, "course");
    let m = get(x, &course)?;
    let mix = |q: &Value| {
        let order = calc::shuffled(4, calc::dice());
        let answer = order.iter().position(|i| q["answer"] == *i).unwrap_or(0);
        json!({ "ask": q["ask"], "options": order.iter().map(|i| &q["options"][*i]).collect::<Vec<_>>(), "answer": answer, "why": q["why"] })
    };
    x.c.execute("UPDATE made SET picks = '[]', quiz = ?2 WHERE id = ?1", (m.id, m.quiz.iter().map(mix).collect::<Value>().to_string()))?;
    set_unit(x, &course, "quiz", "doing", None, false)?;
    Ok(json!({}))
}

pub fn delete(x: &Cx, a: &Value) -> Rpc {
    let course = s(a, "course");
    let id = get(x, &course)?.id;
    remove(x, id)?;
    Ok(json!({}))
}

pub fn remove(x: &Cx, id: i64) -> Out<()> {
    let course = format!("m{id}");
    x.c.execute("DELETE FROM jobs WHERE key IN (SELECT 'sub:' || id FROM subs WHERE course = ?1)", [&course])?;
    for part in ["outline", "1", "2", "3", "4", "quiz", "task"] {
        jobs::forget(x, &key(id, part))?;
    }
    let mut held: Vec<i64> = all(x.c, "SELECT file FROM subs WHERE course = ?1 AND file IS NOT NULL", [&course], |r| r.get(0))?;
    held.extend(one(x.c, "SELECT file FROM made WHERE id = ?1", [id], |r| r.get::<_, Option<i64>>(0))?.flatten());
    practice::remove_of(x, &course)?;
    learn::wipe(x, &course)?;
    x.c.execute("DELETE FROM chapters WHERE made = ?1", [id])?;
    x.c.execute("DELETE FROM made WHERE id = ?1", [id])?;
    held.into_iter().try_for_each(|f| files::remove(x, f))
}
