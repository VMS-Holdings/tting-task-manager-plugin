//! What every plugin does the same way. A plugin implements [`Plugin`] and calls [`run`]; the rest of the contract with the app
//! (HARNESS.md, "The contract") is kept here: the JSON-RPC loop, `host.*` calls, the plugin's SQLite file, its texts, tools with
//! approval cards, what the assistant may press by itself, the standalone MCP server, and which addresses may be read.
//!
//! `rusqlite` and `serde_json` come from here, so that a plugin and the kit always use the same version.
pub mod app;
pub mod db;
pub mod host;
pub mod mcp;
pub mod net;
pub mod rpc;
pub mod text;
pub mod tools;

pub use app::{App, Env, Plugin, Table, Wants};
pub use rusqlite;
pub use serde_json;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const LANGS: [&str; 7] = ["en", "ja", "zh-Hans", "ko", "es", "fr", "pt-BR"];
/// tting-task-manager and tting-os pass the same variables under their own prefix.
const APP_ENV_PREFIXES: [&str; 2] = ["TTING_TASK_MANAGER_", "TTING_OS_"];

/// No argument: the app's JSON-RPC on stdin and stdout. `mcp`: the standalone stdio MCP server over the plugin's SQLite file.
pub fn run(plugin: impl Plugin) {
    if std::env::args().nth(1).as_deref() == Some("mcp") { mcp::serve(plugin) } else { app::serve(plugin) }
}

/// A variable of the app, by its name without the prefix, such as `PLUGIN_DB`.
pub fn app_env(name: &str) -> Option<String> {
    find_app_env(name, |key| std::env::var(key).ok())
}

fn find_app_env(name: &str, read: impl Fn(&str) -> Option<String>) -> Option<String> {
    APP_ENV_PREFIXES.iter().find_map(|prefix| read(&format!("{prefix}{name}")).filter(|v| !v.is_empty()))
}

/// The folder of `plugin.json`.
pub fn plugin_dir() -> PathBuf {
    if let Some(dir) = app_env("PLUGIN_DIR") {
        return PathBuf::from(dir);
    }
    let exe = std::env::current_exe().unwrap_or_default();
    exe.parent().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_default()
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Unlike any before, in this process or another. For what is saved together and undone together.
pub fn unique() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!("{:x}-{:x}-{}", now_ms(), std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed) + 1)
}

#[cfg(test)]
mod tests;
