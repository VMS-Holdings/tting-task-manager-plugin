//! Buying more, selling, adding and taking away.
use crate::dec::{self, Dec};
use crate::items::{Bad, Kind, Mode, PRICE_PLACES, QTY_PLACES, Vals, bad, product};
use crate::money::{self, TOP, places};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Buy,
    Sell,
    Plus,
    Minus,
}

impl Side {
    pub fn read(s: &str) -> Option<Side> {
        Some(match s {
            "buy" => Side::Buy,
            "sell" => Side::Sell,
            "plus" => Side::Plus,
            "minus" => Side::Minus,
            _ => return None,
        })
    }

    /// The same thing said the way the kind of item needs it.
    pub fn fit(self, kind: Kind) -> Side {
        let more = [Side::Buy, Side::Plus].contains(&self);
        match (kind == Kind::Invest, more) {
            (true, true) => Side::Buy,
            (true, false) => Side::Sell,
            (false, true) => Side::Plus,
            (false, false) => Side::Minus,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Side::Buy => "buy",
            Side::Sell => "sell",
            Side::Plus => "plus",
            Side::Minus => "minus",
        }
    }
}

/// `price` is what one unit was bought for. `amount` is in the usual notation of the currency.
#[derive(Clone, Debug, PartialEq)]
pub struct Op {
    pub side: Side,
    pub qty: Option<Dec>,
    pub price: Option<Dec>,
    pub amount: Option<Dec>,
    pub all: bool,
}

impl Op {
    pub fn json(&self) -> Value {
        json!({ "side": self.side.id(), "qty": dec::text(self.qty), "price": dec::text(self.price), "amount": dec::text(self.amount), "all": self.all })
    }

    pub fn read(v: &Value) -> Option<Op> {
        let d = |k: &str| dec::of_json(&v[k]);
        Some(Op { side: Side::read(v["side"].as_str()?)?, qty: d("qty"), price: d("price"), amount: d("amount"), all: v["all"] == true })
    }
}

pub struct Done {
    pub vals: Vals,
    /// The values just before the last step, which a closed item keeps.
    pub kept: Vals,
    pub closes: bool,
}

/// Does all steps in the order they were written.
pub fn run(vals: &Vals, kind: Kind, cur: &str, lang: &str, ops: &[Op]) -> Result<Done, Bad> {
    let mut done = Done { vals: vals.clone(), kept: vals.clone(), closes: false };
    for op in ops {
        let (after, closes) = step(&done.vals, kind, cur, lang, op)?;
        done = Done { kept: std::mem::replace(&mut done.vals, after.clone()), vals: after, closes };
    }
    Ok(done)
}

fn step(v: &Vals, kind: Kind, cur: &str, lang: &str, op: &Op) -> Result<(Vals, bool), Bad> {
    match (v.mode, op.side.fit(kind)) {
        (Some(Mode::Units), Side::Buy) => buy_units(v, cur, op),
        (Some(Mode::Units), _) => sell_units(v, lang, op),
        (Some(Mode::Total), Side::Buy) => {
            let a = amount_of(op, cur)?;
            let plus = |n: Option<i64>| n.map(|n| more(n, a)).transpose();
            Ok((Vals { cost: plus(v.cost)?, value: plus(v.value)?, ..v.clone() }, false))
        }
        (Some(Mode::Total), _) => sell_total(v, cur, lang, op),
        (None, side) => {
            let have = v.amount.unwrap_or(0);
            if side == Side::Plus {
                return Ok((Vals { amount: Some(more(have, amount_of(op, cur)?)?), ..v.clone() }, false));
            }
            let a = if op.all { have } else { amount_of(op, cur)? };
            let left = less(have, a, cur, lang)?;
            Ok((Vals { amount: Some(left), ..v.clone() }, op.all || (kind == Kind::Loan && left == 0)))
        }
    }
}

fn more(have: i64, a: i64) -> Result<i64, Bad> {
    Some(have + a).filter(|n| *n <= TOP).ok_or_else(|| bad("amount", "bad.amount_top"))
}

fn less(have: i64, a: i64, cur: &str, lang: &str) -> Result<i64, Bad> {
    if a > have { Err(Bad("amount", "bad.too_much", json!({ "amount": money::show(have, cur, lang) }))) } else { Ok(have - a) }
}

fn amount_of(op: &Op, cur: &str) -> Result<i64, Bad> {
    let whole = op.amount.or_else(|| Some(dec::mul(op.qty?, op.price?)));
    let n = whole.and_then(|d| dec::minor(d, places(cur))).filter(|n| *n > 0).ok_or_else(|| bad("amount", "bad.amount"))?;
    if n > TOP { Err(bad("amount", "bad.amount_top")) } else { Ok(n) }
}

fn buy_units(v: &Vals, cur: &str, op: &Op) -> Result<(Vals, bool), Bad> {
    let some = |d: Option<Dec>| d.filter(|d| *d > Dec::ZERO);
    let bought = some(op.qty).or_else(|| Some(dec::round(op.amount?.checked_div(some(op.price)?)?, QTY_PLACES))).filter(|d| *d > Dec::ZERO).ok_or_else(|| bad("qty", "bad.qty"))?;
    let price = op.price.or_else(|| op.amount?.checked_div(bought)).ok_or_else(|| bad("price", "bad.number"))?;
    let have = v.qty.unwrap_or_default();
    let qty = dec::add(have, bought);
    let paid = |avg: Dec| dec::add(dec::mul(have, avg), dec::mul(bought, price)).checked_div(qty).map(|d| dec::round(d, PRICE_PLACES));
    let after = Vals { qty: Some(qty), avg: v.avg.and_then(paid), ..v.clone() };
    let fits = |unit: Option<Dec>| unit.is_none_or(|u| product(qty, u, places(cur)).is_some());
    if fits(after.avg) && fits(after.price) { Ok((after, false)) } else { Err(bad("qty", "bad.amount_top")) }
}

fn sell_units(v: &Vals, lang: &str, op: &Op) -> Result<(Vals, bool), Bad> {
    let have = v.qty.unwrap_or_default();
    let sold = if op.all { have } else { op.qty.filter(|d| *d > Dec::ZERO).ok_or_else(|| bad("qty", "bad.qty"))? };
    if sold > have {
        return Err(Bad("qty", "bad.too_many", json!({ "n": money::write(have, 0, lang) })));
    }
    Ok((Vals { qty: Some(have - sold), ..v.clone() }, sold == have))
}

fn sell_total(v: &Vals, cur: &str, lang: &str, op: &Op) -> Result<(Vals, bool), Bad> {
    let p = places(cur);
    let have = v.worth(p);
    let a = if op.all { have } else { amount_of(op, cur)? };
    let left = less(have, a, cur, lang)?;
    let share = |cost: i64| dec::mul(dec::major(cost, p), Dec::from(left)).checked_div(Dec::from(have)).and_then(|d| dec::minor(d, p)).unwrap_or(0);
    let after = if v.value.is_some() { Vals { value: Some(left), cost: v.cost.map(share), ..v.clone() } } else { Vals { cost: Some(left), ..v.clone() } };
    Ok((after, left == 0))
}
