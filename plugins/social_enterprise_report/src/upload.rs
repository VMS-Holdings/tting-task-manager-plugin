//! Files a person picks: they come in parts, wait in `data/uploads`, and are read or kept from there.
use crate::catalog;
use crate::plain;
use crate::store::{self, From};
use base64::Engine;
use plugin_kit::App;
use plugin_kit::db;
use plugin_kit::now_ms;
use plugin_kit::rpc::{Fault, Out, Rpc, s, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::unique;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

const KEEP_TOP: u64 = 50 * 1024 * 1024;
const PART_TOP: usize = 4 * 1024 * 1024;
const DAY: Duration = Duration::from_secs(24 * 3600);
/// Letters a material may have.
pub const TEXT_TOP: usize = 20_000;

fn disk(e: std::io::Error) -> Fault {
    eprintln!("files: {e}");
    user("error.storage")
}

/// 80 letters of Hangul are 240 bytes, and a file name has room for 255.
const NAME_TOP: usize = 80;
/// A name without the parts that would lead somewhere else, short enough for every file system.
pub fn file_name(given: &str) -> String {
    let given = plain::compose(given);
    let name: String = given.rsplit(['/', '\\']).next().unwrap_or_default().chars().map(|c| if c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|') { ' ' } else { c }).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = name.trim_matches(['.', ' ']);
    let (stem, end) = name.rsplit_once('.').filter(|(_, e)| e.chars().count() <= 8).map_or((name, String::new()), |(s, e)| (s, format!(".{e}")));
    let stem: String = stem.chars().take(NAME_TOP).collect();
    if stem.trim().is_empty() { format!("file{end}") } else { format!("{}{end}", stem.trim_end()) }
}

/// The waiting file of a token, its name beside it, and where it grows.
struct Waiting {
    file: PathBuf,
    name: PathBuf,
    grows: PathBuf,
}
fn waiting(app: &App, token: &str) -> Out<Waiting> {
    if token.is_empty() || token.len() > 80 || !token.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err(user("error.file_gone"));
    }
    let dir = app.env().data.join("uploads");
    Ok(Waiting { file: dir.join(token), name: dir.join(format!("{token}.name")), grows: dir.join(format!("{token}.part")) })
}

pub fn part(app: &App, a: &Value) -> Rpc {
    let data = a["data"].as_str().unwrap_or_default();
    if data.len() > PART_TOP {
        return Err(user("error.file_big"));
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| user("error.file_broken"))?;
    let given = s(a, "token");
    let token = if given.is_empty() { unique() } else { given.clone() };
    let w = waiting(app, &token)?;
    if given.is_empty() {
        fs::create_dir_all(app.env().data.join("uploads")).map_err(disk)?;
        fs::write(&w.name, file_name(&s(a, "name"))).map_err(disk)?;
        fs::write(&w.grows, []).map_err(disk)?;
    }
    let mut f = fs::OpenOptions::new().append(true).open(&w.grows).map_err(|_| user("error.file_gone"))?;
    let size = f.metadata().map_err(disk)?.len() + bytes.len() as u64;
    if size > KEEP_TOP {
        drop(f);
        drop_waiting(app, &token);
        return Err(user("error.file_big"));
    }
    f.write_all(&bytes).map_err(disk)?;
    drop(f);
    if a["last"] == true {
        fs::rename(&w.grows, &w.file).map_err(disk)?;
    }
    Ok(json!({ "token": token, "size": size }))
}

/// The name and the bytes of a file to be read, at most 10 MB.
pub fn take(app: &App, token: &str) -> Out<(String, Vec<u8>)> {
    let w = waiting(app, token)?;
    let size = fs::metadata(&w.file).map_err(|_| user("error.file_gone"))?.len();
    if size > plain::FILE_TOP as u64 {
        return Err(user("error.file_big"));
    }
    let name = fs::read_to_string(&w.name).map_err(|_| user("error.file_gone"))?;
    Ok((name, fs::read(&w.file).map_err(|_| user("error.file_gone"))?))
}
/// What was picked is not needed any more.
pub fn drop_waiting(app: &App, token: &str) {
    if let Ok(w) = waiting(app, token) {
        for p in [w.file, w.name, w.grows] {
            let _ = fs::remove_file(p);
        }
    }
}

/// The text of a picked file. The file itself goes: it may hold what is masked before anything is saved.
pub fn text(app: &App, token: &str) -> Rpc {
    let taken = take(app, token);
    drop_waiting(app, token);
    let (name, bytes) = taken?;
    let text = plain::read(&name, &bytes, TEXT_TOP)?;
    if text.trim().is_empty() {
        return Err(user("error.nothing"));
    }
    if text.chars().count() > TEXT_TOP {
        return Err(user("error.too_long"));
    }
    Ok(json!({ "name": name, "text": text }))
}

pub fn attach(app: &App, id: i64, a: &Value) -> Rpc {
    let (doc, token) = (s(a, "doc"), s(a, "token"));
    if !doc.starts_with("doc.") {
        return Err(user("error.no_field"));
    }
    catalog::field(&doc)?;
    store::report(&app.db()?, id)?;
    let w = waiting(app, &token)?;
    let size = fs::metadata(&w.file).map_err(|_| user("error.file_gone"))?.len();
    let name = fs::read_to_string(&w.name).map_err(|_| user("error.file_gone"))?;
    // A folder for each file, so that it keeps its own name.
    let path = format!("files/{id}/{token}/{name}");
    let to = app.env().data.join(&path);
    fs::create_dir_all(to.parent().unwrap_or(&to)).map_err(disk)?;
    fs::copy(&w.file, &to).map_err(disk)?;
    let saved = app.write(|c| {
        c.execute("INSERT INTO files (report, doc, name, size, path, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![id, doc, name, size as i64, path, now_ms()])?;
        let file = c.last_insert_rowid();
        store::set_field(c, id, &doc, None, &json!("ready"), &From::hand())?;
        store::touch(c, id)?;
        Ok(json!({ "file": file }))
    });
    if saved.is_err() {
        forget(app, &json!([path]));
    } else {
        drop_waiting(app, &token);
    }
    saved
}

/// Removes one attached file. A document whose last file goes is no longer ready.
pub fn remove(app: &App, file: i64) -> Rpc {
    let gone = app.write(|c| remove_in(c, file))?;
    forget(app, &gone);
    Ok(Value::Null)
}
/// Takes the file out of the list and gives the paths for `forget`.
pub fn remove_in(c: &Connection, file: i64) -> Rpc {
    let row: Option<(i64, String, String)> = db::one(c, "SELECT report, doc, path FROM files WHERE id = ?1", [file], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let Some((report, doc, path)) = row else { return Ok(json!([])) };
    c.execute("DELETE FROM files WHERE id = ?1", [file])?;
    let left = db::count(c, "SELECT count(*) FROM files WHERE report = ?1 AND doc = ?2", params![report, doc])?;
    if left == 0 && store::book(c, report)?.s(&doc) == "ready" {
        store::set_field(c, report, &doc, None, &json!("todo"), &From::hand())?;
    }
    store::touch(c, report)?;
    Ok(json!([path]))
}

pub fn out(app: &App, file: i64) -> Rpc {
    let row: Option<(String, String)> = db::one(&app.db()?, "SELECT path, name FROM files WHERE id = ?1", [file], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let (path, name) = row.filter(|(p, _)| app.env().data.join(p).is_file()).ok_or_else(|| user("error.file_gone"))?;
    Ok(json!({ "file": path, "name": name }))
}

/// Removes kept files by the paths the storage had for them.
pub fn forget(app: &App, paths: &Value) {
    forget_in(&app.env().data, paths);
}
pub fn forget_in(data: &Path, paths: &Value) {
    for p in paths.as_array().into_iter().flatten().filter_map(Value::as_str) {
        let path = Path::new(p);
        if !path.starts_with("files") || !path.components().all(|c| matches!(c, Component::Normal(_))) { continue }
        let _ = fs::remove_file(data.join(path));
        // The folder of the file and that of the report go when nothing is left in them.
        for up in path.ancestors().skip(1).take(2) {
            let _ = fs::remove_dir(data.join(up));
        }
    }
}

/// Clears what was picked or made more than a day ago, on its own thread.
pub fn tidy(app: &App) {
    let data = app.env().data;
    std::thread::spawn(move || sweep(&data, SystemTime::now()));
}
pub fn sweep(data: &Path, now: SystemTime) {
    for folder in ["uploads", "exports"] {
        for entry in fs::read_dir(data.join(folder)).into_iter().flatten().flatten() {
            let old = entry.metadata().and_then(|m| m.modified()).is_ok_and(|t| now.duration_since(t).is_ok_and(|d| d > DAY));
            if old {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}
