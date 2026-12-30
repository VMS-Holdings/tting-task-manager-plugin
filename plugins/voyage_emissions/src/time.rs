//! Minutes since 1970 in UTC, and the calendar they stand for.
use std::time::{SystemTime, UNIX_EPOCH};

pub const HOUR: i64 = 60;
pub const DAY: i64 = 24 * HOUR;

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64 / 60)
}

pub fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

pub fn date(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}

pub fn month_days(y: i64, m: i64) -> i64 {
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    days(ny, nm, 1) - days(y, m, 1)
}

/// None for a day or a time that does not exist. 24:00 is the next day's 00:00.
pub fn at(y: i64, m: i64, d: i64, hh: i64, mm: i64) -> Option<i64> {
    let ok = (1970..=2200).contains(&y) && (1..=12).contains(&m) && (1..=month_days(y, m)).contains(&d);
    let ok = ok && (0..=24).contains(&hh) && (0..60).contains(&mm) && (hh < 24 || mm == 0);
    ok.then(|| days(y, m, d) * DAY + hh * HOUR + mm)
}

pub fn year(at: i64) -> i64 {
    date(at.div_euclid(DAY)).0
}

/// The first minute of a year.
pub fn start(year: i64) -> i64 {
    days(year, 1, 1) * DAY
}

/// `2026-07-18`
pub fn ymd(at: i64) -> String {
    let (y, m, d) = date(at.div_euclid(DAY));
    format!("{y:04}-{m:02}-{d:02}")
}

/// `2026-07-18 04:00`
pub fn stamp(at: i64) -> String {
    let t = at.rem_euclid(DAY);
    format!("{} {:02}:{:02}", ymd(at), t / 60, t % 60)
}
