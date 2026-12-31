//! One change: who asks, on which data, and what every touched row was before, so that `undo` can put it back.
use super::Res;
use crate::cx::{Cx, How};
use plugin_kit::db;
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::types::ValueRef;
use plugin_kit::rusqlite::{Connection, Row};
use plugin_kit::serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::collections::HashSet;

const DAY: i64 = 86_400_000;
const UNDO_DAYS: i64 = 7;

/// A table whose rows `undo` can put back, by its place in this list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Table {
    Records,
    Addresses,
    Links,
    StageLog,
    Activities,
    ActivityLinks,
    Files,
}

impl Table {
    pub const ALL: [Table; 7] =
        [Table::Records, Table::Addresses, Table::Links, Table::StageLog, Table::Activities, Table::ActivityLinks, Table::Files];

    pub fn name(self) -> &'static str {
        ["records", "addresses", "links", "stage_log", "activities", "activity_links", "files"][self as usize]
    }

    /// The condition that finds one row. Tables with one key ignore the second.
    pub fn at(self) -> &'static str {
        match self {
            Table::Links => "record = ?1 AND other = ?2",
            Table::ActivityLinks => "activity = ?1 AND record = ?2",
            _ => "id = ?1 AND ?2 = 0",
        }
    }
}

pub type Key = (Table, i64, i64);

/// The rows seen so far, and each as it was before in the order of the changes.
type Touched = (HashSet<Key>, Vec<(Key, Value)>);

pub struct Work<'a> {
    pub cx: &'a Cx,
    pub c: &'a Connection,
    pub batch: String,
    log: bool,
    touched: RefCell<Touched>,
    files: RefCell<Vec<String>>,
}

impl<'a> Work<'a> {
    pub fn new(cx: &'a Cx, c: &'a Connection, args: &Value, log: bool) -> Self {
        let batch = args["batch"].as_str().filter(|b| !b.is_empty() && b.len() <= 80).map_or_else(plugin_kit::unique, String::from);
        Work { cx, c, batch, log, touched: RefCell::default(), files: RefCell::default() }
    }

    /// Must come before the row changes.
    pub fn touch(&self, key: Key) -> Out<()> {
        if self.log && !self.touched.borrow().0.contains(&key) {
            let before = row(self.c, key)?;
            self.note(key, before);
        }
        Ok(())
    }

    /// A row that was not there before.
    pub fn made(&self, key: Key) {
        if self.log {
            self.note(key, Value::Null);
        }
    }

    fn note(&self, key: Key, before: Value) {
        let mut t = self.touched.borrow_mut();
        if t.0.insert(key) {
            t.1.push((key, before));
        }
    }

    pub fn file_gone(&self, path: String) {
        self.files.borrow_mut().push(path);
    }

    pub fn remove_files(&self) {
        for path in self.files.borrow().iter() {
            let _ = std::fs::remove_file(self.cx.env.data.join("files").join(path));
        }
    }

    pub fn finish(&self) -> Res<()> {
        let mut rows = vec![];
        for ((table, a, b), before) in &self.touched.borrow().1 {
            let after = row(self.c, (*table, *a, *b))?;
            if *before != after {
                rows.push(json!([*table as usize, a, b, before, after]));
            }
        }
        if rows.is_empty() {
            return Ok(());
        }
        // A batch of many calls, such as an import, adds one part for each instead of writing a growing one again.
        let last: Option<String> =
            db::one(self.c, "SELECT max(batch) FROM undos WHERE batch >= ?1 || '/' AND batch < ?1 || '0'", [&self.batch], |r| r.get(0))?.flatten();
        let n = last.and_then(|l| l.rsplit('/').next()?.parse::<u32>().ok()).map_or(0, |n| n + 1);
        let data = Value::Array(rows).to_string();
        self.c.prepare_cached("INSERT INTO undos (batch, at, data) VALUES (?1, ?2, ?3)")?.execute((
            format!("{}/{n:06}", self.batch),
            self.cx.now,
            data,
        ))?;
        if n == 0 {
            self.c.execute("DELETE FROM undos WHERE at < ?1", [self.cx.now - UNDO_DAYS * DAY])?;
        }
        Ok(())
    }

    pub fn history(&self, record: i64, field: &str, old: &Value, new: &Value, how: How) -> Out<()> {
        self.c.prepare_cached("INSERT INTO history (record, field, old, new, at, how, batch) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?.execute((
            record,
            field,
            old.to_string(),
            new.to_string(),
            self.cx.now,
            how.key(),
            &self.batch,
        ))?;
        Ok(())
    }
}

/// An id no row of the table ever had, so that an old undo or an open screen never meets a stranger under it.
pub fn fresh_id(c: &Connection, table: &str) -> Out<i64> {
    let top = db::setting(c, &format!("top_{table}"))?.as_i64().unwrap_or(0);
    Ok(top.max(db::count(c, &format!("SELECT coalesce(max(id), 0) FROM {table}"), [])?) + 1)
}

/// Must come before the row is deleted.
pub fn retire_id(c: &Connection, table: &str, id: i64) -> Out<()> {
    let key = format!("top_{table}");
    if db::setting(c, &key)?.as_i64().unwrap_or(0) < id {
        db::put_setting(c, &key, &json!(id))?;
    }
    Ok(())
}

/// A stored row without its empty columns, or null when it is not there.
pub fn row(c: &Connection, (table, a, b): Key) -> Out<Value> {
    let sql = format!("SELECT * FROM {} WHERE {}", table.name(), table.at());
    Ok(db::one(c, &sql, (a, b), whole)?.unwrap_or(Value::Null))
}

fn whole(r: &Row) -> plugin_kit::rusqlite::Result<Value> {
    let mut out = Map::new();
    for (i, name) in r.as_ref().column_names().enumerate() {
        let v = cell(r.get_ref(i)?);
        if !v.is_null() {
            out.insert(name.to_string(), v);
        }
    }
    Ok(Value::Object(out))
}

pub fn cell(v: ValueRef) -> Value {
    match v {
        ValueRef::Integer(n) => json!(n),
        ValueRef::Real(n) => json!(n),
        ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
        ValueRef::Null | ValueRef::Blob(_) => Value::Null,
    }
}

/// For binding a JSON value to a column.
pub fn bind(v: &Value) -> plugin_kit::rusqlite::types::Value {
    use plugin_kit::rusqlite::types::Value as Sql;
    match v {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer(i64::from(*b)),
        Value::Number(n) => n.as_i64().map_or_else(|| Sql::Real(n.as_f64().unwrap_or(0.0)), Sql::Integer),
        Value::String(s) => Sql::Text(s.clone()),
        other => Sql::Text(other.to_string()),
    }
}
