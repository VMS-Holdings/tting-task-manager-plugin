//! Exact numbers: fractions for amounts and times, whole units for what is stored.
use plugin_kit::rpc::{Fault, Out, user};
use plugin_kit::serde_json::{Value, json};

/// The largest whole number the screen reads exactly.
pub const TOP: i64 = 9_007_199_254_740_991;
pub const NM: i64 = 1_000_000;
/// 100,000 mm.
pub const LONGEST: i64 = 100_000 * NM;

pub fn too_large() -> Fault {
    user("error.too_large")
}

/// A fraction in lowest terms, the lower number above 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frac {
    n: i128,
    d: i128,
}

fn gcd(a: i128, b: i128) -> i128 {
    if b == 0 { a.abs().max(1) } else { gcd(b, a % b) }
}

impl Frac {
    /// `d` is above 0.
    pub fn new(n: i128, d: i128) -> Self {
        let g = gcd(n, d);
        Frac { n: n / g, d: d / g }
    }

    pub fn whole(n: i64) -> Self {
        Frac { n: n.into(), d: 1 }
    }

    pub fn times(self, o: Self) -> Out<Self> {
        let (g, h) = (gcd(self.n, o.d), gcd(o.n, self.d));
        let n = (self.n / g).checked_mul(o.n / h).ok_or_else(too_large)?;
        let d = (self.d / h).checked_mul(o.d / g).ok_or_else(too_large)?;
        Ok(Frac::new(n, d))
    }

    /// `o` is above 0.
    pub fn over(self, o: Self) -> Out<Self> {
        self.times(Frac { n: o.d, d: o.n })
    }

    pub fn plus(self, o: Self) -> Out<Self> {
        let g = gcd(self.d, o.d);
        let left = self.n.checked_mul(o.d / g).ok_or_else(too_large)?;
        let right = o.n.checked_mul(self.d / g).ok_or_else(too_large)?;
        let d = (self.d / g).checked_mul(o.d).ok_or_else(too_large)?;
        Ok(Frac::new(left.checked_add(right).ok_or_else(too_large)?, d))
    }

    pub fn less(self, o: Self) -> Out<Self> {
        self.plus(Frac { n: -o.n, d: o.d })
    }

    pub fn floor(self) -> Out<i64> {
        fits(self.n.div_euclid(self.d))
    }

    pub fn ceil(self) -> Out<i64> {
        fits(-(-self.n).div_euclid(self.d))
    }

    /// To the nearest, a half away from 0.
    pub fn round(self) -> Out<i64> {
        let twice = self.n.abs().checked_mul(2).and_then(|n| n.checked_add(self.d)).ok_or_else(too_large)?;
        fits(twice / (self.d * 2) * self.n.signum())
    }

    /// The same for what is stored and never shown as it is, such as a volume in 1/1000 mm³.
    pub fn round_wide(self) -> Out<i64> {
        i64::try_from((self.n * 2 + self.d).div_euclid(self.d * 2)).map_err(|_| too_large())
    }

    pub fn max(self, o: Self) -> Out<Self> {
        Ok(if self.less(o)?.n < 0 { o } else { self })
    }

    pub fn float(self) -> f64 {
        self.n as f64 / self.d as f64
    }
}

fn fits(n: i128) -> Out<i64> {
    i64::try_from(n).ok().filter(|v| v.abs() <= TOP).ok_or_else(too_large)
}

pub fn add(a: i64, b: i64) -> Out<i64> {
    fits(i128::from(a) + i128::from(b))
}

/// `per` stored units in one of the unit the screen uses.
pub fn stored(v: f64, per: f64) -> Option<i64> {
    let n = (v * per).round();
    (n.is_finite() && n.abs() <= 9e18).then_some(n as i64)
}

/// A stored number in the unit the screen uses, without a decimal point when it is whole.
pub fn shown(n: i64, per: i64) -> Value {
    if n % per == 0 { json!(n / per) } else { json!(n as f64 / per as f64) }
}

/// A length in mm.
pub fn mm(nm: Option<i64>) -> Value {
    nm.map_or(Value::Null, |n| shown(n, NM))
}

/// A volume in mm³ or an area in mm².
pub fn thousandth(n: Option<i64>) -> Value {
    n.map_or(Value::Null, |n| shown(n, 1000))
}

/// A whole number, also when it came as `12.0`.
pub fn int(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().filter(|f| f.fract() == 0.0 && f.abs() <= TOP as f64).map(|f| f as i64))
}

/// Decimal places of a currency.
pub const CURRENCIES: [(&str, u32); 6] = [("KRW", 0), ("JPY", 0), ("CNY", 2), ("USD", 2), ("EUR", 2), ("BRL", 2)];

pub fn digits(currency: &str) -> u32 {
    CURRENCIES.iter().find(|(c, _)| *c == currency).map_or(2, |(_, d)| *d)
}
