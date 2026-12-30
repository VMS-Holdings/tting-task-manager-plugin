//! Files kept with a definition, a part or a finished job, below the data folder: `files/<token>/<name>`.
use crate::app::{App, Who};
use crate::db;
use crate::rpc::{Fault, Out, Rpc, s, user};
use crate::store::{self, About};
use base64::{Engine, engine::general_purpose::STANDARD};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

const TOP: u64 = 20 << 20;
const MOST: i64 = 20;
/// The app keeps a chunk of 512 KB.
const CHUNK: usize = 1 << 20;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

fn broken(e: std::io::Error) -> Fault {
    eprintln!("files: {e}");
    user("error.storage")
}

/// A name that is safe on every system: no folders, no signs of a path or a shell, nothing invisible that changes how it reads.
pub fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let hidden = |c: char| c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let clean: String = last.chars().filter(|c| !hidden(*c)).map(|c| if matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') { '_' } else { c }).collect();
    let clean = clean.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let (stem, kind) = clean.rsplit_once('.').filter(|(s, k)| !s.is_empty() && k.len() <= 10).map_or((clean, String::new()), |(s, k)| (s, format!(".{k}")));
    let mut stem = stem.to_string();
    while stem.len() + kind.len() > 200 {
        stem.pop();
    }
    let taken = ["con", "prn", "aux", "nul"].contains(&stem.to_lowercase().as_str()) || (stem.len() == 4 && ["com", "lpt"].iter().any(|p| stem.to_lowercase().starts_with(p)));
    match stem.as_str() {
        "" => format!("file{kind}"),
        _ if taken => format!("_{stem}{kind}"),
        _ => format!("{stem}{kind}"),
    }
}

/// A real file inside the data folder. A link that leads out of it is not.
fn inside(data: &Path, path: &str) -> Option<PathBuf> {
    let given = Path::new(path);
    if path.is_empty() || given.components().any(|c| c == Component::ParentDir) {
        return None;
    }
    let root = fs::canonicalize(data).ok()?;
    let real = fs::canonicalize(root.join(given)).ok()?;
    (real.starts_with(&root) && real.is_file()).then_some(real)
}

fn touch(path: &Path) {
    if let Ok(f) = fs::File::options().write(true).open(path) {
        let _ = f.set_modified(SystemTime::now());
    }
}

fn old(path: &Path) -> bool {
    fs::metadata(path).and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age > DAY))
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect()
}

/// Removes what is older than a day and no longer needed: sheets already handed over, unfinished uploads, and files taken off
/// long enough ago that nobody can undo it.
pub fn sweep(app: &App) {
    let data = app.env().data;
    let remove = |p: &Path| drop(if p.is_dir() { fs::remove_dir_all(p) } else { fs::remove_file(p) });
    for dir in ["out", "tmp", "drops"] {
        entries(&data.join(dir)).iter().filter(|p| old(p)).for_each(|p| remove(p));
    }
    let kept = app.db().and_then(|c| Ok(db::all(&c, "SELECT path FROM files", [], |r| r.get::<_, String>(0))?));
    let Ok(kept) = kept else { return };
    let kept: HashSet<PathBuf> = kept.iter().filter_map(|p| Some(data.join(p).parent()?.to_path_buf())).collect();
    for dir in entries(&data.join("files")).iter().filter(|d| !kept.contains(*d)) {
        if entries(dir).iter().all(|f| old(f)) {
            remove(dir);
        }
    }
}

/// What the file is kept with. `None`: it is gone.
fn owner(c: &Connection, owner: &str, id: i64) -> Out<Option<(&'static str, About)>> {
    let (owner, sql) = match owner {
        "definition" => ("definition", "SELECT p.vessel, p.id, d.sample FROM definitions d JOIN components p ON p.id = d.component WHERE d.id = ?1"),
        "component" => ("component", "SELECT vessel, id, sample FROM components WHERE id = ?1"),
        "completion" => ("completion", "SELECT vessel, component, sample FROM completions WHERE id = ?1"),
        _ => return Err(user("error.gone")),
    };
    let about = db::one(c, sql, [id], |r| Ok(About { target: "file", vessel: r.get(0)?, component: r.get(1)?, sample: r.get(2)?, ..About::default() }))?;
    Ok(about.map(|a| (owner, a)))
}

fn room(c: &Connection, kind: &str, id: i64) -> Out<()> {
    let n = db::count(c, "SELECT count(*) FROM files WHERE owner = ?1 AND owner_id = ?2", (kind, id))?;
    if n >= MOST { Err(user("error.file_many")) } else { Ok(()) }
}

struct File {
    id: Option<i64>,
    name: String,
    size: u64,
    path: String,
}

fn insert(c: &Connection, who: &Who, to: &Value, file: &File) -> Rpc {
    let id = to["id"].as_i64().unwrap_or_default();
    let (kind, about) = owner(c, &s(to, "owner"), id)?.ok_or_else(|| user("error.gone"))?;
    room(c, kind, id)?;
    c.execute("INSERT INTO files (id, owner, owner_id, name, size, path, at) VALUES (?1,?2,?3,?4,?5,?6,?7)", rusqlite::params![file.id, kind, id, file.name, file.size as i64, file.path, store::now()])?;
    let new = c.last_insert_rowid();
    store::log(c, who, &About { id: Some(new), name: file.name.clone(), ..about }, "added", &Value::Null, &json!(file.name))?;
    Ok(json!({ "id": new }))
}

/// Moves a file to its place and saves it. Nothing stays behind when saving fails.
fn keep(app: &App, args: &Value, from: &Path, name: &str, size: u64) -> Rpc {
    let path = format!("files/{}/{name}", store::batch());
    let to = app.env().data.join(&path);
    let dir = to.parent().unwrap_or(&to).to_path_buf();
    fs::create_dir_all(&dir).and_then(|()| fs::copy(from, &to)).map_err(broken)?;
    touch(&to);
    let saved = app.write(args, |c, who| insert(c, who, args, &File { id: None, name: name.into(), size, path }));
    let _ = if saved.is_ok() { fs::remove_file(from) } else { fs::remove_dir_all(&dir) };
    saved
}

pub fn put(app: &App, args: &Value) -> Rpc {
    let size = args["size"].as_u64().ok_or_else(|| user("error.file"))?;
    let at = args["at"].as_u64().unwrap_or(0);
    let data = args["data"].as_str().filter(|d| d.len() <= CHUNK * 4 / 3 + 4).and_then(|d| STANDARD.decode(d).ok()).ok_or_else(|| user("error.file"))?;
    if size > TOP {
        return Err(user("error.file_big"));
    }
    let given = s(args, "token");
    if !given.chars().all(|c| c.is_ascii_hexdigit() || c == '-') || given.is_empty() != (at == 0) {
        return Err(user("error.file"));
    }
    let token = if given.is_empty() {
        let (c, id) = (app.db()?, args["id"].as_i64().unwrap_or_default());
        let (kind, _) = owner(&c, &s(args, "owner"), id)?.ok_or_else(|| user("error.gone"))?;
        room(&c, kind, id)?;
        sweep(app);
        store::batch()
    } else {
        given
    };
    let dir = app.env().data.join("tmp");
    fs::create_dir_all(&dir).map_err(broken)?;
    let part = dir.join(format!("{token}.part"));
    let mut file = fs::File::options().append(true).create(at == 0).open(&part).map_err(|_| user("error.file"))?;
    let end = at + data.len() as u64;
    if file.metadata().map_err(broken)?.len() != at || end > size || (data.is_empty() && size > 0) {
        return Err(user("error.file"));
    }
    file.write_all(&data).map_err(broken)?;
    drop(file);
    if end < size {
        return Ok(json!({ "token": token }));
    }
    keep(app, args, &part, &safe_name(&s(args, "name")), size)
}

/// A file the app laid into the data folder when a person dropped it on the screen.
pub fn dropped(app: &App, path: &str) -> Out<PathBuf> {
    let e = app.env();
    let from = inside(&e.data, path).ok_or_else(|| user("error.file"))?;
    let root = fs::canonicalize(&e.data).map_err(broken)?;
    if ["files", "out"].iter().any(|d| from.starts_with(root.join(d))) || from.parent() == Some(root.as_path()) {
        return Err(user("error.file"));
    }
    if fs::metadata(&from).map_err(broken)?.len() > TOP {
        return Err(user("error.file_big"));
    }
    Ok(from)
}

pub fn add(app: &App, args: &Value) -> Rpc {
    let from = dropped(app, &s(args, "path"))?;
    let size = fs::metadata(&from).map_err(broken)?.len();
    let name = safe_name(&from.file_name().unwrap_or_default().to_string_lossy());
    sweep(app);
    keep(app, args, &from, &name, size)
}

pub fn get(app: &App, args: &Value) -> Rpc {
    let path = db::one(&app.db()?, "SELECT path FROM files WHERE id = ?1", [args["id"].as_i64()], |r| r.get::<_, String>(0))?.ok_or_else(|| user("error.gone"))?;
    inside(&app.env().data, &path).ok_or_else(|| user("error.file"))?;
    Ok(json!({ "file": path }))
}

/// The file itself stays for a day, so it can come back.
pub fn delete(app: &App, args: &Value) -> Rpc {
    let done = app.write(args, |c, who| {
        let sql = "SELECT id, owner, owner_id, name, size, path FROM files WHERE id = ?1";
        let row = |r: &rusqlite::Row| Ok(json!({ "id": r.get::<_, i64>(0)?, "owner": r.get::<_, String>(1)?, "owner_id": r.get::<_, i64>(2)?, "name": r.get::<_, String>(3)?, "size": r.get::<_, i64>(4)?, "path": r.get::<_, String>(5)? }));
        let removed = db::one(c, sql, [args["id"].as_i64()], row)?.ok_or_else(|| user("error.gone"))?;
        c.execute("DELETE FROM files WHERE id = ?1", [args["id"].as_i64()])?;
        let about = owner(c, &s(&removed, "owner"), removed["owner_id"].as_i64().unwrap_or_default())?.map(|o| o.1).unwrap_or(About { target: "file", ..About::default() });
        store::log(c, who, &About { id: removed["id"].as_i64(), name: s(&removed, "name"), ..about }, "deleted", &removed["name"], &Value::Null)?;
        Ok(json!({ "id": removed["id"], "removed": removed }))
    })?;
    touch(&app.env().data.join(s(&done["removed"], "path")));
    Ok(done)
}

pub fn restore(app: &App, args: &Value) -> Rpc {
    let r = &args["removed"];
    let path = s(r, "path");
    let real = inside(&app.env().data, &path).filter(|_| path.starts_with("files/")).ok_or_else(|| user("error.gone"))?;
    let size = fs::metadata(&real).map_err(broken)?.len();
    app.write(args, |c, who| {
        if db::count(c, "SELECT count(*) FROM files WHERE id = ?1 OR path = ?2", (r["id"].as_i64(), &path))? > 0 {
            return Err(user("error.changed"));
        }
        insert(c, who, &json!({ "owner": r["owner"], "id": r["owner_id"] }), &File { id: r["id"].as_i64(), name: safe_name(&s(r, "name")), size, path })
    })
}
