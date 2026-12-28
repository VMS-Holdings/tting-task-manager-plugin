//! The plugin's own data: greetings, kept in its SQLite file. The screen and the tools both go through here.
use crate::db;
use crate::rpc::Out;
use crate::text::Texts;
use rusqlite::{Connection, Row, params};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const NAME_MAX: usize = 40;
pub const TEXT_MAX: usize = 200;

#[derive(Debug, Clone, PartialEq, Hash)]
pub struct Greeting {
    pub id: i64,
    pub name: String,
    pub text: String,
    pub at: i64,
    pub sample: bool,
}

impl Greeting {
    fn of(r: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Greeting { id: r.get(0)?, name: r.get(1)?, text: r.get(2)?, at: r.get(3)?, sample: r.get(4)? })
    }

    pub fn json(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "text": self.text, "at": self.at, "sample": self.sample })
    }

    /// Greetings from the first versions have no text.
    pub fn shown(&self) -> &str {
        if self.text.is_empty() { &self.name } else { &self.text }
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Unlike any batch before, in this process or another.
pub fn batch() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!("{:x}-{:x}-{}", now_ms(), std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed) + 1)
}

pub fn clip(s: &str, max: usize) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

/// The greeting for one name, with the plugin's settings.
pub fn words(config: &Value, texts: &Texts, lang: &str, name: &str) -> String {
    let greeting = config["greeting"].as_str().map(str::trim).filter(|g| !g.is_empty()).map_or_else(|| texts.t(lang, "greet.default_greeting", &[]), String::from);
    let name = if name.trim().is_empty() { texts.t(lang, "greet.everyone", &[]) } else { name.trim().to_string() };
    let text = texts.t(lang, "greet.text", &[("greeting", greeting), ("name", name)]);
    if config["loud"].as_bool().unwrap_or(false) { text.to_uppercase() } else { text }
}

pub fn list(c: &Connection, most: usize) -> Out<Vec<Greeting>> {
    Ok(db::all(c, "SELECT id, name, text, at, sample FROM greetings ORDER BY at DESC, id DESC LIMIT ?1", [most as i64], Greeting::of)?)
}

pub fn get(c: &Connection, id: i64) -> Out<Option<Greeting>> {
    Ok(db::one(c, "SELECT id, name, text, at, sample FROM greetings WHERE id = ?1", [id], Greeting::of)?)
}

pub fn count(c: &Connection, only_sample: bool) -> Out<i64> {
    Ok(db::count(c, "SELECT count(*) FROM greetings WHERE sample OR NOT ?1", [only_sample])?)
}

/// `rows` are `(name, text)`.
pub fn add(c: &Connection, rows: &[(String, String)], batch: &str, sample: bool) -> Out<Vec<i64>> {
    let at = now_ms();
    let mut ids = vec![];
    for (name, text) in rows {
        c.execute("INSERT INTO greetings (name, text, at, sample, batch) VALUES (?1, ?2, ?3, ?4, ?5)", params![name, text, at, sample, batch])?;
        ids.push(c.last_insert_rowid());
    }
    db::bump(c)?;
    Ok(ids)
}

/// Gives back what is needed to put them back with `restore`.
pub fn delete(c: &Connection, ids: &[i64]) -> Out<Vec<Greeting>> {
    let mut gone = vec![];
    for id in ids {
        if let Some(g) = get(c, *id)? {
            c.execute("DELETE FROM greetings WHERE id = ?1", [id])?;
            gone.push(g);
        }
    }
    db::bump(c)?;
    Ok(gone)
}

pub fn restore(c: &Connection, removed: &Value) -> Out<usize> {
    let mut n = 0;
    for g in removed.as_array().into_iter().flatten() {
        n += c.execute(
            "INSERT OR IGNORE INTO greetings (id, name, text, at, sample) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![g["id"].as_i64(), g["name"].as_str(), g["text"].as_str(), g["at"].as_i64(), g["sample"].as_bool().unwrap_or(false)],
        )?;
    }
    db::bump(c)?;
    Ok(n)
}

pub fn undo(c: &Connection, batch: &str) -> Out<usize> {
    let n = c.execute("DELETE FROM greetings WHERE batch = ?1 AND batch <> ''", [batch])?;
    db::bump(c)?;
    Ok(n)
}

/// Made-up greetings to look around with. False when they are there already.
pub fn load_sample(c: &Connection, config: &Value, texts: &Texts, lang: &str) -> Out<bool> {
    if count(c, true)? > 0 {
        return Ok(false);
    }
    let names = texts.t(lang, "sample.names", &[]);
    let rows: Vec<(String, String)> = names.split('|').map(|n| (n.trim().to_string(), words(config, texts, lang, n))).collect();
    add(c, &rows, &batch(), true)?;
    Ok(true)
}

pub fn clear_sample(c: &Connection) -> Out<usize> {
    let n = c.execute("DELETE FROM greetings WHERE sample", [])?;
    db::bump(c)?;
    Ok(n)
}
