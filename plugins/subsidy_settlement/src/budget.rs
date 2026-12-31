//! The approved budget: its lines, the changes to them, and what a line may spend on a given day.
use crate::calc::{self, FUNDS, Funds, Move, Needs};
use crate::project::{self, Project, funds_of, funds_text, parse, read_funds};
use crate::rpc::{Out, bad, day, pick, text, user};
use crate::text::Say;
use crate::{checks, db, util};
use rusqlite::{Connection, params};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

pub const CHANGE_STATES: [&str; 4] = ["draft", "requested", "approved", "applied"];
/// Categories that only pass money on to another organisation.
const PASSED_ON: [&str; 3] = ["320", "330", "350"];
const STD: [&str; 15] = ["110", "210", "220", "240", "250", "260", "310", "320", "330", "340", "350", "410", "420", "430", "440"];

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub id: i64,
    pub rev: i64,
    pub code: String,
    pub category: String,
    pub item: String,
    pub basis: String,
    pub next_month: bool,
    pub base: Funds,
    pub position: i64,
}

impl Line {
    /// What the document rules call the line.
    pub fn key(&self) -> String {
        if self.code.is_empty() { format!("{}/{}", self.category, self.item) } else { self.code.clone() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub id: i64,
    pub rev: i64,
    pub reason: String,
    pub state: String,
    pub date: String,
    pub rows: Vec<(i64, Funds)>,
}

impl Change {
    /// Part of the budget from its day on.
    pub fn counts(&self) -> bool {
        matches!(self.state.as_str(), "approved" | "applied")
    }

    fn of(&self, line: i64) -> Option<&Funds> {
        self.rows.iter().find(|(id, _)| *id == line).map(|(_, d)| d)
    }
}

/// A project and its budget: what is needed to divide an amount over the funds.
pub struct Budget {
    pub project: Project,
    /// In the order of the tables: by code, lines of one category together.
    pub lines: Vec<Line>,
    /// The oldest first.
    pub changes: Vec<Change>,
    at: HashMap<i64, usize>,
    /// By line: what it holds from each day on. The first is what was approved at the start.
    steps: Vec<Vec<(String, Funds)>>,
}

impl Budget {
    pub fn load(c: &Connection, project: Project) -> Out<Self> {
        let lines = db::all(
            c,
            "SELECT id, rev, code, category, item, basis, next_month, base, position FROM budget_lines WHERE project_id = ?1 ORDER BY position, id",
            [project.id],
            |r| {
                Ok(Line { id: r.get(0)?, rev: r.get(1)?, code: r.get(2)?, category: r.get(3)?, item: r.get(4)?, basis: r.get(5)?, next_month: r.get(6)?, base: funds_of(&parse(&r.get::<_, String>(7)?)), position: r.get(8)? })
            },
        )?;
        let mut changes: Vec<Change> = db::all(c, "SELECT id, rev, reason, state, date FROM changes WHERE project_id = ?1 ORDER BY date, id", [project.id], |r| {
            Ok(Change { id: r.get(0)?, rev: r.get(1)?, reason: r.get(2)?, state: r.get(3)?, date: r.get(4)?, rows: vec![] })
        })?;
        let rows = db::all(c, "SELECT r.change_id, r.line_id, r.delta FROM change_rows r JOIN changes h ON h.id = r.change_id WHERE h.project_id = ?1", [project.id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, funds_of(&parse(&r.get::<_, String>(2)?))))
        })?;
        for (change, line, delta) in rows {
            if let Some(h) = changes.iter_mut().find(|h| h.id == change) {
                h.rows.push((line, delta));
            }
        }
        Ok(Self::of(project, lines, changes))
    }

    pub fn of(project: Project, mut lines: Vec<Line>, changes: Vec<Change>) -> Self {
        let mut first: HashMap<String, (String, i64)> = HashMap::new();
        for l in &lines {
            let code = if l.code.is_empty() { "~".to_string() } else { l.code.clone() };
            let e = first.entry(l.category.clone()).or_insert((code.clone(), l.position));
            e.0 = e.0.clone().min(code);
        }
        lines.sort_by_cached_key(|l| (first[&l.category].clone(), l.category.clone(), l.code.is_empty(), l.code.clone(), l.position, l.id));
        let at = lines.iter().enumerate().map(|(i, l)| (l.id, i)).collect();
        let steps = lines
            .iter()
            .map(|l| {
                let mut all = vec![(String::new(), l.base)];
                for h in changes.iter().filter(|h| h.counts()) {
                    if let Some(d) = h.of(l.id) {
                        let next = calc::plus(&all[all.len() - 1].1, d);
                        all.push((h.date.clone(), next));
                    }
                }
                all
            })
            .collect();
        Budget { project, lines, changes, at, steps }
    }

    pub fn line(&self, id: i64) -> Option<&Line> {
        self.at.get(&id).map(|i| &self.lines[*i])
    }

    /// Where the line stands in the tables; lines not in the budget come last.
    pub fn place(&self, id: Option<i64>) -> usize {
        id.and_then(|id| self.at.get(&id)).copied().unwrap_or(usize::MAX)
    }

    /// With every approved change.
    pub fn now(&self, line: i64) -> Funds {
        self.at.get(&line).and_then(|i| self.steps[*i].last()).map_or_else(Funds::default, |(_, f)| *f)
    }

    /// As it was on `date`; without a date, as it is now.
    pub fn on(&self, line: i64, date: &str) -> Funds {
        if date.is_empty() {
            return self.now(line);
        }
        self.at.get(&line).and_then(|i| self.steps[*i].iter().rev().find(|(from, _)| from.as_str() <= date)).map_or_else(Funds::default, |(_, f)| *f)
    }

    /// Some approved budget has this line.
    pub fn known(&self, line: i64) -> bool {
        self.at.get(&line).is_some_and(|i| self.steps[*i].iter().any(|(_, f)| calc::sum(f) > 0))
    }

    /// The first day on which some line would hold less than nothing.
    fn below_zero(&self) -> bool {
        self.steps.iter().any(|steps| steps.iter().enumerate().any(|(i, (from, f))| steps.get(i + 1).is_none_or(|next| next.0 != *from) && f.iter().any(|n| *n < 0)))
    }

    /// The line just before `h` took effect. A change that has not is laid over everything approved.
    fn before(&self, h: &Change, line: i64) -> Funds {
        let base = self.line(line).map(|l| l.base).unwrap_or_default();
        let earlier = |x: &&Change| x.counts() && x.id != h.id && (!h.counts() || (&x.date, x.id) < (&h.date, h.id));
        self.changes.iter().filter(earlier).filter_map(|x| x.of(line)).fold(base, |f, d| calc::plus(&f, d))
    }

    pub fn needs(&self, h: &Change, percent: i64) -> Option<Needs> {
        let moves: Vec<Move> = self
            .lines
            .iter()
            .map(|l| Move { category: &l.category, item: &l.item, before: calc::sum(&self.before(h, l.id)), delta: h.of(l.id).map_or(0, calc::sum) })
            .collect();
        calc::needs(&moves, percent)
    }

    pub fn change_json(&self, h: &Change, percent: i64) -> Value {
        let mut rows: Vec<&(i64, Funds)> = h.rows.iter().collect();
        rows.sort_by_key(|(id, _)| self.place(Some(*id)));
        let rows: Vec<Value> = rows
            .iter()
            .filter_map(|(id, delta)| {
                let (l, before) = (self.line(*id)?, self.before(h, *id));
                let all = |f: &Funds| self.project.funds_json(f);
                Some(json!({ "line_id": id, "category": l.category, "item": l.item, "before": all(&before), "delta": all(delta), "after": all(&calc::plus(&before, delta)) }))
            })
            .collect();
        let (needs, vars) = match self.needs(h, percent) {
            None => (Value::Null, json!({})),
            Some(Needs::NewItem(item)) => (json!("new_item"), json!({ "item": item })),
            Some(Needs::Category(category)) => (json!("category"), json!({ "category": category })),
            Some(Needs::Percent { category, moved, limit }) => (json!("percent"), json!({ "category": category, "moved": moved, "limit": limit, "percent": percent })),
        };
        json!({ "id": h.id, "rev": h.rev, "reason": h.reason, "state": h.state, "date": h.date, "rows": rows, "moved": moved(h), "needs": needs, "needs_vars": vars })
    }

    pub fn line_json(&self, l: &Line, used: &HashSet<i64>) -> Value {
        let all = |f: &Funds| self.project.funds_json(f);
        json!({ "id": l.id, "rev": l.rev, "key": l.key(), "code": l.code, "category": l.category, "item": l.item, "basis": l.basis, "next_month": l.next_month,
            "base": all(&l.base), "now": all(&self.now(l.id)), "used": used.contains(&l.id) })
    }
}

/// What a change moves: the sum of what lines gain, or of what they lose when none gains.
pub fn moved(h: &Change) -> i64 {
    let part = |sign: i64| h.rows.iter().map(|(_, d)| (calc::sum(d) * sign).max(0)).sum::<i64>();
    if part(1) > 0 { part(1) } else { part(-1) }
}

pub fn load(c: &Connection, args: &Value) -> Out<Budget> {
    Budget::load(c, project::asked(c, args)?)
}

pub fn used(c: &Connection, project: i64) -> Out<HashSet<i64>> {
    let sql = "SELECT DISTINCT l.line_id FROM expense_lines l JOIN budget_lines b ON b.id = l.line_id WHERE b.project_id = ?1
               UNION SELECT r.line_id FROM change_rows r JOIN budget_lines b ON b.id = r.line_id WHERE b.project_id = ?1";
    Ok(db::all(c, sql, [project], |r| r.get(0))?.into_iter().collect())
}

// ---------- the usual categories and items ----------
pub struct Std {
    pub code: String,
    pub name: String,
    pub items: Vec<(String, String)>,
}

pub fn standard(say: Say) -> Vec<Std> {
    STD.iter()
        .map(|code| {
            let key = format!("std.i{code}");
            let names = if say.t(&key) == key { vec![] } else { say.list(&key) };
            Std { code: code.to_string(), name: say.t(&format!("std.c{code}")), items: names.into_iter().enumerate().map(|(i, n)| (format!("{code}-{:02}", i + 1), n)).collect() }
        })
        .collect()
}

pub fn std_json(say: Say) -> Value {
    let items: Vec<Value> = standard(say)
        .iter()
        .map(|s| {
            let items: Vec<Value> = s.items.iter().map(|(code, name)| json!({ "code": code, "name": name })).collect();
            json!({ "code": s.code, "name": s.name, "blocked": PASSED_ON.contains(&s.code.as_str()), "items": items })
        })
        .collect();
    json!({ "items": items })
}

/// Billed in the month after: pay, utilities and rent.
fn billed_late(code: &str) -> bool {
    code.starts_with("110") || code == "210-02" || code == "210-07"
}

/// The code of a category and item written as in the usual list.
pub fn known_code(std: &[Std], category: &str, item: &str) -> String {
    let found = std.iter().find(|s| s.name == category);
    found.and_then(|s| if s.items.is_empty() { (item == s.name).then(|| s.code.clone()) } else { s.items.iter().find(|(_, n)| n == item).map(|(c, _)| c.clone()) }).unwrap_or_default()
}

// ---------- lines ----------
/// `{ids}`, or `{conflict}` or `{gone}` when a line is not what the screen showed.
pub fn save_lines(c: &Connection, b: &Budget, args: &Value, say: Say) -> Out<Value> {
    let rows = args["lines"].as_array().cloned().unwrap_or_default();
    if rows.is_empty() {
        return Err(bad("required", "lines"));
    }
    let std = standard(say);
    let mut lines = b.lines.clone();
    let mut touched = vec![];
    for (n, v) in rows.iter().enumerate() {
        let at = |k: &str| format!("lines.{n}.{k}");
        let i = match v["id"].as_i64() {
            Some(id) => match lines.iter().position(|l| l.id == id) {
                Some(i) if v["rev"].as_i64().is_some_and(|rev| rev != lines[i].rev) => return Ok(json!({ "conflict": { "now": b.line_json(&lines[i], &used(c, b.project.id)?) } })),
                Some(i) => i,
                None => return Ok(json!({ "gone": true })),
            },
            None => {
                let position = lines.iter().map(|l| l.position + 1).max().unwrap_or(0);
                lines.push(Line { id: 0, rev: 0, code: String::new(), category: String::new(), item: String::new(), basis: String::new(), next_month: false, base: Funds::default(), position });
                lines.len() - 1
            }
        };
        let old = lines[i].clone();
        let l = &mut lines[i];
        for (k, to, most) in [("code", &mut l.code, 20), ("category", &mut l.category, 100), ("item", &mut l.item, 100), ("basis", &mut l.basis, 200)] {
            if !v[k].is_null() {
                *to = text(&v[k], most, &at(k))?;
            }
            if to.is_empty() && (k == "category" || k == "item") {
                return Err(bad("required", &at(k)));
            }
        }
        if l.code.is_empty() || ((old.category != l.category || old.item != l.item) && old.id > 0 && old.code == l.code) {
            l.code = known_code(&std, &l.category, &l.item);
        }
        if PASSED_ON.iter().any(|p| l.code.starts_with(p)) || std.iter().any(|s| s.name == l.category && PASSED_ON.contains(&s.code.as_str())) {
            return Err(bad("choice", &at("category")));
        }
        l.next_month = v["next_month"].as_bool().unwrap_or(if old.id > 0 { old.next_month } else { billed_late(&l.code) });
        if !v["base"].is_null() {
            l.base = read_funds(&v["base"], &at("base"))?;
        }
        let same = (l.category.clone(), l.item.clone());
        if lines.iter().enumerate().any(|(j, x)| j != i && (&x.category, &x.item) == (&same.0, &same.1)) {
            return Err(user(format!("error.line_twice@{}", at("item"))));
        }
        touched.push((i, old));
    }
    if Budget::of(b.project.clone(), lines.clone(), b.changes.clone()).below_zero() {
        return Err(user("error.negative@lines.0.base"));
    }
    let mut ids = vec![];
    for (i, old) in touched {
        let l = &lines[i];
        if old.id > 0 {
            c.execute(
                "UPDATE budget_lines SET rev = rev + 1, code = ?2, category = ?3, item = ?4, basis = ?5, next_month = ?6, base = ?7 WHERE id = ?1",
                params![l.id, l.code, l.category, l.item, l.basis, l.next_month, funds_text(&l.base)],
            )?;
            if old.key() != l.key() {
                checks::rename_item(c, b.project.id, &old.key(), &l.key())?;
            }
            ids.push(l.id);
        } else {
            c.execute(
                "INSERT INTO budget_lines (project_id, code, category, item, basis, next_month, base, position) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![b.project.id, l.code, l.category, l.item, l.basis, l.next_month, funds_text(&l.base), l.position],
            )?;
            ids.push(c.last_insert_rowid());
        }
    }
    Ok(json!({ "ids": ids }))
}

pub fn delete_line(c: &Connection, id: i64) -> Out<Value> {
    let n = db::count(c, "SELECT (SELECT count(*) FROM expense_lines WHERE line_id = ?1) + (SELECT count(*) FROM change_rows WHERE line_id = ?1)", [id])?;
    if n > 0 {
        return Err(user("error.line_used"));
    }
    let project: Option<i64> = db::one(c, "DELETE FROM budget_lines WHERE id = ?1 RETURNING project_id", [id], |r| r.get(0))?;
    checks::forget(c, project.ok_or_else(|| user("error.gone"))?, &format!("line-{id}"))?;
    Ok(json!({}))
}

// ---------- changes ----------
fn read_change(b: &Budget, v: &Value, strict: bool) -> Out<Change> {
    let mut h = v["id"].as_i64().and_then(|id| b.changes.iter().find(|h| h.id == id)).cloned().unwrap_or(Change { id: 0, rev: 0, reason: String::new(), state: "draft".into(), date: String::new(), rows: vec![] });
    if !v["reason"].is_null() {
        h.reason = text(&v["reason"], 300, "reason")?;
    }
    if h.reason.is_empty() && strict {
        return Err(bad("reason", "reason"));
    }
    let state = pick(&v["state"], &CHANGE_STATES, "state")?;
    if !state.is_empty() {
        h.state = state;
    }
    if !v["date"].is_null() {
        h.date = day(&v["date"], "date")?;
    }
    if h.date.is_empty() && h.counts() {
        if strict {
            return Err(bad("required", "date"));
        }
        h.date = util::today();
    }
    if let Some(rows) = v["rows"].as_array() {
        h.rows.clear();
        for (n, r) in rows.iter().enumerate() {
            let id = r["line_id"].as_i64().filter(|id| b.line(*id).is_some());
            let id = match id {
                Some(id) => id,
                None if strict => return Err(bad("choice", &format!("rows.{n}.line_id"))),
                None => continue,
            };
            let mut delta = Funds::default();
            for (i, k) in FUNDS.iter().enumerate() {
                let given = &r["delta"][*k];
                if !given.is_null() {
                    let at = format!("rows.{n}.delta.{k}");
                    delta[i] = given.as_i64().filter(|n| n.abs() <= crate::rpc::WON_MAX).ok_or_else(|| bad("money", &at))?;
                }
            }
            if delta == Funds::default() && strict {
                continue;
            }
            match h.rows.iter_mut().find(|(x, _)| *x == id) {
                Some((_, d)) => *d = calc::plus(d, &delta),
                None => h.rows.push((id, delta)),
            }
        }
    }
    if h.rows.is_empty() && strict {
        return Err(bad("required", "rows"));
    }
    Ok(h)
}

/// The budget as it would be with `h` in it.
fn with(b: &Budget, h: Option<&Change>, without: i64) -> Budget {
    let mut changes: Vec<Change> = b.changes.iter().filter(|x| x.id != without).cloned().collect();
    changes.extend(h.cloned());
    changes.sort_by(|a, b| (&a.date, a.id == 0, a.id).cmp(&(&b.date, b.id == 0, b.id)));
    Budget::of(b.project.clone(), b.lines.clone(), changes)
}

pub fn changes(b: &Budget, percent: i64) -> Value {
    let mut all: Vec<&Change> = b.changes.iter().collect();
    all.sort_by(|x, y| (y.date.is_empty(), &y.date, y.id).cmp(&(x.date.is_empty(), &x.date, x.id)));
    json!({ "items": all.iter().map(|h| b.change_json(h, percent)).collect::<Vec<_>>() })
}

pub fn preview(b: &Budget, v: &Value, percent: i64) -> Out<Value> {
    let h = read_change(b, v, false)?;
    // A new change on the same day comes after the ones already there.
    let shown = Change { id: if h.id == 0 { i64::MAX } else { h.id }, ..h.clone() };
    let mut out = b.change_json(&shown, percent);
    out["id"] = if h.id == 0 { Value::Null } else { json!(h.id) };
    Ok(out)
}

pub fn save_change(c: &Connection, b: &Budget, v: &Value, percent: i64) -> Out<Value> {
    if let Some(id) = v["id"].as_i64() {
        match b.changes.iter().find(|h| h.id == id) {
            None => return Ok(json!({ "gone": true })),
            Some(h) if v["rev"].as_i64().is_some_and(|rev| rev != h.rev) => return Ok(json!({ "conflict": { "now": b.change_json(h, percent) } })),
            _ => {}
        }
    }
    let h = read_change(b, v, true)?;
    if with(b, Some(&h), h.id).below_zero() {
        return Err(user("error.negative@rows"));
    }
    let id = if h.id > 0 {
        c.execute("UPDATE changes SET rev = rev + 1, reason = ?2, state = ?3, date = ?4 WHERE id = ?1", params![h.id, h.reason, h.state, h.date])?;
        c.execute("DELETE FROM change_rows WHERE change_id = ?1", [h.id])?;
        h.id
    } else {
        c.execute("INSERT INTO changes (project_id, reason, state, date, created_at) VALUES (?1, ?2, ?3, ?4, ?5)", params![b.project.id, h.reason, h.state, h.date, util::now_ms()])?;
        c.last_insert_rowid()
    };
    for (line, delta) in &h.rows {
        c.execute("INSERT INTO change_rows (change_id, line_id, delta) VALUES (?1, ?2, ?3)", params![id, line, funds_text(delta)])?;
    }
    Ok(json!({ "id": id }))
}

/// Refused when a later change took away what this one gave.
pub fn delete_change(c: &Connection, b: &Budget, id: i64) -> Out<Value> {
    if !b.changes.iter().any(|h| h.id == id) {
        return Err(user("error.gone"));
    }
    if with(b, None, id).below_zero() {
        return Err(user("error.negative"));
    }
    c.execute("DELETE FROM changes WHERE id = ?1", [id])?;
    checks::forget(c, b.project.id, &format!("change-{id}"))?;
    Ok(json!({}))
}

/// The project a budget line or a change belongs to.
pub fn owner(c: &Connection, table: &str, id: i64) -> Out<Value> {
    let p: Option<i64> = db::one(c, &format!("SELECT project_id FROM {table} WHERE id = ?1"), [id], |r| r.get(0))?;
    Ok(Value::Object(Map::from_iter([("project".to_string(), json!(p.ok_or_else(|| user("error.gone"))?))])))
}
