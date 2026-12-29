//! Shares money out: the goals due soonest get what they still need this month, until the money is gone.
use crate::acts::Act;
use crate::goals::{Book, Goal};
use crate::ledger::Place;
use crate::rpc::{Out, Rpc, user};
use serde_json::{Value, json};
use std::collections::HashMap;

pub struct Row<'a> {
    pub goal: &'a Goal,
    pub amount: i64,
    pub hand: bool,
}

pub struct Split<'a> {
    pub fresh: i64,
    pub pool: i64,
    pub rows: Vec<Row<'a>>,
}

/// `[{ id, amount }]`.
pub fn amounts(v: &Value) -> Out<HashMap<i64, i64>> {
    let one = |r: &Value| Some((r["id"].as_i64()?, r["amount"].as_i64().filter(|n| (0..=crate::amount::TOP).contains(n))?));
    v.as_array().into_iter().flatten().map(|r| one(r).ok_or_else(|| user("error.amount"))).collect()
}

/// `hand` holds the rows a person set.
pub fn plan<'a>(book: &'a Book, fresh: i64, hand: &HashMap<i64, i64>) -> Split<'a> {
    let mut goals: Vec<&Goal> = book.active().collect();
    goals.sort_by_key(|g| g.turn());
    let by_hand: i64 = goals.iter().filter_map(|g| hand.get(&g.id)).sum();
    let mut left = (fresh + book.pool - by_hand).max(0);
    let rows = goals
        .into_iter()
        .map(|goal| {
            if let Some(amount) = hand.get(&goal.id) {
                return Row { goal, amount: *amount, hand: true };
            }
            let amount = goal.calc.more().min(left);
            left -= amount;
            Row { goal, amount, hand: false }
        })
        .collect();
    Split { fresh, pool: book.pool, rows }
}

impl Split<'_> {
    pub fn sum(&self) -> i64 {
        self.rows.iter().map(|r| r.amount).sum()
    }

    pub fn count(&self) -> usize {
        self.rows.iter().filter(|r| r.amount > 0).count()
    }

    pub fn json(&self, book: &Book) -> Value {
        let total = self.fresh + self.pool;
        let sum = self.sum();
        let row = |r: &Row| {
            let k = r.goal.calc;
            let after = crate::goals::Calc { held: k.held + r.amount, put: k.put + r.amount, ..k };
            json!({
                "id": r.goal.id, "name": r.goal.name, "kind": r.goal.kind, "amount": r.amount, "hand": r.hand, "more": k.more(), "missing": (k.more() - r.amount).max(0),
                "before": k.percent(), "after": after.percent(), "over": (after.held - k.target).max(0),
            })
        };
        json!({
            "token": book.token(), "fresh": self.fresh, "pool": self.pool, "total": total, "sum": sum, "rest": (total - sum).max(0), "over": (sum - total).max(0),
            "count": self.count(), "rows": self.rows.iter().map(row).collect::<Vec<_>>(),
        })
    }
}

pub fn fresh(args: &Value) -> Out<i64> {
    match &args["fresh"] {
        Value::Null => Ok(0),
        v => v.as_i64().filter(|n| (0..=crate::amount::TOP).contains(n)).ok_or_else(|| user("error.amount")),
    }
}

/// New money and where it goes, saved as one.
pub fn save(act: &Act, fresh: i64, rows: &HashMap<i64, i64>) -> Rpc {
    let book = act.book()?;
    let sum: i64 = rows.values().sum();
    if fresh + sum == 0 {
        return Err(user("error.amount"));
    }
    book.can_take(Place::Pool, fresh)?;
    if fresh > 0 {
        act.put("in", Place::Out, Place::Pool, fresh, "")?;
    }
    let after = act.book()?;
    after.can_give(Place::Pool, sum)?;
    let mut order: Vec<(&Goal, i64)> = rows.iter().filter(|r| *r.1 > 0).map(|(id, n)| Ok((after.live(*id)?, *n))).collect::<Out<_>>()?;
    order.sort_by_key(|r| r.0.turn());
    for (g, amount) in &order {
        after.can_take(Place::Goal(g.id), *amount)?;
        act.put("assign", Place::Pool, Place::Goal(g.id), *amount, "")?;
    }
    Ok(json!({ "count": order.len(), "sum": if sum > 0 { sum } else { fresh } }))
}
