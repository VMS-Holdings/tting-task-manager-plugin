use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// How often a question that may be given up looks whether it still is wanted.
pub const LOOK_EVERY: Duration = Duration::from_millis(200);

pub struct Host {
    out: Mutex<io::Stdout>,
    pending: Mutex<HashMap<String, Sender<Value>>>,
    seq: AtomicU64,
}

pub struct RunOut {
    pub code: i64,
    pub stderr: String,
}

impl Host {
    pub fn new() -> Self {
        Host {
            out: Mutex::new(io::stdout()),
            pending: Mutex::new(HashMap::new()),
            seq: AtomicU64::new(0),
        }
    }

    pub fn send(&self, msg: &Value) {
        let mut out = self.out.lock().unwrap_or_else(|e| e.into_inner());
        let _ = writeln!(out, "{msg}");
        let _ = out.flush();
    }

    fn next_id(&self) -> String {
        format!("p:{}", self.seq.fetch_add(1, Ordering::Relaxed) + 1)
    }

    pub fn ask(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        self.ask_while(method, params, timeout, &|| true)
    }

    /// Asks the app, and stops waiting for the answer as soon as `wanted` says no.
    pub fn ask_while(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
        wanted: &dyn Fn() -> bool,
    ) -> Result<Value, String> {
        if !wanted() {
            return Err(format!("{method} is not wanted any more"));
        }
        let id = self.next_id();
        let (tx, rx) = mpsc::channel();
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id.clone(), tx);
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        let by = Instant::now() + timeout;
        let reply = loop {
            let left = by.saturating_duration_since(Instant::now());
            match rx.recv_timeout(left.min(LOOK_EVERY)) {
                Err(RecvTimeoutError::Timeout) if !left.is_zero() && wanted() => {}
                r => break r,
            }
        };
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
        let reply = reply.map_err(|_| format!("{method} was not answered"))?;
        match reply.get("error") {
            Some(e) => Err(e["message"].as_str().unwrap_or("host error").to_string()),
            None => Ok(reply["result"].clone()),
        }
    }

    pub fn notify(&self, key: &str, vars: Value, level: &str) {
        let params = json!({ "key": key, "vars": vars, "level": level });
        self.send(&json!({ "jsonrpc": "2.0", "id": self.next_id(), "method": "host.notify", "params": params }));
    }

    pub fn run(&self, cmd: &str, args: &[String], timeout_ms: u64) -> Result<RunOut, String> {
        let params = json!({ "cmd": cmd, "args": args, "timeout_ms": timeout_ms });
        let r = self.ask(
            "host.run",
            params,
            Duration::from_millis(timeout_ms + 15_000),
        )?;
        Ok(RunOut {
            code: r["code"].as_i64().unwrap_or(-1),
            stderr: r["stderr"].as_str().unwrap_or_default().to_string(),
        })
    }

    pub fn deliver(&self, reply: Value) {
        let Some(id) = reply["id"].as_str() else {
            return;
        };
        if let Some(tx) = self
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id)
        {
            let _ = tx.send(reply);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_nobody_wants_answered_any_more_is_given_up() {
        let host = Host::new();
        let asked = Instant::now();
        let wanted = || asked.elapsed() < Duration::from_millis(300);
        let minute = Duration::from_secs(60);
        assert!(
            host.ask_while("host.nothing", json!({}), minute, &wanted)
                .is_err()
        );
        assert!(asked.elapsed() < Duration::from_secs(5));
        assert!(host.pending.lock().unwrap().is_empty());
        let short = Duration::from_millis(50);
        assert!(host.ask("host.nothing", json!({}), short).is_err());
    }
}
