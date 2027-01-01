//! Quantities of a voyage and of a contract of affreightment, the row of freight that fits, and the days of the liftings.
use crate::clock::{self, DAY};
use crate::doc::{rows, text};
use crate::num::{Frac, frac};
use crate::store::Rec;
use plugin_kit::serde_json::{Value, json};

const QTY: u32 = 3;

/// The least and the most to load, and whether it is as much as the ship takes.
pub fn limits(doc: &Value) -> (Option<Frac>, Option<Frac>, bool) {
    let part = |sign: i128| {
        let pct = frac(&doc["tol_pct"]).unwrap_or(Frac::ZERO);
        frac(&doc["qty"]).map(|q| q + q * pct.over(100) * Frac::int(sign))
    };
    let tol = text(doc, "tol");
    match tol {
        "MOO" | "MCO" => (part(0), part(1), false),
        "LOO" | "LCO" => (part(-1), part(0), false),
        "NOOPT" => (part(0), part(0), false),
        "MNMX" | "MNMXO" | "MNMXC" => {
            let max = frac(&doc["max"]).filter(|m| !m.is_zero());
            (frac(&doc["min"]), max, max.is_none() && frac(&doc["min"]).is_some())
        }
        _ => (part(-1), part(1), false),
    }
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The row of freight for the ports and the cargo.
pub fn fits<'a>(doc: &Value, freight: &'a [Value]) -> Option<&'a Value> {
    let ports = |way: &str| rows(doc, "ports").iter().filter(|p| p["way"] == *way).map(|p| text(p, "port")).filter(|p| !p.is_empty()).collect::<Vec<_>>();
    let ways = [("load", ports("load")), ("dis", ports("dis"))];
    let cargo = text(doc, "cargo");
    let score = |row: &Value| -> (i32, bool) {
        let mut all = 0;
        let mut exact = true;
        for (key, mine) in &ways {
            let theirs: Vec<&str> = text(row, key).split(',').map(str::trim).filter(|p| !p.is_empty()).collect();
            let has = |p: &&str| theirs.iter().any(|t| same(t, p));
            all += match (mine.as_slice(), theirs.first()) {
                (_, None) => 1,
                ([one], Some(first)) if same(one, first) => 2,
                ([], _) => -10,
                (many, _) if many.iter().all(&has) => 1,
                _ => -10,
            };
            exact &= !mine.is_empty() && mine.len() == theirs.len() && mine.iter().all(has);
        }
        let theirs = text(row, "cargo");
        all += if theirs.trim().is_empty() { 1 } else if same(theirs, cargo) { 2 } else { -10 };
        (all, exact && !cargo.is_empty() && same(theirs, cargo))
    };
    let scored: Vec<(i32, bool, &Value)> = freight.iter().map(|r| (score(r), r)).map(|((n, e), r)| (n, e, r)).collect();
    if let Some((.., r)) = scored.iter().find(|s| s.1) {
        return Some(r);
    }
    // One port that is another takes 10 off, which nothing makes good again.
    scored.iter().filter(|s| s.0 > 0).fold(None, |best: Option<&(i32, bool, &Value)>, s| if best.is_some_and(|b| b.0 >= s.0) { best } else { Some(s) }).map(|s| s.2)
}

fn balance(doc: &Value) -> Option<String> {
    frac(&doc["invoice_pct"]).map(|p| (Frac::int(100) - p).text(4))
}

pub fn voyage(doc: &Value, coa: Option<&Value>) -> Value {
    let (min, max, full) = limits(doc);
    let theirs = if doc["use_coa"] == true { coa.map(|c| rows(c, "freight")).unwrap_or_default() } else { &[] };
    let freight = if doc["use_coa"] == true && coa.is_some() { theirs } else { rows(doc, "freight") };
    let row = fits(doc, freight);
    json!({ "min": min.map(|n| n.text(QTY)), "max": max.map(|n| n.text(QTY)), "full": full, "freight": { "id": row.map(|r| &r["id"]), "why": row.is_none().then_some("no_row") },
        "balance_pct": balance(doc), "coa_freight": theirs, "comms": comms("voyage", doc) })
}

fn comms(kind: &str, doc: &Value) -> Value {
    Value::Object(rows(doc, "comms").iter().map(|r| (text(r, "id").into(), json!({ "unit": crate::period::comm_unit(kind, r) }))).collect())
}

pub fn settled(status: &str) -> bool {
    matches!(status, "confirmed" | "fixed" | "scheduled")
}

pub fn coa(doc: &Value, lifts: &[&Rec]) -> Value {
    let (min, max, _) = limits(doc);
    let unit = text(doc, "unit");
    let own = |r: &&&Rec| same(text(&r.doc, "unit"), unit);
    let fixed = lifts.iter().filter(|r| settled(&r.status)).filter(own).filter_map(|r| frac(&r.doc["qty"])).fold(Frac::ZERO, |a, b| a + b);
    let left = frac(&doc["qty"]).map(|q| q - fixed);
    json!({ "min": min.map(|n| n.text(QTY)), "max": max.map(|n| n.text(QTY)), "fixed": fixed.text(QTY), "left": left.map(|n| n.text(QTY)), "over": left.is_some_and(|n| n < Frac::ZERO),
        "other_units": others(lifts, unit), "balance_pct": balance(doc), "comms": comms("coa", doc) })
}

fn dead(status: &str) -> bool {
    matches!(status, "cancelled" | "withdrawn")
}

fn others(lifts: &[&Rec], unit: &str) -> usize {
    lifts.iter().filter(|r| !dead(&r.status) && !same(text(&r.doc, "unit"), unit)).count()
}

/// The first port of a way.
pub fn port<'a>(doc: &'a Value, way: &str) -> &'a str {
    rows(doc, "ports").iter().find(|p| p["way"] == *way).map_or("", |p| text(p, "port"))
}

/// The laycan that counts: the narrowed one when there is one.
pub fn laycan(doc: &Value) -> (Option<i64>, Option<i64>) {
    let l = &doc["laycan"];
    (clock::at(&l["narrow_from"]).or_else(|| clock::at(&l["from"])), clock::at(&l["narrow_to"]).or_else(|| clock::at(&l["to"])))
}

pub fn liftings(doc: &Value, lifts: &[&Rec]) -> Value {
    let unit = text(doc, "unit");
    let row = |r: &&Rec| {
        let (from, to) = laycan(&r.doc);
        let over = to.is_some_and(|t| clock::day_of(t) < clock::today());
        json!({ "id": r.id, "seq": r.seq, "no": r.no, "qty": r.doc["qty"], "unit": r.doc["unit"], "load": port(&r.doc, "load"), "dis": port(&r.doc, "dis"), "from": clock::wide(from), "to": clock::wide(to),
            "status": r.status, "firm": r.firm, "vessel": r.doc["vessel"], "done": dead(&r.status) || (r.status == "scheduled" && over) })
    };
    let alive = || lifts.iter().filter(|r| !dead(&r.status));
    let qty = alive().filter(|r| same(text(&r.doc, "unit"), unit)).filter_map(|r| frac(&r.doc["qty"])).fold(Frac::ZERO, |a, b| a + b);
    json!({ "rows": lifts.iter().map(row).collect::<Vec<_>>(), "qty": qty.text(QTY), "firm": alive().filter(|r| r.firm).count(), "optional": alive().filter(|r| !r.firm).count(), "other_units": others(lifts, unit) })
}

/// Starts of `n` laycans over `days` from `start`.
pub fn starts(start: i64, days: Frac, n: i64) -> Vec<i64> {
    let whole = days * Frac::int(DAY.into());
    (0..n).map(|k| start + i64::try_from((whole * Frac::new(k.into(), n.max(1).into())).floor()).unwrap_or(0)).collect()
}

/// A quantity over `n` liftings. What is left of the rounding goes to the last one.
pub fn share(total: Frac, n: i64) -> Vec<Frac> {
    let one = Frac::new((total * Frac::int(1000)).over(n.max(1).into()).floor(), 1000);
    (1..=n).map(|k| if k == n { total - one * Frac::int((n - 1).into()) } else { one }).collect()
}
