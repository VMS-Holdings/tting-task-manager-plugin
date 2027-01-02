//! Tests: one question after another, marked at the end. A test keeps a copy of its questions, so that it can be finished after the
//! plugin or the language changed.
use crate::app::Cx;
use crate::calc::{self, num};
use crate::catalog;
use crate::db::{all, one};
use crate::learn;
use crate::rpc::{Out, Rpc, user};
use crate::{ai, files};
use serde_json::{Map, Value, json};

const NEED: i64 = 2;
const WORDS: usize = 2000;

fn id(place: usize) -> String {
    (place + 1).to_string()
}

fn numbered(texts: impl Iterator<Item = String>) -> Value {
    texts.enumerate().map(|(i, text)| json!({ "id": id(i), "text": text })).collect()
}

/// A question of the course with its parts mixed: what the screen shows, and `answer`, `why` and how words are marked.
fn build(x: &Cx, at: &str, kind: &str) -> Value {
    let t = |k: &str| x.t(&format!("{at}.{k}"));
    let mut q = json!({ "type": kind, "options": [], "left": [], "right": [], "ask": t("ask"), "why": t("why") });
    let place = |order: &[usize], n: usize| id(order.iter().position(|o| *o == n).unwrap_or(0));
    match kind {
        "one" | "many" => {
            let order = calc::shuffled(4, calc::dice());
            q["options"] = numbered(order.iter().map(|o| t(["a", "b", "c", "d"][*o])));
            q["answer"] = if kind == "one" {
                json!(place(&order, 0))
            } else {
                let mut right = [place(&order, 0), place(&order, 1)];
                right.sort();
                json!(right)
            };
        }
        "match" => {
            let order = calc::shuffled(3, calc::dice());
            q["left"] = numbered((1..=3).map(|n| t(&format!("l{n}"))));
            q["right"] = numbered(order.iter().map(|o| t(&format!("r{}", o + 1))));
            q["answer"] = (0..3).map(|n| (id(n), json!(place(&order, n)))).collect::<Map<_, _>>().into();
        }
        "order" => {
            let order = std::iter::repeat_with(|| calc::shuffled(4, calc::dice())).find(|o| *o != [0, 1, 2, 3]).unwrap_or_default();
            q["options"] = numbered(order.iter().map(|o| t(&format!("s{}", o + 1))));
            q["answer"] = (0..4).map(|n| place(&order, n)).collect();
        }
        "blank" => {
            let accept = t("accept");
            q["answer"] = json!(accept.split('|').next().unwrap_or_default().trim());
            q["accept"] = json!(accept);
        }
        _ => {
            q["words"] = json!(t("words"));
            q["answer"] = json!(t("model"));
        }
    }
    q
}

pub fn questions(x: &Cx, course: &str, unit: &str) -> Vec<Value> {
    let kinds = catalog::get(course).and_then(|c| c.unit(unit)).map(|u| u.q.as_slice()).unwrap_or_default();
    kinds.iter().enumerate().map(|(i, kind)| build(x, &format!("course.{course}.{unit}.q{}", i + 1), kind)).collect()
}

/// An answer in the shape its question asks for. Nothing chosen and nothing written cannot be sent.
fn proper(q: &Value, answer: &Value) -> Out<Value> {
    let ids = |list: &Value| -> Vec<String> { list.as_array().into_iter().flatten().filter_map(|o| o["id"].as_str().map(String::from)).collect() };
    let options = ids(&q["options"]);
    let mut given: Vec<String> = answer.as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect();
    let known = |list: &[String]| list.iter().all(|g| options.contains(g));
    let fits = match q["type"].as_str().unwrap_or_default() {
        "one" => answer.as_str().is_some_and(|a| options.iter().any(|o| o == a)),
        "many" => {
            given.sort();
            given.dedup();
            return if !given.is_empty() && known(&given) { Ok(json!(given)) } else { Err(user("error.bad_value")) };
        }
        "order" => {
            let mut sorted = given.clone();
            sorted.sort();
            sorted == options
        }
        "match" => {
            let (left, right) = (ids(&q["left"]), ids(&q["right"]));
            left.iter().all(|l| answer[l].as_str().is_some_and(|r| right.iter().any(|o| o == r)))
        }
        _ => {
            let text = ai::clip(answer.as_str().unwrap_or_default(), WORDS);
            return if text.is_empty() { Err(user("error.nothing")) } else { Ok(json!(text)) };
        }
    };
    if fits { Ok(answer.clone()) } else { Err(user("error.bad_value")) }
}

pub fn right(q: &Value, answer: &Value) -> bool {
    let words = answer.as_str().unwrap_or_default();
    match q["type"].as_str().unwrap_or_default() {
        "blank" => calc::blank_ok(q["accept"].as_str().unwrap_or_default(), words),
        "short" => calc::word_points(q["words"].as_str().unwrap_or_default(), words) >= NEED,
        "match" => q["answer"].as_object().is_some_and(|m| m.iter().all(|(l, r)| answer[l] == *r)),
        _ => *answer == q["answer"],
    }
}

struct Test {
    id: i64,
    questions: Vec<Value>,
    answers: Vec<Value>,
    done_at: Option<i64>,
    score: Option<f64>,
    pass: bool,
}

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Test> {
    let list = |text: String| serde_json::from_str(&text).unwrap_or_default();
    Ok(Test { id: r.get(0)?, questions: list(r.get(1)?), answers: list(r.get(2)?), done_at: r.get(3)?, score: r.get(4)?, pass: r.get::<_, Option<bool>>(5)?.unwrap_or(false) })
}

const COLUMNS: &str = "id, questions, answers, done_at, score, pass";

fn open(x: &Cx, course: &str, unit: &str) -> Out<Option<Test>> {
    let sql = format!("SELECT {COLUMNS} FROM tests WHERE course = ?1 AND unit = ?2 AND done_at IS NULL ORDER BY id DESC LIMIT 1");
    Ok(one(x.c, &sql, (course, unit), row)?)
}

fn last(x: &Cx, course: &str, unit: &str) -> Out<Option<Test>> {
    let sql = format!("SELECT {COLUMNS} FROM tests WHERE course = ?1 AND unit = ?2 AND done_at IS NOT NULL ORDER BY done_at DESC, id DESC LIMIT 1");
    Ok(one(x.c, &sql, (course, unit), row)?)
}

/// What the screen may see of a question before the end.
fn shown(q: &Value) -> Value {
    json!({ "type": q["type"], "options": q["options"], "left": q["left"], "right": q["right"], "ask": q["ask"] })
}

pub fn view(x: &Cx, course: &str, unit: &str) -> Rpc {
    let run = open(x, course, unit)?.map(|t| {
        let n = t.answers.len();
        let seen = |(i, q): (usize, &Value)| {
            let mut v = shown(q);
            v["mine"] = t.answers.get(i).cloned().unwrap_or(Value::Null);
            v
        };
        json!({ "id": t.id, "n": n, "total": t.questions.len(), "questions": t.questions.iter().take(n + 1).enumerate().map(seen).collect::<Vec<_>>() })
    });
    let result = match last(x, course, unit)? {
        Some(t) => {
            let best: Option<f64> = one(x.c, "SELECT max(score) FROM tests WHERE course = ?1 AND unit = ?2", (course, unit), |r| r.get(0))?.flatten();
            let item = |(q, mine): (&Value, &Value)| json!({ "q": shown(q), "mine": mine, "answer": q["answer"], "ok": right(q, mine), "why": q["why"] });
            json!({ "id": t.id, "at": t.done_at, "score": t.score.map(num), "pass": t.pass, "best": best.map(num), "items": t.questions.iter().zip(&t.answers).map(item).collect::<Vec<_>>() })
        }
        None => Value::Null,
    };
    let count = catalog::get(course).and_then(|c| c.unit(unit)).map_or(0, |u| u.q.len());
    Ok(json!({ "count": count, "run": run, "result": result }))
}

/// The tests and the questions of the person's own courses.
pub fn list(x: &Cx) -> Out<Vec<Value>> {
    let mut rows = vec![];
    for key in learn::keys(x)? {
        let info = learn::info(x, &key)?;
        for u in info.units.iter().filter(|u| matches!(u.kind.as_str(), "test" | "quiz") && info.enrolled_at.is_some()) {
            let running = open(x, &key, &u.key)?.is_some();
            rows.push(json!({ "course": key, "course_title": info.title, "unit": u.key, "kind": u.kind, "status": u.status, "score": u.score.map(num), "open": u.open, "running": running }));
        }
    }
    Ok(rows)
}

/// The unit follows its tests: the best score counts, and one pass is enough.
pub fn settle(x: &Cx, course: &str, unit: &str) -> Out<()> {
    let sql = "SELECT max(score), max(pass), count(*), min(sample) FROM tests WHERE course = ?1 AND unit = ?2 AND done_at IS NOT NULL";
    let found = one(x.c, sql, (course, unit), |r| Ok((r.get::<_, Option<f64>>(0)?, r.get::<_, Option<bool>>(1)?, r.get::<_, i64>(2)?, r.get::<_, Option<bool>>(3)?)))?;
    match found {
        Some((score, pass, 1.., sample)) => learn::set_unit(x, course, unit, if pass == Some(true) { "done" } else { "failed" }, score, sample == Some(true)),
        _ => Ok(()),
    }
}

fn test_unit(x: &Cx, a: &Value) -> Out<(String, String)> {
    let (info, unit) = learn::here(x, a)?;
    let u = info.unit(&unit)?;
    if u.kind != "test" {
        return Err(user("error.bad_value"));
    }
    if !u.open {
        return Err(user("error.locked"));
    }
    Ok((info.key.clone(), unit))
}

pub fn start(x: &Cx, a: &Value) -> Rpc {
    let (course, unit) = test_unit(x, a)?;
    if let Some(t) = open(x, &course, &unit)? {
        return Ok(json!({ "id": t.id }));
    }
    let questions = questions(x, &course, &unit);
    if questions.is_empty() {
        return Err(user("error.gone"));
    }
    learn::join(x, &course)?;
    x.c.execute("INSERT INTO tests (course, unit, questions, at) VALUES (?1, ?2, ?3, ?4)", (&course, &unit, Value::from(questions).to_string(), x.now))?;
    let id = x.c.last_insert_rowid();
    if learn::rows(x, &course)?.get(&unit).is_none_or(|r| r.status == "none") {
        learn::set_unit(x, &course, &unit, "doing", None, false)?;
    }
    Ok(json!({ "id": id }))
}

/// Keeps the answer to question `n`. One that was already answered in another place stays as it is.
pub fn answer(x: &Cx, a: &Value) -> Rpc {
    let (course, unit) = test_unit(x, a)?;
    let sql = format!("SELECT {COLUMNS} FROM tests WHERE id = ?1 AND course = ?2 AND unit = ?3");
    let mut t = one(x.c, &sql, (a["id"].as_i64(), &course, &unit), row)?.ok_or_else(|| user("error.gone"))?;
    let n = a["n"].as_u64().unwrap_or(u64::MAX) as usize;
    if t.done_at.is_some() || n < t.answers.len() {
        return Ok(json!({ "done": t.done_at.is_some() }));
    }
    let q = t.questions.get(n).filter(|_| n == t.answers.len()).ok_or_else(|| user("error.bad_value"))?;
    t.answers.push(proper(q, &a["answer"])?);
    x.c.execute("UPDATE tests SET answers = ?2 WHERE id = ?1", (t.id, json!(t.answers).to_string()))?;
    let done = t.answers.len() == t.questions.len();
    if done {
        learn::join(x, &course)?;
        close(x, t.id, &t.questions, &t.answers, x.now)?;
        settle(x, &course, &unit)?;
    }
    Ok(json!({ "done": done }))
}

pub fn close(x: &Cx, id: i64, questions: &[Value], answers: &[Value], at: i64) -> Out<()> {
    let hits = questions.iter().zip(answers).filter(|(q, a)| right(q, a)).count();
    let all = questions.len();
    x.c.execute("UPDATE tests SET done_at = ?2, score = ?3, pass = ?4 WHERE id = ?1", (id, at, calc::share(hits, all), calc::passes(hits, all)))?;
    Ok(())
}

// ---------- the result on paper ----------
fn text_of(list: &Value, id: &Value) -> String {
    list.as_array().into_iter().flatten().find(|o| o["id"] == *id).and_then(|o| o["text"].as_str()).unwrap_or_default().to_string()
}

/// An answer in words.
fn said(q: &Value, answer: &Value) -> Vec<String> {
    match q["type"].as_str().unwrap_or_default() {
        "one" => vec![text_of(&q["options"], answer)],
        "many" => answer.as_array().into_iter().flatten().map(|a| text_of(&q["options"], a)).collect(),
        "order" => answer.as_array().into_iter().flatten().enumerate().map(|(i, a)| format!("{}. {}", i + 1, text_of(&q["options"], a))).collect(),
        "match" => q["left"].as_array().into_iter().flatten().map(|l| format!("{} → {}", l["text"].as_str().unwrap_or_default(), text_of(&q["right"], &answer[l["id"].as_str().unwrap_or_default()]))).collect(),
        _ => vec![answer.as_str().unwrap_or_default().to_string()],
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

const PAPER: &str = "body{font:15px/1.6 system-ui,sans-serif;color:#1b1c20;max-width:720px;margin:32px auto;padding:0 20px}h1{font-size:24px;margin:0 0 4px}.dim{color:#62656f}.score{font-size:32px;font-weight:700;margin:16px 0 0}section{border:1px solid #d9dbe1;border-radius:6px;padding:14px 18px;margin:14px 0;break-inside:avoid}h2{font-size:15px;margin:0 0 8px}dl{display:grid;grid-template-columns:auto 1fr;gap:4px 14px;margin:0}dt{color:#62656f}dd{margin:0}.good{color:#1c7f53}.bad{color:#c0342b}";

pub fn save(x: &Cx, a: &Value) -> Rpc {
    let (info, unit) = learn::here(x, a)?;
    let t = last(x, &info.key, &unit)?.ok_or_else(|| user("error.gone"))?;
    let title = format!("{} - {}", info.title, info.unit(&unit)?.title);
    let lines = |v: Vec<String>| v.iter().map(|l| escape(l)).collect::<Vec<_>>().join("<br>");
    let item = |(i, (q, mine)): (usize, (&Value, &Value))| {
        let ok = right(q, mine);
        format!(
            "<section><h2>{}. {} <span class=\"{}\">{}</span></h2><dl><dt>{}</dt><dd>{}</dd><dt>{}</dt><dd>{}</dd></dl><p>{}</p></section>",
            i + 1,
            escape(q["ask"].as_str().unwrap_or_default()),
            if ok { "good" } else { "bad" },
            escape(&x.t(if ok { "test.right" } else { "test.wrong" })),
            escape(&x.t("test.mine")),
            lines(said(q, mine)),
            escape(&x.t("test.answer")),
            lines(said(q, &q["answer"])),
            escape(q["why"].as_str().unwrap_or_default())
        )
    };
    let items: String = t.questions.iter().zip(&t.answers).enumerate().map(item).collect();
    let verdict = x.t(if t.pass { "task.pass" } else { "task.fail" });
    let html = format!(
        "<!doctype html><html lang=\"{}\"><meta charset=\"utf-8\"><title>{title}</title><style>{PAPER}</style><h1>{title}</h1><div class=\"dim\">{}</div><p class=\"score\">{}% <span class=\"{}\">{}</span></p>{items}</html>",
        x.env.lang,
        files::when(t.done_at.unwrap_or(x.now)),
        num(t.score.unwrap_or(0.0)),
        if t.pass { "good" } else { "bad" },
        escape(&verdict),
        title = escape(&title),
    );
    files::out(x, &title, "html", &html)
}

/// Every test of a course that has ended, for the course's unit to follow after some were removed.
pub fn units_with_tests(x: &Cx) -> Out<Vec<(String, String)>> {
    Ok(all(x.c, "SELECT DISTINCT course, unit FROM tests WHERE done_at IS NOT NULL", [], |r| Ok((r.get(0)?, r.get(1)?)))?)
}
