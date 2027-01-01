//! Reads what a person or an assistant filled in. What is wrong comes back as a list, and nothing is saved.
use crate::day;
use crate::rpc::{Out, Rpc};
use chrono::NaiveDate;
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq)]
pub struct Wrong {
    /// Which of several items.
    pub index: Option<usize>,
    /// Which of a course's times.
    pub row: Option<usize>,
    pub field: &'static str,
    /// A `bad.*` locale key.
    pub key: &'static str,
    pub vars: Value,
}

impl Wrong {
    pub fn new(field: &'static str, key: &'static str) -> Self {
        Wrong { index: None, row: None, field, key, vars: json!({}) }
    }

    pub fn row(mut self, row: usize) -> Self {
        self.row = Some(row);
        self
    }

    pub fn json(&self) -> Value {
        let mut v = json!({ "field": self.field, "key": self.key, "vars": self.vars });
        if let Some(n) = self.index {
            v["index"] = json!(n);
        }
        if let Some(n) = self.row {
            v["row"] = json!(n);
        }
        v
    }
}

/// Right values, or everything that is wrong with them.
pub type Checked<T> = Result<T, Vec<Wrong>>;

pub fn answer<T>(checked: Checked<T>, save: impl FnOnce(T) -> Rpc) -> Rpc {
    match checked {
        Ok(v) => save(v),
        Err(wrong) => Ok(json!({ "wrong": wrong.iter().map(Wrong::json).collect::<Vec<_>>() })),
    }
}

/// `was` with the fields `args` gives.
pub fn over(mut was: Value, args: &Value) -> Value {
    for (k, v) in args.as_object().into_iter().flatten() {
        was[k] = v.clone();
    }
    was
}

/// Whether `now` still is what the person saw. Of a row only what they saw of it is compared.
fn alike(now: &Value, was: &Value) -> bool {
    match (now, was) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| alike(a, b)),
        (Value::Object(a), Value::Object(b)) => b.iter().all(|(k, v)| alike(a.get(k).unwrap_or(&Value::Null), v)),
        _ => now == was || (empty(now) && empty(was)),
    }
}

/// The fields that changed since the screen read them. It sends what it saw as `was`, so that a value an assistant just wrote is not
/// written over without a word.
pub fn moved(now: &Value, args: &Value) -> Vec<String> {
    args["was"].as_object().into_iter().flatten().filter(|(k, v)| !alike(&now[k.as_str()], v)).map(|(k, _)| k.clone()).collect()
}

pub fn clip(s: &str, most: usize) -> String {
    s.trim().chars().take(most).collect::<String>().trim_end().to_string()
}

pub fn text(v: &Value, k: &str, most: usize) -> String {
    clip(v[k].as_str().unwrap_or_default(), most)
}

/// Two names are the same without their spaces and in lower case.
pub fn same(name: &str) -> String {
    name.split_whitespace().collect::<String>().to_lowercase()
}

pub fn empty(v: &Value) -> bool {
    v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty())
}

/// `Err`: something is there and it is not a number within the bounds.
pub fn number(v: &Value, most: f64) -> Result<Option<f64>, ()> {
    if empty(v) {
        return Ok(None);
    }
    let n = v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()).ok_or(())?;
    if (0.0..=most).contains(&n) { Ok(Some(n)) } else { Err(()) }
}

pub fn credits(v: &Value) -> Result<Option<f64>, ()> {
    match number(v, 30.0)? {
        Some(n) if (n * 2.0).fract() != 0.0 => Err(()),
        n => Ok(n),
    }
}

pub fn date(v: &Value) -> Result<Option<NaiveDate>, ()> {
    if empty(v) { Ok(None) } else { v.as_str().and_then(day::read).map(Some).ok_or(()) }
}

pub fn time(v: &Value) -> Result<Option<i64>, ()> {
    if empty(v) { Ok(None) } else { v.as_str().and_then(day::read_time).map(Some).ok_or(()) }
}

/// A list on the screen gives the id it holds as text.
pub fn id(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.trim().parse().ok())
}

pub fn ids(v: &Value) -> Vec<i64> {
    let mut ids: Vec<i64> = v.as_array().into_iter().flatten().filter_map(id).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// The value, or `error.gone` when there is none.
pub fn there<T>(found: Option<T>) -> Out<T> {
    found.ok_or_else(|| crate::rpc::user("error.gone"))
}
