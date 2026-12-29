//! Days and times of this computer: days are `YYYY-MM-DD`, times `HH:MM`, moments `YYYY-MM-DDTHH:MM:SS.mmm`.
use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, NaiveTime};
use std::sync::atomic::{AtomicU64, Ordering};

pub fn now() -> NaiveDateTime {
    Local::now().naive_local()
}

/// Unlike any batch before, in this process or another.
pub fn batch() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!("{:x}-{:x}-{}", chrono::Utc::now().timestamp_millis(), std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed) + 1)
}

/// `YYYY-MM-DDTHH:MM`, with or without seconds.
pub fn read_moment(s: &str) -> Option<NaiveDateTime> {
    ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M"].iter().find_map(|f| NaiveDateTime::parse_from_str(s, f).ok())
}

pub fn write_moment(m: NaiveDateTime) -> String {
    m.format("%Y-%m-%dT%H:%M:%S%.3f").to_string()
}

/// `YYYY-MM-DD` only, in the years an application can be in.
pub fn read(s: &str) -> Option<NaiveDate> {
    let d = NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()?;
    (s.len() == 10 && (2000..2100).contains(&d.year())).then_some(d)
}

pub fn write(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn read_time(s: &str) -> Option<NaiveTime> {
    (s.len() == 5).then(|| NaiveTime::parse_from_str(s, "%H:%M").ok()).flatten()
}
