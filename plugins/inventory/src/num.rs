//! Quantities and prices as whole numbers: 0.1 added three times is 0.3. JSON numbers are read as the text they were written in.
use serde_json::{Value, json};

/// Digits after the decimal mark of a quantity.
pub const QTY: u32 = 4;
pub const PRICE: u32 = 3;
/// The largest quantity or price in one field.
pub const TOP: i64 = 999_999_999;

/// `1.5` with 4 digits is 15000. None when it is not a number, or has more digits than that.
pub fn parse(text: &str, digits: u32) -> Option<i64> {
    let (body, exp) = match text.split_once(['e', 'E']) {
        Some((b, e)) => (b, e.parse::<i32>().ok()?),
        None => (text, 0),
    };
    let (minus, body) = body.strip_prefix('-').map_or((false, body), |b| (true, b));
    let (whole, part) = body.split_once('.').unwrap_or((body, "0"));
    if whole.is_empty() || part.is_empty() || !whole.bytes().chain(part.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let all = format!("{whole}{part}");
    let kept = all.trim_end_matches('0');
    if kept.trim_start_matches('0').is_empty() {
        return Some(0);
    }
    let value: i64 = kept.parse().ok()?;
    let shift = digits as i64 + exp as i64 - part.len() as i64 + (all.len() - kept.len()) as i64;
    let n = value.checked_mul(10i64.checked_pow(u32::try_from(shift).ok()?)?)?;
    Some(if minus { -n } else { n })
}

/// A JSON number of at most `TOP` either way.
pub fn given(v: &Value, digits: u32) -> Option<i64> {
    let n = match v {
        Value::Number(n) => parse(&n.to_string(), digits)?,
        Value::String(s) => parse(s.trim(), digits)?,
        _ => return None,
    };
    (n.abs() <= TOP * 10i64.pow(digits)).then_some(n)
}

/// What is wrong with a number that was refused: too large, or else `key`.
pub fn fault(text: &str, comma: bool, key: &'static str) -> &'static str {
    let n = typed(text, comma).and_then(|t| t.parse::<f64>().ok()).or_else(|| text.trim().parse().ok());
    if n.is_some_and(|n: f64| n.is_finite() && n > TOP as f64) { "bad.too_big" } else { key }
}

/// The same for a JSON number.
pub fn fault_of(v: &Value, key: &'static str) -> &'static str {
    fault(&v.as_str().map_or_else(|| v.to_string(), String::from), false, key)
}

pub fn show(n: i64, digits: u32) -> String {
    let scale = 10u64.pow(digits);
    let (whole, part) = (n.unsigned_abs() / scale, n.unsigned_abs() % scale);
    let sign = if n < 0 { "-" } else { "" };
    if part == 0 {
        return format!("{sign}{whole}");
    }
    format!("{sign}{whole}.{}", format!("{part:0w$}", w = digits as usize).trim_end_matches('0'))
}

pub fn json(n: i64, digits: u32) -> Value {
    let scale = 10i64.pow(digits);
    if n % scale == 0 { json!(n / scale) } else { json!(float(n, digits)) }
}

/// The nearest floating point number, for JSON and spreadsheets.
pub fn float(n: i64, digits: u32) -> f64 {
    show(n, digits).parse().unwrap_or_default()
}

pub fn qty(n: i64) -> Value {
    json(n, QTY)
}

pub fn opt(n: Option<i64>) -> Value {
    n.map_or(Value::Null, qty)
}

/// Languages that write 1.234,5 rather than 1,234.5.
pub fn comma_decimal(lang: &str) -> bool {
    ["es", "fr", "pt"].iter().any(|l| lang.starts_with(l))
}

/// What a person typed or a cell held as plain `-1234.5` text. None when it is not a number.
pub fn typed(text: &str, comma: bool) -> Option<String> {
    let mut s: String = text.chars().filter(|c| !c.is_whitespace()).map(half).collect();
    let (group, mark) = if comma { ('.', ',') } else { (',', '.') };
    let digits = s.trim_start_matches('-');
    let whole = digits.split(mark).next().unwrap_or_default();
    let parts: Vec<&str> = whole.split(group).collect();
    if parts.len() > 1 && !parts[0].is_empty() && parts[0].len() <= 3 && parts[1..].iter().all(|p| p.len() == 3) {
        s = s.replace(group, "");
    }
    if comma {
        s = s.replacen(',', ".", 1);
    }
    let body = s.strip_prefix('-').unwrap_or(&s);
    let mut halves = body.split('.');
    let good = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    let ok = halves.next().is_some_and(good) && halves.next().is_none_or(good) && halves.next().is_none();
    ok.then_some(s)
}

/// `typed` as a whole number of at most `TOP` either way.
pub fn cell(text: &str, digits: u32, comma: bool) -> Option<i64> {
    parse(&typed(text, comma)?, digits).filter(|n| n.abs() <= TOP * 10i64.pow(digits))
}

/// Wide letters and digits as plain ones.
pub fn half(c: char) -> char {
    match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        '\u{3000}' => ' ',
        '−' => '-',
        _ => c,
    }
}
