//! Arguments held against the schema they are described with, also inside objects and lists: nothing is dropped or read as something else.
use crate::clock;
use plugin_kit::rpc::Out;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::tell;

pub const DAY: &str = "^\\d{4}-\\d{2}-\\d{2}$";
pub const TIME: &str = "^\\d{2}:\\d{2}$";
pub const MOMENT: &str = "^\\d{4}-\\d{2}-\\d{2}T\\d{2}:\\d{2}$";
/// With an offset, as other plugins send it.
pub const INSTANT: &str = "date-time";

fn is(kind: &str, v: &Value) -> bool {
    match kind {
        "null" => v.is_null(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "integer" => v.is_i64(),
        "number" => v.is_number(),
        "array" => v.is_array(),
        "object" => v.is_object(),
        _ => false,
    }
}

fn kinds(schema: &Value) -> Vec<&str> {
    schema["type"].as_array().map_or_else(|| schema["type"].as_str().into_iter().collect(), |all| all.iter().filter_map(Value::as_str).collect())
}

fn fits(schema: &Value, v: &Value) -> bool {
    kinds(schema).iter().any(|k| is(k, v))
}

fn wanted(schema: &Value) -> String {
    let word = |k: &&str| match *k {
        "integer" => "a whole number",
        "number" => "a number",
        "string" => "a text",
        "boolean" => "true or false",
        "array" => "a list",
        "object" => "an object",
        _ => "null",
    };
    kinds(schema).iter().map(word).collect::<Vec<_>>().join(" or ")
}

fn written(pattern: &str, text: &str) -> Result<(), &'static str> {
    let (ok, how) = match pattern {
        DAY => (text.len() == 10 && clock::date(text).is_some(), "a day as YYYY-MM-DD"),
        TIME => (text.len() == 5 && clock::typed(&format!("2000-01-01T{text}")).is_some(), "a time as HH:MM"),
        _ => (text.len() == 16 && clock::typed(text).is_some(), "a day and time as YYYY-MM-DDTHH:MM"),
    };
    if ok { Ok(()) } else { Err(how) }
}

/// `at` names the place in the arguments, such as `set.crew[1]`.
pub fn check(v: &Value, schema: &Value, at: &str) -> Out<()> {
    let no = |what: String| Err(tell(format!("Nothing was done. `{at}` must be {what}, not {}.", short(v))));
    if let Some(ways) = schema["anyOf"].as_array() {
        return match ways.iter().find(|w| fits(w, v)) {
            Some(way) => check(v, way, at),
            None => no(ways.iter().map(wanted).collect::<Vec<_>>().join(" or ")),
        };
    }
    if !fits(schema, v) {
        return if schema["type"].is_null() { Ok(()) } else { no(wanted(schema)) };
    }
    if let Some(all) = schema["enum"].as_array().filter(|all| !all.contains(v)) {
        return no(format!("one of {}", json!(all)));
    }
    match v {
        Value::Object(given) => {
            let (known, other) = (schema["properties"].as_object(), &schema["additionalProperties"]);
            for (key, x) in given {
                let place = if at.is_empty() { key.clone() } else { format!("{at}.{key}") };
                match known.and_then(|k| k.get(key)) {
                    Some(of) => check(x, of, &place)?,
                    None if other.is_object() => check(x, other, &place)?,
                    None if *other == false => {
                        let takes = known.into_iter().flatten().map(|(k, _)| k.as_str()).collect::<Vec<_>>().join(", ");
                        return Err(tell(format!("Nothing was done. There is no `{place}`. It takes: {takes}.")));
                    }
                    None => {}
                }
            }
            if let Some(key) = schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| !given.contains_key(*k)) {
                return Err(tell(format!("Nothing was done. `{}` is missing.", if at.is_empty() { key.into() } else { format!("{at}.{key}") })));
            }
        }
        Value::Array(all) => {
            let (least, most) = (schema["minItems"].as_u64().unwrap_or(0), schema["maxItems"].as_u64().unwrap_or(u64::MAX));
            if !(least..=most).contains(&(all.len() as u64)) {
                return no(if most == u64::MAX { format!("a list with at least {least}") } else { format!("a list with {least} to {most}") });
            }
            for (n, x) in all.iter().enumerate() {
                check(x, &schema["items"], &format!("{at}[{n}]"))?;
            }
        }
        Value::Number(n) => {
            let (min, max) = (schema["minimum"].as_f64(), schema["maximum"].as_f64());
            let x = n.as_f64().unwrap_or(f64::NAN);
            if min.is_some_and(|m| x < m) || max.is_some_and(|m| x > m) {
                return no(match (min, max) {
                    (Some(a), Some(b)) => format!("from {a} to {b}"),
                    (Some(a), None) => format!("at least {a}"),
                    (_, b) => format!("at most {}", b.unwrap_or_default()),
                });
            }
        }
        Value::String(text) => {
            if let Some(Err(how)) = schema["pattern"].as_str().map(|p| written(p, text)) {
                return no(how.into());
            }
            if schema["format"] == INSTANT && chrono::DateTime::parse_from_rfc3339(text).is_err() {
                return no("a moment with its offset, such as 2027-01-31T00:00:00+09:00".into());
            }
            if schema["minLength"].as_u64().is_some_and(|n| (text.trim().chars().count() as u64) < n) {
                return no("a text that is not empty".into());
            }
        }
        _ => {}
    }
    Ok(())
}

fn short(v: &Value) -> String {
    let text = v.to_string();
    if text.chars().count() > 60 { format!("{}…", text.chars().take(60).collect::<String>()) } else { text }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_does_not_fit_and_where() {
        let schema = json!({ "type": "object", "additionalProperties": false, "required": ["n"], "properties": {
            "n": { "type": "integer", "minimum": 1, "maximum": 5 }, "on": { "type": "boolean" }, "day": { "type": ["string", "null"], "pattern": DAY }, "at": { "type": "string", "pattern": MOMENT },
            "who": { "anyOf": [{ "type": "string", "minLength": 1 }, { "type": "object", "additionalProperties": false, "properties": { "id": { "type": "integer" } } }] },
            "rows": { "type": "array", "minItems": 1, "maxItems": 2, "items": { "type": "string", "enum": ["a", "b"] } }, "keys": { "type": "object", "additionalProperties": { "type": "boolean" } } } });
        for good in [json!({ "n": 1 }), json!({ "n": 5, "on": false, "day": null, "who": "박서진", "rows": ["a"], "keys": { "x": true } }), json!({ "n": 2, "day": "2027-02-28", "at": "2027-02-28T09:30", "who": { "id": 3 } })] {
            assert!(check(&good, &schema, "").is_ok(), "{good}");
        }
        for (bad, why) in [
            (json!({}), "`n` is missing"), (json!({ "n": "1" }), "`n` must be a whole number, not \"1\""), (json!({ "n": 6 }), "from 1 to 5"), (json!({ "n": 1.5 }), "a whole number"), (json!({ "n": 1, "on": "false" }), "`on` must be true or false"),
            (json!({ "n": 1, "day": "2027-02-30" }), "YYYY-MM-DD"), (json!({ "n": 1, "at": "2027-02-28" }), "HH:MM"), (json!({ "n": 1, "who": { "name": "x" } }), "There is no `who.name`. It takes: id"), (json!({ "n": 1, "who": 3 }), "a text or an object"),
            (json!({ "n": 1, "who": " " }), "not empty"), (json!({ "n": 1, "rows": [] }), "1 to 2"), (json!({ "n": 1, "rows": ["a", "c"] }), "`rows[1]` must be one of"), (json!({ "n": 1, "keys": { "x": 1 } }), "`keys.x`"), (json!({ "n": 1, "more": 1 }), "There is no `more`"),
        ] {
            let said = check(&bad, &schema, "").unwrap_err().1;
            assert!(said.contains(why), "{bad}: {said}");
        }
    }
}
