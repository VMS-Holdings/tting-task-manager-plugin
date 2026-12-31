//! Deals by stage, and the numbers above them.
use super::int;
use super::query::{order, picked, sorts};
use super::rows::{Row, recs};
use super::stages::stages;
use crate::cx::{self, Cx, day_of, midnight, monday};
use plugin_kit::rpc::Rpc;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

const CARDS: i64 = 50;

pub fn board(cx: &Cx, c: &Connection, a: &Value) -> Rpc {
    let sort = sorts("deal", &a["sort"]);
    let mut rows = picked(cx, c, "deal", a, &sort)?;
    if sort.is_empty() {
        rows.sort_by(|a, b| a.pos.total_cmp(&b.pos).then(b.id.cmp(&a.id)));
    } else {
        rows = order(c, "deal", rows, &sort)?;
    }
    let mut lanes: HashMap<i64, Vec<Row>> = HashMap::new();
    rows.into_iter().for_each(|r| lanes.entry(r.int("stage").unwrap_or(0)).or_default().push(r));
    let (mut ids, mut out) = (vec![], vec![]);
    for stage in stages(c)? {
        let mut deals = lanes.remove(&stage.id).unwrap_or_default();
        ids.extend(deals.iter().map(|r| r.id));
        let (count, total, weighted) = (deals.len(), sum(deals.iter().map(|r| r.int("amount"))), sum(deals.iter().map(|r| r.calc.weighted)));
        deals.truncate(int(&a["show"][stage.id.to_string()]).unwrap_or(CARDS).clamp(0, 100_000) as usize);
        out.push(json!({ "stage": stage.id, "count": count, "total": total.0, "weighted": weighted.0, "cards": recs(cx, c, deals)? }));
    }
    Ok(json!({ "total": ids.len(), "ids": ids, "lanes": out }))
}

/// The amounts there are, together and how many. One of zero counts.
fn sum(amounts: impl Iterator<Item = Option<i64>>) -> (i64, i64) {
    amounts.flatten().fold((0, 0), |(all, n), a| (all.saturating_add(a), n + 1))
}

/// The share of each, rounded a half up. Null for none.
fn mean((sum, n): (i64, i64)) -> Value {
    json!({ "sum": sum, "mean": (n > 0).then(|| ((2 * i128::from(sum) + i128::from(n)) / (2 * i128::from(n.max(1)))) as i64), "n": n })
}

pub fn numbers(cx: &Cx, c: &Connection, a: &Value) -> Rpc {
    let rows = picked(cx, c, "deal", a, &[])?;
    let kinds: HashMap<i64, String> = stages(c)?.into_iter().map(|s| (s.id, s.kind)).collect();
    let kind = |r: &Row| r.int("stage").and_then(|s| kinds.get(&s)).map_or("open", String::as_str);
    let amounts = |only: &dyn Fn(&Row) -> bool| sum(rows.iter().filter(|r| only(r)).map(|r| r.int("amount")));
    let weighted = sum(rows.iter().filter(|r| kind(r) != "lost").map(|r| r.calc.weighted));
    let week = midnight(monday(cx.today()));
    let fresh = (amounts(&|r| r.created_at >= week).0, rows.iter().filter(|r| r.created_at >= week).count() as i64);
    let days: i64 = rows.iter().map(|r| days_taken(cx, r, kind(r) == "open")).sum();
    let n = rows.len() as i64;
    // To one decimal, a half up.
    let days = (n > 0).then(|| ((20 * days + n) / (2 * n)) as f64 / 10.0);
    Ok(json!({
        "all": mean(amounts(&|_| true)), "weighted": mean(weighted), "open": mean(amounts(&|r| kind(r) == "open")), "won": mean(amounts(&|r| kind(r) == "won")),
        "fresh": mean(fresh), "days": { "mean": days, "n": n },
    }))
}

/// From the day it was made to the day it closed, or to today.
fn days_taken(cx: &Cx, r: &Row, open: bool) -> i64 {
    let end = if open { None } else { r.text("close").and_then(cx::day) };
    (end.unwrap_or(cx.today()) - day_of(r.created_at)).num_days().max(0)
}
