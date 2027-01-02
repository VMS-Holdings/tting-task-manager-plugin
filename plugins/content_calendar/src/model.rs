//! Rows of the plugin's data as the rest of the code uses them, and what every call works with.
use crate::app::Env;
use crate::db;
use crate::rpc::{Out, user};
use crate::rules;
use crate::when::{self, Schedule};
use chrono_tz::Tz;
use rusqlite::{Connection, Params, Row, params};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::ops::Deref;

pub const TAGS_MOST: usize = 10;
pub const FILES_MOST: usize = 10;
/// More than any service takes, so only a mistake is this long.
const PART_MOST: usize = 30_000;
const EXTRA_MOST: usize = 10_000;

/// One call: the open data, the moment it runs at and the person's zone and texts.
pub struct Cx<'a> {
    pub c: &'a Connection,
    pub tz: Tz,
    pub now: i64,
    pub env: Env,
}

impl Deref for Cx<'_> {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        self.c
    }
}

impl<'a> Cx<'a> {
    pub fn new(c: &'a Connection, env: Env) -> Out<Self> {
        let tz = db::setting(c, "tz")?.as_str().and_then(when::zone).unwrap_or(Tz::UTC);
        Ok(Cx { c, tz, now: when::now(), env })
    }

    pub fn week_start(&self) -> Out<i64> {
        Ok(db::setting(self.c, "week_start")?.as_i64().unwrap_or(0))
    }

    pub fn t(&self, key: &str) -> String {
        self.env.texts.t(&self.env.lang, key, &[])
    }

    pub fn today(&self) -> String {
        when::date_of(self.now, self.tz)
    }
}

pub fn clip(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// One line, at most `max` letters.
pub fn line(s: &str, max: usize) -> String {
    clip(&s.split_whitespace().collect::<Vec<_>>().join(" "), max)
}

/// `line` that ends at a word and says so when something was left out.
pub fn short(s: &str, max: usize) -> String {
    let all = line(s, usize::MAX);
    if all.chars().count() <= max {
        return all;
    }
    let cut = clip(&all, max - 1);
    let end = cut.rfind(' ').filter(|n| *n > cut.len() / 2).unwrap_or(cut.len());
    format!("{}…", cut[..end].trim_end())
}

pub fn ids(v: &Value) -> Vec<i64> {
    let mut seen = HashSet::new();
    v.as_array().into_iter().flatten().filter_map(Value::as_i64).filter(|id| seen.insert(*id)).collect()
}

pub fn list_text<T: Into<Value> + Clone>(list: &[T]) -> String {
    Value::from(list.to_vec()).to_string()
}

fn read_ids(text: String) -> Vec<i64> {
    serde_json::from_str::<Value>(&text).map(|v| ids(&v)).unwrap_or_default()
}

/// Those of `asked` that are in the table, in the order asked.
pub fn known(c: &Connection, table: &str, asked: &[i64]) -> Out<Vec<i64>> {
    let mut found = vec![];
    for id in asked {
        if db::count(c, &format!("SELECT count(*) FROM {table} WHERE id = ?1"), [id])? > 0 {
            found.push(*id);
        }
    }
    Ok(found)
}

/// Refuses a change that was made on an older version of the row. Without `rev` only the row has to be there.
pub fn check_rev(c: &Connection, table: &str, id: i64, rev: &Value) -> Out<()> {
    let now: Option<i64> = db::one(c, &format!("SELECT rev FROM {table} WHERE id = ?1"), [id], |r| r.get(0))?;
    match (now, rev.as_i64()) {
        (None, _) => Err(user("error.gone")),
        (Some(now), Some(seen)) if now != seen => Err(user("error.changed")),
        _ => Ok(()),
    }
}

// ---------- channels ----------

#[derive(Debug, Clone)]
pub struct Channel {
    pub id: i64,
    pub service: String,
    pub name: String,
    pub tz: String,
    pub schedule: Schedule,
    pub paused: bool,
    pub goal: i64,
    pub sample: bool,
    pub rev: i64,
}

impl Channel {
    fn of(r: &Row<'_>) -> rusqlite::Result<Self> {
        let schedule: String = r.get(4)?;
        Ok(Channel {
            id: r.get(0)?,
            service: r.get(1)?,
            name: r.get(2)?,
            tz: r.get(3)?,
            schedule: when::read_schedule(&serde_json::from_str(&schedule).unwrap_or_default()),
            paused: r.get(5)?,
            goal: r.get(6)?,
            sample: r.get(7)?,
            rev: r.get(8)?,
        })
    }

    pub fn zone(&self) -> Tz {
        when::zone(&self.tz).unwrap_or(Tz::UTC)
    }

    pub fn rules(&self) -> &'static Value {
        rules::service(&self.service)
    }
}

pub fn channels(c: &Connection) -> Out<Vec<Channel>> {
    Ok(db::all(c, "SELECT id, service, name, tz, schedule, paused, goal, sample, rev FROM channels ORDER BY pos, id", [], Channel::of)?)
}

pub fn channel(c: &Connection, id: i64) -> Out<Channel> {
    db::one(c, "SELECT id, service, name, tz, schedule, paused, goal, sample, rev FROM channels WHERE id = ?1", [id], Channel::of)?.ok_or_else(|| user("error.gone"))
}

// ---------- posts ----------

/// What a post says on one channel.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Variant {
    pub channel: Option<i64>,
    pub kind: String,
    pub parts: Vec<String>,
    pub extra: Map<String, Value>,
    pub files: Vec<i64>,
}

impl Variant {
    pub fn text(&self) -> String {
        rules::whole(&self.parts)
    }

    pub fn json(&self) -> Value {
        json!({ "channel": self.channel, "kind": self.kind, "parts": self.parts, "extra": self.extra, "files": self.files })
    }

    pub fn read(v: &Value) -> Out<Self> {
        let mut parts: Vec<String> = v["parts"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|p| p.replace("\r\n", "\n")).collect();
        if parts.is_empty() {
            parts.push(String::new());
        }
        let extra: Map<String, Value> = v["extra"].as_object().cloned().unwrap_or_default();
        let extra: Map<String, Value> = extra.into_iter().filter(|(_, v)| v.is_string() || v.is_boolean()).take(40).collect();
        let long = parts.iter().any(|p| p.len() > PART_MOST * 4 || p.chars().count() > PART_MOST) || extra.values().any(|v| v.as_str().is_some_and(|s| s.chars().count() > EXTRA_MOST));
        if long || parts.len() > 200 {
            return Err(user("error.too_long"));
        }
        Ok(Variant { channel: v["channel"].as_i64(), kind: v["kind"].as_str().unwrap_or_default().into(), parts, extra, files: ids(&v["files"]) })
    }

    pub fn is_empty(&self) -> bool {
        self.parts.iter().all(|p| p.trim().is_empty()) && self.files.is_empty() && self.extra.values().all(|v| v.as_str().is_none_or(|s| s.trim().is_empty()))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Post {
    pub id: i64,
    pub status: String,
    pub at: Option<i64>,
    pub mode: String,
    pub grp: String,
    pub idea_id: Option<i64>,
    pub tags: Vec<i64>,
    pub repeat: Option<Value>,
    pub created: i64,
    pub posted_at: Option<i64>,
    pub kept: bool,
    pub sample: bool,
    pub content_rev: i64,
    pub rev: i64,
    pub variants: Vec<Variant>,
}

impl Post {
    pub fn draft(now: i64, variants: Vec<Variant>) -> Self {
        Post {
            id: 0,
            status: "draft".into(),
            at: None,
            mode: "custom".into(),
            grp: key(),
            idea_id: None,
            tags: vec![],
            repeat: None,
            created: now,
            posted_at: None,
            kept: true,
            sample: false,
            content_rev: 1,
            rev: 1,
            variants,
        }
    }

    pub fn is(&self, status: &str) -> bool {
        self.status == status
    }

    pub fn channels(&self) -> Vec<i64> {
        self.variants.iter().filter_map(|v| v.channel).collect()
    }

    /// Sits on the channel's schedule and has not come yet, so it moves with the schedule.
    pub fn queued(&self, now: i64) -> bool {
        self.is("scheduled") && self.mode == "slot" && self.at.is_some_and(|at| at > now)
    }

    fn of(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Post {
            id: r.get(0)?,
            status: r.get(1)?,
            at: r.get(2)?,
            mode: r.get(3)?,
            grp: r.get(4)?,
            idea_id: r.get(5)?,
            tags: read_ids(r.get(6)?),
            repeat: r.get::<_, Option<String>>(7)?.and_then(|s| serde_json::from_str(&s).ok()),
            created: r.get(8)?,
            posted_at: r.get(9)?,
            kept: r.get(10)?,
            sample: r.get(11)?,
            content_rev: r.get(12)?,
            rev: r.get(13)?,
            variants: vec![],
        })
    }

    fn put_variants(&self, c: &Connection) -> Out<()> {
        c.execute("DELETE FROM variants WHERE post_id = ?1", [self.id])?;
        for (pos, v) in self.variants.iter().enumerate() {
            c.prepare_cached("INSERT INTO variants (post_id, channel_id, pos, kind, parts, extra, files) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?.execute(params![
                self.id,
                v.channel,
                pos as i64,
                v.kind,
                list_text(&v.parts),
                Value::Object(v.extra.clone()).to_string(),
                list_text(&v.files)
            ])?;
        }
        Ok(())
    }

    pub fn insert(&mut self, c: &Connection) -> Out<i64> {
        c.prepare_cached("INSERT INTO posts (status, at, mode, grp, idea_id, tags, repeat, created, posted_at, kept, sample) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)")?.execute(params![
            self.status,
            self.at,
            self.mode,
            self.grp,
            self.idea_id,
            list_text(&self.tags),
            self.repeat.as_ref().map(Value::to_string),
            self.created,
            self.posted_at,
            self.kept,
            self.sample
        ])?;
        self.id = c.last_insert_rowid();
        (self.rev, self.content_rev) = (1, 1);
        self.put_variants(c)?;
        Ok(self.id)
    }

    /// Saves the row. `content` is whether the text, tags or files changed.
    pub fn save(&mut self, c: &Connection, content: bool) -> Out<()> {
        self.rev += 1;
        self.content_rev += i64::from(content);
        c.prepare_cached(
            "UPDATE posts SET status = ?2, at = ?3, mode = ?4, grp = ?5, idea_id = ?6, tags = ?7, repeat = ?8, posted_at = ?9, kept = ?10, sample = ?11, content_rev = ?12, rev = ?13 WHERE id = ?1",
        )?
        .execute(params![
            self.id,
            self.status,
            self.at,
            self.mode,
            self.grp,
            self.idea_id,
            list_text(&self.tags),
            self.repeat.as_ref().map(Value::to_string),
            self.posted_at,
            self.kept,
            self.sample,
            self.content_rev,
            self.rev
        ])?;
        if content { self.put_variants(c) } else { Ok(()) }
    }
}

/// The posts that match `cond`, with what they say, in two queries whatever their number.
pub fn posts(c: &Connection, cond: &str, p: impl Params + Clone) -> Out<Vec<Post>> {
    let columns = "id, status, at, mode, grp, idea_id, tags, repeat, created, posted_at, kept, sample, content_rev, rev";
    let mut found = db::all(c, &format!("SELECT {columns} FROM posts WHERE {cond}"), p.clone(), Post::of)?;
    let sql = format!("SELECT post_id, channel_id, kind, parts, extra, files FROM variants WHERE post_id IN (SELECT id FROM posts WHERE {cond}) ORDER BY post_id, pos");
    let rows = db::all(c, &sql, p, |r| {
        let (parts, extra): (String, String) = (r.get(3)?, r.get(4)?);
        let v = Variant {
            channel: r.get(1)?,
            kind: r.get(2)?,
            parts: serde_json::from_str::<Vec<String>>(&parts).unwrap_or_default(),
            extra: serde_json::from_str(&extra).unwrap_or_default(),
            files: read_ids(r.get(5)?),
        };
        Ok((r.get::<_, i64>(0)?, v))
    })?;
    let mut said: HashMap<i64, Vec<Variant>> = HashMap::new();
    for (id, v) in rows {
        said.entry(id).or_default().push(v);
    }
    for p in &mut found {
        p.variants = said.remove(&p.id).unwrap_or_default();
        if p.variants.is_empty() {
            p.variants.push(Variant { parts: vec![String::new()], ..Variant::default() });
        }
    }
    Ok(found)
}

pub fn post(c: &Connection, id: i64) -> Out<Post> {
    posts(c, "id = ?1", [id])?.pop().ok_or_else(|| user("error.gone"))
}

/// Unlike any before, in this process or another.
pub fn key() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros() as u64);
    format!("{at:x}-{:x}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed) + 1)
}
