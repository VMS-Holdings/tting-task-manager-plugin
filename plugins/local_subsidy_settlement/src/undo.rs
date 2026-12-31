//! Taking a change back. A change remembers each row it touches as it was, and which `rev` it left behind: a row that has another
//! one by now was changed again, and nothing is taken back.
use crate::store::refuse;
use plugin_kit::db;
use plugin_kit::rpc::{Fault, Out, Rpc};
use plugin_kit::rusqlite::types::{Value as Sql, ValueRef};
use plugin_kit::rusqlite::{self, Connection, params_from_iter};
use plugin_kit::serde_json::{self, Map, Value, json};
use std::collections::HashSet;

const KEPT_MS: i64 = 10 * 60 * 1000;
const TABLES: [&str; 7] = ["lines", "spendings", "cancels", "categories", "returns", "reasons", "forms"];

/// Also `id` of every table but `reasons`, which has none.
fn row(c: &Connection, table: &str, id: i64) -> Out<Option<Value>> {
    let mut found = c.prepare_cached(&format!("SELECT * FROM {table} WHERE rowid = ?1"))?;
    let names: Vec<String> = found.column_names().map(|n| n.to_string()).collect();
    let mut rows = found.query([id])?;
    let Some(r) = rows.next()? else { return Ok(None) };
    let mut out = Map::new();
    for (n, name) in names.into_iter().enumerate() {
        let v = match r.get_ref(n)? {
            ValueRef::Integer(i) => json!(i),
            ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
            _ => Value::Null,
        };
        out.insert(name, v);
    }
    Ok(Some(Value::Object(out)))
}

fn rev(c: &Connection, table: &str, id: i64) -> Out<Option<i64>> {
    Ok(db::one(c, &format!("SELECT rev FROM {table} WHERE rowid = ?1"), [id], |r| r.get(0))?)
}

/// SQLite gives the id of the last row away again once it is deleted. A screen that still shows the old row would then change the new one.
pub fn new_id(c: &Connection, table: &str) -> Out<i64> {
    let most = db::count(c, &format!("SELECT coalesce(max(rowid), 0) FROM {table}"), [])?;
    Ok(most.max(db::setting(c, "top_id")?.as_i64().unwrap_or(0)) + 1)
}

pub fn delete(c: &Connection, table: &str, id: i64) -> Out<()> {
    c.prepare_cached(&format!("DELETE FROM {table} WHERE rowid = ?1"))?.execute([id])?;
    if db::setting(c, "top_id")?.as_i64().unwrap_or(0) < id {
        db::put_setting(c, "top_id", &json!(id))?;
    }
    Ok(())
}

pub struct Keep<'a> {
    c: &'a Connection,
    project: Option<i64>,
    rows: Vec<(&'static str, i64, Option<Value>)>,
    seen: HashSet<(&'static str, i64)>,
}

impl<'a> Keep<'a> {
    pub fn new(c: &'a Connection, project: Option<i64>) -> Self {
        Keep { c, project, rows: vec![], seen: HashSet::new() }
    }

    /// Before a row is changed or deleted.
    pub fn was(&mut self, table: &'static str, id: i64) -> Out<()> {
        if self.seen.insert((table, id)) {
            let before = row(self.c, table, id)?;
            self.rows.push((table, id, before));
        }
        Ok(())
    }

    /// After a row was added.
    pub fn added(&mut self, table: &'static str, id: i64) {
        if self.seen.insert((table, id)) {
            self.rows.push((table, id, None));
        }
    }

    pub fn delete(&mut self, table: &'static str, id: i64) -> Out<()> {
        self.was(table, id)?;
        delete(self.c, table, id)
    }

    /// What hangs on this row changed, so whoever has it open has to look again.
    pub fn touch(&mut self, table: &'static str, id: i64) -> Out<()> {
        self.was(table, id)?;
        self.c.prepare_cached(&format!("UPDATE {table} SET rev = rev + 1 WHERE rowid = ?1"))?.execute([id])?;
        Ok(())
    }

    /// The token that takes it all back.
    pub fn done(self) -> Out<String> {
        let c = self.c;
        let rows = self.rows.into_iter().map(|(t, id, before)| Ok(json!([t, id, before, rev(c, t, id)?]))).collect::<Out<Vec<Value>>>()?;
        let (token, now) = (plugin_kit::unique(), plugin_kit::now_ms());
        c.execute("DELETE FROM undo WHERE at < ?1", [now - KEPT_MS])?;
        c.execute("INSERT INTO undo (token, project, at, data) VALUES (?1, ?2, ?3, ?4)", (&token, self.project, now, json!(rows).to_string()))?;
        Ok(token)
    }
}

fn changed() -> Fault {
    refuse("error.undo_changed", json!({}))
}

fn put(c: &Connection, table: &str, id: i64, was: &Value, rev: i64) -> Out<()> {
    let was = was.as_object().ok_or_else(changed)?;
    let mut names: Vec<&str> = was.keys().map(String::as_str).collect();
    let mut values: Vec<Sql> = was
        .iter()
        .map(|(k, v)| match v {
            _ if k == "rev" => Sql::Integer(rev),
            Value::Number(n) => Sql::Integer(n.as_i64().unwrap_or(0)),
            Value::String(s) => Sql::Text(s.clone()),
            _ => Sql::Null,
        })
        .collect();
    if !was.contains_key("id") {
        names.push("rowid");
        values.push(Sql::Integer(id));
    }
    let marks = vec!["?"; names.len()].join(", ");
    match c.prepare_cached(&format!("INSERT INTO {table} ({}) VALUES ({marks})", names.join(", ")))?.execute(params_from_iter(values)) {
        // Something new has taken its place since, such as interest entered again.
        Err(e) if e.sqlite_error_code() == Some(rusqlite::ErrorCode::ConstraintViolation) => Err(changed()),
        done => Ok(done.map(|_| ())?),
    }
}

/// Does everything a row names still exist? Categories and accounts may have gone without touching the row itself.
fn stands(c: &Connection, table: &str, id: i64) -> Out<bool> {
    let sql = match table {
        "lines" => "SELECT count(*) FROM lines x JOIN accounts a ON a.id = x.account WHERE x.id = ?1",
        "spendings" => "SELECT count(*) FROM spendings x JOIN categories k ON k.id = x.category AND k.project = x.project WHERE x.id = ?1 AND (x.line IS NULL OR x.line IN (SELECT id FROM lines))",
        "cancels" => "SELECT count(*) FROM cancels x JOIN spendings s ON s.id = x.spending WHERE x.id = ?1 AND (x.line IS NULL OR x.line IN (SELECT id FROM lines))",
        "reasons" => "SELECT count(*) FROM reasons x JOIN categories k ON k.id = x.category WHERE x.rowid = ?1",
        _ => return Ok(true),
    };
    Ok(db::count(c, sql, [id])? > 0)
}

/// Takes a change back, once and within ten minutes.
pub fn undo(c: &Connection, token: &str, now: i64) -> Rpc {
    let found: Option<(Option<i64>, i64, String)> = db::one(c, "SELECT project, at, data FROM undo WHERE token = ?1", [token], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let Some((project, _, data)) = found.filter(|(_, at, _)| now - at <= KEPT_MS) else {
        return Err(refuse("error.undo_gone", json!({})));
    };
    let rows: Vec<(String, i64, Option<Value>, Option<i64>)> = serde_json::from_str(&data).map_err(|_| changed())?;
    let rows: Vec<(&str, i64, Option<Value>, Option<i64>)> =
        rows.into_iter().map(|(t, id, was, after)| Ok((*TABLES.iter().find(|x| **x == t).ok_or_else(changed)?, id, was, after))).collect::<Out<_>>()?;
    for (table, id, _, after) in &rows {
        if rev(c, table, *id)? != *after {
            return Err(changed());
        }
    }
    for (table, id, _, after) in &rows {
        if after.is_some() {
            delete(c, table, *id)?;
        }
    }
    for (table, id, was, after) in &rows {
        if let Some(was) = was {
            put(c, table, *id, was, was["rev"].as_i64().unwrap_or(0).max(after.unwrap_or(0)) + 1)?;
        }
    }
    for (table, id, was, _) in &rows {
        if was.is_some() && !stands(c, table, *id)? {
            return Err(changed());
        }
    }
    if rows.iter().any(|r| r.0 == "categories") {
        let same = "SELECT count(*) FROM categories a JOIN categories b ON a.project = b.project AND a.id < b.id AND lower(trim(a.name)) = lower(trim(b.name)) WHERE a.project = ?1";
        if db::count(c, same, [project])? > 0 {
            return Err(changed());
        }
        c.execute("UPDATE projects SET rev = rev + 1 WHERE id = ?1", [project])?;
    }
    c.execute("DELETE FROM undo WHERE token = ?1", [token])?;
    db::bump(c)?;
    Ok(json!({ "ok": true }))
}
