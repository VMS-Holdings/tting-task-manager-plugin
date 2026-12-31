//! Decimals as whole numbers. Halves are rounded away from zero, and what does not fit is an error, never a wrong number.
use plugin_kit::serde_json::{Number, Value, json};

/// Decimals kept of a quantity, a price, a percent and an exchange rate.
pub const QTY: u32 = 3;
pub const PRICE: u32 = 4;
pub const PCT: u32 = 4;
pub const RATE: u32 = 10;
/// Decimals of a unit price while quotes are compared.
pub const FINE: u32 = 10;

pub const ONE: i64 = 10_i64.pow(RATE);
pub const ONE_QTY: i64 = 10_i64.pow(QTY);
pub const PCT_ONE: i64 = 10_i64.pow(PCT);
pub const PCT_TOP: i64 = 100 * PCT_ONE;
pub const QTY_TOP: i64 = 9_999_999 * 10_i64.pow(QTY);
pub const PRICE_TOP: i64 = 99_999_999_999 * 10_i64.pow(PRICE);
pub const RATE_TOP: i64 = 100_000_000 * ONE;
/// The largest amount a screen can still show digit by digit.
pub const MONEY_TOP: i128 = 9_000_000_000_000_000;

pub fn ten(n: u32) -> i128 {
    10_i128.pow(n)
}

/// `a / b` for a positive `b`.
pub fn div(a: i128, b: i128) -> i128 {
    let (q, r) = (a / b, (a % b).abs());
    if r >= b - r { q + a.signum() } else { q }
}

/// `1234.5` with `places` decimals kept. None for anything else, also for more decimals than that.
pub fn parse(text: &str, places: u32) -> Option<i64> {
    let text = text.trim();
    let (minus, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    let part = part.trim_end_matches('0');
    let plain = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || !plain(whole) || !plain(part) || part.len() > places as usize {
        return None;
    }
    let all = format!("{whole}{part:0<width$}", width = places as usize);
    let n: i64 = all.parse().ok()?;
    Some(if minus { -n } else { n })
}

/// Without the zeros at the end: `19.8`.
pub fn text(n: i128, places: u32) -> String {
    let (top, sign) = (ten(places), if n < 0 { "-" } else { "" });
    let part = format!("{:0width$}", n.abs() % top, width = places as usize);
    let part = part.trim_end_matches('0');
    let dot = if part.is_empty() || places == 0 {
        ""
    } else {
        "."
    };
    format!(
        "{sign}{}{dot}{}",
        n.abs() / top,
        if places == 0 { "" } else { part }
    )
}

/// A number or a text of the screen. Its own digits are read, not its floating value.
pub fn read(v: &Value, places: u32) -> Option<i64> {
    match v {
        Value::String(s) => parse(s, places),
        Value::Number(n) => parse(&n.to_string(), places),
        _ => None,
    }
}

/// A quantity as the number the screen gets.
pub fn qty(n: i64) -> Value {
    match n % 1000 {
        0 => json!(n / 1000),
        _ => text(n.into(), QTY)
            .parse::<Number>()
            .map_or(Value::Null, Value::Number),
    }
}

pub fn digits(currency: &str) -> u32 {
    if matches!(currency, "KRW" | "JPY") {
        0
    } else {
        2
    }
}

pub fn money(n: i64, currency: &str) -> Value {
    json!(text(n.into(), digits(currency)))
}

fn fits(n: i128) -> Option<i64> {
    (n.abs() <= MONEY_TOP).then_some(n as i64)
}

/// What one unit costs after its discount, with `PRICE + PCT + 2` decimals so that nothing is lost.
fn net(price: i64, off: Option<i64>, pct: Option<i64>) -> i128 {
    match pct {
        Some(p) => i128::from(price) * i128::from(PCT_TOP - p),
        None => i128::from(price - off.unwrap_or(0)) * i128::from(PCT_TOP),
    }
}

/// The discounted unit price, rounded to the decimals of a price.
pub fn net_price(price: i64, off: Option<i64>, pct: Option<i64>) -> i64 {
    div(net(price, off, pct), PCT_TOP.into()) as i64
}

/// Quantity × discounted unit price, in the smallest unit of the currency.
pub fn line(
    qty: i64,
    price: i64,
    off: Option<i64>,
    pct: Option<i64>,
    currency: &str,
) -> Option<i64> {
    let low = ten(QTY + PRICE + PCT + 2 - digits(currency));
    fits(div(i128::from(qty).checked_mul(net(price, off, pct))?, low))
}

pub fn share(amount: i64, pct: i64) -> i64 {
    div(i128::from(amount) * i128::from(pct), PCT_TOP.into()) as i64
}

/// An amount in another currency.
pub fn exchange(amount: i64, from: &str, rate: i64, to: &str) -> Option<i64> {
    let up = i128::from(amount) * i128::from(rate);
    fits(div(
        up.checked_mul(ten(digits(to)))?,
        ten(RATE + digits(from)),
    ))
}

fn gcd(a: i128, b: i128) -> i128 {
    if b == 0 {
        a.abs().max(1)
    } else {
        gcd(b, a % b)
    }
}

/// The discounted unit price in the base currency with `FINE` decimals. `charges`: the total and the sum of the lines, to spread
/// freight and the like in proportion. Rounded once, so that equal prices stay equal.
pub fn compared(
    price: i64,
    off: Option<i64>,
    pct: Option<i64>,
    charges: Option<(i64, i64)>,
    rate: i64,
) -> Option<i128> {
    let (total, lines) = charges.filter(|(_, lines)| *lines > 0).unwrap_or((1, 1));
    // net has 10 decimals like the result, so only the decimals of the rate go.
    let mut up = [net(price, off, pct), i128::from(total), i128::from(rate)];
    let mut down = [i128::from(lines), ten(RATE)];
    for u in &mut up {
        for d in &mut down {
            let g = gcd(*u, *d);
            *u /= g;
            *d /= g;
        }
    }
    let top = up[0].checked_mul(up[1])?.checked_mul(up[2])?;
    Some(div(top, down[0] * down[1]))
}

/// A compared price with the decimals of its currency.
pub fn shown(value: i128, currency: &str) -> String {
    let d = digits(currency);
    text(div(value, ten(FINE - d)), d)
}

/// `cost` over `amounts` in proportion. What is left over goes to the largest, the first of equals.
pub fn spread(cost: i64, amounts: &[i64]) -> Vec<i64> {
    let all: i128 = amounts.iter().map(|a| i128::from(*a)).sum();
    if all <= 0 {
        return vec![0; amounts.len()];
    }
    let mut out: Vec<i64> = amounts
        .iter()
        .map(|a| (i128::from(cost) * i128::from(*a) / all) as i64)
        .collect();
    let left = cost - out.iter().sum::<i64>();
    if let Some(top) = (0..amounts.len()).rev().max_by_key(|i| amounts[*i]) {
        out[top] += left;
    }
    out
}

/// The average of whole stars with one decimal.
pub fn stars(sum: i64, n: i64) -> Option<String> {
    (n > 0)
        .then(|| div(i128::from(sum) * 10, n.into()))
        .map(|v| format!("{}.{}", v / 10, v % 10))
}
