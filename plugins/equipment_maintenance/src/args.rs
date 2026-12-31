//! Holds what a tool was given against its schema, so that nothing of the wrong name or type is left out without a word.
use plugin_kit::rpc::Out;
use plugin_kit::serde_json::{Map, Value};
use plugin_kit::tools::tell;

/// `props`: the JSON Schema of every argument by its name.
pub fn check(tool: &str, args: &Value, props: &Value, need: &[&str]) -> Out<()> {
    let empty = Map::new();
    let props = props.as_object().unwrap_or(&empty);
    let wrong = match args {
        Value::Null => need.first().map(|k| format!("`{k}` is missing.")),
        Value::Object(given) => object(given, props, &Value::Bool(false), "", tool).or_else(|| need.iter().find(|k| args[**k].is_null()).map(|k| format!("`{k}` is missing."))),
        _ => Some(format!("{tool} takes an object.")),
    };
    wrong.map_or(Ok(()), |w| Err(tell(format!("{w} Nothing was done."))))
}

fn object(given: &Map<String, Value>, props: &Map<String, Value>, more: &Value, at: &str, name: &str) -> Option<String> {
    given.iter().find_map(|(k, v)| {
        let path = if at.is_empty() { k.clone() } else { format!("{at}.{k}") };
        match props.get(k) {
            Some(schema) => value(v, schema, &path),
            None if more.is_object() => value(v, more, &path),
            None => Some(format!("{name} takes {}, not `{k}`.", if props.is_empty() { "nothing".into() } else { props.keys().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ") })),
        }
    })
}

/// What is wrong with a value. Null stands for a field that is left empty.
fn value(v: &Value, schema: &Value, at: &str) -> Option<String> {
    if v.is_null() {
        return None;
    }
    let kinds: Vec<&str> = match &schema["type"] {
        Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
        one => one.as_str().into_iter().collect(),
    };
    let is = |kind: &&str| match *kind {
        "integer" => v.is_i64(),
        "number" => v.is_number(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        "object" => v.is_object(),
        _ => false,
    };
    if !kinds.iter().any(is) {
        let kinds: Vec<&&str> = kinds.iter().filter(|k| **k != "null").collect();
        return Some(format!("`{at}` must be of the type {}.", kinds.iter().map(|k| k.to_string()).collect::<Vec<_>>().join(" or ")));
    }
    if let Some(of) = schema["enum"].as_array().filter(|of| !of.contains(v)) {
        return Some(format!("`{at}` must be one of: {}.", of.iter().map(|x| x.as_str().map_or_else(|| x.to_string(), String::from)).collect::<Vec<_>>().join(", ")));
    }
    match v {
        Value::Array(list) => {
            let most = schema["maxItems"].as_u64().unwrap_or(u64::MAX);
            if list.len() as u64 > most {
                return Some(format!("`{at}` holds at most {most}."));
            }
            list.iter().enumerate().find_map(|(n, x)| if x.is_null() { Some(format!("`{at}[{n}]` is empty.")) } else { value(x, &schema["items"], &format!("{at}[{n}]")) })
        }
        Value::Object(o) => {
            let empty = Map::new();
            let props = schema["properties"].as_object().unwrap_or(&empty);
            object(o, props, &schema["additionalProperties"], at, &format!("`{at}`"))
                .or_else(|| schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| v[*k].is_null()).map(|k| format!("`{at}.{k}` is missing.")))
        }
        _ => None,
    }
}
