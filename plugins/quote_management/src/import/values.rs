//! Numbers and days as people of many countries write them. `1.500` and `3/4/2027` mean different things in different places: a whole
//! column is looked at before one of its cells is read, and what stays open is not guessed.
use crate::dates;
use chrono::{Datelike, NaiveDate};

/// What stands before the decimals.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sign {
    Point,
    Comma,
}

impl Sign {
    pub fn usual(lang: &str) -> Self {
        if matches!(lang, "es" | "fr" | "pt-BR") { Sign::Comma } else { Sign::Point }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Number {
    /// It can be read one way only. The sign is there when the text shows which one it uses.
    Sure(String, Option<Sign>),
    /// One sign with three digits after it: decimals when that is the sign for them, else a group.
    Open { sign: Sign, decimals: String, group: String },
}

impl Number {
    pub fn read(&self, by: Option<Sign>) -> Option<String> {
        match self {
            Number::Sure(n, _) => Some(n.clone()),
            Number::Open { sign, decimals, group } => by.map(|by| if by == *sign { decimals.clone() } else { group.clone() }),
        }
    }
}

/// Words behind a number that make it larger. Such a number is refused.
const LARGER: [&str; 9] = ["k", "m", "mn", "mio", "mil", "mill", "b", "bn", "e"];

fn grouped(whole: &str, by: char) -> bool {
    let parts: Vec<&str> = whole.split(by).collect();
    let last = parts.len() - 1;
    // In India only the last group has three digits.
    (1..=3).contains(&parts[0].len()) && parts[last].len() == 3 && parts[1..last].iter().all(|p| p.len() == 3 || p.len() == 2)
}

/// `₩1,234,500`, `1.234,56 €`, `(500)`, `1 234,5`. None for what is no number or hides digits, such as `1.23E+06`.
pub fn number(text: &str) -> Option<Number> {
    let text = text.trim();
    let (text, below) = text.strip_prefix('(').and_then(|t| t.strip_suffix(')')).map_or((text, false), |t| (t, true));
    let from = text.find(|c: char| c.is_ascii_digit() || matches!(c, '.' | ','))?;
    let to = text.rfind(|c: char| c.is_ascii_digit())? + 1;
    let (before, after) = (&text[..from.min(to)], text[to..].trim());
    let core = text.get(from..to)?;
    let word = |t: &str| t.chars().filter(|c| c.is_alphabetic()).count() <= 3 && !t.contains(|c: char| c.is_ascii_digit() || matches!(c, '%' | '/' | ':' | '.' | ','));
    let minus = before.contains(['-', '−', '△', '▲']);
    if !word(before) || !word(after) || after.contains(['-', '−']) || after.starts_with(['십', '백', '천', '만', '억', '조', '十', '百', '千', '万', '萬', '億', '亿', '兆']) || LARGER.contains(&after.to_lowercase().as_str()) {
        return None;
    }
    let is_gap = |c: char| matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '\'' | '’');
    let gaps = core.contains(is_gap);
    let whole_end = core.find(['.', ',']).unwrap_or(core.len());
    if !core.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',') || is_gap(c)) || (gaps && (core[whole_end..].contains(is_gap) || !grouped(&core[..whole_end].replace(is_gap, " "), ' '))) {
        return None;
    }
    let core: String = core.chars().filter(|c| !is_gap(*c)).collect();
    let digits = |t: &str| t.chars().filter(char::is_ascii_digit).collect::<String>();
    let made = |whole: &str, rest: &str| {
        let (whole, rest) = (digits(whole), rest.trim_end_matches('0'));
        let whole = whole.trim_start_matches('0');
        format!("{}{}{}{rest}", if minus || below { "-" } else { "" }, if whole.is_empty() { "0" } else { whole }, if rest.is_empty() { "" } else { "." })
    };
    let Some(at) = core.rfind(['.', ',']) else { return Some(Number::Sure(made(&core, ""), None)) };
    let (whole, rest) = (&core[..at], &core[at + 1..]);
    let (sign, other, own, their) = if core[at..].starts_with('.') { (Sign::Point, Sign::Comma, '.', ',') } else { (Sign::Comma, Sign::Point, ',', '.') };
    if whole.contains(their) {
        return (!whole.contains(own) && grouped(whole, their)).then(|| Number::Sure(made(whole, rest), Some(sign)));
    }
    if whole.contains(own) {
        return grouped(&core, own).then(|| Number::Sure(made(&core, ""), Some(other)));
    }
    if gaps || rest.len() != 3 || whole.is_empty() || whole.starts_with('0') || whole.len() > 3 {
        return Some(Number::Sure(made(whole, rest), Some(sign)));
    }
    Some(Number::Open { sign, decimals: made(whole, rest), group: made(&core, "") })
}

/// The sign these texts use, when at least one shows it and none shows the other.
pub fn sign<'a>(texts: impl Iterator<Item = &'a str>) -> Option<Sign> {
    let shown: Vec<Sign> = texts.filter_map(|t| if let Some(Number::Sure(_, sign)) = number(t) { sign } else { None }).collect();
    shown.first().copied().filter(|first| shown.iter().all(|s| s == first))
}

/// How the three numbers of a day are put in order.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Order {
    Year,
    Day,
    Month,
}

impl Order {
    pub fn usual(lang: &str, currency: &str) -> Option<Self> {
        match (lang, currency) {
            ("ko" | "ja" | "zh-Hans", _) => Some(Order::Year),
            ("es" | "fr" | "pt-BR", _) => Some(Order::Day),
            // English is written in countries of either kind.
            (_, "USD" | "PHP") => Some(Order::Month),
            (_, "GBP" | "EUR" | "AUD" | "NZD" | "INR" | "SGD" | "HKD" | "MYR" | "AED") => Some(Order::Day),
            _ => None,
        }
    }
}

struct Parts<'a>(&'a str, &'a str, &'a str);

fn parts(text: &str) -> Option<Parts<'_>> {
    let found: Vec<&str> = text.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).take(3).collect();
    if let [a, b, c] = found[..] { Some(Parts(a, b, c)) } else { None }
}

impl Parts<'_> {
    /// The day it is in that order, when there is such a day.
    fn day(&self, order: Order) -> Option<NaiveDate> {
        let (y, m, d) = match order {
            Order::Year => (self.0, self.1, self.2),
            Order::Day => (self.2, self.1, self.0),
            Order::Month => (self.2, self.0, self.1),
        };
        let year: i32 = y.parse().ok()?;
        let year = match y.len() { 2 => 2000 + year, 4 => year, _ => return None };
        if m.len() > 2 || d.len() > 2 { None } else { NaiveDate::from_ymd_opt(year, m.parse().ok()?, d.parse().ok()?) }
    }

    /// The orders it can be read in. With two digits for the year, one far from today is not meant.
    fn orders(&self, today: NaiveDate) -> Vec<Order> {
        let short = self.0.len() <= 2 && self.2.len() == 2;
        let near = |d: NaiveDate| !short || (today.year() - 10..=today.year() + 3).contains(&d.year());
        [Order::Year, Order::Day, Order::Month].into_iter().filter(|o| self.day(*o).is_some_and(near)).collect()
    }
}

/// The one order all these texts can be read in. When more than one is left, the usual one if it is among them.
pub fn order<'a>(texts: impl Iterator<Item = &'a str>, usual: Option<Order>, today: NaiveDate) -> Option<Order> {
    let mut left = vec![Order::Year, Order::Day, Order::Month];
    // A year of four digits in front says nothing about the others.
    for can in texts.filter_map(parts).filter(|p| p.0.len() != 4).map(|p| p.orders(today)).filter(|can| !can.is_empty()) {
        left.retain(|o| can.contains(o));
    }
    if let [only] = left[..] { Some(only) } else { usual.filter(|u| left.contains(u)) }
}

pub fn day(text: &str, order: Option<Order>) -> Option<String> {
    let text = text.trim();
    let made = match parts(text) {
        Some(p) => p.day(if p.0.len() == 4 { Order::Year } else { order? }),
        None if text.len() == 8 && text.bytes().all(|b| b.is_ascii_digit()) => NaiveDate::parse_from_str(text, "%Y%m%d").ok(),
        None => ["%b %d, %y", "%d %b %y", "%d-%b-%y", "%b %d, %Y", "%d %b %Y", "%d-%b-%Y"].iter().find_map(|f| NaiveDate::parse_from_str(text, f).ok()),
    }?;
    dates::parse(&dates::text(made)).ok().map(dates::text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_numbers_of_any_country() {
        let n = |t: &str| number(t).and_then(|n| n.read(Some(Sign::Point))).unwrap_or_else(|| "none".into());
        assert_eq!([n("₩1,234,500"), n("1.234,56 €"), n("1,234.56"), n("(500)"), n("△300"), n("12,5"), n("1.234.567"), n("35,000원"), n("0,125"), n("1 234,5"), n("1'234.50 CHF"), n("$ -2.50"), n("1,23,456.7"), n(".5")],
            ["1234500", "1234.56", "1234.56", "-500", "-300", "12.5", "1234567", "35000", "0.125", "1234.5", "1234.5", "-2.5", "123456.7", "0.5"]);
        for bad in ["", "abc", "2026-12-31", "about 12 pieces", "1.23E+06", "1.5e5", "3만5천", "35만", "12k", "12 5", "1,2,3", "1.234.56", "5%", "1/2", "1,234,56.7"] {
            assert_eq!(number(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_column_tells_what_a_sign_means() {
        let open = number("1.234").unwrap();
        assert_eq!([open.read(Some(Sign::Point)), open.read(Some(Sign::Comma)), open.read(None)], [Some("1.234".into()), Some("1234".into()), None]);
        assert_eq!([sign(["1.234", "2,5"].into_iter()), sign(["1.234", "7"].into_iter()), sign(["2,5", "2.5"].into_iter())], [Some(Sign::Comma), None, None]);
    }

    #[test]
    fn reads_days_of_any_country() {
        let d = |t: &str, o| day(t, Some(o)).unwrap_or_else(|| "none".into());
        for t in ["2027-01-21", "2027. 1. 21.", "2027년 1월 21일", "20270121", "21/01/27", "21/01/2027", "21/01/2027 09:30", "Jan 21, 2027", "21-Jan-2027", "21-Jan-27"] {
            assert_eq!(d(t, Order::Day), "2027-01-21", "{t}");
        }
        assert_eq!([d("3/4/2027", Order::Day), d("3/4/2027", Order::Month), d("27/3/4", Order::Year), d("2027-02-30", Order::Day), d("3/4/2027", Order::Year)], ["2027-04-03", "2027-03-04", "2027-03-04", "none", "none"]);
        assert_eq!((day("3/4/2027", None), day("2027-04-03 10:00", None)), (None, Some("2027-04-03".into())));
    }

    #[test]
    fn the_column_tells_the_order_of_a_day() {
        let today = dates::parse("2026-12-31").unwrap();
        let o = |texts: &[&str], usual| order(texts.iter().copied(), usual, today);
        assert_eq!([o(&["3/4/2027", "3/25/2027"], Some(Order::Day)), o(&["25/3/2027"], None), o(&["3/4/2027"], Some(Order::Day)), o(&["3/4/2027"], Some(Order::Year)), o(&["31/12/26"], Some(Order::Year)), o(&["26/12/31"], None)],
            [Some(Order::Month), Some(Order::Day), Some(Order::Day), None, Some(Order::Day), Some(Order::Year)]);
        assert_eq!(o(&["25/3/2027", "3/25/2027"], Some(Order::Day)), None, "no order fits both");
        assert_eq!((Order::usual("en", "USD"), Order::usual("en", "GBP"), Order::usual("en", "CAD")), (Some(Order::Month), Some(Order::Day), None));
    }
}
