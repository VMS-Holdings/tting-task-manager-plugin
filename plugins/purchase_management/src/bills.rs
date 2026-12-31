//! Bills of the vendors, what they are for, and what was paid of them.
use crate::cx::{Cx, id_of, ids_of, number_of, text_of};
use crate::orders::field::{self, Found, Where, held, paged, raw, stored};
use crate::orders::{self, BILLED, MOST_LINES, MOST_QTY, RECEIVED, born, forget, lines_of, matched, terms_of};
use crate::receipts::same_rev;
use crate::vendors::{self, sample_of};
use crate::{calc, dates, undo};
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::rusqlite::{params, params_from_iter};
use plugin_kit::serde_json::{Map, Value, from_str, json};
use plugin_kit::{db, now_ms};

pub fn call(cx: &Cx, method: &str, a: &Value) -> Rpc {
    match method {
        "bills.summary" => summary(cx),
        "bills.list" => list(cx, a),
        "bills.get" => answer(cx, id_of(a, "id")?),
        "bills.match" => matching(cx, id_of(a, "id")?),
        "bills.from_orders" => from_orders(cx, a),
        "bills.create" => create(cx, a),
        "bills.set" => set(cx, a),
        "bills.line_add" => line_add(cx, a),
        "bills.line_set" => line_set(cx, a),
        "bills.line_delete" => line_delete(cx, a),
        "bills.join" => join(cx, id_of(a, "bill_line_id")?, Some(id_of(a, "order_line_id")?)),
        "bills.part" => join(cx, id_of(a, "bill_line_id")?, None),
        "bills.post" => post(cx, a),
        "bills.reopen" => step(cx, a, "draft"),
        "bills.cancel" => step(cx, a, "cancelled"),
        "bills.delete" => delete(cx, a),
        "payments.add" => pay(cx, a),
        "payments.set" => pay_set(cx, a),
        "payments.delete" => pay_delete(cx, a),
        _ => Err(not_found(method)),
    }
}

struct Bill {
    id: i64,
    vendor_id: i64,
    state: String,
    day: String,
    due: String,
    own_due: bool,
    terms: String,
    tax_own: String,
    total: i64,
    /// Has the sign of the total.
    paid: i64,
    rev: i64,
    sample: bool,
}

struct Line {
    id: i64,
    order_line_id: Option<i64>,
    order: Option<(i64, String)>,
    item_id: Option<i64>,
    name: String,
    code: String,
    qty: i64,
    unit: String,
    price: i64,
    discount: i64,
    tax: i64,
    /// Price and discount of the order line.
    agreed: Option<(i64, i64)>,
    /// What the order line leaves for this bill line.
    to_bill: Option<i64>,
}

fn load(cx: &Cx, id: i64) -> Out<Bill> {
    db::one(cx.c, "SELECT id, vendor_id, state, day, due, own_due, terms, tax_own, total, paid, rev, sample FROM bills WHERE id = ?1", [id], |r| {
        Ok(Bill { id: r.get(0)?, vendor_id: r.get(1)?, state: r.get(2)?, day: r.get(3)?, due: r.get(4)?, own_due: r.get(5)?, terms: r.get(6)?, tax_own: r.get(7)?, total: r.get(8)?, paid: r.get(9)?, rev: r.get(10)?, sample: r.get(11)? })
    })?
    .ok_or_else(|| user("error.gone"))
}

fn lines(cx: &Cx, bill: i64) -> Out<Vec<Line>> {
    let sql = format!(
        "SELECT x.id, x.order_line_id, o.id, o.number, x.item_id, x.name, coalesce(l.code, i.code, ''), x.qty, x.unit, x.price, x.discount, x.tax, l.price, l.discount,
           CASE WHEN l.id IS NOT NULL THEN CASE l.billing WHEN 'ordered' THEN l.qty ELSE {RECEIVED} END - {BILLED} + CASE WHEN t.state = 'cancelled' THEN 0 ELSE x.qty END END
         FROM bill_lines x JOIN bills t ON t.id = x.bill_id LEFT JOIN order_lines l ON l.id = x.order_line_id LEFT JOIN orders o ON o.id = l.order_id LEFT JOIN items i ON i.id = x.item_id
         WHERE x.bill_id = ?1 ORDER BY x.pos, x.id"
    );
    Ok(db::all(cx.c, &sql, [bill], |r| {
        Ok(Line {
            id: r.get(0)?,
            order_line_id: r.get(1)?,
            order: r.get::<_, Option<i64>>(2)?.zip(r.get::<_, Option<String>>(3)?),
            item_id: r.get(4)?,
            name: r.get(5)?,
            code: r.get(6)?,
            qty: r.get(7)?,
            unit: r.get(8)?,
            price: r.get(9)?,
            discount: r.get(10)?,
            tax: r.get(11)?,
            agreed: r.get::<_, Option<i64>>(12)?.zip(r.get::<_, Option<i64>>(13)?),
            to_bill: r.get(14)?,
        })
    })?)
}

impl Line {
    fn show(&self, digits: u32) -> Rpc {
        let mut note = vec![];
        if self.agreed.is_some_and(|(price, discount)| vendors::net(price, discount) != vendors::net(self.price, self.discount)) {
            note.push("price");
        }
        if self.to_bill.is_some_and(|n| self.qty > n) {
            note.push("over");
        }
        // With another discount only the prices after it can be held against each other.
        let agreed = self.agreed.map(|(price, discount)| if discount == self.discount { price } else { vendors::net(price, discount) });
        Ok(json!({ "id": self.id, "order_line_id": self.order_line_id, "order": self.order.as_ref().map(|(id, number)| json!({ "id": id, "number": number })), "item_id": self.item_id,
            "name": self.name, "code": self.code, "qty": self.qty, "unit": self.unit, "price": self.price, "discount": self.discount, "tax": self.tax,
            "amount": calc::line(self.qty, self.price, self.discount, digits)?, "order_price": agreed, "to_bill": self.to_bill, "note": note }))
    }
}

/// Net amount, the tax that holds and the one that is counted, for each rate.
fn rates(cx: &Cx, bill: &Bill) -> Out<Vec<(i64, i64, i64, i64)>> {
    let digits = cx.digits()?;
    let amounts = lines(cx, bill.id)?.iter().map(|l| Ok((l.tax, calc::line(l.qty, l.price, l.discount, digits)?))).collect::<Out<Vec<_>>>()?;
    let own = own_taxes(bill);
    Ok(calc::by_rate(&amounts)?.into_iter().map(|(rate, net, counted)| (rate, net, own[rate.to_string()].as_i64().unwrap_or(counted), counted)).collect())
}

fn own_taxes(bill: &Bill) -> Value {
    from_str(&bill.tax_own).unwrap_or_else(|_| json!({}))
}

/// Counts everything a bill shows from its lines and payments. Whatever changes one of them calls it.
pub fn refresh(cx: &Cx, id: i64) -> Out<()> {
    let bill = load(cx, id)?;
    let rates = rates(cx, &bill)?;
    let own = own_taxes(&bill);
    let kept: Map<String, Value> = rates.iter().filter(|r| !own[r.0.to_string()].is_null()).map(|r| (r.0.to_string(), json!(r.2))).collect();
    let (net, tax) = (calc::add(rates.iter().map(|r| r.1))?, calc::add(rates.iter().map(|r| r.2))?);
    let total = calc::add([net, tax])?;
    let paid = db::count(cx.c, "SELECT coalesce(sum(amount), 0) FROM payments WHERE bill_id = ?1", [id])?;
    let due = match dates::parse(&bill.day) {
        _ if bill.own_due => bill.due,
        Some(day) => dates::text(dates::due(day, &bill.terms)),
        None => String::new(),
    };
    cx.c.execute(
        "UPDATE bills SET net = ?2, tax = ?3, total = ?4, paid = ?5, due = ?6, tax_own = ?7, kind = CASE WHEN ?4 < 0 THEN 'refund' ELSE 'bill' END, rev = rev + 1 WHERE id = ?1",
        params![id, net, tax, total, if total < 0 { -paid } else { paid }, due, Value::Object(kept).to_string()],
    )?;
    Ok(())
}

pub fn rows(cx: &Cx, ids: &[i64]) -> Out<Vec<Value>> {
    let sql = "SELECT b.id, b.number, b.kind, b.vendor_id, v.name, b.vendor_ref, b.day, b.due, b.net, b.total, b.total - b.paid, b.state, b.paid, b.sample
               FROM bills b JOIN vendors v ON v.id = b.vendor_id WHERE b.id IN (SELECT value FROM json_each(?1))";
    let found = db::all(cx.c, sql, [json!(ids).to_string()], |r| {
        let (due, state, left): (String, String, i64) = (r.get(7)?, r.get(11)?, r.get(10)?);
        let pay = if state != "posted" { "" } else if left == 0 { "paid" } else if r.get::<_, i64>(12)? != 0 { "part" } else { "open" };
        Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "vendor_id": r.get::<_, i64>(3)?, "vendor": r.get::<_, String>(4)?, "vendor_ref": r.get::<_, String>(5)?,
            "day": r.get::<_, String>(6)?, "days_late": dates::parse(&due).map(|d| (cx.today - d).num_days()), "due": due, "net": r.get::<_, i64>(8)?, "total": r.get::<_, i64>(9)?, "left": left,
            "state": state, "pay": pay, "sample": r.get::<_, bool>(13)? }))
    })?;
    Ok(field::in_order(ids, found))
}

/// Posted and not settled.
pub const OPEN: &str = "b.state = 'posted' AND b.total <> b.paid";

fn tile(cx: &Cx, name: &str) -> Option<(String, Vec<String>)> {
    let (today, week) = (cx.day(), dates::text(dates::plus(cx.today, 7)));
    Some(match name {
        "late" => (format!("{OPEN} AND b.due < ?"), vec![today]),
        "today" => (format!("{OPEN} AND b.due = ?"), vec![today]),
        "week" => (format!("{OPEN} AND b.due > ? AND b.due <= ?"), vec![today, week]),
        "draft" => ("b.state = 'draft'".into(), vec![]),
        _ => return None,
    })
}

pub fn summary(cx: &Cx) -> Rpc {
    let mut out = json!({});
    for name in ["late", "today", "week", "draft"] {
        let Some((sql, args)) = tile(cx, name) else { continue };
        let (n, sum) = db::one(cx.c, &format!("SELECT count(*), coalesce(sum(b.total - b.paid), 0) FROM bills b WHERE {sql}"), params_from_iter(args), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?.unwrap_or_default();
        out[name] = json!({ "n": n, "sum": sum });
    }
    Ok(out)
}

const FROM: &str = "FROM bills b JOIN vendors v ON v.id = b.vendor_id";

fn filter(cx: &Cx, a: &Value) -> Where {
    let mut w = Where::new("1");
    w.find("b.number LIKE ? OR b.vendor_ref LIKE ? OR v.name LIKE ? OR EXISTS (SELECT 1 FROM bill_lines x WHERE x.bill_id = b.id AND x.name LIKE ?)", &s(a, "q"));
    if let Some((sql, args)) = tile(cx, &s(a, "tile")) {
        w.and(&sql, args);
    }
    match a["states"].as_array().filter(|v| !v.is_empty()) {
        Some(states) => w.and("b.state IN (SELECT value FROM json_each(?))", [json!(states).to_string()]),
        None => w.and("b.state <> 'cancelled'", None::<i64>),
    }
    if a["unpaid"] == true {
        w.and(OPEN, None::<i64>);
    }
    if let Some(id) = a["vendor_id"].as_i64() {
        w.and("b.vendor_id = ?", [id]);
    }
    w
}

/// Drafts first, then the newest; what is due is in the order it has to be paid.
fn order(a: &Value) -> &'static str {
    if matches!(s(a, "tile").as_str(), "late" | "today" | "week") { "b.due, b.id" } else { "b.state = 'draft' DESC, b.day DESC, b.id DESC" }
}

fn list(cx: &Cx, a: &Value) -> Rpc {
    let w = filter(cx, a);
    let sql = format!("SELECT count(*), coalesce(sum(b.net), 0), coalesce(sum(b.total), 0), coalesce(sum(b.total - b.paid), 0) {FROM} WHERE {}", w.sql);
    let mut out = db::one(cx.c, &sql, params_from_iter(&w.args), |r| Ok(json!({ "n": r.get::<_, i64>(0)?, "net": r.get::<_, i64>(1)?, "sum": r.get::<_, i64>(2)?, "left": r.get::<_, i64>(3)? })))?.unwrap_or_default();
    let (limit, offset) = paged(a);
    out["rows"] = json!(rows(cx, &w.page(cx.c, &format!("SELECT b.id {FROM}"), order(a), limit, offset)?)?);
    Ok(out)
}

/// Another bill of the vendor with the same number on it.
fn twin(cx: &Cx, id: i64) -> Out<Value> {
    let sql = "SELECT b.id, b.number FROM bills a JOIN bills b ON b.vendor_id = a.vendor_id AND b.id <> a.id AND lower(b.vendor_ref) = lower(a.vendor_ref) AND b.state <> 'cancelled'
               WHERE a.id = ?1 AND a.vendor_ref <> '' ORDER BY b.state = 'posted' DESC, b.id LIMIT 1";
    Ok(db::one(cx.c, sql, [id], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)? })))?.unwrap_or(Value::Null))
}

/// The orders a bill is for.
fn orders_of(cx: &Cx, id: i64) -> Out<Vec<i64>> {
    Ok(db::all(cx.c, "SELECT DISTINCT l.order_id FROM bill_lines x JOIN order_lines l ON l.id = x.order_line_id WHERE x.bill_id = ?1 ORDER BY 1", [id], |r| r.get(0))?)
}

/// How much of the orders of a bill is billed. None without an order.
fn share(cx: &Cx, id: i64) -> Out<Option<i64>> {
    let all = orders_of(cx, id)?.into_iter().map(|o| lines_of(cx.c, o)).collect::<Out<Vec<_>>>()?.concat();
    Ok(matched(&all))
}

fn paid_why(bill: &Bill) -> Option<&'static str> {
    (bill.paid != 0).then_some("error.has_payments")
}

pub fn get(cx: &Cx, id: i64) -> Rpc {
    let bill = load(cx, id)?;
    let digits = cx.digits()?;
    let mut out = rows(cx, &[id])?.pop().ok_or_else(|| user("error.gone"))?;
    for name in ["rev", "terms", "note", "source", "read_total", "tax", "paid"] {
        out[name] = stored(cx.c, "bills", "id", name, id)?;
    }
    out["own_due"] = json!(bill.own_due);
    out["taxes"] = json!(rates(cx, &bill)?.iter().map(|(rate, net, tax, counted)| json!({ "rate": rate, "net": net, "tax": tax, "counted": counted })).collect::<Vec<_>>());
    out["match"] = json!(share(cx, id)?);
    out["twin"] = twin(cx, id)?;
    out["orders"] = json!(db::all(
        cx.c,
        "SELECT id, number FROM orders WHERE id IN (SELECT l.order_id FROM bill_lines x JOIN order_lines l ON l.id = x.order_line_id WHERE x.bill_id = ?1) ORDER BY id",
        [id],
        |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)? }))
    )?);
    out["payments"] = json!(db::all(cx.c, "SELECT id, amount, day, method, note FROM payments WHERE bill_id = ?1 ORDER BY day, id", [id], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "amount": r.get::<_, i64>(1)?, "day": r.get::<_, String>(2)?, "method": r.get::<_, String>(3)?, "note": r.get::<_, String>(4)? }))
    })?);
    out["history"] = cx.history("bill", id)?;
    out["lines"] = json!(lines(cx, id)?.iter().map(|l| l.show(digits)).collect::<Out<Vec<_>>>()?);
    let is = |state: &str| bill.state == state;
    out["can"] = json!({
        "post": if is("posted") { Some("error.bill_posted") } else if is("cancelled") { Some("error.bill_cancelled") } else { None },
        "reopen": if is("draft") { Some("error.not_posted") } else { paid_why(&bill) },
        "cancel": if is("cancelled") { Some("error.bill_cancelled") } else { paid_why(&bill) },
        "delete": (!is("cancelled")).then_some("error.cancel_first"),
    });
    Ok(out)
}

fn answer(cx: &Cx, id: i64) -> Rpc {
    Ok(json!({ "bill": get(cx, id)? }))
}

fn matching(cx: &Cx, id: i64) -> Rpc {
    let bill = load(cx, id)?;
    let digits = cx.digits()?;
    let mut open = vec![];
    for order in db::all(cx.c, "SELECT id, number FROM orders WHERE vendor_id = ?1 AND state = 'order' AND billed = 'waiting' ORDER BY id LIMIT 300", [bill.vendor_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
        for l in lines_of(cx.c, order.0)?.iter().filter(|l| l.kind == "item" && l.to_bill() != 0) {
            open.push(json!({ "id": l.id, "order_id": order.0, "order": order.1, "name": l.name, "code": l.code, "unit": l.unit, "to_bill": l.to_bill(), "price": vendors::net(l.price, l.discount),
                "net": calc::line(l.to_bill(), l.price, l.discount, digits)? }));
        }
    }
    let mine = lines(cx, id)?.iter().map(|l| l.show(digits)).collect::<Out<Vec<_>>>()?;
    Ok(json!({ "bill": rows(cx, &[id])?.pop(), "share": share(cx, id)?, "bill_lines": mine, "order_lines": open }))
}

/// Changes a bill, counts it and its orders anew and remembers how they were. `also` is an order that joins by this.
fn change(cx: &Cx, bill: &Bill, also: Option<i64>, work: impl FnOnce() -> Out<()>) -> Rpc {
    let id = bill.id;
    let mut orders = orders_of(cx, id)?;
    orders.extend(also.filter(|o| !orders.contains(o)));
    let mut scopes: Vec<undo::Scope> = vec![("bills", "id", id), ("bill_lines", "bill_id", id), ("payments", "bill_id", id)];
    scopes.extend(orders.iter().map(|o| ("orders", "id", *o)));
    let before = undo::before(cx.c, &scopes)?;
    work()?;
    refresh(cx, id)?;
    for order in &orders {
        orders::refresh(cx, *order)?;
    }
    db::bump(cx.c)?;
    let mut out = answer(cx, id)?;
    out["undo"] = json!(undo::keep(cx.c, before, &[])?);
    Ok(out)
}

fn draft(bill: &Bill) -> Out<()> {
    match bill.state.as_str() {
        "draft" => Ok(()),
        "posted" => Err(user("error.bill_posted")),
        _ => Err(user("error.bill_cancelled")),
    }
}

fn new(cx: &Cx, vendor: i64, day: &str, terms: &str) -> Out<i64> {
    let sample = sample_of(cx.c, "vendors", vendor)?;
    cx.c.execute("INSERT INTO bills (vendor_id, day, terms, created_at, sample) VALUES (?1, ?2, ?3, ?4, ?5)", params![vendor, day, terms, now_ms(), sample])?;
    let id = cx.c.last_insert_rowid();
    born(cx, "bill", id)?;
    Ok(id)
}

struct NewLine {
    order_line_id: Option<i64>,
    item_id: Option<i64>,
    name: String,
    qty: i64,
    unit: String,
    price: i64,
    discount: i64,
    tax: i64,
}

fn put_line(cx: &Cx, bill: i64, l: &NewLine) -> Out<i64> {
    if db::count(cx.c, "SELECT count(*) FROM bill_lines WHERE bill_id = ?1", [bill])? >= MOST_LINES {
        return Err(user("error.too_many_lines"));
    }
    cx.c.execute(
        "INSERT INTO bill_lines (bill_id, pos, order_line_id, item_id, name, qty, unit, price, discount, tax)
         VALUES (?1, (SELECT coalesce(max(pos), 0) + 1 FROM bill_lines WHERE bill_id = ?1), ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![bill, l.order_line_id, l.item_id, l.name, l.qty, l.unit, l.price, l.discount, l.tax],
    )?;
    Ok(cx.c.last_insert_rowid())
}

/// One draft for each vendor, with what of the orders came and is on no bill yet.
fn from_orders(cx: &Cx, a: &Value) -> Rpc {
    let mut made: Vec<(i64, i64)> = vec![];
    let mut skipped = vec![];
    let ids = ids_of(a, "ids", 100)?;
    for id in &ids {
        let order = orders::load(cx.c, *id)?;
        let open: Vec<_> = if order.confirmed() { lines_of(cx.c, *id)?.into_iter().filter(|l| l.kind == "item" && l.to_bill() != 0).collect() } else { vec![] };
        if open.is_empty() {
            skipped.push(json!({ "id": id, "number": order.number }));
            continue;
        }
        let bill = match made.iter().find(|m| m.0 == order.vendor_id) {
            Some(m) => m.1,
            None => {
                let bill = new(cx, order.vendor_id, &cx.day(), &raw(&stored(cx.c, "orders", "id", "terms", *id)?))?;
                made.push((order.vendor_id, bill));
                bill
            }
        };
        for l in open {
            put_line(cx, bill, &NewLine { order_line_id: Some(l.id), item_id: l.item_id, qty: l.to_bill(), name: l.name, unit: l.unit, price: l.price, discount: l.discount, tax: l.tax })?;
        }
    }
    if made.is_empty() {
        return Err(user("error.nothing_to_bill"));
    }
    let mut out = vec![];
    for (_, bill) in &made {
        settle(cx, *bill)?;
        out.push(json!({ "id": bill, "number": "", "vendor": rows(cx, &[*bill])?.pop().map_or(Value::Null, |r| r["vendor"].clone()) }));
    }
    db::bump(cx.c)?;
    Ok(json!({ "bills": out, "skipped": skipped }))
}

fn settle(cx: &Cx, bill: i64) -> Out<()> {
    refresh(cx, bill)?;
    orders_of(cx, bill)?.into_iter().try_for_each(|order| orders::refresh(cx, order))
}

/// The order of a line that can stand on a bill of the vendor.
fn order_for(cx: &Cx, vendor: i64, order_line: i64) -> Out<orders::Order> {
    let order = orders::load(cx.c, orders::line(cx.c, order_line)?.order_id)?;
    if order.vendor_id != vendor {
        Err(user("error.other_vendor"))
    } else if !order.confirmed() {
        Err(user("error.order_first"))
    } else {
        Ok(order)
    }
}

fn clean(name: &str, v: &Value) -> Rpc {
    Ok(match name {
        "name" => json!(text_of(v, 200)?),
        "unit" => json!(text_of(v, 20)?),
        "qty" => json!(number_of(v, -MOST_QTY, MOST_QTY)?),
        "price" => json!(number_of(v, 0, calc::MOST)?),
        "discount" | "tax" => json!(number_of(v, 0, calc::WHOLE)?),
        "item_id" if v.is_null() => Value::Null,
        "item_id" => json!(v.as_i64().ok_or_else(|| user("error.item_needed"))?),
        _ => return Err(field::unknown(name)),
    })
}

/// A line as it was written. What is missing comes from the item.
fn line_from(cx: &Cx, bill: &Bill, v: &Value) -> Out<NewLine> {
    let given = |name: &str| if v[name].is_null() { Ok(None) } else { clean(name, &v[name]).map(Some) };
    let number = |name: &str| given(name).map(|v| v.and_then(|v| v.as_i64()));
    let text = |name: &str| given(name).map(|v| v.map(|v| raw(&v)));
    let mut l = NewLine { order_line_id: None, item_id: number("item_id")?, name: String::new(), qty: number("qty")?.unwrap_or(calc::ONE), unit: String::new(), price: 0, discount: 0, tax: cx.own()?.tax };
    if let Some(line) = v["order_line_id"].as_i64() {
        order_for(cx, bill.vendor_id, line)?;
        l.order_line_id = Some(line);
        l.item_id = orders::line(cx.c, line)?.item_id;
    }
    if let Some(item) = l.item_id {
        same_kind(cx, bill, item)?;
        let day = if bill.day.is_empty() { cx.day() } else { bill.day.clone() };
        let pick = vendors::pick(cx.c, bill.vendor_id, item, l.qty.abs(), &day, 0)?;
        (l.price, l.discount) = (pick.price, pick.discount);
        (l.name, l.unit, l.tax) = db::one(cx.c, "SELECT name, unit, tax FROM items WHERE id = ?1", [item], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.ok_or_else(|| user("error.gone"))?;
    }
    if let Some(price) = number("price")? {
        (l.price, l.discount) = (price, 0);
    }
    l.discount = number("discount")?.unwrap_or(l.discount);
    l.tax = number("tax")?.unwrap_or(l.tax);
    l.name = text("name")?.unwrap_or(l.name);
    l.unit = text("unit")?.unwrap_or(l.unit);
    Ok(l)
}

fn same_kind(cx: &Cx, bill: &Bill, item: i64) -> Out<()> {
    if sample_of(cx.c, "items", item)? == bill.sample { Ok(()) } else { Err(user("error.sample_mixed")) }
}

fn create(cx: &Cx, a: &Value) -> Rpc {
    let vendor = a["vendor_id"].as_i64().ok_or_else(|| user("error.vendor_needed"))?;
    sample_of(cx.c, "vendors", vendor)?;
    let id = new(cx, vendor, &dates::or_none(&s(a, "day"))?, &raw(&stored(cx.c, "vendors", "id", "terms", vendor)?))?;
    let read_total = if a["read_total"].is_null() { None } else { Some(number_of(&a["read_total"], -calc::MOST, calc::MOST)?) };
    cx.c.execute(
        "UPDATE bills SET vendor_ref = ?2, source = ?3, read_total = ?4, note = ?5 WHERE id = ?1",
        params![id, text_of(&a["vendor_ref"], 120)?, text_of(&a["source"], 100_000)?, read_total, text_of(&a["note"], 2_000)?],
    )?;
    let bill = load(cx, id)?;
    for line in a["lines"].as_array().into_iter().flatten() {
        put_line(cx, id, &line_from(cx, &bill, line)?)?;
    }
    settle(cx, id)?;
    let due = dates::or_none(&s(a, "due"))?;
    if !due.is_empty() && due != load(cx, id)?.due {
        cx.c.execute("UPDATE bills SET due = ?2, own_due = 1 WHERE id = ?1", params![id, due])?;
    }
    db::bump(cx.c)?;
    answer(cx, id)
}

fn set(cx: &Cx, a: &Value) -> Rpc {
    let bill = load(cx, id_of(a, "id")?)?;
    let name = a["field"].as_str().unwrap_or_default();
    let v = &a["value"];
    if name == "tax_own" {
        return set_tax(cx, &bill, a);
    }
    let value = match name {
        "vendor_id" => json!(v.as_i64().ok_or_else(|| user("error.vendor_needed"))?),
        "vendor_ref" => json!(text_of(v, 120)?),
        "note" => json!(text_of(v, 2_000)?),
        "terms" => terms_of(cx, v)?,
        "day" => json!(dates::or_none(v.as_str().unwrap_or_default())?),
        "due" if v.is_null() || v == "" => Value::Null,
        "due" => json!(dates::text(dates::need(v.as_str().unwrap_or_default())?)),
        _ => return Err(field::unknown(name)),
    };
    if name == "due" && value.is_null() && !bill.own_due {
        return answer(cx, bill.id);
    }
    let now = stored(cx.c, "bills", "id", name, bill.id)?;
    match held(a, name, &now, &value) {
        Found::Same => return answer(cx, bill.id),
        Found::Clash(told) => return Ok(told),
        Found::New => {}
    }
    if !(name == "note" || (name == "due" && bill.state == "posted")) {
        draft(&bill)?;
    }
    let mut shown = (raw(&now), raw(&value));
    if name == "vendor_id" {
        let vendor = |v: &Value| stored(cx.c, "vendors", "id", "name", v.as_i64().unwrap_or(0)).map(|v| raw(&v));
        shown = (vendor(&now)?, vendor(&value)?);
    }
    let mut out = change(cx, &bill, None, || {
        match name {
            "vendor_id" => {
                let to = value.as_i64().unwrap_or(0);
                if !orders_of(cx, bill.id)?.is_empty() {
                    return Err(user("error.bill_has_orders"));
                }
                let sample = sample_of(cx.c, "vendors", to)?;
                if sample != bill.sample && lines(cx, bill.id)?.iter().any(|l| l.item_id.is_some()) {
                    return Err(user("error.sample_mixed"));
                }
                cx.c.execute("UPDATE bills SET (vendor_id, terms, sample) = (SELECT id, terms, sample FROM vendors WHERE id = ?2) WHERE id = ?1", params![bill.id, to])?;
            }
            "due" => {
                cx.c.execute("UPDATE bills SET own_due = ?2, due = coalesce(?3, '') WHERE id = ?1", params![bill.id, !value.is_null(), value.as_str()])?;
            }
            _ => field::put(cx.c, "bills", "id", name, bill.id, &value)?,
        }
        cx.log("bill", bill.id, "changed", if name == "vendor_ref" { "bill_ref" } else { name }, &shown.0, &shown.1, "")
    })?;
    if let Some(out) = out.as_object_mut() {
        out.remove("undo");
    }
    Ok(out)
}

/// The tax of one rate as the vendor's paper has it, or, without a tax, the counted one again.
fn set_tax(cx: &Cx, bill: &Bill, a: &Value) -> Rpc {
    let rate = number_of(&a["value"]["rate"], 0, calc::WHOLE)?;
    let rates = rates(cx, bill)?;
    let (_, net, now, counted) = *rates.iter().find(|r| r.0 == rate).ok_or_else(|| user("error.no_rate"))?;
    let tax = &a["value"]["tax"];
    let tax = if tax.is_null() { counted } else { number_of(tax, -net.abs(), net.abs())? };
    match held(a, "tax_own", &json!(now), &json!(tax)) {
        Found::Same => return answer(cx, bill.id),
        Found::Clash(told) => return Ok(told),
        Found::New => {}
    }
    draft(bill)?;
    let mut own = own_taxes(bill);
    own[rate.to_string()] = if tax == counted { Value::Null } else { json!(tax) };
    change(cx, bill, None, || {
        field::put(cx.c, "bills", "id", "tax_own", bill.id, &json!(own.to_string()))?;
        cx.log("bill", bill.id, "changed", "tax_own", &now.to_string(), &tax.to_string(), "")
    })
}

fn line_add(cx: &Cx, a: &Value) -> Rpc {
    let bill = load(cx, id_of(a, "bill_id")?)?;
    draft(&bill)?;
    let line = line_from(cx, &bill, a)?;
    let also = line.order_line_id.map(|l| order_for(cx, bill.vendor_id, l).map(|o| o.id)).transpose()?;
    let made = std::cell::Cell::new(0);
    let mut out = change(cx, &bill, also, || {
        made.set(put_line(cx, bill.id, &line)?);
        cx.log("bill", bill.id, "changed", "line_added", "", &line.name, "")
    })?;
    out["line_id"] = json!(made.get());
    Ok(out)
}

fn bill_of(cx: &Cx, table: &str, id: i64) -> Out<Bill> {
    load(cx, stored(cx.c, table, "id", "bill_id", id)?.as_i64().unwrap_or(0))
}

fn line_set(cx: &Cx, a: &Value) -> Rpc {
    let id = id_of(a, "id")?;
    let bill = bill_of(cx, "bill_lines", id)?;
    let name = a["field"].as_str().unwrap_or_default();
    let value = clean(name, &a["value"])?;
    let now = stored(cx.c, "bill_lines", "id", name, id)?;
    match held(a, name, &now, &value) {
        Found::Same => return answer(cx, bill.id),
        Found::Clash(told) => return Ok(told),
        Found::New => {}
    }
    draft(&bill)?;
    let title = raw(&stored(cx.c, "bill_lines", "id", "name", id)?);
    let mut shown = (raw(&now), raw(&value));
    if name == "item_id" {
        if let Some(item) = value.as_i64() {
            same_kind(cx, &bill, item)?;
        }
        if !stored(cx.c, "bill_lines", "id", "order_line_id", id)?.is_null() {
            return Err(user("error.line_joined"));
        }
        let item = |v: &Value| v.as_i64().map_or(Ok(String::new()), |id| stored(cx.c, "items", "id", "name", id).map(|v| raw(&v)));
        shown = (item(&now)?, item(&value)?);
    }
    change(cx, &bill, None, || {
        field::put(cx.c, "bill_lines", "id", name, id, &value)?;
        cx.log("bill", bill.id, "changed", &format!("line:{name}"), &shown.0, &shown.1, &title)
    })
}

fn line_delete(cx: &Cx, a: &Value) -> Rpc {
    let id = id_of(a, "id")?;
    let bill = bill_of(cx, "bill_lines", id)?;
    draft(&bill)?;
    let name = raw(&stored(cx.c, "bill_lines", "id", "name", id)?);
    change(cx, &bill, None, || {
        cx.c.execute("DELETE FROM bill_lines WHERE id = ?1", [id])?;
        cx.log("bill", bill.id, "changed", "line_deleted", &name, "", "")
    })
}

/// Says which order line a bill line is for, or that it is for none. The amounts stay as they are.
fn join(cx: &Cx, line: i64, order_line: Option<i64>) -> Rpc {
    let bill = bill_of(cx, "bill_lines", line)?;
    if bill.state == "cancelled" {
        return Err(user("error.bill_cancelled"));
    }
    let to = order_line.map(|l| -> Out<_> { Ok((orders::line(cx.c, l)?, order_for(cx, bill.vendor_id, l)?)) }).transpose()?;
    let now = stored(cx.c, "bill_lines", "id", "order_line_id", line)?;
    if to.is_some() && !now.is_null() && now.as_i64() != order_line {
        return Err(user("error.line_joined"));
    }
    if now.as_i64() != order_line {
        change(cx, &bill, to.as_ref().map(|t| t.1.id), || {
            cx.c.execute("UPDATE bill_lines SET order_line_id = ?2, item_id = coalesce(?3, item_id) WHERE id = ?1", params![line, order_line, to.as_ref().and_then(|t| t.0.item_id)])?;
            let (was, order) = (raw(&stored(cx.c, "bill_lines", "id", "name", line)?), to.as_ref().map(|t| t.1.number.clone()).unwrap_or_default());
            cx.log("bill", bill.id, "changed", "line:order", "", &order, &was)
        })?;
    }
    matching(cx, bill.id)
}

fn post(cx: &Cx, a: &Value) -> Rpc {
    let bill = load(cx, id_of(a, "id")?)?;
    draft(&bill)?;
    same_rev(a, bill.rev)?;
    let day = dates::parse(&bill.day).ok_or_else(|| user("error.no_day"))?;
    if lines(cx, bill.id)?.is_empty() {
        return Err(user("error.bill_empty"));
    }
    let twin = twin(cx, bill.id)?;
    if !twin.is_null() && a["force"] != true {
        return Ok(json!({ "twin": twin }));
    }
    if stored(cx.c, "bills", "id", "number", bill.id)? == "" {
        let month = day.format("%Y/%m").to_string();
        let number = format!("BILL/{month}/{:04}", cx.next(&format!("bill:{month}"))?);
        field::put(cx.c, "bills", "id", "number", bill.id, &json!(number))?;
    }
    turn(cx, &bill, "posted")?;
    refresh(cx, bill.id)?;
    db::bump(cx.c)?;
    answer(cx, bill.id)
}

fn turn(cx: &Cx, bill: &Bill, to: &str) -> Out<()> {
    cx.c.execute("UPDATE bills SET state = ?2 WHERE id = ?1", params![bill.id, to])?;
    cx.log("bill", bill.id, "changed", "state", &bill.state, to, "")
}

/// Back to a draft, or cancelled. What was paid stands in the way of both.
fn step(cx: &Cx, a: &Value, to: &str) -> Rpc {
    let bill = load(cx, id_of(a, "id")?)?;
    if bill.state == to {
        return if to == "draft" { Err(user("error.not_posted")) } else { answer(cx, bill.id) };
    }
    if let Some(why) = paid_why(&bill) {
        return Err(user(why));
    }
    change(cx, &bill, None, || turn(cx, &bill, to))
}

fn delete(cx: &Cx, a: &Value) -> Rpc {
    let bill = load(cx, id_of(a, "id")?)?;
    if bill.state != "cancelled" {
        return Err(user("error.cancel_first"));
    }
    forget(cx, "bill", bill.id)?;
    cx.c.execute("DELETE FROM bills WHERE id = ?1", [bill.id])?;
    db::bump(cx.c)?;
    Ok(json!({}))
}

fn method_of(v: &Value) -> Out<String> {
    let method = v.as_str().unwrap_or("transfer");
    if ["transfer", "card", "cash", "offset", "other"].contains(&method) { Ok(method.into()) } else { Err(user("error.failed")) }
}

/// More than nothing and not more than what is left. For a refund it is what came back.
fn amount_of(v: &Value, left: i64) -> Out<i64> {
    let amount = number_of(v, 1, calc::MOST)?;
    if amount > left.abs() { Err(user("error.pay_more")) } else { Ok(amount) }
}

fn pay(cx: &Cx, a: &Value) -> Rpc {
    let bill = load(cx, id_of(a, "bill_id")?)?;
    if bill.state != "posted" {
        return Err(user("error.post_first"));
    }
    same_rev(a, bill.rev)?;
    let left = bill.total - bill.paid;
    if left == 0 {
        return Err(user("error.paid_up"));
    }
    let amount = amount_of(&a["amount"], left)?;
    let day = if a["day"].is_null() { cx.day() } else { dates::text(dates::need(&s(a, "day"))?) };
    let (method, note) = (method_of(&a["method"])?, text_of(&a["note"], 500)?);
    change(cx, &bill, None, || {
        cx.c.execute("INSERT INTO payments (bill_id, amount, day, method, note, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![bill.id, amount, day, method, note, now_ms()])?;
        cx.log("bill", bill.id, "changed", "payment", "", &amount.to_string(), "")
    })
}

fn pay_set(cx: &Cx, a: &Value) -> Rpc {
    let id = id_of(a, "id")?;
    let bill = bill_of(cx, "payments", id)?;
    let was = stored(cx.c, "payments", "id", "amount", id)?.as_i64().unwrap_or(0);
    let amount = if a["amount"].is_null() { was } else { amount_of(&a["amount"], (bill.total - bill.paid).abs() + was)? };
    let mut fields = vec![("amount", json!(amount))];
    if !a["day"].is_null() {
        fields.push(("day", json!(dates::text(dates::need(&s(a, "day"))?))));
    }
    if !a["method"].is_null() {
        fields.push(("method", json!(method_of(&a["method"])?)));
    }
    if !a["note"].is_null() {
        fields.push(("note", json!(text_of(&a["note"], 500)?)));
    }
    change(cx, &bill, None, || {
        for (name, v) in &fields {
            field::put(cx.c, "payments", "id", name, id, v)?;
        }
        if amount == was { Ok(()) } else { cx.log("bill", bill.id, "changed", "payment", &was.to_string(), &amount.to_string(), "") }
    })
}

fn pay_delete(cx: &Cx, a: &Value) -> Rpc {
    let id = id_of(a, "id")?;
    let bill = bill_of(cx, "payments", id)?;
    let was = stored(cx.c, "payments", "id", "amount", id)?;
    change(cx, &bill, None, || {
        cx.c.execute("DELETE FROM payments WHERE id = ?1", [id])?;
        cx.log("bill", bill.id, "changed", "payment", &raw(&was), "", "")
    })
}
