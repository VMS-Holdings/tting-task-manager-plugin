//! contracts: keeps contracts and tells when they end, reviews their clauses and drafts new ones.
//! No argument: host JSON-RPC on stdin/stdout. `mcp`: standalone stdio MCP server over the plugin's SQLite file.
mod alerts;
mod app;
mod ask;
mod calendar;
mod clock;
mod contracts;
mod dates;
mod db;
mod diff;
mod doc;
mod docx;
mod drafts;
mod facts;
mod fields;
mod files;
mod filter;
mod forms;
mod holidays;
mod home;
mod host;
mod imports;
mod issues;
mod jobs;
mod mcp;
mod pdf;
mod read;
mod review;
mod rpc;
mod rules;
mod sample;
mod search;
mod settings;
mod text;
mod tools;
mod works;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tools_tests;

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
