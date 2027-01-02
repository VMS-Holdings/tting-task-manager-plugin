//! What a person keeps about every item: category, brand, size.
use crate::app::Cx;
use crate::db;
use crate::rpc::{Out, Rpc, chars, ids, s, user, yes};
use rusqlite::Connection;
use serde_json::{Value, json};

const MOST: i64 = 30;
const NAME_TOP: usize = 50;
pub const KINDS: [&str; 5] = ["text", "number", "date", "barcode", "file"];

#[derive(Clone, Debug)]
pub struct Attr {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub pos: i64,
}

pub fn list(c: &Connection) -> Out<Vec<Attr>> {
    Ok(db::all(c, "SELECT id, name, kind, pos FROM attrs ORDER BY pos, id", [], |r| Ok(Attr { id: r.get(0)?, name: r.get(1)?, kind: r.get(2)?, pos: r.get(3)? }))?)
}

pub fn find(c: &Connection, name: &str) -> Out<Option<Attr>> {
    let low = name.trim().to_lowercase();
    Ok(list(c)?.into_iter().find(|a| a.name.to_lowercase() == low))
}

/// How many live items have a value.
pub fn used(c: &Connection, id: i64) -> Out<i64> {
    Ok(db::count(c, "SELECT COUNT(*) FROM item_values v JOIN items i ON i.id = v.item_id WHERE v.attr_id = ?1 AND i.deleted_at IS NULL", [id])?)
}

pub fn add(c: &Connection, name: &str, kind: &str, sample: bool) -> Out<i64> {
    c.execute("INSERT INTO attrs (name, kind, pos, sample) VALUES (?1, ?2, (SELECT COALESCE(MAX(pos), -1) + 1 FROM attrs), ?3)", (name, kind, sample))?;
    Ok(c.last_insert_rowid())
}

pub fn save(cx: &Cx, args: &Value) -> Rpc {
    let (name, kind) = (s(args, "name"), s(args, "kind"));
    let id = args["id"].as_i64();
    if name.is_empty() {
        return Err(user("bad.attr_empty"));
    }
    if chars(&name) > NAME_TOP {
        return Err(user("bad.attr_long"));
    }
    if find(cx.c, &name)?.is_some_and(|a| Some(a.id) != id) {
        return Err(user("bad.attr_taken"));
    }
    if let Some(id) = id {
        let seen = args["seen"].as_str();
        if seen.is_some() && !yes(args, "force") && list(cx.c)?.iter().any(|a| a.id == id && Some(a.name.as_str()) != seen) {
            return Ok(json!({ "conflict": "changed" }));
        }
        if cx.c.execute("UPDATE attrs SET name = ?2, sample = 0 WHERE id = ?1", (id, &name))? == 0 {
            return Err(user("error.gone"));
        }
        return Ok(json!({ "id": id }));
    }
    if db::count(cx.c, "SELECT COUNT(*) FROM attrs", [])? >= MOST {
        return Err(user("bad.attr_many"));
    }
    if !KINDS.contains(&kind.as_str()) {
        return Err(user("error.failed"));
    }
    Ok(json!({ "id": add(cx.c, &name, &kind, false)? }))
}

/// Attributes that are not named keep their order after the named ones.
pub fn order(cx: &Cx, args: &Value) -> Rpc {
    let named = ids(args, "ids");
    let mut all = list(cx.c)?;
    all.sort_by_key(|a| named.iter().position(|id| *id == a.id).unwrap_or(usize::MAX));
    for (pos, a) in all.iter().enumerate() {
        cx.c.execute("UPDATE attrs SET pos = ?2 WHERE id = ?1", (a.id, pos as i64))?;
    }
    Ok(json!({ "n": all.len() }))
}

pub fn delete(cx: &Cx, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or_default();
    let n = used(cx.c, id)?;
    if cx.c.execute("DELETE FROM attrs WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    Ok(json!({ "n": n }))
}
