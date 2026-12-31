//! How often machines break down, how long they stand still and why.
use crate::assets::{self, Span, Sums};
use crate::common::{Cx, HOUR, amount, day, labor, minor, number, plus, prefs, start_of};
use chrono::{Datelike, Months, NaiveDate};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

/// The months from one day to another, both counted, as (YYYY-MM, start, end), with the first and the last cut to the days asked for.
pub fn months(from: NaiveDate, to: NaiveDate) -> Vec<(String, i64, i64)> {
    let mut out = vec![];
    let mut first = from;
    while first <= to {
        let next = first.with_day(1).and_then(|d| d.checked_add_months(Months::new(1))).unwrap_or(plus(to, 1));
        out.push((first.format("%Y-%m").to_string(), start_of(first), start_of(next.min(plus(to, 1)))));
        first = next;
    }
    out
}

/// The part of each span that lies between two moments. A breakdown counts where it began.
pub fn cut(spans: &[Span], from: i64, to: i64) -> Vec<Span> {
    let within = |s: &&Span| s.from < to && (s.to > from || s.from >= from);
    spans.iter().filter(within).map(|s| Span { from: s.from.max(from), to: s.to.min(to).max(from), failure: s.failure && s.from >= from, ..s.clone() }).collect()
}

fn hours(ms: i64) -> f64 {
    (ms as f64 / HOUR as f64 * 100.0).round() / 100.0
}

/// Hours between breakdowns and hours to repair one. None without a breakdown.
pub fn between_and_repair(s: &Sums) -> (Option<f64>, Option<f64>) {
    let each = |ms: i64| (s.failures > 0).then(|| hours(ms / s.failures.max(1)));
    (each(s.up + s.planned), each(s.unplanned))
}

fn told(s: &Sums) -> Value {
    let (between, repair) = between_and_repair(s);
    json!({ "between": between, "repair": repair, "failures": s.failures, "share": s.share(), "planned": hours(s.planned), "unplanned": hours(s.unplanned), "up": hours(s.up) })
}

/// Reasons by how many breakdowns they caused, each with the percent of all that it and those before it make up.
pub fn by_reason(spans: &[Span]) -> Vec<(String, i64, f64)> {
    let mut count: BTreeMap<&str, i64> = BTreeMap::new();
    for s in spans.iter().filter(|s| s.failure) {
        *count.entry(&s.reason).or_default() += 1;
    }
    let mut rows: Vec<(&str, i64)> = count.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.is_empty().cmp(&b.0.is_empty())).then(a.0.cmp(b.0)));
    let all: i64 = rows.iter().map(|r| r.1).sum();
    let mut sum = 0;
    rows.into_iter()
        .map(|(reason, n)| {
            sum += n;
            (reason.to_string(), n, (sum as f64 * 1000.0 / all as f64).round() / 10.0)
        })
        .collect()
}

/// Parts and working time of the works finished between two moments, by machine, in the currency's smallest unit.
fn costs(x: &Cx, from: i64, to: i64, currency: &str) -> Out<HashMap<i64, i64>> {
    let mut out: HashMap<i64, i64> = HashMap::new();
    let parts = "SELECT w.asset_id, p.qty, COALESCE(p.price, p.issued_price, s.price, 0) FROM work_parts p JOIN works w ON w.id = p.work_id LEFT JOIN parts s ON s.id = p.part_id
        WHERE w.status = 'done' AND w.deleted IS NULL AND w.asset_id IS NOT NULL AND w.done >= ?1 AND w.done < ?2";
    for (asset, qty, price) in db::all(x.c, parts, [from, to], |r| Ok((r.get::<_, i64>(0)?, r.get(1)?, r.get(2)?)))? {
        *out.entry(asset).or_default() += amount(qty, price, currency);
    }
    let times = "SELECT w.asset_id, t.minutes, COALESCE(t.rate, 0) FROM work_times t JOIN works w ON w.id = t.work_id
        WHERE w.status = 'done' AND w.deleted IS NULL AND w.asset_id IS NOT NULL AND w.done >= ?1 AND w.done < ?2";
    for (asset, minutes, rate) in db::all(x.c, times, [from, to], |r| Ok((r.get::<_, i64>(0)?, r.get(1)?, r.get(2)?)))? {
        *out.entry(asset).or_default() += labor(minutes, rate, currency);
    }
    Ok(out)
}

fn tiles(x: &Cx) -> Rpc {
    let open = "SELECT COUNT(*) FROM works WHERE deleted IS NULL AND status IN ('open', 'hold', 'doing')";
    Ok(json!({
        "high": db::count(x.c, &format!("{open} AND priority = 'high'"), [])?,
        "late": db::count(x.c, &format!("{open} AND due < ?1"), [x.now])?,
        "pending": db::count(x.c, "SELECT COUNT(*) FROM requests WHERE status = 'pending'", [])?,
        "done7": db::count(x.c, "SELECT COUNT(*) FROM works WHERE deleted IS NULL AND status = 'done' AND done >= ?1", [start_of(plus(x.today(), -6))])?,
    }))
}

/// One value or several as a JSON list. An empty one filters nothing.
fn among(v: &Value) -> String {
    match v {
        Value::Array(l) => json!(l).to_string(),
        Value::Null => "[]".into(),
        Value::String(s) if s.is_empty() => "[]".into(),
        one => json!([one]).to_string(),
    }
}

pub fn report(x: &Cx, a: &Value) -> Rpc {
    let from = day(&a["from"]).ok_or_else(|| user("bad.from"))?;
    let to = day(&a["to"]).filter(|to| *to >= from && (*to - from).num_days() <= 3660).ok_or_else(|| user("bad.to"))?;
    let (start, end) = (start_of(from), start_of(plus(to, 1)));
    let sql = "SELECT id FROM assets WHERE deleted IS NULL AND (?1 = '[]' OR id IN (SELECT value FROM json_each(?1))) AND (?2 = '[]' OR location_id IN (SELECT value FROM json_each(?2)))
        AND (?3 = '[]' OR criticality IN (SELECT value FROM json_each(?3))) ORDER BY name, id";
    let chosen = db::all(x.c, sql, [among(&a["asset"]), among(&a["location"]), among(&a["criticality"])], |r| r.get::<_, i64>(0))?;
    let mut by_asset: HashMap<i64, Vec<Span>> = chosen.iter().map(|id| (*id, vec![])).collect();
    for s in assets::spans(x, None, start, end)? {
        if let Some(own) = by_asset.get_mut(&s.asset) {
            own.push(s);
        }
    }
    let all: Vec<Span> = chosen.iter().flat_map(|id| by_asset[id].clone()).collect();
    let months: Vec<Value> = months(from, to)
        .into_iter()
        .map(|(month, from, to)| {
            let mut row = told(&Sums::of(&cut(&all, from, to)));
            row["month"] = json!(month);
            row
        })
        .collect();

    let currency = prefs(x)?.currency;
    let costs = costs(x, start, end, &currency)?;
    let mut rows: Vec<(i64, Sums, i64)> = chosen.iter().map(|id| (*id, Sums::of(&by_asset[id]), costs.get(id).copied().unwrap_or(0))).collect();
    rows.retain(|(_, s, cost)| s.planned + s.unplanned + s.failures + cost > 0);
    rows.sort_by_key(|(_, s, _)| -(s.planned + s.unplanned));
    let rows: Vec<Value> = rows
        .iter()
        .map(|(id, s, cost)| json!({ "id": id, "planned": hours(s.planned), "unplanned": hours(s.unplanned), "failures": s.failures, "cost": number(*cost, minor(&currency)), "share": s.share() }))
        .collect();

    let reasons: Vec<Value> = by_reason(&all)
        .into_iter()
        .map(|(reason, failures, share)| {
            let mut own: Vec<(i64, usize)> = chosen.iter().map(|id| (*id, by_asset[id].iter().filter(|s| s.failure && s.reason == reason).count())).filter(|(_, n)| *n > 0).collect();
            own.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
            let own: Vec<Value> = own.iter().map(|(id, n)| json!({ "id": id, "failures": n })).collect();
            json!({ "reason": reason, "failures": failures, "share": share, "assets": own })
        })
        .collect();
    Ok(json!({ "tiles": tiles(x)?, "months": months, "total": told(&Sums::of(&all)), "assets": rows, "reasons": reasons }))
}
