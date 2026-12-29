//! Takes the last change back: the items, the rates and the record of the day as they were just before it.
use crate::records;
use crate::rpc::{Rpc, user};
use crate::{day, db};
use chrono::NaiveDate;
use rusqlite::types::{Value as Cell, ValueRef};
use rusqlite::{Connection, params_from_iter};
use serde_json::{Map, Value, json};

const KEPT: [&str; 3] = ["currency", "sample_tried", "sample_offer"];

fn rows(c: &Connection, sql: &str, date: Option<&str>) -> rusqlite::Result<Vec<Value>> {
    let mut q = c.prepare(sql)?;
    let names: Vec<String> = q.column_names().map(|n| n.to_string()).collect();
    q.query_map(params_from_iter(date), |r| {
        let cell = |i: usize| -> rusqlite::Result<Value> {
            Ok(match r.get_ref(i)? {
                ValueRef::Integer(n) => json!(n),
                ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                _ => Value::Null,
            })
        };
        names.iter().enumerate().map(|(i, n)| Ok((n.clone(), cell(i)?))).collect::<rusqlite::Result<Map<_, _>>>().map(Value::Object)
    })?
    .collect()
}

fn put(c: &Connection, table: &str, row: &Value, on_conflict: bool) -> rusqlite::Result<()> {
    let Some(row) = row.as_object() else { return Ok(()) };
    let names: Vec<&str> = row.keys().map(String::as_str).collect();
    let marks = vec!["?"; names.len()].join(", ");
    let sets = names.iter().map(|n| format!("{n} = excluded.{n}")).collect::<Vec<_>>().join(", ");
    let tail = if on_conflict { format!(" ON CONFLICT (id) DO UPDATE SET {sets}") } else { String::new() };
    let cells = row.values().map(|v| match v {
        Value::Number(n) => n.as_i64().map_or(Cell::Null, Cell::Integer),
        Value::String(s) => Cell::Text(s.clone()),
        _ => Cell::Null,
    });
    c.execute(&format!("INSERT INTO {table} ({}) VALUES ({marks}){tail}", names.join(", ")), params_from_iter(cells))?;
    Ok(())
}

/// Everything the next change can touch.
pub fn before(c: &Connection, today: NaiveDate) -> Rpc {
    let date = day::write(records::day_of(c, today)?);
    let settings = KEPT.iter().map(|k| Ok((k.to_string(), db::setting(c, k)?))).collect::<rusqlite::Result<Map<_, _>>>()?;
    Ok(json!({ "date": date, "items": rows(c, "SELECT * FROM items", None)?, "rates": rows(c, "SELECT * FROM rates", None)?, "settings": settings,
        "record": rows(c, "SELECT * FROM records WHERE date = ?1", Some(&date))?, "record_items": rows(c, "SELECT * FROM record_items WHERE date = ?1", Some(&date))? }))
}

/// Keeps what was before a change that is now written, and gives the word that takes it back.
pub fn keep(c: &Connection, mut before: Value, draft: Value) -> Rpc {
    before["draft"] = draft;
    let token = format!("{:x}-{:x}", day::now_ms(), db::changes(c)?);
    c.execute("DELETE FROM undo", [])?;
    c.execute("INSERT INTO undo (token, rev, body) VALUES (?1, ?2, ?3)", (&token, db::changes(c)?, before.to_string()))?;
    Ok(json!(token))
}

pub fn back(c: &Connection, token: &str) -> Rpc {
    let found = db::one(c, "SELECT rev, body FROM undo WHERE token = ?1", [token], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let (_, body) = found.filter(|f| db::changes(c).is_ok_and(|n| n == f.0)).ok_or_else(|| user("error.undo_late"))?;
    let was: Value = serde_json::from_str(&body).map_err(|_| user("error.undo_late"))?;
    let list = |k: &str| was[k].as_array().cloned().unwrap_or_default();
    c.execute("DELETE FROM record_items WHERE date = ?1", [was["date"].as_str()])?;
    c.execute("DELETE FROM records WHERE date = ?1", [was["date"].as_str()])?;
    let ids: Vec<Value> = list("items").iter().map(|i| i["id"].clone()).collect();
    c.execute("DELETE FROM items WHERE id NOT IN (SELECT value FROM json_each(?1))", [json!(ids).to_string()])?;
    c.execute("DELETE FROM rates", [])?;
    for (table, by_id) in [("items", true), ("rates", false)] {
        for row in list(table) {
            put(c, table, &row, by_id)?;
        }
    }
    for (table, key) in [("records", "record"), ("record_items", "record_items")] {
        for row in list(key) {
            put(c, table, &row, false)?;
        }
    }
    for (k, v) in was["settings"].as_object().into_iter().flatten() {
        db::put_setting(c, k, v)?;
    }
    c.execute("DELETE FROM undo", [])?;
    records::drop_looks(c)?;
    let mut draft = was["draft"].clone();
    // Something new is being written: it is not written over.
    let writing = db::setting(c, "draft")?;
    if writing["text"].as_str().is_some_and(|t| !t.trim().is_empty()) || writing["preview"].is_object() {
        draft = Value::Null;
    }
    if draft.is_object() {
        db::put_setting(c, "draft", &draft)?;
    }
    db::touch(c)?;
    Ok(json!({ "draft": draft }))
}
