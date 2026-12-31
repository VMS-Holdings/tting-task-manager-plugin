//! resume: writes a resume once and gives it back as a PDF or a Word file in any of 18 templates.
//! No argument: host JSON-RPC on stdin/stdout. `mcp`: standalone stdio MCP server over the plugin's SQLite file.
mod ai;
mod answers;
mod app;
mod blanks;
mod chat;
mod clean;
mod dates;
mod db;
mod doc;
mod edit;
mod exchange;
mod export;
mod extract;
mod host;
mod import;
mod lint;
mod mcp;
mod ops;
mod paper;
mod rich;
mod rpc;
mod sample;
mod shape;
mod show;
mod sift;
mod store;
#[cfg(test)]
mod tests;
mod text;
mod tool_edits;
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
