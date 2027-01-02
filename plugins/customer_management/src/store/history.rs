//! What a value was before, and taking it back.
use super::rows::{self, by_ids, live, rec};
use super::{Res, Work, addresses, id_of, records, stop, value_text};
use crate::cx::Cx;
use plugin_kit::db;
use plugin_kit::rpc::{Rpc, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{self, Map, Value, json};

const SHOWN: i64 = 500;

pub fn history(cx: &Cx, c: &Connection, a: &Value) -> Rpc {
    let id = id_of(a, "id")?;
    let Some(row) = by_ids(cx, c, &[id])?.pop() else { return rows::missing(c, id) };
    let sql = "SELECT id, field, old, new, at, how FROM history WHERE record = ?1 AND (?2 = '' OR field = ?2 OR field = ?2 || 's') ORDER BY id DESC LIMIT ?3";
    let lines = db::all(c, sql, (id, s(a, "field"), SHOWN), |r| {
        let field: String = r.get(1)?;
        let value = |i: usize| Ok::<_, plugin_kit::rusqlite::Error>(serde_json::from_str::<Value>(&r.get::<_, String>(i)?).unwrap_or_default());
        let (old, new) = (value(2)?, value(3)?);
        let text = |v: &Value| value_text(cx, c, row.kind, &field, v);
        Ok(json!({
            "id": r.get::<_, i64>(0)?, "field": field, "old_text": text(&old), "new_text": text(&new), "old": old, "new": new,
            "at": r.get::<_, i64>(4)?, "how": r.get::<_, String>(5)?,
        }))
    })?;
    Ok(json!({ "rows": lines }))
}

/// Puts back the value from before that line.
pub fn revert(w: &Work, a: &Value) -> Res<Value> {
    let line = db::one(w.c, "SELECT record, field, old, new FROM history WHERE id = ?1", [id_of(a, "history")?], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))
    })?;
    let Some((id, field, old, new)) = line else { return stop(json!({ "gone": "purged" })) };
    let row = live(w.cx, w.c, id)?;
    let read = |s: &str| serde_json::from_str::<Value>(s).unwrap_or_default();
    if field == "emails" || field == "domains" {
        let (op, value) = if new == "null" { ("add", read(&old)) } else { ("remove", read(&new)) };
        addresses::change(w, &row, op, value.as_str().unwrap_or_default())?;
    } else {
        records::change(w, &row, &Map::from_iter([(field, read(&old))]), &Value::Null, None)?;
    }
    Ok(json!({ "rec": rec(w.cx, w.c, id)?, "batch": w.batch }))
}
