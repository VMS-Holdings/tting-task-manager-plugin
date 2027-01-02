//! Days without a time, and the sums the rules are made of.
use chrono::{Datelike, Months, NaiveDate};

pub type Day = NaiveDate;

/// `YYYY-MM-DD` only. The years are bounded so that adding months never runs out of the calendar.
pub fn read(text: &str) -> Option<Day> {
    let day = Day::parse_from_str(text, "%Y-%m-%d").ok()?;
    (text.len() == 10 && (1900..=2200).contains(&day.year())).then_some(day)
}

pub fn write(day: Day) -> String {
    day.format("%Y-%m-%d").to_string()
}

/// Moves by months. A day that is not there becomes the last of its month.
pub fn add(day: Day, months: i32) -> Day {
    let by = Months::new(months.unsigned_abs());
    let moved = if months < 0 {
        day.checked_sub_months(by)
    } else {
        day.checked_add_months(by)
    };
    moved.unwrap_or(day)
}

pub fn left(today: Day, due: Day) -> i64 {
    (due - today).num_days()
}

/// The start of the five years a certificate belongs to. A renewal issued a little early still counts from the old anniversary.
pub fn cycle(issued: Option<Day>, expires: Day, months: Option<i32>) -> Day {
    match issued {
        Some(i) if is_full_term(i, expires) => add(expires, -60),
        Some(i) => i,
        None => add(expires, -months.unwrap_or(60)),
    }
}

pub fn is_full_term(issued: Day, expires: Day) -> bool {
    add(issued, 57) <= expires && expires <= add(issued, 64)
}

/// The yearly days before the end, the first one first. The end itself is not one of them.
pub fn anniversaries(cycle: Day, expires: Day) -> Vec<Day> {
    let after = add(cycle, 3);
    let mut days: Vec<Day> = (1..)
        .map(|n| add(expires, -12 * n))
        .take_while(|d| *d > after)
        .collect();
    days.reverse();
    days
}

/// The end of the certificate that follows. None when the sum would end it before it began.
pub fn renewed(expires: Day, done: Day, months: i32) -> Option<Day> {
    let from = if done >= add(expires, -3) {
        expires
    } else {
        done
    };
    Some(add(from, months)).filter(|d| *d > done)
}

/// Twice in five years and never more than 36 months apart. `ends` is the certificate's end and the day it was extended to.
pub fn bottom(last: Day, ends: Option<(Day, Option<Day>)>) -> Day {
    let third = add(last, 36);
    match ends {
        Some((expires, extended)) if last < add(expires, -15) => {
            third.min(extended.unwrap_or(expires))
        }
        _ => third,
    }
}
