//! What the ship burns on each row, and what that costs: at the price of the sheet or out of the tanks.
use crate::calc::{Calc, LegOut, set_of};
use crate::val::{n, rows};
use plugin_kit::serde_json::{Map, Value, json};

/// Tons by fuel, in the order they were first needed.
pub type Used = Vec<(String, f64)>;

pub fn add(u: &mut Used, fuel: &str, qty: f64) {
    match u.iter_mut().find(|(f, _)| f == fuel) {
        Some((_, q)) => *q += qty,
        None => u.push((fuel.into(), qty)),
    }
}

fn put(u: &mut Used, fuel: &str, qty: f64) {
    match u.iter_mut().find(|(f, _)| f == fuel) {
        Some((_, q)) => *q = qty,
        None => u.push((fuel.into(), qty)),
    }
}

pub fn of(u: &Used, fuel: &str) -> f64 {
    u.iter().find(|(f, _)| f == fuel).map_or(0.0, |(_, q)| *q)
}

pub fn map(u: &Used) -> Map<String, Value> {
    u.iter().filter(|(_, q)| *q != 0.0).map(|(f, q)| (f.clone(), json!(q))).collect()
}

pub fn both(l: &LegOut) -> Used {
    let mut u = l.sea_used.clone();
    l.port_used.iter().for_each(|(f, q)| add(&mut u, f, *q));
    u
}

/// Speed of a row and tons a day: `sea`, `idle` and `work`, each for the main and the auxiliary engine, outside and inside a zone.
#[derive(Default)]
pub struct Pace {
    pub speed: Option<f64>,
    fuels: [String; 4],
    sea: [f64; 4],
    idle: [f64; 4],
    work: [f64; 4],
}

const TABLES: [&str; 4] = ["main", "main_zone", "aux", "aux_zone"];

/// A cell of the table of a set. What is blank for a zone is as outside.
fn rate(set: &Value, table: usize, key: &str) -> f64 {
    let own = &set[TABLES[table]][key];
    if own.is_null() && table % 2 == 1 { n(&set[TABLES[table - 1]][key]) } else { n(own) }
}

pub fn fuel_name(set: &Value, table: usize) -> &str {
    let own = |t: usize| set[TABLES[t]]["fuel"].as_str().filter(|f| !f.is_empty());
    own(table).or_else(|| own(table - table % 2)).unwrap_or(if table < 2 { "VLSFO" } else { "MGO" })
}

fn sea_key(table: usize, laden: bool) -> &'static str {
    if table >= 2 { "sea" } else { state(laden) }
}

fn state(laden: bool) -> &'static str {
    if laden { "laden" } else { "ballast" }
}

/// The two sets a speed lies between, and how far it is from the first. None outside of what the ship's table knows.
pub fn between(b: &Value, speed: f64, laden: bool) -> Option<(&Value, &Value, f64)> {
    let mut sets: Vec<&Value> = rows(&b["vessel"]["sets"]).iter().filter(|s| n(&s[state(laden)]) > 0.0).collect();
    sets.sort_by(|p, q| n(&p[state(laden)]).total_cmp(&n(&q[state(laden)])));
    let hi = sets.iter().position(|s| n(&s[state(laden)]) >= speed - 1e-9)?;
    let (h, vh) = (sets[hi], n(&sets[hi][state(laden)]));
    if (vh - speed).abs() < 1e-9 {
        return Some((h, h, 0.0));
    }
    let l = sets[hi.checked_sub(1)?];
    let vl = n(&l[state(laden)]);
    Some((l, h, (speed - vl) / (vh - vl)))
}

pub fn pace(b: &Value, leg: &Value, laden: bool) -> Pace {
    let set = set_of(b, leg);
    let own = leg["speed"].as_f64().filter(|v| *v > 0.0);
    let mut p = Pace { speed: own.or(set[state(laden)].as_f64()).filter(|v| *v > 0.0), ..Pace::default() };
    let mixed = own.and_then(|v| between(b, v, laden));
    for t in 0..4 {
        let key = sea_key(t, laden);
        p.fuels[t] = fuel_name(set, t).into();
        p.sea[t] = mixed.map_or_else(|| rate(set, t, key), |(l, h, f)| rate(l, t, key) + (rate(h, t, key) - rate(l, t, key)) * f);
        p.idle[t] = rate(set, t, "idle");
        p.work[t] = rate(set, t, "work");
    }
    p
}

impl Pace {
    /// `inside`: the part of the days spent in a zone.
    fn burn(&self, u: &mut Used, tons: &[f64; 4], days: f64, inside: f64) {
        for t in 0..4 {
            add(u, &self.fuels[t], days * if t % 2 == 1 { inside } else { 1.0 - inside } * tons[t]);
        }
    }

    pub fn at_sea(&self, days: f64, inside: f64) -> Used {
        let mut u = vec![];
        self.burn(&mut u, &self.sea, days, inside);
        u
    }

    /// Tons of each fuel for a mile outside and inside a zone.
    pub fn a_mile(&self) -> Option<(Used, Used)> {
        let days = 1.0 / (self.speed? * 24.0);
        Some((self.at_sea(days, 0.0), self.at_sea(days, 1.0)))
    }
}

/// Fills what a row burns. A tank measured at both ends goes before the table. `before`: the tanks when the last port was left.
pub fn burn(o: &mut LegOut, leg: &Value, rec: &Value, before: &Value, pace: &Pace) {
    let inside = if o.miles > 0.0 { (o.zone_miles / o.miles).clamp(0.0, 1.0) } else { 0.0 };
    let zone_port = leg["zone_port"] == true;
    o.sea_used = pace.at_sea(o.sea, inside);
    let port = if zone_port { 1.0 } else { 0.0 };
    pace.burn(&mut o.port_used, &pace.idle, o.idle, port);
    pace.burn(&mut o.port_used, &pace.work, o.work, port);
    o.zone_days = o.sea * inside + if zone_port { o.stay } else { 0.0 };
    for (fuel, there) in rec["rob_in"].as_object().into_iter().flatten() {
        let Some(there) = there.as_f64() else { continue };
        if let Some(from) = before[fuel].as_f64() {
            put(&mut o.sea_used, fuel, from - there);
            o.real_fuel = true;
        }
        if let Some(left) = rec["rob_out"][fuel].as_f64() {
            put(&mut o.port_used, fuel, there + n(&rec["took"][fuel]["qty"]) - left);
            o.real_fuel = true;
        }
    }
}

pub struct Line {
    pub fuel: String,
    pub price: Option<f64>,
    pub used: f64,
    pub amount: f64,
}

impl Line {
    pub fn json(&self) -> Value {
        json!({ "fuel": self.fuel, "price": self.price, "used": self.used, "amount": self.amount })
    }
}

/// What came on board in a row: before and after the stay. A record goes before the plan.
fn supplies(leg: &Value, fuel: &str, real: bool) -> [(f64, Option<f64>); 2] {
    let one = |v: &Value| (n(&v["qty"]), v["price"].as_f64());
    let took = &leg["record"]["took"];
    if real && took.as_object().is_some_and(|t| !t.is_empty()) {
        return [one(&took[fuel]), (0.0, None)];
    }
    [one(&leg["supply_in"][fuel]), one(&leg["supply_out"][fuel])]
}

pub const WAYS: [&str; 3] = ["average", "fifo", "supply_first"];

/// What `used` tons cost out of `lots`, the first of which was on board at the start. What is missing costs as the last lot used.
fn cost(lots: &[(f64, f64)], used: f64, way: &str) -> f64 {
    if way == "average" {
        return used * lots.iter().map(|(q, p)| q * p).sum::<f64>() / lots.iter().map(|(q, _)| q).sum::<f64>();
    }
    let mut order: Vec<(f64, f64)> = lots.to_vec();
    if way == "supply_first" {
        order.rotate_left(1);
    }
    order.retain(|(q, _)| *q > 0.0);
    let (mut left, mut sum) = (used, 0.0);
    for (i, (q, p)) in order.iter().enumerate() {
        let take = if i + 1 == order.len() { left } else { left.min(*q) };
        sum += take * p;
        left -= take;
    }
    sum
}

/// Prices what the whole voyage burns and works out what is left in the tanks at each row.
pub fn price(k: &mut Calc, b: &Value, real: bool) {
    let mut used: Used = vec![];
    let set = set_of(b, &Value::Null);
    if !set.is_null() {
        (0..4).for_each(|t| add(&mut used, fuel_name(set, t), 0.0));
    }
    for l in &k.legs {
        both(l).iter().for_each(|(f, q)| add(&mut used, f, *q));
    }
    let stock = &b["stock"];
    let legs = rows(&b["legs"]);
    let (mut tanks, mut short, mut prices) = (vec![], vec![], Map::new());
    let mut sums = [0.0; 3];
    let mut any = false;
    let way = WAYS.iter().position(|w| stock["how"] == *w).unwrap_or(0);
    for (fuel, qty) in &used {
        let own = b["prices"][fuel].as_f64();
        let start = (n(&stock["start"][fuel]["qty"]), stock["start"][fuel]["price"].as_f64());
        let given: Vec<[(f64, Option<f64>); 2]> = legs.iter().map(|l| supplies(l, fuel, real)).collect();
        let lots: Vec<(f64, f64)> = std::iter::once(&start).chain(given.iter().flatten()).map(|(q, p)| (*q, p.or(own).unwrap_or(0.0))).collect();
        let full = lots.iter().map(|(q, _)| q).sum::<f64>() > 0.0;
        let plain = qty * own.unwrap_or(0.0);
        let by: Vec<f64> = WAYS.iter().map(|w| if full { cost(&lots, *qty, w) } else { plain }).collect();
        by.iter().zip(&mut sums).for_each(|(v, s)| *s += v);
        let on = stock["use"] == true && full;
        let amount = if on { by[way] } else { plain };
        let shown = if on { Some(if *qty > 0.0 { amount / qty } else { cost(&lots, 1.0, WAYS[way]) }) } else { own };
        if full {
            any = true;
            prices.insert(fuel.clone(), json!(if *qty > 0.0 { by[way] / qty } else { cost(&lots, 1.0, WAYS[way]) }));
            let mut left = start.0;
            let mut missing = 0.0;
            for ((l, o), [first, last]) in legs.iter().zip(&k.legs).zip(&given) {
                let rec = if real { &l["record"] } else { &Value::Null };
                let there = rec["rob_in"][fuel].as_f64().unwrap_or(left - of(&o.sea_used, fuel));
                let away = there + first.0 - of(&o.port_used, fuel);
                left = rec["rob_out"][fuel].as_f64().unwrap_or(away + last.0);
                tanks.push(json!({ "leg": o.id, "fuel": fuel, "in": there, "out": left }));
                let low = -there.min(away);
                if low > missing + 1e-9 {
                    short.push(json!({ "leg": o.id, "fuel": fuel, "qty": low - missing }));
                    missing = low;
                }
            }
        }
        k.costs.bunker += amount;
        k.fuels.push(Line { fuel: fuel.clone(), price: shown, used: *qty, amount });
    }
    let sum = |i: usize| any.then_some(sums[i]);
    k.stock = json!({ "legs": tanks, "short": short, "price": prices, "methods": { "average": sum(0), "fifo": sum(1), "supply_first": sum(2) } });
}
