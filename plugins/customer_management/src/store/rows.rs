//! Records as the plugin works with them, read many at once.
use super::acts;
use super::answers::answer;
use super::calc::{self, Calc};
use super::files;
use super::stages::{Stage, stages};
use super::text::{full_name, money_text};
use super::work::cell;
use super::{Res, id_of, list_of, stop};
use crate::cx::Cx;
use crate::fields::{self, Edit, KINDS};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct Named {
    pub id: i64,
    pub kind: String,
    pub name: String,
}

impl Named {
    fn json(&self) -> Value {
        json!({ "id": self.id, "kind": self.kind, "name": self.name })
    }
}

#[derive(Debug, Clone)]
pub struct Row {
    pub id: i64,
    pub kind: &'static str,
    pub name: String,
    /// Every field a person can change.
    pub v: Map<String, Value>,
    pub pos: f64,
    pub created_at: i64,
    pub deleted_at: Option<i64>,
    pub sample: bool,
    /// Emails or domains, the main one first.
    pub addresses: Vec<(String, bool)>,
    /// The primary company.
    pub company: Option<Named>,
    /// The first contact of a deal.
    pub contact: Option<Named>,
    pub calc: Calc,
}

impl Row {
    pub fn int(&self, key: &str) -> Option<i64> {
        self.v.get(key)?.as_i64()
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        self.v.get(key)?.as_str()
    }

    pub fn stage<'s>(&self, all: &'s [Stage]) -> Option<&'s Stage> {
        all.iter().find(|s| Some(s.id) == self.int("stage"))
    }
}

/// The email or domain field of a kind.
pub fn address_key(kind: &str) -> Option<&'static str> {
    match kind {
        "contact" => Some("email"),
        "company" => Some("domain"),
        _ => None,
    }
}

/// The columns of `records` that are fields of this kind.
fn columns(kind: &str) -> impl Iterator<Item = &'static str> {
    fields::of(kind).iter().filter(|f| f.edit != Edit::No && f.key != "email" && f.key != "domain").map(|f| f.key)
}

/// All that are not in the trash.
pub fn all(cx: &Cx, c: &Connection, kind: &str) -> Out<Vec<Row>> {
    let Some(kind) = KINDS.into_iter().find(|k| *k == kind) else { return Ok(vec![]) };
    let mut rows = read(cx, c, kind, None)?;
    finish(cx, c, &mut rows)?;
    Ok(rows)
}

/// In the order given, also those in the trash. Merged ones and unknown ids are left out.
pub fn by_ids(cx: &Cx, c: &Connection, ids: &[i64]) -> Out<Vec<Row>> {
    let list = list_of(ids);
    let mut rows = vec![];
    for kind in KINDS {
        rows.extend(read(cx, c, kind, Some(&list))?);
    }
    finish(cx, c, &mut rows)?;
    let place: HashMap<i64, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    rows.sort_by_key(|r| place.get(&r.id).copied());
    Ok(rows)
}

fn read(cx: &Cx, c: &Connection, kind: &'static str, ids: Option<&str>) -> Out<Vec<Row>> {
    let cols: Vec<&str> = columns(kind).collect();
    let only = if ids.is_some() { "merged_into IS NULL AND id IN (SELECT value FROM json_each(?2))" } else { "deleted_at IS NULL AND ?2 IS NULL" };
    let sql = format!("SELECT id, pos, created_at, deleted_at, sample, {} FROM records WHERE +kind = ?1 AND {only} ORDER BY id", cols.join(", "));
    let rows = db::all(c, &sql, (kind, ids), |r| {
        let mut v = Map::new();
        for (i, key) in cols.iter().enumerate() {
            v.insert(key.to_string(), cell(r.get_ref(i + 5)?));
        }
        let text = |k: &str| v.get(k).and_then(Value::as_str);
        let name = if kind == "contact" { full_name(&cx.env.lang, text("last"), text("first")) } else { text("name").map(String::from) };
        Ok(Row {
            id: r.get(0)?,
            kind,
            name: name.unwrap_or_default(),
            pos: r.get::<_, Option<f64>>(1)?.unwrap_or(0.0),
            created_at: r.get(2)?,
            deleted_at: r.get(3)?,
            sample: r.get(4)?,
            v,
            addresses: vec![],
            company: None,
            contact: None,
            calc: Calc::default(),
        })
    })?;
    Ok(rows)
}

fn finish(cx: &Cx, c: &Connection, rows: &mut [Row]) -> Out<()> {
    let ids = list_of(&rows.iter().map(|r| r.id).collect::<Vec<_>>());
    let place: HashMap<i64, usize> = rows.iter().enumerate().map(|(i, r)| (r.id, i)).collect();
    let sql = "SELECT record, value, main FROM addresses WHERE record IN (SELECT value FROM json_each(?1)) ORDER BY main DESC, id";
    for (id, value, main) in db::all(c, sql, [&ids], |r| Ok((r.get::<_, i64>(0)?, r.get(1)?, r.get(2)?)))? {
        rows[place[&id]].addresses.push((value, main));
    }
    for r in rows.iter_mut() {
        let main = r.addresses.iter().find(|a| a.1).map(|a| a.0.clone());
        if let Some(key) = address_key(r.kind) {
            r.v.insert(key.into(), json!(main));
        }
        if r.name.is_empty() {
            r.name = main.unwrap_or_else(|| cx.t("none", &[]));
        }
    }
    for (id, tie) in ties(cx, c, &ids)? {
        let r = &mut rows[place[&id]];
        match tie.kind.as_str() {
            "company" => {
                r.company.get_or_insert(tie);
            }
            "contact" => {
                r.calc.people_n += 1;
                r.contact.get_or_insert(tie);
            }
            _ => r.calc.deals_n += 1,
        }
    }
    let stages = stages(c)?;
    rows.iter_mut().for_each(|r| calc::worth(r, &stages));
    Ok(())
}

/// What the records are linked to, the primary company first, then the oldest link.
fn ties(cx: &Cx, c: &Connection, ids: &str) -> Out<Vec<(i64, Named)>> {
    let sql = "SELECT l.record, r.id, r.kind, r.name, r.last, r.first,
          CASE WHEN r.kind = 'contact' AND coalesce(r.last, r.first) IS NULL THEN (SELECT value FROM addresses a WHERE a.record = r.id ORDER BY a.main DESC LIMIT 1) END
        FROM links l JOIN records r ON r.id = l.other
        WHERE r.deleted_at IS NULL AND l.record IN (SELECT value FROM json_each(?1)) ORDER BY l.main DESC, l.at, l.other";
    let text = |s: Option<String>| s.unwrap_or_default();
    let rows = db::all(c, sql, [ids], |r| {
        let kind: String = r.get(2)?;
        let name = match r.get::<_, Option<String>>(6)? {
            Some(email) => email,
            None if kind == "contact" => {
                text(full_name(&cx.env.lang, r.get::<_, Option<String>>(4)?.as_deref(), r.get::<_, Option<String>>(5)?.as_deref()))
            }
            None => text(r.get(3)?),
        };
        Ok((r.get(0)?, Named { id: r.get(1)?, kind, name }))
    })?;
    Ok(rows)
}

/// The JSON of whole records.
pub fn recs(cx: &Cx, c: &Connection, mut rows: Vec<Row>) -> Out<Vec<Value>> {
    calc::fill(cx, c, &mut rows)?;
    let ids = list_of(&rows.iter().map(|r| r.id).collect::<Vec<_>>());
    let mut from: HashMap<i64, Vec<Value>> = HashMap::new();
    let sql = "SELECT record, plugin, row_id FROM sources WHERE record IN (SELECT value FROM json_each(?1))";
    for (id, source) in
        db::all(c, sql, [&ids], |r| Ok((r.get::<_, i64>(0)?, json!({ "plugin": r.get::<_, String>(1)?, "row": r.get::<_, String>(2)? }))))?
    {
        from.entry(id).or_default().push(source);
    }
    Ok(rows.into_iter().map(|r| rec_json(&r, from.remove(&r.id).unwrap_or_default())).collect())
}

fn rec_json(r: &Row, sources: Vec<Value>) -> Value {
    let addresses: Vec<Value> = r.addresses.iter().map(|(value, main)| json!({ "value": value, "main": main })).collect();
    let of = |kind: &str| if r.kind == kind { json!(addresses) } else { json!([]) };
    let primary = r.company.as_ref().filter(|_| r.kind != "company").or(r.contact.as_ref().filter(|_| r.kind == "deal"));
    json!({
        "id": r.id, "kind": r.kind, "name": r.name, "v": r.v, "sample": r.sample, "deleted_at": r.deleted_at, "created_at": r.created_at,
        "emails": of("contact"), "domains": of("company"), "primary": primary.map(Named::json),
        "contact": r.contact.as_ref().filter(|_| r.kind == "deal").map(Named::json), "calc": r.calc.json(), "sources": sources,
    })
}

/// One record as `Rec`, also from the trash.
pub fn rec(cx: &Cx, c: &Connection, id: i64) -> Out<Option<Value>> {
    Ok(recs(cx, c, by_ids(cx, c, &[id])?)?.pop())
}

pub fn lite_of(cx: &Cx, c: &Connection, r: &Row, stages: &[Stage]) -> Value {
    let company = r.company.as_ref().map(|n| n.name.clone());
    let text = |k: &str| r.text(k).map(String::from);
    let parts = match r.kind {
        "contact" => vec![text("job"), company.or(text("company_text"))],
        "company" => vec![text("domain")],
        _ => vec![r.stage(stages).map(|s| s.name.clone()), r.int("amount").map(|n| money_text(cx, c, n))],
    };
    let sub = parts.into_iter().flatten().collect::<Vec<_>>().join(" · ");
    json!({ "id": r.id, "kind": r.kind, "name": r.name, "sub": sub, "sample": r.sample, "deleted": r.deleted_at.is_some() })
}

/// The short form of records, in the order given.
pub fn lite(cx: &Cx, c: &Connection, ids: &[i64]) -> Out<Vec<Value>> {
    let stages = stages(c)?;
    Ok(by_ids(cx, c, ids)?.iter().map(|r| lite_of(cx, c, r, &stages)).collect())
}

/// The living records linked to `id` by kind, the primary company marked.
fn tied(cx: &Cx, c: &Connection, id: i64, primary: Option<i64>) -> Out<Value> {
    let ids: Vec<i64> = db::all(c, "SELECT other FROM links WHERE record = ?1 ORDER BY main DESC, at, other", [id], |r| r.get(0))?;
    let stages = stages(c)?;
    let mut out = json!({ "contact": [], "company": [], "deal": [] });
    for r in by_ids(cx, c, &ids)?.iter().filter(|r| r.deleted_at.is_none()) {
        let mut tie = lite_of(cx, c, r, &stages);
        tie["main"] = json!(primary == Some(r.id));
        for key in ["email", "phone", "stage", "amount"] {
            tie[key] = r.v.get(key).cloned().unwrap_or(Value::Null);
        }
        out[r.kind].as_array_mut().into_iter().for_each(|all| all.push(tie.clone()));
    }
    Ok(out)
}

/// `{ gone }` when the id is not a record any more.
pub fn missing(c: &Connection, id: i64) -> Out<Value> {
    let mut at = id;
    // A record can be merged into one that was merged later.
    while let Some(Some(into)) = db::one(c, "SELECT merged_into FROM records WHERE id = ?1", [at], |r| r.get::<_, Option<i64>>(0))? {
        at = into;
    }
    let there = db::count(c, "SELECT count(*) FROM records WHERE id = ?1", [at])? > 0;
    Ok(if there && at != id { json!({ "gone": "merged", "into": at }) } else { json!({ "gone": "purged" }) })
}

/// A record that can be changed, or the answer that says why not.
pub fn live(cx: &Cx, c: &Connection, id: i64) -> Res<Row> {
    match by_ids(cx, c, &[id])?.pop() {
        Some(r) if r.deleted_at.is_none() => Ok(r),
        Some(_) => stop(json!({ "gone": "trash" })),
        None => stop(missing(c, id)?),
    }
}

pub fn record(cx: &Cx, c: &Connection, a: &Value) -> Rpc {
    let id = id_of(a, "id")?;
    let Some(row) = by_ids(cx, c, &[id])?.pop() else { return missing(c, id) };
    let primary = row.company.as_ref().map(|n| n.id);
    let ties = tied(cx, c, id, primary)?;
    let lines = acts::of_record(cx, c, id)?;
    let recent: Vec<i64> = lines.iter().filter(|l| l.kind != "auto").take(5).map(|l| l.id).collect();
    let total = lines.iter().filter(|l| l.kind != "auto").count();
    Ok(json!({
        "rec": rec(cx, c, id)?, "ties": ties, "files": files::of_record(c, id)?, "recent": acts::acts(cx, c, &recent, Some(id))?, "total": total,
        "summary": answer(c, id, "summary")?, "next": answer(c, id, "next")?,
    }))
}
