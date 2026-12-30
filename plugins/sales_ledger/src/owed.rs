//! Which sales the money received has paid. The balance does not depend on this: it only tells whose balance it is.
use crate::cx::Cx;
use crate::rpc::{Out, user};
use crate::{day, db, sample};
use chrono::NaiveDate;
use rusqlite::params;
use serde_json::{Value, json};
use std::collections::HashMap;

/// Something to be paid: a sale, what was owed before the ledger began, or money given back with nothing against it.
#[derive(Debug, Clone, PartialEq)]
pub struct Due {
    pub kind: &'static str,
    pub sale_id: Option<i64>,
    pub seq: i64,
    pub date: String,
    pub due: String,
    pub total: i64,
    pub left: i64,
    /// Days past the due day while something is left.
    pub days: i64,
}

impl Due {
    pub fn number(&self) -> String {
        if self.sale_id.is_some() { format!("{}-{}", self.date, self.seq) } else { String::new() }
    }

    pub fn json(&self) -> Value {
        json!({ "kind": self.kind, "sale_id": self.sale_id, "number": self.number(), "date": self.date, "due": self.due,
            "total": self.total, "left": self.left, "overdue_days": self.days })
    }
}

/// Money that went into a sale. `payment_id` is null when a return or an earlier prepayment paid it.
pub struct Fill {
    pub payment_id: Option<i64>,
    pub sale_id: Option<i64>,
    pub amount: i64,
}

#[derive(Default)]
pub struct Book {
    pub balance: i64,
    pub prepaid: i64,
    pub dues: Vec<Due>,
    pub fills: Vec<Fill>,
}

impl Book {
    pub fn open(&self) -> impl Iterator<Item = &Due> {
        self.dues.iter().filter(|d| d.left > 0)
    }

    pub fn open_json(&self) -> Vec<Value> {
        self.open().map(Due::json).collect()
    }

    pub fn overdue(&self) -> i64 {
        self.dues.iter().filter(|d| d.days > 0).map(|d| d.left).sum()
    }

    /// Of the oldest one.
    pub fn days(&self) -> i64 {
        self.dues.iter().map(|d| d.days).max().unwrap_or(0)
    }
}

/// Money that can pay a sale.
struct Coin {
    date: String,
    payment_id: Option<i64>,
    to: Option<i64>,
    left: i64,
}

/// What one customer has, in the order it is filled in.
#[derive(Default)]
struct Deals {
    dues: Vec<Due>,
    coins: Vec<Coin>,
    back: i64,
    last_back: String,
}

impl Deals {
    fn fill(mut self, today: &str) -> Book {
        let mut fills = vec![];
        let mut pay = |coin: &mut Coin, due: &mut Due| {
            let amount = coin.left.min(due.left);
            if amount > 0 {
                (coin.left, due.left) = (coin.left - amount, due.left - amount);
                fills.push(Fill { payment_id: coin.payment_id, sale_id: due.sale_id, amount });
            }
        };
        // Stable: on one day returns were put in before payments, each in their own order.
        self.coins.sort_by(|a, b| a.date.cmp(&b.date));
        let at: HashMap<i64, usize> = self.dues.iter().enumerate().filter_map(|(n, d)| Some((d.sale_id?, n))).collect();
        for coin in &mut self.coins {
            if let Some(n) = coin.to.and_then(|id| at.get(&id)) {
                pay(coin, &mut self.dues[*n]);
            }
        }
        for coin in self.coins.iter_mut().rev() {
            let cut = coin.left.min(self.back);
            (coin.left, self.back) = (coin.left - cut, self.back - cut);
        }
        let mut coins = self.coins.iter_mut().peekable();
        for due in &mut self.dues {
            while due.left > 0 {
                let Some(coin) = coins.peek_mut() else { break };
                pay(coin, due);
                if coin.left == 0 {
                    coins.next();
                }
            }
        }
        if self.back > 0 {
            let (date, left) = (self.last_back, self.back);
            self.dues.push(Due { kind: "refund", sale_id: None, seq: 0, due: date.clone(), date, total: left, left, days: 0 });
        }
        for due in self.dues.iter_mut().filter(|d| d.left > 0 && d.due.as_str() < today) {
            due.days = day::read(today).zip(day::read(&due.due)).map_or(1, |(t, d)| (t - d).num_days());
        }
        let prepaid = self.coins.iter().map(|c| c.left).sum();
        let left: i64 = self.dues.iter().map(|d| d.left).sum();
        Book { balance: left - prepaid, prepaid, dues: self.dues, fills }
    }
}

/// Every customer's book, or one's. `without`: as if this payment had not been made.
pub fn books(cx: &Cx, only: Option<i64>, without: Option<i64>) -> Out<HashMap<i64, Book>> {
    read(cx, only, without, None)
}

/// Every customer's book as it stood at the end of a day, without the sample.
pub fn books_on(cx: &Cx, on: NaiveDate) -> Out<HashMap<i64, Book>> {
    read(cx, None, None, Some(on))
}

fn read(cx: &Cx, only: Option<i64>, without: Option<i64>, on: Option<NaiveDate>) -> Out<HashMap<i64, Book>> {
    let until = on.map_or("9999".into(), day::write);
    let (real, own) = if on.is_some() { (format!("{} IS NOT TRUE", sample::GOING), "sample = 0") } else { ("TRUE".into(), "TRUE") };
    let whose = |column: &str| if only.is_some() { format!("{column} = ?1") } else { "?1 IS NULL".into() };
    let mut all: HashMap<i64, Deals> = HashMap::new();
    let sql = format!("SELECT id, opening, opening_date, term_kind, term_days FROM customers WHERE {} AND {own}", whose("id"));
    let mut st = cx.c.prepare_cached(&sql)?;
    let mut rows = st.query([only])?;
    while let Some(r) = rows.next()? {
        let deals = all.entry(r.get(0)?).or_default();
        let (Some(opening), Some(date)) = (r.get::<_, Option<i64>>(1)?, r.get::<_, Option<String>>(2)?.filter(|d| *d <= until)) else { continue };
        if opening < 0 {
            deals.coins.push(Coin { date, payment_id: None, to: None, left: -opening });
        } else if opening > 0 {
            let due = day::read(&date).map_or_else(|| Ok(date.clone()), |d| Ok::<_, rusqlite::Error>(day::write(day::due(d, &r.get::<_, String>(3)?, r.get(4)?))))?;
            deals.dues.push(Due { kind: "opening", sale_id: None, seq: 0, date, due, total: opening, left: opening, days: 0 });
        }
    }
    let sql = format!("SELECT customer_id, id, date, seq, due, total, origin_id FROM sales WHERE {} AND date <= ?2 AND {real} ORDER BY date, seq", whose("customer_id"));
    let mut st = cx.c.prepare_cached(&sql)?;
    let mut rows = st.query(params![only, until])?;
    while let Some(r) = rows.next()? {
        let (Some(deals), total) = (all.get_mut(&r.get(0)?), r.get::<_, i64>(5)?) else { continue };
        let date = r.get(2)?;
        if total > 0 {
            deals.dues.push(Due { kind: "sale", sale_id: Some(r.get(1)?), seq: r.get(3)?, date, due: r.get(4)?, total, left: total, days: 0 });
        } else if total < 0 {
            deals.coins.push(Coin { date, payment_id: None, to: r.get(6)?, left: -total });
        }
    }
    let sql = format!("SELECT customer_id, id, date, amount, sale_id FROM payments WHERE {} AND id IS NOT ?2 AND date <= ?3 AND {real} ORDER BY date, id", whose("customer_id"));
    let mut st = cx.c.prepare_cached(&sql)?;
    let mut rows = st.query(params![only, without, until])?;
    while let Some(r) = rows.next()? {
        let (Some(deals), amount) = (all.get_mut(&r.get(0)?), r.get::<_, i64>(3)?) else { continue };
        let date = r.get(2)?;
        if amount > 0 {
            deals.coins.push(Coin { date, payment_id: Some(r.get(1)?), to: r.get(4)?, left: amount });
        } else {
            (deals.back, deals.last_back) = (deals.back - amount, date);
        }
    }
    let today = day::write(on.unwrap_or(cx.today));
    Ok(all.into_iter().map(|(id, deals)| (id, deals.fill(&today))).collect())
}

pub fn book(cx: &Cx, id: i64, without: Option<i64>) -> Out<Book> {
    books(cx, Some(id), without)?.remove(&id).ok_or_else(|| user("error.gone"))
}

/// What came before the ledger, plus sales, less money received.
pub fn balance(cx: &Cx, id: i64) -> Out<i64> {
    let sql = "SELECT coalesce((SELECT opening FROM customers WHERE id = ?1), 0) + (SELECT coalesce(sum(total), 0) FROM sales WHERE customer_id = ?1)
               - (SELECT coalesce(sum(amount), 0) FROM payments WHERE customer_id = ?1)";
    Ok(db::count(cx.c, sql, [id])?)
}

/// The balances of these customers with a change to each: `[{ id, name, before, after }]`.
pub fn shift(cx: &Cx, changes: &[(i64, i64)]) -> Out<Vec<Value>> {
    let mut out = vec![];
    for (id, change) in changes {
        let name: Option<String> = db::one(cx.c, "SELECT name FROM customers WHERE id = ?1", [id], |r| r.get(0))?;
        let before = balance(cx, *id)?;
        out.push(json!({ "id": id, "name": name, "before": before, "after": before + change }));
    }
    Ok(out)
}
