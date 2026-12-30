//! What was removed: it can come back for 90 days.
use super::calc::DAY;
use super::rows::{by_ids, live};
use super::text::first_line;
use super::work::{Table, retire_id};
use super::{Res, Work, act_change, addresses, ids_of, links, query, stop, tasks};
use crate::cx::Cx;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

const DAYS: i64 = 90;
const SHOWN: i64 = 1_000;

pub fn count(c: &Connection) -> Out<i64> {
    let sql = "SELECT (SELECT count(*) FROM records WHERE deleted_at IS NOT NULL AND merged_into IS NULL) + (SELECT count(*) FROM activities WHERE deleted_at IS NOT NULL)
        + (SELECT count(*) FROM files WHERE deleted_at IS NOT NULL)";
    Ok(db::count(c, sql, [])?)
}

pub fn trash(cx: &Cx, c: &Connection) -> Rpc {
    let sql = "SELECT 'record' AS what, id, kind, '' AS name, deleted_at AS at FROM records WHERE deleted_at IS NOT NULL AND merged_into IS NULL
        UNION ALL SELECT 'activity', id, type, coalesce(title, nullif(body, ''), subtype, ''), deleted_at FROM activities WHERE deleted_at IS NOT NULL
        UNION ALL SELECT 'file', id, 'file', name, deleted_at FROM files WHERE deleted_at IS NOT NULL ORDER BY 5 DESC, 2 DESC LIMIT ?1";
    let rows = db::all(c, sql, [SHOWN], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?))
    })?;
    let records: Vec<i64> = rows.iter().filter(|r| r.0 == "record").map(|r| r.1).collect();
    let names: HashMap<i64, String> = by_ids(cx, c, &records)?.into_iter().map(|r| (r.id, r.name)).collect();
    let line = |(what, id, kind, name, at): (String, i64, String, String, i64)| {
        let name = match what.as_str() {
            "record" => names.get(&id).cloned().unwrap_or_default(),
            _ if name.is_empty() => cx.t(&format!("kind.{kind}"), &[]),
            _ => first_line(&name, 80),
        };
        json!({ "what": what, "id": id, "kind": kind, "name": name, "at": at, "left_days": (DAYS - (cx.now - at) / DAY).max(0) })
    };
    Ok(json!({ "rows": rows.into_iter().map(line).collect::<Vec<_>>() }))
}

/// Moves the living ones of `ids` to the trash. The ids it moved.
fn drop_all(w: &Work, table: Table, ids: &[i64]) -> Out<Vec<i64>> {
    let mut out = vec![];
    for id in ids {
        w.touch((table, *id, 0))?;
        if w.c
            .prepare_cached(&format!("UPDATE {} SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL", table.name()))?
            .execute((id, w.cx.now))?
            > 0
        {
            out.push(*id);
        }
    }
    Ok(out)
}

pub fn records(w: &Work, a: &Value) -> Res<Value> {
    let ids = query::chosen(w.cx, w.c, a)?;
    if let [id] = ids[..] {
        live(w.cx, w.c, id)?;
    }
    Ok(json!({ "n": drop_all(w, Table::Records, &ids)?.len(), "batch": w.batch }))
}

pub fn restore_records(w: &Work, a: &Value) -> Res<Value> {
    let mut n = 0;
    for id in ids_of(&a["ids"]) {
        if let Some(dup) = addresses::clash_of(w, id)? {
            return stop(json!({ "dup": dup }));
        }
        n += w.c.execute("UPDATE records SET deleted_at = NULL WHERE id = ?1 AND merged_into IS NULL AND deleted_at IS NOT NULL", [id])?;
        links::settle_main(w, id)?;
    }
    Ok(json!({ "n": n }))
}

/// Only what is in the trash goes for good.
fn in_trash(w: &Work, table: &str, a: &Value) -> Out<Vec<i64>> {
    let sql = format!("SELECT id FROM {table} WHERE deleted_at IS NOT NULL AND id IN (SELECT value FROM json_each(?1))");
    Ok(db::all(w.c, &sql, [super::list_of(&ids_of(&a["ids"]))], |r| r.get(0))?)
}

pub fn purge_records(w: &Work, a: &Value) -> Res<Value> {
    let ids = in_trash(w, "records", a)?;
    ids.iter().try_for_each(|id| drop_record(w, *id))?;
    Ok(json!({ "n": ids.len() }))
}

/// Deletes a record with its files and the activities no other record has.
pub fn drop_record(w: &Work, id: i64) -> Out<()> {
    let sql = "SELECT l.activity FROM activity_links l WHERE l.record = ?1 AND NOT EXISTS (SELECT 1 FROM activity_links o WHERE o.activity = l.activity AND o.record <> ?1)";
    for act in db::all(w.c, sql, [id], |r| r.get::<_, i64>(0))? {
        drop_activity(w, act)?;
    }
    drop_paths(w, "record", id)?;
    let ends: Vec<i64> = db::all(w.c, "SELECT record FROM links WHERE other = ?1 AND main = 1", [id], |r| r.get(0))?;
    retire_id(w.c, "records", id)?;
    w.c.execute("DELETE FROM records WHERE id = ?1", [id])?;
    ends.into_iter().try_for_each(|r| links::settle_main(w, r))
}

pub fn drop_activity(w: &Work, id: i64) -> Out<()> {
    drop_paths(w, "activity", id)?;
    retire_id(w.c, "activities", id)?;
    w.c.execute("DELETE FROM activities WHERE id = ?1", [id])?;
    Ok(())
}

fn drop_paths(w: &Work, owner: &str, id: i64) -> Out<()> {
    let paths: Vec<String> = db::all(w.c, &format!("SELECT path FROM files WHERE {owner} = ?1"), [id], |r| r.get(0))?;
    paths.into_iter().for_each(|p| w.file_gone(p));
    Ok(())
}

pub fn activities(w: &Work, a: &Value) -> Res<Value> {
    let mut ids = ids_of(&a["ids"]);
    if let [id] = ids[..] {
        act_change::live(w, id)?;
    }
    ids.retain(|id| act_change::live(w, *id).is_ok());
    if a["series"] == true {
        for id in ids.clone() {
            let sql = "SELECT b.id FROM activities a JOIN activities b ON b.series = a.series AND b.series_n > a.series_n WHERE a.id = ?1 AND b.done_at IS NULL";
            ids.extend(db::all(w.c, sql, [id], |r| r.get::<_, i64>(0))?);
        }
    }
    let gone = drop_all(w, Table::Activities, &ids)?;
    if a["series"] != true {
        for id in &gone {
            tasks::add_next(w, *id)?;
        }
    }
    Ok(json!({ "n": gone.len(), "batch": w.batch }))
}

pub fn restore_activities(w: &Work, a: &Value) -> Res<Value> {
    Ok(json!({ "n": restore(w, Table::Activities, a)? }))
}

pub fn restore(w: &Work, table: Table, a: &Value) -> Out<usize> {
    let sql = format!("UPDATE {} SET deleted_at = NULL WHERE deleted_at IS NOT NULL AND id IN (SELECT value FROM json_each(?1))", table.name());
    Ok(w.c.execute(&sql, [super::list_of(&ids_of(&a["ids"]))])?)
}

pub fn purge_activities(w: &Work, a: &Value) -> Res<Value> {
    let ids = in_trash(w, "activities", a)?;
    ids.iter().try_for_each(|id| drop_activity(w, *id))?;
    Ok(json!({ "n": ids.len() }))
}

pub fn move_files(w: &Work, a: &Value) -> Out<usize> {
    Ok(drop_all(w, Table::Files, &ids_of(&a["ids"]))?.len())
}

/// Also files that were put in for an activity nobody saved.
pub fn purge_files(w: &Work, a: &Value) -> Out<usize> {
    let sql = "SELECT id FROM files WHERE (deleted_at IS NOT NULL OR (record IS NULL AND activity IS NULL)) AND id IN (SELECT value FROM json_each(?1))";
    let ids: Vec<i64> = db::all(w.c, sql, [super::list_of(&ids_of(&a["ids"]))], |r| r.get(0))?;
    ids.iter().try_for_each(|id| drop_file(w, *id))?;
    Ok(ids.len())
}

fn drop_file(w: &Work, id: i64) -> Out<()> {
    drop_paths(w, "id", id)?;
    w.c.execute("DELETE FROM files WHERE id = ?1", [id])?;
    Ok(())
}

/// Deletes for good what has been in the trash too long, and files that were never put on anything.
pub fn clear_old(cx: &Cx, c: &Connection) -> Out<()> {
    let limit = cx.now - DAYS * DAY;
    let old = |table: &str| db::all(c, &format!("SELECT id FROM {table} WHERE deleted_at < ?1"), [limit], |r| r.get::<_, i64>(0));
    let loose = || db::all(c, "SELECT id FROM files WHERE record IS NULL AND activity IS NULL AND at < ?1", [cx.now - DAY], |r| r.get::<_, i64>(0));
    if old("records")?.is_empty() && old("activities")?.is_empty() && old("files")?.is_empty() && loose()?.is_empty() {
        return Ok(());
    }
    let w = Work::new(cx, c, &Value::Null, false);
    super::boot::alone(c, || {
        old("records")?.into_iter().try_for_each(|id| drop_record(&w, id))?;
        old("activities")?.into_iter().try_for_each(|id| drop_activity(&w, id))?;
        old("files")?.into_iter().chain(loose()?).try_for_each(|id| drop_file(&w, id))
    })?;
    w.remove_files();
    Ok(())
}
