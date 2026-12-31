//! Attendance and leave: gathers when people came and went into one month, works out their annual leave and keeps the requests.
//! No argument: host JSON-RPC on stdin/stdout. `mcp`: standalone stdio MCP server over the plugin's SQLite file.
mod accrual;
mod app;
mod book;
mod contract;
mod day;
mod db;
mod draft;
mod export;
mod form;
mod host;
mod hr;
mod issue;
mod judge;
mod leave;
mod link;
mod mcp;
mod reader;
mod record;
mod review;
mod rpc;
mod sample;
mod setup;
mod share;
mod staff;
mod state;
mod table;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_others;
#[cfg(test)]
mod tests_tools;
mod text;
mod tools;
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
