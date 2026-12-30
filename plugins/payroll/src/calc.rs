//! One month's pay. Whole numbers only: what is paid is rounded up to a won, what is taken off is rounded down to ten won, each
//! once and at the end. Every amount keeps the numbers it was made of.
use crate::book::{Book, Staff, Terms};
use crate::item::{Item, Kind, Rate};
use crate::say::{Step, Var, step};
use crate::tax::{self, floor10};
use crate::{day, item};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const FREE_LIMIT: i64 = 200_000;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Set {
    pub amount: i64,
    pub why: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Rec {
    /// Hundredths of hours or days, or won.
    pub value: i64,
    pub quotes: Vec<String>,
}

/// What was put in for one month, by person and item.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Entries {
    pub records: BTreeMap<(i64, i64), Rec>,
    pub amounts: BTreeMap<(i64, i64), Set>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Cell {
    pub item: i64,
    pub amount: i64,
    /// Before an amount was put in by hand.
    pub calc: i64,
    pub value: Option<i64>,
    pub set: Option<Set>,
    pub quotes: Vec<String>,
    /// How `calc` was made. The first is the formula.
    pub steps: Vec<Step>,
    /// Only for the days employed.
    pub part: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Line {
    pub staff: Staff,
    pub terms: Option<Terms>,
    pub cells: Vec<Cell>,
    pub hourly: i64,
    pub hourly_step: Option<Step>,
    /// Days employed, and days of the month.
    pub days: (i64, i64),
    pub part: bool,
    /// Came in on another day than the first: no pension, health and care insurance this month.
    pub late: bool,
    pub pay: i64,
    pub deduct: i64,
    pub net: i64,
    pub free: i64,
    pub taxable: i64,
}

impl Line {
    pub fn cell(&self, item: i64) -> Option<&Cell> {
        self.cells.iter().find(|c| c.item == item)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub struct Totals {
    pub people: i64,
    pub pay: i64,
    pub deduct: i64,
    pub net: i64,
}

/// A ledger as it is calculated. A closed one is kept whole in this shape.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Sheet {
    pub month: String,
    pub pay_day: String,
    pub company: String,
    pub items: Vec<Item>,
    pub rate: Rate,
    pub lines: Vec<Line>,
}

impl Sheet {
    pub fn totals(&self) -> Totals {
        let sum = |f: fn(&Line) -> i64| self.lines.iter().map(f).sum();
        Totals { people: self.lines.len() as i64, pay: sum(|l| l.pay), deduct: sum(|l| l.deduct), net: sum(|l| l.net) }
    }

    pub fn line(&self, staff: i64) -> Option<&Line> {
        self.lines.iter().find(|l| l.staff.id == staff)
    }

    pub fn item(&self, id: i64) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }
}

fn div_up(n: i128, by: i128) -> i64 {
    n.div_euclid(by) as i64 + i64::from(n.rem_euclid(by) != 0)
}

/// A share in millionths, down to ten won.
fn share(base: i64, ppm: i64) -> i64 {
    (i128::from(base) * i128::from(ppm) / 10_000_000) as i64 * 10
}

/// The ordinary hourly wage, and how it was made.
pub fn hourly(book: &Book, t: &Terms) -> (i64, Step) {
    let sum: i64 = book.items.iter().filter(|i| i.active && i.pay && i.kind == Kind::Month && i.ordinary).map(|i| t.amount(i.id)).sum();
    let one = div_up(i128::from(sum) * 100, i128::from(t.hours.max(1)));
    (one, step("hourly", &[("unit", Var::Won(one)), ("sum", Var::Won(sum)), ("hours", Var::Num(t.hours))]))
}

/// The part of the amounts that is free of tax, each kind up to its limit.
fn free_of(of: &[(&Item, i64)], infants: i64) -> i64 {
    [("meal", FREE_LIMIT), ("car", FREE_LIMIT), ("child", FREE_LIMIT * infants)]
        .iter()
        .map(|(kind, most)| of.iter().filter(|(i, _)| i.free == *kind).map(|(_, n)| n).sum::<i64>().min(*most))
        .sum()
}

fn put(it: &Item, calc: i64, value: Option<&Rec>, set: Option<&Set>, steps: Vec<Step>, part: bool) -> Cell {
    Cell {
        item: it.id,
        amount: set.map_or(calc, |s| s.amount),
        calc,
        value: value.map(|r| r.value),
        set: set.cloned(),
        quotes: value.map(|r| r.quotes.clone()).unwrap_or_default(),
        steps,
        part,
    }
}

pub fn line(book: &Book, month: &str, pay_day: &str, staff: &Staff, terms: Option<&Terms>, e: &Entries) -> Line {
    let days = day::employed(month, &staff.joined, staff.left.as_deref());
    let mut l = Line { staff: staff.clone(), days, ..Line::default() };
    let Some(t) = terms else { return l };
    let part = book.settings.prorate && days.0 < days.1;
    let late = staff.joined.starts_with(month) && !staff.joined.ends_with("-01");
    let (unit, unit_step) = hourly(book, t);
    let rec = |i: &Item| e.records.get(&(staff.id, i.id));
    let set = |i: &Item| e.amounts.get(&(staff.id, i.id));
    let active = || book.items.iter().filter(|i| i.active);

    for i in active().filter(|i| i.pay) {
        let (r, full) = (rec(i), t.amount(i.id));
        let cell = match i.kind {
            Kind::Month if part && full > 0 => {
                let won = div_up(i128::from(full) * i128::from(days.0), i128::from(days.1));
                put(i, won, None, set(i), vec![step("part", &[("won", Var::Won(full)), ("days", Var::Num(days.0 * 100)), ("of", Var::Num(days.1 * 100))])], true)
            }
            Kind::Month => put(i, full, None, set(i), if full > 0 { vec![step("month", &[("won", Var::Won(full))])] } else { vec![] }, false),
            Kind::Hours | Kind::Days => {
                let r = r.filter(|r| r.value != 0);
                let value = r.map_or(0, |r| r.value);
                let price = if i.own { full } else { unit };
                let mut vars = vec![("unit", Var::Won(price)), ("times", Var::Num(i.times)), ("value", Var::Num(value))];
                let mut n = i128::from(price) * i128::from(i.times) * i128::from(value);
                let mut by = 10_000;
                let key = match (i.kind, i.own) {
                    (Kind::Hours, false) => "hours",
                    (Kind::Hours, true) => "hours_own",
                    (_, true) => "days_own",
                    _ => {
                        n *= i128::from(t.day_hours);
                        by *= 100;
                        vars.push(("day", Var::Num(t.day_hours)));
                        "days"
                    }
                };
                let mut steps = vec![];
                if r.is_some() {
                    steps.push(step(key, &vars));
                    if !i.own {
                        steps.push(unit_step.clone());
                    }
                }
                put(i, div_up(n, by), r, set(i), steps, false)
            }
            _ => put(i, r.map_or(0, |r| r.value), r, None, r.map(|_| step("once", &[])).into_iter().collect(), false),
        };
        l.cells.push(cell);
    }

    let amounts: Vec<(&Item, i64)> = l.cells.iter().filter_map(|c| Some((book.item(c.item)?, c.amount))).collect();
    l.pay = amounts.iter().map(|(_, n)| n).sum();
    l.free = free_of(&amounts, t.infants);
    l.taxable = l.pay - l.free;
    (l.hourly, l.hourly_step, l.part, l.late) = (unit, Some(unit_step), part, late);

    let rate = book.rate_at(month);
    let fixed: Vec<(&Item, i64)> = active().filter(|i| i.pay && i.kind == Kind::Month).map(|i| (i, t.amount(i.id))).collect();
    let monthly = fixed.iter().map(|(_, n)| n).sum::<i64>() - free_of(&fixed, t.infants);
    let taxable = Var::Won(l.taxable);
    let mut income_tax = 0;
    for i in active().filter(|i| !i.pay) {
        let r = rec(i);
        let insured = |on: bool, waits: bool, made: &dyn Fn() -> (i64, Vec<Step>)| match (on, waits && late) {
            (false, _) => (0, vec![step("not_insured", &[])]),
            (_, true) => (0, vec![step("late", &[])]),
            _ => made(),
        };
        let by_health = |ppm: i64| {
            let base = t.health_base.unwrap_or(l.taxable);
            let key = if t.health_base.is_some() { "health_base" } else { "share" };
            (share(base, ppm), vec![step(key, &[("base", Var::Won(base)), ("pct", Var::Pct(ppm))])])
        };
        let (calc, steps) = match i.code.as_str() {
            "pension" => insured(t.pension, true, &|| {
                let said = t.pension_base.unwrap_or(monthly);
                let base = (said / 1000 * 1000).clamp(rate.low, rate.high.max(rate.low));
                let mut steps = vec![step("pension", &[("base", Var::Won(base)), ("pct", Var::Pct(rate.pension))])];
                if base != said / 1000 * 1000 {
                    steps.push(step(if base > said { "pension_low" } else { "pension_high" }, &[("said", Var::Won(said)), ("base", Var::Won(base))]));
                }
                if t.pension_base.is_none() {
                    steps.push(step("pension_guess", &[]));
                }
                (share(base, rate.pension), steps)
            }),
            "health" => insured(t.health, true, &|| by_health(rate.health)),
            "care" => insured(t.health, true, &|| by_health(rate.care)),
            "employ" => insured(t.employ, false, &|| (share(l.taxable, rate.employ), vec![step("share", &[("base", taxable.clone()), ("pct", Var::Pct(rate.employ))])])),
            "tax" => {
                let mut steps = vec![step("tax", &[("base", taxable.clone()), ("family", Var::Num(t.family * 100))])];
                if t.kids > 0 {
                    steps.push(step("tax_kids", &[("n", Var::Num(t.kids * 100)), ("won", Var::Won(tax::children(t.kids, pay_day)))]));
                }
                if t.tax != 100 {
                    steps.push(step("tax_share", &[("pct", Var::Pct(t.tax * 10_000))]));
                }
                (tax::withheld(l.taxable, t.family, t.kids, t.tax, pay_day), steps)
            }
            "local" => (floor10(income_tax / 10), vec![step("local", &[("won", Var::Won(income_tax))])]),
            _ if i.kind == Kind::Month => {
                let n = t.amount(i.id);
                (n, if n > 0 { vec![step("month", &[("won", Var::Won(n))])] } else { vec![] })
            }
            _ => (r.map_or(0, |r| r.value), r.map(|_| step("once", &[])).into_iter().collect()),
        };
        let cell = put(i, calc, r, if i.kind == Kind::Once { None } else { set(i) }, steps, false);
        if i.code == "tax" {
            income_tax = cell.amount;
        }
        l.deduct += cell.amount;
        l.cells.push(cell);
    }
    l.net = l.pay - l.deduct;
    l.terms = Some(t.clone());
    l
}

/// Everyone employed in the month who was not left out.
pub fn members<'a>(book: &'a Book, month: &'a str, left_out: &'a [i64]) -> impl Iterator<Item = &'a Staff> {
    book.staff.iter().filter(move |p| day::employed(month, &p.joined, p.left.as_deref()).0 > 0 && !left_out.contains(&p.id))
}

pub fn sheet(book: &Book, month: &str, pay_day: &str, left_out: &[i64], e: &Entries) -> Sheet {
    let lines = members(book, month, left_out).map(|p| line(book, month, pay_day, p, book.terms_at(p.id, month), e)).collect();
    Sheet {
        month: month.into(),
        pay_day: pay_day.into(),
        company: book.settings.company.clone(),
        items: book.items.iter().filter(|i| i.active).cloned().collect(),
        rate: book.rate_at(month),
        lines,
    }
}

/// The rates of the month are not known for certain: the line says so, or the month is past the ones it was made for.
pub fn rates_unsure(rate: &Rate, month: &str) -> Option<&'static str> {
    let own = |from: &str| month >= from && rate.since.as_str() < from;
    if own("2028-01") {
        Some("rates_all")
    } else if own("2027-07") {
        Some("rates_limits")
    } else if rate.check {
        Some("rates_employ")
    } else {
        None
    }
}

/// The lowest wage for an hour that the law allows.
pub fn min_wage(month: &str) -> i64 {
    if month < "2027-01" { 10_320 } else { 10_700 }
}

/// Overtime and holiday work, which the law pays at least 1.5 times.
pub fn must_be_half_more(i: &item::Item) -> bool {
    i.kind == Kind::Hours && (["overtime", "holiday", "holiday_over"].contains(&i.code.as_str()) || ["연장", "야근", "휴일", "특근"].iter().any(|w| i.name.contains(w)))
}
