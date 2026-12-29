//! Won, months and years inside what people write, and the numbers that must not leave the computer.
use crate::day::YEAR;
use crate::rules::Words;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Is {
    /// `sure`: written as money, with a unit, a thousands separator or `만`.
    Won { value: i64, sure: bool, neg: bool },
    Month(i64),
    /// `12개월`: how many months.
    Months(i64),
    Year(i64),
    /// The year someone was born.
    Born(i64),
    Percent,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    /// Letters of the text, with the sign and the unit.
    pub at: Range<usize>,
    pub is: Is,
}

fn run(c: &[char], i: usize) -> usize {
    c[i.min(c.len())..].iter().take_while(|x| x.is_ascii_digit()).count()
}

fn int(c: &[char], i: usize, len: usize) -> i64 {
    c[i..i + len].iter().collect::<String>().parse().unwrap_or(i64::MAX)
}

fn is(c: &[char], i: usize, of: &str) -> bool {
    c.get(i).is_some_and(|x| of.contains(*x))
}

const SPACES: &str = " \u{a0}\u{202f}\u{3000}";
const YEAR_SIGN: &str = "년年";
const DASHES: &str = "~-–〜～";

fn skip(c: &[char], i: usize) -> usize {
    if is(c, i, SPACES) { i + 1 } else { i }
}

/// Full-width digits and signs as plain ones, letter for letter.
pub fn plain(text: &str) -> Vec<char> {
    text.chars().map(|x| if ('！'..='～').contains(&x) { char::from_u32(x as u32 - 0xfee0).unwrap_or(x) } else { x }).collect()
}

/// A number in millionths, so `1.2억` stays whole. Longer numbers than 18 digits stop there: they are over any limit here.
struct Number {
    micro: i128,
    end: usize,
    digits: usize,
    grouped: bool,
}
const MICRO: i128 = 1_000_000;

fn scale(x: char) -> Option<i128> {
    Some(match x {
        '십' | '十' => 10,
        '백' | '百' => 100,
        '천' | '千' => 1_000,
        '만' | '万' | '萬' => 10_000,
        '억' | '億' | '亿' => 100_000_000,
        _ => return None,
    })
}

/// `50000`, `382,000`, `1.234.567`, `1 234 567` in French, `1.2`.
fn read_number(c: &[char], i: usize, lang: &str) -> Number {
    let head = run(c, i);
    let mut end = i + head;
    let mut text: String = c[i..end].iter().collect();
    let mut grouped = false;
    if head <= 3 && c[i] != '0' {
        for sep in [',', '.', '\u{202f}', '\u{a0}', ' '] {
            let (mut j, mut groups) = (end, 0);
            while c.get(j) == Some(&sep) && run(c, j + 1) == 3 {
                j += 4;
                groups += 1;
            }
            let fits = match sep {
                // Won has no decimals, so three digits after one point are thousands too, but `1.234만` is not.
                '.' => groups > 1 || (groups == 1 && c.get(j).copied().and_then(scale).is_none()),
                ' ' => groups > 0 && lang == "fr" && !(is(c, j, ",.") && run(c, j + 1) > 0),
                _ => groups > 0,
            };
            if fits {
                text = c[i..j].iter().filter(|x| x.is_ascii_digit()).collect();
                (end, grouped) = (j, true);
                break;
            }
        }
    }
    let digits = text.len();
    let mut micro = if digits > 18 { 10i128.pow(18) } else { text.parse::<i128>().unwrap_or(0) } * MICRO;
    let part = run(c, end + 1);
    if part > 0 && (is(c, end, ".") || (is(c, end, ",") && part != 3)) {
        let shown: String = (0..6).map(|n| if n < part { c[end + 1 + n] } else { '0' }).collect();
        micro += shown.parse::<i128>().unwrap_or(0);
        end += 1 + part;
    }
    Number { micro, end, digits, grouped }
}

fn word(c: &[char], i: usize) -> String {
    c[i.min(c.len())..].iter().take_while(|x| x.is_alphabetic()).collect::<String>().to_lowercase()
}

const WON: [&str; 4] = ["krw", "won", "wons", "wones"];
const WON_CJK: [&str; 4] = ["ウォン", "韩元", "韓元", "韩币"];
const FOREIGN: [&str; 18] = ["달러", "엔", "유로", "위안", "ドル", "円", "ユーロ", "元", "美元", "日元", "usd", "dollar", "dollars", "dólares", "eur", "euro", "euros", "yen"];

/// Where the won unit after a number ends.
fn won_after(c: &[char], end: usize) -> Option<usize> {
    let j = skip(c, end);
    // `50000 원천징수` and `원금` are words of their own.
    if (is(c, j, "원") && !is(c, j + 1, "금천")) || (is(c, j, "₩") && run(c, j + 1) == 0) {
        return Some(j + 1);
    }
    let w = word(c, j);
    WON.contains(&w.as_str()).then_some(j + w.chars().count()).or_else(|| WON_CJK.iter().find(|x| w.starts_with(**x)).map(|x| j + x.chars().count()))
}

fn won_before(c: &[char], i: usize) -> Option<usize> {
    let j = if i > 0 && is(c, i - 1, SPACES) { i - 1 } else { i };
    if j > 0 && c[j - 1] == '₩' {
        return Some(j - 1);
    }
    let krw = j >= 3 && word(&c[..j], j - 3) == "krw" && (j == 3 || !c[j - 4].is_alphabetic());
    krw.then(|| j - 3)
}

fn is_foreign(c: &[char], i: usize, end: usize) -> bool {
    let w = word(c, skip(c, end));
    let before = if i > 0 && is(c, i - 1, SPACES) { i - 1 } else { i };
    (before > 0 && is(c, before - 1, "$€£¥")) || is(c, skip(c, end), "$€£¥") || FOREIGN.contains(&w.as_str())
}

/// The thousands and millions of languages that write them as words, and where the word ends.
fn latin_scale(c: &[char], end: usize) -> Option<(i128, usize)> {
    if is(c, end, "kKM") && !c.get(end + 1).is_some_and(|x| x.is_alphanumeric()) {
        return Some((if c[end] == 'M' { 1_000_000 } else { 1_000 }, end + 1));
    }
    let at = skip(c, end);
    let w = word(c, at);
    let by = match w.as_str() {
        "mil" | "mille" | "thousand" => 1_000,
        "million" | "millions" | "millón" | "millon" | "millones" | "milhão" | "milhao" | "milhões" | "milhoes" => 1_000_000,
        _ => return None,
    };
    Some((by, at + w.chars().count()))
}

fn read_won(c: &[char], i: usize, lang: &str) -> Token {
    let n = read_number(c, i, lang);
    let mut end = n.end;
    let (mut total, mut section, mut last) = (0i128, 0i128, Some(n.micro));
    let mut scaled = false;
    // `38만 2천원`, `3억 5천만`: the number goes on while each part has a unit after it.
    while let Some(by) = c.get(end).copied().and_then(scale) {
        if by < 10_000 {
            section = section.saturating_add(last.take().unwrap_or(MICRO).saturating_mul(by));
        } else {
            let part = section.saturating_add(last.take().unwrap_or(if section == 0 { MICRO } else { 0 }));
            total = if by > 10_000 { total.saturating_add(part).saturating_mul(by) } else { total.saturating_add(part.saturating_mul(by)) };
            section = 0;
        }
        scaled = true;
        end += 1;
        let next = skip(c, end);
        if run(c, next) > 0 {
            let more = read_number(c, next, lang);
            let goes_on = c.get(more.end).copied().and_then(scale).is_some() || won_after(c, more.end) == Some(more.end + 1) || (next == end && more.digits >= 3);
            if goes_on {
                last = Some(more.micro);
                end = more.end;
            }
        }
    }
    let mut micro = total.saturating_add(section).saturating_add(last.unwrap_or(0));
    if !scaled && let Some((by, at)) = latin_scale(c, end) {
        (micro, end, scaled) = (micro.saturating_mul(by), at, true);
    }
    let value = i64::try_from(micro / MICRO).unwrap_or(i64::MAX);
    if is(c, skip(c, end), "%") {
        return Token { at: i..skip(c, end) + 1, is: Is::Percent };
    }
    let (before, after) = (won_before(c, i), won_after(c, end));
    let mut start = before.unwrap_or(i);
    let neg = start > 0 && is(c, start - 1, "-−△") && !(start > 1 && c[start - 2].is_alphanumeric());
    if neg {
        start -= 1;
    }
    let sure = n.grouped || scaled || before.is_some() || after.is_some();
    let next = c.get(end).copied();
    let counted = next.is_some_and(|x| "년年호号號번番".contains(x)) || (i > 0 && c[i - 1].is_ascii_alphabetic());
    let small = value < 1_000 && !(value == 0 && !next.is_some_and(char::is_alphanumeric));
    let at = start..after.unwrap_or(end);
    if is_foreign(c, i, end) || (!sure && (counted || small)) {
        return Token { at, is: Is::Other };
    }
    Token { at, is: Is::Won { value, sure, neg } }
}

/// `2026-07-14`, `2026.7`, `2026년`, `1959년생`, `2025`, `25년 12월`. The month of a whole date comes with it.
fn read_year(c: &[char], i: usize, words: &Words) -> Option<(usize, Is, Option<i64>)> {
    let len = run(c, i);
    let end = i + len;
    let sign = is(c, end, YEAR_SIGN);
    if len == 2 && sign && words.month_at(c, skip(c, end + 1)).is_some() {
        return Some((end + 1, Is::Year(2000 + int(c, i, 2)), None));
    }
    let y = Some(int(c, i, len)).filter(|y| len == 4 && (1900..2100).contains(y))?;
    let after = words.starts(c, end, "born_in").or_else(|| if sign { words.starts(c, end + 1, "born_in").map(|n| n + 1) } else { None });
    if let Some(n) = after {
        return Some((end + n, Is::Born(y), None));
    }
    if words.ends(c, i, "born_in") {
        return Some((end, Is::Born(y), None));
    }
    if sign {
        return Some((end + 1, Is::Year(y), None));
    }
    let small = |j: usize| Some(run(c, j)).filter(|n| (1..=2).contains(n));
    if is(c, end, "-./") && let Some(ml) = small(skip(c, end + 1)) {
        let at = skip(c, end + 1);
        let m = int(c, at, ml);
        if (1..=12).contains(&m) {
            let day = at + ml;
            let end = if is(c, day, "-./") { small(skip(c, day + 1)).map_or(day, |dl| skip(c, day + 1) + dl) } else { day };
            return Some((end, Is::Year(y), Some(m)));
        }
    }
    let bare = (YEAR as i64 - 10..YEAR as i64 + 10).contains(&y) && c.get(end).copied().and_then(scale).is_none() && latin_scale(c, end).is_none();
    let money = won_after(c, end).is_some() || won_before(c, i).is_some() || is_foreign(c, i, end) || is(c, end, "호号號번番");
    let joined = is(c, end, ",") && run(c, end + 1) == 3;
    (bare && !money && !joined).then_some((end, Is::Year(y), None))
}

/// `7/14`. The day comes first where the language writes it so, or where only that makes a date.
fn read_slash(c: &[char], i: usize, lang: &str) -> Option<(usize, i64)> {
    let small = |j: usize| Some(run(c, j)).filter(|n| (1..=2).contains(n));
    let al = small(i)?;
    let bl = small(i + al + 1).filter(|_| is(c, i + al, "/"))?;
    let (a, b) = (int(c, i, al), int(c, i + al + 1, bl));
    let real = |m: i64, d: i64| ((1..=12).contains(&m) && (1..=31).contains(&d)).then_some(m);
    let month = if ["es", "fr", "pt-BR"].contains(&lang) { real(b, a).or(real(a, b)) } else { real(a, b).or(real(b, a)) }?;
    Some((i + al + 1 + bl, month))
}

pub fn scan(text: &str, words: &Words) -> Vec<Token> {
    let c = plain(text);
    let mut out: Vec<Token> = vec![];
    let mut i = 0;
    while i < c.len() {
        let mut put = |end: usize, is: Is| {
            out.push(Token { at: i..end, is });
            end
        };
        if let Some((len, m)) = words.month_at(&c, i) {
            i = put(i + len, Is::Month(m));
            continue;
        }
        if !c[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let len = run(&c, i);
        if let Some((end, is, month)) = read_year(&c, i, words) {
            put(end, is);
            if let Some(m) = month {
                put(end, Is::Month(m));
            }
            i = end;
        } else if let Some((end, m)) = read_slash(&c, i, words.lang) {
            i = put(end, Is::Month(m));
        } else if len <= 2 && !is_foreign(&c, i, i + len) && let Some(n) = words.starts(&c, skip(&c, i + len), "for_months") {
            i = put(skip(&c, i + len) + n, Is::Months(int(&c, i, len)));
        } else if len <= 2 && is(&c, i + len, DASHES) && words.month_at(&c, i + len + 1).is_some() && (1..=12).contains(&int(&c, i, len)) {
            // The `1` of `1~6월`.
            i = put(i + len, Is::Month(int(&c, i, len)));
        } else {
            let t = read_won(&c, i, words.lang);
            i = t.at.end;
            out.push(t);
        }
    }
    out
}

const HIDDEN: &str = "****";

/// `2026-12-20`, `12-20-2026`.
fn is_day(groups: &[String]) -> bool {
    let n: Vec<u32> = groups.iter().map(|g| g.parse().unwrap_or(0)).collect();
    let [a, b, c] = n[..] else { return false };
    let year = |y: u32| (1900..2100).contains(&y);
    let days = |x: u32, y: u32| (1..=31).contains(&x) && (1..=31).contains(&y) && x.min(y) <= 12;
    (year(a) && days(b, c)) || (year(c) && days(a, b))
}

/// Hides resident numbers, numbers joined by `-` in three or more groups, cards in four groups of four, ten digits in a row, and
/// mail addresses. A day, and an amount with its money unit, stay.
pub fn mask(text: &str) -> String {
    let shown: Vec<char> = hide_mail(text).chars().collect();
    let c = plain(&shown.iter().collect::<String>());
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_digit() {
            out.push(shown[i]);
            i += 1;
            continue;
        }
        let joined = |seps: &str| {
            let mut end = i + run(&c, i);
            let mut groups: Vec<String> = vec![c[i..end].iter().collect()];
            while is(&c, end, seps) && run(&c, end + 1) > 0 {
                let from = end + 1;
                end = from + run(&c, from);
                groups.push(c[from..end].iter().collect());
            }
            (end, groups)
        };
        let ((end, groups), (spaced, fours)) = (joined("-–"), joined(" "));
        let len = run(&c, i);
        let lens: Vec<usize> = groups.iter().map(String::len).collect();
        let resident = lens == [6, 7];
        let unit = won_after(&c, end).is_some();
        let decimals = i > 1 && c[i - 1] == '.' && c[i - 2].is_ascii_digit();
        let day = is_day(&groups);
        let (hide, end) = if resident || (groups.len() >= 3 && !day && !unit) {
            (true, end)
        } else if fours.len() == 4 && fours.iter().all(|g| g.len() == 4) {
            (true, spaced)
        } else if len >= 10 && !decimals && won_after(&c, i + len).is_none() && won_before(&c, i).is_none() {
            (true, i + len)
        } else {
            (false, if day { end } else { i + len })
        };
        if hide {
            out.push_str(HIDDEN);
        } else {
            out.extend(&shown[i..end]);
        }
        i = end;
    }
    out
}

fn hide_mail(text: &str) -> String {
    let mut c: Vec<char> = text.chars().collect();
    let mut from = 0;
    while let Some(at) = c[from..].iter().position(|x| *x == '@').map(|n| n + from) {
        let name = c[..at].iter().rev().take_while(|x| x.is_ascii_alphanumeric() || "._%+-".contains(**x)).count();
        let site = c[at + 1..].iter().take_while(|x| x.is_ascii_alphanumeric() || ".-".contains(**x)).count();
        from = at + 1;
        if name > 0 && c[at + 1..at + 1 + site].contains(&'.') {
            c.splice(at - name..at + 1 + site, HIDDEN.chars());
            from = at - name + HIDDEN.len();
        }
    }
    c.into_iter().collect()
}
