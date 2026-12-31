//! How a risk is scored: levels, what a control takes away, and how long a check of it holds.
use crate::clock;
use chrono::NaiveDate;
use plugin_kit::serde_json::{Value, json};

/// 1 low, 2 medium, 3 high, 4 very high.
pub fn level(score: i64) -> i64 {
    match score {
        ..=4 => 1,
        5..=9 => 2,
        10..=16 => 3,
        _ => 4,
    }
}

/// One place in the 5 by 5 table. Without both numbers it has no score and level 0.
pub fn cell(likelihood: Option<i64>, severity: Option<i64>) -> Value {
    let score = likelihood.zip(severity).map(|(l, s)| l * s);
    json!({ "likelihood": likelihood, "severity": severity, "score": score, "level": score.map_or(0, level) })
}

/// What the last check says today. A pass that is overdue counts as `watch`, a fail stays a fail.
pub fn health(last: Option<(&str, NaiveDate)>, every: i64, today: NaiveDate) -> &'static str {
    match last {
        None => "unknown",
        Some(("fail", _)) => "failed",
        Some(("pass", on)) if next_check(on, every).is_none_or(|next| next >= today) => "good",
        Some(_) => "watch",
    }
}

pub fn next_check(last: NaiveDate, every: i64) -> Option<NaiveDate> {
    (every > 0).then(|| clock::plus_days(last, every as u64))
}

/// The share of the likelihood that a control in use takes away, 0 to 1.
pub fn effect(weight: &str, health: &str, evidence: &str) -> f64 {
    let weight = match weight {
        "high" => 0.8,
        "mid" => 0.5,
        "low" => 0.2,
        _ => 0.0,
    };
    let health = match health {
        "good" => 1.0,
        "watch" => 0.5,
        _ => 0.0,
    };
    let evidence = match evidence {
        "high" => 1.0,
        "mid" => 0.75,
        "low" => 0.5,
        _ => 0.0,
    };
    weight * health * evidence
}

/// The likelihood that is left, before and after rounding up.
pub fn left(likelihood: i64, effects: &[f64]) -> (f64, i64) {
    let exact = likelihood as f64 * effects.iter().map(|e| 1.0 - e).product::<f64>();
    // Without the small step back a product such as 2.0000000000000004 would round up to 3.
    (exact, ((exact - 1e-9).ceil() as i64).max(1))
}

pub fn result(pct: f64, pass: f64, part: f64) -> &'static str {
    if pct >= pass {
        "pass"
    } else if pct >= part {
        "part"
    } else {
        "fail"
    }
}

/// None for a risk that is not reviewed again.
pub fn next_review(from: NaiveDate, months: i64) -> Option<NaiveDate> {
    (months > 0).then(|| clock::plus_months(from, months as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        clock::date(s).unwrap()
    }

    #[test]
    fn levels() {
        assert_eq!([1, 4, 5, 9, 10, 16, 20, 25].map(level), [1, 1, 2, 2, 3, 3, 4, 4]);
        assert_eq!(cell(Some(4), Some(5)), json!({ "likelihood": 4, "severity": 5, "score": 20, "level": 4 }));
        assert_eq!(cell(None, Some(5))["level"], 0);
    }

    #[test]
    fn controls_lower_the_likelihood() {
        let (strong, some) = (effect("high", "good", "high"), effect("mid", "watch", "mid"));
        assert_eq!((strong, some), (0.8, 0.1875));
        assert_eq!(left(4, &[strong, some]).1, 1);
        let (exact, whole) = left(4, &[0.0, some]);
        assert_eq!((exact, whole), (3.25, 4));
        assert_eq!(left(4, &[0.5]).1, 2);
        assert_eq!((left(4, &[]).1, left(1, &[0.8, 0.8]).1), (4, 1));
        assert_eq!((effect("high", "failed", "high"), effect("high", "unknown", "high")), (0.0, 0.0));
    }

    #[test]
    fn a_check_holds_until_its_last_day() {
        let on = d("2026-12-01");
        assert_eq!(health(Some(("pass", on)), 30, d("2026-12-31")), "good");
        assert_eq!(health(Some(("pass", on)), 30, d("2027-01-01")), "watch");
        assert_eq!(health(Some(("pass", on)), 0, d("2036-01-01")), "good");
        assert_eq!(health(Some(("fail", on)), 30, d("2027-01-01")), "failed");
        assert_eq!(health(Some(("part", on)), 30, on), "watch");
        assert_eq!(health(None, 30, on), "unknown");
    }

    #[test]
    fn a_checklist_score_becomes_a_result() {
        assert_eq!([92.3, 90.0, 89.99, 70.0, 69.99].map(|p| result(p, 90.0, 70.0)), ["pass", "pass", "part", "part", "fail"]);
    }

    #[test]
    fn reviews_end_on_the_last_day_of_a_short_month() {
        assert_eq!(next_review(d("2027-01-31"), 1), Some(d("2027-02-28")));
        assert_eq!(next_review(d("2028-02-29"), 12), Some(d("2029-02-28")));
        assert_eq!(next_review(d("2027-01-31"), 0), None);
    }
}
