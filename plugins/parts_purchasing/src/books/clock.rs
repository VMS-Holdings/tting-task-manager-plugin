//! Days. No time of day is kept anywhere.
use chrono::{Days, Local, Months, NaiveDate};

#[cfg(test)]
thread_local! {
    pub static STOPPED: std::cell::Cell<Option<NaiveDate>> = const { std::cell::Cell::new(None) };
}

pub fn today() -> NaiveDate {
    #[cfg(test)]
    if let Some(day) = STOPPED.get() {
        return day;
    }
    Local::now().date_naive()
}

/// Only `YYYY-MM-DD`, and only a day there is.
pub fn day(text: &str) -> Option<NaiveDate> {
    let day = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?;
    (text.len() == 10 && ("1900".."2200").contains(&&text[..4])).then_some(day)
}

pub fn plus(from: NaiveDate, days: i64) -> NaiveDate {
    let n = Days::new(days.unsigned_abs());
    let to = if days < 0 {
        from.checked_sub_days(n)
    } else {
        from.checked_add_days(n)
    };
    to.unwrap_or(from)
}

/// How many days `late` comes after `due`, 0 on the day itself, before it and without one.
pub fn late(due: Option<&str>, today: NaiveDate) -> i64 {
    due.and_then(day)
        .map_or(0, |d| (today - d).num_days().max(0))
}

/// The 28th for the 29th of February.
pub fn year_before(day: NaiveDate) -> NaiveDate {
    day.checked_sub_months(Months::new(12)).unwrap_or(day)
}

pub fn months_back(day: NaiveDate, n: u32) -> NaiveDate {
    day.checked_sub_months(Months::new(n)).unwrap_or(day)
}

/// How a planned day meets the ship's stay in port.
pub fn fit(due: Option<&str>, eta: Option<&str>, etd: Option<&str>) -> Option<&'static str> {
    let due = due?;
    if etd.is_some_and(|d| due > d) {
        Some("after_departure")
    } else if eta.is_some_and(|d| due < d) {
        Some("needs_storage")
    } else {
        (eta.is_some() && etd.is_some()).then_some("fits")
    }
}
