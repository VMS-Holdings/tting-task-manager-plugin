//! Why the net worth of two records differs. Every item is split into five parts that add up to its whole difference, so the parts
//! always add up to the difference of the net worth.
use crate::day;
use crate::dec::{self, Dec};
use crate::items::{Item, Kind, Mode, Vals};
use crate::money::{self, places};
use crate::records::{Book, Record};
use crate::rpc::{Out, user};
use crate::sums::{OLD, Rates};
use chrono::NaiveDate;
use serde_json::{Value, json};

/// How far back the first record to compare with is looked for.
const APART: i64 = 25;
/// Days before an end that are worth telling.
pub const SOON: i64 = 30;
const TOP_ROWS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Money,
    Price,
    Fx,
    Revalue,
    Filled,
}

impl Part {
    pub const ALL: [Part; 5] = [Part::Money, Part::Price, Part::Fx, Part::Revalue, Part::Filled];

    pub fn id(self) -> &'static str {
        match self {
            Part::Money => "money",
            Part::Price => "price",
            Part::Fx => "fx",
            Part::Revalue => "revalue",
            Part::Filled => "filled",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Split {
    pub sums: [i64; 5],
    /// The money put in could not be told from the value that moved.
    pub unsplit: bool,
    pub how: Option<&'static str>,
}

impl Split {
    fn put(&mut self, part: Part, sum: i64) {
        self.sums[part as usize] += sum;
    }

    pub fn of(&self, part: Part) -> i64 {
        self.sums[part as usize]
    }
}

/// Money put into an investment (or taken out, below zero) in its own currency. `None`: there is no telling.
fn put_in(i: &Item, was: Option<&Vals>, now: Option<&Vals>, closed_value: Option<i64>) -> Option<i64> {
    let p = i.places();
    let (Some(a), Some(b)) = (was, now) else {
        return Some(match (was, now) {
            (None, Some(b)) => b.cost(p).unwrap_or_else(|| b.worth(p)),
            (Some(a), None) => -closed_value.unwrap_or_else(|| a.worth(p)),
            _ => 0,
        });
    };
    let costs = a.cost(p).zip(b.cost(p)).map(|(x, y)| y - x);
    match (a.mode, b.mode) {
        (Some(Mode::Units), Some(Mode::Units)) => {
            let (q0, q1) = (a.qty?, b.qty?);
            let by_value = || dec::mul(q1 - q0, dec::major(b.worth(p), p)).checked_div(q1).and_then(|d| dec::minor(d, p));
            if q1 == q0 {
                Some(0)
            } else if q1 > q0 {
                costs.or_else(by_value)
            } else {
                by_value()
            }
        }
        (Some(Mode::Total), Some(Mode::Total)) => costs,
        _ => None,
    }
}

pub fn split(i: &Item, a: &Record, b: &Record) -> Split {
    let mut out = Split::default();
    let p = places(&i.cur);
    let (was, now) = (a.vals.get(&i.id), b.vals.get(&i.id));
    let (r0, r1) = (a.rates.get(&i.cur), b.rates.get(&i.cur));
    let sign = if i.kind == Kind::Loan { -1 } else { 1 };
    let at = |v: &Vals, r: Dec| sign * a.rates.exchange(v.worth(p), &i.cur, r);
    let (base0, base1) = (was.map(|v| r0.map(|r| at(v, r))), now.map(|v| r1.map(|r| at(v, r))));
    let total = base1.flatten().unwrap_or(0) - base0.flatten().unwrap_or(0);
    out.how = match (was, now) {
        (None, Some(_)) => Some("added"),
        (Some(_), None) => Some("closed"),
        _ => None,
    };
    let lost_rate = base0 == Some(None) || base1 == Some(None);
    if lost_rate || (was.is_none() && i.existing) {
        out.put(Part::Filled, total);
        return out;
    }
    let Some(r0) = r0.or(r1) else { return out };
    let fx = now.map_or(0, |v| base1.flatten().unwrap_or(0) - at(v, r0));
    let rest = total - fx;
    out.put(Part::Fx, fx);
    match i.kind {
        Kind::Cash | Kind::Loan => out.put(Part::Money, rest),
        Kind::Other => out.put(if out.how.is_some() { Part::Money } else { Part::Revalue }, rest),
        Kind::Invest => {
            let closed_here = i.closed_on.is_some_and(|d| d > a.date && d <= b.date);
            let m = put_in(i, was, now, i.closed_value.filter(|_| closed_here));
            out.unsplit = m.is_none() && rest != 0;
            let money = a.rates.exchange(m.unwrap_or(0), &i.cur, r0);
            out.put(Part::Money, money);
            out.put(Part::Price, rest - money);
        }
    }
    out
}

pub struct Changes<'a> {
    pub a: &'a Record,
    pub b: &'a Record,
    pub a_net: i64,
    pub b_net: i64,
    pub rows: Vec<(&'a Item, Split)>,
}

/// The records to compare: the ones asked for when they are there, else the newest and the last one well before it.
pub fn pick<'a>(records: &'a [Record], a: Option<NaiveDate>, b: Option<NaiveDate>) -> Out<Option<(&'a Record, &'a Record)>> {
    let find = |d: Option<NaiveDate>| d.and_then(|d| records.iter().find(|r| r.date == d));
    let Some(b) = find(b).or(records.last()) else { return Ok(None) };
    if let Some(a) = find(a) {
        return if a.date < b.date { Ok(Some((a, b))) } else { Err(user("error.order")) };
    }
    let far = records.iter().rev().find(|r| (b.date - r.date).num_days() >= APART);
    Ok(far.or(records.first()).filter(|a| a.date < b.date).map(|a| (a, b)))
}

impl<'a> Changes<'a> {
    pub fn new(book: &'a Book, a: &'a Record, b: &'a Record) -> Changes<'a> {
        let there = book.items.iter().filter(|i| a.vals.contains_key(&i.id) || b.vals.contains_key(&i.id));
        Changes { a, b, a_net: book.sums_of(a).net(), b_net: book.sums_of(b).net(), rows: there.map(|i| (i, split(i, a, b))).collect() }
    }

    pub fn diff(&self) -> i64 {
        self.b_net - self.a_net
    }

    pub fn pct(&self) -> Option<Dec> {
        dec::percent(self.diff(), self.a_net, 1)
    }

    pub fn sum(&self, part: Part) -> i64 {
        self.rows.iter().map(|(_, s)| s.of(part)).sum()
    }

    /// The items of a part that moved, the largest first.
    pub fn rows_of(&self, part: Part) -> Vec<(&'a Item, &Split, i64)> {
        let mut rows: Vec<_> = self.rows.iter().map(|(i, s)| (*i, s, s.of(part))).filter(|x| x.2 != 0).collect();
        rows.sort_by_key(|x| (-x.2.abs(), x.0.id));
        rows
    }

    pub fn json(&self) -> Value {
        let parts: Vec<Value> = Part::ALL
            .into_iter()
            .filter_map(|p| {
                let rows = self.rows_of(p);
                let shown: Vec<Value> = rows.iter().map(|(i, s, sum)| json!({ "id": i.id, "name": i.name, "place": i.place, "sum": sum, "how": s.how })).collect();
                let unsplit = p == Part::Price && rows.iter().any(|x| x.1.unsplit);
                (!rows.is_empty()).then(|| json!({ "kind": p.id(), "sum": self.sum(p), "unsplit": unsplit, "rows": shown }))
            })
            .collect();
        json!({ "a": day::write(self.a.date), "b": day::write(self.b.date), "a_net": self.a_net, "b_net": self.b_net, "diff": self.diff(), "pct": self.pct().map(dec::json), "parts": parts })
    }

    /// The part that explains most of the difference.
    pub fn largest(&self) -> Option<Part> {
        let up = self.diff().signum();
        Part::ALL.into_iter().filter(|p| self.sum(*p) * up > 0).max_by_key(|p| self.sum(*p).abs())
    }

    pub fn facts(&self, book: &Book, today: NaiveDate) -> Vec<Fact> {
        let mut out = vec![];
        let row = |x: &(&Item, &Split, i64)| FactRow { id: x.0.id, kind: x.0.kind, name: x.0.name.clone(), sum: Some(x.2), days: None, role: None };
        let mut part = |kind: &'static str, part: Part, act: &'static str| {
            let (sum, rows) = (self.sum(part), self.rows_of(part));
            let there = if ["market", "filled"].contains(&kind) { !rows.is_empty() } else { sum != 0 };
            if there {
                let ids = rows.iter().map(|x| x.0.id).collect();
                out.push(Fact { kind, sum: Some(sum), rows: rows.iter().map(row).collect(), rates: vec![], n: rows.len(), act, ids });
            }
        };
        part("saved", Part::Money, "items");
        part("market", Part::Price, "invest");
        part("fx", Part::Fx, "rates");
        part("revalue", Part::Revalue, "items");
        part("filled", Part::Filled, "items");
        for f in &mut out {
            match f.kind {
                "market" => f.rows = ends(&f.rows),
                "fx" => {
                    let mut curs: Vec<&str> = self.rows_of(Part::Fx).iter().map(|x| x.0.cur.as_str()).collect();
                    curs.sort_unstable();
                    curs.dedup();
                    f.rates = curs.iter().filter_map(|c| Some((c.to_string(), self.a.rates.get(c)?, self.b.rates.get(c)?))).collect();
                    f.rows.truncate(TOP_ROWS);
                }
                _ => f.rows.truncate(TOP_ROWS),
            }
        }
        out.extend(self.moved());
        out.extend(ending(book, today));
        out.extend(old(book, today));
        out
    }

    fn moved(&self) -> Option<Fact> {
        let of = |kinds: &[Kind]| self.rows.iter().filter(|(i, _)| kinds.contains(&i.kind)).map(|(_, s)| s.of(Part::Money)).sum::<i64>();
        let (cash, others) = (of(&[Kind::Cash]), of(&[Kind::Invest, Kind::Loan]));
        let rows: Vec<FactRow> = self
            .rows_of(Part::Money)
            .iter()
            .filter(|x| x.0.kind != Kind::Other)
            .map(|x| FactRow { id: x.0.id, kind: x.0.kind, name: x.0.name.clone(), sum: Some(x.2), days: None, role: None })
            .collect();
        (cash < 0 && others > 0).then(|| {
            let ids = rows.iter().map(|r| r.id).collect();
            Fact { kind: "moved", sum: Some(others.min(-cash)), n: rows.len(), rows: rows.into_iter().take(TOP_ROWS).collect(), rates: vec![], act: "items", ids }
        })
    }
}

#[derive(Clone, Debug)]
pub struct FactRow {
    pub id: i64,
    pub kind: Kind,
    pub name: String,
    pub sum: Option<i64>,
    pub days: Option<i64>,
    pub role: Option<&'static str>,
}

/// One thing worth telling about the two records or about the items now.
#[derive(Clone, Debug)]
pub struct Fact {
    pub kind: &'static str,
    pub sum: Option<i64>,
    pub rows: Vec<FactRow>,
    pub rates: Vec<(String, Dec, Dec)>,
    pub n: usize,
    pub act: &'static str,
    pub ids: Vec<i64>,
}

impl Fact {
    /// Which way it moved the net worth. `any` when that is not what it tells.
    pub fn way(&self) -> &'static str {
        match (self.kind, self.sum.unwrap_or(0).signum()) {
            ("filled" | "moved" | "maturity" | "stale", _) => "any",
            (_, 1) => "up",
            (_, -1) => "down",
            _ => "same",
        }
    }

    pub fn card(&self, sentence: &str, lang: &str) -> Value {
        let rows: Vec<Value> = self.rows.iter().map(|r| json!({ "id": r.id, "name": r.name, "sum": r.sum, "days": r.days, "role": r.role })).collect();
        let rates: Vec<Value> = self.rates.iter().map(|(c, a, b)| json!({ "currency": c, "from": money::write(*a, 0, lang), "to": money::write(*b, 0, lang) })).collect();
        json!({ "fact": self.kind, "sentence": sentence, "sum": self.sum, "rows": rows, "rates": rates, "n": self.n, "action": { "do": self.act, "ids": self.ids } })
    }
}

/// The one that rose most and the one that fell most.
fn ends(rows: &[FactRow]) -> Vec<FactRow> {
    let role = |r: &FactRow, role| FactRow { role: Some(role), ..r.clone() };
    let best = rows.iter().filter(|r| r.sum > Some(0)).max_by_key(|r| r.sum).map(|r| role(r, "best"));
    let worst = rows.iter().filter(|r| r.sum < Some(0)).min_by_key(|r| r.sum).map(|r| role(r, "worst"));
    best.into_iter().chain(worst).collect()
}

/// Open items that end within a month, the nearest first.
pub fn ending_soon(book: &Book, today: NaiveDate) -> Vec<(&Item, i64)> {
    let mut soon: Vec<_> = book.open().filter_map(|i| i.end_date.map(|d| (i, (d - today).num_days()))).filter(|x| (0..=SOON).contains(&x.1)).collect();
    soon.sort_by_key(|x| (x.1, x.0.id));
    soon
}

/// Open items checked long ago, the oldest first.
pub fn old_values(book: &Book, today: NaiveDate) -> Vec<(&Item, i64)> {
    let mut old: Vec<_> = book.open().map(|i| (i, (today - i.checked_on).num_days())).filter(|x| x.1 > OLD).collect();
    old.sort_by_key(|x| (-x.1, x.0.id));
    old
}

fn dated(rates: &Rates, x: &(&Item, i64)) -> FactRow {
    FactRow { id: x.0.id, kind: x.0.kind, name: x.0.name.clone(), sum: rates.base(x.0.worth(), &x.0.cur), days: Some(x.1), role: None }
}

fn ending(book: &Book, today: NaiveDate) -> Option<Fact> {
    let soon = ending_soon(book, today);
    let rows = soon.iter().take(TOP_ROWS).map(|x| dated(&book.rates, x)).collect();
    soon.first().map(|x| Fact { kind: "maturity", sum: None, rows, rates: vec![], n: soon.len(), act: "open", ids: vec![x.0.id] })
}

fn old(book: &Book, today: NaiveDate) -> Option<Fact> {
    let old = old_values(book, today);
    let ids = old.iter().map(|x| x.0.id).collect();
    old.first().map(|x| Fact { kind: "stale", sum: None, rows: vec![dated(&book.rates, x)], rates: vec![], n: old.len(), act: "bulk", ids })
}
