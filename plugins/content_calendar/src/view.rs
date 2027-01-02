//! What the screen reads: everything at once, with each moment as a day and a time of the person's zone.
use crate::model::{self, Channel, Cx, Post, clip};
use crate::rpc::{Out, Rpc};
use crate::when::{self, DAY};
use crate::{db, files, posts, rules};
use chrono::{Datelike, Days, NaiveDate, NaiveTime};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Posted ones that come with the state.
const RECENT: i64 = 100 * DAY;
const PAGE: i64 = 50;
pub const COLORS: [&str; 18] = [
    "violet", "pink", "red", "orange", "yellow", "green", "teal", "blue", "gray", "violet_soft", "pink_soft", "red_soft", "orange_soft", "yellow_soft", "green_soft", "teal_soft",
    "blue_soft", "gray_soft",
];

pub fn is_color(c: &str) -> bool {
    COLORS.contains(&c)
}

pub fn templates() -> Value {
    serde_json::from_str(include_str!("templates.json")).unwrap_or_default()
}

pub fn fixed() -> Value {
    json!({ "services": rules::services(), "colors": COLORS, "templates": templates(), "explore": crate::feeds::explore() })
}

/// What a card needs from other tables, read once for all cards.
pub struct Book<'a> {
    cx: &'a Cx<'a>,
    rules: HashMap<i64, &'static Value>,
    kinds: HashMap<i64, String>,
    notes: HashMap<i64, i64>,
    groups: HashMap<String, i64>,
}

impl<'a> Book<'a> {
    pub fn open(cx: &'a Cx) -> Out<Self> {
        Ok(Book {
            cx,
            rules: model::channels(cx)?.iter().map(|c| (c.id, c.rules())).collect(),
            kinds: db::all(cx, "SELECT id, kind FROM files", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect(),
            notes: db::all(cx, "SELECT post_id, count(*) FROM notes GROUP BY post_id", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect(),
            groups: db::all(cx, "SELECT grp, count(*) FROM posts GROUP BY grp HAVING count(*) > 1", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect(),
        })
    }

    fn is_video(&self, file: Option<&i64>) -> bool {
        file.and_then(|f| self.kinds.get(f)).is_some_and(|k| k == "video")
    }

    fn problem(&self, p: &Post) -> bool {
        p.variants.iter().any(|v| {
            let Some(rules) = v.channel.and_then(|c| self.rules.get(&c)) else { return true };
            let kinds: Vec<&str> = v.files.iter().filter_map(|f| self.kinds.get(f)).map(String::as_str).collect();
            !rules::problems(rules, &v.kind, &v.parts, &v.extra, &kinds).is_empty()
        })
    }

    pub fn card(&self, p: &Post) -> Value {
        let tz = self.cx.tz;
        let at = if p.is("posted") { p.posted_at } else { p.at };
        let passed = p.at.is_some_and(|at| at <= self.cx.now);
        let first = &p.variants[0];
        let repeat = p.repeat.as_ref().and_then(posts::repeat_left).map(|(until, left)| json!({ "until": until, "left": left }));
        json!({
            "id": p.id, "rev": p.rev, "status": p.status, "due": p.is("scheduled") && passed, "overdue": p.is("draft") && passed,
            "at": at, "date": at.map(|a| when::date_of(a, tz)), "time": at.map(|a| when::time_of(a, tz)), "mode": p.mode,
            "group": p.grp, "group_n": self.groups.get(&p.grp).copied().unwrap_or(1), "idea_id": p.idea_id, "channels": p.channels(),
            "text": clip(&first.text(), 300), "parts_n": first.parts.len(), "kind": first.kind, "tags": p.tags,
            "thumb": first.files.first(), "video": self.is_video(first.files.first()), "files_n": first.files.len(),
            "notes_n": self.notes.get(&p.id).copied().unwrap_or(0), "repeat": repeat,
            "created": p.created, "created_date": when::date_of(p.created, tz), "problem": !p.is("posted") && self.problem(p), "sample": p.sample,
        })
    }

    pub fn cards(&self, list: &[Post]) -> Vec<Value> {
        list.iter().map(|p| self.card(p)).collect()
    }
}

pub fn card(cx: &Cx, id: i64) -> Rpc {
    Ok(Book::open(cx)?.card(&model::post(cx, id)?))
}

// ---------- ideas ----------

pub struct Idea {
    pub id: i64,
    pub rev: i64,
    pub title: String,
    pub body: String,
    pub stage_id: Option<i64>,
    pub tags: Vec<i64>,
    pub files: Vec<i64>,
    pub created: i64,
    pub sample: bool,
}

pub fn ideas(cx: &Cx, cond: &str, p: impl rusqlite::Params) -> Out<Vec<Idea>> {
    let list = |t: String| serde_json::from_str::<Value>(&t).map(|v| model::ids(&v)).unwrap_or_default();
    let sql = format!("SELECT id, rev, title, body, stage_id, tags, files, created, sample FROM ideas WHERE {cond} ORDER BY pos, id");
    Ok(db::all(cx, &sql, p, |r| {
        Ok(Idea { id: r.get(0)?, rev: r.get(1)?, title: r.get(2)?, body: r.get(3)?, stage_id: r.get(4)?, tags: list(r.get(5)?), files: list(r.get(6)?), created: r.get(7)?, sample: r.get(8)? })
    })?)
}

/// Which posts were made from which idea.
pub fn made_from(cx: &Cx) -> Out<HashMap<i64, Vec<i64>>> {
    let mut made: HashMap<i64, Vec<i64>> = HashMap::new();
    for (idea, post) in db::all(cx, "SELECT idea_id, id FROM posts WHERE idea_id IS NOT NULL ORDER BY id", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
        made.entry(idea).or_default().push(post);
    }
    Ok(made)
}

fn idea_card(book: &Book, i: &Idea, made: &HashMap<i64, Vec<i64>>, body: usize) -> Value {
    json!({
        "id": i.id, "rev": i.rev, "title": i.title, "body": clip(&i.body, body), "stage_id": i.stage_id, "tags": i.tags, "files_n": i.files.len(),
        "thumb": i.files.first(), "video": book.is_video(i.files.first()), "posts": made.get(&i.id).cloned().unwrap_or_default(),
        "created": i.created, "created_date": when::date_of(i.created, book.cx.tz), "sample": i.sample,
    })
}

pub fn idea(cx: &Cx, id: i64) -> Rpc {
    let found = ideas(cx, "id = ?1", [id])?.pop().ok_or_else(|| crate::rpc::user("error.gone"))?;
    let mut card = idea_card(&Book::open(cx)?, &found, &made_from(cx)?, usize::MAX);
    card["files"] = json!(found.files);
    Ok(json!({ "idea": card, "files": files::rows(cx, &found.files)? }))
}

// ---------- everything ----------

fn week_counts(cx: &Cx) -> Out<HashMap<i64, (i64, i64)>> {
    let (from, to) = when::week_span(cx.now, cx.tz, cx.week_start()?);
    let sql = "SELECT v.channel_id, count(*) FILTER (WHERE p.status = 'posted' AND p.posted_at >= ?1 AND p.posted_at < ?2), count(*) FILTER (WHERE p.status = 'scheduled' AND p.at >= ?1 AND p.at < ?2)
        FROM posts p JOIN variants v ON v.post_id = p.id WHERE v.channel_id IS NOT NULL GROUP BY 1";
    Ok(db::all(cx, sql, (from, to), |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.into_iter().collect())
}

/// Weeks in a row with a post, up to this one.
pub fn streak(cx: &Cx) -> Rpc {
    let start = cx.week_start()?;
    let week = |at: i64| when::week_of(when::local(at, cx.tz).date(), start);
    let posted: BTreeSet<NaiveDate> = db::all(cx, "SELECT posted_at FROM posts WHERE status = 'posted' AND posted_at IS NOT NULL", [], |r| r.get(0))?.into_iter().map(week).collect();
    let (from, to) = when::week_span(cx.now, cx.tz, start);
    let left = db::count(cx, "SELECT count(*) FROM posts WHERE status = 'scheduled' AND at >= ?1 AND at < ?2", (from, to))?;
    if posted.is_empty() && db::count(cx, "SELECT count(*) FROM posts", [])? == 0 {
        return Ok(Value::Null);
    }
    let this = week(cx.now);
    let back = (1..).map_while(|i| this.checked_sub_days(Days::new(7 * i))).take_while(|w| posted.contains(w)).count();
    let done = posted.contains(&this);
    let state = if done { "done" } else if left > 0 { "track" } else { "risk" };
    Ok(json!({ "weeks": back + usize::from(done), "state": state }))
}

pub fn channels(cx: &Cx) -> Out<Vec<Value>> {
    let weeks = week_counts(cx)?;
    let sql = "SELECT v.channel_id, count(*) FROM posts p JOIN variants v ON v.post_id = p.id WHERE p.status = 'scheduled' AND v.channel_id IS NOT NULL GROUP BY 1";
    let waiting: HashMap<i64, i64> = db::all(cx, sql, [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    let all = model::channels(cx)?;
    Ok(all.iter().map(|c| {
        let (posted, scheduled) = weeks.get(&c.id).copied().unwrap_or_default();
        json!({ "id": c.id, "service": c.service, "name": c.name, "tz": c.tz, "schedule": when::schedule_json(&c.schedule), "paused": c.paused, "goal": c.goal, "sample": c.sample, "rev": c.rev,
            "upcoming": waiting.get(&c.id).copied().unwrap_or(0), "week": { "posted": posted, "scheduled": scheduled }, "per_week": when::per_week(&c.schedule) })
    }).collect())
}

pub fn tags(cx: &Cx) -> Out<Vec<Value>> {
    let used: HashMap<i64, i64> = db::all(cx, "SELECT j.value, count(*) FROM (SELECT tags FROM posts UNION ALL SELECT tags FROM ideas) t, json_each(t.tags) j GROUP BY 1", [], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
    Ok(db::all(cx, "SELECT id, name, color, rev FROM tags ORDER BY id", [], |r| {
        let id: i64 = r.get(0)?;
        Ok(json!({ "id": id, "name": r.get::<_, String>(1)?, "color": r.get::<_, String>(2)?, "rev": r.get::<_, i64>(3)?, "used": used.get(&id).copied().unwrap_or(0) }))
    })?)
}

pub fn stages(cx: &Cx) -> Out<Vec<Value>> {
    Ok(db::all(cx, "SELECT id, name, rev FROM stages ORDER BY pos, id", [], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "rev": r.get::<_, i64>(2)? })))?)
}

/// Posted ones before a moment, the newest first.
fn posted_before(cx: &Cx, before: i64, since: i64, most: i64) -> Out<Vec<Post>> {
    let cond = "status = 'posted' AND posted_at < ?1 AND posted_at >= ?2 ORDER BY posted_at DESC, id DESC LIMIT ?3";
    let mut list = model::posts(cx, cond, (before, since, most))?;
    list.sort_by_key(|p| std::cmp::Reverse((p.posted_at, p.id)));
    Ok(list)
}

pub fn state(cx: &Cx) -> Rpc {
    let set = |key: &str| db::setting(cx, key);
    let book = Book::open(cx)?;
    let mut live = model::posts(cx, "status <> 'posted'", [])?;
    live.sort_by_key(|p| (p.at.is_none(), p.at, p.id));
    live.extend(posted_before(cx, i64::MAX, cx.now - RECENT, -1)?);
    let made = made_from(cx)?;
    let ideas: Vec<Value> = ideas(cx, "1", [])?.iter().map(|i| idea_card(&book, i, &made, 400)).collect();
    let strings = |sql: &str, names: &[&str]| {
        db::all(cx, sql, [], |r| {
            let mut row = json!({ "id": r.get::<_, i64>(0)?, "rev": r.get::<_, i64>(1)? });
            for (i, n) in names.iter().enumerate() {
                row[*n] = json!(r.get::<_, String>(i + 2)?);
            }
            Ok(row)
        })
    };
    let views = db::all(cx, "SELECT id, name, data FROM views ORDER BY pos, id", [], |r| {
        Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "data": serde_json::from_str::<Value>(&r.get::<_, String>(2)?).unwrap_or_default() }))
    })?;
    let who = set("who")?;
    let mut zones = when::zones();
    if !zones.contains(&cx.tz.name()) {
        zones.push(cx.tz.name());
    }
    Ok(json!({
        "rev": db::rev(cx)?, "today": cx.today(), "now": when::time_of(cx.now, cx.tz), "tz": cx.tz.name(), "week_start": cx.week_start()?, "zones": zones,
        "started": set("started")? == true, "sample": crate::sample::is_there(cx)?, "show_slots": set("show_slots")? != false, "look": set("look")?,
        "who": { "what": who["what"].as_str().unwrap_or_default(), "whom": who["whom"].as_str().unwrap_or_default() },
        "channels": channels(cx)?, "stages": stages(cx)?, "tags": tags(cx)?,
        "hashtags": strings("SELECT id, rev, name, text FROM hashtags ORDER BY id", &["name", "text"])?,
        "templates": strings("SELECT id, rev, emoji, title, body FROM templates ORDER BY created DESC, id DESC", &["emoji", "title", "body"])?,
        "views": views, "ideas": ideas, "posts": book.cards(&live),
        "older": db::count(cx, "SELECT count(*) FROM posts WHERE status = 'posted' AND posted_at < ?1", [cx.now - RECENT])? > 0,
        "posted_n": db::count(cx, "SELECT count(*) FROM posts WHERE status = 'posted'", [])?,
        "streak": streak(cx)?,
        "resume": db::one(cx, "SELECT id FROM posts WHERE status = 'draft' AND NOT kept AND NOT sample ORDER BY id DESC LIMIT 1", [], |r| r.get::<_, i64>(0))?,
    }))
}

pub fn older(cx: &Cx, args: &Value) -> Rpc {
    let mut list = posted_before(cx, args["before"].as_i64().unwrap_or(i64::MAX), i64::MIN, PAGE + 1)?;
    let more = list.len() as i64 > PAGE;
    list.truncate(PAGE as usize);
    Ok(json!({ "posts": Book::open(cx)?.cards(&list), "older": more }))
}

/// The moments from the first day to the end of the last.
fn span(cx: &Cx, args: &Value) -> Out<(i64, i64)> {
    let day = |k: &str| args[k].as_str().and_then(when::read_date).ok_or_else(|| crate::rpc::user("error.failed"));
    let (from, to) = (day("from")?, day("to")?);
    Ok((when::instant(from.into(), cx.tz), when::instant((to + Days::new(1)).into(), cx.tz)))
}

pub fn range(cx: &Cx, args: &Value) -> Rpc {
    let (from, to) = span(cx, args)?;
    Ok(json!({ "posts": Book::open(cx)?.cards(&posted_before(cx, to, from, -1)?) }))
}

/// The post, its files, notes and the others made with it.
pub fn whole(cx: &Cx, id: i64) -> Rpc {
    let p = model::post(cx, id)?;
    let book = Book::open(cx)?;
    let mut card = book.card(&p);
    card["content_rev"] = json!(p.content_rev);
    card["variants"] = p.variants.iter().map(model::Variant::json).collect();
    card["repeat_full"] = match p.repeat.as_ref().and_then(|r| Some((r, posts::repeat_left(r)?))) {
        Some((r, (until, left))) => json!({ "every": r["every"], "unit": r["unit"], "times": r["times"], "left": left, "until": until }),
        None => Value::Null,
    };
    card["twin"] = json!(twins(cx, &p)?);
    let files: Vec<i64> = p.variants.iter().flat_map(|v| v.files.clone()).collect::<BTreeSet<_>>().into_iter().collect();
    let notes = db::all(cx, "SELECT id, text, at, rev FROM notes WHERE post_id = ?1 ORDER BY at, id", [id], |r| {
        let at: i64 = r.get(2)?;
        Ok(json!({ "id": r.get::<_, i64>(0)?, "text": r.get::<_, String>(1)?, "at": at, "date": when::date_of(at, cx.tz), "time": when::time_of(at, cx.tz), "rev": r.get::<_, i64>(3)? }))
    })?;
    let group = model::posts(cx, "grp = ?1 AND id <> ?2", (&p.grp, id))?;
    Ok(json!({ "post": card, "files": files::rows(cx, &files)?, "notes": notes, "group": book.cards(&group) }))
}

/// Channels that have the very same text within a day of this post.
fn twins(cx: &Cx, p: &Post) -> Out<Vec<i64>> {
    let at = p.posted_at.or(p.at).unwrap_or(cx.now);
    let near = model::posts(cx, "id <> ?1 AND coalesce(posted_at, at) BETWEEN ?2 AND ?3", (p.id, at - DAY, at + DAY))?;
    let said = |v: &&model::Variant| !v.text().trim().is_empty() && near.iter().any(|q| q.variants.iter().any(|w| w.channel == v.channel && w.parts == v.parts));
    Ok(p.variants.iter().filter(said).filter_map(|v| v.channel).collect())
}

// ---------- the widgets ----------

/// Posts named to a widget, more than fit on the largest one.
const GLANCE: i64 = 30;

/// What the desktop asks for: the next posts, and how the week goes on each channel.
pub fn glance(cx: &Cx) -> Rpc {
    let next = model::posts(cx, "status = 'scheduled' ORDER BY at, id LIMIT ?1", [GLANCE])?;
    let mut next = Book::open(cx)?.cards(&next);
    next.sort_by_key(|p| (p["at"].as_i64(), p["id"].as_i64()));
    let n = |cond: &str| db::count(cx, &format!("SELECT count(*) FROM posts WHERE {cond}"), []);
    let due = db::count(cx, "SELECT count(*) FROM posts WHERE status = 'scheduled' AND at <= ?1", [cx.now])?;
    Ok(json!({
        "rev": db::rev(cx)?, "today": cx.today(), "tz": cx.tz.name(), "week_start": cx.week_start()?, "started": db::setting(cx, "started")? == true,
        "next": next, "due": due, "scheduled": n("status = 'scheduled'")?, "drafts": n("status = 'draft'")?, "channels": channels(cx)?, "streak": streak(cx)?,
    }))
}

// ---------- open times ----------

pub struct Open {
    pub channel: i64,
    pub at: i64,
    pub tip: bool,
}

/// Open times of the schedules, and recommended ones for a channel without a schedule in a week without a post.
/// Those are given for up to three channels: of all, or of the `only` ones asked for.
pub fn open_times(cx: &Cx, from: i64, to: i64, only: Option<&[i64]>) -> Out<Vec<Open>> {
    let all = model::channels(cx)?;
    let start = cx.week_start()?;
    let (from, to) = (from.max(cx.now), to.min(cx.now.max(from) + 400 * DAY));
    let asked = |c: &Channel| only.is_none_or(|o| o.contains(&c.id));
    let few = all.iter().filter(|c| asked(c)).count() < 4;
    let mut found = vec![];
    for (i, ch) in all.iter().enumerate().filter(|(_, c)| asked(c) && !c.paused) {
        let taken = posts::taken(cx, ch.id, 0)?;
        if when::per_week(&ch.schedule) > 0 {
            let open = when::times(&ch.schedule, ch.zone(), if from > cx.now { from - 1 } else { from }, to).into_iter().filter(|at| *at < to && !taken.contains(at));
            found.extend(open.map(|at| Open { channel: ch.id, at, tip: false }));
            continue;
        }
        if !few || from >= to {
            continue;
        }
        let sql = "SELECT p.posted_at FROM posts p JOIN variants v ON v.post_id = p.id WHERE v.channel_id = ?1 AND p.status = 'posted'";
        let week = |at: i64| when::week_of(when::local(at, cx.tz).date(), start);
        let posted: Vec<i64> = db::all(cx, sql, [ch.id], |r| r.get(0))?;
        let busy: HashSet<NaiveDate> = taken.iter().copied().chain(posted).map(week).collect();
        let (mut day, last) = (week(from), when::local(to, cx.tz).date());
        while day <= last {
            if !busy.contains(&week(when::instant(day.into(), cx.tz))) {
                let weekday = day.weekday().num_days_from_monday() as usize;
                for (d, hour) in &when::TIPS[..3] {
                    if (d + i) % 7 == weekday {
                        let at = when::instant(day.and_time(NaiveTime::from_hms_opt(*hour, 0, 0).unwrap_or_default()), ch.zone());
                        if at > from && at < to {
                            found.push(Open { channel: ch.id, at, tip: true });
                        }
                    }
                }
            }
            day = day + Days::new(1);
        }
    }
    found.sort_by_key(|o| o.at);
    Ok(found)
}

pub fn slots(cx: &Cx, args: &Value) -> Rpc {
    let (from, to) = span(cx, args)?;
    let open = open_times(cx, from, to, None)?;
    let json = |o: &Open| json!({ "channel": o.channel, "at": o.at, "date": when::date_of(o.at, cx.tz), "time": when::time_of(o.at, cx.tz), "kind": if o.tip { "tip" } else { "slot" } });
    Ok(json!({ "slots": open.iter().map(json).collect::<Vec<_>>() }))
}
