//! Holds what a tool was given against its own schema, so that nothing it cannot use is dropped without a word.
use crate::rpc::{Fault, Out, USER_ERROR};
use serde_json::{Map, Value, json};

pub fn tell(text: impl Into<String>) -> Fault {
    Fault(USER_ERROR, text.into())
}

pub fn ticks<T: AsRef<str>>(of: impl IntoIterator<Item = T>) -> String {
    of.into_iter().map(|k| format!("`{}`", k.as_ref())).collect::<Vec<_>>().join(", ")
}

pub fn schema(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

fn kinds(schema: &Value) -> Vec<&str> {
    schema["type"].as_str().into_iter().chain(schema["type"].as_array().into_iter().flatten().filter_map(Value::as_str)).collect()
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

/// `at` names the value in the answer: `` `lines[0].quantity` ``.
fn fit(schema: &Value, v: &Value, at: &str) -> Out<Value> {
    let kinds = kinds(schema);
    if !kinds.iter().any(|k| is(v, k)) {
        return Err(tell(format!("`{at}` must be {}", kinds.iter().map(|k| wanted(k)).collect::<Vec<_>>().join(" or "))));
    }
    if let Some(of) = schema["enum"].as_array().filter(|of| !of.contains(v)) {
        return Err(tell(format!("`{at}` must be one of: {}", of.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "))));
    }
    let (least, most) = (schema["minimum"].as_f64(), schema["maximum"].as_f64());
    if v.as_f64().is_some_and(|n| least.is_some_and(|l| n < l) || most.is_some_and(|m| n > m)) {
        let least = &schema["minimum"];
        return Err(tell(most.map_or_else(|| format!("`{at}` must be {least} or more"), |m| format!("`{at}` must be from {least} to {m}"))));
    }
    if let Some(list) = v.as_array() {
        let (few, many) = (schema["minItems"].as_u64().unwrap_or(0), schema["maxItems"].as_u64().unwrap_or(u64::MAX));
        if !(few..=many).contains(&(list.len() as u64)) {
            return Err(tell(format!("`{at}` must hold {few} to {many}")));
        }
        return list.iter().enumerate().map(|(n, x)| fit(&schema["items"], x, &format!("{at}[{n}]"))).collect();
    }
    match v.as_object() {
        Some(given) => Ok(Value::Object(fields(schema, given, at, &format!("{at}."))?)),
        None => Ok(v.clone()),
    }
}

/// The fields of an object, which are named `<path><field>`. Null for a field that cannot hold it is the same as leaving it out.
pub fn fields(schema: &Value, given: &Map<String, Value>, what: &str, path: &str) -> Out<Map<String, Value>> {
    let props = schema["properties"].as_object();
    let rest = &schema["additionalProperties"];
    let mut out = Map::new();
    for (k, v) in given {
        let Some(of) = props.and_then(|p| p.get(k)).or_else(|| rest.is_object().then_some(rest)) else {
            let takes: Vec<&String> = props.into_iter().flat_map(Map::keys).collect();
            return Err(tell(if takes.is_empty() { format!("`{what}` takes nothing, not `{k}`") } else { format!("`{what}` does not take `{k}`. It takes: {}", ticks(takes)) }));
        };
        if v.is_null() && !rest.is_object() && !kinds(of).contains(&"null") {
            continue;
        }
        out.insert(k.clone(), fit(of, v, &format!("{path}{k}"))?);
    }
    if let Some(k) = schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| !out.contains_key(*k)) {
        return Err(tell(format!("`{what}` needs `{k}`")));
    }
    Ok(out)
}
