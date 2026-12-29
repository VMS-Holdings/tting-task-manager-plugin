use crate::rpc::lock;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

/// Requests from the plugin to the app (`host.*`) over the same stdio pipe. Replies are matched by id.
#[derive(Default)]
pub struct Host {
    pending: Mutex<HashMap<String, Sender<Value>>>,
    seq: AtomicU64,
    /// Answers in place of the app.
    #[cfg(test)]
    pub stand_in: Mutex<Option<StandIn>>,
}

#[cfg(test)]
pub type StandIn = std::sync::Arc<dyn Fn(&str, &Value) -> Result<Value, String> + Send + Sync>;

pub struct Run<'a> {
    pub cmd: &'a str,
    pub args: Vec<String>,
    pub stdin: String,
    pub timeout: Duration,
}

pub struct RunOut {
    pub code: i64,
    pub stdout: String,
    pub stderr: String,
}

impl Host {
    pub fn send(&self, msg: &Value) {
        let mut out = io::stdout().lock();
        let _ = writeln!(out, "{msg}");
        let _ = out.flush();
    }

    fn next_id(&self) -> String {
        format!("p:{}", self.seq.fetch_add(1, Ordering::Relaxed) + 1)
    }

    fn ask(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        #[cfg(test)]
        if let Some(f) = lock(&self.stand_in).clone() {
            return f(method, &params);
        }
        let id = self.next_id();
        let (tx, rx) = mpsc::channel();
        lock(&self.pending).insert(id.clone(), tx);
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        let reply = rx.recv_timeout(timeout);
        lock(&self.pending).remove(&id);
        let reply = reply.map_err(|_| format!("{method} timed out"))?;
        match reply.get("error") {
            Some(e) => Err(e["message"].as_str().unwrap_or("host error").to_string()),
            None => Ok(reply["result"].clone()),
        }
    }

    /// Runs a program of `permissions.run` outside the sandbox and waits for it.
    pub fn run(&self, run: Run) -> Result<RunOut, String> {
        let params = json!({ "cmd": run.cmd, "args": run.args, "stdin": run.stdin, "timeout_ms": run.timeout.as_millis() as u64 });
        let r = self.ask("host.run", params, run.timeout + Duration::from_secs(15))?;
        let text = |k: &str| r[k].as_str().unwrap_or_default().to_string();
        Ok(RunOut { code: r["code"].as_i64().unwrap_or(-1), stdout: text("stdout"), stderr: text("stderr") })
    }

    pub fn secret(&self, key: &str) -> Option<String> {
        let r = self.ask("host.secret", json!({ "key": key }), Duration::from_secs(30)).ok()?;
        r["value"].as_str().filter(|v| !v.is_empty()).map(String::from)
    }

    pub fn set_secret(&self, key: &str, value: &str) -> Result<(), String> {
        self.ask("host.set_secret", json!({ "key": key, "value": value }), Duration::from_secs(30)).map(|_| ())
    }

    /// The app shows a notice as `<plugin name>: <text>`, so the text leaves the name out. `key` is a locale key.
    pub fn notify(&self, key: &str, vars: Value, level: &str) {
        let _ = self.ask("host.notify", json!({ "key": key, "vars": vars, "level": level }), Duration::from_secs(10));
    }

    pub fn deliver(&self, reply: Value) {
        if let Some(tx) = reply["id"].as_str().and_then(|id| lock(&self.pending).remove(id)) {
            let _ = tx.send(reply);
        }
    }
}
