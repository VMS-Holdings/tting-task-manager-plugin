//! sellbird: installs Sellbird (github.com/ethanplusai/sellbird) on this computer, keeps it running next to the app and works with it.
//! Sellbird is a separate program under its own license. Nothing of it is in here: `scripts/engine.py` starts it and passes requests on.
mod app;
mod db;
mod desk;
mod engine;
mod host;
mod rpc;
mod setup;
#[cfg(test)]
mod tests;
mod text;
mod tools;

use std::path::{Path, PathBuf};

pub const LANGS: [&str; 7] = ["en", "ja", "zh-Hans", "ko", "es", "fr", "pt-BR"];
/// tting-task-manager and tting-os pass the same variables under their own prefix.
const APP_ENV_PREFIXES: [&str; 2] = ["TTING_TASK_MANAGER_", "TTING_OS_"];

pub fn app_env(name: &str) -> Option<String> {
    APP_ENV_PREFIXES.iter().find_map(|prefix| std::env::var(format!("{prefix}{name}")).ok().filter(|v| !v.is_empty()))
}

pub fn plugin_dir() -> PathBuf {
    if let Some(dir) = app_env("PLUGIN_DIR") {
        return PathBuf::from(dir);
    }
    let exe = std::env::current_exe().unwrap_or_default();
    exe.parent().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_default()
}

fn main() {
    app::serve();
}
