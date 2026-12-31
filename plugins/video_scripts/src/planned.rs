//! What the Content calendar plugin has planned, offered as ideas. Nothing is saved until the person takes it.
use crate::common::{self, TITLE, clip};
use crate::ideas::{self, New};
use crate::channels;
use chrono::{Duration, SecondsFormat, Utc};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db, now_ms};
use std::collections::HashSet;

pub const PLUGIN: &str = "content_calendar";
const METHOD: &str = "content_calendar_planned_posts";
const DAYS: i64 = 90;
/// The words the app refuses with, and what a process without an app says.
const NOT_THERE: [&str; 6] = ["is not running", "requires.plugins", "is not in range", "does not provide", "method not found", "not in the app"];
/// The setting that keeps the last answer.
const KEPT: &str = "planned";

/// Posts with a title, as they came. None when the answer is not what the call promises.
fn rows(answer: &Value) -> Option<Vec<Value>> {
    let one = |v: &Value| {
        let title = v["title"].as_str().map(str::trim).filter(|t| !t.is_empty())?;
        let id = v["id"].as_str().map(String::from).or_else(|| v["id"].as_i64().map(|n| n.to_string()))?;
        Some(json!({ "id": clip(&id, ideas::OTHER_ID), "title": clip(title, TITLE), "at": v["at"].as_str()?, "channels": v["channels"].as_array()? }))
    };
    Some(answer["result"]["dates"].as_array()?.iter().filter_map(one).collect())
}

/// Ids of the posts that are ideas already.
pub fn taken(c: &Connection) -> Out<HashSet<String>> {
    Ok(db::all(c, "SELECT other_id FROM ideas WHERE other_plugin = ?1 AND other_id <> ''", [PLUGIN], |r| r.get(0))?.into_iter().collect())
}

pub fn list(app: &App) -> Rpc {
    let now = Utc::now();
    let moment = |days: i64| (now + Duration::days(days)).to_rfc3339_opts(SecondsFormat::Secs, true);
    let answer = app.host.plugin(PLUGIN, METHOD, json!({ "from": moment(0), "to": moment(DAYS) })).and_then(|v| rows(&v).ok_or_else(|| "not the answer it promises".into()));
    let c = app.db()?;
    let (state, all, read_on) = match answer {
        Ok(all) => {
            db::put_setting(&c, KEPT, &json!({ "rows": all, "read_on": now_ms() }))?;
            ("ok", all, Value::Null)
        }
        Err(e) if NOT_THERE.iter().any(|w| e.contains(w)) => {
            db::put_setting(&c, KEPT, &Value::Null)?;
            ("none", vec![], Value::Null)
        }
        Err(e) => {
            eprintln!("{PLUGIN} not read: {e}");
            let kept = db::setting(&c, KEPT)?;
            ("late", kept["rows"].as_array().cloned().unwrap_or_default(), kept["read_on"].clone())
        }
    };
    let taken = taken(&c)?;
    let left: Vec<Value> = all.into_iter().filter(|r| !taken.contains(r["id"].as_str().unwrap_or_default())).collect();
    Ok(json!({ "state": state, "rows": left, "read_on": read_on }))
}

/// Adds the chosen ones of the list last read.
pub fn take(app: &App, c: &Connection, args: &Value) -> Rpc {
    let chosen: Vec<&str> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if chosen.is_empty() || chosen.len() > 500 {
        return Err(common::wrong("`ids` must hold 1 to 500 ids of planned posts"));
    }
    let (kept, taken) = (db::setting(c, KEPT)?, taken(c)?);
    let mut all = vec![];
    for id in chosen {
        let row = kept["rows"].as_array().into_iter().flatten().find(|r| r["id"] == id).ok_or_else(|| user("error.calendar"))?;
        if !taken.contains(id) && all.iter().all(|i: &New| i.other.as_ref().is_none_or(|o| o.1 != id)) {
            all.push(New { title: row["title"].as_str().unwrap_or_default().into(), source: "calendar", other: Some((PLUGIN, id.into())), ..New::default() });
        }
    }
    let channel = channels::home(app, c, args)?;
    Ok(json!({ "ids": ideas::insert(c, channel, &all)? }))
}
