//! The year ahead: how often each job comes up, what it costs, and where weeks fill up.
use crate::app::App;
use crate::book::{Book, Flags, Job};
use crate::calc::{self, Base, Date, Facts, Interval, num};
use crate::db::all;
use crate::rpc::{Out, Rpc, s, user};
use crate::store::{day, id};
use chrono::Datelike;
use serde_json::{Value, json};
use std::borrow::Cow;

/// One time a job was or will be done.
struct Turn<'a> {
    on: Date,
    job: Option<i64>,
    vessel: i64,
    name: Cow<'a, str>,
    part: Cow<'a, str>,
    rank: Option<i64>,
    done: bool,
    cost: f64,
    flags: Flags,
}

fn when(year: i64, month: u32, d: u32) -> Out<Date> {
    i32::try_from(year).ok().filter(|y| (1971..=2199).contains(y)).and_then(|y| Date::from_ymd_opt(y, month, d)).ok_or(user("error.date"))
}

/// What was done until today, and what comes up from today, between two days.
fn turns<'a>(app: &App, b: &'a Book, a: &Value, vessels: &[i64], from: Date, to: Date) -> Out<Vec<Turn<'a>>> {
    let sql = "SELECT job, vessel, name, component_name, rank, critical, class, done_on, cost FROM completions WHERE vessel = ?1 AND done_on BETWEEN ?2 AND ?3 AND approval <> 'back'";
    let (c, mut out) = (app.db()?, vec![]);
    for v in vessels {
        out.extend(all(&c, sql, (v, from.to_string(), to.min(b.today).to_string()), |r| {
            let job = r.get::<_, Option<i64>>(0)?.and_then(|j| b.job(j));
            let kept = Flags { critical: r.get(5)?, class: r.get(6)?, ..Flags::default() };
            Ok(Turn {
                on: calc::day(&r.get::<_, String>(7)?).unwrap_or(from),
                job: job.map(|j| j.id),
                vessel: *v,
                name: Cow::Owned(r.get(2)?),
                part: Cow::Owned(r.get(3)?),
                rank: r.get(4)?,
                done: true,
                cost: r.get::<_, Option<f64>>(8)?.or_else(|| b.defs[&job?.def].cost).unwrap_or(0.0),
                flags: job.map_or(kept, |j| j.flags),
            })
        })?);
    }
    let pending: std::collections::HashMap<i64, (Option<Date>, Option<f64>)> =
        all(&c, "SELECT id, done_on, done_hours FROM completions WHERE approval = 'wait'", [], |r| Ok((r.get(0)?, (calc::day(&r.get::<_, String>(1)?), r.get(2)?))))?.into_iter().collect();
    for j in b.jobs.iter().filter(|j| to >= b.today && vessels.contains(&j.vessel) && !j.due.ended) {
        let mut facts = b.facts(j);
        // Waiting for approval is as good as done: it was already counted on the day it was finished.
        if let Some((on, hours)) = j.pending.and_then(|p| pending.get(&p)) {
            facts = finished(facts, j, on.unwrap_or(b.today), *hours);
        }
        let d = &b.defs[&j.def];
        out.extend(calc::ahead(&facts, to, 5000).into_iter().filter(|on| *on >= from).map(|on| Turn {
            on,
            job: Some(j.id),
            vessel: j.vessel,
            name: Cow::Borrowed(&d.name),
            part: Cow::Borrowed(&b.parts[&j.part].name),
            rank: d.rank,
            done: false,
            cost: d.cost.unwrap_or(0.0),
            flags: j.flags,
        }));
    }
    let (rank, flag) = (a["rank"].as_i64(), s(a, "flag"));
    out.retain(|t| rank.is_none_or(|r| t.rank == Some(r)) && (flag.is_empty() || t.flags.has(&flag)));
    Ok(out)
}

/// The facts of a job once it is finished on a day.
pub fn finished<'a>(facts: Facts<'a>, j: &Job, on: Date, hours: Option<f64>) -> Facts<'a> {
    let created = if j.base.due.is_none() { j.base.on.unwrap_or(facts.created) } else { facts.created };
    Facts { base: Base { on: Some(on), hours, due: j.due.planned.or(Some(on)) }, created, moved_on: None, moved_hours: None, ..facts }
}

pub fn year(app: &App, a: &Value) -> Rpc {
    let b = app.book()?;
    let year = a["year"].as_i64().unwrap_or(i64::from(b.today.year()));
    let (from, to) = (when(year, 1, 1)?, when(year, 12, 31)?);
    let some: Vec<_> = b.vessels.iter().filter(|v| a["vessel"].as_i64().is_none_or(|x| x == v.id) && (s(a, "team").is_empty() || v.team == s(a, "team"))).collect();
    let all = turns(app, &b, a, &some.iter().map(|v| v.id).collect::<Vec<_>>(), from, to)?;
    let row = |v: &&crate::book::Vessel| {
        let mut weeks = [[0i64; 4]; 12];
        let mut costs = [0f64; 12];
        for t in all.iter().filter(|t| t.vessel == v.id) {
            weeks[t.on.month0() as usize][calc::week(t.on)] += 1;
            costs[t.on.month0() as usize] += t.cost;
        }
        let total: i64 = weeks.iter().flatten().sum();
        let over = |cost: f64| v.budget.is_some_and(|b| cost > b);
        let colors: Vec<&str> = weeks.iter().flatten().map(|n| calc::week_color(*n, total)).collect();
        let months: Vec<Value> = (0..12).map(|m| {
            let bars: Vec<Value> = (0..4).map(|w| json!({ "n": weeks[m][w], "color": colors[m * 4 + w] })).collect();
            json!({ "n": weeks[m].iter().sum::<i64>(), "cost": num(costs[m]), "over": over(costs[m]), "weeks": bars })
        }).collect();
        let stays = b.stays.get(&v.id).into_iter().flatten().filter(|s| s.start <= to && s.end >= from);
        let band = colors.iter().find(|c| **c == "red").or(colors.iter().find(|c| **c == "orange"));
        json!({ "id": v.id, "n": total, "cost": num(costs.iter().sum()), "over": costs.iter().any(|c| over(*c)), "band": band, "months": months,
            "stays": stays.map(|s| json!({ "id": s.id, "kind": s.kind, "place": s.place, "start_on": s.start, "end_on": s.end })).collect::<Vec<_>>() })
    };
    Ok(json!({ "year": year, "rows": some.iter().map(row).collect::<Vec<_>>() }))
}

pub fn month(app: &App, a: &Value) -> Rpc {
    let b = app.book()?;
    let month = a["month"].as_u64().and_then(|m| u32::try_from(m).ok()).unwrap_or(0);
    let from = when(a["year"].as_i64().unwrap_or(0), month, 1)?;
    let mut rows = turns(app, &b, a, &[id(a, "vessel")?], from, calc::month_end(from.year(), month))?;
    rows.sort_by(|a, b| (a.on, &a.name, a.job).cmp(&(b.on, &b.name, b.job)));
    let row = |t: Turn| json!({ "job": t.job, "on": t.on, "name": t.name, "component_name": t.part, "rank": t.rank, "done": t.done, "cost": num(t.cost), "flags": t.flags.json() });
    Ok(json!({ "rows": rows.into_iter().map(row).collect::<Vec<_>>() }))
}

pub fn stays(app: &App, a: &Value) -> Rpc {
    let b = app.book()?;
    let some = b.vessels.iter().filter(|v| a["vessel"].as_i64().is_none_or(|x| x == v.id));
    let rows = some.flat_map(|v| b.stays.get(&v.id).into_iter().flatten().map(move |s| json!({ "id": s.id, "vessel": v.id, "kind": s.kind, "place": s.place, "start_on": s.start, "end_on": s.end })));
    Ok(json!({ "rows": rows.collect::<Vec<_>>() }))
}

/// The next three days of a cycle that is being written. `id` is the definition it belongs to.
pub fn due_preview(app: &App, a: &Value) -> Rpc {
    let b = app.book()?;
    let intervals = Interval::list(&a["intervals"]).ok_or(user("error.intervals"))?;
    let start = day(&a["start_on"])?;
    let mine = a["id"].as_i64().and_then(|d| b.jobs.iter().find(|j| j.def == d));
    let facts = match mine {
        Some(j) => Facts { intervals: &intervals, start: j.start_on.or(start), moved_on: None, moved_hours: None, ..b.facts(j) },
        None => {
            let part = a["component"].as_i64().and_then(|p| b.parts.get(&p));
            let facts = Facts { start, ..b.fresh(&intervals, part.map(|p| p.id), part.and_then(|p| p.vessel)) };
            // A shared part has no counter of its own to ask.
            if part.is_none_or(|p| p.vessel.is_none()) && facts.readings.is_none() { Facts { readings: Some(&[]), ..facts } } else { facts }
        }
    };
    let next = calc::ahead(&facts, calc::plus(b.today, 365_000), 3);
    Ok(json!({ "problem": if next.is_empty() { calc::due(&facts).problem } else { None }, "next": next }))
}
