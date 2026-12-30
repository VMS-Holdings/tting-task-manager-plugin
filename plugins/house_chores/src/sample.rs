//! A made-up family to look around with. Every day in it counts back from the day it is loaded.
use crate::db;
use crate::edit::follow_rooms;
use crate::house::Desk;
use crate::rpc::{Out, Rpc, user};
use crate::schedule;
use crate::time::{HOUR, clock_of, moment, plus, start_of, weekday};
use chrono::{Datelike, NaiveTime, Timelike};
use rusqlite::params;
use serde_json::json;

const DAY: i64 = 24 * HOUR;
const FACES: [&str; 4] = ["face:1", "face:2", "face:3", "face:10"];
const POINTS: [[i64; 7]; 4] = [[11, 11, 11, 11, 11, 12, 12], [7, 7, 7, 7, 7, 9, 9], [4; 7], [3; 7]];
/// Kind and the people, by their place in the family.
const ROOMS: [(&str, &[usize]); 6] = [("kitchen", &[]), ("living", &[]), ("bathroom", &[]), ("bedroom", &[0, 1]), ("kids", &[2, 3]), ("garden", &[])];
const SUMMER: [u32; 6] = [4, 5, 6, 7, 8, 9];
const WINTER: [u32; 6] = [1, 2, 3, 10, 11, 12];

/// `did`: how many days ago, and who. `old`: days since the last time, for a task without a record.
#[derive(Clone, Copy)]
struct Seed {
    room: usize,
    name: &'static str,
    every: i64,
    unit: &'static str,
    effort: i64,
    own: &'static [usize],
    did: &'static [(i64, usize)],
    old: i64,
    must: bool,
    rotate: bool,
    days: &'static [usize],
    memo: &'static str,
}

const fn seed(room: usize, name: &'static str, every: (i64, &'static str), effort: i64, own: &'static [usize], did: &'static [(i64, usize)]) -> Seed {
    Seed { room, name, every: every.0, unit: every.1, effort, own, did, old: 0, must: false, rotate: false, days: &[], memo: "" }
}

const TASKS: [Seed; 27] = [
    seed(0, "sample.dishes", (1, "day"), 1, &[0], &[(0, 0), (1, 0), (2, 1), (3, 0), (5, 0)]),
    seed(0, "chore.dining_table", (1, "day"), 1, &[1], &[(1, 1), (2, 0), (4, 1)]),
    seed(0, "chore.stove", (2, "day"), 1, &[0], &[(6, 0), (8, 0)]),
    Seed { old: 91, must: true, memo: "sample.fridge_memo", ..seed(0, "chore.fridge", (3, "month"), 3, &[0], &[]) },
    Seed { must: true, days: &[1, 4], memo: "sample.trash_memo", ..seed(0, "chore.trash_out", (1, "day"), 1, &[1], &[]) },
    seed(0, "chore.sink", (3, "day"), 1, &[], &[(2, 1), (5, 0)]),
    seed(0, "chore.microwave", (1, "month"), 2, &[], &[(12, 0)]),
    seed(1, "chore.coffee_table", (1, "day"), 1, &[1], &[(1, 1), (2, 1), (4, 1)]),
    seed(1, "chore.sofa_tidy", (1, "day"), 1, &[3], &[(1, 3), (3, 3)]),
    seed(1, "chore.vacuum", (2, "day"), 2, &[0, 1], &[(1, 1), (3, 0), (5, 1)]),
    seed(1, "chore.water_plants", (2, "day"), 1, &[3], &[(3, 3)]),
    seed(1, "chore.under_sofa", (1, "month"), 2, &[], &[(20, 0)]),
    seed(1, "sample.guests", (0, ""), 2, &[], &[]),
    Seed { rotate: true, ..seed(2, "chore.toilet", (2, "week"), 2, &[0, 1], &[(14, 1)]) },
    seed(2, "chore.shower", (1, "week"), 2, &[0, 1], &[(0, 0), (7, 1), (14, 0)]),
    seed(2, "chore.washbasin", (1, "week"), 1, &[0], &[(7, 0), (14, 0)]),
    seed(2, "chore.towels", (4, "day"), 1, &[0, 1], &[(2, 0), (6, 1)]),
    seed(3, "chore.bedsheets", (3, "week"), 3, &[], &[(9, 0)]),
    seed(3, "sample.laundry", (1, "day"), 1, &[0], &[(0, 0), (1, 0), (3, 0)]),
    Seed { days: &[5], ..seed(3, "chore.dust", (1, "week"), 1, &[], &[]) },
    seed(3, "sample.heater", (3, "day"), 1, &[], &[(1, 1), (5, 0)]),
    seed(4, "chore.toys", (1, "day"), 1, &[3], &[(1, 3), (2, 2), (6, 3)]),
    seed(4, "chore.desk", (1, "day"), 1, &[2], &[(1, 2), (2, 2), (4, 2)]),
    seed(4, "chore.tidy", (1, "day"), 1, &[2], &[(1, 2), (4, 2)]),
    Seed { old: 40, ..seed(4, "chore.bookcase", (2, "month"), 2, &[], &[]) },
    Seed { old: 5, ..seed(5, "chore.lawn", (2, "week"), 3, &[], &[]) },
    seed(5, "chore.barbecue", (0, ""), 3, &[], &[]),
];
/// Waiting for a check: the task, who did it, and how many days ago.
const WAITING: [(&str, usize, i64); 2] = [("chore.bookcase", 2, 1), ("chore.water_plants", 3, 0)];

pub fn load(d: &Desk) -> Rpc {
    if db::count(d.c, "SELECT (SELECT count(*) FROM members) + (SELECT count(*) FROM rooms)", [])? > 0 {
        return Err(user("error.not_empty"));
    }
    let t = |key: &str| d.env.texts.t(&d.env.lang, key, &[]);
    let today = d.today();
    let made = d.now - 22 * DAY;
    let names: Vec<String> = t("sample.members").split('|').map(|n| n.trim().to_string()).collect();
    let mut people = vec![];
    for (i, photo) in FACES.iter().enumerate() {
        let hint = if i > 1 { t(&format!("sample.hint{}", i + 1)) } else { String::new() };
        let name = names.get(i).cloned().unwrap_or_else(|| format!("{}", i + 1));
        let sql = "INSERT INTO members (name, photo, leader, limited, hint, points, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1)";
        d.c.execute(sql, params![name, photo, i == 0, i > 1, hint, json!(POINTS[i]).to_string()])?;
        people.push((d.c.last_insert_rowid(), name));
    }
    let mut rooms = vec![];
    for (kind, members) in ROOMS {
        let name = t(&format!("kind.{kind}"));
        d.c.execute("INSERT INTO rooms (kind, name, sample) VALUES (?1, ?2, 1)", [kind, &name])?;
        rooms.push((d.c.last_insert_rowid(), name));
        for m in members {
            d.c.execute("INSERT INTO room_members (room, member) VALUES (?1, ?2)", [rooms[rooms.len() - 1].0, people[*m].0])?;
        }
    }
    // Work of today is spread over the hours that are gone, so none of it lies ahead even just after midnight.
    let gone = d.now - start_of(today);
    let mut nth = 0;
    let mut at = |ago: i64| {
        nth += 1;
        if ago == 0 {
            start_of(today) + (gone * (nth % 4 + 1) / 6).min(9 * HOUR + nth * HOUR / 60)
        } else {
            moment(plus(today, -ago), NaiveTime::from_hms_opt(8, 0, 0).unwrap_or_default()) + (nth * 47 % 720) * HOUR / 60
        }
    };
    let record = |task: i64, seed: &Seed, who: usize, at: i64, waiting: bool| -> Out<()> {
        let sql =
            "INSERT INTO records (task, member, room, at, noted, points, waiting, task_name, room_name, member_name, sample) VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?6, ?7, ?8, ?9, 1)";
        let (room, who) = (&rooms[seed.room], &people[who]);
        d.c.execute(sql, params![task, who.0, room.0, at, seed.effort, waiting, t(seed.name), room.1, who.1])?;
        Ok(())
    };
    let summer = SUMMER.contains(&today.month());
    for seed in TASKS {
        // The task of the other half of the year rests now.
        let months = match seed.name {
            "chore.lawn" if !summer => Some(SUMMER),
            "sample.heater" if summer => Some(WINTER),
            _ => None,
        };
        let before: Vec<i64> = (1..8).filter(|n| seed.days.contains(&weekday(plus(today, -n)))).collect();
        let mut did: Vec<(i64, usize)> = seed.did.to_vec();
        did.extend(before.iter().map(|n| (*n, 1)));
        let did: Vec<(i64, usize)> = did.into_iter().map(|(ago, who)| (at(ago), who)).collect();
        let (every, unit) = if seed.every > 0 { (Some(seed.every), Some(seed.unit)) } else { (None, None) };
        let base = every.map(|_| did.iter().map(|x| x.0).min().unwrap_or_else(|| moment(plus(today, -seed.old), clock_of(d.now))));
        let days = (!seed.days.is_empty()).then(|| json!(seed.days).to_string());
        let memo = if seed.memo.is_empty() { String::new() } else { t(seed.memo) };
        let turn = seed.rotate.then(|| people[0].0);
        let sql = "INSERT INTO tasks (room, name, every, unit, effort, memo, made, base, base_set, own, rotate, turn, must, days, months, sample)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?7, ?9, ?10, ?11, ?12, ?13, ?14, 1)";
        let months = months.map(|m| json!(m).to_string());
        d.c.execute(sql, params![rooms[seed.room].0, t(seed.name), every, unit, seed.effort, memo, made, base, !seed.own.is_empty(), seed.rotate, turn, seed.must, days, months])?;
        let id = d.c.last_insert_rowid();
        for m in seed.own {
            d.c.execute("INSERT INTO task_members (task, member) VALUES (?1, ?2)", [id, people[*m].0])?;
        }
        for (at, who) in &did {
            record(id, &seed, *who, *at, false)?;
        }
        for (_, who, ago) in WAITING.iter().filter(|w| w.0 == seed.name) {
            record(id, &seed, *who, at(*ago), true)?;
        }
        if seed.name == "chore.fridge" {
            pin(d, id, people[0].0)?;
        }
    }
    let sql = "INSERT INTO tasks (room, name, due, effort, made, base_set, sample) VALUES (?1, ?2, ?3, 1, ?4, ?4, 1)";
    d.c.execute(sql, params![rooms[5].0, t("sample.once"), plus(today, 2).to_string(), d.now - DAY])?;
    db::put_setting(d.c, "view", &json!({ "me": people[0].0 }))?;
    schedule::replan(d, today, None)?;
    Ok(json!({}))
}

/// Half past seven in the evening, or an hour from now when that is close or gone.
fn pin(d: &Desk, task: i64, member: i64) -> Out<()> {
    let now = clock_of(d.now);
    let at = if now.hour() < 19 { "19:30".to_string() } else { format!("{:02}:{:02}", (now.hour() + 1).min(23), if now.hour() < 23 { now.minute() } else { 59 }) };
    let house = d.house()?;
    if let Some(task) = house.task(task) {
        schedule::put(d, task, member, house.today, Some(at))?;
    }
    Ok(())
}

pub fn clear(d: &Desk) -> Rpc {
    let house = d.house()?;
    if !house.members.is_empty() {
        d.free(&house)?;
    }
    d.c.execute("DELETE FROM records WHERE sample", [])?;
    d.c.execute("DELETE FROM records WHERE waiting AND member IN (SELECT id FROM members WHERE sample)", [])?;
    d.c.execute("DELETE FROM tasks WHERE sample", [])?;
    d.c.execute("DELETE FROM rooms WHERE sample AND NOT EXISTS (SELECT 1 FROM tasks WHERE room = rooms.id)", [])?;
    d.c.execute("UPDATE rooms SET sample = 0", [])?;
    d.c.execute("DELETE FROM members WHERE sample", [])?;
    follow_rooms(d.c)?;
    // Somebody has to lead the house. A limited person does it only when nobody else is left, and then without the limit.
    let sql = "UPDATE members SET leader = 1, limited = 0 WHERE id = (SELECT id FROM members ORDER BY limited, id LIMIT 1) AND NOT EXISTS (SELECT 1 FROM members WHERE leader)";
    d.c.execute(sql, [])?;
    schedule::replan(d, house.today, None)?;
    Ok(json!({}))
}

/// What `clear` would take away: people, rooms, tasks and records.
pub fn count(d: &Desk) -> Out<[i64; 4]> {
    let n = |sql: &str| db::count(d.c, sql, []);
    Ok([
        n("SELECT count(*) FROM members WHERE sample")?,
        n("SELECT count(*) FROM rooms WHERE sample AND NOT EXISTS (SELECT 1 FROM tasks WHERE room = rooms.id AND NOT sample)")?,
        n("SELECT count(*) FROM tasks WHERE sample")?,
        n("SELECT count(*) FROM records WHERE sample")?,
    ])
}
