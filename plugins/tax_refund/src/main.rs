//! tax_refund: works out how much 2026 income tax comes back, and finds what was left out. The model only reads; every sum is made here.
//! No argument: host JSON-RPC on stdin/stdout. `mcp`: standalone stdio MCP server over the plugin's SQLite file.
mod amount;
mod answers;
mod app;
mod calc;
#[cfg(test)]
mod calc_tests;
mod cards;
mod claims;
#[cfg(test)]
mod claims_tests;
mod day;
mod db;
mod explain;
mod fields;
mod finds;
#[cfg(test)]
mod finds_tests;
mod form;
mod host;
mod mcp;
mod model;
mod pieces;
mod preview;
mod reader;
#[cfg(test)]
mod reader_tests;
mod rpc;
mod rules;
mod sample;
mod simulate;
mod store;
#[cfg(test)]
mod stored_tests;
#[cfg(test)]
mod tests;
mod text;
mod tools;
#[cfg(test)]
mod tools_tests;
mod who;
mod y2026;

use std::path::{Path, PathBuf};

pub const LANGS: [&str; 7] = ["en", "ja", "zh-Hans", "ko", "es", "fr", "pt-BR"];
/// tting-task-manager and tting-os pass the same variables under their own prefix.
const APP_ENV_PREFIXES: [&str; 2] = ["TTING_TASK_MANAGER_", "TTING_OS_"];

pub fn app_env(name: &str) -> Option<String> {
    find_app_env(name, |key| std::env::var(key).ok())
}

fn find_app_env(name: &str, read: impl Fn(&str) -> Option<String>) -> Option<String> {
    APP_ENV_PREFIXES.iter().find_map(|prefix| read(&format!("{prefix}{name}")).filter(|v| !v.is_empty()))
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
