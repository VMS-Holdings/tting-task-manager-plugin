//! Work that may outlast the two minutes the app gives one call. The screen gets a number and asks for the answer.
use crate::app::App;
use crate::rpc::{Fault, Rpc, USER_ERROR, lock, user};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(25);
/// Answers nobody came for: the window was closed.
const KEEP: Duration = Duration::from_secs(600);

#[derive(Default)]
struct Desk {
    last: u64,
    jobs: HashMap<u64, Option<(Rpc, Instant)>>,
}

#[derive(Default)]
pub struct Jobs {
    desk: Mutex<Desk>,
    done: Condvar,
}

/// Runs a call and turns a crash into an answer.
pub fn caught(run: impl FnOnce() -> Rpc) -> Rpc {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).unwrap_or_else(|_| Err(Fault(USER_ERROR, "error.failed".into())))
}

pub fn start(app: &Arc<App>, name: String, args: Value) -> Rpc {
    let id = {
        let mut desk = lock(&app.jobs.desk);
        desk.jobs.retain(|_, j| j.as_ref().is_none_or(|(_, at)| at.elapsed() < KEEP));
        desk.last += 1;
        let id = desk.last;
        desk.jobs.insert(id, None);
        id
    };
    let app = app.clone();
    thread::spawn(move || {
        let answer = caught(|| app.call(&name, &args));
        lock(&app.jobs.desk).jobs.insert(id, Some((answer, Instant::now())));
        app.jobs.done.notify_all();
    });
    Ok(json!({ "job": id }))
}

pub fn wait(app: &App, args: &Value) -> Rpc {
    let id = args["job"].as_u64().unwrap_or_default();
    let desk = lock(&app.jobs.desk);
    let (mut desk, _) = app.jobs.done.wait_timeout_while(desk, WAIT, |d| matches!(d.jobs.get(&id), Some(None))).unwrap_or_else(|e| e.into_inner());
    match desk.jobs.get(&id) {
        None => Err(user("error.failed")),
        Some(None) => Ok(json!({ "job": id })),
        Some(Some(_)) => desk.jobs.remove(&id).flatten().map_or_else(|| Err(user("error.failed")), |(answer, _)| answer.map(|value| json!({ "value": value }))),
    }
}
