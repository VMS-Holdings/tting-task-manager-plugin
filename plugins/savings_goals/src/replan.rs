//! Finds new months so that every month fits what the person can save. Who moves first is decided in `order.rs`; every month and
//! amount is worked out here.
use crate::acts::{self, Act};
use crate::amount::Money;
use crate::cal::Month;
use crate::goals::{Book, Calc, FAR, Goal};
use crate::order::{Facts, Mode, Order, Step};
use crate::rpc::{Out, Rpc, user};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

/// Months a goal may move in the first round and in the second.
const ROUNDS: [i64; 2] = [6, 12];

/// Monthly amounts are cut down to a multiple of this.
fn unit(money: &Money) -> i64 {
    match money.cur.as_str() {
        "KRW" => 10_000,
        "JPY" => 1_000,
        "CNY" | "BRL" => 5_000,
        _ => 1_000,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Set {
    pub due: Option<Month>,
    pub monthly: Option<i64>,
}

pub struct Row<'a> {
    pub goal: &'a Goal,
    pub was: Set,
    pub to: Set,
    reason: String,
}

fn need(g: &Goal, s: Set) -> i64 {
    Calc { due: s.due, monthly: s.monthly, ..g.calc }.need()
}

impl Row<'_> {
    pub fn need(&self) -> (i64, i64) {
        (need(self.goal, self.was), need(self.goal, self.to))
    }

    pub fn changed(&self) -> bool {
        self.was != self.to
    }
}

pub struct Plan<'a> {
    pub capacity: i64,
    pub rows: Vec<Row<'a>>,
    pub summary: String,
    can_move: bool,
}

pub fn facts(book: &Book) -> Vec<Facts> {
    let one = |g: &Goal| Facts {
        id: g.id,
        name: g.name.clone(),
        kind: g.kind.clone(),
        memo: g.memo.clone(),
        due: g.calc.due,
        months_left: g.calc.months(),
        percent: g.calc.percent(),
        need: if g.calc.late() { g.calc.left() } else { g.calc.need() },
        late: g.calc.late(),
        done: g.calc.done(),
        pos: g.pos,
    };
    book.active().map(one).collect()
}

/// `hand` holds the rows a person set: they stay as they are and only the others move.
pub fn plan<'a>(book: &'a Book, capacity: i64, order: &Order, hand: &HashMap<i64, Set>) -> Plan<'a> {
    let far = book.now.plus(FAR);
    let reasons: HashMap<i64, &String> = order.keep.iter().map(|(id, r)| (*id, r)).chain(order.shift.iter().map(|s| (s.id, &s.reason))).collect();
    let mut rows: Vec<Row> = book
        .shown()
        .into_iter()
        .map(|goal| {
            let was = Set { due: goal.calc.due, monthly: goal.calc.monthly };
            let to = hand.get(&goal.id).copied().unwrap_or(if goal.calc.late() { Set { due: Some(book.now), monthly: None } } else { was });
            Row { goal, was, to, reason: reasons.get(&goal.id).map(|r| r.to_string()).unwrap_or_default() }
        })
        .collect();
    let mut turns: Vec<(usize, Set, Month)> = vec![];
    for step in &order.shift {
        let Some(n) = rows.iter().position(|r| r.goal.id == step.id).filter(|_| !hand.contains_key(&step.id)) else { continue };
        if rows[n].goal.calc.done() || turns.iter().any(|t| t.0 == n) {
            continue;
        }
        let mut last = far;
        match step.month.filter(|(m, _)| *m >= book.now && *m <= far) {
            Some((m, Mode::At)) => {
                rows[n].to = Set { due: Some(m), monthly: None };
                continue;
            }
            Some((m, Mode::By)) => {
                rows[n].to.due = rows[n].to.due.map(|d| d.min(m));
                last = m;
            }
            None => {}
        }
        turns.push((n, rows[n].to, last));
    }
    let total = |rows: &[Row]| rows.iter().map(|r| need(r.goal, r.to)).sum::<i64>();
    for months in ROUNDS {
        for (n, first, last) in &turns {
            let goal = rows[*n].goal;
            if let Some(due) = first.due {
                let last = due.plus(months).min(*last);
                while total(&rows) > capacity && need(goal, rows[*n].to) > 0 && rows[*n].to.due.is_some_and(|d| d < last) {
                    rows[*n].to.due = rows[*n].to.due.map(|d| d.plus(1));
                }
                continue;
            }
            let short = total(&rows) - capacity;
            let now = need(goal, rows[*n].to);
            if short <= 0 || now == 0 {
                continue;
            }
            let least = if months == ROUNDS[0] { first.monthly.map_or(0, |m| (m + 1) / 2) } else { 0 };
            let cut = (now - short).max(0) / unit(&book.money) * unit(&book.money);
            let to = cut.max(least).min(now);
            rows[*n].to.monthly = Some(to).filter(|m| *m > 0);
        }
    }
    Plan { capacity, rows, summary: order.summary.clone(), can_move: !turns.is_empty() }
}

impl Plan<'_> {
    pub fn before(&self) -> i64 {
        self.rows.iter().map(|r| r.need().0).sum()
    }

    pub fn after(&self) -> i64 {
        self.rows.iter().map(|r| r.need().1).sum()
    }

    pub fn result(&self) -> &'static str {
        let changed = self.rows.iter().any(Row::changed);
        match (self.after() > self.capacity, changed) {
            (true, false) if !self.can_move => "all_kept",
            (true, _) => "short",
            (false, false) => "nothing",
            (false, true) => "fits",
        }
    }

    pub fn json(&self, app: &crate::app::App, book: &Book) -> Value {
        let result = self.result();
        let summary = match result {
            "fits" if !self.summary.is_empty() => self.summary.clone(),
            "fits" | "short" => app.env().texts.t(&book.money.lang, &format!("replan.fixed.summary_{result}"), &[]),
            _ => String::new(),
        };
        let row = |r: &Row| {
            let due = [r.was.due, r.to.due].map(|d| d.map(|m| m.to_string()));
            json!({
                "id": r.goal.id, "name": r.goal.name, "kind": r.goal.kind, "changed": r.changed(), "late": r.goal.calc.late(), "reason": r.reason,
                "due": if due == [None, None] { Value::Null } else { json!(due) }, "monthly": [r.was.monthly, r.to.monthly], "need": [r.need().0, r.need().1],
            })
        };
        json!({
            "token": book.token(), "capacity": self.capacity, "before": self.before(), "after": self.after(), "short": self.after() - self.capacity, "result": result,
            "late": self.rows.iter().any(|r| r.goal.calc.late()), "summary": summary, "changed": self.rows.iter().filter(|r| r.changed()).count(),
            "rows": self.rows.iter().map(row).collect::<Vec<_>>(),
        })
    }
}

/// `[{ id, due, monthly }]`.
pub fn hand(book: &Book, v: &Value) -> Out<HashMap<i64, Set>> {
    let one = |r: &Value| {
        let id = r["id"].as_i64().unwrap_or(0);
        let g = book.live(id)?;
        let kept = r["due"] == g.field("due");
        if let Some(key) = [("due", kept), ("monthly", false)].iter().filter(|f| !f.1).find_map(|(f, _)| crate::goals::wrong(f, &r[*f], book.now)) {
            return Err(user(key));
        }
        let due = r["due"].as_str().and_then(Month::read);
        Ok((id, Set { due, monthly: r["monthly"].as_i64().filter(|_| due.is_none()) }))
    };
    v.as_array().into_iter().flatten().map(one).collect()
}

pub fn save(act: &Act, capacity: i64, rows: &HashMap<i64, Set>) -> Rpc {
    let book = act.book()?;
    let mut count = 0;
    for (id, to) in rows {
        let g = book.live(*id)?;
        if (Set { due: g.calc.due, monthly: g.calc.monthly }) == *to {
            continue;
        }
        let fields = match to.due {
            Some(d) => Map::from_iter([("due".to_string(), json!(d.to_string()))]),
            None => Map::from_iter([("due".to_string(), Value::Null), ("monthly".to_string(), json!(to.monthly))]),
        };
        acts::update(act, *id, &fields, None)?;
        count += 1;
    }
    acts::set_capacity(act, Some(capacity))?;
    Ok(json!({ "count": count }))
}

pub fn order_json(o: &Order) -> Value {
    let step = |s: &Step| json!({ "id": s.id, "reason": s.reason, "month": s.month.map(|m| m.0.to_string()), "by": s.month.is_some_and(|m| m.1 == Mode::By) });
    json!({ "keep": o.keep.iter().map(|(id, r)| json!({ "id": id, "reason": r })).collect::<Vec<_>>(), "shift": o.shift.iter().map(step).collect::<Vec<_>>(), "summary": o.summary })
}

pub fn order_of(v: &Value) -> Order {
    let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
    let text = |r: &Value| r.as_str().unwrap_or_default().to_string();
    let step = |s: &Value| {
        let mode = if s["by"] == true { Mode::By } else { Mode::At };
        Some(Step { id: s["id"].as_i64()?, reason: text(&s["reason"]), month: s["month"].as_str().and_then(Month::read).map(|m| (m, mode)) })
    };
    Order { keep: list("keep").iter().filter_map(|k| Some((k["id"].as_i64()?, text(&k["reason"])))).collect(), shift: list("shift").iter().filter_map(step).collect(), summary: text(&v["summary"]) }
}
