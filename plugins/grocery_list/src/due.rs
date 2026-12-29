//! When a thing runs out, from the days it was bought on.
use crate::day::{self, HOUR};
use crate::db;
use crate::goods::order;
use crate::rpc::{Out, Rpc, user};
use crate::store::{Change, Ctx};
use chrono::{Months, NaiveDate};
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Within this long of being bought, taking it back means it was pressed by mistake.
pub const HALF_DAY: i64 = 12 * HOUR;
const DAYS: usize = 10;
const GAPS: usize = 5;

/// `x / of` to the nearest whole number, a half up.
fn nearest(x: i64, of: i64) -> i64 {
    (2 * x + of) / (2 * of)
}

/// The different days of purchases `(day, moment)`, oldest first. A trip over midnight is one day, the first.
pub fn days(buys: &[(NaiveDate, i64)], today: NaiveDate) -> Vec<NaiveDate> {
    let mut span: BTreeMap<NaiveDate, (i64, i64)> = BTreeMap::new();
    for (on, at) in buys.iter().filter(|b| b.0 <= today) {
        let s = span.entry(*on).or_insert((*at, *at));
        *s = (s.0.min(*at), s.1.max(*at));
    }
    let mut out: Vec<(NaiveDate, i64)> = vec![];
    for (on, (first, last)) in span {
        if !out.last().is_some_and(|(_, end)| (0..=HALF_DAY).contains(&(first - end))) {
            out.push((on, last));
        }
    }
    out.into_iter().map(|d| d.0).collect()
}

/// The middle of the last gaps between days within a year. None before the third day.
pub fn gap(days: &[NaiveDate], today: NaiveDate) -> Option<i64> {
    let year = today.checked_sub_months(Months::new(12)).unwrap_or(today);
    let near: Vec<NaiveDate> = days.iter().copied().filter(|d| *d >= year).collect();
    let near = &near[near.len().saturating_sub(DAYS)..];
    if near.len() < 3 {
        return None;
    }
    let gaps: Vec<i64> = near.windows(2).map(|w| (w[1] - w[0]).num_days()).collect();
    let mut last = gaps[gaps.len().saturating_sub(GAPS)..].to_vec();
    last.sort_unstable();
    let mid = last.len() / 2;
    Some(if last.len() % 2 == 1 { last[mid] } else { nearest(last[mid - 1] + last[mid], 2) })
}

/// `out` or `soon` with `left` days to go, or None when it is not time yet or the thing is no longer bought.
pub fn when(gap: i64, left: i64) -> Option<&'static str> {
    let soon = (gap - 1).min(nearest(gap, 5).max(2));
    if left <= 0 { (-left <= (2 * gap).max(7)).then_some("out") } else { (left <= soon).then_some("soon") }
}

pub fn rest(gap: i64) -> i64 {
    nearest(gap, 4).max(1)
}

pub struct Bought {
    pub name: String,
    pub qty: String,
    pub days: Vec<NaiveDate>,
    pub gap: Option<i64>,
}

/// Purchases of one thing or of all, hidden ones too.
pub fn history(x: &Ctx, only: Option<&str>) -> Out<HashMap<String, Bought>> {
    type Line = (String, String, String, String, i64);
    let lines: Vec<Line> = db::all(
        x.c,
        "SELECT key, name, qty, bought_on, bought_at FROM items WHERE state = 'bought' AND (?1 IS NULL OR key = ?1) AND bought_on <= ?2 ORDER BY bought_at, id",
        (only, day::write(x.now.today)),
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )?;
    type Buys = (String, String, Vec<(NaiveDate, i64)>);
    let mut by: HashMap<String, Buys> = HashMap::new();
    for (key, name, qty, on, at) in lines {
        let Some(on) = day::read(&on) else { continue };
        let b = by.entry(key).or_default();
        (b.0, b.1) = (name, qty);
        b.2.push((on, at));
    }
    let done = by.into_iter().map(|(key, (name, qty, buys))| {
        let days = days(&buys, x.now.today);
        let gap = gap(&days, x.now.today);
        (key, Bought { name, qty, days, gap })
    });
    Ok(done.collect())
}

/// What to buy again, the most overdue first, and whether anything has a gap at all.
pub fn list(x: &Ctx) -> Out<(Vec<Value>, bool)> {
    let history = history(x, None)?;
    let any = history.values().any(|b| b.gap.is_some());
    let listed: HashSet<String> = x.listed()?.into_iter().map(|i| i.key).collect();
    let things: HashMap<String, _> = x.things()?.into_iter().map(|t| (t.key.clone(), t)).collect();
    let today = day::write(x.now.today);
    let mut rows = vec![];
    for (key, b) in history {
        let (Some(gap), Some(last)) = (b.gap, b.days.last().copied()) else { continue };
        let known = things.get(&key);
        if listed.contains(&key) || known.is_some_and(|t| t.never || t.rest_until.as_ref().is_some_and(|r| *r > today)) {
            continue;
        }
        let next = day::plus(last, gap);
        let left = (next - x.now.today).num_days();
        let Some(state) = when(gap, left) else { continue };
        let name = known.map_or(b.name, |t| t.name.clone());
        // Overdue by a share of the gap, in thousands; what is left for the rest.
        let rank = if left <= 0 { (0, Reverse(-left * 1_000_000 / gap), 0) } else { (1, Reverse(0), left) };
        let row = json!({ "key": key, "name": name, "qty": b.qty, "state": state, "gap": gap, "left": left, "next": day::write(next), "last": day::write(last) });
        rows.push((rank, order(&x.e.lang, &name), row));
    }
    rows.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    Ok((rows.into_iter().map(|r| r.2).collect(), any))
}

/// The name of a thing somebody has had on the list.
pub fn name(x: &Ctx, key: &str) -> Out<String> {
    if let Some(t) = x.thing(key)? {
        return Ok(t.name);
    }
    let seen = x.bought_of(key)?.into_iter().chain(x.listed_of(key)?).next();
    seen.map(|i| i.name).ok_or_else(|| user("error.gone"))
}

/// `later`: still some left. `never`: stop suggesting it. `on`: suggest it again.
pub fn refill(ch: &mut Change, key: &str, how: &str) -> Rpc {
    let name = name(ch.x, key)?;
    let gap = history(ch.x, Some(key))?.remove(key).and_then(|b| b.gap).unwrap_or(1);
    let until = day::write(day::plus(ch.x.now.today, rest(gap)));
    ch.thing(key, Some(&name), |t| {
        t.sample = false;
        match how {
            "later" => t.rest_until = Some(until),
            "never" => t.never = true,
            _ => (t.never, t.rest_until) = (false, None),
        }
    })?;
    Ok(json!({ "name": name, "undo": null }))
}
