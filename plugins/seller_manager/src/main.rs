//! seller_manager: connects a seller's Naver Smart Store and Coupang accounts, and opens the paid tabs that work on them.
//! Host JSON-RPC on stdin/stdout.
mod ai;
mod app;
mod db;
mod host;
mod hosting;
mod jobs;
mod market;
mod net;
mod pages;
mod photos;
mod reg;
mod rpc;
mod sell;
mod sheet;
mod stores;
mod subs;
#[cfg(test)]
mod tests;

/// tting-task-manager and tting-os pass the same variables under their own prefix.
const APP_ENV_PREFIXES: [&str; 2] = ["TTING_TASK_MANAGER_", "TTING_OS_"];

pub fn app_env(name: &str) -> Option<String> {
    APP_ENV_PREFIXES.iter().find_map(|prefix| std::env::var(format!("{prefix}{name}")).ok().filter(|v| !v.is_empty()))
}

fn main() {
    app::serve()
}
