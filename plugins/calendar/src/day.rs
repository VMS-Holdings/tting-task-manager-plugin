//! Days and times of this computer, as `YYYY-MM-DD` and `HH:MM`.
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike};
use std::sync::atomic::{AtomicU64, Ordering};

/// The days a calendar here holds.
pub const FIRST: NaiveDate = NaiveDate::from_ymd_opt(2000, 1, 1).expect("a day");
pub const LAST: NaiveDate = NaiveDate::from_ymd_opt(2099, 12, 31).expect("a day");

pub fn now() -> NaiveDateTime {
    Local::now().naive_local()
}

/// What the clock in `zone` shows at a moment given as RFC 3339.
pub fn wall(moment: &str, zone: &impl TimeZone) -> Option<NaiveDateTime> {
    Some(DateTime::parse_from_rfc3339(moment).ok()?.with_timezone(zone).naive_local())
}

/// The real clock, for telling how long something has run.
pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Unlike any batch before, in this process or another.
pub fn batch() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!("{:x}-{:x}-{}", chrono::Utc::now().timestamp_millis(), std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed) + 1)
}

/// `YYYY-MM-DDTHH:MM`
pub fn read_moment(s: &str) -> Option<NaiveDateTime> {
    let (d, t) = s.split_once('T')?;
    Some(read(d)?.and_time(NaiveTime::parse_from_str(t, "%H:%M").ok()?))
}

/// `YYYY-MM-DD` only, in the years a calendar here holds.
pub fn read(s: &str) -> Option<NaiveDate> {
    let d = NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()?;
    (s.len() == 10 && (FIRST..=LAST).contains(&d)).then_some(d)
}

pub fn write(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

/// `HH:MM` as minutes from midnight.
pub fn read_time(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    let two = |i: usize| (b[i].is_ascii_digit() && b[i + 1].is_ascii_digit()).then(|| i64::from(b[i] - b'0') * 10 + i64::from(b[i + 1] - b'0'));
    let (h, m) = (b.len() == 5 && b[2] == b':').then(|| Some((two(0)?, two(3)?))).flatten()?;
    (h < 24 && m < 60).then_some(h * 60 + m)
}

pub fn write_time(minutes: i64) -> String {
    let m = minutes.rem_euclid(1440);
    format!("{:02}:{:02}", m / 60, m % 60)
}

pub fn minutes(t: NaiveDateTime) -> i64 {
    i64::from(t.hour() * 60 + t.minute())
}

/// Monday of the week the day is in.
pub fn monday(d: NaiveDate) -> NaiveDate {
    d - Duration::days(i64::from(d.weekday().num_days_from_monday()))
}

/// 1 is Monday, 7 is Sunday.
pub fn weekday(d: NaiveDate) -> i64 {
    i64::from(d.weekday().number_from_monday())
}

pub fn weekday_name(d: NaiveDate) -> &'static str {
    ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"][d.weekday().num_days_from_monday() as usize]
}

pub fn plus(d: NaiveDate, days: i64) -> NaiveDate {
    Duration::try_days(days).and_then(|n| d.checked_add_signed(n)).unwrap_or(d)
}

pub fn days(from: NaiveDate, to: NaiveDate) -> i64 {
    (to - from).num_days()
}

/// Months from year 0, and the day in one of them if that month has it.
pub fn month_index(d: NaiveDate) -> i64 {
    i64::from(d.year()) * 12 + i64::from(d.month0())
}

pub fn in_month(index: i64, day: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(i32::try_from(index.div_euclid(12)).ok()?, index.rem_euclid(12) as u32 + 1, day)
}

/// Every month the days touch, as `YYYY-MM`.
pub fn months(from: NaiveDate, to: NaiveDate) -> Vec<String> {
    (month_index(from)..=month_index(to)).filter_map(|m| in_month(m, 1)).map(|d| d.format("%Y-%m").to_string()).collect()
}
