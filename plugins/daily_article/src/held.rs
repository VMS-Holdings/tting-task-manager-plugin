//! A connection that stays open while the plugin runs, as in `kit/rust/src/db.rs`. Each request opens one of its own, and the last one
//! that closes takes the write-ahead log away: another program that opens the storage at that moment is told "database is locked".
use rusqlite::Connection;
use rusqlite::config::DbConfig;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct Held {
    db: PathBuf,
    file: Option<(u64, u64)>,
    conn: Connection,
}

impl Held {
    pub fn open(db: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open(db)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        let held = Held {
            db: db.into(),
            file: device_and_inode(db),
            conn,
        };
        held.join()?;
        Ok(held)
    }

    /// Only a connection that has read since the log was begun takes part in it.
    fn join(&self) -> rusqlite::Result<i64> {
        self.conn.query_row("PRAGMA user_version", [], |r| r.get(0))
    }

    pub fn holds(&self, db: &Path) -> bool {
        self.db == db && self.file == device_and_inode(db) && self.join().is_ok()
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // SQLite removes the log by its name. When the storage was replaced, the log of that name belongs to the new one.
        if self.file != device_and_inode(&self.db) {
            let no_cleaning = DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE;
            let _ = self.conn.set_db_config(no_cleaning, true);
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
