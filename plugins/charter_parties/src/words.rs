//! Numbers, days, hours, periods and rates as people write them in recaps. Whatever reads a text, the values come from here.
use crate::clock::{self, DAY};
use chrono::{Datelike, NaiveDate};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Is {
    Num,
    Word,
    Sign,
}

#[derive(Debug, Clone, Copy)]
pub struct Tok<'a> {
    pub is: Is,
    pub s: &'a str,
    /// Bytes of the whole text.
    pub at: usize,
    pub end: usize,
}

impl Tok<'_> {
    pub fn word(&self, all: &[&str]) -> bool {
        self.is == Is::Word && all.iter().any(|w| w.eq_ignore_ascii_case(self.s))
    }

    fn sign(&self, all: &str) -> bool {
        self.is == Is::Sign && all.contains(self.s)
    }

    /// A plain number without a point or a comma.
    fn plain(&self, digits: std::ops::RangeInclusive<usize>) -> Option<u32> {
        (self.is == Is::Num && digits.contains(&self.s.len())).then(|| self.s.parse().ok())?
    }
}

/// The words, numbers and signs of a piece that begins at byte `from` of the text.
pub fn tokens(piece: &str, from: usize) -> Vec<Tok<'_>> {
    let mut out = vec![];
    let mut rest = piece.char_indices().peekable();
    while let Some((at, c)) = rest.next() {
        if c.is_whitespace() {
            continue;
        }
        let mut end = at + c.len_utf8();
        let is = if c.is_ascii_digit() { Is::Num } else if c.is_alphabetic() { Is::Word } else { Is::Sign };
        while let Some(&(i, n)) = rest.peek() {
            let inside = matches!(n, '.' | ',') && piece[i + 1..].starts_with(|d: char| d.is_ascii_digit());
            let more = match is {
                Is::Num => n.is_ascii_digit() || inside,
                Is::Word => n.is_alphabetic(),
                Is::Sign => false,
            };
            if !more {
                break;
            }
            end = i + n.len_utf8();
            rest.next();
        }
        out.push(Tok { is, s: &piece[at..end], at: from + at, end: from + end });
    }
    out
}

/// `12,500` `12.500,50` and `28,5` as decimal text.
pub fn number(s: &str) -> Option<String> {
    let groups = |s: &str, sep: char| s.split(sep).skip(1).all(|g| g.len() == 3);
    let plain = match (s.rfind(','), s.rfind('.')) {
        (Some(c), Some(p)) if c > p => s.replace('.', "").replace(',', "."),
        (Some(_), _) if groups(s.split('.').next()?, ',') => s.replace(',', ""),
        (Some(c), None) if s.len() - c <= 3 && s.matches(',').count() == 1 => s.replace(',', "."),
        (Some(_), _) => return None,
        _ => s.to_string(),
    };
    crate::num::dec(&plain).map(|n| n.text(crate::num::PLACES as u32))
}

/// The number at a place, unless it is part of a day such as `03.04.27`.
pub fn num_at(t: &[Tok], i: usize) -> Option<String> {
    t.get(i).filter(|x| x.is == Is::Num).and_then(|x| number(x.s))
}

// ---------- days ----------
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Day {
    pub d: u32,
    pub m: u32,
    pub y: Option<i32>,
    /// The day and the month could stand the other way round.
    pub odd: bool,
}

const MONTHS: [&str; 12] = ["JANUARY", "FEBRUARY", "MARCH", "APRIL", "MAY", "JUNE", "JULY", "AUGUST", "SEPTEMBER", "OCTOBER", "NOVEMBER", "DECEMBER"];

fn month(t: Option<&Tok>) -> Option<u32> {
    let up = t.filter(|t| t.is == Is::Word && t.s.len() >= 3)?.s.to_ascii_uppercase();
    MONTHS.iter().position(|m| m.starts_with(up.as_str()) || (up == "SEPT" && *m == "SEPTEMBER")).map(|i| i as u32 + 1)
}

fn day_number(t: &[Tok], i: usize) -> Option<(u32, usize)> {
    let d = t.get(i)?.plain(1..=2).filter(|d| (1..=31).contains(d))?;
    Some((d, if t.get(i + 1).is_some_and(|x| x.word(&["ST", "ND", "RD", "TH"])) { i + 2 } else { i + 1 }))
}

fn full_year(t: Option<&Tok>) -> Option<i32> {
    t?.plain(4..=4).map(|y| y as i32).filter(|y| clock::year_fits(*y))
}

/// A year after a day and a month. Two digits are one only when nothing else can be meant.
fn year(t: &[Tok], i: usize) -> Option<(i32, usize)> {
    let sep = t.get(i).is_some_and(|x| x.sign("-/',."));
    let at = i + usize::from(sep);
    let next = t.get(at + 1);
    if next.is_some_and(|n| n.sign(":") || n.word(&["HRS", "HOURS", "H", "LT", "AM", "PM"]) || month(Some(n)).is_some()) {
        return None;
    }
    if let Some(y) = full_year(t.get(at)) {
        return Some((y, at + 1));
    }
    let two = t.get(at)?.plain(2..=2)? as i32;
    let alone = next.is_none_or(|n| n.is == Is::Sign);
    ((sep && !t[i].sign(",.")) || (two >= 20 && alone)).then_some((2000 + two, at + 1))
}

fn numeric(a: &str, b: &str, c: &str) -> Option<Day> {
    let n = |s: &str| s.parse::<u32>().ok();
    if a.len() == 4 {
        return Some(Day { y: Some(a.parse().ok()?), m: n(b)?, d: n(c)?, odd: false });
    }
    if a.len() > 2 || b.len() > 2 || !matches!(c.len(), 2 | 4) {
        return None;
    }
    let y = Some(if c.len() == 2 { 2000 + c.parse::<i32>().ok()? } else { c.parse().ok()? });
    let (a, b) = (n(a)?, n(b)?);
    if b > 12 { Some(Day { m: a, d: b, y, odd: false }) } else { Some(Day { d: a, m: b, y, odd: a <= 12 && a != b }) }
}

/// The day that begins at a place, and the place after it.
pub fn day(t: &[Tok], i: usize) -> Option<(Day, usize)> {
    let fits = |d: Day| ((1..=12).contains(&d.m) && (1..=31).contains(&d.d) && d.y.is_none_or(clock::year_fits)).then_some(d);
    let first = t.get(i)?;
    if first.is == Is::Num {
        let dots: Vec<&str> = first.s.split('.').collect();
        if let [a, b, c] = dots[..] {
            return numeric(a, b, c).and_then(fits).map(|d| (d, i + 1));
        }
        if let (Some(s1), Some(b), Some(s2), Some(c)) = (t.get(i + 1), t.get(i + 2), t.get(i + 3), t.get(i + 4))
            && s1.sign("-/") && s1.s == s2.s && b.is == Is::Num && c.is == Is::Num
        {
            return numeric(first.s, b.s, c.s).and_then(fits).map(|d| (d, i + 5));
        }
        // 2027년 1월 15일
        let ko = |i: usize, unit: char| t.get(i + 1).is_some_and(|x| x.s.starts_with(unit)).then(|| t[i].plain(1..=2)).flatten();
        let (y, at) = if t.get(i + 1).is_some_and(|x| x.s == "년") { (full_year(Some(first)), i + 2) } else { (None, i) };
        if at < t.len() && let (Some(m), Some(d)) = (ko(at, '월'), t.get(at + 2).and_then(|_| ko(at + 2, '일'))) {
            return fits(Day { d, m, y, odd: false }).map(|d| (d, at + 4));
        }
        let (d, mut at) = day_number(t, i)?;
        if t.get(at).is_some_and(|x| x.sign("-/.") || x.word(&["OF"])) {
            at += 1;
        }
        let m = month(t.get(at))?;
        let (y, at) = year(t, at + 1).map_or((None, at + 1), |(y, at)| (Some(y), at));
        return fits(Day { d, m, y, odd: false }).map(|d| (d, at));
    }
    let m = month(Some(first))?;
    let (d, at) = day_number(t, i + 1)?;
    let comma = at + usize::from(t.get(at).is_some_and(|x| x.sign(",")));
    let (y, at) = full_year(t.get(comma)).map_or((None, at), |y| (Some(y), comma + 1));
    fits(Day { d, m, y, odd: false }).map(|d| (d, at))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hour {
    pub min: i64,
    /// Noon or midnight in words.
    pub noon: bool,
    pub gmt: bool,
}

/// An hour after a day. A bare `6` says nothing.
fn hour(t: &[Tok], i: usize) -> Option<(Hour, usize)> {
    let mut i = i;
    while t.get(i).is_some_and(|x| x.sign("/,@") || x.word(&["AT", "ABT", "FROM"])) {
        i += 1;
    }
    let first = t.get(i)?;
    let half = |at: usize, h: u32| match t.get(at) {
        Some(x) if x.word(&["AM"]) && (1..=12).contains(&h) => Some(h % 12),
        Some(x) if x.word(&["PM"]) && (1..=12).contains(&h) => Some(h % 12 + 12),
        _ => None,
    };
    let (min, noon, mut at) = if first.word(&["NOON"]) {
        (720, true, i + 1)
    } else if first.word(&["MIDNIGHT"]) {
        (0, true, i + 1)
    } else if let Some(n) = first.plain(4..=4) {
        let (h, m) = (n / 100, n % 100);
        if h > 24 || m > 59 || (h == 24 && m > 0) {
            return None;
        }
        (if h == 24 { DAY - 1 } else { i64::from(h * 60 + m) }, false, i + 1)
    } else {
        let h = first.plain(1..=2)?;
        if t.get(i + 1).is_some_and(|x| x.sign(":")) {
            let m = t.get(i + 2)?.plain(2..=2).filter(|m| *m < 60)?;
            let (h, at) = half(i + 3, h).map_or((h, i + 3), |h| (h, i + 4));
            if h > 24 || (h == 24 && m > 0) {
                return None;
            }
            (if h == 24 { DAY - 1 } else { i64::from(h * 60 + m) }, false, at)
        } else {
            (i64::from(half(i + 1, h)? * 60), false, i + 2)
        }
    };
    let mut gmt = false;
    while let Some(x) = t.get(at).filter(|x| x.word(&["HRS", "HOURS", "H", "LT", "LMT", "GMT", "UTC", "NOON"])) {
        gmt |= x.word(&["GMT", "UTC"]);
        at += 1;
    }
    Some((Hour { min, noon, gmt }, at))
}

fn dash(t: &[Tok], i: usize) -> bool {
    t.get(i).is_some_and(|x| x.sign("-/~–—") || x.word(&["TO", "UNTIL", "TILL"]))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    pub a: Day,
    pub b: Day,
    pub from: Option<Hour>,
    pub to: Option<Hour>,
}

/// A day or two days that belong together, and the place after them.
pub fn range(t: &[Tok], i: usize) -> Option<(Range, usize)> {
    let hours = |a: Day, b: Day, at: usize| {
        let (from, at) = hour(t, at).map_or((None, at), |(h, at)| (Some(h), at));
        let (to, at) = from.and_then(|_| dash(t, at).then(|| hour(t, at + 1)).flatten()).map_or((None, at), |(h, at)| (Some(h), at));
        Some((Range { a, b, from, to }, at))
    };
    // 15-28 JAN 2027
    if let Some((d, at)) = day_number(t, i) && dash(t, at) && let Some((b, end)) = day(t, at + 1) && month(t.get(at + 1)).is_none() && !b.odd && t[at + 1].plain(1..=2) == Some(b.d) && t[at + 1..end].iter().any(|x| month(Some(x)).is_some()) {
        return hours(Day { d, ..b }, b, end);
    }
    // JAN 15-28, 2027
    if let Some(m) = month(t.get(i)) && let Some((d, at)) = day_number(t, i + 1) && dash(t, at) && let Some((e, at)) = day_number(t, at + 1) && month(t.get(at)).is_none() {
        let comma = at + usize::from(t.get(at).is_some_and(|x| x.sign(",")));
        let (y, at) = full_year(t.get(comma)).map_or((None, at), |y| (Some(y), comma + 1));
        return hours(Day { d, m, y, odd: false }, Day { d: e, m, y, odd: false }, at);
    }
    let (a, at) = day(t, i)?;
    let (from, after) = hour(t, at).map_or((None, at), |(h, at)| (Some(h), at));
    if dash(t, after) {
        if let Some((b, end)) = day(t, after + 1) {
            let (to, end) = hour(t, end).map_or((None, end), |(h, at)| (Some(h), at));
            return Some((Range { a, b, from, to }, end));
        }
        // 1월 15일 ~ 28일
        if let Some(d) = t.get(after + 1).and_then(|x| x.plain(1..=2)).filter(|_| t.get(after + 2).is_some_and(|x| x.s.starts_with('일'))) {
            return Some((Range { a, b: Day { d, ..a }, from, to: None }, after + 3));
        }
    }
    hours(a, a, at)
}

/// The day in a year, `None` when there is none such as 31 February.
fn in_year(d: Day, y: i32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(y, d.m, d.d).filter(|_| clock::year_fits(y))
}

/// Without a year: the nearest after the charter's own date, or else the nearest to today.
pub fn settle(d: Day, after: Option<NaiveDate>, today: NaiveDate) -> Option<NaiveDate> {
    match (d.y, after) {
        (Some(y), _) => in_year(d, y),
        (None, Some(cp)) => (0..=8).filter_map(|n| in_year(d, cp.year() + n)).find(|x| *x >= cp),
        (None, None) => (-8..=8).filter_map(|n| in_year(d, today.year() + n)).min_by_key(|x| (*x - today).num_days().abs()),
    }
}

/// First and last minute of a range.
pub fn window(r: Range, after: Option<NaiveDate>, today: NaiveDate) -> Option<(i64, i64)> {
    let (a, b) = match (r.a.y, r.b.y) {
        (None, Some(y)) => {
            let b = in_year(r.b, y)?;
            (in_year(r.a, y).filter(|a| *a <= b).or_else(|| in_year(r.a, y - 1))?, b)
        }
        (_, Some(_)) => (settle(r.a, after, today)?, settle(r.b, after, today)?),
        (_, None) => {
            let a = settle(r.a, after, today)?;
            (a, in_year(r.b, a.year()).filter(|b| *b >= a).or_else(|| in_year(r.b, a.year() + 1))?)
        }
    };
    let one = r.a == r.b && r.to.is_none();
    let to = r.to.map_or(DAY - 1, |h| h.min);
    let from = r.from.map_or(0, |h| h.min);
    // One day with one hour says when it begins.
    Some((clock::start_of(a) + from, clock::start_of(b) + if one { DAY - 1 } else { to }))
}

/// What a person should look at in a range.
pub fn doubt(r: &Range) -> Option<&'static str> {
    if r.a.odd || r.b.odd { Some("day_order") } else if [r.from, r.to].iter().flatten().any(|h| h.noon) { Some("noon") } else { None }
}

/// The first range of a line at or after a place: it, where it begins, and the place after it.
pub fn find_range(t: &[Tok], from: usize) -> Option<(Range, usize, usize)> {
    (from..t.len()).find_map(|i| range(t, i).map(|(r, end)| (r, i, end)))
}

// ---------- periods and rates ----------
#[derive(Debug, Clone, PartialEq)]
pub struct Period {
    pub min: String,
    pub max: String,
    pub unit: &'static str,
    pub margin: Option<String>,
}

const MONTH: &[&str] = &["MONTHS", "MONTH", "MOS", "MO", "MTHS", "MTH"];
const DAYS: &[&str] = &["DAYS", "DAY", "DYS"];

fn length(t: Option<&Tok>) -> Option<&'static str> {
    let t = t?;
    if t.word(MONTH) || t.s.starts_with("개월") { Some("month") } else if t.word(DAYS) || t.s.starts_with('일') { Some("day") } else { None }
}

/// `ABT 5/7 MONTHS 15 DAYS MOL`, with where it begins and the place after it.
pub fn period(t: &[Tok]) -> Option<(Period, usize, usize)> {
    let less = |w: &Tok| w.word(&["MIN", "MINIMUM", "MAX", "MAXIMUM", "ABT", "ABOUT"]);
    for i in 0..t.len() {
        let Some(min) = num_at(t, i) else { continue };
        let mut at = i + 1;
        let own = length(t.get(at));
        at += usize::from(own.is_some());
        while dash(t, at) || t.get(at).is_some_and(less) {
            at += 1;
        }
        let second = num_at(t, at).zip(length(t.get(at + 1)));
        let (max, unit, mut end) = match (second, own) {
            (Some((max, unit)), own) if at > i + 1 + usize::from(own.is_some()) && own.is_none_or(|o| o == unit) => (max, unit, at + 2),
            (_, Some(unit)) => (min.clone(), unit, i + 2),
            _ => continue,
        };
        let mut margin = None;
        for k in end..t.len().min(end + 8) {
            let sign = k > end && (t[k - 1].sign("±-/") || t[k - 1].word(&["MINUS", "LESS"]));
            let after = t.get(k + 2).is_some_and(|x| x.word(&["MOL", "MOLOO", "MOLCO", "MORE", "M", "OR"]));
            if let Some(n) = num_at(t, k) && t.get(k + 1).is_some_and(|x| x.word(DAYS)) && (sign || after) {
                margin = Some(n);
                end = k + 2 + usize::from(after);
                break;
            }
        }
        let begin = if i > 0 && less(&t[i - 1]) { i - 1 } else { i };
        return Some((Period { min, max, unit, margin }, begin, end));
    }
    None
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rate {
    pub currency: Option<String>,
    pub n: String,
    /// `day`, `month`, `per30`, `ton`, `lump`, `hour`.
    pub per: Option<&'static str>,
}

const MONEY: &[&str] = &["USD", "EUR", "KRW", "JPY", "GBP", "SGD", "CNY", "NOK", "AUD", "HKD"];

fn per(t: &[Tok], i: usize) -> Option<(&'static str, usize)> {
    let x = t.get(i)?;
    let one = |w: &Tok| {
        if w.word(&["DAY", "DAILY", "DIEM"]) { Some("day") } else if w.word(&["MONTH"]) { Some("month") } else if w.word(&["MT", "MTS", "TON", "TONNE", "TONS"]) { Some("ton") } else if w.word(&["HOUR"]) { Some("hour") } else { None }
    };
    if x.word(&["PDPR", "PD", "PDPER", "DAILY"]) {
        return Some(("day", i + 1));
    }
    if x.word(&["PMPR"]) {
        return Some(("month", i + 1));
    }
    if x.word(&["PMT", "FIOST", "FIO"]) {
        return Some(("ton", i + 1));
    }
    if x.word(&["LUMPSUM", "LS"]) || (x.word(&["LUMP"]) && t.get(i + 1).is_some_and(|y| y.word(&["SUM"]))) {
        return Some(("lump", i + 1 + usize::from(x.word(&["LUMP"]))));
    }
    if x.word(&["PER"]) || x.sign("/") || x.word(&["A"]) {
        let next = t.get(i + 1)?;
        if next.plain(2..=2) == Some(30) && t.get(i + 2).is_some_and(|y| y.word(DAYS)) {
            return Some(("per30", i + 3));
        }
        return one(next).map(|p| (p, i + 2));
    }
    None
}

/// Every amount of a line, with where it begins and the place after it.
pub fn rates(t: &[Tok]) -> Vec<(Rate, usize, usize)> {
    let mut out = vec![];
    for i in 0..t.len() {
        let Some(n) = num_at(t, i) else { continue };
        let mut from = i;
        let mut currency = None;
        if i > 0 && t[i - 1].sign("$") {
            currency = Some("USD".to_string());
            from = i - 1 - usize::from(i > 1 && t[i - 2].word(&["US"]));
        } else if i > 0 && t[i - 1].word(MONEY) {
            currency = Some(t[i - 1].s.to_ascii_uppercase());
            from = i - 1;
        } else if let Some(x) = t.get(i + 1).filter(|x| x.word(MONEY)) {
            currency = Some(x.s.to_ascii_uppercase());
        }
        let after = i + 1 + usize::from(currency.is_some() && from == i);
        let (per, end) = per(t, after).map_or((None, after), |(p, end)| (Some(p), end));
        if currency.is_some() || per.is_some() {
            out.push((Rate { currency, n, per }, from, end));
        }
    }
    out
}
