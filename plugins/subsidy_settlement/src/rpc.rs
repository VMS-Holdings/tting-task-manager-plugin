//! What every call returns and how it reads arguments.
use serde_json::Value;
use std::sync::{Mutex, MutexGuard};

/// A message meant for people: a locale key.
pub const USER_ERROR: i64 = -32000;
pub const NOT_FOUND: i64 = -32601;

#[derive(Debug, Clone, PartialEq)]
pub struct Fault(pub i64, pub String);

pub type Out<T> = Result<T, Fault>;
pub type Rpc = Out<Value>;

pub fn user(key: impl Into<String>) -> Fault {
    Fault(USER_ERROR, key.into())
}

impl From<rusqlite::Error> for Fault {
    fn from(e: rusqlite::Error) -> Self {
        eprintln!("storage: {e}");
        user("error.storage")
    }
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn s(args: &Value, k: &str) -> String {
    args[k].as_str().unwrap_or_default().trim().to_string()
}

/// A refusal about one field: the screen puts the focus on `at`.
pub fn bad(key: &str, at: &str) -> Fault {
    user(format!("bad.{key}@{at}"))
}

pub const WON_MAX: i64 = 999_999_999_999;

pub fn text(v: &Value, most: usize, at: &str) -> Out<String> {
    let s = v.as_str().unwrap_or_default().trim().to_string();
    if s.chars().count() > most { Err(bad("long", at)) } else { Ok(s) }
}

/// Whole won. Nothing is 0.
pub fn won(v: &Value, at: &str) -> Out<i64> {
    if v.is_null() {
        return Ok(0);
    }
    v.as_i64().filter(|n| (0..=WON_MAX).contains(n)).ok_or_else(|| bad("money", at))
}

pub fn day(v: &Value, at: &str) -> Out<String> {
    let s = v.as_str().unwrap_or_default().trim();
    if s.is_empty() || crate::calc::date(s).is_some() { Ok(s.to_string()) } else { Err(bad("date", at)) }
}

/// One of `from`, or nothing.
pub fn pick(v: &Value, from: &[&str], at: &str) -> Out<String> {
    let s = v.as_str().unwrap_or_default();
    if s.is_empty() || from.contains(&s) { Ok(s.to_string()) } else { Err(bad("choice", at)) }
}

pub fn ids(v: &Value) -> Vec<i64> {
    let mut out = vec![];
    for id in v.as_array().into_iter().flatten().filter_map(Value::as_i64) {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

pub fn strings(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect()
}
