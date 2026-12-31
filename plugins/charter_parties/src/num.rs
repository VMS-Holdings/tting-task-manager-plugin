//! Exact numbers: fractions of whole numbers, and amounts in the smallest unit of a currency. Nothing here uses floating point.
use plugin_kit::serde_json::Value;
use std::cmp::Ordering;
use std::ops::{Add, Mul, Neg, Sub};

/// Digits a person may write after the point, at most.
pub const PLACES: usize = 6;
const WHOLE: usize = 15;

/// Always reduced, with a denominator above 0. What does not fit stays at the largest number instead of wrapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frac {
    n: i128,
    d: i128,
}

fn gcd(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.unsigned_abs(), b.unsigned_abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    i128::try_from(a).unwrap_or(1).max(1)
}

impl Frac {
    pub const ZERO: Frac = Frac { n: 0, d: 1 };

    pub fn new(n: i128, d: i128) -> Self {
        if d == 0 {
            return Frac::ZERO;
        }
        let g = gcd(n, d);
        let (n, d) = (n / g, d / g);
        if d < 0 { Frac { n: n.saturating_neg(), d: d.saturating_neg() } } else { Frac { n, d } }
    }

    pub fn int(n: i128) -> Self {
        Frac { n, d: 1 }
    }

    pub fn over(self, d: i128) -> Self {
        self * Frac::new(1, d)
    }

    pub fn is_zero(self) -> bool {
        self.n == 0
    }

    /// Down to a whole number.
    pub fn floor(self) -> i128 {
        self.n.div_euclid(self.d)
    }

    /// In units of `1 / 10^places`. A half goes away from zero.
    pub fn round(self, places: u32) -> i128 {
        let x = self * Frac::int(10_i128.pow(places));
        let up = x.n.unsigned_abs().saturating_mul(2).saturating_add(x.d.unsigned_abs()) / x.d.unsigned_abs().saturating_mul(2);
        let up = i128::try_from(up).unwrap_or(i128::MAX);
        if x.n < 0 { -up } else { up }
    }

    /// Decimal text without zeros at the end.
    pub fn text(self, places: u32) -> String {
        trim(&money(self.round(places), places))
    }
}

impl Add for Frac {
    type Output = Frac;
    fn add(self, o: Frac) -> Frac {
        let g = gcd(self.d, o.d);
        let n = self.n.saturating_mul(o.d / g).saturating_add(o.n.saturating_mul(self.d / g));
        Frac::new(n, (self.d / g).saturating_mul(o.d))
    }
}

impl Neg for Frac {
    type Output = Frac;
    fn neg(self) -> Frac {
        Frac { n: self.n.saturating_neg(), d: self.d }
    }
}

impl Sub for Frac {
    type Output = Frac;
    fn sub(self, o: Frac) -> Frac {
        self + -o
    }
}

impl Mul for Frac {
    type Output = Frac;
    fn mul(self, o: Frac) -> Frac {
        let (a, b) = (gcd(self.n, o.d), gcd(o.n, self.d));
        Frac::new((self.n / a).saturating_mul(o.n / b), (self.d / b).saturating_mul(o.d / a))
    }
}

impl PartialOrd for Frac {
    fn partial_cmp(&self, o: &Frac) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Ord for Frac {
    fn cmp(&self, o: &Frac) -> Ordering {
        (*self - *o).n.cmp(&0)
    }
}

/// Decimal text such as `-1500.25`, without separators.
pub fn dec(s: &str) -> Option<Frac> {
    let (minus, body) = s.strip_prefix('-').map_or((false, s), |b| (true, b));
    let (whole, part) = body.split_once('.').unwrap_or((body, ""));
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || whole.len() > WHOLE || part.len() > PLACES || !digits(whole) || !digits(part) || body.ends_with('.') {
        return None;
    }
    let n: i128 = format!("{whole}{part}").parse().ok()?;
    let f = Frac::new(n, 10_i128.pow(part.len() as u32));
    Some(if minus { -f } else { f })
}

/// A number of the stored terms. None: not there.
pub fn frac(v: &Value) -> Option<Frac> {
    v.as_str().and_then(dec)
}

/// An amount in the smallest unit, as text with all digits of the currency.
pub fn money(minor: i128, digits: u32) -> String {
    let minus = if minor < 0 { "-" } else { "" };
    let abs = minor.unsigned_abs();
    if digits == 0 {
        return format!("{minus}{abs}");
    }
    let unit = 10_u128.pow(digits);
    format!("{minus}{}.{:0w$}", abs / unit, abs % unit, w = digits as usize)
}

pub fn trim(s: &str) -> String {
    if !s.contains('.') {
        return s.to_string();
    }
    let t = s.trim_end_matches('0').trim_end_matches('.');
    if t == "-0" { "0".into() } else { t.to_string() }
}

/// Text of `money` back into the smallest unit.
pub fn minor(s: &str, digits: u32) -> Option<i128> {
    dec(s).map(|f| f.round(digits))
}

/// `1234567.5` as `1,234,567.5`, for texts the server writes.
pub fn comma(s: &str) -> String {
    let (minus, body) = s.strip_prefix('-').map_or(("", s), |b| ("-", b));
    let (whole, part) = body.split_once('.').map_or((body, None), |(w, p)| (w, Some(p)));
    let mut out = String::from(minus);
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if let Some(p) = part {
        out.push('.');
        out.push_str(p);
    }
    out
}

/// Digits after the point of a currency (ISO 4217).
pub fn digits(currency: &str) -> u32 {
    match currency {
        "BIF" | "CLP" | "DJF" | "GNF" | "ISK" | "JPY" | "KMF" | "KRW" | "PYG" | "RWF" | "UGX" | "UYI" | "VND" | "VUV" | "XAF" | "XOF" | "XPF" => 0,
        "BHD" | "IQD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => 3,
        _ => 2,
    }
}
