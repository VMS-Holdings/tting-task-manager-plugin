//! What the screens read: the state of the fleet, the lists of jobs, parts and definitions, and one of each.
use crate::app::App;
use crate::book::{Book, Def, Job, Part, Tally, week_ago};
use crate::calc::{self, Interval, num};
use crate::db::{all, count, one, setting};
use crate::report;
use crate::rpc::{Out, Rpc, s, user};
use crate::store::{found, id, page};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub fn rev(app: &App) -> Rpc {
    Ok(json!({ "rev": crate::db::rev(&app.db()?)?, "today": app.today() }))
}

// ---------- the fleet ----------

fn trend(c: &Connection, b: &Book, vessel: i64, t: &Tally) -> Out<Value> {
    let had = week_ago(c, b, vessel)?;
    let now = [t.moved, t.overdue, t.critical];
    Ok(json!((0..3).map(|i| calc::arrow(now[i], had.map(|h| h[i]))).collect::<Vec<_>>()))
}

fn vessel_rows(c: &Connection, b: &Book) -> Out<Vec<Value>> {
    let tallies = b.tallies();
    let mut parts: HashMap<i64, i64> = HashMap::new();
    b.parts.values().filter_map(|p| p.vessel).for_each(|v| *parts.entry(v).or_default() += 1);
    let row = |v: &crate::book::Vessel| {
        let t = &tallies[&v.id];
        let dock = b.stays.get(&v.id).into_iter().flatten().find(|s| s.kind == "dock" && s.end >= b.today).map(|s| s.start);
        Ok(json!({ "id": v.id, "no": v.no, "name": v.name, "kind": v.kind, "team": v.team, "photo": v.photo, "budget": v.budget.map(num),
            "moved": t.moved, "overdue": t.overdue, "critical": t.critical, "soon": t.soon, "trend": trend(c, b, v.id, t)?,
            "parts": parts.get(&v.id).unwrap_or(&0), "next_dock": dock, "sample": v.sample, "rev": v.rev }))
    };
    b.vessels.iter().map(row).collect()
}

pub fn state(app: &App) -> Rpc {
    let (b, c) = (app.book()?, app.db()?);
    let used: HashSet<i64> = b.defs.values().filter_map(|d| d.rank).collect();
    let mut teams: Vec<&str> = b.vessels.iter().map(|v| v.team.as_str()).filter(|t| !t.is_empty()).collect();
    teams.sort_unstable();
    teams.dedup();
    let view = setting(&c, "view")?;
    Ok(json!({
        "rev": b.rev, "today": b.today,
        "sample": b.vessels.iter().any(|v| v.sample) || b.defs.values().any(|d| d.sample) || b.parts.values().any(|p| p.sample),
        "vessels": vessel_rows(&c, &b)?,
        "ranks": b.ranks.iter().map(|r| json!({ "id": r.id, "abbr": r.abbr, "name": r.name, "dept": r.dept, "used": used.contains(&r.id) })).collect::<Vec<_>>(),
        "depts": b.depts.iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>(),
        "teams": teams, "settings": b.settings.json(), "view": if view.is_object() { view } else { json!({}) },
        "waiting": { "approvals": b.jobs.iter().filter(|j| j.pending.is_some()).count(), "moves": b.jobs.iter().filter(|j| j.asked.is_some()).count() },
        "fleet_parts": b.parts.values().filter(|p| p.vessel.is_none()).count(),
    }))
}

pub fn vessel(app: &App, a: &Value) -> Rpc {
    let (b, wanted) = (app.book()?, id(a, "id")?);
    vessel_rows(&app.db()?, &b)?.into_iter().find(|v| v["id"] == wanted).ok_or(user("error.gone"))
}

/// Red for what is critical or watched by the class, orange for the rest.
fn band(j: &Job) -> &'static str {
    if j.flags.critical || j.flags.class { "red" } else { "orange" }
}

pub fn overview(app: &App) -> Rpc {
    let (b, c) = (app.book()?, app.db()?);
    let tallies = b.tallies();
    let vessels = b.vessels.iter().map(|v| {
        let t = &tallies[&v.id];
        Ok(json!({ "id": v.id, "moved": t.moved, "overdue": t.overdue, "critical": t.critical, "trend": trend(&c, &b, v.id, t)? }))
    });
    let days: HashMap<String, Value> = all(&c, "SELECT day, sum(moved), sum(overdue), sum(critical) FROM daily WHERE day > ?1 GROUP BY day", [calc::plus(b.today, -16).to_string()], |r| {
        let day: String = r.get(0)?;
        Ok((day.clone(), json!({ "on": day, "moved": r.get::<_, i64>(1)?, "overdue": r.get::<_, i64>(2)?, "critical": r.get::<_, i64>(3)? })))
    })?.into_iter().collect();
    let flow = (0..16).map(|i| calc::plus(b.today, i - 15).to_string()).map(|on| days.get(&on).cloned().unwrap_or(json!({ "on": on, "moved": null, "overdue": null, "critical": null })));
    let about = |j: &Job| {
        let d = &b.defs[&j.def];
        json!({ "job": j.id, "vessel": j.vessel, "name": d.name, "rank": d.rank, "component_name": b.parts[&j.part].name, "comments": j.comments, "band": band(j) })
    };
    let with = |mut row: Value, more: Value| {
        row.as_object_mut().zip(more.as_object().cloned()).into_iter().for_each(|(r, m)| r.extend(m));
        row
    };
    let sql = "SELECT id, job, done_on, memo, (SELECT count(*) FROM files WHERE owner = 'completion' AND owner_id = c.id),
        (SELECT count(*) FROM json_each(c.checks) WHERE json_extract(value, '$.ok')), json_array_length(c.checks) FROM completions c WHERE approval = 'wait' AND job IS NOT NULL ORDER BY done_on, id";
    let approvals = all(&c, sql, [], |r| {
        Ok((r.get::<_, i64>(1)?, json!({ "id": r.get::<_, i64>(0)?, "done_on": r.get::<_, String>(2)?, "memo": r.get::<_, String>(3)?, "files": r.get::<_, i64>(4)?,
            "checks": [r.get::<_, i64>(5)?, r.get::<_, i64>(6)?] })))
    })?;
    let sql = "SELECT id, job, from_on, to_on, from_hours, to_hours, reason FROM moves WHERE state = 'wait' ORDER BY at, id";
    let moves = all(&c, sql, [], |r| {
        Ok((r.get::<_, i64>(1)?, json!({ "id": r.get::<_, i64>(0)?, "from_on": r.get::<_, Option<String>>(2)?, "to_on": r.get::<_, Option<String>>(3)?,
            "from_hours": r.get::<_, Option<f64>>(4)?.map(num), "to_hours": r.get::<_, Option<f64>>(5)?.map(num), "reason": r.get::<_, String>(6)? })))
    })?;
    let mut vendors: Vec<&Job> = b.jobs.iter().filter(|j| b.defs[&j.def].by == "vendor" && j.visit_on.is_some() && !j.due.ended).collect();
    vendors.sort_by_key(|j| (j.visit_on, j.id));
    let mut poor: Vec<&Part> = b.parts.values().filter(|p| p.vessel.is_some() && calc::level(&p.condition) > 0).collect();
    poor.sort_by_key(|p| (std::cmp::Reverse(calc::level(&p.condition)), std::cmp::Reverse(p.condition_on), p.id));
    Ok(json!({
        "vessels": vessels.collect::<Out<Vec<_>>>()?,
        "trend": flow.collect::<Vec<_>>(),
        "approvals": approvals.into_iter().filter_map(|(job, more)| Some(with(about(b.job(job)?), more))).collect::<Vec<_>>(),
        "moves": moves.into_iter().filter_map(|(job, more)| {
            let j = b.job(job)?;
            Some(with(with(about(j), more), json!({ "nth": j.moves + 1, "max": b.settings.max_moves, "files": b.defs[&j.def].files })))
        }).collect::<Vec<_>>(),
        "vendors": vendors.iter().map(|j| json!({ "job": j.id, "vessel": j.vessel, "vendor": j.vendor, "name": b.defs[&j.def].name, "visit_on": j.visit_on, "visit_days": j.visit_days,
            "days": j.visit_on.map(|on| (on - b.today).num_days()), "ok": j.visit_ok })).collect::<Vec<_>>(),
        "comments": comment_rows(&c, &b, None, crate::store::now() - 7 * 86_400_000)?,
        "conditions": poor.iter().map(|p| json!({ "component": p.id, "vessel": p.vessel, "name": p.name, "path": b.path(p.id), "condition": p.condition, "on": p.condition_on })).collect::<Vec<_>>(),
        "teams": teams(&b, &tallies),
    }))
}

fn teams(b: &Book, tallies: &HashMap<i64, Tally>) -> Vec<Value> {
    let mut by_team: HashMap<&str, (i64, i64)> = HashMap::new();
    for v in &b.vessels {
        let t = by_team.entry(&v.team).or_default();
        *t = (t.0 + 1, t.1 + tallies[&v.id].overdue + tallies[&v.id].critical);
    }
    let mut rows: Vec<(&str, i64, i64, f64)> = by_team.into_iter().map(|(team, (n, late))| (team, n, late, late as f64 / n as f64)).collect();
    rows.sort_by(|a, b| b.3.total_cmp(&a.3).then(a.0.cmp(b.0)));
    let colors = calc::team_colors(&rows.iter().map(|r| r.3).collect::<Vec<_>>());
    rows.iter().zip(colors).map(|((team, n, late, rate), color)| json!({ "team": team, "vessels": n, "overdue": late, "rate": num(*rate), "color": color })).collect()
}

// ---------- jobs ----------

pub fn job_row(b: &Book, j: &Job) -> Value {
    let (d, p) = (&b.defs[&j.def], &b.parts[&j.part]);
    let v = b.vessel(j.vessel);
    let counter = b.counter(p.id);
    json!({
        "id": j.id, "rev": j.rev, "definition": d.id, "component": p.id, "vessel": j.vessel, "name": d.name, "component_name": p.name, "path": b.path(p.id),
        "vessel_name": v.map(|v| &v.name), "vessel_no": v.map(|v| v.no), "rank": d.rank,
        "due": j.due.on, "due_hours": j.due.hours.map(num), "days": j.due.on.map(|on| (on - b.today).num_days()), "hours_left": j.due.left.map(num),
        "forecast": j.due.forecast, "problem": j.due.problem, "state": j.state, "waiting": j.pending.is_some(),
        "move": if j.asked.is_some() { Some("wait") } else { j.is_moved().then_some("ok") }, "moves": j.moves,
        "last_on": j.base.on, "last_hours": j.base.hours.map(num), "class_code": p.class_code, "counter": counter.and_then(|c| b.hours_now(c)).map(num),
        "flags": j.flags.json(), "band": j.is_late().then(|| band(j)), "intervals": d.intervals.iter().map(Interval::json).collect::<Vec<_>>(),
        "needs_hours": counter.is_some() && d.needs_counter(), "checklist": d.checklist.len(), "comments": j.comments, "files": d.files, "minutes": d.minutes, "by": d.by, "sample": j.sample,
    })
}

/// The parts a list is about: one part with all below it, or none said.
fn parts_of(b: &Book, a: &Value) -> Option<HashSet<i64>> {
    a["component"].as_i64().map(|p| b.with_below(p).into_iter().collect())
}

/// Every condition of a job list but the state.
fn picked<'a>(b: &'a Book, a: &Value) -> Vec<&'a Job> {
    let (below, q, kind) = (parts_of(b, a), s(a, "q"), s(a, "type"));
    let same = |key: &str, value: Option<i64>| a[key].as_i64().is_none_or(|wanted| value == Some(wanted));
    let fits = |j: &&Job| {
        let d = &b.defs[&j.def];
        let of_kind = match kind.as_str() {
            "" => true,
            "vendor" => d.by == "vendor",
            "once" => d.intervals.iter().any(|i| matches!(i, Interval::Once(_))),
            flag => j.flags.has(flag),
        };
        !j.due.ended && same("vessel", Some(j.vessel)) && same("rank", d.rank) && same("dept", dept(b, d)) && of_kind
            && below.as_ref().is_none_or(|p| p.contains(&j.part))
            && (q.is_empty() || {
                let p = &b.parts[&j.part];
                found(&q, &[&d.name, &d.code, &p.name, &p.class_code, b.vessel(j.vessel).map_or("", |v| &v.name)])
            })
    };
    b.jobs.iter().filter(fits).collect()
}

fn dept(b: &Book, d: &Def) -> Option<i64> {
    b.ranks.iter().find(|r| Some(r.id) == d.rank)?.dept
}

pub fn jobs(app: &App, a: &Value) -> Rpc {
    let b = app.book()?;
    let some = picked(&b, a);
    let is = |j: &Job, state: &str| if state == "moved" { j.is_moved() } else { j.state == state };
    let mut counts: serde_json::Map<String, Value> =
        ["overdue", "soon", "moved", "waiting", "planned", "none"].iter().map(|k| (k.to_string(), json!(some.iter().filter(|j| is(j, k)).count()))).collect();
    let of_defs = json!({ "vessel": a["vessel"], "component": a["component"], "rank": a["rank"], "dept": a["dept"], "q": a["q"] });
    counts.insert("defs".into(), json!(some_defs(&b, &of_defs).len()));
    let states: &[&str] = match (a["state"].as_str().filter(|x| !x.is_empty()), a["tab"].as_str()) {
        (Some(state), _) => &[state],
        (_, Some("active")) => &["overdue", "soon", "waiting"],
        (_, Some("planned")) => &["planned", "none"],
        _ => &["overdue", "soon", "waiting", "planned", "none"],
    };
    let rows: Vec<&Job> = some.into_iter().filter(|j| states.iter().any(|k| is(j, k))).collect();
    let (limit, offset) = page(a);
    Ok(json!({ "total": rows.len(), "rows": rows.iter().skip(offset).take(limit).map(|j| job_row(&b, j)).collect::<Vec<_>>(), "counts": counts }))
}

/// How the next day was counted, one line for each interval and one for the move.
fn why(b: &Book, j: &Job) -> Vec<Value> {
    let d = &b.defs[&j.def];
    let facts = b.facts(j);
    let mut out = vec![];
    for (t, i) in calc::turns(&facts).iter().zip(&d.intervals) {
        out.push(match (t.why, i) {
            ("hours", Interval::Hours(n)) => {
                let Some(h) = t.hours else { continue };
                json!({ "kind": "hours", "n": num(*n), "from_hours": num(h.from), "to_hours": num(h.to), "left": num(h.left), "per_day": h.per_day.map(num), "on": t.on, "problem": t.problem })
            }
            ("every" | "fixed" | "first", _) => json!({ "kind": t.why, "from": t.from, "interval": i.json(), "on": t.on }),
            ("yearly" | "weekday", _) => json!({ "kind": t.why, "interval": i.json(), "on": t.on }),
            ("condition", Interval::Condition { n, .. }) if t.on.is_some() => json!({ "kind": "condition", "from": t.from, "n": n, "on": t.on }),
            ("start" | "once", _) => json!({ "kind": t.why, "on": t.on }),
            ("call", _) => json!({ "kind": "call", "place": t.stay.map(|s| &facts.stays[s].place), "on": t.on }),
            ("problem", _) if t.problem != Some("ended") || j.due.ended => json!({ "kind": "problem", "problem": t.problem }),
            _ => continue,
        });
    }
    if let Some(on) = j.moved_on {
        out.push(json!({ "kind": "moved", "from": j.due.planned, "on": on }));
    }
    if let Some(to) = j.moved_hours {
        let kept = calc::turns(&calc::Facts { moved_hours: None, ..facts }).iter().find_map(|t| t.hours);
        out.push(json!({ "kind": "moved_hours", "from": kept.map(|h| num(h.to)), "to": num(to) }));
    }
    out
}

pub fn file_rows(c: &Connection, owner: &str, id: i64) -> Out<Vec<Value>> {
    Ok(all(c, "SELECT id, name, size FROM files WHERE owner = ?1 AND owner_id = ?2 ORDER BY id", (owner, id), |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "size": r.get::<_, i64>(2)? }))
    })?)
}

/// Comments of some jobs, or of all of them since a moment, the newest first.
fn comment_rows(c: &Connection, b: &Book, jobs: Option<&HashSet<i64>>, since: i64) -> Out<Vec<Value>> {
    let rows = all(c, "SELECT id, job, by, at, text FROM comments WHERE at >= ?1 ORDER BY at DESC, id DESC", [since], |r| {
        Ok((r.get::<_, i64>(1)?, json!({ "id": r.get::<_, i64>(0)?, "by": r.get::<_, String>(2)?, "at": r.get::<_, i64>(3)?, "text": r.get::<_, String>(4)? })))
    })?;
    let named = |(job, mut row): (i64, Value)| {
        let j = b.job(job).filter(|_| jobs.is_none_or(|some| some.contains(&job)))?;
        (row["job"], row["vessel"], row["job_name"]) = (json!(job), json!(j.vessel), json!(b.defs[&j.def].name));
        Some(row)
    };
    Ok(rows.into_iter().filter_map(named).collect())
}

pub fn comments(app: &App, a: &Value) -> Rpc {
    let b = app.book()?;
    let some: HashSet<i64> = picked(&b, &json!({ "vessel": a["vessel"], "component": a["component"] })).iter().map(|j| j.id).collect();
    Ok(json!({ "rows": comment_rows(&app.db()?, &b, Some(&some), 0)? }))
}

pub fn job(app: &App, a: &Value) -> Rpc {
    let (b, c) = (app.book()?, app.db()?);
    let j = b.job(id(a, "id")?).ok_or(user("error.gone"))?;
    let p = &b.parts[&j.part];
    let sql = "SELECT id, from_on, to_on, from_hours, to_hours, reason, state, by, at, decided_by, decided_at FROM moves WHERE job = ?1 ORDER BY at DESC, id DESC";
    let moves = all(&c, sql, [j.id], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "from_on": r.get::<_, Option<String>>(1)?, "to_on": r.get::<_, Option<String>>(2)?, "from_hours": r.get::<_, Option<f64>>(3)?.map(num),
            "to_hours": r.get::<_, Option<f64>>(4)?.map(num), "reason": r.get::<_, String>(5)?, "state": r.get::<_, String>(6)?, "by": r.get::<_, String>(7)?, "at": r.get::<_, i64>(8)?,
            "decided_by": r.get::<_, Option<String>>(9)?, "decided_at": r.get::<_, Option<i64>>(10)? }))
    })?;
    // Sent back and not done again since.
    let sql = "SELECT id, back_reason, decided_by, approval FROM completions WHERE job = ?1 AND NOT late_entry ORDER BY id DESC LIMIT 1";
    let newest = one(&c, sql, [j.id], |r| {
        Ok((r.get::<_, String>(3)? == "back", json!({ "id": r.get::<_, i64>(0)?, "reason": r.get::<_, String>(1)?, "by": r.get::<_, Option<String>>(2)? })))
    })?;
    let returned = newest.filter(|n| n.0).map(|n| n.1);
    let mut row = job_row(&b, j);
    let more = json!({
        "definition_data": def_row(&b, &b.defs[&j.def], &uses(&b)), "component_data": { "location": p.location, "maker": p.maker, "serial": p.serial, "class_code": p.class_code },
        "start_on": j.start_on, "why": why(&b, j), "next": j.due.on, "vendor": j.vendor, "visit_on": j.visit_on, "visit_days": j.visit_days, "visit_ok": j.visit_ok,
        "history": report::done_rows(&c, &b, "c.job = ?1", &[&j.id], 5, 0)?, "history_total": count(&c, "SELECT count(*) FROM completions WHERE job = ?1", [j.id])?, "move_list": moves,
        "comment_list": comment_rows(&c, &b, Some(&HashSet::from([j.id])), 0)?, "files_list": file_rows(&c, "definition", j.def)?, "pending": j.pending, "returned": returned,
    });
    row.as_object_mut().zip(more.as_object().cloned()).into_iter().for_each(|(r, m)| r.extend(m));
    Ok(row)
}

// ---------- parts ----------

/// What is due on each part of a vessel and below it.
pub fn sums(b: &Book, vessel: Option<i64>) -> HashMap<i64, Tally> {
    let mut out: HashMap<i64, Tally> = HashMap::new();
    for j in b.jobs.iter().filter(|j| Some(j.vessel) == vessel) {
        b.line(j.part).for_each(|p| out.entry(p.id).or_default().add(j));
    }
    out
}

fn part_row(p: &Part, t: Tally) -> Value {
    json!({ "id": p.id, "parent": p.parent, "name": p.name, "ord": p.ord, "condition": p.condition, "condition_on": p.condition_on, "counter": p.counter, "critical": p.critical, "class": p.class,
        "class_code": p.class_code, "fleet_id": p.fleet_id, "moved": t.moved, "soon": t.soon, "overdue": t.overdue, "critical_overdue": t.critical, "jobs": t.jobs, "sample": p.sample, "rev": p.rev })
}

/// How many definitions sit on each shared part and below it, and how many jobs they make.
fn fleet_sums(b: &Book) -> HashMap<i64, (i64, i64)> {
    let used = uses(b);
    let mut out: HashMap<i64, (i64, i64)> = HashMap::new();
    for d in b.defs.values().filter(|d| b.parts[&d.component].vessel.is_none()) {
        for p in b.line(d.component) {
            let sum = out.entry(p.id).or_default();
            *sum = (sum.0 + 1, sum.1 + used.get(&d.id).map_or(0, |u| u.0));
        }
    }
    out
}

pub fn parts(app: &App, a: &Value) -> Rpc {
    let b = app.book()?;
    if a["fleet"] == true {
        let sums = fleet_sums(&b);
        let row = |p: &&Part| {
            let (defs, jobs) = sums.get(&p.id).copied().unwrap_or_default();
            let mut row = part_row(p, Tally { jobs, ..Tally::default() });
            row["defs"] = json!(defs);
            row
        };
        return Ok(json!({ "rows": b.tree(None, None).iter().map(row).collect::<Vec<_>>() }));
    }
    let v = b.vessel(id(a, "vessel")?).ok_or(user("error.gone"))?.id;
    let sums = sums(&b, Some(v));
    Ok(json!({ "rows": b.tree(Some(v), None).iter().map(|p| part_row(p, sums.get(&p.id).copied().unwrap_or_default())).collect::<Vec<_>>() }))
}

pub fn part(app: &App, a: &Value) -> Rpc {
    let (b, c) = (app.book()?, app.db()?);
    let p = b.parts.get(&id(a, "id")?).ok_or(user("error.gone"))?;
    let mut row = if p.vessel.is_some() {
        part_row(p, sums(&b, p.vessel).get(&p.id).copied().unwrap_or_default())
    } else {
        let (defs, jobs) = fleet_sums(&b).get(&p.id).copied().unwrap_or_default();
        let mut row = part_row(p, Tally { jobs, ..Tally::default() });
        row["defs"] = json!(defs);
        row
    };
    let some: HashSet<i64> = picked(&b, &json!({ "component": p.id })).iter().map(|j| j.id).collect();
    let changed = report::changes(app, &json!({ "component": p.id }))?;
    let more = json!({
        "path": b.path(p.id), "location": p.location, "maker": p.maker, "serial": p.serial, "vessel": p.vessel, "hours": b.hours_now(p.id).map(num),
        "per_day": b.counter(p.id).and_then(|c| calc::per_day(b.readings_of(c))).map(num), "files_list": file_rows(&c, "component", p.id)?,
        "comment_list": comment_rows(&c, &b, Some(&some), 0)?, "change_list": changed["rows"], "changes_total": changed["total"],
    });
    row.as_object_mut().zip(more.as_object().cloned()).into_iter().for_each(|(r, m)| r.extend(m));
    Ok(row)
}

// ---------- definitions ----------

/// How many jobs and vessels each definition has.
pub fn uses(b: &Book) -> HashMap<i64, (i64, i64)> {
    let mut seen: HashMap<i64, (i64, HashSet<i64>)> = HashMap::new();
    for j in &b.jobs {
        let u = seen.entry(j.def).or_default();
        u.0 += 1;
        u.1.insert(j.vessel);
    }
    seen.into_iter().map(|(d, (jobs, vessels))| (d, (jobs, vessels.len() as i64))).collect()
}

pub fn def_row(b: &Book, d: &Def, used: &HashMap<i64, (i64, i64)>) -> Value {
    let p = &b.parts[&d.component];
    let (jobs, vessels) = used.get(&d.id).copied().unwrap_or_default();
    json!({
        "id": d.id, "rev": d.rev, "name": d.name, "component": d.component, "component_name": p.name, "path": b.path(p.id), "vessel": p.vessel, "fleet": p.vessel.is_none(), "rank": d.rank, "by": d.by,
        "timing": d.timing, "start_on": d.start, "warn_n": num(d.warn_n), "warn_unit": d.warn_unit, "code": d.code, "staff": d.staff, "minutes": d.minutes, "cost": d.cost.map(num),
        "description": d.description, "checklist": d.checklist, "parts": d.parts, "intervals": d.intervals.iter().map(Interval::json).collect::<Vec<_>>(), "flags": d.flags.json(),
        "jobs": jobs, "vessels": vessels, "files": d.files, "sample": d.sample,
    })
}

fn some_defs<'a>(b: &'a Book, a: &Value) -> Vec<&'a Def> {
    let (below, q) = (parts_of(b, a), s(a, "q"));
    let (kind, flag, timing, scope) = (s(a, "kind"), s(a, "flag"), s(a, "timing"), s(a, "scope"));
    let vessel = a["vessel"].as_i64();
    let mut on_vessel: HashSet<i64> = HashSet::new();
    if vessel.is_some() || below.is_some() {
        let here = |j: &&Job| vessel.is_none_or(|v| j.vessel == v) && below.as_ref().is_none_or(|p| p.contains(&j.part));
        on_vessel = b.jobs.iter().filter(here).map(|j| j.def).collect();
    }
    let same = |key: &str, value: Option<i64>| a[key].as_i64().is_none_or(|wanted| value == Some(wanted));
    let fits = |d: &&Def| {
        let p = &b.parts[&d.component];
        let own = p.vessel.is_some();
        let here = below.as_ref().is_none_or(|x| x.contains(&d.component)) && vessel.is_none_or(|v| p.vessel == Some(v));
        (a["fleet"] != true || !own) && (scope.is_empty() || (scope == "own") == own) && (here || on_vessel.contains(&d.id))
            && same("rank", d.rank) && same("dept", dept(b, d))
            && (kind.is_empty() || if kind == "none" { d.intervals.is_empty() } else { d.intervals.iter().any(|i| i.json()["kind"] == *kind) })
            && (flag.is_empty() || d.flags.has(&flag)) && (timing.is_empty() || d.timing == timing)
            && (q.is_empty() || found(&q, &[&d.name, &d.code, &p.name]))
    };
    let mut rows: Vec<&Def> = b.defs.values().filter(fits).collect();
    // The order of the screen, so the pages it loads stay in order.
    let (group, by_code) = (s(a, "group"), s(a, "sort") == "code");
    rows.sort_by_cached_key(|d| {
        let place = match group.as_str() {
            "part" => (0, b.parts[&d.component].name.clone()),
            "rank" => (d.rank.and_then(|r| b.ranks.iter().position(|x| x.id == r)).map_or(-1, |n| n as i64), String::new()),
            "interval" => (d.intervals.first().map_or(i64::MAX, cycle_order), String::new()),
            _ => (0, String::new()),
        };
        (place, by_code && d.code.is_empty(), if by_code { d.code.clone() } else { String::new() }, d.name.clone(), d.id)
    });
    rows
}

/// Shortest first: days, then running hours, then the other kinds.
fn cycle_order(i: &crate::calc::Interval) -> i64 {
    let i = i.json();
    let n = i["n"].as_i64().unwrap_or_default();
    match i["kind"].as_str().unwrap_or_default() {
        "every" => n * match i["unit"].as_str().unwrap_or_default() { "day" => 1, "week" => 7, "month" => 30, _ => 365 },
        kind => 1_000_000 * (1 + ["hours", "yearly", "weekday", "condition", "once", "call"].iter().position(|k| *k == kind).unwrap_or(9) as i64) + n,
    }
}

pub fn defs(app: &App, a: &Value) -> Rpc {
    let b = app.book()?;
    let (rows, used, (limit, offset)) = (some_defs(&b, a), uses(&b), page(a));
    Ok(json!({ "total": rows.len(), "rows": rows.iter().skip(offset).take(limit).map(|d| def_row(&b, d, &used)).collect::<Vec<_>>() }))
}

pub fn def(app: &App, a: &Value) -> Rpc {
    let b = app.book()?;
    let d = b.defs.get(&id(a, "id")?).ok_or(user("error.gone"))?;
    let mine: Vec<&Job> = b.jobs.iter().filter(|j| j.def == d.id).collect();
    let mut row = def_row(&b, d, &uses(&b));
    row["files_list"] = json!(file_rows(&app.db()?, "definition", d.id)?);
    row["job_list"] = json!(mine.iter().map(|j| job_row(&b, j)).collect::<Vec<_>>());
    row["apply"] = Value::Null;
    if b.parts[&d.component].vessel.is_none() {
        let fits = crate::spread::matches(&b, d.component);
        let one = |v: &crate::book::Vessel| {
            let found = fits.get(&v.id).into_iter().flatten().map(|p| &b.parts[p]);
            let first = mine.iter().find(|j| j.vessel == v.id);
            json!({ "vessel": v.id, "applied": first.is_some(), "start_on": first.and_then(|j| j.start_on),
                "matches": found.map(|p| json!({ "id": p.id, "name": p.name, "counter": b.counter(p.id).is_some() })).collect::<Vec<_>>() })
        };
        row["apply"] = json!(b.vessels.iter().map(one).collect::<Vec<_>>());
    }
    Ok(row)
}

// ---------- what a change would do ----------

pub fn flags_preview(app: &App, a: &Value) -> Rpc {
    let b = app.book()?;
    Ok(json!({ "n": crate::writes::unlike(&b, id(a, "id")?)?.len() }))
}

pub fn delete_preview(app: &App, a: &Value) -> Rpc {
    let (b, c, about) = (app.book()?, app.db()?, id(a, "id")?);
    if s(a, "what") == "hours" {
        let n = one(&c, "SELECT (SELECT count(*) FROM readings l WHERE l.component = r.component AND l.day >= r.day) FROM readings r WHERE id = ?1", [about], |r| r.get::<_, i64>(0))?;
        return Ok(json!({ "parts": 0, "jobs": 0, "history": 0, "readings": n.unwrap_or(0) }));
    }
    let parts: HashSet<i64> = match s(a, "what").as_str() {
        "vessel" => b.parts.values().filter(|p| p.vessel == Some(about)).map(|p| p.id).collect(),
        "part" => b.with_below(about).into_iter().filter(|p| b.parts.contains_key(p)).collect(),
        _ => HashSet::new(),
    };
    let gone = |j: &&Job| if s(a, "what") == "def" { j.def == about } else { parts.contains(&j.part) || parts.contains(&b.defs[&j.def].component) };
    let jobs: Vec<i64> = b.jobs.iter().filter(gone).map(|j| j.id).collect();
    let history = if s(a, "what") == "vessel" { count(&c, "SELECT count(*) FROM completions WHERE vessel = ?1", [about])? } else { done_count(&c, &jobs)? };
    let readings: usize = parts.iter().map(|p| b.readings_of(*p).len()).sum();
    Ok(json!({ "parts": parts.len(), "jobs": jobs.len(), "history": history, "readings": readings }))
}

pub fn done_count(c: &Connection, jobs: &[i64]) -> Out<i64> {
    jobs.iter().try_fold(0, |n, j| Ok(n + count(c, "SELECT count(*) FROM completions WHERE job = ?1", [j])?))
}
