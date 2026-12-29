use chrono::{Datelike, Duration, Local, Months, NaiveDate};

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

pub fn first_of(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}

pub fn last_of(d: NaiveDate) -> NaiveDate {
    months(first_of(d), 1) - Duration::days(1)
}

/// The same day of another month, or that month's last day.
pub fn months(d: NaiveDate, by: i32) -> NaiveDate {
    let n = Months::new(by.unsigned_abs());
    if by < 0 { d.checked_sub_months(n) } else { d.checked_add_months(n) }.unwrap_or(d)
}

/// The day the money is due.
pub fn due(sold: NaiveDate, term_kind: &str, term_days: i64) -> NaiveDate {
    if term_kind == "next_month_end" { last_of(months(first_of(sold), 1)) } else { sold + Duration::days(term_days) }
}

/// The day in short, the way the language writes it: `12/29`, `29/12`.
pub fn short(d: NaiveDate, lang: &str) -> String {
    match lang {
        "es" | "fr" | "pt-BR" => format!("{:02}/{:02}", d.day(), d.month()),
        _ => format!("{}/{}", d.month(), d.day()),
    }
}
