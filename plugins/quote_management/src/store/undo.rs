//! Taking a change back: the rows as they were, and a mark of how the change left them. When they are no longer that way,
//! something else changed them since, and nothing is taken back.
use crate::store::json_of;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::types::{Value as Sql, ValueRef};
use plugin_kit::rusqlite::{Connection, params_from_iter};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{db, now_ms, unique};
use std::hash::{DefaultHasher, Hash, Hasher};

const KEPT: i64 = 40;
/// The name `rowid` has among the columns of a kept row.
const ROW: &str = "_row";

type Kept = Map<String, Value>;

/// Rows of one table, found by a condition with one value.
struct Set {
    table: String,
    find: String,
    key: Value,
    rows: Vec<Kept>,
}

pub struct Before(Vec<Set>);

fn sql_of(v: &Value) -> Sql {
    match v {
        Value::Null => Sql::Null,
        Value::Number(n) => Sql::Integer(n.as_i64().unwrap_or(0)),
        Value::String(s) => Sql::Text(s.clone()),
        other => Sql::Text(other.to_string()),
    }
}

fn rows(c: &Connection, table: &str, find: &str, key: &Value) -> Out<Vec<Kept>> {
    let mut stmt = c.prepare_cached(&format!("SELECT rowid AS {ROW}, * FROM {table} WHERE {find} ORDER BY rowid"))?;
    let names: Vec<String> = stmt.column_names().map(|n| n.to_string()).collect();
    let found = stmt.query_map([sql_of(key)], |r| {
        let mut row = Kept::new();
        for (n, name) in names.iter().enumerate() {
            let value = match r.get_ref(n)? {
                ValueRef::Integer(i) => json!(i),
                ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                _ => Value::Null,
            };
            // With a primary key of whole numbers, SQLite calls the row id by the name of that key.
            row.insert(if n == 0 { ROW.to_string() } else { name.clone() }, value);
        }
        Ok(row)
    })?;
    Ok(found.collect::<Result<_, _>>()?)
}

fn mark(rows: &[Kept]) -> String {
    let mut h = DefaultHasher::new();
    json!(rows).to_string().hash(&mut h);
    format!("{:x}", h.finish())
}

impl Before {
    /// `sets`: table, condition with `?1`, and its value. Tables others refer to come first.
    pub fn keep(c: &Connection, sets: &[(&str, &str, Value)]) -> Out<Self> {
        let mut out = Before(vec![]);
        for (table, find, key) in sets {
            out.add(c, table, find, key.clone())?;
        }
        Ok(out)
    }

    pub fn add(&mut self, c: &Connection, table: &str, find: &str, key: Value) -> Out<()> {
        let rows = rows(c, table, find, &key)?;
        self.0.push(Set { table: table.into(), find: find.into(), key, rows });
        Ok(())
    }

    /// Rows the change itself makes: taking it back removes them.
    pub fn made(&mut self, table: &str, find: &str, key: Value) {
        self.0.push(Set { table: table.into(), find: find.into(), key, rows: vec![] });
    }

    /// Call it after the change.
    pub fn token(self, c: &Connection) -> Out<String> {
        let mut sets = vec![];
        for s in self.0 {
            let after = mark(&rows(c, &s.table, &s.find, &s.key)?);
            sets.push(json!({ "table": s.table, "find": s.find, "key": s.key, "before": s.rows, "after": after }));
        }
        let token = unique();
        c.execute("INSERT INTO undo (token, at, data) VALUES (?1, ?2, ?3)", (&token, now_ms(), json!(sets).to_string()))?;
        c.execute("DELETE FROM undo WHERE rowid NOT IN (SELECT rowid FROM undo ORDER BY rowid DESC LIMIT ?1)", [KEPT])?;
        Ok(token)
    }
}

/// For what was only added: `{ "customers": [ids], "items": [ids], "docs": [ids], "payments": [ids] }`. Taking it back removes them.
/// Payments that are allocated change their invoices: put those in `docs` too, or use [`Before`].
pub fn undoable(c: &Connection, made: &Value) -> Out<String> {
    let mut out = Before(vec![]);
    let ids = |what: &str| made[what].as_array().cloned().unwrap_or_default();
    for id in ids("customers") {
        out.made("customers", "id = ?1", id.clone());
        out.made("contacts", "customer_id = ?1", id.clone());
        out.made("payers", "customer_id = ?1", id.clone());
        out.made("comments", "owner = 'customer' AND owner_id = ?1", id);
    }
    for id in ids("items") {
        out.made("items", "id = ?1", id);
    }
    for id in ids("docs") {
        used_number(c, &mut out, "SELECT kind, number FROM docs WHERE id = ?1", &id)?;
        out.made("docs", "id = ?1", id.clone());
        out.made("doc_lines", "doc_id = ?1", id.clone());
        out.made("doc_links", "to_id = ?1", id.clone());
        out.made("comments", "owner = 'doc' AND owner_id = ?1", id);
    }
    for id in ids("payments") {
        used_number(c, &mut out, "SELECT 'payment', number FROM payments WHERE id = ?1", &id)?;
        out.made("payments", "id = ?1", id.clone());
        out.made("allocations", "payment_id = ?1", id.clone());
        out.made("comments", "owner = 'payment' AND owner_id = ?1", id);
    }
    out.token(c)
}

fn used_number(c: &Connection, out: &mut Before, sql: &str, id: &Value) -> Out<()> {
    let found: Option<(String, String)> = db::one(c, sql, [sql_of(id)], |r| Ok((r.get(0)?, r.get(1)?)))?;
    if let Some((kind, number)) = found {
        out.made("used_numbers", "kind = json_extract(?1, '$[0]') AND number = json_extract(?1, '$[1]')", json!(json!([kind, number]).to_string()));
    }
    Ok(())
}

pub fn back(c: &Connection, token: &str) -> Rpc {
    let changed = || user("error.undo_changed");
    let data: String = db::one(c, "SELECT data FROM undo WHERE token = ?1", [token], |r| r.get(0))?.ok_or_else(changed)?;
    let sets = json_of(&data);
    let mut work = vec![];
    for s in sets.as_array().into_iter().flatten() {
        let (table, find) = (s["table"].as_str().unwrap_or_default(), s["find"].as_str().unwrap_or_default());
        let now = rows(c, table, find, &s["key"])?;
        if json!(mark(&now)) != s["after"] {
            return Err(changed());
        }
        work.push((table, now, &s["before"]));
    }
    // Rows come back in any order; what they refer to is checked at the end.
    c.execute_batch("PRAGMA defer_foreign_keys = ON")?;
    for (table, now, before) in work {
        let before: Vec<&Kept> = before.as_array().into_iter().flatten().filter_map(Value::as_object).collect();
        for row in now.iter().filter(|r| !before.iter().any(|b| b[ROW] == r[ROW])) {
            c.execute(&format!("DELETE FROM {table} WHERE rowid = ?1"), [sql_of(&row[ROW])])?;
        }
        for row in before {
            let there = now.iter().find(|r| r[ROW] == row[ROW]);
            put(c, table, row, there)?;
        }
    }
    if db::one(c, "SELECT 1 FROM pragma_foreign_key_check LIMIT 1", [], |_| Ok(()))?.is_some() {
        return Err(changed());
    }
    c.execute("DELETE FROM undo WHERE token = ?1", [token])?;
    db::bump(c)?;
    Ok(json!({}))
}

fn put(c: &Connection, table: &str, row: &Kept, there: Option<&Kept>) -> Out<()> {
    let mut row = row.clone();
    if let Some(rev) = there.and_then(|t| t.get("rev")).and_then(Value::as_i64) {
        row.insert("rev".into(), json!(rev + 1));
    }
    let id = row.remove(ROW).unwrap_or(Value::Null);
    let names: Vec<&String> = row.keys().collect();
    let marks: Vec<String> = (2..names.len() + 2).map(|n| format!("?{n}")).collect();
    let sql = if there.is_some() {
        format!("UPDATE {table} SET {} WHERE rowid = ?1", names.iter().zip(&marks).map(|(n, m)| format!("{n} = {m}")).collect::<Vec<_>>().join(", "))
    } else {
        format!("INSERT INTO {table} (rowid, {}) VALUES (?1, {})", names.iter().map(|n| n.as_str()).collect::<Vec<_>>().join(", "), marks.join(", "))
    };
    c.execute(&sql, params_from_iter(std::iter::once(sql_of(&id)).chain(row.values().map(sql_of))))?;
    Ok(())
}
