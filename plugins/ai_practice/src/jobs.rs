//! Work of the model behind the screen. One job per thing it works on, three tries, and an answer that comes after the person
//! stopped it, did it by hand or removed the thing is thrown away: its `turn` is no longer the one in the table.
use crate::app::{App, Cx};
use crate::db::{self, one};
use crate::rpc::Out;
use crate::{helper, practice, task, topics};
use serde_json::Value;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const TRIES: usize = 3;
const SLOW_MS: i64 = 15_000;

/// What the model is asked, and how long one try may take.
pub struct Ask {
    pub system: String,
    pub input: Value,
    pub schema: Value,
    pub secs: u64,
}

/// Checks an answer and keeps it. Nothing is kept when it says no, and the model is asked again.
pub type Take = Box<dyn Fn(&Cx, &Value) -> Out<()> + Send>;

pub struct Job {
    pub what: String,
    pub state: String,
    pub slow: bool,
}

impl Job {
    pub fn running(&self) -> bool {
        self.state == "run"
    }
}

pub fn of(x: &Cx, key: &str) -> Out<Option<Job>> {
    let row = |r: &rusqlite::Row<'_>| Ok(Job { what: r.get(0)?, state: r.get(1)?, slow: x.now - r.get::<_, i64>(2)? > SLOW_MS });
    Ok(one(x.c, "SELECT what, state, at FROM jobs WHERE key = ?1", [key], row)?)
}

pub fn running(x: &Cx, key: &str) -> Out<bool> {
    Ok(of(x, key)?.is_some_and(|j| j.running()))
}

/// Whether any job whose key begins with `start` is running.
pub fn any_running(x: &Cx, start: &str) -> Out<bool> {
    Ok(db::count(x.c, "SELECT count(*) FROM jobs WHERE state = 'run' AND substr(key, 1, length(?1)) = ?1", [start])? > 0)
}

pub fn forget(x: &Cx, key: &str) -> Out<()> {
    x.c.execute("DELETE FROM jobs WHERE key = ?1", [key])?;
    Ok(())
}

fn put(x: &Cx, key: &str, what: &str, state: &str) -> Out<i64> {
    let turn = db::setting(x.c, "turn")?.as_i64().unwrap_or(0) + 1;
    db::put_setting(x.c, "turn", &turn.into())?;
    x.c.execute("INSERT OR REPLACE INTO jobs (key, what, state, turn, at) VALUES (?1, ?2, ?3, ?4, ?5)", (key, what, state, turn, x.now))?;
    Ok(turn)
}

/// Starts a job once the transaction of `x` is kept. A job that is already running for the same key goes on instead.
pub fn start(x: &Cx, key: &str, what: &str, ask: Ask, take: Take) -> Out<()> {
    if running(x, key)? {
        return Ok(());
    }
    // Outside the app no model answers. The app offers to do it again.
    if !x.app.host.can_ask() {
        return put(x, key, what, "cut").map(|_| ());
    }
    let turn = put(x, key, what, "run")?;
    let (app, key) = (x.app.clone(), key.to_string());
    x.after.borrow_mut().push(Box::new(move || {
        thread::spawn(move || run(&app, &key, turn, &ask, &take));
    }));
    Ok(())
}

fn mine(x: &Cx, key: &str, turn: i64) -> Out<bool> {
    Ok(db::count(x.c, "SELECT count(*) FROM jobs WHERE key = ?1 AND turn = ?2 AND state = 'run'", (key, turn))? > 0)
}

fn run(app: &Arc<App>, key: &str, turn: i64, ask: &Ask, take: &Take) {
    for n in 0..TRIES {
        if n > 0 && !cfg!(test) {
            thread::sleep(Duration::from_secs(1));
        }
        if !app.read(|x| mine(x, key, turn)).unwrap_or(false) {
            return;
        }
        let answer = match app.host.model_json(&app.model(), &ask.system, &ask.input, &ask.schema, ask.secs) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("{key}: {e}");
                continue;
            }
        };
        let kept = app.write(|x| {
            if mine(x, key, turn)? {
                forget(x, key)?;
                take(x, &answer)?;
            }
            Ok(())
        });
        match kept {
            Ok(()) => return,
            Err(e) => eprintln!("{key}: {}", e.1),
        }
    }
    let _ = app.write(|x| if mine(x, key, turn)? { lose(x, key, "failed") } else { Ok(()) });
}

/// A job ends without an answer: `failed` (three tries, or the person stopped it) or `cut` (the app closed).
fn lose(x: &Cx, key: &str, state: &str) -> Out<()> {
    let Some(job) = of(x, key)? else { return Ok(()) };
    put(x, key, &job.what, state)?;
    match key.split_once(':') {
        Some(("session", id)) => practice::lost(x, id.parse().unwrap_or(0), &job.what),
        Some(("sub", id)) => task::lost(x, id.parse().unwrap_or(0)),
        Some(("helper", _)) => helper::lost(x, key),
        Some(("topics", kind)) => topics::lost(x, kind),
        _ => Ok(()),
    }
}

pub fn stop(x: &Cx, key: &str) -> Out<()> {
    if running(x, key)? { lose(x, key, "failed") } else { Ok(()) }
}

pub fn cut_all(x: &Cx) -> Out<()> {
    let keys: Vec<String> = db::all(x.c, "SELECT key FROM jobs WHERE state = 'run'", [], |r| r.get(0))?;
    keys.iter().try_for_each(|k| lose(x, k, "cut"))
}

const NEWLY_SLOW: &str = "state = 'run' AND slow = 0 AND at < ?1";

pub fn any_slow(x: &Cx) -> Out<bool> {
    Ok(db::count(x.c, &format!("SELECT count(*) FROM jobs WHERE {NEWLY_SLOW}"), [x.now - SLOW_MS])? > 0)
}

pub fn mark_slow(x: &Cx) -> Out<()> {
    x.c.execute(&format!("UPDATE jobs SET slow = 1 WHERE {NEWLY_SLOW}"), [x.now - SLOW_MS])?;
    Ok(())
}
