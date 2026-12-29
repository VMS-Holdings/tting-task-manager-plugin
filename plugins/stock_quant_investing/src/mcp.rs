use crate::store::{self, Store};
use crate::tools;
use crate::vault::Texts;
use serde_json::{Value, json};
use std::env;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

const PROTOCOLS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

fn store() -> Store {
    let data = PathBuf::from(env::var("TTING_TASK_MANAGER_PLUGIN_DATA").unwrap_or_default());
    Store::new(&data, &store::db_path(&data, None))
}

fn call(name: &str, args: &Value) -> Value {
    let unknown = || Err((0, format!("unknown tool {name}")));
    match tools::read(&store(), &crate::plugin_dir(), name, args).unwrap_or_else(unknown) {
        Ok(v) => {
            json!({ "content": [{ "type": "text", "text": v["summary"] }, { "type": "text", "text": v["result"].to_string() }] })
        }
        Err((_, text)) => {
            let said = Texts::load(&crate::plugin_dir(), "en").t(&text, &[]);
            json!({ "content": [{ "type": "text", "text": said }], "isError": true })
        }
    }
}

pub fn run() {
    if let Err(e) = store().import_json_files() {
        eprintln!("storage: {e}");
    }
    let mut out = io::stdout();
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(id) = msg.get("id").cloned() else {
            continue;
        };
        let result = match msg["method"].as_str().unwrap_or_default() {
            "initialize" => {
                let asked = msg["params"]["protocolVersion"]
                    .as_str()
                    .unwrap_or_default();
                let version = PROTOCOLS
                    .iter()
                    .find(|v| **v == asked)
                    .copied()
                    .unwrap_or(PROTOCOLS[0]);
                json!({
                    "protocolVersion": version, "capabilities": { "tools": {} },
                    "serverInfo": { "name": "stock-quant-investing", "version": env!("CARGO_PKG_VERSION") }
                })
            }
            "ping" => json!({}),
            "tools/list" => json!({ "tools": tools::list(true) }),
            "tools/call" => call(
                msg["params"]["name"].as_str().unwrap_or_default(),
                &msg["params"]["arguments"],
            ),
            m => {
                let reply = json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("method not found: {m}") } });
                let _ = writeln!(out, "{reply}");
                let _ = out.flush();
                continue;
            }
        };
        let _ = writeln!(
            out,
            "{}",
            json!({ "jsonrpc": "2.0", "id": id, "result": result })
        );
        let _ = out.flush();
    }
}
