//! What a pay ledger is made of: the items of pay and deduction, and the rates of insurance from a month on.
use crate::db;
use crate::rpc::{Out, Rpc, s, user, user_with};
use crate::say::{Say, hundredths, wire};
use rusqlite::{Connection, Row, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const NAME: usize = 30;
/// The first month with rates.
pub const FIRST_MONTH: &str = "2026-01";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// The same every month.
    Month,
    Hours,
    Days,
    /// Of this month only.
    Once,
    /// Insurance and tax.
    Law,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Month => "month",
            Kind::Hours => "hours",
            Kind::Days => "days",
            Kind::Once => "once",
            Kind::Law => "law",
        }
    }

    pub fn read(s: &str) -> Option<Kind> {
        [Kind::Month, Kind::Hours, Kind::Days, Kind::Once, Kind::Law].into_iter().find(|k| k.name() == s)
    }

    /// Filled in for each month: hours, days or money of this month only.
    pub fn entered(self) -> bool {
        matches!(self, Kind::Hours | Kind::Days | Kind::Once)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Item {
    pub id: i64,
    /// Of one that comes with the plugin.
    pub code: String,
    /// Empty: what the language of the app calls `code`.
    pub name: String,
    /// Pay, or else a deduction.
    pub pay: bool,
    pub kind: Kind,
    /// Its unit price is set for each person, and is not the ordinary hourly wage.
    pub own: bool,
    /// Hundredths: 150 is 1.5 times.
    pub times: i64,
    /// Counts for the ordinary hourly wage.
    pub ordinary: bool,
    /// Free of tax as `meal`, `car` or `child`.
    pub free: String,
    pub active: bool,
}

impl Item {
    fn of(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Item {
            id: r.get(0)?,
            code: r.get(1)?,
            name: r.get(2)?,
            pay: r.get::<_, String>(3)? == "pay",
            kind: Kind::read(&r.get::<_, String>(4)?).unwrap_or(Kind::Month),
            own: r.get(5)?,
            times: r.get(6)?,
            ordinary: r.get(7)?,
            free: r.get(8)?,
            active: r.get(9)?,
        })
    }

    pub fn shown(&self, say: &Say) -> String {
        if self.name.is_empty() { say.t(&format!("item.{}", self.code), &[]) } else { self.name.clone() }
    }

    /// The terms of a person hold an amount for it.
    pub fn in_terms(&self) -> bool {
        self.kind == Kind::Month || (self.own && matches!(self.kind, Kind::Hours | Kind::Days))
    }

    pub fn json(&self, say: &Say) -> Value {
        json!({
            "id": self.id, "code": self.code, "name": self.shown(say), "renamed": !self.name.is_empty(), "side": if self.pay { "pay" } else { "deduct" }, "kind": self.kind.name(),
            "own": self.own, "times": wire(self.times), "ordinary": self.ordinary, "free": self.free, "active": self.active, "in_terms": self.in_terms(),
        })
    }
}

/// code, side, kind, times, ordinary, free
const FIRST: [(&str, &str, &str, i64, bool, &str); 20] = [
    ("base", "pay", "month", 100, true, ""),
    ("position", "pay", "month", 100, true, ""),
    ("meal", "pay", "month", 100, true, "meal"),
    ("car", "pay", "month", 100, false, "car"),
    ("child", "pay", "month", 100, false, "child"),
    ("overtime", "pay", "hours", 150, false, ""),
    ("night", "pay", "hours", 50, false, ""),
    ("holiday", "pay", "hours", 150, false, ""),
    ("holiday_over", "pay", "hours", 200, false, ""),
    ("leave", "pay", "days", 100, false, ""),
    ("bonus", "pay", "once", 100, false, ""),
    ("pension", "deduct", "law", 100, false, ""),
    ("health", "deduct", "law", 100, false, ""),
    ("care", "deduct", "law", 100, false, ""),
    ("employ", "deduct", "law", 100, false, ""),
    ("tax", "deduct", "law", 100, false, ""),
    ("local", "deduct", "law", 100, false, ""),
    ("club", "deduct", "month", 100, false, ""),
    ("other", "deduct", "once", 100, false, ""),
    ("yearend", "deduct", "once", 100, false, ""),
];

pub fn items(c: &Connection) -> Out<Vec<Item>> {
    Ok(db::all(c, "SELECT id, code, name, side, kind, own, times, ordinary, free, active FROM items ORDER BY side DESC, place, id", [], Item::of)?)
}

// ---------- rates ----------

/// Shares in millionths: 47,500 is 4.75%.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Rate {
    #[serde(default)]
    pub since: String,
    pub pension: i64,
    pub health: i64,
    pub care: i64,
    pub employ: i64,
    pub low: i64,
    pub high: i64,
    /// Not confirmed by the person yet.
    #[serde(default)]
    pub check: bool,
}

impl Rate {
    pub fn json(&self) -> Value {
        let pct = |n: i64| json!(n as f64 / 10_000.0);
        // Long-term care is also said as a share of the health insurance.
        let share = if self.health == 0 { 0 } else { (self.care * 10_000 + self.health / 2) / self.health };
        json!({ "since": self.since, "pension": pct(self.pension), "health": pct(self.health), "care": pct(self.care), "care_share": wire(share), "employ": pct(self.employ),
            "low": self.low, "high": self.high, "check": self.check })
    }
}

pub fn first_rates() -> Vec<Rate> {
    let of = |since: &str, pension, care, low, high, check| Rate { since: since.into(), pension, health: 35_950, care, employ: 9_000, low, high, check };
    vec![
        of("2026-01", 47_500, 4_724, 400_000, 6_370_000, false),
        of("2026-07", 47_500, 4_724, 410_000, 6_590_000, false),
        of("2027-01", 50_000, 4_997, 410_000, 6_590_000, true),
    ]
}

pub fn rates(c: &Connection) -> Out<Vec<Rate>> {
    Ok(db::all(c, "SELECT since, data FROM rates ORDER BY since", [], |r| {
        let mut rate: Rate = serde_json::from_value(db::json_at(r, 1)?).unwrap_or_default();
        rate.since = r.get(0)?;
        Ok(rate)
    })?)
}

fn put_rate(c: &Connection, r: &Rate) -> rusqlite::Result<()> {
    c.execute("INSERT INTO rates (since, data) VALUES (?1, ?2) ON CONFLICT (since) DO UPDATE SET data = excluded.data", params![r.since, json!(r).to_string()])?;
    Ok(())
}

/// The items and rates that come with the plugin, once.
pub fn seed(conn: &mut Connection) -> rusqlite::Result<()> {
    let empty = |c: &Connection| db::count(c, "SELECT count(*) FROM items", []).map(|n| n == 0);
    if !empty(conn)? {
        return Ok(());
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if empty(&tx)? {
        for (n, (code, side, kind, times, ordinary, free)) in FIRST.iter().enumerate() {
            tx.execute("INSERT INTO items (code, side, kind, times, ordinary, free, place) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", params![code, side, kind, times, ordinary, free, n as i64])?;
        }
        for r in first_rates() {
            put_rate(&tx, &r)?;
        }
    }
    tx.commit()
}

// ---------- changes ----------

/// A record, an amount, the terms of a person or a closed ledger holds it.
fn used(c: &Connection, id: i64) -> Out<bool> {
    let rows = "SELECT (SELECT count(*) FROM records WHERE item = ?1) + (SELECT count(*) FROM amounts WHERE item = ?1)";
    let terms = "SELECT count(*) FROM terms WHERE coalesce(json_extract(data, '$.amounts.\"' || ?1 || '\"'), 0) <> 0";
    let frozen = "SELECT count(*) FROM ledgers, json_each(ledgers.frozen, '$.lines') AS l, json_each(l.value, '$.cells') AS k
        WHERE ledgers.frozen IS NOT NULL AND json_extract(k.value, '$.item') = ?1 AND json_extract(k.value, '$.amount') <> 0";
    Ok(db::count(c, rows, [id])? + db::count(c, terms, [id])? + db::count(c, frozen, [id])? > 0)
}

/// Adds an item, or changes the fields that are given.
pub fn save(c: &Connection, v: &Value, say: &Say) -> Rpc {
    let all = items(c)?;
    let old = v["id"].as_i64().map(|id| all.iter().find(|i| i.id == id).cloned().ok_or_else(|| user("error.no_item"))).transpose()?;
    let new = old.is_none();
    let first = || -> Out<Item> { Ok(Item {
        id: 0,
        code: String::new(),
        name: String::new(),
        pay: v["side"] != "deduct",
        kind: v["kind"].as_str().and_then(Kind::read).filter(|k| *k != Kind::Law).ok_or_else(|| user("bad.item_kind"))?,
        own: false,
        times: 100,
        ordinary: false,
        free: String::new(),
        active: true,
    }) };
    let mut it = old.map_or_else(first, Ok)?;
    if !it.pay && matches!(it.kind, Kind::Hours | Kind::Days) {
        return Err(user("bad.item_kind"));
    }
    if it.kind == Kind::Law && ["name", "times", "own", "ordinary", "free", "active"].iter().any(|k| !v[*k].is_null()) {
        return Err(user("error.law_item"));
    }
    if v["name"].is_string() || new {
        let name = s(v, "name").split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() || name.chars().count() > NAME {
            return Err(user("bad.item_name"));
        }
        if all.iter().any(|i| i.id != it.id && i.shown(say).to_lowercase() == name.to_lowercase()) {
            return Err(user("bad.item_same"));
        }
        // What the plugin calls it anyway goes on following the language.
        it.name = if !it.code.is_empty() && name == say.t(&format!("item.{}", it.code), &[]) { String::new() } else { name };
    }
    let timed = matches!(it.kind, Kind::Hours | Kind::Days);
    if timed && !v["times"].is_null() {
        it.times = hundredths(&v["times"]).filter(|n| (1..=1000).contains(n)).ok_or_else(|| user("bad.times"))?;
    }
    if timed && let Some(own) = v["own"].as_bool() {
        it.own = own;
    }
    if it.kind == Kind::Month && it.pay && let Some(on) = v["ordinary"].as_bool() {
        it.ordinary = on;
    }
    if it.pay && let Some(free) = v["free"].as_str() {
        if !["", "meal", "car", "child"].contains(&free) {
            return Err(user("bad.free"));
        }
        it.free = free.into();
    }
    if let Some(on) = v["active"].as_bool() {
        it.active = on;
    }
    let side = if it.pay { "pay" } else { "deduct" };
    if new {
        c.execute(
            "INSERT INTO items (name, side, kind, own, times, ordinary, free, active, place) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, (SELECT coalesce(max(place), 0) + 1 FROM items))",
            params![it.name, side, it.kind.name(), it.own, it.times, it.ordinary, it.free, it.active],
        )?;
        it.id = c.last_insert_rowid();
    } else {
        c.execute(
            "UPDATE items SET name = ?2, own = ?3, times = ?4, ordinary = ?5, free = ?6, active = ?7 WHERE id = ?1",
            params![it.id, it.name, it.own, it.times, it.ordinary, it.free, it.active],
        )?;
    }
    db::bump(c)?;
    Ok(json!({ "id": it.id }))
}

pub fn delete(c: &Connection, id: i64) -> Rpc {
    let it = items(c)?.into_iter().find(|i| i.id == id).ok_or_else(|| user("error.no_item"))?;
    if it.kind == Kind::Law {
        return Err(user("error.law_item"));
    }
    if used(c, id)? {
        return Err(user("error.item_used"));
    }
    c.execute("DELETE FROM items WHERE id = ?1", [id])?;
    db::bump(c)?;
    Ok(json!({ "n": 1 }))
}

/// `ids`: items in their new order. The others, such as one that was added meanwhile, come after in the order they had.
pub fn order(c: &Connection, v: &Value) -> Rpc {
    let all: Vec<i64> = items(c)?.iter().map(|i| i.id).collect();
    let mut ids: Vec<i64> = v["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).filter(|id| all.contains(id)).collect();
    ids.extend(all);
    let mut met = std::collections::HashSet::new();
    ids.retain(|id| met.insert(*id));
    for (n, id) in ids.iter().enumerate() {
        c.execute("UPDATE items SET place = ?2 WHERE id = ?1", params![id, n as i64])?;
    }
    db::bump(c)?;
    Ok(json!({ "n": ids.len() }))
}

/// Shares come in percent.
pub fn save_rate(c: &Connection, v: &Value) -> Rpc {
    let since = s(v, "since");
    if since.as_str() < FIRST_MONTH || crate::day::first(&since).is_none() {
        return Err(user("bad.rate_since"));
    }
    let all = rates(c)?;
    let before = s(v, "was");
    let base = all.iter().find(|r| r.since == since).or_else(|| all.iter().find(|r| r.since == before)).or_else(|| all.iter().rev().find(|r| r.since <= since)).cloned().unwrap_or_default();
    // Four decimals of a percent.
    let pct = |k: &str, old: i64| match &v[k] {
        Value::Null => Ok(old),
        x => x.as_f64().or_else(|| x.as_str()?.trim().parse().ok()).filter(|p| (0.0..=50.0).contains(p)).map(|p| (p * 10_000.0).round() as i64).ok_or_else(|| user("bad.rate")),
    };
    let won = |k: &str, old: i64| match &v[k] {
        Value::Null => Ok(old),
        x => hundredths(x).filter(|n| n % 100 == 0 && *n >= 0).map(|n| n / 100).ok_or_else(|| user("bad.rate")),
    };
    let rate = Rate {
        pension: pct("pension", base.pension)?,
        health: pct("health", base.health)?,
        care: pct("care", base.care)?,
        employ: pct("employ", base.employ)?,
        low: won("low", base.low)?,
        high: won("high", base.high)?,
        check: v["check"].as_bool().unwrap_or(false),
        since: since.clone(),
    };
    if rate.low > rate.high {
        return Err(user("bad.rate_limits"));
    }
    if !before.is_empty() && before != since {
        if before == FIRST_MONTH {
            return Err(user("error.first_rate"));
        }
        if all.iter().any(|r| r.since == since) {
            return Err(user("bad.rate_same"));
        }
        c.execute("DELETE FROM rates WHERE since = ?1", [&before])?;
    }
    put_rate(c, &rate)?;
    db::bump(c)?;
    Ok(json!({ "since": since }))
}

pub fn delete_rate(c: &Connection, since: &str) -> Rpc {
    if since == FIRST_MONTH {
        return Err(user("error.first_rate"));
    }
    let n = c.execute("DELETE FROM rates WHERE since = ?1", [since])?;
    db::bump(c)?;
    Ok(json!({ "n": n }))
}

pub fn reset_rates(c: &Connection) -> Rpc {
    c.execute("DELETE FROM rates", [])?;
    for r in first_rates() {
        put_rate(c, &r)?;
    }
    db::bump(c)?;
    Ok(Value::Null)
}

/// `month` as an error when it cannot have a ledger.
pub fn check_month(month: &str) -> Out<()> {
    if crate::day::first(month).is_none() {
        return Err(user("bad.month"));
    }
    if month < FIRST_MONTH { Err(user_with("bad.month_early", json!({ "month": FIRST_MONTH }))) } else { Ok(()) }
}
