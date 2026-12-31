//! Requests from the plugin to the app (`host.*`) over the same stdio pipe. Replies are matched by id.
use crate::rpc::lock;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Another plugin never holds up the screen longer than this.
const OTHER_PLUGIN: Duration = Duration::from_secs(5);
const SECRET: Duration = Duration::from_secs(15);

type StandIn = Arc<dyn Fn(&str, &Value) -> Result<Value, String> + Send + Sync>;

pub struct Host {
    pending: Mutex<HashMap<String, Sender<Value>>>,
    seq: AtomicU64,
    /// Off: no app is on the other side of the pipe.
    app: bool,
    stand_in: Mutex<Option<StandIn>>,
}

impl Host {
    pub(crate) fn new(app: bool) -> Self {
        Host { app, pending: Mutex::default(), seq: AtomicU64::new(0), stand_in: Mutex::default() }
    }

    /// For tests: answers in place of the app, by method and params.
    pub fn stand_in(&self, answer: impl Fn(&str, &Value) -> Result<Value, String> + Send + Sync + 'static) {
        *lock(&self.stand_in) = Some(Arc::new(answer));
    }

    pub(crate) fn send(&self, msg: &Value) {
        let mut out = io::stdout().lock();
        let _ = writeln!(out, "{msg}");
        let _ = out.flush();
    }

    fn next_id(&self) -> String {
        format!("p:{}", self.seq.fetch_add(1, Ordering::Relaxed) + 1)
    }

    /// Any `host.*` method. The ones most plugins need have their own function below.
    pub fn ask(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        let answer = lock(&self.stand_in).clone();
        if let Some(answer) = answer {
            return answer(method, &params);
        }
        if !self.app {
            return Err(format!("{method}: not in the app"));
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

    /// The app shows a notice as `<plugin name>: <text>`, so the text leaves the name out. `key` is a locale key.
    pub fn notify(&self, key: &str, vars: Value) {
        if self.app {
            self.send(&json!({ "jsonrpc": "2.0", "id": self.next_id(), "method": "host.notify", "params": { "key": key, "vars": vars, "level": "info" } }));
        }
    }

    /// A method of the app itself, named in `permissions.app`.
    pub fn app(&self, method: &str, args: Value, timeout: Duration) -> Result<Value, String> {
        self.ask("host.call", json!({ "method": method, "args": args }), timeout)
    }

    /// A call another plugin gives, named in `requires.plugins`. An error means "show nothing": the plugin may not be installed.
    pub fn plugin(&self, id: &str, method: &str, args: Value) -> Result<Value, String> {
        self.ask("host.plugins.call", json!({ "id": id, "method": method, "args": args }), OTHER_PLUGIN)
    }

    /// A secret the person gave the app for this plugin.
    pub fn secret(&self, key: &str) -> Option<String> {
        let reply = self.ask("host.secret", json!({ "key": key }), SECRET).ok()?;
        reply["value"].as_str().map(str::trim).filter(|v| !v.is_empty()).map(String::from)
    }

    /// `None` removes it.
    pub fn set_secret(&self, key: &str, value: Option<&str>) -> Result<(), String> {
        self.ask("host.set_secret", json!({ "key": key, "value": value }), SECRET).map(|_| ())
    }

    pub(crate) fn waiting_for_app(&self) -> usize {
        lock(&self.pending).len()
    }

    pub(crate) fn deliver(&self, reply: Value) {
        if let Some(tx) = reply["id"].as_str().and_then(|id| lock(&self.pending).remove(id)) {
            let _ = tx.send(reply);
        }
    }
}
