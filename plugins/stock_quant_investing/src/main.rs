//! stock_quant_investing: daily KR/US market-cap leaders report with six signals and quant-model paper trading.
//! No argument: host JSON-RPC on stdin/stdout. `mcp`: standalone stdio MCP server over the plugin's SQLite file.
mod app;
mod collect;
mod desk;
mod host;
mod house;
mod mcp;
mod news;
mod plan;
mod quant;
mod sec;
mod signals;
mod store;
mod tools;
mod vault;

use std::path::{Path, PathBuf};

/// A variable of the app that runs the plugin, by its name without the prefix.
pub fn app_env(name: &str) -> Option<String> {
    ["TTING_TASK_MANAGER_", "TTING_OS_"]
        .iter()
        .filter_map(|app| std::env::var(format!("{app}{name}")).ok())
        .find(|v| !v.is_empty())
}

pub fn plugin_dir() -> PathBuf {
    if let Some(dir) = app_env("PLUGIN_DIR") {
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
