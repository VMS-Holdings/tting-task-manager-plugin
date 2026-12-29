//! Days and times of this computer, as `YYYY-MM-DD` and `HH:MM`.
use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, Timelike};
use std::sync::atomic::{AtomicU64, Ordering};

pub const DAY: i64 = 1440;

pub fn now() -> NaiveDateTime {
    Local::now().naive_local()
}

/// The real clock, for telling when something was done.
pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Unlike any batch before, in this process or another.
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
pub fn read_month(s: &str) -> Option<NaiveDate> {
    read(&format!("{s}-01"))
}

pub fn write_month(d: NaiveDate) -> String {
    d.format("%Y-%m").to_string()
}

/// The time of day of minutes from midnight. The day it falls on is left out.
pub fn write_time(minutes: i64) -> String {
    let m = minutes.rem_euclid(DAY);
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// A length of time as `8:17`.
pub fn write_length(minutes: i64) -> String {
    format!("{}{}:{:02}", if minutes < 0 { "-" } else { "" }, minutes.abs() / 60, minutes.abs() % 60)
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

pub const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

pub fn weekday_name(d: NaiveDate) -> &'static str {
    WEEKDAYS[d.weekday().num_days_from_monday() as usize]
}

pub fn plus(d: NaiveDate, days: i64) -> NaiveDate {
    Duration::try_days(days).and_then(|n| d.checked_add_signed(n)).unwrap_or(d)
}

pub fn days(from: NaiveDate, to: NaiveDate) -> i64 {
    (to - from).num_days()
}

/// Every day from one to the other, both included.
pub fn each(from: NaiveDate, to: NaiveDate) -> impl Iterator<Item = NaiveDate> {
    (0..=days(from, to)).map(move |n| plus(from, n))
}

/// Months from year 0, and the day in one of them if that month has it.
pub fn month_index(d: NaiveDate) -> i64 {
    i64::from(d.year()) * 12 + i64::from(d.month0())
}

pub fn in_month(index: i64, day: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(i32::try_from(index.div_euclid(12)).ok()?, index.rem_euclid(12) as u32 + 1, day)
}

/// The same day `n` months on, or the last day of a month that has no such day.
pub fn add_months(d: NaiveDate, n: i64) -> NaiveDate {
    let m = month_index(d) + n;
    (0..4).find_map(|back| in_month(m, d.day().checked_sub(back)?)).unwrap_or(d)
}

pub fn month_start(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}

pub fn month_end(d: NaiveDate) -> NaiveDate {
    plus(add_months(month_start(d), 1), -1)
}

/// Whole months from one day to a later one, counted as `add_months` does.
pub fn months_between(from: NaiveDate, to: NaiveDate) -> i64 {
    let n = month_index(to) - month_index(from);
    if add_months(from, n) > to { n - 1 } else { n }
}
