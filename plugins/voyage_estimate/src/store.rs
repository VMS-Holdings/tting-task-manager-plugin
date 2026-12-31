//! Sheets in the storage: opening one, saving an edit of it, and going back and forth in its edits.
//!
//! `edits` is a log that only grows: each row is `{ by, act, of, batch, set }`. Taking an edit back is a row of its own, so `seq` tells
//! every state of a sheet, and each side takes back only what it did.
use crate::calc::{Calc, Real, calc};
use crate::ctx::{By, Ctx};
use crate::edit::{self, Sheet};
use crate::places::{self, Places};
use crate::sea::Rules;
use crate::shape::{self, BODY};
use crate::val::{at, find, n, rows, same, text};
use crate::{brief, diff, toll, voyage};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::params;
use plugin_kit::serde_json::{Value, from_str, json};

/// How often one can go back, and how many rows of the log are kept for it.
const BACK: usize = 100;
const LOG: i64 = 400;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    Option,
    Voyage,
    Milestone,
}

pub struct Doc {
    pub what: What,
    pub id: i64,
    pub kind: String,
    pub name: String,
    pub body: Value,
    pub seq: i64,
    /// The estimate of an option, or the voyage of a milestone. A voyage has itself.
    pub parent: i64,
    pub sample: i64,
    /// `open`, `ready` or `done`; empty for an option.
    pub state: String,
    pub offhires: Vec<Value>,
}

pub fn parse(s: String) -> Value {
    from_str(&s).unwrap_or_default()
}

impl Doc {
    pub fn key(&self) -> String {
        let what = match self.what {
            What::Option => "option",
            What::Voyage => "voyage",
            What::Milestone => "milestone",
        };
        format!("{what}:{}", self.id)
    }

    pub fn calc(&self, now: i64) -> Calc {
        let real = Real { offhires: &self.offhires, now };
        calc(&self.body, &self.kind, (self.what != What::Option).then_some(&real))
    }

    pub fn records(&self) -> Option<&[Value]> {
        (self.what != What::Option).then_some(&self.offhires)
    }
}

pub fn open(x: &Ctx, key: &str) -> Out<Doc> {
    let (what, id) = key.split_once(':').and_then(|(w, id)| Some((w, id.parse::<i64>().ok()?))).ok_or_else(|| user("error.gone"))?;
    let found = match what {
        "option" => db::one(
            x.c,
            "SELECT o.kind, o.name, o.body, o.seq, o.estimate_id, e.sample FROM options o JOIN estimates e ON e.id = o.estimate_id WHERE o.id = ?1 AND o.deleted_at IS NULL AND e.deleted_at IS NULL",
            [id],
            |r| Ok(Doc { what: What::Option, id, kind: r.get(0)?, name: r.get(1)?, body: parse(r.get(2)?), seq: r.get(3)?, parent: r.get(4)?, sample: r.get(5)?, state: String::new(), offhires: vec![] }),
        )?,
        "voyage" => db::one(x.c, "SELECT kind, no, body, seq, sample, state FROM voyages WHERE id = ?1", [id], |r| {
            Ok(Doc { what: What::Voyage, id, kind: r.get(0)?, name: r.get(1)?, body: parse(r.get(2)?), seq: r.get(3)?, parent: id, sample: r.get(4)?, state: r.get(5)?, offhires: vec![] })
        })?,
        "milestone" => db::one(
            x.c,
            "SELECT v.kind, m.name, m.body, m.seq, m.voyage_id, v.sample, v.state FROM milestones m JOIN voyages v ON v.id = m.voyage_id WHERE m.id = ?1 AND m.deleted_at IS NULL",
            [id],
            |r| Ok(Doc { what: What::Milestone, id, kind: r.get(0)?, name: r.get(1)?, body: parse(r.get(2)?), seq: r.get(3)?, parent: r.get(4)?, sample: r.get(5)?, state: r.get(6)?, offhires: vec![] }),
        )?,
        _ => None,
    };
    let mut d = found.ok_or_else(|| user("error.gone"))?;
    match d.what {
        What::Voyage => d.offhires = voyage::offhires(x, id)?,
        What::Milestone => {
            d.offhires = rows(&d.body["offhires"]).to_vec();
            d.body = d.body["body"].take();
        }
        What::Option => {}
    }
    Ok(d)
}

/// The rules of the sheet for its distances.
pub fn rules(b: &Value) -> Rules {
    Rules::of(&b["zones"], &b["canals"])
}

/// What `work` makes of a sheet: the lock is kept and nothing new is wrong with it. Nothing is saved.
pub fn worked<T>(x: &Ctx, d: &Doc, work: impl FnOnce(&mut Sheet, &mut Value) -> Out<T>) -> Out<(T, Value, Vec<Value>)> {
    if d.state == "done" {
        return Err(user("error.done_voyage"));
    }
    let places = Places::load(x.c)?;
    let mut b = d.body.clone();
    let mut sheet = Sheet { kind: &d.kind, voyage: d.what != What::Option, places: &places, zones: rules(&b).zones, notes: vec![] };
    let out = work(&mut sheet, &mut b)?;
    let mut notes = sheet.notes;
    if !b["lock"].is_null() && !same(&b["lock"], &d.body["lock"]) {
        edit::begin_lock(&mut b, &d.kind, d.records(), x.now)?;
    }
    edit::hold_lock(&mut b, &d.kind, d.records(), x.now, &mut notes);
    let old = edit::faults(&d.body, &d.kind);
    if let Some((key, _)) = edit::faults(&b, &d.kind).into_iter().find(|f| !old.contains(f)) {
        return Err(user(key));
    }
    Ok((out, b, notes))
}

/// Changes a sheet and saves what is different. Gives what there is to tell. Edits with the same `batch` are taken back together.
pub fn edit<T>(x: &Ctx, d: &mut Doc, batch: Option<&str>, work: impl FnOnce(&mut Sheet, &mut Value) -> Out<T>) -> Out<(T, Vec<Value>)> {
    edit_with(x, d, json!({ "batch": batch }), work)
}

/// `more` goes into the row of the log: `kind` ([old, new]) and `swap`, which are not cells and are taken back with the edit.
fn edit_with<T>(x: &Ctx, d: &mut Doc, more: Value, work: impl FnOnce(&mut Sheet, &mut Value) -> Out<T>) -> Out<(T, Vec<Value>)> {
    let (out, b, notes) = worked(x, d, work)?;
    let set = diff::diff(&d.body, &b);
    if !set.is_empty() || !more["kind"].is_null() || !more["swap"].is_null() {
        learn(x, d, &b, &set)?;
        d.body = b;
        let mut row = json!({ "by": by(x), "act": "edit", "set": set });
        more.as_object().into_iter().flatten().for_each(|(k, v)| row[k] = v.clone());
        log(x, d, row)?;
        save(x, d)?;
    }
    Ok((out, notes))
}

/// Makes an option of another kind that has the same cells.
pub fn convert<T>(x: &Ctx, d: &mut Doc, kind: &str, work: impl FnOnce(&mut Sheet, &mut Value) -> Out<T>) -> Out<T> {
    let was = std::mem::replace(&mut d.kind, kind.into());
    Ok(edit_with(x, d, json!({ "kind": [was, kind] }), work)?.0)
}

/// Another main currency, also for what a voyage keeps beside its sheet.
pub fn change_currency(x: &Ctx, d: &mut Doc, to: &str, convert: bool) -> Out<Vec<Value>> {
    let (from, to) = (text(&d.body["currency"]).to_string(), shape::currency(to)?);
    if d.what == What::Milestone {
        return Err(user("bad.path"));
    }
    if from == to {
        return Ok(vec![]);
    }
    if d.state == "done" {
        return Err(user("error.done_voyage"));
    }
    let k = if convert { edit::factor(&d.body, &to)? } else { 1.0 };
    let mut swap = json!({ "from": from, "to": to, "k": k, "convert": convert, "beside": [] });
    if d.what == What::Voyage {
        voyage::swap(x, d, &mut swap)?;
    }
    Ok(edit_with(x, d, json!({ "swap": swap }), |_, b| edit::change_currency(b, &to, k, convert))?.1)
}

/// The same swap the other way.
fn unswap(s: &Value) -> Value {
    let beside: Vec<Value> = rows(&s["beside"]).iter().map(|b| json!({ "key": b["key"], "old": b["new"], "new": b["old"] })).collect();
    json!({ "from": s["to"], "to": s["from"], "k": 1.0 / n(&s["k"]), "convert": s["convert"], "beside": beside })
}

/// Two swaps after each other as one.
fn joined(a: &Value, b: &Value) -> Value {
    let mut beside = rows(&a["beside"]).to_vec();
    for s in rows(&b["beside"]) {
        match beside.iter_mut().find(|o| o["key"] == s["key"]) {
            Some(o) => o["new"] = s["new"].clone(),
            None => beside.push(s.clone()),
        }
    }
    json!({ "from": a["from"], "to": b["to"], "k": n(&a["k"]) * n(&b["k"]), "convert": a["convert"] == true || b["convert"] == true, "beside": beside })
}

fn by(x: &Ctx) -> &'static str {
    if x.by == By::Tool { "tool" } else { "screen" }
}

fn log(x: &Ctx, d: &mut Doc, row: Value) -> Out<()> {
    let key = d.key();
    d.seq += 1;
    x.c.execute("INSERT INTO edits (doc, seq, changes, at) VALUES (?1, ?2, ?3, ?4)", params![key, d.seq, row.to_string(), x.now])?;
    x.c.execute("DELETE FROM edits WHERE doc = ?1 AND seq <= ?2", params![key, d.seq - LOG])?;
    Ok(())
}

/// Writes the sheet and everything that is worked out from it.
pub fn save(x: &Ctx, d: &mut Doc) -> Out<()> {
    match d.what {
        What::Option => {
            let k = d.calc(x.now);
            let b = brief::option(&d.body, &k);
            x.c.execute("UPDATE options SET body = ?2, brief = ?3, seq = ?4, updated_at = ?5, kind = ?6 WHERE id = ?1", params![d.id, d.body.to_string(), b.to_string(), d.seq, x.now, d.kind])?;
            x.c.execute("UPDATE estimates SET updated_at = ?2, sample = CASE sample WHEN 0 THEN 0 ELSE 2 END WHERE id = ?1", params![d.parent, x.now])?;
        }
        What::Voyage => voyage::save(x, d)?,
        What::Milestone => {
            let body = json!({ "body": d.body, "offhires": d.offhires });
            x.c.execute("UPDATE milestones SET body = ?2, seq = ?3 WHERE id = ?1", params![d.id, body.to_string(), d.seq])?;
            voyage::touch(x, d.parent)?;
        }
    }
    db::bump(x.c)?;
    Ok(())
}

/// Remembers the distances and tolls the person wrote, but not those of the sample.
fn learn(x: &Ctx, d: &Doc, b: &Value, set: &[Value]) -> Out<()> {
    if d.sample > 0 || d.what == What::Milestone {
        return Ok(());
    }
    let canals = places::canals_text(&b["canals"]);
    let touched = |id: &str, keys: &[&str]| keys.iter().any(|k| set.iter().any(|c| text(&c["path"]).starts_with(&format!("legs/{id}/{k}")) || c["path"] == format!("legs/{id}")));
    for w in rows(&b["legs"]).windows(2) {
        let (l, id) = (&w[1], text(&w[1]["id"]));
        let (from, to) = (text(&w[0]["port"]), text(&l["port"]));
        let own = l["by"] == "hand" && touched(id, &["miles", "zone_miles"]);
        let real = touched(id, &["record"]) && n(&l["record"]["miles"]) > 0.0;
        let row = if real { &l["record"] } else { l };
        if (own || real) && n(&row["miles"]) > 0.0 && !from.is_empty() && !to.is_empty() {
            places::remember(x, None, from, to, &canals, n(&row["miles"]), n(&row["zone_miles"]))?;
        }
        let given = &l["charge"]["toll"];
        if let Some(canal) = toll::canal_of(l).filter(|_| !given.is_null() && touched(id, &["charge/toll"])) {
            let mut all = x.settings()?["tolls"].clone();
            all[canal] = json!({ "steps": given["steps"], "sdr": given["sdr"] });
            x.put("tolls", all)?;
        }
    }
    Ok(())
}

// ---------- back and forth ----------

struct Entry {
    seq: i64,
    row: Value,
}

fn entries(x: &Ctx, d: &Doc, after: i64) -> Out<Vec<Entry>> {
    Ok(db::all(x.c, "SELECT seq, changes FROM edits WHERE doc = ?1 AND seq > ?2 ORDER BY seq DESC", params![d.key(), after], |r| Ok(Entry { seq: r.get(0)?, row: parse(r.get(1)?) }))?)
}

/// The edit this side would take back next, and the one it would do again.
fn next(x: &Ctx, all: &[Entry]) -> (Option<i64>, Option<i64>) {
    let mine: Vec<&Entry> = all.iter().filter(|e| e.row["by"] == by(x)).collect();
    // Walking from the newest: what was taken back is skipped, what was done again counts once more.
    let mut gone: Vec<i64> = vec![];
    let mut state: Vec<(i64, bool)> = vec![];
    for e in &mine {
        match e.row["act"].as_str() {
            Some("edit") if !gone.contains(&e.seq) => state.push((e.seq, true)),
            Some("undo" | "redo") => {
                let of = e.row["of"].as_i64().unwrap_or(0);
                if !gone.contains(&of) {
                    gone.push(of);
                    state.push((of, e.row["act"] == "redo"));
                }
            }
            _ => {}
        }
    }
    let last_edit = mine.iter().find(|e| e.row["act"] == "edit").map_or(0, |e| e.seq);
    // A new edit ends what could be done again.
    let undone_since = |s: i64| mine.iter().any(|e| e.row["act"] == "undo" && e.row["of"] == s && e.seq > last_edit);
    let off: Vec<i64> = state.iter().filter(|(s, on)| !*on && undone_since(*s)).map(|(s, _)| *s).collect();
    let undo = state.iter().filter(|(_, on)| *on).map(|(s, _)| *s).max();
    (undo.filter(|_| off.len() < BACK), off.into_iter().min())
}

pub fn can(x: &Ctx, d: &Doc) -> Out<(bool, bool)> {
    let (undo, redo) = next(x, &entries(x, d, 0)?);
    Ok((undo.is_some(), redo.is_some()))
}

/// Takes back this side's last edit, or does it again. How many cells stayed as somebody else changed them.
pub fn step(x: &Ctx, d: &mut Doc, back: bool) -> Out<usize> {
    let all = entries(x, d, 0)?;
    let (undo, redo) = next(x, &all);
    match if back { undo } else { redo }.and_then(|s| all.into_iter().find(|e| e.seq == s)) {
        Some(e) => turn(x, d, &e, back),
        None => Ok(0),
    }
}

/// Takes back one edit, whatever was changed after it. Nothing happens when it is taken back already.
pub fn step_of(x: &Ctx, d: &mut Doc, seq: i64) -> Out<usize> {
    let all = entries(x, d, 0)?;
    let last = all.iter().find(|e| e.row["of"] == seq);
    if last.is_some_and(|e| e.row["act"] == "undo") {
        return Ok(0);
    }
    let e = all.iter().find(|e| e.seq == seq && e.row["act"] == "edit").ok_or_else(|| user("error.gone"))?;
    turn(x, d, e, true)
}

fn turn(x: &Ctx, d: &mut Doc, e: &Entry, back: bool) -> Out<usize> {
    if d.state == "done" {
        return Err(user("error.done_voyage"));
    }
    let mut b = d.body.clone();
    let mut skipped = diff::apply(BODY, &mut b, rows(&e.row["set"]), back);
    let (from, to) = if back { (1, 0) } else { (0, 1) };
    let kind = if e.row["kind"][from] == d.kind.as_str() { text(&e.row["kind"][to]).to_string() } else { d.kind.clone() };
    // Cells that only fit together with one that stayed: then all of it stays. So does half a currency.
    let old = edit::faults(&d.body, &d.kind);
    let swaps = !e.row["swap"].is_null();
    let stays = (swaps && skipped > 0) || edit::faults(&b, &kind).iter().any(|f| !old.contains(f));
    if stays {
        b = d.body.clone();
        skipped = rows(&e.row["set"]).len();
    }
    let mut row = json!({ "by": by(x), "act": if back { "undo" } else { "redo" }, "of": e.seq, "batch": e.row["batch"] });
    if !stays && kind != d.kind {
        row["kind"] = json!([d.kind, kind]);
        d.kind = kind;
    }
    if !stays && swaps {
        let mut swap = if back { unswap(&e.row["swap"]) } else { e.row["swap"].clone() };
        if d.what == What::Voyage {
            voyage::swap(x, d, &mut swap)?;
        }
        row["swap"] = swap;
    }
    row["set"] = json!(diff::diff(&d.body, &b));
    d.body = b;
    log(x, d, row)?;
    save(x, d)?;
    Ok(skipped)
}

/// Takes back the edits of all sheets that were made together.
pub fn unset(x: &Ctx, batch: &str) -> Out<usize> {
    let found = db::all(x.c, "SELECT doc, seq, changes FROM edits WHERE changes LIKE '%' || ?1 || '%'", [batch], |r| Ok((r.get::<_, String>(0)?, Entry { seq: r.get(1)?, row: parse(r.get(2)?) })))?;
    let mine: Vec<&(String, Entry)> = found.iter().filter(|(_, e)| !batch.is_empty() && e.row["batch"] == batch).collect();
    let mut count = 0;
    for (doc, e) in mine.iter().filter(|(_, e)| e.row["act"] == "edit") {
        let taken = mine.iter().filter(|(o, u)| o == doc && u.row["of"] == e.seq).max_by_key(|(_, u)| u.seq).is_some_and(|(_, u)| u.row["act"] == "undo");
        if let (false, Ok(mut d)) = (taken, open(x, doc)) {
            turn(x, &mut d, e, true)?;
            count += 1;
        }
    }
    Ok(count)
}

/// The sheet as it was at an edit, as an edit of its own.
pub fn reset(x: &Ctx, d: &mut Doc, seq: i64) -> Out<()> {
    let later = entries(x, d, seq)?;
    if seq < d.seq && later.last().is_none_or(|e| e.seq != seq + 1) {
        return Err(user("error.gone"));
    }
    let mut then = d.body.clone();
    let mut kind = d.kind.clone();
    let mut more = json!({});
    for e in &later {
        diff::apply(BODY, &mut then, rows(&e.row["set"]), true);
        if let Some(k) = e.row["kind"][0].as_str() {
            kind = k.into();
        }
        if !e.row["swap"].is_null() {
            let mut swap = unswap(&e.row["swap"]);
            if d.what == What::Voyage {
                voyage::swap(x, d, &mut swap)?;
            }
            more["swap"] = if more["swap"].is_null() { swap } else { joined(&more["swap"], &swap) };
        }
    }
    if kind != d.kind {
        more["kind"] = json!([d.kind, kind]);
        d.kind = kind;
    }
    edit_with(x, d, more, |_, b| {
        *b = then;
        Ok(())
    })?;
    Ok(())
}

// ---------- cells ----------

/// `doc.set`: every cell or none. Those somebody changed since they were read come back as conflicts.
pub fn set(x: &Ctx, d: &mut Doc, sets: &[Value]) -> Out<Result<Vec<Value>, Vec<Value>>> {
    let mut clash = vec![];
    for s in sets.iter().filter(|s| s.get("old").is_some()) {
        let now = at(&d.body, text(&s["path"]));
        // A cell of a record that is not there yet is blank in every way.
        let blank = now.is_null() && shape::at(BODY, text(&s["path"])).is_some_and(|(shape, _)| same(&shape::blank(shape), &s["old"]));
        // A time comes as text, so it is read before it is compared.
        let new = edit::clean(&d.body, text(&s["path"]), &s["new"], &mut vec![]).unwrap_or_else(|_| s["new"].clone());
        if !same(now, &s["old"]) && !same(now, &new) && !blank {
            clash.push(json!({ "path": s["path"], "now": now }));
        }
    }
    if !clash.is_empty() {
        return Ok(Err(clash));
    }
    let was_locked = !d.body["lock"].is_null();
    let ((), mut notes) = edit(x, d, None, |sheet, b| sets.iter().try_for_each(|s| sheet.set(b, text(&s["path"]), &s["new"])))?;
    let opens = sets.iter().any(|s| s["path"] == "lock" && s["new"].is_null());
    if was_locked && opens && sets.len() > 1 {
        notes.push(json!({ "key": "note.unlocked_apply", "vars": {} }));
    }
    Ok(Ok(notes))
}

/// Puts a ship of the list into the sheet, as a copy.
pub fn take_vessel(x: &Ctx, d: &mut Doc, id: i64) -> Out<Vec<Value>> {
    let v = crate::vessels::get(x, id)?.ok_or_else(|| user("error.gone"))?;
    let ((), notes) = edit(x, d, None, |_, b| {
        b["vessel"] = v;
        if find(&b["vessel"]["sets"], text(&b["set"])).is_none() {
            b["set"] = b["vessel"]["sets"][0]["id"].clone();
        }
        edit::forget_sets(b);
        Ok(())
    })?;
    Ok(notes)
}

/// Puts a row into the trash, or takes it out again.
pub fn trash(x: &Ctx, table: &str, id: i64, back: bool) -> Rpc {
    let n = x.c.execute(&format!("UPDATE {table} SET deleted_at = ?2 WHERE id = ?1 AND (deleted_at IS NULL) <> ?3"), params![id, (!back).then_some(x.now), back])?;
    if n == 0 {
        return Err(user("error.gone"));
    }
    db::bump(x.c)?;
    Ok(json!({ "id": id }))
}
