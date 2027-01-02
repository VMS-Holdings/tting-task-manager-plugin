//! Vendors, what they ask for an item, and which of their prices holds.
use crate::cx::{Cx, id_of, number_of, text_of};
use crate::orders::field::{self, Where, paged};
use crate::orders::{list, terms_of};
use crate::{bills, calc, dates};
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::rusqlite::{Connection, params, params_from_iter};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{db, now_ms};
use std::collections::HashMap;

pub fn call(cx: &Cx, method: &str, a: &Value) -> Rpc {
    match method {
        "vendors.list" => list(cx, a),
        "vendors.get" => get(cx, id_of(a, "id")?),
        "vendors.save" => save(cx, a),
        "vendors.hide" => hide(cx, "vendors", a),
        "vendors.delete" => delete(cx, id_of(a, "id")?),
        "prices.save" => save_price(cx, a),
        "prices.delete" => delete_price(cx, id_of(a, "id")?),
        _ => Err(not_found(method)),
    }
}

/// One line of a vendor's price list.
#[derive(Clone, Debug)]
pub struct Entry {
    pub item_id: i64,
    pub min_qty: i64,
    price: i64,
    discount: i64,
    lead_days: i64,
    from_day: String,
    to_day: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub price: i64,
    pub discount: i64,
    pub lead_days: i64,
}

/// A price with its discount taken off.
pub fn net(price: i64, discount: i64) -> i64 {
    ((i128::from(price) * i128::from(calc::WHOLE - discount) + i128::from(calc::WHOLE / 2)) / i128::from(calc::WHOLE)) as i64
}

impl Entry {
    pub fn net(&self) -> i64 {
        net(self.price, self.discount)
    }

    /// The first and the last day are days on which it holds.
    fn holds(&self, day: &str) -> bool {
        (self.from_day.is_empty() || self.from_day.as_str() <= day) && (self.to_day.is_empty() || day <= self.to_day.as_str())
    }

    fn pick(&self) -> Pick {
        Pick { price: self.price, discount: self.discount, lead_days: self.lead_days }
    }
}

/// The price list of a vendor, for one item or all, the oldest line first.
pub fn entries(c: &Connection, vendor_id: i64, item_id: Option<i64>) -> Out<Vec<Entry>> {
    let sql = format!("SELECT item_id, min_qty, price, discount, lead_days, from_day, to_day FROM prices WHERE vendor_id = ?1 AND {} ORDER BY id", if item_id.is_some() { "item_id = ?2" } else { "?2 IS NULL" });
    Ok(db::all(c, &sql, params![vendor_id, item_id], |r| {
        Ok(Entry { item_id: r.get(0)?, min_qty: r.get(1)?, price: r.get(2)?, discount: r.get(3)?, lead_days: r.get(4)?, from_day: r.get(5)?, to_day: r.get(6)? })
    })?)
}

/// The smallest quantity the vendor sells of an item, 1 when nobody wrote it.
pub fn least(entries: &[Entry]) -> i64 {
    entries.iter().map(|e| e.min_qty).min().filter(|n| *n > 0).unwrap_or(calc::ONE)
}

/// The next larger quantity that has a price of its own.
pub fn next_tier<'a>(entries: &'a [Entry], qty: i64, day: &str) -> Option<&'a Entry> {
    entries.iter().filter(|e| e.min_qty > qty && e.holds(day)).min_by_key(|e| (e.min_qty, e.net()))
}

/// `but` is the order it is for: what stands in that one is no agreement of before. 0 for none.
pub fn pick(c: &Connection, vendor_id: i64, item_id: i64, qty: i64, day: &str, but: i64) -> Out<Pick> {
    pick_from(c, &entries(c, vendor_id, Some(item_id))?, vendor_id, item_id, qty, day, but)
}

/// The cheapest price that holds for this quantity and day. Without one it is what the item costs, and for a vendor without a price
/// list what was agreed on with them the last time.
pub fn pick_from(c: &Connection, entries: &[Entry], vendor_id: i64, item_id: i64, qty: i64, day: &str, but: i64) -> Out<Pick> {
    let exact = |e: &Entry| i128::from(e.price) * i128::from(calc::WHOLE - e.discount);
    // Of equal ones `min_by_key` takes the first, and the last written has to win.
    if let Some(best) = entries.iter().rev().filter(|e| e.min_qty <= qty && e.holds(day)).min_by_key(|e| exact(e)) {
        return Ok(best.pick());
    }
    if entries.is_empty() {
        let sql = "SELECT l.price, l.discount, l.promised, o.confirmed_day FROM order_lines l JOIN orders o ON o.id = l.order_id
                   WHERE l.item_id = ?1 AND o.vendor_id = ?2 AND o.id <> ?3 AND o.state = 'order' ORDER BY o.confirmed_day DESC, l.id DESC LIMIT 1";
        let last = db::one(c, sql, [item_id, vendor_id, but], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?;
        if let Some((price, discount, promised, confirmed)) = last {
            let lead_days = dates::parse(&promised).zip(dates::parse(&confirmed)).map_or(0, |(a, b)| (a - b).num_days().max(0));
            return Ok(Pick { price, discount, lead_days });
        }
    }
    let cost: Option<i64> = db::one(c, "SELECT cost FROM items WHERE id = ?1", [item_id], |r| r.get(0))?.flatten();
    let lead_days = entries.iter().filter(|e| e.holds(day)).min_by_key(|e| e.min_qty).or(entries.last()).map_or(0, |e| e.lead_days);
    Ok(Pick { price: cost.unwrap_or(0), discount: 0, lead_days })
}

/// Whether a vendor or an item belongs to the example. Those and the person's own never meet in a document.
pub fn sample_of(c: &Connection, table: &str, id: i64) -> Out<bool> {
    db::one(c, &format!("SELECT sample FROM {table} WHERE id = ?1"), [id], |r| r.get(0))?.ok_or_else(|| user("error.gone"))
}

fn rows(cx: &Cx, ids: &[i64]) -> Out<Vec<Value>> {
    let on_time = list::on_time(cx.c, cx.today, Some(ids), None)?;
    let sql = "SELECT v.id, v.name, v.contact, v.email, v.phone, v.tax_id, v.hidden, v.sample,
        (SELECT count(*) FROM orders o WHERE o.vendor_id = v.id AND o.state = 'order' AND o.due <> ''),
        (SELECT coalesce(sum(b.total - b.paid), 0) FROM bills b WHERE b.vendor_id = v.id AND b.state = 'posted')
        FROM vendors v WHERE v.id IN (SELECT value FROM json_each(?1))";
    let found = db::all(cx.c, sql, [json!(ids).to_string()], |r| {
        let id: i64 = r.get(0)?;
        Ok(json!({ "id": id, "name": r.get::<_, String>(1)?, "contact": r.get::<_, String>(2)?, "email": r.get::<_, String>(3)?, "phone": r.get::<_, String>(4)?, "tax_id": r.get::<_, String>(5)?,
            "hidden": r.get::<_, bool>(6)?, "sample": r.get::<_, bool>(7)?, "open_orders": r.get::<_, i64>(8)?, "owed": r.get::<_, i64>(9)?,
            "on_time": on_time.get(&id).and_then(|(all, part)| calc::share(*part, *all)) }))
    })?;
    Ok(field::in_order(ids, found))
}

fn list(cx: &Cx, a: &Value) -> Rpc {
    let mut w = Where::new("1");
    w.find("name LIKE ? OR tax_id LIKE ? OR contact LIKE ? OR email LIKE ?", &s(a, "q"));
    if a["hidden"] != true {
        w.and("hidden = 0", None::<i64>);
    }
    let n = db::count(cx.c, &format!("SELECT count(*) FROM vendors WHERE {}", w.sql), params_from_iter(&w.args))?;
    let (limit, offset) = paged(a);
    let ids = w.page(cx.c, "SELECT id FROM vendors", "hidden, name, id", limit, offset)?;
    Ok(json!({ "n": n, "rows": rows(cx, &ids)? }))
}

fn used(c: &Connection, id: i64) -> Out<bool> {
    Ok(db::count(c, "SELECT EXISTS (SELECT 1 FROM orders WHERE vendor_id = ?1) OR EXISTS (SELECT 1 FROM bills WHERE vendor_id = ?1)", [id])? != 0)
}

fn one(cx: &Cx, id: i64) -> Rpc {
    let mut out = rows(cx, &[id])?.pop().ok_or_else(|| user("error.gone"))?;
    for name in ["address", "terms", "remind", "remind_days", "note", "sug_basis", "sug_days", "sug_pct"] {
        out[name] = field::stored(cx.c, "vendors", "id", name, id)?;
    }
    out["used"] = json!(used(cx.c, id)?);
    Ok(out)
}

fn get(cx: &Cx, id: i64) -> Rpc {
    let vendor = one(cx, id)?;
    let ids = |sql: &str| db::all(cx.c, sql, [id], |r| r.get::<_, i64>(0));
    let orders = ids("SELECT id FROM orders WHERE vendor_id = ?1 AND state <> 'cancelled' ORDER BY id DESC LIMIT 8")?;
    let bills = ids("SELECT id FROM bills WHERE vendor_id = ?1 AND state <> 'cancelled' ORDER BY id DESC LIMIT 8")?;
    Ok(json!({ "vendor": vendor, "prices": prices(cx.c, "p.vendor_id", id)?, "orders": list::rows(cx.c, &cx.day(), &orders)?, "bills": bills::rows(cx, &bills)? }))
}

/// `which` is a column of `prices`, as `p`.
pub fn prices(c: &Connection, which: &str, id: i64) -> Out<Vec<Value>> {
    let sql = format!(
        "SELECT p.id, p.vendor_id, v.name, p.item_id, i.name, i.code, i.unit, p.vendor_code, p.min_qty, p.price, p.discount, p.lead_days, p.from_day, p.to_day
         FROM prices p JOIN vendors v ON v.id = p.vendor_id JOIN items i ON i.id = p.item_id WHERE {which} = ?1 ORDER BY i.name, i.id, v.name, p.min_qty, p.id LIMIT 1000"
    );
    Ok(db::all(c, &sql, [id], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "vendor_id": r.get::<_, i64>(1)?, "vendor": r.get::<_, String>(2)?, "item_id": r.get::<_, i64>(3)?, "name": r.get::<_, String>(4)?, "code": r.get::<_, String>(5)?,
            "unit": r.get::<_, String>(6)?, "vendor_code": r.get::<_, String>(7)?, "min_qty": r.get::<_, i64>(8)?, "price": r.get::<_, i64>(9)?, "discount": r.get::<_, i64>(10)?,
            "lead_days": r.get::<_, i64>(11)?, "from_day": r.get::<_, String>(12)?, "to_day": r.get::<_, String>(13)? }))
    })?)
}

/// A name of 1 to 120 characters.
pub fn name_of(v: &Value) -> Rpc {
    let name = text_of(v, 120)?;
    if name.is_empty() { Err(user("error.name_needed")) } else { Ok(json!(name)) }
}

/// The fields that came along, as they are stored.
pub fn given<'a>(a: &Value, names: &[&'a str], clean: impl Fn(&str, &Value) -> Rpc) -> Out<Vec<(&'a str, Value)>> {
    names.iter().filter_map(|name| a.get(*name).map(|v| Ok((*name, clean(name, v)?)))).collect()
}

fn save(cx: &Cx, a: &Value) -> Rpc {
    let names = ["name", "contact", "email", "phone", "address", "tax_id", "terms", "remind", "remind_days", "note"];
    let fields = given(a, &names, |name, v| {
        Ok(match name {
            "name" => name_of(v)?,
            "terms" => terms_of(cx, v)?,
            "remind" => field::yes_or_no(v)?,
            "remind_days" => json!(number_of(v, 0, 999)?),
            "address" => json!(text_of(v, 500)?),
            "note" => json!(text_of(v, 2_000)?),
            _ => json!(text_of(v, 200)?),
        })
    })?;
    let id = if a["id"].is_null() {
        let name = name_of(&a["name"])?;
        cx.c.execute("INSERT INTO vendors (name, created_at) VALUES (?1, ?2)", params![name.as_str(), now_ms()])?;
        cx.c.last_insert_rowid()
    } else {
        id_of(a, "id")?
    };
    if let Some(clash) = field::save(cx.c, "vendors", "id", id, &fields, a)? {
        return Ok(clash);
    }
    db::bump(cx.c)?;
    Ok(json!({ "vendor": one(cx, id)?, "twin": twin(cx.c, "vendors", id)? }))
}

pub fn twin(c: &Connection, table: &str, id: i64) -> Out<bool> {
    Ok(db::count(c, &format!("SELECT count(*) FROM {table} a JOIN {table} b ON lower(b.name) = lower(a.name) AND b.id <> a.id WHERE a.id = ?1"), [id])? > 0)
}

pub fn hide(cx: &Cx, table: &str, a: &Value) -> Rpc {
    let id = id_of(a, "id")?;
    sample_of(cx.c, table, id)?;
    cx.c.execute(&format!("UPDATE {table} SET hidden = ?2 WHERE id = ?1"), params![id, a["on"] != false])?;
    db::bump(cx.c)?;
    Ok(json!({}))
}

fn delete(cx: &Cx, id: i64) -> Rpc {
    sample_of(cx.c, "vendors", id)?;
    if used(cx.c, id)? {
        return Err(user("error.vendor_used"));
    }
    cx.c.execute("DELETE FROM vendors WHERE id = ?1", [id])?;
    db::bump(cx.c)?;
    Ok(json!({}))
}

fn save_price(cx: &Cx, a: &Value) -> Rpc {
    let names = ["vendor_id", "item_id", "vendor_code", "min_qty", "price", "discount", "lead_days", "from_day", "to_day"];
    let fields = given(a, &names, |name, v| {
        Ok(match name {
            "vendor_id" => json!(v.as_i64().ok_or_else(|| user("error.vendor_needed"))?),
            "item_id" => json!(v.as_i64().ok_or_else(|| user("error.item_needed"))?),
            "vendor_code" => json!(text_of(v, 120)?),
            "min_qty" => json!(number_of(v, 0, 999_999_999_000)?),
            "price" => json!(number_of(v, 0, calc::MOST)?),
            "discount" => json!(number_of(v, 0, calc::WHOLE)?),
            "lead_days" => json!(number_of(v, 0, 999)?),
            _ => json!(dates::or_none(v.as_str().unwrap_or_default())?),
        })
    })?;
    let id = if a["id"].is_null() {
        let (vendor, item) = (a["vendor_id"].as_i64().ok_or_else(|| user("error.vendor_needed"))?, a["item_id"].as_i64().ok_or_else(|| user("error.item_needed"))?);
        sample_of(cx.c, "vendors", vendor)?;
        sample_of(cx.c, "items", item)?;
        let price = number_of(&a["price"], 0, calc::MOST)?;
        cx.c.execute("INSERT INTO prices (vendor_id, item_id, price) VALUES (?1, ?2, ?3)", params![vendor, item, price])?;
        cx.c.last_insert_rowid()
    } else {
        id_of(a, "id")?
    };
    for (name, v) in fields.iter().filter(|f| f.0 == "vendor_id" || f.0 == "item_id") {
        sample_of(cx.c, if *name == "vendor_id" { "vendors" } else { "items" }, v.as_i64().unwrap_or(0))?;
    }
    if let Some(clash) = field::save(cx.c, "prices", "id", id, &fields, a)? {
        return Ok(clash);
    }
    let price = prices(cx.c, "p.id", id)?.pop().ok_or_else(|| user("error.gone"))?;
    let day = |k: &str| price[k].as_str().unwrap_or_default().to_string();
    if !day("to_day").is_empty() && day("from_day") > day("to_day") {
        return Err(user("error.days_turned"));
    }
    if sample_of(cx.c, "vendors", id_of(&price, "vendor_id")?)? != sample_of(cx.c, "items", id_of(&price, "item_id")?)? {
        return Err(user("error.sample_mixed"));
    }
    db::bump(cx.c)?;
    Ok(json!({ "price": price }))
}

fn delete_price(cx: &Cx, id: i64) -> Rpc {
    if cx.c.execute("DELETE FROM prices WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    db::bump(cx.c)?;
    Ok(json!({}))
}

/// The vendor an item is ordered from: the main one, else the first that has a price for it.
pub const MAIN: &str = "coalesce(i.vendor_id, (SELECT p.vendor_id FROM prices p WHERE p.item_id = i.id ORDER BY p.id LIMIT 1))";

/// What each item costs at its vendor now, at the smallest quantity they sell. The list holds an item and its vendor.
pub fn now_prices(cx: &Cx, items: &[(i64, Option<i64>)]) -> Out<HashMap<i64, i64>> {
    let day = cx.day();
    let mut out = HashMap::new();
    for (item, vendor) in items {
        let entries = entries(cx.c, vendor.unwrap_or(0), Some(*item))?;
        let pick = pick_from(cx.c, &entries, vendor.unwrap_or(0), *item, least(&entries), &day, 0)?;
        out.insert(*item, net(pick.price, pick.discount));
    }
    Ok(out)
}
