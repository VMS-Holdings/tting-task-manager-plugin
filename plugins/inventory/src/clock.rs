//! Days and times of this computer.
use chrono::{Days, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, TimeZone};

pub const DAY: i64 = 86_400_000;

pub fn now() -> i64 {
    Local::now().timestamp_millis()
}

pub fn local(ms: i64) -> NaiveDateTime {
    Local.timestamp_millis_opt(ms).single().map(|d| d.naive_local()).unwrap_or_default()
}

/// The moment a local time stands for. A time skipped by summer time is the one an hour later.
pub fn moment(at: NaiveDateTime) -> i64 {
    let find = |t: NaiveDateTime| Local.from_local_datetime(&t).earliest();
    find(at).or_else(|| find(at + TimeDelta::hours(1))).map_or(0, |d| d.timestamp_millis())
}

pub fn day(ms: i64) -> NaiveDate {
    local(ms).date()
}

pub fn start(day: NaiveDate) -> i64 {
    moment(day.and_time(NaiveTime::MIN))
}

pub fn at(day: NaiveDate, hour: u32, minute: u32) -> i64 {
    moment(day.and_time(NaiveTime::from_hms_opt(hour, minute, 0).unwrap_or_default()))
}

pub fn before(day: NaiveDate, days: u64) -> NaiveDate {
    day.checked_sub_days(Days::new(days)).unwrap_or(day)
}

/// `2026-12-30 14:05`
pub fn stamp(ms: i64) -> String {
    local(ms).format("%Y-%m-%d %H:%M").to_string()
}

pub fn compact(ms: i64) -> String {
    local(ms).format("%Y%m%d").to_string()
}

/// `2026-12-31`, `2026/12/31`, `2026.12.31` as a day that exists.
pub fn written(text: &str) -> Option<NaiveDate> {
    let parts: Vec<&str> = text.trim().trim_end_matches('.').split(['-', '/', '.']).map(str::trim).collect();
    let [y, m, d] = parts[..] else { return None };
    if y.len() != 4 || !parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    NaiveDate::from_ymd_opt(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)
}
