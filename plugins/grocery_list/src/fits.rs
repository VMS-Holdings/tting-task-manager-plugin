//! Holds the arguments of a tool against the schema it shows, so that nothing an assistant sends is dropped in silence.
use serde_json::Value;

fn names<'a>(of: impl IntoIterator<Item = &'a String>) -> String {
    of.into_iter().map(String::as_str).collect::<Vec<_>>().join(", ")
}

/// The first thing that does not fit, in plain English. `at` is where `v` stands, such as `items[2].qty`, and empty for the arguments themselves.
pub fn wrong(v: &Value, schema: &Value, at: &str) -> Option<String> {
    let must = |what: &str| Some(if at.is_empty() { format!("The arguments must be {what}") } else { format!("`{at}` must be {what}") });
    match schema["type"].as_str().unwrap_or_default() {
        "string" => {
            let Some(s) = v.as_str() else { return must("a text") };
            let of = schema["enum"].as_array().filter(|of| !of.contains(v))?;
            let of: Vec<String> = of.iter().filter_map(Value::as_str).map(|o| if o.is_empty() { "empty".into() } else { o.into() }).collect();
            Some(format!("`{at}` must be one of: {}. It is `{s}`", names(&of)))
        }
        "integer" if !v.is_i64() => must("a whole number"),
        "boolean" if !v.is_boolean() => must("true or false"),
        "array" => {
            let Some(all) = v.as_array() else { return must("a list") };
            let most = schema["maxItems"].as_u64().unwrap_or(u64::MAX);
            if all.is_empty() || all.len() as u64 > most {
                return Some(format!("`{at}` must hold 1 to {most}. It holds {}", all.len()));
            }
            all.iter().enumerate().find_map(|(n, x)| wrong(x, &schema["items"], &format!("{at}[{n}]")))
        }
        "object" => {
            let Some(all) = v.as_object() else { return must("an object") };
            let known = schema["properties"].as_object()?;
            let inside = |k: &str| if at.is_empty() { k.to_string() } else { format!("{at}.{k}") };
            if let Some(k) = all.keys().find(|k| !known.contains_key(*k)) {
                let takes = if known.is_empty() { "nothing".into() } else { names(known.keys()) };
                return Some(format!("There is no `{}`. It takes: {takes}", inside(k)));
            }
            let missing = schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| !all.contains_key(*k));
            missing.map(|k| format!("`{}` is missing", inside(k))).or_else(|| all.iter().find_map(|(k, x)| wrong(x, &known[k], &inside(k))))
        }
        _ => None,
    }
}
