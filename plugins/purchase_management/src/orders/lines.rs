//! The lines of an order.
use super::field::{self, Found, held, put, raw, stored};
use super::{Order, answer, change, load};
use crate::cx::{Cx, id_of, number_of, text_of};
use crate::vendors;
use crate::{calc, dates, receipts};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::{Connection, params, params_from_iter};
use plugin_kit::serde_json::{Value, json};

pub const MOST_LINES: i64 = 300;
pub const MOST_QTY: i64 = 999_999_999_000;

#[derive(Clone, Debug)]
pub struct Line {
    pub id: i64,
    pub order_id: i64,
    pub kind: String,
    pub item_id: Option<i64>,
    pub name: String,
    pub code: String,
    pub body: String,
    pub billing: String,
    pub qty: i64,
    pub unit: String,
    pub price: i64,
    pub own_price: bool,
    pub own_discount: bool,
    pub discount: i64,
    pub tax: i64,
    pub arrival: String,
    pub own_arrival: bool,
    pub promised: String,
    /// Came and was not sent back.
    pub received: i64,
    /// On bills that are not cancelled, drafts too.
    pub billed: i64,
}

/// What came of the line `l` and stayed, and what of it is on bills.
pub const RECEIVED: &str = "coalesce((SELECT sum(CASE r.kind WHEN 'in' THEN rl.qty ELSE -rl.qty END) FROM receipt_lines rl JOIN receipts r ON r.id = rl.receipt_id
    WHERE rl.order_line_id = l.id AND r.state = 'done'), 0)";
pub const BILLED: &str = "coalesce((SELECT sum(bl.qty) FROM bill_lines bl JOIN bills b ON b.id = bl.bill_id WHERE bl.order_line_id = l.id AND b.state <> 'cancelled'), 0)";

fn select(c: &Connection, which: &str, of: &[i64]) -> Out<Vec<Line>> {
    let sql = format!(
        "SELECT l.id, l.order_id, l.kind, l.item_id, l.name, l.code, l.body, l.billing, l.qty, l.unit, l.price, l.own_price, l.discount, l.tax, l.arrival, l.own_arrival, l.promised,
           {RECEIVED}, {BILLED}, l.own_discount FROM order_lines l WHERE {which} ORDER BY l.pos, l.id"
    );
    Ok(db::all(c, &sql, params_from_iter(of), |r| {
        Ok(Line {
            id: r.get(0)?,
            order_id: r.get(1)?,
            kind: r.get(2)?,
            item_id: r.get(3)?,
            name: r.get(4)?,
            code: r.get(5)?,
            body: r.get(6)?,
            billing: r.get(7)?,
            qty: r.get(8)?,
            unit: r.get(9)?,
            price: r.get(10)?,
            own_price: r.get(11)?,
            discount: r.get(12)?,
            tax: r.get(13)?,
            arrival: r.get(14)?,
            own_arrival: r.get(15)?,
            promised: r.get(16)?,
            received: r.get(17)?,
            billed: r.get(18)?,
            own_discount: r.get(19)?,
        })
    })?)
}

pub fn of(c: &Connection, order_id: i64) -> Out<Vec<Line>> {
    select(c, "l.order_id = ?1", &[order_id])
}

pub fn one(c: &Connection, id: i64) -> Out<Line> {
    select(c, "l.id = ?1", &[id])?.pop().ok_or_else(|| user("error.gone"))
}

pub fn of_item(c: &Connection, order_id: i64, item_id: i64) -> Out<Vec<Line>> {
    select(c, "l.item_id = ?1 AND l.order_id = ?2", &[item_id, order_id])
}

impl Line {
    pub fn amount(&self, digits: u32) -> Out<i64> {
        calc::line(self.qty, self.price, self.discount, digits)
    }

    /// The quantity to be paid for: what came, or what was ordered when it is paid for first.
    pub fn basis(&self) -> i64 {
        if self.billing == "ordered" { self.qty } else { self.received }
    }

    pub fn to_bill(&self) -> i64 {
        self.basis() - self.billed
    }
}

pub fn qty_of(v: &Value) -> Out<Option<i64>> {
    if v.is_null() { Ok(None) } else { number_of(v, 0, MOST_QTY).map(Some) }
}

pub fn price_of(v: &Value) -> Out<i64> {
    number_of(v, 0, calc::MOST)
}

/// An item goes in with what the vendor and the item fill in. Without a quantity it is the smallest one the vendor sells.
pub fn add_item(cx: &Cx, order: &Order, item_id: i64, qty: Option<i64>, before: Option<i64>) -> Out<i64> {
    if vendors::sample_of(cx.c, "items", item_id)? != order.sample {
        return Err(user("error.sample_mixed"));
    }
    let pos = room(cx, order.id, before)?;
    let qty = match qty {
        Some(qty) => qty,
        None => vendors::least(&vendors::entries(cx.c, order.vendor_id, Some(item_id))?),
    };
    cx.c.execute(
        "INSERT INTO order_lines (order_id, kind, pos, item_id, name, code, body, billing, unit, tax) SELECT ?1, 'item', ?2, id, name, code, order_text, billing, unit, tax FROM items WHERE id = ?3",
        params![order.id, pos, item_id],
    )?;
    let id = cx.c.last_insert_rowid();
    fill(cx, order, id, item_id, qty)?;
    Ok(id)
}

/// Quantity, price and day of an item line as the vendor has them.
fn fill(cx: &Cx, order: &Order, id: i64, item_id: i64, qty: i64) -> Out<()> {
    let pick = vendors::pick(cx.c, order.vendor_id, item_id, qty, &order.deadline, order.id)?;
    let day = dates::text(dates::plus(order.starts(cx), pick.lead_days));
    cx.c.execute(
        "UPDATE order_lines SET qty = ?2, price = ?3, own_price = 0, own_discount = 0, discount = ?4, arrival = ?5, own_arrival = 0, promised = ?6 WHERE id = ?1",
        params![id, qty, pick.price, pick.discount, day, if order.confirmed() { day.as_str() } else { "" }],
    )?;
    Ok(())
}

/// The place for a new line: before a line, or the last one.
fn room(cx: &Cx, order_id: i64, before: Option<i64>) -> Out<i64> {
    if db::count(cx.c, "SELECT count(*) FROM order_lines WHERE order_id = ?1", [order_id])? >= MOST_LINES {
        return Err(user("error.too_many_lines"));
    }
    if let Some(before) = before {
        let pos: Option<i64> = db::one(cx.c, "SELECT pos FROM order_lines WHERE id = ?1 AND order_id = ?2", [before, order_id], |r| r.get(0))?;
        if let Some(pos) = pos {
            cx.c.execute("UPDATE order_lines SET pos = pos + 1 WHERE order_id = ?1 AND pos >= ?2", [order_id, pos])?;
            return Ok(pos);
        }
    }
    Ok(db::count(cx.c, "SELECT coalesce(max(pos), 0) + 1 FROM order_lines WHERE order_id = ?1", [order_id])?)
}

pub fn own_price(cx: &Cx, id: i64, price: i64) -> Out<()> {
    cx.c.execute("UPDATE order_lines SET price = ?2, own_price = 1 WHERE id = ?1", params![id, price])?;
    Ok(())
}

/// The line follows the vendor's prices for a quantity. What a person wrote stays: a price, a discount, a day.
fn follow(cx: &Cx, order: &Order, l: &Line, qty: i64) -> Out<()> {
    let Some(item) = l.item_id else { return Ok(()) };
    let pick = vendors::pick(cx.c, order.vendor_id, item, qty, &order.deadline, order.id)?;
    let day = if l.own_arrival { l.arrival.clone() } else { dates::text(dates::plus(order.starts(cx), pick.lead_days)) };
    cx.c.execute(
        "UPDATE order_lines SET price = ?2, discount = ?3, arrival = ?4 WHERE id = ?1",
        params![l.id, if l.own_price { l.price } else { pick.price }, if l.own_price || l.own_discount { l.discount } else { pick.discount }, day],
    )?;
    Ok(())
}

/// After another vendor or deadline.
pub fn refill_all(cx: &Cx, order_id: i64) -> Out<()> {
    let order = load(cx.c, order_id)?;
    of(cx.c, order_id)?.iter().try_for_each(|l| follow(cx, &order, l, l.qty))
}

/// The whole order comes on `day`, or, when it is empty, on the days of its lines again.
pub fn arrive(cx: &Cx, order: &Order, day: &str) -> Out<()> {
    for l in of(cx.c, order.id)?.into_iter().filter(|l| l.kind == "item") {
        put_arrival(cx, order, &l, day)?;
    }
    receipts::follow_days(cx, order.id)
}

fn put_arrival(cx: &Cx, order: &Order, l: &Line, day: &str) -> Out<()> {
    let (day, own) = match l.item_id {
        Some(item) if day.is_empty() => {
            let lead = vendors::pick(cx.c, order.vendor_id, item, l.qty, &order.deadline, order.id)?.lead_days;
            (dates::text(dates::plus(order.starts(cx), lead)), false)
        }
        _ => (day.to_string(), true),
    };
    cx.c.execute("UPDATE order_lines SET arrival = ?2, own_arrival = ?3 WHERE id = ?1", params![l.id, day, own])?;
    Ok(())
}

/// Another quantity. A price that was agreed on stays, and what is still to come follows.
pub fn change_qty(cx: &Cx, order: &Order, l: &Line, qty: i64) -> Out<()> {
    put(cx.c, "order_lines", "id", "qty", l.id, &json!(qty))?;
    if order.confirmed() { receipts::follow_qty(cx, l, qty) } else { follow(cx, order, l, qty) }
}

pub fn add(cx: &Cx, a: &Value) -> Rpc {
    let kind = s(a, "kind");
    change(cx, id_of(a, "order_id")?, a, |order| {
        let before = a["before"].as_i64();
        if kind == "section" || kind == "note" {
            let name = text_of(&a["name"], if kind == "note" { 2_000 } else { 200 })?;
            let pos = room(cx, order.id, before)?;
            cx.c.execute("INSERT INTO order_lines (order_id, kind, pos, name) VALUES (?1, ?2, ?3, ?4)", params![order.id, kind, pos, name])?;
            return Ok(Some(cx.c.last_insert_rowid()));
        }
        let item = a["item_id"].as_i64().ok_or_else(|| user("error.item_needed"))?;
        let id = add_item(cx, order, item, qty_of(&a["qty"])?, before)?;
        if !a["price"].is_null() {
            own_price(cx, id, price_of(&a["price"])?)?;
        }
        let l = one(cx.c, id)?;
        if order.confirmed() {
            receipts::follow_qty(cx, &Line { qty: 0, ..l.clone() }, l.qty)?;
        }
        cx.log("order", order.id, "changed", "line_added", "", &l.name, "")?;
        Ok(Some(id))
    })
}

pub fn set(cx: &Cx, a: &Value) -> Rpc {
    let l = one(cx.c, id_of(a, "id")?)?;
    let name = a["field"].as_str().unwrap_or_default();
    let v = &a["value"];
    let value = match name {
        "name" => json!(text_of(v, if l.kind == "note" { 2_000 } else { 200 })?),
        "body" => json!(text_of(v, 2_000)?),
        _ if l.kind != "item" => return Err(field::unknown(name)),
        "qty" => json!(number_of(v, 0, MOST_QTY)?),
        "price" if v.is_null() => Value::Null,
        "price" => json!(price_of(v)?),
        "discount" | "tax" => json!(number_of(v, 0, calc::WHOLE)?),
        "arrival" => json!(dates::or_none(v.as_str().unwrap_or_default())?),
        "item_id" => json!(v.as_i64().ok_or_else(|| user("error.item_needed"))?),
        _ => return Err(field::unknown(name)),
    };
    let now = stored(cx.c, "order_lines", "id", name, l.id)?;
    match held(a, name, &now, &value) {
        Found::Same => return answer(cx, l.order_id),
        Found::Clash(told) => return Ok(told),
        Found::New => {}
    }
    let item = l.item_id.unwrap_or(0);
    change(cx, l.order_id, a, |order| {
        match name {
            "qty" => change_qty(cx, order, &l, value.as_i64().unwrap_or(0))?,
            "price" => match value.as_i64() {
                Some(price) => own_price(cx, l.id, price)?,
                None => {
                    let pick = vendors::pick(cx.c, order.vendor_id, item, l.qty, &order.deadline, order.id)?;
                    cx.c.execute("UPDATE order_lines SET price = ?2, discount = ?3, own_price = 0 WHERE id = ?1", params![l.id, pick.price, if l.own_discount { l.discount } else { pick.discount }])?;
                }
            },
            "discount" => {
                cx.c.execute("UPDATE order_lines SET discount = ?2, own_discount = 1 WHERE id = ?1", params![l.id, value.as_i64()])?;
            }
            "arrival" => {
                put_arrival(cx, order, &l, value.as_str().unwrap_or_default())?;
                receipts::follow_days(cx, order.id)?;
            }
            "item_id" => {
                if order.confirmed() {
                    return Err(user("error.item_fixed"));
                }
                let to = value.as_i64().unwrap_or(0);
                if vendors::sample_of(cx.c, "items", to)? != order.sample {
                    return Err(user("error.sample_mixed"));
                }
                cx.c.execute(
                    "UPDATE order_lines SET (item_id, name, code, body, billing, unit, tax) = (SELECT id, name, code, order_text, billing, unit, tax FROM items WHERE id = ?2) WHERE id = ?1",
                    params![l.id, to],
                )?;
                fill(cx, order, l.id, to, l.qty)?;
            }
            _ => put(cx.c, "order_lines", "id", name, l.id, &value)?,
        }
        let (was, new) = if name == "item_id" { (l.name.clone(), one(cx.c, l.id)?.name) } else { (raw(&now), raw(&stored(cx.c, "order_lines", "id", name, l.id)?)) };
        cx.log("order", order.id, "changed", &format!("line:{name}"), &was, &new, &l.name)?;
        Ok(Some(l.id))
    })
}

pub fn shift(cx: &Cx, a: &Value) -> Rpc {
    let l = one(cx.c, id_of(a, "id")?)?;
    change(cx, l.order_id, a, |order| {
        let mut ids: Vec<i64> = db::all(cx.c, "SELECT id FROM order_lines WHERE order_id = ?1 AND id <> ?2 ORDER BY pos, id", [order.id, l.id], |r| r.get(0))?;
        let at = a["before"].as_i64().and_then(|before| ids.iter().position(|id| *id == before)).unwrap_or(ids.len());
        ids.insert(at, l.id);
        for (n, id) in ids.iter().enumerate() {
            put(cx.c, "order_lines", "id", "pos", *id, &json!(n + 1))?;
        }
        Ok(Some(l.id))
    })
}

pub fn delete(cx: &Cx, a: &Value) -> Rpc {
    let l = one(cx.c, id_of(a, "id")?)?;
    change(cx, l.order_id, a, |order| {
        remove(cx, order, &l)?;
        Ok(None)
    })
}

/// A line of a confirmed order stays, for its receipts and bills count on it.
pub fn remove(cx: &Cx, order: &Order, l: &Line) -> Out<()> {
    if order.confirmed() && l.kind == "item" {
        return Err(user("error.line_fixed"));
    }
    cx.c.execute("DELETE FROM order_lines WHERE id = ?1", [l.id])?;
    cx.log("order", order.id, "changed", "line_deleted", &l.name, "", "")
}

/// The first line of an item gets the quantity, and its other lines go.
pub fn only(cx: &Cx, order: &Order, item_id: i64, qty: i64) -> Out<()> {
    let mut mine = of_item(cx.c, order.id, item_id)?.into_iter();
    let first = mine.next();
    for l in mine {
        remove(cx, order, &l)?;
    }
    match first {
        Some(l) if qty == 0 => remove(cx, order, &l),
        Some(l) if l.qty == qty => Ok(()),
        Some(l) => {
            change_qty(cx, order, &l, qty)?;
            cx.log("order", order.id, "changed", "line:qty", &l.qty.to_string(), &qty.to_string(), &l.name)
        }
        None if qty == 0 => Ok(()),
        None => {
            let l = one(cx.c, add_item(cx, order, item_id, Some(qty), None)?)?;
            if order.confirmed() {
                receipts::follow_qty(cx, &Line { qty: 0, ..l.clone() }, qty)?;
            }
            cx.log("order", order.id, "changed", "line_added", "", &l.name, "")
        }
    }
}
