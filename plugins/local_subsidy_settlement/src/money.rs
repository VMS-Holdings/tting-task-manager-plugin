//! The arithmetic of the settlement: whole won, multiplied in 128 bits. No storage and no texts here.
use chrono::{Datelike, Duration, Months, NaiveDate};
use std::array::from_fn;

/// Province, city or county, own share.
pub type A = [i64; 3];
/// The largest single amount a person can write.
pub const MOST: i64 = 999_999_999_999;
/// From this much subsidy on the report may have to be audited.
const AUDIT: i64 = 300_000_000;

pub fn sum(a: &[i64]) -> i64 {
    a.iter().sum()
}

pub fn add(a: A, b: A) -> A {
    from_fn(|n| a[n] + b[n])
}

pub fn sub(a: A, b: A) -> A {
    from_fn(|n| a[n] - b[n])
}

fn share(amount: i64, part: i64, whole: i64) -> i64 {
    (i128::from(amount) * i128::from(part)).div_euclid(i128::from(whole)) as i64
}

/// `part / whole` in units of 1/`scale`, rounded half up. None when there is nothing to divide by.
pub fn rounded(part: i64, whole: i64, scale: i64) -> Option<i64> {
    let (p, w) = (i128::from(part), i128::from(whole));
    (whole > 0).then(|| (2 * i128::from(scale) * p + w).div_euclid(2 * w) as i64)
}

/// Whole percents, each rounded by itself: they may add up to 99 or 101.
pub fn percents<const N: usize>(of: [i64; N]) -> Option<[i64; N]> {
    let whole = sum(&of);
    (whole > 0).then(|| of.map(|x| rounded(x, whole, 100).unwrap_or(0)))
}

/// The first of the largest: province before city before own share.
fn largest(of: &[i64]) -> usize {
    (0..of.len()).rev().max_by_key(|n| of[*n]).unwrap_or(0)
}

fn settle_rest<const N: usize>(amount: i64, mut parts: [i64; N], by: [i64; N]) -> [i64; N] {
    parts[largest(&by)] += amount - sum(&parts);
    parts
}

/// Exact shares, cut to whole won; what is left over goes to the largest.
pub fn by_weight<const N: usize>(amount: i64, by: [i64; N]) -> Option<[i64; N]> {
    let whole = sum(&by);
    (whole > 0 && amount >= 0).then(|| settle_rest(amount, by.map(|w| share(amount, w, whole)), by))
}

/// Shares by the rounded whole percents, as interest is divided.
pub fn by_percent<const N: usize>(amount: i64, by: [i64; N]) -> Option<[i64; N]> {
    let p = percents(by).filter(|_| amount >= 0)?;
    Some(settle_rest(amount, p.map(|x| share(amount, x, 100)), by))
}

/// Interest of the city's escrow account belongs to the subsidy alone.
pub fn by_subsidy(amount: i64, grant: A) -> Option<A> {
    by_percent(amount, [grant[0], grant[1]]).map(|[a, b]| [a, b, 0])
}

/// What goes back of the two parts of the subsidy: what was not spent, and what was not accepted.
#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Back {
    pub rest: [i64; 2],
    pub denied: [i64; 2],
}

impl Back {
    pub fn total(&self) -> i64 {
        sum(&self.rest) + sum(&self.denied)
    }
}

/// Each fund by itself: one that ran over does not eat up another.
pub fn back_simple(grant: A, spent: A, denied: A) -> Back {
    let rest = from_fn(|n| (grant[n] - spent[n]).max(0));
    let with: [i64; 2] = from_fn(|n| (grant[n] - spent[n] + denied[n]).max(0));
    Back { rest, denied: from_fn(|n| with[n] - rest[n]) }
}

/// All that was spent, divided again in the planned proportion.
pub fn back_ratio(grant: A, spent: A, denied: A) -> Back {
    let subsidy = [grant[0], grant[1]];
    let given = sum(&subsidy);
    let left = |spent: i64| if sum(&grant) > 0 { given - share(spent.max(0), given, sum(&grant)).min(given) } else { 0 };
    let divided = |amount| by_weight(amount, subsidy).unwrap_or([0, 0]);
    let rest = divided(left(sum(&spent)));
    let with = divided(left(sum(&spent) - sum(&denied)));
    Back { rest, denied: from_fn(|n| with[n] - rest[n]) }
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Own {
    None,
    Ok,
    /// Too little, by this much when only the fund of spendings is changed.
    Short(i64),
    /// Too little, but the same in whole percents.
    RoundedSame(i64),
}

pub fn own_share(grant: A, spent: A) -> Own {
    let (g, e) = (i128::from(sum(&grant)), i128::from(sum(&spent)));
    if e <= 0 || grant[2] == 0 {
        return Own::None;
    }
    let due = i128::from(grant[2]) * e;
    if i128::from(spent[2]) * g >= due {
        return Own::Ok;
    }
    let need = ((due + g - 1) / g) as i64 - spent[2];
    let percent = |a: A| percents(a).map(|p| p[2]);
    if percent(spent) >= percent(grant) { Own::RoundedSame(need) } else { Own::Short(need) }
}

pub fn cut_to_ten(amount: i64) -> i64 {
    amount - amount.rem_euclid(10)
}

pub fn may_need_audit(grant: A) -> bool {
    grant[0] + grant[1] >= AUDIT
}

/// The day the two months after the end of the project are over.
pub fn report_due(end: NaiveDate) -> Option<NaiveDate> {
    let from = end.checked_add_signed(Duration::days(1))?;
    let to = from.checked_add_months(Months::new(2))?;
    // `checked_add_months` stops at the last day of a shorter month, and that day itself is the end then.
    if to.day() == from.day() { to.pred_opt() } else { Some(to) }
}
