//! Moments (milliseconds) and days, in this computer's own time zone.
use chrono::{Datelike, Days, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};

pub const HOUR: i64 = 3_600_000;
/// Days that are planned ahead, today included.
pub const AHEAD: u64 = 7;

fn local(ms: i64) -> NaiveDateTime {
    Local.timestamp_millis_opt(ms).single().map(|t| t.naive_local()).unwrap_or_default()
}

pub fn day_of(ms: i64) -> NaiveDate {
    local(ms).date()
}

pub fn clock_of(ms: i64) -> NaiveTime {
    local(ms).time()
}

/// Where the clocks go forward a time can be missing: then it is an hour later.
pub fn moment(day: NaiveDate, clock: NaiveTime) -> i64 {
    let at = day.and_time(clock);
    let found = Local.from_local_datetime(&at).earliest().or_else(|| Local.from_local_datetime(&(at + Duration::hours(1))).earliest());
    found.map_or_else(|| at.and_utc().timestamp_millis(), |t| t.timestamp_millis())
}

pub fn start_of(day: NaiveDate) -> i64 {
    moment(day, NaiveTime::MIN)
}

pub fn plus(day: NaiveDate, n: i64) -> NaiveDate {
    let by = Days::new(n.unsigned_abs());
    if n < 0 { day.checked_sub_days(by) } else { day.checked_add_days(by) }.unwrap_or(day)
}

/// 0 is Monday.
pub fn weekday(day: NaiveDate) -> usize {
    day.weekday().num_days_from_monday() as usize
}

pub fn month_end(day: NaiveDate) -> NaiveDate {
    let next = if day.month() == 12 { (day.year() + 1, 1) } else { (day.year(), day.month() + 1) };
    NaiveDate::from_ymd_opt(next.0, next.1, 1).and_then(|d| d.pred_opt()).unwrap_or(day)
}

/// Exactly `YYYY-MM-DD`, and a day that exists.
pub fn read_day(text: &str) -> Option<NaiveDate> {
    let shaped = text.len() == 10 && text.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
    if shaped { NaiveDate::parse_from_str(text, "%Y-%m-%d").ok() } else { None }
}

/// Exactly `HH:MM`.
pub fn read_clock(text: &str) -> Option<NaiveTime> {
    let shaped = text.len() == 5 && text.bytes().enumerate().all(|(i, b)| if i == 2 { b == b':' } else { b.is_ascii_digit() });
    if shaped { NaiveTime::parse_from_str(text, "%H:%M").ok() } else { None }
}
