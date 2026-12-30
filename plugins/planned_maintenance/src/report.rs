//! What was done and what changed: the history, the reports, and the list of changes.
use crate::app::App;
use crate::book::{Book, Tally};
use crate::calc::{level, num};
use crate::db::{all, count};
use crate::queries::{file_rows, sums};
use crate::rpc::{Out, Rpc, s, user};
use crate::store::{day, id, page};
use rusqlite::types::{ToSql, Value as Sql};
use rusqlite::{Connection, Row};
use serde_json::{Value, json};
use std::collections::HashMap;

/// Days a finished job was late. Entered afterwards or sent back, it is not late.
pub const LATE: &str = "CASE WHEN c.due_on IS NULL OR c.late_entry OR c.approval = 'back' THEN 0 ELSE max(0, CAST(julianday(c.done_on) - julianday(c.due_on) AS INTEGER)) END";
/// Only the latest finish of a job can be taken back.
pub const LATEST: &str = "(c.job IS NOT NULL AND c.approval <> 'back' AND c.id = (SELECT l.id FROM completions l WHERE l.job = c.job AND l.approval <> 'back' ORDER BY l.done_on DESC, l.id DESC LIMIT 1))";

/// Conditions of a query, added one by one.
#[derive(Default)]
struct Where(Vec<String>, Vec<Sql>);

impl Where {
    /// `?` in the text stands for the value.
    fn and(&mut self, text: &str, value: impl Into<Sql>) {
        self.1.push(value.into());
        self.0.push(text.replace('?', &format!("?{}", self.1.len())));
    }

    fn day(&mut self, a: &Value, key: &str, text: &str) -> Out<()> {
        if let Some(on) = day(&a[key])? {
            self.and(text, on.to_string());
        }
        Ok(())
    }

    fn below(&mut self, b: &Book, a: &Value, column: &str) {
        if let Some(p) = a["component"].as_i64() {
            self.and(&format!("{column} IN (SELECT value FROM json_each(?))"), json!(b.with_below(p)).to_string());
        }
    }

    fn words(&mut self, a: &Value, text: &str) {
        for word in s(a, "q").split_whitespace() {
            let plain = word.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
            self.and(&format!("({text}) LIKE ? ESCAPE '\\'"), format!("%{plain}%"));
        }
    }

    fn text(&self) -> String {
        if self.0.is_empty() { "1".into() } else { self.0.join(" AND ") }
    }

    fn values(&self) -> Vec<&dyn ToSql> {
        self.1.iter().map(|v| v as &dyn ToSql).collect()
    }
}

fn done_row(b: &Book, r: &Row) -> rusqlite::Result<Value> {
    let checks: Vec<Value> = serde_json::from_str(&r.get::<_, String>("checks")?).unwrap_or_default();
    let vessel: i64 = r.get("vessel")?;
    let hours = |key: &str| Ok::<_, rusqlite::Error>(r.get::<_, Option<f64>>(key)?.map(num));
    Ok(json!({
        "id": r.get::<_, i64>("id")?, "rev": r.get::<_, i64>("rev")?, "job": r.get::<_, Option<i64>>("job")?, "vessel": vessel, "vessel_name": b.vessel(vessel).map(|v| &v.name),
        "name": r.get::<_, String>("name")?, "component": r.get::<_, Option<i64>>("component")?, "component_name": r.get::<_, String>("component_name")?,
        "path": serde_json::from_str::<Value>(&r.get::<_, String>("path")?).unwrap_or_default(),
        "done_on": r.get::<_, String>("done_on")?, "due_on": r.get::<_, Option<String>>("due_on")?, "late": r.get::<_, i64>("late")?, "due_hours": hours("due_hours")?, "done_hours": hours("done_hours")?,
        "by": r.get::<_, String>("by")?, "condition": r.get::<_, String>("condition")?, "memo": r.get::<_, String>("memo")?,
        "checks": [checks.iter().filter(|x| x["ok"] == true).count(), checks.len()], "cost": hours("cost")?, "minutes": r.get::<_, i64>("minutes")?, "approval": r.get::<_, String>("approval")?,
        "critical": r.get::<_, bool>("critical")?, "class": r.get::<_, bool>("class")?, "late_entry": r.get::<_, bool>("late_entry")?, "latest": r.get::<_, bool>("latest")?,
        "files": r.get::<_, i64>("files")?, "rank": r.get::<_, Option<i64>>("rank")?,
    }))
}

/// Finished jobs, the newest first.
pub fn done_rows(c: &Connection, b: &Book, which: &str, values: &[&dyn ToSql], limit: usize, offset: usize) -> Out<Vec<Value>> {
    let sql = format!(
        "SELECT c.*, {LATE} AS late, {LATEST} AS latest, (SELECT count(*) FROM files WHERE owner = 'completion' AND owner_id = c.id) AS files
         FROM completions c WHERE {which} ORDER BY c.done_on DESC, c.id DESC LIMIT {limit} OFFSET {offset}"
    );
    Ok(all(c, &sql, values, |r| done_row(b, r))?)
}

pub fn history(app: &App, a: &Value) -> Rpc {
    let (b, c) = (app.book()?, app.db()?);
    let mut w = Where::default();
    if let Some(v) = a["vessel"].as_i64() {
        w.and("c.vessel = ?", v);
    }
    w.below(&b, a, "c.component");
    w.day(a, "from", "c.done_on >= ?")?;
    w.day(a, "to", "c.done_on <= ?")?;
    for (key, text) in [("due_hours_from", "c.due_hours >= ?"), ("due_hours_to", "c.due_hours <= ?"), ("done_hours_from", "c.done_hours >= ?"), ("done_hours_to", "c.done_hours <= ?")] {
        if let Some(n) = a[key].as_f64() {
            w.and(text, n);
        }
    }
    if a["late"] == true {
        w.and(&format!("{LATE} > ?"), 0);
    }
    w.words(a, "c.name || ' ' || c.component_name || ' ' || c.memo || ' ' || c.by");
    let (limit, offset) = page(a);
    let total = count(&c, &format!("SELECT count(*) FROM completions c WHERE {}", w.text()), &*w.values())?;
    Ok(json!({ "total": total, "rows": done_rows(&c, &b, &w.text(), &w.values(), limit, offset)? }))
}

pub fn completion(app: &App, a: &Value) -> Rpc {
    let (b, c, id) = (app.book()?, app.db()?, id(a, "id")?);
    let mut row = done_rows(&c, &b, "c.id = ?1", &[&id], 1, 0)?.pop().ok_or(user("error.gone"))?;
    let more = c.query_row("SELECT checks, back_reason, decided_by, decided_at FROM completions WHERE id = ?1", [id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<i64>>(3)?))
    })?;
    row["check_list"] = serde_json::from_str(&more.0).unwrap_or_default();
    (row["back_reason"], row["decided_by"], row["decided_at"]) = (json!(more.1), json!(more.2), json!(more.3));
    row["files_list"] = json!(file_rows(&c, "completion", id)?);
    Ok(row)
}

/// Jobs that are late now, and jobs that were finished late. The period is about the due day of the first and the day done of the second.
pub fn overdue(app: &App, a: &Value) -> Rpc {
    let (b, c) = (app.book()?, app.db()?);
    let vessel = a["vessel"].as_i64();
    let (from, to) = (day(&a["from"])?, day(&a["to"])?);
    let reasons: HashMap<i64, String> =
        all(&c, "SELECT job, reason FROM moves WHERE state IN ('ok', 'wait') ORDER BY id", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    let within = |on| from.is_none_or(|f| on >= f) && to.is_none_or(|t| on <= t);
    let late = b.jobs.iter().filter(|j| j.is_late() && vessel.is_none_or(|v| j.vessel == v) && within(j.due.on.unwrap_or(b.today)));
    let mut open: Vec<Value> = late.map(|j| {
        json!({ "job": j.id, "completion": null, "vessel": j.vessel, "name": b.defs[&j.def].name, "component_name": b.parts[&j.part].name, "due": j.due.on, "due_hours": j.due.hours.map(num),
            "hours_left": j.due.left.map(num), "done_on": null, "late": j.due.on.map(|on| (b.today - on).num_days()), "critical": j.flags.critical, "moves": j.moves,
            "reason": reasons.get(&j.id).filter(|_| j.is_moved()).map_or("", |r| r) })
    }).collect();
    open.sort_by_key(|r| std::cmp::Reverse(r["late"].as_i64()));
    let mut w = Where::default();
    w.and(&format!("{LATE} > ?"), 0);
    if let Some(v) = vessel {
        w.and("c.vessel = ?", v);
    }
    w.day(a, "from", "c.done_on >= ?")?;
    w.day(a, "to", "c.done_on <= ?")?;
    let sql = format!(
        "SELECT c.id, c.job, c.vessel, c.name, c.component_name, c.due_on, c.due_hours, c.done_on, {LATE}, c.critical, coalesce(json_extract(c.before, '$.moves'), 0),
            CASE WHEN json_extract(c.before, '$.moves') > 0 THEN (SELECT m.reason FROM moves m WHERE m.job = c.job AND m.state = 'ok' AND m.at <= c.at ORDER BY m.id DESC LIMIT 1) END, c.memo
         FROM completions c WHERE {} ORDER BY 9 DESC, c.done_on DESC, c.id DESC", w.text());
    let closed = all(&c, &sql, &*w.values(), |r| {
        let reason = r.get::<_, Option<String>>(11)?.map_or_else(|| r.get::<_, String>(12), Ok)?;
        Ok(json!({ "job": r.get::<_, Option<i64>>(1)?, "completion": r.get::<_, i64>(0)?, "vessel": r.get::<_, i64>(2)?, "name": r.get::<_, String>(3)?, "component_name": r.get::<_, String>(4)?,
            "due": r.get::<_, String>(5)?, "due_hours": r.get::<_, Option<f64>>(6)?.map(num), "hours_left": null, "done_on": r.get::<_, String>(7)?, "late": r.get::<_, i64>(8)?,
            "critical": r.get::<_, bool>(9)?, "moves": r.get::<_, i64>(10)?, "reason": reason }))
    })?;
    let days: i64 = closed.iter().filter_map(|r| r["late"].as_i64()).sum();
    let average = if closed.is_empty() { 0.0 } else { days as f64 / closed.len() as f64 };
    let totals = json!({ "open": open.len(), "late": closed.len(), "avg_late": num(average) });
    let rows = match s(a, "which").as_str() {
        "open" => open,
        "late" => closed,
        _ => open.into_iter().chain(closed).collect(),
    };
    Ok(json!({ "totals": totals, "rows": rows }))
}

/// Parts of the vessels that a report picks, each with what is due on it and below it.
fn part_report(app: &App, a: &Value, pick: impl Fn(&crate::book::Part) -> bool) -> Out<Vec<Value>> {
    let b = app.book()?;
    let mut out = vec![];
    for v in b.vessels.iter().filter(|v| a["vessel"].as_i64().is_none_or(|x| x == v.id)) {
        let some: Vec<_> = b.tree(Some(v.id), None).into_iter().filter(|p| pick(p)).collect();
        if some.is_empty() {
            continue;
        }
        let sums = sums(&b, Some(v.id));
        let mut next: HashMap<i64, _> = HashMap::new();
        for j in b.jobs.iter().filter(|j| j.vessel == v.id && !j.due.ended) {
            for p in b.line(j.part) {
                next.entry(p.id).or_insert(j.due.on);
            }
        }
        out.extend(some.iter().map(|p| {
            let t = sums.get(&p.id).copied().unwrap_or_default();
            let Tally { overdue, critical, jobs, .. } = t;
            json!({ "component": p.id, "vessel": v.id, "name": p.name, "path": b.path(p.id), "class_code": p.class_code, "condition": p.condition, "on": p.condition_on,
                "overdue": overdue + critical, "next_due": next.get(&p.id), "jobs": jobs })
        }));
    }
    Ok(out)
}

pub fn critical(app: &App, a: &Value) -> Rpc {
    Ok(json!({ "rows": part_report(app, a, |p| p.critical)? }))
}

pub fn conditions(app: &App, a: &Value) -> Rpc {
    let wanted = s(a, "condition");
    let mut rows = part_report(app, a, |p| if wanted.is_empty() { level(&p.condition) > 0 } else { p.condition == wanted })?;
    rows.sort_by_key(|r| std::cmp::Reverse(level(r["condition"].as_str().unwrap_or_default())));
    Ok(json!({ "rows": rows }))
}

pub fn changes(app: &App, a: &Value) -> Rpc {
    let (b, c) = (app.book()?, app.db()?);
    let mut w = Where::default();
    if let Some(v) = a["vessel"].as_i64() {
        w.and("vessel = ?", v);
    }
    w.below(&b, a, "component");
    if !s(a, "target").is_empty() {
        w.and("target = ?", s(a, "target"));
    }
    // `at` is a moment, the period is in days of this computer.
    w.day(a, "from", "date(at / 1000, 'unixepoch', 'localtime') >= ?")?;
    w.day(a, "to", "date(at / 1000, 'unixepoch', 'localtime') <= ?")?;
    w.words(a, "name || ' ' || by || ' ' || coalesce(was, '') || ' ' || coalesce(now, '')");
    let (limit, offset) = page(a);
    let total = count(&c, &format!("SELECT count(*) FROM changes WHERE {}", w.text()), &*w.values())?;
    let json_of = |v: Option<String>| v.and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or_default();
    let sql = format!("SELECT id, at, by, ai, target, target_id, vessel, name, field, was, now FROM changes WHERE {} ORDER BY at DESC, id DESC LIMIT {limit} OFFSET {offset}", w.text());
    let rows = all(&c, &sql, &*w.values(), |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)?, "by": r.get::<_, String>(2)?, "ai": r.get::<_, bool>(3)?, "target": r.get::<_, String>(4)?, "target_id": r.get::<_, Option<i64>>(5)?,
            "vessel": r.get::<_, Option<i64>>(6)?, "name": r.get::<_, String>(7)?, "field": r.get::<_, String>(8)?, "was": json_of(r.get(9)?), "now": json_of(r.get(10)?) }))
    })?;
    Ok(json!({ "total": total, "rows": rows }))
}
