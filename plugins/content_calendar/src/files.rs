//! Pictures and videos: brought in piece by piece, kept in the plugin's data folder, and cleared when nothing uses them.
use crate::app::App;
use crate::db;
use crate::model::{Cx, ids, key};
use crate::rpc::{Fault, Out, Rpc, lock, user};
use crate::when::{self, DAY, HOUR};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rusqlite::{Connection, params};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, SystemTime};

const MB: u64 = 1024 * 1024;
pub const IMAGE_MOST: u64 = 10 * MB;
const VIDEO_MOST: u64 = 500 * MB;
const PIECE_MOST: usize = 4 * MB as usize;
const THUMB_MOST: usize = 1024 * 1024;
const NAME_BYTES: usize = 180;
const TYPES: [(&str, &str); 8] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("mp4", "video/mp4"),
    ("mov", "video/quicktime"),
    ("webm", "video/webm"),
];

/// A file on its way in.
pub struct Upload {
    name: String,
    mime: &'static str,
    size: u64,
    got: u64,
    at: i64,
}

fn failed(e: impl std::fmt::Display) -> Fault {
    eprintln!("files: {e}");
    user("error.storage")
}

/// The name alone, without what a file system may refuse.
fn safe(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last.chars().map(|c| if r#":*?"<>|"#.contains(c) || c.is_control() { '_' } else { c }).collect();
    let clean = clean.trim().trim_matches('.').trim();
    let (stem, ext) = clean.rsplit_once('.').filter(|(s, e)| !s.is_empty() && e.len() <= 8).unwrap_or((clean, ""));
    let mut stem = if stem.is_empty() { "file".to_string() } else { stem.to_string() };
    while stem.len() > NAME_BYTES {
        stem.pop();
    }
    if ext.is_empty() { stem } else { format!("{stem}.{ext}") }
}

fn type_of(name: &str, mime: &str) -> Out<&'static str> {
    let ext = name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    let by_name = TYPES.iter().find(|t| t.0 == ext);
    by_name.or_else(|| TYPES.iter().find(|t| t.1 == mime)).map(|t| t.1).ok_or_else(|| user("error.file_type"))
}

fn kind(mime: &str) -> &'static str {
    if mime.starts_with("video/") { "video" } else { "image" }
}

fn fits(mime: &str, size: u64) -> Out<()> {
    match kind(mime) {
        "image" if size > IMAGE_MOST => Err(user("error.file_image_big")),
        "video" if size > VIDEO_MOST => Err(user("error.file_video_big")),
        _ if size == 0 => Err(user("error.file_type")),
        _ => Ok(()),
    }
}

/// Whether the first bytes are what the name says. Videos come in too many shapes to tell.
fn is_really(mime: &str, head: &[u8]) -> bool {
    match mime {
        "image/png" => head.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" => head.starts_with(b"\xff\xd8\xff"),
        "image/gif" => head.starts_with(b"GIF8"),
        "image/webp" => head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP"),
        _ => !head.starts_with(b"<"),
    }
}

pub fn image_type(head: &[u8]) -> Option<(&'static str, &'static str)> {
    TYPES[..5].iter().copied().find(|t| is_really(t.1, head))
}

fn head(path: &Path) -> Vec<u8> {
    let mut head = vec![0; 16];
    let n = File::open(path).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
    head.truncate(n);
    head
}

/// A place in the data folder, never outside it.
fn inside(data: &Path, path: &str) -> Out<PathBuf> {
    let rel = Path::new(path);
    if path.is_empty() || !rel.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(user("error.file_missing"));
    }
    Ok(data.join(rel))
}

fn thumb_of(v: &Value) -> Option<&str> {
    let ok = |t: &&str| t.len() <= THUMB_MOST && ["data:image/jpeg;base64,", "data:image/png;base64,", "data:image/webp;base64,"].iter().any(|p| t.starts_with(p));
    v.as_str().filter(ok)
}

fn side(v: &Value) -> Option<i64> {
    v.as_f64().map(|n| n as i64).filter(|n| (1..=100_000).contains(n))
}

/// Writes a file down after `fill` put it in its folder. Gives its id.
pub fn keep(c: &Connection, data: &Path, name: &str, mime: &str, look: &Value, fill: impl FnOnce(&Path) -> std::io::Result<()>) -> Out<i64> {
    let name = safe(name);
    let rel = format!("files/{}/{name}", key());
    let path = data.join(&rel);
    fs::create_dir_all(path.parent().unwrap_or(data)).and_then(|()| fill(&path)).map_err(failed)?;
    let size = path.metadata().map_err(failed)?.len() as i64;
    c.execute(
        "INSERT INTO files (name, mime, kind, size, path, thumb, w, h, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![name, mime, kind(mime), size, rel, thumb_of(&look["thumb"]), side(&look["w"]), side(&look["h"]), when::now()],
    )?;
    Ok(c.last_insert_rowid())
}

fn row(c: &Connection, data: &Path, id: i64) -> Out<Value> {
    let found = db::one(c, "SELECT name, kind, mime, size, w, h, path FROM files WHERE id = ?1", [id], |r| {
        let path: String = r.get(6)?;
        Ok(json!({ "id": id, "name": r.get::<_, String>(0)?, "kind": r.get::<_, String>(1)?, "mime": r.get::<_, String>(2)?, "size": r.get::<_, i64>(3)?,
            "w": r.get::<_, Option<i64>>(4)?, "h": r.get::<_, Option<i64>>(5)?, "missing": !data.join(path).is_file() }))
    })?;
    found.ok_or_else(|| user("error.file_missing"))
}

pub fn rows(cx: &Cx, list: &[i64]) -> Rpc {
    let mut out = Map::new();
    for id in list {
        if let Ok(f) = row(cx, &cx.env.data, *id) {
            out.insert(id.to_string(), f);
        }
    }
    Ok(Value::Object(out))
}

fn place(c: &Connection, data: &Path, id: i64) -> Out<(PathBuf, String)> {
    let path: Option<String> = db::one(c, "SELECT path FROM files WHERE id = ?1", [id], |r| r.get(0))?;
    let rel = path.ok_or_else(|| user("error.file_missing"))?;
    let path = inside(data, &rel)?;
    if path.is_file() { Ok((path, rel)) } else { Err(user("error.file_missing")) }
}

fn begin(app: &App, args: &Value) -> Rpc {
    let name = args["name"].as_str().unwrap_or_default();
    let mime = type_of(name, args["mime"].as_str().unwrap_or_default())?;
    let size = args["size"].as_u64().unwrap_or(0);
    fits(mime, size)?;
    let id = key();
    let dir = app.env().data.join("tmp");
    fs::create_dir_all(&dir).and_then(|()| File::create(dir.join(format!("up-{id}")))).map_err(failed)?;
    lock(&app.uploads).insert(id.clone(), Upload { name: name.into(), mime, size, got: 0, at: when::now() });
    Ok(json!({ "upload": id }))
}

/// Only names given out by `begin` are in the list, so the path is always ours.
fn piece(app: &App, args: &Value) -> Rpc {
    let id = args["upload"].as_str().unwrap_or_default();
    let bytes = STANDARD.decode(args["data"].as_str().unwrap_or_default()).map_err(|_| user("error.failed"))?;
    let path = app.env().data.join("tmp").join(format!("up-{id}"));
    let mut all = lock(&app.uploads);
    let up = all.get_mut(id).ok_or_else(|| user("error.failed"))?;
    if bytes.len() > PIECE_MOST || up.got + bytes.len() as u64 > up.size {
        all.remove(id);
        let _ = fs::remove_file(path);
        return Err(user("error.failed"));
    }
    up.got += bytes.len() as u64;
    File::options().append(true).open(path).and_then(|mut f| f.write_all(&bytes)).map_err(failed)?;
    Ok(json!({}))
}

fn end(app: &App, args: &Value) -> Rpc {
    let id = args["upload"].as_str().unwrap_or_default();
    let up = lock(&app.uploads).remove(id).ok_or_else(|| user("error.failed"))?;
    let data = app.env().data;
    let path = data.join("tmp").join(format!("up-{id}"));
    let refused = if up.got != up.size { Some("error.failed") } else if !is_really(up.mime, &head(&path)) { Some("error.file_type") } else { None };
    if let Some(why) = refused {
        let _ = fs::remove_file(&path);
        return Err(user(why));
    }
    let c = app.db()?;
    let id = keep(&c, &data, &up.name, up.mime, args, |to| fs::rename(&path, to))?;
    Ok(json!({ "file": row(&c, &data, id)? }))
}

/// Where a dropped file is. Only files inside `drops/` can be named.
pub fn dropped(app: &App, path: &str) -> Out<std::path::PathBuf> {
    let data = app.env().data.canonicalize().map_err(failed)?;
    let path = data.join(path).canonicalize().map_err(|_| user("error.file_missing"))?;
    if path.starts_with(data.join("drops")) && path.is_file() { Ok(path) } else { Err(user("error.failed")) }
}

/// Moves in a file the app put into `drops/` when it was dropped on the screen.
fn take(app: &App, args: &Value) -> Rpc {
    let data = app.env().data.canonicalize().map_err(failed)?;
    let path = dropped(app, args["path"].as_str().unwrap_or_default())?;
    let own = path.file_name().unwrap_or_default().to_string_lossy();
    let name = args["name"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or(&own);
    let checked = type_of(name, "").and_then(|mime| {
        fits(mime, path.metadata().map_err(failed)?.len())?;
        if is_really(mime, &head(&path)) { Ok(mime) } else { Err(user("error.file_type")) }
    });
    let mime = match checked {
        Ok(mime) => mime,
        Err(e) => {
            let _ = fs::remove_file(&path);
            return Err(e);
        }
    };
    let c = app.db()?;
    let id = keep(&c, &data, name, mime, &Value::Null, |to| fs::rename(&path, to))?;
    if let Some(dir) = path.parent().filter(|d| *d != data.join("drops")) {
        let _ = fs::remove_dir(dir);
    }
    Ok(json!({ "file": row(&c, &data, id)? }))
}

fn read(app: &App, args: &Value) -> Rpc {
    let (path, _) = place(&app.db()?, &app.env().data, args["id"].as_i64().unwrap_or(0))?;
    let at = args["at"].as_u64().unwrap_or(0);
    let most = args["size"].as_f64().map_or(PIECE_MOST, |n| n as usize).clamp(1, PIECE_MOST);
    let mut file = File::open(path).map_err(|_| user("error.file_missing"))?;
    let size = file.metadata().map_err(failed)?.len();
    let mut bytes = vec![];
    file.seek(SeekFrom::Start(at)).and_then(|_| file.take(most as u64).read_to_end(&mut bytes)).map_err(failed)?;
    let next = at + bytes.len() as u64;
    Ok(json!({ "data": STANDARD.encode(&bytes), "next": next, "done": bytes.is_empty() || next >= size }))
}

fn thumbs(app: &App, args: &Value) -> Rpc {
    let (c, data) = (app.db()?, app.env().data);
    let mut out = Map::new();
    for id in ids(&args["ids"]).into_iter().take(500) {
        let found = db::one(&c, "SELECT path, thumb FROM files WHERE id = ?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)))?;
        let look = match found {
            Some((path, thumb)) if data.join(&path).is_file() => thumb.map_or_else(|| json!({}), |t| json!({ "data": t })),
            _ => json!({ "missing": true }),
        };
        out.insert(id.to_string(), look);
    }
    Ok(json!({ "thumbs": out }))
}

/// Puts a newly brought file in the place of one that is gone, for every post that has it.
fn replace(app: &App, args: &Value) -> Rpc {
    let (id, with) = (args["id"].as_i64().unwrap_or(0), args["with"].as_i64().unwrap_or(0));
    let (mut c, data) = (app.db()?, app.env().data);
    row(&c, &data, id)?;
    place(&c, &data, with)?;
    if id == with {
        return Ok(json!({}));
    }
    let old: String = c.query_row("SELECT path FROM files WHERE id = ?1", [id], |r| r.get(0))?;
    let tx = c.transaction()?;
    tx.execute(
        "UPDATE files SET (name, mime, kind, size, path, thumb, w, h) = (SELECT name, mime, kind, size, path, thumb, w, h FROM files WHERE id = ?2) WHERE id = ?1",
        (id, with),
    )?;
    tx.execute("DELETE FROM files WHERE id = ?1", [with])?;
    tx.commit()?;
    remove(&data, &old);
    Ok(json!({}))
}

pub fn call(app: &App, name: &str, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or(0);
    match name {
        "file.begin" => begin(app, args),
        "file.piece" => piece(app, args),
        "file.end" => end(app, args),
        "file.take" => take(app, args),
        "file.read" => read(app, args),
        "file.thumb" => {
            app.db()?.execute("UPDATE files SET thumb = coalesce(?2, thumb), w = coalesce(?3, w), h = coalesce(?4, h) WHERE id = ?1", (id, thumb_of(&args["thumb"]), side(&args["w"]), side(&args["h"])))?;
            Ok(json!({}))
        }
        "file.thumbs" => thumbs(app, args),
        "file.replace" => replace(app, args),
        _ => Ok(json!({ "file": place(&app.db()?, &app.env().data, id)?.1 })),
    }
}

// ---------- tidying ----------

/// Its own folder goes with it.
fn remove(data: &Path, rel: &str) {
    if let Ok(path) = inside(data, rel) {
        let _ = fs::remove_file(&path);
        if let Some(dir) = path.parent().filter(|d| d.parent() == Some(&data.join("files"))) {
            let _ = fs::remove_dir(dir);
        }
    }
}

/// Every file named by a post or an idea.
fn used(c: &Connection) -> Out<HashSet<i64>> {
    let sql = "SELECT DISTINCT j.value FROM (SELECT files FROM variants UNION ALL SELECT files FROM ideas) t, json_each(t.files) j";
    Ok(db::all(c, sql, [], |r| r.get(0))?.into_iter().collect())
}

/// Clears what is older than `before` and used nowhere.
pub fn sweep(c: &Connection, data: &Path, before: i64) -> Out<usize> {
    let used = used(c)?;
    let old: Vec<(i64, String)> = db::all(c, "SELECT id, path FROM files WHERE created < ?1", [before], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let mut n = 0;
    for (id, path) in old.into_iter().filter(|f| !used.contains(&f.0)) {
        c.execute("DELETE FROM files WHERE id = ?1", [id])?;
        remove(data, &path);
        n += 1;
    }
    let edge = SystemTime::UNIX_EPOCH + Duration::from_millis(before.max(0) as u64);
    for dir in ["tmp", "drops", "out"] {
        for entry in fs::read_dir(data.join(dir)).into_iter().flatten().flatten() {
            if entry.metadata().and_then(|m| m.modified()).is_ok_and(|at| at < edge) {
                let _ = if entry.path().is_dir() { fs::remove_dir_all(entry.path()) } else { fs::remove_file(entry.path()) };
            }
        }
    }
    Ok(n)
}

/// At most once an hour: what nothing used for a day.
pub fn sweep_hourly(app: &App) -> Out<()> {
    static LAST: AtomicI64 = AtomicI64::new(0);
    let now = when::now();
    if now - LAST.load(Ordering::Relaxed) < HOUR {
        return Ok(());
    }
    LAST.store(now, Ordering::Relaxed);
    lock(&app.uploads).retain(|_, u| now - u.at < DAY);
    sweep(&app.db()?, &app.env().data, now - DAY)?;
    Ok(())
}

/// The pictures of the sample that nothing uses any more.
pub fn forget_sample(cx: &Cx) -> Out<()> {
    let used = used(cx)?;
    for (id, path) in db::all(cx, "SELECT id, path FROM files WHERE mime = 'image/svg+xml'", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
        if !used.contains(&id) {
            cx.execute("DELETE FROM files WHERE id = ?1", [id])?;
            remove(&cx.env.data, &path);
        }
    }
    Ok(())
}
