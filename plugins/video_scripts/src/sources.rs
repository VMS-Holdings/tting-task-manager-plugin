//! Sources: what the outline and the script may take facts from.
use crate::common::{self, TITLE, URL, clip, letters};
use crate::tube::{self, What};
use crate::{ai, channels, files, pages, scripts};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use plugin_kit::rpc::{Out, Rpc, user};
use plugin_kit::rusqlite::{self, Connection, Row, params};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db, now_ms};
use std::collections::HashSet;
use std::io::Read;
use std::path::PathBuf;

/// Letters kept of one source, and of all sources of one script.
pub const TEXT: usize = 100_000;
pub const TOP: i64 = 300_000;
/// A longer source is sifted, or only its beginning is used.
pub const WHOLE: usize = 4_000;
const FACTS: usize = 20_000;
const FILE: u64 = 10 * 1024 * 1024;
const STARRED: i64 = 200;
const WORDS: usize = 5;
pub const KINDS: [&str; 5] = ["text", "web", "video", "file", "wiki"];

const ROW: &str = "SELECT id, channel, kind, title, url, length(text), facts, sifted, star, cut, found, (SELECT count(*) FROM script_sources x WHERE x.source = sources.id), rev, sample FROM sources";

fn of(r: &Row<'_>) -> rusqlite::Result<Value> {
    let (text, n, yes) = (|at: usize| r.get::<_, String>(at), |at: usize| r.get::<_, i64>(at), |at: usize| r.get::<_, bool>(at));
    Ok(json!({ "id": n(0)?, "channel": n(1)?, "kind": text(2)?, "title": text(3)?, "url": text(4)?, "count": n(5)?, "facts": text(6)?, "sifted": text(7)?, "star": yes(8)?,
        "cut": yes(9)?, "found": yes(10)?, "used": n(11)?, "rev": n(12)?, "sample": yes(13)? }))
}

pub fn row(c: &Connection, id: i64) -> Rpc {
    db::one(c, &format!("{ROW} WHERE id = ?1"), [id], of)?.ok_or_else(|| user("error.gone"))
}

pub fn text(c: &Connection, id: i64) -> Out<String> {
    db::one(c, "SELECT text FROM sources WHERE id = ?1", [id], |r| r.get(0))?.ok_or_else(|| user("error.gone"))
}

pub fn get(c: &Connection, id: i64) -> Rpc {
    let mut out = row(c, id)?;
    out["text"] = json!(text(c, id)?);
    Ok(out)
}

pub fn attached(c: &Connection, script: i64) -> Out<Vec<Value>> {
    Ok(db::all(c, &format!("{ROW} WHERE id IN (SELECT source FROM script_sources WHERE script = ?1) ORDER BY id"), [script], of)?)
}

/// Those of a channel, a part at a time.
pub fn of_channel(c: &Connection, channel: i64, starred: bool, limit: i64, offset: i64) -> Out<Vec<Value>> {
    let cond = if starred { "AND star = 1" } else { "" };
    Ok(db::all(c, &format!("{ROW} WHERE channel = ?1 {cond} ORDER BY star DESC, id DESC LIMIT ?2 OFFSET ?3"), (channel, limit, offset), of)?)
}

fn total(c: &Connection, script: i64) -> Out<i64> {
    Ok(db::count(c, "SELECT coalesce(sum(length(s.text)), 0) FROM sources s JOIN script_sources x ON x.source = s.id WHERE x.script = ?1", [script])?)
}

pub fn list(c: &Connection, args: &Value) -> Rpc {
    let script = if args["script"].is_null() { None } else { Some(scripts::load(c, common::id(args, "script")?)?) };
    let channel = script.as_ref().map_or_else(|| channels::shown(c, args), |s| Ok(Some(s.channel)))?;
    let id = script.map_or(0, |s| s.id);
    let starred = channel.map_or(Ok(vec![]), |channel| of_channel(c, channel, true, STARRED, 0))?;
    Ok(json!({ "attached": attached(c, id)?, "starred": starred, "total": total(c, id)?, "top": TOP }))
}

/// Everything a number of the script may have come from.
pub fn all_text(c: &Connection, script: i64) -> Out<String> {
    let sql = "SELECT s.title || char(10) || s.text FROM sources s JOIN script_sources x ON x.source = s.id WHERE x.script = ?1";
    Ok(db::all(c, sql, [script], |r| r.get::<_, String>(0))?.join("\n"))
}

/// What a model is given of each source: the facts when it was sifted, else the text or its beginning.
pub fn told(c: &Connection, script: i64) -> Out<Vec<(String, String)>> {
    let sql = "SELECT s.title, CASE WHEN s.sifted <> '' THEN s.facts ELSE substr(s.text, 1, ?2) END FROM sources s JOIN script_sources x ON x.source = s.id WHERE x.script = ?1 ORDER BY s.id";
    Ok(db::all(c, sql, (script, WHOLE as i64), |r| Ok((r.get(0)?, r.get(1)?)))?)
}

pub fn attach(c: &Connection, script: i64, ids: &[i64]) -> Out<()> {
    let s = scripts::load(c, script)?;
    for id in ids {
        if row(c, *id)?["channel"] != s.channel {
            return Err(user("error.gone"));
        }
        c.execute("INSERT OR IGNORE INTO script_sources (script, source) VALUES (?1, ?2)", (script, id))?;
    }
    if total(c, script)? > TOP {
        return Err(user("error.sources_full"));
    }
    Ok(db::bump(c)?)
}

pub fn detach(c: &Connection, script: i64, ids: &[i64]) -> Out<()> {
    scripts::load(c, script)?;
    for id in ids {
        c.execute("DELETE FROM script_sources WHERE script = ?1 AND source = ?2", (script, id))?;
    }
    Ok(db::bump(c)?)
}

/// Another source to keep. `text` may be longer than what is kept.
#[derive(Debug, Default)]
pub struct New {
    pub kind: &'static str,
    pub title: String,
    pub url: String,
    pub text: String,
    pub found: bool,
}

pub fn insert(app: &App, c: &Connection, args: &Value, new: &New) -> Out<i64> {
    let kept = new.text.trim();
    if kept.is_empty() {
        return Err(user("error.nothing"));
    }
    let script = if args["script"].is_null() { None } else { Some(scripts::load(c, common::id(args, "script")?)?) };
    let channel = script.as_ref().map_or_else(|| channels::home(app, c, args), |s| Ok(s.channel))?;
    let title = if new.title.is_empty() { kept.lines().next().unwrap_or_default().trim() } else { new.title.as_str() };
    c.execute(
        "INSERT INTO sources (channel, kind, title, url, text, cut, found, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![channel, new.kind, clip(title, TITLE), new.url, clip(kept, TEXT), letters(kept) > TEXT, new.found, now_ms()],
    )?;
    let id = c.last_insert_rowid();
    match script {
        Some(s) => attach(c, s.id, &[id])?,
        None => db::bump(c)?,
    }
    Ok(id)
}

fn address(args: &Value) -> Out<String> {
    let url = common::text(args, "url", URL)?;
    if url.is_empty() || common::http(&url) { Ok(url) } else { Err(user("error.address")) }
}

pub fn add(app: &App, c: &Connection, args: &Value) -> Rpc {
    let kind = common::one_of(args, "kind", &KINDS)?;
    // What is over the limit is cut, not refused: `insert` says so on the source.
    let new = New { kind, title: common::text(args, "title", TITLE)?, url: address(args)?, text: common::raw(args, "text", FILE as usize)?, found: false };
    let id = insert(app, c, args, &new)?;
    Ok(json!({ "source": row(c, id)? }))
}

/// A file the app has put into the data folder. Links are followed first, so that one leading out does not pass.
fn inside(app: &App, path: &str) -> Out<PathBuf> {
    let gone = |_| user("error.gone");
    let root = app.env().data.canonicalize().map_err(gone)?;
    let real = root.join(path).canonicalize().map_err(gone)?;
    if real.starts_with(&root) && real.is_file() && !real.extension().is_some_and(|e| e.to_string_lossy().starts_with("sqlite")) { Ok(real) } else { Err(user("error.gone")) }
}

fn file(app: &App, args: &Value) -> Out<New> {
    let name = common::text(args, "name", 1_000)?;
    let mut bytes = vec![];
    let mut copy = None;
    if let Some(path) = args["path"].as_str() {
        let real = inside(app, path)?;
        let open = std::fs::File::open(&real).map_err(|_| user("error.gone"))?;
        open.take(FILE + 1).read_to_end(&mut bytes).map_err(|_| user("error.failed"))?;
        copy = Some(real);
    } else {
        let data = args["data"].as_str().unwrap_or_default();
        if data.len() as u64 > FILE / 3 * 4 + 8 {
            return Err(user("error.file_big"));
        }
        bytes = STANDARD.decode(data).map_err(|_| user("error.file_type"))?;
    }
    if bytes.len() as u64 > FILE {
        return Err(user("error.file_big"));
    }
    let name = if name.is_empty() { copy.as_ref().and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned())).unwrap_or_default() } else { name };
    let text = files::text_of(&name, &bytes)?;
    // Only the text is kept, so the copy the app made is of no use any more.
    if let Some(Err(e)) = copy.map(std::fs::remove_file) {
        eprintln!("the copy of a file stays: {e}");
    }
    Ok(New { kind: "file", title: clip(&name, TITLE), text, ..New::default() })
}

/// An address or a file. Without a text to be found the person is asked to paste it.
pub fn read(app: &App, args: &Value) -> Rpc {
    let url = common::text(args, "url", URL)?;
    let needs = |kind: &str, title: &str, channel: &str| Ok(json!({ "source": null, "needs": { "kind": kind, "title": title, "url": url, "channel": channel } }));
    let new = if url.is_empty() {
        file(app, args)?
    } else if let What::Video(video) = tube::what(&url) {
        let v = tube::video(&video)?;
        return needs("video", &v.title, &v.channel);
    } else if !common::http(&url) {
        return Err(user("error.address"));
    } else {
        let page = pages::read(&url)?;
        if page.text.trim().is_empty() {
            return needs("web", &page.title, "");
        }
        New { kind: "web", title: clip(page.title.trim(), TITLE), url, text: page.text, found: false }
    };
    let id = app.write(|c| Ok(json!(insert(app, c, args, &new)?)))?;
    Ok(json!({ "source": row(&app.db()?, id.as_i64().unwrap_or_default())?, "needs": null }))
}

pub fn words(app: &App, args: &Value) -> Rpc {
    let brief = {
        let c = app.db()?;
        scripts::told(app, &c, &scripts::load(&c, common::id(args, "script")?)?)?
    };
    // The person writes the words when the model does not: the title is what they begin with.
    let (words, by) = ai::search_words(app, &brief).map_or_else(|_| (vec![brief.title.clone()], "fixed"), |words| (words, "ai"));
    Ok(json!({ "words": words, "by": by }))
}

pub fn wiki(p: &pages::Wiki) -> New {
    New { kind: "wiki", title: clip(&p.title, TITLE), url: p.url.clone(), text: p.summary.clone(), found: true }
}

/// Looks each of the words up. It fails only when nothing could be read at all.
pub fn look_up(lang: &str, words: &[String]) -> Out<Vec<pages::Wiki>> {
    let (mut found, mut failed): (Vec<pages::Wiki>, _) = (vec![], None);
    for word in words {
        match pages::wiki(lang, word) {
            Ok(rows) => found.extend(rows),
            Err(e) => failed = Some(e),
        }
    }
    let mut seen = HashSet::new();
    found.retain(|p| seen.insert(p.url.clone()));
    match failed {
        Some(e) if found.is_empty() => Err(e),
        _ => Ok(found),
    }
}

pub fn search(app: &App, args: &Value) -> Rpc {
    let words = common::texts(args, "words", WORDS, 200)?;
    if words.is_empty() {
        return Err(user("error.nothing"));
    }
    let lang = scripts::load(&app.db()?, common::id(args, "script")?)?.language;
    let rows: Vec<Value> = look_up(&lang, &words)?.into_iter().map(|p| json!({ "title": p.title, "summary": p.summary, "url": p.url, "words": p.words })).collect();
    Ok(json!({ "rows": rows }))
}

/// Keeps only the facts of a long source. Without the model its beginning stands in.
pub fn sift(app: &App, id: i64) -> Rpc {
    let (source, text, lang) = {
        let c = app.db()?;
        let source = row(&c, id)?;
        let lang = channels::get(&c, common::id(&source, "channel")?)?["language"].as_str().unwrap_or("en").to_string();
        (source, text(&c, id)?, lang)
    };
    if letters(&text) > WHOLE {
        let (facts, sifted) = ai::sift(app, source["title"].as_str().unwrap_or_default(), &text, &lang).map_or_else(|_| (clip(&text, WHOLE), "start"), |facts| (clip(&facts, FACTS), "ai"));
        app.write(|c| {
            c.execute("UPDATE sources SET facts = ?2, sifted = ?3, rev = rev + 1 WHERE id = ?1", (id, facts, sifted))?;
            db::bump(c)?;
            Ok(Value::Null)
        })?;
    }
    Ok(json!({ "source": row(&app.db()?, id)? }))
}

/// Long sources of a script nobody has sifted yet.
pub fn unsifted(c: &Connection, script: i64) -> Out<Vec<i64>> {
    let sql = "SELECT s.id FROM sources s JOIN script_sources x ON x.source = s.id WHERE x.script = ?1 AND s.sifted <> 'ai' AND length(s.text) > ?2 ORDER BY s.id";
    Ok(db::all(c, sql, (script, WHOLE as i64), |r| r.get(0))?)
}

pub fn star(c: &Connection, id: i64, on: bool) -> Out<()> {
    if c.execute("UPDATE sources SET star = ?2, rev = rev + 1 WHERE id = ?1", (id, on))? == 0 {
        return Err(user("error.gone"));
    }
    Ok(db::bump(c)?)
}

pub fn delete(c: &Connection, id: i64) -> Out<()> {
    if c.execute("DELETE FROM sources WHERE id = ?1", [id])? == 0 { Err(user("error.gone")) } else { Ok(db::bump(c)?) }
}

/// Sources no script uses and nobody starred.
pub fn sweep(c: &Connection) -> Out<()> {
    c.execute("DELETE FROM sources WHERE star = 0 AND NOT EXISTS (SELECT 1 FROM script_sources x WHERE x.source = sources.id)", [])?;
    Ok(())
}

/// The scripts that use a source.
pub fn users(c: &Connection, id: i64) -> Out<Vec<i64>> {
    Ok(db::all(c, "SELECT script FROM script_sources WHERE source = ?1 ORDER BY script", [id], |r| r.get(0))?)
}
