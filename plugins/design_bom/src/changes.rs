//! Changes: which items get which version, the checks, and the approval that fixes everything at once.
use crate::app::{Cx, no};
use crate::effect::{self, Rel, hits};
use crate::history::{self, About, Mark, Tab, log, stale, touch};
use crate::model::{self, Briefs, Filter, Item, day_arg, id, item, lot_name, on, rank, rows};
use crate::{docs, home, out};
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

// ---------- votes ----------
/// How many approvals a change needs.
pub fn need(mode: &str, people: usize) -> usize {
    match mode {
        "majority" => people / 2 + 1,
        "all" => people,
        _ => 1,
    }
}

/// The result of the answers so far. `None`: still open.
pub fn outcome(mode: &str, people: usize, yes: usize, against: usize) -> Option<bool> {
    let need = need(mode, people);
    if yes >= need {
        return Some(true);
    }
    let lost = if mode == "first" { against > 0 } else { against > people.saturating_sub(need) };
    lost.then_some(false)
}

// ---------- a change as it is written ----------
#[derive(Clone, Default)]
struct Eff {
    by_date: bool,
    start: Option<String>,
    end: Option<String>,
    by_lot: bool,
    /// With `by_lot` and no number: from the lot that is the next one at the moment of the approval.
    lot: Option<i64>,
    over: bool,
}

impl Eff {
    fn json(&self) -> Value {
        json!({ "by_date": self.by_date, "start": self.start, "end": self.end, "by_lot": self.by_lot, "lot": self.lot, "override": self.over })
    }

    fn next_lot(&self) -> bool {
        self.by_lot && self.lot.is_none()
    }

    fn given(&self) -> bool {
        self.by_date || self.by_lot
    }

    fn read(cx: &Cx, a: &Value) -> Out<Self> {
        let mut e = Eff { by_date: on(a, "by_date"), by_lot: on(a, "by_lot"), over: on(a, "override"), ..Eff::default() };
        if e.by_date {
            let (start, end) = effect::first_days(&cx.today);
            e.start = if a.get("start").is_some() { day_arg(a, "start")? } else { Some(start) };
            e.end = if a.get("end").is_some() { day_arg(a, "end")? } else { Some(end) };
        }
        if e.by_lot {
            e.lot = a["lot"].as_i64();
        }
        Ok(e)
    }
}

#[derive(Clone)]
struct Pick {
    item: i64,
    status: String,
    /// The version the person typed, when it is not the one that follows by itself.
    rev: Option<String>,
    auto: bool,
}

struct Draft {
    id: Option<i64>,
    kind: String,
    name: String,
    descr: String,
    mode: String,
    eff: Eff,
    picks: Vec<Pick>,
}

struct Head {
    draft: Draft,
    number: String,
    state: String,
    result: String,
    checks: Value,
    checked: bool,
    sample: bool,
    updated: i64,
    v: i64,
}

fn head(cx: &Cx, id: i64) -> Out<Head> {
    let row = db::one(cx.c, "SELECT * FROM changes WHERE id = ?1", [id], |r| {
        let eff = Eff {
            by_date: r.get("by_date")?,
            start: r.get("starts")?,
            end: r.get("ends")?,
            by_lot: r.get("by_lot")?,
            lot: r.get("lot")?,
            over: r.get("override")?,
        };
        let draft = Draft { id: Some(id), kind: r.get("kind")?, name: r.get("name")?, descr: r.get("descr")?, mode: r.get("mode")?, eff, picks: vec![] };
        let checks: Option<String> = r.get("checks")?;
        Ok(Head {
            draft,
            number: r.get("number")?,
            state: r.get("state")?,
            result: r.get("result")?,
            checks: checks.map_or(Value::Null, |t| model::parsed(&t)),
            checked: r.get("checked")?,
            sample: r.get("sample")?,
            updated: r.get("updated")?,
            v: r.get("v")?,
        })
    })?;
    let mut head = row.ok_or(user("error.gone"))?;
    let sql = "SELECT item, next_status, CASE own_rev WHEN 1 THEN next_rev END, auto FROM change_lines WHERE change = ?1 ORDER BY pos";
    head.draft.picks = db::all(cx.c, sql, [id], |r| Ok(Pick { item: r.get(0)?, status: r.get(1)?, rev: r.get(2)?, auto: r.get(3)? }))?;
    Ok(head)
}

/// Puts the arguments of `changes.save` over a draft. What was not given stays.
fn overlay(cx: &Cx, d: &mut Draft, a: &Value) -> Out<()> {
    if let Some(name) = a["name"].as_str() {
        d.name = name.trim().chars().take(120).collect();
    }
    if let Some(descr) = a["descr"].as_str() {
        d.descr = descr.trim().to_string();
    }
    if let Some(mode) = a["mode"].as_str().filter(|m| ["first", "majority", "all"].contains(m)) {
        d.mode = mode.into();
    }
    if let Some(kind) = a["kind"].as_str().filter(|k| ["eco", "mco", "dco"].contains(k)) {
        d.kind = kind.into();
    }
    if a["eff"].is_object() {
        d.eff = Eff::read(cx, &a["eff"])?;
    }
    if let Some(list) = a["lines"].as_array() {
        d.picks = vec![];
        for l in list {
            let me = id(l, "item")?;
            if !d.picks.iter().any(|p| p.item == me) {
                let i = item(cx, me)?;
                let status = Some(s(l, "next_status")).filter(|t| !t.is_empty()).unwrap_or(i.status);
                let rev = l["next_rev"].as_str().map(model::rev_typed);
                d.picks.push(Pick { item: me, status, rev, auto: on(l, "auto") });
            }
        }
    }
    Ok(())
}

// ---------- lines ----------
#[derive(Clone)]
struct Line {
    item: Item,
    auto: bool,
    of: Vec<i64>,
    next_rev: String,
    next_status: String,
    /// The status goes up, so the version may be typed.
    open: bool,
    own: bool,
    /// A drawing that came along and has what the person set on it.
    touched: bool,
}

fn line(kind: &str, i: Item, p: &Pick, of: Vec<i64>) -> Line {
    // A status never goes down, and a document change keeps status and version.
    let status = if kind == "dco" || rank(&p.status) < rank(&i.status) { i.status.clone() } else { p.status.clone() };
    let open = rank(&status) > rank(&i.status);
    let follows = if kind == "dco" { i.rev.clone() } else { model::rev_next(i.rel.is_some(), &i.status, &i.rev, &status).unwrap_or_default() };
    let own = p.rev.clone().filter(|r| open && *r != follows);
    Line { auto: p.auto, of, next_rev: own.clone().unwrap_or(follows), next_status: status, open, own: own.is_some(), touched: false, item: i }
}

/// Drawings that come along with an item: linked without a fixed version, and not already as they were released.
fn along(cx: &Cx, item: i64) -> Out<Vec<i64>> {
    let sql = "SELECT d.id FROM links l JOIN items d ON d.id = l.doc WHERE l.item = ?1 AND l.pin IS NULL AND d.status <> 'old' AND (d.rel IS NULL OR d.changed = 1) ORDER BY l.pos, l.id";
    model::ids(cx, sql, &[item.into()])
}

fn draft_lines(cx: &Cx, d: &Draft) -> Out<Vec<Line>> {
    let direct: HashSet<i64> = d.picks.iter().filter(|p| !p.auto).map(|p| p.item).collect();
    let touched: HashMap<i64, &Pick> = d.picks.iter().filter(|p| p.auto).map(|p| (p.item, p)).collect();
    let mut out: Vec<Line> = vec![];
    for p in d.picks.iter().filter(|p| !p.auto) {
        let parent = line(&d.kind, item(cx, p.item)?, p, vec![]);
        let (me, status, is_doc) = (p.item, parent.next_status.clone(), parent.item.kind() == "doc");
        out.push(parent);
        if is_doc {
            continue;
        }
        for doc in along(cx, me)?.into_iter().filter(|doc| !direct.contains(doc)) {
            if let Some(there) = out.iter_mut().find(|l| l.item.id == doc) {
                there.of.push(me);
                continue;
            }
            let i = item(cx, doc)?;
            let follows = Pick { item: doc, status: if i.status == "design" { status.clone() } else { i.status.clone() }, rev: None, auto: true };
            let set = touched.get(&doc).copied();
            out.push(Line { touched: set.is_some(), ..line(&d.kind, i, set.unwrap_or(&follows), vec![me]) });
        }
    }
    Ok(out)
}

/// The lines of a change that is no draft any more, as they were fixed when it was submitted.
fn fixed_lines(cx: &Cx, id: i64) -> Out<Vec<(Line, String, String)>> {
    let sql = "SELECT item, auto, next_status, next_rev, was_rev, was_status FROM change_lines WHERE change = ?1 ORDER BY pos";
    type Row = (i64, bool, String, String, Option<String>, Option<String>);
    let found: Vec<Row> = db::all(cx.c, sql, [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?;
    let sql = "SELECT l.item FROM links l JOIN change_lines x ON x.item = l.item WHERE l.doc = ?1 AND x.change = ?2 AND x.auto = 0 ORDER BY x.pos";
    let one = |(me, auto, next_status, next_rev, was_rev, was_status): Row| {
        let i = item(cx, me)?;
        let of = if auto { model::ids(cx, sql, &[me.into(), id.into()])? } else { vec![] };
        let (rev, status) = (was_rev.unwrap_or(i.rev.clone()), was_status.unwrap_or(i.status.clone()));
        Ok((Line { auto, of, open: false, own: false, touched: false, next_rev, next_status, item: i }, rev, status))
    };
    found.into_iter().map(one).collect()
}

fn line_json(briefs: &Briefs, l: &Line, rev: &str, status: &str, mark: &str) -> Rpc {
    Ok(json!({ "item": briefs.get(l.item.id)?, "auto": l.auto, "for": l.of, "now_rev": rev, "now_status": status, "next_rev": l.next_rev,
        "next_status": l.next_status, "open": l.open, "touched": l.touched, "check": mark }))
}

fn mark_of(checks: &Value, item: i64) -> &'static str {
    let mine = || checks.as_array().into_iter().flatten().filter(move |c| c["item"] == item);
    match () {
        _ if mine().any(|c| c["level"] == "error") => "error",
        _ if mine().next().is_some() => "warn",
        _ => "ok",
    }
}

fn lines_json(cx: &Cx, lines: &[Line], checks: Option<&Value>) -> Out<Vec<Value>> {
    let briefs = Briefs::new(cx);
    lines.iter().map(|l| line_json(&briefs, l, &l.item.rev, &l.item.status, checks.map_or("ask", |c| mark_of(c, l.item.id)))).collect()
}

// ---------- checks ----------
struct Checks<'a> {
    cx: &'a Cx<'a>,
    draft: &'a Draft,
    lines: &'a [Line],
    out: Vec<Value>,
}

impl Checks<'_> {
    fn say(&mut self, item: Option<i64>, level: &str, key: &str, vars: Value) {
        self.out.push(json!({ "item": item, "level": level, "key": format!("check.{key}"), "vars": vars }));
    }

    fn status(&self, code: &str) -> String {
        self.cx.t(&format!("status.{code}"), &[])
    }

    fn whole(&mut self) {
        if self.draft.name.is_empty() {
            self.say(None, "error", "name", json!({}));
        }
        if self.lines.is_empty() {
            self.say(None, "error", "empty", json!({}));
        }
        let e = &self.draft.eff;
        let no_such_lot = e.by_lot && e.lot.is_some_and(|n| n < 1);
        match (e.by_date, e.start.clone(), e.end.clone()) {
            (true, Some(start), Some(end)) => {
                if start > end {
                    self.say(None, "error", "eff_order", json!({}));
                }
                if start < self.cx.today {
                    self.say(None, "warn", "past", json!({}));
                }
            }
            (true, _, _) => self.say(None, "error", "eff_dates", json!({})),
            _ => {}
        }
        if no_such_lot {
            self.say(None, "error", "eff_lot", json!({}));
        }
    }

    /// Status and version of a line.
    fn version(&mut self, l: &Line) -> Out<()> {
        let me = Some(l.item.id);
        if l.item.rel.is_some() && l.item.status == "old" {
            self.say(me, "error", "old", json!({}));
            return Ok(());
        }
        if self.draft.kind == "dco" {
            if l.item.rel.is_none() {
                self.say(me, "error", "dco_new", json!({}));
            }
            return Ok(());
        }
        if l.next_status == "design" {
            self.say(me, "error", "design", json!({}));
        } else if l.next_rev.is_empty() {
            self.say(me, "error", if l.own { "rev_empty" } else { "rev_none" }, json!({}));
        } else if !model::rev_fits(&l.next_status, &l.next_rev) {
            let vars = json!({ "rev": l.next_rev, "status": self.status(&l.next_status) });
            self.say(me, "error", "rev_bad", vars);
        } else if l.next_status != "old" || l.next_rev != l.item.rev {
            let sql = "SELECT count(*) FROM releases WHERE item = ?1 AND rev = ?2";
            if db::count(self.cx.c, sql, (l.item.id, &l.next_rev))? > 0 {
                self.say(me, "error", "rev_used", json!({ "rev": l.next_rev }));
            }
        }
        Ok(())
    }

    fn elsewhere(&mut self, l: &Line) -> Out<()> {
        if let Some((other, number)) = model::open_change(self.cx, l.item.id)?.filter(|x| Some(x.0) != self.draft.id) {
            self.say(Some(l.item.id), "error", "other", json!({ "number": number, "id": other }));
        }
        Ok(())
    }

    fn children(&mut self, l: &Line) -> Out<()> {
        if l.next_status == "old" {
            return Ok(());
        }
        let mut said = HashSet::new();
        for r in history::bom_rows(self.cx, l.item.id)? {
            let child = r["item"].as_i64().unwrap_or(0);
            let here = self.lines.iter().find(|x| x.item.id == child).filter(|_| r["pin"].is_null());
            let status = here.map_or_else(|| s(&r, "status"), |x| x.next_status.clone());
            let vars = json!({ "name": r["name"], "number": r["number"], "status": self.status(&status) });
            let found = [("child_old", status == "old"), ("child_low", rank(&status) < rank(&l.next_status)), ("child_zero", r["qty"] == 0)];
            for (key, _) in found.into_iter().filter(|x| x.1) {
                if said.insert((key, child)) {
                    self.say(Some(l.item.id), "warn", key, vars.clone());
                }
            }
        }
        Ok(())
    }

    fn drawings(&mut self, l: &Line, last: &Value) -> Out<()> {
        let me = Some(l.item.id);
        let sql = "SELECT d.id, d.number, d.name FROM links l JOIN items d ON d.id = l.doc WHERE l.item = ?1 AND (d.changed = 1 OR d.rel IS NULL) AND d.status <> 'old' ORDER BY l.pos";
        let named = |r: &plugin_kit::rusqlite::Row| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?));
        for (doc, number, name) in db::all(self.cx.c, sql, [l.item.id], named)? {
            if !self.lines.iter().any(|x| x.item.id == doc) {
                self.say(me, "warn", "doc_out", json!({ "name": name, "number": number }));
            }
        }
        if self.draft.kind == "dco" {
            if !last.is_null() && !history::same_build(last, &history::snap(self.cx, l.item.id)?) {
                self.say(me, "warn", "dco_file", json!({ "rev": l.item.rev }));
            }
        } else if l.item.changed && l.item.kind() != "doc" {
            for (doc, number, name) in db::all(self.cx.c, "SELECT id, number, name FROM items WHERE draws = ?1 AND rel IS NOT NULL ORDER BY number", [l.item.id], named)? {
                let d = item(self.cx, doc)?;
                let then = history::release_snap(self.cx, d.rel.unwrap_or(0))?;
                if then["file"]["n"].as_i64() == d.file {
                    self.say(me, "warn", "doc_same", json!({ "name": name, "number": number }));
                }
            }
        }
        Ok(())
    }

    fn effect(&mut self, l: &Line) -> Out<()> {
        let e = &self.draft.eff;
        let rels = effect::of(self.cx, l.item.id)?;
        if self.draft.kind == "dco" {
            if e.given() && !e.over && rels.last().is_some_and(|r| r.start.is_some() || r.lot.is_some()) {
                self.say(Some(l.item.id), "warn", "dco_eff", json!({}));
            }
            return Ok(());
        }
        let running = running(self.cx, l.item.id, &planned(self.cx, e, l)?)?;
        if let Some(last) = running.iter().map(|x| x.1).max() {
            let lots: Vec<String> = running.iter().map(|x| lot_name(x.1)).collect();
            self.say(Some(l.item.id), "warn", "lot_run", json!({ "lots": model::words(&lots) }));
            if let Some(c) = self.out.last_mut() {
                c["fix"] = json!({ "lot": last + 1 });
            }
        }
        Ok(())
    }

    fn run(mut self) -> Out<Vec<Value>> {
        self.whole();
        for l in self.lines {
            let last = l.item.rel.map(|rel| history::release_snap(self.cx, rel)).transpose()?.unwrap_or(Value::Null);
            self.version(l)?;
            self.elsewhere(l)?;
            self.children(l)?;
            self.drawings(l, &last)?;
            self.effect(l)?;
        }
        Ok(self.out)
    }
}

fn checks(cx: &Cx, draft: &Draft, lines: &[Line]) -> Out<Value> {
    Ok(json!(Checks { cx, draft, lines, out: vec![] }.run()?))
}

fn failed(checks: &Value) -> bool {
    checks.as_array().into_iter().flatten().any(|c| c["level"] == "error")
}

/// The release a line would become today.
fn planned(cx: &Cx, e: &Eff, l: &Line) -> Out<Rel> {
    let lot = if e.next_lot() { Some(model::next_lot(cx)?) } else { e.lot };
    let (start, end) = if e.start.is_some() && e.end.is_some() { (e.start.clone(), e.end.clone()) } else { (None, None) };
    Ok(Rel { id: 0, rev: l.next_rev.clone(), status: l.next_status.clone(), day: cx.today.clone(), start, end, lot })
}

/// Unfinished lots with an item that a new release of it would make old, now or before they are due.
fn running(cx: &Cx, item: i64, newer: &Rel) -> Out<Vec<(i64, i64)>> {
    let sql = "SELECT id, n, due FROM lots l WHERE state <> 'done' AND (item = ?1 OR EXISTS (SELECT 1 FROM lot_rows r WHERE r.lot = l.id AND r.item = ?1 AND r.qty <> '0')) ORDER BY n";
    let all: Vec<(i64, i64, String)> = db::all(cx.c, sql, [item], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    // Approved today without days, the old version is over from today on.
    Ok(all.into_iter().filter(|(_, n, due)| hits(newer, *n, &cx.today, due).is_some()).map(|(id, n, _)| (id, n)).collect())
}

// ---------- reading ----------
/// Drawings that come along with a draft are not stored, so its lines are counted by working them out.
fn count_lines(cx: &Cx, h: &Head) -> Out<usize> {
    if h.state == "draft" { Ok(draft_lines(cx, &h.draft)?.len()) } else { Ok(h.draft.picks.len()) }
}

pub fn row(cx: &Cx, id: i64) -> Rpc {
    let h = head(cx, id)?;
    let d = &h.draft;
    Ok(json!({ "id": id, "number": h.number, "kind": d.kind, "name": d.name, "state": h.state, "result": h.result, "count": count_lines(cx, &h)?,
        "eff": d.eff.json(), "updated": h.updated, "sample": h.sample }))
}

pub fn list(cx: &Cx, a: &Value) -> Rpc {
    let mut f = Filter::default();
    let q = s(a, "q");
    if !q.is_empty() {
        let holds = "SELECT 1 FROM change_lines l JOIN items i ON i.id = l.item WHERE l.change = c.id AND (i.number LIKE ? ESCAPE '\\' OR i.ext LIKE ? ESCAPE '\\' OR i.name LIKE ? ESCAPE '\\')";
        f.add(&format!("c.number LIKE ? ESCAPE '\\' OR c.name LIKE ? ESCAPE '\\' OR EXISTS ({holds})"), model::like(&q));
    }
    for (column, k) in [("c.state", "state"), ("c.result", "result"), ("c.kind", "kind")] {
        f.is(column, s(a, k));
    }
    let (limit, offset) = model::page(a);
    let total = db::count(cx.c, &format!("SELECT count(*) FROM changes c WHERE {}", f.sql()), f.with())?;
    let sql = format!("SELECT c.id FROM changes c WHERE {} ORDER BY c.updated DESC, c.id DESC LIMIT {limit} OFFSET {offset}", f.sql());
    let ids: Vec<i64> = db::all(cx.c, &sql, f.with(), |r| r.get(0))?;
    Ok(json!({ "total": total, "rows": ids.into_iter().map(|id| row(cx, id)).collect::<Out<Vec<_>>>()? }))
}

struct Vote {
    name: String,
    me: bool,
    decision: Option<String>,
    json: Value,
}

fn votes(cx: &Cx, id: i64) -> Out<Vec<Vote>> {
    let mine = home::my_name(cx)?;
    let sql = "SELECT name, me, decision, memo, at, proxy FROM approvers WHERE change = ?1 ORDER BY me DESC, pos";
    Ok(db::all(cx.c, sql, [id], |r| {
        let (kept, me, decision): (String, bool, Option<String>) = (r.get(0)?, r.get(1)?, r.get(2)?);
        let name = if me { mine.clone() } else { kept };
        let json = json!({ "name": name, "me": me, "decision": decision, "memo": r.get::<_, String>(3)?, "at": r.get::<_, Option<i64>>(4)?, "proxy": r.get::<_, bool>(5)? });
        Ok(Vote { name, me, decision, json })
    })?)
}

/// Unfinished lots with a version older than the one a line was released as, which it made old.
fn left_behind(cx: &Cx, l: &Line) -> Out<Vec<(i64, i64)>> {
    let rels = effect::of(cx, l.item.id)?;
    let Some(made) = rels.iter().position(|r| r.rev == l.next_rev && r.status == l.next_status) else { return Ok(vec![]) };
    let sql = "SELECT id, n, due, rel FROM lots WHERE state <> 'done' AND item = ?1
               UNION SELECT l.id, l.n, l.due, r.rel FROM lots l JOIN lot_rows r ON r.lot = l.id WHERE l.state <> 'done' AND r.item = ?1 AND r.qty <> '0'";
    let all: Vec<(i64, i64, String, i64)> = db::all(cx.c, sql, [l.item.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    let mut out = vec![];
    for (id, n, due, rel) in all {
        let older = effect::place(cx, &rels, rel)?.is_some_and(|i| i < made);
        if older && hits(&rels[made], n, &cx.today, &due).is_some() {
            out.push((id, n));
        }
    }
    Ok(out)
}

/// Lots still running with a version this change replaces or replaced.
fn old_lots(cx: &Cx, h: &Head, lines: &[Line]) -> Out<Vec<Value>> {
    let mut found: Vec<(i64, i64)> = vec![];
    if h.draft.kind != "dco" && h.result != "withdrawn" {
        for l in lines {
            if h.state == "closed" {
                found.extend(left_behind(cx, l)?);
            } else {
                found.extend(running(cx, l.item.id, &planned(cx, &h.draft.eff, l)?)?);
            }
        }
    }
    found.sort_unstable_by_key(|x| x.1);
    found.dedup();
    Ok(found.into_iter().map(|(id, n)| json!({ "id": id, "number": lot_name(n) })).collect())
}

fn log_of(cx: &Cx, id: i64) -> Out<Vec<Value>> {
    let sql = "SELECT at, by, what, memo, name FROM log WHERE change = ?1 ORDER BY id DESC";
    Ok(db::all(cx.c, sql, [id], |r| {
        Ok(json!({ "at": r.get::<_, i64>(0)?, "by": r.get::<_, String>(1)?, "what": r.get::<_, String>(2)?, "memo": r.get::<_, String>(3)?, "name": r.get::<_, String>(4)? }))
    })?)
}

fn whole(cx: &Cx, id: i64) -> Rpc {
    let h = head(cx, id)?;
    let shown = h.checked.then_some(&h.checks);
    let (lines, json_lines) = if h.state == "draft" {
        let lines = draft_lines(cx, &h.draft)?;
        let shown = lines_json(cx, &lines, shown)?;
        (lines, shown)
    } else {
        let briefs = Briefs::new(cx);
        let fixed = fixed_lines(cx, id)?;
        let shown = fixed.iter().map(|(l, rev, status)| line_json(&briefs, l, rev, status, shown.map_or("ask", |c| mark_of(c, l.item.id)))).collect::<Out<Vec<_>>>()?;
        (fixed.into_iter().map(|x| x.0).collect(), shown)
    };
    let votes = votes(cx, id)?;
    let suppliers = db::all(cx.c, "SELECT s.id, s.name, s.mail FROM change_suppliers x JOIN suppliers s ON s.id = x.supplier WHERE x.change = ?1 ORDER BY s.name", [id], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "mail": r.get::<_, String>(2)? }))
    })?;
    let files = db::all(cx.c, "SELECT id, name, size FROM change_files WHERE change = ?1 ORDER BY id", [id], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "size": r.get::<_, i64>(2)? }))
    })?;
    let ready = db::count(cx.c, "SELECT count(*) FROM deliveries d WHERE change = ?1 AND NOT EXISTS (SELECT 1 FROM sends s WHERE s.delivery = d.id)", [id])?;
    let d = &h.draft;
    Ok(json!({ "id": id, "number": h.number, "kind": d.kind, "name": d.name, "state": h.state, "result": h.result, "count": lines.len(), "eff": d.eff.json(),
        "updated": h.updated, "sample": h.sample, "v": h.v, "descr": d.descr, "mode": d.mode, "need": need(&d.mode, votes.len()), "lines": json_lines,
        "approvers": votes.into_iter().map(|v| v.json).collect::<Vec<_>>(), "suppliers": suppliers, "files": files, "log": log_of(cx, id)?,
        "checks": shown, "checked": h.checked, "ready": ready, "lots": old_lots(cx, &h, &lines)? }))
}

pub fn get(cx: &Cx, a: &Value) -> Rpc {
    whole(cx, id(a, "id")?)
}

/// What a change would be with these arguments, without saving.
pub fn plan(cx: &Cx, a: &Value) -> Rpc {
    let mut d = match a["id"].as_i64() {
        Some(id) => head(cx, id)?.draft,
        None => blank(),
    };
    overlay(cx, &mut d, a)?;
    let lines = draft_lines(cx, &d)?;
    let checks = checks(cx, &d, &lines)?;
    Ok(json!({ "lines": lines_json(cx, &lines, Some(&checks))?, "checks": checks, "eff": d.eff.json() }))
}

/// Items one step above or below, with the drawings on that side.
pub fn around(cx: &Cx, a: &Value) -> Rpc {
    let me = item(cx, id(a, "item")?)?;
    let sql = match (s(a, "way").as_str(), me.kind()) {
        ("up", "doc") => "SELECT i.id FROM links l JOIN items i ON i.id = l.item WHERE l.doc = ?1 ORDER BY i.number",
        ("up", _) => "SELECT DISTINCT i.id FROM bom b JOIN items i ON i.id = b.parent WHERE b.child = ?1 ORDER BY i.number",
        _ => "SELECT child FROM bom WHERE parent = ?1 GROUP BY child ORDER BY min(pos)",
    };
    Ok(json!({ "items": Briefs::new(cx).all(&model::ids(cx, sql, &[me.id.into()])?)? }))
}

// ---------- drafts ----------
fn blank() -> Draft {
    Draft { id: None, kind: "eco".into(), name: String::new(), descr: String::new(), mode: "first".into(), eff: Eff::default(), picks: vec![] }
}

fn write_lines(cx: &Cx, change: i64, lines: &[Line]) -> Out<()> {
    cx.c.execute("DELETE FROM change_lines WHERE change = ?1", [change])?;
    for (pos, l) in lines.iter().enumerate() {
        cx.c.prepare_cached("INSERT INTO change_lines (change, item, auto, next_status, next_rev, own_rev, was_rev, was_status, pos) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)")?
            .execute((change, l.item.id, l.auto, &l.next_status, &l.next_rev, l.own, &l.item.rev, &l.item.status, pos as i64))?;
    }
    Ok(())
}

/// Keeps the lines of a draft: the picked ones, and drawings that came along only when the person set something on them.
fn write_draft(cx: &Cx, change: i64, d: &Draft) -> Out<()> {
    let lines = draft_lines(cx, d)?;
    let kept: Vec<Line> = lines.into_iter().filter(|l| !l.auto || l.touched).collect();
    write_lines(cx, change, &kept)?;
    let e = &d.eff;
    cx.c.execute(
        "UPDATE changes SET kind = ?2, name = ?3, descr = ?4, mode = ?5, by_date = ?6, starts = ?7, ends = ?8, by_lot = ?9, lot = ?10,
         override = ?11, checked = 0, checks = NULL WHERE id = ?1",
        plugin_kit::rusqlite::params![change, d.kind, d.name, d.descr, d.mode, e.by_date, e.start, e.end, e.by_lot, e.lot, e.over],
    )?;
    Ok(())
}

/// The screen names the person among the approvers, a tool only the others. The person's own row has no name of its own, so that no
/// name can be in its way.
fn write_approvers(cx: &Cx, change: i64, list: &[Value]) -> Out<()> {
    let mine = home::my_name(cx)?.to_lowercase();
    let there: Vec<String> = db::all(cx.c, "SELECT name FROM approvers WHERE change = ?1 AND me = 0", [change], |r| r.get(0))?;
    cx.c.execute("DELETE FROM approvers WHERE change = ?1 AND me = 0", [change])?;
    cx.c.execute("UPDATE approvers SET name = '' WHERE change = ?1 AND me = 1", [change])?;
    let named = |x: &Value| x.as_str().or(x["name"].as_str()).unwrap_or_default().trim().chars().take(120).collect::<String>();
    let mut me_left = cx.by == "me";
    let mut seen = HashSet::new();
    for (pos, name) in list.iter().map(named).filter(|n| !n.is_empty()).enumerate() {
        let low = name.to_lowercase();
        if low == mine && std::mem::take(&mut me_left) {
            continue;
        }
        if low == mine && !there.iter().any(|t| t.to_lowercase() == low) || !seen.insert(low) {
            return Err(no("approver_used", json!({ "name": name })));
        }
        cx.c.execute("INSERT INTO approvers (change, name, pos) VALUES (?1, ?2, ?3)", (change, name, pos as i64 + 1))?;
    }
    Ok(())
}

fn write_people(cx: &Cx, change: i64, a: &Value) -> Out<()> {
    if let Some(list) = a["approvers"].as_array() {
        write_approvers(cx, change, list)?;
    }
    if let Some(list) = a["suppliers"].as_array() {
        let there = model::ids(cx, "SELECT supplier FROM change_suppliers WHERE change = ?1", &[change.into()])?;
        cx.c.execute("DELETE FROM change_suppliers WHERE change = ?1", [change])?;
        for supplier in list.iter().filter_map(Value::as_i64) {
            if there.contains(&supplier) { out::supplier(cx, supplier)? } else { out::active_supplier(cx, supplier)? };
            cx.c.execute("INSERT OR IGNORE INTO change_suppliers (change, supplier) VALUES (?1, ?2)", (change, supplier))?;
        }
    }
    for file in rows(a, "drop_files").iter().filter_map(Value::as_i64) {
        cx.c.execute("DELETE FROM change_files WHERE id = ?1 AND change = ?2", (file, change))?;
    }
    for up in rows(a, "add_files") {
        let (name, bytes) = docs::upload_bytes(&cx.env, up)?;
        let sha = docs::store(&cx.env, &bytes)?;
        cx.c.execute("INSERT INTO change_files (change, name, size, sha) VALUES (?1, ?2, ?3, ?4)", (change, name, bytes.len() as i64, sha))?;
    }
    Ok(())
}

fn say(cx: &Cx, change: i64, what: &str, name: &str, memo: &str) -> Out<()> {
    let number: String = db::one(cx.c, "SELECT number FROM changes WHERE id = ?1", [change], |r| r.get(0))?.unwrap_or_default();
    log(cx, what, About { change: Some(change), name, number: &number, memo, ..About::default() })
}

fn create(cx: &Cx, d: &Draft) -> Out<i64> {
    let number = model::change_number(cx, &d.kind)?;
    cx.c.execute(
        "INSERT INTO changes (number, kind, sample, by, created, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        (number, &d.kind, cx.sample, cx.by, cx.at),
    )?;
    let change = cx.c.last_insert_rowid();
    cx.c.execute("INSERT INTO approvers (change, name, me) VALUES (?1, '', 1)", [change])?;
    Ok(change)
}

/// The change to work on, once it is what the screen showed. `Err` holds the answer when it is not.
fn opened(cx: &Cx, a: &Value) -> Out<Result<Head, Value>> {
    let me = id(a, "id")?;
    if let Some(conflict) = stale(cx, Tab::Changes, me, a)? {
        return Ok(Err(conflict));
    }
    head(cx, me).map(Ok)
}

fn drafted(h: Head) -> Out<Head> {
    if h.state == "draft" { Ok(h) } else { Err(user("error.not_draft")) }
}

pub fn save(cx: &Cx, a: &Value) -> Rpc {
    let old = match a["id"].as_i64() {
        Some(_) => match opened(cx, a)? {
            Ok(h) => Some(drafted(h)?),
            Err(conflict) => return Ok(conflict),
        },
        None => None,
    };
    let is_new = old.is_none();
    let kind = old.as_ref().map(|h| h.draft.kind.clone());
    let mut d = old.map_or_else(blank, |h| h.draft);
    overlay(cx, &mut d, a)?;
    let me = match d.id {
        Some(me) => me,
        None => create(cx, &d)?,
    };
    if kind.is_some_and(|k| k != d.kind) {
        cx.c.execute("UPDATE changes SET number = ?2 WHERE id = ?1", (me, model::change_number(cx, &d.kind)?))?;
    }
    write_draft(cx, me, &d)?;
    write_people(cx, me, a)?;
    touch(cx, Tab::Changes, me, is_new)?;
    say(cx, me, if is_new { "change_new" } else { "change_edit" }, &d.name, "")?;
    whole(cx, me)
}

pub fn check(cx: &Cx, a: &Value) -> Rpc {
    let me = id(a, "id")?;
    let h = head(cx, me)?;
    if h.state != "draft" {
        let now = whole(cx, me)?;
        return Ok(json!({ "checks": now["checks"], "lines": now["lines"] }));
    }
    let lines = draft_lines(cx, &h.draft)?;
    let found = checks(cx, &h.draft, &lines)?;
    cx.c.execute("UPDATE changes SET checks = ?2, checked = 1 WHERE id = ?1", (me, found.to_string()))?;
    Ok(json!({ "lines": lines_json(cx, &lines, Some(&found))?, "checks": found }))
}

pub fn submit(cx: &Cx, a: &Value) -> Rpc {
    let h = match opened(cx, a)? {
        Ok(h) => drafted(h)?,
        Err(conflict) => return Ok(conflict),
    };
    let me = id(a, "id")?;
    let lines = draft_lines(cx, &h.draft)?;
    let found = checks(cx, &h.draft, &lines)?;
    if failed(&found) {
        return Ok(json!({ "checks": found }));
    }
    write_lines(cx, me, &lines)?;
    clear_votes(cx, me)?;
    cx.c.execute("UPDATE changes SET state = 'open', result = 'none', checks = ?2, checked = 1 WHERE id = ?1", (me, found.to_string()))?;
    touch(cx, Tab::Changes, me, false)?;
    say(cx, me, "change_open", &h.draft.name, "")?;
    whole(cx, me)
}

fn clear_votes(cx: &Cx, change: i64) -> Out<()> {
    cx.c.execute("UPDATE approvers SET decision = NULL, memo = '', at = NULL, proxy = 0 WHERE change = ?1", [change])?;
    Ok(())
}

/// The lines without the drawings that would come along just as they are.
fn set_by_hand(cx: &Cx, d: &mut Draft) -> Out<Vec<Pick>> {
    let (auto, direct): (Vec<Pick>, Vec<Pick>) = std::mem::take(&mut d.picks).into_iter().partition(|p| p.auto);
    d.picks = direct.clone();
    let by_itself: HashMap<i64, String> = draft_lines(cx, d)?.into_iter().filter(|l| l.auto).map(|l| (l.item.id, l.next_status)).collect();
    let own = auto.into_iter().filter(|p| p.rev.is_some() || by_itself.get(&p.item) != Some(&p.status));
    Ok(direct.into_iter().chain(own).collect())
}

/// Back to a draft. Answers are cleared and stay in the log.
pub fn reopen(cx: &Cx, a: &Value) -> Rpc {
    let h = match opened(cx, a)? {
        Ok(h) => h,
        Err(conflict) => return Ok(conflict),
    };
    if h.state != "open" {
        return Err(user("error.not_open"));
    }
    let me = id(a, "id")?;
    clear_votes(cx, me)?;
    cx.c.execute("UPDATE changes SET state = 'draft', result = 'none', checked = 0, checks = NULL WHERE id = ?1", [me])?;
    let mut d = h.draft;
    d.picks = set_by_hand(cx, &mut d)?;
    write_draft(cx, me, &d)?;
    touch(cx, Tab::Changes, me, false)?;
    say(cx, me, "change_back", &d.name, "")?;
    whole(cx, me)
}

pub fn withdraw(cx: &Cx, a: &Value) -> Rpc {
    let h = match opened(cx, a)? {
        Ok(h) => h,
        Err(conflict) => return Ok(conflict),
    };
    if h.state != "open" {
        return Err(user("error.not_open"));
    }
    let me = id(a, "id")?;
    cx.c.execute("UPDATE changes SET state = 'closed', result = 'withdrawn', closed = ?2 WHERE id = ?1", (me, cx.at))?;
    touch(cx, Tab::Changes, me, false)?;
    say(cx, me, "change_withdrawn", &h.draft.name, "")?;
    whole(cx, me)
}

pub fn delete(cx: &Cx, a: &Value) -> Rpc {
    let h = match opened(cx, a)? {
        Ok(h) => drafted(h)?,
        Err(conflict) => return Ok(conflict),
    };
    cx.c.execute("DELETE FROM changes WHERE id = ?1", [h.draft.id])?;
    Ok(json!({}))
}

pub fn take_file(cx: &Cx, a: &Value) -> Rpc {
    let found = db::one(cx.c, "SELECT name, sha FROM change_files WHERE id = ?1", [id(a, "file")?], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let (name, sha) = found.ok_or(user("error.gone"))?;
    Ok(json!({ "files": [docs::hand_out(&cx.env, &name, &docs::stored(&cx.env, &sha)?)?] }))
}

// ---------- the answer ----------
pub fn decide(cx: &Cx, a: &Value) -> Rpc {
    let h = match opened(cx, a)? {
        Ok(h) => h,
        Err(conflict) => return Ok(conflict),
    };
    if h.state != "open" || h.result != "none" {
        return Err(user("error.not_open"));
    }
    let me = id(a, "id")?;
    let yes = match s(a, "decision").as_str() {
        "yes" => true,
        "no" => false,
        _ => return Err(user("error.decision")),
    };
    let all = votes(cx, me)?;
    let name = s(a, "name");
    // The person's own name may have become the same as another one's, who is meant then.
    let called = |v: &&Vote| v.name.to_lowercase() == name.to_lowercase();
    let who = if name.is_empty() { all.iter().find(|v| v.me) } else { all.iter().rfind(called) };
    let who = who.ok_or_else(|| no("approver_none", json!({ "name": name })))?;
    if who.decision.is_some() {
        return Err(no("approver_done", json!({ "name": who.name })));
    }
    let said = |x: &str| all.iter().filter(|v| v.decision.as_deref() == Some(x)).count();
    let result = outcome(&h.draft.mode, all.len(), said("yes") + usize::from(yes), said("no") + usize::from(!yes));
    let lines: Vec<Line> = fixed_lines(cx, me)?.into_iter().map(|x| x.0).collect();
    if result == Some(true) {
        let found = checks(cx, &h.draft, &lines)?;
        if failed(&found) {
            return Ok(json!({ "checks": found }));
        }
    }
    vote(cx, me, who, yes, a)?;
    let made = match result {
        Some(true) => approve(cx, &h, &lines)?,
        Some(false) => {
            cx.c.execute("UPDATE changes SET result = 'rejected' WHERE id = ?1", [me])?;
            say(cx, me, "change_no", &h.draft.name, "")?;
            0
        }
        None => 0,
    };
    touch(cx, Tab::Changes, me, false)?;
    let mut answer = whole(cx, me)?;
    answer["made"] = json!(made);
    Ok(answer)
}

fn vote(cx: &Cx, change: i64, who: &Vote, yes: bool, a: &Value) -> Out<()> {
    let day = model::past_day(cx, a)?;
    let at = if day == cx.today { cx.at } else { model::noon(&day) };
    let memo: String = s(a, "memo").chars().take(500).collect();
    let decision = if yes { "yes" } else { "no" };
    cx.c.execute(
        "UPDATE approvers SET decision = ?3, memo = ?4, at = ?5, proxy = ?6 WHERE change = ?1 AND (?7 AND me = 1 OR NOT ?7 AND name = ?2)",
        (change, &who.name, decision, &memo, at, !who.me, who.me),
    )?;
    say(cx, change, if yes { "vote_yes" } else { "vote_no" }, &who.name, &memo)
}

/// Fixes every line at once and prepares what the suppliers get. Runs in the transaction of the answer.
fn approve(cx: &Cx, h: &Head, lines: &[Line]) -> Out<usize> {
    let me = h.draft.id.unwrap_or(0);
    let mut eff = h.draft.eff.clone();
    if eff.next_lot() {
        eff.lot = Some(model::next_lot(cx)?);
        cx.c.execute("UPDATE changes SET lot = ?2 WHERE id = ?1", (me, eff.lot))?;
    }
    let before = lines.iter().map(|l| history::snap(cx, l.item.id)).collect::<Out<Vec<_>>>()?;
    let rels = lines.iter().map(|l| release(cx, me, &h.draft.kind, &eff, l)).collect::<Out<Vec<_>>>()?;
    for l in lines.iter().filter(|l| l.item.kind() == "doc") {
        redrawn(cx, l, lines)?;
    }
    // Every line has its new release by now, so each snapshot names the new release of the others.
    for ((l, rel), was) in lines.iter().zip(&rels).zip(&before) {
        cx.c.execute("UPDATE releases SET snap = ?2 WHERE id = ?1", (rel, history::snap(cx, l.item.id)?.to_string()))?;
        history::mark(cx, l.item.id, Some(was), Mark { kind: "release", change: Some(me), rel: Some(*rel), memo: &h.draft.name, log: None, ..Mark::default() })?;
    }
    cx.c.execute("UPDATE changes SET state = 'closed', result = 'approved', closed = ?2 WHERE id = ?1", (me, cx.at))?;
    say(cx, me, "change_yes", &h.draft.name, "")?;
    out::prepare(cx, me, &sent_along(lines, &rels), h.sample)
}

/// What suppliers get: the items, and drawings that were picked themselves. Those that came along are in the bundle of their item.
fn sent_along(lines: &[Line], rels: &[i64]) -> Vec<(i64, i64)> {
    lines.iter().zip(rels).filter(|(l, _)| !l.auto).map(|(l, rel)| (l.item.id, *rel)).collect()
}

/// One new release. A document change replaces the one before under the same version, and keeps when it is used.
fn release(cx: &Cx, change: i64, kind: &str, eff: &Eff, l: &Line) -> Out<i64> {
    let mut day = cx.today.clone();
    let (mut start, mut end, mut lot) = (eff.start.clone(), eff.end.clone(), eff.lot);
    if let Some(last) = l.item.rel.filter(|_| kind == "dco") {
        let was = effect::of(cx, l.item.id)?.into_iter().find(|r| r.id == last).ok_or(user("error.no_release"))?;
        if !eff.given() || !eff.over && (was.start.is_some() || was.lot.is_some()) {
            (start, end, lot) = (was.start, was.end, was.lot);
        }
        day = was.day;
        cx.c.execute("UPDATE releases SET replaced = 1 WHERE id = ?1", [last])?;
    }
    cx.c.execute(
        "INSERT INTO releases (item, rev, status, change, at, day, snap, starts, ends, lot) VALUES (?1, ?2, ?3, ?4, ?5, ?6, '', ?7, ?8, ?9)",
        (l.item.id, &l.next_rev, &l.next_status, change, cx.at, day, start, end, lot),
    )?;
    let rel = cx.c.last_insert_rowid();
    cx.c.execute("UPDATE items SET rel = ?2, rev = ?3, status = ?4 WHERE id = ?1", (l.item.id, rel, &l.next_rev, &l.next_status))?;
    Ok(rel)
}

/// A drawing fixed together with the item it is of shows the new version, when its file came after the item's version before.
fn redrawn(cx: &Cx, l: &Line, lines: &[Line]) -> Out<()> {
    let Some(of) = lines.iter().find(|x| Some(x.item.id) == l.item.draws) else { return Ok(()) };
    let sql = "SELECT count(*) FROM files f WHERE f.doc = ?1 AND f.n = ?2 AND f.at > coalesce((SELECT at FROM releases WHERE id = ?3), -1)";
    if db::count(cx.c, sql, (l.item.id, l.item.file, of.item.rel))? > 0 { docs::drawn_now(cx, l.item.id) } else { Ok(()) }
}
