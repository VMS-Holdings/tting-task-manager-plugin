//! Days, times and now. A time is minutes after midnight; both are what this computer's clock shows.
use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, TimeZone, Timelike};
use serde_json::{Value, json};

pub const LAST_MINUTE: i64 = 23 * 60 + 59;

/// Read once for each call, so one answer never mixes two moments.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub day: NaiveDate,
    /// Seconds after midnight.
    pub secs: i64,
    /// Milliseconds since 1970, for what is kept.
    pub ms: i64,
}

impl Now {
    pub fn read() -> Self {
        let t = Local::now();
        Now { day: t.date_naive(), secs: t.num_seconds_from_midnight() as i64, ms: t.timestamp_millis() }
    }

    #[cfg(test)]
    pub fn at(t: NaiveDateTime) -> Self {
        let ms = Local.from_local_datetime(&t).earliest().unwrap().timestamp_millis();
        Now { day: t.date(), secs: t.num_seconds_from_midnight() as i64, ms }
    }

    /// Whether this minute of this day has come.
    pub fn reached(&self, day: NaiveDate, min: i64) -> bool {
        (day, min * 60) <= (self.day, self.secs)
    }

    pub fn past(&self, day: NaiveDate, min: i64) -> bool {
        (day, min * 60) < (self.day, self.secs)
    }
}

pub fn day_of(ms: i64) -> Option<NaiveDate> {
    Local.timestamp_millis_opt(ms).earliest().map(|t: chrono::DateTime<Local>| t.naive_local()).map(|t: NaiveDateTime| t.date())
}

pub fn date(y: i64, m: i64, d: i64) -> Option<NaiveDate> {
    let day = NaiveDate::from_ymd_opt(y.try_into().ok()?, m.try_into().ok()?, d.try_into().ok()?)?;
    (2000..=2099).contains(&day.year()).then_some(day)
}

/// `YYYY-MM-DD` from 2000 to 2099.
pub fn read(s: &str) -> Option<NaiveDate> {
    let mut parts = s.trim().split('-').map(|p| p.parse().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    if parts.next().is_some() { None } else { date(y, m, d) }
}

pub fn write(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

/// 1 for Monday to 7 for Sunday.
pub fn weekday(d: NaiveDate) -> i64 {
    d.weekday().number_from_monday() as i64
}

pub fn monday(d: NaiveDate) -> NaiveDate {
    d - Duration::days(weekday(d) - 1)
}

pub fn plus(d: NaiveDate, days: i64) -> NaiveDate {
    d + Duration::days(days)
}

/// `HH:MM` from 00:00 to 23:59.
pub fn read_time(s: &str) -> Option<i64> {
    let (h, m) = s.trim().split_once(':')?;
    let n = |x: &str| (1..=2).contains(&x.len()).then(|| x.parse::<u8>().ok()).flatten().map(i64::from);
    let (h, m) = (n(h)?, n(m)?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

pub fn write_time(min: i64) -> String {
    format!("{:02}:{:02}", min / 60, min % 60)
}

pub fn json_time(min: Option<i64>) -> Value {
    json!(min.map(write_time))
}

pub fn json_day(d: Option<NaiveDate>) -> Value {
    json!(d.map(write))
}
