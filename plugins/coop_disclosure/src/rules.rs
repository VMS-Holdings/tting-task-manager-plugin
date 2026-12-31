//! What the law says: who discloses, until when, and how much goes into the legal reserve.
//! Framework Act on Cooperatives, Enforcement Decree art. 12, 27, 31-7 (duty and deadline), Act art. 50 and 97 (reserve).
use crate::dates;
use crate::items::is_general;
use plugin_kit::serde_json::{Value, json};

pub const MEMBERS_FROM: i64 = 200;
pub const CAPITAL_FROM: i64 = 3_000_000_000;
const DUE_MONTHS: i64 = 4;

pub struct Judge {
    pub verdict: &'static str,
    pub why: Vec<&'static str>,
    pub missing: Vec<&'static str>,
}

/// `members`: of a union, those of its member cooperatives. `capital`: from the approved report only.
pub fn judge(kind: &str, members: Option<i64>, capital: Option<i64>) -> Judge {
    if !is_general(kind) {
        return Judge { verdict: "yes", why: vec!["kind"], missing: vec![] };
    }
    let mut why = vec![];
    if members.is_some_and(|n| n >= MEMBERS_FROM) {
        why.push("members");
    }
    if capital.is_some_and(|n| n >= CAPITAL_FROM) {
        why.push("capital");
    }
    let mut missing = vec![];
    if why.is_empty() {
        if members.is_none() {
            missing.push("members");
        }
        if capital.is_none() {
            missing.push("capital");
        }
    }
    Judge { verdict: if !why.is_empty() { "yes" } else if missing.is_empty() { "no" } else { "unknown" }, why, missing }
}

pub fn due(end: &str) -> String {
    dates::months(end, DUE_MONTHS)
}

pub fn due_json(end: &str, today: &str) -> Value {
    let date = due(end);
    json!({ "left": dates::between(today, &date), "weekend": dates::weekend(&date), "ended": end < today, "date": date })
}

pub fn reserve_rate(kind: &str, nonprofit: bool) -> i64 {
    if is_general(kind) || (kind == "mixed_union" && !nonprofit) { 10 } else { 30 }
}

/// The least to put aside, and whether the limit of three times the capital made it smaller.
pub fn reserve_min(retained: i64, rate: i64, capital: Option<i64>, reserve: Option<i64>) -> (i64, bool) {
    let share = if retained <= 0 { 0 } else { (retained * rate + 99) / 100 };
    match capital.zip(reserve) {
        Some((capital, reserve)) => {
            let room = (capital * 3 - reserve).max(0);
            (share.min(room), room < share)
        }
        None => (share, false),
    }
}
