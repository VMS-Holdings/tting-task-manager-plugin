//! What is kept, read as one book of a project, and how a change is refused.
use crate::money::{self, A, MOST};
use chrono::{Local, NaiveDate};
use plugin_kit::Env;
use plugin_kit::db;
use plugin_kit::rpc::{Fault, Out, USER_ERROR};
use plugin_kit::rusqlite::{self, Connection, Row};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

// ---------- answers that are not a success ----------
// They travel as an error, so that the transaction is taken back, and become an answer in `app.rs` and a sentence in `tools.rs`.

fn stop(answer: Value) -> Fault {
    Fault(USER_ERROR, answer.to_string())
}

pub fn refuse(key: &str, vars: Value) -> Fault {
    stop(json!({ "refused": { "key": key, "vars": vars } }))
}

pub fn refuse_at(field: &str, key: &str, vars: Value) -> Fault {
    stop(json!({ "refused": { "key": key, "vars": vars, "field": field } }))
}

pub fn conflict(now: Value) -> Fault {
    stop(json!({ "conflict": { "now": now } }))
}

pub fn gone() -> Fault {
    stop(json!({ "gone": true }))
}

/// Something the screen never sends.
pub fn bad(what: &str) -> Fault {
    Fault(plugin_kit::rpc::BAD_PARAMS, format!("{what} is missing or not valid"))
}

// ---------- arguments ----------

pub fn int(a: &Value, k: &str) -> Out<i64> {
    a[k].as_i64().ok_or_else(|| bad(k))
}

pub fn given<'a>(a: &'a Value, k: &str) -> Option<&'a Value> {
    a.get(k).filter(|v| !v.is_null())
}

pub fn list<'a>(a: &'a Value, k: &str) -> &'a [Value] {
    a[k].as_array().map_or(&[], Vec::as_slice)
}

/// A text of at most `most` characters, without the space around it. None when it was not sent.
pub fn text(a: &Value, k: &str, most: usize) -> Out<Option<String>> {
    let Some(v) = given(a, k) else { return Ok(None) };
    let t = v.as_str().ok_or_else(|| bad(k))?.trim();
    if t.chars().count() > most {
        return Err(refuse_at(k, "error.too_long", json!({ "max": most })));
    }
    Ok(Some(t.to_string()))
}

pub fn name(a: &Value) -> Out<String> {
    let n = a["name"].as_str().unwrap_or_default().trim().to_string();
    if n.is_empty() || n.chars().count() > 120 { Err(refuse_at("name", "error.name", json!({}))) } else { Ok(n) }
}

pub fn won(v: &Value, field: &str) -> Out<i64> {
    v.as_i64().filter(|n| (0..=MOST).contains(n)).ok_or_else(|| refuse_at(field, "error.amount", json!({})))
}

pub fn funds(v: &Value, field: &str) -> Out<A> {
    let three = v.as_array().filter(|x| x.len() == 3).ok_or_else(|| bad(field))?;
    Ok([won(&three[0], field)?, won(&three[1], field)?, won(&three[2], field)?])
}

pub fn day(v: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(v, "%Y-%m-%d").ok().filter(|_| v.len() == 10)
}

pub fn date(a: &Value, k: &str) -> Out<String> {
    let v = a[k].as_str().unwrap_or_default().trim();
    day(v).map(|_| v.to_string()).ok_or_else(|| refuse_at(k, "error.date", json!({})))
}

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

pub fn tr(env: &Env, key: &str, vars: &[(&str, String)]) -> String {
    env.texts.t(&env.lang, key, vars)
}

pub fn clip(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

// ---------- rows ----------

pub struct Project {
    pub id: i64,
    pub rev: i64,
    pub name: String,
    pub region: String,
    pub year: Option<i64>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub org: String,
    pub escrow: bool,
    pub national: String,
    pub contract: String,
    pub grant: A,
    pub method: String,
    pub floor10: bool,
    pub memo: String,
    pub tab: String,
    pub sample: bool,
}

pub struct Category {
    pub id: i64,
    pub rev: i64,
    pub name: String,
    pub budget: A,
}

pub struct Account {
    pub id: i64,
    pub rev: i64,
    pub kind: String,
    pub name: String,
    pub typed: Option<i64>,
    pub typed_date: Option<String>,
}

pub struct Line {
    pub id: i64,
    pub rev: i64,
    pub account: i64,
    pub date: String,
    pub time: String,
    pub memo: String,
    pub party: String,
    pub money_in: i64,
    pub money_out: i64,
    pub balance: Option<i64>,
    pub kind: String,
    pub note: String,
    pub guess: Option<Value>,
}

impl Line {
    pub fn net(&self) -> i64 {
        self.money_in - self.money_out
    }

    pub fn guessed(&self) -> &str {
        self.guess.as_ref().and_then(|g| g["kind"].as_str()).unwrap_or_default()
    }
}

pub struct Spending {
    pub id: i64,
    pub rev: i64,
    pub project: i64,
    pub line: Option<i64>,
    pub date: String,
    pub text: String,
    pub party: String,
    pub pay: String,
    pub number: String,
    pub category: i64,
    pub amount: A,
    pub denied: A,
    pub opinion: String,
}

pub struct Cancel {
    pub id: i64,
    pub rev: i64,
    pub spending: i64,
    pub line: Option<i64>,
    pub date: String,
    pub amount: A,
}

type Read<T> = rusqlite::Result<T>;

fn project_of(r: &Row) -> Read<Project> {
    Ok(Project {
        id: r.get("id")?,
        rev: r.get("rev")?,
        name: r.get("name")?,
        region: r.get("region")?,
        year: r.get("year")?,
        start: r.get("start_date")?,
        end: r.get("end_date")?,
        org: r.get("org")?,
        escrow: r.get("escrow")?,
        national: r.get("national")?,
        contract: r.get("contract")?,
        grant: [r.get("g1")?, r.get("g2")?, r.get("g3")?],
        method: r.get("method")?,
        floor10: r.get("floor10")?,
        memo: r.get("memo")?,
        tab: r.get("tab")?,
        sample: r.get("sample")?,
    })
}

const LINE: &str = "l.id, l.rev, l.account, l.date, l.time, l.memo, l.party, l.money_in, l.money_out, l.balance, l.kind, l.note, l.guess";

fn line_of(r: &Row) -> Read<Line> {
    let guess: Option<String> = r.get(12)?;
    Ok(Line {
        id: r.get(0)?,
        rev: r.get(1)?,
        account: r.get(2)?,
        date: r.get(3)?,
        time: r.get(4)?,
        memo: r.get(5)?,
        party: r.get(6)?,
        money_in: r.get(7)?,
        money_out: r.get(8)?,
        balance: r.get(9)?,
        kind: r.get(10)?,
        note: r.get(11)?,
        guess: guess.and_then(|g| plugin_kit::serde_json::from_str(&g).ok()),
    })
}

const SPENDING: &str = "id, rev, project, line, date, text, party, pay, number, category, a1, a2, a3, d1, d2, d3, opinion";

fn spending_of(r: &Row) -> Read<Spending> {
    Ok(Spending {
        id: r.get(0)?,
        rev: r.get(1)?,
        project: r.get(2)?,
        line: r.get(3)?,
        date: r.get(4)?,
        text: r.get(5)?,
        party: r.get(6)?,
        pay: r.get(7)?,
        number: r.get(8)?,
        category: r.get(9)?,
        amount: [r.get(10)?, r.get(11)?, r.get(12)?],
        denied: [r.get(13)?, r.get(14)?, r.get(15)?],
        opinion: r.get(16)?,
    })
}

const CANCEL: &str = "k.id, k.rev, k.spending, k.line, k.date, k.a1, k.a2, k.a3";

fn cancel_of(r: &Row) -> Read<Cancel> {
    Ok(Cancel { id: r.get(0)?, rev: r.get(1)?, spending: r.get(2)?, line: r.get(3)?, date: r.get(4)?, amount: [r.get(5)?, r.get(6)?, r.get(7)?] })
}

pub fn project(c: &Connection, id: i64) -> Out<Project> {
    db::one(c, "SELECT * FROM projects WHERE id = ?1", [id], project_of)?.ok_or_else(gone)
}

pub fn projects(c: &Connection) -> Out<Vec<Project>> {
    Ok(db::all(c, "SELECT * FROM projects ORDER BY sample, id", [], project_of)?)
}

/// The project that was opened last.
pub fn last_opened(c: &Connection) -> Out<Option<i64>> {
    Ok(db::one(c, "SELECT id FROM projects ORDER BY opened_at DESC, id DESC LIMIT 1", [], |r| r.get(0))?)
}

pub fn categories(c: &Connection, project: i64) -> Out<Vec<Category>> {
    let read = |r: &Row| Ok(Category { id: r.get(0)?, rev: r.get(1)?, name: r.get(2)?, budget: [r.get(3)?, r.get(4)?, r.get(5)?] });
    Ok(db::all(c, "SELECT id, rev, name, b1, b2, b3 FROM categories WHERE project = ?1 ORDER BY pos, id", [project], read)?)
}

/// The project and the row of a line.
pub fn line(c: &Connection, id: i64) -> Out<(i64, Line)> {
    let sql = format!("SELECT {LINE}, a.project FROM lines l JOIN accounts a ON a.id = l.account WHERE l.id = ?1");
    db::one(c, &sql, [id], |r| Ok((r.get(13)?, line_of(r)?)))?.ok_or_else(gone)
}

pub fn spending(c: &Connection, id: i64) -> Out<Spending> {
    db::one(c, &format!("SELECT {SPENDING} FROM spendings WHERE id = ?1"), [id], spending_of)?.ok_or_else(gone)
}

pub fn spendings_of(c: &Connection, line: i64) -> Out<Vec<Spending>> {
    Ok(db::all(c, &format!("SELECT {SPENDING} FROM spendings WHERE line = ?1 ORDER BY id"), [line], spending_of)?)
}

pub fn cancel(c: &Connection, id: i64) -> Out<Cancel> {
    db::one(c, &format!("SELECT {CANCEL} FROM cancels k WHERE k.id = ?1"), [id], cancel_of)?.ok_or_else(gone)
}

/// `by` is `spending` or `line`.
pub fn cancels_by(c: &Connection, by: &str, id: i64) -> Out<Vec<Cancel>> {
    Ok(db::all(c, &format!("SELECT {CANCEL} FROM cancels k WHERE k.{by} = ?1 ORDER BY k.date, k.id"), [id], cancel_of)?)
}

pub fn cancelled(cancels: &[Cancel]) -> A {
    cancels.iter().fold([0; 3], |a, k| money::add(a, k.amount))
}

// ---------- the whole book of one project ----------

/// Where the balances of one account stand.
#[derive(Default, Clone)]
pub struct Standing {
    pub lines: i64,
    pub opening: i64,
    /// Carried on from the last line that has one.
    pub last: Option<i64>,
    pub last_date: Option<String>,
}

pub struct Book {
    pub p: Project,
    pub categories: Vec<Category>,
    pub accounts: Vec<Account>,
    /// In the order of the bank.
    pub lines: Vec<Line>,
    pub spendings: Vec<Spending>,
    pub cancels: Vec<Cancel>,
    /// For each of `lines`, by how much its balance does not follow from the line before.
    pub gaps: Vec<Option<i64>>,
    pub standing: HashMap<i64, Standing>,
    /// For each of `spendings`, what was cancelled.
    pub cancelled: Vec<A>,
    /// For each of `categories`, what was spent without what was cancelled.
    pub spent: Vec<A>,
    line_at: HashMap<i64, usize>,
    spending_at: HashMap<i64, usize>,
    category_at: HashMap<i64, usize>,
    of_line: HashMap<i64, Vec<usize>>,
    back_on: HashMap<i64, Vec<usize>>,
    cancels_of: HashMap<i64, Vec<usize>>,
}

impl Book {
    pub fn load(c: &Connection, id: i64) -> Out<Book> {
        let p = project(c, id)?;
        let categories = categories(c, id)?;
        let read = |r: &Row| Ok(Account { id: r.get(0)?, rev: r.get(1)?, kind: r.get(2)?, name: r.get(3)?, typed: r.get(4)?, typed_date: r.get(5)? });
        let accounts = db::all(c, "SELECT id, rev, kind, name, balance, balance_date FROM accounts WHERE project = ?1 ORDER BY kind", [id], read)?;
        let lines = db::all(c, &format!("SELECT {LINE} FROM lines l JOIN accounts a ON a.id = l.account WHERE a.project = ?1 ORDER BY l.date, l.time, l.seq, l.id"), [id], line_of)?;
        let spendings = db::all(c, &format!("SELECT {SPENDING} FROM spendings WHERE project = ?1 ORDER BY date, id"), [id], spending_of)?;
        let cancels = db::all(c, &format!("SELECT {CANCEL} FROM cancels k JOIN spendings s ON s.id = k.spending WHERE s.project = ?1 ORDER BY k.date, k.id"), [id], cancel_of)?;

        let line_at = lines.iter().enumerate().map(|(n, x)| (x.id, n)).collect();
        let spending_at: HashMap<i64, usize> = spendings.iter().enumerate().map(|(n, x)| (x.id, n)).collect();
        let category_at: HashMap<i64, usize> = categories.iter().enumerate().map(|(n, x)| (x.id, n)).collect();
        let (mut of_line, mut back_on, mut cancels_of) = (HashMap::<i64, Vec<usize>>::new(), HashMap::<i64, Vec<usize>>::new(), HashMap::<i64, Vec<usize>>::new());
        let mut cancelled = vec![[0; 3]; spendings.len()];
        for (n, k) in cancels.iter().enumerate() {
            cancels_of.entry(k.spending).or_default().push(n);
            if let Some(l) = k.line {
                back_on.entry(l).or_default().push(n);
            }
            if let Some(s) = spending_at.get(&k.spending) {
                cancelled[*s] = money::add(cancelled[*s], k.amount);
            }
        }
        let mut spent = vec![[0; 3]; categories.len()];
        for (n, s) in spendings.iter().enumerate() {
            if let Some(l) = s.line {
                of_line.entry(l).or_default().push(n);
            }
            if let Some(at) = category_at.get(&s.category) {
                spent[*at] = money::add(spent[*at], money::sub(s.amount, cancelled[n]));
            }
        }
        let (gaps, standing) = follow(&accounts, &lines);
        Ok(Book { p, categories, accounts, lines, spendings, cancels, gaps, standing, cancelled, spent, line_at, spending_at, category_at, of_line, back_on, cancels_of })
    }

    pub fn line(&self, id: i64) -> Option<usize> {
        self.line_at.get(&id).copied()
    }

    pub fn spending(&self, id: i64) -> Option<usize> {
        self.spending_at.get(&id).copied()
    }

    pub fn category(&self, id: i64) -> Option<usize> {
        self.category_at.get(&id).copied()
    }

    pub fn category_name(&self, id: i64) -> &str {
        self.category(id).map_or("", |n| &self.categories[n].name)
    }

    /// The spendings a line paid for.
    pub fn paid_by(&self, line: i64) -> &[usize] {
        self.of_line.get(&line).map_or(&[], Vec::as_slice)
    }

    /// The cancels a line brought back.
    pub fn back_on(&self, line: i64) -> &[usize] {
        self.back_on.get(&line).map_or(&[], Vec::as_slice)
    }

    pub fn cancels_of(&self, spending: i64) -> &[usize] {
        self.cancels_of.get(&spending).map_or(&[], Vec::as_slice)
    }

    pub fn net(&self, spending: usize) -> A {
        money::sub(self.spendings[spending].amount, self.cancelled[spending])
    }

    /// How much of a line is in the books.
    pub fn linked(&self, line: &Line) -> i64 {
        let paid: i64 = self.paid_by(line.id).iter().map(|n| money::sum(&self.spendings[*n].amount)).sum();
        paid + self.back_on(line.id).iter().map(|n| money::sum(&self.cancels[*n].amount)).sum::<i64>()
    }

    /// What was spent of each fund, without what was cancelled.
    pub fn total_spent(&self) -> A {
        (0..self.spendings.len()).fold([0; 3], |a, n| money::add(a, self.net(n)))
    }

    /// By how much a category is over its budget, each fund by itself.
    pub fn over(&self, category: usize) -> i64 {
        money::sub(self.spent[category], self.categories[category].budget).iter().map(|x| (*x).max(0)).sum()
    }

    /// The balance that counts: what was typed, else that of the last line.
    pub fn balance(&self, a: &Account) -> Option<i64> {
        a.typed.or_else(|| self.standing.get(&a.id).and_then(|s| s.last))
    }

    /// The day the money left: that of the bank, but for a card the day it was used.
    pub fn paid_on<'a>(&'a self, s: &'a Spending) -> &'a str {
        let Some(line) = s.line.and_then(|l| self.line(l)).map(|n| &self.lines[n]) else { return &s.date };
        if s.pay == "card" || self.paid_by(line.id).len() > 1 { &s.date } else { &line.date }
    }
}

/// Follows the balances of each account from line to line.
fn follow(accounts: &[Account], lines: &[Line]) -> (Vec<Option<i64>>, HashMap<i64, Standing>) {
    let mut standing: HashMap<i64, Standing> = accounts.iter().map(|a| (a.id, Standing::default())).collect();
    let mut before: HashMap<i64, i64> = HashMap::new();
    let gaps = lines
        .iter()
        .map(|l| {
            let s = standing.entry(l.account).or_default();
            s.lines += 1;
            s.last_date = Some(l.date.clone());
            let moved = before.entry(l.account).or_default();
            *moved += l.net();
            let expected = s.last.map(|b| b + l.net());
            let Some(balance) = l.balance else {
                s.last = expected;
                return None;
            };
            if expected.is_none() {
                s.opening = balance - *moved;
            }
            s.last = Some(balance);
            expected.filter(|e| *e != balance).map(|e| balance - e)
        })
        .collect();
    (gaps, standing)
}
