//! Amounts of money as people write them: 3,380만 원, 1억 2천, $12.5k, 1.234,56 €.
use super::plain::fold;
use crate::fields::CURRENCY;

/// Millionths, so that 1.2억 and 12.5k stay whole numbers.
const ONE: i128 = 1_000_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Amount {
    millionths: i128,
    /// What the sign or word next to it says. ¥ is of two.
    currencies: Vec<&'static str>,
    /// It has a currency or a word such as 만, so it is no plain number.
    marked: bool,
}

const SMALL: &[(char, i128)] = &[('십', 10), ('十', 10), ('백', 100), ('百', 100), ('천', 1000), ('千', 1000)];
const BIG: &[(char, i128)] = &[('만', 10_000), ('万', 10_000), ('萬', 10_000), ('억', 100_000_000), ('億', 100_000_000), ('亿', 100_000_000), ('조', 1_000_000_000_000), ('兆', 1_000_000_000_000)];
const NUMERALS: &[&str] = &["일이삼사오육칠팔구", "一二三四五六七八九"];
const TIMES: &[(&str, i128)] = &[
    ("mil millones", 1_000_000_000), ("billion", 1_000_000_000), ("bn", 1_000_000_000), ("bilhoes", 1_000_000_000), ("bilhao", 1_000_000_000), ("milliards", 1_000_000_000), ("milliard", 1_000_000_000),
    ("millions", 1_000_000), ("million", 1_000_000), ("millones", 1_000_000), ("millon", 1_000_000), ("milhoes", 1_000_000), ("milhao", 1_000_000), ("mi", 1_000_000), ("m", 1_000_000),
    ("thousand", 1000), ("mille", 1000), ("mil", 1000), ("k", 1000),
];
const SIGNS: &[(&str, &[&str])] = &[
    ("us$", &["USD"]), ("r$", &["BRL"]), ("$", &["USD"]), ("€", &["EUR"]), ("¥", &["JPY", "CNY"]), ("₩", &["KRW"]),
    ("usd", &["USD"]), ("krw", &["KRW"]), ("eur", &["EUR"]), ("jpy", &["JPY"]), ("cny", &["CNY"]), ("rmb", &["CNY"]), ("brl", &["BRL"]),
    ("원", &["KRW"]), ("달러", &["USD"]), ("유로", &["EUR"]), ("엔", &["JPY"]), ("위안", &["CNY"]), ("헤알", &["BRL"]),
    ("円", &["JPY"]), ("日元", &["JPY"]), ("元", &["CNY"]), ("块", &["CNY"]), ("美元", &["USD"]), ("欧元", &["EUR"]), ("ドル", &["USD"]), ("ユーロ", &["EUR"]), ("ウォン", &["KRW"]), ("韩元", &["KRW"]),
    ("dollars", &["USD"]), ("dollar", &["USD"]), ("dolares", &["USD"]), ("euros", &["EUR"]), ("euro", &["EUR"]), ("reais", &["BRL"]), ("yuan", &["CNY"]), ("yen", &["JPY"]), ("won", &["KRW"]),
];

pub fn decimals(currency: &str) -> u32 {
    CURRENCY.iter().find(|c| c.0 == currency).map_or(0, |c| c.1)
}

/// The amount as a plain number in whole units, as a table has it: 1234.56.
pub fn plain(minor: i64, currency: &str) -> String {
    let unit = 10_i64.pow(decimals(currency));
    if unit == 1 {
        return minor.to_string();
    }
    let sign = if minor < 0 { "-" } else { "" };
    format!("{sign}{}.{:02}", minor.abs() / unit, minor.abs() % unit)
}

/// The amount a cell or a short quote holds, in the smallest unit. None when there is none, or it is in another currency.
pub fn read(text: &str, currency: &str) -> Option<i64> {
    let all = mentions(text);
    let found = all.iter().find(|a| a.marked).or_else(|| all.first())?;
    if !found.currencies.is_empty() && !found.currencies.contains(&currency) {
        return None;
    }
    let scaled = found.millionths * 10_i128.pow(decimals(currency));
    i64::try_from((scaled + ONE / 2 * scaled.signum()) / ONE).ok()
}

/// Does `text` name this amount?
pub fn said(text: &str, minor: i64, currency: &str) -> bool {
    let unit = 10_i128.pow(decimals(currency));
    mentions(text).iter().any(|a| a.millionths * unit == i128::from(minor) * ONE)
}

/// Amounts in `text` that neither `known` nor `numbers` (in the smallest unit) has.
pub fn unknown(text: &str, known: &str, numbers: &[i64], currency: &str) -> bool {
    let have = mentions(known);
    let unit = 10_i128.pow(decimals(currency));
    let known = |a: &Amount| have.iter().any(|h| h.millionths == a.millionths) || numbers.iter().any(|n| i128::from(*n) * ONE == a.millionths * unit);
    mentions(text).iter().any(|a| a.marked && !known(a))
}

pub fn mentions(text: &str) -> Vec<Amount> {
    let folded = fold(text);
    let mut out = vec![];
    let mut i = 0;
    while i < folded.len() {
        if let Some((amount, end)) = (Reader { t: &folded, at: i }).amount(i) {
            out.extend(amount);
            i = end;
        } else {
            i += 1;
        }
    }
    out
}

struct Reader<'a> {
    t: &'a [char],
    at: usize,
}

impl Reader<'_> {
    fn peek(&self, ahead: usize) -> char {
        self.t.get(self.at + ahead).copied().unwrap_or('\0')
    }

    fn spaces(&mut self) {
        while self.peek(0) == ' ' {
            self.at += 1;
        }
    }

    /// Takes the longest word of the table after any spaces.
    fn word<T: Copy>(&mut self, table: &[(&str, T)]) -> Option<T> {
        let from = self.at;
        self.spaces();
        let fits = |w: &str| {
            let n = w.chars().count();
            let here = self.t[self.at..].iter().take(n).copied().eq(w.chars());
            let whole = !w.ends_with(|c: char| c.is_ascii_alphabetic()) || !self.peek(n).is_ascii_alphabetic();
            (here && whole).then_some(n)
        };
        let best = table.iter().filter_map(|(w, v)| Some((fits(w)?, *v))).max_by_key(|(n, _)| *n);
        self.at = best.map_or(from, |(n, _)| self.at + n);
        best.map(|(_, v)| v)
    }

    /// The amount that starts here, and where the reading goes on.
    fn amount(mut self, start: usize) -> Option<(Option<Amount>, usize)> {
        let prev = |n: usize| start.checked_sub(n).and_then(|i| self.t.get(i)).copied().unwrap_or(' ');
        let first = self.peek(0);
        let spelled = !prev(1).is_alphanumeric() && self.spelled();
        if !(first.is_ascii_digit() || spelled) {
            return None;
        }
        let before = self.t[..start].iter().rev().skip_while(|c| **c == ' ').take(3).collect::<Vec<_>>();
        let before: String = before.into_iter().rev().collect();
        let sign = SIGNS.iter().filter(|(w, _)| before.ends_with(w)).max_by_key(|(w, _)| w.len());
        let minus = prev(1) == '-' && !prev(2).is_alphanumeric() || (prev(1) == '-' && start == 1);
        let (mut value, mut marked) = self.value()?;
        if let Some(times) = self.word(TIMES) {
            value *= times;
            marked |= times >= 1000 && !matches!(self.t[self.at - 1], 'k' | 'm' | 'i');
        }
        let after = self.word(SIGNS);
        if self.peek(0) == '%' {
            return Some((None, self.at));
        }
        let currencies = sign.map(|s| s.1).or(after).unwrap_or(&[]).to_vec();
        marked |= !currencies.is_empty();
        Some((Some(Amount { millionths: if minus { -value } else { value }, currencies, marked }), self.at))
    }

    /// 천만 원 and 삼천만 원 have no digit.
    fn spelled(&self) -> bool {
        let unit = |c: char| SMALL.iter().chain(BIG).any(|(u, _)| *u == c);
        let numeral = |c: char| NUMERALS.iter().any(|n| n.contains(c));
        let run = self.t[self.at..].iter().take_while(|c| unit(**c) || numeral(**c)).count();
        let after: String = self.t[self.at + run..].iter().filter(|c| **c != ' ').take(2).collect();
        run >= 2 && self.t[self.at..self.at + run].iter().any(|c| unit(*c)) && ["원", "円", "元", "달러", "엔"].iter().any(|w| after.starts_with(w))
    }

    fn value(&mut self) -> Option<(i128, bool)> {
        let (mut total, mut part, mut marked, mut last_big) = (0_i128, 0_i128, false, 0_i128);
        loop {
            let from = self.at;
            if marked {
                self.spaces();
            }
            let number = self.number();
            let small = SMALL.iter().find(|(c, _)| *c == self.peek(0)).map(|s| s.1);
            if let Some(unit) = small {
                self.at += 1;
                part += number.unwrap_or(ONE) * unit;
                marked = true;
                if self.goes_on() {
                    continue;
                }
            } else {
                part += number.unwrap_or(0);
            }
            if let Some((_, unit)) = BIG.iter().find(|(c, _)| *c == self.peek(0)).filter(|_| part > 0 || total == 0) {
                self.at += 1;
                total += if part == 0 { ONE } else { part } * unit;
                (part, marked, last_big) = (0, true, *unit);
                continue;
            }
            if number.is_none() && small.is_none() {
                self.at = from;
            }
            break;
        }
        // 1억 2천 is 1억 2천만.
        let next = self.t[self.at..].iter().find(|c| **c != ' ');
        if part > 0 && part < 10_000 * ONE && last_big == 100_000_000 && (part >= 1000 * ONE && part % (1000 * ONE) == 0 || next != Some(&'원')) {
            part *= 10_000;
        }
        (total + part > 0 || self.at > 0).then_some((total + part, marked))
    }

    /// The rest of 2천 500만, but not of 2천 30대.
    fn goes_on(&self) -> bool {
        if self.peek(0).is_ascii_digit() || NUMERALS.iter().any(|n| n.contains(self.peek(0))) {
            return true;
        }
        let next = self.t[self.at..].iter().skip_while(|c| **c == ' ').skip_while(|c| c.is_ascii_digit()).next();
        self.peek(0) == ' ' && self.peek(1).is_ascii_digit() && next.is_some_and(|n| SMALL.iter().chain(BIG).any(|(c, _)| c == n))
    }

    /// Digits with either way of writing thousands and decimals, or one numeral in front of a unit.
    fn number(&mut self) -> Option<i128> {
        let c = self.peek(0);
        if let Some(n) = NUMERALS.iter().find_map(|all| all.chars().position(|x| x == c)) {
            self.at += 1;
            return Some((n as i128 + 1) * ONE);
        }
        if !c.is_ascii_digit() {
            return None;
        }
        let mut text = String::new();
        while self.peek(0).is_ascii_digit() || (".,".contains(self.peek(0)) && self.peek(1).is_ascii_digit()) || self.thousands_space(&text) {
            text.push(self.peek(0));
            self.at += 1;
        }
        let text = text.replace(' ', "");
        let last = text.rfind(['.', ',']);
        let decimal = last.filter(|p| {
            let sign = &text[*p..=*p];
            let other = if sign == "." { "," } else { "." };
            let large = sign == "." && (BIG.iter().any(|(c, _)| *c == self.peek(0)) || self.clone_at().word(TIMES).is_some());
            text.matches(sign).count() == 1 && (text.contains(other) || text.len() - p != 4 || large || text.starts_with("0."))
        });
        let (whole, part) = decimal.map_or((&text[..], ""), |p| (&text[..p], &text[p + 1..]));
        let whole: i128 = whole.replace(['.', ','], "").parse().ok()?;
        let part: i128 = format!("{:0<6.6}", part).parse().ok()?;
        (whole < 10_i128.pow(16)).then_some(whole * ONE + part)
    }

    fn clone_at(&self) -> Reader<'_> {
        Reader { t: self.t, at: self.at }
    }

    /// 12 500: exactly three digits after a space.
    fn thousands_space(&self, so_far: &str) -> bool {
        let group = so_far.rsplit(' ').next().map_or(0, str::len);
        let three = (1..=3).all(|i| self.peek(i).is_ascii_digit()) && !self.peek(4).is_ascii_digit();
        self.peek(0) == ' ' && three && (1..=3).contains(&group) && !so_far.contains([',', '.']) && (group == 3 || !so_far.contains(' '))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_people_write() {
        let rows = [
            ("3,380만 원", "KRW", 33_800_000), ("1억 2천", "KRW", 120_000_000), ("1억2천만원", "KRW", 120_000_000), ("1억 2천 500만 원", "KRW", 125_000_000), ("3천5백만 원", "KRW", 35_000_000), ("삼천만 원", "KRW", 30_000_000),
            ("천만 원", "KRW", 10_000_000), ("1.5억", "KRW", 150_000_000), ("1억 5000만 원", "KRW", 150_000_000), ("1억 500원", "KRW", 100_000_500), ("₩12,500,000", "KRW", 12_500_000), ("12500000", "KRW", 12_500_000), ("월 50만원으로", "KRW", 500_000),
            ("$12.5k", "USD", 1_250_000), ("$1,234.56", "USD", 123_456), ("1.2 million dollars", "USD", 120_000_000), ("$3,500", "USD", 350_000), ("USD 80", "USD", 8_000), ("1.234,56 €", "EUR", 123_456), ("12 500 €", "EUR", 1_250_000), ("3.500 euros", "EUR", 350_000),
            ("R$ 2 mil", "BRL", 200_000), ("R$ 1.500,00", "BRL", 150_000), ("120万円", "JPY", 1_200_000), ("1.2億円", "JPY", 120_000_000), ("3万5千元", "CNY", 3_500_000), ("¥5000", "CNY", 500_000), ("0", "KRW", 0), ("-500", "KRW", -500), ("0.5", "USD", 50),
        ];
        let wrong: Vec<_> = rows.iter().map(|(t, c, want)| (t, want, read(t, c))).filter(|(_, want, got)| Some(**want) != *got).collect();
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn another_currency_is_no_amount() {
        assert_eq!((read("$500", "KRW"), read("500만 원", "USD"), read("많이", "KRW"), read("30%", "KRW")), (None, None, None, None));
    }

    #[test]
    fn finds_an_amount_nobody_said() {
        let known = "견적 3,380만 원, 30대";
        assert!(!unknown("말씀하신 33,800,000원으로 30대 준비할게요", known, &[], "KRW"));
        assert!(unknown("3,000만 원으로 맞춰 드릴게요", known, &[], "KRW"));
        assert!(!unknown("3,000만 원으로 맞춰 드릴게요", known, &[30_000_000], "KRW"));
        assert!(!unknown("2차 미팅은 10시예요", known, &[], "KRW"));
    }

    #[test]
    fn writes_a_plain_number() {
        assert_eq!((plain(12_500_000, "KRW").as_str(), plain(123_405, "USD").as_str(), plain(5, "EUR").as_str()), ("12500000", "1234.05", "0.05"));
    }
}
