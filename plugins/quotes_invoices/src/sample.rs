//! Made-up customers, items and documents to look around with, dated around the day they are added. Their words and amounts are
//! texts of each language, so that they fit its currency.
use crate::app::{Cx, now};
use crate::calc;
use crate::db::{all, count};
use crate::docs;
use crate::fmt::decimals;
use crate::people;
use crate::rpc::{Out, Rpc, s};
use rusqlite::params;
use serde_json::{Value, json};

/// Which contact, how long ago it was written, the days until it is due (0: none), and its status.
type Plan = (usize, i64, i64, &'static str);
const QUOTES: [Plan; 5] = [(1, 10, 12, "sent"), (2, 12, 0, "draft"), (4, 28, 31, "accepted"), (3, 40, 20, "sent"), (2, 42, 0, "invoiced")];
const INVOICES: [Plan; 9] = [
    (1, 2, 30, "sent"),
    (2, 5, 15, "draft"),
    (3, 15, 15, "sent"),
    (4, 21, 15, "sent"),
    (2, 28, 30, "sent"),
    (3, 37, 15, "sent"),
    (1, 49, 30, "sent"),
    (4, 67, 15, "sent"),
    (1, 78, 30, "sent"),
];
/// The invoice made from the last quote.
const FROM_QUOTE: usize = 4;
/// Payments: which invoice, how long ago, and the text of the amount; without one it is what is left.
const PAID: [(usize, i64, Option<usize>); 4] = [(FROM_QUOTE, 14, Some(0)), (6, 23, None), (8, 60, Some(1)), (8, 48, None)];
const DAY: i64 = 24 * 60 * 60 * 1000;

struct Words {
    me: Value,
    currency: String,
    /// Name, company, e-mail, phone, address.
    contacts: Vec<Vec<String>>,
    /// Name, unit, description.
    items: Vec<Vec<String>>,
    rates: Vec<String>,
    tax: Value,
}

fn split(text: &str) -> Vec<String> {
    text.split('|').map(|p| p.trim().to_string()).collect()
}

fn words(x: &Cx) -> Words {
    let t = |k: &str| x.t(&format!("sample.{k}"), &[]);
    let me = split(&t("me"));
    let of = |i: usize| me.get(i).cloned().unwrap_or_default();
    let tax = split(&t("tax"));
    Words {
        me: json!({ "company": of(0), "name": of(1), "address": of(2), "email": of(3), "phone": of(4), "biz_no": of(5), "bank": of(6), "logo": "" }),
        currency: t("currency"),
        contacts: t("contacts").lines().map(split).collect(),
        items: t("items").lines().map(split).collect(),
        rates: split(&t("rates")),
        tax: if tax.len() == 2 { json!({ "name": tax[0], "rate": tax[1], "parts": [] }) } else { Value::Null },
    }
}

/// `1*3@150000t/10+5*20@3500`: item, quantity, rate, `t` with the tax, `/` a discount in percent.
fn lines(w: &Words, text: &str, tax_id: i64) -> Vec<Value> {
    let read = |part: &str| {
        let (item, rest) = part.trim().split_once('*')?;
        let (qty, rest) = rest.split_once('@')?;
        let (rate, disc) = rest.split_once('/').unwrap_or((rest, "0"));
        let taxed = rate.ends_with('t') && w.tax.is_object();
        let item = w.items.get(item.parse::<usize>().ok()?.checked_sub(1)?)?;
        let word = |i: usize| item.get(i).cloned().unwrap_or_default();
        Some(json!({ "kind": "item", "item_id": null, "name": word(0), "description": word(2), "qty": qty, "unit": word(1), "rate": rate.trim_end_matches('t'), "disc": disc, "disc_kind": "pct",
            "tax_id": if taxed { json!(tax_id) } else { Value::Null }, "tax": if taxed { w.tax.clone() } else { Value::Null } }))
    };
    text.split('+').filter_map(read).collect()
}

/// The user's own tax when they have the same one; else a line keeps the name and rate alone.
fn tax_id(x: &Cx, w: &Words) -> Out<i64> {
    let same = people::taxes(x)?.into_iter().find(|t| t["name"] == w.tax["name"] && t["rate"] == w.tax["rate"]);
    Ok(same.and_then(|t| t["id"].as_i64()).unwrap_or(-1))
}

pub fn there(x: &Cx) -> Out<bool> {
    Ok(count(x.c, "SELECT (SELECT count(*) FROM docs WHERE sample = 1) + (SELECT count(*) FROM contacts WHERE sample = 1)", [])? > 0)
}

pub fn load(x: &Cx) -> Rpc {
    if there(x)? {
        return Ok(json!({}));
    }
    let w = words(x);
    let digits = decimals(&w.currency);
    let tax = tax_id(x, &w)?;
    let at = now();
    let mut contacts = vec![];
    for c in &w.contacts {
        let of = |i: usize| c.get(i).cloned().unwrap_or_default();
        x.c.execute(
            "INSERT INTO contacts (name, company, emails, phone, billing, terms, currency, sample, created, updated) VALUES (?1, ?2, ?3, ?4, ?5, 'net30', ?6, 1, ?7, ?7)",
            (of(0), of(1), json!([of(2)]).to_string(), of(3), of(4), &w.currency, at),
        )?;
        contacts.push((x.c.last_insert_rowid(), json!({ "name": of(0), "company": of(1), "address": of(4) })));
    }
    for (item, rate) in w.items.iter().zip(&w.rates) {
        let of = |i: usize| item.get(i).cloned().unwrap_or_default();
        x.c.execute(
            "INSERT INTO items (name, unit, description, rate, tax_id, sample, created, updated) VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?6)",
            (of(0), of(1), of(2), rate, Some(tax).filter(|t| *t > 0), at),
        )?;
    }
    let look = json!({ "style": "basic", "color": "black" });
    let texts = |k: &str| split(&x.t(k, &[]));
    let mut number = 0;
    let mut made: Vec<(i64, i128, i128)> = vec![];
    // The oldest first, so that what was written later also has the later id.
    let all_docs = [("quote", &QUOTES[..], texts("sample.quote_lines")), ("invoice", &INVOICES[..], texts("sample.invoice_lines"))];
    for (kind, plans, texts) in &all_docs {
        let mut ids = vec![(0, 0, 0); plans.len()];
        for (i, (contact, ago, until, status)) in plans.iter().enumerate().rev() {
            let Some((contact_id, to)) = contacts.get(contact - 1) else { continue };
            let doc = json!({ "lines": lines(&w, texts.get(i).map_or("", String::as_str), tax) });
            let sums = calc::totals(&doc, digits);
            let date = calc::add(&x.today, -ago);
            let due = if *until == 0 { String::new() } else { calc::add(&date, *until) };
            let terms = if *kind == "quote" { String::new() } else { format!("net{until}") };
            let name = loop {
                number += 1;
                let name = format!("EX-{number:03}");
                if count(x.c, "SELECT count(*) FROM docs WHERE kind = ?1 AND number = ?2", (kind, &name))? == 0 {
                    break name;
                }
            };
            let frozen = if *status == "draft" { String::new() } else { json!({ "me": w.me, "to": to, "look": look }).to_string() };
            let from = made.last().map(|q| q.0).filter(|_| *kind == "invoice" && i == FROM_QUOTE);
            let when = at - ago * DAY + i64::from(number);
            let reference = if *kind == "invoice" && i == FROM_QUOTE { "PO-77" } else { "" };
            x.c.execute(
                "INSERT INTO docs (kind, number, ref, date, due, terms, contact_id, currency, note, status, before_status, quote_id, total, frozen, sample, created, updated)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 1, ?15, ?15)",
                params![
                    kind, name, reference, date, due, terms, contact_id, w.currency, x.t("sample.note", &[]), status, if *status == "invoiced" { "accepted" } else { "" }, from,
                    calc::text(sums.total, digits), frozen, when
                ],
            )?;
            let id = x.c.last_insert_rowid();
            for (pos, line) in doc["lines"].as_array().into_iter().flatten().enumerate() {
                let t = |k: &str| s(line, k);
                x.c.execute(
                    "INSERT INTO lines (doc_id, pos, name, description, qty, unit, rate, disc, tax_id, tax, amount) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    params![
                        id, pos as i64, t("name"), t("description"), t("qty"), t("unit"), t("rate"), t("disc"), line["tax_id"].as_i64(),
                        if line["tax"].is_object() { line["tax"].to_string() } else { String::new() }, calc::text(sums.lines[pos], digits)
                    ],
                )?;
            }
            log(x, id, when, "created", &json!({}))?;
            if *status != "draft" {
                log(x, id, when + 1, "sent", &json!({}))?;
            }
            ids[i] = (id, sums.total, 0);
        }
        if *kind == "quote" {
            made = ids;
        } else {
            pay(x, &w, &mut ids)?;
        }
    }
    Ok(json!({}))
}

fn log(x: &Cx, doc: i64, at: i64, key: &str, vars: &Value) -> Out<()> {
    x.c.execute("INSERT INTO history (doc_id, at, key, vars) VALUES (?1, ?2, ?3, ?4)", (doc, at, format!("history.{key}"), vars.to_string()))?;
    Ok(())
}

/// `ids`: each invoice with its total and what is paid of it so far.
fn pay(x: &Cx, w: &Words, ids: &mut [(i64, i128, i128)]) -> Out<()> {
    let digits = decimals(&w.currency);
    let amounts = split(&x.t("sample.payments", &[]));
    let mut no = count(x.c, "SELECT coalesce(max(no), 0) FROM payments", [])?;
    for (invoice, ago, text) in PAID {
        let (id, total, paid) = ids[invoice];
        let left = total - paid;
        let amount = text.and_then(|i| amounts.get(i)).map_or(left, |a| calc::saved(a, digits)).min(left);
        ids[invoice].2 += amount;
        no += 1;
        let (date, when) = (calc::add(&x.today, -ago), now() - ago * DAY);
        x.c.execute(
            "INSERT INTO payments (no, doc_id, date, amount, sample, created, updated) VALUES (?1, ?2, ?3, ?4, 1, ?5, ?5)",
            (no, id, date, calc::text(amount, digits), when),
        )?;
        log(x, id, when, "payment", &json!({ "amount": calc::text(amount, digits), "currency": w.currency }))?;
    }
    Ok(())
}

/// Takes the made-up documents away with every payment on them. A contact that a real document uses stays, as the person's own.
pub fn clear(x: &Cx) -> Rpc {
    x.c.execute_batch(
        "DELETE FROM payments WHERE doc_id IN (SELECT id FROM docs WHERE sample = 1);
         UPDATE docs SET status = CASE before_status WHEN '' THEN 'sent' ELSE before_status END, before_status = '', rev = rev + 1
           WHERE sample = 0 AND status = 'invoiced' AND id IN (SELECT quote_id FROM docs WHERE sample = 1);
         UPDATE docs SET quote_id = NULL WHERE quote_id IN (SELECT id FROM docs WHERE sample = 1);
         DELETE FROM docs WHERE sample = 1;
         UPDATE contacts SET sample = 0 WHERE sample = 1 AND id IN (SELECT contact_id FROM docs WHERE contact_id IS NOT NULL);
         DELETE FROM contacts WHERE sample = 1;
         UPDATE lines SET item_id = NULL WHERE item_id IN (SELECT id FROM items WHERE sample = 1);
         DELETE FROM items WHERE sample = 1;",
    )?;
    Ok(json!({}))
}

/// How many of each kind there are, for a card.
pub fn counts(x: &Cx) -> Out<Vec<i64>> {
    Ok(all(
        x.c,
        "SELECT count(*) FROM docs WHERE sample = 1 UNION ALL SELECT count(*) FROM payments WHERE doc_id IN (SELECT id FROM docs WHERE sample = 1) UNION ALL SELECT count(*) FROM contacts WHERE sample = 1",
        [],
        |r| r.get(0),
    )?)
}

/// A made-up invoice with the person's own details and look, to see what those do.
pub fn sheet(x: &Cx, set: &Value) -> Rpc {
    let w = words(x);
    let digits = decimals(&w.currency);
    let mut doc = json!({ "lines": lines(&w, split(&x.t("sample.invoice_lines", &[])).first().map_or("", String::as_str), 0) });
    let sums = calc::totals(&doc, digits);
    for (line, amount) in doc["lines"].as_array_mut().into_iter().flatten().zip(&sums.lines) {
        line["amount"] = json!(calc::text(*amount, digits));
    }
    let to = &w.contacts[0];
    let of = |i: usize| to.get(i).cloned().unwrap_or_default();
    let number = format!("{}{}", s(&set["numbers"]["invoice"], "prefix"), s(&set["numbers"]["invoice"], "next"));
    Ok(json!({
        "kind": "invoice", "number": number, "ref": "", "date": x.today, "due": calc::add(&x.today, 30), "currency": w.currency, "inclusive": false, "me": set["me"],
        "to": { "name": of(0), "company": of(1), "address": of(4) }, "look": set["look"], "void": false, "note": docs::either(&s(&set["defaults"], "note_invoice"), &x.t("sample.note", &[])),
        "conditions": set["defaults"]["conditions_invoice"], "lines": doc["lines"], "totals": sums.json(digits), "adjust_name": "", "paid": "", "balance": "",
    }))
}
