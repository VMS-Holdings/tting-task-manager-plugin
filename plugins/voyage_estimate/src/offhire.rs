//! Time the ship was not on hire, and what goes off the hire for it.
use crate::calc::main_amount;
use crate::val::{DAY, n};
use plugin_kit::serde_json::{Value, json};

pub struct Off {
    pub days: f64,
    pub amount: f64,
    pub open: bool,
    pub outside: bool,
}

/// `from` and `to` are the voyage. What lies outside of it does not count.
pub fn work_out(o: &Value, b: &Value, from: i64, to: i64, now: i64) -> Off {
    let begin = o["from"].as_i64().unwrap_or(from);
    let end = o["to"].as_i64().unwrap_or(now.max(begin));
    let days = (end.min(to) - begin.max(from)).max(0) as f64 / DAY;
    let hire = n(&b["hire"]) * days * n(&o["pct"]) / 100.0 * (1.0 - n(&b["hire_comm"]) / 100.0);
    Off { days, amount: hire + main_amount(b, &o["fuel"]) + main_amount(b, &o["extra"]), open: o["to"].is_null(), outside: begin < from || end > to }
}

/// The stop as it is shown.
pub fn shown(o: &Value, b: &Value, span: (i64, i64), now: i64) -> Value {
    let off = work_out(o, b, span.0, span.1, now);
    let mut v = o.clone();
    v["days"] = json!(off.days);
    v["amount"] = json!(off.amount);
    v["open"] = json!(off.open);
    v["outside"] = json!(off.outside);
    v
}

/// Whether at some moment the stops together take more than all of the hire.
pub fn overlaps(all: &[Value]) -> bool {
    let end = |o: &Value| o["to"].as_i64().unwrap_or(i64::MAX);
    all.iter().filter_map(|o| o["from"].as_i64()).any(|t| all.iter().filter(|o| o["from"].as_i64().is_some_and(|f| f <= t) && end(o) > t).map(|o| n(&o["pct"])).sum::<f64>() > 100.0 + 1e-9)
}
