use crate::app::This;
use crate::greet;
use plugin_kit::mcp::Server;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, LANGS, rusqlite};
use std::sync::Arc;

fn open(lang: &str) -> Arc<App> {
    App::test(This, env!("CARGO_MANIFEST_DIR"), lang)
}

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// Puts `answer` in place of the app's model.
fn answers(app: &App, answer: Value) {
    app.host.stand_in(move |_, _| Ok(json!({ "value": answer })));
}

fn names(app: &App) -> Vec<String> {
    call(app, "state", json!({}))["rows"].as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap().to_string()).collect()
}

#[test]
fn greets_with_defaults_and_settings() {
    let mut env = open("en").env();
    assert_eq!(greet::words(&env, " "), "Hello, everyone!");
    env.config = json!({ "greeting": "Hi", "loud": true });
    assert_eq!(greet::words(&env, "Ana"), "HI, ANA!");
}

#[test]
fn saves_undoes_deletes_and_restores() {
    let app = open("en");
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
    let app = open("en");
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
    let app = open("en");
    answers(&app, json!({ "rows": [{ "name": "Ana", "greeting": "Good luck today, Ana!" }, { "name": "Zed", "greeting": "Hi Zed" }, { "name": "", "greeting": "x" }] }));
    let read = call(&app, "read", json!({ "text": "ana has an exam today" }));
    assert_eq!(read["by"], "model");
    assert_eq!(read["rows"], json!([{ "name": "Ana", "text": "Good luck today, Ana!", "check": false }, { "name": "Zed", "text": "Hi Zed", "check": true }]));
}

#[test]
fn reads_by_simple_rules_without_the_model() {
    let app = open("en");
    let read = call(&app, "read", json!({ "text": "Ana, Bo\nCy" }));
    assert_eq!((&read["by"], read["rows"].as_array().unwrap().len()), (&json!("rules"), 3));
    assert_eq!(read["rows"][2], json!({ "name": "Cy", "text": "Hello, Cy!", "check": false }));
    assert_eq!(app.call("read", &json!({ "text": " " })).unwrap_err().1, "error.nothing");
    assert_eq!(app.call("read", &json!({ "text": "a".repeat(2001) })).unwrap_err().1, "error.too_long");
}

#[test]
fn adds_the_sample_once_and_clears_only_the_sample() {
    let app = open("ko");
    call(&app, "add", json!({ "rows": [{ "name": "나" }] }));
    assert_eq!(call(&app, "sample.load", json!({}))["added"], true);
    assert_eq!(call(&app, "sample.load", json!({}))["added"], false);
    assert!(names(&app).len() > 1);
    call(&app, "sample.clear", json!({}));
    assert_eq!(names(&app), ["나"]);
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = open("en");
    let ids = call(&app, "add", json!({ "rows": [{ "name": "Ana" }, { "name": "Bo" }] }))["ids"].clone();
    let args = json!({ "action": "delete", "ids": ids });
    assert!(app.tool("hello_edit", &args, None, false).unwrap_err().1.contains("approval"));
    let card = app.card("hello_edit", &args, "ko").unwrap();
    assert_eq!(card["rows"][0]["value"], "2");
    call(&app, "delete", json!({ "ids": [ids[0]] }));
    assert!(app.tool("hello_edit", &args, Some(&card["stamp"]), false).is_err());
    let args = json!({ "action": "delete", "ids": [ids[1]] });
    let card = app.card("hello_edit", &args, "ko").unwrap();
    app.tool("hello_edit", &args, Some(&card["stamp"]), false).unwrap();
    assert!(names(&app).is_empty());
}

#[test]
fn an_assistant_reaches_every_greeting() {
    let app = open("en");
    let rows: Vec<Value> = (0..130).map(|n| json!({ "name": format!("P{n}") })).collect();
    call(&app, "add", json!({ "rows": rows }));
    let page = |before: Value| app.tool("hello_greetings", &json!({ "before": before }), None, false).unwrap()["result"].clone();
    let first = page(Value::Null);
    assert_eq!((first["greetings"].as_array().unwrap().len(), &first["more"]), (100, &json!(true)));
    let rest = page(first["greetings"][99]["id"].clone());
    assert_eq!((rest["greetings"].as_array().unwrap().len(), &rest["more"]), (30, &json!(false)));
    assert!(app.tool("hello_greetings", &json!({ "before": 0 }), None, false).is_err());
    let id = rest["greetings"][29]["id"].clone();
    let reword = |ids: Value, text: &str| app.tool("hello_edit", &json!({ "action": "reword", "ids": ids, "text": text }), None, false);
    assert_eq!(reword(json!([id]), "Good morning, P0!").unwrap()["result"]["was"], "Hello, P0!");
    assert_eq!(page(first["greetings"][99]["id"].clone())["greetings"][29]["text"], "Good morning, P0!");
    assert!(reword(json!([id]), " ").is_err() && reword(json!([id, id]), "x").is_err() && reword(json!([0]), "x").is_err());
}

#[test]
fn every_part_of_the_screen_is_declared() {
    let app = open("en");
    assert_eq!(app.problems(), Vec::<String>::new());
    assert_eq!(app.contract()["asks"], json!(["delete", "sample.clear"]));
}

#[test]
fn greets_for_an_assistant_outside_the_app() {
    let app = open("en");
    let server = Server(app.clone());
    assert_eq!(server.call("hello_greet", &json!({ "name": "Ana" }))["content"][0]["text"], "Hello, Ana!");
    assert_eq!(server.call("hello_greet", &json!({ "name": "Bo", "text": "Good luck today, Bo!" }))["content"][0]["text"], "Good luck today, Bo!");
    call(&app, "sample.load", json!({}));
    assert_eq!(server.call("hello_edit", &json!({ "action": "clear_sample" }))["isError"], true);
}

#[test]
fn notices_leave_the_plugin_name_to_the_app() {
    let texts = open("en").env().texts;
    for lang in LANGS {
        let notice = texts.t(lang, "notice.greeted", &[]);
        assert!(notice.contains("{text}") && !notice.contains(&texts.t(lang, "name", &[])), "{lang}: {notice}");
    }
}
