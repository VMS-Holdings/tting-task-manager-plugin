//! Customers, the items a person sells, and taxes.
use crate::app::{Cx, now};
use crate::calc::{self, problem};
use crate::db::{all, count, one};
use crate::docs::{self, Row, label};
use crate::fmt::decimals;
use crate::rpc::{Out, Rpc, s, user};
use crate::save::{changed, conflict, ids, keep_change, long, stop, stops};
use crate::{notes, pays, settings};
use rusqlite::{Row as Record, params};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const MONTHS: u32 = 6;

fn list_of(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|_| json!([]))
}

// ---------- contacts ----------
const CONTACT: &str = "SELECT id, name, company, emails, phone, billing, shipping, terms, currency, note, hidden, sample, rev FROM contacts";

fn read_contact(r: &Record) -> rusqlite::Result<Value> {
    let t = |i| r.get::<_, String>(i);
    Ok(json!({
        "id": r.get::<_, i64>(0)?, "name": t(1)?, "company": t(2)?, "emails": list_of(&t(3)?), "phone": t(4)?, "billing": t(5)?, "shipping": t(6)?, "terms": t(7)?,
        "currency": t(8)?, "note": t(9)?, "hidden": r.get::<_, bool>(10)?, "sample": r.get::<_, bool>(11)?, "rev": r.get::<_, i64>(12)?,
    }))
}

pub fn contact(x: &Cx, id: i64) -> Out<Option<Value>> {
    Ok(one(x.c, &format!("{CONTACT} WHERE id = ?1"), [id], read_contact)?)
}

/// What a contact still owes, in each currency, and how many documents they have.
fn owed(mut contact: Value, rows: &[Row], day: &str) -> Value {
    let of: Vec<&Row> = rows.iter().filter(|r| r.contact_id == contact["id"].as_i64()).collect();
    let mut sums: BTreeMap<&str, i128> = BTreeMap::new();
    for r in of.iter().filter(|r| r.unpaid(day)) {
        *sums.entry(&r.currency).or_default() += r.left(day);
    }
    contact["unpaid"] = sums.iter().map(|(c, n)| json!({ "currency": c, "amount": calc::text(*n, decimals(c)) })).collect();
    contact["docs"] = json!(of.len());
    contact
}

pub fn contacts(x: &Cx) -> Out<Vec<Value>> {
    let rows = docs::rows(x, "true", [])?;
    let mut by: BTreeMap<Option<i64>, Vec<Row>> = BTreeMap::new();
    for r in rows {
        by.entry(r.contact_id).or_default().push(r);
    }
    let found = all(x.c, &format!("{CONTACT} ORDER BY id"), [], read_contact)?;
    Ok(found.into_iter().map(|c| owed(c.clone(), by.get(&c["id"].as_i64()).map_or(&[], Vec::as_slice), &x.today)).collect())
}

/// One contact with the last six months, every document, payment and note.
pub fn contact_page(x: &Cx, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or(0);
    let found = contact(x, id)?.ok_or_else(|| user("error.contact_gone"))?;
    let day = x.today.as_str();
    let mut rows = docs::rows(x, "d.contact_id = ?1", [id])?;
    rows.sort_by(|a, b| (&b.date, b.id).cmp(&(&a.date, a.id)));
    let mut out = owed(found, &rows, day);
    let billed: Vec<&Row> = rows.iter().filter(|r| r.billed()).collect();
    let base = settings::currency(x)?;
    let asked = s(args, "currency");
    let uses = |c: &str| billed.iter().any(|r| r.currency == c);
    let own = s(&out, "currency");
    let mut currencies: Vec<&str> = billed.iter().map(|r| r.currency.as_str()).collect();
    currencies.sort_unstable();
    currencies.dedup();
    let currency = if !own.is_empty() && asked.is_empty() && uses(&own) {
        own
    } else {
        [asked, base.clone()].into_iter().find(|c| uses(c)).or_else(|| billed.first().map(|r| r.currency.clone())).unwrap_or(base)
    };
    let first = calc::date(&format!("{}-01", &day[..7]));
    let months: Vec<Value> = (0..MONTHS)
        .rev()
        .filter_map(|back| first?.checked_sub_months(chrono::Months::new(back)))
        .map(|d| {
            let month = d.to_string()[..7].to_string();
            let of = || billed.iter().filter(|r| r.currency == currency);
            let invoiced: i128 = of().filter(|r| r.date.starts_with(&month)).map(|r| r.total).sum();
            let received: i128 = of().flat_map(|r| &r.pays).filter(|p| p.0.starts_with(&month) && p.0.as_str() <= day).map(|p| p.1).sum();
            json!({ "month": month, "invoiced": calc::text(invoiced, decimals(&currency)), "received": calc::text(received, decimals(&currency)) })
        })
        .collect();
    let of = |kind: &str| rows.iter().filter(|r| r.kind == kind).map(|r| r.json(day)).collect::<Vec<_>>();
    out["months"] = json!(months);
    out["months_currencies"] = json!(currencies);
    out["months_currency"] = json!(currency);
    out["quotes"] = json!(of("quote"));
    out["invoices"] = json!(of("invoice"));
    out["payments"] = json!(pays::rows(x, "d.contact_id = ?1", [id])?);
    out["history"] = notes::history(x, &json!({ "contact_id": id }))?["rows"].take();
    Ok(out)
}

pub fn is_email(text: &str) -> bool {
    let Some((name, host)) = text.split_once('@') else { return false };
    let odd = |c: char| c.is_whitespace() || c.is_control() || ",;<>\"()".contains(c);
    !name.is_empty() && host.contains('.') && !host.starts_with('.') && !host.ends_with('.') && !host.contains('@') && !text.contains(odd) && !long(text, 254)
}

const CONTACT_FIELDS: [&str; 10] = ["name", "company", "emails", "phone", "billing", "shipping", "terms", "currency", "note", "hidden"];

pub fn save_contact(x: &Cx, args: &Value) -> Rpc {
    let asked = &args["contact"];
    let id = asked["id"].as_i64();
    let old = match id {
        Some(id) => contact(x, id)?,
        None => None,
    };
    if id.is_some()
        && let Some(mut refusal) = conflict(x, "contact", asked, old.as_ref(), args["force"] == true, &CONTACT_FIELDS)?
    {
        if let Some(now) = old {
            refusal["conflict"]["current"] = owed(now, &docs::rows(x, "d.contact_id = ?1", [id])?, &x.today);
        }
        return Ok(refusal);
    }
    let t = |k: &str| s(asked, k);
    let mut bad = vec![];
    if t("name").is_empty() && t("company").is_empty() {
        bad.push(problem("name", "bad.name", json!({})));
    }
    for (k, most) in [("name", 200), ("company", 200), ("phone", 60), ("billing", 1000), ("shipping", 1000), ("note", 2000)] {
        if long(&t(k), most) {
            bad.push(problem(k, "bad.too_long", json!({})));
        }
    }
    let emails: Vec<String> = asked["emails"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|e| e.trim().to_string()).filter(|e| !e.is_empty()).collect();
    if let Some(i) = emails.iter().position(|e| !is_email(e)) {
        bad.push(problem(format!("emails.{i}"), "bad.email", json!({})));
    }
    if emails.len() > 20 {
        bad.push(problem("emails", "bad.range", json!({})));
    }
    let (terms, currency) = (t("terms"), t("currency").to_uppercase());
    if !terms.is_empty() && !calc::TERMS.contains(&terms.as_str()) {
        bad.push(problem("terms", "bad.range", json!({})));
    }
    if !currency.is_empty() && !settings::is_currency(&currency) {
        bad.push(problem("currency", "bad.currency", json!({})));
    }
    if !bad.is_empty() {
        return Ok(stops(bad));
    }
    let hidden = asked["hidden"].as_bool().unwrap_or_else(|| old.as_ref().is_some_and(|o| o["hidden"] == true));
    let known = id.is_some();
    let id = match id {
        Some(id) => id,
        None => {
            x.c.execute("INSERT INTO contacts (rev, created, updated) VALUES (0, ?1, ?1)", [now()])?;
            x.c.last_insert_rowid()
        }
    };
    x.c.execute(
        "UPDATE contacts SET name = ?2, company = ?3, emails = ?4, phone = ?5, billing = ?6, shipping = ?7, terms = ?8, currency = ?9, note = ?10, hidden = ?11, rev = rev + 1, updated = ?12 WHERE id = ?1",
        params![id, t("name"), t("company"), json!(emails).to_string(), t("phone"), t("billing"), t("shipping"), terms, currency, t("note"), hidden, now()],
    )?;
    let new = contact(x, id)?.unwrap_or_default();
    if let Some(old) = &old {
        keep_change(x, "contact", id, new["rev"].as_i64().unwrap_or(0), &changed(old, &new, &CONTACT_FIELDS))?;
    }
    notes::log_contact(x, id, if known { "contact_edited" } else { "contact_created" }, json!({}))?;
    let shown = label(&t("name"), &t("company")).to_lowercase();
    let others = all(x.c, "SELECT name, company FROM contacts WHERE id <> ?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    Ok(json!({ "ok": true, "id": id, "same_name": others.iter().any(|(n, c)| label(n, c).to_lowercase() == shown) }))
}

pub fn delete_contacts(x: &Cx, args: &Value) -> Rpc {
    let (mut done, mut skipped) = (0, vec![]);
    for id in ids(args)? {
        let Some(found) = contact(x, id)? else { continue };
        if count(x.c, "SELECT count(*) FROM docs WHERE contact_id = ?1", [id])? > 0 {
            skipped.push(json!({ "id": id, "number": label(&s(&found, "name"), &s(&found, "company")), "key": "skip.has_docs" }));
            continue;
        }
        done += x.c.execute("DELETE FROM contacts WHERE id = ?1", [id])?;
    }
    Ok(json!({ "done": done, "skipped": skipped }))
}

pub fn hide_contacts(x: &Cx, args: &Value) -> Rpc {
    let hidden = args["hidden"] == true;
    let mut done = 0;
    for id in ids(args)? {
        let Some(found) = contact(x, id)? else { continue };
        x.c.execute("UPDATE contacts SET hidden = ?2, rev = rev + 1, updated = ?3 WHERE id = ?1", (id, hidden, now()))?;
        keep_change(x, "contact", id, found["rev"].as_i64().unwrap_or(0) + 1, &["hidden".into()])?;
        notes::log_contact(x, id, if hidden { "hidden" } else { "shown" }, json!({}))?;
        done += 1;
    }
    Ok(json!({ "done": done, "skipped": [] }))
}

// ---------- items ----------
const ITEM: &str = "SELECT id, name, kind, unit, description, rate, tax_id, sample, rev FROM items";
const ITEM_FIELDS: [&str; 6] = ["name", "kind", "unit", "description", "rate", "tax_id"];

fn read_item(r: &Record) -> rusqlite::Result<Value> {
    let t = |i| r.get::<_, String>(i);
    Ok(json!({
        "id": r.get::<_, i64>(0)?, "name": t(1)?, "kind": t(2)?, "unit": t(3)?, "description": t(4)?, "rate": t(5)?, "tax_id": r.get::<_, Option<i64>>(6)?,
        "sample": r.get::<_, bool>(7)?, "rev": r.get::<_, i64>(8)?,
    }))
}

pub fn items(x: &Cx) -> Out<Vec<Value>> {
    Ok(all(x.c, &format!("{ITEM} ORDER BY id"), [], read_item)?)
}

pub fn item(x: &Cx, id: i64) -> Out<Option<Value>> {
    Ok(one(x.c, &format!("{ITEM} WHERE id = ?1"), [id], read_item)?)
}

pub fn save_item(x: &Cx, args: &Value) -> Rpc {
    let asked = &args["item"];
    let id = asked["id"].as_i64();
    let old = match id {
        Some(id) => item(x, id)?,
        None => None,
    };
    if id.is_some()
        && let Some(refusal) = conflict(x, "item", asked, old.as_ref(), args["force"] == true, &ITEM_FIELDS)?
    {
        return Ok(refusal);
    }
    let t = |k: &str| s(asked, k);
    if t("name").is_empty() {
        return Ok(stop("name", "bad.item_name", json!({})));
    }
    if let Some((k, _)) = [("name", 200), ("description", 1000), ("unit", 20)].into_iter().find(|(k, most)| long(&t(k), *most)) {
        return Ok(stop(k, "bad.too_long", json!({})));
    }
    // An item has no currency of its own, so its rate may have the digits of any.
    let rate = match calc::units(&t("rate"), 2) {
        Ok(n) if (0..=calc::RATE_TOP * 100).contains(&n) => calc::short(n, 2),
        Ok(_) => return Ok(stop("rate", "bad.range", json!({}))),
        Err(key) => return Ok(stop("rate", key, json!({ "digits": 2 }))),
    };
    let tax = asked["tax_id"].as_i64();
    if tax.is_some_and(|t| t > 0) && tax_of(x, tax.unwrap_or(0))?.is_none() {
        return Ok(stop("tax_id", "bad.tax", json!({})));
    }
    let id = match id {
        Some(id) => id,
        None => {
            x.c.execute("INSERT INTO items (name, rev, created, updated) VALUES ('', 0, ?1, ?1)", [now()])?;
            x.c.last_insert_rowid()
        }
    };
    let kind = if t("kind") == "goods" { "goods" } else { "service" };
    x.c.execute(
        "UPDATE items SET name = ?2, kind = ?3, unit = ?4, description = ?5, rate = ?6, tax_id = ?7, rev = rev + 1, updated = ?8 WHERE id = ?1",
        (id, t("name"), kind, t("unit"), t("description"), rate, tax, now()),
    )?;
    let new = item(x, id)?.unwrap_or_default();
    if let Some(old) = &old {
        keep_change(x, "item", id, new["rev"].as_i64().unwrap_or(0), &changed(old, &new, &ITEM_FIELDS))?;
    }
    Ok(json!({ "ok": true, "id": id }))
}

pub fn delete_items(x: &Cx, args: &Value) -> Rpc {
    let mut done = 0;
    for id in ids(args)? {
        done += x.c.execute("DELETE FROM items WHERE id = ?1", [id])?;
        x.c.execute("UPDATE lines SET item_id = NULL WHERE item_id = ?1", [id])?;
    }
    Ok(json!({ "done": done }))
}

// ---------- taxes ----------
const TAX_FIELDS: [&str; 3] = ["name", "rate", "parts"];

fn read_tax(r: &Record) -> rusqlite::Result<Value> {
    let t = |i| r.get::<_, String>(i);
    Ok(json!({ "id": r.get::<_, i64>(0)?, "name": t(1)?, "rate": t(2)?, "parts": list_of(&t(3)?), "rev": r.get::<_, i64>(4)? }))
}

/// A group's rate is the sum of its parts as they are now.
pub fn taxes(x: &Cx) -> Out<Vec<Value>> {
    let mut found = all(x.c, "SELECT id, name, rate, parts, rev FROM taxes ORDER BY id", [], read_tax)?;
    let rates: BTreeMap<i64, i128> = found.iter().filter_map(|t| Some((t["id"].as_i64()?, calc::saved(&s(t, "rate"), 3)))).collect();
    for tax in &mut found {
        let sum: Option<i128> = tax["parts"].as_array().filter(|p| !p.is_empty()).map(|p| p.iter().filter_map(|id| rates.get(&id.as_i64()?)).sum());
        if let Some(sum) = sum {
            tax["rate"] = json!(calc::short(sum, 3));
        }
    }
    Ok(found)
}

fn tax_of(x: &Cx, id: i64) -> Out<Option<Value>> {
    Ok(taxes(x)?.into_iter().find(|t| t["id"].as_i64() == Some(id)))
}

/// A tax as a line keeps it: the name and the rates of this moment.
fn snapshot(taxes: &[Value], id: i64) -> Value {
    let find = |id: i64| taxes.iter().find(|t| t["id"].as_i64() == Some(id));
    let Some(tax) = find(id) else { return Value::Null };
    let parts: Vec<Value> = tax["parts"].as_array().into_iter().flatten().filter_map(|p| find(p.as_i64()?)).map(|p| json!({ "name": p["name"], "rate": p["rate"] })).collect();
    json!({ "name": tax["name"], "rate": tax["rate"], "parts": parts })
}

/// Gives each line the tax it names. A line that has one keeps it as it was, also when that tax is gone from the list.
pub fn fill_taxes(x: &Cx, doc: &mut Value) -> Out<()> {
    let taxes = taxes(x)?;
    for line in doc["lines"].as_array_mut().into_iter().flatten() {
        let part = |t: &Value| json!({ "name": s(t, "name"), "rate": calc::short(calc::saved(&s(t, "rate"), 3).clamp(0, 500_000), 3) });
        let tax = match line["tax_id"].as_i64() {
            Some(_) if line["tax"].is_object() => {
                let mut kept = part(&line["tax"]);
                kept["parts"] = line["tax"]["parts"].as_array().into_iter().flatten().take(5).map(part).collect();
                kept
            }
            Some(id) => snapshot(&taxes, id),
            None => Value::Null,
        };
        line["tax"] = tax;
    }
    Ok(())
}

pub fn save_tax(x: &Cx, args: &Value) -> Rpc {
    let asked = &args["tax"];
    let id = asked["id"].as_i64();
    let old = match id {
        Some(id) => tax_of(x, id)?,
        None => None,
    };
    if id.is_some()
        && let Some(refusal) = conflict(x, "tax", asked, old.as_ref(), args["force"] == true, &TAX_FIELDS)?
    {
        return Ok(refusal);
    }
    let name = s(asked, "name");
    if name.is_empty() {
        return Ok(stop("name", "bad.tax_name", json!({})));
    }
    if long(&name, 60) {
        return Ok(stop("name", "bad.too_long", json!({})));
    }
    let known = taxes(x)?;
    let mut parts: Vec<i64> = asked["parts"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    parts.dedup();
    let whole = |id: &i64| known.iter().any(|t| t["id"].as_i64() == Some(*id) && t["parts"].as_array().is_some_and(Vec::is_empty));
    if !parts.is_empty() && (!(2..=5).contains(&parts.len()) || !parts.iter().all(whole) || id.is_some_and(|id| parts.contains(&id))) {
        return Ok(stop("parts", "bad.tax_parts", json!({})));
    }
    let rate = match calc::units(&s(asked, "rate"), 3) {
        _ if !parts.is_empty() => String::new(),
        Ok(n) if (0..=100_000).contains(&n) => calc::short(n, 3),
        _ => return Ok(stop("rate", "bad.tax_rate", json!({}))),
    };
    let parts = json!(parts).to_string();
    let id = match id {
        Some(id) => {
            x.c.execute("UPDATE taxes SET name = ?2, rate = ?3, parts = ?4, rev = rev + 1 WHERE id = ?1", (id, name, rate, parts))?;
            if let (Some(old), Some(new)) = (&old, tax_of(x, id)?) {
                keep_change(x, "tax", id, new["rev"].as_i64().unwrap_or(0), &changed(old, &new, &TAX_FIELDS))?;
            }
            id
        }
        None => {
            x.c.execute("INSERT INTO taxes (name, rate, parts, created) VALUES (?1, ?2, ?3, ?4)", (name, rate, parts, now()))?;
            x.c.last_insert_rowid()
        }
    };
    Ok(json!({ "ok": true, "id": id }))
}

/// A group that loses a part goes too: it could not be used on a new line. Lines keep the tax they were saved with.
pub fn delete_tax(x: &Cx, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or(0);
    let holds = |t: &Value| t["parts"].as_array().is_some_and(|p| p.contains(&json!(id)));
    let gone: Vec<i64> = taxes(x)?.iter().filter(|t| t["id"].as_i64() == Some(id) || holds(t)).filter_map(|t| t["id"].as_i64()).collect();
    for id in &gone {
        x.c.execute("DELETE FROM taxes WHERE id = ?1", [id])?;
        x.c.execute("UPDATE items SET tax_id = NULL WHERE tax_id = ?1", [id])?;
    }
    Ok(json!({ "done": gone.len() }))
}
