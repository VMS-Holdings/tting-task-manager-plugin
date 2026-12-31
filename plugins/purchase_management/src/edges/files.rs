//! Files that come and go. All of them are in the data folder: `uploads/` until they are read, `out/` when the app is to put them into
//! the downloads folder.
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use plugin_kit::rpc::{Fault, Out, Rpc, s, user};
use plugin_kit::serde_json::json;
use plugin_kit::serde_json::Value;
use plugin_kit::{App, unique};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub const LARGEST: u64 = 10 * 1024 * 1024;
const PIECE: usize = 512 * 1024;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

pub fn disk(e: std::io::Error) -> Fault {
    eprintln!("file: {e}");
    user("error.file")
}

/// A name every system takes, without the folders before it.
pub fn clean_name(name: &str) -> String {
    let last = super::fonts::tidy(name.rsplit(['/', '\\']).next().unwrap_or_default());
    let clean: String = last.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let clean = clean.trim().trim_matches('.').trim();
    let (stem, end) = clean.rsplit_once('.').filter(|(stem, end)| !stem.is_empty() && end.len() <= 5).map_or((clean, None), |(s, e)| (s, Some(e)));
    // File systems count bytes, up to 255 of them.
    let mut short = String::new();
    for c in stem.chars() {
        if short.len() + c.len_utf8() > 200 {
            break;
        }
        short.push(c);
    }
    let reserved = ["con", "prn", "aux", "nul"].contains(&short.to_lowercase().as_str());
    let stem = if short.trim().is_empty() || reserved { format!("file{short}") } else { short };
    end.map_or(stem.clone(), |end| format!("{stem}.{end}"))
}

/// The only file in the folder of an upload.
pub fn upload_path(app: &App, upload: &str) -> Out<PathBuf> {
    let missing = || user("error.file_gone");
    if upload.is_empty() || !upload.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(missing());
    }
    let mut found = fs::read_dir(app.env().data.join("uploads").join(upload)).map_err(|_| missing())?;
    found.next().and_then(Result::ok).map(|e| e.path()).ok_or_else(missing)
}

/// Once its text is taken nobody needs the file.
pub fn forget(app: &App, upload: &str) {
    if let Some(folder) = upload_path(app, upload).ok().and_then(|p| p.parent().map(Path::to_path_buf))
        && let Err(e) = fs::remove_dir_all(folder)
    {
        eprintln!("file: {e}");
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

fn new_folder(app: &App) -> Out<(String, PathBuf)> {
    let upload = unique();
    let folder = app.env().data.join("uploads").join(&upload);
    fs::create_dir_all(&folder).map_err(disk)?;
    Ok((upload, folder))
}

/// One piece of a file, in base64. The first makes the upload, the others name it.
pub fn put(app: &App, a: &Value) -> Rpc {
    let data = BASE64.decode(a["data"].as_str().unwrap_or_default()).map_err(|_| user("error.file"))?;
    if data.len() > PIECE {
        return Err(user("error.file"));
    }
    let given = s(a, "upload");
    let (upload, path) = if given.is_empty() {
        sweep(app)?;
        let (upload, folder) = new_folder(app)?;
        (upload, folder.join(clean_name(&s(a, "name"))))
    } else {
        let path = upload_path(app, &given)?;
        (given, path)
    };
    let mut file = fs::OpenOptions::new().create(true).append(true).open(&path).map_err(disk)?;
    let size = file.metadata().map_err(disk)?.len() + data.len() as u64;
    if size > LARGEST {
        drop(file);
        forget(app, &upload);
        return Err(user("error.file_large"));
    }
    file.write_all(&data).map_err(disk)?;
    Ok(json!({ "upload": upload, "name": file_name(&path), "size": size }))
}

/// A file the app put into `drops/` for this plugin. A path that leads anywhere else is refused.
pub fn take(app: &App, a: &Value) -> Rpc {
    sweep(app)?;
    let data = app.env().data;
    let gone = |_| user("error.file_gone");
    let drops = data.join("drops").canonicalize().map_err(gone)?;
    let path = data.join(s(a, "path")).canonicalize().map_err(gone)?;
    if !path.starts_with(&drops) || !path.is_file() {
        return Err(user("error.file_gone"));
    }
    let size = path.metadata().map_err(disk)?.len();
    if size > LARGEST {
        return Err(user("error.file_large"));
    }
    let name = clean_name(&Some(s(a, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| file_name(&path)));
    let (upload, folder) = new_folder(app)?;
    fs::copy(&path, folder.join(&name)).map_err(disk)?;
    fs::remove_file(&path).map_err(disk)?;
    Ok(json!({ "upload": upload, "size": size, "name": name }))
}

/// Writes a file the person is to get. Gives its path under the data folder.
pub fn hand_out(app: &App, name: &str, end: &str, bytes: &[u8]) -> Out<String> {
    sweep(app)?;
    let name = clean_name(&format!("{}.{end}", name.replace(['/', '\\'], "-")));
    let folder = format!("out/{}", unique());
    let data = app.env().data;
    fs::create_dir_all(data.join(&folder)).map_err(disk)?;
    fs::write(data.join(&folder).join(&name), bytes).map_err(disk)?;
    Ok(format!("{folder}/{name}"))
}

fn old(path: &Path) -> bool {
    path.metadata().and_then(|m| m.modified()).ok().and_then(|at| SystemTime::now().duration_since(at).ok()).is_some_and(|age| age > DAY)
}

/// Removes what nobody came back for in a day.
pub fn sweep(app: &App) -> Out<()> {
    let data = app.env().data;
    for folder in ["out", "uploads", "drops"] {
        let Ok(found) = fs::read_dir(data.join(folder)) else { continue };
        for path in found.filter_map(|e| Some(e.ok()?.path())).filter(|p| old(p)) {
            let gone = if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
            gone.map_err(disk)?;
        }
    }
    Ok(())
}
