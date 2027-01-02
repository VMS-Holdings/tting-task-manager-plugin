//! Days as numbers, their text, and what time it is on this computer.
use chrono::{Datelike, Local, NaiveDate, TimeZone, Timelike};

/// Days since 1970-01-01.
pub type Day = i32;
pub const CELLS: i32 = 96;
pub const WEEKDAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
const EPOCH: i32 = 719_163;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Now {
    pub ms: i64,
    pub day: Day,
    /// The quarter hour it is in, 0 to 95.
    pub cell: i32,
    pub minute: i32,
}

impl Now {
    /// The first quarter hour not begun yet. 96 is the first one of tomorrow.
    pub fn next(&self) -> i32 {
        (self.minute + 14) / 15
    }
}

#[cfg(test)]
thread_local!(static FIXED: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) });

/// The clock stands still at this local time in this test.
#[cfg(test)]
pub fn fix(day: &str, minute: i32) {
    FIXED.set(Some(ms(parse(day).unwrap(), minute)));
}

pub fn now() -> Now {
    #[cfg(test)]
    if let Some(ms) = FIXED.get() {
        return at(ms);
    }
    at(Local::now().timestamp_millis())
}

/// The local day and minute of a moment.
pub fn at(ms: i64) -> Now {
    let t = Local.timestamp_millis_opt(ms).single().unwrap_or_default();
    let minute = (t.hour() * 60 + t.minute()) as i32;
    Now { ms, day: t.num_days_from_ce() - EPOCH, cell: minute / 15, minute }
}

/// The moment of a local day and minute. 1440 is midnight at its end.
pub fn ms(d: Day, minute: i32) -> i64 {
    let (d, minute) = (d + minute.div_euclid(1440), minute.rem_euclid(1440) as u32);
    let t = date(d).and_hms_opt(minute / 60, minute % 60, 0).unwrap_or_default();
    // An hour skipped in spring has no moment of its own: take the one an hour later.
    let local = Local.from_local_datetime(&t).earliest().or_else(|| Local.from_local_datetime(&(t + chrono::Duration::hours(1))).earliest());
    local.map_or(0, |l| l.timestamp_millis())
}

fn date(d: Day) -> NaiveDate {
    NaiveDate::from_num_days_from_ce_opt(d + EPOCH).unwrap_or_default()
}

pub fn from_ymd(y: i32, m: u32, d: u32) -> Option<Day> {
    NaiveDate::from_ymd_opt(y, m, d).map(|x| x.num_days_from_ce() - EPOCH)
}

pub fn ymd(d: Day) -> (i32, u32, u32) {
    let x = date(d);
    (x.year(), x.month(), x.day())
}

/// Only `YYYY-MM-DD`.
pub fn parse(s: &str) -> Option<Day> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' || !b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()) {
        return None;
    }
    from_ymd(s[..4].parse().ok()?, s[5..7].parse().ok()?, s[8..].parse().ok()?)
}

pub fn text(d: Day) -> String {
    date(d).format("%Y-%m-%d").to_string()
}

/// Monday is 0.
pub fn weekday(d: Day) -> usize {
    (d + 3).rem_euclid(7) as usize
}

pub fn month_text(d: Day) -> String {
    text(d)[..7].to_string()
}

/// First and last day of the month a day is in.
pub fn month(d: Day) -> (Day, Day) {
    let (y, m, _) = ymd(d);
    let next = if m == 12 { from_ymd(y + 1, 1, 1) } else { from_ymd(y, m + 1, 1) };
    (from_ymd(y, m, 1).unwrap_or(d), next.unwrap_or(d + 1) - 1)
}

/// `YYYY-MM` → its first day.
pub fn parse_month(s: &str) -> Option<Day> {
    parse(&format!("{s}-01"))
}

/// The same day `n` months on, or the last day of that month.
pub fn months_on(d: Day, n: i32) -> Day {
    let (y, m, day) = ymd(d);
    let k = y * 12 + m as i32 - 1 + n;
    let first = from_ymd(k.div_euclid(12), k.rem_euclid(12) as u32 + 1, 1).unwrap_or(d);
    (first + day as i32 - 1).min(month(first).1)
}

/// The last day that can be written: a month from today.
pub fn far(today: Day) -> Day {
    months_on(today, 1)
}

/// 34 → 08:30. Past 96 it is the time on the next day.
pub fn clock(cell: i32) -> String {
    let c = if cell > CELLS { cell - CELLS } else { cell };
    format!("{:02}:{:02}", c / 4, c % 4 * 15)
}
