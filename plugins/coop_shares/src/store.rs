//! Every change goes through here, in one transaction: the change itself, links looked at again, the proof, the rows, the log
//! and what is needed to take it back.
use crate::app::App;
use crate::book::Check;
use crate::coop::{self, Data, Deposit, Record, Setup, Table, check_history, money};
use crate::matching;
use crate::rpc::{Out, Rpc, user};
use crate::text::Texts;
use crate::{db, day};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const PERSON: &str = "person";
pub const ASSISTANT: &str = "assistant";
const UNDO_KEPT: i64 = 50;

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// One row before and after a change. None: it was not there.
type Pair<T> = (Option<T>, Option<T>);

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    setup: Option<Pair<Setup>>,
    members: Vec<Pair<coop::Member>>,
    changes: Vec<Pair<coop::Change>>,
    deposits: Vec<Pair<Deposit>>,
    refunds: Vec<Pair<coop::Refund>>,
    fees: Vec<Pair<coop::Fee>>,
    /// Lines of the log whose names were taken out: id, vars, before, after.
    log: Vec<(i64, String, Option<String>, Option<String>)>,
}

struct Line {
    who: &'static str,
    act: &'static str,
    member: Option<i64>,
    vars: Value,
    before: Option<Value>,
    after: Option<Value>,
    sample: bool,
}

/// A change being made. `now` is what will be saved.
pub struct Work {
    pub was: Data,
    pub now: Data,
    pub who: &'static str,
    pub today: String,
    pub lang: String,
    pub texts: Texts,
    /// Deposits the person changed directly: they know that these are on hold.
    pub direct: BTreeSet<i64>,
    /// Members deleted: their names leave the log.
    pub scrub: Vec<i64>,
    /// The sample came or went: nothing before this can be taken back, and the log of the sample goes.
    pub fresh: bool,
    lines: Vec<Line>,
}

impl Work {
    pub fn new(app: &App, c: &Connection, who: &'static str) -> Out<Self> {
        let e = app.env();
        let was = Data::load(c)?;
        Ok(Work { now: was.clone(), was, who, today: app.today(), lang: e.lang, texts: e.texts, direct: BTreeSet::new(), scrub: vec![], fresh: false, lines: vec![] })
    }

    pub fn log(&mut self, act: &'static str, member: Option<i64>, vars: Value, before: Option<Value>, after: Option<Value>, sample: bool) {
        let full = |v: &Option<Value>| v.as_ref().is_some_and(|v| v.as_object().is_some_and(|o| !o.is_empty()));
        let (b, a) = (full(&before), full(&after));
        self.lines.push(Line { who: self.who, act, member, vars, before: before.filter(|_| b), after: after.filter(|_| a), sample });
    }

    pub fn name(&self, member: i64) -> String {
        self.now.members.get(&member).or_else(|| self.was.members.get(&member)).map_or_else(String::new, |m| m.name.clone())
    }

    pub fn money(&self, n: i64) -> String {
        money(n, self.now.currency(), &self.lang)
    }

    /// The name, with the number and the last digits when another member has it too.
    pub fn told(&self, member: i64) -> String {
        let name = self.name(member);
        let Some(m) = self.now.members.get(&member).filter(|m| self.now.members.values().filter(|o| coop::norm(&o.name) == coop::norm(&m.name)).count() > 1) else { return name };
        let say = |key: &str, var: &str, v: &str| self.texts.t(&self.lang, key, &[(var, v.to_string())]);
        let phone = if m.phone4.is_empty() { String::new() } else { format!(" · {}", say("common.phone", "phone", &m.phone4)) };
        format!("{name} ({}{phone})", say("common.no", "no", &m.no))
    }

    /// `박서연 150,000원, 조합비 5,000원`
    pub fn parts_text(&self, d: &Deposit) -> String {
        let one = |p: &coop::Part| {
            let kind = (p.kind != "share").then(|| self.texts.t(&self.lang, &format!("split.{}", p.kind), &[]));
            let words = [p.member.map(|m| self.told(m)), kind, Some(self.money(p.amount))];
            words.into_iter().flatten().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
        };
        d.parts.iter().map(one).collect::<Vec<_>>().join(", ")
    }

    pub fn settle(&mut self) {
        matching::settle(&mut self.now);
    }
}

/// Only the fields that differ, before and after.
pub fn differing(before: Value, after: Value) -> (Option<Value>, Option<Value>) {
    let (Value::Object(b), Value::Object(a)) = (before, after) else { return (None, None) };
    let keys: Vec<String> = b.keys().chain(a.keys()).filter(|k| b.get(*k) != a.get(*k)).cloned().collect();
    let pick = |m: &Map<String, Value>| Value::Object(keys.iter().filter_map(|k| Some((k.clone(), m.get(k)?.clone()))).collect());
    (Some(pick(&b)), Some(pick(&a)))
}

fn pairs<T: Record>(was: &Table<T>, now: &Table<T>) -> Vec<Pair<T>> {
    let mut out: Vec<Pair<T>> = vec![];
    for (id, a) in was {
        match now.get(id) {
            Some(b) if a.same(b) => {}
            b => out.push((Some(a.kept()), b.map(T::core))),
        }
    }
    out.extend(now.iter().filter(|(id, _)| !was.contains_key(id)).map(|(_, b)| (None, Some(b.core()))));
    out
}

/// A row a person changed gets the next version, so that a form opened before is told.
fn versions<T: Record>(was: &Table<T>, now: &mut Table<T>) {
    for (id, row) in now.iter_mut() {
        match was.get(id) {
            Some(old) if !old.same(row) => *row.ver() = old.clone().ver().to_owned() + 1,
            Some(old) => *row.ver() = *old.clone().ver(),
            None => *row.ver() = (*row.ver()).max(1),
        }
    }
}

/// Suggestions about something that is no longer as the model saw it.
fn drop_hints(was: &Data, now: &mut Data) {
    let mut stale: BTreeSet<i64> = was.members.keys().filter(|id| !now.members.contains_key(id)).copied().collect();
    for (id, m) in &now.members {
        if let Some(old) = was.members.get(id) {
            // A name learned from a link made just now does not speak against the other suggestions.
            let learned = m.aliases.starts_with(&old.aliases);
            if !old.same(&coop::Member { aliases: if learned { old.aliases.clone() } else { m.aliases.clone() }, ..m.clone() }) {
                stale.insert(*id);
            }
        }
    }
    let touched = |a: Vec<Pair<coop::Change>>| a.into_iter().filter_map(|(a, b)| a.or(b)).map(|c| c.member).collect::<Vec<_>>();
    stale.extend(touched(pairs(&was.changes, &now.changes)));
    stale.extend(pairs(&was.refunds, &now.refunds).into_iter().filter_map(|(a, b)| a.or(b)).map(|r| r.member));
    let unit = was.setup != now.setup;
    for (id, d) in now.deposits.iter_mut().filter(|(_, d)| d.hint.is_some()) {
        let hint = d.hint.as_ref().unwrap();
        let about = hint["parts"].as_array().into_iter().flatten().filter_map(|p| p["member"].as_i64()).any(|m| stale.contains(&m));
        let moved = was.deposits.get(id).is_some_and(|old| !old.same(d) && old.held());
        if unit || about || moved || !d.held() {
            d.hint = None;
        }
    }
}

/// Does `act` and saves all of it, or nothing.
pub fn change(app: &App, who: &'static str, act: impl FnOnce(&mut Work) -> Rpc) -> Rpc {
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let out = change_in(app, &tx, who, act)?;
    tx.commit()?;
    Ok(out)
}

pub fn change_in(app: &App, tx: &Connection, who: &'static str, act: impl FnOnce(&mut Work) -> Rpc) -> Rpc {
    let mut w = Work::new(app, tx, who)?;
    let mut out = act(&mut w)?;
    check_people(&w.was, &w.now)?;
    let kept = Kept {
        setup: (w.was.setup != w.now.setup).then(|| (w.was.setup.clone(), w.now.setup.clone())),
        members: pairs(&w.was.members, &w.now.members),
        changes: pairs(&w.was.changes, &w.now.changes),
        deposits: pairs(&w.was.deposits, &w.now.deposits),
        refunds: pairs(&w.was.refunds, &w.now.refunds),
        fees: pairs(&w.was.fees, &w.now.fees),
        log: vec![],
    };
    let same = kept.setup.is_none() && kept.members.is_empty() && kept.changes.is_empty() && kept.deposits.is_empty() && kept.refunds.is_empty() && kept.fees.is_empty();
    let undo = coop::take(&mut w.now.next.undo);
    let reheld = finish(tx, &mut w, (!same).then_some((undo, kept)))?;
    if let Some(o) = out.as_object_mut() {
        o.insert("undo".into(), if same { Value::Null } else { json!(undo) });
        o.insert("reheld".into(), json!(reheld));
    }
    Ok(out)
}

/// Looks at the links again, proves the sums and writes. Gives the number of deposits back on hold by themselves.
fn finish(tx: &Connection, w: &mut Work, undo: Option<(i64, Kept)>) -> Out<usize> {
    w.settle();
    drop_hints(&w.was, &mut w.now);
    let of = |w: &Work, id: &i64| w.now.deposits[id].sample;
    let held: Vec<i64> = matching::reheld(&w.was, &w.now).into_iter().filter(|id| !w.direct.contains(id)).collect();
    let linked: Vec<i64> = w.now.deposits.values().filter(|d| d.auto() && w.was.deposits.get(&d.id).is_none_or(|o| !o.auto() || o.first_member() != d.first_member())).map(|d| d.id).collect();
    for (act, ids) in [("deposit_auto", &linked), ("deposit_reheld", &held)] {
        if !ids.is_empty() {
            let sample = ids.iter().all(|id| of(w, id));
            w.lines.push(Line { who: "auto", act, member: None, vars: json!({ "n": ids.len() }), before: None, after: None, sample });
        }
    }
    versions(&w.was.members, &mut w.now.members);
    versions(&w.was.changes, &mut w.now.changes);
    versions(&w.was.deposits, &mut w.now.deposits);
    versions(&w.was.refunds, &mut w.now.refunds);
    versions(&w.was.fees, &mut w.now.fees);
    write(tx, &w.was, &w.now)?;
    prove(tx, &w.now)?;
    if w.fresh {
        tx.execute("DELETE FROM undo", [])?;
        tx.execute("DELETE FROM log WHERE sample", [])?;
    }
    for l in &w.lines {
        let text = |v: &Option<Value>| v.as_ref().map(Value::to_string);
        tx.prepare_cached("INSERT INTO log (at, who, act, member_id, vars, before, after, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)")?
            .execute(params![now_ms(), l.who, l.act, l.member, l.vars.to_string(), text(&l.before), text(&l.after), l.sample])?;
    }
    let cleaned = scrub(tx, &w.scrub)?;
    if let Some((id, mut kept)) = undo.filter(|_| !w.fresh) {
        kept.log = cleaned;
        let data = serde_json::to_string(&kept).map_err(|_| user("error.storage"))?;
        tx.execute("INSERT INTO undo (id, at, data) VALUES (?1, ?2, ?3)", params![id, now_ms(), data])?;
        tx.execute("DELETE FROM undo WHERE id <= ?1", [id - UNDO_KEPT])?;
    }
    db::bump(tx)?;
    Ok(held.len())
}

/// The rules no single form can see: histories that never go below zero, numbers used once.
fn check_people(was: &Data, now: &Data) -> Out<()> {
    let mut touched: BTreeSet<i64> = pairs(&was.changes, &now.changes).into_iter().filter_map(|(a, b)| a.or(b)).map(|c| c.member).collect();
    if was.unit() != now.unit() {
        touched.extend(now.members.keys());
    }
    touched.extend(now.members.keys().filter(|id| !was.members.contains_key(id)));
    let all = now.histories();
    for id in touched.iter().filter(|id| now.members.contains_key(id)) {
        check_history(all.get(id).map_or(&[][..], Vec::as_slice), now.unit(), now.digits())?;
    }
    let mut seen = BTreeSet::new();
    if now.members.values().any(|m| !seen.insert(m.no.to_lowercase())) {
        return Err(user("error.no_taken"));
    }
    Ok(())
}

/// A line of the log as it was: id, vars, before, after.
type Scrubbed = (i64, String, Option<String>, Option<String>);

/// The names and values of a deleted member leave the log. The lines stay.
fn scrub(tx: &Connection, members: &[i64]) -> Out<Vec<Scrubbed>> {
    let mut gone = vec![];
    for member in members {
        let sql = "SELECT id, vars, before, after FROM log WHERE member_id = ?1 OR EXISTS (SELECT 1 FROM json_each(log.vars, '$.members') WHERE value = ?1)";
        gone.extend(db::all(tx, sql, [member], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get(2)?, r.get(3)?)))?);
    }
    gone.sort_by_key(|l| l.0);
    gone.dedup_by_key(|l| l.0);
    for (id, vars, _, _) in &gone {
        let mut vars: Value = serde_json::from_str(vars).unwrap_or_default();
        if vars.get("name").is_some() {
            vars["name"] = Value::Null;
        }
        tx.prepare_cached("UPDATE log SET vars = ?2, before = NULL, after = NULL WHERE id = ?1")?.execute(params![id, vars.to_string()])?;
    }
    Ok(gone)
}

/// Adds up what is really in the tables. Money that came in is confirmed, held or no share capital, and nothing else.
fn prove(tx: &Connection, now: &Data) -> Out<()> {
    let sum = |sql: &str| db::count(tx, sql, []);
    let total = sum("SELECT coalesce(sum(amount), 0) FROM deposits")?;
    let held = sum("SELECT coalesce(sum(amount), 0) FROM deposits WHERE by IS NULL")?;
    let share = sum("SELECT coalesce(sum(amount), 0) FROM parts WHERE kind = 'share'")?;
    let out = sum("SELECT coalesce(sum(amount), 0) FROM parts WHERE kind <> 'share'")?;
    let paid = sum("SELECT coalesce(sum(paid), 0) FROM refunds")?;
    let closed = sum("SELECT coalesce(sum(closed), 0) FROM refunds")?;
    let split = sum("SELECT count(*) FROM deposits d WHERE (SELECT coalesce(sum(amount), 0) FROM parts p WHERE p.deposit_id = d.id) <> iif(d.by IS NULL, 0, d.amount)")?;
    let c = Check::new(now, "9999-12-31");
    let same = c.total == total && c.held.1 == held && c.confirmed() == share - closed && c.out.1 == out;
    if split != 0 || !same || !c.holds() || (share - closed) + held + out != total - paid - (closed - paid) {
        eprintln!("proof: total {total}, share {share}, held {held}, out {out}, paid {paid}, closed {closed}, split {split}");
        return Err(user("error.proof"));
    }
    Ok(())
}

fn rows<T: PartialEq>(was: &Table<T>, now: &Table<T>, mut save: impl FnMut(&T, bool) -> rusqlite::Result<usize>) -> rusqlite::Result<()> {
    for (id, row) in now {
        if was.get(id) != Some(row) {
            save(row, was.contains_key(id))?;
        }
    }
    Ok(())
}

fn write(tx: &Connection, was: &Data, now: &Data) -> rusqlite::Result<()> {
    // Rows point at each other: what is left at the end has to be right, not each step.
    tx.pragma_update(None, "defer_foreign_keys", true)?;
    let gone = |table: &str, ids: Vec<i64>| -> rusqlite::Result<()> {
        for id in ids {
            tx.prepare_cached(&format!("DELETE FROM {table} WHERE id = ?1"))?.execute([id])?;
        }
        Ok(())
    };
    fn missing<T>(was: &Table<T>, now: &Table<T>) -> Vec<i64> {
        was.keys().filter(|id| !now.contains_key(id)).copied().collect()
    }
    for d in was.deposits.values().filter(|d| !d.held() && now.deposits.get(&d.id).is_none_or(|n| n.parts != d.parts)) {
        tx.prepare_cached("DELETE FROM parts WHERE deposit_id = ?1")?.execute([d.id])?;
    }
    gone("deposits", missing(&was.deposits, &now.deposits))?;
    gone("refunds", missing(&was.refunds, &now.refunds))?;
    gone("fees", missing(&was.fees, &now.fees))?;
    gone("changes", missing(&was.changes, &now.changes))?;
    gone("members", missing(&was.members, &now.members))?;
    // Two members may trade numbers.
    for m in now.members.values().filter(|m| was.members.get(&m.id).is_some_and(|o| o.no != m.no)) {
        tx.prepare_cached("UPDATE members SET no = ?2 WHERE id = ?1")?.execute(params![m.id, format!("\u{1}{}", m.id)])?;
    }
    rows(&was.members, &now.members, |m, _| {
        tx.prepare_cached("INSERT INTO members (id, no, name, phone4, aliases, due, note, sample, ver) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
            ON CONFLICT (id) DO UPDATE SET no = excluded.no, name = excluded.name, phone4 = excluded.phone4, aliases = excluded.aliases, due = excluded.due, note = excluded.note, sample = excluded.sample, ver = excluded.ver")?
            .execute(params![m.id, m.no, m.name, m.phone4, json!(m.aliases).to_string(), m.due, m.note, m.sample, m.ver])
    })?;
    rows(&was.changes, &now.changes, |c, _| {
        tx.prepare_cached("INSERT INTO changes (id, member_id, date, kind, shares, sample, ver) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            ON CONFLICT (id) DO UPDATE SET member_id = excluded.member_id, date = excluded.date, kind = excluded.kind, shares = excluded.shares, sample = excluded.sample, ver = excluded.ver")?
            .execute(params![c.id, c.member, c.date, c.kind.name(), c.shares, c.sample, c.ver])
    })?;
    rows(&was.deposits, &now.deposits, |d, _| {
        let hint = d.hint.as_ref().map(Value::to_string);
        let learned = d.learned.as_ref().map(|l| json!(l).to_string());
        tx.prepare_cached("INSERT INTO deposits (id, date, time, name, amount, memo, by, returned, returned_from, hint, batch, sample, ver, learned) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
            ON CONFLICT (id) DO UPDATE SET date = excluded.date, time = excluded.time, name = excluded.name, amount = excluded.amount, memo = excluded.memo, by = excluded.by, returned = excluded.returned,
            returned_from = excluded.returned_from, hint = excluded.hint, batch = excluded.batch, sample = excluded.sample, ver = excluded.ver, learned = excluded.learned")?
            .execute(params![d.id, d.date, d.time, d.name, d.amount, d.memo, d.by, d.returned, d.returned_from, hint, d.batch, d.sample, d.ver, learned])?;
        if was.deposits.get(&d.id).is_none_or(|o| o.parts != d.parts) {
            for p in &d.parts {
                tx.prepare_cached("INSERT INTO parts (deposit_id, kind, member_id, amount, note) VALUES (?1, ?2, ?3, ?4, ?5)")?.execute(params![d.id, p.kind, p.member, p.amount, p.note])?;
            }
        }
        Ok(1)
    })?;
    rows(&was.refunds, &now.refunds, |r, _| {
        tx.prepare_cached("INSERT INTO refunds (id, member_id, date, paid, closed, note, batch, sample, ver) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
            ON CONFLICT (id) DO UPDATE SET member_id = excluded.member_id, date = excluded.date, paid = excluded.paid, closed = excluded.closed, note = excluded.note, batch = excluded.batch, sample = excluded.sample, ver = excluded.ver")?
            .execute(params![r.id, r.member, r.date, r.paid, r.closed, r.note, r.batch, r.sample, r.ver])
    })?;
    rows(&was.fees, &now.fees, |f, _| {
        tx.prepare_cached("INSERT INTO fees (id, member_id, date, kind, amount, note, sample, ver) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            ON CONFLICT (id) DO UPDATE SET member_id = excluded.member_id, date = excluded.date, kind = excluded.kind, amount = excluded.amount, note = excluded.note, sample = excluded.sample, ver = excluded.ver")?
            .execute(params![f.id, f.member, f.date, f.kind, f.amount, f.note, f.sample, f.ver])
    })?;
    if was.setup != now.setup {
        db::put_setting(tx, "setup", &json!(now.setup))?;
    }
    if was.own_setup != now.own_setup {
        db::put_setting(tx, "own_setup", &json!(now.own_setup))?;
    }
    db::put_setting(tx, "next", &json!(now.next))?;
    Ok(())
}

fn restore<T: Record>(now: &mut Table<T>, pairs: Vec<Pair<T>>, id: impl Fn(&T) -> i64) -> Out<()> {
    for (before, after) in pairs {
        let key = before.as_ref().or(after.as_ref()).map(&id).unwrap_or_default();
        if now.get(&key).map(T::core) != after {
            return Err(user("error.undo_changed"));
        }
        match before {
            Some(row) => now.insert(key, row),
            None => now.remove(&key),
        };
    }
    Ok(())
}

/// Takes one change back, unless something changed the same rows since or it would no longer be right.
pub fn undo(app: &App, id: i64) -> Rpc {
    let changed = || user("error.undo_changed");
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let data: String = db::one(&tx, "SELECT data FROM undo WHERE id = ?1", [id], |r| r.get(0))?.ok_or_else(changed)?;
    let kept: Kept = serde_json::from_str(&data).map_err(|_| changed())?;
    let mut w = Work::new(app, &tx, PERSON)?;
    if let Some((before, after)) = kept.setup {
        let digits = |s: &Option<Setup>| s.as_ref().map(|s| coop::digits(&s.currency));
        let empty = w.now.members.is_empty() && !w.now.has_money();
        if w.now.setup != after || (w.now.has_money() && digits(&before) != digits(&after)) || (before.is_none() && !empty) {
            return Err(changed());
        }
        w.now.setup = before;
    }
    let one = |a: &Vec<Pair<coop::Member>>| if let [(a, b)] = &a[..] { a.as_ref().or(b.as_ref()).map(|m| (m.id, m.sample)) } else { None };
    let member = one(&kept.members);
    let sample = kept.members.iter().flat_map(|(a, b)| [a, b]).flatten().any(|m| m.sample) || kept.deposits.iter().flat_map(|(a, b)| [a, b]).flatten().any(|d| d.sample);
    restore(&mut w.now.members, kept.members, |m| m.id)?;
    restore(&mut w.now.changes, kept.changes, |c| c.id)?;
    restore(&mut w.now.deposits, kept.deposits, |d| d.id)?;
    restore(&mut w.now.refunds, kept.refunds, |r| r.id)?;
    restore(&mut w.now.fees, kept.fees, |f| f.id)?;
    let known = |id: &i64| w.now.members.contains_key(id);
    let whole = w.now.changes.values().all(|c| known(&c.member))
        && w.now.refunds.values().all(|r| known(&r.member))
        && w.now.fees.values().all(|f| known(&f.member))
        && w.now.deposits.values().flat_map(|d| &d.parts).filter_map(|p| p.member).all(|m| known(&m));
    if !whole || check_people(&w.was, &w.now).is_err() {
        return Err(changed());
    }
    let still = member.filter(|(id, _)| w.now.members.contains_key(id)).map(|(id, _)| id);
    w.log("undo", still, json!({}), None, None, sample);
    finish(&tx, &mut w, None)?;
    for (id, vars, before, after) in kept.log {
        tx.execute("UPDATE log SET vars = ?2, before = ?3, after = ?4 WHERE id = ?1", params![id, vars, before, after])?;
    }
    tx.execute("DELETE FROM undo WHERE id = ?1", [id])?;
    tx.commit()?;
    Ok(json!({}))
}

/// Keeps what the model suggested for deposits that are still as it saw them. Gives how many.
pub fn keep_hints(app: &App, asked: &[(Deposit, Option<Value>)], members: &Table<coop::Member>) -> Out<usize> {
    let mut c = app.db()?;
    let tx = c.transaction()?;
    let now = Data::load(&tx)?;
    let mut n = 0;
    for (seen, hint) in asked {
        if !now.deposits.get(&seen.id).is_some_and(|d| d.held() && d.same(seen)) {
            continue;
        }
        let known = |h: &&Value| h["parts"].as_array().into_iter().flatten().filter_map(|p| p["member"].as_i64()).all(|m| now.members.get(&m).is_some_and(|x| members.get(&m).is_some_and(|y| x.same(y))));
        let hint = hint.as_ref().filter(known);
        n += usize::from(hint.is_some());
        tx.execute("UPDATE deposits SET hint = ?2 WHERE id = ?1", params![seen.id, hint.map(Value::to_string)])?;
    }
    db::bump(&tx)?;
    tx.commit()?;
    Ok(n)
}

/// The log, the newest first, a page at a time. `twin` tells a member apart who shares a name.
pub fn log(c: &Connection, member: Option<i64>, from: &str, to: &str, before: Option<i64>, most: i64) -> Out<(Vec<Value>, bool)> {
    let start = day::begins_ms(from).unwrap_or(0);
    let end = day::begins_ms(&day::after(to, 1)).filter(|_| !to.is_empty()).unwrap_or(i64::MAX);
    let sql = "SELECT id, at, who, act, vars, before, after, member_id FROM log WHERE at >= ?1 AND at < ?2 AND id < ?3
        AND (?4 IS NULL OR member_id = ?4 OR EXISTS (SELECT 1 FROM json_each(log.vars, '$.members') WHERE value = ?4)) ORDER BY id DESC LIMIT ?5";
    let mut rows = db::all(c, sql, params![start, end, before.unwrap_or(i64::MAX), member, most + 1], |r| {
        let read = |s: Option<String>| s.and_then(|s| serde_json::from_str::<Value>(&s).ok()).unwrap_or(Value::Null);
        let mut vars = read(r.get(4)?);
        if let Some(o) = vars.as_object_mut() {
            o.remove("members");
        }
        Ok(json!({ "id": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)?, "who": r.get::<_, String>(2)?, "act": r.get::<_, String>(3)?, "vars": vars, "before": read(r.get(5)?), "after": read(r.get(6)?), "member_id": r.get::<_, Option<i64>>(7)? }))
    })?;
    let mut named: HashMap<String, Vec<(i64, Value)>> = HashMap::new();
    for (id, name, twin) in db::all(c, "SELECT id, name, no, phone4 FROM members", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, json!({ "no": r.get::<_, String>(2)?, "phone4": r.get::<_, String>(3)? }))))? {
        named.entry(coop::norm(&name)).or_default().push((id, twin));
    }
    let twins: HashMap<i64, Value> = named.into_values().filter(|all| all.len() > 1).flatten().collect();
    for l in &mut rows {
        l["twin"] = l["member_id"].as_i64().and_then(|id| twins.get(&id)).cloned().unwrap_or(Value::Null);
    }
    let more = rows.len() as i64 > most;
    rows.truncate(most as usize);
    Ok((rows, more))
}

/// Unlike any batch before, in this process or another.
pub fn batch() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!("{:x}-{:x}-{}", now_ms(), std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed) + 1)
}
