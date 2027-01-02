//! Rules: which contracts come up to be renewed, or to be done something about, and when.
use crate::alerts::{Known, REACH, aims, date_of, day_of, offset, scope, side};
use crate::app::Cx;
use crate::contracts::{self, Contract};
use crate::db::{all, count, one};
use crate::rpc::{Out, Rpc, s, user};
use crate::{dates, works};
use chrono::NaiveDate;
use rusqlite::Row;
use serde_json::{Value, json};

const MOST: i64 = 50;
const AHEAD: i64 = 90;

pub struct Rule {
    pub id: i64,
    pub name: String,
    pub active: bool,
    pub plan: Value,
    pub why: String,
    pub since: i64,
}

fn view(r: &Row<'_>) -> rusqlite::Result<Rule> {
    let plan: String = r.get(3)?;
    Ok(Rule { id: r.get(0)?, name: r.get(1)?, active: r.get(2)?, plan: serde_json::from_str(&plan).unwrap_or_default(), why: r.get(4)?, since: r.get(5)? })
}

pub fn list(x: &Cx) -> Out<Vec<Rule>> {
    Ok(all(x.c, "SELECT id, name, active, plan, why, since FROM rules ORDER BY id", [], view)?)
}

pub fn get(x: &Cx, id: i64) -> Out<Rule> {
    one(x.c, "SELECT id, name, active, plan, why, since FROM rules WHERE id = ?1", [id], view)?.ok_or_else(|| user("error.gone"))
}

impl Rule {
    pub fn json(&self) -> Value {
        let mut out = self.plan.clone();
        for (k, v) in [("id", json!(self.id)), ("name", json!(self.name)), ("active", json!(self.active)), ("why", json!(self.why))] {
            out[k] = v;
        }
        out
    }

    pub fn renews(&self) -> bool {
        self.plan["kind"] == "renew"
    }

    /// The date it counts from, and the day a contract comes up.
    pub fn day(&self, c: &Contract) -> Option<(NaiveDate, NaiveDate)> {
        let base = match self.plan["key"].as_str()? {
            "due" => works::due_of(c)?,
            key => date_of(c, key)?,
        };
        Some((base, dates::add_days(base, offset(&self.plan).ok()?)?))
    }

    pub fn mark(&self, c: &Contract, base: NaiveDate) -> String {
        format!("r{}:{}:{base}", self.id, c.id)
    }

    /// Contracts that did not come up through this rule yet, with the day they do.
    pub fn open<'a>(&self, x: &Cx, every: &'a [Contract]) -> Out<Vec<(&'a Contract, NaiveDate, NaiveDate)>> {
        let mut out = vec![];
        for c in every.iter().filter(|c| aims(x, &self.plan, c)) {
            let Some((base, day)) = self.day(c) else { continue };
            if self.id == 0 || count(x.c, "SELECT count(*) FROM fired WHERE what = ?1", [self.mark(c, base)])? == 0 {
                out.push((c, base, day));
            }
        }
        Ok(out)
    }

    /// Coming up in the next days, and left out because the day has gone by.
    fn counts(&self, x: &Cx) -> Out<(usize, usize)> {
        let every = contracts::all(x)?;
        let (mut soon, mut passed) = (0, 0);
        for (c, _, day) in self.open(x, &every)? {
            match dates::left(x.today, day) {
                n if n < 0 => passed += usize::from(works::waiting_of(x, c.id)?.is_none()),
                n => soon += usize::from(n <= AHEAD),
            }
        }
        Ok((soon, passed))
    }
}

fn given(x: &Cx, a: &Value) -> Out<Rule> {
    let kind = s(a, "kind");
    let about = s(a, "about");
    let off = offset(a)?;
    if !["renew", "do"].contains(&kind.as_str()) || off.abs() > REACH {
        return Err(user("error.bad_value"));
    }
    if about.chars().count() > 1000 {
        return Err(user("error.too_long"));
    }
    let mut plan = Value::Object(scope(a)?);
    for (k, v) in [
        ("auto", json!(kind == "renew" && a["auto"] == true)),
        ("kind", json!(kind)),
        ("key", json!(s(a, "key"))),
        ("n", json!(off.abs())),
        ("side", json!(side(off))),
        ("about", json!(about)),
    ] {
        plan[k] = v;
    }
    if let Some(why) = Known::of(x)?.lost(&plan) {
        return Err(user(why));
    }
    Ok(Rule { id: a["id"].as_i64().unwrap_or(0), name: s(a, "name"), active: a["active"] != false, plan, why: String::new(), since: x.now })
}

fn save(x: &Cx, a: &Value) -> Rpc {
    let old = a["id"].as_i64().map(|id| get(x, id)).transpose()?;
    let mut new = given(x, a)?;
    if new.name.is_empty() {
        return Err(user("error.name_empty"));
    }
    if new.name.chars().count() > 80 {
        return Err(user("error.name_long"));
    }
    if let Some(old) = &old {
        let now = old.json();
        let differs = |was: &serde_json::Map<String, Value>| was.iter().any(|(k, v)| k != "why" && k != "late" && &now[k] != v);
        if a["was"].as_object().is_some_and(differs) {
            return Ok(json!({ "conflict": { "now": now } }));
        }
        new.active = a["active"].as_bool().unwrap_or(old.active);
        x.c.execute("UPDATE rules SET name = ?2, active = ?3, plan = ?4, why = '', since = ?5 WHERE id = ?1", (old.id, &new.name, new.active, new.plan.to_string(), x.now))?;
    } else {
        if count(x.c, "SELECT count(*) FROM rules", [])? >= MOST {
            return Err(user("error.too_many"));
        }
        x.c.execute("INSERT INTO rules (name, active, plan, since) VALUES (?1, ?2, ?3, ?4)", (&new.name, new.active, new.plan.to_string(), x.now))?;
        new.id = x.c.last_insert_rowid();
    }
    let passed = if new.active { new.counts(x)?.1 } else { 0 };
    Ok(json!({ "id": new.id, "passed": passed }))
}

fn toggle(x: &Cx, id: i64, on: bool) -> Rpc {
    let rule = get(x, id)?;
    if on && let Some(why) = Known::of(x)?.lost(&rule.plan) {
        return Err(user(why));
    }
    x.c.execute("UPDATE rules SET active = ?2, why = '', since = CASE WHEN ?2 AND NOT active THEN ?3 ELSE since END WHERE id = ?1", (id, on, x.now))?;
    Ok(json!({ "passed": if on && !rule.active { rule.counts(x)?.1 } else { 0 } }))
}

/// Ids are used again, so nothing may be left under one that is gone. What it brought up stays, as from a deleted rule (0).
fn delete(x: &Cx, id: i64) -> Rpc {
    get(x, id)?;
    x.c.execute("DELETE FROM rules WHERE id = ?1", [id])?;
    x.c.execute("UPDATE works SET rule = 0 WHERE rule = ?1", [id])?;
    x.c.execute("DELETE FROM fired WHERE what LIKE ?1", [format!("r{id}:%")])?;
    Ok(json!({}))
}

pub fn call(x: &Cx, name: &str, a: &Value) -> Rpc {
    let id = a["id"].as_i64().unwrap_or(0);
    match name {
        "rules.list" => {
            let every = contracts::all(x)?;
            let mut out = vec![];
            for r in list(x)? {
                let mut row = r.json();
                let mut n = 0;
                for (id, _) in if r.active { late(x, &r, &every)? } else { vec![] } {
                    n += usize::from(works::waiting_of(x, id)?.is_none());
                }
                row["late"] = json!(n);
                out.push(row);
            }
            Ok(json!({ "rows": out }))
        }
        "rules.bring" => catch_up(x, id),
        "rules.preview" => {
            let (count, passed) = given(x, a)?.counts(x)?;
            Ok(json!({ "count": count, "passed": passed }))
        }
        "rules.save" => save(x, a),
        "rules.toggle" => toggle(x, id, a["active"] == true),
        "rules.delete" => delete(x, id),
        _ => Err(user("error.failed")),
    }
}

/// The next contract to come up through any rule.
pub fn next(x: &Cx) -> Rpc {
    let every = contracts::all(x)?;
    let mut best: Option<(NaiveDate, String)> = None;
    for rule in list(x)?.iter().filter(|r| r.active) {
        for (c, _, day) in rule.open(x, &every)? {
            if day >= x.today && (!rule.renews() || works::waiting_of(x, c.id)?.is_none()) {
                let mine = (day, c.name.clone());
                best = Some(best.map_or(mine.clone(), |b| b.min(mine)));
            }
        }
    }
    Ok(best.map_or(Value::Null, |(day, name)| json!({ "name": name, "date": dates::iso(day) })))
}

fn bring(x: &Cx, rule: &Rule, c: &Contract, base: NaiveDate, now: i64) -> Out<()> {
    x.c.execute("INSERT OR IGNORE INTO fired (what, at) VALUES (?1, ?2)", (rule.mark(c, base), now))?;
    if rule.renews() && works::waiting_renewal(x, c.id)?.is_some() {
        return Ok(());
    }
    let due = if rule.renews() { works::due_of(c) } else { Some(base) };
    let id = works::make(x, c.id, if rule.renews() { "renew" } else { "do" }, Some((rule.id, rule.name.clone())), &due.map(dates::iso).unwrap_or_default())?;
    x.c.execute("UPDATE works SET at = ?2 WHERE id = ?1", (id, now))?;
    Ok(())
}

/// The day to come up has gone by, and there is still time to act.
fn late(x: &Cx, rule: &Rule, every: &[Contract]) -> Out<Vec<(i64, NaiveDate)>> {
    Ok(rule.open(x, every)?.into_iter().filter(|(_, base, day)| *day <= x.today && *base >= x.today).map(|(c, base, _)| (c.id, base)).collect())
}

/// A contract that is registered with little time left comes up at once, though the day to do so was before.
pub fn enter(x: &Cx, contract: i64) -> Out<bool> {
    let c = [contracts::get(x, contract)?];
    let mut did = false;
    for rule in list(x)?.iter().filter(|r| r.active) {
        for (_, base) in late(x, rule, &c)? {
            bring(x, rule, &c[0], base, x.now)?;
            did = true;
        }
    }
    Ok(did)
}

/// What was left out when the rule was saved comes up after all.
fn catch_up(x: &Cx, id: i64) -> Rpc {
    let (rule, every) = (get(x, id)?, contracts::all(x)?);
    let mut n = 0;
    for (id, base) in late(x, &rule, &every)? {
        if let Some(c) = every.iter().find(|c| c.id == id) {
            n += usize::from(works::waiting_of(x, id)?.is_none());
            bring(x, &rule, c, base, x.now)?;
        }
    }
    Ok(json!({ "n": n }))
}

/// Puts what comes up today, or came up while the app was closed, among the contracts to settle.
pub fn raise(x: &Cx, today: NaiveDate, now: i64, every: &[Contract]) -> Out<bool> {
    let mut did = false;
    for rule in list(x)?.iter().filter(|r| r.active) {
        let since = day_of(rule.since).unwrap_or(today);
        for (c, base, day) in rule.open(x, every)? {
            // A contract that was over before it was put in here is history, not something missed.
            if day > today || day < since || day_of(c.created).is_some_and(|d| base < d) {
                continue;
            }
            bring(x, rule, c, base, now)?;
            did = true;
        }
    }
    Ok(did)
}

/// The rule that is there from the first day.
pub fn first(x: &Cx) -> Out<()> {
    let plan = json!({ "kind": "renew", "folder": null, "type": null, "filter": null, "key": "due", "n": 30, "side": "before", "about": "", "auto": false });
    x.c.execute("INSERT INTO rules (name, plan, since) VALUES (?1, ?2, ?3)", (x.t("base.rule", &[]), plan.to_string(), x.now))?;
    Ok(())
}
