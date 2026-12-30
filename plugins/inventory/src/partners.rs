//! Whom the goods come from and go to.
use crate::app::Cx;
use crate::db;
use crate::items::TEXT_TOP;
use crate::rpc::{Out, Rpc, chars, ids, s, yes};
use rusqlite::{Connection, Row};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

const MEMO_TOP: usize = 2000;
const COLS: &str = "id, kind, name, phone, email, address, memo, deleted_at, rev, created_at, sample";

fn row(r: &Row) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "phone": r.get::<_, String>(3)?, "email": r.get::<_, String>(4)?, "address": r.get::<_, String>(5)?,
        "memo": r.get::<_, String>(6)?, "deleted_at": r.get::<_, Option<i64>>(7)?, "rev": r.get::<_, i64>(8)?, "created_at": r.get::<_, i64>(9)?, "sample": r.get::<_, bool>(10)?,
    }))
}

/// Deleted ones too: old records still name them.
pub fn list(c: &Connection) -> Out<Vec<Value>> {
    Ok(db::all(c, &format!("SELECT {COLS} FROM partners ORDER BY id"), [], row)?)
}

pub fn get(c: &Connection, id: i64) -> Out<Option<Value>> {
    Ok(db::one(c, &format!("SELECT {COLS} FROM partners WHERE id = ?1"), [id], row)?)
}

/// The kind of partner a record of `kind` has.
pub fn side(kind: &str) -> Option<&'static str> {
    match kind {
        "in" => Some("supplier"),
        "out" => Some("customer"),
        _ => None,
    }
}

/// Every partner as records show it.
pub fn references(c: &Connection) -> Out<HashMap<i64, Value>> {
    Ok(db::all(c, "SELECT id, name, deleted_at IS NOT NULL FROM partners", [], |r| {
        let id: i64 = r.get(0)?;
        Ok((id, json!({ "id": id, "name": r.get::<_, String>(1)?, "gone": r.get::<_, bool>(2)? })))
    })?
    .into_iter()
    .collect())
}

pub fn named(c: &Connection, kind: &str, name: &str) -> Out<Option<i64>> {
    let low = name.trim().to_lowercase();
    let all = db::all(c, "SELECT id, name FROM partners WHERE kind = ?1 AND deleted_at IS NULL ORDER BY id", [kind], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    Ok(all.into_iter().find(|(_, n)| n.trim().to_lowercase() == low).map(|(id, _)| id))
}

pub fn save(cx: &Cx, args: &Value) -> Rpc {
    let id = args["id"].as_i64();
    let old = match id {
        Some(id) => match get(cx.c, id)?.filter(|p| p["deleted_at"].is_null()) {
            Some(p) => p,
            None => return Ok(json!({ "conflict": "gone" })),
        },
        None => Value::Null,
    };
    if id.is_some() && args["rev"].as_i64().is_some_and(|r| old["rev"] != r) && !yes(args, "force") {
        return Ok(json!({ "conflict": "changed" }));
    }
    let of = |k: &str| if args.get(k).is_some() { s(args, k) } else { s(&old, k) };
    let [kind, name, phone, email, address, memo] = ["kind", "name", "phone", "email", "address", "memo"].map(of);
    let mut errors = Map::new();
    if name.is_empty() {
        errors.insert("name".into(), json!("bad.partner_empty"));
    }
    for (k, v) in [("name", &name), ("phone", &phone), ("email", &email), ("address", &address)] {
        if chars(v) > TEXT_TOP {
            errors.insert(k.into(), json!("bad.long"));
        }
    }
    if chars(&memo) > MEMO_TOP {
        errors.insert("memo".into(), json!("bad.memo_long"));
    }
    if !["supplier", "customer"].contains(&kind.as_str()) {
        errors.insert("kind".into(), json!("error.failed"));
    }
    if !errors.is_empty() {
        return Ok(json!({ "errors": errors }));
    }
    let same = named(cx.c, &kind, &name)?.is_some_and(|p| Some(p) != id);
    if same && !yes(args, "dup_ok") && (old["name"] != name.as_str() || old["kind"] != kind.as_str()) {
        return Ok(json!({ "dup": true }));
    }
    if let Some(id) = id {
        let sql = "UPDATE partners SET kind = ?2, name = ?3, phone = ?4, email = ?5, address = ?6, memo = ?7, rev = rev + 1, sample = 0 WHERE id = ?1";
        cx.c.execute(sql, (id, kind, name, phone, email, address, memo))?;
        return Ok(json!({ "id": id }));
    }
    let sql = "INSERT INTO partners (kind, name, phone, email, address, memo, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)";
    cx.c.execute(sql, (kind, name, phone, email, address, memo, cx.now))?;
    Ok(json!({ "id": cx.c.last_insert_rowid() }))
}

/// `at` is when it was deleted, None to bring it back.
pub fn mark(cx: &Cx, args: &Value, at: Option<i64>) -> Rpc {
    let mut n = 0;
    for id in ids(args, "ids") {
        n += cx.c.execute("UPDATE partners SET deleted_at = ?2, rev = rev + 1 WHERE id = ?1 AND (deleted_at IS NULL) = (?2 IS NOT NULL)", (id, at))?;
    }
    Ok(json!({ "n": n }))
}
