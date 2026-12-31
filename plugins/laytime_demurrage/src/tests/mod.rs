mod app;
mod calc;
mod files;
mod reading;
mod sof;
mod tools;

use crate::app::This;
use plugin_kit::App;
use plugin_kit::serde_json::Value;
use std::sync::Arc;

fn app() -> Arc<App> {
    App::test(This, env!("CARGO_MANIFEST_DIR"), "ko")
}

/// The key of the error a call ends with.
fn wrong(r: plugin_kit::rpc::Rpc) -> String {
    r.expect_err("must not work").1
}

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {}", e.1))
}

/// The three samples, as their ids.
fn samples(app: &App) -> [i64; 3] {
    let r = call(app, "sample.load", Value::Null);
    [0, 1, 2].map(|n| r["ids"][n].as_i64().unwrap())
}
