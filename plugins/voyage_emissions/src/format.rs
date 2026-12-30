//! Numbers, money and days the way each language writes them, like the screen's `Intl` does.
use crate::time::{self, DAY};

const NARROW: char = '\u{202f}';
const NBSP: char = '\u{a0}';

/// Thousands mark and decimal mark.
fn marks(lang: &str) -> (char, char) {
    match lang {
        "es" | "pt-BR" => ('.', ','),
        "fr" => (NARROW, ','),
        _ => (',', '.'),
    }
}

/// 1346.6174999999998 is 1346.6175 to the person, and rounds up like it. The screen does the same.
pub fn nudged(x: f64) -> f64 {
    x * (1.0 + 1e-12)
}

/// Like JavaScript: what rounds to zero has no sign.
pub fn num(lang: &str, x: f64, digits: usize) -> String {
    let text = format!("{:.digits$}", nudged(x.abs()));
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let (thousand, decimal) = marks(lang);
    let mut out = String::new();
    if x < 0.0 && text.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
        out.push('−');
    }
    let group = whole.len() > if lang == "es" { 4 } else { 3 };
    for (i, c) in whole.chars().enumerate() {
        if group && i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(thousand);
        }
        out.push(c);
    }
    if !part.is_empty() {
        out.push(decimal);
        out.push_str(part);
    }
    out
}

/// Up to `most` digits after the mark, without zeros at the end.
pub fn short(lang: &str, x: f64, most: usize) -> String {
    let text = format!("{:.most$}", nudged(x));
    let digits = text.split_once('.').map_or(0, |(_, p)| p.trim_end_matches('0').len());
    num(lang, x, digits)
}

pub fn money(lang: &str, x: f64, sign: &str) -> String {
    let n = num(lang, x, 2);
    match lang {
        "es" | "fr" => format!("{n}{NBSP}{sign}"),
        "pt-BR" => format!("{sign}{NBSP}{n}"),
        _ => match n.strip_prefix('−') {
            Some(rest) => format!("−{sign}{rest}"),
            None => format!("{sign}{n}"),
        },
    }
}

/// `2026년 7월 18일`
pub fn day(lang: &str, at: i64) -> String {
    let (y, m, d) = time::date(at.div_euclid(DAY));
    let name = |list: &str| list.split(' ').nth(m as usize - 1).unwrap_or_default().to_string();
    match lang {
        "ko" => format!("{y}년 {m}월 {d}일"),
        "ja" | "zh-Hans" => format!("{y}年{m}月{d}日"),
        "es" => format!("{d} {} {y}", name("ene feb mar abr may jun jul ago sept oct nov dic")),
        "fr" => format!("{d} {} {y}", name("janv. févr. mars avr. mai juin juil. août sept. oct. nov. déc.")),
        "pt-BR" => format!("{d} de {} de {y}", name("jan. fev. mar. abr. mai. jun. jul. ago. set. out. nov. dez.")),
        _ => format!("{} {d}, {y}", name("Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec")),
    }
}

pub fn clock(at: i64) -> String {
    let t = at.rem_euclid(DAY);
    format!("{:02}:{:02}", t / 60, t % 60)
}

pub fn day_time(lang: &str, at: i64) -> String {
    format!("{} {}", day(lang, at), clock(at))
}
