//! The plugin's own data: greetings, kept in its SQLite file. The screen and the tools both go through here.
use plugin_kit::rpc::{Out, user};
use plugin_kit::rusqlite::{self, Connection, Row, params};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{Env, db, now_ms, unique};

pub const NAME_MAX: usize = 40;
pub const TEXT_MAX: usize = 200;
/// Greetings made, saved or deleted at once: as many as a person can look over.
pub const ROWS_MAX: usize = 20;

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
        json!({ "id": self.id, "name": self.name, "text": self.shown(), "at": self.at, "sample": self.sample })
    }

    /// Greetings from the first versions have no text.
    pub fn shown(&self) -> &str {
        if self.text.is_empty() { &self.name } else { &self.text }
    }
}

pub fn clip(s: &str, max: usize) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

/// The greeting for one name, with the plugin's settings.
pub fn words(env: &Env, name: &str) -> String {
    let Env { config, texts, lang, .. } = env;
    let greeting = config["greeting"].as_str().map(str::trim).filter(|g| !g.is_empty()).map_or_else(|| texts.t(lang, "greet.default_greeting", &[]), String::from);
    let name = if name.trim().is_empty() { texts.t(lang, "greet.everyone", &[]) } else { name.trim().to_string() };
    let text = texts.t(lang, "greet.text", &[("greeting", greeting), ("name", name)]);
    if config["loud"].as_bool().unwrap_or(false) { text.to_uppercase() } else { text }
}

/// The name and text that are kept: cut to what fits, and without a text the greeting from the settings.
pub fn row(env: &Env, name: &str, text: &str) -> (String, String) {
    let name = clip(name, NAME_MAX);
    let own = clip(text, TEXT_MAX);
    let text = if own.is_empty() { clip(&words(env, &name), TEXT_MAX) } else { own };
    (name, text)
}

/// The newest first. `before` is the id of a greeting: only the older ones.
pub fn list(c: &Connection, most: usize, before: Option<i64>) -> Out<Vec<Greeting>> {
    let sql = "SELECT id, name, text, at, sample FROM greetings WHERE ?2 IS NULL OR (at, id) < (SELECT at, id FROM greetings WHERE id = ?2) ORDER BY at DESC, id DESC LIMIT ?1";
    Ok(db::all(c, sql, params![most as i64, before], Greeting::of)?)
}

/// Every made-up greeting.
pub fn samples(c: &Connection) -> Out<Vec<Greeting>> {
    Ok(db::all(c, "SELECT id, name, text, at, sample FROM greetings WHERE sample ORDER BY id", [], Greeting::of)?)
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

/// Gives back the greeting as it was.
pub fn reword(c: &Connection, id: i64, text: &str) -> Out<Option<Greeting>> {
    let was = get(c, id)?;
    c.execute("UPDATE greetings SET text = ?2 WHERE id = ?1", params![id, text])?;
    db::bump(c)?;
    Ok(was)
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

/// Puts back every greeting that `delete` gave, or none. SQLite gives the id of the newest row away again once that row is gone, so a
/// greeting whose id is taken by now gets a new one.
pub fn restore(c: &Connection, removed: &Value) -> Out<usize> {
    let rows = removed.as_array().filter(|r| (1..=ROWS_MAX).contains(&r.len())).ok_or_else(|| user("error.failed"))?;
    for g in rows {
        let (Some(id), Some(name), Some(text), Some(at)) = (g["id"].as_i64(), g["name"].as_str(), g["text"].as_str(), g["at"].as_i64()) else {
            return Err(user("error.failed"));
        };
        let free = get(c, id)?.is_none().then_some(id);
        c.execute(
            "INSERT INTO greetings (id, name, text, at, sample) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![free, clip(name, NAME_MAX), clip(text, TEXT_MAX), at.clamp(0, now_ms()), g["sample"] == true],
        )?;
    }
    db::bump(c)?;
    Ok(rows.len())
}

pub fn undo(c: &Connection, batch: &str) -> Out<usize> {
    let n = c.execute("DELETE FROM greetings WHERE batch = ?1 AND batch <> ''", [batch])?;
    db::bump(c)?;
    Ok(n)
}

/// Made-up greetings to look around with. False when they are there already.
pub fn load_sample(c: &Connection, env: &Env) -> Out<bool> {
    if count(c, true)? > 0 {
        return Ok(false);
    }
    let names = env.texts.t(&env.lang, "sample.names", &[]);
    let rows: Vec<(String, String)> = names.split('|').map(|n| row(env, n, "")).collect();
    add(c, &rows, &unique(), true)?;
    Ok(true)
}

pub fn clear_sample(c: &Connection) -> Out<usize> {
    let n = c.execute("DELETE FROM greetings WHERE sample", [])?;
    db::bump(c)?;
    Ok(n)
}
