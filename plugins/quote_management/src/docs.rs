//! Quotes, delivery notes and invoices.
mod calc;
mod change;
mod find;

use crate::store::{self, change as write, currency, files_of, id_of, ids_of, join, json_of, next_number, read, settings};
use crate::{dates, money, pays};
use chrono::NaiveDate;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{App, Env, db};

pub use calc::{KINDS, customer, line_taxes, listed, work};
pub use change::{bulk_in, changed_since, delete_in, lose_in, promise_in, recount, remove, save_in, status_in, unlose_in};
pub use find::{BILLED, LEFT, OPEN, columns_in, conditions, deliveries_in, last_in, list_in, rows, rule, state, unbilled};
#[cfg(test)]
pub use find::list_on;

pub fn list(app: &App, a: &Value) -> Rpc {
    read(app, a, list_in)
}

pub fn get(app: &App, a: &Value) -> Rpc {
    let out = read(app, a, get_in)?;
    store::opened(app, "doc", out["id"].as_i64().unwrap_or(0))?;
    Ok(out)
}

pub fn blank(app: &App, a: &Value) -> Rpc {
    read(app, a, blank_in)
}

pub fn calc(app: &App, a: &Value) -> Rpc {
    read(app, a, calc_in)
}

pub fn prices(app: &App, a: &Value) -> Rpc {
    read(app, a, prices_in)
}

pub fn pick(app: &App, a: &Value) -> Rpc {
    read(app, a, pick_in)
}

pub fn save(app: &App, a: &Value) -> Rpc {
    write(app, a, save_in)
}

pub fn status(app: &App, a: &Value) -> Rpc {
    write(app, a, status_in)
}

pub fn delete(app: &App, a: &Value) -> Rpc {
    write(app, a, delete_in)
}

pub fn bulk(app: &App, a: &Value) -> Rpc {
    write(app, a, bulk_in)
}

pub fn promise(app: &App, a: &Value) -> Rpc {
    write(app, a, promise_in)
}

pub fn lose(app: &App, a: &Value) -> Rpc {
    write(app, a, lose_in)
}

pub fn unlose(app: &App, a: &Value) -> Rpc {
    write(app, a, unlose_in)
}

pub fn deliveries(app: &App, a: &Value) -> Rpc {
    read(app, a, deliveries_in)
}

pub fn last(app: &App, a: &Value) -> Rpc {
    read(app, a, last_in)
}

pub fn columns(app: &App, a: &Value) -> Rpc {
    read(app, a, columns_in)
}

/// The kind of a stored document.
fn kind_of(c: &Connection, id: i64) -> Out<Option<String>> {
    Ok(db::one(c, "SELECT kind FROM docs WHERE id = ?1", [id], |r| r.get(0))?)
}

/// A stored document as the form has it, before it is worked out.
fn stored(c: &Connection, id: i64) -> Out<Value> {
    let digits = currency(c)?.1;
    let m = |n: i64| money::text(n, digits);
    let sql = "SELECT rev, kind, number, customer_id, who, date, due, terms, ref, order_no, staff_id, price_list_id, tax_mode, discount_place, discount_when, discount_kind, discount,
        shipping, adjust_name, adjust, round_to, tax_own, notes, terms_text, fields FROM docs WHERE id = ?1";
    let mut doc = db::one(c, sql, [id], |r| {
        let (kind, by): (String, i64) = (r.get(15)?, r.get(16)?);
        Ok(json!({
            "id": id, "rev": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "number": r.get::<_, String>(2)?, "number_auto": false, "customer": r.get::<_, i64>(3)?, "who": json_of(&r.get::<_, String>(4)?),
            "date": r.get::<_, String>(5)?, "due": r.get::<_, Option<String>>(6)?, "terms": r.get::<_, String>(7)?, "ref": r.get::<_, String>(8)?, "order_no": r.get::<_, String>(9)?,
            "staff": r.get::<_, Option<i64>>(10)?, "price_list": r.get::<_, Option<i64>>(11)?, "tax_mode": r.get::<_, String>(12)?, "discount_place": r.get::<_, String>(13)?, "discount_when": r.get::<_, String>(14)?,
            "discount": if kind == "amount" { m(by) } else { money::text(by, 3) }, "discount_kind": kind, "shipping": m(r.get(17)?), "adjust_name": r.get::<_, String>(18)?, "adjust": m(r.get(19)?),
            "round_to": r.get::<_, i64>(20)?, "tax_own": r.get::<_, Option<i64>>(21)?.map_or(String::new(), m), "notes": r.get::<_, String>(22)?, "terms_text": r.get::<_, String>(23)?, "fields": json_of(&r.get::<_, String>(24)?),
        }))
    })?
    .ok_or_else(|| user("error.gone"))?;
    let lines = db::all(c, "SELECT part, item_id, name, detail, qty, unit, price, price_own, discount_kind, discount, tax_id FROM doc_lines WHERE doc_id = ?1 ORDER BY pos", [id], |r| {
        let (kind, by): (String, i64) = (r.get(8)?, r.get(9)?);
        Ok(json!({
            "part": r.get::<_, bool>(0)?, "item": r.get::<_, Option<i64>>(1)?, "name": r.get::<_, String>(2)?, "detail": r.get::<_, String>(3)?, "qty": money::text(r.get(4)?, 4), "unit": r.get::<_, String>(5)?,
            "price": money::text(r.get(6)?, 4), "price_own": r.get::<_, bool>(7)?, "discount": if kind == "amount" { m(by) } else { money::text(by, 3) }, "discount_kind": kind, "tax": r.get::<_, Option<i64>>(10)?,
        }))
    })?;
    doc["lines"] = json!(lines);
    doc["from"] = json!(db::all(c, "SELECT from_id FROM doc_links WHERE to_id = ?1 ORDER BY from_id", [id], |r| r.get::<_, i64>(0))?);
    doc["files"] = json!(files_of(c, "doc", id)?);
    Ok(doc)
}

pub fn get_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    get_on(c, env, dates::today(), id_of(&a["id"]).ok_or_else(|| user("error.gone"))?)
}

/// What a person can do with it now, and why not when a button stays and is off.
fn abilities(kind: &str, raw: &str, shown: &str, left: i64, paid: i64, lost: bool) -> (Vec<&'static str>, Map<String, Value>) {
    let (mut can, mut why) = (vec!["copy"], Map::new());
    let void = raw == "void";
    let mut allow = |name: &'static str, when: bool, reason: Option<&str>| match reason.filter(|_| when) {
        Some(reason) => drop(why.insert(name.into(), json!(reason))),
        None if when => can.push(name),
        None => {}
    };
    let held = if lost { Some("bad.lost_first") } else if paid > 0 { Some("bad.paid_first") } else { None };
    allow("edit", true, if void { Some("bad.void_edit") } else if lost { Some("bad.lost_first") } else { None });
    allow("delete", true, held.filter(|_| paid > 0));
    allow("send", raw == "draft", None);
    allow("draft", raw != "draft", held);
    match kind {
        "quote" => {
            allow("accept", raw != "accepted" && shown != "invoiced", None);
            allow("decline", raw != "declined" && shown != "invoiced", None);
            allow("invoice", true, None);
            allow("delivery", true, None);
        }
        "delivery" => {
            allow("void", !void, None);
            allow("invoice", !void && shown != "invoiced", None);
        }
        _ => {
            allow("void", !void, held);
            allow("pay", !void && !lost && left > 0, None);
            allow("lose", raw == "sent" && !lost && left > 0, None);
            allow("unlose", lost, None);
            allow("promise", raw == "sent" && !lost && left > 0, None);
            allow("delivery", !void, None);
        }
    }
    (can, why)
}

fn next(kind: &str, shown: &str) -> &'static str {
    match (kind, shown) {
        (_, "draft") => "send",
        ("quote", "sent") => "answer",
        ("quote", "accepted" | "expired") | ("delivery", "issued") => "invoice",
        ("invoice", "sent" | "partial" | "overdue") => "pay",
        _ => "none",
    }
}

pub fn get_on(c: &Connection, env: &Env, today: NaiveDate, id: i64) -> Rpc {
    let given = stored(c, id)?;
    let mut doc = work(c, env, &given)?.doc;
    let row = rows(c, today, "WHERE d.id = ?", &[id.into()])?.pop().ok_or_else(|| user("error.gone"))?;
    let customer = row["customer"].as_i64().unwrap_or(0);
    let raw: String;
    {
        let sql = "SELECT status, sent_at, mailed_at, void_reason, promise_date, promise_note, lost_date, lost_reason, lost, recurring_id, (SELECT name FROM recurring r WHERE r.id = recurring_id) FROM docs WHERE id = ?1";
        let (status, rest) = db::one(c, sql, [id], |r| {
            let promise = r.get::<_, Option<String>>(4)?.map(|date| Ok::<_, plugin_kit::rusqlite::Error>(json!({ "date": date, "note": r.get::<_, String>(5)? }))).transpose()?;
            let lost = r.get::<_, Option<String>>(6)?.map(|date| Ok::<_, plugin_kit::rusqlite::Error>(json!({ "date": date, "reason": r.get::<_, String>(7)?, "amount": r.get::<_, i64>(8)? }))).transpose()?;
            let recurring = r.get::<_, Option<i64>>(9)?.map(|id| Ok::<_, plugin_kit::rusqlite::Error>(json!({ "id": id, "name": r.get::<_, String>(10)? }))).transpose()?;
            Ok((r.get::<_, String>(0)?, json!({ "sent_at": r.get::<_, Option<i64>>(1)?, "mailed_at": r.get::<_, Option<i64>>(2)?, "void_reason": r.get::<_, String>(3)?, "promise": promise, "lost": lost, "recurring": recurring })))
        })?
        .ok_or_else(|| user("error.gone"))?;
        raw = status;
        join(&mut doc, rest);
    }
    let (kind, shown, left, paid) = (s(&row, "kind"), s(&row, "status"), row["left"].as_i64().unwrap_or(0), row["paid"].as_i64().unwrap_or(0));
    let (can, why) = abilities(&kind, &raw, &shown, left, paid, !doc["lost"].is_null());
    let links = rows(c, today, "WHERE d.id IN (SELECT from_id FROM doc_links WHERE to_id = ? UNION SELECT to_id FROM doc_links WHERE from_id = ?) ORDER BY d.date, d.id", &[id.into(), id.into()])?;
    let links: Vec<Value> = links.iter().map(|l| json!({ "id": l["id"], "kind": l["kind"], "number": l["number"], "status": l["status"], "date": l["date"], "total": l["total"] })).collect();
    let payments = db::all(c, "SELECT a.id, p.id, p.number, a.date, m.name, a.amount, a.credit FROM allocations a JOIN payments p ON p.id = a.payment_id LEFT JOIN pay_methods m ON m.id = p.method_id WHERE a.invoice_id = ?1 ORDER BY a.date, a.id", [id], |r| {
        Ok(json!({ "alloc": r.get::<_, i64>(0)?, "payment": r.get::<_, i64>(1)?, "number": r.get::<_, String>(2)?, "date": r.get::<_, String>(3)?, "method": r.get::<_, Option<String>>(4)?, "amount": r.get::<_, i64>(5)?, "credit": r.get::<_, bool>(6)? }))
    })?;
    let mail = db::one(c, "SELECT id, send_at, status, error FROM mails WHERE doc_id = ?1 ORDER BY id DESC LIMIT 1", [id], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "send_at": r.get::<_, Option<i64>>(1)?, "status": r.get::<_, String>(2)?, "error": r.get::<_, String>(3)? }))
    })?;
    let more = json!({
        "status": shown, "raw": raw, "customer_name": row["customer_name"], "staff_name": row["staff_name"].as_str().unwrap_or_default(), "late_days": row["late_days"], "left": left, "paid": paid,
        "credit": pays::credit_of(c, customer)?, "links": links, "payments": payments, "mail": mail.filter(|m| !matches!(m["status"].as_str(), Some("sent" | "canceled"))), "sample": row["sample"], "next": next(&kind, &shown), "can": can, "why": why,
    });
    join(&mut doc, more);
    Ok(doc)
}

pub fn calc_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let w = work(c, env, &a["doc"])?;
    let held = ids_of(&w.doc["from"]);
    let deliveries = match w.customer.filter(|_| w.kind == "invoice") {
        Some(id) => unbilled(c, dates::today(), id)?.iter().filter(|d| !held.contains(&d["id"].as_i64().unwrap_or(0))).count(),
        None => 0,
    };
    Ok(json!({ "doc": w.doc, "problems": w.problems, "tax_reset": w.tax_reset, "deliveries": deliveries }))
}

pub fn prices_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let mut doc = a["doc"].clone();
    let changed = calc::reprice(c, &mut doc, id_of(&a["price_list"]))?;
    Ok(json!({ "doc": work(c, env, &doc)?.doc, "changed": changed }))
}

pub fn pick_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let digits = currency(c)?.1;
    let customer = id_of(&a["customer"]).map(|id| calc::customer(c, id)).transpose()?.flatten();
    let list = id_of(&a["price_list"]);
    let mut lines = vec![];
    for want in a["items"].as_array().into_iter().flatten().take(200) {
        let id = id_of(&want["id"]).unwrap_or(0);
        let found: Option<(String, String, String, i64, Option<i64>)> = db::one(c, "SELECT name, detail, unit, price, tax_id FROM items WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
        let Some((name, detail, unit, price, tax)) = found else { return Err(user("error.gone")) };
        let qty = Some(store::typed(&want["qty"])).filter(|q| !q.is_empty()).unwrap_or_else(|| "1".into());
        lines.push(json!({ "part": false, "item": id, "name": name, "detail": detail, "qty": qty, "unit": unit, "price": money::text(calc::listed(c, list, id, price, digits)?, 4), "price_own": false,
            "discount_kind": "percent", "discount": "0", "tax": customer.as_ref().and_then(|c| c.tax).or(tax) }));
    }
    let mut w = work(c, env, &json!({ "kind": "quote", "lines": lines }))?;
    Ok(json!({ "lines": w.doc["lines"].take() }))
}

/// The lines of a document for another one. The discount on the whole goes into the lines, since every document has its own.
/// Gives what no line could take, for the adjustment.
fn lines_with_discount(doc: &mut Value, digits: u32) -> i64 {
    let whole = doc["totals"]["discount"].as_i64().unwrap_or(0);
    if whole == 0 {
        return 0;
    }
    if doc["discount_when"] == "after" {
        return -whole;
    }
    let lines = doc["lines"].as_array_mut().map(std::mem::take).unwrap_or_default();
    let amounts: Vec<i64> = lines.iter().map(|l| l["amount"].as_i64().unwrap_or(0)).collect();
    let mut rest = 0;
    let lines: Vec<Value> = lines
        .into_iter()
        .zip(money::share(whole, &amounts))
        .map(|(mut l, part)| {
            let amount = l["amount"].as_i64().unwrap_or(0);
            if amount > 0 {
                l["discount_kind"] = json!("amount");
                l["discount"] = json!(money::text(part, digits));
            } else if !reprice_return(&mut l, amount - part, digits) {
                rest -= part;
            }
            l
        })
        .collect();
    doc["lines"] = json!(lines);
    rest
}

/// A returned line takes no discount in money, so its price holds it. False when no price comes to `amount`.
fn reprice_return(l: &mut Value, amount: i64, digits: u32) -> bool {
    let Some(qty) = money::parse(&store::typed(&l["qty"]), 4).ok().filter(|q| *q != 0) else { return amount == 0 };
    let price = money::ratio(i128::from(amount) * i128::from(money::QTY) * i128::from(money::QTY), i128::from(qty) * 10i128.pow(digits), money::Rounding::Half);
    if price < 0 || money::gross(qty, price, digits) != amount {
        return false;
    }
    l["price"] = json!(money::text(price, 4));
    true
}

/// What lines come to by themselves, with the taxes as they are now.
fn worth(c: &Connection, env: &Env, lines: &Value, mode: &str) -> Out<i64> {
    let doc = json!({ "kind": "delivery", "lines": lines, "tax_mode": mode, "discount_place": "line" });
    Ok(work(c, env, &doc)?.totals.total)
}

/// The same lines with prices that hold the tax, or do not. They must come to the same to the last unit.
fn in_tax_mode(c: &Connection, env: &Env, lines: &Value, from: &str, to: &str, digits: u32) -> Out<Value> {
    let mut now = work(c, env, &json!({ "kind": "delivery", "lines": lines, "tax_mode": from, "discount_place": "line" }))?;
    let mut lines = now.doc["lines"].take();
    let turned = |n: i64, rate: i64| {
        let (whole, with) = (i128::from(money::WHOLE), i128::from(money::WHOLE + rate));
        let (times, by) = if to == "inclusive" { (with, whole) } else { (whole, with) };
        money::ratio(i128::from(n) * times, by, money::Rounding::Half)
    };
    for (l, row) in lines.as_array_mut().into_iter().flatten().zip(&now.rows) {
        let Some(tax) = &row.line.tax else { continue };
        l["price"] = json!(money::text(turned(row.line.price, tax.rate), 4));
        if let money::Off::Amount(off) = row.line.off {
            l["discount"] = json!(money::text(turned(off, tax.rate), digits));
        }
    }
    if worth(c, env, &lines, to)? == now.totals.total { Ok(lines) } else { Err(user("bad.mixed_tax")) }
}

/// The lines of delivery notes, each under its number and day. `form` is the invoice they go into: its way of writing taxes and
/// discounts holds for them too.
fn from_deliveries(c: &Connection, env: &Env, ids: &[i64], form: &Value, doc: &mut Value) -> Out<()> {
    let digits = currency(c)?.1;
    let lang = Some(s(&store::settings(c)?["company"], "lang")).filter(|l| !l.is_empty()).unwrap_or_else(|| env.lang.clone());
    let mut mode = Some(s(form, "tax_mode")).filter(|m| ["exclusive", "inclusive"].contains(&m.as_str()));
    let (mut lines, mut shipping, mut adjust) = (vec![], 0i64, 0i64);
    for id in ids {
        if kind_of(c, *id)?.as_deref() != Some("delivery") {
            return Err(user("error.gone"));
        }
        let mut one = work(c, env, &stored(c, *id)?)?.doc;
        if doc["customer"].is_null() {
            for key in ["customer", "who", "staff", "price_list"] {
                doc[key] = one[key].clone();
            }
        } else if doc["customer"] != one["customer"] {
            return Err(user("bad.other_customer"));
        }
        adjust += lines_with_discount(&mut one, digits) + one["totals"]["adjust"].as_i64().unwrap_or(0) + one["totals"]["rounding"].as_i64().unwrap_or(0);
        shipping += one["totals"]["shipping"].as_i64().unwrap_or(0);
        let own = s(&one, "tax_mode");
        let to = mode.get_or_insert_with(|| own.clone());
        if own != *to {
            one["lines"] = in_tax_mode(c, env, &one["lines"], &own, to, digits)?;
        }
        lines.push(json!({ "part": true, "name": format!("{} · {}", s(&one, "number"), dates::written(&s(&one, "date"), &lang)) }));
        lines.extend(one["lines"].as_array().cloned().unwrap_or_default());
    }
    if let Some(place) = form["discount_place"].as_str() {
        doc["discount_place"] = json!(place);
    }
    let more_than_none = |v: &Value| store::typed(v).parse::<f64>().is_ok_and(|n| n != 0.0);
    if lines.iter().any(|l| more_than_none(&l["discount"])) {
        if doc["discount_place"] == "doc" && more_than_none(&form["discount"]) {
            return Err(user("bad.mixed_discount"));
        }
        doc["discount_place"] = json!("line");
    }
    doc["tax_mode"] = json!(mode);
    doc["lines"] = json!(lines);
    doc["shipping"] = json!(money::text(shipping, digits));
    doc["adjust"] = json!(money::text(adjust, digits));
    doc["from"] = json!(ids);
    Ok(())
}

pub fn blank_in(c: &Connection, env: &Env, a: &Value) -> Rpc {
    let kind = s(a, "kind");
    if !KINDS.contains(&kind.as_str()) {
        return Err(user("bad.kind"));
    }
    let set = settings(c)?;
    let usual = &set["defaults"][&kind];
    let mut doc = json!({
        "id": null, "rev": 0, "kind": kind, "customer": null, "who": {}, "date": dates::text(dates::today()), "due": "", "terms": if kind == "invoice" { "now" } else { "" }, "ref": "", "order_no": "", "staff": null, "price_list": null,
        "tax_mode": set["tax"]["mode"], "discount_place": set["discount"]["place"], "discount_when": set["discount"]["when"], "discount_kind": "percent", "discount": "0", "shipping": "0", "adjust_name": "", "adjust": "0",
        "round_to": set["round"]["to"], "tax_own": "", "lines": [], "notes": usual["notes"].as_str().unwrap_or_default(), "terms_text": usual["terms"].as_str().unwrap_or_default(), "fields": {}, "from": [], "files": [],
    });
    let fields_here: Vec<String> = set["fields"][&kind].as_array().into_iter().flatten().map(|f| s(f, "name")).collect();
    let customer = id_of(&a["customer"]).map(|id| calc::customer(c, id)).transpose()?.flatten();
    if let Some(customer) = &customer {
        doc["customer"] = customer.who["of"].clone();
        doc["price_list"] = json!(customer.price_list);
    }
    let mut billed = None;
    let (copy, from, deliveries) = (id_of(&a["copy"]), id_of(&a["from"]), ids_of(&a["deliveries"]));
    if let Some(id) = copy.or(from) {
        let mut source = stored(c, id)?;
        let source_kind = s(&source, "kind");
        if !s(&source, "tax_own").is_empty() {
            // Its mark says what the tax was typed for, so it is dropped when the lines or the rates are others by now.
            doc["tax_own"] = source["tax_own"].clone();
            doc["totals"] = json!({ "basis": work(c, env, &source)?.doc["totals"]["basis"] });
        }
        for key in ["customer", "who", "ref", "order_no", "staff", "price_list", "tax_mode", "discount_place", "discount_when", "discount_kind", "discount", "shipping", "adjust_name", "adjust", "round_to", "lines"] {
            doc[key] = source[key].take();
        }
        for key in ["notes", "terms_text"] {
            if copy.is_some() || !s(&source, key).is_empty() {
                doc[key] = source[key].take();
            }
        }
        for (name, v) in source["fields"].as_object().into_iter().flatten().filter(|(name, _)| fields_here.contains(name)) {
            doc["fields"][name] = v.clone();
        }
        if copy.is_some() && source_kind == "invoice" && kind == "invoice" {
            doc["terms"] = source["terms"].take();
        } else if kind == "invoice" {
            let terms = id_of(&doc["customer"]).map(|id| calc::customer(c, id)).transpose()?.flatten().map(|c| c.terms).filter(|t| !t.is_empty());
            doc["terms"] = json!(terms.unwrap_or_else(|| "now".into()));
        }
        if copy.is_none() {
            doc["from"] = json!([id]);
            if kind == "invoice" {
                let sql = "SELECT i.number FROM doc_links l JOIN docs i ON i.id = l.to_id WHERE l.from_id = ?1 AND i.kind = 'invoice' AND i.status <> 'void' ORDER BY i.id DESC LIMIT 1";
                billed = db::one(c, sql, [id], |r| r.get::<_, String>(0))?;
            }
        }
    } else if !deliveries.is_empty() {
        from_deliveries(c, env, &deliveries, a, &mut doc)?;
    }
    if copy.or(from).is_none() && kind == "invoice" {
        let customer = if customer.is_some() { customer } else { id_of(&doc["customer"]).map(|id| calc::customer(c, id)).transpose()?.flatten() };
        if let Some(customer) = customer.filter(|c| !c.terms.is_empty()) {
            doc["terms"] = json!(customer.terms);
        }
    }
    if doc["terms"] == "own" {
        doc["terms"] = json!("now");
    }
    if doc["lines"].as_array().is_none_or(Vec::is_empty) {
        let customer = id_of(&doc["customer"]).map(|id| calc::customer(c, id)).transpose()?.flatten();
        doc["lines"] = json!([{ "qty": "1", "price": "", "tax": calc::usual_tax(c, customer.as_ref())? }]);
    }
    let mut doc = work(c, env, &doc)?.doc;
    doc["number"] = json!(next_number(c, &kind)?);
    doc["number_auto"] = json!(true);
    doc["billed"] = json!(billed);
    Ok(doc)
}
