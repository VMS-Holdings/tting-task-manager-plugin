//! Money received: what is written down for each invoice.
use crate::app::{Cx, now};
use crate::calc::{self, problem};
use crate::db::{all, count};
use crate::docs::{self, Row, label};
use crate::fmt::decimals;
use crate::notes;
use crate::rpc::{Out, Rpc, s, user};
use crate::save::{changed, conflict, ids, keep_change, long, set_status, stops};
use rusqlite::Params;
use serde_json::{Value, json};

const PAGE: usize = 200;
const FIELDS: [&str; 8] = ["date", "doc_id", "method", "ref", "amount", "fee", "note", "currency"];

/// `cond` is about `p`, a payment, and `d`, its invoice.
pub fn rows<P: Params>(x: &Cx, cond: &str, p: P) -> Out<Vec<Value>> {
    let sql = format!(
        "SELECT p.id, p.no, p.date, p.doc_id, d.number, d.contact_id, coalesce(c.name, ''), coalesce(c.company, ''), d.currency, p.method, p.ref, p.amount, p.fee, p.note, p.sample, p.rev
         FROM payments p JOIN docs d ON d.id = p.doc_id LEFT JOIN contacts c ON c.id = d.contact_id WHERE {cond} ORDER BY p.date DESC, p.no DESC"
    );
    Ok(all(x.c, &sql, p, |r| {
        let t = |i| r.get::<_, String>(i);
        let date = t(2)?;
        Ok(json!({
            "id": r.get::<_, i64>(0)?, "no": r.get::<_, i64>(1)?, "date": date, "doc_id": r.get::<_, i64>(3)?, "number": t(4)?, "contact_id": r.get::<_, Option<i64>>(5)?,
            "contact": label(&t(6)?, &t(7)?), "currency": t(8)?, "method": t(9)?, "ref": t(10)?, "amount": t(11)?, "fee": t(12)?, "note": t(13)?,
            "scheduled": date > x.today, "sample": r.get::<_, bool>(14)?, "rev": r.get::<_, i64>(15)?,
        }))
    })?)
}

/// The payments a list shows, in its order, all pages.
pub fn picked(x: &Cx, args: &Value) -> Out<Vec<Value>> {
    let mut found = rows(x, "true", [])?;
    for k in ["contact_id", "doc_id"] {
        if let Some(id) = args[k].as_i64() {
            found.retain(|p| p[k].as_i64() == Some(id));
        }
    }
    let q = s(args, "q").to_lowercase();
    found.retain(|p| q.is_empty() || ["number", "contact", "ref", "note"].iter().any(|k| s(p, k).to_lowercase().contains(&q)));
    let by = s(args, "sort");
    let asc = s(args, "dir") == "asc";
    found.sort_by(|a, b| {
        let order = match by.as_str() {
            "no" => a["no"].as_i64().cmp(&b["no"].as_i64()),
            "amount" | "fee" => calc::saved(&s(a, &by), 2).cmp(&calc::saved(&s(b, &by), 2)),
            "number" | "contact" | "method" | "ref" => s(a, &by).to_lowercase().cmp(&s(b, &by).to_lowercase()),
            _ => s(a, "date").cmp(&s(b, "date")),
        };
        if asc { order } else { order.reverse() }
    });
    Ok(found)
}

pub fn list(x: &Cx, args: &Value) -> Rpc {
    let found = picked(x, args)?;
    let page: Vec<&Value> = found.iter().skip(args["offset"].as_u64().unwrap_or(0) as usize).take(PAGE).collect();
    Ok(json!({ "rows": page, "total": found.len() }))
}

/// For other plugins: the money of one month that has come in, after the fee, in the smallest unit.
pub fn received(x: &Cx, args: &Value) -> Rpc {
    let month = s(args, "month");
    calc::date(&format!("{month}-01")).ok_or_else(|| user("bad.date"))?;
    let sql = "SELECT p.id, p.created, p.date, p.amount, p.fee, d.currency, coalesce(c.name, ''), coalesce(c.company, '')
         FROM payments p JOIN docs d ON d.id = p.doc_id LEFT JOIN contacts c ON c.id = d.contact_id
         WHERE p.sample = 0 AND d.sample = 0 AND substr(p.date, 1, 7) = ?1 AND p.date <= ?2 ORDER BY p.date, p.id";
    let found = all(x.c, sql, (&month, &x.today), |r| {
        let t = |i| r.get::<_, String>(i);
        let currency = t(5)?;
        let digits = decimals(&currency);
        let amount = calc::saved(&t(3)?, digits) - calc::saved(&t(4)?, digits);
        // SQLite gives the id of a deleted payment to the next one.
        let id = format!("{}-{}", r.get::<_, i64>(0)?, r.get::<_, i64>(1)?);
        Ok((amount, json!({ "id": id, "name": label(&t(6)?, &t(7)?), "date": t(2)?, "amount": i64::try_from(amount).ok(), "currency": currency })))
    })?;
    let rows: Vec<Value> = found.into_iter().filter(|f| f.0 > 0).map(|f| f.1).collect();
    Ok(json!({ "month": month, "rows": rows }))
}

/// For other plugins: what is still to come in for each invoice that was sent, by its due date.
pub fn due(x: &Cx) -> Rpc {
    let day = x.today.as_str();
    let mut found = docs::rows(x, "d.kind = 'invoice' AND d.status = 'sent' AND d.sample = 0 AND d.due <> ''", [])?;
    found.retain(|r| r.unpaid(day));
    found.sort_by(|a, b| (&a.due, a.id).cmp(&(&b.due, b.id)));
    let rows: Vec<Value> = found
        .iter()
        .map(|r| json!({ "id": r.key(), "name": docs::either(r.label(), &r.number), "date": r.due, "amount": i64::try_from(r.left(day)).ok(), "currency": r.currency }))
        .collect();
    Ok(json!({ "rows": rows }))
}

fn next_no(x: &Cx) -> Out<i64> {
    Ok(count(x.c, "SELECT coalesce(max(no), 0) + 1 FROM payments", [])?)
}

pub fn new(x: &Cx, args: &Value) -> Rpc {
    let r = docs::must(x, args["doc_id"].as_i64().unwrap_or(0))?;
    let room = r.money(r.room().max(0));
    let payment = json!({
        "id": null, "no": next_no(x)?, "date": x.today, "doc_id": r.id, "number": r.number, "contact_id": r.contact_id, "contact": r.label(), "currency": r.currency,
        "method": "transfer", "ref": "", "amount": room, "fee": r.money(0), "note": "", "scheduled": false, "sample": r.sample, "rev": 0,
    });
    Ok(json!({ "payment": payment, "balance": r.money(r.left(&x.today)), "room": room, "draft": r.status == "draft" }))
}

/// `date, amount, fee` as they will be kept, or what stops them. `room` is what the invoice can still take.
fn check(asked: &Value, r: &Row, room: i128) -> Result<(i128, i128), Vec<Value>> {
    let digits = decimals(&r.currency);
    let mut bad = vec![];
    if calc::date(&s(asked, "date")).is_none() {
        bad.push(problem("date", "bad.date", json!({})));
    }
    let mut number = |k: &str| {
        calc::units(&s(asked, k), digits).unwrap_or_else(|key| {
            bad.push(problem(k, key, json!({ "digits": digits })));
            -1
        })
    };
    let (amount, fee) = (number("amount"), number("fee"));
    if bad.is_empty() {
        if amount <= 0 {
            bad.push(problem("amount", "bad.above_zero", json!({})));
        } else if amount > room {
            bad.push(problem("amount", "bad.over_balance", json!({ "n": r.money(room.max(0)), "currency": r.currency })));
        } else if fee < 0 || fee > amount {
            bad.push(problem("fee", "bad.fee", json!({})));
        }
    }
    for (k, most) in [("method", 40), ("ref", 100), ("note", 1000)] {
        if long(&s(asked, k), most) {
            bad.push(problem(k, "bad.too_long", json!({})));
        }
    }
    if bad.is_empty() { Ok((amount, fee)) } else { Err(bad) }
}

pub fn save(x: &Cx, args: &Value) -> Rpc {
    let asked = &args["payment"];
    let id = asked["id"].as_i64();
    let old = match id {
        Some(id) => rows(x, "p.id = ?1", [id])?.pop(),
        None => None,
    };
    if id.is_some()
        && let Some(refusal) = conflict(x, "payment", asked, old.as_ref(), args["force"] == true, &FIELDS)?
    {
        return Ok(refusal);
    }
    let doc = asked["doc_id"].as_i64().or_else(|| old.as_ref()?["doc_id"].as_i64()).unwrap_or(0);
    let Some(r) = docs::row(x, doc)?.filter(Row::invoice) else {
        return Ok(json!({ "ok": false, "conflict": { "gone": true, "fields": [], "current": null } }));
    };
    if r.status == "void" {
        return Ok(stops(vec![problem("doc_id", "bad.not_open", json!({}))]));
    }
    let digits = decimals(&r.currency);
    let mine = old.as_ref().filter(|o| o["doc_id"].as_i64() == Some(r.id)).map_or(0, |o| calc::saved(&s(o, "amount"), digits));
    let (amount, fee) = match check(asked, &r, r.room() + mine) {
        Ok(found) => found,
        Err(bad) => return Ok(stops(bad)),
    };
    if r.status == "draft" && args["mark_sent"] != true {
        return Ok(json!({ "ok": false, "draft": true }));
    }
    if r.status == "draft" {
        set_status(x, &r, "sent", "sent")?;
    }
    let method = Some(s(asked, "method")).filter(|m| !m.is_empty()).unwrap_or_else(|| "transfer".into());
    let known = id.is_some();
    let id = match id {
        Some(id) => id,
        None => {
            x.c.execute(
                "INSERT INTO payments (no, doc_id, date, amount, sample, rev, created, updated) VALUES (?1, ?2, '', '0', ?3, 0, ?4, ?4)",
                (next_no(x)?, r.id, r.sample, now()),
            )?;
            x.c.last_insert_rowid()
        }
    };
    x.c.execute(
        "UPDATE payments SET doc_id = ?2, date = ?3, method = ?4, ref = ?5, amount = ?6, fee = ?7, note = ?8, rev = rev + 1, updated = ?9 WHERE id = ?1",
        (id, r.id, s(asked, "date"), method, s(asked, "ref"), r.money(amount), r.money(fee), s(asked, "note"), now()),
    )?;
    if let (Some(old), Some(new)) = (&old, rows(x, "p.id = ?1", [id])?.pop()) {
        keep_change(x, "payment", id, new["rev"].as_i64().unwrap_or(0), &changed(old, &new, &FIELDS))?;
    }
    notes::log(x, r.id, if known { "payment_edited" } else { "payment" }, json!({ "amount": r.money(amount), "currency": r.currency }))?;
    Ok(json!({ "ok": true, "id": id }))
}

pub fn delete(x: &Cx, args: &Value) -> Rpc {
    let mut done = 0;
    for id in ids(args)? {
        let Some(old) = rows(x, "p.id = ?1", [id])?.pop() else { continue };
        done += x.c.execute("DELETE FROM payments WHERE id = ?1", [id])?;
        notes::log(x, old["doc_id"].as_i64().unwrap_or(0), "payment_deleted", json!({ "amount": old["amount"], "currency": old["currency"] }))?;
    }
    Ok(json!({ "done": done }))
}

/// Writes down the checked rows of a bank statement. A row that no longer fits is left, with the reason.
pub fn save_bank(x: &Cx, args: &Value) -> Rpc {
    let asked = args["rows"].as_array().cloned().unwrap_or_default();
    if asked.len() > 500 {
        return Err(user("error.bank_big"));
    }
    let (mut done, mut left) = (0, vec![]);
    for (index, row) in asked.iter().enumerate() {
        let payment = json!({ "doc_id": row["doc_id"], "date": row["date"], "amount": row["amount"], "fee": "", "method": "transfer", "note": s(row, "payer") });
        let out = save(x, &json!({ "payment": payment }))?;
        if out["ok"] == true {
            done += 1;
            continue;
        }
        let why = &out["problems"][0];
        let (key, vars) = if why.is_object() { (why["key"].clone(), why["vars"].clone()) } else { (json!("bad.not_open"), json!({})) };
        left.push(json!({ "index": index, "key": key, "vars": vars }));
    }
    Ok(json!({ "done": done, "left": left }))
}
