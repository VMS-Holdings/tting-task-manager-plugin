//! Days as `YYYY-MM-DD` and months as `YYYY-MM`, of this computer. Both compare as text.
use chrono::{Datelike, Duration, Local, NaiveDate};
use std::sync::atomic::{AtomicU64, Ordering};

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Unlike any before, in this process or another.
pub fn batch() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!("{:x}-{:x}-{}", now_ms(), std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed) + 1)
}

/// `YYYY-MM-DD` only, from 1950 to 2099.
pub fn read(s: &str) -> Option<NaiveDate> {
    let d = NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()?;
    (s.len() == 10 && (1950..2100).contains(&d.year())).then_some(d)
}

pub fn write(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

/// The first day of `YYYY-MM`.
pub fn first(month: &str) -> Option<NaiveDate> {
    read(&format!("{month}-01"))
}

pub fn month_of(d: NaiveDate) -> String {
    d.format("%Y-%m").to_string()
}

pub fn plus(d: NaiveDate, days: i64) -> NaiveDate {
    Duration::try_days(days).and_then(|n| d.checked_add_signed(n)).unwrap_or(d)
}

/// The month `n` months on. What is not a month stays as it is.
pub fn shift(month: &str, n: i64) -> String {
    let Some(d) = first(month) else { return month.into() };
    let at = i64::from(d.year()) * 12 + i64::from(d.month0()) + n;
    format!("{:04}-{:02}", at.div_euclid(12), at.rem_euclid(12) + 1)
}

pub fn last(month: &str) -> Option<NaiveDate> {
    Some(plus(first(&shift(month, 1))?, -1))
}

/// Days employed in the month, and the days of the month.
pub fn employed(month: &str, joined: &str, left: Option<&str>) -> (i64, i64) {
    let (Some(from), Some(to)) = (first(month), last(month)) else { return (0, 1) };
    let start = read(joined).map_or(from, |d| d.max(from));
    let end = left.and_then(read).map_or(to, |d| d.min(to));
    (((end - start).num_days() + 1).max(0), (to - from).num_days() + 1)
}
