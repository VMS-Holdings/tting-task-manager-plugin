use super::*;
use crate::app::METHODS;
use crate::db;
use crate::mcp::Server;
use crate::tools::{EDIT, MONEY, SAMPLE, SETTINGS};

#[test]
fn gives_an_assistant_the_same_numbers_and_checks() {
    let app = sample();
    let edit = |args: Value| tools::call(&app, EDIT, &args, None, false);
    let money = |transfers: Value| tools::call(&app, MONEY, &json!({ "action": "move", "transfers": transfers }), None, false);
    let undo = |word: &Value| tools::call(&app, "savings_goals_undo", &json!({ "undo": word }), None, false);
    let capacity = |args: Value| tools::call(&app, SETTINGS, &args, None, false);
    let all = tools::call(&app, "savings_goals_overview", &json!({}), None, false).unwrap();
    assert_eq!((&all["result"]["needed_monthly"], &all["result"]["short"], &all["result"]["sample"], &all["result"]["more_this_month"]), (&json!(1_053_890), &json!(153_890), &json!(true), &json!(1_053_890)));
    let split = tools::call(&app, "savings_goals_plan", &json!({ "action": "split", "amount": 0 }), None, false).unwrap();
    assert_eq!(split["result"]["goals"][4]["amount"], 271_110);
    let ids = |names: &[&str]| names.iter().map(|n| id(&app, n)).collect::<Vec<_>>();
    let plan = tools::call(&app, "savings_goals_plan", &json!({ "action": "replan", "move_first": ids(&["새 노트북", "비상금"]) }), None, false).unwrap();
    assert_eq!((&plan["result"]["needed_after"], plan["result"]["changes"].as_array().unwrap().len()), (&json!(894_800), 2));
    let travel = id(&app, "가족 여행");
    let moved = money(json!([{ "from": "outside", "to": "unassigned", "amount": 100_000 }, { "from": "unassigned", "to": travel, "amount": 1_000_000 }])).unwrap();
    assert_eq!((&moved["result"]["unassigned"], &goal(&app, "가족 여행")["held"]), (&json!(0), &json!(1_900_000)));
    let rev = state(&app)["rev"].clone();
    assert!(money(json!([{ "from": "outside", "to": travel, "amount": 5 }, { "from": "unassigned", "to": travel, "amount": 1 }])).is_err());
    assert!(edit(json!({ "action": "add", "goals": [{ "name": "카메라", "target": 10 }, { "name": "가족여행", "target": 10 }] })).unwrap_err().1.contains("allow_duplicate"));
    assert!(edit(json!({ "action": "update", "goals": [{ "id": travel, "due": "2020-01" }] })).is_err());
    assert_eq!(state(&app)["rev"], rev);
    let changed = edit(json!({ "action": "update", "goals": [{ "id": travel, "due": "2027-08", "paused": true }] })).unwrap();
    assert_eq!((&changed["result"]["before"][0]["due"], &changed["result"]["after"][0]["state"]), (&json!("2027-06"), &json!("paused")));
    undo(&changed["result"]["undo"]).unwrap();
    assert!(undo(&changed["result"]["undo"]).unwrap_err().1.contains("Nothing was changed"));
    assert_eq!(goal(&app, "가족 여행")["due"], "2027-06");
    let cleared = capacity(json!({ "action": "set_capacity", "amount": null })).unwrap();
    assert!(state(&app)["capacity"].is_null() && capacity(json!({ "action": "set_capacity" })).is_err());
    undo(&cleared["result"]["undo"]).unwrap();
    assert_eq!(state(&app)["capacity"], 900_000);
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = sample();
    let travel = id(&app, "가족 여행");
    let args = json!({ "action": "delete", "ids": [travel] });
    assert!(tools::call(&app, EDIT, &args, None, false).unwrap_err().1.contains("approval"));
    let card = tools::card(&app, EDIT, &args, "ko").unwrap();
    assert!(card["rows"][0]["value"].as_str().unwrap().contains("가족 여행"));
    call(&app, "money.move", json!({ "from": "pool", "to": travel, "amount": 1 }));
    assert!(tools::call(&app, EDIT, &args, Some(&card["stamp"]), false).unwrap_err().1.contains("changed"));
    let card = tools::card(&app, EDIT, &args, "ko").unwrap();
    let out = tools::call(&app, EDIT, &args, Some(&card["stamp"]), false).unwrap();
    assert!(out["result"]["undo"].is_null() && out["undo"].is_null());
    assert_eq!(state(&app)["pool"], 1_800_000);
    let args = json!({ "action": "clear" });
    let card = tools::card(&app, SAMPLE, &args, "ko").unwrap();
    tools::call(&app, SAMPLE, &args, Some(&card["stamp"]), false).unwrap();
    assert_eq!(state(&app)["empty"], true);
}

#[test]
fn cancels_a_record_from_a_card() {
    let app = sample();
    call(&app, "money.move", json!({ "from": "pool", "to": id(&app, "비상금"), "amount": 5_000 }));
    let all = tools::call(&app, "savings_goals_history", &json!({ "from": TODAY }), None, false).unwrap();
    let args = json!({ "action": "cancel", "record": all["result"]["records"][0]["record"] });
    let card = tools::card(&app, MONEY, &args, "ko").unwrap();
    assert_eq!(card["rows"][1]["value"], "안 나눈 돈 → 비상금 5,000원");
    tools::call(&app, MONEY, &args, Some(&card["stamp"]), false).unwrap();
    assert_eq!(state(&app)["pool"], 900_000);
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = sample();
    let server = Server(app);
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    let list = tools::list(true);
    assert!(list.iter().all(|t| t["ask"].is_null() && t["covers"].is_null()));
    let actions = |name: &str| list.iter().find(|t| t["name"] == name).unwrap()["inputSchema"]["properties"]["action"]["enum"].clone();
    assert_eq!((actions(EDIT), actions(MONEY), actions(SAMPLE)), (json!(["add", "update", "end", "reopen"]), json!(["move"]), json!(["load"])));
    for (tool, args) in [(EDIT, json!({ "action": "delete", "ids": [1] })), (MONEY, json!({ "action": "cancel", "record": "x" })), (SAMPLE, json!({ "action": "clear" }))] {
        assert_eq!(server.call(tool, &args)["isError"], true, "{tool}");
    }
    assert!(server.call(MONEY, &json!({ "action": "move", "transfers": [{ "from": "outside", "to": "unassigned", "amount": 1 }] }))["isError"].is_null());
    assert_eq!(server.call("savings_goals_nothing", &json!({}))["isError"], true);
}

#[test]
fn says_what_is_wrong_and_changes_nothing() {
    let app = sample();
    let before = state(&app);
    let travel = id(&app, "가족 여행");
    for (tool, args, says) in [
        (EDIT, json!({ "action": "money", "transfers": [] }), "`action` must be one of: add, update, end, reopen, delete"),
        (EDIT, json!({ "action": "end", "ids": [travel] }), "does not take `ids`"),
        (EDIT, json!({ "action": "end" }), "needs `id`"),
        (EDIT, json!({ "action": "add", "goals": [{ "name": "카메라", "target": 10, "paused": true }] }), "does not take `paused`"),
        (EDIT, json!({ "action": "update", "goals": [{ "id": travel, "price": 10 }] }), "does not take `price`"),
        (EDIT, json!({ "action": "update", "goals": [{ "id": travel, "move": "top" }] }), "`up` or `down`"),
        (MONEY, json!({ "action": "move", "transfers": [{ "from": travel, "to": "outside", "amount": 900_001 }] }), "Nothing was changed"),
        (SETTINGS, json!({ "action": "set_currency", "currency": "USD" }), "currency"),
        (SAMPLE, json!({ "action": "load" }), "sample"),
        ("savings_goals_overview", json!({ "all": true }), "does not take `all`"),
        ("savings_goals_overview", json!({ "ended": "yes" }), "`ended` must be true or false"),
        (MONEY, json!({ "action": "move", "transfers": [{ "from": "outside", "to": "unassigned", "amount": 5, "date": "2026-12-01" }] }), "does not take `date`"),
        (MONEY, json!({ "action": "move", "transfers": [{ "from": "outside", "to": "unassigned", "amount": 5, "memo": 7 }] }), "`memo` must be a text"),
        (MONEY, json!({ "action": "move", "transfers": ["all"] }), "must be an object"),
        (EDIT, json!({ "action": "add", "goals": [{ "name": "가족 여행", "target": 5 }], "allow_duplicate": "true" }), "`allow_duplicate` must be true or false"),
        (EDIT, json!({ "action": "update", "goals": [{ "id": travel, "memo": 7 }] }), "`memo` must be a text"),
        ("savings_goals_history", json!({ "goal": "1" }), "`goal` must be a goal id"),
        ("savings_goals_history", json!({ "from": 20261201 }), "`from` must be a day"),
        ("savings_goals_plan", json!({ "action": "split", "capacity": 5 }), "does not take `capacity`"),
        ("savings_goals_plan", json!({ "action": "replan", "move_first": [travel.to_string()] }), "`move_first` must be a list of goal ids"),
        ("savings_goals_plan", json!({ "action": "replan", "keep": travel }), "`keep` must be a list of goal ids"),
        ("savings_goals_plan", json!({ "action": "replan", "months": [{ "id": travel, "month": "2027-08", "modus": "by" }] }), "does not take `modus`"),
        ("savings_goals_plan", json!({ "action": "replan", "months": [{ "id": travel, "month": "2027-08", "mode": "before" }] }), "`mode` must be `at` or `by`"),
    ] {
        let said = tools::call(&app, tool, &args, None, false).unwrap_err().1;
        assert!(said.contains(says), "{tool} {args}: {said}");
    }
    for keep in [json!("false"), json!(0)] {
        assert!(tools::card(&app, EDIT, &json!({ "action": "delete", "ids": [travel], "keep_money": keep }), "ko").unwrap_err().1.contains("`keep_money` must be true or false"));
    }
    assert!(tools::card(&app, EDIT, &json!({ "action": "delete", "ids": [travel, "2"] }), "ko").unwrap_err().1.contains("`ids` must be"));
    assert_eq!(state(&app), before);
}

#[test]
fn an_ended_goal_keeps_all_an_assistant_can_read() {
    let app = App::test("ko", TODAY);
    let a = add(&app, "카메라", 500_000, json!("2027-03"), 100_000);
    let edit = |args: Value| tools::call(&app, EDIT, &args, None, false).unwrap();
    edit(json!({ "action": "update", "goals": [{ "id": a, "memo": "중고도 괜찮음" }] }));
    edit(json!({ "action": "end", "id": a }));
    let all = tools::call(&app, "savings_goals_overview", &json!({ "ended": true }), None, false).unwrap()["result"].clone();
    assert_eq!(all["ended"], json!([{ "id": a, "name": "카메라", "kind": "other", "target": 500_000, "due": "2027-03", "monthly": null, "memo": "중고도 괜찮음", "ended_on": TODAY, "held_when_ended": 100_000, "sample": false }]));
}

#[test]
fn every_part_of_the_screen_and_the_storage_is_declared() {
    let (told, list) = (tools::contract(), tools::list(false));
    let covered: Vec<&str> = list.iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    for m in METHODS {
        assert!(covered.contains(&m) != told["left_out"][m].is_string(), "{m} is either covered or left out");
    }
    assert!(covered.iter().copied().chain(told["left_out"].as_object().unwrap().keys().map(String::as_str)).all(|m| METHODS.contains(&m)));
    assert_eq!(told["asks"], json!(["goal.delete", "record.cancel", "sample.clear"]));
    let app = App::test("ko", TODAY);
    let tables = db::all(&app.db().unwrap(), "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name", [], |r| r.get::<_, String>(0)).unwrap();
    let mut named: Vec<&String> = told["data"].as_object().unwrap().keys().collect();
    named.sort();
    assert_eq!(named, tables.iter().collect::<Vec<_>>());
}
