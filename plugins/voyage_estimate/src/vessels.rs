//! The list of ships. A sheet holds a copy of one, so changing a ship here leaves the sheets as they are.
use crate::ctx::Ctx;
use crate::diff;
use crate::places::over;
use crate::shape::{self, VESSEL};
use crate::store::parse;
use crate::val::{n, rows, same, text};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};

pub fn get(x: &Ctx, id: i64) -> Out<Option<Value>> {
    let found = db::one(x.c, "SELECT body FROM vessels WHERE id = ?1 AND deleted_at IS NULL", [id], |r| r.get(0))?.map(parse);
    Ok(found.map(|mut v| {
        v["id"] = json!(id);
        v
    }))
}

pub fn list(x: &Ctx, a: &Value) -> Rpc {
    let q = s(a, "q");
    let used = db::all(x.c, "SELECT json_extract(o.brief, '$.vessel_id') FROM options o JOIN estimates e ON e.id = o.estimate_id WHERE o.deleted_at IS NULL AND e.deleted_at IS NULL", [], |r| r.get::<_, Option<i64>>(0))?;
    let all = db::all(x.c, "SELECT id, body, sample FROM vessels WHERE deleted_at IS NULL ORDER BY name COLLATE NOCASE, id", [], |r| Ok((r.get::<_, i64>(0)?, parse(r.get(1)?), r.get::<_, i64>(2)?)))?;
    let rows: Vec<Value> = all
        .into_iter()
        .filter(|(_, v, _)| crate::brief::fits(&q, &format!("{} {}", text(&v["name"]), text(&v["type"]))))
        .map(|(id, mut v, sample)| {
            v["id"] = json!(id);
            v["sample"] = json!(sample);
            v["used"] = json!(used.iter().filter(|u| **u == Some(id)).count());
            v
        })
        .collect();
    Ok(json!({ "rows": rows }))
}

/// Gives the cells somebody else changed instead of saving over them.
pub fn save(x: &Ctx, a: &Value) -> Rpc {
    let id = a["id"].as_i64();
    let now = match id {
        Some(id) => get(x, id)?.ok_or_else(|| user("error.gone"))?,
        None => shape::blank_vessel(&x.t("sample.full", &[])),
    };
    let mut v = over(VESSEL, &now, &a["values"])?;
    if id.is_some() && a["old"].is_object() {
        match diff::merge(VESSEL, &now, &over(VESSEL, &now, &a["old"])?, &v) {
            Ok(merged) => v = merged,
            Err(clash) => return Ok(json!({ "conflicts": clash })),
        }
    }
    let name = text(&v["name"]).to_string();
    if name.is_empty() {
        return Err(user("bad.name"));
    }
    if rows(&v["sets"]).is_empty() {
        return Err(user("bad.range"));
    }
    v["id"] = json!(id);
    let twin = db::count(x.c, "SELECT count(*) FROM vessels WHERE deleted_at IS NULL AND name = ?1 COLLATE NOCASE AND id IS NOT ?2", params![name, id])? > 0;
    if id.is_some() {
        x.c.execute("UPDATE vessels SET name = ?2, body = ?3, updated_at = ?4, sample = CASE sample WHEN 0 THEN 0 ELSE 2 END WHERE id = ?1", params![id, name, v.to_string(), x.now])?;
    } else {
        x.c.execute("INSERT INTO vessels (name, body, updated_at) VALUES (?1, ?2, ?3)", params![name, v.to_string(), x.now])?;
    }
    let id = id.unwrap_or_else(|| x.c.last_insert_rowid());
    db::bump(x.c)?;
    Ok(json!({ "id": id, "same": twin }))
}

/// Whether the ship of the list is no longer as the copy in a sheet.
pub fn differs(x: &Ctx, copy: &Value) -> Out<bool> {
    let Some(id) = copy["id"].as_i64() else { return Ok(false) };
    Ok(get(x, id)?.is_some_and(|v| !same(&v, copy)))
}

/// The speeds of a set in ballast and laden, for lists.
pub fn speeds(set: &Value) -> String {
    format!("{} / {}", n(&set["ballast"]), n(&set["laden"]))
}
