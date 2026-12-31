//! The estimate against what the voyage comes to, line by line, and each difference split into quantity and price.
use crate::calc::Calc;
use crate::val::{find, n, rows, text};
use plugin_kit::serde_json::{Value, json};

struct Line {
    key: &'static str,
    group: &'static str,
    name: Option<String>,
    plan: f64,
    last: f64,
    state: Option<&'static str>,
    /// Quantity and price, planned and final.
    parts: Option<[(f64, f64); 2]>,
    rows: Vec<Line>,
}

const SMALL: f64 = 0.005;

impl Line {
    fn new(key: &'static str, group: &'static str, plan: f64, last: f64, state: Option<&'static str>) -> Self {
        Line { key, group, name: None, plan, last, state, parts: None, rows: vec![] }
    }

    fn named(mut self, name: &str) -> Self {
        self.name = Some(name.into());
        self
    }

    fn by(mut self, plan: (f64, f64), last: (f64, f64)) -> Self {
        self.parts = Some([plan, last]);
        self
    }

    fn with(mut self, rows: Vec<Line>) -> Self {
        self.rows = rows;
        self
    }

    fn is_new(&self) -> bool {
        self.parts.is_some_and(|[plan, last]| plan.0 == 0.0 && last.0 != 0.0)
    }

    /// The difference by quantity and by price. Together they are always all of it.
    fn split(&self) -> Option<(f64, f64)> {
        if let Some([(q0, p0), (q1, p1)]) = self.parts {
            return (!self.is_new()).then_some(((q1 - q0) * p0, (p1 - p0) * q1));
        }
        let parts: Vec<(f64, f64)> = self.rows.iter().filter(|r| !r.is_new()).filter_map(Line::split).collect();
        (!parts.is_empty()).then(|| parts.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1)))
    }

    fn json(&self) -> Value {
        let gap = self.last - self.plan;
        let up_is_good = self.group == "in" || matches!(self.key, "profit" | "revenue");
        let split = self.split();
        json!({ "key": self.key, "group": self.group, "name": self.name, "plan": self.plan, "final": self.last, "gap": gap, "pct": (self.plan != 0.0).then(|| gap / self.plan.abs() * 100.0),
            "state": self.state, "good": (gap.abs() >= SMALL).then_some((gap > 0.0) == up_is_good), "qty_gap": split.map(|s| s.0), "price_gap": split.map(|s| s.1), "is_new": self.is_new(),
            "rows": (!self.rows.is_empty()).then(|| self.rows.iter().map(Line::json).collect::<Vec<_>>()) })
    }
}

/// How much of something is recorded.
fn state(done: usize, some: usize, all: usize) -> Option<&'static str> {
    Some(if all > 0 && done == all { "done" } else if done + some > 0 { "part" } else { "plan" })
}

pub fn lines(first: &Value, b: &Value, plan: &Calc, k: &Calc, finished: bool, offhires: &[Value]) -> Vec<Value> {
    let legs = rows(&b["legs"]);
    let st = |s: Option<&'static str>| if finished { Some("done") } else { s };
    let guess = st(Some("plan"));
    let sailed = legs.iter().filter(|l| !l["record"]["sailed"].is_null()).count();
    let time = st(state(sailed, 0, legs.len()));

    let mut freight = vec![];
    for c in &k.cargo {
        let old = plan.cargo.iter().find(|p| p.id == c.id);
        let of = |c: Option<&crate::calc::CargoOut>| c.map_or((0.0, 0.0), |c| (c.qty, c.own.rate.unwrap_or(0.0)));
        let row = find(&b["cargo"], &c.id).unwrap_or(&Value::Null);
        let name = [&row["name"], &row["account"]].into_iter().map(text).find(|t| !t.is_empty()).unwrap_or_default();
        freight.push(Line::new("freight", "in", old.map_or(0.0, |o| o.own.freight), c.own.freight, guess).named(name).by(of(old), of(Some(c))));
    }
    for p in plan.cargo.iter().filter(|p| k.cargo.iter().all(|c| c.id != p.id)) {
        let name = find(&first["cargo"], &p.id).map_or("", |c| text(&c["name"]));
        freight.push(Line::new("freight", "in", p.own.freight, 0.0, guess).named(name).by((p.qty, p.own.rate.unwrap_or(0.0)), (0.0, p.own.rate.unwrap_or(0.0))));
    }

    let measured = |fuel: &str| (1..legs.len()).filter(|&i| legs[i]["record"]["rob_out"][fuel].is_number() && legs[i]["record"]["rob_in"][fuel].is_number()).count();
    let mut fuels = vec![];
    let names: Vec<&String> = k.fuels.iter().map(|f| &f.fuel).chain(plan.fuels.iter().map(|f| &f.fuel).filter(|f| k.fuels.iter().all(|x| x.fuel != **f))).collect();
    for name in names {
        let of = |c: &Calc| c.fuels.iter().find(|f| f.fuel == *name).map_or((0.0, 0.0, 0.0), |f| (f.used, if f.used != 0.0 { f.amount / f.used } else { f.price.unwrap_or(0.0) }, f.amount));
        let (p, l) = (of(plan), of(k));
        if p.2 != 0.0 || l.2 != 0.0 {
            fuels.push(Line::new("bunker", "cost", p.2, l.2, st(state(measured(name), 0, legs.len().saturating_sub(1)))).named(name).by((p.0, p.1), (l.0, l.1)));
        }
    }
    let fuel_state = if fuels.is_empty() { guess } else { st(state(fuels.iter().filter(|f| f.state == Some("done")).count(), fuels.iter().filter(|f| f.state == Some("part")).count(), fuels.len())) };

    let recorded = |id: &str, key: &str| {
        let r = &find(&b["legs"], id).unwrap_or(&Value::Null)["record"][key];
        if r["state"] == "none" || (r["state"] == "done" && !r["amount"].is_null()) { "done" } else if r["amount"].is_null() { "plan" } else { "part" }
    };
    let mut charges = vec![];
    let ids = k.legs.iter().map(|l| l.id.as_str()).chain(plan.legs.iter().map(|l| l.id.as_str()).filter(|i| k.leg(i).is_none()));
    for id in ids {
        let (p, l) = (plan.leg(id).map_or(0.0, |l| l.charge), k.leg(id).map_or(0.0, |l| l.charge));
        if p != 0.0 || l != 0.0 {
            let port = find(&b["legs"], id).or(find(&first["legs"], id)).map_or("", |l| text(&l["port"]));
            charges.push(Line::new("charge", "cost", p, l, st(Some(recorded(id, "charge")))).named(port));
        }
    }
    let of_all = |all: Vec<&str>| st(state(all.iter().filter(|s| **s == "done").count(), all.iter().filter(|s| **s == "part").count(), all.len()));
    let charge_state = of_all(charges.iter().filter_map(|c| c.state).collect());
    let laytime_state = of_all(legs.iter().skip(1).flat_map(|l| [recorded(text(&l["id"]), "dem"), recorded(text(&l["id"]), "des")]).collect());

    let mut out = vec![
        Line::new("freight", "in", plan.freight, k.freight, guess).with(freight),
        Line::new("other_in", "in", plan.other_in + side_income(plan), k.other_in + side_income(k), guess),
        Line::new("revenue", "total", plan.revenue, k.revenue, None),
        Line::new("bunker", "cost", plan.costs.bunker, k.costs.bunker, fuel_state).with(fuels),
        Line::new("charge", "cost", plan.costs.charge, k.costs.charge, charge_state).with(charges),
    ];
    let old: Vec<(&str, f64)> = plan.costs.lines().into_iter().chain([("other", plan.costs.other)]).collect();
    for (key, last) in k.costs.lines().into_iter().chain([("other", k.costs.other)]).skip(2) {
        let p = old.iter().find(|(o, _)| *o == key).map_or(0.0, |(_, v)| *v);
        let state = if key == "laytime" { laytime_state } else if key == "comms" && b["comms"]["by"] != "sum" { time } else { guess };
        out.push(Line::new(key, "cost", p, last, state));
    }
    if k.kind == "relet" {
        out.push(Line::new("other", "cost", plan.opex, k.opex, guess));
    } else {
        out.push(Line::new("hire", "cost", plan.net_hire * plan.days, k.net_hire * k.days, time).by((plan.days, plan.net_hire), (k.days, k.net_hire)));
        let off = if offhires.is_empty() { None } else { st(Some(if offhires.iter().any(|o| o["to"].is_null()) { "part" } else { "done" })) };
        out.push(Line::new("offhire", "cost", 0.0, -k.off_amount, off));
    }
    out.push(Line::new("cost", "total", plan.cost, k.cost, None));
    out.push(Line::new("profit", "total", plan.profit, k.profit, None));
    let always = ["freight", "revenue", "bunker", "charge", "laytime", "hire", "cost", "profit"];
    out.iter().filter(|l| always.contains(&l.key) || l.plan.abs() >= SMALL || l.last.abs() >= SMALL).map(Line::json).collect()
}

/// What a ship let out brings in, which has no line of freight.
fn side_income(k: &Calc) -> f64 {
    if k.kind == "tc" { k.revenue - k.other_in } else { 0.0 }
}

/// From the first profit to the last, one step for each line that changed.
pub fn steps(lines: &[Value], plan: &Calc, k: &Calc) -> Vec<Value> {
    let mut out = vec![json!({ "key": "first", "amount": plan.profit })];
    for l in lines.iter().filter(|l| l["group"] != "total" && n(&l["gap"]).abs() >= SMALL) {
        out.push(json!({ "key": l["key"], "amount": n(&l["gap"]) * if l["group"] == "in" { 1.0 } else { -1.0 } }));
    }
    out.push(json!({ "key": "final", "amount": k.profit }));
    out
}
