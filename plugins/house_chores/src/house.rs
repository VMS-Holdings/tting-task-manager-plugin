//! The house as it is saved: people, rooms and tasks, and what follows from them. Everything else reads it here.
use crate::app::Env;
use crate::clean;
use crate::db;
use crate::planner::{Job, Who, after};
use crate::rpc::{Out, Rpc, user};
use crate::time::{HOUR, day_of, plus, start_of};
use chrono::{Datelike, NaiveDate};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub const KINDS: [&str; 15] =
    ["bedroom", "kids", "bathroom", "toilet", "dining", "hall", "wardrobe", "kitchen", "office", "living", "laundry", "garage", "house", "garden", "custom"];
/// From this many days past the due day a dirty task is called late.
const LATE_DAYS: i64 = 3;
const DIRTY: i64 = 25;

/// One piece of work: the data, the moment, and who is doing it.
pub struct Desk<'a> {
    pub c: &'a Connection,
    pub env: &'a Env,
    pub now: i64,
    /// Without one, the person who uses the screen now.
    pub by: Option<i64>,
}

#[derive(Clone)]
pub struct Member {
    pub id: i64,
    pub name: String,
    pub photo: String,
    pub leader: bool,
    pub limited: bool,
    pub hint: String,
    pub points: [i64; 7],
    pub alarm: Option<String>,
    pub alarmed: Option<NaiveDate>,
    pub rev: i64,
    pub sample: bool,
}

#[derive(Clone)]
pub struct Room {
    pub id: i64,
    pub kind: String,
    pub name: String,
    pub members: Vec<i64>,
    pub rev: i64,
    pub sample: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Type {
    Repeat,
    Once,
    Demand,
}

impl Type {
    pub fn name(self) -> &'static str {
        match self {
            Type::Repeat => "repeat",
            Type::Once => "once",
            Type::Demand => "demand",
        }
    }
}

#[derive(Clone)]
pub struct Wait {
    pub record: i64,
    pub member: i64,
    pub at: i64,
}

#[derive(Clone)]
pub struct Task {
    pub id: i64,
    pub room: i64,
    pub name: String,
    pub every: Option<i64>,
    pub unit: Option<String>,
    pub due: Option<NaiveDate>,
    pub effort: i64,
    pub memo: String,
    pub made: i64,
    /// The people are chosen for this task and not taken from its room.
    pub own: bool,
    pub members: Vec<i64>,
    pub rotate: bool,
    pub turn: Option<i64>,
    pub must: bool,
    pub days: Option<Vec<usize>>,
    pub months: Option<Vec<u32>>,
    pub rev: i64,
    pub sample: bool,
    pub last: Option<i64>,
    pub done_today: bool,
    pub wait: Option<Wait>,
}

impl Task {
    pub fn kind(&self) -> Type {
        if self.every.is_some() {
            Type::Repeat
        } else if self.due.is_some() {
            Type::Once
        } else {
            Type::Demand
        }
    }

    pub fn hours(&self) -> Option<i64> {
        Some(clean::hours(self.every?, self.unit.as_deref().unwrap_or("day")))
    }

    /// The day it has to be done, for a task that has one.
    pub fn due_day(&self) -> Option<NaiveDate> {
        match self.hours() {
            Some(h) => Some(clean::due_day(day_of(self.last?), h / 24, self.days.as_deref())),
            None => self.due,
        }
    }

    pub fn paused(&self, today: NaiveDate) -> bool {
        self.months.as_ref().is_some_and(|m| !m.contains(&today.month()))
    }

    fn resumes(&self, today: NaiveDate) -> Option<u32> {
        let months = self.months.as_ref().filter(|_| self.paused(today))?;
        months.iter().find(|m| **m > today.month()).or(months.first()).copied()
    }

    pub fn clean(&self, now: i64) -> Option<i64> {
        if self.paused(day_of(now)) {
            return None;
        }
        match self.hours() {
            Some(h) => Some(clean::pct(now - self.last?, h * HOUR)),
            None => Some(clean::pct(now - self.made, clean::once_period(self.made, self.due?))),
        }
    }

    fn late(&self, now: i64) -> bool {
        let over = |due: NaiveDate| (day_of(now) - due).num_days() >= LATE_DAYS;
        self.clean(now).is_some_and(|c| c <= DIRTY) && self.due_day().is_some_and(over)
    }

    pub fn weekly(&self) -> f64 {
        self.hours().map_or(0.0, |h| clean::weekly(h, self.effort, self.days.as_ref().map(Vec::len)))
    }
}

pub struct House {
    pub now: i64,
    pub today: NaiveDate,
    pub members: Vec<Member>,
    pub rooms: Vec<Room>,
    /// Tasks still to do: one to do once leaves when it is done.
    pub tasks: Vec<Task>,
}

fn day(text: Option<String>) -> Option<NaiveDate> {
    crate::time::read_day(&text?)
}

impl House {
    pub fn load(c: &Connection, now: i64) -> Out<House> {
        let today = day_of(now);
        let members = db::all(c, "SELECT id, name, photo, leader, limited, hint, points, alarm, alarmed, rev, sample FROM members ORDER BY id", [], |r| {
            Ok(Member {
                id: r.get(0)?,
                name: r.get(1)?,
                photo: r.get(2)?,
                leader: r.get(3)?,
                limited: r.get(4)?,
                hint: r.get(5)?,
                points: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or([0; 7]),
                alarm: r.get(7)?,
                alarmed: day(r.get(8)?),
                rev: r.get(9)?,
                sample: r.get(10)?,
            })
        })?;
        let pairs = |sql: &str| -> Out<HashMap<i64, Vec<i64>>> {
            let mut out: HashMap<i64, Vec<i64>> = HashMap::new();
            for (of, member) in db::all(c, sql, [], |r| Ok((r.get(0)?, r.get(1)?)))? {
                out.entry(of).or_default().push(member);
            }
            Ok(out)
        };
        let mut of_room = pairs("SELECT room, member FROM room_members ORDER BY member")?;
        let rooms = db::all(c, "SELECT id, kind, name, rev, sample FROM rooms ORDER BY id", [], |r| {
            let id = r.get(0)?;
            Ok(Room { id, kind: r.get(1)?, name: r.get(2)?, members: of_room.remove(&id).unwrap_or_default(), rev: r.get(3)?, sample: r.get(4)? })
        })?;
        let mut of_task = pairs("SELECT task, member FROM task_members ORDER BY member")?;
        let last: HashMap<i64, i64> =
            db::all(c, "SELECT r.task, max(r.at) FROM records r JOIN tasks t ON t.id = r.task WHERE NOT r.waiting AND r.noted >= t.base_set GROUP BY r.task", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?
            .into_iter()
            .collect();
        let today_span = [start_of(today), start_of(plus(today, 1))];
        let did: HashSet<i64> =
            db::all(c, "SELECT task FROM records WHERE NOT waiting AND at >= ?1 AND at < ?2 AND task IS NOT NULL", today_span, |r| r.get(0))?.into_iter().collect();
        let mut waits: HashMap<i64, Wait> = db::all(c, "SELECT task, id, member, at FROM records WHERE waiting AND task IS NOT NULL AND member IS NOT NULL", [], |r| {
            Ok((r.get(0)?, Wait { record: r.get(1)?, member: r.get(2)?, at: r.get(3)? }))
        })?
        .into_iter()
        .collect();
        let sql = "SELECT id, room, name, every, unit, due, effort, memo, made, base, own, rotate, turn, must, days, months, rev, sample FROM tasks WHERE NOT ended ORDER BY id";
        let tasks = db::all(c, sql, [], |r| {
            let id = r.get(0)?;
            Ok(Task {
                id,
                room: r.get(1)?,
                name: r.get(2)?,
                every: r.get(3)?,
                unit: r.get(4)?,
                due: day(r.get(5)?),
                effort: r.get(6)?,
                memo: r.get(7)?,
                made: r.get(8)?,
                own: r.get(10)?,
                members: of_task.remove(&id).unwrap_or_default(),
                rotate: r.get(11)?,
                turn: r.get(12)?,
                must: r.get(13)?,
                days: r.get::<_, Option<String>>(14)?.and_then(|t| serde_json::from_str(&t).ok()),
                months: r.get::<_, Option<String>>(15)?.and_then(|t| serde_json::from_str(&t).ok()),
                rev: r.get(16)?,
                sample: r.get(17)?,
                last: last.get(&id).copied().max(r.get(9)?),
                done_today: did.contains(&id),
                wait: waits.remove(&id),
            })
        })?;
        let mut house = House { now, today, members, rooms, tasks };
        for i in 0..house.tasks.len() {
            house.tasks[i].turn = house.turn(&house.tasks[i]);
        }
        Ok(house)
    }

    pub fn member(&self, id: i64) -> Option<&Member> {
        self.members.iter().find(|m| m.id == id)
    }

    pub fn room(&self, id: i64) -> Option<&Room> {
        self.rooms.iter().find(|r| r.id == id)
    }

    pub fn task(&self, id: i64) -> Option<&Task> {
        self.tasks.iter().find(|t| t.id == id)
    }

    /// The people chosen for the task or for its room. None: anyone.
    pub fn chosen(&self, t: &Task) -> Vec<i64> {
        if t.own && !t.members.is_empty() { t.members.clone() } else { self.room(t.room).map(|r| r.members.clone()).unwrap_or_default() }
    }

    pub fn able(&self, t: &Task) -> Vec<i64> {
        let chosen = self.chosen(t);
        if chosen.is_empty() { self.members.iter().map(|m| m.id).collect() } else { chosen }
    }

    /// When the one whose turn it was is not among them any more, the turn goes to the next.
    fn turn(&self, t: &Task) -> Option<i64> {
        if !t.rotate {
            return None;
        }
        let able = self.able(t);
        t.turn.filter(|id| able.contains(id)).or_else(|| after(&able, t.turn.unwrap_or(0)))
    }

    pub fn may(&self, t: &Task, member: i64) -> bool {
        if t.rotate { t.turn == Some(member) } else { self.able(t).contains(&member) }
    }

    pub fn people(&self) -> Vec<Who> {
        self.members.iter().map(|m| Who { id: m.id, points: m.points }).collect()
    }

    pub fn jobs(&self) -> Vec<Job> {
        let job = |t: &Task| Job {
            id: t.id,
            effort: t.effort,
            period: t.hours().map(|h| h / 24),
            due: t.due,
            last: t.last.map(day_of),
            weekdays: t.days.clone(),
            months: t.months.clone(),
            must: t.must,
            able: self.able(t),
            turn: t.turn,
            waiting: t.wait.is_some(),
        };
        self.tasks.iter().map(job).collect()
    }

    pub fn need(&self) -> i64 {
        clean::need(self.tasks.iter().filter(|t| !t.paused(self.today)).map(Task::weekly))
    }

    pub fn have(&self) -> i64 {
        self.members.iter().flat_map(|m| m.points).sum()
    }

    pub fn floor(&self) -> i64 {
        let daily = self.tasks.iter().filter(|t| t.hours() == Some(24) && t.days.is_none() && !t.paused(self.today));
        clean::floor(daily.map(|t| t.effort).sum(), self.members.len())
    }

    fn room_clean(&self, id: i64) -> Option<i64> {
        let all: Vec<i64> = self.tasks.iter().filter(|t| t.room == id).filter_map(|t| t.clean(self.now)).collect();
        (!all.is_empty()).then(|| (all.iter().sum::<i64>() as f64 / all.len() as f64).round() as i64)
    }

    pub fn member_json(&self, m: &Member) -> Value {
        let role = if m.leader {
            "leader"
        } else if m.limited {
            "limited"
        } else {
            "member"
        };
        json!({ "id": m.id, "name": m.name, "photo": m.photo, "role": role, "hint": m.hint, "points": m.points, "alarm": m.alarm, "rev": m.rev, "sample": m.sample })
    }

    pub fn room_json(&self, r: &Room) -> Value {
        json!({ "id": r.id, "kind": r.kind, "name": r.name, "members": r.members, "count": self.tasks.iter().filter(|t| t.room == r.id).count(),
            "clean": self.room_clean(r.id), "rev": r.rev, "sample": r.sample })
    }

    pub fn task_json(&self, t: &Task, me: Option<i64>) -> Value {
        let wait = t.wait.as_ref().map(|w| json!({ "record": w.record, "member": w.member, "at": w.at }));
        let state = t.hours().and_then(|h| Some(clean::state(self.now - t.last?, h * HOUR)));
        json!({ "id": t.id, "room": t.room, "name": t.name, "type": t.kind().name(), "every": t.every, "unit": t.unit, "due": t.due.map(|d| d.to_string()),
            "effort": t.effort, "memo": t.memo, "follow": !t.own, "members": t.members, "able": self.chosen(t), "rotate": t.rotate, "turn": t.turn, "must": t.must,
            "days": t.days, "months": t.months, "paused": t.paused(self.today), "resumes": t.resumes(self.today), "last": t.last,
            "last_day": t.last.map(|at| day_of(at).to_string()), "clean": t.clean(self.now), "late": t.late(self.now), "state": state, "wait": wait,
            "done_today": t.done_today, "mine": me.is_some_and(|id| self.may(t, id)), "rev": t.rev, "sample": t.sample })
    }
}

impl Desk<'_> {
    pub fn today(&self) -> NaiveDate {
        day_of(self.now)
    }

    pub fn house(&self) -> Out<House> {
        House::load(self.c, self.now)
    }

    /// Who does this: the one given, else the one who uses the screen, else the leader.
    pub fn me(&self, house: &House) -> Out<Option<i64>> {
        if self.by.is_some() {
            return Ok(self.by.filter(|id| house.member(*id).is_some()));
        }
        let kept = db::setting(self.c, "view")?["me"].as_i64().filter(|id| house.member(*id).is_some());
        Ok(kept.or_else(|| house.members.iter().find(|m| m.leader).map(|m| m.id)))
    }

    pub fn who(&self, house: &House) -> Out<Member> {
        self.me(house)?.and_then(|id| house.member(id).cloned()).ok_or_else(|| user("error.member"))
    }

    /// Stops a limited person: they only do their own tasks.
    pub fn free(&self, house: &House) -> Out<Member> {
        let who = self.who(house)?;
        if who.limited { Err(user("error.not_allowed")) } else { Ok(who) }
    }

    pub fn state(&self) -> Rpc {
        let rev = db::rev(self.c)?;
        let h = self.house()?;
        let me = self.me(&h)?;
        let view = db::setting(self.c, "view")?;
        let on = |k: &str| view[k].as_bool().unwrap_or(false);
        let (need, have) = (h.need(), h.have());
        let sample = h.members.iter().any(|m| m.sample) || h.rooms.iter().any(|r| r.sample) || h.tasks.iter().any(|t| t.sample);
        Ok(json!({ "rev": rev, "today": h.today.to_string(), "now": h.now, "sample": sample, "sound": self.env.config["sound"].as_bool().unwrap_or(true), "me": me,
            "view": { "room_sort": on("room_sort"), "task_sort": view["task_sort"], "mine": on("mine"), "all": on("all") },
            "members": h.members.iter().map(|m| h.member_json(m)).collect::<Vec<_>>(), "rooms": h.rooms.iter().map(|r| h.room_json(r)).collect::<Vec<_>>(),
            "tasks": h.tasks.iter().map(|t| h.task_json(t, me)).collect::<Vec<_>>(), "need": need, "have": have, "short": (need - have).max(0), "floor": h.floor(),
            "waiting": db::count(self.c, "SELECT count(*) FROM records WHERE waiting", [])? }))
    }
}
