use super::*;
use crate::mcp::Server;
use crate::tools;

fn ask(app: &App, name: &str, args: Value) -> Value {
    tools::call(app, name, &args, None, false).unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

fn refuse(app: &App, name: &str, args: Value, stamp: Option<&Value>) -> String {
    tools::call(app, name, &args, stamp, false).unwrap_err().1
}

#[test]
fn records_by_sku_and_says_what_is_left() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    let found = ask(&app, "inventory_find", json!({ "text": "고무장갑 m" }));
    assert_eq!((&found["result"]["item"]["stock"], found["result"]["log"].as_array().unwrap().len()), (&json!(6), 1));
    assert_eq!(ask(&app, "inventory_find", json!({ "status": "low" }))["result"]["total"], 5);
    let done = ask(&app, "inventory_record", json!({ "action": "in", "lines": [{ "item": "HG-1001", "quantity": 24 }], "partner": "새봄유통", "at": clock::before(clock::day(clock::now()), 1).to_string() }));
    assert_eq!((&done["result"]["lines"][0]["before"], &done["result"]["lines"][0]["after"]), (&json!(12), &json!(36)));
    let id = done["result"]["id"].clone();
    let shown = ask(&app, "inventory_history", json!({ "id": id }));
    assert!(shown["result"]["at"].as_str().unwrap().ends_with("12:00"));
    assert!(refuse(&app, "inventory_record", json!({ "action": "in", "lines": [{ "item": "HG-1001", "quantity": 1 }], "partner": "골목상점" }), None).contains("No supplier"));
    let said = refuse(&app, "inventory_record", json!({ "action": "out", "lines": [{ "item": "HG-1005", "quantity": 1 }] }), None);
    assert!(said.contains("_over") && said.contains("Nothing was done"), "{said}");
    let draft = ask(&app, "inventory_record", json!({ "action": "out", "draft": true, "lines": [{ "item": "HG-1005", "quantity": 1 }] }));
    assert_eq!(draft["result"]["rev"], 1);
    assert!(refuse(&app, "inventory_drafts", json!({ "action": "finish", "ids": [draft["result"]["id"]] }), None).contains("_over"));
}

#[test]
fn does_only_what_the_card_showed() {
    let app = App::test("ko");
    let id = call(&app, "item.save", json!({ "name": "컵", "sku": "C-1", "initial": 5 }))["id"].as_i64().unwrap();
    let args = json!({ "action": "out_over", "lines": [{ "item": id, "quantity": 7 }] });
    assert!(refuse(&app, "inventory_record", args.clone(), None).contains("approval"));
    let card = tools::card(&app, "inventory_record", &args, "ko").unwrap();
    assert_eq!((&card["title"], &card["rows"][0]["value"]), (&json!("재고보다 많이 출고하기"), &json!("컵 (C-1) 5 → -2")));
    assert_eq!(stock(&app, id), 5);
    let tx = record(&app, "in", id, json!(1));
    assert!(refuse(&app, "inventory_record", args.clone(), Some(&card["stamp"])).contains("no longer"));
    let card = tools::card(&app, "inventory_record", &args, "en").unwrap();
    tools::call(&app, "inventory_record", &args, Some(&card["stamp"]), false).unwrap();
    assert_eq!(stock(&app, id), -1);
    let args = json!({ "action": "edit", "id": tx, "lines": [{ "item": id, "quantity": 4 }], "memo": "고침" });
    let card = tools::card(&app, "inventory_fix", &args, "ko").unwrap();
    assert_eq!(card["rows"][2]["value"], "컵 (C-1) -1 → 2");
    let done = tools::call(&app, "inventory_fix", &args, Some(&card["stamp"]), false).unwrap();
    assert_eq!((stock(&app, id), done["result"]["id"].clone()), (json!(2), json!(tx)));
    for args in [json!({ "action": "revert", "id": tx, "version": 1 }), json!({ "action": "delete", "id": tx })] {
        let card = tools::card(&app, "inventory_fix", &args, "ko").unwrap();
        tools::call(&app, "inventory_fix", &args, Some(&card["stamp"]), false).unwrap();
    }
    assert_eq!(stock(&app, id), -2);
}

#[test]
fn shows_a_card_for_all_that_needs_one() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    let s = call(&app, "state", json!({}));
    let draft = call(&app, "drafts.list", json!({ "kind": "out" }))["drafts"][0]["id"].clone();
    let tx = record(&app, "in", s["items"][11]["id"].as_i64().unwrap(), json!(1));
    let args = |tool: &str, action: &str| match (tool, action) {
        ("inventory_record", _) => json!({ "lines": [{ "item": "HG-1005", "quantity": 9 }] }),
        ("inventory_drafts", _) => json!({ "ids": [draft] }),
        ("inventory_fix", "revert") => json!({ "id": call(&app, "tx.list", json!({ "filter": { "changed": ["edited"] } }))["rows"][0]["id"], "version": 1 }),
        ("inventory_fix", _) => json!({ "id": tx }),
        ("inventory_items", "edit_many") => json!({ "items": ["HG-1001", "HG-1002"], "set": { "safety": 3, "attributes": { "브랜드": "새것" } } }),
        ("inventory_items", _) => json!({ "items": ["HG-1001"] }),
        ("inventory_setup", "attr_delete") => json!({ "id": s["attrs"][0]["id"] }),
        ("inventory_setup", "partner_delete") => json!({ "ids": [s["partners"][0]["id"]] }),
        _ => json!({}),
    };
    let mut n = 0;
    for t in tools::list(false) {
        let tool = t["name"].as_str().unwrap();
        for action in t["ask"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            let args = with(args(tool, action), json!({ "action": action }));
            let card = tools::card(&app, tool, &args, "ko").unwrap_or_else(|e| panic!("{tool} {action}: {e:?}"));
            assert!(!card["title"].as_str().unwrap().contains("card.") && !card["rows"].as_array().unwrap().is_empty(), "{card}");
            assert_eq!(tools::card(&app, tool, &args, "ja").unwrap()["stamp"], card["stamp"]);
            assert!(refuse(&app, tool, args, None).contains("approval"));
            n += 1;
        }
    }
    assert_eq!(n, 11);
    assert_eq!(call(&app, "state", json!({}))["items"].as_array().unwrap().len(), 12);
}

#[test]
fn sets_up_items_and_exports() {
    let app = App::test("ko");
    let made = ask(&app, "inventory_items", json!({ "action": "add_options", "name": "티셔츠", "options": [{ "attribute": "카테고리", "values": ["빨강", "파랑"] }, { "attribute": "브랜드", "values": ["S", "M", "L"] }], "initial": 1 }));
    assert_eq!(made["result"]["items"].as_array().unwrap().len(), 6);
    let sku = made["result"]["items"][0]["sku"].clone();
    ask(&app, "inventory_items", json!({ "action": "edit", "item": sku, "attributes": { "브랜드": "XL" } }));
    let set = ask(&app, "inventory_safety", json!({ "action": "set", "rows": [{ "item": sku, "safety": 1 }] }));
    assert_eq!(set["result"]["items"][0]["status"], "low");
    assert_eq!(ask(&app, "inventory_low", json!({}))["result"]["low"][0]["gap"], 0);
    assert_eq!(ask(&app, "inventory_safety", json!({ "action": "suggest" }))["result"]["rows"].as_array().unwrap().len(), 6);
    assert_eq!(ask(&app, "inventory_summary", json!({}))["result"]["total"]["adjust"], 6);
    assert!(refuse(&app, "inventory_items", json!({ "action": "add", "new_items": [{ "name": "a", "sku": sku }] }), None).contains("sku"));
    for action in ["items", "history", "low", "summary", "partners"] {
        let out = ask(&app, "inventory_export", json!({ "action": action }));
        assert!(app.env().data.join(out["files"][0].as_str().unwrap()).exists());
    }
    let paper = ask(&app, "inventory_export", json!({ "action": "tx_pdf", "id": 1 }));
    assert!(paper["summary"].as_str().unwrap().contains("screen") && paper["files"].is_null());
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = App::test("en");
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    assert_eq!(tools::list(true).len(), 11);
    for (inside, outside) in tools::list(false).iter().zip(tools::list(true)) {
        assert!(outside["ask"].is_null());
        let acts = outside["inputSchema"]["properties"]["action"]["enum"].as_array().cloned().unwrap_or_default();
        for a in inside["ask"].as_array().into_iter().flatten() {
            assert!(!acts.contains(a), "{a}");
            let said = server.call(inside["name"].as_str().unwrap(), &json!({ "action": a, "id": 1, "ids": [1], "items": [1], "lines": [], "set": {}, "version": 1 }));
            assert!(said["isError"] == true && said["content"][0]["text"].as_str().unwrap().contains("inside the app"), "{said}");
        }
    }
    item(&app, "Cup", json!(2));
    let said = server.call("inventory_find", &json!({ "text": "cup" }));
    assert_eq!(said["content"][0]["text"], "Cup: 2 in stock.");
    let out = server.call("inventory_export", &json!({ "action": "items" }));
    let result: Value = serde_json::from_str(out["content"][1]["text"].as_str().unwrap()).unwrap();
    assert!(std::path::Path::new(result["path"].as_str().unwrap()).exists());
    assert_eq!(server.call("inventory_nothing", &json!({}))["isError"], true);
}
