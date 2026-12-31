//! The plugin's one SQLite file.
use rusqlite::{Connection, OptionalExtension, Params, Row, TransactionBehavior};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Numbered like `migrations/NNNN_*.sql`. The app applies them before it starts the plugin; the plugin applies any still missing.
const MIGRATIONS: [&str; 9] = [
    include_str!("../migrations/0001_init.sql"),
    include_str!("../migrations/0002_photos_products.sql"),
    include_str!("../migrations/0003_pages.sql"),
    include_str!("../migrations/0004_sell.sql"),
    include_str!("../migrations/0005_kept.sql"),
    include_str!("../migrations/0006_by_store.sql"),
    include_str!("../migrations/0007_there.sql"),
    include_str!("../migrations/0008_waits.sql"),
    include_str!("../migrations/0009_asked.sql"),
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A file as 0.1.1 left it, with these rows, opened by this version.
    fn from_0_1_1(name: &str, rows: &str) -> Connection {
        let path = std::env::temp_dir().join(format!("seller-db-{}-{name}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let old = Connection::open(&path).unwrap();
        for sql in &MIGRATIONS[..5] {
            old.execute_batch(sql).unwrap();
        }
        old.pragma_update(None, "user_version", 5).unwrap();
        old.execute_batch(rows).unwrap();
        drop(old);
        open(&path).unwrap()
    }

    fn text(c: &Connection, sql: &str) -> String {
        one(c, sql, [], |r| r.get::<_, Option<String>>(0)).unwrap().flatten().unwrap_or_default()
    }

    const ADS: &str = "SELECT group_concat(store_id || ' ' || day || ' ' || amount, ', ') FROM (SELECT * FROM store_ads ORDER BY store_id, day)";
    const KEPT: &str = "INSERT INTO ads VALUES ('coupang', '2026-12-01', 700), ('naver', '2026-12-01', 90);
        INSERT INTO settings VALUES ('ads.naver_daily', '{\"amount\":90,\"from\":\"2026-12-02\"}'), ('seller', '{\"tel\":\"02\",\"wing_id\":\"wing\"}');";

    #[test]
    fn what_was_kept_for_a_marketplace_goes_to_its_store() {
        let c = from_0_1_1("one", &format!("INSERT INTO stores (id, market, account, name, checked_at) VALUES (3, 'coupang', 'a', '쿠팡', 0), (4, 'naver', 'b', '집', 0); {KEPT}"));
        assert_eq!(text(&c, ADS), "3 2026-12-01 700, 4 2026-12-01 90");
        assert_eq!(setting(&c, "ads.daily.4").unwrap().unwrap(), "{\"amount\":90,\"from\":\"2026-12-02\"}");
        assert_eq!(text(&c, "SELECT sum(amount) || '' FROM ads WHERE market = 'coupang'"), "700", "an older version still finds its own");
        let seller = crate::reg::Seller::load(&c).unwrap();
        assert_eq!((seller.wing_id(3), seller.tel.as_str()), ("wing", "02"));
    }

    #[test]
    fn two_coupang_stores_are_asked_for_their_wing_ids_and_get_two_names() {
        let c = from_0_1_1("two", &format!("INSERT INTO stores (id, market, account, name, checked_at) VALUES (1, 'coupang', 'a', '쿠팡', 0), (2, 'coupang', 'b', '쿠팡', 0), (5, 'coupang', 'c', '쿠팡 3', 0); INSERT INTO left_stores VALUES ('naver', 'n', 4, 1); {KEPT}"));
        assert_eq!(text(&c, "SELECT group_concat(name, ', ') FROM (SELECT name FROM stores ORDER BY id)"), "쿠팡, 쿠팡 4, 쿠팡 3");
        assert!(crate::reg::Seller::load(&c).unwrap().wing_ids.is_empty());
        // Naver had left, so its daily amount is written down up to today and does not go on.
        let today = crate::sell::collect::today();
        assert_eq!(text(&c, "SELECT group_concat(DISTINCT key) FROM settings WHERE key LIKE 'ads.daily.%'"), "");
        assert_eq!(text(&c, "SELECT min(day) || ' ' || max(day) || ' ' || count(*) FROM store_ads WHERE store_id = 4"), format!("2026-12-01 {today} {}", (today - chrono::NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()).num_days()));
    }

    #[test]
    fn the_wing_id_waits_for_the_one_coupang_store_that_left() {
        let c = from_0_1_1("left", &format!("INSERT INTO left_stores VALUES ('coupang', 'a', 2, 1); {KEPT}"));
        assert_eq!(crate::reg::Seller::load(&c).unwrap().wing_id(2), "wing");
    }

    #[test]
    fn a_new_file_and_one_without_stores_open() {
        assert_eq!(text(&from_0_1_1("none", KEPT), ADS), "");
        assert_eq!(text(&from_0_1_1("empty", ""), ADS), "");
        let broken = "INSERT INTO settings VALUES ('ads.naver_daily', ''), ('seller', ''); INSERT INTO left_stores VALUES ('naver', 'n', 1, 1), ('coupang', 'c', 2, 1);";
        assert_eq!(text(&from_0_1_1("broken", broken), ADS), "");
    }
}
