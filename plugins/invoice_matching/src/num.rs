//! Numbers. Amounts are whole numbers in the smallest unit of their currency, everything else is decimal text. No floats.
use plugin_kit::rpc::{Out, user};
use std::cmp::Ordering;
use std::fmt;

/// 15 digits: an amount by a rate, a quantity by a price and a percent of either still fit into `i128`.
const MINOR_MAX: i128 = 1_000_000_000_000_000;
const QTY_MAX: Dec = Dec { n: 10_000_000_000, scale: 0 };
const PRICE_MAX: Dec = Dec { n: 1_000_000_000_000, scale: 0 };
const PARTS: u32 = 5;
const RATE_DIGITS: u32 = 10;
const SCALE_MAX: u32 = 30;

/// `n` / 10^`scale`. The scale stays as it was written: the last digit of a price says how far it was rounded.
#[derive(Clone, Copy, Debug, Default)]
pub struct Dec {
    n: i128,
    scale: u32,
}

fn ten(p: u32) -> Option<i128> {
    10i128.checked_pow(p)
}

/// Half goes away from zero.
fn div_round(a: i128, b: i128) -> Option<i128> {
    let (q, r) = (a.checked_div(b)?, a.checked_rem(b)?);
    let up = r.unsigned_abs() >= b.unsigned_abs() - r.unsigned_abs();
    Some(if up { q + if (a < 0) == (b < 0) { 1 } else { -1 } } else { q })
}

impl Dec {
    pub const ZERO: Dec = Dec { n: 0, scale: 0 };

    pub fn new(n: i128, scale: u32) -> Self {
        Dec { n, scale }
    }

    pub fn int(n: i128) -> Self {
        Dec { n, scale: 0 }
    }

    /// Plain decimal text, as the storage keeps it.
    pub fn of(text: &str) -> Option<Self> {
        let (minus, body) = text.strip_prefix('-').map_or((false, text), |b| (true, b));
        let (whole, part) = body.split_once('.').unwrap_or((body, ""));
        let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
        if whole.is_empty() || !digits(whole) || !digits(part) || part.len() > SCALE_MAX as usize || whole.len() + part.len() > 36 {
            return None;
        }
        let n: i128 = format!("{whole}{part}").parse().ok()?;
        Some(Dec { n: if minus { -n } else { n }, scale: part.len() as u32 })
    }

    pub fn is_zero(self) -> bool {
        self.n == 0
    }

    pub fn is_neg(self) -> bool {
        self.n < 0
    }

    pub fn scale(self) -> u32 {
        self.scale
    }

    pub fn neg(self) -> Self {
        Dec { n: -self.n, ..self }
    }

    pub fn abs(self) -> Self {
        Dec { n: self.n.abs(), ..self }
    }

    pub fn trim(mut self) -> Self {
        while self.scale > 0 && self.n % 10 == 0 {
            self.n /= 10;
            self.scale -= 1;
        }
        self
    }

    fn at(self, scale: u32) -> Option<i128> {
        self.n.checked_mul(ten(scale.checked_sub(self.scale)?)?)
    }

    pub fn mul(self, o: Dec) -> Option<Dec> {
        let (a, b) = (self.trim(), o.trim());
        Some(Dec { n: a.n.checked_mul(b.n)?, scale: a.scale + b.scale })
    }

    pub fn add(self, o: Dec) -> Option<Dec> {
        let scale = self.scale.max(o.scale);
        Some(Dec { n: self.at(scale)?.checked_add(o.at(scale)?)?, scale })
    }

    pub fn sub(self, o: Dec) -> Option<Dec> {
        self.add(o.neg())
    }

    pub fn round(self, digits: u32) -> Option<Dec> {
        let n = if self.scale <= digits { self.at(digits)? } else { div_round(self.n, ten(self.scale - digits)?)? };
        Some(Dec { n, scale: digits })
    }

    pub fn div(self, o: Dec, digits: u32) -> Option<Dec> {
        let (a, b) = (self.trim(), o.trim());
        let up = digits + b.scale;
        let (top, bottom) = if up >= a.scale { (a.n.checked_mul(ten(up - a.scale)?)?, b.n) } else { (a.n, b.n.checked_mul(ten(a.scale - up)?)?) };
        Some(Dec { n: div_round(top, bottom)?, scale: digits })
    }

    /// In the smallest unit of a currency with `digits`.
    pub fn minor(self, digits: u32) -> Option<i128> {
        Some(self.round(digits)?.n)
    }

    /// At most ten digits that count.
    fn significant(self) -> Option<Dec> {
        let d = self.trim();
        let len = d.n.unsigned_abs().to_string().len() as u32;
        if len <= RATE_DIGITS { Some(d) } else if len - RATE_DIGITS <= d.scale { d.round(d.scale - (len - RATE_DIGITS)).map(Dec::trim) } else { None }
    }
}

impl PartialEq for Dec {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Dec {}
impl PartialOrd for Dec {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Dec {
    fn cmp(&self, o: &Self) -> Ordering {
        let (a, b) = (self.trim(), o.trim());
        let scale = a.scale.max(b.scale);
        match (a.at(scale), b.at(scale)) {
            (Some(x), Some(y)) => x.cmp(&y),
            // One of them is too large to be written with the digits of the other, so the whole parts differ.
            _ => (a.n / ten(a.scale).unwrap_or(i128::MAX)).cmp(&(b.n / ten(b.scale).unwrap_or(i128::MAX))),
        }
    }
}

impl fmt::Display for Dec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let digits = format!("{:0>width$}", self.n.unsigned_abs(), width = self.scale as usize + 1);
        let (whole, part) = digits.split_at(digits.len() - self.scale as usize);
        write!(f, "{}{whole}{}{part}", if self.n < 0 { "-" } else { "" }, if part.is_empty() { "" } else { "." })
    }
}

/// How many decimals a currency has (ISO 4217).
pub fn digits(currency: &str) -> u32 {
    match currency {
        "JPY" | "KRW" | "VND" | "CLP" | "ISK" | "UGX" | "XAF" | "XOF" | "XPF" | "PYG" | "RWF" | "KMF" | "GNF" | "DJF" | "BIF" | "VUV" => 0,
        "KWD" | "BHD" | "OMR" | "JOD" | "TND" | "IQD" | "LYD" => 3,
        _ => 2,
    }
}

pub fn money_text(minor: i128, currency: &str) -> String {
    Dec::new(minor, digits(currency)).to_string()
}

pub fn money_dec(minor: i128, currency: &str) -> Dec {
    Dec::new(minor, digits(currency))
}

/// `amount` in another currency.
pub fn convert(minor: i128, currency: &str, rate: Dec, into: &str) -> Option<i128> {
    money_dec(minor, currency).mul(rate)?.minor(digits(into))
}

/// Percent of `part` in `whole`: two decimals, four when two would show nothing.
pub fn percent(part: Dec, whole: Dec) -> Option<Dec> {
    let hundred = part.mul(Dec::int(100))?;
    let two = hundred.div(whole, 2)?;
    Some(if two.is_zero() && !part.is_zero() { hundred.div(whole, 4)? } else { two }.trim())
}

/// `excess` is more than `limit` percent of `whole`. Exactly the limit is within it. Of nothing, anything is too much.
pub fn beyond(excess: Dec, whole: Dec, limit: Dec) -> bool {
    if excess <= Dec::ZERO {
        return false;
    }
    if whole <= Dec::ZERO {
        return true;
    }
    match (excess.mul(Dec::int(100)), limit.mul(whole)) {
        (Some(a), Some(b)) => a > b,
        _ => true,
    }
}

/// A number as someone wrote it, and the other way to read it when `1,234` could be both.
#[derive(Debug, Clone, Copy)]
pub struct Seen {
    pub value: Dec,
    pub other: Option<Dec>,
}

fn grouped(body: &str, mark: char) -> Option<String> {
    let mut parts = body.split(mark);
    let first = parts.next()?;
    let rest: Vec<&str> = parts.collect();
    let good = !first.is_empty() && first.len() <= 3 && rest.last().is_some_and(|p| p.len() == 3) && rest.iter().all(|p| p.len() == 3 || p.len() == 2);
    good.then(|| body.replace(mark, ""))
}

/// Reads `1,234.50`, `1.234,50`, `(120.00)`, `USD 1 234,50`.
pub fn read(text: &str) -> Option<Seen> {
    let wide: String = text.chars().map(|c| match c {
        '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32).unwrap_or(c),
        '−' | '–' | '－' => '-',
        '，' => ',',
        '．' => '.',
        c => c,
    }).collect();
    let t = wide.trim();
    let minus = (t.starts_with('(') && t.ends_with(')')) || t.contains('-');
    let t = t.trim_start_matches('(').trim_end_matches(')');
    let t = t.trim_matches(|c: char| !c.is_ascii_digit() && c != '.' && c != ',').trim_end_matches(['.', ',']);
    let body: String = t.chars().filter(|c| !c.is_whitespace() && *c != '\'' && *c != '’').collect();
    if !body.bytes().any(|b| b.is_ascii_digit()) || !body.bytes().all(|b| b.is_ascii_digit() || b == b'.' || b == b',') || body.len() > 40 {
        return None;
    }
    // "25 0.48" is two numbers: a space only parts groups of three.
    let mut spaced = t.split_whitespace();
    spaced.next()?;
    if spaced.any(|p| p.split(['.', ',']).next().is_none_or(|g| g.len() != 3)) {
        return None;
    }
    let dec = |s: String| Dec::of(&if s.starts_with('.') { format!("0{s}") } else { s }).map(|d| if minus { d.neg() } else { d });
    let (dots, commas) = (body.matches('.').count(), body.matches(',').count());
    let one = |value| Some(Seen { value, other: None });
    if dots > 0 && commas > 0 {
        let point = if body.rfind('.') > body.rfind(',') { '.' } else { ',' };
        let group = if point == '.' { ',' } else { '.' };
        let (whole, part) = body.rsplit_once(point)?;
        if whole.contains(point) {
            return None;
        }
        return one(dec(format!("{}.{part}", grouped(whole, group)?))?);
    }
    let mark = if commas > 0 { ',' } else { '.' };
    match dots + commas {
        0 => one(dec(body)?),
        1 => {
            let (whole, part) = body.split_once(mark)?;
            let point = dec(format!("{whole}.{part}"))?;
            if part.len() != 3 || whole.is_empty() || whole.len() > 3 || whole.starts_with('0') {
                return one(point);
            }
            let group = dec(format!("{whole}{part}"))?;
            Some(if mark == ',' { Seen { value: group, other: Some(point) } } else { Seen { value: point, other: Some(group) } })
        }
        _ => one(dec(grouped(&body, mark)?)?),
    }
}

fn within(d: Dec, max: Dec, parts: u32) -> Option<Dec> {
    (d.trim().scale <= parts && d.abs() < max).then_some(if d.scale > parts { d.trim() } else { d })
}

pub fn qty(d: Dec) -> Option<Dec> {
    within(d.trim(), QTY_MAX, PARTS)
}

pub fn price(d: Dec) -> Option<Dec> {
    within(d, PRICE_MAX, PARTS)
}

/// The amount in the smallest unit. A currency without decimals settles what `1.234` means.
pub fn money(s: Seen, currency: &str) -> Option<i64> {
    let fits = |d: &Dec| d.trim().scale <= digits(currency) && d.abs() < Dec::int(MINOR_MAX);
    let d = Some(s.value).filter(fits).or(s.other.filter(fits))?;
    d.minor(digits(currency)).filter(|m| m.abs() < MINOR_MAX).and_then(|m| i64::try_from(m).ok())
}

pub fn rate(d: Dec) -> Option<Dec> {
    d.significant().filter(|d| *d > Dec::ZERO && d.scale <= 20 && *d < Dec::int(10_000_000_000))
}

/// What a person typed into a field. Empty is no value.
pub fn typed<T>(text: &str, fit: impl FnOnce(Seen) -> Option<T>) -> Out<Option<T>> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    read(text).and_then(fit).map(Some).ok_or_else(|| user("error.number"))
}

/// Up to how much price × quantity may be off because the price was rounded: half of its last decimal for each piece.
pub fn slack(price: Option<Dec>, qty: Option<Dec>) -> Dec {
    match (price, qty) {
        (Some(p), Some(q)) if p.scale > 0 => Dec::new(5, p.scale + 1).mul(q.abs()).unwrap_or(Dec::ZERO),
        _ => Dec::ZERO,
    }
}

/// With marks between thousands, for letters and cards.
pub fn pretty(text: &str) -> String {
    let (minus, body) = text.strip_prefix('-').map_or(("", text), |b| ("-", b));
    let (whole, part) = body.split_once('.').map_or((body, None), |(w, p)| (w, Some(p)));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    format!("{minus}{out}{}", part.map(|p| format!(".{p}")).unwrap_or_default())
}
