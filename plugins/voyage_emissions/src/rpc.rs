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

/// Changes when the text does, and is the same on every computer.
pub fn digest(text: &str) -> String {
    let h = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{h:016x}")
}
