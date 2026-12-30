//! The limits: which quarter hours of work break a rule, which of those an exception allows, and until when a person may work.
//! Nothing here reads or keeps anything.
use crate::time::{CELLS, Day, weekday};
use std::hash::Hash;

pub type Spans = Vec<(i32, i32)>;
const D: usize = CELLS as usize;
pub const WEEK: usize = D * 7;
const THREE_DAYS: usize = D * 3;

// ---------- spans ----------

/// In order, with what overlaps or touches made one.
pub fn join(a: &[(i32, i32)]) -> Spans {
    let mut all: Spans = a.iter().copied().filter(|(from, to)| to > from).collect();
    all.sort_unstable();
    let mut out: Spans = vec![];
    for (from, to) in all {
        match out.last_mut() {
            Some(last) if from <= last.1 => last.1 = last.1.max(to),
            _ => out.push((from, to)),
        }
    }
    out
}

pub fn add(a: &[(i32, i32)], b: &[(i32, i32)]) -> Spans {
    join(&[a, b].concat())
}

/// What of `a` is outside `b`.
pub fn cut(a: &[(i32, i32)], b: &[(i32, i32)]) -> Spans {
    let b = join(b);
    let mut out = vec![];
    for (mut from, to) in join(a) {
        for &(x, y) in &b {
            if x >= to || y <= from {
                continue;
            }
            if x > from {
                out.push((from, x));
            }
            from = from.max(y);
        }
        if to > from {
            out.push((from, to));
        }
    }
    out
}

/// What `a` and `b` share.
pub fn common(a: &[(i32, i32)], b: &[(i32, i32)]) -> Spans {
    cut(a, &cut(a, b))
}

pub fn sum(a: &[(i32, i32)]) -> i32 {
    a.iter().map(|(from, to)| to - from).sum()
}

/// Of a day's cells, the runs where `on` holds.
pub fn runs(n: usize, on: impl Fn(usize) -> bool) -> Spans {
    let (mut out, mut from) = (vec![], None);
    for i in 0..=n {
        match (i < n && on(i), from) {
            (true, None) => from = Some(i),
            (false, Some(f)) => {
                out.push((f as i32, i as i32));
                from = None;
            }
            _ => {}
        }
    }
    out
}

pub fn paint(cells: &mut [bool], spans: &[(i32, i32)]) {
    for (from, to) in spans {
        let (from, to) = ((*from).max(0) as usize, (*to).max(0) as usize);
        let end = to.min(cells.len());
        if from < end {
            cells[from..end].fill(true);
        }
    }
}

// ---------- rules ----------

/// Limits in cells.
#[derive(Debug, Clone, PartialEq, Hash)]
pub struct Rule {
    pub id: i64,
    pub key: Option<String>,
    pub name: String,
    pub about: String,
    /// Limits the least rest, or else the most work.
    pub rest: bool,
    pub cont: Option<i32>,
    pub day: Option<i32>,
    pub week: Option<i32>,
    pub split: Option<i32>,
    pub opa: bool,
    pub opa_day: i32,
    pub opa_three: i32,
    pub ex_day: bool,
    pub ex_week: bool,
    pub rev: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Cont,
    Rest24,
    Split,
    Rest7,
    Work24,
    Work7,
    Opa24,
    Opa72,
}
pub const KINDS: [Kind; 8] = [Kind::Cont, Kind::Rest24, Kind::Split, Kind::Rest7, Kind::Work24, Kind::Work7, Kind::Opa24, Kind::Opa72];

impl Kind {
    pub fn id(self) -> &'static str {
        match self {
            Kind::Cont => "cont",
            Kind::Rest24 => "rest24",
            Kind::Split => "split",
            Kind::Rest7 => "rest7",
            Kind::Work24 => "work24",
            Kind::Work7 => "work7",
            Kind::Opa24 => "opa24",
            Kind::Opa72 => "opa72",
        }
    }
    /// Its number is a rest that is too short, not work that is too long.
    pub fn is_rest(self) -> bool {
        matches!(self, Kind::Cont | Kind::Rest24 | Kind::Split | Kind::Rest7)
    }
    pub fn limit(self, r: &Rule) -> i32 {
        match self {
            Kind::Cont => r.cont.unwrap_or(0),
            Kind::Rest24 | Kind::Work24 => r.day.unwrap_or(0),
            Kind::Split => r.split.unwrap_or(0),
            Kind::Rest7 | Kind::Work7 => r.week.unwrap_or(0),
            Kind::Opa24 => r.opa_day,
            Kind::Opa72 => r.opa_three,
        }
    }
}

/// What the windows that end with one cell hold.
struct Look {
    /// The three longest rests of the last 24 hours.
    top: [i32; 3],
    /// Rests of an hour or more.
    hours: i32,
    work_day: i32,
    work_three: i32,
    work_week: i32,
}

impl Look {
    fn value(&self, k: Kind) -> i32 {
        match k {
            Kind::Cont => self.top[0],
            Kind::Rest24 => CELLS - self.work_day,
            Kind::Split => self.top[0] + self.top[1],
            Kind::Rest7 => WEEK as i32 - self.work_week,
            Kind::Work24 | Kind::Opa24 => self.work_day,
            Kind::Work7 => self.work_week,
            Kind::Opa72 => self.work_three,
        }
    }

    fn breaks(&self, r: &Rule) -> [bool; 8] {
        let over = |k: Kind| if k.is_rest() { self.value(k) < k.limit(r) } else { self.value(k) > k.limit(r) };
        let mut out = [false; 8];
        out[Kind::Cont as usize] = r.cont.is_some() && over(Kind::Cont);
        let day = if r.rest { Kind::Rest24 } else { Kind::Work24 };
        out[day as usize] = r.day.is_some() && over(day);
        // The pieces are looked at only where the sums they are made of are right.
        let skip = out[day as usize] || (r.rest && out[Kind::Cont as usize]);
        out[Kind::Split as usize] = r.split.is_some() && !skip && over(Kind::Split);
        let week = if r.rest { Kind::Rest7 } else { Kind::Work7 };
        out[week as usize] = r.week.is_some() && over(week);
        out[Kind::Opa24 as usize] = r.opa && over(Kind::Opa24);
        out[Kind::Opa72 as usize] = r.opa && over(Kind::Opa72);
        out
    }
}

/// Walks along the cells, keeping the sums of the windows. What is before the first cell is rest.
struct Walk<'a> {
    cells: &'a [bool],
    at: usize,
    sums: [i32; 2],
    /// The work of the last 24 hours, the newest cell in the lowest bit.
    last: u128,
}

impl<'a> Walk<'a> {
    /// The next `look` is at `from`.
    fn new(cells: &'a [bool], from: usize) -> Self {
        let sum = |n: usize| cells[from.saturating_sub(n)..from].iter().filter(|c| **c).count() as i32;
        let last = cells[from.saturating_sub(D)..from].iter().fold(0, |w, c| w << 1 | *c as u128);
        Walk { cells, at: from, sums: [sum(THREE_DAYS), sum(WEEK)], last }
    }

    /// Its rests are only looked for where there is work.
    fn look(&mut self) -> Look {
        const ALL: u128 = (1 << D) - 1;
        let p = self.at;
        self.at += 1;
        for (n, sum) in [THREE_DAYS, WEEK].into_iter().zip(&mut self.sums) {
            *sum += self.cells[p] as i32 - (p >= n && self.cells[p.wrapping_sub(n)]) as i32;
        }
        self.last = (self.last << 1 | self.cells[p] as u128) & ALL;
        let (mut top, mut hours) = ([0; 3], 0);
        let mut rest = if self.cells[p] { !self.last & ALL } else { 0 };
        while rest != 0 {
            rest >>= rest.trailing_zeros();
            let run = rest.trailing_ones() as i32;
            rest >>= run;
            hours += (run >= 4) as i32;
            if run > top[0] {
                top = [run, top[0], top[1]];
            } else if run > top[1] {
                top = [top[0], run, top[1]];
            } else {
                top[2] = top[2].max(run);
            }
        }
        Look { top, hours, work_day: self.last.count_ones() as i32, work_three: self.sums[0], work_week: self.sums[1] }
    }
}

// ---------- one day ----------

#[derive(Debug, Clone, PartialEq, Hash)]
pub struct Issue {
    pub kind: Kind,
    pub from: i32,
    pub to: i32,
    /// An exception allows it.
    pub amber: bool,
    pub limit: i32,
    /// The least rest or the most work anywhere in it.
    pub worst: i32,
    /// An exception would have allowed it, had it not been used up.
    pub used: bool,
    /// The work of this day alone would be fine.
    pub carried: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DayCheck {
    pub issues: Vec<Issue>,
    pub red: Spans,
    pub amber: Spans,
}

/// What an exception says about a cell that breaks a limit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Ex {
    #[default]
    No,
    Allowed,
    Used,
}
/// For each cell of a day: the split of rest, and the seven days.
pub type DayEx = Vec<(Ex, Ex)>;

/// Checks the last 96 of `cells`, which hold that day and the seven before it.
pub fn check(cells: &[bool], r: &Rule, ex: Option<&DayEx>) -> DayCheck {
    let base = cells.len() - D;
    if !cells[base..].contains(&true) {
        return DayCheck::default();
    }
    let mut walk = Walk::new(cells, base);
    let looks: Vec<Look> = (0..D).map(|_| walk.look()).collect();
    let marks = |cells: &[bool], looks: &[Look]| -> Vec<[bool; 8]> { looks.iter().enumerate().map(|(i, l)| if cells[i] { l.breaks(r) } else { [false; 8] }).collect() };
    let broken = marks(&cells[base..], &looks);
    if !broken.iter().any(|b| b.contains(&true)) {
        return DayCheck::default();
    }
    let mut alone = Walk::new(&cells[base..], 0);
    let own: Vec<Look> = (0..D).map(|_| alone.look()).collect();
    let own = marks(&cells[base..], &own);
    let mut issues = vec![];
    let ex_of = |i: usize, k: Kind| match (ex, k) {
        (Some(e), Kind::Split) => e[i].0,
        (Some(e), Kind::Rest7) => e[i].1,
        _ => Ex::No,
    };
    for k in KINDS {
        for state in [Ex::No, Ex::Allowed, Ex::Used] {
            for (from, to) in runs(D, |i| broken[i][k as usize] && ex_of(i, k) == state) {
                let cells = from as usize..to as usize;
                let values = looks[cells.clone()].iter().map(|l| l.value(k));
                let worst = if k.is_rest() { values.min() } else { values.max() }.unwrap_or(0);
                let carried = !own[cells].iter().any(|b| b[k as usize]);
                issues.push(Issue { kind: k, from, to, amber: state == Ex::Allowed, limit: k.limit(r), worst, used: state == Ex::Used, carried });
            }
        }
    }
    let of = |amber: bool| join(&issues.iter().filter(|i| i.amber == amber).map(|i| (i.from, i.to)).collect::<Vec<_>>());
    let red = of(false);
    DayCheck { amber: cut(&of(true), &red), red, issues }
}

/// The least rest in any 24 hours and any 7 days that end on the last day of `cells`.
pub fn least_rest(cells: &[bool]) -> (i32, i32) {
    let base = cells.len() - D;
    let mut walk = Walk::new(cells, base);
    (0..D).map(|_| walk.look()).fold((CELLS, WEEK as i32), |(d, w), l| (d.min(CELLS - l.work_day), w.min(WEEK as i32 - l.work_week)))
}

// ---------- exceptions ----------

/// Which breaks the two exceptions allow. `cells` begin on `first`, the day the assignment begins: what is allowed depends on
/// what was used before. `rule(day)` is the rule of a day.
pub fn exceptions<'r>(cells: &[bool], first: Day, rule: impl Fn(Day) -> &'r Rule) -> Vec<DayEx> {
    let days = cells.len() / D;
    let mut out = vec![vec![(Ex::No, Ex::No); D]; days];
    let mut walk = Walk::new(cells, 0);
    let mut split = vec![false; cells.len()];
    // Weeks begin on Sunday.
    let sunday = |d: Day| d - (weekday(d) as i32 + 1) % 7;
    let week_of = |d: Day| ((sunday(d) - sunday(first)) / 7) as usize;
    let mut weeks: Vec<Option<bool>> = vec![None; week_of(first + days as i32) + 1];
    for (d, marks) in out.iter_mut().enumerate() {
        let r = rule(first + d as i32);
        for (i, mark) in marks.iter_mut().enumerate() {
            let p = d * D + i;
            let l = walk.look();
            if !cells[p] || !(r.ex_day || r.ex_week) {
                continue;
            }
            let broken = l.breaks(r);
            split[p] = r.ex_day && broken[Kind::Split as usize] && l.hours >= 3 && l.top.iter().sum::<i32>() >= 40;
            if r.ex_week && broken[Kind::Rest7 as usize] && l.value(Kind::Rest7) >= 280 {
                let w = week_of(first + d as i32);
                let ok = match weeks[w] {
                    Some(ok) => ok,
                    None => {
                        let ok = week_allowed(&weeks[..w]);
                        weeks[w] = Some(ok);
                        ok
                    }
                };
                mark.1 = if ok { Ex::Allowed } else { Ex::Used };
            }
        }
    }
    let mut used = vec![false; cells.len()];
    for (from, to) in runs(cells.len(), |i| split[i]) {
        let (from, to) = (from as usize, to as usize);
        let (mut n, mut p) = (0, to as i64 - 1);
        while p >= from as i64 - WEEK as i64 && p >= 0 {
            let q = p as usize;
            if (from..to).contains(&q) || used[q] {
                n += 1;
                p -= D as i64;
            } else {
                p -= 1;
            }
        }
        if n <= 2 {
            used[from..to].fill(true);
        }
        for q in from..to {
            out[q / D][q % D].0 = if n <= 2 { Ex::Allowed } else { Ex::Used };
        }
    }
    out
}

/// Two weeks in a row at most, and then twice as many weeks without.
fn week_allowed(before: &[Option<bool>]) -> bool {
    let used = |w: &Option<bool>| *w == Some(true);
    if before.iter().rev().take(3).filter(|w| used(w)).count() >= 2 {
        return false;
    }
    let gap = before.iter().rev().take_while(|w| !used(w)).count();
    let run = before.iter().rev().skip(gap).take_while(|w| used(w)).count();
    run == 0 || gap == 0 || gap >= run * 2
}

// ---------- until when ----------

/// `cells` end where the next quarter hour begins. How many cells of work in a row break nothing, at most a week of them.
pub fn work_left(cells: &[bool], r: &Rule) -> Option<i32> {
    ahead(cells, r, true)
}

/// How many cells of rest until one cell of work breaks nothing.
pub fn rest_left(cells: &[bool], r: &Rule) -> Option<i32> {
    ahead(cells, r, false)
}

fn ahead(cells: &[bool], r: &Rule, work: bool) -> Option<i32> {
    let start = cells.len();
    let mut line = cells.to_vec();
    for n in 0..=WEEK as i32 {
        line.push(true);
        let broken = Walk::new(&line, start + n as usize).look().breaks(r).contains(&true);
        if broken == work {
            return Some(n);
        }
        line[start + n as usize] = work;
    }
    None
}
