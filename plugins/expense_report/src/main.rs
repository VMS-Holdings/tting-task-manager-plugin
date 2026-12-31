//! expense_report: expenses from receipts and card statements, written up in reports, checked against the rules and booked.
//! No argument: host JSON-RPC on stdin/stdout. `mcp`: standalone stdio MCP server over the plugin's SQLite file.
#![recursion_limit = "256"]

mod acts;
mod app;
mod ask;
mod dates;
mod db;
mod expenses;
mod export;
mod files;
mod fits;
mod host;
mod journal;
mod limits;
mod lines;
mod looks;
mod mcp;
mod model;
mod money;
mod rates;
mod receipts;
mod reports;
mod review;
mod rpc;
mod sample;
mod setup;
mod state;
mod suggest;
mod table;
#[cfg(test)]
mod tests;
mod text;
mod tools;
mod web;
mod words;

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
