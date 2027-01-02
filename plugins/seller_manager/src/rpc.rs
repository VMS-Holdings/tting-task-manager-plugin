//! What every call returns and how it reads arguments.
use crate::market::Trouble;
use crate::net::Silent;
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
        if e.sqlite_error_code() == Some(rusqlite::ErrorCode::ConstraintViolation) {
            return user("error.already");
        }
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

pub fn n(args: &Value, k: &str) -> i64 {
    args[k].as_i64().unwrap_or_default()
}

/// Work with a marketplace fails on our side or on theirs.
#[derive(Debug)]
pub enum Bad {
    Ours(Fault),
    Theirs(Trouble),
}

impl From<Fault> for Bad {
    fn from(f: Fault) -> Self {
        Bad::Ours(f)
    }
}

impl From<rusqlite::Error> for Bad {
    fn from(e: rusqlite::Error) -> Self {
        Bad::Ours(e.into())
    }
}

impl From<Trouble> for Bad {
    fn from(t: Trouble) -> Self {
        Bad::Theirs(t)
    }
}

impl From<Silent> for Bad {
    fn from(s: Silent) -> Self {
        Bad::Theirs(s.into())
    }
}

/// What the marketplace said is an answer the screen explains, not an error.
pub fn told(r: Result<Value, Bad>) -> Rpc {
    match r {
        Ok(v) => Ok(v),
        Err(Bad::Ours(f)) => Err(f),
        Err(Bad::Theirs(t)) => Ok(json!({ "ok": false, "trouble": t.json() })),
    }
}
