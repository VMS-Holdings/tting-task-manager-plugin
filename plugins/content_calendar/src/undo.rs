//! One press of undo: the rows as they were before a change. A row that changed again since is left alone.
use crate::db;
use crate::ideas;
use crate::model::{Cx, key};
use crate::rpc::{Out, Rpc, user};
use crate::when::DAY;
use rusqlite::types::{Value as Sql, ValueRef};
use rusqlite::{Connection, params_from_iter};
use serde_json::{Map, Value, json};

fn row(c: &Connection, sql: &str, id: i64) -> Out<Vec<Value>> {
    let mut stmt = c.prepare_cached(sql)?;
    let names: Vec<String> = stmt.column_names().map(|n| n.to_string()).collect();
    let rows = stmt.query_map([id], |r| {
        let mut m = Map::new();
        for (i, n) in names.iter().enumerate() {
            m.insert(n.clone(), match r.get_ref(i)? {
                ValueRef::Integer(n) => json!(n),
                ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                _ => Value::Null,
            });
        }
        Ok(Value::Object(m))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn snapshot(c: &Connection, table: &str, id: i64) -> Out<Value> {
    let mut was = row(c, &format!("SELECT * FROM {table} WHERE id = ?1"), id)?.pop().unwrap_or(Value::Null);
    if table == "posts" && was.is_object() {
        was["variants"] = Value::Array(row(c, "SELECT * FROM variants WHERE post_id = ?1 ORDER BY pos", id)?);
    }
    Ok(was)
}

fn sql(v: &Value) -> Sql {
    match v {
        Value::Null => Sql::Null,
        Value::String(s) => Sql::Text(s.clone()),
        v => Sql::Integer(v.as_i64().unwrap_or(0)),
    }
}

#[derive(Default)]
pub struct Track {
    /// `(table, id, the row before, or null when it was not there)`
    seen: Vec<(&'static str, i64, Value)>,
    /// Rows that go back together or not at all.
    ties: Vec<Vec<(&'static str, i64)>>,
}

impl Track {
    pub fn before(&mut self, c: &Connection, table: &'static str, id: i64) -> Out<()> {
        if !self.seen.iter().any(|s| s.0 == table && s.1 == id) {
            self.seen.push((table, id, snapshot(c, table, id)?));
        }
        Ok(())
    }

    pub fn made(&mut self, table: &'static str, id: i64) {
        self.seen.push((table, id, Value::Null));
    }

    pub fn tie(&mut self, rows: Vec<(&'static str, i64)>) {
        self.ties.push(rows);
    }

    /// How many rows were there before and are not the same now.
    pub fn save(self, c: &Connection, now: i64) -> Out<String> {
        let mut items = vec![];
        for (table, id, was) in self.seen {
            let rev: Option<i64> = db::one(c, &format!("SELECT rev FROM {table} WHERE id = ?1"), [id], |r| r.get(0))?;
            if rev.is_some() && rev != was["rev"].as_i64() {
                items.push(json!({ "table": table, "id": id, "was": was, "rev": rev }));
            }
        }
        store(c, now, &json!({ "items": items, "ties": self.ties }))
    }
}

pub fn store(c: &Connection, now: i64, data: &Value) -> Out<String> {
    let token = key();
    c.execute("DELETE FROM undos WHERE at < ?1", [now - DAY])?;
    c.execute("INSERT INTO undos (token, data, at) VALUES (?1, ?2, ?3)", (&token, data.to_string(), now))?;
    Ok(token)
}

fn put_back(c: &Connection, item: &Value) -> Out<()> {
    let (table, id) = (item["table"].as_str().unwrap_or_default(), item["id"].as_i64().unwrap_or(0));
    if item["was"].is_null() {
        c.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])?;
        return Ok(());
    }
    let mut was = item["was"].as_object().cloned().unwrap_or_default();
    let variants = was.remove("variants");
    was.remove("id");
    was.insert("rev".into(), json!(item["rev"].as_i64().unwrap_or(0) + 1));
    if table == "posts" {
        let now = snapshot(c, table, id)?;
        // Saving wrote the rows of an unchanged text again, under new ids.
        let said = |v: &Value| v.as_array().into_iter().flatten().map(|v| [v["channel_id"].to_string(), v["kind"].to_string(), v["parts"].to_string(), v["extra"].to_string(), v["files"].to_string()]).collect::<Vec<_>>();
        let same = said(&now["variants"]) == said(variants.as_ref().unwrap_or(&Value::Null)) && now["tags"] == was["tags"];
        was.insert("content_rev".into(), json!(now["content_rev"].as_i64().unwrap_or(0) + i64::from(!same)));
        c.execute("DELETE FROM variants WHERE post_id = ?1", [id])?;
        for v in variants.as_ref().and_then(Value::as_array).into_iter().flatten() {
            let of = |k: &str| sql(&v[k]);
            c.execute(
                "INSERT INTO variants (post_id, channel_id, pos, kind, parts, extra, files) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![id, of("channel_id"), of("pos"), of("kind"), of("parts"), of("extra"), of("files")],
            )?;
        }
    }
    let sets: Vec<String> = was.keys().enumerate().map(|(i, k)| format!("{k} = ?{}", i + 1)).collect();
    let values = was.values().map(sql).chain([Sql::Integer(id)]);
    c.execute(&format!("UPDATE {table} SET {} WHERE id = ?{}", sets.join(", "), was.len() + 1), params_from_iter(values))?;
    Ok(())
}

pub fn undo(cx: &Cx, token: &str) -> Rpc {
    let data: Option<String> = db::one(cx, "SELECT data FROM undos WHERE token = ?1", [token], |r| r.get(0))?;
    let data: Value = data.and_then(|d| serde_json::from_str(&d).ok()).ok_or_else(|| user("error.gone"))?;
    cx.execute("DELETE FROM undos WHERE token = ?1", [token])?;
    if data["idea"].is_object() {
        return ideas::move_back(cx, &data["idea"]);
    }
    let items: Vec<&Value> = data["items"].as_array().into_iter().flatten().collect();
    let mut fresh = vec![];
    for i in &items {
        let sql = format!("SELECT rev FROM {} WHERE id = ?1", i["table"].as_str().unwrap_or_default());
        let rev: Option<i64> = db::one(cx, &sql, [i["id"].as_i64()], |r| r.get(0))?;
        if rev.is_some() && rev == i["rev"].as_i64() {
            fresh.push(json!([i["table"], i["id"]]));
        }
    }
    // Only rows this change touched count: a tie may name one that stayed as it was.
    let touched = |k: &Value| items.iter().any(|i| i["table"] == k[0] && i["id"] == k[1]);
    let whole = |k: &Value| {
        let ties = data["ties"].as_array().into_iter().flatten().filter_map(Value::as_array).filter(|t| t.contains(k));
        ties.flatten().all(|k| fresh.contains(k) || !touched(k))
    };
    let (back, left): (Vec<&Value>, Vec<&Value>) = items.iter().partition(|i| {
        let k = json!([i["table"], i["id"]]);
        fresh.contains(&k) && whole(&k)
    });
    // New rows go first, so that a name they took is free again.
    for i in back.iter().filter(|i| i["was"].is_null()).chain(back.iter().filter(|i| !i["was"].is_null())) {
        put_back(cx, i)?;
    }
    Ok(json!({ "changed": !left.is_empty() }))
}
