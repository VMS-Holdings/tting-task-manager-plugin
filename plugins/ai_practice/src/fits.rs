//! Holds the arguments of a call against what the tool says it takes, down to the last field.
use crate::rpc::{Fault, Out, USER_ERROR};
use crate::tools::TIME;
use chrono::{NaiveDate, NaiveTime};
use serde_json::Value;

fn is(v: &Value, kind: &str) -> bool {
    match kind {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "integer" => v.is_i64(),
        "boolean" => v.is_boolean(),
        _ => v.is_string(),
    }
}

fn called(kind: &str) -> &'static str {
    match kind {
        "object" => "an object",
        "array" => "a list",
        "integer" => "a whole number",
        "boolean" => "true or false",
        _ => "a text",
    }
}

fn exact<T>(read: chrono::ParseResult<T>, text: &str, len: usize) -> bool {
    read.is_ok() && text.len() == len
}

/// What `v` should have been instead, or nothing when it is that.
fn wrong(schema: &Value, v: &Value) -> Option<String> {
    let kinds: Vec<&str> = schema["type"].as_str().into_iter().chain(schema["type"].as_array().into_iter().flatten().filter_map(Value::as_str)).collect();
    if !kinds.iter().any(|k| is(v, k)) {
        return Some(kinds.iter().map(|k| called(k)).collect::<Vec<_>>().join(" or "));
    }
    if let Some(of) = schema["enum"].as_array().filter(|of| !of.contains(v)) {
        return Some(format!("one of: {}", of.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")));
    }
    if let Some(text) = v.as_str() {
        let most = schema["maxLength"].as_u64().filter(|most| text.chars().count() as u64 > *most);
        return match schema["format"].as_str().or(schema["pattern"].as_str()) {
            Some("date") if !exact(NaiveDate::parse_from_str(text, "%Y-%m-%d"), text, 10) => Some("a real day as YYYY-MM-DD".into()),
            Some(TIME) if !exact(NaiveTime::parse_from_str(text, "%H:%M"), text, 5) => Some("a time as HH:MM".into()),
            _ => most.map(|most| format!("at most {most} characters")),
        };
    }
    let range = |least: &str, most: &str| (schema[least].as_i64().unwrap_or(i64::MIN), schema[most].as_i64().unwrap_or(i64::MAX));
    if let Some(n) = v.as_i64() {
        let (least, most) = range("minimum", "maximum");
        return (!(least..=most).contains(&n)).then(|| if most == i64::MAX { format!("a whole number from {least}") } else { format!("a whole number from {least} to {most}") });
    }
    let (least, most) = range("minItems", "maxItems");
    v.as_array().filter(|list| !(least..=most).contains(&(list.len() as i64))).map(|_| format!("a list of {least} to {most}"))
}

/// `at` names the place in the arguments.
pub fn fits(schema: &Value, v: &Value, at: &str) -> Out<()> {
    let no = |text: String| Err(Fault(USER_ERROR, format!("{text}. Nothing was done.")));
    if let Some(what) = wrong(schema, v) {
        return no(format!("{at} must be {what}"));
    }
    if let (Some(list), Some(_)) = (v.as_array(), schema["items"].as_object()) {
        return list.iter().try_for_each(|x| fits(&schema["items"], x, &format!("each of {at}")));
    }
    let (Some(given), Some(props)) = (v.as_object(), schema["properties"].as_object()) else { return Ok(()) };
    for (k, x) in given.iter().filter(|(_, x)| !x.is_null()) {
        let Some(own) = props.get(k) else {
            let takes = props.keys().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ");
            return no(format!("{at} does not take `{k}`. It takes: {}", if takes.is_empty() { "nothing" } else { &takes }));
        };
        fits(own, x, &format!("`{k}`"))?;
    }
    match schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| v[*k].is_null()) {
        Some(k) => no(format!("{at} needs `{k}`")),
        None => Ok(()),
    }
}
