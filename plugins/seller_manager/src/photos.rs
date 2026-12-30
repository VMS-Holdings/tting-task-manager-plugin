//! Pictures of products. The screen makes them small enough before it hands them over.
use crate::app::App;
use crate::db;
use crate::market::naver::Naver;
use crate::net::{Body, Req};
use crate::rpc::{Bad, Out, Rpc, n, s, user};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chrono::Utc;
use rusqlite::params;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

const MAX_BYTES: usize = 10 << 20;
/// A picture is dropped when nothing has used it for this long.
const UNUSED: i64 = 24 * 60 * 60;
const TTING: &str = "https://api.tting.ai/v1/task-manager/photos";
/// The app may have to renew the sign-in first.
const TOKEN_WAIT: Duration = Duration::from_secs(40);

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

pub fn bytes_of(url: &str) -> Out<Vec<u8>> {
    let b = url.split_once("base64,").and_then(|(_, b)| STANDARD.decode(b).ok()).ok_or_else(|| user("error.photo"))?;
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
    let rows = ids.iter().filter_map(|id| db::one(&c, "SELECT id, w, h, thumb FROM photos WHERE id = ?1", [id], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "w": r.get::<_, i64>(1)?, "h": r.get::<_, i64>(2)?, "thumb": r.get::<_, String>(3)? }))).transpose());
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

fn addresses(app: &App, column: &str, ids: &[i64], mut upload: impl FnMut(&str, &str, &[u8]) -> Result<String, Bad>) -> Result<Vec<String>, Bad> {
    ids.iter()
        .map(|id| {
            let kept: Option<String> = db::one(&app.db()?, &format!("SELECT {column} FROM photos WHERE id = ?1"), [id], |r| r.get(0))?;
            match kept.ok_or_else(|| user("error.photo_gone"))? {
                url if !url.is_empty() => Ok(url),
                _ => {
                    let bytes = read(app, *id)?;
                    let (ext, mime) = kind(&bytes).ok_or_else(|| user("error.photo"))?;
                    let url = upload(&format!("{id}.{ext}"), mime, &bytes)?;
                    app.db()?.execute(&format!("UPDATE photos SET {column} = ?2 WHERE id = ?1"), params![id, url])?;
                    Ok(url)
                }
            }
        })
        .collect()
}

pub fn at_naver(app: &App, naver: &Naver<'_>, ids: &[i64]) -> Result<Vec<String>, Bad> {
    addresses(app, "url", ids, |name, mime, bytes| Ok(naver.upload(name, mime, bytes)?))
}

/// Public addresses at tting. They belong to the photo, not to a store, so no store needs another one to be connected.
pub fn at_tting(app: &App, ids: &[i64]) -> Result<Vec<String>, Bad> {
    let mut token = None;
    addresses(app, "public_url", ids, |_, mime, bytes| {
        if token.is_none() {
            token = Some(tting_token(app)?);
        }
        Ok(publish(app, token.as_deref().unwrap_or_default(), mime, bytes)?)
    })
}

/// The tting account this computer is signed in to. The app keeps it fresh, so it is asked for each time and never kept.
fn tting_token(app: &App) -> Out<String> {
    let reply = app.host.ask("host.oauth_token", json!({ "provider": "tting" }), TOKEN_WAIT).map_err(|e| user(if e == "not_connected" { "error.need_tting" } else { "error.tting" }))?;
    reply["access_token"].as_str().filter(|t| !t.is_empty()).map(String::from).ok_or_else(|| user("error.need_tting"))
}

pub fn tting(app: &App) -> Rpc {
    Ok(json!({ "signed_in": tting_token(app) != Err(user("error.need_tting")) }))
}

fn publish(app: &App, token: &str, mime: &str, bytes: &[u8]) -> Out<String> {
    let ask = |url: String, body: Body| match app.http.send(Req::new("POST", url, body).header("Authorization", format!("Bearer {token}"))) {
        Ok(r) if matches!(r.status, 200 | 201) => Ok(r.json()),
        Ok(r) => {
            eprintln!("photo at tting: {}", r.status);
            Err(user(match r.status {
                401 | 403 => "error.need_tting",
                413 => "error.photo_big",
                429 => "error.tting_busy",
                _ => "error.tting",
            }))
        }
        Err(_) => Err(user("error.tting")),
    };
    let opened = ask(TTING.into(), Body::Json(json!({ "contentType": mime, "size": bytes.len() })))?;
    let sent = app.http.send(Req::new("PUT", s(&opened, "uploadUrl"), Body::Bytes(mime.into(), bytes.to_vec())));
    if !sent.is_ok_and(|r| r.status == 200) {
        return Err(user("error.tting"));
    }
    let url = s(&ask(format!("{TTING}/{}/complete", s(&opened, "fileId")), Body::None)?, "url");
    if url.starts_with("https://") { Ok(url) } else { Err(user("error.tting")) }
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
    for (id, ext) in db::all(&c, "SELECT id, ext FROM photos WHERE made_at < ?1", [Utc::now().timestamp() - UNUSED], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
        if !used.contains(&id) {
            c.execute("DELETE FROM photos WHERE id = ?1", [id])?;
            let _ = std::fs::remove_file(dir(app).join(format!("{id}.{ext}")));
        }
    }
    Ok(())
}
