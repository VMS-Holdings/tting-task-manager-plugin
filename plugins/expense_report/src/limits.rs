//! How much of each expense counts, what is paid back, which rules it breaks and what looks odd. Nothing here reads or writes storage.
use crate::model::{Data, Expense, own_money};
use crate::{dates, money, words};
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Violation {
    pub kind: String,
    pub category: Option<i64>,
    pub limit: Option<i64>,
    pub from: String,
    pub to: String,
    pub others: Vec<i64>,
    pub person: Option<i64>,
}

impl Violation {
    fn new(kind: &str) -> Self {
        Violation { kind: kind.into(), ..Violation::default() }
    }

    pub fn json(&self) -> Value {
        json!({ "kind": self.kind, "category": self.category, "limit": self.limit, "from": self.from, "to": self.to, "others": self.others, "person": self.person })
    }

    fn read(v: &Value) -> Self {
        let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        Violation { kind: text("kind"), category: v["category"].as_i64(), limit: v["limit"].as_i64(), from: text("from"), to: text("to"), others: numbers(&v["others"]), person: v["person"].as_i64() }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Odd {
    pub kind: String,
    pub others: Vec<i64>,
    pub limit: Option<i64>,
}

impl Odd {
    pub fn json(&self) -> Value {
        json!({ "kind": self.kind, "others": self.others, "limit": self.limit })
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Calc {
    /// Of each attendee, in the currency of the books.
    pub shares: Vec<i64>,
    pub counted: Vec<i64>,
    /// Of each attendee, how much went past the limit.
    pub over: Vec<i64>,
    pub limit: Option<(String, i64)>,
    pub refund: i64,
    pub refund_max: i64,
    pub violations: Vec<Violation>,
    pub odd: Vec<Odd>,
}

fn numbers(v: &Value) -> Vec<i64> {
    v.as_array().into_iter().flatten().filter_map(Value::as_i64).collect()
}

impl Calc {
    pub fn json(&self) -> Value {
        json!({ "shares": self.shares, "counted": self.counted, "over": self.over, "limit": self.limit.as_ref().map(|(k, a)| json!({ "kind": k, "amount": a })),
            "refund": self.refund, "refund_max": self.refund_max, "violations": self.violations.iter().map(Violation::json).collect::<Vec<_>>(),
            "odd": self.odd.iter().map(Odd::json).collect::<Vec<_>>() })
    }

    /// What was fixed when the report was approved.
    pub fn read(v: &Value) -> Self {
        Calc {
            shares: numbers(&v["shares"]),
            counted: numbers(&v["counted"]),
            over: numbers(&v["over"]),
            limit: v["limit"]["kind"].as_str().map(|k| (k.into(), v["limit"]["amount"].as_i64().unwrap_or(0))),
            refund: v["refund"].as_i64().unwrap_or(0),
            refund_max: v["refund_max"].as_i64().unwrap_or(0),
            violations: v["violations"].as_array().into_iter().flatten().map(Violation::read).collect(),
            odd: v["odd"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|o| Odd { kind: o["kind"].as_str().unwrap_or_default().into(), others: numbers(&o["others"]), limit: o["limit"].as_i64() })
                .collect(),
        }
    }
}

pub fn base_shares(d: &Data, e: &Expense) -> Vec<i64> {
    if e.currency == d.base {
        e.attendees.iter().map(|a| a.1).collect()
    } else if e.share_mode == "manual" {
        money::alike_parts(e.base, &e.attendees.iter().map(|a| a.1).collect::<Vec<_>>())
    } else {
        money::split(e.base, e.attendees.len())
    }
}

/// The order in which expenses take from what is left of a limit: approved ones took theirs already, then the company's own cards,
/// then what was handed in first, then the rest, each by day, time and age.
fn turn<'a>(d: &Data, e: &'a Expense) -> (u8, i64, &'a str, &'a str, i64) {
    let time = if e.time.is_empty() { "99" } else { &e.time };
    let (group, at) = match d.state(e) {
        "approved" => (0, 0),
        _ if e.method == "corp" => (1, 0),
        "review" => (2, e.report.and_then(|r| d.report(r)?.submitted_at).unwrap_or(i64::MAX)),
        _ => (3, 0),
    };
    (group, at, &e.date, time, e.id)
}

pub fn compute(d: &Data) -> HashMap<i64, Calc> {
    let mut live: Vec<&Expense> = d.expenses.iter().filter(|e| e.trashed_at.is_none()).collect();
    live.sort_by_cached_key(|e| turn(d, e));
    let mut used: HashMap<(i64, i64, &str), i64> = HashMap::new();
    let mut out: HashMap<i64, Calc> = HashMap::with_capacity(live.len());
    for e in &live {
        let approved = d.state(e) == "approved" && !e.frozen.is_null();
        let limit = d.limit_of(e);
        let mut calc = if approved { Calc::read(&e.frozen) } else { Calc { shares: base_shares(d, e), ..Calc::default() } };
        let category = limit.as_ref().map(|l| l.category).or(e.category);
        let mut offender = None;
        if !approved {
            for (i, (person, _)) in e.attendees.iter().enumerate() {
                let share = calc.shares.get(i).copied().unwrap_or(0);
                let left = limit.as_ref().map_or(i64::MAX, |l| match l.kind.as_str() {
                    "each" => l.amount,
                    kind => {
                        let period = if kind == "day" { e.date.as_str() } else { e.month() };
                        (l.amount - used.get(&(*person, l.category, period)).copied().unwrap_or(0)).max(0)
                    }
                });
                let past = (share - left).max(0);
                calc.over.push(past);
                calc.counted.push(if e.method == "corp" { share } else { share - past });
                if past > 0 && offender.is_none() {
                    offender = Some(*person);
                }
            }
            calc.refund_max = calc.counted.iter().sum();
            calc.refund = if e.refund { e.refund_manual.unwrap_or(calc.refund_max).clamp(0, calc.refund_max) } else { 0 };
            if let (Some(person), Some(l)) = (offender, &limit) {
                calc.violations.push(Violation { category: Some(l.category), limit: Some(l.amount), person: Some(person), ..Violation::new(&l.kind) });
            }
            calc.limit = limit.map(|l| (l.kind, l.amount));
        }
        if let Some(category) = category {
            for (i, (person, _)) in e.attendees.iter().enumerate() {
                let n = calc.counted.get(i).copied().unwrap_or(0);
                *used.entry((*person, category, e.date.as_str())).or_default() += n;
                *used.entry((*person, category, e.month())).or_default() += n;
            }
        }
        out.insert(e.id, calc);
    }
    let pairs = duplicates(d, &live);
    let split = split_payments(d, &live, &out);
    let guests = guest_years(d, &live, &out);
    for e in &live {
        if d.state(e) == "approved" && !e.frozen.is_null() {
            continue;
        }
        let Some(calc) = out.get_mut(&e.id) else { continue };
        let mut all: Vec<Violation> = pairs.get(&e.id).map(|others| Violation { others: others.clone(), ..Violation::new("duplicate") }).into_iter().collect();
        all.append(&mut calc.violations);
        all.extend(single_rules(d, e));
        if let Some(limit) = d.policy_amount("guest_year") {
            let year = e.date.get(..4).unwrap_or_default();
            let guest = e.attendees.iter().find(|(p, _)| guests.get(&(*p, year)).is_some_and(|sum| *sum > limit));
            all.extend(guest.map(|(p, _)| Violation { limit: Some(limit), person: Some(*p), ..Violation::new("guest_year") }));
        }
        calc.violations = all;
        calc.odd = split.get(&e.id).cloned().into_iter().chain(single_odds(d, e)).collect();
    }
    out
}

/// The start and end of the hours are inside them. Hours that end before they start go past midnight.
pub fn in_hours(time: &str, from: &str, to: &str) -> bool {
    if from <= to { from <= time && time <= to } else { time >= from || time <= to }
}

/// A picture, or the electronic slip a card payment with an approval number has.
fn has_proof(e: &Expense) -> bool {
    !e.receipts.is_empty() || (e.card_line.is_some() && !e.approval_no.is_empty())
}

fn single_rules(d: &Data, e: &Expense) -> Vec<Violation> {
    let mut out = vec![];
    let c = e.category.and_then(|id| d.category(id));
    if let Some(c) = c.filter(|c| !c.from.is_empty() && !c.to.is_empty() && !e.time.is_empty() && !in_hours(&e.time, &c.from, &c.to)) {
        out.push(Violation { category: Some(c.id), from: c.from.clone(), to: c.to.clone(), ..Violation::new("hours") });
    }
    if let Some(limit) = d.policy_amount("max").filter(|m| e.base > *m) {
        out.push(Violation { limit: Some(limit), ..Violation::new("max") });
    }
    let own = c.map_or("common", |c| c.receipt.as_str());
    let real = d.is_policy("real_receipt");
    let least = d.policy_amount("receipt_min").or(real.then_some(0)).filter(|min| own == "common" && e.base >= *min);
    if own == "need" || least.is_some() {
        if real && e.receipts.is_empty() {
            out.push(Violation { limit: least, ..Violation::new("real_receipt") });
        } else if !real && !has_proof(e) {
            out.push(Violation { limit: least, category: (own == "need").then_some(e.category).flatten(), ..Violation::new("receipt") });
        }
    }
    if let Some(c) = c.filter(|c| c.need_others && e.attendees.iter().all(|(p, _)| *p == e.person)) {
        out.push(Violation { category: Some(c.id), ..Violation::new("alone") });
    }
    if let Some(c) = c.filter(|c| c.need_memo && e.memo.trim().is_empty()) {
        out.push(Violation { category: Some(c.id), ..Violation::new("memo") });
    }
    out
}

pub fn is_holiday(d: &Data, date: &str) -> bool {
    d.holidays.contains(date) || dates::parse(date).is_some_and(|n| dates::weekday(n) >= 5)
}

fn single_odds(d: &Data, e: &Expense) -> Vec<Odd> {
    let odd = |kind: &str| Odd { kind: kind.into(), ..Odd::default() };
    let mut out = vec![];
    if words::off_work(&e.shop, &e.kind) {
        out.push(odd("trade"));
    }
    if is_holiday(d, &e.date) {
        out.push(odd("holiday"));
    }
    let allowed = e.category.and_then(|id| d.category(id)).is_some_and(|c| !c.from.is_empty() && !c.to.is_empty() && in_hours(&e.time, &c.from, &c.to));
    if !e.time.is_empty() && (e.time.as_str() >= "22:00" || e.time.as_str() < "06:00") && !allowed {
        out.push(odd("night"));
    }
    out
}

/// What an expense was when a person said it is not the same as another.
pub fn pair_print(a: &Expense, b: &Expense) -> String {
    let one = |e: &Expense| format!("{}|{}|{}|{}", e.currency, e.amount, e.date, e.shop);
    format!("{}\n{}", one(a), one(b))
}

pub fn is_duplicate(d: &Data, a: &Expense, b: &Expense) -> bool {
    let (a, b) = if a.id < b.id { (a, b) } else { (b, a) };
    a.id != b.id
        && (a.amount, &a.currency, &a.date) == (b.amount, &b.currency, &b.date)
        && !(!a.approval_no.is_empty() && !b.approval_no.is_empty() && a.approval_no != b.approval_no)
        && !(!a.split_of.is_empty() && a.split_of == b.split_of)
        && words::alike(&a.shop, &b.shop)
        && d.not_same.get(&(a.id, b.id)) != Some(&pair_print(a, b))
}

fn duplicates(d: &Data, live: &[&Expense]) -> HashMap<i64, Vec<i64>> {
    let mut same: HashMap<(i64, &str, &str), Vec<&Expense>> = HashMap::new();
    for e in live {
        same.entry((e.amount, &e.currency, &e.date)).or_default().push(e);
    }
    let mut out: HashMap<i64, Vec<i64>> = HashMap::new();
    for group in same.values().filter(|g| g.len() > 1) {
        for (i, a) in group.iter().enumerate() {
            for b in &group[i + 1..] {
                if is_duplicate(d, a, b) {
                    out.entry(a.id).or_default().push(b.id);
                    out.entry(b.id).or_default().push(a.id);
                }
            }
        }
    }
    out
}

fn guest_years<'a>(d: &Data, live: &[&'a Expense], calcs: &HashMap<i64, Calc>) -> HashMap<(i64, &'a str), i64> {
    let mut sums = HashMap::new();
    if d.policy_amount("guest_year").is_none() {
        return sums;
    }
    for e in live {
        for (i, (person, _)) in e.attendees.iter().enumerate() {
            if d.person(*person).is_some_and(|p| !p.inside) {
                *sums.entry((*person, e.date.get(..4).unwrap_or_default())).or_default() += calcs[&e.id].shares.get(i).copied().unwrap_or(0);
            }
        }
    }
    sums
}

fn root(up: &mut [usize], mut i: usize) -> usize {
    while up[i] != i {
        up[i] = up[up[i]];
        i = up[i];
    }
    i
}

/// The day, the minute since the start of days when there is a time, and the expense.
type Payment<'a> = (i64, Option<i64>, &'a Expense);

/// Payments of one person at one shop, each within an hour of the last, that only stay under a limit one by one.
fn split_payments(d: &Data, live: &[&Expense], calcs: &HashMap<i64, Calc>) -> HashMap<i64, Odd> {
    let max = d.policy_amount("max");
    let each = |e: &Expense| d.limit_of(e).filter(|l| l.kind == "each");
    let mut out = HashMap::new();
    if max.is_none() && !live.iter().any(|e| each(e).is_some()) {
        return out;
    }
    let day = |e: &Expense| dates::parse(&e.date).unwrap_or(0);
    let mut by_card: HashMap<(i64, &str), Vec<Payment<'_>>> = HashMap::new();
    for e in live {
        by_card.entry((e.person, &e.last4)).or_default().push((day(e), dates::minutes(&e.time).map(|m| day(e) * 1440 + m), e));
    }
    for all in by_card.values_mut().filter(|a| a.len() > 1) {
        all.sort_by_key(|(day, at, e)| (*day, at.unwrap_or(i64::MAX), e.id));
        let mut up: Vec<usize> = (0..all.len()).collect();
        for i in 0..all.len() {
            for j in (0..i).rev() {
                if all[i].0 - all[j].0 > 1 {
                    break;
                }
                let near = match (all[i].1, all[j].1) {
                    (Some(a), Some(b)) => (a - b).abs() <= 60,
                    _ => all[i].0 == all[j].0,
                };
                if near && words::alike(&all[i].2.shop, &all[j].2.shop) {
                    let (a, b) = (root(&mut up, i), root(&mut up, j));
                    up[a] = b;
                }
            }
        }
        let mut groups: HashMap<usize, Vec<&Expense>> = HashMap::new();
        for (i, one) in all.iter().enumerate() {
            groups.entry(root(&mut up, i)).or_default().push(one.2);
        }
        for group in groups.values().filter(|g| g.len() > 1) {
            let mut mark = |part: &[&Expense], limit: i64, of: &dyn Fn(&Expense) -> i64| {
                if part.len() > 1 && part.iter().all(|e| of(e) <= limit) && part.iter().map(|e| of(e)).sum::<i64>() > limit {
                    for e in part {
                        let others = part.iter().filter(|o| o.id != e.id).map(|o| o.id).collect();
                        out.entry(e.id).or_insert(Odd { kind: "split_pay".into(), others, limit: Some(limit) });
                    }
                }
            };
            if let Some(max) = max {
                mark(group, max, &|e| e.base);
            }
            let mut by_limit: HashMap<(i64, i64), Vec<&Expense>> = HashMap::new();
            for e in group {
                if let Some(l) = each(e) {
                    by_limit.entry((l.category, l.amount)).or_default().push(e);
                }
            }
            for ((_, limit), part) in &by_limit {
                mark(part, *limit, &|e| {
                    let mine = e.attendees.iter().position(|a| a.0 == e.person);
                    mine.and_then(|i| calcs[&e.id].shares.get(i).copied()).unwrap_or(e.base)
                });
            }
        }
    }
    out
}

/// The three sums of a report.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sums {
    pub total: i64,
    pub refund: i64,
    pub over: i64,
}

pub fn sums(expenses: &[&Expense], calcs: &HashMap<i64, Calc>) -> Sums {
    expenses.iter().fold(Sums::default(), |s, e| {
        let back = calcs.get(&e.id).map_or(0, |c| c.refund);
        Sums { total: s.total + e.base, refund: s.refund + back, over: s.over + if e.refund { e.base - back } else { 0 } }
    })
}

/// What the company pays for an expense and the tax in it that can be taken back: `None` when there is nothing to pay.
pub fn booked(d: &Data, e: &Expense, calc: &Calc) -> Option<(i64, i64)> {
    let pay = if e.refund {
        calc.refund
    } else if own_money(&e.method) {
        0
    } else {
        e.base
    };
    if pay <= 0 {
        return None;
    }
    let no_deduct = match e.category.and_then(|id| d.category(id)) {
        Some(c) => c.no_deduct,
        None => e.held["no_deduct"] == true,
    };
    let vat = if no_deduct || e.currency != d.base { 0 } else { e.vat };
    Some((pay, if pay < e.base { money::portion(vat, pay, e.base) } else { vat }))
}

/// Days from the day after `from` to `on`, without weekends when `weekdays`.
pub fn days_between(from: &str, on: &str, weekdays: bool) -> i64 {
    let (Some(from), Some(on)) = (dates::parse(from), dates::parse(on)) else { return 0 };
    if on <= from {
        return 0;
    }
    let days = on - from;
    if !weekdays {
        return days;
    }
    let rest = (0..days % 7).filter(|i| dates::weekday(on - i) < 5).count() as i64;
    days / 7 * 5 + rest
}
