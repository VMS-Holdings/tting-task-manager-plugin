//! Made-up channels, ideas and posts to look around with, laid around the day they are opened.
use crate::model::{self, Cx, Post, Variant, known};
use crate::pictures::PICTURES;
use crate::rpc::{Out, Rpc};
use crate::undo::Track;
use crate::when::{self, DAY, HOUR, MINUTE, Schedule};
use crate::{channels, db, files, ideas, posts, rules, view};
use chrono::{Days, NaiveTime};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

pub fn is_there(cx: &Cx) -> Out<bool> {
    Ok(db::count(cx, "SELECT (SELECT count(*) FROM channels WHERE sample) + (SELECT count(*) FROM posts WHERE sample) + (SELECT count(*) FROM ideas WHERE sample)", [])? > 0)
}

fn text(cx: &Cx, v: &Value) -> String {
    let key = v.as_str().unwrap_or_default().trim_start_matches('$');
    if key.starts_with("sample.") { cx.t(key) } else { key.into() }
}

/// The picture as a file of the plugin. A channel for videos gets it as the still of one, so nothing is missing there.
fn picture(cx: &Cx, name: &str, video: bool) -> Out<Option<i64>> {
    use base64::Engine;
    let Some((_, bytes)) = PICTURES.iter().find(|p| p.0 == name) else { return Ok(None) };
    let id = files::keep(cx, &cx.env.data, &format!("{name}.svg"), "image/svg+xml", &json!({ "w": 400, "h": 300 }), |to| std::fs::write(to, bytes))?;
    let data = format!("data:image/svg+xml;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes));
    cx.execute("UPDATE files SET thumb = ?2, kind = ?3 WHERE id = ?1", (id, data, if video { "video" } else { "image" }))?;
    Ok(Some(id))
}

fn schedule_of(v: &Value) -> Schedule {
    when::read_schedule(&DAYS.iter().map(|d| json!({ "on": v[*d].is_array(), "times": v[*d] })).collect())
}

/// When a post of the sample is, so that at any hour of the day exactly one waits to be posted.
fn moment(cx: &Cx, p: &Value) -> Option<i64> {
    let day = when::local(cx.now, cx.tz).date();
    let on = |days: i64, time: NaiveTime| {
        let day = if days < 0 { day - Days::new(days.unsigned_abs()) } else { day + Days::new(days as u64) };
        when::instant(day.and_time(time), cx.tz)
    };
    if p["due"] == true {
        let early = on(0, NaiveTime::from_hms_opt(0, 1, 0)?);
        return Some((when::minute(cx.now) - HOUR).max(early).min(when::minute(cx.now)));
    }
    let (days, time) = (p["day"].as_i64()?, when::read_time(p["time"].as_str()?)?);
    let at = on(days, time);
    Some(match p["status"].as_str() {
        Some("posted") if at > cx.now => on(days - 1, time),
        Some("scheduled") if at <= cx.now => on(days + 1, time),
        _ => at,
    })
}

pub fn load(cx: &Cx) -> Rpc {
    if is_there(cx)? {
        return Ok(json!({}));
    }
    let all: Value = serde_json::from_str(include_str!("sample.json")).unwrap_or_default();
    let list = |k: &str| all[k].as_array().cloned().unwrap_or_default();
    let of = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let mut chans: HashMap<String, i64> = HashMap::new();
    let mut tags: HashMap<String, i64> = HashMap::new();
    let mut made: HashMap<String, i64> = HashMap::new();
    for c in list("channels") {
        let id = channels::insert_sample(cx, &of(&c["service"]), &text(cx, &c["name"]), &schedule_of(&c["schedule"]), c["goal"].as_i64().unwrap_or(0))?;
        chans.insert(of(&c["key"]), id);
    }
    for t in list("tags") {
        let name = text(cx, &t["name"]);
        let id = match crate::shelf::tag_id(cx, &name)? {
            Some(id) => id,
            None => {
                cx.execute("INSERT INTO tags (name, color, sample) VALUES (?1, ?2, 1)", (name, of(&t["color"])))?;
                cx.last_insert_rowid()
            }
        };
        tags.insert(of(&t["key"]), id);
    }
    let tags_of = |v: &Value| v["tags"].as_array().into_iter().flatten().filter_map(|t| tags.get(t.as_str()?).copied()).collect::<Vec<_>>();
    let stages: Vec<i64> = view::stages(cx)?.iter().filter_map(|s| s["id"].as_i64()).collect();
    for (n, i) in list("ideas").iter().enumerate().rev() {
        let stage = i["stage"].as_u64().and_then(|n| n.checked_sub(1)).and_then(|n| stages.get(n as usize).copied());
        let new = ideas::New { title: text(cx, &i["title"]), body: text(cx, &i["body"]), tags: tags_of(i), files: picture(cx, &of(&i["pic"]), false)?.into_iter().collect() };
        made.insert(of(&i["key"]), ideas::insert(cx, stage, &new, cx.now - (n as i64 + 2) * 7 * HOUR, true)?);
    }
    for (n, p) in list("posts").iter().enumerate() {
        let mut variants = vec![];
        for k in p["channels"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            let ch = model::channel(cx, chans[k])?;
            let mut v = channels::say(&ch, &text(cx, if p["texts"][k].is_string() { &p["texts"][k] } else { &p["text"] }));
            let has = |id: &str| ch.rules()["extra"].as_array().is_some_and(|x| x.iter().any(|x| x["id"] == id));
            let mut extra: Map<String, Value> = p["extra"].as_object().cloned().unwrap_or_default();
            if p["comment"].is_string() {
                extra.insert("comment".into(), p["comment"].clone());
            }
            v.extra = extra.iter().filter(|(id, _)| has(id)).map(|(id, x)| (id.clone(), json!(text(cx, x)))).collect();
            let video = rules::kind(ch.rules(), "")["need"] == "video";
            v.files = picture(cx, &of(&p["pic"]), video)?.into_iter().collect();
            variants.push(v);
        }
        if variants.is_empty() {
            variants.push(Variant { parts: vec![text(cx, &p["text"])], files: picture(cx, &of(&p["pic"]), false)?.into_iter().collect(), ..Variant::default() });
        }
        let at = moment(cx, p);
        let mut post = Post { tags: tags_of(p), idea_id: made.get(&of(&p["idea"])).copied(), sample: true, ..Post::draft(0, variants) };
        post.status = p["status"].as_str().unwrap_or("draft").into();
        post.created = at.unwrap_or(cx.now).min(cx.now) - 2 * DAY - n as i64 * 13 * MINUTE;
        (post.at, post.posted_at) = (at, at.filter(|_| post.is("posted")));
        if let (true, Some(at), Some(id)) = (post.is("scheduled"), at, post.channels().first()) {
            let ch = model::channel(cx, *id)?;
            if at > cx.now && when::times(&ch.schedule, ch.zone(), at - 1, at).contains(&at) {
                post.mode = "slot".into();
            }
        }
        let id = post.insert(cx)?;
        if p["note"].is_string() {
            cx.execute("INSERT INTO notes (post_id, text, at) VALUES (?1, ?2, ?3)", (id, text(cx, &p["note"]), cx.now - 5 * HOUR))?;
        }
        if let Some(r) = p["repeat"].as_object() {
            posts::repeat(cx, &json!({ "id": id, "every": r["every"], "unit": r["unit"], "times": r["times"] }))?;
        }
    }
    db::put_setting(cx, "started", &json!(true))?;
    Ok(json!({}))
}

/// Takes the sample away. A sample channel the person wrote for stays as their own.
pub fn clear(cx: &Cx) -> Rpc {
    let own: Vec<i64> = db::all(cx, "SELECT id FROM ideas WHERE sample", [], |r| r.get(0))?;
    cx.execute("DELETE FROM posts WHERE sample", [])?;
    ideas::delete(cx, &own)?;
    for ch in model::channels(cx)?.iter().filter(|c| c.sample) {
        if db::count(cx, "SELECT count(*) FROM variants WHERE channel_id = ?1", [ch.id])? == 0 {
            cx.execute("DELETE FROM channels WHERE id = ?1", [ch.id])?;
        } else {
            cx.execute("UPDATE channels SET sample = 0, rev = rev + 1 WHERE id = ?1", [ch.id])?;
            posts::reflow(cx, ch.id, &[], false, &mut Track::default())?;
        }
    }
    let tags: Vec<i64> = db::all(cx, "SELECT id FROM tags WHERE sample", [], |r| r.get(0))?;
    let used = "SELECT (SELECT count(*) FROM posts, json_each(posts.tags) j WHERE j.value = ?1) + (SELECT count(*) FROM ideas, json_each(ideas.tags) j WHERE j.value = ?1)";
    for id in known(cx, "tags", &tags)? {
        if db::count(cx, used, [id])? == 0 {
            cx.execute("DELETE FROM tags WHERE id = ?1", [id])?;
        } else {
            cx.execute("UPDATE tags SET sample = 0 WHERE id = ?1", [id])?;
        }
    }
    files::forget_sample(cx)?;
    Ok(json!({}))
}
