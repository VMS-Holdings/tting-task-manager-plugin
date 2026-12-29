use crate::app::App;
use crate::mcp::Server;
use crate::rpc::lock;
use crate::{LANGS, find_app_env, greet, tools};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// Puts `answer` in place of the app's model.
fn answers(app: &App, answer: Value) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer }))));
}

fn names(app: &App) -> Vec<String> {
    call(app, "state", json!({}))["rows"].as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap().to_string()).collect()
}

#[test]
fn greets_with_defaults_and_settings() {
    let texts = App::test("en").env().texts;
    assert_eq!(greet::words(&json!({ "greeting": "" }), &texts, "en", " "), "Hello, everyone!");
    assert_eq!(greet::words(&json!({ "greeting": "Hi", "loud": true }), &texts, "en", "Ana"), "HI, ANA!");
}

#[test]
fn saves_undoes_deletes_and_restores() {
    let app = App::test("en");
    let saved = call(&app, "add", json!({ "rows": [{ "name": "Ana", "text": "Hi Ana" }, { "name": "Bo", "text": "" }] }));
    assert_eq!(names(&app), ["Bo", "Ana"]);
    assert_eq!(call(&app, "state", json!({}))["rows"][0]["text"], "Hello, Bo!");
    let removed = call(&app, "delete", json!({ "ids": [saved["ids"][0]] }))["removed"].clone();
    assert_eq!(names(&app), ["Bo"]);
    call(&app, "restore", json!({ "removed": removed }));
    assert_eq!(names(&app), ["Bo", "Ana"]);
    let last = call(&app, "add", json!({ "rows": [{ "name": "Cy" }] }));
    assert_eq!(call(&app, "undo", json!({ "batch": last["batch"] }))["n"], 1);
    assert_eq!(names(&app), ["Bo", "Ana"]);
}

#[test]
fn keeps_greetings_of_the_first_versions() {
    let app = App::test("en");
    let path = app.env().db;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch(include_str!("../migrations/0001_greetings.sql")).unwrap();
    old.execute_batch("INSERT INTO greetings (name, at) VALUES ('Ana', 1); PRAGMA user_version = 1").unwrap();
    drop(old);
    assert_eq!(names(&app), ["Ana"]);
}

#[test]
fn marks_a_name_the_model_made_up() {
    let app = App::test("en");
    answers(&app, json!({ "rows": [{ "name": "Ana", "greeting": "Good luck today, Ana!" }, { "name": "Zed", "greeting": "Hi Zed" }, { "name": "", "greeting": "x" }] }));
    let read = call(&app, "read", json!({ "text": "ana has an exam today" }));
    assert_eq!(read["by"], "model");
    assert_eq!(read["rows"], json!([{ "name": "Ana", "text": "Good luck today, Ana!", "check": false }, { "name": "Zed", "text": "Hi Zed", "check": true }]));
}

#[test]
fn reads_by_simple_rules_without_the_model() {
    let app = App::test("en");
    let read = call(&app, "read", json!({ "text": "Ana, Bo\nCy" }));
    assert_eq!((&read["by"], read["rows"].as_array().unwrap().len()), (&json!("rules"), 3));
    assert_eq!(read["rows"][2], json!({ "name": "Cy", "text": "Hello, Cy!", "check": false }));
    assert_eq!(app.call("read", &json!({ "text": " " })).unwrap_err().1, "error.nothing");
    assert_eq!(app.call("read", &json!({ "text": "a".repeat(2001) })).unwrap_err().1, "error.too_long");
}

#[test]
fn adds_the_sample_once_and_clears_only_the_sample() {
    let app = App::test("ko");
    call(&app, "add", json!({ "rows": [{ "name": "나" }] }));
    assert_eq!(call(&app, "sample.load", json!({}))["added"], true);
    assert_eq!(call(&app, "sample.load", json!({}))["added"], false);
    assert!(names(&app).len() > 1);
    call(&app, "sample.clear", json!({}));
    assert_eq!(names(&app), ["나"]);
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = App::test("en");
    let ids = call(&app, "add", json!({ "rows": [{ "name": "Ana" }, { "name": "Bo" }] }))["ids"].clone();
    let args = json!({ "action": "delete", "ids": ids });
    assert!(tools::call(&app, "hello_edit", &args, None, false).unwrap_err().1.contains("approval"));
    let card = tools::card(&app, "hello_edit", &args, "ko").unwrap();
    assert_eq!(card["rows"][0]["value"], "2");
    call(&app, "delete", json!({ "ids": [ids[0]] }));
    assert!(tools::call(&app, "hello_edit", &args, Some(&card["stamp"]), false).is_err());
    let args = json!({ "action": "delete", "ids": [ids[1]] });
    let card = tools::card(&app, "hello_edit", &args, "ko").unwrap();
    tools::call(&app, "hello_edit", &args, Some(&card["stamp"]), false).unwrap();
    assert!(names(&app).is_empty());
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = App::test("en");
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    assert!(tools::list(true).iter().all(|t| t["ask"].is_null()));
    assert_eq!(tools::list(false)[2]["ask"], json!(["delete", "clear_sample"]));
    let said = server.call("hello_greet", &json!({ "name": "Ana" }));
    assert_eq!(said["content"][0]["text"], "Hello, Ana!");
    call(&app, "sample.load", json!({}));
    assert_eq!(server.call("hello_edit", &json!({ "action": "clear_sample" }))["isError"], true);
    assert_eq!(server.call("hello_nothing", &json!({}))["isError"], true);
}

#[test]
fn notices_leave_the_plugin_name_to_the_app() {
    let texts = crate::text::Texts::load(Path::new(env!("CARGO_MANIFEST_DIR")));
    for lang in LANGS {
        let notice = texts.t(lang, "notice.greeted", &[]);
        assert!(notice.contains("{text}") && !notice.contains(&texts.t(lang, "name", &[])), "{lang}: {notice}");
    }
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
