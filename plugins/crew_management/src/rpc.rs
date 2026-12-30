//! What every call returns and how it reads arguments.
use crate::rules::{Day, day};
use serde_json::{Map, Value, json};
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

impl From<std::io::Error> for Fault {
    fn from(e: std::io::Error) -> Self {
        eprintln!("file: {e}");
        user("error.storage")
    }
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn s(args: &Value, k: &str) -> String {
    args[k].as_str().unwrap_or_default().trim().to_string()
}

pub fn id(args: &Value, k: &str) -> Out<i64> {
    args[k].as_i64().ok_or_else(|| user("error.gone"))
}

pub fn list<'a>(args: &'a Value, k: &str) -> &'a [Value] {
    args[k].as_array().map_or(&[], Vec::as_slice)
}

/// A message for people with what goes in it, in the shape the screen reads: `{ key, vars }`.
pub fn msg(key: &str, vars: Value) -> Value {
    json!({ "key": key, "vars": vars })
}

/// What keeps a change from being saved, under the field it is about.
#[derive(Default)]
pub struct Bad(pub Map<String, Value>);

impl Bad {
    pub fn add(&mut self, field: &str, key: &str, vars: Value) {
        self.0.entry(field).or_insert_with(|| msg(key, vars));
    }
    pub fn clear(&self) -> bool {
        self.0.is_empty()
    }
    pub fn answer(self) -> Value {
        json!({ "ok": false, "errors": self.0 })
    }
    pub fn one(field: &str, key: &str, vars: Value) -> Value {
        let mut b = Bad::default();
        b.add(field, key, vars);
        b.answer()
    }

    /// A day field: `None` when it was not sent, `Some(None)` when it was emptied.
    pub fn day(&mut self, args: &Value, field: &str) -> Option<Option<Day>> {
        match args.get(field)? {
            Value::Null => Some(None),
            Value::String(t) if t.trim().is_empty() => Some(None),
            v => {
                let d = v.as_str().and_then(|t| day(t.trim()));
                if d.is_none() {
                    self.add(field, "bad.date", json!({}));
                }
                Some(d)
            }
        }
    }

    /// A text field, within its length.
    pub fn text(&mut self, args: &Value, field: &str, max: usize) -> Option<String> {
        let t = match args.get(field)? {
            Value::Number(n) => n.to_string(),
            v => v.as_str().unwrap_or_default().trim().to_string(),
        };
        if t.chars().count() > max {
            self.add(field, "bad.too_long", json!({ "max": max }));
        }
        Some(t)
    }
}
