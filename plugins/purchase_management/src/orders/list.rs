//! Many orders at once: the list, the numbers above it and the calendar.
use super::field::{self, Where};
use crate::cx::Cx;
use crate::{calc, dates};
use chrono::{Local, NaiveDate, TimeZone};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::types::Value as Cell;
use plugin_kit::rusqlite::{Connection, params, params_from_iter};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

const OVERDUE: &str = "o.state IN ('draft', 'sent', 'approval') AND o.deadline < ?";
const LATE: &str = "o.state = 'order' AND o.due <> '' AND o.due < ?";
const NOACK: &str = "o.state = 'order' AND o.ack_day = ''";
/// Where an order stands in the calendar.
const DAY: &str = "CASE WHEN o.state <> 'order' THEN o.deadline WHEN o.due <> '' THEN o.due ELSE o.arrival END";

/// The condition of a tile, and whether it asks for today.
fn tile(name: &str) -> Option<(&'static str, bool)> {
    Some(match name {
        "new" => ("o.state = 'draft'", false),
        "sent" => ("o.state = 'sent'", false),
        "overdue" => (OVERDUE, true),
        "noack" => (NOACK, false),
        "late" => (LATE, true),
        _ => return None,
    })
}

pub fn rows(c: &Connection, today: &str, ids: &[i64]) -> Out<Vec<Value>> {
    let sql = format!(
        "SELECT o.id, o.number, o.vendor_id, v.name, o.buyer, o.star, o.state, o.deadline, o.arrival, o.due, o.total, o.received, o.billed, o.sample, o.locked, o.ack_day,
           coalesce((SELECT l.name FROM order_lines l WHERE l.order_id = o.id AND l.kind = 'item' ORDER BY l.pos, l.id LIMIT 1), ''),
           (SELECT count(*) FROM order_lines l WHERE l.order_id = o.id AND l.kind = 'item'),
           ({OVERDUE}), ({LATE}), ({NOACK})
         FROM orders o JOIN vendors v ON v.id = o.vendor_id WHERE o.id IN (SELECT value FROM json_each(?))"
    );
    let found = db::all(c, &sql, params![today, today, json!(ids).to_string()], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)?, "vendor_id": r.get::<_, i64>(2)?, "vendor": r.get::<_, String>(3)?, "buyer": r.get::<_, String>(4)?,
            "star": r.get::<_, bool>(5)?, "state": r.get::<_, String>(6)?, "deadline": r.get::<_, String>(7)?, "arrival": r.get::<_, String>(8)?, "due": r.get::<_, String>(9)?,
            "total": r.get::<_, i64>(10)?, "received": r.get::<_, String>(11)?, "billed": r.get::<_, String>(12)?, "sample": r.get::<_, bool>(13)?, "locked": r.get::<_, bool>(14)?,
            "ack_day": r.get::<_, String>(15)?, "first": r.get::<_, String>(16)?, "items": r.get::<_, i64>(17)?, "overdue": r.get::<_, bool>(18)?, "late": r.get::<_, bool>(19)?,
            "noack": r.get::<_, bool>(20)? }))
    })?;
    Ok(field::in_order(ids, found))
}

/// What the person filters by.
fn filter(cx: &Cx, a: &Value) -> Out<Where> {
    let today = cx.day();
    let mut w = Where::new("1");
    w.find(
        "o.number LIKE ? OR o.vendor_ref LIKE ? OR v.name LIKE ? OR EXISTS (SELECT 1 FROM order_lines l WHERE l.order_id = o.id AND l.kind = 'item' AND (l.name LIKE ? OR l.code LIKE ?))",
        &s(a, "q"),
    );
    if let Some((sql, dated)) = tile(&s(a, "tile")) {
        w.and(sql, dated.then(|| today.clone()));
    }
    let me = cx.own()?.me;
    if a["mine"] == true && !me.is_empty() {
        w.and("o.buyer = ?", [me]);
    }
    if a["star"] == true {
        w.and("o.star = 1", None::<i64>);
    }
    match a["states"].as_array().filter(|v| !v.is_empty()) {
        Some(states) => w.and("o.state IN (SELECT value FROM json_each(?))", [json!(states).to_string()]),
        None => w.and("o.state <> 'cancelled'", None::<i64>),
    }
    if a["tobill"] == true {
        w.and("o.billed = 'waiting'", None::<i64>);
    }
    if let Some(id) = a["vendor_id"].as_i64() {
        w.and("o.vendor_id = ?", [id]);
    }
    for (key, column) in [("deadline", "o.deadline"), ("confirmed", "o.confirmed_day")] {
        if a[key].is_array() {
            let (from, to) = (day_at(&a[key][0])?, day_at(&a[key][1])?);
            if !from.is_empty() {
                w.and(&format!("{column} >= ?"), [from]);
            }
            if !to.is_empty() {
                w.and(&format!("{column} <> '' AND {column} <= ?"), [to]);
            }
        }
    }
    Ok(w)
}

fn day_at(v: &Value) -> Out<String> {
    dates::or_none(v.as_str().unwrap_or_default())
}

const FROM: &str = "FROM orders o JOIN vendors v ON v.id = o.vendor_id";
const FIRST: &str = "o.star DESC, o.id DESC";

pub fn list(cx: &Cx, a: &Value) -> Rpc {
    let mut w = filter(cx, a)?;
    let (n, sum) = db::one(cx.c, &format!("SELECT count(*), coalesce(sum(o.total), 0) {FROM} WHERE {}", w.sql), params_from_iter(&w.args), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?.unwrap_or_default();
    let grouped = match s(a, "group").as_str() {
        "vendor" => Some(("CAST(o.vendor_id AS TEXT)", "v.name")),
        "buyer" => Some(("o.buyer", "o.buyer")),
        "deadline_month" => Some(("substr(o.deadline, 1, 7)", "substr(o.deadline, 1, 7)")),
        "confirmed_month" => Some(("substr(o.confirmed_day, 1, 7)", "substr(o.confirmed_day, 1, 7)")),
        _ => None,
    };
    let mut groups = vec![];
    if let Some((key, label)) = grouped {
        let order = if key.starts_with("substr") { "1 DESC" } else { "2, 1" };
        let sql = format!("SELECT {key}, {label}, count(*), coalesce(sum(o.total), 0) {FROM} WHERE {} GROUP BY 1 ORDER BY {order} LIMIT 500", w.sql);
        groups = db::all(cx.c, &sql, params_from_iter(&w.args), |r| {
            Ok(json!({ "key": r.get::<_, String>(0)?, "label": r.get::<_, String>(1)?, "n": r.get::<_, i64>(2)?, "sum": r.get::<_, i64>(3)? }))
        })?;
        match a["key"].as_str() {
            Some(chosen) => w.and(&format!("{key} = ?"), [chosen.to_string()]),
            None => return Ok(json!({ "n": n, "sum": sum, "groups": groups, "rows": [] })),
        }
    }
    let (limit, offset) = field::paged(a);
    let ids = w.page(cx.c, &format!("SELECT o.id {FROM}"), FIRST, limit, offset)?;
    Ok(json!({ "n": n, "sum": sum, "groups": groups, "rows": rows(cx.c, &cx.day(), &ids)? }))
}

pub fn calendar(cx: &Cx, a: &Value) -> Rpc {
    let (from, to) = (dates::text(dates::need(&s(a, "from"))?), dates::text(dates::need(&s(a, "to"))?));
    let mut w = filter(cx, a)?;
    w.and(&format!("{DAY} BETWEEN ? AND ?"), [from, to]);
    let mut ids = w.page(cx.c, &format!("SELECT o.id {FROM}"), &format!("{DAY}, o.id"), 501, 0)?;
    let more = ids.len() > 500;
    ids.truncate(500);
    let mut rows = rows(cx.c, &cx.day(), &ids)?;
    for row in &mut rows {
        let day = if row["state"] != "order" { "deadline" } else if row["due"] != "" { "due" } else { "arrival" };
        row["day"] = row[day].clone();
    }
    Ok(json!({ "rows": rows, "more": more }))
}

/// Quantity promised in the last 365 days and how much of it came by the day first agreed on. The key is a vendor.
pub fn on_time(c: &Connection, today: NaiveDate, vendors: Option<&[i64]>, buyer: Option<&str>) -> Out<HashMap<i64, (i64, i64)>> {
    let sql = "SELECT vendor_id, sum(qty), sum(came) FROM (
        SELECT o.vendor_id, l.qty, sum(CASE WHEN r.done_day <= l.promised THEN rl.qty ELSE 0 END) AS came
        FROM orders o JOIN order_lines l ON l.order_id = o.id JOIN receipt_lines rl ON rl.order_line_id = l.id JOIN receipts r ON r.id = rl.receipt_id
        WHERE o.state = 'order' AND l.promised >= ?1 AND l.qty > 0 AND rl.qty > 0 AND r.kind = 'in' AND r.state = 'done'
          AND (?2 IS NULL OR o.vendor_id IN (SELECT value FROM json_each(?2))) AND (?3 IS NULL OR o.buyer = ?3)
        GROUP BY l.id) GROUP BY vendor_id";
    let from = dates::text(dates::plus(today, -364));
    Ok(db::all(c, sql, params![from, vendors.map(|v| json!(v).to_string()), buyer], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.into_iter().collect())
}

pub fn summary(cx: &Cx) -> Rpc {
    let me = cx.own()?.me;
    let today = cx.day();
    let mut tiles = json!({});
    for name in ["new", "sent", "overdue", "noack", "late"] {
        let Some((sql, dated)) = tile(name) else { continue };
        let args = std::iter::once(Cell::from(me.clone())).chain(dated.then(|| Cell::from(today.clone())));
        let (all, mine) = db::one(cx.c, &format!("SELECT count(*), coalesce(sum(o.buyer = ?), 0) FROM orders o WHERE {sql}"), params_from_iter(args), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?.unwrap_or_default();
        tiles[name] = json!({ "all": all, "mine": if me.is_empty() { 0 } else { mine } });
    }
    let share = |buyer: Option<&str>| -> Out<Option<i64>> {
        let all = on_time(cx.c, cx.today, None, buyer)?;
        Ok(calc::share(all.values().map(|v| v.1).sum(), all.values().map(|v| v.0).sum()))
    };
    let since = dates::basis("m3", cx.today).map_or(cx.today, |b| b.0);
    let since = since.and_hms_opt(0, 0, 0).and_then(|t| Local.from_local_datetime(&t).earliest()).ok_or_else(|| user("error.failed"))?.timestamp_millis();
    let days = |buyer: Option<&str>| -> Out<Option<i64>> {
        let sql = "SELECT CAST(round(avg(confirmed_at - created_at) / 8640000.0) AS INTEGER) FROM orders
                   WHERE state = 'order' AND confirmed_at IS NOT NULL AND created_at >= ?1 AND (?2 IS NULL OR buyer = ?2)";
        Ok(db::one(cx.c, sql, params![since, buyer], |r| r.get(0))?.flatten())
    };
    let mine = (!me.is_empty()).then_some(me.as_str());
    let own = |f: &dyn Fn(Option<&str>) -> Out<Option<i64>>| if mine.is_some() { f(mine) } else { Ok(None) };
    Ok(json!({ "tiles": tiles, "on_time": { "all": share(None)?, "mine": own(&share)? }, "days": { "all": days(None)?, "mine": own(&days)? } }))
}
