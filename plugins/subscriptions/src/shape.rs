//! Holds what a tool was given against its own schema, so that nothing it cannot use is dropped without a word.
use crate::rpc::{Fault, Out, USER_ERROR};
use serde_json::{Value, json};

pub fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

pub fn ticks<T: AsRef<str>>(of: impl IntoIterator<Item = T>) -> String {
    of.into_iter().map(|k| format!("`{}`", k.as_ref())).collect::<Vec<_>>().join(", ")
}

pub fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn is(v: &Value, kind: &str) -> bool {
    match kind {
        "null" => v.is_null(),
        "string" => v.is_string(),
        "number" => v.is_number(),
        "integer" => v.is_i64(),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        _ => v.is_object(),
    }
}

fn wanted(kind: &str) -> &str {
    match kind {
        "string" => "a text",
        "number" => "a number",
        "integer" => "a whole number",
        "boolean" => "true or false",
        "array" => "a list",
        "object" => "an object",
        other => other,
    }
}

/// `v` is all that was given to `what`, a tool or an action.
pub fn fits(schema: &Value, v: &Value, what: &str) -> Out<()> {
    value(schema, v, what, "")
}

/// `at` names the value in the answer: `` `subs[0].amount` ``. `path` is what stands before the name of a field in it.
fn value(schema: &Value, v: &Value, at: &str, path: &str) -> Out<()> {
    let kinds: Vec<&str> = schema["type"].as_str().into_iter().chain(schema["type"].as_array().into_iter().flatten().filter_map(Value::as_str)).collect();
    if !kinds.iter().any(|k| is(v, k)) {
        return Err(tell(format!("`{at}` must be {}", kinds.iter().map(|k| wanted(k)).collect::<Vec<_>>().join(" or "))));
    }
    if let Some(of) = schema["enum"].as_array().filter(|of| !of.contains(v)) {
        let words = of.iter().map(|x| x.as_str().map_or_else(|| x.to_string(), String::from)).collect::<Vec<_>>();
        return Err(tell(format!("`{at}` must be one of: {}", words.join(", "))));
    }
    if let (Some(n), Some(least), Some(most)) = (v.as_i64(), schema["minimum"].as_i64(), schema["maximum"].as_i64())
        && !(least..=most).contains(&n)
    {
        return Err(tell(format!("`{at}` must be from {least} to {most}")));
    }
    if let (Some(text), Some(most)) = (v.as_str(), schema["maxLength"].as_u64())
        && text.trim().chars().count() as u64 > most
    {
        return Err(tell(format!("`{at}` must have at most {most} characters")));
    }
    if let Some(list) = v.as_array() {
        let (few, many) = (schema["minItems"].as_u64().unwrap_or(0), schema["maxItems"].as_u64().unwrap_or(u64::MAX));
        if !(few..=many).contains(&(list.len() as u64)) {
            return Err(tell(format!("`{at}` must hold {few} to {many}")));
        }
        for (n, x) in list.iter().enumerate() {
            value(&schema["items"], x, &format!("{at}[{n}]"), &format!("{at}[{n}]."))?;
        }
    }
    let Some(given) = v.as_object() else { return Ok(()) };
    let props = &schema["properties"];
    for (k, x) in given {
        let Some(of) = props.get(k) else {
            let takes: Vec<&String> = props.as_object().into_iter().flatten().map(|p| p.0).filter(|k| *k != "action").collect();
            return Err(tell(if takes.is_empty() { format!("`{at}` takes nothing, not `{k}`") } else { format!("`{at}` does not take `{k}`. It takes: {}", ticks(takes)) }));
        };
        value(of, x, &format!("{path}{k}"), &format!("{path}{k}."))?;
    }
    let empty = |k: &str| given.get(k).is_none_or(|v| v.as_str().is_some_and(|s| s.trim().is_empty()) || v.as_object().is_some_and(serde_json::Map::is_empty));
    match schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| empty(k)) {
        Some(k) => Err(tell(format!("`{at}` needs `{k}`"))),
        None => Ok(()),
    }
}
