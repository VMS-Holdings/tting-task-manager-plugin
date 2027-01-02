//! The plugin as the screen and the assistant see it.
use crate::app::App;
use crate::find_app_env;
use crate::rpc::lock;
use serde_json::{Value, json};
use std::sync::Arc;

mod exchange;
mod imports;
mod resumes;
mod stored;
mod suggestions;
mod tools;

/// Lays the paper with the fonts kept outside this folder, the way the bundle has them inside.
pub fn fonts() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let dir = std::env::temp_dir().join(format!("resume-bundle-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("ui")).unwrap();
        #[cfg(unix)]
        {
            assert!(std::process::Command::new("node").arg("fonts.mjs").current_dir(here).status().is_ok_and(|s| s.success()));
            std::os::unix::fs::symlink(here.join("../../target/fonts"), dir.join("ui/fonts")).unwrap();
            std::os::unix::fs::symlink(here.join("locales"), dir.join("locales")).unwrap();
        }
        crate::paper::init(&dir);
    });
}

pub fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// Puts `answer` in place of the app's model.
pub fn answers(app: &App, answer: Value) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer }))));
}

/// Answers and keeps what was asked.
pub fn listens(app: &App, answer: Value) -> Arc<std::sync::Mutex<Vec<Value>>> {
    let asked = Arc::new(std::sync::Mutex::new(vec![]));
    let kept = asked.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        lock(&kept).push(p.clone());
        Ok(json!({ "value": answer }))
    }));
    asked
}

pub fn make(app: &App, name: &str) -> i64 {
    call(app, "create", json!({ "name": name, "lang": "ko" }))["id"].as_i64().unwrap()
}

/// A job, saved. Gives its number.
pub fn job(app: &App, id: i64, role: &str, company: &str, start: &str, did: &[&str]) -> i64 {
    let args = json!({ "id": id, "section": "experience", "entry": null, "f": { "role": role, "company": company, "start": start }, "did": did });
    call(app, "entry.save", args)["id"].as_i64().unwrap()
}

pub fn jobs(open: &Value) -> Vec<String> {
    let sections = open["doc"]["sections"].as_array().unwrap();
    let of = sections.iter().find(|s| s["kind"] == "experience").unwrap();
    of["entries"].as_array().unwrap().iter().map(|e| e["f"]["company"].as_str().unwrap().to_string()).collect()
}

#[test]
fn reads_the_variables_of_either_app() {
    for prefix in ["TTING_TASK_MANAGER_", "TTING_OS_"] {
        let read = |key: &str| (key == format!("{prefix}PLUGIN_DB")).then(|| prefix.into());
        assert_eq!(find_app_env("PLUGIN_DB", read).as_deref(), Some(prefix));
    }
    let empty_first = |key: &str| Some(if key.starts_with("TTING_OS_") { "os" } else { "" }.to_string());
    assert_eq!(find_app_env("PLUGIN_DB", empty_first).as_deref(), Some("os"));
    assert_eq!(find_app_env("PLUGIN_DB", |_| None), None);
}
