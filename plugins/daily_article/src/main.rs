//! daily_article: a list of 40 posts a day in the reader's language, the best ten with a 60-second vertical short. No argument: host JSON-RPC on stdin/stdout.
//! `mcp`: standalone stdio MCP server over the plugin's SQLite file (`TTING_TASK_MANAGER_PLUGIN_DB`) and data folder.
mod app;
mod discover;
mod export;
mod feed;
mod fetch;
mod generate;
mod held;
mod host;
mod mcp;
mod pick;
mod scene;
mod store;
mod text;
mod tools;
mod tts;
mod usage;

use std::path::{Path, PathBuf};

pub fn plugin_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("TTING_TASK_MANAGER_PLUGIN_DIR") {
        return PathBuf::from(dir);
    }
    let exe = std::env::current_exe().unwrap_or_default();
    exe.parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_default()
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("mcp") {
        mcp::run()
    } else {
        app::serve()
    }
}
