//! Channels: what the person makes videos about, for whom, and what a new script begins with.
use crate::common::{self, NAME, URL, merge, wrong};
use crate::jobs::Desk;
use crate::{ai, templates, tube, voices};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{self, Connection, Row, params};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db, now_ms};

pub const WHO: [&str; 5] = ["basics", "mind", "online", "life", "questions"];
const ABOUT: usize = 2_000;
const RULES: usize = 1_000;
const WHO_MOST: usize = 1_000;
const TITLES: usize = 100;
/// The setting that keeps which channel is open.
const PICKED: &str = "channel";

const ROW: &str = "SELECT id, name, about, face, url, title_rules, min_views, template, language, length, who_basics, who_mind, who_online, who_life, who_questions, rev, sample,
    (SELECT count(*) FROM ideas i WHERE i.channel = channels.id AND i.status <> 'archived'), (SELECT count(*) FROM scripts s WHERE s.channel = channels.id),
    (SELECT count(*) FROM ideas i WHERE i.channel = channels.id AND i.status = 'new'), (SELECT count(*) FROM ideas i WHERE i.channel = channels.id AND i.status = 'considering')
    FROM channels";

fn of(r: &Row<'_>) -> rusqlite::Result<Value> {
    let (text, n) = (|at: usize| r.get::<_, String>(at), |at: usize| r.get::<_, i64>(at));
    Ok(json!({ "id": n(0)?, "name": text(1)?, "about": text(2)?, "face": r.get::<_, bool>(3)?, "url": text(4)?, "title_rules": text(5)?, "min_views": n(6)?, "template": text(7)?,
        "language": text(8)?, "length": n(9)?, "who_basics": text(10)?, "who_mind": text(11)?, "who_online": text(12)?, "who_life": text(13)?, "who_questions": text(14)?,
        "rev": n(15)?, "sample": r.get::<_, bool>(16)?, "ideas": n(17)?, "scripts": n(18)?, "new": n(19)?, "considering": n(20)? }))
}

pub fn get(c: &Connection, id: i64) -> Rpc {
    db::one(c, &format!("{ROW} WHERE id = ?1"), [id], of)?.ok_or_else(|| user("error.gone"))
}

pub fn names(c: &Connection) -> Out<Vec<(i64, String)>> {
    Ok(db::all(c, "SELECT id, name FROM channels ORDER BY id", [], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

pub fn picked(c: &Connection) -> Out<Option<i64>> {
    let kept = db::setting(c, PICKED)?.as_i64();
    Ok(db::one(c, "SELECT id FROM channels ORDER BY (id IS ?1) DESC, id LIMIT 1", [kept], |r| r.get(0))?)
}

pub fn pick(c: &Connection, id: i64) -> Out<()> {
    if db::count(c, "SELECT count(*) FROM channels WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    db::put_setting(c, PICKED, &json!(id))?;
    Ok(db::bump(c)?)
}

/// The channel a list is about: the one named, else the open one. None while there is no channel at all.
pub fn shown(c: &Connection, args: &Value) -> Out<Option<i64>> {
    match &args["channel"] {
        Value::Null => picked(c),
        _ => {
            let id = common::id(args, "channel")?;
            let there = db::count(c, "SELECT count(*) FROM channels WHERE id = ?1", [id])? > 0;
            if there { Ok(Some(id)) } else { Err(user("error.gone")) }
        }
    }
}

/// The channel something is added to. The first thing a person adds makes the first channel.
pub fn home(app: &App, c: &Connection, args: &Value) -> Out<i64> {
    match shown(c, args)? {
        Some(id) => Ok(id),
        None => add(app, c, &json!({ "name": app.t("channel.first", &[]) })),
    }
}

fn clean(c: &Connection, name: &str, v: &Value) -> Out<Value> {
    let text = |most: usize| Ok(json!(common::text(&json!({ name: v }), name, most)?));
    match name {
        "name" => text(NAME).and_then(|t| if t == "" { Err(user("error.title")) } else { Ok(t) }),
        "about" => text(ABOUT),
        "url" => text(URL),
        "title_rules" => text(RULES),
        "face" => v.as_bool().map(|b| json!(b)).ok_or_else(|| wrong("`face` must be true or false")),
        "min_views" => v.as_i64().filter(|n| (0..=1_000_000_000_000).contains(n)).map(|n| json!(n)).ok_or_else(|| wrong("`min_views` must be a whole number from 0")),
        "template" => Ok(json!(templates::known(c, v)?)),
        "language" => Ok(json!(common::language(v)?)),
        "length" => Ok(json!(common::length(v)?)),
        _ if name.strip_prefix("who_").is_some_and(|k| WHO.contains(&k)) => text(WHO_MOST),
        _ => Err(wrong(format!("a channel has no `{name}`"))),
    }
}

pub fn add(app: &App, c: &Connection, args: &Value) -> Out<i64> {
    let field = |name: &str| clean(c, name, &args[name]);
    let face = args["face"].as_bool().unwrap_or(true);
    let (name, about, url) = (field("name")?, field("about")?, field("url")?);
    c.execute(
        "INSERT INTO channels (name, about, face, url, language, created, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![name.as_str(), about.as_str(), face, url.as_str(), app.env().lang, now_ms()],
    )?;
    let id = c.last_insert_rowid();
    pick(c, id)?;
    Ok(id)
}

pub fn save(c: &Connection, args: &Value) -> Rpc {
    let id = common::id(args, "id")?;
    let (fields, clashes) = merge(&get(c, id)?, args, |name, v| clean(c, name, v))?;
    if !fields.is_empty() {
        common::update(c, "channels", id, &fields)?;
    }
    Ok(json!({ "row": get(c, id)?, "clashes": clashes }))
}

pub fn counts(c: &Connection, id: i64) -> Rpc {
    let count = |table: &str| db::count(c, &format!("SELECT count(*) FROM {table} WHERE channel = ?1"), [id]);
    get(c, id)?;
    Ok(json!({ "ideas": count("ideas")?, "scripts": count("scripts")?, "voices": count("voices")?, "sources": count("sources")? }))
}

pub fn delete(desk: &Desk, c: &Connection, id: i64) -> Out<()> {
    get(c, id)?;
    for script in db::all(c, "SELECT j.script FROM jobs j JOIN scripts s ON s.id = j.script WHERE s.channel = ?1", [id], |r| r.get(0))? {
        desk.forget(script);
    }
    c.execute("DELETE FROM channels WHERE id = ?1", [id])?;
    Ok(db::bump(c)?)
}

/// What a model is told about a channel, with its default voice.
pub fn for_ai(app: &App, c: &Connection, args: &Value) -> Out<ai::Channel> {
    let Some(id) = shown(c, args)? else {
        return Ok(ai::Channel { about: String::new(), face: true, title_rules: String::new(), audience: vec![], voice: vec![], writings: vec![], language: app.env().lang });
    };
    told(c, id, voices::default_of(c, id)?)
}

pub fn told(c: &Connection, id: i64, voice: Option<i64>) -> Out<ai::Channel> {
    let row = get(c, id)?;
    let text = |name: &str| row[name].as_str().unwrap_or_default().to_string();
    let audience = WHO.iter().map(|k| (k.to_string(), text(&format!("who_{k}")))).filter(|(_, v)| !v.is_empty()).collect();
    let (voice, writings) = voice.map_or(Ok((vec![], vec![])), |v| voices::for_ai(c, v))?;
    Ok(ai::Channel { about: text("about"), face: row["face"] == true, title_rules: text("title_rules"), audience, voice, writings, language: text("language") })
}

/// What is written already stays: only the empty parts are filled.
pub fn draft_audience(app: &App, args: &Value) -> Rpc {
    let channel = for_ai(app, &app.db()?, args)?;
    let made = ai::audience(app, &channel, &channel.audience)?;
    let find = |all: &[(String, String)], key: &str| all.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
    let one = |key: &&str| (key.to_string(), json!(find(&channel.audience, key).or_else(|| find(&made, key)).map(|t| common::clip(&t, WHO_MOST)).unwrap_or_default()));
    Ok(Value::Object(WHO.iter().map(one).collect()))
}

pub fn draft_title_rules(app: &App, args: &Value) -> Rpc {
    let (url, mut titles) = (common::text(args, "url", URL)?, common::texts(args, "titles", TITLES, common::TITLE)?);
    let channel = for_ai(app, &app.db()?, args)?;
    if titles.is_empty() && !url.is_empty() {
        titles = match tube::what(&url) {
            tube::What::Channel(what) => tube::channel(&what)?.1.into_iter().map(|v| v.title).collect(),
            _ => return Err(user("error.address")),
        };
    }
    if titles.is_empty() {
        return Err(user("error.no_videos"));
    }
    Ok(json!({ "text": common::clip(&ai::title_rules(app, &channel, &titles)?, RULES) }))
}
