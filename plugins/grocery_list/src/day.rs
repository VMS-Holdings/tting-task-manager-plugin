//! The one clock of the plugin. Dates are the local calendar's, times are milliseconds.
use chrono::{Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};
use std::time::Duration;

pub const HOUR: i64 = 3_600_000;

#[derive(Debug, Clone, Copy)]
pub struct Now {
    pub ms: i64,
    pub today: NaiveDate,
}

impl Now {
    pub fn at(t: NaiveDateTime) -> Self {
        Now { ms: ms_of(t), today: t.date() }
    }

    /// `GROCERY_LIST_NOW` is when the plugin started, so two things done in a row still have an order.
    pub fn read(running: Duration) -> Self {
        let set = std::env::var("GROCERY_LIST_NOW").ok().and_then(|s| read_time(&s));
        let moved = set.and_then(|t| t.checked_add_signed(chrono::Duration::from_std(running).ok()?));
        moved.map_or_else(
            || {
                let now = Local::now();
                Now { ms: now.timestamp_millis(), today: now.date_naive() }
            },
            Now::at,
        )
    }
}

pub fn read_time(s: &str) -> Option<NaiveDateTime> {
    ["%Y-%m-%dT%H:%M", "%Y-%m-%dT%H:%M:%S"].iter().find_map(|f| NaiveDateTime::parse_from_str(s.trim(), f).ok())
}

pub fn ms_of(t: NaiveDateTime) -> i64 {
    Local.from_local_datetime(&t).earliest().map_or_else(|| t.and_utc().timestamp_millis(), |d| d.timestamp_millis())
}

pub fn noon(d: NaiveDate) -> i64 {
    ms_of(d.and_time(NaiveTime::from_hms_opt(12, 0, 0).unwrap_or_default()))
}

pub fn read(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

pub fn write(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn plus(d: NaiveDate, days: i64) -> NaiveDate {
    chrono::Duration::try_days(days).and_then(|n| d.checked_add_signed(n)).unwrap_or(d)
}
