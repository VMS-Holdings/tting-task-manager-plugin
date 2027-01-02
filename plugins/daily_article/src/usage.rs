//! What the person reads: how much they like a source or a topic, which sources to take off, and the numbers of the
//! monitor screen. Everything is counted from `views`, which stay on this computer.
use crate::pick::{BUCKETS, goal};
use crate::store::{Dropped, Source, Store, View, now, parse_time};
use crate::text::domain;
use chrono::{DateTime, Duration, Local, Utc};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// How far back liking and taking sources off look, and how far back a source or topic counts as known.
pub const LIKE_DAYS: i64 = 30;
pub const KNOWN_DAYS: i64 = 90;
/// Until this many articles were opened, nothing is said about what the person likes.
pub const WARM: usize = 10;
/// Before anything is known, a source is taken to be opened this often, with the weight of so many articles.
const PRIOR: f64 = 0.4;
const PRIOR_N: f64 = 5.0;

/// A found source is taken off when it was followed this long, was on the list this often and was still opened less
/// than this share of the usual.
pub const DROP_AFTER_DAYS: i64 = 14;
pub const DROP_SHOWN: usize = 15;
const DROP_SHARE: f64 = 0.25;
pub const DROP_AT_MOST: usize = 3;
pub const SOURCES_LEFT: usize = 8;

pub fn today() -> String {
    day_of(Utc::now())
}

/// The local day of a time.
fn day_of(at: DateTime<Utc>) -> String {
    at.with_timezone(&Local).format("%Y-%m-%d").to_string()
}

pub fn local_day(at: &str) -> Option<String> {
    parse_time(at).map(day_of)
}

pub fn days_ago(days: i64) -> String {
    (Local::now() - Duration::days(days))
        .format("%Y-%m-%d")
        .to_string()
}

/// One article over the days it was looked at.
#[derive(Clone, Debug, Default)]
pub struct Read {
    pub source: String,
    pub topic: String,
    pub bucket: String,
    pub shown: bool,
    pub opens: i64,
    pub seconds: i64,
    pub progress: i64,
    pub short: i64,
    pub saved: bool,
    pub origin: bool,
    /// The last day it was opened.
    pub opened_on: Option<String>,
}

impl Read {
    pub fn opened(&self) -> bool {
        self.opens > 0
    }

    /// Read to the end, or the short played to the end.
    pub fn finished(&self) -> bool {
        self.progress >= FINISHED || self.short >= FINISHED
    }

    /// 0 when it was only seen, up to 1 when it was read to the end and used.
    fn worth(&self) -> f64 {
        if !self.opened() {
            return 0.0;
        }
        let used = self.saved || self.origin || self.short >= 50;
        0.5 + 0.3 * self.progress.min(100) as f64 / 100.0 + if used { 0.2 } else { 0.0 }
    }
}

/// From this percent on an article counts as read to the end: the last lines are often links and a sign-off.
pub const FINISHED: i64 = 90;

pub fn by_item<'a>(views: impl IntoIterator<Item = &'a View>) -> HashMap<String, Read> {
    let mut out: HashMap<String, Read> = HashMap::new();
    for v in views {
        let r = out.entry(v.item.clone()).or_default();
        if r.source.is_empty() {
            (r.source, r.topic, r.bucket) = (v.source.clone(), v.topic.clone(), v.bucket.clone());
        }
        r.shown |= v.shown;
        r.opens += v.opens;
        r.seconds += v.seconds;
        r.progress = r.progress.max(v.progress);
        r.short = r.short.max(v.short);
        r.saved |= v.saved;
        r.origin |= v.origin;
        if v.opens > 0 && r.opened_on.as_deref().is_none_or(|d| d < v.day.as_str()) {
            r.opened_on = Some(v.day.clone());
        }
    }
    out
}

/// What the person likes, from what they opened.
#[derive(Default)]
pub struct Taste {
    pub opened: usize,
    sources: HashMap<String, (f64, f64)>,
    topics: HashMap<String, (f64, f64)>,
    known_sources: HashSet<String>,
    known_topics: HashSet<String>,
}

impl Taste {
    /// `views` from the last [`KNOWN_DAYS`]; `like_from` is the day liking starts to count.
    pub fn of(views: &[View], like_from: &str) -> Self {
        let mut t = Taste::default();
        for r in by_item(views).values().filter(|r| r.opened()) {
            t.opened += 1;
            t.known_sources.insert(r.source.clone());
            t.known_topics.insert(r.topic.clone());
        }
        for r in by_item(views.iter().filter(|v| v.day.as_str() >= like_from)).values() {
            if !r.shown && !r.opened() {
                continue;
            }
            for (map, key) in [(&mut t.sources, &r.source), (&mut t.topics, &r.topic)] {
                let e = map.entry(key.clone()).or_default();
                e.0 += 1.0;
                e.1 += r.worth();
            }
        }
        t
    }

    pub fn warm(&self) -> bool {
        self.opened >= WARM
    }

    pub fn knows_source(&self, id: &str) -> bool {
        self.known_sources.contains(id)
    }

    pub fn knows_topic(&self, id: &str) -> bool {
        self.known_topics.contains(id)
    }

    fn liking(map: &HashMap<String, (f64, f64)>, key: &str) -> f64 {
        let (n, worth) = map.get(key).copied().unwrap_or_default();
        (PRIOR * PRIOR_N + worth) / (PRIOR_N + n)
    }

    pub fn source(&self, id: &str) -> f64 {
        Self::liking(&self.sources, id)
    }

    pub fn topic(&self, id: &str) -> f64 {
        Self::liking(&self.topics, id)
    }

    /// Topics from the most to the least liked, those opened at least once.
    pub fn best_topics(&self) -> Vec<String> {
        let mut ids: Vec<&String> = self.known_topics.iter().filter(|t| !t.is_empty()).collect();
        ids.sort_by(|a, b| self.topic(b).total_cmp(&self.topic(a)).then(a.cmp(b)));
        ids.into_iter().cloned().collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Count {
    shown: usize,
    opened: usize,
    finished: usize,
    seconds: i64,
    last: Option<String>,
}

impl Count {
    fn add(&mut self, r: &Read) {
        self.shown += usize::from(r.shown || r.opened());
        self.opened += usize::from(r.opened());
        self.finished += usize::from(r.finished());
        self.seconds += r.seconds;
        if r.opened_on > self.last {
            self.last = r.opened_on.clone();
        }
    }
}

fn count_by(
    reads: &HashMap<String, Read>,
    key: impl Fn(&Read) -> String,
) -> HashMap<String, Count> {
    let mut out: HashMap<String, Count> = HashMap::new();
    for r in reads.values() {
        out.entry(key(r)).or_default().add(r);
    }
    out
}

fn age_days(s: &Source, at: DateTime<Utc>) -> i64 {
    parse_time(&s.added_at).map_or(0, |t| (at - t).num_days())
}

/// The plugin may take this source off by itself.
fn may_go(s: &Source) -> bool {
    s.origin == "found" && !s.keep
}

/// Sources that are hardly read, the least read first, with how many of their articles were shown and opened. `views`
/// are those of the last [`LIKE_DAYS`]. Nobody loses a source before they opened [`WARM`] articles.
pub fn hardly_read(
    sources: &[Source],
    views: &[View],
    at: DateTime<Utc>,
) -> Vec<(String, usize, usize)> {
    let reads = by_item(views);
    let all = reads.values().fold(Count::default(), |mut c, r| {
        c.add(r);
        c
    });
    if all.opened < WARM {
        return vec![];
    }
    let usual = all.opened as f64 / all.shown as f64;
    let each = count_by(&reads, |r| r.source.clone());
    let mut out: Vec<(String, usize, usize)> = sources
        .iter()
        .filter(|s| may_go(s) && age_days(s, at) >= DROP_AFTER_DAYS)
        .filter_map(|s| each.get(&s.id).map(|c| (s, c)))
        .filter(|(_, c)| {
            c.shown >= DROP_SHOWN && (c.opened as f64 / c.shown as f64) < usual * DROP_SHARE
        })
        .map(|(s, c)| (s.id.clone(), c.shown, c.opened))
        .collect();
    out.sort_by(|a, b| {
        let rate = |x: &(String, usize, usize)| x.2 as f64 / x.1 as f64;
        rate(a)
            .total_cmp(&rate(b))
            .then(b.1.cmp(&a.1))
            .then(a.0.cmp(&b.0))
    });
    out
}

/// Takes sources off that are hardly read, a few a day, and returns their titles.
pub fn take_off(store: &Store, at: DateTime<Utc>) -> Vec<String> {
    let sources = store.sources();
    let blogs = sources.iter().filter(|s| s.kind == "blog").count();
    let day = day_of(at);
    let today = store
        .dropped()
        .iter()
        .filter(|d| d.by == "usage" && local_day(&d.at).as_deref() == Some(day.as_str()))
        .count();
    let most = DROP_AT_MOST
        .saturating_sub(today)
        .min(blogs.saturating_sub(SOURCES_LEFT));
    let going = hardly_read(&sources, &store.views(&days_ago(LIKE_DAYS - 1)), at);
    let mut titles = Vec::new();
    for (id, shown, opened) in going.into_iter().take(most) {
        let Some(source) = sources.iter().find(|s| s.id == id).cloned() else {
            continue;
        };
        let title = source.title.clone();
        match store.take_off(&Dropped {
            at: now(),
            by: "usage".into(),
            shown,
            opened,
            replaced: false,
            source,
        }) {
            Ok(()) => titles.push(title),
            Err(e) => eprintln!("take off {id}: {e}"),
        }
    }
    titles
}

fn totals(reads: &HashMap<String, Read>) -> Value {
    let mut c = Count::default();
    reads.values().for_each(|r| c.add(r));
    json!({
        "shown": c.shown, "opened": c.opened, "finished": c.finished, "seconds": c.seconds,
        "shorts": reads.values().filter(|r| r.short > 0).count(),
        "saved": reads.values().filter(|r| r.saved).count(),
    })
}

/// Articles opened on each of the last `days` days, by part of the list.
pub fn per_day(views: &[View], days: i64) -> Vec<Value> {
    (0..days)
        .rev()
        .map(|n| {
            let day = days_ago(n);
            let opened = |b: &str| {
                views
                    .iter()
                    .filter(|v| v.day == day && v.opens > 0 && v.bucket == b)
                    .count()
            };
            json!({ "day": day, "fresh": opened("fresh"), "usual": opened("usual"), "deep": opened("deep") })
        })
        .collect()
}

/// The numbers of the monitor screen for the last `days` days, today included.
pub fn monitor(store: &Store, days: i64) -> Value {
    let at = Utc::now();
    let from = days_ago(days - 1);
    let earlier = days_ago(days * 2 - 1);
    let (now_views, before): (Vec<View>, Vec<View>) = store
        .views(&earlier)
        .into_iter()
        .partition(|v| v.day >= from);
    let reads = by_item(&now_views);
    let topics = store.topics();
    let sources = store.sources();
    let listed = store.listed();

    let each_bucket = count_by(&reads, |r| r.bucket.clone());
    let mix: Vec<Value> = BUCKETS
        .iter()
        .map(|b| {
            let c = each_bucket.get(*b).cloned().unwrap_or_default();
            let now = listed.iter().filter(|i| i.bucket == *b).count();
            json!({ "bucket": b, "goal": goal(b), "now": now, "shown": c.shown, "opened": c.opened, "seconds": c.seconds })
        })
        .collect();

    let going: HashSet<String> = hardly_read(&sources, &store.views(&days_ago(LIKE_DAYS - 1)), at)
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    let each_source = count_by(&reads, |r| r.source.clone());
    let source_rows: Vec<Value> = sources
        .iter()
        .filter(|s| s.kind == "blog")
        .map(|s| {
            let c = each_source.get(&s.id).cloned().unwrap_or_default();
            let state = if !may_go(s) {
                "kept"
            } else if going.contains(&s.id) {
                "going"
            } else if age_days(s, at) < DROP_AFTER_DAYS {
                "new"
            } else {
                "fine"
            };
            json!({ "id": s.id, "title": s.title, "host": domain(&s.url), "url": s.url, "found": s.origin == "found", "keep": s.keep,
                "shown": c.shown, "opened": c.opened, "seconds": c.seconds, "last_on": c.last, "state": state })
        })
        .collect();

    let each_topic = count_by(&reads, |r| r.topic.clone());
    let topic_row = |id: &str, name: &str| {
        let c = each_topic.get(id).cloned().unwrap_or_default();
        json!({ "id": id, "name": name, "shown": c.shown, "opened": c.opened, "seconds": c.seconds })
    };
    let topic_rows: Vec<Value> = topics
        .list
        .iter()
        .map(|t| topic_row(&t.id, &t.name))
        .chain([topic_row("", "")])
        .filter(|v| v["shown"] != 0)
        .collect();

    let gone: Vec<Value> = store
        .dropped()
        .iter()
        .filter(|d| d.by == "usage")
        .map(|d| json!({ "id": d.source.id, "title": d.source.title, "host": domain(&d.source.url), "at": d.at, "shown": d.shown, "opened": d.opened }))
        .collect();

    let ever = by_item(&store.views(&days_ago(KNOWN_DAYS - 1)));
    json!({
        "days": days, "totals": totals(&reads), "before": totals(&by_item(&before)), "listed": listed.len(),
        "mix": mix, "per_day": per_day(&now_views, days), "sources": source_rows, "topics": topic_rows, "dropped": gone,
        "opened_ever": ever.values().filter(|r| r.opened()).count(),
        "rule": { "warm": WARM, "after_days": DROP_AFTER_DAYS, "within_days": LIKE_DAYS, "shown": DROP_SHOWN, "at_most": DROP_AT_MOST, "left": SOURCES_LEFT },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::url_id;
    use std::fs;

    fn view(item: &str, source: &str, day: &str, opens: i64) -> View {
        View {
            item: item.into(),
            source: source.into(),
            topic: format!("t-{source}"),
            bucket: "usual".into(),
            day: day.into(),
            shown: true,
            opens,
            progress: opens * 100,
            ..Default::default()
        }
    }

    fn source(id: &str, origin: &str, days: i64) -> Source {
        Source {
            id: id.into(),
            url: format!("https://{id}.dev"),
            title: id.into(),
            kind: "blog".into(),
            origin: origin.into(),
            added_at: (Utc::now() - Duration::days(days)).to_rfc3339(),
            ..Default::default()
        }
    }

    /// `shown` articles of a source, the first `opened` of them opened.
    fn reads(source: &str, shown: usize, opened: usize) -> Vec<View> {
        (0..shown)
            .map(|n| {
                view(
                    &format!("{source}-{n}"),
                    source,
                    &today(),
                    i64::from(n < opened),
                )
            })
            .collect()
    }

    #[test]
    fn liking_follows_what_is_opened_and_starts_in_the_middle() {
        let mut views = reads("good", 10, 10);
        views.extend(reads("bad", 10, 0));
        let t = Taste::of(&views, &days_ago(LIKE_DAYS));
        assert!(t.source("good") > t.source("never seen"));
        assert!(t.source("never seen") > t.source("bad"));
        assert!((t.source("never seen") - PRIOR).abs() < 1e-9);
        assert!(t.warm() && t.knows_source("good") && !t.knows_source("bad"));
        assert_eq!(t.best_topics(), ["t-good"]);
        // Opened long ago: still known, but it does not count for liking any more.
        let old = [view("x", "old", &days_ago(60), 1)];
        let t = Taste::of(&old, &days_ago(LIKE_DAYS));
        assert!(t.knows_source("old") && !t.warm());
        assert!((t.source("old") - PRIOR).abs() < 1e-9);
    }

    #[test]
    fn an_article_over_two_days_counts_once() {
        let mut second = view("a", "s", "2026-12-30", 1);
        second.progress = 40;
        second.seconds = 30;
        let views = [
            view("a", "s", "2026-12-29", 1),
            second,
            view("b", "s", "2026-12-30", 0),
        ];
        let got = by_item(&views);
        assert_eq!(got.len(), 2);
        assert_eq!(
            (got["a"].opens, got["a"].progress, got["a"].seconds),
            (2, 100, 30)
        );
        assert_eq!(got["a"].opened_on.as_deref(), Some("2026-12-30"));
        assert!(got["a"].finished() && !got["b"].opened());
    }

    #[test]
    fn only_found_sources_that_had_their_chance_are_hardly_read() {
        let sources = [
            source("read", "found", 40),
            source("unread", "found", 40),
            source("rarely", "found", 40),
            source("typed", "", 40),
            Source {
                keep: true,
                ..source("kept", "found", 40)
            },
            source("new", "found", 3),
            source("seldom-shown", "found", 40),
        ];
        let mut views = reads("read", 20, 14);
        views.extend(reads("rarely", 60, 1));
        for s in ["unread", "typed", "kept", "new"] {
            views.extend(reads(s, 20, 0));
        }
        views.extend(reads("seldom-shown", DROP_SHOWN - 1, 0));
        let ids = |v: Vec<(String, usize, usize)>| v.into_iter().map(|x| x.0).collect::<Vec<_>>();
        let got = hardly_read(&sources, &views, Utc::now());
        assert_eq!(got[0], ("unread".to_string(), 20, 0));
        assert_eq!(ids(got), ["unread", "rarely"]);
        // Someone who opens next to nothing keeps everything.
        let quiet = reads("unread", 40, 0);
        assert!(hardly_read(&sources, &quiet, Utc::now()).is_empty());
    }

    #[test]
    fn what_was_done_with_an_article_says_how_much_it_was_liked() {
        let opened = Read {
            opens: 1,
            progress: 50,
            ..Default::default()
        };
        let but = |change: fn(&mut Read)| {
            let mut r = opened.clone();
            change(&mut r);
            r.worth()
        };
        for more in [
            but(|r| r.saved = true),
            but(|r| r.origin = true),
            but(|r| r.short = 50),
            but(|r| r.progress = 100),
        ] {
            assert!(more > opened.worth());
        }
        assert_eq!(but(|r| r.short = 49), opened.worth());
        assert_eq!(but(|r| r.opens = 0), 0.0);
    }

    #[test]
    fn the_limits_themselves_count() {
        let progress = |progress: i64| Read {
            progress,
            ..Default::default()
        };
        assert!(progress(FINISHED).finished() && !progress(FINISHED - 1).finished());

        let read_so = |days: i64, shown: usize, opened: usize| {
            let mut views = reads("read", 20, 14);
            views.extend(reads("s", shown, opened));
            !hardly_read(&[source("s", "found", days)], &views, Utc::now()).is_empty()
        };
        let going = |days: i64, shown: usize| read_so(days, shown, 0);
        assert!(going(DROP_AFTER_DAYS, DROP_SHOWN));
        assert!(!going(DROP_AFTER_DAYS - 1, DROP_SHOWN));
        assert!(!going(DROP_AFTER_DAYS, DROP_SHOWN - 1));
        // A quarter of the usual: 15 of 36 with one opened, 16 of 36 with two.
        assert!(read_so(DROP_AFTER_DAYS, 16, 1));
        assert!(!read_so(DROP_AFTER_DAYS, 16, 2));
    }

    fn store(name: &str) -> Store {
        let dir = std::env::temp_dir().join(format!(
            "da-usage-{name}-{}",
            url_id(&format!("{:?}", std::time::Instant::now()))
        ));
        fs::create_dir_all(&dir).unwrap();
        Store::new(&dir, &dir.join("t.sqlite"))
    }

    #[test]
    fn takes_off_a_few_and_leaves_enough() {
        let store = store("off");
        let unread: Vec<Source> = (0..5)
            .map(|n| source(&format!("u{n}"), "found", 40))
            .collect();
        let read: Vec<Source> = (0..4)
            .map(|n| source(&format!("r{n}"), "found", 40))
            .collect();
        for v in read
            .iter()
            .flat_map(|s| reads(&s.id, 20, 12))
            .chain(unread.iter().flat_map(|s| reads(&s.id, 20, 0)))
        {
            store.add_view(&v).unwrap();
        }
        let all: Vec<Source> = read.iter().chain(&unread).cloned().collect();
        store.save_sources(&all).unwrap();
        // Nine sources: one may go, then eight are left and none goes any more.
        assert_eq!(take_off(&store, Utc::now()).len(), 1);
        assert_eq!(store.sources().len(), SOURCES_LEFT);
        assert!(take_off(&store, Utc::now()).is_empty());
        let gone = store.dropped();
        assert_eq!(
            (gone[0].shown, gone[0].opened, gone[0].by.as_str()),
            (20, 0, "usage")
        );

        let more: Vec<Source> = (0..12).map(|n| source(&format!("x{n}"), "", 1)).collect();
        store
            .save_sources(&[store.sources(), more].concat())
            .unwrap();
        // A run that starts again takes no more than the rest of the day.
        assert_eq!(take_off(&store, Utc::now()).len(), DROP_AT_MOST - 1);
        assert!(take_off(&store, Utc::now()).is_empty());
        let _ = fs::remove_dir_all(&store.root);
    }

    #[test]
    fn a_source_is_taken_off_as_a_whole_or_not_at_all() {
        let store = store("whole");
        let sources = [source("a", "found", 40), source("b", "found", 40)];
        store.save_sources(&sources).unwrap();
        let gone = Dropped {
            source: sources[0].clone(),
            ..Default::default()
        };
        let break_it = |sql: &str| {
            let c = rusqlite::Connection::open(&store.db).unwrap();
            c.execute_batch(sql).unwrap();
        };
        break_it("ALTER TABLE posts RENAME TO away");
        assert!(store.take_off(&gone).is_err());
        assert_eq!(store.sources().len(), 2);
        assert!(store.dropped().is_empty());

        break_it("ALTER TABLE away RENAME TO posts");
        store.take_off(&gone).unwrap();
        assert_eq!((store.sources().len(), store.dropped().len()), (1, 1));

        break_it("ALTER TABLE dropped RENAME TO away");
        assert!(store.take_back(&sources, &["a".into()]).is_err());
        assert_eq!(store.sources().len(), 1);
        break_it("ALTER TABLE away RENAME TO dropped");
        store.take_back(&sources, &["a".into()]).unwrap();
        assert_eq!((store.sources().len(), store.dropped().len()), (2, 0));
        let _ = fs::remove_dir_all(&store.root);
    }

    #[test]
    fn the_monitor_compares_with_the_days_before() {
        let store = store("monitor");
        store
            .save_sources(&[source("s", "found", 40), source("t", "", 40)])
            .unwrap();
        for (item, src, day, opens) in [
            ("a", "s", today(), 1),
            ("b", "s", days_ago(2), 0),
            ("c", "t", days_ago(8), 1),
        ] {
            store
                .add_view(&View {
                    seconds: 90 * opens,
                    ..view(item, src, &day, opens)
                })
                .unwrap();
        }
        let m = monitor(&store, 7);
        assert_eq!(
            (
                m["totals"]["opened"].as_i64(),
                m["totals"]["shown"].as_i64()
            ),
            (Some(1), Some(2))
        );
        assert_eq!(m["totals"]["seconds"], 90);
        assert_eq!(m["before"]["opened"], 1);
        assert_eq!(m["per_day"].as_array().unwrap().len(), 7);
        assert_eq!(m["per_day"][6]["usual"], 1);
        assert_eq!(m["mix"][0]["goal"], 4);
        assert_eq!(m["sources"][0]["opened"], 1);
        assert_eq!(m["sources"][1]["state"], "kept");
        assert_eq!(m["opened_ever"], 2);
        let _ = fs::remove_dir_all(&store.root);
    }

    #[test]
    fn the_monitor_says_over_how_many_days_it_judges_whatever_it_shows() {
        let store = store("judged");
        let sources = ["read", "once", "lately", "before"].map(|s| source(s, "found", 90));
        store.save_sources(&sources).unwrap();
        let within = monitor(&store, 7)["rule"]["within_days"].as_i64().unwrap();
        for (src, ago, shown, opened) in [
            ("read", 0, 40, 30),
            // Opened more often this week than `lately`, and hardly ever over all the days that count.
            ("once", 0, 18, 3),
            ("once", within - 1, 40, 0),
            ("lately", 0, 11, 1),
            ("lately", within - 1, 30, 20),
            // Longer ago than the days that count.
            ("before", within, 40, 0),
        ] {
            for v in reads(src, shown, opened) {
                let (item, day) = (format!("{}-{ago}", v.item), days_ago(ago));
                store.add_view(&View { item, day, ..v }).unwrap();
            }
        }
        for days in [7, within, 90] {
            let m = monitor(&store, days);
            let states: Vec<&str> = (0..4)
                .map(|n| m["sources"][n]["state"].as_str().unwrap())
                .collect();
            assert_eq!(states, ["fine", "going", "fine", "fine"], "{days} days");
        }
        let _ = fs::remove_dir_all(&store.root);
    }
}
