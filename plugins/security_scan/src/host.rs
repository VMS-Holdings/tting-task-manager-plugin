use crate::rpc::lock;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

/// Requests from the plugin to the app (`host.*`) over the same stdio pipe. Replies are matched by id.
pub struct Host {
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
    pub fn new(app: bool) -> Self {
        Host {
            app,
            pending: Mutex::default(),
            seq: AtomicU64::new(0),
            #[cfg(test)]
            stand_in: Mutex::default(),
        }
    }

    pub fn send(&self, msg: &Value) {
        let mut out = io::stdout().lock();
        let _ = writeln!(out, "{msg}");
        let _ = out.flush();
    }

    fn ask(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        #[cfg(test)]
        if let Some(f) = lock(&self.stand_in).clone() {
            return f(method, &params);
        }
        if !self.app {
            return Err(format!("{method}: not in the app"));
        }
        let id = format!("p:{}", self.seq.fetch_add(1, Ordering::Relaxed) + 1);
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

    /// `host.model_json` with the plugin's model setting: `auto` asks for the app's batch model.
    pub fn model_json(&self, model: &str, system: &str, input: &Value, schema: &Value, timeout_s: u64) -> Result<Value, String> {
        let mut params = json!({ "system": system, "input": input.to_string(), "schema": schema, "timeout_s": timeout_s });
        if model.is_empty() || model == "auto" {
            params["role"] = json!("batch");
        } else {
            params["model"] = json!(model);
        }
        let reply = self.ask("host.model_json", params, Duration::from_secs(timeout_s))?;
        Ok(reply["value"].clone())
    }

    /// `host.run`: the app starts a program named in `permissions.run`, outside the sandbox and without a terminal.
    pub fn run(&self, cmd: &str, args: &[String], timeout: Duration) -> Result<(Option<i64>, String, String), String> {
        let params = json!({ "cmd": cmd, "args": args, "timeout_ms": timeout.as_millis() as u64 });
        let r = self.ask("host.run", params, timeout + Duration::from_secs(20))?;
        Ok((r["code"].as_i64(), r["stdout"].as_str().unwrap_or_default().into(), r["stderr"].as_str().unwrap_or_default().into()))
    }

    /// `host.call`: one of the app's own methods, within `permissions.app`.
    pub fn app(&self, method: &str, args: Value) -> Result<Value, String> {
        self.ask("host.call", json!({ "method": method, "args": args }), Duration::from_secs(30))
    }

    /// The app shows a notice as `<plugin name>: <text>`, so the text leaves the name out. `key` is a locale key.
    pub fn notify(&self, key: &str, vars: Value) {
        if self.app {
            let id = format!("p:{}", self.seq.fetch_add(1, Ordering::Relaxed) + 1);
            self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": "host.notify", "params": { "key": key, "vars": vars, "level": "info" } }));
        }
    }

    pub fn deliver(&self, reply: Value) {
        if let Some(tx) = reply["id"].as_str().and_then(|id| lock(&self.pending).remove(id)) {
            let _ = tx.send(reply);
        }
    }
}
