//! The plugin's one SQLite file, shared by the app's process and the MCP server.
use rusqlite::{Connection, OptionalExtension, Params, Row, TransactionBehavior};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Numbered like `migrations/NNNN_*.sql`. The app applies them before it starts the plugin; the plugin applies any still missing.
const MIGRATIONS: [&str; 1] = [include_str!("../migrations/0001_init.sql")];

/// `host.db_path`, else the app's variable, else `<data>/tax_refund.sqlite`.
pub fn db_path(data: &Path, given: Option<&str>) -> PathBuf {
    given
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| crate::app_env("PLUGIN_DB"))
        .map_or_else(|| data.join("tax_refund.sqlite"), PathBuf::from)
}

pub fn open(db: &Path) -> rusqlite::Result<Connection> {
    if let Some(dir) = db.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut conn = Connection::open(db)?;
    conn.busy_timeout(Duration::from_secs(10))?;
    migrate(&mut conn)?;
    // A transaction that reads before it writes cannot wait for another writer: it has to be the writer from its first line.
    conn.set_transaction_behavior(TransactionBehavior::Immediate);
    Ok(conn)
}

fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let version = |c: &Connection| c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0));
    if version(conn)? >= MIGRATIONS.len() as i64 {
        return Ok(());
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let found = version(&tx)?;
    for (n, sql) in MIGRATIONS.iter().enumerate().skip(found as usize) {
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", n as i64 + 1)?;
    }
    tx.commit()
}

pub fn all<T, P: Params>(c: &Connection, sql: &str, p: P, f: impl FnMut(&Row<'_>) -> rusqlite::Result<T>) -> rusqlite::Result<Vec<T>> {
    c.prepare_cached(sql)?.query_map(p, f)?.collect()
}

pub fn one<T, P: Params>(c: &Connection, sql: &str, p: P, f: impl FnOnce(&Row<'_>) -> rusqlite::Result<T>) -> rusqlite::Result<Option<T>> {
    c.prepare_cached(sql)?.query_row(p, f).optional()
}

pub fn count<P: Params>(c: &Connection, sql: &str, p: P) -> rusqlite::Result<i64> {
    c.prepare_cached(sql)?.query_row(p, |r| r.get(0))
}

pub fn setting(c: &Connection, key: &str) -> rusqlite::Result<Value> {
    let v: Option<String> = one(c, "SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))?;
    Ok(v.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null))
}

pub fn put_setting(c: &Connection, key: &str, value: &Value) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        (key, value.to_string()),
    )?;
    Ok(())
}

/// Counts every change, so an open screen sees what a tool did.
pub fn bump(c: &Connection) -> rusqlite::Result<()> {
    put_setting(c, "rev", &Value::from(rev(c)? + 1))
}

pub fn rev(c: &Connection) -> rusqlite::Result<i64> {
    Ok(setting(c, "rev")?.as_i64().unwrap_or(0))
}

/// How many changes can be taken back.
const UNDOS: i64 = 20;

/// One row of `records`.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub id: i64,
    pub kind: String,
    pub body: Value,
    pub sample: bool,
    pub v: i64,
}

impl Line {
    fn of(r: &Row<'_>) -> rusqlite::Result<Self> {
        let body: String = r.get(2)?;
        Ok(Line { id: r.get(0)?, kind: r.get(1)?, body: serde_json::from_str(&body).unwrap_or(Value::Null), sample: r.get(3)?, v: r.get(4)? })
    }

    fn json(&self) -> Value {
        json!({ "kind": self.kind, "body": self.body, "sample": self.sample, "v": self.v })
    }
}

pub fn lines(c: &Connection) -> rusqlite::Result<Vec<Line>> {
    all(c, "SELECT id, kind, body, sample, v FROM records ORDER BY id", [], Line::of)
}

pub fn line(c: &Connection, id: i64) -> rusqlite::Result<Option<Line>> {
    one(c, "SELECT id, kind, body, sample, v FROM records WHERE id = ?1", [id], Line::of)
}

/// One change while it is written. It keeps what was there before, so that this change alone can be taken back.
pub struct Tape<'a> {
    pub c: &'a Connection,
    /// By id: the row before, and its `v` after. None where there is no row.
    lines: BTreeMap<i64, (Option<Line>, Option<i64>)>,
    settings: BTreeMap<String, (Value, Value)>,
    /// Something that is not of the sample was added.
    own: bool,
}

impl<'a> Tape<'a> {
    pub fn new(c: &'a Connection) -> Self {
        Tape { c, lines: BTreeMap::new(), settings: BTreeMap::new(), own: false }
    }

    pub fn insert(&mut self, kind: &str, body: &Value, sample: bool) -> rusqlite::Result<i64> {
        self.c.execute("INSERT INTO records (kind, body, sample) VALUES (?1, ?2, ?3)", (kind, body.to_string(), sample))?;
        let id = self.c.last_insert_rowid();
        self.lines.insert(id, (None, Some(1)));
        // Planning with the sample is still looking at the sample.
        self.own |= !sample && kind != "todo";
        Ok(id)
    }

    /// Gives the new `v`.
    pub fn update(&mut self, was: &Line, body: &Value) -> rusqlite::Result<i64> {
        self.c.execute("UPDATE records SET body = ?2, v = v + 1 WHERE id = ?1", (was.id, body.to_string()))?;
        self.lines.entry(was.id).or_insert_with(|| (Some(was.clone()), None)).1 = Some(was.v + 1);
        Ok(was.v + 1)
    }

    pub fn remove(&mut self, was: &Line) -> rusqlite::Result<()> {
        self.c.execute("DELETE FROM records WHERE id = ?1", [was.id])?;
        self.lines.entry(was.id).or_insert_with(|| (Some(was.clone()), None)).1 = None;
        Ok(())
    }

    pub fn set(&mut self, key: &str, value: Value) -> rusqlite::Result<()> {
        let was = setting(self.c, key)?;
        if was != value {
            put_setting(self.c, key, &value)?;
            self.settings.entry(key.into()).or_insert_with(|| (was, Value::Null)).1 = value;
        }
        Ok(())
    }

    /// Counts the change and gives the word that takes it back.
    pub fn finish(mut self) -> rusqlite::Result<String> {
        if self.own && setting(self.c, "offer")?.is_null() && count(self.c, "SELECT count(*) FROM records WHERE sample", [])? > 0 {
            self.set("offer", json!("due"))?;
        }
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let token = format!("{:x}-{:x}-{}", crate::day::now_ms(), std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed));
        let lines: Vec<Value> = self.lines.iter().map(|(id, (was, v))| json!({ "id": id, "was": was.as_ref().map(Line::json), "v": v })).collect();
        let settings: Vec<Value> = self.settings.iter().map(|(key, (was, now))| json!({ "key": key, "was": was, "now": now })).collect();
        self.c.execute("INSERT INTO undo (token, body) VALUES (?1, ?2)", (&token, json!({ "lines": lines, "settings": settings }).to_string()))?;
        self.c.execute("DELETE FROM undo WHERE id <= (SELECT max(id) FROM undo) - ?1", [UNDOS])?;
        if !lines.is_empty() || !settings.is_empty() {
            bump(self.c)?;
        }
        Ok(token)
    }
}

/// Takes one change back and gives the draft that came back with it. None when what it changed has changed again since.
pub fn take_back(c: &Connection, token: &str) -> rusqlite::Result<Option<Value>> {
    let kept: Option<String> = one(c, "SELECT body FROM undo WHERE token = ?1", [token], |r| r.get(0))?;
    let Some(kept) = kept.and_then(|s| serde_json::from_str::<Value>(&s).ok()) else { return Ok(None) };
    let list = |k: &str| kept[k].as_array().cloned().unwrap_or_default();
    for l in list("lines") {
        let (id, was, v) = (l["id"].as_i64().unwrap_or(0), &l["was"], l["v"].as_i64());
        if line(c, id)?.map(|now| now.v) != v {
            return Ok(None);
        }
        c.execute("DELETE FROM records WHERE id = ?1", [id])?;
        if was.is_object() {
            // Above every `v` seen so far: a panel opened in between must notice.
            let v = v.map_or_else(|| was["v"].as_i64().unwrap_or(1), |v| v + 1);
            let sample = was["sample"].as_bool().unwrap_or(false);
            c.execute("INSERT INTO records (id, kind, body, sample, v) VALUES (?1, ?2, ?3, ?4, ?5)", (id, was["kind"].as_str(), was["body"].to_string(), sample, v))?;
        }
    }
    let mut draft = Value::Null;
    for s in list("settings") {
        let key = s["key"].as_str().unwrap_or_default();
        if setting(c, key)? != s["now"] {
            // What was only noted on the way is left as it is now.
            if ["me", "note"].contains(&key) {
                return Ok(None);
            }
            continue;
        }
        let mut was = s["was"].clone();
        if let Some(v) = s["now"]["v"].as_i64() {
            if !was.is_object() {
                was = json!({});
            }
            was["v"] = json!(v + 1);
        }
        put_setting(c, key, &was)?;
        if key == "draft" {
            draft = was;
        }
    }
    c.execute("DELETE FROM undo WHERE token = ?1", [token])?;
    bump(c)?;
    Ok(Some(draft))
}
