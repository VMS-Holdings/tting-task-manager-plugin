//! What a wrong field says, and how numbers of days are read and written.
use crate::day;
use chrono::NaiveDate;
use serde_json::{Map, Value, json};

/// Field to what is wrong with it.
pub type Bad = Map<String, Value>;

/// A text key and what goes in it, for the screen to put in its own language.
pub fn say(key: &str, vars: Value) -> Value {
    json!({ "key": key, "vars": vars })
}

pub fn bad(field: &str, key: &str) -> Bad {
    bad_with(field, key, json!({}))
}

pub fn bad_with(field: &str, key: &str, vars: Value) -> Bad {
    Map::from_iter([(field.to_string(), say(key, vars))])
}

/// Days are kept times 100: 250 is 2.5.
pub fn number(days: i64) -> Value {
    if days % 100 == 0 { json!(days / 100) } else { json!(days as f64 / 100.0) }
}

/// A number of days with at most two decimals, times 100.
pub fn hundredths(v: &Value) -> Option<i64> {
    let n = v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())? * 100.0;
    ((n - n.round()).abs() < 1e-6 && n.abs() < 1e9).then_some(n.round() as i64)
}

pub fn date(v: &Value) -> Option<NaiveDate> {
    day::read(v.as_str()?.trim())
}

/// Null for what is left out or empty.
pub fn given<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    Some(&v[k]).filter(|x| !x.is_null() && x.as_str().is_none_or(|s| !s.trim().is_empty()))
}

/// One line without the spaces around it.
pub fn line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn clip(s: &str, most: usize) -> String {
    s.trim().chars().take(most).collect::<String>().trim_end().to_string()
}
