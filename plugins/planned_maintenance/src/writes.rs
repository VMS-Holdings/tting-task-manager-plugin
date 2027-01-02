//! Adding, changing and deleting vessels, parts, definitions, stays, comments and settings.
use crate::app::{App, Who};
use crate::book::{Book, Def, Flags, Job, Part};
use crate::calc::{Date, Interval, num, round1};
use crate::db::{one, put_setting, setting};
use crate::rpc::{Out, Rpc, s, user};
use crate::spread::{Shared, new_job, spread};
use crate::store::{self, About, amount, bad, clash, clip, day, id, log, log_changed, set_of};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashSet;

pub const MOST_VESSELS: usize = 100;
pub const MOST_PARTS: usize = 3000;
pub const MOST_DEEP: usize = 8;

fn name_of(set: &Value, had: Option<&str>, most: usize) -> Out<String> {
    let name = if set.get("name").is_some() { clip(&s(set, "name"), most) } else { had.unwrap_or_default().into() };
    if name.is_empty() { Err(user("error.name")) } else { Ok(name) }
}

/// What a field becomes: what the call sets, else what it was.
fn text(set: &Value, key: &str, had: Option<&str>, most: usize) -> String {
    if set.get(key).is_some() { clip(&s(set, key), most) } else { had.unwrap_or_default().into() }
}

fn switch(set: &Value, key: &str, had: bool) -> bool {
    set[key].as_bool().unwrap_or(had)
}

fn one_of(value: String, all: &[&str]) -> Out<String> {
    if all.contains(&value.as_str()) { Ok(value) } else { Err(user("error.failed")) }
}

fn whole(v: &Value) -> Out<Option<i64>> {
    amount(v)?.map(|n| if n.fract() == 0.0 && n <= 1_000_000.0 { Ok(n as i64) } else { Err(user("error.number")) }).transpose()
}

fn below_zero(field: &str) -> Value {
    json!({ "error": "bad.negative", "vars": {}, "field": field })
}

fn gone() -> Rpc {
    Ok(json!({ "gone": true }))
}

// ---------- vessels ----------

pub fn save_vessel(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, who| {
        let (b, set) = (app.book_in(c)?, set_of(a));
        let old = match a["id"].as_i64() {
            Some(id) => match b.vessel(id) {
                Some(v) => Some(v),
                None => return gone(),
            },
            None if b.vessels.len() >= MOST_VESSELS => return Err(user("error.too_many_vessels")),
            None => None,
        };
        let was = old.map_or(json!({}), |v| json!({ "no": v.no, "name": v.name, "kind": v.kind, "team": v.team, "photo": v.photo, "budget": v.budget.map(num) }));
        if let Some(clash) = old.and_then(|v| clash(a, v.rev, &was)) {
            return Ok(clash);
        }
        if set["budget"].as_f64().is_some_and(|n| n < 0.0) {
            return Ok(bad(vec![below_zero("budget")]));
        }
        let name = name_of(set, old.map(|v| v.name.as_str()), 60)?;
        let kind = one_of(text(set, "kind", Some(old.map_or("other", |v| &v.kind)), 20), &["container", "bulk", "tanker", "general", "gas", "car", "passenger", "other"])?;
        let team = text(set, "team", old.map(|v| v.team.as_str()), 60);
        let next = b.vessels.iter().map(|v| v.no).max().unwrap_or(0) + 1;
        let no = whole(&set["no"])?.or(old.map(|v| v.no)).unwrap_or(next);
        let photo = match set.get("photo") {
            Some(v) => v.as_str().filter(|p| p.starts_with("data:image/") && p.len() <= 400_000).map(String::from),
            None => old.and_then(|v| v.photo.clone()),
        };
        let budget = if set.get("budget").is_some() { amount(&set["budget"])? } else { old.and_then(|v| v.budget) };
        c.execute(
            "INSERT INTO vessels (id, no, name, kind, team, photo, budget) VALUES (?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT (id) DO UPDATE SET no = ?2, name = ?3, kind = ?4, team = ?5, photo = ?6, budget = ?7, rev = rev + 1",
            (old.map(|v| v.id), no, &name, &kind, &team, &photo, budget),
        )?;
        let id = old.map_or_else(|| c.last_insert_rowid(), |v| v.id);
        let about = About { target: "vessel", id: Some(id), vessel: Some(id), component: None, name: name.clone(), sample: b.is_sample(Some(id)) };
        match old {
            None => log(c, who, &about, "added", &Value::Null, &Value::Null)?,
            Some(v) => {
                let is = json!({ "no": no, "name": name, "kind": kind, "team": team, "budget": budget.map(num) });
                log_changed(c, who, &about, &was, &is)?;
                if v.photo != photo {
                    log(c, who, &about, "photo", &json!(v.photo.is_some()), &json!(photo.is_some()))?;
                }
            }
        }
        Ok(json!({ "id": id, "rev": old.map_or(1, |v| v.rev + 1) }))
    })
}

/// Deletes one row and everything that hangs from it.
fn delete(app: &App, a: &Value, table: &str, about: impl Fn(&Book, i64) -> Option<About>) -> Rpc {
    let mut files = vec![];
    let out = app.write(a, |c, who| {
        let id = id(a, "id")?;
        let Some(about) = about(&*app.book_in(c)?, id) else { return gone() };
        c.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])?;
        files = store::sweep(c)?;
        log(c, who, &about, "deleted", &Value::Null, &Value::Null)?;
        Ok(json!({ "id": id }))
    });
    app.drop_files(&files);
    out
}

pub fn delete_vessel(app: &App, a: &Value) -> Rpc {
    delete(app, a, "vessels", |b, id| b.vessel(id).map(|v| About { target: "vessel", id: Some(id), vessel: Some(id), component: None, name: v.name.clone(), sample: v.sample }))
}

// ---------- parts ----------

fn about_part(b: &Book, p: &Part) -> About {
    About { target: "part", id: Some(p.id), vessel: p.vessel, component: Some(p.id), name: p.name.clone(), sample: if p.vessel.is_some() { b.is_sample(p.vessel) } else { p.sample } }
}

/// Whether a part may hang below `parent`, with `below` levels under it.
fn may_hang(b: &Book, part: Option<i64>, vessel: Option<i64>, parent: Option<i64>) -> Out<()> {
    let Some(parent) = parent else { return Ok(()) };
    let Some(up) = b.parts.get(&parent).filter(|p| p.vessel == vessel) else { return Err(user("error.gone")) };
    if part.is_some_and(|id| b.line(up.id).any(|p| p.id == id)) {
        return Err(user("error.inside_itself"));
    }
    let top = part.map_or(0, |id| b.line(id).count());
    let height = part.map_or(1, |id| b.with_below(id).iter().map(|p| b.line(*p).count() - top + 1).max().unwrap_or(1));
    if b.line(up.id).count() + height > MOST_DEEP { Err(user("error.too_deep")) } else { Ok(()) }
}

pub fn save_part(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, who| {
        let (b, set) = (app.book_in(c)?, set_of(a));
        let old = match a["id"].as_i64() {
            Some(id) => match b.parts.get(&id) {
                Some(p) => Some(p),
                None => return gone(),
            },
            None => None,
        };
        let row = |p: &Part| {
            json!({ "parent": p.parent, "name": p.name, "fleet_id": p.fleet_id, "critical": p.critical, "class": p.class, "class_code": p.class_code, "location": p.location, "maker": p.maker,
                "serial": p.serial, "condition": p.condition, "condition_on": p.condition_on, "counter": p.counter, "ord": p.ord })
        };
        if let Some(clash) = old.and_then(|p| clash(a, p.rev, &row(p))) {
            return Ok(clash);
        }
        let vessel = old.map_or(set["vessel"].as_i64(), |p| p.vessel);
        if vessel.is_some_and(|v| b.vessel(v).is_none()) {
            return Err(user("error.gone"));
        }
        if old.is_none() && b.parts.values().filter(|p| p.vessel == vessel).count() >= MOST_PARTS {
            return Err(user("error.too_many_parts"));
        }
        let name = name_of(set, old.map(|p| p.name.as_str()), 120)?;
        let parent = if set.get("parent").is_some() { set["parent"].as_i64() } else { old.and_then(|p| p.parent) };
        if old.is_none_or(|p| p.parent != parent) {
            may_hang(&b, old.map(|p| p.id), vessel, parent)?;
        }
        let fleet = if set.get("fleet_id").is_some() { set["fleet_id"].as_i64() } else { old.and_then(|p| p.fleet_id) }.filter(|_| vessel.is_some());
        if fleet.is_some_and(|f| b.parts.get(&f).is_none_or(|p| p.vessel.is_some())) {
            return Err(user("error.gone"));
        }
        let last = b.children(vessel, parent).iter().map(|p| b.parts[p].ord + 1).max().unwrap_or(0);
        let ord = set["ord"].as_i64().or(old.filter(|p| p.parent == parent).map(|p| p.ord)).unwrap_or(last);
        let (critical, class, counter) = (switch(set, "critical", old.is_some_and(|p| p.critical)), switch(set, "class", old.is_some_and(|p| p.class)), switch(set, "counter", old.is_some_and(|p| p.counter)));
        let field = |key: &str, had: fn(&Part) -> &String, most: usize| text(set, key, old.map(|p| had(p).as_str()), most);
        let (code, location, maker, serial) = (field("class_code", |p| &p.class_code, 60), field("location", |p| &p.location, 120), field("maker", |p| &p.maker, 120), field("serial", |p| &p.serial, 120));
        c.execute(
            "INSERT INTO components (id, vessel, parent, name, ord, fleet_id, critical, class, class_code, location, maker, serial, counter) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
             ON CONFLICT (id) DO UPDATE SET parent = ?3, name = ?4, ord = ?5, fleet_id = ?6, critical = ?7, class = ?8, class_code = ?9, location = ?10, maker = ?11, serial = ?12, counter = ?13, rev = rev + 1",
            rusqlite::params![old.map(|p| p.id), vessel, parent, name, ord, fleet, critical, class, code, location, maker, serial, counter],
        )?;
        let id = old.map_or_else(|| c.last_insert_rowid(), |p| p.id);
        let about = About { target: "part", id: Some(id), vessel, component: Some(id), name: name.clone(), sample: old.map_or(b.is_sample(vessel), |p| about_part(&b, p).sample) };
        if let Some(line) = put_condition(c, who, &b, old, set, &about)? {
            return Ok(bad(vec![line]));
        }
        let called = |id: Option<i64>| json!(id.and_then(|id| b.parts.get(&id)).map(|p| &p.name));
        let told = |name: &str, parent, fleet, critical, class, code: &str, location: &str, maker: &str, serial: &str, counter| {
            json!({ "name": name, "parent": called(parent), "fleet": called(fleet), "critical": critical, "class": class, "class_code": code, "location": location, "maker": maker, "serial": serial, "counter": counter })
        };
        match old {
            None => log(c, who, &about, "added", &Value::Null, &Value::Null)?,
            Some(p) => {
                let was = told(&p.name, p.parent, p.fleet_id, p.critical, p.class, &p.class_code, &p.location, &p.maker, &p.serial, p.counter);
                log_changed(c, who, &about, &was, &told(&name, parent, fleet, critical, class, &code, &location, &maker, &serial, counter))?;
            }
        }
        Ok(json!({ "id": id, "rev": old.map_or(1, |p| p.rev + 1) }))
    })
}

fn put_condition(c: &Connection, who: &Who, b: &Book, old: Option<&Part>, set: &Value, about: &About) -> Out<Option<Value>> {
    if about.vessel.is_none() || set.get("condition").is_none() && set.get("condition_on").is_none() {
        return Ok(None);
    }
    let (was, since) = old.map_or(("", None), |p| (p.condition.as_str(), p.condition_on));
    let is = one_of(text(set, "condition", Some(was), 10), &["", "good", "fair", "bad"])?;
    let on = day(&set["condition_on"])?.unwrap_or(b.today);
    if on > b.today {
        return Ok(Some(json!({ "error": "bad.future", "vars": {}, "field": "condition_on" })));
    }
    if is == was && (is.is_empty() || set.get("condition_on").is_none() || since == Some(on)) {
        return Ok(None);
    }
    // Setting the day of the same state moves it; another state is a new line.
    if is == was {
        c.execute("DELETE FROM conditions WHERE id = (SELECT id FROM conditions WHERE component = ?1 ORDER BY day DESC, id DESC LIMIT 1)", [about.id])?;
    }
    c.execute("INSERT INTO conditions (component, day, condition, at) VALUES (?1,?2,?3,?4)", (about.id, on.to_string(), &is, store::now()))?;
    if is != was && old.is_some() {
        log(c, who, about, "condition", &json!(was), &json!(is))?;
    }
    Ok(None)
}

pub fn move_part(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, who| {
        let b = app.book_in(c)?;
        let Some(p) = b.parts.get(&id(a, "id")?) else { return gone() };
        let parent = a["parent"].as_i64();
        may_hang(&b, Some(p.id), p.vessel, parent)?;
        let mut row: Vec<i64> = b.children(p.vessel, parent).iter().copied().filter(|x| *x != p.id).collect();
        let at = a["before"].as_i64().and_then(|x| row.iter().position(|y| *y == x)).unwrap_or(row.len());
        row.insert(at, p.id);
        for (ord, id) in row.iter().enumerate() {
            c.execute("UPDATE components SET ord = ?2 WHERE id = ?1", (id, ord as i64))?;
        }
        c.execute("UPDATE components SET parent = ?2, rev = rev + 1 WHERE id = ?1", (p.id, parent))?;
        let called = |id: Option<i64>| json!(id.and_then(|id| b.parts.get(&id)).map(|p| &p.name));
        if p.parent != parent {
            log(c, who, &about_part(&b, p), "parent", &called(p.parent), &called(parent))?;
        } else {
            let place = |id: i64, list: &[i64]| json!(list.iter().position(|x| *x == id).map(|i| i + 1));
            let (was, is) = (place(p.id, b.children(p.vessel, parent)), place(p.id, &row));
            if was != is {
                log(c, who, &about_part(&b, p), "order", &was, &is)?;
            }
        }
        Ok(json!({ "id": p.id }))
    })
}

/// The parts below that are not marked like this one.
pub fn unlike(b: &Book, part: i64) -> Out<Vec<i64>> {
    let p = b.parts.get(&part).ok_or(user("error.gone"))?;
    Ok(b.tree(p.vessel, Some(part)).iter().filter(|x| (x.critical, x.class) != (p.critical, p.class)).map(|x| x.id).collect())
}

pub fn spread_flags(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, who| {
        let b = app.book_in(c)?;
        let Some(p) = b.parts.get(&id(a, "id")?) else { return gone() };
        let some = unlike(&b, p.id)?;
        for x in some.iter().map(|x| &b.parts[x]) {
            c.execute("UPDATE components SET critical = ?2, class = ?3, rev = rev + 1 WHERE id = ?1", (x.id, p.critical, p.class))?;
            log_changed(c, who, &about_part(&b, x), &json!({ "critical": x.critical, "class": x.class }), &json!({ "critical": p.critical, "class": p.class }))?;
        }
        Ok(json!({ "n": some.len() }))
    })
}

pub fn delete_part(app: &App, a: &Value) -> Rpc {
    delete(app, a, "components", |b, id| b.parts.get(&id).map(|p| about_part(b, p)))
}

// ---------- definitions ----------

struct Draft {
    component: i64,
    name: String,
    rank: Option<i64>,
    by: String,
    timing: String,
    start: Option<Date>,
    warn_n: f64,
    warn_unit: String,
    code: String,
    staff: Option<i64>,
    minutes: i64,
    cost: Option<f64>,
    description: String,
    checklist: Vec<String>,
    parts: Value,
    intervals: Vec<Interval>,
    flags: Flags,
}

/// Reads the fields of a definition. The inner error is a field that cannot be saved.
fn draft(b: &Book, old: Option<&Def>, set: &Value) -> Out<Result<Draft, Value>> {
    let has = |key: &str| set.get(key).is_some();
    if let Some(field) = ["cost", "minutes", "staff", "warn_n"].into_iter().find(|k| set[*k].as_f64().is_some_and(|n| n < 0.0)) {
        return Ok(Err(below_zero(field)));
    }
    let component = set["component"].as_i64().or(old.map(|d| d.component)).ok_or(user("error.gone"))?;
    let rank = if has("rank") { set["rank"].as_i64() } else { old.and_then(|d| d.rank) };
    if rank.is_some_and(|r| b.ranks.iter().all(|x| x.id != r)) {
        return Err(user("error.failed"));
    }
    let lines = |v: &Value| v.as_array().into_iter().flatten().filter_map(Value::as_str).map(|t| clip(t, 200)).filter(|t| !t.is_empty()).take(50).collect();
    let need = |v: &Value| {
        let name = Some(clip(&s(v, "name"), 120)).filter(|n| !n.is_empty())?;
        Some(json!({ "name": name, "n": v["n"].as_f64().filter(|n| *n > 0.0).map_or(json!(1), num), "unit": clip(&s(v, "unit"), 20) }))
    };
    let had = old.map_or(Flags::default(), |d| d.flags);
    // Both `flags: { critical }` and `critical` are taken.
    let flag = |key: &str| set["flags"][key].as_bool().or(set[key].as_bool()).unwrap_or(had.has(key));
    Ok(Ok(Draft {
        component,
        name: name_of(set, old.map(|d| d.name.as_str()), 120)?,
        rank,
        by: one_of(text(set, "by", Some(old.map_or("crew", |d| &d.by)), 10), &["crew", "vendor"])?,
        timing: one_of(text(set, "timing", Some(old.map_or("any", |d| &d.timing)), 10), &["any", "sea", "port", "dock"])?,
        start: if has("start_on") { day(&set["start_on"])? } else { old.and_then(|d| d.start) },
        warn_n: amount(&set["warn_n"])?.filter(|n| *n <= 100_000.0).map(round1).or(old.map(|d| d.warn_n)).unwrap_or(7.0),
        warn_unit: one_of(text(set, "warn_unit", Some(old.map_or("day", |d| &d.warn_unit)), 10), &["day", "week", "month", "hour"])?,
        code: text(set, "code", old.map(|d| d.code.as_str()), 60),
        staff: if has("staff") { whole(&set["staff"])? } else { old.and_then(|d| d.staff) },
        minutes: whole(&set["minutes"])?.or(old.map(|d| d.minutes)).unwrap_or(0),
        cost: if has("cost") { amount(&set["cost"])? } else { old.and_then(|d| d.cost) },
        description: text(set, "description", old.map(|d| d.description.as_str()), 4000),
        checklist: if has("checklist") { lines(&set["checklist"]) } else { old.map(|d| d.checklist.clone()).unwrap_or_default() },
        parts: if has("parts") { json!(set["parts"].as_array().into_iter().flatten().filter_map(need).take(50).collect::<Vec<_>>()) } else { old.map_or(json!([]), |d| d.parts.clone()) },
        intervals: if has("intervals") { Interval::list(&set["intervals"]).ok_or(user("error.intervals"))? } else { old.map(|d| d.intervals.clone()).unwrap_or_default() },
        flags: Flags { critical: flag("critical"), class: flag("class"), safety: flag("safety"), env: flag("env"), approval: flag("approval") },
    }))
}

fn keep_def(c: &Connection, id: Option<i64>, d: &Draft, batch: Option<&str>) -> Out<i64> {
    c.execute(
        "INSERT INTO definitions (id, component, name, rank, by, timing, start_on, warn_n, warn_unit, code, staff, minutes, cost, description, checklist, parts, intervals, critical, class, safety, env, approval, batch)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23)
         ON CONFLICT (id) DO UPDATE SET component = ?2, name = ?3, rank = ?4, by = ?5, timing = ?6, start_on = ?7, warn_n = ?8, warn_unit = ?9, code = ?10, staff = ?11, minutes = ?12, cost = ?13,
            description = ?14, checklist = ?15, parts = ?16, intervals = ?17, critical = ?18, class = ?19, safety = ?20, env = ?21, approval = ?22, rev = rev + 1",
        rusqlite::params![
            id, d.component, d.name, d.rank, d.by, d.timing, d.start.map(|d| d.to_string()), d.warn_n, d.warn_unit, d.code, d.staff, d.minutes, d.cost, d.description, json!(d.checklist).to_string(),
            d.parts.to_string(), json!(d.intervals.iter().map(Interval::json).collect::<Vec<_>>()).to_string(), d.flags.critical, d.flags.class, d.flags.safety, d.flags.env, d.flags.approval, batch
        ],
    )?;
    Ok(id.unwrap_or_else(|| c.last_insert_rowid()))
}

/// A definition as a sheet gives it.
pub fn put_def(c: &Connection, b: &Book, old: Option<&Def>, set: &Value, batch: Option<&str>) -> Out<Result<i64, Value>> {
    Ok(match draft(b, old, set)? {
        Ok(d) => Ok(keep_def(c, old.map(|d| d.id), &d, batch)?),
        Err(line) => Err(line),
    })
}

/// How the list of changes tells a definition.
fn told(b: &Book, d: &Draft) -> Value {
    let mut out = json!({
        "name": d.name, "component": b.parts.get(&d.component).map(|p| &p.name), "rank": b.rank_name(d.rank), "by": d.by, "timing": d.timing, "start_on": d.start,
        "warn": format!("{} {}", num(d.warn_n), d.warn_unit), "code": d.code, "staff": d.staff, "minutes": d.minutes, "cost": d.cost.map(num), "description": d.description, "checklist": d.checklist,
        "parts": d.parts, "intervals": d.intervals.iter().map(Interval::json).collect::<Vec<_>>(),
    });
    out.as_object_mut().zip(d.flags.json().as_object().cloned()).into_iter().for_each(|(o, f)| o.extend(f));
    out
}

pub fn save_def(app: &App, a: &Value) -> Rpc {
    let mut files = vec![];
    let out = app.write(a, |c, who| {
        let (b, set) = (app.book_in(c)?, set_of(a));
        let old = match a["id"].as_i64() {
            Some(id) => match b.defs.get(&id) {
                Some(d) => Some(d),
                None => return gone(),
            },
            None => None,
        };
        let row = old.map(|d| crate::queries::def_row(&b, d, &Default::default()));
        if let Some(clash) = old.zip(row).and_then(|(d, row)| clash(a, d.rev, &row)) {
            return Ok(clash);
        }
        let d = match draft(&b, old, set)? {
            Ok(d) => d,
            Err(line) => return Ok(bad(vec![line])),
        };
        let vessel = b.parts.get(&d.component).ok_or(user("error.gone"))?.vessel;
        if old.is_some_and(|o| b.parts[&o.component].vessel != vessel) {
            return Err(user("error.failed"));
        }
        let id = keep_def(c, old.map(|d| d.id), &d, None)?;
        let sample = old.map_or(b.is_sample(vessel), |o| o.sample);
        let about = About { target: "def", id: Some(id), vessel, component: Some(d.component), name: d.name.clone(), sample };
        match old {
            None => log(c, who, &about, "added", &Value::Null, &Value::Null)?,
            Some(o) => {
                // What it was, read the same way as what it is.
                if let Ok(was) = draft(&b, Some(o), &json!({}))? {
                    log_changed(c, who, &about, &told(&b, &was), &told(&b, &d))?;
                }
                let days = |list: &[Interval]| list.iter().filter_map(|i| if let Interval::Once(on) = i { Some(*on) } else { None }).collect::<HashSet<_>>();
                if !days(&d.intervals).is_subset(&days(&o.intervals)) {
                    // `base_due` marks a single day as used up. A new day has not been.
                    c.execute("UPDATE jobs SET base_due = NULL WHERE definition = ?1", [id])?;
                }
                if vessel.is_some() && o.component != d.component {
                    c.execute("UPDATE jobs SET component = ?2, rev = rev + 1 WHERE definition = ?1", (id, d.component))?;
                }
            }
        }
        let mut out = json!({ "added": 0, "skipped": 0, "removed": 0 });
        // `vessels` sits beside `set` or in it.
        let given = if set["vessels"].is_array() { &set["vessels"] } else { &a["vessels"] };
        let on: HashSet<i64> = b.jobs.iter().filter(|j| Some(j.def) == a["id"].as_i64()).map(|j| j.vessel).collect();
        let moved = json!(on.iter().map(|v| json!({ "vessel": v })).collect::<Vec<_>>());
        let vessels = if old.is_some_and(|o| o.component != d.component) && !given.is_array() { &moved } else { given };
        if vessel.is_none() && vessels.is_array() {
            out = spread(c, &b, who, &Shared { def: id, name: &d.name, part: d.component, intervals: &d.intervals }, vessels)?;
            files = store::sweep(c)?;
        } else if vessel.is_some() && old.is_none() {
            new_job(c, &b, id, d.component, None, b.hours_now(d.component), None)?;
            out["added"] = json!(1);
        }
        (out["id"], out["rev"]) = (json!(id), json!(old.map_or(1, |o| o.rev + 1)));
        Ok(out)
    });
    app.drop_files(&files);
    out
}

pub fn delete_def(app: &App, a: &Value) -> Rpc {
    delete(app, a, "definitions", |b, id| {
        let d = b.defs.get(&id)?;
        let vessel = b.parts[&d.component].vessel;
        Some(About { target: "def", id: Some(id), vessel, component: Some(d.component), name: d.name.clone(), sample: d.sample || b.is_sample(vessel) })
    })
}

// ---------- jobs ----------

fn about_job(b: &Book, j: &Job) -> About {
    About { target: "job", id: Some(j.id), vessel: Some(j.vessel), component: Some(j.part), name: b.defs[&j.def].name.clone(), sample: b.is_sample(Some(j.vessel)) }
}

pub fn save_job(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, who| {
        let (b, set) = (app.book_in(c)?, set_of(a));
        let Some(j) = b.job(id(a, "id")?) else { return gone() };
        let row = |start: Option<Date>, on: Option<Date>, hours: Option<f64>, vendor: &str, visit: Option<Date>, days: Option<i64>, ok: bool| {
            json!({ "start_on": start, "last_on": on, "last_hours": hours.map(num), "vendor": vendor, "visit_on": visit, "visit_days": days, "visit_ok": ok })
        };
        let was = row(j.start_on, j.base.on, j.base.hours, &j.vendor, j.visit_on, j.visit_days, j.visit_ok);
        if let Some(clash) = clash(a, j.rev, &was) {
            return Ok(clash);
        }
        let has = |key: &str| set.get(key).is_some();
        let on = if has("last_on") { day(&set["last_on"])? } else { j.base.on };
        let hours = if has("last_hours") { crate::hours::wanted(&set["last_hours"])? } else { j.base.hours };
        let wrong = |error: &str, field: &str| Ok(bad(vec![json!({ "error": error, "vars": {}, "field": field, "id": j.id })]));
        if on.is_some_and(|d| d > b.today) {
            return wrong("bad.future", "last_on");
        }
        if let Some((error, vars)) = hours.and_then(crate::hours::out_of_range) {
            return Ok(bad(vec![json!({ "error": error, "vars": vars, "field": "last_hours", "id": j.id })]));
        }
        if set["visit_days"].as_f64().is_some_and(|n| n < 0.0) {
            return wrong("bad.negative", "visit_days");
        }
        // The last finish tells when it was last done. Only before the first one can a person tell it.
        let told = "SELECT 1 FROM completions WHERE job = ?1 AND approval <> 'back' AND NOT late_entry";
        if (on, hours) != (j.base.on, j.base.hours) && one(c, told, [j.id], |_| Ok(()))?.is_some() {
            return wrong("bad.already", "last_on");
        }
        let start = if has("start_on") { day(&set["start_on"])? } else { j.start_on };
        let vendor = text(set, "vendor", Some(&j.vendor), 120);
        let visit = if has("visit_on") { day(&set["visit_on"])? } else { j.visit_on };
        let days = if has("visit_days") { whole(&set["visit_days"])? } else { j.visit_days };
        let ok = switch(set, "visit_ok", j.visit_ok);
        c.execute(
            "UPDATE jobs SET start_on = ?2, base_on = ?3, base_hours = ?4, vendor = ?5, visit_on = ?6, visit_days = ?7, visit_ok = ?8, rev = rev + 1 WHERE id = ?1",
            (j.id, start.map(|d| d.to_string()), on.map(|d| d.to_string()), hours.filter(|_| on.is_some()), &vendor, visit.map(|d| d.to_string()), days, ok),
        )?;
        log_changed(c, who, &about_job(&b, j), &was, &row(start, on, hours, &vendor, visit, days, ok))?;
        Ok(json!({ "id": j.id, "rev": j.rev + 1 }))
    })
}

pub fn delete_job(app: &App, a: &Value) -> Rpc {
    delete(app, a, "jobs", |b, id| b.job(id).map(|j| about_job(b, j)))
}

// ---------- stays and comments ----------

fn about_stay(b: &Book, id: i64, vessel: i64, place: &str) -> About {
    let name = b.vessel(vessel).map_or("", |v| &v.name);
    About { target: "stay", id: Some(id), vessel: Some(vessel), component: None, name: if place.is_empty() { name.into() } else { place.into() }, sample: b.is_sample(Some(vessel)) }
}

pub fn save_stay(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, who| {
        let (b, set) = (app.book_in(c)?, set_of(a));
        let old = a["id"].as_i64().map(|id| b.stays.iter().find_map(|(v, list)| Some((*v, list.iter().find(|s| s.id == id)?))));
        let old = match old {
            Some(None) => return gone(),
            found => found.flatten(),
        };
        let vessel = set["vessel"].as_i64().or(old.map(|o| o.0)).filter(|v| b.vessel(*v).is_some()).ok_or(user("error.gone"))?;
        let kind = one_of(text(set, "kind", Some(old.map_or("call", |o| &o.1.kind)), 10), &["dock", "call"])?;
        let place = text(set, "place", old.map(|o| o.1.place.as_str()), 120);
        let start = day(&set["start_on"])?.or(old.map(|o| o.1.start)).ok_or(user("error.date"))?;
        let end = day(&set["end_on"])?.or(old.map(|o| o.1.end)).unwrap_or(start);
        if end < start {
            return Ok(bad(vec![json!({ "error": "bad.stay_order", "vars": {}, "field": "end_on" })]));
        }
        c.execute(
            "INSERT INTO stays (id, vessel, kind, place, start_on, end_on) VALUES (?1,?2,?3,?4,?5,?6) ON CONFLICT (id) DO UPDATE SET vessel = ?2, kind = ?3, place = ?4, start_on = ?5, end_on = ?6",
            (old.map(|o| o.1.id), vessel, &kind, &place, start.to_string(), end.to_string()),
        )?;
        let id = old.map_or_else(|| c.last_insert_rowid(), |o| o.1.id);
        let about = about_stay(&b, id, vessel, &place);
        match old {
            None => log(c, who, &about, "added", &Value::Null, &Value::Null)?,
            Some((v, o)) => {
                let was = json!({ "name": b.vessel(v).map(|v| &v.name), "kind": o.kind, "place": o.place, "start_on": o.start, "end_on": o.end });
                log_changed(c, who, &about, &was, &json!({ "name": b.vessel(vessel).map(|v| &v.name), "kind": kind, "place": place, "start_on": start, "end_on": end }))?;
            }
        }
        Ok(json!({ "id": id }))
    })
}

pub fn delete_stay(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, who| {
        let (b, id) = (app.book_in(c)?, id(a, "id")?);
        let Some((v, s)) = b.stays.iter().find_map(|(v, list)| Some((*v, list.iter().find(|s| s.id == id)?))) else { return gone() };
        c.execute("DELETE FROM stays WHERE id = ?1", [id])?;
        log(c, who, &about_stay(&b, id, v, &s.place), "deleted", &Value::Null, &Value::Null)?;
        Ok(json!({ "removed": { "id": id, "vessel": v, "kind": s.kind, "place": s.place, "start_on": s.start, "end_on": s.end } }))
    })
}

/// What a delete gave back, with or without its wrapping.
fn removed(a: &Value) -> &Value {
    if a["removed"].is_object() { &a["removed"] } else { a }
}

pub fn restore_stay(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, who| {
        let (b, r) = (app.book_in(c)?, removed(a));
        let (id, vessel) = (id(r, "id")?, id(r, "vessel")?);
        let (Some(start), Some(end)) = (day(&r["start_on"])?, day(&r["end_on"])?) else { return Err(user("error.date")) };
        if b.vessel(vessel).is_none() || end < start {
            return Err(user("error.gone"));
        }
        let kind = one_of(s(r, "kind"), &["dock", "call"])?;
        let place = clip(&s(r, "place"), 120);
        c.execute("INSERT OR IGNORE INTO stays (id, vessel, kind, place, start_on, end_on) VALUES (?1,?2,?3,?4,?5,?6)", (id, vessel, kind, &place, start.to_string(), end.to_string()))?;
        log(c, who, &about_stay(&b, id, vessel, &place), "added", &Value::Null, &Value::Null)?;
        Ok(json!({ "id": id }))
    })
}

pub fn add_comment(app: &App, a: &Value) -> Rpc {
    let text = clip(&s(a, "text"), 2000);
    if text.is_empty() {
        return Err(user("error.nothing"));
    }
    app.write(a, |c, who| {
        let b = app.book_in(c)?;
        let Some(j) = b.job(id(a, "job")?) else { return gone() };
        c.execute("INSERT INTO comments (job, by, at, text) VALUES (?1,?2,?3,?4)", (j.id, &who.name, store::now(), &text))?;
        let id = c.last_insert_rowid();
        log(c, who, &About { target: "comment", id: Some(id), ..about_job(&b, j) }, "text", &Value::Null, &json!(text))?;
        Ok(json!({ "id": id }))
    })
}

pub fn delete_comment(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, who| {
        let (b, id) = (app.book_in(c)?, id(a, "id")?);
        let row = one(c, "SELECT job, by, at, text FROM comments WHERE id = ?1", [id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?)))?;
        let Some((job, by, at, text)) = row else { return gone() };
        c.execute("DELETE FROM comments WHERE id = ?1", [id])?;
        let j = b.job(job).ok_or(user("error.gone"))?;
        log(c, who, &About { target: "comment", id: Some(id), ..about_job(&b, j) }, "text", &json!(text), &Value::Null)?;
        Ok(json!({ "removed": { "id": id, "job": job, "by": by, "at": at, "text": text } }))
    })
}

pub fn restore_comment(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, who| {
        let (b, r) = (app.book_in(c)?, removed(a));
        let (id, text) = (id(r, "id")?, clip(&s(r, "text"), 2000));
        let j = b.job(store::id(r, "job")?).ok_or(user("error.gone"))?;
        c.execute("INSERT OR IGNORE INTO comments (id, job, by, at, text) VALUES (?1,?2,?3,?4,?5)", (id, j.id, clip(&s(r, "by"), 60), r["at"].as_i64().unwrap_or_else(store::now), &text))?;
        log(c, who, &About { target: "comment", id: Some(id), ..about_job(&b, j) }, "text", &Value::Null, &json!(text))?;
        Ok(json!({ "id": id }))
    })
}

// ---------- settings ----------

fn about_settings() -> About {
    About { target: "settings", ..About::default() }
}

pub fn save_settings(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, who| {
        let (b, set) = (app.book_in(c)?, set_of(a));
        let mut kept = setting(c, "settings")?;
        if !kept.is_object() {
            kept = json!({});
        }
        for (key, value) in set.as_object().into_iter().flatten() {
            kept[key] = match key.as_str() {
                "me" => json!(clip(value.as_str().unwrap_or_default(), 60)),
                "approve_moves" | "notify" => json!(value.as_bool().ok_or(user("error.failed"))?),
                "max_moves" if value.is_null() => Value::Null,
                "max_moves" => json!(whole(value)?),
                "currency" => json!(value.as_str().filter(|t| t.len() == 3 && t.bytes().all(|x| x.is_ascii_uppercase())).ok_or(user("error.failed"))?),
                "notify_at" => json!(value.as_str().filter(|t| chrono::NaiveTime::parse_from_str(t, "%H:%M").is_ok() && t.len() == 5).ok_or(user("error.date"))?),
                _ => continue,
            };
        }
        put_setting(c, "settings", &kept)?;
        let is = crate::book::Settings::read(c, &app.env())?.json();
        log_changed(c, who, &about_settings(), &b.settings.json(), &is)?;
        Ok(json!({}))
    })
}

/// Saves a whole list in its order. What is not in it any more is deleted, unless it is in use.
fn save_list(app: &App, a: &Value, table: &str, used: &str, error: &'static str) -> Rpc {
    app.write(a, |c, who| {
        let b = app.book_in(c)?;
        let names = |ranks: bool| if ranks { b.ranks.iter().map(|r| (r.id, r.name.clone())).collect::<Vec<_>>() } else { b.depts.clone() };
        let had = names(table == "ranks");
        let rows: Vec<&Value> = a["rows"].as_array().ok_or(user("error.failed"))?.iter().collect();
        let kept: HashSet<i64> = rows.iter().filter_map(|r| r["id"].as_i64()).collect();
        for (id, _) in had.iter().filter(|(id, _)| !kept.contains(id)) {
            if one(c, &format!("SELECT 1 FROM {used} LIMIT 1"), [id], |_| Ok(()))?.is_some() {
                return Err(user(error));
            }
            c.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])?;
        }
        for (ord, r) in rows.iter().enumerate() {
            let name = clip(&s(r, "name"), 60);
            let old = r["id"].as_i64().and_then(|id| had.iter().find(|(x, _)| *x == id));
            if name.is_empty() {
                return Err(user("error.name"));
            }
            let id = match old {
                Some((id, was)) => {
                    // A name nobody touched stays empty, so that it follows the language.
                    if *was != name {
                        c.execute(&format!("UPDATE {table} SET name = ?2 WHERE id = ?1"), (id, &name))?;
                    }
                    *id
                }
                None if table == "ranks" => {
                    c.execute("INSERT INTO ranks (abbr, name) VALUES ('', ?1)", [&name])?;
                    c.last_insert_rowid()
                }
                None => {
                    c.execute("INSERT INTO depts (name) VALUES (?1)", [&name])?;
                    c.last_insert_rowid()
                }
            };
            c.execute(&format!("UPDATE {table} SET ord = ?2 WHERE id = ?1"), (id, ord as i64))?;
            if table == "ranks" {
                let abbr = Some(clip(&s(r, "abbr"), 6)).filter(|t| !t.is_empty()).unwrap_or_else(|| clip(&name, 3));
                let dept = r["dept"].as_i64().filter(|d| b.depts.iter().any(|x| x.0 == *d));
                c.execute("UPDATE ranks SET abbr = ?2, dept = ?3 WHERE id = ?1", (id, abbr, dept))?;
            }
        }
        let listed = |names: Vec<String>| json!(names);
        let was = listed(had.iter().map(|x| x.1.clone()).collect());
        let is = listed(rows.iter().map(|r| clip(&s(r, "name"), 60)).collect());
        if was != is {
            log(c, who, &about_settings(), table, &was, &is)?;
        }
        Ok(json!({}))
    })
}

pub fn save_ranks(app: &App, a: &Value) -> Rpc {
    save_list(app, a, "ranks", "definitions WHERE rank = ?1", "error.rank_used")
}

pub fn save_depts(app: &App, a: &Value) -> Rpc {
    save_list(app, a, "depts", "ranks WHERE dept = ?1", "error.dept_used")
}

/// Where the person was. Nobody else has to hear of it.
pub fn save_view(app: &App, a: &Value) -> Rpc {
    put_setting(&app.db()?, "view", &a["view"])?;
    Ok(json!({}))
}

impl App {
    /// Files whose owners are gone for good.
    pub fn drop_files(&self, paths: &[String]) {
        let data = self.env().data;
        for path in paths {
            let _ = std::fs::remove_file(data.join(path));
        }
    }

    /// A copied definition gets its own copy of each file, since deleting one deletes its file.
    pub fn copy_file(&self, c: &Connection, path: &str, stem: &str, name: &str, size: i64, def: i64) -> Out<()> {
        let to = std::path::Path::new(path).with_file_name(stem).with_extension(std::path::Path::new(path).extension().unwrap_or_default());
        let data = self.env().data;
        if std::fs::copy(data.join(path), data.join(&to)).is_ok() {
            c.execute("INSERT INTO files (owner, owner_id, name, size, path, at) VALUES ('definition', ?1, ?2, ?3, ?4, ?5)", (def, name, size, to.to_string_lossy(), store::now()))?;
        }
        Ok(())
    }
}
