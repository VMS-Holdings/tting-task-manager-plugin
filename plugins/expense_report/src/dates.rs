//! Days without a time zone, as `YYYY-MM-DD`, and times as `HH:MM`.

/// Days since 1970-01-01, or `None` for a day that does not exist.
pub fn parse(date: &str) -> Option<i64> {
    let mut p = date.splitn(3, '-');
    let (y, m, d) = (p.next()?.parse::<i64>().ok()?, p.next()?.parse::<i64>().ok()?, p.next()?.parse::<i64>().ok()?);
    if date.len() != 10 || !(1..=12).contains(&m) || !(1..=9999).contains(&y) || d < 1 {
        return None;
    }
    let n = days(y, m, d);
    (civil(n) == (y, m, d)).then_some(n)
}

/// Howard Hinnant's days_from_civil.
pub fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

pub fn civil(n: i64) -> (i64, i64, i64) {
    let z = n + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}

pub fn text(n: i64) -> String {
    let (y, m, d) = civil(n);
    format!("{y:04}-{m:02}-{d:02}")
}

/// 0 is Monday, 6 is Sunday.
pub fn weekday(n: i64) -> i64 {
    (n + 3).rem_euclid(7)
}

/// Minutes since midnight.
pub fn minutes(time: &str) -> Option<i64> {
    let (h, m) = time.split_once(':')?;
    let (h, m) = (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?);
    (time.len() == 5 && (0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}
