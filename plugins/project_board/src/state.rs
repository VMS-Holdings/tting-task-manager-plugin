//! What the screen shows, as it is in the file now.
use crate::board::{Board, Task};
use crate::ctx::{Ctx, iso};
use crate::day;
use crate::fix::{self, View};
use crate::forecast::{self, Load, Spot, Status};
use crate::rpc::{Out, Rpc};
use crate::{db, draft, edit, job, sample};
use rusqlite::Connection;
use serde_json::{Value, json};

/// Working days until the goal day of each example goal.
const TRIES: [(&str, i64); 3] = [("a", 20), ("b", 30), ("c", 25)];
pub const TABS: [&str; 3] = ["board", "timeline", "status"];

pub fn seen(c: &Connection) -> Out<Option<i64>> {
    let last = db::setting(c, "seen")?.as_i64().unwrap_or(0);
    Ok(db::one(c, "SELECT id FROM projects ORDER BY id = ?1 DESC, id LIMIT 1", [last], |r| r.get(0))?)
}

pub fn look(c: &Connection, project: Option<i64>, tab: Option<&str>) -> Out<()> {
    if let Some(id) = project {
        db::put_setting(c, "seen", &json!(edit::project_of(c, "projects", id)?))?;
    }
    if let Some(tab) = tab.filter(|t| TABS.contains(t)) {
        db::put_setting(c, "tab", &json!(tab))?;
    }
    Ok(())
}

/// Tasks that are not archived, by stage and place. What is done: the latest first.
pub fn ordered(b: &Board) -> Vec<&Task> {
    let mut all: Vec<&Task> = b.live().collect();
    all.sort_by_key(|t| (b.stage_at(t.stage), std::cmp::Reverse(t.done_on)));
    all
}

pub fn mark(b: &Board, ctx: &Ctx, t: &Task) -> Option<&'static str> {
    if b.done(t) {
        return Some("done");
    }
    let due = t.due?;
    Some(if due < ctx.cal.today {
        "late"
    } else if due <= day::plus(ctx.cal.today, 1) {
        "soon"
    } else {
        "later"
    })
}

fn task(view: &View, ctx: &Ctx, t: &Task) -> Value {
    let b = view.b;
    let before = &view.g.before[&t.id];
    let dates = view.dates.get(&t.id);
    json!({
        "id": t.id, "title": t.title, "note": t.note, "stage": t.stage, "start": iso(t.start), "due": iso(t.due), "days": t.span(&ctx.cal.off),
        "person": t.person, "label": t.label, "before": before, "after": view.g.after[&t.id],
        "waits": before.iter().filter(|p| b.task(**p).is_ok_and(|p| !b.done(p))).count(),
        "checks": t.checks.iter().map(|c| json!({ "id": c.id, "text": c.text, "done": c.done })).collect::<Vec<_>>(),
        "blocked": t.blocked, "doneOn": iso(t.done_on), "done": b.done(t), "mark": mark(b, ctx, t),
        "lateDays": if b.done(t) { 0 } else { t.due.map_or(0, |d| ctx.cal.late(d)) },
        "from": iso(dates.map(|d| d.0)), "to": iso(dates.map(|d| d.1)),
    })
}

fn status(b: &Board, s: &Status) -> Value {
    let spot = |s: &Spot| json!({ "kind": s.kind, "text": s.text, "task": s.task, "person": s.person });
    let load = |p: &Load| json!({ "id": p.id, "name": p.name, "open": p.open, "days": p.days, "late": p.late, "overlap": p.overlap });
    json!({
        "percent": s.percent, "done": s.done, "total": s.total, "should": { "done": s.should.0, "total": s.should.1 }, "finish": iso(s.finish), "gap": s.gap,
        "allDone": s.all_done(), "lastDone": iso(s.last_done), "spots": s.spots.iter().map(spot).collect::<Vec<_>>(), "people": s.people.iter().map(load).collect::<Vec<_>>(),
        "stages": b.stages.iter().map(|s| json!({ "id": s.id, "name": s.name, "count": b.live().filter(|t| t.stage == Some(s.id)).count() })).collect::<Vec<_>>(),
    })
}

fn project(c: &Connection, ctx: &Ctx, b: &Board) -> Out<Value> {
    let view = View::of(b, &ctx.cal);
    let s = forecast::status(b, &view.g, ctx, &view.dates);
    let hidden = db::setting(c, "band")?[b.id.to_string()] == day::write(ctx.cal.today);
    let band = (!hidden && (s.late > 0 || s.gap.is_some_and(|g| g > 0))).then(|| json!({ "finish": iso(s.finish), "gap": s.gap, "late": s.late }));
    let count = |f: &dyn Fn(&Task) -> bool| b.live().filter(|t| f(t)).count();
    let kind = |i: usize| if i == 0 { "first" } else if i + 1 == b.stages.len() { "last" } else { "mid" };
    Ok(json!({
        "id": b.id, "name": b.name, "goal": b.goal, "start": day::write(b.start), "due": iso(b.due), "sample": b.sample,
        "people": b.people.iter().map(|p| json!({ "id": p.id, "name": p.name, "role": p.role, "count": count(&|t| t.person == Some(p.id)) })).collect::<Vec<_>>(),
        "labels": b.labels.iter().map(|l| json!({ "id": l.id, "name": l.name, "color": l.color, "count": count(&|t| t.label == Some(l.id)) })).collect::<Vec<_>>(),
        "stages": b.stages.iter().enumerate().map(|(i, s)| json!({ "id": s.id, "name": s.name, "folded": s.folded, "kind": kind(i), "count": count(&|t| t.stage == Some(s.id)) })).collect::<Vec<_>>(),
        "tasks": ordered(b).into_iter().map(|t| task(&view, ctx, t)).collect::<Vec<_>>(),
        "archived": b.tasks.iter().filter(|t| !t.live()).map(|t| json!({ "id": t.id, "title": t.title, "on": iso(t.archived_on) })).collect::<Vec<_>>(),
        "status": status(b, &s), "band": band, "offer": fix::offer(b, &ctx.cal),
    }))
}

fn projects(c: &Connection) -> Out<Vec<Value>> {
    let sql = "SELECT p.id, p.name, p.due, p.sample, count(t.done_on), count(t.id) FROM projects p LEFT JOIN tasks t ON t.project = p.id AND t.archived_on IS NULL GROUP BY p.id ORDER BY p.id";
    Ok(db::all(c, sql, [], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "due": r.get::<_, Option<String>>(2)?, "sample": r.get::<_, bool>(3)?, "done": r.get::<_, i64>(4)?, "total": r.get::<_, i64>(5)? }))
    })?)
}

/// Every project in a line.
pub fn brief(c: &Connection, ctx: &Ctx) -> Rpc {
    let row = |id: i64| {
        let b = Board::load(c, id)?;
        let view = View::of(&b, &ctx.cal);
        let s = forecast::status(&b, &view.g, ctx, &view.dates);
        Ok(json!({ "id": b.id, "name": b.name, "due": iso(b.due), "sample": b.sample, "percent": s.percent, "done": s.done, "total": s.total, "late": s.late, "finish": iso(s.finish), "gap": s.gap, "allDone": s.all_done() }))
    };
    let ids = db::all(c, "SELECT id FROM projects ORDER BY id", [], |r| r.get(0))?;
    Ok(json!({ "rev": db::rev(c)?, "today": day::write(ctx.cal.today), "seen": seen(c)?, "projects": ids.into_iter().map(row).collect::<Out<Vec<_>>>()? }))
}

fn tries(ctx: &Ctx) -> Vec<Value> {
    let cal = &ctx.cal;
    let one = |(key, days): (&str, i64)| {
        let say = |what: &str| ctx.say(&format!("plan.try_{key}.{what}"), &[]);
        json!({ "key": key, "name": say("name"), "goal": say("goal"), "people": say("people"), "start": day::write(cal.today), "due": day::write(cal.off.step(cal.base(), days)) })
    };
    TRIES.into_iter().map(one).collect()
}

pub fn all(c: &Connection, ctx: &Ctx) -> Rpc {
    let today = day::write(ctx.cal.today);
    let form = Some(db::setting(c, "form")?).filter(|f| !f.is_null()).unwrap_or_else(|| json!({ "goal": "", "start": today, "due": null, "people": "", "name": "" }));
    let mut job = job::get(c)?;
    if let Some(j) = job.as_object_mut() {
        j.remove("n");
    }
    let shown = match seen(c)? {
        Some(id) => project(c, ctx, &Board::load(c, id)?)?,
        None => Value::Null,
    };
    Ok(json!({
        "rev": db::rev(c)?, "today": today, "base": day::write(ctx.cal.base()), "off": ctx.cal.off.0, "tab": db::setting(c, "tab")?.as_str().unwrap_or(TABS[0]),
        "projects": projects(c)?, "sample": sample::find(c)?, "touched": sample::touched(c)?, "tries": tries(ctx), "form": form,
        "draft": draft::view(c, ctx)?, "job": job, "undo": edit::last(c)?.map(|(id, _)| id), "project": shown,
    }))
}
