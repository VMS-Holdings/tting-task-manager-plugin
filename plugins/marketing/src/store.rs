//! What is kept: videos of others, own reels with their numbers, and ideas. Reading and writing one row.
use crate::db;
use crate::num;
use crate::rpc::{Fault, Out, user};
use chrono::{Local, NaiveDateTime, TimeZone};
use rusqlite::{Connection, Row};
use serde_json::{Value, json};

pub const PARTS: [&str; 4] = ["hook", "place", "flow", "format"];

pub fn clip(text: &str, max: usize) -> String {
    let t = text.trim();
    if t.chars().count() <= max { t.into() } else { t.chars().take(max - 1).collect::<String>().trim_end().to_string() + "…" }
}

/// One line, as a name or a format is.
pub fn line(text: &str, max: usize) -> String {
    clip(&text.split_whitespace().collect::<Vec<_>>().join(" "), max)
}

/// The field, and the locale key of what is wrong with it.
#[derive(Debug, Clone, PartialEq)]
pub struct Bad(pub &'static str, pub &'static str);

#[derive(Debug, Clone, Default)]
pub struct Ref {
    pub id: i64,
    pub url: String,
    pub creator: String,
    pub views: Option<i64>,
    pub usual: Option<i64>,
    pub hook: String,
    pub place: String,
    pub flow: String,
    pub format: String,
    pub note: String,
    pub sample: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Measure {
    pub at: i64,
    pub views: Option<i64>,
    pub reach: Option<i64>,
    pub likes: Option<i64>,
    pub comments: Option<i64>,
    pub shares: Option<i64>,
    pub saves: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct Reel {
    pub id: i64,
    pub media_id: Option<String>,
    pub url: String,
    pub title: String,
    pub posted_at: i64,
    pub hook: String,
    pub topic: String,
    pub format: String,
    pub place: String,
    pub flow: String,
    pub trial: bool,
    pub follows: Option<i64>,
    pub why: String,
    pub why_by: String,
    pub sample: bool,
    /// The oldest first.
    pub measures: Vec<Measure>,
}

#[derive(Debug, Clone, Default)]
pub struct Idea {
    pub id: i64,
    pub version: bool,
    pub suggested: bool,
    pub ref_id: Option<i64>,
    pub from_id: Option<i64>,
    /// For a version: the one part that is new.
    pub changed: Option<String>,
    pub title: String,
    pub hook: String,
    pub place: String,
    pub flow: String,
    pub format: String,
    pub credit: String,
    pub reel_id: Option<i64>,
    pub told: bool,
    pub sample: bool,
}

/// Takes the fields a call names into a row, and gathers what is wrong with them.
pub struct Fields<'a> {
    from: &'a Value,
    pub bad: Vec<Bad>,
}

impl<'a> Fields<'a> {
    pub fn new(from: &'a Value) -> Self {
        Fields { from, bad: vec![] }
    }

    fn text(&self, key: &str, max: usize, into: &mut String) {
        if let Some(v) = self.from.get(key) {
            *into = clip(v.as_str().unwrap_or_default(), max);
        }
    }

    fn line(&self, key: &str, max: usize, into: &mut String) {
        if let Some(v) = self.from.get(key) {
            *into = line(v.as_str().unwrap_or_default(), max);
        }
    }

    fn count(&mut self, key: &'static str, into: &mut Option<i64>) {
        let Some(v) = self.from.get(key) else { return };
        match count(v) {
            Ok(n) => *into = n,
            Err(()) => self.bad.push(Bad(key, "bad.number")),
        }
    }

    fn link(&mut self, into: &mut String) {
        let Some(v) = self.from.get("url") else { return };
        match link(v.as_str().unwrap_or_default()) {
            Some(url) => *into = url,
            None => self.bad.push(Bad("url", "bad.url")),
        }
    }
}

/// A count from a box or a tool. Blank is not known, which is not zero.
pub fn count(v: &Value) -> Result<Option<i64>, ()> {
    match v {
        Value::Null => Ok(None),
        Value::Number(n) => n.as_i64().filter(|n| (0..=num::TOP).contains(n)).map(Some).ok_or(()),
        Value::String(s) if s.trim().is_empty() => Ok(None),
        Value::String(s) => num::read(s).map(Some).ok_or(()),
        _ => Err(()),
    }
}

/// Blank, or an address of the web. One without `https://` gets it.
pub fn link(text: &str) -> Option<String> {
    let t = text.trim();
    if t.is_empty() {
        return Some(String::new());
    }
    let full = if t.contains("://") { t.to_string() } else { format!("https://{t}") };
    let rest = full.strip_prefix("https://").or_else(|| full.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    (host.contains('.') && !host.contains('@') && full.len() <= 500 && !full.contains(char::is_whitespace)).then_some(full)
}

/// The code in the address of an Instagram post, the same however it was shared.
pub fn code(url: &str) -> Option<&str> {
    let rest = url.split_once("instagram.com/")?.1;
    let mut parts = rest.split(['/', '?', '#']).skip_while(|p| !["reel", "reels", "p", "tv"].contains(p));
    parts.next()?;
    parts.next().filter(|c| !c.is_empty())
}

/// `YYYY-MM-DDTHH:MM` on this computer's clock, as a date box gives it.
pub fn read_time(text: &str) -> Option<i64> {
    let t = NaiveDateTime::parse_from_str(text.trim(), "%Y-%m-%dT%H:%M").ok()?;
    let at = Local.from_local_datetime(&t).earliest()?.timestamp_millis();
    (at > 946_684_800_000).then_some(at)
}

pub fn write_time(at: i64) -> String {
    Local.timestamp_millis_opt(at).earliest().map(|t| t.format("%Y-%m-%dT%H:%M").to_string()).unwrap_or_default()
}

impl Ref {
    pub fn take(&mut self, v: &Value) -> Vec<Bad> {
        let mut f = Fields::new(v);
        f.link(&mut self.url);
        f.line("creator", 60, &mut self.creator);
        f.count("views", &mut self.views);
        f.count("usual", &mut self.usual);
        f.text("hook", 200, &mut self.hook);
        f.text("place", 200, &mut self.place);
        f.text("flow", 1000, &mut self.flow);
        f.line("format", 40, &mut self.format);
        f.text("note", 500, &mut self.note);
        if f.bad.is_empty() && [&self.url, &self.creator, &self.hook].iter().all(|x| x.is_empty()) {
            f.bad.push(Bad("hook", "bad.ref_empty"));
        }
        f.bad
    }

    pub fn put(&self, c: &Connection, now: i64) -> Out<i64> {
        let row = (&self.url, &self.creator, self.views, self.usual, &self.hook, &self.place, &self.flow, &self.format, &self.note, self.sample);
        let (url, creator, views, usual, hook, place, flow, format, note, sample) = row;
        if self.id == 0 {
            c.execute(
                "INSERT INTO refs (url, creator, views, usual, hook, place, flow, format, note, sample, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                (url, creator, views, usual, hook, place, flow, format, note, sample, now),
            )?;
            return Ok(c.last_insert_rowid());
        }
        c.execute(
            "UPDATE refs SET url = ?2, creator = ?3, views = ?4, usual = ?5, hook = ?6, place = ?7, flow = ?8, format = ?9, note = ?10, sample = ?11 WHERE id = ?1",
            (self.id, url, creator, views, usual, hook, place, flow, format, note, sample),
        )?;
        Ok(self.id)
    }
}

pub fn refs(c: &Connection) -> Out<Vec<Ref>> {
    let read = |r: &Row| {
        Ok(Ref {
            id: r.get("id")?,
            url: r.get("url")?,
            creator: r.get("creator")?,
            views: r.get("views")?,
            usual: r.get("usual")?,
            hook: r.get("hook")?,
            place: r.get("place")?,
            flow: r.get("flow")?,
            format: r.get("format")?,
            note: r.get("note")?,
            sample: r.get("sample")?,
        })
    };
    Ok(db::all(c, "SELECT * FROM refs ORDER BY id DESC", [], read)?)
}

impl Reel {
    pub fn take(&mut self, v: &Value, now: i64) -> Vec<Bad> {
        let mut f = Fields::new(v);
        f.link(&mut self.url);
        f.line("title", 120, &mut self.title);
        f.text("hook", 200, &mut self.hook);
        f.line("topic", 60, &mut self.topic);
        f.line("format", 40, &mut self.format);
        f.text("place", 200, &mut self.place);
        f.text("flow", 1000, &mut self.flow);
        f.count("follows", &mut self.follows);
        if let Some(why) = v.get("why") {
            let why = clip(why.as_str().unwrap_or_default(), 600);
            if why != self.why {
                (self.why, self.why_by) = (why, "person".into());
            }
        }
        if let Some(t) = v["trial"].as_bool() {
            self.trial = t;
        }
        // Instagram knows the time of its own reels better.
        if self.media_id.is_none()
            && let Some(at) = v.get("posted_at")
        {
            match at.as_str().and_then(read_time) {
                Some(at) if at <= now => self.posted_at = at,
                Some(_) => f.bad.push(Bad("posted_at", "bad.later")),
                None => f.bad.push(Bad("posted_at", "bad.time")),
            }
        }
        if f.bad.is_empty() && self.title.is_empty() {
            self.title = line(&self.hook, 120);
        }
        if f.bad.is_empty() && self.title.is_empty() && self.url.is_empty() {
            f.bad.push(Bad("title", "bad.title"));
        }
        if self.posted_at == 0 && !f.bad.iter().any(|b| b.0 == "posted_at") {
            f.bad.push(Bad("posted_at", "bad.time"));
        }
        f.bad
    }

    /// The numbers a call gives, over the ones known before. Nothing when it gives none or none is new.
    pub fn measured(&self, v: &Value, now: i64) -> (Option<Measure>, Vec<Bad>) {
        let was = Measure { at: now, ..self.measures.last().cloned().unwrap_or_default() };
        let mut m = was.clone();
        let mut f = Fields::new(v);
        f.count("views", &mut m.views);
        f.count("reach", &mut m.reach);
        f.count("likes", &mut m.likes);
        f.count("comments", &mut m.comments);
        f.count("shares", &mut m.shares);
        f.count("saves", &mut m.saves);
        (Some(m).filter(|m| *m != was), f.bad)
    }

    pub fn put(&self, c: &Connection, now: i64) -> Out<i64> {
        if self.id == 0 {
            c.execute(
                "INSERT INTO reels (media_id, url, title, posted_at, hook, topic, format, place, flow, trial, follows, why, why_by, sample, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                (&self.media_id, &self.url, &self.title, self.posted_at, &self.hook, &self.topic, &self.format, &self.place, &self.flow, self.trial, self.follows, &self.why, &self.why_by, self.sample, now),
            )?;
            return Ok(c.last_insert_rowid());
        }
        c.execute(
            "UPDATE reels SET media_id = ?2, url = ?3, title = ?4, posted_at = ?5, hook = ?6, topic = ?7, format = ?8, place = ?9, flow = ?10, trial = ?11, follows = ?12, why = ?13, why_by = ?14, sample = ?15 WHERE id = ?1",
            (self.id, &self.media_id, &self.url, &self.title, self.posted_at, &self.hook, &self.topic, &self.format, &self.place, &self.flow, self.trial, self.follows, &self.why, &self.why_by, self.sample),
        )?;
        Ok(self.id)
    }

    /// A part of it by its name.
    pub fn part(&self, name: &str) -> &str {
        match name {
            "hook" => &self.hook,
            "place" => &self.place,
            "flow" => &self.flow,
            _ => &self.format,
        }
    }
}

pub fn add_measure(c: &Connection, reel: i64, m: &Measure) -> Out<()> {
    c.execute(
        "INSERT INTO measures (reel_id, at, views, reach, likes, comments, shares, saves) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        (reel, m.at, m.views, m.reach, m.likes, m.comments, m.shares, m.saves),
    )?;
    Ok(())
}

/// The newest first.
pub fn reels(c: &Connection) -> Out<Vec<Reel>> {
    let read = |r: &Row| {
        Ok(Reel {
            id: r.get("id")?,
            media_id: r.get("media_id")?,
            url: r.get("url")?,
            title: r.get("title")?,
            posted_at: r.get("posted_at")?,
            hook: r.get("hook")?,
            topic: r.get("topic")?,
            format: r.get("format")?,
            place: r.get("place")?,
            flow: r.get("flow")?,
            trial: r.get("trial")?,
            follows: r.get("follows")?,
            why: r.get("why")?,
            why_by: r.get("why_by")?,
            sample: r.get("sample")?,
            measures: vec![],
        })
    };
    let mut all = db::all(c, "SELECT * FROM reels ORDER BY posted_at DESC, id DESC", [], read)?;
    let one = |r: &Row| {
        let m = Measure { at: r.get("at")?, views: r.get("views")?, reach: r.get("reach")?, likes: r.get("likes")?, comments: r.get("comments")?, shares: r.get("shares")?, saves: r.get("saves")? };
        Ok((r.get::<_, i64>("reel_id")?, m))
    };
    let mut by: std::collections::HashMap<i64, Vec<Measure>> = Default::default();
    for (id, m) in db::all(c, "SELECT * FROM measures ORDER BY at, id", [], one)? {
        by.entry(id).or_default().push(m);
    }
    for r in &mut all {
        r.measures = by.remove(&r.id).unwrap_or_default();
    }
    Ok(all)
}

impl Idea {
    pub fn take(&mut self, v: &Value) -> Vec<Bad> {
        let mut f = Fields::new(v);
        f.line("title", 120, &mut self.title);
        f.text("hook", 200, &mut self.hook);
        f.text("place", 200, &mut self.place);
        f.text("flow", 1000, &mut self.flow);
        f.line("format", 40, &mut self.format);
        if self.title.is_empty() {
            self.title = line(&self.hook, 120);
        }
        if let Some(part) = &self.changed {
            if self.part(part).is_empty() {
                f.bad.push(Bad("text", "bad.version_empty"));
            }
        } else if self.title.is_empty() {
            f.bad.push(Bad("title", "bad.title"));
        }
        f.bad
    }

    pub fn part(&self, name: &str) -> &str {
        match name {
            "hook" => &self.hook,
            "place" => &self.place,
            "flow" => &self.flow,
            _ => &self.format,
        }
    }

    pub fn part_mut(&mut self, name: &str) -> &mut String {
        match name {
            "hook" => &mut self.hook,
            "place" => &mut self.place,
            "flow" => &mut self.flow,
            _ => &mut self.format,
        }
    }

    pub fn put(&self, c: &Connection, now: i64) -> Out<i64> {
        let kind = if self.version { "version" } else { "idea" };
        let state = if self.suggested { "suggested" } else { "todo" };
        if self.id == 0 {
            c.execute(
                "INSERT INTO ideas (kind, state, ref_id, from_id, changed, title, hook, place, flow, format, credit, reel_id, told, sample, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                (kind, state, self.ref_id, self.from_id, &self.changed, &self.title, &self.hook, &self.place, &self.flow, &self.format, &self.credit, self.reel_id, self.told, self.sample, now),
            )?;
            return Ok(c.last_insert_rowid());
        }
        c.execute(
            "UPDATE ideas SET state = ?2, title = ?3, hook = ?4, place = ?5, flow = ?6, format = ?7, reel_id = ?8, told = ?9, sample = ?10 WHERE id = ?1",
            (self.id, state, &self.title, &self.hook, &self.place, &self.flow, &self.format, self.reel_id, self.told, self.sample),
        )?;
        Ok(self.id)
    }
}

pub fn ideas(c: &Connection) -> Out<Vec<Idea>> {
    let read = |r: &Row| {
        Ok(Idea {
            id: r.get("id")?,
            version: r.get::<_, String>("kind")? == "version",
            suggested: r.get::<_, String>("state")? == "suggested",
            ref_id: r.get("ref_id")?,
            from_id: r.get("from_id")?,
            changed: r.get("changed")?,
            title: r.get("title")?,
            hook: r.get("hook")?,
            place: r.get("place")?,
            flow: r.get("flow")?,
            format: r.get("format")?,
            credit: r.get("credit")?,
            reel_id: r.get("reel_id")?,
            told: r.get("told")?,
            sample: r.get("sample")?,
        })
    };
    Ok(db::all(c, "SELECT * FROM ideas ORDER BY id DESC", [], read)?)
}

pub const FORMATS: usize = 5;

/// `creator` and `business` are both professional accounts to Instagram.
#[derive(Debug, Clone, Default)]
pub struct Account {
    pub professional: Option<bool>,
    pub followers: Option<i64>,
}

impl Account {
    /// help.instagram.com/1013292530224018
    pub fn trial_from(&self) -> Option<i64> {
        self.professional.map(|p| if p { 200 } else { 1000 })
    }

    /// Whether it has the followers trial reels need. Nothing when that is not known.
    pub fn trial(&self) -> Option<bool> {
        Some(self.followers? >= self.trial_from()?)
    }

    pub fn json(&self) -> Value {
        json!({ "professional": self.professional, "followers": self.followers, "trial_from": self.trial_from(), "trial": self.trial() })
    }
}

pub fn account(c: &Connection) -> Out<Account> {
    let v = db::setting(c, "account")?;
    Ok(Account { professional: v["professional"].as_bool(), followers: v["followers"].as_i64() })
}

pub fn put_account(c: &Connection, a: &Account) -> Out<()> {
    Ok(db::put_setting(c, "account", &json!({ "professional": a.professional, "followers": a.followers }))?)
}

pub fn aim(c: &Connection) -> Out<String> {
    Ok(db::setting(c, "aim")?.as_str().unwrap_or_default().to_string())
}

pub fn formats(c: &Connection) -> Out<Vec<String>> {
    Ok(db::setting(c, "formats")?.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect())
}

pub fn put_formats(c: &Connection, given: &Value) -> Out<Vec<String>> {
    let mut out: Vec<String> = vec![];
    for x in given.as_array().into_iter().flatten().filter_map(Value::as_str) {
        let x = line(x, 40);
        if !x.is_empty() && !out.iter().any(|y| y.to_lowercase() == x.to_lowercase()) {
            out.push(x);
        }
    }
    if out.len() > FORMATS {
        return Err(user("error.formats"));
    }
    db::put_setting(c, "formats", &json!(out))?;
    Ok(out)
}

/// Removes rows and tells how many there were.
pub fn delete(c: &Connection, table: &str, ids: &[i64]) -> Out<usize> {
    let sql = match table {
        "refs" => "DELETE FROM refs WHERE id = ?1",
        "reels" => "DELETE FROM reels WHERE id = ?1",
        "ideas" => "DELETE FROM ideas WHERE id = ?1",
        _ => return Err(Fault(-32602, format!("no table {table}"))),
    };
    let mut n = 0;
    for id in ids {
        n += c.execute(sql, [id])?;
    }
    Ok(n)
}
