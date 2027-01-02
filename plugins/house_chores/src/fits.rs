//! Holds the arguments of a tool against its own schema, so that nothing an assistant sends is dropped in silence.
use serde_json::Value;

fn named(schema: &Value) -> Vec<&str> {
    schema["enum"].as_array().into_iter().flatten().filter_map(Value::as_str).collect()
}

/// The first thing that does not fit, in plain English. `at` is where `v` stands, empty for the arguments themselves.
pub fn wrong(v: &Value, schema: &Value, at: &str) -> Option<String> {
    let (low, high) = (&schema["minimum"], &schema["maximum"]);
    let within = |n: f64| low.as_f64().is_none_or(|x| n >= x) && high.as_f64().is_none_or(|x| n <= x);
    let range = || if low.is_null() || high.is_null() { String::new() } else { format!(" from {low} to {high}") };
    match schema["type"].as_str().unwrap_or_default() {
        "string" => match (v.as_str(), named(schema)) {
            (None, _) => Some(format!("`{at}` must be a text")),
            (Some(s), of) if !of.is_empty() && !of.contains(&s) => Some(format!("`{at}` must be one of: {}", of.join(", "))),
            _ => None,
        },
        "integer" => v.as_i64().is_none_or(|n| !within(n as f64)).then(|| format!("`{at}` must be a whole number{}", range())),
        "number" => v.as_f64().is_none_or(|n| !within(n)).then(|| format!("`{at}` must be a number{}", range())),
        "boolean" => (!v.is_boolean()).then(|| format!("`{at}` must be true or false")),
        "array" => {
            let Some(all) = v.as_array() else { return Some(format!("`{at}` must be a list")) };
            let (least, most) = (schema["minItems"].as_u64().unwrap_or(0) as usize, schema["maxItems"].as_u64().map_or(usize::MAX, |n| n as usize));
            if all.len() < least || all.len() > most {
                return Some(format!("`{at}` must hold {}", if least == most { least.to_string() } else { format!("{least} to {most}") }));
            }
            all.iter().enumerate().find_map(|(i, x)| wrong(x, &schema["items"], &format!("{at}[{i}]")))
        }
        _ => {
            let Some(all) = v.as_object() else { return Some(if at.is_empty() { "The arguments must be an object".into() } else { format!("`{at}` must be an object") }) };
            let path = |k: &str| if at.is_empty() { k.to_string() } else { format!("{at}.{k}") };
            let known = schema["properties"].as_object()?;
            if let Some(k) = all.keys().find(|k| !known.contains_key(*k)) {
                return Some(format!("There is no `{}`. It takes: {}", path(k), known.keys().cloned().collect::<Vec<_>>().join(", ")));
            }
            if let Some(k) = schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| all.get(*k).is_none_or(Value::is_null)) {
                return Some(format!("`{}` is missing", path(k)));
            }
            all.iter().filter(|(_, x)| !x.is_null()).find_map(|(k, x)| wrong(x, &known[k], &path(k)))
        }
    }
}
