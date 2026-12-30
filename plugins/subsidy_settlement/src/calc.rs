//! The arithmetic of a subsidy, with no storage. Amounts are whole won, days are `YYYY-MM-DD` and compare as text.
use chrono::{Datelike, NaiveDate};

/// In the order in which money left over from a division is given out.
pub const FUNDS: [&str; 6] = ["national", "metro", "local", "edu", "school", "own"];
pub type Funds = [i64; 6];

pub fn sum(f: &Funds) -> i64 {
    f.iter().sum()
}

pub fn plus(a: &Funds, b: &Funds) -> Funds {
    std::array::from_fn(|i| a[i] + b[i])
}

pub fn minus(a: &Funds, b: &Funds) -> Funds {
    std::array::from_fn(|i| a[i] - b[i])
}

/// Subsidy, local money and the organisation's own share.
pub fn grouped(f: &Funds) -> [i64; 3] {
    [f[0], f[1] + f[2] + f[3], f[4] + f[5]]
}

/// Divides `total` by the shares in `by`, rounded down to `unit`; the largest share takes what is left. `None` without shares.
pub fn split<const N: usize>(total: i64, by: &[i64; N], unit: i64) -> Option<[i64; N]> {
    let all: i128 = by.iter().map(|b| i128::from(*b)).sum();
    if all <= 0 {
        return None;
    }
    let mut out: [i64; N] = std::array::from_fn(|i| (i128::from(total) * i128::from(by[i]) / all / i128::from(unit) * i128::from(unit)) as i64);
    let most = (0..N).rev().max_by_key(|i| by[*i]).unwrap_or(0);
    out[most] += total - out.iter().sum::<i64>();
    Some(out)
}

/// Which funds a refund of `total` returns to, out of what is `left` in each. No fund gets back more than it has.
pub fn give_back(total: i64, left: &Funds) -> Funds {
    let all = i128::from(sum(left));
    if all <= 0 {
        return Funds::default();
    }
    let mut out: Funds = std::array::from_fn(|i| (i128::from(total) * i128::from(left[i]) / all) as i64);
    let mut rest = total - sum(&out);
    let mut order: Vec<usize> = (0..left.len()).collect();
    order.sort_by_key(|i| -left[*i]);
    for i in order {
        let more = rest.min(left[i] - out[i]);
        out[i] += more;
        rest -= more;
    }
    out
}

/// A total with VAT in it, as the supply price and the VAT.
pub fn split_vat(total: i64) -> (i64, i64) {
    let supply = (total * 20 + 11) / 22;
    (supply, total - supply)
}

/// What the funds pay of an amount: an organisation that settles its VAT pays the VAT itself.
pub fn payable(taxed: bool, supply: i64, vat: i64) -> i64 {
    if taxed { supply } else { supply + vat }
}

/// Percent with one decimal. `None` without a budget.
pub fn rate(part: i64, whole: i64) -> Option<f64> {
    (whole > 0).then(|| {
        let (part, whole) = (i128::from(part), i128::from(whole));
        (part * 2000 + whole).div_euclid(whole * 2) as f64 / 10.0
    })
}

pub fn date(s: &str) -> Option<NaiveDate> {
    let shaped = s.len() == 10 && s.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok().filter(|d| shaped && (1900..2200).contains(&d.year()))
}

/// The same day of a later month, or the last day of that month.
pub fn add_months(day: &str, months: u32) -> String {
    date(day).and_then(|d| d.checked_add_months(chrono::Months::new(months))).map_or_else(String::new, |d| d.to_string())
}

pub fn days_between(from: &str, to: &str) -> i64 {
    match (date(from), date(to)) {
        (Some(a), Some(b)) => (b - a).num_days(),
        _ => 0,
    }
}

/// Why a budget change needs approval.
#[derive(Debug, Clone, PartialEq)]
pub enum Needs {
    NewItem(String),
    Category(String),
    Percent { category: String, moved: i64, limit: i64 },
}

/// One budget line in a change: what it had and what it gets.
pub struct Move<'a> {
    pub category: &'a str,
    pub item: &'a str,
    pub before: i64,
    pub delta: i64,
}

/// `lines` holds every line of the budget, the ones that do not change too.
pub fn needs(lines: &[Move], percent: i64) -> Option<Needs> {
    if let Some(m) = lines.iter().find(|m| m.before == 0 && m.delta > 0) {
        return Some(Needs::NewItem(m.item.into()));
    }
    let mut categories: Vec<&str> = vec![];
    for m in lines {
        if !categories.contains(&m.category) {
            categories.push(m.category);
        }
    }
    let of = |c: &str, f: &dyn Fn(&Move) -> i64| lines.iter().filter(|m| m.category == c).map(f).sum::<i64>();
    if let Some(c) = categories.iter().find(|c| of(c, &|m| m.delta) != 0) {
        return Some(Needs::Category(c.to_string()));
    }
    categories.iter().find_map(|c| {
        let (moved, before) = (of(c, &|m| m.delta.max(0)), of(c, &|m| m.before));
        (i128::from(moved) * 100 > i128::from(before) * i128::from(percent))
            .then(|| Needs::Percent { category: c.to_string(), moved, limit: (i128::from(before) * i128::from(percent) / 100) as i64 })
    })
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Settle {
    pub interest: i64,
    pub income: i64,
    pub carry_in: i64,
    pub carry_in_used: i64,
    pub carry_out: i64,
}

#[derive(Debug, PartialEq)]
pub struct Back {
    pub left: i64,
    pub target: i64,
    /// `None` when nothing was planned or more was spent than planned.
    pub parts: Option<[i64; 3]>,
}

/// What is to be given back when a project is settled, and whose money it is.
pub fn back(plan: &[i64; 3], exec: i64, s: &Settle) -> Back {
    let left = plan.iter().sum::<i64>() - exec + s.carry_in - s.carry_in_used;
    let target = left + s.interest + s.income - s.carry_out;
    Back { left, target, parts: if target < 0 { None } else { split(target, plan, 1) } }
}

/// What was spent from the subsidy and the local money, divided again as planned. The own share stays out of it.
pub fn corrected(plan: &Funds, exec: &Funds) -> Option<[i64; 4]> {
    let first = |f: &Funds| [f[0], f[1], f[2], f[3]];
    split(first(exec).iter().sum(), &first(plan), 1)
}
