//! What other plugins know about a month. It is only shown: it goes into the month when the person says so.
//! A new place is one row of `SOURCES`, its id and call in `requires.plugins`, and what its answer means in `read`.
use crate::amount::{self, Style, TOP};
use crate::app::App;
use crate::book::{self, Items, Line, NAME_MAX, Owed, PRODUCT_MAX, STOCK_MAX, Stock};
use crate::rpc::{Out, Rpc, s, user};
use crate::view::View;
use crate::{day, db, sample};
use chrono::NaiveDate;
use rusqlite::{Connection, params};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::thread;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(5);
/// The words the app refuses with. Any other fault is a plugin that is there and did not answer.
const NOT_THERE: [&str; 5] = ["is not running", "requires.plugins", "is not in range", "does not provide", "method not found"];
const MONTHS: usize = 3;
const DECLINED: &str = "others.declined";

pub struct Source {
    pub list: &'static str,
    pub plugin: &'static str,
    method: &'static str,
}

pub const SOURCES: [Source; 4] = [
    Source { list: "sales", plugin: "sales_ledger", method: "sales_ledger_month_sales" },
    Source { list: "receivables", plugin: "sales_ledger", method: "sales_ledger_owed_on_day" },
    Source { list: "labor", plugin: "payroll", method: "payroll_month_pay" },
    Source { list: "stock", plugin: "inventory", method: "inventory_on_day" },
];

fn slot(source: &Source) -> String {
    format!("others.{}", source.list)
}

/// Asks the other plugins about the month and keeps what they say, for when one of them does not answer.
pub fn refresh(app: &App, month: &str) -> Out<()> {
    let today = app.today();
    let args = |x: &Source| if book::group(x.list).is_none() { json!({ "day": day::end(month, today).map(day::write) }) } else { json!({ "month": month }) };
    let answers: Vec<Result<Value, String>> = thread::scope(|scope| {
        let runs: Vec<_> = SOURCES.iter().map(|x| scope.spawn(move || app.host.plugin(x.plugin, x.method, args(x), LIMIT))).collect();
        runs.into_iter().map(|r| r.join().unwrap_or_else(|_| Err("stopped".into()))).collect()
    });
    let mut c = app.db()?;
    let tx = c.transaction()?;
    for (source, answer) in SOURCES.iter().zip(answers) {
        let was = db::setting(&tx, &slot(source))?;
        let mut months: BTreeMap<String, Value> = was.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.clone())).collect();
        let of_month = |v: &Value| v["month"] == month || v["day"].as_str().and_then(day::read).is_some_and(|d| day::month_of(d) == month);
        // A tool answers with a summary around it, an older call without.
        let answer = answer.map(|mut v| if v["result"].is_object() { v["result"].take() } else { v });
        match answer.and_then(|v| if of_month(&v) { Ok(v) } else { Err("not of the month".into()) }) {
            Ok(v) => {
                months.insert(month.into(), json!({ "answer": v, "read_on": day::write(today) }));
            }
            Err(e) if e.contains("not in the app") => {}
            Err(e) if NOT_THERE.iter().any(|w| e.contains(w)) => months.clear(),
            Err(e) => {
                eprintln!("{} not read: {e}", source.plugin);
                if let Some(kept) = months.get_mut(month) {
                    kept["late"] = json!(true);
                }
            }
        }
        while months.len() > MONTHS {
            let oldest = months.keys().find(|m| *m != month).cloned().unwrap_or_default();
            months.remove(&oldest);
        }
        let now = Value::Object(Map::from_iter(months));
        if now != was {
            db::put_setting(&tx, &slot(source), &now)?;
        }
    }
    Ok(tx.commit()?)
}

/// A line that came, or one that is here.
#[derive(Clone, Default, Hash)]
pub struct Row {
    pub key: String,
    pub name: String,
    pub amount: Option<i64>,
    counts: i64,
    oldest: Option<NaiveDate>,
    qty: Option<i64>,
    price: Option<i64>,
    out: Option<&'static str>,
    /// What comes has the same name, so both cannot stay.
    pub same_name: bool,
}

impl Row {
    fn line(l: &Line) -> Self {
        Row { key: l.key.clone(), name: l.name.clone(), amount: Some(l.amount), counts: l.amount, ..Row::default() }
    }

    fn owed(r: &Owed) -> Self {
        Row { key: r.key.clone(), name: r.name.clone(), amount: Some(r.balance), counts: r.balance.max(0), oldest: r.oldest, ..Row::default() }
    }

    fn stock(r: &Stock, items: &Items) -> Self {
        let (amount, out) = (r.amount(), r.out(items.get(&r.key)));
        let counts = amount.filter(|_| out.is_none()).unwrap_or(0);
        Row { key: r.key.clone(), name: r.name.clone(), amount, counts, qty: Some(r.qty), price: r.price, out, ..Row::default() }
    }

    fn figures(&self) -> Figures {
        (self.amount.unwrap_or(0), self.qty, self.price)
    }

    fn json(&self) -> Value {
        json!({ "key": self.key, "name": self.name, "amount": self.amount, "counts": self.counts, "oldest": self.oldest.map(day::write), "qty": self.qty, "out": self.out, "same_name": self.same_name })
    }
}

type Figures = (i64, Option<i64>, Option<i64>);

enum New {
    Line(Line),
    Owed(NaiveDate, Vec<(Owed, String)>),
    Stock(NaiveDate, Vec<(Stock, String)>),
}

struct Read {
    new: New,
    until: String,
    /// Products the other plugin has that could not be read.
    left: usize,
}

impl Read {
    fn rows(&self, items: &Items) -> Vec<Row> {
        match &self.new {
            New::Line(l) => vec![Row::line(l)],
            New::Owed(_, rows) => rows.iter().map(|r| Row::owed(&r.0)).collect(),
            New::Stock(_, rows) => rows.iter().map(|r| Row::stock(&r.0, items)).collect(),
        }
    }
}

pub struct Offer {
    pub source: &'static Source,
    read: Read,
    rows: Vec<Row>,
    no_currency: bool,
    pub sum: i64,
    pub now: Option<i64>,
    /// Lines the person wrote. They stay or go as the person says.
    pub own: Vec<Row>,
    pub none: bool,
    pub again: bool,
    read_on: Option<String>,
    declined: bool,
}

impl Offer {
    pub fn asks(&self) -> bool {
        self.none || !self.own.is_empty()
    }

    pub fn stamp(&self) -> String {
        let mut h = DefaultHasher::new();
        (&self.rows, &self.read.until, self.read.left, &self.own, self.none, self.now).hash(&mut h);
        format!("{:x}", h.finish())
    }

    pub fn after(&self, stay: &[String]) -> i64 {
        self.sum + self.own.iter().filter(|o| !o.same_name && stay.contains(&o.key)).map(|o| o.counts).sum::<i64>()
    }

    fn json(&self) -> Value {
        let all = |rows: &[Row]| rows.iter().map(Row::json).collect::<Vec<_>>();
        json!({ "list": self.source.list, "plugin": self.source.plugin, "sum": self.sum, "now": self.now, "until": self.read.until, "rows": all(&self.rows), "left": self.read.left, "no_currency": self.no_currency, "own": all(&self.own), "none": self.none, "asks": self.asks(),
            "again": self.again, "read_on": self.read_on, "declined": self.declined, "stamp": self.stamp() })
    }
}

/// A number that is missing here and that the other plugin does not give, and why.
pub struct Note {
    pub source: &'static Source,
    pub why: &'static str,
    pub currency: String,
    pub n: usize,
}

#[derive(Default)]
pub struct Others {
    pub offers: Vec<Offer>,
    pub notes: Vec<Note>,
}

impl Others {
    pub fn json(&self) -> Value {
        json!({ "offers": self.offers.iter().map(Offer::json).collect::<Vec<_>>(),
            "notes": self.notes.iter().map(|n| json!({ "list": n.source.list, "plugin": n.source.plugin, "why": n.why, "currency": n.currency, "n": n.n, "most": STOCK_MAX })).collect::<Vec<_>>() })
    }
}

/// A product of the inventory. Two that would have one name here are told apart by their code.
fn product(v: &View, r: &Value, met: &mut HashSet<String>) -> Option<(Stock, String)> {
    let qty = amount::read(&r["stock"].to_string(), Style::Comma)?.qty()?;
    let money = |k: &str| if r[k].is_null() { Some(None) } else { v.money.of_json(&r[k]).map(Some) };
    let (price, amount) = (money("price")?.filter(|p| *p > 0), money("amount")?);
    let (id, detail, sku) = (r["id"].to_string(), s(r, "detail"), s(r, "sku"));
    let tails = [vec![detail.as_str()], vec![detail.as_str(), sku.as_str()], vec![id.as_str()]];
    let name = tails.iter().map(|t| told_apart(&s(r, "name"), t)).find(|n| !n.is_empty() && met.insert(amount::key(n)))?;
    let given = amount.filter(|a| price.is_none_or(|p| book::by_price(qty, p) != *a));
    let mut row = Stock { id: 0, key: amount::key(&name), name, qty, price, given };
    if row.mismatch() {
        row.price = None;
    }
    Some((row, id))
}

fn told_apart(name: &str, by: &[&str]) -> String {
    let cut = |s: &str, most: usize| amount::clip(s).chars().take(most).collect::<String>();
    let tail = cut(&by.iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(", "), PRODUCT_MAX / 2);
    if tail.is_empty() { cut(name, PRODUCT_MAX) } else { format!("{} ({tail})", cut(name, PRODUCT_MAX - tail.chars().count() - 3)) }
}

/// What the answer comes to, why there is none and of how many products, or nothing to say.
fn read(v: &View, source: &Source, a: &Value) -> Option<Result<Read, (&'static str, usize)>> {
    let line = |amount: i64| New::Line(book::line(&v.say.t(&format!("from.line.{}", source.list), &[]), amount));
    let fits = |n: &i64| n.abs() <= TOP;
    let mut left = 0;
    let (new, until) = match source.list {
        "sales" => (line(a["supply"].as_i64().filter(|_| a["count"].as_i64() > Some(0)).filter(fits)?), s(a, "until")),
        "labor" => match (a["state"].as_str()?, a["pay"].as_i64().filter(fits)) {
            ("closed", Some(pay)) => (line(pay), String::new()),
            ("open", _) => return Some(Err(("open", 0))),
            ("one_person", _) => return Some(Err(("one_person", 0))),
            _ => return None,
        },
        "stock" => {
            let as_of = day::read(&s(a, "day"))?;
            let all = a["items"].as_array()?;
            let mut met = HashSet::new();
            let rows: Vec<(Stock, String)> = all.iter().filter_map(|r| product(v, r, &mut met)).collect();
            left = all.len() - rows.len() + a["unknown"].as_u64().unwrap_or(0) as usize;
            if rows.len() > STOCK_MAX {
                return Some(Err(("many", rows.len() + left)));
            }
            if rows.is_empty() {
                return (left > 0).then_some(Err(("left", left)));
            }
            (New::Stock(as_of, rows), s(a, "day"))
        }
        _ => {
            let as_of = day::read(&s(a, "day"))?;
            let one = |r: &Value| {
                let name: String = amount::clip(&s(r, "name")).chars().take(NAME_MAX).collect();
                let oldest = r["oldest"].as_str().and_then(day::read).filter(|d| *d <= as_of);
                let row = Owed { id: 0, key: amount::key(&name), name, balance: r["balance"].as_i64().filter(fits)?, oldest };
                (!row.key.is_empty()).then(|| (row, s(r, "id")))
            };
            let all: Vec<(Owed, String)> = a["rows"].as_array()?.iter().filter_map(one).collect();
            let ids: HashMap<String, String> = all.iter().rev().map(|(r, id)| (r.key.clone(), id.clone())).collect();
            let rows: Vec<Owed> = all.into_iter().map(|x| x.0).collect();
            let rows: Vec<(Owed, String)> = book::join_owed(&[], &rows, false).into_iter().map(|r| (r.clone(), ids[&r.key].clone())).collect();
            if rows.is_empty() {
                return None;
            }
            (New::Owed(as_of, rows), s(a, "day"))
        }
    };
    let same = s(a, "currency") == v.money.cur || no_currency(source, a);
    Some(if same { Ok(Read { new, until, left }) } else { Err(("currency", 0)) })
}

fn no_currency(source: &Source, a: &Value) -> bool {
    source.list == "stock" && a["currency"].is_null()
}

/// The lines of a month that came from another plugin and are still what came, by key.
fn unchanged(c: &Connection, month: &str, source: &Source, rows: &[Row]) -> Out<HashSet<String>> {
    let sql = "SELECT key, amount, qty, price FROM taken WHERE month = ?1 AND list = ?2 AND plugin = ?3";
    let took: HashMap<String, Figures> = db::all(c, sql, [month, source.list, source.plugin], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?, r.get(3)?))))?.into_iter().collect();
    Ok(rows.iter().filter(|r| took.get(&r.key) == Some(&r.figures())).map(|r| r.key.clone()).collect())
}

fn here(m: &book::Month, items: &Items, source: &Source) -> Vec<Row> {
    match book::group(source.list) {
        Some(g) => m.groups[g].iter().map(Row::line).collect(),
        None if source.list == "stock" => m.stock.iter().flat_map(|l| &l.rows).map(|r| Row::stock(r, items)).collect(),
        None => m.owed.iter().flat_map(|l| &l.rows).map(Row::owed).collect(),
    }
}

/// Which lines of the month being looked at came from where: `{ sales: { plugin, keys, all } }`.
pub fn origins(v: &View, c: &Connection) -> Rpc {
    let mut out = json!({});
    for source in &SOURCES {
        let rows = here(v.now(), &v.items, source);
        let keys = unchanged(c, &v.month, source, &rows)?;
        if !keys.is_empty() {
            out[source.list] = json!({ "plugin": source.plugin, "keys": keys, "all": keys.len() == rows.len() });
        }
    }
    Ok(out)
}

pub fn of(v: &View, c: &Connection) -> Out<Others> {
    let mut out = Others::default();
    if sample::months(c)?.contains(&v.month) {
        return Ok(out);
    }
    let m = v.now();
    let declined = db::setting(c, DECLINED)?;
    for source in &SOURCES {
        let kept = db::setting(c, &slot(source))?[&v.month].clone();
        let now = v.metric(source.list, m);
        let read = match read(v, source, &kept["answer"]) {
            Some(Ok(x)) => x,
            Some(Err((why, n))) => {
                if now.is_none() {
                    out.notes.push(Note { source, why, currency: s(&kept["answer"], "currency"), n });
                }
                continue;
            }
            None => continue,
        };
        let there = here(m, &v.items, source);
        let took = unchanged(c, &v.month, source, &there)?;
        let mut offer = Offer {
            source,
            rows: read.rows(&v.items),
            read,
            no_currency: no_currency(source, &kept["answer"]),
            sum: 0,
            now,
            own: vec![],
            none: book::group(source.list).is_some_and(|g| m.none[g]),
            again: !took.is_empty(),
            read_on: kept["late"].as_bool().and(kept["read_on"].as_str()).map(String::from),
            declined: declined[&v.month].as_array().is_some_and(|l| l.contains(&json!(source.list))),
        };
        offer.sum = offer.rows.iter().map(|r| r.counts).sum();
        let (came, mine): (HashSet<&str>, HashMap<&str, Figures>) = (offer.rows.iter().map(|r| r.key.as_str()).collect(), there.iter().map(|o| (o.key.as_str(), o.figures())).collect());
        let settled = match &offer.read.new {
            New::Line(l) => if took.is_empty() { !there.is_empty() && now == Some(l.amount) } else { there.iter().any(|o| took.contains(&o.key) && o.amount == Some(l.amount)) },
            _ => offer.rows.iter().all(|r| mine.get(r.key.as_str()) == Some(&r.figures())) && took.iter().all(|k| came.contains(k.as_str())),
        };
        if settled {
            continue;
        }
        offer.own = there.iter().filter(|o| !took.contains(&o.key)).map(|o| Row { same_name: came.contains(o.key.as_str()), ..o.clone() }).collect();
        out.offers.push(offer);
    }
    Ok(out)
}

/// `values`: the `list` and `stamp` of each one to put in, and in `stay` the keys of the person's own lines that are left.
/// All go in or none.
pub fn take(v: &View, c: &Connection, args: &Value) -> Rpc {
    let all = of(v, c)?;
    let before = book::snapshot(c, std::slice::from_ref(&v.month))?;
    let values = args["values"].as_array().map_or(&[][..], Vec::as_slice);
    let mut met = HashSet::new();
    for x in values {
        let offer = all.offers.iter().find(|o| x["list"] == o.source.list && x["stamp"] == o.stamp()).filter(|o| met.insert(o.source.list));
        let Some(offer) = offer else { return Err(user("error.others_changed")) };
        if offer.asks() && !x["stay"].is_array() {
            return Err(user("error.choose"));
        }
        let stay: Vec<String> = x["stay"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
        put(v, c, offer, &stay)?;
    }
    if met.is_empty() {
        return Err(user("error.nothing_on"));
    }
    for list in met {
        decline(c, &v.month, list, false)?;
    }
    book::touch(c, &v.money)?;
    db::put_setting(c, "undo", &json!({ "month": v.month, "before": before }))?;
    Ok(json!({ "month": v.month }))
}

fn put(v: &View, c: &Connection, offer: &Offer, stay: &[String]) -> Out<()> {
    let (m, source) = (v.now(), offer.source);
    let left = |key: &String| offer.own.iter().any(|o| o.key == *key && !o.same_name) && stay.contains(key);
    c.execute("DELETE FROM taken WHERE month = ?1 AND list = ?2", [&v.month, source.list])?;
    let mark = |r: &Row, id: &str| {
        let (amount, qty, price) = r.figures();
        let sql = "INSERT INTO taken (month, list, key, plugin, row, amount, qty, price) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)";
        c.execute(sql, params![v.month, source.list, r.key, source.plugin, id, amount, qty, price])
    };
    let as_of = |was: Option<NaiveDate>, new: NaiveDate, more: bool| was.filter(|_| more).map_or(new, |d| d.max(new));
    match (&offer.read.new, book::group(source.list)) {
        (New::Line(l), Some(g)) => {
            let mut lines: Vec<Line> = m.groups[g].iter().filter(|l| left(&l.key)).cloned().collect();
            lines.push(l.clone());
            book::set_lines(c, &v.month, g, &lines, false)?;
            mark(&Row::line(l), "")?;
        }
        (New::Owed(on, rows), _) => {
            let mut all: Vec<Owed> = rows.iter().map(|r| r.0.clone()).collect();
            all.extend(m.owed.iter().flat_map(|l| &l.rows).filter(|r| left(&r.key)).cloned());
            let day = as_of(m.owed.as_ref().map(|l| l.as_of), *on, all.len() > rows.len());
            book::set_owed(c, &v.month, day, &all, false)?;
            for (r, id) in rows {
                mark(&Row::owed(r), id)?;
            }
        }
        (New::Stock(on, rows), _) => {
            let mut all: Vec<Stock> = rows.iter().map(|r| r.0.clone()).collect();
            all.extend(m.stock.iter().flat_map(|l| &l.rows).filter(|r| left(&r.key)).cloned());
            let day = as_of(m.stock.as_ref().map(|l| l.as_of), *on, all.len() > rows.len());
            book::set_stock(c, &v.month, day, &all, false)?;
            for (r, id) in rows {
                mark(&Row::stock(r, &v.items), id)?;
            }
        }
        _ => {}
    }
    Ok(())
}

pub fn decline(c: &Connection, month: &str, list: &str, on: bool) -> Out<()> {
    let was = db::setting(c, DECLINED)?;
    let mut now = if was.is_object() { was.clone() } else { json!({}) };
    let mut lists: Vec<Value> = now[month].as_array().cloned().unwrap_or_default();
    lists.retain(|l| *l != list);
    if on && SOURCES.iter().any(|x| x.list == list) {
        lists.push(json!(list));
    }
    now[month] = json!(lists);
    if now != was {
        db::put_setting(c, DECLINED, &now)?;
    }
    Ok(())
}
