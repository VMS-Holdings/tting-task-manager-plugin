//! A ship taken in and let out again: empty to where she is delivered, the time she is let, and back.
use crate::calc::{Calc, LegOut, main_amount};
use crate::fuel::{add, pace};
use crate::val::{DAY, n, rows, text};
use plugin_kit::serde_json::{Value, json};

/// Days of each period with its hire. A period ends after its days or at its date, and the last one takes what is left.
/// None when those before it are longer than the whole.
pub fn periods(tc: &Value, begin: Option<i64>) -> Option<Vec<(f64, f64)>> {
    let steps = rows(&tc["steps"]);
    let mut left = n(&tc["days"]);
    let whole = left;
    let mut out = vec![];
    for (i, s) in steps.iter().enumerate() {
        let until = s["until"].as_i64().zip(begin).map(|(u, b)| (u - b) as f64 / DAY - (whole - left));
        let days = if i + 1 == steps.len() { left } else { s["days"].as_f64().or(until).unwrap_or(left) };
        if days < -1e-9 || days > left + 1e-9 {
            return None;
        }
        left -= days;
        out.push((days, n(&s["rate"])));
    }
    Some(out)
}

/// The two empty voyages with the margin of the sea in them.
fn empty(b: &Value) -> [(f64, f64); 2] {
    let tc = &b["tc"];
    let (one, two) = (n(&tc["before"]), n(&tc["after"]));
    let k = if one + two > 0.0 { 1.0 + n(&b["margin_sea"]) / (one + two) } else { 1.0 };
    let part = |days: f64, zone: &Value| (days * k, if days > 0.0 { (n(zone) / days).clamp(0.0, 1.0) } else { 0.0 });
    [part(one, &tc["before_zone"]), part(two, &tc["after_zone"])]
}

pub fn begin(b: &Value, t0: Option<i64>) -> Option<i64> {
    t0.map(|t| t + (empty(b)[0].0 * DAY).round() as i64)
}

pub fn days(k: &mut Calc, b: &Value, t0: Option<i64>) {
    let trips = empty(b);
    let leg = &b["legs"][0];
    let p = pace(b, &Value::Null, false);
    let mut o = LegOut { id: text(&leg["id"]).into(), arrive: None, sail: t0, ..LegOut::default() };
    for (days, inside) in trips {
        p.at_sea(days, inside).iter().for_each(|(f, q)| add(&mut o.sea_used, f, *q));
        o.zone_days += days * inside;
    }
    k.legs.push(o);
    k.sea = if n(&b["tc"]["before"]) + n(&b["tc"]["after"]) > 0.0 { trips[0].0 + trips[1].0 } else { n(&b["margin_sea"]) };
    k.port = n(&b["margin_port"]);
    k.days = k.sea + n(&b["tc"]["days"]) + k.port;
}

pub fn money(k: &mut Calc, b: &Value) {
    let tc = &b["tc"];
    let t0 = k.legs[0].sail;
    let start = begin(b, t0);
    let days = n(&tc["days"]);
    let hire: f64 = periods(tc, start).unwrap_or_default().iter().map(|(d, r)| d * r).sum();
    let of = |key: &str| main_amount(b, &tc[key]);
    let (bonus, hold, comms) = (of("bonus"), of("hold"), of("comms") / 30.0 * days);
    k.costs.address = hire * n(&tc["address"]) / 100.0;
    k.costs.broker = hire * n(&tc["broker"]) / 100.0;
    k.revenue = hire + bonus + hold + comms + k.other_in;
    k.tc = json!({
        "in": { "hire": k.net_hire * k.days, "bonus": k.costs.ballast_bonus, "hold": k.costs.hold, "comms": k.costs.comms },
        "out": { "hire": hire, "comm": k.costs.address + k.costs.broker, "bonus": bonus, "hold": hold, "comms": comms, "bunker": k.costs.bunker },
        "days": k.days, "start": start, "end": start.map(|s| s + (days * DAY).round() as i64),
    });
}
