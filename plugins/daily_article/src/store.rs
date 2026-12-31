use crate::feed::Keep;
use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::Error::FromSqlConversionFailure;
use rusqlite::types::Type;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

/// Posts kept to know what was read before, and how long what the person did is kept.
const POSTS_MAX: i64 = 20_000;
const VIEW_DAYS: i64 = 400;
const DELETE_ITEM: &str = "DELETE FROM items WHERE id = ?1";

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Source {
    pub id: String,
    pub url: String,
    pub kind: String,
    pub feed_url: Option<String>,
    pub title: String,
    pub added_at: String,
    pub checked_at: Option<String>,
    pub error: Option<String>,
    /// Date of the newest post seen in the feed.
    #[serde(default)]
    pub latest_at: Option<String>,
    /// `found` when a search brought it. Empty when the person gave the address; those are never taken off.
    #[serde(default)]
    pub origin: String,
    /// On a subject next to the interests, not one the person named.
    #[serde(default)]
    pub beside: bool,
    /// The person asked to keep it even when it is hardly read.
    #[serde(default)]
    pub keep: bool,
    /// One line on why the search brought it.
    #[serde(default)]
    pub about: String,
}

impl Source {
    /// The same blog, also when one was given by its feed and the other by its front page.
    pub fn same(&self, other: &Source) -> bool {
        self.id == other.id || (self.feed_url.is_some() && self.feed_url == other.feed_url)
    }
}

/// What the model said about a post before it was chosen.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Judge {
    /// Id in [`Topics`], empty when none fits.
    pub topic: String,
    /// One or two of [`crate::pick::GENRES`], the main one first.
    #[serde(default)]
    pub genres: Vec<String>,
    pub tags: Vec<String>,
    pub depth: u8,
    pub fit: u8,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Post {
    pub id: String,
    pub source_id: String,
    pub url: String,
    pub title: String,
    pub published_at: Option<String>,
    pub added_at: String,
    /// The first words, for the model to judge from.
    #[serde(default)]
    pub excerpt: String,
    #[serde(default)]
    pub judge: Option<Judge>,
    /// The body when the feed carried it. In its own column, read only when the article is made.
    #[serde(skip)]
    pub text: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Topic {
    pub id: String,
    pub name: String,
    /// Not used for new posts any more; earlier articles still carry it.
    #[serde(default)]
    pub off: bool,
}

/// Topics made from the interests. Articles keep the id, so a name can change with the language.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Topics {
    pub lang: String,
    pub interests: String,
    pub list: Vec<Topic>,
}

/// What the person did with one article on one day. When it is added to a row that is already there, `opens` and
/// `seconds` add up and the rest keep the larger value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub item: String,
    pub day: String,
    pub source: String,
    pub topic: String,
    pub bucket: String,
    pub shown: bool,
    pub opens: i64,
    pub seconds: i64,
    /// How far the article was scrolled, and how much of the short was played, in percent.
    pub progress: i64,
    pub short: i64,
    pub saved: bool,
    /// The original page was opened.
    pub origin: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Dropped {
    pub at: String,
    /// `usage` when the plugin took it off, `person` when the person did.
    pub by: String,
    #[serde(default)]
    pub shown: usize,
    #[serde(default)]
    pub opened: usize,
    /// Another source was looked for since.
    #[serde(default)]
    pub replaced: bool,
    pub source: Source,
}

/// What becomes of the list when it is made again.
#[derive(Default)]
pub struct NewList {
    pub save: Vec<Item>,
    /// Posts that no feed brought.
    pub posts: Vec<Post>,
    pub delete: Vec<String>,
    /// Posts that are taken from the pool, and that go back to it.
    pub used: Vec<String>,
    pub back: Vec<String>,
}

impl NewList {
    /// An article that leaves is an earlier article. One that was never made is gone, and its post goes back to the
    /// pool when `again` says it may be chosen once more.
    pub fn leave(&mut self, item: Item, again: bool) {
        if item.readable() {
            self.save.push(item.off_list());
            return;
        }
        if again {
            self.back.push(item.id.clone());
        }
        self.delete.push(item.id);
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct DiagramItem {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub side: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Diagram {
    pub kind: String,
    #[serde(default)]
    pub heading: String,
    #[serde(default)]
    pub left: String,
    #[serde(default)]
    pub right: String,
    #[serde(default)]
    pub items: Vec<DiagramItem>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Scene {
    pub narration: String,
    pub diagram: Diagram,
    #[serde(default)]
    pub duration_ms: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Item {
    pub id: String,
    pub source_id: String,
    pub url: String,
    pub site: String,
    pub original_title: String,
    pub published_at: Option<String>,
    pub fetched_at: String,
    pub status: String,
    pub error: Option<String>,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub summary: Vec<String>,
    #[serde(default)]
    pub article: String,
    #[serde(default)]
    pub scenes: Vec<Scene>,
    #[serde(default)]
    pub voiced: bool,
    pub saved_at: Option<String>,
    pub saved_path: Option<String>,
    /// Fingerprint of the note as the plugin wrote it. A note with another one holds the user's own changes.
    #[serde(default)]
    pub saved_text: Option<String>,
    pub video_path: Option<String>,
    /// On the list of the day, since the list of which day, and as which part of it: `fresh` · `usual` · `deep`.
    #[serde(default)]
    pub listed: bool,
    #[serde(default)]
    pub listed_on: Option<String>,
    #[serde(default)]
    pub bucket: String,
    /// The person gave the address of this post.
    #[serde(default)]
    pub by_hand: bool,
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub score: f64,
    #[serde(default)]
    pub image: Option<String>,
    /// The original is longer than what was read.
    #[serde(default)]
    pub cut: bool,
    /// Minutes to read, and the length of the short (0 without one). Kept so that a list needs neither text nor scenes.
    #[serde(default)]
    pub minutes: u32,
    #[serde(default)]
    pub short_ms: u64,
    /// A short is wanted, and the day of the list that gave it one of its shorts.
    #[serde(default)]
    pub short: bool,
    #[serde(default)]
    pub short_day: Option<String>,
    /// How often making it failed.
    #[serde(default)]
    pub tries: u32,
}

impl Item {
    /// The order of the list.
    pub fn best_first(a: &Item, b: &Item) -> Ordering {
        b.score.total_cmp(&a.score).then_with(|| a.id.cmp(&b.id))
    }

    pub fn total_ms(&self) -> u64 {
        self.scenes.iter().map(|s| s.duration_ms).sum()
    }

    /// A short that was still to be made is not made any more.
    pub fn without_waiting_short(self) -> Item {
        if !self.scenes.is_empty() {
            return self;
        }
        let status = if self.readable() && self.status == "queued" {
            "ready".into()
        } else {
            self.status
        };
        Item {
            short: false,
            short_day: None,
            status,
            ..self
        }
    }

    /// An article that is there to read, as it leaves the list.
    pub fn off_list(&self) -> Item {
        Item {
            listed: false,
            ..self.clone().without_waiting_short()
        }
    }

    /// The article is there to read, even while its short is being made.
    pub fn readable(&self) -> bool {
        !self.article.is_empty()
    }

    /// The article to read. A model often writes the title over it once more, and every place that shows it has the
    /// title there already.
    pub fn body(&self) -> &str {
        let text = self.article.trim_start();
        match text.split_once('\n') {
            Some((first, rest)) if first.starts_with("# ") => rest.trim_start_matches(['\r', '\n']),
            _ => text,
        }
    }

    pub fn display_title(&self) -> &str {
        if self.title.is_empty() {
            &self.original_title
        } else {
            &self.title
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct State {
    /// The local day of the last daily run that got as far as a new list.
    pub last_run_date: Option<String>,
    /// The last time the daily run started, and how often it did that day.
    #[serde(default)]
    pub tried_at: Option<String>,
    #[serde(default)]
    pub tries: u32,
    /// The last time new blogs were looked for without being asked.
    #[serde(default)]
    pub topped_up_at: Option<String>,
    /// Why the last run stopped early, for the screen. Gone after the next one that gets through.
    #[serde(default)]
    pub trouble: Option<String>,
    /// The day the list is of. Its shorts count for that day until the next run of the day.
    #[serde(default)]
    pub list_day: Option<String>,
    /// The feeds are still to be read for a list that lets go of this much.
    #[serde(default)]
    pub again: Option<Keep>,
    /// An article is gone from the list and nothing took its place.
    #[serde(default)]
    pub hole: bool,
    /// Shorts of a day whose articles the person deleted: they still count as shorts of that day.
    #[serde(default)]
    pub deleted_on: String,
    #[serde(default)]
    pub deleted_shorts: usize,
}

pub fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub fn parse_time(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|d| d.with_timezone(&Utc))
}

pub fn url_id(url: &str) -> String {
    let normalized = url
        .trim()
        .split('#')
        .next()
        .unwrap_or_default()
        .trim_end_matches('/');
    fingerprint(normalized.as_bytes())
}

pub fn fingerprint(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

pub fn valid_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Schema changes, numbered like `migrations/NNNN_*.sql`. The app applies them before it starts the plugin;
/// the plugin applies any still missing so it also runs on its own (tests, older hosts).
const MIGRATIONS: [&str; 2] = [
    include_str!("../migrations/0001_init.sql"),
    include_str!("../migrations/0002_feed.sql"),
];
const MIGRATED_SUFFIX: &str = "migrated";

/// The plugin's own SQLite file: `TTING_TASK_MANAGER_PLUGIN_DB` (or `host.db_path`), else `<data>/daily_article.sqlite`.
pub fn db_path(data: &Path, given: Option<&str>) -> PathBuf {
    given
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("TTING_TASK_MANAGER_PLUGIN_DB")
                .ok()
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
        })
        .unwrap_or_else(|| data.join("daily_article.sqlite"))
}

fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let found: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if found >= MIGRATIONS.len() as i64 {
        return Ok(());
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let found: i64 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    for (n, sql) in MIGRATIONS.iter().enumerate().skip(found as usize) {
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", n as i64 + 1)?;
    }
    tx.commit()
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Renames a JSON file the plugin used before SQLite to `<name>.migrated`.
fn retire(path: &Path) {
    let mut to = path.as_os_str().to_owned();
    to.push(format!(".{MIGRATED_SUFFIX}"));
    let _ = fs::rename(path, to);
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

pub struct Store {
    pub root: PathBuf,
    pub db: PathBuf,
    /// Something asked of this store could not be read.
    unread: AtomicBool,
}

fn put_posts(c: &Connection, posts: &[Post]) -> Result<(), String> {
    for p in posts {
        c.execute(
            "INSERT OR IGNORE INTO posts (id, source, added_at, published_at, judged, data, text) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                p.id,
                p.source_id,
                p.added_at,
                p.published_at,
                p.judge.is_some(),
                serde_json::to_string(p).map_err(err)?,
                p.text
            ],
        )
        .map_err(err)?;
    }
    Ok(())
}

fn put_sources(c: &Connection, sources: &[Source]) -> Result<(), String> {
    c.execute("DELETE FROM sources", []).map_err(err)?;
    for (pos, s) in sources.iter().enumerate() {
        c.execute(
            "INSERT OR REPLACE INTO sources (id, pos, data) VALUES (?1, ?2, ?3)",
            params![s.id, pos as i64, serde_json::to_string(s).map_err(err)?],
        )
        .map_err(err)?;
    }
    Ok(())
}

fn put_dropped(c: &Connection, d: &Dropped) -> Result<(), String> {
    c.execute(
        "INSERT OR REPLACE INTO dropped (id, at, data) VALUES (?1, ?2, ?3)",
        params![d.source.id, d.at, serde_json::to_string(d).map_err(err)?],
    )
    .map(|_| ())
    .map_err(err)
}

impl Store {
    pub fn new(root: &Path, db: &Path) -> Self {
        Store {
            root: root.to_path_buf(),
            db: db.to_path_buf(),
            unread: AtomicBool::new(false),
        }
    }

    fn conn(&self) -> Result<Connection, String> {
        if let Some(dir) = self.db.parent() {
            fs::create_dir_all(dir).map_err(err)?;
        }
        let mut conn = Connection::open(&self.db).map_err(err)?;
        conn.busy_timeout(Duration::from_secs(5)).map_err(err)?;
        migrate(&mut conn).map_err(err)?;
        Ok(conn)
    }

    /// Reads with `f`. What cannot be read reads as nothing, and the store remembers it: see `whole`.
    fn read<T: Default>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> T {
        self.conn()
            .and_then(|c| f(&c).map_err(err))
            .unwrap_or_else(|e| {
                eprintln!("storage: {e}");
                self.unread.store(true, Relaxed);
                T::default()
            })
    }

    /// Fails when something this store was asked for could not be read, so that nobody takes it for an empty plugin.
    pub fn whole(&self) -> Result<(), String> {
        if self.unread.load(Relaxed) {
            return Err("what is stored could not be read".into());
        }
        Ok(())
    }

    /// A connection to write with. Many writes put back a whole list that was read before, so none are made after a
    /// read that failed.
    fn writing(&self) -> Result<Connection, String> {
        self.whole()?;
        self.conn()
    }

    fn get<T: DeserializeOwned + Default>(&self, key: &str) -> T {
        self.one("SELECT value FROM kv WHERE key = ?1", key)
            .unwrap_or_default()
    }

    /// The JSON in the first column of the row that `id` names.
    fn one<T: DeserializeOwned>(&self, sql: &str, id: &str) -> Option<T> {
        let text: Option<String> = self.read(|c| c.query_row(sql, [id], |r| r.get(0)).optional());
        serde_json::from_str(&text?).ok()
    }

    fn put<T: Serialize>(&self, key: &str, value: &T) -> Result<(), String> {
        let text = serde_json::to_string(value).map_err(err)?;
        self.writing()?
            .execute(
                "INSERT INTO kv (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                params![key, text],
            )
            .map(|_| ())
            .map_err(err)
    }

    /// Moves the JSON files of 0.1.x (`sources.json`, `seen.json`, `state.json`, `settings.json`,
    /// `items/<id>/item.json`) into SQLite once, then renames each to `<name>.migrated`.
    /// Returns how many items were imported.
    pub fn import_json_files(&self) -> Result<usize, String> {
        let files =
            ["sources.json", "seen.json", "state.json", "settings.json"].map(|n| self.root.join(n));
        let item_files: Vec<PathBuf> = fs::read_dir(self.root.join("items"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|d| d.path().join("item.json"))
            .filter(|p| p.is_file())
            .collect();
        if !files.iter().any(|p| p.is_file()) && item_files.is_empty() {
            return Ok(0);
        }
        let mut conn = self.writing()?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let done: bool = tx
            .query_row("SELECT 1 FROM kv WHERE key = 'json_imported'", [], |_| {
                Ok(())
            })
            .is_ok();
        let mut imported = 0;
        if !done {
            if let Some(sources) = read_json::<Vec<Source>>(&files[0]) {
                for (pos, s) in sources.iter().enumerate() {
                    tx.execute(
                        "INSERT OR IGNORE INTO sources (id, pos, data) VALUES (?1, ?2, ?3)",
                        params![s.id, pos as i64, serde_json::to_string(s).map_err(err)?],
                    )
                    .map_err(err)?;
                }
            }
            for (key, file) in [("state", &files[2]), ("settings", &files[3])] {
                if let Some(v) = read_json::<serde_json::Value>(file) {
                    tx.execute(
                        "INSERT OR IGNORE INTO kv (key, value) VALUES (?1, ?2)",
                        params![key, v.to_string()],
                    )
                    .map_err(err)?;
                }
            }
            for file in &item_files {
                if let Some(item) = read_json::<Item>(file).filter(|i| valid_id(&i.id)) {
                    imported += insert_item(&tx, &item, true)?;
                }
            }
            tx.execute(
                "INSERT INTO kv (key, value) VALUES ('json_imported', ?1)",
                [now()],
            )
            .map_err(err)?;
        }
        tx.commit().map_err(err)?;
        files
            .iter()
            .chain(&item_files)
            .filter(|p| p.is_file())
            .for_each(|p| retire(p));
        Ok(imported)
    }

    /// The list is always written back as a whole, so one that is not understood counts as not read.
    pub fn sources(&self) -> Vec<Source> {
        self.rows("SELECT data FROM sources ORDER BY pos, id", [], |r| {
            serde_json::from_str(&r.get::<_, String>(0)?)
                .map_err(|e| FromSqlConversionFailure(0, Type::Text, Box::new(e)))
        })
    }

    pub fn save_sources(&self, sources: &[Source]) -> Result<(), String> {
        let mut conn = self.writing()?;
        let tx = conn.transaction().map_err(err)?;
        put_sources(&tx, sources)?;
        tx.commit().map_err(err)
    }

    /// Follows what the person picked and closes the search it came from. Both, or nothing.
    pub fn save_picked(&self, sources: &[Source]) -> Result<(), String> {
        let mut conn = self.writing()?;
        let tx = conn.transaction().map_err(err)?;
        put_sources(&tx, sources)?;
        tx.execute("DELETE FROM kv WHERE key = 'research'", [])
            .map_err(err)?;
        tx.commit().map_err(err)
    }

    /// Stops following a source: it goes to the ones that were taken off, with its posts that are in no list. All of it, or nothing.
    pub fn take_off(&self, d: &Dropped) -> Result<(), String> {
        let mut conn = self.writing()?;
        let tx = conn.transaction().map_err(err)?;
        put_dropped(&tx, d)?;
        for sql in [
            "DELETE FROM sources WHERE id = ?1",
            "DELETE FROM posts WHERE used = 0 AND source = ?1",
        ] {
            tx.execute(sql, [&d.source.id]).map_err(err)?;
        }
        tx.commit().map_err(err)
    }

    /// Follows sources that were taken off again: `sources` is the whole list with them, `ids` the ones that are back.
    pub fn take_back(&self, sources: &[Source], ids: &[String]) -> Result<(), String> {
        let mut conn = self.writing()?;
        let tx = conn.transaction().map_err(err)?;
        put_sources(&tx, sources)?;
        for id in ids {
            tx.execute("DELETE FROM dropped WHERE id = ?1", [id])
                .map_err(err)?;
        }
        tx.commit().map_err(err)
    }

    /// Every post already read or made into an article, so none comes in twice.
    pub fn known(&self) -> HashSet<String> {
        self.rows("SELECT id FROM posts UNION SELECT id FROM items", [], |r| {
            r.get(0)
        })
        .into_iter()
        .collect()
    }

    fn rows<T>(
        &self,
        sql: &str,
        params: impl rusqlite::Params,
        f: impl FnMut(&rusqlite::Row) -> rusqlite::Result<T>,
    ) -> Vec<T> {
        self.read(|c| c.prepare(sql)?.query_map(params, f)?.collect())
    }

    pub fn add_posts(&self, posts: &[Post]) -> Result<(), String> {
        let mut conn = self.writing()?;
        let tx = conn.transaction().map_err(err)?;
        put_posts(&tx, posts)?;
        tx.commit().map_err(err)
    }

    /// Posts that may still be chosen, newest first.
    pub fn pool(&self) -> Vec<Post> {
        self.rows(
            "SELECT data FROM posts WHERE used = 0 ORDER BY published_at DESC, id",
            [],
            |r| r.get::<_, String>(0),
        )
        .iter()
        .filter_map(|s| serde_json::from_str(s).ok())
        .collect()
    }

    pub fn post(&self, id: &str) -> Option<Post> {
        let row: Option<(String, Option<String>)> = self.read(|c| {
            c.query_row("SELECT data, text FROM posts WHERE id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
        });
        let (data, text) = row?;
        let post: Post = serde_json::from_str(&data).ok()?;
        Some(Post { text, ..post })
    }

    /// Writes what the model said about posts.
    pub fn save_judged(&self, posts: &[Post]) -> Result<(), String> {
        let mut conn = self.writing()?;
        let tx = conn.transaction().map_err(err)?;
        for p in posts {
            tx.execute(
                "UPDATE posts SET judged = ?2, data = ?3 WHERE id = ?1",
                params![
                    p.id,
                    p.judge.is_some(),
                    serde_json::to_string(p).map_err(err)?
                ],
            )
            .map_err(err)?;
        }
        tx.commit().map_err(err)
    }

    /// The article is made: the body the feed carried is in `source.txt` now.
    pub fn forget_text(&self, id: &str) {
        let _ = self
            .writing()
            .map(|c| c.execute("UPDATE posts SET text = NULL WHERE id = ?1", [id]));
    }

    /// Posts of a source that is gone and were not chosen.
    #[cfg(test)]
    pub fn drop_pool(&self, source: &str) -> Result<(), String> {
        self.writing()?
            .execute("DELETE FROM posts WHERE used = 0 AND source = ?1", [source])
            .map(|_| ())
            .map_err(err)
    }

    /// Lets go of the oldest posts and views.
    pub fn trim(&self, now: DateTime<Utc>) {
        let day = (now - chrono::Duration::days(VIEW_DAYS))
            .format("%Y-%m-%d")
            .to_string();
        let _ = self.writing().map(|c| {
            c.execute("DELETE FROM views WHERE day < ?1", [day])?;
            c.execute(
                "DELETE FROM posts WHERE id IN (SELECT id FROM posts ORDER BY added_at DESC, id LIMIT -1 OFFSET ?1)",
                [POSTS_MAX],
            )
        });
    }

    pub fn add_view(&self, v: &View) -> Result<(), String> {
        self.writing()?
            .execute(
                "INSERT INTO views (item, day, source, topic, bucket, shown, opens, seconds, progress, short, saved, origin)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                 ON CONFLICT (item, day) DO UPDATE SET
                   shown = max(shown, excluded.shown), opens = opens + excluded.opens, seconds = seconds + excluded.seconds,
                   progress = max(progress, excluded.progress), short = max(short, excluded.short),
                   saved = max(saved, excluded.saved), origin = max(origin, excluded.origin)",
                params![
                    v.item, v.day, v.source, v.topic, v.bucket, v.shown, v.opens, v.seconds, v.progress, v.short,
                    v.saved, v.origin
                ],
            )
            .map(|_| ())
            .map_err(err)
    }

    /// What was done from `day` on.
    pub fn views(&self, day: &str) -> Vec<View> {
        self.rows(
            "SELECT item, day, source, topic, bucket, shown, opens, seconds, progress, short, saved, origin
             FROM views WHERE day >= ?1 ORDER BY day, item",
            [day],
            |r| {
                Ok(View {
                    item: r.get(0)?,
                    day: r.get(1)?,
                    source: r.get(2)?,
                    topic: r.get(3)?,
                    bucket: r.get(4)?,
                    shown: r.get(5)?,
                    opens: r.get(6)?,
                    seconds: r.get(7)?,
                    progress: r.get(8)?,
                    short: r.get(9)?,
                    saved: r.get(10)?,
                    origin: r.get(11)?,
                })
            },
        )
    }

    /// Sources taken off, the latest first.
    pub fn dropped(&self) -> Vec<Dropped> {
        self.rows("SELECT data FROM dropped ORDER BY at DESC, id", [], |r| {
            r.get::<_, String>(0)
        })
        .iter()
        .filter_map(|s| serde_json::from_str(s).ok())
        .collect()
    }

    pub fn save_dropped(&self, d: &Dropped) -> Result<(), String> {
        put_dropped(&self.writing()?, d)
    }

    pub fn topics(&self) -> Topics {
        self.get("topics")
    }

    pub fn save_topics(&self, topics: &Topics) -> Result<(), String> {
        self.put("topics", topics)
    }

    pub fn state(&self) -> State {
        self.get("state")
    }

    pub fn save_state(&self, state: &State) -> Result<(), String> {
        self.put("state", state)
    }

    /// What the person last typed into "find blogs".
    pub fn interests(&self) -> String {
        self.get("interests")
    }

    pub fn save_interests(&self, text: &str) -> Result<(), String> {
        self.put("interests", &text)
    }

    /// The last search for blogs: what was found and checked, until the person closes it.
    pub fn research(&self) -> Option<crate::discover::Research> {
        self.get("research")
    }

    pub fn save_research(
        &self,
        research: Option<&crate::discover::Research>,
    ) -> Result<(), String> {
        self.put("research", &research)
    }

    /// Snapshot of `{ config, lang, vaults }` for the MCP server, which runs without the app.
    pub fn save_settings(&self, settings: &serde_json::Value) -> Result<(), String> {
        self.put("settings", settings)
    }

    #[cfg(test)]
    pub fn settings(&self) -> serde_json::Value {
        self.get("settings")
    }

    /// Folder for the item's binary files (source text, scene audio, frames). The item itself is in SQLite.
    pub fn item_dir(&self, id: &str) -> PathBuf {
        self.root.join("items").join(id)
    }

    pub fn item(&self, id: &str) -> Option<Item> {
        if !valid_id(id) {
            return None;
        }
        self.one("SELECT data FROM items WHERE id = ?1", id)
    }

    /// Writes a new list at once, so that one cut off half way leaves the one from before.
    pub fn save_list(&self, new: &NewList) -> Result<(), String> {
        let mut conn = self.writing()?;
        let tx = conn.transaction().map_err(err)?;
        for id in &new.delete {
            tx.execute("DELETE FROM items WHERE id = ?1", [id])
                .map_err(err)?;
        }
        for item in &new.save {
            insert_item(&tx, item, false)?;
        }
        put_posts(&tx, &new.posts)?;
        for (ids, used) in [(&new.back, false), (&new.used, true)] {
            for id in ids {
                tx.execute(
                    "UPDATE posts SET used = ?2 WHERE id = ?1",
                    params![id, used],
                )
                .map_err(err)?;
            }
        }
        tx.commit().map_err(err)?;
        for id in &new.delete {
            let _ = fs::remove_dir_all(self.item_dir(id));
        }
        Ok(())
    }

    /// An article without its text and scenes.
    pub fn item_head(&self, id: &str) -> Option<Item> {
        self.read_items(
            "SELECT json_remove(data, '$.article', '$.scenes') FROM items WHERE id = ?1",
            [id],
        )
        .pop()
    }

    pub fn save_item(&self, item: &Item) -> Result<(), String> {
        if !valid_id(&item.id) {
            return Err("invalid id".into());
        }
        fs::create_dir_all(self.item_dir(&item.id)).map_err(err)?;
        insert_item(&self.writing()?, item, false).map(|_| ())
    }

    /// Articles without their text and scenes, the latest first.
    pub fn items(&self, limit: usize) -> Vec<Item> {
        self.read_items(
            "SELECT json_remove(data, '$.article', '$.scenes') FROM items ORDER BY fetched_at DESC, published_at DESC LIMIT ?1",
            [limit as i64],
        )
    }

    /// The list of the day, whole.
    pub fn listed(&self) -> Vec<Item> {
        self.read_items(
            "SELECT data FROM items WHERE listed = 1 ORDER BY fetched_at DESC, published_at DESC",
            [],
        )
    }

    /// Articles with a short, whole, the latest first.
    pub fn with_shorts(&self, limit: usize) -> Vec<Item> {
        self.read_items(
            "SELECT data FROM items WHERE json_array_length(data, '$.scenes') > 0 ORDER BY fetched_at DESC, published_at DESC LIMIT ?1",
            [limit as i64],
        )
    }

    fn read_items(&self, sql: &str, params: impl rusqlite::Params) -> Vec<Item> {
        self.rows(sql, params, |r| r.get::<_, String>(0))
            .iter()
            .filter_map(|s| serde_json::from_str(s).ok())
            .collect()
    }

    fn count(&self, sql: &str, params: impl rusqlite::Params) -> usize {
        self.read(|c| c.query_row(sql, params, |r| r.get::<_, i64>(0))) as usize
    }

    /// How many articles are not on the list, and how many are saved.
    pub fn counts(&self) -> (usize, usize) {
        (
            self.count("SELECT count(*) FROM items WHERE listed = 0", []),
            self.count("SELECT count(*) FROM items WHERE saved_at IS NOT NULL", []),
        )
    }

    /// Shorts already given out by the list of a day.
    pub fn shorts_on(&self, day: &str) -> usize {
        let state = self.state();
        let deleted = if state.deleted_on == day {
            state.deleted_shorts
        } else {
            0
        };
        deleted
            + self.count(
                "SELECT count(*) FROM items WHERE json_extract(data, '$.short_day') = ?1",
                [day],
            )
    }

    /// Deletes an article that must not come in again, also one from before posts were kept. Both, or nothing.
    pub fn delete_for_good(&self, id: &str) -> Result<(), String> {
        self.delete(
            id,
            &[
                "INSERT OR IGNORE INTO posts (id, source, added_at, used, judged, data)
                 SELECT id, coalesce(json_extract(data, '$.source_id'), ''), strftime('%Y-%m-%dT%H:%M:%SZ', 'now'), 1, 1, '{}'
                 FROM items WHERE id = ?1",
                DELETE_ITEM,
            ],
        )
    }

    pub fn delete_item(&self, id: &str) -> Result<(), String> {
        self.delete(id, &[DELETE_ITEM])
    }

    fn delete(&self, id: &str, steps: &[&str]) -> Result<(), String> {
        if !valid_id(id) {
            return Err("invalid id".into());
        }
        let mut conn = self.writing()?;
        let tx = conn.transaction().map_err(err)?;
        for sql in steps {
            tx.execute(sql, [id]).map_err(err)?;
        }
        tx.commit().map_err(err)?;
        let dir = self.item_dir(id);
        if dir.exists() {
            fs::remove_dir_all(dir).map_err(err)
        } else {
            Ok(())
        }
    }

    /// Removes unsaved items fetched more than `days` ago; returns how many were removed.
    pub fn purge(&self, days: i64, now: DateTime<Utc>) -> usize {
        let mut removed = 0;
        for item in self.items(usize::MAX >> 1) {
            let expired = item.saved_at.is_none()
                && !item.listed
                && parse_time(&item.fetched_at)
                    .is_some_and(|t| t + chrono::Duration::days(days) < now);
            if expired && self.delete_for_good(&item.id).is_ok() {
                removed += 1;
            }
        }
        removed
    }
}

/// Writes one item row; `keep` leaves an existing row alone. Returns 1 when a row was written.
fn insert_item(conn: &Connection, item: &Item, keep: bool) -> Result<usize, String> {
    let verb = if keep {
        "INSERT OR IGNORE"
    } else {
        "INSERT OR REPLACE"
    };
    conn.execute(
        &format!(
            "{verb} INTO items (id, status, fetched_at, published_at, saved_at, data, listed) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)"
        ),
        params![
            item.id,
            item.status,
            item.fetched_at,
            item.published_at,
            item.saved_at,
            serde_json::to_string(item).map_err(err)?,
            item.listed
        ],
    )
    .map_err(err)
}

pub fn expires_in_days(item: &Item, retention_days: i64, now: DateTime<Utc>) -> Option<i64> {
    if item.saved_at.is_some() {
        return None;
    }
    let fetched = parse_time(&item.fetched_at)?;
    let left = fetched + chrono::Duration::days(retention_days) - now;
    Some((left.num_hours() as f64 / 24.0).ceil().max(0.0) as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "daily-article-{}",
            url_id(&format!("{:?}", std::time::Instant::now()))
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn item(id: &str, fetched: &str, saved: bool) -> Item {
        Item {
            id: id.into(),
            fetched_at: fetched.into(),
            status: "ready".into(),
            saved_at: saved.then(|| fetched.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn the_title_over_an_article_is_not_part_of_it() {
        let body = |text: &str| {
            let mut i = item("a", "", false);
            i.article = text.into();
            i.body().to_string()
        };
        assert_eq!(
            body("# Title\n\n## One\n\nText\n# Two"),
            "## One\n\nText\n# Two"
        );
        assert_eq!(body("\n# Title\r\n\r\n    code"), "    code");
        for whole in [
            "## One\n\nText",
            "#tag first\n\nText",
            "Text\n\n# One",
            "# Only",
        ] {
            assert_eq!(body(whole), whole);
        }
    }

    #[test]
    fn ids_are_stable_and_ignore_fragments() {
        assert_eq!(
            url_id("https://a.dev/post/#top"),
            url_id("https://a.dev/post")
        );
        assert!(valid_id(&url_id("https://a.dev/post")));
        assert!(!valid_id("../etc/passwd0000"));
    }

    fn store_at(dir: &Path) -> Store {
        Store::new(dir, &dir.join("daily_article.sqlite"))
    }

    #[test]
    fn purge_keeps_saved_and_recent_items() {
        let store = store_at(&temp());
        let now = parse_time("2026-12-14T00:00:00Z").unwrap();
        store
            .save_item(&item("aaaaaaaaaaaaaaaa", "2026-08-01T00:00:00Z", false))
            .unwrap();
        store
            .save_item(&item("bbbbbbbbbbbbbbbb", "2026-08-01T00:00:00Z", true))
            .unwrap();
        store
            .save_item(&item("cccccccccccccccc", "2026-12-01T00:00:00Z", false))
            .unwrap();
        assert_eq!(store.purge(90, now), 1);
        let left: Vec<String> = store.items(99).into_iter().map(|i| i.id).collect();
        assert_eq!(left, ["cccccccccccccccc", "bbbbbbbbbbbbbbbb"]);
        // It has no post, coming from an older version, and is still not read in again.
        assert!(store.known().contains("aaaaaaaaaaaaaaaa"));
        assert!(store.pool().is_empty() && store.post("aaaaaaaaaaaaaaaa").is_none());
        assert_eq!(
            expires_in_days(&store.item("cccccccccccccccc").unwrap(), 90, now),
            Some(77)
        );
        assert_eq!(
            expires_in_days(&store.item("bbbbbbbbbbbbbbbb").unwrap(), 90, now),
            None
        );
        let _ = fs::remove_dir_all(&store.root);
    }

    #[test]
    fn interests_and_the_last_search_are_kept_until_cleared() {
        let dir = temp();
        let store = store_at(&dir);
        assert_eq!(store.interests(), "");
        assert!(store.research().is_none());
        store.save_interests("AI agents, new papers").unwrap();
        let research = crate::discover::Research {
            interests: "AI agents, new papers".into(),
            status: "done".into(),
            dropped: 3,
            ..Default::default()
        };
        store.save_research(Some(&research)).unwrap();
        assert_eq!(store.interests(), "AI agents, new papers");
        assert_eq!(store.research(), Some(research));
        store.save_research(None).unwrap();
        assert!(store.research().is_none());
        assert_eq!(store.interests(), "AI agents, new papers");
        // A source saved before `latest_at` existed still reads.
        let old: Source = serde_json::from_str(
            r#"{"id":"a","url":"https://a.dev","kind":"blog","feed_url":null,"title":"A","added_at":"x","checked_at":null,"error":null}"#,
        )
        .unwrap();
        assert!(old.latest_at.is_none());
        let _ = fs::remove_dir_all(dir);
    }

    fn post(id: &str, source: &str, at: &str) -> Post {
        Post {
            id: id.into(),
            source_id: source.into(),
            url: format!("https://a.dev/{id}"),
            title: id.into(),
            published_at: Some(at.into()),
            added_at: at.into(),
            text: Some("The body".into()),
            ..Default::default()
        }
    }

    #[test]
    fn a_list_that_could_not_be_read_is_not_written_over() {
        let dir = temp();
        let blog = |id: &str| Source {
            id: id.into(),
            url: format!("https://{id}.dev"),
            ..Default::default()
        };
        store_at(&dir).save_sources(&[blog("a")]).unwrap();
        let rename = |from: &str, to: &str| {
            let sql = format!("ALTER TABLE {from} RENAME TO {to}");
            store_at(&dir).conn().unwrap().execute(&sql, []).unwrap();
        };
        let store = store_at(&dir);
        rename("sources", "away");
        assert!(store.sources().is_empty() && store.whole().is_err());
        rename("away", "sources");
        store.save_sources(&[blog("b")]).unwrap_err();
        assert_eq!(store_at(&dir).sources()[0].id, "a");
        let garble = "UPDATE sources SET data = '{'";
        store_at(&dir).conn().unwrap().execute(garble, []).unwrap();
        let store = store_at(&dir);
        assert!(store.sources().is_empty());
        store.save_sources(&[blog("b")]).unwrap_err();
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn posts_wait_in_the_pool_until_they_are_used() {
        let store = store_at(&temp());
        let (a, b, c) = (
            post("a", "s1", "2026-12-01T00:00:00Z"),
            post("b", "s1", "2026-12-03T00:00:00Z"),
            post("c", "s2", "2026-12-02T00:00:00Z"),
        );
        store.add_posts(&[a.clone(), b, c]).unwrap();
        store
            .add_posts(&[Post {
                title: "again".into(),
                ..a
            }])
            .unwrap();
        let ids = |s: &Store| s.pool().into_iter().map(|p| p.id).collect::<Vec<_>>();
        assert_eq!(ids(&store), ["b", "c", "a"]);
        assert_eq!(store.post("a").unwrap().title, "a");
        assert_eq!(store.post("a").unwrap().text.as_deref(), Some("The body"));

        let judge = Judge {
            topic: "t1".into(),
            depth: 70,
            fit: 80,
            ..Default::default()
        };
        let mut c = store.post("c").unwrap();
        c.judge = Some(judge.clone());
        store.save_judged(&[c]).unwrap();
        assert_eq!(store.post("c").unwrap().judge, Some(judge));

        let used = NewList {
            used: vec!["b".into()],
            ..Default::default()
        };
        store.save_list(&used).unwrap();
        store.forget_text("b");
        assert!(store.post("b").unwrap().text.is_none());
        store.drop_pool("s1").unwrap();
        assert_eq!(ids(&store), ["c"]);
        // A used post of a source that is gone is still known, so it does not come back.
        store
            .save_item(&item("aaaaaaaaaaaaaaaa", "2026-12-01T00:00:00Z", false))
            .unwrap();
        let mut known: Vec<String> = store.known().into_iter().collect();
        known.sort();
        assert_eq!(known, ["aaaaaaaaaaaaaaaa", "b", "c"]);
        let _ = fs::remove_dir_all(&store.root);
    }

    #[test]
    fn what_was_done_in_a_day_adds_up() {
        let store = store_at(&temp());
        let v = |f: &dyn Fn(&mut View)| {
            let mut v = View {
                item: "i".into(),
                day: "2026-12-30".into(),
                source: "s".into(),
                bucket: "deep".into(),
                ..Default::default()
            };
            f(&mut v);
            store.add_view(&v).unwrap();
        };
        v(&|v| v.shown = true);
        v(&|v| (v.opens, v.seconds, v.progress) = (1, 40, 80));
        v(&|v| (v.opens, v.seconds, v.progress, v.saved) = (1, 20, 30, true));
        let got = store.views("2026-12-30");
        assert_eq!(got.len(), 1);
        assert!(got[0].shown && got[0].saved && !got[0].origin);
        assert_eq!((got[0].opens, got[0].seconds, got[0].progress), (2, 60, 80));
        assert!(store.views("2026-12-31").is_empty());
        store.trim(parse_time("2028-12-30T00:00:00Z").unwrap());
        assert!(store.views("2026-01-01").is_empty());
        let _ = fs::remove_dir_all(&store.root);
    }

    #[test]
    fn a_list_is_read_without_text_and_scenes() {
        let store = store_at(&temp());
        let mut i = item("aaaaaaaaaaaaaaaa", "2026-12-01T00:00:00Z", false);
        i.article = "Long text".into();
        i.scenes = vec![Scene::default()];
        i.listed = true;
        i.short_day = Some("2026-12-30".into());
        store.save_item(&i).unwrap();
        store
            .save_item(&item("bbbbbbbbbbbbbbbb", "2026-12-02T00:00:00Z", true))
            .unwrap();
        assert!(
            store
                .items(9)
                .iter()
                .all(|i| i.article.is_empty() && i.scenes.is_empty())
        );
        assert_eq!(store.items(1)[0].id, "bbbbbbbbbbbbbbbb");
        assert_eq!(store.listed()[0].article, "Long text");
        assert_eq!(store.with_shorts(9).len(), 1);
        assert_eq!(store.counts(), (1, 1));
        assert_eq!(
            (store.shorts_on("2026-12-30"), store.shorts_on("2026-12-29")),
            (1, 0)
        );
        let _ = fs::remove_dir_all(&store.root);
    }

    /// A file 0.4.0 wrote opens, and its articles are earlier articles.
    #[test]
    fn a_file_from_before_the_list_still_opens() {
        let dir = temp();
        let store = store_at(&dir);
        let conn = Connection::open(&store.db).unwrap();
        conn.execute_batch(MIGRATIONS[0]).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute(
            "INSERT INTO items (id, status, fetched_at, data) VALUES ('aaaaaaaaaaaaaaaa', 'ready', '2026-12-01T00:00:00Z', ?1)",
            [r#"{"id":"aaaaaaaaaaaaaaaa","source_id":"s","url":"https://a.dev/1","site":"a.dev","original_title":"One","published_at":null,"fetched_at":"2026-12-01T00:00:00Z","status":"ready","error":null,"title":"One","article":"Text","saved_at":null,"saved_path":null,"video_path":null}"#],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO kv (key, value) VALUES ('state', '{\"last_run_date\":\"2026-12-29\"}')",
            [],
        )
        .unwrap();
        drop(conn);
        assert!(store.listed().is_empty());
        assert_eq!(store.item("aaaaaaaaaaaaaaaa").unwrap().article, "Text");
        assert_eq!(store.counts(), (1, 0));
        assert_eq!(store.state().last_run_date.as_deref(), Some("2026-12-29"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn json_files_move_into_sqlite_once() {
        let dir = temp();
        let write = |rel: &str, v: serde_json::Value| {
            let p = dir.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, v.to_string()).unwrap();
        };
        write(
            "sources.json",
            serde_json::json!([
                { "id": "b", "url": "https://b.dev", "kind": "blog", "feed_url": null, "title": "B", "added_at": "2026-12-01T00:00:00Z", "checked_at": null, "error": null },
                { "id": "a", "url": "https://a.dev", "kind": "page", "feed_url": null, "title": "A", "added_at": "2026-12-02T00:00:00Z", "checked_at": null, "error": null }
            ]),
        );
        write("seen.json", serde_json::json!(["x", "y"]));
        write(
            "state.json",
            serde_json::json!({ "last_run_date": "2026-12-13" }),
        );
        write("settings.json", serde_json::json!({ "lang": "ko" }));
        let saved = item("aaaaaaaaaaaaaaaa", "2026-12-10T00:00:00Z", true);
        write(
            "items/aaaaaaaaaaaaaaaa/item.json",
            serde_json::to_value(&saved).unwrap(),
        );
        fs::write(dir.join("items/aaaaaaaaaaaaaaaa/scene-0.mp3"), b"mp3").unwrap();

        let store = store_at(&dir);
        assert_eq!(store.import_json_files().unwrap(), 1);
        let ids: Vec<String> = store.sources().into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["b", "a"]);
        assert_eq!(store.state().last_run_date.as_deref(), Some("2026-12-13"));
        assert_eq!(store.settings()["lang"], "ko");
        let got = store.item("aaaaaaaaaaaaaaaa").unwrap();
        assert_eq!(got.saved_at, saved.saved_at);
        for f in [
            "sources.json",
            "seen.json",
            "state.json",
            "settings.json",
            "items/aaaaaaaaaaaaaaaa/item.json",
        ] {
            assert!(!dir.join(f).exists(), "{f} left behind");
            assert!(
                dir.join(format!("{f}.migrated")).is_file(),
                "{f}.migrated missing"
            );
        }
        assert!(dir.join("items/aaaaaaaaaaaaaaaa/scene-0.mp3").is_file());

        // A second run, or a stray file reappearing, imports nothing again.
        write("seen.json", serde_json::json!(["z"]));
        assert_eq!(store.import_json_files().unwrap(), 0);
        let _ = fs::remove_dir_all(&dir);
    }
}
