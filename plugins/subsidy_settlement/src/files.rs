//! Evidence files. They are copied into the plugin's data folder under a name of our own; the name they came with is only shown.
use crate::expense::{self, FILES};
use crate::rpc::{Out, bad, ids, pick, user};
use crate::{db, extract, util, xlsx};
use base64::{Engine, engine::general_purpose::STANDARD};
use rusqlite::{Connection, Row, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub const LABELS: [&str; 15] = [
    "approval", "contract", "quote", "statement", "purchase_request", "inspection", "sole_source", "result", "test", "tax_invoice", "receipt", "withholding_receipt", "income_report", "biz_cert", "etc",
];
const BIG: u64 = 50 * 1024 * 1024;
const HOUR: u64 = 3600;
/// Letters of a file shown on the screen.
const SHOWN: usize = 200_000;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct File {
    pub id: i64,
    pub name: String,
    pub size: i64,
    pub label: String,
    pub shared: bool,
    pub links: i64,
    pub sha: String,
    pub path: String,
}

const COLS: &str = "f.id, f.name, f.size, f.label, f.shared, (SELECT count(*) FROM expense_files x WHERE x.file_id = f.id), f.sha256, f.path";

impl File {
    fn of(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(File { id: r.get(0)?, name: r.get(1)?, size: r.get(2)?, label: r.get(3)?, shared: r.get(4)?, links: r.get(5)?, sha: r.get(6)?, path: r.get(7)? })
    }

    pub fn json(&self, disk: Option<&Path>) -> Value {
        json!({ "id": self.id, "name": self.name, "size": self.size, "label": self.label, "shared": self.shared, "links": self.links, "missing_on_disk": disk.is_some_and(|d| !d.join(&self.path).is_file()) })
    }
}

pub fn get(c: &Connection, id: i64) -> Out<Option<(File, i64)>> {
    Ok(db::one(c, &format!("SELECT {COLS}, f.project_id FROM files f WHERE f.id = ?1"), [id], |r| Ok((File::of(r)?, r.get(8)?)))?)
}

fn known(c: &Connection, id: &Value) -> Out<(File, i64)> {
    id.as_i64().map(|id| get(c, id)).transpose()?.flatten().ok_or_else(|| user("error.gone"))
}

/// Files with the expense each is on. `cond` is about the expense `e`.
pub fn linked(c: &Connection, cond: &str, key: i64) -> Out<Vec<(i64, File)>> {
    let sql = format!("SELECT {COLS}, l.expense_id FROM expense_files l JOIN files f ON f.id = l.file_id JOIN expenses e ON e.id = l.expense_id WHERE {cond} ORDER BY l.expense_id, l.rowid");
    Ok(db::all(c, &sql, [key], |r| Ok((r.get(8)?, File::of(r)?)))?)
}

pub fn paths(c: &Connection, project: i64) -> Out<Vec<String>> {
    Ok(db::all(c, "SELECT path FROM files WHERE project_id = ?1", [project], |r| r.get(0))?)
}

pub fn drop_kept(data: &Path, path: &str) {
    if path.starts_with("files/") && !path.contains("..") {
        let _ = fs::remove_file(data.join(path));
    }
}

// ---------- coming in ----------
/// The last part of a name, without what a list or a file system would trip over.
fn shown_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last.chars().filter(|c| !c.is_control()).collect();
    let clean = util::clip(&clean, 200);
    if clean.is_empty() { "file".into() } else { clean }
}

fn sha_of(path: &Path) -> std::io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; 1 << 16];
    loop {
        match file.read(&mut buf)? {
            0 => return Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect()),
            n => hash.update(&buf[..n]),
        }
    }
}

/// `path` is somewhere below `<data>/<dir>` once links are followed.
fn inside(data: &Path, dir: &str, path: &str) -> Option<PathBuf> {
    let root = data.join(dir).canonicalize().ok()?;
    let full = data.join(path).canonicalize().ok()?;
    (full.starts_with(&root) && full.is_file()).then_some(full)
}

/// Moves a file into `files/` and writes it down. Nothing is linked to it yet.
fn keep(c: &Connection, data: &Path, project: i64, from: &Path, name: &str) -> Out<Value> {
    let failed = |e: std::io::Error| {
        eprintln!("file: {e}");
        user("error.file_failed")
    };
    let size = fs::metadata(from).map_err(failed)?.len();
    if size > BIG {
        let _ = fs::remove_file(from);
        return Err(user("error.file_big"));
    }
    let sha = sha_of(from).map_err(failed)?;
    let path = format!("files/{}", util::batch());
    let to = data.join(&path);
    fs::create_dir_all(data.join("files")).map_err(failed)?;
    if fs::rename(from, &to).is_err() {
        fs::copy(from, &to).map_err(failed)?;
        let _ = fs::remove_file(from);
    }
    add(c, project, &shown_name(name), size as i64, &sha, &path, "etc")
}

pub fn add(c: &Connection, project: i64, name: &str, size: i64, sha: &str, path: &str, label: &str) -> Out<Value> {
    let twin = db::one(
        c,
        "SELECT l.expense_id, e.vendor FROM files f JOIN expense_files l ON l.file_id = f.id JOIN expenses e ON e.id = l.expense_id WHERE f.project_id = ?1 AND f.sha256 = ?2 ORDER BY f.id LIMIT 1",
        params![project, sha],
        |r| Ok(json!({ "expense_id": r.get::<_, i64>(0)?, "vendor": r.get::<_, String>(1)? })),
    )?;
    c.execute("INSERT INTO files (project_id, name, size, sha256, path, label, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", params![project, name, size, sha, path, label, util::now_ms()])?;
    Ok(json!({ "id": c.last_insert_rowid(), "name": name, "size": size, "twin": twin }))
}

/// Files the app put into `drops/`. Nothing outside that folder is taken.
pub fn take(c: &Connection, data: &Path, project: i64, items: &Value) -> Out<Value> {
    let mut found = vec![];
    for i in items.as_array().into_iter().flatten() {
        let path = i["path"].as_str().and_then(|p| inside(data, "drops", p)).ok_or_else(|| user("error.file_failed"))?;
        let name = i["name"].as_str().map_or_else(|| path.file_name().unwrap_or_default().to_string_lossy().into_owned(), String::from);
        found.push((path, name));
    }
    let files = found.iter().map(|(path, name)| keep(c, data, project, path, name)).collect::<Out<Vec<_>>>()?;
    Ok(json!({ "files": files }))
}

/// One piece of a file sent by a screen outside the app.
pub fn put(c: &Connection, data: &Path, project: i64, v: &Value) -> Out<Value> {
    let failed = |_| user("error.file_failed");
    let upload = match v["upload"].as_str() {
        Some(u) if !u.is_empty() && u.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') => u.to_string(),
        Some(_) => return Err(user("error.file_failed")),
        None => util::batch(),
    };
    let piece = STANDARD.decode(v["data"].as_str().unwrap_or_default()).map_err(|_| user("error.file_failed"))?;
    let path = data.join("tmp").join(format!("upload-{upload}"));
    fs::create_dir_all(data.join("tmp")).map_err(failed)?;
    if v["upload"].is_string() && !path.is_file() {
        return Err(user("error.file_failed"));
    }
    let mut file = fs::OpenOptions::new().create(true).append(true).open(&path).map_err(failed)?;
    if file.metadata().map_err(failed)?.len() + piece.len() as u64 > BIG {
        let _ = fs::remove_file(&path);
        return Err(user("error.file_big"));
    }
    file.write_all(&piece).map_err(failed)?;
    drop(file);
    if v["done"] != true {
        return Ok(json!({ "upload": upload }));
    }
    Ok(json!({ "file": keep(c, data, project, &path, v["name"].as_str().unwrap_or_default())? }))
}

// ---------- looking and going out ----------
fn on_disk(c: &Connection, data: &Path, id: &Value) -> Out<(File, PathBuf)> {
    let (f, _) = known(c, id)?;
    let path = inside(data, "files", &f.path).ok_or_else(|| user("error.file_missing"))?;
    Ok((f, path))
}

pub fn text_of(c: &Connection, data: &Path, id: &Value) -> Out<(String, String)> {
    let (f, path) = on_disk(c, data, id)?;
    Ok((f.name.clone(), extract::text(&path, &f.name)?))
}

pub fn rows_of(c: &Connection, data: &Path, id: &Value) -> Out<(String, Vec<Vec<String>>)> {
    let (f, path) = on_disk(c, data, id)?;
    Ok((f.name.clone(), extract::rows(&path, &f.name)?))
}

fn image(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

/// What it is goes by its first bytes, so a page that calls itself a picture is not shown as one.
pub fn look(c: &Connection, data: &Path, id: &Value) -> Out<Value> {
    let (f, path) = on_disk(c, data, id)?;
    let bytes = fs::read(&path).map_err(|_| user("error.file_missing"))?;
    let answer = |kind: &str, mime: &str, data: String, text: String| Ok(json!({ "kind": kind, "mime": mime, "data": data, "text": text, "name": f.name }));
    if let Some(mime) = image(&bytes) {
        return answer("image", mime, STANDARD.encode(&bytes), String::new());
    }
    if bytes.starts_with(b"%PDF-") {
        return answer("pdf", "application/pdf", STANDARD.encode(&bytes), String::new());
    }
    match extract::text(&path, &f.name) {
        Ok(text) => answer("text", "text/plain", String::new(), text.chars().take(SHOWN).collect()),
        Err(_) => answer("none", "", String::new(), String::new()),
    }
}

/// A new place below `out/` for a file with this name.
pub fn out_path(data: &Path, name: &str) -> Out<(String, PathBuf)> {
    let dir = format!("out/{}", util::batch());
    fs::create_dir_all(data.join(&dir)).map_err(|_| user("error.storage"))?;
    let file = format!("{dir}/{name}");
    Ok((file.clone(), data.join(file)))
}

pub fn export(c: &Connection, data: &Path, id: &Value) -> Out<Value> {
    let (f, path) = on_disk(c, data, id)?;
    let name = xlsx::safe_name(&f.name);
    let (file, to) = out_path(data, &name)?;
    fs::copy(path, to).map_err(|_| user("error.storage"))?;
    Ok(json!({ "file": file, "name": name }))
}

pub fn data(data: &Path, v: &Value) -> Out<Value> {
    let path = v["file"].as_str().and_then(|p| inside(data, "out", p)).ok_or_else(|| user("error.file_missing"))?;
    let bytes = fs::read(&path).map_err(|_| user("error.file_missing"))?;
    Ok(json!({ "data": STANDARD.encode(bytes), "name": path.file_name().unwrap_or_default().to_string_lossy() }))
}

// ---------- on expenses ----------
/// The files an expense is saved with: `[{id, label, shared}]`.
pub fn chosen(c: &Connection, project: i64, v: &Value, now: &[File]) -> Out<Vec<File>> {
    let mut out: Vec<File> = vec![];
    for (n, x) in v.as_array().into_iter().flatten().enumerate() {
        let (mut f, of) = known(c, &x["id"])?;
        if of != project {
            return Err(user("error.gone"));
        }
        if out.iter().any(|o| o.id == f.id) {
            continue;
        }
        let label = pick(&x["label"], &LABELS, &format!("files.{n}.label"))?;
        if !label.is_empty() {
            f.label = label;
        }
        f.shared = x["shared"].as_bool().unwrap_or(f.shared);
        out.push(f);
    }
    if out.len() > FILES {
        return Err(user("error.file_many@files"));
    }
    // The order is the order they were attached in.
    out.sort_by_key(|f| now.iter().position(|x| x.id == f.id).unwrap_or(usize::MAX));
    Ok(out)
}

pub fn relink(c: &Connection, expense: i64, old: &[File], new: &[File], who: &str) -> Out<()> {
    for f in old.iter().filter(|f| new.iter().all(|x| x.id != f.id)) {
        c.execute("DELETE FROM expense_files WHERE expense_id = ?1 AND file_id = ?2", [expense, f.id])?;
        expense::log(c, expense, who, "file_removed", "files", &f.name, "")?;
    }
    for f in new {
        if old.contains(f) {
            continue;
        }
        c.execute("UPDATE files SET label = ?2, shared = ?3 WHERE id = ?1", params![f.id, f.label, f.shared])?;
        if old.iter().all(|x| x.id != f.id) {
            c.execute("INSERT OR IGNORE INTO expense_files (expense_id, file_id) VALUES (?1, ?2)", [expense, f.id])?;
            expense::log(c, expense, who, "file_added", "files", "", &f.name)?;
        }
    }
    Ok(())
}

/// Changes what a file is and which expenses it is on.
pub fn edit(c: &Connection, v: &Value, who: &str) -> Out<Value> {
    let (f, project) = known(c, &v["id"])?;
    let label = pick(&v["label"], &LABELS, "label")?;
    let label = if label.is_empty() { &f.label } else { &label };
    c.execute("UPDATE files SET label = ?2, shared = ?3 WHERE id = ?1", params![f.id, label, v["shared"].as_bool().unwrap_or(f.shared)])?;
    for id in ids(&v["unlink"]) {
        if c.execute("DELETE FROM expense_files WHERE expense_id = ?1 AND file_id = ?2", [id, f.id])? > 0 {
            expense::log(c, id, who, "file_removed", "files", &f.name, "")?;
            expense::touch(c, id)?;
        }
    }
    for id in ids(&v["link"]) {
        if expense::project_of(c, id)? != Some(project) {
            return Err(user("error.gone"));
        }
        if c.execute("INSERT OR IGNORE INTO expense_files (expense_id, file_id) VALUES (?1, ?2)", [id, f.id])? > 0 {
            if db::count(c, "SELECT count(*) FROM expense_files WHERE expense_id = ?1", [id])? > FILES as i64 {
                return Err(user("error.file_many"));
            }
            expense::log(c, id, who, "file_added", "files", "", &f.name)?;
            expense::touch(c, id)?;
        }
    }
    Ok(json!({}))
}

/// Only a file that no expense is on.
pub fn delete(c: &Connection, data: &Path, id: &Value) -> Out<Value> {
    let (f, _) = known(c, id)?;
    if f.links > 0 {
        return Err(user("error.file_linked"));
    }
    c.execute("DELETE FROM files WHERE id = ?1", [f.id])?;
    drop_kept(data, &f.path);
    Ok(json!({}))
}

pub fn list(c: &Connection, data: &Path, project: i64, only_shared: bool) -> Out<Value> {
    let files = db::all(c, &format!("SELECT {COLS} FROM files f WHERE f.project_id = ?1 AND (f.shared OR NOT ?2) ORDER BY f.id DESC"), params![project, only_shared], File::of)?;
    let links = db::all(
        c,
        "SELECT l.file_id, e.id, e.vendor, v.date FROM expense_files l JOIN files f ON f.id = l.file_id JOIN expenses e ON e.id = l.expense_id JOIN evidences v ON v.id = e.evidence_id WHERE f.project_id = ?1 ORDER BY e.id",
        [project],
        |r| Ok((r.get::<_, i64>(0)?, json!({ "id": r.get::<_, i64>(1)?, "vendor": r.get::<_, String>(2)?, "date": r.get::<_, String>(3)? }))),
    )?;
    let mut by: std::collections::HashMap<i64, Vec<Value>> = Default::default();
    for (file, e) in links {
        by.entry(file).or_default().push(e);
    }
    let items: Vec<Value> = files
        .iter()
        .map(|f| {
            let mut v = f.json(Some(data));
            v["expenses"] = json!(by.remove(&f.id).unwrap_or_default());
            v
        })
        .collect();
    Ok(json!({ "items": items }))
}

/// Attaches the pairs a person agreed to.
pub fn save_pairs(c: &Connection, items: &Value, who: &str) -> Out<Value> {
    let mut n = 0;
    for (i, x) in items.as_array().into_iter().flatten().enumerate() {
        let expense = x["expense_id"].as_i64().ok_or_else(|| bad("choice", &format!("items.{i}.expense_id")))?;
        edit(c, &json!({ "id": x["file_id"], "label": x["label"], "link": [expense] }), who)?;
        n += 1;
    }
    Ok(json!({ "n": n }))
}

// ---------- tidying up ----------
/// When the plugin starts: files no expense is on any more, and what was left in the folders for passing files on. What is
/// younger than an hour may still be put back or attached.
pub fn sweep(c: &Connection, data: &Path) -> Out<()> {
    let old = util::now_ms() - HOUR as i64 * 1000;
    let gone = db::all(c, "DELETE FROM files WHERE NOT shared AND created_at < ?1 AND NOT EXISTS (SELECT 1 FROM expense_files WHERE file_id = files.id) RETURNING path", [old], |r| r.get::<_, String>(0))?;
    for path in gone {
        drop_kept(data, &path);
    }
    let kept: std::collections::HashSet<String> = db::all(c, "SELECT path FROM files", [], |r| r.get(0))?.into_iter().collect();
    let stale = |path: &Path| fs::metadata(path).and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).unwrap_or_default() > Duration::from_secs(HOUR));
    for dir in ["files", "tmp", "drops", "out"] {
        for x in fs::read_dir(data.join(dir)).into_iter().flatten().flatten() {
            let path = x.path();
            if kept.contains(&format!("files/{}", x.file_name().to_string_lossy())) && dir == "files" || !stale(&path) {
                continue;
            }
            let _ = if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
        }
    }
    Ok(())
}
