//! What each purpose asks for: which fields and which proofs.
use crate::book::{Book, FIELDS, KINDS, PROOFS, Purpose};
use crate::edit;
use crate::undo::Keep;
use plugin_kit::Env;
use plugin_kit::db::{all, bump, count, put_setting, setting};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use std::collections::HashMap;

/// The first purposes. Those of a meeting and of a trip also need an approval.
pub const SEEDS: [(&str, bool); 6] = [
    ("seed.meeting", true),
    ("seed.snack", false),
    ("seed.office", false),
    ("seed.print", false),
    ("seed.trip", true),
    ("seed.transit", false),
];

fn usual_fields() -> Value {
    json!(
        FIELDS.map(
            |k| json!({ "key": k, "show": if k == "project" { "required" } else { "shown" } })
        )
    )
}

fn usual_proofs(approval: bool) -> Value {
    if approval {
        json!({ "receipt": KINDS, "approval": KINDS })
    } else {
        json!({ "receipt": KINDS })
    }
}

fn put(c: &Connection, name: &str, approval: bool, sample: bool) -> Out<i64> {
    let pos = count(c, "SELECT coalesce(max(pos), 0) + 1 FROM purposes", [])?;
    let set = json!({ "name": name, "pos": pos, "sample": sample, "fields": usual_fields().to_string(), "proofs": usual_proofs(approval).to_string() });
    edit::insert(c, "purposes", set.as_object().unwrap_or(&Map::new()))
}

/// Once, when the storage is new. A person may take all of them away.
pub fn seed(c: &Connection, env: &Env) -> Out<()> {
    if setting(c, "seeded")? == true {
        return Ok(());
    }
    put_setting(c, "seeded", &json!(true))?;
    if count(c, "SELECT count(*) FROM purposes", [])? == 0 {
        for (key, approval) in SEEDS {
            put(c, &env.texts.t(&env.lang, key, &[]), approval, false)?;
        }
    }
    Ok(())
}

/// The purpose of that seed for the sample. Made again when it was taken away or has another name.
pub fn seeded(c: &Connection, env: &Env, key: &str) -> Out<i64> {
    let name = env.texts.t(&env.lang, key, &[]);
    match all(c, "SELECT id FROM purposes WHERE name = ?1", [&name], |r| {
        r.get(0)
    })?
    .first()
    {
        Some(id) => Ok(*id),
        None => put(
            c,
            &name,
            SEEDS.iter().any(|(k, approval)| *k == key && *approval),
            true,
        ),
    }
}

pub fn json(p: &Purpose, used: usize) -> Value {
    let fields: Vec<Value> = p
        .fields
        .iter()
        .map(|(k, show)| json!({ "key": k, "show": show }))
        .collect();
    json!({ "id": p.id, "rev": p.rev, "name": p.name, "star": p.star, "fields": fields, "proofs": p.proofs, "used": used })
}

/// How many card uses have the purpose.
fn used(book: &Book, id: i64) -> usize {
    book.cards
        .iter()
        .filter(|c| c.splits.iter().any(|s| s.purpose == Some(id)))
        .count()
}

pub fn list(book: &Book) -> Vec<Value> {
    let mut n: HashMap<i64, usize> = HashMap::new();
    for card in &book.cards {
        let mut of: Vec<i64> = card.splits.iter().filter_map(|s| s.purpose).collect();
        of.sort_unstable();
        of.dedup();
        of.into_iter().for_each(|p| *n.entry(p).or_default() += 1);
    }
    book.purposes
        .iter()
        .map(|p| json(p, n.get(&p.id).copied().unwrap_or(0)))
        .collect()
}

/// A name of 1 to 60 characters nobody else has.
pub fn name(c: &Connection, table: &str, given: &Value, id: i64) -> Out<Value> {
    let name = given.as_str().unwrap_or_default().trim().to_string();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(user("bad.name"));
    }
    if count(
        c,
        &format!("SELECT count(*) FROM {table} WHERE name = ?1 AND id <> ?2"),
        (&name, id),
    )? > 0
    {
        return Err(user("bad.name_taken"));
    }
    Ok(json!(name))
}

/// Every field once, in the given order. What is not named follows as it was.
fn fields(given: &Value, now: &[(String, String)]) -> Out<Value> {
    let mut out: Vec<(String, String)> = vec![];
    for f in given.as_array().ok_or_else(|| user("error.failed"))? {
        let (key, show) = (s(f, "key"), s(f, "show"));
        if !FIELDS.contains(&key.as_str())
            || !["off", "shown", "required"].contains(&show.as_str())
            || out.iter().any(|(k, _)| *k == key)
        {
            return Err(user("error.failed"));
        }
        out.push((key, show));
    }
    for (key, show) in now {
        if !out.iter().any(|(k, _)| k == key) {
            out.push((key.clone(), show.clone()));
        }
    }
    Ok(out
        .into_iter()
        .map(|(key, show)| json!({ "key": key, "show": show }))
        .collect())
}

/// `{kind of proof: [kinds of card]}`. No kind of card means the proof is not needed.
fn proofs(given: &Value) -> Out<Map<String, Value>> {
    let mut out = Map::new();
    for (proof, kinds) in given.as_object().ok_or_else(|| user("error.failed"))? {
        let kinds = kinds.as_array().ok_or_else(|| user("error.failed"))?;
        if !PROOFS.contains(&proof.as_str()) || !kinds.iter().all(|k| KINDS.iter().any(|n| k == n))
        {
            return Err(user("error.failed"));
        }
        out.insert(
            proof.clone(),
            json!(
                KINDS
                    .iter()
                    .filter(|k| kinds.iter().any(|g| g == *k))
                    .collect::<Vec<_>>()
            ),
        );
    }
    Ok(out)
}

fn needed(all: Map<String, Value>) -> Value {
    Value::Object(
        all.into_iter()
            .filter(|(_, kinds)| kinds.as_array().is_some_and(|k| !k.is_empty()))
            .collect(),
    )
}

pub fn add(c: &Connection, args: &Value) -> Rpc {
    let name = name(c, "purposes", &args["name"], 0)?;
    let mut keep = Keep::default();
    let id = put(c, name.as_str().unwrap_or_default(), false, false)?;
    keep.made("purposes", id);
    Ok(json!({ "id": id, "undo": keep.done(c)? }))
}

fn write(c: &Connection, keep: &mut Keep, id: i64, set: &Map<String, Value>) -> Out<()> {
    edit::touch(c, keep, "purposes", id)?;
    let stored: Map<String, Value> = set
        .iter()
        .map(|(k, v)| {
            (
                k.clone(),
                if v.is_object() || v.is_array() {
                    json!(v.to_string())
                } else {
                    v.clone()
                },
            )
        })
        .collect();
    edit::update(c, "purposes", id, &stored)
}

/// How many card uses are in another state than before.
fn changed(before: &Book, after: &Book) -> usize {
    before
        .cards
        .iter()
        .filter(|c| after.card(c.id).is_some_and(|a| a.state != c.state))
        .count()
}

pub fn save(c: &Connection, args: &Value) -> Rpc {
    let id = edit::id(args, "id")?;
    let book = Book::read(c)?;
    let p = book.purpose(Some(id)).ok_or_else(|| user("error.gone"))?;
    let given = &args["set"];
    let now = json(p, 0);
    let mut set = Map::new();
    if let Some(v) = given.get("name") {
        set.insert("name".into(), name(c, "purposes", v, id)?);
    }
    if let Some(v) = given.get("star") {
        set.insert("star".into(), json!(v == true));
    }
    if let Some(v) = given.get("fields") {
        set.insert("fields".into(), fields(v, &p.fields)?);
    }
    if let Some(v) = given.get("proofs") {
        set.insert("proofs".into(), needed(proofs(v)?));
    }
    set.retain(|k, v| now[k.as_str()] != *v);
    if set.is_empty() {
        return Err(user("error.nothing"));
    }
    if let Some(found) = edit::conflict(args, &set, &now) {
        return Ok(found);
    }
    let mut keep = Keep::default();
    write(c, &mut keep, id, &set)?;
    let after = Book::read(c)?;
    let p = after.purpose(Some(id)).ok_or_else(|| user("error.gone"))?;
    Ok(
        json!({ "purpose": json(p, used(&after, id)), "changed": changed(&book, &after), "undo": keep.done(c)? }),
    )
}

/// Which purposes would be written, and with what. Fields and proofs that are not named stay as each purpose has them.
pub fn applied(book: &Book, args: &Value) -> Out<Vec<(i64, Map<String, Value>)>> {
    let ids = edit::ids(args, "ids")?;
    let given = args["fields"].as_object().cloned().unwrap_or_default();
    let more = if args["proofs"].is_null() {
        Map::new()
    } else {
        proofs(&args["proofs"])?
    };
    if given.iter().any(|(k, show)| {
        !FIELDS.contains(&k.as_str()) || !["off", "shown", "required"].iter().any(|s| show == s)
    }) {
        return Err(user("error.failed"));
    }
    if given.is_empty() && more.is_empty() {
        return Err(user("error.nothing"));
    }
    let mut out = vec![];
    for p in book.purposes.iter().filter(|p| ids.contains(&p.id)) {
        let now = json(p, 0);
        let fields: Vec<Value> = p.fields.iter().map(|(k, show)| json!({ "key": k, "show": given.get(k).cloned().unwrap_or_else(|| json!(show)) })).collect();
        let mut proofs = p.proofs.clone();
        proofs.extend(more.clone());
        let mut set = Map::from_iter([
            ("fields".to_string(), json!(fields)),
            ("proofs".to_string(), needed(proofs)),
        ]);
        set.retain(|k, v| now[k.as_str()] != *v);
        if !set.is_empty() {
            out.push((p.id, set));
        }
    }
    Ok(out)
}

pub fn apply(c: &Connection, args: &Value) -> Rpc {
    let book = Book::read(c)?;
    let going = applied(&book, args)?;
    if args["dry"] == true || going.is_empty() {
        return Ok(json!({ "n": going.len(), "changed": 0, "undo": null }));
    }
    let mut keep = Keep::default();
    for (id, set) in &going {
        write(c, &mut keep, *id, set)?;
    }
    let after = Book::read(c)?;
    Ok(json!({ "n": going.len(), "changed": changed(&book, &after), "undo": keep.done(c)? }))
}

pub fn delete(c: &Connection, args: &Value) -> Rpc {
    let ids = edit::ids(args, "ids")?;
    let mut n = 0;
    for id in ids {
        if count(c, "SELECT count(*) FROM splits WHERE purpose = ?1", [id])? > 0 {
            return Err(user("error.in_use"));
        }
        n += c.execute("DELETE FROM purposes WHERE id = ?1", [id])?;
    }
    if n == 0 {
        return Err(user("error.gone"));
    }
    bump(c)?;
    Ok(json!({ "n": n }))
}
