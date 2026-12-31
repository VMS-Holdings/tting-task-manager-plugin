use crate::app::This;
use plugin_kit::App;
use plugin_kit::serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

mod decks;
mod fixes;
mod making;
mod rules;
mod tools;

/// As the app starts it: jobs run on threads of their own.
fn open(lang: &str) -> Arc<App> {
    let app = App::test(This::default(), env!("CARGO_MANIFEST_DIR"), lang);
    app.plugin().started(&app);
    app
}

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fault(app: &App, method: &str, args: Value) -> String {
    match app.call(method, &args) {
        Err(e) => e.1,
        Ok(v) => panic!("{method} should have failed: {v}"),
    }
}

fn wait(app: &App, job: &Value) -> Value {
    let key = job["key"].as_str().expect("a job").to_string();
    for _ in 0..600 {
        let j = call(app, "job", json!({ "key": key }));
        if j["state"] != "running" {
            return j;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("{key} does not end");
}

/// The ids of the slides of a deck.
fn order(app: &App, deck: &Value) -> Vec<i64> {
    call(app, "deck.get", json!({ "id": deck }))["order"].as_array().unwrap().iter().map(|i| i.as_i64().unwrap()).collect()
}

fn titles(app: &App, deck: &Value) -> Vec<String> {
    let d = call(app, "deck.get", json!({ "id": deck }));
    d["order"].as_array().unwrap().iter().map(|id| d["marks"][id.to_string()]["title"].as_str().unwrap().to_string()).collect()
}
