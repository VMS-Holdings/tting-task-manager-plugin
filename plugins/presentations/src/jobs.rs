//! Work that takes longer than a call: it runs on a thread of its own, says how far it is, and ends when the person stops it.
use crate::cx::{Cx, State};
use plugin_kit::App;
use plugin_kit::rpc::{Fault, Out, lock, user};
use plugin_kit::serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const KEPT: usize = 60;
/// A job the screen asked about this lately is being watched.
const WATCHED: Duration = Duration::from_secs(5);
const LONG: Duration = Duration::from_secs(10);

pub struct Job {
    pub key: String,
    state: Mutex<(&'static str, String, Value)>,
    done: AtomicUsize,
    total: usize,
    stop: AtomicBool,
    began: Instant,
    seen: Mutex<Option<Instant>>,
    /// Slides whose picture is still to come.
    pictures: Mutex<Vec<i64>>,
    turn: u64,
}

impl Job {
    pub fn stopped(&self) -> bool {
        self.stop.load(Relaxed)
    }
    pub fn step(&self, done: usize) {
        self.done.store(done, Relaxed);
    }
    pub fn await_pictures(&self, slides: Vec<i64>) {
        *lock(&self.pictures) = slides;
    }
    pub fn picture_done(&self, slide: i64) {
        lock(&self.pictures).retain(|s| *s != slide);
    }
    fn running(&self) -> bool {
        lock(&self.state).0 == "running"
    }
    fn end(&self, state: &'static str, error: &str, result: Value) {
        let mut s = lock(&self.state);
        if s.0 == "running" {
            *s = (state, error.into(), result);
        }
    }
    pub fn json(&self) -> Value {
        let (state, error, result) = lock(&self.state).clone();
        let error = if error.is_empty() { Value::Null } else { json!(error) };
        json!({ "key": self.key, "kind": self.key.split(':').next(), "state": state, "done": self.done.load(Relaxed), "total": self.total, "error": error, "result": result, "pictures": *lock(&self.pictures) })
    }
}

/// What a job leaves behind: its result, and the notice for a person who has looked away.
pub struct End {
    pub result: Value,
    pub notice: Option<(&'static str, Value)>,
}
impl From<Value> for End {
    fn from(result: Value) -> Self {
        End { result, notice: None }
    }
}

#[derive(Default)]
pub struct Jobs {
    all: Mutex<HashMap<String, Arc<Job>>>,
    turn: AtomicU64,
}

/// Jobs that write the same slides do not run together.
fn clash(a: &str, b: &str) -> bool {
    let whole = |k: &str| k.strip_prefix("make:").or(k.strip_prefix("ask:")).map(String::from);
    a == b || whole(a).is_some_and(|a| Some(a) == whole(b))
}

impl Jobs {
    pub fn next(&self) -> u64 {
        self.turn.fetch_add(1, Relaxed) + 1
    }

    pub fn find(&self, key: &str) -> Option<Arc<Job>> {
        lock(&self.all).get(key).cloned()
    }

    /// For the screen, which is looking.
    pub fn watch(&self, key: &str) -> Option<Arc<Job>> {
        let job = self.find(key)?;
        *lock(&job.seen) = Some(Instant::now());
        Some(job)
    }

    pub fn running(&self, key: &str) -> Option<Arc<Job>> {
        self.find(key).filter(|j| j.running())
    }

    pub fn all(&self) -> Vec<Arc<Job>> {
        let mut all: Vec<Arc<Job>> = lock(&self.all).values().cloned().collect();
        all.sort_by_key(|j| std::cmp::Reverse(j.turn));
        all
    }

    /// Whether a job that writes the same slides is running.
    pub fn busy(&self, key: &str) -> bool {
        lock(&self.all).values().any(|j| j.running() && clash(&j.key, key))
    }

    /// The person sees it stopped at once. An answer that still comes is thrown away.
    pub fn stop(&self, key: &str) -> Option<Arc<Job>> {
        let job = self.find(key)?;
        job.stop.store(true, Relaxed);
        job.end("stopped", "", Value::Null);
        Some(job)
    }

    fn add(&self, key: &str, total: usize) -> Out<Arc<Job>> {
        let turn = self.next();
        let mut all = lock(&self.all);
        if all.values().any(|j| j.running() && clash(&j.key, key)) {
            return Err(user("error.busy"));
        }
        let job = Arc::new(Job { key: key.into(), state: Mutex::new(("running", String::new(), Value::Null)), done: AtomicUsize::new(0), total, stop: AtomicBool::new(false), began: Instant::now(), seen: Mutex::new(None), pictures: Mutex::default(), turn });
        all.insert(key.into(), job.clone());
        if all.len() > KEPT {
            let old = all.values().filter(|j| !j.running()).min_by_key(|j| j.turn).map(|j| j.key.clone());
            old.and_then(|k| all.remove(&k));
        }
        Ok(job)
    }
}

fn run(app: &App, state: &Arc<State>, job: &Job, work: impl FnOnce(&App, &Cx, &Job) -> Out<End>) {
    let cx = Cx::new(app, state);
    let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(app, &cx, job))).unwrap_or_else(|_| Err(user("error.failed")));
    match end {
        Ok(end) => {
            let quiet = job.stopped();
            job.end("done", "", end.result);
            let watched = lock(&job.seen).is_some_and(|t| t.elapsed() < WATCHED);
            if let Some((key, vars)) = end.notice.filter(|_| !quiet && !watched && job.began.elapsed() > LONG) {
                app.host.notify(key, vars);
            }
        }
        Err(Fault(_, error)) => job.end("failed", &error, Value::Null),
    }
}

/// Starts a job. Outside the app nothing keeps the process, so there the work is done before the answer.
pub fn start(cx: &Cx, here: Option<&App>, key: &str, total: usize, work: impl FnOnce(&App, &Cx, &Job) -> Out<End> + Send + 'static) -> Out<Arc<Job>> {
    let me = cx.state.me();
    if me.is_none() && here.is_none() {
        return Err(user("error.only_in_app"));
    }
    let job = cx.state.jobs.add(key, total)?;
    match (me, here) {
        (Some(app), _) => {
            let (state, job) = (cx.state.clone(), job.clone());
            thread::spawn(move || {
                // The call that started this may still be writing: wait until what it wrote is there.
                let _ = app.write(|_| Ok(Value::Null));
                run(&app, &state, &job, work);
            });
        }
        (None, Some(app)) => run(app, &cx.state, &job, work),
        _ => {}
    }
    Ok(job)
}
