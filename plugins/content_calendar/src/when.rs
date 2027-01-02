//! Now, time zones, and the open times of a channel. A moment is UTC milliseconds; a person reads and gives wall clock times.
use chrono::{DateTime, Datelike, Days, Duration, LocalResult, Months, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike};
use chrono_tz::Tz;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MINUTE: i64 = 60_000;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;
/// How far an open time is looked for.
const AHEAD: i64 = 366 * DAY;
/// Weekday from Monday, and hour: the order in which times are recommended.
pub const TIPS: [(usize, u32); 21] = [
    (0, 9), (2, 13), (4, 17), (1, 13), (3, 9), (5, 13), (6, 17), (0, 13), (2, 9), (4, 9), (1, 17),
    (3, 17), (5, 9), (6, 9), (0, 17), (2, 17), (4, 13), (1, 9), (3, 13), (5, 17), (6, 13),
];

#[cfg(test)]
thread_local! { pub static CLOCK: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) }; }

pub fn now() -> i64 {
    #[cfg(test)]
    if let Some(at) = CLOCK.get() {
        return at;
    }
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

pub fn zone(name: &str) -> Option<Tz> {
    name.parse().ok()
}

/// The zones a person picks from: places, not offsets and old aliases.
pub fn zones() -> Vec<&'static str> {
    const AREAS: [&str; 9] = ["Africa/", "America/", "Antarctica/", "Asia/", "Atlantic/", "Australia/", "Europe/", "Indian/", "Pacific/"];
    let named = chrono_tz::TZ_VARIANTS.iter().map(|z| z.name()).filter(|n| *n == "UTC" || AREAS.iter().any(|a| n.starts_with(a)));
    named.collect()
}

pub fn local(at: i64, tz: Tz) -> NaiveDateTime {
    DateTime::from_timestamp_millis(at).unwrap_or_default().with_timezone(&tz).naive_local()
}

/// A wall clock time that summer time skips is an hour later; one that comes twice is the first.
pub fn instant(wall: NaiveDateTime, tz: Tz) -> i64 {
    for h in 0..=25 {
        match tz.from_local_datetime(&(wall + Duration::hours(h))) {
            LocalResult::Single(t) => return t.timestamp_millis(),
            LocalResult::Ambiguous(a, b) => return a.min(b).timestamp_millis(),
            LocalResult::None => {}
        }
    }
    wall.and_utc().timestamp_millis()
}

pub fn read_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok().filter(|d| (1970..=2200).contains(&d.year()))
}

pub fn read_time(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s.trim(), "%H:%M").ok()
}

pub fn date_text(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn time_text(t: NaiveTime) -> String {
    t.format("%H:%M").to_string()
}

pub fn date_of(at: i64, tz: Tz) -> String {
    date_text(local(at, tz).date())
}

pub fn time_of(at: i64, tz: Tz) -> String {
    time_text(local(at, tz).time())
}

/// The moment without its seconds.
pub fn minute(at: i64) -> i64 {
    at.div_euclid(MINUTE) * MINUTE
}

/// The first day of the week of `d`. `start` is 0 for Sunday and 1 for Monday.
pub fn week_of(d: NaiveDate, start: i64) -> NaiveDate {
    let back = if start == 1 { d.weekday().num_days_from_monday() } else { d.weekday().num_days_from_sunday() };
    d - Days::new(back.into())
}

/// The week of a moment as `[from, to)`.
pub fn week_span(at: i64, tz: Tz, start: i64) -> (i64, i64) {
    let from = week_of(local(at, tz).date(), start);
    (instant(from.into(), tz), instant((from + Days::new(7)).into(), tz))
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Day {
    pub on: bool,
    pub times: Vec<NaiveTime>,
}

/// Seven days from Monday.
pub type Schedule = [Day; 7];

/// Leaves out what is no time, and a time said twice.
pub fn read_schedule(v: &Value) -> Schedule {
    std::array::from_fn(|i| {
        let mut times: Vec<NaiveTime> = v[i]["times"].as_array().into_iter().flatten().filter_map(|t| read_time(t.as_str()?)).collect();
        times.sort_unstable();
        times.dedup();
        times.truncate(48);
        Day { on: v[i]["on"].as_bool().unwrap_or(false), times }
    })
}

pub fn schedule_json(s: &Schedule) -> Value {
    s.iter().map(|d| json!({ "on": d.on, "times": d.times.iter().map(|t| time_text(*t)).collect::<Vec<_>>() })).collect()
}

pub fn per_week(s: &Schedule) -> usize {
    s.iter().filter(|d| d.on).map(|d| d.times.len()).sum()
}

/// Every time of the schedule after `after` and up to `until`, in order.
pub fn times(s: &Schedule, tz: Tz, after: i64, until: i64) -> Vec<i64> {
    let mut found = vec![];
    if per_week(s) == 0 {
        return found;
    }
    let until = until.min(after + AHEAD);
    let (mut day, last) = (local(after, tz).date(), local(until, tz).date());
    while day <= last {
        let d = &s[day.weekday().num_days_from_monday() as usize];
        if d.on {
            found.extend(d.times.iter().map(|t| instant(day.and_time(*t), tz)).filter(|at| *at > after && *at <= until));
        }
        day = day + Days::new(1);
    }
    found.sort_unstable();
    found.dedup();
    found
}

pub fn free(s: &Schedule, tz: Tz, now: i64, taken: &HashSet<i64>) -> Vec<i64> {
    times(s, tz, now, now + AHEAD).into_iter().filter(|at| !taken.contains(at)).collect()
}

/// Puts the next `n` recommended times that are not there yet. A day the person turned off stays off.
pub fn add_tips(s: &mut Schedule, n: usize) -> usize {
    let mut added = 0;
    for (day, hour) in TIPS {
        let (d, t) = (&mut s[day], NaiveTime::from_hms_opt(hour, 0, 0).unwrap_or_default());
        if added == n || (!d.on && !d.times.is_empty()) || d.times.contains(&t) {
            continue;
        }
        d.on = true;
        d.times.push(t);
        d.times.sort_unstable();
        added += 1;
    }
    added
}

/// The `i`-th time of a repeat, counted from the first each time so that the 31st comes back after a short month.
pub fn repeat_at(first: NaiveDateTime, unit: &str, every: i64, i: i64) -> NaiveDateTime {
    let n = (every * i).max(0);
    match unit {
        "month" => first.checked_add_months(Months::new(n as u32)).unwrap_or(first),
        "week" => first + Duration::weeks(n),
        _ => first + Duration::days(n),
    }
}

/// The time a day without one gets: noon, or the next full hour when noon has passed today.
pub fn noon(day: NaiveDate, now: i64, tz: Tz) -> NaiveDateTime {
    let noon = day.and_hms_opt(12, 0, 0).unwrap_or_default();
    let wall = local(now, tz);
    if day == wall.date() && noon <= wall {
        return day.and_hms_opt(wall.hour(), 0, 0).unwrap_or_default() + Duration::hours(1);
    }
    noon
}
