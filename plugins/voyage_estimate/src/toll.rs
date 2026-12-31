//! What a canal takes for the ship: tons in steps, each at its rate, in SDR.
use crate::val::{n, rows, text};
use plugin_kit::serde_json::{Value, json};

pub struct Toll {
    pub rows: Vec<Value>,
    pub tons: f64,
    pub from: &'static str,
    pub total: f64,
}

/// Which canal a row is.
pub fn canal_of(leg: &Value) -> Option<&'static str> {
    let port = text(&leg["port"]).to_lowercase();
    if leg["type"] == "canal" { crate::sea::CANALS.into_iter().find(|c| port.contains(c)) } else { None }
}

/// None without a table or without any tonnage of the ship.
pub fn work_out(toll: &Value, b: &Value, leg: &Value) -> Option<Toll> {
    if toll.is_null() {
        return None;
    }
    let ship = &b["vessel"];
    let of_canal = canal_of(leg).filter(|c| *c != "kiel").map(|c| (c, n(&ship[c])));
    let (from, tons) = [("hand", n(&toll["tons"]))].into_iter().chain(of_canal).chain([("gt", n(&ship["gt"]))]).find(|(_, t)| *t > 0.0)?;
    let (mut below, mut total, mut out) = (0.0, n(&toll["extra"]), vec![]);
    let steps = rows(&toll["steps"]);
    for (i, s) in steps.iter().enumerate() {
        // The last step takes what is left.
        let to = if i + 1 == steps.len() { f64::MAX } else { s["to"].as_f64().unwrap_or(f64::MAX) };
        let part = (tons.min(to) - below).max(0.0);
        below += part;
        let amount = part * n(&s["rate"]) * n(&toll["sdr"]);
        total += amount;
        out.push(json!({ "to": s["to"], "rate": s["rate"], "tons": part, "amount": amount }));
    }
    Some(Toll { rows: out, tons, from, total })
}
