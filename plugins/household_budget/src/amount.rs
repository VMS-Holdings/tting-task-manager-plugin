//! Amounts and days inside what people write, and amounts in the smallest unit of a currency.
use crate::day;
use chrono::NaiveDate;
use serde_json::{Value, json};
use std::ops::Range;

pub const CURRENCIES: [&str; 6] = ["KRW", "JPY", "USD", "EUR", "CNY", "BRL"];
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
        let [one] = &scan(s, &self.lang).amounts[..] else { return None };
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

    /// The amounts of a line that look like money, in the smallest unit.
    pub fn likely(&self, scan: &Scan) -> Vec<Found> {
        let any_sure = scan.amounts.iter().any(|a| a.sure);
        let weak = |a: &Found| if self.places() == 0 { a.digits >= 3 && !a.counted } else { !a.counted && !a.lettered && !any_sure };
        scan.amounts.iter().filter(|a| a.sure || weak(a)).cloned().collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Letters of the text, with the money sign.
    pub at: Range<usize>,
    pub value: f64,
    /// Written as money: a unit, a thousands separator, or `만`.
    pub sure: bool,
    digits: usize,
    /// A year or a number of something.
    counted: bool,
    lettered: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    pub at: Range<usize>,
    pub year: Option<i32>,
    pub month: u32,
    pub day: u32,
}

impl Day {
    pub fn date(&self, today: NaiveDate) -> Option<NaiveDate> {
        match self.year {
            Some(y) => day::read(&format!("{y:04}-{:02}-{:02}", self.month, self.day)),
            None => day::nearest(today, self.month, self.day),
        }
    }
}

#[derive(Debug, Default)]
pub struct Scan {
    pub amounts: Vec<Found>,
    pub days: Vec<Day>,
    pub times: Vec<(Range<usize>, String)>,
}

fn run(c: &[char], i: usize) -> usize {
    c[i.min(c.len())..].iter().take_while(|x| x.is_ascii_digit()).count()
}

fn int(c: &[char], i: usize, len: usize) -> f64 {
    c[i..i + len].iter().collect::<String>().parse().unwrap_or(f64::MAX)
}

fn is(c: &[char], i: usize, of: &str) -> bool {
    c.get(i).is_some_and(|x| of.contains(*x))
}

/// `12월 20일`, `12/20`, `2026-12-20`.
fn read_day(c: &[char], i: usize, lang: &str) -> Option<Day> {
    let gap = |j: usize, sep: &str| (is(c, j, sep)).then(|| if is(c, j, "년年월月") && is(c, j + 1, " ") { j + 2 } else { j + 1 });
    let small = |j: usize| Some(run(c, j)).filter(|n| (1..=2).contains(n));
    let closed = |j: usize| if is(c, j, "일日") { j + 1 } else { j };
    let first = run(c, i);
    if first == 4 {
        let m = gap(i + 4, "-./년年")?;
        let ml = small(m)?;
        let d = gap(m + ml, "-./월月")?;
        let dl = small(d)?;
        return Some(Day { at: i..closed(d + dl), year: Some(int(c, i, 4) as i32), month: int(c, m, ml) as u32, day: int(c, d, dl) as u32 });
    }
    let al = small(i)?;
    let b = gap(i + al, "/월月")?;
    let bl = small(b)?;
    let slash = is(c, i + al, "/");
    let (mut month, mut day) = (int(c, i, al) as u32, int(c, b, bl) as u32);
    if slash && ["es", "fr", "pt-BR"].contains(&lang) {
        (month, day) = (day, month);
    }
    let mut end = closed(b + bl);
    let mut year = None;
    if slash && is(c, end, "/") && [2, 4].contains(&run(c, end + 1)) {
        let len = run(c, end + 1);
        year = Some(int(c, end + 1, len) as i32 + if len == 2 { 2000 } else { 0 });
        end += 1 + len;
    }
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then_some(Day { at: i..end, year, month, day })
}

fn read_clock(c: &[char], i: usize) -> Option<(Range<usize>, String)> {
    let h = run(c, i);
    if !is(c, i + h, ":") || run(c, i + h + 1) != 2 {
        return None;
    }
    let mut end = i + h + 3;
    let time = day::read_time(&c[i..end].iter().collect::<String>())?;
    if is(c, end, ":") && run(c, end + 1) == 2 {
        end += 3;
    }
    Some((i..end, time))
}

struct Number {
    value: f64,
    end: usize,
    digits: usize,
    grouped: bool,
}

/// `15000`, `15,000`, `1.234,56`, `1 234,56`.
fn read_number(c: &[char], i: usize, lang: &str) -> Number {
    let comma_decimals = ["es", "fr", "pt-BR"].contains(&lang);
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
    if (point == Some('.') && (1..=3).contains(&part)) || (point == Some(',') && comma_decimals && (1..=2).contains(&part)) {
        text.push('.');
        text.extend(&c[end + 1..end + 1 + part]);
        end += 1 + part;
    }
    Number { value: text.parse().unwrap_or(0.0), end, digits, grouped: sep.is_some() }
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

const SIGNS: &str = "₩$€¥￥";
const UNITS: &str = "원円圓元块圆₩$€¥￥";
const NAMES: [&str; 26] = [
    "krw", "won", "jpy", "yen", "cny", "rmb", "yuan", "usd", "dollar", "dollars", "buck", "bucks", "eur", "euro", "euros", "brl", "real", "reais",
    "r$", "dólar", "dólares", "wones", "yenes", "yuanes", "reales", "달러",
];

fn word(c: &[char], i: usize) -> String {
    c[i.min(c.len())..].iter().take_while(|x| x.is_alphabetic() || **x == '$').collect::<String>().to_lowercase()
}

/// Where the money unit after a number ends.
fn unit_after(c: &[char], end: usize) -> Option<usize> {
    let j = if is(c, end, " \u{a0}\u{202f}") { end + 1 } else { end };
    if is(c, j, UNITS) {
        return Some(j + 1);
    }
    let w = word(c, j);
    NAMES.contains(&w.as_str()).then(|| j + w.chars().count())
}

fn unit_before(c: &[char], i: usize) -> Option<usize> {
    let j = if i > 0 && is(c, i - 1, " \u{a0}\u{202f}") { i - 1 } else { i };
    if j > 0 && is(c, j - 1, SIGNS) {
        let letters = c[..j - 1].iter().rev().take_while(|x| x.is_ascii_uppercase()).count().min(2);
        return Some(j - 1 - letters);
    }
    let len = c[..j].iter().rev().take_while(|x| x.is_ascii_alphabetic()).count();
    (len == 3 && NAMES.contains(&word(&c[..j], j - 3).as_str())).then(|| j - 3)
}

fn read_amount(c: &[char], i: usize, lang: &str) -> Found {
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
            let goes_on = c.get(more.end).copied().and_then(scale).is_some() || is(c, more.end, UNITS) || (next == end && more.digits >= 3);
            if goes_on {
                last = Some(more.value);
                end = more.end;
            }
        }
    }
    let mut value = total + section + last.unwrap_or(0.0);
    if !scaled {
        let spaced = if is(c, end, " ") { end + 1 } else { end };
        let w = word(c, spaced);
        if ["k"].contains(&word(c, end).as_str()) {
            (value, end, scaled) = (value * 1e3, end + 1, true);
        } else if (["es", "pt-BR"].contains(&lang) && w == "mil") || (lang == "fr" && w == "mille") {
            (value, end, scaled) = (value * 1e3, spaced + w.len(), true);
        }
    }
    let (before, after) = (unit_before(c, i), unit_after(c, end));
    let sure = n.grouped || scaled || before.is_some() || after.is_some();
    let next = c.get(end).copied();
    Found {
        at: before.unwrap_or(i)..after.unwrap_or(end),
        value,
        sure,
        digits: n.digits,
        counted: next.is_some_and(|x| "년年号번番%".contains(x)),
        lettered: next.is_some_and(char::is_alphabetic),
    }
}

pub fn scan(text: &str, lang: &str) -> Scan {
    let c: Vec<char> = text.chars().collect();
    let mut out = Scan::default();
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_digit() {
            i += 1;
        } else if let Some(d) = read_day(&c, i, lang) {
            i = d.at.end;
            out.days.push(d);
        } else if let Some(t) = read_clock(&c, i) {
            i = t.0.end;
            out.times.push(t);
        } else {
            let a = read_amount(&c, i, lang);
            i = a.at.end;
            out.amounts.push(a);
        }
    }
    out
}

/// Hides what looks like a card or account number: three or more groups joined by `-`, four groups of four, or ten digits in a row.
pub fn mask(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_digit() {
            out.push(c[i]);
            i += 1;
            continue;
        }
        let joined = |sep: char| {
            let (mut end, mut groups, mut fours) = (i + run(&c, i), 1, run(&c, i) == 4);
            while c.get(end) == Some(&sep) && run(&c, end + 1) > 0 {
                fours &= run(&c, end + 1) == 4;
                end += 1 + run(&c, end + 1);
                groups += 1;
            }
            (end, groups, fours)
        };
        let ((end, groups, _), (spaced, four, fours)) = (joined('-'), joined(' '));
        let len = run(&c, i);
        let day = groups == 3 && read_day(&c, i, "en").is_some_and(|d| d.at.end == end);
        if groups >= 3 && !day {
            out.push_str("****");
            i = end;
        } else if four == 4 && fours {
            out.push_str("****");
            i = spaced;
        } else if len >= 10 {
            out.push_str("****");
            i += len;
        } else {
            let end = if day { end } else { i + len };
            out.extend(&c[i..end]);
            i = end;
        }
    }
    out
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
        assert_eq!((s.days[0].month, s.days[0].day, s.times[0].1.as_str()), (12, 20, "18:20"));
        for text in ["2026-12-20", "2026.12.20", "2026년 12월 20일", "12월 20일"] {
            let s = scan(text, "ko");
            assert_eq!((s.amounts.len(), s.days.len()), (0, 1), "{text}");
        }
        assert_eq!(scan("20/12 cena 30 €", "es").days[0].month, 12);
        let today = day::read("2026-01-05").unwrap();
        assert_eq!(scan("12/20", "ko").days[0].date(today), day::read("2025-12-20"));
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
        assert_eq!(mask("2026-12-20 커피 4000원"), "2026-12-20 커피 4000원");
    }
}
