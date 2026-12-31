//! The shapes of what the tools take, and whether a call fits them.
use super::tell;
use crate::rpc::Out;
use chrono::NaiveDate;
use serde_json::{Map, Value, json};

pub const TABLES: [&str; 7] = ["jobs", "history", "overdue", "hours", "critical", "conditions", "changes"];
/// Rows a list tool gives at once.
pub const PAGE: usize = 100;

const TARGETS: [&str; 11] = ["vessel", "part", "def", "job", "completion", "hours", "stay", "comment", "file", "settings", "move"];

pub fn object(props: Value, need: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": need, "additionalProperties": false })
}

pub fn id(about: &str) -> Value {
    json!({ "type": "integer", "description": about })
}

pub fn day(about: &str) -> Value {
    json!({ "type": "string", "format": "date", "description": format!("{about} YYYY-MM-DD.") })
}

pub fn text(most: usize, about: &str) -> Value {
    json!({ "type": "string", "maxLength": most, "description": about })
}

pub fn number(about: &str) -> Value {
    json!({ "type": "number", "minimum": 0, "description": about })
}

pub fn one_of(values: &[&str], about: &str) -> Value {
    json!({ "type": "string", "enum": values, "description": about })
}

pub fn flag(about: &str) -> Value {
    json!({ "type": "boolean", "description": about })
}

pub fn array(items: Value, least: usize, most: usize, about: &str) -> Value {
    json!({ "type": "array", "items": items, "minItems": least, "maxItems": most, "description": about })
}

/// The same, or null to empty it.
pub fn or_null(mut one: Value) -> Value {
    one["type"] = json!([one["type"], "null"]);
    one
}

pub fn with(mut props: Value, more: Value) -> Value {
    if let (Some(to), Value::Object(from)) = (props.as_object_mut(), more) {
        to.extend(from);
    }
    props
}

pub fn paged(props: Value) -> Value {
    with(props, json!({
        "limit": { "type": "integer", "minimum": 1, "maximum": PAGE, "description": "Rows at once, 100 when left out." },
        "offset": { "type": "integer", "minimum": 0, "description": "Rows to skip, for the next page." },
    }))
}

pub fn period() -> Value {
    json!({ "from": day("First day."), "to": day("Last day.") })
}

pub fn job_filter() -> Value {
    json!({
        "vessel": id("Vessel id from overview."),
        "component": id("Part id from parts; parts below it count too."),
        "rank": id("Rank id from overview."),
        "dept": id("Department id from overview."),
        "tab": one_of(&["active", "planned"], "`active`: overdue, due soon or waiting. `planned`: the rest."),
        "state": one_of(&["overdue", "soon", "moved", "waiting", "planned", "none"], "`waiting`: done, waits for approval. `moved`: its date was changed. `none`: no due date."),
        "type": one_of(&["critical", "class", "safety", "env", "approval", "vendor", "once"], "Only jobs of this kind."),
        "q": text(200, "Words in the job, part, vessel or code."),
    })
}

pub fn history_filter() -> Value {
    with(period(), json!({
        "vessel": id("Vessel id from overview."),
        "component": id("Part id from parts; parts below it count too."),
        "due_hours_from": number("Planned running hours, from."),
        "due_hours_to": number("Planned running hours, to."),
        "done_hours_from": number("Running hours when done, from."),
        "done_hours_to": number("Running hours when done, to."),
        "late": flag("true: only jobs done late."),
        "q": text(200, "Words in the job, part, note or person."),
    }))
}

pub fn change_filter() -> Value {
    with(period(), json!({
        "vessel": id("Vessel id from overview."),
        "component": id("Part id from parts; parts below it count too."),
        "target": one_of(&TARGETS, "What was changed."),
        "q": text(200, "Words in the name, person or values."),
    }))
}

pub fn intervals() -> Value {
    let cycle = object(json!({
        "kind": one_of(&["every", "hours", "yearly", "weekday", "condition", "once", "call"], "`every`: n units of the calendar. `hours`: n running hours. `yearly`: set days of the year. `weekday`: days of the week. `condition`: within n days once the part is `at` or worse. `once`: on one day. `call`: at every port call."),
        "n": number("For every, hours and condition."),
        "unit": one_of(&["day", "week", "month", "year"], "For every."),
        "base": one_of(&["done", "fixed"], "For every. `done`: counted from the day it was done. `fixed`: the dates stay."),
        "dates": array(json!({ "type": "string" }), 1, 12, "For yearly, MM-DD."),
        "days": array(json!({ "type": "integer", "minimum": 1, "maximum": 7 }), 1, 7, "For weekday, 1 is Monday."),
        "at": one_of(&["fair", "bad"], "For condition."),
        "on": day("For once."),
    }), &["kind"]);
    array(cycle, 0, 4, "How often. The earliest one counts. Empty: no due date.")
}

pub fn needs() -> Value {
    array(object(json!({ "name": text(120, "Spare part or tool."), "n": number("How many."), "unit": text(20, "Such as pcs or L.") }), &["name", "n"]), 0, 100, "Spare parts and tools needed.")
}

pub fn checklist() -> Value {
    array(json!({ "type": "string", "maxLength": 200 }), 0, 100, "Steps to tick off.")
}

pub fn timing() -> Value {
    one_of(&["any", "sea", "port", "dock"], "When it can be done.")
}

pub fn condition() -> Value {
    one_of(&["", "good", "fair", "bad"], "State of the part.")
}

/// The first thing in a value that does not fit, as a sentence.
pub fn check(v: &Value, schema: &Value, at: &str) -> Out<()> {
    let wrong = |what: String| Err(tell(format!("`{at}` {what}")));
    let types: Vec<&str> = schema["type"].as_array().map_or_else(|| schema["type"].as_str().into_iter().collect(), |a| a.iter().filter_map(Value::as_str).collect());
    let is = |t: &&str| match *t {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "integer" => v.as_i64().is_some(),
        "number" => v.is_number(),
        "boolean" => v.is_boolean(),
        _ => v.is_null(),
    };
    if !types.iter().any(is) {
        return wrong(format!("must be {}", types.join(" or ")));
    }
    let below = |key: &str| schema[key].as_u64().unwrap_or(0) as usize;
    match v {
        Value::Object(some) => {
            let (none, props) = (Map::new(), schema["properties"].as_object());
            let props = props.unwrap_or(&none);
            let inside = |key: &str| if at == "input" { key.to_string() } else { format!("{at}.{key}") };
            if let Some(key) = schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|k| some.get(*k).is_none_or(Value::is_null)) {
                return Err(tell(format!("`{}` is missing", inside(key))));
            }
            for (key, value) in some {
                match props.get(key) {
                    Some(schema) => check(value, schema, &inside(key))?,
                    None => return Err(tell(format!("`{}` is not known. Known: {}", inside(key), props.keys().cloned().collect::<Vec<_>>().join(", ")))),
                }
            }
        }
        Value::Array(some) => {
            if some.len() < below("minItems") || some.len() > below("maxItems") {
                return wrong(format!("must hold {} to {} items", below("minItems"), below("maxItems")));
            }
            some.iter().enumerate().try_for_each(|(i, one)| check(one, &schema["items"], &format!("{at}[{i}]")))?;
        }
        Value::String(text) => {
            if let Some(some) = schema["enum"].as_array().filter(|e| !e.contains(v)) {
                return wrong(format!("must be one of: {}", some.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")));
            }
            if schema["maxLength"].as_u64().is_some_and(|n| text.chars().count() as u64 > n) {
                return wrong(format!("can hold at most {} characters", schema["maxLength"]));
            }
            if schema["format"] == "date" && (text.len() != 10 || text.parse::<NaiveDate>().is_err()) {
                return wrong("must be a day as YYYY-MM-DD".into());
            }
        }
        Value::Number(n) => {
            let n = n.as_f64().unwrap_or(0.0);
            if schema["minimum"].as_f64().is_some_and(|m| n < m) {
                return wrong(format!("cannot be below {}", schema["minimum"]));
            }
            if schema["maximum"].as_f64().is_some_and(|m| n > m) {
                return wrong(format!("cannot be above {}", schema["maximum"]));
            }
        }
        _ => {}
    }
    Ok(())
}
