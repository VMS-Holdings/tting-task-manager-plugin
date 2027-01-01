mod big;
mod flow;
mod money;
mod others;
mod paper;
mod read;
mod sample;
mod tools;
mod words;

use crate::app::This;
use crate::clock::{self, NOW};
use plugin_kit::App;
use plugin_kit::serde_json::{Value, json};
use std::sync::Arc;

pub fn app() -> Arc<App> {
    App::test(This, env!("CARGO_MANIFEST_DIR"), "ko")
}

#[track_caller]
pub fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {}", e.1))
}

#[track_caller]
pub fn refused(app: &App, method: &str, args: Value) -> String {
    match app.call(method, &args) {
        Ok(v) => panic!("{method} worked: {v}"),
        Err(e) => e.1,
    }
}

/// The hour and day the test takes for now, with this computer so many minutes ahead of GMT.
pub fn at(moment: &str, ahead: i64) {
    NOW.set((clock::stamp(moment).unwrap(), ahead));
}

pub fn sampled() -> Arc<App> {
    let app = app();
    assert_eq!(call(&app, "sample.load", json!({}))["n"], 12);
    app
}

/// Saves a new charter and gives its view.
#[track_caller]
pub fn make(app: &App, kind: &str, side: &str, terms: Value) -> Value {
    let v = call(app, "save", json!({ "id": null, "v": 0, "kind": kind, "side": side, "fix": true, "set": [{ "at": "*", "value": terms }] }));
    assert!(v["id"].is_i64(), "{}", v["bad"]);
    v
}

/// Presses the undo that came with an answer.
#[track_caller]
pub fn undo(app: &App, v: &Value) -> Value {
    call(app, v["undo"]["method"].as_str().expect("undo"), v["undo"]["args"].clone())
}

#[track_caller]
pub fn save(app: &App, v: &Value, at: &str, value: Value) -> Value {
    let old = v["doc"].pointer(&format!("/{at}")).cloned();
    call(app, "save", json!({ "id": v["id"], "v": v["v"], "set": [{ "at": at, "old": old, "value": value }] }))
}
