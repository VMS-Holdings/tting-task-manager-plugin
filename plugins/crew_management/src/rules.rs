//! Days and what is worked out from them. Nothing here reads the database or the clock.
use chrono::{Datelike, Days, Months, NaiveDate};
use serde_json::{Map, Value, json};

pub type Day = NaiveDate;

/// The order on board: id, the trade's own short form, officer or not.
pub const RANKS: [(&str, &str, bool); 15] = [
    ("master", "CAPT", true),
    ("officer1", "C/O", true),
    ("officer2", "2/O", true),
    ("officer3", "3/O", true),
    ("engineer_chief", "C/E", true),
    ("engineer1", "1/E", true),
    ("engineer2", "2/E", true),
    ("engineer3", "3/E", true),
    ("bosun", "BSN", false),
    ("ab", "AB", false),
    ("oiler1", "1/OLR", false),
    ("oiler", "OLR", false),
    ("oiler_a", "OLR-A", false),
    ("cook", "C/CK", false),
    ("cadet", "D/CDT", false),
];
pub const KINDS: [&str; 5] = ["license", "paper", "training", "appointment", "contract"];
pub const NEEDED: [&str; 3] = ["all", "officers", "none"];
pub const SEATS_TOP: i64 = 20;
/// Changes of a ship this close to the first one become one change.
const TOGETHER: i64 = 14;
/// A vacant seat of a ship with no change ahead.
const VACANT_IN: u64 = 7;

pub fn rank_at(id: &str) -> Option<usize> {
    RANKS.iter().position(|r| r.0 == id)
}

pub fn short(id: &str) -> &str {
    rank_at(id).map_or(id, |i| RANKS[i].1)
}

pub fn officer(id: &str) -> bool {
    rank_at(id).is_some_and(|i| RANKS[i].2)
}

/// `AB 2` where the ship has more than one such seat.
pub fn seat_name(rank: &str, seat: i64, seats: i64) -> String {
    if seats > 1 { format!("{} {seat}", short(rank)) } else { short(rank).to_string() }
}

pub fn default_seats(rank: &str) -> i64 {
    match rank {
        "ab" => 3,
        "oiler" => 2,
        "oiler_a" | "cadet" => 0,
        _ => 1,
    }
}

pub fn seats_json(n: impl Fn(&str) -> i64) -> Value {
    Value::Object(RANKS.iter().map(|r| (r.0.to_string(), json!(n(r.0)))).collect::<Map<_, _>>())
}

/// Only `YYYY-MM-DD`, the way days are kept.
pub fn day(text: &str) -> Option<Day> {
    let plain = text.len() == 10 && text.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
    plain.then(|| Day::parse_from_str(text, "%Y-%m-%d").ok()).flatten().filter(|d| (1900..=2200).contains(&d.year()))
}

pub fn iso(d: Day) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn iso_or(d: Option<Day>) -> Value {
    d.map_or(Value::Null, |d| json!(iso(d)))
}

pub fn plus(d: Day, days: i64) -> Day {
    if days < 0 { d.checked_sub_days(Days::new(days.unsigned_abs())) } else { d.checked_add_days(Days::new(days as u64)) }.unwrap_or(d)
}

pub fn between(from: Day, to: Day) -> i64 {
    (to - from).num_days()
}

/// 1. Days left. Below 0: that many days past.
pub fn left(expires: Option<Day>, basis: Day) -> Option<i64> {
    expires.map(|e| between(basis, e))
}

/// The same day `n` months on, or the last day of a shorter month.
pub fn months_on(d: Day, n: u32) -> Day {
    d.checked_add_months(Months::new(n)).unwrap_or(d)
}

/// 2. Runs out within `n` months, or has already.
pub fn within(expires: Option<Day>, basis: Day, n: u32) -> bool {
    expires.is_some_and(|e| e <= months_on(basis, n))
}

/// 3. The last day of a term of `n` months.
pub fn fill(start: Day, n: u32) -> Day {
    plus(months_on(start, n), -1)
}

/// 4. Both the first and the last day count.
pub fn days_aboard(on: Day, end: Day) -> i64 {
    between(on, end) + 1
}

/// 5. When a stay ends. `None`: nobody has said.
pub fn end(off: Option<Day>, due: Option<Day>, next_on: Option<Day>) -> Option<Day> {
    off.or(match (due, next_on) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    })
}

/// Two stays share a day other than the one they meet on. No end: it goes on.
pub fn overlap(a: (Day, Option<Day>), b: (Day, Option<Day>)) -> bool {
    b.1.is_none_or(|end| a.0 < end) && a.1.is_none_or(|end| b.0 < end)
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Paper {
    None,
    Before,
    During,
    Ok,
}

impl Paper {
    pub fn key(self) -> &'static str {
        match self {
            Paper::None => "none",
            Paper::Before => "before",
            Paper::During => "during",
            Paper::Ok => "ok",
        }
    }
}

/// 7. One certificate against a stay. `expires` `None`: it never runs out.
pub fn paper(expires: Option<Day>, on: Day, end: Day) -> Paper {
    match expires {
        Some(e) if e < on => Paper::Before,
        Some(e) if e < end => Paper::During,
        _ => Paper::Ok,
    }
}

/// 9. For one ship: the days people leave, and how many seats are vacant. Gives the day of each, in the same order, the vacant last.
pub fn grouped(leave: &[Day], vacant: usize, today: Day) -> Vec<Day> {
    let mut order: Vec<usize> = (0..leave.len()).collect();
    order.sort_by_key(|i| leave[*i].max(today));
    let mut out = vec![today; leave.len()];
    let mut first: Option<Day> = None;
    for i in order {
        let d = leave[i].max(today);
        let start = first.filter(|f| between(*f, d) <= TOGETHER).unwrap_or(d);
        first = Some(start);
        out[i] = start;
    }
    let empty = out.iter().min().copied().unwrap_or(plus(today, VACANT_IN as i64));
    out.extend(std::iter::repeat_n(empty, vacant));
    out
}

/// 10. What to do about a certificate that runs out. `end` is when the stay ends, `None` when nobody has said.
pub fn act(status: &str, expires: Day, end: Option<Day>, today: Day) -> &'static str {
    match status {
        "planned" => "renew_before",
        "aboard" => match end {
            // Still aboard past the day, so the stay reaches at least to today.
            _ if expires < today => "renew_aboard",
            None => "set_due",
            Some(e) if expires < e.max(today) => "renew_aboard",
            Some(_) => "renew_after",
        },
        _ => "renew",
    }
}

/// 11. The two years of the bars: their first day and how many days.
pub fn years(year: i32) -> (Day, i64) {
    let from = Day::from_ymd_opt(year - 1, 1, 1).unwrap_or_default();
    (from, between(from, Day::from_ymd_opt(year, 12, 31).unwrap_or(from)) + 1)
}

/// The part of a span that is on the table, as days from its first day and a length. No end: to the edge.
pub fn cut(table: (Day, i64), start: Day, end: Option<Day>) -> Option<(i64, i64)> {
    let a = between(table.0, start);
    let b = end.map_or(table.1, |e| between(table.0, e));
    let (left, right) = (a.max(0), b.min(table.1));
    // A stay of one day has no length but is there.
    (right > left || (a == b && (0..table.1).contains(&a))).then_some((left, right - left))
}
