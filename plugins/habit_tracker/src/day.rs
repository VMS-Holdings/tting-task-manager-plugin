//! Days and the moment one call works with. A day is a day of the computer's time zone and changes at midnight.
use crate::text::Texts;
use chrono::{DateTime, Datelike, Days, Local, NaiveDate, NaiveDateTime, TimeZone, Timelike};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// The moment, the language and the settings that one call works with.
#[derive(Clone)]
pub struct Ctx {
    pub now: NaiveDateTime,
    pub lang: String,
    pub texts: Texts,
    pub sunday_first: bool,
}

impl Ctx {
    pub fn today(&self) -> NaiveDate {
        self.now.date()
    }

    /// Minutes since midnight.
    pub fn minute(&self) -> i64 {
        i64::from(self.now.hour() * 60 + self.now.minute())
    }

    /// The first day of the week that `day` is in.
    pub fn week_of(&self, day: NaiveDate) -> NaiveDate {
        let n = if self.sunday_first { day.weekday().num_days_from_sunday() } else { day.weekday().num_days_from_monday() };
        shift(day, -i64::from(n))
    }

    pub fn t(&self, key: &str, vars: &[(&str, String)]) -> String {
        self.texts.t(&self.lang, key, vars)
    }
}

fn since_1970() -> std::time::Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default()
}

pub fn now_ms() -> i64 {
    since_1970().as_millis() as i64
}

pub fn local(ms: i64) -> NaiveDateTime {
    DateTime::from_timestamp_millis(ms).unwrap_or_default().with_timezone(&Local).naive_local()
}

/// The moment of a local time. The earlier one when clocks going back make it come twice.
pub fn ms(time: NaiveDateTime) -> i64 {
    Local.from_local_datetime(&time).earliest().map_or_else(|| time.and_utc().timestamp_millis(), |t| t.timestamp_millis())
}

/// Unlike any name before, in this process or another.
pub fn batch() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!("{:x}-{:x}-{}", since_1970().as_millis(), std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed) + 1)
}

pub fn shift(day: NaiveDate, days: i64) -> NaiveDate {
    let by = Days::new(days.unsigned_abs());
    if days < 0 { day.checked_sub_days(by) } else { day.checked_add_days(by) }.unwrap_or(day)
}

/// `YYYY-MM-DD`.
pub fn read(text: &str) -> Option<NaiveDate> {
    let day = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?;
    (text.len() == 10 && (1970..=2999).contains(&day.year())).then_some(day)
}

pub fn write(day: NaiveDate) -> String {
    day.format("%Y-%m-%d").to_string()
}

/// 0 is Monday.
pub fn weekday(day: NaiveDate) -> u8 {
    day.weekday().num_days_from_monday() as u8
}
