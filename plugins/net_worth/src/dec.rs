//! Exact decimals. No amount goes through a float.
pub use rust_decimal::Decimal as Dec;
use rust_decimal::RoundingStrategy;
use rust_decimal::prelude::ToPrimitive;
use serde_json::Value;

pub const HUNDRED: Dec = Dec::ONE_HUNDRED;
/// Sums of the base currency stay below what a screen can hold exactly, whatever rate a person writes.
const FAR: i64 = 4_000_000_000_000_000;

/// Half goes away from zero.
pub fn round(d: Dec, places: u32) -> Dec {
    d.round_dp_with_strategy(places, RoundingStrategy::MidpointAwayFromZero).normalize()
}

/// `1234.5`, the way the database and JSON write it.
pub fn read(s: &str) -> Option<Dec> {
    s.parse().ok().or_else(|| Dec::from_scientific(s).ok()).map(|d: Dec| d.normalize())
}

pub fn of_json(v: &Value) -> Option<Dec> {
    match v {
        Value::Number(n) => read(&n.to_string()),
        Value::String(s) => read(s.trim()),
        _ => None,
    }
}

pub fn json(d: Dec) -> Value {
    serde_json::from_str(&d.normalize().to_string()).unwrap_or(Value::Null)
}

pub fn text(d: Option<Dec>) -> Option<String> {
    d.map(|d| d.normalize().to_string())
}

pub fn mul(a: Dec, b: Dec) -> Dec {
    a.checked_mul(b).unwrap_or(Dec::MAX)
}

pub fn add(a: Dec, b: Dec) -> Dec {
    a.checked_add(b).unwrap_or(Dec::MAX)
}

/// `12.345` with two places as `1235`.
pub fn minor(d: Dec, places: u32) -> Option<i64> {
    round(d.checked_mul(Dec::from(10i64.pow(places)))?, 0).to_i64()
}

/// `None` when the currency has no such amount.
pub fn exact(d: Dec, places: u32) -> Option<i64> {
    (round(d, places) == d).then(|| minor(d, places)).flatten()
}

pub fn major(minor: i64, places: u32) -> Dec {
    Dec::new(minor, places)
}

/// An amount of one currency in the smallest unit of another.
pub fn exchange(own: i64, places: u32, rate: Dec, to_places: u32) -> i64 {
    let far = if own < 0 { -FAR } else { FAR };
    major(own, places).checked_mul(rate).and_then(|d| minor(d, to_places)).map_or(far, |n| n.clamp(-FAR, FAR))
}

/// `part` of `whole` in percent. Nothing is a share of zero or less.
pub fn percent(part: i64, whole: i64, places: u32) -> Option<Dec> {
    (whole > 0).then(|| round(mul(Dec::from(part), HUNDRED) / Dec::from(whole), places))
}
