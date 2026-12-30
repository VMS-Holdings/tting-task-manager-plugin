//! What other plugins know about a month. It is only shown: it goes into the month when the person says so.
//! A new place is one row of `SOURCES`, its id and call in `requires.plugins`, and what its answer means in `read`.
use crate::amount::{self, TOP};
use crate::app::App;
use crate::book::{self, Line, NAME_MAX, Owed};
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

pub const SOURCES: [Source; 3] = [
    Source { list: "sales", plugin: "sales_ledger", method: "share.month_sales" },
    Source { list: "receivables", plugin: "sales_ledger", method: "share.receivables" },
    Source { list: "labor", plugin: "payroll", method: "share.month_pay" },
];

fn slot(source: &Source) -> String {
    format!("others.{}", source.list)
}

/// Asks the other plugins about the month and keeps what they say, for when one of them does not answer.
pub fn refresh(app: &App, month: &str) -> Out<()> {
    let today = app.today();
    let args = |x: &Source| if x.list == "receivables" { json!({ "day": day::end(month, today).map(day::write) }) } else { json!({ "month": month }) };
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

#[derive(Clone, Hash)]
pub struct Own {
    pub key: String,
    pub name: String,
    pub amount: i64,
    /// What comes has the same name, so both cannot stay.
    pub same_name: bool,
}

enum New {
    Line(Line),
    List(NaiveDate, Vec<(Owed, String)>),
}

pub struct Offer {
    pub source: &'static Source,
    new: New,
    until: String,
    pub sum: i64,
    pub now: Option<i64>,
    /// Lines the person wrote. They stay or go as the person says.
    pub own: Vec<Own>,
    pub none: bool,
    pub again: bool,
    read_on: Option<String>,
    declined: bool,
}

impl Offer {
    pub fn asks(&self) -> bool {
        self.none || !self.own.is_empty()
    }

    fn rows(&self) -> Vec<(&str, i64, Option<NaiveDate>)> {
        match &self.new {
            New::Line(l) => vec![(&l.name, l.amount, None)],
            New::List(_, rows) => rows.iter().map(|(r, _)| (r.name.as_str(), r.balance, r.oldest)).collect(),
        }
    }

    pub fn stamp(&self) -> String {
        let mut h = DefaultHasher::new();
        (self.rows(), &self.until, &self.own, self.none, self.now).hash(&mut h);
        format!("{:x}", h.finish())
    }

    pub fn after(&self, stay: &[String]) -> i64 {
        let counts = |n: i64| if self.source.list == "receivables" { n.max(0) } else { n };
        self.sum + self.own.iter().filter(|o| !o.same_name && stay.contains(&o.key)).map(|o| counts(o.amount)).sum::<i64>()
    }

    fn json(&self) -> Value {
        let own: Vec<Value> = self.own.iter().map(|o| json!({ "key": o.key, "name": o.name, "amount": o.amount, "same_name": o.same_name })).collect();
        let rows: Vec<Value> = self.rows().iter().map(|(name, amount, oldest)| json!({ "name": name, "amount": amount, "oldest": oldest.map(day::write) })).collect();
        json!({ "list": self.source.list, "plugin": self.source.plugin, "sum": self.sum, "now": self.now, "until": self.until, "rows": rows, "own": own, "none": self.none, "asks": self.asks(),
            "again": self.again, "read_on": self.read_on, "declined": self.declined, "stamp": self.stamp() })
    }
}

/// A number that is missing here and that the other plugin does not give, and why.
pub struct Note {
    pub source: &'static Source,
    pub why: &'static str,
    pub currency: String,
}

#[derive(Default)]
pub struct Others {
    pub offers: Vec<Offer>,
    pub notes: Vec<Note>,
}

impl Others {
    pub fn json(&self) -> Value {
        json!({ "offers": self.offers.iter().map(Offer::json).collect::<Vec<_>>(),
            "notes": self.notes.iter().map(|n| json!({ "list": n.source.list, "plugin": n.source.plugin, "why": n.why, "currency": n.currency })).collect::<Vec<_>>() })
    }
}

/// What the answer comes to: the lines and the last day they count, why there is none, or nothing to say.
fn read(v: &View, source: &Source, a: &Value) -> Option<Result<(New, String), &'static str>> {
    let line = |amount: i64| New::Line(book::line(&v.say.t(&format!("from.line.{}", source.list), &[]), amount));
    let fits = |n: &i64| n.abs() <= TOP;
    let got = match source.list {
        "sales" => (line(a["supply"].as_i64().filter(|_| a["count"].as_i64() > Some(0)).filter(fits)?), s(a, "until")),
        "labor" => match (a["state"].as_str()?, a["pay"].as_i64().filter(fits)) {
            ("closed", Some(pay)) => (line(pay), String::new()),
            ("open", _) => return Some(Err("open")),
            ("one_person", _) => return Some(Err("one_person")),
            _ => return None,
        },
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
            (New::List(as_of, rows), s(a, "day"))
        }
    };
    Some(if s(a, "currency") == v.money.cur { Ok(got) } else { Err("currency") })
}

/// The lines of a month that came from another plugin and are still what came, by key.
fn unchanged(c: &Connection, month: &str, source: &Source, rows: &[Own]) -> Out<HashSet<String>> {
    let sql = "SELECT key, amount FROM taken WHERE month = ?1 AND list = ?2 AND plugin = ?3";
    let took: HashMap<String, i64> = db::all(c, sql, [month, source.list, source.plugin], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    Ok(rows.iter().filter(|r| took.get(&r.key) == Some(&r.amount)).map(|r| r.key.clone()).collect())
}

fn here(m: &book::Month, source: &Source) -> Vec<Own> {
    let own = |name: &String, key: &String, amount: i64| Own { key: key.clone(), name: name.clone(), amount, same_name: false };
    match book::group(source.list) {
        Some(g) => m.groups[g].iter().map(|l| own(&l.name, &l.key, l.amount)).collect(),
        None => m.owed.iter().flat_map(|l| &l.rows).map(|r| own(&r.name, &r.key, r.balance)).collect(),
    }
}

/// Which lines of the month being looked at came from where: `{ sales: { plugin, keys, all } }`.
pub fn origins(v: &View, c: &Connection) -> Rpc {
    let mut out = json!({});
    for source in &SOURCES {
        let rows = here(v.now(), source);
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
        let (new, until) = match read(v, source, &kept["answer"]) {
            Some(Ok(x)) => x,
            Some(Err(why)) => {
                if now.is_none() {
                    out.notes.push(Note { source, why, currency: s(&kept["answer"], "currency") });
                }
                continue;
            }
            None => continue,
        };
        let there = here(m, source);
        let took = unchanged(c, &v.month, source, &there)?;
        let mut offer = Offer {
            source,
            new,
            until,
            sum: 0,
            now,
            own: vec![],
            none: book::group(source.list).is_some_and(|g| m.none[g]),
            again: !took.is_empty(),
            read_on: kept["late"].as_bool().and(kept["read_on"].as_str()).map(String::from),
            declined: declined[&v.month].as_array().is_some_and(|l| l.contains(&json!(source.list))),
        };
        let rows: Vec<(String, i64)> = offer.rows().iter().map(|(name, n, _)| (amount::key(name), *n)).collect();
        offer.sum = rows.iter().map(|(_, n)| if source.list == "receivables" { (*n).max(0) } else { *n }).sum();
        let has = |key: &str, n: i64| there.iter().any(|o| o.key == key && o.amount == n);
        let settled = match &offer.new {
            New::Line(l) => if took.is_empty() { !there.is_empty() && now == Some(l.amount) } else { there.iter().any(|o| took.contains(&o.key) && o.amount == l.amount) },
            New::List(..) => rows.iter().all(|(k, n)| has(k, *n)) && took.iter().all(|k| rows.iter().any(|r| r.0 == *k)),
        };
        if settled {
            continue;
        }
        offer.own = there.into_iter().filter(|o| !took.contains(&o.key)).map(|o| Own { same_name: rows.iter().any(|r| r.0 == o.key), ..o }).collect();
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
    let mark = |key: &str, row: &str, amount: i64| {
        c.execute("INSERT INTO taken (month, list, key, plugin, row, amount) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![v.month, source.list, key, source.plugin, row, amount])
    };
    match (&offer.new, book::group(source.list)) {
        (New::Line(l), Some(g)) => {
            let mut lines: Vec<Line> = m.groups[g].iter().filter(|l| left(&l.key)).cloned().collect();
            lines.push(l.clone());
            book::set_lines(c, &v.month, g, &lines, false)?;
            mark(&l.key, "", l.amount)?;
        }
        (New::List(as_of, rows), _) => {
            let mut all: Vec<Owed> = rows.iter().map(|r| r.0.clone()).collect();
            all.extend(m.owed.iter().flat_map(|l| &l.rows).filter(|r| left(&r.key)).cloned());
            let day = m.owed.as_ref().filter(|_| all.len() > rows.len()).map_or(*as_of, |l| l.as_of.max(*as_of));
            book::set_owed(c, &v.month, day, &all, false)?;
            for (r, id) in rows {
                mark(&r.key, id, r.balance)?;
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
