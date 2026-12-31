//! Files under the plugin's data folder: what is sent in pieces (`tmp/`), what is kept (`files/`) and what is handed over (`out/`).
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use plugin_kit::rpc::{Fault, Out, Rpc, not_found, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, Env, db, now_ms, unique};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

pub const TOP: u64 = 20 * 1024 * 1024;
/// Files of one document.
const MOST: i64 = 30;
const DAY: Duration = Duration::from_secs(24 * 3600);
/// Bytes of a name. File systems take 255.
const NAME_TOP: usize = 200;

pub const OWNERS: [&str; 6] = [
    "request",
    "quote_request",
    "asked",
    "order",
    "delivery",
    "part",
];
pub const KINDS: [&str; 10] = [
    "md",
    "sdoc",
    "cert",
    "msds",
    "drawing",
    "photo",
    "scope",
    "service",
    "delivery_note",
    "other",
];

fn disk(e: std::io::Error) -> Fault {
    eprintln!("file: {e}");
    user("error.storage")
}

pub fn folder(env: &Env, name: &str) -> Out<PathBuf> {
    let dir = env.data.join(name);
    std::fs::create_dir_all(&dir).map_err(disk)?;
    Ok(dir)
}

/// A plain file of ours: a link or `..` that leads out of the folder does not count, and neither does the database.
pub fn inside(env: &Env, path: &str) -> Out<PathBuf> {
    let gone = || user("error.file_gone");
    let rel = Path::new(path);
    if path.is_empty()
        || !rel
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return Err(gone());
    }
    let root = std::fs::canonicalize(&env.data).map_err(|_| gone())?;
    let real = std::fs::canonicalize(root.join(rel)).map_err(|_| gone())?;
    let db = std::fs::canonicalize(&env.db).unwrap_or_default();
    // The database stands with its `-wal` and `-shm`.
    let of_db = real.parent() == db.parent()
        && real
            .file_name()
            .zip(db.file_name())
            .is_some_and(|(a, b)| a.to_string_lossy().starts_with(&*b.to_string_lossy()));
    if real.starts_with(&root) && real.is_file() && !of_db {
        Ok(real)
    } else {
        Err(gone())
    }
}

/// A name any file system takes, with its ending.
pub fn clean(name: &str) -> String {
    let kept: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let kept = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    let kept = kept.trim_matches(|c| matches!(c, '.' | ' '));
    if kept.is_empty() {
        return "file".into();
    }
    if kept.len() <= NAME_TOP {
        return kept.into();
    }
    let ending = kept
        .rfind('.')
        .map(|i| &kept[i..])
        .filter(|e| e.len() <= 12)
        .unwrap_or_default();
    let mut end = NAME_TOP - ending.len();
    while !kept.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{ending}", kept[..end].trim_end())
}

// ---------- sent in pieces ----------
/// The path of a token. A token is only ever one this plugin gave.
pub fn piece(env: &Env, token: &str) -> Out<PathBuf> {
    let plain = !token.is_empty()
        && token.len() <= 80
        && token
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if plain {
        Ok(folder(env, "tmp")?.join(token))
    } else {
        Err(user("error.file_gone"))
    }
}

fn name_of(piece: &Path) -> PathBuf {
    piece.with_extension("name")
}

fn upload(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    let data = STANDARD
        .decode(args["data"].as_str().unwrap_or_default())
        .map_err(|_| user("error.failed"))?;
    let given = args["token"].as_str().filter(|t| !t.is_empty());
    let token = given.map_or_else(|| format!("t-{}", unique()), String::from);
    let path = piece(&env, &token)?;
    if given.is_some() {
        if !path.is_file() {
            return Err(user("error.file_gone"));
        }
    } else {
        if let Err(e) = tidy(&env, &app.db()?) {
            eprintln!("tidy: {}", e.1);
        }
        std::fs::write(
            name_of(&path),
            clean(args["name"].as_str().unwrap_or_default()),
        )
        .map_err(disk)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(disk)?;
    let size = file.metadata().map_err(disk)?.len() + data.len() as u64;
    if size > TOP {
        drop(file);
        drop_piece(&path);
        return Err(user("error.too_big"));
    }
    file.write_all(&data).map_err(disk)?;
    Ok(json!({ "token": token, "size": size }))
}

fn drop_piece(path: &Path) {
    let _ = std::fs::remove_file(name_of(path));
    let _ = std::fs::remove_file(path);
}

pub struct Sent {
    pub name: String,
    pub bytes: Vec<u8>,
}

pub fn sent(env: &Env, token: &str) -> Out<Sent> {
    let path = piece(env, token)?;
    let bytes = std::fs::read(&path).map_err(|_| user("error.file_gone"))?;
    Ok(Sent {
        name: std::fs::read_to_string(name_of(&path)).unwrap_or_else(|_| "file".into()),
        bytes,
    })
}

/// Removes what nothing needs any more: pieces and handed-over files after a day, kept files whose row is gone for good.
fn tidy(env: &Env, c: &Connection) -> Out<()> {
    let mut used: Vec<String> = db::all(c, "SELECT path FROM files", [], |r| r.get(0))?;
    // What was deleted a moment ago can still be taken back, with its files.
    used.extend(db::all(c, "SELECT body FROM removed", [], |r| {
        r.get::<_, String>(0)
    })?);
    for dir in ["tmp", "out", "files"] {
        for e in std::fs::read_dir(env.data.join(dir))
            .into_iter()
            .flatten()
            .flatten()
        {
            let old = e
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| SystemTime::now().duration_since(t).is_ok_and(|d| d > DAY));
            let name = e.file_name().to_string_lossy().to_string();
            if old && !(dir == "files" && used.iter().any(|u| u.contains(&name))) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    Ok(())
}

// ---------- handed over ----------
/// Writes a file for the downloads folder: `{ file, name }`.
pub fn hand(env: &Env, name: &str, bytes: &[u8]) -> Rpc {
    let name = clean(name);
    std::fs::write(folder(env, "out")?.join(&name), bytes).map_err(disk)?;
    Ok(json!({ "file": format!("out/{name}"), "name": name }))
}

// ---------- kept ----------
/// The table of a document, and the one of its lines with the column that names the document.
fn table(owner: &str) -> Option<(&'static str, Option<(&'static str, &'static str)>)> {
    Some(match owner {
        "request" => ("requests", Some(("request_lines", "request_id"))),
        "quote_request" => (
            "quote_requests",
            Some(("quote_request_lines", "quote_request_id")),
        ),
        "asked" => ("asked", None),
        "order" => ("orders", Some(("order_lines", "order_id"))),
        "delivery" => ("deliveries", Some(("delivery_lines", "delivery_id"))),
        "part" => ("parts", None),
        _ => return None,
    })
}

pub fn list(c: &Connection, owner: &str, id: i64) -> Rpc {
    let row = |r: &plugin_kit::rusqlite::Row<'_>| {
        Ok(
            json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "size": r.get::<_, i64>(3)?, "line_id": r.get::<_, Option<i64>>(4)? }),
        )
    };
    let files = db::all(
        c,
        "SELECT id, name, kind, size, line_id FROM files WHERE owner = ?1 AND owner_id = ?2 ORDER BY id",
        (owner, id),
        row,
    )?;
    Ok(json!({ "files": files }))
}

pub struct Kept {
    pub owner: String,
    pub owner_id: i64,
    pub name: String,
    pub kind: String,
    path: String,
}

pub fn get(c: &Connection, id: i64) -> Out<Kept> {
    db::one(
        c,
        "SELECT owner, owner_id, name, kind, path FROM files WHERE id = ?1",
        [id],
        |r| {
            Ok(Kept {
                owner: r.get(0)?,
                owner_id: r.get(1)?,
                name: r.get(2)?,
                kind: r.get(3)?,
                path: r.get(4)?,
            })
        },
    )?
    .ok_or_else(|| user("error.gone"))
}

fn kind(args: &Value) -> Out<String> {
    let k = s(args, "kind");
    if KINDS.contains(&k.as_str()) {
        Ok(k)
    } else {
        Err(user("error.failed"))
    }
}

/// Puts a file with a document. `from` stays where it is.
fn attach(env: &Env, c: &Connection, args: &Value, name: &str, from: &Path) -> Rpc {
    let (owner, id, kind) = (
        s(args, "owner"),
        args["owner_id"].as_i64().unwrap_or_default(),
        kind(args)?,
    );
    let (docs, lines) = table(&owner).ok_or_else(|| user("error.failed"))?;
    if db::count(
        c,
        &format!("SELECT count(*) FROM {docs} WHERE id = ?1"),
        [id],
    )? == 0
    {
        return Err(user("error.gone"));
    }
    let line = args["line_id"].as_i64();
    if let Some(line) = line {
        let (table, of) = lines.ok_or_else(|| user("error.failed"))?;
        if db::count(
            c,
            &format!("SELECT count(*) FROM {table} WHERE id = ?1 AND {of} = ?2"),
            [line, id],
        )? == 0
        {
            return Err(user("error.gone"));
        }
    }
    if db::count(
        c,
        "SELECT count(*) FROM files WHERE owner = ?1 AND owner_id = ?2",
        (&owner, id),
    )? >= MOST
    {
        return Err(user(format!(
            "error.too_many_files|{}",
            json!({ "n": MOST })
        )));
    }
    let size = from.metadata().map_err(|_| user("error.file_gone"))?.len();
    if size > TOP {
        return Err(user("error.too_big"));
    }
    let ending: String = Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .filter(|e| e.len() <= 8 && e.bytes().all(|b| b.is_ascii_alphanumeric()))
        .unwrap_or_else(|| "bin".into());
    let path = format!("files/f-{}.{ending}", unique());
    folder(env, "files")?;
    // Read and written anew: a copy keeps the age of the piece, and `tidy` goes by the age.
    let mut bytes = vec![];
    std::fs::File::open(from)
        .and_then(|f| f.take(TOP + 1).read_to_end(&mut bytes))
        .map_err(|_| user("error.file_gone"))?;
    std::fs::write(env.data.join(&path), &bytes).map_err(disk)?;
    c.execute(
        "INSERT INTO files (owner, owner_id, line_id, name, kind, size, path, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        (&owner, id, line, clean(name), kind, size as i64, path, now_ms()),
    )?;
    db::bump(c)?;
    list(c, &owner, id)
}

/// Attaches a file that is already in the data folder, by its path there.
pub fn attach_own(env: &Env, c: &Connection, args: &Value) -> Rpc {
    let from = inside(env, &s(args, "path"))?;
    let name = from
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    attach(env, c, args, &name, &from)
}

pub fn run(env: &Env, c: &Connection, method: &str, args: &Value) -> Rpc {
    let id = args["id"].as_i64().unwrap_or_default();
    match method {
        "files.add" => {
            let from = piece(env, &s(args, "token"))?;
            let name =
                std::fs::read_to_string(name_of(&from)).map_err(|_| user("error.file_gone"))?;
            let out = attach(env, c, args, &name, &from)?;
            drop_piece(&from);
            Ok(out)
        }
        "files.kind" => {
            let f = get(c, id)?;
            c.execute(
                "UPDATE files SET kind = ?1 WHERE id = ?2",
                (kind(args)?, id),
            )?;
            db::bump(c)?;
            list(c, &f.owner, f.owner_id)
        }
        "files.delete" => {
            let f = get(c, id)?;
            c.execute("DELETE FROM files WHERE id = ?1", [id])?;
            db::bump(c)?;
            if let Ok(path) = inside(env, &f.path) {
                std::fs::remove_file(path).map_err(disk)?;
            }
            list(c, &f.owner, f.owner_id)
        }
        _ => Err(not_found(method)),
    }
}

pub fn call(app: &App, method: &str, args: &Value) -> Rpc {
    let env = app.env();
    match method {
        "upload" => upload(app, args),
        "files.open" => {
            let f = get(&app.db()?, args["id"].as_i64().unwrap_or_default())?;
            hand(
                &env,
                &f.name,
                &std::fs::read(inside(&env, &f.path)?).map_err(disk)?,
            )
        }
        _ => app.write(|c| run(&env, c, method, args)),
    }
}
