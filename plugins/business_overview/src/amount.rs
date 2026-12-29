//! Numbers as reports and people write them, amounts in the smallest unit of a currency, and names that are the same.
use serde_json::{Value, json};

pub const CURRENCIES: [&str; 8] = ["KRW", "JPY", "USD", "EUR", "CNY", "BRL", "MXN", "GBP"];
/// Of the smallest unit of an amount, and of thousandths of a quantity.
pub const TOP: i64 = 1_000_000_000_000;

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

/// Halves go away from zero.
pub fn div_round(n: i128, d: i128) -> i64 {
    let q = (n.abs() * 2 + d.abs()) / (d.abs() * 2);
    (if (n < 0) == (d < 0) { q } else { -q }).clamp(i64::MIN as i128, i64::MAX as i128) as i64
}

/// Tenths of a percent.
pub fn rate(part: i64, whole: i64) -> Option<i64> {
    (whole > 0).then(|| div_round(part as i128 * 1000, whole as i128))
}

/// What stands between thousands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    Comma,
    Dot,
    Space,
}

impl Style {
    pub fn of_lang(lang: &str) -> Self {
        match lang {
            "es" | "pt-BR" => Style::Dot,
            "fr" => Style::Space,
            _ => Style::Comma,
        }
    }

    pub fn named(s: &str) -> Option<Self> {
        match s {
            "1,234.5" => Some(Style::Comma),
            "1.234,5" => Some(Style::Dot),
            "1 234,5" => Some(Style::Space),
            _ => None,
        }
    }

    /// The only way to read a number that has marks one way cannot explain.
    pub fn shown_by(s: &str) -> Option<Self> {
        let ok: Vec<Style> = [Style::Comma, Style::Dot, Style::Space].into_iter().filter(|st| read(s, *st).is_some()).collect();
        match ok[..] {
            [Style::Comma] => Some(Style::Comma),
            [Style::Dot] | [Style::Dot, Style::Space] => Some(Style::Dot),
            [Style::Space] => Some(Style::Space),
            _ => None,
        }
    }
}

/// `m / 10^e`. `worded`: a unit such as 만 stood by the number.
#[derive(Clone, Copy, Debug)]
pub struct Num {
    m: i128,
    e: u32,
    pub worded: bool,
}

impl Num {
    pub fn times(self, by: i64) -> Option<Self> {
        Some(Num { m: self.m.checked_mul(by as i128)?, ..self })
    }

    fn whole(&self) -> bool {
        self.m % 10i128.pow(self.e) == 0
    }

    fn scaled(&self, by: i128) -> Option<i64> {
        let n = div_round(self.m.checked_mul(by)?, 10i128.pow(self.e));
        (n.abs() <= TOP).then_some(n)
    }

    pub fn qty(&self) -> Option<i64> {
        self.scaled(1000)
    }
}

const MONEY: [&str; 38] = [
    "krw", "jpy", "usd", "eur", "cny", "brl", "mxn", "gbp", "rmb", "won", "yen", "yuan", "euros", "euro", "dollars", "dólares", "reais", "pesos", "us$", "r$", "mx$", "원", "円", "元", "圆", "圓", "块", "₩",
    "￦", "$", "€", "¥", "￥", "£", "엔", "달러", "유로", "위안",
];
/// (word, times, stands inside a larger unit)
const UNITS: [(&str, i64, bool); 29] = [
    ("millones", 1_000_000, false), ("millions", 1_000_000, false), ("milhões", 1_000_000, false), ("million", 1_000_000, false), ("millón", 1_000_000, false), ("milhão", 1_000_000, false),
    ("thousand", 1000, false), ("mille", 1000, false), ("mil", 1000, true), ("mn", 1_000_000, false), ("bn", 1_000_000_000, false), ("M", 1_000_000, false), ("k", 1000, false), ("K", 1000, false),
    ("십", 10, true), ("백", 100, true), ("천", 1000, true), ("十", 10, true), ("百", 100, true), ("千", 1000, true),
    ("만", 10_000, false), ("万", 10_000, false), ("萬", 10_000, false), ("억", 100_000_000, false), ("億", 100_000_000, false), ("亿", 100_000_000, false),
    ("조", 1_000_000_000_000, false), ("兆", 1_000_000_000_000, false), ("B", 1_000_000_000, false),
];
const MINUS: &str = "-−–—△▲－";

fn space(c: char) -> bool {
    c.is_whitespace() || c == '\u{202f}' || c == '\u{a0}'
}

/// One run of digits with its marks: `1,234.5`. Groups that are not of three do not pass.
fn plain(s: &str, style: Style) -> Option<(i128, u32)> {
    let (group, point): (&[char], &[char]) = match style {
        Style::Comma => (&[',', '\''], &['.']),
        Style::Dot => (&['.', '\''], &[',']),
        Style::Space => (&[' '], &[',', '.']),
    };
    let (whole, part) = s.split_once(point).unwrap_or((s, ""));
    if part.len() > 9 || !part.bytes().all(|b| b.is_ascii_digit()) || (s.contains(point) && part.is_empty()) {
        return None;
    }
    let groups: Vec<&str> = whole.split(group).collect();
    let even = groups.len() == 1 || ((1..=3).contains(&groups[0].len()) && groups[1..].iter().all(|g| g.len() == 3));
    let digits = groups.concat();
    if !even || digits.is_empty() || digits.len() > 18 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((format!("{digits}{part}").parse().ok()?, part.len() as u32))
}

/// Nothing for an empty cell, a lone dash and anything that is not one number.
pub fn read(s: &str, style: Style) -> Option<Num> {
    let s: String = s
        .chars()
        .map(|c| match c {
            '０'..='９' => char::from(b'0' + (c as u32 - '０' as u32) as u8),
            '，' => ',',
            '．' => '.',
            '（' => '(',
            '）' => ')',
            '’' => '\'',
            c if space(c) => ' ',
            c => c,
        })
        .collect();
    let mut s = s.trim();
    let mut minus = false;
    if let Some(inside) = s.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
        (minus, s) = (true, inside.trim());
    }
    loop {
        let before = s;
        if let Some(c) = s.chars().next().filter(|c| MINUS.contains(*c) || *c == '+') {
            if minus && c != '+' {
                return None;
            }
            minus |= c != '+';
            s = s[c.len_utf8()..].trim_start();
        }
        let low = s.to_lowercase();
        if low.len() == s.len() {
            if let Some(m) = MONEY.iter().find(|m| low.starts_with(**m)) {
                s = s[m.len()..].trim_start();
            } else if let Some(m) = MONEY.iter().find(|m| low.ends_with(**m)) {
                s = s[..s.len() - m.len()].trim_end();
            }
        }
        if s == before {
            break;
        }
    }
    // 1억 2천만: small units add up inside a larger one.
    let (mut total, mut section, mut worded) = ((0i128, 0u32), (0i128, 0u32), false);
    let mut one: Option<(i128, u32)> = None;
    let add = |a: (i128, u32), b: (i128, u32)| {
        let e = a.1.max(b.1);
        Some((a.0.checked_mul(10i128.pow(e - a.1))?.checked_add(b.0.checked_mul(10i128.pow(e - b.1))?)?, e))
    };
    let mut rest = s;
    if rest.is_empty() {
        return None;
    }
    while !rest.is_empty() {
        let c = rest.chars().next()?;
        if c.is_ascii_digit() {
            if one.is_some() {
                return None;
            }
            let mut end = 0;
            let b = rest.as_bytes();
            while end < b.len() && (b[end].is_ascii_digit() || (b",.' ".contains(&b[end]) && b.get(end + 1).is_some_and(u8::is_ascii_digit) && (b[end] != b' ' || style == Style::Space))) {
                end += 1;
            }
            one = Some(plain(&rest[..end], style)?);
            rest = rest[end..].trim_start();
            continue;
        }
        let (w, by, small) = UNITS.iter().find(|u| rest.starts_with(u.0))?;
        // A unit word starts a number only in 천만, 백만.
        if one.is_none() && section.0 == 0 && !small {
            return None;
        }
        let n = one.take();
        if *small {
            let n = n.unwrap_or((1, 0));
            section = add(section, (n.0.checked_mul(*by as i128)?, n.1))?;
        } else {
            let n = add(section, n.unwrap_or((0, 0)))?;
            total = add(total, (n.0.checked_mul(*by as i128)?, n.1))?;
            section = (0, 0);
        }
        worded = true;
        rest = rest[w.len()..].trim_start();
    }
    let sum = add(total, add(section, one.unwrap_or((0, 0)))?)?;
    Some(Num { m: if minus { -sum.0 } else { sum.0 }, e: sum.1, worded })
}

/// `30`, `30개`, `30 EA`.
pub fn read_qty(s: &str, style: Style) -> Option<Num> {
    read(s, style).or_else(|| {
        let cut = s.trim().trim_end_matches(|c: char| c.is_alphabetic() || c == '.');
        (cut.len() < s.trim().len()).then(|| read(cut, style)).flatten()
    })
}

/// How amounts are read and written: the currency, and the language of the screen.
#[derive(Clone, Debug)]
pub struct Money {
    pub cur: String,
    pub lang: String,
}

impl Money {
    pub fn places(&self) -> u32 {
        if ["KRW", "JPY"].contains(&self.cur.as_str()) { 0 } else { 2 }
    }

    pub fn minor(&self, n: Num) -> Option<i64> {
        n.scaled(10i128.pow(self.places()))
    }

    /// Typed by a person: the way of the language first, then any way that reads it.
    pub fn typed(&self, s: &str) -> Option<i64> {
        let n = typed(s, &self.lang, read)?;
        if self.places() == 0 && !n.whole() { None } else { self.minor(n) }
    }

    /// The usual notation, for an assistant.
    pub fn plain(&self, minor: i64) -> Value {
        if self.places() == 0 || minor % 100 == 0 { json!(minor / 10i64.pow(self.places())) } else { json!(minor as f64 / 100.0) }
    }

    /// An amount an assistant wrote as a number.
    pub fn of_json(&self, v: &Value) -> Option<i64> {
        match v {
            Value::Number(n) => self.minor(read(&n.to_string(), Style::Comma)?),
            Value::String(s) => self.typed(s),
            _ => None,
        }
    }

    /// The digits without the currency. `always`: with both decimals even when they are 0.
    pub fn digits(&self, minor: i64, always: bool) -> String {
        let unit = 10u64.pow(self.places());
        let (whole, part) = (minor.unsigned_abs() / unit, minor.unsigned_abs() % unit);
        let mut out = format!("{}{}", if minor < 0 { "-" } else { "" }, grouped(whole, &self.lang));
        if self.places() > 0 && (part > 0 || always) {
            out += &format!("{}{part:02}", point(&self.lang));
        }
        out
    }

    /// `14,200원`, `$1,234.50`, `1.234,50 €`: the same as `money` in ui/core.js.
    pub fn show(&self, minor: i64) -> String {
        let n = self.digits(minor.abs(), false);
        let sign = if minor < 0 { "-" } else { "" };
        match (self.lang.as_str(), self.cur.as_str()) {
            ("ko", "KRW") => return format!("{sign}{n}원"),
            ("ja", "JPY") => return format!("{sign}{n}円"),
            _ => {}
        }
        let mark = match self.cur.as_str() {
            "KRW" => "₩",
            "JPY" | "CNY" => "¥",
            "EUR" => "€",
            "BRL" => "R$",
            "GBP" => "£",
            _ => "$",
        };
        match self.lang.as_str() {
            "es" | "fr" => format!("{sign}{n}\u{a0}{mark}"),
            "pt-BR" => format!("{sign}{mark}\u{a0}{n}"),
            _ => format!("{sign}{mark}{n}"),
        }
    }

    pub fn signed(&self, minor: i64) -> String {
        format!("{}{}", if minor > 0 { "+" } else { "" }, self.show(minor))
    }

    /// Sample amounts are written in won.
    pub fn of_won(&self, won: i64) -> i64 {
        if self.places() == 0 { won } else { won / 10 }
    }

    /// For a cell of a table that goes into a spreadsheet.
    pub fn cell(&self, minor: i64) -> String {
        let unit = 10u64.pow(self.places());
        let (whole, part) = (minor.unsigned_abs() / unit, minor.unsigned_abs() % unit);
        let sign = if minor < 0 { "-" } else { "" };
        if part == 0 { format!("{sign}{whole}") } else { format!("{sign}{whole}{}{part:02}", point(&self.lang)) }
    }
}

fn typed(s: &str, lang: &str, how: fn(&str, Style) -> Option<Num>) -> Option<Num> {
    let own = Style::of_lang(lang);
    how(s, own).or_else(|| [Style::Comma, Style::Dot, Style::Space].into_iter().find_map(|st| how(s, st)))
}

pub fn typed_qty(s: &str, lang: &str) -> Option<i64> {
    typed(s, lang, read_qty)?.qty()
}

fn point(lang: &str) -> &'static str {
    if ["es", "fr", "pt-BR"].contains(&lang) { "," } else { "." }
}

fn grouped(n: u64, lang: &str) -> String {
    let mark = match lang {
        "es" | "pt-BR" => ".",
        "fr" => "\u{202f}",
        _ => ",",
    };
    let s = n.to_string();
    let mut out = String::new();
    for (i, d) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push_str(mark);
        }
        out.push(d);
    }
    out
}

fn decimals(minor: i64, unit: u64, lang: &str, group: bool) -> String {
    let (whole, part) = (minor.unsigned_abs() / unit, minor.unsigned_abs() % unit);
    let width = unit.ilog10() as usize;
    let tail = format!("{part:0width$}");
    let tail = tail.trim_end_matches('0');
    let head = if group { grouped(whole, lang) } else { whole.to_string() };
    format!("{}{head}{}{tail}", if minor < 0 { "-" } else { "" }, if tail.is_empty() { "" } else { point(lang) })
}

pub fn show_qty(q: i64, lang: &str) -> String {
    decimals(q, 1000, lang, true)
}

pub fn cell_qty(q: i64, lang: &str) -> String {
    decimals(q, 1000, lang, false)
}

pub fn show_count(n: i64, lang: &str) -> String {
    format!("{}{}", if n < 0 { "-" } else { "" }, grouped(n.unsigned_abs(), lang))
}

/// Tenths as `9.8`.
pub fn show_tenths(n: i64, lang: &str) -> String {
    format!("{}{}{}{}", if n < 0 { "-" } else { "" }, grouped(n.unsigned_abs() / 10, lang), point(lang), n.unsigned_abs() % 10)
}

pub fn pct(tenths: i64, lang: &str) -> String {
    format!("{}{}%", show_tenths(tenths, lang), if ["es", "fr"].contains(&lang) { "\u{a0}" } else { "" })
}

pub fn signed_pct(tenths: i64, lang: &str) -> String {
    format!("{}{}", if tenths > 0 { "+" } else { "" }, pct(tenths, lang))
}

/// Two names with the same key are one: spaces, marks, letter case and `(주)` do not count. A mark between digits does:
/// `1.5` is not `15`.
pub fn key(name: &str) -> String {
    let low = name.to_lowercase().replace("주식회사", "").replace("(주)", "").replace('㈜', "");
    let c: Vec<char> = low.chars().filter(|c| !space(*c)).collect();
    let digit = |i: Option<usize>| i.and_then(|i| c.get(i)).is_some_and(char::is_ascii_digit);
    let mark = |x: char| (x.is_ascii_punctuation() && !"+#%&".contains(x)) || "·、。，．・「」『』（）［］【】《》〈〉“”‘’…–—：；".contains(x);
    let out: String = c.iter().enumerate().filter(|(i, x)| !mark(**x) || (digit(i.checked_sub(1)) && digit(Some(i + 1)))).map(|(_, x)| *x).collect();
    if out.is_empty() { name.trim().to_lowercase() } else { out }
}

pub fn clip(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
