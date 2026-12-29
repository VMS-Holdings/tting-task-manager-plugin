//! The plugin's one SQLite file, shared by the app's process and the MCP server.
use crate::rpc::Out;
use rusqlite::{Connection, OptionalExtension, Params, Row, TransactionBehavior};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Numbered like `migrations/NNNN_*.sql`. The app applies them before it starts the plugin; the plugin applies any still missing.
const MIGRATIONS: [&str; 1] = [include_str!("../migrations/0001_init.sql")];

/// `host.db_path`, else the app's variable, else `<data>/class_timetable.sqlite`.
pub fn db_path(data: &Path, given: Option<&str>) -> PathBuf {
    given
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| crate::app_env("PLUGIN_DB"))
        .map_or_else(|| data.join("class_timetable.sqlite"), PathBuf::from)
}

pub fn open(db: &Path) -> rusqlite::Result<Connection> {
    if let Some(dir) = db.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut conn = Connection::open(db)?;
    conn.busy_timeout(Duration::from_secs(10))?;
    conn.pragma_update(None, "foreign_keys", true)?;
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

/// Ids are never given twice: undoing a draft must not find something newer under the id of what it made.
pub fn new_id(c: &Connection) -> rusqlite::Result<i64> {
    let id = setting(c, "last_id")?.as_i64().unwrap_or(0) + 1;
    put_setting(c, "last_id", &Value::from(id))?;
    Ok(id)
}

/// What `f` would do. Nothing it writes stays.
pub fn peek<T>(c: &Connection, f: impl FnOnce(&Connection) -> Out<T>) -> Out<T> {
    c.execute_batch("SAVEPOINT peek")?;
    let out = f(c);
    c.execute_batch("ROLLBACK TO peek; RELEASE peek")?;
    out
}

/// Counts every change, so an open screen sees what a tool did.
pub fn bump(c: &Connection) -> rusqlite::Result<()> {
    put_setting(c, "rev", &Value::from(rev(c)? + 1))
}

pub fn rev(c: &Connection) -> rusqlite::Result<i64> {
    Ok(setting(c, "rev")?.as_i64().unwrap_or(0))
}
