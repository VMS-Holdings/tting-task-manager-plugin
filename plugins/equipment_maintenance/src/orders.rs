//! Purchase orders: what was asked for, what it costs and what came.
use crate::common::{Cx, PRICE, QTY, amount, day, divide, exact, id, minor, number, prefs, text, units};
use crate::parts::{self, amount_of, name_of};
use crate::{files, state, story};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{Row, params};
use plugin_kit::serde_json::{Value, from_str, json};
use std::collections::HashMap;

// ---------- numbers ----------
#[derive(Debug, Clone, PartialEq)]
pub struct Extra {
    pub name: String,
    pub percent: bool,
    /// Whole ten-thousandths of the currency's main unit, or of a percent.
    pub value: i64,
}

impl Extra {
    fn amount(&self, subtotal: i64, currency: &str) -> i64 {
        if self.percent {
            divide(i128::from(subtotal) * i128::from(self.value), i128::from(100 * PRICE))
        } else {
            divide(i128::from(self.value) * i128::from(minor(currency)), i128::from(PRICE))
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sums {
    pub subtotal: i64,
    pub extras: Vec<i64>,
    pub total: i64,
}

/// `lines` are quantity and price. Every line is rounded before it is added.
pub fn sums(lines: impl Iterator<Item = (i64, i64)>, extras: &[Extra], currency: &str) -> Sums {
    let subtotal = lines.map(|(qty, price)| amount(qty, price, currency)).sum();
    let extras: Vec<i64> = extras.iter().map(|e| e.amount(subtotal, currency)).collect();
    Sums { subtotal, total: subtotal + extras.iter().sum::<i64>(), extras }
}

/// The state of an approved order by what came of each item: (ordered, got).
pub fn state_of(items: &[(i64, i64)]) -> &'static str {
    if items.iter().all(|(qty, got)| got >= qty) {
        "received"
    } else if items.iter().any(|(_, got)| *got > 0) {
        "partial"
    } else {
        "approved"
    }
}

// ---------- stored ----------
#[derive(Debug, Clone, Default)]
struct Order {
    id: i64,
    version: i64,
    number: String,
    vendor: Option<i64>,
    due: Option<String>,
    note: String,
    status: String,
    approved: Option<i64>,
    done: Option<i64>,
    reason: String,
    extras: Vec<Extra>,
    created: i64,
    updated: i64,
    sample: bool,
}

const COLUMNS: &str = "id, version, number, vendor_id, due, note, status, approved, done, reason, extras, created, updated, sample";

fn read_row(r: &Row) -> plugin_kit::rusqlite::Result<Order> {
    let extras: Vec<Value> = from_str(&r.get::<_, String>(10)?).unwrap_or_default();
    let extra = |e: &Value| Extra { name: e["name"].as_str().unwrap_or_default().into(), percent: e["kind"] == "percent", value: e["value"].as_i64().unwrap_or(0) };
    Ok(Order {
        id: r.get(0)?,
        version: r.get(1)?,
        number: r.get(2)?,
        vendor: r.get(3)?,
        due: r.get(4)?,
        note: r.get(5)?,
        status: r.get(6)?,
        approved: r.get(7)?,
        done: r.get(8)?,
        reason: r.get(9)?,
        extras: extras.iter().map(extra).collect(),
        created: r.get(11)?,
        updated: r.get(12)?,
        sample: r.get(13)?,
    })
}

fn one(x: &Cx, id: i64) -> Out<Option<Order>> {
    Ok(db::one(x.c, &format!("SELECT {COLUMNS} FROM orders WHERE id = ?1"), [id], read_row)?)
}

fn there(x: &Cx, a: &Value) -> Out<Order> {
    one(x, id(a, "id")?)?.ok_or_else(|| user("error.gone"))
}

#[derive(Debug, Clone, PartialEq)]
struct Item {
    id: i64,
    part: Option<i64>,
    name: String,
    vendor_code: String,
    qty: i64,
    price: i64,
    got: i64,
}

/// Items by their order. The name of a part is the one it has now.
fn items(x: &Cx, order: Option<i64>) -> Out<HashMap<i64, Vec<Item>>> {
    let sql = "SELECT i.order_id, i.id, i.part_id, COALESCE(p.name, i.name), i.vendor_code, i.qty, i.price, COALESCE(g.got, 0)
        FROM order_items i LEFT JOIN parts p ON p.id = i.part_id LEFT JOIN (SELECT item_id, SUM(qty) AS got FROM receipt_items GROUP BY item_id) g ON g.item_id = i.id
        WHERE ?1 IS NULL OR i.order_id = ?1 ORDER BY i.order_id, i.seq, i.id";
    let mut out: HashMap<i64, Vec<Item>> = HashMap::new();
    for (order, item) in db::all(x.c, sql, [order], |r| {
        Ok((r.get(0)?, Item { id: r.get(1)?, part: r.get(2)?, name: r.get(3)?, vendor_code: r.get(4)?, qty: r.get(5)?, price: r.get(6)?, got: r.get(7)? }))
    })? {
        out.entry(order).or_default().push(item);
    }
    Ok(out)
}

fn items_of(x: &Cx, order: i64) -> Out<Vec<Item>> {
    Ok(items(x, Some(order))?.remove(&order).unwrap_or_default())
}

fn set_status(x: &Cx, o: &Order, to: &str) -> Out<()> {
    if o.status == to {
        return Ok(());
    }
    x.c.execute("UPDATE orders SET status = ?2, updated = ?3, version = version + 1 WHERE id = ?1", params![o.id, to, x.now])?;
    story::tell(x, "order", o.id, "changed", json!({ "field": "status", "from": o.status, "to": to }))
}

// ---------- changes ----------
fn read_items(x: &Cx, a: &Value, had: &[Item]) -> Out<Vec<Item>> {
    let given = a["items"].as_array().filter(|l| !l.is_empty()).ok_or_else(|| user("bad.items"))?;
    let mut out: Vec<Item> = vec![];
    for i in given {
        let before = i["id"].as_i64().and_then(|id| had.iter().find(|h| h.id == id)).filter(|h| !out.iter().any(|o| o.id == h.id));
        let part = i["part"].as_i64();
        let known = match part {
            None => None,
            Some(part) => {
                let sql = "SELECT name, vendor_code, price FROM parts WHERE id = ?1 AND (deleted IS NULL OR ?2)";
                let kept = before.is_some_and(|b| b.part == Some(part));
                let found = db::one(x.c, sql, params![part, kept], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<i64>>(2)?)))?;
                Some(found.ok_or_else(|| user("bad.items"))?)
            }
        };
        let name = known.as_ref().map_or(text(i, "name", 255)?, |k| k.0.clone());
        if name.is_empty() {
            return Err(user("bad.items"));
        }
        let vendor_code = if i["vendor_code"].is_string() { text(i, "vendor_code", 100)? } else { known.as_ref().map(|k| k.1.clone()).unwrap_or_default() };
        let price = amount_of(i, "price", PRICE)?.or(known.and_then(|k| k.2)).unwrap_or(0);
        let qty = exact(&i["qty"], QTY).filter(|n| *n > 0).ok_or_else(|| user("bad.qty"))?;
        out.push(Item { id: before.map_or(0, |b| b.id), part, name, vendor_code, qty, price, got: before.map_or(0, |b| b.got) });
    }
    let touched = |h: &&Item| h.got != 0 && !out.iter().any(|o| o.id == h.id && o.part == h.part);
    if had.iter().any(|h| touched(&h)) {
        return Err(user("error.order_item_received"));
    }
    Ok(out)
}

fn read_extras(a: &Value) -> Out<Vec<Extra>> {
    let mut out = vec![];
    for e in a["extras"].as_array().into_iter().flatten() {
        let name = text(e, "name", 100)?;
        let value = units(&e["value"], PRICE).ok_or_else(|| user("bad.extras"))?;
        out.push(Extra { name, percent: e["kind"] == "percent", value });
    }
    Ok(out)
}

fn shown(x: &Cx, o: &Order, items: &[Item], currency: &str) -> Out<Vec<(&'static str, Value, bool)>> {
    let vendor: Option<String> = db::one(x.c, "SELECT name FROM names WHERE id = ?1", [o.vendor], |r| r.get(0))?;
    let sums = sums(items.iter().map(|i| (i.qty, i.price)), &o.extras, currency);
    let lines: Vec<String> = items.iter().map(|i| format!("{} {}", i.name, number(i.qty, QTY))).collect();
    Ok(vec![
        ("number", json!(o.number), true),
        ("vendor", json!(vendor), true),
        ("due_day", json!(o.due), true),
        ("note", json!(o.note), false),
        ("items", json!(lines.join(", ")), false),
        ("amount", number(sums.total, minor(currency)), true),
    ])
}

fn new_number(x: &Cx) -> Out<String> {
    loop {
        let number = format!("PO-{}", x.number("order")?);
        if db::count(x.c, "SELECT COUNT(*) FROM orders WHERE number = ?1", [&number])? == 0 {
            return Ok(number);
        }
    }
}

pub fn save(x: &Cx, a: &Value) -> Rpc {
    let currency = prefs(x)?.currency;
    let known = a["id"].as_i64();
    let old = match known {
        Some(id) => match one(x, id)? {
            None => return Ok(json!({ "gone": true })),
            Some(o) => o,
        },
        None => Order { status: "waiting".into(), ..Order::default() },
    };
    if let Some(id) = known
        && let Some(answer) = state::clash(x, a, "order", id, old.version)?
    {
        return Ok(answer);
    }
    if matches!(old.status.as_str(), "done" | "cancelled") {
        return Err(user("error.order_closed"));
    }
    let had = if known.is_some() { items_of(x, old.id)? } else { vec![] };
    let mut new = old.clone();
    if a.get("vendor").is_some() {
        new.vendor = name_of(x, a, "vendor", "vendors")?;
    }
    if a.get("due").is_some() {
        let empty = a["due"].is_null() || a["due"] == "";
        new.due = if empty { None } else { Some(day(&a["due"]).ok_or_else(|| user("bad.due"))?.to_string()) };
    }
    if a.get("note").is_some() {
        new.note = text(a, "note", 4000)?;
    }
    if a.get("extras").is_some() {
        new.extras = read_extras(a)?;
    }
    let rows = if known.is_none() || a.get("items").is_some() { read_items(x, a, &had)? } else { had.clone() };
    if sums(rows.iter().map(|i| (i.qty, i.price)), &new.extras, &currency).total < 0 {
        return Err(user("bad.extras"));
    }
    let number = text(a, "number", 50)?;
    if !number.is_empty() {
        new.number = number;
    } else if known.is_none() {
        new.number = new_number(x)?;
    }
    if db::count(x.c, "SELECT COUNT(*) FROM orders WHERE number = ?1 COLLATE NOCASE AND id <> ?2", params![new.number, old.id])? > 0 {
        return Err(user("bad.number"));
    }
    if known.is_none() {
        x.c.execute("INSERT INTO orders (number, created, updated) VALUES (?1, ?2, ?2)", params![new.number, x.now])?;
        new.id = x.c.last_insert_rowid();
        story::tell(x, "order", new.id, "made", json!({}))?;
    } else {
        story::tell_changes(x, "order", new.id, &shown(x, &old, &had, &currency)?, &shown(x, &new, &rows, &currency)?)?;
    }
    let extras: Vec<Value> = new.extras.iter().map(|e| json!({ "name": e.name, "kind": if e.percent { "percent" } else { "amount" }, "value": e.value })).collect();
    let sql = "UPDATE orders SET number = ?2, vendor_id = ?3, due = ?4, note = ?5, extras = ?6, updated = ?7, version = version + ?8 WHERE id = ?1";
    x.c.execute(sql, params![new.id, new.number, new.vendor, new.due, new.note, json!(extras).to_string(), x.now, i64::from(known.is_some())])?;
    put_items(x, new.id, &had, &rows)?;
    let status = match old.status.as_str() {
        "waiting" | "rejected" => "waiting",
        _ => state_of(&rows.iter().map(|i| (i.qty, i.got)).collect::<Vec<_>>()),
    };
    set_status(x, &new, status)?;
    if old.status == "rejected" {
        x.c.execute("UPDATE orders SET reason = '' WHERE id = ?1", [new.id])?;
    }
    Ok(json!({ "id": new.id, "number": new.number }))
}

fn put_items(x: &Cx, order: i64, had: &[Item], rows: &[Item]) -> Out<()> {
    for gone in had.iter().filter(|h| !rows.iter().any(|r| r.id == h.id)) {
        x.c.execute("DELETE FROM receipt_items WHERE item_id = ?1", [gone.id])?;
        x.c.execute("DELETE FROM order_items WHERE id = ?1", [gone.id])?;
    }
    for (seq, i) in rows.iter().enumerate() {
        let known = (i.id > 0).then_some(i.id);
        let sql = "INSERT INTO order_items (id, order_id, seq, part_id, name, vendor_code, qty, price) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            ON CONFLICT (id) DO UPDATE SET seq = excluded.seq, part_id = excluded.part_id, name = excluded.name, vendor_code = excluded.vendor_code, qty = excluded.qty, price = excluded.price";
        x.c.execute(sql, params![known, order, seq as i64, i.part, i.name, i.vendor_code, i.qty, i.price])?;
    }
    Ok(())
}

/// Moves an order on when it is in one of `from`.
fn step(x: &Cx, a: &Value, from: &[&str], to: &str) -> Out<Order> {
    let o = there(x, a)?;
    if !from.contains(&o.status.as_str()) {
        return Err(user("error.order_moved"));
    }
    set_status(x, &o, to)?;
    Ok(o)
}

pub fn approve(x: &Cx, a: &Value) -> Rpc {
    let o = step(x, a, &["waiting"], "approved")?;
    x.c.execute("UPDATE orders SET approved = ?2 WHERE id = ?1", [o.id, x.now])?;
    Ok(json!({ "id": o.id }))
}

pub fn reject(x: &Cx, a: &Value) -> Rpc {
    let reason = text(a, "reason", 1000)?;
    let o = step(x, a, &["waiting"], "rejected")?;
    x.c.execute("UPDATE orders SET reason = ?2 WHERE id = ?1", params![o.id, reason])?;
    Ok(json!({ "id": o.id }))
}

pub fn cancel(x: &Cx, a: &Value) -> Rpc {
    let reason = text(a, "reason", 1000)?;
    let o = there(x, a)?;
    // What came and was all taken back again no longer holds the order.
    if items_of(x, o.id)?.iter().any(|i| i.got != 0) {
        return Err(user("error.order_received"));
    }
    step(x, a, &["waiting", "approved", "rejected"], "cancelled")?;
    x.c.execute("UPDATE orders SET reason = ?2 WHERE id = ?1", params![o.id, reason])?;
    Ok(json!({ "id": o.id }))
}

pub fn complete(x: &Cx, a: &Value) -> Rpc {
    let o = step(x, a, &["partial", "received"], "done")?;
    x.c.execute("UPDATE orders SET done = ?2 WHERE id = ?1", [o.id, x.now])?;
    Ok(json!({ "id": o.id }))
}

pub fn reopen(x: &Cx, a: &Value) -> Rpc {
    let o = there(x, a)?;
    let got: Vec<(i64, i64)> = items_of(x, o.id)?.iter().map(|i| (i.qty, i.got)).collect();
    step(x, a, &["done"], state_of(&got))?;
    x.c.execute("UPDATE orders SET done = NULL WHERE id = ?1", [o.id])?;
    Ok(json!({ "id": o.id }))
}

pub fn receive(x: &Cx, a: &Value) -> Rpc {
    let o = there(x, a)?;
    if !matches!(o.status.as_str(), "approved" | "partial" | "received") {
        return Err(user("error.order_moved"));
    }
    let note = text(a, "note", 1000)?;
    let mut rows = items_of(x, o.id)?;
    let mut lines = vec![];
    for l in a["lines"].as_array().into_iter().flatten() {
        let qty = exact(&l["qty"], QTY).ok_or_else(|| user("bad.qty"))?;
        if qty == 0 {
            continue;
        }
        let item = rows.iter_mut().find(|i| Some(i.id) == l["item"].as_i64()).ok_or_else(|| user("error.gone"))?;
        item.got += qty;
        lines.push((item.id, item.part, qty, amount_of(l, "price", PRICE)?.unwrap_or(item.price)));
    }
    if lines.is_empty() || rows.iter().any(|i| i.got < 0) {
        return Err(user("bad.qty"));
    }
    x.c.execute("INSERT INTO receipts (order_id, at, note) VALUES (?1, ?2, ?3)", params![o.id, x.now, note])?;
    let receipt = x.c.last_insert_rowid();
    for (item, part, qty, price) in &lines {
        x.c.execute("INSERT INTO receipt_items (receipt_id, item_id, qty, price) VALUES (?1, ?2, ?3, ?4)", [receipt, *item, *qty, *price])?;
        if let Some(part) = part {
            parts::change(x, *part, *qty, "order", Some(o.id), Some(*price), &note, x.now)?;
        }
    }
    story::tell(x, "order", o.id, "order_got", json!({ "n": lines.len() }))?;
    x.c.execute("UPDATE orders SET updated = ?2, version = version + 1 WHERE id = ?1", [o.id, x.now])?;
    set_status(x, &o, state_of(&rows.iter().map(|i| (i.qty, i.got)).collect::<Vec<_>>()))?;
    Ok(json!({ "id": o.id }))
}

// ---------- reading ----------
fn row(x: &Cx, o: &Order, items: &[Item], currency: &str) -> Value {
    let mut part_ids: Vec<i64> = items.iter().filter_map(|i| i.part).collect();
    part_ids.sort_unstable();
    part_ids.dedup();
    let open = matches!(o.status.as_str(), "waiting" | "approved" | "partial");
    let total = sums(items.iter().map(|i| (i.qty, i.price)), &o.extras, currency).total;
    json!({
        "id": o.id, "number": o.number, "vendor": o.vendor, "items": items.len(), "total": number(total, minor(currency)), "status": o.status, "due": o.due,
        "late": open && o.due.as_deref().and_then(|d| d.parse::<chrono::NaiveDate>().ok()).is_some_and(|d| d < x.today()), "created": o.created, "sample": o.sample, "part_ids": part_ids,
    })
}

/// Rows for `state`.
pub fn rows(x: &Cx) -> Out<Vec<Value>> {
    let currency = prefs(x)?.currency;
    let items = items(x, None)?;
    let orders = db::all(x.c, &format!("SELECT {COLUMNS} FROM orders ORDER BY id DESC"), [], read_row)?;
    Ok(orders.iter().map(|o| row(x, o, items.get(&o.id).map_or(&[], Vec::as_slice), &currency)).collect())
}

pub fn detail(x: &Cx, id: i64) -> Rpc {
    let o = one(x, id)?.ok_or_else(|| user("error.gone"))?;
    let currency = prefs(x)?.currency;
    let unit = minor(&currency);
    let items = items_of(x, id)?;
    let sums = sums(items.iter().map(|i| (i.qty, i.price)), &o.extras, &currency);
    let lines = "SELECT l.item_id, l.qty, l.price, l.receipt_id FROM receipt_items l JOIN receipts r ON r.id = l.receipt_id WHERE r.order_id = ?1 ORDER BY l.id";
    let lines: Vec<(i64, i64, i64, i64)> = db::all(x.c, lines, [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    let worth = |item: Option<i64>| lines.iter().filter(|l| item.is_none_or(|item| l.0 == item)).map(|l| amount(l.1, l.2, &currency)).sum::<i64>();
    let counts = parts::counts(x)?;
    let highs: HashMap<i64, i64> = db::all(x.c, "SELECT id, high FROM parts WHERE high IS NOT NULL", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    let over = |i: &Item| {
        let Some((c, high)) = i.part.and_then(|p| Some((counts.get(&p)?, highs.get(&p)?))) else { return false };
        match o.status.as_str() {
            "waiting" | "approved" | "partial" => c.stock + c.ordered > *high && i.qty > i.got,
            "rejected" => c.stock + c.ordered + i.qty > *high,
            _ => false,
        }
    };
    let rows: Vec<Value> = items
        .iter()
        .map(|i| {
            json!({
                "id": i.id, "part": i.part, "name": i.name, "vendor_code": i.vendor_code, "qty": number(i.qty, QTY), "got": number(i.got, QTY), "price": number(i.price, PRICE),
                "got_amount": number(worth(Some(i.id)), unit), "amount": number(amount(i.qty, i.price, &currency), unit), "over": over(i),
            })
        })
        .collect();
    let extras: Vec<Value> = o
        .extras
        .iter()
        .zip(&sums.extras)
        .map(|(e, n)| json!({ "name": e.name, "kind": if e.percent { "percent" } else { "amount" }, "value": number(e.value, PRICE), "amount": number(*n, unit) }))
        .collect();
    let receipts = db::all(x.c, "SELECT id, at, note FROM receipts WHERE order_id = ?1 ORDER BY at, id", [id], |r| {
        let receipt: i64 = r.get(0)?;
        let of: Vec<Value> = lines.iter().filter(|l| l.3 == receipt).map(|l| json!({ "item": l.0, "qty": number(l.1, QTY), "price": number(l.2, PRICE) })).collect();
        Ok(json!({ "id": receipt, "at": r.get::<_, i64>(1)?, "note": r.get::<_, String>(2)?, "lines": of }))
    })?;
    let mut out = row(x, &o, &items, &currency);
    state::add(&mut out, json!({
        "version": o.version, "files": files::of(x, "order", id)?, "story": story::of(x, "order", id)?, "note": o.note, "reason": o.reason, "approved": o.approved, "done": o.done,
        "updated": o.updated, "items": rows, "extras": extras,
        "sums": { "subtotal": number(sums.subtotal, unit), "extras": number(sums.extras.iter().sum(), unit), "total": number(sums.total, unit), "got": number(worth(None), unit) },
        "receipts": receipts,
    }));
    Ok(out)
}
