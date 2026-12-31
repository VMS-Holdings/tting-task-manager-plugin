//! Orders: from a draft to what has come and what is billed.
mod catalog;
pub mod field;
mod lines;
pub mod list;
mod merge;
mod paper;

use crate::cx::{Cx, id_of, ids_of, text_of};
use crate::{calc, dates, receipts, undo, vendors};
pub use catalog::{cards_into, scopes};
use field::{Found, held, put, raw, stored};
pub use lines::{BILLED, Line, MOST_LINES, MOST_QTY, RECEIVED, of as lines_of, one as line};
use lines::add_item;
pub use paper::matched;
use plugin_kit::rpc::{Out, Rpc, not_found, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{db, now_ms};

pub fn call(cx: &Cx, method: &str, a: &Value) -> Rpc {
    match method {
        "orders.summary" => list::summary(cx),
        "orders.list" => list::list(cx, a),
        "orders.calendar" => list::calendar(cx, a),
        "orders.get" => answer(cx, id_of(a, "id")?),
        "orders.prices" => paper::prices(cx, a),
        "orders.merge_plan" => merge::plan(cx, a),
        "orders.merge" => merge::merge(cx, a),
        "orders.create" => new(cx, a),
        "orders.set" => set(cx, a),
        "orders.confirm" => each(cx, a, true, |id| confirm(cx, id)),
        "orders.cancel" => each(cx, a, true, |id| cancel(cx, id)),
        "orders.reopen" => each(cx, a, true, |id| reopen(cx, id)),
        "orders.sent" => each(cx, a, true, |id| sent(cx, id)),
        "orders.copy" => copies(cx, a),
        "orders.delete" => each(cx, a, false, |id| delete(cx, id)),
        "orders.ack" => ack(cx, a),
        "orders.approve" => approve(cx, a),
        "orders.reject" => reject(cx, a),
        "orders.lock" => lock(cx, a),
        "catalog.get" => catalog::get(cx, a),
        "catalog.set" => catalog::set(cx, a),
        "catalog.add_all" => catalog::add_all(cx, a),
        "catalog.keep" => catalog::keep(cx, a),
        "lines.add" => lines::add(cx, a),
        "lines.set" => lines::set(cx, a),
        "lines.move" => lines::shift(cx, a),
        "lines.delete" => lines::delete(cx, a),
        _ => Err(not_found(method)),
    }
}

#[derive(Clone, Debug)]
pub struct Order {
    pub id: i64,
    pub number: String,
    pub vendor_id: i64,
    pub state: String,
    pub deadline: String,
    pub arrival: String,
    pub locked: bool,
    pub sample: bool,
    pub total: i64,
    pub approved_by: String,
    pub ack_day: String,
}

pub fn load(c: &Connection, id: i64) -> Out<Order> {
    db::one(c, "SELECT id, number, vendor_id, state, deadline, arrival, locked, sample, total, approved_by, ack_day FROM orders WHERE id = ?1", [id], |r| {
        Ok(Order { id: r.get(0)?, number: r.get(1)?, vendor_id: r.get(2)?, state: r.get(3)?, deadline: r.get(4)?, arrival: r.get(5)?, locked: r.get(6)?, sample: r.get(7)?, total: r.get(8)?, approved_by: r.get(9)?, ack_day: r.get(10)? })
    })?
    .ok_or_else(|| user("error.gone"))
}

impl Order {
    pub fn confirmed(&self) -> bool {
        self.state == "order"
    }

    /// It is a request for a quote: nothing is agreed on yet.
    fn quote(&self) -> bool {
        self.state == "draft" || self.state == "sent"
    }

    pub fn changeable(&self) -> Out<()> {
        match self.state.as_str() {
            "cancelled" => Err(user("error.order_cancelled")),
            _ if self.locked => Err(user("error.locked")),
            _ => Ok(()),
        }
    }

    /// The day from which the days of delivery are counted.
    fn starts(&self, cx: &Cx) -> chrono::NaiveDate {
        let day = dates::parse(&self.deadline).unwrap_or(cx.today);
        if self.confirmed() { day.max(cx.today) } else { day }
    }
}

pub fn answer(cx: &Cx, id: i64) -> Rpc {
    Ok(json!({ "order": paper::get(cx, id)? }))
}

/// A new document. An id can come back after its document was taken back, and must not find the history of that one.
pub fn born(cx: &Cx, doc: &str, id: i64) -> Out<()> {
    forget(cx, doc, id)?;
    cx.log(doc, id, "made", "", "", "", "")
}

pub fn forget(cx: &Cx, doc: &str, id: i64) -> Out<()> {
    cx.c.execute("DELETE FROM history WHERE doc = ?1 AND doc_id = ?2", params![doc, id])?;
    Ok(())
}

/// Counts everything an order shows from its lines, receipts and bills. Whatever changes one of them calls it.
pub fn refresh(cx: &Cx, id: i64) -> Out<()> {
    let order = load(cx.c, id)?;
    let digits = cx.digits()?;
    let lines: Vec<Line> = lines_of(cx.c, id)?.into_iter().filter(|l| l.kind == "item").collect();
    let amounts = lines.iter().map(|l| Ok((l.tax, l.amount(digits)?))).collect::<Out<Vec<_>>>()?;
    let rates = calc::by_rate(&amounts)?;
    let net = calc::add(rates.iter().map(|r| r.1))?;
    let tax = calc::add(rates.iter().map(|r| r.2))?;
    let due: Option<String> = db::one(cx.c, "SELECT due FROM receipts WHERE order_id = ?1 AND state = 'open'", [id], |r| r.get(0))?;
    let (mut received, mut billed) = ("", "");
    if order.confirmed() {
        received = if !lines.iter().any(|l| l.received > 0) {
            "none"
        } else if lines.iter().all(|l| l.received >= l.qty) {
            "all"
        } else if due.is_some() {
            "part"
        } else {
            "closed"
        };
        billed = if lines.iter().any(|l| l.to_bill() != 0) {
            "waiting"
        } else if db::count(cx.c, &format!("SELECT count(*) {}", paper::BILLS), [id])? > 0 {
            "all"
        } else {
            "nothing"
        };
    }
    let arrival = lines.iter().filter(|l| l.qty > 0).map(|l| l.arrival.as_str()).filter(|d| !d.is_empty()).min().unwrap_or(&order.arrival);
    cx.c.execute(
        "UPDATE orders SET net = ?2, tax = ?3, total = ?4, received = ?5, billed = ?6, due = ?7, arrival = ?8, rev = rev + 1 WHERE id = ?1",
        params![id, net, tax, calc::add([net, tax])?, received, billed, if order.confirmed() { due.unwrap_or_default() } else { String::new() }, arrival],
    )?;
    Ok(())
}

/// An empty order with what the vendor and the settings fill in.
pub fn create(cx: &Cx, vendor_id: i64, auto: bool) -> Out<i64> {
    let (terms, sample): (String, bool) =
        db::one(cx.c, "SELECT terms, sample FROM vendors WHERE id = ?1", [vendor_id], |r| Ok((r.get(0)?, r.get(1)?)))?.ok_or_else(|| user("error.gone"))?;
    let own = cx.own()?;
    cx.c.execute(
        "INSERT INTO orders (number, vendor_id, deadline, created_at, ship_to, terms, buyer, auto, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![format!("P{:05}", cx.next("order")?), vendor_id, cx.day(), now_ms(), own.ship_to, terms, own.me, auto, sample],
    )?;
    let id = cx.c.last_insert_rowid();
    born(cx, "order", id)?;
    Ok(id)
}

const HEAD: [&str; 10] = ["vendor_ref", "deadline", "ship_to", "terms", "buyer", "note", "origin", "star", "arrival", "vendor_id"];

fn new(cx: &Cx, a: &Value) -> Rpc {
    let vendor = a["vendor_id"].as_i64().ok_or_else(|| user("error.vendor_needed"))?;
    let id = create(cx, vendor, false)?;
    for line in a["lines"].as_array().into_iter().flatten() {
        let order = load(cx.c, id)?;
        let line_id = add_item(cx, &order, id_of(line, "item_id")?, lines::qty_of(&line["qty"])?, None)?;
        if !line["price"].is_null() {
            lines::own_price(cx, line_id, lines::price_of(&line["price"])?)?;
        }
    }
    for name in HEAD.iter().filter(|name| **name != "vendor_id" && !a[**name].is_null()) {
        put_head(cx, &load(cx.c, id)?, name, &head(cx, name, &a[*name])?)?;
    }
    refresh(cx, id)?;
    db::bump(cx.c)?;
    answer(cx, id)
}

/// A value for the head of an order as it is stored.
fn head(cx: &Cx, name: &str, v: &Value) -> Rpc {
    Ok(match name {
        "vendor_id" => json!(v.as_i64().ok_or_else(|| user("error.vendor_needed"))?),
        "deadline" => json!(dates::text(dates::need(v.as_str().unwrap_or_default())?)),
        "arrival" => json!(dates::or_none(v.as_str().unwrap_or_default())?),
        "vendor_ref" | "buyer" => json!(text_of(v, 120)?),
        "ship_to" => json!(text_of(v, 500)?),
        "origin" => json!(text_of(v, 200)?),
        "note" => json!(text_of(v, 2_000)?),
        "terms" => terms_of(cx, v)?,
        "star" => field::yes_or_no(v)?,
        _ => return Err(field::unknown(name)),
    })
}

pub fn terms_of(_: &Cx, v: &Value) -> Rpc {
    let terms = text_of(v, 40)?;
    if dates::good_terms(&terms) { Ok(json!(terms)) } else { Err(user("error.terms")) }
}

/// Writes one field of the head and what follows from it.
fn put_head(cx: &Cx, order: &Order, name: &str, v: &Value) -> Out<()> {
    if name == "vendor_id" {
        let to = v.as_i64().unwrap_or(0);
        if !order.quote() {
            return Err(user("error.vendor_fixed"));
        }
        let sample = vendors::sample_of(cx.c, "vendors", to)?;
        if sample != order.sample && !lines_of(cx.c, order.id)?.is_empty() {
            return Err(user("error.sample_mixed"));
        }
        let terms = |id: i64| stored(cx.c, "vendors", "id", "terms", id);
        if stored(cx.c, "orders", "id", "terms", order.id)? == terms(order.vendor_id)? {
            put(cx.c, "orders", "id", "terms", order.id, &terms(to)?)?;
        }
        put(cx.c, "orders", "id", "sample", order.id, &json!(i64::from(sample)))?;
    }
    put(cx.c, "orders", "id", name, order.id, v)?;
    match name {
        "vendor_id" | "deadline" if !order.confirmed() => lines::refill_all(cx, order.id)?,
        "arrival" => lines::arrive(cx, order, v.as_str().unwrap_or_default())?,
        _ => {}
    }
    Ok(())
}

fn set(cx: &Cx, a: &Value) -> Rpc {
    let order = load(cx.c, id_of(a, "id")?)?;
    let name = a["field"].as_str().unwrap_or_default();
    let value = head(cx, name, &a["value"])?;
    let now = stored(cx.c, "orders", "id", name, order.id)?;
    match held(a, name, &now, &value) {
        Found::Same => return answer(cx, order.id),
        Found::Clash(told) => return Ok(told),
        Found::New => {}
    }
    if name != "star" {
        order.changeable()?;
    }
    let named = |v: &Value| -> Out<String> {
        let name = if name == "vendor_id" { &stored(cx.c, "vendors", "id", "name", v.as_i64().unwrap_or(0))? } else { v };
        Ok(raw(name))
    };
    let (was, new) = (named(&now)?, named(&value)?);
    put_head(cx, &order, name, &value)?;
    cx.log("order", order.id, "changed", name, &was, &new, "")?;
    refresh(cx, order.id)?;
    db::bump(cx.c)?;
    answer(cx, order.id)
}

/// Changes an order, counts it anew and remembers how it was. A confirmed order that reaches the amount for an approval by this is
/// left as it was, until the name of who approves it comes along as `approver`.
pub fn change(cx: &Cx, id: i64, a: &Value, work: impl FnOnce(&Order) -> Out<Option<i64>>) -> Rpc {
    let was = load(cx.c, id)?;
    was.changeable()?;
    let before = undo::before(cx.c, &undo::of_order(cx.c, id)?)?;
    cx.c.execute_batch("SAVEPOINT change")?;
    let line_id = match work(&was).and_then(|line| refresh(cx, id).map(|()| line)) {
        Ok(line) => line,
        Err(why) => {
            cx.c.execute_batch("ROLLBACK TO change; RELEASE change")?;
            return Err(why);
        }
    };
    let total = load(cx.c, id)?.total;
    let from = cx.own()?.approve_from;
    if was.confirmed() && was.approved_by.is_empty() && from.is_some_and(|from| was.total < from && total >= from) {
        let by = text_of(&a["approver"], 120)?;
        if by.is_empty() {
            cx.c.execute_batch("ROLLBACK TO change; RELEASE change")?;
            return Ok(json!({ "needs_approval": true, "total": total }));
        }
        approved(cx, id, &by)?;
    }
    cx.c.execute_batch("RELEASE change")?;
    db::bump(cx.c)?;
    let mut out = answer(cx, id)?;
    out["undo"] = json!(undo::keep(cx.c, before, &undo::of_order(cx.c, id)?)?);
    if let Some(line) = line_id {
        out["line_id"] = json!(line);
    }
    Ok(out)
}

fn approved(cx: &Cx, id: i64, by: &str) -> Out<()> {
    cx.c.execute("UPDATE orders SET approved_by = ?2, approved_at = ?3 WHERE id = ?1", params![id, by, now_ms()])?;
    cx.log("order", id, "changed", "approved_by", "", by, "")
}

/// Does one thing to each order. Of several, those that refuse are told and the others are done; a single one that refuses is an error.
/// `work` tells whether it changed anything.
fn each(cx: &Cx, a: &Value, can_undo: bool, work: impl Fn(i64) -> Out<bool>) -> Rpc {
    let ids = ids_of(a, "ids", 100)?;
    let scopes = || ids.iter().map(|id| undo::of_order(cx.c, *id)).collect::<Out<Vec<_>>>().map(|all| all.concat());
    let before = undo::before(cx.c, &scopes()?)?;
    let (done, refused, changed) = one_by_one(cx, &ids, work)?;
    let mut out = json!({ "done": done, "refused": refused });
    if changed {
        db::bump(cx.c)?;
        if can_undo {
            out["undo"] = json!(undo::keep(cx.c, before, &scopes()?)?);
        }
    }
    if let ([id], true) = (&ids[..], can_undo) {
        out["order"] = paper::get(cx, *id)?;
    }
    Ok(out)
}

fn one_by_one(cx: &Cx, ids: &[i64], work: impl Fn(i64) -> Out<bool>) -> Out<(Vec<i64>, Vec<Value>, bool)> {
    let (mut done, mut refused, mut changed) = (vec![], vec![], false);
    for id in ids {
        cx.c.execute_batch("SAVEPOINT one")?;
        match work(*id) {
            Ok(new) => {
                changed |= new;
                done.push(*id);
            }
            Err(why) if ids.len() == 1 || why.1 == "error.storage" => return Err(why),
            Err(why) => {
                cx.c.execute_batch("ROLLBACK TO one")?;
                let number: Option<String> = db::one(cx.c, "SELECT number FROM orders WHERE id = ?1", [id], |r| r.get(0))?;
                refused.push(json!({ "id": id, "number": number.unwrap_or_default(), "error": why.1 }));
            }
        }
        cx.c.execute_batch("RELEASE one")?;
    }
    Ok((done, refused, changed))
}

fn state(cx: &Cx, order: &Order, to: &str, why: &str) -> Out<()> {
    cx.c.execute("UPDATE orders SET state = ?2 WHERE id = ?1", params![order.id, to])?;
    cx.log("order", order.id, "changed", "state", &order.state, to, why)
}

/// Pressed twice, it confirms once.
fn confirm(cx: &Cx, id: i64) -> Out<bool> {
    let order = load(cx.c, id)?;
    match order.state.as_str() {
        "order" | "approval" => return Ok(false),
        "cancelled" => return Err(user("error.order_cancelled")),
        _ => {}
    }
    if !lines_of(cx.c, id)?.iter().any(|l| l.kind == "item" && l.qty > 0) {
        return Err(user("error.no_lines"));
    }
    if cx.own()?.approve_from.is_some_and(|from| order.total >= from) {
        state(cx, &order, "approval", "")?;
        refresh(cx, id)?;
    } else {
        agree(cx, &order)?;
    }
    Ok(true)
}

/// The quote becomes an order: its days are settled and what is to come gets a receipt.
fn agree(cx: &Cx, order: &Order) -> Out<()> {
    let id = order.id;
    let late = dates::parse(&order.deadline).map_or(0, |d| (cx.today - d).num_days().max(0));
    for l in lines_of(cx.c, id)?.iter().filter(|l| l.kind == "item") {
        let day = match dates::parse(&l.arrival) {
            Some(day) if l.own_arrival => day,
            Some(day) => dates::plus(day, late),
            None => cx.today,
        };
        cx.c.execute("UPDATE order_lines SET arrival = ?2, promised = ?2 WHERE id = ?1", params![l.id, dates::text(day)])?;
    }
    state(cx, order, "order", "")?;
    cx.c.execute("UPDATE orders SET confirmed_at = ?2, confirmed_day = ?3, locked = ?4 WHERE id = ?1", params![id, now_ms(), cx.day(), cx.own()?.lock])?;
    let rest: Vec<(i64, i64)> = lines_of(cx.c, id)?.iter().map(|l| (l.id, l.qty - l.received)).filter(|l| l.1 > 0).collect();
    if !rest.is_empty() {
        receipts::open(cx, id, &rest, None, "")?;
    }
    refresh(cx, id)
}

fn cannot_cancel(c: &Connection, order: &Order) -> Out<Option<&'static str>> {
    Ok(if order.state == "cancelled" {
        Some("error.order_cancelled")
    } else if order.locked {
        Some("error.locked")
    } else if db::count(c, &format!("SELECT count(*) {}", paper::BILLS), [order.id])? > 0 {
        Some("error.has_bill")
    } else if lines_of(c, order.id)?.iter().any(|l| l.received != 0) {
        Some("error.has_receipt")
    } else {
        None
    })
}

fn cancel(cx: &Cx, id: i64) -> Out<bool> {
    let order = load(cx.c, id)?;
    if order.state == "cancelled" {
        return Ok(false);
    }
    if let Some(why) = cannot_cancel(cx.c, &order)? {
        return Err(user(why));
    }
    state(cx, &order, "cancelled", "")?;
    cx.c.execute("UPDATE receipts SET state = 'cancelled', rev = rev + 1 WHERE order_id = ?1 AND state = 'open'", [id])?;
    refresh(cx, id)?;
    Ok(true)
}

fn reopen(cx: &Cx, id: i64) -> Out<bool> {
    let order = load(cx.c, id)?;
    if order.state != "cancelled" {
        return Err(user("error.not_cancelled"));
    }
    state(cx, &order, "draft", "")?;
    cx.c.execute(
        "UPDATE orders SET sent_at = NULL, confirmed_at = NULL, confirmed_day = '', ack_day = '', approved_by = '', approved_at = NULL, locked = 0 WHERE id = ?1",
        [id],
    )?;
    cx.c.execute("UPDATE order_lines SET promised = '' WHERE order_id = ?1", [id])?;
    refresh(cx, id)?;
    Ok(true)
}

fn sent(cx: &Cx, id: i64) -> Out<bool> {
    let order = load(cx.c, id)?;
    if order.state == "cancelled" {
        return Err(user("error.order_cancelled"));
    }
    cx.c.execute("UPDATE orders SET sent_at = ?2 WHERE id = ?1", params![id, now_ms()])?;
    if order.state == "draft" {
        state(cx, &order, "sent", "")?;
    } else {
        cx.log("order", id, "changed", "sent_at", "", &cx.day(), "")?;
    }
    refresh(cx, id)?;
    Ok(true)
}

fn delete(cx: &Cx, id: i64) -> Out<bool> {
    let order = load(cx.c, id)?;
    if order.state != "cancelled" {
        return Err(user("error.cancel_first"));
    }
    cx.c.execute("DELETE FROM moves WHERE receipt_line_id IN (SELECT rl.id FROM receipt_lines rl JOIN receipts r ON r.id = rl.receipt_id WHERE r.order_id = ?1)", [id])?;
    cx.c.execute("DELETE FROM history WHERE doc = 'receipt' AND doc_id IN (SELECT id FROM receipts WHERE order_id = ?1)", [id])?;
    forget(cx, "order", id)?;
    cx.c.execute("DELETE FROM orders WHERE id = ?1", [id])?;
    Ok(true)
}

fn copies(cx: &Cx, a: &Value) -> Rpc {
    let ids = ids_of(a, "ids", 100)?;
    let made = std::cell::RefCell::new(vec![]);
    let (done, refused, _) = one_by_one(cx, &ids, |id| {
        let new = copy(cx, id)?;
        made.borrow_mut().push(json!({ "id": new, "number": load(cx.c, new)?.number }));
        Ok(true)
    })?;
    db::bump(cx.c)?;
    let made = made.into_inner();
    let mut out = json!({ "done": done, "refused": refused, "made": made });
    if let [one] = &made[..] {
        out["order"] = paper::get(cx, id_of(one, "id")?)?;
    }
    Ok(out)
}

fn copy(cx: &Cx, from: i64) -> Out<i64> {
    let order = load(cx.c, from)?;
    let id = create(cx, order.vendor_id, false)?;
    cx.c.execute("UPDATE orders SET (ship_to, terms, note) = (SELECT ship_to, terms, note FROM orders WHERE id = ?2) WHERE id = ?1", params![id, from])?;
    cx.c.execute(
        "INSERT INTO order_lines (order_id, kind, pos, item_id, name, code, body, billing, qty, unit, price, own_price, discount, own_discount, tax, arrival)
         SELECT ?1, kind, pos, item_id, name, code, body, billing, qty, unit, price, own_price, discount, own_discount, tax, '' FROM order_lines WHERE order_id = ?2 ORDER BY pos, id",
        params![id, from],
    )?;
    lines::refill_all(cx, id)?;
    refresh(cx, id)?;
    Ok(id)
}

fn ack(cx: &Cx, a: &Value) -> Rpc {
    let order = load(cx.c, id_of(a, "id")?)?;
    if order.state == "cancelled" {
        return Err(user("error.order_cancelled"));
    }
    let day = if a["on"] == false { String::new() } else if order.ack_day.is_empty() { cx.day() } else { order.ack_day.clone() };
    if day != order.ack_day {
        acknowledged(cx, &order, &day)?;
        refresh(cx, order.id)?;
        db::bump(cx.c)?;
    }
    answer(cx, order.id)
}

pub fn acknowledged(cx: &Cx, order: &Order, day: &str) -> Out<()> {
    put(cx.c, "orders", "id", "ack_day", order.id, &json!(day))?;
    cx.log("order", order.id, "changed", "ack_day", &order.ack_day, day, "")
}

fn approve(cx: &Cx, a: &Value) -> Rpc {
    let order = load(cx.c, id_of(a, "id")?)?;
    if order.state != "approval" {
        return Err(user("error.not_waiting"));
    }
    let by = text_of(&a["by"], 120)?;
    if by.is_empty() {
        return Err(user("error.approver_needed"));
    }
    if !lines_of(cx.c, order.id)?.iter().any(|l| l.kind == "item" && l.qty > 0) {
        return Err(user("error.no_lines"));
    }
    approved(cx, order.id, &by)?;
    agree(cx, &order)?;
    db::bump(cx.c)?;
    answer(cx, order.id)
}

fn reject(cx: &Cx, a: &Value) -> Rpc {
    let order = load(cx.c, id_of(a, "id")?)?;
    if order.state != "approval" {
        return Err(user("error.not_waiting"));
    }
    state(cx, &order, "draft", &text_of(&a["why"], 2_000)?)?;
    refresh(cx, order.id)?;
    db::bump(cx.c)?;
    answer(cx, order.id)
}

fn lock(cx: &Cx, a: &Value) -> Rpc {
    let order = load(cx.c, id_of(a, "id")?)?;
    let on = a["on"] != false;
    if on && !order.confirmed() {
        return Err(user("error.lock_confirmed"));
    }
    if on != order.locked {
        put(cx.c, "orders", "id", "locked", order.id, &json!(on))?;
        cx.log("order", order.id, "changed", "locked", &i64::from(!on).to_string(), &i64::from(on).to_string(), "")?;
        refresh(cx, order.id)?;
        db::bump(cx.c)?;
    }
    answer(cx, order.id)
}
