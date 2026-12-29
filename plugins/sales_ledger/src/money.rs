//! Whole-number arithmetic: money in the smallest unit of the currency, prices of one unit in millionths of that, quantities in thousandths,
//! rates in hundredths of a percent.
pub const CURRENCIES: [&str; 8] = ["KRW", "JPY", "USD", "EUR", "CNY", "BRL", "MXN", "GBP"];
/// Nothing typed or read goes above this, in the smallest unit.
pub const TOP: i64 = 1_000_000_000_000;
pub const QTY: i64 = 1000;
/// The smallest unit of the currency as a price: 9,090.909091 won must stay as it was typed.
pub const PRICE: i64 = 1_000_000;
/// Decimals of a price beyond those of the currency.
pub const FINE: u32 = 6;
/// 100% as a rate.
pub const WHOLE: i64 = 10_000;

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

/// `a / b` rounded, half away from zero. `b` is above zero.
pub fn div(a: i128, b: i128) -> i64 {
    let half = if a < 0 { -b / 2 } else { b / 2 };
    // An odd divisor has no exact half, so doubling both sides keeps the test exact.
    let n = if b % 2 == 0 { (a + half) / b } else { (2 * a + if a < 0 { -b } else { b }) / (2 * b) };
    n.clamp(i64::MIN as i128, i64::MAX as i128) as i64
}

/// The sign between thousands and the one before decimals.
pub fn marks(lang: &str) -> (char, char) {
    match lang {
        "es" | "pt-BR" => ('.', ','),
        "fr" => ('\u{202f}', ','),
        _ => (',', '.'),
    }
}

fn group(n: i64, places: u32, lang: &str) -> String {
    let (sep, point) = marks(lang);
    let unit = 10u64.pow(places);
    let (whole, part) = ((n.unsigned_abs() / unit).to_string(), n.unsigned_abs() % unit);
    let mut out = String::from(if n < 0 { "-" } else { "" });
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    if places > 0 {
        out.push(point);
        out.push_str(&format!("{part:0width$}", width = places as usize));
    }
    out
}

/// `71,500`, `468.50`: an amount without its currency.
pub fn bare(minor: i64, cur: &str, lang: &str) -> String {
    group(minor, places(cur), lang)
}

/// `71,500원`, `468.50 USD`.
pub fn show(minor: i64, cur: &str, lang: &str) -> String {
    let n = bare(minor, cur, lang);
    if lang == "ko" && cur == "KRW" { format!("{n}원") } else { format!("{n} {cur}") }
}

/// `9,090.909091`, `4.50`: a price without its currency, with as many decimals as it has and at least those of the currency.
pub fn price(fine: i64, cur: &str, lang: &str) -> String {
    if fine % PRICE == 0 {
        return bare(fine / PRICE, cur, lang);
    }
    group(fine, places(cur) + FINE, lang).trim_end_matches('0').to_string()
}

/// A quantity in thousandths without zeros at the end: `10`, `1.5`.
pub fn qty(milli: i64, lang: &str) -> String {
    let text = group(milli, 3, lang);
    text.trim_end_matches('0').trim_end_matches(marks(lang).1).to_string()
}

/// `10`, `7.5`: a rate in percent without its sign.
pub fn rate(bp: i64, lang: &str) -> String {
    let text = group(bp, 2, lang);
    text.trim_end_matches('0').trim_end_matches(marks(lang).1).to_string()
}

/// `12000`, `12.5`: the plain number for files and assistants.
pub fn plain(minor: i64, places: u32) -> String {
    let unit = 10u64.pow(places);
    let sign = if minor < 0 { "-" } else { "" };
    let (whole, part) = (minor.unsigned_abs() / unit, minor.unsigned_abs() % unit);
    if places == 0 { format!("{sign}{whole}") } else { format!("{sign}{whole}.{part:0width$}", width = places as usize) }
}

/// A plain decimal (`-12.5`) as a whole number of `10^-places`. `None` when it has more decimals than that or is no number.
pub fn exact(text: &str, places: u32) -> Option<i64> {
    let (neg, digits) = text.trim().strip_prefix('-').map_or((false, text.trim()), |r| (true, r));
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    let part = part.trim_end_matches('0');
    let plain = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || !plain(whole) || !plain(part) || part.len() > places as usize {
        return None;
    }
    let n: i64 = format!("{whole}{part:0<width$}", width = places as usize).parse().ok()?;
    Some(if neg { -n } else { n })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_goes_away_from_zero() {
        assert_eq!((div(105, 10), div(-105, 10), div(104, 10), div(1, 3), div(5, 3), div(-5, 3)), (11, -11, 10, 0, 2, -2));
    }

    #[test]
    fn writes_and_reads_numbers() {
        assert_eq!(show(2_259_700, "KRW", "ko"), "2,259,700원");
        assert_eq!(show(-46850, "USD", "en"), "-468.50 USD");
        assert_eq!(bare(123_456_789, "EUR", "es"), "1.234.567,89");
        assert_eq!((qty(10_000, "ko"), qty(-1500, "fr"), rate(750, "en")), ("10".into(), "-1,5".into(), "7.5".into()));
        assert_eq!((exact("12.5", 2), exact("-3", 3), exact("1.234", 2), exact("1e9", 0)), (Some(1250), Some(-3000), None, None));
    }
}
