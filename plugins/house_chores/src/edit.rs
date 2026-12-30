//! Making, changing and removing people, rooms and tasks. Every value is checked here, whoever sends it.
use crate::clean::{self, UNITS};
use crate::db;
use crate::house::{Desk, House, KINDS, Member, Task, Type};
use crate::rpc::{Out, Rpc, int, s, user};
use crate::schedule;
use crate::time::{HOUR, clock_of, read_clock, read_day};
use crate::words::folded;
use chrono::NaiveDate;
use rusqlite::{Connection, params};
use serde_json::{Value, json};

pub const MEMBER_NAME: usize = 20;
pub const ROOM_NAME: usize = 40;
pub const TASK_NAME: usize = 60;
const MEMO: usize = 500;
const HINT: usize = 200;
const MEMBERS: usize = 20;
const ROOMS: usize = 60;
const TASKS: i64 = 1000;
const FACES: i64 = 12;
/// A picture of 192 px is far below this.
const PHOTO: usize = 600_000;
const POINTS: i64 = 99;

pub fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn same(a: &str, b: &str) -> bool {
    folded(&squeeze(a)) == folded(&squeeze(b))
}

fn name(args: &Value, most: usize) -> Out<String> {
    let name = squeeze(&s(args, "name"));
    match name.chars().count() {
        0 => Err(user("error.name")),
        n if n > most => Err(user("error.name_long")),
        _ => Ok(name),
    }
}

/// The people named in `args`, in the order they were made.
fn people(house: &House, v: &Value) -> Out<Vec<i64>> {
    let mut ids = v.as_array().into_iter().flatten().map(|x| int(x).filter(|id| house.member(*id).is_some())).collect::<Option<Vec<i64>>>().ok_or_else(|| user("error.member"))?;
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

/// Without `rev` the last one to save wins.
fn unchanged(args: &Value, rev: i64) -> Out<()> {
    if int(&args["rev"]).is_some_and(|r| r != rev) { Err(user("error.changed")) } else { Ok(()) }
}

// ---------- people ----------

fn photo(house: &House, args: &Value) -> Out<String> {
    let given = s(args, "photo");
    if given.is_empty() {
        let free = |n: &i64| !house.members.iter().any(|m| m.photo == format!("face:{n}"));
        return Ok(format!("face:{}", (1..=FACES).find(free).unwrap_or(1)));
    }
    let face = given.strip_prefix("face:").and_then(|n| n.parse::<i64>().ok()).is_some_and(|n| (1..=FACES).contains(&n));
    let picture = ["png", "jpeg", "webp", "gif"].iter().any(|k| given.starts_with(&format!("data:image/{k};base64,")));
    if face || (picture && given.len() <= PHOTO) { Ok(given) } else { Err(user("error.image")) }
}

fn hint(args: &Value) -> Out<String> {
    let hint = s(args, "hint");
    if hint.chars().count() > HINT { Err(user("error.text_long")) } else { Ok(hint) }
}

fn free_name(house: &House, name: &str, but: Option<i64>) -> Out<()> {
    if house.members.iter().any(|m| Some(m.id) != but && same(&m.name, name)) { Err(user("error.name_taken")) } else { Ok(()) }
}

fn start(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    if let Some(leader) = house.members.iter().find(|m| m.leader) {
        return Ok(json!({ "id": leader.id }));
    }
    member_add(d, &json!({ "name": args["name"] }))
}

/// The first person of a house leads it.
fn member_add(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    let first = house.members.is_empty();
    if !first {
        d.free(&house)?;
    }
    if house.members.len() >= MEMBERS {
        return Err(user("error.many_members"));
    }
    let name = name(args, MEMBER_NAME)?;
    free_name(&house, &name, None)?;
    let limited = args["limited"].as_bool().unwrap_or(false) && !first;
    d.c.execute("INSERT INTO members (name, photo, leader, limited, hint) VALUES (?1, ?2, ?3, ?4, ?5)", params![name, photo(&house, args)?, first, limited, hint(args)?])?;
    let id = d.c.last_insert_rowid();
    schedule::replan(d, house.today, None)?;
    Ok(json!({ "id": id }))
}

fn target<'a>(house: &'a House, args: &Value) -> Out<&'a Member> {
    int(&args["id"]).and_then(|id| house.member(id)).ok_or_else(|| user("error.gone"))
}

fn member_update(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    let (me, m) = (d.free(&house)?, target(&house, args)?);
    if !me.leader && me.id != m.id {
        return Err(user("error.leader_only"));
    }
    unchanged(args, m.rev)?;
    let name = name(args, MEMBER_NAME)?;
    free_name(&house, &name, Some(m.id))?;
    let photo = if s(args, "photo") == m.photo { m.photo.clone() } else { photo(&house, args)? };
    let limited = args["limited"].as_bool().unwrap_or(m.limited);
    let hint = if args["hint"].is_null() { m.hint.clone() } else { hint(args)? };
    if m.leader && limited {
        return Err(user("error.leader_stays"));
    }
    if !me.leader && (limited != m.limited || hint != m.hint) {
        return Err(user("error.leader_only"));
    }
    d.c.execute("UPDATE members SET name = ?2, photo = ?3, limited = ?4, hint = ?5, rev = rev + 1 WHERE id = ?1", params![m.id, name, photo, limited, hint])?;
    Ok(json!({}))
}

/// Tasks whose last chosen person left follow their room again.
pub fn follow_rooms(c: &Connection) -> Out<()> {
    c.execute("UPDATE tasks SET own = 0 WHERE own AND NOT EXISTS (SELECT 1 FROM task_members WHERE task = tasks.id)", [])?;
    Ok(())
}

fn member_delete(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    let me = d.free(&house)?;
    if !me.leader {
        return Err(user("error.leader_only"));
    }
    let m = target(&house, args)?;
    if m.leader {
        return Err(user("error.leader_stays"));
    }
    d.c.execute("DELETE FROM records WHERE member = ?1 AND waiting", [m.id])?;
    d.c.execute("DELETE FROM members WHERE id = ?1", [m.id])?;
    follow_rooms(d.c)?;
    schedule::replan(d, house.today, None)?;
    Ok(json!({}))
}

/// The plan is made again at the next read: a person turns seven of these wheels in a row.
fn member_points(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    d.free(&house)?;
    let m = target(&house, args)?;
    let points = int(&args["points"]).filter(|n| (0..=POINTS).contains(n)).ok_or_else(|| user("error.points"))?;
    let weekday = int(&args["weekday"]).filter(|n| (0..7).contains(n)).ok_or_else(|| user("error.days"))?;
    let mut all = m.points;
    all[weekday as usize] = points;
    if all != m.points {
        d.c.execute("UPDATE members SET points = ?2 WHERE id = ?1", params![m.id, json!(all).to_string()])?;
        db::put_setting(d.c, "stale", &json!(true))?;
    }
    Ok(json!({}))
}

fn member_alarm(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    let (me, m) = (d.who(&house)?, target(&house, args)?);
    if me.limited && me.id != m.id {
        return Err(user("error.not_allowed"));
    }
    let alarm = args["alarm"].as_str();
    let clock = alarm.map(|a| read_clock(a).ok_or_else(|| user("error.failed"))).transpose()?;
    // A time that is gone today starts tomorrow.
    let alarmed = clock.filter(|t| *t <= clock_of(d.now)).map(|_| house.today.to_string());
    d.c.execute("UPDATE members SET alarm = ?2, alarmed = ?3 WHERE id = ?1", params![m.id, alarm, alarmed])?;
    Ok(json!({}))
}

// ---------- rooms ----------

fn kind(args: &Value) -> Out<String> {
    let kind = s(args, "kind");
    if KINDS.contains(&kind.as_str()) { Ok(kind) } else { Err(user("error.room")) }
}

fn set_people(c: &Connection, of: &str, id: i64, members: &[i64]) -> Out<()> {
    c.execute(&format!("DELETE FROM {of}_members WHERE {of} = ?1"), [id])?;
    for m in members {
        c.execute(&format!("INSERT INTO {of}_members ({of}, member) VALUES (?1, ?2)"), [id, *m])?;
    }
    Ok(())
}

pub fn new_room(d: &Desk, house: &House, args: &Value) -> Out<i64> {
    if db::count(d.c, "SELECT count(*) FROM rooms", [])? as usize >= ROOMS {
        return Err(user("error.many_rooms"));
    }
    let (kind, name, members) = (kind(args)?, name(args, ROOM_NAME)?, people(house, &args["members"])?);
    d.c.execute("INSERT INTO rooms (kind, name) VALUES (?1, ?2)", [kind, name])?;
    let id = d.c.last_insert_rowid();
    set_people(d.c, "room", id, &members)?;
    Ok(id)
}

fn room_add(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    d.free(&house)?;
    let id = new_room(d, &house, args)?;
    for t in args["tasks"].as_array().into_iter().flatten() {
        new_task(d, &house, id, t)?;
    }
    schedule::replan(d, house.today, None)?;
    Ok(json!({ "id": id }))
}

fn room_copy(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    d.free(&house)?;
    let from = int(&args["from"]).and_then(|id| house.room(id)).ok_or_else(|| user("error.gone"))?;
    let id = new_room(d, &house, &json!({ "kind": from.kind, "name": args["name"], "members": from.members }))?;
    for t in house.tasks.iter().filter(|t| t.room == from.id) {
        few_tasks(d)?;
        let sql = "INSERT INTO tasks (room, name, every, unit, due, effort, memo, made, base, base_set, own, rotate, turn, must, days, months)
            SELECT ?2, name, every, unit, due, effort, memo, made, ?3, ?4, own, rotate, turn, must, days, months FROM tasks WHERE id = ?1";
        d.c.execute(sql, params![t.id, id, t.last, d.now])?;
        set_people(d.c, "task", d.c.last_insert_rowid(), &t.members)?;
    }
    schedule::replan(d, house.today, None)?;
    Ok(json!({ "id": id }))
}

fn room_update(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    d.free(&house)?;
    let r = int(&args["id"]).and_then(|id| house.room(id)).ok_or_else(|| user("error.gone"))?;
    unchanged(args, r.rev)?;
    let (kind, name, members) = (kind(args)?, name(args, ROOM_NAME)?, people(&house, &args["members"])?);
    d.c.execute("UPDATE rooms SET kind = ?2, name = ?3, rev = rev + 1 WHERE id = ?1", params![r.id, kind, name])?;
    if members != r.members {
        set_people(d.c, "room", r.id, &members)?;
        schedule::replan(d, house.today, None)?;
    }
    Ok(json!({}))
}

fn room_delete(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    d.free(&house)?;
    let r = int(&args["id"]).and_then(|id| house.room(id)).ok_or_else(|| user("error.gone"))?;
    d.c.execute("DELETE FROM rooms WHERE id = ?1", [r.id])?;
    schedule::replan(d, house.today, None)?;
    Ok(json!({}))
}

// ---------- tasks ----------

/// What a person fills in for a task, after the checks.
#[derive(Clone, PartialEq)]
struct Form {
    kind: Type,
    name: String,
    every: Option<i64>,
    unit: Option<String>,
    due: Option<NaiveDate>,
    effort: i64,
    memo: String,
    members: Vec<i64>,
    rotate: bool,
    must: bool,
    days: Option<Vec<i64>>,
    months: Option<Vec<i64>>,
}

/// Chosen numbers, sorted. Switched on with none chosen is an error.
fn chosen(v: &Value, low: i64, high: i64, error: &str) -> Out<Option<Vec<i64>>> {
    let Some(list) = v.as_array() else { return Ok(None) };
    let mut all = list.iter().map(|x| int(x).filter(|n| (low..=high).contains(n))).collect::<Option<Vec<i64>>>().ok_or_else(|| user(error))?;
    all.sort_unstable();
    all.dedup();
    if all.is_empty() { Err(user(error)) } else { Ok(Some(all)) }
}

impl Form {
    fn of(t: &Task) -> Form {
        Form {
            kind: t.kind(),
            name: t.name.clone(),
            every: t.every,
            unit: t.unit.clone(),
            due: t.due,
            effort: t.effort,
            memo: t.memo.clone(),
            members: if t.own { t.members.clone() } else { vec![] },
            rotate: t.rotate,
            must: t.must,
            days: t.days.as_ref().map(|d| d.iter().map(|n| *n as i64).collect()),
            months: t.months.as_ref().map(|m| m.iter().map(|n| i64::from(*n)).collect()),
        }
    }

    /// `old`: the task that is changed. It keeps its type, and a due day that is over by now.
    fn read(house: &House, v: &Value, old: Option<&Task>) -> Out<Form> {
        let kind = match (old, s(v, "type").as_str()) {
            (Some(t), _) => t.kind(),
            (None, "once") => Type::Once,
            (None, "demand") => Type::Demand,
            (None, "repeat" | "") => Type::Repeat,
            _ => return Err(user("error.failed")),
        };
        let (repeat, once) = (kind == Type::Repeat, kind == Type::Once);
        let unit = s(v, "unit");
        let every = int(&v["every"]).filter(|n| (1..=999).contains(n) && UNITS.contains(&unit.as_str()));
        let due = read_day(&s(v, "due")).filter(|d| *d >= house.today || old.is_some_and(|t| t.due == Some(*d)));
        let memo = s(v, "memo");
        if repeat && every.is_none() {
            return Err(user("error.every"));
        }
        if once && due.is_none() {
            return Err(user("error.due"));
        }
        if memo.chars().count() > MEMO {
            return Err(user("error.memo"));
        }
        let follow = v["follow"].as_bool().unwrap_or(false);
        Ok(Form {
            kind,
            name: name(v, TASK_NAME)?,
            every: every.filter(|_| repeat),
            unit: repeat.then_some(unit),
            due: due.filter(|_| once),
            effort: if v["effort"].is_null() { Some(1) } else { int(&v["effort"]).filter(|n| (1..=3).contains(n)) }.ok_or_else(|| user("error.effort"))?,
            memo,
            members: if follow { vec![] } else { people(house, &v["members"])? },
            rotate: repeat && v["rotate"].as_bool().unwrap_or(false),
            must: kind != Type::Demand && v["must"].as_bool().unwrap_or(false),
            days: if repeat { chosen(&v["days"], 0, 6, "error.days")? } else { None },
            months: if repeat { chosen(&v["months"], 1, 12, "error.months")? } else { None },
        })
    }

    fn period(&self) -> i64 {
        clean::hours(self.every.unwrap_or(1), self.unit.as_deref().unwrap_or("day")) * HOUR
    }
}

fn few_tasks(d: &Desk) -> Out<()> {
    if db::count(d.c, "SELECT count(*) FROM tasks WHERE NOT ended", [])? >= TASKS { Err(user("error.many_tasks")) } else { Ok(()) }
}

fn list<T: Into<Value> + Clone>(v: &Option<Vec<T>>) -> Option<String> {
    v.as_ref().map(|l| Value::from(l.clone()).to_string())
}

pub fn new_task(d: &Desk, house: &House, room: i64, v: &Value) -> Out<i64> {
    let f = Form::read(house, v, None)?;
    few_tasks(d)?;
    let state = v["state"].as_f64().unwrap_or(0.5).clamp(0.0, 1.0);
    let base = (f.kind == Type::Repeat).then(|| clean::base(d.now, state, f.period()));
    let sql = "INSERT INTO tasks (room, name, every, unit, due, effort, memo, made, base, base_set, own, rotate, turn, must, days, months)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?8, ?10, ?11, ?12, ?13, ?14, ?15)";
    let due = f.due.map(|x| x.to_string());
    let turn = int(&v["turn"]).filter(|_| f.rotate);
    d.c.execute(sql, params![room, f.name, f.every, f.unit, due, f.effort, f.memo, d.now, base, !f.members.is_empty(), f.rotate, turn, f.must, list(&f.days), list(&f.months)])?;
    let id = d.c.last_insert_rowid();
    set_people(d.c, "task", id, &f.members)?;
    Ok(id)
}

fn task_add(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    d.free(&house)?;
    let room = int(&args["room"]).filter(|id| house.room(*id).is_some()).ok_or_else(|| user("error.room"))?;
    let tasks = args["tasks"].as_array().cloned().unwrap_or_else(|| vec![args["task"].clone()]);
    if tasks.is_empty() {
        return Err(user("error.nothing"));
    }
    let ids = tasks.iter().map(|t| new_task(d, &house, room, t)).collect::<Out<Vec<i64>>>()?;
    if let Some(plan) = args.get("plan").filter(|p| p.is_object()) {
        let day = read_day(&s(plan, "day")).filter(|x| schedule::in_reach(d, *x)).ok_or_else(|| user("error.day"))?;
        let member = int(&plan["member"]).filter(|id| house.member(*id).is_some()).ok_or_else(|| user("error.member"))?;
        let house = d.house()?;
        for t in house.tasks.iter().filter(|t| ids.contains(&t.id)) {
            schedule::put(d, t, member, day, None)?;
        }
    }
    schedule::replan(d, house.today, None)?;
    Ok(json!({ "id": ids[0], "ids": ids }))
}

fn task_update(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    d.free(&house)?;
    let t = int(&args["id"]).and_then(|id| house.task(id)).ok_or_else(|| user("error.gone"))?;
    unchanged(args, t.rev)?;
    let v = &args["task"];
    let room = if args["room"].is_null() { t.room } else { int(&args["room"]).filter(|id| house.room(*id).is_some()).ok_or_else(|| user("error.room"))? };
    let (f, old) = (Form::read(&house, v, Some(t))?, Form::of(t));
    let sql = "UPDATE tasks SET room = ?2, name = ?3, every = ?4, unit = ?5, due = ?6, effort = ?7, memo = ?8, own = ?9, rotate = ?10, must = ?11, days = ?12, months = ?13,
        rev = rev + 1 WHERE id = ?1";
    let due = f.due.map(|x| x.to_string());
    d.c.execute(sql, params![t.id, room, f.name, f.every, f.unit, due, f.effort, f.memo, !f.members.is_empty(), f.rotate, f.must, list(&f.days), list(&f.months)])?;
    set_people(d.c, "task", t.id, &f.members)?;
    let state = v["state"].as_f64().filter(|_| f.kind == Type::Repeat);
    if let Some(state) = state {
        // Later than every record so far, so none of them moves the bar the person just set.
        let sql = "UPDATE tasks SET base = ?2, base_set = max(?3, (SELECT ifnull(max(noted), 0) + 1 FROM records WHERE task = ?1)) WHERE id = ?1";
        d.c.execute(sql, params![t.id, clean::base(d.now, state.clamp(0.0, 1.0), f.period()), d.now])?;
    }
    let turn = int(&v["turn"]).filter(|_| f.rotate);
    if let Some(turn) = turn {
        d.c.execute("UPDATE tasks SET turn = ?2 WHERE id = ?1", [t.id, turn])?;
        d.c.execute("UPDATE records SET turn_before = NULL WHERE task = ?1", [t.id])?;
    }
    let words_only = Form { name: old.name.clone(), memo: old.memo.clone(), ..f } == old && room == t.room && state.is_none() && turn.is_none();
    if !words_only {
        schedule::replan(d, house.today, None)?;
    }
    Ok(json!({}))
}

fn task_delete(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    d.free(&house)?;
    let t = int(&args["id"]).and_then(|id| house.task(id)).ok_or_else(|| user("error.gone"))?;
    d.c.execute("DELETE FROM tasks WHERE id = ?1", [t.id])?;
    schedule::replan(d, house.today, None)?;
    Ok(json!({}))
}

// ---------- the screen ----------

fn view_set(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    let mut view = db::setting(d.c, "view")?;
    if !view.is_object() {
        view = json!({});
    }
    if let Some(me) = args.get("me") {
        view["me"] = json!(int(me).filter(|id| house.member(*id).is_some()).ok_or_else(|| user("error.member"))?);
    }
    for key in ["room_sort", "mine", "all"] {
        if let Some(on) = args[key].as_bool() {
            view[key] = json!(on);
        }
    }
    if let Some(sort) = args.get("task_sort") {
        view["task_sort"] = if matches!(sort.as_str(), Some("dirty" | "hard" | "often" | "name")) { sort.clone() } else { Value::Null };
    }
    db::put_setting(d.c, "view", &view)?;
    Ok(json!({}))
}

pub fn change(d: &Desk, name: &str, args: &Value) -> Rpc {
    match name {
        "start" => start(d, args),
        "view.set" => view_set(d, args),
        "member.add" => member_add(d, args),
        "member.update" => member_update(d, args),
        "member.delete" => member_delete(d, args),
        "member.points" => member_points(d, args),
        "member.alarm" => member_alarm(d, args),
        "room.add" => room_add(d, args),
        "room.copy" => room_copy(d, args),
        "room.update" => room_update(d, args),
        "room.delete" => room_delete(d, args),
        "task.add" => task_add(d, args),
        "task.update" => task_update(d, args),
        _ => task_delete(d, args),
    }
}
