use crate::held::Held;
use crate::store::{Store, db_path};
use crate::tools;
use serde_json::{Value, json};
use std::env;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

const PROTOCOLS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

fn store() -> Store {
    let data = PathBuf::from(env::var("TTING_TASK_MANAGER_PLUGIN_DATA").unwrap_or_default());
    Store::new(&data, &db_path(&data, None))
}

fn call(name: &str, args: &Value) -> Value {
    let unknown = || Err((0, format!("unknown tool: {name}")));
    match tools::read(&store(), Value::Null, name, args).unwrap_or_else(unknown) {
        Ok(v) => {
            json!({ "content": [{ "type": "text", "text": v["summary"] }, { "type": "text", "text": v["result"].to_string() }] })
        }
        Err((_, text)) => {
            json!({ "content": [{ "type": "text", "text": text }], "isError": true })
        }
    }
}

fn handle(msg: &Value) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let method = msg["method"].as_str()?;
    let result = match method {
        "initialize" => {
            let asked = msg["params"]["protocolVersion"]
                .as_str()
                .filter(|v| PROTOCOLS.contains(v));
            let version = env::var("TTING_TASK_MANAGER_PLUGIN_VERSION")
                .unwrap_or_else(|_| env!("CARGO_PKG_VERSION").into());
            json!({ "protocolVersion": asked.unwrap_or(PROTOCOLS[0]), "capabilities": { "tools": { "listChanged": false } }, "serverInfo": { "name": "daily-article", "version": version } })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools::list(true) }),
        "tools/call" => call(
            msg["params"]["name"].as_str().unwrap_or_default(),
            &msg["params"]["arguments"],
        ),
        _ => {
            return Some(
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("method not found: {method}") } }),
            );
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

pub fn run() {
    if let Err(e) = store().import_json_files() {
        eprintln!("storage: {e}");
    }
    let _held = Held::open(&store().db).inspect_err(|e| eprintln!("storage: {e}"));
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let reply = match &msg {
            Value::Array(batch) => {
                let replies: Vec<Value> = batch.iter().filter_map(handle).collect();
                (!replies.is_empty()).then_some(Value::Array(replies))
            }
            single => handle(single),
        };
        if let Some(reply) = reply {
            let _ = writeln!(out, "{reply}");
            let _ = out.flush();
        }
    }
}
