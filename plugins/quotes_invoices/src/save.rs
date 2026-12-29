//! What changes a document: saving a form, its status, voiding, giving up on the rest of the money, deleting, and one step back.
use crate::app::{Cx, now, token};
use crate::calc::{self, problem};
use crate::db::{count, one};
use crate::docs::{self, Row};
use crate::fmt::decimals;
use crate::rpc::{Out, Rpc, s, user};
use crate::{notes, people, settings};
use rusqlite::params;
use serde_json::{Value, json};

const MOST: usize = 200;
const REASON: usize = 200;
/// How long an undo and the names of changed fields are kept.
const KEEP: i64 = 30 * 24 * 60 * 60 * 1000;

pub fn stop(field: &str, key: &str, vars: Value) -> Value {
    json!({ "ok": false, "problems": [problem(field, key, vars)] })
}

pub fn stops(problems: Vec<Value>) -> Value {
    json!({ "ok": false, "problems": problems })
}

pub fn long(text: &str, most: usize) -> bool {
    text.chars().count() > most
}

pub fn ids(args: &Value) -> Out<Vec<i64>> {
    let mut out: Vec<i64> = vec![];
    for id in args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64) {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    if out.len() > MOST { Err(user("error.too_many")) } else { Ok(out) }
}

// ---------- two people, or two windows, on the same thing ----------
/// The fields of `keys` that differ.
pub fn changed(old: &Value, new: &Value, keys: &[&str]) -> Vec<String> {
    keys.iter().filter(|k| old[**k] != new[**k]).map(|k| k.to_string()).collect()
}

/// Remembers which fields the version `rev` of a thing changed.
pub fn keep_change(x: &Cx, what: &str, id: i64, rev: i64, fields: &[String]) -> Out<()> {
    x.c.execute("INSERT OR REPLACE INTO undo (token, data, at) VALUES (?1, ?2, ?3)", (format!("change:{what}:{id}:{rev}"), json!(fields).to_string(), now()))?;
    Ok(())
}

/// The refusal when `mine` was opened before the thing changed: None when it was not. Without a `rev` nothing is compared.
pub fn conflict(x: &Cx, what: &str, mine: &Value, current: Option<&Value>, force: bool, keys: &[&str]) -> Out<Option<Value>> {
    let Some(current) = current else {
        return Ok(Some(json!({ "ok": false, "conflict": { "gone": true, "fields": [], "current": null } })));
    };
    let (Some(from), Some(to)) = (mine["rev"].as_i64(), current["rev"].as_i64()) else { return Ok(None) };
    if from == to || force {
        return Ok(None);
    }
    let mut fields: Vec<String> = vec![];
    for rev in from + 1..=to.min(from + 100) {
        let key = format!("change:{what}:{}:{rev}", current["id"].as_i64().unwrap_or(0));
        let data: Option<String> = one(x.c, "SELECT data FROM undo WHERE token = ?1", [key], |r| r.get(0))?;
        let Some(names) = data.and_then(|d| serde_json::from_str::<Vec<String>>(&d).ok()) else {
            fields = changed(current, mine, keys);
            break;
        };
        fields.extend(names);
    }
    fields.sort();
    fields.dedup();
    Ok(Some(json!({ "ok": false, "conflict": { "gone": false, "fields": fields, "current": current } })))
}

// ---------- saving a form ----------
const FIELDS: [&str; 18] = [
    "number", "ref", "date", "due", "terms", "contact_id", "currency", "inclusive", "disc", "disc_kind", "disc_after_tax", "round_to", "shipping", "adjust_name", "adjust", "note",
    "conditions", "lines",
];

fn nothing_in(line: &Value) -> bool {
    let zero = |k: &str| calc::units(&s(line, k), 3) == Ok(0);
    let plain_qty = calc::units(&s(line, "qty"), 3).is_ok_and(|n| n == 0 || n == 1000);
    let blank = s(line, "name").is_empty() && s(line, "description").is_empty();
    blank && (line["kind"] == "header" || (zero("rate") && zero("disc") && plain_qty))
}

fn tidy(line: &mut Value, digits: u32, amount: i128) {
    let header = line["kind"] == "header";
    let number = |k: &str, d: u32| calc::short(calc::saved(&s(line, k), d), d);
    let amt = s(line, "disc_kind") == "amt";
    let (qty, rate, disc) = (number("qty", 3), number("rate", digits), number("disc", if amt { digits } else { 2 }));
    let out = json!({
        "kind": if header { "header" } else { "item" }, "item_id": line["item_id"].as_i64(), "name": s(line, "name"), "description": s(line, "description"), "qty": qty,
        "unit": s(line, "unit"), "rate": rate, "disc": disc, "disc_kind": if amt { "amt" } else { "pct" }, "tax_id": line["tax_id"].as_i64(),
        "tax": if header { Value::Null } else { line["tax"].take() }, "amount": calc::text(amount, digits),
    });
    *line = out;
}

/// The form as it will be kept, its total, and what stops it.
fn clean(x: &Cx, mut doc: Value) -> Out<(Value, i128, Vec<Value>)> {
    people::fill_taxes(x, &mut doc)?;
    let currency = s(&doc, "currency").to_uppercase();
    let digits = decimals(&currency);
    let totals = calc::totals(&doc, digits);
    let mut bad = vec![];
    let mut no = |field: String, key: &str, vars: Value| bad.push(problem(field, key, vars));

    if doc["contact_id"].as_i64().map(|id| people::contact(x, id)).transpose()?.flatten().is_none() {
        no("contact".into(), "bad.contact", json!({}));
    }
    match s(&doc, "number") {
        n if n.is_empty() => no("number".into(), "bad.number_empty", json!({})),
        n if long(&n, 40) => no("number".into(), "bad.number_long", json!({})),
        _ => {}
    }
    if currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_uppercase()) {
        no("currency".into(), "bad.currency", json!({}));
    }
    let (date, mut due, terms) = (s(&doc, "date"), s(&doc, "due"), s(&doc, "terms"));
    let invoice = doc["kind"] == "invoice";
    if due.is_empty() && invoice {
        due = calc::due(&date, &terms).unwrap_or_else(|| date.clone());
    }
    if calc::date(&date).is_none() {
        no("date".into(), "bad.date", json!({}));
    } else if !due.is_empty() && calc::date(&due).is_none() {
        no("due".into(), "bad.date", json!({}));
    } else if !due.is_empty() && due < date {
        no("due".into(), "bad.due_before", json!({}));
    }
    for (k, most) in [("ref", 60), ("adjust_name", 60), ("note", 2000), ("conditions", 2000)] {
        if long(&s(&doc, k), most) {
            no(k.into(), "bad.too_long", json!({}));
        }
    }
    let lines = doc["lines"].take();
    let lines = lines.as_array().cloned().unwrap_or_default();
    let mut kept = vec![];
    for (i, mut line) in lines.into_iter().enumerate() {
        if nothing_in(&line) {
            continue;
        }
        if s(&line, "name").is_empty() && s(&line, "description").is_empty() {
            no(format!("lines.{i}.name"), "bad.line_name", json!({ "n": i + 1 }));
        }
        for (k, most) in [("name", 200), ("description", 1000), ("unit", 20)] {
            if long(&s(&line, k), most) {
                no(format!("lines.{i}.{k}"), "bad.too_long", json!({}));
            }
        }
        tidy(&mut line, digits, totals.lines[i]);
        kept.push(line);
    }
    if !kept.iter().any(|l| l["kind"] == "item") {
        no("lines".into(), "bad.no_lines", json!({}));
    }
    if kept.len() > calc::LINES {
        no("lines".into(), "bad.too_many_lines", json!({}));
    }
    bad.extend(totals.problems);
    let amt = s(&doc, "disc_kind") == "amt";
    let number = |k: &str, d: u32| calc::short(calc::saved(&s(&doc, k), d), d);
    let round = doc["round_to"].as_i64().filter(|n| [0, 1, 10, 100, 1000].contains(n)).unwrap_or(0);
    let terms = if !invoice {
        ""
    } else {
        calc::TERMS.into_iter().find(|t| *t == terms && (*t == "custom" || calc::due(&date, t).as_deref() == Some(&due))).unwrap_or("custom")
    };
    let out = json!({
        "kind": doc["kind"], "number": s(&doc, "number"), "ref": s(&doc, "ref"), "date": date, "due": due, "terms": terms, "contact_id": doc["contact_id"], "currency": currency,
        "inclusive": doc["inclusive"] == true, "disc": number("disc", if amt { digits } else { 2 }), "disc_kind": if amt { "amt" } else { "pct" },
        "disc_after_tax": doc["disc_after_tax"] == true, "round_to": round, "shipping": number("shipping", digits), "adjust_name": s(&doc, "adjust_name"),
        "adjust": number("adjust", digits), "note": s(&doc, "note"), "conditions": s(&doc, "conditions"), "lines": kept,
    });
    Ok((out, totals.total, bad))
}

fn number_taken(x: &Cx, kind: &str, number: &str, but: Option<i64>) -> Out<bool> {
    Ok(count(x.c, "SELECT count(*) FROM docs WHERE kind = ?1 AND number = ?2 AND id IS NOT ?3", (kind, number, but))? > 0)
}

/// What the money already written down does not allow.
fn against_money(old: &Row, doc: &Value, total: i128) -> Option<Value> {
    let currency = s(doc, "currency");
    let vars = |n: i128| json!({ "n": old.money(n), "currency": old.currency });
    if currency != old.currency && (!old.pays.is_empty() || old.writeoff > 0) {
        return Some(problem("currency", "bad.currency_paid", json!({})));
    }
    if old.writeoff > 0 && total != old.total {
        return Some(problem("total", "bad.written_off", json!({})));
    }
    (total < old.promised() + old.writeoff).then(|| problem("total", "bad.below_paid", vars(old.promised() + old.writeoff)))
}

pub fn save(x: &Cx, args: &Value) -> Rpc {
    let mut asked = args["doc"].clone();
    if args["as_new"] == true {
        asked["id"] = Value::Null;
    }
    let id = asked["id"].as_i64();
    let old = match id {
        Some(id) => docs::form(x, id)?,
        None => None,
    };
    if id.is_some() {
        if let Some(refusal) = conflict(x, "doc", &asked, old.as_ref(), args["force"] == true, &FIELDS)? {
            return Ok(refusal);
        }
        asked["kind"] = old.as_ref().map(|o| o["kind"].clone()).unwrap_or_default();
    }
    let kind = if asked["kind"] == "quote" { "quote" } else { "invoice" };
    asked["kind"] = json!(kind);
    if old.as_ref().is_some_and(|o| o["status"] == "void") {
        return Ok(stop("", "bad.void_edit", json!({})));
    }
    // A quote becomes one invoice, however many windows were opened to do it.
    let quote = match (id, asked["quote_id"].as_i64()) {
        (None, Some(q)) if kind == "invoice" => docs::row(x, q)?.filter(|q| q.kind == "quote"),
        _ => None,
    };
    if let Some(q) = quote.as_ref().filter(|q| q.status == "invoiced")
        && let Some(made) = one(x.c, "SELECT id FROM docs WHERE quote_id = ?1", [q.id], |r| r.get::<_, i64>(0))?
    {
        return Ok(json!({ "ok": false, "already": made }));
    }
    let auto = id.is_none() && asked["auto_number"] == true;
    let mut renumbered = Value::Null;
    if auto && (s(&asked, "number").is_empty() || number_taken(x, kind, &s(&asked, "number"), None)?) {
        let free = settings::next_number(x, kind)?;
        if !s(&asked, "number").is_empty() {
            renumbered = json!(free);
        }
        asked["number"] = json!(free);
    }
    let files = asked["files"].take();
    let (doc, total, mut bad) = clean(x, asked)?;
    let number = s(&doc, "number");
    if number_taken(x, kind, &number, id)? {
        bad.push(problem("number", "bad.number_taken", json!({})));
    }
    let row = match id {
        Some(id) => docs::row(x, id)?,
        None => None,
    };
    if let Some(row) = &row {
        bad.extend(against_money(row, &doc, total));
    }
    if !bad.is_empty() {
        return Ok(stops(bad));
    }
    let digits = decimals(&s(&doc, "currency"));
    let t = |k: &str| s(&doc, k);
    let id = match id {
        Some(id) => id,
        None => {
            x.c.execute(
                "INSERT INTO docs (kind, number, date, currency, rev, created, updated) VALUES (?1, ?2, ?3, ?4, 0, ?5, ?5)",
                (kind, &number, t("date"), t("currency"), now()),
            )?;
            x.c.last_insert_rowid()
        }
    };
    // A declined quote that was changed is a new offer.
    x.c.execute(
        "UPDATE docs SET number = ?2, ref = ?3, date = ?4, due = ?5, terms = ?6, contact_id = ?7, currency = ?8, inclusive = ?9, disc = ?10, disc_kind = ?11, disc_after_tax = ?12,
         shipping = ?13, adjust_name = ?14, adjust = ?15, round_to = ?16, note = ?17, conditions = ?18, total = ?19, status = CASE status WHEN 'declined' THEN 'draft' ELSE status END,
         quote_id = coalesce(?20, quote_id), rev = rev + 1, updated = ?21 WHERE id = ?1",
        params![
            id, number, t("ref"), t("date"), t("due"), t("terms"), doc["contact_id"].as_i64(), t("currency"), doc["inclusive"] == true, t("disc"), t("disc_kind"),
            doc["disc_after_tax"] == true, t("shipping"), t("adjust_name"), t("adjust"), doc["round_to"].as_i64(), t("note"), t("conditions"), calc::text(total, digits),
            quote.as_ref().map(|q| q.id), now()
        ],
    )?;
    x.c.execute("DELETE FROM lines WHERE doc_id = ?1", [id])?;
    for (pos, line) in doc["lines"].as_array().into_iter().flatten().enumerate() {
        let t = |k: &str| s(line, k);
        let tax = if line["tax"].is_object() { line["tax"].to_string() } else { String::new() };
        x.c.prepare_cached(
            "INSERT INTO lines (doc_id, pos, kind, item_id, name, description, qty, unit, rate, disc, disc_kind, tax_id, tax, amount) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        )?
        .execute(params![
            id, pos as i64, t("kind"), line["item_id"].as_i64(), t("name"), t("description"), t("qty"), t("unit"), t("rate"), t("disc"), t("disc_kind"), line["tax_id"].as_i64(), tax, t("amount")
        ])?;
    }
    notes::attach(x, id, &files)?;
    settings::used_number(x, kind, &number)?;
    freeze(x, id)?;
    match (&old, &quote) {
        (Some(old), _) => {
            let mut fields = changed(old, &doc, &FIELDS);
            if row.as_ref().is_some_and(|r| r.total != total) {
                fields.push("total".into());
                notes::log(x, id, "edited_total", json!({ "total": calc::text(total, digits), "currency": doc["currency"] }))?;
            } else {
                notes::log(x, id, "edited", json!({}))?;
            }
            keep_change(x, "doc", id, old["rev"].as_i64().unwrap_or(0) + 1, &fields)?;
        }
        (None, Some(q)) => {
            x.c.execute("UPDATE docs SET before_status = status, status = 'invoiced', rev = rev + 1, updated = ?2 WHERE id = ?1", (q.id, now()))?;
            keep_change(x, "doc", q.id, q.rev + 1, &["state".into()])?;
            notes::log(x, id, "created_from", json!({ "number": q.number }))?;
            notes::log(x, q.id, "converted", json!({ "number": number }))?;
        }
        _ => notes::log(x, id, "created", json!({}))?,
    }
    let mut out = json!({ "ok": true, "id": id, "number": number });
    if !renumbered.is_null() {
        out["renumbered"] = renumbered;
    }
    Ok(out)
}

/// Fixes what a sent document prints about the person, the customer and the look. A draft shows them as they are now.
fn freeze(x: &Cx, id: i64) -> Out<()> {
    let Some(row) = docs::row(x, id)? else { return Ok(()) };
    let frozen = if row.status == "draft" { String::new() } else { crate::prints::now_printed(x, row.contact_id)?.to_string() };
    x.c.execute("UPDATE docs SET frozen = ?2 WHERE id = ?1", (id, frozen))?;
    Ok(())
}

// ---------- status ----------
pub fn set_status(x: &Cx, row: &Row, to: &str, log: &str) -> Out<()> {
    x.c.execute("UPDATE docs SET status = ?2, void_reason = '', rev = rev + 1, updated = ?3 WHERE id = ?1", (row.id, to, now()))?;
    keep_change(x, "doc", row.id, row.rev + 1, &["state".into()])?;
    freeze(x, row.id)?;
    notes::log(x, row.id, log, json!({}))
}

/// Why a document cannot go `to` that status; None when it can.
fn unfit(row: &Row, to: &str) -> Option<&'static str> {
    let fits = match to {
        "sent" => row.status == "draft",
        "accepted" | "declined" => row.kind == "quote" && row.status == "sent",
        "back" => row.kind == "quote" && ["accepted", "declined"].contains(&row.status.as_str()),
        _ => row.status == "void",
    };
    (!fits).then_some(match to {
        "sent" => "skip.not_draft",
        "accepted" | "declined" => "skip.not_sent",
        "back" => "skip.not_answered",
        _ => "skip.not_void",
    })
}

pub fn mark(x: &Cx, args: &Value) -> Rpc {
    let to = s(args, "to");
    let (status, log) = match to.as_str() {
        "sent" => ("sent", "sent"),
        "accepted" => ("accepted", "accepted"),
        "declined" => ("declined", "declined"),
        "back" => ("sent", "back"),
        "unvoid" => ("draft", "unvoid"),
        _ => return Err(user("error.failed")),
    };
    let (mut skipped, mut before) = (vec![], vec![]);
    for id in ids(args)? {
        let Some(row) = docs::row(x, id)? else {
            skipped.push(json!({ "id": id, "number": "", "key": "skip.gone" }));
            continue;
        };
        if let Some(key) = unfit(&row, &to) {
            skipped.push(json!({ "id": id, "number": row.number, "key": key }));
            continue;
        }
        let kept: (String, String) = x.c.query_row("SELECT frozen, void_reason FROM docs WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        before.push(json!({ "id": id, "status": row.status, "frozen": kept.0, "void_reason": kept.1, "rev": row.rev + 1 }));
        set_status(x, &row, status, log)?;
    }
    let undo = token();
    if !before.is_empty() {
        x.c.execute("INSERT INTO undo (token, data, at) VALUES (?1, ?2, ?3)", (&undo, json!(before).to_string(), now()))?;
    }
    Ok(json!({ "done": before.len(), "skipped": skipped, "undo": if before.is_empty() { "" } else { &undo } }))
}

/// Puts back the status `mark` changed, unless something else happened to the document since.
pub fn undo(x: &Cx, args: &Value) -> Rpc {
    let key = s(args, "undo");
    let data: Option<String> = one(x.c, "SELECT data FROM undo WHERE token = ?1 AND token NOT LIKE 'change:%'", [&key], |r| r.get(0))?;
    let before: Vec<Value> = data.and_then(|d| serde_json::from_str(&d).ok()).ok_or_else(|| user("error.undo_late"))?;
    for old in &before {
        let row = docs::row(x, old["id"].as_i64().unwrap_or(0))?.filter(|r| Some(r.rev) == old["rev"].as_i64()).ok_or_else(|| user("error.undo_late"))?;
        if old["status"] == "draft" && (!row.pays.is_empty() || row.writeoff > 0) {
            return Err(user("error.undo_late"));
        }
        x.c.execute(
            "UPDATE docs SET status = ?2, frozen = ?3, void_reason = ?4, rev = rev + 1, updated = ?5 WHERE id = ?1",
            (row.id, s(old, "status"), s(old, "frozen"), s(old, "void_reason"), now()),
        )?;
        keep_change(x, "doc", row.id, row.rev + 1, &["state".into()])?;
        notes::log(x, row.id, "undone", json!({}))?;
    }
    x.c.execute("DELETE FROM undo WHERE token = ?1", [&key])?;
    Ok(json!({}))
}

pub fn delete(x: &Cx, args: &Value) -> Rpc {
    let (mut done, mut skipped) = (0, vec![]);
    for id in ids(args)? {
        let Some(row) = docs::row(x, id)? else {
            skipped.push(json!({ "id": id, "number": "", "key": "skip.gone", "payments": 0 }));
            continue;
        };
        if !row.pays.is_empty() {
            skipped.push(json!({ "id": id, "number": row.number, "key": "skip.has_payments", "payments": row.pays.len() }));
            continue;
        }
        x.c.execute(
            "UPDATE docs SET status = CASE before_status WHEN '' THEN 'sent' ELSE before_status END, before_status = '', rev = rev + 1, updated = ?2
             WHERE status = 'invoiced' AND id = (SELECT quote_id FROM docs WHERE id = ?1)",
            (id, now()),
        )?;
        x.c.execute("UPDATE docs SET quote_id = NULL WHERE quote_id = ?1", [id])?;
        x.c.execute("DELETE FROM docs WHERE id = ?1", [id])?;
        if let Some(contact) = row.contact_id {
            notes::log_contact(x, contact, "deleted", json!({ "number": row.number }))?;
        }
        done += 1;
    }
    Ok(json!({ "done": done, "skipped": skipped }))
}

fn reason(args: &Value) -> Result<String, Value> {
    match s(args, "reason") {
        r if r.is_empty() => Err(stop("reason", "bad.reason", json!({}))),
        r if long(&r, REASON) => Err(stop("reason", "bad.too_long", json!({}))),
        r => Ok(r),
    }
}

fn id_of(args: &Value) -> i64 {
    args["id"].as_i64().unwrap_or(0)
}

pub fn void(x: &Cx, args: &Value) -> Rpc {
    let row = docs::must(x, id_of(args))?;
    let why = match reason(args) {
        Ok(r) => r,
        Err(stop) => return Ok(stop),
    };
    if !row.invoice() || row.status == "void" {
        return Ok(stop("", "bad.not_open", json!({})));
    }
    if !row.pays.is_empty() {
        return Ok(stop("", "bad.void_paid", json!({ "n": row.pays.len() })));
    }
    if row.writeoff > 0 {
        return Ok(stop("", "bad.written_off", json!({})));
    }
    x.c.execute("UPDATE docs SET status = 'void', void_reason = ?2, rev = rev + 1, updated = ?3 WHERE id = ?1", (row.id, &why, now()))?;
    keep_change(x, "doc", row.id, row.rev + 1, &["state".into()])?;
    notes::log(x, row.id, "void", json!({ "reason": why }))?;
    Ok(json!({ "ok": true }))
}

pub fn write_off(x: &Cx, args: &Value) -> Rpc {
    let row = docs::must(x, id_of(args))?;
    let why = match reason(args) {
        Ok(r) => r,
        Err(stop) => return Ok(stop),
    };
    let date = match s(args, "date") {
        d if d.is_empty() => x.today.clone(),
        d => d,
    };
    if !row.unpaid(&x.today) || row.writeoff > 0 {
        return Ok(stop("", "bad.not_open", json!({})));
    }
    if row.promised() != row.paid(&x.today) {
        return Ok(stop("", "bad.scheduled_payment", json!({})));
    }
    if calc::date(&date).is_none() {
        return Ok(stop("date", "bad.date", json!({})));
    }
    if date < row.date || date > x.today {
        return Ok(stop("date", "bad.writeoff_date", json!({})));
    }
    let left = row.money(row.left(&x.today));
    x.c.execute("UPDATE docs SET writeoff = ?2, writeoff_date = ?3, writeoff_reason = ?4, updated = ?5 WHERE id = ?1", (row.id, &left, date, &why, now()))?;
    notes::log(x, row.id, "writeoff", json!({ "amount": left, "currency": row.currency, "reason": why }))?;
    Ok(json!({ "ok": true }))
}

pub fn unwrite_off(x: &Cx, args: &Value) -> Rpc {
    let row = docs::must(x, id_of(args))?;
    if row.writeoff == 0 {
        return Ok(stop("", "bad.not_written_off", json!({})));
    }
    x.c.execute("UPDATE docs SET writeoff = '0', writeoff_date = '', writeoff_reason = '', updated = ?2 WHERE id = ?1", (row.id, now()))?;
    notes::log(x, row.id, "unwriteoff", json!({ "amount": row.money(row.writeoff), "currency": row.currency }))?;
    Ok(json!({ "ok": true }))
}

/// The day the person expects the money.
pub fn expect(x: &Cx, args: &Value) -> Rpc {
    let row = docs::must(x, id_of(args))?;
    let (date, note) = (s(args, "date"), s(args, "note"));
    if date.is_empty() {
        x.c.execute("UPDATE docs SET expect_date = '', expect_note = '', expect_quiet = 0 WHERE id = ?1", [row.id])?;
        notes::log(x, row.id, "expect_cleared", json!({}))?;
        return Ok(json!({ "ok": true }));
    }
    if !row.unpaid(&x.today) {
        return Ok(stop("", "bad.not_open", json!({})));
    }
    if calc::date(&date).is_none() {
        return Ok(stop("date", "bad.date", json!({})));
    }
    if date <= x.today {
        return Ok(stop("date", "bad.expect_past", json!({})));
    }
    if long(&note, 1000) {
        return Ok(stop("note", "bad.too_long", json!({})));
    }
    x.c.execute("UPDATE docs SET expect_date = ?2, expect_note = ?3, expect_quiet = ?4 WHERE id = ?1", (row.id, &date, note, args["quiet"] == true))?;
    notes::log(x, row.id, "expect", json!({ "date": date }))?;
    Ok(json!({ "ok": true }))
}

pub fn reminded(x: &Cx, args: &Value) -> Rpc {
    let row = docs::must(x, id_of(args))?;
    x.c.execute("UPDATE docs SET reminders = reminders + 1, reminded_on = ?2 WHERE id = ?1", (row.id, &x.today))?;
    notes::log(x, row.id, "reminded", json!({ "n": row.reminders + 1 }))?;
    Ok(json!({}))
}

/// Forgets old undos and notes of what changed.
pub fn sweep(x: &Cx) -> Out<()> {
    x.c.execute("DELETE FROM undo WHERE at < ?1", [now() - KEEP])?;
    Ok(())
}
