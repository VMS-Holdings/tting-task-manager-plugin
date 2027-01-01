//! A budget split over stocks, the order sheet it makes, and the paper account that keeps the orders a person allowed.
//! Nothing here reaches a broker.
use crate::collect::Quote;
use crate::store::Store;
use crate::vault::fmt_num;
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;

pub const CURRENCIES: [&str; 6] = ["USD", "KRW", "JPY", "CNY", "EUR", "BRL"];
pub const CASH_PCT: f64 = 10.0;
pub const MAX_PCT: f64 = 25.0;
const MIN_ORDER_USD: f64 = 5.0;
/// Prices move between the sheet and the approval; an order may miss a limit by this share of the account.
const SLACK: f64 = 0.005;
const EPS: f64 = 1e-6;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub ticker: String,
    pub symbol: String,
    pub name: String,
    pub currency: String,
    pub shares: f64,
    /// What was paid for the shares still held, in the account's currency.
    pub cost: f64,
    pub price: f64,
    /// The account's currency for one unit of the stock's.
    pub rate: f64,
}

impl Position {
    pub fn value(&self) -> f64 {
        self.shares * self.price * self.rate
    }
}

/// The money and the limits a person set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Terms {
    pub currency: String,
    pub budget: f64,
    pub cash_pct: f64,
    pub max_pct: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub currency: String,
    /// The money put in: the budget.
    pub budget: f64,
    pub cash: f64,
    pub cash_pct: f64,
    pub max_pct: f64,
    pub priced_at: Option<String>,
    pub positions: Vec<Position>,
    /// The terms before the assistant drafted a sheet with others. They come back when the person refuses that sheet.
    #[serde(default)]
    pub before: Option<Terms>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Order {
    #[serde(default)]
    pub id: i64,
    /// buy, sell
    pub side: String,
    pub ticker: String,
    pub symbol: String,
    pub name: String,
    pub currency: String,
    /// In the account's currency. Fixed for a buy.
    pub amount: f64,
    /// The account's currency when it was written.
    #[serde(default)]
    pub amount_currency: String,
    /// Fixed for a sell.
    pub shares: f64,
    pub price: f64,
    /// Where the sheet came from: an investor's name, or empty.
    pub from: String,
    /// Part of a sheet the assistant drafted.
    #[serde(default)]
    pub suggested: bool,
    /// What a sale made or lost, once done.
    #[serde(default)]
    pub gain: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub ticker: String,
    pub name: String,
    pub weight: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Priced {
    pub symbol: String,
    pub quote: Quote,
    pub rate: f64,
}

/// A limit an order would break, and how much it could be at most.
#[derive(Clone, Debug, PartialEq)]
pub struct Stop {
    pub why: &'static str,
    pub limit: f64,
}

impl Stop {
    pub fn json(&self) -> Value {
        json!({ "why": self.why, "limit": self.limit.max(0.0) })
    }
}

/// Amounts are rounded to this, so a plan reads as round money.
pub fn unit(currency: &str) -> f64 {
    match currency {
        "KRW" => 1000.0,
        "JPY" => 100.0,
        _ => 1.0,
    }
}

pub fn money(v: f64, currency: &str) -> String {
    let sign = match currency {
        "USD" => "$",
        "KRW" => "₩",
        "JPY" | "CNY" => "¥",
        "EUR" => "€",
        "BRL" => "R$",
        _ => "",
    };
    let decimals = if v.fract().abs() < 0.005 || matches!(currency, "KRW" | "JPY") {
        0
    } else {
        2
    };
    let minus = if v < 0.0 { "-" } else { "" };
    format!("{minus}{sign}{}", fmt_num(&json!(v.abs()), decimals))
}

/// Splits `money` by weight. A stock over `cap` stays at it and the rest goes to the others; one under `min` is left out.
/// Returns the amount of each stock and whether the cap held it back.
pub fn allocate(weights: &[f64], money: f64, cap: f64, unit: f64, min: f64) -> Vec<(f64, bool)> {
    let steps = |v: f64| (v / unit + EPS).floor() * unit;
    let cap = steps(cap);
    let mut live: Vec<usize> = (0..weights.len()).filter(|i| weights[*i] > 0.0).collect();
    loop {
        let mut out = vec![(0.0, false); weights.len()];
        let mut left = money;
        loop {
            let open: Vec<usize> = live.iter().copied().filter(|i| !out[*i].1).collect();
            let sum: f64 = open.iter().map(|i| weights[*i]).sum();
            let over: Vec<usize> = open
                .iter()
                .copied()
                .filter(|i| left * weights[*i] / sum > cap + EPS)
                .collect();
            if over.is_empty() {
                open.iter()
                    .for_each(|i| out[*i].0 = left * weights[*i] / sum);
                break;
            }
            for i in over {
                out[i] = (cap, true);
                left -= cap;
            }
        }
        let goal = steps(live.iter().map(|i| out[*i].0).sum());
        let mut open: Vec<usize> = live.iter().copied().filter(|i| !out[*i].1).collect();
        open.sort_by(|a, b| out[*b].0.total_cmp(&out[*a].0));
        for i in &open {
            out[*i].0 = (out[*i].0 / unit + 0.5 + EPS).floor() * unit;
        }
        let mut off = ((goal - live.iter().map(|i| out[*i].0).sum::<f64>()) / unit).round() as i64;
        for i in open.iter().cycle().take(open.len() * 4) {
            if off == 0 {
                break;
            }
            let next = out[*i].0 + unit * off.signum() as f64;
            if (0.0..=cap + EPS).contains(&next) {
                out[*i].0 = next;
                off -= off.signum();
            }
        }
        let small = live
            .iter()
            .copied()
            .filter(|i| out[*i].0 < min - EPS)
            .min_by(|a, b| weights[*a].total_cmp(&weights[*b]));
        match small {
            Some(i) => live.retain(|x| *x != i),
            None => return out,
        }
    }
}

impl Account {
    pub fn new(currency: &str) -> Self {
        Account {
            currency: currency.into(),
            budget: 0.0,
            cash: 0.0,
            cash_pct: CASH_PCT,
            max_pct: MAX_PCT,
            priced_at: None,
            positions: vec![],
            before: None,
        }
    }

    pub fn terms(&self) -> Terms {
        Terms {
            currency: self.currency.clone(),
            budget: self.budget,
            cash_pct: self.cash_pct,
            max_pct: self.max_pct,
        }
    }

    /// Goes back to the terms before the assistant's draft, if it changed them.
    pub fn restore(&mut self) {
        let Some(t) = self.before.take() else { return };
        if t.currency != self.currency {
            // The currency changes only before the first trade, so there is nothing but the budget.
            *self = Account::new(&t.currency);
        }
        // An order added by hand and bought since may have spent more than the old budget.
        let spent = self.budget - self.cash;
        let _ = self.set_budget(t.budget.max(spent));
        (self.cash_pct, self.max_pct) = (t.cash_pct, t.max_pct);
    }

    pub fn total(&self) -> f64 {
        self.cash + self.positions.iter().map(Position::value).sum::<f64>()
    }

    pub fn cap(&self) -> f64 {
        self.total() * self.max_pct / 100.0
    }

    fn reserve(&self) -> f64 {
        self.total() * self.cash_pct / 100.0
    }

    pub fn held(&self, ticker: &str) -> Option<&Position> {
        self.positions.iter().find(|p| p.ticker == ticker)
    }

    pub fn reprice(&mut self, prices: &HashMap<String, Priced>, now: DateTime<Utc>) {
        for p in &mut self.positions {
            if let Some(x) = prices.get(&p.ticker) {
                p.price = x.quote.price;
                p.rate = x.rate;
            }
        }
        if self
            .positions
            .iter()
            .all(|p| prices.contains_key(&p.ticker))
        {
            self.priced_at = Some(now.to_rfc3339_opts(SecondsFormat::Secs, true));
        }
    }

    /// The budget is money put in. It can shrink only by cash that is there.
    pub fn set_budget(&mut self, budget: f64) -> Result<(), String> {
        let cash = self.cash + budget - self.budget;
        if cash < -EPS {
            return Err("error.budget_in_use".into());
        }
        self.cash = cash.max(0.0);
        self.budget = budget;
        Ok(())
    }

    /// The limits: no selling what is not held, cash kept back, and no stock over its share of the account.
    pub fn check(&self, o: &Order) -> Result<(), Stop> {
        let held = self.held(&o.ticker);
        if o.side == "sell" {
            let shares = held.map_or(0.0, |p| p.shares);
            if shares <= EPS || o.shares > shares * (1.0 + EPS) {
                return Err(Stop {
                    why: "shares",
                    limit: held.map_or(0.0, Position::value),
                });
            }
            return Ok(());
        }
        let slack = self.total() * SLACK;
        let room = self.cap() - held.map_or(0.0, Position::value);
        let cash = self.cash - self.reserve();
        if o.amount > room + slack {
            return Err(Stop {
                why: "max",
                limit: room.min(cash),
            });
        }
        if o.amount > (cash + slack).min(self.cash) + EPS {
            return Err(Stop {
                why: "cash",
                limit: cash,
            });
        }
        Ok(())
    }

    /// Writes an allowed order into the account at today's price. The terms of the assistant's draft stay from its first order on.
    pub fn fill(&mut self, o: &mut Order, at: &Priced) {
        // After a trade the currency cannot go back, so neither can the rest.
        let moved = |t: &Terms| t.currency != self.currency;
        if o.suggested || self.before.as_ref().is_some_and(moved) {
            self.before = None;
        }
        let each = at.quote.price * at.rate;
        o.price = at.quote.price;
        if o.side == "sell" {
            let Some(i) = self.positions.iter().position(|p| p.ticker == o.ticker) else {
                return;
            };
            let p = &mut self.positions[i];
            let part = (o.shares / p.shares).min(1.0);
            o.amount = o.shares * each;
            o.gain = Some(o.amount - p.cost * part);
            self.cash += o.amount;
            p.cost *= 1.0 - part;
            p.shares -= o.shares;
            if p.shares * each < EPS {
                self.positions.remove(i);
            }
            return;
        }
        o.shares = o.amount / each;
        self.cash -= o.amount;
        match self.positions.iter_mut().find(|p| p.ticker == o.ticker) {
            Some(p) => {
                p.shares += o.shares;
                p.cost += o.amount;
                p.price = at.quote.price;
                p.rate = at.rate;
            }
            None => self.positions.push(Position {
                ticker: o.ticker.clone(),
                symbol: at.symbol.clone(),
                name: o.name.clone(),
                currency: at.quote.currency.clone(),
                shares: o.shares,
                cost: o.amount,
                price: at.quote.price,
                rate: at.rate,
            }),
        }
    }

    pub fn view(&self, store: &Store) -> Value {
        let total = self.total();
        let share = |v: f64| if total > 0.0 { v / total * 100.0 } else { 0.0 };
        let mut positions: Vec<Value> = self
            .positions
            .iter()
            .map(|p| {
                let mut v = json!(p);
                v["value"] = json!(p.value());
                v["weight"] = json!(share(p.value()));
                v["ret"] = json!(if p.cost > 0.0 {
                    (p.value() / p.cost - 1.0) * 100.0
                } else {
                    0.0
                });
                v
            })
            .collect();
        positions.sort_by(|a, b| {
            b["value"]
                .as_f64()
                .unwrap_or(0.0)
                .total_cmp(&a["value"].as_f64().unwrap_or(0.0))
        });
        let waiting: Vec<Value> = store
            .orders("waiting", 200)
            .iter()
            .map(|(o, _, _)| self.order_view(o))
            .collect();
        let history: Vec<Value> = store
            .orders("decided", 30)
            .into_iter()
            .map(|(o, status, at)| {
                let mut v = json!(o);
                v["status"] = json!(status);
                v["at"] = json!(at);
                v
            })
            .collect();
        json!({
            "currency": self.currency, "budget": self.budget, "cash": self.cash, "cash_weight": share(self.cash),
            "total": total, "ret": if self.budget > 0.0 { (total / self.budget - 1.0) * 100.0 } else { 0.0 },
            "cash_pct": self.cash_pct, "max_pct": self.max_pct, "priced_at": self.priced_at, "traded": store.traded(),
            "positions": positions, "waiting": waiting, "waiting_total": store.count_orders("waiting"),
            "history": history, "history_total": store.count_orders("decided"),
        })
    }

    fn order_view(&self, o: &Order) -> Value {
        let mut v = json!(o);
        let held = self.held(&o.ticker).map_or(0.0, Position::value);
        let after = if o.side == "sell" {
            held - o.amount
        } else {
            held + o.amount
        };
        let total = self.total();
        v["weight_after"] = json!(if total > 0.0 {
            (after / total * 100.0).max(0.0)
        } else {
            0.0
        });
        v["stop"] = self.check(o).err().map_or(Value::Null, |s| s.json());
        v
    }
}

/// How a budget would be split, stock by stock.
pub struct Split {
    pub rows: Vec<(Target, Priced, f64, bool)>,
    /// Stocks nobody quotes a price for.
    pub unpriced: Vec<Target>,
}

impl Split {
    fn places(&self) -> bool {
        self.rows.iter().any(|r| r.2 > 0.0)
    }

    pub fn unpriced(&self) -> Vec<&str> {
        self.unpriced.iter().map(|t| t.ticker.as_str()).collect()
    }

    /// Holdings without a price today. They stay as they are.
    pub fn kept<'a>(&'a self, acct: &'a Account) -> impl Iterator<Item = &'a Position> {
        self.unpriced.iter().filter_map(|t| acct.held(&t.ticker))
    }

    /// The cash that is left once the account is at this split.
    pub fn cash(&self, acct: &Account) -> f64 {
        if !self.places() {
            return acct.cash;
        }
        let placed: f64 = self.rows.iter().map(|r| r.2).sum();
        acct.total() - placed - self.kept(acct).map(Position::value).sum::<f64>()
    }

    /// Why the split makes no orders.
    pub fn idle(&self) -> &'static str {
        if self.rows.is_empty() {
            "unpriced"
        } else if self.places() {
            "matches"
        } else {
            "small"
        }
    }
}

pub fn min_order(usd: f64) -> f64 {
    MIN_ORDER_USD * usd
}

pub fn split(
    acct: &Account,
    targets: &[Target],
    prices: &HashMap<String, Priced>,
    usd: f64,
) -> Split {
    let (priced, unpriced): (Vec<&Target>, Vec<&Target>) =
        targets.iter().partition(|t| prices.contains_key(&t.ticker));
    let weights: Vec<f64> = priced.iter().map(|t| t.weight).collect();
    let step = unit(&acct.currency);
    // A holding without a price today stays as it is, so its money is not there to split.
    let stays: f64 = unpriced
        .iter()
        .filter_map(|t| acct.held(&t.ticker))
        .map(Position::value)
        .sum();
    let amounts = allocate(
        &weights,
        (acct.total() - acct.reserve() - stays).max(0.0),
        acct.cap(),
        step,
        min_order(usd).max(step),
    );
    Split {
        rows: priced
            .into_iter()
            .zip(amounts)
            .map(|(t, (amount, capped))| (t.clone(), prices[&t.ticker].clone(), amount, capped))
            .collect(),
        unpriced: unpriced.into_iter().cloned().collect(),
    }
}

/// The orders that take the account from what it holds to the split: sales first, so their cash is there for the buys.
/// A split that places nothing sells nothing either.
pub fn orders(acct: &Account, split: &Split, from: &str, usd: f64) -> Vec<Order> {
    if !split.places() {
        return vec![];
    }
    let step = unit(&acct.currency);
    let mut out: Vec<Order> = acct
        .positions
        .iter()
        .filter(|p| {
            !split.unpriced.iter().any(|t| t.ticker == p.ticker)
                && !split
                    .rows
                    .iter()
                    .any(|r| r.0.ticker == p.ticker && r.2 > 0.0)
        })
        .map(|p| Order {
            side: "sell".into(),
            ticker: p.ticker.clone(),
            symbol: p.symbol.clone(),
            name: p.name.clone(),
            currency: p.currency.clone(),
            amount: p.value(),
            amount_currency: acct.currency.clone(),
            shares: p.shares,
            price: p.price,
            from: from.into(),
            ..Order::default()
        })
        .collect();
    let mut buys = Vec::new();
    for (t, at, amount, _) in split.rows.iter().filter(|r| r.2 > 0.0) {
        let held = acct.held(&t.ticker).map_or(0.0, Position::value);
        let diff = ((amount - held) / step).trunc() * step;
        if diff.abs() < min_order(usd).max(step) {
            continue;
        }
        let o = Order {
            side: if diff > 0.0 { "buy" } else { "sell" }.into(),
            ticker: t.ticker.clone(),
            symbol: at.symbol.clone(),
            name: t.name.clone(),
            currency: at.quote.currency.clone(),
            amount: diff.abs(),
            amount_currency: acct.currency.clone(),
            shares: diff.abs() / (at.quote.price * at.rate),
            price: at.quote.price,
            from: from.into(),
            ..Order::default()
        };
        if diff > 0.0 {
            buys.push(o)
        } else {
            out.push(o)
        }
    }
    out.extend(buys);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(price: f64) -> Priced {
        Priced {
            symbol: "X".into(),
            quote: Quote {
                name: "X".into(),
                price,
                currency: "USD".into(),
            },
            rate: 1.0,
        }
    }

    fn account(budget: f64) -> Account {
        let mut a = Account::new("USD");
        a.set_budget(budget).unwrap();
        a
    }

    fn targets(of: &[(&str, f64)]) -> Vec<Target> {
        of.iter()
            .map(|(t, w)| Target {
                ticker: t.to_string(),
                name: t.to_string(),
                weight: *w,
            })
            .collect()
    }

    fn prices(of: &[(&str, f64)]) -> HashMap<String, Priced> {
        of.iter().map(|(t, p)| (t.to_string(), at(*p))).collect()
    }

    fn buy(ticker: &str, amount: f64) -> Order {
        Order {
            side: "buy".into(),
            ticker: ticker.into(),
            amount,
            ..Order::default()
        }
    }

    #[test]
    fn splits_five_thousand_dollars() {
        let got = allocate(
            &[22.04, 17.14, 12.62, 10.86, 9.20],
            4500.0,
            1250.0,
            1.0,
            5.0,
        );
        assert_eq!(
            got.iter().map(|g| g.0).collect::<Vec<_>>(),
            [1250.0, 1119.0, 823.0, 708.0, 600.0]
        );
        assert_eq!(got.iter().filter(|g| g.1).count(), 1);
    }

    #[test]
    fn caps_minimums_and_rounding() {
        // Three stocks can take 75% at most; the rest stays cash.
        let got = allocate(&[1.0, 1.0, 1.0], 900.0, 250.0, 1.0, 5.0);
        assert!(got.iter().all(|g| *g == (250.0, true)));
        // The smallest slice is under the minimum: it is left out and the others take its money.
        let got = allocate(&[60.0, 39.0, 1.0], 100.0, 100.0, 1.0, 5.0);
        assert_eq!(
            got.iter().map(|g| g.0).collect::<Vec<_>>(),
            [61.0, 39.0, 0.0]
        );
        let got = allocate(&[1.0; 7], 5_000_000.0, 5_000_000.0, 1000.0, 7000.0);
        assert_eq!(got.iter().map(|g| g.0).sum::<f64>(), 5_000_000.0);
        assert!(allocate(&[], 100.0, 25.0, 1.0, 5.0).is_empty());
        assert_eq!(allocate(&[1.0], 3.0, 3.0, 1.0, 5.0), [(0.0, false)]);
    }

    #[test]
    fn limits_stop_an_order() {
        let mut a = account(1000.0);
        assert_eq!(
            a.check(&buy("A", 400.0)),
            Err(Stop {
                why: "max",
                limit: 250.0
            })
        );
        assert_eq!(a.check(&buy("A", 250.0)), Ok(()));
        for t in ["A", "B", "C"] {
            a.fill(&mut buy(t, 250.0), &at(10.0));
        }
        let stop = a.check(&buy("D", 200.0)).unwrap_err();
        assert_eq!((stop.why, stop.limit), ("cash", 150.0));
        assert_eq!(a.check(&buy("A", 50.0)).unwrap_err().why, "max");
        let sell = |ticker: &str, shares: f64| Order {
            side: "sell".into(),
            ticker: ticker.into(),
            shares,
            ..Order::default()
        };
        assert_eq!(a.check(&sell("A", 26.0)).unwrap_err().why, "shares");
        assert_eq!(
            a.check(&sell("Z", 1.0)).unwrap_err(),
            Stop {
                why: "shares",
                limit: 0.0
            }
        );
        assert_eq!(a.check(&sell("A", 25.0)), Ok(()));
    }

    #[test]
    fn a_sheet_moves_the_account_to_the_split() {
        let mut a = account(1000.0);
        let p = prices(&[("A", 10.0), ("B", 20.0), ("C", 5.0), ("D", 1.0)]);
        let s = split(
            &a,
            &targets(&[
                ("A", 40.0),
                ("B", 30.0),
                ("C", 20.0),
                ("D", 10.0),
                ("NOPE", 9.0),
            ]),
            &p,
            1.0,
        );
        assert_eq!(s.unpriced(), ["NOPE"]);
        let sheet = orders(&a, &s, "X", 1.0);
        assert_eq!(
            sheet.iter().map(|o| o.amount).collect::<Vec<_>>(),
            [250.0, 250.0, 250.0, 150.0]
        );
        for mut o in sheet {
            a.check(&o).unwrap();
            let at = p[&o.ticker].clone();
            a.fill(&mut o, &at);
        }
        assert!((a.cash - 100.0).abs() < EPS && (a.total() - 1000.0).abs() < EPS);
        assert!(orders(&a, &s, "X", 1.0).is_empty());

        // A doubles, B is no longer wanted.
        let p = prices(&[("A", 20.0), ("B", 20.0), ("C", 5.0), ("D", 1.0)]);
        a.reprice(&p, Utc::now());
        assert!((a.total() - 1250.0).abs() < EPS);
        let s = split(&a, &targets(&[("A", 1.0), ("C", 1.0), ("D", 1.0)]), &p, 1.0);
        let mut sheet = orders(&a, &s, "X", 1.0);
        assert_eq!(
            sheet
                .iter()
                .map(|o| (o.side.as_str(), o.ticker.as_str()))
                .collect::<Vec<_>>(),
            [("sell", "B"), ("sell", "A"), ("buy", "C"), ("buy", "D")]
        );
        a.fill(&mut sheet[1], &p["A"]);
        assert_eq!(sheet[1].amount, 188.0);
        assert!((sheet[1].gain.unwrap() - 94.0).abs() < EPS);
        a.fill(&mut sheet[0], &p["B"]);
        assert!(a.held("B").is_none());
    }

    #[test]
    fn a_holding_without_a_price_today_is_kept() {
        let mut a = account(1000.0);
        a.fill(&mut buy("A", 250.0), &at(10.0));
        a.fill(&mut buy("B", 250.0), &at(10.0));
        let s = split(
            &a,
            &targets(&[("A", 1.0), ("B", 1.0), ("C", 1.0)]),
            &prices(&[("B", 10.0), ("C", 10.0)]),
            1.0,
        );
        assert_eq!(s.unpriced(), ["A"]);
        assert_eq!((s.cash(&a), s.kept(&a).count()), (250.0, 1));
        let sheet = orders(&a, &s, "X", 1.0);
        assert_eq!(
            sheet
                .iter()
                .map(|o| (o.side.as_str(), o.ticker.as_str(), o.amount))
                .collect::<Vec<_>>(),
            [("buy", "C", 250.0)]
        );
        let all = targets(&[("A", 1.0), ("B", 1.0), ("C", 1.0), ("D", 1.0), ("E", 1.0)]);
        let p = prices(&[("B", 10.0), ("C", 10.0), ("D", 10.0), ("E", 10.0)]);
        let s = split(&a, &all, &p, 1.0);
        assert_eq!(s.rows.iter().map(|r| r.2).sum::<f64>(), 650.0);
        assert_eq!(s.cash(&a), 100.0);
    }

    #[test]
    fn a_split_that_places_nothing_sells_nothing() {
        let mut a = account(1000.0);
        a.fill(&mut buy("A", 250.0), &at(10.0));
        let p = prices(&[("A", 10.0), ("B", 10.0)]);
        let none = split(&a, &targets(&[("Y", 1.0), ("Z", 1.0)]), &p, 1.0);
        assert!(orders(&a, &none, "X", 1.0).is_empty());
        assert_eq!((none.idle(), none.cash(&a)), ("unpriced", 750.0));
        let mut small = account(300.0);
        small.max_pct = 1.0;
        small.fill(&mut buy("A", 100.0), &at(10.0));
        let s = split(&small, &targets(&[("B", 1.0)]), &p, 1.0);
        assert!(orders(&small, &s, "X", 1.0).is_empty());
        assert_eq!((s.idle(), s.cash(&small)), ("small", 200.0));
        let s = split(&account(1000.0), &targets(&[("A", 1.0)]), &p, 1.0);
        assert_eq!(s.idle(), "matches");
    }

    #[test]
    fn a_refused_draft_gives_the_terms_back() {
        let mut a = account(1000.0);
        a.fill(&mut buy("A", 250.0), &at(10.0));
        let mut b = a.clone();
        b.before = Some(a.terms());
        (b.cash_pct, b.max_pct) = (0.0, 100.0);
        b.set_budget(50_000.0).unwrap();
        b.restore();
        assert_eq!(b, a);
        let mut c = Account::new("USD");
        c.before = Some(Account::new("KRW").terms());
        c.set_budget(700.0).unwrap();
        c.restore();
        assert_eq!(c, Account::new("KRW"));
    }

    #[test]
    fn only_an_order_of_the_draft_keeps_its_terms() {
        let old = account(1000.0);
        let mut a = old.clone();
        a.before = Some(old.terms());
        (a.cash_pct, a.max_pct) = (0.0, 100.0);
        a.set_budget(50_000.0).unwrap();
        let mut by_hand = a.clone();
        by_hand.fill(&mut buy("A", 100.0), &at(10.0));
        by_hand.restore();
        assert_eq!(
            (by_hand.terms(), by_hand.cash, by_hand.total()),
            (old.terms(), 900.0, 1000.0)
        );
        // More was spent by hand than the old budget had.
        let mut more = a.clone();
        more.fill(&mut buy("A", 5000.0), &at(10.0));
        more.restore();
        assert_eq!((more.budget, more.cash, more.max_pct), (5000.0, 0.0, 25.0));
        let mut drafted = buy("A", 100.0);
        drafted.suggested = true;
        a.fill(&mut drafted, &at(10.0));
        a.restore();
        assert_eq!((a.budget, a.max_pct), (50_000.0, 100.0));
        let mut won = Account::new("KRW");
        won.set_budget(100_000.0).unwrap();
        won.before = Some(old.terms());
        won.fill(&mut buy("A", 20_000.0), &at(10.0));
        won.restore();
        assert_eq!((won.currency.as_str(), won.budget), ("KRW", 100_000.0));
    }

    #[test]
    fn budget_is_money_put_in() {
        let mut a = account(1000.0);
        a.fill(&mut buy("A", 250.0), &at(10.0));
        a.set_budget(1500.0).unwrap();
        assert_eq!((a.cash, a.total()), (1250.0, 1500.0));
        assert_eq!(a.set_budget(100.0), Err("error.budget_in_use".into()));
        assert_eq!(a.budget, 1500.0);
    }

    #[test]
    fn reads_as_money() {
        assert_eq!(money(1_250_000.0, "KRW"), "₩1,250,000");
        assert_eq!(money(1119.5, "USD"), "$1,119.50");
        assert_eq!(money(-12.0, "EUR"), "-€12");
    }
}
