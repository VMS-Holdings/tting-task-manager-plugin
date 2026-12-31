//! What is owed to whom at the end of a day, by how long it has been due.
use crate::cx::{Cx, number_of};
use crate::{calc, dates};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, not_found, s};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, json};

/// Bills of one vendor that are shown one by one.
const MOST: usize = 200;

pub fn call(cx: &Cx, name: &str, a: &Value) -> Rpc {
    if name == "get" { get(cx, a) } else { Err(not_found(name)) }
}

/// Not due yet, four spans of `span` days, and what is older.
pub fn bucket(late: i64, span: i64) -> usize {
    if late <= 0 { 0 } else { ((late - 1) / span + 1).min(5) as usize }
}

struct Vendor {
    id: i64,
    name: String,
    buckets: [i64; 6],
    bills: Vec<Value>,
}

fn get(cx: &Cx, a: &Value) -> Rpc {
    let day = if a["day"].is_null() { cx.today } else { dates::need(&s(a, "day"))? };
    let by = if a["by"] == "day" { "day" } else { "due" };
    let span = if a["span"].is_null() { 30 } else { number_of(&a["span"], 1, 365)? };
    let sql = "SELECT * FROM (SELECT b.vendor_id, v.name, b.id, b.number, b.day, b.due,
          b.total - CASE WHEN b.total < 0 THEN -1 ELSE 1 END * coalesce((SELECT sum(p.amount) FROM payments p WHERE p.bill_id = b.id AND p.day <= ?1), 0) AS open
        FROM bills b JOIN vendors v ON v.id = b.vendor_id WHERE b.state = 'posted' AND b.day <= ?1) WHERE open <> 0 ORDER BY due, id";
    let found = db::all(cx.c, sql, params![dates::text(day)], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?, r.get::<_, i64>(6)?))
    })?;
    let mut vendors: Vec<Vendor> = vec![];
    let mut place = std::collections::HashMap::new();
    for (vendor, name, id, number, bill_day, due, left) in found {
        let at = *place.entry(vendor).or_insert_with(|| {
            vendors.push(Vendor { id: vendor, name, buckets: [0; 6], bills: vec![] });
            vendors.len() - 1
        });
        let late = dates::parse(if by == "day" { &bill_day } else { &due }).map_or(0, |d| (day - d).num_days());
        let bucket = bucket(late, span);
        let v = &mut vendors[at];
        v.buckets[bucket] = calc::add([v.buckets[bucket], left])?;
        v.bills.push(json!({ "id": id, "number": number, "day": bill_day, "due": due, "late": late.max(0), "left": left, "bucket": bucket }));
    }
    let mut rows = vendors.into_iter().map(|v| Ok((calc::add(v.buckets)?, v))).collect::<Out<Vec<_>>>()?;
    rows.retain(|r| r.0 != 0);
    rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    let mut buckets = [0; 6];
    for (n, sum) in buckets.iter_mut().enumerate() {
        *sum = calc::add(rows.iter().map(|r| r.1.buckets[n]))?;
    }
    let currency = cx.own()?.currency;
    let drafts = db::count(cx.c, "SELECT count(*) FROM bills WHERE state = 'draft'", [])?;
    let shown: Vec<Value> = rows
        .iter()
        .map(|(sum, v)| json!({ "vendor_id": v.id, "vendor": v.name, "buckets": v.buckets, "sum": sum, "more": v.bills.len().saturating_sub(MOST), "bills": &v.bills[..v.bills.len().min(MOST)] }))
        .collect();
    Ok(json!({ "day": dates::text(day), "by": by, "span": span, "digits": calc::digits(&currency), "currency": currency, "drafts": drafts, "sum": calc::add(buckets)?,
        "late": calc::add(buckets[1..].iter().copied())?, "buckets": buckets, "rows": shown }))
}
