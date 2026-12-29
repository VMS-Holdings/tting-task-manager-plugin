use chrono::{Local, NaiveDate};

pub const YEAR: i32 = 2026;

/// This computer's date, or `TAX_REFUND_TODAY` when it is set for a trial of another day.
pub fn today() -> NaiveDate {
    std::env::var("TAX_REFUND_TODAY").ok().and_then(|d| read(&d)).unwrap_or_else(|| Local::now().date_naive())
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub fn read(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok().filter(|_| s.len() == 10)
}

/// What the calendar allows now: `year` while money can still be spent for 2026, then `wait`, `jan`, `may`, `late`.
pub fn phase(today: NaiveDate) -> &'static str {
    let on = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap_or(NaiveDate::MAX);
    match today {
        d if d < on(2027, 1, 1) => "year",
        d if d < on(2027, 1, 15) => "wait",
        d if d < on(2027, 3, 1) => "jan",
        d if d < on(2027, 6, 1) => "may",
        _ => "late",
    }
}

pub fn days_left(today: NaiveDate) -> i64 {
    NaiveDate::from_ymd_opt(YEAR, 12, 31).map_or(0, |end| (end - today).num_days().max(0))
}
