//! One definition on many vessels, parts copied from another vessel, and rows read from a sheet: whatever makes jobs in numbers.
use crate::app::{App, Who};
use crate::book::{Book, Part, only_hours};
use crate::calc::{Date, Interval};
use crate::db::all;
use crate::queries::done_count;
use crate::rpc::{Out, Rpc, s, user};
use crate::store::{self, About, clip, day, id, ids};
use crate::writes::{self, MOST_DEEP, MOST_PARTS};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

fn plain(name: &str) -> String {
    name.trim().to_lowercase()
}

/// The parts of each vessel that a shared part stands for: linked to it, or else of the same name.
pub fn matches(b: &Book, fleet: i64) -> HashMap<i64, Vec<i64>> {
    let Some(shared) = b.parts.get(&fleet) else { return HashMap::new() };
    let name = plain(&shared.name);
    let mut linked: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut named: HashMap<i64, Vec<i64>> = HashMap::new();
    for p in b.parts.values() {
        let Some(v) = p.vessel else { continue };
        if p.fleet_id == Some(fleet) {
            linked.entry(v).or_default().push(p.id);
        } else if plain(&p.name) == name {
            named.entry(v).or_default().push(p.id);
        }
    }
    for (v, parts) in named {
        linked.entry(v).or_insert(parts);
    }
    linked.values_mut().for_each(|parts| parts.sort_unstable());
    linked
}

// ---------- one definition on many vessels ----------

#[derive(Default)]
struct Plan {
    /// Vessel, part, start.
    add: Vec<(i64, i64, Option<Date>)>,
    /// Vessels where the part is made first.
    make: Vec<(i64, Option<Date>)>,
    /// How many parts that takes.
    made: usize,
    skipped: usize,
    remove: Vec<i64>,
    /// Jobs that stay, with another start.
    starts: Vec<(i64, Option<Date>)>,
}

impl Plan {
    fn jobs(&self) -> usize {
        self.add.len() + self.make.len()
    }
}

/// The shared parts missing on a vessel to hold a part, from it upwards, and the vessel's part they hang from.
fn missing(b: &Book, vessel: i64, fleet: i64) -> (Vec<&Part>, Option<i64>) {
    let mut chain = vec![];
    for p in b.line(fleet) {
        if let Some(found) = matches(b, p.id).get(&vessel).and_then(|m| m.first()) {
            return (chain, Some(*found));
        }
        chain.push(p);
    }
    (chain, None)
}

/// `vessels`: every vessel the definition is to be on. Others lose their jobs.
fn plan(b: &Book, def: Option<i64>, fleet: i64, intervals: &[Interval], vessels: &Value) -> Out<Plan> {
    let mut out = Plan::default();
    let had: HashMap<i64, &crate::book::Job> = b.jobs.iter().filter(|j| Some(j.def) == def).map(|j| (j.part, j)).collect();
    let fits = matches(b, fleet);
    let only = only_hours(intervals);
    let mut wanted = HashSet::new();
    for row in vessels.as_array().into_iter().flatten() {
        let v = id(row, "vessel")?;
        if b.vessel(v).is_none() {
            return Err(user("error.gone"));
        }
        if !wanted.insert(v) {
            continue;
        }
        let start = day(&row["start_on"])?;
        for part in fits.get(&v).into_iter().flatten() {
            match had.get(part) {
                Some(j) if row.get("start_on").is_some() && j.start_on != start => out.starts.push((j.id, start)),
                Some(_) => {}
                None if only && b.counter(*part).is_none() => out.skipped += 1,
                None => out.add.push((v, *part, start)),
            }
        }
        if !fits.contains_key(&v) && row["make"] == true {
            let (chain, top) = missing(b, v, fleet);
            if only && !chain.iter().any(|p| p.counter) && top.is_none_or(|t| b.counter(t).is_none()) {
                out.skipped += 1;
            } else {
                out.made += chain.len();
                out.make.push((v, start));
            }
        }
    }
    // Moved to another shared part, it leaves the parts of the old one.
    let moved = def.and_then(|d| b.defs.get(&d)).is_some_and(|d| d.component != fleet);
    let stays = |j: &crate::book::Job| wanted.contains(&j.vessel) && !(moved && !fits.get(&j.vessel).is_some_and(|parts| parts.contains(&j.part)));
    out.remove = had.values().filter(|j| !stays(j)).map(|j| j.id).collect();
    Ok(out)
}

pub fn preview(app: &App, a: &Value) -> Rpc {
    let b = app.book()?;
    let set = &a["set"];
    let def = a["id"].as_i64().map(|id| b.defs.get(&id).ok_or(user("error.gone"))).transpose()?;
    let part = set["component"].as_i64().or(def.map(|d| d.component)).ok_or(user("error.gone"))?;
    let intervals = match (set.get("intervals"), def) {
        (Some(list), _) => Interval::list(list).ok_or(user("error.intervals"))?,
        (None, Some(d)) => d.intervals.clone(),
        _ => vec![],
    };
    let p = plan(&b, def.map(|d| d.id), part, &intervals, &a["vessels"])?;
    Ok(json!({ "jobs": p.jobs(), "skipped": p.skipped, "removed": p.remove.len(), "history": done_count(&app.db()?, &p.remove)?, "made": p.made }))
}

/// A job made today. `hours` is what the counter shows now.
pub fn new_job(c: &Connection, b: &Book, def: i64, part: i64, start: Option<Date>, hours: Option<f64>, batch: Option<&str>) -> Out<i64> {
    c.execute(
        "INSERT INTO jobs (definition, component, start_on, created_on, created_hours, batch) VALUES (?1,?2,?3,?4,?5,?6)",
        (def, part, start.map(|d| d.to_string()), b.today.to_string(), hours, batch),
    )?;
    Ok(c.last_insert_rowid())
}

/// A shared definition, as it is once saved.
pub struct Shared<'a> {
    pub def: i64,
    pub name: &'a str,
    pub part: i64,
    pub intervals: &'a [Interval],
}

/// Puts a shared definition on the vessels. A second time adds nothing.
pub fn spread(c: &Connection, b: &Book, who: &Who, shared: &Shared, vessels: &Value) -> Rpc {
    let Shared { def, name, part: fleet, intervals } = *shared;
    let p = plan(b, Some(def), fleet, intervals, vessels)?;
    let about = |v: i64| About { target: "def", id: Some(def), vessel: Some(v), component: None, name: name.into(), sample: b.is_sample(Some(v)) };
    let called = |v: i64| json!(b.vessel(v).map(|v| &v.name));
    let mut told = HashSet::new();
    let mut say = |v: i64| if told.insert(v) { store::log(c, who, &about(v), "applied", &Value::Null, &called(v)) } else { Ok(()) };
    for (v, part, start) in &p.add {
        new_job(c, b, def, *part, *start, b.hours_now(*part), None)?;
        say(*v)?;
    }
    for (v, start) in &p.make {
        let (chain, mut above) = missing(b, *v, fleet);
        for shared in chain.iter().rev() {
            c.execute(
                "INSERT INTO components (vessel, parent, name, ord, fleet_id, critical, class, class_code, counter) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                (v, above, &shared.name, b.children(Some(*v), above).len() as i64, shared.id, shared.critical, shared.class, &shared.class_code, shared.counter),
            )?;
            let id = c.last_insert_rowid();
            let part = About { target: "part", id: Some(id), component: Some(id), name: shared.name.clone(), ..about(*v) };
            store::log(c, who, &part, "added", &Value::Null, &Value::Null)?;
            above = Some(id);
        }
        let hours = missing(b, *v, fleet).1.and_then(|top| b.hours_now(top)).filter(|_| !chain.iter().any(|p| p.counter));
        new_job(c, b, def, above.ok_or(user("error.failed"))?, *start, hours, None)?;
        say(*v)?;
    }
    for (job, start) in &p.starts {
        c.execute("UPDATE jobs SET start_on = ?2, rev = rev + 1 WHERE id = ?1", (job, start.map(|d| d.to_string())))?;
    }
    let mut left = HashSet::new();
    for job in &p.remove {
        c.execute("DELETE FROM jobs WHERE id = ?1", [job])?;
        if let Some(v) = b.job(*job).map(|j| j.vessel).filter(|v| left.insert(*v)) {
            store::log(c, who, &about(v), "applied", &called(v), &Value::Null)?;
        }
    }
    Ok(json!({ "added": p.jobs(), "skipped": p.skipped, "removed": p.remove.len() }))
}

pub fn apply(app: &App, a: &Value) -> Rpc {
    let mut files = vec![];
    let out = app.write(a, |c, who| {
        let b = app.book_in(c)?;
        let Some(d) = b.defs.get(&id(a, "id")?) else { return Ok(json!({ "gone": true })) };
        if b.parts[&d.component].vessel.is_some() {
            return Err(user("error.failed"));
        }
        let out = spread(c, &b, who, &Shared { def: d.id, name: &d.name, part: d.component, intervals: &d.intervals }, &a["vessels"])?;
        files = store::sweep(c)?;
        Ok(out)
    });
    app.drop_files(&files);
    out
}

// ---------- growing a tree ----------

/// Adds parts to one tree by their names, taking the ones that are there.
struct Grow<'a> {
    c: &'a Connection,
    vessel: Option<i64>,
    batch: &'a str,
    names: HashMap<(Option<i64>, String), i64>,
    total: usize,
    made: usize,
}

impl<'a> Grow<'a> {
    fn new(c: &'a Connection, b: &Book, vessel: Option<i64>, batch: &'a str) -> Self {
        let parts = b.tree(vessel, None);
        let total = parts.len();
        // Of two parts with one name, the first counts.
        let names = parts.iter().rev().map(|p| ((p.parent, plain(&p.name)), p.id)).collect();
        Grow { c, vessel, batch, names, total, made: 0 }
    }

    fn part(&mut self, parent: Option<i64>, name: &str) -> Out<(i64, bool)> {
        let key = (parent, plain(name));
        if let Some(id) = self.names.get(&key) {
            return Ok((*id, false));
        }
        if self.total >= MOST_PARTS {
            return Err(user("error.too_many_parts"));
        }
        self.c.execute(
            "INSERT INTO components (vessel, parent, name, ord, batch) VALUES (?1, ?2, ?3, (SELECT coalesce(max(ord), -1) + 1 FROM components WHERE vessel IS ?1 AND parent IS ?2), ?4)",
            (self.vessel, parent, name, self.batch),
        )?;
        let id = self.c.last_insert_rowid();
        self.names.insert(key, id);
        (self.total, self.made) = (self.total + 1, self.made + 1);
        Ok((id, true))
    }
}

/// Copies parts with their definitions. What the other vessel already has by name stays as it is.
fn copy_parts(c: &Connection, b: &Book, who: &Who, a: &Value, batch: &str, app: &App) -> Rpc {
    let (from, to) = (id(a, "from")?, id(a, "to")?);
    if from == to || b.vessel(from).is_none() || b.vessel(to).is_none() {
        return Err(user("error.gone"));
    }
    let start = day(&a["start_on"])?;
    let chosen: HashSet<i64> = ids(a, "parts").into_iter().collect();
    let mut grow = Grow::new(c, b, Some(to), batch);
    let mut new: HashMap<i64, i64> = HashMap::new();
    let mut names: HashSet<(i64, String)> = b.jobs.iter().filter(|j| j.vessel == to).map(|j| (j.part, plain(&b.defs[&j.def].name))).collect();
    let (jobs_of, mut jobs) = (jobs_by_part(b, from), 0);
    for p in b.tree(Some(from), None).into_iter().filter(|p| chosen.contains(&p.id)) {
        // Below its own parent when that is copied or already there, else below the nearest one that is.
        let above = b.line(p.id).skip(1).find_map(|up| new.get(&up.id).copied().or_else(|| same_place(b, &grow, up.id)));
        let depth = b.line(p.id).count();
        if depth > MOST_DEEP {
            return Err(user("error.too_deep"));
        }
        let (id, made) = grow.part(above, &p.name)?;
        new.insert(p.id, id);
        if made {
            c.execute(
                "UPDATE components SET (fleet_id, critical, class, class_code, location, maker, counter) = (SELECT fleet_id, critical, class, class_code, location, maker, counter FROM components WHERE id = ?2) WHERE id = ?1",
                (id, p.id),
            )?;
        }
        for j in jobs_of.get(&p.id).into_iter().flatten() {
            let d = &b.defs[&j.def];
            if !names.insert((id, plain(&d.name))) {
                continue;
            }
            let hours = if made { None } else { b.hours_now(id) };
            let def = if b.parts[&d.component].vessel.is_none() { d.id } else { copy_def(c, app, d.id, id, batch)? };
            new_job(c, b, def, id, start, hours, Some(batch))?;
            jobs += 1;
        }
    }
    if grow.made + jobs > 0 {
        let v = b.vessel(to).ok_or(user("error.gone"))?;
        let about = About { target: "vessel", id: Some(to), vessel: Some(to), component: None, name: v.name.clone(), sample: v.sample };
        store::log(c, who, &about, "copied", &Value::Null, &json!(b.vessel(from).map(|v| &v.name)))?;
    }
    Ok(json!({ "parts": grow.made, "jobs": jobs, "batch": batch }))
}

fn jobs_by_part(b: &Book, vessel: i64) -> HashMap<i64, Vec<&crate::book::Job>> {
    let mut out: HashMap<i64, Vec<_>> = HashMap::new();
    b.jobs.iter().filter(|j| j.vessel == vessel).for_each(|j| out.entry(j.part).or_default().push(j));
    out
}

/// The part with the same names above it on the vessel that grows.
fn same_place(b: &Book, grow: &Grow, part: i64) -> Option<i64> {
    let mut names: Vec<_> = b.line(part).map(|p| plain(&p.name)).collect();
    names.reverse();
    names.into_iter().try_fold(None, |above, name| grow.names.get(&(above, name)).map(|id| Some(*id)))?
}

/// The start of the other vessel means nothing here.
fn copy_def(c: &Connection, app: &App, def: i64, part: i64, batch: &str) -> Out<i64> {
    let same = "name, rank, by, timing, warn_n, warn_unit, code, staff, minutes, cost, description, checklist, parts, intervals, critical, class, safety, env, approval";
    c.execute(&format!("INSERT INTO definitions (component, batch, {same}) SELECT ?1, ?2, {same} FROM definitions WHERE id = ?3"), (part, batch, def))?;
    let id = c.last_insert_rowid();
    // A preview has no batch, and leaves no files behind.
    if batch.is_empty() {
        return Ok(id);
    }
    for (n, (name, size, path)) in all(c, "SELECT name, size, path FROM files WHERE owner = 'definition' AND owner_id = ?1", [def], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))?.iter().enumerate() {
        app.copy_file(c, path, &format!("{batch}-{id}-{n}"), name, *size, id)?;
    }
    Ok(id)
}

pub fn copy(app: &App, a: &Value) -> Rpc {
    app.write(a, |c, who| copy_parts(c, &*app.book_in(c)?, who, a, &store::batch(), app))
}

pub fn copy_preview(app: &App, a: &Value) -> Rpc {
    let out = app.dry(|c, who| copy_parts(c, &*app.book_in(c)?, who, a, "", app))?;
    Ok(json!({ "parts": out["parts"], "jobs": out["jobs"] }))
}

// ---------- a sheet ----------

pub fn sheet(app: &App, a: &Value) -> Rpc {
    let rows = a["rows"].as_array().filter(|r| !r.is_empty()).ok_or(user("error.nothing"))?;
    if rows.len() > 200 {
        return Err(user("error.sheet_many"));
    }
    app.write(a, |c, who| {
        let (b, batch) = (app.book_in(c)?, store::batch());
        let vessel = if a["to"] == "fleet" { None } else { Some(id(a, "to")?) };
        if vessel.is_some_and(|v| b.vessel(v).is_none()) {
            return Err(user("error.gone"));
        }
        let mut grow = Grow::new(c, &b, vessel, &batch);
        let mut jobs = 0;
        for row in rows {
            let path: Vec<String> = row["path"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|n| clip(n, 120)).filter(|n| !n.is_empty()).collect();
            let name = clip(&s(row, "name"), 120);
            if path.is_empty() || name.is_empty() {
                return Err(user("error.name"));
            }
            if path.len() > MOST_DEEP {
                return Err(user("error.too_deep"));
            }
            let mut part = None;
            for step in &path {
                part = Some(grow.part(part, step)?.0);
            }
            let part = part.ok_or(user("error.name"))?;
            let last = day(&row["last_on"])?;
            if last.is_some_and(|d| d > b.today) {
                return Ok(store::bad(vec![json!({ "error": "bad.future", "vars": {}, "field": "last_on", "i": jobs })]));
            }
            let flags = json!({ "critical": row["critical"], "class": row["class"], "safety": row["safety"], "env": row["env"], "approval": row["approval"] });
            let mut set = row.clone();
            (set["name"], set["component"], set["flags"]) = (json!(name), json!(part), flags);
            let id = match writes::put_def(c, &b, None, &set, Some(&batch))? {
                Ok(id) => id,
                Err(mut wrong) => {
                    wrong["i"] = json!(jobs);
                    return Ok(store::bad(vec![wrong]));
                }
            };
            let about = About { target: "def", id: Some(id), vessel, component: Some(part), name, sample: b.is_sample(vessel) };
            store::log(c, who, &about, "imported", &Value::Null, &Value::Null)?;
            if vessel.is_some() {
                let hours = b.parts.get(&part).and_then(|p| b.hours_now(p.id));
                let job = new_job(c, &b, id, part, None, hours, Some(&batch))?;
                c.execute("UPDATE jobs SET base_on = ?2 WHERE id = ?1", (job, last.map(|d| d.to_string())))?;
            }
            jobs += 1;
        }
        Ok(json!({ "parts": grow.made, "jobs": jobs, "batch": batch }))
    })
}

/// Takes back what one sheet or one copy added. A part that got something else since stays.
pub fn undo(app: &App, a: &Value) -> Rpc {
    let batch = s(a, "batch");
    if batch.is_empty() {
        return Ok(json!({ "n": 0 }));
    }
    let mut files = vec![];
    let out = app.write(a, |c, who| {
        let b = app.book_in(c)?;
        for (id, name, part) in all(c, "SELECT id, name, component FROM definitions WHERE batch = ?1", [&batch], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))? {
            let vessel = b.parts.get(&part).and_then(|p| p.vessel);
            let about = About { target: "def", id: Some(id), vessel, component: Some(part), name, sample: b.is_sample(vessel) };
            store::log(c, who, &about, "deleted", &Value::Null, &Value::Null)?;
        }
        let jobs = c.execute("DELETE FROM jobs WHERE batch = ?1", [&batch])?;
        let defs = c.execute("DELETE FROM definitions WHERE batch = ?1 AND NOT EXISTS (SELECT 1 FROM jobs WHERE definition = definitions.id)", [&batch])?;
        let mut n = jobs.max(defs);
        // From the bottom up: a part goes once nothing hangs from it.
        loop {
            let gone = c.execute(
                "DELETE FROM components WHERE batch = ?1 AND NOT EXISTS (SELECT 1 FROM components k WHERE k.parent = components.id) AND NOT EXISTS (SELECT 1 FROM definitions WHERE component = components.id)
                 AND NOT EXISTS (SELECT 1 FROM jobs WHERE component = components.id) AND NOT EXISTS (SELECT 1 FROM readings WHERE component = components.id)",
                [&batch],
            )?;
            n += gone;
            if gone == 0 {
                break;
            }
        }
        files = store::sweep(c)?;
        Ok(json!({ "n": n }))
    });
    app.drop_files(&files);
    out
}
