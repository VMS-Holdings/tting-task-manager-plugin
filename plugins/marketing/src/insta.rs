//! The person's own reels from Instagram, with the access token they paste once. Only this account is read and nothing is posted.
//! developers.facebook.com/docs/instagram-platform/instagram-api-with-instagram-login
use crate::app::App;
use crate::board::{Book, HOUR, SETTLED};
use crate::db;
use crate::net::{self, Fail};
use crate::rpc::{Fault, Out, Rpc, lock, user};
use crate::store::{self, Account, Measure, Reel};
use chrono::DateTime;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;

const API: &str = "https://graph.instagram.com";
const VERSION: &str = "v27.0";
const TOKEN: &str = "instagram.token";
const DAY: i64 = 24 * HOUR;
const EVERY: i64 = 3 * HOUR;
/// Older reels hardly change. They are not read again.
const OLDEST: i64 = 90 * DAY;
const FRESH: i64 = 30 * DAY;
const PAGES: usize = 4;
/// A token lasts 60 days, and one that is a day old can be made to last 60 more.
const RENEW: i64 = 10 * DAY;
const RENEW_FIRST: i64 = 25 * HOUR;

/// What is known of the connection. The token itself is with the app, not here.
pub fn link(c: &rusqlite::Connection) -> Out<Value> {
    Ok(db::setting(c, "insta")?)
}

pub fn ended(link: &Value) -> bool {
    link["error"] == "error.token"
}

fn put(c: &rusqlite::Connection, link: &Value) -> Out<()> {
    db::put_setting(c, "insta", link)?;
    Ok(db::bump(c)?)
}

fn change(app: &App, with: Value) -> Out<()> {
    app.write(|c| {
        let mut now = link(c)?;
        if let (Some(now), Some(with)) = (now.as_object_mut(), with.as_object()) {
            now.extend(with.clone());
            put(c, &json!(now))?;
        }
        Ok(Value::Null)
    })
    .map(|_| ())
}

fn get(app: &App, path: &str, query: &str, token: &str) -> Result<Value, Fail> {
    net::json(app.http.as_ref(), &format!("{API}/{path}?{query}&access_token={token}"))
}

fn me(app: &App, token: &str) -> Result<Value, Fail> {
    get(app, &format!("{VERSION}/me"), "fields=user_id,username,account_type,followers_count", token)
}

/// Checks the token by reading the account, and keeps it with the app.
pub fn connect(app: &Arc<App>, given: &str) -> Rpc {
    let token = given.trim();
    let shaped = (20..=1000).contains(&token.len()) && token.chars().all(|c| c.is_ascii_alphanumeric() || "-_.|".contains(c));
    if !shaped {
        return Err(user("error.token_shape"));
    }
    let who = me(app, token).map_err(|f| user(if f == Fail::Auth { "error.token_new" } else { f.key() }))?;
    let (Some(id), Some(name)) = (text(&who["user_id"]), text(&who["username"])) else { return Err(user("error.insta")) };
    let hold = lock(&app.token);
    app.host.set_secret(TOKEN, Some(token)).map_err(|_| user("error.secret"))?;
    app.write(|c| {
        put(c, &json!({ "user_id": id, "name": name, "token_at": app.now(), "synced_at": null, "error": null }))?;
        store::put_account(c, &Account { professional: Some(true), followers: who["followers_count"].as_i64() })?;
        Ok(Value::Null)
    })?;
    drop(hold);
    let app = app.clone();
    thread::spawn(move || sync(&app));
    Ok(json!({ "name": name }))
}

/// The reels already read stay.
pub fn disconnect(app: &App) -> Rpc {
    let _hold = lock(&app.token);
    app.host.set_secret(TOKEN, None).map_err(|_| user("error.secret"))?;
    app.write(|c| put(c, &Value::Null).map(|_| Value::Null))
}

/// An id comes as text, or as a number in some answers.
fn text(v: &Value) -> Option<String> {
    v.as_str().map(String::from).or_else(|| v.as_u64().map(|n| n.to_string())).filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "._".contains(c)))
}

struct Post {
    id: String,
    url: String,
    title: String,
    at: i64,
    likes: Option<i64>,
    comments: Option<i64>,
}

fn post(v: &Value) -> Option<Post> {
    let url = v["permalink"].as_str().unwrap_or_default();
    let video = v["media_type"] == "VIDEO" || url.contains("/reel/");
    let at = v["timestamp"].as_str()?;
    let at = DateTime::parse_from_str(at, "%Y-%m-%dT%H:%M:%S%z").or_else(|_| DateTime::parse_from_rfc3339(at)).ok()?;
    let caption = v["caption"].as_str().unwrap_or_default();
    video.then_some(())?;
    Some(Post {
        id: text(&v["id"])?,
        url: store::link(url).unwrap_or_default(),
        title: store::line(caption.lines().find(|l| !l.trim().is_empty()).unwrap_or_default(), 120),
        at: at.timestamp_millis(),
        likes: v["like_count"].as_i64(),
        comments: v["comments_count"].as_i64(),
    })
}

fn posts(app: &App, id: &str, token: &str) -> Result<Vec<Post>, Fail> {
    const PLAIN: &str = "id,media_type,permalink,timestamp,like_count,comments_count";
    let (mut out, mut after) = (vec![], String::new());
    let mut fields = format!("{PLAIN},caption");
    for _ in 0..PAGES {
        let ask = |fields: &str| get(app, &format!("{VERSION}/{id}/media"), &format!("fields={fields}&limit=50{after}"), token);
        let page = match ask(&fields) {
            // The caption is not promised for this kind of sign-in.
            Err(Fail::Said(_)) if fields != PLAIN => {
                fields = PLAIN.into();
                ask(&fields)?
            }
            r => r?,
        };
        let rows = page["data"].as_array().cloned().unwrap_or_default();
        let old = rows.iter().any(|v| v["timestamp"].as_str().and_then(|t| DateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S%z").ok()).is_some_and(|t| t.timestamp_millis() < app.now() - OLDEST));
        out.extend(rows.iter().filter_map(post).filter(|p| p.at >= app.now() - OLDEST));
        let cursor = page["paging"]["cursors"]["after"].as_str().filter(|c| c.chars().all(|x| x.is_ascii_alphanumeric() || "-_=".contains(x)));
        match cursor.filter(|_| !old && page["paging"]["next"].is_string()) {
            Some(c) => after = format!("&after={c}"),
            None => break,
        }
    }
    Ok(out)
}

/// `None` when Instagram has no numbers for it yet.
fn numbers(app: &App, p: &Post, token: &str) -> Result<Option<Measure>, Fail> {
    let v = match get(app, &format!("{VERSION}/{}/insights", p.id), "metric=views,reach,likes,comments,shares,saved", token) {
        // One video without numbers must not stop the others.
        Err(Fail::Said(_)) => return Ok(None),
        r => r?,
    };
    let one = |name: &str| {
        let m = v["data"].as_array()?.iter().find(|m| m["name"] == name)?;
        m["values"][0]["value"].as_i64().or_else(|| m["total_value"]["value"].as_i64()).filter(|n| *n >= 0)
    };
    let m = Measure { at: app.now(), views: one("views"), reach: one("reach"), likes: one("likes").or(p.likes), comments: one("comments").or(p.comments), shares: one("shares"), saves: one("saved") };
    Ok(m.views.is_some().then_some(m))
}

fn renewed(app: &App, link: &Value, token: String) -> Result<String, Fail> {
    let old = app.now() - link["token_at"].as_i64().unwrap_or(0);
    if old < if link["renewed"] == true { RENEW } else { RENEW_FIRST } {
        return Ok(token);
    }
    match get(app, "refresh_access_token", "grant_type=ig_refresh_token", &token) {
        Ok(v) => {
            let Some(new) = v["access_token"].as_str() else { return Ok(token) };
            let _hold = lock(&app.token);
            // The connection may have been ended meanwhile: then no token is kept.
            let same = app.db().and_then(|c| self::link(&c)).is_ok_and(|now| now["token_at"] == link["token_at"]);
            if same && app.host.set_secret(TOKEN, Some(new)).is_ok() {
                let _ = change(app, json!({ "token_at": app.now(), "renewed": true }));
            }
            Ok(new.into())
        }
        Err(Fail::Auth) => Err(Fail::Auth),
        // It still works for a while, so it is tried again the next time.
        Err(_) => Ok(token),
    }
}

/// Reads the account and its reels now. One at a time.
pub fn sync(app: &App) -> Rpc {
    let was = link(&app.db()?)?;
    if was["name"].is_null() {
        return Err(user("error.not_connected"));
    }
    if app.syncing.swap(true, Ordering::Relaxed) {
        return Ok(json!({ "running": true }));
    }
    let done = read(app, &was);
    app.syncing.store(false, Ordering::Relaxed);
    let key = match done {
        Ok(n) => return Ok(json!({ "reels": n })),
        Err(Fault(_, key)) => key,
    };
    change(app, json!({ "error": key, "tried_at": app.now() }))?;
    if key == "error.token" && was["error"] != "error.token" {
        app.host.notify("notice.reconnect", json!({}));
    }
    Err(user(key))
}

fn read(app: &App, was: &Value) -> Out<usize> {
    let said = |f: Fail| user(f.key());
    let token = app.host.secret(TOKEN).ok_or_else(|| user("error.token"))?;
    let token = renewed(app, was, token).map_err(said)?;
    let who = me(app, &token).map_err(said)?;
    let id = text(&who["user_id"]).ok_or_else(|| user("error.insta"))?;
    let found = posts(app, &id, &token).map_err(said)?;
    let now = app.now();
    let (known, gone) = {
        let c = app.db()?;
        (store::reels(&c)?, db::setting(&c, "gone")?)
    };
    let found: Vec<Post> = found.into_iter().filter(|p| !gone.as_array().is_some_and(|g| g.iter().any(|x| x == p.id.as_str()))).collect();
    let mut measures = vec![];
    for p in &found {
        let last = known.iter().find(|r| r.media_id.as_deref() == Some(&p.id)).and_then(|r| r.measures.last()).map(|m| now - m.at);
        let due = now - p.at <= FRESH || last.is_none_or(|ago| ago >= DAY);
        measures.push(if due { numbers(app, p, &token).map_err(said)? } else { None });
    }
    app.write(|c| {
        // Read again: something may have been changed by hand meanwhile, or the connection ended.
        let mut link = link(c)?;
        if link["name"].is_null() || link["user_id"] != was["user_id"] {
            return Err(user("error.not_connected"));
        }
        let known = store::reels(c)?;
        for (p, m) in found.iter().zip(&measures) {
            let same = |r: &&Reel| r.media_id.as_deref() == Some(&p.id) || (r.media_id.is_none() && !r.sample && store::code(&r.url).is_some_and(|x| store::code(&p.url) == Some(x)));
            let mut r = known.iter().find(same).cloned().unwrap_or_default();
            (r.media_id, r.posted_at) = (Some(p.id.clone()), p.at);
            if !p.url.is_empty() {
                r.url = p.url.clone();
            }
            if r.title.is_empty() {
                r.title = p.title.clone();
            }
            let id = r.put(c, now)?;
            if let Some(m) = m {
                store::add_measure(c, id, m)?;
            }
        }
        store::put_account(c, &Account { professional: Some(true), followers: who["followers_count"].as_i64() })?;
        link["synced_at"] = json!(now);
        link["error"] = Value::Null;
        if let Some(name) = text(&who["username"]) {
            link["name"] = json!(name);
        }
        put(c, &link)?;
        Ok(Value::Null)
    })?;
    tell(app)?;
    Ok(found.len())
}

/// One notice for the versions whose first numbers came in. Each is told once.
fn tell(app: &App) -> Out<()> {
    let mut told = vec![];
    app.write(|c| {
        let book = Book::read(c, app.now())?;
        for i in book.ideas.iter().filter(|i| i.version && !i.told && !i.sample) {
            let Some(r) = i.reel_id.and_then(|id| book.reel(id)).filter(|r| r.settled().is_some()) else { continue };
            c.execute("UPDATE ideas SET told = 1 WHERE id = ?1", [i.id])?;
            // Numbers of an old reel are no news.
            if book.now - r.posted_at < SETTLED + 2 * DAY {
                told.push(i.from_id.and_then(|id| book.reel(id)).map(|b| store::line(b.name(), 40)).unwrap_or_default());
            }
        }
        Ok(Value::Null)
    })?;
    if let Some(name) = told.first() {
        app.host.notify("notice.trial", json!({ "name": name, "n": told.len() }));
    }
    Ok(())
}

/// Looks every few minutes whether it is time, however often the app starts the plugin.
pub fn start(app: &Arc<App>) {
    if app.looping.swap(true, Ordering::Relaxed) {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        loop {
            if due(&app) {
                let _ = sync(&app);
            }
            thread::sleep(std::time::Duration::from_secs(10 * 60));
        }
    });
}

pub fn due(app: &App) -> bool {
    let Ok(l) = app.db().and_then(|c| link(&c)) else { return false };
    let last = l["synced_at"].as_i64().max(l["tried_at"].as_i64()).unwrap_or(0);
    !l["name"].is_null() && !ended(&l) && app.now() - last >= EVERY
}
