//! The helper beside a unit: explains, sums up, asks a question and answers. One talk for each unit, new after three hours.
use crate::ai;
use crate::app::Cx;
use crate::db::one;
use crate::jobs;
use crate::learn::{self, here};
use crate::rpc::{Out, Rpc, s, user};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const HOURS_3: i64 = 3 * 3_600_000;
/// A shorter unit has nothing to help with.
const LEAST: usize = 200;
const WORDS: usize = 2000;
/// How much of the talk the model sees again.
const KEPT: usize = 12;

fn key(course: &str, unit: &str) -> String {
    format!("helper:{course}:{unit}")
}

fn parts(key: &str) -> (&str, &str) {
    key.trim_start_matches("helper:").split_once(':').unwrap_or_default()
}

/// (messages, words that go back to the box)
fn talk(x: &Cx, course: &str, unit: &str) -> Out<(Vec<Value>, Option<String>)> {
    let row = |r: &rusqlite::Row<'_>| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get::<_, i64>(2)?));
    let kept = one(x.c, "SELECT msgs, back, at FROM helper WHERE course = ?1 AND unit = ?2", (course, unit), row)?;
    Ok(kept.filter(|(_, _, at)| x.now - at <= HOURS_3).map(|(msgs, back, _)| (serde_json::from_str(&msgs).unwrap_or_default(), back)).unwrap_or_default())
}

fn put(x: &Cx, course: &str, unit: &str, msgs: &[Value], back: Option<&str>) -> Out<()> {
    x.c.execute("INSERT OR REPLACE INTO helper (course, unit, msgs, back, at) VALUES (?1, ?2, ?3, ?4, ?5)", (course, unit, json!(msgs).to_string(), back, x.now))?;
    Ok(())
}

pub fn forget(x: &Cx, course: &str) -> Out<()> {
    x.c.execute("DELETE FROM helper WHERE course = ?1", [course])?;
    x.c.execute("DELETE FROM jobs WHERE substr(key, 1, length(?1)) = ?1", [key(course, "")])?;
    Ok(())
}

/// A question as the screen may see it: the answer comes only once it was answered right.
fn shown(m: &Value) -> Value {
    if m["who"] == "me" {
        return m.clone();
    }
    let q = &m["q"];
    let id = |n: &Value| (n.as_u64().unwrap_or(0) + 1).to_string();
    let question = q.is_object().then(|| {
        let options: Vec<Value> = q["options"].as_array().into_iter().flatten().enumerate().map(|(i, o)| json!({ "id": (i + 1).to_string(), "text": o })).collect();
        let right = q["right"].as_array().map(Vec::as_slice).unwrap_or_default();
        let told = |v: Value| if q["ok"] == true { v } else { Value::Null };
        json!({ "ask": q["ask"], "many": right.len() > 1, "options": options, "picked": q["picked"], "ok": q["ok"], "answer": told(right.iter().map(id).collect()), "why": told(q["why"].clone()) })
    });
    json!({ "who": "ai", "kind": m["kind"], "blocks": ai::blocks(m["text"].as_str().unwrap_or_default()), "q": question })
}

pub fn view(x: &Cx, a: &Value) -> Rpc {
    let (info, unit) = here(x, a)?;
    let words = learn::words(x, &info, &unit)?;
    let (msgs, back) = talk(x, &info.key, &unit)?;
    let job = jobs::of(x, &key(&info.key, &unit))?;
    let busy = job.as_ref().is_some_and(|j| j.running());
    Ok(json!({ "rev": crate::db::rev(x.c)?, "ok": words.chars().count() >= LEAST, "busy": busy, "slow": busy && job.as_ref().is_some_and(|j| j.slow), "error": job.is_some() && !busy,
        "back": back, "msgs": msgs.iter().map(shown).collect::<Vec<_>>() }))
}

/// What was said, in words for the model.
fn said(msgs: &[Value]) -> Vec<(String, String)> {
    let one = |m: &Value| {
        let text = if m["q"].is_object() { &m["q"]["ask"] } else if m["text"] == "" { &m["kind"] } else { &m["text"] };
        (s(m, "who"), text.as_str().unwrap_or_default().to_string())
    };
    msgs[msgs.len().saturating_sub(KEPT)..].iter().map(one).collect()
}

pub fn ask(x: &Cx, a: &Value) -> Rpc {
    let (info, unit) = here(x, a)?;
    let kind = s(a, "kind");
    let text = if kind == "free" { s(a, "text") } else { String::new() };
    if !["simple", "short", "quiz", "free"].contains(&kind.as_str()) {
        return Err(user("error.bad_value"));
    }
    if kind == "free" && text.is_empty() {
        return Err(user("error.nothing"));
    }
    if text.chars().count() > WORDS {
        return Err(user("error.too_long"));
    }
    let words = learn::words(x, &info, &unit)?;
    if words.chars().count() < LEAST {
        return Err(user("error.bad_value"));
    }
    let key = key(&info.key, &unit);
    if jobs::running(x, &key)? {
        return Err(user("error.busy"));
    }
    let (mut msgs, _) = talk(x, &info.key, &unit)?;
    let u = info.unit(&unit)?;
    let ask = ai::help(&x.env.lang, &u.title, &words, u.kind == "task", &kind, &text, &said(&msgs));
    msgs.push(json!({ "who": "me", "kind": kind, "text": text }));
    put(x, &info.key, &unit, &msgs, None)?;
    let (course, lang) = (info.key.clone(), x.env.lang.clone());
    jobs::start(x, &key, "help", ask, Box::new(move |x, v| {
        let answer = if kind == "quiz" {
            json!({ "who": "ai", "kind": kind, "text": "", "q": ai::read_help_quiz(v, &lang)? })
        } else {
            json!({ "who": "ai", "kind": kind, "text": ai::read_help(v)?, "q": null })
        };
        let (mut msgs, _) = talk(x, &course, &unit)?;
        msgs.push(answer);
        put(x, &course, &unit, &msgs, None)
    }))?;
    Ok(json!({}))
}

/// A question that got no answer leaves the talk, and its words go back to the box.
pub fn lost(x: &Cx, key: &str) -> Out<()> {
    let (course, unit) = parts(key);
    let (mut msgs, _) = talk(x, course, unit)?;
    let back = msgs.pop_if(|m| m["who"] == "me").map(|m| s(&m, "text")).filter(|t| !t.is_empty());
    put(x, course, unit, &msgs, back.as_deref())
}

pub fn answer(x: &Cx, a: &Value) -> Rpc {
    let (info, unit) = here(x, a)?;
    let (mut msgs, back) = talk(x, &info.key, &unit)?;
    let n = a["n"].as_u64().unwrap_or(u64::MAX) as usize;
    let q = msgs.get_mut(n).map(|m| &mut m["q"]).filter(|q| q.is_object()).ok_or_else(|| user("error.gone"))?;
    let picked: BTreeSet<u64> = a["picked"].as_array().into_iter().flatten().filter_map(|p| p.as_str()?.parse().ok()).filter(|p| (1..=4).contains(p)).collect();
    if picked.is_empty() {
        return Err(user("error.bad_value"));
    }
    if q["ok"] != true {
        let right: BTreeSet<u64> = q["right"].as_array().into_iter().flatten().filter_map(Value::as_u64).map(|p| p + 1).collect();
        q["ok"] = json!(picked == right);
        q["picked"] = picked.iter().map(u64::to_string).collect();
        put(x, &info.key, &unit, &msgs, back.as_deref())?;
    }
    Ok(json!({}))
}

pub fn clear(x: &Cx, a: &Value) -> Rpc {
    let (course, unit) = (s(a, "course"), s(a, "unit"));
    jobs::forget(x, &key(&course, &unit))?;
    x.c.execute("DELETE FROM helper WHERE course = ?1 AND unit = ?2", (course, unit))?;
    Ok(json!({}))
}

/// Stopping is not a failure: the words go back and nothing is said about it.
pub fn stop(x: &Cx, a: &Value) -> Rpc {
    let key = key(&s(a, "course"), &s(a, "unit"));
    jobs::stop(x, &key)?;
    jobs::forget(x, &key)?;
    Ok(json!({}))
}
