//! What a person changes by hand: rows typed in and corrected, decisions about items, signatures, and what is deleted.
use crate::change::Change;
use crate::check::Month;
use crate::read;
use crate::rows::{self, Get, Kind, Names, Row, clean, direction, load, row, table};
use crate::{figures, link};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::tools::tell;

/// Rows in one save.
pub const MOST: usize = 100;
/// Every table that hangs on an organization, children first.
const OF_ORG: &[&str] = &[
    "links", "allocations", "services", "share_entries", "vouchers", "bank_txs", "card_payments", "approvals", "reported", "decisions", "corrections", "log",
    "batches", "members", "projects", "months",
];

/// The named columns as they are stored.
pub fn fields(name: &str, values: &Value) -> Out<Row> {
    let t = table(name)?;
    let mut out = Row::new();
    for (k, v) in values.as_object().into_iter().flatten() {
        let field = t.field(k).ok_or_else(|| tell(format!("`{name}` has no `{k}`. Its columns: {}", t.fields.iter().map(|f| f.name).collect::<Vec<_>>().join(", "))))?;
        out.insert(k.clone(), clean(field, v)?);
    }
    Ok(out)
}

/// The project of that id or name. A name that is new becomes a project.
pub fn project(ch: &mut Change, v: &Value, batch: Option<i64>) -> Out<i64> {
    if let Some(id) = v.as_i64() {
        return Ok(rows::own(ch.c, "projects", ch.org, id)?.i("id"));
    }
    let name = v.as_str().unwrap_or_default();
    match db::one(ch.c, "SELECT id FROM projects WHERE org = ?1 AND name = ?2", (ch.org, name), |r| r.get(0))? {
        Some(id) => Ok(id),
        None => ch.add("projects", row(json!({ "name": name, "batch": batch }))),
    }
}

fn member(c: &Connection, org: i64, v: &Value) -> Out<i64> {
    let text = v.as_str().unwrap_or_default();
    let by_no = db::one(c, "SELECT id FROM members WHERE org = ?1 AND no = ?2", (org, text), |r| r.get(0))?;
    // The screen sends the id, a person or an assistant the number.
    let by_id = || db::one(c, "SELECT id FROM members WHERE org = ?1 AND id = ?2", (org, text.parse::<i64>().unwrap_or(0)), |r| r.get(0));
    match by_no {
        Some(id) => Ok(id),
        None => by_id()?.ok_or_else(|| user("error.gone")),
    }
}

/// The direction a voucher gets from its accounts, unless it is given or a person chose another one before.
pub fn side(was: Option<&Row>, patch: &Row) -> Option<&'static str> {
    let of = |k: &str| patch.get(k).and_then(Value::as_str).unwrap_or_else(|| was.map_or("", |w| w.s(k)));
    let follows = was.is_none_or(|w| w.s("dir") == direction(w.s("debit"), w.s("credit")));
    (follows && !patch.contains_key("dir")).then(|| direction(of("debit"), of("credit")))
}

/// Finds members and projects, and settles what follows from other columns.
fn settle(ch: &mut Change, name: &str, was: Option<&Row>, patch: &mut Row, raw: &Value) -> Out<()> {
    if let Some(v) = patch.get("member").cloned() {
        let id = match raw["member"].as_i64() {
            Some(id) => rows::own(ch.c, "members", ch.org, id)?.i("id"),
            None => member(ch.c, ch.org, &v)?,
        };
        patch.insert("member".into(), json!(id));
    }
    if let Some(v) = patch.get("project").cloned() {
        patch.insert("project".into(), json!(project(ch, &v, None)?));
    }
    let of = |patch: &Row, k: &str| patch.get(k).or_else(|| was.and_then(|w| w.get(k))).cloned().unwrap_or(Value::Null);
    match name {
        "share_entries" => {
            let date = of(patch, "date");
            let month = match date.as_str().filter(|d| !d.is_empty()) {
                Some(d) => json!(read::month_of(d)),
                None => Some(of(patch, "month")).filter(|m| !m.is_null()).unwrap_or(json!(ch.month)),
            };
            patch.insert("month".into(), month);
        }
        "allocations" if was.is_none() => {
            patch.entry("month").or_insert(json!(ch.month));
            if patch.get("amount") == Some(&json!(0)) {
                return Err(user("error.bad_amount"));
            }
        }
        "vouchers" => {
            if let Some(dir) = side(was, patch) {
                patch.insert("dir".into(), json!(dir));
            }
        }
        "card_payments" if of(patch, "amount") == 0 && of(patch, "cancelled").as_i64().unwrap_or(0) == 0 => return Err(user("error.bad_amount")),
        "reported" => {
            if was.is_none() {
                patch.insert("month".into(), json!(ch.month));
            }
            let id = of(patch, "figure");
            if !figures::exists(ch.c, ch.org, id.as_str().unwrap_or_default())? {
                return Err(tell("`figure` must be an id of month_figures"));
            }
        }
        _ => {}
    }
    Ok(())
}

/// A number or a name that only one row of the organization may have.
fn only_one(ch: &Change, name: &str, id: i64, patch: &Row) -> Out<()> {
    let field = match name {
        "members" | "approvals" => "no",
        "projects" => "name",
        _ => return Ok(()),
    };
    let Some(v) = patch.get(field).and_then(Value::as_str) else { return Ok(()) };
    if db::count(ch.c, &format!("SELECT count(*) FROM {name} WHERE org = ?1 AND {field} = ?2 AND id <> ?3"), (ch.org, v, id))? > 0 {
        return Err(user("error.duplicate"));
    }
    Ok(())
}

/// Corrects one row, and lets go of pairs whose amount or side is no longer what was paired.
pub fn correct(ch: &mut Change, name: &str, was: &Row, patch: Row, reason: &str) -> Out<()> {
    ch.may(name, was)?;
    let mut after = was.clone();
    after.extend(patch.clone());
    ch.may(name, &after)?;
    if ["amount", "dir", "kind", "member"].iter().any(|k| was.get(*k) != after.get(*k)) {
        link::let_go(ch, name, was, false)?;
    }
    ch.correct(name, was, patch, reason)?;
    Ok(())
}

/// `{ conflict }` when a row is no longer what the person saw: nothing is saved then.
pub fn save(mut ch: Change, a: &Value) -> Rpc {
    let name = s(a, "table");
    let t = table(&name)?;
    let list = a["rows"].as_array().filter(|r| !r.is_empty()).ok_or_else(|| user("error.nothing"))?;
    if list.len() > MOST {
        return Err(tell(format!("At most {MOST} rows at a time. Nothing was saved.")));
    }
    let reason = s(a, "reason");
    if reason.chars().count() > 500 {
        return Err(user("error.too_long"));
    }
    let over = a["over"] == true;
    let mut found: Vec<Option<Row>> = vec![];
    for r in list {
        let was = if name == "months" {
            load(ch.c, "months", "WHERE org = ?1 AND month = ?2", (ch.org, &ch.month))?.pop()
        } else {
            match r["id"].as_i64() {
                None => None,
                Some(id) => match rows::own(ch.c, &name, if name == "orgs" { id } else { ch.org }, id) {
                    Ok(r) => Some(r),
                    Err(_) => return Ok(json!({ "conflict": { "now": null, "yours": r["values"] } })),
                },
            }
        };
        let rev = was.as_ref().map_or(0, |w| w.i("rev"));
        if !over && r["rev"].as_i64().is_some_and(|v| v != rev) {
            let now = match &was {
                Some(w) => rows::dress(ch.c, &Names::load(ch.c, ch.org)?, &name, w, None)?,
                None => Value::Null,
            };
            return Ok(json!({ "conflict": { "now": now, "yours": r["values"] } }));
        }
        found.push(was);
    }
    let (mut ids, mut added) = (vec![], 0);
    for (r, was) in list.iter().zip(found) {
        let mut patch = fields(&name, &r["values"])?;
        if patch.is_empty() {
            return Err(user("error.nothing"));
        }
        settle(&mut ch, &name, was.as_ref(), &mut patch, &r["values"])?;
        only_one(&ch, &name, was.as_ref().map_or(0, |w| w.i("id")), &patch)?;
        if let Some(was) = was {
            if name == "orgs" {
                ch.org = was.i("id");
            }
            ids.push(was.i("id"));
            correct(&mut ch, &name, &was, patch, &reason)?;
            continue;
        }
        if name == "months" {
            ch.open(&ch.month.clone())?;
            patch.insert("month".into(), json!(ch.month));
        }
        if let Some(f) = t.fields.iter().find(|f| f.need.is_some() && !patch.contains_key(f.name)) {
            return Err(user(f.need.unwrap_or_default()));
        }
        ch.may(&name, &Row::from_iter(patch.clone().into_iter().chain([("org".to_string(), json!(ch.org))])))?;
        if name == "months" {
            ch.log(&ch.month, "balance", "correct", json!({ "what": ch.month, "field": "book_balance", "was": "", "now": patch["book_balance"].to_string() }))?;
        } else if name != "orgs" {
            added += 1;
        }
        ids.push(ch.add(&name, patch)?);
    }
    if added > 0 {
        ch.log(&ch.month, "", "add", json!({ "table": name, "n": added }))?;
    }
    // Taking back a new organization would take what was put into it since.
    let keep = name != "orgs" || list.iter().all(|r| !r["id"].is_null());
    if name == "orgs" {
        ch.org = ids[0];
    }
    Ok(json!({ "undo": ch.done(keep)?, "ids": ids }))
}

// ---------- decisions and signatures ----------
pub fn decide(mut ch: Change, a: &Value) -> Rpc {
    let state = s(a, "state");
    let (text, person) = (s(a, "text"), s(a, "person"));
    if !["waiting", "reason", "open"].contains(&state.as_str()) {
        return Err(tell("`state` must be waiting, reason or open"));
    }
    if text.chars().count() > 2000 || person.chars().count() > 60 {
        return Err(user("error.too_long"));
    }
    if state == "reason" && text.is_empty() {
        return Err(user("error.need_reason"));
    }
    let keys: Vec<&str> = a["keys"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if keys.is_empty() {
        return Err(user("error.nothing"));
    }
    ch.open(&ch.month.clone())?;
    let m = Month::load(ch.c, ch.org, &ch.month)?;
    for key in keys {
        let issue = m.issues.iter().find(|i| i.key == key).ok_or_else(|| user("error.gone"))?;
        let was = load(ch.c, "decisions", "WHERE org = ?1 AND month = ?2 AND key = ?3", (ch.org, &ch.month, key))?.pop();
        if state == "open" {
            if let Some(was) = was {
                ch.remove("decisions", &was)?;
            }
        } else {
            let r = row(json!({ "state": state, "text": text, "person": person, "value": issue.seen, "at": plugin_kit::now_ms() }));
            match was {
                Some(was) => ch.set("decisions", &was, r)?,
                None => {
                    let mut r = r;
                    r.insert("month".into(), json!(ch.month));
                    r.insert("key".into(), json!(key));
                    ch.add("decisions", r)?;
                }
            }
        }
        ch.log(&ch.month, key, &state, json!({ "text": text, "person": person }))?;
    }
    Ok(json!({ "undo": ch.done(true)? }))
}

pub fn ids(a: &Value) -> Out<Vec<i64>> {
    let mut ids: Vec<i64> = a["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() { Err(user("error.nothing")) } else { Ok(ids) }
}

pub fn sign(mut ch: Change, a: &Value) -> Rpc {
    let field = match a["to"].as_str() {
        Some("signed") => "signed",
        Some("cancelled") => "cancelled",
        _ => return Err(tell("`to` must be signed or cancelled")),
    };
    let mut month = ch.month.clone();
    for id in ids(a)? {
        let r = rows::own(ch.c, "services", ch.org, id)?;
        ch.may("services", &r)?;
        month = read::month_of(r.s("date"));
        if r.b(field) || r.b("cancelled") {
            return Err(user("error.gone"));
        }
        ch.set("services", &r, row(json!({ field: true })))?;
        let (was, now) = if field == "signed" { ("unsigned", "signed") } else { ("", "cancelled") };
        ch.note("services", id, field, was, now, "")?;
        ch.log(&month, &rows::key_of("services", &r), field, json!({ "user_no": r["user_no"] }))?;
    }
    let (c, org) = (ch.c, ch.org);
    let undo = ch.done(true)?;
    let m = Month::load(c, org, &month)?;
    Ok(json!({ "undo": undo, "needed": m.needed, "signed": m.signed }))
}

// ---------- deleting ----------
/// Only what a person sees as a row can be deleted.
fn may_delete(name: &str) -> Out<()> {
    match name {
        "orgs" | "months" => Err(tell("Rows of this table cannot be deleted here.")),
        _ => table(name).map(|_| ()),
    }
}

/// Why a row cannot go: others hang on it.
fn used(c: &Connection, name: &str, r: &Row) -> Out<bool> {
    let id = r.i("id");
    let n = match name {
        "members" => db::count(c, "SELECT count(*) FROM share_entries WHERE member = ?1", [id])?,
        "projects" => {
            let figures = (r.i("org"), format!("spent.{id}"), format!("left.{id}"));
            db::count(c, "SELECT (SELECT count(*) FROM allocations WHERE project = ?1) + (SELECT count(*) FROM services WHERE project = ?1)", [id])?
                + db::count(c, "SELECT count(*) FROM reported WHERE org = ?1 AND figure IN (?2, ?3)", figures)?
        }
        _ => 0,
    };
    Ok(n > 0)
}

pub fn delete_check(c: &Connection, org: i64, a: &Value) -> Rpc {
    let name = s(a, "table");
    may_delete(&name)?;
    let (ids, mut links, mut stuck) = (ids(a)?, 0, false);
    let names = Names::load(c, org)?;
    for id in &ids {
        let r = rows::own(c, &name, org, *id)?;
        links += rows::links_of(c, &names, &name, *id)?.len();
        stuck |= used(c, &name, &r)?;
    }
    Ok(json!({ "rows": ids.len(), "links": links, "used": stuck.then_some(name) }))
}

pub fn delete(mut ch: Change, a: &Value) -> Rpc {
    let name = s(a, "table");
    may_delete(&name)?;
    let ids = ids(a)?;
    if ids.len() > MOST {
        return Err(tell(format!("At most {MOST} rows at a time. Nothing was deleted.")));
    }
    for id in &ids {
        drop_row(&mut ch, &name, *id)?;
    }
    ch.log(&ch.month, "", "delete", json!({ "table": name, "n": ids.len() }))?;
    // An undo still holds rows as they were. What is deleted for good is not kept there either.
    ch.c.execute("DELETE FROM undos", [])?;
    ch.done(false)?;
    Ok(json!({ "removed": ids.len() }))
}

/// Takes one row out with its pairs.
pub fn drop_row(ch: &mut Change, name: &str, id: i64) -> Out<()> {
    let r = rows::own(ch.c, name, ch.org, id)?;
    ch.may(name, &r)?;
    if used(ch.c, name, &r)? {
        return Err(user("error.used"));
    }
    link::let_go(ch, name, &r, true)?;
    ch.remove(name, &r)
}

/// The organization with everything in it, its history too.
pub fn delete_org(c: &Connection, org: i64) -> Out<()> {
    for t in OF_ORG {
        c.execute(&format!("DELETE FROM {t} WHERE org = ?1"), [org])?;
    }
    c.execute("DELETE FROM answers WHERE key LIKE ?1", [format!("{org}/%")])?;
    c.execute("DELETE FROM undos", [])?;
    if c.execute("DELETE FROM orgs WHERE id = ?1", [org])? == 0 {
        return Err(user("error.gone"));
    }
    db::bump(c)?;
    Ok(())
}

/// Columns whose change a person approves on a card: they move a figure, a pair or the month a row counts in.
pub fn weighs(name: &str, field: &str) -> bool {
    let kind = table(name).ok().and_then(|t| t.field(field)).map(|f| f.kind);
    let moves: &[&str] = match name {
        "members" => &["joined"],
        "share_entries" => &["kind", "member", "date", "month"],
        "bank_txs" => &["dir", "date", "mark"],
        "vouchers" => &["dir", "date"],
        "card_payments" => &["code", "date"],
        "projects" => &["needs_sign"],
        "allocations" => &["code", "project", "month"],
        "services" => &["user_no", "project", "date", "signed", "cancelled"],
        _ => &[],
    };
    matches!(kind, Some(Kind::Won(_) | Kind::WonOrNone(_) | Kind::Number | Kind::Minutes)) || moves.contains(&field)
}
