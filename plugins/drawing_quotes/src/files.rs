//! Drawings: what is uploaded, the pictures and texts of its pages, and the original. Everything lies in the plugin's data folder:
//! `uploads/<id>` while a file comes in, `files/<folder>` once it belongs to a part.
use crate::check::{self, choice, text_of};
use crate::num::int;
use crate::parts::{self, Part};
use crate::{lines, rules, sample};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use plugin_kit::rpc::{Fault, Out, Rpc, s, user};
use plugin_kit::rusqlite::{Connection, OptionalExtension};
use plugin_kit::serde_json::{Value, from_str, json};
use plugin_kit::{App, Env, db, now_ms};
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

pub const KINDS: [&str; 5] = ["pdf", "png", "jpg", "webp", "tiff"];
/// Pages that get a picture and are read. The screen draws later ones from the original.
pub const PAGES_READ: i64 = 10;
const LARGEST: i64 = 30 * 1024 * 1024;
const LARGEST_PIECE: usize = 1024 * 1024;
const LARGEST_PICTURE: usize = 20 * 1024 * 1024;
const MOST_PAGES: i64 = 5000;
const MOST_FILES: i64 = 20;
const MOST_TEXTS: usize = 20_000;
const LONGEST_TEXT: usize = 2000;
const WIDEST: i64 = 20_000;
const THUMBS: usize = 40;
/// Of a folder that is not there but made up with the sample.
pub const SAMPLE: &str = "sample:";

/// A piece of text on a page. The page is 1 wide and 1 high.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub s: String,
    pub b: [f64; 4],
}

impl Text {
    fn read(v: &Value) -> Option<Self> {
        let b = v["box"].as_array()?.iter().map(Value::as_f64).collect::<Option<Vec<f64>>>()?;
        Some(Text { s: v["s"].as_str()?.into(), b: b.try_into().ok()? })
    }
}

fn disk(e: std::io::Error) -> Fault {
    eprintln!("files: {e}");
    user("error.storage")
}

fn bad() -> Fault {
    user("error.bad_file")
}

fn uploads(env: &Env) -> PathBuf {
    env.data.join("uploads")
}

fn folder(env: &Env, name: &str) -> PathBuf {
    env.data.join("files").join(name)
}

/// The folder of an upload that has begun. The id comes from the screen, so it must be a plain name.
fn upload(env: &Env, args: &Value) -> Out<(PathBuf, Value)> {
    let id = s(args, "upload");
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        return Err(bad());
    }
    let dir = uploads(env).join(id);
    let about = fs::read_to_string(dir.join("about.json")).map_err(|e| if e.kind() == ErrorKind::NotFound { bad() } else { disk(e) })?;
    Ok((dir, from_str(&about).map_err(|_| bad())?))
}

/// Where the app puts what is dropped on the plugin's window.
fn drops(env: &Env) -> PathBuf {
    env.data.join("drops")
}

/// What was coming in when the plugin ended.
pub fn clean_uploads(env: &Env) {
    for dir in [uploads(env), drops(env)] {
        match fs::remove_dir_all(dir) {
            Err(e) if e.kind() != ErrorKind::NotFound => eprintln!("uploads: {e}"),
            _ => {}
        }
    }
}

/// Hands a dropped file to the screen, which uploads it like a chosen one, and removes the app's copy.
pub fn take_dropped(env: &Env, args: &Value) -> Rpc {
    let within = drops(env).canonicalize().map_err(|_| bad())?;
    let path = PathBuf::from(s(args, "path")).canonicalize().map_err(|_| bad())?;
    if !path.starts_with(&within) || !path.is_file() {
        return Err(bad());
    }
    let size = fs::metadata(&path).map_err(disk)?.len();
    let data = if size > LARGEST as u64 { Err(user("error.too_big")) } else { fs::read(&path).map_err(disk) };
    fs::remove_file(&path).map_err(disk)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(json!({ "name": name, "data": STANDARD.encode(data?) }))
}

fn room(c: &Connection, part: i64) -> Out<Part> {
    let p = parts::open(c, part)?;
    if db::count(c, "SELECT count(*) FROM files WHERE part_id = ?1", [part])? >= MOST_FILES { Err(user("error.too_many")) } else { Ok(p) }
}

pub fn start(app: &App, args: &Value) -> Rpc {
    let name = check::name_of(&args["name"], 200)?;
    let kind = choice(&args["kind"], &KINDS).map_err(|_| bad())?;
    let size = int(&args["size"]).filter(|n| *n > 0).ok_or_else(bad)?;
    if size > LARGEST {
        return Err(user("error.too_big"));
    }
    let part = int(&args["part"]);
    if let Some(part) = part {
        room(&app.db()?, part)?;
    }
    let id = plugin_kit::unique();
    let dir = uploads(&app.env()).join(&id);
    fs::create_dir_all(&dir).map_err(disk)?;
    fs::write(dir.join("about.json"), json!({ "name": name, "kind": kind, "size": size, "part": part }).to_string()).map_err(disk)?;
    Ok(json!({ "upload": id }))
}

fn decoded(v: &Value, most: usize) -> Out<Vec<u8>> {
    let text = v.as_str().ok_or_else(bad)?;
    let text = text.split_once("base64,").map_or(text, |(_, b)| b);
    if text.len() > most / 3 * 4 + 8 {
        return Err(user("error.too_big"));
    }
    STANDARD.decode(text).map_err(|_| bad())
}

pub fn data(env: &Env, args: &Value) -> Rpc {
    let (dir, about) = upload(env, args)?;
    let piece = decoded(&args["data"], LARGEST_PIECE)?;
    let mut file = OpenOptions::new().create(true).append(true).open(dir.join("original")).map_err(disk)?;
    let got = file.metadata().map_err(disk)?.len() + piece.len() as u64;
    if Some(got) > about["size"].as_u64() {
        return Err(bad());
    }
    file.write_all(&piece).map_err(disk)?;
    Ok(json!({ "got": got }))
}

fn texts_in(v: &Value) -> Out<Vec<Value>> {
    let all = v.as_array().map(Vec::as_slice).unwrap_or_default();
    if all.len() > MOST_TEXTS {
        return Err(user("error.too_many"));
    }
    all.iter().map(|t| {
        let t = Text::read(t).filter(|t| t.b.iter().all(|n| n.is_finite())).ok_or_else(bad)?;
        text_of(&json!(t.s), LONGEST_TEXT)?;
        Ok(json!({ "s": t.s, "box": t.b }))
    }).collect()
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

pub fn page(env: &Env, args: &Value) -> Rpc {
    let (dir, _) = upload(env, args)?;
    let within = |k: &str, most: i64| int(&args[k]).filter(|n| (1..=most).contains(n)).ok_or_else(bad);
    let (n, w, h) = (within("n", PAGES_READ)?, within("w", WIDEST)?, within("h", WIDEST)?);
    let picture = |k: &str| decoded(&args[k], LARGEST_PICTURE).and_then(|b| if b.starts_with(PNG) { Ok(b) } else { Err(bad()) });
    let image = picture("image")?;
    let texts = texts_in(&args["texts"])?;
    if !args["thumb"].is_null() {
        fs::write(dir.join("small.png"), picture("thumb")?).map_err(disk)?;
    }
    fs::write(dir.join(format!("{n}.png")), image).map_err(disk)?;
    fs::write(dir.join(format!("{n}.json")), json!({ "w": w, "h": h, "texts": texts }).to_string()).map_err(disk)?;
    Ok(json!({ "ok": true }))
}

/// Is the file what its name says? A PDF may have a little before its mark.
fn is_kind(kind: &str, start: &[u8]) -> bool {
    match kind {
        "pdf" => start.windows(5).any(|w| w == b"%PDF-"),
        "png" => start.starts_with(PNG),
        "jpg" => start.starts_with(b"\xff\xd8\xff"),
        "webp" => start.starts_with(b"RIFF") && start.get(8..12) == Some(b"WEBP"),
        _ => start.starts_with(b"II*\0") || start.starts_with(b"MM\0*") || start.starts_with(b"II+\0") || start.starts_with(b"MM\0+"),
    }
}

pub fn finish(app: &App, args: &Value) -> Rpc {
    let env = app.env();
    let (dir, about) = upload(&env, args)?;
    let pages = int(&args["pages"]).filter(|n| (1..=MOST_PAGES).contains(n)).ok_or_else(bad)?;
    let (name, kind, size) = (s(&about, "name"), s(&about, "kind"), int(&about["size"]).ok_or_else(bad)?);
    let mut start = vec![];
    let file = fs::File::open(dir.join("original")).map_err(|_| bad())?;
    if file.metadata().map_err(disk)?.len() != size as u64 {
        return Err(bad());
    }
    file.take(1024).read_to_end(&mut start).map_err(disk)?;
    if !is_kind(&kind, &start) {
        return Err(bad());
    }
    let mut read = vec![];
    for n in 1..=pages.min(PAGES_READ) {
        let page = fs::read_to_string(dir.join(format!("{n}.json"))).map_err(|_| bad())?;
        read.push((n, from_str::<Value>(&page).map_err(|_| bad())?));
    }
    let to = plugin_kit::unique();
    let target = folder(&env, &to);
    let done = app.write(|c| {
        let same = db::one(c, "SELECT p.id, p.number FROM files f JOIN parts p ON p.id = f.part_id WHERE f.name = ?1 AND f.size = ?2 AND p.sample = 0 ORDER BY f.id DESC LIMIT 1", (&name, size), |r| {
            Ok(json!({ "id": r.get::<_, i64>(0)?, "number": r.get::<_, String>(1)? }))
        })?;
        let part = match int(&about["part"]) {
            Some(part) => room(c, part)?.id,
            None => parts::insert(c, &json!({}), "drawing", "")?,
        };
        let file = add(c, part, &name, &kind, size, pages, &to, "unread")?;
        for (n, page) in &read {
            add_page(c, file, *n, page, false)?;
        }
        rules::look(c, &env, part)?;
        parts::touch(c, part)?;
        fs::create_dir_all(env.data.join("files")).and_then(|()| fs::rename(&dir, &target)).map_err(disk)?;
        Ok(json!({ "part": part, "file": file, "same": same }))
    });
    if done.is_err() {
        remove(&env, std::slice::from_ref(&to));
    }
    done
}

#[allow(clippy::too_many_arguments)]
pub fn add(c: &Connection, part: i64, name: &str, kind: &str, size: i64, pages: i64, folder: &str, state: &str) -> Out<i64> {
    c.execute(
        "INSERT INTO files (part_id, name, kind, size, pages, is_main, folder, state, at) VALUES (?1, ?2, ?3, ?4, ?5, NOT EXISTS (SELECT 1 FROM files WHERE part_id = ?1 AND is_main = 1), ?6, ?7, ?8)",
        (part, name, kind, size, pages, folder, state, now_ms()),
    )?;
    Ok(c.last_insert_rowid())
}

pub fn add_page(c: &Connection, file: i64, n: i64, page: &Value, read: bool) -> Out<()> {
    c.execute("INSERT INTO pages (file_id, n, w, h, texts, read) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", (file, n, int(&page["w"]), int(&page["h"]), page["texts"].to_string(), read))?;
    Ok(())
}

pub fn cancel(env: &Env, args: &Value) -> Rpc {
    let (dir, _) = upload(env, args)?;
    fs::remove_dir_all(dir).map_err(disk)?;
    Ok(json!({ "ok": true }))
}

pub fn of_part(c: &Connection, part: i64) -> Out<Vec<Value>> {
    let files = db::all(c, "SELECT id, name, kind, size, pages, is_main, state, way FROM files WHERE part_id = ?1 ORDER BY is_main DESC, id", [part], |r| {
        let pages: i64 = r.get(4)?;
        Ok((r.get::<_, i64>(0)?, json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "size": r.get::<_, i64>(3)?, "pages": pages,
            "is_main": r.get::<_, bool>(5)?, "state": r.get::<_, String>(6)?, "way": r.get::<_, Option<String>>(7)?, "to_read": pages.min(PAGES_READ) })))
    })?;
    files.into_iter().map(|(id, mut f)| {
        let pages = db::all(c, "SELECT n, w, h, read FROM pages WHERE file_id = ?1 ORDER BY n", [id], |r| {
            Ok(json!({ "n": r.get::<_, i64>(0)?, "w": r.get::<_, i64>(1)?, "h": r.get::<_, i64>(2)?, "read": r.get::<_, bool>(3)? }))
        })?;
        f["read_pages"] = json!(pages.iter().filter(|p| p["read"] == true).count());
        f["page"] = json!(pages);
        Ok(f)
    }).collect()
}

struct Kept {
    part: i64,
    name: String,
    kind: String,
    folder: String,
    main: bool,
}

fn kept(c: &Connection, file: i64) -> Out<Kept> {
    db::one(c, "SELECT part_id, name, kind, folder, is_main FROM files WHERE id = ?1", [file], |r| Ok(Kept { part: r.get(0)?, name: r.get(1)?, kind: r.get(2)?, folder: r.get(3)?, main: r.get(4)? }))?
        .ok_or_else(|| user("error.gone"))
}

/// `what`: `original`, `small.png` or `<n>.png`.
fn bytes(env: &Env, from: &str, what: &str) -> Out<Vec<u8>> {
    if let Some(id) = from.strip_prefix(SAMPLE) {
        return sample::file(id, what).map(<[u8]>::to_vec).ok_or_else(|| user("error.gone"));
    }
    fs::read(folder(env, from).join(what)).map_err(|e| if e.kind() == ErrorKind::NotFound { user("error.gone") } else { disk(e) })
}

pub fn page_png(app: &App, file: i64, n: i64) -> Out<Vec<u8>> {
    let from = kept(&app.db()?, file)?.folder;
    bytes(&app.env(), &from, &format!("{n}.png"))
}

pub fn texts(c: &Connection, file: i64, n: i64) -> Out<Vec<Text>> {
    let found: Option<Value> = db::one(c, "SELECT texts FROM pages WHERE file_id = ?1 AND n = ?2", (file, n), |r| check::json_col(r, "texts"))?;
    Ok(found.iter().filter_map(Value::as_array).flatten().filter_map(Text::read).collect())
}

fn png_url(b: &[u8]) -> String {
    format!("data:image/png;base64,{}", STANDARD.encode(b))
}

pub fn page_image(app: &App, args: &Value) -> Rpc {
    let (file, n) = (check::id(args, "file")?, check::id(args, "n")?);
    let found = db::one(&app.db()?, "SELECT w, h, texts FROM pages WHERE file_id = ?1 AND n = ?2", (file, n), |r| {
        Ok(json!({ "w": r.get::<_, i64>(0)?, "h": r.get::<_, i64>(1)?, "texts": check::json_col(r, "texts")? }))
    })?;
    let mut out = found.ok_or_else(|| user("error.gone"))?;
    out["data"] = json!(png_url(&page_png(app, file, n)?));
    Ok(out)
}

pub fn original(app: &App, file: i64) -> Rpc {
    let f = kept(&app.db()?, file)?;
    let data = bytes(&app.env(), &f.folder, "original")?;
    Ok(json!({ "name": f.name, "kind": f.kind, "data": STANDARD.encode(data) }))
}

/// A file without a small picture is left out.
pub fn thumbs(app: &App, args: &Value) -> Rpc {
    let ids: Vec<i64> = args["files"].as_array().into_iter().flatten().filter_map(int).collect();
    if ids.len() > THUMBS {
        return Err(user("error.too_many"));
    }
    let (c, env) = (app.db()?, app.env());
    let mut out = json!({});
    for id in ids {
        let from: Option<String> = c.query_row("SELECT folder FROM files WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        if let Some(b) = from.and_then(|f| bytes(&env, &f, "small.png").ok()) {
            out[id.to_string()] = json!(png_url(&b));
        }
    }
    Ok(out)
}

pub fn set_main(c: &Connection, id: i64) -> Rpc {
    let f = kept(c, id)?;
    parts::open(c, f.part)?;
    c.execute("UPDATE files SET is_main = (id = ?2) WHERE part_id = ?1", (f.part, id))?;
    parts::touch(c, f.part)?;
    parts::full(c, f.part)
}

/// Gives the part, and the folder nothing refers to any more.
pub fn delete(c: &Connection, env: &Env, id: i64) -> Out<(i64, Vec<String>)> {
    let f = kept(c, id)?;
    parts::open(c, f.part)?;
    c.execute("DELETE FROM files WHERE id = ?1", [id])?;
    if f.main {
        c.execute("UPDATE files SET is_main = 1 WHERE id = (SELECT min(id) FROM files WHERE part_id = ?1)", [f.part])?;
    }
    rules::look(c, env, f.part)?;
    parts::touch(c, f.part)?;
    lines::settle(c, f.part)?;
    Ok((f.part, vec![f.folder]))
}

pub fn folders(c: &Connection, part: i64) -> Out<Vec<String>> {
    Ok(db::all(c, "SELECT folder FROM files WHERE part_id = ?1", [part], |r| r.get(0))?)
}

pub fn remove(env: &Env, folders: &[String]) {
    for f in folders.iter().filter(|f| !f.starts_with(SAMPLE)) {
        remove_dir(&folder(env, f));
    }
}

fn remove_dir(dir: &Path) {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != ErrorKind::NotFound => eprintln!("files: {e}"),
        _ => {}
    }
}

/// Folders of parts that are gone. Holds the storage while it looks, so that no upload ends in between.
pub fn sweep(app: &App) -> Out<()> {
    let env = app.env();
    let Ok(dirs) = fs::read_dir(env.data.join("files")) else { return Ok(()) };
    let there: Vec<_> = dirs.flatten().filter_map(|d| d.file_name().into_string().ok()).collect();
    if there.is_empty() {
        return Ok(());
    }
    app.write(|c| {
        for name in &there {
            if db::count(c, "SELECT count(*) FROM files WHERE folder = ?1", [name])? == 0 {
                remove_dir(&folder(&env, name));
            }
        }
        Ok(Value::Null)
    })
    .map(|_| ())
}
