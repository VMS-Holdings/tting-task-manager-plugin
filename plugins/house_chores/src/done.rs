//! Marking tasks done, the check of what a limited person did, and taking a record back.
use crate::db;
use crate::house::{Desk, House, Member, Task, Type};
use crate::planner::next_turn;
use crate::rpc::{Out, Rpc, int, user};
use crate::schedule;
use crate::time::{clock_of, day_of, moment, plus, read_day, start_of};
use chrono::NaiveDate;
use rusqlite::{Row, params};
use serde_json::{Value, json};

/// How far back a task can be marked done.
const BACK: i64 = 365;

pub enum Saved {
    /// It was done on that day already.
    Again(NaiveDate),
    New {
        record: i64,
        wait: bool,
        points: i64,
    },
}

pub struct Record {
    pub id: i64,
    pub task: Option<i64>,
    pub member: Option<i64>,
    pub at: i64,
    pub points: i64,
    pub waiting: bool,
    pub task_name: String,
    pub member_name: String,
    turn_before: Option<i64>,
}

impl Record {
    fn of(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Record {
            id: r.get(0)?,
            task: r.get(1)?,
            member: r.get(2)?,
            at: r.get(3)?,
            points: r.get(4)?,
            waiting: r.get(5)?,
            task_name: r.get(6)?,
            member_name: r.get(7)?,
            turn_before: r.get(8)?,
        })
    }
}

pub fn record(d: &Desk, id: Option<i64>) -> Out<Option<Record>> {
    Ok(db::one(d.c, "SELECT id, task, member, at, points, waiting, task_name, member_name, turn_before FROM records WHERE id = ?1", [id], Record::of)?)
}

pub fn on_day(d: &Desk, task: i64, day: NaiveDate) -> Out<bool> {
    let span = params![task, start_of(day), start_of(plus(day, 1))];
    Ok(db::count(d.c, "SELECT count(*) FROM records WHERE task = ?1 AND at >= ?2 AND at < ?3", span)? > 0)
}

/// What a finished task changes besides its own record: the turn, a task to do once, and the lines of the plan it was for.
fn settle(d: &Desk, house: &House, task: &Task, id: i64, who: i64, at: i64) -> Out<()> {
    let day = day_of(at);
    if task.kind() == Type::Once {
        d.c.execute("UPDATE tasks SET ended = 1 WHERE id = ?1", [task.id])?;
        d.c.execute("DELETE FROM plan WHERE task = ?1", [task.id])?;
        return Ok(());
    }
    // Something written down late about an older day does not move the turn.
    let newest = db::count(d.c, "SELECT count(*) FROM records WHERE task = ?1 AND NOT waiting AND id <> ?2 AND at > ?3", params![task.id, id, at])? == 0;
    if let Some(turn) = task.turn.filter(|_| newest) {
        d.c.execute("UPDATE records SET turn_before = ?2 WHERE id = ?1", params![id, turn])?;
        d.c.execute("UPDATE tasks SET turn = ?2 WHERE id = ?1", params![task.id, next_turn(&house.able(task), who, turn)])?;
    }
    let due = d.house()?.task(task.id).and_then(Task::due_day).is_some_and(|due| due <= house.today);
    let until = if due { day } else { house.today };
    d.c.execute("DELETE FROM plan WHERE task = ?1 AND day >= ?2 AND day <= ?3", params![task.id, day.to_string(), until.to_string()])?;
    Ok(())
}

/// Writes down that `who` did the task. The plan is not made again here.
pub fn write(d: &Desk, who: &Member, task: i64, day: Option<NaiveDate>, again: bool) -> Out<Saved> {
    let house = d.house()?;
    let t = house.task(task).ok_or_else(|| user("error.gone"))?;
    if t.wait.is_some() {
        return Err(user("error.waiting"));
    }
    let day = day.unwrap_or(house.today);
    if day > house.today || day < plus(house.today, -BACK) {
        return Err(user("error.day"));
    }
    if !again && on_day(d, task, day)? {
        return Ok(Saved::Again(day));
    }
    let at = if day == house.today { d.now } else { moment(day, clock_of(d.now)) };
    let room = house.room(t.room).map(|r| r.name.as_str()).unwrap_or_default();
    // It counts after the base of the task even when the clock of the computer was set back.
    let sql = "INSERT INTO records (task, member, room, at, noted, points, waiting, task_name, room_name, member_name, sample)
        VALUES (?1, ?2, ?3, ?4, max(?5, (SELECT base_set FROM tasks WHERE id = ?1)), ?6, ?7, ?8, ?9, ?10, ?11)";
    d.c.execute(sql, params![t.id, who.id, t.room, at, d.now, t.effort, who.limited, t.name, room, who.name, t.sample && who.sample])?;
    let id = d.c.last_insert_rowid();
    if !who.limited {
        settle(d, &house, t, id, who.id, at)?;
    }
    Ok(Saved::New { record: id, wait: who.limited, points: t.effort })
}

fn done(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    let who = d.who(&house)?;
    let day = match &args["day"] {
        Value::Null => None,
        text => Some(text.as_str().and_then(read_day).ok_or_else(|| user("error.day"))?),
    };
    let task = int(&args["task"]).ok_or_else(|| user("error.gone"))?;
    match write(d, &who, task, day, args["again"].as_bool().unwrap_or(false))? {
        Saved::Again(day) => Ok(json!({ "again": true, "day": day.to_string() })),
        Saved::New { record, wait, points } => {
            schedule::replan(d, plus(house.today, 1), None)?;
            Ok(json!({ "record": record, "wait": wait, "points": points }))
        }
    }
}

fn review(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    d.free(&house)?;
    let r = record(d, int(&args["record"]))?.filter(|r| r.waiting).ok_or_else(|| user("error.handled"))?;
    let ok = args["ok"].as_bool().ok_or_else(|| user("error.failed"))?;
    if ok {
        d.c.execute("UPDATE records SET waiting = 0 WHERE id = ?1", [r.id])?;
        if let (Some(task), Some(who)) = (r.task.and_then(|id| house.task(id)), r.member) {
            settle(d, &house, task, r.id, who, r.at)?;
        }
    } else {
        d.c.execute("DELETE FROM records WHERE id = ?1", [r.id])?;
    }
    schedule::replan(d, plus(house.today, 1), r.task.filter(|_| !ok))?;
    Ok(json!({ "points": if ok { r.points } else { 0 } }))
}

fn delete(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    d.free(&house)?;
    let r = record(d, int(&args["id"]))?.ok_or_else(|| user("error.gone"))?;
    d.c.execute("DELETE FROM records WHERE id = ?1", [r.id])?;
    if let Some(task) = r.task.filter(|_| !r.waiting) {
        d.c.execute("UPDATE tasks SET ended = 0 WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM records WHERE task = ?1 AND NOT waiting)", [task])?;
        let last = db::count(d.c, "SELECT count(*) FROM records WHERE task = ?1 AND NOT waiting AND (at, id) > (?2, ?3)", params![task, r.at, r.id])? == 0;
        if let Some(turn) = r.turn_before.filter(|_| last) {
            d.c.execute("UPDATE tasks SET turn = ?2 WHERE id = ?1", params![task, turn])?;
        }
    }
    schedule::replan(d, plus(house.today, 1), r.task)?;
    Ok(json!({}))
}

pub fn change(d: &Desk, name: &str, args: &Value) -> Rpc {
    match name {
        "done" => done(d, args),
        "review" => review(d, args),
        _ => delete(d, args),
    }
}
