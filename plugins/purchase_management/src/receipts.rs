//! What comes from a vendor and what goes back.
use crate::cx::{Cx, id_of, number_of, text_of};
use crate::orders::field::{self, Found, Where, held, paged, stored};
use crate::orders::{self, Line, MOST_QTY, lines_of};
use crate::{dates, stock, undo};
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::rusqlite::{params, params_from_iter};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{db, now_ms};
use std::collections::HashMap;

pub fn call(cx: &Cx, name: &str, a: &Value) -> Rpc {
    match name {
        "list" => list(cx, a),
        "get" => answer(cx, id_of(a, "id")?),
        "set" => set(cx, a),
        "line" => set_line(cx, a),
        "complete" => complete(cx, a, a["rest"].as_str().filter(|r| *r == "later")),
        "close" => complete(cx, a, Some("close")),
        "return" => give_back(cx, a),
        _ => Err(not_found(name)),
    }
}

struct Receipt {
    id: i64,
    number: String,
    order_id: i64,
    kind: String,
    state: String,
    done_day: String,
    rev: i64,
}

struct Part {
    id: i64,
    order_line_id: i64,
    due_qty: i64,
    qty: i64,
    read: bool,
    /// Of `qty`, what was sent back since.
    returned: i64,
}

fn load(cx: &Cx, id: i64) -> Out<Receipt> {
    db::one(cx.c, "SELECT id, number, order_id, kind, state, done_day, rev FROM receipts WHERE id = ?1", [id], |r| {
        Ok(Receipt { id: r.get(0)?, number: r.get(1)?, order_id: r.get(2)?, kind: r.get(3)?, state: r.get(4)?, done_day: r.get(5)?, rev: r.get(6)? })
    })?
    .ok_or_else(|| user("error.gone"))
}

fn parts(cx: &Cx, id: i64) -> Out<Vec<Part>> {
    let sql = "SELECT p.id, p.order_line_id, p.due_qty, p.qty, p.read,
        coalesce((SELECT sum(b.qty) FROM receipts r JOIN receipt_lines b ON b.receipt_id = r.id WHERE r.order_id = m.order_id AND r.from_id = m.id AND r.kind = 'return' AND r.state = 'done' AND b.order_line_id = p.order_line_id), 0)
        FROM receipt_lines p JOIN receipts m ON m.id = p.receipt_id JOIN order_lines l ON l.id = p.order_line_id WHERE p.receipt_id = ?1 ORDER BY l.pos, l.id";
    Ok(db::all(cx.c, sql, [id], |r| Ok(Part { id: r.get(0)?, order_line_id: r.get(1)?, due_qty: r.get(2)?, qty: r.get(3)?, read: r.get(4)?, returned: r.get(5)? }))?)
}

/// Asks for the document the person saw: `rev` is what it was when they opened it.
pub fn same_rev(a: &Value, rev: i64) -> Out<()> {
    if a["rev"].is_null() || a["rev"] == rev { Ok(()) } else { Err(user("error.changed")) }
}

fn new(cx: &Cx, order_id: i64, kind: &str, state: &str, from: Option<i64>) -> Out<(i64, String)> {
    let number = format!("{}{:05}", if kind == "in" { "IN" } else { "RT" }, cx.next(kind)?);
    cx.c.execute(
        "INSERT INTO receipts (number, order_id, kind, state, from_id, created_at, sample) SELECT ?1, id, ?3, ?4, ?5, ?6, sample FROM orders WHERE id = ?2",
        params![number, order_id, kind, state, from, now_ms()],
    )?;
    let id = cx.c.last_insert_rowid();
    orders::born(cx, "receipt", id)?;
    Ok((id, number))
}

fn add_part(cx: &Cx, receipt: i64, line: i64, due: i64) -> Out<()> {
    cx.c.execute("INSERT INTO receipt_lines (receipt_id, order_line_id, due_qty, qty) VALUES (?1, ?2, ?3, ?3)", params![receipt, line, due])?;
    Ok(())
}

/// The day of a receipt is the earliest one of its lines.
const FIRST_DAY: &str = "coalesce((SELECT min(l.arrival) FROM receipt_lines rl JOIN order_lines l ON l.id = rl.order_line_id WHERE rl.receipt_id = receipts.id AND l.arrival <> ''), '')";

/// A receipt for what is still to come, as order line and quantity. `due` is empty for the days of the lines.
pub fn open(cx: &Cx, order_id: i64, rest: &[(i64, i64)], from: Option<i64>, due: &str) -> Out<(i64, String)> {
    let made = new(cx, order_id, "in", "open", from)?;
    for (line, qty) in rest {
        add_part(cx, made.0, *line, *qty)?;
    }
    cx.c.execute(&format!("UPDATE receipts SET due = CASE WHEN ?2 = '' THEN {FIRST_DAY} ELSE ?2 END WHERE id = ?1"), params![made.0, due])?;
    Ok(made)
}

fn open_of(cx: &Cx, order_id: i64) -> Out<Option<i64>> {
    Ok(db::one(cx.c, "SELECT id FROM receipts WHERE order_id = ?1 AND state = 'open'", [order_id], |r| r.get(0))?)
}

fn touch(cx: &Cx, id: i64) -> Out<()> {
    cx.c.execute("UPDATE receipts SET rev = rev + 1 WHERE id = ?1", [id])?;
    Ok(())
}

/// The lines of an order got other days.
pub fn follow_days(cx: &Cx, order_id: i64) -> Out<()> {
    cx.c.execute(&format!("UPDATE receipts SET due = {FIRST_DAY}, rev = rev + 1 WHERE order_id = ?1 AND state = 'open'"), [order_id])?;
    Ok(())
}

/// A line of a confirmed order has another quantity (`l` is the line before it): what is still to come is the rest of it. What the
/// person said will not come stays away; only what was added comes then.
pub fn follow_qty(cx: &Cx, l: &Line, qty: i64) -> Out<()> {
    let rest = (qty - l.received).max(0);
    let receipt = open_of(cx, l.order_id)?;
    let part = match receipt {
        Some(id) => db::one(cx.c, "SELECT id, due_qty, qty FROM receipt_lines WHERE receipt_id = ?1 AND order_line_id = ?2", [id, l.id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))?,
        None => None,
    };
    let still = part.map_or(0, |(_, due, _)| (due + qty - l.qty).clamp(0, rest));
    match (receipt, part) {
        (Some(id), Some((part, _, _))) if still == 0 => {
            cx.c.execute("DELETE FROM receipt_lines WHERE id = ?1", [part])?;
            if db::count(cx.c, "SELECT count(*) FROM receipt_lines WHERE receipt_id = ?1", [id])? == 0 {
                cx.c.execute("UPDATE receipts SET state = 'cancelled' WHERE id = ?1", [id])?;
                cx.log("receipt", id, "changed", "state", "open", "cancelled", "")?;
            }
            touch(cx, id)
        }
        (Some(id), Some((part, due, came))) => {
            cx.c.execute("UPDATE receipt_lines SET due_qty = ?2, qty = ?3 WHERE id = ?1", params![part, still, if came == due { still } else { came }])?;
            touch(cx, id)
        }
        (receipt, None) => {
            let more = rest.min(qty - l.qty);
            if more <= 0 {
                return Ok(());
            }
            let Some(id) = receipt else { return open(cx, l.order_id, &[(l.id, more)], None, "").map(|_| ()) };
            add_part(cx, id, l.id, more)?;
            cx.c.execute("UPDATE receipts SET due = min(due, ?2), rev = rev + 1 WHERE id = ?1", params![id, l.arrival])?;
            Ok(())
        }
        (None, Some(_)) => Ok(()),
    }
}

fn list(cx: &Cx, a: &Value) -> Rpc {
    let today = cx.day();
    let sunday = dates::text(dates::plus(cx.today, 6 - i64::from(chrono::Datelike::weekday(&cx.today).num_days_from_monday())));
    let show = s(a, "show");
    let mut w = Where::new(match show.as_str() {
        "done" => "r.state = 'done' AND r.kind = 'in'",
        "returns" => "r.state = 'done' AND r.kind = 'return'",
        _ => "r.state = 'open'",
    });
    w.find(
        "r.number LIKE ? OR o.number LIKE ? OR v.name LIKE ? OR EXISTS (SELECT 1 FROM receipt_lines rl JOIN order_lines l ON l.id = rl.order_line_id WHERE rl.receipt_id = r.id AND (l.name LIKE ? OR l.code LIKE ?))",
        &s(a, "q"),
    );
    let from = "FROM receipts r JOIN orders o ON o.id = r.order_id JOIN vendors v ON v.id = o.vendor_id";
    let group = |due: &str| if due < today.as_str() { "late" } else if due == today { "today" } else if due <= sunday.as_str() { "week" } else { "later" };
    let order = if show == "done" || show == "returns" { "r.done_day DESC, r.id DESC" } else { "r.due, r.id" };
    let mut n = 0;
    let mut groups: Vec<(&str, i64)> = vec![];
    for (state, due, count) in db::all(cx.c, &format!("SELECT r.state, r.due, count(*) {from} WHERE {} GROUP BY 1, 2 ORDER BY 1, 2", w.sql), params_from_iter(&w.args), |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))? {
        n += count;
        let key = if state == "open" { group(&due) } else { "done" };
        match groups.iter_mut().find(|g| g.0 == key) {
            Some(g) => g.1 += count,
            None => groups.push((key, count)),
        }
    }
    let (limit, offset) = paged(a);
    let ids = w.page(cx.c, &format!("SELECT r.id {from}"), order, limit, offset)?;
    let sql = format!(
        "SELECT r.id, r.number, r.kind, r.state, r.order_id, o.number, v.name, r.due, r.done_day, r.sample, (SELECT count(*) FROM receipt_lines rl WHERE rl.receipt_id = r.id),
           coalesce((SELECT l.name FROM receipt_lines rl JOIN order_lines l ON l.id = rl.order_line_id WHERE rl.receipt_id = r.id ORDER BY l.pos, l.id LIMIT 1), '')
         {from} WHERE r.id IN (SELECT value FROM json_each(?1))"
    );
    let rows = db::all(cx.c, &sql, [json!(ids).to_string()], |r| {
        let (state, due): (String, String) = (r.get(3)?, r.get(7)?);
        let key = if state == "open" { group(&due) } else { "done" };
        Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "state": state, "order_id": r.get::<_, i64>(4)?, "order": r.get::<_, String>(5)?,
            "vendor": r.get::<_, String>(6)?, "due": due, "done_day": r.get::<_, String>(8)?, "sample": r.get::<_, bool>(9)?, "items": r.get::<_, i64>(10)?, "first": r.get::<_, String>(11)?,
            "late": key == "late", "group": key }))
    })?;
    let groups: Vec<Value> = groups.iter().map(|(key, n)| json!({ "key": key, "n": n })).collect();
    Ok(json!({ "n": n, "groups": groups, "rows": field::in_order(&ids, rows) }))
}

pub fn get(cx: &Cx, id: i64) -> Rpc {
    let receipt = load(cx, id)?;
    let sql = "SELECT r.due, r.closed, r.again, r.reason, r.sample, o.number, o.vendor_id, v.name, o.billed, f.id, f.number
               FROM receipts r JOIN orders o ON o.id = r.order_id JOIN vendors v ON v.id = o.vendor_id LEFT JOIN receipts f ON f.id = r.from_id WHERE r.id = ?1";
    let mut out = db::one(cx.c, sql, [id], |r| {
        let from = r.get::<_, Option<i64>>(9)?.zip(r.get::<_, Option<String>>(10)?);
        Ok(json!({ "due": r.get::<_, String>(0)?, "closed": r.get::<_, bool>(1)?, "again": r.get::<_, bool>(2)?, "reason": r.get::<_, String>(3)?, "sample": r.get::<_, bool>(4)?, "order": r.get::<_, String>(5)?,
            "vendor_id": r.get::<_, i64>(6)?, "vendor": r.get::<_, String>(7)?, "billed_state": r.get::<_, String>(8)?, "from": from.map(|(id, number)| json!({ "id": id, "number": number })) }))
    })?
    .ok_or_else(|| user("error.gone"))?;
    let open = receipt.state == "open";
    let lines: HashMap<i64, Line> = lines_of(cx.c, receipt.order_id)?.into_iter().map(|l| (l.id, l)).collect();
    let before: HashMap<i64, i64> = db::all(
        cx.c,
        "SELECT rl.order_line_id, sum(CASE r.kind WHEN 'in' THEN rl.qty ELSE -rl.qty END) FROM receipts r JOIN receipt_lines rl ON rl.receipt_id = r.id
         WHERE r.order_id = ?1 AND r.state = 'done' AND (?3 OR r.id < ?2) GROUP BY 1",
        params![receipt.order_id, id, open],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?
    .into_iter()
    .collect();
    let came = receipt.kind == "in" && receipt.state == "done";
    let mut shown = vec![];
    let mut can_return = false;
    for p in parts(cx, id)? {
        let Some(l) = lines.get(&p.order_line_id) else { continue };
        let returnable = if came { p.qty - p.returned } else { 0 };
        can_return |= returnable > 0;
        shown.push(json!({ "id": p.id, "order_line_id": l.id, "item_id": l.item_id, "name": l.name, "code": l.code, "unit": l.unit, "ordered": l.qty, "before": before.get(&l.id).copied().unwrap_or(0),
            "due_qty": p.due_qty, "qty": p.qty, "read": p.read, "returnable": returnable }));
    }
    let next = db::all(cx.c, "SELECT id, number FROM receipts WHERE order_id = ?1 AND from_id = ?2 AND state <> 'cancelled' ORDER BY id", [receipt.order_id, id], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)? }))
    })?;
    out["id"] = json!(id);
    out["number"] = json!(receipt.number);
    out["rev"] = json!(receipt.rev);
    out["kind"] = json!(receipt.kind);
    out["state"] = json!(receipt.state);
    out["order_id"] = json!(receipt.order_id);
    out["done_day"] = json!(if open && receipt.done_day.is_empty() { cx.day() } else { receipt.done_day });
    out["next"] = json!(next);
    out["can_return"] = json!(can_return);
    out["lines"] = json!(shown);
    out["history"] = cx.history("receipt", id)?;
    Ok(out)
}

fn answer(cx: &Cx, id: i64) -> Rpc {
    Ok(json!({ "receipt": get(cx, id)? }))
}

fn still_open(receipt: &Receipt) -> Out<()> {
    match receipt.state.as_str() {
        "open" => Ok(()),
        "done" => Err(user("error.receipt_done")),
        _ => Err(user("error.receipt_cancelled")),
    }
}

/// The document changed, and with it what the order shows of it.
fn changed(cx: &Cx, receipt: &Receipt) -> Rpc {
    touch(cx, receipt.id)?;
    orders::refresh(cx, receipt.order_id)?;
    db::bump(cx.c)?;
    answer(cx, receipt.id)
}

fn set(cx: &Cx, a: &Value) -> Rpc {
    let receipt = load(cx, id_of(a, "id")?)?;
    still_open(&receipt)?;
    let name = a["field"].as_str().unwrap_or_default();
    if name == "all" {
        let qty = if a["value"] == "zero" { "0" } else { "due_qty" };
        cx.c.execute(&format!("UPDATE receipt_lines SET qty = {qty}, read = 0 WHERE receipt_id = ?1"), [receipt.id])?;
        return changed(cx, &receipt);
    }
    let value = json!(match name {
        "due" => dates::text(dates::need(&s(a, "value"))?),
        "done_day" => stock::past_day(cx, &s(a, "value"))?,
        _ => return Err(field::unknown(name)),
    });
    let now = stored(cx.c, "receipts", "id", name, receipt.id)?;
    // An untouched day of receiving is shown as today.
    let now = if name == "done_day" && now == "" { json!(cx.day()) } else { now };
    match held(a, name, &now, &value) {
        Found::Same => return answer(cx, receipt.id),
        Found::Clash(told) => return Ok(told),
        Found::New => {}
    }
    field::put(cx.c, "receipts", "id", name, receipt.id, &value)?;
    cx.log("receipt", receipt.id, "changed", name, &field::raw(&now), &field::raw(&value), "")?;
    changed(cx, &receipt)
}

fn set_line(cx: &Cx, a: &Value) -> Rpc {
    let id = id_of(a, "id")?;
    let of: i64 = db::one(cx.c, "SELECT receipt_id FROM receipt_lines WHERE id = ?1", [id], |r| r.get(0))?.ok_or_else(|| user("error.gone"))?;
    let receipt = load(cx, of)?;
    still_open(&receipt)?;
    if a["field"] != "qty" {
        return Err(field::unknown(a["field"].as_str().unwrap_or_default()));
    }
    let value = json!(number_of(&a["value"], 0, MOST_QTY)?);
    match held(a, "qty", &stored(cx.c, "receipt_lines", "id", "qty", id)?, &value) {
        Found::Same => return answer(cx, of),
        Found::Clash(told) => return Ok(told),
        Found::New => {}
    }
    cx.c.execute("UPDATE receipt_lines SET qty = ?2, read = 0 WHERE id = ?1", params![id, value.as_i64()])?;
    changed(cx, &receipt)
}

/// Quantities read from a delivery note go into an open receipt, as receipt line and quantity. A person still completes it.
pub fn fill_read(cx: &Cx, id: i64, lines: &[(i64, i64)]) -> Rpc {
    let receipt = load(cx, id)?;
    still_open(&receipt)?;
    for (line, qty) in lines {
        let qty = number_of(&json!(qty), 0, MOST_QTY)?;
        if cx.c.execute("UPDATE receipt_lines SET qty = ?3, read = 1 WHERE id = ?1 AND receipt_id = ?2", params![line, id, qty])? == 0 {
            return Err(user("error.gone"));
        }
    }
    changed(cx, &receipt)
}

/// What is missing comes `later`, or is given up with `close`. Without `rest` nothing is done while something is missing.
fn complete(cx: &Cx, a: &Value, rest_is: Option<&str>) -> Rpc {
    let receipt = load(cx, id_of(a, "id")?)?;
    still_open(&receipt)?;
    same_rev(a, receipt.rev)?;
    let day = stock::past_day(cx, &if a["day"].is_string() { s(a, "day") } else { receipt.done_day.clone() })?;
    let lines: HashMap<i64, Line> = lines_of(cx.c, receipt.order_id)?.into_iter().map(|l| (l.id, l)).collect();
    let parts = parts(cx, receipt.id)?;
    if parts.iter().all(|p| p.qty == 0) {
        return Err(user("error.receive_nothing"));
    }
    let line = |p: &Part| lines.get(&p.order_line_id).ok_or_else(|| user("error.gone"));
    let rest: Vec<(i64, i64)> = parts.iter().filter(|p| p.qty < p.due_qty).map(|p| (p.order_line_id, p.due_qty - p.qty)).collect();
    if !rest.is_empty() && rest_is.is_none() {
        let short = parts
            .iter()
            .filter(|p| p.qty < p.due_qty)
            .map(|p| line(p).map(|l| json!({ "name": l.name, "unit": l.unit, "due_qty": p.due_qty, "qty": p.qty, "left": p.due_qty - p.qty })))
            .collect::<Out<Vec<_>>>()?;
        return Ok(json!({ "short": short }));
    }
    let before = undo::before(cx.c, &undo::of_order(cx.c, receipt.order_id)?)?;
    for p in parts.iter().filter(|p| p.qty > 0) {
        let l = line(p)?;
        if let Some(item) = l.item_id {
            stock::put(cx.c, item, &day, p.qty, "receipt", Some(p.id), "")?;
        }
        log_received(cx, &receipt, l, l.received + p.qty)?;
    }
    let close = !rest.is_empty() && rest_is == Some("close");
    cx.c.execute("UPDATE receipts SET state = 'done', done_day = ?2, closed = ?3 WHERE id = ?1", params![receipt.id, day, close])?;
    cx.log("receipt", receipt.id, "changed", "state", "open", "done", "")?;
    if close {
        cx.log("order", receipt.order_id, "changed", "closed", "0", "1", "")?;
    }
    let next = if rest.is_empty() || close { None } else { Some(open(cx, receipt.order_id, &rest, Some(receipt.id), "")?) };
    let order = orders::load(cx.c, receipt.order_id)?;
    if order.ack_day.is_empty() {
        orders::acknowledged(cx, &order, &day)?;
    }
    let mut out = changed(cx, &receipt)?;
    out["next"] = named(next);
    out["undo"] = json!(undo::keep(cx.c, before, &undo::of_order(cx.c, receipt.order_id)?)?);
    Ok(out)
}

fn named(made: Option<(i64, String)>) -> Value {
    made.map_or(Value::Null, |(id, number)| json!({ "id": id, "number": number }))
}

fn log_received(cx: &Cx, receipt: &Receipt, l: &Line, now: i64) -> Out<()> {
    for (doc, id) in [("order", receipt.order_id), ("receipt", receipt.id)] {
        cx.log(doc, id, "changed", "received", &l.received.to_string(), &now.to_string(), &l.name)?;
    }
    Ok(())
}

/// Sends back some of what a receipt brought. With `again` the same goods are to come once more.
fn give_back(cx: &Cx, a: &Value) -> Rpc {
    let from = load(cx, id_of(a, "id")?)?;
    if from.kind != "in" || from.state != "done" {
        return Err(user("error.return_done"));
    }
    same_rev(a, from.rev)?;
    let day = stock::past_day(cx, &s(a, "day"))?;
    if day < from.done_day {
        return Err(user("error.return_early"));
    }
    let reason = text_of(&a["reason"], 500)?;
    let lines: HashMap<i64, Line> = lines_of(cx.c, from.order_id)?.into_iter().map(|l| (l.id, l)).collect();
    let parts = parts(cx, from.id)?;
    let mut back: Vec<(&Line, i64)> = vec![];
    for ask in a["lines"].as_array().into_iter().flatten() {
        let qty = number_of(&ask["qty"], 0, MOST_QTY)?;
        let id = id_of(ask, "order_line_id")?;
        if qty == 0 {
            continue;
        }
        let (Some(l), Some(p)) = (lines.get(&id), parts.iter().find(|p| p.order_line_id == id)) else { return Err(user("error.gone")) };
        if back.iter().any(|b| b.0.id == id) || qty > p.qty - p.returned {
            return Err(user("error.return_more"));
        }
        back.push((l, qty));
    }
    if back.is_empty() {
        return Err(user("error.return_nothing"));
    }
    let again = a["again"] == true;
    let (id, _) = new(cx, from.order_id, "return", "done", Some(from.id))?;
    cx.c.execute("UPDATE receipts SET due = ?2, done_day = ?2, reason = ?3, again = ?4 WHERE id = ?1", params![id, day, reason, again])?;
    let made = load(cx, id)?;
    for (l, qty) in &back {
        add_part(cx, id, l.id, *qty)?;
        if let Some(item) = l.item_id {
            stock::put(cx.c, item, &day, -qty, "return", Some(cx.c.last_insert_rowid()), &reason)?;
        }
        log_received(cx, &made, l, l.received - qty)?;
    }
    let next = if again { Some(come_again(cx, &made, &back)?) } else { None };
    touch(cx, from.id)?;
    let mut out = changed(cx, &made)?;
    out["next"] = named(next);
    Ok(out)
}

/// There is one open receipt for an order at most: the goods join it, or get one of their own.
fn come_again(cx: &Cx, made: &Receipt, back: &[(&Line, i64)]) -> Out<(i64, String)> {
    if let Some(id) = open_of(cx, made.order_id)? {
        for (l, qty) in back {
            let there = cx.c.execute(
                "UPDATE receipt_lines SET qty = CASE WHEN qty = due_qty THEN qty + ?3 ELSE qty END, due_qty = due_qty + ?3 WHERE receipt_id = ?1 AND order_line_id = ?2",
                params![id, l.id, qty],
            )?;
            if there == 0 {
                add_part(cx, id, l.id, *qty)?;
            }
        }
        touch(cx, id)?;
        return Ok((id, load(cx, id)?.number));
    }
    let confirmed: String = db::one(cx.c, "SELECT confirmed_day FROM orders WHERE id = ?1", [made.order_id], |r| r.get(0))?.unwrap_or_default();
    let lead = |l: &Line| dates::parse(&l.promised).zip(dates::parse(&confirmed)).map_or(0, |(a, b)| (a - b).num_days().max(0));
    let due = dates::plus(cx.today, back.iter().map(|b| lead(b.0)).min().unwrap_or(0));
    let rest: Vec<(i64, i64)> = back.iter().map(|(l, qty)| (l.id, *qty)).collect();
    open(cx, made.order_id, &rest, Some(made.id), &dates::text(due))
}
