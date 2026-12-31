//! The arguments of a call against the schema of its tool. The app hands them over as the model wrote them.
use plugin_kit::rpc::Out;
use plugin_kit::serde_json::Value;
use plugin_kit::tools::tell;

/// `may`: the arguments this tool or action takes, `need`: those it cannot do without. `null` is an argument left empty.
pub fn check(what: &str, given: &Value, props: &Value, may: &[&str], need: &[&str]) -> Out<()> {
    for (key, value) in given.as_object().into_iter().flatten() {
        if !may.contains(&key.as_str()) {
            let takes = if may.is_empty() { "no arguments".into() } else { format!("`{}`", may.join("`, `")) };
            return Err(tell(format!("{what} does not take `{key}`. It takes {takes}. Nothing was done.")));
        }
        if !value.is_null() {
            fits(key, value, &props[key])?;
        }
    }
    match need.iter().find(|k| given[**k].is_null()) {
        Some(key) => Err(tell(format!("{what} needs `{key}`. Nothing was done."))),
        None => Ok(()),
    }
}

fn is(value: &Value, kind: &str) -> bool {
    match kind {
        "string" => value.is_string(),
        "integer" => value.as_i64().is_some(),
        "boolean" => value.is_boolean(),
        "array" => value.is_array(),
        "object" => value.is_object(),
        _ => value.is_null(),
    }
}

fn fits(at: &str, value: &Value, schema: &Value) -> Out<()> {
    let wrong = |what: String| Err(tell(format!("`{at}` must be {what}, not {value}. Nothing was done.")));
    let one = schema["type"].as_str().into_iter();
    let kinds: Vec<&str> = one.chain(schema["type"].as_array().into_iter().flatten().filter_map(Value::as_str)).collect();
    if !kinds.is_empty() && !kinds.iter().any(|k| is(value, k)) {
        return wrong(format!("of the type {}", kinds.join(" or ")));
    }
    if let Some(all) = schema["enum"].as_array().filter(|all| !all.contains(value)) {
        return wrong(format!("one of {}", all.iter().map(Value::to_string).collect::<Vec<_>>().join(", ")));
    }
    if let Some(n) = value.as_i64() {
        let (least, most) = (schema["minimum"].as_i64().unwrap_or(i64::MIN), schema["maximum"].as_i64().unwrap_or(i64::MAX));
        if n < least {
            return wrong(format!("{least} or more"));
        }
        if n > most {
            return wrong(format!("{most} or less"));
        }
    }
    if let Some(list) = value.as_array() {
        if let Some(most) = schema["maxItems"].as_u64().filter(|most| list.len() as u64 > *most) {
            return Err(tell(format!("`{at}` takes at most {most}, not {}. Nothing was done.", list.len())));
        }
        list.iter().enumerate().try_for_each(|(i, v)| fits(&format!("{at}[{i}]"), v, &schema["items"]))?;
    }
    let (Some(inside), Some(props)) = (value.as_object(), schema["properties"].as_object()) else { return Ok(()) };
    let names: Vec<&str> = props.keys().map(String::as_str).collect();
    if let Some(odd) = inside.keys().find(|k| !names.contains(&k.as_str())) {
        return Err(tell(format!("`{at}` does not take `{odd}`. It takes `{}`. Nothing was done.", names.join("`, `"))));
    }
    if let Some(lacks) = schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| inside.get(*k).is_none_or(Value::is_null)) {
        return Err(tell(format!("`{at}` needs `{lacks}`. Nothing was done.")));
    }
    inside.iter().filter(|(_, v)| !v.is_null()).try_for_each(|(k, v)| fits(&format!("{at}.{k}"), v, &props[k]))
}
