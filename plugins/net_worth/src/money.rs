//! Currencies, and how a language writes and types numbers.
use crate::amount::scan;
use crate::dec::{self, Dec};

pub const CURRENCIES: [&str; 7] = ["KRW", "JPY", "USD", "EUR", "GBP", "CNY", "BRL"];
/// Of the smallest unit.
pub const TOP: i64 = 10_000_000_000_000;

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

pub fn places(cur: &str) -> u32 {
    if ["KRW", "JPY"].contains(&cur) { 0 } else { 2 }
}

/// The sign between thousands and the one before decimals.
pub fn marks(lang: &str) -> (char, char) {
    match lang {
        "es" | "pt-BR" => ('.', ','),
        "fr" => ('\u{202f}', ','),
        _ => (',', '.'),
    }
}

/// `71,500`, `468.50`: at least `least` decimals, and no zeros after them.
pub fn write(d: Dec, least: u32, lang: &str) -> String {
    let d = d.normalize();
    let text = format!("{:.*}", d.scale().max(least) as usize, d.abs());
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let (group, point) = marks(lang);
    let mut out = String::from(if d < Dec::ZERO { "-" } else { "" });
    for (n, c) in whole.chars().enumerate() {
        if n > 0 && (whole.len() - n).is_multiple_of(3) {
            out.push(group);
        }
        out.push(c);
    }
    if !part.is_empty() {
        out.push(point);
        out.push_str(part);
    }
    out
}

/// An amount of the smallest unit without its currency.
pub fn bare(minor: i64, cur: &str, lang: &str) -> String {
    write(dec::major(minor, places(cur)), places(cur), lang)
}

/// `71,500원`, `468.50 USD`.
pub fn show_dec(d: Dec, cur: &str, least: u32, lang: &str) -> String {
    let n = write(d, least, lang);
    if lang == "ko" && cur == "KRW" { format!("{n}원") } else { format!("{n} {cur}") }
}

pub fn show(minor: i64, cur: &str, lang: &str) -> String {
    show_dec(dec::major(minor, places(cur)), cur, places(cur), lang)
}

/// Digits with the signs of the language and nothing else. What `write` gives always comes back as it was.
fn strict(s: &str, lang: &str) -> Option<Dec> {
    let s: String = s.trim().chars().map(|c| if " \u{a0}\u{202f}".contains(c) { '\u{202f}' } else { c }).collect();
    let (group, point) = marks(lang);
    let read = |s: &str, point: char| -> Option<Dec> {
        let (whole, part) = s.split_once(point).unwrap_or((s, ""));
        let mut groups = whole.split(group);
        let first = groups.next()?;
        let rest: Vec<&str> = groups.collect();
        let fits = rest.is_empty() || ((1..=3).contains(&first.len()) && !first.starts_with('0') && rest.iter().all(|g| g.len() == 3));
        let digits = format!("{first}{}", rest.concat());
        let plain = |x: &str| x.bytes().all(|b| b.is_ascii_digit());
        (fits && plain(&digits) && plain(part) && !(digits.is_empty() && part.is_empty())).then(|| dec::read(&format!("0{digits}.{part}0"))).flatten()
    };
    read(&s, point).or_else(|| (point == ',').then(|| s.replace('.', "\u{1}")).and_then(|s| read(&s, '\u{1}')))
}

/// A number a person typed into its own box, and the currency when they wrote it too. No sign, nothing else around it.
pub fn typed(s: &str, lang: &str) -> Option<(Dec, Option<&'static str>)> {
    if let Some(d) = strict(s, lang) {
        return Some((d, None));
    }
    let found = scan(s, lang);
    let [one] = &found.amounts[..] else { return None };
    let bare = s.chars().enumerate().all(|(i, c)| one.at.contains(&i) || c.is_whitespace());
    (bare && !one.neg && !one.percent && found.days.is_empty() && found.times == 0).then_some((one.value, one.cur))
}
