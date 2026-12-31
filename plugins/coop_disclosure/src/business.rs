//! The tables of the main business and the 40 % rule (Act art. 93, Enforcement Rule art. 18).
use crate::items::{APPROVED, BOOK, Item, RESULT};

pub const TYPES: [&str; 5] = ["local", "service", "jobs", "entrusted", "benefit"];

/// The first one is the default.
pub fn bases(kind: &str) -> &'static [&'static str] {
    match kind {
        "local" | "benefit" => &["cost", "people", "hours", "times"],
        "service" => &["people", "hours", "times"],
        "jobs" => &["wages", "heads"],
        _ => &["cost"],
    }
}
pub fn is_money(basis: &str) -> bool {
    matches!(basis, "cost" | "wages")
}
/// Two rows that are always there: the vulnerable and the others.
pub fn is_fixed(kind: &str) -> bool {
    matches!(kind, "service" | "jobs")
}

pub fn items(id: i64, kind: &str, basis: &str) -> [Item; 2] {
    let entrusted = kind == "entrusted";
    let of = |part: &str, sides, check| Item { key: format!("biz.{id}.{part}"), group: "business", money: is_money(basis), sides, need: true, parts: &[], check };
    [of("plan", &[APPROVED, RESULT], false), of("done", if entrusted { &[BOOK, RESULT] } else { &[RESULT] }, entrusted)]
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Sum {
    pub main: i64,
    pub other: i64,
    /// Rows without a number: no ratio is given then.
    pub blank: Vec<i64>,
    pub rows: usize,
}

impl Sum {
    /// `(id, main, value)`
    pub fn of(rows: &[(i64, bool, Option<i64>)]) -> Self {
        let mut s = Sum { rows: rows.len(), ..Sum::default() };
        for (id, main, value) in rows {
            match value {
                None => s.blank.push(*id),
                Some(v) if *main => s.main += v,
                Some(v) => s.other += v,
            }
        }
        s
    }
    pub fn total(&self) -> i64 {
        self.main + self.other
    }
    fn full(&self) -> bool {
        self.rows > 0 && self.blank.is_empty()
    }
    pub fn nothing(&self) -> bool {
        self.full() && self.total() == 0
    }
    fn counts(&self) -> bool {
        self.full() && self.total() > 0
    }
    /// Cut off, not rounded: what is shown as 40 % never falls short of it.
    pub fn tenths(&self) -> Option<i64> {
        self.counts().then(|| (i128::from(self.main) * 1000 / i128::from(self.total())) as i64)
    }
    pub fn ok(&self) -> Option<bool> {
        enough(std::slice::from_ref(self))
    }
}

fn gcd(a: i128, b: i128) -> i128 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Whether the shares of all types together reach 40 %. None when one of them has no share.
pub fn enough(sums: &[Sum]) -> Option<bool> {
    if sums.is_empty() || !sums.iter().all(Sum::counts) {
        return None;
    }
    let exact = sums.iter().try_fold((0i128, 1i128), |(n, d), s| {
        let (a, b) = (i128::from(s.main), i128::from(s.total()));
        let num = n.checked_mul(b)?.checked_add(a.checked_mul(d)?)?;
        let den = d.checked_mul(b)?;
        let g = gcd(num, den).max(1);
        Some((num / g, den / g))
    });
    let exact = exact.and_then(|(n, d)| Some(n.checked_mul(5)? >= d.checked_mul(2)?));
    Some(exact.unwrap_or_else(|| sums.iter().map(|s| s.main as f64 / s.total() as f64).sum::<f64>() >= 0.4))
}
