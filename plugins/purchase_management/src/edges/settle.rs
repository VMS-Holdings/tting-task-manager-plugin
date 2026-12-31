//! Holds what was found in a text against vendors, items and orders, and gives it the shape the screen checks and saves.
use super::find::bare;
use super::papers::rows;
use super::rules::{Found, Row, Table};
use crate::app::run;
use crate::cx::Cx;
use crate::{calc, dates};
use plugin_kit::db;
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};
use std::collections::HashSet;

/// Orders of one vendor whose lines a bill may be about.
const ORDERS: i64 = 40;

pub struct Vendor {
    pub id: i64,
    pub name: String,
    tax_id: String,
    sample: bool,
}

pub struct Item {
    pub id: i64,
    pub name: String,
    pub code: String,
    pub unit: String,
    tax: i64,
    vendor_id: Option<i64>,
    sample: bool,
}

/// What the plugin has when a text is read.
pub struct Known {
    pub vendors: Vec<Vendor>,
    pub items: Vec<Item>,
    /// Vendor, item and what the vendor calls it.
    codes: Vec<(i64, i64, String)>,
    /// The order of a reply, or the receipt of a delivery note.
    pub target: Value,
}

impl Known {
    pub fn new(cx: &Cx, kind: &str, target: Option<i64>, text: &str) -> Out<Self> {
        let vendors = db::all(cx.c, "SELECT id, name, tax_id, sample FROM vendors WHERE hidden = 0 ORDER BY id", [], |r| Ok(Vendor { id: r.get(0)?, name: r.get(1)?, tax_id: r.get(2)?, sample: r.get::<_, i64>(3)? != 0 }))?;
        let items = db::all(cx.c, "SELECT id, name, code, unit, tax, vendor_id, sample FROM items WHERE hidden = 0 ORDER BY id", [], |r| {
            Ok(Item { id: r.get(0)?, name: r.get(1)?, code: r.get(2)?, unit: r.get(3)?, tax: r.get(4)?, vendor_id: r.get(5)?, sample: r.get::<_, i64>(6)? != 0 })
        })?;
        let codes = db::all(cx.c, "SELECT vendor_id, item_id, vendor_code FROM prices WHERE vendor_code <> ''", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        let mut known = Known { vendors, items, codes, target: Value::Null };
        known.target = match (kind, target) {
            ("reply", Some(id)) => run(cx, "orders.get", &json!({ "id": id }))?["order"].take(),
            ("delivery", id) => match id.map_or_else(|| known.receipt(cx, text), |id| Ok(Some(id)))? {
                Some(id) => run(cx, "receipts.get", &json!({ "id": id }))?["receipt"].take(),
                None => Value::Null,
            },
            _ => Value::Null,
        };
        if kind == "delivery" && !known.target.is_null() {
            let there: Vec<i64> = rows(&known.target["lines"]).filter_map(|l| l["item_id"].as_i64()).collect();
            known.items.retain(|i| there.contains(&i.id));
        }
        Ok(known)
    }

    /// The open receipt whose number, or the number of whose order, stands in the text; else the only one of the vendor it names.
    fn receipt(&self, cx: &Cx, text: &str) -> Out<Option<i64>> {
        let open = db::all(cx.c, "SELECT r.id, r.number, o.number, o.vendor_id FROM receipts r JOIN orders o ON o.id = r.order_id WHERE r.state = 'open' ORDER BY r.due, r.id", [], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?))
        })?;
        if let Some(r) = open.iter().find(|r| text.contains(&r.1) || text.contains(&r.2)) {
            return Ok(Some(r.0));
        }
        let of: Vec<i64> = self.vendor_in(text).map(|(id, _)| open.iter().filter(|r| r.3 == id).map(|r| r.0).collect()).unwrap_or_default();
        Ok((of.len() == 1).then(|| of[0]))
    }

    /// The vendor whose name or registration number is written in a line. The longest name wins.
    fn vendor_in(&self, text: &str) -> Option<(i64, usize)> {
        let mut best: Option<(usize, i64, usize)> = None;
        for (at, line) in text.lines().enumerate() {
            let (line, digits) = (bare(line), line.chars().filter(char::is_ascii_digit).collect::<String>());
            for v in &self.vendors {
                let (name, own) = (bare(&v.name), v.tax_id.chars().filter(char::is_ascii_digit).collect::<String>());
                let long = if own.len() >= 8 && digits.contains(&own) { 1_000 } else if name.chars().count() >= 2 && line.contains(&name) { name.chars().count() } else { 0 };
                if long > best.map_or(0, |b| b.0) {
                    best = Some((long, v.id, at));
                }
            }
        }
        best.map(|(_, id, at)| (id, at))
    }

    fn vendor(&self, found: &Found, text: &str) -> Option<i64> {
        let named = found.head.get("vendor").map(|(name, _)| bare(name)).filter(|n| !n.is_empty());
        let same = named.and_then(|n| self.vendors.iter().find(|v| bare(&v.name) == n)).map(|v| v.id);
        same.or(self.vendor_in(text).map(|v| v.0)).or(found.vendor_id)
    }

    fn vendor_name(&self, id: Option<i64>) -> Option<&str> {
        self.vendors.iter().find(|v| Some(v.id) == id).map(|v| v.name.as_str())
    }

    /// By the vendor's code, the item's code, the same name and only then by what the model said. A vendor of the sample sells items
    /// of the sample and no others.
    fn item(&self, vendor: Option<i64>, r: &Row) -> Option<&Item> {
        let sample = self.vendors.iter().find(|v| Some(v.id) == vendor).map(|v| v.sample);
        let own = self.items.iter().any(|i| !i.sample);
        let fits = |i: &&Item| i.sample == sample.unwrap_or(!own) || (self.target.is_object() && sample.is_none());
        let by_id = |id: i64| self.items.iter().find(|i| i.id == id).filter(fits);
        let (code, name) = (bare(&r.code), bare(&r.name));
        let coded = |c: &str| !c.is_empty() && (bare(c) == code || (code.is_empty() && bare(c) == name));
        self.codes.iter().filter(|(v, _, c)| vendor.is_none_or(|id| id == *v) && coded(c)).find_map(|(_, item, _)| by_id(*item))
            .or_else(|| self.items.iter().filter(fits).find(|i| coded(&i.code)))
            .or_else(|| self.items.iter().filter(fits).find(|i| !name.is_empty() && bare(&i.name) == name))
            .or_else(|| r.item_id.and_then(by_id))
    }
}

fn lost(r: &Row) -> Vec<&'static str> {
    let mut out = vec![];
    if r.lost {
        out.push("not_found");
    }
    if r.unclear {
        out.push("day_unclear");
    }
    out
}

pub fn result(cx: &Cx, kind: &str, text: &str, found: &Found, known: &Known, table: Option<&Table>) -> Out<Value> {
    let mut out = match kind {
        "bill" => bill(cx, text, found, known)?,
        "delivery" => delivery(found, known),
        "reply" => reply(found, known),
        "prices" => prices(cx, text, found, known)?,
        "request" => request(found, known),
        "uses" => uses(cx, found, known),
        "items" => json!({ "rows": found.rows.iter().map(|r| json!({ "name": r.name, "code": r.code, "category": r.texts.get("category").map_or("", String::as_str), "unit": r.unit, "cost": r.price, "tax": r.tax, "stock": r.qty.filter(|_| r.texts.contains_key("stock")), "src": r.src, "check": lost(r) })).collect::<Vec<_>>() }),
        _ => {
            let row = |r: &Row| {
                let mut v = json!({ "name": r.name, "src": r.src, "check": lost(r) });
                for k in ["contact", "email", "phone", "address", "tax_id"] {
                    v[k] = json!(r.texts.get(k).map_or("", String::as_str));
                }
                v
            };
            json!({ "rows": found.rows.iter().map(row).collect::<Vec<_>>() })
        }
    };
    if matches!(kind, "items" | "vendors") {
        mark_there(cx, kind, &mut out)?;
    }
    if let Some(t) = table {
        out["table"] = t.json();
    }
    Ok(out)
}

/// Marks the rows whose name or code is written down already, or stands in the table once more.
fn mark_there(cx: &Cx, kind: &str, out: &mut Value) -> Out<()> {
    let sql = if kind == "vendors" { "SELECT name, '' FROM vendors" } else { "SELECT name, code FROM items" };
    let (mut names, mut codes) = (HashSet::new(), HashSet::new());
    for (name, code) in db::all(cx.c, sql, [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        names.insert(bare(&name));
        codes.insert(code.trim().to_string());
    }
    for row in out["rows"].as_array_mut().into_iter().flatten() {
        let text = |k: &str| row[k].as_str().unwrap_or_default().trim().to_string();
        let (name, code) = (bare(&text("name")), text("code"));
        let had = !name.is_empty() && !names.insert(name) | (!code.is_empty() && !codes.insert(code));
        if had && let Some(check) = row["check"].as_array_mut() {
            check.push(json!("there"));
        }
    }
    Ok(())
}

/// Whether anything came out that is worth looking at.
pub fn is_empty(found: &Found) -> bool {
    found.rows.is_empty() && !found.ack && !["vendor_ref", "arrival"].iter().any(|k| found.head.contains_key(k)) && found.total.is_none()
}

struct Open {
    id: i64,
    number: String,
    item_id: Option<i64>,
    name: String,
    price: i64,
    to_bill: i64,
}

/// Lines of the vendor's orders that wait for a bill, the oldest order first.
fn open_lines(cx: &Cx, vendor: i64) -> Out<Vec<Open>> {
    let orders = db::all(cx.c, "SELECT id FROM orders WHERE vendor_id = ?1 AND state = 'order' AND billed = 'waiting' ORDER BY confirmed_day, id LIMIT ?2", params![vendor, ORDERS], |r| r.get::<_, i64>(0))?;
    let mut out = vec![];
    for id in orders {
        let order = run(cx, "orders.get", &json!({ "id": id }))?["order"].take();
        let number = order["number"].as_str().unwrap_or_default();
        out.extend(rows(&order["lines"]).filter(|l| l["kind"] == "item").filter_map(|l| {
            let discount = l["discount"].as_i64().unwrap_or(0);
            let price = l["price"].as_i64()?;
            Some(Open { id: l["id"].as_i64()?, number: number.to_string(), item_id: l["item_id"].as_i64(), name: bare(l["name"].as_str().unwrap_or_default()), price: price - i64::try_from(i128::from(price) * i128::from(discount) / i128::from(calc::WHOLE)).unwrap_or(0), to_bill: l["to_bill"].as_i64()? })
        }).filter(|l| l.to_bill != 0));
    }
    Ok(out)
}

fn bill(cx: &Cx, text: &str, found: &Found, known: &Known) -> Out<Value> {
    let vendor = known.vendor(found, text);
    let open = vendor.map_or(Ok(vec![]), |v| open_lines(cx, v))?;
    let (digits, usual) = (cx.digits()?, cx.own()?.tax);
    let mut used: Vec<i64> = vec![];
    let (mut lines, mut amounts) = (vec![], vec![]);
    for r in &found.rows {
        let item = known.item(vendor, r);
        // A price that is not written follows from the amount, and the other way round.
        let qty = r.qty.or_else(|| r.amount.filter(|_| r.price.is_none()).map(|_| calc::ONE));
        let price = r.price.or_else(|| calc::mean(r.amount?, qty?, digits));
        let counted = calc::line(qty.unwrap_or(0), price.unwrap_or(0), 0, digits)?;
        let same = |o: &&Open| !used.contains(&o.id) && if let (Some(a), Some(b)) = (o.item_id, item.map(|i| i.id)) { a == b } else { o.name == bare(&r.name) };
        let of = open.iter().filter(same).find(|o| Some(o.price) == price).or_else(|| open.iter().find(same));
        used.extend(of.map(|o| o.id));
        let mut check = lost(r);
        if of.is_some_and(|o| Some(o.price) != price) {
            check.push("price");
        }
        if of.is_some_and(|o| qty.unwrap_or(0) > o.to_bill) {
            check.push("over");
        }
        if r.amount.is_some_and(|a| (a - counted).abs() > 1) {
            check.push("sum");
        }
        let written = r.tax.or_else(|| {
            let (tax, amount) = (r.taxes?, r.amount.unwrap_or(counted));
            calc::share(tax, amount).map(|rate| (rate + 50).div_euclid(100) * 100).filter(|rate| (0..=calc::WHOLE).contains(rate))
        });
        let name = if r.name.is_empty() { item.map(|i| i.name.clone()).unwrap_or_default() } else { r.name.clone() };
        amounts.push((written.unwrap_or(item.map_or(usual, |i| i.tax)), counted, written.is_some()));
        lines.push(json!({ "name": name, "qty": qty, "unit": if r.unit.is_empty() { item.map_or("", |i| &i.unit) } else { &r.unit }, "price": price, "amount": r.amount.unwrap_or(counted), "item_id": item.map(|i| i.id),
            "order_line_id": of.map(|o| o.id), "order": of.map(|o| &o.number), "order_price": of.map(|o| o.price), "to_bill": of.map(|o| o.to_bill), "src": r.src, "check": check }));
    }
    // A paper that adds up without tax has none.
    let net = calc::add(amounts.iter().map(|a| a.1))?;
    let untaxed = found.total.is_some_and(|(t, _)| t == net) && found.tax.is_none_or(|(t, _)| t == 0) && amounts.iter().all(|a| !a.2);
    if untaxed {
        amounts.iter_mut().for_each(|a| a.0 = 0);
    }
    let by_rate = calc::by_rate(&amounts.iter().map(|a| (a.0, a.1)).collect::<Vec<_>>())?;
    let total = calc::add(by_rate.iter().flat_map(|(_, net, tax)| [*net, *tax]))?;
    for (l, a) in lines.iter_mut().zip(&amounts) {
        l["tax"] = json!(a.0);
    }
    let mut check = vec![];
    // Each rate may be rounded another way on the paper.
    if found.total.is_some_and(|(t, _)| (t - total).abs() > 1) && !lines.is_empty() {
        check.push("sum");
    }
    if found.lost {
        check.push("not_found");
    }
    if found.unclear && !found.head.contains_key("day") {
        check.push("day_unclear");
    }
    let of = |k: &str| found.head.get(k);
    let src = |k: &str| of(k).and_then(|v| v.1);
    let name = known.vendor_name(vendor).map(String::from).or_else(|| of("vendor").map(|v| v.0.clone())).unwrap_or_default();
    Ok(json!({ "vendor_id": vendor, "vendor": name, "vendor_ref": of("vendor_ref").map_or("", |v| &v.0), "day": of("day").map_or("", |v| &v.0), "due": of("due").map_or("", |v| &v.0),
        "total": found.total.map(|t| t.0), "tax": found.tax.map(|t| t.0), "lines": lines, "check": check,
        "srcs": { "vendor": src("vendor").or(known.vendor_in(text).filter(|v| Some(v.0) == vendor).map(|v| v.1)), "vendor_ref": src("vendor_ref"), "day": src("day"), "due": src("due"), "total": found.total.and_then(|t| t.1) } }))
}

fn delivery(found: &Found, known: &Known) -> Value {
    let receipt = &known.target;
    let lines: Vec<Value> = found.rows.iter().map(|r| {
        let item = known.item(None, r).map(|i| i.id);
        let line = rows(&receipt["lines"]).find(|l| item.is_some_and(|i| l["item_id"] == i)).or_else(|| rows(&receipt["lines"]).find(|l| !r.name.is_empty() && bare(l["name"].as_str().unwrap_or_default()) == bare(&r.name)));
        let due = line.and_then(|l| l["due_qty"].as_i64());
        let mut check = lost(r);
        if line.is_none() {
            check.push("not_found");
            check.dedup();
        }
        if due.is_some_and(|due| r.qty.unwrap_or(0) > due) {
            check.push("over");
        }
        json!({ "receipt_line_id": line.map(|l| &l["id"]), "name": if r.name.is_empty() { &r.code } else { &r.name }, "qty": r.qty, "due_qty": due, "src": r.src, "check": check })
    }).collect();
    json!({ "receipt_id": receipt["id"], "order": receipt["order"], "lines": lines })
}

fn reply(found: &Found, known: &Known) -> Value {
    let order = &known.target;
    let mut changes: Vec<Value> = vec![];
    let mut put = |line: Option<&Value>, field: &str, now: Value, src: Option<usize>| {
        let was = line.map_or(&order["arrival"], |l| &l[field]);
        let line_id = line.map(|l| &l["id"]);
        if !now.is_null() && now != "" && *was != now && !changes.iter().any(|c| c["field"] == field && c["line_id"].as_i64() == line_id.and_then(|i| i.as_i64())) {
            changes.push(json!({ "line_id": line_id, "name": line.map_or(&Value::Null, |l| &l["name"]).as_str().unwrap_or_default(), "field": field, "was": was, "now": now, "src": src }));
        }
    };
    if let Some((day, src)) = found.head.get("arrival") {
        put(None, "arrival", json!(day), *src);
    }
    for r in &found.rows {
        let items = || rows(&order["lines"]).filter(|l| l["kind"] == "item");
        if !r.field.is_empty() {
            // From the model: one field of one line.
            let line = items().find(|l| r.line_id.is_some() && l["id"].as_i64() == r.line_id);
            match r.field.as_str() {
                "price" => if let Some(l) = line { put(Some(l), "price", json!(r.price), r.src) },
                "qty" => if let Some(l) = line { put(Some(l), "qty", json!(r.qty), r.src) },
                "arrival" if r.line_id.is_none() || line.is_some() => put(line, "arrival", json!(r.day), r.src),
                _ => {}
            }
            continue;
        }
        let item = known.item(None, r).map(|i| i.id);
        let Some(line) = items().find(|l| item.is_some_and(|i| l["item_id"] == i) || (!r.name.is_empty() && bare(l["name"].as_str().unwrap_or_default()) == bare(&r.name))) else { continue };
        put(Some(line), "qty", json!(r.qty), r.src);
        put(Some(line), "price", json!(r.price), r.src);
        put(Some(line), "arrival", json!(r.day), r.src);
    }
    json!({ "order_id": order["id"], "ack": found.ack, "changes": changes })
}

pub struct Listed {
    pub id: i64,
    pub price: i64,
    pub lead_days: i64,
    pub code: String,
    pub min_qty: i64,
}

/// The prices that hold today from the same quantity on, the last written first. Nothing said about the quantity is the same as one.
pub fn listed(cx: &Cx, vendor: i64, item: i64, min: i64) -> Out<Vec<Listed>> {
    let sql = "SELECT id, price, lead_days, vendor_code, min_qty FROM prices WHERE vendor_id = ?1 AND item_id = ?2 AND iif(min_qty = 0, 1000, min_qty) = iif(?3 = 0, 1000, ?3)
               AND from_day <= ?4 AND (to_day = '' OR to_day >= ?4) ORDER BY id DESC";
    Ok(db::all(cx.c, sql, params![vendor, item, min, cx.day()], |r| Ok(Listed { id: r.get(0)?, price: r.get(1)?, lead_days: r.get(2)?, code: r.get(3)?, min_qty: r.get(4)? }))?)
}

fn prices(cx: &Cx, text: &str, found: &Found, known: &Known) -> Out<Value> {
    let vendor = known.vendor(found, text);
    let mut out = vec![];
    for r in &found.rows {
        let item = known.item(vendor, r);
        let min = r.min_qty.unwrap_or(0);
        let was = match (vendor, item) {
            (Some(v), Some(i)) => listed(cx, v, i.id, min)?,
            _ => vec![],
        };
        let differs = |p: &&Listed| Some(p.price) != r.price || r.lead_days.is_some_and(|d| d != p.lead_days);
        let was = was.iter().find(differs).or(was.first());
        let state = match (item, was) {
            (None, _) => "new_item",
            (_, None) => "new",
            (_, Some(p)) if differs(&p) => "changed",
            _ => "same",
        };
        out.push(json!({ "name": if r.name.is_empty() { item.map_or("", |i| &i.name) } else { &r.name }, "code": r.code, "item_id": item.map(|i| i.id), "min_qty": min, "price": r.price, "lead_days": r.lead_days, "was": was.map(|p| p.price), "state": state, "src": r.src, "check": lost(r) }));
    }
    Ok(json!({ "vendor_id": vendor, "rows": out }))
}

/// An order for each vendor. What no item was found for waits in one without a vendor.
fn request(found: &Found, known: &Known) -> Value {
    let arrival = found.head.get("arrival").map_or("", |v| &v.0);
    let mut orders: Vec<(Option<i64>, Vec<Value>)> = vec![];
    for r in &found.rows {
        let item = known.item(None, r);
        let vendor = item.and_then(|i| i.vendor_id);
        let mut check = lost(r);
        if found.unclear && arrival.is_empty() {
            check.push("day_unclear");
        }
        let line = json!({ "name": item.map_or(&r.name, |i| &i.name), "item_id": item.map(|i| i.id), "qty": r.qty, "unit": if r.unit.is_empty() { item.map_or("", |i| &i.unit) } else { &r.unit }, "src": r.src, "check": check });
        match orders.iter_mut().find(|o| o.0 == vendor) {
            Some(o) => o.1.push(line),
            None => orders.push((vendor, vec![line])),
        }
    }
    orders.sort_by_key(|o| o.0.is_none());
    json!({ "orders": orders.into_iter().map(|(v, lines)| json!({ "vendor_id": v, "vendor": known.vendor_name(v).unwrap_or_default(), "arrival": arrival, "lines": lines })).collect::<Vec<_>>() })
}

/// A row without a day of its own has the one the text begins with. When the text names none it gets today, marked for the person.
fn uses(cx: &Cx, found: &Found, known: &Known) -> Value {
    let all = found.head.get("day").map(|v| v.0.clone());
    let row = |r: &Row| {
        let day = Some(&r.day).filter(|d| !d.is_empty()).or(all.as_ref());
        let mut check = lost(r);
        if day.is_none() && !r.unclear {
            check.push("day_unclear");
        }
        let item = known.item(None, r).map(|i| i.id);
        json!({ "name": if r.name.is_empty() { &r.code } else { &r.name }, "item_id": item, "day": day.cloned().unwrap_or_else(|| if r.unclear { String::new() } else { dates::text(cx.today) }), "qty": r.qty.map(i64::abs), "src": r.src, "check": check })
    };
    json!({ "rows": found.rows.iter().map(row).collect::<Vec<_>>() })
}
