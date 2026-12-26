//! Standalone stdio MCP server over the plugin's SQLite file, for assistants outside the app. It has no model, no keys and nobody
//! to show a card to, so it reads, and changes only what a person looks at before it leaves this computer.
use crate::app::App;
use crate::tools;
use serde_json::{Value, json};
use std::env;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;

const PROTOCOLS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

struct Server(Arc<App>);

impl Server {
    fn call(&self, name: &str, args: &Value) -> Value {
        match tools::call(&self.0, name, args, None, true) {
            Ok(v) => json!({ "content": [{ "type": "text", "text": v["summary"] }, { "type": "text", "text": v["result"].to_string() }] }),
            Err(e) => json!({ "content": [{ "type": "text", "text": e.1 }], "isError": true }),
        }
    }

    fn handle(&self, msg: &Value) -> Option<Value> {
        let method = msg["method"].as_str()?;
        let id = msg.get("id")?.clone();
        let result = match method {
            "initialize" => {
                let asked = msg["params"]["protocolVersion"].as_str().filter(|v| PROTOCOLS.contains(v));
                let version = env::var("TTING_TASK_MANAGER_PLUGIN_VERSION").unwrap_or_else(|_| env!("CARGO_PKG_VERSION").into());
                json!({ "protocolVersion": asked.unwrap_or(PROTOCOLS[0]), "capabilities": { "tools": { "listChanged": false } }, "serverInfo": { "name": "shop", "version": version } })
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
    let data = PathBuf::from(env::var("TTING_TASK_MANAGER_PLUGIN_DATA").unwrap_or_default());
    let server = Server(App::alone(data, &crate::plugin_dir()));
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::{Mock, Resp};

    #[test]
    fn offers_what_needs_no_card() {
        let server = Server(App::test(Box::new(Mock::new(|_| Resp { status: 0, ..Default::default() }))));
        let list = server.handle(&json!({ "id": 1, "method": "tools/list" })).unwrap();
        let tools = list["result"]["tools"].as_array().unwrap();
        for t in tools {
            assert!(t["ask"].is_null(), "{t}");
            assert!(!server.call(t["name"].as_str().unwrap(), &json!({})).to_string().contains("unknown tool"), "{t}");
        }
        let edits: Vec<(&str, &Value)> = tools.iter().map(|t| (t["name"].as_str().unwrap(), &t["inputSchema"]["properties"]["action"]["enum"])).filter(|t| !t.1.is_null()).collect();
        assert_eq!(edits, [("edit_shop_find", &json!(["add"])), ("edit_shop_product", &json!(["update"])), ("edit_shop_inquiry", &json!(["draft"]))]);
        assert_eq!(server.call("edit_shop_inquiry", &json!({ "action": "send", "id": "x" }))["isError"], true);
    }
}
