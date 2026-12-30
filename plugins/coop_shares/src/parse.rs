//! Reads what people and banks write: days, times, amounts and tables. What cannot be read for sure is not read at all.
use crate::acts;
use crate::coop::half;
use crate::day;
use crate::rpc::{Out, user};
use calamine::{DataRef, ExcelDateTime, ExcelDateTimeType, Reader, Xlsx};
use chrono::{Datelike, NaiveDate};
use std::io::Cursor;

pub const FILE_TOP: usize = 5 * 1024 * 1024;
pub const ROWS_TOP: usize = 5000;
/// Lines above the data: a title, the account, the period.
pub const HEAD_WITHIN: usize = 20;
const COLUMNS_TOP: usize = 60;

pub fn halves(s: &str) -> String {
    s.chars().map(half).collect::<String>().trim().to_string()
}

// ---------- days ----------
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    DayFirst,
    MonthFirst,
}

/// How days are written here. `order` is what the rest of the column showed.
#[derive(Clone, Debug)]
pub struct How<'a> {
    pub today: &'a str,
    pub lang: &'a str,
    pub order: Option<Order>,
}

impl How<'_> {
    fn first(&self) -> Order {
        let own = if matches!(self.lang, "es" | "fr" | "pt-BR") { Order::DayFirst } else { Order::MonthFirst };
        self.order.unwrap_or(own)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dated {
    pub date: String,
    pub time: String,
    /// Day and month could be the other way round.
    pub unsure: bool,
}

/// `2026. 5. 10. 14:30` as numbers, each with what follows it.
fn numbers(s: &str) -> Vec<(&str, &str)> {
    let mut out = vec![];
    let mut rest = s;
    while rest.starts_with(|c: char| c.is_ascii_digit()) {
        let n = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        let next = rest[n..].find(|c: char| c.is_ascii_digit()).map_or(rest.len(), |i| n + i);
        out.push((&rest[..n], &rest[n..next]));
        rest = &rest[next..];
    }
    out
}

fn mark(sep: &str) -> bool {
    matches!(sep.trim(), "-" | "/" | "." | "년" | "年" | "월" | "月" | "‐" | "–")
}

fn made(y: i32, m: u32, d: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(y, m, d).filter(|d| (1900..=2200).contains(&d.year()))
}

fn short_year(yy: i32, today: NaiveDate) -> i32 {
    if 2000 + yy > today.year() + 10 { 1900 + yy } else { 2000 + yy }
}

/// Day and month from two numbers, and whether they could be the other way round.
fn turn(a: u32, b: u32, how: &How) -> (u32, u32, bool) {
    if a > 12 {
        (b, a, false)
    } else if b > 12 {
        (a, b, false)
    } else {
        let (m, d) = if how.first() == Order::MonthFirst { (a, b) } else { (b, a) };
        (m, d, a != b && how.order.is_none())
    }
}

pub fn date(text: &str, how: &How) -> Option<Dated> {
    let s = halves(text);
    let today = day::parse(how.today)?;
    let all = numbers(&s);
    let n = |i: usize| all.get(i).and_then(|(d, _)| d.parse::<u32>().ok().filter(|_| d.len() <= 4));
    let (first, sep) = *all.first()?;
    let sep2 = all.get(1).map_or("", |a| a.1);
    // The number the day ends with, so that what follows it is a time.
    let (day, last, unsure) = match first.len() {
        8 | 12 | 14 => {
            let d = made(first[..4].parse().ok()?, first[4..6].parse().ok()?, first[6..8].parse().ok()?)?;
            if first.len() > 8 {
                let t = time(&first[8..])?;
                return all[0].1.trim().is_empty().then(|| Dated { date: day::text(d), time: t, unsure: false });
            }
            (d, 0, false)
        }
        6 => (made(short_year(first[..2].parse().ok()?, today), first[2..4].parse().ok()?, first[4..].parse().ok()?)?, 0, false),
        4 if mark(sep) && mark(sep2) => (made(n(0)? as i32, n(1)?, n(2)?)?, 2, false),
        1 | 2 if matches!(sep.trim(), "년" | "年") && mark(sep2) => (made(short_year(n(0)? as i32, today), n(1)?, n(2)?)?, 2, false),
        1 | 2 if matches!(sep.trim(), "월" | "月") => (last_time(n(0)?, n(1)?, today)?, 1, false),
        1 | 2 if mark(sep) && mark(sep2) && all.len() > 2 => {
            let (a, b) = (n(0)?, n(1)?);
            match all[2].0.len() {
                4 => {
                    let (m, d, unsure) = turn(a, b, how);
                    (made(n(2)? as i32, m, d)?, 2, unsure)
                }
                2 => {
                    let year_first = || made(short_year(a as i32, today), b, n(2)?).filter(|d| *d <= today);
                    let year_last = || {
                        let (m, d, unsure) = turn(a, b, how);
                        Some((made(short_year(n(2)? as i32, today), m, d).filter(|d| *d <= today && d.year() + 10 > today.year())?, unsure))
                    };
                    let west = matches!(how.lang, "en" | "es" | "fr" | "pt-BR");
                    let (d, unsure) = match (west && a <= 31).then(year_last).flatten() {
                        Some(found) => found,
                        None => (year_first().or_else(|| made(short_year(a as i32, today), b, n(2)?))?, false),
                    };
                    (d, 2, unsure)
                }
                _ => return None,
            }
        }
        1 | 2 if mark(sep) => {
            let (m, d, unsure) = turn(n(0)?, n(1)?, how);
            (last_time(m, d, today)?, 1, unsure)
        }
        _ => return None,
    };
    let after = all[last].1.to_string() + &all[last + 1..].iter().map(|(d, s)| format!("{d}{s}")).collect::<String>();
    let time = rest_time(&after)?;
    Some(Dated { date: day::text(day), time, unsure })
}

/// The last such day up to today. The 29th of February is not looked for in earlier years.
fn last_time(m: u32, d: u32, today: NaiveDate) -> Option<NaiveDate> {
    let y = if (m, d) <= (today.month(), today.day()) { today.year() } else { today.year() - 1 };
    made(y, m, d)
}

/// What follows the day: nothing, a weekday or a time.
fn rest_time(after: &str) -> Option<String> {
    let mut s = after.trim_start_matches(['.', '일', '日', ',', ' ']).trim();
    if let Some(inner) = s.strip_prefix('(') {
        s = inner.split_once(')')?.1.trim();
    }
    s = s.strip_prefix('T').unwrap_or(s);
    if s.is_empty() || (s.chars().count() == 1 && "월화수목금토일月火水木金土日".contains(s)) { Some(String::new()) } else { time(s) }
}

/// `14:30:05`, `오후 2:30`, `2:30 PM`, `9시 5분`, `143005`. Seconds stay.
pub fn time(text: &str) -> Option<String> {
    let mut s = halves(text).to_lowercase();
    let mut half_day = None;
    for (word, pm) in [("오전", false), ("오후", true), ("上午", false), ("下午", true), ("午前", false), ("午後", true), ("a.m.", false), ("p.m.", true), ("am", false), ("pm", true)] {
        if s.contains(word) {
            s = s.replace(word, " ").trim().to_string();
            half_day = Some(pm);
            break;
        }
    }
    let spelled = s.contains(['시', '時', '时']);
    if spelled {
        s = s.replace(['시', '時', '时', '분', '分'], ":").replace(['초', '秒', ' '], "").trim_end_matches(':').to_string();
    }
    let s = s.split('.').next()?.trim_end_matches('z').trim().to_string();
    let bare = !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    let s = match s.len() {
        4 if bare => format!("{}:{}", &s[..2], &s[2..]),
        6 if bare => format!("{}:{}:{}", &s[..2], &s[2..4], &s[4..]),
        1 | 2 if bare && (spelled || half_day.is_some()) => format!("{s}:00"),
        _ => s,
    };
    let t = acts::time(&s).filter(|t| !t.is_empty())?;
    let Some(pm) = half_day else { return Some(t) };
    let h: u32 = t[..2].parse().ok()?;
    if h > 12 {
        return Some(t);
    }
    Some(format!("{:02}{}", h % 12 + if pm { 12 } else { 0 }, &t[2..]))
}

/// Which way round a column writes day and month: a number over 12 shows it.
pub fn order_of<'a>(cells: impl Iterator<Item = &'a str>) -> Option<Order> {
    let (mut day, mut month) = (false, false);
    for c in cells {
        let s = halves(c);
        let all = numbers(&s);
        if all.len() < 2 || all[0].0.len() > 2 || !matches!(all[0].1.trim(), "/" | "-" | ".") || (all.len() > 2 && mark(all[1].1) && all[2].0.len() != 4) {
            continue;
        }
        let over = |i: usize| all[i].0.parse::<u32>().is_ok_and(|n| (13..=31).contains(&n));
        day |= over(0);
        month |= over(1);
    }
    match (day, month) {
        (true, false) => Some(Order::DayFirst),
        (false, true) => Some(Order::MonthFirst),
        _ => None,
    }
}

// ---------- amounts ----------
const SCALES: [(&str, i128); 12] = [("억", 100_000_000), ("億", 100_000_000), ("亿", 100_000_000), ("만", 10_000), ("万", 10_000), ("萬", 10_000), ("천", 1000), ("千", 1000), ("백", 100), ("百", 100), ("십", 10), ("十", 10)];

/// `1만 5천`, `10万`, `1.5만`. In hundredths, so `1.5` counts.
fn spelled(s: &str) -> Option<i128> {
    let (mut total, mut section, mut rest, mut last) = (0i128, 0i128, s, i128::MAX / 100);
    while !rest.is_empty() {
        let n = rest.find(|c: char| !c.is_ascii_digit() && c != ',' && c != '.').unwrap_or(rest.len());
        let number = if n == 0 { None } else { Some(hundredths(&rest[..n])?) };
        rest = &rest[n..];
        let Some((word, scale)) = SCALES.iter().find(|(w, _)| rest.starts_with(w)) else {
            // What follows `10만` is below it: `10만원 900101` is an amount and another number.
            let tail = number.filter(|n| *n < last * 100)?;
            return rest.is_empty().then_some(total + section + tail);
        };
        rest = &rest[word.len()..];
        last = *scale;
        if *scale >= 10_000 {
            total += (section + number.unwrap_or(if section == 0 { 100 } else { 0 })) * scale;
            section = 0;
        } else {
            section += number.unwrap_or(100) * scale;
        }
    }
    Some(total + section)
}

/// A number whose decimals, if any, are a point and one or two digits, or commas in threes.
fn hundredths(s: &str) -> Option<i128> {
    let (whole, part) = match s.rsplit_once('.') {
        Some((w, p)) if !p.is_empty() && p.len() <= 2 => (w, p),
        Some(_) => return None,
        None => (s, ""),
    };
    let whole = grouped(whole)?;
    Some(whole * 100 + format!("{part:0<2}").parse::<i128>().ok()?)
}

/// Digits, or digits in threes with one kind of mark between.
fn grouped(s: &str) -> Option<i128> {
    let mark = s.chars().find(|c| !c.is_ascii_digit());
    let ok = match mark {
        None => !s.is_empty(),
        Some(m) => s.split(m).enumerate().all(|(i, g)| g.chars().all(|c| c.is_ascii_digit()) && if i == 0 { (1..=3).contains(&g.len()) } else { g.len() == 3 }),
    };
    if ok && s.len() <= 24 { s.chars().filter(char::is_ascii_digit).collect::<String>().parse().ok() } else { None }
}

/// An amount in the currency's smallest unit. Money going out is negative.
pub fn money(text: &str, digits: u32) -> Option<i64> {
    let mut s: String = halves(text).chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase();
    let mut minus = false;
    if s.starts_with('(') && s.ends_with(')') {
        s = s[1..s.len() - 1].to_string();
        minus = true;
    }
    for m in ["R$", "US$", "CN¥", "JP¥", "KRW", "USD", "JPY", "CNY", "EUR", "BRL", "RMB", "₩", "￦", "$", "¥", "￥", "€", "원정", "원", "円", "圆", "元", "+"] {
        s = s.replace(m, "");
    }
    for m in ["-", "−", "–", "△", "▲"] {
        if let Some(rest) = s.strip_prefix(m).or_else(|| s.strip_suffix(m)) {
            s = rest.to_string();
            minus = true;
            break;
        }
    }
    let cents = if SCALES.iter().any(|(w, _)| s.contains(w)) {
        spelled(&s)?
    } else {
        // The last mark is a decimal point only before one or two digits.
        match s.rfind(['.', ',', '\'']) {
            Some(i) if (1..=2).contains(&(s.len() - i - 1)) => {
                let part = &s[i + 1..];
                let whole = &s[..i];
                let mark = s[i..].chars().next()?;
                // `1,00` where there are no decimals is a slip, not 1.
                if whole.contains(mark) || (digits == 0 && mark == ',' && !whole.contains('.')) {
                    return None;
                }
                grouped(whole)? * 100 + format!("{part:0<2}").parse::<i128>().ok()?
            }
            _ => grouped(&s)? * 100,
        }
    };
    if digits == 0 && cents % 100 != 0 {
        return None;
    }
    let n = i64::try_from(if digits == 0 { cents / 100 } else { cents }).ok()?;
    Some(if minus { -n } else { n })
}

/// `10`, `10좌`, `1,000 shares`.
pub fn count(text: &str) -> Option<i64> {
    let s: String = halves(text).chars().filter(|c| !c.is_whitespace()).collect();
    let end = s.find(|c: char| !c.is_ascii_digit() && c != ',').unwrap_or(s.len());
    let unit = s[end..].to_lowercase();
    let known = ["", ".0", ".00", "좌", "구좌", "口", "股", "份", "shares", "share", "parts", "part", "participaciones", "participación", "cotas", "cota", "quotas", "quota"];
    if !known.contains(&unit.as_str()) { None } else { grouped(&s[..end]).and_then(|n| i64::try_from(n).ok()) }
}

// ---------- in running text ----------
/// The first piece of `line` that `read` understands, the longest one at that place.
fn find<T>(line: &str, longest: usize, read: impl Fn(&str) -> Option<T>) -> Option<(usize, usize, T)> {
    let at: Vec<usize> = line.char_indices().map(|(i, _)| i).chain([line.len()]).collect();
    let chars: Vec<char> = line.chars().collect();
    let digit = |i: usize| chars.get(i).is_some_and(|c| half(*c).is_ascii_digit());
    for i in 0..chars.len() {
        let starts = digit(i) || "₩￦$¥€(-−".contains(chars[i]);
        if !starts || (i > 0 && (digit(i - 1) || (matches!(chars[i - 1], '.' | ',' | '/' | '-' | ':') && i > 1 && digit(i - 2)))) {
            continue;
        }
        for j in (i + 1..=chars.len().min(i + longest)).rev() {
            if chars[j - 1].is_whitespace() || (digit(j - 1) && digit(j)) {
                continue;
            }
            if let Some(v) = read(&line[at[i]..at[j]]) {
                return Some((at[i], at[j], v));
            }
        }
    }
    None
}

pub fn find_date(line: &str, how: &How) -> Option<(usize, usize, Dated)> {
    find(line, 30, |s| {
        let digits = s.chars().filter(|c| half(*c).is_ascii_digit()).count();
        // `10.5` and `260510` in a sentence are more often something else.
        let marks = s.matches(['.', '-']).count();
        let vague = (digits < 5 && marks < 2 && !s.contains(['/', '월', '月'])) || s.chars().all(|c| half(c).is_ascii_digit()) && digits != 8;
        // `2026-03-02 1000` is a day and an amount.
        let timed = s.contains([':', '：', '시', '時', '时']);
        if vague { None } else { date(s, how).filter(|d| d.time.is_empty() || timed) }
    })
}

/// An amount with a currency, commas or a spelled unit first, then the largest bare number.
pub fn find_money(line: &str, digits: u32) -> Option<(usize, usize, i64)> {
    let marked = |s: &str| s.contains(['원', '₩', '￦', '$', '¥', '€', '円', '元', '만', '万', '억', '천', ',']);
    let read = |s: &str| money(s, digits).filter(|n| *n > 0);
    if let Some(found) = find(line, 24, |s| if marked(s) { read(s) } else { None }) {
        return Some(found);
    }
    let mut best: Option<(usize, usize, i64)> = None;
    let mut from = 0;
    while let Some((a, b, n)) = find(&line[from..], 24, read) {
        if best.is_none_or(|x| x.2 < n) {
            best = Some((from + a, from + b, n));
        }
        from += b;
    }
    best
}

pub fn find_count(line: &str) -> Option<(usize, usize, i64)> {
    let unit = |s: &str| !s.ends_with(|c: char| half(c).is_ascii_digit());
    find(line, 24, |s| if unit(s) { count(s) } else { None }).or_else(|| find(line, 12, count))
}

// ---------- tables ----------
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub text: String,
    /// A number cell of a workbook, as it is kept there.
    pub num: Option<f64>,
}

impl Cell {
    fn text(s: impl Into<String>) -> Self {
        Cell { text: s.into().trim().to_string(), num: None }
    }

    pub fn date(&self, how: &How) -> Option<Dated> {
        match self.num {
            Some(n) if (10_000.0..100_000.0).contains(&n) => {
                let d = stamp(&ExcelDateTime::new(n, ExcelDateTimeType::DateTime, false), n.fract() != 0.0);
                date(&d, how)
            }
            // Pasted from a sheet whose column lost its format.
            None if self.text.len() == 5 && self.text.chars().all(|c| c.is_ascii_digit()) => {
                let n = self.text.parse().ok()?;
                Cell { num: Some(n), ..Cell::default() }.date(how)
            }
            _ => date(&self.text, how),
        }
    }

    pub fn time(&self) -> Option<String> {
        match self.num {
            Some(n) if (0.0..1.0).contains(&n) => {
                let s = (n * 86400.0).round() as u32 % 86400;
                Some(format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60))
            }
            _ => time(&self.text),
        }
    }

    pub fn money(&self, digits: u32) -> Option<i64> {
        match self.num {
            Some(n) => {
                let scaled = n * 10f64.powi(digits as i32);
                ((scaled - scaled.round()).abs() < 1e-4 && scaled.abs() < 9e15).then_some(scaled.round() as i64)
            }
            None => money(&self.text, digits),
        }
    }
}

/// `2026-05-10`, with the time when there is one.
fn stamp(d: &ExcelDateTime, timed: bool) -> String {
    let (y, m, day, h, min, s, ms) = d.to_ymd_hms_milli();
    let s = if ms >= 500 && s < 59 { s + 1 } else { s };
    if timed { format!("{y:04}-{m:02}-{day:02} {h:02}:{min:02}:{s:02}") } else { format!("{y:04}-{m:02}-{day:02}") }
}

/// Rows with the line they stood on, empty ones too.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub rows: Vec<(usize, Vec<Cell>)>,
}

impl Table {
    pub fn width(&self) -> usize {
        self.rows.iter().map(|(_, r)| r.len()).max().unwrap_or(0)
    }
}

/// Text cut at `by`. A quoted cell may hold the mark and line ends.
pub fn cut(text: &str, by: char) -> Table {
    let mut rows = vec![];
    let (mut row, mut cell) = (vec![], String::new());
    let (mut quoted, mut line, mut begun) = (false, 1, 1);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' if quoted => quoted = false,
            '"' if cell.trim().is_empty() => {
                cell.clear();
                quoted = true;
            }
            '\r' if !quoted && chars.peek() == Some(&'\n') => {}
            '\n' | '\r' if !quoted => {
                row.push(Cell::text(std::mem::take(&mut cell)));
                rows.push((begun, std::mem::take(&mut row)));
                line += 1;
                begun = line;
            }
            c if c == by && !quoted => row.push(Cell::text(std::mem::take(&mut cell))),
            c => {
                line += usize::from(c == '\n');
                cell.push(if c == '\n' { ' ' } else { c });
            }
        }
        if row.len() > COLUMNS_TOP {
            row.truncate(COLUMNS_TOP);
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(Cell::text(cell));
        rows.push((begun, row));
    }
    Table { rows }
}

/// Commas, semicolons, tabs or bars: whichever cuts the first lines into the most columns alike.
pub fn delimiter(text: &str) -> char {
    let score = |by: char| {
        let part: String = text.lines().take(30).collect::<Vec<_>>().join("\n");
        let mut widths: Vec<usize> = cut(&part, by).rows.iter().map(|(_, r)| r.len()).filter(|n| *n > 1).collect();
        widths.sort_unstable();
        let alike = widths.chunk_by(|a, b| a == b).map(|c| c.len() * (c[0] - 1)).max().unwrap_or(0);
        (alike, by == '\t')
    };
    [',', ';', '|', '\t'].into_iter().max_by_key(|by| score(*by)).unwrap_or(',')
}

fn decode(data: &[u8], lang: &str) -> Out<String> {
    if let Some((e, bom)) = encoding_rs::Encoding::for_bom(data) {
        return Ok(e.decode_without_bom_handling(&data[bom..]).0.into_owned());
    }
    if let Ok(s) = std::str::from_utf8(data) {
        return if s.contains('\0') { Err(user("error.file_kind")) } else { Ok(s.into()) };
    }
    if data.contains(&0) {
        return Err(user("error.file_kind"));
    }
    let first = match lang {
        "ja" => encoding_rs::SHIFT_JIS,
        "zh-Hans" => encoding_rs::GB18030,
        _ => encoding_rs::EUC_KR,
    };
    for e in [first, encoding_rs::EUC_KR, encoding_rs::WINDOWS_1252] {
        if let Some(s) = e.decode_without_bom_handling_and_without_replacement(data) {
            return Ok(s.into_owned());
        }
    }
    Err(user("error.file_kind"))
}

/// The first sheet of a workbook, cell by cell: one stray cell far away must not cost memory for all between.
fn workbook(data: &[u8]) -> Out<Table> {
    let bad = |e: String| {
        eprintln!("workbook: {e}");
        user("error.file_kind")
    };
    let mut book: Xlsx<_> = Xlsx::new(Cursor::new(data)).map_err(|e| bad(e.to_string()))?;
    let name = book.sheet_names().first().cloned().ok_or_else(|| user("error.no_rows"))?;
    let mut cells = book.worksheet_cells_reader(&name).map_err(|e| bad(e.to_string()))?;
    let mut rows: std::collections::BTreeMap<u32, Vec<Cell>> = Default::default();
    while let Some(cell) = cells.next_cell().map_err(|e| bad(e.to_string()))? {
        let (r, c) = cell.get_position();
        let value = match cell.get_value() {
            DataRef::Empty | DataRef::Error(_) => continue,
            DataRef::Int(n) => Cell { text: n.to_string(), num: Some(*n as f64) },
            DataRef::Float(n) => Cell { text: n.to_string(), num: Some(*n) },
            DataRef::String(s) => Cell::text(s.replace(['\n', '\r'], " ")),
            DataRef::SharedString(s) => Cell::text(s.replace(['\n', '\r'], " ")),
            DataRef::Bool(b) => Cell::text(b.to_string()),
            DataRef::DateTime(d) if d.as_f64() < 1.0 => Cell { text: String::new(), num: Some(d.as_f64()) },
            DataRef::DateTime(d) => Cell::text(stamp(d, d.as_f64().fract() != 0.0)),
            DataRef::DateTimeIso(s) | DataRef::DurationIso(s) => Cell::text(s.clone()),
        };
        if value == Cell::default() || c as usize >= COLUMNS_TOP {
            continue;
        }
        if rows.len() > ROWS_TOP + HEAD_WITHIN && !rows.contains_key(&r) {
            return Err(user("error.too_many"));
        }
        let row = rows.entry(r).or_default();
        if row.len() <= c as usize {
            row.resize(c as usize + 1, Cell::default());
        }
        row[c as usize] = value;
    }
    Ok(Table { rows: rows.into_iter().map(|(r, cells)| (r as usize + 1, cells)).collect() })
}

/// A workbook or a delimited text file, told by what is in it.
pub fn file(data: &[u8], lang: &str) -> Out<Table> {
    if data.len() > FILE_TOP {
        return Err(user("error.too_big"));
    }
    if data.starts_with(b"PK\x03\x04") {
        return workbook(data);
    }
    // The old binary format, and what a password turns a workbook into.
    if data.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) || data.starts_with(b"%PDF") {
        return Err(user("error.file_kind"));
    }
    let text = decode(data, lang)?;
    Ok(cut(&text, delimiter(&text)))
}
