//! Ideas: one card with a title, what it is about and why somebody would press it.
use crate::common::{self, ANGLE, NOTES, TITLE, TOPIC, URL, clip, has_words, merge, wrong};
use crate::tube::{self, Video, What};
use crate::{ai, channels, count, planned, scripts, templates};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::types::Value as Sql;
use plugin_kit::rusqlite::{self, Connection, Row, params, params_from_iter};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db, now_ms};
use unicode_segmentation::UnicodeSegmentation;

pub const AT_ONCE: usize = 50;
pub const STATUSES: [&str; 4] = ["new", "considering", "scripted", "archived"];
pub const SOURCES: [&str; 6] = ["ai", "manual", "video", "channel", "chat", "calendar"];
const SORTS: [(&str, &str); 5] = [
    ("added", "created DESC, id DESC"),
    ("oldest", "created, id"),
    ("updated", "updated DESC, id DESC"),
    ("times", "from_times IS NULL, from_times DESC, id DESC"),
    ("title", "title COLLATE NOCASE, id"),
];
const SHOWN: i64 = 60;
pub const WISH: usize = 2_000;
const TRANSCRIPT: usize = 100_000;
const TASTE: usize = 20;
/// Titles a new one is held against.
const KNOWN: usize = 5_000;
const MODELLED: usize = 10;
/// Letters of an id another plugin gives.
pub const OTHER_ID: usize = 100;

const ROW: &str = "SELECT id, channel, title, topic, angle, notes, emoji, length, template, status, was, source, from_title, from_channel, from_url, from_views, from_times, from_thumb,
    created, updated, rev, sample, (SELECT max(s.id) FROM scripts s WHERE s.idea = ideas.id) FROM ideas";

/// An idea to be saved. What is empty was not said.
#[derive(Debug, Clone, Default)]
pub struct New {
    pub title: String,
    pub topic: String,
    pub angle: String,
    pub emoji: String,
    pub length: Option<i64>,
    pub template: Option<String>,
    pub source: &'static str,
    pub from: Option<From>,
    /// The other plugin and its row.
    pub other: Option<(&'static str, String)>,
    pub scripted: bool,
}

#[derive(Debug, Clone, Default)]
pub struct From {
    pub title: String,
    pub channel: String,
    pub url: String,
    pub thumb: String,
    pub views: Option<i64>,
    pub times: Option<f64>,
}

fn emoji(text: &str) -> String {
    text.trim().graphemes(true).next().filter(|g| g.chars().count() <= 12).unwrap_or_default().to_string()
}

fn of(app: &App, r: &Row<'_>) -> rusqlite::Result<(Value, Option<i64>)> {
    let text = |at: usize| r.get::<_, String>(at);
    let (length, times, from) = (r.get::<_, Option<i64>>(7)?, r.get::<_, Option<f64>>(16)?, text(12)?);
    let from = (!from.is_empty()).then_some(json!({ "title": from, "channel": text(13)?, "url": text(14)?, "views": r.get::<_, Option<i64>>(15)?, "times": times,
        "strength": times.map(count::strength), "thumb": text(17)? }));
    let row = json!({ "id": r.get::<_, i64>(0)?, "channel": r.get::<_, i64>(1)?, "title": text(2)?, "topic": text(3)?, "angle": text(4)?, "notes": text(5)?, "emoji": text(6)?,
        "length": length, "template": r.get::<_, Option<String>>(8)?, "length_text": length.map(|n| common::time(app, n)), "status": text(9)?, "was": text(10)?, "source": text(11)?,
        "from": from, "script": null, "created": r.get::<_, i64>(18)?, "updated": r.get::<_, i64>(19)?, "rev": r.get::<_, i64>(20)?, "sample": r.get::<_, bool>(21)? });
    Ok((row, r.get(22)?))
}

fn with_script(app: &App, c: &Connection, (mut row, script): (Value, Option<i64>)) -> Rpc {
    if let Some(id) = script {
        let s = scripts::row(app, c, id)?;
        row["script"] = json!({ "id": id, "title": s["title"], "length": s["measure"]["about"], "target": s["target"]["time"], "stage": s["stage"], "versions": s["versions"] });
    }
    Ok(row)
}

pub fn get(app: &App, c: &Connection, id: i64) -> Rpc {
    with_script(app, c, db::one(c, &format!("{ROW} WHERE id = ?1"), [id], |r| of(app, r))?.ok_or_else(|| user("error.gone"))?)
}

pub fn list(app: &App, c: &Connection, args: &Value) -> Rpc {
    let Some(channel) = channels::shown(c, args)? else {
        return Ok(json!({ "rows": [], "more": false, "total": 0, "sources": [] }));
    };
    let mut params = vec![Sql::Integer(channel)];
    let mut cond = "channel = ?1".to_string();
    let mut only = |name: &str, all: &[&str]| -> Out<bool> {
        if args[name].as_str().is_none_or(str::is_empty) {
            return Ok(false);
        }
        params.push(Sql::Text(common::one_of(args, name, all)?.into()));
        cond += &format!(" AND {name} = ?{}", params.len());
        Ok(true)
    };
    let by_status = only("status", &STATUSES)?;
    only("source", &SOURCES)?;
    if !by_status {
        cond += " AND status <> 'archived'";
    }
    cond += &has_words("title || ' ' || topic || ' ' || angle", &common::words(args)?, &mut params);
    let total = db::count(c, &format!("SELECT count(*) FROM ideas WHERE {cond}"), params_from_iter(&params))?;
    let sort = args["sort"].as_str().unwrap_or("added");
    let order = SORTS.iter().find(|s| s.0 == sort).ok_or_else(|| wrong(format!("`sort` must be one of: {}", SORTS.map(|s| s.0).join(", "))))?.1;
    let (limit, offset) = common::part(args, SHOWN, 100);
    let found = db::all(c, &format!("{ROW} WHERE {cond} ORDER BY {order} LIMIT {limit} OFFSET {offset}"), params_from_iter(&params), |r| of(app, r))?;
    let rows = found.into_iter().map(|row| with_script(app, c, row)).collect::<Out<Vec<_>>>()?;
    let sources: Vec<String> = db::all(c, "SELECT source FROM ideas WHERE channel = ?1 GROUP BY source ORDER BY min(id)", [channel], |r| r.get(0))?;
    Ok(json!({ "more": offset + (rows.len() as i64) < total, "rows": rows, "total": total, "sources": sources }))
}

/// `(title, topic, angle, emoji)` and more of what the screen or a tool sends. None without a title.
pub fn read(c: &Connection, v: &Value, source: &'static str) -> Out<Option<New>> {
    let title = common::text(v, "title", TITLE)?;
    if title.is_empty() {
        return Ok(None);
    }
    let given = |key: &str| !v[key].is_null() && v[key] != "";
    let length = if given("length") { Some(common::length(&v["length"])?) } else { None };
    let template = if given("template") { Some(templates::known(c, &v["template"])?) } else { None };
    let emoji = emoji(&common::text(v, "emoji", 40)?);
    Ok(Some(New { title, topic: common::text(v, "topic", TOPIC)?, angle: common::text(v, "angle", ANGLE)?, emoji, length, template, source, ..New::default() }))
}

pub fn insert(c: &Connection, channel: i64, all: &[New]) -> Out<Vec<i64>> {
    let now = now_ms();
    let mut ids = vec![];
    for (n, idea) in all.iter().enumerate() {
        let from = idea.from.clone().unwrap_or_default();
        let (plugin, row) = idea.other.clone().unwrap_or_default();
        // The first one of a batch is the newest, so a batch is shown in its own order.
        let at = now + (all.len() - n) as i64 - 1;
        c.execute(
            "INSERT INTO ideas (channel, title, topic, angle, emoji, length, template, status, source, from_title, from_channel, from_url, from_views, from_times, from_thumb, other_plugin,
                other_id, created, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?18)",
            params![channel, idea.title, idea.topic, idea.angle, idea.emoji, idea.length, idea.template, if idea.scripted { "scripted" } else { "new" }, idea.source, from.title,
                from.channel, from.url, from.views, from.times, from.thumb, plugin, row, at],
        )?;
        ids.push(c.last_insert_rowid());
    }
    db::bump(c)?;
    Ok(ids)
}

/// 1 to 50 ideas in one go. Those without a title are left out.
pub fn add(app: &App, c: &Connection, args: &Value, source: &'static str) -> Out<Vec<i64>> {
    let given = args["ideas"].as_array().filter(|a| a.len() <= AT_ONCE).ok_or_else(|| wrong(format!("`ideas` must hold 1 to {AT_ONCE} ideas")))?;
    let mut all: Vec<New> = given.iter().map(|v| read(c, v, source)).collect::<Out<Vec<_>>>()?.into_iter().flatten().collect();
    if all.is_empty() {
        return Err(user("error.title"));
    }
    if source == "chat" {
        for (idea, v) in all.iter_mut().zip(given.iter().filter(|v| v["title"].as_str().is_some_and(|t| !t.trim().is_empty()))) {
            if let Some(post) = v["planned"].as_str().filter(|p| !p.is_empty()) {
                if planned::taken(c)?.contains(post) {
                    return Err(user("error.calendar"));
                }
                (idea.source, idea.other) = ("calendar", Some((planned::PLUGIN, clip(post, OTHER_ID))));
            }
        }
    }
    let channel = channels::home(app, c, args)?;
    insert(c, channel, &all)
}

fn clean(c: &Connection, name: &str, v: &Value) -> Out<Value> {
    let text = |most: usize| common::text(&json!({ name: v }), name, most);
    match name {
        "title" => text(TITLE).and_then(|t| if t.is_empty() { Err(user("error.title")) } else { Ok(json!(t)) }),
        "topic" => Ok(json!(text(TOPIC)?)),
        "angle" => Ok(json!(text(ANGLE)?)),
        "notes" => Ok(json!(text(NOTES)?)),
        "emoji" => Ok(json!(emoji(&text(40)?))),
        "length" if v.is_null() => Ok(Value::Null),
        "length" => Ok(json!(common::length(v)?)),
        "template" if v.is_null() || v == "" => Ok(Value::Null),
        "template" => Ok(json!(templates::known(c, v)?)),
        _ => Err(wrong(format!("an idea has no `{name}` to change"))),
    }
}

pub fn save(app: &App, c: &Connection, args: &Value) -> Rpc {
    let id = common::id(args, "id")?;
    let (fields, clashes) = merge(&get(app, c, id)?, args, |name, v| clean(c, name, v))?;
    if !fields.is_empty() {
        common::update(c, "ideas", id, &fields)?;
    }
    Ok(json!({ "row": get(app, c, id)?, "clashes": clashes }))
}

/// An idea with a script stays where it is: its status follows the script.
pub fn go(c: &Connection, args: &Value) -> Rpc {
    let ids = common::ids(args, "ids", 1_000)?;
    let to = common::one_of(args, "to", &["new", "considering", "archived", "restore"])?;
    let (mut moved, mut skipped) = (vec![], vec![]);
    for id in &ids {
        let found = db::one(c, "SELECT status, was FROM ideas WHERE id = ?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let (status, was) = match found {
            Some((status, _)) if status == "scripted" && ids.len() == 1 => return Err(user("error.scripted")),
            Some((status, was)) if status != "scripted" && (to != "restore" || status == "archived") => (status, was),
            _ => {
                skipped.push(*id);
                continue;
            }
        };
        let next = if to == "restore" { was.as_str() } else { to };
        if next != status {
            let before = if next == "archived" { &status } else { &was };
            c.execute("UPDATE ideas SET status = ?2, was = ?3 WHERE id = ?1", (id, next, before))?;
            common::touch(c, "ideas", *id)?;
        }
        moved.push(json!({ "id": id, "was": status }));
    }
    Ok(json!({ "moved": moved, "skipped": skipped }))
}

/// Its script stays.
pub fn delete(c: &Connection, id: i64) -> Out<()> {
    if c.execute("DELETE FROM ideas WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    Ok(db::bump(c)?)
}

fn taste(c: &Connection, channel: Option<i64>) -> Out<ai::Taste> {
    let titles = |cond: &str, most: usize| db::all(c, &format!("SELECT title FROM ideas WHERE channel = ?1 {cond} ORDER BY updated DESC, id DESC LIMIT {most}"), [channel], |r| r.get(0));
    Ok(ai::Taste { kept: titles("AND status IN ('considering', 'scripted')", TASTE)?, away: titles("AND status = 'archived'", TASTE)?, all: titles("", KNOWN)? })
}

fn choices(app: &App, c: &Connection) -> Out<Vec<(String, String)>> {
    Ok(templates::all(app, c)?.into_iter().map(|t| (t.id, format!("{}: {}", t.name, t.about))).collect())
}

/// What the model gave, as it is saved.
fn made(c: &Connection, ideas: Vec<ai::Idea>, source: &'static str, from: &[From]) -> Out<Vec<New>> {
    let one = |i: ai::Idea| -> Out<New> {
        let template = i.template.map(|t| -> Out<_> { Ok(templates::exists(c, &t)?.then_some(t)) }).transpose().map(Option::flatten);
        Ok(New {
            title: clip(i.title.trim(), TITLE),
            topic: clip(i.topic.trim(), TOPIC),
            angle: clip(i.angle.trim(), ANGLE),
            emoji: emoji(&i.emoji),
            length: i.length.map(|n| n.clamp(*common::LENGTH.start(), *common::LENGTH.end())),
            template: template?,
            source,
            from: i.model.and_then(|n| from.get(n)).or(from.first()).cloned(),
            ..New::default()
        })
    };
    ideas.into_iter().map(one).collect()
}

fn keep(app: &App, args: &Value, ideas: Vec<ai::Idea>, source: &'static str, from: &[From]) -> Rpc {
    if ideas.is_empty() {
        return Err(user("error.nothing_new"));
    }
    app.write(|c| {
        let all = made(c, ideas, source, from)?;
        let channel = channels::home(app, c, args)?;
        Ok(json!({ "ids": insert(c, channel, &all)?, "asked": args["count"] }))
    })
}

fn how_many(args: &Value) -> Out<usize> {
    args["count"].as_u64().filter(|n| (1..=20).contains(n)).map(|n| n as usize).ok_or_else(|| wrong("`count` must be 1 to 20"))
}

pub fn make(app: &App, args: &Value) -> Rpc {
    let (count, wish, about) = (how_many(args)?, common::text(args, "wish", WISH)?, common::text(args, "about", 2_000)?);
    if !about.is_empty() {
        app.write(|c| {
            let id = channels::home(app, c, args)?;
            let rev = &channels::get(c, id)?["rev"];
            channels::save(c, &json!({ "id": id, "rev": rev, "set": { "about": about } }))
        })?;
    }
    let c = app.db()?;
    let channel = channels::for_ai(app, &c, args)?;
    if channel.about.is_empty() && wish.is_empty() {
        return Err(user("error.needs_about"));
    }
    let (taste, choices) = (taste(&c, channels::shown(&c, args)?)?, choices(app, &c)?);
    keep(app, args, ai::ideas(app, &channel, count, &wish, &taste, &choices)?, "ai", &[])
}

fn video(v: &Video) -> Value {
    json!({ "title": v.title, "views": v.views, "times": v.times, "strength": v.times.map(count::strength), "url": v.url, "thumb": v.thumb, "channel": v.channel })
}

/// A public video, or the best of the last ones of a channel. `short_too`: videos under a minute count as well.
pub fn look_at(what: &str, min_views: i64, short_too: bool) -> Rpc {
    match tube::what(what) {
        What::Video(url) => {
            if !short_too && (tube::is_short(what) || tube::is_short(&url)) {
                return Err(user("error.short_video"));
            }
            let v = tube::video(&url)?;
            Ok(json!({ "kind": "video", "name": v.channel, "count": 1, "videos": [video(&v)], "few": false }))
        }
        What::Channel(channel) => {
            let (name, all) = tube::channel(&channel)?;
            let (best, few) = tube::best(&all, min_views, short_too);
            if best.is_empty() {
                return Err(user("error.no_videos"));
            }
            Ok(json!({ "kind": "channel", "name": name, "count": all.len(), "videos": best.iter().map(video).collect::<Vec<_>>(), "few": few }))
        }
        What::Neither => Err(user("error.address")),
    }
}

pub fn look(app: &App, args: &Value) -> Rpc {
    let c = app.db()?;
    let what = common::text(args, "what", URL)?;
    let (min_views, short) = match channels::shown(&c, args)? {
        Some(id) => {
            let channel = channels::get(&c, id)?;
            (channel["min_views"].as_i64().unwrap_or(0), templates::is_short(&c, channel["template"].as_str().unwrap_or_default())?)
        }
        None => (0, false),
    };
    drop(c);
    look_at(&what, min_views, short)
}

fn from(v: &Value) -> Out<Option<From>> {
    let title = common::text(v, "title", TITLE)?;
    let address = |key: &str| common::text(v, key, URL).map(|u| if common::http(&u) { u } else { String::new() });
    let (views, times) = (v["views"].as_i64().filter(|n| *n >= 0), v["times"].as_f64().filter(|n| *n >= 0.0));
    Ok((!title.is_empty()).then_some(From { title, channel: common::text(v, "channel", TITLE)?, url: address("url")?, thumb: address("thumb")?, views, times }))
}

pub fn model(app: &App, args: &Value) -> Rpc {
    let (count, kind) = (how_many(args)?, common::one_of(args, "kind", &["video", "channel"])?);
    let (name, transcript) = (common::text(args, "name", TITLE)?, common::text(args, "transcript", TRANSCRIPT)?);
    let mut all: Vec<From> = args["videos"].as_array().into_iter().flatten().take(MODELLED).map(from).collect::<Out<Vec<_>>>()?.into_iter().flatten().collect();
    let pasted = common::texts(args, "titles", AT_ONCE, TITLE)?;
    all.extend(pasted.into_iter().map(|title| From { title, channel: name.clone(), ..From::default() }));
    if all.is_empty() {
        return Err(user("error.no_videos"));
    }
    let c = app.db()?;
    let (channel, taste, choices) = (channels::for_ai(app, &c, args)?, taste(&c, channels::shown(&c, args)?)?, choices(app, &c)?);
    let videos: Vec<(String, String)> = all.iter().map(|v| (v.title.clone(), v.channel.clone())).collect();
    let made = ai::modelled(app, &channel, count, &videos, &transcript, &taste, &choices)?;
    keep(app, args, made, if kind == "video" { "video" } else { "channel" }, &all)
}

fn one(app: &App, args: &Value) -> Out<(ai::Channel, [String; 3])> {
    let c = app.db()?;
    let row = get(app, &c, common::id(args, "id")?)?;
    let text = |name: &str| row[name].as_str().unwrap_or_default().to_string();
    Ok((channels::for_ai(app, &c, &row)?, [text("title"), text("topic"), text("angle")]))
}

pub fn titles(app: &App, args: &Value) -> Rpc {
    let (channel, [title, topic, angle]) = one(app, args)?;
    let made = ai::titles(app, &channel, &title, &topic, &angle)?;
    Ok(json!({ "titles": made.into_iter().map(|(way, title)| json!({ "way": way, "title": title })).collect::<Vec<_>>() }))
}

pub fn retopic(app: &App, args: &Value) -> Rpc {
    let new = common::text(args, "topic", TOPIC)?;
    if new.is_empty() {
        return Err(user("error.nothing"));
    }
    let (channel, [title, topic, angle]) = one(app, args)?;
    let (title, topic, angle) = ai::retopic(app, &channel, &title, &topic, &angle, &new)?;
    Ok(json!({ "title": clip(&title, TITLE), "topic": clip(&topic, TOPIC), "angle": clip(&angle, ANGLE) }))
}
