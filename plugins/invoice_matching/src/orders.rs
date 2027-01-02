//! Copies of orders, kept only to compare invoices with.
use crate::files;
use crate::invoices::order_line_json;
use crate::model::{self, LINES_MAX, Order, OrderLine, crossed};
use crate::num::{self, Dec, money_text};
use crate::recheck::{self, Touch, event};
use crate::suppliers;
use crate::words;
use crate::world;
use plugin_kit::db::{all, one};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Map, Value, json};

const FIELDS: [&str; 8] = ["number", "supplier", "ship", "currency", "subtotal", "tax", "total", "note"];

pub fn get(c: &Connection, id: i64) -> Out<Order> {
    model::order(c, id)?.ok_or_else(|| user("error.not_there"))
}

fn field(o: &Order, f: &str) -> Value {
    let money = |n: Option<i64>| json!(n.map(|n| money_text(n.into(), &o.currency)));
    match f {
        "number" => json!(o.number), "supplier" => json!(o.supplier), "ship" => json!(o.ship), "currency" => json!(o.currency),
        "subtotal" => money(o.subtotal), "tax" => money(o.tax), "total" => money(o.total), _ => json!(o.note),
    }
}

/// What the list shows of an order. `billed` counts every invoice that was not rejected.
fn head(o: &Order, e: &world::Earlier) -> Value {
    let total = o.total_or_sum();
    let percent = total.filter(|t| *t > 0).and_then(|t| Dec::int(e.total.into()).mul(Dec::int(100))?.div(Dec::int(t.into()), 1)).map(|p| p.trim().to_string());
    json!({ "id": o.id, "number": o.number, "supplier": o.supplier_id.map(|id| json!({ "id": id, "name": o.supplier })), "ship": o.ship, "currency": o.currency,
        "total": total.map(|t| money_text(t.into(), &o.currency)), "billed": money_text(e.total.into(), &o.currency), "percent": percent, "sample": o.sample })
}

pub fn list(c: &Connection, args: &Value, most: usize) -> Rpc {
    let q = args["q"].as_str().unwrap_or_default().trim().to_lowercase();
    let offset = args["offset"].as_u64().unwrap_or(0) as usize;
    let sql = "SELECT o.id, o.number || ' ' || coalesce(s.name, '') || ' ' || o.ship || ' ' || coalesce((SELECT group_concat(text || ' ' || part_no, ' ') FROM order_lines WHERE order_id = o.id), '')
               FROM orders o LEFT JOIN suppliers s ON s.id = o.supplier_id ORDER BY o.at DESC, o.id DESC";
    let found: Vec<i64> = all(c, sql, [], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))?.into_iter().filter(|(_, t)| q.is_empty() || t.to_lowercase().contains(&q)).map(|(id, _)| id).collect();
    let mut rows = vec![];
    for id in found.iter().skip(offset).take(most) {
        let o = get(c, *id)?;
        let mut row = head(&o, &world::earlier(c, &o, i64::MAX, o.sample)?);
        row["invoices"] = json!(one(c, "SELECT count(*) FROM invoices WHERE order_id = ?1", [id], |r| r.get::<_, i64>(0))?);
        rows.push(row);
    }
    Ok(json!({ "rows": rows, "count": found.len(), "more": found.len() > offset + most }))
}

/// The approved invoices that keep an order from being removed.
pub fn locked_by(c: &Connection, id: i64) -> Out<Vec<Value>> {
    Ok(all(c, "SELECT id, number FROM invoices WHERE order_id = ?1 AND state = 'approved' ORDER BY id", [id], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)? })))?)
}

pub fn json(c: &Connection, id: i64) -> Rpc {
    let o = get(c, id)?;
    let e = world::earlier(c, &o, i64::MAX, o.sample)?;
    let mut out = head(&o, &e);
    let invoices = all(c, "SELECT id, number, received, total, currency, state, result FROM invoices WHERE order_id = ?1 ORDER BY id DESC", [id], |r| {
        let cur: String = r.get(4)?;
        let total = r.get::<_, Option<i64>>(3)?.map(|n| money_text(n.into(), &cur));
        Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)?, "received": r.get::<_, String>(2)?, "total": total, "currency": cur, "state": r.get::<_, String>(5)?, "result": r.get::<_, String>(6)? }))
    })?;
    let lines: Vec<Value> = o.lines.iter().enumerate().map(|(n, l)| {
        let billed = e.lines.get(&l.id).copied().unwrap_or_default().qty;
        let mut j = order_line_json(l, &o.currency);
        j["n"] = json!(n + 1);
        j["billed"] = json!(billed.trim().to_string());
        j["left"] = json!(l.qty.and_then(|q| q.sub(billed)).map(|d| d.trim().to_string()));
        j
    }).collect();
    out["rev"] = json!(o.rev);
    out["set"] = Value::Object(FIELDS.iter().map(|f| ((*f).to_string(), field(&o, f))).collect());
    out["lines"] = json!(lines);
    out["invoices"] = json!(invoices);
    out["files"] = json!(files::of_order(c, &o)?);
    out["locked_by"] = json!(locked_by(c, id)?);
    Ok(out)
}

fn raw(v: &Value, k: &str) -> String {
    v[k].as_str().map(String::from).or_else(|| v[k].is_number().then(|| v[k].to_string())).unwrap_or_default()
}

pub fn line_of(sent: &Value, was: Option<&OrderLine>, currency: &str) -> Out<OrderLine> {
    let s = |k: &str, max: usize| words::flat(sent[k].as_str().unwrap_or_default(), max);
    let old = was.cloned().unwrap_or_default();
    let same = |new: Option<Dec>, old: Option<Dec>| if new.is_some() && new == old { old } else { new };
    let mut l = OrderLine {
        id: old.id, text: s("text", 500), part_no: s("part_no", 60), unit: s("unit", 20), qty: same(num::typed(&raw(sent, "qty"), |x| num::qty(x.value))?, old.qty),
        price: same(num::typed(&raw(sent, "price"), |x| num::price(x.value))?, old.price), amount: num::typed(&raw(sent, "amount"), |x| num::money(x, currency))?,
        received: if sent.get("received").is_some() { num::typed(&raw(sent, "received"), |x| num::qty(x.value))? } else { old.received },
    };
    if old.id > 0 && old.amount.is_none() && l.amount == old.net(currency) {
        l.amount = None;
    }
    Ok(l)
}

fn put_fields(c: &Connection, o: &mut Order, set: &Map<String, Value>) -> Out<()> {
    let text = |f: &str| set.get(f).map(|x| x.as_str().unwrap_or_default().to_string());
    if let Some(t) = text("currency") {
        let new = suppliers::currency(&t)?;
        if new != o.currency {
            let (from, to) = (std::mem::replace(&mut o.currency, new.clone()), num::digits(&new));
            let moved = |n: Option<i64>| n.and_then(|n| i64::try_from(num::money_dec(n.into(), &from).minor(to)?).ok());
            (o.subtotal, o.tax, o.total) = (moved(o.subtotal), moved(o.tax), moved(o.total));
            o.lines.iter_mut().for_each(|l| l.amount = moved(l.amount));
        }
    }
    if let Some(t) = text("supplier") {
        o.supplier_id = suppliers::ensure(c, &t, o.sample)?;
        o.supplier = o.supplier_id.map(|id| suppliers::get(c, id)).transpose()?.map(|s| s.name).unwrap_or_default();
    }
    if let Some(t) = text("number") {
        o.number = words::flat(&t, 60);
    }
    if let Some(t) = text("ship") {
        o.ship = words::flat(&t, 120);
    }
    if let Some(t) = text("note") {
        o.note = words::clip(&t, 2000);
    }
    let cur = o.currency.clone();
    for (f, at) in [("subtotal", &mut o.subtotal), ("tax", &mut o.tax), ("total", &mut o.total)] {
        if let Some(t) = text(f) {
            *at = num::typed(&t, |x| num::money(x, &cur))?;
        }
    }
    Ok(())
}

pub fn save(c: &Connection, args: &Value) -> Rpc {
    let was = match args["id"].as_i64() {
        Some(id) => match model::order(c, id)? {
            Some(o) => o,
            None => return Ok(json!({ "gone": true })),
        },
        None => Order { at: plugin_kit::now_ms(), ..Order::default() },
    };
    let empty = Map::new();
    let set = args["set"].as_object().unwrap_or(&empty);
    let mut o = was.clone();
    put_fields(c, &mut o, set)?;
    if words::number_key(&o.number).is_empty() {
        return Err(user("error.order_number"));
    }
    if o.supplier_id.is_none() {
        return Err(user("error.supplier"));
    }
    if o.currency.is_empty() {
        return Err(user("error.currency"));
    }
    let same = "SELECT id FROM orders WHERE number_key = ?1 AND supplier_id = ?2 AND sample = ?3 AND id <> ?4";
    if let Some(id) = one(c, same, params![words::number_key(&o.number), o.supplier_id, o.sample, o.id], |r| r.get::<_, i64>(0))? {
        return Ok(json!({ "exists": { "id": id } }));
    }
    let mut lines = false;
    if let Some(sent) = args["lines"].as_array() {
        if sent.len() > LINES_MAX {
            return Err(user("error.too_many_lines"));
        }
        let mut new: Vec<OrderLine> = vec![];
        for x in sent {
            let old = x["id"].as_i64().and_then(|id| o.lines.iter().find(|l| l.id == id)).filter(|l| new.iter().all(|n| n.id != l.id));
            new.push(line_of(x, old, &o.currency)?);
        }
        lines = format!("{new:?}") != format!("{:?}", o.lines);
        o.lines = new;
    }
    let opened = args["rev"].as_i64().unwrap_or(was.rev);
    let changed: Vec<&str> = FIELDS.into_iter().filter(|f| set.contains_key(*f) && field(&was, f) != field(&o, f)).collect();
    let mut conflict: Vec<Value> = changed.iter().filter(|f| crossed(&was.revs, f, opened)).map(|f| json!({ "field": f, "now": field(&was, f), "mine": field(&o, f) })).collect();
    if lines && crossed(&was.revs, "lines", opened) {
        let all = |o: &Order| o.lines.iter().map(|l| order_line_json(l, &o.currency)).collect::<Vec<_>>();
        conflict.push(json!({ "field": "lines", "now": all(&was), "mine": all(&o) }));
    }
    if !conflict.is_empty() && args["force"] != true {
        return Ok(json!({ "conflict": conflict, "rev": was.rev }));
    }
    o.rev = was.rev + 1;
    for f in changed.into_iter().chain(lines.then_some("lines")) {
        o.revs.insert(f.into(), o.rev);
    }
    let touch = Touch { orders: args["id"].as_i64().into_iter().collect(), ..Touch::default() };
    let (id, linked) = recheck::around(c, touch, |c| {
        free_lines(c, &was, &o)?;
        model::put_order(c, &mut o)?;
        if let Some(file) = args["file"].as_i64() {
            c.execute("UPDATE files SET order_id = ?2 WHERE id = ?1 AND order_id IS NULL AND invoice_id IS NULL", [file, o.id])?;
        }
        if was.id > 0 && words::number_key(&was.number) != words::number_key(&o.number) {
            renumbered(c, o.id, &o.number)?;
        }
        let (linked, left) = recheck::attach(c, o.id)?;
        if was.supplier_id != o.supplier_id {
            suppliers::sweep(c, was.supplier_id)?;
        }
        Ok(((o.id, linked), Touch { orders: left.into_iter().chain([o.id]).collect(), ..Touch::default() }))
    })?;
    Ok(json!({ "order": json(c, id)?, "linked": linked }))
}

/// A pair a person chose goes with the line it points to. "Not in the order" stays.
fn free_lines(c: &Connection, was: &Order, now: &Order) -> Out<()> {
    for l in was.lines.iter().filter(|l| now.lines.iter().all(|n| n.id != l.id)) {
        c.execute("UPDATE invoice_lines SET hand = 0 WHERE order_line_id = ?1", [l.id])?;
    }
    Ok(())
}

/// Open invoices that were attached by the old number let go.
fn renumbered(c: &Connection, id: i64, number: &str) -> Out<()> {
    let sql = "SELECT id, order_no FROM invoices WHERE order_id = ?1 AND order_hand = 0 AND state IN ('new', 'hold')";
    for (invoice, no) in all(c, sql, [id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
        if words::number_key(&no) != words::number_key(number) {
            let mut v = model::get(c, invoice)?;
            v.order_id = None;
            v.rev += 1;
            recheck::pair(c, &mut v)?;
            model::put(c, &mut v)?;
            event(c, invoice, "plugin", "unlinked", "", "", "")?;
        }
    }
    Ok(())
}

pub fn received(c: &Connection, id: i64, rows: &[Value]) -> Rpc {
    let mut o = get(c, id)?;
    for row in rows {
        let l = o.lines.iter_mut().find(|l| Some(l.id) == row["line"].as_i64()).ok_or_else(|| user("error.not_there"))?;
        l.received = num::typed(&raw(row, "received"), |x| num::qty(x.value))?;
    }
    recheck::around(c, Touch::order(id), |c| {
        o.rev += 1;
        o.revs.insert("lines".into(), o.rev);
        model::put_order(c, &mut o)?;
        Ok(((), Touch::default()))
    })?;
    Ok(json!({ "order": json(c, id)? }))
}

pub fn deletable(c: &Connection, id: i64) -> Out<Order> {
    let o = get(c, id)?;
    if locked_by(c, id)?.is_empty() { Ok(o) } else { Err(user("error.approved_attached")) }
}

pub fn delete(c: &Connection, id: i64, data: &std::path::Path) -> Rpc {
    let o = deletable(c, id)?;
    let paths = files::paths(c, "order_id", id)?;
    recheck::around(c, Touch::order(id), |c| {
        for invoice in all(c, "SELECT id FROM invoices WHERE order_id = ?1", [id], |r| r.get::<_, i64>(0))? {
            event(c, invoice, "plugin", "unlinked", "", "", "")?;
        }
        c.execute("UPDATE invoice_lines SET hand = 0 WHERE order_line_id IN (SELECT id FROM order_lines WHERE order_id = ?1)", [id])?;
        c.execute("UPDATE invoices SET order_hand = 0, rev = rev + 1 WHERE order_id = ?1", [id])?;
        c.execute("DELETE FROM orders WHERE id = ?1", [id])?;
        suppliers::sweep(c, o.supplier_id)?;
        Ok(((), Touch::default()))
    })?;
    files::remove(c, data, &paths)?;
    Ok(json!({}))
}
