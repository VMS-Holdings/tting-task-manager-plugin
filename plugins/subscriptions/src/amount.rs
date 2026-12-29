//! Amounts and days inside what people write, and amounts in the smallest unit of a currency.
use crate::{day, words};
use chrono::{Duration, NaiveDate};
use serde_json::{Value, json};
use std::ops::Range;

pub const CURRENCIES: [&str; 7] = ["KRW", "JPY", "USD", "EUR", "GBP", "CNY", "BRL"];
/// Of the smallest unit.
pub const TOP: i64 = 1_000_000_000_000;

pub fn of_lang(lang: &str) -> &'static str {
    match lang {
        "ko" => "KRW",
        "ja" => "JPY",
        "zh-Hans" => "CNY",
        "es" | "fr" => "EUR",
        "pt-BR" => "BRL",
        _ => "USD",
    }
}

/// How amounts are read and written: the currency, and the language the person writes in.
#[derive(Clone, Debug)]
pub struct Money {
    pub cur: String,
    pub lang: String,
}

impl Money {
    pub fn places(&self) -> usize {
        if ["KRW", "JPY"].contains(&self.cur.as_str()) { 0 } else { 2 }
    }

    fn unit(&self) -> f64 {
        10f64.powi(self.places() as i32)
    }

    /// `12.5` as `1250`. `None` when the currency has no such amount.
    pub fn minor(&self, v: f64) -> Option<i64> {
        let n = v * self.unit();
        (n.is_finite() && (n - n.round()).abs() < 1e-6 * n.abs().max(1.0) && n.abs() <= TOP as f64).then(|| n.round() as i64)
    }

    /// The usual notation, for an assistant.
    pub fn plain(&self, minor: i64) -> Value {
        if self.places() == 0 { json!(minor) } else { json!(minor as f64 / self.unit()) }
    }

    /// `14,200원`, `12.30 USD`: for a card.
    pub fn show(&self, minor: i64) -> String {
        let text = format!("{:.*}", self.places(), minor.unsigned_abs() as f64 / self.unit());
        let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
        let (group, point) = match self.lang.as_str() {
            "es" | "pt-BR" => (".", ","),
            "fr" => ("\u{202f}", ","),
            _ => (",", "."),
        };
        let mut out = String::from(if minor < 0 { "-" } else { "" });
        for (n, d) in whole.chars().enumerate() {
            if n > 0 && (whole.len() - n).is_multiple_of(3) {
                out.push_str(group);
            }
            out.push(d);
        }
        if !part.is_empty() {
            out = format!("{out}{point}{part}");
        }
        if self.lang == "ko" && self.cur == "KRW" { format!("{out}원") } else { format!("{out} {}", self.cur) }
    }

    /// An amount a person typed into its own box. No sign, nothing else around it.
    pub fn typed(&self, s: &str) -> Option<i64> {
        let chars: Vec<char> = s.chars().collect();
        let [one] = &read(s, &self.lang, false).amounts[..] else { return None };
        let bare = chars.iter().enumerate().all(|(i, c)| one.at.contains(&i) || c.is_whitespace());
        bare.then(|| self.minor(one.value)).flatten()
    }

    /// Sample amounts and limits are written in won.
    pub fn of_won(&self, won: i64) -> i64 {
        match self.cur.as_str() {
            "KRW" => won,
            "CNY" | "BRL" => won / 2,
            _ => won / 10,
        }
    }

    /// What is written as an amount, with its currency. Numbers of something else are left out.
    pub fn prices(&self, scan: &Scan) -> Vec<Price> {
        let of = |f: &Found| {
            let own = Money { cur: self.currency(f.cur).into(), lang: self.lang.clone() };
            let money = match f.kind {
                Kind::Count => false,
                Kind::Bare => own.places() > 0 || f.digits >= 3,
                Kind::Cents => own.places() > 0,
                Kind::Grouped | Kind::Named => true,
            };
            let minor = own.minor(f.value).filter(|n| money && f.digits < 13 && *n >= 0)?;
            Some(Price { at: f.at.clone(), minor, kind: f.kind, named: f.cur.is_some(), odd: f.cur == Some(""), minus: f.minus, cur: own.cur })
        };
        scan.amounts.iter().filter_map(of).collect()
    }

    /// The currency a sign stands for. A sign of a currency that is not kept, or no sign, is the own one.
    pub fn currency(&self, sign: Option<&'static str>) -> &str {
        match sign {
            Some("¥") if ["JPY", "CNY"].contains(&self.cur.as_str()) => &self.cur,
            Some("¥") => if self.lang == "zh-Hans" { "CNY" } else { "JPY" },
            Some("") | None => &self.cur,
            Some(code) => code,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Price {
    pub at: Range<usize>,
    pub minor: i64,
    pub cur: String,
    pub kind: Kind,
    /// Its currency is written.
    pub named: bool,
    /// Written in a currency that is not kept here.
    pub odd: bool,
    pub minus: bool,
}

/// How much a number looks like money, from the least.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// A number of something, a year, a code.
    Count,
    Bare,
    /// A thousands separator, or `만`.
    Grouped,
    Cents,
    Named,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Letters of the text, with the money sign.
    pub at: Range<usize>,
    pub value: f64,
    /// A code of `CURRENCIES`, `¥` for either of the two, empty for one that is not kept here.
    pub cur: Option<&'static str>,
    pub kind: Kind,
    pub minus: bool,
    digits: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum When {
    Date { year: Option<i32>, month: u32, day: u32 },
    /// `오늘`, `내일`, `어제`.
    Off(i64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    pub at: Range<usize>,
    pub when: When,
}

impl Day {
    pub fn date(&self, today: NaiveDate, ahead: bool) -> Option<NaiveDate> {
        match self.when {
            When::Date { year: Some(y), month, day } => NaiveDate::from_ymd_opt(y, month, day),
            When::Date { year: None, month, day } if ahead => day::coming(today, month, day),
            When::Date { year: None, month, day } => day::nearest(today, month, day),
            When::Off(n) => today.checked_add_signed(Duration::days(n)),
        }
    }
}

#[derive(Debug, Default)]
pub struct Scan {
    pub amounts: Vec<Found>,
    pub days: Vec<Day>,
    /// Shaped like a day, but there is no such day.
    pub odd: Vec<Range<usize>>,
    pub times: Vec<Range<usize>>,
}

fn run(c: &[char], i: usize) -> usize {
    c[i.min(c.len())..].iter().take_while(|x| x.is_ascii_digit()).count()
}

fn int(c: &[char], i: usize, len: usize) -> u32 {
    c[i..i + len].iter().collect::<String>().parse().unwrap_or(u32::MAX)
}

fn is(c: &[char], i: usize, of: &str) -> bool {
    c.get(i).is_some_and(|x| of.contains(*x))
}

fn day_first(lang: &str) -> bool {
    ["es", "fr", "pt-BR"].contains(&lang)
}

fn real(year: Option<i32>, month: u32, day: u32) -> Option<When> {
    let y = year.unwrap_or(2024);
    ((2000..2100).contains(&y) && NaiveDate::from_ymd_opt(y, month, day).is_some()).then_some(When::Date { year, month, day })
}

/// `12/04`: the one above 12 is the day, else the language says.
fn pair(year: Option<i32>, a: u32, b: u32, lang: &str) -> Option<When> {
    let (month, day) = if a > 12 || (b <= 12 && day_first(lang)) { (b, a) } else { (a, b) };
    real(year, month, day)
}

fn month_word(low: &[char], i: usize, lang: &str) -> Option<(u32, usize)> {
    let own = [lang, "en"].into_iter().flat_map(|l| words::months(l).iter().zip(1..));
    let (m, end) = own.flat_map(|(names, m)| names.iter().filter_map(move |n| words::at(low, i, n).map(|(end, _)| (m, end)))).max_by_key(|f| f.1)?;
    Some((m, if is(low, end, ".") { end + 1 } else { end }))
}

/// `de 2026`, `, 2026`, ` 2026` after a day.
fn year_after(low: &[char], end: usize) -> Option<(i32, usize)> {
    let mut j = end;
    while is(low, j, " ,") {
        j += 1;
    }
    if let Some((next, _)) = words::at(low, j, "de").or(words::at(low, j, "del")) {
        j = next;
        while is(low, j, " ") {
            j += 1;
        }
    }
    (j > end && run(low, j) == 4 && low[j..].starts_with(&['2', '0'])).then(|| (int(low, j, 4) as i32, j + 4))
}

/// A day that starts at the number at `i`: where it ends, and the day unless there is none like it.
fn read_day(c: &[char], low: &[char], i: usize, lang: &str) -> Option<(usize, Option<When>)> {
    let first = run(c, i);
    let small = |j: usize| Some(run(c, j)).filter(|n| (1..=2).contains(n));
    let over = |end: usize| run(c, end) == 0 && !(is(c, end, "/") && run(c, end + 1) > 0);
    if first == 8 {
        let when = real(Some(int(c, i, 4) as i32), int(c, i + 4, 2), int(c, i + 6, 2))?;
        return Some((i + 8, Some(when)));
    }
    if first == 4 {
        let gap = |j: usize, marks: &str| is(c, j, marks).then(|| if is(c, j + 1, " ") && !is(c, j, "-/") { j + 2 } else { j + 1 });
        let m = gap(i + 4, "-./년年")?;
        let ml = small(m)?;
        let d = gap(m + ml, "-./월月")?;
        let dl = small(d)?;
        let end = if is(c, d + dl, "일日号") { d + dl + 1 } else { d + dl };
        return (run(c, end) == 0).then(|| (end, real(Some(int(c, i, 4) as i32), int(c, m, ml), int(c, d, dl))));
    }
    let al = small(i)?;
    let a = int(c, i, al);
    let next = i + al;
    if is(c, next, "월月") {
        let d = if is(c, next + 1, " ") { next + 2 } else { next + 1 };
        let dl = small(d)?;
        return is(c, d + dl, "일日号").then(|| (d + dl + 1, real(None, a, int(c, d, dl))));
    }
    if is(c, next, "/-.") {
        let b = next + 1;
        let bl = small(b)?;
        let (third, n) = (b + bl + 1, int(c, b, bl));
        if c.get(b + bl) == c.get(next) && [2, 4].contains(&run(c, third)) {
            let len = run(c, third);
            let y = int(c, third, len) as i32;
            let last = if len == 4 { Some(y) } else { (15..40).contains(&y).then_some(2000 + y) };
            let head = (len == 2 && (15..40).contains(&a)).then_some(2000 + a as i32);
            let by_end = || last.and_then(|y| pair(Some(y), a, n, lang));
            let by_head = || head.and_then(|h| real(Some(h), n, y as u32));
            let when = if ["ko", "ja", "zh-Hans"].contains(&lang) { by_head().or_else(by_end) } else { by_end().or_else(by_head) };
            if when.is_some() || is(c, next, "/") {
                return Some((third + len, when));
            }
        }
        let slash = is(c, next, "/");
        // `12.04 …` or `12-04 …` only opens a line of a statement.
        let opens = al == 2 && bl == 2 && c[..i].iter().all(|x| x.is_whitespace() || *x == '"') && (is(c, b + bl, " \t,;\"")) && c[b + bl..].iter().any(char::is_ascii_digit);
        if (slash && over(b + bl) && (a, n) != (24, 7)) || (!slash && opens) {
            let when = pair(None, a, n, lang);
            return (slash || when.is_some()).then_some((b + bl, when));
        }
        return None;
    }
    let mut j = next;
    let tail: String = low[j..].iter().take_while(|x| words::latin(**x) || "ºª".contains(**x)).collect();
    if ["st", "nd", "rd", "th", "er", "º", "ª"].contains(&tail.as_str()) {
        j += tail.chars().count();
    }
    let space = |mut j: usize| {
        while is(low, j, " -") {
            j += 1;
        }
        j
    };
    j = space(j);
    if let Some((end, _)) = words::at(low, j, "de").or(words::at(low, j, "of")) {
        j = space(end);
    }
    let (month, end) = month_word(low, j, lang)?;
    let (year, end) = year_after(low, end).map_or((None, end), |(y, e)| (Some(y), e));
    Some((end, real(year, month, a)))
}

/// A day that starts with a word: `Dec 4, 2026`, `내일`.
fn word_day(c: &[char], low: &[char], i: usize, lang: &str) -> Option<(usize, Option<When>)> {
    for (list, off) in [(words::TODAY, 0), (words::TOMORROW, 1), (words::YESTERDAY, -1)] {
        for (end, _) in list.iter().filter_map(|w| words::at(low, i, w)) {
            let inside = words::hangul(c[i]) && {
                let rest: String = c[end..].iter().take_while(|x| words::hangul(**x)).collect();
                (i > 0 && words::hangul(c[i - 1])) || !(rest.is_empty() || ["부터", "까지", "은", "는", "에", "도", "결제"].contains(&rest.as_str()))
            };
            if !inside {
                return Some((end, Some(When::Off(off))));
            }
        }
    }
    let (month, end) = month_word(low, i, lang)?;
    let d = end + low[end..].iter().take_while(|x| **x == ' ').count();
    let dl = Some(run(c, d)).filter(|n| (1..=2).contains(n) && !(is(c, d + n, ".,:") && run(c, d + n + 1) > 0))?;
    let mut end = d + dl;
    let tail: String = low[end..].iter().take_while(|x| words::latin(**x) || **x == 'º').collect();
    match tail.as_str() {
        "" => {}
        "st" | "nd" | "rd" | "th" | "er" | "º" => end += tail.chars().count(),
        _ => return None,
    }
    let (year, end) = year_after(low, end).map_or((None, end), |(y, e)| (Some(y), e));
    Some((end, real(year, month, int(c, d, dl))))
}

fn read_clock(c: &[char], i: usize) -> Option<usize> {
    let h = run(c, i);
    if !is(c, i + h, ":") || run(c, i + h + 1) != 2 {
        return None;
    }
    let end = i + h + 3;
    day::read_time(&c[i..end].iter().collect::<String>())?;
    Some(if is(c, end, ":") && run(c, end + 1) == 2 { end + 3 } else { end })
}

struct Number {
    value: f64,
    end: usize,
    digits: usize,
    grouped: bool,
    cents: bool,
}

/// `15000`, `15,000`, `1.234,56`, `1 234,56`.
fn read_number(c: &[char], i: usize, lang: &str) -> Number {
    let head = run(c, i);
    let mut end = i + head;
    let mut text: String = c[i..end].iter().collect();
    let mut sep = None;
    if head <= 3 && c[i] != '0' {
        for s in [',', '.', '\u{202f}', '\u{a0}', ' '] {
            let mut j = end;
            let mut groups = 0;
            while c.get(j) == Some(&s) && run(c, j + 1) == 3 {
                j += 4;
                groups += 1;
            }
            let fits = match s {
                '.' => groups > 1 || (groups == 1 && ["es", "pt-BR"].contains(&lang)),
                ' ' => groups > 0 && lang == "fr",
                _ => groups > 0,
            };
            if fits {
                text = c[i..j].iter().filter(|x| x.is_ascii_digit()).collect();
                end = j;
                sep = Some(s);
                break;
            }
        }
    }
    let digits = text.len();
    let part = run(c, end + 1);
    let point = c.get(end).copied().filter(|p| Some(*p) != sep);
    let mut cents = false;
    if (point == Some('.') && (1..=3).contains(&part)) || (point == Some(',') && day_first(lang) && (1..=2).contains(&part)) {
        text.push('.');
        text.extend(&c[end + 1..end + 1 + part]);
        end += 1 + part;
        cents = part == 2;
    }
    Number { value: text.parse().unwrap_or(0.0), end, digits, grouped: sep.is_some(), cents }
}

fn scale(x: char) -> Option<f64> {
    match x {
        '백' | '百' => Some(1e2),
        '천' | '千' => Some(1e3),
        '만' | '万' | '萬' => Some(1e4),
        '억' | '億' | '亿' => Some(1e8),
        _ => None,
    }
}

/// Longer ones first where one starts another.
const SIGNS: [(&str, &str); 29] = [
    ("r$", "BRL"), ("us$", "USD"), ("cn¥", "CNY"), ("jp¥", "JPY"), ("₩", "KRW"), ("$", "USD"), ("€", "EUR"), ("£", "GBP"), ("¥", "¥"), //
    ("美元", "USD"), ("日元", "JPY"), ("韩元", "KRW"), ("欧元", "EUR"), ("英镑", "GBP"), ("人民币", "CNY"), ("人民元", "CNY"), ("雷亚尔", "BRL"), //
    ("ドル", "USD"), ("ユーロ", "EUR"), ("ウォン", "KRW"), ("ポンド", "GBP"), ("원", "KRW"), ("円", "JPY"), ("圓", "JPY"), ("元", "CNY"), ("块", "CNY"), ("圆", "CNY"), ("달러", "USD"), ("유로", "EUR"),
];
const NAMES: [(&str, &str); 31] = [
    ("krw", "KRW"), ("won", "KRW"), ("wones", "KRW"), ("jpy", "JPY"), ("yen", "JPY"), ("yenes", "JPY"), ("cny", "CNY"), ("rmb", "CNY"), ("yuan", "CNY"), ("yuanes", "CNY"), //
    ("usd", "USD"), ("dollar", "USD"), ("dollars", "USD"), ("bucks", "USD"), ("dolar", "USD"), ("dolares", "USD"), ("eur", "EUR"), ("euro", "EUR"), ("euros", "EUR"), //
    ("gbp", "GBP"), ("pound", "GBP"), ("pounds", "GBP"), ("libras", "GBP"), ("brl", "BRL"), ("real", "BRL"), ("reais", "BRL"), ("reales", "BRL"), //
    ("엔", "JPY"), ("위안", "CNY"), ("파운드", "GBP"), ("헤알", "BRL"),
];
/// Currencies that are not kept here. An amount in one of them must not pass for the main currency.
const OTHERS: [&str; 26] = [
    "CHF", "SEK", "NOK", "DKK", "CAD", "AUD", "NZD", "HKD", "TWD", "SGD", "INR", "MXN", "THB", "VND", "IDR", "PHP", "MYR", "TRY", "PLN", "CZK", "ILS", "ZAR", "RUB", "ARS", "CLP", "COP",
];
/// Numbers of these are not money.
const COUNTS: [&str; 60] = [
    "gb", "tb", "mb", "go", "to", "g", "kwh", "min", "h", "hrs", "x", "th", "st", "nd", "rd", "day", "days", "week", "weeks", "month", "months", "mo", "year", "years", "yr", "users", "seats", "people", "items", "songs", //
    "mes", "meses", "ano", "anos", "dias", "semanas", "mois", "jours", "semaines", "ans", "an", "usuarios", "personas", "pessoas", "기가", "테라", "메가", "개월", "달", "시간", "인", "명", "회", "건", "곡", "권", "호", "번", "분", "주",
];

fn sign(low: &[char], i: usize) -> Option<(usize, &'static str)> {
    SIGNS.iter().find(|(s, _)| s.chars().enumerate().all(|(n, x)| low.get(i + n) == Some(&x))).map(|(s, cur)| (i + s.chars().count(), *cur))
}

/// The money unit after a number: where it ends, and its currency.
fn unit_after(c: &[char], low: &[char], end: usize) -> Option<(usize, &'static str)> {
    let j = if is(c, end, " \u{a0}\u{202f}") { end + 1 } else { end };
    // `2,900 원더랜드` is a name after an amount.
    let stands = |to: usize| j == end || c.get(to).is_none_or(|x| !x.is_alphabetic() || "이을은의에씩으".contains(*x));
    if let Some(found) = sign(low, j).filter(|s| stands(s.0)) {
        return Some(found);
    }
    let code: String = c[j.min(c.len())..].iter().take_while(|x| x.is_alphabetic()).collect();
    if OTHERS.contains(&code.as_str()) {
        return Some((j + 3, ""));
    }
    NAMES.iter().find_map(|(n, cur)| words::at(low, j, n).filter(|(to, _)| !words::hangul(c[j]) || c.get(*to).is_none_or(|x| !words::hangul(*x) || "이을은의에씩으".contains(*x))).map(|(to, _)| (to, *cur)))
}

fn unit_before(c: &[char], low: &[char], i: usize) -> Option<(usize, &'static str)> {
    let j = if i > 0 && is(c, i - 1, " \u{a0}\u{202f}") { i - 1 } else { i };
    if j > 0 && is(c, j - 1, "₩$€£¥") {
        let letters = c[..j - 1].iter().rev().take_while(|x| x.is_ascii_uppercase()).count();
        return (1..=letters.min(2)).rev().chain([0]).find_map(|n| {
            let (end, cur) = sign(low, j - 1 - n)?;
            (end == j).then_some((j - 1 - n, cur))
        }).map(|(at, cur)| if (1..=2).contains(&letters) && at == j - 1 && c[j - 1] == '$' { (j - 1 - letters, "") } else { (at, cur) });
    }
    let len = c[..j].iter().rev().take_while(|x| x.is_ascii_alphabetic()).count();
    if len != 3 {
        return None;
    }
    if OTHERS.contains(&c[j - 3..j].iter().collect::<String>().as_str()) {
        return Some((j - 3, ""));
    }
    NAMES.iter().find(|(n, _)| n.chars().eq(low[j - 3..j].iter().copied())).map(|(_, cur)| (j - 3, *cur))
}

fn read_amount(c: &[char], low: &[char], i: usize, lang: &str) -> Found {
    let n = read_number(c, i, lang);
    let mut end = n.end;
    let (mut total, mut section, mut last) = (0.0, 0.0, Some(n.value));
    let mut scaled = false;
    // `3만5천`, `1만 5000원`: the number goes on while each part has a unit after it.
    while let Some(by) = c.get(end).copied().and_then(scale) {
        if by < 1e4 {
            section += last.take().unwrap_or(1.0) * by;
        } else {
            let part = section + last.take().unwrap_or(if section == 0.0 { 1.0 } else { 0.0 });
            total = if by > 1e4 { (total + part) * by } else { total + part * by };
            section = 0.0;
        }
        scaled = true;
        end += 1;
        let next = if is(c, end, " ") { end + 1 } else { end };
        if run(c, next) > 0 {
            let more = read_number(c, next, lang);
            let goes_on = c.get(more.end).copied().and_then(scale).is_some() || sign(low, more.end).is_some() || (next == end && more.digits >= 3);
            if goes_on {
                last = Some(more.value);
                end = more.end;
            }
        }
    }
    let mut value = total + section + last.unwrap_or(0.0);
    // `4K` is a picture size.
    let sized = [2.0, 4.0, 5.0, 8.0].contains(&n.value) && is(c, end, "K");
    if !scaled {
        let spaced = if is(c, end, " ") { end + 1 } else { end };
        let mil = if lang == "fr" { "mille" } else { "mil" };
        if !sized && let Some((to, _)) = words::at(low, end, "k") {
            (value, end, scaled) = (value * 1e3, to, true);
        } else if day_first(lang) && let Some((to, _)) = words::at(low, spaced, mil) {
            (value, end, scaled) = (value * 1e3, to, true);
        }
    }
    let after = unit_after(c, low, end);
    let before = unit_before(c, low, i);
    let start = before.map_or(i, |b| b.0);
    let spaced = if is(c, end, " -") { end + 1 } else { end };
    let counted = is(c, end, "년年号번番%회回개個个명")
        || sized
        || COUNTS.iter().any(|w| {
            let (from, digits) = if w.starts_with(words::hangul) { (end, 3) } else { (spaced, 4) };
            n.digits <= digits && words::at(low, from, w).is_some()
        });
    let code = i > 0 && (is(c, i - 1, "#*_/:") || c[i - 1].is_ascii_alphabetic()) || (is(c, end, "/:*") && run(c, end + 1) > 0);
    let kind = if before.or(after).is_some() {
        Kind::Named
    } else if n.cents && !is(c, end, "%") {
        Kind::Cents
    } else if (n.grouped || scaled) && !counted {
        Kind::Grouped
    } else if counted || code || (c[i] == '0' && n.digits > 1) {
        Kind::Count
    } else {
        Kind::Bare
    };
    let dash = |j: usize| is(c, j, "-−") && (j == 0 || !c[j - 1].is_alphanumeric());
    Found {
        at: start..after.map_or(end, |a| a.0),
        value,
        cur: before.or(after).map(|u| u.1),
        kind,
        minus: (start > 0 && dash(start - 1)) || (i > 0 && dash(i - 1)),
        digits: n.digits,
    }
}

pub fn scan(text: &str, lang: &str) -> Scan {
    read(text, lang, true)
}

fn read(text: &str, lang: &str, days: bool) -> Scan {
    let c: Vec<char> = text.chars().collect();
    let low = words::low(&c);
    let mut out = Scan::default();
    let mut i = 0;
    while i < c.len() {
        let digit = c[i].is_ascii_digit();
        let day = match digit {
            _ if !days => None,
            true => read_day(&c, &low, i, lang),
            false if c[i].is_alphabetic() => word_day(&c, &low, i, lang),
            false => None,
        };
        if let Some((end, when)) = day {
            match when {
                Some(when) => out.days.push(Day { at: i..end, when }),
                None => out.odd.push(i..end),
            }
            i = end;
        } else if !digit {
            i += 1;
        } else if let Some(end) = read_clock(&c, i) {
            out.times.push(i..end);
            i = end;
        } else {
            let a = read_amount(&c, &low, i, lang);
            i = a.at.end;
            out.amounts.push(a);
        }
    }
    if out.days.iter().any(|d| matches!(d.when, When::Date { .. })) {
        out.days.retain(|d| matches!(d.when, When::Date { .. }));
    }
    out
}

/// Full-width letters and digits as the usual ones, and no control characters.
pub fn tidy(text: &str) -> String {
    let usual = |x: char| match x {
        '￥' => '¥',
        '￦' => '₩',
        '！'..='～' if x != '～' => char::from_u32(x as u32 - 0xfee0).unwrap_or(x),
        '\u{3000}' => ' ',
        '\t' => '\t',
        x if x.is_control() || ('\u{200b}'..='\u{200f}').contains(&x) || x == '\u{feff}' => ' ',
        x => x,
    };
    text.chars().map(usual).collect::<String>().trim().to_string()
}

const HIDDEN: &str = "****";

/// Hides what looks like a card, account or phone number, and mail addresses. Days stay.
pub fn mask(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let low = words::low(&c);
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if let Some(end) = mail(&c, i).or_else(|| number(&c, &low, i)) {
            out.push_str(HIDDEN);
            i = end;
            continue;
        }
        // The rest of a word or number is taken whole, so that nothing is found from its middle.
        let len = match c[i] {
            x if x.is_ascii_digit() => read_day(&c, &low, i, "en").map_or(run(&c, i), |d| d.0.max(i + 1) - i),
            _ => 1,
        };
        out.extend(&c[i..i + len]);
        i += len;
    }
    out
}

fn mail(c: &[char], i: usize) -> Option<usize> {
    let part = |x: &char| x.is_ascii_alphanumeric() || "._%+-*".contains(*x);
    if !part(&c[i]) || (i > 0 && part(&c[i - 1])) {
        return None;
    }
    let at = i + c[i..].iter().take_while(|x| part(x)).count();
    let end = at + 1 + c.get(at + 1..)?.iter().take_while(|x| part(x)).count();
    (c.get(at) == Some(&'@') && end > at + 1).then_some(end)
}

fn number(c: &[char], low: &[char], i: usize) -> Option<usize> {
    if !(c[i].is_ascii_digit() || is(c, i, "*(+")) {
        return None;
    }
    let half = c[i..].iter().take_while(|x| x.is_ascii_digit() || "*-xX".contains(**x)).count();
    let part = &c[i..i + half];
    if half >= 8 && part.iter().any(|x| "*xX".contains(*x)) && part.iter().filter(|x| x.is_ascii_digit()).count() >= 4 {
        return Some(i + half);
    }
    let i = if is(c, i, "(+") { i + 1 } else { i };
    let len = run(c, i);
    if len >= 10 {
        return Some(i + len);
    }
    let groups = |sep: &str| {
        let (mut end, mut sizes) = (i + len, vec![len]);
        while is(c, end, sep) && run(c, end + 1) > 0 {
            sizes.push(run(c, end + 1));
            end += 1 + run(c, end + 1);
        }
        (end, sizes)
    };
    if len == 0 {
        return None;
    }
    let (end, sizes) = groups("-");
    if sizes.len() >= 3 && !read_day(c, low, i, "en").is_some_and(|d| d.0 == end && d.1.is_some()) {
        return Some(end);
    }
    let (end, sizes) = groups(" -.");
    let fours = sizes.iter().take_while(|n| **n == 4).count();
    if fours >= 4 {
        return Some(i + fours * 5 - 1);
    }
    let phone = (c[i] == '0' || (i > 0 && c[i - 1] == '+')) && sizes.len() >= 3 && sizes.iter().all(|n| (1..=4).contains(n)) && (9..=13).contains(&sizes.iter().sum::<usize>());
    if (phone || sizes[..] == [4, 6, 5]) && read_day(c, low, i, "en").is_none() {
        return Some(end);
    }
    // `(02) 123-4567`
    if is(c, i + len, ")") && len <= 4 {
        let j = if is(c, i + len + 1, " ") { i + len + 2 } else { i + len + 1 };
        let k = j + run(c, j);
        if (3..=4).contains(&run(c, j)) && is(c, k, "- ") && run(c, k + 1) == 4 {
            return Some(k + 5);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(text: &str, lang: &str) -> Vec<f64> {
        scan(text, lang).amounts.iter().map(|a| a.value).collect()
    }

    #[test]
    fn reads_the_ways_people_write_amounts() {
        for (text, lang, v) in [
            ("커피 15000", "ko", 15000.0),
            ("커피 15,000원", "ko", 15000.0),
            ("저녁 3만", "ko", 30000.0),
            ("택시 1.5만", "ko", 15000.0),
            ("장보기 3만5천", "ko", 35000.0),
            ("장보기 3만 5천원", "ko", 35000.0),
            ("장보기 3만5000원", "ko", 35000.0),
            ("월급 250만원", "ko", 2_500_000.0),
            ("보증금 1억2천만원", "ko", 120_000_000.0),
            ("rent 1.2k", "en", 1200.0),
            ("coffee $4.50", "en", 4.5),
            ("lunch 1,234.56", "en", 1234.56),
            ("cena 1.234,56 €", "es", 1234.56),
            ("alquiler 15 mil", "es", 15000.0),
            ("loyer 1 234,50 €", "fr", 1234.5),
            ("給料 25万円", "ja", 250_000.0),
            ("午饭 3千", "zh-Hans", 3000.0),
        ] {
            assert_eq!(values(text, lang), [v], "{text}");
        }
        assert_eq!(values("15000,14000", "ko"), [15000.0, 14000.0]);
        assert_eq!(values("커피 4000,점심 9,000", "ko"), [4000.0, 9000.0]);
    }

    #[test]
    fn keeps_days_and_times_apart_from_amounts() {
        let s = scan("승인 23,500원 12/20 18:20 별마트 누적 412,000원", "ko");
        assert_eq!(s.amounts.iter().map(|a| a.value).collect::<Vec<_>>(), [23500.0, 412000.0]);
        assert_eq!((s.days.len(), s.times.len()), (1, 1));
        let today = day::read("2026-01-05").unwrap();
        for text in ["2026-12-20", "2026.12.20", "2026년 12월 20일", "12월 20일", "20261220", "12/20", "26/12/20"] {
            let s = scan(text, "ko");
            assert_eq!((s.amounts.len(), s.days.len()), (0, 1), "{text}");
            assert_eq!(s.days[0].date(today, true), day::read("2026-12-20"), "{text}");
        }
        assert_eq!(scan("12/20", "ko").days[0].date(today, false), day::read("2025-12-20"));
        assert_eq!((scan("2/30", "ko").days.len(), scan("2/30", "ko").odd.len(), scan("2/29", "ko").days.len()), (0, 1, 1));
    }

    #[test]
    fn knows_the_currency() {
        let money = |cur: &str, lang: &str| Money { cur: cur.into(), lang: lang.into() };
        for (text, lang, own, cur, minor) in [
            ("USD 20.00", "ko", "KRW", "USD", 2000), ("$20", "ko", "KRW", "USD", 2000), ("29,400원", "ko", "USD", "KRW", 29400), ("20달러", "ko", "KRW", "USD", 2000),
            ("1,490엔", "ko", "KRW", "JPY", 1490), ("¥500", "ja", "JPY", "JPY", 500), ("¥5.50", "zh-Hans", "CNY", "CNY", 550), ("20美元", "zh-Hans", "CNY", "USD", 2000),
            ("300日元", "zh-Hans", "CNY", "JPY", 300), ("20ドル", "ja", "JPY", "USD", 2000), ("17,00 €", "es", "EUR", "EUR", 1700), ("R$17,00", "pt-BR", "BRL", "BRL", 1700),
            ("£9.99", "en", "USD", "GBP", 999), ("20.00 EUR", "en", "USD", "EUR", 2000), ("20 dólares", "es", "EUR", "USD", 2000), ("17.00", "en", "USD", "USD", 1700),
        ] {
            let found = money(own, lang).prices(&scan(text, lang));
            assert_eq!(found.iter().map(|p| (p.cur.as_str(), p.minor, p.odd)).collect::<Vec<_>>(), [(cur, minor, false)], "{text}");
        }
        for text in ["SEK 99", "CA$20", "NT$300", "99 CHF"] {
            assert!(money("USD", "en").prices(&scan(text, "en"))[0].odd, "{text}");
        }
        for text in ["200기가", "2,900% ", "3개월", "#1234", "10회", "4K"] {
            assert_eq!(money("KRW", "ko").prices(&scan(text, "ko")).len(), 0, "{text}");
        }
    }

    #[test]
    fn takes_a_typed_amount_only_when_it_is_whole() {
        let money = |cur: &str, lang: &str| Money { cur: cur.into(), lang: lang.into() };
        let won = money("KRW", "ko");
        for (text, v) in [("12,000", Some(12000)), ("3만5천", Some(35000)), (" 500원 ", Some(500)), ("-500", None), ("12.5", None), ("커피", None), ("1 2", None), ("", None)] {
            assert_eq!(won.typed(text), v, "{text}");
        }
        assert_eq!(money("USD", "en").typed("12.50"), Some(1250));
        assert_eq!(money("EUR", "es").typed("1.234,5"), Some(123450));
        assert_eq!(money("EUR", "fr").typed("1\u{202f}234,50"), Some(123450));
        assert_eq!(money("USD", "en").typed("12.505"), None);
        assert_eq!(money("USD", "en").show(-123456), "-1,234.56 USD");
        assert_eq!(won.show(14200), "14,200원");
    }

    #[test]
    fn hides_card_and_account_numbers_but_not_days() {
        assert_eq!(mask("계좌 110-234-567890 로 5,000원"), "계좌 **** 로 5,000원");
        assert_eq!(mask("1234 5678 1234 5678 승인"), "**** 승인");
        assert_eq!(mask("승인번호 1234567890"), "승인번호 ****");
        for text in ["2026-12-20 커피 4000원", "20261220 커피", "12/20 18:20 커피 1,234,567원", "04-12-2026 café 5.00", "26-12-20 커피", "1588-1234 커피"] {
            assert_eq!(mask(text), text);
        }
        for (text, hidden) in [
            ("010-1234-5678", "****"), ("010 1234 5678 로", "**** 로"), ("+82 10-1234-5678", "****"), ("(02) 123-4567", "****"), ("06 12 34 56 78", "****"), ("5123-45**-****-7890 승인", "**** 승인"),
            ("3782 822463 10005", "****"), ("me.too+1@example.co.kr 앞", "**** 앞"), ("(a@b.com)", "(****)"), ("1234567890123456", "****"),
        ] {
            assert_eq!(mask(text), hidden, "{text}");
        }
    }
}
