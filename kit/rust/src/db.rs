//! The plugin's one SQLite file, shared by the app's process and the MCP server. No other plugin and not the app itself reads it:
//! they ask through tools and `provides`.
//!
//! The kit keeps the language, the settings and a change counter in a table the plugin's migrations must create:
//! `CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;`
use rusqlite::config::DbConfig;
use rusqlite::{Connection, OptionalExtension, Params, Row, TransactionBehavior};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// `host.db_path`, else the app's variable, else `<data>/<id>.sqlite`.
pub fn db_path(id: &str, data: &Path, given: Option<&str>) -> PathBuf {
    given
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| crate::app_env("PLUGIN_DB"))
        .map_or_else(|| data.join(format!("{id}.sqlite")), PathBuf::from)
}

/// `migrations` are the files of `migrations/` in order. The app applies them before it starts the plugin; this applies any still
/// missing, for the previews and the MCP server.
pub fn open(db: &Path, migrations: &[&str]) -> rusqlite::Result<Connection> {
    if let Some(dir) = db.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut conn = Connection::open(db)?;
    conn.busy_timeout(Duration::from_secs(10))?;
    migrate(&mut conn, migrations)?;
    // A transaction that reads before it writes cannot wait for another writer: it has to be the writer from its first line.
    conn.set_transaction_behavior(TransactionBehavior::Immediate);
    Ok(conn)
}

/// A connection that stays open while the plugin runs. Each request opens one of its own, and the last one that closes takes the
/// write-ahead log away: another process that opens the storage at that moment is told "database is locked".
pub(crate) struct Held {
    db: PathBuf,
    file: Option<(u64, u64)>,
    conn: Connection,
}

impl Held {
    pub(crate) fn open(db: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open(db)?;
        conn.busy_timeout(Duration::from_secs(10))?;
        let held = Held { db: db.into(), file: device_and_inode(db), conn };
        held.join()?;
        Ok(held)
    }

    /// Only a connection that has read since the log was begun takes part in it, and another process may have begun it just now.
    fn join(&self) -> rusqlite::Result<i64> {
        self.conn.query_row("PRAGMA user_version", [], |r| r.get(0))
    }

    pub(crate) fn holds(&self, db: &Path) -> bool {
        self.db == db && self.file == device_and_inode(db) && self.join().is_ok()
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // SQLite removes the log by its name. When the storage was replaced, the log of that name belongs to the new one.
        if self.file != device_and_inode(&self.db) {
            let _ = self.conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true);
        }
    }
}

#[cfg(unix)]
fn device_and_inode(db: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(db).ok().map(|m| (m.dev(), m.ino()))
}

#[cfg(not(unix))]
fn device_and_inode(_: &Path) -> Option<(u64, u64)> {
    None
}

fn migrate(conn: &mut Connection, migrations: &[&str]) -> rusqlite::Result<()> {
    let version = |c: &Connection| c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0));
    if version(conn)? >= migrations.len() as i64 {
        return Ok(());
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let found = version(&tx)?;
    for (n, sql) in migrations.iter().enumerate().skip(found as usize) {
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

/// The tables of the plugin, without those SQLite and its full-text search keep for themselves.
pub fn tables(c: &Connection) -> rusqlite::Result<Vec<String>> {
    let found = all(c, "SELECT name, coalesce(sql, '') FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let search: Vec<String> = found.iter().filter(|(_, sql)| sql.to_uppercase().starts_with("CREATE VIRTUAL")).map(|(name, _)| format!("{name}_")).collect();
    Ok(found.into_iter().map(|(name, _)| name).filter(|n| !search.iter().any(|s| format!("{n}_").starts_with(s))).collect())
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
