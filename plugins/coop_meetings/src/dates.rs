//! Days and times: counting them, writing them, and reading them the way people and spreadsheets write them. What cannot be read
//! for sure is not read at all.
use crate::util::{Ctx, halves};

fn made(y: i64, m: i64, d: i64) -> Option<String> {
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let last = match m {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    ((1900..=2200).contains(&y) && (1..=last).contains(&d)).then(|| format!("{y:04}-{m:02}-{d:02}"))
}

fn parts(s: &str) -> Option<(i64, i64, i64)> {
    let ok = s.len() == 10 && s.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
    let (y, m, d) = if ok { (s[..4].parse().ok()?, s[5..7].parse().ok()?, s[8..].parse().ok()?) } else { return None };
    made(y, m, d).map(|_| (y, m, d))
}

/// Days since 1970-01-01 of a day written YYYY-MM-DD. None when there is no such day.
pub fn days(s: &str) -> Option<i64> {
    let (y, m, d) = parts(s)?;
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let of_era = y - era * 400;
    let of_year = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    Some(era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468)
}

pub fn from_days(n: i64) -> Option<String> {
    let z = n + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    made(yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}

/// How many days `to` is after `from`.
pub fn between(from: &str, to: &str) -> Option<i64> {
    Some(days(to)? - days(from)?)
}

pub fn year(s: &str) -> Option<i64> {
    parts(s).map(|p| p.0)
}

pub fn shown(ctx: &Ctx, date: &str) -> String {
    let Some((y, m, d)) = parts(date) else { return String::new() };
    ctx.t("doc.date", &[("y", y.to_string()), ("m", m.to_string()), ("d", d.to_string())])
}

pub fn shown_time(ctx: &Ctx, time: &str) -> String {
    if matches!(ctx.env.lang.get(..2), Some("es" | "fr" | "pt")) {
        return time.to_string();
    }
    let hour: u32 = time.get(..2).and_then(|h| h.parse().ok()).unwrap_or(0);
    let twelve = if hour.is_multiple_of(12) { 12 } else { hour % 12 };
    let of = format!("{twelve}{}", time.get(2..).unwrap_or_default());
    ctx.t(if hour < 12 { "doc.am" } else { "doc.pm" }, &[("time", of)])
}

// ---------- reading ----------
/// Beginnings of the names of months in English, Spanish, French and Portuguese.
const MONTHS: [&[&str]; 12] = [
    &["jan", "ene"],
    &["feb", "fev", "fév"],
    &["mar"],
    &["apr", "abr", "avr"],
    &["may", "mai"],
    &["jun", "juin"],
    &["jul", "juil"],
    &["aug", "ago", "aoû", "aou"],
    &["sep", "set"],
    &["oct", "out"],
    &["nov"],
    &["dec", "dic", "déc", "dez"],
];

fn mark(sep: &str) -> bool {
    matches!(sep.trim(), "-" | "/" | "." | "년" | "年" | "월" | "月" | "–" | "‐")
}

fn long_year(n: i64, len: usize, this: i64) -> i64 {
    if len > 2 {
        n
    } else if 2000 + n > this + 10 {
        1900 + n
    } else {
        2000 + n
    }
}

/// How days are written where the text comes from.
#[derive(Clone, Copy)]
pub struct How<'a> {
    pub lang: &'a str,
    pub today: &'a str,
    /// The year of a day that names none. Without it such a day is not read.
    pub year: Option<i64>,
}

/// The number of a day in a spreadsheet, which counts from the end of 1899.
pub fn serial(n: f64) -> Option<String> {
    if (10_000.0..110_000.0).contains(&n) { from_days(n.floor() as i64 - 25_569) } else { None }
}

/// The part of a day a spreadsheet keeps behind the point.
pub fn clock(n: f64) -> String {
    let minutes = (n.fract() * 1440.0).round() as i64 % 1440;
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// A day, and what stands behind it.
pub fn read(text: &str, how: How) -> Option<(String, String)> {
    let s = halves(text);
    let this = year(how.today).unwrap_or(2000);
    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
        let n = |a: usize, b: usize| s[a..b].parse::<i64>().ok();
        return match s.len() {
            5 => serial(n(0, 5)? as f64),
            6 => made(long_year(n(0, 2)?, 2, this), n(2, 4)?, n(4, 6)?),
            8 => made(n(0, 4)?, n(4, 6)?, n(6, 8)?),
            _ => None,
        }
        .map(|d| (d, String::new()));
    }
    if let Some(found) = worded(&s, how, this) {
        return found;
    }
    // Numbers, each with what follows it up to the next one.
    let mut all: Vec<(&str, &str, usize)> = vec![];
    let mut at = 0;
    while all.len() < 3 && s[at..].starts_with(|c: char| c.is_ascii_digit()) {
        let end = s[at..].find(|c: char| !c.is_ascii_digit()).map_or(s.len(), |i| at + i);
        let next = s[end..].find(|c: char| c.is_ascii_digit()).map_or(s.len(), |i| end + i);
        all.push((&s[at..end], &s[end..next], end));
        at = next;
    }
    let n = |i: usize| all.get(i).and_then(|(d, _, _)| d.parse::<i64>().ok().filter(|_| d.len() <= 4));
    let sep = |i: usize| all.get(i).map_or("", |a| a.1.trim());
    let day_first = matches!(how.lang, "es" | "fr" | "pt-BR");
    let turned = |a: i64, b: i64| if a > 12 || (day_first && b <= 12) { (b, a) } else { (a, b) };
    let three = all.len() == 3 && mark(sep(0)) && mark(sep(1));
    let (day, last) = if all.is_empty() {
        return None;
    } else if three && (all[0].0.len() == 4 || matches!(sep(0), "년" | "年")) {
        (made(long_year(n(0)?, all[0].0.len(), this), n(1)?, n(2)?)?, 2)
    } else if matches!(sep(0), "월" | "月") {
        (made(how.year?, n(0)?, n(1)?)?, 1)
    } else if three && all[2].0.len() == 4 {
        let (m, d) = turned(n(0)?, n(1)?);
        (made(n(2)?, m, d)?, 2)
    } else if three && all[2].0.len() <= 2 {
        let west = day_first || how.lang == "en";
        if west && sep(0) != "-" {
            let (m, d) = turned(n(0)?, n(1)?);
            (made(long_year(n(2)?, 2, this), m, d)?, 2)
        } else {
            (made(long_year(n(0)?, 2, this), n(1)?, n(2)?)?, 2)
        }
    } else if all.len() >= 2 && matches!(sep(0), "-" | "/" | ".") && all[0].0.len() <= 2 && all[1].0.len() <= 2 {
        let (m, d) = turned(n(0)?, n(1)?);
        (made(how.year?, m, d)?, 1)
    } else {
        return None;
    };
    Some((day, behind(&s[all[last].2..])))
}

/// `March 1, 2026`, `1 de marzo de 2026`. The outer None: no month is named.
fn worded(s: &str, how: How, this: i64) -> Option<Option<(String, String)>> {
    let low = s.to_lowercase();
    let month = low.split(|c: char| !c.is_alphabetic()).find_map(|w| MONTHS.iter().position(|names| w.chars().count() >= 3 && names.iter().any(|n| w.starts_with(n))))? as i64 + 1;
    let numbers: Vec<&str> = low.split(|c: char| !c.is_ascii_digit()).filter(|n| !n.is_empty()).collect();
    let year = numbers.iter().find(|n| n.len() == 4).and_then(|n| n.parse().ok()).or(how.year);
    let day = numbers.iter().find(|n| n.len() <= 2).and_then(|n| n.parse().ok());
    let rest = low.find(':').map_or(String::new(), |i| low[..i].rfind(|c: char| !c.is_ascii_digit()).map_or(String::new(), |b| low[b..].trim().to_string()));
    Some(year.zip(day).and_then(|(y, d)| made(long_year(y, 4, this), month, d)).map(|d| (d, rest)))
}

/// What follows a day, without the word for it and the weekday.
fn behind(s: &str) -> String {
    let s = s.trim_start_matches(['일', '日', '号', '.', ',', 'T']).trim();
    let s = if s.starts_with('(') { s.split_once(')').map_or("", |x| x.1).trim() } else { s };
    let weekday = s.chars().count() == 1 && "월화수목금토일月火水木金土".contains(s) || s.ends_with("요일") && !s.contains(' ');
    if weekday { String::new() } else { s.to_string() }
}

/// `14:00`, `오후 2시 30분`, `2:30 PM`. One o'clock to seven without a word for the half of the day could be either, so it is not read.
pub fn read_time(text: &str) -> Option<String> {
    let mut s = halves(text).to_lowercase();
    let mut after_noon = None;
    for (word, pm) in [("오전", false), ("오후", true), ("午前", false), ("午後", true), ("上午", false), ("下午", true), ("a.m.", false), ("p.m.", true), ("a. m.", false), ("p. m.", true), ("am", false), ("pm", true)] {
        if s.contains(word) {
            s = s.replace(word, "").trim().to_string();
            after_noon = Some(pm);
            break;
        }
    }
    let worded = s.contains(['시', '時', '点', 'h']);
    let s = s.replace(['시', '時', '点', 'h'], ":").replace(['분', '分', ' '], "");
    let mut numbers = s.trim_end_matches(':').split(':');
    let (hour, minute, second) = (numbers.next()?, numbers.next(), numbers.next());
    if numbers.next().is_some() || (minute.is_none() && !worded && after_noon.is_none()) {
        return None;
    }
    let read = |p: &str, top: u32| (1..=2).contains(&p.len()).then(|| p.parse::<u32>().ok().filter(|n| *n < top)).flatten();
    let (h, m) = (read(hour, 24)?, read(minute.unwrap_or("0"), 60)?);
    if let Some(s) = second {
        read(s, 60)?;
    }
    let h = match after_noon {
        Some(pm) if h <= 12 => h % 12 + if pm { 12 } else { 0 },
        None if (1..=7).contains(&h) && hour.len() == 1 => return None,
        _ => h,
    };
    Some(format!("{h:02}:{m:02}"))
}
