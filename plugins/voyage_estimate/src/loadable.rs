//! How much the ship can load: what the holds take, what she can carry, and how deep the ports let her lie.
use crate::calc::Calc;
use crate::fuel::both;
use crate::val::{n, rows, text};
use plugin_kit::serde_json::{Value, json};

const FOOT: f64 = 0.3048;
const CUBIC_FOOT: f64 = 0.0283168;

pub fn work_out(l: &Value, b: &Value, k: &Calc) -> Value {
    let ship = &b["vessel"];
    let some = |v: f64| (v > 0.0).then_some(v);
    let factor = n(&l["sf"]) * if l["sf_unit"] == "cbf" { CUBIC_FOOT } else { 1.0 };
    let space = some(n(&ship[if l["space"] == "bale" { "bale" } else { "grain" }])).zip(some(factor)).map(|(s, f)| s / f);
    let weight = some(n(&ship["dwt"])).map(|d| d - ["fuel", "water", "constants", "other"].iter().map(|k| n(&l[*k])).sum::<f64>());
    let mut all = vec![("space", Value::Null, space), ("weight", Value::Null, weight)];
    for r in rows(&l["limits"]) {
        let limit = some(n(&r["draft"])).map(|d| if r["unit"] == "ft" { d * FOOT } else { d });
        let tons = weight.zip(limit).zip(some(n(&ship["draft"])).zip(some(n(&ship["tpc"])))).map(|((w, limit), (draft, tpc))| w + burnt(b, k, &r["leg"]) - (draft - limit).max(0.0) * 100.0 * tpc);
        all.push(("draft", r["leg"].clone(), tons));
    }
    let least = all.iter().filter_map(|(key, _, t)| t.map(|t| (*key, t.max(0.0)))).min_by(|a, b| a.1.total_cmp(&b.1));
    let shown: Vec<Value> = all.iter().map(|(key, leg, t)| json!({ "key": key, "leg": leg, "tons": t.map(|t| t.max(0.0)), "unused": t.is_none() })).collect();
    json!({ "rows": shown, "tons": least.map(|l| l.1), "by": least.map(|l| l.0) })
}

/// Tons burnt from the last loading until the ship comes to a port where she discharges.
fn burnt(b: &Value, k: &Calc, leg: &Value) -> f64 {
    let legs = rows(&b["legs"]);
    let Some(at) = legs.iter().position(|l| l["id"] == *leg && l["type"] == "discharge") else { return 0.0 };
    let Some(from) = legs[..at].iter().rposition(|l| l["type"] == "load") else { return 0.0 };
    let tons = |u: &[(String, f64)]| u.iter().map(|(_, q)| q).sum::<f64>();
    let of = |i: usize| k.legs.iter().find(|o| o.id == text(&legs[i]["id"]));
    (from + 1..at).filter_map(of).map(|o| tons(&both(o))).sum::<f64>() + of(at).map_or(0.0, |o| tons(&o.sea_used))
}
