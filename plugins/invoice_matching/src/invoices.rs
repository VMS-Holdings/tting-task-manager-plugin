//! One invoice: how the screen sees it, how it is saved, and what the person decides.
use crate::compare::{self, Found};
use crate::dates;
use crate::files;
use crate::list;
use crate::model::{self, Invoice, LINES_MAX, Limits, Line, crossed};
use crate::num::{self, Dec, money_text};
use crate::recheck::{self, Touch, event};
use crate::suppliers;
use crate::words;
use crate::world::{self, Fleet, World};
use plugin_kit::db::{all, count};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Map, Value, json};

/// Every field of the head a person can change, in the order of the screen.
pub const FIELDS: [&str; 19] = [
    "number", "supplier", "order_no", "bill_to", "issued", "received", "due", "terms", "currency", "rate", "rate_date", "subtotal", "tax", "total", "ship", "voyage", "account", "deliver_to", "note",
];

fn field(v: &Invoice, f: &str, base: &str) -> Value {
    let money = |n: Option<i64>| json!(n.map(|n| money_text(n.into(), &v.currency)));
    match f {
        "number" => json!(v.number), "supplier" => json!(v.supplier), "order_no" => json!(v.order_no), "bill_to" => json!(v.bill_to),
        "issued" => json!(v.issued), "received" => json!(v.received), "due" => json!(v.due), "terms" => json!(v.terms), "currency" => json!(v.currency),
        "rate" => json!(v.rate_into(base).map(|r| r.to_string())),
        "rate_date" => json!(if v.currency == base || v.rate.is_none() { None } else { v.rate_date.clone().or_else(|| v.issued.clone()) }),
        "subtotal" => money(v.subtotal), "tax" => money(v.tax), "total" => money(v.total), "ship" => json!(v.ship), "voyage" => json!(v.voyage),
        "account" => json!(v.account), "deliver_to" => json!(v.deliver_to), "mode" => json!(v.mode), _ => json!(v.note),
    }
}

pub fn line_json(l: &Line, currency: &str) -> Value {
    let dec = |d: Option<Dec>| d.map(|d| d.to_string());
    let money = |n: Option<i64>| n.map(|n| money_text(n.into(), currency));
    json!({ "id": l.id, "text": l.text, "part_no": l.part_no, "qty": dec(l.qty), "unit": l.unit, "price": dec(l.price), "discount": money(l.discount), "amount": money(l.net(currency)),
        "order_line": l.order_line, "hand": l.hand, "ship": l.ship, "voyage": l.voyage, "kind": l.kind, "origin": l.origin, "unsure": l.unsure })
}

fn lines_json(v: &Invoice, w: &World, f: &Found) -> Vec<Value> {
    let text = |d: Option<Dec>| d.map(|d| d.to_string());
    let on = |id: Option<i64>| id.and_then(|id| w.order.as_ref()?.line(id));
    let row = |(n, (l, s)): (usize, (&Line, &compare::Seen))| {
        let mut out = line_json(l, &v.currency);
        out["n"] = json!(n + 1);
        out["order"] = on(l.order_line).map_or(Value::Null, |o| order_line_json(o, &w.order.as_ref().map(|o| o.currency.clone()).unwrap_or_default()));
        out["billed_before"] = json!(text(s.billed_before));
        out["left"] = json!(text(s.left));
        out["diff"] = json!(s.diff.map(|d| money_text(d.into(), &v.currency)));
        out["percent"] = json!(text(s.percent));
        out["ok"] = json!(s.why.is_empty());
        out["why"] = json!(s.why);
        out["extra"] = json!(s.extra);
        out["maybe"] = match on(l.maybe_line) {
            Some(o) if l.order_line.is_none() => json!({ "line": o.id, "text": o.text, "why": l.maybe_why }),
            _ => Value::Null,
        };
        out["maybe_kind"] = json!(Some(&l.maybe_kind).filter(|k| !k.is_empty() && l.kind.is_empty()));
        out
    };
    v.lines.iter().zip(&f.lines).enumerate().map(row).collect()
}

pub fn order_line_json(o: &model::OrderLine, currency: &str) -> Value {
    let dec = |d: Option<Dec>| d.map(|d| d.to_string());
    json!({ "id": o.id, "text": o.text, "part_no": o.part_no, "qty": dec(o.qty), "unit": o.unit, "price": dec(o.price), "amount": o.net(currency).map(|n| money_text(n.into(), currency)), "received": dec(o.received) })
}

fn cost_json(f: &Found, base: &str) -> Vec<Value> {
    let money = |n: Option<i64>| n.map(|n| money_text(n.into(), base));
    let row = |x: &compare::CostSeen| {
        json!({ "id": x.id, "ship": x.ship, "voyage": x.voyage, "kind": x.key.2, "revised": money(x.revised), "before": money(x.id.map(|_| x.before)), "now": money(x.now), "left": money(x.left),
            "currency": base, "lines": x.lines, "missing": x.id.is_none() })
    };
    f.costs.iter().map(row).collect()
}

fn events_json(c: &Connection, id: i64) -> Out<Vec<Value>> {
    Ok(all(c, "SELECT id, at, who, what, field, was, now FROM events WHERE invoice_id = ?1 ORDER BY id DESC LIMIT 100", [id], |r| {
        let s = |i: usize| r.get::<_, String>(i);
        Ok(json!({ "id": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)?, "who": s(2)?, "what": s(3)?, "field": s(4)?, "was": s(5)?, "now": s(6)? }))
    })?)
}

/// The invoice as the contract has it, compared as things are now.
pub fn shown(c: &Connection, v: &Invoice, near: Option<&Value>) -> Rpc {
    let (limits, fleet) = (world::limits(c)?, Fleet::load(c)?);
    let (w, f) = recheck::look(c, v, &fleet, &limits)?;
    let base = &limits.base;
    let set: Map<String, Value> = FIELDS.iter().map(|k| ((*k).to_string(), field(v, k, base))).collect();
    let head: Vec<Value> = f.head.iter().map(|h| json!({ "field": h.field, "order": h.order, "invoice": h.invoice, "diff": h.diff, "percent": h.percent, "ok": h.ok })).collect();
    let left = compare::left_of(v, &w);
    let order_lines: Vec<Value> = w.order.iter().flat_map(|o| o.lines.iter().map(|l| (l, order_line_json(l, &o.currency)))).map(|(l, mut j)| {
        j["left"] = json!(left.get(&l.id).map(|d| d.to_string()));
        j
    }).collect();
    let supplier = match v.supplier_id {
        Some(id) => json!({ "id": id, "name": v.supplier, "is_new": suppliers::is_new(c, id)? }),
        None => Value::Null,
    };
    let notes: Vec<Value> = v.notes.iter().chain(&f.notes).map(model::Reason::json).collect();
    let decided = v.decided_at.map(|at| json!({ "at": at, "result": v.decided_result, "changed": v.decided_result.as_deref() != Some(f.result) }));
    let checked = f.account.checked.then(|| json!({ "at": v.account_at, "how": v.account_how }));
    let mut out = json!({
        "id": v.id, "rev": v.rev, "number": v.number, "supplier": supplier, "state": v.state, "result": f.result, "opinion": v.opinion, "decided": decided, "sample": v.sample,
        "reading": v.reading, "error": v.read_error, "read_by": v.read_by, "origin": v.origin, "unsure": v.unsure, "order_missing": f.order_missing, "mode": v.mode,
        "refund": f.notes.iter().any(|n| n.code == "refund"), "notes": notes, "cost": cost_json(&f, base), "files": files::of_invoice(c, v)?, "events": events_json(c, v.id)?,
        "dup": f.twin.as_ref().map(|(id, number, code)| json!({ "id": id, "number": number, "code": code })),
        "set": set, "order": w.order.as_ref().map(|o| json!({ "id": o.id, "number": o.number, "currency": o.currency })), "order_lines": order_lines,
        "base_total": f.base_total.map(|n| money_text(n.into(), base)), "days": v.due.as_deref().and_then(|d| dates::left(d, dates::today())),
        "reasons": f.reasons.iter().map(model::Reason::json).collect::<Vec<_>>(), "account": { "status": f.account.status, "was": f.account.was, "checked": checked },
        "head": head, "lines": lines_json(v, &w, &f), "matched": { "n": f.right(), "of": v.lines.len() }, "checks": compare::checks(v, &f),
        "prev": null, "next": null, "next_new": null,
    });
    if let Some(filter) = near {
        let (prev, next, next_new) = list::near(c, filter, v.id)?;
        out["prev"] = json!(prev);
        out["next"] = json!(next);
        out["next_new"] = json!(next_new);
    }
    Ok(out)
}

pub fn get(c: &Connection, args: &Value) -> Rpc {
    let v = model::get(c, args["id"].as_i64().unwrap_or_default())?;
    shown(c, &v, Some(&args["list"]))
}

fn answer(c: &Connection, id: i64) -> Rpc {
    Ok(json!({ "invoice": shown(c, &model::get(c, id)?, None)? }))
}

// ---------- saving ----------

/// A number of the line keeps the digits it was written with when the same number comes back.
fn kept(new: Option<Dec>, was: Option<Dec>) -> Option<Dec> {
    if new.is_some() && new == was { was } else { new }
}

pub fn is_kind(c: &Connection, kind: &str) -> Out<bool> {
    Ok(model::KINDS.contains(&kind) || count(c, "SELECT count(*) FROM kinds WHERE key = ?1", [kind])? > 0)
}

/// One line as the person or a tool wrote it.
fn line_of(c: &Connection, sent: &Value, was: Option<&Line>, v: &Invoice) -> Out<Line> {
    let s = |k: &str, max: usize| words::flat(sent[k].as_str().unwrap_or_default(), max);
    let raw = |k: &str| sent[k].as_str().map(String::from).or_else(|| sent[k].is_number().then(|| sent[k].to_string())).unwrap_or_default();
    let old = was.cloned().unwrap_or_default();
    let money = |k: &str| num::typed(&raw(k), |x| num::money(x, &v.currency));
    let mut l = Line {
        id: old.id, text: s("text", 500), part_no: s("part_no", 60), qty: kept(num::typed(&raw("qty"), |x| num::qty(x.value))?, old.qty), unit: s("unit", 20),
        price: kept(num::typed(&raw("price"), |x| num::price(x.value))?, old.price), discount: money("discount")?, amount: money("amount")?,
        order_line: old.order_line, hand: old.hand, ship: s("ship", 120), voyage: s("voyage", 60), kind: s("kind", 60), ..old.clone()
    };
    if !l.kind.is_empty() && !is_kind(c, &l.kind)? {
        return Err(user("error.kind"));
    }
    // The amount the screen got was worked out here, not written on the invoice.
    if old.id > 0 && old.amount.is_none() && l.amount.is_some() && l.amount == old.net(&v.currency) {
        l.amount = None;
    }
    if let Some(hand) = sent["hand"].as_bool() {
        l.hand = hand;
        l.order_line = if hand { sent["order_line"].as_i64() } else { None };
    }
    Ok(l)
}

/// What is told apart when a line was changed. The rest of a line is worked out.
fn told(l: &Line) -> impl PartialEq {
    let texts = [l.text.clone(), l.part_no.clone(), l.unit.clone(), l.ship.clone(), l.voyage.clone(), l.kind.clone()];
    (l.id, texts, l.qty, l.price, l.discount, l.amount, if l.hand { Some(l.order_line) } else { None })
}

pub fn put_money(v: &mut Invoice, f: &str, n: Option<i64>) {
    match f {
        "subtotal" => v.subtotal = n,
        "tax" => v.tax = n,
        _ => v.total = n,
    }
}

/// Puts one field as a person wrote it.
fn put_field(v: &mut Invoice, f: &str, text: &str, order: Option<dates::Order>) -> Out<()> {
    let day = |t: &str| dates::typed(t, order);
    match f {
        "number" => v.number = words::flat(text, 60),
        "order_no" => v.order_no = words::flat(text, 60),
        "bill_to" => v.bill_to = words::flat(text, 200),
        "ship" => v.ship = words::flat(text, 120),
        "voyage" => v.voyage = words::flat(text, 60),
        "account" => {
            let new = words::flat(text, 80);
            if words::account_key(&new) != words::account_key(&v.account) {
                (v.account_ok, v.account_how, v.account_at) = (String::new(), String::new(), None);
            }
            v.account = new;
        }
        "deliver_to" => v.deliver_to = words::flat(text, 300),
        "note" => v.note = words::clip(text, 2000),
        "issued" => v.issued = day(text)?,
        "received" => v.received = day(text)?.ok_or_else(|| user("error.date"))?,
        "due" => v.due = day(text)?,
        "rate_date" => v.rate_date = day(text)?,
        "terms" => v.terms = suppliers::terms(text)?,
        "rate" => v.rate = if text.trim().is_empty() { None } else { Some(num::read(text).and_then(|x| num::rate(x.value)).ok_or_else(|| user("error.rate"))?) },
        "subtotal" | "tax" | "total" => {
            let cur = v.currency.clone();
            put_money(v, f, num::typed(text, |x| num::money(x, &cur))?);
        }
        _ => {}
    }
    Ok(())
}

/// Amounts are kept in the smallest unit, and that is another one in another currency.
pub fn recurrency(v: &mut Invoice, new: &str) {
    let (from, to) = (v.currency.clone(), num::digits(new));
    let moved = |n: Option<i64>| n.and_then(|n| i64::try_from(num::money_dec(n.into(), &from).minor(to)?).ok());
    (v.subtotal, v.tax, v.total) = (moved(v.subtotal), moved(v.tax), moved(v.total));
    for l in &mut v.lines {
        (l.discount, l.amount) = (moved(l.discount), moved(l.amount));
    }
    (v.currency, v.rate, v.rate_date) = (new.into(), None, None);
}

/// What follows from other fields as long as nobody wrote it: the due date, and what this supplier's invoices always have.
pub fn settle(c: &Connection, v: &mut Invoice) -> Out<()> {
    let written = |v: &Invoice, f: &str| v.touched.iter().any(|t| t == f);
    if let Some(s) = v.supplier_id.map(|id| suppliers::find(c, id)).transpose()?.flatten() {
        if v.currency.is_empty() && !written(v, "currency") && let Some(cur) = s.currency {
            recurrency(v, &cur);
            v.origin.insert("currency".into(), "memory".into());
        }
        if v.terms.is_empty() && !written(v, "terms") && let Some(t) = s.terms {
            v.terms = t;
            v.origin.insert("terms".into(), "memory".into());
        }
        if v.mode == "cost" && v.lines.iter().any(|l| l.kind.is_empty()) {
            let known = all(c, "SELECT from_key, to_key FROM memories WHERE supplier_id = ?1 AND what = 'kind'", [s.id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            for l in v.lines.iter_mut().filter(|l| l.kind.is_empty()) {
                if let Some((_, kind)) = known.iter().find(|(from, _)| *from == words::text_key(&l.text)) {
                    l.kind.clone_from(kind);
                    l.origin = "memory".into();
                }
            }
        }
    }
    let worked_out = v.origin.get("due").is_some_and(|o| o == "rule");
    if !written(v, "due") && (v.due.is_none() || worked_out) {
        v.due = v.issued.as_deref().and_then(|d| dates::due(d, &v.terms));
        if v.due.is_some() {
            v.origin.insert("due".into(), "rule".into());
        } else {
            v.origin.remove("due");
        }
    }
    Ok(())
}

/// Finds the copy of the order by its number, unless a person chose one.
pub fn link(c: &Connection, v: &mut Invoice) -> Out<()> {
    if v.mode != "order" {
        (v.order_id, v.order_hand) = (None, false);
    } else if !v.order_hand {
        v.order_id = world::order_by_number(c, &v.order_no, v.supplier_id, v.sample)?;
    }
    Ok(())
}

pub fn say_linked(c: &Connection, id: i64, was: Option<i64>, now: Option<i64>, who: &str) -> Out<()> {
    if was != now {
        match now.map(|o| model::order(c, o)).transpose()?.flatten() {
            Some(o) => event(c, id, who, "linked", "", "", &o.number)?,
            None => event(c, id, who, "unlinked", "", "", "")?,
        }
    }
    Ok(())
}

struct Changed {
    field: &'static str,
    was: Value,
    now: Value,
}

/// Puts the sent fields into `v` and says which of them are new.
fn put_fields(c: &Connection, v: &mut Invoice, set: &Map<String, Value>, base: &str) -> Out<Vec<Changed>> {
    let text = |f: &str| set.get(f).map(|x| x.as_str().map_or_else(|| if x.is_null() { String::new() } else { x.to_string() }, String::from));
    let before = v.clone();
    if let Some(mode) = text("mode") {
        v.mode = if mode == "cost" { "cost".into() } else { "order".into() };
    }
    if let Some(cur) = text("currency") {
        let cur = suppliers::currency(&cur)?;
        if cur != v.currency {
            recurrency(v, &cur);
        }
    }
    if let Some(name) = text("supplier") {
        v.supplier_id = suppliers::ensure(c, &name, v.sample)?;
        v.supplier = v.supplier_id.map(|id| suppliers::get(c, id)).transpose()?.map(|s| s.name).unwrap_or_default();
    }
    let order = v.supplier_id.map(|id| suppliers::get(c, id)).transpose()?.and_then(|s| dates::Order::of(&s.date_order?));
    for f in FIELDS {
        if let Some(t) = text(f)
            && !["currency", "supplier"].contains(&f)
        {
            put_field(v, f, &t, order)?;
        }
    }
    if v.currency == base {
        (v.rate, v.rate_date) = (None, None);
    }
    Ok(FIELDS.into_iter().chain(["mode"]).filter(|f| set.contains_key(*f)).map(|f| Changed { field: f, was: field(&before, f, base), now: field(v, f, base) }).filter(|x| x.was != x.now).collect())
}

/// Puts the sent lines into `v`. `true` when anything about them is new.
fn put_lines(c: &Connection, v: &mut Invoice, sent: &[Value], had: &Invoice) -> Out<bool> {
    if sent.len() > LINES_MAX {
        return Err(user("error.too_many_lines"));
    }
    let mut lines = vec![];
    for one in sent {
        let was = one["id"].as_i64().and_then(|id| v.lines.iter().find(|l| l.id == id));
        let mut l = line_of(c, one, was, v)?;
        if lines.iter().any(|x: &Line| x.id == l.id) {
            l.id = 0;
        }
        if was.is_none_or(|was| told(was) != told(&l)) {
            l.origin = String::new();
            l.unsure.clear();
        }
        lines.push(l);
    }
    let changed = had.lines.len() != lines.len() || had.lines.iter().zip(&lines).any(|(a, b)| told(a) != told(b));
    v.lines = lines;
    Ok(changed)
}

/// What a correction teaches about the supplier.
fn learn(c: &Connection, was: &Invoice, v: &Invoice, changed: &[Changed]) -> Out<()> {
    let Some(id) = v.supplier_id else { return Ok(()) };
    let s = suppliers::get(c, id)?;
    for x in changed {
        let now = x.now.as_str().unwrap_or_default();
        let read = !was.read_by.is_empty() && was.origin.contains_key(x.field);
        match x.field {
            "currency" if !now.is_empty() && read => suppliers::learn(c, id, "currency", now)?,
            "terms" if !now.is_empty() && read => suppliers::learn(c, id, "terms", now)?,
            "issued" if read && was.notes.iter().any(|n| n.code == "date_order") => {
                // The same digits, the other way around.
                let swapped = |d: &str| d.get(..4).zip(d.get(5..7)).zip(d.get(8..10)).map(|((y, m), d)| format!("{y}-{d}-{m}"));
                if x.was.as_str().and_then(swapped).as_deref() == Some(now) {
                    let order = if s.date_order.as_deref() == Some("mdy") { "dmy" } else { "mdy" };
                    suppliers::learn(c, id, "date_order", order)?;
                }
            }
            _ => {}
        }
    }
    let order = v.order_id.map(|o| model::order(c, o)).transpose()?.flatten();
    for l in &v.lines {
        let old = was.lines.iter().find(|x| x.id == l.id);
        if !l.kind.is_empty() && old.is_none_or(|o| o.kind != l.kind) {
            suppliers::remember(c, id, "kind", &l.text, &l.kind, &l.kind)?;
        }
        if l.hand && old.is_none_or(|o| (o.hand, o.order_line) != (true, l.order_line)) {
            let to = l.order_line.and_then(|x| order.as_ref()?.line(x)).map(|x| x.text.clone()).unwrap_or_default();
            suppliers::remember(c, id, "pair", &l.text, &words::text_key(&to), &to)?;
        }
    }
    Ok(())
}

/// The order a person chose. `null` takes it away, and it is not looked for again.
fn choose(c: &Connection, v: &mut Invoice, order: &Value) -> Out<()> {
    v.order_hand = true;
    v.order_id = order.as_i64();
    if let Some(id) = v.order_id {
        let o = model::order(c, id)?.filter(|o| o.sample == v.sample).ok_or_else(|| user("error.not_there"))?;
        v.mode = "order".into();
        if v.order_no.is_empty() {
            v.order_no = o.number;
        }
    }
    Ok(())
}

/// Saves what was changed, and nothing else. `dry` is for the caller: it takes the transaction back.
pub fn save(c: &Connection, args: &Value, who: &str) -> Rpc {
    let limits = world::limits(c)?;
    let id = args["id"].as_i64();
    let was = match id {
        Some(id) => match model::find(c, id)? {
            Some(v) => v,
            None => return Ok(json!({ "gone": true })),
        },
        None => Invoice::new(false, &dates::iso(dates::today())),
    };
    if was.decided() {
        return Ok(json!({ "locked": was.state }));
    }
    let empty = Map::new();
    let set = args["set"].as_object().unwrap_or(&empty);
    let mut v = was.clone();
    let opened = args["rev"].as_i64().unwrap_or(was.rev);
    let changed = put_fields(c, &mut v, set, &limits.base)?;
    let mut had = was.clone();
    if v.currency != had.currency {
        recurrency(&mut had, &v.currency);
    }
    let lines = match args["lines"].as_array() {
        Some(sent) => put_lines(c, &mut v, sent, &had)?,
        None => false,
    };
    let mut conflict: Vec<Value> = changed.iter().filter(|x| crossed(&was.revs, x.field, opened)).map(|x| json!({ "field": x.field, "now": x.was, "mine": x.now })).collect();
    if lines && crossed(&was.revs, "lines", opened) {
        let all = |v: &Invoice| v.lines.iter().map(|l| line_json(l, &v.currency)).collect::<Vec<_>>();
        conflict.push(json!({ "field": "lines", "now": all(&was), "mine": all(&v) }));
    }
    if !conflict.is_empty() && args["force"] != true {
        return Ok(json!({ "conflict": conflict, "rev": was.rev }));
    }
    let touch = Touch { invoices: id.into_iter().collect(), ..Touch::default() };
    let id = recheck::around(c, touch, |c| {
        let id = keep(c, &was, &mut v, &changed, lines, args.get("order_id"), &limits, who)?;
        Ok((id, Touch::invoice(id)))
    })?;
    answer(c, id)
}

/// The writing half of `save`.
#[allow(clippy::too_many_arguments)]
fn keep(c: &Connection, was: &Invoice, v: &mut Invoice, changed: &[Changed], lines: bool, order: Option<&Value>, limits: &Limits, who: &str) -> Out<i64> {
    v.rev = if was.id == 0 { 1 } else { was.rev + 1 };
    for x in changed {
        v.revs.insert(x.field.into(), v.rev);
        v.origin.remove(x.field);
        v.unsure.retain(|f| f != x.field);
        v.touched.retain(|f| f != x.field);
        // An empty due date is worked out from the terms again.
        if x.field != "due" || !x.now.is_null() {
            v.touched.push(x.field.into());
        }
        if x.field == "issued" {
            v.notes.retain(|n| n.code != "date_order");
        }
    }
    if lines {
        v.revs.insert("lines".into(), v.rev);
        if !v.touched.iter().any(|f| f == "lines") {
            v.touched.push("lines".into());
        }
    }
    if changed.iter().any(|x| x.field == "order_no" || x.field == "mode") {
        v.order_hand = false;
    }
    link(c, v)?;
    if let Some(order) = order {
        choose(c, v, order)?;
    }
    settle(c, v)?;
    if v.currency == limits.base {
        (v.rate, v.rate_date) = (None, None);
    }
    recheck::pair(c, v)?;
    model::put(c, v)?;
    learn(c, was, v, changed)?;
    if was.supplier_id != v.supplier_id {
        suppliers::sweep(c, was.supplier_id)?;
    }
    if was.id == 0 {
        event(c, v.id, who, "added", "", "", "")?;
    } else {
        let text = |x: &Value| x.as_str().unwrap_or_default().to_string();
        for x in changed {
            event(c, v.id, who, "changed", x.field, &text(&x.was), &text(&x.now))?;
        }
        if lines {
            event(c, v.id, who, "lines", "lines", "", "")?;
        }
    }
    say_linked(c, v.id, was.order_id, v.order_id, if order.is_some() { who } else { "plugin" })?;
    Ok(v.id)
}

// ---------- deciding ----------

/// Why this cannot be decided so, by the key of the message.
pub fn why_not(v: &Invoice, f: &Found, state: &str, opinion: &str) -> Option<&'static str> {
    if state == "approved" {
        if v.is_reading() {
            return Some("error.reading");
        }
        if f.result == "stop" {
            return Some("error.stopped");
        }
        if f.missing() {
            return Some("error.missing");
        }
    }
    (opinion.trim().is_empty() && (state == "rejected" || (state == "approved" && f.result != "ok"))).then_some("error.opinion")
}

pub fn found(c: &Connection, v: &Invoice) -> Out<(World, Found)> {
    recheck::look(c, v, &Fleet::load(c)?, &world::limits(c)?)
}

pub fn decide(c: &Connection, args: &Value, who: &str) -> Rpc {
    let mut v = model::get(c, args["id"].as_i64().unwrap_or_default())?;
    if v.decided() {
        return Err(user("error.locked"));
    }
    let state = args["state"].as_str().unwrap_or_default();
    if !["hold", "rejected", "approved"].contains(&state) {
        return Err(user("error.failed"));
    }
    let (_, f) = found(c, &v)?;
    let total = field(&v, "total", "");
    let seen = &args["seen"];
    if (seen["result"].is_string() && seen["result"] != f.result) || seen.get("total").is_some_and(|t| *t != total) {
        return Ok(json!({ "changed": shown(c, &v, None)? }));
    }
    let opinion = words::clip(args["opinion"].as_str().unwrap_or_default(), 2000);
    if let Some(why) = why_not(&v, &f, state, &opinion) {
        return Err(user(why));
    }
    let was = std::mem::replace(&mut v.state, state.into());
    (v.decided_at, v.decided_result, v.opinion) = (Some(plugin_kit::now_ms()), Some(f.result.into()), opinion.clone());
    let approved = state == "approved";
    let touch = Touch { suppliers: v.supplier_id.filter(|_| approved && !v.account.is_empty()).into_iter().collect(), ..Touch::invoice(v.id) };
    let id = v.id;
    recheck::around(c, touch, |c| {
        v.rev += 1;
        model::put(c, &mut v)?;
        event(c, id, who, "state", "state", &was, state)?;
        if !opinion.is_empty() {
            event(c, id, who, "changed", "opinion", "", &opinion)?;
        }
        if let (true, Some(s)) = (approved, v.supplier_id) {
            suppliers::trust(c, s, &v.account, &v.account_how)?;
        }
        Ok(((), Touch::default()))
    })?;
    answer(c, id)
}

pub fn reopen(c: &Connection, id: i64, who: &str) -> Rpc {
    let mut v = model::get(c, id)?;
    if v.state == "new" {
        return answer(c, id);
    }
    let taught = v.supplier_id.zip(v.decided_at).filter(|_| v.state == "approved" && !v.account.is_empty());
    let touch = Touch { suppliers: taught.iter().map(|t| t.0).collect(), ..Touch::invoice(id) };
    recheck::around(c, touch, |c| {
        event(c, id, who, "reopened", "state", &v.state, "new")?;
        (v.state, v.opinion, v.decided_at, v.decided_result) = ("new".into(), String::new(), None, None);
        v.rev += 1;
        // The order may have changed while the invoice was closed.
        link(c, &mut v)?;
        recheck::pair(c, &mut v)?;
        model::put(c, &mut v)?;
        if let Some((s, at)) = taught {
            suppliers::distrust(c, s, &v.account, at)?;
        }
        Ok(((), Touch::default()))
    })?;
    answer(c, id)
}

/// The person checked that the new account is really the supplier's.
pub fn account(c: &Connection, id: i64, how: &str, who: &str) -> Rpc {
    let mut v = model::get(c, id)?;
    if v.decided() {
        return Err(user("error.locked"));
    }
    let how = words::flat(how, 500);
    if how.is_empty() {
        return Err(user("error.how"));
    }
    if v.account.is_empty() {
        return Err(user("error.not_there"));
    }
    recheck::around(c, Touch::invoice(id), |c| {
        (v.account_ok, v.account_how, v.account_at) = (v.account.clone(), how.clone(), Some(plugin_kit::now_ms()));
        v.rev += 1;
        model::put(c, &mut v)?;
        event(c, id, who, "account", "account", "", &how)?;
        Ok(((), Touch::default()))
    })?;
    answer(c, id)
}

/// Takes a suggestion of AI, or throws it away.
pub fn maybe(c: &Connection, args: &Value, who: &str) -> Rpc {
    let id = args["id"].as_i64().unwrap_or_default();
    let was = model::get(c, id)?;
    if was.decided() {
        return Err(user("error.locked"));
    }
    let (line, yes, pair) = (args["line"].as_i64(), args["yes"] != false, args["what"] == "pair");
    let mut v = was.clone();
    let mut n = 0;
    for l in v.lines.iter_mut().filter(|l| line.is_none_or(|id| l.id == id)) {
        if pair && let Some(on) = l.maybe_line.take() {
            l.maybe_why.clear();
            n += 1;
            if yes {
                (l.order_line, l.hand) = (Some(on), true);
            }
        } else if !pair && !l.maybe_kind.is_empty() {
            let kind = std::mem::take(&mut l.maybe_kind);
            n += 1;
            if yes && l.kind.is_empty() {
                l.kind = kind;
            }
        }
    }
    if n > 0 {
        recheck::around(c, Touch::invoice(id), |c| {
            v.rev += 1;
            if yes {
                v.revs.insert("lines".into(), v.rev);
                event(c, id, who, "lines", "lines", "", "")?;
            }
            recheck::pair(c, &mut v)?;
            model::put(c, &mut v)?;
            if yes {
                learn(c, &was, &v, &[])?;
            }
            Ok(((), Touch::default()))
        })?;
    }
    answer(c, id)
}

pub fn deletable(c: &Connection, id: i64) -> Out<Invoice> {
    let v = model::get(c, id)?;
    if v.state == "approved" { Err(user("error.approved_first")) } else { Ok(v) }
}

pub fn delete(c: &Connection, id: i64, data: &std::path::Path) -> Rpc {
    let v = deletable(c, id)?;
    let paths = files::paths(c, "invoice_id", id)?;
    recheck::around(c, Touch::invoice(id), |c| {
        c.execute("DELETE FROM invoices WHERE id = ?1", [id])?;
        suppliers::sweep(c, v.supplier_id)?;
        Ok(((), Touch::default()))
    })?;
    files::remove(c, data, &paths)?;
    Ok(json!({}))
}
