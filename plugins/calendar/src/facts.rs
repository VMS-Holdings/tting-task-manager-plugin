//! What the code itself works out from a few days: overlaps, the busiest day, deadlines and free time.
use crate::day;
use crate::item::{DAY, Item};
use chrono::{NaiveDate, NaiveDateTime};

const OPENS: i64 = 9 * 60;
const CLOSES: i64 = 21 * 60;
pub const SHORTEST: i64 = 60;
const MANY: usize = 4;
const LONG_DAY: i64 = 6 * 60;

#[derive(Debug, Clone)]
pub struct Overlap {
    pub date: NaiveDate,
    /// For how long two or more of them are on at once.
    pub minutes: i64,
    pub items: Vec<Item>,
}

/// Items whose times overlap one after another are one group. What already ended today is left out.
pub fn overlaps(items: &[Item], from: NaiveDate, now: NaiveDateTime) -> Vec<Overlap> {
    let today = day::days(from, now.date()) * DAY;
    let ended = |end: i64| today < end && end <= today + day::minutes(now);
    let spans = items.iter().filter_map(|i| i.span(from).map(|(a, b)| (a.max(0), b, i)));
    let mut spans: Vec<(i64, i64, &Item)> = spans.filter(|(a, b, _)| a < b && !ended(*b)).collect();
    spans.sort_by(|x, y| (x.0, -x.1, &x.2.title, &x.2.key).cmp(&(y.0, -y.1, &y.2.title, &y.2.key)));
    let mut out: Vec<Overlap> = vec![];
    let mut group: Vec<&Item> = vec![];
    let (mut until, mut counted, mut open) = (i64::MIN, 0, false);
    for (a, b, i) in spans {
        if a < until {
            if !open {
                out.push(Overlap { date: day::plus(from, a / DAY), minutes: 0, items: group.iter().map(|x| (*x).clone()).collect() });
                (open, counted) = (true, a);
            }
            if let Some(last) = out.last_mut() {
                last.minutes += (b.min(until) - a.max(counted)).max(0);
                last.items.push(i.clone());
            }
            counted = counted.max(b.min(until));
            until = until.max(b);
        } else {
            (group, until, open) = (vec![i], b, false);
        }
    }
    out
}

/// Minutes of the day taken by timed items, counted once where they overlap, as pieces in order.
fn taken(items: &[Item], d: NaiveDate) -> Vec<(i64, i64)> {
    let mut of: Vec<(i64, i64)> = items.iter().filter_map(|i| i.span(d)).map(|(a, b)| (a.max(0), b.min(DAY))).filter(|(a, b)| a < b).collect();
    of.sort_unstable();
    let mut out: Vec<(i64, i64)> = vec![];
    for (a, b) in of {
        match out.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

fn each_day(from: NaiveDate, to: NaiveDate) -> impl Iterator<Item = NaiveDate> {
    (0..=day::days(from, to)).map(move |n| day::plus(from, n))
}

/// The one busy day with the most on it, the earliest if there are several.
pub fn busiest(items: &[Item], from: NaiveDate, to: NaiveDate) -> Option<(NaiveDate, usize)> {
    let count = |d: NaiveDate| (d, items.iter().filter(|i| i.touches(d)).count());
    let busy = |(d, n): &(NaiveDate, usize)| *n >= MANY || taken(items, *d).iter().map(|(a, b)| b - a).sum::<i64>() >= LONG_DAY;
    each_day(from, to).map(count).filter(busy).reduce(|best, x| if x.1 > best.1 { x } else { best })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slot {
    pub date: NaiveDate,
    pub start: i64,
    pub end: i64,
}

/// An hour or more with nothing on, by day and from now on. A whole day of the calendar for leave has none.
pub fn free(items: &[Item], leave: Option<i64>, from: NaiveDate, to: NaiveDate, now: NaiveDateTime) -> Vec<Slot> {
    let today = now.date();
    let mut out = vec![];
    for date in each_day(from.max(today), to) {
        if items.iter().any(|i| leave.is_some() && i.list == leave && i.time.is_none() && i.touches(date)) {
            continue;
        }
        let mut at = if date == today { OPENS.max((day::minutes(now) + 29) / 30 * 30) } else { OPENS };
        for (a, b) in taken(items, date).into_iter().chain([(CLOSES, CLOSES)]) {
            let end = a.min(CLOSES);
            if end - at >= SHORTEST {
                out.push(Slot { date, start: at, end });
            }
            at = at.max(b);
        }
    }
    out
}

/// Free time before a deadline, by the number of the slot: until the day before, else on the day itself.
pub fn usable(slots: &[Slot], due: &Item) -> Vec<(usize, Slot)> {
    let of = |on: fn(&NaiveDate, &NaiveDate) -> bool| slots.iter().copied().enumerate().filter(move |(_, s)| on(&s.date, &due.start));
    let before: Vec<(usize, Slot)> = of(NaiveDate::lt).collect();
    if !before.is_empty() {
        return before;
    }
    let by = due_time(due).unwrap_or(DAY);
    of(NaiveDate::eq).map(|(n, s)| (n, Slot { end: s.end.min(by), ..s })).filter(|(_, s)| s.end - s.start >= SHORTEST).collect()
}

pub fn due_time(due: &Item) -> Option<i64> {
    due.time.map(|t| t.0).or(due.at)
}

/// Deadlines still ahead, the earliest first.
pub fn deadlines(items: &[Item], from: NaiveDate, to: NaiveDate, now: NaiveDateTime) -> Vec<Item> {
    let ahead = |i: &&Item| i.start != now.date() || due_time(i).is_none_or(|t| t > day::minutes(now));
    let mut of: Vec<Item> = items.iter().filter(|i| i.deadline && (from..=to).contains(&i.start)).filter(ahead).cloned().collect();
    of.sort_by(|a, b| (a.start, due_time(a).unwrap_or(DAY), &a.title, &a.key).cmp(&(b.start, due_time(b).unwrap_or(DAY), &b.title, &b.key)));
    of
}

/// When it is over, as a day and minutes of it. What is due at a time is over a minute after it.
pub fn over(i: &Item) -> (NaiveDate, i64) {
    match (i.time, i.at) {
        (Some((_, end)), _) => (i.end, end),
        (None, Some(at)) => (i.start, at + 1),
        (None, None) => (day::plus(i.last(), 1), 0),
    }
}

/// What comes next, by the day it is next on. Within a day what has a time comes first, by the clock.
pub fn ahead(items: &[Item], now: NaiveDateTime) -> Vec<(NaiveDate, &Item)> {
    let today = now.date();
    let time = |i: &Item| due_time(i).map_or(DAY, |t| if i.start < today { 0 } else { t });
    let mut of: Vec<(NaiveDate, &Item)> = items.iter().filter(|i| over(i) > (today, day::minutes(now))).map(|i| (i.start.max(today), i)).collect();
    of.sort_by(|(x, a), (y, b)| (x, time(a)).cmp(&(y, time(b))).then_with(|| a.order(b, *x)));
    of
}
