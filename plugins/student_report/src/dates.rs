//! Days as sheets write them: `2024-09-01`, `9/1`, `9월 1일`, `1 (목)`, `1 Sept.` and what they mean next to each other.
use chrono::{Datelike, Months, NaiveDate, Weekday};
use std::ops::Range;

/// What a slash means: `12/05/26` is a different day in each of these.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    Ymd,
    Mdy,
    Dmy,
}

/// A day as it is written: the year or the month may be missing.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Raw {
    pub y: Option<i32>,
    pub m: Option<u32>,
    pub d: u32,
    pub wd: Option<Weekday>,
}

impl Raw {
    pub fn of(day: NaiveDate) -> Self {
        Raw { y: Some(day.year()), m: Some(day.month()), d: day.day(), wd: None }
    }

    /// Only the day of the month is written.
    pub fn bare(&self) -> bool {
        self.m.is_none()
    }
}

/// The year is missing when only a month is written.
pub type Month = (Option<i32>, u32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Day {
    On(NaiveDate),
    /// The day is sure, but the weekday next to it is another one.
    OtherWeekday(NaiveDate),
    /// Nothing says which month it is.
    NoMonth,
    /// November 31.
    Missing,
}

impl Day {
    pub fn date(self) -> Option<NaiveDate> {
        match self {
            Day::On(d) | Day::OtherWeekday(d) => Some(d),
            _ => None,
        }
    }
}

const MONTHS: [&str; 12] = [
    "jan january ene enero janv janvier janeiro",
    "feb february febrero fév févr février fevr fev fevereiro",
    "mar march marzo mars março marco",
    "apr april abr abril avr avril",
    "may mayo mai maio",
    "jun june junio juin junho",
    "jul july julio juil juillet julho",
    "aug august ago agosto août aout",
    "sep sept september septiembre septembre set setembro",
    "oct october octubre octobre out outubro",
    "nov november noviembre novembre novembro",
    "dec december dic diciembre déc décembre decembre dez dezembro",
];

const WEEKDAYS: [(Weekday, &str, &str); 7] = [
    (Weekday::Mon, "월月一", "mon monday lun lunes lundi seg segunda"),
    (Weekday::Tue, "화火二", "tue tues tuesday mar martes mardi ter terça"),
    (Weekday::Wed, "수水三", "wed wednesday mié mie miércoles mer mercredi qua quarta"),
    (Weekday::Thu, "목木四", "thu thur thurs thursday jue jueves jeu jeudi qui quinta"),
    (Weekday::Fri, "금金五", "fri friday vie viernes ven vendredi sex sexta"),
    (Weekday::Sat, "토土六", "sat saturday sáb sab sábado sam samedi"),
    (Weekday::Sun, "일日天", "sun sunday dom domingo dim dimanche"),
];

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// The number and how many digits it is written with.
    Num(u32, usize),
    /// Latin letters together, or one letter of another script. Lower case.
    Word(String),
    Sym(char),
}

#[derive(Clone, Debug)]
pub struct Tok {
    pub kind: Kind,
    pub at: Range<usize>,
}

/// `１` and `（` are written with the keys of an East Asian keyboard, and mean the same.
pub fn narrow(c: char) -> char {
    match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        '\u{3000}' | '\u{a0}' => ' ',
        _ => c,
    }
}

pub fn tokens(text: &str) -> Vec<Tok> {
    let mut out: Vec<Tok> = vec![];
    for (i, c) in text.char_indices() {
        let end = i + c.len_utf8();
        let c = narrow(c);
        let joined = out.last_mut().filter(|t| t.at.end == i);
        if let Some(digit) = c.to_digit(10) {
            match joined {
                Some(Tok { kind: Kind::Num(n, len), at }) if *len < 9 => {
                    *n = *n * 10 + digit;
                    *len += 1;
                    at.end = end;
                }
                _ => out.push(Tok { kind: Kind::Num(digit, 1), at: i..end }),
            }
        } else if c.is_alphabetic() {
            let latin = c < '\u{250}';
            let low: String = c.to_lowercase().collect();
            match joined {
                Some(Tok { kind: Kind::Word(w), at }) if latin && w.chars().all(|x| x < '\u{250}') => {
                    w.push_str(&low);
                    at.end = end;
                }
                _ => out.push(Tok { kind: Kind::Word(low), at: i..end }),
            }
        } else if !c.is_whitespace() {
            out.push(Tok { kind: Kind::Sym(c), at: i..end });
        }
    }
    out
}

fn num(t: &[Tok], i: usize, digits: usize) -> Option<u32> {
    match t.get(i).map(|t| &t.kind) {
        Some(Kind::Num(n, len)) if *len <= digits => Some(*n),
        _ => None,
    }
}

fn word(t: &[Tok], i: usize) -> &str {
    match t.get(i).map(|t| &t.kind) {
        Some(Kind::Word(w)) => w,
        _ => "",
    }
}

fn sym(t: &[Tok], i: usize) -> Option<char> {
    match t.get(i).map(|t| &t.kind) {
        Some(Kind::Sym(c)) => Some(*c),
        _ => None,
    }
}

fn year(t: &[Tok], i: usize) -> Option<i32> {
    match t.get(i).map(|t| &t.kind) {
        Some(Kind::Num(n @ 1990..=2099, 4)) => Some(*n as i32),
        Some(Kind::Num(n, 2)) if ["년", "年"].contains(&word(t, i + 1)) => Some(2000 + *n as i32),
        _ => None,
    }
}

fn month_name(w: &str) -> Option<u32> {
    MONTHS.iter().position(|names| names.split(' ').any(|n| n == w)).map(|i| i as u32 + 1)
}

fn is_month(w: &str) -> bool {
    ["월", "月"].contains(&w)
}

fn is_day(w: &str) -> bool {
    ["일", "日", "号"].contains(&w)
}

fn parts(m: u32, d: u32, y: Option<i32>) -> Option<Raw> {
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then_some(Raw { y, m: Some(m), d, wd: None })
}

/// A day with its month that starts at token `i`, and the token after it. `loose`: `9-1` and `9.1` count too, which inside a name are more likely `Unit 9-1`.
fn day_at(t: &[Tok], i: usize, order: Order, loose: bool) -> Option<(Raw, usize)> {
    let after_day = |j: usize| if is_day(word(t, j)) { j + 1 } else { j };
    if let Some(y) = year(t, i) {
        let marked = ["년", "年"].contains(&word(t, i + 1));
        let sep = sym(t, i + 1).filter(|c| "-./".contains(*c));
        if marked || sep.is_some() {
            let (m, d) = (num(t, i + 2, 2)?, num(t, i + 4, 2)?);
            let second = is_month(word(t, i + 3)) || (sep.is_some() && sym(t, i + 3) == sep);
            return second.then(|| parts(m, d, Some(y))).flatten().map(|r| (r, after_day(i + 5)));
        }
        return None;
    }
    if let Some(Kind::Num(n, 8)) = t.get(i).map(|t| &t.kind) {
        let y = (n / 10000) as i32;
        return if (1990..=2099).contains(&y) { parts(n / 100 % 100, n % 100, Some(y)).map(|r| (r, i + 1)) } else { None };
    }
    // `Set 2` in English is not September 2.
    let named = |w: &str| month_name(w).filter(|_| loose || order == Order::Dmy || !["set", "out", "ago"].contains(&w));
    if let Some(m) = named(word(t, i)) {
        let j = if sym(t, i + 1) == Some('.') { i + 2 } else { i + 1 };
        let d = num(t, j, 2)?;
        let mut k = j + 1;
        if ["st", "nd", "rd", "th"].contains(&word(t, k)) {
            k += 1;
        }
        let y = if sym(t, k) == Some(',') { k + 1 } else { k };
        return match year(t, y) {
            Some(found) => parts(m, d, Some(found)).map(|r| (r, y + 1)),
            None => parts(m, d, None).map(|r| (r, k)),
        };
    }
    let a = num(t, i, 2)?;
    if is_month(word(t, i + 1)) {
        let d = num(t, i + 2, 2)?;
        let end = after_day(i + 3);
        // `12월 1주차` is a week, not a day.
        return if end > i + 3 || word(t, end).is_empty() { parts(a, d, None).map(|r| (r, end)) } else { None };
    }
    let mut j = i + 1;
    if ["st", "nd", "rd", "th", "er", "º"].contains(&word(t, j)) || matches!(sym(t, j), Some('°' | '.')) {
        j += 1;
    }
    if word(t, j) == "de" {
        j += 1;
    }
    if let Some(m) = named(word(t, j)) {
        let mut k = j + 1;
        if sym(t, k) == Some('.') {
            k += 1;
        }
        let y = if word(t, k) == "de" || sym(t, k) == Some(',') { k + 1 } else { k };
        return match year(t, y) {
            Some(found) => parts(m, a, Some(found)).map(|r| (r, y + 1)),
            None => parts(m, a, None).map(|r| (r, k)),
        };
    }
    let sep = sym(t, i + 1).filter(|c| "-./".contains(*c))?;
    let b = num(t, i + 2, 2)?;
    if sym(t, i + 3) == Some(sep) {
        if let Some(y) = year(t, i + 4) {
            let (m, d) = if (order == Order::Dmy && b <= 12) || a > 12 { (b, a) } else { (a, b) };
            return parts(m, d, Some(y)).map(|r| (r, i + 5));
        }
        if let Some(c) = num(t, i + 4, 2) {
            let (y, m, d) = match order {
                Order::Dmy if b <= 12 => (c, b, a),
                Order::Mdy if a <= 12 => (c, a, b),
                _ => (a, b, c),
            };
            return parts(m, d, Some(2000 + y as i32)).map(|r| (r, i + 5));
        }
    }
    if !loose && sep != '/' {
        return None;
    }
    let (m, d) = if (order == Order::Dmy && b <= 12) || a > 12 { (b, a) } else { (a, b) };
    parts(m, d, None).map(|r| (r, i + 3))
}

fn weekday_at(t: &[Tok], i: usize) -> Option<(Weekday, usize)> {
    let w = word(t, i);
    let start = match w {
        "周" | "週" => i + 1,
        "星" | "礼" if ["期", "拜"].contains(&word(t, i + 1)) => i + 2,
        _ => i,
    };
    let w = word(t, start);
    let mut chars = w.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        let (day, ..) = WEEKDAYS.iter().find(|(_, east, _)| east.contains(c))?;
        // `一` alone is a number. It is a weekday after `周`, or between brackets.
        let bracketed = start > 0 && sym(t, start - 1) == Some('(');
        if "一二三四五六天".contains(c) && start == i && !bracketed {
            return None;
        }
        let mut end = start + 1;
        if ["요", "曜"].contains(&word(t, end)) {
            end += if is_day(word(t, end + 1)) { 2 } else { 1 };
        }
        return Some((*day, end));
    }
    let (day, ..) = WEEKDAYS.iter().find(|(.., west)| west.split(' ').any(|n| n == w))?;
    let end = if sym(t, start + 1) == Some('.') { start + 2 } else { start + 1 };
    Some((*day, end))
}

/// The weekday, when the text says nothing else.
pub fn only_weekday(text: &str) -> Option<Weekday> {
    let t: Vec<Tok> = tokens(text).into_iter().filter(|t| !matches!(t.kind, Kind::Sym('(' | ')'))).collect();
    let east = |w: &str| ["一", "二", "三", "四", "五", "六"].contains(&w);
    if t.len() == 1 && east(word(&t, 0)) {
        return WEEKDAYS.iter().find(|(_, e, _)| e.contains(word(&t, 0))).map(|w| w.0);
    }
    weekday_at(&t, 0).filter(|(_, end)| *end == t.len()).map(|(d, _)| d)
}

/// `19:30 ~ 21:30` taken out, and whether there was one.
pub fn without_times(text: &str) -> (String, bool) {
    if !text.contains([':', '：']) {
        return (text.to_string(), false);
    }
    let t = tokens(text);
    let mut cuts: Vec<Range<usize>> = vec![];
    let mut i = 0;
    while i < t.len() {
        if num(&t, i, 2).is_some() && sym(&t, i + 1) == Some(':') && num(&t, i + 2, 2).is_some() {
            let mut end = i + 2;
            while sym(&t, end + 1) == Some(':') && num(&t, end + 2, 2).is_some() {
                end += 2;
            }
            if ["am", "pm"].contains(&word(&t, end + 1)) {
                end += 1;
            }
            let mut start = i;
            if start > 0 && matches!(sym(&t, start - 1), Some('~' | '-' | '–' | '〜')) && cuts.last().is_some_and(|c| c.end == t[start - 1].at.start || text[c.end..t[start - 1].at.start].trim().is_empty()) {
                start -= 1;
            }
            cuts.push(t[start].at.start..t[end].at.end);
            i = end + 1;
        } else {
            i += 1;
        }
    }
    let mut out = text.to_string();
    for c in cuts.iter().rev() {
        out.replace_range(c.clone(), " ");
    }
    let left = out.trim_matches([' ', '~', '-', '\n']).trim_end_matches("()").trim();
    (if left.is_empty() { String::new() } else { left.to_string() }, !cuts.is_empty())
}

/// The whole text is one day.
pub fn parse(text: &str, order: Order) -> Option<Raw> {
    // A long text is never a day, and most cells of a big sheet end here.
    if text.len() > 60 || !text.contains(|c| narrow(c).is_ascii_digit()) {
        return None;
    }
    let (text, _) = without_times(text);
    let mut t = tokens(&text);
    let mut wd = None;
    if let Some(open) = t.iter().position(|x| x.kind == Kind::Sym('('))
        && let Some((day, end)) = weekday_at(&t, open + 1)
        && sym(&t, end) == Some(')')
    {
        wd = Some(day);
        t.drain(open..=end);
    }
    let whole = |t: &[Tok]| {
        let done = |end: usize| t[end.min(t.len())..].iter().all(|x| matches!(x.kind, Kind::Sym('.' | ',')) || x.kind == Kind::Word("t".into()));
        if let Some((raw, end)) = day_at(t, 0, order, true)
            && done(end)
        {
            return Some(raw);
        }
        let d = num(t, 0, 2).filter(|d| (1..=31).contains(d))?;
        let end = if is_day(word(t, 1)) || ["st", "nd", "rd", "th", "er"].contains(&word(t, 1)) { 2 } else { 1 };
        (end == t.len()).then_some(Raw { d, ..Raw::default() })
    };
    if let Some(raw) = whole(&t) {
        return Some(Raw { wd, ..raw });
    }
    if wd.is_some() {
        return None;
    }
    if let Some((day, end)) = weekday_at(&t, 0)
        && let Some(raw) = whole(&t[end + usize::from(sym(&t, end) == Some(','))..])
    {
        return Some(Raw { wd: Some(day), ..raw });
    }
    // `9월` is a month and `1일` a day: neither ends with a weekday.
    let start = (1..t.len()).find(|&i| weekday_at(&t, i).is_some_and(|(_, end)| end == t.len()))?;
    let marker = is_month(word(&t, start)) || is_day(word(&t, start));
    if marker && start + 1 == t.len() && matches!(t[start - 1].kind, Kind::Num(..)) {
        return None;
    }
    whole(&t[..start]).map(|raw| Raw { wd: weekday_at(&t, start).map(|w| w.0), ..raw })
}

/// A day somewhere in a longer text, such as the name of an exam, and where it is written.
pub fn find(text: &str, order: Order) -> Option<(Raw, Range<usize>)> {
    let t = tokens(text);
    (0..t.len()).find_map(|i| {
        let glued = i > 0 && matches!(sym(&t, i - 1), Some('/' | '.' | '-')) && i > 1 && matches!(t[i - 2].kind, Kind::Num(..));
        let (mut raw, mut end) = day_at(&t, i, order, false).filter(|_| !glued)?;
        if sym(&t, end) == Some('(')
            && let Some((day, close)) = weekday_at(&t, end + 1)
            && sym(&t, close) == Some(')')
        {
            raw.wd = Some(day);
            end = close + 1;
        }
        Some((raw, t[i].at.start..t[end - 1].at.end))
    })
}

/// The month a title, a sheet or a file is about.
pub fn month(text: &str, order: Order) -> Option<Month> {
    let t = tokens(text);
    if let Some((raw, _)) = find(text, order).filter(|(r, _)| r.y.is_some()) {
        return Some((raw.y, raw.m?));
    }
    let y = (0..t.len()).find_map(|i| year(&t, i));
    let ok = |m: u32| (1..=12).contains(&m).then_some(m);
    for i in 0..t.len() {
        if let Some(Kind::Num(n @ 199001..=209912, 6)) = t.get(i).map(|t| &t.kind)
            && let Some(m) = ok(n % 100)
        {
            return Some((Some((n / 100) as i32), m));
        }
        let sep = matches!(sym(&t, i + 1), Some('-' | '.' | '/' | '_')) || ["년", "年"].contains(&word(&t, i + 1));
        let term = t.get(i + 3).is_some_and(|n| n.at.start == t[i + 2].at.end) && ["학", "차", "회", "분"].contains(&word(&t, i + 3));
        if year(&t, i).is_some()
            && sep
            && !term
            && let Some(m) = num(&t, i + 2, 2).and_then(ok)
        {
            return Some((year(&t, i), m));
        }
        if is_month(word(&t, i + 1))
            && let Some(m) = num(&t, i, 2).and_then(ok)
        {
            return Some((y, m));
        }
        // Short names are also other words: `set`, `out`, `mar`.
        let dated = word(&t, i).len() > 4 || num(&t, i + 1, 4).is_some() || (i > 0 && num(&t, i - 1, 4).is_some());
        if let Some(m) = month_name(word(&t, i)).filter(|_| dated) {
            return Some((y, m));
        }
    }
    find(text, order).and_then(|(r, _)| Some((r.y, r.m?)))
}

/// The slashes of one sheet are read the same way: `13/9` on it tells how `5/9` is meant.
pub fn order_of<'a>(lang: &str, texts: impl Iterator<Item = &'a str>) -> Order {
    let usual = match lang {
        "es" | "fr" | "pt-BR" => Order::Dmy,
        "en" => Order::Mdy,
        _ => Order::Ymd,
    };
    for text in texts.filter(|t| t.len() < 60) {
        let t = tokens(text);
        let (Some(a), Some('-' | '.' | '/'), Some(b)) = (num(&t, 0, 2), sym(&t, 1), num(&t, 2, 2)) else { continue };
        if matches!(t.get(4).map(|t| &t.kind), Some(Kind::Num(_, 1..=2))) {
            continue;
        }
        if (13..=31).contains(&a) && (1..=12).contains(&b) {
            return Order::Dmy;
        }
        if (13..=31).contains(&b) && (1..=12).contains(&a) && usual == Order::Dmy {
            return Order::Mdy;
        }
    }
    usual
}

/// The year of a month nobody wrote it for: the last one that is not ahead, or of the last two the one the weekday fits.
pub fn year_for(m: u32, hint: Option<Raw>, today: NaiveDate) -> i32 {
    let last = if m <= today.month() { today.year() } else { today.year() - 1 };
    let fits = |y: i32| hint.is_some_and(|r| r.wd.is_some() && NaiveDate::from_ymd_opt(y, m, r.d).map(|d| d.weekday()) == r.wd);
    [last, last - 1].into_iter().find(|y| fits(*y)).unwrap_or(last)
}

fn checked(date: Option<NaiveDate>, wd: Option<Weekday>) -> Day {
    match date {
        Some(d) if wd.is_some_and(|w| w != d.weekday()) => Day::OtherWeekday(d),
        Some(d) => Day::On(d),
        None => Day::Missing,
    }
}

/// `base`: the month a bare day belongs to.
pub fn resolve(raw: Raw, base: Option<(i32, u32)>, today: NaiveDate) -> Day {
    let Some(m) = raw.m else {
        return base.map_or(Day::NoMonth, |(y, m)| checked(NaiveDate::from_ymd_opt(y, m, raw.d), raw.wd));
    };
    if let Some(y) = raw.y {
        return checked(NaiveDate::from_ymd_opt(y, m, raw.d), raw.wd);
    }
    let past: Vec<NaiveDate> = (0..9).filter_map(|n| NaiveDate::from_ymd_opt(today.year() - n, m, raw.d)).filter(|d| *d <= today).take(2).collect();
    let fits = past.iter().find(|d| raw.wd.is_none_or(|w| w == d.weekday()));
    checked(fits.or(past.first()).copied(), raw.wd)
}

fn next_month((y, m): (i32, u32)) -> (i32, u32) {
    if m == 12 { (y + 1, 1) } else { (y, m + 1) }
}

/// The date heads of a sheet from left to right. Bare days start in `base` and go on to the next month when they do not grow.
/// A month written above some of the columns moves them there.
pub fn run(heads: &[(Raw, Option<Month>)], base: Option<(i32, u32)>, today: NaiveDate) -> Vec<Day> {
    let mut now = base;
    let mut last: Option<Raw> = None;
    let mut before: Option<NaiveDate> = None;
    let first = heads.iter().find(|(r, _)| r.bare()).and_then(|(_, label)| *label);
    // Another month than the written one was picked by hand: the labels no longer count.
    let labels = first.is_none_or(|(_, m)| base.is_none_or(|b| b.1 == m));
    let mut label = first;
    let mut out = vec![];
    for (raw, above) in heads {
        let day = if raw.bare() {
            if let Some(at) = now {
                let moved = labels && above.is_some() && *above != label;
                if moved {
                    let (y, m) = above.unwrap_or_default();
                    let mut to = at;
                    while to.1 != m {
                        to = next_month(to);
                    }
                    now = Some((y.unwrap_or(to.0), m));
                } else if let Some(p) = last.filter(|p| raw.d <= p.d) {
                    let next = next_month(at);
                    let next_fits = NaiveDate::from_ymd_opt(next.0, next.1, raw.d).map(|d| d.weekday()) == raw.wd;
                    // `1 (목)` twice is one day with two lessons.
                    let twice = raw.d == p.d && raw.wd.is_some() && raw.wd == p.wd && !next_fits;
                    if !twice {
                        now = Some(next);
                    }
                }
            }
            label = above.or(label);
            last = Some(*raw);
            resolve(*raw, now, today)
        } else {
            let mut day = resolve(*raw, None, today);
            // `12/28, 1/4` goes over the new year.
            if let (None, Some(d), Some(p)) = (raw.y, day.date(), before)
                && let Some(next) = d.checked_add_months(Months::new(12))
                && d < p
                && (0..=60).contains(&(next - p).num_days())
            {
                day = checked(Some(next), raw.wd);
            }
            day
        };
        before = day.date().or(before);
        out.push(day);
    }
    out
}
