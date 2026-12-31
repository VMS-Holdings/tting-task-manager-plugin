//! Files the person gives and files they get. All of them are in the data folder: `uploads/` until they are used, `files/` when they
//! belong to a document, a payment or the company, `out/` when the app is to put them into the downloads folder.
use crate::{mime, pdf, table};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use plugin_kit::db::{bump, count, one};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, Env, db, now_ms, unique};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const MB: u64 = 1024 * 1024;
/// An upload that is to be read, such as a list to import.
const UPLOAD: u64 = 20 * MB;
const PICTURE: u64 = MB;
const PIECE: usize = 512 * 1024;
/// Characters `file.text` gives. The screen lets the person send fewer to the model.
const TEXT: usize = 200_000;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// How many files something may have, and how large each may be.
fn limits(owner: &str) -> Option<(i64, u64)> {
    match owner {
        "doc" => Some((3, 10 * MB)),
        "payment" => Some((3, 5 * MB)),
        _ => None,
    }
}

fn disk(e: std::io::Error) -> plugin_kit::rpc::Fault {
    eprintln!("file: {e}");
    user("error.file")
}

/// A name every system takes, without the folders before it.
pub fn clean_name(name: &str) -> String {
    let last = crate::fonts::tidy(name.rsplit(['/', '\\']).next().unwrap_or_default());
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

pub fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

pub fn put(app: &App, a: &Value) -> Rpc {
    let data = BASE64.decode(a["data"].as_str().unwrap_or_default()).map_err(|_| user("error.file"))?;
    if data.len() > PIECE {
        return Err(user("error.file"));
    }
    let given = s(a, "upload");
    let (upload, path) = if given.is_empty() {
        sweep(app)?;
        let upload = unique();
        let folder = app.env().data.join("uploads").join(&upload);
        fs::create_dir_all(&folder).map_err(disk)?;
        (upload, folder.join(clean_name(&s(a, "name"))))
    } else {
        let path = upload_path(app, &given)?;
        (given, path)
    };
    let mut file = fs::OpenOptions::new().create(true).append(true).open(&path).map_err(disk)?;
    let size = file.metadata().map_err(disk)?.len() + data.len() as u64;
    if size > UPLOAD {
        drop(file);
        fs::remove_file(&path).map_err(disk)?;
        return Err(user("error.file_large"));
    }
    file.write_all(&data).map_err(disk)?;
    Ok(json!({ "upload": upload, "size": size }))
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
    if size > UPLOAD {
        return Err(user("error.file_large"));
    }
    let name = clean_name(&Some(s(a, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| file_name(&path)));
    let upload = unique();
    let folder = data.join("uploads").join(&upload);
    fs::create_dir_all(&folder).map_err(disk)?;
    fs::copy(&path, folder.join(&name)).map_err(disk)?;
    fs::remove_file(&path).map_err(disk)?;
    Ok(json!({ "upload": upload, "size": size, "name": name }))
}

/// Moves an upload to where it stays. Gives its name, its path under the data folder and its size.
fn keep(app: &App, upload: &str, most: u64, too_large: &str) -> Out<(String, String, i64)> {
    let from = upload_path(app, upload)?;
    let size = from.metadata().map_err(disk)?.len();
    if size > most {
        return Err(user(too_large));
    }
    let data = app.env().data;
    let name = file_name(&from);
    let end = from.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let path = format!("files/{}{end}", unique());
    fs::create_dir_all(data.join("files")).map_err(disk)?;
    fs::rename(&from, data.join(&path)).map_err(disk)?;
    if let Some(folder) = from.parent() {
        fs::remove_dir(folder).map_err(disk)?;
    }
    Ok((name, path, size as i64))
}

/// With `id` 0 the file belongs to nothing yet: saving the form it was put into gives it its owner.
pub fn attach(app: &App, a: &Value) -> Rpc {
    let (owner, id) = (s(a, "owner"), a["id"].as_i64().unwrap_or(0));
    let (most, large) = limits(&owner).ok_or_else(|| user("error.failed"))?;
    let c = app.db()?;
    let many = |c: &Connection| -> Out<bool> { Ok(id != 0 && count(c, "SELECT count(*) FROM files WHERE owner = ?1 AND owner_id = ?2", (&owner, id))? >= most) };
    let table = if owner == "doc" { "docs" } else { "payments" };
    if id != 0 && count(&c, &format!("SELECT count(*) FROM {table} WHERE id = ?1"), [id])? == 0 {
        return Err(user("error.gone"));
    }
    if many(&c)? {
        return Err(user("error.file_many"));
    }
    let (name, path, size) = keep(app, &s(a, "upload"), large, if owner == "doc" { "error.file_ten" } else { "error.file_five" })?;
    let saved = app.write(|c| {
        if many(c)? {
            return Err(user("error.file_many"));
        }
        c.execute("INSERT INTO files (owner, owner_id, name, path, size, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", (&owner, id, &name, &path, size, now_ms()))?;
        let file = c.last_insert_rowid();
        if id != 0 {
            bump(c)?;
        }
        Ok(json!({ "file": { "id": file, "name": name, "size": size } }))
    });
    if saved.is_err() {
        discard(app, &path);
    }
    saved
}

/// The file itself goes after its row did. If that fails, [`sweep`] takes it later.
fn discard(app: &App, path: &str) {
    if let Err(e) = fs::remove_file(app.env().data.join(path)) {
        eprintln!("file: {e}");
    }
}

pub fn remove(app: &App, a: &Value) -> Rpc {
    let env = app.env();
    let path: Option<String> = one(&app.db()?, "SELECT path FROM files WHERE id = ?1 AND owner IN ('doc', 'payment')", [a["id"].as_i64()], |r| r.get(0))?;
    let answer = app.write(|c| remove_in(c, &env, a))?;
    if let Some(path) = path {
        discard(app, &path);
    }
    Ok(answer)
}

/// Takes a file off its document or payment. [`sweep`] removes the file itself.
pub fn remove_in(c: &Connection, _env: &Env, a: &Value) -> Rpc {
    if c.execute("DELETE FROM files WHERE id = ?1 AND owner IN ('doc', 'payment')", [a["id"].as_i64()])? == 0 {
        return Err(user("error.gone"));
    }
    bump(c)?;
    Ok(json!({}))
}

/// The bytes of a kept file, with its name.
pub fn read(app: &App, id: i64) -> Out<(String, Vec<u8>)> {
    let (name, path): (String, String) = one(&app.db()?, "SELECT name, path FROM files WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?.ok_or_else(|| user("error.file_gone"))?;
    Ok((name, fs::read(app.env().data.join(path)).map_err(|_| user("error.file_gone"))?))
}

pub fn save(app: &App, a: &Value) -> Rpc {
    sweep(app)?;
    let (name, bytes) = read(app, a["id"].as_i64().unwrap_or(0))?;
    let (stem, end) = name.rsplit_once('.').unwrap_or((&name, ""));
    Ok(json!({ "files": [hand_out(app, stem, end, &bytes)?] }))
}

/// Writes a file the person is to get. Gives its path under the data folder.
pub fn hand_out(app: &App, name: &str, end: &str, bytes: &[u8]) -> Out<String> {
    let name = clean_name(&if end.is_empty() { name.to_string() } else { format!("{}.{end}", name.replace(['/', '\\'], "-")) });
    let folder = format!("out/{}", unique());
    let data = app.env().data;
    fs::create_dir_all(data.join(&folder)).map_err(disk)?;
    fs::write(data.join(&folder).join(&name), bytes).map_err(disk)?;
    Ok(format!("{folder}/{name}"))
}

fn old(path: &Path) -> bool {
    path.metadata().and_then(|m| m.modified()).ok().and_then(|at| SystemTime::now().duration_since(at).ok()).is_some_and(|age| age > DAY)
}

/// Removes what nobody came back for in a day, and the files of what was deleted.
pub fn sweep(app: &App) -> Out<()> {
    let data = app.env().data;
    for folder in ["out", "uploads", "drops"] {
        let Ok(found) = fs::read_dir(data.join(folder)) else { continue };
        for path in found.filter_map(|e| Some(e.ok()?.path())).filter(|p| old(p)) {
            let gone = if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
            gone.map_err(disk)?;
        }
    }
    let mut left = vec![];
    app.write(|c| {
        c.execute("DELETE FROM files WHERE (owner_id = 0 AND owner IN ('doc', 'payment') AND at < ?1)
            OR (owner = 'doc' AND owner_id <> 0 AND owner_id NOT IN (SELECT id FROM docs)) OR (owner = 'payment' AND owner_id <> 0 AND owner_id NOT IN (SELECT id FROM payments))", [now_ms() - DAY.as_millis() as i64])?;
        left = db::all(c, "SELECT path FROM files", [], |r| r.get::<_, String>(0))?;
        Ok(Value::Null)
    })?;
    if let Ok(found) = fs::read_dir(data.join("files")) {
        for path in found.filter_map(|e| Some(e.ok()?.path())) {
            if old(&path) && !left.contains(&format!("files/{}", file_name(&path))) {
                fs::remove_file(&path).map_err(disk)?;
            }
        }
    }
    Ok(())
}

fn picture_kind(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xff, 0xd8, 0xff, ..] => Some("jpeg"),
        _ => None,
    }
}

pub fn image(bytes: &[u8]) -> Out<krilla::image::Image> {
    let bad = |e: String| {
        eprintln!("picture: {e}");
        user("error.picture")
    };
    match picture_kind(bytes) {
        Some("png") => krilla::image::Image::from_png(bytes.to_vec().into(), true).map_err(bad),
        Some(_) => krilla::image::Image::from_jpeg(bytes.to_vec().into(), true).map_err(bad),
        None => Err(user("error.picture")),
    }
}

/// Refuses a picture whose end is missing: every PDF with it would fail or show half of it.
fn whole_picture(bytes: &[u8]) -> Out<()> {
    let picture = image(bytes)?;
    let last = |mark: [u8; 2]| bytes.windows(2).rposition(|w| w == mark);
    let ended = picture_kind(bytes) == Some("png") || last([0xff, 0xd9]) > last([0xff, 0xda]);
    if ended && pdf::can_draw(&picture) { Ok(()) } else { Err(user("error.picture")) }
}

fn which(a: &Value) -> Out<&'static str> {
    match a["which"].as_str() {
        Some("logo") => Ok("logo"),
        Some("sign") => Ok("sign"),
        _ => Err(user("error.failed")),
    }
}

/// The logo or the signature of the company.
pub fn picture(app: &App, which: &str) -> Out<Option<Vec<u8>>> {
    let path: Option<String> = one(&app.db()?, "SELECT path FROM files WHERE owner = ?1 ORDER BY id DESC", [which], |r| r.get(0))?;
    path.map(|p| fs::read(app.env().data.join(p)).map_err(|_| user("error.file_gone"))).transpose()
}

pub fn image_set(app: &App, a: &Value) -> Rpc {
    let which = which(a)?;
    let upload = s(a, "upload");
    let new = if upload.is_empty() {
        None
    } else {
        let from = upload_path(app, &upload)?;
        if from.metadata().map_err(disk)?.len() > PICTURE {
            return Err(user("error.picture_large"));
        }
        whole_picture(&fs::read(&from).map_err(disk)?)?;
        Some(keep(app, &upload, PICTURE, "error.picture_large")?)
    };
    let mut before = vec![];
    app.write(|c| {
        before = db::all(c, "SELECT path FROM files WHERE owner = ?1", [which], |r| r.get::<_, String>(0))?;
        c.execute("DELETE FROM files WHERE owner = ?1", [which])?;
        if let Some((name, path, size)) = &new {
            c.execute("INSERT INTO files (owner, name, path, size, at) VALUES (?1, ?2, ?3, ?4, ?5)", (which, name, path, size, now_ms()))?;
        }
        bump(c)?;
        Ok(Value::Null)
    })?;
    before.iter().for_each(|path| discard(app, path));
    Ok(json!({}))
}

pub fn image_get(app: &App, a: &Value) -> Rpc {
    let bytes = picture(app, which(a)?)?;
    let src = bytes.and_then(|b| Some(format!("data:image/{};base64,{}", picture_kind(&b)?, BASE64.encode(&b))));
    Ok(json!({ "src": src }))
}

/// Syllables that make up more than half of any Korean text.
const USUAL: &str = "이다는을를의에가하고한은로서지해요기니자사대시도인리나수정부전일어상과스제보세주구장원관안녕합습드라면성명금액번호";

/// Text in whatever encoding a Korean or Japanese program wrote it.
pub fn decode(bytes: &[u8]) -> String {
    if let Some((encoding, _)) = encoding_rs::Encoding::for_bom(bytes) {
        return encoding.decode(bytes).0.into_owned();
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_string();
    }
    // The bytes of one often mean something in the others: the one with the most common characters of its language is right.
    let score = |text: &str, korean: bool| -> i64 {
        text.chars().map(|c| match c as u32 {
            0xFFFD => -50,
            // Chinese text read as Korean gives rare syllables, some Chinese characters and Chinese punctuation.
            0xAC00..=0xD7A3 if USUAL.contains(c) => 5,
            0xAC00..=0xD7A3 => if encoding_rs::EUC_KR.encode(&c.to_string()).0.iter().all(|b| *b > 0xA0) { 1 } else { -3 },
            0x3002 | 0xFF0C if korean => -3,
            0x4E00..=0x9FFF => if korean { -4 } else { 1 },
            0x3041..=0x30FF => 3,
            0xFF61..=0xFF9F | 0xE000..=0xF8FF => -4,
            _ => 0,
        }).sum()
    };
    let all = [encoding_rs::GBK, encoding_rs::EUC_JP, encoding_rs::SHIFT_JIS, encoding_rs::EUC_KR].map(|e| {
        let text = e.decode_without_bom_handling(bytes).0.into_owned();
        (score(&text, e == encoding_rs::EUC_KR), text)
    });
    let latin = encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes).0.into_owned();
    all.into_iter().max_by_key(|(score, _)| *score).filter(|(score, _)| *score > 0).map_or(latin, |(_, text)| text)
}

pub fn text(app: &App, a: &Value) -> Rpc {
    let path = upload_path(app, &s(a, "upload"))?;
    let end = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let text = match end.as_str() {
        "xlsx" | "xls" | "xlsm" | "xlsb" | "ods" => {
            let rows = table::workbook(&path)?.into_iter().flatten().map(|row| row.into_iter().map(|c| c.text).collect::<Vec<_>>().join("\t").trim_end().to_string());
            rows.filter(|r| !r.is_empty()).collect::<Vec<_>>().join("\n")
        }
        "eml" => mime::read(&fs::read(&path).map_err(disk)?),
        "txt" | "csv" | "tsv" | "md" | "" => decode(&fs::read(&path).map_err(disk)?),
        _ => return Err(user("error.file_kind")),
    };
    if text.contains('\0') {
        return Err(user("error.file_kind"));
    }
    Ok(json!({ "text": text.trim().chars().take(TEXT).collect::<String>() }))
}
