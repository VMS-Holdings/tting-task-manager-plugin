//! The list of the day from start to end: find sources, read their feeds, have the posts judged, choose 40, and make
//! each one: a short with a rewritten article for the best ten of the day, a translation for the rest.
use crate::app::{App, Job, lock, storage, user};
use crate::discover::{self, Research};
use crate::fetch::{self, Net, Reach};
use crate::generate::{self, SHORT_TEXT};
use crate::pick::{self, Cand, Pick};
use crate::store::{Dropped, Item, NewList, Post, Source, State, Store, Topics, now, parse_time};
use crate::text::{clip, domain, minutes};
use crate::tts;
use crate::usage::{self, KNOWN_DAYS, LIKE_DAYS, Taste, by_item, days_ago, local_day, today};
use chrono::{DateTime, Duration as Days, Local, NaiveDate, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cell::Cell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Feeds read, questions asked and articles made at once.
const READ_AT_ONCE: usize = 6;
const JUDGE_AT_ONCE: usize = 3;
const MAKE_AT_ONCE: usize = 3;
/// Posts taken from one feed at a time, and the oldest a post may be.
const PER_FEED: usize = 12;
const OLDEST_DAYS: i64 = 365;
/// Posts judged in one run.
const JUDGE_AT_MOST: usize = 180;
/// Articles from before that are judged in one run, the latest first.
const EARLIER_AT_MOST: usize = 60;
/// An article nobody opened is on the lists of this many days. A new one leaves the next day, for another new one.
const STAY_DAYS: i64 = 3;
/// Posts that turn out to have nothing to read are replaced, so often in one run.
const REPLACE_ROUNDS: usize = 4;
/// A post needs this much text: more when the plugin chose it than when the person did.
const TEXT_MIN: usize = 400;
const TEXT_MIN_BY_HAND: usize = 200;
pub const TRIES: u32 = 3;
/// Blogs asked whether the network is there when an article does not answer.
const ASK_NETWORK: usize = 4;
/// Waiting articles are tried again after so long.
const WAIT: Duration = Duration::from_secs(300);
/// The daily run starts again when it was cut off, with this long in between.
const TRY_AGAIN_MIN: i64 = 10;
/// New sources are looked for when the pool runs low, once in so many days, so many at a time.
const TOP_UP_DAYS: i64 = 3;
const TOP_UP: usize = 4;

/// What leaves the list when it is made again.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Keep {
    /// Nothing: empty places are filled.
    All,
    /// What was opened on an earlier day, or never for some days: something was added to the list of today.
    Today,
    /// Everything that was opened, and what never was for some days: this is the next list.
    Unopened,
}

pub struct Run {
    /// Interests to look for sources with first. The good ones are followed without asking.
    pub find: Option<String>,
    /// The run of the day: sources that are hardly read go, and new ones come.
    pub daily: bool,
    pub keep: Keep,
}

enum Fail {
    /// There is nothing to read at the address: another post takes its place.
    Post(String),
    /// The address did not answer, or its server was busy: it may be there at the next try.
    Later,
    /// The model answered, and not with something that can be used.
    Wrong,
    Other(String),
}

fn no_model(r: &Result<(), Fail>) -> bool {
    matches!(r, Err(Fail::Other(e)) if e == "error.model")
}

/// Runs `work` on every element, a few at once.
fn at_once<T: Send, R: Send>(all: Vec<T>, threads: usize, work: impl Fn(T) -> R + Sync) -> Vec<R> {
    let queue = Mutex::new(all.into_iter().enumerate().collect::<VecDeque<_>>());
    let out = Mutex::new(Vec::new());
    thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                loop {
                    let Some((n, one)) = lock(&queue).pop_front() else {
                        return;
                    };
                    let r = work(one);
                    lock(&out).push((n, r));
                }
            });
        }
    });
    let mut out = out.into_inner().unwrap_or_else(|e| e.into_inner());
    out.sort_by_key(|(n, _)| *n);
    out.into_iter().map(|(_, r)| r).collect()
}

/// A post as the choice of the list looks at it.
fn candidate(p: &Post, source: Option<&Source>, made: bool, at: DateTime<Utc>) -> Cand {
    let typed = source.filter(|s| s.origin != "found");
    let new = |s: &Source| parse_time(&s.added_at).is_some_and(|t| at - t < Days::days(1));
    Cand {
        id: p.id.clone(),
        source: p.source_id.clone(),
        judge: p.judge.clone(),
        published: p.published_at.as_deref().and_then(parse_time),
        beside: source.is_some_and(|s| s.beside),
        typed: typed.is_some(),
        just_added: typed.is_some_and(new),
        made,
    }
}

/// The article of a post that was chosen, still to be made.
fn chosen(post: Post, source: Option<&Source>, pick: &Pick, day: &str) -> Item {
    let judge = post.judge.unwrap_or_default();
    Item {
        id: post.id,
        source_id: post.source_id,
        site: domain(source.map_or(post.url.as_str(), |s| &s.url)),
        url: post.url,
        original_title: post.title,
        published_at: post.published_at,
        fetched_at: now(),
        status: "queued".into(),
        listed: true,
        listed_on: Some(day.to_string()),
        bucket: pick.bucket.into(),
        topic: judge.topic,
        genres: judge.genres,
        tags: judge.tags,
        score: pick.score,
        ..Default::default()
    }
}

/// An article from before articles were judged. It has no post any more, so it is judged from what was made of it.
fn as_post(i: &Item) -> Post {
    Post {
        id: i.id.clone(),
        source_id: i.source_id.clone(),
        url: i.url.clone(),
        title: i.display_title().to_string(),
        excerpt: i.summary.join(" "),
        ..Default::default()
    }
}

/// It failed for good: another try would end the same way.
fn gone_wrong(i: &Item) -> bool {
    i.status == "failed" && (i.tries >= TRIES || i.error.as_deref() != Some("error.model"))
}

/// What one new list is made from: who stays, who may be chosen, and how a chosen one is put on it.
struct Relist<'a> {
    store: &'a Store,
    keep: Keep,
    day: &'a str,
    at: DateTime<Utc>,
    sources: HashMap<String, Source>,
    reads: HashMap<String, usage::Read>,
    making: HashSet<String>,
}

impl Relist<'_> {
    fn opened_on(&self, i: &Item) -> Option<&str> {
        self.reads.get(&i.id)?.opened_on.as_deref()
    }

    /// Days an article has been on the list. One without a date has had its days.
    fn days_on(&self, i: &Item) -> i64 {
        let date = |day: &str| NaiveDate::parse_from_str(day, "%Y-%m-%d").ok();
        i.listed_on
            .as_deref()
            .and_then(|since| Some((date(self.day)? - date(since)?).num_days()))
            .unwrap_or(STAY_DAYS)
    }

    /// Stays on the list whatever else comes.
    fn pins(&self, i: &Item) -> bool {
        let opened_on = self.opened_on(i);
        self.making.contains(&i.id)
            || self.keep == Keep::All
            || (self.keep == Keep::Today && opened_on >= Some(self.day))
            || (i.by_hand && opened_on.is_none() && self.days_on(i) < STAY_DAYS)
    }

    /// Has its place on the list only when it is chosen again.
    fn may_stay(&self, i: &Item) -> bool {
        let days = self.days_on(i);
        self.opened_on(i).is_none()
            && !gone_wrong(i)
            && days < STAY_DAYS
            && (i.bucket != "fresh" || days < 1)
    }

    /// What the free places are chosen from: articles of the list that are not pinned, and posts nobody has seen.
    fn pool(&self, listed: &[&Item]) -> Vec<Cand> {
        let cand = |p: &Post, made| candidate(p, self.sources.get(&p.source_id), made, self.at);
        let again = listed
            .iter()
            .filter(|i| self.may_stay(i))
            .filter_map(|i| Some(cand(&self.store.post(&i.id)?, i.readable())));
        let posts = self.store.pool();
        let new = posts
            .iter()
            .filter(|p| self.sources.contains_key(&p.source_id))
            .map(|p| cand(p, false));
        again.chain(new).collect()
    }

    fn put_on(&self, p: &Pick, listed: &mut HashMap<String, Item>, new: &mut NewList) {
        if let Some(i) = listed.get_mut(&p.id) {
            (i.bucket, i.score) = (p.bucket.into(), p.score);
            // A failed one gets another try.
            if i.status == "failed" {
                (i.status, i.error) = ("queued".into(), None);
            }
        } else if let Some(post) = self.store.post(&p.id) {
            new.used.push(p.id.clone());
            let source = self.sources.get(&post.source_id);
            listed.insert(p.id.clone(), chosen(post, source, p, self.day));
        }
    }
}

impl App {
    pub fn start_run(self: &Arc<Self>, run: Run) -> bool {
        let first = if run.find.is_some() { "ask" } else { "read" };
        // A run that goes on past midnight is still the run of the day it started on.
        let day = today();
        self.start_feed(Job::step(first), move |app| app.run(run, &day))
    }

    /// Goes on with articles that were waiting when the app closed.
    fn start_waiting(self: &Arc<Self>) -> bool {
        self.start_feed(Job::step("make"), |app| {
            app.make_all(&today());
        })
    }

    fn daily_due(&self, state: &State) -> bool {
        if state.last_run_date.as_deref() == Some(today().as_str())
            || Local::now().time() < self.daily_time()
        {
            return false;
        }
        let tried = state.tried_at.as_deref().and_then(parse_time);
        let tried_today = state.tried_at.as_deref().and_then(local_day) == Some(today());
        !(tried_today && state.tries >= TRIES)
            && tried.is_none_or(|t| Utc::now() - t >= Days::minutes(TRY_AGAIN_MIN))
    }

    pub fn feed_tick(self: &Arc<Self>) {
        let store = self.store();
        if store.sources().is_empty() && store.listed().is_empty() {
            return;
        }
        // Coming from a version without the list, there is no waiting for the next day.
        let state = store.state();
        let first = state.tried_at.is_none() && store.listed().is_empty();
        let rested = lock(&self.waited).is_none_or(|t| t.elapsed() >= WAIT);
        if first || self.daily_due(&state) {
            self.start_run(Run {
                find: None,
                daily: true,
                keep: Keep::Unopened,
            });
        } else if let Some(keep) = state.again
            && (rested || state.trouble.is_none())
        {
            self.start_run(Run {
                find: None,
                daily: false,
                keep,
            });
        } else if state.hole {
            self.fill();
        } else if rested
            && store.listed().iter().any(|i| i.status == "queued")
            && self.start_waiting()
        {
            *lock(&self.waited) = Some(Instant::now());
        }
    }

    fn run(self: &Arc<Self>, run: Run, day: &str) {
        let store = self.store();
        let of_the_day = run.daily || Local::now().time() >= self.daily_time();
        if let Some(interests) = &run.find
            && !self.follow_found(interests)
        {
            return;
        }
        // Sources that come from here on ask for another run.
        let started = self.change_state(|s| {
            s.again = None;
            if run.daily {
                let tried = s.tried_at.as_deref().and_then(local_day).as_deref() == Some(day);
                s.tries = if tried { s.tries + 1 } else { 1 };
                s.tried_at = Some(now());
            }
        });
        // Without a note that it ran, it would run at every tick.
        if let Err(e) = started {
            eprintln!("run: {e}");
            return;
        }
        if !self.read_feeds(&store.sources()) {
            // The network is down. The run of the day is still to come by itself, the others and the very first are not.
            *lock(&self.waited) = Some(Instant::now());
            let alone = run.daily && !store.listed().is_empty();
            let _ = self.change_state(|s| {
                s.trouble = Some("error.offline".into());
                s.tries = s.tries.saturating_sub(u32::from(run.daily));
                if !alone {
                    s.again = Some(run.keep);
                }
            });
            return;
        }
        if run.daily {
            let gone = {
                let _guard = lock(&self.sources);
                usage::take_off(&store, Utc::now())
            };
            if !gone.is_empty() {
                let titles = clip(&gone.join(", "), 200);
                self.host.notify(
                    "notice.taken_off",
                    json!({ "count": gone.len(), "titles": titles }),
                    "info",
                );
            }
            self.top_up();
        }
        self.judge();
        let _ = self.change_state(|s| {
            if of_the_day || s.list_day.is_none() {
                s.list_day = Some(day.to_string());
            }
        });
        let kept = self.relist(run.keep, day);
        *lock(&self.lost) = !kept;
        // A list that could not be written is made again: by itself when it is the one of the day.
        let _ = self.change_state(|s| {
            s.trouble = None;
            if of_the_day && kept {
                s.last_run_date = Some(day.to_string());
            }
        });
        let (made, shorts) = self.make_all(day);
        if made > 0 {
            self.host.notify(
                "notice.ready",
                json!({ "count": made, "shorts": shorts }),
                "info",
            );
        }
    }

    /// Looks for sources. What the person still has to choose from stays. `None`: the person stopped it.
    fn search(&self, interests: &str) -> Option<Research> {
        self.begin_finding();
        let store = self.store();
        let sources = store.sources();
        let left: Vec<Source> = store.dropped().into_iter().map(|d| d.source).collect();
        let lang = self.output_lang();
        let topics = store.topics();
        let reads_most: Vec<String> = self
            .taste()
            .best_topics()
            .iter()
            .filter_map(|id| topics.list.iter().find(|t| t.id == *id))
            .map(|t| t.name.clone())
            .take(3)
            .collect();
        let ask = |system: String, input: Value, schema: Value| {
            let wanted = || self.still_finding();
            self.model_json_while(system, input, schema, discover::MODEL_TIMEOUT_S, &wanted)
        };
        let input = discover::Input {
            interests,
            lang: &lang,
            sources: &sources,
            left: &left,
            reads_most: &reads_most,
            reach: self.reach(),
            now: Utc::now(),
        };
        let step = |step: &str, done, total| self.set_step(step, done, total);
        let found = discover::run(&ask, &input, &step, &|| self.still_finding())
            .unwrap_or_else(|e| Research::failed(interests, &e));
        self.end_finding().then_some(found)
    }

    /// Looks for sources in place of the ones found before, which are there again when the person stops it.
    pub fn search_anew(&self, interests: &str) -> Option<Research> {
        let store = self.store();
        let before = store.research();
        let _ = store.save_research(None);
        let found = self.search(interests);
        if found.is_none() {
            let _ = store.save_research(before.as_ref());
        }
        found
    }

    /// Follows what a search ticked. When it ticked nothing, or failed, the result stays on the screen and there is
    /// nothing more to do.
    fn follow_found(&self, interests: &str) -> bool {
        let store = self.store();
        let Some(mut found) = self.search_anew(interests) else {
            return false;
        };
        let failed = match self.follow_ticked(&mut found, usize::MAX) {
            Ok(0) => store.save_research(Some(&found)).err(),
            Ok(_) => return true,
            Err(e) => Some(e),
        };
        if let Some(e) = failed {
            eprintln!("follow: {e}");
            *lock(&self.lost) = true;
        }
        false
    }

    fn follow_ticked(&self, found: &mut Research, most: usize) -> Result<usize, String> {
        let ticked: Vec<String> = found
            .candidates
            .iter()
            .filter(|f| f.checked)
            .take(most)
            .map(|f| f.id.clone())
            .collect();
        let ids: HashSet<&str> = ticked.iter().map(String::as_str).collect();
        let store = self.store();
        let _guard = lock(&self.sources);
        let mut sources = store.sources();
        let added = discover::take_picked(found, &ids, &mut sources);
        if added > 0 {
            store.save_sources(&sources)?;
        }
        Ok(added)
    }

    /// Puts new sources in the place of those that went, and brings some when there is nothing new left to choose.
    fn top_up(&self) {
        let store = self.store();
        let owed: Vec<Dropped> = store
            .dropped()
            .into_iter()
            .filter(|d| d.by == "usage" && !d.replaced)
            .collect();
        let interests = store.interests();
        let sources = store.sources();
        let found_before = sources.iter().any(|s| s.origin == "found")
            || store.dropped().iter().any(|d| d.by == "usage");
        if interests.is_empty() || !found_before {
            return;
        }
        let taste = self.taste();
        let nothing_new = taste.warm()
            && !sources
                .iter()
                .any(|s| s.beside && !taste.knows_source(&s.id));
        let low = store.pool().len() < pick::LIST;
        let rested = store
            .state()
            .topped_up_at
            .as_deref()
            .and_then(parse_time)
            .is_none_or(|t| Utc::now() - t >= Days::days(TOP_UP_DAYS));
        if owed.is_empty() && !(rested && (nothing_new || low)) {
            return;
        }
        let before: HashSet<String> = sources.into_iter().map(|s| s.id).collect();
        // The next run of the day asks again after a failure, and after the person stopped it.
        let Some(mut found) = self.search(&interests).filter(|f| f.error.is_none()) else {
            return;
        };
        let _ = self.change_state(|s| s.topped_up_at = Some(now()));
        // Nobody looks at this choice, so only what fits the interests comes in.
        found
            .candidates
            .retain(|f| !f.flags.iter().any(|x| x == "apart"));
        // Something new first: that is what ran out.
        found.candidates.sort_by_key(|f| !f.beside);
        let new = match self.follow_ticked(&mut found, owed.len().max(TOP_UP)) {
            Ok(new) => new,
            // The places are still to be filled.
            Err(e) => return eprintln!("top up: {e}"),
        };
        for d in &owed {
            let _ = store.save_dropped(&Dropped {
                replaced: true,
                ..d.clone()
            });
        }
        if new > 0 {
            let new: Vec<Source> = store
                .sources()
                .into_iter()
                .filter(|s| !before.contains(&s.id))
                .collect();
            self.read_feeds(&new);
        }
    }

    /// The posts of a found source may only be on the open internet; an address the person gave may be anywhere.
    fn reach_of(&self, source: &Source) -> Reach {
        if source.origin == "found" {
            self.reach()
        } else {
            Reach::Any
        }
    }

    /// An article may outlive its source.
    fn reach_for(&self, item: &Item) -> Reach {
        if item.by_hand {
            return Reach::Any;
        }
        let store = self.store();
        let left = store.dropped().into_iter().map(|d| d.source);
        store
            .sources()
            .into_iter()
            .chain(left)
            .find(|s| s.id == item.source_id)
            .map_or_else(|| self.reach(), |s| self.reach_of(&s))
    }

    /// Asks a few blogs whether the network is down. Without a blog to ask it counts as there.
    fn is_down(&self) -> bool {
        let mut blogs = self.store().sources();
        blogs.sort_by_key(|s| s.error.is_some());
        let mut hosts = HashSet::new();
        blogs.retain(|s| {
            s.feed_url
                .as_deref()
                .is_some_and(|u| hosts.insert(domain(u)))
        });
        blogs.truncate(ASK_NETWORK);
        let nets = at_once(blogs.iter().collect(), ASK_NETWORK, |s| {
            fetch::candidates(s, self.reach_of(s)).map_or_else(|e| e.net, |(_, net)| net)
        });
        let asked: Vec<(&str, Net)> = blogs
            .iter()
            .filter_map(|s| s.feed_url.as_deref())
            .zip(nets)
            .collect();
        fetch::is_down(&asked)
    }

    /// Reads feeds and puts their new posts in the pool. False when the network is down.
    fn read_feeds(&self, sources: &[Source]) -> bool {
        let store = self.store();
        let total = sources.len();
        self.set_step("read", 0, total);
        let done = AtomicUsize::new(0);
        let read = at_once(sources.to_vec(), READ_AT_ONCE, |mut s| {
            s.checked_at = Some(now());
            let mut posts = Vec::new();
            let net = match fetch::candidates(&s, self.reach_of(&s)) {
                Ok((list, net)) => {
                    s.error = None;
                    if let Some(latest) = list.iter().filter_map(|c| c.published).max() {
                        s.latest_at = Some(latest.to_rfc3339_opts(SecondsFormat::Secs, true));
                    }
                    posts = list;
                    net
                }
                Err(e) => {
                    s.error = Some(clip(&e.why, 200));
                    e.net
                }
            };
            self.set_step("read", done.fetch_add(1, Ordering::Relaxed) + 1, total);
            (s, posts, net)
        });
        // A single post followed since an older version was not asked for here.
        let asked: Vec<(&str, Net)> = read
            .iter()
            .filter_map(|(s, _, net)| Some((s.feed_url.as_deref()?, *net)))
            .collect();
        let down = fetch::is_down(&asked);
        let known = store.known();
        let at = Utc::now();
        let oldest = at - Days::days(OLDEST_DAYS);
        let mut posts: Vec<Post> = Vec::new();
        let mut ids = HashSet::new();
        for (source, mut list) in read
            .iter()
            .map(|(s, l, _)| (s, l.iter().collect::<Vec<_>>()))
        {
            list.sort_by_key(|c| std::cmp::Reverse(c.published));
            let fits = |c: &&&fetch::Candidate| {
                c.published
                    .is_none_or(|p| p >= oldest && discover::plausible(p, at))
            };
            for c in list.iter().filter(fits).take(PER_FEED) {
                if known.contains(&c.id) || !ids.insert(c.id.clone()) {
                    continue;
                }
                posts.push(Post {
                    id: c.id.clone(),
                    source_id: source.id.clone(),
                    url: c.url.clone(),
                    title: c.title.clone(),
                    published_at: c
                        .published
                        .map(|p| p.to_rfc3339_opts(SecondsFormat::Secs, true)),
                    added_at: now(),
                    excerpt: c.excerpt.clone(),
                    judge: None,
                    text: c.text.clone(),
                });
            }
        }
        if let Err(e) = store.add_posts(&posts) {
            eprintln!("posts: {e}");
        }
        // Only what reading changes: the person may have added, kept or removed a source meanwhile.
        let read: HashMap<String, Source> =
            read.into_iter().map(|(s, ..)| (s.id.clone(), s)).collect();
        let _guard = lock(&self.sources);
        let mut all = store.sources();
        for s in &mut all {
            if let Some(r) = read.get(&s.id) {
                (s.checked_at, s.error, s.latest_at) =
                    (r.checked_at.clone(), r.error.clone(), r.latest_at.clone());
            }
        }
        let _ = store.save_sources(&all);
        !down
    }

    pub fn taste(&self) -> Taste {
        Taste::of(
            &self.store().views(&days_ago(KNOWN_DAYS - 1)),
            &days_ago(LIKE_DAYS - 1),
        )
    }

    /// The topics posts are sorted into, made again when the interests or the language changed.
    fn topics(&self, posts: &[Post]) -> Topics {
        let store = self.store();
        let old = store.topics();
        let (lang, interests) = (self.output_lang(), store.interests());
        if !old.list.is_empty() && old.lang == lang && old.interests == interests {
            return old;
        }
        let titles: Vec<String> = pick::in_turn(posts.to_vec(), 60)
            .iter()
            .map(|p| clip(&p.title, 120))
            .collect();
        let using: Vec<Value> = old
            .list
            .iter()
            .filter(|t| !t.off)
            .map(|t| json!({ "id": t.id, "name": t.name }))
            .collect();
        let input = json!({ "interests": interests, "now": using, "titles": titles });
        let made = self
            .model_json(
                pick::topics_prompt(&lang),
                input,
                pick::topics_schema(),
                discover::MODEL_TIMEOUT_S,
            )
            .inspect_err(|e| eprintln!("topics: {e}"))
            .ok()
            .and_then(|v| pick::merge_topics(&old, &v, &lang, &interests));
        match made {
            Some(t) => {
                let _ = store.save_topics(&t);
                t
            }
            None => old,
        }
    }

    /// Has the model say what the new posts are about. What it does not answer for stays unjudged and is asked about
    /// in the next run; such posts can still be chosen.
    fn judge(&self) {
        let store = self.store();
        let sources: HashSet<String> = store.sources().into_iter().map(|s| s.id).collect();
        let mut wait: Vec<Post> = store
            .listed()
            .iter()
            .filter_map(|i| store.post(&i.id))
            .chain(
                store
                    .pool()
                    .into_iter()
                    .filter(|p| sources.contains(&p.source_id)),
            )
            .filter(|p| p.judge.is_none())
            .collect();
        wait = pick::in_turn(wait, JUDGE_AT_MOST);
        let bare = |i: &Item| i.topic.is_empty() && i.genres.is_empty() && i.tags.is_empty();
        let earlier: Vec<Post> = store
            .items(usize::MAX >> 1)
            .iter()
            .filter(|i| !i.listed && i.status == "ready" && bare(i) && store.post(&i.id).is_none())
            .take(EARLIER_AT_MOST)
            .map(as_post)
            .collect();
        let earlier_ids: HashSet<String> = earlier.iter().map(|p| p.id.clone()).collect();
        wait.extend(earlier);
        if wait.is_empty() {
            return;
        }
        let total = wait.len();
        self.set_step("judge", 0, total);
        let topics = self.topics(&wait);
        let (lang, interests) = (self.output_lang(), store.interests());
        let done = AtomicUsize::new(0);
        let batches: Vec<Vec<Post>> = wait.chunks(pick::BATCH).map(<[Post]>::to_vec).collect();
        at_once(batches, JUDGE_AT_ONCE, |batch| {
            let input = pick::judge_input(&batch, &topics, &interests);
            let answer = self.model_json(
                pick::judge_prompt(&lang),
                input,
                pick::judge_schema(&topics),
                discover::MODEL_TIMEOUT_S,
            );
            match answer {
                Ok(v) => {
                    let judged = pick::apply_judge(&batch, &v, &topics);
                    if let Err(e) = store.save_judged(&judged) {
                        eprintln!("judge: {e}");
                    }
                    for p in judged.into_iter().filter(|p| earlier_ids.contains(&p.id)) {
                        let Some(j) = p.judge else { continue };
                        let _ = self.update(&p.id, |i| {
                            (i.topic, i.genres, i.tags) = (j.topic, j.genres, j.tags);
                        });
                    }
                }
                Err(e) => eprintln!("judge: {e}"),
            }
            let n = done.fetch_add(batch.len(), Ordering::Relaxed) + batch.len();
            self.set_step("judge", n, total);
        });
    }

    /// Makes the list again and gives out the shorts of the day. Articles that leave are earlier articles; one that
    /// was never made goes back to the pool. False when it could not be written.
    pub fn relist(&self, keep: Keep, day: &str) -> bool {
        let _guard = lock(&self.items);
        let store = self.store();
        let to = Relist {
            keep,
            day,
            at: Utc::now(),
            sources: store
                .sources()
                .into_iter()
                .map(|s| (s.id.clone(), s))
                .collect(),
            reads: by_item(&store.views(&days_ago(KNOWN_DAYS - 1))),
            making: self.making(),
            store: &store,
        };
        let mut listed: HashMap<String, Item> = store
            .listed()
            .into_iter()
            .map(|i| (i.id.clone(), i))
            .collect();

        let (pinned, again): (Vec<&Item>, Vec<&Item>) = listed.values().partition(|i| to.pins(i));
        let mut stay: HashSet<String> = pinned.iter().map(|i| i.id.clone()).collect();
        let pinned: Vec<(String, String)> = pinned
            .iter()
            .map(|i| (i.bucket.clone(), i.source_id.clone()))
            .collect();
        let picks = pick::choose(&to.pool(&again), &pinned, &self.taste(), to.at);
        stay.extend(picks.iter().map(|p| p.id.clone()));

        // Until the next run of the day the shorts are those of the list that is there.
        let list_day = store.state().list_day.unwrap_or_else(|| day.to_string());
        let mut shorts = store.shorts_on(&list_day);
        let mut new = NewList::default();
        for i in listed.values().filter(|i| !stay.contains(&i.id)) {
            let not_made = i.scenes.is_empty() && i.short_day.as_ref() == Some(&list_day);
            shorts -= usize::from(not_made);
            new.leave(i.clone(), !gone_wrong(i));
        }
        listed.retain(|id, _| stay.contains(id));
        for i in listed.values_mut() {
            let of_before = i.short_day.as_ref().is_some_and(|d| *d != list_day);
            if of_before && !to.making.contains(&i.id) {
                *i = i.clone().without_waiting_short();
            }
        }

        for p in &picks {
            to.put_on(p, &mut listed, &mut new);
        }
        // An article put in by hand is judged after it is on the list.
        for i in listed
            .values_mut()
            .filter(|i| i.topic.is_empty() && i.tags.is_empty())
        {
            if let Some(j) = store.post(&i.id).and_then(|p| p.judge) {
                (i.topic, i.genres, i.tags) = (j.topic, j.genres, j.tags);
            }
        }
        self.give_shorts(shorts, &mut listed, &to.reads, &list_day);
        new.save.extend(listed.into_values());
        let done = store
            .save_list(&new)
            .and_then(|_| self.change_state(|s| s.hole = false));
        if let Err(e) = &done {
            eprintln!("list: {e}");
        }
        done.is_ok()
    }

    /// The best of the list get the shorts that are left of the day, translated already or not. One that went wrong
    /// before gets none by itself.
    fn give_shorts(
        &self,
        given: usize,
        listed: &mut HashMap<String, Item>,
        reads: &HashMap<String, usage::Read>,
        day: &str,
    ) {
        let most = self.cfg_num("max_shorts") as usize;
        let left = most.saturating_sub(given);
        let making = self.making();
        let mut may: Vec<(f64, String)> = listed
            .values()
            .filter(|i| !i.short && i.scenes.is_empty() && i.error.is_none())
            .filter(|i| !making.contains(&i.id))
            .filter(|i| !reads.get(&i.id).is_some_and(|r| r.opened()))
            .map(|i| (i.score, i.id.clone()))
            .collect();
        may.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        for (_, id) in may.into_iter().take(left) {
            if let Some(i) = listed.get_mut(&id) {
                i.short = true;
                i.short_day = Some(day.to_string());
                if i.readable() {
                    i.status = "queued".into();
                }
            }
        }
    }

    /// Makes everything on the list that waits, the shorts first. Returns how many articles and shorts came out.
    pub fn make_all(self: &Arc<Self>, day: &str) -> (usize, usize) {
        let store = self.store();
        let done = AtomicUsize::new(0);
        let made = Mutex::new(HashSet::new());
        let shorts = AtomicUsize::new(0);
        let mut offline = None;
        for _ in 0..REPLACE_ROUNDS {
            let mut queue: Vec<Item> = store
                .listed()
                .into_iter()
                .filter(|i| i.status == "queued")
                .collect();
            if queue.is_empty() {
                break;
            }
            queue.sort_by(|a, b| b.short.cmp(&a.short).then_with(|| Item::best_first(a, b)));
            let total = done.load(Ordering::Relaxed) + queue.len();
            self.set_step("make", done.load(Ordering::Relaxed), total);
            let results = at_once(queue, MAKE_AT_ONCE, |i| {
                let r = self.process(&i.id, false);
                self.set_step("make", done.fetch_add(1, Ordering::Relaxed) + 1, total);
                if r.is_ok() {
                    lock(&made).insert(i.id.clone());
                    shorts.fetch_add(usize::from(i.short), Ordering::Relaxed);
                }
                (i, r)
            });
            let answers = results.iter().any(|(_, r)| r.is_ok());
            let works = !lock(&made).is_empty();
            // The model is asked over the same network. A hotspot can also answer in the place of a page.
            let in_doubt = |r: &Result<(), Fail>| {
                matches!(r, Err(Fail::Post(_) | Fail::Later)) || (!answers && no_model(r))
            };
            let down = results.iter().any(|(_, r)| in_doubt(r)) && self.is_down();
            offline = Some(down);
            let (mut left_out, mut again) = (false, false);
            let mut leave_out = |i: &Item, why: &str| left_out |= self.leave_out(i, why);
            let mut retry = |i: &Item, tries: Option<u32>| -> bool {
                let waits = self.wait_again(i, tries);
                again |= waits;
                waits
            };
            for (i, r) in &results {
                match r {
                    // The network went away, not the post: it waits, and this was not a try.
                    r if down && in_doubt(r) => {
                        retry(i, Some(i.tries));
                    }
                    Err(Fail::Post(e)) => leave_out(i, e),
                    Err(Fail::Later) => {
                        if !retry(i, None) {
                            leave_out(i, "error.fetch");
                        }
                    }
                    // A model that gets everything wrong is not asked again before the next run.
                    Err(Fail::Wrong) if works => {
                        if !retry(i, None) {
                            leave_out(i, "error.model");
                        }
                    }
                    // The model is there and did not answer for this one. Without any answer, the next run tries.
                    r if answers && no_model(r) => {
                        retry(i, None);
                    }
                    _ => {}
                }
            }
            if left_out {
                self.relist(Keep::All, day);
            }
            if down || !(left_out || again) {
                break;
            }
        }
        let made = lock(&made).len();
        if let Some(down) = offline {
            let trouble = down.then(|| "error.offline".to_string());
            let _ = self.change_state(|s| s.trouble = trouble);
        }
        (made, shorts.into_inner())
    }

    /// Takes an article that cannot be made off the list, or its short when there is something to read. False when
    /// nothing changed.
    fn leave_out(&self, i: &Item, why: &str) -> bool {
        // What is translated or was asked for stays, and another gets its short.
        if i.by_hand || i.readable() {
            if i.short_day.is_some() {
                let _ = self.update(&i.id, |x| *x = x.clone().without_waiting_short());
            }
            return i.short_day.is_some();
        }
        eprintln!("left out {}: {why}", i.url);
        let _guard = lock(&self.items);
        self.change_state(|s| s.hole = true)
            .and_then(|_| self.store().delete_item(&i.id))
            .is_ok()
    }

    /// Lets an article wait for another try. False when it had all of them.
    fn wait_again(&self, i: &Item, tries: Option<u32>) -> bool {
        let waits = self.update(&i.id, |x| {
            x.tries = tries.unwrap_or(x.tries);
            if x.tries < TRIES {
                (x.status, x.short, x.error) = ("queued".into(), i.short, None);
            }
        });
        waits.is_ok_and(|x| x.status == "queued")
    }

    /// Makes one article, or its short when the article is there already. `again` writes everything anew; what was
    /// there stays until the new one is ready.
    fn process(&self, id: &str, again: bool) -> Result<(), Fail> {
        let other = |e: String| Fail::Other(e);
        let Some(_busy) = self.start_making(id) else {
            return Err(Fail::Other("error.busy".into()));
        };
        let mut item = self
            .update(id, |i| {
                i.status = if i.readable() { "ready" } else { "working" }.into();
                i.error = None;
            })
            .map_err(other)?;
        let lang = self.output_lang();
        let result = self.write(&mut item, &lang, again);
        self.update(id, |i| match &result {
            Ok(()) => {
                *i = Item {
                    status: "ready".into(),
                    error: None,
                    tries: 0,
                    // These may have changed while it was made.
                    listed: i.listed,
                    listed_on: i.listed_on.clone(),
                    bucket: i.bucket.clone(),
                    topic: i.topic.clone(),
                    genres: i.genres.clone(),
                    tags: i.tags.clone(),
                    score: i.score,
                    saved_at: i.saved_at.clone(),
                    saved_path: i.saved_path.clone(),
                    saved_text: i.saved_text.clone(),
                    ..item.clone()
                }
            }
            Err(why) => {
                i.status = if i.readable() { "ready" } else { "failed" }.into();
                i.error = Some(match why {
                    Fail::Post(e) | Fail::Other(e) => e.clone(),
                    Fail::Later => "error.fetch".into(),
                    Fail::Wrong => "error.model".into(),
                });
                i.tries += 1;
                // The article is fine without the short; the button to make one comes back.
                if i.readable() && i.scenes.is_empty() {
                    i.short = false;
                }
            }
        })
        .map_err(other)?;
        if result.is_ok() {
            self.store().forget_text(id);
        }
        result
    }

    fn write(&self, item: &mut Item, lang: &str, again: bool) -> Result<(), Fail> {
        let store = self.store();
        let dir = store.item_dir(&item.id);
        let text = self.source_text(item)?;
        fs::write(dir.join("source.txt"), &text).map_err(|e| Fail::Other(e.to_string()))?;
        let answered = Cell::new(false);
        let ask = |system: String, input: Value, schema: Value| {
            let answer = self.model_json(system, input, schema, 300);
            answered.set(answer.is_ok());
            answer
        };
        let model = |e: String| {
            eprintln!("model {}: {e}", item.url);
            if answered.get() {
                Fail::Wrong
            } else if e.starts_with("error.") {
                Fail::Other(e)
            } else {
                Fail::Other("error.model".into())
            }
        };
        if item.short {
            let input = json!({ "url": item.url, "site": item.site, "title": item.original_title, "published_at": item.published_at, "text": clip(&text, SHORT_TEXT) });
            let draft = generate::generate(&ask, lang, input).map_err(model)?;
            let mut scenes = draft.scenes;
            item.voiced = tts::narrate(
                &self.host,
                &dir,
                &mut scenes,
                lang,
                self.cfg("voice").as_bool().unwrap_or(true),
            );
            item.scenes = scenes;
            item.short_ms = item.total_ms();
            item.video_path = None;
            // An article that is already translated in full stays.
            if !item.readable() || again {
                (item.title, item.summary, item.article) =
                    (draft.title, draft.summary, draft.article);
            }
        } else if !item.readable() || again {
            let t = generate::translate(&ask, lang, &item.original_title, &text).map_err(model)?;
            (item.title, item.summary, item.article) = (t.title, t.summary, t.article);
        }
        item.lang = lang.to_string();
        item.minutes = minutes(&item.article);
        Ok(())
    }

    /// The text of the original: kept from last time, else from the page, else from the feed.
    fn source_text(&self, item: &mut Item) -> Result<String, Fail> {
        let store = self.store();
        let kept =
            fs::read_to_string(store.item_dir(&item.id).join("source.txt")).unwrap_or_default();
        if !kept.trim().is_empty() {
            return Ok(kept);
        }
        let feed = store.post(&item.id).and_then(|p| p.text);
        let text = match fetch::get_from(self.reach_for(item), &item.url) {
            Ok(page) => {
                let a = fetch::extract(&page.body, &page.url);
                if item.original_title.is_empty() {
                    item.original_title = a.title;
                }
                item.image = a.image;
                item.cut = a.cut;
                // A page that is drawn by scripts has less than the feed.
                match feed {
                    Some(f) if f.chars().count() > a.text.chars().count() * 5 / 4 => {
                        item.cut = false;
                        f
                    }
                    _ => a.text,
                }
            }
            Err(e) => {
                eprintln!("fetch {}", e.why);
                let why = if e.again {
                    Fail::Later
                } else {
                    Fail::Post("error.fetch".into())
                };
                feed.ok_or(why)?
            }
        };
        let least = if item.by_hand {
            TEXT_MIN_BY_HAND
        } else {
            TEXT_MIN
        };
        if text.chars().count() < least {
            return Err(Fail::Post("error.too_short".into()));
        }
        Ok(text)
    }

    /// Puts one post on the list by its address. The list stays at 40: the last of those nobody opened makes room.
    pub fn add_article(self: &Arc<Self>, source: &Source) -> Result<Item, (i64, String)> {
        let store = self.store();
        let day = today();
        let old = store.item(&source.id);
        if let Some(i) = &old
            && i.listed
            && i.status != "failed"
        {
            return Ok(i.clone());
        }
        let as_made = old.filter(Item::readable).unwrap_or_else(|| Item {
            id: source.id.clone(),
            url: source.url.clone(),
            site: domain(&source.url),
            original_title: source.title.clone(),
            fetched_at: now(),
            status: "queued".into(),
            score: 1.0,
            ..Default::default()
        });
        let item = Item {
            listed: true,
            listed_on: Some(day.clone()),
            bucket: "usual".into(),
            by_hand: true,
            ..as_made
        };
        {
            let _guard = lock(&self.items);
            let mut new = NewList {
                save: vec![item.clone()],
                posts: vec![Post {
                    id: item.id.clone(),
                    url: item.url.clone(),
                    title: item.original_title.clone(),
                    added_at: now(),
                    ..Default::default()
                }],
                used: vec![item.id.clone()],
                ..Default::default()
            };
            // On a full list it takes the place of the last one nobody opened.
            let mut others = store.listed();
            others.retain(|i| i.id != item.id);
            if others.len() >= pick::LIST {
                let reads = by_item(&store.views(&day));
                let making = self.making();
                others.retain(|i| {
                    !i.by_hand
                        && !making.contains(&i.id)
                        && !reads.get(&i.id).is_some_and(|r| r.opened())
                });
                if let Some(last) = others.into_iter().max_by(Item::best_first) {
                    new.leave(last, true);
                }
            }
            store.save_list(&new).map_err(storage)?;
        }
        let id = item.id.clone();
        if item.status == "queued" {
            // When something else is being made, the next tick takes it from the list.
            self.start_side(Job::item("article", &id), move |app| {
                let _ = app.process(&id, false);
            });
        }
        Ok(item)
    }

    /// Makes a short of an article the person picked. It is not one of the shorts of the day.
    pub fn make_short(self: &Arc<Self>, id: &str) -> Result<bool, (i64, String)> {
        let item = self.store().item(id).ok_or(user("error.not_found"))?;
        if !item.scenes.is_empty() {
            return Ok(false);
        }
        self.free(id)?;
        let target = id.to_string();
        let started = self.start_side(Job::item("short", id), move |app| {
            let _ = app.update(&target, |i| i.short = true);
            let _ = app.process(&target, false);
        });
        if started {
            Ok(true)
        } else {
            Err(user("error.busy"))
        }
    }

    pub fn write_again(self: &Arc<Self>, id: &str) -> Result<bool, (i64, String)> {
        self.store().item(id).ok_or(user("error.not_found"))?;
        self.free(id)?;
        let target = id.to_string();
        Ok(self.start_side(Job::item("regenerate", id), move |app| {
            // An article from an older version has a short without having asked for one.
            let _ = app.update(&target, |i| i.short = i.short || !i.scenes.is_empty());
            let _ = app.process(&target, true);
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pick::{BUCKETS, LIST};
    use crate::store::{View, url_id};
    use crate::tools;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::path::Path;
    use std::sync::atomic::AtomicBool;

    /// Twelve blogs on this machine: ten on the subject with twelve posts each, two beside it with six. Every third
    /// post goes deep. `b0`'s newest post is gone, and `b1`'s newest has next to no text.
    struct Blogs {
        base: String,
        net: Arc<Net>,
    }

    struct Net {
        up: AtomicBool,
        /// Posts served before the network goes away.
        posts_left: AtomicUsize,
        /// This blog has a feed and turns readers of its posts away.
        refuses: AtomicUsize,
        no_feeds: AtomicBool,
        asked: AtomicUsize,
    }

    impl Net {
        fn set(&self, up: bool) {
            self.up.store(up, Ordering::Relaxed);
        }

        /// `None` when nothing answers.
        fn answer(&self, base: &str, path: &str) -> Option<Option<(&'static str, String)>> {
            self.asked.fetch_add(1, Ordering::Relaxed);
            let post = path.contains("/p");
            if post && self.posts_left.load(Ordering::Relaxed) == 0 {
                self.set(false);
            }
            if !self.up.load(Ordering::Relaxed) {
                return None;
            }
            if post {
                self.posts_left.fetch_sub(1, Ordering::Relaxed);
            }
            let refused = format!("/b{}/p", self.refuses.load(Ordering::Relaxed));
            let gone = (post && path.starts_with(&refused))
                || (!post && self.no_feeds.load(Ordering::Relaxed));
            Some(reply(base, path).filter(|_| !gone))
        }
    }

    const BLOGS: usize = 12;

    fn posts_of(blog: usize) -> usize {
        if blog < 10 { 12 } else { 6 }
    }

    fn reply(base: &str, path: &str) -> Option<(&'static str, String)> {
        let mut parts = path.trim_matches('/').split('/');
        let blog: usize = parts
            .next()?
            .strip_prefix('b')?
            .parse()
            .ok()
            .filter(|n| *n < BLOGS)?;
        let page = parts.next()?;
        if page == "feed" {
            let items: String = (0..posts_of(blog))
                .map(|n| {
                    let at = (Utc::now() - Days::days(n as i64) - Days::hours(1)).to_rfc2822();
                    format!("<item><title>Blog {blog} post {n}</title><link>{base}/b{blog}/p{n}</link><pubDate>{at}</pubDate><description>Teaser {n}</description></item>")
                })
                .collect();
            let feed = format!(
                r#"<?xml version="1.0"?><rss version="2.0"><channel><title>Blog {blog}</title>{items}</channel></rss>"#
            );
            return Some(("application/rss+xml", feed));
        }
        let n: usize = page.strip_prefix('p')?.parse().ok()?;
        match (blog, n) {
            (0, 0) => None,
            (1, 0) => Some(("text/html", "<article><p>Too little.</p></article>".into())),
            _ => {
                let p = "The cache of the app is read and written with this lock. ".repeat(12);
                Some((
                    "text/html",
                    format!(
                        "<title>Blog {blog} post {n}</title><meta property=\"og:image\" content=\"https://img.dev/{blog}-{n}.png\"><article><p>{p}</p></article>"
                    ),
                ))
            }
        }
    }

    fn blogs() -> Blogs {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let net = Arc::new(Net {
            up: AtomicBool::new(true),
            posts_left: AtomicUsize::new(usize::MAX),
            refuses: AtomicUsize::new(usize::MAX),
            no_feeds: AtomicBool::new(false),
            asked: AtomicUsize::new(0),
        });
        let (b, on) = (base.clone(), net.clone());
        thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                if reader.read_line(&mut first).is_err() {
                    continue;
                }
                let Some(answer) = on.answer(&b, first.split_whitespace().nth(1).unwrap_or("/"))
                else {
                    continue;
                };
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                    line.clear();
                }
                let out = match answer {
                    Some((ty, body)) => format!(
                        "HTTP/1.1 200 OK\r\nx-public: 1\r\ncontent-type: {ty}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                        body.len()
                    ),
                    None => {
                        "HTTP/1.1 404 Not Found\r\nx-public: 1\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                            .into()
                    }
                };
                let _ = stream.write_all(out.as_bytes());
            }
        });
        Blogs { base, net }
    }

    /// Answers like a model would: the shape is right and the words are filler.
    fn brain(base: String) -> impl Fn(&str, &Value) -> Result<Value, String> {
        move |system, input| {
            let num = |t: &str, after: &str| -> usize {
                t.split(after)
                    .nth(1)
                    .and_then(|s| s.split_whitespace().next())
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0)
            };
            Ok(if system.starts_with("A reader tells you") {
                let all: Vec<Value> = (0..BLOGS)
                    .map(|n| json!({ "name": format!("Blog {n}"), "url": format!("{base}/b{n}/feed"), "about": "", "fits": "", "beside": n >= 10 }))
                    .collect();
                json!({ "sources": all })
            } else if system.starts_with("You order feeds") {
                let feeds: Vec<Value> = input["feeds"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|f| json!({ "id": f["id"], "reason": "It is about what you asked for" }))
                    .collect();
                json!({ "feeds": feeds })
            } else if system.starts_with("You name the topics") {
                json!({ "topics": [{ "id": "", "name": "백엔드" }, { "id": "", "name": "AI" }] })
            } else if system.starts_with("You sort blog posts") {
                let posts: Vec<Value> = input["posts"].as_array().unwrap().iter().map(|p| {
                    let title = p["title"].as_str().unwrap();
                    let (blog, n) = (num(title, "Blog "), num(title, "post "));
                    let topic = if blog >= 10 { "other".to_string() } else { format!("t{}", blog % 2 + 1) };
                    json!({ "n": p["n"], "topic": topic, "genres": ["case"], "tags": ["태그", "Rust"], "depth": if n % 3 == 0 { 75 } else { 40 }, "fit": 70 - blog })
                }).collect();
                json!({ "posts": posts })
            } else if system.starts_with("You turn ONE") {
                let scene = |k: &str| json!({ "narration": "한 문장입니다", "diagram": { "kind": k, "heading": "제목", "left": "", "right": "", "items": [] } });
                json!({ "title": "숏폼 글", "summary": ["하나", "둘", "셋"], "article": "다시 쓴 글", "scenes": [scene("title"), scene("list"), scene("flow")] })
            } else if system.starts_with("You translate") {
                let n = input["text"].as_str().unwrap().chars().count();
                json!({ "title": format!("번역 {}", input["title"].as_str().unwrap()), "summary": ["하나", "둘"], "text": "번역한 글 ".repeat(n / 10) })
            } else {
                return Err(format!("no answer for {system}"));
            })
        }
    }

    fn app(name: &str) -> (Arc<App>, Blogs) {
        let data = std::env::temp_dir().join(format!("da-feed-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        let app = App::test(Path::new(env!("CARGO_MANIFEST_DIR")), &data);
        // The run of the day is not due: only what a test starts runs.
        app.set_config(json!({ "voice": false, "daily_time": "23:59" }));
        let blogs = blogs();
        app.set_brain(brain(blogs.base.clone()));
        (app, blogs)
    }

    fn wait(app: &App) {
        for _ in 0..600 {
            if app.doing().is_null() {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
        panic!("still busy: {}", app.doing());
    }

    fn onboard(name: &str) -> (Arc<App>, Blogs) {
        let (app, blogs) = app(name);
        app.call(
            "find_sources",
            &json!({ "interests": "서버 개발", "auto": true }),
        )
        .unwrap();
        assert_eq!(app.call("fetch_now", &json!({})).unwrap()["started"], false);
        wait(&app);
        (app, blogs)
    }

    fn mix(list: &[Item]) -> Vec<usize> {
        BUCKETS
            .iter()
            .map(|b| list.iter().filter(|i| i.bucket == *b).count())
            .collect()
    }

    fn open(app: &Arc<App>, ids: &[String]) {
        let events: Vec<Value> = ids.iter().map(|id| json!({ "id": id, "shown": true, "open": true, "progress": 100, "seconds": 60 })).collect();
        app.call("track", &json!({ "events": events })).unwrap();
    }

    #[test]
    fn interests_become_a_full_list_with_ten_shorts() {
        let (app, _blogs) = onboard("first");
        let store = app.store();
        let sources = store.sources();
        assert_eq!(sources.len(), BLOGS);
        assert!(
            sources
                .iter()
                .all(|s| s.origin == "found" && s.error.is_none() && !s.about.is_empty())
        );
        assert_eq!(sources.iter().filter(|s| s.beside).count(), 2);
        assert!(store.research().is_none());

        let list = store.listed();
        assert_eq!(list.len(), LIST);
        assert_eq!(mix(&list), [4, 20, 16]);
        assert!(
            list.iter()
                .all(|i| i.status == "ready" && i.readable() && i.lang == "ko" && i.minutes > 0)
        );
        assert!(list.iter().all(|i| {
            i.image
                .as_deref()
                .is_some_and(|u| u.starts_with("https://img.dev/"))
        }));
        let (shorts, texts): (Vec<&Item>, Vec<&Item>) =
            list.iter().partition(|i| !i.scenes.is_empty());
        assert_eq!((shorts.len(), texts.len()), (10, 30));
        assert!(
            shorts
                .iter()
                .all(|i| i.short && i.short_ms > 0 && i.readable())
        );
        assert!(
            texts
                .iter()
                .all(|i| i.article.starts_with("번역한 글") && i.title.starts_with("번역"))
        );
        // The shorts are the best of the list, also after two posts turned out to have nothing to read.
        let low = shorts.iter().map(|i| i.score).fold(f64::MAX, f64::min);
        assert!(texts.iter().all(|i| i.score <= low));
        // The post that is gone and the empty one were replaced and do not come back.
        for path in ["/b0/p0", "/b1/p0"] {
            let id = url_id(&format!("{}{path}", _blogs.base));
            assert!(
                store.item(&id).is_none() && store.known().contains(&id),
                "{path}"
            );
        }
        let o = app.call("overview", &json!({})).unwrap();
        assert_eq!(o["items"].as_array().unwrap().len(), LIST);
        assert_eq!(o["topics"][0]["name"], "백엔드");
        assert_eq!(o["goals"], json!({ "fresh": 4, "usual": 20, "deep": 16 }));
        assert!(o["trouble"].is_null() && o["job"].is_null());
    }

    #[test]
    fn a_new_list_lets_go_of_what_was_opened_and_gives_no_more_than_ten_shorts_a_day() {
        let (app, _blogs) = onboard("again");
        let store = app.store();
        let opened: Vec<String> = store
            .listed()
            .iter()
            .take(6)
            .map(|i| i.id.clone())
            .collect();
        open(&app, &opened);

        // Adding something keeps what was opened today on the list.
        app.relist(Keep::Today, &today());
        assert!(opened.iter().all(|id| store.item(id).unwrap().listed));

        app.call("fetch_now", &json!({})).unwrap();
        wait(&app);
        let list = store.listed();
        assert_eq!(list.len(), LIST);
        assert!(
            list.iter()
                .all(|i| i.status == "ready" && !opened.contains(&i.id))
        );
        assert_eq!(store.with_shorts(99).len(), 10);
        assert_eq!(store.shorts_on(&today()), 10);
        // Opened articles are earlier articles, still there to read.
        let earlier = app.call("archive", &json!({})).unwrap();
        let ids: Vec<&str> = earlier["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["id"].as_str().unwrap())
            .collect();
        assert!(opened.iter().all(|id| ids.contains(&id.as_str())));
        assert_eq!(earlier["items"][0]["finished"], true);

        // The next day the new ones leave for other new ones, and what nobody opened goes after three days.
        let ids_of = |b: &str| -> HashSet<String> {
            list.iter()
                .filter(|i| i.bucket == b)
                .map(|i| i.id.clone())
                .collect()
        };
        let (new, usual, deep) = (ids_of("fresh"), ids_of("usual"), ids_of("deep"));
        for mut i in list {
            let days = if i.bucket == "deep" { 4 } else { 1 };
            i.listed_on = Some(days_ago(days));
            store.save_item(&i).unwrap();
        }
        app.relist(Keep::Today, &today());
        let next: HashSet<String> = store.listed().into_iter().map(|i| i.id).collect();
        assert!(next.is_disjoint(&new) && next.is_disjoint(&deep) && !next.is_disjoint(&usual));
    }

    #[test]
    fn the_run_of_the_day_takes_unread_sources_off_and_brings_no_removed_one_back() {
        let (app, blogs) = onboard("daily");
        let store = app.store();
        let old = (Utc::now() - Days::days(40)).to_rfc3339_opts(SecondsFormat::Secs, true);
        let mut sources = store.sources();
        sources.iter_mut().for_each(|s| s.added_at = old.clone());
        store.save_sources(&sources).unwrap();
        let (read, unread) = (sources[2].id.clone(), sources[3].id.clone());
        for (s, opens) in [(&read, 1), (&unread, 0)] {
            for n in 0..20 {
                store
                    .add_view(&View {
                        item: format!("{s}-{n}"),
                        day: days_ago(3),
                        source: s.clone(),
                        topic: "t1".into(),
                        bucket: "usual".into(),
                        shown: true,
                        opens,
                        progress: 90,
                        ..Default::default()
                    })
                    .unwrap();
            }
        }
        app.set_config(json!({ "voice": false, "daily_time": "00:00" }));
        app.feed_tick();
        wait(&app);
        // The search that follows suggests all twelve again; the one that was taken off is not followed.
        let ids: Vec<String> = store.sources().into_iter().map(|s| s.id).collect();
        assert!(!ids.contains(&unread) && ids.contains(&read));
        assert_eq!(ids.len(), BLOGS - 1);
        assert_eq!(store.dropped()[0].source.id, unread);
        assert_eq!(store.listed().len(), LIST);
        assert_eq!(
            store.state().last_run_date.as_deref(),
            Some(today().as_str())
        );
        assert!(!app.daily_due(&store.state()));

        // With the network down nothing is lost, and the run of the day is still to come.
        blogs.net.set(false);
        let mut state = store.state();
        state.last_run_date = None;
        state.tried_at = None;
        store.save_state(&state).unwrap();
        let pool = store.pool().len();
        app.feed_tick();
        wait(&app);
        let state = store.state();
        assert_eq!(
            (state.trouble.as_deref(), state.last_run_date, state.tries),
            (Some("error.offline"), None, 0)
        );
        assert_eq!((store.listed().len(), store.pool().len()), (LIST, pool));
    }

    #[test]
    fn sources_kept_from_before_the_list_get_one_without_waiting_for_the_time_of_day() {
        let (app, _blogs) = onboard("older");
        let store = app.store();
        for i in store.listed() {
            store.save_item(&Item { listed: false, ..i }).unwrap();
        }
        store
            .save_state(&State {
                tried_at: Some(now()),
                ..Default::default()
            })
            .unwrap();
        // The run of today was tried, so the next one is tomorrow's.
        app.feed_tick();
        assert!(app.doing().is_null());
        store.save_state(&State::default()).unwrap();
        app.feed_tick();
        wait(&app);
        assert_eq!(store.listed().len(), LIST);
        assert!(store.state().tried_at.is_some());
        app.feed_tick();
        assert!(app.doing().is_null());
    }

    #[test]
    fn waiting_articles_go_on_after_a_restart_and_wait_when_the_network_is_down() {
        let (app, blogs) = onboard("restart");
        let store = app.store();
        let list = store.listed();
        for i in list.iter().take(5) {
            store
                .save_item(&Item {
                    status: "working".into(),
                    article: String::new(),
                    scenes: vec![],
                    ..i.clone()
                })
                .unwrap();
            let _ = fs::remove_file(store.item_dir(&i.id).join("source.txt"));
        }
        app.pick_up();
        let waiting = |s: &Store| s.listed().iter().filter(|i| i.status == "queued").count();
        assert_eq!(waiting(&store), 5);
        blogs.net.set(false);
        app.feed_tick();
        wait(&app);
        assert_eq!((waiting(&store), store.listed().len()), (5, LIST));
        assert_eq!(store.state().trouble.as_deref(), Some("error.offline"));
        // Not at every tick.
        app.feed_tick();
        assert!(app.doing().is_null());
        blogs.net.set(true);
        *lock(&app.waited) = None;
        app.feed_tick();
        wait(&app);
        assert_eq!(waiting(&store), 0);
        assert!(store.state().trouble.is_none());
        assert!(store.listed().iter().all(|i| i.readable()));
    }

    #[test]
    fn a_blog_added_while_the_list_is_made_is_read_right_after() {
        let (app, blogs) = onboard("busy");
        let store = app.store();
        let url = format!("{}/b5/feed", blogs.base);
        let mut sources = store.sources();
        let old = sources.remove(sources.iter().position(|s| s.url == url).unwrap());
        store.save_sources(&sources).unwrap();
        store.drop_pool(&old.id).unwrap();
        assert!(app.start_feed(Job::step("make"), |_| thread::sleep(Duration::from_secs(1))));
        // A search is turned away meanwhile, and what was written before stays.
        let wrote = store.interests();
        for auto in [true, false] {
            let asked = json!({ "interests": "gardening", "auto": auto });
            assert_eq!(
                app.call("find_sources", &asked).unwrap_err().1,
                "error.busy"
            );
        }
        assert_eq!(store.interests(), wrote);
        let got = app.call("add_source", &json!({ "url": url })).unwrap();
        assert_eq!(
            (&got["kind"], &got["started"]),
            (&json!("blog"), &json!(false))
        );
        wait(&app);
        assert!(!store.pool().iter().any(|p| p.source_id == old.id));
        app.feed_tick();
        wait(&app);
        assert!(store.pool().iter().any(|p| p.source_id == old.id));
        app.feed_tick();
        assert!(app.doing().is_null());

        // The same feed under another address is not followed twice, and stays from now on.
        let mut sources = store.sources();
        let n = sources.iter().position(|s| s.url == url).unwrap();
        (sources[n].id, sources[n].url) = ("elsewhere".into(), "https://elsewhere.dev/".into());
        sources[n].keep = false;
        store.save_sources(&sources).unwrap();
        app.call("add_source", &json!({ "url": url })).unwrap();
        let now = store.sources();
        assert_eq!((now.len(), now[n].keep), (sources.len(), true));
    }

    #[test]
    fn a_blog_and_a_post_are_added_each_by_its_own_tool() {
        let (app, blogs) = onboard("kinds");
        let store = app.store();
        let add = |kind: &str, at: &str| {
            let tool = format!("edit_daily_article_{kind}");
            let args = json!({ "action": "add", "url": format!("{}/{at}", blogs.base) });
            tools::call(&app, &tool, &args, None)
        };
        let feed = format!("{}/b6/feed", blogs.base);
        let mut sources = store.sources();
        sources.retain(|s| s.url != feed);
        store.save_sources(&sources).unwrap();
        let kept = || (store.sources().len(), store.items(999).len());
        let before = kept();
        let post = (1..12)
            .map(|n| format!("b6/p{n}"))
            .find(|p| {
                store
                    .item(&url_id(&format!("{}/{p}", blogs.base)))
                    .is_none()
            })
            .unwrap();

        let said = add("source", &post).unwrap_err().1;
        assert!(said.contains("`add` of edit_daily_article_item"), "{said}");
        let said = add("item", "b6/feed").unwrap_err().1;
        assert!(
            said.contains("`add` of edit_daily_article_source"),
            "{said}"
        );
        assert_eq!(kept(), before);

        assert_eq!(add("item", &post).unwrap()["result"]["kind"], "article");
        assert_eq!(kept(), (before.0, before.1 + 1));
        wait(&app);
        assert_eq!(add("source", "b6/feed").unwrap()["result"]["kind"], "blog");
        assert_eq!(store.sources().len(), before.0 + 1);
        wait(&app);
    }

    #[test]
    fn a_video_that_has_to_wait_leaves_no_note() {
        let (app, _blogs) = onboard("wait");
        let store = app.store();
        let i = store.listed().into_iter().find(|i| i.short_ms > 0).unwrap();
        assert!(app.start_side(Job::item("short", "x"), |_| {
            thread::sleep(Duration::from_millis(500))
        }));
        let got = app.call("export", &json!({ "id": i.id })).unwrap();
        assert_eq!(got["started"], false);
        assert!(store.item(&i.id).unwrap().saved_at.is_none());
    }

    #[test]
    fn one_article_can_be_added_given_a_short_written_again_and_deleted() {
        let (app, blogs) = onboard("one");
        let store = app.store();
        // An older post of a blog, by its address.
        let known = store.known();
        let url = (0..12)
            .flat_map(|b| (1..12).map(move |n| (b, n)))
            .map(|(b, n)| format!("{}/b{b}/p{n}", blogs.base))
            .find(|u| store.item(&url_id(u)).is_none() && known.contains(&url_id(u)))
            .unwrap();
        let source = Source {
            id: url_id(&url),
            url: url.clone(),
            kind: "article".into(),
            title: "By hand".into(),
            ..Default::default()
        };
        let id = app.add_article(&source).unwrap().id;
        wait(&app);
        let i = store.item(&id).unwrap();
        assert!(i.listed && i.by_hand && i.readable() && i.scenes.is_empty());
        assert_eq!(store.listed().len(), LIST);
        assert!(!store.pool().iter().any(|p| p.id == id));

        // The translation stays when a short is made of it, and the ten of the day are not touched.
        let text = i.article.clone();
        assert_eq!(
            app.call("make_short", &json!({ "id": id })).unwrap()["started"],
            true
        );
        assert!(app.call("delete", &json!({ "id": id })).is_err());
        wait(&app);
        let i = store.item(&id).unwrap();
        assert_eq!(
            (i.scenes.len(), i.article == text, i.status.as_str()),
            (3, true, "ready")
        );
        assert_eq!(store.shorts_on(&today()), 10);
        assert_eq!(
            app.call("make_short", &json!({ "id": id })).unwrap()["started"],
            false
        );

        app.call("regenerate", &json!({ "id": id })).unwrap();
        wait(&app);
        assert_eq!(store.item(&id).unwrap().article, "다시 쓴 글");
        assert!(!store.item(&id).unwrap().scenes.is_empty());
        // A model that does not answer leaves what was there.
        app.set_brain(|_, _| Err("no model".into()));
        app.call("regenerate", &json!({ "id": id })).unwrap();
        wait(&app);
        let i = store.item(&id).unwrap();
        assert_eq!(
            (i.status.as_str(), i.article.as_str(), i.error.as_deref()),
            ("ready", "다시 쓴 글", Some("error.model"))
        );

        app.set_brain(brain(blogs.base.clone()));
        app.call("delete", &json!({ "id": id })).unwrap();
        wait(&app);
        assert!(store.item(&id).is_none());
        assert_eq!(store.listed().len(), LIST);
        assert!(store.listed().iter().all(|i| i.status == "ready"));
    }

    #[test]
    fn a_model_that_does_not_answer_or_gets_all_wrong_leaves_articles_to_try_again() {
        for wrong in [Err("no model".to_string()), Ok(json!({}))] {
            let (app, blogs) = app(&format!("nomodel{}", wrong.is_ok()));
            let store = app.store();
            let b = brain(blogs.base.clone());
            app.set_brain(move |system, input| {
                if system.starts_with("You translate")
                    || system.starts_with("You turn")
                    || system.starts_with("You sort")
                {
                    return wrong.clone();
                }
                b(system, input)
            });
            app.call(
                "find_sources",
                &json!({ "interests": "서버 개발", "auto": true }),
            )
            .unwrap();
            wait(&app);
            let list = store.listed();
            assert_eq!(list.len(), LIST);
            assert!(list.iter().all(|i| i.status == "failed"
                && i.error.as_deref() == Some("error.model")
                && i.tries == 1));
            app.set_brain(brain(blogs.base.clone()));
            app.call("fetch_now", &json!({})).unwrap();
            wait(&app);
            let list = store.listed();
            assert_eq!(list.len(), LIST);
            assert!(
                list.iter().all(|i| i.status == "ready"),
                "{:?}",
                list.iter().find(|i| i.status != "ready")
            );
            assert_eq!(mix(&list), [4, 20, 16]);
        }
    }

    #[test]
    fn an_answer_that_is_wrong_now_and_then_is_asked_for_again_in_the_same_run() {
        let (app, blogs) = app("flaky");
        let store = app.store();
        let b = brain(blogs.base.clone());
        let asked: Arc<Mutex<HashMap<String, usize>>> = Arc::default();
        let count = asked.clone();
        app.set_brain(move |system, input| {
            let title = input["title"].as_str().unwrap_or_default().to_string();
            if title.ends_with('5') || title.ends_with('3') {
                let mut asked = lock(&count);
                let n = asked.entry(title).or_default();
                *n += 1;
                // Wrong for as long as one try lasts, and one of them for good.
                if *n <= 2 || input["title"] == json!("Blog 3 post 3") {
                    return Ok(json!({}));
                }
            }
            b(system, input)
        });
        app.call(
            "find_sources",
            &json!({ "interests": "서버 개발", "auto": true }),
        )
        .unwrap();
        wait(&app);
        let list = store.listed();
        assert_eq!(list.len(), LIST);
        assert!(list.iter().all(|i| i.status == "ready"));
        // Another took the place of the one that stayed wrong.
        assert!(list.iter().all(|i| i.original_title != "Blog 3 post 3"));
        assert!(lock(&asked)["Blog 3 post 3"] >= TRIES as usize);
        assert_eq!(list.iter().filter(|i| i.short).count(), 10);
    }

    /// Waits until the work is at this step.
    fn until(app: &App, step: &str) {
        for _ in 0..200 {
            if app.doing()["list"]["step"] == step {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("not at {step}: {}", app.doing());
    }

    #[test]
    fn a_search_the_person_stops_adds_nothing() {
        let (app, blogs) = app("stopped");
        let store = app.store();
        let stop = || app.call("stop_finding", &json!({})).unwrap()["stopped"] == true;
        assert!(!stop());

        // While the model thinks. What it answers afterwards counts for nothing.
        let go = Arc::new(AtomicUsize::new(0));
        let (b, may) = (brain(blogs.base.clone()), go.clone());
        app.set_brain(move |system, input| {
            while may.load(Ordering::Relaxed) == 0 {
                thread::sleep(Duration::from_millis(5));
            }
            b(system, input)
        });
        app.call(
            "find_sources",
            &json!({ "interests": "서버 개발", "auto": true }),
        )
        .unwrap();
        assert_eq!(app.doing()["list"]["stopped"], false);
        assert!(stop());
        assert_eq!(app.doing()["list"]["stopped"], true);
        go.store(1, Ordering::Relaxed);
        wait(&app);
        assert!(store.sources().is_empty() && store.listed().is_empty());
        assert!(store.research().is_none());
        assert_eq!(store.interests(), "서버 개발");

        // While a blog does not answer. What was found before is there again.
        let before = Research {
            interests: "before".into(),
            status: "done".into(),
            ..Default::default()
        };
        store.save_research(Some(&before)).unwrap();
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", silent.local_addr().unwrap());
        app.set_brain(move |system, _| {
            assert!(system.starts_with("A reader"), "{system}");
            Ok(json!({ "sources": [{ "name": "Silent", "url": url, "beside": false }] }))
        });
        app.call("find_sources", &json!({ "interests": "서버 개발" }))
            .unwrap();
        until(&app, "check");
        let at = Instant::now();
        assert!(stop());
        wait(&app);
        assert!(at.elapsed() < Duration::from_secs(3));
        assert_eq!(store.research().unwrap().interests, "before");

        // The next search is a new one.
        store.save_research(None).unwrap();
        app.set_brain(brain(blogs.base.clone()));
        app.call(
            "find_sources",
            &json!({ "interests": "서버 개발", "auto": true }),
        )
        .unwrap();
        until(&app, "make");
        assert!(!stop());
        wait(&app);
        assert_eq!(store.listed().len(), LIST);
    }

    #[test]
    fn a_search_that_ticks_nothing_leaves_the_choice_to_the_person() {
        let (app, _blogs) = app("nothing");
        app.set_brain(|system, _| {
            Ok(if system.starts_with("A reader") {
                json!({ "sources": [{ "name": "Gone", "url": "http://127.0.0.1:9/", "beside": false }] })
            } else {
                json!({})
            })
        });
        app.call("find_sources", &json!({ "interests": "x", "auto": true }))
            .unwrap();
        wait(&app);
        assert_eq!(
            app.store().research().unwrap().error.as_deref(),
            Some("error.research_network")
        );
        assert!(app.store().sources().is_empty() && app.store().listed().is_empty());
    }

    #[test]
    fn articles_say_what_sort_they_are_and_so_do_those_from_before() {
        let (app, _blogs) = onboard("genres");
        let store = app.store();
        let told = |i: &Item| i.genres == ["case"] && i.tags == ["태그", "Rust"];
        assert!(store.listed().iter().all(told));

        let (old, failed) = ("a".repeat(16), "b".repeat(16));
        for (id, article) in [(&old, "text"), (&failed, "")] {
            store
                .save_item(&Item {
                    id: id.clone(),
                    status: if article.is_empty() { "failed" } else { "ready" }.into(),
                    title: "Before".into(),
                    summary: vec!["One".into()],
                    article: article.into(),
                    saved_at: Some(now()),
                    fetched_at: now(),
                    ..Default::default()
                })
                .unwrap();
        }
        daily(&app);
        let i = store.item(&old).unwrap();
        assert!(told(&i) && !i.topic.is_empty());
        assert_eq!((i.listed, i.article.as_str()), (false, "text"));
        assert!(store.item(&failed).unwrap().genres.is_empty());
    }

    /// The article as it was before it was made.
    fn unmade(store: &Store, i: &Item) {
        let _ = fs::remove_file(store.item_dir(&i.id).join("source.txt"));
        store
            .save_item(&Item {
                status: "queued".into(),
                article: String::new(),
                scenes: vec![],
                ..i.clone()
            })
            .unwrap();
    }

    fn waiting(store: &Store) -> usize {
        store
            .listed()
            .iter()
            .filter(|i| i.status == "queued")
            .count()
    }

    fn tick_again(app: &Arc<App>) {
        *lock(&app.waited) = None;
        app.feed_tick();
        wait(app);
    }

    /// The daily run, whatever the time is.
    fn daily(app: &Arc<App>) {
        assert!(app.start_run(Run {
            find: None,
            daily: true,
            keep: Keep::Unopened
        }));
        wait(app);
    }

    fn ago(days: i64) -> String {
        (Utc::now() - Days::days(days)).to_rfc3339_opts(SecondsFormat::Secs, true)
    }

    #[test]
    fn a_blog_that_turns_readers_away_loses_its_places_and_the_network_is_not_blamed() {
        let (app, blogs) = onboard("refuses");
        let store = app.store();
        let b2 = store
            .sources()
            .iter()
            .find(|s| s.url.contains("/b2/"))
            .unwrap()
            .id
            .clone();
        let mine: Vec<Item> = store
            .listed()
            .into_iter()
            .filter(|i| i.source_id == b2)
            .collect();
        assert!(mine.len() >= 2, "{}", mine.len());
        mine.iter().for_each(|i| unmade(&store, i));
        blogs.net.refuses.store(2, Ordering::Relaxed);
        tick_again(&app);
        tick_again(&app);
        assert!(store.state().trouble.is_none());
        let list = store.listed();
        assert_eq!(list.len(), LIST);
        assert!(
            list.iter()
                .all(|i| i.status == "ready" && i.source_id != b2)
        );
        assert!(mine.iter().all(|i| store.known().contains(&i.id)));
    }

    #[test]
    fn a_network_that_goes_away_half_way_costs_no_article() {
        let (app, blogs) = app("halfway");
        let store = app.store();
        blogs.net.posts_left.store(15, Ordering::Relaxed);
        app.call(
            "find_sources",
            &json!({ "interests": "서버 개발", "auto": true }),
        )
        .unwrap();
        wait(&app);
        let list = store.listed();
        let made = list.iter().filter(|i| i.readable()).count();
        assert_eq!((list.len(), made), (LIST, 13));
        assert!(waiting(&store) >= LIST - made);
        assert!(list.iter().all(|i| i.tries == 0 && i.error.is_none()));
        assert_eq!(store.state().trouble.as_deref(), Some("error.offline"));
        // Also when only one is left to make.
        blogs.net.posts_left.store(usize::MAX, Ordering::Relaxed);
        blogs.net.set(true);
        tick_again(&app);
        assert_eq!(waiting(&store), 0);
        assert!(store.state().trouble.is_none());
        let one = store.listed().remove(0);
        unmade(&store, &one);
        blogs.net.set(false);
        for _ in 0..4 {
            tick_again(&app);
        }
        assert_eq!(store.item(&one.id).unwrap().status, "queued");
        assert_eq!(store.listed().len(), LIST);
    }

    #[test]
    fn a_model_that_went_away_with_the_network_is_asked_again() {
        let (app, blogs) = onboard("modelnet");
        let store = app.store();
        let list = store.listed();
        for i in list.iter().take(4) {
            // Its text was read already, so only the model is asked.
            let i = Item {
                article: String::new(),
                scenes: vec![],
                status: "queued".into(),
                ..i.clone()
            };
            store.save_item(&i).unwrap();
        }
        let net = blogs.net.clone();
        app.set_brain(move |_, _| {
            net.set(false);
            Err("no network".into())
        });
        tick_again(&app);
        assert_eq!(waiting(&store), 4);
        assert_eq!(store.state().trouble.as_deref(), Some("error.offline"));
        blogs.net.set(true);
        app.set_brain(brain(blogs.base.clone()));
        tick_again(&app);
        assert!(store.listed().iter().all(|i| i.status == "ready"));
    }

    #[test]
    fn feeds_that_are_gone_do_not_hold_up_the_day_and_a_silent_network_does() {
        let (app, blogs) = onboard("nofeeds");
        let store = app.store();
        blogs.net.no_feeds.store(true, Ordering::Relaxed);
        daily(&app);
        let state = store.state();
        assert_eq!(
            (state.last_run_date, state.trouble, state.tries),
            (Some(today()), None, 1)
        );
        assert!(store.sources().iter().all(|s| s.error.is_some()));

        // A single post followed since an older version is not proof of a network.
        let mut sources = store.sources();
        sources.push(Source {
            id: "old".into(),
            url: "https://old.dev/post".into(),
            kind: "article".into(),
            ..Default::default()
        });
        store.save_sources(&sources).unwrap();
        store.save_state(&State::default()).unwrap();
        blogs.net.set(false);
        daily(&app);
        let state = store.state();
        assert_eq!(state.last_run_date, None);
        assert_eq!(state.trouble.as_deref(), Some("error.offline"));
    }

    #[test]
    fn what_was_cut_off_goes_on_only_on_the_list() {
        let (app, _blogs) = onboard("cutoff");
        let store = app.store();
        let list = store.listed();
        let short = list.iter().find(|i| i.short).unwrap();
        // Translated, and its short was being made.
        store
            .save_item(&Item {
                scenes: vec![],
                short_ms: 0,
                ..short.clone()
            })
            .unwrap();
        // Left behind by a version without the list, and one whose short was asked for after it left.
        let (old, left) = ("a".repeat(16), "b".repeat(16));
        store
            .save_item(&Item {
                id: old.clone(),
                status: "queued".into(),
                fetched_at: now(),
                ..Default::default()
            })
            .unwrap();
        store
            .save_item(&Item {
                id: left.clone(),
                status: "ready".into(),
                article: "text".into(),
                short: true,
                fetched_at: now(),
                ..Default::default()
            })
            .unwrap();
        app.pick_up();
        assert_eq!(store.item(&short.id).unwrap().status, "queued");
        let i = store.item(&old).unwrap();
        assert_eq!(
            (i.status.as_str(), i.error.as_deref()),
            ("failed", Some("error.interrupted"))
        );
        let i = store.item(&left).unwrap();
        assert_eq!((i.status.as_str(), i.short), ("ready", false));
        tick_again(&app);
        let i = store.item(&short.id).unwrap();
        assert!(i.scenes.len() == 3 && i.short_ms > 0 && i.status == "ready");
        assert_eq!(store.shorts_on(&today()), 10);
    }

    #[test]
    fn the_run_of_the_day_lets_go_of_what_was_opened_and_is_the_run_of_the_day_it_began() {
        let (app, _blogs) = onboard("midnight");
        let store = app.store();
        let opened: Vec<String> = store.listed().iter().map(|i| i.id.clone()).collect();
        open(&app, &opened);
        let yesterday = days_ago(1);
        app.run(
            Run {
                find: None,
                daily: true,
                keep: Keep::Unopened,
            },
            &yesterday,
        );
        assert!(store.listed().iter().all(|i| !opened.contains(&i.id)));
        assert_eq!(store.state().last_run_date, Some(yesterday.clone()));
        // The list is of that day, and so are its shorts and its new articles.
        assert_eq!(store.state().list_day, Some(yesterday.clone()));
        assert!(store.shorts_on(&yesterday) > 0);
        let fresh = |s: &Store| -> HashSet<String> {
            let list = s.listed().into_iter();
            list.filter(|i| i.bucket == "fresh").map(|i| i.id).collect()
        };
        let before = fresh(&store);
        app.relist(Keep::Unopened, &today());
        assert!(before.len() == 4 && fresh(&store).is_disjoint(&before));
        app.set_config(json!({ "voice": false, "daily_time": "00:00" }));
        store
            .save_state(&State {
                tried_at: None,
                ..store.state()
            })
            .unwrap();
        assert!(app.daily_due(&store.state()));
    }

    #[test]
    fn an_article_nobody_opened_is_on_three_lists() {
        let (app, _blogs) = onboard("threedays");
        let store = app.store();
        let usual: Vec<Item> = store
            .listed()
            .into_iter()
            .filter(|i| i.bucket == "usual")
            .collect();
        for (n, i) in usual.iter().enumerate() {
            store
                .save_item(&Item {
                    listed_on: Some(days_ago(if n % 2 == 0 { 3 } else { 2 })),
                    score: 1.0,
                    ..i.clone()
                })
                .unwrap();
        }
        app.relist(Keep::Unopened, &today());
        let left: HashSet<String> = store.listed().into_iter().map(|i| i.id).collect();
        let on = |odd: usize| {
            usual
                .iter()
                .skip(odd)
                .step_by(2)
                .filter(|i| left.contains(&i.id))
                .count()
        };
        assert_eq!(on(0), 0);
        assert!(on(1) > 0);
    }

    #[test]
    fn a_deleted_short_is_not_given_out_a_second_time() {
        let (app, _blogs) = onboard("deleted");
        let store = app.store();
        let shorts: Vec<String> = store
            .listed()
            .iter()
            .filter(|i| i.short)
            .map(|i| i.id.clone())
            .collect();
        for id in shorts.iter().take(2) {
            app.call("delete", &json!({ "id": id })).unwrap();
        }
        wait(&app);
        tick_again(&app);
        assert_eq!(store.listed().len(), LIST);
        assert_eq!(store.with_shorts(99).len(), 8);
        assert_eq!(store.shorts_on(&today()), 10);
        // A short of an earlier day leaves the count of today alone.
        let old = Item {
            short_day: Some(days_ago(1)),
            ..store.item(&shorts[2]).unwrap()
        };
        store.save_item(&old).unwrap();
        app.call("delete", &json!({ "id": old.id })).unwrap();
        wait(&app);
        assert_eq!(store.state().deleted_on, today());
        assert_eq!(store.state().deleted_shorts, 2);
    }

    #[test]
    fn a_place_emptied_while_something_is_made_is_filled_after() {
        let (app, _blogs) = onboard("hole");
        let store = app.store();
        assert!(
            app.start_feed(Job::step("make"), |_| thread::sleep(Duration::from_millis(
                600
            )))
        );
        for i in store.listed().iter().take(3) {
            app.call("delete", &json!({ "id": i.id })).unwrap();
        }
        wait(&app);
        assert_eq!(store.listed().len(), LIST - 3);
        app.feed_tick();
        wait(&app);
        assert_eq!(store.listed().len(), LIST);
        assert!(store.listed().iter().all(|i| i.status == "ready"));
        app.feed_tick();
        assert!(app.doing().is_null());
    }

    #[test]
    fn an_article_the_model_failed_on_goes_back_when_it_leaves_the_list() {
        let (app, _blogs) = onboard("back");
        let store = app.store();
        let list = store.listed();
        let (once, often) = (&list[0], &list[1]);
        for (i, tries) in [(once, 1), (often, TRIES)] {
            store
                .save_item(&Item {
                    status: "failed".into(),
                    error: Some("error.model".into()),
                    article: String::new(),
                    listed_on: Some(days_ago(5)),
                    tries,
                    ..i.clone()
                })
                .unwrap();
        }
        app.relist(Keep::Unopened, &today());
        let pool: HashSet<String> = store.pool().into_iter().map(|p| p.id).collect();
        assert!(pool.contains(&once.id) && !pool.contains(&often.id));
    }

    #[test]
    fn what_nobody_looks_at_brings_only_what_fits_and_leaves_an_open_search_alone() {
        let (app, blogs) = onboard("unattended");
        let store = app.store();
        let b = brain(blogs.base.clone());
        // Of what is found now, one blog fits the interests and two are beside them.
        app.set_brain(move |system, input| {
            let mut v = b(system, input)?;
            if system.starts_with("You order feeds") {
                for f in v["feeds"].as_array_mut().unwrap() {
                    let asked = input["feeds"].as_array().unwrap();
                    let feed = asked.iter().find(|x| x["id"] == f["id"]).unwrap();
                    let fits = feed.to_string().contains("Blog 5 ");
                    f["match"] = json!(if fits { 90 } else { 0 });
                }
            }
            Ok(v)
        });
        let open_search = Research::failed("서버 개발", "error.research_model");
        store.save_research(Some(&open_search)).unwrap();
        // Everything a search brought was hardly read and is gone.
        let mine: Vec<Source> = store
            .sources()
            .into_iter()
            .take(3)
            .map(|s| Source {
                origin: String::new(),
                ..s
            })
            .collect();
        store.save_sources(&mine).unwrap();
        let elsewhere = Source {
            id: "c".repeat(16),
            url: "https://gone.dev/".into(),
            ..Default::default()
        };
        store
            .save_dropped(&crate::store::Dropped {
                at: ago(4),
                by: "usage".into(),
                source: elsewhere,
                ..Default::default()
            })
            .unwrap();
        for p in store.pool() {
            store.drop_pool(&p.source_id).unwrap();
        }
        daily(&app);
        let mut new: Vec<String> = store
            .sources()
            .split_off(mine.len())
            .into_iter()
            .map(|s| s.title)
            .collect();
        new.sort();
        assert_eq!(new, ["Blog 10", "Blog 11", "Blog 5"]);
        assert_eq!(
            store.research().unwrap().error.as_deref(),
            Some("error.research_model")
        );
    }

    #[test]
    fn an_article_is_read_where_its_source_may_be_also_after_that_is_gone() {
        let (app, _blogs) = onboard("reach");
        let store = app.store();
        let i = store.listed().remove(0);
        assert_eq!(app.reach_for(&i), Reach::Local);
        let mut sources = store.sources();
        sources.retain(|s| s.id != i.source_id);
        store.save_sources(&sources).unwrap();
        assert_eq!(app.reach_for(&i), Reach::Local);
        assert_eq!(app.reach_for(&Item { by_hand: true, ..i }), Reach::Any);
    }

    #[test]
    fn a_blog_added_again_by_hand_does_not_come_back_twice() {
        let (app, blogs) = onboard("twice");
        let store = app.store();
        let url = format!("{}/b6/feed", blogs.base);
        // It was found by its front page, which has another id than its feed.
        let mut sources = store.sources();
        let mut old = sources.remove(sources.iter().position(|s| s.url == url).unwrap());
        store.save_sources(&sources).unwrap();
        (old.id, old.url) = ("d".repeat(16), format!("{}/b6/", blogs.base));
        let dropped = crate::store::Dropped {
            at: now(),
            by: "usage".into(),
            source: old.clone(),
            ..Default::default()
        };
        store.save_dropped(&dropped).unwrap();
        app.call("add_source", &json!({ "url": url })).unwrap();
        wait(&app);
        assert!(store.dropped().is_empty());
        // Also when the row was still on the screen.
        store.save_dropped(&dropped).unwrap();
        app.call("restore_source", &json!({ "id": old.id }))
            .unwrap();
        let same = store
            .sources()
            .iter()
            .filter(|s| s.feed_url == old.feed_url)
            .count();
        assert_eq!((same, store.dropped().len()), (1, 0));
    }

    #[cfg(unix)]
    #[test]
    fn without_a_place_to_note_it_the_run_of_the_day_does_not_start() {
        use std::os::unix::fs::PermissionsExt;
        let (app, blogs) = onboard("readonly");
        let store = app.store();
        store.save_state(&State::default()).unwrap();
        app.set_config(json!({ "voice": false, "daily_time": "00:00" }));
        let db = std::env::temp_dir()
            .join(format!("da-feed-readonly-{}", std::process::id()))
            .join("test.sqlite");
        let mode = |m| fs::set_permissions(&db, fs::Permissions::from_mode(m)).unwrap();
        mode(0o444);
        let asked = blogs.net.asked.load(Ordering::Relaxed);
        for _ in 0..3 {
            app.feed_tick();
            wait(&app);
        }
        assert_eq!(blogs.net.asked.load(Ordering::Relaxed), asked);
        mode(0o644);
        app.feed_tick();
        wait(&app);
        assert_eq!(store.state().last_run_date, Some(today()));
    }

    #[test]
    fn blogs_that_were_found_and_could_not_be_kept_are_an_error() {
        let (app, _blogs) = onboard("follow-full");
        let store = app.store();
        store.save_sources(&[]).unwrap();
        let db = std::env::temp_dir()
            .join(format!("da-feed-follow-full-{}", std::process::id()))
            .join("test.sqlite");
        rusqlite::Connection::open(db)
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER stop BEFORE INSERT ON sources BEGIN SELECT RAISE(ABORT, 'full'); END",
            )
            .unwrap();
        app.call("find_sources", &json!({ "interests": "AI", "auto": true }))
            .unwrap();
        wait(&app);
        assert!(store.sources().is_empty());
        assert_eq!(
            app.call("overview", &json!({})).unwrap()["trouble"],
            "error.storage"
        );
    }

    /// Answers every address on this machine the same way, and is not on the open internet.
    fn next_door(answer: impl Fn(&str, &str) -> (&'static str, String) + Send + 'static) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://localhost:{}", listener.local_addr().unwrap().port());
        let b = base.clone();
        thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                let _ = reader.read_line(&mut first);
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                    line.clear();
                }
                let path = first.split_whitespace().nth(1).unwrap_or("/");
                let (status, body) = answer(&b, path);
                let _ = stream.write_all(
                    format!(
                        "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                );
            }
        });
        base
    }

    fn typed_blog(base: &str) -> Source {
        Source {
            id: "e".repeat(16),
            url: format!("{base}/"),
            feed_url: Some(format!("{base}/feed")),
            kind: "blog".into(),
            title: "Typed".into(),
            added_at: now(),
            ..Default::default()
        }
    }

    /// The run of today is done, so only what is still open goes on.
    fn day_is_done(store: &Store) {
        let state = State {
            last_run_date: Some(today()),
            tried_at: Some(now()),
            ..store.state()
        };
        store.save_state(&state).unwrap();
    }

    fn no_articles(system: &str) -> bool {
        system.starts_with("You translate") || system.starts_with("You turn")
    }

    #[test]
    fn an_answer_from_next_door_does_not_stand_for_the_network() {
        let sign_in = |_: &str, _: &str| {
            (
                "200 OK",
                "<html><p>Sign in to use this network</p></html>".to_string(),
            )
        };
        let wiki = |base: &str, path: &str| {
            let at = Utc::now().to_rfc2822();
            let page = format!(
                "<article><p>{}</p></article>",
                "The notes of the team are here. ".repeat(30)
            );
            let feed = format!(
                r#"<?xml version="1.0"?><rss version="2.0"><channel><title>Wiki</title><item><title>Blog 9 post 1</title><link>{base}/q</link><pubDate>{at}</pubDate></item></channel></rss>"#
            );
            ("200 OK", if path == "/feed" { feed } else { page })
        };
        for (name, base) in [("hotspot", next_door(sign_in)), ("wiki", next_door(wiki))] {
            let (app, blogs) = onboard(name);
            let store = app.store();
            store
                .save_sources(&[store.sources(), vec![typed_blog(&base)]].concat())
                .unwrap();
            let known = |s: &Store| s.listed().len() + s.pool().len();
            let (all, n) = (store.listed(), known(&store));
            blogs.net.set(false);
            daily(&app);
            assert_eq!(
                store.state().trouble.as_deref(),
                Some("error.offline"),
                "{name}"
            );
            // Also when the network goes away after the feeds were read.
            all.iter().take(4).for_each(|i| unmade(&store, i));
            for _ in 0..3 {
                tick_again(&app);
            }
            assert_eq!((waiting(&store), store.listed().len()), (4, LIST), "{name}");
            assert!(known(&store) >= n);
            // Also when it is a sign-in page that comes in the place of the articles.
            if name == "hotspot" {
                let mine: Vec<Item> = all.iter().take(4).cloned().collect();
                let there = |i: &Item| Item {
                    url: format!("{base}/{}", i.id),
                    ..i.clone()
                };
                mine.iter().for_each(|i| unmade(&store, &there(i)));
                tick_again(&app);
                let waits = |i: &Item| store.item(&i.id).is_some_and(|i| i.status == "queued");
                assert!(mine.iter().all(waits));
                mine.iter().for_each(|i| unmade(&store, i));
            }
            blogs.net.set(true);
            daily(&app);
            assert!(store.listed().iter().all(|i| i.status == "ready"), "{name}");
            assert_eq!(store.listed().len(), LIST);
        }
    }

    #[test]
    fn shorts_a_failed_day_did_not_make_are_not_added_to_the_next() {
        for offline in [false, true] {
            let (app, blogs) = app(&format!("failedday{offline}"));
            let store = app.store();
            if offline {
                blogs.net.posts_left.store(0, Ordering::Relaxed);
            } else {
                let b = brain(blogs.base.clone());
                app.set_brain(move |system, input| {
                    if no_articles(system) {
                        Err("no model".into())
                    } else {
                        b(system, input)
                    }
                });
            }
            app.call("find_sources", &json!({ "interests": "x", "auto": true }))
                .unwrap();
            wait(&app);
            // That was yesterday.
            for i in store.listed() {
                let short_day = i.short_day.as_ref().map(|_| days_ago(1));
                store
                    .save_item(&Item {
                        listed_on: Some(days_ago(1)),
                        short_day,
                        ..i
                    })
                    .unwrap();
            }
            app.change_state(|s| s.list_day = Some(days_ago(1)))
                .unwrap();
            blogs.net.posts_left.store(usize::MAX, Ordering::Relaxed);
            blogs.net.set(true);
            app.set_brain(brain(blogs.base.clone()));
            daily(&app);
            assert_eq!(store.with_shorts(99).len(), 10);
            assert_eq!(store.listed().iter().filter(|i| i.short).count(), 10);
            assert!(store.listed().iter().all(|i| i.status == "ready"));
        }
    }

    #[test]
    fn an_article_deleted_before_the_run_of_the_day_leaves_its_shorts_alone() {
        let (app, _blogs) = onboard("morning");
        let store = app.store();
        // The list is of yesterday, and all of its shorts are made.
        for i in store.with_shorts(99) {
            store
                .save_item(&Item {
                    short_day: Some(days_ago(1)),
                    ..i
                })
                .unwrap();
        }
        app.change_state(|s| s.list_day = Some(days_ago(1)))
            .unwrap();
        day_is_done(&store);
        let i = store.listed().into_iter().find(|i| !i.short).unwrap();
        app.call("delete", &json!({ "id": i.id })).unwrap();
        wait(&app);
        assert_eq!(
            (store.listed().len(), store.with_shorts(99).len()),
            (LIST, 10)
        );
        assert_eq!(store.shorts_on(&today()), 0);
    }

    #[test]
    fn sources_that_were_taken_off_are_replaced_also_when_the_search_failed_at_first() {
        for cut_off in [false, true] {
            let (app, blogs) = onboard(&format!("owed{cut_off}"));
            let store = app.store();
            let mut sources = store.sources();
            let gone = sources.remove(3);
            store.save_sources(&sources).unwrap();
            store
                .save_dropped(&Dropped {
                    at: now(),
                    by: "usage".into(),
                    source: Source {
                        id: "f".repeat(16),
                        url: "https://f.dev/".into(),
                        feed_url: None,
                        ..gone
                    },
                    ..Default::default()
                })
                .unwrap();
            let asked = Arc::new(AtomicUsize::new(0));
            let (b, n) = (brain(blogs.base.clone()), asked.clone());
            app.set_brain(move |system, input| {
                if system.starts_with("A reader tells you")
                    && n.fetch_add(1, Ordering::Relaxed) == 0
                {
                    assert!(!cut_off, "the app closed");
                    return Err("no model".into());
                }
                b(system, input)
            });
            daily(&app);
            assert_eq!(store.sources().len(), BLOGS - 1);
            daily(&app);
            assert_eq!(store.sources().len(), BLOGS);
            assert!(store.dropped()[0].replaced);
            daily(&app);
            assert_eq!(asked.load(Ordering::Relaxed), 2);
        }
    }

    #[test]
    fn a_refresh_a_new_blog_and_the_first_list_go_on_when_the_network_is_back() {
        let (app, blogs) = onboard("goeson");
        let store = app.store();
        day_is_done(&store);
        let offline = || store.state().trouble.is_some();
        // A refresh.
        blogs.net.set(false);
        app.call("fetch_now", &json!({})).unwrap();
        wait(&app);
        assert!(offline());
        app.feed_tick();
        assert!(app.doing().is_null(), "not at every tick");
        blogs.net.set(true);
        tick_again(&app);
        assert!(!offline() && store.state().again.is_none());

        // A blog that was added while something was made, when the network went away before its turn.
        let url = format!("{}/b5/feed", blogs.base);
        let mut sources = store.sources();
        let old = sources.remove(sources.iter().position(|s| s.url == url).unwrap());
        store.save_sources(&sources).unwrap();
        store.drop_pool(&old.id).unwrap();
        assert!(
            app.start_feed(Job::step("make"), |_| thread::sleep(Duration::from_millis(
                400
            )))
        );
        app.call("add_source", &json!({ "url": url })).unwrap();
        blogs.net.set(false);
        wait(&app);
        tick_again(&app);
        assert!(offline());
        blogs.net.set(true);
        tick_again(&app);
        assert!(!offline() && store.pool().iter().any(|p| p.source_id == old.id));

        // The first list after the update from a version without one.
        for i in store.listed() {
            store.save_item(&Item { listed: false, ..i }).unwrap();
        }
        store.save_state(&State::default()).unwrap();
        blogs.net.set(false);
        app.feed_tick();
        wait(&app);
        assert!(offline() && store.listed().is_empty());
        blogs.net.set(true);
        tick_again(&app);
        assert_eq!(store.listed().len(), LIST);
    }

    #[test]
    fn an_empty_place_is_filled_also_after_the_app_was_closed() {
        let (app, blogs) = onboard("closed");
        let store = app.store();
        day_is_done(&store);
        assert!(
            app.start_feed(Job::step("make"), |_| thread::sleep(Duration::from_millis(
                400
            )))
        );
        for i in store.listed().iter().take(3) {
            app.call("delete", &json!({ "id": i.id })).unwrap();
        }
        let again = App::test(Path::new(env!("CARGO_MANIFEST_DIR")), &store.root);
        again.set_config(json!({ "voice": false, "daily_time": "23:59" }));
        again.set_brain(brain(blogs.base.clone()));
        again.pick_up();
        again.feed_tick();
        wait(&again);
        assert_eq!(store.listed().len(), LIST);
        wait(&app);
    }

    #[test]
    fn a_list_that_cannot_be_written_leaves_the_one_from_before() {
        let (app, _blogs) = onboard("whole");
        let store = app.store();
        let ids = |s: &Store| -> HashSet<String> { s.listed().into_iter().map(|i| i.id).collect() };
        let (before, pool) = (ids(&store), store.pool().len());
        // One of them was never made, so it is deleted and not moved to the ones from earlier.
        unmade(&store, &store.listed()[0]);
        open(&app, &before.iter().cloned().collect::<Vec<_>>());
        let db = rusqlite::Connection::open(&store.db).unwrap();
        db.execute_batch("CREATE TRIGGER cut BEFORE UPDATE OF used ON posts BEGIN SELECT RAISE(ABORT, 'cut off'); END").unwrap();
        assert!(!app.relist(Keep::Unopened, &today()));
        assert_eq!((ids(&store), store.pool().len()), (before.clone(), pool));
        db.execute_batch("DROP TRIGGER cut").unwrap();
        assert!(app.relist(Keep::Unopened, &today()));
        assert!(ids(&store).is_disjoint(&before));
    }

    #[test]
    fn a_day_whose_list_could_not_be_written_is_not_over() {
        let (app, _blogs) = onboard("unwritten");
        let store = app.store();
        let before = State {
            last_run_date: Some(days_ago(1)),
            ..store.state()
        };
        store.save_state(&before).unwrap();
        open(&app, &[store.listed()[0].id.clone()]);
        let db = rusqlite::Connection::open(&store.db).unwrap();
        db.execute_batch("CREATE TRIGGER cut BEFORE UPDATE OF used ON posts BEGIN SELECT RAISE(ABORT, 'cut off'); END").unwrap();
        daily(&app);
        assert_eq!(store.state().last_run_date, before.last_run_date);
        assert_eq!(
            app.call("overview", &json!({})).unwrap()["trouble"],
            "error.storage"
        );
        db.execute_batch("DROP TRIGGER cut").unwrap();
        daily(&app);
        assert_eq!(
            app.call("overview", &json!({})).unwrap()["trouble"],
            Value::Null
        );
    }

    #[test]
    fn a_place_whose_next_article_could_not_be_written_is_filled_later() {
        let (app, blogs) = onboard("later");
        let store = app.store();
        day_is_done(&store);
        let b2 = |i: &Item| i.url.contains("/b2/");
        let mine: Vec<Item> = store.listed().into_iter().filter(b2).collect();
        assert!(!mine.is_empty());
        mine.iter().for_each(|i| unmade(&store, i));
        blogs.net.refuses.store(2, Ordering::Relaxed);
        let db = rusqlite::Connection::open(&store.db).unwrap();
        db.execute_batch("CREATE TRIGGER cut BEFORE UPDATE OF used ON posts BEGIN SELECT RAISE(ABORT, 'cut off'); END").unwrap();
        tick_again(&app);
        assert_eq!(store.listed().len(), LIST - mine.len());
        db.execute_batch("DROP TRIGGER cut").unwrap();
        tick_again(&app);
        assert_eq!(store.listed().len(), LIST);
    }

    #[test]
    fn a_page_that_ends_the_plugin_is_not_opened_at_every_start() {
        let (app, _blogs) = onboard("ends");
        let store = app.store();
        let i = store.listed().remove(0);
        for n in 1..=TRIES {
            unmade(
                &store,
                &Item {
                    tries: n - 1,
                    ..i.clone()
                },
            );
            let working = Item {
                status: "working".into(),
                ..store.item(&i.id).unwrap()
            };
            store.save_item(&working).unwrap();
            app.pick_up();
            let i = store.item(&i.id).unwrap();
            let status = if n < TRIES { "queued" } else { "failed" };
            assert_eq!((i.status.as_str(), i.tries), (status, n));
        }
    }

    #[test]
    fn the_text_of_the_feed_is_kept_until_the_article_is_made() {
        let (app, blogs) = onboard("feedtext");
        let store = app.store();
        let b2 = store
            .sources()
            .iter()
            .find(|s| s.url.contains("/b2/"))
            .unwrap()
            .id
            .clone();
        let i = store
            .listed()
            .into_iter()
            .find(|i| i.source_id == b2)
            .unwrap();
        // The page turns readers away, and the feed carries the whole post.
        blogs.net.refuses.store(2, Ordering::Relaxed);
        let text = "The whole post is in the feed and the page is closed. ".repeat(20);
        rusqlite::Connection::open(&store.db)
            .unwrap()
            .execute("UPDATE posts SET text = ?2 WHERE id = ?1", [&i.id, &text])
            .unwrap();
        unmade(&store, &i);
        app.set_brain(|_, _| Err("no model".into()));
        tick_again(&app);
        assert_eq!(store.item(&i.id).unwrap().status, "failed");
        app.set_brain(brain(blogs.base.clone()));
        unmade(&store, &i);
        tick_again(&app);
        assert!(store.item(&i.id).unwrap().readable());
        assert!(store.post(&i.id).unwrap().text.is_none());
    }

    #[test]
    fn what_was_opened_after_midnight_stays_when_a_blog_added_before_it_is_read() {
        let (app, _blogs) = onboard("opened");
        let store = app.store();
        let ids: Vec<String> = store
            .listed()
            .iter()
            .take(4)
            .map(|i| i.id.clone())
            .collect();
        open(&app, &ids);
        app.relist(Keep::Today, &days_ago(1));
        assert!(ids.iter().all(|id| store.item(id).unwrap().listed));
    }

    #[test]
    fn an_article_that_went_wrong_does_not_use_up_a_short() {
        let (app, blogs) = onboard("slot");
        let store = app.store();
        let url = format!("{}/b1/p0", blogs.base);
        let source = Source {
            id: url_id(&url),
            url,
            kind: "article".into(),
            title: "By hand".into(),
            ..Default::default()
        };
        app.add_article(&source).unwrap();
        wait(&app);
        assert_eq!(
            store.item(&source.id).unwrap().error.as_deref(),
            Some("error.too_short")
        );
        let tomorrow = days_ago(-1);
        let next = Run {
            find: None,
            daily: true,
            keep: Keep::Unopened,
        };
        app.run(next, &tomorrow);
        let given: Vec<Item> = store
            .listed()
            .into_iter()
            .filter(|i| i.short_day.as_ref() == Some(&tomorrow))
            .collect();
        assert_eq!(given.len(), 10);
        assert!(given.iter().all(|i| !i.scenes.is_empty()));

        // The same when it was still waiting as it got the short.
        let i = given.into_iter().next().unwrap();
        unmade(
            &store,
            &Item {
                by_hand: true,
                url: format!("{}/b0/p0", blogs.base),
                ..i.clone()
            },
        );
        app.make_all(&tomorrow);
        let x = store.item(&i.id).unwrap();
        assert_eq!((x.status.as_str(), x.short), ("failed", false));
        let made = store
            .listed()
            .iter()
            .filter(|i| i.short_day.as_ref() == Some(&tomorrow) && !i.scenes.is_empty())
            .count();
        assert_eq!(made, 10);
        assert_eq!(store.listed().len(), LIST);
    }

    #[test]
    fn a_server_that_was_busy_once_is_asked_again() {
        let (app, _blogs) = onboard("busyonce");
        let store = app.store();
        let hits = AtomicUsize::new(0);
        let base = next_door(move |_, _| {
            if hits.fetch_add(1, Ordering::Relaxed) == 0 {
                return ("503 Service Unavailable", String::new());
            }
            (
                "200 OK",
                format!(
                    "<article><p>{}</p></article>",
                    "The page is back with its text. ".repeat(30)
                ),
            )
        });
        let i = store.listed().remove(0);
        unmade(
            &store,
            &Item {
                url: format!("{base}/post"),
                ..i.clone()
            },
        );
        tick_again(&app);
        assert!(store.item(&i.id).unwrap().readable());
    }
}
