//! Holds the arguments of a tool against its own schema, so that nothing an assistant sends is dropped in silence.
use serde_json::Value;

fn named(schema: &Value) -> Vec<&str> {
    schema["enum"].as_array().into_iter().flatten().filter_map(Value::as_str).collect()
}

/// The kinds of value a schema takes: `integer`, or `integer` and `null`.
fn kinds(schema: &Value) -> Vec<&str> {
    match &schema["type"] {
        Value::Array(all) => all.iter().filter_map(Value::as_str).collect(),
        one => one.as_str().into_iter().collect(),
    }
}

fn is(v: &Value, kind: &str) -> bool {
    match kind {
        "null" => v.is_null(),
        "string" => v.is_string(),
        "integer" => v.as_i64().is_some(),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        _ => v.is_object(),
    }
}

fn word(kind: &str) -> &str {
    match kind {
        "string" => "a text",
        "integer" => "a whole number",
        "boolean" => "true or false",
        "array" => "a list",
        "object" => "an object",
        _ => "null",
    }
}

/// The first thing that does not fit, in plain English. `at` is where `v` stands, empty for the arguments themselves.
pub fn wrong(v: &Value, schema: &Value, at: &str) -> Option<String> {
    let kinds = kinds(schema);
    let Some(kind) = kinds.iter().find(|k| is(v, k)) else {
        let of = kinds.iter().map(|k| word(k)).collect::<Vec<_>>().join(" or ");
        return Some(if at.is_empty() { format!("The arguments must be {of}") } else { format!("`{at}` must be {of}") });
    };
    match *kind {
        "string" => {
            let of = named(schema);
            (!of.is_empty() && !of.contains(&v.as_str()?)).then(|| format!("`{at}` must be one of: {}", of.join(", ")))
        }
        "integer" => {
            let (low, high) = (schema["minimum"].as_i64(), schema["maximum"].as_i64());
            let n = v.as_i64()?;
            (low.is_some_and(|x| n < x) || high.is_some_and(|x| n > x)).then(|| match (low, high) {
                (Some(low), Some(high)) => format!("`{at}` must be from {low} to {high}"),
                (Some(low), None) => format!("`{at}` must be {low} or more"),
                (_, high) => format!("`{at}` must be {} or less", high.unwrap_or_default()),
            })
        }
        "array" => {
            let all = v.as_array()?;
            let (least, most) = (schema["minItems"].as_u64().unwrap_or(0) as usize, schema["maxItems"].as_u64().map_or(usize::MAX, |n| n as usize));
            if all.len() < least {
                return Some(format!("`{at}` must hold at least {least}"));
            }
            if all.len() > most {
                return Some(format!("`{at}` must hold {most} at most"));
            }
            all.iter().enumerate().find_map(|(i, x)| wrong(x, &schema["items"], &format!("{at}[{i}]")))
        }
        "object" => object(v, schema, at),
        _ => None,
    }
}

fn object(v: &Value, schema: &Value, at: &str) -> Option<String> {
    let all = v.as_object()?;
    let path = |k: &str| if at.is_empty() { k.to_string() } else { format!("{at}.{k}") };
    let known = schema["properties"].as_object();
    let any = schema.get("additionalProperties").filter(|a| a.is_object());
    let of = |k: &str| known.and_then(|p| p.get(k)).or(any);
    if let Some(k) = all.keys().find(|k| of(k).is_none()) {
        return Some(format!("There is no `{}`. It takes: {}", path(k), known.into_iter().flat_map(|p| p.keys().cloned()).collect::<Vec<_>>().join(", ")));
    }
    if let Some(k) = schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| all.get(*k).is_none_or(Value::is_null)) {
        return Some(format!("`{}` is missing", path(k)));
    }
    all.iter().find_map(|(k, x)| wrong(x, of(k)?, &path(k)))
}
