//! Work of the model behind the screen: the app gives up on a call after 120 seconds, so a call only starts a job and the screen
//! asks how far it is. A job whose app was closed is `lost`.
use crate::app::{App, Cx};
use crate::db::{all, one};
use crate::rpc::{Fault, Out, Rpc, lock, user};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::sync::{Arc, Condvar, Mutex};

/// Calls to the model at one time.
const AT_ONCE: usize = 3;
static BUSY: Mutex<usize> = Mutex::new(0);
static FREE: Condvar = Condvar::new();

struct Seat;
impl Seat {
    fn take() -> Self {
        let mut n = lock(&BUSY);
        while *n >= AT_ONCE {
            n = FREE.wait(n).unwrap_or_else(|e| e.into_inner());
        }
        *n += 1;
        Seat
    }
}
impl Drop for Seat {
    fn drop(&mut self) {
        *lock(&BUSY) -= 1;
        FREE.notify_one();
    }
}

pub struct Job {
    pub app: Arc<App>,
    pub id: i64,
    pub input: Value,
}

pub type Run = fn(&Job) -> Rpc;

/// Starts `run` once what is being written is saved. `reference` is what the job is about: a contract, a review, a chat.
pub fn start(x: &Cx, kind: &str, reference: Option<i64>, steps: i64, input: Value, run: Run) -> Out<i64> {
    x.c.execute(
        "INSERT INTO jobs (kind, ref, input, steps, at) VALUES (?1, ?2, ?3, ?4, ?5)",
        (kind, reference, input.to_string(), steps, x.now),
    )?;
    let id = x.c.last_insert_rowid();
    x.c.execute("DELETE FROM jobs WHERE id <= ?1 AND state <> 'run'", [id - 200])?;
    let app = x.app.clone();
    x.after(move || {
        std::thread::spawn(move || {
            let job = Job { app, id, input };
            let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&job))).unwrap_or_else(|_| Err(user("error.failed")));
            job.end(out);
        });
    });
    Ok(id)
}

impl Job {
    fn end(&self, out: Rpc) {
        let (state, result, error) = match out {
            Ok(v) => ("ok", v, String::new()),
            Err(Fault(_, e)) => ("fail", Value::Null, e),
        };
        let done = self.app.write(|x| {
            x.c.execute("UPDATE jobs SET state = ?2, result = ?3, error = ?4 WHERE id = ?1 AND state = 'run'", (self.id, state, result.to_string(), &error))?;
            Ok(Value::Null)
        });
        if let Err(e) = done {
            eprintln!("job {}: {}", self.id, e.1);
        }
    }

    pub fn step(&self, step: i64) {
        if let Ok(c) = self.app.db() {
            let _ = c.execute("UPDATE jobs SET step = ?2 WHERE id = ?1", (self.id, step));
        }
    }

    pub fn stopped(&self) -> bool {
        let state = self.app.db().ok().and_then(|c| one(&c, "SELECT state FROM jobs WHERE id = ?1", [self.id], |r| r.get::<_, String>(0)).ok().flatten());
        state.as_deref() != Some("run")
    }

    /// Asks the model. What it says is thrown away when the job was stopped meanwhile.
    pub fn model(&self, system: &str, input: &Value, schema: &Value, timeout_s: u64) -> Rpc {
        let _seat = Seat::take();
        if self.stopped() {
            return Err(user("error.stopped"));
        }
        let answer = self.app.host.model_json(&self.app.model(), system, input, schema, timeout_s);
        if self.stopped() {
            return Err(user("error.stopped"));
        }
        answer.map_err(|e| {
            eprintln!("model: {e}");
            user("error.no_ai")
        })
    }
}

fn view(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let result: String = r.get(6)?;
    Ok(json!({ "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "ref": r.get::<_, Option<i64>>(2)?, "state": r.get::<_, String>(3)?,
        "step": r.get::<_, i64>(4)?, "steps": r.get::<_, i64>(5)?, "result": serde_json::from_str::<Value>(&result).unwrap_or_default(), "error": r.get::<_, String>(7)? }))
}
const COLS: &str = "SELECT id, kind, ref, state, step, steps, result, error FROM jobs";

pub fn get(c: &Connection, id: i64) -> Rpc {
    one(c, &format!("{COLS} WHERE id = ?1"), [id], view)?.ok_or_else(|| user("error.gone"))
}

/// The last job of a kind about one thing, running or not.
pub fn last(c: &Connection, kind: &str, reference: i64) -> Rpc {
    Ok(one(c, &format!("{COLS} WHERE kind = ?1 AND ref = ?2 ORDER BY id DESC LIMIT 1"), (kind, reference), view)?.unwrap_or_default())
}

pub fn running(c: &Connection) -> Out<Vec<Value>> {
    Ok(all(c, &format!("{COLS} WHERE state = 'run' ORDER BY id"), [], view)?)
}

pub fn stop(c: &Connection, id: i64) -> Rpc {
    c.execute("UPDATE jobs SET state = 'stop' WHERE id = ?1 AND state = 'run'", [id])?;
    get(c, id)
}

/// Jobs of an app that was closed cannot come back.
pub fn lose(c: &Connection) -> Out<()> {
    c.execute("UPDATE jobs SET state = 'lost' WHERE state = 'run'", [])?;
    Ok(())
}
