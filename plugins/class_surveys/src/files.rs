//! The plugin's own copies of files. Everything stays inside the data folder: `drops/` for what comes in, `files/` for what a certificate
//! keeps, `tmp/` for what goes out.
use crate::app::App;
use crate::rpc::{Out, Rpc, s, user};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const MAX: u64 = 25 << 20;
/// Files one certificate keeps, and files read at once.
pub const EACH: usize = 20;
const VIEW_MAX: u64 = 5 << 20;
const NAME_MAX: usize = 120;
const OLD: Duration = Duration::from_secs(24 * 3600);

fn root(app: &App) -> PathBuf {
    app.env()
        .db
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default()
}

fn failed(e: std::io::Error) -> crate::rpc::Fault {
    eprintln!("files: {e}");
    user("error.storage")
}

fn token() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!(
        "{now:x}-{:x}-{:x}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    )
}

/// A file inside the data folder, given from there or whole. Links are followed first, so one that leads out does not pass.
pub fn inside(app: &App, path: &str) -> Out<PathBuf> {
    let bad = || user("error.file");
    if path.trim().is_empty() || path.contains('\0') {
        return Err(bad());
    }
    let env = app.env();
    let root = root(app).canonicalize().map_err(|_| bad())?;
    let real = root.join(path).canonicalize().map_err(|_| bad())?;
    let db = env
        .db
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let is_db = real.parent() == Some(root.as_path())
        && real
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with(&db));
    if real.starts_with(&root) && real.is_file() && !is_db {
        Ok(real)
    } else {
        Err(bad())
    }
}

/// One plain file name that every system takes, with its ending kept when it is cut.
pub fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let odd = |c: char| c.is_control() || "<>:\"|?*".contains(c);
    // Marks that turn the reading direction can make `exe.pdf` out of `fdp.exe`.
    let turns = |c: &char| matches!(*c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}');
    let clean: String = last
        .chars()
        .filter(|c| !turns(c))
        .map(|c| if odd(c) { '_' } else { c })
        .collect();
    let clean = clean.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let (stem, ext) = match clean.rsplit_once('.') {
        Some((a, b)) if !a.is_empty() && b.chars().count() <= 10 => (a, format!(".{b}")),
        _ => (clean, String::new()),
    };
    let stem: String = stem.chars().take(NAME_MAX - ext.chars().count()).collect();
    let stem = stem.trim_end();
    let first = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_uppercase();
    let port = |p: &str| {
        first
            .strip_prefix(p)
            .is_some_and(|n| n.len() == 1 && n != "0" && n.chars().all(|c| c.is_ascii_digit()))
    };
    let taken =
        ["CON", "PRN", "AUX", "NUL"].contains(&first.as_str()) || port("COM") || port("LPT");
    match (stem.is_empty(), taken) {
        (true, _) => format!("file{ext}"),
        (_, true) => format!("_{stem}{ext}"),
        _ => format!("{stem}{ext}"),
    }
}

/// A new folder of its own under `kind`, so equal names never meet. Gives the path inside the data folder and the real one.
fn place(app: &App, kind: &str, name: &str) -> Out<(String, PathBuf)> {
    let inner = format!("{kind}/{}", token());
    let dir = root(app).join(&inner);
    fs::create_dir_all(&dir).map_err(failed)?;
    let name = safe_name(name);
    Ok((format!("{inner}/{name}"), dir.join(name)))
}

/// Where a file made to be handed out goes.
pub fn outgoing(app: &App, name: &str) -> Out<(String, PathBuf)> {
    place(app, "tmp", name)
}

/// `files.put`: bytes from a screen that has no app around it.
pub fn put(app: &App, args: &Value) -> Rpc {
    let data = args["data"].as_str().unwrap_or_default();
    let data = data.split_once(";base64,").map_or(data, |(_, d)| d).trim();
    if data.len() as u64 > MAX / 3 * 4 + 8 {
        return Err(user("bad.file_big"));
    }
    let bytes = STANDARD.decode(data).map_err(|_| user("error.file"))?;
    if bytes.is_empty() {
        return Err(user("error.file"));
    }
    if bytes.len() as u64 > MAX {
        return Err(user("bad.file_big"));
    }
    let name = safe_name(&s(args, "name"));
    let (inner, real) = place(app, "drops", &name)?;
    fs::write(real, &bytes).map_err(failed)?;
    Ok(json!({ "path": inner, "name": name, "size": bytes.len() }))
}

/// The certificate's own copy: its path inside the data folder and its size.
pub fn keep(app: &App, path: &str, name: &str) -> Out<(String, i64)> {
    let from = inside(app, path)?;
    let size = fs::metadata(&from).map_err(|_| user("error.file"))?.len();
    if size > MAX {
        return Err(user("bad.file_big"));
    }
    let (inner, to) = place(app, "files", name)?;
    fs::copy(from, to).map_err(failed)?;
    Ok((inner, size as i64))
}

fn picture(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xff, 0xd8, 0xff, ..] => Some("jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("webp"),
        _ => None,
    }
}

/// A picture as a data URL. The bytes decide what it is, not the name.
pub fn view(app: &App, path: &str) -> Out<String> {
    let real = inside(app, path)?;
    if fs::metadata(&real).map_err(|_| user("error.file"))?.len() > VIEW_MAX {
        return Err(user("error.file"));
    }
    let bytes = fs::read(real).map_err(|_| user("error.file"))?;
    let kind = picture(&bytes).ok_or_else(|| user("error.file"))?;
    Ok(format!(
        "data:image/{kind};base64,{}",
        STANDARD.encode(bytes)
    ))
}

/// A copy under the name people know, for the app to put in the downloads.
pub fn out(app: &App, path: &str, name: &str) -> Out<String> {
    let from = inside(app, path)?;
    let (inner, to) = outgoing(app, name)?;
    fs::copy(from, to).map_err(failed)?;
    Ok(inner)
}

fn remove(path: &Path) {
    let folder = fs::symlink_metadata(path).is_ok_and(|m| m.is_dir());
    let gone = if folder {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    if let Err(e) = gone {
        eprintln!("files: {e}");
    }
}

/// At the start: takes away copies no certificate names (`kept` has the paths of the table) and what was left in `tmp/` and `drops/`.
pub fn sweep(app: &App, kept: &[String]) {
    let root = root(app);
    let entries = |kind: &str| {
        fs::read_dir(root.join(kind))
            .into_iter()
            .flatten()
            .flatten()
    };
    // The first two parts of a path are the entry under `files/`.
    let kept: HashSet<String> = kept
        .iter()
        .filter_map(|p| p.replace('\\', "/").split('/').nth(1).map(String::from))
        .collect();
    for e in entries("files") {
        if !kept.contains(&*e.file_name().to_string_lossy()) {
            remove(&e.path());
        }
    }
    for e in entries("tmp").chain(entries("drops")) {
        let age = fs::symlink_metadata(e.path())
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok());
        if age.is_some_and(|a| a > OLD) {
            remove(&e.path());
        }
    }
}
