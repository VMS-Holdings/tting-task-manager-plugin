//! What is different from the month before, and why. The code tells the reasons from the numbers.
use crate::calc::{Cell, Line, Sheet};
use crate::item::Kind;
use crate::say::{Say, wire};
use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub item: i64,
    pub was: i64,
    pub now: i64,
    pub value_was: Option<i64>,
    pub value_now: Option<i64>,
    pub why: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Moved {
    pub staff: i64,
    pub name: String,
    /// `new`, `gone`, `changed` or `same`.
    pub kind: &'static str,
    pub was: i64,
    pub now: i64,
    /// Days paid and days of the month, this month and last month. None: the whole month.
    pub days: [Option<(i64, i64)>; 2],
    pub changes: Vec<Change>,
    /// Each reason once. `follow` stands only alone.
    pub why: Vec<&'static str>,
}

/// In which of the two months it is so. Without it, last month's case reads as this month's.
fn when(now: bool, was: bool, codes: [&'static str; 3]) -> &'static str {
    codes[if now && was { 2 } else { usize::from(was) }]
}

fn reason(sheet: &Sheet, prev: &Sheet, x: &Line, w: &Line, item: i64, now: Option<&Cell>, was: Option<&Cell>) -> &'static str {
    if now.and_then(|c| c.set.as_ref()) != was.and_then(|c| c.set.as_ref()) {
        let by_hand = |c: Option<&Cell>| c.is_some_and(|c| c.set.is_some());
        return when(by_hand(now), by_hand(was), ["set_this_month", "set_last_month", "set_both_months"]);
    }
    let Some(i) = sheet.item(item).or_else(|| prev.item(item)) else { return "terms" };
    match i.kind {
        Kind::Hours | Kind::Days if now.and_then(|c| c.value) != was.and_then(|c| c.value) => "hours",
        Kind::Once => {
            let there = |c: Option<&Cell>| c.is_some_and(|c| c.amount != 0);
            when(there(now), there(was), ["once_this_month", "once_last_month", "once_both_months"])
        }
        Kind::Law => {
            let rate = |s: &Sheet| match i.code.as_str() {
                "pension" => (s.rate.pension, s.rate.low, s.rate.high),
                "health" => (s.rate.health, 0, 0),
                "care" => (s.rate.care, 0, 0),
                "employ" => (s.rate.employ, 0, 0),
                _ => (0, 0, 0),
            };
            let terms = |l: &Line| {
                let t = l.terms.clone().unwrap_or_default();
                match i.code.as_str() {
                    "pension" => (t.pension, t.pension_base, 0, 0, 0),
                    "health" | "care" => (t.health, t.health_base, 0, 0, 0),
                    "employ" => (t.employ, None, 0, 0, 0),
                    "tax" => (true, None, t.family, t.kids, t.tax),
                    _ => (true, None, 0, 0, 0),
                }
            };
            if w.late && !x.late && ["pension", "health", "care"].contains(&i.code.as_str()) {
                "insurance_started"
            } else if terms(x) != terms(w) {
                "terms"
            } else if rate(sheet) != rate(prev) {
                "rates"
            } else {
                "follow"
            }
        }
        _ if x.part != w.part || (x.part && x.days != w.days) => when(x.part, w.part, ["part_this_month", "part_last_month", "part_both_months"]),
        _ => "terms",
    }
}

fn days(l: &Line) -> Option<(i64, i64)> {
    l.part.then_some(l.days)
}

fn one(sheet: &Sheet, prev: &Sheet, x: &Line, w: &Line) -> Moved {
    let mut ids: Vec<i64> = x.cells.iter().chain(&w.cells).map(|c| c.item).collect();
    ids.dedup();
    let mut changes: Vec<Change> = vec![];
    for item in ids {
        let (now, was) = (x.cell(item), w.cell(item));
        let of = |c: Option<&Cell>| c.map_or(0, |c| c.amount);
        if of(now) != of(was) && !changes.iter().any(|c| c.item == item) {
            changes.push(Change { item, was: of(was), now: of(now), value_was: was.and_then(|c| c.value), value_now: now.and_then(|c| c.value), why: reason(sheet, prev, x, w, item, now, was) });
        }
    }
    let mut why: Vec<&'static str> = vec![];
    for c in &changes {
        if !why.contains(&c.why) {
            why.push(c.why);
        }
    }
    if why.len() > 1 {
        why.retain(|w| *w != "follow");
    }
    Moved { staff: x.staff.id, name: x.staff.name.clone(), kind: if changes.is_empty() { "same" } else { "changed" }, was: w.net, now: x.net, days: [days(x), days(w)], changes, why }
}

/// Everyone in either month, the largest difference first.
pub fn list(sheet: &Sheet, prev: &Sheet) -> Vec<Moved> {
    let alone = |l: &Line, kind| Moved { staff: l.staff.id, name: l.staff.name.clone(), kind, was: if kind == "gone" { l.net } else { 0 }, now: if kind == "new" { l.net } else { 0 }, days: if kind == "gone" { [None, days(l)] } else { [days(l), None] }, changes: vec![], why: vec![] };
    let mut all: Vec<Moved> = sheet.lines.iter().map(|x| prev.line(x.staff.id).map_or_else(|| alone(x, "new"), |w| one(sheet, prev, x, w))).collect();
    all.extend(prev.lines.iter().filter(|w| sheet.line(w.staff.id).is_none()).map(|w| alone(w, "gone")));
    all.sort_by_key(|m| -(m.now - m.was).abs());
    all
}

pub fn json(sheet: &Sheet, prev: &Sheet, say: &Say) -> Value {
    let name = |id: i64| sheet.item(id).or_else(|| prev.item(id)).map(|i| (i.shown(say), i.kind)).unwrap_or((String::new(), Kind::Month));
    let lines: Vec<Value> = list(sheet, prev)
        .iter()
        .map(|m| {
            let changes: Vec<Value> = m
                .changes
                .iter()
                .map(|c| {
                    let (shown, kind) = name(c.item);
                    // Hours and days; money of this month only is the amount itself.
                    let value = |v: Option<i64>| v.filter(|_| matches!(kind, Kind::Hours | Kind::Days)).map(wire);
                    json!({ "item": c.item, "name": shown, "was": c.was, "now": c.now, "diff": c.now - c.was, "kind": kind.name(), "value_was": value(c.value_was), "value_now": value(c.value_now), "why": c.why })
                })
                .collect();
            json!({ "staff": m.staff, "name": m.name, "kind": m.kind, "was": m.was, "now": m.now, "diff": m.now - m.was, "changes": changes, "why": m.why })
        })
        .collect();
    json!({ "month": sheet.month, "prev": prev.month, "now": sheet.totals(), "was": prev.totals(), "lines": lines })
}
