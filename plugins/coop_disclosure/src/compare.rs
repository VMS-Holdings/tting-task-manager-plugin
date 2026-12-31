//! Holds the sources of each item against each other and settles which value is used.
use crate::items::{Item, RESULT};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub value: i64,
    /// The unit it was written in, in won. Two values are the same when they differ by less than the larger unit.
    pub unit: i64,
    pub doc: String,
    pub spot: String,
    pub around: String,
    pub by: String,
    pub ver: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Decision {
    pub side: String,
    pub value: Option<i64>,
    pub reason: String,
    pub stamp: String,
    pub day: String,
    pub live: bool,
}

#[derive(Clone, Debug)]
pub struct Side {
    pub side: &'static str,
    pub value: i64,
    pub unit: i64,
    /// None: nothing is printed there, the value is the sum of its parts.
    pub cell: Option<Cell>,
}

#[derive(Clone, Debug)]
pub struct Eval {
    pub item: Item,
    pub status: &'static str,
    pub sides: Vec<Side>,
    pub used: Option<i64>,
    pub unit: i64,
    pub kind: Option<&'static str>,
    pub diff: Option<i64>,
    pub hints: Vec<(&'static str, String, Option<&'static str>)>,
    pub waits: Vec<String>,
    pub stamp: String,
    pub decision: Option<Decision>,
    pub past: Vec<Decision>,
}

impl Eval {
    pub fn side(&self, side: &str) -> Option<&Side> {
        self.sides.iter().find(|s| s.side == side)
    }
    pub fn undecided(&self) -> bool {
        matches!(self.status, "diff" | "stale")
    }
}

/// A sum printed in a source that is not the sum of what is printed beside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Inner {
    pub side: &'static str,
    pub item: String,
    pub printed: i64,
    pub sum: i64,
}

pub fn same(a: (i64, i64), b: (i64, i64)) -> bool {
    a.0 == b.0 || (a.0 - b.0).abs() < a.1.max(b.1)
}

/// The rounding of each part adds up in their sum.
fn sum_unit(units: impl Iterator<Item = i64>) -> i64 {
    units.filter(|u| *u > 1).sum::<i64>().max(1)
}

pub type Cells = BTreeMap<String, BTreeMap<String, Cell>>;

pub struct Input<'a> {
    pub items: &'a [Item],
    pub cells: &'a Cells,
    /// Oldest first.
    pub decisions: &'a BTreeMap<String, Vec<Decision>>,
}

pub fn run(input: &Input) -> (BTreeMap<String, Eval>, Vec<Inner>) {
    let (mut done, mut inner) = (BTreeMap::new(), vec![]);
    for it in input.items {
        one(input, it, &mut done, &mut inner);
    }
    hints(&mut done);
    (done, inner)
}

fn one(input: &Input, it: &Item, done: &mut BTreeMap<String, Eval>, inner: &mut Vec<Inner>) {
    if done.contains_key(&it.key) {
        return;
    }
    for (part, _) in it.parts {
        if let Some(p) = input.items.iter().find(|i| i.key == *part) {
            one(input, p, done, inner);
        }
    }
    let parts: Vec<(&Eval, i64)> = it.parts.iter().filter_map(|(k, sign)| Some((done.get(*k)?, *sign))).collect();
    let none = BTreeMap::new();
    let cells = input.cells.get(&it.key).unwrap_or(&none);
    let mut sides = vec![];
    let mut sums_hold = true;
    for side in it.sides {
        let of: Option<Vec<(&Side, i64)>> = parts.iter().map(|(p, sign)| Some((p.side(side)?, *sign))).collect();
        let sum = of.filter(|s| !s.is_empty()).map(|s| (s.iter().map(|(p, sign)| p.value * sign).sum::<i64>(), sum_unit(s.iter().map(|(p, _)| p.unit))));
        match (cells.get(*side), sum) {
            (Some(c), sum) => {
                if let Some(sum) = sum && !same((c.value, c.unit), sum) {
                    sums_hold = false;
                    inner.push(Inner { side, item: it.key.clone(), printed: c.value, sum: sum.0 });
                }
                sums_hold &= sum.is_some();
                sides.push(Side { side, value: c.value, unit: c.unit, cell: Some(c.clone()) });
            }
            (None, Some((value, unit))) => sides.push(Side { side, value, unit, cell: None }),
            (None, None) => {}
        }
    }
    let calculated = (!parts.is_empty()).then(|| parts.iter().map(|(p, sign)| Some(p.used? * sign)).sum::<Option<i64>>()).flatten();
    let mut waits: Vec<String> = vec![];
    for (p, _) in &parts {
        let more = if p.undecided() { vec![p.item.key.clone()] } else { p.waits.clone() };
        for w in more {
            if !waits.contains(&w) {
                waits.push(w);
            }
        }
    }
    let parts_unit = sum_unit(parts.iter().map(|(p, _)| p.unit));
    let e = settle(it, sides, calculated.map(|v| (v, parts_unit)), waits, sums_hold, input.decisions.get(&it.key).map_or(&[][..], Vec::as_slice));
    done.insert(it.key.clone(), e);
}

/// `calculated`: the sum of the values in use, when each part has one.
pub fn settle(it: &Item, sides: Vec<Side>, calculated: Option<(i64, i64)>, waits: Vec<String>, sums_hold: bool, decisions: &[Decision]) -> Eval {
    let stamp = sides.iter().map(|s| format!("{}:{}:{}", s.side, s.value, s.unit)).collect::<Vec<_>>().join("|");
    let live = decisions.iter().rev().find(|d| d.live).cloned();
    let holds = live.as_ref().is_some_and(|d| d.stamp == stamp);
    // The first two that differ. Three rounded values can agree one by one with the middle one and not with each other.
    let off = sides.iter().enumerate().flat_map(|(i, a)| sides[i + 1..].iter().map(move |b| (a, b))).find(|(a, b)| !same((a.value, a.unit), (b.value, b.unit)));
    let finest = sides.iter().min_by_key(|s| s.unit).map(|s| (s.value, s.unit));
    let agreed = off.is_none().then_some(finest).flatten();
    let plain = if sides.len() == 1 { "single" } else { "same" };
    // Only what is printed can be wrong: a sum of parts follows from them. With one source `inner` says it.
    let astray = calculated.filter(|_| sides.len() > 1 && !sums_hold).and_then(|c| Some((sides.iter().find(|s| s.cell.is_some() && !same((s.value, s.unit), c))?.value, c.0)));
    let (mut status, used) = match (calculated.filter(|_| astray.is_none()), off) {
        (Some(c), _) => (if agreed.is_some_and(|a| sides.len() == 1 || same(a, c)) { plain } else { "derived" }, Some(c)),
        (None, None) if astray.is_none() => (if sides.is_empty() { "empty" } else { plain }, agreed),
        (None, Some(_)) if it.check => {
            let result = sides.iter().find(|s| s.side == RESULT).map(|s| (s.value, s.unit));
            (if holds { "checked" } else { "check" }, result)
        }
        (None, Some(_)) if !waits.is_empty() && sums_hold => ("derived", None),
        _ => match &live {
            Some(d) if holds => {
                let unit = sides.iter().find(|s| s.side == d.side).map_or(1, |s| s.unit);
                ("decided", d.value.map(|v| (v, unit)))
            }
            Some(_) => ("stale", None),
            None => ("diff", None),
        },
    };
    if status == "decided" && used.is_none() {
        status = "stale";
    }
    let apart = off.map(|(a, b)| (a.value, b.value)).or(astray);
    let kind = apart.filter(|_| status != "derived").map(|(a, b)| {
        let (x, y) = (a.unsigned_abs(), b.unsigned_abs());
        let times = |n: u64| x != 0 && y != 0 && (x.checked_mul(n) == Some(y) || y.checked_mul(n) == Some(x));
        if times(1000) || times(1_000_000) {
            "unit"
        } else if a == -b {
            "sign"
        } else if it.money {
            "amount"
        } else {
            "count"
        }
    });
    let decision = live.filter(|_| status == "decided");
    let past = decisions.iter().filter(|d| d.side != "ack" && !(decision.is_some() && d.live)).cloned().collect();
    Eval {
        item: it.clone(),
        status,
        used: used.map(|u| u.0),
        unit: used.map_or(1, |u| u.1),
        kind,
        diff: apart.map(|(a, b)| b - a),
        hints: vec![],
        waits: if status == "derived" && used.is_none() { waits } else { vec![] },
        stamp,
        decision,
        past,
        sides,
    }
}

/// Where the amount of a difference is seen again: up to three places.
fn hints(all: &mut BTreeMap<String, Eval>) {
    let mut found = vec![];
    for (key, e) in all.iter().filter(|(_, e)| e.undecided()) {
        let Some(d) = e.diff.map(i64::abs).filter(|d| *d != 0) else { continue };
        let others = || all.iter().filter(|(k, o)| *k != key && o.item.money == e.item.money && !o.item.key.starts_with("staff_"));
        let differs = others().filter(|(_, o)| o.undecided() && o.diff.map(i64::abs) == Some(d)).map(|(k, _)| ("same_diff", k.clone(), None));
        let stands = others().filter_map(|(k, o)| Some(("same_value", k.clone(), Some(o.sides.iter().find(|s| s.value == d)?.side))));
        found.push((key.clone(), differs.chain(stands).take(3).collect::<Vec<_>>()));
    }
    for (key, h) in found {
        if let Some(e) = all.get_mut(&key) {
            e.hints = h;
        }
    }
}
