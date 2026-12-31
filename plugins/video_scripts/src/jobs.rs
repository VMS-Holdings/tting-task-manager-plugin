//! Writing a script takes minutes, so it runs apart from the call that starts it: two scripts at once, the others in line.
//! What is written so far is saved section by section. The row in `jobs` says how far it is, and `Desk` which threads may still write.
use crate::common::{self, EXTRA, http};
use crate::count::{self, Section};
use crate::scripts::{self, Script};
use crate::sources;
use crate::{ai, talk, texts};
use plugin_kit::rpc::{Fault, Out, Rpc, lock, user};
use plugin_kit::rusqlite::{Connection, params};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db, now_ms};
use std::collections::{HashMap, HashSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

const AT_ONCE: usize = 2;
/// Wikipedia pages a script gets while it is written.
const FOUND: usize = 3;
/// Letters of the section before that the next one is given.
const BEFORE: usize = 800;
/// A section this many percent off its goal is fitted once.
const OFF: i64 = 25;
const ALL: &[&str] = &["read", "search", "outline", "hook", "write", "hold", "voice", "check"];
/// The word a thread stops with when its work was called off.
const CALLED_OFF: &str = "called off";

fn called_off() -> Fault {
    user(CALLED_OFF)
}

#[derive(Default)]
struct Line {
    /// Script → the run that may write it. A run that is not here any more was called off, and what it still brings is dropped.
    live: HashMap<i64, u64>,
    waiting: VecDeque<(i64, u64)>,
    runs: u64,
}

#[derive(Default)]
pub struct Desk {
    line: Mutex<Line>,
    app: OnceLock<Arc<App>>,
    swept: AtomicBool,
    hooks: Mutex<HashSet<i64>>,
}

#[derive(Debug, Clone, Default)]
struct Job {
    kind: String,
    state: String,
    research: bool,
    fresh: bool,
    steps: Vec<(String, String)>,
    parts: Vec<Section>,
    sections: i64,
    sections_done: i64,
    started: i64,
    ended: Option<i64>,
}

impl Job {
    fn new(kind: &str, asked: &Value) -> Self {
        let steps: &[&str] = match kind {
            "draft" => &["write", "check"],
            "voice" => &["voice"],
            _ => ALL,
        };
        let steps = steps.iter().map(|s| (s.to_string(), "left".to_string())).collect();
        let yes = |key: &str, usual: bool| asked[key].as_bool().unwrap_or(usual);
        Job { kind: kind.into(), state: "waiting".into(), research: yes("research", true), fresh: yes("fresh", false), steps, started: now_ms(), ..Job::default() }
    }

    fn load(c: &Connection, script: i64) -> Out<Option<Job>> {
        let row = db::one(c, "SELECT kind, state, asked, steps, parts, sections, sections_done, started, ended FROM jobs WHERE script = ?1", [script], |r| {
            let list = |v: Value| v.as_array().cloned().unwrap_or_default();
            let word = |v: &Value| v.as_str().unwrap_or_default().to_string();
            let asked = common::from_json(r, 2)?;
            Ok(Job {
                kind: r.get(0)?,
                state: r.get(1)?,
                research: asked["research"] == true,
                fresh: asked["fresh"] == true,
                steps: list(common::from_json(r, 3)?).iter().map(|s| (word(&s["step"]), word(&s["state"]))).collect(),
                parts: list(common::from_json(r, 4)?).iter().map(|s| Section { title: word(&s["title"]), body: word(&s["body"]) }).collect(),
                sections: r.get(5)?,
                sections_done: r.get(6)?,
                started: r.get(7)?,
                ended: r.get(8)?,
            })
        })?;
        Ok(row)
    }

    fn save(&self, c: &Connection, script: i64) -> Out<()> {
        let steps: Vec<Value> = self.steps.iter().map(|(step, state)| json!({ "step": step, "state": state })).collect();
        let parts: Vec<Value> = self.parts.iter().map(|s| json!({ "title": s.title, "body": s.body })).collect();
        let asked = json!({ "research": self.research, "fresh": self.fresh });
        c.execute(
            "INSERT OR REPLACE INTO jobs (script, kind, state, asked, steps, parts, sections, sections_done, started, ended) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![script, self.kind, self.state, asked.to_string(), json!(steps).to_string(), json!(parts).to_string(), self.sections, self.sections_done, self.started, self.ended],
        )?;
        Ok(db::bump(c)?)
    }

    fn active(&self) -> bool {
        self.state == "running" || self.state == "waiting"
    }

    fn mark(&mut self, step: &str, state: &str) {
        for s in self.steps.iter_mut().filter(|s| s.0 == step) {
            s.1 = state.into();
        }
    }

    /// 100 only once everything is saved.
    fn percent(&self) -> i64 {
        if self.state == "done" {
            return 100;
        }
        let over = self.steps.iter().filter(|s| s.1 == "done" || s.1 == "skipped").count() as i64;
        let by_section = if self.kind == "voice" { "voice" } else { "write" };
        let written = if self.steps.iter().any(|s| s.0 == by_section && s.1 != "done") { self.sections_done } else { 0 };
        let percent = if self.steps.len() == ALL.len() {
            count::percent(over, written, self.sections)
        } else {
            let all = self.sections.max(1);
            (over * all + written) * 100 / (self.steps.len().max(1) as i64 * all)
        };
        percent.clamp(0, 99)
    }

    fn json(&self, app: &App) -> Value {
        let step = ["now", "failed", "left"].iter().find_map(|state| self.steps.iter().find(|s| s.1 == *state)).map(|s| &s.0);
        let elapsed = (self.ended.unwrap_or_else(now_ms) - self.started).max(0) / 1_000;
        let steps: Vec<Value> = self.steps.iter().map(|(step, state)| json!({ "step": step, "state": state })).collect();
        let parts: Vec<String> = self.parts.iter().map(|s| count::join(std::slice::from_ref(s))).collect();
        json!({ "kind": self.kind, "state": self.state, "percent": self.percent(), "step": step, "steps": steps, "sections": self.sections, "sections_done": self.sections_done,
            "elapsed": elapsed, "elapsed_text": common::time(app, elapsed), "parts": parts })
    }

    fn put(&mut self, at: usize, section: Section) {
        self.parts.truncate(self.parts.len().max(at));
        match self.parts.get_mut(at) {
            Some(part) => *part = section,
            None => self.parts.push(section),
        }
    }
}

/// Where a script is being written, for a list.
pub fn brief(c: &Connection, script: i64) -> Out<Option<Value>> {
    Ok(Job::load(c, script)?.filter(|j| j.state != "done").map(|j| json!({ "state": j.state, "kind": j.kind, "percent": j.percent() })))
}

pub fn shown(app: &App, c: &Connection, script: i64) -> Rpc {
    Ok(Job::load(c, script)?.map_or(Value::Null, |j| j.json(app)))
}

pub fn get(app: &App, c: &Connection, script: i64) -> Rpc {
    scripts::load(c, script)?;
    Ok(json!({ "job": shown(app, c, script)? }))
}

/// What is written becomes a version, unless that is the text already.
fn keep_text(c: &Connection, script: i64, job: &Job) -> Out<()> {
    let text = count::join(&job.parts);
    if text.trim().is_empty() || texts::top(c, script, "script")?.text == text {
        return Ok(());
    }
    texts::push(c, script, "script", &text, if job.kind == "voice" { "voiced" } else { "made" }, None).map(|_| ())
}

/// Ends a job before its end. What is written stays.
fn leave(c: &Connection, script: i64, state: &str) -> Out<()> {
    let Some(mut job) = Job::load(c, script)?.filter(Job::active) else { return Ok(()) };
    keep_text(c, script, &job)?;
    for step in job.steps.iter_mut().filter(|s| s.1 == "now") {
        step.1 = if state == "failed" { "failed" } else { "left" }.into();
    }
    (job.state, job.ended) = (state.into(), Some(now_ms()));
    job.save(c, script)
}

impl Desk {
    /// Whether the app is there: outside it nobody has a model.
    pub fn in_app(&self) -> bool {
        self.app.get().is_some()
    }

    fn mine(&self, script: i64, run: u64) -> bool {
        lock(&self.line).live.get(&script) == Some(&run)
    }

    /// Calls off whatever writes this script, before the script or its job is changed.
    pub fn forget(&self, script: i64) {
        let mut line = lock(&self.line);
        line.live.remove(&script);
        line.waiting.retain(|w| w.0 != script);
    }

    /// After every activate. Jobs no thread works on are from a process that ended.
    pub fn open(self: &Arc<Self>, app: &Arc<App>) -> Out<()> {
        let _ = self.app.set(app.clone());
        let known: HashSet<i64> = {
            let line = lock(&self.line);
            line.live.keys().copied().chain(line.waiting.iter().map(|w| w.0)).collect()
        };
        app.write(|c| {
            for script in db::all(c, "SELECT script FROM jobs WHERE state IN ('waiting', 'running')", [], |r| r.get::<_, i64>(0))? {
                if !known.contains(&script) {
                    leave(c, script, "stopped")?;
                }
            }
            if !self.swept.swap(true, Ordering::Relaxed) {
                sources::sweep(c)?;
            }
            Ok(Value::Null)
        })?;
        self.next();
        Ok(())
    }

    fn enqueue(self: &Arc<Self>, script: i64) {
        {
            let mut line = lock(&self.line);
            line.runs += 1;
            let run = line.runs;
            line.waiting.push_back((script, run));
        }
        self.next();
    }

    /// Starts those in line while there is room. A thread begins with a write, so it waits for the transaction that put it in line.
    fn next(self: &Arc<Self>) {
        let Some(app) = self.app.get() else { return };
        loop {
            let (script, run) = {
                let mut line = lock(&self.line);
                if line.live.len() >= AT_ONCE {
                    return;
                }
                let Some((script, run)) = line.waiting.pop_front() else { return };
                line.live.insert(script, run);
                (script, run)
            };
            let (desk, app) = (self.clone(), app.clone());
            thread::spawn(move || {
                desk.work(&app, script, run);
                {
                    let mut line = lock(&desk.line);
                    if line.live.get(&script) == Some(&run) {
                        line.live.remove(&script);
                    }
                }
                desk.next();
            });
        }
    }

    fn work(&self, app: &App, script: i64, run: u64) {
        let hand = Hand { desk: self, app, script, run };
        let end = catch_unwind(AssertUnwindSafe(|| hand.write())).unwrap_or_else(|_| Err(user("error.failed")));
        let end = match end {
            Err(e) if e.1 == CALLED_OFF => return,
            Err(e) => {
                eprintln!("script {script} is not written to its end: {}", e.1);
                hand.save(|c| leave(c, script, "failed")).map(|()| "notice.failed")
            }
            Ok(()) => Ok("notice.done"),
        };
        let title = app.db().and_then(|c| Ok(scripts::load(&c, script)?.title));
        match (end, title) {
            (Ok(key), Ok(title)) => app.host.notify(key, json!({ "title": title })),
            (Err(e), _) | (_, Err(e)) if e.1 != CALLED_OFF => eprintln!("the end of script {script} is not told: {}", e.1),
            _ => {}
        }
    }

    /// Puts a script in line. The answer does not wait for it.
    pub fn start(self: &Arc<Self>, c: &Connection, args: &Value) -> Out<()> {
        if !self.in_app() {
            return Err(user("error.no_ai"));
        }
        let script = common::id(args, "script")?;
        let kind = common::one_of(args, "kind", &["all", "draft", "voice"])?;
        scripts::load(c, script)?;
        texts::unlocked(c, script)?;
        if let Some(needed) = [("draft", "outline", "error.no_outline"), ("voice", "script", "error.no_text")].iter().find(|n| n.0 == kind)
            && texts::top(c, script, needed.1)?.text.trim().is_empty()
        {
            return Err(user(needed.2));
        }
        if !args["extra"].is_null() {
            c.execute("UPDATE scripts SET extra = ?2 WHERE id = ?1", (script, common::raw(args, "extra", EXTRA)?))?;
        }
        common::touch(c, "scripts", script)?;
        Job::new(kind, args).save(c, script)?;
        self.enqueue(script);
        Ok(())
    }

    /// Goes on with the first step that did not come to its end.
    pub fn resume(self: &Arc<Self>, c: &Connection, script: i64) -> Out<()> {
        if !self.in_app() {
            return Err(user("error.no_ai"));
        }
        scripts::load(c, script)?;
        texts::unlocked(c, script)?;
        let mut job = Job::load(c, script)?.filter(|j| j.state != "done").ok_or_else(|| user("error.gone"))?;
        for step in job.steps.iter_mut().filter(|s| s.1 == "failed") {
            step.1 = "left".into();
        }
        // The person may have corrected what was written so far.
        let now = count::sections(&texts::top(c, script, "script")?.text);
        if now.len() == job.parts.len() && now.iter().zip(&job.parts).all(|(a, b)| a.title == b.title) {
            job.parts = now;
        } else if job.kind == "voice" {
            (job.parts, job.sections_done) = (vec![], 0);
        }
        job.started = now_ms() - (job.ended.unwrap_or(job.started) - job.started).max(0);
        (job.state, job.ended) = ("waiting".into(), None);
        job.save(c, script)?;
        self.enqueue(script);
        Ok(())
    }

    /// Stops the writing and keeps what is there. A job that is over is put away.
    pub fn stop(self: &Arc<Self>, c: &Connection, script: i64) -> Out<()> {
        scripts::load(c, script)?;
        self.forget(script);
        if Job::load(c, script)?.is_some_and(|j| j.active()) {
            leave(c, script, "stopped")?;
        } else {
            c.execute("DELETE FROM jobs WHERE script = ?1", [script])?;
            db::bump(c)?;
        }
        self.next();
        Ok(())
    }

    pub fn hooks_making(&self, script: i64) -> bool {
        lock(&self.hooks).contains(&script)
    }

    pub fn make_hooks(&self, app: &App, args: &Value) -> Rpc {
        let script = common::id(args, "script")?;
        lock(&self.hooks).insert(script);
        let made = talk::make_hooks(app, args);
        lock(&self.hooks).remove(&script);
        made
    }
}

#[derive(PartialEq)]
enum End {
    Done,
    Skipped,
}

/// One run at one script.
struct Hand<'a> {
    desk: &'a Desk,
    app: &'a App,
    script: i64,
    run: u64,
}

impl Hand<'_> {
    /// Every write of a run goes through here: once it was called off, nothing of it is saved.
    fn save(&self, work: impl FnOnce(&Connection) -> Out<()>) -> Out<()> {
        self.app.write(|c| {
            if !self.desk.mine(self.script, self.run) {
                return Err(called_off());
            }
            work(c).map(|()| Value::Null)
        })?;
        Ok(())
    }

    fn still(&self) -> Out<()> {
        if self.desk.mine(self.script, self.run) { Ok(()) } else { Err(called_off()) }
    }

    fn told(&self) -> Out<(Script, ai::Brief)> {
        self.still()?;
        let c = self.app.db()?;
        let s = scripts::load(&c, self.script)?;
        let brief = scripts::told(self.app, &c, &s)?;
        Ok((s, brief))
    }

    fn outline(&self) -> Out<texts::Version> {
        texts::top(&self.app.db()?, self.script, "outline")
    }

    fn write(&self) -> Out<()> {
        let mut job = Job::default();
        self.save(|c| {
            job = Job::load(c, self.script)?.filter(|j| j.state == "waiting").ok_or_else(called_off)?;
            job.state = "running".into();
            job.save(c, self.script)
        })?;
        for step in job.steps.clone().into_iter().filter(|s| s.1 != "done" && s.1 != "skipped").map(|s| s.0) {
            job.mark(&step, "now");
            self.save(|c| job.save(c, self.script))?;
            let end = match step.as_str() {
                "read" => self.read(),
                "search" => self.search(&job),
                "outline" => self.plan(&job),
                "hook" => self.hook(&mut job),
                "write" => self.sections(&mut job),
                "hold" => self.rework(&mut job, true),
                "voice" => self.rework(&mut job, false),
                _ => self.fit(&mut job),
            }?;
            job.mark(&step, if end == End::Done { "done" } else { "skipped" });
            self.save(|c| job.save(c, self.script))?;
        }
        self.save(|c| {
            keep_text(c, self.script, &job)?;
            if job.steps.iter().any(|s| s.1 == "skipped") {
                (job.state, job.ended) = ("done".into(), Some(now_ms()));
                job.save(c, self.script)
            } else {
                c.execute("DELETE FROM jobs WHERE script = ?1", [self.script])?;
                Ok(db::bump(c)?)
            }
        })
    }

    fn read(&self) -> Out<End> {
        let c = self.app.db()?;
        if sources::attached(&c, self.script)?.is_empty() {
            return Ok(End::Skipped);
        }
        for id in sources::unsifted(&c, self.script)? {
            self.still()?;
            match sources::sift(self.app, id) {
                Err(e) if e.1 != "error.gone" => return Err(e),
                _ => {}
            }
        }
        Ok(End::Done)
    }

    fn search(&self, job: &Job) -> Out<End> {
        if !job.research {
            return Ok(End::Skipped);
        }
        let (s, brief) = self.told()?;
        let Ok(words) = ai::search_words(self.app, &brief) else { return Ok(End::Skipped) };
        self.still()?;
        let Ok(found) = sources::look_up(&s.language, &words) else { return Ok(End::Skipped) };
        let mut added = 0;
        self.save(|c| {
            let there: Vec<Value> = sources::attached(c, self.script)?;
            let new = found.iter().filter(|p| http(&p.url) && !p.summary.trim().is_empty() && there.iter().all(|s| s["url"] != p.url));
            // One for each of the words first, so that three pages about the first one do not take all the room.
            let mut asked = HashSet::new();
            let (mut first, more): (Vec<_>, Vec<_>) = new.partition(|p| asked.insert(p.words.clone()));
            first.extend(more);
            for page in first.into_iter().take(FOUND) {
                sources::insert(self.app, c, &json!({ "script": self.script }), &sources::wiki(page))?;
                added += 1;
            }
            Ok(())
        })
        .or_else(|e| if e.1 == "error.sources_full" { added = 0; Ok(()) } else { Err(e) })?;
        Ok(if added > 0 { End::Done } else { End::Skipped })
    }

    fn plan(&self, job: &Job) -> Out<End> {
        if job.fresh || self.outline()?.text.trim().is_empty() {
            let (text, shares) = ai::outline(self.app, &self.told()?.1)?;
            self.save(|c| talk::keep_outline(c, self.script, &text, shares))?;
        }
        Ok(End::Done)
    }

    fn hook(&self, job: &mut Job) -> Out<End> {
        let (_, brief) = self.told()?;
        let outline = self.outline()?.text;
        let Ok(hooks) = ai::hooks(self.app, &brief, &outline) else { return Ok(End::Skipped) };
        let Some(first) = hooks.first().map(|h| h.1.clone()) else { return Ok(End::Skipped) };
        let sections = count::sections(&outline);
        // An outline without sections is written as one piece, and a beginning alone is no script.
        let begins = sections.len() > 1;
        if begins {
            job.put(0, Section { title: sections[0].title.clone(), body: first });
            (job.sections, job.sections_done) = (sections.len() as i64, 1);
        }
        self.save(|c| {
            talk::keep_hooks(c, self.script, &hooks, begins)?;
            job.save(c, self.script)
        })?;
        Ok(End::Done)
    }

    /// The sections of the outline and how long each is meant to be.
    fn goals(&self, s: &Script) -> Out<Vec<(String, i64)>> {
        let shares = texts::shares(&self.outline()?);
        let goals = count::split(count::target(s.length, &s.language), &shares.iter().map(|s| s.1).collect::<Vec<_>>());
        Ok(shares.into_iter().map(|s| s.0).zip(goals).collect())
    }

    fn sections(&self, job: &mut Job) -> Out<End> {
        let (s, brief) = self.told()?;
        let outline = self.outline()?.text;
        let goals = self.goals(&s)?;
        if goals.is_empty() {
            return Err(user("error.no_outline"));
        }
        let kept = job.parts.iter().zip(&goals).take_while(|(part, goal)| part.title == goal.0 && !part.body.trim().is_empty()).count();
        job.parts.truncate(kept);
        (job.sections, job.sections_done) = (goals.len() as i64, kept as i64);
        for (n, (title, goal)) in goals.into_iter().enumerate().skip(kept) {
            self.still()?;
            let before = job.parts.last().map(|p| tail(&p.body)).unwrap_or_default();
            let body = ai::section(self.app, &brief, &outline, n, goal, &before)?;
            job.put(n, Section { title, body: body.trim().to_string() });
            job.sections_done = n as i64 + 1;
            self.save(|c| job.save(c, self.script))?;
        }
        Ok(End::Done)
    }

    /// Works every section over.
    fn rework(&self, job: &mut Job, hold: bool) -> Out<End> {
        let (_, brief) = self.told()?;
        let alone = job.kind == "voice";
        if alone && job.parts.is_empty() {
            job.parts = count::sections(&texts::top(&self.app.db()?, self.script, "script")?.text);
            job.sections = job.parts.len() as i64;
        }
        let from = if alone { job.sections_done as usize } else { 0 };
        for n in from..job.parts.len() {
            self.still()?;
            let part = job.parts[n].clone();
            let made = if part.body.trim().is_empty() {
                Ok(part.body.clone())
            } else if hold {
                let after = job.parts.get(n + 1).map(|p| common::clip(&p.body, BEFORE)).unwrap_or_default();
                ai::hold(self.app, &brief, &part.title, &part.body, &after)
            } else {
                let before = n.checked_sub(1).map(|n| tail(&job.parts[n].body)).unwrap_or_default();
                ai::polish(self.app, &brief, &part.title, &part.body, &before)
            };
            match made {
                Ok(made) => job.parts[n].body = made,
                Err(e) if alone => return Err(e),
                Err(_) => return Ok(End::Skipped),
            }
            if alone {
                job.sections_done = n as i64 + 1;
            }
            self.save(|c| job.save(c, self.script))?;
        }
        Ok(End::Done)
    }

    /// Fits each section that is far off its goal, once.
    fn fit(&self, job: &mut Job) -> Out<End> {
        let (s, brief) = self.told()?;
        for (n, (_, goal)) in self.goals(&s)?.into_iter().enumerate().take(job.parts.len()) {
            let part = job.parts[n].clone();
            if (count::count(&part.body, &s.language) - goal).abs() * 100 <= goal * OFF {
                continue;
            }
            self.still()?;
            // Without an answer the length stays as it is, and the person sees it.
            let Ok(made) = ai::fit(self.app, &brief, &part.title, &part.body, goal) else { break };
            job.parts[n].body = made;
            self.save(|c| job.save(c, self.script))?;
        }
        Ok(End::Done)
    }
}

fn tail(text: &str) -> String {
    let skip = common::letters(text).saturating_sub(BEFORE);
    text.chars().skip(skip).collect()
}
