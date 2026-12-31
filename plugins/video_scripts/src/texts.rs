//! The outline and the script are kept as versions: the one with the largest number is the text there is now.
use crate::common::{self, TEXT, from_json, letters};
use crate::count::{self, Section};
use crate::scripts::{self, Script};
use crate::sources;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{self, Connection, Row, params};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db, now_ms};

/// What a person types goes into one version for this long.
pub const TYPED_FOR: i64 = 30 * 60_000;
pub const MOST: i64 = 50;
pub const SIDES: [&str; 2] = ["outline", "script"];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Version {
    pub n: i64,
    pub text: String,
    pub why: String,
    pub shares: Vec<i64>,
    pub started: i64,
    pub updated: i64,
    pub rev: i64,
}

const ROW: &str = "SELECT n, text, why, shares, started, updated, rev FROM versions WHERE script = ?1 AND side = ?2";

fn of(r: &Row<'_>) -> rusqlite::Result<Version> {
    let shares = from_json(r, 3)?.as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    Ok(Version { n: r.get(0)?, text: r.get(1)?, why: r.get(2)?, shares, started: r.get(4)?, updated: r.get(5)?, rev: r.get(6)? })
}

/// The text there is now. Without one, a version 0 that is empty.
pub fn top(c: &Connection, script: i64, side: &str) -> Out<Version> {
    Ok(db::one(c, &format!("{ROW} ORDER BY n DESC LIMIT 1"), (script, side), of)?.unwrap_or_default())
}

pub fn at(c: &Connection, script: i64, side: &str, n: i64) -> Out<Version> {
    db::one(c, &format!("{ROW} AND n = ?3"), (script, side, n), of)?.ok_or_else(|| user("error.gone"))
}

/// While a script is being written, nobody else changes its texts.
pub fn unlocked(c: &Connection, script: i64) -> Out<()> {
    let busy = db::count(c, "SELECT count(*) FROM jobs WHERE script = ?1 AND state IN ('waiting', 'running')", [script])? > 0;
    if busy { Err(user("error.writing")) } else { Ok(()) }
}

/// The shares of an outline's sections, as many as it has.
pub fn shares(v: &Version) -> Vec<(String, i64)> {
    let sections = count::sections(&v.text);
    let whole = v.shares.len() == sections.len();
    sections.into_iter().enumerate().map(|(n, s)| (s.title, if whole { v.shares[n] } else { 1 })).collect()
}

fn carried(old: &Version, text: &str) -> Vec<i64> {
    let titles: Vec<String> = count::sections(text).into_iter().map(|s| s.title).collect();
    count::carry_shares(&shares(old), &titles)
}

/// A new version on top. `given`: the shares of an outline that came with them.
pub fn push(c: &Connection, script: i64, side: &str, text: &str, why: &str, given: Option<Vec<i64>>) -> Out<i64> {
    if letters(text) > TEXT {
        return Err(user("error.too_long"));
    }
    let old = top(c, script, side)?;
    let shares = if side == "outline" { given.unwrap_or_else(|| carried(&old, text)) } else { vec![] };
    let n = old.n + 1;
    c.execute(
        "INSERT INTO versions (script, side, n, text, why, shares, started, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![script, side, n, text, why, json!(shares).to_string(), now_ms()],
    )?;
    c.execute("DELETE FROM versions WHERE script = ?1 AND side = ?2 AND n <= ?3", (script, side, n - MOST))?;
    common::touch(c, "scripts", script)?;
    Ok(n)
}

/// What a person typed: into the version on top while that is theirs and young, else into a new one.
fn typed(c: &Connection, script: i64, side: &str, old: &Version, text: &str) -> Out<()> {
    if old.text == text {
        return Ok(());
    }
    if old.why != "typed" || now_ms() - old.started >= TYPED_FOR {
        return push(c, script, side, text, "typed", None).map(|_| ());
    }
    let shares = if side == "outline" { carried(old, text) } else { vec![] };
    c.execute(
        "UPDATE versions SET text = ?4, shares = ?5, updated = ?6, rev = rev + 1 WHERE script = ?1 AND side = ?2 AND n = ?3",
        params![script, side, old.n, text, json!(shares).to_string(), now_ms()],
    )?;
    common::touch(c, "scripts", script)
}

fn sections(app: &App, s: &Script, side: &str, v: &Version) -> Vec<Value> {
    let lang = s.language.as_str();
    let all: Vec<(String, i64)> = if side == "outline" {
        let shares = shares(v);
        let goals = count::split(count::target(s.length, lang), &shares.iter().map(|s| s.1).collect::<Vec<_>>());
        shares.into_iter().map(|s| s.0).zip(goals).collect()
    } else {
        count::sections(&v.text).into_iter().map(|s| (s.title, count::count(&s.body, lang))).collect()
    };
    let mut before = 0;
    let one = |(title, count): (String, i64)| {
        let at = count::clock(count::seconds(before, lang));
        before += count;
        json!({ "title": title, "at": at, "measure": common::measure(app, count, lang) })
    };
    all.into_iter().map(one).collect()
}

pub fn shown(app: &App, s: &Script, side: &str, v: &Version, last: i64) -> Value {
    // An outline is not read aloud: it says how long the script is meant to be.
    let measure = if side == "outline" { common::target(app, s.length, &s.language) } else { common::measure(app, count::count(&v.text, &s.language), &s.language) };
    json!({ "side": side, "n": v.n, "last": last, "rev": v.rev, "text": v.text, "why": v.why, "updated": v.updated, "measure": measure, "sections": sections(app, s, side, v) })
}

/// The numbers of the script that neither the sources nor the person gave, without those the person has checked.
pub fn numbers(c: &Connection, s: &Script, text: &str) -> Out<Vec<Value>> {
    if text.trim().is_empty() {
        return Ok(vec![]);
    }
    let grounds = [sources::all_text(c, s.id)?, s.title.clone(), s.topic.clone(), s.angle.clone(), scripts::notes(c, s)?, s.answers.clone(), s.extra.clone()].join("\n");
    let left = count::doubts(text, &grounds).into_iter().map(|d| (json!([d.number, d.sentence]), d)).filter(|(key, _)| !s.checked.contains(key));
    Ok(left.map(|(_, d)| json!({ "number": d.number, "sentence": d.sentence })).collect())
}

/// The answer of whatever changes a text.
pub fn answer(app: &App, c: &Connection, script: i64, side: &str) -> Rpc {
    let (s, v) = (scripts::load(c, script)?, top(c, script, side)?);
    let text = if side == "script" { v.text.clone() } else { top(c, script, "script")?.text };
    Ok(json!({ "text": shown(app, &s, side, &v, v.n), "numbers": numbers(c, &s, &text)? }))
}

fn asked(c: &Connection, args: &Value) -> Out<(i64, &'static str)> {
    let script = common::id(args, "script")?;
    scripts::load(c, script)?;
    Ok((script, common::side(args)?))
}

pub fn save(app: &App, c: &Connection, args: &Value) -> Rpc {
    let (script, side) = asked(c, args)?;
    unlocked(c, script)?;
    let (text, old) = (common::raw(args, "text", TEXT)?, top(c, script, side)?);
    if (args["n"].as_i64(), args["rev"].as_i64()) != (Some(old.n), Some(old.rev)) {
        return Ok(json!({ "clash": shown(app, &scripts::load(c, script)?, side, &old, old.n) }));
    }
    typed(c, script, side, &old, &text)?;
    answer(app, c, script, side)
}

/// After a clash: both texts are kept, and `over` says which one is on top.
pub fn keep(app: &App, c: &Connection, args: &Value) -> Rpc {
    let (script, side) = asked(c, args)?;
    unlocked(c, script)?;
    let (mine, other) = (common::raw(args, "text", TEXT)?, top(c, script, side)?);
    push(c, script, side, &mine, "typed", None)?;
    if args["over"] != true {
        push(c, script, side, &other.text, "restored", Some(other.shares))?;
    }
    answer(app, c, script, side)
}

/// Puts `new` in the place of `old`, when that is there exactly once.
pub fn swap(app: &App, c: &Connection, args: &Value) -> Rpc {
    let (script, side) = asked(c, args)?;
    unlocked(c, script)?;
    let (old, new) = (common::raw(args, "old", TEXT)?, common::raw(args, "new", TEXT)?);
    let now = top(c, script, side)?.text;
    if old.is_empty() || now.match_indices(&old).count() != 1 {
        return Err(user("error.moved"));
    }
    if !args["message"].is_null() {
        let message = common::id(args, "message")?;
        if c.execute("UPDATE messages SET swap = 'swapped' WHERE id = ?1 AND script = ?2 AND swap = 'waiting'", (message, script))? == 0 {
            return Err(user("error.moved"));
        }
    }
    push(c, script, side, &now.replacen(&old, &new, 1), "mended", None)?;
    answer(app, c, script, side)
}

pub fn versions(app: &App, c: &Connection, args: &Value) -> Rpc {
    let (script, side) = asked(c, args)?;
    let lang = scripts::load(c, script)?.language;
    let all = db::all(c, &format!("{ROW} ORDER BY n DESC"), (script, side), of)?;
    let row = |v: &Version| json!({ "n": v.n, "why": v.why, "updated": v.updated, "measure": common::measure(app, count::count(&v.text, &lang), &lang) });
    Ok(json!({ "rows": all.iter().map(row).collect::<Vec<_>>() }))
}

pub fn version(app: &App, c: &Connection, args: &Value) -> Rpc {
    let (script, side) = asked(c, args)?;
    let v = at(c, script, side, common::id(args, "n")?)?;
    Ok(shown(app, &scripts::load(c, script)?, side, &v, top(c, script, side)?.n))
}

pub fn compare(c: &Connection, args: &Value) -> Rpc {
    let (script, side) = asked(c, args)?;
    let lang = scripts::load(c, script)?.language;
    let (a, b) = (at(c, script, side, common::id(args, "a")?)?.text, at(c, script, side, common::id(args, "b")?)?.text);
    let parts: Vec<Value> = count::compare(&a, &b).into_iter().map(|(kind, text)| json!({ "kind": kind, "text": text })).collect();
    Ok(json!({ "parts": parts, "delta": count::count(&b, &lang) - count::count(&a, &lang), "unit": count::unit(&lang) }))
}

pub fn restore(c: &Connection, script: i64, side: &str, n: i64) -> Out<i64> {
    unlocked(c, script)?;
    let v = at(c, script, side, n)?;
    push(c, script, side, &v.text, "restored", Some(v.shares))
}

/// Empties both texts. Gives the versions that bring them back, 0 where there was nothing.
pub fn start_over(c: &Connection, script: i64) -> Rpc {
    scripts::load(c, script)?;
    unlocked(c, script)?;
    let mut was = json!({});
    for side in SIDES {
        let v = top(c, script, side)?;
        was[side] = json!(if v.text.is_empty() { 0 } else { v.n });
        if !v.text.is_empty() {
            push(c, script, side, "", "emptied", None)?;
        }
    }
    c.execute("UPDATE hooks SET used = 0 WHERE script = ?1", [script])?;
    c.execute("UPDATE scripts SET planned = 'null' WHERE id = ?1", [script])?;
    Ok(was)
}

/// Writes the headings and points of the outline into the script, for a person who writes it alone.
pub fn from_outline(app: &App, c: &Connection, script: i64) -> Out<()> {
    unlocked(c, script)?;
    let outline = top(c, script, "outline")?.text;
    if outline.trim().is_empty() {
        return Err(user("error.no_outline"));
    }
    let point = |line: &str| {
        let text = count::marks(line).1;
        if text.is_empty() { String::new() } else { app.t("desk.point", &[("text", text.to_string())]) }
    };
    let made: Vec<Section> = count::sections(&outline).into_iter().map(|s| Section { body: s.body.lines().map(point).collect::<Vec<_>>().join("\n"), ..s }).collect();
    push(c, script, "script", &count::join(&made), "typed", None).map(|_| ())
}

/// Puts another beginning in the place of the first section. A text without sections keeps all but its first paragraph.
pub fn begin_with(text: &str, hook: &str) -> String {
    let mut all = count::sections(text);
    match all.as_mut_slice() {
        [] => return hook.to_string(),
        [only] => {
            let rest = only.body.split_once("\n\n").map_or("", |(_, rest)| rest);
            only.body = format!("{hook}\n\n{rest}").trim_end().to_string();
        }
        [first, ..] => first.body = hook.to_string(),
    }
    count::join(&all)
}
