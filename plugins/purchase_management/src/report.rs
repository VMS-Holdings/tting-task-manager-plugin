//! What was bought, by time, vendor, item, category or buyer.
use crate::cx::Cx;
use crate::{calc, dates};
use chrono::{Datelike, NaiveDate};
use plugin_kit::db;
use plugin_kit::rpc::{Rpc, not_found, s, user};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

/// Columns a chart of days or weeks can have.
const MOST: i64 = 400;

pub fn call(cx: &Cx, name: &str, a: &Value) -> Rpc {
    if name == "get" { get(cx, a) } else { Err(not_found(name)) }
}

#[derive(Default)]
struct Sum {
    label: String,
    value: i64,
    n: i64,
}

/// The first day of the time `day` is in.
fn start(by: &str, day: NaiveDate) -> NaiveDate {
    match by {
        "week" => dates::plus(day, -i64::from(day.weekday().num_days_from_monday())),
        "month" => dates::first_of(day),
        _ => day,
    }
}

fn key_of(by: &str, day: NaiveDate) -> String {
    let text = dates::text(start(by, day));
    if by == "month" { text[..7].to_string() } else { text }
}

fn get(cx: &Cx, a: &Value) -> Rpc {
    let pick = |name: &str, all: &[&'static str]| -> plugin_kit::rpc::Out<&'static str> {
        let given = s(a, name);
        if given.is_empty() { Ok(all[0]) } else { all.iter().find(|x| **x == given).copied().ok_or_else(|| user("error.failed")) }
    };
    let value = pick("value", &["net", "total", "qty", "count"])?;
    let by = pick("by", &["month", "day", "week", "vendor", "item", "category", "buyer"])?;
    let to = if s(a, "to").is_empty() { cx.today } else { dates::need(&s(a, "to"))? };
    let from = if s(a, "from").is_empty() { dates::month(to, -11) } else { dates::need(&s(a, "from"))? };
    if from > to {
        return Err(user("error.days_turned"));
    }
    let timed = matches!(by, "day" | "week" | "month");
    let mut keys: Vec<String> = vec![];
    if timed {
        let step = match by {
            "day" => 1,
            "week" => 7,
            _ => 28,
        };
        if (to - from).num_days() / step > MOST {
            return Err(user("error.range_long"));
        }
        let mut day = start(by, from);
        while day <= to {
            keys.push(key_of(by, day));
            day = if by == "month" { dates::month(day, 1) } else { dates::plus(day, step) };
        }
    }
    let sums = if matches!(by, "item" | "category") || value == "qty" { by_line(cx, value, by, from, to)? } else { by_order(cx, value, by, from, to)? };
    let mut rows: Vec<(String, Sum)> = sums.into_iter().collect();
    if timed {
        let mut there: HashMap<String, Sum> = rows.into_iter().collect();
        rows = keys.into_iter().map(|k| { let sum = there.remove(&k).unwrap_or_default(); (k, sum) }).collect();
    } else {
        rows.sort_by(|a, b| b.1.value.cmp(&a.1.value).then_with(|| a.1.label.cmp(&b.1.label)));
    }
    let sum = calc::add(rows.iter().map(|r| r.1.value))?;
    let more = rows.len().saturating_sub(500);
    rows.truncate(500);
    let rows: Vec<Value> = rows.into_iter().map(|(key, s)| json!({ "label": if timed { key.clone() } else { s.label }, "key": key, "value": s.value, "n": s.n })).collect();
    Ok(json!({ "value": value, "by": by, "from": dates::text(from), "to": dates::text(to), "rows": rows, "more": more, "sum": sum }))
}

type Sums = HashMap<String, Sum>;

fn by_order(cx: &Cx, value: &str, by: &str, from: NaiveDate, to: NaiveDate) -> plugin_kit::rpc::Out<Sums> {
    let mut out = Sums::new();
    let sql = "SELECT o.confirmed_day, o.vendor_id, v.name, o.buyer, o.net, o.total FROM orders o JOIN vendors v ON v.id = o.vendor_id WHERE o.state = 'order' AND o.confirmed_day BETWEEN ?1 AND ?2";
    for (day, vendor, name, buyer, net, total) in db::all(cx.c, sql, params![dates::text(from), dates::text(to)], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?, r.get::<_, i64>(5)?))
    })? {
        let (key, label) = match by {
            "vendor" => (vendor.to_string(), name),
            "buyer" => (buyer.clone(), buyer),
            _ => (key_of(by, dates::need(&day)?), String::new()),
        };
        let add = match value {
            "net" => net,
            "total" => total,
            _ => 1,
        };
        let sum = out.entry(key).or_default();
        *sum = Sum { label, value: calc::add([sum.value, add])?, n: sum.n + 1 };
    }
    Ok(out)
}

fn by_line(cx: &Cx, value: &str, by: &str, from: NaiveDate, to: NaiveDate) -> plugin_kit::rpc::Out<Sums> {
    let digits = cx.digits()?;
    let mut out = Sums::new();
    let mut last: HashMap<String, i64> = HashMap::new();
    let sql = "SELECT o.id, o.confirmed_day, o.vendor_id, v.name, o.buyer, l.item_id, i.name, i.category, l.qty, l.price, l.discount, l.tax
               FROM orders o JOIN vendors v ON v.id = o.vendor_id JOIN order_lines l ON l.order_id = o.id JOIN items i ON i.id = l.item_id
               WHERE o.state = 'order' AND o.confirmed_day BETWEEN ?1 AND ?2 ORDER BY o.id";
    for (order, day, vendor, buyer, item, category, [qty, price, discount, tax]) in db::all(cx.c, sql, params![dates::text(from), dates::text(to)], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, (r.get::<_, i64>(2)?, r.get::<_, String>(3)?), r.get::<_, String>(4)?, (r.get::<_, i64>(5)?, r.get::<_, String>(6)?), r.get::<_, String>(7)?, [r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?]))
    })? {
        let (key, label) = match by {
            "vendor" => (vendor.0.to_string(), vendor.1),
            "buyer" => (buyer.clone(), buyer),
            "item" => (item.0.to_string(), item.1),
            "category" => (category.clone(), category),
            _ => (key_of(by, dates::need(&day)?), String::new()),
        };
        let new = last.insert(key.clone(), order) != Some(order);
        let add = match value {
            "qty" => qty,
            "count" => i64::from(new),
            _ => {
                let net = calc::line(qty, price, discount, digits)?;
                if value == "net" { net } else { calc::add([net, calc::tax(net, tax)?])? }
            }
        };
        let sum = out.entry(key).or_default();
        *sum = Sum { label, value: calc::add([sum.value, add])?, n: sum.n + i64::from(new) };
    }
    Ok(out)
}
