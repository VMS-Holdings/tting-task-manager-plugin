//! Files under the plugin's data folder: what is sent in pieces (`tmp/`), what is kept (`files/`) and what is handed over (`out/`).
use crate::app::{App, Env};
use crate::cx::{self, Cx};
use crate::rpc::{Out, Rpc, s, user};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

pub const COPY_TOP: u64 = 20 * 1024 * 1024;
pub const PHOTO_TOP: u64 = 5 * 1024 * 1024;
const DAY: Duration = Duration::from_secs(24 * 3600);

fn folder(env: &Env, name: &str) -> Out<PathBuf> {
    let dir = env.data.join(name);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// A plain file of ours: a link or `..` that leads out of the folder does not count, and neither does the database.
pub fn inside(env: &Env, path: &str) -> Out<PathBuf> {
    let gone = || user("error.file_gone");
    let rel = Path::new(path);
    if path.is_empty() || !rel.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) {
        return Err(gone());
    }
    let root = std::fs::canonicalize(&env.data).map_err(|_| gone())?;
    let real = std::fs::canonicalize(root.join(rel)).map_err(|_| gone())?;
    let ours = real.starts_with(&root) && real.is_file();
    let db = std::fs::canonicalize(&env.db).unwrap_or_default();
    // The database stands with its `-wal` and `-shm`.
    let of_db = real.parent() == db.parent()
        && real.file_name().zip(db.file_name()).is_some_and(|(a, b)| a.to_string_lossy().starts_with(&*b.to_string_lossy()));
    if ours && !of_db { Ok(real) } else { Err(gone()) }
}

/// Bytes of a name. File systems take 255, and a copy of the same name gets a number more.
const NAME_TOP: usize = 240;

/// A name any file system takes, with its ending.
pub fn clean(name: &str) -> String {
    let kept: String = name.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c }).collect();
    let kept = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    let kept = kept.trim_matches(|c| c == '.' || c == ' ');
    if kept.is_empty() {
        return "file".into();
    }
    if kept.len() <= NAME_TOP {
        return kept.into();
    }
    let ending = kept.rfind('.').map_or("", |i| &kept[i..]);
    let ending = if ending.len() <= 12 { ending } else { "" };
    let mut end = NAME_TOP - ending.len();
    while !kept.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{ending}", kept[..end].trim_end())
}

// ---------- sent in pieces ----------
fn part(env: &Env, token: &str) -> Out<PathBuf> {
    let plain = !token.is_empty() && token.len() <= 80 && token.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if plain { Ok(folder(env, "tmp")?.join(token)) } else { Err(user("error.file_gone")) }
}

fn name_of(part: &Path) -> PathBuf {
    part.with_extension("name")
}

pub fn upload(env: &Env, args: &Value) -> Rpc {
    let data = STANDARD.decode(args["data"].as_str().unwrap_or_default()).map_err(|_| user("error.failed"))?;
    let given = args["token"].as_str().filter(|t| !t.is_empty());
    let token = given.map_or_else(|| cx::token("t-"), String::from);
    let path = part(env, &token)?;
    if given.is_some() && !path.is_file() {
        return Err(user("error.file_gone"));
    }
    if given.is_none() {
        std::fs::write(name_of(&path), clean(args["name"].as_str().unwrap_or_default()))?;
    }
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path)?;
    let size = file.metadata()?.len() + data.len() as u64;
    if size > COPY_TOP {
        drop(file);
        let _ = std::fs::remove_file(name_of(&path));
        let _ = std::fs::remove_file(&path);
        return Err(user("error.too_big"));
    }
    file.write_all(&data)?;
    Ok(json!({ "token": token, "size": size }))
}

/// A file the app put into the data folder.
pub fn take(env: &Env, args: &Value) -> Rpc {
    let from = inside(env, &s(args, "path"))?;
    let size = from.metadata()?.len();
    if size > COPY_TOP {
        return Err(user("error.too_big"));
    }
    let token = cx::token("t-");
    let to = part(env, &token)?;
    std::fs::copy(&from, &to)?;
    let name = args["name"]
        .as_str()
        .filter(|n| !n.trim().is_empty())
        .map_or_else(|| from.file_name().unwrap_or_default().to_string_lossy().to_string(), String::from);
    std::fs::write(name_of(&to), clean(&name))?;
    Ok(json!({ "token": token, "size": size }))
}

pub struct Sent {
    pub name: String,
    pub bytes: Vec<u8>,
}

pub fn sent(env: &Env, token: &str) -> Out<Sent> {
    let path = part(env, token)?;
    let bytes = std::fs::read(&path).map_err(|_| user("error.file_gone"))?;
    let name = std::fs::read_to_string(name_of(&path)).unwrap_or_else(|_| "file".into());
    Ok(Sent { name, bytes })
}

/// What a file is by its first bytes. Its name can say anything.
pub fn mime(bytes: &[u8]) -> Option<&'static str> {
    Some(match bytes {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xff, 0xd8, 0xff, ..] => "image/jpeg",
        [b'G', b'I', b'F', b'8', ..] => "image/gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        [b'%', b'P', b'D', b'F', b'-', ..] => "application/pdf",
        _ => return None,
    })
}

// ---------- kept ----------
/// Writes a file to keep. The row that names it comes in the same change; without one it is removed after a day.
pub fn keep(env: &Env, bytes: &[u8], mime: &str) -> Out<String> {
    let ext = match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        _ => "pdf",
    };
    let name = format!("{}.{ext}", cx::token("f-"));
    std::fs::write(folder(env, "files")?.join(&name), bytes)?;
    Ok(format!("files/{name}"))
}

pub fn data_url(env: &Env, file: &str, mime: &str) -> Out<String> {
    let bytes = std::fs::read(inside(env, file)?)?;
    Ok(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

/// The photo of a person, or nothing when its file is gone.
pub fn photo(x: &Cx, file: &str) -> Value {
    let read = || -> Out<String> {
        let bytes = std::fs::read(inside(x.env, file)?)?;
        data_url(x.env, file, mime(&bytes).ok_or_else(|| user("error.copy_kind"))?)
    };
    read().map_or(Value::Null, |u| json!(u))
}

// ---------- handed over ----------
/// Writes a file for the downloads folder: `{ file, name }`.
pub fn hand(env: &Env, name: &str, bytes: &[u8]) -> Rpc {
    let name = clean(name);
    std::fs::write(folder(env, "out")?.join(&name), bytes)?;
    Ok(json!({ "file": format!("out/{name}"), "name": name }))
}

/// Removes what nothing needs any more: pieces and handed-over files after a day, kept files whose row is gone.
pub fn tidy(app: &App) -> Out<()> {
    let env = app.env();
    let (gone, used) = {
        let mut c = app.db()?;
        let tx = c.transaction()?;
        let gone = cx::tidy(&tx)?;
        let used = cx::used_files(&tx)?;
        tx.commit()?;
        (gone, used)
    };
    for file in gone.iter().filter(|f| !used.contains(f)) {
        if let Ok(path) = inside(&env, file) {
            let _ = std::fs::remove_file(path);
        }
    }
    for dir in ["tmp", "out", "files"] {
        for e in std::fs::read_dir(env.data.join(dir)).into_iter().flatten().flatten() {
            let old = e.metadata().and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).is_ok_and(|d| d > DAY));
            let kept = dir == "files" && used.contains(&format!("files/{}", e.file_name().to_string_lossy()));
            if old && !kept {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    Ok(())
}
