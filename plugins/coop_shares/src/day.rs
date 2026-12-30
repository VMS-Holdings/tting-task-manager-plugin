//! Days are `YYYY-MM-DD` text without a time zone, so they compare as text.
use chrono::{Datelike, Days, Local, NaiveDate, TimeZone};

pub fn parse(s: &str) -> Option<NaiveDate> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' || !b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()) {
        return None;
    }
    NaiveDate::from_ymd_opt(s[..4].parse().ok()?, s[5..7].parse().ok()?, s[8..].parse().ok()?).filter(|d| d.year() >= 1900)
}

pub fn text(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn before(day: &str, days: u64) -> String {
    parse(day).and_then(|d| d.checked_sub_days(Days::new(days))).map_or_else(|| day.into(), text)
}

pub fn after(day: &str, days: u64) -> String {
    parse(day).and_then(|d| d.checked_add_days(Days::new(days))).map_or_else(|| day.into(), text)
}

/// The last `n` months up to the month of `day`, as `2026-01`. Counted by month numbers.
pub fn months(day: &str, n: i32) -> Vec<String> {
    let Some(d) = parse(day) else { return vec![] };
    let last = d.year() * 12 + d.month0() as i32;
    (last - n + 1..=last).map(|m| format!("{:04}-{:02}", m.div_euclid(12), m.rem_euclid(12) + 1)).collect()
}

/// When a day of this computer begins, in milliseconds.
pub fn begins_ms(day: &str) -> Option<i64> {
    let at = parse(day)?.and_hms_opt(0, 0, 0)?;
    Local.from_local_datetime(&at).earliest().map(|t| t.timestamp_millis()).or_else(|| Some(at.and_utc().timestamp_millis()))
}

pub fn today() -> String {
    text(Local::now().date_naive())
}
