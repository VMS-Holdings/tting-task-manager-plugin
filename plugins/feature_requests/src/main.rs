//! feature_requests: finds feature requests in what customers wrote, puts the same ones together and ranks them.
//! No argument: host JSON-RPC on stdin/stdout. `mcp`: standalone stdio MCP server over the plugin's SQLite file.
mod ai;
mod app;
mod calc;
mod companies;
mod db;
mod host;
mod inbox;
mod mcp;
mod read;
mod requests;
mod rpc;
mod samples;
#[cfg(test)]
mod tests;
mod text;
mod tools;

use std::path::{Path, PathBuf};

pub const LANGS: [&str; 7] = ["en", "ja", "zh-Hans", "ko", "es", "fr", "pt-BR"];

/// tting-task-manager and tting-os pass the same variables under their own prefix.
pub fn app_env(name: &str) -> Option<String> {
    ["TTING_TASK_MANAGER_", "TTING_OS_"].iter().find_map(|prefix| std::env::var(format!("{prefix}{name}")).ok().filter(|v| !v.is_empty()))
}

pub fn plugin_dir() -> PathBuf {
    if let Some(dir) = app_env("PLUGIN_DIR") {
        return PathBuf::from(dir);
    }
    let exe = std::env::current_exe().unwrap_or_default();
    exe.parent().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_default()
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("mcp") { mcp::run() } else { app::serve() }
}
