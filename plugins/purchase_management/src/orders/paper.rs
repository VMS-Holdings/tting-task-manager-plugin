//! One order with everything the screen shows of it, and what its items cost before.
use super::lines::{self, Line};
use super::{cannot_cancel, list, load};
use crate::cx::{Cx, id_of};
use crate::vendors;
use crate::{calc, dates};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

/// The bills of an order that count.
pub const BILLS: &str = "FROM bills b WHERE b.state <> 'cancelled' AND b.id IN (SELECT bl.bill_id FROM bill_lines bl JOIN order_lines l ON l.id = bl.order_line_id WHERE l.order_id = ?1)";

/// How much of what is to be paid for is on bills, over the item lines. None without one.
pub fn matched<'a>(lines: impl IntoIterator<Item = &'a Line>) -> Option<i64> {
    let shares: Vec<i64> = lines
        .into_iter()
        .filter(|l| l.kind == "item")
        .map(|l| match l.basis() {
            0 => if l.billed == 0 { 0 } else { calc::WHOLE },
            basis => calc::share(l.billed, basis).unwrap_or(0).clamp(0, calc::WHOLE),
        })
        .collect();
    calc::share(shares.iter().sum(), shares.len() as i64 * calc::WHOLE)
}

pub fn get(cx: &Cx, id: i64) -> Rpc {
    let order = load(cx.c, id)?;
    let digits = cx.digits()?;
    let mut out = list::rows(cx.c, &cx.day(), &[id])?.pop().ok_or_else(|| user("error.gone"))?;
    let more = db::one(
        cx.c,
        "SELECT rev, vendor_ref, created_at, sent_at, confirmed_at, confirmed_day, ship_to, terms, approved_by, approved_at, note, origin, auto, net FROM orders WHERE id = ?1",
        [id],
        |r| {
            Ok(json!({ "rev": r.get::<_, i64>(0)?, "vendor_ref": r.get::<_, String>(1)?, "created_at": r.get::<_, i64>(2)?, "sent_at": r.get::<_, Option<i64>>(3)?,
                "confirmed_at": r.get::<_, Option<i64>>(4)?, "confirmed_day": r.get::<_, String>(5)?, "ship_to": r.get::<_, String>(6)?, "terms": r.get::<_, String>(7)?,
                "approved_by": r.get::<_, String>(8)?, "approved_at": r.get::<_, Option<i64>>(9)?, "note": r.get::<_, String>(10)?, "origin": r.get::<_, String>(11)?,
                "auto": r.get::<_, bool>(12)?, "net": r.get::<_, i64>(13)? }))
        },
    )?;
    if let (Some(out), Some(Value::Object(more))) = (out.as_object_mut(), more) {
        out.extend(more);
    }
    let lines = lines::of(cx.c, id)?;
    let mut rates = vec![];
    let mut shown = vec![];
    let mut tiers: HashMap<i64, Vec<vendors::Entry>> = HashMap::new();
    if !order.confirmed() {
        for entry in vendors::entries(cx.c, order.vendor_id, None)? {
            tiers.entry(entry.item_id).or_default().push(entry);
        }
    }
    for l in &lines {
        let amount = l.amount(digits)?;
        if l.kind == "item" {
            rates.push((l.tax, amount));
        }
        let hint = l.item_id.and_then(|item| tiers.get(&item)).and_then(|tiers| vendors::next_tier(tiers, l.qty, &order.deadline));
        shown.push(json!({ "id": l.id, "kind": l.kind, "item_id": l.item_id, "name": l.name, "code": l.code, "body": l.body, "qty": l.qty, "unit": l.unit, "price": l.price,
            "own_price": l.own_price, "discount": l.discount, "tax": l.tax, "arrival": l.arrival, "own_arrival": l.own_arrival, "amount": amount, "amount_tax": calc::add([amount, calc::tax(amount, l.tax)?])?,
            "received": l.received, "billed": l.billed, "to_bill": if order.confirmed() { l.to_bill() } else { 0 },
            "hint": hint.map(|e| json!({ "min_qty": e.min_qty, "price": e.net() })) }));
    }
    let taxes: Vec<Value> = calc::by_rate(&rates)?.into_iter().map(|(rate, net, tax)| json!({ "rate": rate, "net": net, "tax": tax })).collect();
    let receipts = db::all(cx.c, "SELECT id, number, kind, state, due, done_day FROM receipts WHERE order_id = ?1 AND state <> 'cancelled' ORDER BY id", [id], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "state": r.get::<_, String>(3)?, "due": r.get::<_, String>(4)?, "done_day": r.get::<_, String>(5)? }))
    })?;
    let bills = db::all(cx.c, &format!("SELECT b.id, b.number, b.state, b.total, b.total - b.paid {BILLS} ORDER BY b.id"), [id], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)?, "state": r.get::<_, String>(2)?, "total": r.get::<_, i64>(3)?, "left": r.get::<_, i64>(4)? }))
    })?;
    let coming = receipts.iter().any(|r| r["state"] == "open");
    let cancelled = order.state == "cancelled";
    out["next"] = match order.state.as_str() {
        "draft" | "sent" => json!("confirm"),
        "approval" => json!("approve"),
        "order" if coming => json!("receive"),
        "order" if out["billed"] == "waiting" => json!("bill"),
        _ => Value::Null,
    };
    out["can"] = json!({
        "cancel": cannot_cancel(cx.c, &order)?,
        "delete": (!cancelled).then_some("error.cancel_first"),
        "reopen": (!cancelled).then_some("error.not_cancelled"),
        "merge": (!order.quote()).then_some("error.merge_state"),
    });
    out["price_count"] = json!(db::count(
        cx.c,
        "SELECT count(*) FROM order_lines l JOIN orders o ON o.id = l.order_id WHERE l.item_id IN (SELECT item_id FROM order_lines WHERE order_id = ?1 AND item_id IS NOT NULL)
         AND o.id <> ?1 AND o.state = 'order' AND o.confirmed_day >= ?2 AND l.qty > 0",
        params![id, since(cx)],
    )?);
    out["match"] = if order.confirmed() { json!(matched(&lines)) } else { Value::Null };
    out["taxes"] = json!(taxes);
    out["lines"] = json!(shown);
    out["receipts"] = json!(receipts);
    out["bills"] = json!(bills);
    out["history"] = cx.history("order", id)?;
    Ok(out)
}

/// Prices are held against those of the last 365 days.
fn since(cx: &Cx) -> String {
    dates::text(dates::plus(cx.today, -364))
}

struct Past {
    order_id: i64,
    number: String,
    day: String,
    vendor: String,
    qty: i64,
    price: i64,
    amount: i64,
}

fn past(c: &Connection, item: i64, but: i64, since: &str, digits: u32) -> Out<Vec<Past>> {
    let sql = "SELECT o.id, o.number, o.confirmed_day, v.name, l.qty, l.price, l.discount FROM order_lines l JOIN orders o ON o.id = l.order_id JOIN vendors v ON v.id = o.vendor_id
               WHERE l.item_id = ?1 AND o.id <> ?2 AND o.state = 'order' AND o.confirmed_day >= ?3 AND l.qty > 0 ORDER BY o.confirmed_day DESC, l.id DESC";
    let rows = db::all(c, sql, params![item, but, since], |r| {
        let past = Past { order_id: r.get(0)?, number: r.get(1)?, day: r.get(2)?, vendor: r.get(3)?, qty: r.get(4)?, price: r.get(5)?, amount: 0 };
        Ok((past, r.get::<_, i64>(6)?))
    })?;
    rows.into_iter().map(|(p, discount)| Ok(Past { amount: calc::line(p.qty, p.price, discount, digits)?, price: vendors::net(p.price, discount), ..p })).collect()
}

pub fn prices(cx: &Cx, a: &Value) -> Rpc {
    let order_id = a["order_id"].as_i64().unwrap_or(0);
    let items: Vec<i64> = if order_id > 0 {
        load(cx.c, order_id)?;
        db::all(cx.c, "SELECT item_id FROM order_lines WHERE order_id = ?1 AND item_id IS NOT NULL GROUP BY item_id ORDER BY min(pos)", [order_id], |r| r.get(0))?
    } else {
        vec![id_of(a, "item_id")?]
    };
    let (digits, since) = (cx.digits()?, since(cx));
    let mut out = vec![];
    for id in items {
        let (name, code, unit): (String, String, String) =
            db::one(cx.c, "SELECT name, code, unit FROM items WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.ok_or_else(|| user("error.gone"))?;
        let rows = past(cx.c, id, order_id, &since, digits)?;
        let best = rows.iter().map(|r| r.price).min();
        let (qty, amount) = (calc::add(rows.iter().map(|r| r.qty))?, calc::add(rows.iter().map(|r| r.amount))?);
        let shown: Vec<Value> = rows
            .iter()
            .take(100)
            .map(|r| json!({ "order_id": r.order_id, "number": r.number, "day": r.day, "vendor": r.vendor, "qty": r.qty, "price": r.price, "amount": r.amount, "best": Some(r.price) == best }))
            .collect();
        out.push(json!({ "item_id": id, "name": name, "code": code, "unit": unit, "n": rows.len(), "qty": qty, "amount": amount, "mean": calc::mean(amount, qty, digits), "rows": shown }));
    }
    Ok(json!({ "items": out }))
}
