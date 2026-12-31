//! Exact numbers and wall-clock minutes. Nothing here rounds before the last step.
use chrono::{Datelike, Local, NaiveDate, Timelike};
use std::ops::{Add, Mul, Sub};

pub const DAY: i64 = 1440;
/// One day in hundredths of a minute, the unit of every length.
pub const DAY_CM: i64 = 144_000;
const MICRO: i128 = 1_000_000;
/// Digits after the point a person may type. Times 24 and half of it still fit in a millionth.
const TYPED: usize = 4;

/// Decimal text such as `48000.5`, in millionths. No sign, no separators.
pub fn dec(s: &str) -> Option<i128> {
    let (whole, part) = s.split_once('.').unwrap_or((s, ""));
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || whole.len() > 12 || part.len() > 6 || !digits(whole) || !digits(part) || (s.contains('.') && part.is_empty()) {
        return None;
    }
    Some(whole.parse::<i128>().ok()? * MICRO + format!("{part:0<6}").parse::<i128>().ok()?)
}

/// Like `dec`, for what is typed in.
pub fn typed(s: &str) -> Option<i128> {
    dec(s).filter(|_| s.split_once('.').is_none_or(|(_, part)| part.len() <= TYPED))
}

pub fn dec_text(n: i128) -> String {
    let text = format!("{}.{:06}", n / MICRO, n % MICRO);
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frac(i128, i128);

impl Frac {
    pub const ZERO: Frac = Frac(0, 1);

    pub fn new(n: i128, d: i128) -> Self {
        let (mut a, mut b) = (n.abs(), d.abs());
        while b != 0 {
            (a, b) = (b, a % b);
        }
        let g = a.max(1) * d.signum();
        Frac(n / g, d / g)
    }

    pub fn micro(n: i128) -> Self {
        Frac::new(n, MICRO)
    }

    pub fn positive(self) -> bool {
        self.0 > 0
    }

    pub fn is_zero(self) -> bool {
        self.0 == 0
    }

    pub fn abs(self) -> Self {
        Frac(self.0.abs(), self.1)
    }

    pub fn less(self, other: Frac) -> Self {
        if (self - other).0 < 0 { self } else { other }
    }

    /// To a trillionth.
    pub fn fine(self) -> Self {
        const TO: i128 = 1_000_000_000_000;
        if TO % self.1 == 0 { self } else { Frac::new((self * Frac(TO, 1)).round(), TO) }
    }

    pub fn floor(self) -> i128 {
        self.0.div_euclid(self.1)
    }

    pub fn ceil(self) -> i128 {
        -(-self.0).div_euclid(self.1)
    }

    /// Half goes up.
    pub fn round(self) -> i128 {
        (self.0 * 2 + self.1).div_euclid(self.1 * 2)
    }

    /// Six digits after the point, the sign in front.
    pub fn text(self) -> String {
        let n = (self.abs() * Frac(MICRO, 1)).round();
        format!("{}{}.{:06}", if self.0 < 0 && n > 0 { "-" } else { "" }, n / MICRO, n % MICRO)
    }
}

impl Add for Frac {
    type Output = Frac;
    fn add(self, o: Frac) -> Frac {
        Frac::new(self.0 * o.1 + o.0 * self.1, self.1 * o.1)
    }
}

impl Sub for Frac {
    type Output = Frac;
    fn sub(self, o: Frac) -> Frac {
        self + Frac(-o.0, o.1)
    }
}

impl Mul for Frac {
    type Output = Frac;
    fn mul(self, o: Frac) -> Frac {
        // Reduced crosswise first, so that large quantities times large rates still fit.
        let (a, b) = (Frac::new(self.0, o.1), Frac::new(o.0, self.1));
        Frac(a.0 * b.0, a.1 * b.1)
    }
}

/// Digits after the point of a currency.
pub fn digits(currency: &str) -> u32 {
    match currency {
        "KRW" | "JPY" | "VND" | "CLP" | "ISK" | "PYG" | "UGX" | "XAF" | "XOF" | "XPF" | "RWF" | "KMF" | "GNF" | "DJF" | "BIF" | "VUV" => 0,
        "BHD" | "KWD" | "OMR" | "TND" | "JOD" | "LYD" | "IQD" => 3,
        _ => 2,
    }
}

/// Of the smallest unit, `43,050.00`.
pub fn money(n: i64, digits: u32) -> String {
    let one = 10_u64.pow(digits);
    let n_abs = n.unsigned_abs();
    let tail = if digits == 0 { String::new() } else { format!(".{:0w$}", n_abs % one, w = digits as usize) };
    format!("{}{}{tail}", if n < 0 { "-" } else { "" }, commas(&(n_abs / one).to_string()))
}

/// `48000.5` as `48,000.5`.
pub fn commas(number: &str) -> String {
    let (whole, part) = number.split_once('.').map_or((number, ""), |(w, p)| (w, p));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if part.is_empty() { out } else { format!("{out}.{part}") }
}

/// A length as days, hours and minutes, rounded to the minute.
pub fn dhm(cm: i64) -> (i64, i64, i64) {
    let m = (cm.abs() + 50) / 100;
    (m / DAY, m / 60 % 24, m % 60)
}

fn since(d: NaiveDate) -> i64 {
    i64::from(d.num_days_from_ce())
}

pub fn date(s: &str) -> Option<NaiveDate> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' || !s.bytes().enumerate().all(|(i, c)| matches!(i, 4 | 7) || c.is_ascii_digit()) {
        return None;
    }
    NaiveDate::from_ymd_opt(s[..4].parse().ok()?, s[5..7].parse().ok()?, s[8..].parse().ok()?).filter(|d| (1950..2200).contains(&d.year()))
}

/// Days on one line, for whole days and for the minutes below.
pub fn day_of(s: &str) -> Option<i64> {
    date(s).map(since)
}

pub fn day_text(day: i64) -> String {
    NaiveDate::from_num_days_from_ce_opt(day as i32).map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default()
}

/// Monday is 0.
pub fn weekday(day: i64) -> i64 {
    (day + 6).rem_euclid(7)
}

/// `YYYY-MM-DD HH:MM` in minutes. 24:00 is 00:00 of the next day.
pub fn at(s: &str) -> Option<i64> {
    let day = day_of(s.get(..10)?)?;
    let rest = s.get(10..)?.as_bytes();
    let [b' ' | b'T', h1, h2, b':', m1, m2] = rest else { return None };
    if ![h1, h2, m1, m2].iter().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let two = |a: &u8, b: &u8| i64::from(a - b'0') * 10 + i64::from(b - b'0');
    let (h, m) = (two(h1, h2), two(m1, m2));
    ((h < 24 && m < 60) || (h, m) == (24, 0)).then_some(day * DAY + h * 60 + m)
}

pub fn at_text(t: i64) -> String {
    format!("{} {}", day_text(t.div_euclid(DAY)), clock(t))
}

pub fn clock(t: i64) -> String {
    let m = t.rem_euclid(DAY);
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// Now on the wall clock of a place `offset` minutes from UTC, or of this computer.
pub fn now(offset: Option<i64>) -> i64 {
    let local = Local::now();
    let t = match offset {
        Some(m) => local.naive_utc() + chrono::TimeDelta::minutes(m),
        None => local.naive_local(),
    };
    since(t.date()) * DAY + i64::from(t.hour() * 60 + t.minute())
}

pub fn today() -> i64 {
    now(None).div_euclid(DAY)
}

/// `+09:00` in minutes.
pub fn offset(tz: &str) -> Option<i64> {
    let b = tz.as_bytes();
    if b.len() != 6 || b[3] != b':' || !matches!(b[0], b'+' | b'-') {
        return None;
    }
    let (h, m): (i64, i64) = (tz.get(1..3)?.parse().ok()?, tz.get(4..)?.parse().ok()?);
    let all = h * 60 + m;
    (m < 60 && all <= 14 * 60).then_some(if b[0] == b'-' { -all } else { all })
}
