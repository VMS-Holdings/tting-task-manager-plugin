//! When a part runs out: what is planned, what is on its way and what is usually used, one day after another.
use crate::common::{Cx, QTY, day_of, id, number, number_or_null, plus, start_of};
use crate::parts;
use chrono::NaiveDate;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

pub const DAYS: i64 = 90;

// ---------- numbers ----------
/// What is known of a part, by days from today. Quantities are whole hundredths.
#[derive(Default, Clone, Debug)]
pub struct Need {
    pub stock: i64,
    pub low: Option<i64>,
    pub lead: i64,
    pub plan: BTreeMap<i64, i64>,
    pub coming: BTreeMap<i64, i64>,
    /// Used in the last `span` days. No span: too new, or never used.
    pub used: i64,
    pub span: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DayRow {
    pub work: i64,
    pub order: i64,
    /// In whole hundredths of a `span`-th, like `stock`.
    pub other: i128,
    pub stock: i128,
    pub risk: &'static str,
}

#[derive(Debug, Clone)]
pub struct Curve {
    pub rows: Vec<DayRow>,
    pub span: i128,
    pub out: Option<i64>,
    pub below: Option<i64>,
}

fn risk(from: i64, lead: i64, out: Option<i64>, below: Option<i64>) -> &'static str {
    let within = |day: Option<i64>, days: i64| day.is_some_and(|d| d <= from + days);
    if within(out, lead) {
        "top"
    } else if within(out, lead + 7) {
        "high"
    } else if within(below, lead + 7) {
        "medium"
    } else if out.or(below).is_some() {
        "low"
    } else {
        "none"
    }
}

/// Day 0 is today. The stock is kept as a fraction over `span`, so nothing is rounded before it is compared.
pub fn curve(n: &Need, days: i64) -> Curve {
    let span = i128::from(n.span.max(1));
    let used = if n.span > 0 { i128::from(n.used) } else { 0 };
    let (mut plan, mut coming, mut other) = (0_i128, 0_i128, 0_i128);
    let mut rows = vec![];
    for k in 0..=days {
        let (work, order) = (n.plan.get(&k).copied().unwrap_or(0), n.coming.get(&k).copied().unwrap_or(0));
        plan += i128::from(work);
        coming += i128::from(order);
        let before = other;
        other = other.max(used * i128::from(k) - plan * span);
        rows.push(DayRow { work, order, other: other - before, stock: (i128::from(n.stock) - plan + coming) * span - other, risk: "none" });
    }
    let idle = n.low.is_none() && plan == 0 && other == 0;
    let (mut out, mut below) = (None, None);
    for (k, row) in rows.iter_mut().enumerate().rev() {
        if row.stock <= 0 {
            out = Some(k as i64);
        }
        if n.low.is_some_and(|low| row.stock < i128::from(low) * span) {
            below = Some(k as i64);
        }
        if !idle {
            row.risk = risk(k as i64, n.lead, out, below);
        }
    }
    Curve { rows, span, out, below }
}

/// The days a delivery takes: its own number, else the average of the last orders rounded up, else 7, or 45 for a critical part.
pub fn lead_time(own: Option<i64>, past: &[i64], critical: bool) -> (i64, &'static str) {
    let past = &past[..past.len().min(20)];
    match own {
        Some(days) => (days, "own"),
        None if !past.is_empty() => {
            let sum: i64 = past.iter().sum();
            let n = past.len() as i64;
            ((sum + n - 1) / n, "average")
        }
        None => (if critical { 45 } else { 7 }, "default"),
    }
}

// ---------- gathering ----------
#[derive(Default)]
struct Known {
    need: Need,
    lead_from: &'static str,
    works: Vec<(i64, i64, i64, String, i64)>,
    orders: Vec<(i64, i64, String, i64)>,
    late_orders: i64,
}

fn known(x: &Cx, only: Option<i64>) -> Out<HashMap<i64, Known>> {
    let today = x.today();
    let ahead = |day: NaiveDate| (day - today).num_days();
    let past = "SELECT i.part_id, o.approved, l.last
        FROM orders o JOIN order_items i ON i.order_id = o.id
        JOIN (SELECT r.order_id, MAX(r.at) AS last FROM receipts r JOIN receipt_items t ON t.receipt_id = r.id WHERE t.qty > 0 GROUP BY r.order_id) l ON l.order_id = o.id
        WHERE o.status = 'done' AND o.approved IS NOT NULL AND i.part_id IS NOT NULL AND (?1 IS NULL OR i.part_id = ?1)
        GROUP BY i.part_id, o.id ORDER BY o.done DESC, o.id DESC";
    let mut took: HashMap<i64, Vec<i64>> = HashMap::new();
    for (part, approved, last) in db::all(x.c, past, [only], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))? {
        took.entry(part).or_default().push((day_of(last) - day_of(approved)).num_days().max(0));
    }
    let sql = "SELECT id, stock, low, lead, created, EXISTS (SELECT 1 FROM names n WHERE n.critical = 1 AND n.id IN (SELECT value FROM json_each(parts.types)))
        FROM parts WHERE deleted IS NULL AND (?1 IS NULL OR id = ?1)";
    let mut out: HashMap<i64, Known> = db::all(x.c, sql, [only], |r| {
        let id: i64 = r.get(0)?;
        let (lead, lead_from) = lead_time(r.get(3)?, took.get(&id).map_or(&[], Vec::as_slice), r.get(5)?);
        let age = (today - day_of(r.get(4)?)).num_days();
        let need = Need { stock: r.get(1)?, low: r.get(2)?, lead, span: if age < 30 { 0 } else { age.min(DAYS) }, ..Need::default() };
        Ok((id, Known { need, lead_from, ..Known::default() }))
    })?
    .into_iter()
    .collect();

    let used = "SELECT part_id, SUM(qty) FROM work_parts WHERE state = 'issued' AND issued >= ?2 AND (?1 IS NULL OR part_id = ?1) GROUP BY part_id";
    for (part, qty) in db::all(x.c, used, (only, start_of(plus(today, 1 - DAYS))), |r| Ok((r.get::<_, i64>(0)?, r.get(1)?)))? {
        if let Some(k) = out.get_mut(&part) {
            k.need.used = qty;
        }
    }

    let planned = "SELECT p.part_id, COALESCE(w.start, w.due), w.id, w.number, w.title, SUM(p.qty) FROM work_parts p JOIN works w ON w.id = p.work_id
        WHERE p.state <> 'issued' AND w.deleted IS NULL AND w.status IN ('open', 'hold', 'doing') AND (?1 IS NULL OR p.part_id = ?1)
        GROUP BY p.part_id, w.id ORDER BY w.number";
    let planned = db::all(x.c, planned, [only], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?, r.get::<_, String>(4)?, r.get::<_, i64>(5)?))
    })?;
    for (part, at, work, number, title, qty) in planned {
        let Some(k) = out.get_mut(&part) else { continue };
        let day = at.map_or(0, |at| ahead(day_of(at)).max(0));
        *k.need.plan.entry(day).or_default() += qty;
        k.works.push((day, work, number, title, qty));
    }

    let coming = "SELECT part_id, due, approved, order_id, number, SUM(MAX(qty - got, 0)) AS rest FROM (
            SELECT i.part_id, o.due, o.approved, o.id AS order_id, o.number, i.qty, COALESCE(g.got, 0) AS got
            FROM order_items i JOIN orders o ON o.id = i.order_id LEFT JOIN (SELECT item_id, SUM(qty) AS got FROM receipt_items GROUP BY item_id) g ON g.item_id = i.id
            WHERE o.status IN ('approved', 'partial') AND i.part_id IS NOT NULL AND (?1 IS NULL OR i.part_id = ?1)
        ) GROUP BY part_id, order_id HAVING rest > 0 ORDER BY order_id";
    let coming = db::all(x.c, coming, [only], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<i64>>(2)?, r.get::<_, i64>(3)?, r.get::<_, String>(4)?, r.get::<_, i64>(5)?))
    })?;
    for (part, due, approved, order, number, qty) in coming {
        let Some(k) = out.get_mut(&part) else { continue };
        let due = due.and_then(|d| d.parse().ok()).unwrap_or_else(|| plus(day_of(approved.unwrap_or(x.now)), k.need.lead));
        let day = ahead(due);
        if day < 0 {
            k.late_orders += 1;
            continue;
        }
        *k.need.coming.entry(day).or_default() += qty;
        k.orders.push((day, order, number, qty));
    }
    Ok(out)
}

// ---------- answers ----------
pub struct Ahead {
    pub risk: &'static str,
    pub lead: i64,
    pub lead_from: &'static str,
    days: i64,
    known: Known,
    curve: Curve,
}

impl Ahead {
    fn new(known: Known, days: i64) -> Self {
        let curve = curve(&known.need, days);
        Ahead { risk: curve.rows[0].risk, lead: known.need.lead, lead_from: known.lead_from, days, known, curve }
    }

    /// Days from today by which to order so that it arrives on day `at`.
    fn order_by(&self, at: Option<i64>) -> Option<i64> {
        at.map(|k| (k - self.lead).max(0))
    }

    /// Everything but the days.
    pub fn json(&self, x: &Cx) -> Value {
        let day = |k: Option<i64>| k.map(|k| plus(x.today(), k).to_string());
        json!({
            "days_ahead": self.days, "stock": number(self.known.need.stock, QTY), "low": number_or_null(self.known.need.low, QTY), "lead": self.lead, "lead_from": self.lead_from,
            "risk": self.risk, "out": day(self.curve.out), "below": day(self.curve.below), "order_low": day(self.order_by(self.curve.below)),
            "order_out": day(self.order_by(self.curve.out)), "late_orders": self.known.late_orders,
        })
    }

    fn rows(&self, x: &Cx) -> Vec<Value> {
        let last = self.order_by(self.curve.out).or_else(|| self.order_by(self.curve.below));
        let part = |n: i128| ((n as f64 / (self.curve.span * i128::from(QTY)) as f64) * 100.0).round() / 100.0;
        self.curve
            .rows
            .iter()
            .enumerate()
            .map(|(k, row)| {
                let k = k as i64;
                let works: Vec<Value> = self.known.works.iter().filter(|w| w.0 == k).map(|(_, id, n, title, qty)| json!({ "id": id, "number": n, "title": title, "qty": number(*qty, QTY) })).collect();
                let orders: Vec<Value> = self.known.orders.iter().filter(|o| o.0 == k).map(|(_, id, n, qty)| json!({ "id": id, "number": n, "qty": number(*qty, QTY) })).collect();
                json!({
                    "day": plus(x.today(), k).to_string(), "work": number(row.work, QTY), "order": number(row.order, QTY), "other": part(row.other), "stock": part(row.stock),
                    "risk": row.risk, "last": last == Some(k), "works": works, "orders": orders,
                })
            })
            .collect()
    }
}

pub fn one(x: &Cx, part: i64, days: i64) -> Out<Ahead> {
    Ok(Ahead::new(known(x, Some(part))?.remove(&part).ok_or_else(|| user("error.gone"))?, days))
}

pub fn forecast(x: &Cx, a: &Value) -> Rpc {
    let days = a["days"].as_i64().unwrap_or(DAYS);
    if !(1..=366).contains(&days) {
        return Err(user("bad.days"));
    }
    let ahead = one(x, id(a, "id")?, days)?;
    let mut out = ahead.json(x);
    out["days"] = json!(ahead.rows(x));
    Ok(out)
}

/// The risk of every part over 90 days: none, low, medium, high or top.
pub fn risks(x: &Cx) -> Out<HashMap<i64, &'static str>> {
    Ok(known(x, None)?.into_iter().map(|(id, k)| (id, curve(&k.need, DAYS).rows[0].risk)).collect())
}

pub fn suggest(x: &Cx, _: &Value) -> Rpc {
    let (counts, mut known) = (parts::counts(x)?, known(x, None)?);
    let sql = "SELECT id, vendor_id, price, low, high FROM parts WHERE deleted IS NULL ORDER BY name, id";
    let parts = db::all(x.c, sql, [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
    let mut rows = vec![];
    for (id, vendor, price, low, high) in parts {
        let Some(ahead) = known.remove(&id).map(|k| Ahead::new(k, DAYS)) else { continue };
        let by_risk = matches!(ahead.risk, "medium" | "high" | "top");
        let c = counts.get(&id).cloned().unwrap_or_default();
        if !by_risk && !parts::is_short(c.stock, low) {
            continue;
        }
        let by = ahead.order_by(ahead.curve.below).or_else(|| ahead.order_by(ahead.curve.out)).unwrap_or(0);
        rows.push(json!({
            "part": id, "vendor": vendor, "qty": number_or_null(parts::proposal(c.stock, c.ordered, low, high), QTY), "price": number_or_null(price, crate::common::PRICE),
            "risk": ahead.risk, "order_by": plus(x.today(), by).to_string(), "why": if by_risk { "risk" } else { "low" }, "ordered": number(c.ordered, QTY),
        }));
    }
    Ok(json!({ "rows": rows }))
}
