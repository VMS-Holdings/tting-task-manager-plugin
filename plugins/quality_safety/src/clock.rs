//! Time: moments are UTC milliseconds, days and typed times are in the time zone of this computer.
use chrono::{DateTime, Datelike, Days, Local, LocalResult, NaiveDate, NaiveDateTime, TimeZone};

pub const MINUTE: i64 = 60_000;
pub const DAY: i64 = 24 * 60 * MINUTE;

pub fn local(ms: i64) -> DateTime<Local> {
    Local.timestamp_millis_opt(ms).single().unwrap_or_default()
}

pub fn day(ms: i64) -> NaiveDate {
    local(ms).date_naive()
}

/// `YYYY-MM-DD`, only when that day exists.
pub fn date(s: &str) -> Option<NaiveDate> {
    (s.len() == 10).then(|| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()).flatten()
}

/// A typed local time as a moment. The hour that the clock skips in spring becomes the next one there is.
pub fn moment(t: NaiveDateTime) -> i64 {
    match Local.from_local_datetime(&t) {
        LocalResult::Single(x) | LocalResult::Ambiguous(x, _) => x.timestamp_millis(),
        LocalResult::None => Local.from_local_datetime(&(t + chrono::Duration::hours(1))).earliest().map_or(0, |x| x.timestamp_millis()),
    }
}

/// `YYYY-MM-DDTHH:MM`.
pub fn typed(s: &str) -> Option<i64> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").ok().map(moment)
}

pub fn plus_days(d: NaiveDate, n: u64) -> NaiveDate {
    d.checked_add_days(Days::new(n)).unwrap_or(d)
}

/// The same day `n` months later, or the last day of a shorter month.
pub fn plus_months(d: NaiveDate, n: u32) -> NaiveDate {
    d.checked_add_months(chrono::Months::new(n)).unwrap_or(d)
}

pub fn iso(d: NaiveDate) -> String {
    format!("{:04}-{:02}-{:02}", d.year(), d.month(), d.day())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_end_on_their_last_day() {
        let next = |d: &str, n| iso(plus_months(date(d).unwrap(), n));
        assert_eq!((next("2027-01-31", 1), next("2028-02-29", 12)), ("2027-02-28".into(), "2029-02-28".into()));
        assert_eq!((date("2027-02-30"), date("2027-2-3")), (None, None));
    }
}
