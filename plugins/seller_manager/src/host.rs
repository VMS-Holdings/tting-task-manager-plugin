use crate::rpc::{Out, lock, user};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{self, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

/// The app itself gives its secret store 30 seconds: giving up earlier would leave a key written after we said it failed.
const SECRET_WAIT: Duration = Duration::from_secs(35);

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

impl Host {
    pub fn send(&self, msg: &Value) {
        let mut out = io::stdout().lock();
        let _ = writeln!(out, "{msg}");
        let _ = out.flush();
    }

    fn next_id(&self) -> String {
        format!("p:{}", self.seq.fetch_add(1, Ordering::Relaxed) + 1)
    }

    pub fn ask(&self, method: &str, params: Value, wait: Duration) -> Result<Value, String> {
        #[cfg(test)]
        if let Some(f) = lock(&self.stand_in).clone() {
            return f(method, &params);
        }
        let id = self.next_id();
        let (tx, rx) = mpsc::channel();
        lock(&self.pending).insert(id.clone(), tx);
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        let reply = rx.recv_timeout(wait);
        lock(&self.pending).remove(&id);
        let reply = reply.map_err(|_| format!("{method} timed out"))?;
        match reply.get("error") {
            Some(e) => Err(e["message"].as_str().unwrap_or("host error").to_string()),
            None => Ok(reply["result"].clone()),
        }
    }

    /// `Ok(None)`: the app has nothing under this key.
    pub fn secret(&self, key: &str) -> Out<Option<String>> {
        let reply = self.ask("host.secret", json!({ "key": key }), SECRET_WAIT).map_err(|e| {
            eprintln!("{e}");
            user("error.keychain")
        })?;
        Ok(reply["value"].as_str().filter(|v| !v.is_empty()).map(String::from))
    }

    /// `None` removes it.
    pub fn set_secret(&self, key: &str, value: Option<&str>) -> Out<()> {
        self.ask("host.set_secret", json!({ "key": key, "value": value }), SECRET_WAIT).map(|_| ()).map_err(|e| {
            eprintln!("{e}");
            user("error.keychain")
        })
    }

    /// The app shows a notice as `<plugin name>: <text>`, so the text leaves the name out. `key` is a locale key.
    pub fn notify(&self, key: &str, vars: Value) {
        self.tell(key, vars, "warn");
    }

    pub fn tell(&self, key: &str, vars: Value, level: &str) {
        let params = json!({ "key": key, "vars": vars, "level": level });
        #[cfg(test)]
        if let Some(f) = lock(&self.stand_in).clone() {
            let _ = f("host.notify", &params);
            return;
        }
        self.send(&json!({ "jsonrpc": "2.0", "id": self.next_id(), "method": "host.notify", "params": params }));
    }

    pub fn deliver(&self, reply: Value) {
        if let Some(tx) = reply["id"].as_str().and_then(|id| lock(&self.pending).remove(id)) {
            let _ = tx.send(reply);
        }
    }
}
