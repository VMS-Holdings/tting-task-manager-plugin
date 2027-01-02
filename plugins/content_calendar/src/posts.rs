//! Posts: writing them, putting them on the calendar, marking them as posted. The screen and the tools both go through here.
use crate::model::{self, Channel, Cx, FILES_MOST, Post, TAGS_MOST, Variant, check_rev, ids, key, known};
use crate::rpc::{Out, Rpc, s, user};
use crate::undo::Track;
use crate::view::{self, Book};
use crate::{db, rules, when};
use chrono::NaiveDateTime;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};

pub const NOTE_MOST: usize = 2000;

/// A given day and time. No time is noon, or the next full hour when noon has passed today.
pub fn read_at(cx: &Cx, date: &Value, time: &Value) -> Out<Option<i64>> {
    let Some(date) = date.as_str() else { return Ok(None) };
    let day = when::read_date(date).ok_or_else(|| user("error.failed"))?;
    let wall = match time.as_str() {
        Some(t) => day.and_time(when::read_time(t).ok_or_else(|| user("error.failed"))?),
        None => when::noon(day, cx.now, cx.tz),
    };
    Ok(Some(when::instant(wall, cx.tz)))
}

fn found(cx: &Cx, args: &Value) -> Out<Post> {
    let id = args["id"].as_i64().unwrap_or(0);
    check_rev(cx, "posts", id, &args["rev"])?;
    model::post(cx, id)
}

// ---------- the channel's schedule ----------

/// When the channel has a post: on the schedule, or a draft with a date.
pub fn taken(c: &Connection, channel: i64, but: i64) -> Out<HashSet<i64>> {
    let sql = "SELECT p.at FROM posts p JOIN variants v ON v.post_id = p.id WHERE v.channel_id = ?1 AND p.status <> 'posted' AND p.at IS NOT NULL AND p.id <> ?2";
    Ok(db::all(c, sql, (channel, but), |r| r.get(0))?.into_iter().collect())
}

pub fn free(cx: &Cx, ch: &Channel, but: i64) -> Out<Vec<i64>> {
    Ok(when::free(&ch.schedule, ch.zone(), cx.now, &taken(cx, ch.id, but)?))
}

/// Puts the waiting posts of the schedule at its times again, those in `first` before the others. Times the person chose stay.
/// `late` takes along the ones whose time has passed. Gives how many moved.
pub fn reflow(cx: &Cx, channel: i64, first: &[i64], late: bool, t: &mut Track) -> Out<usize> {
    let ch = model::channel(cx, channel)?;
    if when::per_week(&ch.schedule) == 0 {
        return Ok(0);
    }
    let cond = "status = 'scheduled' AND mode = 'slot' AND at > ?2 AND id IN (SELECT post_id FROM variants WHERE channel_id = ?1)";
    let mut queue = model::posts(cx, cond, (channel, if late { 0 } else { cx.now }))?;
    queue.sort_by_key(|p| (first.iter().position(|id| *id == p.id).unwrap_or(first.len()), p.at, p.id));
    let sql = "SELECT p.at FROM posts p JOIN variants v ON v.post_id = p.id WHERE v.channel_id = ?1 AND p.status <> 'posted' AND p.mode = 'custom' AND p.at IS NOT NULL";
    let chosen: HashSet<i64> = db::all(cx, sql, [channel], |r| r.get(0))?.into_iter().collect();
    let slots = when::free(&ch.schedule, ch.zone(), cx.now, &chosen);
    let mut moved = 0;
    for (p, at) in queue.iter_mut().zip(slots) {
        if p.at != Some(at) {
            t.before(cx, "posts", p.id)?;
            p.at = Some(at);
            p.save(cx, false)?;
            moved += 1;
        }
    }
    Ok(moved)
}

/// Those of `p`'s channels whose queue has a hole once `p` leaves.
fn leaves(cx: &Cx, p: &Post) -> Vec<i64> {
    if p.queued(cx.now) { p.channels() } else { vec![] }
}

fn reflow_all(cx: &Cx, channels: impl IntoIterator<Item = i64>, t: &mut Track) -> Out<()> {
    for ch in channels.into_iter().collect::<BTreeSet<_>>() {
        reflow(cx, ch, &[], false, t)?;
    }
    Ok(())
}

// ---------- writing ----------

pub fn is_ready(cx: &Cx, v: &Variant) -> Out<bool> {
    let ch = model::channel(cx, v.channel.ok_or_else(|| user("error.no_channel"))?)?;
    let mut kinds: Vec<String> = vec![];
    for f in &v.files {
        kinds.extend(db::one(cx, "SELECT kind FROM files WHERE id = ?1", [f], |r| r.get(0))?);
    }
    let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
    Ok(rules::problems(ch.rules(), &v.kind, &v.parts, &v.extra, &kinds).is_empty())
}

pub fn must_be_ready(cx: &Cx, p: &Post) -> Out<()> {
    if p.channels().len() < p.variants.len() {
        return Err(user("error.no_channel"));
    }
    for v in &p.variants {
        if !is_ready(cx, v)? {
            return Err(user("error.not_ready"));
        }
    }
    Ok(())
}

/// The variants as they can be kept, and the channels that are gone.
pub fn clean(cx: &Cx, given: &Value) -> Out<(Vec<Variant>, Vec<i64>)> {
    let mut read = given.as_array().into_iter().flatten().take(60).map(Variant::read).collect::<Out<Vec<_>>>()?;
    let mut gone = vec![];
    let mut kept: Vec<Variant> = vec![];
    for mut v in read.drain(..) {
        if v.files.len() > FILES_MOST {
            return Err(user("error.file_most"));
        }
        v.files = known(cx, "files", &v.files)?;
        let Some(id) = v.channel else {
            kept.push(v);
            continue;
        };
        match model::channel(cx, id) {
            Ok(ch) => {
                v.kind = rules::kind(ch.rules(), &v.kind)["id"].as_str().unwrap_or_default().into();
                if !kept.iter().any(|k| k.channel == Some(id)) {
                    kept.push(v);
                }
            }
            Err(_) => {
                gone.push(id);
                v.channel = None;
                kept.push(v);
            }
        }
    }
    // The text without a channel is there only when no channel is.
    if kept.iter().any(|v| v.channel.is_some()) {
        kept.retain(|v| v.channel.is_some());
    } else {
        kept.truncate(1);
    }
    if kept.is_empty() {
        kept.push(Variant { parts: vec![String::new()], ..Variant::default() });
    }
    for v in kept.iter_mut().filter(|v| v.channel.is_none()) {
        v.kind.clear();
    }
    Ok((kept, gone))
}

pub fn save(cx: &Cx, args: &Value) -> Rpc {
    let (variants, gone_channels) = clean(cx, &args["variants"])?;
    let asked = ids(&args["tags"]);
    let mut tags = known(cx, "tags", &asked)?;
    let gone_tags: Vec<i64> = asked.into_iter().filter(|t| !tags.contains(t)).collect();
    tags.truncate(TAGS_MOST);
    let kept = args["kept"] == true;
    let has_date = args.as_object().is_some_and(|a| a.contains_key("date"));
    let date = if has_date { read_at(cx, &args["date"], &args["time"])? } else { None };
    let answer = |p: &Post| {
        let mut out = json!({ "id": p.id, "content_rev": p.content_rev, "rev": p.rev });
        if !gone_channels.is_empty() || !gone_tags.is_empty() {
            out["dropped"] = json!({ "channels": gone_channels, "tags": gone_tags });
        }
        out
    };
    let Some(id) = args["id"].as_i64() else {
        if variants.iter().all(Variant::is_empty) {
            return Ok(json!({ "id": null }));
        }
        let mut p = Post::draft(cx.now, variants);
        (p.tags, p.at, p.kept) = (tags, date, kept);
        p.idea_id = known(cx, "ideas", &ids(&json!([args["idea_id"]])))?.pop();
        p.insert(cx)?;
        return Ok(answer(&p));
    };
    let Ok(mut p) = model::post(cx, id) else { return Ok(json!({ "conflict": "gone" })) };
    if args["content_rev"].as_i64().is_some_and(|r| r != p.content_rev) {
        return Ok(json!({ "conflict": "changed" }));
    }
    let merged = args["rev"].as_i64().is_some_and(|r| r != p.rev);
    let before = p.clone();
    p.tags = tags;
    p.kept = kept || (p.kept && p.variants == variants);
    let mut others = vec![];
    if !p.is("posted") {
        p.variants = variants;
        if let Some(idea) = args["idea_id"].as_i64() {
            p.idea_id = known(cx, "ideas", &[idea])?.pop();
        }
        if has_date && !merged && (p.is("draft") || date.is_some()) && p.at != date {
            if p.is("scheduled") && date.is_some_and(|at| at <= cx.now) {
                return Err(user("error.past"));
            }
            (p.at, p.mode) = (date, "custom".into());
        }
    }
    if p.is("scheduled") {
        must_be_ready(cx, &p)?;
        others = p.variants.split_off(1);
        // The time belonged to the schedule of the channel it was on.
        if p.channels() != before.channels() {
            p.mode = "custom".into();
        }
        p.kept = true;
    }
    if p != before {
        let content = p.variants != before.variants || p.tags != before.tags;
        p.save(cx, content)?;
    }
    for v in others {
        let mut q = Post { variants: vec![v], mode: "custom".into(), repeat: None, ..p.clone() };
        q.insert(cx)?;
    }
    if before.queued(cx.now) && !p.queued(cx.now) {
        reflow_all(cx, before.channels(), &mut Track::default())?;
    }
    let mut out = answer(&p);
    if merged {
        let card = view::card(cx, p.id)?;
        out["merged"] = json!({ "status": card["status"], "date": card["date"], "time": card["time"] });
    }
    Ok(out)
}

pub fn duplicate(cx: &Cx, args: &Value) -> Rpc {
    let was = found(cx, args)?;
    let mut p = Post { idea_id: was.idea_id, tags: was.tags, ..Post::draft(cx.now, was.variants) };
    Ok(json!({ "id": p.insert(cx)? }))
}

pub fn delete(cx: &Cx, gone: &[i64]) -> Out<usize> {
    let mut holes = vec![];
    let mut n = 0;
    for id in gone {
        if let Ok(p) = model::post(cx, *id) {
            holes.extend(leaves(cx, &p));
            n += cx.execute("DELETE FROM posts WHERE id = ?1", [id])?;
        }
    }
    reflow_all(cx, holes, &mut Track::default())?;
    Ok(n)
}

pub fn set_tags(cx: &Cx, args: &Value) -> Rpc {
    let mut p = found(cx, args)?;
    let mut tags = known(cx, "tags", &ids(&args["tags"]))?;
    tags.truncate(TAGS_MOST);
    if p.tags != tags {
        p.tags = tags;
        p.save(cx, true)?;
    }
    Ok(json!({ "rev": p.rev, "content_rev": p.content_rev }))
}

// ---------- when it goes up ----------

/// A draft for several channels becomes one post for each. They stay one group.
fn part(cx: &Cx, mut p: Post, t: &mut Track) -> Out<Vec<Post>> {
    t.before(cx, "posts", p.id)?;
    if p.channels().is_empty() {
        return Err(user("error.no_channel"));
    }
    let others = p.variants.split_off(1);
    if others.is_empty() {
        return Ok(vec![p]);
    }
    p.save(cx, true)?;
    let mut all = vec![p];
    for v in others {
        let mut q = Post { variants: vec![v], ..all[0].clone() };
        q.insert(cx)?;
        cx.execute("INSERT INTO notes (post_id, text, at) SELECT ?1, text, at FROM notes WHERE post_id = ?2 ORDER BY id", (q.id, all[0].id))?;
        t.made("posts", q.id);
        all.push(q);
    }
    t.tie(all.iter().map(|p| ("posts", p.id)).collect());
    Ok(all)
}

#[derive(Clone, Copy, PartialEq)]
pub enum How {
    At(i64),
    Next,
    First,
}

pub fn schedule(cx: &Cx, id: i64, how: How, t: &mut Track) -> Out<Vec<i64>> {
    let p = model::post(cx, id)?;
    if p.is("posted") {
        return Err(user("error.changed"));
    }
    must_be_ready(cx, &p)?;
    if matches!(how, How::At(at) if at <= cx.now) {
        return Err(user("error.past"));
    }
    let holes = leaves(cx, &p);
    let mut done = vec![];
    for mut q in part(cx, p, t)? {
        let ch = model::channel(cx, q.channels()[0])?;
        let slot = || free(cx, &ch, q.id)?.first().copied().ok_or_else(|| user("error.no_slot"));
        (q.at, q.mode) = match how {
            How::At(at) => (Some(at), "custom".into()),
            How::Next => (Some(slot()?), "slot".into()),
            How::First => (when::times(&ch.schedule, ch.zone(), cx.now, i64::MAX / 2).first().copied(), "slot".into()),
        };
        if q.at.is_none() {
            return Err(user("error.no_slot"));
        }
        (q.status, q.kept) = ("scheduled".into(), true);
        q.save(cx, false)?;
        if how == How::First {
            reflow(cx, ch.id, &[q.id], false, t)?;
        }
        done.push(q.id);
    }
    reflow_all(cx, holes, t)?;
    Ok(done)
}

/// The next moment of a repeat after now. Moments that passed count as used.
fn next_of(repeat: &Value, now: i64) -> Option<(i64, i64)> {
    let first = NaiveDateTime::parse_from_str(repeat["first"].as_str()?, "%Y-%m-%dT%H:%M").ok()?;
    let tz = when::zone(repeat["tz"].as_str()?)?;
    let at = |i| when::instant(when::repeat_at(first, repeat["unit"].as_str().unwrap_or("day"), repeat["every"].as_i64().unwrap_or(1), i), tz);
    (repeat["i"].as_i64()? + 1..repeat["times"].as_i64()?).map(|i| (i, at(i))).find(|(_, at)| *at > now)
}

/// Day of the last time, and how many come after this one.
pub fn repeat_left(repeat: &Value) -> Option<(String, i64)> {
    let first = NaiveDateTime::parse_from_str(repeat["first"].as_str()?, "%Y-%m-%dT%H:%M").ok()?;
    let times = repeat["times"].as_i64()?;
    let last = when::repeat_at(first, repeat["unit"].as_str()?, repeat["every"].as_i64()?, times - 1);
    Some((when::date_text(last.date()), times - 1 - repeat["i"].as_i64()?))
}

pub struct Posted {
    pub ids: Vec<i64>,
    pub next: Option<i64>,
    pub ended: bool,
}

pub fn posted(cx: &Cx, id: i64, given: Option<i64>, t: &mut Track) -> Out<Posted> {
    let p = model::post(cx, id)?;
    if p.is("posted") {
        return Err(user("error.changed"));
    }
    if given.is_some_and(|at| at > cx.now) {
        return Err(user("error.future"));
    }
    let holes = leaves(cx, &p);
    let mut out = Posted { ids: vec![], next: None, ended: false };
    for mut q in part(cx, p, t)? {
        let due = q.at.filter(|at| q.is("scheduled") && *at <= cx.now);
        q.posted_at = given.or(due).or(Some(when::minute(cx.now)));
        (q.status, q.kept) = ("posted".into(), true);
        let repeat = q.repeat.take();
        q.save(cx, false)?;
        if let Some(mut r) = repeat {
            match next_of(&r, cx.now) {
                Some((i, at)) => {
                    r["i"] = json!(i);
                    let mut next = Post { at: Some(at), mode: "custom".into(), status: "scheduled".into(), repeat: Some(r), posted_at: None, grp: key(), created: cx.now, ..q.clone() };
                    out.next = Some(next.insert(cx)?);
                    t.made("posts", next.id);
                    t.tie(vec![("posts", q.id), ("posts", next.id)]);
                }
                None => out.ended = true,
            }
        }
        out.ids.push(q.id);
    }
    reflow_all(cx, holes, t)?;
    Ok(out)
}

fn unpost(cx: &Cx, args: &Value) -> Out<Track> {
    let mut t = Track::default();
    let mut p = found(cx, args)?;
    if !p.is("posted") {
        return Err(user("error.changed"));
    }
    t.before(cx, "posts", p.id)?;
    (p.status, p.at, p.mode) = ("scheduled".into(), p.at.or(p.posted_at), "custom".into());
    p.posted_at = None;
    p.save(cx, false)?;
    // The person knows about this one.
    cx.execute("UPDATE posts SET told_at = at WHERE id = ?1 AND at <= ?2", (p.id, cx.now))?;
    Ok(t)
}

fn posted_at(cx: &Cx, args: &Value) -> Rpc {
    let mut p = found(cx, args)?;
    let at = read_at(cx, &args["date"], &args["time"])?.ok_or_else(|| user("error.failed"))?;
    if !p.is("posted") {
        return Err(user("error.changed"));
    }
    if at > cx.now {
        return Err(user("error.future"));
    }
    p.posted_at = Some(at);
    p.save(cx, false)?;
    Ok(json!({ "rev": p.rev }))
}

/// To another day, keeping the time when none is given, or off the calendar.
pub fn move_to(cx: &Cx, args: &Value, t: &mut Track) -> Out<i64> {
    let mut p = found(cx, args)?;
    if p.is("posted") || (args["date"].is_null() && !p.is("draft")) {
        return Err(user("error.changed"));
    }
    let own = p.at.map(|at| json!(when::time_of(at, cx.tz)));
    let time = if args["time"].is_null() { own.unwrap_or(Value::Null) } else { args["time"].clone() };
    let at = read_at(cx, &args["date"], &time)?;
    if at.is_some_and(|at| at <= cx.now) {
        return Err(user("error.past"));
    }
    if at == p.at {
        return Ok(p.id);
    }
    let holes = leaves(cx, &p);
    t.before(cx, "posts", p.id)?;
    (p.at, p.mode) = (at, "custom".into());
    p.save(cx, false)?;
    reflow_all(cx, holes, t)?;
    Ok(p.id)
}

/// To the earliest open time of its channel's schedule.
pub fn to_next(cx: &Cx, args: &Value, t: &mut Track) -> Out<i64> {
    let mut p = found(cx, args)?;
    if p.is("posted") {
        return Err(user("error.changed"));
    }
    let ch = model::channel(cx, *p.channels().first().ok_or_else(|| user("error.no_channel"))?)?;
    let at = free(cx, &ch, 0)?.first().copied().ok_or_else(|| user("error.no_slot"))?;
    let holes = leaves(cx, &p);
    t.before(cx, "posts", p.id)?;
    p.at = Some(at);
    p.mode = if p.is("scheduled") { "slot" } else { "custom" }.into();
    p.save(cx, false)?;
    reflow_all(cx, holes, t)?;
    Ok(p.id)
}

pub fn to_top(cx: &Cx, args: &Value, t: &mut Track) -> Out<i64> {
    let p = found(cx, args)?;
    if !p.is("scheduled") {
        return Err(user("error.changed"));
    }
    schedule(cx, p.id, How::First, t)?;
    Ok(p.id)
}

pub fn swap(cx: &Cx, args: &Value, t: &mut Track) -> Out<i64> {
    let mut a = found(cx, args)?;
    let mut b = model::post(cx, args["with"].as_i64().unwrap_or(0))?;
    if !a.queued(cx.now) || !b.queued(cx.now) || a.channels() != b.channels() {
        return Err(user("error.fixed_time"));
    }
    t.before(cx, "posts", a.id)?;
    t.before(cx, "posts", b.id)?;
    t.tie(vec![("posts", a.id), ("posts", b.id)]);
    std::mem::swap(&mut a.at, &mut b.at);
    a.save(cx, false)?;
    b.save(cx, false)?;
    Ok(a.id)
}

/// Back to a draft. The day stays, the repeat ends.
pub fn to_draft(cx: &Cx, args: &Value, t: &mut Track) -> Out<i64> {
    let mut p = found(cx, args)?;
    if !p.is("scheduled") {
        return Err(user("error.changed"));
    }
    let holes = leaves(cx, &p);
    t.before(cx, "posts", p.id)?;
    (p.status, p.repeat, p.kept) = ("draft".into(), None, true);
    p.save(cx, false)?;
    reflow_all(cx, holes, t)?;
    Ok(p.id)
}

pub fn repeat(cx: &Cx, args: &Value) -> Rpc {
    let mut p = found(cx, args)?;
    let (every, times, unit) = (args["every"].as_i64().unwrap_or(0), args["times"].as_i64().unwrap_or(0), s(args, "unit"));
    if !(1..=30).contains(&every) || !(2..=52).contains(&times) || !["day", "week", "month"].contains(&unit.as_str()) {
        return Err(user("error.repeat"));
    }
    let at = p.at.filter(|_| p.is("scheduled")).ok_or_else(|| user("error.not_ready"))?;
    let first = when::local(at, cx.tz).format("%Y-%m-%dT%H:%M").to_string();
    p.repeat = Some(json!({ "first": first, "tz": cx.tz.name(), "every": every, "unit": unit, "times": times, "i": 0 }));
    p.save(cx, false)?;
    Ok(json!({ "rev": p.rev }))
}

fn repeat_stop(cx: &Cx, args: &Value) -> Rpc {
    let mut p = found(cx, args)?;
    if p.repeat.take().is_some() {
        p.save(cx, false)?;
    }
    Ok(json!({ "rev": p.rev }))
}

// ---------- notes ----------

pub fn note_save(cx: &Cx, args: &Value) -> Rpc {
    let text = s(args, "text");
    if text.is_empty() {
        return Err(user("error.nothing"));
    }
    if text.chars().count() > NOTE_MOST {
        return Err(user("error.too_long"));
    }
    if let Some(id) = args["id"].as_i64() {
        check_rev(cx, "notes", id, &args["rev"])?;
        cx.execute("UPDATE notes SET text = ?2, rev = rev + 1 WHERE id = ?1", (id, text))?;
        return Ok(json!({ "id": id }));
    }
    let post = args["post_id"].as_i64().unwrap_or(0);
    check_rev(cx, "posts", post, &Value::Null)?;
    cx.execute("INSERT INTO notes (post_id, text, at) VALUES (?1, ?2, ?3)", (post, text, cx.now))?;
    Ok(json!({ "id": cx.last_insert_rowid() }))
}

// ---------- calls ----------

fn cards(cx: &Cx, list: &[i64]) -> Out<Vec<Value>> {
    let book = Book::open(cx)?;
    list.iter().map(|id| Ok(book.card(&model::post(cx, *id)?))).collect()
}

/// The post as it is after `work`, and the way back.
fn turn(cx: &Cx, args: &Value, work: fn(&Cx, &Value, &mut Track) -> Out<i64>) -> Rpc {
    let mut t = Track::default();
    let id = work(cx, args, &mut t)?;
    Ok(json!({ "post": view::card(cx, id)?, "undo": t.save(cx, cx.now)? }))
}

pub fn read_how(cx: &Cx, args: &Value) -> Out<How> {
    Ok(match args["how"].as_str() {
        Some("next") => How::Next,
        Some("first") => How::First,
        _ => How::At(read_at(cx, &args["date"], &args["time"])?.ok_or_else(|| user("error.failed"))?),
    })
}

pub fn call(cx: &Cx, name: &str, args: &Value) -> Rpc {
    let mut t = Track::default();
    match name {
        "post.save" => save(cx, args),
        "post.schedule" => {
            let p = found(cx, args)?;
            let done = schedule(cx, p.id, read_how(cx, args)?, &mut t)?;
            Ok(json!({ "posts": cards(cx, &done)?, "undo": t.save(cx, cx.now)? }))
        }
        "post.posted" => {
            let p = found(cx, args)?;
            let done = posted(cx, p.id, read_at(cx, &args["date"], &args["time"])?, &mut t)?;
            let next = done.next.map(|id| view::card(cx, id)).transpose()?;
            Ok(json!({ "posts": cards(cx, &done.ids)?, "undo": t.save(cx, cx.now)?, "next": next, "ended": done.ended }))
        }
        "post.unpost" => Ok(json!({ "undo": unpost(cx, args)?.save(cx, cx.now)? })),
        "post.posted_at" => posted_at(cx, args),
        "post.move" => turn(cx, args, move_to),
        "post.next" => turn(cx, args, to_next),
        "post.top" => turn(cx, args, to_top),
        "post.swap" => turn(cx, args, swap),
        "post.draft" => turn(cx, args, to_draft),
        "post.duplicate" => duplicate(cx, args),
        "post.delete" => Ok(json!({ "n": delete(cx, &ids(&args["ids"]))? })),
        "post.tags" => set_tags(cx, args),
        "post.repeat" => repeat(cx, args),
        "post.repeat_stop" => repeat_stop(cx, args),
        "note.save" => note_save(cx, args),
        _ => {
            cx.execute("DELETE FROM notes WHERE id = ?1", [args["id"].as_i64()])?;
            Ok(json!({}))
        }
    }
}
