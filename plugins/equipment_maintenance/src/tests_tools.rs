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
const READING: &str = "equipment_maintenance_edit_reading";
const RULE: &str = "equipment_maintenance_edit_rule";
const SAMPLE: &str = "equipment_maintenance_sample";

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
    let read = tool(&app, "equipment_maintenance_assets", json!({ "id": asset }));
    assert_eq!((&read["state"], &read["since"]), (&json!("down"), &json!("2026-01-05T08:30")));
    let made = tool(&app, REQUEST, json!({ "action": "approve", "id": request, "work": { "due": "2026-02-01", "parts": [{ "part": part, "qty": 2 }] } }));
    let work = made["work"].clone();
    let read = tool(&app, "equipment_maintenance_works", json!({ "id": work }));
    assert_eq!((&read["title"], &read["due"], &read["due_time"], &read["asset"]), (&json!("벨트에서 소리"), &json!("2026-02-01T12:00"), &json!(false), &asset));
    let args = json!({ "action": "complete", "id": work, "report": { "repair": "벨트 교체", "up": true } });
    let (card, _) = agree(&app, WORK, args);
    assert!(card["rows"].as_array().unwrap().iter().any(|r| r["value"].as_str().unwrap().contains("평벨트: 3 → 1")), "{card}");
    let find = |kind: &str, args: Value| tool(&app, &format!("equipment_maintenance_{kind}s"), args);
    assert_eq!(find("part", json!({ "words": "평벨트" }))["parts"][0]["stock"], 1);
    assert_eq!(find("request", json!({ "status": "done" }))["count"], 1);
    assert_eq!(find("work", json!({ "words": "#1 컨베이어" }))["works"][0]["asset_name"], "컨베이어 2호");
    assert_eq!(find("asset", json!({ "state": "up" }))["count"], 1);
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
    assert_eq!(tool(&app, "equipment_maintenance_works", json!({ "deleted": true }))["count"], 1);
    tool(&app, WORK, json!({ "action": "restore", "ids": [id] }));
    assert!(app.card(WORK, &json!({ "action": "delete", "ids": [999] }), "ko").is_err());
}

#[test]
fn an_order_goes_into_stock_only_after_yes() {
    let app = open();
    let part = tool(&app, PART, json!({ "action": "create", "fields": { "name": "필터", "stock": 1, "low": 2, "high": 6 } }))["id"].clone();
    let order = tool(&app, ORDER, json!({ "action": "create", "fields": { "items": [{ "part": part, "qty": 5, "price": 100 }], "due": "2030-01-05" } }))["id"].clone();
    agree(&app, ORDER, json!({ "action": "approve", "id": order }));
    let line = tool(&app, "equipment_maintenance_orders", json!({ "id": order }));
    assert_eq!(line["due"], "2030-01-05");
    let (card, _) = agree(&app, ORDER, json!({ "action": "receive", "id": order, "receipt": { "lines": [{ "item": line["items"][0]["id"], "qty": 5 }] } }));
    assert!(card.to_string().contains("필터: 5"), "{card}");
    assert_eq!(tool(&app, "equipment_maintenance_parts", json!({ "id": part }))["stock"], 6);
    tool(&app, ORDER, json!({ "action": "complete", "id": order }));
}

#[test]
fn readings_come_in_with_local_times() {
    let app = open();
    let meter = tool(&app, METER, json!({ "action": "create", "fields": { "name": "온도", "unit": "℃" } }))["id"].clone();
    tool(&app, RULE, json!({ "action": "save", "meter": meter, "rule": { "test": "above", "value": 80, "times": "crossing", "act": "request", "priority": "high" } }));
    let out = tool(&app, READING, json!({ "action": "add", "meter": meter, "readings": [{ "at": "2026-03-01T10:00", "value": 79 }, { "at": "2026-03-01T11:00", "value": 81 }] }));
    assert_eq!((&out["added"], &out["made"][0]["kind"]), (&json!(2), &json!("request")));
    let read = tool(&app, "equipment_maintenance_readings", json!({ "meter": meter, "days": 0 }));
    assert_eq!((&read["readings"][0]["at"], &read["readings"][0]["breaks"], &read["count"]), (&json!("2026-03-01T11:00"), &json!(true), &json!(2)));
    assert_eq!(tool(&app, "equipment_maintenance_readings", json!({ "meter": meter, "days": 0, "skip": 1 }))["readings"][0]["value"], 79);
    let wrong = app.tool(READING, &json!({ "action": "add", "meter": meter, "readings": [{ "at": "어제", "value": 1 }] }), None, false).unwrap_err().1;
    assert!(wrong.contains("YYYY-MM-DDTHH:MM"), "{wrong}");
    agree(&app, METER, json!({ "action": "delete", "id": meter }));
}

#[test]
fn every_card_can_be_read_with_the_sample() {
    let app = open();
    tool(&app, SAMPLE, json!({ "action": "load" }));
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
        (READING, json!({ "action": "delete", "ids": [reading] })),
        ("equipment_maintenance_review_alert", json!({ "action": "dismiss", "id": first("alerts", &|a| a["status"] == "review"), "reason": "minor", "note": "" })),
        ("equipment_maintenance_edit_list", json!({ "action": "delete", "id": state["names"]["vendors"][0]["id"] })),
        ("equipment_maintenance_edit_cause_list", json!({ "action": "delete", "id": state["causes"][0]["id"] })),
        (SAMPLE, json!({ "action": "clear" })),
    ] {
        let card = app.card(name, &args, "ko").unwrap_or_else(|e| panic!("{args}: {}", e.1));
        assert!(card["rows"].as_array().unwrap().iter().all(|r| r["value"] != ""), "{card}");
    }
    for (kind, key) in [("request", "requests"), ("work", "works"), ("asset", "assets"), ("part", "parts"), ("order", "orders"), ("meter", "meters"), ("alert", "alerts")] {
        let read = tool(&app, &format!("equipment_maintenance_{key}"), json!({ "id": first(key, &|_| true) }));
        assert!(!read.to_string().contains("data:image"), "{kind}");
    }
    assert!(!tool(&app, "equipment_maintenance_overview", json!({}))["to_order"].as_array().unwrap().is_empty());
    assert!(tool(&app, "equipment_maintenance_forecast", json!({}))["rows"][0]["name"].is_string());
    let today = state["today"].clone();
    tool(&app, "equipment_maintenance_report", json!({ "from": "2026-01-01", "to": today }));
    agree(&app, SAMPLE, json!({ "action": "clear" }));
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

#[test]
fn nothing_of_the_wrong_name_or_type_is_left_out_in_silence() {
    let app = open();
    let id = tool(&app, WORK, json!({ "action": "create", "fields": { "title": "점검" } }))["id"].clone();
    let refused = |name: &str, args: Value| app.tool(name, &args, None, false).unwrap_err().1;
    for (name, args, says) in [
        (WORK, json!({ "action": "update", "id": id, "fields": { "titel": "x" } }), "`fields` takes"),
        (WORK, json!({ "action": "update", "id": id, "title": "x" }), "not `title`"),
        (WORK, json!({ "action": "update", "id": "1", "fields": {} }), "`id` must be of the type integer"),
        (WORK, json!({ "action": "update", "fields": { "title": "x" } }), "`id` is missing"),
        (WORK, json!({ "action": "create", "fields": { "title": "x", "parts": [{ "part": 1, "qty": "2" }] } }), "`fields.parts[0].qty` must be of the type number"),
        (WORK, json!({ "action": "create", "fields": { "title": "x", "parts": [{ "part": 1, "qty": 2, "count": 3 }] } }), "`fields.parts[0]` takes"),
        (WORK, json!({ "action": "create", "fields": { "title": "x", "parts": [{ "part": 1 }] } }), "`fields.parts[0].qty` is missing"),
        (WORK, json!({ "action": "set", "ids": [1.0], "set": {} }), "`ids[0]` must be"),
        (WORK, json!({ "action": "set", "ids": vec![1; 101], "set": {} }), "at most 100"),
        (METER, json!({ "action": "create", "fields": { "name": "a", "unit": "b", "watch": "false" } }), "`fields.watch` must be of the type boolean"),
        (PART, json!({ "action": "create", "fields": { "name": "a" }, "force_same": "true" }), "`force_same` must be"),
        (WORK, json!({ "action": "update", "id": id, "fields": { "priority": "urgent" } }), "must be one of: none, low"),
        (SAMPLE, json!({ "action": "load", "all": true }), "takes `action`, not `all`"),
        ("equipment_maintenance_works", json!({ "word": "점검" }), "not `word`"),
        ("equipment_maintenance_works", json!({ "late": "true" }), "`late` must be"),
        ("equipment_maintenance_works", json!({ "id": id, "late": true }), "`late` is for a list"),
        ("equipment_maintenance_works", json!({ "deleted": true, "late": true }), "not by `late`"),
        ("equipment_maintenance_works", json!({ "skip": -1 }), "`skip`"),
        ("equipment_maintenance_overview", json!({ "x": 1 }), "takes nothing, not `x`"),
        ("equipment_maintenance_readings", json!({}), "`meter` is missing"),
        ("equipment_maintenance_due_dates", json!({ "from": "2026-01-01", "to": "2026-01-02", "all": true }), "not `all`"),
        ("equipment_maintenance_due_dates", json!({ "from": "2026-01-01", "to": 20260102 }), "`to` must be"),
        ("equipment_maintenance_month_purchases", json!({ "month": "2026-1" }), "YYYY-MM"),
    ] {
        let said = refused(name, args.clone());
        assert!(said.contains(says), "{args}: {said}");
    }
    let works = tool(&app, "equipment_maintenance_works", json!({}));
    assert_eq!((&works["count"], &works["works"][0]["title"], &works["works"][0]["priority"]), (&json!(1), &json!("점검"), &json!("none")));
    assert!(app.card(WORK, &json!({ "action": "delete", "ids": [id], "id": 1 }), "ko").unwrap_err().1.contains("not `id`"));
}

#[test]
fn a_long_list_can_be_read_to_its_end() {
    let app = open();
    for n in 0..103 {
        call(&app, "work.save", json!({ "title": format!("점검 {n}") }));
    }
    let page = |skip: i64| tool(&app, "equipment_maintenance_works", json!({ "skip": skip }));
    let (first, rest) = (page(0), page(100));
    assert_eq!((first["works"].as_array().unwrap().len(), rest["works"].as_array().unwrap().len(), &rest["count"]), (100, 3, &json!(103)));
    let mut all: Vec<i64> = [&first, &rest].iter().flat_map(|p| p["works"].as_array().unwrap()).map(|w| w["id"].as_i64().unwrap()).collect();
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), 103);
}

#[test]
fn the_lists_the_causes_and_the_preferences_are_read_and_changed_apart() {
    let app = open();
    let list = "equipment_maintenance_edit_list";
    let team = tool(&app, list, json!({ "action": "save", "entry": { "list": "people", "name": "정비팀", "team": true } }))["id"].clone();
    let me = tool(&app, list, json!({ "action": "save", "entry": { "list": "people", "name": "한서준", "team_id": team, "contact": "내선 12" } }))["id"].clone();
    let people = tool(&app, "equipment_maintenance_lists", json!({ "list": "people" }));
    assert_eq!(people.as_object().unwrap().len(), 1);
    assert!(people["people"].as_array().unwrap().iter().any(|p| p["id"] == me && p["team_id"] == team && p["contact"] == "내선 12"));
    tool(&app, "equipment_maintenance_settings", json!({ "action": "save", "prefs": { "me": me, "rate": 25000 } }));
    let now = tool(&app, "equipment_maintenance_overview", json!({}));
    assert_eq!((&now["prefs"]["me"], &now["prefs"]["rate"]), (&me, &json!(25000)));

    let choices = "equipment_maintenance_edit_cause_list";
    let kind = tool(&app, choices, json!({ "action": "save", "entry": { "kind": "category", "name": "용접" } }))["id"].clone();
    tool(&app, choices, json!({ "action": "save", "entry": { "kind": "problem", "parent": kind, "name": "균열" } }));
    let all = tool(&app, "equipment_maintenance_cause_list", json!({}));
    assert_eq!(all["categories"].as_array().unwrap().iter().find(|c| c["id"] == kind).unwrap()["problems"][0]["name"], "균열");
    agree(&app, choices, json!({ "action": "delete", "id": kind }));

    let view = tool(&app, "equipment_maintenance_edit_view", json!({ "action": "save", "view": { "name": "급한 것", "filter": { "priority": ["high"] } } }))["id"].clone();
    assert_eq!(tool(&app, "equipment_maintenance_views", json!({}))["views"][0]["filter"]["priority"], json!(["high"]));
    agree(&app, "equipment_maintenance_edit_view", json!({ "action": "delete", "id": view }));
}

#[test]
fn comments_and_kept_causes_have_tools_of_their_own() {
    let app = open();
    let asset = tool(&app, ASSET, json!({ "action": "create", "fields": { "name": "프레스", "art": "press" } }))["id"].clone();
    let (comment, cause) = ("equipment_maintenance_edit_comment", "equipment_maintenance_edit_cause");
    let said = tool(&app, comment, json!({ "action": "save", "comment": { "on": "asset", "of": asset, "text": "소리가 커요" } }))["id"].clone();
    tool(&app, comment, json!({ "action": "save", "comment": { "id": said, "text": "소리가 아주 커요" } }));
    let kept = tool(&app, cause, json!({ "action": "save", "cause": { "asset": asset, "category": "기계", "problems": ["소음"], "failures": ["마모"], "causes": ["윤활 부족"], "remedies": ["급유"] } }))["id"].clone();
    let read = || tool(&app, "equipment_maintenance_assets", json!({ "id": asset }));
    let now = read();
    assert!(now["story"].as_array().unwrap().iter().any(|e| e["id"] == said && e["body"] == "소리가 아주 커요"));
    assert_eq!((&now["causes"][0]["id"], &now["own_art"]), (&kept, &json!("press")));
    agree(&app, comment, json!({ "action": "delete", "id": said }));
    agree(&app, cause, json!({ "action": "delete", "id": kept }));
    assert_eq!(read()["causes"], json!([]));
}

#[test]
fn what_the_version_before_kept_still_opens() {
    let app = open();
    let old = plugin_kit::rusqlite::Connection::open({
        std::fs::create_dir_all(app.env().data).unwrap();
        app.env().db
    })
    .unwrap();
    old.execute_batch(include_str!("../migrations/0001_init.sql")).unwrap();
    old.execute_batch(
        r#"PRAGMA user_version = 1;
        INSERT INTO settings VALUES ('first', 'true'), ('prefs', '{"currency":"KRW","me":1,"view":"work"}'), ('others.inventory', '{"at":1,"data":{"items":[]}}');
        INSERT INTO numbers VALUES ('work', 7);
        INSERT INTO names (id, list, name) VALUES (1, 'people', '서하늘'), (2, 'locations', '1공장');
        INSERT INTO assets (id, name, code, location_id, created, updated) VALUES (1, '펌프', 'A-1', 2, 1, 1);
        INSERT INTO asset_status (asset_id, state, planned, since, created) VALUES (1, 'down', 0, 1767571200000, 1);
        INSERT INTO works (id, number, title, asset_id, assignees, due, created, updated) VALUES (1, 7, '패킹 교체', 1, '[1]', 1767571200000, 1, 1);
        INSERT INTO parts (id, name, location_id, stock, price, unit, created, updated) VALUES (1, '패킹', 2, 250, 12345000, '개', 1, 1);
        INSERT INTO work_parts (work_id, part_id, qty) VALUES (1, 1, 100);
        INSERT INTO meters (id, name, unit, created, updated) VALUES (1, '온도', '℃', 1, 1);
        INSERT INTO readings (meter_id, at, value) VALUES (1, 1767571200000, 615000);
        INSERT INTO views (name, filter) VALUES ('내 것', '{"assignee":[1]}');"#,
    )
    .unwrap();
    drop(old);
    let read = |name: &str| tool(&app, &format!("equipment_maintenance_{name}"), json!({}));
    let work = tool(&app, "equipment_maintenance_works", json!({ "id": 1 }));
    assert_eq!((&work["number"], &work["title"], &work["assignees"], &work["parts"][0]["qty"], &work["parts"][0]["price"]), (&json!(7), &json!("패킹 교체"), &json!([1]), &json!(1), &json!(1234.5)));
    assert_eq!((&read("assets")["assets"][0]["state"], &read("parts")["parts"][0]["stock"], &read("overview")["prefs"]["me"]), (&json!("down"), &json!(2.5), &json!(1)));
    assert_eq!(tool(&app, "equipment_maintenance_readings", json!({ "meter": 1, "days": 0 }))["readings"][0]["value"], 61.5);
    assert_eq!((&read("views")["views"][0]["name"], &call(&app, "state", json!({}))["prefs"]["view"]), (&json!("내 것"), &json!("work")));
    assert_eq!(call(&app, "work.save", json!({ "title": "새 작업" }))["number"], 8);
}
