use chrono::{Datelike, Duration, Local, NaiveDate};

/// This computer's date.
pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// `YYYY-MM-DD` only, in the years a person writes about.
pub fn read(s: &str) -> Option<NaiveDate> {
    let d = NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()?;
    (s.len() == 10 && (2000..2100).contains(&d.year())).then_some(d)
}

pub fn write(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn ago(today: NaiveDate, days: i64) -> NaiveDate {
    today - Duration::days(days)
}

/// The first `month/day` that is not before today.
pub fn coming(today: NaiveDate, month: u32, day: u32) -> Option<NaiveDate> {
    (0..5).filter_map(|on| NaiveDate::from_ymd_opt(today.year() + on, month, day)).find(|d| *d >= today)
}
