//! Scripts: their settings, the list, and what a model is told about one.
use crate::common::{self, ANGLE, EXTRA, SHORT_MOST, SHORT_USUAL, TITLE, TOPIC, from_json, has_words, merge, wrong};
use crate::ideas::{self, New};
use crate::jobs::{self, Desk};
use crate::{ai, channels, count, sources, talk, templates, texts, voices};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::types::Value as Sql;
use plugin_kit::rusqlite::{self, Connection, Row, params, params_from_iter};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db, now_ms};

const SHOWN: i64 = 50;

#[derive(Debug, Clone)]
pub struct Script {
    pub id: i64,
    pub channel: i64,
    pub idea: Option<i64>,
    pub title: String,
    pub topic: String,
    pub angle: String,
    pub template: String,
    pub language: String,
    pub length: i64,
    pub voice: Option<i64>,
    pub extra: String,
    pub questions: Vec<String>,
    pub asked: bool,
    pub answers: String,
    pub side: String,
    pub planned: Value,
    pub checked: Vec<Value>,
    pub updated: i64,
    pub rev: i64,
    pub sample: bool,
}

const ROW: &str = "SELECT id, channel, idea, title, topic, angle, template, language, length, voice, extra, questions, asked, answers, side, planned, checked, updated, rev, sample FROM scripts";

fn of(r: &Row<'_>) -> rusqlite::Result<Script> {
    let list = |at: usize| Ok::<_, rusqlite::Error>(from_json(r, at)?.as_array().cloned().unwrap_or_default());
    Ok(Script {
        id: r.get(0)?,
        channel: r.get(1)?,
        idea: r.get(2)?,
        title: r.get(3)?,
        topic: r.get(4)?,
        angle: r.get(5)?,
        template: r.get(6)?,
        language: r.get(7)?,
        length: r.get(8)?,
        voice: r.get(9)?,
        extra: r.get(10)?,
        questions: list(11)?.iter().filter_map(Value::as_str).map(String::from).collect(),
        asked: r.get(12)?,
        answers: r.get(13)?,
        side: r.get(14)?,
        planned: from_json(r, 15)?,
        checked: list(16)?,
        updated: r.get(17)?,
        rev: r.get(18)?,
        sample: r.get(19)?,
    })
}

pub fn load(c: &Connection, id: i64) -> Out<Script> {
    db::one(c, &format!("{ROW} WHERE id = ?1"), [id], of)?.ok_or_else(|| user("error.gone"))
}

/// The notes of the idea it came from.
pub fn notes(c: &Connection, s: &Script) -> Out<String> {
    Ok(db::one(c, "SELECT notes FROM ideas WHERE id = ?1", [s.idea], |r| r.get(0))?.unwrap_or_default())
}

fn listed(app: &App, c: &Connection, s: &Script) -> Rpc {
    let (outline, text) = (texts::top(c, s.id, "outline")?.text, texts::top(c, s.id, "script")?.text);
    let stage = [("script", &text), ("outline", &outline)].iter().find(|(_, t)| !t.trim().is_empty()).map_or("plan", |s| s.0);
    let versions = db::count(c, "SELECT count(*) FROM versions WHERE script = ?1", [s.id])?;
    Ok(json!({ "id": s.id, "title": s.title, "channel": s.channel, "idea": s.idea, "stage": stage, "job": jobs::brief(c, s.id)?,
        "measure": common::measure(app, count::count(&text, &s.language), &s.language), "target": common::target(app, s.length, &s.language), "versions": versions,
        "updated": s.updated, "rev": s.rev, "sample": s.sample }))
}

pub fn row(app: &App, c: &Connection, id: i64) -> Rpc {
    listed(app, c, &load(c, id)?)
}

pub fn list(app: &App, c: &Connection, args: &Value) -> Rpc {
    let Some(channel) = channels::shown(c, args)? else {
        return Ok(json!({ "rows": [], "more": false, "total": 0 }));
    };
    let mut params = vec![Sql::Integer(channel)];
    let cond = format!("channel = ?1{}", has_words("title || ' ' || topic", &common::words(args)?, &mut params));
    let total = db::count(c, &format!("SELECT count(*) FROM scripts WHERE {cond}"), params_from_iter(&params))?;
    let (limit, offset) = common::part(args, SHOWN, 100);
    let found = db::all(c, &format!("{ROW} WHERE {cond} ORDER BY updated DESC, id DESC LIMIT {limit} OFFSET {offset}"), params_from_iter(&params), of)?;
    let rows = found.iter().map(|s| listed(app, c, s)).collect::<Out<Vec<_>>>()?;
    Ok(json!({ "more": offset + (rows.len() as i64) < total, "rows": rows, "total": total }))
}

/// Title and time of the ones changed last.
pub fn recent(c: &Connection, channel: i64, most: i64) -> Out<Vec<Value>> {
    let sql = "SELECT id, title, updated FROM scripts WHERE channel = ?1 ORDER BY updated DESC, id DESC LIMIT ?2";
    Ok(db::all(c, sql, (channel, most), |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "title": r.get::<_, String>(1)?, "updated": r.get::<_, i64>(2)? })))?)
}

fn now(s: &Script) -> Value {
    json!({ "template": s.template, "language": s.language, "length": s.length })
}

/// Remembers what the outline was made for.
pub fn planned(c: &Connection, s: &Script) -> Out<()> {
    c.execute("UPDATE scripts SET planned = ?2 WHERE id = ?1", (s.id, now(s).to_string()))?;
    Ok(())
}

/// Everything the screen of a script shows, besides whether its hooks are being made.
pub fn get(app: &App, c: &Connection, id: i64) -> Rpc {
    let s = load(c, id)?;
    let mut out = listed(app, c, &s)?;
    let (outline, text) = (texts::top(c, id, "outline")?, texts::top(c, id, "script")?);
    let stale = !outline.text.trim().is_empty() && !s.planned.is_null() && s.planned != now(&s);
    let more = json!({ "topic": s.topic, "angle": s.angle, "template": templates::or_free(app, c, &s.template)?.id, "language": s.language, "length": s.length, "voice": s.voice,
        "extra": s.extra, "questions": s.questions, "asked": s.asked, "answers": s.answers, "side": s.side, "planned": s.planned, "not_in_outline": stale,
        "outline": texts::shown(app, &s, "outline", &outline, outline.n), "text": texts::shown(app, &s, "script", &text, text.n), "numbers": texts::numbers(c, &s, &text.text)?,
        "sources": sources::attached(c, id)?.len(), "hooks": talk::hooks(c, id)?, "hooks_making": false, "messages": talk::messages(c, id)? });
    if let (Some(out), Value::Object(more)) = (out.as_object_mut(), more) {
        out.extend(more);
    }
    out["job"] = jobs::shown(app, c, id)?;
    Ok(out)
}

/// A template for short videos takes a minute at most.
fn fitting(c: &Connection, template: &str, length: i64) -> Out<i64> {
    Ok(if length > SHORT_MOST && templates::is_short(c, template)? { SHORT_USUAL } else { length })
}

pub fn add(app: &App, c: &Connection, args: &Value, source: &'static str) -> Out<i64> {
    let from = if args["idea"].is_null() { None } else { Some(ideas::get(app, c, common::id(args, "idea")?)?) };
    if let Some(id) = from.as_ref().and_then(|i| i["script"]["id"].as_i64()) {
        return Ok(id);
    }
    let given = common::text(args, "title", TITLE)?;
    let (idea, about) = match from {
        Some(row) => (common::id(&row, "id")?, row),
        None if given.is_empty() => return Err(user("error.title")),
        None => {
            let channel = channels::home(app, c, args)?;
            let id = ideas::insert(c, channel, &[New { title: given.clone(), source, scripted: true, ..New::default() }])?[0];
            (id, ideas::get(app, c, id)?)
        }
    };
    let channel = channels::get(c, common::id(&about, "channel")?)?;
    let pick = |name: &str| [&args[name], &about[name], &channel[name]].into_iter().find(|v| !v.is_null() && **v != "").cloned().unwrap_or_default();
    let (template, language) = (templates::known(c, &pick("template"))?, common::language(&pick("language"))?);
    let length = fitting(c, &template, common::length(&pick("length"))?)?;
    let text = |name: &str| about[name].as_str().unwrap_or_default().to_string();
    let title = if given.is_empty() { text("title") } else { given };
    let voice = voices::default_of(c, common::id(&channel, "id")?)?;
    c.execute(
        "INSERT INTO scripts (channel, idea, title, topic, angle, template, language, length, voice, created, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
        params![channel["id"].as_i64(), idea, title, text("topic"), text("angle"), template, language, length, voice, now_ms()],
    )?;
    let id = c.last_insert_rowid();
    c.execute("UPDATE ideas SET status = 'scripted' WHERE id = ?1", [idea])?;
    common::touch(c, "ideas", idea)?;
    Ok(id)
}

fn clean(c: &Connection, s: &Script, name: &str, v: &Value) -> Out<Value> {
    let one = json!({ name: v });
    match name {
        "title" => common::text(&one, name, TITLE).and_then(|t| if t.is_empty() { Err(user("error.title")) } else { Ok(json!(t)) }),
        "topic" => Ok(json!(common::text(&one, name, TOPIC)?)),
        "angle" => Ok(json!(common::text(&one, name, ANGLE)?)),
        "extra" | "answers" => Ok(json!(common::raw(&one, name, EXTRA)?)),
        "template" => Ok(json!(templates::known(c, v)?)),
        "language" => Ok(json!(common::language(v)?)),
        "length" => Ok(json!(common::length(v)?)),
        "side" => Ok(json!(common::one_of(&one, name, &["plan", "script"])?)),
        "voice" if v.is_null() => Ok(Value::Null),
        "voice" => {
            let id = common::id(&one, name)?;
            if voices::get(c, id)?["channel"] == s.channel { Ok(json!(id)) } else { Err(user("error.gone")) }
        }
        _ => Err(wrong(format!("a script has no `{name}` to change"))),
    }
}

/// A script changed to a template of the other kind gets a length that suits it.
fn moved_length(c: &Connection, s: &Script, fields: &[(String, Value)]) -> Out<Option<i64>> {
    let of = |name: &str| fields.iter().find(|f| f.0 == name).map(|f| &f.1);
    let (changed, length) = (of("template").and_then(Value::as_str), of("length").and_then(Value::as_i64));
    if changed.is_none() && length.is_none() {
        return Ok(None);
    }
    let template = changed.unwrap_or(&s.template);
    let next = if templates::is_short(c, template)? {
        fitting(c, template, length.unwrap_or(s.length))?
    } else if templates::is_short(c, &s.template)? && length.is_none() {
        channels::get(c, s.channel)?["length"].as_i64().unwrap_or(s.length)
    } else {
        return Ok(None);
    };
    Ok((next != length.unwrap_or(s.length)).then_some(next))
}

pub fn save(app: &App, c: &Connection, args: &Value) -> Rpc {
    let id = common::id(args, "id")?;
    let s = load(c, id)?;
    let (mut fields, clashes) = merge(&get(app, c, id)?, args, |name, v| clean(c, &s, name, v))?;
    let moved = moved_length(c, &s, &fields)?;
    if let Some(length) = moved {
        fields.retain(|f| f.0 != "length");
        fields.push(("length".into(), json!(length)));
    }
    // Which side was looked at is no change of the script.
    if let Some(at) = fields.iter().position(|f| f.0 == "side") {
        look(c, id, fields.remove(at).1.as_str().unwrap_or_default())?;
    }
    if !fields.is_empty() {
        common::update(c, "scripts", id, &fields)?;
    }
    let length_moved = moved.map(|n| json!({ "seconds": n, "time": common::time(app, n) }));
    Ok(json!({ "row": get(app, c, id)?, "clashes": clashes, "length_moved": length_moved }))
}

fn look(c: &Connection, id: i64, side: &str) -> Out<()> {
    if c.execute("UPDATE scripts SET side = ?2 WHERE id = ?1", (id, side))? == 0 { Err(user("error.gone")) } else { Ok(()) }
}

/// Its idea is thought about again.
pub fn delete(desk: &Desk, c: &Connection, id: i64) -> Out<()> {
    let s = load(c, id)?;
    desk.forget(id);
    c.execute("DELETE FROM scripts WHERE id = ?1", [id])?;
    if let Some(idea) = s.idea {
        c.execute("UPDATE ideas SET status = 'considering' WHERE id = ?1", [idea])?;
        common::touch(c, "ideas", idea)?;
    }
    Ok(db::bump(c)?)
}

pub fn number_ok(c: &Connection, args: &Value) -> Rpc {
    let mut s = load(c, common::id(args, "script")?)?;
    let key = json!([common::raw(args, "number", 100)?, common::raw(args, "sentence", common::TEXT)?]);
    let text = texts::top(c, s.id, "script")?.text;
    if !s.checked.contains(&key) {
        s.checked.push(key);
        // Sentences that are not in the text any more need no memory.
        s.checked.retain(|k| k[1].as_str().is_some_and(|sentence| count::spoken(&text).contains(sentence)));
        c.execute("UPDATE scripts SET checked = ?2 WHERE id = ?1", (s.id, json!(s.checked).to_string()))?;
        db::bump(c)?;
    }
    Ok(json!({ "numbers": texts::numbers(c, &s, &text)? }))
}

/// What a model is told about a script.
pub fn told(app: &App, c: &Connection, s: &Script) -> Out<ai::Brief> {
    let mut channel = channels::told(c, s.channel, s.voice)?;
    channel.language = s.language.clone();
    let t = templates::or_free(app, c, &s.template)?;
    Ok(ai::Brief {
        channel,
        title: s.title.clone(),
        topic: s.topic.clone(),
        angle: s.angle.clone(),
        template_name: t.name,
        template_body: t.body,
        short: t.short,
        language: s.language.clone(),
        seconds: s.length,
        extra: s.extra.clone(),
        questions: s.questions.clone(),
        answers: s.answers.clone(),
        sources: sources::told(c, s.id)?,
    })
}
