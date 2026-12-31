//! Days. Everything is kept as YYYY-MM-DD.
use chrono::{Datelike, Days, NaiveDate};

pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}
pub fn parse(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok().filter(|d| (1900..=2200).contains(&d.year()))
}
pub fn write(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}
/// A kept day as people write it.
pub fn said(day: &str, lang: &str) -> String {
    let Some(d) = parse(day) else { return day.to_string() };
    match lang {
        "ko" => format!("{}년 {}월 {}일", d.year(), d.month(), d.day()),
        "ja" | "zh-Hans" => format!("{}年{}月{}日", d.year(), d.month(), d.day()),
        _ => write(d),
    }
}
pub fn ymd(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap_or(NaiveDate::MIN)
}
pub fn in_year(d: NaiveDate, year: i32) -> bool {
    d.year() == year
}
/// The last day of the year a report is about: who works there then is counted.
pub fn base(year: i32) -> NaiveDate {
    ymd(year, 12, 31)
}
pub fn due(year: i32) -> NaiveDate {
    ymd(year + 1, 4, 30)
}
/// From January to the end of April the report of last year is due.
pub fn suggested_year(today: NaiveDate) -> i32 {
    if today.month() <= 4 { today.year() - 1 } else { today.year() }
}
/// Changes of the articles are reported within 14 days.
pub fn articles_due(changed: NaiveDate) -> NaiveDate {
    changed.checked_add_days(Days::new(14)).unwrap_or(changed)
}
/// Insurance ends on the day after the last day of work.
pub fn day_after(last: NaiveDate) -> NaiveDate {
    last.checked_add_days(Days::new(1)).unwrap_or(last)
}
/// The part of a period that lies in the year.
pub fn overlap(from: NaiveDate, to: NaiveDate, year: i32) -> Option<(NaiveDate, NaiveDate)> {
    let (a, b) = (from.max(ymd(year, 1, 1)), to.min(base(year)));
    (a <= b).then_some((a, b))
}
/// How many months of the year a period touches.
pub fn months(from: NaiveDate, to: NaiveDate, year: i32) -> i64 {
    overlap(from, to, year).map_or(0, |(a, b)| i64::from(b.month() - a.month()) + 1)
}
