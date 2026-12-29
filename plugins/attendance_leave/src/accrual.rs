//! How much annual leave there is on a day: what length of service gives, which leave takes it, and what is left.
//! The two bases follow the Korean Labor Standards Act. Nothing here is stored.
use crate::book::{Adjustment, Basis, Book, Leave, Rules, Staff, Stage};
use crate::day;
use crate::form::number;
use chrono::{Datelike, NaiveDate};
use serde_json::{Value, json};

/// Days before the end that a rest of leave stands out.
const SOON: i64 = 60;
const MOST: i64 = 2500;

#[derive(Clone, Debug, PartialEq)]
pub struct Grant {
    pub kind: &'static str,
    pub days: i64,
    pub from: NaiveDate,
    /// The last day it can be used on.
    pub until: NaiveDate,
}

impl Grant {
    fn new(kind: &'static str, days: i64, from: NaiveDate, ends: NaiveDate) -> Self {
        Grant { kind, days, from, until: day::plus(ends, -1) }
    }

    fn usable(&self, d: NaiveDate) -> bool {
        self.from <= d && d <= self.until
    }
}

/// The first January 1st: 15 days for the part of the year worked, times 100.
fn first_fiscal(joined: NaiveDate, half: bool) -> i64 {
    let year_end = NaiveDate::from_ymd_opt(joined.year(), 12, 31).unwrap_or(joined);
    let worked = (day::days(joined, year_end) + 1).min(365);
    let days = (1500 * worked * 2 + 365) / 730;
    if half { (days + 49) / 50 * 50 } else { days }
}

/// What length of service gives up to `upto`.
fn service(joined: NaiveDate, last: Option<NaiveDate>, rules: &Rules, upto: NaiveDate) -> Vec<Grant> {
    if rules.basis == Basis::None {
        return vec![];
    }
    let mut out: Vec<Grant> = (1..12).map(|m| Grant::new("month", 100, day::add_months(joined, m), day::add_months(joined, 12))).collect();
    if rules.basis == Basis::Joined {
        let years = (1..).map(|y| (y, day::add_months(joined, 12 * y))).take_while(|(_, from)| *from <= upto);
        out.extend(years.map(|(y, from)| Grant::new("year", MOST.min(1500 + (y - 1) / 2 * 100), from, day::add_months(joined, 12 * (y + 1)))));
    } else {
        let january = |f: i64| day::in_month((i64::from(joined.year()) + f) * 12, 1).unwrap_or(joined);
        let years = (1..).map(|f| (f, january(f))).take_while(|(_, from)| *from <= upto);
        // From the first of January on, the first year is a whole one.
        let whole = joined.ordinal() == 1;
        let days = |f: i64| if f == 1 { first_fiscal(joined, rules.half) } else { MOST.min(1500 + if whole { (f - 1) / 2 } else { f / 2 - 1 } * 100) };
        out.extend(years.map(|(f, from)| Grant::new("fiscal", days(f), from, january(f + 1))));
    }
    out.retain(|g| g.from <= upto && last.is_none_or(|l| g.from <= l));
    out
}

/// Days given and still usable on a day, times 100, for someone who is not kept.
pub fn granted(joined: NaiveDate, last: Option<NaiveDate>, rules: &Rules, on: NaiveDate) -> i64 {
    service(joined, last, rules, on).iter().filter(|g| g.usable(on)).map(|g| g.days).sum()
}

pub fn grants(b: &Book, s: &Staff, upto: NaiveDate) -> Vec<Grant> {
    let mut out = service(s.joined, s.last, &b.rules, upto);
    let given = b.adjustments.iter().filter(|a| a.staff == s.id && a.add);
    out.extend(given.map(|a| Grant { kind: "add", days: a.days, from: a.day, until: a.until.unwrap_or_else(|| a_year(a.day)) }));
    out
}

/// The last day of a year that begins on `from`.
pub fn a_year(from: NaiveDate) -> NaiveDate {
    day::plus(day::add_months(from, 12), -1)
}

/// Takes each use, in the order of its day, from the grant that ends first. Returns what each grant gave and what found no grant.
pub fn spend(grants: &[Grant], uses: &[(NaiveDate, i64)]) -> (Vec<i64>, i64) {
    let mut order: Vec<usize> = (0..grants.len()).collect();
    order.sort_by_key(|i| (grants[*i].until, grants[*i].from));
    let (mut taken, mut short) = (vec![0; grants.len()], 0);
    for (d, days) in uses {
        let mut need = *days;
        for i in order.iter().copied().filter(|i| grants[*i].usable(*d)) {
            let now = need.min(grants[i].days - taken[i]);
            taken[i] += now;
            need -= now;
        }
        short += need;
    }
    (taken, short)
}

fn uses(b: &Book, s: &Staff, counts: impl Fn(&Leave) -> bool) -> Vec<(NaiveDate, i64)> {
    let mut out: Vec<(NaiveDate, i64)> = b.adjustments.iter().filter(|a| a.staff == s.id && !a.add).map(|a| (a.day, a.days)).collect();
    for l in b.leaves.iter().filter(|l| l.staff == s.id && l.kind.takes() > 0 && counts(l)) {
        out.extend(b.workdays(l).into_iter().map(|d| (d, l.kind.takes())));
    }
    out.sort_by_key(|u| u.0);
    out
}

/// Days that find no grant when the leaves that count are all taken, times 100.
pub fn short(b: &Book, s: &Staff, counts: impl Fn(&Leave) -> bool) -> i64 {
    let uses = uses(b, s, counts);
    let upto = uses.last().map_or(s.joined, |u| u.0);
    spend(&grants(b, s, upto), &uses).1
}

/// The annual leave of one person as it stands on one day. All counts are times 100.
pub struct Balance<'a> {
    staff: &'a Staff,
    adjustments: Vec<&'a Adjustment>,
    on: NaiveDate,
    grants: Vec<Grant>,
    taken: Vec<i64>,
    pub granted: i64,
    pub used: i64,
    pub pending: i64,
    pub short: i64,
}

impl<'a> Balance<'a> {
    pub fn of(b: &'a Book, s: &'a Staff, on: NaiveDate) -> Self {
        let (approved, held) = (uses(b, s, |l| l.stage == Stage::Approved), uses(b, s, |l| l.stage.holds()));
        let upto = held.last().map_or(on, |u| u.0.max(on));
        // Two years on: the next period is shown too.
        let grants = grants(b, s, day::add_months(upto, 24));
        let ((taken, short), (with, _)) = (spend(&grants, &approved), spend(&grants, &held));
        let sum = |of: &dyn Fn(usize) -> i64| (0..grants.len()).filter(|i| grants[*i].usable(on)).map(of).sum::<i64>();
        let (granted, used) = (sum(&|i| grants[i].days), sum(&|i| taken[i]));
        let pending = (sum(&|i| with[i]) - used).max(0);
        Balance { staff: s, adjustments: b.adjustments.iter().filter(|a| a.staff == s.id).collect(), on, grants, taken, granted, used, pending, short }
    }

    pub fn left(&self) -> i64 {
        self.granted - self.used
    }

    /// What can still be asked for.
    pub fn free(&self) -> i64 {
        self.left() - self.pending
    }

    /// The days that end first, and their last day.
    fn next(&self) -> Option<(i64, NaiveDate)> {
        let rest = |i: &usize| self.grants[*i].usable(self.on) && self.grants[*i].days > self.taken[*i];
        let until = (0..self.grants.len()).filter(rest).map(|i| self.grants[i].until).min()?;
        Some(((0..self.grants.len()).filter(rest).filter(|i| self.grants[*i].until == until).map(|i| self.grants[i].days - self.taken[i]).sum(), until))
    }

    /// From the period before to the end of the one after, by the year the grants go by.
    fn periods(&self, basis: Basis) -> (NaiveDate, NaiveDate) {
        if basis == Basis::Fiscal {
            let january = |y: i64| day::in_month((i64::from(self.on.year()) + y) * 12, 1).unwrap_or(self.on);
            return (january(-1), january(2));
        }
        let year = day::months_between(self.staff.joined, self.on).div_euclid(12);
        (day::add_months(self.staff.joined, 12 * (year - 1)), day::add_months(self.staff.joined, 12 * (year + 2)))
    }

    pub fn json(&self, basis: Basis) -> Value {
        let (from, to) = self.periods(basis);
        let mut shown: Vec<usize> = (0..self.grants.len()).filter(|i| self.grants[*i].until >= from && self.grants[*i].from < to).collect();
        shown.sort_by_key(|i| (self.grants[*i].from, self.grants[*i].until));
        let grant = |i: usize| {
            let g = &self.grants[i];
            let state = if g.from > self.on { "planned" } else if g.until < self.on { "expired" } else { "granted" };
            json!({ "kind": g.kind, "days": number(g.days), "from": day::write(g.from), "until": day::write(g.until), "used": number(self.taken[i]), "left": number(g.days - self.taken[i]), "state": state })
        };
        let served = day::months_between(self.staff.joined, self.staff.last.map_or(self.on, |l| l.min(self.on))).max(0);
        let next = self.next();
        json!({
            "staff": self.staff.id, "name": self.staff.name, "joined": day::write(self.staff.joined), "years": served / 12, "months": served % 12,
            "granted": number(self.granted), "used": number(self.used), "pending": number(self.pending), "left": number(self.left()), "free": number(self.free()), "short": number(self.short),
            "next": next.map(|(days, until)| json!({ "days": number(days), "until": day::write(until) })), "soon": next.is_some_and(|(_, until)| day::days(self.on, until) <= SOON),
            "grants": shown.into_iter().map(grant).collect::<Vec<_>>(), "adjustments": self.adjustments.iter().map(|a| a.json()).collect::<Vec<_>>(),
        })
    }
}

/// Staff whose days left today are not the same in both books.
pub fn changes(before: &Book, after: &Book, today: NaiveDate) -> Vec<Value> {
    let left = |b: &Book, s: &Staff| Balance::of(b, s, today).left();
    let changed = before.staff.iter().filter_map(|old| Some((old, left(before, old), left(after, after.person(old.id)?))));
    changed.filter(|(_, x, y)| x != y).map(|(s, x, y)| json!({ "staff": s.id, "name": s.name, "before": number(x), "after": number(y) })).collect()
}
