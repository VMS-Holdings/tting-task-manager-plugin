//! Days as `YYYY-MM-DD`, by this computer's calendar.
use chrono::{Datelike, Days, Local, Months, NaiveDate};
use plugin_kit::rpc::{Out, user};

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

pub fn parse(s: &str) -> Out<NaiveDate> {
    let day = NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| user("bad.date"))?;
    if s.len() == 10 && (1900..=9998).contains(&day.year()) { Ok(day) } else { Err(user("bad.date")) }
}

pub fn text(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

/// A day as a person writes it on a document. What is no day stays as it is.
pub fn written(day: &str, lang: &str) -> String {
    let how = match lang {
        "ko" => "%Y. %-m. %-d.",
        "ja" | "zh-Hans" => "%Y年%-m月%-d日",
        "es" | "fr" | "pt-BR" => "%d/%m/%Y",
        _ => "%b %-d, %Y",
    };
    parse(day).map_or_else(|_| day.to_string(), |d| d.format(how).to_string())
}

pub fn month_end(d: NaiveDate) -> NaiveDate {
    d.with_day(1).and_then(|d| d.checked_add_months(Months::new(1))).and_then(|d| d.pred_opt()).unwrap_or(d)
}

pub fn plus(d: NaiveDate, days: i64) -> NaiveDate {
    if days < 0 { d.checked_sub_days(Days::new(days.unsigned_abs())) } else { d.checked_add_days(Days::new(days as u64)) }.unwrap_or(d)
}

pub const TERMS: [&str; 8] = ["now", "15", "30", "45", "60", "month_end", "next_month_end", "own"];

/// The day an invoice is due. None for `own`: the person sets it.
pub fn due(date: NaiveDate, terms: &str) -> Option<NaiveDate> {
    match terms {
        "now" => Some(date),
        "month_end" => Some(month_end(date)),
        "next_month_end" => Some(month_end(plus(month_end(date), 1))),
        "own" => None,
        days => days.parse().ok().map(|n| plus(date, n)),
    }
}

/// The day of the `round`th time, counted from 0. Months and years keep the day of the start, or the last day of a shorter month.
pub fn round(start: NaiveDate, every: u32, unit: &str, round: u32) -> Option<NaiveDate> {
    let n = every.checked_mul(round)?;
    match unit {
        "day" => start.checked_add_days(Days::new(n.into())),
        "week" => start.checked_add_days(Days::new(u64::from(n) * 7)),
        "month" => start.checked_add_months(Months::new(n)),
        "year" => start.checked_add_months(Months::new(n.checked_mul(12)?)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        parse(s).unwrap()
    }

    #[test]
    fn terms_set_the_day_it_is_due() {
        let due = |date: &str, terms: &str| due(d(date), terms).map(text).unwrap_or_default();
        assert_eq!([due("2026-12-29", "15"), due("2026-12-29", "now"), due("2027-01-31", "month_end"), due("2027-01-31", "next_month_end"), due("2028-01-31", "next_month_end"), due("2026-12-05", "next_month_end"), due("2026-12-05", "own")],
            ["2027-01-13", "2026-12-29", "2027-01-31", "2027-02-28", "2028-02-29", "2027-01-31", ""]);
    }

    #[test]
    fn rounds_keep_the_day_of_the_start() {
        let at = |start: &str, unit: &str, n| text(round(d(start), 1, unit, n).unwrap());
        assert_eq!([at("2027-01-31", "month", 1), at("2027-01-31", "month", 2), at("2027-01-31", "month", 3)], ["2027-02-28", "2027-03-31", "2027-04-30"]);
        assert_eq!([at("2028-02-29", "year", 1), at("2028-02-29", "year", 4), at("2026-12-31", "week", 1)], ["2029-02-28", "2032-02-29", "2027-01-07"]);
    }

    #[test]
    fn refuses_days_that_are_none() {
        assert!(["2027-02-30", "2027-1-5", "", "0001-01-01"].iter().all(|s| parse(s).is_err()));
    }
}
