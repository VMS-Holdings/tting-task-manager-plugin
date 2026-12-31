//! Entries, budgets and the categories a person taught. The screens and the assistant's tools both write through here.
use crate::amount::{self, CURRENCIES, Money, TOP};
use crate::rpc::{Out, opt, s, user};
use crate::{cats, day, db};
use chrono::NaiveDate;
use rusqlite::{Connection, Row};
use serde_json::{Value, json};

pub const MEMO: usize = 60;

#[derive(Clone, Debug, PartialEq, Hash)]
pub struct Entry {
    pub id: i64,
    pub kind: String,
    pub date: String,
    pub time: Option<String>,
    pub amount: i64,
    pub category: String,
    pub method: Option<String>,
    pub memo: String,
    pub sample: bool,
}

const COLUMNS: &str = "id, kind, date, time, amount, category, method, memo, sample";
pub const NEWEST: &str = "ORDER BY date DESC, time IS NULL, time DESC, id DESC";

fn row(r: &Row<'_>) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: r.get(0)?,
        kind: r.get(1)?,
        date: r.get(2)?,
        time: r.get(3)?,
        amount: r.get(4)?,
        category: r.get(5)?,
        method: r.get(6)?,
        memo: r.get(7)?,
        sample: r.get(8)?,
    })
}

impl Entry {
    /// `expense`, `income` or `refund`, as the screens show it.
    pub fn shown(&self) -> &'static str {
        match self.kind.as_str() {
            "income" => "income",
            _ if self.amount < 0 => "refund",
            _ => "expense",
        }
    }

    pub fn json(&self) -> Value {
        json!({ "id": self.id, "type": self.shown(), "date": self.date, "time": self.time, "amount": self.amount.abs(), "category": self.category,
            "method": self.method, "memo": self.memo, "sample": self.sample })
    }
}

/// Entries of the days `from..=to`, newest first.
pub fn between(c: &Connection, from: NaiveDate, to: NaiveDate) -> Out<Vec<Entry>> {
    Ok(db::all(c, &format!("SELECT {COLUMNS} FROM entries WHERE date BETWEEN ?1 AND ?2 {NEWEST}"), (day::write(from), day::write(to)), row)?)
}

pub fn get(c: &Connection, id: i64) -> Out<Option<Entry>> {
    Ok(db::one(c, &format!("SELECT {COLUMNS} FROM entries WHERE id = ?1"), [id], row)?)
}

/// How a memo is compared: small letters, one space.
pub fn same(memo: &str) -> String {
    memo.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn clip(memo: &str) -> String {
    memo.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MEMO).collect::<String>().trim_end().to_string()
}

/// Whether an entry with the same day, amount and memo is already there.
pub fn is_there(c: &Connection, kind: &str, date: &str, amount: i64, memo: &str) -> Out<bool> {
    let memos = db::all(c, "SELECT memo FROM entries WHERE kind = ?1 AND date = ?2 AND amount = ?3", (kind, date, amount), |r| r.get::<_, String>(0))?;
    Ok(memos.iter().any(|m| same(m) == same(memo)))
}

/// What is wrong with one box: the box, and the locale key of the reason.
#[derive(Clone, Debug, PartialEq)]
pub struct Bad(pub &'static str, pub &'static str);

/// Reads `{type, amount, date, time, category, method, memo}`. The amount is above zero, as text a person typed or as a number.
pub fn read(v: &Value, money: &Money) -> Result<Entry, Vec<Bad>> {
    let mut bad = vec![];
    let shown = s(v, "type");
    if !["expense", "income", "refund"].contains(&shown.as_str()) {
        bad.push(Bad("type", "bad.type"));
    }
    let kind = if shown == "income" { "income" } else { "expense" };
    let amount = match &v["amount"] {
        Value::Number(n) => n.as_f64().and_then(|n| money.minor(n)),
        Value::String(t) => money.typed(t),
        _ => None,
    };
    let amount = match amount {
        Some(n) if n > TOP => Err("bad.amount_top"),
        Some(n) if n > 0 => Ok(n),
        _ => Err("bad.amount"),
    }
    .unwrap_or_else(|key| {
        bad.push(Bad("amount", key));
        0
    });
    let date = s(v, "date");
    if day::read(&date).is_none() {
        bad.push(Bad("date", "bad.date"));
    }
    let time = opt(v, "time").and_then(|t| {
        let read = day::read_time(&t);
        if read.is_none() {
            bad.push(Bad("time", "bad.time"));
        }
        read
    });
    let category = s(v, "category");
    if !cats::of(kind).contains(&category.as_str()) {
        bad.push(Bad("category", "bad.category"));
    }
    let method = opt(v, "method");
    if method.as_deref().is_some_and(|m| !cats::METHODS.contains(&m)) {
        bad.push(Bad("method", "bad.method"));
    }
    if !bad.is_empty() {
        return Err(bad);
    }
    let amount = if shown == "refund" { -amount } else { amount };
    Ok(Entry { id: 0, kind: kind.into(), date, time, amount, category, method, memo: clip(&s(v, "memo")), sample: false })
}

pub fn batch() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!("{:x}-{:x}-{:x}", day::now_ms(), std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed))
}

/// Adds entries inside the caller's transaction and gives their ids.
pub fn add(c: &Connection, money: &Money, entries: &[Entry], batch: &str) -> Out<Vec<i64>> {
    keep_currency(c, money)?;
    let now = day::now_ms();
    let mut ids = vec![];
    for e in entries {
        c.execute(
            "INSERT INTO entries (kind, date, time, amount, category, method, memo, sample, batch, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
            (&e.kind, &e.date, &e.time, e.amount, &e.category, &e.method, &e.memo, e.sample, batch, now),
        )?;
        ids.push(c.last_insert_rowid());
    }
    db::bump(c)?;
    Ok(ids)
}

/// Changes one entry. It is the person's own from then on.
pub fn update(c: &Connection, id: i64, e: &Entry) -> Out<()> {
    let n = c.execute(
        "UPDATE entries SET kind = ?2, date = ?3, time = ?4, amount = ?5, category = ?6, method = ?7, memo = ?8, sample = 0, updated_at = ?9 WHERE id = ?1",
        (id, &e.kind, &e.date, &e.time, e.amount, &e.category, &e.method, &e.memo, day::now_ms()),
    )?;
    if n == 0 {
        return Err(user("error.gone"));
    }
    Ok(db::bump(c)?)
}

pub fn delete(c: &Connection, ids: &[i64]) -> Out<usize> {
    let mut n = 0;
    for id in ids {
        n += c.execute("DELETE FROM entries WHERE id = ?1", [id])?;
    }
    db::bump(c)?;
    Ok(n)
}

/// Puts back what `removed` told of, as it was and in its old place.
pub fn restore(c: &Connection, removed: &Value) -> Out<Vec<i64>> {
    let cur = &removed["currency"];
    if is_empty(c)? {
        db::put_setting(c, "currency", cur)?;
    } else if db::setting(c, "currency")? != *cur {
        return Err(user("error.failed"));
    }
    let mut ids = vec![];
    for v in removed["entries"].as_array().into_iter().flatten() {
        c.execute(
            "INSERT INTO entries (id, kind, date, time, amount, category, method, memo, sample, batch, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            (
                v["id"].as_i64(), v["kind"].as_str(), v["date"].as_str(), v["time"].as_str(), v["amount"].as_i64(), v["category"].as_str(), v["method"].as_str(),
                v["memo"].as_str(), v["sample"].as_i64(), v["batch"].as_str(), v["created_at"].as_i64(), v["updated_at"].as_i64(),
            ),
        )?;
        ids.extend(v["id"].as_i64());
    }
    db::bump(c)?;
    Ok(ids)
}

/// Everything kept of these entries, for `restore`.
pub fn removed(c: &Connection, money: &Money, ids: &[i64]) -> Out<Value> {
    let mut entries = vec![];
    for id in ids {
        entries.extend(db::one(c, "SELECT * FROM entries WHERE id = ?1", [id], |r| {
            Ok(json!({ "id": r.get::<_, i64>("id")?, "kind": r.get::<_, String>("kind")?, "date": r.get::<_, String>("date")?, "time": r.get::<_, Option<String>>("time")?,
                "amount": r.get::<_, i64>("amount")?, "category": r.get::<_, String>("category")?, "method": r.get::<_, Option<String>>("method")?, "memo": r.get::<_, String>("memo")?,
                "sample": r.get::<_, i64>("sample")?, "batch": r.get::<_, String>("batch")?, "created_at": r.get::<_, i64>("created_at")?, "updated_at": r.get::<_, i64>("updated_at")? }))
        })?);
    }
    Ok(json!({ "currency": money.cur, "entries": entries }))
}

pub fn undo(c: &Connection, batch: &str) -> Out<usize> {
    let n = c.execute("DELETE FROM entries WHERE batch = ?1", [batch])?;
    db::bump(c)?;
    Ok(n)
}

// ---------- the categories a person taught ----------

pub fn learn(c: &Connection, kind: &str, memo: &str, category: &str) -> Out<()> {
    if !memo.is_empty() {
        c.execute(
            "INSERT INTO learned (kind, memo, category) VALUES (?1, ?2, ?3) ON CONFLICT (kind, memo) DO UPDATE SET category = excluded.category",
            (kind, same(memo), category),
        )?;
    }
    Ok(())
}

pub fn forget(c: &Connection, kind: &str, memo: &str) -> Out<()> {
    c.execute("DELETE FROM learned WHERE kind = ?1 AND memo = ?2", (kind, same(memo)))?;
    Ok(())
}

/// Memo, kind and category of everything remembered, by memo.
pub fn all_learned(c: &Connection) -> Out<Vec<(String, String, String)>> {
    let all: Vec<(String, String, String)> = db::all(c, "SELECT memo, kind, category FROM learned ORDER BY memo, kind", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    Ok(all.into_iter().filter(|(_, kind, category)| cats::of(kind).contains(&category.as_str())).collect())
}

pub fn learned(c: &Connection, kind: &str, memo: &str) -> Out<Option<String>> {
    let found: Option<String> = db::one(c, "SELECT category FROM learned WHERE kind = ?1 AND memo = ?2", (kind, same(memo)), |r| r.get(0))?;
    Ok(found.filter(|id| cats::of(kind).contains(&id.as_str())))
}

// ---------- budgets ----------

#[derive(Clone, Debug, PartialEq, Hash)]
pub struct Budget {
    pub target: String,
    pub amount: i64,
    pub sample: bool,
}

pub fn budgets(c: &Connection) -> Out<Vec<Budget>> {
    Ok(db::all(c, "SELECT target, amount, sample FROM budgets ORDER BY target", [], |r| Ok(Budget { target: r.get(0)?, amount: r.get(1)?, sample: r.get(2)? }))?)
}

pub fn is_target(t: &str) -> bool {
    t == "total" || cats::EXPENSE.contains(&t)
}

/// Sets one budget, or removes it with `None`. The same amount changes nothing, so a sample budget stays a sample.
pub fn set_budget(c: &Connection, money: &Money, target: &str, amount: Option<i64>, sample: bool) -> Out<()> {
    match amount {
        Some(n) => {
            keep_currency(c, money)?;
            c.execute(
                "INSERT INTO budgets (target, amount, sample) VALUES (?1, ?2, ?3) ON CONFLICT (target) DO UPDATE SET amount = excluded.amount, sample = excluded.sample WHERE amount <> excluded.amount",
                (target, n, sample),
            )?;
        }
        None => {
            c.execute("DELETE FROM budgets WHERE target = ?1", [target])?;
        }
    }
    Ok(db::bump(c)?)
}

// ---------- the currency ----------

pub fn currency(c: &Connection, lang: &str) -> Out<String> {
    let kept = db::setting(c, "currency")?;
    Ok(kept.as_str().filter(|x| CURRENCIES.contains(x)).unwrap_or_else(|| amount::of_lang(lang)).into())
}

/// The first amount fixes the currency: the app's language may change later.
fn keep_currency(c: &Connection, money: &Money) -> Out<()> {
    if db::setting(c, "currency")?.is_null() {
        db::put_setting(c, "currency", &json!(money.cur))?;
    }
    Ok(())
}

pub fn is_empty(c: &Connection) -> Out<bool> {
    Ok(db::count(c, "SELECT (SELECT count(*) FROM entries) + (SELECT count(*) FROM budgets)", [])? == 0)
}

pub fn set_currency(c: &Connection, cur: &str) -> Out<()> {
    if !CURRENCIES.contains(&cur) {
        return Err(user("error.currency"));
    }
    if !is_empty(c)? {
        return Err(user("error.currency_fixed"));
    }
    db::put_setting(c, "currency", &json!(cur))?;
    // Amounts of a waiting preview are in the smallest unit of the currency before.
    let text = db::setting(c, "draft")?["text"].clone();
    db::put_setting(c, "draft", &json!({ "text": text }))?;
    Ok(db::bump(c)?)
}
