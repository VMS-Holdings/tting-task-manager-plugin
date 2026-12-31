//! What other plugins know that may belong in the budget. It is only offered: an entry is made when the person says so.
//! A new place is one row of `SOURCES`, and its id and call in `requires.plugins`.
use crate::amount::{Money, TOP};
use crate::app::App;
use crate::ledger::{self, Entry};
use crate::month::Month;
use crate::rpc::{Out, s, user};
use crate::{day, db};
use chrono::{Duration, NaiveDate};
use rusqlite::Connection;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::thread;
use std::time::Duration as Wait;

const LIMIT: Wait = Wait::from_secs(5);
/// The words the app refuses with. Any other fault is a plugin that is there and did not answer.
const NOT_THERE: [&str; 5] = ["is not running", "requires.plugins", "is not in range", "does not provide", "method not found"];
/// Months whose last answer is kept, the latest ones.
const MONTHS: usize = 3;
/// A payment is often written down on another day than the one it was planned for.
const SAME_PAYMENT: i64 = 3;
const NEAR: i64 = 7;
const ROWS: usize = 500;
pub const MARKS: [&str; 3] = ["done", "apart", "open"];

pub struct Source {
    pub id: &'static str,
    pub method: &'static str,
    kind: &'static str,
    category: &'static str,
    pay: Option<&'static str>,
    /// Its rows are things without an amount, offered together by day.
    things: bool,
}

const SUBS: &str = "subscriptions";
pub const SOURCES: [Source; 3] = [
    Source { id: SUBS, method: "subscriptions_month_payments", kind: "expense", category: "other", pay: None, things: false },
    Source { id: "quotes_invoices", method: "quotes_invoices_money_received", kind: "income", category: "side", pay: Some("bank"), things: false },
    Source { id: "grocery_list", method: "grocery_list_bought", kind: "expense", category: "grocery", pay: None, things: true },
];

#[derive(Clone, Debug)]
struct Row {
    id: String,
    name: String,
    date: NaiveDate,
    amount: i64,
    currency: String,
}

fn row(v: &Value, things: bool) -> Option<Row> {
    let (id, name) = (s(v, "id"), s(v, "name").split_whitespace().collect::<Vec<_>>().join(" "));
    let amount = if things { 0 } else { v["amount"].as_i64().filter(|n| (1..=TOP).contains(n))? };
    let fits = !id.is_empty() && id.len() <= 200 && (!things || !name.is_empty());
    fits.then_some(Row { id, name: name.chars().take(200).collect(), date: day::read(&s(v, "date"))?, amount, currency: s(v, "currency") })
}

fn key(source: &Source) -> String {
    format!("offers.{}", source.id)
}

/// Asks the other plugins about a month and keeps what they say, for when one of them does not answer.
pub fn refresh(app: &App, month: &str) -> Out<()> {
    let answers: Vec<Result<Value, String>> = thread::scope(|scope| {
        let ask = |x: &'static Source| scope.spawn(move || app.host.plugin(x.id, x.method, json!({ "month": month }), LIMIT));
        let runs: Vec<_> = SOURCES.iter().map(ask).collect();
        runs.into_iter().map(|r| r.join().unwrap_or_else(|_| Err("stopped".into()))).collect()
    });
    let mut c = app.db()?;
    let tx = c.transaction()?;
    for (source, answer) in SOURCES.iter().zip(answers) {
        let was = db::setting(&tx, &key(source))?;
        let mut months: BTreeMap<String, Value> = was.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.clone())).collect();
        let answer = answer.map(|v| v["result"].clone()).and_then(|v| if v["month"] == month && v["rows"].is_array() { Ok(v["rows"].clone()) } else { Err("not the rows of the month".into()) });
        match answer {
            Ok(rows) => {
                months.insert(month.into(), json!({ "rows": rows, "read_on": day::write(app.today()) }));
            }
            Err(e) if e.contains("not in the app") => {}
            Err(e) if NOT_THERE.iter().any(|w| e.contains(w)) => months.clear(),
            Err(e) => {
                eprintln!("{} not read: {e}", source.id);
                if let Some(kept) = months.get_mut(month) {
                    kept["late"] = json!(true);
                }
            }
        }
        while months.len() > MONTHS && months.pop_first().is_some() {}
        let now = Value::Object(Map::from_iter(months));
        if now != was {
            db::put_setting(&tx, &key(source), &now)?;
        }
    }
    Ok(tx.commit()?)
}

#[derive(Clone, Debug)]
pub struct Offer {
    pub source: &'static Source,
    pub rows: Vec<String>,
    pub date: NaiveDate,
    pub name: String,
    pub amount: Option<i64>,
    pub category: String,
    /// An entry that may be the same thing. Only the person can tell.
    pub twin: Option<Entry>,
}

impl std::fmt::Debug for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.id)
    }
}

impl Offer {
    /// For an assistant, which names one offer at a time.
    pub fn id(&self) -> String {
        if self.source.things { format!("{}|{}", self.source.id, day::write(self.date)) } else { format!("{}|{}", self.source.id, self.rows[0]) }
    }

    pub fn origin(&self) -> Value {
        json!({ "plugin": self.source.id, "rows": self.rows })
    }

    pub fn entry(&self) -> Value {
        json!({ "kind": self.source.kind, "date": day::write(self.date), "category": self.category, "method": self.source.pay, "memo": memo(&self.name) })
    }

    fn json(&self) -> Value {
        json!({ "from": self.origin(), "type": self.source.kind, "date": day::write(self.date), "name": self.name, "memo": memo(&self.name), "amount": self.amount,
            "category": self.category, "method": self.source.pay, "twin": self.twin.as_ref().map(Entry::json) })
    }
}

/// `milk, eggs +3`: whole names only, as long as they fit.
fn memo(name: &str) -> String {
    if name.chars().count() <= ledger::MEMO {
        return name.into();
    }
    let names: Vec<&str> = name.split(", ").collect();
    let fits = |n: usize| format!("{} +{}", names[..n].join(", "), names.len() - n);
    (1..names.len()).rev().map(fits).find(|t| t.chars().count() <= ledger::MEMO).unwrap_or_else(|| ledger::clip(name))
}

/// Subscription payments of a month next to its budget.
#[derive(Default, Debug)]
pub struct Planned {
    pub count: i64,
    pub amount: i64,
    /// Looks like an entry that is there: in no sum until the person tells.
    pub unsure: i64,
    pub unsure_amount: i64,
    pub written: i64,
    /// What stays of the budget when the payments not written down go out too.
    pub left: Option<i64>,
}

#[derive(Default, Debug)]
pub struct Offers {
    pub rows: Vec<Offer>,
    pub planned: Option<Planned>,
    /// Rows left out because they are in another currency.
    pub other: Vec<(&'static str, i64)>,
    /// Plugins that did not answer, with the day of what is shown.
    pub late: Vec<(&'static str, String)>,
}

impl Offers {
    pub fn json(&self) -> Value {
        let planned = self.planned.as_ref().map(|p| json!({ "count": p.count, "amount": p.amount, "unsure": p.unsure, "unsure_amount": p.unsure_amount, "written": p.written, "left": p.left }));
        json!({ "rows": self.rows.iter().map(Offer::json).collect::<Vec<_>>(), "planned": planned, "other": Map::from_iter(self.other.iter().map(|(id, n)| (id.to_string(), json!(n)))),
            "late": Map::from_iter(self.late.iter().map(|(id, on)| (id.to_string(), json!(on)))) })
    }
}

/// One name is inside the other, apart from spaces and capitals.
fn alike(a: &str, b: &str) -> bool {
    let bare = |x: &str| x.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let (a, b) = (bare(a), bare(b));
    let short = if a.len() < b.len() { &a } else { &b };
    short.chars().count() >= if short.is_ascii() { 3 } else { 2 } && (a.contains(&b) || b.contains(&a))
}

fn day_of(e: &Entry) -> NaiveDate {
    day::read(&e.date).unwrap_or_default()
}

fn apart(a: NaiveDate, b: NaiveDate) -> i64 {
    (a - b).num_days().abs()
}

#[derive(Default)]
struct Past {
    /// Entry by row, while the entry is there.
    entered: HashMap<String, i64>,
    marks: HashMap<String, String>,
}

fn past(c: &Connection) -> Out<HashMap<String, Past>> {
    let all = db::all(c, "SELECT o.plugin, o.row, o.mark, e.id FROM offers o LEFT JOIN entries e ON e.id = o.entry_id", [], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<i64>>(3)?))
    })?;
    let mut out: HashMap<String, Past> = HashMap::new();
    for (plugin, row, mark, entry) in all {
        let of = out.entry(plugin).or_default();
        if let Some(id) = entry {
            of.entered.insert(row.clone(), id);
        }
        if let Some(mark) = mark {
            of.marks.insert(row, mark);
        }
    }
    Ok(out)
}

/// The rows that are written down although they were not taken from an offer: the same name and amount at nearly the same day.
/// One entry stands for one row.
fn written(rows: &[&Row], entries: &[&Entry]) -> (HashSet<String>, HashSet<i64>) {
    let mut pairs: Vec<(i64, &Row, i64)> = vec![];
    for r in rows {
        let same = |e: &&&Entry| e.amount == r.amount && !e.memo.is_empty() && ledger::same(&e.memo) == ledger::same(&ledger::clip(&r.name));
        pairs.extend(entries.iter().filter(same).map(|e| (apart(day_of(e), r.date), *r, e.id)).filter(|p| p.0 <= SAME_PAYMENT));
    }
    pairs.sort_by_key(|p| p.0);
    let (mut of_rows, mut of_entries) = (HashSet::new(), HashSet::new());
    for (_, r, id) in pairs {
        if !of_rows.contains(&r.id) && !of_entries.contains(&id) {
            of_rows.insert(r.id.clone());
            of_entries.insert(id);
        }
    }
    (of_rows, of_entries)
}

/// Works out what to offer for a month from the answers kept last.
pub fn of(c: &Connection, money: &Money, m: &Month, today: NaiveDate) -> Out<Offers> {
    let Some((first, last)) = day::month(&m.name) else { return Ok(Offers::default()) };
    let near = ledger::between(c, first - Duration::days(NEAR), last + Duration::days(NEAR))?;
    let past = past(c)?;
    let none = Past::default();
    let in_month = |d: NaiveDate| (first..=last).contains(&d);
    let mut out = Offers::default();
    for source in &SOURCES {
        let kept = db::setting(c, &key(source))?[&m.name].clone();
        if kept.is_null() {
            continue;
        }
        if kept["late"] == true {
            out.late.push((source.id, s(&kept, "read_on")));
        }
        let Past { entered, marks } = past.get(source.id).unwrap_or(&none);
        let coming = source.id == SUBS;
        let rows: Vec<Row> = kept["rows"].as_array().into_iter().flatten().filter_map(|v| row(v, source.things)).filter(|r| in_month(r.date) && (coming || r.date <= today)).collect();
        let (rows, other): (Vec<Row>, Vec<Row>) = rows.into_iter().partition(|r| source.things || r.currency == money.cur);
        if !other.is_empty() {
            out.other.push((source.id, other.len() as i64));
        }

        // An entry taken from a row that is there no more, such as a payment whose day was changed, may be one of the rows now.
        let there: HashSet<&str> = rows.iter().map(|r| r.id.as_str()).collect();
        let used: HashSet<i64> = entered.iter().filter(|(row, _)| there.contains(row.as_str())).map(|x| *x.1).collect();
        let gone: HashSet<i64> = entered.values().copied().collect();
        let elsewhere: HashSet<i64> = past.iter().filter(|(id, _)| *id != source.id).flat_map(|(_, p)| p.entered.values().copied()).collect();
        let free: Vec<&Entry> = near
            .iter()
            .filter(|e| e.kind == source.kind && e.amount > 0 && !e.sample && !used.contains(&e.id) && !elsewhere.contains(&e.id) && (!gone.contains(&e.id) || in_month(day_of(e))))
            .collect();
        let open: Vec<&Row> = rows.iter().filter(|r| !entered.contains_key(&r.id) && marks.get(&r.id).is_none_or(|m| m != "done")).collect();
        let told_apart = |r: &Row| marks.get(&r.id).is_some_and(|m| m == "apart");

        if source.things {
            let mut days: BTreeMap<NaiveDate, Vec<&Row>> = BTreeMap::new();
            for r in open {
                days.entry(r.date).or_default().push(r);
            }
            for (date, things) in days {
                let mut seen = HashSet::new();
                let names: Vec<&str> = things.iter().filter(|r| seen.insert(ledger::same(&r.name))).map(|r| r.name.as_str()).collect();
                let twin = free.iter().find(|e| e.category == source.category && day_of(e) == date).filter(|_| !things.iter().all(|r| told_apart(r)));
                let rows = things.iter().map(|r| r.id.clone()).collect();
                out.rows.push(Offer { source, rows, date, name: names.join(", "), amount: None, category: source.category.into(), twin: twin.map(|e| (*e).clone()) });
            }
            continue;
        }

        let (known, taken) = written(&open, &free);
        let mut planned = Planned { written: (known.len() + rows.iter().filter(|r| entered.contains_key(&r.id)).count()) as i64, ..Planned::default() };
        for r in open.into_iter().filter(|r| !known.contains(&r.id)) {
            let may = |e: &&&Entry| !taken.contains(&e.id) && ((in_month(day_of(e)) && alike(&e.memo, &r.name)) || (e.amount == r.amount && apart(day_of(e), r.date) <= NEAR));
            let twin = free.iter().filter(may).min_by_key(|e| (!alike(&e.memo, &r.name), apart(day_of(e), r.date))).filter(|_| !told_apart(r));
            if twin.is_some() {
                (planned.unsure, planned.unsure_amount) = (planned.unsure + 1, planned.unsure_amount + r.amount);
            } else {
                (planned.count, planned.amount) = (planned.count + 1, planned.amount + r.amount);
            }
            if r.date <= today || twin.is_some() {
                let category = if coming { ledger::learned(c, source.kind, &ledger::clip(&r.name))? } else { None };
                out.rows.push(Offer {
                    source,
                    rows: vec![r.id.clone()],
                    date: r.date,
                    name: r.name.clone(),
                    amount: Some(r.amount),
                    category: category.unwrap_or_else(|| source.category.into()),
                    twin: twin.map(|e| (*e).clone()),
                });
            }
        }
        if coming && last >= today && planned.count + planned.unsure > 0 {
            planned.left = m.budget("total").map(|b| b - m.spend - planned.amount);
            out.planned = Some(planned);
        }
    }
    out.rows.sort_by_key(|r| std::cmp::Reverse(r.date));
    Ok(out)
}

fn rows_of(from: &Value) -> Out<(&'static str, Vec<&str>)> {
    let source = SOURCES.iter().find(|x| from["plugin"] == x.id);
    let rows: Vec<&str> = from["rows"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|r| !r.is_empty() && r.len() <= 200).collect();
    source.filter(|_| (1..=ROWS).contains(&rows.len())).map(|x| (x.id, rows)).ok_or_else(|| user("error.failed"))
}

pub fn take(c: &Connection, from: &Value, entry: i64) -> Out<()> {
    let (plugin, rows) = rows_of(from)?;
    for row in rows {
        if db::count(c, "SELECT count(*) FROM offers o JOIN entries e ON e.id = o.entry_id WHERE o.plugin = ?1 AND o.row = ?2", (plugin, row))? > 0 {
            return Err(user("error.offer_taken"));
        }
        c.execute("INSERT INTO offers (plugin, row, entry_id) VALUES (?1, ?2, ?3) ON CONFLICT (plugin, row) DO UPDATE SET entry_id = excluded.entry_id, mark = NULL", (plugin, row, entry))?;
    }
    Ok(())
}

pub fn mark(c: &Connection, from: &[Value], mark: &str) -> Out<()> {
    if !MARKS.contains(&mark) {
        return Err(user("error.failed"));
    }
    let mark = Some(mark).filter(|m| *m != "open");
    for one in from {
        let (plugin, rows) = rows_of(one)?;
        for row in rows {
            c.execute("INSERT INTO offers (plugin, row, mark) VALUES (?1, ?2, ?3) ON CONFLICT (plugin, row) DO UPDATE SET mark = excluded.mark", (plugin, row, mark))?;
        }
    }
    Ok(db::bump(c)?)
}

/// Offers the person put aside, by the id `Offer::id` gives while the plugin still tells of them.
pub fn put_aside(c: &Connection, month: &str) -> Out<Vec<(String, Value, String)>> {
    let past = past(c)?;
    let mut out = vec![];
    for source in &SOURCES {
        let kept = db::setting(c, &key(source))?[month]["rows"].clone();
        let Some(of) = past.get(source.id) else { continue };
        let done = |r: &Row| of.marks.get(&r.id).is_some_and(|m| m == "done") && !of.entered.contains_key(&r.id);
        let mut by: BTreeMap<String, Vec<Row>> = BTreeMap::new();
        for r in kept.as_array().into_iter().flatten().filter_map(|v| row(v, source.things)).filter(done) {
            let id = if source.things { day::write(r.date) } else { r.id.clone() };
            by.entry(format!("{}|{id}", source.id)).or_default().push(r);
        }
        for (id, rows) in by {
            let name = rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>().join(", ");
            out.push((id, json!({ "plugin": source.id, "rows": rows.iter().map(|r| &r.id).collect::<Vec<_>>() }), name));
        }
    }
    Ok(out)
}

pub fn months(c: &Connection) -> Out<Vec<String>> {
    let mut all = vec![];
    for source in &SOURCES {
        all.extend(db::setting(c, &key(source))?.as_object().into_iter().flatten().map(|x| x.0.clone()));
    }
    all.sort();
    all.dedup();
    Ok(all)
}
