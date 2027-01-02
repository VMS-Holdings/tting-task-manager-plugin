//! Files in the plugin's data folder: what is sent in pieces (`tmp/`), what is kept with a charter (`files/`) and what is handed over
//! (`tmp/export/`). A name a person gave is only ever shown, never a path.
use crate::doc::NAME;
use crate::store;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use plugin_kit::rpc::{Out, Rpc, lock, s, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, Env, db, now_ms, unique};
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

pub const TOP: u64 = 20 * 1024 * 1024;
const MOST: i64 = 30;
const PIECE: usize = 1_400_000;
const OLD: Duration = Duration::from_secs(24 * 3600);
/// Bytes of a name. File systems take 255.
const NAME_BYTES: usize = 200;

/// Held while a file is taken in, so that the sweep does not see it before its row is there.
static TAKING: Mutex<()> = Mutex::new(());

fn folder(env: &Env, name: &str) -> Out<PathBuf> {
    let dir = env.data.join(name);
    std::fs::create_dir_all(&dir).map_err(|e| failed(&e))?;
    Ok(dir)
}

fn failed(e: &std::io::Error) -> plugin_kit::rpc::Fault {
    eprintln!("file: {e}");
    user("error.storage")
}

/// A name every file system takes, with its ending.
pub fn clean(name: &str) -> String {
    let kept: String = name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c }).collect();
    let kept = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    let kept = kept.trim_matches(['.', ' ']);
    if kept.is_empty() {
        return "file".into();
    }
    let (stem, ending) = kept.rsplit_once('.').filter(|(_, e)| e.len() <= 10).map_or((kept, String::new()), |(a, e)| (a, format!(".{e}")));
    let mut stem: String = stem.chars().take(NAME).collect();
    while stem.len() + ending.len() > NAME_BYTES {
        stem.pop();
    }
    format!("{}{ending}", stem.trim_end())
}

fn kind(name: &str, url: bool) -> &'static str {
    let ending = name.rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).unwrap_or_default();
    match ending.as_str() {
        _ if url => "link",
        "pdf" => "pdf",
        "doc" | "docx" | "hwp" | "hwpx" | "odt" | "rtf" => "doc",
        "xls" | "xlsx" | "csv" | "ods" => "sheet",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" | "tif" | "tiff" | "bmp" => "image",
        "txt" | "md" | "eml" => "text",
        _ => "other",
    }
}

// ---------- sent in pieces ----------
fn part(env: &Env, token: &str) -> Out<PathBuf> {
    let plain = !token.is_empty() && token.len() <= 80 && token.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if plain { Ok(folder(env, "tmp")?.join(token)) } else { Err(user("error.file_gone")) }
}

pub fn put(env: &Env, args: &Value) -> Rpc {
    if !s(args, "path").is_empty() {
        return dropped(env, args);
    }
    let given = args["data"].as_str().unwrap_or_default();
    if given.len() > PIECE {
        return Err(user("error.file_big"));
    }
    let data = STANDARD.decode(given).map_err(|_| user("error.failed"))?;
    let first = s(args, "token").is_empty();
    let token = if first { format!("t-{}", unique().to_ascii_lowercase().replace(|c: char| !c.is_ascii_alphanumeric(), "-")) } else { s(args, "token") };
    let path = part(env, &token)?;
    if first {
        std::fs::write(path.with_extension("name"), clean(&s(args, "name"))).map_err(|e| failed(&e))?;
    } else if !path.is_file() {
        return Err(user("error.file_gone"));
    }
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path).map_err(|e| failed(&e))?;
    let size = file.metadata().map_err(|e| failed(&e))?.len() + data.len() as u64;
    if size > TOP {
        drop(file);
        drop_part(&path);
        return Err(user("error.file_big"));
    }
    file.write_all(&data).map_err(|e| failed(&e))?;
    Ok(json!({ "token": token, "size": size }))
}

/// A file the person dropped on the window: the app has put it in the data folder and names the place. Nothing outside is taken.
fn dropped(env: &Env, args: &Value) -> Rpc {
    let gone = |_| user("error.file_gone");
    let from = Path::new(&s(args, "path")).canonicalize().map_err(gone)?;
    let inside = from.starts_with(env.data.canonicalize().map_err(gone)?);
    let own = [folder(env, "files")?, folder(env, "tmp")?].iter().filter_map(|f| f.canonicalize().ok()).any(|f| from.starts_with(f));
    if !inside || own || !from.is_file() || env.db.canonicalize().is_ok_and(|db| db == from) {
        return Err(user("error.file_gone"));
    }
    let size = from.metadata().map_err(gone)?.len();
    if size > TOP {
        return Err(user("error.file_big"));
    }
    let token = format!("t-{}", unique().to_ascii_lowercase().replace(|c: char| !c.is_ascii_alphanumeric(), "-"));
    let path = part(env, &token)?;
    std::fs::copy(&from, &path).map_err(|e| failed(&e))?;
    std::fs::write(path.with_extension("name"), clean(&s(args, "name"))).map_err(|e| failed(&e))?;
    let _ = std::fs::remove_file(&from);
    Ok(json!({ "token": token, "size": size }))
}

fn drop_part(path: &Path) {
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_file(path.with_extension("name"));
}

/// Name and bytes of what was sent. It stays for a day, as it may be read and attached.
pub fn sent(env: &Env, token: &str) -> Out<(String, Vec<u8>)> {
    let path = part(env, token)?;
    let bytes = std::fs::read(&path).map_err(|_| user("error.file_gone"))?;
    Ok((std::fs::read_to_string(path.with_extension("name")).unwrap_or_default(), bytes))
}

// ---------- kept with a charter ----------
struct Kept {
    id: i64,
    contract: i64,
    name: String,
    path: Option<String>,
}

fn need(c: &Connection, id: i64) -> Out<Kept> {
    db::one(c, "SELECT id, contract, name, path FROM files WHERE id = ?1", [id], |r| Ok(Kept { id: r.get(0)?, contract: r.get(1)?, name: r.get(2)?, path: r.get(3)? }))?.ok_or_else(|| user("error.file_gone"))
}

pub fn of(c: &Connection, contract: i64) -> Out<Vec<Value>> {
    Ok(db::all(c, "SELECT id, name, size, url, at FROM files WHERE contract = ?1 ORDER BY id", [contract], |r| {
        let (name, url) = (r.get::<_, String>(1)?, r.get::<_, Option<String>>(3)?);
        Ok(json!({ "id": r.get::<_, i64>(0)?, "kind": kind(&name, url.is_some()), "name": name, "size": r.get::<_, i64>(2)?, "url": url, "at": r.get::<_, i64>(4)? }))
    })?)
}

fn room(c: &Connection, contract: i64) -> Out<()> {
    store::alive(c, contract)?;
    if db::count(c, "SELECT count(*) FROM files WHERE contract = ?1", [contract])? >= MOST { Err(user("error.limit_files")) } else { Ok(()) }
}

fn changed(c: &Connection, contract: i64) -> Rpc {
    c.execute("UPDATE contracts SET changed = ?2 WHERE id = ?1", params![contract, now_ms()])?;
    db::bump(c)?;
    crate::view::of(c, contract)
}

/// Only the web, so that a link never opens something on the computer.
fn address(url: &str) -> Out<String> {
    let url = url.trim();
    let web = ["https://", "http://"].iter().any(|p| url.get(..p.len()).is_some_and(|h| h.eq_ignore_ascii_case(p)) && url.len() > p.len());
    if web && url.len() <= 2_000 && !url.contains(|c: char| c.is_whitespace() || c.is_control()) { Ok(url.into()) } else { Err(user("error.address")) }
}

pub fn link(c: &Connection, contract: i64, url: &str, name: &str) -> Rpc {
    room(c, contract)?;
    let url = address(url)?;
    let name = if name.trim().is_empty() { url.chars().take(NAME).collect() } else { shown(name)? };
    c.execute("INSERT INTO files (contract, name, url, at) VALUES (?1, ?2, ?3, ?4)", params![contract, name, url, now_ms()])?;
    changed(c, contract)
}

fn shown(name: &str) -> Out<String> {
    let name: String = name.trim().chars().filter(|c| !c.is_control()).take(NAME).collect();
    if name.is_empty() { Err(user("error.name")) } else { Ok(name) }
}

pub fn add(app: &App, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or(0);
    if !s(args, "url").is_empty() || args["token"].is_null() {
        return app.write(|c| link(c, id, &s(args, "url"), &s(args, "name")));
    }
    let _taking = lock(&TAKING);
    let env = app.env();
    let from = part(&env, &s(args, "token"))?;
    let size = from.metadata().map_err(|_| user("error.file_gone"))?.len();
    let given = std::fs::read_to_string(from.with_extension("name")).unwrap_or_default();
    let name = clean(if s(args, "name").is_empty() { &given } else { args["name"].as_str().unwrap_or_default() });
    let own = unique();
    let to = folder(&env, "files")?.join(&own);
    std::fs::copy(&from, &to).map_err(|e| failed(&e))?;
    let added = app.write(|c| {
        room(c, id)?;
        c.execute("INSERT INTO files (contract, name, size, path, at) VALUES (?1, ?2, ?3, ?4, ?5)", params![id, name, size as i64, own, now_ms()])?;
        changed(c, id)
    });
    if added.is_ok() {
        drop_part(&from);
    } else {
        let _ = std::fs::remove_file(&to);
    }
    added
}

pub fn rename(c: &Connection, file: i64, name: &str) -> Rpc {
    let f = need(c, file)?;
    let url = f.path.is_none();
    c.execute("UPDATE files SET name = ?2 WHERE id = ?1", params![f.id, if url { shown(name)? } else { clean(&shown(name)?) }])?;
    changed(c, f.contract)
}

/// Removes the row. `sweep` takes the file away once that is stored.
pub fn delete(c: &Connection, file: i64) -> Rpc {
    let f = need(c, file)?;
    c.execute("DELETE FROM files WHERE id = ?1", [f.id])?;
    changed(c, f.contract)
}

/// The charter a file belongs to, and its name.
pub fn about(c: &Connection, file: i64) -> Out<(i64, String)> {
    need(c, file).map(|f| (f.contract, f.name))
}

pub fn out(app: &App, file: i64) -> Rpc {
    let f = need(&app.db()?, file)?;
    let path = f.path.ok_or_else(|| user("error.file_gone"))?;
    let env = app.env();
    let bytes = std::fs::read(env.data.join("files").join(path)).map_err(|_| user("error.file_gone"))?;
    export(&env, &f.name, &bytes)
}

/// Puts a file where the app takes it from. Every one has a folder of its own, so that it keeps its name.
pub fn export(env: &Env, name: &str, bytes: &[u8]) -> Rpc {
    let (own, name) = (unique(), clean(name));
    let dir = folder(env, "tmp/export")?.join(&own);
    std::fs::create_dir_all(&dir).map_err(|e| failed(&e))?;
    std::fs::write(dir.join(&name), bytes).map_err(|e| failed(&e))?;
    Ok(json!({ "file": format!("tmp/export/{own}/{name}"), "name": name }))
}

/// Removes files no charter has any longer, and what was sent or handed over more than a day ago.
pub fn sweep(app: &App) {
    let _taking = lock(&TAKING);
    let env = app.env();
    let Ok(rows) = app.db().and_then(|c| Ok(db::all(&c, "SELECT path FROM files WHERE path IS NOT NULL", [], |r| r.get::<_, String>(0))?)) else { return };
    let rows: HashSet<String> = rows.into_iter().collect();
    let each = |dir: &str, work: &dyn Fn(&Path, &str)| {
        for e in std::fs::read_dir(env.data.join(dir)).into_iter().flatten().flatten() {
            work(&e.path(), &e.file_name().to_string_lossy());
        }
    };
    let old = |p: &Path| p.metadata().and_then(|m| m.modified()).is_ok_and(|at| SystemTime::now().duration_since(at).is_ok_and(|d| d > OLD));
    each("files", &|p, name| {
        if p.is_file() && !rows.contains(name) {
            let _ = std::fs::remove_file(p);
        }
    });
    each("tmp", &|p, _| {
        if p.is_file() && old(p) {
            let _ = std::fs::remove_file(p);
        }
    });
    each("tmp/export", &|p, _| {
        if p.is_dir() && old(p) {
            let _ = std::fs::remove_dir_all(p);
        }
    });
}
