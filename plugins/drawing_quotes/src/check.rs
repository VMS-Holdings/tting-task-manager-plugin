//! What comes in is checked here: length, range and kind. Nothing is cut short, it is refused.
use crate::num::int;
use plugin_kit::rpc::{Out, user};
use plugin_kit::rusqlite::{self, Connection, Row, types::Type};
use plugin_kit::serde_json::{Map, Value, from_str, json};
use plugin_kit::db;

pub const MOST_QUANTITIES: usize = 8;
pub const LARGEST_QUANTITY: i64 = 1_000_000;

pub fn obj(v: &Value) -> Out<&Map<String, Value>> {
    v.as_object().filter(|o| !o.is_empty()).ok_or_else(|| user("error.nothing"))
}

/// A text of at most `most` letters without the space around it. Empty when it is not there.
pub fn text_of(v: &Value, most: usize) -> Out<String> {
    let s = match v {
        Value::Null => "",
        Value::String(s) => s.trim(),
        _ => return Err(user("error.failed")),
    };
    if s.chars().count() > most { Err(user("error.too_long")) } else { Ok(s.to_string()) }
}

pub fn name_of(v: &Value, most: usize) -> Out<String> {
    text_of(v, most).and_then(|s| if s.is_empty() { Err(user("error.need_name")) } else { Ok(s) })
}

pub fn choice(v: &Value, all: &[&str]) -> Out<String> {
    v.as_str().filter(|s| all.contains(s)).map(String::from).ok_or_else(|| user("error.failed"))
}

pub fn id(args: &Value, k: &str) -> Out<i64> {
    int(&args[k]).ok_or_else(|| user("error.nothing"))
}

/// Sorted, each once.
pub fn quantities(v: &Value) -> Out<Vec<i64>> {
    let bad = || user("error.bad_quantity");
    let mut all = v.as_array().ok_or_else(bad)?.iter().map(|q| int(q).filter(|q| (1..=LARGEST_QUANTITY).contains(q)).ok_or_else(bad)).collect::<Out<Vec<_>>>()?;
    all.sort_unstable();
    all.dedup();
    match all.len() {
        0 => Err(bad()),
        n if n > MOST_QUANTITIES => Err(user("error.too_many")),
        _ => Ok(all),
    }
}

pub fn yield_bp(v: &Value) -> Out<i64> {
    int(v).filter(|bp| (100..=10_000).contains(bp)).ok_or_else(|| user("error.bad_rate"))
}

/// Is there room for one more?
pub fn count_of(c: &Connection, sql: &str, most: i64) -> Out<()> {
    if db::count(c, sql, [])? >= most { Err(user("error.too_many")) } else { Ok(()) }
}

/// Are two names of lines the same for a person?
pub fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// A column that holds JSON.
pub fn json_col(r: &Row, k: &str) -> rusqlite::Result<Value> {
    let text: Option<String> = r.get(k)?;
    text.map_or(Ok(Value::Null), |t| from_str(&t).map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, Type::Text, Box::new(e))))
}

pub fn map_col(r: &Row, k: &str) -> rusqlite::Result<Map<String, Value>> {
    Ok(json_col(r, k)?.as_object().cloned().unwrap_or_default())
}

/// The `{conflict}` answer: what the sent fields hold now.
pub fn conflict(rev: i64, sent: &Map<String, Value>, now: &Value) -> Value {
    let now: Map<String, Value> = sent.keys().map(|k| (k.clone(), now[k].clone())).collect();
    json!({ "conflict": { "rev": rev, "now": now } })
}

pub fn gone() -> Value {
    json!({ "gone": true })
}

/// For a `LIKE` with `ESCAPE '\'`.
pub fn like(q: &str) -> String {
    format!("%{}%", q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))
}

pub fn exec(c: &Connection, sql: &str, p: impl rusqlite::Params) -> Out<usize> {
    Ok(c.prepare_cached(sql)?.execute(p)?)
}
