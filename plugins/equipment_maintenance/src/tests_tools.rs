use crate::app::This;
use plugin_kit::App;
use plugin_kit::mcp::Server;
use plugin_kit::serde_json::{Value, json};
use std::sync::Arc;

const REQUEST: &str = "equipment_maintenance_edit_request";
const WORK: &str = "equipment_maintenance_edit_work";
const ASSET: &str = "equipment_maintenance_edit_asset";
const PART: &str = "equipment_maintenance_edit_part";
const ORDER: &str = "equipment_maintenance_edit_order";
const METER: &str = "equipment_maintenance_edit_meter";
const SETTINGS: &str = "equipment_maintenance_settings";

fn open() -> Arc<App> {
    App::test(This, env!("CARGO_MANIFEST_DIR"), "ko")
}

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn tool(app: &App, name: &str, args: Value) -> Value {
    app.tool(name, &args, None, false).unwrap_or_else(|e| panic!("{name} {args}: {}", e.1))["result"].clone()
}

/// Shows the card, then says yes.
fn agree(app: &App, name: &str, args: Value) -> (Value, Value) {
    let refused = app.tool(name, &args, None, false).unwrap_err().1;
    assert!(refused.contains("approval"), "{refused}");
    let card = app.card(name, &args, "ko").unwrap_or_else(|e| panic!("{name} {args}: {}", e.1));
    assert!(!card["title"].as_str().unwrap().starts_with("card."), "{card}");
    for r in card["rows"].as_array().unwrap() {
        assert!(!r["label"].as_str().unwrap().contains('.') && r["value"] != "", "{card}");
    }
    let out = app.tool(name, &args, Some(&card["stamp"]), false).unwrap_or_else(|e| panic!("{name} {args}: {}", e.1));
    (card, out["result"].clone())
}

#[test]
fn every_part_of_the_screen_is_declared() {
    let app = open();
    assert_eq!(app.problems(), Vec::<String>::new());
    let asks = app.contract()["asks"].clone();
    for m in ["request.merge", "request.delete", "work.complete", "work.cancel", "work.delete", "comment.delete", "cause.delete", "asset.status_delete", "asset.delete", "part.delete", "order.approve", "order.receive", "order.cancel", "meter.delete", "reading.delete", "rule.delete", "alert.dismiss", "import.run", "name.delete", "choice.delete", "view.delete", "sample.clear"] {
        assert!(asks.as_array().unwrap().contains(&json!(m)), "{m}");
    }
    assert_eq!(asks.as_array().unwrap().len(), 22);
}

#[test]
fn from_a_request_to_a_finished_work_with_the_stock() {
    let app = open();
    let asset = tool(&app, ASSET, json!({ "action": "create", "fields": { "name": "컨베이어 2호" } }))["id"].clone();
    let part = tool(&app, PART, json!({ "action": "create", "fields": { "name": "평벨트", "stock": 3, "price": 1000, "unit": "개" } }))["id"].clone();
    let request = tool(&app, REQUEST, json!({ "action": "create", "fields": { "title": "벨트에서 소리", "asset": asset, "stop": { "planned": false, "since": "2026-01-05T08:30" } } }))["id"].clone();
    let read = tool(&app, "equipment_maintenance_read", json!({ "kind": "asset", "id": asset }));
    assert_eq!((&read["state"], &read["since"]), (&json!("down"), &json!("2026-01-05T08:30")));
    let made = tool(&app, REQUEST, json!({ "action": "approve", "id": request, "work": { "due": "2026-02-01", "parts": [{ "part": part, "qty": 2 }] } }));
    let work = made["work"].clone();
    let read = tool(&app, "equipment_maintenance_read", json!({ "kind": "work", "id": work }));
    assert_eq!((&read["title"], &read["due"], &read["due_time"], &read["asset"]), (&json!("벨트에서 소리"), &json!("2026-02-01T12:00"), &json!(false), &asset));
    let args = json!({ "action": "complete", "id": work, "report": { "repair": "벨트 교체", "up": true } });
    let (card, _) = agree(&app, WORK, args);
    assert!(card["rows"].as_array().unwrap().iter().any(|r| r["value"].as_str().unwrap().contains("평벨트: 3 → 1")), "{card}");
    let find = |kind: &str, more: Value| { let mut a = json!({ "kind": kind }); for (k, v) in more.as_object().unwrap() { a[k] = v.clone(); } tool(&app, "equipment_maintenance_find", a) };
    assert_eq!(find("part", json!({ "words": "평벨트" }))["parts"][0]["stock"], 1);
    assert_eq!(find("request", json!({ "status": "done" }))["count"], 1);
    assert_eq!(find("work", json!({ "words": "#1 컨베이어" }))["works"][0]["asset_name"], "컨베이어 2호");
    assert_eq!(find("asset", json!({ "status": "up" }))["count"], 1);
}

#[test]
fn a_card_holds_only_while_nothing_changed() {
    let app = open();
    let id = tool(&app, WORK, json!({ "action": "create", "fields": { "title": "점검" } }))["id"].clone();
    let args = json!({ "action": "delete", "ids": [id] });
    let card = app.card(WORK, &args, "ko").unwrap();
    tool(&app, WORK, json!({ "action": "update", "id": id, "fields": { "priority": "high" } }));
    assert!(app.tool(WORK, &args, Some(&card["stamp"]), false).unwrap_err().1.contains("no longer"));
    agree(&app, WORK, args);
    assert_eq!(tool(&app, "equipment_maintenance_find", json!({ "kind": "work", "deleted": true }))["count"], 1);
    tool(&app, WORK, json!({ "action": "restore", "ids": [id] }));
    assert!(app.card(WORK, &json!({ "action": "delete", "ids": [999] }), "ko").is_err());
}

#[test]
fn an_order_goes_into_stock_only_after_yes() {
    let app = open();
    let part = tool(&app, PART, json!({ "action": "create", "fields": { "name": "필터", "stock": 1, "low": 2, "high": 6 } }))["id"].clone();
    let order = tool(&app, ORDER, json!({ "action": "create", "fields": { "items": [{ "part": part, "qty": 5, "price": 100 }], "due": "2030-01-05" } }))["id"].clone();
    agree(&app, ORDER, json!({ "action": "approve", "id": order }));
    let line = tool(&app, "equipment_maintenance_read", json!({ "kind": "order", "id": order }));
    assert_eq!(line["due"], "2030-01-05");
    let (card, _) = agree(&app, ORDER, json!({ "action": "receive", "id": order, "receipt": { "lines": [{ "item": line["items"][0]["id"], "qty": 5 }] } }));
    assert!(card.to_string().contains("필터: 5"), "{card}");
    assert_eq!(tool(&app, "equipment_maintenance_read", json!({ "kind": "part", "id": part }))["stock"], 6);
    tool(&app, ORDER, json!({ "action": "complete", "id": order }));
}

#[test]
fn readings_come_in_with_local_times() {
    let app = open();
    let meter = tool(&app, METER, json!({ "action": "create", "fields": { "name": "온도", "unit": "℃" } }))["id"].clone();
    tool(&app, METER, json!({ "action": "save_rule", "meter": meter, "rule": { "test": "above", "value": 80, "times": "crossing", "act": "request", "priority": "high" } }));
    let out = tool(&app, METER, json!({ "action": "add_readings", "meter": meter, "readings": [{ "at": "2026-03-01T10:00", "value": 79 }, { "at": "2026-03-01T11:00", "value": 81 }] }));
    assert_eq!((&out["added"], &out["made"][0]["kind"]), (&json!(2), &json!("request")));
    let read = tool(&app, "equipment_maintenance_read", json!({ "kind": "meter", "id": meter, "days": 0 }));
    assert_eq!(read["readings"][1]["at"], "2026-03-01T11:00");
    let wrong = app.tool(METER, &json!({ "action": "add_readings", "meter": meter, "readings": [{ "at": "어제", "value": 1 }] }), None, false).unwrap_err().1;
    assert!(wrong.contains("YYYY-MM-DDTHH:MM"), "{wrong}");
    agree(&app, METER, json!({ "action": "delete", "id": meter }));
}

#[test]
fn every_card_can_be_read_with_the_sample() {
    let app = open();
    tool(&app, SETTINGS, json!({ "action": "load_sample" }));
    let state = call(&app, "state", json!({}));
    let first = |key: &str, keep: &dyn Fn(&Value) -> bool| state[key].as_array().unwrap().iter().find(|r| keep(r)).map(|r| r["id"].clone()).unwrap_or_else(|| panic!("{key}"));
    let pending: Vec<&Value> = state["requests"].as_array().unwrap().iter().filter(|r| r["status"] == "pending").map(|r| &r["id"]).collect();
    let asset = first("assets", &|_| true);
    let of = |kind: &str, id: &Value| call(&app, "detail", json!({ "kind": kind, "id": id }));
    let meter = first("meters", &|_| true);
    let reading = call(&app, "readings", json!({ "meter": meter, "days": 0 }))["rows"][0]["id"].clone();
    let status = of("asset", &asset)["statuses"][0]["id"].clone();
    for (name, args) in [
        (REQUEST, json!({ "action": "merge", "keep": pending[0], "ids": [pending[1]] })),
        (REQUEST, json!({ "action": "delete", "ids": [first("requests", &|r| r["status"] == "approved")] })),
        (WORK, json!({ "action": "complete", "id": first("works", &|w| w["status"] == "open"), "report": {} })),
        (WORK, json!({ "action": "cancel", "id": first("works", &|w| w["status"] == "open"), "reason": "품목 단종" })),
        (ASSET, json!({ "action": "delete", "ids": [asset] })),
        (ASSET, json!({ "action": "delete_status", "id": status })),
        (PART, json!({ "action": "delete", "ids": [first("parts", &|_| true)] })),
        (ORDER, json!({ "action": "approve", "id": first("orders", &|o| o["status"] == "waiting") })),
        (METER, json!({ "action": "delete_readings", "ids": [reading] })),
        ("equipment_maintenance_review_alert", json!({ "action": "dismiss", "id": first("alerts", &|a| a["status"] == "review"), "reason": "minor", "note": "" })),
        (SETTINGS, json!({ "action": "delete_name", "id": state["names"]["vendors"][0]["id"] })),
        (SETTINGS, json!({ "action": "delete_choice", "id": state["causes"][0]["id"] })),
        (SETTINGS, json!({ "action": "clear_sample" })),
    ] {
        let card = app.card(name, &args, "ko").unwrap_or_else(|e| panic!("{args}: {}", e.1));
        assert!(card["rows"].as_array().unwrap().iter().all(|r| r["value"] != ""), "{card}");
    }
    for (kind, key) in [("request", "requests"), ("work", "works"), ("asset", "assets"), ("part", "parts"), ("order", "orders"), ("meter", "meters"), ("alert", "alerts")] {
        let read = tool(&app, "equipment_maintenance_read", json!({ "kind": kind, "id": first(key, &|_| true) }));
        assert!(!read.to_string().contains("data:image"), "{kind}");
    }
    assert!(!tool(&app, "equipment_maintenance_overview", json!({}))["to_order"].as_array().unwrap().is_empty());
    assert!(tool(&app, "equipment_maintenance_forecast", json!({}))["rows"][0]["name"].is_string());
    let today = state["today"].clone();
    tool(&app, "equipment_maintenance_report", json!({ "from": "2026-01-01", "to": today }));
    agree(&app, SETTINGS, json!({ "action": "clear_sample" }));
}

#[test]
fn a_like_part_is_added_when_the_user_wants_it() {
    let app = open();
    let make = |more: Value| { let mut a = json!({ "action": "create", "fields": { "name": "벨트" } }); if more == true { a["force_same"] = more; } tool(&app, PART, a) };
    make(json!(null));
    assert!(make(json!(null))["same"].is_array());
    assert!(make(json!(true))["id"].is_i64());
}

#[test]
fn a_table_is_looked_at_before_it_goes_in() {
    let app = open();
    let table = json!({ "action": "preview", "kind": "parts", "text": "이름,재고\n벨트,3\n오링,x" });
    let seen = tool(&app, "equipment_maintenance_import_rows", table.clone());
    assert_eq!((&seen["new"], seen["bad"].as_array().unwrap().len()), (&json!(1), 1));
    let mut args = table;
    args["action"] = json!("import");
    let (card, out) = agree(&app, "equipment_maintenance_import_rows", args);
    assert!(card.to_string().contains("벨트"));
    assert_eq!(out["added"], 1);
}

#[test]
fn an_assistant_outside_the_app_cannot_delete() {
    let app = open();
    let server = Server(app.clone());
    let made = server.call(WORK, &json!({ "action": "create", "fields": { "title": "점검" } }));
    assert!(made["isError"].is_null(), "{made}");
    assert_eq!(server.call(WORK, &json!({ "action": "delete", "ids": [1] }))["isError"], true);
    assert!(app.host.app("x", json!({}), std::time::Duration::from_secs(1)).is_err());
}

#[test]
fn notices_leave_the_plugin_name_to_the_app() {
    let texts = open().env().texts;
    for lang in plugin_kit::LANGS {
        for key in ["alert", "rule_request", "rule_work", "late", "low", "order", "many"] {
            let notice = texts.t(lang, &format!("notice.{key}"), &[]);
            assert!(notice.contains('{') && !notice.contains(&texts.t(lang, "name", &[])), "{lang}: {notice}");
        }
    }
}
