//! Six made-up goals with two months of money, to look around. Amounts are in won.
use crate::acts::{self, Act, Fields};
use crate::db;
use crate::ledger::{self, New, Place};
use crate::rpc::{Out, Rpc, user};
use chrono::Datelike;
use rusqlite::params;
use serde_json::{Value, json};

struct Made {
    kind: &'static str,
    target: i64,
    /// Months from this one.
    due: Option<i64>,
    monthly: Option<i64>,
    start: i64,
    put: i64,
}

const fn made(kind: &'static str, target: i64, due: i64, start: i64, put: i64) -> Made {
    Made { kind, target, due: Some(due), monthly: None, start, put }
}

/// In the order of the names in `sample.names`.
const MADE: [Made; 6] = [
    made("travel", 3_000_000, 6, 650_000, 250_000),
    made("gadget", 1_800_000, 4, 600_000, 200_000),
    made("event", 300_000, 2, 50_000, 50_000),
    made("home", 10_000_000, 15, 4_470_000, 330_000),
    made("bill", 840_000, 8, 210_000, 70_000),
    Made { kind: "emergency", target: 5_000_000, due: None, monthly: Some(100_000), start: 1_500_000, put: 0 },
];
const A_MONTH: i64 = 900_000;

pub fn load(act: &Act) -> Rpc {
    let book = act.book()?;
    if !book.goals.is_empty() || ledger::any(act.c)? {
        return Err(user("error.sample_there"));
    }
    let won = |n: i64| book.money.of_won(n);
    let names = act.app.env().texts.t(&book.money.lang, "sample.names", &[]);
    let last = book.now.plus(-1).first_day().unwrap_or(book.today);
    let days = [last, last.with_day(25).unwrap_or(last), book.now.first_day().unwrap_or(book.today)].map(crate::day::write);
    let put = |n: usize, kind: &str, from: Place, to: Place, amount: i64| {
        ledger::put(act.c, &New { batch: &format!("{}-{n}", act.batch), day: &days[n], kind, from, to, amount: won(amount), memo: "", sample: true })
    };
    let mut ids = vec![];
    for (m, name) in MADE.iter().zip(names.split('|')) {
        let f = Fields { name: name.trim().into(), kind: m.kind.into(), target: won(m.target), due: m.due.map(|n| book.now.plus(n)), monthly: m.monthly.map(won), memo: String::new(), start: 0 };
        let id = acts::insert(act, &f, true)?;
        put(0, "start", Place::Out, Place::Goal(id), m.start)?;
        ids.push(id);
    }
    put(1, "in", Place::Out, Place::Pool, A_MONTH)?;
    for (m, id) in MADE.iter().zip(&ids).filter(|x| x.0.put > 0) {
        put(1, "assign", Place::Pool, Place::Goal(*id), m.put)?;
    }
    put(2, "in", Place::Out, Place::Pool, A_MONTH)?;
    if book.capacity.is_none() {
        db::put_setting(act.c, "capacity", &json!(won(A_MONTH)))?;
        db::put_setting(act.c, "sample_capacity", &json!(won(A_MONTH)))?;
    }
    Ok(json!({}))
}

/// Money of the sample that ended up in a goal of the person's own stays there, as money the goal had from the start.
fn to_start(act: &Act, goal: i64, amount: i64) -> Out<()> {
    act.c.execute("UPDATE moves SET amount = amount + ?2 WHERE kind = 'start' AND dst_goal = ?1", [goal, amount])?;
    Ok(())
}

pub fn clear(act: &Act) -> Rpc {
    let rows = ledger::moves(act.c)?;
    let sample = |p: Place| rows.iter().any(|m| m.sample && m.kind == "start" && m.to == p);
    for m in &rows {
        if let (true, false, Place::Goal(to)) = (sample(m.from), sample(m.to), m.to) {
            to_start(act, to, m.amount)?;
        }
    }
    ledger::drop_sample_rows(act.c)?;
    act.c.execute("DELETE FROM goals WHERE sample", [])?;
    let mut short = -act.book()?.pool;
    let rows = ledger::moves(act.c)?;
    for m in rows.iter().rev().filter(|m| m.from == Place::Pool) {
        let Place::Goal(to) = m.to else { continue };
        let n = m.amount.min(short);
        if n <= 0 {
            break;
        }
        to_start(act, to, n)?;
        if n == m.amount {
            act.c.execute("DELETE FROM moves WHERE seq = ?1", [m.seq])?;
        } else {
            act.c.execute("UPDATE moves SET amount = amount - ?2 WHERE seq = ?1", params![m.seq, n])?;
        }
        short -= n;
    }
    for m in rows.iter().rev().filter(|m| m.kind == "out") {
        if short <= 0 {
            break;
        }
        act.c.execute("DELETE FROM moves WHERE seq = ?1", [m.seq])?;
        short -= m.amount;
    }
    let given = db::setting(act.c, "sample_capacity")?;
    if given.is_i64() && given == db::setting(act.c, "capacity")? {
        db::put_setting(act.c, "capacity", &Value::Null)?;
    }
    db::put_setting(act.c, "sample_capacity", &Value::Null)?;
    Ok(json!({}))
}
