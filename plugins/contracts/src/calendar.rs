//! Dates of contracts, events and holidays between two days.
use crate::app::Cx;
use crate::rpc::{Rpc, s, user};
use crate::{alerts, contracts, dates, filter, holidays};
use serde_json::{Value, json};

/// Days that can be asked for at once.
const MOST: i64 = 800;

pub fn call(x: &Cx, a: &Value) -> Rpc {
    let (Some(from), Some(to)) = (dates::parse(&s(a, "from")), dates::parse(&s(a, "to"))) else { return Err(user("error.date_bad")) };
    if !(0..=MOST).contains(&dates::left(from, to)) {
        return Err(user("error.bad_value"));
    }
    let keys: Vec<&str> = a["keys"].as_array().map_or(vec!["ends"], |k| k.iter().filter_map(Value::as_str).collect());
    let folder = a["folder"].as_i64();
    let mut events = vec![];
    for c in contracts::all(x)? {
        if c.state != "ok" || folder.is_some() && !filter::in_folder(x, folder, &c) || !a["filter"].is_null() && !filter::fits(x, &a["filter"], &c) {
            continue;
        }
        for key in &keys {
            if let Some(date) = alerts::date_of(&c, key).filter(|d| (from..=to).contains(d)) {
                events.push(json!({ "date": dates::iso(date), "key": key, "contract": c.id, "name": c.name }));
            }
        }
    }
    for e in alerts::list(x)?.iter().filter(|e| e.kind == "event") {
        if dates::parse(&s(&e.plan, "date")).is_some_and(|d| (from..=to).contains(&d)) {
            events.push(json!({ "date": e.plan["date"], "key": "event", "alert": e.id, "name": e.plan["name"] }));
        }
    }
    events.sort_by_key(|e| (s(e, "date"), s(e, "name")));
    Ok(json!({ "events": events, "holidays": holidays::between(x, from, to)? }))
}
