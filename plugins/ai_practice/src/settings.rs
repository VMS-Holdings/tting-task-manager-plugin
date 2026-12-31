//! How the model writes courses for the person: what they chose last on the screen, kept with what else the screen remembers.
use crate::app::Cx;
use crate::db;
use crate::learn;
use crate::rpc::{Out, Rpc};
use serde_json::{Value, json};

fn kept(x: &Cx, key: &str) -> Out<Value> {
    Ok(db::setting(x.c, "ui")?[key].take())
}

/// `prefs` holds only what the person has chosen.
pub fn writing(x: &Cx) -> Rpc {
    let (way, prefs) = (kept(x, "learn_way")?, kept(x, "prefs")?);
    Ok(json!({ "way": if way.is_string() { way } else { json!("brief") }, "prefs": if prefs.is_object() { prefs } else { json!({}) } }))
}

/// `given` over what was chosen before.
pub fn mixed(x: &Cx, given: &Value) -> Rpc {
    let mut prefs = writing(x)?["prefs"].take();
    for (k, v) in given.as_object().into_iter().flatten().filter(|(_, v)| !v.is_null()) {
        prefs[k] = v.clone();
    }
    Ok(prefs)
}

pub fn set_writing(x: &Cx, a: &Value) -> Rpc {
    let was = writing(x)?;
    if a["way"].is_string() {
        learn::remember(x, &json!({ "key": "learn_way", "value": a["way"] }))?;
    }
    if a["prefs"].is_object() {
        learn::remember(x, &json!({ "key": "prefs", "value": mixed(x, &a["prefs"])? }))?;
    }
    Ok(json!({ "now": writing(x)?, "was": was }))
}
