//! Days as people write them. No clock times and no time zones: a day is `YYYY-MM-DD`.
use chrono::{Datelike, Local, NaiveDate};
use std::ops::Range;

pub fn today() -> String {
    Local::now().date_naive().to_string()
}

fn iso(y: i64, m: u32, d: u32) -> Option<String> {
    NaiveDate::from_ymd_opt(y as i32, m, d).filter(|x| (1900..=9999).contains(&x.year())).map(|x| x.to_string())
}

/// A day that exists, written `YYYY-MM-DD`.
pub fn valid(day: &str) -> bool {
    day.len() == 10 && NaiveDate::parse_from_str(day, "%Y-%m-%d").is_ok_and(|d| d.to_string() == day && d.year() >= 1900)
}

/// The first and the last day of the fiscal year that begins in `year`.
pub fn span(year: i64, start: u32) -> (String, String) {
    let first = |y: i64| NaiveDate::from_ymd_opt(y as i32, start.clamp(1, 12), 1).unwrap_or_default();
    (first(year).to_string(), first(year + 1).pred_opt().unwrap_or_default().to_string())
}

/// Which of the two numbers in `03/04` is written first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Order {
    Month,
    Day,
}

fn habit(lang: &str) -> Order {
    if matches!(lang, "es" | "fr" | "pt-BR") { Order::Day } else { Order::Month }
}

/// `at` is where the day stands in the text. `day` is None when there is no such day. `doubt` asks the person to look.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub at: Range<usize>,
    pub day: Option<String>,
    pub doubt: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Year {
    None,
    Full(i64),
}

/// `clear`: the month and the day cannot be taken for each other.
#[derive(Debug, Clone, Copy)]
struct Parts {
    year: Year,
    a: u32,
    b: u32,
    clear: bool,
}

const MONTHS: [&[&str]; 12] = [
    &["january", "jan", "enero", "ene", "janvier", "janv", "janeiro"],
    &["february", "feb", "febrero", "février", "fevrier", "févr", "fevereiro", "fev"],
    &["march", "mar", "marzo", "mars", "março", "marco"],
    &["april", "apr", "abril", "abr", "avril", "avr"],
    &["may", "mayo", "mai", "maio"],
    &["june", "jun", "junio", "juin", "junho"],
    &["july", "jul", "julio", "juillet", "juil", "julho"],
    &["august", "aug", "agosto", "ago", "août", "aout"],
    &["september", "sept", "sep", "septiembre", "septembre", "setembro", "set"],
    &["october", "oct", "octubre", "octobre", "outubro", "out"],
    &["november", "nov", "noviembre", "novembre", "novembro"],
    &["december", "dec", "diciembre", "dic", "décembre", "decembre", "déc", "dezembro", "dez"],
];

fn month(word: &str, lang: &str) -> Option<u32> {
    let low = word.to_lowercase();
    // Plain words in English.
    if lang == "en" && matches!(low.as_str(), "set" | "out" | "ago" | "mars") {
        return None;
    }
    MONTHS.iter().position(|names| names.contains(&low.as_str())).map(|n| n as u32 + 1)
}

#[derive(Debug, Clone, PartialEq)]
enum Bit {
    Num(u32, usize),
    Word(String),
    Mark(char),
}

fn narrow(c: char) -> char {
    match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        '‐' | '‑' | '–' | '−' => '-',
        _ => c,
    }
}

/// Numbers, words and marks with their places. Spaces are left out, so a gap shows in the places.
fn bits(text: &str) -> Vec<(Bit, Range<usize>)> {
    let mut out: Vec<(Bit, Range<usize>)> = vec![];
    for (i, raw) in text.char_indices() {
        let (c, end) = (narrow(raw), i + raw.len_utf8());
        if c.is_whitespace() {
            continue;
        }
        let joined = out.last().is_some_and(|(_, at)| at.end == i);
        let latin = |c: char| c.is_alphabetic() && (c as u32) < 0x250;
        match (out.last_mut(), c.to_digit(10)) {
            (Some((Bit::Num(n, len), at)), Some(d)) if joined && *len < 9 => {
                (*n, *len, at.end) = (*n * 10 + d, *len + 1, end);
            }
            (_, Some(d)) => out.push((Bit::Num(d, 1), i..end)),
            (Some((Bit::Word(w), at)), None) if joined && latin(c) && w.chars().all(latin) => {
                w.push(c);
                at.end = end;
            }
            (_, None) if c.is_alphabetic() => out.push((Bit::Word(c.into()), i..end)),
            (_, None) => out.push((Bit::Mark(c), i..end)),
        }
    }
    out
}

fn century(n: u32, len: usize) -> Option<i64> {
    match len {
        4 if (1900..2200).contains(&n) => Some(n.into()),
        1 | 2 => Some(2000 + i64::from(n)),
        _ => None,
    }
}

/// A day beginning at bit `i`, and the bit after it.
fn parts(b: &[(Bit, Range<usize>)], i: usize, lang: &str) -> Option<(Parts, usize)> {
    let num = |k: usize| if let Some((Bit::Num(n, len), _)) = b.get(k) { Some((*n, *len)) } else { None };
    let word = |k: usize, any: &[&str]| matches!(b.get(k), Some((Bit::Word(w), _)) if any.contains(&w.to_lowercase().as_str()));
    let mark = |k: usize| if let Some((Bit::Mark(c), _)) = b.get(k) { Some(*c) } else { None };
    let close = |k: usize| k > 0 && k < b.len() && b[k].1.start - b[k - 1].1.end <= 1;
    let sure = |year, a, d| Parts { year, a, b: d, clear: true };
    // 2026년 11월 2일, 11월 2일, 令和8年3月1日
    let era = word(i, &["令"]) && word(i + 1, &["和"]);
    let mut k = if era { i + 2 } else { i };
    let mut year = Year::None;
    if let Some((n, len)) = num(k)
        && word(k + 1, &["년", "年"])
    {
        year = Year::Full(if era { 2018 + i64::from(n) } else { century(n, len)? });
        k += 2;
    }
    if let (Some((m, _)), true) = (num(k), word(k + 1, &["월", "月"])) {
        let (d, _) = num(k + 2)?;
        let end = if word(k + 3, &["일", "日", "号"]) { k + 4 } else { k + 3 };
        return Some((sure(year, m, d), end));
    }
    // Nov 2, 2026 and 2 de noviembre de 2026
    let skip = |k: usize| if mark(k).is_some_and(|c| matches!(c, '.' | ',' | '-' | '/')) || word(k, &["de", "of", "st", "nd", "rd", "th", "er", "º"]) { k + 1 } else { k };
    let named = |k: usize| if let Some((Bit::Word(w), _)) = b.get(k) { month(w, lang) } else { None };
    let tail = |k: usize| {
        let y = skip(skip(k));
        match num(y) {
            Some((n, 4)) if century(n, 4).is_some() => (Year::Full(n.into()), y + 1),
            _ => (Year::None, k),
        }
    };
    if let Some(m) = named(i)
        && let Some((d, 1..=2)) = num(skip(i + 1))
        && mark(skip(i + 1) + 1) != Some(':')
    {
        let (year, end) = tail(skip(i + 1) + 1);
        return Some((sure(year, m, d), end));
    }
    let (first, len) = num(i)?;
    if len <= 2
        && let Some(m) = named(skip(skip(i + 1)))
    {
        let (year, end) = tail(skip(skip(i + 1)) + 1);
        return Some((sure(year, m, first), end));
    }
    if len == 8 {
        let (y, m, d) = (first / 10000, first / 100 % 100, first % 100);
        return ((1990..2100).contains(&y) && iso(y.into(), m, d).is_some()).then(|| (sure(Year::Full(y.into()), m, d), i + 1));
    }
    // 2026-11-02, 26.11.02, 02/11/2026, 03/04
    let sep = mark(i + 1).filter(|c| matches!(c, '-' | '/' | '.'))?;
    let (second, two) = num(i + 2).filter(|_| close(i + 1) && close(i + 2))?;
    let third = num(i + 4).filter(|_| mark(i + 3) == Some(sep) && close(i + 3) && close(i + 4));
    if len == 4 || two > 2 {
        let (d, _) = third.filter(|(_, l)| *l <= 2 && two <= 2)?;
        return Some((sure(Year::Full(century(first, len)?), second, d), i + 5));
    }
    match third {
        Some((n, 4)) => Some((Parts { year: Year::Full(century(n, 4)?), a: first, b: second, clear: false }, i + 5)),
        Some((n, 1..=2)) => {
            let east = matches!(lang, "ko" | "ja" | "zh-Hans");
            let front = iso(2000 + i64::from(first), second, n).is_some();
            let back = iso(2000 + i64::from(n), first, second).or_else(|| iso(2000 + i64::from(n), second, first)).is_some();
            if front && (east || !back) || !back {
                Some((sure(century(first, len).map_or(Year::None, Year::Full), second, n), i + 5))
            } else {
                Some((Parts { year: Year::Full(2000 + i64::from(n)), a: first, b: second, clear: false }, i + 5))
            }
        }
        // 1.5, 12.30 and 12-3 are more often amounts and codes than days: a bare pair needs a slash, or two digits each.
        _ if len > 2 || (sep != '/' && (len < 2 || two < 2)) || (sep == '.' && !matches!(lang, "ko" | "ja" | "zh-Hans")) => None,
        _ => Some((Parts { year: Year::None, a: first, b: second, clear: false }, i + 3)),
    }
}

/// Every day in the text, each with its numbers.
fn scan(text: &str, lang: &str) -> Vec<(Parts, Range<usize>)> {
    let b = bits(text);
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        // A number that goes on from a letter or another number is a code, not a day.
        let inside = i > 0 && b[i - 1].1.end == b[i].1.start && matches!((&b[i - 1].0, &b[i].0), (Bit::Mark('-' | '/' | '.' | ',' | ':'), Bit::Num(..)));
        let inside = inside && i > 1 && matches!(b[i - 2].0, Bit::Num(..)) && b[i - 2].1.end == b[i - 1].1.start;
        match parts(&b, i, lang).filter(|_| !inside) {
            Some((p, end)) if (1..=31).contains(&p.a) && (1..=31).contains(&p.b) => {
                out.push((p, b[i].1.start..b[end - 1].1.end));
                i = end;
            }
            _ => i += 1,
        }
    }
    out
}

/// The order a whole column shows: the side with a number above 12 is the day. A statement of one month shows it too, when the side
/// that never changes is where this language writes the month.
pub fn order<'a>(texts: impl IntoIterator<Item = &'a str>, lang: &str) -> Option<Order> {
    let all: Vec<Parts> = texts.into_iter().flat_map(|t| scan(t, lang)).map(|(p, _)| p).filter(|p| !p.clear).collect();
    match (all.iter().any(|p| p.a > 12), all.iter().any(|p| p.b > 12)) {
        (true, false) => Some(Order::Day),
        (false, true) => Some(Order::Month),
        (false, false) => {
            let still = |f: fn(&Parts) -> u32| all.len() > 2 && all.iter().all(|p| f(p) == f(&all[0]));
            match (habit(lang), still(|p| p.a), still(|p| p.b)) {
                (Order::Month, true, false) | (Order::Day, false, true) => Some(habit(lang)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Every day in the text. A day without a year is the one inside `span`, the chosen fiscal year.
pub fn find(text: &str, span: &(String, String), order: Option<Order>, lang: &str) -> Vec<Found> {
    scan(text, lang)
        .into_iter()
        .map(|(p, at)| {
            let unsure = !p.clear && p.a <= 12 && p.b <= 12 && p.a != p.b && order.is_none();
            let day_first = !p.clear && (p.a > 12 || (p.b <= 12 && order.unwrap_or(habit(lang)) == Order::Day));
            let (m, d) = if day_first { (p.b, p.a) } else { (p.a, p.b) };
            let day = match p.year {
                Year::Full(y) => iso(y, m, d),
                Year::None => {
                    let first: i64 = span.0[..4].parse().unwrap_or(0);
                    (first..=first + 1).filter_map(|y| iso(y, m, d)).find(|x| *x >= span.0 && *x <= span.1)
                }
            };
            Found { at, doubt: unsure || day.is_none(), day }
        })
        .collect()
}

/// The day a cell or a phrase holds.
pub fn read(text: &str, span: &(String, String), order: Option<Order>, lang: &str) -> (Option<String>, bool) {
    find(text, span, order, lang).into_iter().next().map_or((None, true), |f| (f.day, f.doubt))
}
