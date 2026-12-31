//! Times: written as the local time of a port, kept in UTC.
use chrono::{DateTime, Duration, LocalResult, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;

/// `2027-01-07T08:00` in the time of the port, or with `Z` in UTC. The note says when the clocks were changed at that moment.
pub fn read(s: &str, tz: &str) -> Option<(i64, Option<&'static str>)> {
    let s = s.trim();
    let utc = s.ends_with('Z');
    let bare = s.trim_end_matches('Z').replace(' ', "T");
    let at = ["%Y-%m-%dT%H:%M", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M:%S%.f"].iter().find_map(|f| NaiveDateTime::parse_from_str(&bare, f).ok())?;
    let zone: Tz = if utc { Tz::UTC } else { tz.parse().unwrap_or(Tz::UTC) };
    match zone.from_local_datetime(&at) {
        LocalResult::Single(t) => Some((t.timestamp_millis(), None)),
        LocalResult::Ambiguous(first, _) => Some((first.timestamp_millis(), Some("note.time_twice"))),
        LocalResult::None => {
            // The first moment after the hour that was left out.
            let next = (1..=24 * 60).find_map(|m| zone.from_local_datetime(&(at + Duration::minutes(m))).earliest())?;
            Some((next.timestamp_millis(), Some("note.time_gap")))
        }
    }
}

pub fn day(ms: i64) -> String {
    DateTime::<Utc>::from_timestamp_millis(ms).map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default()
}

/// The first millisecond of a day written as `2027-01-07`, in UTC.
pub fn day_start(s: &str) -> Option<i64> {
    chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()?.and_hms_opt(0, 0, 0).map(|d| d.and_utc().timestamp_millis())
}

pub fn known(tz: &str) -> bool {
    tz.parse::<Tz>().is_ok()
}

pub fn shown(ms: i64, tz: &str) -> String {
    let zone: Tz = tz.parse().unwrap_or(Tz::UTC);
    DateTime::<Utc>::from_timestamp_millis(ms).map(|d| d.with_timezone(&zone).format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default()
}
