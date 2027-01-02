//! Finishing jobs and moving their days: what is checked first, what it changes, and how it is taken back.
use crate::app::{App, Who};
use crate::book::{Book, Job};
use crate::calc::{self, Date, Due, Facts, Reading, num};
use crate::db::one;
use crate::hours::{self, Bad, wanted};
use crate::plan::finished;
use crate::report::LATEST;
use crate::rpc::{Out, Rpc, s, user};
use crate::store::{self, About, amount, bad, clip, day, id, ids, now};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashSet;

fn about(b: &Book, j: &Job, target: &'static str, id: i64) -> About {
    About { target, id: Some(id), vessel: Some(j.vessel), component: Some(j.part), name: b.defs[&j.def].name.clone(), sample: b.is_sample(Some(j.vessel)) }
}

fn needs_hours(b: &Book, j: &Job) -> bool {
    b.defs[&j.def].needs_counter() && b.counter(j.part).is_some()
}

/// The day and hours of a finish, against everything that is there already.
fn day_and_hours(c: &Connection, b: &Book, j: &Job, on: Date, hours: Option<f64>) -> Out<Option<Bad>> {
    let start = j.start_on.or(b.defs[&j.def].start);
    Ok(match (hours, b.counter(j.part)) {
        _ if on > b.today => Some(("bad.future", "done_on", json!({}))),
        _ if start.is_some_and(|s| on < s) => Some(("bad.before_start", "done_on", json!({ "on": start }))),
        (None, _) if needs_hours(b, j) => Some(("bad.need_hours", "done_hours", json!({}))),
        (Some(h), _) if hours::out_of_range(h).is_some() => hours::out_of_range(h).map(|(key, vars)| (key, "done_hours", vars)),
        (Some(h), Some(counter)) => hours::fits(c, counter, on, h)?.map(|(key, _, vars)| (key, "done_hours", vars)),
        _ => None,
    })
}

fn trouble(c: &Connection, b: &Book, j: &Job, on: Date, hours: Option<f64>) -> Out<Option<Bad>> {
    if j.pending.is_some() {
        return Ok(Some(("bad.waiting", "", json!({}))));
    }
    if j.due.ended {
        return Ok(Some(("bad.already", "", json!({}))));
    }
    day_and_hours(c, b, j, on, hours)
}

fn is_late_entry(j: &Job, on: Date) -> bool {
    j.base.on.is_some_and(|last| on < last)
}

/// When the job is next due once this finish counts.
fn next(b: &Book, j: &Job, on: Date, hours: Option<f64>, condition: &str) -> Due {
    if is_late_entry(j, on) {
        return j.due.clone();
    }
    let facts = finished(b.facts(j), j, on, hours);
    let mut readings: Vec<Reading> = facts.readings.unwrap_or_default().to_vec();
    if let Some(hours) = hours && !readings.iter().any(|r| r.on == on) {
        readings.insert(readings.partition_point(|r| r.on < on), Reading { on, hours });
    }
    let written = (!condition.is_empty()).then(|| (calc::level(condition), on));
    let condition = written.filter(|w| facts.condition.is_none_or(|had| w.1 >= had.1)).or(facts.condition);
    calc::due(&Facts { readings: facts.readings.map(|_| readings.as_slice()), condition, ..facts })
}

fn next_json(d: &Due) -> Value {
    json!({ "due": d.on, "due_hours": d.hours.map(num), "ended": d.ended })
}

pub fn complete_preview(app: &App, a: &Value) -> Rpc {
    let b = app.book()?;
    let j = b.job(id(a, "id")?).ok_or(user("error.gone"))?;
    let (Some(on), hours) = (day(&a["done_on"])?, wanted(&a["done_hours"])?) else { return Err(user("error.date")) };
    let d = next(&b, j, on, hours, &s(a, "condition"));
    let (problem, vars) = trouble(&app.db()?, &b, j, on, hours)?.map_or((None, json!({})), |(key, _, vars)| (Some(key), vars));
    let mut out = next_json(&d);
    (out["late_entry"], out["problem"], out["vars"]) = (json!(is_late_entry(j, on)), json!(problem), vars);
    Ok(out)
}

/// What a finish changes on the job, kept so that taking it back restores it.
fn before(j: &Job) -> Value {
    json!({ "base_on": j.base.on, "base_hours": j.base.hours, "base_due": j.base.due, "created_on": j.created, "moved_on": j.moved_on, "moved_hours": j.moved_hours, "moves": j.moves,
        "visit_on": j.visit_on, "visit_days": j.visit_days, "visit_ok": j.visit_ok })
}

/// Starts the next cycle of a job.
fn turn_over(c: &Connection, j: &Job, on: Date, hours: Option<f64>) -> Out<()> {
    // Without a start, a fixed cycle is counted from `created_on`: from now on that is the last day the person told us.
    let created = if j.base.due.is_none() { j.base.on.unwrap_or(j.created) } else { j.created };
    c.execute(
        "UPDATE jobs SET base_on = ?2, base_hours = ?3, base_due = ?4, created_on = ?5, moved_on = NULL, moved_hours = NULL, moves = 0, visit_on = NULL, visit_days = NULL, visit_ok = 0, rev = rev + 1 WHERE id = ?1",
        (j.id, on.to_string(), hours, j.due.planned.unwrap_or(on).to_string(), created.to_string()),
    )?;
    Ok(())
}

fn put_condition(c: &Connection, b: &Book, who: &Who, j: &Job, on: Date, condition: &str, completion: i64) -> Out<()> {
    c.execute("DELETE FROM conditions WHERE completion = ?1", [completion])?;
    if condition.is_empty() {
        return Ok(());
    }
    c.execute("INSERT INTO conditions (component, day, condition, completion, at) VALUES (?1,?2,?3,?4,?5)", (j.part, on.to_string(), condition, completion, now()))?;
    let p = &b.parts[&j.part];
    if p.condition != condition && p.condition_on.is_none_or(|had| on >= had) {
        let part = About { target: "part", id: Some(p.id), name: p.name.clone(), ..about(b, j, "part", p.id) };
        store::log(c, who, &part, "condition", &json!(p.condition), &json!(condition))?;
    }
    Ok(())
}

/// The reading that comes with a finish, unless that day already has one.
fn put_reading(c: &Connection, b: &Book, who: &Who, j: &Job, on: Date, hours: Option<f64>, batch: &str) -> Out<Option<i64>> {
    let (Some(hours), Some(counter)) = (hours, b.counter(j.part)) else { return Ok(None) };
    let there = one(c, "SELECT 1 FROM readings WHERE component = ?1 AND day = ?2", (counter, on.to_string()), |_| Ok(()))?;
    Ok(if there.is_some() { None } else { Some(hours::put(c, b, who, counter, on, hours, Some(batch))?) })
}

/// Finishes jobs in one go. Gives what cannot be saved, or what was.
fn complete_rows<'a>(c: &Connection, b: &Book, who: &Who, rows: impl Iterator<Item = (usize, &'a Value)>, batch: &str) -> Out<(Vec<Value>, Vec<Value>)> {
    let (mut wrong, mut saved, mut seen) = (vec![], vec![], HashSet::new());
    for (i, row) in rows {
        let mut say = |(error, field, vars): Bad, id: Option<i64>| {
            let mut line = json!({ "error": error, "vars": vars, "id": id, "i": i });
            if !field.is_empty() {
                line["field"] = json!(field);
            }
            wrong.push(line);
        };
        let Some(j) = row["id"].as_i64().and_then(|id| b.job(id)) else {
            say(("bad.job", "job", json!({})), row["id"].as_i64());
            continue;
        };
        let on = day(&row["done_on"])?.ok_or(user("error.date"))?;
        let (hours, cost, condition) = (wanted(&row["done_hours"])?, row["cost"].as_f64(), s(row, "condition"));
        let found = match trouble(c, b, j, on, hours)? {
            _ if !seen.insert(j.id) => Some(("bad.duplicate", "", json!({}))),
            None if cost.is_some_and(|n| n < 0.0) => Some(("bad.negative", "cost", json!({}))),
            other => other,
        };
        if let Some(found) = found {
            say(found, Some(j.id));
            continue;
        }
        if !["", "good", "fair", "bad"].contains(&condition.as_str()) {
            return Err(user("error.failed"));
        }
        let (d, p) = (&b.defs[&j.def], &b.parts[&j.part]);
        let late_entry = is_late_entry(j, on);
        let approval = if d.flags.approval && !late_entry { "wait" } else { "none" };
        let checks: Vec<Value> = d.checklist.iter().enumerate().map(|(n, text)| json!({ "text": text, "ok": row["checks"][n] == true })).collect();
        let by = Some(clip(&s(row, "by"), 60)).filter(|by| !by.is_empty()).unwrap_or_else(|| who.name.clone());
        let reading = put_reading(c, b, who, j, on, hours, batch)?;
        let due = (!late_entry).then_some(&j.due);
        c.execute(
            "INSERT INTO completions (job, component, vessel, name, component_name, path, rank, critical, class, minutes, done_on, done_hours, due_on, due_hours, memo, condition, checks, by, cost,
                approval, late_entry, reading, before, at, batch) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25)",
            rusqlite::params![
                j.id, p.id, j.vessel, d.name, p.name, json!(b.path(p.id)).to_string(), d.rank, j.flags.critical, j.flags.class, d.minutes, on.to_string(), hours,
                due.and_then(|d| d.on).map(|d| d.to_string()), due.and_then(|d| d.hours), clip(&s(row, "memo"), 4000), condition, json!(checks).to_string(), by, amount(&row["cost"])?,
                approval, late_entry, reading, (approval == "none" && !late_entry).then(|| before(j).to_string()), now(), batch
            ],
        )?;
        let id = c.last_insert_rowid();
        put_condition(c, b, who, j, on, &condition, id)?;
        if !late_entry {
            c.execute("UPDATE moves SET state = 'cancel', decided_by = ?2, decided_at = ?3 WHERE job = ?1 AND state = 'wait'", (j.id, &who.name, now()))?;
            if approval == "none" {
                turn_over(c, j, on, hours)?;
            }
        }
        store::log(c, who, &about(b, j, "completion", id), "completed", &Value::Null, &json!(on))?;
        saved.push(json!({ "completion": id, "job": j.id, "next": next_json(&next(b, j, on, hours, &condition)), "approval": approval, "late_entry": late_entry }));
    }
    Ok((wrong, saved))
}

pub fn complete(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, who| {
        let batch = store::batch();
        let rows = a["rows"].as_array().into_iter().flatten().enumerate();
        let (wrong, saved) = complete_rows(c, &*app.book_in(c)?, who, rows, &batch)?;
        Ok(if wrong.is_empty() { json!({ "saved": saved, "batch": batch }) } else { bad(wrong) })
    })
}

/// A page of a logbook: finished jobs and readings, all of it or nothing.
pub fn log(app: &App, a: &Value) -> Rpc {
    let vessel = id(a, "vessel")?;
    let of = |kind: &str| {
        let shaped = |(i, r): (usize, &Value)| {
            (r["kind"] == kind).then(|| (i, json!({ "id": r["job"], "component": r["component"], "on": r["done_on"], "hours": r["done_hours"], "done_on": r["done_on"], "done_hours": r["done_hours"],
                "condition": r["condition"], "memo": r["memo"] })))
        };
        a["rows"].as_array().into_iter().flatten().enumerate().filter_map(shaped).collect::<Vec<_>>()
    };
    let (hours, mut done) = (of("hours"), of("done"));
    app.write(a, |c, who| {
        let (b, batch) = (app.book_in(c)?, store::batch());
        for (_, r) in &mut done {
            if r["id"].as_i64().and_then(|j| b.job(j)).is_none_or(|j| j.vessel != vessel) {
                r["id"] = Value::Null;
            }
        }
        // Readings first: a finish on the same day takes them as they are.
        let (mut wrong, _, readings) = hours::put_rows(c, &b, who, hours.iter().map(|(i, r)| (*i, r)), Some(&batch))?;
        let (more, saved) = complete_rows(c, &b, who, done.iter().map(|(i, r)| (*i, r)), &batch)?;
        wrong.extend(more);
        wrong.sort_by_key(|w| w["i"].as_u64());
        Ok(if wrong.is_empty() { json!({ "completions": saved.len(), "readings": readings, "batch": batch }) } else { bad(wrong) })
    })
}

// ---------- after it was finished ----------

struct Done {
    id: i64,
    rev: i64,
    job: Option<i64>,
    on: Date,
    hours: Option<f64>,
    memo: String,
    condition: String,
    cost: Option<f64>,
    by: String,
    approval: String,
    reading: Option<i64>,
    before: Option<Value>,
    batch: Option<String>,
    latest: bool,
    name: String,
    vessel: i64,
    part: Option<i64>,
}

fn done(c: &Connection, id: i64) -> Out<Option<Done>> {
    let sql = format!("SELECT id, rev, job, done_on, done_hours, memo, condition, cost, by, approval, reading, before, batch, {LATEST}, name, vessel, component FROM completions c WHERE id = ?1");
    Ok(one(c, &sql, [id], |r| {
        Ok(Done {
            id: r.get(0)?,
            rev: r.get(1)?,
            job: r.get(2)?,
            on: calc::day(&r.get::<_, String>(3)?).unwrap_or_default(),
            hours: r.get(4)?,
            memo: r.get(5)?,
            condition: r.get(6)?,
            cost: r.get(7)?,
            by: r.get(8)?,
            approval: r.get(9)?,
            reading: r.get(10)?,
            before: r.get::<_, Option<String>>(11)?.and_then(|t| serde_json::from_str(&t).ok()),
            batch: r.get(12)?,
            latest: r.get(13)?,
            name: r.get(14)?,
            vessel: r.get(15)?,
            part: r.get(16)?,
        })
    })?)
}

impl Done {
    fn about(&self, b: &Book) -> About {
        About { target: "completion", id: Some(self.id), vessel: Some(self.vessel), component: self.part, name: self.name.clone(), sample: b.is_sample(Some(self.vessel)) }
    }
}

/// Takes the reading of a finish away, but not from under later ones.
fn drop_reading(c: &Connection, reading: Option<i64>) -> Out<()> {
    c.execute("DELETE FROM readings WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM readings l WHERE l.component = readings.component AND l.day > readings.day)", [reading])?;
    Ok(())
}

pub fn undo(app: &App, a: &Value) -> Rpc {
    let mut files = vec![];
    let out = app.write(a, |c, who| {
        let Some(d) = done(c, id(a, "id")?)? else { return Ok(json!({ "gone": true })) };
        if !d.latest {
            return Ok(bad(vec![json!({ "error": "bad.not_latest", "vars": {}, "id": d.id })]));
        }
        if let Some(was) = &d.before {
            c.execute(
                "UPDATE jobs SET base_on = ?2, base_hours = ?3, base_due = ?4, created_on = ?5, moved_on = ?6, moved_hours = ?7, moves = ?8, visit_on = ?9, visit_days = ?10, visit_ok = ?11, rev = rev + 1 WHERE id = ?1",
                rusqlite::params![
                    d.job, was["base_on"].as_str(), was["base_hours"].as_f64(), was["base_due"].as_str(), was["created_on"].as_str(), was["moved_on"].as_str(), was["moved_hours"].as_f64(),
                    was["moves"].as_i64().unwrap_or(0), was["visit_on"].as_str(), was["visit_days"].as_i64(), was["visit_ok"] == true
                ],
            )?;
        }
        c.execute("DELETE FROM conditions WHERE completion = ?1", [d.id])?;
        drop_reading(c, d.reading)?;
        c.execute("DELETE FROM completions WHERE id = ?1", [d.id])?;
        files = store::sweep(c)?;
        store::log(c, who, &d.about(&*app.book_in(c)?), "undone", &json!(d.on), &Value::Null)?;
        Ok(json!({ "id": d.id, "job": d.job }))
    });
    app.drop_files(&files);
    out
}

pub fn edit(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, who| {
        let Some(d) = done(c, id(a, "id")?)? else { return Ok(json!({ "gone": true })) };
        let set = store::set_of(a);
        let was = json!({ "memo": d.memo, "condition": d.condition, "cost": d.cost.map(num), "by": d.by, "done_on": d.on, "done_hours": d.hours.map(num) });
        if let Some(clash) = store::clash(a, d.rev, &was) {
            return Ok(clash);
        }
        let b = app.book_in(c)?;
        let has = |key: &str| set.get(key).is_some();
        let on = if has("done_on") { day(&set["done_on"])?.ok_or(user("error.date"))? } else { d.on };
        let hours = if has("done_hours") { wanted(&set["done_hours"])? } else { d.hours };
        let job = d.job.and_then(|j| b.job(j));
        let mut reading = d.reading;
        let wrong = |(error, field, vars): Bad| Ok(bad(vec![json!({ "error": error, "vars": vars, "field": field, "id": d.id })]));
        if on != d.on || hours != d.hours {
            let not_latest = || wrong(("bad.not_latest", "done_on", json!({})));
            let Some(j) = job.filter(|_| d.latest) else { return not_latest() };
            // The finish before this one: past it, this would not be the latest any more.
            let counted = d.before.as_ref().map(|w| w["base_on"].as_str().and_then(calc::day));
            let fits = match counted {
                Some(last) => last.is_none_or(|last| on >= last),
                None if d.approval == "wait" => !is_late_entry(j, on),
                None => is_late_entry(j, on),
            };
            if !fits {
                return not_latest();
            }
            if let Some(own) = d.reading {
                c.execute("DELETE FROM readings WHERE id = ?1", [own])?;
            }
            if let Some(found) = day_and_hours(c, &b, j, on, hours)? {
                return wrong(found);
            }
            reading = put_reading(c, &b, who, j, on, hours, d.batch.as_deref().unwrap_or_default())?;
            if counted.is_some() {
                c.execute("UPDATE jobs SET base_on = ?2, base_hours = ?3, rev = rev + 1 WHERE id = ?1", (j.id, on.to_string(), hours))?;
            }
        }
        let text = |key: &str, had: &str, most: usize| if has(key) { clip(&s(set, key), most) } else { had.to_string() };
        let (memo, by, condition) = (text("memo", &d.memo, 4000), text("by", &d.by, 60), text("condition", &d.condition, 10));
        if !["", "good", "fair", "bad"].contains(&condition.as_str()) {
            return Err(user("error.failed"));
        }
        if set["cost"].as_f64().is_some_and(|n| n < 0.0) {
            return wrong(("bad.negative", "cost", json!({})));
        }
        let cost = if has("cost") { amount(&set["cost"])? } else { d.cost };
        if let Some(j) = job.filter(|_| condition != d.condition || on != d.on) {
            put_condition(c, &b, who, j, on, &condition, d.id)?;
        }
        c.execute(
            "UPDATE completions SET memo = ?2, by = ?3, condition = ?4, cost = ?5, done_on = ?6, done_hours = ?7, reading = ?8, rev = rev + 1 WHERE id = ?1",
            (d.id, &memo, &by, &condition, cost, on.to_string(), hours, reading),
        )?;
        let is = json!({ "memo": memo, "condition": condition, "cost": cost.map(num), "by": by, "done_on": on, "done_hours": hours.map(num) });
        store::log_changed(c, who, &d.about(&b), &was, &is)?;
        Ok(json!({ "id": d.id, "rev": d.rev + 1 }))
    })
}

pub fn approve(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, who| {
        let b = app.book_in(c)?;
        let (mut wrong, mut n) = (vec![], 0);
        for id in ids(a, "ids") {
            let Some(d) = done(c, id)?.filter(|d| d.approval == "wait") else {
                wrong.push(json!({ "error": "bad.already", "vars": {}, "id": id }));
                continue;
            };
            let job = d.job.and_then(|j| b.job(j));
            if let Some(j) = job {
                turn_over(c, j, d.on, d.hours)?;
            }
            c.execute(
                "UPDATE completions SET approval = 'ok', decided_by = ?2, decided_at = ?3, before = ?4, rev = rev + 1 WHERE id = ?1",
                (id, &who.name, now(), job.map(|j| before(j).to_string())),
            )?;
            store::log(c, who, &d.about(&b), "approved", &Value::Null, &json!(d.on))?;
            n += 1;
        }
        Ok(if wrong.is_empty() { json!({ "n": n }) } else { bad(wrong) })
    })
}

pub fn send_back(app: &App, a: &Value) -> Rpc {
    let reason = clip(&s(a, "reason"), 500);
    if reason.is_empty() {
        return Err(user("error.reason"));
    }
    app.write(a, |c, who| {
        let id = id(a, "id")?;
        let Some(d) = done(c, id)? else { return Ok(json!({ "gone": true })) };
        if d.approval != "wait" {
            return Ok(bad(vec![json!({ "error": "bad.already", "vars": {}, "id": id })]));
        }
        c.execute(
            "UPDATE completions SET approval = 'back', back_reason = ?2, decided_by = ?3, decided_at = ?4, rev = rev + 1 WHERE id = ?1",
            (id, &reason, &who.name, now()),
        )?;
        store::log(c, who, &d.about(&*app.book_in(c)?), "returned", &Value::Null, &json!(reason))?;
        Ok(json!({ "id": id }))
    })
}

// ---------- moving a day ----------

pub fn move_preview(app: &App, a: &Value) -> Rpc {
    let b = app.book()?;
    let j = b.job(id(a, "id")?).ok_or(user("error.gone"))?;
    let by_hours = b.defs[&j.def].only_hours();
    Ok(json!({ "from_on": j.due.on, "from_hours": j.due.hours.map(num), "by_hours": by_hours, "nth": j.moves + 1, "max": b.settings.max_moves }))
}

type To = (Option<Date>, Option<f64>);

/// Where a job is moved to: a day, or hours when nothing else is counted.
fn target(b: &Book, j: &Job, a: &Value) -> Out<Result<To, Bad>> {
    if let Some(hours) = wanted(&a["hours"])? {
        if !b.defs[&j.def].only_hours() {
            return Err(user("error.date"));
        }
        if let Some((key, vars)) = hours::out_of_range(hours) {
            return Ok(Err((key, "hours", vars)));
        }
        let now = b.hours_now(j.part).unwrap_or(0.0);
        return Ok(if hours < now { Err(("bad.hours_low", "hours", json!({ "min": num(now) }))) } else { Ok((None, Some(hours))) });
    }
    let on = day(&a["on"])?.ok_or(user("error.date"))?;
    Ok(if on < b.today { Err(("bad.move_past", "on", json!({}))) } else { Ok((Some(on), None)) })
}

fn move_job(c: &Connection, b: &Book, who: &Who, j: &Job, on: Option<Date>, hours: Option<f64>) -> Out<()> {
    c.execute(
        "UPDATE jobs SET moved_on = ?2, moved_hours = ?3, moves = moves + 1, rev = rev + 1 WHERE id = ?1",
        (j.id, on.map(|d| d.to_string()), hours),
    )?;
    match hours {
        Some(h) => store::log(c, who, &about(b, j, "job", j.id), "due_hours", &json!(j.due.hours.map(num)), &num(h)),
        None => store::log(c, who, &about(b, j, "job", j.id), "due", &json!(j.due.on), &json!(on)),
    }
}

pub fn ask_move(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, who| {
        let b = app.book_in(c)?;
        let direct = !b.settings.approve_moves;
        let (mut wrong, mut moved, mut seen) = (vec![], vec![], HashSet::new());
        for (i, row) in a["rows"].as_array().into_iter().flatten().enumerate() {
            let j = b.job(id(row, "id")?).ok_or(user("error.gone"))?;
            let reason = clip(&s(row, "reason"), 500);
            if reason.is_empty() {
                return Err(user("error.reason"));
            }
            let max = b.settings.max_moves;
            let blocked = match () {
                () if !seen.insert(j.id) => Some("bad.duplicate"),
                () if j.pending.is_some() => Some("bad.waiting"),
                () if j.asked.is_some() => Some("bad.move_waiting"),
                () if max.is_some_and(|m| j.moves >= m) => Some("bad.moves_full"),
                () if j.due.on.is_none() && !j.due.over && (j.due.hours.is_none() || row["hours"].is_null()) => Some("bad.no_due"),
                () => None,
            };
            let to = match blocked {
                Some(key) => Err((key, "", json!({ "max": max }))),
                None => target(&b, j, row)?,
            };
            let (on, hours) = match to {
                Ok(to) => to,
                Err((error, field, vars)) => {
                    let mut line = json!({ "error": error, "vars": vars, "id": j.id, "i": i });
                    if !field.is_empty() {
                        line["field"] = json!(field);
                    }
                    wrong.push(line);
                    continue;
                }
            };
            c.execute(
                "INSERT INTO moves (job, from_on, to_on, from_hours, to_hours, reason, state, by, at, decided_by, decided_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                rusqlite::params![
                    j.id, j.due.on.map(|d| d.to_string()), on.map(|d| d.to_string()), j.due.hours.filter(|_| hours.is_some()), hours, reason, if direct { "ok" } else { "wait" }, who.name, now(),
                    direct.then_some(&who.name), direct.then(now)
                ],
            )?;
            let id = c.last_insert_rowid();
            if direct {
                move_job(c, &b, who, j, on, hours)?;
            } else {
                let (field, was, is) = if let Some(h) = hours { ("due_hours", json!(j.due.hours.map(num)), num(h)) } else { ("due", json!(j.due.on), json!(on)) };
                store::log(c, who, &about(&b, j, "move", id), field, &was, &is)?;
            }
            moved.push(json!({ "id": id, "job": j.id, "state": if direct { "ok" } else { "wait" } }));
        }
        Ok(if wrong.is_empty() { json!({ "moved": moved }) } else { bad(wrong) })
    })
}

pub fn decide_move(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, who| {
        let (b, id, how) = (app.book_in(c)?, id(a, "id")?, s(a, "how"));
        let found = one(c, "SELECT job, to_on, to_hours, state FROM moves WHERE id = ?1", [id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<f64>>(2)?, r.get::<_, String>(3)?))
        })?;
        let Some((job, to_on, to_hours, state)) = found else { return Ok(json!({ "gone": true })) };
        if state != "wait" {
            return Ok(bad(vec![json!({ "error": "bad.already", "vars": {}, "id": id })]));
        }
        let j = b.job(job).ok_or(user("error.gone"))?;
        let (on, hours) = match how.as_str() {
            "ok" | "no" => (to_on.as_deref().and_then(calc::day), to_hours),
            "other" => match target(&b, j, a)? {
                Ok(to) => to,
                Err((error, field, vars)) => return Ok(bad(vec![json!({ "error": error, "vars": vars, "field": field, "id": id })])),
            },
            _ => return Err(user("error.failed")),
        };
        let state = if how == "no" { "no" } else { "ok" };
        c.execute(
            "UPDATE moves SET state = ?2, to_on = ?3, to_hours = ?4, decided_by = ?5, decided_at = ?6 WHERE id = ?1",
            (id, state, on.map(|d| d.to_string()), hours, &who.name, now()),
        )?;
        if state == "ok" {
            move_job(c, &b, who, j, on, hours)?;
        } else {
            store::log(c, who, &about(&b, j, "move", id), "returned", &Value::Null, &hours.map_or(json!(on), num))?;
        }
        Ok(json!({ "id": id, "state": state }))
    })
}
