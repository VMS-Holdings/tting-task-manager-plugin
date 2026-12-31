//! Reads dates, amounts and durations the way people, banks and spreadsheets write them, and does the arithmetic of months.
use chrono::{Datelike, Days, Local, Months, NaiveDate};

/// One amount is below this many won.
pub const TOP: i64 = 1_000_000_000_000;

/// Full-width letters, digits and spaces as half-width ones.
pub fn half(s: &str) -> String {
    let one = |c: char| match c {
        '\u{3000}' | '\u{a0}' => ' ',
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        _ => c,
    };
    s.chars().map(one).collect()
}

/// How two names are held against each other: without spaces, in half width, otherwise exactly.
pub fn tight(s: &str) -> String {
    half(s).chars().filter(|c| !c.is_whitespace()).collect()
}

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

/// The month a person closes on that day: until the 20th the one before.
pub fn first_month(today: NaiveDate) -> String {
    let d = if today.day() <= 20 { today - Months::new(1) } else { today };
    d.format("%Y-%m").to_string()
}

pub fn day(iso: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(iso, "%Y-%m-%d").ok()
}

/// A day as a number, to count between two. An empty date has none.
pub fn num(iso: &str) -> Option<i64> {
    day(iso).map(|d| i64::from(d.num_days_from_ce()))
}

pub fn iso(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn is_month(s: &str) -> bool {
    s.len() == 7 && day(&format!("{s}-01")).is_some_and(|d| (1990..=2100).contains(&d.year()))
}

/// The first and the last day.
pub fn ends(month: &str) -> (NaiveDate, NaiveDate) {
    let first = day(&format!("{month}-01")).unwrap_or_default();
    (first, first + Months::new(1) - Days::new(1))
}

pub fn month_of(date: &str) -> String {
    date.get(..7).unwrap_or_default().to_string()
}

/// `by` months later, or earlier.
pub fn moved(month: &str, by: i32) -> String {
    let (first, _) = ends(month);
    let n = Months::new(by.unsigned_abs());
    (if by < 0 { first - n } else { first + n }).format("%Y-%m").to_string()
}

fn ymd(y: i32, m: u32, d: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(y, m, d).filter(|d| (1990..=2100).contains(&d.year()))
}

/// The year in which month and day come closest to the open month.
fn nearest(m: u32, d: u32, open: &str) -> Option<NaiveDate> {
    let (first, last) = ends(open);
    let away = |x: &NaiveDate| if *x < first { (first - *x).num_days() } else { (*x - last).num_days().max(0) };
    (first.year() - 1..=first.year() + 1).filter_map(|y| ymd(y, m, d)).min_by_key(away)
}

/// `14:02`, `14:02:33`, `오후 2:30`, `2:30 PM`. Without a word for the half of the day it is in 24 hours.
pub fn clock(text: &str) -> Option<String> {
    let t = half(text).to_uppercase();
    let (am, pm) = (t.contains("오전") || t.contains("AM"), t.contains("오후") || t.contains("PM"));
    let t = t.replace("오전", "").replace("오후", "").replace("AM", "").replace("PM", "");
    let parts: Vec<u32> = t.trim().split(':').map(|p| p.trim().split('.').next().unwrap_or_default().parse().ok()).collect::<Option<_>>()?;
    let (mut h, m) = match parts[..] {
        [h, m] | [h, m, _] => (h, m),
        _ => return None,
    };
    if (am || pm) && !(1..=12).contains(&h) && !(pm && h > 12) {
        return None;
    }
    if am && h == 12 {
        h = 0;
    } else if pm && h < 12 {
        h += 12;
    }
    (h < 24 && m < 60).then(|| format!("{h:02}:{m:02}"))
}

/// The date part and the time part of a cell.
fn halves(text: &str) -> (String, String) {
    let mut t = half(text).trim().to_uppercase();
    // A day of the week in brackets.
    while let (Some(a), Some(b)) = (t.find('('), t.find(')')) {
        if b < a {
            break;
        }
        t.replace_range(a..=b, " ");
    }
    let Some(colon) = t.find(':') else { return (t.trim().to_string(), String::new()) };
    let mut at = t[..colon].trim_end_matches(|c: char| c.is_ascii_digit()).len();
    for word in ["오전", "오후", "AM", "PM"] {
        if let Some(i) = t[..at].find(word) {
            at = at.min(i);
        }
    }
    (t[..at].trim().trim_end_matches('T').trim().to_string(), t[at..].trim().to_string())
}

/// The numbers of a date with something between them.
fn parts(date: &str) -> Option<Vec<(u32, usize)>> {
    let t = date.replace(['년', '월', '일', '.', '/', '-'], " ");
    t.split_whitespace().map(|p| Some((p.parse().ok()?, p.len()))).collect()
}

/// Dates that do not say which number is the day, such as 05/12/2026 or 5/12.
fn unclear(date: &str) -> Option<(u32, u32)> {
    if date.contains('월') {
        return None;
    }
    match parts(date)?[..] {
        [(a, _), (b, _), (_, 4)] => Some((a, b)),
        [(a, la), (b, _)] if la <= 2 => Some((a, b)),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Order {
    /// No date in the column needs to know.
    Clear,
    DayFirst,
    MonthFirst,
    /// Nothing in the column tells.
    Ask,
}

/// Which number comes first in a whole column of dates.
pub fn order<'a>(column: impl Iterator<Item = &'a str>) -> Order {
    let mut found = Order::Clear;
    for (a, b) in column.filter_map(|t| unclear(&halves(t).0)) {
        if a > 12 {
            return Order::DayFirst;
        }
        if b > 12 {
            return Order::MonthFirst;
        }
        found = Order::Ask;
    }
    found
}

/// The date and, when the cell has one, the time. `open` gives the year when the cell has none.
pub fn date(text: &str, open: &str, day_first: bool) -> Option<(String, String)> {
    let (d, t) = halves(text);
    let time = if t.is_empty() { String::new() } else { clock(&t)? };
    if let Some(found) = compact(&d) {
        return Some((iso(found.0), if time.is_empty() { found.1 } else { time }));
    }
    let two = |a, b| if day_first { (b, a) } else { (a, b) };
    let found = match parts(&d)?[..] {
        [(y, 4), (m, _), (d, _)] => ymd(y as i32, m, d),
        [(a, _), (b, _), (y, 4)] => {
            let (m, d) = two(a, b);
            ymd(y as i32, m, d)
        }
        [(y, 1 | 2), (m, _), (d, _)] => ymd(2000 + y as i32, m, d),
        [(a, 1 | 2), (b, 1 | 2)] => {
            let (m, d) = if d.contains('월') { (a, b) } else { two(a, b) };
            nearest(m, d, open)
        }
        _ => None,
    }?;
    Some((iso(found), time))
}

/// 20261205, 261205, 20261205143000, or the day number of a spreadsheet with the time as its fraction.
fn compact(t: &str) -> Option<(NaiveDate, String)> {
    let at = |a: usize, b: usize| t.get(a..b)?.parse::<u32>().ok();
    if t.bytes().all(|b| b.is_ascii_digit()) {
        match t.len() {
            8 => return Some((ymd(at(0, 4)? as i32, at(4, 6)?, at(6, 8)?)?, String::new())),
            12 | 14 => return Some((ymd(at(0, 4)? as i32, at(4, 6)?, at(6, 8)?)?, clock(&format!("{}:{}", at(8, 10)?, at(10, 12)?))?)),
            6 => return Some((ymd(2000 + at(0, 2)? as i32, at(2, 4)?, at(4, 6)?)?, String::new())),
            _ => {}
        }
    }
    let (whole, rest) = t.split_once('.').unwrap_or((t, ""));
    if whole.len() != 5 || !whole.bytes().chain(rest.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: f64 = t.parse().ok()?;
    let d = day("1899-12-30")? + Days::new(n as u64);
    let minutes = (n.fract() * 1440.0).round() as u32;
    let time = if rest.is_empty() || minutes >= 1440 { String::new() } else { format!("{:02}:{:02}", minutes / 60, minutes % 60) };
    ymd(d.year(), d.month(), d.day()).map(|d| (d, time))
}

/// `2026-12`, `2026년 12월`, `202612`, `12월`, or a whole date.
pub fn month(text: &str, open: &str) -> Option<String> {
    let t = half(text);
    let found = match parts(t.trim())?[..] {
        [(y, 4), (m, _)] => ymd(y as i32, m, 1),
        [(n, 6)] => ymd((n / 100) as i32, n % 100, 1),
        [(m, 1 | 2)] => nearest(m, 1, open),
        _ => return date(text, open, false).map(|(d, _)| month_of(&d)),
    };
    found.map(|d| d.format("%Y-%m").to_string())
}

/// Whole won. Brackets, a minus and △ mean less than zero. None for fractions, words and 1,000,000,000,000 or more.
pub fn won(text: &str) -> Option<i64> {
    let t: String = half(text).chars().filter(|c| !c.is_whitespace() && *c != ',').collect();
    let (mut t, mut less) = match t.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        Some(inner) => (inner, true),
        None => (t.as_str(), false),
    };
    t = t.strip_suffix('원').unwrap_or(t);
    for _ in 0..2 {
        t = t.trim_start_matches(['₩', '+']);
        if let Some(rest) = t.strip_prefix(['-', '−', '△', '▲']) {
            (t, less) = (rest, true);
        }
    }
    if t.is_empty() || t.len() > 18 || !t.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: i64 = t.parse().ok()?;
    (n < TOP).then_some(if less { -n } else { n })
}

/// `2시간`, `1.5시간`, `2시간 30분`, `90분`, `1:30`, `09:00~11:00`. `hours`: a bare number counts hours, as the head of the column says.
pub fn minutes(text: &str, hours: bool) -> Option<i64> {
    let t = tight(text);
    if let Some((a, b)) = t.split_once(['~', '∼', '〜', '-', '–']) {
        let at = |s: &str| {
            let c = if s == "24:00" { "00:00".to_string() } else { clock(s)? };
            Some(c[..2].parse::<i64>().ok()? * 60 + c[3..].parse::<i64>().ok()?)
        };
        let (a, b) = (at(a)?, at(b)?);
        // An end before the start is on the next day.
        return Some(if b < a { b + 1440 - a } else { b - a }).filter(|n| *n > 0);
    }
    let count = |s: &str| s.parse::<f64>().ok().filter(|n| n.is_finite() && (0.0..=100_000.0).contains(n));
    let whole = |n: f64| Some(n.round() as i64);
    if let Some((h, m)) = t.split_once(':') {
        let (h, m) = (h.parse::<i64>().ok()?, m.split(':').next()?.parse::<i64>().ok()?);
        return ((0..=1000).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m);
    }
    if let Some((h, m)) = t.split_once("시간") {
        let m = m.strip_suffix('분').unwrap_or(m);
        return whole(count(h)? * 60.0 + if m.is_empty() { 0.0 } else { count(m)? });
    }
    match t.strip_suffix('분') {
        Some(m) => whole(count(m)?),
        None => whole(count(&t)? * if hours { 60.0 } else { 1.0 }),
    }
}
