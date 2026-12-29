//! Takes one save back: its rows as they were just before it, unless the same goals or the same money changed since.
use crate::db;
use crate::ledger;
use crate::rpc::{Out, user};
use rusqlite::types::{Value as Cell, ValueRef};
use rusqlite::{Connection, params_from_iter};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

const TABLES: [(&str, &str); 2] = [("goals", "id"), ("moves", "seq")];
const KEPT: [&str; 2] = ["capacity", "currency"];
/// Saves that can still be taken back.
const MOST: i64 = 20;

type Rows = BTreeMap<i64, Value>;

pub struct Before {
    tables: Vec<Rows>,
    settings: Map<String, Value>,
    draft: Value,
}

fn rows(c: &Connection, table: &str, key: &str) -> Out<Rows> {
    let mut q = c.prepare(&format!("SELECT * FROM {table}"))?;
    let names: Vec<String> = q.column_names().map(|n| n.to_string()).collect();
    let all = q.query_map([], |r| {
        let mut row = Map::new();
        for (i, name) in names.iter().enumerate() {
            row.insert(name.clone(), match r.get_ref(i)? {
                ValueRef::Integer(n) => json!(n),
                ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                _ => Value::Null,
            });
        }
        Ok(Value::Object(row))
    })?;
    let mut out = Rows::new();
    for row in all {
        let row = row?;
        out.insert(row[key].as_i64().unwrap_or(0), row);
    }
    Ok(out)
}

fn write(c: &Connection, table: &str, key: &str, id: i64, row: &Value) -> Out<()> {
    c.execute(&format!("DELETE FROM {table} WHERE {key} = ?1"), [id])?;
    let Some(row) = row.as_object() else { return Ok(()) };
    let names: Vec<&str> = row.keys().map(String::as_str).collect();
    let cells = row.values().map(|v| match v {
        Value::Number(n) => n.as_i64().map_or(Cell::Null, Cell::Integer),
        Value::String(s) => Cell::Text(s.clone()),
        _ => Cell::Null,
    });
    c.execute(&format!("INSERT INTO {table} ({}) VALUES ({})", names.join(", "), vec!["?"; names.len()].join(", ")), params_from_iter(cells))?;
    Ok(())
}

fn settings(c: &Connection) -> Out<Map<String, Value>> {
    KEPT.iter().map(|k| Ok((k.to_string(), db::setting(c, k)?))).collect()
}

pub fn before(c: &Connection) -> Out<Before> {
    let tables = TABLES.iter().map(|(t, k)| rows(c, t, k)).collect::<Out<_>>()?;
    Ok(Before { tables, settings: settings(c)?, draft: db::setting(c, "draft")? })
}

/// Goals and `pool` that a row of money touches.
fn touched(row: &Value) -> impl Iterator<Item = String> + '_ {
    ["src", "dst"].into_iter().filter_map(|side| match row[side].as_str() {
        Some("pool") => Some("pool".to_string()),
        Some("goal") => Some(row[format!("{side}_goal")].to_string()),
        _ => None,
    })
}

/// Keeps what a save changed. `None` when it changed nothing.
pub fn keep(c: &Connection, was: &Before, token: &str) -> Out<bool> {
    let now = before(c)?;
    let mut changed = Map::new();
    let mut places: BTreeSet<String> = BTreeSet::new();
    for ((table, _), (old, new)) in TABLES.iter().zip(was.tables.iter().zip(&now.tables)) {
        let ids: BTreeSet<i64> = old.keys().chain(new.keys()).copied().filter(|id| old.get(id) != new.get(id)).collect();
        for id in &ids {
            if *table == "goals" {
                places.insert(id.to_string());
            }
            for row in [old.get(id), new.get(id)].into_iter().flatten().filter(|_| *table == "moves") {
                places.extend(touched(row));
            }
        }
        changed.insert(table.to_string(), ids.iter().map(|id| json!([id, old.get(id), new.get(id)])).collect());
    }
    let set: Map<String, Value> = now.settings.iter().filter(|(k, v)| was.settings.get(*k) != Some(v)).map(|(k, v)| (k.clone(), json!([was.settings.get(k), v]))).collect();
    if set.is_empty() && changed.values().all(|v| v.as_array().is_some_and(Vec::is_empty)) {
        return Ok(false);
    }
    changed.insert("settings".into(), Value::Object(set));
    changed.insert("places".into(), json!(places));
    changed.insert("last".into(), json!(now.tables[1].keys().last().copied().unwrap_or(0)));
    changed.insert("draft".into(), if was.draft == now.draft { Value::Null } else { was.draft.clone() });
    c.execute("INSERT INTO changes (token, body) VALUES (?1, ?2)", (token, Value::Object(changed).to_string()))?;
    c.execute("DELETE FROM changes WHERE id <= (SELECT max(id) FROM changes) - ?1", [MOST])?;
    Ok(true)
}

pub fn back(c: &Connection, token: &str) -> Out<()> {
    let late = || user("error.undo_late");
    let body: String = db::one(c, "SELECT body FROM changes WHERE token = ?1", [token], |r| r.get(0))?.ok_or_else(late)?;
    let was: Value = serde_json::from_str(&body).map_err(|_| late())?;
    let now = before(c)?;
    let list = |table: &str| was[table].as_array().cloned().unwrap_or_default();
    for ((table, _), rows) in TABLES.iter().zip(&now.tables) {
        if list(table).iter().any(|r| r[0].as_i64().is_none_or(|id| rows.get(&id).unwrap_or(&Value::Null) != &r[2])) {
            return Err(late());
        }
    }
    let places: BTreeSet<&str> = was["places"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let last = was["last"].as_i64().unwrap_or(0);
    let since = now.tables[1].range(last + 1..).flat_map(|(_, row)| touched(row));
    if since.into_iter().any(|p| places.contains(p.as_str())) {
        return Err(late());
    }
    let set = was["settings"].as_object().cloned().unwrap_or_default();
    if set.iter().any(|(k, v)| now.settings.get(k).unwrap_or(&Value::Null) != &v[1]) {
        return Err(late());
    }
    let lows = ledger::lows(c)?;
    for (table, key) in TABLES {
        for r in list(table) {
            write(c, table, key, r[0].as_i64().unwrap_or(0), &r[1])?;
        }
    }
    if ledger::sank(&lows, &ledger::lows(c)?) {
        return Err(late());
    }
    for (k, v) in &set {
        db::put_setting(c, k, &v[0])?;
    }
    // Something new may be in the box by now: it is not written over.
    if was["draft"].is_object() && now.draft["text"].as_str().is_none_or(|t| t.trim().is_empty()) {
        db::put_setting(c, "draft", &was["draft"])?;
    }
    c.execute("DELETE FROM changes WHERE token = ?1", [token])?;
    Ok(())
}
