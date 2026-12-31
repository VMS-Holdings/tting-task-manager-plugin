//! The figures of the spec and what must not happen to a sheet, all through the methods and tools themselves.
mod assistant;
mod reading;
mod sheets;
mod sums;
mod voyages;

use crate::val::n;
use plugin_kit::App;
use plugin_kit::serde_json::{Value, json};
use std::sync::Arc;

pub fn app() -> Arc<App> {
    App::test(crate::app::This, env!("CARGO_MANIFEST_DIR"), "ko")
}

pub fn call(app: &App, method: &str, a: Value) -> Value {
    app.call(method, &a).unwrap_or_else(|e| panic!("{method} {a}: {e:?}"))
}

pub fn fails(app: &App, method: &str, a: Value) -> String {
    app.call(method, &a).expect_err(method).1
}

#[track_caller]
pub fn near(got: &Value, want: f64) {
    assert!(got.is_number() && (n(got) - want).abs() < 0.006, "{got} is not {want}");
}

pub fn sets(all: &[(&str, Value)]) -> Value {
    all.iter().map(|(path, new)| json!({ "path": path, "new": new })).collect()
}

#[track_caller]
pub fn put(app: &App, doc: &str, all: &[(&str, Value)]) -> Value {
    let v = call(app, "doc.set", json!({ "doc": doc, "sets": sets(all) }));
    assert!(v["conflicts"].is_null(), "{v}");
    v
}

/// The sample, with the names of its four options and its open voyage.
pub struct Sample {
    pub app: Arc<App>,
    pub estimate: Value,
    pub docs: [String; 4],
    pub voyage: Value,
}

pub fn sample() -> Sample {
    let app = app();
    let got = call(&app, "sample.load", json!({}));
    let v = call(&app, "options.get", json!({ "id": got["option_id"] }));
    let docs = std::array::from_fn(|i| format!("option:{}", v["estimate"]["options"][i]["id"]));
    Sample { estimate: got["estimate_id"].clone(), docs, voyage: got["voyage_id"].clone(), app }
}

/// The same estimate as the person's own.
pub fn own() -> (Arc<App>, i64, String) {
    let s = sample();
    let got = call(&s.app, "estimates.copy", json!({ "id": s.estimate, "name": "Own" }));
    let id = got["option_id"].as_i64().unwrap();
    (s.app, id, format!("option:{id}"))
}

pub fn get(app: &App, doc: &str) -> Value {
    call(app, "doc.get", json!({ "doc": doc }))
}
