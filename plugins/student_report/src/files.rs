//! Files kept with a report, and files on their way to the downloads.
use crate::app::App;
use crate::rpc::{Out, Rpc, user};
use crate::{db, store};
use base64::Engine;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, SystemTime};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const TOP: u64 = 50 * 1024 * 1024;
const PART_TOP: usize = 2 * 1024 * 1024;
pub const PER_STUDENT: usize = 30;
const NAME_BYTES: usize = 180;
const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 24 * HOUR_MS;

/// A name nobody else has.
pub fn key() -> String {
    use std::sync::atomic::AtomicU64;
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!("{:x}-{:x}-{}", chrono::Utc::now().timestamp_micros(), std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed))
}

fn failed(e: impl std::fmt::Display) -> crate::rpc::Fault {
    eprintln!("files: {e}");
    user("error.storage")
}

/// The name without folders and without what a file system or a ZIP may refuse.
pub fn safe(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    label(last)
}

/// Any text as one file name.
fn label(text: &str) -> String {
    let text: String = text.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) || c.is_control() { '_' } else { c }).collect();
    let text = text.trim().trim_end_matches(['.', ' ']);
    if text.is_empty() || text.chars().all(|c| c == '.') {
        return "file".into();
    }
    let (stem, ext) = split(text);
    let mut stem = stem.to_string();
    while stem.len() + ext.len() > NAME_BYTES && stem.pop().is_some() {}
    format!("{stem}{ext}")
}

/// `a.b.png` → (`a.b`, `.png`)
fn split(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(at) if at > 0 && name.len() - at <= 12 => name.split_at(at),
        _ => (name, ""),
    }
}

fn is_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 64 && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Where a kept copy lies, as the app and the plugin find it in the data folder.
fn place(id: &str, name: &str) -> String {
    format!("files/{id}/{name}")
}

fn find(c: &Connection, id: &str) -> Out<(String, i64)> {
    db::one(c, "SELECT name, size FROM files WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?.ok_or_else(|| user("error.gone"))
}

/// The attachments among `list` that are really kept, as they are kept.
pub fn known(c: &Connection, list: &[Value]) -> Out<Vec<Value>> {
    if list.len() > PER_STUDENT {
        return Err(user("error.attach_many"));
    }
    let mut kept = vec![];
    for id in list.iter().filter_map(|f| f["id"].as_str()) {
        if let Ok((name, size)) = find(c, id) {
            kept.push(json!({ "id": id, "name": name, "size": size }));
        }
    }
    Ok(kept)
}

/// Writes a copy down after `fill` put it in its folder.
fn keep(app: &App, name: &str, fill: impl FnOnce(&Path) -> io::Result<()>) -> Rpc {
    let (id, name) = (key(), safe(name));
    let dir = app.env().data.join("files").join(&id);
    let path = dir.join(&name);
    fs::create_dir_all(&dir).and_then(|()| fill(&path)).map_err(failed)?;
    let size = path.metadata().map_err(failed)?.len() as i64;
    app.db()?.execute("INSERT INTO files (id, name, size, at) VALUES (?1, ?2, ?3, ?4)", (&id, &name, size, store::now()))?;
    Ok(json!({ "id": id, "name": name, "size": size }))
}

fn part(app: &Arc<App>, args: &Value) -> Rpc {
    let key = args["key"].as_str().filter(|k| is_key(k)).ok_or_else(|| user("error.failed"))?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(args["data"].as_str().unwrap_or_default()).map_err(|_| user("error.failed"))?;
    if bytes.len() > PART_TOP {
        return Err(user("error.failed"));
    }
    let dir = app.env().data.join("tmp");
    let path = dir.join(format!("part-{key}"));
    fs::create_dir_all(&dir).map_err(failed)?;
    let mut file = File::options().create(true).append(true).open(&path).map_err(failed)?;
    if file.metadata().map_err(failed)?.len() + bytes.len() as u64 > TOP {
        let _ = fs::remove_file(&path);
        return Err(user("error.attach_big"));
    }
    file.write_all(&bytes).map_err(failed)?;
    drop(file);
    if args["last"] != true {
        return Ok(json!({}));
    }
    let made = keep(app, args["name"].as_str().unwrap_or_default(), |to| fs::rename(&path, to))?;
    sweep_later(app);
    Ok(made)
}

/// A file the app put into the data folder when it was dropped on the screen.
fn take(app: &App, args: &Value) -> Rpc {
    let data = app.env().data.canonicalize().map_err(failed)?;
    let path = data.join(args["path"].as_str().unwrap_or_default()).canonicalize().map_err(|_| user("error.gone"))?;
    let size = path.metadata().map_err(failed)?;
    if !path.starts_with(&data) || !size.is_file() {
        return Err(user("error.failed"));
    }
    if size.len() > TOP {
        return Err(user("error.attach_big"));
    }
    let own = path.file_name().unwrap_or_default().to_string_lossy();
    keep(app, args["name"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or(&own), |to| fs::copy(&path, to).map(|_| ()))
}

/// A new folder under `out/`, and its place in the data folder.
fn out_dir(data: &Path) -> Out<String> {
    let dir = format!("out/{}", key());
    fs::create_dir_all(data.join(&dir)).map_err(failed)?;
    Ok(dir)
}

/// Where an uploaded picture lies. Anything else than a PNG is refused.
fn picture(c: &Connection, data: &Path, id: &str) -> Out<PathBuf> {
    let path = data.join(place(id, &find(c, id)?.0));
    let mut head = [0; 8];
    File::open(&path).and_then(|mut f| f.read_exact(&mut head)).map_err(|_| user("error.failed"))?;
    if head == *b"\x89PNG\r\n\x1a\n" { Ok(path) } else { Err(user("error.failed")) }
}

fn forget(c: &Connection, data: &Path, id: &str) -> Out<()> {
    c.execute("DELETE FROM files WHERE id = ?1", [id])?;
    let _ = fs::remove_dir_all(data.join("files").join(id));
    Ok(())
}

fn out_image(app: &App, args: &Value) -> Rpc {
    let (c, data) = (app.db()?, app.env().data);
    let id = args["id"].as_str().unwrap_or_default();
    let from = picture(&c, &data, id)?;
    let name = label(args["name"].as_str().unwrap_or_default().trim_end_matches(".png"));
    let file = format!("{}/{name}.png", out_dir(&data)?);
    fs::rename(from, data.join(&file)).map_err(failed)?;
    forget(&c, &data, id)?;
    Ok(json!({ "file": file }))
}

/// `name`, or `name (2)` when a folder has it already. Case does not tell two files apart everywhere.
fn unique(used: &mut HashSet<String>, folder: &str, name: &str) -> String {
    let (stem, ext) = split(name);
    let names = std::iter::once(name.to_string()).chain((2..).map(|n| format!("{stem} ({n}){ext}")));
    names.map(|n| format!("{folder}{n}")).find(|n| used.insert(n.to_lowercase())).unwrap_or_default()
}

/// One ZIP with the pictures of every student of a finished report. A student with attachments gets a folder.
fn out_zip(app: &App, args: &Value) -> Rpc {
    let (c, data) = (app.db()?, app.env().data);
    let report = crate::reports::load(&c, args["report_id"].as_i64().unwrap_or(0))?;
    let items = args["items"].as_array().filter(|i| !i.is_empty() && report.done_at.is_some()).ok_or_else(|| user("error.failed"))?;
    let title = label(&report.name);
    let file = format!("{}/{title}.zip", out_dir(&data)?);
    let mut zip = ZipWriter::new(File::create(data.join(&file)).map_err(failed)?);
    let mut used = HashSet::new();
    let mut pictures = vec![];
    for item in items {
        let kid = report.kids.iter().find(|k| k.row == item["row"].as_i64()).ok_or_else(|| user("error.gone"))?;
        let images: Vec<&str> = item["images"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        if images.is_empty() {
            return Err(user("error.failed"));
        }
        let folder = if kid.files.is_empty() { String::new() } else { unique(&mut used, "", &label(&kid.name)) + "/" };
        for (n, id) in images.iter().enumerate() {
            let page = if images.len() > 1 { format!("_{}", n + 1) } else { String::new() };
            let name = unique(&mut used, &folder, &format!("{}{page}.png", label(&format!("{}_{}", report.name, kid.name))));
            pack(&mut zip, &name, &picture(&c, &data, id)?, CompressionMethod::Stored)?;
            pictures.push(id.to_string());
        }
        for f in &kid.files {
            let name = f["name"].as_str().unwrap_or_default();
            pack(&mut zip, &unique(&mut used, &folder, name), &data.join(place(f["id"].as_str().unwrap_or_default(), name)), CompressionMethod::Deflated)?;
        }
    }
    zip.finish().map_err(failed)?;
    for id in pictures {
        forget(&c, &data, &id)?;
    }
    Ok(json!({ "file": file }))
}

fn pack(zip: &mut ZipWriter<File>, name: &str, from: &Path, how: CompressionMethod) -> Out<()> {
    let mut file = File::open(from).map_err(|_| user("error.gone"))?;
    zip.start_file(name, SimpleFileOptions::default().compression_method(how)).map_err(failed)?;
    io::copy(&mut file, zip).map_err(failed)?;
    Ok(())
}

// ---------- tidying ----------

/// Tidies at most once an hour, away from the call that asked.
pub fn sweep_later(app: &Arc<App>) {
    static LAST: AtomicI64 = AtomicI64::new(0);
    let now = store::now();
    if now - LAST.swap(now, Ordering::Relaxed) > HOUR_MS {
        let app = app.clone();
        std::thread::spawn(move || sweep(&app, now));
    }
}

/// Takes away what is a day old at `now` and used nowhere: copies, files that went out, and what was dropped on the screen.
pub fn sweep(app: &App, now: i64) -> Out<()> {
    let (c, data) = (app.db()?, app.env().data);
    let old: Vec<String> = db::all(&c, "SELECT id FROM files WHERE at < ?1", [now - DAY_MS], |r| r.get(0))?;
    let mut lists: Vec<Value> = db::all(&c, "SELECT files FROM report_students WHERE files <> '[]'", [], |r| r.get::<_, String>(0))?.iter().filter_map(|s| serde_json::from_str(s).ok()).collect();
    lists.extend(db::setting(&c, "form")?["students"].as_array().into_iter().flatten().map(|s| s["files"].clone()));
    let used: HashSet<&str> = lists.iter().filter_map(Value::as_array).flatten().filter_map(|f| f["id"].as_str()).collect();
    for id in old.iter().filter(|id| !used.contains(id.as_str())) {
        forget(&c, &data, id)?;
    }
    let day_ago = SystemTime::UNIX_EPOCH + Duration::from_millis((now - DAY_MS).max(0) as u64);
    for dir in ["out", "drops", "tmp"] {
        for entry in fs::read_dir(data.join(dir)).into_iter().flatten().flatten() {
            if entry.metadata().and_then(|m| m.modified()).is_ok_and(|at| at < day_ago) {
                let _ = if entry.path().is_dir() { fs::remove_dir_all(entry.path()) } else { fs::remove_file(entry.path()) };
            }
        }
    }
    Ok(())
}

pub fn call(app: &Arc<App>, name: &str, args: &Value) -> Rpc {
    match name {
        "file.part" => part(app, args),
        "file.take" => take(app, args),
        "file.out" => {
            let id = args["id"].as_str().unwrap_or_default();
            let file = place(id, &find(&app.db()?, id)?.0);
            if app.env().data.join(&file).is_file() { Ok(json!({ "file": file })) } else { Err(user("error.gone")) }
        }
        "out.image" => out_image(app, args),
        _ => out_zip(app, args),
    }
}
