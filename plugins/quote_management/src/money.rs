//! Amounts, quantities and what a document comes to. Everything is a whole number: amounts in the smallest unit of the currency,
//! quantities and prices in ten-thousandths, percentages in thousandths of a percent. Halves are rounded away from zero.
use plugin_kit::rpc::{Out, user};

pub const QTY: i64 = 10_000;
/// 100 percent.
pub const WHOLE: i64 = 100_000;
/// The largest total of one document.
pub const TOP: i64 = 9_000_000_000_000_000;

/// How many digits the smallest unit of a currency has.
pub fn digits(code: &str) -> u32 {
    match code {
        "KRW" | "JPY" | "VND" | "CLP" | "ISK" | "PYG" | "UGX" | "XAF" | "XOF" => 0,
        "BHD" | "JOD" | "KWD" | "OMR" | "TND" => 3,
        _ => 2,
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Rounding {
    #[default]
    Half,
    Down,
    Up,
}

impl Rounding {
    pub fn of(name: &str) -> Self {
        match name {
            "down" => Rounding::Down,
            "up" => Rounding::Up,
            _ => Rounding::Half,
        }
    }
}

/// `n / d` as a whole number. `Down` is towards zero, `Up` away from it.
pub fn ratio(n: i128, d: i128, how: Rounding) -> i64 {
    let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
    if d == 0 {
        return 0;
    }
    let (whole, rest) = (n.abs() / d, n.abs() % d);
    let more = match how {
        Rounding::Half => rest * 2 >= d,
        Rounding::Down => false,
        Rounding::Up => rest > 0,
    };
    let out = (whole + i128::from(more)) * n.signum();
    i64::try_from(out).unwrap_or(if out < 0 { i64::MIN } else { i64::MAX })
}

fn half(n: i128, d: i128) -> i64 {
    ratio(n, d, Rounding::Half)
}

/// Text such as `1200.50` or `4500*0.9` as a whole number of `1 / 10^places`. A plain number with more places than that is refused;
/// the result of a sum is rounded to them.
pub fn parse(text: &str, places: u32) -> Out<i64> {
    let text: String = text.chars().filter(|c| !c.is_whitespace() && *c != ',').collect();
    let plain = text.strip_prefix(['-', '+']).unwrap_or(&text);
    if plain.is_empty() {
        return Err(user("bad.number"));
    }
    if plain.chars().all(|c| c.is_ascii_digit() || c == '.') {
        let (whole, rest) = plain.split_once('.').unwrap_or((plain, ""));
        let rest = rest.trim_end_matches('0');
        if (whole.is_empty() && rest.is_empty()) || rest.contains('.') || whole.len() > 15 {
            return Err(user("bad.number"));
        }
        if rest.len() > places as usize {
            return Err(user("bad.decimals"));
        }
        let n: i64 = format!("{whole}{rest:0<width$}", width = places as usize).parse().map_err(|_| user("bad.number"))?;
        return Ok(if text.starts_with('-') { -n } else { n });
    }
    let mut sum = Sum { left: text.as_bytes(), deep: 0 };
    let value = sum.add().filter(|_| sum.left.is_empty()).ok_or_else(|| user("bad.sum"))?;
    let scaled = value * 10f64.powi(places as i32);
    if !scaled.is_finite() || scaled.abs() > 9e15 {
        return Err(user("bad.sum"));
    }
    // A hair above the half, so that 1.005 * 100 is 100.5 and not 100.49999.
    Ok((scaled + scaled.signum() * 1e-6).round() as i64)
}

/// `+ - * / ( )` on numbers.
struct Sum<'a> {
    left: &'a [u8],
    deep: u8,
}

impl Sum<'_> {
    fn take(&mut self, any: &[u8]) -> Option<u8> {
        let c = *self.left.first().filter(|c| any.contains(c))?;
        self.left = &self.left[1..];
        Some(c)
    }

    fn add(&mut self) -> Option<f64> {
        let mut v = self.times()?;
        while let Some(op) = self.take(b"+-") {
            let w = self.times()?;
            v = if op == b'+' { v + w } else { v - w };
        }
        Some(v)
    }

    fn times(&mut self) -> Option<f64> {
        let mut v = self.one()?;
        while let Some(op) = self.take(b"*/") {
            let w = self.one()?;
            if op == b'/' && w == 0.0 {
                return None;
            }
            v = if op == b'*' { v * w } else { v / w };
        }
        Some(v)
    }

    fn one(&mut self) -> Option<f64> {
        self.deep += 1;
        if self.deep > 60 {
            return None;
        }
        let v = if self.take(b"-").is_some() {
            -self.one()?
        } else if self.take(b"(").is_some() {
            let v = self.add()?;
            self.take(b")")?;
            v
        } else {
            let n = self.left.iter().take_while(|c| c.is_ascii_digit() || **c == b'.').count();
            let (number, rest) = self.left.split_at(n);
            self.left = rest;
            std::str::from_utf8(number).ok()?.parse().ok()?
        };
        self.deep -= 1;
        Some(v)
    }
}

/// A whole number of `1 / 10^places` as text: `12`, `2.5`, `-0.75`.
pub fn text(n: i64, places: u32) -> String {
    let s = fixed(n, places);
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// The same with every place: `2.50`.
pub fn fixed(n: i64, places: u32) -> String {
    let (sign, n, one) = (if n < 0 { "-" } else { "" }, n.unsigned_abs(), 10u64.pow(places));
    if places == 0 { format!("{sign}{n}") } else { format!("{sign}{}.{:0width$}", n / one, n % one, width = places as usize) }
}

/// A number written the way `lang` writes it, from what [`text`] and [`fixed`] give.
pub fn grouped(number: &str, lang: &str) -> String {
    let (group, point) = match lang {
        "es" | "pt-BR" => (".", ","),
        "fr" => ("\u{202f}", ","),
        _ => (",", "."),
    };
    let (sign, number) = number.strip_prefix('-').map_or(("", number), |n| ("-", n));
    let (whole, rest) = number.split_once('.').map_or((number, None), |(w, r)| (w, Some(r)));
    let mut out = String::from(sign);
    for (n, c) in whole.chars().enumerate() {
        if n > 0 && (whole.len() - n) % 3 == 0 {
            out.push_str(group);
        }
        out.push(c);
    }
    if let Some(rest) = rest {
        out.push_str(point);
        out.push_str(rest);
    }
    out
}

/// An amount without its currency, as a person reads it.
pub fn amount(n: i64, code: &str, lang: &str) -> String {
    grouped(&fixed(n, digits(code)), lang)
}

/// An amount with its currency.
pub fn money(n: i64, code: &str, lang: &str) -> String {
    let (sign, number) = (if n < 0 { "-" } else { "" }, amount(n.saturating_abs(), code, lang));
    let mark = match code {
        "KRW" => "₩",
        "JPY" => "¥",
        "CNY" => if lang == "zh-Hans" { "¥" } else { "CN¥" },
        "USD" => "$",
        "EUR" => "€",
        "BRL" => "R$",
        "GBP" => "£",
        _ => code,
    };
    match (code, lang) {
        ("KRW", "ko") => format!("{sign}{number}원"),
        (_, "es" | "fr") => format!("{sign}{number}\u{a0}{mark}"),
        (_, "pt-BR") => format!("{sign}{mark}\u{a0}{number}"),
        _ if mark == code => format!("{sign}{mark}\u{a0}{number}"),
        _ => format!("{sign}{mark}{number}"),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Off {
    /// Thousandths of a percent.
    Percent(i64),
    Amount(i64),
}

#[derive(Clone, Debug)]
pub struct Tax {
    pub id: Option<i64>,
    pub name: String,
    pub rate: i64,
}

#[derive(Clone, Debug)]
pub struct Line {
    /// A heading: it has no amount.
    pub part: bool,
    pub qty: i64,
    pub price: i64,
    pub off: Off,
    pub tax: Option<Tax>,
}

/// Where the discount on the whole document goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Whole {
    None,
    BeforeTax(Off),
    AfterTax(Off),
}

#[derive(Clone, Debug)]
pub struct Sheet {
    pub lines: Vec<Line>,
    pub inclusive: bool,
    pub rounding: Rounding,
    pub off: Whole,
    pub shipping: i64,
    pub adjust: i64,
    /// The total becomes a multiple of this. 0: it stays as it is.
    pub round_to: i64,
    /// The tax the person typed in place of the one worked out.
    pub tax_own: Option<i64>,
    pub digits: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TaxLine {
    pub id: Option<i64>,
    pub name: String,
    pub rate: i64,
    /// What the tax was worked out from.
    pub base: i64,
    pub tax: i64,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Totals {
    pub amounts: Vec<i64>,
    /// The amounts after their part of the discount before tax. They add up to `subtotal - discount` then.
    pub nets: Vec<i64>,
    pub subtotal: i64,
    pub discount: i64,
    pub taxes: Vec<TaxLine>,
    pub tax: i64,
    pub rounding: i64,
    pub total: i64,
}

/// Quantity times price in the smallest unit, before a discount.
pub fn gross(qty: i64, price: i64, digits: u32) -> i64 {
    half(i128::from(qty) * i128::from(price) * 10i128.pow(digits), i128::from(QTY) * i128::from(QTY))
}

pub fn line(l: &Line, digits: u32) -> i64 {
    if l.part {
        return 0;
    }
    match l.off {
        Off::Percent(p) => half(i128::from(l.qty) * i128::from(l.price) * 10i128.pow(digits) * i128::from(WHOLE - p), i128::from(QTY) * i128::from(QTY) * i128::from(WHOLE)),
        Off::Amount(a) => gross(l.qty, l.price, digits).saturating_sub(a),
    }
}

fn off(of: i64, by: &Off) -> i64 {
    if of <= 0 {
        return 0;
    }
    match by {
        Off::Percent(p) => half(i128::from(of) * i128::from(*p), i128::from(WHOLE)),
        Off::Amount(a) => (*a).clamp(0, of),
    }
}

/// `whole` in parts that are in proportion to `by` and add up to it exactly.
pub fn share(whole: i64, by: &[i64]) -> Vec<i64> {
    let sum: i128 = by.iter().map(|n| i128::from(*n)).sum();
    let (mut upto, mut given) = (0i128, 0i64);
    by.iter()
        .map(|n| {
            upto += i128::from(*n);
            let now = half(i128::from(whole) * upto, sum);
            now - std::mem::replace(&mut given, now)
        })
        .collect()
}

pub fn totals(s: &Sheet) -> Totals {
    let amounts: Vec<i64> = s.lines.iter().map(|l| line(l, s.digits)).collect();
    let subtotal = amounts.iter().fold(0i64, |a, n| a.saturating_add(*n));
    let before = if let Whole::BeforeTax(by) = &s.off { off(subtotal, by) } else { 0 };
    let nets: Vec<i64> = if before == 0 { amounts.clone() } else { share(before, &amounts).iter().zip(&amounts).map(|(d, a)| a - d).collect() };
    let mut taxes: Vec<TaxLine> = vec![];
    for (l, net) in s.lines.iter().zip(&nets).filter(|(l, _)| !l.part) {
        let Some(tax) = &l.tax else { continue };
        match taxes.iter_mut().find(|t| t.id == tax.id && t.name == tax.name && t.rate == tax.rate) {
            Some(t) => t.base = t.base.saturating_add(*net),
            None => taxes.push(TaxLine { id: tax.id, name: tax.name.clone(), rate: tax.rate, base: *net, tax: 0 }),
        }
    }
    for t in &mut taxes {
        t.tax = ratio(i128::from(t.base) * i128::from(t.rate), i128::from(if s.inclusive { WHOLE + t.rate } else { WHOLE }), s.rounding);
    }
    let worked: i64 = taxes.iter().map(|t| t.tax).sum();
    let tax = s.tax_own.filter(|_| !taxes.is_empty()).unwrap_or(worked);
    if let Some(first) = taxes.first_mut() {
        first.tax += tax - worked;
    }
    let added = if s.inclusive { 0 } else { tax };
    let discount = if let Whole::AfterTax(by) = &s.off { off(subtotal.saturating_add(added), by) } else { before };
    let exact = [added, -discount, s.shipping, s.adjust].iter().fold(subtotal, |a, n| a.saturating_add(*n));
    let total = if s.round_to > 0 { half(i128::from(exact), i128::from(s.round_to)).saturating_mul(s.round_to) } else { exact };
    Totals { amounts, nets, subtotal, discount, taxes, tax, rounding: total.saturating_sub(exact), total }
}

/// The price of an item in a price list that changes every price by a percentage. In ten-thousandths, rounded to the currency.
pub fn listed(price: i64, percent: i64, digits: u32) -> i64 {
    let unit = i128::from(QTY) / 10i128.pow(digits.min(4));
    (half(i128::from(price) * i128::from(WHOLE + percent), i128::from(WHOLE) * unit) as i128 * unit) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(qty: &str, price: &str, percent: &str, rate: Option<i64>) -> Line {
        Line { part: false, qty: parse(qty, 4).unwrap(), price: parse(price, 4).unwrap(), off: Off::Percent(parse(percent, 3).unwrap()), tax: rate.map(|r| Tax { id: Some(r), name: format!("T{r}"), rate: r * 1000 }) }
    }
    fn sheet(lines: Vec<Line>) -> Sheet {
        Sheet { lines, inclusive: false, rounding: Rounding::Half, off: Whole::None, shipping: 0, adjust: 0, round_to: 0, tax_own: None, digits: 0 }
    }
    fn three() -> Vec<Line> {
        vec![l("12", "4500", "5", None), l("1", "6186", "0", Some(10)), l("1", "9802", "0", Some(10))]
    }

    #[test]
    fn lines_round_once_and_halves_go_away_from_zero() {
        let one = |q, p, d| line(&l(q, p, d, None), 0);
        assert_eq!([one("12", "4500", "5"), one("3", "1000", "10"), one("2.5", "333", "0"), one("0", "9", "0"), one("-1", "333.5", "0")], [51_300, 2_700, 833, 0, -334]);
        assert_eq!(line(&Line { off: Off::Amount(100), ..l("2", "500", "0", None) }, 0), 900);
    }

    #[test]
    fn a_discount_before_tax_is_shared_without_a_rest() {
        let t = totals(&Sheet { off: Whole::BeforeTax(Off::Percent(10_000)), ..sheet(three()) });
        assert_eq!((t.subtotal, t.discount, t.tax, t.total), (67_288, 6_729, 1_439, 61_998));
        assert_eq!(t.nets, [51_300 - 5_130, 6_186 - 619, 9_802 - 980]);
        assert_eq!(share(100, &[300, -100]), [150, -50]);
        let below = totals(&Sheet { off: Whole::BeforeTax(Off::Percent(10_000)), ..sheet(vec![l("-1", "100", "0", None)]) });
        assert_eq!((below.discount, below.total), (0, -100));
    }

    #[test]
    fn a_discount_after_tax_leaves_the_tax() {
        let t = totals(&Sheet { off: Whole::AfterTax(Off::Percent(10_000)), ..sheet(three()) });
        assert_eq!((t.tax, t.discount, t.total), (1_599, 6_889, 61_998));
        assert_eq!(totals(&Sheet { off: Whole::AfterTax(Off::Amount(99_999)), ..sheet(three()) }).total, 0);
    }

    #[test]
    fn tax_is_worked_out_for_each_kind_and_rounded_once() {
        let mut dollars = sheet(vec![l("1", "6186", "0", Some(10)), l("1", "9802", "0", Some(8))]);
        dollars.digits = 2;
        assert_eq!(totals(&dollars).taxes.iter().map(|t| t.tax).collect::<Vec<_>>(), [61_860, 78_416]);
        let tax = |price: &str, inclusive, rounding| totals(&Sheet { inclusive, rounding, ..sheet(vec![l("1", price, "0", Some(10))]) }).tax;
        assert_eq!([tax("10005", false, Rounding::Half), tax("10005", false, Rounding::Down), tax("110000", true, Rounding::Half), tax("10005", true, Rounding::Half), tax("10005", true, Rounding::Down)], [1_001, 1_000, 10_000, 910, 909]);
        assert_eq!([tax("-10005", false, Rounding::Down), tax("-10001", false, Rounding::Up)], [-1_000, -1_001]);
        let three = totals(&Sheet { inclusive: true, digits: 3, ..sheet(vec![l("1", "499.995", "0", Some(6))]) });
        assert_eq!((three.tax, three.total), (28_302, 499_995));
        assert_eq!(totals(&sheet(vec![l("1", "100", "0", Some(0))])).taxes.len(), 1);
    }

    #[test]
    fn the_rest_is_added_and_the_total_rounded() {
        let t = totals(&Sheet { shipping: 50, adjust: -20, ..sheet(vec![l("3", "1000", "10", None)]) });
        assert_eq!(t.total, 2_730);
        let to = |price: &str, round_to| { let t = totals(&Sheet { round_to, ..sheet(vec![l("1", price, "0", None)]) }); (t.total, t.rounding) };
        assert_eq!([to("68950", 100), to("49", 100)], [(69_000, 50), (0, -49)]);
        assert_eq!(totals(&Sheet { digits: 3, round_to: 1000, ..sheet(vec![l("1", "529.995", "0", None)]) }).total, 530_000);
        let own = totals(&Sheet { tax_own: Some(1_598), ..sheet(three()) });
        assert_eq!((own.tax, own.total, own.taxes[0].tax), (1_598, 68_886, 1_598));
    }

    #[test]
    fn price_lists_round_to_the_currency() {
        let p = |price: &str, percent: &str| text(listed(parse(price, 4).unwrap(), parse(percent, 3).unwrap(), 0), 4);
        assert_eq!([p("12500", "-7"), p("12500", "7.5"), p("12500", "-100")], ["11625", "13438", "0"]);
    }

    #[test]
    fn reads_and_writes_numbers() {
        assert_eq!([parse("4500*0.9", 4), parse("(1+2)*3", 4), parse("1,200.50", 4), parse("-2.5", 4), parse("10/3", 4)], [Ok(40_500_000), Ok(90_000), Ok(12_005_000), Ok(-25_000), Ok(33_333)]);
        for bad in ["", "abc", "1..2", "1/0", "(1", "1.23456", "1+", &"(".repeat(200)] {
            assert!(parse(bad, 4).is_err(), "{bad}");
        }
        assert_eq!([text(25_000, 4), text(-7_500, 4), text(120_000, 4), fixed(250, 2)], ["2.5", "-0.75", "12", "2.50"]);
        assert_eq!([money(1_234_567, "KRW", "ko"), money(-123_456, "USD", "en"), money(123_456, "EUR", "es"), money(5, "BRL", "pt-BR")], ["1,234,567원", "-$1,234.56", "1.234,56\u{a0}€", "R$\u{a0}0,05"]);
    }
}
