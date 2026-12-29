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

pub fn last_of(d: NaiveDate) -> NaiveDate {
    let first = d.with_day(1).unwrap_or(d);
    first.checked_add_months(chrono::Months::new(1)).unwrap_or(first) - Duration::days(1)
}
