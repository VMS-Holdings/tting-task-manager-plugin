//! Everything that changes the ledger. The screen and the tools call the same functions, each inside one transaction.
//! What the person has to decide comes back as a `stop`, and then nothing is saved.
use crate::app::{App, Env};
use crate::book::{Account, Base, IN, Key, OUT, PAID, cells, fiscal_year};
use crate::journal::{Pen, STOP, next_no, stop};
use crate::rpc::{Fault, Out, Rpc, clip, s, user};
use crate::views::{self, Order, cell_name, digits, flag, id, int, pays, year};
use crate::{dates, db};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// The most one row can hold, and everything together: what the screen can still count exactly.
pub const ONE_MAX: i64 = 999_999_999_999 * 100;
const ALL_MAX: i64 = 90_000_000_000_000 * 100;
const NAME: usize = 60;
const TEXT: usize = 200;
const NOTE: usize = 500;
const PROJECTS: usize = 999;
const FUNDS: usize = 12;
const ACCOUNTS: usize = 500;
const DEPTH: usize = 4;
/// The tables with an amount in a cell.
const AMOUNTS: [&str; 4] = ["budgets", "change_lines", "orders", "spends"];

// ---------- what no change may break ----------

/// Checked after every batch, whatever it did. `years`: the ones it touched.
pub fn holds(c: &Connection, years: &BTreeSet<i64>) -> Out<()> {
    if db::count(c, &format!("SELECT EXISTS (SELECT 1 FROM orders o WHERE {PAID} < 0)"), [])? == 1 {
        return Err(user("error.refund_max"));
    }
    let sums = AMOUNTS.map(|t| format!("(SELECT coalesce(sum(abs(amount)), 0) FROM {t})")).join(" + ");
    if db::count(c, &format!("SELECT {sums}"), [])? > ALL_MAX {
        return Err(user("error.total_max"));
    }
    let mut below = vec![];
    for y in years {
        let all = cells(c, None, *y)?;
        if all.values().any(|v| v.budget() < 0) {
            let base = Base::load(c)?;
            below.extend(all.iter().filter(|(_, v)| v.budget() < 0).map(|(k, v)| json!({ "name": cell_name(&base, k), "amount": v.budget() })));
        }
    }
    if below.is_empty() { Ok(()) } else { Err(stop(json!({ "stop": "negative", "cells": below }))) }
}

/// What the functions below never leave behind, but taking an old batch back could.
pub fn broken(c: &Connection) -> Out<bool> {
    let by_day = |t: &str| format!("SELECT 1 FROM {t} x JOIN projects p ON p.id = x.project WHERE x.year <> CAST(substr(x.day, 1, 4) AS INTEGER) - (CAST(substr(x.day, 6, 2) AS INTEGER) < p.start_month)");
    let held = AMOUNTS.map(|t| format!("SELECT account FROM {t}")).join(" UNION ");
    let sql = format!(
        "SELECT EXISTS (SELECT 1 FROM spends s JOIN orders o ON o.id = s.order_id WHERE (s.project, s.year, s.account, s.fund) <> (o.project, o.year, o.account, o.fund) OR o.status = 'canceled')
         OR EXISTS (SELECT 1 FROM accounts WHERE parent IN ({held}))
         OR EXISTS ({} AND x.order_id IS NULL) OR EXISTS ({})
         OR (SELECT count(*) FROM funds) NOT BETWEEN 1 AND {FUNDS} OR (SELECT count(*) FROM accounts) > {ACCOUNTS} OR (SELECT count(*) FROM projects) > {PROJECTS}",
        by_day("spends"),
        by_day("orders")
    );
    Ok(db::count(c, &sql, [])? == 1)
}

/// Runs `work`, and stops when a cell has less left than nothing and less than before.
pub fn guarded<T>(c: &Connection, years: BTreeSet<i64>, over_ok: bool, work: impl FnOnce() -> Out<T>) -> Out<T> {
    if over_ok {
        return work();
    }
    let lefts = || -> Out<BTreeMap<(i64, Key), i64>> {
        let mut all = BTreeMap::new();
        for y in &years {
            all.extend(cells(c, None, *y)?.into_iter().map(|(k, v)| ((*y, k), v.left())));
        }
        Ok(all)
    };
    let before = lefts()?;
    let out = work()?;
    let base = Base::load(c)?;
    let short: Vec<Value> = lefts()?
        .iter()
        .filter(|((y, k), left)| **left < 0 && pays(&base, k) && **left < before.get(&(*y, *k)).copied().unwrap_or(0))
        .map(|((_, k), left)| json!({ "name": cell_name(&base, k), "left": left }))
        .collect();
    if short.is_empty() { Ok(out) } else { Err(stop(json!({ "stop": "short", "cells": short }))) }
}

/// The years a day can fall in, whatever month the project begins with.
fn around(day: &str) -> [i64; 2] {
    [fiscal_year(day, 1), fiscal_year(day, 1) - 1]
}

// ---------- reading what was sent ----------

/// The id of the row to change, or None for a new one. Stops when someone else changed or deleted it.
fn held(c: &Connection, kind: &str, a: &Value) -> Out<Option<i64>> {
    let Some(id) = id(a, "id") else { return Ok(None) };
    let Some(now) = views::one(c, kind, id)? else { return Err(stop(json!({ "stop": "gone" }))) };
    if now["rev"] == a["rev"] { Ok(Some(id)) } else { Err(stop(json!({ "stop": "conflict", "now": now, "mine": a }))) }
}

fn sized(c: &Connection, v: i64) -> Out<i64> {
    if v.abs() > ONE_MAX {
        return Err(user("error.amount_max"));
    }
    if v % 100 != 0 && db::setting(c, "currency")?.as_str().is_some_and(|code| digits(code) == 0) {
        return Err(user("error.amount_part"));
    }
    Ok(v)
}

fn amount(c: &Connection, a: &Value) -> Out<i64> {
    sized(c, int(a, "amount").filter(|v| *v > 0).ok_or_else(|| user("error.amount"))?)
}

fn day(a: &Value) -> Out<String> {
    Some(s(a, "day")).filter(|d| dates::valid(d)).ok_or_else(|| user("error.day"))
}

fn name(a: &Value) -> Out<String> {
    let name = clip(a["name"].as_str().unwrap_or_default(), usize::MAX);
    match name.chars().count() {
        0 => Err(user("error.name")),
        n if n > NAME => Err(user("error.name_long")),
        _ => Ok(name),
    }
}

/// An item that can hold an amount. `out`: money has to go out of it.
fn leaf(base: &Base, id: Option<i64>, out: bool) -> Out<i64> {
    let x = id.and_then(|id| base.account(id)).ok_or_else(|| user("error.account"))?;
    if !base.leaf(x.id) {
        return Err(user("error.account_leaf"));
    }
    if out && x.side != OUT { Err(user("error.account_side")) } else { Ok(x.id) }
}

fn fund(base: &Base, id: Option<i64>) -> Out<i64> {
    id.and_then(|id| base.fund(id)).map(|f| f.id).ok_or_else(|| user("error.fund"))
}

fn target(base: &Base, a: &Value) -> Out<Key> {
    let project = id(a, "project").and_then(|p| base.project(p)).ok_or_else(|| user("error.project"))?.id;
    Ok(Key { project, account: leaf(base, id(a, "account"), true)?, fund: fund(base, id(a, "fund"))? })
}

fn start(base: &Base, project: i64) -> u32 {
    base.project(project).map_or(1, |p| p.start)
}

/// The rows `ids` names, each once.
fn ids(a: &Value) -> Vec<i64> {
    let mut seen = BTreeSet::new();
    a["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).filter(|id| seen.insert(*id)).collect()
}

// ---------- the first budget ----------

pub fn budget_save(pen: &Pen, a: &Value) -> Rpc {
    let base = Base::load(pen.c)?;
    let project = id(a, "project").and_then(|p| base.project(p)).ok_or_else(|| user("error.project"))?.id;
    let year = year(a)?;
    let (mut clash, mut ids) = (vec![], vec![]);
    for x in a["cells"].as_array().into_iter().flatten() {
        let k = Key { project, account: leaf(&base, id(x, "account"), false)?, fund: fund(&base, id(x, "fund"))? };
        let new = sized(pen.c, int(x, "amount").filter(|v| *v >= 0).ok_or_else(|| user("error.amount"))?)?;
        let now = budget_at(pen.c, &k, year)?.map_or(0, |(_, v)| v);
        if int(x, "was").unwrap_or(0) != now {
            clash.push(json!({ "account": k.account, "fund": k.fund, "was": x["was"], "now": now }));
        } else {
            ids.extend(put_budget(pen, &k, year, new)?);
        }
    }
    if clash.is_empty() { Ok(json!({ "ids": ids })) } else { Err(stop(json!({ "stop": "clash", "cells": clash }))) }
}

fn budget_at(c: &Connection, k: &Key, year: i64) -> Out<Option<(i64, i64)>> {
    let sql = "SELECT id, amount FROM budgets WHERE project = ?1 AND year = ?2 AND account = ?3 AND fund = ?4";
    Ok(db::one(c, sql, (k.project, year, k.account, k.fund), |r| Ok((r.get(0)?, r.get(1)?)))?)
}

/// A cell of 0 has no row, so an item whose budget was cleared can be deleted.
fn put_budget(pen: &Pen, k: &Key, year: i64, amount: i64) -> Out<Option<i64>> {
    Ok(match budget_at(pen.c, k, year)? {
        Some((id, _)) if amount == 0 => {
            pen.delete("budgets", id)?;
            Some(id)
        }
        Some((id, _)) => pen.update("budgets", id, json!({ "amount": amount }), false)?.then_some(id),
        None if amount == 0 => None,
        None => Some(pen.insert("budgets", json!({ "project": k.project, "year": year, "account": k.account, "fund": k.fund, "amount": amount }))?),
    })
}

// ---------- payments ----------

/// A payment of an order takes the order's project, year, item and fund.
fn put_spend(pen: &Pen, base: &Base, a: &Value) -> Out<i64> {
    let c = pen.c;
    let old = held(c, "spend", a)?.map(|x| views::spend(c, x)).transpose()?.flatten();
    let (day, amount, refund) = (day(a)?, amount(c, a)?, flag(a, "refund"));
    let order = id(a, "order").map(|o| views::order(c, o)?.ok_or_else(|| user("error.order"))).transpose()?;
    let (k, year) = match &order {
        Some(o) => (o.key, o.year),
        None => {
            let k = target(base, a)?;
            (k, fiscal_year(&day, start(base, k.project)))
        }
    };
    if let Some(o) = &order {
        let kept = old.as_ref().is_some_and(|x| x.order == Some(o.id));
        if o.status != "open" && !refund && !kept {
            if !flag(a, "reopen") {
                return Err(stop(json!({ "stop": "order_closed", "order": { "id": o.id, "what": o.what } })));
            }
            pen.update("orders", o.id, json!({ "status": "open" }), false)?;
        }
    }
    let no = match &old {
        Some(x) if (x.key.project, x.year) == (k.project, year) => x.no,
        _ => next_no(c, k.project, year)?,
    };
    let row = json!({ "project": k.project, "year": year, "account": k.account, "fund": k.fund, "no": no, "day": day, "amount": amount, "refund": refund,
        "what": clip(&s(a, "what"), TEXT), "vendor": clip(&s(a, "vendor"), NAME), "order_id": order.map(|o| o.id) });
    match old {
        Some(x) => pen.update("spends", x.id, row, false).map(|_| x.id),
        None => pen.insert("spends", row),
    }
}

/// The years saving this row can touch: of its day, of the order it pays, and of the row as it is.
pub fn reach(c: &Connection, tbl: &str, a: &Value) -> Out<BTreeSet<i64>> {
    let mut years = BTreeSet::from(around(&s(a, "day")));
    let of = |tbl: &str, id: Option<i64>| db::one(c, &format!("SELECT year FROM {tbl} WHERE id = ?1"), [id], |r| r.get::<_, i64>(0));
    years.extend(of(tbl, id(a, "id"))?);
    years.extend(of("orders", id(a, "order"))?);
    Ok(years)
}

pub fn spend_save(pen: &Pen, a: &Value) -> Rpc {
    let base = Base::load(pen.c)?;
    let id = guarded(pen.c, reach(pen.c, "spends", a)?, flag(a, "over_ok"), || put_spend(pen, &base, a))?;
    Ok(json!({ "ids": [id] }))
}

/// Payments of an order stay where the order is.
pub fn spends_move(pen: &Pen, a: &Value) -> Rpc {
    let base = Base::load(pen.c)?;
    let account = id(a, "account").map(|x| leaf(&base, Some(x), true)).transpose()?;
    let to = id(a, "fund").map(|f| fund(&base, Some(f))).transpose()?;
    let (mut moved, mut skipped) = (vec![], 0);
    for x in ids(a) {
        let Some(x) = views::spend(pen.c, x)? else { continue };
        if x.order.is_some() {
            skipped += 1;
        } else if pen.update("spends", x.id, json!({ "account": account.unwrap_or(x.key.account), "fund": to.unwrap_or(x.key.fund) }), false)? {
            moved.push(x.id);
        }
    }
    Ok(json!({ "n": moved.len(), "skipped": skipped, "ids": moved }))
}

// ---------- orders ----------

fn put_order(pen: &Pen, base: &Base, a: &Value) -> Out<(i64, i64)> {
    let c = pen.c;
    let old = held(c, "order", a)?.map(|x| views::order(c, x)).transpose()?.flatten();
    let (day, amount, k) = (day(a)?, amount(c, a)?, target(base, a)?);
    let year = fiscal_year(&day, start(base, k.project));
    let row = json!({ "project": k.project, "year": year, "account": k.account, "fund": k.fund, "day": day, "amount": amount, "what": clip(&s(a, "what"), TEXT),
        "vendor": clip(&s(a, "vendor"), NAME), "no": clip(&s(a, "no"), NAME) });
    let Some(old) = old else { return Ok((pen.insert("orders", row)?, 0)) };
    pen.update("orders", old.id, row, false)?;
    let mut moved = 0;
    if (old.key, old.year) != (k, year) {
        // Oldest first, so that new numbers follow the days.
        for x in views::spends(c, "s.order_id = ?1", [old.id])?.iter().rev() {
            let no = if (x.key.project, x.year) == (k.project, year) { x.no } else { next_no(c, k.project, year)? };
            pen.update("spends", x.id, json!({ "project": k.project, "year": year, "account": k.account, "fund": k.fund, "no": no }), false)?;
            moved += 1;
        }
    }
    Ok((old.id, moved))
}

pub fn order_save(pen: &Pen, a: &Value) -> Rpc {
    let base = Base::load(pen.c)?;
    let (id, moved) = guarded(pen.c, reach(pen.c, "orders", a)?, flag(a, "over_ok"), || put_order(pen, &base, a))?;
    Ok(json!({ "ids": [id], "moved": moved }))
}

pub fn order_state(pen: &Pen, a: &Value) -> Rpc {
    let to = s(a, "to");
    if !["open", "closed", "canceled"].contains(&to.as_str()) {
        return Err(user("error.failed"));
    }
    let id = held(pen.c, "order", a)?.ok_or_else(|| user("error.order"))?;
    if to == "canceled" {
        without_pays(views::order(pen.c, id)?)?;
    }
    pen.update("orders", id, json!({ "status": to }), false)?;
    Ok(json!({ "ids": [id] }))
}

fn without_pays(order: Option<Order>) -> Out<()> {
    if order.is_some_and(|o| o.pays > 0) { Err(user("error.order_pays")) } else { Ok(()) }
}

// ---------- changes of the budget ----------

fn put_change(pen: &Pen, base: &Base, a: &Value) -> Out<i64> {
    let c = pen.c;
    let old = held(c, "change", a)?.map(|x| views::change(c, x)).transpose()?.flatten();
    if old.as_ref().is_some_and(|h| h.ok()) {
        return Err(user("error.approved"));
    }
    let project = id(a, "project").and_then(|p| base.project(p)).ok_or_else(|| user("error.project"))?.id;
    let year = year(a)?;
    let kind = if s(a, "kind") == "move" { "move" } else { "adjust" };
    let title = Some(clip(&s(a, "title"), TEXT)).filter(|t| !t.is_empty()).ok_or_else(|| user("error.title"))?;
    let mut lines: Vec<((i64, i64), i64)> = vec![];
    for l in a["lines"].as_array().into_iter().flatten() {
        let v = sized(c, int(l, "amount").unwrap_or(0))?;
        if v == 0 {
            continue;
        }
        let account = leaf(base, id(l, "account"), false)?;
        if kind == "move" && base.account(account).is_some_and(|x| x.side == IN) {
            return Err(user("error.move_in"));
        }
        let at = (account, fund(base, id(l, "fund"))?);
        match lines.iter_mut().find(|(x, _)| *x == at) {
            Some((_, sum)) => *sum = sized(c, *sum + v)?,
            None => lines.push((at, v)),
        }
    }
    lines.retain(|(_, v)| *v != 0);
    if lines.is_empty() {
        return Err(user("error.lines"));
    }
    let mut by_fund = BTreeMap::<i64, i64>::new();
    lines.iter().for_each(|((_, f), v)| *by_fund.entry(*f).or_default() += v);
    if kind == "move" && by_fund.values().any(|v| *v != 0) {
        return Err(user("error.unbalanced"));
    }
    let hint = Some(s(a, "hint_on")).filter(|d| dates::valid(d)).unwrap_or_default();
    let row = json!({ "project": project, "year": year, "kind": kind, "title": title, "reason": clip(&s(a, "reason"), NOTE), "hint_on": hint });
    let id = match &old {
        Some(h) => {
            let same = h.lines.len() == lines.len() && h.lines.iter().zip(&lines).all(|(l, (at, v))| (l.account, l.fund) == *at && l.amount == *v);
            pen.update("changes", h.id, row, !same)?;
            if same {
                return Ok(h.id);
            }
            drop_lines(pen, h.id)?;
            h.id
        }
        None => pen.insert("changes", row)?,
    };
    for ((account, fund), v) in lines {
        pen.insert("change_lines", json!({ "change": id, "account": account, "fund": fund, "amount": v }))?;
    }
    Ok(id)
}

fn drop_lines(pen: &Pen, change: i64) -> Out<()> {
    for l in db::all(pen.c, "SELECT id FROM change_lines WHERE change = ?1", [change], |r| r.get(0))? {
        pen.delete("change_lines", l)?;
    }
    Ok(())
}

pub fn change_save(pen: &Pen, a: &Value) -> Rpc {
    Ok(json!({ "ids": [put_change(pen, &Base::load(pen.c)?, a)?] }))
}

pub fn change_approve(pen: &Pen, a: &Value) -> Rpc {
    let id = held(pen.c, "change", a)?.ok_or_else(|| user("error.gone"))?;
    let h = views::change(pen.c, id)?.ok_or_else(|| user("error.gone"))?;
    if h.ok() {
        return Err(user("error.approved"));
    }
    let day = day(a)?;
    if *day > *dates::today() {
        return Err(user("error.future"));
    }
    let approve = || {
        pen.update("changes", id, json!({ "status": "ok", "approved_on": day, "approve_note": clip(&s(a, "note"), NOTE) }), false)?;
        // Below zero cannot go on, so it is told before what would only run short.
        holds(pen.c, &BTreeSet::from([h.year]))
    };
    guarded(pen.c, BTreeSet::from([h.year]), flag(a, "over_ok"), approve)?;
    Ok(json!({ "ids": [id] }))
}

pub fn change_unapprove(pen: &Pen, a: &Value) -> Rpc {
    let id = held(pen.c, "change", a)?.ok_or_else(|| user("error.gone"))?;
    pen.update("changes", id, json!({ "status": "wait", "approved_on": "", "approve_note": "" }), false)?;
    Ok(json!({ "ids": [id] }))
}

// ---------- projects, funds and items ----------

fn after_last(c: &Connection, tbl: &str) -> Out<i64> {
    Ok(db::count(c, &format!("SELECT coalesce(max(pos), 0) + 1 FROM {tbl}"), [])?)
}

pub fn project_save(pen: &Pen, a: &Value) -> Rpc {
    let base = Base::load(pen.c)?;
    let (old, name) = (held(pen.c, "project", a)?, name(a)?);
    if base.projects.iter().any(|p| p.name == name && Some(p.id) != old) {
        return Err(user("error.name_taken"));
    }
    let month = int(a, "start").filter(|m| (1..=12).contains(m));
    let id = match old {
        Some(id) => {
            let month = month.unwrap_or_else(|| start(&base, id).into());
            if month != i64::from(start(&base, id)) && !usage(pen.c, "project", id)?.is_empty() {
                return Err(user("error.start_locked"));
            }
            pen.update("projects", id, json!({ "name": name, "start_month": month }), false)?;
            id
        }
        None if base.projects.len() >= PROJECTS => return Err(user("error.projects_max")),
        None => pen.insert("projects", json!({ "name": name, "start_month": month.unwrap_or(1), "pos": after_last(pen.c, "projects")? }))?,
    };
    Ok(json!({ "ids": [id] }))
}

pub fn fund_save(pen: &Pen, a: &Value) -> Rpc {
    let base = Base::load(pen.c)?;
    let (old, name) = (held(pen.c, "fund", a)?, name(a)?);
    if base.funds.iter().any(|f| f.name == name && Some(f.id) != old) {
        return Err(user("error.name_taken"));
    }
    let id = match old {
        Some(id) => pen.update("funds", id, json!({ "name": name }), false).map(|_| id)?,
        None => add_fund(pen, &base, &name, false)?,
    };
    Ok(json!({ "ids": [id] }))
}

pub fn add_fund(pen: &Pen, base: &Base, name: &str, sample: bool) -> Out<i64> {
    if base.funds.len() >= FUNDS {
        return Err(user("error.funds_max"));
    }
    pen.insert("funds", json!({ "name": name, "pos": after_last(pen.c, "funds")?, "sample": sample }))
}

pub fn add_account(pen: &Pen, base: &Base, side: &str, parent: Option<i64>, name: &str, sample: bool) -> Out<i64> {
    if base.accounts.len() >= ACCOUNTS {
        return Err(user("error.accounts_max"));
    }
    if parent.is_some_and(|p| base.depth(p) >= DEPTH) {
        return Err(user("error.depth"));
    }
    pen.insert("accounts", json!({ "side": side, "parent": parent, "name": name, "pos": after_last(pen.c, "accounts")?, "sample": sample }))
}

fn named<'a>(base: &'a Base, side: &str, parent: Option<i64>, name: &str) -> Option<&'a Account> {
    base.accounts.iter().find(|x| x.side == side && x.parent == parent && x.name == name)
}

pub fn account_save(pen: &Pen, a: &Value) -> Rpc {
    let c = pen.c;
    let base = Base::load(c)?;
    let (old, name) = (held(c, "account", a)?, name(a)?);
    if let Some(x) = old.and_then(|x| base.account(x)) {
        if named(&base, &x.side, x.parent, &name).is_some_and(|o| o.id != x.id) {
            return Err(user("error.name_taken"));
        }
        pen.update("accounts", x.id, json!({ "name": name }), false)?;
        return Ok(json!({ "ids": [x.id] }));
    }
    let parent = id(a, "parent").map(|p| base.account(p).ok_or_else(|| user("error.account"))).transpose()?;
    let side = parent.map_or(if s(a, "side") == IN { IN } else { OUT }, |p| &p.side);
    if named(&base, side, parent.map(|p| p.id), &name).is_some() {
        return Err(user("error.name_taken"));
    }
    let carried = match parent {
        Some(p) if !usage(c, "account", p.id)?.is_empty() => Some(p),
        _ => None,
    };
    if let Some(p) = carried.filter(|_| !flag(a, "carry")) {
        return Err(stop(json!({ "stop": "carry", "name": p.name })));
    }
    let id = add_account(pen, &base, side, parent.map(|p| p.id), &name, false)?;
    if let Some(p) = carried {
        for tbl in AMOUNTS {
            for row in db::all(c, &format!("SELECT id FROM {tbl} WHERE account = ?1"), [p.id], |r| r.get(0))? {
                pen.update(tbl, row, json!({ "account": id }), false)?;
            }
        }
        // The lines of a change moved, so a window open on it has to look again.
        for h in db::all(c, "SELECT DISTINCT change FROM change_lines WHERE account = ?1", [id], |r| r.get(0))? {
            pen.update("changes", h, json!({}), true)?;
        }
    }
    Ok(json!({ "ids": [id] }))
}

/// The item a path leads to, making what is missing. `around`: when an item on the way cannot be used, because an amount sits where
/// items should go or the other way round, a new one is made next to it instead of failing.
pub fn ensure(pen: &Pen, side: &str, path: &[String], sample: bool, around: bool) -> Out<i64> {
    let mut at = None;
    for (n, name) in path.iter().enumerate() {
        let last = n + 1 == path.len();
        let base = Base::load(pen.c)?;
        let fits = |x: &Account| -> Out<bool> { Ok(if last { base.leaf(x.id) } else { !base.leaf(x.id) || usage(pen.c, "account", x.id)?.is_empty() }) };
        let mut found = None;
        for k in 1.. {
            let name = if k == 1 { name.clone() } else { format!("{name} {k}") };
            match named(&base, side, at, &name) {
                Some(x) if fits(x)? => found = Some(x.id),
                Some(_) if around => continue,
                Some(_) => return Err(user("error.account_leaf")),
                None => found = Some(add_account(pen, &base, side, at, &name, sample)?),
            }
            break;
        }
        at = found;
    }
    at.ok_or_else(|| user("error.account"))
}

/// The ready-made items of `texts`: `위>아래|…`.
pub fn paths(env: &Env, key: &str) -> Vec<Vec<String>> {
    env.texts.t(&env.lang, key, &[]).split('|').map(|p| p.split('>').map(|n| n.trim().to_string()).collect()).collect()
}

pub fn starter(pen: &Pen, env: &Env) -> Rpc {
    let mut ids = vec![];
    for (side, key) in [(OUT, "seed.out"), (IN, "seed.in")] {
        for path in paths(env, key) {
            ids.push(ensure(pen, side, &path, false, true)?);
        }
    }
    Ok(json!({ "ids": ids }))
}

fn table(kind: &str) -> Out<&'static str> {
    [("project", "projects"), ("fund", "funds"), ("account", "accounts")].iter().find(|(k, _)| *k == kind).map(|(_, t)| *t).ok_or_else(|| user("error.failed"))
}

/// One step up or down among its own kind.
pub fn shift(pen: &Pen, a: &Value) -> Rpc {
    let (tbl, me) = (table(&s(a, "kind"))?, id(a, "id").unwrap_or(0));
    let base = Base::load(pen.c)?;
    let mut row: Vec<i64> = match tbl {
        "projects" => base.projects.iter().map(|p| p.id).collect(),
        "funds" => base.funds.iter().map(|f| f.id).collect(),
        _ => {
            let x = base.account(me).ok_or_else(|| user("error.gone"))?;
            base.accounts.iter().filter(|o| (&o.side, o.parent) == (&x.side, x.parent)).map(|o| o.id).collect()
        }
    };
    let at = row.iter().position(|x| *x == me).ok_or_else(|| user("error.gone"))?;
    let to = if int(a, "dir").unwrap_or(0) < 0 { at.checked_sub(1) } else { Some(at + 1).filter(|t| *t < row.len()) };
    if let Some(to) = to {
        row.swap(at, to);
        for (pos, x) in row.iter().enumerate() {
            pen.update(tbl, *x, json!({ "pos": pos + 1 }), false)?;
        }
    }
    Ok(json!({ "ids": [me] }))
}

// ---------- deleting ----------

/// What hangs on a project, a fund or an item: `[{ what, n }]`.
pub fn usage(c: &Connection, col: &str, id: i64) -> Out<Vec<Value>> {
    let lines = if col == "project" { "changes WHERE project".into() } else { format!("change_lines WHERE {col}") };
    let count = if col == "project" { "count(*)" } else { "count(DISTINCT change)" };
    let mut by = vec![];
    for (what, sql) in [
        ("budget", format!("SELECT count(*) FROM budgets WHERE {col} = ?1")),
        ("change", format!("SELECT {count} FROM {lines} = ?1")),
        ("order", format!("SELECT count(*) FROM orders WHERE {col} = ?1")),
        ("spend", format!("SELECT count(*) FROM spends WHERE {col} = ?1")),
    ] {
        let n = db::count(c, &sql, [id])?;
        if n > 0 {
            by.push(json!({ "what": what, "n": n }));
        }
    }
    Ok(by)
}

/// A project with everything in it.
pub fn wipe(pen: &Pen, project: i64) -> Out<()> {
    let of = |tbl: &str| db::all(pen.c, &format!("SELECT id FROM {tbl} WHERE project = ?1"), [project], |r| r.get::<_, i64>(0));
    for h in of("changes")? {
        drop_lines(pen, h)?;
    }
    for tbl in ["changes", "spends", "orders", "budgets"] {
        for x in of(tbl)? {
            pen.delete(tbl, x)?;
        }
    }
    pen.delete("projects", project)
}

pub fn delete(pen: &Pen, a: &Value) -> Rpc {
    let c = pen.c;
    let kind = s(a, "kind");
    let mut gone = vec![];
    for x in ids(a) {
        if views::one(c, &kind, x)?.is_some() {
            gone.push(x);
        }
    }
    if gone.is_empty() {
        return Err(user("error.gone"));
    }
    if kind == "account" {
        // The lowest first, so that a whole branch can go at once.
        let base = Base::load(c)?;
        gone.sort_by_key(|x| std::cmp::Reverse(base.depth(*x)));
    }
    for &x in &gone {
        match kind.as_str() {
            "spend" => pen.delete("spends", x)?,
            "order" => {
                without_pays(views::order(c, x)?)?;
                pen.delete("orders", x)?;
            }
            "change" => {
                if views::change(c, x)?.is_some_and(|h| h.ok()) {
                    return Err(user("error.approved"));
                }
                drop_lines(pen, x)?;
                pen.delete("changes", x)?;
            }
            "project" => wipe(pen, x)?,
            _ => {
                let mut by = usage(c, &kind, x)?;
                let under = if kind == "account" { db::count(c, "SELECT count(*) FROM accounts WHERE parent = ?1", [x])? } else { 0 };
                if under > 0 {
                    by.push(json!({ "what": "children", "n": under }));
                }
                if !by.is_empty() {
                    return Err(stop(json!({ "stop": "used", "by": by })));
                }
                if kind == "fund" && db::count(c, "SELECT count(*) FROM funds", [])? == 1 {
                    return Err(user("error.funds_min"));
                }
                pen.delete(table(&kind)?, x)?;
            }
        }
    }
    Ok(json!({ "n": gone.len(), "ids": gone }))
}

// ---------- the currency ----------

/// Changes what the amounts are called, never the amounts.
pub fn currency(c: &Connection, a: &Value) -> Rpc {
    let code = s(a, "code");
    if code.len() != 3 || !code.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(user("error.failed"));
    }
    let parts = AMOUNTS.map(|t| format!("SELECT 1 FROM {t} WHERE amount % 100 <> 0")).join(" UNION ALL ");
    if digits(&code) == 0 && db::count(c, &format!("SELECT EXISTS ({parts})"), [])? == 1 {
        return Err(user("error.currency_part"));
    }
    db::put_setting(c, "currency", &json!(code))?;
    db::bump(c)?;
    Ok(json!({}))
}

// ---------- many at once ----------

/// Saves the rows the person checked, all or none. A row that cannot be saved is named.
pub fn save_many(app: &App, a: &Value) -> Rpc {
    app.write(|pen| put_many(pen, a))
}

pub fn put_many(pen: &Pen, a: &Value) -> Rpc {
    let empty = vec![];
    let rows = a["rows"].as_array().unwrap_or(&empty);
    if rows.is_empty() {
        return Err(user("error.nothing"));
    }
    let mut years = BTreeSet::new();
    for r in rows.iter().filter(|r| r["kind"] == "spend" || r["kind"] == "order") {
        years.extend(reach(pen.c, "spends", r)?);
    }
    guarded(pen.c, years, flag(a, "over_ok"), || put_rows(pen, rows, a))
}

fn put_rows(pen: &Pen, rows: &[Value], a: &Value) -> Rpc {
    let (mut ids, mut kinds) = (vec![], BTreeMap::<&str, usize>::new());
    let mut budgets = BTreeMap::<Key, i64>::new();
    let mut heads = BTreeMap::<i64, (usize, Vec<Value>)>::new();
    let at_row = |n: usize| move |e: Fault| if e.0 == STOP && !e.1.contains("order_closed") { e } else { stop(json!({ "stop": "row", "row": n, "error": if e.0 == STOP { "error.order" } else { &e.1 } })) };
    let or_here = |v: &Value| if v.is_null() { a["project"].clone() } else { v.clone() };
    for (n, r) in rows.iter().enumerate() {
        let mut r = r.clone();
        r["project"] = or_here(&r["project"]);
        (r["id"], r["over_ok"]) = (Value::Null, json!(true));
        let base = Base::load(pen.c)?;
        let done = match r["kind"].as_str().unwrap_or_default() {
            "spend" => put_spend(pen, &base, &r).map(|id| Some(("spend", id))),
            "order" => put_order(pen, &base, &r).map(|(id, _)| Some(("order", id))),
            "change" => {
                let (_, lines) = heads.entry(int(&r, "head").unwrap_or(0)).or_insert((n, vec![]));
                lines.push(json!({ "account": r["account"], "fund": r["fund"], "amount": r["amount"] }));
                Ok(None)
            }
            "budget" => put_first(pen, &base, &r, a, &mut budgets).map(|id| id.map(|id| ("budget", id))),
            _ => Err(user("error.failed")),
        };
        if let Some((kind, id)) = done.map_err(at_row(n))? {
            ids.push(id);
            *kinds.entry(kind).or_default() += 1;
        }
    }
    let base = Base::load(pen.c)?;
    for (head, (n, lines)) in heads {
        let mut h = a["heads"][head as usize].clone();
        if !h.is_object() {
            return Err(at_row(n)(user("error.title")));
        }
        h["project"] = or_here(&h["project"]);
        if h["year"].is_null() {
            h["year"] = a["year"].clone();
        }
        (h["id"], h["lines"]) = (Value::Null, json!(lines));
        ids.push(put_change(pen, &base, &h).map_err(at_row(n))?);
        *kinds.entry("change").or_default() += 1;
    }
    Ok(json!({ "ids": ids, "n": rows.len(), "kinds": kinds }))
}

/// A budget row makes the item and the fund it names when they are not there. Rows of one cell add up; what was there is replaced.
fn put_first(pen: &Pen, base: &Base, r: &Value, a: &Value, seen: &mut BTreeMap<Key, i64>) -> Out<Option<i64>> {
    let project = id(r, "project").and_then(|p| base.project(p)).ok_or_else(|| user("error.project"))?.id;
    let amount = sized(pen.c, int(r, "amount").filter(|v| *v >= 0).ok_or_else(|| user("error.amount"))?)?;
    let path: Vec<String> = r["path"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|p| clip(p, NAME)).filter(|p| !p.is_empty()).collect();
    let account = match id(r, "account") {
        None if !path.is_empty() => {
            let top = base.accounts.iter().find(|x| x.parent.is_none() && x.name == path[0]);
            let side = if r["side"] == IN { IN } else { top.map_or(OUT, |x| &x.side) };
            ensure(pen, side, &path, false, false)?
        }
        given => leaf(base, given, false)?,
    };
    let new = clip(&s(r, "fund_name"), NAME);
    let fund = match (id(r, "fund"), base.funds.iter().find(|f| f.name == new)) {
        (None, Some(f)) => f.id,
        (None, None) if !new.is_empty() => add_fund(pen, base, &new, false)?,
        (given, _) => fund(base, given)?,
    };
    let k = Key { project, account, fund };
    let sum = sized(pen.c, seen.get(&k).unwrap_or(&0) + amount)?;
    seen.insert(k, sum);
    put_budget(pen, &k, year(a)?, sum)
}
