//! Lots: a production run made with one version of an item and of everything in it, and the warning when that version became old.
use crate::app::Cx;
use crate::bom::{Node, Walk, child, totals};
use crate::effect::{self, Rel};
use crate::history::{About, Tab, log, stale, touch};
use crate::model::{self, Briefs, Exact, Filter, id, item, lot_name, number_arg, on, rank, rows};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

const MOST_RUN: i64 = 9_999_999;
const MOST_NOTE: usize = 500;

/// Items and their versions, each read once however many lots name them.
pub struct Look<'a> {
    cx: &'a Cx<'a>,
    pub briefs: Briefs<'a>,
    rels: RefCell<HashMap<i64, Rc<Vec<Rel>>>>,
}

impl<'a> Look<'a> {
    pub fn new(cx: &'a Cx<'a>) -> Self {
        Look { cx, briefs: Briefs::new(cx), rels: RefCell::default() }
    }

    pub fn rels(&self, item: i64) -> Out<Rc<Vec<Rel>>> {
        if let Some(r) = self.rels.borrow().get(&item) {
            return Ok(r.clone());
        }
        let found = Rc::new(effect::of(self.cx, item)?);
        self.rels.borrow_mut().insert(item, found.clone());
        Ok(found)
    }

    fn warn(&self, item: i64, rel: i64, lot: &Lot) -> Out<Option<Value>> {
        let rels = self.rels(item)?;
        Ok(effect::place(self.cx, &rels, rel)?.and_then(|i| effect::warn(&rels, i, lot.n, &self.cx.today, &lot.due)))
    }
}

struct Lot {
    id: i64,
    n: i64,
    item: i64,
    rel: i64,
    rev: String,
    status: String,
    qty: i64,
    due: String,
    labels: Value,
    note: String,
    state: String,
    sample: bool,
    by: String,
    created: i64,
    updated: i64,
    v: i64,
    children: i64,
}

fn load(cx: &Cx, id: i64) -> Out<Lot> {
    let sql = "SELECT l.*, r.rev, r.status, (SELECT count(*) FROM lot_rows x WHERE x.lot = l.id) AS children FROM lots l JOIN releases r ON r.id = l.rel WHERE l.id = ?1";
    let found = db::one(cx.c, sql, [id], |r| {
        Ok(Lot {
            id,
            n: r.get("n")?,
            item: r.get("item")?,
            rel: r.get("rel")?,
            rev: r.get("rev")?,
            status: r.get("status")?,
            qty: r.get("qty")?,
            due: r.get("due")?,
            labels: model::parsed(&r.get::<_, String>("labels")?),
            note: r.get("note")?,
            state: r.get("state")?,
            sample: r.get("sample")?,
            by: r.get("by")?,
            created: r.get("created")?,
            updated: r.get("updated")?,
            v: r.get("v")?,
            children: r.get("children")?,
        })
    })?;
    found.ok_or(user("error.gone"))
}

/// Rows whose item has a newer release than the one they were made with.
const OVERTAKEN: &str = "SELECT x.item, x.rel FROM lot_rows x WHERE x.lot = ?1 AND x.qty <> '0'
  AND EXISTS (SELECT 1 FROM releases r WHERE r.item = x.item AND r.id > x.rel) ORDER BY x.pos";

/// The worst warning of an unfinished lot: its own, else one of what goes into it, with that item.
fn worst(look: &Look, lot: &Lot) -> Rpc {
    if lot.state == "done" {
        return Ok(Value::Null);
    }
    let own = look.warn(lot.item, lot.rel, lot)?.unwrap_or(Value::Null);
    if own["level"] == "red" {
        return Ok(own);
    }
    let mut best = own;
    for (part, rel) in db::all(look.cx.c, OVERTAKEN, [lot.id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
        let Some(mut w) = look.warn(part, rel, lot)? else { continue };
        let red = w["level"] == "red";
        if red || best.is_null() {
            w["item"] = look.briefs.get(part)?;
            best = w;
        }
        if red {
            break;
        }
    }
    Ok(best)
}

fn row(look: &Look, lot: &Lot) -> Rpc {
    Ok(json!({ "id": lot.id, "number": lot_name(lot.n), "item": look.briefs.get(lot.item)?, "rev": lot.rev, "status": lot.status, "qty": lot.qty, "due": lot.due,
        "state": lot.state, "labels": lot.labels, "note": lot.note, "sample": lot.sample, "v": lot.v, "warn": worst(look, lot)?, "children": lot.children }))
}

/// Unfinished lots with a warning, red ones first.
pub fn warned(cx: &Cx) -> Out<Vec<Value>> {
    let look = Look::new(cx);
    let mut out = vec![];
    for id in model::ids(cx, "SELECT id FROM lots WHERE state <> 'done' ORDER BY n DESC", &[])? {
        let r = row(&look, &load(cx, id)?)?;
        if !r["warn"].is_null() {
            out.push(r);
        }
    }
    out.sort_by_key(|r| r["warn"]["level"] != "red");
    Ok(out)
}

pub fn list(cx: &Cx, a: &Value) -> Rpc {
    let mut f = Filter::default();
    f.find(&s(a, "q"), &["printf('LOT-%05d', l.n)", "i.number", "i.ext", "i.name", "l.labels"]);
    f.is("l.state", s(a, "state"));
    let part = a["item"].as_i64();
    if let Some(part) = part {
        f.add("l.item = ? OR EXISTS (SELECT 1 FROM lot_rows x WHERE x.lot = l.id AND x.item = ?)", part);
    }
    let sql = format!("SELECT l.id, l.qty FROM lots l JOIN items i ON i.id = l.item WHERE {} ORDER BY l.n DESC", f.sql());
    let mut found: Vec<(i64, i64)> = db::all(cx.c, &sql, f.with(), |r| Ok((r.get(0)?, r.get(1)?)))?;
    let look = Look::new(cx);
    if on(a, "old") {
        let mut old = HashSet::new();
        for (id, _) in &found {
            if worst(&look, &load(cx, *id)?)?["level"] == "red" {
                old.insert(*id);
            }
        }
        found.retain(|x| old.contains(&x.0));
    }
    let (limit, offset) = model::page(a);
    let shown = found.iter().skip(offset as usize).take(limit as usize);
    let one = |(id, _): &(i64, i64)| {
        let lot = load(cx, *id)?;
        let mut r = row(&look, &lot)?;
        if let Some(part) = part {
            let made = "SELECT r.rev FROM lot_rows x JOIN releases r ON r.id = x.rel WHERE x.lot = ?1 AND x.item = ?2 ORDER BY x.pos LIMIT 1";
            r["role"] = json!(if lot.item == part { "main" } else { "child" });
            r["made"] = if lot.item == part { json!(lot.rev) } else { json!(db::one(cx.c, made, (lot.id, part), |r| r.get::<_, String>(0))?) };
        }
        Ok(r)
    };
    Ok(json!({ "total": found.len(), "qty": found.iter().map(|x| x.1).sum::<i64>(), "rows": shown.map(one).collect::<Out<Vec<_>>>()? }))
}

/// Text of a kept number as people read it. Empty: it was too large to work out.
fn shown(text: &str) -> Value {
    Exact::parse(text).map_or(Value::Null, |n| json!(n.shown()))
}

pub fn get(cx: &Cx, a: &Value) -> Rpc {
    let lot = load(cx, id(a, "id")?)?;
    let look = Look::new(cx);
    let next = model::next_lot(cx)?;
    let sql = "SELECT x.item, x.rel, r.rev, x.per, x.qty, x.manual FROM lot_rows x JOIN releases r ON r.id = x.rel WHERE x.lot = ?1 ORDER BY x.pos";
    type Row = (i64, i64, String, String, String, bool);
    let found: Vec<Row> = db::all(cx.c, sql, [lot.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?;
    let one = |(part, rel, rev, per, qty, manual): Row| {
        let rels = look.rels(part)?;
        let now = effect::current(&rels, &effect::now(cx, part, &rels, next)?).map_or("", |i| &rels[i].rev);
        let quiet = lot.state == "done" || qty == "0";
        let warn = if quiet { None } else { look.warn(part, rel, &lot)? };
        Ok(json!({ "item": look.briefs.get(part)?, "rev": rev, "per": shown(&per), "qty": shown(&qty), "manual": manual, "now_rev": now, "warn": warn }))
    };
    let mut out = row(&look, &lot)?;
    out["rows"] = json!(found.into_iter().map(one).collect::<Out<Vec<_>>>()?);
    out["created"] = json!(lot.created);
    out["updated"] = json!(lot.updated);
    out["by"] = json!(lot.by);
    Ok(out)
}

// ---------- making one ----------
/// What goes into a lot: each item with the version this lot takes and how many go into one.
struct Part {
    item: i64,
    rel: Option<i64>,
    rev: String,
    per: Option<Exact>,
}

impl Part {
    /// `item:rel`. A lot can hold an item in two versions, each with its own row.
    fn key(&self) -> String {
        format!("{}:{}", self.item, self.rel.map_or_else(String::new, |r| r.to_string()))
    }
}

/// Everything below a release. A child fixed to a version keeps it, any other takes the version of this lot number and day.
fn parts(look: &Look, item: i64, rel: i64, n: i64) -> Out<Vec<Part>> {
    let cx = look.cx;
    let mut walk = Walk::new(cx);
    let root = Node::Fixed(item, rel);
    let all = totals(root, |node| {
        let mut out = vec![];
        for r in walk.rows(node)?.iter() {
            let part = child(node, r).item();
            let to = match r["pin"].as_i64() {
                Some(pin) => Node::Fixed(part, pin),
                None => {
                    let rels = look.rels(part)?;
                    effect::for_lot(&rels, n, &cx.today).map_or(Node::Leaf(part), |(i, _)| Node::Fixed(part, rels[i].id))
                }
            };
            out.push((to, Exact::of(r["qty"].as_i64().unwrap_or(0))));
        }
        Ok(out)
    })?;
    let one = |(node, per): (Node, Option<Exact>)| {
        let rel = if let Node::Fixed(_, rel) = node { Some(rel) } else { None };
        let rev = db::one(cx.c, "SELECT rev FROM releases WHERE id = ?1", [rel], |r| r.get(0))?.unwrap_or_default();
        Ok(Part { item: node.item(), rel, rev, per })
    };
    all.into_iter().skip(1).map(one).collect()
}

/// A quantity typed for one row, as exact text.
fn typed(cx: &Cx, v: &Value) -> Out<Option<Exact>> {
    let text = number_arg(v, &cx.env.lang);
    let fine = |t: &str| t.split('.').nth(1).is_none_or(|part| part.len() <= 4) && t.split('.').next().is_some_and(|w| w.len() <= 15);
    if text.is_empty() { Ok(None) } else { Exact::parse(&text).filter(|_| fine(&text)).map(Some).ok_or(user("error.qty")) }
}

fn run_of(cx: &Cx, a: &Value) -> Out<i64> {
    number_arg(&a["qty"], &cx.env.lang).parse().ok().filter(|n| (1..=MOST_RUN).contains(n)).ok_or(user("error.run"))
}

/// The release a lot is made with: the one asked for, else the one for this number and day. The flag says that it has not started.
fn release_for(rels: &[Rel], asked: Option<i64>, n: i64, today: &str) -> Out<(usize, bool)> {
    let (at, future) = match asked {
        Some(rel) => (rels.iter().position(|r| r.id == rel).ok_or(user("error.gone"))?, false),
        None => effect::for_lot(rels, n, today).ok_or(user("error.no_release"))?,
    };
    if rank(&rels[at].status) == rank("old") { Err(user("error.lot_old")) } else { Ok((at, future)) }
}

fn makeable(cx: &Cx, a: &Value) -> Out<model::Item> {
    let i = item(cx, id(a, "item")?)?;
    match (i.kind(), i.rel) {
        ("doc", _) => Err(user("error.lot_doc")),
        (_, None) => Err(user("error.no_release")),
        _ => Ok(i),
    }
}

struct Made {
    part: Part,
    qty: Option<Exact>,
    manual: bool,
}

fn made(look: &Look, item: i64, rel: i64, n: i64, qty: i64, set: &Value) -> Out<Vec<Made>> {
    let one = |part: Part| {
        let own = typed(look.cx, &set[part.key()])?;
        let qty = own.or_else(|| part.per.and_then(|p| p.times(Exact::whole(qty))));
        Ok(Made { qty, manual: own.is_some(), part })
    };
    parts(look, item, rel, n)?.into_iter().map(one).collect()
}

pub fn plan(cx: &Cx, a: &Value) -> Rpc {
    let i = makeable(cx, a)?;
    let look = Look::new(cx);
    let (n, rels) = (model::next_lot(cx)?, look.rels(i.id)?);
    let (at, future) = release_for(&rels, a["rel"].as_i64(), n, &cx.today)?;
    let r = &rels[at];
    let said = |key: &str| json!({ "key": format!("lot_hint.{key}"), "vars": { "rev": r.rev } });
    let hint = if future { Some(said("future")) } else { effect::change_ahead(&rels, at, n, &cx.today).or_else(|| i.changed.then(|| said("changed"))) };
    let qty = run_of(cx, a).unwrap_or(0);
    let all = if on(a, "children") { made(&look, i.id, r.id, n, qty, &a["set"])? } else { vec![] };
    let one = |m: Made| {
        Ok(json!({ "item": look.briefs.get(m.part.item)?, "rel": m.part.rel, "rev": m.part.rev, "per": m.part.per.map(Exact::shown),
            "qty": m.qty.map(Exact::shown), "manual": m.manual, "none": m.part.rel.is_none() }))
    };
    let choices: Vec<Value> = rels.iter().rev().filter(|r| r.status != "old").map(|r| json!({ "rel": r.id, "rev": r.rev, "status": r.status })).collect();
    Ok(json!({ "number": lot_name(n), "choices": choices, "rel": r.id, "rev": r.rev, "hint": hint, "changed": i.changed,
        "rows": all.into_iter().map(one).collect::<Out<Vec<_>>>()? }))
}

fn due_of(a: &Value) -> Out<String> {
    model::day_arg(a, "due")?.ok_or(user("error.due"))
}

fn note_of(a: &Value) -> Out<String> {
    let note = s(a, "note");
    if note.chars().count() > MOST_NOTE { Err(user("error.note_long")) } else { Ok(note) }
}

pub fn make(cx: &Cx, a: &Value) -> Rpc {
    let i = makeable(cx, a)?;
    let (qty, due, note) = (run_of(cx, a)?, due_of(a)?, note_of(a)?);
    let look = Look::new(cx);
    let n = model::lot_number(cx)?;
    let rels = look.rels(i.id)?;
    let (at, _) = release_for(&rels, a["rel"].as_i64(), n, &cx.today)?;
    let labels = json!(model::labels(&a["labels"])).to_string();
    cx.c.execute(
        "INSERT INTO lots (n, item, rel, qty, due, labels, note, sample, by, created, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
        (n, i.id, rels[at].id, qty, due, labels, note, cx.sample, cx.by, cx.at),
    )?;
    let lot = cx.c.last_insert_rowid();
    if on(a, "children") {
        let off: HashSet<&str> = rows(a, "off").iter().filter_map(Value::as_str).collect();
        for (pos, m) in made(&look, i.id, rels[at].id, n, qty, &a["set"])?.into_iter().enumerate().filter(|(_, m)| m.part.rel.is_some()) {
            let out = off.contains(m.part.key().as_str());
            let qty = if out { Some(Exact::ZERO) } else { m.qty };
            cx.c.prepare_cached("INSERT INTO lot_rows (lot, item, rel, per, qty, manual, pos) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?.execute((
                lot,
                m.part.item,
                m.part.rel,
                m.part.per.map_or_else(String::new, Exact::text),
                qty.map_or_else(String::new, Exact::text),
                out || m.manual,
                pos as i64,
            ))?;
        }
    }
    touch(cx, Tab::Lots, lot, true)?;
    log(cx, "lot_new", About { lot: Some(lot), item: Some(i.id), name: &i.name, number: &lot_name(n), ..About::default() })?;
    Ok(json!({ "id": lot, "number": lot_name(n) }))
}

/// Works the rows out again for another quantity. A row the person set stays.
fn recount(cx: &Cx, lot: i64, qty: i64) -> Out<()> {
    let all: Vec<(i64, String)> = db::all(cx.c, "SELECT rowid, per FROM lot_rows WHERE lot = ?1 AND manual = 0", [lot], |r| Ok((r.get(0)?, r.get(1)?)))?;
    for (row, per) in all {
        let n = Exact::parse(&per).and_then(|p| p.times(Exact::whole(qty))).map_or_else(String::new, Exact::text);
        cx.c.prepare_cached("UPDATE lot_rows SET qty = ?2 WHERE rowid = ?1")?.execute((row, n))?;
    }
    Ok(())
}

pub fn save(cx: &Cx, a: &Value) -> Rpc {
    let me = id(a, "id")?;
    if let Some(conflict) = stale(cx, Tab::Lots, me, a)? {
        return Ok(conflict);
    }
    let lot = load(cx, me)?;
    let given = |k: &str| a.get(k).is_some();
    let due = if given("due") { due_of(a)? } else { lot.due };
    let note = if given("note") { note_of(a)? } else { lot.note };
    let labels = if given("labels") { json!(model::labels(&a["labels"])) } else { lot.labels };
    let state = Some(s(a, "state")).filter(|x| ["wait", "run", "done"].contains(&x.as_str())).unwrap_or(lot.state.clone());
    let qty = if a["qty"].is_null() { lot.qty } else { run_of(cx, a)? };
    if qty != lot.qty {
        if lot.state != "wait" {
            return Err(user("error.lot_started"));
        }
        recount(cx, me, qty)?;
    }
    cx.c.execute("UPDATE lots SET due = ?2, note = ?3, labels = ?4, state = ?5, qty = ?6 WHERE id = ?1", (me, due, note, labels.to_string(), state, qty))?;
    Ok(json!({ "id": me, "v": touch(cx, Tab::Lots, me, false)? }))
}

pub fn delete(cx: &Cx, a: &Value) -> Rpc {
    let me = load(cx, id(a, "id")?)?.id;
    cx.c.execute("DELETE FROM lots WHERE id = ?1", [me])?;
    cx.c.execute("DELETE FROM log WHERE lot = ?1", [me])?;
    Ok(json!({}))
}
