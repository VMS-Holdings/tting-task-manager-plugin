use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use crate::rpc::lock;

/// Longer than the app waits for processes to end.
const TIMEOUT: Duration = Duration::from_secs(40);

/// Requests from the plugin to the app (`host.*`) over the same stdio pipe. Replies are matched by id.
pub struct Host {
    out: Mutex<io::Stdout>,
    pending: Mutex<HashMap<String, Sender<Value>>>,
    seq: AtomicU64,
    /// Off: no app is on the other side of the pipe.
    app: bool,
    /// Answers in place of the app.
    #[cfg(test)]
    pub stand_in: Mutex<Option<StandIn>>,
}

#[cfg(test)]
pub type StandIn = std::sync::Arc<dyn Fn(&str, &Value) -> Result<Value, String> + Send + Sync>;

impl Host {
    /// `app` is false for the MCP server, whose stdout belongs to its own protocol.
    pub fn new(app: bool) -> Self {
        Host {
            app,
            out: Mutex::new(io::stdout()),
            pending: Mutex::default(),
            seq: AtomicU64::new(0),
            #[cfg(test)]
            stand_in: Mutex::default(),
        }
    }

    pub fn send(&self, msg: &Value) {
        let mut out = lock(&self.out);
        let _ = writeln!(out, "{msg}");
        let _ = out.flush();
    }

    /// One of the app's own methods, which the manifest's `permissions.app` opens.
    pub fn call(&self, method: &str, args: Value) -> Result<Value, String> {
        #[cfg(test)]
        if let Some(f) = lock(&self.stand_in).clone() {
            return f(method, &args);
        }
        if !self.app {
            return Err(format!("{method}: not in the app"));
        }
        let id = format!("p:{}", self.seq.fetch_add(1, Ordering::Relaxed) + 1);
        let (tx, rx) = mpsc::channel();
        lock(&self.pending).insert(id.clone(), tx);
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": "host.call", "params": { "method": method, "args": args } }));
        let reply = rx.recv_timeout(TIMEOUT);
        lock(&self.pending).remove(&id);
        let reply = reply.map_err(|_| format!("{method} timed out"))?;
        match reply.get("error") {
            Some(e) => Err(e["message"].as_str().unwrap_or("host error").to_string()),
            None => Ok(reply["result"].clone()),
        }
    }

    pub fn deliver(&self, reply: Value) {
        let Some(id) = reply["id"].as_str() else { return };
        let waiting = lock(&self.pending).remove(id);
        if let Some(tx) = waiting {
            let _ = tx.send(reply);
        }
    }
}
