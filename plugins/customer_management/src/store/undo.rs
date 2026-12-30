//! Takes one change back. What a person changed after it stays and is counted as kept.
use super::work::{self, Key, Table, bind};
use super::{Res, Work, addresses, int, links, trash};
use plugin_kit::db;
use plugin_kit::rpc::{Out, s};
use plugin_kit::rusqlite::Connection;
use plugin_kit::rusqlite::params_from_iter;
use plugin_kit::serde_json::{self, Value, json};
use std::collections::{BTreeSet, HashSet};

struct Touch {
    key: Key,
    before: Value,
    after: Value,
}

#[derive(Default)]
struct Kept {
    /// Records the batch made and a person went on with.
    records: HashSet<i64>,
    /// Deals that have moved again since, or whose stage of before is no more.
    moved: HashSet<i64>,
    fields: HashSet<(i64, String)>,
    count: BTreeSet<(Table2, i64)>,
}

type Table2 = &'static str;

pub fn undo(w: &Work, a: &Value) -> Res<Value> {
    let batch = s(a, "batch");
    let touches = read(w.c, &batch)?;
    let made: HashSet<Key> = touches.iter().filter(|t| t.before.is_null()).map(|t| t.key).collect();
    let mut kept = Kept::default();
    for t in &touches {
        let (table, id, _) = t.key;
        if table != Table::Records {
            continue;
        }
        if t.before.is_null() && went_on(w.c, id, &batch, &made)? {
            kept.records.insert(id);
            kept.count.insert(("records", id));
        }
        if moved_again(w.c, id, &made)? || stage_is_gone(w.c, t)? {
            kept.moved.insert(id);
        }
    }
    let mut done = BTreeSet::new();
    let mut linked = BTreeSet::new();
    for t in &touches {
        if belongs_to_kept(w.c, t, &kept)? {
            continue;
        }
        let back = match (t.before.is_null(), t.after.is_null()) {
            (true, _) => remove(w, t, &made, &mut kept)?,
            (false, true) => insert(w, t)?,
            _ => restore(w, t, &mut kept)?,
        };
        if t.key.0 == Table::Links {
            linked.extend([t.key.1, t.key.2]);
        }
        if back && [Table::Records, Table::Activities].contains(&t.key.0) && t.after["type"] != "auto" {
            done.insert((t.key.0.name(), t.key.1));
        }
    }
    for id in linked {
        links::settle_main(w, id)?;
    }
    forget_history(w.c, &batch, &kept)?;
    w.c.execute("DELETE FROM undos WHERE batch >= ?1 || '/' AND batch < ?1 || '0'", [&batch])?;
    Ok(json!({ "n": done.len(), "kept": kept.count.len() }))
}

/// The last change first.
fn read(c: &Connection, batch: &str) -> Out<Vec<Touch>> {
    let parts: Vec<String> =
        db::all(c, "SELECT data FROM undos WHERE batch >= ?1 || '/' AND batch < ?1 || '0' ORDER BY batch DESC", [batch], |r| r.get(0))?;
    let rows = parts.iter().filter_map(|p| serde_json::from_str::<Vec<[Value; 5]>>(p).ok()).flat_map(|p| p.into_iter().rev());
    let touch = |[t, a, b, before, after]: [Value; 5]| Some(Touch { key: (*Table::ALL.get(int(&t)? as usize)?, int(&a)?, int(&b)?), before, after });
    Ok(rows.filter_map(touch).collect())
}

fn went_on(c: &Connection, id: i64, batch: &str, made: &HashSet<Key>) -> Out<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM history WHERE record = ?1 AND batch <> ?2 AND how <> 'auto')
        OR EXISTS (SELECT 1 FROM links WHERE record = ?1 AND batch <> ?2) OR EXISTS (SELECT 1 FROM files WHERE record = ?1)";
    if db::count(c, sql, (id, batch))? > 0 {
        return Ok(true);
    }
    let sql = "SELECT a.id FROM activity_links l JOIN activities a ON a.id = l.activity WHERE l.record = ?1 AND a.type <> 'auto' AND a.batch <> ?2";
    let others: Vec<i64> = db::all(c, sql, (id, batch), |r| r.get(0))?;
    Ok(others.iter().any(|a| !made.contains(&(Table::ActivityLinks, *a, id))))
}

fn moved_again(c: &Connection, deal: i64, made: &HashSet<Key>) -> Out<bool> {
    let last = db::one(c, "SELECT id FROM stage_log WHERE deal = ?1 ORDER BY id DESC LIMIT 1", [deal], |r| r.get::<_, i64>(0))?;
    let ours = made.iter().any(|k| k.0 == Table::StageLog);
    Ok(ours && last.is_some_and(|l| !made.contains(&(Table::StageLog, l, 0))))
}

fn stage_is_gone(c: &Connection, t: &Touch) -> Out<bool> {
    let Some(stage) = int(&t.before["stage"]).filter(|_| t.before["stage"] != t.after["stage"]) else { return Ok(false) };
    Ok(db::count(c, "SELECT count(*) FROM stages WHERE id = ?1", [stage])? == 0)
}

fn belongs_to_kept(c: &Connection, t: &Touch, kept: &Kept) -> Out<bool> {
    let row = if t.after.is_null() { &t.before } else { &t.after };
    let (table, a, b) = t.key;
    Ok(match table {
        Table::Records => kept.records.contains(&a),
        Table::Addresses => int(&row["record"]).is_some_and(|r| kept.records.contains(&r)),
        Table::Links => kept.records.contains(&a) || kept.records.contains(&b),
        Table::ActivityLinks => kept.records.contains(&b),
        Table::StageLog => int(&row["deal"]).is_some_and(|d| kept.records.contains(&d) || kept.moved.contains(&d)),
        Table::Activities if row["type"] == "auto" => {
            let on: Vec<i64> = db::all(c, "SELECT record FROM activity_links WHERE activity = ?1", [a], |r| r.get(0))?;
            let stage = row["ev"].as_str().is_some_and(|e| e.contains("\"stage\""));
            on.iter().any(|r| kept.records.contains(r) || (stage && kept.moved.contains(r)))
        }
        _ => false,
    })
}

fn remove(w: &Work, t: &Touch, made: &HashSet<Key>, kept: &mut Kept) -> Res<bool> {
    let now = work::row(w.c, t.key)?;
    if now.is_null() {
        return Ok(false);
    }
    match t.key.0 {
        Table::Records => trash::drop_record(w, t.key.1)?,
        Table::Activities => {
            if talked_about(w.c, t, &now, made)? {
                kept.count.insert(("activities", t.key.1));
                return Ok(false);
            }
            trash::drop_activity(w, t.key.1)?;
        }
        _ => {
            w.c.execute(&format!("DELETE FROM {} WHERE {}", t.key.0.name(), t.key.0.at()), (t.key.1, t.key.2))?;
        }
    }
    Ok(true)
}

/// The activity was edited, commented on or given a file after the batch made it.
fn talked_about(c: &Connection, t: &Touch, now: &Value, made: &HashSet<Key>) -> Out<bool> {
    if t.after["type"] == "auto" {
        return Ok(false);
    }
    let same = |k: &str| k == "reminded_at" || now[k] == t.after[k];
    let keys = now.as_object().into_iter().chain(t.after.as_object()).flat_map(|m| m.keys());
    let comments = db::count(c, "SELECT count(*) FROM comments WHERE activity = ?1", [t.key.1])?;
    let files: Vec<i64> = db::all(c, "SELECT id FROM files WHERE activity = ?1 AND at > ?2", (t.key.1, int(&t.after["created_at"])), |r| r.get(0))?;
    Ok(comments > 0 || files.iter().any(|f| !made.contains(&(Table::Files, *f, 0))) || !keys.into_iter().all(|k| same(k)))
}

fn insert(w: &Work, t: &Touch) -> Res<bool> {
    let Some(row) = t.before.as_object() else { return Ok(false) };
    let (table, a, b) = t.key;
    let owners = match table {
        Table::Links => vec![a, b],
        Table::ActivityLinks => vec![b],
        _ => ["record", "deal"].iter().filter_map(|k| int(&t.before[*k])).collect(),
    };
    for id in owners {
        if db::count(w.c, "SELECT count(*) FROM records WHERE id = ?1", [id])? == 0 {
            return Ok(false);
        }
    }
    if table == Table::Addresses && addresses::taken(w, t.before["value"].as_str().unwrap_or_default(), int(&t.before["record"]))?.is_some() {
        return Ok(false);
    }
    let cols: Vec<&str> = row.keys().map(String::as_str).collect();
    let marks: Vec<String> = (1..=cols.len()).map(|n| format!("?{n}")).collect();
    let sql = format!("INSERT OR IGNORE INTO {} ({}) VALUES ({})", table.name(), cols.join(", "), marks.join(", "));
    Ok(w.c.execute(&sql, params_from_iter(row.values().map(bind)))? > 0)
}

/// Column by column, each only when it still is what the batch made it.
fn restore(w: &Work, t: &Touch, kept: &mut Kept) -> Res<bool> {
    let now = work::row(w.c, t.key)?;
    if now.is_null() {
        return Ok(false);
    }
    let (table, id, _) = t.key;
    let cols: BTreeSet<&String> = t.before.as_object().into_iter().chain(t.after.as_object()).flat_map(|m| m.keys()).collect();
    let mut any = false;
    for col in cols.into_iter().filter(|k| t.before[k.as_str()] != t.after[k.as_str()]) {
        let taken = table == Table::Addresses
            && col == "value"
            && addresses::taken(w, t.before["value"].as_str().unwrap_or_default(), int(&now["record"]))?.is_some();
        let back = table == Table::Records && col == "deleted_at" && t.before["deleted_at"].is_null() && addresses::clash_of(w, id)?.is_some();
        let stale = now[col.as_str()] != t.after[col.as_str()] || (col == "stage" && kept.moved.contains(&id));
        if stale || taken || back {
            if col != "pos" && col != "reminded_at" && col != "batch" {
                let owner = int(&now["record"]).unwrap_or(id);
                kept.count.insert((if table == Table::Addresses { "records" } else { table.name() }, owner));
                kept.fields.insert((owner, col.clone()));
            }
            continue;
        }
        let sql = format!("UPDATE {} SET {col} = ?3 WHERE {}", table.name(), table.at());
        w.c.execute(&sql, (t.key.1, t.key.2, bind(&t.before[col.as_str()])))?;
        any = true;
    }
    Ok(any)
}

fn forget_history(c: &Connection, batch: &str, kept: &Kept) -> Out<()> {
    let rows = db::all(c, "SELECT id, record, field FROM history WHERE batch = ?1", [batch], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?))
    })?;
    for (id, record, field) in rows {
        // The value of an address is the field `email` or `domain`.
        let col = if ["email", "domain", "emails", "domains"].contains(&field.as_str()) { "value".to_string() } else { field };
        if !kept.records.contains(&record) && !kept.fields.contains(&(record, col)) {
            c.execute("DELETE FROM history WHERE id = ?1", [id])?;
        }
    }
    Ok(())
}
