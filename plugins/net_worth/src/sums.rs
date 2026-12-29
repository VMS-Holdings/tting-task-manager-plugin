//! What the items are worth together. Each item is rounded on its own first, so the lines always add up to the sum.
use crate::day;
use crate::dec::{self, Dec, HUNDRED};
use crate::items::{Item, Kind, Vals};
use crate::money::places;
use chrono::NaiveDate;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// A value is old when it was checked longer ago than this.
pub const OLD: i64 = 35;

/// What one unit of each currency is in the base currency.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rates {
    pub base: String,
    pub of: BTreeMap<String, Dec>,
}

impl Rates {
    pub fn get(&self, cur: &str) -> Option<Dec> {
        if cur == self.base { Some(Dec::ONE) } else { self.of.get(cur).copied() }
    }

    pub fn exchange(&self, own: i64, cur: &str, rate: Dec) -> i64 {
        if cur == self.base { own } else { dec::exchange(own, places(cur), rate, places(&self.base)) }
    }

    /// `None` without a rate.
    pub fn base(&self, own: i64, cur: &str) -> Option<i64> {
        self.get(cur).map(|r| self.exchange(own, cur, r))
    }

    pub fn json(&self) -> Value {
        self.of.iter().map(|(k, d)| (k.clone(), json!(d.to_string()))).collect::<serde_json::Map<_, _>>().into()
    }

    pub fn read(base: &str, v: &Value) -> Rates {
        Rates { base: base.into(), of: v.as_object().into_iter().flatten().filter_map(|(k, d)| Some((k.clone(), dec::of_json(d)?))).collect() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gain {
    pub own: i64,
    pub base: Option<i64>,
    /// Of the cost, in the currency of the item.
    pub pct: Dec,
}

pub fn gain(vals: &Vals, cur: &str, rates: &Rates) -> Result<Gain, &'static str> {
    let p = places(cur);
    let market = vals.market(p).ok_or("no_price")?;
    let cost = vals.cost(p).filter(|c| *c > 0).ok_or("no_cost")?;
    let base = rates.base(market, cur).zip(rates.base(cost, cur)).map(|(m, c)| m - c);
    Ok(Gain { own: market - cost, base, pct: dec::percent(market - cost, cost, 2).unwrap_or_default() })
}

pub fn gain_json(g: &Gain) -> Value {
    json!({ "own": g.own, "base": g.base, "pct": dec::json(g.pct) })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sums {
    pub assets: i64,
    pub loans: i64,
    pub by_kind: BTreeMap<&'static str, i64>,
    pub invests: usize,
    /// Investments whose value and cost are both known.
    pub gained: usize,
    pub gain: i64,
    pub cost: i64,
    pub gain_foreign: bool,
    pub skipped: usize,
    pub no_rate: usize,
    pub no_price: usize,
    pub interest: i64,
    pub with_interest: usize,
    pub interest_missing: usize,
}

impl Sums {
    pub fn net(&self) -> i64 {
        self.assets - self.loans
    }

    pub fn gain(&self) -> Option<i64> {
        (self.gained > 0).then_some(self.gain)
    }

    pub fn gain_pct(&self) -> Option<Dec> {
        self.gain().and_then(|g| dec::percent(g, self.cost, 2))
    }

    fn add(&mut self, kind: Kind, cur: &str, vals: &Vals, interest: Option<Dec>, rates: &Rates) {
        let p = places(cur);
        if kind == Kind::Invest {
            self.invests += 1;
        }
        if kind == Kind::Loan && interest.is_none() {
            self.interest_missing += 1;
        }
        let Some(base) = rates.base(vals.worth(p), cur) else {
            self.no_rate += 1;
            return;
        };
        *self.by_kind.entry(kind.id()).or_default() += base;
        if kind == Kind::Loan {
            self.loans += base;
            if let Some(rate) = interest {
                self.with_interest += 1;
                self.interest += dec::minor(dec::mul(Dec::from(base), rate) / Dec::from(12) / HUNDRED, 0).unwrap_or(0);
            }
            return;
        }
        self.assets += base;
        if kind == Kind::Invest {
            self.no_price += usize::from(vals.market(p).is_none());
            match gain(vals, cur, rates) {
                Ok(g) => {
                    self.gained += 1;
                    self.gain += g.base.unwrap_or(0);
                    self.cost += vals.cost(p).and_then(|c| rates.base(c, cur)).unwrap_or(0);
                    self.gain_foreign |= cur != rates.base;
                }
                Err(_) => self.skipped += 1,
            }
        }
    }
}

/// The open items among these.
pub fn of_items<'a>(items: impl IntoIterator<Item = &'a Item>, rates: &Rates) -> Sums {
    let mut sums = Sums::default();
    items.into_iter().filter(|i| i.open()).for_each(|i| sums.add(i.kind, &i.cur, &i.vals, i.rate, rates));
    sums
}

pub fn of_vals<'a>(vals: impl IntoIterator<Item = (Kind, &'a str, &'a Vals)>, rates: &Rates) -> Sums {
    let mut sums = Sums::default();
    vals.into_iter().for_each(|(kind, cur, v)| sums.add(kind, cur, v, None, rates));
    sums
}

/// An item as the screen shows it.
pub fn shown(i: &Item, sums: &Sums, rates: &Rates, lang: &str, today: NaiveDate) -> Value {
    let own = i.worth();
    let base = rates.base(own, &i.cur);
    let gain = (i.kind == Kind::Invest).then(|| gain(&i.vals, &i.cur, rates));
    let age = (today - i.checked_on).num_days();
    let share = base.filter(|_| i.kind != Kind::Loan && i.open()).and_then(|b| dec::percent(b, sums.assets, 1));
    json!({ "id": i.id, "kind": i.kind.id(), "name": i.name, "place": i.place, "memo": i.memo, "currency": i.cur, "mode": i.mode(), "boxes": i.boxes(lang),
        "own": own, "base": base, "pct": share.map(dec::json), "gain": gain.and_then(Result::ok).as_ref().map(gain_json), "gain_why": gain.and_then(Result::err),
        "days_left": i.end_date.map(|d| (d - today).num_days()), "checked_on": day::write(i.checked_on), "age": age, "old": age > OLD, "sample": i.sample, "existing": i.existing,
        "closed_on": i.closed_on.map(day::write), "closed_value": i.closed_value })
}

/// What the assets are made of.
pub fn mix(s: &Sums) -> Vec<Value> {
    let some = [Kind::Cash, Kind::Invest, Kind::Other].into_iter().filter_map(|k| s.by_kind.get(k.id()).filter(|n| **n != 0).map(|n| (k, *n)));
    some.map(|(k, n)| json!({ "kind": k.id(), "sum": n, "pct": dec::percent(n, s.assets, 1).map(dec::json) })).collect()
}
