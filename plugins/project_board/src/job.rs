//! Work of the AI that goes on behind the screen, one at a time. What is running is kept in the file with a number of its own: an
//! answer that comes after a stop, or after another work has begun, finds another number there and is thrown away.
use crate::app::App;
use crate::ctx::Ctx;
use crate::db;
use crate::rpc::{Out, user};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::sync::Arc;
use std::thread;

const KEY: &str = "job";
/// Seconds to wait for one answer.
const TIMEOUT: u64 = 90;

/// Puts the answer into the file.
pub type Save = Box<dyn FnOnce(&Connection) -> Out<()> + Send>;

pub fn get(c: &Connection) -> Out<Value> {
    Ok(db::setting(c, KEY)?)
}

fn put(c: &Connection, job: &Value) -> Out<()> {
    db::put_setting(c, KEY, job)?;
    Ok(db::bump(c)?)
}

pub fn running(c: &Connection) -> Out<Option<Value>> {
    Ok(Some(get(c)?).filter(|j| j["state"] == "running"))
}

/// Stops what runs and forgets what failed.
pub fn clear(c: &Connection) -> Out<()> {
    if get(c)?.is_null() { Ok(()) } else { put(c, &Value::Null) }
}

/// Forgets only what failed.
pub fn close(c: &Connection) -> Out<()> {
    if running(c)?.is_some() { Ok(()) } else { clear(c) }
}

/// A work that was running when the app went away will never come back.
pub fn give_up(c: &Connection) -> Out<()> {
    match running(c)? {
        Some(job) => put(c, &failed(job)),
        None => Ok(()),
    }
}

fn failed(mut job: Value) -> Value {
    job["state"] = json!("failed");
    job
}

/// What the work has at hand. It holds no connection while the model thinks.
pub struct Run {
    pub app: Arc<App>,
    pub ctx: Ctx,
    n: i64,
}

impl Run {
    fn wanted(&self) -> bool {
        self.app.db().and_then(|c| running(&c)).is_ok_and(|j| j.is_some_and(|j| j["n"] == self.n))
    }

    /// One answer in the right shape. `tries` times at most, and none for a work that was stopped.
    pub fn ask<T>(&self, tries: usize, system: &str, input: &Value, schema: &Value, read: impl Fn(&Value) -> Option<T>) -> Option<T> {
        for _ in 0..tries {
            if !self.wanted() {
                return None;
            }
            match self.app.host.model_json(&self.app.model(), system, input, schema, TIMEOUT) {
                Ok(answer) => match read(&answer) {
                    Some(out) => return Some(out),
                    None => eprintln!("model: the answer cannot be used"),
                },
                Err(e) => eprintln!("model: {e}"),
            }
        }
        None
    }
}

pub fn free(c: &Connection) -> Out<()> {
    if running(c)?.is_some() { Err(user("error.busy")) } else { Ok(()) }
}

/// Marks the work as running, in the transaction of the caller. Gives its number for `go`.
pub fn begin(c: &Connection, kind: &str, project: Option<i64>) -> Out<i64> {
    free(c)?;
    let n = db::setting(c, "jobs")?.as_i64().unwrap_or(0) + 1;
    db::put_setting(c, "jobs", &json!(n))?;
    put(c, &json!({ "n": n, "kind": kind, "project": project, "state": "running", "error": format!("error.{kind}") }))?;
    Ok(n)
}

/// Runs the work on its own thread. `work` gives nothing when it failed.
pub fn go(app: Arc<App>, ctx: Ctx, n: i64, work: impl FnOnce(&Run) -> Option<Save> + Send + 'static) {
    thread::spawn(move || {
        let run = Run { app, ctx, n };
        let save = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&run))).unwrap_or(None);
        if save.is_none_or(|save| finish(&run, Some(save)).is_err()) {
            let _ = finish(&run, None);
        }
    });
}

fn finish(run: &Run, save: Option<Save>) -> Out<()> {
    let mut c = run.app.db()?;
    let tx = c.transaction()?;
    let Some(job) = running(&tx)?.filter(|j| j["n"] == run.n) else { return Ok(()) };
    match save {
        Some(save) => {
            save(&tx)?;
            put(&tx, &Value::Null)?;
        }
        None => put(&tx, &failed(job))?,
    }
    Ok(tx.commit()?)
}
