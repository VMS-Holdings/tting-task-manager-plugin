//! Resumes in the database. Every change goes through `commit`: new numbers for the changed parts only, one step to undo,
//! an empty redo, and an older version kept when it is time.
use crate::db;
use crate::doc::Doc;
use crate::rpc::{Out, user};
use rusqlite::Connection;
use serde_json::{Map, Value, json};

pub const STEPS: i64 = 50;
pub const VERSIONS: i64 = 20;
const VERSION_EVERY: i64 = 10 * 60 * 1000;
/// Saves of one group this close together are one step.
const GROUP_WITHIN: i64 = 5000;

pub struct Resume {
    pub id: i64,
    pub made: i64,
    pub edited: i64,
    pub sample: bool,
    pub doc: Doc,
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn read(r: &rusqlite::Row<'_>) -> rusqlite::Result<Resume> {
    Ok(Resume { id: r.get(0)?, made: r.get(1)?, edited: r.get(2)?, sample: r.get(3)?, doc: parse(&r.get::<_, String>(4)?) })
}

fn parse(json: &str) -> Doc {
    serde_json::from_str(json).unwrap_or_default()
}

fn text(doc: &Doc) -> String {
    serde_json::to_string(doc).unwrap_or_default()
}

pub fn list(c: &Connection) -> Out<Vec<Resume>> {
    Ok(db::all(c, "SELECT id, made, edited, sample, doc FROM resumes ORDER BY edited DESC, id DESC", [], read)?)
}

pub fn load(c: &Connection, id: i64) -> Out<Resume> {
    db::one(c, "SELECT id, made, edited, sample, doc FROM resumes WHERE id = ?1", [id], read)?.ok_or_else(|| user("error.resume_gone"))
}

pub fn count(c: &Connection) -> Out<usize> {
    Ok(db::count(c, "SELECT count(*) FROM resumes", [])? as usize)
}

/// Adds a resume. Its parts get their first numbers.
pub fn add(c: &Connection, mut doc: Doc, sample: bool) -> Out<i64> {
    settle(&Doc::default(), &mut doc);
    let at = now();
    c.execute("INSERT INTO resumes (name, made, edited, sample, doc) VALUES (?1, ?2, ?2, ?3, ?4)", (&doc.about.name, at, sample, text(&doc)))?;
    let id = c.last_insert_rowid();
    db::bump(c)?;
    Ok(id)
}

/// Fills a resume that was added in this same transaction: there is nothing before it to go back to.
pub fn put_new(c: &Connection, id: i64, doc: &Doc) -> Out<()> {
    let mut doc = doc.clone();
    settle(&load(c, id)?.doc, &mut doc);
    write(c, id, &doc)
}

pub fn delete(c: &Connection, id: i64) -> Out<()> {
    load(c, id)?;
    c.execute("DELETE FROM resumes WHERE id = ?1", [id])?;
    let mut view = view(c)?;
    if view.remove(&format!("tab.{id}")).is_some() {
        db::put_setting(c, "view", &Value::Object(view))?;
    }
    Ok(db::bump(c)?)
}

pub fn view(c: &Connection) -> Out<Map<String, Value>> {
    Ok(db::setting(c, "view")?.as_object().cloned().unwrap_or_default())
}

/// The numbers of the parts that differ from `old` go up. The others keep the number they have now, also when `new` is an older state.
fn settle(old: &Doc, new: &mut Doc) {
    let mut last = new.last.max(old.last);
    let mut up = |same: bool, rev: i64| {
        if same {
            return rev;
        }
        last += 1;
        last
    };
    new.about.rev = old.about.rev;
    new.about.rev = up(new.about == old.about, old.about.rev);
    new.contact.rev = old.contact.rev;
    new.contact.rev = up(new.contact == old.contact, old.contact.rev);
    new.summary.rev = old.summary.rev;
    new.summary.rev = up(new.summary == old.summary, old.summary.rev);
    new.look.rev = old.look.rev;
    new.look.rev = up(new.look == old.look, old.look.rev);
    for s in &mut new.sections {
        let was = old.section(&s.kind);
        let same = was.is_some_and(|o| (&o.title, o.shown, o.by_date) == (&s.title, s.shown, s.by_date));
        s.rev = up(same, was.map_or(0, |o| o.rev));
        for e in &mut s.entries {
            let was = was.and_then(|o| o.entries.iter().find(|o| o.id == e.id));
            e.rev = was.map_or(0, |o| o.rev);
            e.rev = up(was == Some(&*e), e.rev);
        }
    }
    new.last = last;
}

/// The content alone, without the numbers of the saves.
fn bare(doc: &Doc) -> Doc {
    let mut d = doc.clone();
    d.last = 0;
    (d.about.rev, d.contact.rev, d.summary.rev, d.look.rev) = (0, 0, 0, 0);
    for s in &mut d.sections {
        s.rev = 0;
        s.entries.iter_mut().for_each(|e| e.rev = 0);
    }
    d
}

pub struct Save<'a> {
    /// What changed. The screen goes there after an undo.
    pub part: &'a str,
    pub group: &'a str,
    /// Keeps the state before this save as a version, whatever the time.
    pub keep: Option<&'a str>,
}

fn write(c: &Connection, id: i64, doc: &Doc) -> Out<()> {
    c.execute("UPDATE resumes SET name = ?2, edited = ?3, doc = ?4 WHERE id = ?1", (id, &doc.about.name, now(), text(doc)))?;
    Ok(db::bump(c)?)
}

fn push(c: &Connection, id: i64, side: &str, part: &str, group: &str, doc: &Doc) -> Out<()> {
    let n = db::count(c, "SELECT coalesce(max(n), 0) + 1 FROM steps WHERE resume = ?1 AND side = ?2", (id, side))?;
    c.execute("INSERT INTO steps (resume, side, n, part, grp, doc) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", (id, side, n, part, group, text(doc)))?;
    c.execute("DELETE FROM steps WHERE resume = ?1 AND side = ?2 AND n <= ?3", (id, side, n - STEPS))?;
    Ok(())
}

/// Saves `new` over `was`. The same content is no change: nothing is written.
pub fn commit(c: &Connection, was: &Resume, mut new: Doc, how: &Save) -> Out<bool> {
    for s in &mut new.sections {
        let old = was.doc.section(&s.kind).map_or(&[][..], |o| &o.entries);
        for e in s.entries.iter_mut().filter(|e| e.sample) {
            e.sample = old.iter().any(|o| o.id == e.id && o.f == e.f && o.did == e.did);
        }
    }
    settle(&was.doc, &mut new);
    if bare(&was.doc) == bare(&new) {
        return Ok(false);
    }
    match how.keep {
        Some(why) => keep(c, was.id, &was.doc, why)?,
        None => {
            let last: i64 = db::count(c, "SELECT coalesce(max(at), 0) FROM versions WHERE resume = ?1", [was.id])?;
            if now() - last.max(was.made) > VERSION_EVERY {
                keep(c, was.id, &was.doc, if new.look.template != was.doc.look.template { "template" } else { "edit" })?;
            }
        }
    }
    let same_group = !how.group.is_empty() && now() - was.edited < GROUP_WITHIN && steps(c, was.id, "redo")? == 0 && {
        let top = db::one(c, "SELECT grp FROM steps WHERE resume = ?1 AND side = 'undo' ORDER BY n DESC LIMIT 1", [was.id], |r| r.get::<_, String>(0))?;
        top.as_deref() == Some(how.group)
    };
    if !same_group {
        push(c, was.id, "undo", how.part, how.group, &was.doc)?;
    }
    c.execute("DELETE FROM steps WHERE resume = ?1 AND side = 'redo'", [was.id])?;
    write(c, was.id, &new)?;
    Ok(true)
}

pub fn steps(c: &Connection, id: i64, side: &str) -> Out<i64> {
    Ok(db::count(c, "SELECT count(*) FROM steps WHERE resume = ?1 AND side = ?2", (id, side))?)
}

/// One step back or forth. Gives the part that changed, or nothing when there is no step left.
pub fn step(c: &Connection, id: i64, side: &str) -> Out<Option<String>> {
    let was = load(c, id)?;
    let sql = "SELECT n, part, doc FROM steps WHERE resume = ?1 AND side = ?2 ORDER BY n DESC LIMIT 1";
    let row = db::one(c, sql, (id, side), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
    let Some((n, part, doc)) = row else { return Ok(None) };
    let mut doc = parse(&doc);
    settle(&was.doc, &mut doc);
    c.execute("DELETE FROM steps WHERE resume = ?1 AND side = ?2 AND n = ?3", (id, side, n))?;
    push(c, id, if side == "undo" { "redo" } else { "undo" }, &part, "", &was.doc)?;
    write(c, id, &doc)?;
    Ok(Some(part))
}

/// Keeps a version unless the last one says the same.
pub fn keep(c: &Connection, id: i64, doc: &Doc, why: &str) -> Out<()> {
    let last = db::one(c, "SELECT doc FROM versions WHERE resume = ?1 ORDER BY id DESC LIMIT 1", [id], |r| r.get::<_, String>(0))?;
    if last.is_some_and(|d| bare(&parse(&d)) == bare(doc)) {
        return Ok(());
    }
    c.execute("INSERT INTO versions (resume, at, why, doc) VALUES (?1, ?2, ?3, ?4)", (id, now(), why, text(doc)))?;
    c.execute("DELETE FROM versions WHERE resume = ?1 AND id NOT IN (SELECT id FROM versions WHERE resume = ?1 ORDER BY id DESC LIMIT ?2)", (id, VERSIONS))?;
    Ok(())
}

pub fn versions(c: &Connection, id: i64) -> Out<Vec<Value>> {
    let row = |r: &rusqlite::Row<'_>| Ok(json!({ "id": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)?, "why": r.get::<_, String>(2)? }));
    Ok(db::all(c, "SELECT id, at, why FROM versions WHERE resume = ?1 ORDER BY id DESC", [id], row)?)
}

pub fn version(c: &Connection, id: i64, version: i64) -> Out<Doc> {
    let doc = db::one(c, "SELECT doc FROM versions WHERE resume = ?1 AND id = ?2", (id, version), |r| r.get::<_, String>(0))?;
    doc.map(|d| parse(&d)).ok_or_else(|| user("error.version_gone"))
}

pub fn put_draft(c: &Connection, id: i64, part: &str, base: i64, body: &Value) -> Out<()> {
    load(c, id)?;
    let sql = "INSERT INTO drafts (resume, part, base, body, at) VALUES (?1, ?2, ?3, ?4, ?5)
        ON CONFLICT (resume, part) DO UPDATE SET base = excluded.base, body = excluded.body, at = excluded.at";
    c.execute(sql, (id, part, base, body.to_string(), now()))?;
    Ok(())
}

pub fn drop_draft(c: &Connection, id: i64, part: &str) -> Out<()> {
    c.execute("DELETE FROM drafts WHERE resume = ?1 AND part = ?2", (id, part))?;
    Ok(())
}

/// Changes when something typed is kept or dropped, which `rev` does not tell.
pub fn typed(c: &Connection) -> Out<String> {
    Ok(db::one(c, "SELECT count(*) || '/' || coalesce(max(at), 0) FROM drafts", [], |r| r.get(0))?.unwrap_or_default())
}

/// What was typed and not saved. One of an entry that is gone now stays in the database: an undo may bring the entry back.
pub fn drafts(c: &Connection, r: &Resume) -> Out<Map<String, Value>> {
    let row = |r: &rusqlite::Row<'_>| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?));
    let rows = db::all(c, "SELECT part, base, body, at FROM drafts WHERE resume = ?1 ORDER BY at", [r.id], row)?;
    let there = |part: &str| match part.split_once('/') {
        Some((kind, entry)) => entry == "new" || r.doc.section(kind).is_some_and(|s| s.entries.iter().any(|e| e.id.to_string() == entry)),
        None => true,
    };
    Ok(rows.into_iter().filter(|d| there(&d.0)).map(|(part, base, body, at)| (part, json!({ "base": base, "body": serde_json::from_str::<Value>(&body).unwrap_or_default(), "at": at }))).collect())
}

pub fn photo(c: &Connection, id: i64) -> Out<Option<Vec<u8>>> {
    Ok(db::one(c, "SELECT jpg FROM photos WHERE resume = ?1", [id], |r| r.get(0))?)
}

pub fn has_photo(c: &Connection, id: i64) -> Out<bool> {
    Ok(db::count(c, "SELECT count(*) FROM photos WHERE resume = ?1", [id])? > 0)
}

pub fn put_photo(c: &Connection, id: i64, jpg: &[u8]) -> Out<()> {
    c.execute("INSERT INTO photos (resume, jpg) VALUES (?1, ?2) ON CONFLICT (resume) DO UPDATE SET jpg = excluded.jpg", (id, jpg))?;
    Ok(db::bump(c)?)
}

pub fn drop_photo(c: &Connection, id: i64) -> Out<()> {
    c.execute("DELETE FROM photos WHERE resume = ?1", [id])?;
    Ok(db::bump(c)?)
}
