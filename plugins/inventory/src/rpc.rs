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

/// Whole numbers in a list, each once, in the order given.
pub fn ids(args: &Value, k: &str) -> Vec<i64> {
    let mut out: Vec<i64> = vec![];
    let mut seen = std::collections::HashSet::new();
    out.extend(args[k].as_array().into_iter().flatten().filter_map(Value::as_i64).filter(|n| seen.insert(*n)));
    out
}

pub fn strings(args: &Value, k: &str) -> Vec<String> {
    args[k].as_array().into_iter().flatten().filter_map(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

pub fn yes(args: &Value, k: &str) -> bool {
    args[k].as_bool().unwrap_or(false)
}

pub fn chars(text: &str) -> usize {
    text.chars().count()
}

pub fn clip(text: &str, top: usize) -> String {
    text.trim().chars().take(top).collect()
}
