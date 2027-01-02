//! The emails of a contact and the domains of a company. No two records share one.
use super::rows::{Row, address_key, by_ids, live, rec};
use super::work::Table::Addresses;
use super::{How, Res, Work, bad, check, id_of, links, stop};
use plugin_kit::db;
use plugin_kit::rpc::{Out, s};
use plugin_kit::serde_json::{Value, json};

const MOST: usize = 50;

/// `{ id, kind, name, trashed }` of the other record that has it, a living one before one in the trash.
pub fn taken(w: &Work, value: &str, except: Option<i64>) -> Out<Option<Value>> {
    let sql = "SELECT r.id FROM addresses a JOIN records r ON r.id = a.record WHERE a.value = ?1 AND r.id IS NOT ?2 AND r.merged_into IS NULL ORDER BY r.deleted_at IS NOT NULL, r.id LIMIT 1";
    let Some(id) = db::one(w.c, sql, (value, except), |r| r.get::<_, i64>(0))? else { return Ok(None) };
    Ok(by_ids(w.cx, w.c, &[id])?.pop().map(|r| json!({ "id": r.id, "kind": r.kind, "name": r.name, "trashed": r.deleted_at.is_some() })))
}

/// The living record that took an address of `id` while it was in the trash.
pub fn clash_of(w: &Work, id: i64) -> Out<Option<Value>> {
    for value in db::all(w.c, "SELECT value FROM addresses WHERE record = ?1", [id], |r| r.get::<_, String>(0))? {
        if let Some(dup) = taken(w, &value, Some(id))?.filter(|d| d["trashed"] == false) {
            return Ok(Some(dup));
        }
    }
    Ok(None)
}

fn free(w: &Work, value: &str, except: i64) -> Res<()> {
    match taken(w, value, Some(except))? {
        Some(dup) => stop(json!({ "dup": dup })),
        None => Ok(()),
    }
}

pub fn insert(w: &Work, record: i64, value: &str, main: bool) -> Out<()> {
    w.c.prepare_cached("INSERT INTO addresses (record, value, main) VALUES (?1, ?2, ?3)")?.execute((record, value, main))?;
    w.made((Addresses, w.c.last_insert_rowid(), 0));
    Ok(())
}

fn row_of(w: &Work, record: i64, value: &str) -> Out<Option<i64>> {
    Ok(db::one(w.c, "SELECT id FROM addresses WHERE record = ?1 AND value = ?2", (record, value), |r| r.get(0))?)
}

fn write(w: &Work, id: i64, col: &str, value: &dyn plugin_kit::rusqlite::ToSql) -> Out<()> {
    w.touch((Addresses, id, 0))?;
    w.c.prepare_cached(&format!("UPDATE addresses SET {col} = ?2 WHERE id = ?1"))?.execute((id, value))?;
    Ok(())
}

fn delete(w: &Work, id: i64) -> Out<()> {
    w.touch((Addresses, id, 0))?;
    w.c.execute("DELETE FROM addresses WHERE id = ?1", [id])?;
    Ok(())
}

/// Makes `new` the main address. Without one, the next takes its place.
pub fn set_main(w: &Work, r: &Row, new: Option<&str>, how: How) -> Res<()> {
    let Some(key) = address_key(r.kind) else { return Ok(()) };
    let old = r.addresses.iter().find(|a| a.1).map(|a| a.0.as_str());
    if old == new {
        return Ok(());
    }
    let old_row = old.map(|o| row_of(w, r.id, o)).transpose()?.flatten();
    let mut now = new.map(String::from);
    match (new, old_row) {
        (Some(new), _) if r.addresses.iter().any(|a| a.0 == new) => {
            old_row.map(|o| write(w, o, "main", &false)).transpose()?;
            row_of(w, r.id, new)?.map(|n| write(w, n, "main", &true)).transpose()?;
        }
        (Some(new), Some(o)) => {
            free(w, new, r.id)?;
            write(w, o, "value", &new)?;
        }
        (Some(new), None) => {
            free(w, new, r.id)?;
            insert(w, r.id, new, true)?;
        }
        (None, Some(o)) => {
            delete(w, o)?;
            if let Some((next, _)) = r.addresses.iter().find(|a| !a.1) {
                row_of(w, r.id, next)?.map(|n| write(w, n, "main", &true)).transpose()?;
                now = Some(next.clone());
            }
        }
        (None, None) => {}
    }
    w.history(r.id, key, &json!(old), &json!(now), how)?;
    links::by_domain(w, r.id)?;
    Ok(())
}

pub fn address(w: &Work, a: &Value) -> Res<Value> {
    let r = live(w.cx, w.c, id_of(a, "id")?)?;
    change(w, &r, &s(a, "op"), &s(a, "value"))?;
    Ok(json!({ "rec": rec(w.cx, w.c, r.id)?, "batch": w.batch }))
}

pub fn change(w: &Work, r: &Row, op: &str, value: &str) -> Res<()> {
    let Some(key) = address_key(r.kind) else { return bad("value", "bad.field") };
    let value = match if r.kind == "contact" { check::email(value) } else { check::domain(value) } {
        Ok(v) => v,
        Err(e) => return bad(key, e),
    };
    let own = r.addresses.iter().find(|a| a.0 == value);
    match (op, own) {
        ("add", None) if r.addresses.is_empty() => set_main(w, r, Some(&value), w.cx.how),
        ("add", None) => {
            if r.addresses.len() >= MOST {
                return bad(key, "bad.long");
            }
            free(w, &value, r.id)?;
            insert(w, r.id, &value, false)?;
            Ok(w.history(r.id, &format!("{key}s"), &Value::Null, &json!(value), w.cx.how)?)
        }
        ("remove", Some((_, true))) if r.addresses.len() == 1 && r.kind == "contact" && r.text("first").or(r.text("last")).is_none() => {
            bad(key, "bad.name_or_email")
        }
        ("remove", Some((_, true))) => set_main(w, r, None, w.cx.how),
        ("remove", Some(_)) => {
            row_of(w, r.id, &value)?.map(|id| delete(w, id)).transpose()?;
            Ok(w.history(r.id, &format!("{key}s"), &json!(value), &Value::Null, w.cx.how)?)
        }
        ("main", Some(_)) => set_main(w, r, Some(&value), w.cx.how),
        ("add", Some(_)) => Ok(()),
        ("remove" | "main", None) => stop(json!({ "gone": "purged" })),
        _ => bad("op", "bad.choice"),
    }
}
