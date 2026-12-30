//! What is missing or cannot be right in the reports.
use crate::book::{Book, State};
use crate::ports::Port;
use crate::time::{self, DAY, HOUR};
use serde_json::{Value, json};
use std::collections::HashSet;

const FAST_KNOTS: f64 = 30.0;
/// A tenth of the speed in here means that one zero too many was typed.
const LIKELY_KNOTS: std::ops::RangeInclusive<f64> = 5.0..=25.0;

#[derive(Debug, Clone)]
pub struct Check {
    pub key: String,
    /// A locale key under `check`.
    pub kind: &'static str,
    /// Stops a statement. The others only have to be confirmed.
    pub block: bool,
    pub report: i64,
    pub voyage: String,
    /// The time it is about.
    pub from: i64,
    pub at: i64,
    pub vars: Value,
    /// The field and the value that would put it right.
    pub fix: Option<(&'static str, f64)>,
}

impl Check {
    pub fn json(&self) -> Value {
        json!({ "key": self.key, "kind": self.kind, "block": self.block, "report": self.report, "voyage": self.voyage, "at": self.at, "vars": self.vars,
            "fix": self.fix.map(|(field, value)| json!({ "field": field, "value": value })) })
    }
}

fn hours(m: i64) -> f64 {
    m as f64 / HOUR as f64
}

/// Everything still open: `confirmed` holds the keys a person said are right.
pub fn run(b: &Book, confirmed: &HashSet<String>, now: i64) -> Vec<Check> {
    let mut out: Vec<Check> = vec![];
    let mut add = |kind: &'static str, block: bool, i: usize, from: i64, vars: Value, fix: Option<(&'static str, f64)>| {
        let r = &b.reports[i];
        let voyage = b.voyages.iter().rfind(|v| v.start <= r.at && (v.start < r.at || v.dep == Some(i) || v.dep.is_none())).map(|v| v.id.clone()).unwrap_or_default();
        out.push(Check { key: format!("{kind}:{}:{}", r.id, r.rev), kind, block, report: r.id, voyage, from, at: r.at, vars, fix });
    };
    let mut daily: Vec<(usize, f64)> = vec![];
    for leg in &b.legs {
        let r = &b.reports[leg.end];
        let (h, fuel) = (hours(leg.to - leg.from), r.used.iter().map(|u| u.kg).sum::<f64>());
        if leg.state == State::Sea && h >= 1.0 {
            if fuel <= 0.0 {
                add("no_fuel", true, leg.end, leg.from, json!({ "hours": h }), None);
            } else {
                daily.push((leg.end, fuel / 1000.0 / h * 24.0));
            }
            match r.dist.filter(|d| *d > 0) {
                None => add("no_distance", true, leg.end, leg.from, json!({ "hours": h }), None),
                Some(d) => {
                    let (d, knots) = (d as f64 / 10.0, d as f64 / 10.0 / h);
                    if knots > FAST_KNOTS {
                        let fix = LIKELY_KNOTS.contains(&(knots / 10.0)).then_some(("dist", d / 10.0));
                        add(if fix.is_some() { "fast_zero" } else { "fast" }, false, leg.end, leg.from, json!({ "hours": h, "miles": d, "knots": knots }), fix);
                    }
                }
            }
        }
        if leg.state == State::Port && h >= 6.0 && fuel <= 0.0 && r.shore.unwrap_or(0) == 0 {
            add("no_port_fuel", false, leg.end, leg.from, json!({ "hours": h }), None);
        }
        if fuel > 0.0 && time::year(leg.from) != time::year(leg.to - 1) {
            add("year_end", false, leg.end, leg.from, json!({ "year": time::year(leg.from) }), None);
        }
        let before = &b.reports[leg.end - 1];
        for (f, kg) in &r.rob {
            let Some((_, had)) = before.rob.iter().find(|(x, _)| x == f) else { continue };
            let taken: i64 = r.taken.iter().filter(|(x, _)| x == f).map(|(_, kg)| kg).sum();
            let used: f64 = r.used.iter().filter(|u| u.fuel == *f).map(|u| u.kg).sum();
            let should = (had + taken) as f64 - used;
            let off = (should - *kg as f64).abs();
            if off > 1000.0 && off > should.abs() * 0.01 {
                add("left", false, leg.end, leg.from, json!({ "fuel": b.fuel(f).map_or(f.as_str(), |x| &x.name), "said": *kg as f64 / 1000.0, "should": should / 1000.0 }), None);
            }
        }
    }
    if daily.len() >= 5 {
        let mut v: Vec<f64> = daily.iter().map(|d| d.1).collect();
        v.sort_by(f64::total_cmp);
        let mid = if v.len() % 2 == 1 { v[v.len() / 2] } else { (v[v.len() / 2 - 1] + v[v.len() / 2]) / 2.0 };
        for (i, d) in daily.into_iter().filter(|(_, d)| *d > mid * 3.0) {
            add("spike", false, i, b.reports[i - 1].at, json!({ "daily": d, "usual": mid }), None);
        }
    }
    for (i, what) in &b.missing {
        add(match *what { "arr" => "missing_arr", "dep" => "missing_dep", _ => "missing_anchor" }, true, *i, b.reports[*i - 1].at, json!({}), None);
    }
    // A ship made from a file. Without its size no rule can be applied, and it would look as if nothing were due.
    if b.ship.gt <= 0 && !b.reports.is_empty() {
        add("no_gt", true, 0, b.reports[0].at, json!({}), None);
    }
    let mut last: Option<&Port> = None;
    for (i, r) in b.reports.iter().enumerate() {
        let name = |p: &Port| if p.name.is_empty() { p.code.clone() } else { p.name.clone() };
        if let ("dep", Some(p), Some(l)) = (r.kind.as_str(), &r.port, last)
            && !p.same(l)
            && !b.missing.iter().any(|(n, _)| *n == i)
        {
            add("port_differs", true, i, b.reports[i - 1].at, json!({ "left": name(p), "arrived": name(l) }), None);
        }
        if r.kind == "arr" {
            last = r.port.as_ref();
        }
        for p in [&r.port, &r.to_port].into_iter().flatten().filter(|p| p.region.is_empty()) {
            add("no_region", true, i, r.at, json!({ "port": name(p) }), None);
        }
        for u in &r.used {
            let Some(f) = b.fuel(&u.fuel) else { continue };
            if b.slip(f, &u.machine).is_none() {
                add("no_engine", true, i, if i > 0 { b.reports[i - 1].at } else { r.at }, json!({ "machine": u.machine }), None);
            }
            let lpg = f.id.starts_with("LPG") && f.slip.is_none();
            if lpg || f.class != "fossil" && (!f.certified || f.e.is_none()) {
                add(if lpg { "no_slip" } else { "no_proof" }, false, i, if i > 0 { b.reports[i - 1].at } else { r.at }, json!({ "fuel": f.name }), None);
            }
        }
        if r.at > now + DAY {
            add("future", false, i, r.at, json!({}), None);
        }
    }
    let mut seen = HashSet::new();
    out.retain(|c| !confirmed.contains(&c.key) && seen.insert(c.key.clone()));
    out.sort_by_key(|c| (!c.block, c.at));
    out
}

/// Those about a window of time.
pub fn within(list: &[Check], from: i64, to: i64) -> Vec<Check> {
    list.iter().filter(|c| c.kind == "no_gt" || if c.from == c.at { from <= c.at && c.at <= to } else { c.from < to && c.at > from }).cloned().collect()
}
