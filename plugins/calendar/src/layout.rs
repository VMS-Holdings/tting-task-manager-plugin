//! Where the items go on the month and the week.
use crate::day;
use crate::item::{DAY, Item};
use chrono::{Datelike, NaiveDate};
use serde_json::{Value, json};

pub fn week_of(d: NaiveDate, sunday: bool) -> NaiveDate {
    let monday = day::monday(d);
    match (sunday, day::weekday(d)) {
        (false, _) => monday,
        (true, 7) => d,
        (true, _) => day::plus(monday, -1),
    }
}

/// The first and the last day drawn: whole weeks.
pub fn range(d: NaiveDate, month: bool, sunday: bool) -> (NaiveDate, NaiveDate) {
    let (first, last) = if month {
        let first = day::plus(d, 1 - i64::from(d.day()));
        let next = day::in_month(day::month_index(d) + 1, 1).unwrap_or(d);
        (first, day::plus(next, -1))
    } else {
        (d, d)
    };
    (week_of(first, sunday), day::plus(week_of(last, sunday), 6))
}

/// Keys of everything on each day, in the order of a cell.
pub fn days(items: &[Item], from: NaiveDate, to: NaiveDate) -> Vec<Value> {
    let n = day::days(from, to) + 1;
    let mut on: Vec<Vec<&Item>> = vec![vec![]; n.max(0) as usize];
    for i in items {
        for d in day::days(from, i.start).max(0)..=day::days(from, i.last()).min(n - 1) {
            on[d as usize].push(i);
        }
    }
    let cell = |(n, mut of): (usize, Vec<&Item>)| {
        let d = day::plus(from, n as i64);
        of.sort_by(|a, b| a.order(b, d));
        json!({ "date": day::write(d), "keys": of.iter().map(|i| &i.key).collect::<Vec<_>>() })
    };
    on.into_iter().enumerate().map(cell).collect()
}

/// Bars of the week that begins on `first`, each in the first lane that is free over all its days.
fn bars<'a>(items: impl Iterator<Item = &'a Item>, first: NaiveDate) -> Vec<Value> {
    let ends = |i: &Item| if i.long() { i.last() } else { i.start };
    let mut of: Vec<&Item> = items.filter(|i| ends(i) >= first && i.start <= day::plus(first, 6)).collect();
    of.sort_by(|a, b| (!a.long(), a.start).cmp(&(!b.long(), b.start)).then_with(|| a.order(b, a.start)));
    let mut lanes: Vec<u8> = vec![];
    let bar = |i: &Item| {
        let (from, to) = (day::days(first, i.start), day::days(first, ends(i)));
        let (a, b) = (from.max(0), to.min(6));
        let days = (a..=b).fold(0u8, |m, d| m | 1 << d);
        let lane = lanes.iter().position(|taken| taken & days == 0).unwrap_or_else(|| {
            lanes.push(0);
            lanes.len() - 1
        });
        lanes[lane] |= days;
        json!({ "key": i.key, "col": a, "span": b - a + 1, "lane": lane, "before": from < 0, "after": to > 6 })
    };
    of.into_iter().map(bar).collect()
}

pub fn weeks(items: &[Item], from: NaiveDate, to: NaiveDate) -> Vec<Value> {
    (0..=day::days(from, to) / 7).map(|n| json!({ "bars": bars(items.iter(), day::plus(from, n * 7)) })).collect()
}

struct Block<'a> {
    item: &'a Item,
    top: i64,
    bottom: i64,
    slot: usize,
}

/// The timed items of one day. Those that overlap in a row share the width evenly.
fn blocks(items: &[Item], first: NaiveDate, col: i64) -> Vec<Value> {
    let d = day::plus(first, col);
    let part = |i: &'_ Item| i.span(d).map(|(a, b)| (a.max(0), b.min(DAY))).filter(|(a, b)| a < b);
    let mut of: Vec<Block> = items.iter().filter_map(|item| part(item).map(|(top, bottom)| Block { item, top, bottom, slot: 0 })).collect();
    of.sort_by(|a, b| (a.top, -a.bottom, &a.item.title, &a.item.key).cmp(&(b.top, -b.bottom, &b.item.title, &b.item.key)));
    let mut out = vec![];
    let mut slots: Vec<i64> = vec![];
    let mut group: Vec<Block> = vec![];
    let mut close = |group: &mut Vec<Block>, slots: usize| {
        out.extend(group.drain(..).map(|b| json!({ "key": b.item.key, "col": col, "top": b.top, "bottom": b.bottom, "slot": b.slot, "slots": slots })));
    };
    for mut b in of {
        if slots.iter().all(|end| *end <= b.top) {
            close(&mut group, slots.len());
            slots.clear();
        }
        b.slot = slots.iter().position(|end| *end <= b.top).unwrap_or(slots.len());
        if b.slot == slots.len() {
            slots.push(0);
        }
        slots[b.slot] = b.bottom;
        group.push(b);
    }
    close(&mut group, slots.len());
    out
}

pub fn week(items: &[Item], first: NaiveDate) -> Value {
    let blocks: Vec<Value> = (0..7).flat_map(|col| blocks(items, first, col)).collect();
    json!({ "bars": bars(items.iter().filter(|i| i.time.is_none()), first), "blocks": blocks })
}
