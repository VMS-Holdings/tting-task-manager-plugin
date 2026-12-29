//! Taking a change back: rows that nobody touched since return to what they were, the others stay and are counted.
use crate::db;
use crate::list::LIST_MAX;
use crate::rpc::{Out, Rpc, user};
use crate::store::{Change, Ctx, Item, Thing};
use rusqlite::params;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const KEPT: i64 = 50;

/// Unlike any batch before, in this process or another.
pub fn batch() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    format!("{ms:x}-{:x}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed) + 1)
}

pub fn keep(ch: Change<'_>) -> Out<String> {
    let x = ch.x;
    let mut items = vec![];
    for (id, was) in &ch.items {
        items.push(json!({ "id": id, "was": was.as_ref().map(Item::image), "rev": x.item(*id)?.map(|i| i.rev) }));
    }
    let mut things = vec![];
    for (key, was) in &ch.things {
        things.push(json!({ "key": key, "was": was.as_ref().map(Thing::image), "rev": x.thing(key)?.map(|t| t.rev) }));
    }
    let id = batch();
    let data = json!({ "items": items, "things": things, "draft": ch.draft });
    x.c.execute("INSERT INTO undo (batch, at, data) VALUES (?1, ?2, ?3)", params![id, x.now.ms, data.to_string()])?;
    x.c.execute("DELETE FROM undo WHERE rowid NOT IN (SELECT rowid FROM undo ORDER BY rowid DESC LIMIT ?1)", [KEPT])?;
    Ok(id)
}

fn listed(x: &Ctx) -> Out<i64> {
    Ok(db::count(x.c, "SELECT count(*) FROM items WHERE state = 'to_buy'", [])?)
}

pub fn undo(x: &Ctx, batch: &str) -> Rpc {
    let data: Option<String> = db::one(x.c, "SELECT data FROM undo WHERE batch = ?1", [batch], |r| r.get(0))?;
    let Some(data) = data.and_then(|d| serde_json::from_str::<Value>(&d).ok()) else { return Ok(json!({ "n": 0, "kept": 0 })) };
    let before = listed(x)?;
    let (mut free, mut kept) = (vec![], 0);
    for one in data["items"].as_array().into_iter().flatten() {
        let Some(id) = one["id"].as_i64() else { continue };
        let now = x.item(id)?.map(|i| i.rev);
        if now == one["rev"].as_i64() { free.push((id, now, Item::from_image(&one["was"]))) } else { kept += 1 }
    }
    let ids: HashSet<i64> = free.iter().map(|f| f.0).collect();
    let mut n = 0;
    for (id, now, was) in free {
        let Some(mut was) = was else {
            n += x.c.execute("DELETE FROM items WHERE id = ?1", [id])?;
            continue;
        };
        if was.on.is_none() {
            // The same thing was written again in the meantime: a second line of it would be neither here nor there.
            if x.listed_of(&was.key)?.iter().any(|i| i.note == was.note && !ids.contains(&i.id)) {
                kept += 1;
                continue;
            }
            if !x.aisle_exists(&was.aisle)? {
                was.aisle = x.place(&was.key, &was.name)?;
            }
        }
        was.rev = was.rev.max(now.unwrap_or(0)) + 1;
        x.write_item(&was)?;
        n += 1;
    }
    let after = listed(x)?;
    if after > LIST_MAX as i64 && after > before {
        return Err(user("error.full"));
    }
    let mut things = 0;
    for one in data["things"].as_array().into_iter().flatten() {
        let Some(key) = one["key"].as_str() else { continue };
        let now = x.thing(key)?.map(|t| t.rev);
        if now != one["rev"].as_i64() {
            continue;
        }
        match Thing::from_image(&one["was"]) {
            Some(t) => x.write_thing(&Thing { rev: t.rev.max(now.unwrap_or(0)) + 1, ..t })?,
            None => {
                x.c.execute("DELETE FROM things WHERE key = ?1 AND NOT EXISTS (SELECT 1 FROM items WHERE items.key = ?1)", [key])?;
            }
        }
        things += 1;
    }
    if n > 0 && !data["draft"].is_null() {
        let (text, preview) = x.draft()?;
        let again = &data["draft"];
        let has_preview = again.get("preview").is_some();
        if text.trim().is_empty() && (!has_preview || preview.is_null()) {
            x.put_draft(again["text"].as_str().unwrap_or_default(), if has_preview { &again["preview"] } else { &preview })?;
        }
    }
    x.c.execute("DELETE FROM undo WHERE batch = ?1", [batch])?;
    db::bump(x.c)?;
    let none = data["items"].as_array().is_none_or(Vec::is_empty);
    Ok(json!({ "n": if none { things } else { n }, "kept": kept }))
}
