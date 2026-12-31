use crate::discover;
use crate::export;
use crate::feed::{Keep, Run, TRIES};
use crate::fetch::{self, Reach};
use crate::held::Held;
use crate::host::Host;
use crate::pick::{self, BUCKETS};
use crate::scene::{Ctx, Mode, render};
use crate::store::{
    Dropped, Item, State, Store, View, expires_in_days, fingerprint, now, parse_time, valid_id,
    write_atomic,
};
use crate::text::{clip, domain, minutes, slug};
use crate::tools;
use crate::tts;
use crate::usage::{self, Read, by_item, days_ago, today};
use chrono::{NaiveTime, Utc};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::cmp::Ordering;
use std::collections::HashSet;
use std::fs;
use std::io::{self, BufRead};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

pub const LANGS: [&str; 7] = ["en", "ja", "zh-Hans", "ko", "es", "fr", "pt-BR"];
const METHODS: [&str; 21] = [
    "overview",
    "glance",
    "find_sources",
    "stop_finding",
    "add_sources",
    "close_research",
    "add_source",
    "remove_source",
    "keep_source",
    "restore_source",
    "fetch_now",
    "item",
    "archive",
    "shorts",
    "monitor",
    "track",
    "save",
    "export",
    "make_short",
    "regenerate",
    "delete",
];
/// Earlier articles and shorts the screen is given at once.
const ARCHIVE_MAX: usize = 1000;
const SHORTS_MAX: usize = 60;
/// The longest stay on one article a single report may claim.
const STAY_MAX_S: i64 = 600;
/// How long what is known about the helper programs holds.
const LOOK_AGAIN: Duration = Duration::from_secs(60);
/// The address is a blog where an article was asked for, or the other way round.
pub const OTHER_KIND: &str = "other_kind";
/// How long the app waits at its end for what was asked before.
const LAST_REQUESTS: Duration = Duration::from_secs(2);
const USER_ERROR: i64 = -32000;
const NOT_FOUND: i64 = -32601;

type Rpc = Result<Value, (i64, String)>;

pub fn user(key: &str) -> (i64, String) {
    (USER_ERROR, key.to_string())
}

/// Something could not be read or written on this computer.
pub fn storage(e: impl std::fmt::Display) -> (i64, String) {
    eprintln!("storage: {e}");
    user("error.storage")
}

/// A setting as plugin.json declares it, so that its default and its limits stand in one place.
fn setting(key: &str) -> &'static Value {
    static ALL: LazyLock<Value> = LazyLock::new(|| {
        serde_json::from_str(include_str!("../plugin.json")).expect("plugin.json is JSON")
    });
    let all = ALL["settings"]
        .as_array()
        .expect("plugin.json has settings");
    all.iter()
        .find(|s| s["key"] == key)
        .expect("the setting is in plugin.json")
}

pub fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Default)]
struct Env {
    dir: PathBuf,
    data: PathBuf,
    db: PathBuf,
    lang: String,
    config: Value,
    vaults: Map<String, Value>,
    page_base: String,
}

/// Something that runs in the background. The list is made in one place at a time; next to it one article may be
/// worked on for the person.
#[derive(Clone, Serialize)]
pub struct Job {
    kind: String,
    item: Option<String>,
    /// Of the list: `ask` · `check` · `rank` · `read` · `judge` · `make`.
    #[serde(skip_serializing_if = "Option::is_none")]
    step: Option<String>,
    done: usize,
    total: usize,
    /// Blogs are being looked for, which the person may stop. `true` once they did.
    #[serde(skip_serializing_if = "Option::is_none")]
    stopped: Option<bool>,
}

impl Job {
    pub fn step(first: &str) -> Self {
        Job {
            kind: "feed".into(),
            item: None,
            step: Some(first.into()),
            done: 0,
            total: 0,
            stopped: (first == "ask").then_some(false),
        }
    }

    pub fn item(kind: &str, id: &str) -> Self {
        Job {
            kind: kind.into(),
            item: Some(id.into()),
            step: None,
            done: 0,
            total: 0,
            stopped: None,
        }
    }
}

/// The programs shorts need. `None` until they were looked for.
#[derive(Clone, Default, Serialize)]
struct Helpers {
    #[serde(skip)]
    looked: Option<Instant>,
    #[serde(skip)]
    looking: bool,
    edge_tts: Option<bool>,
    ffmpeg: Option<bool>,
}

#[cfg(test)]
type Brain = Arc<dyn Fn(&str, &Value) -> Result<Value, String> + Send + Sync>;

pub struct App {
    pub host: Host,
    env: RwLock<Env>,
    held: Mutex<Option<Held>>,
    feed: Mutex<Option<Job>>,
    side: Mutex<Option<Job>>,
    /// Articles that are being written now.
    making: Mutex<HashSet<String>>,
    tools: Mutex<Helpers>,
    purged: Mutex<Option<Instant>>,
    pub waited: Mutex<Option<Instant>>,
    /// The blogs that were found, or the list, could not be kept. It stands here, because the storage is what failed.
    pub lost: Mutex<bool>,
    pub items: Mutex<()>,
    pub sources: Mutex<()>,
    state: Mutex<()>,
    #[cfg(test)]
    brain: Mutex<Option<Brain>>,
}

/// Held while an article is written.
pub struct Making<'a>(&'a App, String);

impl Drop for Making<'_> {
    fn drop(&mut self) {
        lock(&self.0.making).remove(&self.1);
    }
}

fn markdown(md: &str) -> String {
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};
    let safe = |url: &str| {
        ["http://", "https://", "mailto:"]
            .iter()
            .any(|p| url.starts_with(p))
    };
    let mut links: Vec<bool> = Vec::new();
    let events = Parser::new_ext(md, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH)
        .filter_map(|ev| match ev {
            Event::Html(s) | Event::InlineHtml(s) => Some(Event::Text(s)),
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                let ok = safe(&dest_url);
                links.push(ok);
                ok.then_some(Event::Start(Tag::Link {
                    link_type,
                    dest_url,
                    title,
                    id,
                }))
            }
            Event::End(TagEnd::Link) => links
                .pop()
                .unwrap_or(false)
                .then_some(Event::End(TagEnd::Link)),
            Event::Start(Tag::Image { .. }) | Event::End(TagEnd::Image) => None,
            other => Some(other),
        });
    let mut out = String::new();
    html::push_html(&mut out, events);
    out
}

fn yaml(s: &str) -> String {
    format!(
        "\"{}\"",
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', " ")
    )
}

/// The blogs, each with whether it has gone quiet.
pub fn source_rows(store: &Store) -> Vec<Value> {
    let now = Utc::now();
    let quiet = |at: &str| parse_time(at).is_some_and(|at| discover::is_quiet(at, now));
    store
        .sources()
        .iter()
        .map(|s| {
            let mut v = json!(s);
            v["host"] = json!(domain(&s.url));
            v["stale"] = json!(s.latest_at.as_deref().is_some_and(quiet));
            v
        })
        .collect()
}

/// What the plugin tells the app about itself: HARNESS.md, "What the server tells the app".
pub fn contract() -> Value {
    json!({ "methods": METHODS, "tick": true, "page": true, "tools": tools::list(false),
        "asks": tools::asking(), "left_out": tools::left_out(), "data": tools::data() })
}

impl App {
    fn new() -> Self {
        App {
            host: Host::new(),
            env: RwLock::new(Env::default()),
            held: Mutex::new(None),
            feed: Mutex::new(None),
            side: Mutex::new(None),
            making: Mutex::new(HashSet::new()),
            tools: Mutex::default(),
            purged: Mutex::new(None),
            waited: Mutex::new(None),
            lost: Mutex::new(false),
            state: Mutex::default(),
            items: Mutex::new(()),
            sources: Mutex::new(()),
            #[cfg(test)]
            brain: Mutex::new(None),
        }
    }

    fn env(&self) -> Env {
        self.env.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// What runs now, or null.
    pub fn doing(&self) -> Value {
        let (feed, side) = (lock(&self.feed).clone(), lock(&self.side).clone());
        if feed.is_none() && side.is_none() {
            return Value::Null;
        }
        json!({ "list": feed, "article": side })
    }

    pub fn making(&self) -> HashSet<String> {
        let mut ids = lock(&self.making).clone();
        ids.extend(lock(&self.side).as_ref().and_then(|j| j.item.clone()));
        ids
    }

    /// `None` when the article is being written already.
    pub fn start_making(&self, id: &str) -> Option<Making<'_>> {
        lock(&self.making)
            .insert(id.to_string())
            .then(|| Making(self, id.to_string()))
    }

    /// An article that is being made cannot be deleted or made a second time.
    pub fn free(&self, id: &str) -> Result<(), (i64, String)> {
        if self.making().contains(id) {
            return Err(user("error.busy"));
        }
        Ok(())
    }

    /// Where found sources and their posts may be.
    pub fn reach(&self) -> Reach {
        #[cfg(test)]
        return Reach::Local;
        #[cfg(not(test))]
        Reach::Public
    }

    #[cfg(test)]
    pub fn test(dir: &Path, data: &Path) -> Arc<Self> {
        let app = App::new();
        // Nobody answers `host.run` in a test.
        *lock(&app.tools) = Helpers {
            looked: Some(Instant::now()),
            looking: false,
            edge_tts: Some(true),
            ffmpeg: Some(true),
        };
        *app.env.write().unwrap() = Env {
            dir: dir.into(),
            data: data.into(),
            db: data.join("test.sqlite"),
            lang: "ko".into(),
            vaults: Map::from_iter([("default".into(), json!(data.join("vault")))]),
            ..Default::default()
        };
        Arc::new(app)
    }

    /// Answers the model's questions in a test, by the system prompt and the input.
    #[cfg(test)]
    pub fn set_brain(
        &self,
        f: impl Fn(&str, &Value) -> Result<Value, String> + Send + Sync + 'static,
    ) {
        *lock(&self.brain) = Some(Arc::new(f));
    }

    #[cfg(test)]
    pub fn set_config(&self, config: Value) {
        self.env.write().unwrap().config = config;
    }

    pub fn store(&self) -> Store {
        let env = self.env();
        Store::new(&env.data, &env.db)
    }

    /// Keeps the storage open, also when another one was put in its place.
    fn hold(&self) {
        let db = self.env().db;
        let mut held = lock(&self.held);
        if db.exists() && !held.as_ref().is_some_and(|h| h.holds(&db)) {
            *held = Held::open(&db)
                .inspect_err(|e| eprintln!("storage: {e}"))
                .ok();
        }
    }

    pub fn cfg(&self, key: &str) -> Value {
        self.env().config[key].clone()
    }

    pub fn cfg_num(&self, key: &str) -> i64 {
        let of = |part: &str| {
            setting(key)[part]
                .as_i64()
                .expect("a number has a default and limits")
        };
        self.cfg(key)
            .as_f64()
            .map_or_else(|| of("default"), |v| v as i64)
            .clamp(of("min"), of("max"))
    }

    pub fn daily_time(&self) -> NaiveTime {
        let time = |v: &Value| NaiveTime::parse_from_str(v.as_str()?, "%H:%M").ok();
        time(&self.cfg("daily_time"))
            .or_else(|| time(&setting("daily_time")["default"]))
            .expect("plugin.json has a time")
    }

    pub fn output_lang(&self) -> String {
        let env = self.env();
        let chosen = env.config["language"].as_str().unwrap_or("system");
        [chosen, env.lang.as_str()]
            .into_iter()
            .find(|l| LANGS.contains(l))
            .unwrap_or("en")
            .to_string()
    }

    pub fn message(&self, lang: &str, key: &str) -> String {
        let read = |l: &str| -> Option<Value> {
            serde_json::from_str(
                &fs::read_to_string(self.env().dir.join("locales").join(format!("{l}.json")))
                    .ok()?,
            )
            .ok()
        };
        let pointer = format!("/{}", key.replace('.', "/"));
        read(lang)
            .and_then(|m| {
                m.pointer(&pointer)
                    .and_then(Value::as_str)
                    .map(String::from)
            })
            .or_else(|| {
                read("en").and_then(|m| {
                    m.pointer(&pointer)
                        .and_then(Value::as_str)
                        .map(String::from)
                })
            })
            .unwrap_or_else(|| key.to_string())
    }

    fn snapshot(&self) {
        let env = self.env();
        let settings = json!({ "config": env.config, "lang": env.lang, "vaults": env.vaults });
        let _ = Store::new(&env.data, &env.db).save_settings(&settings);
    }

    pub fn update(&self, id: &str, f: impl FnOnce(&mut Item)) -> Result<Item, String> {
        let _guard = lock(&self.items);
        let store = self.store();
        let mut item = store.item(id).ok_or("error.not_found")?;
        f(&mut item);
        store.save_item(&item)?;
        Ok(item)
    }

    pub fn change_state(&self, f: impl FnOnce(&mut State)) -> Result<(), String> {
        let _guard = lock(&self.state);
        let store = self.store();
        let mut state = store.state();
        f(&mut state);
        store.save_state(&state)
    }

    fn handle(self: &Arc<Self>, method: &str, p: &Value) -> Rpc {
        let name = p["name"].as_str().unwrap_or_default();
        if method != "activate" {
            self.hold();
        }
        match method {
            "activate" => self.activate(&p["host"]),
            "call" => self.call(p["method"].as_str().unwrap_or_default(), &p["args"]),
            "tool" => tools::call(self, name, &p["args"], p.get("stamp")),
            "tool_card" => tools::card(self, name, &p["args"], p["lang"].as_str().unwrap_or("en")),
            "tick" => {
                self.tick();
                Ok(Value::Null)
            }
            "page" => Ok(self.page(p["path"].as_str().unwrap_or_default())),
            "config_changed" => {
                self.env.write().unwrap_or_else(|e| e.into_inner()).config = p["config"].clone();
                self.snapshot();
                Ok(Value::Null)
            }
            "lang_changed" => {
                self.env.write().unwrap_or_else(|e| e.into_inner()).lang =
                    p["lang"].as_str().unwrap_or("en").to_string();
                self.snapshot();
                Ok(Value::Null)
            }
            _ => Err((NOT_FOUND, format!("method not found: {method}"))),
        }
    }

    fn activate(&self, h: &Value) -> Rpc {
        {
            let mut env = self.env.write().unwrap_or_else(|e| e.into_inner());
            env.dir = h["dir"]
                .as_str()
                .map(PathBuf::from)
                .unwrap_or_else(crate::plugin_dir);
            env.data = PathBuf::from(
                h["data_dir"]
                    .as_str()
                    .ok_or((-32602, "host.data_dir is required".to_string()))?,
            );
            env.db = crate::store::db_path(&env.data, h["db_path"].as_str());
            env.lang = h["lang"]
                .as_str()
                .map(String::from)
                .or_else(|| std::env::var("TTING_TASK_MANAGER_LANG").ok())
                .unwrap_or_else(|| "en".into());
            env.config = h["config"].clone();
            env.vaults = h["vaults"].as_object().cloned().unwrap_or_default();
            env.page_base = h["page_base_url"]
                .as_str()
                .unwrap_or_default()
                .trim_end_matches('/')
                .to_string();
        }
        fs::create_dir_all(self.env().data).map_err(storage)?;
        match self.store().import_json_files() {
            Ok(0) => {}
            Ok(n) => eprintln!("moved {n} items from JSON files to SQLite"),
            Err(e) => return Err(storage(e)),
        }
        self.hold();
        self.snapshot();
        self.pick_up();
        Ok(contract())
    }

    /// What the app left behind when it closed: articles and shorts of the list that were not finished wait again,
    /// the others are not waited for, and shorts from before the list existed get their length.
    pub fn pick_up(&self) {
        let store = self.store();
        let making = self.making();
        for i in store.items(usize::MAX >> 1) {
            let no_short = i.status == "ready" && i.short && i.short_ms == 0;
            let unfinished =
                i.status == "working" || no_short || (i.status == "queued" && !i.listed);
            if !unfinished || making.contains(&i.id) {
                continue;
            }
            let _ = self.update(&i.id, |i| {
                // A page that ends the plugin is not opened at every start.
                i.tries += u32::from(i.status == "working");
                if i.listed && i.tries < TRIES {
                    i.status = "queued".into();
                } else {
                    i.status = if i.readable() { "ready" } else { "failed" }.into();
                    i.error = (!i.readable()).then(|| "error.interrupted".into());
                    i.short &= !i.scenes.is_empty();
                }
            });
        }
        for i in store
            .with_shorts(usize::MAX >> 1)
            .iter()
            .filter(|i| i.short_ms == 0)
        {
            let _ = self.update(&i.id, |i| {
                i.short_ms = i.total_ms();
                i.minutes = minutes(&i.article);
            });
        }
    }

    /// What a screen shows. A read that failed is told, or the screen would look as if nothing had been kept.
    fn shown(&self, read: impl FnOnce(&Store) -> Value) -> Rpc {
        let store = self.store();
        let v = read(&store);
        store.whole().map_err(storage)?;
        Ok(v)
    }

    pub fn call(self: &Arc<Self>, method: &str, args: &Value) -> Rpc {
        let id = args["id"].as_str().unwrap_or_default();
        match method {
            "overview" => self.shown(|s| self.overview(s)),
            "glance" => self.shown(|s| self.glance(s)),
            "find_sources" => self.find_sources(
                args["interests"].as_str().unwrap_or_default(),
                args["auto"].as_bool().unwrap_or(false),
            ),
            "stop_finding" => Ok(json!({ "stopped": self.stop_finding() })),
            "add_sources" => self.add_sources(&args["ids"]),
            "close_research" => {
                self.store().save_research(None).map_err(storage)?;
                Ok(Value::Null)
            }
            "add_source" => self.add_source(
                args["url"].as_str().unwrap_or_default(),
                args["only"].as_str(),
            ),
            "remove_source" => self.remove_source(id),
            "keep_source" => {
                let _guard = lock(&self.sources);
                let store = self.store();
                let mut sources = store.sources();
                let s = sources
                    .iter_mut()
                    .find(|s| s.id == id)
                    .ok_or(user("error.no_source"))?;
                s.keep = args["keep"].as_bool().unwrap_or(true);
                store.save_sources(&sources).map_err(storage)?;
                Ok(Value::Null)
            }
            "restore_source" => self.restore_source(id),
            "fetch_now" => Ok(
                json!({ "started": self.start_run(Run { find: None, daily: false, keep: Keep::Unopened }) }),
            ),
            "item" => self.item(id),
            "archive" => self.shown(|s| self.archive(s)),
            "shorts" => self.shown(|s| self.shorts(s)),
            "monitor" => {
                let days = args["days"].as_i64().unwrap_or(7).clamp(1, 90);
                self.shown(|s| usage::monitor(s, days))
            }
            "track" => self.track(&args["events"]),
            "save" => self.save(id),
            "export" => self.start_export(id),
            "make_short" => Ok(json!({ "started": self.make_short(id)? })),
            "regenerate" => Ok(json!({ "started": self.write_again(id)? })),
            "delete" => {
                self.free(id)?;
                self.delete(id).map_err(storage)?;
                Ok(Value::Null)
            }
            _ => Err((NOT_FOUND, format!("method not found: {method}"))),
        }
    }

    /// What is known about the programs. Asking them takes seconds, so nobody waits for it here.
    fn helpers(self: &Arc<Self>) -> Helpers {
        let mut known = lock(&self.tools);
        if !known.looking && known.looked.is_none_or(|at| at.elapsed() >= LOOK_AGAIN) {
            known.looking = true;
            let app = self.clone();
            thread::spawn(move || app.look_for_helpers());
        }
        known.clone()
    }

    fn look_for_helpers(&self) -> Helpers {
        let check = |cmd: &str, arg: &str| {
            self.host
                .run(cmd, &[arg.to_string()], 15_000)
                .is_ok_and(|r| r.code == 0)
        };
        let found = Helpers {
            edge_tts: Some(check("edge-tts", "--version")),
            ffmpeg: Some(check("ffmpeg", "-version")),
            looked: Some(Instant::now()),
            looking: false,
        };
        *lock(&self.tools) = found.clone();
        found
    }

    fn thumb(item: &Item) -> Option<String> {
        let scene = item.scenes.first()?;
        let ctx = Ctx {
            index: 0,
            count: item.scenes.len(),
            duration_ms: scene.duration_ms,
            lang: &item.lang,
            site: &item.site,
        };
        Some(render(scene, &ctx, Mode::At(scene.duration_ms)))
    }

    /// One article as the lists show it.
    fn card(&self, i: &Item, read: Option<&Read>, making: &HashSet<String>) -> Value {
        let none = Read::default();
        let r = read.unwrap_or(&none);
        let retention = self.cfg_num("retention_days");
        json!({
            "id": i.id, "title": i.display_title(), "site": i.site, "source": i.source_id, "url": i.url,
            "status": i.status, "error": i.error, "making": making.contains(&i.id),
            "published_at": i.published_at, "fetched_at": i.fetched_at, "listed": i.listed, "listed_on": i.listed_on,
            "summary": i.summary, "topic": i.topic, "genres": i.genres, "tags": i.tags, "bucket": i.bucket, "score": i.score, "image": i.image,
            "minutes": i.minutes, "short": i.short, "short_ms": i.short_ms, "saved": i.saved_at.is_some(),
            "opened": r.opened(), "opened_on": r.opened_on, "progress": r.progress.min(100), "short_progress": r.short.min(100), "finished": r.finished(),
            "expires_in_days": expires_in_days(i, retention, Utc::now()),
        })
    }

    fn overview(self: &Arc<Self>, store: &Store) -> Value {
        let reads = by_item(&store.views(&days_ago(usage::LIKE_DAYS)));
        let making = self.making();
        let mut listed = store.listed();
        listed.sort_by(Item::best_first);
        let items: Vec<Value> = listed
            .iter()
            .map(|i| {
                let mut v = self.card(i, reads.get(&i.id), &making);
                v["thumb"] = json!(Self::thumb(i));
                v
            })
            .collect();
        let goals: Map<String, Value> = BUCKETS
            .iter()
            .map(|b| (b.to_string(), json!(pick::goal(b))))
            .collect();
        let (earlier, saved) = store.counts();
        let state = store.state();
        json!({
            "sources": source_rows(store), "items": items, "job": lock(&self.feed).clone(), "side": lock(&self.side).clone(),
            "lang": self.output_lang(), "tools": self.helpers(), "interests": store.interests(), "research": store.research(),
            "topics": store.topics().list, "goals": goals, "earlier": earlier, "saved": saved, "today": today(),
            "trouble": if *lock(&self.lost) { Some("error.storage".to_string()) } else { state.trouble }, "daily_time": self.daily_time().format("%H:%M").to_string(),
            "max_shorts": self.cfg_num("max_shorts"), "stale_days": discover::STALE_DAYS, "busy_per_day": discover::BUSY_PER_DAY,
        })
    }

    /// What the widgets show: the best articles of the list nobody has opened yet, and how much was read in a week. The
    /// desktop asks for it all the time, so it costs little.
    fn glance(&self, store: &Store) -> Value {
        let views = store.views(&days_ago(usage::LIKE_DAYS));
        let reads = by_item(&views);
        let mut all = store.listed();
        all.sort_by(Item::best_first);
        let ready = all.iter().filter(|i| i.status == "ready");
        let unread: Vec<Value> = ready
            .filter(|i| !reads.get(&i.id).is_some_and(|r| r.opened()))
            .map(|i| json!({ "id": i.id, "title": i.display_title(), "site": i.site, "minutes": i.minutes }))
            .collect();
        json!({ "listed": all.len(), "unread": unread, "making": lock(&self.feed).is_some(), "per_day": usage::per_day(&views, 7) })
    }

    fn archive(&self, store: &Store) -> Value {
        let reads = by_item(&store.views(""));
        let making = self.making();
        let items: Vec<Value> = store
            .items(ARCHIVE_MAX + pick::LIST)
            .iter()
            .filter(|i| !i.listed)
            .take(ARCHIVE_MAX)
            .map(|i| self.card(i, reads.get(&i.id), &making))
            .collect();
        json!({ "items": items, "total": store.counts().0 })
    }

    fn shorts(&self, store: &Store) -> Value {
        let reads = by_item(&store.views(""));
        let making = self.making();
        let items: Vec<Value> = store
            .with_shorts(SHORTS_MAX)
            .iter()
            .map(|i| {
                let mut v = self.card(i, reads.get(&i.id), &making);
                v["thumb"] = json!(Self::thumb(i));
                v
            })
            .collect();
        json!({ "items": items })
    }

    /// What the person did on the screen: seen, opened, how long and how far. Nothing of it leaves this computer.
    fn track(&self, events: &Value) -> Rpc {
        let store = self.store();
        let day = today();
        let percent = |v: &Value| v.as_f64().unwrap_or(0.0).clamp(0.0, 100.0) as i64;
        for e in events
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .take(200)
        {
            let Some(i) = e["id"].as_str().and_then(|id| store.item_head(id)) else {
                continue;
            };
            let view = View {
                shown: e["shown"].as_bool().unwrap_or(false),
                opens: i64::from(e["open"].as_bool().unwrap_or(false)),
                seconds: e["seconds"]
                    .as_f64()
                    .map_or(0, |s| s as i64)
                    .clamp(0, STAY_MAX_S),
                progress: percent(&e["progress"]),
                short: percent(&e["short"]),
                origin: e["origin"].as_bool().unwrap_or(false),
                ..Self::view_of(&i, &day)
            };
            store.add_view(&view).map_err(storage)?;
        }
        Ok(Value::Null)
    }

    fn view_of(i: &Item, day: &str) -> View {
        View {
            item: i.id.clone(),
            day: day.into(),
            source: i.source_id.clone(),
            topic: i.topic.clone(),
            bucket: i.bucket.clone(),
            ..Default::default()
        }
    }

    /// Looks for blogs that match what the person wrote. `auto`: follows the good ones and makes the list.
    fn find_sources(self: &Arc<Self>, interests: &str, auto: bool) -> Rpc {
        let interests = clip(interests.trim(), discover::INTERESTS_MAX);
        if interests.is_empty() {
            return Err(user("error.no_interests"));
        }
        // Turned away before anything is written: what the person wrote earlier stays.
        if lock(&self.feed).is_some() {
            return Err(user("error.busy"));
        }
        *lock(&self.lost) = false;
        self.store().save_interests(&interests).map_err(storage)?;
        let started = if auto {
            self.start_run(Run {
                find: Some(interests),
                daily: false,
                keep: Keep::Today,
            })
        } else {
            self.start_feed(Job::step("ask"), move |app| {
                if let Some(found) = app.search_anew(&interests)
                    && let Err(e) = app.store().save_research(Some(&found))
                {
                    storage(e);
                    *lock(&app.lost) = true;
                }
            })
        };
        if !started {
            return Err(user("error.busy"));
        }
        Ok(json!({ "started": true }))
    }

    /// Stops looking for blogs. False when it is too late, or nothing is being looked for.
    fn stop_finding(&self) -> bool {
        let mut feed = lock(&self.feed);
        let Some(stopped) = feed.as_mut().and_then(|j| j.stopped.as_mut()) else {
            return false;
        };
        *stopped = true;
        true
    }

    /// From here on the search can be stopped.
    pub fn begin_finding(&self) {
        if let Some(j) = lock(&self.feed).as_mut() {
            j.stopped.get_or_insert(false);
        }
    }

    pub fn still_finding(&self) -> bool {
        lock(&self.feed).as_ref().and_then(|j| j.stopped) != Some(true)
    }

    /// From here on the search cannot be stopped. False when it was.
    pub fn end_finding(&self) -> bool {
        lock(&self.feed).as_mut().and_then(|j| j.stopped.take()) != Some(true)
    }

    /// Asks the model. The answer has the shape of `schema`.
    pub fn model_json(
        &self,
        system: String,
        input: Value,
        schema: Value,
        timeout_s: u64,
    ) -> Result<Value, String> {
        self.model_json_while(system, input, schema, timeout_s, &|| true)
    }

    /// Asks the model for something the person may change their mind about.
    pub fn model_json_while(
        &self,
        system: String,
        input: Value,
        schema: Value,
        timeout_s: u64,
        wanted: &dyn Fn() -> bool,
    ) -> Result<Value, String> {
        #[cfg(test)]
        if let Some(brain) = lock(&self.brain).clone() {
            return brain(&system, &input);
        }
        let mut params = json!({ "system": system, "input": input.to_string(), "schema": schema, "timeout_s": timeout_s });
        match self.cfg("model").as_str().unwrap_or("auto") {
            "" | "auto" => params["role"] = json!("batch"),
            model => params["model"] = json!(model),
        }
        let reply = self.host.ask_while(
            "host.model_json",
            params,
            Duration::from_secs(timeout_s + 30),
            wanted,
        )?;
        Ok(reply["value"].clone())
    }

    /// Adds the feeds the person ticked, closes the search and makes the list. Only feeds from the last search can
    /// be added: the plugin read each of them itself.
    fn add_sources(self: &Arc<Self>, ids: &Value) -> Rpc {
        let ids: HashSet<&str> = ids
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let store = self.store();
        let Some(mut research) = store.research() else {
            return Err(user("error.none_picked"));
        };
        let added = {
            let _guard = lock(&self.sources);
            let mut sources = store.sources();
            let added = discover::take_picked(&mut research, &ids, &mut sources);
            if added == 0 {
                return Err(user("error.none_picked"));
            }
            store.save_picked(&sources).map_err(storage)?;
            added
        };
        Ok(json!({ "added": added, "started": self.start_added() }))
    }

    /// Reads the sources that were just added and makes the list again, now or after what is being made.
    pub fn start_added(self: &Arc<Self>) -> bool {
        let started = self.start_run(Run {
            find: None,
            daily: false,
            keep: Keep::Today,
        });
        if !started {
            let _ = self.change_state(|s| {
                s.again.get_or_insert(Keep::Today);
            });
        }
        started
    }

    /// Follows the blog or puts the post on the list that is at `url`. With `only` a blog or an article, not the other.
    fn add_source(self: &Arc<Self>, url: &str, only: Option<&str>) -> Rpc {
        let url = url.trim();
        if fetch::web_address(url).is_none() {
            return Err(user("error.invalid_url"));
        }
        let blog = |title: &str, started: bool| json!({ "kind": "blog", "title": title, "started": started });
        let store = self.store();
        let source = fetch::detect(url).map_err(|e| {
            eprintln!("detect {url}: {e}");
            user("error.fetch")
        })?;
        if only.is_some_and(|kind| kind != source.kind) {
            return Err(user(OTHER_KIND));
        }
        if source.kind != "blog" {
            let item = self.add_article(&source)?;
            return Ok(json!({ "kind": "article", "title": item.display_title(), "id": item.id }));
        }
        {
            let _guard = lock(&self.sources);
            let mut sources = store.sources();
            let same = sources.iter_mut().find(|s| s.same(&source));
            let followed = same.map(|s| {
                s.keep = true;
                s.title.clone()
            });
            if followed.is_none() {
                sources.push(source.clone());
            }
            // The person wants it now, whatever was done with it before.
            let back: Vec<String> = store
                .dropped()
                .into_iter()
                .filter(|d| d.source.same(&source))
                .map(|d| d.source.id)
                .collect();
            store.take_back(&sources, &back).map_err(storage)?;
            if let Some(title) = followed {
                return Ok(blog(&title, false));
            }
        }
        Ok(blog(&source.title, self.start_added()))
    }

    fn remove_source(&self, id: &str) -> Rpc {
        let store = self.store();
        let _guard = lock(&self.sources);
        if let Some(source) = store.sources().into_iter().find(|s| s.id == id) {
            store
                .take_off(&Dropped {
                    at: now(),
                    by: "person".into(),
                    source,
                    ..Default::default()
                })
                .map_err(storage)?;
        }
        Ok(Value::Null)
    }

    /// Follows a source again. One the plugin took off is kept from now on; one the person removed is as it was.
    fn restore_source(&self, id: &str) -> Rpc {
        let store = self.store();
        let _guard = lock(&self.sources);
        let back = store
            .dropped()
            .into_iter()
            .find(|d| d.source.id == id)
            .ok_or(user("error.no_source"))?;
        let mut sources = store.sources();
        let title = back.source.title.clone();
        let keep = back.source.keep || back.by == "usage";
        match sources.iter_mut().find(|s| s.same(&back.source)) {
            Some(s) => s.keep |= keep,
            None => sources.push(crate::store::Source {
                keep,
                ..back.source
            }),
        }
        store
            .take_back(&sources, &[id.to_string()])
            .map_err(storage)?;
        Ok(json!({ "title": title }))
    }

    /// Runs work in the background. False when something runs in that place already.
    fn start_in(
        self: &Arc<Self>,
        slot: fn(&App) -> &Mutex<Option<Job>>,
        job: Job,
        work: impl FnOnce(&Arc<App>) + Send + 'static,
    ) -> bool {
        {
            let mut slot = lock(slot(self));
            if slot.is_some() {
                return false;
            }
            *slot = Some(job);
        }
        let app = self.clone();
        thread::spawn(move || {
            if catch_unwind(AssertUnwindSafe(|| work(&app))).is_err() {
                eprintln!("job panicked");
            }
            *lock(slot(&app)) = None;
        });
        true
    }

    pub fn start_feed(
        self: &Arc<Self>,
        job: Job,
        work: impl FnOnce(&Arc<App>) + Send + 'static,
    ) -> bool {
        self.start_in(|a| &a.feed, job, work)
    }

    pub fn start_side(
        self: &Arc<Self>,
        job: Job,
        work: impl FnOnce(&Arc<App>) + Send + 'static,
    ) -> bool {
        self.start_in(|a| &a.side, job, work)
    }

    pub fn set_step(&self, step: &str, done: usize, total: usize) {
        if let Some(j) = lock(&self.feed).as_mut() {
            // Threads report out of order; the count only goes up.
            let same = j.step.as_deref() == Some(step) && j.total == total;
            j.done = if same { j.done.max(done) } else { done };
            j.total = total;
            j.step = Some(step.into());
        }
    }

    fn delete(self: &Arc<Self>, id: &str) -> Result<(), String> {
        let store = self.store();
        let listed = {
            let _guard = lock(&self.items);
            let Some(item) = store.item_head(id) else {
                return Ok(());
            };
            // Noted first: a place that turns out not to be empty does no harm, one nobody knows of stays empty.
            let short_day = item.short_day.filter(|_| item.short_ms > 0);
            self.change_state(|s| {
                s.hole |= item.listed;
                match short_day.map(|day| (day.cmp(&s.deleted_on), day)) {
                    Some((Ordering::Greater, day)) => (s.deleted_on, s.deleted_shorts) = (day, 1),
                    Some((Ordering::Equal, _)) => s.deleted_shorts += 1,
                    _ => {}
                }
            })?;
            store.delete_for_good(id)?;
            item.listed
        };
        if listed {
            self.fill();
        }
        Ok(())
    }

    /// Puts other articles in the empty places of the list, now or after what is being made.
    pub fn fill(self: &Arc<Self>) -> bool {
        self.start_feed(Job::step("make"), |app| {
            loop {
                let day = today();
                let made = app.relist(Keep::All, &day);
                app.make_all(&day);
                if !made || !app.store().state().hole {
                    break;
                }
            }
        })
    }

    fn item(&self, id: &str) -> Rpc {
        let store = self.store();
        let item = store.item(id).ok_or(user("error.not_found"))?;
        let env = self.env();
        let dir = store.item_dir(id);
        let scenes: Vec<Value> = item
            .scenes
            .iter()
            .enumerate()
            .map(|(n, s)| {
                let ctx = Ctx { index: n, count: item.scenes.len(), duration_ms: s.duration_ms, lang: &item.lang, site: &item.site };
                let audio = (item.voiced && tts::audio_path(&dir, n).exists()).then(|| format!("{}/audio/{}/{n}.mp3", env.page_base, item.id));
                json!({ "svg": render(s, &ctx, Mode::Animated), "duration_ms": s.duration_ms, "audio": audio, "narration": s.narration, "heading": s.diagram.heading })
            })
            .collect();
        let retention = self.cfg_num("retention_days");
        Ok(json!({
            "id": item.id, "title": item.display_title(), "original_title": item.original_title, "url": item.url, "site": item.site,
            "status": item.status, "error": item.error, "making": self.making().contains(id), "lang": item.lang, "summary": item.summary, "article_html": markdown(item.body()),
            "published_at": item.published_at, "fetched_at": item.fetched_at, "saved": item.saved_at.is_some(), "saved_path": item.saved_path,
            "source": item.source_id, "listed": item.listed, "bucket": item.bucket, "topic": item.topic, "genres": item.genres, "tags": item.tags, "image": item.image,
            "cut": item.cut, "minutes": item.minutes, "short": item.short,
            "expires_in_days": expires_in_days(&item, retention, Utc::now()), "voiced": item.voiced, "duration_ms": item.total_ms(),
            "video": item.video_path.as_ref().map(|_| format!("{}/video/{}.mp4", env.page_base, item.id)), "video_path": item.video_path,
            "scenes": scenes, "poster": Self::thumb(&item),
        }))
    }

    /// Puts the note in the vault. A note the user changed there is left as it is (`kept`).
    fn save(&self, id: &str) -> Rpc {
        let item = self.store().item(id).ok_or(user("error.not_found"))?;
        if !item.readable() {
            return Err(user("error.not_ready"));
        }
        let vault_name = self
            .cfg("save_vault")
            .as_str()
            .filter(|v| !v.is_empty())
            .unwrap_or("default")
            .to_string();
        let vault = self
            .env()
            .vaults
            .get(&vault_name)
            .and_then(Value::as_str)
            .map(PathBuf::from)
            .ok_or(user("error.no_vault"))?;
        let dir = vault.join("daily_article");
        let date: String = item
            .published_at
            .as_deref()
            .unwrap_or(&item.fetched_at)
            .chars()
            .take(10)
            .collect();
        let path = match item.saved_path.as_deref().map(Path::new) {
            Some(p) if p.starts_with(&dir) => p.to_path_buf(),
            _ => {
                let name = Some(slug(&item.title))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| item.id.clone());
                let path = dir.join(format!("{date}-{name}.md"));
                if path.exists() {
                    dir.join(format!("{date}-{name}-{}.md", item.id))
                } else {
                    path
                }
            }
        };
        let kept = match fs::read(&path) {
            Ok(there) => item.saved_text != Some(fingerprint(&there)),
            Err(e) => e.kind() != std::io::ErrorKind::NotFound,
        };
        let saved_at = item.saved_at.clone().filter(|_| kept).unwrap_or_else(now);
        let mut md = format!(
            "---\ntitle: {}\nsource: {}\nsite: {}\npublished: {date}\nlang: {}\nsaved: {saved_at}\nplugin: daily_article\n---\n\n# {}\n\n",
            yaml(&item.title),
            item.url,
            item.site,
            item.lang,
            item.title
        );
        for line in &item.summary {
            md.push_str(&format!("- {line}\n"));
        }
        md.push_str(&format!("\n{}\n", item.body().trim_end()));
        if !item.scenes.is_empty() {
            md.push_str(&format!(
                "\n## {}\n\n",
                self.message(&item.lang, "vault.script")
            ));
        }
        for (n, s) in item.scenes.iter().enumerate() {
            md.push_str(&format!(
                "{}. **{}** — {}\n",
                n + 1,
                s.diagram.heading,
                s.narration
            ));
        }
        if !kept {
            write_atomic(&path, md.as_bytes()).map_err(storage)?;
        }
        let path_str = path.to_string_lossy().to_string();
        self.update(id, |i| {
            i.saved_at = Some(saved_at.clone());
            i.saved_path = Some(path_str.clone());
            if !kept {
                i.saved_text = Some(fingerprint(md.as_bytes()));
            }
        })
        .map_err(storage)?;
        let _ = self.store().add_view(&View {
            saved: true,
            ..Self::view_of(&item, &today())
        });
        Ok(json!({ "saved_at": saved_at, "path": path_str, "kept": kept }))
    }

    fn start_export(self: &Arc<Self>, id: &str) -> Rpc {
        let item = self.store().item(id).ok_or(user("error.not_found"))?;
        if item.scenes.is_empty() {
            return Err(user("error.not_ready"));
        }
        self.free(id)?;
        // The note is written before the video: when the video has to wait, so does the note.
        if lock(&self.side).is_some() {
            return Ok(json!({ "started": false }));
        }
        // It may have been put there since the last look.
        let there = |h: Helpers| h.ffmpeg == Some(true);
        if !there(self.helpers()) && !there(self.look_for_helpers()) {
            return Err(user("error.no_ffmpeg"));
        }
        self.save(id)?;
        let target = id.to_string();
        let mut job = Job::item("export", id);
        job.total = export::frame_count(&item);
        Ok(json!({ "started": self.start_side(job, move |app| {
            match app.export(&target) {
                Ok(title) => app.host.notify("notice.exported", json!({ "title": title }), "info"),
                Err(e) => {
                    eprintln!("export {target}: {e}");
                    app.host.notify("notice.export_failed", json!({}), "error");
                }
            }
        }) }))
    }

    fn export(&self, id: &str) -> Result<String, String> {
        let store = self.store();
        let item = store.item(id).ok_or("error.not_found")?;
        let md = PathBuf::from(item.saved_path.as_deref().ok_or("error.not_ready")?);
        let dir = store.item_dir(id);
        let frames = dir.join("frames");
        let _ = fs::remove_dir_all(&frames);
        let result = export::render_frames(&item, &frames, &|done, total| {
            if let Some(j) = lock(&self.side).as_mut() {
                (j.done, j.total) = (done, total);
            }
        })
        .and_then(|_| export::encode(&self.host, &item, &dir, &frames, &md.with_extension("mp4")));
        let _ = fs::remove_dir_all(&frames);
        let _ = fs::remove_file(dir.join("audio.txt"));
        result?;
        let video = md.with_extension("mp4").to_string_lossy().to_string();
        self.update(id, |i| i.video_path = Some(video))?;
        Ok(item.title)
    }

    fn page(&self, path: &str) -> Value {
        let store = self.store();
        let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        let file = match parts.as_slice() {
            ["audio", id, name] if valid_id(id) => name
                .strip_suffix(".mp3")
                .and_then(|n| n.parse::<usize>().ok())
                .map(|n| (tts::audio_path(&store.item_dir(id), n), "audio/mpeg")),
            ["video", name] => name
                .strip_suffix(".mp4")
                .filter(|id| valid_id(id))
                .and_then(|id| store.item(id))
                .and_then(|i| i.video_path)
                .map(|p| (PathBuf::from(p), "video/mp4")),
            _ => None,
        };
        match file {
            Some((p, ty)) if p.is_file() => json!({ "status": 200, "content_type": ty, "file": p }),
            _ => Value::Null,
        }
    }

    fn tick(self: &Arc<Self>) {
        let store = self.store();
        let due = lock(&self.purged).is_none_or(|t| t.elapsed() > Duration::from_secs(3600));
        if due {
            *lock(&self.purged) = Some(Instant::now());
            let _guard = lock(&self.items);
            store.purge(self.cfg_num("retention_days"), Utc::now());
            store.trim(Utc::now());
        }
        self.feed_tick();
    }
}

fn response(id: Value, result: Rpc) -> Value {
    match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
        }
    }
}

pub fn serve() {
    listen(&Arc::new(App::new()), io::stdin().lock());
}

fn listen(app: &Arc<App>, input: impl BufRead) {
    let running = Arc::new(());
    let mut asked = None;
    for line in input.lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(method) = msg["method"].as_str().map(str::to_string) else {
            app.host.deliver(msg);
            continue;
        };
        if method == "dispose" {
            asked = msg.get("id").cloned();
            break;
        }
        let (app, running) = (app.clone(), running.clone());
        thread::spawn(move || {
            let _running = running;
            let result = app.handle(&method, &msg["params"]);
            if let Some(id) = msg.get("id") {
                app.host.send(&response(id.clone(), result));
            }
        });
    }
    // What the screen sent last, such as how far an article was read, is still written.
    let until = Instant::now() + LAST_REQUESTS;
    while Arc::strong_count(&running) > 1 && Instant::now() < until {
        thread::sleep(Duration::from_millis(5));
    }
    *lock(&app.held) = None;
    if let Some(id) = asked {
        app.host.send(&response(id, Ok(Value::Null)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_drops_raw_html_images_and_unsafe_links() {
        let html = markdown(
            "# T\n\n<script>alert(1)</script>\n\n[ok](https://a.dev) [bad](javascript:alert(1)) ![img](https://x/y.png)",
        );
        assert!(html.contains("<h1>T</h1>"));
        assert!(!html.contains("<script>"));
        assert!(html.contains(r#"<a href="https://a.dev">ok</a>"#));
        assert!(!html.contains("javascript:") && !html.contains("<img"));
        assert_eq!(yaml("a \"b\"\n"), r#""a \"b\" ""#);
    }

    #[test]
    fn what_was_asked_before_the_end_is_done() {
        let data = std::env::temp_dir().join(format!("da-app-end-{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        let app = App::test(Path::new(env!("CARGO_MANIFEST_DIR")), &data);
        let store = app.store();
        let ids: Vec<String> = (0..20)
            .map(|n| crate::store::url_id(&format!("https://a.dev/{n}")))
            .collect();
        let mut asked = String::new();
        for id in &ids {
            let item = Item {
                id: id.clone(),
                status: "ready".into(),
                ..Default::default()
            };
            store.save_item(&item).unwrap();
            let args = json!({ "events": [{ "id": id, "open": true, "seconds": 5 }] });
            let call = json!({ "method": "call", "params": { "method": "track", "args": args } });
            asked += &format!("{call}\n");
        }
        asked += &format!("{}\n", json!({ "method": "dispose" }));
        listen(&app, asked.as_bytes());
        assert_eq!(store.views("").len(), ids.len());
    }

    #[test]
    fn the_storage_stays_open_until_the_end() {
        let data = std::env::temp_dir().join(format!("da-app-held-{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        let app = App::test(Path::new(env!("CARGO_MANIFEST_DIR")), &data);
        // The app keeps the storage of a plugin with a write-ahead log.
        let begin = || {
            app.store().sources();
            let c = rusqlite::Connection::open(app.env().db).unwrap();
            c.pragma_update(None, "journal_mode", "WAL").unwrap();
        };
        let logs = || {
            let log = |end: &&str| data.join(format!("test.sqlite{end}")).exists();
            ["-wal", "-shm"].iter().filter(|end| log(end)).count()
        };
        let ask = || {
            app.handle("call", &json!({ "method": "glance" })).unwrap();
        };
        begin();
        assert_eq!(logs(), 0);
        ask();
        assert_eq!(logs(), 2, "open between two requests");
        // Another storage in the place of this one is held from then on.
        fs::remove_dir_all(&data).unwrap();
        begin();
        ask();
        assert_eq!(logs(), 2);
        listen(&app, &b"{\"method\":\"dispose\"}\n"[..]);
        assert_eq!(logs(), 0, "nothing is left beside it");
    }
}
