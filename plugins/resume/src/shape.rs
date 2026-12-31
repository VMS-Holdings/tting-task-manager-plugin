//! Holds what a tool was given against its own schema, so that nothing it cannot use is dropped without a word.
use crate::rpc::{Fault, Out, USER_ERROR};
use serde_json::{Map, Value, json};

/// An error for the assistant, in plain English.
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
        "integer" => v.is_i64(),
        "number" => v.is_number(),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        _ => v.is_object(),
    }
}

fn wanted(kind: &str) -> &str {
    match kind {
        "string" => "text",
        "integer" => "a whole number",
        "number" => "a number",
        "boolean" => "true or false",
        "array" => "a list",
        "object" => "an object",
        other => other,
    }
}

/// `at` names the value in the answer: `` `events[0].start` ``.
pub fn fits(schema: &Value, v: &Value, at: &str) -> Out<()> {
    let kinds: Vec<&str> = schema["type"].as_str().into_iter().chain(schema["type"].as_array().into_iter().flatten().filter_map(Value::as_str)).collect();
    if !kinds.iter().any(|k| is(v, k)) {
        return Err(tell(format!("`{at}` must be {}", kinds.iter().map(|k| wanted(k)).collect::<Vec<_>>().join(" or "))));
    }
    if let Some(of) = schema["enum"].as_array().filter(|of| !of.contains(v)) {
        return Err(tell(format!("`{at}` must be one of: {}", of.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "))));
    }
    let (least, most) = (&schema["minimum"], &schema["maximum"]);
    if v.as_f64().is_some_and(|n| least.as_f64().is_some_and(|l| n < l) || most.as_f64().is_some_and(|m| n > m)) {
        return Err(tell(if most.is_null() { format!("`{at}` must be {least} or more") } else { format!("`{at}` must be from {least} to {most}") }));
    }
    if let Some(list) = v.as_array() {
        let (few, many) = (schema["minItems"].as_u64().unwrap_or(0), schema["maxItems"].as_u64().unwrap_or(u64::MAX));
        if !(few..=many).contains(&(list.len() as u64)) {
            return Err(tell(format!("`{at}` must hold {few} to {many}")));
        }
        return list.iter().enumerate().try_for_each(|(n, x)| fits(&schema["items"], x, &format!("{at}[{n}]")));
    }
    let Some(given) = v.as_object() else { return Ok(()) };
    if schema["additionalProperties"].is_object() {
        return given.iter().try_for_each(|(k, x)| fits(&schema["additionalProperties"], x, &format!("{at}.{k}")));
    }
    fields(schema, given, at, &format!("{at}."))
}

/// The same for the fields of an object, which are named `<path><field>`.
pub fn fields(schema: &Value, given: &Map<String, Value>, what: &str, path: &str) -> Out<()> {
    let props = schema["properties"].as_object();
    let known = |k: &str| props.and_then(|p| p.get(k));
    if let Some(k) = given.keys().find(|k| known(k).is_none()) {
        let takes = props.into_iter().flat_map(Map::keys).collect::<Vec<_>>();
        return Err(tell(if takes.is_empty() { format!("`{what}` takes nothing, not `{k}`") } else { format!("`{what}` does not take `{k}`. It takes: {}", ticks(takes)) }));
    }
    if let Some(k) = schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| given.get(*k).is_none_or(Value::is_null)) {
        return Err(tell(format!("`{what}` needs `{k}`")));
    }
    // Null for a field that may be left out is the same as leaving it out.
    given.iter().filter(|(_, v)| !v.is_null()).try_for_each(|(k, v)| known(k).map_or(Ok(()), |schema| fits(schema, v, &format!("{path}{k}"))))
}
