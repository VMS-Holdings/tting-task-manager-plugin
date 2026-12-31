//! Work: made, changed, started, finished, called off. Its parts, times and costs are in `works_parts`.
pub use crate::works_parts::{cost, cost_remove, part, part_remove, part_state, time, time_remove};
use crate::common::{Cx, choice, day_of, id, ids, kept_ids, minor, number, prefs, text};
use crate::requests::PRIORITIES;
use crate::{alerts, assets, files, names, requests, state, story, works_parts};
use chrono::NaiveTime;
use plugin_kit::db;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;

const KINDS: &[&str] = &["reactive", "preventive", "other"];
const OPEN: &[&str] = &["open", "hold", "doing"];

#[derive(Clone, Default)]
pub struct Work {
    pub id: i64,
    version: i64,
    pub number: i64,
    title: String,
    about: String,
    pub status: String,
    priority: String,
    kind: String,
    pub asset: Option<i64>,
    location: Option<i64>,
    assignees: Vec<i64>,
    estimate: Option<i64>,
    start: Option<i64>,
    due: Option<i64>,
    due_time: bool,
    categories: Vec<i64>,
    vendor: Option<i64>,
    started: Option<i64>,
    reason: String,
    diagnosis: String,
    repair: String,
    trouble: String,
}

impl Work {
    pub fn is_open(&self) -> bool {
        OPEN.contains(&self.status.as_str())
    }
}

/// A work that is not deleted.
pub fn load(x: &Cx, id: i64) -> Out<Option<Work>> {
    let sql = "SELECT id, version, number, title, about, status, priority, kind, asset_id, location_id, assignees, estimate, start, due, due_time, categories, vendor_id,
                 started, reason, diagnosis, repair, trouble FROM works WHERE id = ?1 AND deleted IS NULL";
    Ok(db::one(x.c, sql, [id], |r| {
        Ok(Work {
            id: r.get(0)?,
            version: r.get(1)?,
            number: r.get(2)?,
            title: r.get(3)?,
            about: r.get(4)?,
            status: r.get(5)?,
            priority: r.get(6)?,
            kind: r.get(7)?,
            asset: r.get(8)?,
            location: r.get(9)?,
            assignees: kept_ids(&r.get::<_, String>(10)?),
            estimate: r.get(11)?,
            start: r.get(12)?,
            due: r.get(13)?,
            due_time: r.get(14)?,
            categories: kept_ids(&r.get::<_, String>(15)?),
            vendor: r.get(16)?,
            started: r.get(17)?,
            reason: r.get(18)?,
            diagnosis: r.get(19)?,
            repair: r.get(20)?,
            trouble: r.get(21)?,
        })
    })?)
}

pub fn there(x: &Cx, id: i64) -> Out<Work> {
    load(x, id)?.ok_or_else(|| user("error.gone"))
}

fn keep(x: &Cx, w: &Work) -> Out<()> {
    x.c.execute(
        "UPDATE works SET version = version + 1, title = ?2, about = ?3, status = ?4, priority = ?5, kind = ?6, asset_id = ?7, location_id = ?8, assignees = ?9, estimate = ?10, updated = ?11
         WHERE id = ?1",
        (w.id, &w.title, &w.about, &w.status, &w.priority, &w.kind, w.asset, w.location, json!(w.assignees).to_string(), w.estimate, x.now),
    )?;
    x.c.execute(
        "UPDATE works SET start = ?2, due = ?3, due_time = ?4, categories = ?5, vendor_id = ?6, started = ?7, reason = ?8, diagnosis = ?9, repair = ?10, trouble = ?11 WHERE id = ?1",
        (w.id, w.start, w.due, w.due_time, json!(w.categories).to_string(), w.vendor, w.started, &w.reason, &w.diagnosis, &w.repair, &w.trouble),
    )?;
    Ok(())
}

fn moment(a: &Value, key: &str) -> Out<Option<i64>> {
    const YEAR_2200: i64 = 7_258_118_400_000;
    match &a[key] {
        Value::Null => Ok(None),
        v => v.as_i64().filter(|at| (0..YEAR_2200).contains(at)).map(Some).ok_or_else(|| user(format!("bad.{key}"))),
    }
}

fn take_due(a: &Value, w: &mut Work) -> Out<()> {
    if a.get("due").is_some() {
        w.due = moment(a, "due")?;
        w.due_time = false;
    }
    if a.get("due_time").is_some() {
        w.due_time = a["due_time"] == true;
    }
    if !w.due_time {
        w.due = w.due.map(|at| crate::common::moment(day_of(at).and_time(NaiveTime::from_hms_opt(12, 0, 0).unwrap_or_default())));
    }
    w.due_time &= w.due.is_some();
    Ok(())
}

fn take_texts(a: &Value, w: &mut Work) -> Out<()> {
    for (key, field) in [("diagnosis", &mut w.diagnosis), ("repair", &mut w.repair), ("trouble", &mut w.trouble)] {
        if a.get(key).is_some() {
            *field = text(a, key, 4096)?;
        }
    }
    Ok(())
}

fn take(x: &Cx, a: &Value, w: &mut Work) -> Out<()> {
    let given = |key: &str| a.get(key).is_some();
    if given("title") || w.title.is_empty() {
        w.title = text(a, "title", 255)?;
        if w.title.is_empty() {
            return Err(user("bad.title"));
        }
    }
    if given("about") {
        w.about = text(a, "about", 4096)?;
    }
    if given("priority") {
        w.priority = if a["priority"].is_null() { "none".into() } else { choice(a, "priority", PRIORITIES)? };
    }
    if given("kind") {
        w.kind = choice(a, "kind", KINDS)?;
    }
    if given("location") {
        w.location = names::one(x, a, "location", "locations")?;
    }
    if given("asset") {
        let asset = assets::pick(x, a, "asset", w.asset)?;
        if asset != w.asset && w.location.is_none() {
            w.location = assets::location(x, asset)?;
        }
        w.asset = asset;
    }
    if given("assignees") {
        w.assignees = names::many(x, a, "assignees", "people")?;
    }
    if given("categories") {
        w.categories = names::many(x, a, "categories", "categories")?;
    }
    if given("vendor") {
        w.vendor = names::one(x, a, "vendor", "vendors")?;
    }
    if given("estimate") {
        w.estimate = if a["estimate"].is_null() { None } else { Some(a["estimate"].as_i64().filter(|m| (0..=59_940).contains(m)).ok_or_else(|| user("bad.estimate"))?) };
    }
    if given("start") {
        w.start = moment(a, "start")?;
    }
    if given("due") || given("due_time") {
        take_due(a, w)?;
    }
    Ok(())
}

fn shown(x: &Cx, w: &Work) -> Out<Vec<(&'static str, Value, bool)>> {
    Ok(vec![
        ("title", json!(w.title), true),
        ("priority", json!(w.priority), true),
        ("kind", json!(w.kind), true),
        ("asset", json!(assets::name(x, w.asset)?), true),
        ("location", json!(names::word(x, w.location)?), true),
        ("assignees", json!(names::words(x, &w.assignees)?), true),
        ("estimate", json!(w.estimate), true),
        ("start", json!(w.start), true),
        ("due", json!(w.due), true),
        ("categories", json!(names::words(x, &w.categories)?), true),
        ("vendor", json!(names::word(x, w.vendor)?), true),
        ("about", json!(w.about), false),
        ("diagnosis", json!(w.diagnosis), false),
        ("repair", json!(w.repair), false),
        ("trouble", json!(w.trouble), false),
    ])
}

pub fn save(x: &Cx, a: &Value) -> Rpc {
    let Some(id) = a["id"].as_i64() else { return make(x, a, None) };
    let Some(old) = load(x, id)? else { return Ok(json!({ "gone": true })) };
    if let Some(clash) = state::clash(x, a, "work", id, old.version)? {
        return Ok(clash);
    }
    let mut w = old.clone();
    take(x, a, &mut w)?;
    story::tell_changes(x, "work", id, &shown(x, &old)?, &shown(x, &w)?)?;
    keep(x, &w)?;
    if story::set_files(x, "work", id, &a["files"])? {
        story::tell(x, "work", id, "changed", json!({ "field": "files", "from": null, "to": null }))?;
    }
    Ok(json!({ "id": id, "number": w.number }))
}

/// A new work. `request` is the id and number of the request it comes from, `rule` in `a` the id of the reading rule that makes it.
pub fn make(x: &Cx, a: &Value, request: Option<(i64, i64)>) -> Rpc {
    let source = match a["copy"].as_i64() {
        Some(id) => Some(there(x, id)?),
        None => None,
    };
    let mut w = match &source {
        Some(s) => Work { start: None, due: None, due_time: false, started: None, reason: String::new(), diagnosis: String::new(), repair: String::new(), trouble: String::new(), ..s.clone() },
        None => Work { priority: "none".into(), kind: "reactive".into(), ..Work::default() },
    };
    take(x, a, &mut w)?;
    w.status = "open".into();
    w.number = x.number("work")?;
    // The id is the number, for the same reason as with requests.
    w.id = w.number;
    let (rule, alert) = (a["rule"].as_i64(), a["alert"].as_i64());
    let sql = "INSERT INTO works (id, number, title, by_id, alert_id, rule_id, created, updated) VALUES (?1, ?1, ?2, ?3, ?4, ?5, ?6, ?6)";
    let by = prefs(x)?.me.filter(|_| rule.is_none());
    x.c.execute(sql, (w.id, &w.title, by, alert, rule, x.now))?;
    keep(x, &w)?;
    story::set_files(x, "work", w.id, &a["files"])?;
    let (what, data) = match (&source, request) {
        (_, Some((request, number))) => ("made_from_request", json!({ "request": request, "number": number })),
        (Some(s), _) => ("copied", json!({ "work": s.id, "number": s.number })),
        _ if rule.is_some() => ("made_by_rule", json!({})),
        _ => ("made", json!({})),
    };
    story::tell(x, "work", w.id, what, data)?;
    if !a["parts"].is_null() {
        works_parts::add_all(x, w.id, &a["parts"])?;
    } else if let Some(s) = &source {
        works_parts::copy_all(x, s.id, w.id)?;
    }
    if let Some(alert) = alert {
        alerts::join(x, alert, w.id)?;
    }
    Ok(json!({ "id": w.id, "number": w.number }))
}

/// One change for one or many works. A status opens a finished or cancelled work again.
pub fn set(x: &Cx, a: &Value) -> Rpc {
    let status = if a.get("status").is_some() { Some(choice(a, "status", OPEN)?) } else { None };
    for id in ids(&a["ids"]) {
        let old = there(x, id)?;
        let mut w = old.clone();
        let fields: Value = ["priority", "assignees", "due", "due_time"].iter().filter_map(|k| Some((k.to_string(), a.get(*k)?.clone()))).collect();
        take(x, &fields, &mut w)?;
        story::tell_changes(x, "work", id, &shown(x, &old)?, &shown(x, &w)?)?;
        if let Some(status) = status.as_ref().filter(|s| **s != old.status) {
            w.status = status.clone();
            w.reason.clear();
            if status == "doing" && w.started.is_none() {
                w.started = Some(x.now);
            }
        }
        keep(x, &w)?;
        if w.status != old.status {
            story::tell(x, "work", id, "status", json!({ "from": old.status, "to": w.status }))?;
            if !old.is_open() {
                x.c.execute("UPDATE works SET done = NULL, done_by = NULL WHERE id = ?1", [id])?;
                requests::work_changed(x, id, w.number, "open", "")?;
                alerts::work_changed(x, id, "open")?;
            }
        }
    }
    Ok(json!({}))
}

/// Finishes a work once: parts leave the stock, the request is done, the alert waits for good readings, the machine runs again.
pub fn complete(x: &Cx, a: &Value) -> Rpc {
    let mut w = there(x, id(a, "id")?)?;
    if w.status == "done" {
        return Ok(json!({ "id": w.id, "issued": [] }));
    }
    let old = w.clone();
    take_texts(a, &mut w)?;
    story::tell_changes(x, "work", w.id, &shown(x, &old)?, &shown(x, &w)?)?;
    w.status = "done".into();
    w.reason.clear();
    keep(x, &w)?;
    x.c.execute("UPDATE works SET done = ?2, done_by = ?3 WHERE id = ?1", (w.id, x.now, prefs(x)?.me))?;
    let issued = works_parts::issue_all(x, w.id)?;
    story::tell(x, "work", w.id, "completed", json!({ "parts": issued.len() }))?;
    requests::work_changed(x, w.id, w.number, "done", "")?;
    if !old.is_open() {
        // A cancelled work had left its alert.
        alerts::work_changed(x, w.id, "open")?;
    }
    alerts::work_changed(x, w.id, "done")?;
    if let Some(asset) = w.asset.filter(|_| a["up"] == true) {
        assets::run_again(x, asset)?;
    }
    Ok(json!({ "id": w.id, "issued": issued }))
}

/// The three texts that sum a work up.
pub fn write(x: &Cx, a: &Value) -> Rpc {
    let id = id(a, "id")?;
    let Some(old) = load(x, id)? else { return Ok(json!({ "gone": true })) };
    if let Some(clash) = state::clash(x, a, "work", id, old.version)? {
        return Ok(clash);
    }
    let mut w = old.clone();
    take_texts(a, &mut w)?;
    story::tell_changes(x, "work", id, &shown(x, &old)?, &shown(x, &w)?)?;
    keep(x, &w)?;
    Ok(json!({ "id": id }))
}

pub fn cancel(x: &Cx, a: &Value) -> Rpc {
    let mut w = there(x, id(a, "id")?)?;
    let reason = text(a, "reason", 1000)?;
    if w.status == "cancelled" {
        return Ok(json!({ "id": w.id }));
    }
    if w.status == "done" {
        return Err(user("error.work_finished"));
    }
    w.status = "cancelled".into();
    w.reason = reason.clone();
    keep(x, &w)?;
    works_parts::let_go(x, w.id)?;
    let what = if reason.is_empty() { "cancelled_plain" } else { "cancelled" };
    story::tell(x, "work", w.id, what, json!({ "reason": reason }))?;
    requests::work_changed(x, w.id, w.number, "cancelled", &reason)?;
    alerts::work_changed(x, w.id, "cancelled")?;
    Ok(json!({ "id": w.id }))
}

pub fn delete(x: &Cx, a: &Value) -> Rpc {
    for id in ids(&a["ids"]) {
        there(x, id)?;
        remove(x, id)?;
    }
    Ok(json!({}))
}

/// Deletes a work so that it can be restored. Parts that were issued do not come back. Nothing happens when it is deleted already.
pub fn remove(x: &Cx, id: i64) -> Out<()> {
    let Some(w) = load(x, id)? else { return Ok(()) };
    x.c.execute("UPDATE works SET deleted = ?2, version = version + 1, updated = ?2 WHERE id = ?1", (id, x.now))?;
    works_parts::let_go(x, id)?;
    story::tell(x, "work", id, "deleted", json!({}))?;
    requests::work_changed(x, id, w.number, "deleted", &w.reason)?;
    alerts::work_changed(x, id, "deleted")
}

pub fn restore(x: &Cx, a: &Value) -> Rpc {
    for id in ids(&a["ids"]) {
        if x.c.execute("UPDATE works SET deleted = NULL, version = version + 1, updated = ?2 WHERE id = ?1 AND deleted IS NOT NULL", (id, x.now))? == 0 {
            return Err(user("error.gone"));
        }
        let w = there(x, id)?;
        story::tell(x, "work", id, "restored", json!({}))?;
        requests::work_changed(x, id, w.number, "restored", &w.reason)?;
        if w.is_open() {
            alerts::work_changed(x, id, "open")?;
        }
    }
    Ok(json!({}))
}

// ---------- reading ----------
/// Rows for `state`: every work that is not deleted.
pub fn rows(x: &Cx) -> Out<Vec<Value>> {
    rows_of(x, None, &works_parts::Lines::load(x, None)?)
}

fn rows_of(x: &Cx, only: Option<i64>, lines: &works_parts::Lines) -> Out<Vec<Value>> {
    let currency = prefs(x)?.currency;
    let (arts, thumbs) = (assets::arts(x)?, files::thumbs(x, "work")?);
    let numbers: HashMap<i64, i64> = db::all(x.c, "SELECT work_id, number FROM requests WHERE work_id IS NOT NULL", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    let sql = "SELECT id, number, title, about, status, priority, kind, asset_id, location_id, assignees, start, due, due_time, categories, by_id, created, updated, done, sample
               FROM works WHERE deleted IS NULL AND (?1 IS NULL OR id = ?1) ORDER BY created DESC, id DESC";
    Ok(db::all(x.c, sql, [only], |r| {
        let (id, status, asset, due): (i64, String, Option<i64>, Option<i64>) = (r.get(0)?, r.get(4)?, r.get(7)?, r.get(11)?);
        let (ready, clash) = lines.ready(id);
        Ok(json!({
            "id": id, "number": r.get::<_, i64>(1)?, "title": r.get::<_, String>(2)?, "about": r.get::<_, String>(3)?, "priority": r.get::<_, String>(5)?,
            "kind": r.get::<_, String>(6)?, "asset": asset, "location": r.get::<_, Option<i64>>(8)?, "assignees": kept_ids(&r.get::<_, String>(9)?),
            "start": r.get::<_, Option<i64>>(10)?, "due": due, "due_time": r.get::<_, bool>(12)?, "categories": kept_ids(&r.get::<_, String>(13)?),
            "by": r.get::<_, Option<i64>>(14)?, "created": r.get::<_, i64>(15)?, "updated": r.get::<_, i64>(16)?, "done": r.get::<_, Option<i64>>(17)?,
            "late": OPEN.contains(&status.as_str()) && due.is_some_and(|due| due < x.now), "status": status, "ready": ready, "clash": clash,
            "total": number(lines.sums(id, &currency).total(), minor(&currency)), "request_number": numbers.get(&id),
            "art": asset.and_then(|a| arts.get(&a)).map_or("other", String::as_str), "thumb": thumbs.get(&id), "sample": r.get::<_, bool>(18)?,
        }))
    })?)
}

/// How long a work took: from its start, or from when it was made if it has none or one after its end.
pub fn took(start: Option<i64>, created: i64, done: i64) -> i64 {
    done - start.filter(|s| *s <= done).unwrap_or(created)
}

pub fn detail(x: &Cx, id: i64) -> Rpc {
    let lines = works_parts::Lines::load(x, Some(id))?;
    let mut out = rows_of(x, Some(id), &lines)?.pop().ok_or_else(|| user("error.gone"))?;
    let sql = "SELECT w.version, w.estimate, w.vendor_id, w.alert_id, w.rule_id, w.started, w.done_by, w.reason, w.diagnosis, w.repair, w.trouble, w.start, w.created, w.done,
                 (SELECT id FROM requests WHERE work_id = w.id) FROM works w WHERE w.id = ?1";
    let more = x.c.query_row(sql, [id], |r| {
        let (start, created, done): (Option<i64>, i64, Option<i64>) = (r.get(11)?, r.get(12)?, r.get(13)?);
        Ok(json!({
            "version": r.get::<_, i64>(0)?, "estimate": r.get::<_, Option<i64>>(1)?, "vendor": r.get::<_, Option<i64>>(2)?, "alert": r.get::<_, Option<i64>>(3)?,
            "rule": r.get::<_, Option<i64>>(4)?, "started": r.get::<_, Option<i64>>(5)?, "done_by": r.get::<_, Option<i64>>(6)?, "reason": r.get::<_, String>(7)?,
            "diagnosis": r.get::<_, String>(8)?, "repair": r.get::<_, String>(9)?, "trouble": r.get::<_, String>(10)?, "request": r.get::<_, Option<i64>>(14)?,
            "took": done.map(|done| took(start, created, done)),
        }))
    })?;
    state::add(&mut out, more);
    state::add(&mut out, lines.detail(x, id)?);
    state::add(&mut out, json!({ "causes": story::causes(x, None, Some(id))?, "files": files::of(x, "work", id)?, "story": story::of(x, "work", id)? }));
    Ok(out)
}
