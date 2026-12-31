//! Numbers and days as a person writes them, for papers, sheets and mails.
use crate::{calc, dates};
use chrono::Datelike;

/// The sign between thousands and the one before the decimals.
fn signs(lang: &str) -> (&'static str, char) {
    match lang {
        "es" | "pt-BR" => (".", ','),
        "fr" => ("\u{a0}", ','),
        _ => (",", '.'),
    }
}

/// `n` has `places` decimals, of which at least `least` are written.
fn number(lang: &str, n: i64, places: u32, least: u32) -> String {
    let (group, point) = signs(lang);
    let by = 10_u64.pow(places);
    let (whole, rest) = (n.unsigned_abs() / by, n.unsigned_abs() % by);
    let digits = whole.to_string();
    let mut out = String::from(if n < 0 { "-" } else { "" });
    for (at, d) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out += group;
        }
        out.push(d);
    }
    let mut rest = if places == 0 { String::new() } else { format!("{rest:0width$}", width = places as usize) };
    while rest.len() > least as usize && rest.ends_with('0') {
        rest.pop();
    }
    if !rest.is_empty() {
        out.push(point);
        out += &rest;
    }
    out
}

pub fn amount_in(lang: &str, n: i64, digits: u32) -> String {
    number(lang, n, digits, digits)
}

pub fn price_in(lang: &str, n: i64, digits: u32) -> String {
    number(lang, n, 4, digits)
}

pub fn qty_in(lang: &str, n: i64) -> String {
    number(lang, n, 3, 0)
}

pub fn rate_in(lang: &str, n: i64) -> String {
    format!("{}%", number(lang, n, 2, 0))
}

pub fn amount(n: i64, digits: u32) -> String {
    amount_in("en", n, digits)
}

pub fn price(n: i64, digits: u32) -> String {
    price_in("en", n, digits)
}

pub fn money(lang: &str, currency: &str, n: i64) -> String {
    let sign = match currency {
        "KRW" => "₩",
        "USD" => "$",
        "EUR" => "€",
        "JPY" | "CNY" => "¥",
        "GBP" => "£",
        "BRL" => "R$",
        other => other,
    };
    let gap = if sign.len() == 3 && sign.is_ascii() { " " } else { "" };
    format!("{}{sign}{gap}{}", if n < 0 { "-" } else { "" }, amount_in(lang, n.abs(), calc::digits(currency)))
}

/// '' stays ''.
pub fn day(lang: &str, day: &str) -> String {
    let Some(d) = dates::parse(day) else { return String::new() };
    match lang {
        "ko" => format!("{}. {}. {}.", d.year(), d.month(), d.day()),
        "ja" | "zh-Hans" => format!("{}年{}月{}日", d.year(), d.month(), d.day()),
        "es" | "fr" | "pt-BR" => d.format("%d/%m/%Y").to_string(),
        _ => d.format("%b %-d, %Y").to_string(),
    }
}

/// A list a person reads, in the usual unit: `0`, `1.5`, `-3`.
pub fn plain(n: i64, places: u32) -> String {
    number("", n, places, 0).replace(',', "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_as_the_language_has_them() {
        assert_eq!([amount_in("ko", 1_254_000, 0), amount_in("en", 835_150, 2), amount_in("es", -835_150, 2), amount_in("fr", 100_000_005, 2)], ["1,254,000", "8,351.50", "-8.351,50", "1\u{a0}000\u{a0}000,05"]);
        assert_eq!([qty_in("ko", 2_500), qty_in("pt-BR", 1_000_250), qty_in("en", -500)], ["2.5", "1.000,25", "-0.5"]);
        assert_eq!([price(17_200_000, 0), price(33_330, 2), price(20_000, 2)], ["1,720", "3.333", "2.00"]);
        assert_eq!([money("ko", "KRW", -528_000), money("en", "CAD", 1_050), rate_in("en", 1_050)], ["-₩528,000", "CAD 10.50", "10.5%"]);
        assert_eq!([day("ko", "2027-01-04"), day("en", "2027-01-04"), day("ja", "2027-01-04"), day("fr", "2027-01-04"), day("ko", "")], ["2027. 1. 4.", "Jan 4, 2027", "2027年1月4日", "04/01/2027", ""]);
        assert_eq!([plain(1_234_500, 3), plain(-5, 2), plain(0, 3)], ["1234.5", "-0.05", "0"]);
    }
}
