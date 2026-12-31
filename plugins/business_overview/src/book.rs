//! The company's months in the SQLite file. The screen, the draft and the tools all write through here.
use crate::amount::{self, Money, div_round};
use crate::rpc::{Out, user};
use crate::{day, db};
use chrono::NaiveDate;
use rusqlite::{Connection, params, types::Value as Sql};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

pub const GROUPS: [&str; 5] = ["sales", "purchase", "cogs", "labor", "other"];
pub const SALES: usize = 0;
pub const PURCHASE: usize = 1;
pub const COGS: usize = 2;
pub const LABOR: usize = 3;
pub const OTHER: usize = 4;

pub const NAME_MAX: usize = 80;
pub const PRODUCT_MAX: usize = 120;
pub const LINES_MAX: usize = 300;
pub const OWED_MAX: usize = 1000;
pub const STOCK_MAX: usize = 2000;
pub const PEOPLE_MAX: i64 = 100_000;

#[derive(Clone, Debug)]
pub struct Line {
    pub name: String,
    pub key: String,
    pub amount: i64,
}

#[derive(Clone, Debug)]
pub struct Owed {
    pub id: i64,
    pub name: String,
    pub key: String,
    pub balance: i64,
    pub oldest: Option<NaiveDate>,
}

#[derive(Clone, Debug)]
pub struct Stock {
    pub id: i64,
    pub name: String,
    pub key: String,
    pub qty: i64,
    pub price: Option<i64>,
    /// Written apart from the price.
    pub given: Option<i64>,
}

pub fn by_price(qty: i64, price: i64) -> i64 {
    div_round(qty as i128 * price as i128, 1000)
}

impl Stock {
    pub fn amount(&self) -> Option<i64> {
        self.given.or_else(|| self.price.map(|p| by_price(self.qty, p)))
    }

    /// Half a unit of the price for each piece is only a rounded price.
    pub fn mismatch(&self) -> bool {
        matches!((self.given, self.price), (Some(g), Some(p)) if (g - by_price(self.qty, p)).abs() * 2000 > self.qty.abs())
    }

    /// Why it does not count in the sum.
    pub fn out(&self, item: Option<&Item>) -> Option<&'static str> {
        if item.is_some_and(|i| i.not_stock) {
            Some("not_stock")
        } else if self.qty < 0 {
            Some("negative")
        } else if self.qty > 0 && self.amount().unwrap_or(0) == 0 {
            Some("no_price")
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Item {
    pub name: String,
    pub safety: Option<i64>,
    pub not_stock: bool,
}

pub type Items = HashMap<String, Item>;

/// How much of a safety stock is missing. As many as the safety stock is enough.
pub fn short(qty: i64, item: Option<&Item>) -> Option<i64> {
    let i = item.filter(|i| !i.not_stock)?;
    i.safety.filter(|s| qty >= 0 && qty < *s).map(|s| s - qty)
}

#[derive(Clone, Debug)]
pub struct List<T> {
    pub as_of: NaiveDate,
    pub rows: Vec<T>,
}

#[derive(Clone, Debug, Default)]
pub struct Month {
    pub groups: [Vec<Line>; 5],
    pub none: [bool; 5],
    pub people: Option<i64>,
    pub owed: Option<List<Owed>>,
    pub stock: Option<List<Stock>>,
}

impl Month {
    /// Nothing written is not 0.
    pub fn sum(&self, g: usize) -> Option<i64> {
        (self.none[g] || !self.groups[g].is_empty()).then(|| self.groups[g].iter().map(|l| l.amount).sum())
    }

    pub fn owed_sum(&self) -> Option<i64> {
        self.owed.as_ref().map(|l| l.rows.iter().map(|r| r.balance.max(0)).sum())
    }

    pub fn stock_sum(&self, items: &Items) -> Option<i64> {
        self.stock.as_ref().map(|l| l.rows.iter().filter(|r| r.out(items.get(&r.key)).is_none()).filter_map(Stock::amount).sum())
    }
}

pub fn group(id: &str) -> Option<usize> {
    GROUPS.iter().position(|g| *g == id)
}

/// Every month from `first` to `last`, with those that have nothing.
pub fn months(c: &Connection, first: &str, last: &str) -> Out<BTreeMap<String, Month>> {
    let mut out = BTreeMap::new();
    let mut m = first.to_string();
    while m.as_str() <= last {
        out.insert(m.clone(), Month::default());
        m = day::shift(&m, 1);
    }
    let range = [first, last];
    for (m, g, l) in db::all(c, "SELECT month, grp, name, key, amount FROM lines WHERE month BETWEEN ?1 AND ?2 ORDER BY id", range, |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, Line { name: r.get(2)?, key: r.get(3)?, amount: r.get(4)? }))
    })? {
        if let (Some(x), Some(g)) = (out.get_mut(&m), group(&g)) {
            x.groups[g].push(l);
        }
    }
    for (m, g) in db::all(c, "SELECT month, grp FROM nones WHERE month BETWEEN ?1 AND ?2", range, |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        if let (Some(x), Some(g)) = (out.get_mut(&m), group(&g)) {
            x.none[g] = true;
        }
    }
    for (m, n) in db::all(c, "SELECT month, n FROM people WHERE month BETWEEN ?1 AND ?2", range, |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))? {
        out.entry(m).or_default().people = Some(n);
    }
    for (what, m, d) in db::all(c, "SELECT what, month, as_of FROM lists WHERE month BETWEEN ?1 AND ?2", range, |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))? {
        let (Some(x), Some(as_of)) = (out.get_mut(&m), day::read(&d)) else { continue };
        if what == "stock" { x.stock = Some(List { as_of, rows: vec![] }) } else { x.owed = Some(List { as_of, rows: vec![] }) }
    }
    for (m, r) in db::all(c, "SELECT month, id, name, key, balance, oldest FROM receivables WHERE month BETWEEN ?1 AND ?2 ORDER BY id", range, |r| {
        let oldest: Option<String> = r.get(5)?;
        Ok((r.get::<_, String>(0)?, Owed { id: r.get(1)?, name: r.get(2)?, key: r.get(3)?, balance: r.get(4)?, oldest: oldest.and_then(|d| day::read(&d)) }))
    })? {
        if let Some(l) = out.get_mut(&m).and_then(|x| x.owed.as_mut()) {
            l.rows.push(r);
        }
    }
    for (m, r) in db::all(c, "SELECT month, id, name, key, qty, price, amount FROM stock WHERE month BETWEEN ?1 AND ?2 ORDER BY id", range, |r| {
        Ok((r.get::<_, String>(0)?, Stock { id: r.get(1)?, name: r.get(2)?, key: r.get(3)?, qty: r.get(4)?, price: r.get(5)?, given: r.get(6)? }))
    })? {
        if let Some(l) = out.get_mut(&m).and_then(|x| x.stock.as_mut()) {
            l.rows.push(r);
        }
    }
    Ok(out)
}

pub fn month(c: &Connection, m: &str) -> Out<Month> {
    Ok(months(c, m, m)?.remove(m).unwrap_or_default())
}

pub fn items(c: &Connection) -> Out<Items> {
    let rows = db::all(c, "SELECT key, name, safety, not_stock FROM items", [], |r| Ok((r.get(0)?, Item { name: r.get(1)?, safety: r.get(2)?, not_stock: r.get(3)? })))?;
    Ok(rows.into_iter().collect())
}

/// Months with anything in them, the latest first.
pub fn known(c: &Connection) -> Out<Vec<String>> {
    Ok(db::all(c, "SELECT month FROM lines UNION SELECT month FROM nones UNION SELECT month FROM people UNION SELECT month FROM lists ORDER BY month DESC", [], |r| r.get(0))?)
}

pub fn has_amounts(c: &Connection) -> Out<bool> {
    Ok(db::count(c, "SELECT EXISTS (SELECT 1 FROM lines) + EXISTS (SELECT 1 FROM receivables) + EXISTS (SELECT 1 FROM stock)", [])? > 0)
}

pub fn currency(c: &Connection, lang: &str) -> Out<String> {
    Ok(db::setting(c, "currency")?.as_str().map_or_else(|| amount::of_lang(lang).to_string(), String::from))
}

pub fn old_days(c: &Connection) -> Out<i64> {
    Ok(db::setting(c, "old_days")?.as_i64().unwrap_or(90))
}

pub fn set_currency(c: &Connection, cur: &str) -> Out<()> {
    if has_amounts(c)? && db::setting(c, "currency")? != json!(cur) {
        return Err(user("error.currency_fixed"));
    }
    if !amount::CURRENCIES.contains(&cur) {
        return Err(user("error.failed"));
    }
    db::put_setting(c, "currency", &json!(cur))?;
    Ok(db::bump(c)?)
}

/// After every change of the numbers: what was put in before cannot be undone any more, and the currency stays.
pub fn touch(c: &Connection, money: &Money) -> Out<()> {
    db::put_setting(c, "undo", &Value::Null)?;
    if db::setting(c, "currency")?.is_null() {
        db::put_setting(c, "currency", &json!(money.cur))?;
    }
    Ok(db::bump(c)?)
}

/// New rows with the names of the old ones that stay when merging. The same name twice is added up by `add`.
fn joined<T: Clone>(old: &[T], new: &[T], merge: bool, key: fn(&T) -> &str, add: fn(&mut T, &T)) -> Vec<T> {
    let mut fresh: Vec<T> = vec![];
    let mut at: HashMap<String, usize> = HashMap::new();
    for r in new {
        match at.get(key(r)) {
            Some(i) => add(&mut fresh[*i], r),
            None => {
                at.insert(key(r).to_string(), fresh.len());
                fresh.push(r.clone());
            }
        }
    }
    if !merge {
        return fresh;
    }
    let mut out: Vec<T> = old.iter().map(|o| at.remove(key(o)).map_or_else(|| o.clone(), |i| fresh[i].clone())).collect();
    let left: std::collections::HashSet<usize> = at.into_values().collect();
    out.extend(fresh.into_iter().enumerate().filter(|(i, _)| left.contains(i)).map(|(_, r)| r));
    out
}

pub fn join_lines(old: &[Line], new: &[Line], merge: bool) -> Vec<Line> {
    joined(old, new, merge, |l| &l.key, |a, b| a.amount += b.amount)
}

pub fn join_owed(old: &[Owed], new: &[Owed], merge: bool) -> Vec<Owed> {
    joined(old, new, merge, |l| &l.key, |a, b| {
        a.balance += b.balance;
        a.oldest = a.oldest.into_iter().chain(b.oldest).min();
    })
}

pub fn join_stock(old: &[Stock], new: &[Stock], merge: bool) -> Vec<Stock> {
    joined(old, new, merge, |l| &l.key, |a, b| {
        let sum = match (a.amount(), b.amount()) {
            (Some(x), Some(y)) => Some(x + y),
            (x, y) => x.or(y),
        };
        a.qty += b.qty;
        a.given = sum;
        a.price = sum.filter(|_| a.qty != 0).map(|s| div_round(s as i128 * 1000, a.qty as i128));
        // The price is only the average: the sum is not something apart from it.
        a.given = a.given.filter(|s| a.price.is_none_or(|p| by_price(a.qty, p) != *s));
    })
}

pub fn line(name: &str, amount: i64) -> Line {
    let name = amount::clip(name);
    Line { key: amount::key(&name), name, amount }
}

fn too_many(n: usize, most: usize) -> Out<()> {
    if n > most { Err(user("bad.many")) } else { Ok(()) }
}

/// What stays as it was keeps its mark of the sample.
fn marks<P: rusqlite::Params>(c: &Connection, sql: &str, p: P) -> Out<HashMap<String, bool>> {
    Ok(db::all(c, sql, p, |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect())
}

/// The lines of one group become `rows`.
pub fn set_lines(c: &Connection, m: &str, g: usize, rows: &[Line], sample: bool) -> Out<()> {
    too_many(rows.len(), LINES_MAX)?;
    let was = marks(c, "SELECT key || char(10) || name || char(10) || amount, sample FROM lines WHERE month = ?1 AND grp = ?2", (m, GROUPS[g]))?;
    c.execute("DELETE FROM lines WHERE month = ?1 AND grp = ?2", (m, GROUPS[g]))?;
    for l in rows {
        let sample = was.get(&format!("{}\n{}\n{}", l.key, l.name, l.amount)).copied().unwrap_or(sample);
        c.execute("INSERT INTO lines (month, grp, name, key, amount, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![m, GROUPS[g], l.name, l.key, l.amount, sample])?;
    }
    if !rows.is_empty() {
        c.execute("DELETE FROM nones WHERE month = ?1 AND grp = ?2", (m, GROUPS[g]))?;
    }
    Ok(())
}

pub fn set_none(c: &Connection, m: &str, g: usize, on: bool) -> Out<()> {
    if on {
        if db::count(c, "SELECT count(*) FROM lines WHERE month = ?1 AND grp = ?2", (m, GROUPS[g]))? == 0 {
            c.execute("INSERT OR IGNORE INTO nones (month, grp) VALUES (?1, ?2)", (m, GROUPS[g]))?;
        }
    } else {
        c.execute("DELETE FROM nones WHERE month = ?1 AND grp = ?2", (m, GROUPS[g]))?;
    }
    Ok(())
}

pub fn set_people(c: &Connection, m: &str, n: Option<i64>, sample: bool) -> Out<()> {
    match n {
        Some(n) => c.execute(
            "INSERT INTO people (month, n, sample) VALUES (?1, ?2, ?3) ON CONFLICT (month) DO UPDATE SET sample = sample AND (n = excluded.n OR excluded.sample), n = excluded.n",
            params![m, n, sample],
        )?,
        None => c.execute("DELETE FROM people WHERE month = ?1", [m])?,
    };
    Ok(())
}

pub fn set_as_of(c: &Connection, what: &str, m: &str, as_of: NaiveDate, sample: bool) -> Out<()> {
    c.execute(
        "INSERT INTO lists (what, month, as_of, sample) VALUES (?1, ?2, ?3, ?4) ON CONFLICT (what, month) DO UPDATE SET as_of = excluded.as_of",
        params![what, m, day::write(as_of), sample],
    )?;
    Ok(())
}

/// Rows that were read from here keep their id.
pub fn set_owed(c: &Connection, m: &str, as_of: NaiveDate, rows: &[Owed], sample: bool) -> Out<()> {
    too_many(rows.len(), OWED_MAX)?;
    let was = marks(c, "SELECT key || char(10) || name || char(10) || balance || char(10) || coalesce(oldest, ''), sample FROM receivables WHERE month = ?1", [m])?;
    c.execute("DELETE FROM receivables WHERE month = ?1", [m])?;
    if rows.is_empty() {
        c.execute("DELETE FROM lists WHERE what = 'receivables' AND month = ?1", [m])?;
        return Ok(());
    }
    set_as_of(c, "receivables", m, as_of, sample)?;
    for r in rows {
        let oldest = r.oldest.map(day::write);
        let sample = was.get(&format!("{}\n{}\n{}\n{}", r.key, r.name, r.balance, oldest.as_deref().unwrap_or(""))).copied().unwrap_or(sample);
        c.execute("INSERT INTO receivables (id, month, name, key, balance, oldest, sample) VALUES (nullif(?7, 0), ?1, ?2, ?3, ?4, ?5, ?6)", params![m, r.name, r.key, r.balance, oldest, sample, r.id])?;
    }
    Ok(())
}

pub fn set_stock(c: &Connection, m: &str, as_of: NaiveDate, rows: &[Stock], sample: bool) -> Out<()> {
    too_many(rows.len(), STOCK_MAX)?;
    const SAME: &str = "SELECT key || char(10) || name || char(10) || qty || char(10) || coalesce(price, '') || char(10) || coalesce(amount, ''), sample FROM stock WHERE month = ?1";
    let was = marks(c, SAME, [m])?;
    c.execute("DELETE FROM stock WHERE month = ?1", [m])?;
    if rows.is_empty() {
        c.execute("DELETE FROM lists WHERE what = 'stock' AND month = ?1", [m])?;
        return Ok(());
    }
    set_as_of(c, "stock", m, as_of, sample)?;
    let text = |n: Option<i64>| n.map_or(String::new(), |n| n.to_string());
    for r in rows {
        let sample = was.get(&format!("{}\n{}\n{}\n{}\n{}", r.key, r.name, r.qty, text(r.price), text(r.given))).copied().unwrap_or(sample);
        c.execute("INSERT INTO stock (id, month, name, key, qty, price, amount, sample) VALUES (nullif(?8, 0), ?1, ?2, ?3, ?4, ?5, ?6, ?7)", params![m, r.name, r.key, r.qty, r.price, r.given, sample, r.id])?;
    }
    Ok(())
}

/// `None` leaves that part as it is.
pub fn set_item(c: &Connection, name: &str, safety: Option<Option<i64>>, not_stock: Option<bool>, sample: bool) -> Out<()> {
    let key = amount::key(name);
    let was = db::one(c, "SELECT safety, not_stock, sample FROM items WHERE key = ?1", [&key], |r| Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, bool>(1)?, r.get::<_, bool>(2)?)))?;
    let (s0, n0, k0) = was.unwrap_or((None, false, sample));
    let (s, n) = (safety.unwrap_or(s0), not_stock.unwrap_or(n0));
    if was.is_some() && (s, n) == (s0, n0) || was.is_none() && s.is_none() && !n {
        return Ok(());
    }
    c.execute(
        "INSERT INTO items (key, name, safety, not_stock, sample) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (key) DO UPDATE SET safety = excluded.safety, not_stock = excluded.not_stock, sample = excluded.sample",
        params![key, amount::clip(name), s, n, sample && k0],
    )?;
    Ok(())
}

/// Whether the month has what a look is about.
pub fn to_look_at(c: &Connection, m: &str) -> Out<bool> {
    Ok(db::count(c, "SELECT EXISTS (SELECT 1 FROM lines WHERE month = ?1) + EXISTS (SELECT 1 FROM nones WHERE month = ?1) + EXISTS (SELECT 1 FROM lists WHERE month = ?1)", [m])? > 0)
}

/// `parts`: `amounts`, `receivables`, `stock`.
pub fn delete_month(c: &Connection, m: &str, parts: &[String]) -> Out<()> {
    for p in parts {
        match p.as_str() {
            "amounts" => {
                for t in ["lines", "nones", "people"] {
                    c.execute(&format!("DELETE FROM {t} WHERE month = ?1"), [m])?;
                }
                c.execute("DELETE FROM taken WHERE month = ?1 AND list NOT IN ('receivables', 'stock')", [m])?;
            }
            "receivables" | "stock" => {
                c.execute(&format!("DELETE FROM {p} WHERE month = ?1"), [m])?;
                c.execute("DELETE FROM lists WHERE what = ?1 AND month = ?2", (p, m))?;
                c.execute("DELETE FROM taken WHERE list = ?1 AND month = ?2", (p, m))?;
            }
            _ => {}
        }
    }
    if !to_look_at(c, m)? {
        c.execute("DELETE FROM looks WHERE month = ?1", [m])?;
    }
    Ok(())
}

const KEPT: [&str; 7] = ["lines", "nones", "people", "lists", "receivables", "stock", "taken"];

fn dump(c: &Connection, sql: &str, p: &[&str]) -> Out<Vec<Value>> {
    let mut q = c.prepare(sql)?;
    let n = q.column_count();
    let rows = q.query_map(rusqlite::params_from_iter(p), |r| {
        (0..n)
            .map(|i| {
                Ok(match r.get::<_, Sql>(i)? {
                    Sql::Integer(x) => json!(x),
                    Sql::Text(x) => json!(x),
                    _ => Value::Null,
                })
            })
            .collect::<rusqlite::Result<Vec<Value>>>()
    })?;
    Ok(rows.map(|r| r.map(Value::Array)).collect::<rusqlite::Result<_>>()?)
}

/// What an older version kept may have fewer columns: new ones only come at the end.
fn put_back(c: &Connection, table: &str, rows: &Value) -> Out<()> {
    let names = db::all(c, "SELECT name FROM pragma_table_info(?1) ORDER BY cid", [table], |r| r.get::<_, String>(0))?;
    for r in rows.as_array().into_iter().flatten().filter_map(Value::as_array) {
        let columns = names.iter().take(r.len()).map(String::as_str).collect::<Vec<_>>().join(", ");
        let marks = vec!["?"; r.len()].join(", ");
        let cells = r.iter().map(|v| v.as_i64().map(Sql::Integer).or_else(|| v.as_str().map(|s| Sql::Text(s.into()))).unwrap_or(Sql::Null));
        c.execute(&format!("INSERT OR REPLACE INTO {table} ({columns}) VALUES ({marks})"), rusqlite::params_from_iter(cells))?;
    }
    Ok(())
}

/// These months and the products as they are now.
pub fn snapshot(c: &Connection, months: &[String]) -> Out<Value> {
    let mut out = json!({ "items": dump(c, "SELECT * FROM items", &[])? });
    for m in months {
        for t in KEPT {
            out["months"][m][t] = Value::Array(dump(c, &format!("SELECT * FROM {t} WHERE month = ?1"), &[m])?);
        }
    }
    Ok(out)
}

pub fn restore(c: &Connection, snap: &Value) -> Out<()> {
    c.execute("DELETE FROM items", [])?;
    put_back(c, "items", &snap["items"])?;
    for (m, tables) in snap["months"].as_object().into_iter().flatten() {
        for t in KEPT {
            c.execute(&format!("DELETE FROM {t} WHERE month = ?1"), [m])?;
            put_back(c, t, &tables[t])?;
        }
    }
    Ok(())
}
