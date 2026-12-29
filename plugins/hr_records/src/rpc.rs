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

/// With the number that the text shows.
pub fn user_n(key: &str, n: impl std::fmt::Display) -> Fault {
    user(format!("{key}:{n}"))
}

/// How much more than allowed this is.
pub fn too_big(bytes: usize) -> Fault {
    user_n("error.too_big", format_args!("{:.1}", (bytes as f64 / 1e5).ceil() / 10.0))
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
