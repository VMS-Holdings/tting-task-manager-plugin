//! Calendar days as `YYYY-MM-DD`, which sort as text.
use plugin_kit::rpc::Out;
use plugin_kit::rusqlite::Connection;

type Ymd = (i64, i64, i64);

pub fn month_days(y: i64, m: i64) -> i64 {
    match m {
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

pub fn parse(s: &str) -> Option<Ymd> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' || !b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()) {
        return None;
    }
    let (y, m, d) = (s[..4].parse().ok()?, s[5..7].parse().ok()?, s[8..].parse().ok()?);
    ((1900..=2200).contains(&y) && (1..=12).contains(&m) && d >= 1 && d <= month_days(y, m)).then_some((y, m, d))
}

pub fn text((y, m, d): Ymd) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}

/// Days since 1970-01-01 (Howard Hinnant's `days_from_civil`).
fn number((y, m, d): Ymd) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn of_number(n: i64) -> Ymd {
    let z = n + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}

pub fn plus(day: &str, n: i64) -> String {
    parse(day).map_or_else(String::new, |d| text(of_number(number(d) + n)))
}

pub fn between(from: &str, to: &str) -> i64 {
    parse(from).zip(parse(to)).map_or(0, |(a, b)| number(b) - number(a))
}

/// The same day `n` months later. The last day of a month stays the last day, and a day that month does not have becomes its last.
pub fn months(day: &str, n: i64) -> String {
    let Some((y, m, d)) = parse(day) else { return String::new() };
    let at = y * 12 + m - 1 + n;
    let (ny, nm) = (at.div_euclid(12), at.rem_euclid(12) + 1);
    let last = month_days(ny, nm);
    text((ny, nm, if d == month_days(y, m) { last } else { d.min(last) }))
}

pub fn weekend(day: &str) -> bool {
    // 1970-01-01 was a Thursday.
    parse(day).is_some_and(|d| matches!((number(d) + 4).rem_euclid(7), 0 | 6))
}

pub fn month_end(day: &str) -> bool {
    parse(day).is_some_and(|(y, m, d)| d == month_days(y, m))
}

/// The first day of the year that ends on `end`.
pub fn year_start(end: &str) -> String {
    plus(&months(end, -12), 1)
}

/// The computer's own day and hour.
pub fn now(c: &Connection) -> Out<(String, i64)> {
    #[cfg(test)]
    if let Some(day) = plugin_kit::db::setting(c, "test_today")?.as_str() {
        return Ok((day.into(), 10));
    }
    Ok(c.query_row("SELECT date('now', 'localtime'), CAST(strftime('%H', 'now', 'localtime') AS INTEGER)", [], |r| Ok((r.get(0)?, r.get(1)?)))?)
}
