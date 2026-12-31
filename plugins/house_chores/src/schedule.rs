//! The plan of the coming days: making it again, moving its lines by hand, and what one day looks like.
use crate::clean;
use crate::db;
use crate::house::{Desk, House, Member, Task};
use crate::planner::{self, Ask, Slot};
use crate::rpc::{Out, Rpc, int, s, user};
use crate::time::{AHEAD, clock_of, day_of, plus, read_clock, read_day, start_of, weekday};
use chrono::{Datelike, NaiveDate};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, PartialEq, Hash)]
pub struct Line {
    pub id: i64,
    pub task: i64,
    pub member: i64,
    pub day: NaiveDate,
    pub pinned: bool,
    pub remind: Option<String>,
    pub reminded: Option<NaiveDate>,
}

pub fn lines(c: &Connection) -> Out<Vec<Line>> {
    let all = db::all(c, "SELECT id, task, member, day, pinned, remind, reminded FROM plan ORDER BY day, id", [], |r| {
        let (day, reminded): (String, Option<String>) = (r.get(3)?, r.get(6)?);
        let line = Line {
            id: r.get(0)?,
            task: r.get(1)?,
            member: r.get(2)?,
            day: read_day(&day).unwrap_or_default(),
            pinned: r.get(4)?,
            remind: r.get(5)?,
            reminded: reminded.and_then(|d| read_day(&d)),
        };
        Ok(line)
    })?;
    Ok(all)
}

/// The line a limited person did waits out of sight: it comes back when the work is turned down.
fn hidden(house: &House, l: &Line) -> bool {
    house.task(l.task).and_then(|t| t.wait.as_ref()).is_some_and(|w| day_of(w.at) == l.day)
}

/// What is left to do on a day, room by room.
pub fn left(c: &Connection, house: &House, day: NaiveDate) -> Out<Vec<Line>> {
    let mut found: Vec<Line> = lines(c)?.into_iter().filter(|l| l.day == day && !hidden(house, l)).collect();
    found.sort_by_key(|l| (house.task(l.task).map(|t| t.room), l.id));
    Ok(found)
}

/// Tasks a person took off a day, so that they do not come back to it by themselves.
pub fn skipped(c: &Connection, day: NaiveDate) -> Out<Vec<i64>> {
    Ok(db::all(c, "SELECT task FROM skips WHERE day = ?1 ORDER BY task", [day.to_string()], |r| r.get(0))?)
}

struct Did {
    record: i64,
    task: Option<i64>,
    member: Option<i64>,
    points: i64,
    waiting: bool,
    names: [String; 3],
}

fn did(c: &Connection, day: NaiveDate) -> Out<Vec<Did>> {
    let sql = "SELECT id, task, member, points, waiting, task_name, room_name, member_name FROM records WHERE at >= ?1 AND at < ?2 ORDER BY at, id";
    Ok(db::all(c, sql, [start_of(day), start_of(plus(day, 1))], |r| {
        Ok(Did { record: r.get(0)?, task: r.get(1)?, member: r.get(2)?, points: r.get(3)?, waiting: r.get(4)?, names: [r.get(5)?, r.get(6)?, r.get(7)?] })
    })?)
}

// ---------- making the plan ----------

/// Plans freely from `from` on. On the days before it nothing moves; only the task `only` may be added.
pub fn replan(d: &Desk, from: NaiveDate, only: Option<i64>) -> Out<()> {
    let house = d.house()?;
    let today = house.today;
    for t in house.tasks.iter().filter(|t| t.rotate) {
        d.c.execute("UPDATE tasks SET turn = ?2 WHERE id = ?1 AND turn IS NOT ?2", params![t.id, t.turn])?;
    }
    let all = lines(d.c)?;
    let (shown, stays): (Vec<&Line>, Vec<&Line>) = all.iter().filter(|l| l.day >= today).partition(|l| !hidden(&house, l));
    let free = |l: &&&Line| l.day >= from && !l.pinned;
    let fixed: Vec<Slot> = shown.iter().filter(|l| !free(l)).map(|l| Slot { task: l.task, member: l.member, day: l.day }).collect();
    let done: Vec<(i64, i64)> = did(d.c, today)?.iter().filter_map(|x| Some((x.member?, x.points))).collect();
    let skips: HashSet<(i64, NaiveDate)> =
        db::all(d.c, "SELECT task, day FROM skips", [], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))?.into_iter().filter_map(|(t, day)| Some((t, read_day(&day)?))).collect();
    let (people, jobs) = (house.people(), house.jobs());
    let mut made = planner::plan(&Ask { today, from, only, people: &people, jobs: &jobs, fixed: &fixed, done: &done, skips: &skips });
    // A line that comes out the same keeps its id, so a card that is open on a screen stays good.
    for l in shown.iter().filter(free) {
        match made.iter().position(|m| m.task == l.task && m.day == l.day && m.member == l.member) {
            Some(i) => drop(made.remove(i)),
            None => drop(d.c.execute("DELETE FROM plan WHERE id = ?1", [l.id])?),
        }
    }
    for m in made.iter().filter(|m| !stays.iter().any(|l| l.task == m.task && l.day == m.day)) {
        d.c.execute("INSERT INTO plan (task, member, day) VALUES (?1, ?2, ?3)", params![m.task, m.member, m.day.to_string()])?;
    }
    if from <= today {
        db::put_setting(d.c, "stale", &json!(false))?;
    }
    Ok(())
}

/// The day changed, or the points of a weekday did.
pub fn behind(c: &Connection, today: NaiveDate) -> Out<bool> {
    Ok(db::setting(c, "planned")? != json!(today.to_string()) || db::setting(c, "stale")? == json!(true))
}

pub fn catch_up(d: &Desk) -> Out<()> {
    let today = d.today();
    if !behind(d.c, today)? {
        return Ok(());
    }
    if db::setting(d.c, "planned")? != json!(today.to_string()) {
        turn_day(d, today)?;
    }
    replan(d, today, None)
}

/// Pinned lines nobody did come along to today, one for each task. The rest of the past goes.
fn turn_day(d: &Desk, today: NaiveDate) -> Out<()> {
    let house = d.house()?;
    let mut all = lines(d.c)?;
    all.reverse();
    let mut here: HashSet<i64> = all.iter().filter(|l| l.day == today && l.pinned).map(|l| l.task).collect();
    let mut along = vec![];
    for l in all.iter().filter(|l| l.day < today) {
        d.c.execute("DELETE FROM plan WHERE id = ?1", [l.id])?;
        if l.pinned && !hidden(&house, l) && here.insert(l.task) {
            along.push(l);
        }
    }
    for l in along.into_iter().rev() {
        d.c.execute("DELETE FROM plan WHERE task = ?1 AND day = ?2", params![l.task, today.to_string()])?;
        insert(d.c, &Line { day: today, ..l.clone() })?;
    }
    d.c.execute("DELETE FROM plan WHERE day >= ?1 AND NOT pinned", [plus(today, AHEAD as i64).to_string()])?;
    d.c.execute("DELETE FROM skips WHERE day < ?1", [today.to_string()])?;
    db::put_setting(d.c, "planned", &json!(today.to_string()))?;
    Ok(())
}

// ---------- moving lines by hand ----------

/// A line that moves gets a new id, so a card drawn before cannot act on it.
fn insert(c: &Connection, l: &Line) -> Out<i64> {
    let sql = "INSERT INTO plan (task, member, day, pinned, remind, reminded) VALUES (?1, ?2, ?3, ?4, ?5, ?6)";
    c.execute(sql, params![l.task, l.member, l.day.to_string(), l.pinned, l.remind, l.reminded.map(|d| d.to_string())])?;
    Ok(c.last_insert_rowid())
}

fn line(c: &Connection, id: Option<i64>) -> Out<Line> {
    lines(c)?.into_iter().find(|l| Some(l.id) == id).ok_or_else(|| user("error.moved"))
}

pub fn line_json(l: &Line) -> Value {
    json!({ "task": l.task, "member": l.member, "day": l.day.to_string(), "pinned": l.pinned, "remind": l.remind })
}

/// Puts a task on a person's day with a pin. A task is on a day only once, and one to do once is on one day only.
/// Gives the lines it took the place of.
pub fn put(d: &Desk, t: &Task, member: i64, day: NaiveDate, remind: Option<String>) -> Out<(i64, Vec<Line>)> {
    let once = t.kind() == crate::house::Type::Once;
    let old: Vec<Line> = lines(d.c)?.into_iter().filter(|l| l.task == t.id && (once || l.day == day)).collect();
    for l in &old {
        d.c.execute("DELETE FROM plan WHERE id = ?1", [l.id])?;
    }
    d.c.execute("DELETE FROM skips WHERE task = ?1 AND day = ?2", params![t.id, day.to_string()])?;
    let id = insert(d.c, &Line { id: 0, task: t.id, member, day, pinned: true, remind, reminded: None })?;
    Ok((id, old))
}

fn skip(d: &Desk, task: i64, day: NaiveDate) -> Out<()> {
    d.c.execute("INSERT OR IGNORE INTO skips (task, day) VALUES (?1, ?2)", params![task, day.to_string()])?;
    Ok(())
}

pub fn in_reach(d: &Desk, day: NaiveDate) -> bool {
    let today = d.today();
    day >= today && day < plus(today, AHEAD as i64)
}

/// Moves a line to another person or day, or off its day when `to` is nobody. What came before goes into `undo`.
pub fn shift(d: &Desk, house: &House, l: &Line, to: Option<(i64, NaiveDate)>) -> Out<Value> {
    let task = house.task(l.task).ok_or_else(|| user("error.moved"))?;
    d.c.execute("DELETE FROM plan WHERE id = ?1", [l.id])?;
    let Some((member, day)) = to else {
        skip(d, l.task, l.day)?;
        return Ok(json!({ "drop": [], "put": [line_json(l)], "skipped": [[l.task, l.day.to_string()]] }));
    };
    let (id, old) = put(d, task, member, day, l.remind.clone())?;
    let back: Vec<Value> = std::iter::once(l).chain(&old).map(line_json).collect();
    if day != l.day {
        skip(d, l.task, l.day)?;
    }
    Ok(json!({ "drop": [id], "put": back, "skipped": if day == l.day { json!([]) } else { json!([[l.task, l.day.to_string()]]) } }))
}

fn give(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    d.free(&house)?;
    let l = line(d.c, int(&args["id"]))?;
    if args["to"].is_null() {
        return remove(d, args);
    }
    let to = int(&args["to"]).filter(|id| house.member(*id).is_some()).ok_or_else(|| user("error.member"))?;
    Ok(json!({ "undo": shift(d, &house, &l, Some((to, l.day)))? }))
}

fn remove(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    d.free(&house)?;
    let l = line(d.c, int(&args["id"]))?;
    let undo = shift(d, &house, &l, None)?;
    replan(d, plus(l.day, 1), None)?;
    Ok(json!({ "undo": undo }))
}

fn restore(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    d.free(&house)?;
    let undo = &args["undo"];
    for id in undo["drop"].as_array().into_iter().flatten().filter_map(int) {
        d.c.execute("DELETE FROM plan WHERE id = ?1", [id])?;
    }
    for x in undo["skipped"].as_array().into_iter().flatten() {
        d.c.execute("DELETE FROM skips WHERE task = ?1 AND day = ?2", params![int(&x[0]), x[1].as_str()])?;
    }
    let mut first = None;
    for x in undo["put"].as_array().into_iter().flatten() {
        let (Some(task), Some(member), Some(day)) = (int(&x["task"]), int(&x["member"]), read_day(&s(x, "day"))) else { continue };
        let done = house.task(task).is_none_or(|t| t.done_today && day == house.today);
        if done || house.member(member).is_none() || !in_reach(d, day) {
            continue;
        }
        d.c.execute("DELETE FROM plan WHERE task = ?1 AND day = ?2", params![task, day.to_string()])?;
        let remind = x["remind"].as_str().filter(|t| read_clock(t).is_some()).map(String::from);
        insert(d.c, &Line { id: 0, task, member, day, pinned: x["pinned"].as_bool().unwrap_or(false), remind, reminded: None })?;
        first = first.min(Some(day)).or(Some(day));
    }
    if let Some(day) = first {
        replan(d, plus(day, 1), None)?;
    }
    Ok(json!({}))
}

fn add(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    d.free(&house)?;
    let day = read_day(&s(args, "day")).filter(|x| in_reach(d, *x)).ok_or_else(|| user("error.day"))?;
    let member = int(&args["member"]).filter(|id| house.member(*id).is_some()).ok_or_else(|| user("error.member"))?;
    let tasks: Vec<i64> = args["tasks"].as_array().into_iter().flatten().filter_map(int).collect();
    if tasks.is_empty() {
        return Err(user("error.nothing"));
    }
    let mut n = 0;
    for id in tasks {
        let task = house.task(id).ok_or_else(|| user("error.gone"))?;
        if task.wait.is_some() {
            return Err(user("error.waiting"));
        }
        let old = lines(d.c)?.into_iter().find(|l| l.task == id && l.day == day);
        if old.as_ref().is_some_and(|l| l.member == member && l.pinned) {
            continue;
        }
        put(d, task, member, day, old.and_then(|l| l.remind))?;
        n += 1;
    }
    replan(d, plus(day, 1), None)?;
    Ok(json!({ "n": n }))
}

fn pin(d: &Desk, args: &Value) -> Rpc {
    d.free(&d.house()?)?;
    let l = line(d.c, int(&args["id"]))?;
    d.c.execute("UPDATE plan SET pinned = ?2 WHERE id = ?1", params![l.id, args["pinned"].as_bool().unwrap_or(true)])?;
    Ok(json!({}))
}

fn remind(d: &Desk, args: &Value) -> Rpc {
    d.free(&d.house()?)?;
    let l = line(d.c, int(&args["id"]))?;
    let at = args["at"].as_str();
    if let Some(at) = at {
        let clock = read_clock(at).ok_or_else(|| user("error.time"))?;
        if l.day == d.today() && clock <= clock_of(d.now) {
            return Err(user("error.time"));
        }
    }
    // The pin keeps the line, and its time with it, when the plan is made again.
    d.c.execute("UPDATE plan SET remind = ?2, reminded = NULL, pinned = pinned OR ?2 IS NOT NULL WHERE id = ?1", params![l.id, at])?;
    Ok(json!({}))
}

pub fn change(d: &Desk, name: &str, args: &Value) -> Rpc {
    match name {
        "plan.give" => give(d, args),
        "plan.add" => add(d, args),
        "plan.remove" => remove(d, args),
        "plan.restore" => restore(d, args),
        "plan.pin" => pin(d, args),
        "plan.remind" => remind(d, args),
        _ => {
            d.free(&d.house()?)?;
            replan(d, d.today(), None)?;
            Ok(json!({}))
        }
    }
}

// ---------- one day ----------

/// Whose day is asked for. None: everyone's. A limited person sees their own.
fn whose(house: &House, me: Option<&Member>, args: &Value) -> Option<i64> {
    match me {
        Some(m) if m.limited => Some(m.id),
        _ if args["all"].as_bool().unwrap_or(false) => None,
        _ => int(&args["member"]).filter(|id| house.member(*id).is_some()).or(me.map(|m| m.id)),
    }
}

fn asked_day(d: &Desk, args: &Value) -> Out<NaiveDate> {
    match args["day"].as_str() {
        Some(text) => read_day(text).ok_or_else(|| user("error.day")),
        None => Ok(d.today()),
    }
}

pub fn day(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    let me = d.me(&house)?.and_then(|id| house.member(id));
    let day = asked_day(d, args)?;
    let who = whose(&house, me, args);
    let is = |id: Option<i64>| who.is_none() || who == id;
    let effort = |l: &Line| house.task(l.task).map_or(0, |t| t.effort);
    let rows = left(d.c, &house, day)?;
    let did = did(d.c, day)?;
    let done: i64 = did.iter().filter(|x| is(x.member)).map(|x| x.points).sum();
    let total = done + rows.iter().filter(|l| is(Some(l.member))).map(effort).sum::<i64>();
    let loads: BTreeMap<String, Value> = house
        .members
        .iter()
        .map(|m| {
            let used = did.iter().filter(|x| x.member == Some(m.id)).map(|x| x.points).sum::<i64>() + rows.iter().filter(|l| l.member == m.id).map(effort).sum::<i64>();
            (m.id.to_string(), json!({ "used": used, "cap": m.points[weekday(day)] }))
        })
        .collect();
    let taken: BTreeMap<String, i64> = rows.iter().map(|l| (l.task.to_string(), l.member)).collect();
    let zero = who.and_then(|id| house.member(id)).is_some_and(|m| m.points.iter().all(|p| *p == 0));
    let row = |l: &Line| json!({ "id": l.id, "task": l.task, "member": l.member, "pinned": l.pinned, "remind": l.remind });
    let done_row = |x: &Did| {
        let name = x.member.and_then(|id| house.member(id)).map_or(&x.names[2], |m| &m.name);
        json!({ "record": x.record, "task": x.task, "name": x.names[0], "room_name": x.names[1], "member": x.member, "member_name": name, "points": x.points, "waiting": x.waiting })
    };
    Ok(json!({ "day": day.to_string(), "points": { "done": done, "total": total, "pct": clean::share(done, total) }, "zero": zero,
        "rows": rows.iter().filter(|l| is(Some(l.member))).map(row).collect::<Vec<_>>(), "did": did.iter().filter(|x| is(x.member)).map(done_row).collect::<Vec<_>>(),
        "loads": loads, "taken": taken }))
}

pub fn text(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    let me = d.me(&house)?.and_then(|id| house.member(id));
    let day = asked_day(d, args)?;
    let who = whose(&house, me, args);
    let t = |key: &str, vars: &[(&str, String)]| d.env.texts.t(&d.env.lang, key, vars);
    let nth = |key: &str, n: usize| t(key, &[]).split('|').nth(n).unwrap_or_default().trim().to_string();
    let date = t("share.date", &[("month", nth("share.months", day.month0() as usize)), ("d", day.day().to_string()), ("weekday", nth("share.weekdays", weekday(day)))]);
    let title = match who.and_then(|id| house.member(id)) {
        Some(m) => t("share.mine", &[("date", date), ("name", m.name.clone())]),
        None => t("share.all", &[("date", date)]),
    };
    let rows: Vec<Line> = left(d.c, &house, day)?.into_iter().filter(|l| house.task(l.task).is_some_and(|t| t.wait.is_none())).collect();
    let tasks = |l: &Line| house.task(l.task).map(|t| (t.name.clone(), house.room(t.room).map(|r| (r.id, r.name.clone())).unwrap_or_default()));
    let mut parts = vec![title];
    match who {
        Some(id) => {
            let mut at = None;
            for (name, room) in rows.iter().filter(|l| l.member == id).filter_map(tasks) {
                if at != Some(room.0) {
                    parts.push(format!("\n{}", room.1));
                    at = Some(room.0);
                }
                parts.push(format!("- {name}"));
            }
        }
        None => {
            for m in &house.members {
                let own: Vec<String> = rows.iter().filter(|l| l.member == m.id).filter_map(tasks).map(|(name, room)| format!("- {name} ({})", room.1)).collect();
                if !own.is_empty() {
                    parts.push(format!("\n{}", m.name));
                    parts.extend(own);
                }
            }
        }
    }
    if parts.len() == 1 {
        parts.push(format!("\n{}", t("share.none", &[])));
    }
    Ok(json!({ "text": parts.join("\n") }))
}
