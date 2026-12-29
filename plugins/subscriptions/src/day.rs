use chrono::{Datelike, Duration, Local, NaiveDate};

/// This computer's date. `SUBSCRIPTIONS_TODAY` replaces it in checks.
pub fn today() -> NaiveDate {
    std::env::var("SUBSCRIPTIONS_TODAY").ok().and_then(|d| read(&d)).unwrap_or_else(|| Local::now().date_naive())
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

pub fn month_of(d: NaiveDate) -> String {
    d.format("%Y-%m").to_string()
}

/// The first and the last day of `YYYY-MM`.
pub fn month(s: &str) -> Option<(NaiveDate, NaiveDate)> {
    let first = (s.len() == 7).then(|| read(&format!("{s}-01"))).flatten()?;
    Some((first, last_of(first)))
}

pub fn last_of(d: NaiveDate) -> NaiveDate {
    let first = d.with_day(1).unwrap_or(d);
    first.checked_add_months(chrono::Months::new(1)).unwrap_or(first) - Duration::days(1)
}

/// The latest `month/day` that is not after today.
pub fn nearest(today: NaiveDate, month: u32, day: u32) -> Option<NaiveDate> {
    (0..5).filter_map(|back| NaiveDate::from_ymd_opt(today.year() - back, month, day)).find(|d| *d <= today)
}

/// The first `month/day` that is not before today.
pub fn coming(today: NaiveDate, month: u32, day: u32) -> Option<NaiveDate> {
    (0..5).filter_map(|on| NaiveDate::from_ymd_opt(today.year() + on, month, day)).find(|d| *d >= today)
}

pub fn read_time(s: &str) -> Option<String> {
    let (h, m) = s.split_once(':')?;
    let part = |x: &str, len: std::ops::RangeInclusive<usize>, top: u32| {
        (len.contains(&x.len()) && x.bytes().all(|b| b.is_ascii_digit())).then(|| x.parse::<u32>().ok()).flatten().filter(|n| *n < top)
    };
    Some(format!("{:02}:{:02}", part(h, 1..=2, 24)?, part(m, 2..=2, 60)?))
}
