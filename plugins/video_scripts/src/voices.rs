//! Voices: how the person talks in a channel. One of them is the default.
use crate::common::{self, NAME, from_json, merge, wrong};
use crate::{ai, channels};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{self, Connection, Row, params};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{App, db, now_ms};

pub const TRAITS: [&str; 20] = [
    "about", "age", "job", "temper", "expert", "rhythm", "energy", "stress", "opening", "bridges", "call", "figures", "humor", "level", "sentences", "avoid", "phrases", "dos",
    "donts", "example",
];
const LEVELS: [&str; 4] = ["", "simple", "talk", "refined"];
const TRAIT: usize = 1_000;
const LONG_TRAIT: usize = 2_000;
const WRITINGS: usize = 5;
const WRITING: usize = 50_000;
const SAY: usize = 2_000;
const STARTERS: [(&str, &[&str]); 3] = [("calm", STARTER), ("lively", STARTER), ("quiet", STARTER)];
const STARTER: &[&str] = &["about", "temper", "rhythm", "energy", "opening", "call", "dos", "donts"];

const ROW: &str = "SELECT id, channel, name, is_default, traits, writings, updated, rev, sample, (SELECT count(*) FROM scripts s WHERE s.voice = voices.id) FROM voices";

fn of(r: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({ "id": r.get::<_, i64>(0)?, "channel": r.get::<_, i64>(1)?, "name": r.get::<_, String>(2)?, "is_default": r.get::<_, bool>(3)?, "traits": from_json(r, 4)?,
        "writings": from_json(r, 5)?, "used": r.get::<_, i64>(9)?, "updated": r.get::<_, i64>(6)?, "rev": r.get::<_, i64>(7)?, "sample": r.get::<_, bool>(8)? }))
}

pub fn get(c: &Connection, id: i64) -> Rpc {
    db::one(c, &format!("{ROW} WHERE id = ?1"), [id], of)?.ok_or_else(|| user("error.gone"))
}

pub fn rows(c: &Connection, channel: i64) -> Out<Vec<Value>> {
    Ok(db::all(c, &format!("{ROW} WHERE channel = ?1 ORDER BY is_default DESC, id"), [channel], of)?)
}

pub fn default_of(c: &Connection, channel: i64) -> Out<Option<i64>> {
    Ok(db::one(c, "SELECT id FROM voices WHERE channel = ?1 AND is_default ORDER BY id LIMIT 1", [channel], |r| r.get(0))?)
}

pub fn list(app: &App, c: &Connection, args: &Value) -> Rpc {
    let starters: Vec<Value> = STARTERS
        .iter()
        .map(|(id, parts)| {
            let t = |part: &str| app.t(&format!("starter.{id}.{part}"), &[]);
            json!({ "id": id, "name": t("name"), "traits": parts.iter().map(|p| (p.to_string(), json!(t(p)))).collect::<Map<_, _>>() })
        })
        .collect();
    let rows = channels::shown(c, args)?.map_or(Ok(vec![]), |channel| rows(c, channel))?;
    Ok(json!({ "rows": rows, "starters": starters }))
}

fn a_trait(key: &str, v: &Value) -> Out<String> {
    let most = if ["about", "example"].contains(&key) { LONG_TRAIT } else { TRAIT };
    let value = common::text(&json!({ key: v }), key, most)?;
    if !TRAITS.contains(&key) {
        return Err(wrong(format!("a voice has no `{key}`. It has: {}", TRAITS.join(", "))));
    }
    if key == "level" && !LEVELS.contains(&value.as_str()) {
        return Err(wrong("`level` must be simple, talk, refined or empty"));
    }
    Ok(value)
}

/// Only those that say something.
fn traits(v: &Value) -> Out<Map<String, Value>> {
    let given = match v {
        Value::Null => return Ok(Map::new()),
        Value::Object(given) => given,
        _ => return Err(wrong("`traits` must hold texts by name")),
    };
    let all = given.iter().map(|(k, v)| Ok((k.clone(), a_trait(k, v)?))).collect::<Out<Vec<_>>>()?;
    Ok(all.into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k, json!(v))).collect())
}

fn name(v: &Value) -> Out<String> {
    let name = common::text(&json!({ "name": v }), "name", NAME)?;
    if name.is_empty() { Err(user("error.title")) } else { Ok(name) }
}

fn writings(args: &Value) -> Out<Vec<String>> {
    common::texts(args, "writings", WRITINGS, WRITING)
}

pub fn insert(c: &Connection, channel: i64, args: &Value) -> Out<i64> {
    let (name, traits, writings) = (name(&args["name"])?, Value::Object(traits(&args["traits"])?), json!(writings(args)?));
    let first = default_of(c, channel)?.is_none();
    c.execute(
        "INSERT INTO voices (channel, name, is_default, traits, writings, created, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![channel, name, first, traits.to_string(), writings.to_string(), now_ms()],
    )?;
    let id = c.last_insert_rowid();
    db::bump(c)?;
    Ok(id)
}

/// Fields are `name`, `writings` and `traits.<key>`.
pub fn save(c: &Connection, args: &Value) -> Rpc {
    let id = common::id(args, "id")?;
    let row = get(c, id)?;
    let mut flat = json!({ "rev": row["rev"], "name": row["name"], "writings": row["writings"] });
    for key in TRAITS {
        flat[format!("traits.{key}")] = json!(row["traits"][key].as_str().unwrap_or_default());
    }
    let clean = |field: &str, v: &Value| match field.strip_prefix("traits.") {
        Some(key) => Ok(json!(a_trait(key, v)?)),
        None if field == "name" => Ok(json!(name(v)?)),
        None if field == "writings" => Ok(json!(writings(&json!({ "writings": v }))?)),
        None => Err(wrong(format!("a voice has no `{field}`. It has name, writings and traits.<name>"))),
    };
    let (fields, clashes) = merge(&flat, args, clean)?;
    if !fields.is_empty() {
        let (parts, mut whole): (Vec<_>, Vec<_>) = fields.into_iter().partition(|(name, _)| name.starts_with("traits."));
        let mut kept = row["traits"].as_object().cloned().unwrap_or_default();
        for (name, value) in parts {
            let key = &name["traits.".len()..];
            if value == "" { kept.remove(key) } else { kept.insert(key.into(), value) };
        }
        whole.push(("traits".into(), Value::Object(kept)));
        common::update(c, "voices", id, &whole)?;
    }
    Ok(json!({ "row": get(c, id)?, "clashes": clashes }))
}

pub fn make_default(c: &Connection, id: i64) -> Out<()> {
    let channel = common::id(&get(c, id)?, "channel")?;
    c.execute("UPDATE voices SET is_default = (id = ?2), rev = rev + 1 WHERE channel = ?1 AND is_default <> (id = ?2)", (channel, id))?;
    Ok(db::bump(c)?)
}

/// Scripts that used it go on with the default one of the channel.
pub fn delete(c: &Connection, id: i64) -> Out<()> {
    let row = get(c, id)?;
    let channel = common::id(&row, "channel")?;
    if row["is_default"] == true {
        c.execute("UPDATE voices SET is_default = 1 WHERE id = (SELECT min(id) FROM voices WHERE channel = ?1 AND id <> ?2)", (channel, id))?;
        c.execute("UPDATE voices SET is_default = 0 WHERE id = ?1", [id])?;
    }
    c.execute("UPDATE scripts SET voice = ?2, rev = rev + 1 WHERE voice = ?1", (id, default_of(c, channel)?))?;
    c.execute("DELETE FROM voices WHERE id = ?1", [id])?;
    Ok(db::bump(c)?)
}

fn pairs(traits: &Map<String, Value>) -> Vec<(String, String)> {
    TRAITS.iter().filter_map(|k| Some((k.to_string(), traits.get(*k)?.as_str()?.to_string()))).collect()
}

/// Traits by name, and writing samples.
type Told = (Vec<(String, String)>, Vec<String>);

pub fn for_ai(c: &Connection, id: i64) -> Out<Told> {
    let row = get(c, id)?;
    let writings = row["writings"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
    Ok((row["traits"].as_object().map(pairs).unwrap_or_default(), writings))
}

pub fn draft(app: &App, args: &Value) -> Rpc {
    let (say, writings, now) = (common::text(args, "say", SAY)?, writings(args)?, traits(&args["traits"])?);
    if say.is_empty() && writings.is_empty() {
        return Err(user("error.nothing"));
    }
    let channel = channels::for_ai(app, &app.db()?, args)?;
    let made = ai::voice(app, &channel, &say, &writings, &pairs(&now))?;
    let all: Map<String, Value> = made.into_iter().filter(|(k, v)| TRAITS.contains(&k.as_str()) && !v.trim().is_empty()).map(|(k, v)| (k, json!(v))).collect();
    Ok(json!({ "traits": all }))
}

pub fn preview(app: &App, args: &Value) -> Rpc {
    let mut channel = channels::for_ai(app, &app.db()?, args)?;
    channel.voice = pairs(&traits(&args["traits"])?);
    channel.writings = writings(args)?;
    Ok(json!({ "text": ai::sample_of(app, &channel)? }))
}
