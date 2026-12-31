//! Photos, manuals and other files of a record. They lie in `files/` of the data folder under a name of their own; a row may share
//! its file with another row, so a file goes only when no row points to it.
use crate::common::{Cx, DAY, ids};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::{Row, params};
use plugin_kit::serde_json::{Value, from_str, json};
use plugin_kit::{Env, db, rusqlite};
use qrcode::{Color, QrCode};
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

const BIGGEST: u64 = 20 * 1024 * 1024;
const PIECE: usize = 1024 * 1024 * 3 / 2;
const MOST: usize = 20;
const PAGES: usize = 200;
const KINDS: &[(&str, &str)] = &[
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("webp", "image/webp"),
    ("pdf", "application/pdf"),
    ("txt", "text/plain"),
    ("md", "text/plain"),
    ("csv", "text/csv"),
    ("tsv", "text/csv"),
    ("xlsx", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
    ("xls", "application/vnd.ms-excel"),
    ("docx", "application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
    ("doc", "application/msword"),
];

fn folder(env: &Env, name: &str) -> PathBuf {
    env.data.join(name)
}

fn disk(e: std::io::Error) -> plugin_kit::rpc::Fault {
    eprintln!("file: {e}");
    user("error.storage")
}

/// Letters no file system takes, and a name that is not too long.
pub fn safe(name: &str) -> String {
    let clean: String = name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = clean.trim_start_matches(['.', ' ']);
    let (stem, end) = clean.rsplit_once('.').unwrap_or((clean, ""));
    let stem: String = stem.chars().take(80).collect();
    match (stem.is_empty(), end.is_empty()) {
        (true, _) => "file".into(),
        (_, true) => stem,
        _ => format!("{stem}.{end}"),
    }
}

/// Only what `plugin_kit::unique` makes: a path from outside must not leave the folder.
fn token(v: &Value) -> Option<&str> {
    v.as_str().filter(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
}

pub fn put(x: &Cx, a: &Value) -> Rpc {
    let name = safe(&s(a, "name"));
    let end = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    let mime = KINDS.iter().find(|(e, _)| *e == end).map(|(_, m)| *m).ok_or_else(|| user("error.file_kind"))?;
    let up = match token(&a["up"]) {
        Some(t) => t.to_string(),
        None => plugin_kit::unique(),
    };
    let data = STANDARD.decode(a["data"].as_str().unwrap_or_default()).map_err(|_| user("error.file_broken"))?;
    let half = folder(x.env, "tmp").join(&up);
    std::fs::create_dir_all(folder(x.env, "tmp")).map_err(disk)?;
    let mut file = std::fs::File::options().create(true).append(true).open(&half).map_err(disk)?;
    file.write_all(&data).map_err(disk)?;
    let size = file.metadata().map_err(disk)?.len();
    drop(file);
    if size > BIGGEST {
        let _ = std::fs::remove_file(&half);
        return Err(user("error.file_big"));
    }
    if a["done"] != true {
        return Ok(json!({ "up": up }));
    }
    std::fs::create_dir_all(folder(x.env, "files")).map_err(disk)?;
    let kept = folder(x.env, "files").join(&up);
    std::fs::rename(&half, &kept).map_err(disk)?;
    let pages = if mime == "application/pdf" { Some(read_pdf(std::fs::read(&kept).map_err(disk)?)) } else { None };
    let readable = pages.as_ref().map(|p| p.iter().any(|t| t.chars().filter(|c| c.is_alphanumeric()).count() > 20));
    let thumb = a["thumb"].as_str().filter(|t| t.starts_with("data:image/") && t.len() < 400_000);
    x.c.execute(
        "INSERT INTO files (name, mime, size, path, thumb, pages, readable, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![name, mime, size as i64, up, thumb, pages.map(|p| json!(p).to_string()), readable, x.now],
    )?;
    let file = db::one(x.c, &format!("{ROW} WHERE id = ?1"), [x.c.last_insert_rowid()], one)?;
    Ok(json!({ "file": file.map(|f| f.1) }))
}

/// The words of each page. A broken PDF can stop the reader or keep it busy for ever, so it works on a thread of its own.
fn read_pdf(bytes: Vec<u8>) -> Vec<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let read = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem_by_pages(&bytes).unwrap_or_default());
        let _ = tx.send(read.unwrap_or_default());
    });
    let pages = rx.recv_timeout(Duration::from_secs(20)).unwrap_or_default();
    pages.into_iter().take(PAGES).map(|p| p.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(20_000).collect()).collect()
}

const ROW: &str = "SELECT id, name, mime, size, thumb, readable, of_id FROM files";

fn one(r: &Row<'_>) -> rusqlite::Result<(Option<i64>, Value)> {
    let readable: Option<bool> = r.get(5)?;
    let mut f = json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "mime": r.get::<_, String>(2)?, "size": r.get::<_, i64>(3)?, "thumb": r.get::<_, Option<String>>(4)? });
    if let Some(readable) = readable {
        f["readable"] = json!(readable);
    }
    Ok((r.get(6)?, f))
}

pub fn get(x: &Cx, a: &Value) -> Rpc {
    let id = crate::common::id(a, "id")?;
    let found = db::one(x.c, "SELECT name, mime, size, path FROM files WHERE id = ?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?)))?;
    let (name, mime, size, path) = found.ok_or_else(|| user("error.gone"))?;
    let bytes = std::fs::read(folder(x.env, "files").join(path)).map_err(|_| user("error.gone"))?;
    if a["save"] == true {
        return give(x.env, &[(name, bytes)]);
    }
    let from = (a["from"].as_u64().unwrap_or(0) as usize).min(bytes.len());
    let to = (from + PIECE).min(bytes.len());
    Ok(json!({ "data": STANDARD.encode(&bytes[from..to]), "next": (to < bytes.len()).then_some(to), "name": name, "mime": mime, "size": size }))
}

/// Writes files where the app can take them into Downloads.
pub fn give(env: &Env, files: &[(String, Vec<u8>)]) -> Rpc {
    let (mut paths, mut names) = (vec![], vec![]);
    for (name, bytes) in files {
        let place = format!("out/{}", plugin_kit::unique());
        let name = safe(name);
        std::fs::create_dir_all(folder(env, &place)).map_err(disk)?;
        std::fs::write(folder(env, &place).join(&name), bytes).map_err(disk)?;
        paths.push(format!("{place}/{name}"));
        names.push(name);
    }
    Ok(json!({ "files": paths, "names": names }))
}

/// The bytes of a file and its name.
pub fn bytes(x: &Cx, id: i64) -> Out<(String, Vec<u8>)> {
    let found = db::one(x.c, "SELECT name, path FROM files WHERE id = ?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let (name, path) = found.ok_or_else(|| user("error.gone"))?;
    Ok((name, std::fs::read(folder(x.env, "files").join(path)).map_err(|_| user("error.gone"))?))
}

/// The files of a record as the `F` of the contract.
pub fn of(x: &Cx, kind: &str, id: i64) -> Out<Value> {
    let rows = db::all(x.c, &format!("{ROW} WHERE kind = ?1 AND of_id = ?2 ORDER BY seq, id"), params![kind, id], one)?;
    Ok(rows.into_iter().map(|(_, f)| f).collect())
}

/// Makes `files` (a JSON array of ids) the files of a record and lets go of the others. Does nothing when it is null. A file another
/// record holds is shared: both keep it.
pub fn attach(x: &Cx, kind: &str, id: i64, files: &Value) -> Out<()> {
    if files.is_null() {
        return Ok(());
    }
    let wanted = ids(files);
    if wanted.len() > MOST {
        return Err(user("bad.files"));
    }
    let mut kept = vec![];
    for (seq, file) in wanted.iter().enumerate() {
        let owner = db::one(x.c, "SELECT kind, of_id FROM files WHERE id = ?1", [file], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<i64>>(1)?)))?;
        let Some((of_kind, of_id)) = owner else { continue };
        if of_id.is_some() && (of_kind.as_deref(), of_id) != (Some(kind), Some(id)) {
            x.c.execute(
                "INSERT INTO files (kind, of_id, name, mime, size, path, thumb, pages, readable, seq, created) SELECT ?1, ?2, name, mime, size, path, thumb, pages, readable, ?3, created FROM files WHERE id = ?4",
                params![kind, id, seq as i64, file],
            )?;
            kept.push(x.c.last_insert_rowid());
        } else {
            x.c.execute("UPDATE files SET kind = ?1, of_id = ?2, seq = ?3 WHERE id = ?4", params![kind, id, seq as i64, file])?;
            kept.push(*file);
        }
    }
    x.c.execute("DELETE FROM files WHERE kind = ?1 AND of_id = ?2 AND id NOT IN (SELECT value FROM json_each(?3))", params![kind, id, json!(kept).to_string()])?;
    Ok(())
}

/// The small picture of the first picture of each record of `kind`.
pub fn thumbs(x: &Cx, kind: &str) -> Out<HashMap<i64, String>> {
    let sql = "SELECT of_id, thumb FROM files WHERE kind = ?1 AND thumb IS NOT NULL AND of_id IS NOT NULL ORDER BY seq DESC, id DESC";
    Ok(db::all(x.c, sql, [kind], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect())
}

/// Pages of the manuals of an asset: (file id, file name, page from 1, words).
pub fn manual_pages(x: &Cx, asset: i64) -> Out<Vec<(i64, String, usize, String)>> {
    let sql = "SELECT id, name, pages FROM files WHERE kind = 'asset' AND of_id = ?1 AND readable = 1";
    let files = db::all(x.c, sql, [asset], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
    Ok(files.into_iter().flat_map(|(id, name, pages)| from_str::<Vec<String>>(&pages).unwrap_or_default().into_iter().enumerate().map(move |(n, words)| (id, name.clone(), n + 1, words))).collect())
}

/// Files given up in a form a week ago, files no row points to, and what was handed over yesterday.
pub fn sweep(x: &Cx) -> Out<()> {
    x.c.execute("DELETE FROM files WHERE of_id IS NULL AND created < ?1", [x.now - 7 * DAY])?;
    let kept: Vec<String> = db::all(x.c, "SELECT path FROM files", [], |r| r.get(0))?;
    for place in ["files", "tmp", "out"] {
        for f in std::fs::read_dir(folder(x.env, place)).into_iter().flatten().flatten() {
            let old = f.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() > 86_400));
            if old && !f.file_name().to_str().is_some_and(|n| kept.iter().any(|k| k == n)) {
                let _ = if place == "out" { std::fs::remove_dir_all(f.path()) } else { std::fs::remove_file(f.path()) };
            }
        }
    }
    Ok(())
}

/// The dark squares of the QR sign of `text`, row by row, without the white edge.
pub fn squares(text: &str) -> Vec<Vec<bool>> {
    let Ok(code) = QrCode::new(text) else { return vec![] };
    code.to_colors().chunks(code.width()).map(|row| row.iter().map(|c| *c == Color::Dark).collect()).collect()
}

/// An SVG with the QR sign of `text` and the white edge scanners need.
pub fn qr(text: &str) -> String {
    let rows = squares(text);
    if text.is_empty() || rows.is_empty() {
        return String::new();
    }
    let size = rows.len() + 8;
    let dark = rows.iter().enumerate().flat_map(|(y, row)| row.iter().enumerate().filter(|(_, on)| **on).map(move |(x, _)| format!("M{} {}h1v1h-1z", x + 4, y + 4)));
    format!("<svg viewBox=\"0 0 {size} {size}\" shape-rendering=\"crispEdges\"><path fill=\"#fff\" d=\"M0 0h{size}v{size}H0z\"/><path fill=\"#000\" d=\"{}\"/></svg>", dark.collect::<String>())
}
