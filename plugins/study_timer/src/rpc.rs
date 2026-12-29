//! What every call returns and how it reads arguments.
use serde_json::{Value, json};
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

/// Whole numbers in a list; anything else is left out.
pub fn ids(args: &Value, k: &str) -> Vec<i64> {
    args[k].as_array().into_iter().flatten().filter_map(Value::as_i64).collect()
}

/// A box of a form that does not hold: its name and a `bad.*` key. Not an error, so the screen can point at the box.
pub type Wrong = (&'static str, &'static str);

pub fn wrong(of: &[Wrong]) -> Value {
    json!({ "wrong": of.iter().map(|(field, key)| json!({ "field": field, "key": key })).collect::<Vec<_>>() })
}

/// One line without needless spaces.
pub fn line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn clip(text: &str, max: usize) -> String {
    line(text).chars().take(max).collect::<String>().trim_end().to_string()
}
