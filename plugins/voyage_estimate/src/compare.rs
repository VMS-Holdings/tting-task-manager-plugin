//! Options side by side, measured against one of them.
use crate::calc::Calc;
use crate::ctx::Ctx;
use crate::estimates::KINDS;
use crate::store::{self, Doc};
use crate::val::{find, n, rows, text};
use crate::vessels::speeds;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Map, Value, json};

const MOST: usize = 8;

fn names(all: impl Iterator<Item = String>, between: &str) -> String {
    let mut out: Vec<String> = vec![];
    all.filter(|t| !t.is_empty()).for_each(|t| if out.last() != Some(&t) { out.push(t) });
    out.join(between)
}

/// What the option has to have to earn as much as the base: its hire a day, or its freight rate.
fn reach(d: &Doc, k: &Calc, base: f64, by_rate: bool) -> (Option<f64>, Option<&'static str>) {
    if by_rate {
        let qty = k.qty.unwrap_or(0.0);
        let net = k.net_freight();
        let rate = (net > 0.0 && qty > 0.0).then_some((net + base - k.profit) / net * k.freight / qty);
        return (rate.filter(|_| d.kind != "tc"), None);
    }
    let share = 1.0 - n(&d.body["hire_comm"]) / 100.0;
    let hire = (d.kind != "relet" && k.days > 0.0 && share > 0.0).then_some((k.op_profit - base) / k.days / share);
    (hire, hire.is_some_and(|h| h < 0.0).then_some("compare.no_reach"))
}

/// The table without its sentence. Options that are gone are left out.
pub fn table(x: &Ctx, a: &Value) -> Rpc {
    let ids = rows(&a["ids"]);
    if ids.len() > MOST {
        return Err(user("error.too_many"));
    }
    let mut all: Vec<(Doc, Calc)> = vec![];
    for id in ids {
        if all.iter().any(|(d, _)| *id == d.id) {
            continue;
        }
        if let Ok(d) = store::open(x, &format!("option:{}", n(id))) {
            let k = d.calc(x.now);
            all.push((d, k));
        }
    }
    let Some(base) = all.iter().position(|(d, _)| a["base"] == d.id).or((!all.is_empty()).then_some(0)) else {
        return Ok(json!({ "columns": [], "currency_mixed": false, "summary": [] }));
    };
    let money = |d: &Doc| text(&d.body["currency"]).to_string();
    let home = money(&all[base].0);
    let mixed = all.iter().any(|(d, _)| money(d) != home);
    let best = if mixed { None } else { all.iter().max_by(|a, b| a.1.profit.total_cmp(&b.1.profit)).map(|(d, _)| d.id) };
    let b = &all[base].1;
    let mut columns = vec![];
    for (i, (d, k)) in all.iter().enumerate() {
        let estimate: String = db::one(x.c, "SELECT name FROM estimates WHERE id = ?1", [d.parent], |r| r.get(0))?.unwrap_or_default();
        let body = &d.body;
        let other = i != base && !mixed;
        let daily = k.daily().zip(b.daily()).map(|(p, q)| p - q);
        let (reach, note) = if other { reach(d, k, b.profit, a["by"] == "vessel") } else { (None, None) };
        let tc = d.kind == "tc";
        columns.push(json!({
            "id": d.id, "estimate": estimate, "name": d.name, "kind": d.kind, "currency": body["currency"], "vessel": body["vessel"]["name"],
            "speed": find(&body["vessel"]["sets"], text(&body["set"])).filter(|s| d.kind != "relet" && n(&s["ballast"]) > 0.0).map(speeds),
            "cargo": if tc { String::new() } else { names(rows(&body["cargo"]).iter().map(|c| text(&c["name"]).to_string()), ", ") }, "qty": k.qty.filter(|_| !tc), "rate": k.qty.filter(|q| *q > 0.0 && !tc).map(|q| k.freight / q),
            "ports": if tc { names([&body["tc"]["delivery"], &body["tc"]["redelivery"]].into_iter().map(|p| text(p).to_string()), " → ") } else { names(rows(&body["legs"]).iter().filter(|l| l["type"] == "load" || l["type"] == "discharge").map(|l| text(&l["port"]).to_string()), " → ") },
            "days": k.days, "sea": k.sea, "port": k.port, "bunker": k.costs.bunker, "opex": k.opex, "hire": k.hire, "daily": k.daily(), "profit": k.profit, "best": best == Some(d.id) && all.len() > 1,
            "gaps": other.then(|| json!({ "days": k.days - b.days, "bunker": k.costs.bunker - b.costs.bunker, "opex": k.opex - b.opex, "daily": daily, "profit": k.profit - b.profit })),
            "reach": reach, "reach_note": note,
        }));
    }
    Ok(json!({ "columns": columns, "currency_mixed": mixed, "summary": summary(&all, &home) }))
}

/// The sums of each kind, in the currency of the base.
fn summary(all: &[(Doc, Calc)], home: &str) -> Vec<Value> {
    let of = |kind: &str| {
        let (own, other): (Vec<&(Doc, Calc)>, Vec<_>) = all.iter().filter(|(d, _)| d.kind == kind).partition(|(d, _)| d.body["currency"] == home);
        if own.is_empty() && other.is_empty() {
            return None;
        }
        let sum = |f: fn(&Calc) -> f64| own.iter().map(|(_, k)| f(k)).sum::<f64>();
        let mut costs: Map<String, Value> = Map::new();
        for (key, v) in own.iter().flat_map(|(_, k)| k.cost_lines()) {
            costs.insert(key.into(), json!(costs.get(key).map_or(0.0, n) + v));
        }
        let whole: f64 = costs.values().map(|v| n(v).max(0.0)).sum();
        let mut shares: Vec<Value> = costs.iter().map(|(key, v)| json!({ "key": key, "amount": v, "pct": (whole > 0.0 && n(v) > 0.0).then(|| n(v) / whole * 100.0) })).collect();
        shares.sort_by(|a, b| n(&b["amount"]).total_cmp(&n(&a["amount"])));
        Some(json!({ "kind": kind, "n": own.len(), "left_out": other.len(), "days": sum(|k| k.days), "revenue": sum(|k| k.revenue), "cost": sum(|k| k.cost), "profit": sum(|k| k.profit), "currency": home, "shares": shares }))
    };
    KINDS.into_iter().filter_map(of).collect()
}

/// Remembers what is compared, for the next time the screen opens.
pub fn keep(x: &Ctx, a: &Value) -> Out<Value> {
    let ids: Vec<i64> = rows(&a["ids"]).iter().filter_map(Value::as_i64).collect();
    if ids.len() > MOST {
        return Err(user("error.too_many"));
    }
    x.put("compare", json!({ "ids": ids, "base": a["base"].as_i64(), "by": if a["by"] == "vessel" { "vessel" } else { "cargo" } }))?;
    db::bump(x.c)?;
    Ok(json!({}))
}
