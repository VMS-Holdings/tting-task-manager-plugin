//! Channels and their weekly schedules.
use crate::ideas::name_of;
use crate::model::{self, Channel, Cx, Post, Variant, check_rev, ids};
use crate::rpc::{Out, Rpc, user};
use crate::undo::Track;
use crate::when::{self, Schedule};
use crate::{db, posts, rules};
use rusqlite::params;
use serde_json::{Value, json};
use std::hash::{BuildHasher, RandomState};

const MOST: i64 = 50;
const NAME: usize = 60;
pub const GOAL_MOST: i64 = 21;
const SHUFFLE_MOST: usize = 200;

fn insert(cx: &Cx, service: &str, name: &str, tz: &str, schedule: &Schedule, goal: i64, sample: bool) -> Out<i64> {
    cx.execute(
        "INSERT INTO channels (service, name, tz, schedule, goal, pos, sample) VALUES (?1, ?2, ?3, ?4, ?5, (SELECT coalesce(max(pos), 0) + 1 FROM channels), ?6)",
        params![service, name, tz, when::schedule_json(schedule).to_string(), goal, sample],
    )?;
    Ok(cx.last_insert_rowid())
}

fn has(cx: &Cx, service: &str, name: &str, but: Option<i64>) -> Out<bool> {
    Ok(model::channels(cx)?.iter().any(|c| Some(c.id) != but && c.service == service && c.name.to_lowercase() == name.to_lowercase()))
}

/// For the sample: a name that is taken gets a number.
pub fn insert_sample(cx: &Cx, service: &str, name: &str, schedule: &Schedule, goal: i64) -> Out<i64> {
    let mut free = name.to_string();
    for n in 2.. {
        if !has(cx, service, &free, None)? {
            break;
        }
        free = format!("{name} {n}");
    }
    insert(cx, service, &free, cx.tz.name(), schedule, goal, true)
}

/// The channels a person starts with, named after their service.
pub fn start(cx: &Cx, args: &Value) -> Rpc {
    for service in args["services"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        let name = cx.t(&format!("service.{service}"));
        if !rules::service(service).is_null() && !has(cx, service, &name, None)? && db::count(cx, "SELECT count(*) FROM channels", [])? < MOST {
            insert(cx, service, &name, cx.tz.name(), &Schedule::default(), 0, false)?;
        }
    }
    db::put_setting(cx, "started", &json!(true))?;
    Ok(json!({}))
}

pub fn save(cx: &Cx, args: &Value, t: &mut Track) -> Out<(i64, usize)> {
    let name = name_of(args, NAME)?;
    let tz = args["tz"].as_str().unwrap_or(cx.tz.name());
    let schedule = when::read_schedule(&args["schedule"]);
    let goal = args["goal"].as_i64().unwrap_or(0).clamp(0, GOAL_MOST);
    when::zone(tz).ok_or_else(|| user("error.zone"))?;
    let Some(id) = args["id"].as_i64() else {
        let service = args["service"].as_str().unwrap_or_default();
        if rules::service(service).is_null() {
            return Err(user("error.failed"));
        }
        if db::count(cx, "SELECT count(*) FROM channels", [])? >= MOST {
            return Err(user("error.full"));
        }
        if has(cx, service, &name, None)? {
            return Err(user("error.same_name"));
        }
        let id = insert(cx, service, &name, tz, &schedule, goal, false)?;
        t.made("channels", id);
        return Ok((id, 0));
    };
    check_rev(cx, "channels", id, &args["rev"])?;
    let was = model::channel(cx, id)?;
    if has(cx, &was.service, &name, Some(id))? {
        return Err(user("error.same_name"));
    }
    t.before(cx, "channels", id)?;
    cx.execute(
        "UPDATE channels SET name = ?2, tz = ?3, schedule = ?4, goal = ?5, rev = rev + 1 WHERE id = ?1",
        (id, name, tz, when::schedule_json(&schedule).to_string(), goal),
    )?;
    let moves = if was.schedule != schedule || was.tz != tz { posts::reflow(cx, id, &[], false, t)? } else { 0 };
    Ok((id, moves))
}

pub fn order(cx: &Cx, args: &Value) -> Rpc {
    let mut order = ids(&args["ids"]);
    order.extend(model::channels(cx)?.iter().map(|c| c.id));
    let mut seen = std::collections::HashSet::new();
    order.retain(|id| seen.insert(*id));
    for (pos, id) in order.iter().enumerate() {
        cx.execute("UPDATE channels SET pos = ?2 WHERE id = ?1", (id, pos as i64))?;
    }
    Ok(json!({}))
}

/// While paused nothing is told. Afterwards the posts of the schedule go to its next open times in their order.
pub fn pause(cx: &Cx, id: i64, on: bool) -> Rpc {
    let was = model::channel(cx, id)?;
    if was.paused != on {
        cx.execute("UPDATE channels SET paused = ?2, rev = rev + 1 WHERE id = ?1", (id, on))?;
        if !on {
            posts::reflow(cx, id, &[], true, &mut Track::default())?;
        }
    }
    Ok(json!({}))
}

/// The waiting posts of the schedule, the nearest first.
pub fn queue(cx: &Cx, id: i64) -> Out<Vec<i64>> {
    let sql = "SELECT p.id FROM posts p JOIN variants v ON v.post_id = p.id WHERE v.channel_id = ?1 AND p.status = 'scheduled' AND p.mode = 'slot' AND p.at > ?2 ORDER BY p.at, p.id";
    Ok(db::all(cx, sql, (id, cx.now), |r| r.get(0))?)
}

pub fn shuffle(cx: &Cx, id: i64, t: &mut Track) -> Out<usize> {
    let was = queue(cx, id)?;
    let was = &was[..was.len().min(SHUFFLE_MOST)];
    if was.len() < 2 {
        return Ok(0);
    }
    let dice = RandomState::new();
    let mut order = was.to_vec();
    order.sort_by_key(|id| dice.hash_one(id));
    if order == was {
        order.rotate_left(1);
    }
    if when::per_week(&model::channel(cx, id)?.schedule) > 0 {
        posts::reflow(cx, id, &order, false, t)?;
        return Ok(order.len());
    }
    // A schedule that was cleared leaves the times as they are, so the posts change places.
    let times = was.iter().map(|id| Ok(model::post(cx, *id)?.at)).collect::<Out<Vec<_>>>()?;
    for (id, at) in order.iter().zip(times) {
        let mut p = model::post(cx, *id)?;
        if p.at != at {
            t.before(cx, "posts", *id)?;
            p.at = at;
            p.save(cx, false)?;
        }
    }
    Ok(order.len())
}

/// Adds recommended times until the schedule reaches the goal.
pub fn fit(cx: &Cx, id: i64) -> Out<usize> {
    let ch = model::channel(cx, id)?;
    let mut schedule = ch.schedule.clone();
    let goal = if ch.goal > 0 { ch.goal as usize } else { 3 };
    let n = when::add_tips(&mut schedule, goal.saturating_sub(when::per_week(&ch.schedule)));
    if n > 0 {
        cx.execute("UPDATE channels SET schedule = ?2, rev = rev + 1 WHERE id = ?1", (id, when::schedule_json(&schedule).to_string()))?;
        posts::reflow(cx, id, &[], false, &mut Track::default())?;
    }
    Ok(n)
}

/// The channel's posts, split into those only it has and those other channels have too.
pub fn split(cx: &Cx, id: i64, status: &str) -> Out<(Vec<Post>, Vec<Post>)> {
    let cond = "id IN (SELECT post_id FROM variants WHERE channel_id = ?1) AND (?2 = '' OR status = ?2)";
    Ok(model::posts(cx, cond, (id, status))?.into_iter().partition(|p| p.channels().len() < 2))
}

/// Takes the channel off drafts that have others too.
fn take_off(cx: &Cx, id: i64, list: Vec<Post>) -> Out<()> {
    for mut p in list {
        p.variants.retain(|v| v.channel != Some(id));
        p.save(cx, true)?;
    }
    Ok(())
}

pub fn delete(cx: &Cx, id: i64) -> Rpc {
    model::channel(cx, id)?;
    let (own, shared) = split(cx, id, "")?;
    for p in own {
        cx.execute("DELETE FROM posts WHERE id = ?1", [p.id])?;
    }
    take_off(cx, id, shared)?;
    cx.execute("DELETE FROM channels WHERE id = ?1", [id])?;
    Ok(json!({}))
}

/// Deletes everything that waits, or every draft. A draft for other channels too only loses this one.
pub fn empty(cx: &Cx, id: i64, what: &str) -> Rpc {
    let (own, shared) = split(cx, id, if what == "queue" { "scheduled" } else { "draft" })?;
    let n = own.len() + shared.len();
    for p in own {
        cx.execute("DELETE FROM posts WHERE id = ?1", [p.id])?;
    }
    take_off(cx, id, shared)?;
    Ok(json!({ "n": n }))
}

pub fn call(cx: &Cx, name: &str, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or(0);
    let mut t = Track::default();
    match name {
        "channel.save" => {
            let (id, moves) = save(cx, args, &mut t)?;
            Ok(json!({ "id": id, "moves": moves, "undo": t.save(cx, cx.now)? }))
        }
        "channel.order" => order(cx, args),
        "channel.pause" => pause(cx, id, args["on"] == true),
        "channel.shuffle" => {
            let n = shuffle(cx, id, &mut t)?;
            Ok(json!({ "n": n, "undo": t.save(cx, cx.now)? }))
        }
        "channel.fit" => Ok(json!({ "n": fit(cx, id)? })),
        "channel.delete" => delete(cx, id),
        _ => empty(cx, id, args["what"].as_str().unwrap_or_default()),
    }
}

pub fn tips(args: &Value) -> Rpc {
    let mut schedule = when::read_schedule(&args["taken"]);
    when::add_tips(&mut schedule, args["n"].as_u64().filter(|n| *n > 0).unwrap_or(3) as usize);
    Ok(json!({ "schedule": when::schedule_json(&schedule) }))
}

/// A variant of the first kind of the channel, with a text.
pub fn say(ch: &Channel, text: &str) -> Variant {
    Variant { channel: Some(ch.id), kind: rules::kind(ch.rules(), "")["id"].as_str().unwrap_or_default().into(), parts: vec![text.into()], ..Variant::default() }
}
