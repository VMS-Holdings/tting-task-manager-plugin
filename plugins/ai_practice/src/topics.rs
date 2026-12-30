//! What to practise: topics that come with the plugin, one of them by chance, and ones found for a job or an interest.
use crate::ai;
use crate::app::Cx;
use crate::calc;
use crate::db;
use crate::jobs;
use crate::practice::terms;
use crate::rpc::{Out, Rpc, s, user};
use serde_json::{Value, json};

const ALL: usize = 24;
const CHIPS: usize = 6;
const RECENT: usize = 6;
/// Topics found for an interest belong to one visit of the page.
const FOUND_MS: i64 = 10 * 60_000;
const CATS: [&str; 10] = ["basics", "mail", "doc", "meeting", "talk", "sheet", "sales", "account", "tech", "safety"];

fn kind_of(a: &Value) -> Out<String> {
    Some(s(a, "kind")).filter(|k| ["role", "learn", "drill", "story"].contains(&k.as_str())).ok_or_else(|| user("error.bad_value"))
}

/// (key, words)
fn ready(x: &Cx, kind: &str) -> Vec<(String, String)> {
    (1..=ALL).filter_map(|n| Some((format!("t{n:02}"), x.maybe(&format!("topic.{kind}.t{n:02}"))?))).collect()
}

fn recent(x: &Cx, kind: &str) -> Out<Vec<String>> {
    Ok(serde_json::from_value(db::setting(x.c, &format!("recent.{kind}"))?).unwrap_or_default())
}

/// Topics not used lately, in a new order each time.
fn drawn(x: &Cx, kind: &str) -> Out<Vec<String>> {
    let recent = recent(x, kind)?;
    let list: Vec<String> = ready(x, kind).into_iter().filter(|(k, _)| !recent.contains(k)).map(|(_, t)| t).collect();
    Ok(calc::shuffled(list.len(), calc::dice()).into_iter().map(|i| list[i].clone()).collect())
}

/// Remembers a topic that came with the plugin, so that it does not come up again at once.
pub fn used(x: &Cx, kind: &str, topic: &str) -> Out<()> {
    db::put_setting(x.c, &format!("found.{kind}"), &Value::Null)?;
    let Some((key, _)) = ready(x, kind).into_iter().find(|(_, t)| t == topic) else { return Ok(()) };
    let mut list = recent(x, kind)?;
    list.retain(|k| *k != key);
    list.insert(0, key);
    list.truncate(RECENT);
    Ok(db::put_setting(x.c, &format!("recent.{kind}"), &json!(list))?)
}

pub fn view(x: &Cx, a: &Value) -> Rpc {
    let kind = kind_of(a)?;
    let mut chips = drawn(x, &kind)?;
    chips.truncate(CHIPS);
    let found = db::setting(x.c, &format!("found.{kind}"))?;
    let fresh = found["topics"].is_array() && x.now - found["at"].as_i64().unwrap_or(0) < FOUND_MS;
    let found = fresh.then(|| json!({ "topics": found["topics"], "by": found["by"], "about": found["about"] }));
    Ok(json!({ "rev": db::rev(x.c)?, "chips": chips, "busy": jobs::running(x, &format!("topics:{kind}"))?, "found": found }))
}

pub fn lucky(x: &Cx, a: &Value) -> Rpc {
    let topic = drawn(x, &kind_of(a)?)?.into_iter().next().ok_or_else(|| user("error.failed"))?;
    Ok(json!({ "topic": topic }))
}

fn put_found(x: &Cx, kind: &str, topics: &[String], by: &str, about: &str) -> Out<()> {
    Ok(db::put_setting(x.c, &format!("found.{kind}"), &json!({ "topics": topics, "by": by, "about": about, "at": x.now }))?)
}

pub fn find(x: &Cx, a: &Value) -> Rpc {
    let kind = kind_of(a)?;
    let about = ai::clip(&s(a, "text"), 200);
    if about.is_empty() {
        return Err(user("error.nothing"));
    }
    let key = format!("topics:{kind}");
    jobs::forget(x, &key)?;
    db::put_setting(x.c, &format!("found.{kind}"), &json!({ "about": about }))?;
    let lang = x.env.lang.clone();
    jobs::start(x, &key, "topics", ai::topics(&lang, &kind, &about), Box::new(move |x, v| put_found(x, &kind, &ai::read_topics(v, &lang)?, "ai", &about)))?;
    Ok(json!({}))
}

/// Without the model: topics that share a word with the interest, else the kinds of work.
pub fn lost(x: &Cx, kind: &str) -> Out<()> {
    jobs::forget(x, &format!("topics:{kind}"))?;
    let about = s(&db::setting(x.c, &format!("found.{kind}"))?, "about");
    let terms = terms(&about);
    let near: Vec<String> = ready(x, kind).into_iter().map(|(_, t)| t).filter(|t| terms.iter().any(|w| t.to_lowercase().contains(w))).take(CHIPS).collect();
    if near.is_empty() {
        return put_found(x, kind, &CATS.map(|c| x.t(&format!("cat.{c}"))), "cats", &about);
    }
    put_found(x, kind, &near, "ready", &about)
}
