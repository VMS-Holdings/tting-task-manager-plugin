//! What a person and the model do together on one script: questions, the outline, beginnings, mending and the talk.
use crate::common::{self, clip, letters};
use crate::count::{self, Section};
use crate::scripts::{self, Script};
use crate::{ai, templates, texts};
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{self, Connection, Row};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db, now_ms};

/// The most that is mended at once.
const PICKED: usize = 10_000;
const SAID: usize = 2_000;
const REPLY: usize = 8_000;
/// Messages the model gets, and messages the screen shows.
const PAST: usize = 10;
const SHOWN: i64 = 200;

fn script(app: &App, args: &Value) -> Out<(Script, ai::Brief)> {
    let c = app.db()?;
    let s = scripts::load(&c, common::id(args, "script")?)?;
    let brief = scripts::told(app, &c, &s)?;
    Ok((s, brief))
}

pub fn questions(app: &App, args: &Value) -> Rpc {
    let (s, brief) = script(app, args)?;
    let fixed = |_| ((1..=4).map(|n| app.t(&format!("question.q{n}"), &[])).collect(), "fixed");
    let (questions, by): (Vec<String>, _) = ai::questions(app, &brief).map_or_else(fixed, |q| (q, "ai"));
    app.write(|c| {
        scripts::load(c, s.id)?;
        c.execute("UPDATE scripts SET questions = ?2, asked = 1 WHERE id = ?1", (s.id, json!(questions).to_string()))?;
        common::touch(c, "scripts", s.id)?;
        Ok(json!({ "questions": questions, "by": by }))
    })
}

/// An outline out of what a template says: each of its lines `- name: what to do` becomes a section.
fn from_template(app: &App, body: &str) -> String {
    let named = |line: &str| line.trim().strip_prefix("- ").and_then(|l| l.split_once([':', '：'])).filter(|(name, _)| letters(name) <= 40).map(|(a, b)| (a.trim().to_string(), b.trim().to_string()));
    let parts: Option<Vec<(String, String)>> = body.lines().filter(|l| !l.trim().is_empty()).map(named).collect();
    if let Some(parts) = parts.filter(|p| !p.is_empty()) {
        return count::join(&parts.into_iter().map(|(title, point)| Section { title, body: format!("- {point}") }).collect::<Vec<_>>());
    }
    if count::sections(body).iter().any(|s| !s.title.is_empty()) {
        return body.trim().to_string();
    }
    let points = body.lines().map(|l| count::marks(l).1).filter(|l| !l.is_empty()).map(|l| format!("- {l}")).collect::<Vec<_>>().join("\n");
    let one = |key: &str, body: String| Section { title: app.t(key, &[]), body };
    count::join(&[one("section.opening", String::new()), one("section.body", points), one("section.ending", String::new())])
}

pub fn keep_outline(c: &Connection, id: i64, text: &str, shares: Vec<i64>) -> Out<()> {
    texts::push(c, id, "outline", text, "made", Some(shares))?;
    scripts::planned(c, &scripts::load(c, id)?)
}

pub fn fill_outline(app: &App, c: &Connection, id: i64) -> Out<()> {
    let s = scripts::load(c, id)?;
    texts::unlocked(c, id)?;
    let text = from_template(app, &templates::or_free(app, c, &s.template)?.body);
    let all = vec![1; count::sections(&text).len()];
    texts::push(c, id, "outline", &text, "typed", Some(all))?;
    scripts::planned(c, &s)
}

pub fn outline(app: &App, args: &Value) -> Rpc {
    let (s, brief) = script(app, args)?;
    texts::unlocked(&app.db()?, s.id)?;
    let made = ai::outline(app, &brief);
    app.write(|c| {
        texts::unlocked(c, s.id)?;
        match &made {
            Ok((text, shares)) => keep_outline(c, s.id, text, shares.clone())?,
            Err(_) => fill_outline(app, c, s.id)?,
        }
        Ok(json!({ "by": if made.is_ok() { "ai" } else { "template" } }))
    })
}

pub fn hooks(c: &Connection, script: i64) -> Out<Vec<Value>> {
    let row = |r: &Row<'_>| Ok(json!({ "id": r.get::<_, i64>(0)?, "way": r.get::<_, String>(1)?, "text": r.get::<_, String>(2)?, "used": r.get::<_, bool>(3)? }));
    Ok(db::all(c, "SELECT id, way, text, used FROM hooks WHERE script = ?1 ORDER BY id", [script], row)?)
}

/// Another set takes the place of the one before.
pub fn keep_hooks(c: &Connection, script: i64, hooks: &[(&'static str, String)], first_used: bool) -> Out<()> {
    c.execute("DELETE FROM hooks WHERE script = ?1", [script])?;
    for (n, (way, text)) in hooks.iter().enumerate() {
        c.execute("INSERT INTO hooks (script, way, text, used) VALUES (?1, ?2, ?3, ?4)", (script, way, text, first_used && n == 0))?;
    }
    Ok(db::bump(c)?)
}

pub fn make_hooks(app: &App, args: &Value) -> Rpc {
    let (s, brief) = script(app, args)?;
    let outline = texts::top(&app.db()?, s.id, "outline")?.text;
    let made = ai::hooks(app, &brief, &outline)?;
    app.write(|c| {
        scripts::load(c, s.id)?;
        keep_hooks(c, s.id, &made, false)?;
        Ok(json!({ "hooks": hooks(c, s.id)? }))
    })
}

pub fn use_hook(app: &App, c: &Connection, id: i64) -> Rpc {
    let (script, hook) = db::one(c, "SELECT script, text FROM hooks WHERE id = ?1", [id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?.ok_or_else(|| user("error.gone"))?;
    texts::unlocked(c, script)?;
    let now = texts::top(c, script, "script")?.text;
    let text = if now.trim().is_empty() {
        let first = count::sections(&texts::top(c, script, "outline")?.text).into_iter().next().map(|s| s.title).filter(|t| !t.is_empty());
        count::join(&[Section { title: first.unwrap_or_else(|| app.t("section.opening", &[])), body: hook }])
    } else {
        texts::begin_with(&now, &hook)
    };
    texts::push(c, script, "script", &text, "mended", None)?;
    c.execute("UPDATE hooks SET used = (id = ?2) WHERE script = ?1", (script, id))?;
    texts::answer(app, c, script, "script")
}

pub fn mend(app: &App, args: &Value) -> Rpc {
    let (side, picked, wish) = (common::side(args)?, common::raw(args, "picked", PICKED)?, common::text(args, "wish", SAID)?);
    if picked.trim().is_empty() || wish.is_empty() {
        return Err(user("error.nothing"));
    }
    let (s, brief) = script(app, args)?;
    let whole = texts::top(&app.db()?, s.id, side)?.text;
    let new = ai::mend(app, &brief, &whole, &picked, &wish)?;
    let count = |text: &str| count::count(text, &s.language);
    Ok(json!({ "old": picked, "new": new, "delta": count(&new) - count(&picked), "unit": count::unit(&s.language) }))
}

const MESSAGE: &str = "SELECT id, who, text, picked, side, swap, old, new, at FROM messages";

fn message(r: &Row<'_>) -> rusqlite::Result<Value> {
    let text = |at: usize| r.get::<_, String>(at);
    Ok(json!({ "id": r.get::<_, i64>(0)?, "who": text(1)?, "text": text(2)?, "picked": text(3)?, "side": text(4)?, "swap": text(5)?, "old": text(6)?, "new": text(7)?, "at": r.get::<_, i64>(8)? }))
}

/// The last ones, in the order they were said.
fn last(c: &Connection, script: i64, most: i64) -> Out<Vec<Value>> {
    let mut all = db::all(c, &format!("{MESSAGE} WHERE script = ?1 ORDER BY id DESC LIMIT ?2"), (script, most), message)?;
    all.reverse();
    Ok(all)
}

pub fn messages(c: &Connection, script: i64) -> Out<Vec<Value>> {
    last(c, script, SHOWN)
}

/// What is said and what comes back are saved together, or neither.
pub fn send(app: &App, args: &Value) -> Rpc {
    let (side, said, picked) = (common::side(args)?, common::text(args, "text", SAID)?, common::raw(args, "picked", PICKED)?);
    if said.is_empty() {
        return Err(user("error.nothing"));
    }
    let (s, brief) = script(app, args)?;
    let (text, past) = {
        let c = app.db()?;
        texts::unlocked(&c, s.id)?;
        (texts::top(&c, s.id, side)?.text, last(&c, s.id, PAST as i64)?)
    };
    let word = |m: &Value, key: &str| m[key].as_str().unwrap_or_default().to_string();
    let past: Vec<(String, String)> = past.iter().map(|m| (word(m, "who"), word(m, "text"))).collect();
    let (reply, swap) = ai::talk(app, &brief, side, &text, &past, &said, &picked)?;
    let at = now_ms();
    app.write(|c| {
        scripts::load(c, s.id)?;
        let add = |who: &str, text: &str, picked: &str, (old, new): (&str, &str), state: &str| {
            c.execute("INSERT INTO messages (script, who, text, picked, side, old, new, swap, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)", (s.id, who, text, picked, side, old, new, state, at))
        };
        add("me", &said, &picked, ("", ""), "")?;
        let (old, new) = swap.as_ref().map_or(("", ""), |(old, new)| (old, new));
        add("ai", &clip(&reply, REPLY), "", (old, new), if swap.is_some() { "waiting" } else { "" })?;
        db::bump(c)?;
        Ok(json!({ "messages": last(c, s.id, 2)? }))
    })
}

pub fn drop_swap(c: &Connection, id: i64) -> Out<()> {
    if db::count(c, "SELECT count(*) FROM messages WHERE id = ?1", [id])? == 0 {
        return Err(user("error.gone"));
    }
    c.execute("UPDATE messages SET swap = 'dropped' WHERE id = ?1 AND swap = 'waiting'", [id])?;
    Ok(db::bump(c)?)
}
