//! What is kept about a contract, and the folders and types contracts are parted by.
use crate::app::Cx;
use crate::contracts::Contract;
use crate::db::{all as rows, count, one, put_setting, setting};
use crate::rpc::{Out, Rpc, s, user};
use rusqlite::Row;
use serde_json::{Value, json};

/// Key and kind of the fields every contract has.
pub const BASIC: [(&str, &str); 8] =
    [("party", "text"), ("signed", "date"), ("starts", "date"), ("ends", "date"), ("amount", "number"), ("auto", "check"), ("notice", "date"), ("change_by", "date")];
const KINDS: [&str; 5] = ["text", "number", "date", "choice", "check"];
const MOST: i64 = 100;
const MOST_TYPES: i64 = 50;
const NAME: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub key: String,
    pub name: String,
    pub kind: String,
    pub by: String,
    pub about: String,
    pub scope: String,
    pub scope_id: Option<i64>,
    pub options: Vec<String>,
    pub basic: bool,
}

impl Field {
    pub fn json(&self) -> Value {
        json!({ "key": self.key, "name": self.name, "kind": self.kind, "by": self.by, "about": self.about, "scope": self.scope, "scope_id": self.scope_id, "options": self.options, "basic": self.basic })
    }
}

pub fn len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// A trimmed name that is there and not longer than `most`.
pub fn named(text: &str, most: usize) -> Out<String> {
    let name = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match len(&name) {
        0 => Err(user("error.name_empty")),
        n if n > most => Err(user("error.name_long")),
        _ => Ok(name),
    }
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

// ---------- fields ----------
fn read(r: &Row<'_>) -> rusqlite::Result<Field> {
    let options: String = r.get(7)?;
    Ok(Field {
        key: format!("f{}", r.get::<_, i64>(0)?),
        name: r.get(1)?,
        kind: r.get(2)?,
        by: r.get(3)?,
        about: r.get(4)?,
        scope: r.get(5)?,
        scope_id: r.get(6)?,
        options: serde_json::from_str(&options).unwrap_or_default(),
        basic: false,
    })
}

pub fn all(x: &Cx) -> Out<Vec<Field>> {
    let basic = |(key, kind): &(&str, &str)| Field {
        key: key.to_string(),
        name: x.t(&format!("base.field.{key}"), &[]),
        kind: kind.to_string(),
        by: "ai".into(),
        about: String::new(),
        scope: "all".into(),
        scope_id: None,
        options: vec![],
        basic: true,
    };
    let mut out: Vec<Field> = BASIC.iter().map(basic).collect();
    out.extend(rows(x.c, "SELECT id, name, kind, by, about, scope, scope_id, options FROM fields ORDER BY ord, id", [], read)?);
    Ok(out)
}

fn covers(x: &Cx, f: &Field, folder: i64, type_: i64) -> Out<bool> {
    Ok(match f.scope.as_str() {
        "folder" => f.scope_id == Some(folder) || f.scope_id == parent(x, folder)?,
        "type" => f.scope_id == Some(type_),
        _ => true,
    })
}

/// The fields one contract shows: the basic ones, those of its folder and type, then those of every contract.
pub fn of(x: &Cx, c: &Contract) -> Out<Vec<Field>> {
    let (mut basic, mut near, mut wide) = (vec![], vec![], vec![]);
    for f in all(x)? {
        if covers(x, &f, c.folder, c.type_)? {
            if f.basic { &mut basic } else if f.scope == "all" { &mut wide } else { &mut near }.push(f);
        }
    }
    basic.extend(near);
    basic.extend(wide);
    Ok(basic)
}

pub fn get(x: &Cx, key: &str) -> Out<Field> {
    all(x)?.into_iter().find(|f| f.key == key).ok_or_else(|| user("error.gone"))
}

/// A number as `1234.5`: with or without commas between the thousands, no zeros that say nothing.
fn number(text: &str, minus: bool, places: usize) -> Option<String> {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let (sign, text) = match text.strip_prefix('-') {
        Some(t) if minus => ("-", t.to_string()),
        Some(_) => return None,
        None => ("", text),
    };
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let groups: Vec<&str> = whole.split(',').collect();
    let grouped = groups.len() == 1 || (!groups[0].is_empty() && groups[0].len() <= 3 && groups[1..].iter().all(|g| g.len() == 3));
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    let whole = groups.concat();
    if !grouped || !digits(&whole) || !digits(part) || (whole.is_empty() && part.is_empty()) {
        return None;
    }
    let (whole, part) = (whole.trim_start_matches('0'), part.trim_end_matches('0'));
    if whole.len() + part.len() > 15 || part.len() > places {
        return None;
    }
    let whole = if whole.is_empty() { "0" } else { whole };
    let sign = if whole == "0" && part.is_empty() { "" } else { sign };
    Some(if part.is_empty() { format!("{sign}{whole}") } else { format!("{sign}{whole}.{part}") })
}

/// A plain amount with more digits than are kept.
fn too_big(text: &str) -> bool {
    let text: String = text.chars().filter(|c| !c.is_whitespace() && *c != ',').collect();
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    digits(whole) && digits(part) && part.len() <= 2 && whole.trim_start_matches('0').len() + part.len() > 15
}

/// The value as it is kept, or why it is not one. An empty value stays empty.
pub fn check(f: &Field, value: &str) -> Out<String> {
    let v = value.trim();
    if v.is_empty() {
        return Ok(String::new());
    }
    match f.kind.as_str() {
        "number" if f.key == "amount" => number(v, false, 2).ok_or_else(|| user(if too_big(v) { "error.amount_big" } else { "error.amount_bad" })),
        "number" => number(v, true, 15).ok_or_else(|| user("error.bad_value")),
        "date" => crate::dates::parse(v).map(crate::dates::iso).ok_or_else(|| user("error.date_bad")),
        "check" if v == "1" || v == "0" => Ok(v.into()),
        "choice" => f.options.iter().find(|o| same(o, v)).cloned().ok_or_else(|| user("error.bad_value")),
        "text" if len(v) <= if f.key == "party" { 120 } else { 1000 } => Ok(v.into()),
        "text" => Err(user("error.too_long")),
        _ => Err(user("error.bad_value")),
    }
}

/// No two fields one contract could show have the same name.
fn free(x: &Cx, name: &str, scope: &str, scope_id: Option<i64>, but: &str) -> Out<bool> {
    for f in all(x)?.iter().filter(|f| f.key != but && same(&f.name, name)) {
        let apart = match (f.scope.as_str(), scope) {
            ("type", "type") => f.scope_id != scope_id,
            ("folder", "folder") => {
                let (a, b) = (f.scope_id.unwrap_or(0), scope_id.unwrap_or(0));
                a != b && parent(x, a)? != Some(b) && parent(x, b)? != Some(a)
            }
            _ => false,
        };
        if !apart {
            return Ok(false);
        }
    }
    Ok(true)
}

fn choices(list: impl Iterator<Item = String>) -> Out<Vec<String>> {
    let mut out: Vec<String> = vec![];
    for o in list {
        let o = named(&o, 80)?;
        if out.iter().any(|p| same(p, &o)) {
            return Err(user("error.name_same"));
        }
        out.push(o);
    }
    match out.len() {
        0 => Err(user("error.bad_value")),
        n if n > 50 => Err(user("error.too_many")),
        _ => Ok(out),
    }
}

fn about(a: &Value) -> Out<String> {
    let about = s(a, "about");
    if len(&about) > 1000 { Err(user("error.too_long")) } else { Ok(about) }
}

fn add(x: &Cx, a: &Value) -> Rpc {
    let (name, kind, by, scope) = (named(&s(a, "name"), NAME)?, s(a, "kind"), s(a, "by"), s(a, "scope"));
    let scope_id = a["scope_id"].as_i64().filter(|_| scope != "all");
    let there = match (scope.as_str(), scope_id) {
        ("all", _) => true,
        ("folder", Some(id)) => folder(x, id).is_ok(),
        ("type", Some(id)) => type_name(x, id).is_ok(),
        _ => false,
    };
    if !KINDS.contains(&kind.as_str()) || !["ai", "me"].contains(&by.as_str()) || !there {
        return Err(user("error.bad_value"));
    }
    if !free(x, &name, &scope, scope_id, "")? {
        return Err(user("error.name_same"));
    }
    if count(x.c, "SELECT count(*) FROM fields", [])? >= MOST {
        return Err(user("error.too_many"));
    }
    let list = a["options"].as_array().into_iter().flatten().map(|o| o.as_str().unwrap_or_default().to_string());
    let options = if kind == "choice" { choices(list)? } else { vec![] };
    let id = insert(x, &name, &kind, &by, &about(a)?, (&scope, scope_id), &options)?;
    let key = format!("f{id}");
    let mine = a["contract"].as_i64();
    if let (Some(contract), Some(value)) = (mine, a["value"].as_str().filter(|v| !v.trim().is_empty())) {
        let quote = s(a, "quote");
        let by = if by == "ai" && !quote.is_empty() { "ai" } else { x.by };
        let v = crate::contracts::Val { value: value.into(), by: by.into(), file: a["file"].as_i64(), quote, at: x.now, ..Default::default() };
        crate::contracts::put(x, contract, &key, &v)?;
    }
    let f = get(x, &key)?;
    let mut others = 0;
    for c in crate::contracts::all(x)?.iter().filter(|c| Some(c.id) != mine) {
        others += covers(x, &f, c.folder, c.type_)? as i64;
    }
    Ok(json!({ "key": key, "others": others }))
}

pub fn insert(x: &Cx, name: &str, kind: &str, by: &str, about: &str, scope: (&str, Option<i64>), options: &[String]) -> Out<i64> {
    x.c.execute(
        "INSERT INTO fields (name, kind, by, about, scope, scope_id, options, ord) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, (SELECT ifnull(max(ord), 0) + 1 FROM fields))",
        (name, kind, by, about, scope.0, scope.1, json!(options).to_string()),
    )?;
    Ok(x.c.last_insert_rowid())
}

fn own(x: &Cx, key: &str) -> Out<(i64, Field)> {
    let f = get(x, key)?;
    let id = key.strip_prefix('f').and_then(|n| n.parse().ok()).filter(|_| !f.basic).ok_or_else(|| user("error.basic"))?;
    Ok((id, f))
}

fn set(x: &Cx, a: &Value) -> Rpc {
    let (id, f) = own(x, &s(a, "key"))?;
    let given: Vec<(String, String)> = a["options"].as_array().into_iter().flatten().map(|o| (s(o, "old"), s(o, "name"))).collect();
    let choice = f.kind == "choice" && a["options"].is_array();
    let gone: Vec<&String> = f.options.iter().filter(|o| choice && !given.iter().any(|(old, _)| old == *o)).collect();
    let mut used = 0;
    for o in &gone {
        used += count(x.c, "SELECT count(*) FROM vals WHERE key = ?1 AND value = ?2", (&f.key, o))?;
    }
    if a["look"] == true {
        return Ok(json!({ "used": used }));
    }
    let name = if a["name"].is_string() { named(&s(a, "name"), NAME)? } else { f.name.clone() };
    if !free(x, &name, &f.scope, f.scope_id, &f.key)? {
        return Err(user("error.name_same"));
    }
    let about = if a["about"].is_string() { about(a)? } else { f.about.clone() };
    let options = if choice { choices(given.iter().map(|g| g.1.clone()))? } else { f.options.clone() };
    x.c.execute("UPDATE fields SET name = ?2, about = ?3, options = ?4 WHERE id = ?1", (id, &name, &about, json!(options).to_string()))?;
    if choice {
        // Read before any is written: two choices may trade names.
        let held = rows(x.c, "SELECT contract, value FROM vals WHERE key = ?1", [&f.key], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        for (contract, value) in held {
            match given.iter().position(|(old, _)| *old == value) {
                Some(n) => x.c.execute("UPDATE vals SET value = ?3 WHERE contract = ?1 AND key = ?2", (contract, &f.key, &options[n]))?,
                None => x.c.execute("DELETE FROM vals WHERE contract = ?1 AND key = ?2", (contract, &f.key))?,
            };
        }
    }
    Ok(json!({ "used": used }))
}

pub fn drop_field(x: &Cx, id: i64) -> Out<()> {
    x.c.execute("DELETE FROM vals WHERE key = ?1", [format!("f{id}")])?;
    x.c.execute("DELETE FROM fields WHERE id = ?1", [id])?;
    Ok(())
}

/// Gives what is in `ids` the order numbers of its members, so the rest keeps its place.
fn reorder(x: &Cx, table: &str, ids: &[i64]) -> Out<()> {
    let mut left: Vec<i64> = rows(x.c, &format!("SELECT id FROM {table} ORDER BY ord, id"), [], |r| r.get(0))?;
    let mut next = ids.iter().filter(|id| left.contains(id)).copied().collect::<Vec<_>>().into_iter();
    for at in left.iter_mut().filter(|id| ids.contains(id)) {
        *at = next.next().unwrap_or(*at);
    }
    for (n, id) in left.iter().enumerate() {
        x.c.execute(&format!("UPDATE {table} SET ord = ?2 WHERE id = ?1"), (id, n as i64))?;
    }
    Ok(())
}

// ---------- folders ----------
fn parent(x: &Cx, id: i64) -> Out<Option<i64>> {
    Ok(one(x.c, "SELECT parent FROM folders WHERE id = ?1", [id], |r| r.get(0))?.flatten())
}

/// Name and whether it is the basic one.
pub fn folder(x: &Cx, id: i64) -> Out<(String, bool)> {
    one(x.c, "SELECT name, basic FROM folders WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?.ok_or_else(|| user("error.gone"))
}

fn free_folder(x: &Cx, name: &str, parent: Option<i64>, but: i64) -> Out<()> {
    let names = rows(x.c, "SELECT name FROM folders WHERE parent IS ?1 AND id <> ?2", (parent, but), |r| r.get::<_, String>(0))?;
    if names.iter().any(|n| same(n, name)) { Err(user("error.name_same")) } else { Ok(()) }
}

pub fn add_folder(x: &Cx, name: &str, parent: Option<i64>) -> Out<i64> {
    let name = named(name, NAME)?;
    if let Some(p) = parent {
        folder(x, p)?;
        if self::parent(x, p)?.is_some() {
            return Err(user("error.bad_value"));
        }
    }
    free_folder(x, &name, parent, 0)?;
    if count(x.c, "SELECT count(*) FROM folders", [])? >= MOST {
        return Err(user("error.too_many"));
    }
    x.c.execute("INSERT INTO folders (name, parent, ord) VALUES (?1, ?2, (SELECT ifnull(max(ord), 0) + 1 FROM folders))", (&name, parent))?;
    Ok(x.c.last_insert_rowid())
}

/// Fields of a folder or type that goes away move on with its contracts, so no value is lost.
fn move_fields(x: &Cx, scope: &str, from: i64, to: i64) -> Out<()> {
    for f in all(x)?.into_iter().filter(|f| f.scope == scope && f.scope_id == Some(from)) {
        let mut name = f.name.clone();
        for n in 2.. {
            if free(x, &name, scope, Some(to), &f.key)? {
                break;
            }
            name = format!("{} {n}", f.name.chars().take(NAME - 4).collect::<String>());
        }
        x.c.execute("UPDATE fields SET scope_id = ?2, name = ?3 WHERE 'f' || id = ?1", (&f.key, to, name))?;
    }
    Ok(())
}

pub fn drop_folder(x: &Cx, id: i64) -> Out<()> {
    if folder(x, id)?.1 {
        return Err(user("error.basic"));
    }
    let basic = crate::contracts::basic_folder(x)?;
    x.c.execute("UPDATE contracts SET folder = ?2 WHERE folder = ?1", (id, basic))?;
    move_fields(x, "folder", id, basic)?;
    x.c.execute("UPDATE folders SET parent = NULL WHERE parent = ?1", [id])?;
    x.c.execute("DELETE FROM folders WHERE id = ?1", [id])?;
    Ok(())
}

/// Folders in the order they are shown, with how many registered contracts each holds itself.
pub fn folders(x: &Cx) -> Out<Vec<Value>> {
    let sql = "SELECT id, name, parent, (SELECT count(*) FROM contracts c WHERE c.folder = f.id AND c.state = 'ok'), basic FROM folders f ORDER BY basic, ord, id";
    let row = |r: &Row<'_>| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "parent": r.get::<_, Option<i64>>(2)?, "count": r.get::<_, i64>(3)?, "basic": r.get::<_, bool>(4)? }));
    Ok(rows(x.c, sql, [], row)?)
}

fn call_folder(x: &Cx, name: &str, a: &Value) -> Rpc {
    let id = a["id"].as_i64().unwrap_or(0);
    match name {
        "folders.add" => return Ok(json!({ "id": add_folder(x, &s(a, "name"), a["parent"].as_i64())? })),
        "folders.set" => {
            folder(x, id)?;
            let name = named(&s(a, "name"), NAME)?;
            free_folder(x, &name, parent(x, id)?, id)?;
            x.c.execute("UPDATE folders SET name = ?2, sample = 0 WHERE id = ?1", (id, name))?;
        }
        _ => drop_folder(x, id)?,
    }
    Ok(json!({ "id": id }))
}

// ---------- types ----------
pub fn type_name(x: &Cx, id: i64) -> Out<String> {
    one(x.c, "SELECT name FROM types WHERE id = ?1", [id], |r| r.get(0))?.ok_or_else(|| user("error.gone"))
}

/// Color of a type. It goes with the type, not with its place in the list.
pub fn tone(id: i64) -> i64 {
    (id - 1).rem_euclid(6) + 1
}

pub fn types(x: &Cx) -> Out<Vec<Value>> {
    let sql = "SELECT id, name, (SELECT count(*) FROM contracts c WHERE c.type = t.id AND c.state = 'ok'), key FROM types t ORDER BY ord, id";
    let row = |r: &Row<'_>| {
        let id: i64 = r.get(0)?;
        Ok(json!({ "id": id, "name": r.get::<_, String>(1)?, "count": r.get::<_, i64>(2)?, "basic": r.get::<_, String>(3)? == "etc", "tone": tone(id) }))
    };
    Ok(rows(x.c, sql, [], row)?)
}

fn free_type(x: &Cx, name: &str, but: i64) -> Out<()> {
    let names = rows(x.c, "SELECT name FROM types WHERE id <> ?1", [but], |r| r.get::<_, String>(0))?;
    if names.iter().any(|n| same(n, name)) { Err(user("error.name_same")) } else { Ok(()) }
}

pub fn add_type(x: &Cx, key: &str, name: &str) -> Out<i64> {
    let name = named(name, NAME)?;
    free_type(x, &name, 0)?;
    if count(x.c, "SELECT count(*) FROM types", [])? >= MOST_TYPES {
        return Err(user("error.too_many"));
    }
    x.c.execute("INSERT INTO types (key, name, ord) VALUES (?1, ?2, (SELECT ifnull(max(ord), 0) + 1 FROM types))", (key, &name))?;
    Ok(x.c.last_insert_rowid())
}

/// The type whose name is in the name of a file, if one is.
pub fn type_in(x: &Cx, words: &str) -> Out<i64> {
    let words = words.to_lowercase();
    let named = rows(x.c, "SELECT id, name FROM types WHERE key <> 'etc' ORDER BY length(name) DESC, ord", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    match named.into_iter().find(|(_, n)| words.contains(&n.to_lowercase())) {
        Some((id, _)) => Ok(id),
        None => crate::contracts::type_by_key(x, "etc"),
    }
}

fn ids(v: &Value) -> Vec<i64> {
    v.as_array().into_iter().flatten().filter_map(Value::as_i64).collect()
}

fn call_type(x: &Cx, name: &str, a: &Value) -> Rpc {
    let id = a["id"].as_i64().unwrap_or(0);
    match name {
        "types.get" => return Ok(json!({ "rows": types(x)? })),
        "types.add" => return Ok(json!({ "id": add_type(x, "", &s(a, "name"))? })),
        "types.order" => reorder(x, "types", &ids(&a["ids"]))?,
        "types.set" => {
            type_name(x, id)?;
            let name = named(&s(a, "name"), NAME)?;
            free_type(x, &name, id)?;
            x.c.execute("UPDATE types SET name = ?2 WHERE id = ?1", (id, name))?;
        }
        _ => {
            type_name(x, id)?;
            let etc = crate::contracts::type_by_key(x, "etc")?;
            if id == etc {
                return Err(user("error.basic"));
            }
            x.c.execute("UPDATE contracts SET type = ?2 WHERE type = ?1", (id, etc))?;
            move_fields(x, "type", id, etc)?;
            x.c.execute("DELETE FROM types WHERE id = ?1", [id])?;
        }
    }
    Ok(json!({ "id": id }))
}

// ---------- guides ----------
/// How the person wants contracts parted. `what`: folder, type.
pub fn guide(x: &Cx, what: &str) -> Out<String> {
    if !["folder", "type"].contains(&what) {
        return Err(user("error.bad_value"));
    }
    Ok(setting(x.c, &format!("guide.{what}"))?.as_str().unwrap_or_default().to_string())
}

fn call_guide(x: &Cx, name: &str, a: &Value) -> Rpc {
    let what = s(a, "what");
    let now = guide(x, &what)?;
    if name == "guides.get" {
        return Ok(json!({ "text": now }));
    }
    if a["was"].as_str().is_some_and(|was| was.trim() != now) {
        return Ok(json!({ "conflict": { "now": now } }));
    }
    let text = s(a, "text");
    if len(&text) > 2000 {
        return Err(user("error.too_long"));
    }
    put_setting(x.c, &format!("guide.{what}"), &json!(text))?;
    Ok(json!({ "text": text }))
}

pub fn call(x: &Cx, name: &str, a: &Value) -> Rpc {
    match name {
        "fields.add" => add(x, a),
        "fields.set" => set(x, a),
        "fields.order" => {
            let keys: Vec<i64> = a["keys"].as_array().into_iter().flatten().filter_map(|k| k.as_str()?.strip_prefix('f')?.parse().ok()).collect();
            reorder(x, "fields", &keys)?;
            Ok(json!({}))
        }
        "fields.delete" => {
            drop_field(x, own(x, &s(a, "key"))?.0)?;
            Ok(json!({}))
        }
        _ if name.starts_with("folders.") => call_folder(x, name, a),
        _ if name.starts_with("types.") => call_type(x, name, a),
        "guides.get" | "guides.set" => call_guide(x, name, a),
        _ => Err(user("error.failed")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::contracts::tests::{app, bad, made};
    use std::sync::Arc;

    fn field(a: &Arc<App>, name: &str, kind: &str, scope: &str, id: Value) -> Out<String> {
        let v = json!({ "name": name, "kind": kind, "by": "me", "about": "", "scope": scope, "scope_id": id, "options": ["하나", "둘"] });
        a.call("fields.add", &v).map(|v| v["key"].as_str().unwrap().to_string())
    }
    fn folder(a: &Arc<App>, name: &str, parent: Value) -> Out<Value> {
        a.call("folders.add", &json!({ "name": name, "parent": parent })).map(|v| v["id"].clone())
    }
    fn seen(a: &Arc<App>, id: i64) -> Vec<String> {
        a.call("contracts.get", &json!({ "id": id })).unwrap()["fields"].as_array().unwrap().iter().skip(8).map(|f| f["name"].as_str().unwrap().into()).collect()
    }

    #[test]
    fn folders_have_one_level_and_leave_nothing_behind() {
        let a = app("ko");
        let top = folder(&a, " 영업 ", Value::Null).unwrap();
        let low = folder(&a, "국내", top.clone()).unwrap();
        assert_eq!(folder(&a, "더 아래", low.clone()).unwrap_err().1, "error.bad_value");
        assert_eq!(folder(&a, "영업", Value::Null).unwrap_err().1, "error.name_same");
        assert_eq!(folder(&a, " ", Value::Null).unwrap_err().1, "error.name_empty");
        let near = field(&a, "담당", "text", "folder", top.clone()).unwrap();
        let id = made(&a, "계약", &[]);
        assert!(seen(&a, id).is_empty());
        a.call("contracts.move", &json!({ "ids": [id], "to": low })).unwrap();
        assert_eq!(seen(&a, id), ["담당"]);
        a.call("contracts.set", &json!({ "id": id, "key": near, "value": "김" })).unwrap();
        a.call("folders.delete", &json!({ "id": top })).unwrap();
        let c = a.call("contracts.get", &json!({ "id": id })).unwrap();
        assert_eq!((&c["folder"], &c["vals"][&near]["value"]), (&low, &json!("김")));
        a.call("folders.delete", &json!({ "id": low })).unwrap();
        let all = a.call("state", &json!({})).unwrap()["folders"].clone();
        assert_eq!((all.as_array().unwrap().len(), &all[0]["basic"], &all[0]["count"]), (1, &json!(true), &json!(1)));
        assert_eq!(seen(&a, id), ["담당"]);
        assert_eq!(bad(&a, "folders.delete", json!({ "id": all[0]["id"] })), "error.basic");
        for n in 0..99 {
            folder(&a, &format!("분류 {n}"), Value::Null).unwrap();
        }
        assert_eq!(folder(&a, "하나 더", Value::Null).unwrap_err().1, "error.too_many");
    }

    #[test]
    fn types_keep_their_order_and_color() {
        let a = app("ko");
        let rows = || a.call("types.get", &json!({})).unwrap()["rows"].as_array().unwrap().clone();
        let id = a.call("types.add", &json!({ "name": "광고" })).unwrap()["id"].clone();
        assert_eq!(bad(&a, "types.add", json!({ "name": "광고 " })), "error.name_same");
        let mut ids: Vec<Value> = rows().iter().map(|r| r["id"].clone()).collect();
        assert_eq!((ids.len(), &rows()[7]["basic"], &rows()[8]["tone"]), (9, &json!(true), &json!(3)));
        ids.rotate_right(1);
        a.call("types.order", &json!({ "ids": ids })).unwrap();
        assert_eq!((&rows()[0]["name"], &rows()[0]["tone"]), (&json!("광고"), &json!(3)));
        let c = made(&a, "광고 대행", &[]);
        assert_eq!(a.call("contracts.get", &json!({ "id": c })).unwrap()["type"], id);
        a.call("types.delete", &json!({ "id": id })).unwrap();
        let etc = rows().iter().find(|r| r["basic"] == true).unwrap()["id"].clone();
        assert_eq!(a.call("contracts.get", &json!({ "id": c })).unwrap()["type"], etc);
        assert_eq!(bad(&a, "types.delete", json!({ "id": etc })), "error.basic");
    }

    #[test]
    fn fields_seen_together_have_names_of_their_own() {
        let a = app("ko");
        assert_eq!(field(&a, "금액", "text", "type", json!(1)).unwrap_err().1, "error.name_same");
        let one = field(&a, "보증금", "number", "type", json!(1)).unwrap();
        field(&a, "보증금", "number", "type", json!(2)).unwrap();
        assert_eq!(field(&a, "보증금", "text", "all", Value::Null).unwrap_err().1, "error.name_same");
        assert_eq!(field(&a, "x", "text", "type", json!(99)).unwrap_err().1, "error.bad_value");
        assert_eq!(field(&a, "x", "picture", "all", Value::Null).unwrap_err().1, "error.bad_value");
        assert_eq!(field(&a, &"가".repeat(41), "text", "all", Value::Null).unwrap_err().1, "error.name_long");
        assert_eq!(bad(&a, "fields.set", json!({ "key": "party", "name": "x" })), "error.basic");
        assert_eq!(bad(&a, "fields.delete", json!({ "key": "f99" })), "error.gone");
        // A value of a type the contract no longer has is only hidden.
        let id = made(&a, "계약", &[]);
        a.call("contracts.type", &json!({ "ids": [id], "to": 1 })).unwrap();
        a.call("contracts.set", &json!({ "id": id, "key": one, "value": "-12.50" })).unwrap();
        a.call("contracts.type", &json!({ "ids": [id], "to": 3 })).unwrap();
        assert!(seen(&a, id).is_empty());
        a.call("contracts.type", &json!({ "ids": [id], "to": 1 })).unwrap();
        assert_eq!(a.call("contracts.get", &json!({ "id": id })).unwrap()["vals"][&one]["value"], "-12.5");
    }

    #[test]
    fn choices_change_with_the_contracts_that_use_them() {
        let a = app("ko");
        let key = field(&a, "지급 방식", "choice", "all", Value::Null).unwrap();
        let (one, two) = (made(&a, "하나", &[(&key, "하나")]), made(&a, "둘", &[(&key, "둘")]));
        assert_eq!(bad(&a, "contracts.set", json!({ "id": one, "key": key, "value": "셋" })), "error.bad_value");
        let of = |id: i64| a.call("contracts.get", &json!({ "id": id })).unwrap()["vals"][&key]["value"].clone();
        let set = |options: Value, look: bool| a.call("fields.set", &json!({ "key": key, "name": "지급 방식", "about": "", "options": options, "look": look })).map(|v| v["used"].clone());
        // Names traded: nobody ends with the wrong one.
        set(json!([{ "old": "하나", "name": "둘" }, { "old": "둘", "name": "하나" }]), false).unwrap();
        assert_eq!((of(one), of(two)), (json!("둘"), json!("하나")));
        let only = json!([{ "old": "하나", "name": "하나" }, { "old": "", "name": "새것" }]);
        assert_eq!(set(only.clone(), true).unwrap(), 1);
        assert_eq!(of(one), "둘");
        assert_eq!(set(only, false).unwrap(), 1);
        assert_eq!((of(one), of(two)), (Value::Null, json!("하나")));
        assert_eq!(set(json!([]), false).unwrap_err().1, "error.bad_value");
        assert_eq!(set(json!([{ "old": "하나", "name": "a" }, { "old": "", "name": "A" }]), false).unwrap_err().1, "error.name_same");
    }

    #[test]
    fn a_tried_value_goes_in_with_its_field() {
        let a = app("ko");
        let (one, _) = (made(&a, "하나", &[]), made(&a, "둘", &[]));
        let f = a.call("files.write", &json!({ "contract": one, "title": "글", "label": "", "body": "관할은 서울이다" })).unwrap()["id"].clone();
        let v = json!({ "name": "관할", "kind": "text", "by": "ai", "about": "", "scope": "all", "scope_id": null, "options": [], "contract": one, "value": "서울", "quote": "관할은 서울", "file": f });
        let out = a.call("fields.add", &v).unwrap();
        assert_eq!(out["others"], 1);
        let val = a.call("contracts.get", &json!({ "id": one })).unwrap()["vals"][out["key"].as_str().unwrap()].clone();
        assert_eq!((&val["value"], &val["by"], &val["file"]), (&json!("서울"), &json!("ai"), &f));
        a.call("fields.delete", &json!({ "key": out["key"] })).unwrap();
        assert!(a.call("contracts.get", &json!({ "id": one })).unwrap()["vals"].as_object().unwrap().is_empty());
    }

    #[test]
    fn guides_are_not_written_over() {
        let a = app("ko");
        a.call("guides.set", &json!({ "what": "type", "text": "용역은 업무위탁", "was": "" })).unwrap();
        assert_eq!(a.call("guides.set", &json!({ "what": "type", "text": "다른 글", "was": "" })).unwrap(), json!({ "conflict": { "now": "용역은 업무위탁" } }));
        assert_eq!(a.call("guides.get", &json!({ "what": "type" })).unwrap()["text"], "용역은 업무위탁");
        assert_eq!(a.call("guides.get", &json!({ "what": "folder" })).unwrap()["text"], "");
        assert_eq!(bad(&a, "guides.set", json!({ "what": "type", "text": "가".repeat(2001) })), "error.too_long");
        assert_eq!(bad(&a, "guides.set", json!({ "what": "lang", "text": "x" })), "error.bad_value");
    }

    #[test]
    fn starts_in_each_language() {
        for (lang, cur, country) in [("ko", "KRW", "KR"), ("ja", "JPY", "JP"), ("zh-Hans", "CNY", "CN"), ("en", "USD", "US"), ("es", "EUR", "ES"), ("fr", "EUR", "FR"), ("pt-BR", "BRL", "BR")] {
            let a = app(lang);
            let s = a.call("state", &json!({})).unwrap();
            assert_eq!((&s["currency"], &s["country"], &s["first"], s["types"].as_array().unwrap().len()), (&json!(cur), &json!(country), &json!(true), 8));
            let g = a.call("settings.set", &json!({ "currency": "EUR", "country": "" })).unwrap();
            assert_eq!((&g["currency"], &g["country"], g["countries"].as_array().unwrap().len()), (&json!("EUR"), &json!(""), 30));
            assert!(g["countries"].as_array().unwrap().iter().all(|c| !c["name"].as_str().unwrap().starts_with("srv1")));
            assert_eq!(bad(&a, "settings.set", json!({ "currency": "XXX" })), "error.bad_value");
        }
    }
}
