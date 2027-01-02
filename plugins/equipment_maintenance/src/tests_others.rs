use crate::app::This;
use crate::common::{DAY, day_of, plus};
use plugin_kit::App;
use plugin_kit::serde_json::{Value, json};
use std::sync::Arc;

fn open() -> Arc<App> {
    App::test(This, env!("CARGO_MANIFEST_DIR"), "ko")
}

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// What another plugin gets: the answer of the tool.
fn give(app: &App, name: &str, args: Value) -> Value {
    call(app, name, args)["result"].clone()
}

fn staff() -> Value {
    let today = day_of(plugin_kit::now_ms());
    json!({ "summary": "4 people", "result": { "people": [
        { "id": "1", "name": "서하늘", "dept": "생산팀", "joined": "2020-01-01", "left": null },
        { "id": "2", "name": "나간이", "dept": null, "joined": "2020-01-01", "left": plus(today, -1).to_string() },
        { "id": "3", "name": "올이", "dept": null, "joined": plus(today, 1).to_string(), "left": null },
        { "id": "4", "name": "오늘까지", "dept": null, "joined": "2020-01-01", "left": today.to_string() }] } })
}

#[test]
fn people_who_work_today_are_offered_once() {
    let app = open();
    app.host.stand_in(|_, p| if p["method"] == "hr_records_own_staff" { Ok(staff()) } else { Err("no".into()) });
    let got = call(&app, "others.staff", json!({}));
    assert_eq!((got["people"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap()).collect::<Vec<_>>(), &got["fresh"]), (vec!["1", "4"], &json!(true)));
    let id = call(&app, "others.take_staff", json!({ "ids": ["1"] }))["ids"][0].clone();
    assert!(call(&app, "state", json!({}))["names"]["people"].as_array().unwrap().iter().any(|p| p["id"] == id && p["name"] == "서하늘"));
    assert_eq!(call(&app, "others.staff", json!({}))["people"].as_array().unwrap().len(), 1);
    assert_eq!(call(&app, "others.take_staff", json!({ "ids": [1] }))["ids"], json!([]));
}

#[test]
fn a_slow_plugin_shows_the_last_answer_and_a_missing_one_nothing() {
    let app = open();
    app.host.stand_in(|_, _| Err("host.plugins.call timed out".into()));
    assert_eq!(call(&app, "others.staff", json!({})), json!({ "off": true }));
    app.host.stand_in(|_, _| Ok(staff()));
    call(&app, "others.staff", json!({}));
    app.host.stand_in(|_, _| Err("host.plugins.call timed out".into()));
    let late = call(&app, "others.staff", json!({}));
    assert_eq!((late["people"].as_array().unwrap().len(), &late["fresh"]), (2, &json!(false)));
    app.host.stand_in(|_, _| Err("plugin hr_records is not running".into()));
    assert_eq!(call(&app, "others.staff", json!({}))["fresh"], false);
    app.host.stand_in(|_, _| Ok(json!({ "nothing": 1 })));
    assert_eq!(call(&app, "others.staff", json!({}))["people"].as_array().unwrap().len(), 2, "an answer of the wrong shape does not take the place of a good one");
    for why in ["plugin hr_records is not installed", "hr_records 9.0.0 is not in range ^0.1", "hr_records does not provide hr_records_own_staff"] {
        app.host.stand_in(move |_, _| Err(why.into()));
        assert_eq!(call(&app, "others.staff", json!({})), json!({ "off": true }), "{why}");
    }
    app.host.stand_in(|_, _| Err("host.plugins.call timed out".into()));
    assert_eq!(call(&app, "others.staff", json!({})), json!({ "off": true }), "what a removed plugin said is forgotten");
}

#[test]
fn items_become_parts_once_with_their_stock() {
    let app = open();
    app.host.stand_in(|_, p| if p["id"] == "inventory" { { assert_eq!((&p["method"], p["args"].as_object().unwrap().len()), (&json!("inventory_on_day"), 1)); Ok(json!({ "summary": "1 items.", "result": { "day": p["args"]["day"], "currency": null, "items": [{ "id": 7, "name": "케이블 타이", "detail": "200mm", "sku": "CT-1", "stock": 200, "price": 30.5, "amount": 6100 }], "unknown": 0 } })) } } else { Err("no".into()) });
    assert_eq!(call(&app, "others.stock", json!({}))["items"][0]["name"], "케이블 타이");
    let id = call(&app, "others.take_stock", json!({ "ids": [7, 9] }))["ids"][0].clone();
    let part = call(&app, "detail", json!({ "kind": "part", "id": id }));
    assert_eq!((&part["name"], &part["code"], &part["stock"], &part["price"]), (&json!("케이블 타이 200mm"), &json!("CT-1"), &json!(200), &json!(30.5)));
    assert_eq!(call(&app, "others.stock", json!({}))["items"], json!([]));
    app.host.stand_in(|_, _| Ok(json!({ "summary": "2 items.", "result": { "items": [{ "id": "a", "name": "긴 코드", "sku": "x".repeat(101), "stock": 1 }, { "id": 8, "name": "너트", "detail": "", "sku": "N-1", "stock": 2.3456, "price": null }] } })));
    call(&app, "others.stock", json!({}));
    let out = call(&app, "others.take_stock", json!({ "ids": ["a", 8] }));
    assert_eq!((out["ids"].as_array().unwrap().len(), &out["failed"][0]["name"], &out["failed"][0]["why"]), (1, &json!("긴 코드"), &json!("bad.code")));
}

#[test]
fn gives_open_due_days_without_samples() {
    let app = open();
    let now = plugin_kit::now_ms();
    let today = day_of(now);
    let asset = call(&app, "asset.save", json!({ "name": "펌프" }))["id"].clone();
    let due = crate::others::at(now, 0, 17, 30);
    call(&app, "work.save", json!({ "title": "오늘", "due": due, "due_time": true, "asset": asset, "about": "비밀" }));
    call(&app, "work.save", json!({ "title": "내일", "due": due + DAY, "due_time": false }));
    let done = call(&app, "work.save", json!({ "title": "끝", "due": due }))["id"].clone();
    call(&app, "work.complete", json!({ "id": done }));
    call(&app, "sample.load", json!({}));
    let ask = |to: i64| give(&app, "equipment_maintenance_due_dates", json!({ "from": today.to_string(), "to": plus(today, to).to_string() }));
    let got = ask(1);
    assert_eq!(got["dates"].as_array().unwrap().len(), 2);
    assert_eq!((&got["dates"][0]["title"], &got["dates"][0]["time"], &got["dates"][0]["asset"], &got["dates"][1]["time"], &got["more"]), (&json!("오늘"), &json!("17:30"), &json!("펌프"), &Value::Null, &json!(false)));
    assert!(!got.to_string().contains("비밀"));
    assert_eq!(ask(0)["dates"].as_array().unwrap().len(), 1);
    assert!(app.call("equipment_maintenance_due_dates", &json!({ "from": today.to_string(), "to": plus(today, 366).to_string() })).is_err());
    assert!(app.call("equipment_maintenance_due_dates", &json!({ "from": today.to_string(), "to": plus(today, -1).to_string() })).is_err());
}

#[test]
fn gives_what_the_month_cost_with_corrections() {
    let app = open();
    let month = day_of(plugin_kit::now_ms()).format("%Y-%m").to_string();
    call(&app, "sample.load", json!({}));
    let ask = || give(&app, "equipment_maintenance_month_purchases", json!({ "month": month }));
    assert_eq!((&ask()["supply"], &ask()["count"]), (&json!(0), &json!(0)), "samples stay out");
    call(&app, "prefs.save", json!({ "currency": "USD" }));
    let order = call(&app, "order.save", json!({ "items": [{ "part": null, "name": "Belt", "qty": 5, "price": 10.25 }], "extras": [{ "name": "Shipping", "kind": "amount", "value": 9 }] }))["id"].clone();
    call(&app, "order.approve", json!({ "id": order }));
    let item = call(&app, "detail", json!({ "kind": "order", "id": order }))["items"][0]["id"].clone();
    call(&app, "order.receive", json!({ "id": order, "lines": [{ "item": item, "qty": 3, "price": 10.25 }] }));
    call(&app, "order.receive", json!({ "id": order, "lines": [{ "item": item, "qty": -1, "price": 10.25 }] }));
    let got = ask();
    assert_eq!((&got["supply"], &got["count"], &got["currency"], &got["month"]), (&json!(2050), &json!(2), &json!("USD"), &json!(month)));
    assert!(app.call("equipment_maintenance_month_purchases", &json!({ "month": "2026-13" })).is_err());
}
