//! What comes in is checked here, and what every kind of row is saved and measured with.
use crate::count;
use plugin_kit::rpc::{BAD_PARAMS, Fault, Out, user};
use plugin_kit::rusqlite::types::Value as Sql;
use plugin_kit::rusqlite::{self, Connection, Row};
use plugin_kit::serde_json::{self, Map, Value, json};
use plugin_kit::{App, db, now_ms};
use std::collections::HashSet;

pub const TITLE: usize = 255;
pub const NAME: usize = 100;
pub const TOPIC: usize = 5_000;
pub const ANGLE: usize = 1_000;
pub const NOTES: usize = 2_000;
pub const EXTRA: usize = 8_000;
pub const TEXT: usize = 200_000;
pub const URL: usize = 2_000;
/// Seconds a script can be meant for.
pub const LENGTH: std::ops::RangeInclusive<i64> = 15..=7_200;
/// The longest a script of a template for short videos is, and what it gets when it was longer.
pub const SHORT_MOST: i64 = 60;
pub const SHORT_USUAL: i64 = 45;
pub const LANGUAGES: [&str; 12] = ["ko", "en", "ja", "zh-Hans", "es", "fr", "pt-BR", "de", "it", "id", "vi", "hi"];

pub fn letters(text: &str) -> usize {
    text.chars().count()
}

pub fn clip(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

pub fn wrong(what: impl Into<String>) -> Fault {
    Fault(BAD_PARAMS, what.into())
}

/// A text argument as it was written.
pub fn raw(args: &Value, key: &str, most: usize) -> Out<String> {
    let text = match &args[key] {
        Value::Null => "",
        Value::String(text) => text,
        _ => return Err(wrong(format!("`{key}` must be a text"))),
    };
    if letters(text) > most { Err(user("error.too_long")) } else { Ok(text.to_string()) }
}

/// A text argument without the space around it.
pub fn text(args: &Value, key: &str, most: usize) -> Out<String> {
    let text = raw(args, key, usize::MAX)?.trim().to_string();
    if letters(&text) > most { Err(user("error.too_long")) } else { Ok(text) }
}

pub fn id(args: &Value, key: &str) -> Out<i64> {
    args[key].as_i64().ok_or_else(|| wrong(format!("`{key}` must be an id")))
}

pub fn ids(args: &Value, key: &str, most: usize) -> Out<Vec<i64>> {
    let all = args[key].as_array().filter(|a| a.len() <= most).ok_or_else(|| wrong(format!("`{key}` must hold 1 to {most} ids")))?;
    let mut out: Vec<i64> = all.iter().map(|v| v.as_i64().ok_or_else(|| wrong(format!("`{key}` must hold ids")))).collect::<Out<_>>()?;
    let mut seen = HashSet::new();
    out.retain(|n| seen.insert(*n));
    if out.is_empty() { Err(wrong(format!("`{key}` is empty"))) } else { Ok(out) }
}

pub fn texts(args: &Value, key: &str, most: usize, each: usize) -> Out<Vec<String>> {
    let all = match &args[key] {
        Value::Null => return Ok(vec![]),
        Value::Array(all) if all.len() <= most => all,
        Value::Array(_) => return Err(user("error.too_long")),
        _ => return Err(wrong(format!("`{key}` must be a list of texts"))),
    };
    let one = |v: &Value| text(&json!({ "text": v }), "text", each);
    Ok(all.iter().map(one).collect::<Out<Vec<_>>>()?.into_iter().filter(|t| !t.is_empty()).collect())
}

pub fn one_of<'a>(args: &Value, key: &str, all: &[&'a str]) -> Out<&'a str> {
    let given = args[key].as_str().unwrap_or_default();
    all.iter().find(|a| **a == given).copied().ok_or_else(|| wrong(format!("`{key}` must be one of: {}", all.join(", "))))
}

pub fn side(args: &Value) -> Out<&'static str> {
    one_of(args, "side", &["outline", "script"])
}

/// `limit` and `offset` of a list.
pub fn part(args: &Value, usual: i64, most: i64) -> (i64, i64) {
    (args["limit"].as_i64().unwrap_or(usual).clamp(1, most), args["offset"].as_i64().unwrap_or(0).max(0))
}

/// The words to look for, for `has_words`.
pub fn words(args: &Value) -> Out<Vec<String>> {
    Ok(text(args, "q", 200)?.split_whitespace().take(10).map(|w| w.to_ascii_lowercase()).collect())
}

/// A condition that all `words` are in `of`, and its parameters.
pub fn has_words(of: &str, words: &[String], params: &mut Vec<Sql>) -> String {
    words
        .iter()
        .map(|w| {
            params.push(Sql::Text(w.clone()));
            format!(" AND instr(lower({of}), ?{}) > 0", params.len())
        })
        .collect()
}

pub fn length(v: &Value) -> Out<i64> {
    v.as_i64().filter(|n| LENGTH.contains(n)).ok_or_else(|| user("error.length"))
}

pub fn language(v: &Value) -> Out<String> {
    v.as_str().filter(|l| LANGUAGES.contains(l)).map(String::from).ok_or_else(|| wrong(format!("`language` must be one of: {}", LANGUAGES.join(", "))))
}

pub fn http(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// A column that holds JSON.
pub fn from_json(r: &Row<'_>, at: usize) -> rusqlite::Result<Value> {
    let text: String = r.get(at)?;
    serde_json::from_str(&text).map_err(|e| rusqlite::Error::FromSqlConversionFailure(at, rusqlite::types::Type::Text, Box::new(e)))
}

fn sql(v: &Value) -> Sql {
    match v {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer((*b).into()),
        Value::Number(n) => n.as_i64().map_or_else(|| Sql::Real(n.as_f64().unwrap_or(0.0)), Sql::Integer),
        Value::String(s) => Sql::Text(s.clone()),
        other => Sql::Text(other.to_string()),
    }
}

/// Fields to save, by column.
pub type Fields = Vec<(String, Value)>;

/// What of `{ rev, was, set }` can be saved over `now`. A field somebody else changed since stays, and comes back as a clash.
pub fn merge(now: &Value, args: &Value, clean: impl Fn(&str, &Value) -> Out<Value>) -> Out<(Fields, Map<String, Value>)> {
    let set = args["set"].as_object().ok_or_else(|| wrong("`set` must hold the fields to change"))?;
    let same_rev = args["rev"].as_i64() == now["rev"].as_i64();
    let same = |a: &Value, b: &Value| a == b || (a.is_null() && b == "") || (b.is_null() && a == "");
    let (mut save, mut clashes) = (vec![], Map::new());
    for (name, value) in set {
        let value = clean(name, value)?;
        let kept = &now[name.as_str()];
        if same(kept, &value) {
            continue;
        }
        if same_rev || same(kept, &args["was"][name.as_str()]) {
            save.push((name.clone(), value));
        } else {
            clashes.insert(name.clone(), kept.clone());
        }
    }
    Ok((save, clashes))
}

/// `fields` went through `clean` of its kind, which refuses every name that is not a column.
pub fn update(c: &Connection, table: &str, id: i64, fields: &[(String, Value)]) -> Out<()> {
    for (name, value) in fields {
        c.execute(&format!("UPDATE {table} SET {name} = ?2 WHERE id = ?1"), (id, sql(value)))?;
    }
    touch(c, table, id)
}

pub fn touch(c: &Connection, table: &str, id: i64) -> Out<()> {
    c.execute(&format!("UPDATE {table} SET updated = ?2, rev = rev + 1 WHERE id = ?1"), (id, now_ms()))?;
    Ok(db::bump(c)?)
}

/// '3 minutes 10 seconds' in the person's language.
pub fn time(app: &App, seconds: i64) -> String {
    let (h, m, s) = count::hms(seconds);
    let key = match (h, m, s) {
        (0, 0, 0) => "time.zero",
        (0, 0, _) => "time.s",
        (0, _, 0) => "time.m",
        (0, _, _) => "time.ms",
        (_, 0, _) => "time.h",
        _ => "time.hm",
    };
    app.t(key, &[("h", h.to_string()), ("m", m.to_string()), ("s", s.to_string())])
}

fn measured(app: &App, count: i64, seconds: i64, time: String, lang: &str) -> Value {
    let about = if seconds <= 0 { time.clone() } else { app.t("time.about", &[("time", time.clone())]) };
    json!({ "count": count, "unit": count::unit(lang), "seconds": seconds, "time": time, "about": about })
}

pub fn measure(app: &App, count: i64, lang: &str) -> Value {
    let seconds = count::seconds(count, lang);
    measured(app, count, seconds, time(app, count::rounded(seconds)), lang)
}

pub fn target(app: &App, seconds: i64, lang: &str) -> Value {
    measured(app, count::target(seconds, lang), seconds, time(app, seconds), lang)
}
