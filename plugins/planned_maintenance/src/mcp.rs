//! Standalone stdio MCP server over the plugin's SQLite file, for assistants outside the app. Nobody is there to approve a card,
//! so it has every tool action except the ones that need one.
use crate::app::App;
use crate::tools;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;

const PROTOCOLS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

pub struct Server(pub Arc<App>);

impl Server {
    pub fn call(&self, name: &str, args: &Value) -> Value {
        match tools::call(&self.0, name, args, None, true) {
            Ok(v) => {
                // The app hands files over itself. Out here only the whole path finds them.
                let files = v["files"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|f| self.0.env().data.join(f).display().to_string());
                let texts = [v["summary"].as_str().unwrap_or_default().to_string(), v["result"].to_string()].into_iter().chain(files);
                json!({ "content": texts.map(|t| json!({ "type": "text", "text": t })).collect::<Vec<_>>() })
            }
            Err(e) => json!({ "content": [{ "type": "text", "text": e.1 }], "isError": true }),
        }
    }

    pub fn handle(&self, msg: &Value) -> Option<Value> {
        let method = msg["method"].as_str()?;
        let id = msg.get("id")?.clone();
        let result = match method {
            "initialize" => {
                let asked = msg["params"]["protocolVersion"].as_str().filter(|v| PROTOCOLS.contains(v));
                let version = crate::app_env("PLUGIN_VERSION").unwrap_or_else(|| env!("CARGO_PKG_VERSION").into());
                json!({ "protocolVersion": asked.unwrap_or(PROTOCOLS[0]), "capabilities": { "tools": { "listChanged": false } }, "serverInfo": { "name": "planned_maintenance", "version": version } })
            }
            "ping" => json!({}),
            "tools/list" => json!({ "tools": tools::list(true) }),
            "tools/call" => self.call(msg["params"]["name"].as_str().unwrap_or_default(), &msg["params"]["arguments"]),
            _ => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("method not found: {method}") } })),
        };
        Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }
}

pub fn run() {
    let data = PathBuf::from(crate::app_env("PLUGIN_DATA").unwrap_or_default());
    let server = Server(App::alone(data, &crate::plugin_dir()));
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
