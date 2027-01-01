//! One way back for every change: the rows it touched as they were, and as they are after it. The newest 50 are kept.
use plugin_kit::db::{bump, one};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::types::{Value as Cell, ValueRef};
use plugin_kit::rusqlite::{Connection, params_from_iter};
use plugin_kit::serde_json::{Map, Value, from_str, json};
use plugin_kit::{now_ms, unique};

const KEPT: i64 = 50;

/// The columns a row is found by.
fn keys(table: &str) -> &'static [&'static str] {
    match table {
        "links" => &["file", "card"],
        "cleared" => &["key"],
        "suggestions" => &["card"],
        _ => &["id"],
    }
}

pub fn cell(v: &Value) -> Cell {
    match v {
        Value::String(s) => Cell::Text(s.clone()),
        Value::Bool(b) => Cell::Integer(i64::from(*b)),
        Value::Number(n) => n.as_i64().map_or(Cell::Null, Cell::Integer),
        _ => Cell::Null,
    }
}

fn find(table: &str) -> String {
    keys(table)
        .iter()
        .enumerate()
        .map(|(n, k)| format!("{k} = ?{}", n + 1))
        .collect::<Vec<_>>()
        .join(" AND ")
}

fn row(c: &Connection, table: &str, key: &[Value]) -> Out<Option<Map<String, Value>>> {
    let sql = format!("SELECT * FROM {table} WHERE {}", find(table));
    let found = one(c, &sql, params_from_iter(key.iter().map(cell)), |r| {
        let names: Vec<String> = r.as_ref().column_names().map(ToString::to_string).collect();
        names
            .into_iter()
            .enumerate()
            .map(|(n, name)| {
                let v = match r.get_ref(n)? {
                    ValueRef::Integer(i) => json!(i),
                    ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                    _ => Value::Null,
                };
                Ok((name, v))
            })
            .collect::<plugin_kit::rusqlite::Result<Map<String, Value>>>()
    })?;
    Ok(found)
}

/// What is compared to see that nobody changed a row since: its count of changes, or all of it.
fn mark(row: Option<&Map<String, Value>>) -> Value {
    row.map_or(Value::Null, |r| {
        r.get("rev").cloned().unwrap_or_else(|| json!(r))
    })
}

/// A row before a change: its table, its key, and its columns. None when it was not there.
type Was = (&'static str, Vec<Value>, Option<Map<String, Value>>);

/// The rows a change is about to touch.
#[derive(Default)]
pub struct Keep(Vec<Was>);

impl Keep {
    /// Call it before the row is changed or removed. The first call for a row counts.
    pub fn hold(&mut self, c: &Connection, table: &'static str, key: &[Value]) -> Out<()> {
        if !self.0.iter().rev().any(|(t, k, _)| *t == table && k == key) {
            let was = row(c, table, key)?;
            self.0.push((table, key.to_vec(), was));
        }
        Ok(())
    }

    pub fn id(&mut self, c: &Connection, table: &'static str, id: i64) -> Out<()> {
        self.hold(c, table, &[json!(id)])
    }

    /// A row that was not there before.
    pub fn made(&mut self, table: &'static str, id: i64) {
        self.0.push((table, vec![json!(id)], None));
    }

    /// Ends the change: counts it, and gives the token its undo takes. Null when nothing was touched.
    pub fn done(self, c: &Connection) -> Rpc {
        bump(c)?;
        if self.0.is_empty() {
            return Ok(Value::Null);
        }
        let mut held = vec![];
        for (table, key, was) in self.0 {
            let now = row(c, table, &key)?;
            if was.is_none() && now.is_none() {
                continue;
            }
            // Of a row that is only taken away again, nothing but the mark is needed.
            let after = if was.is_some() {
                json!(now)
            } else {
                Value::Null
            };
            held.push(json!({ "table": table, "key": key, "was": was, "after": after, "mark": mark(now.as_ref()) }));
        }
        let token = unique();
        c.execute(
            "INSERT INTO undos (token, at, held) VALUES (?1, ?2, ?3)",
            (&token, now_ms(), json!(held).to_string()),
        )?;
        c.execute("DELETE FROM undos WHERE rowid NOT IN (SELECT rowid FROM undos ORDER BY rowid DESC LIMIT ?1)", [KEPT])?;
        Ok(json!(token))
    }
}

const TABLES: [&str; 9] = [
    "purposes",
    "projects",
    "cards",
    "splits",
    "files",
    "links",
    "requests",
    "cleared",
    "suggestions",
];

pub fn undo(c: &Connection, args: &Value) -> Rpc {
    let late = || user("error.undo_late");
    let token = s(args, "token");
    let held: String = one(
        c,
        "SELECT held FROM undos WHERE token = ?1",
        [&token],
        |r| r.get(0),
    )?
    .ok_or_else(late)?;
    let held: Vec<Value> = from_str(&held).map_err(|_| late())?;
    let mut rows = vec![];
    for h in &held {
        let table = *TABLES.iter().find(|t| h["table"] == **t).ok_or_else(late)?;
        let key = h["key"].as_array().ok_or_else(late)?;
        let now = row(c, table, key)?;
        if mark(now.as_ref()) != h["mark"] {
            return Err(late());
        }
        rows.push((table, key, h, now));
    }
    // The rows go back in no order of who refers to whom.
    c.pragma_update(None, "defer_foreign_keys", true)?;
    for (table, key, h, now) in &rows {
        if h["was"].is_null() && now.is_some() {
            c.execute(
                &format!("DELETE FROM {table} WHERE {}", find(table)),
                params_from_iter(key.iter().map(cell)),
            )?;
        }
    }
    for (table, key, h, now) in &rows {
        let Some(was) = h["was"].as_object() else {
            continue;
        };
        match now {
            None => {
                let marks = (1..=was.len())
                    .map(|n| format!("?{n}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                c.execute(
                    &format!(
                        "INSERT INTO {table} ({}) VALUES ({marks})",
                        was.keys().cloned().collect::<Vec<_>>().join(", ")
                    ),
                    params_from_iter(was.values().map(cell)),
                )?;
            }
            // Only what the change wrote: a proof may have been read in between.
            Some(now) => {
                for (name, v) in was
                    .iter()
                    .filter(|(name, v)| h["after"][name.as_str()] != **v && *name != "rev")
                {
                    let n = key.len() + 1;
                    let values = key.iter().map(cell).chain([cell(v)]);
                    c.execute(
                        &format!("UPDATE {table} SET {name} = ?{n} WHERE {}", find(table)),
                        params_from_iter(values),
                    )?;
                }
                if now.contains_key("rev") {
                    c.execute(
                        &format!("UPDATE {table} SET rev = rev + 1 WHERE {}", find(table)),
                        params_from_iter(key.iter().map(cell)),
                    )?;
                }
            }
        }
    }
    // What was added has been used since: it cannot go without taking that along.
    if one(
        c,
        "SELECT 1 FROM pragma_foreign_key_check LIMIT 1",
        [],
        |_| Ok(()),
    )?
    .is_some()
    {
        return Err(late());
    }
    c.execute("DELETE FROM undos WHERE token = ?1", [&token])?;
    bump(c)?;
    Ok(json!({}))
}
