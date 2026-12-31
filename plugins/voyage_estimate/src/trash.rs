//! What the person deleted, for 30 days.
use crate::ctx::Ctx;
use crate::val::{DAY, text};
use crate::{estimates, store, voyage};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};

const KEPT: f64 = 30.0;

/// Each kind with its table and what it is called in the list.
const KINDS: [(&str, &str, &str); 7] = [
    ("estimate", "estimates", "name"),
    ("option", "options", "name"),
    ("vessel", "vessels", "name"),
    ("offhire", "offhires", "json_extract(body, '$.reason')"),
    ("milestone", "milestones", "name"),
    ("port", "ports", "name"),
    ("distance", "distances", "a || ' - ' || b"),
];

pub fn list(x: &Ctx) -> Out<Vec<Value>> {
    let mut all = vec![];
    for (kind, table, name) in KINDS {
        all.extend(db::all(x.c, &format!("SELECT id, {name}, deleted_at FROM {table} WHERE deleted_at IS NOT NULL"), [], |r| {
            Ok(json!({ "kind": kind, "id": r.get::<_, i64>(0)?, "name": r.get::<_, Option<String>>(1)?.unwrap_or_default(), "at": r.get::<_, i64>(2)? }))
        })?);
    }
    all.sort_by_key(|r| std::cmp::Reverse(r["at"].as_i64()));
    Ok(all)
}

pub fn restore(x: &Ctx, kind: &str, id: i64) -> Rpc {
    match kind {
        "estimate" => estimates::trash(x, id, true).map(drop)?,
        "option" => estimates::restore_option(x, id).map(drop)?,
        "offhire" => voyage::drop_offhire(x, id, true).map(drop)?,
        "milestone" => voyage::drop_mark(x, id, true).map(drop)?,
        _ => {
            let (_, table, _) = KINDS.iter().find(|(k, _, _)| *k == kind).ok_or_else(|| user("bad.path"))?;
            store::trash(x, table, id, true)?;
        }
    }
    Ok(json!({}))
}

/// Deletes for good what went into the trash before `before`. How many.
fn sweep(x: &Ctx, before: i64) -> Out<usize> {
    let gone: Vec<Value> = list(x)?.into_iter().filter(|r| r["at"].as_i64().is_some_and(|at| at < before)).collect();
    for r in &gone {
        let (kind, id) = (text(&r["kind"]), r["id"].as_i64().unwrap_or_default());
        if kind == "estimate" {
            estimates::erase(x, id)?;
            continue;
        }
        x.c.execute("DELETE FROM edits WHERE doc = ?1", [format!("{kind}:{id}")])?;
        if let Some((_, table, _)) = KINDS.iter().find(|(k, _, _)| *k == kind) {
            x.c.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])?;
        }
    }
    if !gone.is_empty() {
        db::bump(x.c)?;
    }
    Ok(gone.len())
}

pub fn empty(x: &Ctx) -> Out<usize> {
    sweep(x, i64::MAX)
}

pub fn purge(x: &Ctx) -> Out<usize> {
    sweep(x, x.now - (KEPT * DAY) as i64)
}
