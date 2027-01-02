//! What was done: day by day, who has how many points, and what waits for a check.
use crate::db;
use crate::house::{Desk, House};
use crate::rpc::{Out, Rpc, s, user};
use crate::time::{day_of, plus, read_day, start_of, weekday};
use chrono::{Datelike, NaiveDate};
use rusqlite::{Row, params};
use serde_json::{Value, json};
use std::collections::HashMap;

/// Days with a record on one page.
const PAGE: usize = 30;

struct Entry {
    id: i64,
    member: Option<i64>,
    room: Option<i64>,
    day: NaiveDate,
    points: i64,
    task_name: String,
    room_name: String,
    member_name: String,
}

pub fn records(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    let before = match args["before"].as_str() {
        Some(text) => start_of(read_day(text).ok_or_else(|| user("error.day"))?),
        None => i64::MAX,
    };
    let sql = "SELECT id, member, room, at, points, task_name, room_name, member_name FROM records WHERE NOT waiting AND at < ?1 ORDER BY at DESC, id DESC";
    let mut stmt = d.c.prepare_cached(sql)?;
    let mut found = stmt.query([before])?;
    let (mut days, mut more): (Vec<(NaiveDate, Vec<Entry>)>, bool) = (vec![], false);
    while let Some(r) = found.next()? {
        let e = Entry {
            id: r.get(0)?,
            member: r.get(1)?,
            room: r.get(2)?,
            day: day_of(r.get(3)?),
            points: r.get(4)?,
            task_name: r.get(5)?,
            room_name: r.get(6)?,
            member_name: r.get(7)?,
        };
        if days.last().is_none_or(|(day, _)| *day != e.day) {
            if days.len() == PAGE {
                more = true;
                break;
            }
            days.push((e.day, vec![]));
        }
        if let Some((_, list)) = days.last_mut() {
            list.push(e);
        }
    }
    let next = days.last().filter(|_| more).map(|(day, _)| day.to_string());
    Ok(json!({ "days": days.into_iter().map(|(day, list)| json!({ "day": day.to_string(), "slips": slips(&house, list) })).collect::<Vec<_>>(), "next": next }))
}

/// One slip for each person, the ones who left last. Lines are in the order they were done.
fn slips(house: &House, mut list: Vec<Entry>) -> Vec<Value> {
    list.reverse();
    list.sort_by_key(|e| (e.member.is_none(), e.member, if e.member.is_none() { e.member_name.clone() } else { String::new() }, e.room));
    let mut out: Vec<Value> = vec![];
    for group in list.chunk_by(|a, b| a.member == b.member && (a.member.is_some() || a.member_name == b.member_name)) {
        let line = |e: &Entry| json!({ "id": e.id, "name": e.task_name, "points": e.points });
        let rooms: Vec<Value> = group
            .chunk_by(|a, b| a.room == b.room)
            .map(|r| {
                let name = r[0].room.and_then(|id| house.room(id)).map_or(&r[0].room_name, |x| &x.name);
                json!({ "name": name, "lines": r.iter().map(line).collect::<Vec<_>>() })
            })
            .collect();
        let name = group[0].member.and_then(|id| house.member(id)).map_or(&group[0].member_name, |m| &m.name);
        out.push(json!({ "member": group[0].member, "name": name, "rooms": rooms }));
    }
    out
}

/// The first moment of a span. A week starts on Monday.
pub fn since(span: &str, today: NaiveDate) -> Option<i64> {
    match span {
        "week" => Some(start_of(plus(today, -(weekday(today) as i64)))),
        "month" => today.with_day(1).map(start_of),
        "year" => today.with_ordinal(1).map(start_of),
        "all" => Some(i64::MIN),
        _ => None,
    }
}

pub fn board(d: &Desk, args: &Value) -> Rpc {
    let house = d.house()?;
    let from = since(&s(args, "span"), house.today).ok_or_else(|| user("error.failed"))?;
    let until = if from == i64::MIN { i64::MAX } else { d.now };
    let sql = "SELECT member, sum(points) FROM records WHERE NOT waiting AND member IS NOT NULL AND at >= ?1 AND at <= ?2 GROUP BY member";
    let sums: HashMap<i64, i64> = db::all(d.c, sql, params![from, until], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    let mut rows: Vec<(i64, i64)> = house.members.iter().map(|m| (m.id, sums.get(&m.id).copied().unwrap_or(0))).collect();
    rows.sort_by_key(|(id, points)| (-points, *id));
    let rank = |points: i64| rows.iter().filter(|r| r.1 > points).count() + 1;
    Ok(json!({ "rows": rows.iter().map(|(id, points)| json!({ "member": id, "rank": rank(*points), "points": points })).collect::<Vec<_>>() }))
}

pub fn waiting(d: &Desk) -> Rpc {
    let sql = "SELECT id, member, room, at, points, task_name, room_name, member_name FROM records WHERE waiting ORDER BY room, at, id";
    let list = db::all(d.c, sql, [], |r| {
        let row = json!({ "record": r.get::<_, i64>(0)?, "member": r.get::<_, Option<i64>>(1)?, "name": r.get::<_, String>(5)?, "day": day_of(r.get(3)?).to_string(), "points": r.get::<_, i64>(4)? });
        Ok((r.get::<_, Option<i64>>(2)?, r.get::<_, String>(6)?, row))
    })?;
    let rooms = list.chunk_by(|a, b| a.0 == b.0).map(|g| json!({ "name": g[0].1, "rows": g.iter().map(|x| x.2.clone()).collect::<Vec<_>>() }));
    Ok(json!({ "rooms": rooms.collect::<Vec<_>>() }))
}

fn row(r: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({ "record": r.get::<_, i64>(0)?, "task": r.get::<_, Option<i64>>(1)?, "member": r.get::<_, Option<i64>>(2)?, "day": day_of(r.get(3)?).to_string(),
        "points": r.get::<_, i64>(4)?, "name": r.get::<_, String>(5)?, "room": r.get::<_, String>(6)?, "member_name": r.get::<_, String>(7)? }))
}

/// Finished work between two moments, the newest first, for the tools.
pub fn between(d: &Desk, from: i64, until: i64, member: Option<i64>) -> Out<Vec<Value>> {
    let sql = "SELECT id, task, member, at, points, task_name, room_name, member_name FROM records
        WHERE NOT waiting AND at >= ?1 AND at < ?2 AND (?3 IS NULL OR member = ?3) ORDER BY at DESC, id DESC";
    Ok(db::all(d.c, sql, params![from, until, member], row)?)
}

/// What waits for a check, however long ago it was done, for the tools.
pub fn unchecked(d: &Desk, member: Option<i64>) -> Out<Vec<Value>> {
    let sql = "SELECT id, task, member, at, points, task_name, room_name, member_name FROM records WHERE waiting AND (?1 IS NULL OR member = ?1) ORDER BY at DESC, id DESC";
    Ok(db::all(d.c, sql, [member], row)?)
}
