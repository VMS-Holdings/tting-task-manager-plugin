//! business_overview: a small company's monthly numbers on one screen, read from pasted reports, with what to look at this month.
//! No argument: host JSON-RPC on stdin/stdout. `mcp`: standalone stdio MCP server over the plugin's SQLite file.
mod amount;
mod app;
mod book;
mod contract;
mod day;
mod db;
mod draft;
mod edit;
mod host;
mod look;
mod mcp;
mod others;
mod reader;
mod rpc;
mod sample;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_others;
#[cfg(test)]
mod tests_tools;
mod text;
mod tools;
mod view;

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
