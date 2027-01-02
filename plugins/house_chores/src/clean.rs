//! The numbers of the house: how clean a task is, and how much effort a week needs.
use crate::time::{HOUR, moment, plus, weekday};
use chrono::{NaiveDate, NaiveTime};

pub const UNITS: [&str; 4] = ["day", "week", "month", "year"];

/// A month is 30.4375 days, rounded to whole days.
pub fn hours(every: i64, unit: &str) -> i64 {
    match unit {
        "week" => every * 168,
        "month" => (every as f64 * 30.4375).round() as i64 * 24,
        "year" => every * 365 * 24,
        _ => every * 24,
    }
}

/// 100 right after cleaning, 20 when it is due.
pub fn pct(gone: i64, period: i64) -> i64 {
    let left = 100.0 * (1.0 - gone as f64 / (period.max(1) as f64 * 1.25));
    left.round().clamp(0.0, 100.0) as i64
}

/// What is left of the period, 0 to 1: where the bar of the form stands.
pub fn state(gone: i64, period: i64) -> f64 {
    let left = 1.0 - gone as f64 / period.max(1) as f64;
    (left.clamp(0.0, 1.0) * 1000.0).round() / 1000.0
}

/// When a task was cleaned last if it is this clean now.
pub fn base(now: i64, state: f64, period: i64) -> i64 {
    now - ((1.0 - state) * period as f64).round() as i64
}

/// A task to do once wears down from the moment it is made to the end of its last day, over an hour at least.
pub fn once_period(made: i64, due: NaiveDate) -> i64 {
    let end = NaiveTime::from_hms_opt(23, 59, 59).unwrap_or(NaiveTime::MIN);
    (moment(due, end) - made).max(HOUR)
}

/// The day a repeated task is due. With chosen weekdays it is the closest of them, the earlier when two are as close, and
/// always after the last time.
pub fn due_day(last: NaiveDate, period_days: i64, weekdays: Option<&[usize]>) -> NaiveDate {
    let due = plus(last, period_days);
    let Some(chosen) = weekdays.filter(|w| !w.is_empty()) else { return due };
    let near = (0..7).flat_map(|k| [plus(due, -k), plus(due, k)]);
    near.into_iter().find(|d| *d > last && chosen.contains(&weekday(*d))).unwrap_or(due)
}

/// Effort of one repeated task in one week.
pub fn weekly(hours: i64, effort: i64, weekdays: Option<usize>) -> f64 {
    match weekdays {
        Some(n) if hours == 24 => (n as i64 * effort) as f64,
        _ => 168.0 * effort as f64 / hours as f64,
    }
}

/// Rounded up. What adding fractions leaves over does not make one more point.
pub fn need(weekly: impl Iterator<Item = f64>) -> i64 {
    (weekly.sum::<f64>() - 1e-9).ceil().max(0.0) as i64
}

/// The least points a day for each person, so that what comes every day finds a place.
pub fn floor(daily_effort: i64, people: usize) -> i64 {
    if people == 0 { 0 } else { (daily_effort + people as i64 - 1) / people as i64 }
}

pub fn share(part: i64, whole: i64) -> i64 {
    if whole <= 0 { 0 } else { (100.0 * part as f64 / whole as f64).round() as i64 }
}
