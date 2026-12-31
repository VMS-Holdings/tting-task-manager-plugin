//! Laytime. The time in port is cut where something changes, and each piece is counted whole: the length of the stay costs nothing.
//! The screen, the tools, the widget and the statement all get their numbers here.
use crate::begin;
use crate::doc::{Case, MOST_DAYS, Port, Rec, Tier, WEEK};
use crate::num::{DAY, DAY_CM, Frac};
use std::collections::{BTreeMap, BTreeSet};

/// Overlaps shown at most.
const OVERLAPS: usize = 200;
/// More allowed minutes than this are as good as endless.
const ENDLESS: i128 = 1 << 40;
/// Days an estimate goes up to.
const LONGEST: i128 = 36_500;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cause {
    Term,
    Holiday,
    Worked,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub from: i64,
    pub to: i64,
    pub pct: i64,
    /// The rate was set by hand.
    pub own: bool,
    pub split: Option<String>,
    pub records: Vec<usize>,
    pub why: String,
    pub cause: Option<Cause>,
    pub holiday: String,
    pub used: i64,
    pub late: bool,
    pub over: bool,
    pub begins: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct Cut {
    pub record: Option<usize>,
    pub from: i64,
    pub to: i64,
    pub pct: i64,
    pub why: String,
    pub cause: Option<Cause>,
    pub holiday: String,
    pub cut: i64,
    pub used: bool,
}

#[derive(Debug, Clone)]
pub struct Overlap {
    pub from: i64,
    pub to: i64,
    pub a: usize,
    pub b: usize,
    pub pct: i64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Demurrage,
    Despatch,
    Even,
}

/// What one port, one pool or the whole calculation comes to. Lengths in hundredths of a minute, money in the smallest unit.
#[derive(Debug, Clone, Default)]
pub struct Sum {
    pub allowed: Option<i64>,
    pub allowed_auto: Option<i64>,
    pub used: Option<i64>,
    pub left: Option<i64>,
    pub kind: Option<Kind>,
    pub amount: Option<i64>,
    pub rate: Option<i128>,
    pub start: Option<i64>,
    pub start_auto: Option<i64>,
    pub start_by: Option<&'static str>,
    pub dem_at: Option<i64>,
    pub running: bool,
    pub upto: Option<i64>,
    pub forecast: Option<i64>,
    pub problem: Option<&'static str>,
    pub warn: Vec<&'static str>,
}

#[derive(Debug, Clone, Default)]
pub struct PortOut {
    pub sum: Sum,
    pub rows: Vec<Row>,
    pub cuts: Vec<Cut>,
    pub overlaps: Vec<Overlap>,
    /// Records and changed rows outside the time in port, and records without a length.
    pub out: usize,
    pub end: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct PoolOut {
    pub sum: Sum,
    /// Indexes into the ports.
    pub ports: Vec<usize>,
    pub reversible: bool,
    pub mixed: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Total {
    pub sum: Sum,
    pub dem: i64,
    pub des: i64,
    pub uncapped: Option<i64>,
    pub agreed: Option<i64>,
    pub gap: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct Settled {
    pub ports: Vec<PortOut>,
    pub pools: Vec<PoolOut>,
    pub total: Total,
}

// ---------- the pieces of a stay

struct Piece {
    from: i64,
    to: i64,
    /// What the term and the records let count.
    base: i64,
    cause: Option<Cause>,
    holiday: String,
    records: Vec<usize>,
    /// The record whose rate is the lowest.
    lowest: Option<usize>,
    own: Option<usize>,
}

/// The time the weekly windows leave out between two times, in order and without overlap.
fn left_out(windows: &[(i64, i64)], from: i64, to: i64) -> Vec<(i64, i64)> {
    let mut all = vec![];
    // The first day of the calendar is a Monday.
    let mut week = (from - DAY).div_euclid(WEEK) * WEEK + DAY - WEEK;
    while week < to {
        all.extend(windows.iter().map(|&(a, b)| (week + a, week + if a > b { b + WEEK } else { b })));
        week += WEEK;
    }
    all.sort_unstable();
    let mut out: Vec<(i64, i64)> = vec![];
    for (a, b) in all.into_iter().filter(|&(a, b)| b > from && a < to) {
        match out.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

fn pieces(p: &Port, from: i64, to: i64) -> Vec<Piece> {
    let inside = |t: i64| t > from && t < to;
    let windows = left_out(&p.windows, from, to);
    let mut hard: BTreeSet<i64> = BTreeSet::from([from, to]);
    let first = from.div_euclid(DAY) + 1;
    hard.extend((first..).map(|d| d * DAY).take_while(|t| *t < to));
    let mut edges: BTreeSet<i64> = p.records.iter().filter(|r| r.from < r.to).flat_map(|r| [r.from, r.to]).filter(|t| inside(*t)).collect();
    let mut soft: BTreeSet<i64> = windows.iter().flat_map(|w| [w.0, w.1]).filter(|t| inside(*t)).collect();
    let mut own: Vec<usize> = (0..p.own.len()).filter(|i| p.own[*i].from < to && p.own[*i].to > from && p.own[*i].from < p.own[*i].to).collect();
    own.sort_by_key(|i| p.own[*i].from);
    for i in &own {
        let o = &p.own[*i];
        if o.pct.is_some() {
            // A rate set by hand holds for the whole row, whatever begins or ends in it.
            for set in [&mut edges, &mut soft] {
                let within: Vec<i64> = set.range(o.from + 1..o.to).copied().collect();
                within.iter().for_each(|t| {
                    set.remove(t);
                });
            }
        }
    }
    hard.extend(&edges);
    hard.extend(own.iter().flat_map(|i| [p.own[*i].from, p.own[*i].to]).filter(|t| inside(*t)));
    let times: Vec<i64> = hard.union(&soft).copied().collect();

    let mut by_start: Vec<usize> = (0..p.records.len()).filter(|i| p.records[*i].from < p.records[*i].to).collect();
    by_start.sort_by_key(|i| (p.records[*i].from, *i));
    let (mut next, mut next_window, mut next_own) = (0, 0, 0);
    let mut open: Vec<usize> = vec![];
    let mut out: Vec<Piece> = vec![];
    for w in times.windows(2) {
        let (f, t) = (w[0], w[1]);
        open.retain(|i| p.records[*i].to > f);
        // `< t`: a row set by hand also holds records that begin inside it.
        while next < by_start.len() && p.records[by_start[next]].from < t {
            if p.records[by_start[next]].to > f {
                open.push(by_start[next]);
            }
            next += 1;
        }
        while next_window < windows.len() && windows[next_window].1 <= f {
            next_window += 1;
        }
        while next_own < own.len() && p.own[own[next_own]].to <= f {
            next_own += 1;
        }
        let holiday = p.skips_holidays.then(|| p.holidays.get(&f.div_euclid(DAY))).flatten();
        let by_window = windows.get(next_window).is_some_and(|w| w.0 <= f);
        let worked = open.iter().any(|i| p.records[*i].kind == "work");
        let left_out = holiday.is_some() || by_window;
        let term = if !left_out { 100 } else if worked { p.uu } else { 0 };
        let cause = left_out.then_some(if worked && p.uu > 0 { Cause::Worked } else if holiday.is_some() { Cause::Holiday } else { Cause::Term });
        let lowest = open.iter().copied().min_by_key(|i| p.records[*i].pct);
        let base = lowest.map_or(term, |i| term.min(p.records[i].pct));
        let piece = Piece {
            from: f,
            to: t,
            base,
            cause,
            holiday: holiday.cloned().unwrap_or_default(),
            records: open.clone(),
            lowest,
            own: own.get(next_own).copied().filter(|i| p.own[*i].from <= f),
        };
        match out.last_mut() {
            Some(last) if !hard.contains(&f) && last.cause == piece.cause && last.holiday == piece.holiday && last.base == piece.base => last.to = t,
            _ => out.push(piece),
        }
    }
    out
}

// ---------- counting

/// Laytime used against laytime allowed, across the ports that share it.
#[derive(Clone)]
struct Meter {
    /// `None`: not known, so demurrage never begins.
    allowed: Option<i64>,
    once: bool,
    used: i64,
    dem: Option<i64>,
}

impl Meter {
    fn new(allowed: Option<i64>, once: bool) -> Self {
        Meter { allowed, once, used: 0, dem: None }
    }

    /// The minute in which `pct` of the time from `from` reaches what is allowed.
    fn reaches(&self, from: i64, to: i64, pct: i64) -> Option<i64> {
        let left = self.allowed? - self.used;
        if self.dem.is_some() || pct == 0 {
            return None;
        }
        let at = from + (left + pct - 1).div_euclid(pct);
        (at <= to).then_some(at)
    }

    fn walk(&mut self, p: &Port, from: i64, to: i64) -> Vec<Row> {
        if self.allowed == Some(0) && self.dem.is_none() {
            self.dem = Some(from);
        }
        let mut rows = vec![];
        for x in pieces(p, from, to) {
            let own = x.own.map(|i| &p.own[i]);
            let by_hand = own.and_then(|o| o.pct);
            let late = |m: &Meter| m.once && m.dem.is_some();
            let pct = by_hand.unwrap_or(if late(self) { 100 } else { x.base });
            let why = own.and_then(|o| o.why.clone()).unwrap_or_else(|| {
                let first = x.lowest.iter().chain(&x.records).map(|i| &p.records[*i].why);
                first.into_iter().find(|w| !w.is_empty()).cloned().unwrap_or_default()
            });
            let row = |from: i64, to: i64, pct: i64, over: bool| Row {
                from,
                to,
                pct,
                own: by_hand.is_some(),
                split: own.filter(|o| o.pct.is_none() && o.from == from).map(|o| o.id.clone()),
                records: x.records.clone(),
                why: why.clone(),
                cause: if by_hand.is_some() { None } else { x.cause },
                holiday: if by_hand.is_some() { String::new() } else { x.holiday.clone() },
                used: (to - from) * pct,
                late: false,
                over,
                begins: None,
            };
            let over = by_hand.is_none() && late(self) && x.base < 100;
            if let Some(at) = self.reaches(x.from, x.to, pct) {
                self.dem = Some(at);
                if self.once && by_hand.is_none() && pct < 100 && at < x.to {
                    rows.push(row(x.from, at, pct, false));
                    rows.push(row(at, x.to, 100, true));
                    self.used += (at - x.from) * pct + (x.to - at) * 100;
                    continue;
                }
            }
            self.used += (x.to - x.from) * pct;
            rows.push(row(x.from, x.to, pct, over));
        }
        rows
    }
}

/// Marks the row in which demurrage begins and those after it.
fn mark(rows: &mut [&mut Row], dem: i64) {
    for r in rows.iter_mut() {
        r.late = r.from >= dem;
    }
    let n = rows.iter().position(|r| r.to > dem).or(rows.len().checked_sub(1));
    if let Some(n) = n {
        rows[n].begins = Some(dem);
    }
}

fn rounded(used: i64, round: &str) -> i64 {
    match round {
        "up" => (used + 5999).div_euclid(6000) * 6000,
        "down" => used.div_euclid(6000) * 6000,
        _ => used,
    }
}

fn allowed_auto(p: &Port, minute: &str) -> Option<i64> {
    let exact = Frac::new(p.qty? * i128::from(DAY), p.rate?);
    let n = match minute {
        "down" => exact.floor(),
        "half" => exact.round(),
        _ => exact.ceil(),
    };
    Some(n.min(ENDLESS) as i64 * 100)
}

// ---------- money

/// `n` days at the rate, in the smallest unit of the currency, half up.
pub fn price(days: Frac, rate: i128, digits: u32) -> i64 {
    (days * Frac::micro(rate) * Frac::new(10_i128.pow(digits), 1)).round().clamp(0, i128::from(i64::MAX) / 1000) as i64
}

fn by_tiers(days: Frac, tiers: &[Tier], rate: impl Fn(&Tier) -> Option<i128>, digits: u32) -> Option<i64> {
    let (mut left, mut sum) = (days, Frac::ZERO);
    for t in tiers {
        let part = t.days.map_or(left, |d| left.less(Frac::micro(d)));
        if part.positive() {
            sum = sum + part * Frac::micro(rate(t)?);
            left = left - part;
        }
    }
    Some(price(sum, 1_000_000, digits))
}

/// Kind, amount and rate for days over (above zero) or saved (below).
fn settle(case: &Case, days: Frac, dem: Option<i128>, des: Option<i128>) -> (Kind, Option<i64>, Option<i128>) {
    if days.is_zero() {
        return (Kind::Even, Some(0), None);
    }
    let (kind, rate) = if days.positive() { (Kind::Demurrage, dem) } else { (Kind::Despatch, des) };
    if case.tiers.is_empty() {
        return (kind, rate.map(|r| price(days.abs(), r, case.digits)), rate);
    }
    let of = |t: &Tier| if kind == Kind::Demurrage { t.dem } else { t.des };
    (kind, by_tiers(days.abs(), &case.tiers, of, case.digits), None)
}

pub fn days(cm: i64) -> Frac {
    Frac::new(i128::from(cm), i128::from(DAY_CM))
}

fn finish(case: &Case, sum: &mut Sum, dem: Option<i128>, des: Option<i128>) {
    let (Some(allowed), Some(used)) = (sum.allowed, sum.used) else { return };
    sum.left = Some(allowed - used);
    if sum.problem.is_some() {
        return;
    }
    let (kind, amount, rate) = settle(case, days(used - allowed), dem, des);
    (sum.kind, sum.amount, sum.rate) = (Some(kind), amount, rate);
    if amount.is_none() {
        sum.problem = Some("price");
    }
}

/// Demurrage less despatch: which of the two is left, and how much.
fn net(of: &[(Option<Kind>, Option<i64>)]) -> (i64, i64) {
    let sum = |kind: Kind| of.iter().filter(|(k, _)| *k == Some(kind)).filter_map(|(_, n)| *n).sum::<i64>();
    (sum(Kind::Demurrage), sum(Kind::Despatch))
}

fn side(n: i64) -> Kind {
    match n.signum() {
        1 => Kind::Demurrage,
        0 => Kind::Even,
        _ => Kind::Despatch,
    }
}

// ---------- ports, pools and the whole

/// What stands in the way of an amount, the first thing to put right first.
const PROBLEMS: [&str; 7] = ["rate", "end_before", "days", "order", "running", "start", "price"];

fn worst<'a>(sums: impl Iterator<Item = &'a Sum>) -> Option<&'static str> {
    sums.filter_map(|s| s.problem).min_by_key(|p| PROBLEMS.iter().position(|x| x == p))
}

/// Time used so far, of the ports that have begun.
fn known<'a>(sums: impl Iterator<Item = &'a Sum>) -> Option<i64> {
    sums.filter_map(|s| s.used).reduce(|a, b| a + b)
}

fn overlaps(p: &Port, from: i64, to: i64) -> Vec<Overlap> {
    // Work that counts in full does not compete with a stoppage.
    let clip = |r: &Rec| (r.from.max(from), r.to.min(to));
    let mut all: Vec<usize> = (0..p.records.len()).filter(|i| clip(&p.records[*i]).0 < clip(&p.records[*i]).1 && !(p.records[*i].kind == "work" && p.records[*i].pct == 100)).collect();
    all.sort_by_key(|i| (p.records[*i].from, *i));
    let mut out = vec![];
    for (n, a) in all.iter().enumerate() {
        for b in &all[n + 1..] {
            let (x, y) = (clip(&p.records[*a]), clip(&p.records[*b]));
            if y.0 >= x.1 || out.len() == OVERLAPS {
                break;
            }
            out.push(Overlap { from: y.0, to: x.1.min(y.1), a: *a, b: *b, pct: p.records[*a].pct.min(p.records[*b].pct) });
        }
    }
    out
}

/// The same rows seen as time taken off: all of it is what the stay is longer than the time used.
fn cuts(p: &Port, rows: &[Row]) -> Vec<Cut> {
    let mut taken: BTreeMap<usize, (i64, bool)> = BTreeMap::new();
    let mut out: Vec<Cut> = vec![];
    for r in rows {
        let lost = (r.to - r.from) * (100 - r.pct);
        let whole = |i: &&usize| p.records[**i].from <= r.from && p.records[**i].to >= r.to;
        let lowest = r.records.iter().filter(whole).min_by_key(|i| p.records[**i].pct).copied();
        let term = match r.cause {
            None => 100,
            Some(Cause::Worked) => p.uu,
            Some(_) => 0,
        };
        if let Some(i) = lowest.filter(|i| p.records[*i].pct < term || (r.own && p.records[*i].pct < 100)) {
            let t = taken.entry(i).or_default();
            *t = (t.0 + lost, true);
        } else if term < 100 || lost > 0 {
            let (why, pct) = if r.own { (r.why.clone(), r.pct) } else { (String::new(), term) };
            match out.last_mut() {
                Some(c) if c.to == r.from && c.cause == r.cause && c.holiday == r.holiday && c.pct == pct && c.why == why => {
                    c.to = r.to;
                    c.cut += lost;
                }
                _ => out.push(Cut { record: None, from: r.from, to: r.to, pct, why, cause: r.cause, holiday: r.holiday.clone(), cut: lost, used: true }),
            }
        }
    }
    out.extend(p.records.iter().enumerate().map(|(i, r)| {
        let (cut, used) = taken.get(&i).copied().unwrap_or_default();
        Cut { record: Some(i), from: r.from, to: r.to, pct: r.pct, why: r.why.clone(), cause: None, holiday: String::new(), cut, used }
    }));
    out.sort_by_key(|c| (c.from, c.record.is_none(), c.to));
    out
}

/// Whether something from `from` to `to` has no part in a stay, or no length.
pub fn outside(start: Option<i64>, end: Option<i64>, from: i64, to: i64) -> bool {
    from >= to || start.is_some_and(|s| to <= s || end.is_some_and(|e| from >= e))
}

struct Stay {
    from: i64,
    to: i64,
}

fn stay(case: &Case, p: &Port) -> (PortOut, Option<Stay>) {
    let auto = begin::auto(p);
    let start = p.start.or(auto.map(|a| a.0));
    let allowed_auto = allowed_auto(p, &case.minute);
    let mut out = PortOut { end: p.end, ..PortOut::default() };
    let s = &mut out.sum;
    s.allowed_auto = allowed_auto;
    s.allowed = p.hand.map(|m| m * 100).or(allowed_auto);
    s.start = start;
    s.start_auto = auto.map(|a| a.0);
    s.start_by = if p.start.is_some() { Some("hand") } else { auto.map(|a| a.1) };
    s.running = start.is_some() && p.end.is_none();
    if p.arrived.zip(p.nor).is_some_and(|(a, n)| a > n) {
        s.warn.push("arrived_after_nor");
    }
    if p.nor.zip(start).is_some_and(|(n, s)| n > s) {
        s.warn.push("nor_after_start");
    }
    let last = |s: i64| p.records.iter().filter(|r| r.from < r.to && r.to > s).map(|r| r.to).max();
    let upto = start.and_then(|s| p.end.or(last(s)));
    s.upto = upto.filter(|_| s.running);
    s.problem = match (start, upto) {
        (Some(s), Some(e)) if e < s => Some("end_before"),
        (Some(s), Some(e)) if e - s > MOST_DAYS * DAY => Some("days"),
        _ if s.allowed.is_none() => Some("rate"),
        (None, _) => Some("start"),
        _ if s.running => Some("running"),
        _ => None,
    };
    let there = start.filter(|_| !matches!(s.problem, Some("end_before" | "days"))).map(|from| Stay { from, to: upto.unwrap_or(from) });
    let spans = p.records.iter().map(|r| (r.from, r.to)).chain(p.own.iter().map(|r| (r.from, r.to)));
    out.out = spans.filter(|(from, to)| outside(start, p.end, *from, *to)).count();
    (out, there)
}

fn forecast(p: &Port, from: i64, before: &Meter) -> Option<i64> {
    let mut m = before.clone();
    m.walk(p, from, from + MOST_DAYS * DAY);
    m.dem
}

/// Counts `ports` against one allowance.
fn count(case: &Case, ports: &[usize], outs: &mut [PortOut], stays: &[Option<Stay>], allowed: Option<i64>) -> Sum {
    let mut m = Meter::new(allowed, case.once);
    let mut sum = Sum { allowed, ..Sum::default() };
    let mut ahead = true;
    for &i in ports {
        let Some(s) = &stays[i] else {
            ahead = false;
            continue;
        };
        let running = outs[i].sum.running;
        if running && ahead && m.dem.is_none() {
            sum.forecast = forecast(&case.ports[i], s.from, &m);
            outs[i].sum.forecast = sum.forecast;
        }
        ahead &= !running;
        let used = m.used;
        outs[i].rows = m.walk(&case.ports[i], s.from, s.to);
        outs[i].sum.used = Some(m.used - used);
        sum.start = sum.start.or(Some(s.from));
        sum.running |= running;
        sum.upto = outs[i].sum.upto.or(sum.upto);
    }
    let used = rounded(m.used, &case.round);
    sum.used = ports.iter().any(|i| stays[*i].is_some()).then_some(used);
    sum.dem_at = m.dem.filter(|_| m.used > allowed.unwrap_or(i64::MAX) && used > allowed.unwrap_or(i64::MAX));
    if let Some(dem) = sum.dem_at {
        sum.forecast = None;
        ports.iter().for_each(|i| outs[*i].sum.forecast = None);
        let mut rows: Vec<&mut Row> = vec![];
        for (i, o) in outs.iter_mut().enumerate() {
            if ports.contains(&i) {
                if o.sum.start.is_some_and(|s| s <= dem) && stays[i].as_ref().is_some_and(|s| dem <= s.to) {
                    o.sum.dem_at.get_or_insert(dem);
                }
                rows.extend(o.rows.iter_mut());
            }
        }
        mark(&mut rows, dem);
    }
    sum
}

fn warn(case: &Case, p: &Port, out: &mut PortOut) {
    if case.once && out.rows.iter().any(|r| r.late && r.own && r.pct < 100) {
        out.sum.warn.push("once_hand");
    }
    let worked = |r: &Row| matches!(r.cause, Some(Cause::Term | Cause::Holiday)) && r.records.iter().any(|i| p.records[*i].kind == "work");
    if p.uu == 0 && out.rows.iter().any(worked) {
        out.sum.warn.push("term_uncounted_worked");
    }
}

pub fn run(case: &Case) -> Settled {
    let (mut outs, stays): (Vec<PortOut>, Vec<Option<Stay>>) = case.ports.iter().map(|p| stay(case, p)).unzip();
    let mut pools = vec![];
    for pool in &case.pools {
        let ports: Vec<usize> = (0..outs.len()).filter(|i| case.ports[*i].pool.as_ref() == Some(&pool.id)).collect();
        if ports.is_empty() {
            continue;
        }
        let allowed = ports.iter().map(|i| outs[*i].sum.allowed).sum::<Option<i64>>();
        let rates = |i: &usize| (case.ports[*i].dem, case.ports[*i].des);
        let mixed = case.tiers.is_empty() && ports.iter().any(|i| rates(i) != rates(&ports[0]));
        let mut sum = if pool.reversible {
            let ends = |i: usize| stays[i].as_ref().map(|s| (s.from, s.to));
            let mut last = None;
            for &i in &ports {
                if ends(i).zip(last).is_some_and(|((from, _), last)| from < last) {
                    outs[i].sum.problem = Some("order");
                }
                last = ends(i).map(|e| e.1).max(last);
            }
            count(case, &ports, &mut outs, &stays, allowed)
        } else {
            for &i in &ports {
                alone(case, i, &mut outs, &stays);
            }
            let sums = || ports.iter().map(|i| &outs[*i].sum);
            Sum {
                allowed,
                used: known(sums()),
                start: sums().filter_map(|s| s.start).min(),
                running: sums().any(|s| s.running),
                ..Sum::default()
            }
        };
        sum.allowed_auto = ports.iter().map(|i| outs[*i].sum.allowed_auto).sum();
        sum.problem = worst(ports.iter().map(|i| &outs[*i].sum));
        finish(case, &mut sum, pool.dem, pool.des);
        for &i in &ports {
            let s = &mut outs[i].sum;
            s.left = s.allowed.zip(s.used).map(|(a, u)| a - u);
            // Money is settled for the pool, a port only shows its time.
            s.kind = s.left.filter(|_| s.problem.is_none()).map(|l| side(-l));
        }
        pools.push(PoolOut { sum, ports, reversible: pool.reversible, mixed });
    }
    for i in 0..outs.len() {
        if !pools.iter().any(|p| p.ports.contains(&i)) {
            alone(case, i, &mut outs, &stays);
            finish(case, &mut outs[i].sum, case.ports[i].dem, case.ports[i].des);
        }
    }
    for (p, out) in case.ports.iter().zip(&mut outs) {
        warn(case, p, out);
        out.cuts = cuts(p, &out.rows);
        if let (Some(from), Some(to)) = (out.rows.first().map(|r| r.from), out.rows.last().map(|r| r.to)) {
            out.overlaps = overlaps(p, from, to);
        }
    }
    let total = total(case, &outs, &pools);
    Settled { ports: outs, pools, total }
}

/// A port with an allowance of its own.
fn alone(case: &Case, i: usize, outs: &mut [PortOut], stays: &[Option<Stay>]) {
    let allowed = outs[i].sum.allowed;
    let sum = count(case, &[i], outs, stays, allowed);
    let s = &mut outs[i].sum;
    (s.used, s.dem_at, s.forecast) = (sum.used, sum.dem_at, sum.forecast);
}

/// The ports without a pool and the pools: each is settled by itself.
pub fn units<'a>(ports: &'a [PortOut], pools: &'a [PoolOut]) -> Vec<&'a Sum> {
    let alone = ports.iter().enumerate().filter(|(i, _)| !pools.iter().any(|p| p.ports.contains(i))).map(|(_, p)| &p.sum);
    alone.chain(pools.iter().map(|p| &p.sum)).collect()
}

fn total(case: &Case, ports: &[PortOut], pools: &[PoolOut]) -> Total {
    let units = units(ports, pools);
    let (dem, des) = net(&units.iter().map(|u| (u.kind, u.amount)).collect::<Vec<_>>());
    let only = |f: fn(&Sum) -> Option<i64>| units.iter().filter_map(|u| f(u)).min();
    let mut t = Total { dem, des, ..Total::default() };
    let s = &mut t.sum;
    s.allowed = units.iter().map(|u| u.allowed).sum();
    s.allowed_auto = units.iter().map(|u| u.allowed_auto).sum();
    s.used = known(units.iter().copied());
    s.left = s.allowed.zip(s.used).map(|(a, u)| a - u);
    s.start = only(|u| u.start);
    s.dem_at = only(|u| u.dem_at);
    s.forecast = ports.iter().filter_map(|p| p.sum.forecast).min();
    s.running = units.iter().any(|u| u.running);
    s.upto = units.iter().filter_map(|u| u.upto).max();
    s.problem = worst(units.iter().copied());
    if let [one] = units[..] {
        s.rate = one.rate;
    }
    let unit = |n: i128| price(Frac::new(n.abs(), 1), 1, case.digits) * n.signum() as i64;
    t.agreed = case.agreed.map(unit);
    if t.sum.problem.is_some() {
        return t;
    }
    let net = dem - des;
    let cap = case.cap.map(unit).filter(|c| net > *c && net > 0);
    let last = cap.unwrap_or(net);
    t.uncapped = cap.map(|_| net);
    // At a rate of zero the one unit there is still tells the side.
    t.sum.kind = if units.len() == 1 { units[0].kind } else { Some(side(net)) };
    t.sum.amount = Some(last.abs());
    t.gap = t.agreed.map(|a| a - last);
    t
}

// ---------- the estimate, before the ship is there

#[derive(Debug, Clone, Default)]
pub struct Estimate {
    pub allowed: Option<Frac>,
    pub actual: Option<Frac>,
    pub holidays: Option<Frac>,
    pub saved: Option<Frac>,
    pub kind: Option<Kind>,
    pub amount: Option<i64>,
    pub idle: Option<Frac>,
    pub stay: Option<Frac>,
    pub problem: Option<&'static str>,
}

/// Holidays in the stay. None for the term under which all time counts.
pub fn est_holidays(p: &Port, actual: Frac) -> Frac {
    match (p.key.as_str(), p.est.by_const) {
        ("shinc", _) => Frac::ZERO,
        (_, true) => actual * Frac::micro(p.est.per_week) * Frac::new(1, 7),
        _ => Frac::micro(p.est.holidays),
    }
}

pub fn est_actual(p: &Port) -> Option<Frac> {
    Some(Frac::new(p.qty?, p.est.rate?))
}

fn money_of(case: &Case, e: &mut Estimate, dem: Option<i128>, des: Option<i128>) {
    let Some(saved) = e.saved else { return };
    let (kind, amount, _) = settle(case, Frac::ZERO - saved, dem, des);
    (e.kind, e.amount) = (Some(kind), amount);
    e.problem = amount.is_none().then_some("price");
}

fn est_port(p: &Port) -> Estimate {
    // Kept to a trillionth of a day: exact fractions of many ports would outgrow the integers.
    let allowed = p.hand.map(|m| Frac::new(i128::from(m), i128::from(DAY))).or_else(|| Some(Frac::new(p.qty?, p.rate?))).map(Frac::fine);
    let actual = est_actual(p).map(Frac::fine);
    let mut e = Estimate { allowed, actual, problem: Some("rate"), ..Estimate::default() };
    let (Some(allowed), Some(actual)) = (allowed, actual) else { return e };
    if allowed.floor().max(actual.floor()) > LONGEST {
        e.problem = Some("days");
        return e;
    }
    let holidays = est_holidays(p, actual);
    let worked = if p.key == "shinc" { Frac::ZERO } else { Frac::micro(p.est.worked) };
    let idle = holidays - worked + Frac::micro(p.est.margin);
    e.holidays = Some(holidays);
    e.saved = Some(allowed - actual + Frac::micro(p.est.uncounted) + worked * Frac::new(i128::from(100 - p.uu), 100));
    e.idle = Some(idle);
    e.stay = Some(actual + idle);
    e.problem = None;
    e
}

fn est_sum<'a>(all: impl Iterator<Item = &'a Estimate> + Clone) -> Estimate {
    let sum = |f: fn(&Estimate) -> Option<Frac>| all.clone().map(f).try_fold(Frac::ZERO, |a, b| Some(a + b?));
    Estimate {
        allowed: sum(|e| e.allowed),
        actual: sum(|e| e.actual),
        holidays: sum(|e| e.holidays),
        saved: sum(|e| e.saved),
        idle: sum(|e| e.idle),
        stay: sum(|e| e.stay),
        problem: all.clone().find_map(|e| e.problem),
        ..Estimate::default()
    }
}

pub struct Estimates {
    pub ports: Vec<Estimate>,
    pub pools: Vec<Estimate>,
    pub total: Estimate,
}

pub fn estimate(case: &Case) -> Estimates {
    let bare: Vec<Estimate> = case.ports.iter().map(est_port).collect();
    let mut units = vec![];
    let mut pools = vec![];
    for pool in &case.pools {
        let mut e = est_sum(case.ports.iter().zip(&bare).filter(|(p, _)| p.pool.as_ref() == Some(&pool.id)).map(|(_, e)| e));
        money_of(case, &mut e, pool.dem, pool.des);
        units.push(e.clone());
        pools.push(e);
    }
    let mut ports = bare;
    for (p, e) in case.ports.iter().zip(&mut ports) {
        // A group has one rate, and its ports are shown at that one.
        let (dem, des) = case.pools.iter().find(|g| p.pool.as_ref() == Some(&g.id)).map_or((p.dem, p.des), |g| (g.dem, g.des));
        money_of(case, e, dem, des);
        if p.pool.is_none() {
            units.push(e.clone());
        }
    }
    let mut total = est_sum(units.iter());
    if total.problem.is_none() {
        let (dem, des) = net(&units.iter().map(|u| (u.kind, u.amount)).collect::<Vec<_>>());
        total.kind = Some(side(dem - des));
        total.amount = Some((dem - des).abs());
    }
    Estimates { ports, pools, total }
}
