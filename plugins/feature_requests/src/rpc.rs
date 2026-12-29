//! What every section's `call` returns and how it reads arguments.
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

/// `None` when the caller left it out, so an update keeps what is there.
pub fn given(args: &Value, k: &str) -> Option<String> {
    args[k].as_str().map(|v| v.trim().to_string())
}

pub fn id(args: &Value, k: &str) -> Out<i64> {
    args[k].as_i64().ok_or_else(|| user(format!("error.no_{k}")))
}

pub fn yes(args: &Value, k: &str) -> bool {
    args[k].as_bool().unwrap_or(false)
}

pub fn ids(args: &Value, k: &str) -> Vec<i64> {
    args[k].as_array().map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default()
}

/// One of the fixed words of a field, or an error naming the field.
pub fn word(v: &str, of: &[&str], k: &str) -> Out<String> {
    if of.contains(&v) { Ok(v.into()) } else { Err(user(format!("error.bad_{k}"))) }
}
