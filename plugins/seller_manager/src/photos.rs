//! Pictures of products. The screen makes them small enough before it hands them over.
use crate::app::App;
use crate::db;
use crate::hosting;
use crate::market::Shop;
use crate::market::naver::Naver;
use crate::net::Req;
use crate::reg::{PhotoHost, Seller};
use crate::rpc::{Bad, Fault, Out, Rpc, n, s, user};
use crate::stores;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chrono::Utc;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::PathBuf;

const MAX_BYTES: usize = 10 << 20;
/// A picture is dropped when nothing has used it for this long.
const UNUSED: i64 = 24 * 60 * 60;

pub fn dir(app: &App) -> PathBuf {
    app.data().join("photos")
}

/// The kind of picture, by its first bytes.
fn kind(b: &[u8]) -> Option<(&'static str, &'static str)> {
    match b {
        [0xff, 0xd8, 0xff, ..] => Some(("jpg", "image/jpeg")),
        [0x89, b'P', b'N', b'G', ..] => Some(("png", "image/png")),
        [b'G', b'I', b'F', b'8', ..] => Some(("gif", "image/gif")),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some(("webp", "image/webp")),
        _ => None,
    }
}

fn data_url(bytes: &[u8]) -> Out<String> {
    let (_, mime) = kind(bytes).ok_or_else(|| user("error.photo"))?;
    Ok(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

pub fn is_picture(bytes: &[u8]) -> bool {
    kind(bytes).is_some()
}

pub fn decoded(b64: &str) -> Out<Vec<u8>> {
    STANDARD.decode(b64).map_err(|_| user("error.photo"))
}

pub fn bytes_of(url: &str) -> Out<Vec<u8>> {
    let b = decoded(url.split_once("base64,").ok_or_else(|| user("error.photo"))?.1)?;
    if b.len() > MAX_BYTES { Err(user("error.photo_big")) } else { Ok(b) }
}

pub fn path(app: &App, id: i64) -> Out<PathBuf> {
    let ext: Option<String> = db::one(&app.db()?, "SELECT ext FROM photos WHERE id = ?1", [id], |r| r.get(0))?;
    Ok(dir(app).join(format!("{id}.{}", ext.ok_or_else(|| user("error.photo_gone"))?)))
}

pub fn read(app: &App, id: i64) -> Out<Vec<u8>> {
    std::fs::read(path(app, id)?).map_err(|_| user("error.photo_gone"))
}

pub fn add(app: &App, args: &Value) -> Rpc {
    let bytes = bytes_of(&s(args, "data"))?;
    let (ext, _) = kind(&bytes).filter(|k| ["jpg", "png"].contains(&k.0)).ok_or_else(|| user("error.photo"))?;
    let c = app.db()?;
    c.execute(
        "INSERT INTO photos (ext, w, h, thumb, made_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![ext, n(args, "w"), n(args, "h"), s(args, "thumb"), Utc::now().timestamp()],
    )?;
    let id = c.last_insert_rowid();
    let kept = std::fs::create_dir_all(dir(app)).and_then(|()| std::fs::write(dir(app).join(format!("{id}.{ext}")), bytes));
    if kept.is_err() {
        c.execute("DELETE FROM photos WHERE id = ?1", [id])?;
        return Err(user("error.storage"));
    }
    Ok(json!({ "id": id }))
}

pub fn get(app: &App, args: &Value) -> Rpc {
    Ok(json!({ "data": data_url(&read(app, n(args, "id"))?)? }))
}

pub fn thumbs(app: &App, args: &Value) -> Rpc {
    let ids: Vec<i64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    let c = app.db()?;
    let rows = ids.iter().filter_map(|id| db::one(&c, "SELECT id, w, h, thumb, public_url FROM photos WHERE id = ?1", [id], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "w": r.get::<_, i64>(1)?, "h": r.get::<_, i64>(2)?, "thumb": r.get::<_, String>(3)?, "address": r.get::<_, String>(4)? }))).transpose());
    Ok(json!({ "photos": rows.collect::<rusqlite::Result<Vec<_>>>()? }))
}

/// A picture file dropped on the window.
pub fn open(app: &App, args: &Value) -> Rpc {
    let bytes = std::fs::read(app.dropped(&s(args, "path"))?).map_err(|_| user("error.file"))?;
    Ok(json!({ "data": data_url(&bytes)? }))
}

/// A picture from a public page. The screen draws it again and hands it back through `add`.
pub fn fetch(app: &App, args: &Value) -> Rpc {
    let url = s(args, "url");
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(user("error.photo"));
    }
    let r = app.http.send(Req::get(url).public().header("Accept", "image/*")).map_err(|_| user("error.photo_fetch"))?;
    if r.status != 200 || r.body.len() > MAX_BYTES {
        return Err(user("error.photo_fetch"));
    }
    Ok(json!({ "data": data_url(&r.body)? }))
}

pub fn at_naver(app: &App, naver: &Naver<'_>, ids: &[i64]) -> Result<Vec<String>, Bad> {
    ids.iter()
        .map(|id| {
            let kept: Option<String> = db::one(&app.db()?, "SELECT url FROM photos WHERE id = ?1", [id], |r| r.get(0))?;
            match kept.ok_or_else(|| user("error.photo_gone"))? {
                url if !url.is_empty() => Ok(url),
                _ => {
                    let bytes = read(app, *id)?;
                    let (ext, mime) = kind(&bytes).ok_or_else(|| user("error.photo"))?;
                    let url = naver.upload(&format!("{id}.{ext}"), mime, &bytes)?;
                    app.db()?.execute("UPDATE photos SET url = ?2 WHERE id = ?1", params![id, url])?;
                    Ok(url)
                }
            }
        })
        .collect()
}

/// Addresses anyone can open, at the place the seller chose. They belong to the photo, so no other store has to be connected for them.
pub fn at_place(app: &App, ids: &[i64]) -> Result<Vec<String>, Bad> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let seller = Seller::load(&app.db()?)?;
    match (seller.photo_place.as_str(), &seller.photo_host) {
        ("naver", _) => {
            let store = stores::all(&app.db()?)?.into_iter().find(|s| s.market == "naver" && s.state == "ok").ok_or_else(|| user("error.need_photo_place"))?;
            match stores::open(app, store.id)?.1 {
                Shop::Naver(naver) => at_naver(app, &naver, ids),
                Shop::Coupang(_) => Err(user("error.need_photo_place").into()),
            }
        }
        ("ftp", Some(host)) => at_host(app, host, ids),
        ("paste", _) => ids.iter().map(|id| Ok(Some(public_url(app, *id)?).filter(|u| !u.is_empty()).ok_or_else(|| user("error.need_address"))?)).collect(),
        _ => Err(user("error.need_photo_place").into()),
    }
}

fn public_url(app: &App, id: i64) -> Out<String> {
    db::one(&app.db()?, "SELECT public_url FROM photos WHERE id = ?1", [id], |r| r.get(0))?.ok_or_else(|| user("error.photo_gone"))
}

fn keep_public(app: &App, id: i64, url: &str) -> Out<()> {
    app.db()?.execute("UPDATE photos SET public_url = ?2 WHERE id = ?1", params![id, url])?;
    Ok(())
}

/// Named by what is in it, so a photo sent twice stays one file and never replaces another.
fn at_host(app: &App, host: &PhotoHost, ids: &[i64]) -> Result<Vec<String>, Bad> {
    let (mut urls, mut files, mut fresh) = (vec![], vec![], vec![]);
    for id in ids {
        let kept = public_url(app, *id)?;
        if made_at(host, &kept) {
            urls.push(kept);
            continue;
        }
        let bytes = read(app, *id)?;
        let (ext, _) = kind(&bytes).ok_or_else(|| user("error.photo"))?;
        let sum: String = Sha256::digest(&bytes).iter().take(12).map(|b| format!("{b:02x}")).collect();
        let name = format!("{sum}.{ext}");
        let url = format!("{}/{name}", host.web);
        files.push((name, bytes));
        fresh.push((*id, url.clone()));
        urls.push(url);
    }
    if !files.is_empty() {
        app.ftp.put(&hosting::login(app, host)?, &files).map_err(Fault::from)?;
    }
    if Seller::load(&app.db()?)?.photo_host.as_ref() == Some(host) {
        fresh.iter().try_for_each(|(id, url)| keep_public(app, *id, url))?;
    }
    Ok(urls)
}

/// Whether `at_host` gave this address, and not the seller.
fn made_at(host: &PhotoHost, url: &str) -> bool {
    url.strip_prefix(&host.web).and_then(|u| u.strip_prefix('/')?.split_once('.')).is_some_and(|(name, _)| name.len() == 24 && name.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Forgets the addresses `at_host` made, so the photos go up again.
pub fn forget(c: &Connection, host: &PhotoHost) -> Out<()> {
    let all: Vec<(i64, String)> = db::all(c, "SELECT id, public_url FROM photos WHERE public_url <> ''", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    for (id, _) in all.iter().filter(|(_, url)| made_at(host, url)) {
        c.execute("UPDATE photos SET public_url = '' WHERE id = ?1", [id])?;
    }
    Ok(())
}

/// Addresses the seller wrote, by photo.
pub fn paste(app: &App, args: &Value) -> Rpc {
    let typed: Vec<(i64, &str)> = args["addresses"].as_object().into_iter().flatten().filter_map(|(id, url)| Some((id.parse().ok()?, url.as_str()?))).collect();
    if typed.iter().any(|(_, url)| !hosting::is_address(url)) {
        return Err(user("error.photo_address"));
    }
    typed.iter().try_for_each(|(id, url)| keep_public(app, *id, url))?;
    Ok(Value::Null)
}

/// Documents name their pictures under `photo` (one) and `photos` (a list).
fn named(v: &Value, out: &mut HashSet<i64>) {
    match v {
        Value::Array(a) => a.iter().for_each(|v| named(v, out)),
        Value::Object(o) => o.iter().for_each(|(k, v)| match (k.as_str(), v) {
            ("photo", v) => out.extend(v.as_i64()),
            ("photos", Value::Array(a)) if a.iter().all(Value::is_i64) => out.extend(a.iter().filter_map(Value::as_i64)),
            _ => named(v, out),
        }),
        _ => {}
    }
}

pub fn sweep(app: &App) -> Out<()> {
    let c = app.db()?;
    let mut used = HashSet::new();
    for body in db::all(&c, "SELECT body FROM products UNION ALL SELECT body FROM pages", [], |r| r.get::<_, String>(0))? {
        named(&serde_json::from_str(&body).unwrap_or_default(), &mut used);
    }
    used.extend(Seller::load(&c)?.notice.photos);
    for (id, ext) in db::all(&c, "SELECT id, ext FROM photos WHERE made_at < ?1", [Utc::now().timestamp() - UNUSED], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
        if !used.contains(&id) {
            c.execute("DELETE FROM photos WHERE id = ?1", [id])?;
            let _ = std::fs::remove_file(dir(app).join(format!("{id}.{ext}")));
        }
    }
    Ok(())
}
