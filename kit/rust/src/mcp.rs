//! Standalone stdio MCP server over the plugin's SQLite file, for assistants outside the app. Nobody is there to approve a card,
//! so it has every tool action except the ones that need one.
use crate::app::{App, Plugin};
use crate::tools;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;

const PROTOCOLS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

pub struct Server(pub Arc<App>);

/// The version in `plugin.json`: the one in `Cargo.toml` is not what is released.
fn version() -> String {
    let manifest = || serde_json::from_str::<Value>(&std::fs::read_to_string(crate::plugin_dir().join("plugin.json")).ok()?).ok();
    crate::app_env("PLUGIN_VERSION").or_else(|| manifest()?["version"].as_str().map(String::from)).unwrap_or_else(|| "0.0.0".into())
}

impl Server {
    pub fn call(&self, name: &str, args: &Value) -> Value {
        match self.0.tool(name, args, None, true) {
            Ok(v) => json!({ "content": [{ "type": "text", "text": v["summary"] }, { "type": "text", "text": v["result"].to_string() }] }),
            Err(e) => json!({ "content": [{ "type": "text", "text": e.1 }], "isError": true }),
        }
    }

    pub fn handle(&self, msg: &Value) -> Option<Value> {
        let method = msg["method"].as_str()?;
        let id = msg.get("id")?.clone();
        let result = match method {
            "initialize" => {
                let asked = msg["params"]["protocolVersion"].as_str().filter(|v| PROTOCOLS.contains(v));
                let name = self.0.plugin().id().replace('_', "-");
                json!({ "protocolVersion": asked.unwrap_or(PROTOCOLS[0]), "capabilities": { "tools": { "listChanged": false } }, "serverInfo": { "name": name, "version": version() } })
            }
            "ping" => json!({}),
            "tools/list" => json!({ "tools": tools::list(&self.0, true) }),
            "tools/call" => self.call(msg["params"]["name"].as_str().unwrap_or_default(), &msg["params"]["arguments"]),
            _ => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("method not found: {method}") } })),
        };
        Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }
}

pub(crate) fn serve(plugin: impl Plugin) {
    let data = PathBuf::from(crate::app_env("PLUGIN_DATA").unwrap_or_default());
    let server = Server(App::alone(plugin, data, &crate::plugin_dir()));
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let reply = match &msg {
            Value::Array(batch) => {
                let replies: Vec<Value> = batch.iter().filter_map(|m| server.handle(m)).collect();
                (!replies.is_empty()).then_some(Value::Array(replies))
            }
            single => server.handle(single),
        };
        if let Some(reply) = reply {
            let _ = writeln!(out, "{reply}");
            let _ = out.flush();
        }
    }
}
