//! Money, numbers and dates as each language writes them. The screen uses the browser's `Intl`; these give the same text.

/// Decimal text as whole units of 10^-places, rounded away from zero. Empty text is 0.
pub fn units(text: &str, places: u32) -> Option<i128> {
    let text = text.trim();
    let (minus, body) = text.strip_prefix('-').map_or((false, text), |b| (true, b));
    let (whole, part) = body.split_once('.').unwrap_or((body, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || !digits(part) || whole.len() > 24 || (body.len() == 1 && body == ".") {
        return None;
    }
    let kept: String = part.chars().chain(std::iter::repeat('0')).take(places as usize).collect();
    let n: i128 = format!("0{whole}{kept}").parse().ok()?;
    let up = part.as_bytes().get(places as usize).is_some_and(|b| *b >= b'5');
    let n = n + i128::from(up);
    Some(if minus { -n } else { n })
}

/// Units of 10^-places back to decimal text with exactly that many places.
pub fn fixed(n: i128, places: u32) -> String {
    let (sign, n) = (if n < 0 { "-" } else { "" }, n.unsigned_abs());
    if places == 0 {
        return format!("{sign}{n}");
    }
    let one = 10u128.pow(places);
    format!("{sign}{}.{:0width$}", n / one, n % one, width = places as usize)
}

/// Like `fixed`, without zeros at the end.
pub fn plain(n: i128, places: u32) -> String {
    let s = fixed(n, places);
    if places == 0 { s } else { s.trim_end_matches('0').trim_end_matches('.').to_string() }
}

/// Divides and rounds away from zero.
pub fn div(a: i128, b: i128) -> i128 {
    let q = (2 * a.abs() + b.abs()) / (2 * b.abs());
    if (a < 0) == (b < 0) { q } else { -q }
}

pub fn decimals(currency: &str) -> u32 {
    if matches!(currency, "KRW" | "JPY" | "VND" | "CLP") { 0 } else { 2 }
}

fn write(lang: &str, n: i128, places: u32, keep_zeros: bool) -> String {
    let text = if keep_zeros { fixed(n, places) } else { plain(n, places) };
    let body = text.trim_start_matches('-');
    let (whole, part) = body.split_once('.').unwrap_or((body, ""));
    let (group, dot) = match lang {
        "es" | "pt-BR" => (".", ","),
        "fr" => ("\u{202f}", ","),
        _ => (",", "."),
    };
    let mut out = String::from(if n < 0 { "-" } else { "" });
    // Spanish leaves four digits together.
    let grouped = whole.len() > if lang == "es" { 4 } else { 3 };
    for (i, c) in whole.chars().enumerate() {
        if grouped && i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push_str(group);
        }
        out.push(c);
    }
    if !part.is_empty() {
        out.push_str(dot);
        out.push_str(part);
    }
    out
}

/// A quantity or a rate of tax: as many digits as were written, up to three.
pub fn number(lang: &str, value: &str) -> String {
    units(value, 3).map_or_else(String::new, |n| write(lang, n, 3, false))
}

/// To the digits of the currency, without its sign.
pub fn amount(lang: &str, currency: &str, value: &str) -> String {
    if value.is_empty() {
        return String::new();
    }
    let places = decimals(currency);
    units(value, places).map_or_else(String::new, |n| write(lang, n, places, true))
}

pub fn symbol<'a>(lang: &str, currency: &'a str) -> &'a str {
    match currency {
        "USD" | "CLP" | "HKD" | "SGD" | "CAD" | "AUD" | "NZD" | "MXN" | "ARS" | "COP" => "$",
        "TWD" => if matches!(lang, "en" | "ja") { "$" } else { "NT$" },
        "KRW" => "₩",
        "JPY" | "CNY" => if lang == "ja" { "￥" } else { "¥" },
        "EUR" => "€",
        "GBP" => "£",
        "BRL" => "R$",
        "VND" => "₫",
        "INR" => "₹",
        "THB" => "฿",
        "IDR" => "Rp",
        "PHP" => "₱",
        "MYR" => "RM",
        "TRY" => "₺",
        "RUB" => "₽",
        "UAH" => "₴",
        "PLN" => "zł",
        "CZK" => "Kč",
        "HUF" => "Ft",
        "SEK" | "NOK" | "DKK" => "kr",
        "ILS" => "₪",
        "ZAR" => "R",
        "NGN" => "₦",
        "KZT" => "₸",
        other => other,
    }
}

pub fn money(lang: &str, currency: &str, value: &str) -> String {
    let n = amount(lang, currency, value);
    if n.is_empty() {
        return n;
    }
    if lang == "ko" && currency == "KRW" {
        return format!("{n}원");
    }
    let sign = symbol(lang, currency);
    if matches!(lang, "es" | "fr") {
        return format!("{n}\u{a0}{sign}");
    }
    let space = if lang == "pt-BR" || sign.ends_with(char::is_alphabetic) { "\u{a0}" } else { "" };
    let (minus, body) = n.strip_prefix('-').map_or(("", n.as_str()), |b| ("-", b));
    format!("{minus}{sign}{space}{body}")
}

fn parts(date: &str) -> Option<(u32, u32, u32)> {
    let mut p = date.splitn(3, '-').map(|x| x.parse().ok());
    let found = (p.next()??, p.next()??, p.next()??);
    (1..=12).contains(&found.1).then_some(found)
}

pub fn date(lang: &str, date: &str) -> String {
    let Some((y, m, d)) = parts(date) else { return String::new() };
    match lang {
        "ko" => format!("{y}. {m}. {d}."),
        "ja" | "zh-Hans" => format!("{y}/{m}/{d}"),
        "es" => format!("{d}/{m}/{y}"),
        "fr" | "pt-BR" => format!("{d:02}/{m:02}/{y}"),
        _ => format!("{m}/{d}/{y}"),
    }
}

pub fn months(lang: &str) -> [&'static str; 12] {
    match lang {
        "es" => ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
        "fr" => ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
        "pt-BR" => ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"],
        _ => ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
    }
}

pub fn date_long(lang: &str, date: &str) -> String {
    let Some((y, m, d)) = parts(date) else { return String::new() };
    let name = months(lang)[m as usize - 1];
    match lang {
        "ko" => format!("{y}년 {m}월 {d}일"),
        "ja" | "zh-Hans" => format!("{y}年{m}月{d}日"),
        "es" | "pt-BR" => format!("{d} de {name} de {y}"),
        "fr" => format!("{d} {name} {y}"),
        _ => format!("{name} {d}, {y}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_text_rounds_away_from_zero() {
        assert_eq!(units("2701.4850", 3), Some(2701485));
        assert_eq!((units("2.5", 0), units("-2.5", 0), units("2.49", 0)), (Some(3), Some(-3), Some(2)));
        assert_eq!((units("", 2), units(".5", 1), units("5.", 1)), (Some(0), Some(5), Some(50)));
        assert_eq!((units("1,000", 0), units("abc", 0), units("1e5", 0), units(".", 0)), (None, None, None, None));
        assert_eq!((fixed(-5, 2), plain(1500, 3), plain(1200000, 0)), ("-0.05".into(), "1.5".into(), "1200000".into()));
        assert_eq!((div(5, 2), div(-5, 2), div(7, 3), div(8, 3), div(6, 3)), (3, -3, 2, 3, 2));
    }

    // What `Intl` gives for the same values, with \u{a0} and \u{202f} where it puts them.
    #[test]
    fn money_is_what_the_browser_writes() {
        let all = |cur: &str, v: &str| crate::LANGS.map(|l| money(l, cur, v));
        // en, ja, zh-Hans, ko, es, fr, pt-BR
        assert_eq!(all("USD", "1234.5"), ["$1,234.50", "$1,234.50", "$1,234.50", "$1,234.50", "1234,50\u{a0}$", "1\u{202f}234,50\u{a0}$", "$\u{a0}1.234,50"]);
        assert_eq!(all("KRW", "-1234567.891"), ["-₩1,234,568", "-₩1,234,568", "-₩1,234,568", "-1,234,568원", "-1.234.568\u{a0}₩", "-1\u{202f}234\u{202f}568\u{a0}₩", "-₩\u{a0}1.234.568"]);
        assert_eq!(all("CHF", "12345.678"), ["CHF\u{a0}12,345.68", "CHF\u{a0}12,345.68", "CHF\u{a0}12,345.68", "CHF\u{a0}12,345.68", "12.345,68\u{a0}CHF", "12\u{202f}345,68\u{a0}CHF", "CHF\u{a0}12.345,68"]);
        assert_eq!(all("JPY", "0"), ["¥0", "￥0", "¥0", "¥0", "0\u{a0}¥", "0\u{a0}¥", "¥\u{a0}0"]);
        assert_eq!((money("en", "BRL", "1"), money("ko", "KRW", "1835500"), money("en", "SEK", "1")), ("R$1.00".into(), "1,835,500원".into(), "kr\u{a0}1.00".into()));
        assert_eq!((money("ko", "KRW", ""), amount("ko", "USD", "0")), (String::new(), "0.00".into()));
    }

    #[test]
    fn numbers_and_dates_are_what_the_browser_writes() {
        assert_eq!(crate::LANGS.map(|l| number(l, "1234.5")), ["1,234.5", "1,234.5", "1,234.5", "1,234.5", "1234,5", "1\u{202f}234,5", "1.234,5"]);
        assert_eq!((number("en", "1234567.8916"), number("ko", "2.500")), ("1,234,567.892".into(), "2.5".into()));
        assert_eq!(crate::LANGS.map(|l| date(l, "2026-01-05")), ["1/5/2026", "2026/1/5", "2026/1/5", "2026. 1. 5.", "5/1/2026", "05/01/2026", "05/01/2026"]);
        assert_eq!(
            crate::LANGS.map(|l| date_long(l, "2026-12-29")),
            ["December 29, 2026", "2026年12月29日", "2026年12月29日", "2026년 12월 29일", "29 de diciembre de 2026", "29 décembre 2026", "29 de dezembro de 2026"]
        );
        assert_eq!((date("ko", ""), date("ko", "x-y-z")), (String::new(), String::new()));
    }
}
