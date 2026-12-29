//! Amounts and days inside what people write, and the numbers that must not leave the computer.
use crate::day;
use crate::dec::{self, Dec};
use chrono::NaiveDate;
use std::ops::Range;

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Letters of the text, with the sign and the money unit.
    pub at: Range<usize>,
    /// Without its sign.
    pub value: Dec,
    pub neg: bool,
    pub cur: Option<&'static str>,
    pub percent: bool,
    /// Written as money: a unit, a thousands separator, or `만`.
    pub sure: bool,
    pub digits: usize,
    /// A year or a number of something.
    pub counted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    pub at: Range<usize>,
    year: Option<i32>,
    month: u32,
    day: u32,
}

impl Day {
    /// Without a year it is the next such day: the days people write here are when something ends.
    pub fn date(&self, today: NaiveDate) -> Option<NaiveDate> {
        match self.year {
            Some(y) => day::read(&format!("{y:04}-{:02}-{:02}", self.month, self.day)),
            None => day::coming(today, self.month, self.day),
        }
    }
}

#[derive(Debug, Default)]
pub struct Scan {
    pub amounts: Vec<Found>,
    pub days: Vec<Day>,
    pub times: usize,
}

fn run(c: &[char], i: usize) -> usize {
    c[i.min(c.len())..].iter().take_while(|x| x.is_ascii_digit()).count()
}

fn int(c: &[char], i: usize, len: usize) -> u32 {
    c[i..i + len].iter().collect::<String>().parse().unwrap_or(u32::MAX)
}

fn is(c: &[char], i: usize, of: &str) -> bool {
    c.get(i).is_some_and(|x| of.contains(*x))
}

const SPACES: &str = " \u{a0}\u{202f}";

/// `12월 20일`, `12/20`, `2026-12-20`.
fn read_day(c: &[char], i: usize, lang: &str) -> Option<Day> {
    let gap = |j: usize, sep: &str| is(c, j, sep).then(|| if is(c, j, "년年월月.") && is(c, j + 1, " ") { j + 2 } else { j + 1 });
    let small = |j: usize| Some(run(c, j)).filter(|n| (1..=2).contains(n));
    let closed = |j: usize| if is(c, j, "일日") { j + 1 } else { j };
    let real = |d: Day| ((1..=12).contains(&d.month) && (1..=31).contains(&d.day)).then_some(d);
    let first = run(c, i);
    if first == 4 {
        let m = gap(i + 4, "-./년年")?;
        let ml = small(m)?;
        let d = gap(m + ml, "-./월月")?;
        let dl = small(d)?;
        return real(Day { at: i..closed(d + dl), year: Some(int(c, i, 4) as i32), month: int(c, m, ml), day: int(c, d, dl) });
    }
    let al = small(i)?;
    let b = gap(i + al, "/월月")?;
    let bl = small(b)?;
    let slash = is(c, i + al, "/");
    let (mut month, mut day) = (int(c, i, al), int(c, b, bl));
    if slash && ["es", "fr", "pt-BR"].contains(&lang) {
        (month, day) = (day, month);
    }
    let mut end = closed(b + bl);
    let mut year = None;
    if slash && is(c, end, "/") && [2, 4].contains(&run(c, end + 1)) {
        let len = run(c, end + 1);
        year = Some(int(c, end + 1, len) as i32 + if len == 2 { 2000 } else { 0 });
        end += 1 + len;
    }
    real(Day { at: i..end, year, month, day })
}

/// Where `18:20` or `18:20:05` ends.
fn read_clock(c: &[char], i: usize) -> Option<usize> {
    let h = run(c, i);
    let fits = (1..=2).contains(&h) && is(c, i + h, ":") && run(c, i + h + 1) == 2 && int(c, i, h) < 24 && int(c, i + h + 1, 2) < 60;
    let end = i + h + 3;
    fits.then(|| if is(c, end, ":") && run(c, end + 1) == 2 { end + 3 } else { end })
}

struct Number {
    value: Dec,
    end: usize,
    digits: usize,
    grouped: bool,
}

/// `15000`, `15,000`, `1.234,56`, `1 234,56`.
fn read_number(c: &[char], i: usize, lang: &str) -> Number {
    let comma_decimals = ["es", "fr", "pt-BR"].contains(&lang);
    let head = run(c, i);
    let mut end = i + head;
    let mut text: String = c[i..end].iter().collect();
    let mut sep = None;
    if head <= 3 && c[i] != '0' {
        for s in [',', '.', '\u{202f}', '\u{a0}', ' '] {
            let mut j = end;
            let mut groups = 0;
            while c.get(j) == Some(&s) && run(c, j + 1) == 3 {
                j += 4;
                groups += 1;
            }
            let fits = match s {
                '.' => groups > 1 || (groups == 1 && ["es", "pt-BR"].contains(&lang)),
                ' ' => groups > 0 && lang == "fr",
                _ => groups > 0,
            };
            if fits {
                text = c[i..j].iter().filter(|x| x.is_ascii_digit()).collect();
                end = j;
                sep = Some(s);
                break;
            }
        }
    }
    let digits = text.len();
    let part = run(c, end + 1);
    let point = c.get(end).copied().filter(|p| Some(*p) != sep);
    if (1..=12).contains(&part) && (point == Some('.') || (point == Some(',') && comma_decimals)) {
        text.push('.');
        text.extend(&c[end + 1..end + 1 + part]);
        end += 1 + part;
    }
    let value = if digits > 18 { None } else { dec::read(&text) };
    Number { value: value.unwrap_or(Dec::ZERO), end, digits, grouped: sep.is_some() }
}

fn scale(x: char) -> Option<Dec> {
    match x {
        '백' | '百' => Some(100),
        '천' | '千' => Some(1_000),
        '만' | '万' | '萬' => Some(10_000),
        '억' | '億' | '亿' => Some(100_000_000),
        _ => None,
    }
    .map(|n: i64| Dec::from(n))
}

fn sign(x: char, lang: &str) -> Option<&'static str> {
    Some(match x {
        '원' | '₩' => "KRW",
        '円' => "JPY",
        '¥' | '￥' if lang != "zh-Hans" => "JPY",
        '¥' | '￥' | '元' | '块' | '圆' | '圓' => "CNY",
        '$' => "USD",
        '€' => "EUR",
        '£' => "GBP",
        _ => return None,
    })
}

const NAMES: [(&str, &[&str]); 7] = [
    ("KRW", &["krw", "won", "wons", "wones", "ウォン"]),
    ("JPY", &["jpy", "yen", "yens", "yenes", "ienes", "엔", "日元"]),
    ("USD", &["usd", "dollar", "dollars", "buck", "bucks", "dólares", "dólar", "달러", "ドル", "美元"]),
    ("EUR", &["eur", "euro", "euros", "유로", "ユーロ", "欧元"]),
    ("GBP", &["gbp", "pound", "pounds", "livre", "livres", "libra", "libras", "파운드", "ポンド", "英镑"]),
    ("CNY", &["cny", "rmb", "yuan", "yuans", "yuanes", "위안", "人民币"]),
    ("BRL", &["brl", "real", "reais", "reales", "r$", "헤알"]),
];

fn word(c: &[char], i: usize) -> String {
    c[i.min(c.len())..].iter().take_while(|x| x.is_alphabetic() || **x == '$').collect::<String>().to_lowercase()
}

/// The currency a word names. A particle may follow the names that are not in Latin letters.
fn named(w: &str) -> Option<(&'static str, usize)> {
    NAMES.iter().find_map(|(cur, names)| names.iter().find(|n| w == **n || (!n.is_ascii() && n.chars().count() > 1 && w.starts_with(**n))).map(|n| (*cur, n.chars().count())))
}

/// The currency named anywhere in a line.
pub fn currency_in(text: &str, lang: &str) -> Vec<&'static str> {
    let c: Vec<char> = text.chars().collect();
    let starts = (0..c.len()).filter(|i| *i == 0 || !c[*i - 1].is_alphabetic());
    starts.filter_map(|i| named(&word(&c, i)).map(|x| x.0)).chain(c.iter().filter_map(|x| sign(*x, lang))).collect()
}

/// Where the money unit after a number ends.
fn unit_after(c: &[char], end: usize, lang: &str) -> Option<(usize, &'static str)> {
    let j = if is(c, end, SPACES) { end + 1 } else { end };
    // `원금` is a word of its own.
    if let Some(cur) = c.get(j).and_then(|x| sign(*x, lang)).filter(|_| !(is(c, j, "원") && is(c, j + 1, "금"))) {
        return Some((j + 1, cur));
    }
    named(&word(c, j)).map(|(cur, len)| (j + len, cur))
}

fn unit_before(c: &[char], i: usize, lang: &str) -> Option<(usize, &'static str)> {
    let j = if i > 0 && is(c, i - 1, SPACES) { i - 1 } else { i };
    if let Some(cur) = j.checked_sub(1).and_then(|p| sign(c[p], lang)).filter(|_| !is(c, j - 1, "원円元块圆圓")) {
        let letters = c[..j - 1].iter().rev().take_while(|x| x.is_ascii_uppercase()).count().min(2);
        return Some((j - 1 - letters, if letters > 0 && c[j - 2] == 'R' { "BRL" } else { cur }));
    }
    let len = c[..j].iter().rev().take_while(|x| x.is_alphabetic()).count();
    (len == 3).then(|| named(&word(&c[..j], j - 3))).flatten().map(|(cur, _)| (j - 3, cur))
}

/// `floor`: where the amount before it ended. Its unit is not this one's.
fn read_amount(c: &[char], i: usize, floor: usize, lang: &str) -> Found {
    let n = read_number(c, i, lang);
    let mut end = n.end;
    let (ten_thousand, zero) = (Dec::from(10_000), Dec::ZERO);
    let (mut total, mut section, mut last) = (zero, zero, Some(n.value));
    let mut scaled = false;
    // `3만5천`, `3억 5천만`: the number goes on while each part has a unit after it.
    while let Some(by) = c.get(end).copied().and_then(scale) {
        if by < ten_thousand {
            section = dec::add(section, dec::mul(last.take().unwrap_or(Dec::ONE), by));
        } else {
            let part = dec::add(section, last.take().unwrap_or(if section.is_zero() { Dec::ONE } else { zero }));
            total = if by > ten_thousand { dec::mul(dec::add(total, part), by) } else { dec::add(total, dec::mul(part, by)) };
            section = zero;
        }
        scaled = true;
        end += 1;
        let next = if is(c, end, " ") { end + 1 } else { end };
        if run(c, next) > 0 {
            let more = read_number(c, next, lang);
            let unit = more.end == next + run(c, next) && unit_after(c, more.end, lang).is_some_and(|u| u.0 == more.end + 1);
            let goes_on = c.get(more.end).copied().and_then(scale).is_some() || unit || (next == end && more.digits >= 3);
            if goes_on {
                last = Some(more.value);
                end = more.end;
            }
        }
    }
    let mut value = dec::add(dec::add(total, section), last.unwrap_or(zero));
    if !scaled {
        let spaced = if is(c, end, SPACES) { end + 1 } else { end };
        let w = word(c, spaced);
        let thousand = Dec::ONE_THOUSAND;
        if word(c, end) == "k" {
            (value, end, scaled) = (dec::mul(value, thousand), end + 1, true);
        } else if (["es", "pt-BR"].contains(&lang) && w == "mil") || (lang == "fr" && w == "mille") {
            (value, end, scaled) = (dec::mul(value, thousand), spaced + w.len(), true);
        }
    }
    let minus = |j: usize| j > 0 && is(c, j - 1, "-−+") && !(j > 1 && c[j - 2].is_alphanumeric());
    let mut start = if minus(i) { i - 1 } else { i };
    let mut neg = start < i && c[start] != '+';
    let before = unit_before(c, start, lang).filter(|b| b.0 >= floor);
    let after = unit_after(c, end, lang).filter(|a| before.is_none_or(|b| b.1 == a.1));
    if let Some((at, _)) = before {
        start = at;
        if minus(start) {
            start -= 1;
            neg |= c[start] != '+';
        }
    }
    let next = c.get(end).copied();
    let sign_at = if is(c, end, " ") { end + 1 } else { end };
    let percent = is(c, sign_at, "%％");
    Found {
        at: start..after.map_or(if percent { sign_at + 1 } else { end }, |a| a.0),
        value: value.normalize(),
        neg,
        cur: before.or(after).map(|u| u.1),
        percent,
        sure: !percent && (n.grouped || scaled || before.is_some() || after.is_some()),
        digits: n.digits,
        counted: next.is_some_and(|x| "년年号번番".contains(x)),
    }
}

pub fn scan(text: &str, lang: &str) -> Scan {
    let c: Vec<char> = text.chars().collect();
    let mut out = Scan::default();
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_digit() {
            i += 1;
        } else if let Some(d) = read_day(&c, i, lang) {
            i = d.at.end;
            out.days.push(d);
        } else if let Some(end) = read_clock(&c, i) {
            i = end;
            out.times += 1;
        } else {
            let a = read_amount(&c, i, out.amounts.last().map_or(0, |a| a.at.end), lang);
            i = a.at.end;
            out.amounts.push(a);
        }
    }
    out
}

const HIDDEN: &str = "****";

/// Hides what looks like an account, card or phone number: three or more groups joined by `-`, four groups of four, or ten digits
/// in a row. A day and an amount with its money unit stay. Mail addresses are hidden too.
pub fn mask(text: &str) -> String {
    let c: Vec<char> = hide_mail(text).chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_digit() {
            out.push(c[i]);
            i += 1;
            continue;
        }
        let joined = |sep: char| {
            let (mut end, mut groups, mut fours) = (i + run(&c, i), 1, run(&c, i) == 4);
            while c.get(end) == Some(&sep) && run(&c, end + 1) > 0 {
                fours &= run(&c, end + 1) == 4;
                end += 1 + run(&c, end + 1);
                groups += 1;
            }
            (end, groups, fours)
        };
        let ((end, groups, _), (spaced, four, fours)) = (joined('-'), joined(' '));
        let len = run(&c, i);
        let day = groups == 3 && read_day(&c, i, "en").is_some_and(|d| d.at.end == end);
        let decimals = i > 1 && c[i - 1] == '.' && c[i - 2].is_ascii_digit();
        let money = decimals || unit_after(&c, i + len, "en").is_some() || unit_before(&c, i, "en").is_some();
        let (hide, end) = if groups >= 3 && !day {
            (true, end)
        } else if four == 4 && fours {
            (true, spaced)
        } else if len >= 10 && !money {
            (true, i + len)
        } else {
            (false, if day { end } else { i + len })
        };
        if hide {
            out.push_str(HIDDEN);
        } else {
            out.extend(&c[i..end]);
        }
        i = end;
    }
    out
}

fn hide_mail(text: &str) -> String {
    let mut c: Vec<char> = text.chars().collect();
    let mut from = 0;
    while let Some(at) = c[from..].iter().position(|x| *x == '@').map(|n| n + from) {
        let name = c[..at].iter().rev().take_while(|x| x.is_ascii_alphanumeric() || "._%+-".contains(**x)).count();
        let site = c[at + 1..].iter().take_while(|x| x.is_ascii_alphanumeric() || ".-".contains(**x)).count();
        from = at + 1;
        if name > 0 && c[at + 1..at + 1 + site].contains(&'.') {
            c.splice(at - name..at + 1 + site, HIDDEN.chars());
            from = at - name + HIDDEN.len();
        }
    }
    c.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::money::{show, typed, write};

    fn values(text: &str, lang: &str) -> Vec<String> {
        scan(text, lang).amounts.iter().map(|a| a.value.to_string()).collect()
    }

    #[test]
    fn reads_the_ways_people_write_amounts() {
        for (text, lang, v) in [
            ("예금 21,450,000", "ko", "21450000"),
            ("예금 2145만", "ko", "21450000"),
            ("적금 1.2억", "ko", "120000000"),
            ("보증금 3억 5천만", "ko", "350000000"),
            ("보증금 3억 5천만 원", "ko", "350000000"),
            ("예금 2천만 원", "ko", "20000000"),
            ("대출 1,200만 원", "ko", "12000000"),
            ("현재가 USD 468.50", "ko", "468.5"),
            ("현재가 $468.50", "ko", "468.5"),
            ("별빛전자 30주", "ko", "30"),
            ("별빛전자 0.1주", "ko", "0.1"),
            ("코인 0.12345678개", "ko", "0.12345678"),
            ("연 4.2%", "ko", "4.2"),
            ("rent 1.2k", "en", "1200"),
            ("prix 1.234,56 €", "es", "1234.56"),
            ("saldo 15 mil", "es", "15000"),
            ("solde 1 234,50 €", "fr", "1234.5"),
            ("預金 25万円", "ja", "250000"),
            ("存款 3千", "zh-Hans", "3000"),
            ("房子 1.5亿", "zh-Hans", "150000000"),
        ] {
            assert_eq!(values(text, lang), [v], "{text}");
        }
        let s = scan("마이너스통장 -3,000,000원 (+15.32%) £5 R$ 3 USD 4", "ko");
        assert_eq!(s.amounts.iter().map(|a| (a.neg, a.percent, a.cur)).collect::<Vec<_>>(), [(true, false, Some("KRW")), (false, true, None), (false, false, Some("GBP")), (false, false, Some("BRL")), (false, false, Some("USD"))]);
    }

    #[test]
    fn keeps_days_and_times_apart_from_amounts() {
        for text in ["2026-12-20", "2026.12.20", "2026. 12. 20", "2026년 12월 20일", "12월 20일", "12/20"] {
            let s = scan(text, "ko");
            assert_eq!((s.amounts.len(), s.days.len()), (0, 1), "{text}");
        }
        let today = day::read("2026-12-29").unwrap();
        assert_eq!(scan("3/15", "ko").days[0].date(today), day::read("2027-03-15"));
        assert_eq!(scan("15/03/2028", "fr").days[0].date(today), day::read("2028-03-15"));
        assert_eq!(scan("2027-02-30", "ko").days[0].date(today), None);
        assert_eq!(scan("09:30 기준 5,000원", "ko").amounts.len(), 1);
    }

    #[test]
    fn takes_a_typed_number_only_when_it_is_whole() {
        let of = |t: &str, lang: &str| typed(t, lang).map(|x| x.0.to_string());
        for (text, v) in [("71,500", Some("71500")), ("468.50", Some("468.5")), ("0.1", Some("0.1")), ("3만5천", Some("35000")), (" 500원 ", Some("500")), ("30.00000001", Some("30.00000001"))] {
            assert_eq!(of(text, "ko").as_deref(), v, "{text}");
        }
        for text in ["-500", "적금", "1 2", "", "12,34", "1.2.3", "3.2%", "2026-12-29", "1,5"] {
            assert_eq!(of(text, "ko"), None, "{text}");
        }
        for (text, lang, v) in [("468,50", "fr", "468.5"), ("468.50", "fr", "468.5"), ("1.234,5", "es", "1234.5"), ("1,125", "es", "1.125"), ("71.500", "pt-BR", "71500"), ("0.125", "es", "0.125"), ("12 000", "fr", "12000")] {
            assert_eq!(of(text, lang).as_deref(), Some(v), "{text}");
        }
        assert_eq!(typed("$5", "ko").unwrap().1, Some("USD"));
    }

    #[test]
    fn writes_what_it_reads_back_in_every_language() {
        for lang in crate::LANGS {
            for n in ["0", "0.1", "1.125", "12.345678", "999", "1000", "71500", "1234567.89", "10000000000000"] {
                let d = dec::read(n).unwrap();
                assert_eq!(typed(&write(d, 0, lang), lang), Some((d, None)), "{lang} {n}");
                assert_eq!(typed(&write(d, 2, lang), lang), Some((d, None)), "{lang} {n}");
            }
        }
        assert_eq!((show(-123_456, "USD", "en"), show(14200, "KRW", "ko"), show(123_450, "EUR", "es")), ("-1,234.56 USD".into(), "14,200원".into(), "1.234,50 EUR".into()));
    }

    #[test]
    fn hides_numbers_of_accounts_and_mail_but_not_days_or_money() {
        for (text, out) in [
            ("계좌 110-234-567890 로 5,000원", "계좌 **** 로 5,000원"),
            ("010-1234-5678 전화", "**** 전화"),
            ("1234 5678 1234 5678 승인", "**** 승인"),
            ("승인번호 1234567890", "승인번호 ****"),
            ("예금 1000000000원", "예금 1000000000원"),
            ("예금 KRW 1000000000", "예금 KRW 1000000000"),
            ("예금 1000000000 원", "예금 1000000000 원"),
            ("2026-12-20 예금 4000원", "2026-12-20 예금 4000원"),
            ("담당 hong.gil+a@mail.example.com 에게", "담당 **** 에게"),
            ("1 @ 2", "1 @ 2"),
        ] {
            assert_eq!(mask(text), out);
        }
    }
}
