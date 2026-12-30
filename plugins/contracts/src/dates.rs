//! Counting days, months and terms. Days are kept as `YYYY-MM-DD`; there is no time of day in them.
use chrono::{Datelike, Days, Local, LocalResult, Months, NaiveDate, NaiveTime, TimeZone};

pub fn parse(s: &str) -> Option<NaiveDate> {
    let d = NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()?;
    (1900..=2200).contains(&d.year()).then_some(d)
}

pub fn iso(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

/// The same day `n` months on, or the last day of a month that has no such day.
pub fn add_months(d: NaiveDate, n: i32) -> Option<NaiveDate> {
    let by = Months::new(n.unsigned_abs());
    if n < 0 { d.checked_sub_months(by) } else { d.checked_add_months(by) }
}

pub fn add_days(d: NaiveDate, n: i64) -> Option<NaiveDate> {
    let by = Days::new(n.unsigned_abs());
    if n < 0 { d.checked_sub_days(by) } else { d.checked_add_days(by) }
}

/// Days from `from` to `to`: 0 on the day itself, less than 0 when it has passed.
pub fn left(from: NaiveDate, to: NaiveDate) -> i64 {
    (to - from).num_days()
}

/// The last day to give notice: `n` months (`m`) or days (`d`) before the end.
pub fn notice(ends: NaiveDate, n: i64, unit: &str) -> Option<NaiveDate> {
    match unit {
        "m" if (1..=36).contains(&n) => add_months(ends, -(n as i32)),
        "d" if (1..=365).contains(&n) => add_days(ends, -n),
        _ => None,
    }
}

/// The end after one more term as long as the last one.
pub fn next_end(starts: NaiveDate, ends: NaiveDate) -> Option<NaiveDate> {
    if ends < starts {
        return None;
    }
    let after = add_days(ends, 1)?;
    let meets = |day: NaiveDate| (1..=600).find(|k| add_months(starts, *k) == Some(day));
    if let Some(k) = meets(after) {
        return add_days(add_months(starts, 2 * k)?, -1);
    }
    if let Some(k) = meets(ends) {
        return add_months(starts, 2 * k);
    }
    add_days(ends, left(starts, ends) + 1)
}

pub fn month_ends(year: i32, month: u32) -> Option<(NaiveDate, NaiveDate)> {
    let first = NaiveDate::from_ymd_opt(year, month, 1)?;
    Some((first, add_days(add_months(first, 1)?, -1)?))
}

/// A moment on this computer's clock. A time the clock jumps over becomes the next one there is, a time that comes twice the first.
pub fn moment(day: NaiveDate, hm: &str) -> Option<i64> {
    let time = NaiveTime::parse_from_str(hm, "%H:%M").ok()?;
    let at = day.and_time(time);
    (0..=180).find_map(|m| match Local.from_local_datetime(&(at + chrono::Duration::minutes(m))) {
        LocalResult::Single(t) | LocalResult::Ambiguous(t, _) => Some(t.timestamp_millis()),
        LocalResult::None => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        parse(s).unwrap()
    }

    #[test]
    fn counts_days_left() {
        let today = d("2026-12-30");
        assert_eq!(["2027-01-06", "2026-12-30", "2026-12-28"].map(|s| left(today, d(s))), [7, 0, -2]);
        assert_eq!([parse(""), parse("2026-02-30"), parse("12026-01-01")], [None, None, None]);
    }

    #[test]
    fn finds_the_last_day_for_notice() {
        for (ends, n, unit, want) in [
            ("2026-12-10", 3, "m", "2026-09-10"),
            ("2026-01-05", 3, "m", "2025-10-05"),
            ("2027-05-31", 3, "m", "2027-02-28"),
            ("2028-03-31", 1, "m", "2028-02-29"),
            ("2027-03-01", 30, "d", "2027-01-30"),
        ] {
            assert_eq!(notice(d(ends), n, unit).map(iso).as_deref(), Some(want), "{ends} {n}{unit}");
        }
        assert_eq!([notice(d("2027-01-01"), 0, "m"), notice(d("2027-01-01"), 37, "m"), notice(d("2027-01-01"), 366, "d")], [None; 3]);
    }

    #[test]
    fn renews_for_one_more_term() {
        for (starts, ends, want) in [
            ("2026-01-01", "2026-12-31", "2027-12-31"),
            ("2025-10-10", "2026-10-10", "2027-10-10"),
            ("2024-02-29", "2025-02-28", "2026-02-28"),
            ("2027-03-01", "2028-02-29", "2029-02-28"),
            ("2026-02-01", "2026-02-28", "2026-03-31"),
            ("2026-01-31", "2026-02-28", "2026-03-31"),
            ("2026-03-10", "2026-04-23", "2026-06-07"),
            ("2027-01-01", "2027-12-31", "2028-12-31"),
        ] {
            assert_eq!(next_end(d(starts), d(ends)).map(iso).as_deref(), Some(want), "{starts} {ends}");
        }
        assert_eq!(next_end(d("2026-02-01"), d("2026-01-01")), None);
    }

    #[test]
    fn knows_the_days_of_a_month() {
        assert_eq!(month_ends(2028, 2).map(|(a, b)| (iso(a), iso(b))), Some(("2028-02-01".into(), "2028-02-29".into())));
        assert!(moment(d("2027-01-01"), "09:00").is_some() && moment(d("2027-01-01"), "25:00").is_none());
    }
}
