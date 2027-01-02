use crate::app::This;
use crate::greet::{self, NAME_MAX, ROWS_MAX, TEXT_MAX};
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

fn add_many(app: &App, n: usize) {
    let rows: Vec<Value> = (0..n).map(|n| json!({ "name": format!("P{n}") })).collect();
    for some in rows.chunks(ROWS_MAX) {
        call(app, "add", json!({ "rows": some }));
    }
}

#[test]
fn greets_with_defaults_and_settings() {
    let mut env = open("en").env();
    assert_eq!(greet::words(&env, " "), "Hello, everyone!");
    env.config = json!({ "greeting": "Hi", "loud": true });
    assert_eq!(greet::words(&env, "Ana"), "HI, ANA!");
    env.config = json!({ "greeting": "x".repeat(TEXT_MAX) });
    assert_eq!(greet::row(&env, "Ana", "").1.len(), TEXT_MAX);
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
fn puts_back_a_greeting_whose_id_was_given_away() {
    let app = open("en");
    let ids = call(&app, "add", json!({ "rows": [{ "name": "Ana" }] }))["ids"].clone();
    let removed = call(&app, "delete", json!({ "ids": ids }))["removed"].clone();
    assert_eq!(call(&app, "add", json!({ "rows": [{ "name": "Bo" }] }))["ids"], ids, "the case this is about");
    assert_eq!(call(&app, "restore", json!({ "removed": removed }))["n"], 1);
    let mut all = names(&app);
    all.sort();
    assert_eq!(all, ["Ana", "Bo"]);
    call(&app, "restore", json!({ "removed": [{ "id": 99, "name": "Cy", "text": "Hi", "at": 1 }] }));
    assert_eq!(names(&app)[2], "Cy");
}

#[test]
fn stores_nothing_that_is_too_much_or_broken() {
    let app = open("en");
    let rows = |n: usize| vec![json!({ "name": "Ana" }); n];
    assert!(app.call("add", &json!({ "rows": rows(ROWS_MAX + 1) })).is_err());
    let whole = json!({ "id": 1, "name": "x".repeat(NAME_MAX + 1), "text": "Hi", "at": i64::MAX });
    for removed in [json!([]), json!("Ana"), json!([whole, { "id": 2 }]), json!(vec![whole.clone(); ROWS_MAX + 1])] {
        assert!(app.call("restore", &json!({ "removed": removed })).is_err(), "{removed}");
    }
    assert!(names(&app).is_empty(), "all or none");
    call(&app, "restore", json!({ "removed": [whole] }));
    assert_eq!(names(&app)[0].len(), NAME_MAX);
    assert!(call(&app, "state", json!({}))["rows"][0]["at"].as_i64().unwrap() <= plugin_kit::now_ms(), "a time the screen can write");
    assert_eq!(call(&app, "add", json!({ "rows": rows(ROWS_MAX) }))["ids"].as_array().unwrap().len(), ROWS_MAX);
}

#[test]
fn shows_older_greetings_when_asked_for_more() {
    let app = open("en");
    add_many(&app, 210);
    let rows = |args: Value| call(&app, "state", args)["rows"].as_array().unwrap().len();
    assert_eq!((rows(json!({})), rows(json!({ "shown": 1 })), rows(json!({ "shown": 400 }))), (200, 200, 210));
}

#[test]
fn reads_the_newest_through_the_index() {
    let c = open("en").db().unwrap();
    let plan: String = c.query_row("EXPLAIN QUERY PLAN SELECT id FROM greetings ORDER BY at DESC, id DESC LIMIT 200", [], |r| r.get(3)).unwrap();
    assert!(plan.contains("greetings_newest"), "{plan}");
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
    assert_eq!(call(&app, "state", json!({}))["rows"][0]["text"], "Ana", "they had no text yet");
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
    let card = app.card("hello_sample", &json!({ "action": "clear" }), "ko").unwrap();
    assert_eq!(card["rows"][1]["value"].as_str().unwrap().lines().count(), names(&app).len() - 1, "all but the person's own");
    call(&app, "sample.clear", json!({}));
    assert_eq!(names(&app), ["나"]);
}

#[test]
fn deletes_only_what_the_card_showed() {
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
    // The card names every greeting it deletes, and one more than fits is refused.
    let rows: Vec<Value> = (0..ROWS_MAX).map(|n| json!({ "name": format!("N{n}") })).collect();
    let mut ids = call(&app, "add", json!({ "rows": rows }))["ids"].as_array().unwrap().clone();
    let card = app.card("hello_edit", &json!({ "action": "delete", "ids": ids }), "en").unwrap();
    assert!((0..ROWS_MAX).all(|n| card["rows"][1]["value"].as_str().unwrap().contains(&format!("N{n}: Hello, N{n}!"))));
    ids.push(call(&app, "add", json!({ "rows": [{ "name": "Ana" }] }))["ids"][0].clone());
    assert!(app.card("hello_edit", &json!({ "action": "delete", "ids": ids }), "en").unwrap_err().1.contains(&format!("1 to {ROWS_MAX}")));
}

#[test]
fn an_assistant_reaches_every_greeting() {
    let app = open("en");
    add_many(&app, 130);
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
    // The newest first goes by the time, not by the id.
    call(&app, "restore", json!({ "removed": [{ "id": 999, "name": "Cy", "text": "Hi", "at": 1 }] }));
    assert_eq!(page(id.clone())["greetings"][0]["name"], "Cy");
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
    assert_eq!(server.call("hello_sample", &json!({ "action": "clear" }))["isError"], true);
}

#[test]
fn notices_leave_the_plugin_name_to_the_app() {
    let texts = open("en").env().texts;
    for lang in LANGS {
        let notice = texts.t(lang, "notice.greeted", &[]);
        assert!(notice.contains("{text}") && !notice.contains(&texts.t(lang, "name", &[])), "{lang}: {notice}");
    }
}
