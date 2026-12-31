//! Days in the time of this computer, written `YYYY-MM-DD`.
use chrono::{Datelike, Days, Local, Months, NaiveDate};
use plugin_kit::rpc::{Out, user};

#[cfg(test)]
thread_local! { static TODAY: std::cell::Cell<Option<NaiveDate>> = const { std::cell::Cell::new(None) }; }

/// Sets what `today` answers on this thread.
#[cfg(test)]
pub fn pretend(day: &str) {
    TODAY.set(Some(parse(day).unwrap()));
}

pub fn today() -> NaiveDate {
    #[cfg(test)]
    if let Some(day) = TODAY.get() {
        return day;
    }
    Local::now().date_naive()
}

pub fn text(day: NaiveDate) -> String {
    day.format("%Y-%m-%d").to_string()
}

pub fn parse(text: &str) -> Option<NaiveDate> {
    let day = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?;
    (text.len() == 10 && (1900..=9999).contains(&day.year())).then_some(day)
}

/// A day that has to be there.
pub fn need(text: &str) -> Out<NaiveDate> {
    parse(text).ok_or_else(|| user("error.day"))
}

/// '' stays ''.
pub fn or_none(text: &str) -> Out<String> {
    if text.is_empty() { Ok(String::new()) } else { need(text).map(self::text) }
}

pub fn plus(day: NaiveDate, days: i64) -> NaiveDate {
    let n = Days::new(days.unsigned_abs());
    (if days < 0 { day.checked_sub_days(n) } else { day.checked_add_days(n) }).unwrap_or(day)
}

pub fn first_of(day: NaiveDate) -> NaiveDate {
    day.with_day(1).unwrap_or(day)
}

/// The first day of the month `n` months later or, below 0, earlier.
pub fn month(day: NaiveDate, n: i32) -> NaiveDate {
    let (first, m) = (first_of(day), Months::new(n.unsigned_abs()));
    (if n < 0 { first.checked_sub_months(m) } else { first.checked_add_months(m) }).unwrap_or(first)
}

pub fn last_of(day: NaiveDate) -> NaiveDate {
    plus(month(day, 1), -1)
}

/// When a bill of `day` is due.
pub fn due(day: NaiveDate, terms: &str) -> NaiveDate {
    let (kind, n) = terms.split_once(':').map_or((terms, 0), |(k, n)| (k, n.parse::<i64>().unwrap_or(0)));
    match kind {
        "days" => plus(day, n),
        "month_end" => last_of(day),
        "next_month_end" => last_of(month(day, 1)),
        "next_month_day" => month(day, 1).with_day(n.clamp(1, 31) as u32).unwrap_or_else(|| last_of(month(day, 1))),
        _ => day,
    }
}

pub fn good_terms(terms: &str) -> bool {
    let within = |n: &str, most: u32| n.parse::<u32>().is_ok_and(|n| (1..=most).contains(&n));
    match terms.split_once(':') {
        None => ["", "now", "month_end", "next_month_end"].contains(&terms),
        Some(("days", n)) => within(n, 365),
        Some(("next_month_day", n)) => within(n, 31),
        _ => false,
    }
}

pub const BASES: [&str; 8] = ["d7", "d30", "m3", "m12", "ly", "ly_next", "ly_next2", "ly_quarter"];

/// The days whose use tells the need, and how many months they stand for (a fraction).
pub fn basis(name: &str, today: NaiveDate) -> Option<(NaiveDate, NaiveDate, (i64, i64))> {
    let back = |n: u32| plus(today.checked_sub_months(Months::new(n)).unwrap_or(today), 1);
    let last_year = |from: i32, n: i32| (month(today, from - 12), plus(month(today, from - 12 + n), -1), (i64::from(n), 1));
    Some(match name {
        "d7" => (plus(today, -6), today, (112, 487)),
        "d30" => (plus(today, -29), today, (1, 1)),
        "m3" => (back(3), today, (3, 1)),
        "m12" => (back(12), today, (12, 1)),
        "ly" => last_year(0, 1),
        "ly_next" => last_year(1, 1),
        "ly_next2" => last_year(2, 1),
        "ly_quarter" => last_year(0, 3),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> NaiveDate {
        parse(text).unwrap()
    }

    #[test]
    fn bills_are_due_by_their_terms() {
        let due = |day: &str, terms: &str| text(super::due(d(day), terms));
        assert_eq!(due("2026-12-31", ""), "2026-12-31");
        assert_eq!(due("2026-12-31", "days:30"), "2027-01-30");
        assert_eq!(due("2026-12-31", "next_month_end"), "2027-01-31");
        assert_eq!(due("2027-01-31", "next_month_end"), "2027-02-28");
        assert_eq!(due("2028-01-31", "next_month_end"), "2028-02-29");
        assert_eq!(due("2026-12-05", "month_end"), "2026-12-31");
        assert_eq!(due("2027-01-05", "next_month_day:31"), "2027-02-28");
        assert_eq!(due("2027-01-05", "next_month_day:10"), "2027-02-10");
        assert!(good_terms("days:30") && good_terms("") && !good_terms("days:0") && !good_terms("next_month_day:32") && !good_terms("soon"));
    }

    #[test]
    fn a_basis_counts_today_and_goes_back() {
        let of = |name: &str, day: &str| basis(name, d(day)).map(|(a, b, _)| (text(a), text(b))).unwrap();
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(of("d30", "2026-12-31"), pair("2026-12-02", "2026-12-31"));
        assert_eq!(of("d7", "2026-12-31"), pair("2026-12-25", "2026-12-31"));
        assert_eq!(of("m3", "2026-05-31"), pair("2026-03-01", "2026-05-31"));
        assert_eq!(of("m12", "2026-12-31"), pair("2026-01-01", "2026-12-31"));
        assert_eq!(of("ly", "2028-02-29"), pair("2027-02-01", "2027-02-28"));
        assert_eq!(of("ly_next", "2026-12-31"), pair("2026-01-01", "2026-01-31"));
        assert_eq!(of("ly_quarter", "2026-12-31"), pair("2025-12-01", "2026-02-28"));
    }

    #[test]
    fn only_days_there_are() {
        assert!(parse("2026-02-29").is_none() && parse("2026-2-1").is_none() && parse("").is_none());
        assert_eq!(or_none("").unwrap(), "");
        assert_eq!(or_none("x").unwrap_err().1, "error.day");
    }
}
