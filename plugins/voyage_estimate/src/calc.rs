//! The whole arithmetic of a sheet: one pure function over its body. The screen, the tools and every window of analysis use it.
use crate::fuel::{self, Used};
use crate::val::{DAY, find, n, rows, text};
use plugin_kit::serde_json::{Map, Value, json};

/// What a voyage knows beyond its sheet. With it, what was recorded takes the place of what was planned.
pub struct Real<'a> {
    pub offhires: &'a [Value],
    pub now: i64,
}

#[derive(Default, Clone)]
pub struct LegOut {
    pub id: String,
    pub laden: bool,
    pub sea: f64,
    pub idle: f64,
    pub work: f64,
    pub stay: f64,
    pub qty: f64,
    pub speed: Option<f64>,
    pub arrive: Option<i64>,
    pub sail: Option<i64>,
    pub day_in: Option<f64>,
    pub day_out: f64,
    pub miles: f64,
    pub zone_miles: f64,
    pub zone_days: f64,
    pub charge: f64,
    pub dem: f64,
    pub des: f64,
    pub sea_used: Used,
    pub port_used: Used,
    pub real_sea: bool,
    pub real_port: bool,
    pub real_fuel: bool,
}

/// One side of a freight: what is paid for the cargo and what goes off it.
#[derive(Default, Clone)]
pub struct Side {
    pub freight: f64,
    pub rate: Option<f64>,
    pub address: f64,
    pub broker: f64,
    pub tax: f64,
    pub liner: f64,
    pub dem: f64,
    pub des: f64,
}

impl Side {
    pub fn net(&self) -> f64 {
        self.freight - self.address - self.broker - self.tax - self.liner + self.dem - self.des
    }

    fn json(&self) -> Value {
        json!({ "freight": self.freight, "rate": self.rate, "address": self.address, "broker": self.broker, "tax": self.tax, "liner": self.liner, "net": self.net() })
    }

    fn sum(&self) -> Value {
        json!({ "freight": self.freight, "comm": self.address + self.broker, "tax": self.tax, "liner": self.liner, "laytime": self.dem - self.des, "net": self.net() })
    }

    fn plus(&mut self, o: &Side) {
        self.freight += o.freight;
        self.address += o.address;
        self.broker += o.broker;
        self.tax += o.tax;
        self.liner += o.liner;
        self.dem += o.dem;
        self.des += o.des;
    }
}

pub struct CargoOut {
    pub id: String,
    pub qty: f64,
    pub own: Side,
    pub out: Option<Side>,
}

#[derive(Default)]
pub struct Costs {
    pub charge: f64,
    pub bunker: f64,
    pub address: f64,
    pub broker: f64,
    pub tax: f64,
    pub dem: f64,
    pub des: f64,
    pub liner: f64,
    pub comms: f64,
    pub hold: f64,
    pub ballast_bonus: f64,
    pub routing: f64,
    pub emission: f64,
    pub other: f64,
}

impl Costs {
    /// By the names of `pnl.*`, in the order they are shown.
    pub fn lines(&self) -> [(&'static str, f64); 11] {
        [
            ("bunker", self.bunker),
            ("charge", self.charge),
            ("comm", self.address + self.broker),
            ("tax", self.tax),
            ("laytime", self.des - self.dem),
            ("liner", self.liner),
            ("comms", self.comms),
            ("hold", self.hold),
            ("ballast_bonus", self.ballast_bonus),
            ("routing", self.routing),
            ("emission", self.emission),
        ]
    }

    pub fn sum(&self) -> f64 {
        self.lines().iter().map(|(_, v)| v).sum::<f64>() + self.other
    }

    fn json(&self) -> Value {
        json!({ "charge": self.charge, "bunker": self.bunker, "address": self.address, "broker": self.broker, "tax": self.tax, "dem": self.dem, "des": self.des, "liner": self.liner,
            "comms": self.comms, "hold": self.hold, "ballast_bonus": self.ballast_bonus, "routing": self.routing, "emission": self.emission, "other": self.other })
    }
}

#[derive(Default)]
pub struct Calc {
    pub days: f64,
    pub sea: f64,
    pub port: f64,
    pub no_miles: usize,
    pub legs: Vec<LegOut>,
    pub cargo: Vec<CargoOut>,
    pub freight: f64,
    pub other_in: f64,
    pub revenue: f64,
    pub costs: Costs,
    pub opex: f64,
    pub op_profit: f64,
    /// Hire of one day after commission.
    pub net_hire: f64,
    pub off_days: f64,
    pub off_amount: f64,
    pub hire: f64,
    pub cost: f64,
    pub profit: f64,
    pub qty: Option<f64>,
    pub fuels: Vec<fuel::Line>,
    pub stock: Value,
    pub relet: Value,
    pub tc: Value,
    pub loadable: Value,
    pub kind: String,
}

/// An amount in the main currency of the sheet.
pub fn main_amount(b: &Value, m: &Value) -> f64 {
    let rate = m["cur"].as_str().map_or(1.0, |c| n(&b["rates"][c]["rate"]));
    n(&m["v"]) * rate
}

/// The expected amount of an entry that may be recorded: a part of it so far never lowers what was planned, only a final one does.
fn expected(b: &Value, rec: &Value, plan: f64) -> f64 {
    let so_far = main_amount(b, &rec["amount"]);
    match rec["state"].as_str() {
        Some("none") => 0.0,
        Some("done") if !rec["amount"].is_null() => so_far,
        _ => plan.max(so_far),
    }
}

pub fn charge(b: &Value, leg: &Value) -> f64 {
    let c = &leg["charge"];
    let own = if c["mode"] == "items" { rows(&c["items"]).iter().map(|i| main_amount(b, &i["amount"])).sum() } else { main_amount(b, &c["one"]) };
    own + crate::toll::work_out(&c["toll"], b, leg).map_or(0.0, |t| t.total)
}

fn side(b: &Value, terms: &Value, qty: f64) -> Side {
    let fixed = terms["total"].as_f64();
    let freight = fixed.unwrap_or(qty * n(&terms["rate"]));
    let rate = if fixed.is_some() { (qty > 0.0).then_some(freight / qty) } else { terms["rate"].as_f64() };
    let part = |k: &str| freight * n(&terms[k]) / 100.0;
    let liner = main_amount(b, &terms["liner"]) * if terms["liner_by"] == "mt" { qty } else { 1.0 };
    Side { freight, rate, address: part("address"), broker: part("broker"), tax: part("tax"), liner, dem: main_amount(b, &terms["dem"]), des: main_amount(b, &terms["des"]) }
}

/// Whether the ship carries cargo on the way to each row.
pub fn laden(legs: &[Value]) -> Vec<bool> {
    let first = legs.iter().position(|l| l["type"] == "load");
    let last = legs.iter().rposition(|l| l["type"] == "discharge");
    (0..legs.len()).map(|i| first.is_some_and(|f| f < i) && last.is_some_and(|d| d >= i)).collect()
}

/// What is worked in a row: loaded, or discharged without what goes to other ports.
pub fn worked(b: &Value, leg: &str) -> f64 {
    let mut q = 0.0;
    for c in rows(&b["cargo"]) {
        let split: f64 = rows(&c["splits"]).iter().map(|s| n(&s["qty"])).sum();
        if c["leg_load"] == leg {
            q += n(&c["qty"]);
        }
        if c["leg_discharge"] == leg {
            q += (n(&c["qty"]) - split).max(0.0);
        }
        q += rows(&c["splits"]).iter().filter(|s| s["leg"] == leg).map(|s| n(&s["qty"])).sum::<f64>();
    }
    q
}

/// The margin of each row: by what it has of its own, else the same for all that can have one.
fn share(margin: f64, own: &[f64], may: &[bool]) -> Vec<f64> {
    let sum: f64 = own.iter().sum();
    let k = may.iter().filter(|m| **m).count() as f64;
    own.iter().zip(may).map(|(v, m)| if sum > 0.0 { margin * v / sum } else if *m { margin / k } else { 0.0 }).collect()
}

pub fn calc(b: &Value, kind: &str, real: Option<&Real>) -> Calc {
    let mut k = Calc { kind: kind.into(), ..Calc::default() };
    let t0 = real.and_then(|_| b["legs"][0]["record"]["sailed"].as_i64()).or(b["start"].as_i64());
    if kind == "tc" { crate::tc::days(&mut k, b, t0) } else { route(&mut k, b, real, t0) }
    let units: Vec<&str> = rows(&b["cargo"]).iter().map(|c| text(&c["unit"])).collect();
    for c in rows(&b["cargo"]) {
        let qty = n(&c["qty"]);
        let out = (kind == "relet" && c["out"].is_object()).then(|| side(b, &c["out"], qty));
        k.cargo.push(CargoOut { id: text(&c["id"]).into(), qty, own: side(b, c, qty), out });
    }
    k.qty = (kind != "tc" && units.windows(2).all(|w| w[0] == w[1])).then(|| k.cargo.iter().map(|c| c.qty).sum());
    let others = |side: &str| rows(&b["other"]).iter().filter(|o| o["side"] == side).map(|o| main_amount(b, &o["amount"])).sum::<f64>();
    k.other_in = others("in");
    k.costs.other = others("out");
    k.net_hire = n(&b["hire"]) * (1.0 - n(&b["hire_comm"]) / 100.0);
    if kind == "relet" {
        relet(&mut k);
    } else {
        voyage_money(&mut k, b, real, t0);
    }
    k.loadable = crate::loadable::work_out(&b["loadable"], b, &k);
    k
}

fn relet(k: &mut Calc) {
    let (mut own, mut out) = (Side::default(), Side::default());
    for c in &k.cargo {
        own.plus(&c.own);
        if let Some(o) = &c.out {
            out.plus(o);
        }
    }
    let other = k.other_in - k.costs.other;
    k.freight = own.freight;
    k.revenue = own.freight + k.other_in;
    k.profit = own.net() - out.net() + other;
    k.op_profit = k.profit;
    k.opex = k.revenue - k.profit;
    k.cost = k.opex;
    k.net_hire = 0.0;
    k.stock = json!({ "legs": [], "short": [], "price": {}, "methods": { "average": null, "fifo": null, "supply_first": null } });
    k.relet = json!({ "in": own.sum(), "out": out.sum(), "other": other });
}

fn voyage_money(k: &mut Calc, b: &Value, real: Option<&Real>, t0: Option<i64>) {
    let of = |key: &str| main_amount(b, &b[key]);
    let comms = main_amount(b, &b["comms"]["amount"]);
    k.costs.comms = match text(&b["comms"]["by"]) {
        "month" => comms / 30.0 * k.days,
        "calendar" => t0.map_or(0.0, |t| comms * months(t, k.days)),
        _ => comms,
    };
    (k.costs.hold, k.costs.ballast_bonus, k.costs.routing, k.costs.emission) = (of("hold"), of("ballast_bonus"), of("routing"), of("emission"));
    if k.kind != "tc" {
        for c in &k.cargo {
            k.freight += c.own.freight;
            k.costs.address += c.own.address;
            k.costs.broker += c.own.broker;
            k.costs.tax += c.own.tax;
            k.costs.liner += c.own.liner;
        }
        for l in &k.legs {
            k.costs.charge += l.charge;
            k.costs.dem += l.dem;
            k.costs.des += l.des;
        }
    }
    fuel::price(k, b, real.is_some());
    k.revenue = k.freight + k.other_in;
    if k.kind == "tc" {
        crate::tc::money(k, b);
    }
    k.opex = k.costs.sum();
    k.op_profit = k.revenue - k.opex;
    if let Some(r) = real {
        let from = t0.unwrap_or(i64::MIN);
        let to = t0.map_or(i64::MAX, |t| t + (k.days * DAY).round() as i64);
        for o in r.offhires {
            let off = crate::offhire::work_out(o, b, from, to, r.now);
            k.off_days += off.days * n(&o["pct"]) / 100.0;
            k.off_amount += off.amount;
        }
    }
    k.hire = k.net_hire * k.days - k.off_amount;
    k.cost = k.opex + k.hire;
    k.profit = k.revenue - k.cost;
}

/// How many monthly amounts `days` from `t0` take: each month by its own length, in UTC.
fn months(t0: i64, days: f64) -> f64 {
    use chrono::{DateTime, Datelike, NaiveDate};
    let end = t0 as f64 + days * DAY;
    let (mut t, mut sum) = (t0 as f64, 0.0);
    while t < end {
        let Some(d) = DateTime::from_timestamp_millis(t as i64).map(|d| d.date_naive()) else { break };
        let (y, m) = if d.month() == 12 { (d.year() + 1, 1) } else { (d.year(), d.month() + 1) };
        let start = |y, m| NaiveDate::from_ymd_opt(y, m, 1).and_then(|d| d.and_hms_opt(0, 0, 0)).map_or(f64::MAX, |d| d.and_utc().timestamp_millis() as f64);
        let next = start(y, m);
        sum += (next.min(end) - t) / (next - start(d.year(), d.month()));
        t = next;
    }
    sum
}

fn route(k: &mut Calc, b: &Value, real: Option<&Real>, t0: Option<i64>) {
    let legs = rows(&b["legs"]);
    let loaded = laden(legs);
    let paces: Vec<fuel::Pace> = legs.iter().zip(&loaded).map(|(l, laden)| fuel::pace(b, l, *laden)).collect();
    let is_port = |l: &Value| matches!(text(&l["type"]), "load" | "discharge" | "bunker" | "canal");
    let raw_sea: Vec<f64> = legs
        .iter()
        .enumerate()
        .map(|(i, l)| match paces[i].speed {
            Some(v) if i > 0 => n(&l["miles"]) / v / 24.0 * (1.0 + n(&l["weather"]) / 100.0),
            _ => 0.0,
        })
        .collect();
    let raw_idle: Vec<f64> = legs.iter().enumerate().map(|(i, l)| if i > 0 { n(&l["idle"]) } else { 0.0 }).collect();
    let (margin_sea, margin_port) = (n(&b["margin_sea"]), n(&b["margin_port"]));
    let extra_sea = share(margin_sea, &raw_sea, &(0..legs.len()).map(|i| i > 0).collect::<Vec<_>>());
    let extra_idle = share(margin_port, &raw_idle, &legs.iter().enumerate().map(|(i, l)| i > 0 && is_port(l)).collect::<Vec<_>>());
    let mut t = t0.map(|t| t as f64);
    // No plan runs past the next recorded time: a row without its times gets what is left before it.
    let mut most = vec![f64::MAX; 2 * legs.len() + 1];
    for (i, l) in legs.iter().enumerate().rev().filter(|_| real.is_some()) {
        let at = |k: &str| l["record"][k].as_i64().map(|a| a as f64);
        most[2 * i + 1] = at("sailed").unwrap_or(most[2 * i + 2]);
        most[2 * i] = at("arrived").unwrap_or(most[2 * i + 1]);
    }
    let mut day = 0.0;
    let none = Value::Null;
    for (i, l) in legs.iter().enumerate() {
        let rec = if real.is_some() { &l["record"] } else { &none };
        let id = text(&l["id"]);
        let mut o = LegOut { id: id.into(), laden: loaded[i], qty: worked(b, id), speed: paces[i].speed.filter(|_| i > 0), ..LegOut::default() };
        if i > 0 {
            o.miles = rec["miles"].as_f64().unwrap_or(n(&l["miles"]));
            o.zone_miles = rec["zone_miles"].as_f64().unwrap_or(n(&l["zone_miles"]));
            k.no_miles += (l["miles"].is_null() && rec["miles"].is_null()) as usize;
            let plan = raw_sea[i] + extra_sea[i];
            let arrived = rec["arrived"].as_i64().map(|a| a as f64);
            let days = match (arrived, t) {
                (Some(a), Some(t)) => (a - t) / DAY,
                (None, Some(t)) => plan.min(((most[2 * i] - t) / DAY).max(0.0)),
                _ => plan,
            };
            o.real_sea = arrived.is_some();
            o.sea = days.max(0.0);
            t = arrived.or(t.map(|t| t + days * DAY));
            day += days;
            k.sea += days;
            o.arrive = t.map(|t| t.round() as i64);
            o.day_in = Some(day);

            let rate = n(&l["rate"]);
            o.work = l["work"].as_f64().unwrap_or(if rate > 0.0 { o.qty / rate } else { 0.0 });
            o.idle = raw_idle[i] + extra_idle[i];
            let sailed = rec["sailed"].as_i64().map(|s| s as f64);
            if let (Some(s), Some(t)) = (sailed, t) {
                let stay = (s - t) / DAY;
                match rec["idle"].as_f64() {
                    Some(idle) => o.idle = idle.min(stay).max(0.0),
                    None => o.idle = (stay - o.work).max(0.0),
                }
                o.work = (stay - o.idle).max(0.0);
                o.stay = stay;
                o.real_port = true;
            } else {
                o.stay = o.idle + o.work;
                if let Some(left) = t.map(|t| ((most[2 * i + 1] - t) / DAY).max(0.0)).filter(|left| *left < o.stay) {
                    (o.stay, o.work) = (left, o.work.min(left));
                    o.idle = left - o.work;
                }
            }
            t = sailed.or(t.map(|t| t + o.stay * DAY));
            day += o.stay;
            k.port += o.stay;
        }
        o.sail = t.map(|t| t.round() as i64);
        o.day_out = day;
        o.charge = expected(b, &rec["charge"], charge(b, l));
        o.dem = expected(b, &rec["dem"], main_amount(b, &l["dem"]));
        o.des = expected(b, &rec["des"], main_amount(b, &l["des"]));
        let before = if i > 0 && real.is_some() { &legs[i - 1]["record"]["rob_out"] } else { &none };
        fuel::burn(&mut o, l, rec, before, &paces[i]);
        k.legs.push(o);
    }
    let given: f64 = extra_sea.iter().sum();
    k.sea += margin_sea - given;
    k.port += margin_port - extra_idle.iter().sum::<f64>();
    k.days = k.sea + k.port;
}

fn div(a: f64, b: f64) -> Option<f64> {
    (b > 0.0).then_some(a / b)
}

impl Calc {
    pub fn daily(&self) -> Option<f64> {
        if self.kind == "relet" { None } else { div(self.op_profit, self.days) }
    }

    pub fn leg(&self, id: &str) -> Option<&LegOut> {
        self.legs.iter().find(|l| l.id == id)
    }

    /// What of the profit follows the freight when every rate grows in the same proportion.
    pub fn net_freight(&self) -> f64 {
        self.cargo.iter().map(|c| c.own.freight - c.own.address - c.own.broker - c.own.tax).sum()
    }

    /// Each cost by its name, the hire first.
    pub fn cost_lines(&self) -> Vec<(&'static str, f64)> {
        if self.kind == "relet" {
            return vec![];
        }
        let mut all = vec![("hire", self.hire)];
        all.extend(self.costs.lines());
        all.push(("other", self.costs.other));
        all.retain(|(_, v)| v.abs() > 1e-9);
        all.sort_by(|a, b| b.1.total_cmp(&a.1));
        all
    }

    pub fn shares(&self) -> Value {
        let lines = self.cost_lines();
        let sum: f64 = lines.iter().map(|(_, v)| v.max(0.0)).sum();
        lines.iter().map(|(k, v)| json!({ "key": k, "amount": v, "pct": (self.cost > 0.0 && *v > 0.0).then(|| v / sum * 100.0) })).collect()
    }

    pub fn json(&self) -> Value {
        let daily = |v: f64| if self.kind == "relet" { None } else { div(v, self.days) };
        let sum = |f: fn(&LegOut) -> f64| self.legs.iter().map(f).sum::<f64>();
        let legs: Map<String, Value> = self.legs.iter().map(|l| (l.id.clone(), l.json())).collect();
        let cargo: Map<String, Value> = self
            .cargo
            .iter()
            .map(|c| {
                let mut v = c.own.json();
                v["out"] = c.out.as_ref().map_or(Value::Null, Side::json);
                (c.id.clone(), v)
            })
            .collect();
        let ton = self.qty.unwrap_or(0.0);
        let mut out = json!({
            "days": self.days, "sea": self.sea, "port": self.port, "ballast": sum(|l| if l.laden { 0.0 } else { l.sea }), "laden": sum(|l| if l.laden { l.sea } else { 0.0 }),
            "zone_days": sum(|l| l.zone_days), "miles": sum(|l| l.miles), "zone_miles": sum(|l| l.zone_miles), "no_miles": self.no_miles, "off_days": self.off_days,
            "revenue": self.revenue, "opex": self.opex, "op_profit": self.op_profit, "hire": self.hire, "cost": self.cost, "profit": self.profit, "daily": self.daily(),
            "daily_off": if self.off_days > 0.0 { div(self.op_profit, self.days - self.off_days) } else { None },
        });
        let rest = json!({
            "day_revenue": daily(self.revenue), "day_cost": daily(self.cost), "day_profit": daily(self.profit), "margin": div(self.profit * 100.0, self.revenue),
            "ton_profit": div(self.profit, ton), "ton_cost": div(self.cost, ton), "shares": self.shares(), "qty": self.qty, "avg_rate": div(self.freight, ton),
            "cargo": cargo, "legs": legs, "expenses": self.costs.json(), "other_in": self.other_in, "fuels": self.fuels.iter().map(fuel::Line::json).collect::<Vec<_>>(),
            "stock": self.stock, "relet": self.relet, "tc": self.tc, "loadable": self.loadable,
        });
        if let (Value::Object(o), Value::Object(r)) = (&mut out, rest) {
            o.extend(r);
        }
        if self.kind == "tc" {
            out["ballast"] = json!(self.sea);
        }
        out
    }
}

impl LegOut {
    fn json(&self) -> Value {
        json!({ "laden": self.laden, "sea": self.sea, "idle": self.idle, "work": self.work, "qty": self.qty, "speed": self.speed, "arrive": self.arrive, "sail": self.sail,
            "day_in": self.day_in, "day_out": self.day_out, "charge": self.charge, "dem": self.dem, "des": self.des, "used": fuel::map(&fuel::both(self)),
            "actual": { "sea": self.real_sea, "port": self.real_port, "fuel": self.real_fuel }, "sea_used": fuel::map(&self.sea_used), "port_used": fuel::map(&self.port_used), "stay": self.stay })
    }
}

/// How far a cargo goes on the route.
pub fn cargo_miles(k: &Calc, cargo: &Value) -> f64 {
    let at = |key: &str| k.legs.iter().position(|l| cargo[key] == l.id.as_str());
    match (at("leg_load"), at("leg_discharge")) {
        (Some(a), Some(b)) if a < b => k.legs[a + 1..=b].iter().map(|l| l.miles).sum(),
        _ => 0.0,
    }
}

/// The speed set a row sails with.
pub fn set_of<'a>(b: &'a Value, leg: &Value) -> &'a Value {
    let sets = &b["vessel"]["sets"];
    find(sets, text(&leg["set"])).or_else(|| find(sets, text(&b["set"]))).unwrap_or(&sets[0])
}
