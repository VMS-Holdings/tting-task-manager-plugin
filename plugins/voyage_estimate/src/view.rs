//! What the screen gets when it opens a sheet.
use crate::ctx::Ctx;
use crate::store::{Doc, What, can, open, parse};
use crate::val::text;
use crate::{checks, voyage};
use plugin_kit::db;
use plugin_kit::rpc::{Rpc, user};
use plugin_kit::serde_json::{Value, json};

pub fn get(x: &Ctx, key: &str) -> Rpc {
    of(x, &open(x, key)?, vec![])
}

pub fn of(x: &Ctx, d: &Doc, notes: Vec<Value>) -> Rpc {
    let k = d.calc(x.now);
    let changed = checks::vessel_changed(x, d)?;
    let (undo, redo) = can(x, d)?;
    let name = if d.what == What::Voyage { format!("{} {}", text(&d.body["vessel"]["name"]), d.name).trim().to_string() } else { d.name.clone() };
    let mut v = json!({
        "doc": d.key(), "seq": d.seq, "undo": undo && d.state != "done", "redo": redo && d.state != "done", "readonly": d.what == What::Milestone || d.state == "done", "kind": d.kind, "name": name,
        "sample": d.sample, "body": d.body, "calc": k.json(), "checks": checks::of(x, d, &k, changed)?, "notes": notes, "vessel_changed": changed, "estimate": null, "voyage": null,
    });
    if d.what == What::Option {
        v["estimate"] = estimate(x, d.parent)?;
    } else {
        v["voyage"] = voyage::head(x, d, &k)?;
    }
    Ok(v)
}

fn estimate(x: &Ctx, id: i64) -> Rpc {
    let options = db::all(x.c, "SELECT id, name, kind, brief FROM options WHERE estimate_id = ?1 AND deleted_at IS NULL ORDER BY position, id", [id], |r| {
        let b = parse(r.get(3)?);
        Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "profit": b["profit"], "currency": b["currency"] }))
    })?;
    db::one(x.c, "SELECT name, main_id, sample FROM estimates WHERE id = ?1", [id], |r| {
        Ok(json!({ "id": id, "name": r.get::<_, String>(0)?, "main_id": r.get::<_, Option<i64>>(1)?, "sample": r.get::<_, i64>(2)?, "options": options }))
    })?
    .ok_or_else(|| user("error.gone"))
}
