//! Every figure of one day, worked out from what was written up to that day. The day itself counts.
use crate::coop::{Data, Kind, Member};
use crate::day;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// One member on one day.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Standing {
    pub is_in: bool,
    /// The first join of all, even when it is after the day.
    pub joined: Option<String>,
    pub left: Option<String>,
    pub shares: i64,
    /// Shares given back so far.
    pub reduced: i64,
    /// Share money linked from deposits.
    pub linked: i64,
    pub paid: i64,
    pub closed: i64,
    pub book: i64,
}

impl Standing {
    pub fn confirmed(&self) -> i64 {
        self.linked - self.closed
    }

    pub fn gap(&self) -> i64 {
        self.confirmed() - self.book
    }

    /// Money short of what the register says, as a positive number.
    pub fn short(&self) -> i64 {
        (-self.gap()).max(0)
    }

    /// Money still to be given back for shares reduced.
    pub fn pending(&self, unit: i64) -> i64 {
        self.gap().max(0).min((self.reduced * unit - self.closed).max(0))
    }

    pub fn state(&self, unit: i64, due: Option<&str>, at: &str) -> &'static str {
        let (gap, pending) = (self.gap(), self.pending(unit));
        if gap == 0 {
            "ok"
        } else if gap == pending {
            "pending"
        } else if self.confirmed() < 0 {
            "over"
        } else if gap < pending {
            if due.is_some_and(|d| d >= at) { "paying" } else { "less" }
        } else {
            "more"
        }
    }

    pub fn status(&self) -> &'static str {
        if self.is_in { "in" } else { "out" }
    }
}

/// States counted as a difference to look into.
pub fn is_gap(state: &str) -> bool {
    matches!(state, "over" | "less" | "more")
}

pub struct Book {
    pub at: String,
    pub unit: i64,
    of: BTreeMap<i64, Standing>,
}

impl Book {
    pub fn new(data: &Data, at: &str) -> Self {
        let unit = data.unit();
        let mut of: BTreeMap<i64, Standing> = data.members.keys().map(|id| (*id, Standing::default())).collect();
        for (id, list) in data.histories() {
            let Some(s) = of.get_mut(&id) else { continue };
            s.joined = list.iter().find(|c| c.kind == Kind::Join).map(|c| c.date.clone());
            for c in list.iter().filter(|c| c.date.as_str() <= at) {
                match c.kind {
                    Kind::Join => (s.is_in, s.left, s.shares) = (true, None, c.shares),
                    Kind::Add => s.shares += c.shares,
                    Kind::Reduce => (s.shares, s.reduced) = (s.shares - c.shares, s.reduced + c.shares),
                    Kind::Leave => (s.is_in, s.left, s.reduced, s.shares) = (false, Some(c.date.clone()), s.reduced + s.shares, 0),
                }
            }
        }
        for d in data.deposits.values().filter(|d| d.date.as_str() <= at) {
            for p in d.parts.iter().filter(|p| p.kind == "share") {
                if let Some(s) = p.member.and_then(|m| of.get_mut(&m)) {
                    s.linked += p.amount;
                }
            }
        }
        for r in data.refunds.values().filter(|r| r.date.as_str() <= at) {
            if let Some(s) = of.get_mut(&r.member) {
                s.paid += r.paid;
                s.closed += r.closed;
            }
        }
        of.values_mut().for_each(|s| s.book = s.shares * unit);
        Book { at: at.into(), unit, of }
    }

    pub fn get(&self, id: i64) -> &Standing {
        static NOBODY: std::sync::LazyLock<Standing> = std::sync::LazyLock::new(Standing::default);
        self.of.get(&id).unwrap_or(&NOBODY)
    }

    pub fn state(&self, m: &Member) -> &'static str {
        self.get(m.id).state(self.unit, m.due.as_deref(), &self.at)
    }

    pub fn everyone(&self) -> impl Iterator<Item = &Standing> {
        self.of.values()
    }

    /// Members, shares and share capital of the day.
    pub fn totals(&self) -> (i64, i64, i64) {
        let all = self.everyone().filter(|s| s.is_in);
        all.fold((0, 0, 0), |(n, shares, book), s| (n + 1, shares + s.shares, book + s.book))
    }

    /// What percent of all shares a member holds, rounded up. Only when it is over 30.
    pub fn over_thirty(&self, id: i64) -> Option<i64> {
        let (part, all) = (self.get(id).shares * 100, self.totals().1);
        (all > 0 && part > all * 30).then(|| (part + all - 1) / all)
    }

    pub fn gap_counts(&self, data: &Data) -> Value {
        let (mut gap, mut pending, mut paying) = (0, 0, 0);
        for m in data.members.values() {
            match self.state(m) {
                "pending" => pending += 1,
                "paying" => paying += 1,
                s if is_gap(s) => gap += 1,
                _ => {}
            }
        }
        json!({ "gap": gap, "pending": pending, "paying": paying })
    }
}

/// How the money that came in divides, and what it must add up to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Check {
    pub total: i64,
    pub count: i64,
    pub ok: (i64, i64),
    pub held: (i64, i64),
    pub out: (i64, i64),
    pub paid: i64,
    pub closed: i64,
}

impl Check {
    pub fn new(data: &Data, at: &str) -> Self {
        let mut c = Check::default();
        for d in data.deposits.values().filter(|d| d.date.as_str() <= at) {
            c.total += d.amount;
            c.count += 1;
            match d.state() {
                "held" => c.held = (c.held.0 + 1, c.held.1 + d.amount),
                state => {
                    if state == "ok" { c.ok.0 += 1 } else { c.out.0 += 1 }
                    for p in &d.parts {
                        if p.kind == "share" { c.ok.1 += p.amount } else { c.out.1 += p.amount }
                    }
                }
            }
        }
        for r in data.refunds.values().filter(|r| r.date.as_str() <= at) {
            c.paid += r.paid;
            c.closed += r.closed;
        }
        c
    }

    pub fn confirmed(&self) -> i64 {
        self.ok.1 - self.closed
    }

    pub fn stake(&self) -> i64 {
        self.closed - self.paid
    }

    pub fn holds(&self) -> bool {
        self.confirmed() + self.held.1 + self.out.1 == self.total - self.paid - self.stake()
    }

    pub fn json(&self) -> Value {
        let part = |(n, amount): (i64, i64)| json!({ "n": n, "amount": amount });
        json!({ "total": self.total, "count": self.count, "ok": part(self.ok), "held": part(self.held), "out": part(self.out),
            "confirmed": self.confirmed(), "paid": self.paid, "stake": self.stake() })
    }
}

/// What moved between two days, both counted. An empty `from` is the beginning.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Move {
    pub open: i64,
    pub up: i64,
    pub down: i64,
    pub joined: i64,
    pub left: i64,
    pub lines: Vec<(String, Kind, i64)>,
}

impl Move {
    pub fn close(&self) -> i64 {
        self.open + self.up - self.down
    }
}

pub fn moves(data: &Data, from: &str, to: &str) -> BTreeMap<i64, Move> {
    let mut all = BTreeMap::new();
    for (id, list) in data.histories() {
        let mut m = Move::default();
        let mut shares = 0;
        for c in list.iter().filter(|c| c.date.as_str() <= to) {
            let delta = delta(c.kind, c.shares, shares);
            shares += delta;
            if c.date.as_str() < from {
                m.open += delta;
                continue;
            }
            m.up += delta.max(0);
            m.down += (-delta).max(0);
            m.joined += i64::from(c.kind == Kind::Join);
            m.left += i64::from(c.kind == Kind::Leave);
            m.lines.push((c.date.clone(), c.kind, delta));
        }
        all.insert(id, m);
    }
    all
}

/// How a change moves the shares held before it.
pub fn delta(kind: Kind, n: i64, held: i64) -> i64 {
    match kind {
        Kind::Join | Kind::Add => n,
        Kind::Reduce => -n,
        Kind::Leave => -held,
    }
}

/// `joins` by month (12) or year (5), and the net change of share capital by month.
pub fn series(data: &Data, to: &str, by_year: bool) -> (Value, Value) {
    let months = day::months(to, 12);
    let spans: Vec<String> = if by_year {
        let year: i32 = to[..4].parse().unwrap_or(0);
        (year - 4..=year).map(|y| format!("{y:04}")).collect()
    } else {
        months.clone()
    };
    let mut joins: BTreeMap<&str, i64> = spans.iter().map(|s| (s.as_str(), 0)).collect();
    let mut net: BTreeMap<&str, i64> = months.iter().map(|s| (s.as_str(), 0)).collect();
    for list in data.histories().values() {
        let mut shares = 0;
        for c in list.iter().filter(|c| c.date.as_str() <= to) {
            let delta = delta(c.kind, c.shares, shares);
            shares += delta;
            if let Some(n) = net.get_mut(&c.date[..7]) {
                *n += delta * data.unit();
            }
            if c.kind == Kind::Join
                && let Some(n) = joins.get_mut(&c.date[..if by_year { 4 } else { 7 }])
            {
                *n += 1;
            }
        }
    }
    let joins: Vec<Value> = joins.iter().map(|(at, n)| json!({ "at": at, "n": n })).collect();
    let net: Vec<Value> = net.iter().map(|(at, n)| json!({ "at": at, "amount": n })).collect();
    (json!(joins), json!(net))
}
