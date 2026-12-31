//! Days and terms as people write them.
use chrono::{Datelike, Days, Local, Months, NaiveDate};
use plugin_kit::rpc::{Out, user};

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

/// Which of two small numbers is the day.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Order {
    Ymd,
    Dmy,
    Mdy,
}

impl Order {
    pub fn of(s: &str) -> Option<Self> {
        match s {
            "ymd" => Some(Order::Ymd),
            "dmy" => Some(Order::Dmy),
            "mdy" => Some(Order::Mdy),
            _ => None,
        }
    }
}

pub fn iso(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn of(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

const MONTHS: [&[&str]; 12] = [
    &["jan", "ene"], &["feb", "fév", "fev"], &["mar"], &["apr", "abr", "avr"], &["may", "mai"], &["jun", "juin"],
    &["jul", "juil"], &["aug", "ago", "aoû", "aou"], &["sep", "set"], &["oct", "out"], &["nov"], &["dec", "dic", "dez", "déc"],
];

fn month(word: &str) -> Option<u32> {
    let w = word.to_lowercase();
    // The longer names first: "juin" and "juil" begin alike.
    let found = MONTHS.iter().enumerate().flat_map(|(i, names)| names.iter().map(move |n| (n.len(), i, *n))).filter(|(_, _, n)| w.starts_with(n)).max_by_key(|(len, _, _)| *len);
    found.map(|(_, i, _)| i as u32 + 1)
}

fn year(text: &str) -> Option<i32> {
    let y: i32 = text.parse().ok()?;
    match text.len() {
        4 => (1900..2200).contains(&y).then_some(y),
        2 => Some(2000 + y),
        _ => None,
    }
}

/// The day, and whether the day and the month could be the other way around.
pub fn read(text: &str, order: Option<Order>) -> Option<(NaiveDate, bool)> {
    let mut parts: Vec<String> = vec![];
    let mut kind = 0;
    for c in text.trim().chars() {
        let k = if c.is_ascii_digit() { 1 } else if c.is_alphabetic() { 2 } else { 0 };
        if k != 0 && k == kind {
            if let Some(last) = parts.last_mut() {
                last.push(c);
            }
        } else if k != 0 {
            parts.push(c.to_string());
        }
        kind = k;
    }
    // 13th, 2026년 7월 13일
    parts.retain(|p| !["st", "nd", "rd", "th", "de", "년", "월", "일", "年", "月", "日"].contains(&p.to_lowercase().as_str()));
    if let [one] = parts.as_slice() && one.len() == 8 && one.bytes().all(|b| b.is_ascii_digit()) {
        return Some((NaiveDate::from_ymd_opt(year(&one[..4])?, one[4..6].parse().ok()?, one[6..].parse().ok()?)?, false));
    }
    let [a, b, c] = parts.as_slice() else { return None };
    let day = |y: &str, m: u32, d: &str| NaiveDate::from_ymd_opt(year(y)?, m, d.parse().ok()?);
    if !b.as_bytes()[0].is_ascii_digit() {
        return Some((if a.len() == 4 { day(a, month(b)?, c)? } else { day(c, month(b)?, a)? }, false));
    }
    if !a.as_bytes()[0].is_ascii_digit() {
        return Some((day(c, month(a)?, b)?, false));
    }
    if !c.as_bytes()[0].is_ascii_digit() || a.len() > 4 || b.len() > 2 {
        return None;
    }
    let m = |t: &str| t.parse::<u32>().ok();
    if a.len() == 4 || (order == Some(Order::Ymd) && c.len() == 2) {
        return Some((day(a, m(b)?, c)?, false));
    }
    let (x, y) = (m(a)?, m(b)?);
    match (x <= 12, y <= 12) {
        (true, true) => Some((if order == Some(Order::Mdy) { day(c, x, b)? } else { day(c, y, a)? }, order.is_none() && x != y)),
        (false, _) => Some((day(c, y, a)?, false)),
        (true, false) => Some((day(c, x, b)?, false)),
    }
}

/// A day a person typed, as it is kept.
pub fn typed(text: &str, order: Option<Order>) -> Out<Option<String>> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    read(text, order).map(|(d, _)| Some(iso(d))).ok_or_else(|| user("error.date"))
}

/// Days after the invoice, and whether to go on to the end of that month.
pub fn terms(text: &str) -> Option<(u64, bool)> {
    let low = text.to_lowercase();
    let eom = low.contains("eom") || low.contains("end of month") || low.contains("말일");
    let digits: String = low.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        let now = ["immediate", "on receipt", "upon receipt", "cash", "즉시"].iter().any(|w| low.contains(w));
        return (now || eom).then_some((0, eom));
    }
    let days: u64 = digits.parse().ok()?;
    (days <= 3650).then_some((days, eom))
}

pub fn terms_text(text: &str) -> Option<String> {
    terms(text).map(|(days, eom)| format!("{days}{}", if eom { " EOM" } else { "" }))
}

pub fn due(issued: &str, conditions: &str) -> Option<String> {
    let (days, eom) = terms(conditions)?;
    let d = of(issued)?.checked_add_days(Days::new(days))?;
    let end = || d.with_day(1)?.checked_add_months(Months::new(1))?.pred_opt();
    Some(iso(if eom { end()? } else { d }))
}

pub fn left(due: &str, today: NaiveDate) -> Option<i64> {
    Some((of(due)? - today).num_days())
}
