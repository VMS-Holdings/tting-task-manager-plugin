//! Copies of files the person put on a record or an activity: `files/` of the data folder, under names of the plugin's own.
use super::text::filled;
use super::work::{Table::Files, bind};
use super::{Res, Work, act_change, id_of, ids_of, int, stop, trash as bin};
use crate::cx::Cx;
use plugin_kit::db;
use plugin_kit::rpc::{Out, s, user};
use plugin_kit::rusqlite::{self, Connection};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const TOP: i64 = 20 * 1024 * 1024;
const PART: usize = 1024 * 1024;
const MOST_PARTS: i64 = 1_000;
const EACH: i64 = 50;
/// Pieces of an upload and copies on their way out are of no use after this.
const PASSING: Duration = Duration::from_secs(86_400);

const COLUMNS: &str = "id, name, size, at";

fn file(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "size": r.get::<_, i64>(2)?, "at": r.get::<_, i64>(3)? }))
}

fn disk(e: std::io::Error) -> plugin_kit::rpc::Fault {
    eprintln!("files: {e}");
    user("error.storage")
}

/// On the record itself and on its activities.
const OF_RECORD: &str = "deleted_at IS NULL AND (record = ?1 OR activity IN (SELECT l.activity FROM activity_links l JOIN activities a ON a.id = l.activity WHERE l.record = ?1 AND a.deleted_at IS NULL))";

pub fn of_record(c: &Connection, id: i64) -> Out<Vec<Value>> {
    Ok(db::all(c, &format!("SELECT {COLUMNS} FROM files WHERE {OF_RECORD} ORDER BY at DESC, id DESC"), [id], file)?)
}

pub fn of_activities(c: &Connection, list: &str) -> Out<HashMap<i64, Vec<Value>>> {
    let sql = format!("SELECT {COLUMNS}, activity FROM files WHERE deleted_at IS NULL AND activity IN (SELECT value FROM json_each(?1)) ORDER BY id");
    let mut out: HashMap<i64, Vec<Value>> = HashMap::new();
    for (id, f) in db::all(c, &sql, [list], |r| Ok((r.get::<_, i64>(4)?, file(r)?)))? {
        out.entry(id).or_default().push(f);
    }
    Ok(out)
}

/// The last part of a path without what a file name cannot hold on some system.
fn plain_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).take(150).collect();
    filled(clean.trim_start_matches('.').trim_end_matches(['.', ' '])).unwrap_or_else(|| "file".into())
}

/// The record or the activity a new file goes to, with room for one more.
fn owner(w: &Work, a: &Value) -> Res<(Option<i64>, Option<i64>)> {
    let (record, activity) = (int(&a["record"]), int(&a["activity"]));
    if let Some(id) = record {
        super::rows::live(w.cx, w.c, id)?;
        has_room(w, id, 1)?;
    }
    if let Some(id) = activity {
        act_change::live(w, id)?;
        on_activity(w, id, 1)?;
    }
    Ok((record, activity))
}

fn on_activity(w: &Work, id: i64, more: i64) -> Res<()> {
    let records: Vec<i64> = db::all(w.c, "SELECT record FROM activity_links WHERE activity = ?1", [id], |r| r.get(0))?;
    records.into_iter().try_for_each(|r| has_room(w, r, more))
}

fn has_room(w: &Work, record: i64, more: i64) -> Res<()> {
    let n = db::count(w.c, &format!("SELECT count(*) FROM files WHERE {OF_RECORD}"), [record])?;
    if n + more > EACH { Err(user("error.file_many").into()) } else { Ok(()) }
}

fn keep(w: &Work, name: &str, size: i64, path: &str, (record, activity): (Option<i64>, Option<i64>)) -> Out<Value> {
    let sql = "INSERT INTO files (record, activity, name, size, path, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)";
    w.c.execute(sql, (record, activity, plain_name(name), size, path, w.cx.now))?;
    let id = w.c.last_insert_rowid();
    Ok(db::one(w.c, &format!("SELECT {COLUMNS} FROM files WHERE id = ?1"), [id], file)?.unwrap_or_default())
}

fn folder(w: &Work, name: &str) -> Out<PathBuf> {
    let dir = w.cx.env.data.join(name);
    fs::create_dir_all(&dir).map_err(disk)?;
    Ok(dir)
}

pub fn put(w: &Work, a: &Value) -> Res<Value> {
    let key: String = s(a, "key").chars().filter(char::is_ascii_alphanumeric).take(80).collect();
    let (Some(size), Some(part), Some(parts)) = (int(&a["size"]), int(&a["part"]), int(&a["parts"])) else {
        return Err(user("error.file_broken").into());
    };
    if size > TOP {
        return Err(user("error.file_big").into());
    }
    if key.is_empty() || size < 0 || !(1..=MOST_PARTS).contains(&parts) || !(0..parts).contains(&part) {
        return Err(user("error.file_broken").into());
    }
    let to = owner(w, a)?;
    let data = unbase64(a["data"].as_str().unwrap_or_default()).filter(|d| d.len() <= PART).ok_or_else(|| user("error.file_broken"))?;
    let dir = folder(w, &format!("tmp/{key}"))?;
    fs::write(dir.join(part.to_string()), data).map_err(disk)?;
    if part + 1 < parts {
        return Ok(json!({}));
    }
    let mut whole = vec![];
    for n in 0..parts {
        let piece = fs::read(dir.join(n.to_string())).map_err(|_| user("error.file_broken"))?;
        whole.extend(piece);
        if whole.len() as i64 > size {
            break;
        }
    }
    let _ = fs::remove_dir_all(&dir);
    if whole.len() as i64 != size {
        return Err(user("error.file_broken").into());
    }
    let path = plugin_kit::unique();
    fs::write(folder(w, "files")?.join(&path), whole).map_err(disk)?;
    Ok(json!({ "file": keep(w, &s(a, "name"), size, &path, to)? }))
}

/// Takes in files the app put into the data folder. Nothing outside it, and none of the plugin's own.
pub fn take(w: &Work, a: &Value) -> Res<Value> {
    let to = owner(w, a)?;
    let mut files = vec![];
    for given in a["paths"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        let from = found(&w.cx.env.data, &w.cx.env.db, given).ok_or_else(|| user("error.file_broken"))?;
        let size = fs::metadata(&from).map_err(disk)?.len() as i64;
        if size > TOP {
            return Err(user("error.file_big").into());
        }
        owner(w, a)?;
        let path = plugin_kit::unique();
        fs::copy(&from, folder(w, "files")?.join(&path)).map_err(disk)?;
        let _ = fs::remove_file(&from);
        files.push(keep(w, given, size, &path, to)?);
    }
    Ok(json!({ "files": files }))
}

fn found(data: &Path, db: &Path, given: &str) -> Option<PathBuf> {
    let data = data.canonicalize().ok()?;
    let path = data.join(given).canonicalize().ok()?;
    let own = path.starts_with(data.join("files")) || path.file_name()?.to_str()?.starts_with(db.file_name()?.to_str()?);
    (path.starts_with(&data) && path.is_file() && !own).then_some(path)
}

/// Files put in before their activity was saved.
pub fn attach(w: &Work, ids: &[i64], activity: i64) -> Res<()> {
    if ids.is_empty() {
        return Ok(());
    }
    on_activity(w, activity, ids.len() as i64)?;
    for id in ids {
        w.touch((Files, *id, 0))?;
        let sql = "UPDATE files SET activity = ?2 WHERE id = ?1 AND record IS NULL AND activity IS NULL AND deleted_at IS NULL";
        if w.c.execute(sql, (id, bind(&json!(activity))))? == 0 {
            return stop(json!({ "gone": "purged" }));
        }
    }
    Ok(())
}

pub fn trash(w: &Work, a: &Value) -> Res<Value> {
    Ok(json!({ "n": bin::move_files(w, a)? }))
}

pub fn restore(w: &Work, a: &Value) -> Res<Value> {
    for id in ids_of(&a["ids"]) {
        let on = db::one(w.c, "SELECT record, activity FROM files WHERE id = ?1 AND deleted_at IS NOT NULL", [id], |r| {
            Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<i64>>(1)?))
        })?;
        match on {
            Some((Some(record), _)) => has_room(w, record, 1)?,
            Some((_, Some(activity))) => on_activity(w, activity, 1)?,
            _ => {}
        }
    }
    Ok(json!({ "n": bin::restore(w, Files, a)? }))
}

pub fn purge(w: &Work, a: &Value) -> Res<Value> {
    Ok(json!({ "n": bin::purge_files(w, a)? }))
}

/// A copy under the name the person knows, for the app to save.
pub fn out(w: &Work, a: &Value) -> Res<Value> {
    let id = id_of(a, "id")?;
    let Some((name, path)) =
        db::one(w.c, "SELECT name, path FROM files WHERE id = ?1", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
    else {
        return stop(json!({ "gone": "purged" }));
    };
    let _ = fs::remove_dir_all(w.cx.env.data.join(format!("out/{id}")));
    let to = folder(w, &format!("out/{id}"))?;
    fs::copy(w.cx.env.data.join("files").join(path), to.join(&name)).map_err(|_| user("error.file_gone"))?;
    Ok(json!({ "file": format!("out/{id}/{name}") }))
}

pub fn clear_old(cx: &Cx) {
    let now = SystemTime::now();
    let old = |p: &Path| p.metadata().and_then(|m| m.modified()).is_ok_and(|at| now.duration_since(at).is_ok_and(|age| age > PASSING));
    let entries = ["tmp", "out"].iter().filter_map(|d| fs::read_dir(cx.env.data.join(d)).ok()).flatten().flatten().map(|e| e.path());
    for path in entries.filter(|p| old(p)) {
        let _ = if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
    }
}

fn unbase64(s: &str) -> Option<Vec<u8>> {
    let s = s.trim_end_matches('=').as_bytes();
    let six = |b: u8| match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    if s.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    for four in s.chunks(4) {
        let mut bits: u32 = 0;
        for b in four {
            bits = bits << 6 | u32::from(six(*b)?);
        }
        bits <<= 6 * (4 - four.len());
        out.extend_from_slice(&bits.to_be_bytes()[1..four.len()]);
    }
    Some(out)
}
