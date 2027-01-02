//! Files kept with items and records, and the files made for a person to take out.
use crate::app::{Cx, Env};
use crate::clock::DAY;
use crate::db;
use crate::rpc::{Out, Rpc, clip, s, user};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

const FILE_TOP: usize = 10 * 1024 * 1024;
const PHOTO_TOP: usize = 3 * 1024 * 1024;
const EXPORTS: &str = "exports";
const DROPS: &str = "drops";

pub fn unpack(b64: &str) -> Option<Vec<u8>> {
    STANDARD.decode(b64.trim()).ok()
}

fn keep(cx: &Cx, name: &str, mime: &str, data: &[u8]) -> Out<i64> {
    cx.c.execute("INSERT INTO files (name, mime, size, data, at) VALUES (?1, ?2, ?3, ?4, ?5)", (name, mime, data.len() as i64, data, cx.now))?;
    Ok(cx.c.last_insert_rowid())
}

/// A file sent as `b64`, or as the `path` where the app put one that was dropped on the window. A dropped file is taken away once read.
pub fn sent(env: &Env, args: &Value, top: usize, big: &str) -> Out<Vec<u8>> {
    let failed = || user("error.file_read");
    let Some(path) = args["path"].as_str() else {
        let b64 = args["b64"].as_str().unwrap_or_default();
        if b64.len() / 4 * 3 > top + 3 {
            return Err(user(big));
        }
        return unpack(b64).ok_or_else(failed).and_then(|d| if d.len() > top { Err(user(big)) } else { Ok(d) });
    };
    // Only the drop folder: the plugin's own database lies beside it and must not be taken for a dropped file.
    let drops = env.data.join(DROPS).canonicalize().map_err(|_| failed())?;
    let path = env.data.join(path).canonicalize().map_err(|_| failed())?;
    if !path.starts_with(&drops) || !path.is_file() {
        return Err(failed());
    }
    if path.metadata().map_err(|_| failed())?.len() > top as u64 {
        return Err(user(big));
    }
    let data = std::fs::read(&path).map_err(|_| failed())?;
    let _ = std::fs::remove_file(&path);
    if let Some(folder) = path.parent().filter(|f| **f != drops) {
        let _ = std::fs::remove_dir(folder);
    }
    Ok(data)
}

/// The name given, or the one in the path.
pub fn sent_name(args: &Value) -> String {
    let name = s(args, "name");
    if name.is_empty() { s(args, "path").rsplit(['/', '\\']).next().unwrap_or_default().to_string() } else { name }
}

pub fn add(cx: &Cx, args: &Value) -> Rpc {
    let data = sent(cx.env, args, FILE_TOP, "bad.file_size")?;
    let name = safe_name(&sent_name(args));
    let mime = clip(args["mime"].as_str().filter(|m| !m.trim().is_empty()).unwrap_or("application/octet-stream"), 100);
    let id = keep(cx, &name, &mime, &data)?;
    Ok(json!({ "id": id, "name": name, "size": data.len(), "mime": mime }))
}

/// A photo sent as a data URL is kept as a file, so that the lists read only its number.
pub fn keep_photo(cx: &Cx, url: &str) -> Out<Result<String, &'static str>> {
    let kinds = ["image/png", "image/jpeg", "image/webp", "image/gif"];
    let Some((mime, b64)) = url.strip_prefix("data:").and_then(|u| u.split_once(";base64,")).filter(|(m, _)| kinds.contains(m)) else { return Ok(Err("bad.photo_kind")) };
    let Some(data) = unpack(b64).filter(|d| !d.is_empty()) else { return Ok(Err("bad.photo_kind")) };
    if data.len() > PHOTO_TOP {
        return Ok(Err("bad.photo_size"));
    }
    let same = db::one(cx.c, "SELECT id FROM files WHERE size = ?1 AND name = 'photo' AND data = ?2", (data.len() as i64, &data), |r| r.get::<_, i64>(0))?;
    let id = match same {
        Some(id) => id,
        None => keep(cx, "photo", mime, &data)?,
    };
    Ok(Ok(format!("f:{id}")))
}

pub fn infos(c: &Connection, ids: &[i64]) -> Out<HashMap<i64, Value>> {
    let rows = db::all(c, "SELECT id, name, size, mime FROM files WHERE id IN (SELECT value FROM json_each(?1))", [json!(ids).to_string()], |r| {
        let id: i64 = r.get(0)?;
        Ok((id, json!({ "id": id, "name": r.get::<_, String>(1)?, "size": r.get::<_, i64>(2)?, "mime": r.get::<_, String>(3)? })))
    })?;
    Ok(rows.into_iter().collect())
}

pub fn info(c: &Connection, id: i64) -> Out<Option<Value>> {
    Ok(infos(c, &[id])?.remove(&id))
}

/// In the order of `ids`.
pub fn listed(c: &Connection, ids: &[i64]) -> Out<Vec<Value>> {
    let mut all = infos(c, ids)?;
    Ok(ids.iter().filter_map(|id| all.remove(id)).collect())
}

fn load(c: &Connection, id: i64) -> Out<(String, String, Vec<u8>)> {
    db::one(c, "SELECT name, mime, data FROM files WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.ok_or_else(|| user("error.gone"))
}

pub fn data_url(c: &Connection, id: i64) -> Out<String> {
    let (_, mime, data) = load(c, id)?;
    Ok(format!("data:{mime};base64,{}", STANDARD.encode(data)))
}

pub fn data(cx: &Cx, args: &Value) -> Rpc {
    let (name, mime, data) = load(cx.c, args["id"].as_i64().unwrap_or_default())?;
    Ok(json!({ "name": name, "mime": mime, "b64": STANDARD.encode(data) }))
}

pub fn take_out(cx: &Cx, args: &Value) -> Rpc {
    let (name, _, data) = load(cx.c, args["id"].as_i64().unwrap_or_default())?;
    export(cx.env, &name, &data)
}

/// A name that every system can keep, without folders.
fn safe_name(name: &str) -> String {
    let bad = |c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c);
    let name: String = name.chars().map(|c| if bad(c) { '_' } else { c }).collect();
    let name = name.trim().trim_start_matches('.');
    let (stem, end) = name.rsplit_once('.').filter(|(s, e)| !s.is_empty() && e.len() <= 10).map_or((name, String::new()), |(s, e)| (s, format!(".{e}")));
    let mut stem = clip(stem, 100);
    while stem.len() > 200 {
        stem.pop();
    }
    if stem.is_empty() { format!("file{end}") } else { format!("{stem}{end}") }
}

/// Writes a file for a person into the data folder, each in a folder of its own so that the name stays as it is.
pub fn export(env: &Env, name: &str, data: &[u8]) -> Rpc {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let name = safe_name(name);
    let folder = format!("{EXPORTS}/{}-{}", crate::clock::now(), SEQ.fetch_add(1, Ordering::Relaxed));
    let write = || {
        std::fs::create_dir_all(env.data.join(&folder))?;
        std::fs::write(env.data.join(&folder).join(&name), data)
    };
    write().map_err(|e: std::io::Error| {
        eprintln!("export: {e}");
        user("error.storage")
    })?;
    Ok(json!({ "file": format!("{folder}/{name}"), "name": name }))
}

/// Takes away what was made for a person, and files that nothing refers to, after a day.
pub fn sweep(cx: &Cx) -> Out<usize> {
    for e in std::fs::read_dir(cx.env.data.join(EXPORTS)).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.split('-').next().and_then(|t| t.parse::<i64>().ok()).is_some_and(|t| t < cx.now - DAY) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    let sql = "DELETE FROM files WHERE at < ?1 AND id NOT IN (
        SELECT file_id FROM tx_files
        UNION SELECT CAST(substr(photo, 3) AS INTEGER) FROM items WHERE photo LIKE 'f:%'
        UNION SELECT CAST(v.value AS INTEGER) FROM item_values v JOIN attrs a ON a.id = v.attr_id WHERE a.kind = 'file'
        UNION SELECT f.value FROM drafts, json_each(drafts.files) f
        UNION SELECT f.value FROM tx_versions t, json_each(t.body, '$.files') f)";
    Ok(cx.c.execute(sql, [cx.now - DAY])?)
}
