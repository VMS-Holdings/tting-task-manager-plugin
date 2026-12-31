//! The aisles of the person's store, in the order they walk it.
use crate::goods::{AISLES, OTHER};
use crate::rpc::{Out, Rpc, user};
use crate::store::{Ctx, Item, clean};
use crate::db;
use serde_json::{Value, json};
use std::collections::HashSet;

pub const MOST: usize = 20;
pub const NAME_MAX: usize = 20;

#[derive(Debug, Clone, Hash)]
pub struct Aisle {
    pub id: String,
    pub name: String,
    /// It has a name the person gave it.
    pub named: bool,
}

pub fn first_name(x: &Ctx, id: &str) -> String {
    x.t(&format!("aisle.{id}"))
}

pub fn is_first(id: &str) -> bool {
    AISLES.contains(&id)
}

pub fn all(x: &Ctx) -> Out<Vec<Aisle>> {
    let rows: Vec<(String, Option<String>)> =
        db::all(x.c, "SELECT id, name FROM aisles ORDER BY id = 'other', pos, id", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let aisle = |(id, name): (String, Option<String>)| Aisle { named: name.is_some(), name: name.unwrap_or_else(|| first_name(x, &id)), id };
    Ok(rows.into_iter().map(aisle).collect())
}

pub fn get(x: &Ctx, id: &str) -> Out<Aisle> {
    all(x)?.into_iter().find(|a| a.id == id).ok_or_else(|| user("error.aisles_changed"))
}

fn number(x: &Ctx, ids: &[String]) -> Out<()> {
    for (n, id) in ids.iter().filter(|i| *i != OTHER).enumerate() {
        x.c.execute("UPDATE aisles SET pos = ?2 WHERE id = ?1", (id, n as i64))?;
    }
    x.c.execute("UPDATE aisles SET pos = ?2 WHERE id = ?1", (OTHER, ids.len() as i64))?;
    Ok(())
}

fn fresh_name(x: &Ctx, name: &str, but: &str) -> Out<String> {
    let name = clean(name, NAME_MAX);
    if name.is_empty() {
        return Err(user("error.aisle_empty"));
    }
    if all(x)?.iter().any(|a| a.id != but && a.name.to_lowercase() == name.to_lowercase()) {
        return Err(user("error.aisle_same"));
    }
    Ok(name)
}

pub fn add(x: &Ctx, name: &str) -> Rpc {
    let name = fresh_name(x, name, "")?;
    if all(x)?.len() >= MOST {
        return Err(user("error.aisle_full"));
    }
    // Never used twice: what is remembered about a deleted aisle must not point to a new one.
    let n = db::setting(x.c, "aisle_seq")?.as_i64().unwrap_or(0) + 1;
    db::put_setting(x.c, "aisle_seq", &Value::from(n))?;
    let id = format!("c{n}");
    x.c.execute("INSERT INTO aisles (id, name, pos) VALUES (?1, ?2, (SELECT max(pos) FROM aisles))", (&id, &name))?;
    let mut ids: Vec<String> = all(x)?.into_iter().map(|a| a.id).filter(|a| *a != id).collect();
    ids.insert(ids.len() - 1, id.clone());
    number(x, &ids)?;
    db::bump(x.c)?;
    Ok(json!({ "id": id, "name": name }))
}

pub fn rename(x: &Ctx, id: &str, name: &str) -> Rpc {
    if id == OTHER {
        return Err(user("error.aisle_fixed"));
    }
    get(x, id)?;
    let name = fresh_name(x, name, id)?;
    // Its first name again: it follows the language of the app again too.
    let own = (!is_first(id) || name != first_name(x, id)).then_some(&name);
    x.c.execute("UPDATE aisles SET name = ?2 WHERE id = ?1", (id, own))?;
    db::bump(x.c)?;
    Ok(json!({ "name": name }))
}

/// `was` is the name as the person saw it. When it is another one by now, nothing changes and the answer tells it.
pub fn rename_seen(x: &Ctx, id: &str, was: Option<&str>, name: &str) -> Rpc {
    match all(x)?.into_iter().find(|a| a.id == id && was.is_some_and(|w| w != a.name)) {
        Some(a) => Ok(json!({ "changed": a.name })),
        None => rename(x, id, name),
    }
}

pub fn reorder(x: &Ctx, ids: &Value) -> Rpc {
    let ids: Vec<String> = ids.as_array().into_iter().flatten().filter_map(Value::as_str).filter(|i| *i != OTHER).map(String::from).collect();
    let now: HashSet<String> = all(x)?.into_iter().map(|a| a.id).filter(|a| a != OTHER).collect();
    if ids.len() != now.len() || ids.iter().cloned().collect::<HashSet<_>>() != now {
        return Err(user("error.aisles_changed"));
    }
    number(x, &ids)?;
    db::bump(x.c)?;
    Ok(json!({}))
}

fn move_out(x: &Ctx, from: &str, to: Option<&str>) -> Out<usize> {
    let mut n = 0;
    for i in x.listed()?.into_iter().filter(|i| i.aisle == from) {
        let aisle = match to {
            Some(a) => a.to_string(),
            None => x.place(&i.key, &i.name)?,
        };
        x.write_item(&Item { aisle, rev: i.rev + 1, ..i })?;
        n += 1;
    }
    Ok(n)
}

/// Its things to buy find another aisle by the usual rules.
pub fn delete(x: &Ctx, id: &str) -> Rpc {
    if id == OTHER {
        return Err(user("error.aisle_fixed"));
    }
    let name = get(x, id)?.name;
    x.c.execute("DELETE FROM aisles WHERE id = ?1", [id])?;
    let n = move_out(x, id, None)?;
    db::bump(x.c)?;
    Ok(json!({ "n": n, "name": name }))
}

/// The first aisles with their first names and order, then the person's own.
pub fn reset(x: &Ctx) -> Rpc {
    let firsts: Vec<(&str, String)> = AISLES.iter().map(|id| (*id, first_name(x, id).to_lowercase())).collect();
    let mut own = vec![];
    for a in all(x)?.into_iter().filter(|a| !is_first(&a.id)) {
        // An own aisle with the name of a first one becomes that one: two of one name cannot stand side by side.
        match firsts.iter().find(|f| f.1 == a.name.to_lowercase()) {
            Some((first, _)) => {
                x.c.execute("DELETE FROM aisles WHERE id = ?1", [&a.id])?;
                x.c.execute("UPDATE things SET aisle = ?2, rev = rev + 1 WHERE aisle = ?1", (&a.id, first))?;
                move_out(x, &a.id, Some(first))?;
            }
            None => own.push(a.id),
        }
    }
    if AISLES.len() + own.len() > MOST {
        return Err(user("error.aisle_full"));
    }
    for id in AISLES {
        x.c.execute("INSERT INTO aisles (id, name, pos) VALUES (?1, NULL, 0) ON CONFLICT (id) DO UPDATE SET name = NULL", [id])?;
    }
    let ids: Vec<String> = AISLES.iter().filter(|a| **a != OTHER).map(|a| a.to_string()).chain(own).chain([OTHER.to_string()]).collect();
    number(x, &ids)?;
    db::bump(x.c)?;
    Ok(json!({}))
}
