//! Amounts as people write them, read as whole hundredths, and written the way a language writes them.
use std::ops::Range;

/// `sure`: written as money, with a currency, a unit such as 만 or commas. A bare number may be a count.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub at: Range<usize>,
    pub value: i64,
    pub sure: bool,
    /// Has a unit of its own, so a unit for the whole table such as 천원 does not apply.
    pub unit: bool,
}

impl Found {
    /// The value in a table whose numbers each stand for `scale`.
    pub fn by(&self, scale: i64) -> i64 {
        if self.unit { self.value } else { self.value.saturating_mul(scale) }
    }
}

const SMALL: [(&str, f64); 6] = [("십", 1e1), ("백", 1e2), ("百", 1e2), ("천", 1e3), ("千", 1e3), ("仟", 1e3)];
const BIG: [(&str, f64); 9] = [("만", 1e4), ("万", 1e4), ("萬", 1e4), ("억", 1e8), ("亿", 1e8), ("億", 1e8), ("조", 1e12), ("兆", 1e12), ("tỷ", 1e9)];
const LATIN: [(&str, f64); 14] = [
    ("k", 1e3), ("K", 1e3), ("mil", 1e3), ("thousand", 1e3), ("M", 1e6), ("million", 1e6), ("millions", 1e6), ("millón", 1e6), ("millones", 1e6), ("milhão", 1e6),
    ("milhões", 1e6), ("mille", 1e3), ("bn", 1e9), ("billion", 1e9),
];
const BEFORE: [&str; 16] = ["R$", "US$", "CN¥", "JP¥", "₩", "$", "€", "¥", "£", "KRW", "USD", "EUR", "JPY", "CNY", "BRL", "RMB"];
const AFTER: [&str; 19] = ["원", "円", "元", "€", "$", "₩", "¥", "£", "KRW", "USD", "EUR", "JPY", "CNY", "BRL", "RMB", "won", "euros", "dollars", "reais"];

fn plain(c: char) -> char {
    match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        '￥' => '¥',
        '￦' => '₩',
        '−' | '‐' | '‑' | '–' => '-',
        '\u{a0}' | '\u{202f}' | '\u{2009}' | '\u{3000}' => ' ',
        '▲' | '▽' => '△',
        _ => c,
    }
}

struct Reader {
    c: Vec<char>,
    /// The byte where each letter of the original begins.
    at: Vec<usize>,
}

impl Reader {
    fn new(text: &str) -> Self {
        let (at, c) = text.char_indices().map(|(i, c)| (i, plain(c))).unzip();
        Reader { c, at }
    }

    fn get(&self, i: usize) -> char {
        self.c.get(i).copied().unwrap_or('\0')
    }

    fn digit(&self, i: usize) -> bool {
        self.get(i).is_ascii_digit()
    }

    fn space(&self, mut i: usize) -> usize {
        while self.get(i) == ' ' {
            i += 1;
        }
        i
    }

    fn has(&self, i: usize, word: &str) -> Option<usize> {
        let n = word.chars().count();
        word.chars().enumerate().all(|(k, w)| self.get(i + k) == w).then_some(i + n)
    }

    /// A word of `list` at `i`. A word in Latin letters has to end there.
    fn unit(&self, i: usize, list: &[(&str, f64)]) -> Option<(f64, usize)> {
        list.iter().find_map(|(w, by)| {
            let end = self.has(i, w)?;
            let latin = w.chars().all(|c| c.is_alphabetic() && (c as u32) < 0x250);
            (!latin || !self.get(end).is_alphanumeric()).then_some((*by, end))
        })
    }

    fn sign(&self, i: usize, list: &[&str]) -> Option<usize> {
        list.iter().find_map(|w| self.has(i, w).filter(|&end| !w.ends_with(|c: char| c.is_ascii_alphabetic()) || !self.get(end).is_ascii_alphabetic()))
    }

    /// Digits with their separators: the value, the end, and whether the digits were grouped.
    /// Three digits after a separator are a group; one or two after the last one are the decimals. A space groups only by threes.
    fn number(&self, i: usize) -> Option<(f64, usize, bool)> {
        if !self.digit(i) {
            return None;
        }
        let run = |mut k: usize| {
            let from = k;
            while self.digit(k) {
                k += 1;
            }
            (k - from, k)
        };
        let (first, mut end) = run(i);
        let mut whole: String = self.c[i..end].iter().collect();
        let (mut group, mut cents) = (None, String::new());
        loop {
            let sep = self.get(end);
            if !matches!(sep, ',' | '.' | '\'' | '’' | ' ') {
                break;
            }
            let (len, next) = run(end + 1);
            let part: String = self.c[end + 1..next.max(end + 1)].iter().collect();
            let grouped = len == 3 && first <= 3 && self.get(i) != '0' && group.is_none_or(|g| g == sep);
            if grouped {
                (group, end) = (Some(sep), next);
                whole += &part;
            } else if len > 0 && matches!(sep, ',' | '.') && group != Some(sep) && !(matches!(self.get(next), ',' | '.') && self.digit(next + 1)) {
                (cents, end) = (part, next);
                break;
            } else {
                break;
            }
        }
        format!("{whole}.{cents}0").parse().ok().map(|v| (v, end, group.is_some()))
    }

    /// An amount that begins at `i`, before its sign and currency are looked at.
    fn value(&self, i: usize) -> Option<(f64, usize, bool, bool)> {
        let (mut sum, mut part, mut end, mut sure, mut unit) = (0.0, 0.0, i, false, false);
        let mut k = i;
        while let Some((n, after, grouped)) = self.number(k) {
            sure |= grouped;
            let near = self.space(after);
            if let Some((by, next)) = self.unit(near, &SMALL) {
                (part, end, unit) = (part + n * by, next, true);
            } else if let Some((by, next)) = self.unit(near, &BIG) {
                (sum, part, end, unit) = (sum + (part + n) * by, 0.0, next, true);
            } else if let Some((by, next)) = self.unit(near, &LATIN).filter(|_| !unit) {
                return Some((n * by, next, true, true));
            } else {
                (part, end) = (part + n, after);
                break;
            }
            if let Some((by, next)) = self.unit(end, &BIG) {
                (sum, part, end) = (sum + part * by, 0.0, next);
            }
            k = self.space(end);
        }
        (end > i).then_some((sum + part, end, sure || unit, unit))
    }
}

/// Every amount in the text, in order.
pub fn all(text: &str) -> Vec<Found> {
    let r = Reader::new(text);
    let (mut out, mut i) = (vec![], 0);
    while i < r.c.len() {
        if !r.digit(i) {
            i += 1;
            continue;
        }
        let Some((value, mut end, mut sure, unit)) = r.value(i) else {
            i += 1;
            continue;
        };
        // Back over the currency and the sign, in either order.
        let (mut from, mut minus) = (i, false);
        for _ in 0..4 {
            let near = (0..from).rev().find(|&k| r.get(k) != ' ').map_or(0, |k| k + 1);
            if let Some(w) = BEFORE.iter().find(|w| near >= w.chars().count() && r.has(near - w.chars().count(), w).is_some()) {
                (from, sure) = (near - w.chars().count(), true);
            } else if near > 0 && r.get(near - 1) == '△' {
                (from, minus) = (near - 1, true);
            } else if from > 0 && r.get(from - 1) == '-' && (from < 2 || !r.get(from - 2).is_alphanumeric()) {
                (from, minus) = (from - 1, true);
            } else if from > 0 && r.get(from - 1) == '+' {
                from -= 1;
            } else {
                break;
            }
        }
        // `1,000 원두`: a word that only begins like the currency is not the currency.
        let near = r.space(end);
        if let Some(next) = r.sign(near, &AFTER).filter(|&next| near == end || !r.get(next).is_alphabetic() || "정을이은에".contains(r.get(next))) {
            (end, sure) = (next, true);
        }
        if from > 0 && r.get(from - 1) == '(' && r.get(end) == ')' && (minus || sure) {
            (from, end, minus) = (from - 1, end + 1, true);
        } else if r.get(end) == '-' && !r.get(end + 1).is_alphanumeric() && sure {
            (end, minus) = (end + 1, true);
        }
        let hundredths = (value * 100.0).round();
        if hundredths < 9e17 {
            let bytes = r.at[from]..r.at.get(end).copied().unwrap_or(text.len());
            out.push(Found { at: bytes, value: hundredths as i64 * if minus { -1 } else { 1 }, sure, unit });
        }
        i = end.max(i + 1);
    }
    out
}

/// The amount of a cell or a phrase that holds one amount and nothing else that counts.
pub fn read(text: &str) -> Option<i64> {
    let text = text.trim();
    let found = all(text);
    let [one] = found.as_slice() else { return None };
    let rest: String = [&text[..one.at.start], &text[one.at.end..]].concat();
    // A bare bracket is a loss too: (1,000).
    let bracket = text.starts_with(['(', '（']) && text.ends_with([')', '）']);
    let left = rest.chars().filter(|c| c.is_alphanumeric()).count();
    (left == 0 || one.sure && left <= 6).then_some(if bracket { -one.value.abs() } else { one.value })
}

/// What one number of a table stands for when it says so: `단위: 천원`, `単位：千円`, `in thousands`.
pub fn scale(text: &str) -> i64 {
    let low = text.to_lowercase();
    let after = ["단위", "単位", "单位", "單位"].iter().find_map(|w| low.split_once(w).map(|(_, rest)| rest.trim_start_matches([' ', ':', '：', '|', ',', '\t'])));
    if let Some(rest) = after {
        let units = [("천만", 10_000_000), ("백만", 1_000_000), ("百万", 1_000_000), ("십만", 100_000), ("억", 100_000_000), ("亿", 100_000_000), ("億", 100_000_000), ("천", 1000), ("千", 1000), ("만", 10_000), ("万", 10_000)];
        return units.iter().find(|(w, _)| rest.starts_with(w)).map_or(1, |(_, by)| *by);
    }
    let any = |words: &[&str]| words.iter().any(|w| low.contains(w));
    if any(&["in thousands", "en miles de", "en milliers", "em milhares"]) {
        1000
    } else if any(&["in millions", "en millones de", "en millions", "em milhões"]) {
        1_000_000
    } else {
        1
    }
}

/// `1234500` as `12,345`, the way the screen writes it: decimals only when there are some.
pub fn show(v: i64, lang: &str) -> String {
    let (group, point) = match lang {
        "es" | "pt-BR" => (".", ","),
        "fr" => ("\u{202f}", ","),
        _ => (",", "."),
    };
    let whole = (v.unsigned_abs() / 100).to_string();
    let mut out = String::from(if v < 0 { "-" } else { "" });
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out += group;
        }
        out.push(c);
    }
    match v.unsigned_abs() % 100 {
        0 => out,
        cents => format!("{out}{point}{cents:02}"),
    }
}
