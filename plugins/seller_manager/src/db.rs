//! The plugin's one SQLite file.
use rusqlite::{Connection, OptionalExtension, Params, Row, TransactionBehavior};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Numbered like `migrations/NNNN_*.sql`. The app applies them before it starts the plugin; the plugin applies any still missing.
const MIGRATIONS: [&str; 5] = [
    include_str!("../migrations/0001_init.sql"),
    include_str!("../migrations/0002_photos_products.sql"),
    include_str!("../migrations/0003_pages.sql"),
    include_str!("../migrations/0004_sell.sql"),
    include_str!("../migrations/0005_kept.sql"),
];

/// `host.db_path`, else the app's variable, else `<data>/seller_manager.sqlite`.
pub fn db_path(data: &Path, given: Option<&str>) -> PathBuf {
    given
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| crate::app_env("PLUGIN_DB"))
        .map_or_else(|| data.join("seller_manager.sqlite"), PathBuf::from)
}

pub fn open(db: &Path) -> rusqlite::Result<Connection> {
    if let Some(dir) = db.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut conn = Connection::open(db)?;
    conn.busy_timeout(Duration::from_secs(40))?;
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
    c.query_row(sql, p, f).optional()
}

pub fn setting(c: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    one(c, "SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
}

pub fn put_setting(c: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    c.execute("INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value", [key, value]).map(|_| ())
}
