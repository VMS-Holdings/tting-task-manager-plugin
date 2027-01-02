//! Numbers, days and words the way people and ships write them.
use crate::model::Fuel;
use crate::ports::plain;
use crate::time;

/// Full-width characters, odd spaces and minus signs made plain.
pub fn flat(s: &str) -> String {
    let one = |c: char| match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        '\u{a0}' | '\u{202f}' | '\u{2009}' | '\u{3000}' => ' ',
        '\u{2212}' | '\u{2013}' => '-',
        c => c,
    };
    s.chars().map(one).collect()
}

/// How a file writes its numbers.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Style {
    /// `1,234` is a little over one, not over a thousand.
    pub comma: bool,
    /// `1.234` is over a thousand.
    pub dots: bool,
}

fn grouped(s: &str, mark: char) -> bool {
    let mut parts = s.split(mark);
    parts.next().is_some_and(|p| (1..=3).contains(&p.len())) && parts.all(|p| p.len() == 3)
}

/// None when the text is not a number and nothing else.
pub fn number(text: &str, style: Style) -> Option<f64> {
    let s = flat(text.trim()).replace('\'', "");
    let (minus, s) = match s.strip_prefix('-') {
        Some(rest) => (true, rest.trim_start()),
        None => (false, s.strip_prefix('+').unwrap_or(&s)),
    };
    let mut words = s.split_whitespace();
    let mut s = words.next()?.to_string();
    for w in words {
        let digits = w.bytes().take_while(u8::is_ascii_digit).count();
        if digits != 3 || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.push_str(w);
    }
    if !s.bytes().any(|b| b.is_ascii_digit()) || !s.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b',')) {
        return None;
    }
    let (c, d) = (s.matches(',').count(), s.matches('.').count());
    let thousand = |mark: char| grouped(&s, mark) && !s.starts_with('0');
    let clean = match (c, d) {
        (0, 0) => s,
        (0, 1) if style.dots && thousand('.') => s.replace('.', ""),
        (0, 1) => s,
        (1, 0) if !style.comma && thousand(',') => s.replace(',', ""),
        (1, 0) => s.replace(',', "."),
        (_, 0) if thousand(',') => s.replace(',', ""),
        (0, _) if thousand('.') => s.replace('.', ""),
        (_, 1) if s.rfind(',') < s.find('.') && grouped(s.split('.').next()?, ',') => s.replace(',', ""),
        (1, _) if s.rfind('.') < s.find(',') && grouped(s.split(',').next()?, '.') => s.replace('.', "").replace(',', "."),
        _ => return None,
    };
    let v: f64 = clean.parse().ok().filter(|v: &f64| v.is_finite() && *v < 1e15)?;
    Some(if minus { -v } else { v })
}

/// Every way a run of digits may be meant.
fn readings(run: &str) -> Vec<f64> {
    [Style::default(), Style { comma: true, dots: true }].iter().filter_map(|s| number(run, *s)).collect()
}

/// The runs of digits in a text with what each may mean. The digits of `CO2` are no number. A run with a space for the thousands
/// comes as one run first, with the number of plain runs it stands for.
fn runs(text: &str) -> Vec<Vec<(usize, Vec<f64>)>> {
    let s: Vec<char> = flat(text).chars().collect();
    let mut plain: Vec<(usize, usize)> = vec![];
    let mut i = 0;
    while i < s.len() {
        if !s[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let from = i;
        while i < s.len() && (s[i].is_ascii_digit() || matches!(s[i], '.' | ',') && s.get(i + 1).is_some_and(char::is_ascii_digit)) {
            i += 1;
        }
        if from == 0 || !s[from - 1].is_ascii_alphabetic() {
            plain.push((from, i));
        }
    }
    let text = |a: usize, z: usize| s[a..z].iter().collect::<String>();
    (0..plain.len())
        .map(|n| {
            let mut ways = vec![];
            for k in (n..plain.len().min(n + 4)).rev() {
                if plain[n..=k].windows(2).all(|w| w[0].1 + 1 == w[1].0 && s[w[0].1] == ' ') {
                    let r = readings(&text(plain[n].0, plain[k].1));
                    if !r.is_empty() {
                        ways.push((k - n + 1, r));
                    }
                }
            }
            ways
        })
        .collect()
}

pub fn values(text: &str) -> Vec<f64> {
    runs(text).into_iter().flatten().flat_map(|(_, r)| r).collect()
}

fn same(a: f64, b: f64) -> bool {
    (a.abs() - b.abs()).abs() < 1e-9
}

/// Is every number in `said` one of `known`?
pub fn only_known(said: &str, known: &[f64]) -> bool {
    let list = runs(said);
    let mut i = 0;
    while i < list.len() {
        let Some((n, _)) = list[i].iter().find(|(_, r)| r.iter().any(|x| known.iter().any(|k| same(*x, *k)))) else { return false };
        i += n;
    }
    true
}

pub fn holds(known: &[f64], v: f64) -> bool {
    known.iter().any(|k| same(*k, v))
}

// ---------- words ----------

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Num(String),
    /// In capitals.
    Word(String),
    Mark(char),
}

/// A piece of a text and whether a space stands before it.
pub type Piece = (Tok, bool);

pub fn tokens(text: &str) -> Vec<Piece> {
    // Engines are written with a stroke that must not be taken for a line break.
    let mut s = flat(text).to_uppercase();
    for (a, b) in [("M/E", "ME"), ("A/E", "AE"), ("D/G", "DG"), ("G/E", "GE")] {
        s = s.replace(a, b);
    }
    let class = |c: char| if c.is_ascii_digit() { 0 } else if !c.is_alphabetic() { 1 } else if c < '\u{1100}' { 2 } else { 3 };
    let (mut out, mut gap, mut last): (Vec<Piece>, bool, i32) = (vec![], false, -1);
    for c in s.chars() {
        if c.is_whitespace() {
            (gap, last) = (true, -1);
            continue;
        }
        let k = class(c);
        match out.last_mut() {
            Some((Tok::Num(t) | Tok::Word(t), _)) if k == last && k != 1 => t.push(c),
            _ => out.push((
                match k {
                    0 => Tok::Num(c.into()),
                    1 => Tok::Mark(c),
                    _ => Tok::Word(c.into()),
                },
                gap,
            )),
        }
        (gap, last) = (false, k);
    }
    out
}

pub fn word(t: Option<&Piece>) -> &str {
    match t {
        Some((Tok::Word(w), _)) => w,
        _ => "",
    }
}

fn digits(t: Option<&Piece>) -> &str {
    match t {
        Some((Tok::Num(n), _)) => n,
        _ => "",
    }
}

pub fn mark(t: Option<&Piece>) -> char {
    match t {
        Some((Tok::Mark(c), _)) => *c,
        _ => ' ',
    }
}

/// The number that starts at `i` and how many pieces it takes.
pub fn number_at(t: &[Piece], i: usize) -> Option<(f64, usize)> {
    let mut s = digits(t.get(i)).to_string();
    let mut n = 1;
    while !s.is_empty() && matches!(mark(t.get(i + n)), '.' | ',') && !t[i + n].1 && !digits(t.get(i + n + 1)).is_empty() && !t[i + n + 1].1 {
        s.push(mark(t.get(i + n)));
        s.push_str(digits(t.get(i + n + 1)));
        n += 2;
    }
    Some((number(&s, Style::default())?, n))
}

// ---------- days and times ----------

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Order {
    Dmy,
    Mdy,
}

/// What a text says about a moment.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct When {
    /// Year (when written), month, day.
    pub date: Option<(Option<i64>, i64, i64)>,
    pub time: Option<(i64, i64)>,
    /// Minutes east of UTC.
    pub zone: Option<i64>,
    /// The day and the month could be the other way round.
    pub unsure: bool,
    /// The two numbers of a date like 03/04/2026 as they are written.
    pub pair: Option<(i64, i64)>,
}

impl When {
    pub fn at(&self, year: i64) -> Option<i64> {
        let ((y, m, d), (hh, mm)) = (self.date?, self.time?);
        Some(time::at(y.unwrap_or(year), m, d, hh, mm)? - self.zone.unwrap_or(0))
    }
}

const MONTHS: [&[&str]; 12] = [
    &["JANUARY", "ENERO", "JANVIER", "JANEIRO"],
    &["FEBRUARY", "FEBRERO", "FÉVRIER", "FEVRIER", "FEVEREIRO"],
    &["MARCH", "MARZO", "MARS", "MARÇO", "MARCO"],
    &["APRIL", "ABRIL", "AVRIL"],
    &["MAY", "MAYO", "MAI", "MAIO"],
    &["JUNE", "JUNIO", "JUIN", "JUNHO"],
    &["JULY", "JULIO", "JUILLET", "JULHO"],
    &["AUGUST", "AGOSTO", "AOÛT", "AOUT"],
    &["SEPTEMBER", "SEPTIEMBRE", "SETIEMBRE", "SEPTEMBRE", "SETEMBRO"],
    &["OCTOBER", "OCTUBRE", "OCTOBRE", "OUTUBRO"],
    &["NOVEMBER", "NOVIEMBRE", "NOVEMBRE", "NOVEMBRO"],
    &["DECEMBER", "DICIEMBRE", "DÉCEMBRE", "DECEMBRE", "DEZEMBRO"],
];
const CLOCK_WORDS: [&str; 14] = ["LT", "UTC", "GMT", "Z", "H", "HRS", "HR", "HOURS", "LMT", "SMT", "KST", "JST", "SGT", "HKT"];
const ZONES: [(&str, i64); 13] =
    [("KST", 540), ("JST", 540), ("SGT", 480), ("HKT", 480), ("WIB", 420), ("AEST", 600), ("CET", 60), ("CEST", 120), ("BST", 60), ("EST", -300), ("EDT", -240), ("PST", -480), ("PDT", -420)];

/// Is the zone in the text by its name, like `KST`?
pub fn zone_named(t: &[Piece], zone: i64) -> bool {
    t.iter().any(|p| ZONES.iter().any(|(n, m)| *n == word(Some(p)) && *m == zone))
}

fn month(w: &str) -> Option<i64> {
    let long = w.chars().count() >= 3;
    MONTHS.iter().position(|names| long && names.iter().any(|n| n.starts_with(w))).map(|m| m as i64 + 1)
}

fn int(s: &str) -> Option<i64> {
    s.parse().ok().filter(|_| s.len() <= 9)
}

fn clock(h: i64, m: i64) -> Option<(i64, i64)> {
    ((0..24).contains(&h) && (0..60).contains(&m) || h == 24 && m == 0).then_some((h, m))
}

/// `(date, unsure, pair, pieces)` of a date that starts at `i`.
type DateAt = ((Option<i64>, i64, i64), bool, Option<(i64, i64)>, usize);

fn date_at(t: &[Piece], i: usize, order: Order) -> Option<DateAt> {
    let n = |k: usize| digits(t.get(i + k));
    let short = |k: usize| int(n(k)).filter(|_| n(k).len() <= 2);
    let long_year = |k: usize| int(n(k)).filter(|y| n(k).len() == 4 && (1970..=2100).contains(y));
    let sep = |k: usize| matches!(mark(t.get(i + k)), '-' | '/' | '.');
    let ok = |y: Option<i64>, m: i64, d: i64| (1..=12).contains(&m) && (1..=time::month_days(y.unwrap_or(2024), m)).contains(&d);
    // A year of two digits follows the month and is not the start of a time.
    let year = |k: usize| {
        let after = word(t.get(i + k + 1));
        let clocklike = n(k).len() == 4 && CLOCK_WORDS.contains(&after) && int(n(k)).and_then(|x| clock(x / 100, x % 100)).is_some();
        long_year(k).filter(|_| !clocklike).or_else(|| short(k).filter(|_| n(k).len() == 2 && mark(t.get(i + k + 1)) != ':').map(|y| 2000 + y))
    };
    if n(0).len() == 8 {
        let v = int(n(0))?;
        let (y, m, d) = (v / 10_000, v / 100 % 100, v % 100);
        return ((1970..=2100).contains(&y) && ok(Some(y), m, d)).then_some(((Some(y), m, d), false, None, 1));
    }
    if let (Some(y), true, Some(m), true, Some(d)) = (long_year(0), sep(1), short(2), sep(3), short(4)) {
        return ok(Some(y), m, d).then_some(((Some(y), m, d), false, None, 5));
    }
    let east = |k: usize, w: &[&str]| w.contains(&word(t.get(i + k)));
    if let (Some(y), true, Some(m), true, Some(d), true) = (long_year(0), east(1, &["년", "年"]), short(2), east(3, &["월", "月"]), short(4), east(5, &["일", "日", "号"])) {
        return ok(Some(y), m, d).then_some(((Some(y), m, d), false, None, 6));
    }
    if let (Some(m), true, Some(d), true) = (short(0), east(1, &["월", "月"]), short(2), east(3, &["일", "日", "号"])) {
        return ok(None, m, d).then_some(((None, m, d), false, None, 4));
    }
    if let (Some(a), true, Some(b), true, Some(y)) = (short(0), sep(1), short(2), sep(3), year(4)) {
        let (d, m) = if a > 12 || b <= 12 && order == Order::Dmy { (a, b) } else { (b, a) };
        return ok(Some(y), m, d).then_some(((Some(y), m, d), a <= 12 && b <= 12 && a != b, Some((a, b)), 5));
    }
    if let Some(d) = short(0) {
        let mut k = 1 + usize::from(east(1, &["ST", "ND", "RD", "TH"]));
        k += usize::from(sep(k));
        k += usize::from(east(k, &["DE"]));
        let m = month(word(t.get(i + k)))?;
        k += 1;
        let mut y = k;
        y += usize::from(sep(y) || mark(t.get(i + y)) == ',');
        y += usize::from(east(y, &["DE"]));
        let y = year(y).map(|v| (v, y + 1));
        return ok(y.map(|y| y.0), m, d).then_some(((y.map(|y| y.0), m, d), false, None, y.map_or(k, |y| y.1)));
    }
    let m = month(word(t.get(i)))?;
    let d = short(1 + usize::from(sep(1)))?;
    let mut k = 2 + usize::from(sep(1));
    k += usize::from(east(k, &["ST", "ND", "RD", "TH"]));
    let y = k + usize::from(mark(t.get(i + k)) == ',' || sep(k));
    let y = long_year(y).and(year(y)).map(|v| (v, y + 1));
    ok(y.map(|y| y.0), m, d).then_some(((y.map(|y| y.0), m, d), false, None, y.map_or(k, |y| y.1)))
}

fn noon_shift(h: i64, late: bool) -> i64 {
    h % 12 + if late { 12 } else { 0 }
}

/// `after`: a date ends right before `i`.
fn time_at(t: &[Piece], i: usize, after: bool) -> Option<((i64, i64), usize)> {
    let raw = digits(t.get(i));
    let v = int(raw)?;
    let before = if i > 0 { t.get(i - 1) } else { None };
    if matches!(mark(before), '.' | ',') && !t[i].1 && !after {
        return None;
    }
    let half = |k: usize| match word(t.get(i + k)) {
        "AM" => Some(false),
        "PM" => Some(true),
        _ => None,
    };
    let said = match word(before) {
        "오전" | "午前" | "上午" => Some(false),
        "오후" | "午後" | "下午" => Some(true),
        _ => None,
    };
    let done = |h: i64, m: i64, len: usize| {
        let late = half(len).or(said);
        let h = late.filter(|_| (1..=12).contains(&h)).map_or(h, |l| noon_shift(h, l));
        clock(h, m).map(|c| (c, len + usize::from(half(len).is_some())))
    };
    if raw.len() <= 2 && mark(t.get(i + 1)) == ':' && digits(t.get(i + 2)).len() == 2 {
        let seconds = mark(t.get(i + 3)) == ':' && digits(t.get(i + 4)).len() == 2;
        let mut len = if seconds { 5 } else { 3 };
        if seconds && mark(t.get(i + 5)) == '.' && !digits(t.get(i + 6)).is_empty() {
            len = 7;
        }
        return done(v, int(digits(t.get(i + 2)))?, len);
    }
    if raw.len() <= 2 && matches!(word(t.get(i + 1)), "시" | "時" | "时" | "点") {
        let m = int(digits(t.get(i + 2))).filter(|_| matches!(word(t.get(i + 3)), "분" | "分"));
        return done(v, m.unwrap_or(0), if m.is_some() { 4 } else { 2 });
    }
    if number_at(t, i).is_none_or(|(_, len)| len > 1) {
        return None;
    }
    let next = word(t.get(i + 1));
    if raw.len() == 4 && (after || CLOCK_WORDS.contains(&next) || matches!(word(before), "AT" | "TIME" | "시각" | "T") || mark(before) == '@') {
        return clock(v / 100, v % 100).map(|c| (c, 1));
    }
    if raw.len() == 6 && after {
        return clock(v / 10_000, v / 100 % 100).map(|c| (c, 1));
    }
    if raw.len() <= 2 && half(1).is_some() { done(v, 0, 1) } else { None }
}

/// The minutes of `+8`, `+08:00`, `+0800` or `+5.5` whose sign is at `i`.
fn offset_at(t: &[Piece], i: usize) -> Option<i64> {
    let sign = match mark(t.get(i)) {
        '+' => 1,
        '-' => -1,
        _ => return None,
    };
    let (raw, more) = (digits(t.get(i + 1)), digits(t.get(i + 3)));
    let v = int(raw)?;
    let m = match (raw.len(), mark(t.get(i + 2))) {
        (4, _) => v / 100 * 60 + v % 100,
        (1 | 2, ':') if more.len() == 2 => v * 60 + int(more)?,
        (1 | 2, '.') if more == "5" => v * 60 + 30,
        (1 | 2, _) => v * 60,
        _ => return None,
    };
    (m <= 14 * 60).then_some(sign * m)
}

pub fn when(text: &str, order: Order) -> When {
    let t = tokens(text);
    let mut w = When::default();
    let (mut a, mut z) = (0, 0);
    for i in 0..t.len() {
        // 141200Z NOV 26
        if digits(t.get(i)).len() == 6
            && let Some(v) = int(digits(t.get(i)))
            && let k = i + 1 + usize::from(CLOCK_WORDS.contains(&word(t.get(i + 1))))
            && let Some(m) = month(word(t.get(k)))
            && let Some(c) = clock(v / 100 % 100, v % 100)
            && (1..=31).contains(&(v / 10_000))
        {
            let y = int(digits(t.get(k + 1))).and_then(|y| match digits(t.get(k + 1)).len() {
                2 => Some(2000 + y),
                4 => Some(y),
                _ => None,
            });
            (w.date, w.time) = (Some((y, m, v / 10_000)), Some(c));
            break;
        }
        if let Some((date, unsure, pair, len)) = date_at(&t, i, order) {
            (w.date, w.unsure, w.pair, a, z) = (Some(date), unsure, pair, i, i + len);
            break;
        }
    }
    let mut end = 0;
    if w.time.is_none() {
        let mut from = z;
        // 2026-11-14T04:00, 14/11/2026, 1200
        while from < t.len() && w.date.is_some() && (matches!(word(t.get(from)), "T" | "AT") || matches!(mark(t.get(from)), ',' | '.' | '-' | '/')) {
            from += 1;
        }
        for i in (from..t.len()).chain(0..a) {
            if let Some((c, len)) = time_at(&t, i, w.date.is_some() && i == from) {
                (w.time, end) = (Some(c), i + len);
                break;
            }
        }
    }
    for i in 0..t.len() {
        let here = word(t.get(i));
        let sign = i + 1 + usize::from(mark(t.get(i + 1)) == '(');
        w.zone = match here {
            "UTC" | "GMT" => offset_at(&t, sign).or(Some(0)),
            "LT" => offset_at(&t, sign),
            "Z" if i > 0 && !digits(t.get(i - 1)).is_empty() => Some(0),
            _ => ZONES.iter().find(|(n, _)| *n == here).map(|(_, m)| *m),
        };
        if w.zone.is_some() {
            break;
        }
    }
    let joined = t.iter().any(|x| x.0 == Tok::Word("T".into()));
    if w.zone.is_none() && end > 0 && (mark(t.get(end)) == '+' || joined) {
        w.zone = offset_at(&t, end);
    }
    w
}

// ---------- what a ship's words stand for ----------

fn has(t: &[Piece], exact: &[&str], inside: &[&str]) -> bool {
    t.iter().any(|(x, _)| matches!(x, Tok::Word(w) if exact.contains(&w.as_str()) || inside.iter().any(|i| w.contains(i))))
}

/// The kind of a report, from its name in a file or a line of a message.
pub fn event(t: &[Piece]) -> Option<&'static str> {
    let up = has(t, &["UP", "AWEIGH"], &["올림", "올렸"]);
    if has(t, &["WEIGH", "WEIGHED", "WEIGHING", "AWEIGH"], &["양묘", "抜錨", "揚錨", "起锚"]) || up && has(t, &["ANCHOR"], &["닻"]) {
        return Some("weigh");
    }
    if has(t, &["ANCHOR", "ANCHORED", "ANCHORING", "ANCHORAGE", "ANC"], &["닻", "투묘", "投錨", "抛锚", "FONDE", "MOUILL", "FUNDE"]) {
        return Some("anchor");
    }
    if has(t, &["NOON", "SEA"], &["정오", "正午", "MEDIOD", "MIDI", "MEIO"]) {
        return Some("noon");
    }
    if has(t, &["ATD", "DEP", "COSP", "DEPARTURE", "DEPARTED", "DEPART", "SAILED", "SAILING", "UNBERTHED"], &["출항", "출발", "出港", "出航", "离港", "SALIDA", "ZARPE", "DÉPART", "SAÍDA", "PARTIDA"]) {
        return Some("dep");
    }
    if has(t, &["ATA", "ARR", "EOSP", "ARRIVAL", "ARRIVED", "ARRIVE", "BERTHED"], &["입항", "도착", "入港", "到港", "着岸", "LLEGADA", "ARRIV", "CHEGADA"]) {
        return Some("arr");
    }
    // Only an estimate, so any other word goes first.
    has(t, &["ETD"], &[]).then_some("dep")
}

/// Why a ship is in port. None when the words are not known.
pub fn purpose(text: &str) -> Option<&'static str> {
    let t = tokens(text);
    let words: [(&str, &[&str], &[&str]); 10] = [
        ("sts", &["STS"], &["배 대 배"]),
        ("bunkers", &[], &["BUNKER", "연료", "급유", "補油", "加油"]),
        ("supplies", &["STORES", "PROVISIONS"], &["SUPPL", "보급"]),
        ("crew", &["CREW"], &["선원", "교대"]),
        ("repair", &["DOCK", "DRYDOCK"], &["REPAIR", "수리", "입거"]),
        ("distress", &["MEDICAL"], &["DISTRESS", "조난"]),
        ("weather", &["WEATHER"], &["SHELTER", "악천후"]),
        ("rescue", &["SAR", "SEARCH"], &["RESCUE", "구조", "수색"]),
        ("passengers", &[], &["PASSENGER", "승객"]),
        ("cargo", &["LOADING", "LOAD"], &["CARGO", "DISCHARG", "화물", "적하", "양하", "荷役"]),
    ];
    words.iter().find(|(_, exact, inside)| has(&t, exact, inside)).map(|(p, ..)| *p)
}

pub fn machine(w: &str) -> Option<&'static str> {
    Some(match w {
        "ME" | "MAIN" | "MAINENGINE" => "main",
        "AE" | "AUX" | "AUXILIARY" | "DG" | "GE" | "GENERATOR" | "GENERATORS" => "aux",
        "BLR" | "BLRS" | "BOILER" | "BOILERS" | "AB" => "boiler",
        "OTHER" | "OTHERS" | "IGG" | "INCINERATOR" => "other",
        w if w.contains("주기관") || w.contains("主機") || w.contains("主机") => "main",
        w if w.contains("보조기관") || w.contains("발전기") || w.contains("補機") || w.contains("辅机") => "aux",
        w if w.contains("보일러") || w.contains("ボイラ") || w.contains("锅炉") => "boiler",
        w if w.starts_with("기타") => "other",
        _ => return None,
    })
}

/// The fuel named at `i` and how many pieces its name takes.
pub fn fuel_at(t: &[Piece], i: usize, fuels: &[Fuel]) -> Option<(String, usize)> {
    let w = word(t.get(i));
    if w.is_empty() {
        return None;
    }
    // The longest name of the person's own fuels goes first: it may begin with a common one.
    let mut own: Vec<&Fuel> = fuels.iter().filter(|f| f.own).collect();
    own.sort_by_key(|f| std::cmp::Reverse(f.name.len()));
    for f in own {
        for name in [&f.name, &f.id] {
            let want = plain(name);
            let mut got = String::new();
            for (n, piece) in t.iter().enumerate().skip(i).take(12) {
                got.push_str(&match &piece.0 {
                    Tok::Num(s) | Tok::Word(s) => s.to_lowercase(),
                    Tok::Mark(_) => String::new(),
                });
                if !want.is_empty() && got == want {
                    return Some((f.id.clone(), n + 1 - i));
                }
                if !want.starts_with(&got) {
                    break;
                }
            }
        }
    }
    let id = match w {
        "HFO" | "IFO" | "HSFO" | "VLSFO" | "LSFO" | "HSHFO" | "LSHFO" | "중유" => "HFO",
        "LFO" => "LFO",
        "MGO" | "MDO" | "LSMGO" | "ULSMGO" | "DMA" | "GASOIL" | "경유" => "MGO",
        "LNG" | "BOG" => "LNG",
        "METHANOL" | "MEOH" | "메탄올" => "MEOH",
        "ETHANOL" | "ETOH" | "에탄올" => "ETOH",
        "BIODIESEL" | "FAME" | "바이오디젤" => "BIODIESEL",
        "HVO" => "HVO",
        "LPG" => {
            let k = 1 + usize::from(matches!(mark(t.get(i + 1)), '_' | '(' | '-'));
            return Some(match word(t.get(i + k)) {
                "B" | "BUTANE" => ("LPG_B".into(), k + 1),
                "P" | "PROPANE" => ("LPG_P".into(), k + 1),
                _ => ("LPG_P".into(), 1),
            });
        }
        _ => return None,
    };
    Some((id.into(), 1))
}
