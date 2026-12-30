//! The tools over all modules together: what an assistant does, from finding to deleting.
use crate::app::App;
use crate::clock::tests::{app, call, contract};
use crate::tools;
use serde_json::{Value, json};
use std::sync::Arc;

fn tool(app: &Arc<App>, name: &str, a: Value) -> Value {
    tools::call(app, &format!("contracts_{name}"), &a, None, false).unwrap_or_else(|e| panic!("{name} {a}: {}", e.1))["result"].take()
}

fn refused(app: &Arc<App>, name: &str, a: Value) -> String {
    tools::call(app, &format!("contracts_{name}"), &a, None, false).unwrap_err().1
}

/// Allows the card and runs the call.
fn allowed(app: &Arc<App>, name: &str, a: Value) -> Value {
    let name = format!("contracts_{name}");
    assert!(tools::call(app, &name, &a, None, false).unwrap_err().1.contains("approval"));
    let card = tools::card(app, &name, &a, "ko").unwrap_or_else(|e| panic!("{name} {a}: {}", e.1));
    assert!(!card["title"].as_str().unwrap().starts_with("card."), "{card}");
    for r in card["rows"].as_array().unwrap() {
        assert!(!r["label"].as_str().unwrap().starts_with("card.") && !r["value"].as_str().unwrap().starts_with("card."), "{r}");
    }
    tools::call(app, &name, &a, Some(&card["stamp"]), false).unwrap_or_else(|e| panic!("{name} {a}: {}", e.1))["result"].take()
}

/// The model says nothing.
fn silent(day: &str) -> Arc<App> {
    let app = app(day);
    *crate::rpc::lock(&app.host.stand_in) = Some(Arc::new(|_: &Value| Err("no model".into())));
    app
}

#[test]
fn declares_tools_an_app_can_take() {
    let inside = tools::list(false);
    assert_eq!(inside.len(), 11);
    for t in &inside {
        let name = t["name"].as_str().unwrap();
        assert!(name.len() <= 63 && !name.contains("__") && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'), "{name}");
        for (k, p) in t["inputSchema"]["properties"].as_object().unwrap() {
            assert!(p.as_object().is_some_and(|p| !p.is_empty()), "{name}.{k} has no description");
        }
    }
    let outside = tools::list(true);
    assert!(outside.iter().all(|t| t["ask"].is_null()));
    assert!(!outside.iter().any(|t| ["contracts_remove", "contracts_settle"].contains(&t["name"].as_str().unwrap())));
}

#[test]
fn settles_only_what_the_card_showed() {
    let app = silent("2026-12-01");
    let ids = ["새벽 계약", "가온 계약"].map(|n| contract(&app, n, &[("starts", "2026-01-01"), ("ends", "2026-12-31")]));
    let works = ids.map(|id| tool(&app, "renewals", json!({ "action": "make", "contract_id": id }))["id"].clone());
    let ask = json!({ "items": [{ "id": works[0], "way": "renew" }, { "id": works[1], "way": "end" }] });
    let card = tools::card(&app, "contracts_settle", &ask, "ko").unwrap();
    assert_eq!(card["rows"][0], json!({ "label": "새벽 계약", "value": "2026-12-31 → 2027-12-31" }));
    assert_eq!(card["rows"][1]["value"], "종료 (2026-12-31)");
    assert_eq!(card["stamp"], tools::card(&app, "contracts_settle", &ask, "en").unwrap()["stamp"]);
    call(&app, "contracts.set", json!({ "id": ids[0], "key": "ends", "value": "2027-01-31", "was": "2026-12-31" }));
    assert!(tools::call(&app, "contracts_settle", &ask, Some(&card["stamp"]), false).unwrap_err().1.contains("approved any more"));
    assert_eq!(allowed(&app, "settle", ask)["n"], 2);
    let done = tool(&app, "renewals", json!({ "action": "list", "done": true }));
    assert!(done["rows"].as_array().unwrap().iter().all(|r| r["by"] == "app"));
    assert!(refused(&app, "settle", json!({ "items": [{ "id": works[0], "way": "end" }] })).contains("settled already"));
    assert!(tools::call(&app, "contracts_settle", &json!({ "items": [] }), None, true).unwrap_err().1.contains("inside the app"));
}

#[test]
fn adds_a_contract_that_waits_unless_told_otherwise() {
    let app = silent("2026-12-01");
    let fields = json!([{ "key": "ends", "value": "2027-12-31" }, { "key": "starts", "value": "2027-01-01" }, { "key": "amount", "value": "1200000", "currency": "KRW" }, { "key": "auto", "value": "1" }, { "key": "notice", "n": 3, "unit": "m" }]);
    let id = tool(&app, "save", json!({ "action": "create", "name": "온누리 공급계약", "fields": fields }))["contract_id"].clone();
    let one = tool(&app, "read", json!({ "contract_id": id }));
    assert_eq!(one["state"], "wait");
    let field = |one: &Value, key: &str| one["fields"].as_array().unwrap().iter().find(|f| f["key"] == key).unwrap().clone();
    assert_eq!((&field(&one, "notice")["value"], &field(&one, "ends")["by"]), (&json!("2027-09-30"), &json!("app")));
    tool(&app, "save", json!({ "action": "set_fields", "contract_id": id, "fields": [{ "key": "starts", "value": "2029-01-01" }, { "key": "ends", "value": "2029-12-31" }] }));
    tool(&app, "save", json!({ "action": "set_fields", "contract_id": id, "fields": [{ "key": "starts", "value": "2025-01-01" }, { "key": "ends", "value": "2025-12-31" }] }));
    assert!(refused(&app, "save", json!({ "action": "set_fields", "contract_id": id, "fields": [{ "key": "ends", "value": "2020-01-01" }] })).contains("Nothing was saved"));
    tool(&app, "save", json!({ "action": "register", "contract_ids": [id] }));
    assert_eq!(tool(&app, "find", json!({ "what": "contracts", "party": "없는 이름" }))["total"], 0);
    let found = tool(&app, "find", json!({ "what": "contracts", "status": ["past"], "from": "2025-01-01", "to": "2025-12-31", "amount_min": "1000000" }));
    assert_eq!((&found["total"], &found["contracts"][0]["fields"]["amount"]), (&json!(1), &json!("1200000 KRW")));
    let now = tool(&app, "save", json!({ "action": "create", "name": "바로 등록", "text": "바로 등록\n제1조 (목적) 이 계약은 두 회사의 물품 거래를 정한다.\n제2조 (위약금) 위약금은 대금의 10%로 한다.", "register": true }));
    let state = |id: &Value| tool(&app, "read", json!({ "job_id": id }))["state"].clone();
    for _ in 0..200 {
        if now["job_id"].is_null() || state(&now["job_id"]) != "run" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let read = tool(&app, "read", json!({ "contract_id": now["contract_id"] }));
    if read["state"] == "wait" {
        tool(&app, "save", json!({ "action": "register", "contract_ids": [now["contract_id"]] }));
    }
    let file = tool(&app, "read", json!({ "file_id": read["files"][0]["id"] }));
    assert!(file["text"].as_str().unwrap().contains("위약금") && file["next_offset"].is_null());
    assert_eq!(tool(&app, "find", json!({ "what": "text", "q": "위약금" }))["total"], 1);
}

#[test]
fn deletes_only_with_a_card() {
    let app = silent("2026-12-01");
    let folder = tool(&app, "save", json!({ "action": "add_folder", "name": "구매" }))["id"].clone();
    let id = contract(&app, "지울 계약", &[]);
    tool(&app, "save", json!({ "action": "move", "contract_ids": [id], "folder_id": folder }));
    let ask = json!({ "what": "folder", "ids": [folder] });
    let card = tools::card(&app, "contracts_remove", &ask, "ko").unwrap();
    assert_eq!((&card["rows"][1]["value"], &card["rows"][2]["value"]), (&json!("구매"), &json!("1")));
    allowed(&app, "remove", ask);
    allowed(&app, "remove", json!({ "what": "alert", "ids": [1] }));
    allowed(&app, "remove", json!({ "what": "rule", "ids": [1] }));
    allowed(&app, "remove", json!({ "what": "contract", "ids": [id] }));
    assert!(refused(&app, "remove", json!({ "what": "contract", "ids": [id] })).contains("No contract"));
}

#[test]
fn asks_before_a_rule_writes_by_itself() {
    let app = silent("2026-12-01");
    let id = tool(&app, "alerts", json!({ "action": "save_rule", "name": "두 달 전", "days": 60 }))["id"].clone();
    allowed(&app, "alerts", json!({ "action": "rule_auto_on", "id": id }));
    let rule = |app: &Arc<App>| tool(app, "alerts", json!({ "action": "rules" }))["rules"][1].clone();
    assert_eq!((&rule(&app)["auto"], &rule(&app)["n"]), (&json!(true), &json!(60)));
    tool(&app, "alerts", json!({ "action": "turn_rule", "id": id, "on": false }));
    assert!(refused(&app, "alerts", json!({ "action": "turn_rule", "id": id, "on": true })).contains("rule_auto_on"));
    let made = tool(&app, "alerts", json!({ "action": "save_alert", "alert_kind": "event", "name": "보험 서류", "date": "2099-01-15", "points": [{ "n": 7, "side": "before" }] }));
    assert_eq!(made["next"], "2099-01-08");
}

/// Needs all three servers put together.
#[test]
fn reviews_and_drafts_from_start_to_file() {
    let app = silent("2026-12-01");
    let draft = tool(&app, "draft", json!({ "action": "start", "form": "nda", "answers": { "a_name": "누리상사", "b_name": "온빛바이오" } }));
    assert!(draft["text"]["text"].as_str().unwrap().contains("온빛바이오") && !draft["gaps"].as_array().unwrap().is_empty());
    let id = tool(&app, "review", json!({ "action": "start", "draft_id": draft["id"] }))["id"].clone();
    let text = tool(&app, "review", json!({ "action": "text", "id": id }))["text"].as_str().unwrap().to_string();
    let old = text.lines().filter_map(|l| l.split_once(": ")).map(|l| l.1).find(|l| l.chars().count() > 20).unwrap();
    let issue = tool(&app, "review", json!({ "action": "add_issue", "id": id, "risk": "high", "title": "짧다", "problem": "기간이 짧다", "old": old, "new": "이 글로 바꾼다." }))["id"].clone();
    tool(&app, "review", json!({ "action": "confirm", "issue_id": issue }));
    assert!(tool(&app, "review", json!({ "action": "text", "id": id }))["text"].as_str().unwrap().contains("이 글로 바꾼다."));
    allowed(&app, "review", json!({ "action": "reopen", "issue_id": issue }));
    assert!(!tool(&app, "review", json!({ "action": "text", "id": id }))["text"].as_str().unwrap().contains("이 글로 바꾼다."));
    tool(&app, "review", json!({ "action": "save_version", "id": id, "name": "두 번째" }));
    let out = tools::call(&app, "contracts_export", &json!({ "what": "review", "id": id }), None, false).unwrap();
    assert!(out["files"][0].as_str().unwrap().starts_with("out/"));
    let written = tool(&app, "draft", json!({ "action": "write", "text": "간단한 약속\n제1조 (목적) 서로 돕는다.\n제2조 (기간) [   ]" }));
    assert_eq!(written["gaps"].as_array().unwrap().len(), 1);
    allowed(&app, "draft", json!({ "action": "reset", "id": draft["id"] }));
}

#[test]
fn makes_and_clears_the_sample() {
    let app = silent("2026-12-01");
    tool(&app, "sample", json!({}));
    let lists = tool(&app, "find", json!({ "what": "lists" }));
    assert!(lists["sample"].as_i64().unwrap() > 0 && lists["guide_for_type"].is_string());
    assert!(tool(&app, "renewals", json!({ "action": "list" }))["wait"].as_i64().unwrap() > 0);
    allowed(&app, "remove", json!({ "what": "sample" }));
    assert_eq!(tool(&app, "find", json!({ "what": "contracts" }))["total"], 0);
}
