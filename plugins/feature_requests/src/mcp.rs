//! Standalone stdio MCP server over the plugin's SQLite file, for assistants outside the app. It has no model and nobody to show a
//! card to, so it offers what needs neither.
use crate::app::App;
use crate::{app_env, tools};
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;

const PROTOCOLS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

fn call(app: &Arc<App>, name: &str, args: &Value) -> Value {
    app.recall();
    match tools::call(app, name, args, None, true) {
        Ok(v) => json!({ "content": [{ "type": "text", "text": v["summary"] }, { "type": "text", "text": v["result"].to_string() }] }),
        Err(e) => json!({ "content": [{ "type": "text", "text": e.1 }], "isError": true }),
    }
}

pub fn handle(app: &Arc<App>, msg: &Value) -> Option<Value> {
    let method = msg["method"].as_str()?;
    let id = msg.get("id")?.clone();
    let result = match method {
        "initialize" => {
            let asked = msg["params"]["protocolVersion"].as_str().filter(|v| PROTOCOLS.contains(v));
            let version = app_env("PLUGIN_VERSION").unwrap_or_else(|| env!("CARGO_PKG_VERSION").into());
            json!({ "protocolVersion": asked.unwrap_or(PROTOCOLS[0]), "capabilities": { "tools": { "listChanged": false } }, "serverInfo": { "name": "feature-requests", "version": version } })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools::list(true) }),
        "tools/call" => call(app, msg["params"]["name"].as_str().unwrap_or_default(), &msg["params"]["arguments"]),
        _ => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("method not found: {method}") } })),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

pub fn run() {
    let data = PathBuf::from(app_env("PLUGIN_DATA").unwrap_or_default());
    let app = App::alone(&data, &crate::plugin_dir());
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let reply = match &msg {
            Value::Array(batch) => {
                let replies: Vec<Value> = batch.iter().filter_map(|m| handle(&app, m)).collect();
                (!replies.is_empty()).then_some(Value::Array(replies))
            }
            single => handle(&app, single),
        };
        if let Some(reply) = reply {
            let _ = writeln!(out, "{reply}");
            let _ = out.flush();
        }
    }
}
