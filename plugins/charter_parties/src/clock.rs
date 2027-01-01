//! Days and minutes. A moment is a number of minutes since 1970 in GMT; a laycan is the same number read on the wall clock of its port.
use chrono::{DateTime, Datelike, Local, Months, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike, Utc};
use chrono_tz::Tz;
use plugin_kit::serde_json::Value;

pub const DAY: i64 = 1440;

// ---------- now: the only place that reads the clock of the computer ----------
#[cfg(not(test))]
pub fn now() -> i64 {
    plugin_kit::now_ms().div_euclid(60_000)
}

/// A moment on the wall clock of this computer.
#[cfg(not(test))]
fn here(min: i64) -> i64 {
    let at = to_naive(min);
    of(Local.from_utc_datetime(&at).naive_local())
}

#[cfg(test)]
thread_local! {
    /// What the tests take for now, and how many minutes this computer is ahead of GMT.
    pub static NOW: std::cell::Cell<(i64, i64)> = const { std::cell::Cell::new((29_978_460, 0)) };
}
#[cfg(test)]
pub fn now() -> i64 {
    NOW.get().0
}
#[cfg(test)]
fn here(min: i64) -> i64 {
    let _ = Local;
    min + NOW.get().1
}

pub fn today() -> NaiveDate {
    local_day(now())
}

/// Minutes since midnight on this computer.
pub fn minute_of_day() -> i64 {
    here(now()).rem_euclid(DAY)
}

/// The day a moment falls on where this computer is.
pub fn local_day(min: i64) -> NaiveDate {
    day_of(here(min))
}

/// Today at a port. Without its zone, the day of this computer.
pub fn today_in(zone: &str) -> NaiveDate {
    tz(zone).map_or_else(today, |z| day_of(to_wall(now(), z)))
}

// ---------- text ----------
fn to_naive(min: i64) -> NaiveDateTime {
    DateTime::<Utc>::from_timestamp(min.saturating_mul(60), 0).unwrap_or_default().naive_utc()
}

fn of(at: NaiveDateTime) -> i64 {
    at.and_utc().timestamp().div_euclid(60)
}

pub fn day_of(min: i64) -> NaiveDate {
    to_naive(min).date()
}

pub fn start_of(day: NaiveDate) -> i64 {
    of(day.and_time(NaiveTime::MIN))
}

/// `YYYY-MM-DD`, in exactly this form.
pub fn day(s: &str) -> Option<NaiveDate> {
    let b = s.as_bytes();
    let plain = b.len() == 10 && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() });
    if !plain {
        return None;
    }
    NaiveDate::from_ymd_opt(s[..4].parse().ok()?, s[5..7].parse().ok()?, s[8..].parse().ok()?)
}

/// `YYYY-MM-DD HH:MM`, in exactly this form.
pub fn stamp(s: &str) -> Option<i64> {
    let (d, t) = s.split_once(' ')?;
    let b = t.as_bytes();
    let plain = b.len() == 5 && b.iter().enumerate().all(|(i, c)| if i == 2 { *c == b':' } else { c.is_ascii_digit() });
    if !plain {
        return None;
    }
    let time = NaiveTime::from_hms_opt(t[..2].parse().ok()?, t[3..].parse().ok()?, 0)?;
    Some(of(day(d)?.and_time(time)))
}

pub fn at(v: &Value) -> Option<i64> {
    v.as_str().and_then(stamp)
}

pub fn date(v: &Value) -> Option<NaiveDate> {
    v.as_str().and_then(day)
}

pub fn show(min: i64) -> String {
    let t = to_naive(min);
    format!("{:04}-{:02}-{:02} {:02}:{:02}", t.year(), t.month(), t.day(), t.hour(), t.minute())
}

pub fn show_day(day: NaiveDate) -> String {
    format!("{:04}-{:02}-{:02}", day.year(), day.month(), day.day())
}

pub fn show_time(min: i64) -> String {
    let t = to_naive(min);
    format!("{:02}:{:02}", t.hour(), t.minute())
}

pub fn wide(min: Option<i64>) -> Value {
    min.map_or(Value::Null, |m| Value::from(show(m)))
}

pub fn year_fits(year: i32) -> bool {
    (1990..=2100).contains(&year)
}

pub fn year(min: i64) -> i32 {
    to_naive(min).year()
}

// ---------- counting ----------
/// The same day so many months later, or the last day of a month that is shorter. The time stays.
pub fn add_months(min: i64, n: u32) -> i64 {
    to_naive(min).checked_add_months(Months::new(n)).map_or(min, of)
}

pub fn plus(day: NaiveDate, n: i64) -> NaiveDate {
    chrono::Duration::try_days(n).and_then(|d| day.checked_add_signed(d)).unwrap_or(day)
}

/// The first midnight of the month after.
pub fn next_month(min: i64) -> i64 {
    let d = day_of(min);
    add_months(start_of(d.with_day(1).unwrap_or(d)), 1)
}

pub fn next_year(min: i64) -> i64 {
    let y = year(min);
    NaiveDate::from_ymd_opt(y + 1, 1, 1).map_or(min + DAY, start_of)
}

pub fn month_days(min: i64) -> i64 {
    let d = day_of(min);
    let first = start_of(d.with_day(1).unwrap_or(d));
    (add_months(first, 1) - first) / DAY
}

pub fn year_days(min: i64) -> i64 {
    NaiveDate::from_ymd_opt(year(min), 12, 31).map_or(365, |d| i64::from(d.ordinal()))
}

// ---------- zones ----------
pub fn tz(name: &str) -> Option<Tz> {
    if name.is_empty() { None } else { name.parse().ok() }
}

pub fn to_wall(min: i64, zone: Tz) -> i64 {
    of(zone.from_utc_datetime(&to_naive(min)).naive_local())
}
