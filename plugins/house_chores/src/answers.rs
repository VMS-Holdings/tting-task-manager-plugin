//! What the reading tools answer: the house, its people, rooms and tasks, one day, and what was done.
use crate::db;
use crate::house::{Desk, House, Task};
use crate::log;
use crate::rpc::{Out, Rpc, int, s};
use crate::schedule;
use crate::time::{plus, read_day, start_of};
use crate::tools::{WEEK, done, known, tell};
use chrono::NaiveDate;
use serde_json::{Map, Value, json};

/// Tasks or records in one answer.
pub const MOST: usize = 200;

/// `v` with only the named fields.
pub fn only(v: &Value, keys: &[&str]) -> Value {
    keys.iter().map(|k| (k.to_string(), v[*k].clone())).collect::<Map<_, _>>().into()
}

/// One page of `all`, and how many come after it.
fn page<T>(all: Vec<T>, args: &Value) -> (Vec<T>, usize) {
    let skip = int(&args["skip"]).unwrap_or(0).max(0) as usize;
    let after = all.len().saturating_sub(skip.saturating_add(MOST));
    (all.into_iter().skip(skip).take(MOST).collect(), after)
}

/// How the screen is set, in the words of the settings tool.
pub fn view(d: &Desk) -> Rpc {
    let v = db::setting(d.c, "view")?;
    let on = |k: &str| v[k].as_bool().unwrap_or(false);
    Ok(json!({ "only_mine": on("mine"), "everyone": on("all"), "dirty_rooms_first": on("room_sort"), "task_order": v["task_sort"].as_str().unwrap_or("added") }))
}

pub fn home(d: &Desk) -> Rpc {
    let h = d.house()?;
    let (need, have) = (h.need(), h.have());
    let sample = h.members.iter().any(|m| m.sample) || h.rooms.iter().any(|r| r.sample) || h.tasks.iter().any(|t| t.sample);
    let members: Vec<Value> = h.members.iter().map(|m| only(&h.member_json(m), &["id", "name", "role"])).collect();
    let rooms: Vec<Value> = h.rooms.iter().map(|r| only(&h.room_json(r), &["id", "name", "count", "clean"])).collect();
    let said = format!("{} people, {} rooms, {} tasks.{}", members.len(), rooms.len(), h.tasks.len(), if sample { " Made-up sample data is in." } else { "" });
    let waiting = db::count(d.c, "SELECT count(*) FROM records WHERE waiting", [])?;
    done(said, json!({ "today": h.today.to_string(), "using_now": d.me(&h)?, "members": members, "rooms": rooms, "tasks": h.tasks.len(), "waiting": waiting,
        "need": need, "have": have, "short": (need - have).max(0), "least_a_day": h.floor(), "view": view(d)?, "sample": sample }))
}

/// A person as the tools show them. A picture of their own stays out: it is long and says nothing here.
pub fn member_row(h: &House, id: i64) -> Value {
    let Some(m) = h.member(id) else { return Value::Null };
    let mut v = only(&h.member_json(m), &["id", "name", "role", "hint", "points", "alarm", "photo", "sample"]);
    if !m.photo.starts_with("face:") {
        v["photo"] = json!("picture");
    }
    v["limited"] = json!(m.limited);
    v
}

pub fn members(d: &Desk) -> Rpc {
    let h = d.house()?;
    done(format!("{} people.", h.members.len()), json!({ "using_now": d.me(&h)?, "members": h.members.iter().map(|m| member_row(&h, m.id)).collect::<Vec<_>>() }))
}

pub fn rooms(d: &Desk) -> Rpc {
    let h = d.house()?;
    let rooms: Vec<Value> = h.rooms.iter().map(|r| only(&h.room_json(r), &["id", "kind", "name", "members", "count", "clean", "sample"])).collect();
    done(format!("{} rooms. `members` empty means anyone.", rooms.len()), json!({ "rooms": rooms }))
}

pub fn task_row(h: &House, t: &Task) -> Value {
    let v = h.task_json(t, None);
    let mut row = Map::new();
    for k in [
        "id", "room", "name", "type", "every", "unit", "effort", "memo", "able", "rotate", "turn", "must", "months", "paused", "resumes", "last_day", "clean", "late", "wait",
        "done_today", "sample",
    ] {
        if !matches!(&v[k], Value::Null | Value::Bool(false)) && v[k] != "" {
            row.insert(k.into(), v[k].clone());
        }
    }
    row.insert("due".into(), json!(t.due_day().filter(|_| !t.paused(h.today)).map(|d| d.to_string())));
    if t.own {
        row.insert("members".into(), json!(t.members));
    }
    if let Some(days) = &t.days {
        row.insert("days".into(), json!(days.iter().filter_map(|n| WEEK.get(*n)).collect::<Vec<_>>()));
    }
    Value::Object(row)
}

pub fn tasks(d: &Desk, args: &Value) -> Rpc {
    let h = d.house()?;
    known(&h, args)?;
    let find = s(args, "find").to_lowercase();
    let (room, member) = (int(&args["room"]), int(&args["member"]));
    let shown = |t: &&Task| t.name.to_lowercase().contains(&find) && room.is_none_or(|id| t.room == id) && member.is_none_or(|id| h.may(t, id));
    let (tasks, more) = page(h.tasks.iter().filter(shown).collect(), args);
    let tasks: Vec<Value> = tasks.into_iter().map(|t| task_row(&h, t)).collect();
    done(format!("{} tasks. `able` empty means anyone.", tasks.len()), json!({ "tasks": tasks, "more": more }))
}

pub fn day(d: &Desk, args: &Value) -> Rpc {
    let h = d.house()?;
    known(&h, args)?;
    let me = d.me(&h)?;
    let other = args["all"] == json!(true) || int(&args["member"]).is_some_and(|id| Some(id) != me);
    if other && me.and_then(|id| h.member(id)).is_some_and(|m| m.limited) {
        return Err(tell("The person who uses the screen now is limited and sees only their own day."));
    }
    let day = read_day_or(args, "day", h.today)?;
    let mut v = schedule::day(d, args)?;
    let name = |id: &Value| int(id).and_then(|id| h.member(id)).map(|m| m.name.clone());
    for row in v["rows"].as_array_mut().into_iter().flatten() {
        let task = int(&row["task"]).and_then(|id| h.task(id));
        row["row"] = row["id"].take();
        row["name"] = json!(task.map(|t| &t.name));
        row["room"] = json!(task.and_then(|t| h.room(t.room)).map(|r| &r.name));
        row["effort"] = json!(task.map(|t| t.effort));
        row["member_name"] = json!(name(&row["member"]));
        if let Some(r) = row.as_object_mut() {
            r.remove("id");
        }
    }
    if let Some(all) = v.as_object_mut() {
        all.remove("taken");
    }
    let off = schedule::skipped(d.c, day)?.into_iter().filter_map(|id| h.task(id)).map(|t| json!({ "task": t.id, "name": t.name }));
    v["taken_off"] = off.collect();
    v["text"] = schedule::text(d, args)?["text"].take();
    done(format!("{day}: {} left, {} done.", v["rows"].as_array().map_or(0, Vec::len), v["did"].as_array().map_or(0, Vec::len)), v)
}

fn read_day_or(args: &Value, key: &str, or: NaiveDate) -> Out<NaiveDate> {
    match s(args, key).as_str() {
        "" => Ok(or),
        text => read_day(text).ok_or_else(|| tell(format!("`{key}` must be a day written YYYY-MM-DD"))),
    }
}

pub fn history(d: &Desk, args: &Value) -> Rpc {
    let h = d.house()?;
    known(&h, args)?;
    let (from, until) = (read_day_or(args, "from", plus(h.today, -30))?, read_day_or(args, "until", h.today)?);
    let member = int(&args["member"]);
    let (records, more) = page(log::between(d, start_of(from), start_of(plus(until, 1)), member)?, args);
    let span = Some(s(args, "span")).filter(|x| !x.is_empty()).unwrap_or_else(|| "week".into());
    let mut board = log::board(d, &json!({ "span": span }))?["rows"].take();
    for row in board.as_array_mut().into_iter().flatten() {
        row["name"] = json!(int(&row["member"]).and_then(|id| h.member(id)).map(|m| &m.name));
    }
    let waiting = log::unchecked(d, member)?;
    let said = format!("{} records, {} waiting for a check.", records.len(), waiting.len());
    done(said, json!({ "from": from.to_string(), "until": until.to_string(), "records": records, "more": more, "waiting": waiting, "ranking": { "span": span, "rows": board } }))
}
