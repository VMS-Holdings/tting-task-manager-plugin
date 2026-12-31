//! One field at a time: what is stored is held against what the person saw when they began to write.
use plugin_kit::rpc::{BAD_PARAMS, Fault, Out, user};
use plugin_kit::rusqlite::types::Value as Cell;
use plugin_kit::rusqlite::{Connection, params, params_from_iter};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::db;

const BOOLS: [&str; 3] = ["star", "remind", "auto"];

pub enum Found {
    Same,
    /// The answer that tells what is stored now.
    Clash(Value),
    New,
}

fn blank(v: &Value) -> bool {
    v.is_null() || v == ""
}

fn alike(a: &Value, b: &Value) -> bool {
    a == b || (blank(a) && blank(b))
}

pub fn held(a: &Value, field: &str, now: &Value, value: &Value) -> Found {
    match a.get("was") {
        _ if now == value => Found::Same,
        Some(was) if a["force"] != true && !alike(was, now) => Found::Clash(clash(field, now)),
        _ => Found::New,
    }
}

fn clash(field: &str, now: &Value) -> Value {
    json!({ "clash": { "field": field, "now": now } })
}

pub fn unknown(field: &str) -> Fault {
    Fault(BAD_PARAMS, format!("no such field: {field}"))
}

pub fn yes_or_no(v: &Value) -> Out<Value> {
    v.as_bool().map(Value::Bool).ok_or_else(|| user("error.failed"))
}

/// As the history keeps it.
pub fn raw(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(t) => t.clone(),
        Value::Bool(b) => i64::from(*b).to_string(),
        v => v.to_string(),
    }
}

fn cell(v: &Value) -> Cell {
    match v {
        Value::Null => Cell::Null,
        Value::Bool(b) => Cell::Integer(i64::from(*b)),
        Value::Number(n) => n.as_i64().map_or(Cell::Null, Cell::Integer),
        v => Cell::Text(raw(v)),
    }
}

/// `table` and `column` are names from this code and never from a call.
pub fn stored(c: &Connection, table: &str, key: &str, column: &str, id: i64) -> Out<Value> {
    let found: Option<Cell> = db::one(c, &format!("SELECT {column} FROM {table} WHERE {key} = ?1"), [id], |r| r.get(0))?;
    Ok(match found.ok_or_else(|| user("error.gone"))? {
        Cell::Integer(n) if BOOLS.contains(&column) => json!(n != 0),
        Cell::Integer(n) => json!(n),
        Cell::Text(t) => json!(t),
        _ => Value::Null,
    })
}

pub fn put(c: &Connection, table: &str, key: &str, column: &str, id: i64, v: &Value) -> Out<()> {
    c.execute(&format!("UPDATE {table} SET {column} = ?1 WHERE {key} = ?2"), params![cell(v), id])?;
    Ok(())
}

/// Saves the fields of a form. When one of them is not as the form first saw it (`was`), nothing is saved and that field is told.
pub fn save(c: &Connection, table: &str, key: &str, id: i64, fields: &[(&str, Value)], a: &Value) -> Out<Option<Value>> {
    let mut new = vec![];
    for (field, value) in fields {
        let now = stored(c, table, key, field, id)?;
        if now == *value {
            continue;
        }
        if a["force"] != true && a["was"].get(field).is_some_and(|was| !alike(was, &now)) {
            return Ok(Some(clash(field, &now)));
        }
        new.push((*field, value));
    }
    for (field, value) in new {
        put(c, table, key, field, id, value)?;
    }
    Ok(None)
}

/// The conditions of a list. Every value in it goes in as a parameter, in the order of the marks.
pub struct Where {
    pub sql: String,
    pub args: Vec<Cell>,
}

impl Where {
    pub fn new(first: &str) -> Self {
        Where { sql: first.into(), args: vec![] }
    }

    pub fn and<T: Into<Cell>>(&mut self, sql: &str, args: impl IntoIterator<Item = T>) {
        self.sql.push_str(&format!(" AND ({sql})"));
        self.args.extend(args.into_iter().map(Into::into));
    }

    /// Every mark in `sql` gets the text that was looked for.
    pub fn find(&mut self, sql: &str, q: &str) {
        if !q.is_empty() {
            let like = format!("%{}%", q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
            let sql = sql.replace("LIKE ?", "LIKE ? ESCAPE '\\'");
            self.and(&sql, vec![like; sql.matches('?').count()]);
        }
    }

    /// The ids of one page. `sql` ends before its WHERE.
    pub fn page(&self, c: &Connection, sql: &str, order: &str, limit: i64, offset: i64) -> Out<Vec<i64>> {
        let args = self.args.iter().cloned().chain([Cell::Integer(limit), Cell::Integer(offset)]);
        Ok(db::all(c, &format!("{sql} WHERE {} ORDER BY {order} LIMIT ? OFFSET ?", self.sql), params_from_iter(args), |r| r.get(0))?)
    }
}

/// `limit` (50 unless it is given, 500 at most) and `offset`.
pub fn paged(a: &Value) -> (i64, i64) {
    (a["limit"].as_i64().unwrap_or(50).clamp(1, 500), a["offset"].as_i64().unwrap_or(0).max(0))
}

/// Puts rows, each with its `id`, in the order of `ids`.
pub fn in_order(ids: &[i64], mut rows: Vec<Value>) -> Vec<Value> {
    let place: std::collections::HashMap<i64, usize> = ids.iter().enumerate().map(|(n, id)| (*id, n)).collect();
    rows.sort_by_key(|r| r["id"].as_i64().and_then(|id| place.get(&id).copied()));
    rows
}
