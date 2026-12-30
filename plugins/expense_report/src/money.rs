//! Money as integers of the smallest unit: currencies, rates, rounding and how a language writes an amount.

pub const MOST: i64 = 999_999_999_999;

/// Currencies a person can choose, with their decimals.
pub const CURRENCIES: [(&str, u32); 36] = [
    ("KRW", 0),
    ("USD", 2),
    ("JPY", 0),
    ("EUR", 2),
    ("CNY", 2),
    ("GBP", 2),
    ("BRL", 2),
    ("AED", 2),
    ("AUD", 2),
    ("CAD", 2),
    ("CHF", 2),
    ("CLP", 0),
    ("COP", 2),
    ("CZK", 2),
    ("DKK", 2),
    ("HKD", 2),
    ("HUF", 2),
    ("IDR", 2),
    ("ILS", 2),
    ("INR", 2),
    ("ISK", 0),
    ("MOP", 2),
    ("MXN", 2),
    ("MYR", 2),
    ("NOK", 2),
    ("NZD", 2),
    ("PHP", 2),
    ("PLN", 2),
    ("RON", 2),
    ("SAR", 2),
    ("SEK", 2),
    ("SGD", 2),
    ("THB", 2),
    ("TRY", 2),
    ("TWD", 2),
    ("VND", 0),
];

pub fn digits(currency: &str) -> Option<u32> {
    CURRENCIES.iter().find(|(code, _)| *code == currency).map(|(_, d)| *d)
}

pub fn currency_of(country: &str) -> &'static str {
    match country {
        "KR" | "" => "KRW",
        "JP" => "JPY",
        "CN" => "CNY",
        "GB" => "GBP",
        "BR" => "BRL",
        "AT" | "BE" | "BG" | "HR" | "CY" | "EE" | "FI" | "FR" | "DE" | "GR" | "IE" | "IT" | "LV" | "LT" | "LU" | "MT" | "NL" | "PT" | "SK" | "SI" | "ES" | "MC" | "AD" => "EUR",
        "AE" => "AED",
        "AU" => "AUD",
        "CA" => "CAD",
        "CH" | "LI" => "CHF",
        "CL" => "CLP",
        "CO" => "COP",
        "CZ" => "CZK",
        "DK" => "DKK",
        "HK" => "HKD",
        "HU" => "HUF",
        "ID" => "IDR",
        "IL" => "ILS",
        "IN" => "INR",
        "IS" => "ISK",
        "MO" => "MOP",
        "MX" => "MXN",
        "MY" => "MYR",
        "NO" => "NOK",
        "NZ" => "NZD",
        "PH" => "PHP",
        "PL" => "PLN",
        "RO" => "RON",
        "SA" => "SAR",
        "SE" => "SEK",
        "SG" => "SGD",
        "TH" => "THB",
        "TR" => "TRY",
        "TW" => "TWD",
        "VN" => "VND",
        _ => "USD",
    }
}

/// a * b / c, half up, for a and b of 0 and more.
pub fn portion(a: i64, b: i64, c: i64) -> i64 {
    if c <= 0 {
        return 0;
    }
    let n = (2 * a as i128 * b as i128 + c as i128).div_euclid(2 * c as i128);
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// The tax inside an amount.
pub fn vat(amount: i64, percent: i64) -> i64 {
    if amount <= 0 || percent <= 0 { 0 } else { portion(amount, percent, 100 + percent) }
}

/// "1450.3" as (14503, 1). Only digits and one point.
fn decimal(text: &str) -> Option<(i128, u32)> {
    let (whole, part) = text.trim().split_once('.').unwrap_or((text.trim(), ""));
    let part = part.trim_end_matches('0');
    let all = format!("{whole}{part}");
    if whole.is_empty() || all.len() > 24 || !all.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((all.parse().ok()?, part.len() as u32))
}

/// A rate as it is kept, or `None` when it is no number above 0.
pub fn rate_text(text: &str) -> Option<String> {
    let (n, scale) = decimal(text)?;
    if n == 0 || scale > 10 {
        return None;
    }
    let ten = 10i128.pow(scale);
    Some(if scale == 0 { n.to_string() } else { format!("{}.{:0width$}", n / ten, n % ten, width = scale as usize) })
}

/// `amount` of `from` in `to`, half up.
pub fn exchange(amount: i64, from: &str, rate: &str, to: &str) -> Option<i64> {
    let (n, scale) = decimal(rate)?;
    let top = (amount as i128).checked_mul(n)?.checked_mul(10i128.pow(digits(to)?))?;
    let bottom = 10i128.checked_pow(scale + digits(from)?)?;
    i64::try_from((2 * top + bottom).div_euclid(2 * bottom)).ok().filter(|n| *n <= MOST)
}

/// "80.5" with 2 decimals is 8050. No signs, no commas.
pub fn plain(text: &str, digits: u32) -> Option<i64> {
    let (n, scale) = decimal(text)?;
    let up = digits.checked_sub(scale)?;
    i64::try_from(n * 10i128.pow(up)).ok().filter(|n| *n <= MOST)
}

/// 8050 with 2 decimals is "80.50".
pub fn plain_text(n: i64, digits: u32) -> String {
    if digits == 0 {
        return n.to_string();
    }
    let ten = 10u64.pow(digits);
    let a = n.unsigned_abs();
    format!("{}{}.{:0width$}", if n < 0 { "-" } else { "" }, a / ten, a % ten, width = digits as usize)
}

/// An amount as people of a language write it, without a sign of money.
pub fn written(n: i64, currency: &str, lang: &str) -> String {
    let (group, point) = match lang {
        "es" | "pt-BR" => (".", ","),
        "fr" => ("\u{202f}", ","),
        _ => (",", "."),
    };
    let text = plain_text(n.checked_abs().unwrap_or(i64::MAX), digits(currency).unwrap_or(2));
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 && !(lang == "es" && whole.len() == 4) {
            out.push_str(group);
        }
        out.push(c);
    }
    if !part.is_empty() {
        out.push_str(point);
        out.push_str(part);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// With the sign of its currency where people of the language have one for it, else with its code.
pub fn signed(n: i64, currency: &str, lang: &str) -> String {
    let text = written(n, currency, lang);
    match (lang, currency) {
        ("ko", "KRW") => format!("{text}원"),
        ("ja", "JPY") => format!("{text}円"),
        ("zh-Hans", "CNY") => format!("{text}元"),
        ("en", "USD") => format!("${text}"),
        ("en", "GBP") => format!("£{text}"),
        ("es" | "fr", "EUR") => format!("{text} €"),
        ("pt-BR", "BRL") => format!("R$ {text}"),
        _ => format!("{text} {currency}"),
    }
}

/// Equal parts; what is left over goes one by one from the first.
pub fn split(amount: i64, n: usize) -> Vec<i64> {
    if n == 0 {
        return vec![];
    }
    let (each, left) = (amount.div_euclid(n as i64), amount.rem_euclid(n as i64));
    (0..n as i64).map(|i| each + i64::from(i < left)).collect()
}

/// Parts of `whole` in the proportions of `parts`; their sum is `whole`.
pub fn alike_parts(whole: i64, parts: &[i64]) -> Vec<i64> {
    let sum: i64 = parts.iter().sum();
    let mut seen = 0;
    let mut given = 0;
    parts
        .iter()
        .map(|p| {
            seen += p;
            let upto = portion(whole, seen, sum);
            let part = upto - given;
            given = upto;
            part
        })
        .collect()
}
