use crate::app::App;
use crate::mcp::Server;
use crate::{LANGS, find_app_env, tools};
use serde_json::json;
use std::path::Path;

mod stored;

#[test]
fn offers_only_what_needs_no_card_outside_the_app() {
    let server = Server(App::test("en"));
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    assert!(tools::list(true).iter().all(|t| t["ask"].is_null()));
    assert_eq!(server.call("contracts_nothing", &json!({}))["isError"], true);
}

#[test]
fn notices_are_plain_and_leave_the_plugin_name_to_the_app() {
    let texts = crate::text::Texts::load(Path::new(env!("CARGO_MANIFEST_DIR")));
    for lang in LANGS {
        let all: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{}/locales/{lang}.json", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap();
        for (key, text) in all["notice"].as_object().unwrap() {
            let text = text.as_str().unwrap();
            assert!(!text.starts_with(&texts.t(lang, "name", &[])), "{lang} {key}");
            let names: Vec<&str> = text.split('{').skip(1).map(|p| p.split_once('}').unwrap().0).collect();
            assert!(names.iter().all(|n| ["n", "fail", "name", "date"].contains(n)), "{lang} {key}: the app fills in only names");
        }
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
