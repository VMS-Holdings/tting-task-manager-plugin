//! Quotes and invoices as they are read: rows with their state of a day, the list and its sums, one document with everything.
use crate::app::Cx;
use crate::calc::{self, days};
use crate::db::{all, one};
use crate::fmt::decimals;
use crate::rpc::{Out, Rpc, s, user};
use crate::{notes, pays, people, settings};
use rusqlite::Params;
use serde_json::{Map, Value, json};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

const PAGE: usize = 200;
/// Paid invoices of one contact needed before saying what is usual for them.
const USUAL_FROM: usize = 3;

pub fn label<'a>(name: &'a str, company: &'a str) -> &'a str {
    if company.is_empty() { name } else { company }
}

pub fn either(first: &str, second: &str) -> String {
    if first.is_empty() { second.to_string() } else { first.to_string() }
}

#[derive(Clone)]
pub struct Row {
    pub id: i64,
    pub kind: String,
    pub number: String,
    pub reference: String,
    pub date: String,
    pub due: String,
    pub contact_id: Option<i64>,
    pub name: String,
    pub company: String,
    pub currency: String,
    pub status: String,
    pub total: i128,
    pub writeoff: i128,
    writeoff_date: String,
    expect: (String, String, bool),
    pub reminders: i64,
    pub sample: bool,
    pub rev: i64,
    created: i64,
    updated: i64,
    files: i64,
    pub pays: Vec<(String, i128)>,
}

const SELECT: &str = "SELECT d.id, d.kind, d.number, d.ref, d.date, d.due, d.contact_id, coalesce(c.name, ''), coalesce(c.company, ''), d.currency, d.status,
 d.total, d.writeoff, d.writeoff_date, d.expect_date, d.expect_note, d.expect_quiet, d.reminders, d.sample, d.rev, d.created, d.updated, coalesce(f.n, 0)
 FROM docs d LEFT JOIN contacts c ON c.id = d.contact_id LEFT JOIN (SELECT doc_id, count(*) n FROM files GROUP BY doc_id) f ON f.doc_id = d.id";

/// `cond` is about `d`, a row of `docs`.
pub fn rows<P: Params + Clone>(x: &Cx, cond: &str, p: P) -> Out<Vec<Row>> {
    let mut paid: HashMap<i64, Vec<(String, String)>> = HashMap::new();
    let sql = format!("SELECT p.doc_id, p.date, p.amount FROM payments p JOIN docs d ON d.id = p.doc_id WHERE {cond} ORDER BY p.date, p.id");
    for (id, date, amount) in all(x.c, &sql, p.clone(), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))? {
        paid.entry(id).or_default().push((date, amount));
    }
    let mut found = all(x.c, &format!("{SELECT} WHERE {cond}"), p, |r| {
        let currency: String = r.get(9)?;
        let money = |i| Ok::<_, rusqlite::Error>(calc::saved(&r.get::<_, String>(i)?, decimals(&currency)));
        Ok(Row {
            id: r.get(0)?,
            kind: r.get(1)?,
            number: r.get(2)?,
            reference: r.get(3)?,
            date: r.get(4)?,
            due: r.get(5)?,
            contact_id: r.get(6)?,
            name: r.get(7)?,
            company: r.get(8)?,
            status: r.get(10)?,
            total: money(11)?,
            writeoff: money(12)?,
            writeoff_date: r.get(13)?,
            expect: (r.get(14)?, r.get(15)?, r.get(16)?),
            reminders: r.get(17)?,
            sample: r.get(18)?,
            rev: r.get(19)?,
            created: r.get(20)?,
            updated: r.get(21)?,
            files: r.get(22)?,
            pays: vec![],
            currency,
        })
    })?;
    for row in &mut found {
        let digits = decimals(&row.currency);
        row.pays = paid.remove(&row.id).unwrap_or_default().into_iter().map(|(d, a)| (d, calc::saved(&a, digits))).collect();
    }
    Ok(found)
}

pub fn row(x: &Cx, id: i64) -> Out<Option<Row>> {
    Ok(rows(x, "d.id = ?1", [id])?.pop())
}

pub fn must(x: &Cx, id: i64) -> Out<Row> {
    row(x, id)?.ok_or_else(|| user("error.gone"))
}

impl Row {
    pub fn invoice(&self) -> bool {
        self.kind == "invoice"
    }

    pub fn label(&self) -> &str {
        label(&self.name, &self.company)
    }

    /// SQLite gives the id of a deleted document to the next one.
    pub fn key(&self) -> String {
        format!("{}-{}", self.id, self.created)
    }

    pub fn money(&self, n: i128) -> String {
        calc::text(n, decimals(&self.currency))
    }

    pub fn paid(&self, day: &str) -> i128 {
        self.pays.iter().filter(|p| p.0.as_str() <= day).map(|p| p.1).sum()
    }

    /// Everything written down as paid, on days to come too.
    pub fn promised(&self) -> i128 {
        self.pays.iter().map(|p| p.1).sum()
    }

    pub fn left(&self, day: &str) -> i128 {
        self.total - self.paid(day) - if self.writeoff_date.as_str() <= day { self.writeoff } else { 0 }
    }

    /// What another payment may still bring.
    pub fn room(&self) -> i128 {
        self.total - self.promised() - self.writeoff
    }

    pub fn written_off_on(&self) -> &str {
        &self.writeoff_date
    }

    pub fn billed(&self) -> bool {
        self.invoice() && self.status == "sent"
    }

    pub fn unpaid(&self, day: &str) -> bool {
        self.billed() && self.left(day) > 0
    }

    pub fn state(&self, day: &str) -> &'static str {
        if !self.invoice() {
            return match self.status.as_str() {
                "invoiced" => "invoiced",
                "declined" => "declined",
                "accepted" => "accepted",
                "sent" if !self.due.is_empty() && self.due.as_str() < day => "expired",
                "sent" => "sent",
                _ => "draft",
            };
        }
        match self.status.as_str() {
            "void" => "void",
            "sent" if self.left(day) <= 0 && self.writeoff > 0 && self.paid(day) <= 0 => "written_off",
            "sent" if self.left(day) <= 0 => "paid",
            "sent" if self.due.as_str() < day => "overdue",
            "sent" if self.paid(day) > 0 => "partial",
            "sent" if self.due == day => "due_today",
            "sent" => "sent",
            _ => "draft",
        }
    }

    pub fn late(&self, day: &str) -> i64 {
        if self.state(day) == "overdue" { days(&self.due, day) } else { 0 }
    }

    /// The person asked not to be reminded of it until a day that has not passed.
    pub fn quiet(&self, day: &str) -> bool {
        self.expect.2 && self.expect.0.as_str() >= day
    }

    pub fn json(&self, day: &str) -> Value {
        let (date, note, _) = &self.expect;
        let expect = if date.is_empty() { Value::Null } else { json!({ "date": date, "note": note, "quiet": self.quiet(day) }) };
        json!({
            "id": self.id, "kind": self.kind, "number": self.number, "ref": self.reference, "date": self.date, "due": self.due, "contact_id": self.contact_id,
            "contact": self.label(), "company": self.company, "currency": self.currency, "state": self.state(day), "days": self.late(day),
            "total": self.money(self.total), "balance": if self.billed() { self.money(self.left(day)) } else { String::new() },
            "paid": self.money(self.paid(day)), "writeoff": self.money(self.writeoff), "expect": expect, "files": self.files, "sample": self.sample, "reminders": self.reminders,
        })
    }

    /// The day the last of the money came, when all of it did and there was some.
    fn done_on(&self, day: &str) -> Option<&str> {
        let whole = self.state(day) == "paid" && self.writeoff == 0 && self.total > 0;
        self.pays.iter().filter(|p| whole && p.0.as_str() <= day).map(|p| p.0.as_str()).max()
    }
}

// ---------- the list ----------
/// "INV-000010" after "INV-000009", and "INV-1000000" after "INV-999999".
fn number_key(number: &str) -> (String, u128) {
    let head = number.trim_end_matches(|c: char| c.is_ascii_digit());
    (head.to_lowercase(), number[head.len()..].parse().unwrap_or(0))
}

const STATES: [&str; 12] = ["draft", "sent", "due_today", "partial", "overdue", "accepted", "declined", "invoiced", "expired", "paid", "written_off", "void"];

fn sort(rows: &mut [Row], by: &str, asc: bool, day: &str) {
    let scaled = |r: &Row, n: i128| n * 10i128.pow(2 - decimals(&r.currency).min(2));
    let rank = |r: &Row| STATES.iter().position(|s| *s == r.state(day));
    rows.sort_by(|a, b| {
        let order = match by {
            "number" => number_key(&a.number).cmp(&number_key(&b.number)),
            "ref" => a.reference.to_lowercase().cmp(&b.reference.to_lowercase()),
            "contact" => a.label().to_lowercase().cmp(&b.label().to_lowercase()),
            "state" => rank(a).cmp(&rank(b)).then(a.late(day).cmp(&b.late(day))),
            "due" => a.due.cmp(&b.due),
            "total" => scaled(a, a.total).cmp(&scaled(b, b.total)),
            "balance" => a.unpaid(day).cmp(&b.unpaid(day)).then(scaled(a, a.left(day)).cmp(&scaled(b, b.left(day)))),
            "created" => a.created.cmp(&b.created),
            "updated" => a.updated.cmp(&b.updated),
            _ => a.date.cmp(&b.date),
        };
        (if asc { order } else { order.reverse() }).then_with(|| newest(a, b))
    });
}

fn newest(a: &Row, b: &Row) -> Ordering {
    (b.created, b.id).cmp(&(a.created, a.id))
}

fn passes(r: &Row, filter: &str, day: &str) -> bool {
    let state = r.state(day);
    match filter {
        "" | "all" => true,
        "unpaid" => r.unpaid(day),
        "partial" => r.unpaid(day) && r.paid(day) > 0,
        _ => state == filter,
    }
}

/// `today`, `soon30` and `overdue` split what is unpaid; what is due later is in none of them.
fn when(r: &Row, day: &str) -> &'static str {
    match days(day, &r.due) {
        ..=-1 => "overdue",
        0 => "today",
        1..=30 => "soon30",
        _ => "later",
    }
}

/// The rows a list shows, in its order, all pages.
pub fn picked(x: &Cx, args: &Value) -> Out<Vec<Row>> {
    let day = x.today.as_str();
    let (kind, filter, by, near, currency) = (s(args, "kind"), s(args, "filter"), s(args, "sort"), s(args, "when"), s(args, "currency"));
    let mut found = rows(x, "d.kind = ?1", [&kind])?;
    if let Some(id) = args["contact_id"].as_i64() {
        found.retain(|r| r.contact_id == Some(id));
    }
    found.retain(|r| passes(r, &filter, day) && (near.is_empty() || (r.unpaid(day) && when(r, day) == near && (currency.is_empty() || r.currency == currency))));
    let q = s(args, "q").to_lowercase();
    if !q.is_empty() {
        let mut lines = HashSet::new();
        for (id, name) in all(x.c, "SELECT doc_id, name FROM lines WHERE name <> ''", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
            if name.to_lowercase().contains(&q) {
                lines.insert(id);
            }
        }
        found.retain(|r| lines.contains(&r.id) || [&r.number, &r.reference, &r.name, &r.company].iter().any(|t| t.to_lowercase().contains(&q)));
    }
    sort(&mut found, &by, s(args, "dir") == "asc", day);
    Ok(found)
}

pub fn list(x: &Cx, args: &Value) -> Rpc {
    let found = picked(x, args)?;
    let offset = args["offset"].as_u64().unwrap_or(0) as usize;
    let page: Vec<Value> = found.iter().skip(offset).take(PAGE).map(|r| r.json(&x.today)).collect();
    let strip = if s(args, "kind") == "invoice" { strip(x, args)? } else { Value::Null };
    Ok(json!({ "rows": page, "total": found.len(), "strip": strip }))
}

/// The currencies money is still to come in, the person's own first, and the one to show.
pub fn currencies(x: &Cx, rows: &[Row], day: &str, asked: &str) -> Out<(String, Vec<String>)> {
    let base = settings::currency(x)?;
    let mut found: Vec<String> = vec![];
    for r in rows.iter().filter(|r| r.unpaid(day)) {
        if !found.contains(&r.currency) {
            found.push(r.currency.clone());
        }
    }
    found.sort_by_key(|c| (*c != base, c.clone()));
    if found.is_empty() {
        found.push(base);
    }
    let shown = found.iter().find(|c| *c == asked).unwrap_or(&found[0]).clone();
    Ok((shown, found))
}

pub fn strip(x: &Cx, args: &Value) -> Rpc {
    let day = x.today.as_str();
    let mut rows = rows(x, "d.kind = 'invoice'", [])?;
    if let Some(id) = args["contact_id"].as_i64() {
        rows.retain(|r| r.contact_id == Some(id));
    }
    let (currency, currencies) = currencies(x, &rows, day, &s(args, "currency"))?;
    let sum = |near: &str| rows.iter().filter(|r| r.unpaid(day) && r.currency == currency && (near.is_empty() || when(r, day) == near)).map(|r| r.left(day)).sum::<i128>();
    let m = |near| calc::text(sum(near), decimals(&currency));
    Ok(json!({ "currency": currency, "currencies": currencies, "total": m(""), "today": m("today"), "soon30": m("soon30"), "overdue": m("overdue"), "average_days": average_days(&rows, day) }))
}

fn average(of: &[i64]) -> Option<i64> {
    (!of.is_empty()).then(|| calc::over(of.iter().map(|n| i128::from(*n)).sum(), of.len() as i128) as i64)
}

/// How long it takes from an invoice to the last of its money.
pub fn average_days(rows: &[Row], day: &str) -> Option<i64> {
    let took: Vec<i64> = rows.iter().filter_map(|r| Some(days(&r.date, r.done_on(day)?).max(0))).collect();
    average(&took)
}

/// How many days late a contact usually pays, once there is enough to tell.
pub fn usual_late(rows: &[Row], contact: Option<i64>, day: &str) -> Option<i64> {
    let late: Vec<i64> = rows.iter().filter(|r| r.contact_id == contact).filter_map(|r| Some(days(&r.due, r.done_on(day)?).max(0))).collect();
    average(&late).filter(|_| late.len() >= USUAL_FROM)
}

// ---------- one document ----------
fn read_json(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or(Value::Null)
}

/// The document as the form edits it.
pub fn form(x: &Cx, id: i64) -> Out<Option<Value>> {
    let found = one(
        x.c,
        "SELECT rev, kind, number, ref, date, due, terms, contact_id, currency, inclusive, disc, disc_kind, disc_after_tax, round_to, shipping, adjust_name, adjust, note, conditions, status, quote_id
         FROM docs WHERE id = ?1",
        [id],
        |r| {
            let t = |i| r.get::<_, String>(i);
            let on = |i| r.get::<_, bool>(i);
            Ok(json!({
                "id": id, "rev": r.get::<_, i64>(0)?, "kind": t(1)?, "number": t(2)?, "auto_number": false, "ref": t(3)?, "date": t(4)?, "due": t(5)?, "terms": t(6)?,
                "contact_id": r.get::<_, Option<i64>>(7)?, "currency": t(8)?, "inclusive": on(9)?, "disc": t(10)?, "disc_kind": t(11)?, "disc_after_tax": on(12)?,
                "round_to": r.get::<_, i64>(13)?, "shipping": t(14)?, "adjust_name": t(15)?, "adjust": t(16)?, "note": t(17)?, "conditions": t(18)?, "status": t(19)?,
                "quote_id": r.get::<_, Option<i64>>(20)?,
            }))
        },
    )?;
    let Some(mut doc) = found else { return Ok(None) };
    doc["lines"] = Value::Array(all(
        x.c,
        "SELECT kind, item_id, name, description, qty, unit, rate, disc, disc_kind, tax_id, tax, amount FROM lines WHERE doc_id = ?1 ORDER BY pos",
        [id],
        |r| {
            let t = |i| r.get::<_, String>(i);
            Ok(json!({
                "kind": t(0)?, "item_id": r.get::<_, Option<i64>>(1)?, "name": t(2)?, "description": t(3)?, "qty": t(4)?, "unit": t(5)?, "rate": t(6)?, "disc": t(7)?,
                "disc_kind": t(8)?, "tax_id": r.get::<_, Option<i64>>(9)?, "tax": read_json(&t(10)?), "amount": t(11)?,
            }))
        },
    )?);
    doc["files"] = notes::files_of(x, id)?;
    Ok(Some(doc))
}

fn also(into: &mut Value, more: Value) {
    if let (Value::Object(into), Value::Object(more)) = (into, more) {
        into.extend(more);
    }
}

/// Another document tied to this one: the quote of an invoice, or the invoice of a quote.
fn tied(x: &Cx, sql: &str, id: i64) -> Rpc {
    Ok(one(x.c, sql, [id], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)? })))?.unwrap_or(Value::Null))
}

pub fn get(x: &Cx, id: i64) -> Rpc {
    let row = must(x, id)?;
    let mut doc = form(x, id)?.ok_or_else(|| user("error.gone"))?;
    let totals = calc::totals(&doc, decimals(&row.currency)).json(decimals(&row.currency));
    let files = doc["files"].take();
    also(&mut doc, row.json(&x.today));
    let quote = tied(x, "SELECT q.id, q.number FROM docs d JOIN docs q ON q.id = d.quote_id WHERE d.id = ?1", id)?;
    let invoice = tied(x, "SELECT id, number FROM docs WHERE quote_id = ?1", id)?;
    let more = one(x.c, "SELECT writeoff_date, writeoff_reason, void_reason, reminded_on FROM docs WHERE id = ?1", [id], |r| {
        let t = |i| r.get::<_, String>(i);
        Ok(json!({ "writeoff_date": t(0)?, "writeoff_reason": t(1)?, "void_reason": t(2)?, "reminded_on": t(3)? }))
    })?;
    also(&mut doc, more.unwrap_or_default());
    let payments = pays::rows(x, "p.doc_id = ?1", [id])?;
    also(
        &mut doc,
        json!({ "files": files, "totals": totals, "payments": payments, "sent": row.status != "draft", "actions": actions(&row, &x.today, &quote, &invoice),
            "next": next(&row, &x.today, &invoice), "quote": quote, "invoice": invoice }),
    );
    Ok(doc)
}

fn actions(r: &Row, day: &str, quote: &Value, invoice: &Value) -> Vec<&'static str> {
    let mut out: Vec<&str> = match r.state(day) {
        "void" => vec!["pdf", "unvoid", "copy", "delete"],
        "draft" if r.invoice() => vec!["edit", "mail", "pdf", "pay", "mark_sent", "copy", "void", "delete"],
        "written_off" => vec!["edit", "mail", "pdf", "unwriteoff", "copy", "delete"],
        "paid" if r.writeoff > 0 => vec!["edit", "mail", "pdf", "unwriteoff", "copy", "delete"],
        "paid" => vec!["edit", "mail", "pdf", "copy", "delete"],
        _ if r.invoice() && (r.promised() > 0 || r.writeoff > 0) => vec!["edit", "mail", "remind", "pdf", "pay", "writeoff", "copy", "delete"],
        _ if r.invoice() => vec!["edit", "mail", "remind", "pdf", "pay", "writeoff", "copy", "void", "delete"],
        "draft" => vec!["edit", "mail", "pdf", "convert", "mark_sent", "copy", "delete"],
        "accepted" => vec!["edit", "mail", "pdf", "convert", "back", "copy", "delete"],
        "declined" => vec!["edit", "mail", "pdf", "back", "copy", "delete"],
        "invoiced" => vec!["edit", "mail", "pdf", "copy", "delete"],
        _ => vec!["edit", "mail", "pdf", "convert", "accept", "decline", "copy", "delete"],
    };
    if r.writeoff > 0 {
        out.iter_mut().filter(|a| **a == "writeoff").for_each(|a| *a = "unwriteoff");
    }
    if !quote.is_null() {
        out.push("open_quote");
    }
    if !invoice.is_null() {
        out.push("open_invoice");
    }
    out
}

fn next(r: &Row, day: &str, invoice: &Value) -> Vec<&'static str> {
    match r.state(day) {
        "invoiced" if !invoice.is_null() => vec!["open_invoice"],
        "declined" => vec!["edit"],
        "accepted" => vec!["convert"],
        "expired" => vec!["extend", "convert"],
        "draft" => vec!["mail", "mark_sent"],
        "void" => vec!["unvoid"],
        "overdue" => vec!["remind", "pay"],
        "sent" if !r.invoice() => vec!["convert", "accept"],
        "sent" | "partial" | "due_today" => vec!["pay"],
        _ => vec![],
    }
}

fn empty_line() -> Value {
    json!({ "kind": "item", "item_id": null, "name": "", "description": "", "qty": "1", "unit": "", "rate": "0", "disc": "0", "disc_kind": "pct", "tax_id": null, "tax": null, "amount": "0" })
}

/// A form to begin with: empty, for a contact, from a quote, or as a copy.
pub fn new(x: &Cx, args: &Value) -> Rpc {
    let given = |k: &str| args[k].as_i64();
    let source = match given("from_quote").or(given("copy_of")) {
        Some(id) => Some(form(x, id)?.ok_or_else(|| user("error.gone"))?),
        None => None,
    };
    let from_quote = given("from_quote").is_some();
    let kind = match &source {
        Some(_) if from_quote => "invoice".to_string(),
        Some(doc) => s(doc, "kind"),
        None if s(args, "kind") == "quote" => "quote".into(),
        None => "invoice".into(),
    };
    let set = settings::load(x)?;
    let contact = match given("contact_id").or_else(|| source.as_ref()?["contact_id"].as_i64()) {
        Some(id) => people::contact(x, id)?,
        None => None,
    };
    let of = |k: &str| contact.as_ref().map(|c| s(c, k)).filter(|v| !v.is_empty());
    let defaults = &set["defaults"];
    let terms = if kind == "quote" { String::new() } else { of("terms").unwrap_or_else(|| s(defaults, "terms")) };
    let auto = set["numbers"][&kind]["auto"] != false;
    let day = x.today.as_str();
    let mut doc = json!({
        "id": null, "rev": 0, "kind": kind, "number": if auto { settings::next_number(x, &kind)? } else { String::new() }, "auto_number": auto, "ref": "", "date": day,
        "due": calc::due(day, &terms).unwrap_or_else(|| if kind == "quote" { String::new() } else { day.into() }), "terms": terms,
        "contact_id": contact.as_ref().map(|c| c["id"].clone()), "currency": of("currency").unwrap_or_else(|| s(&set, "currency")),
        "inclusive": false, "disc": "0", "disc_kind": "pct", "disc_after_tax": defaults["disc_after_tax"], "round_to": defaults["round_to"], "shipping": "0", "adjust_name": "", "adjust": "0",
        "note": defaults[format!("note_{kind}")], "conditions": defaults[format!("conditions_{kind}")], "status": "draft", "quote_id": null, "lines": [empty_line()], "files": [],
    });
    let Some(old) = source else { return Ok(doc) };
    for k in ["ref", "currency", "inclusive", "disc", "disc_kind", "disc_after_tax", "round_to", "shipping", "adjust_name", "adjust", "note", "conditions", "lines"] {
        doc[k] = old[k].clone();
    }
    if from_quote {
        doc["quote_id"] = old["id"].clone();
        return Ok(doc);
    }
    let (from, until) = (s(&old, "date"), s(&old, "due"));
    doc["terms"] = old["terms"].clone();
    doc["due"] = json!(if until.is_empty() { String::new() } else { calc::due(day, &s(&old, "terms")).unwrap_or_else(|| calc::add(day, days(&from, &until))) });
    Ok(doc)
}

/// Totals of a form that is being written.
pub fn sums(x: &Cx, args: &Value) -> Rpc {
    let mut doc = args["doc"].clone();
    people::fill_taxes(x, &mut doc)?;
    let digits = decimals(&s(&doc, "currency"));
    let totals = calc::totals(&doc, digits);
    let mut out = totals.json(digits);
    out["problems"] = json!(totals.problems);
    Ok(out)
}

/// What the same work was sold for before: this contact's first, then the newest.
pub fn past_rates(x: &Cx, args: &Value) -> Rpc {
    let (item, name, contact) = (args["item_id"].as_i64(), s(args, "name").to_lowercase(), args["contact_id"].as_i64());
    let mut seen = Map::new();
    let mut out = vec![];
    for past in past(x, contact)? {
        let same = (item.is_some() && past["item_id"].as_i64() == item) || (!name.is_empty() && s(&past, "name").to_lowercase() == name);
        let key = format!("{}|{}|{}", past["contact"], past["rate"], past["currency"]);
        if same && seen.insert(key, Value::Null).is_none() {
            out.push(json!({ "date": past["date"], "contact": past["contact"], "rate": past["rate"], "currency": past["currency"] }));
        }
    }
    out.truncate(5);
    Ok(json!({ "rows": out }))
}

/// Every rate used in a document that still stands, `first`'s before the others and new before old.
pub fn past(x: &Cx, first: Option<i64>) -> Out<Vec<Value>> {
    Ok(all(
        x.c,
        "SELECT l.item_id, l.name, l.unit, l.rate, l.tax_id, d.date, d.currency, d.contact_id, coalesce(c.name, ''), coalesce(c.company, '')
         FROM lines l JOIN docs d ON d.id = l.doc_id LEFT JOIN contacts c ON c.id = d.contact_id
         WHERE l.kind = 'item' AND d.status <> 'void' AND l.rate NOT IN ('', '0') ORDER BY d.contact_id IS NOT ?1, d.date DESC, d.id DESC",
        [first],
        |r| {
            let t = |i| r.get::<_, String>(i);
            let n = |i| r.get::<_, Option<i64>>(i);
            Ok(json!({ "item_id": n(0)?, "name": t(1)?, "unit": t(2)?, "rate": t(3)?, "tax_id": n(4)?, "date": t(5)?, "currency": t(6)?, "contact_id": n(7)?, "contact": label(&t(8)?, &t(9)?) }))
        },
    )?)
}
