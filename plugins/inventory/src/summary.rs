//! What came in, went out and was corrected in a period, by item and by day.
use crate::app::Cx;
use crate::rpc::{Out, Rpc, ids};
use crate::{clock, db, items, num};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Copy, Default)]
struct Sum {
    came: i64,
    went: i64,
    fixed: i64,
    end: i64,
}

impl Sum {
    fn add(&mut self, kind: &str, delta: i64) {
        match kind {
            "in" => self.came += delta,
            "out" => self.went -= delta,
            _ => self.fixed += delta,
        }
    }

    fn json(&self) -> Value {
        json!({ "in": num::qty(self.came), "out": num::qty(self.went), "adjust": num::qty(self.fixed), "end": num::qty(self.end) })
    }
}

type Rows = BTreeMap<i64, Sum>;

fn shown(rows: &Rows, refs: &HashMap<i64, Value>) -> (Vec<Value>, Value) {
    let mut total = Sum::default();
    let list = rows.iter().map(|(id, s)| {
        total.came += s.came;
        total.went += s.went;
        total.fixed += s.fixed;
        total.end += s.end;
        let mut row = s.json();
        row["item"] = refs.get(id).cloned().unwrap_or_default();
        row
    });
    let list = list.collect();
    (list, total.json())
}

/// Only the items of `ids` when it is given. One pass over the lines in the order of time. `end` of the whole period is the stock right before `to`.
pub fn make(cx: &Cx, args: &Value) -> Rpc {
    let (from, to) = (args["from"].as_i64().unwrap_or(i64::MIN), args["to"].as_i64().unwrap_or(i64::MAX));
    let sql = "SELECT t.at, t.kind, l.item_id, l.delta FROM tx_lines l JOIN txs t ON t.id = l.tx_id WHERE t.deleted_at IS NULL AND t.at < ?1 ORDER BY t.at, t.id";
    let lines: Vec<(i64, String, i64, i64)> = db::all(cx.c, sql, [to], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    let mut stock: HashMap<i64, i64> = HashMap::new();
    let mut whole = Rows::new();
    let mut days: Vec<(String, Rows)> = vec![];
    let mut until = i64::MIN;
    let only = args["ids"].is_array().then(|| ids(args, "ids").into_iter().collect::<HashSet<i64>>());
    for (at, kind, item, delta) in lines {
        if only.as_ref().is_some_and(|o| !o.contains(&item)) {
            continue;
        }
        let left = stock.entry(item).or_default();
        *left += delta;
        if at < from {
            continue;
        }
        if at >= until {
            let day = clock::day(at);
            until = clock::start(day.succ_opt().unwrap_or(day));
            days.push((day.to_string(), Rows::new()));
        }
        let Some((_, today)) = days.last_mut() else { continue };
        for rows in [&mut whole, today] {
            let sum = rows.entry(item).or_default();
            sum.add(&kind, delta);
            sum.end = *left;
        }
    }
    let refs = items::references(cx, &whole.keys().copied().collect::<Vec<_>>())?;
    let days: Vec<Value> = days
        .iter()
        .rev()
        .map(|(day, rows)| {
            let (rows, total) = shown(rows, &refs);
            json!({ "day": day, "rows": rows, "total": total })
        })
        .collect();
    let (rows, total) = shown(&whole, &refs);
    Ok(json!({ "rows": rows, "total": total, "days": days }))
}

/// The stock right after every line of every live record.
pub fn balances(cx: &Cx) -> Out<HashMap<(i64, i64), i64>> {
    let mut stock: HashMap<i64, i64> = HashMap::new();
    let sql = "SELECT t.id, l.item_id, l.delta FROM tx_lines l JOIN txs t ON t.id = l.tx_id WHERE t.deleted_at IS NULL ORDER BY t.at, t.id";
    let rows: Vec<(i64, i64, i64)> = db::all(cx.c, sql, [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let after = rows.into_iter().map(|(tx, item, delta)| {
        let left = stock.entry(item).or_default();
        *left += delta;
        ((tx, item), *left)
    });
    Ok(after.collect())
}
