//! The tools over all modules together: what an assistant does, from finding to deleting.
use super::{DATA, LEFT_OUT, TOOLS, contract as told};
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
fn settles_only_what_the_card_showed() {
    let app = silent("2026-12-01");
    let ids = ["새벽 계약", "가온 계약"].map(|n| contract(&app, n, &[("starts", "2026-01-01"), ("ends", "2026-12-31")]));
    let works = ids.map(|id| tool(&app, "edit_renewal", json!({ "action": "make", "contract_id": id }))["id"].clone());
    let ask = json!({ "action": "settle", "items": [{ "id": works[0], "way": "renew" }, { "id": works[1], "way": "end" }] });
    let card = tools::card(&app, "contracts_edit_renewal", &ask, "ko").unwrap();
    assert_eq!(card["rows"][0], json!({ "label": "새벽 계약", "value": "2026-12-31 → 2027-12-31" }));
    assert_eq!(card["rows"][1]["value"], "종료 (2026-12-31)");
    assert_eq!(card["stamp"], tools::card(&app, "contracts_edit_renewal", &ask, "en").unwrap()["stamp"]);
    call(&app, "contracts.set", json!({ "id": ids[0], "key": "ends", "value": "2027-01-31", "was": "2026-12-31" }));
    assert!(tools::call(&app, "contracts_edit_renewal", &ask, Some(&card["stamp"]), false).unwrap_err().1.contains("approved any more"));
    assert_eq!(allowed(&app, "edit_renewal", ask)["n"], 2);
    let done = tool(&app, "renewals", json!({ "what": "list", "done": true }));
    assert!(done["rows"].as_array().unwrap().iter().all(|r| r["by"] == "app"));
    assert!(refused(&app, "edit_renewal", json!({ "action": "settle", "items": [{ "id": works[0], "way": "end" }] })).contains("settled already"));
    assert!(tools::call(&app, "contracts_edit_renewal", &json!({ "action": "settle", "items": [{ "id": works[0], "way": "end" }] }), None, true).unwrap_err().1.contains("inside the app"));
}

#[test]
fn adds_a_contract_that_waits_unless_told_otherwise() {
    let app = silent("2026-12-01");
    let fields = json!([{ "key": "ends", "value": "2027-12-31" }, { "key": "starts", "value": "2027-01-01" }, { "key": "amount", "value": "1200000", "currency": "KRW" }, { "key": "auto", "value": "1" }, { "key": "notice", "n": 3, "unit": "m" }]);
    let id = tool(&app, "edit", json!({ "action": "create", "name": "온누리 공급계약", "fields": fields }))["contract_id"].clone();
    let one = tool(&app, "read", json!({ "contract_id": id }));
    assert_eq!(one["state"], "wait");
    let field = |one: &Value, key: &str| one["fields"].as_array().unwrap().iter().find(|f| f["key"] == key).unwrap().clone();
    assert_eq!((&field(&one, "notice")["value"], &field(&one, "ends")["by"]), (&json!("2027-09-30"), &json!("app")));
    tool(&app, "edit", json!({ "action": "set_fields", "contract_id": id, "fields": [{ "key": "starts", "value": "2029-01-01" }, { "key": "ends", "value": "2029-12-31" }] }));
    tool(&app, "edit", json!({ "action": "set_fields", "contract_id": id, "fields": [{ "key": "starts", "value": "2025-01-01" }, { "key": "ends", "value": "2025-12-31" }] }));
    assert!(refused(&app, "edit", json!({ "action": "set_fields", "contract_id": id, "fields": [{ "key": "ends", "value": "2020-01-01" }] })).contains("Nothing was saved"));
    tool(&app, "edit", json!({ "action": "register", "contract_ids": [id] }));
    assert_eq!(tool(&app, "find", json!({ "what": "contracts", "party": "없는 이름" }))["total"], 0);
    let found = tool(&app, "find", json!({ "what": "contracts", "status": ["past"], "from": "2025-01-01", "to": "2025-12-31", "amount_min": "1000000" }));
    assert_eq!((&found["total"], &found["contracts"][0]["fields"]["amount"]), (&json!(1), &json!("1200000 KRW")));
    let now = tool(&app, "edit", json!({ "action": "create", "name": "바로 등록", "text": "바로 등록\n제1조 (목적) 이 계약은 두 회사의 물품 거래를 정한다.\n제2조 (위약금) 위약금은 대금의 10%로 한다.", "register": true }));
    let state = |id: &Value| tool(&app, "job", json!({ "job_id": id }))["state"].clone();
    for _ in 0..200 {
        if now["job_id"].is_null() || state(&now["job_id"]) != "run" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let read = tool(&app, "read", json!({ "contract_id": now["contract_id"] }));
    if read["state"] == "wait" {
        tool(&app, "edit", json!({ "action": "register", "contract_ids": [now["contract_id"]] }));
    }
    let file = tool(&app, "files", json!({ "file_id": read["files"][0]["id"] }));
    assert!(file["text"].as_str().unwrap().contains("위약금") && file["next_offset"].is_null());
    assert_eq!(tool(&app, "find", json!({ "what": "text", "q": "위약금" }))["total"], 1);
}

#[test]
fn deletes_only_with_a_card() {
    let app = silent("2026-12-01");
    let folder = tool(&app, "edit_folder", json!({ "action": "add", "name": "구매" }))["id"].clone();
    let id = contract(&app, "지울 계약", &[]);
    tool(&app, "edit", json!({ "action": "move", "contract_ids": [id], "folder_id": folder }));
    let ask = json!({ "action": "delete", "folder_ids": [folder] });
    let card = tools::card(&app, "contracts_edit_folder", &ask, "ko").unwrap();
    assert_eq!((&card["rows"][1]["value"], &card["rows"][2]["value"]), (&json!("구매"), &json!("1")));
    allowed(&app, "edit_folder", ask);
    allowed(&app, "edit_alert", json!({ "action": "delete", "ids": [1] }));
    allowed(&app, "edit_rule", json!({ "action": "delete", "ids": [1] }));
    allowed(&app, "edit", json!({ "action": "delete", "contract_ids": [id] }));
    assert!(refused(&app, "edit", json!({ "action": "delete", "contract_ids": [id] })).contains("No contract"));
}

#[test]
fn asks_before_a_rule_writes_by_itself() {
    let app = silent("2026-12-01");
    let id = tool(&app, "edit_rule", json!({ "action": "add", "name": "두 달 전", "days": 60 }))["id"].clone();
    allowed(&app, "edit_rule", json!({ "action": "auto_on", "id": id }));
    let rule = |app: &Arc<App>| tool(app, "rules", json!({}))["rules"][1].clone();
    assert_eq!((&rule(&app)["auto"], &rule(&app)["n"]), (&json!(true), &json!(60)));
    tool(&app, "edit_rule", json!({ "action": "turn", "id": id, "on": false }));
    assert!(refused(&app, "edit_rule", json!({ "action": "turn", "id": id, "on": true })).contains("auto_on"));
    let made = tool(&app, "edit_alert", json!({ "action": "add", "alert_kind": "event", "name": "보험 서류", "date": "2099-01-15", "points": [{ "n": 7, "side": "before" }] }));
    assert_eq!(made["next"], "2099-01-08");
}

/// Needs all three servers put together.
#[test]
fn reviews_and_drafts_from_start_to_file() {
    let app = silent("2026-12-01");
    let draft = tool(&app, "edit_draft", json!({ "action": "start", "form": "nda", "answers": { "a_name": "누리상사", "b_name": "온빛바이오" } }));
    assert!(draft["text"]["text"].as_str().unwrap().contains("온빛바이오") && !draft["gaps"].as_array().unwrap().is_empty());
    let id = tool(&app, "edit_review", json!({ "action": "start", "draft_id": draft["id"] }))["id"].clone();
    let text = tool(&app, "reviews", json!({ "what": "text", "id": id }))["text"].as_str().unwrap().to_string();
    let old = text.lines().filter_map(|l| l.split_once(": ")).map(|l| l.1).find(|l| l.chars().count() > 20).unwrap();
    let issue = tool(&app, "edit_issue", json!({ "action": "add", "id": id, "risk": "high", "title": "짧다", "problem": "기간이 짧다", "old": old, "new": "이 글로 바꾼다." }))["id"].clone();
    tool(&app, "edit_issue", json!({ "action": "confirm", "issue_id": issue }));
    assert!(tool(&app, "reviews", json!({ "what": "text", "id": id }))["text"].as_str().unwrap().contains("이 글로 바꾼다."));
    allowed(&app, "edit_issue", json!({ "action": "reopen", "issue_id": issue }));
    assert!(!tool(&app, "reviews", json!({ "what": "text", "id": id }))["text"].as_str().unwrap().contains("이 글로 바꾼다."));
    tool(&app, "edit_review", json!({ "action": "save_version", "id": id, "name": "두 번째" }));
    let out = tools::call(&app, "contracts_export", &json!({ "what": "review", "id": id }), None, false).unwrap();
    assert!(out["files"][0].as_str().unwrap().starts_with("out/"));
    let written = tool(&app, "edit_draft", json!({ "action": "write", "text": "간단한 약속\n제1조 (목적) 서로 돕는다.\n제2조 (기간) [   ]" }));
    assert_eq!(written["gaps"].as_array().unwrap().len(), 1);
    allowed(&app, "edit_draft", json!({ "action": "reset", "id": draft["id"] }));
}

#[test]
fn makes_and_clears_the_sample() {
    let app = silent("2026-12-01");
    tool(&app, "sample", json!({ "action": "add" }));
    assert!(tool(&app, "settings", json!({}))["sample"].as_i64().unwrap() > 0 && tool(&app, "types", json!({}))["guide"].is_string());
    assert!(tool(&app, "renewals", json!({ "what": "list" }))["wait"].as_i64().unwrap() > 0);
    allowed(&app, "sample", json!({ "action": "clear" }));
    assert_eq!(tool(&app, "find", json!({ "what": "contracts" }))["total"], 0);
}

#[test]
fn shows_the_desktop_no_name_no_party_and_no_amount() {
    let app = silent("2026-12-01");
    assert_eq!(call(&app, "glance", json!({}))["first"], true);
    let day = |n: i64| crate::dates::add_days(chrono::Local::now().date_naive(), n).map(crate::dates::iso).unwrap();
    let id = contract(&app, "온누리 비밀 계약", &[("party", "온누리"), ("amount", "987654321"), ("ends", &day(40))]);
    contract(&app, "지난 계약", &[("ends", &day(-3))]);
    tool(&app, "edit_renewal", json!({ "action": "make", "contract_id": id }));
    tool(&app, "edit", json!({ "action": "create", "name": "확인할 계약" }));
    let now = call(&app, "glance", json!({}));
    assert_eq!((&now["wait"], &now["works_total"], &now["works"][0]["dleft"], &now["ends_total"], &now["ends"][0]["id"]), (&json!(1), &json!(1), &json!(40), &json!(1), &json!(id)));
    assert_eq!(now["ends"][0]["dleft"], tool(&app, "overview", json!({ "what": "home" }))["soon"][0]["dleft"]);
    assert!(["온누리", "계약\"", "987654321"].iter().all(|w| !now.to_string().contains(w)), "{now}");
    assert_eq!(call(&app, "rev", json!({}))["rev"], now["rev"]);
}

// ---------- the contract with the app ----------

#[test]
fn reaches_every_method_and_every_table() {
    let app = silent("2026-12-01");
    let data = std::env::temp_dir().join(format!("contracts-told-{}", std::process::id()));
    let answer = app.handle("activate", &json!({ "host": { "data_dir": data, "db_path": app.env().db, "lang": "ko", "config": {}, "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    let methods: Vec<&str> = answer["methods"].as_array().unwrap().iter().map(|m| m.as_str().unwrap()).collect();
    let covers: Vec<&str> = TOOLS.iter().flat_map(|t| t.acts).flat_map(|a| a.covers).copied().collect();
    for m in &methods {
        assert_ne!(covers.contains(m), LEFT_OUT.iter().any(|l| l.0 == *m), "{m}");
    }
    assert!(covers.iter().chain(LEFT_OUT.iter().map(|l| &l.0)).all(|m| methods.contains(m)));
    let mut tables = crate::db::all(&app.db().unwrap(), "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'", [], |r| r.get::<_, String>(0)).unwrap();
    let mut named: Vec<String> = DATA.iter().map(|d| d.0.to_string()).collect();
    tables.sort();
    named.sort();
    assert_eq!(tables, named);
    for (table, reads, changes, why) in DATA {
        let of = |name: &str| TOOLS.iter().find(|t| t.name == name).unwrap_or_else(|| panic!("{table}: {name}"));
        assert!(reads.iter().all(|t| of(t).reads()) && changes.iter().all(|t| !of(t).reads()), "{table}");
        assert!(!why.is_empty() || !reads.is_empty() && !changes.is_empty(), "{table}");
    }
}

#[test]
fn asks_for_what_cannot_be_taken_back() {
    let asks = told()["asks"].clone();
    let mut asks: Vec<&str> = asks.as_array().unwrap().iter().map(|m| m.as_str().unwrap()).collect();
    asks.sort();
    let want = [
        "alerts.delete", "chats.delete", "contracts.delete", "drafts.delete", "drafts.reset", "fields.delete", "fields.fill", "files.delete", "folders.delete", "issues.reopen", "read.apply", "reviews.delete", "reviews.restart",
        "rules.delete", "sample.clear", "sort.apply", "types.delete", "works.settle",
    ];
    assert_eq!(asks, want);
}

#[test]
fn declares_tools_an_app_can_take() {
    let inside = tools::list(false);
    for t in &inside {
        let name = t["name"].as_str().unwrap();
        assert!(name.len() <= 63 && !name.contains("__") && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'), "{name}");
        for (k, p) in t["inputSchema"]["properties"].as_object().unwrap() {
            assert!(p.as_object().is_some_and(|p| !p.is_empty()), "{name}.{k} has no description");
        }
    }
    let outside = tools::list(true);
    assert!(outside.iter().all(|t| t["ask"].is_null()));
    let gone: Vec<&str> = inside.iter().map(|t| t["name"].as_str().unwrap()).filter(|n| !outside.iter().any(|t| t["name"] == **n)).collect();
    assert_eq!(gone, ["contracts_edit_import", "contracts_edit_chat"]);
    for t in &outside {
        let acts = t["inputSchema"]["properties"]["action"]["enum"].clone();
        assert!(!acts.as_array().into_iter().flatten().any(|a| a == "delete" || a == "settle"), "{t}");
    }
}

#[test]
fn takes_only_what_a_tool_knows() {
    let app = silent("2026-12-01");
    let id = contract(&app, "하나", &[("ends", "2026-12-31")]);
    let why = |name: &str, a: Value, part: &str| {
        let said = refused(&app, name, a.clone());
        assert!(said.contains(part), "{name} {a}: {said}");
    };
    why("folders", json!({ "folder": 1 }), "`folder`");
    why("edit", json!({ "action": "move", "contract_ids": [id], "folder_id": 1, "to": 1 }), "`to`");
    why("edit", json!({ "action": "move", "contract_ids": [id.to_string()], "folder_id": 1 }), "whole number");
    why("edit", json!({ "action": "move", "contract_ids": id, "folder_id": 1 }), "a list");
    why("edit", json!({ "action": "move", "contract_ids": [id], "folder_id": 99 }), "contracts_folders");
    why("edit", json!({ "action": "create", "name": "둘", "register": "false" }), "true or false");
    why("edit", json!({ "action": "set_fields", "contract_id": id, "fields": [{ "key": "ends", "val": "2027-01-01" }] }), "`val`");
    why("edit", json!({ "action": "set_fields", "contract_id": id, "fields": [{ "key": "amount", "value": 100 }] }), "`value` must be a text");
    why("edit", json!({ "action": "set_fields", "contract_id": id, "fields": [{ "key": "amount", "value": "100" }, { "key": "price", "value": "1" }] }), "No field `price`");
    why("edit", json!({ "action": "set_fields", "contract_id": id }), "at least one");
    why("find", json!({ "what": "contracts", "sort": "date" }), "No field `date`");
    why("find", json!({ "what": "contracts", "from": "2026-02-30" }), "real day");
    why("find", json!({ "what": "contracts", "status": ["over"] }), "one of");
    why("overview", json!({ "what": "calendar", "from": "2026-12-01", "to": "2026-12-31", "keys": ["end"] }), "No field `end`");
    why("edit_renewal", json!({ "action": "settle", "items": [{ "id": 1, "way": "renew", "end": "2027-12-31" }] }), "`end`");
    why("edit_alert", json!({ "action": "add", "alert_kind": "event", "name": "서류", "date": "2099-01-15", "key": "ends" }), "does not take `key`");
    why("edit_alert", json!({ "action": "add", "alert_kind": "before", "points": [{ "n": 7, "side": "before", "hour": 9 }] }), "`hour`");
    why("edit_file", json!({ "action": "order", "contract_id": id, "file_ids": [77] }), "No file 77");
    why("edit_type", json!({ "action": "order", "type_ids": [77] }), "No type 77");
    why("edit_field", json!({ "action": "order", "keys": ["ends"] }), "basic field");
    why("edit_field", json!({ "action": "add", "name": "보증금", "kind": "text", "options": ["가"] }), "`choice`");
    why("edit_draft", json!({ "action": "start", "form": "nda", "answers": { "a_nam": "누리" } }), "`a_nam` is no question");
    why("edit_draft", json!({ "action": "start", "form": "nda", "answers": { "a_name": 3 } }), "a text");
    why("edit_review", json!({ "action": "start", "contract_id": id, "text": "글" }), "Give one of");
    why("edit_settings", json!({ "action": "change" }), "at least one");
    assert_eq!(tool(&app, "drafts", json!({ "what": "list" }))["rows"], json!([]), "a start that failed leaves nothing");
    let one = tool(&app, "read", json!({ "contract_id": id }));
    assert!(one["fields"].as_array().unwrap().iter().all(|f| f["key"] != "amount" || f["value"].is_null()), "nothing of a refused call is kept");
    assert_eq!(tools::call(&app, "contracts_folders", &Value::Null, None, false).unwrap()["result"]["folders"].as_array().unwrap().len(), 1);
}

#[test]
fn keeps_folders_types_and_fields_by_themselves() {
    let app = silent("2026-12-01");
    let folder = tool(&app, "edit_folder", json!({ "action": "add", "name": "구매" }))["id"].clone();
    tool(&app, "edit_folder", json!({ "action": "rename", "folder_id": folder, "name": "구매 계약" }));
    tool(&app, "edit_folder", json!({ "action": "set_guide", "text": "물건을 사면 구매" }));
    let folders = tool(&app, "folders", json!({}));
    assert_eq!((&folders["guide"], folders["folders"].as_array().unwrap().iter().any(|f| f["name"] == "구매 계약")), (&json!("물건을 사면 구매"), true));
    let type_ = tool(&app, "edit_type", json!({ "action": "add", "name": "광고" }))["id"].clone();
    tool(&app, "edit_type", json!({ "action": "order", "type_ids": [type_, 1] }));
    let types = tool(&app, "types", json!({}))["types"].clone();
    let at = |id: &Value| types.as_array().unwrap().iter().position(|t| t["id"] == *id).unwrap();
    assert!(at(&type_) < at(&json!(1)));
    let key = tool(&app, "edit_field", json!({ "action": "add", "name": "등급", "kind": "choice", "options": ["가", "나"], "type_id": type_ }))["key"].clone();
    tool(&app, "edit_field", json!({ "action": "change", "key": key, "choices": [{ "old": "가", "name": "상" }, { "old": "나", "name": "하" }] }));
    let fields = tool(&app, "fields", json!({ "type_id": 1 }));
    assert_eq!(fields["fields"].as_array().unwrap().last().unwrap()["options"], json!(["상", "하"]));
    assert!(!fields["worth_adding"].as_array().unwrap().is_empty());
    let id = contract(&app, "광고 계약", &[]);
    tool(&app, "edit", json!({ "action": "set_type", "contract_ids": [id], "type_id": type_ }));
    tool(&app, "edit", json!({ "action": "set_fields", "contract_id": id, "fields": [{ "key": key, "value": "상" }] }));
    let ask = json!({ "action": "delete", "keys": [key] });
    assert_eq!(tools::card(&app, "contracts_edit_field", &ask, "ko").unwrap()["rows"][2]["value"], "1");
    allowed(&app, "edit_field", ask);
    allowed(&app, "edit_type", json!({ "action": "delete", "type_ids": [type_] }));
    assert!(tools::card(&app, "contracts_edit_field", &json!({ "action": "delete", "keys": ["ends"] }), "ko").is_err());
}

#[test]
fn changes_an_alert_and_a_rule_without_losing_the_rest() {
    let app = silent("2026-12-01");
    let id = tool(&app, "edit_alert", json!({ "action": "add", "alert_kind": "before", "key": "notice", "points": [{ "n": 30, "side": "before", "time": "10:00" }] }))["id"].clone();
    tool(&app, "edit_alert", json!({ "action": "change", "id": id, "folder_id": 1 }));
    let alert = tool(&app, "alerts", json!({ "what": "alerts" }))["alerts"].as_array().unwrap().iter().find(|a| a["id"] == id).unwrap().clone();
    let plan = if alert["plan"].is_object() { &alert["plan"] } else { &alert };
    assert_eq!((&plan["key"], &plan["points"][0]["n"], &plan["folder"]), (&json!("notice"), &json!(30), &json!(1)));
    let soon = crate::dates::add_days(chrono::Local::now().date_naive(), 20).map(crate::dates::iso).unwrap();
    contract(&app, "늦은 계약", &[("ends", &soon)]);
    let rule = tool(&app, "edit_rule", json!({ "action": "add", "name": "두 달 전", "days": 60 }))["id"].clone();
    tool(&app, "edit_rule", json!({ "action": "change", "id": rule, "about": "먼저 물어봐요" }));
    let kept = tool(&app, "rules", json!({}))["rules"].as_array().unwrap().iter().find(|r| r["id"] == rule).unwrap().clone();
    assert_eq!((&kept["name"], &kept["n"], &kept["about"]), (&json!("두 달 전"), &json!(60), &json!("먼저 물어봐요")));
    tool(&app, "edit_rule", json!({ "action": "bring", "id": rule }));
    assert_eq!(tool(&app, "renewals", json!({ "what": "list" }))["wait"], 1);
}

#[test]
fn changes_a_review_and_its_versions() {
    let app = silent("2026-12-01");
    let id = tool(&app, "edit_review", json!({ "action": "start", "name": "공급", "text": "공급계약서\n누리상사(이하 “갑”)와 온빛바이오(이하 “을”)는 다음과 같이 계약한다.\n제1조 (목적)\n이 계약은 물품을 공급하는 것을 정한다." }))["id"].clone();
    tool(&app, "edit_review", json!({ "action": "set_block", "id": id, "block": 3, "text": "이 계약은 물품을 제때 공급하는 것을 정한다." }));
    let text = |a: Value| tool(&app, "reviews", a)["text"].as_str().unwrap().to_string();
    assert!(text(json!({ "what": "text", "id": id })).contains("3: 이 계약은 물품을 제때"));
    assert!(!text(json!({ "what": "text", "id": id, "version": 1 })).contains("제때"));
    assert!(refused(&app, "edit_review", json!({ "action": "set_block", "id": id, "block": 99, "text": "글" })).contains("No block"));
    tool(&app, "edit_review", json!({ "action": "rename", "id": id, "name": "공급 계약" }));
    tool(&app, "edit_review", json!({ "action": "rename", "id": id, "version": 1, "name": "처음" }));
    let r = tool(&app, "reviews", json!({ "what": "get", "id": id }));
    assert_eq!((&r["name"], &r["versions"][0]["name"]), (&json!("공급 계약"), &json!("처음")));
    assert!(refused(&app, "edit_review", json!({ "action": "answer", "id": id, "step": "topics", "value": ["nothing"] })).contains("out of"));
    allowed(&app, "edit_review", json!({ "action": "restart", "id": id }));
    allowed(&app, "edit_review", json!({ "action": "delete", "ids": [id] }));
    assert_eq!(tool(&app, "reviews", json!({ "what": "list" }))["rows"], json!([]));
}

#[test]
fn reads_and_deletes_talks_and_drafts() {
    let app = silent("2026-12-01");
    app.write(|x| {
        x.c.execute_batch("INSERT INTO chats (id, kind, title, doc, at) VALUES (1, 'draft', '용역', '{\"b\":[{\"t\":\"h1\",\"s\":[{\"x\":\"용역계약서\"}]}]}', 1); INSERT INTO turns (chat, who, text, at) VALUES (1, 'me', '용역 계약 써 줘', 1)")?;
        Ok(Value::Null)
    })
    .unwrap();
    assert_eq!(tool(&app, "chats", json!({ "what": "list" }))["rows"], json!([]));
    assert_eq!(tool(&app, "chats", json!({ "what": "list", "chat_kind": "draft" }))["rows"][0]["title"], "용역");
    let talk = tool(&app, "chats", json!({ "what": "get", "id": 1 }));
    assert_eq!((&talk["said"][0]["text"], &talk["draft_text"]), (&json!("용역 계약 써 줘"), &json!("용역계약서")));
    let id = tool(&app, "edit_draft", json!({ "action": "take_chat", "chat_id": 1 }))["id"].clone();
    let copy = tool(&app, "edit_draft", json!({ "action": "copy", "id": id }))["id"].clone();
    allowed(&app, "edit_draft", json!({ "action": "delete", "ids": [id, copy] }));
    allowed(&app, "edit_chat", json!({ "action": "delete", "ids": [1] }));
    assert_eq!(tool(&app, "drafts", json!({ "what": "list" }))["rows"], json!([]));
    assert!(!tool(&app, "drafts", json!({ "what": "form", "form": "nda" }))["text"].as_str().unwrap().is_empty());
    assert!(refused(&app, "job", json!({ "job_id": 999 })).len() > 5);
    assert_eq!(tool(&app, "job", json!({}))["jobs"], json!([]));
    tool(&app, "edit_settings", json!({ "action": "change", "currency": "USD" }));
    assert_eq!(tool(&app, "settings", json!({}))["currency"], "USD");
}
