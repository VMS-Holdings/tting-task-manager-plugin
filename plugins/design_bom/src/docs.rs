//! Drawings and other files: uploads in pieces, the store with each content once, links to items, and files handed to the person.
use crate::app::{Cx, no};
use crate::history::{self, Mark};
use crate::items;
use crate::model::{self, Briefs, Item, free, id, item, rows};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use plugin_kit::rpc::{Fault, Out, Rpc, s, user};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{Env, db};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const MOST_BYTES: u64 = 100 * 1024 * 1024;
const A_DAY: Duration = Duration::from_secs(24 * 60 * 60);

fn storage(e: std::io::Error) -> Fault {
    eprintln!("files: {e}");
    user("error.storage")
}

fn gone<E>(_: E) -> Fault {
    user("error.file_gone")
}

// ---------- names and kinds ----------
pub fn ext(name: &str) -> String {
    name.rsplit_once('.').map(|x| x.1.to_lowercase()).filter(|e| e.len() <= 8).unwrap_or_default()
}

fn mime(name: &str) -> Option<&'static str> {
    Some(match ext(name).as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        _ => return None,
    })
}

fn sniffed(bytes: &[u8]) -> Option<&'static str> {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_lowercase();
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ if head.contains("<svg") => Some("image/svg+xml"),
        _ => None,
    }
}

/// A file name every system takes.
pub fn safe_name(name: &str) -> String {
    let clean: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let (stem, tail) = clean.rsplit_once('.').filter(|(_, e)| (1..=8).contains(&e.len()) && !e.contains(' ')).unwrap_or((&clean, ""));
    let mut short = String::new();
    // File systems count bytes, up to 255.
    for c in stem.trim_matches([' ', '.']).chars() {
        if short.len() + c.len_utf8() > 180 {
            break;
        }
        short.push(c);
    }
    let short = short.trim_end_matches([' ', '.']);
    let base = short.split('.').next().unwrap_or_default().to_uppercase();
    let device = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL") || base.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT")) && base.ends_with(|c: char| c.is_ascii_digit());
    let short = if short.is_empty() { "file".into() } else if device { format!("_{short}") } else { short.to_string() };
    if tail.is_empty() { short } else { format!("{short}.{tail}") }
}

/// Writes a file for the screen to save in the Downloads folder and gives its place in the data folder.
pub fn hand_out(env: &Env, name: &str, bytes: &[u8]) -> Out<String> {
    let (dir, name) = (env.data.join("out"), safe_name(name));
    fs::create_dir_all(&dir).and_then(|()| fs::write(dir.join(&name), bytes)).map_err(storage)?;
    Ok(format!("out/{name}"))
}

// ---------- uploads ----------
fn part_path(env: &Env, a: &Value) -> Out<PathBuf> {
    let token = s(a, "token");
    let fine = (1..=64).contains(&token.len()) && token.bytes().all(|b| b.is_ascii_hexdigit());
    if fine { Ok(env.data.join("tmp").join(token)) } else { Err(user("error.file_gone")) }
}

/// One piece of an upload. Pieces come in order, and piece 0 starts over.
pub fn part(env: &Env, a: &Value) -> Rpc {
    let path = part_path(env, a)?;
    let count = path.with_extension("n");
    let n = a["n"].as_u64().ok_or(user("error.file_gone"))?;
    let bytes = STANDARD.decode(a["base64"].as_str().unwrap_or_default()).map_err(gone)?;
    if n == 0 {
        fs::create_dir_all(env.data.join("tmp")).and_then(|()| fs::write(&path, [])).map_err(storage)?;
    } else if fs::read_to_string(&count).ok().and_then(|t| t.parse().ok()) != Some(n) {
        return Err(user("error.file_gone"));
    }
    let size = fs::metadata(&path).map_err(gone)?.len() + bytes.len() as u64;
    if size > MOST_BYTES {
        let _ = fs::remove_file(&path).and_then(|()| fs::remove_file(&count));
        return Err(user("error.file_big"));
    }
    let mut file = fs::OpenOptions::new().append(true).open(&path).map_err(gone)?;
    file.write_all(&bytes).and_then(|()| fs::write(&count, (n + 1).to_string())).map_err(storage)?;
    Ok(json!({ "size": size }))
}

/// A file the app put into the data folder. Nothing outside it is read, also not through a link.
fn dropped(env: &Env, path: &str) -> Out<PathBuf> {
    let home = env.data.canonicalize().map_err(gone)?;
    let given = Path::new(path);
    let full = if given.is_absolute() { given.to_path_buf() } else { home.join(given) };
    let full = full.canonicalize().map_err(gone)?;
    if full.starts_with(&home) && full.is_file() { Ok(full) } else { Err(user("error.file_gone")) }
}

/// The name and content of an `upload` argument.
pub fn upload_bytes(env: &Env, up: &Value) -> Out<(String, Vec<u8>)> {
    let path = if up["path"].is_string() { dropped(env, &s(up, "path"))? } else { part_path(env, up)? };
    let given = s(up, "name");
    let name = given.rsplit(['/', '\\']).next().filter(|n| !n.is_empty()).map(String::from);
    let name = name.or_else(|| Some(path.file_name()?.to_string_lossy().into_owned())).unwrap_or_default();
    match fs::metadata(&path).map_err(gone)?.len() {
        0 => Err(user("error.file_empty")),
        n if n > MOST_BYTES => Err(user("error.file_big")),
        _ => Ok((name.chars().filter(|c| !c.is_control()).take(200).collect(), fs::read(&path).map_err(gone)?)),
    }
}

pub fn sweep(env: &Env) {
    let _ = fs::remove_dir_all(env.data.join("out"));
    let old = |e: &fs::DirEntry| e.metadata().and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).is_ok_and(|d| d > A_DAY));
    for dir in ["tmp", "drops"] {
        for e in fs::read_dir(env.data.join(dir)).into_iter().flatten().flatten().filter(old) {
            let _ = if e.path().is_dir() { fs::remove_dir_all(e.path()) } else { fs::remove_file(e.path()) };
        }
    }
}

// ---------- the store ----------
/// Keeps a content and gives its fingerprint. The same content is kept once.
pub fn store(env: &Env, bytes: &[u8]) -> Out<String> {
    let sha: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    let dir = env.data.join("files");
    let path = dir.join(&sha);
    if !path.is_file() {
        // Written beside and moved, so that a file with this name is always whole.
        let half = dir.join(format!("{sha}.{}", plugin_kit::unique()));
        fs::create_dir_all(&dir).and_then(|()| fs::write(&half, bytes)).and_then(|()| fs::rename(&half, &path)).map_err(storage)?;
    }
    Ok(sha)
}

pub fn stored(env: &Env, sha: &str) -> Out<Vec<u8>> {
    let fine = sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit());
    if fine { fs::read(env.data.join("files").join(sha)).map_err(gone) } else { Err(user("error.file_gone")) }
}

pub fn store_picture(cx: &Cx, up: &Value) -> Out<String> {
    let (_, bytes) = upload_bytes(&cx.env, up)?;
    sniffed(&bytes).ok_or(user("error.not_photo"))?;
    store(&cx.env, &bytes)
}

fn one_file(cx: &Cx, doc: i64, n: Option<i64>) -> Rpc {
    let n = n.or(item(cx, doc)?.file);
    Some(history::file_of(cx, doc, n)?).filter(|f| !f.is_null()).ok_or(user("error.file_gone"))
}

pub fn data(cx: &Cx, a: &Value) -> Rpc {
    let (name, sha) = match a["doc"].as_i64() {
        Some(doc) => {
            let f = one_file(cx, doc, a["n"].as_i64())?;
            (s(&f, "name"), s(&f, "sha"))
        }
        None => (String::new(), s(a, "sha")),
    };
    if !name.is_empty() && mime(&name).is_none() {
        return Err(user("error.not_picture"));
    }
    let bytes = stored(&cx.env, &sha)?;
    let mime = mime(&name).or_else(|| sniffed(&bytes)).ok_or(user("error.not_picture"))?;
    Ok(json!({ "name": name, "mime": mime, "base64": STANDARD.encode(bytes) }))
}

/// Puts a file on a drawing as its newest one. `None`: it is the same as the one now.
pub fn put_file(cx: &Cx, doc: &Item, name: &str, bytes: &[u8], memo: &str) -> Out<Option<i64>> {
    let sha = store(&cx.env, bytes)?;
    if doc.file.is_some() && history::file_of(cx, doc.id, doc.file)?["sha"] == sha.as_str() {
        return Ok(None);
    }
    add_file(cx, doc, name, bytes.len() as i64, &sha, memo).map(Some)
}

fn add_file(cx: &Cx, doc: &Item, name: &str, size: i64, sha: &str, memo: &str) -> Out<i64> {
    let n = db::count(cx.c, "SELECT coalesce(max(n), 0) + 1 FROM files WHERE doc = ?1", [doc.id])?;
    let memo: String = memo.chars().take(500).collect();
    cx.c.execute(
        "INSERT INTO files (doc, n, name, size, sha, memo, at, by) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        (doc.id, n, name, size, sha, memo, cx.at, cx.by),
    )?;
    cx.c.execute("UPDATE items SET file = ?2 WHERE id = ?1", (doc.id, n))?;
    drawn_now(cx, doc.id)?;
    Ok(n)
}

/// Notes that a drawing shows the last release of the item it is of.
pub fn drawn_now(cx: &Cx, doc: i64) -> Out<()> {
    cx.c.execute("UPDATE items SET draws_rev = (SELECT r.rev FROM items d JOIN releases r ON r.id = d.rel WHERE d.id = items.draws) WHERE id = ?1", [doc])?;
    Ok(())
}

/// A copy of a drawing starts with the file the first one has now.
pub fn copy_file(cx: &Cx, from: &Item, to: i64) -> Out<()> {
    let f = history::file_of(cx, from.id, from.file)?;
    if f.is_null() {
        return Ok(());
    }
    add_file(cx, &item(cx, to)?, &s(&f, "name"), f["size"].as_i64().unwrap_or(0), &s(&f, "sha"), "").map(|_| ())
}

// ---------- drawings of an item ----------
/// `DocRow`s of the item as it is now, or as it was in `then`.
pub fn rows_of(cx: &Cx, me: i64, then: &Value, live: bool) -> Out<Vec<Value>> {
    let briefs = Briefs::new(cx);
    let one = |r: &Value| {
        let doc = r["item"].as_i64().unwrap_or(0);
        let b = briefs.kept(doc, r);
        let (pin, rev) = (r["pin"].as_i64(), s(r, "rev"));
        // Rows written down before these two were kept have the ones of now.
        let d = item(cx, doc).ok().filter(|_| live || r.get("draws").is_none());
        let (draws, drawn) = match &d {
            Some(d) => (history::named(cx, d.draws)?, json!(d.draws_rev)),
            None => (r["draws"].clone(), r["draws_rev"].clone()),
        };
        let ahead = live && draws["id"] == me && !drawn.is_null() && briefs.get(me)?["last"]["rev"] != drawn;
        let stale = if ahead { drawn.clone() } else { Value::Null };
        let newer = if live { crate::bom::newer(pin, &rev, &b["last"]) } else { Value::Null };
        Ok(json!({ "link": r["link"], "item": b, "file": r["file"], "pin": pin, "rev": rev, "newer": newer, "draws": draws, "draws_rev": drawn, "stale": stale }))
    };
    rows(then, "docs").iter().map(one).collect()
}

fn doc_item(cx: &Cx, id: i64) -> Out<Item> {
    let i = free(cx, id)?;
    if i.kind() == "doc" { Ok(i) } else { Err(user("error.not_doc")) }
}

fn link_one(cx: &Cx, me: i64, doc: i64) -> Out<()> {
    cx.c.execute(
        "INSERT INTO links (item, doc, pos) SELECT ?1, ?2, (SELECT coalesce(max(pos), 0) + 1 FROM links WHERE item = ?1) ON CONFLICT (item, doc) DO NOTHING",
        (me, doc),
    )?;
    Ok(())
}

/// A refusal that names the row it is about.
fn in_row(at: usize, f: Fault) -> Fault {
    let (key, vars) = f.1.split_once('|').map_or((f.1.as_str(), json!({})), |(k, v)| (k, model::parsed(v)));
    let mut vars = vars;
    vars["row"] = json!(at);
    Fault(f.0, format!("{key}|{vars}"))
}

struct NewDoc<'a> {
    row: &'a Value,
    name: String,
    ext: String,
    rev: String,
}

/// Everything typed for the new drawings is right, or none is made.
fn read_rows<'a>(cx: &Cx, list: &'a [Value]) -> Out<Vec<NewDoc<'a>>> {
    let mut out: Vec<NewDoc> = vec![];
    for (at, row) in list.iter().enumerate() {
        let typed = s(row, "name");
        let name = if typed.is_empty() { s(&row["upload"], "name").chars().take(120).collect() } else { items::name_of(row).map_err(|f| in_row(at, f))? };
        let ext = items::ext_of(cx, &json!({ "ext": row["number"] }), None).map_err(|f| in_row(at, f))?;
        if let Some(first) = out.iter().find(|x| !ext.is_empty() && x.ext.to_lowercase() == ext.to_lowercase()) {
            return Err(no("ext_used", json!({ "ext": ext, "name": first.name, "row": at })));
        }
        let rev = model::rev_typed(&s(row, "rev"));
        if !model::rev_fits("design", &rev) {
            return Err(no("rev_bad", json!({ "rev": rev, "row": at })));
        }
        out.push(NewDoc { row, name, ext, rev });
    }
    Ok(out)
}

fn add_one(cx: &Cx, me: i64, new: &NewDoc) -> Out<i64> {
    let r = new.row;
    let (name, bytes) = upload_bytes(&cx.env, &r["upload"])?;
    let doc = items::create(cx, &json!({ "name": new.name, "category": "doc", "ext": new.ext }))?;
    let draws = match r.get("draws") {
        None => Some(me),
        Some(d) => d.as_i64(),
    };
    history::edit(cx, doc, Mark { log: None, ..Mark::default() }, || {
        cx.c.execute("UPDATE items SET draws = ?2, rev = ?3 WHERE id = ?1", (doc, draws, &new.rev))?;
        put_file(cx, &item(cx, doc)?, &name, &bytes, &s(r, "memo")).map(|_| ())
    })?;
    Ok(doc)
}

pub fn add(cx: &Cx, a: &Value) -> Rpc {
    let me = free(cx, id(a, "item")?)?.id;
    let new = read_rows(cx, rows(a, "rows"))?;
    let mut ids = vec![];
    history::edit(cx, me, Mark::default(), || {
        for r in &new {
            let doc = add_one(cx, me, r)?;
            link_one(cx, me, doc)?;
            ids.push(doc);
        }
        Ok(())
    })?;
    Ok(json!({ "ids": ids }))
}

pub fn link(cx: &Cx, a: &Value) -> Rpc {
    let me = free(cx, id(a, "item")?)?.id;
    history::edit(cx, me, Mark::default(), || {
        for doc in rows(a, "docs").iter().filter_map(Value::as_i64) {
            if doc == me {
                return Err(user("error.self"));
            }
            if item(cx, doc)?.kind() != "doc" {
                return Err(user("error.not_doc"));
            }
            link_one(cx, me, doc)?;
        }
        Ok(())
    })?;
    Ok(json!({}))
}

fn linked(cx: &Cx, a: &Value) -> Out<(i64, i64, i64)> {
    let row = db::one(cx.c, "SELECT id, item, doc FROM links WHERE id = ?1", [id(a, "link")?], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let row: (i64, i64, i64) = row.ok_or(user("error.gone"))?;
    free(cx, row.1)?;
    Ok(row)
}

pub fn unlink(cx: &Cx, a: &Value) -> Rpc {
    let (link, me, _) = linked(cx, a)?;
    history::edit(cx, me, Mark::default(), || {
        cx.c.execute("DELETE FROM links WHERE id = ?1", [link])?;
        Ok(())
    })?;
    Ok(json!({}))
}

pub fn pin(cx: &Cx, a: &Value) -> Rpc {
    let (link, me, doc) = linked(cx, a)?;
    let pin = a["pin"].as_i64();
    if let Some(pin) = pin {
        db::one(cx.c, "SELECT 1 FROM releases WHERE id = ?1 AND item = ?2", (pin, doc), |_| Ok(()))?.ok_or(user("error.gone"))?;
    }
    history::edit(cx, me, Mark::default(), || {
        cx.c.execute("UPDATE links SET pin = ?2 WHERE id = ?1", (link, pin))?;
        Ok(())
    })?;
    Ok(json!({}))
}

pub fn draws(cx: &Cx, a: &Value) -> Rpc {
    let doc = doc_item(cx, id(a, "doc")?)?;
    let of = a["draws"].as_i64();
    if of == Some(doc.id) {
        return Err(user("error.self"));
    }
    if let Some(of) = of {
        item(cx, of)?;
    }
    history::edit(cx, doc.id, Mark::default(), || {
        cx.c.execute("UPDATE items SET draws = ?2 WHERE id = ?1", (doc.id, of))?;
        drawn_now(cx, doc.id)
    })?;
    Ok(json!({}))
}

/// The drawing still fits the item although the item went on.
pub fn still(cx: &Cx, a: &Value) -> Rpc {
    let doc = doc_item(cx, id(a, "doc")?)?;
    history::edit(cx, doc.id, Mark::default(), || drawn_now(cx, doc.id))?;
    Ok(json!({}))
}

// ---------- files of a drawing ----------
pub fn file(cx: &Cx, a: &Value) -> Rpc {
    let doc = doc_item(cx, id(a, "doc")?)?;
    let (name, bytes) = upload_bytes(&cx.env, &a["upload"])?;
    let mut n = None;
    history::edit(cx, doc.id, Mark { log: Some("doc_file"), ..Mark::default() }, || {
        n = put_file(cx, &doc, &name, &bytes, &s(a, "memo"))?;
        Ok(())
    })?;
    Ok(n.map_or_else(|| json!({ "same": true }), |n| json!({ "n": n })))
}

/// The content of an older file becomes the newest one. The older one stays.
pub fn restore(cx: &Cx, a: &Value) -> Rpc {
    let doc = doc_item(cx, id(a, "doc")?)?;
    let n = id(a, "n")?;
    let f = one_file(cx, doc.id, Some(n))?;
    if history::file_of(cx, doc.id, doc.file)?["sha"] == f["sha"] {
        return Ok(json!({ "same": true }));
    }
    let memo = cx.t("memo.restored", &[("n", n.to_string())]);
    let mut new = 0;
    history::edit(cx, doc.id, Mark { log: Some("doc_file"), ..Mark::default() }, || {
        new = add_file(cx, &doc, &s(&f, "name"), f["size"].as_i64().unwrap_or(0), &s(&f, "sha"), &memo)?;
        Ok(())
    })?;
    Ok(json!({ "n": new }))
}

pub fn take(cx: &Cx, a: &Value) -> Rpc {
    let f = one_file(cx, id(a, "doc")?, a["n"].as_i64())?;
    Ok(json!({ "files": [hand_out(&cx.env, &s(&f, "name"), &stored(&cx.env, &s(&f, "sha"))?)?] }))
}

/// The drawing at one moment: the item it was of, the number of its file, and the highest number a file had by then.
fn moment(cx: &Cx, doc: &Item, hist: Option<i64>) -> Out<(Value, Option<i64>, i64)> {
    let then = history::snap_at(cx, doc.id, hist)?;
    let last = "SELECT coalesce(max(json_extract(snap, '$.file.n')), 0) FROM history WHERE item = ?1 AND id <= ?2";
    let last = if hist.is_some() { db::count(cx.c, last, (doc.id, hist))? } else { i64::MAX };
    let now = then["file"]["n"].as_i64();
    Ok((then, now, last))
}

pub fn files(cx: &Cx, a: &Value) -> Rpc {
    let doc = item(cx, id(a, "doc")?)?;
    let hist = a["hist"].as_i64();
    let (then, now, last) = moment(cx, &doc, hist)?;
    let briefs = Briefs::new(cx);
    let sql = "SELECT n, name, size, sha, memo, at, by FROM files WHERE doc = ?1 AND n <= ?2 ORDER BY n DESC";
    let all: Vec<Value> = db::all(cx.c, sql, (doc.id, last), |r| {
        let (n, name): (i64, String) = (r.get(0)?, r.get(1)?);
        Ok(json!({ "n": n, "size": r.get::<_, i64>(2)?, "sha": r.get::<_, String>(3)?, "memo": r.get::<_, String>(4)?, "at": r.get::<_, i64>(5)?,
            "by": r.get::<_, String>(6)?, "now": now == Some(n), "picture": mime(&name).is_some(), "name": name }))
    })?;
    let mut b = briefs.get(doc.id)?;
    for k in ["name", "ext", "rev", "status"].into_iter().filter(|_| hist.is_some()) {
        b[k] = then[k].clone();
    }
    let used = model::ids(cx, "SELECT item FROM links WHERE doc = ?1 ORDER BY item", &[doc.id.into()])?;
    Ok(json!({ "doc": b, "draws": then["draws"], "draws_rev": then["draws_rev"], "rows": all, "used_in": briefs.all(&used)? }))
}
