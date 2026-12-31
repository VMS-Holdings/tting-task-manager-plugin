use super::*;
use crate::app::METHODS;
use crate::mcp::Server;
use crate::tools::{EDIT, EDIT_RECORD, HISTORY, OVERVIEW, REVIEW, SAMPLE, SETTINGS};
use crate::{db, find_app_env, tools};

fn tool(app: &App, name: &str, args: Value) -> Value {
    tools::call(app, name, &args, None, false).unwrap_or_else(|e| panic!("{name}: {e:?}"))["result"].clone()
}

fn refused(app: &App, name: &str, args: Value) -> String {
    tools::call(app, name, &args, None, false).unwrap_err().1
}

#[test]
fn tools_see_what_the_screen_sees() {
    let app = sample();
    let o = tool(&app, OVERVIEW, json!({}));
    assert_eq!((&o["today"], &o["all_this_week"]["rate"], &o["sample"]["habits"]), (&json!("2026-12-29"), &json!(80), &json!(5)));
    assert_eq!((&o["habits"][4]["streak"]["now"], &o["habits"][0]["on_day"]["amount"], &o["habits"][0]["last_4_weeks_rate"]), (&json!(11), &json!(2), &json!(68)));
    let h = tool(&app, HISTORY, json!({ "habit_id": 2 }));
    assert_eq!((h["records"].as_array().unwrap().len(), h["weeks"].as_array().unwrap().len(), &h["more"]), (24, 5, &json!(false)));
    let r = tool(&app, REVIEW, json!({}));
    assert_eq!((&r["went_well"]["habit_id"], &r["habits"][0]["then"], &r["habits"][2]["change"]["day"]), (&json!(5), &json!(93), &json!(4)));
    assert!(refused(&app, HISTORY, json!({ "from": "2025-01-01" })).contains("366"));
    assert!(refused(&app, OVERVIEW, json!({ "day": "2027-01-01" })).contains("2026-12-29"));
}

#[test]
fn tools_write_all_or_nothing() {
    let app = sample();
    let out = tool(&app, EDIT_RECORD, json!({ "action": "write", "records": [{ "habit_id": 1, "how": "add", "amount": 2 }, { "habit_id": 1, "how": "add" }, { "habit_id": 2, "date": "2026-12-28", "how": "done", "note": "late" }] }));
    assert_eq!((&out["records"][1]["was"]["amount"], &out["records"][1]["record"]["amount"], &out["records"][2]["streak"]["now"]), (&json!(4), &json!(5), &json!(7)));
    let said = refused(&app, EDIT_RECORD, json!({ "action": "write", "records": [{ "habit_id": 1, "how": "add", "amount": 1 }, { "habit_id": 1, "how": "add", "amount": -1 }] }));
    assert!(said.contains("record 2") && said.contains("1000000"), "{said}");
    assert_eq!(rows_amount(&app, 1), 5);
    assert!(refused(&app, EDIT_RECORD, json!({ "action": "write", "records": [{ "habit_id": 1, "how": "add", "date": "2026-12-30" }] })).contains("after today"));
    assert!(refused(&app, EDIT_RECORD, json!({ "action": "write", "records": [{ "habit_id": 77, "how": "add" }] })).contains("habits_overview"));
    assert!(refused(&app, EDIT_RECORD, json!({ "action": "write", "records": [] })).contains("1 to 30"));
}

#[test]
fn tools_make_and_change_habits() {
    let app = App::test("en", TUESDAY);
    let made = tool(&app, EDIT, json!({ "action": "add", "habits": [{ "name": "Read", "goal": 10, "unit": "pages" }, { "name": "Stretch", "freq": { "type": "days", "days": [0, 1, 2, 3, 4] }, "reminders": ["07:30"] }] }));
    assert_eq!((&made["added"][0]["kind"], &made["added"][0]["step"], &made["added"][1]["kind"]), (&json!("amount"), &json!(10), &json!("check")));
    let again = tool(&app, EDIT, json!({ "action": "add", "habits": [{ "name": "read" }] }));
    assert_eq!((again["added"].as_array().unwrap().len(), &again["already_there"][0]["name"]), (0, &json!("Read")));
    let changed = tool(&app, EDIT, json!({ "action": "update", "habit_id": 1, "set": { "goal": 6 } }));
    assert_eq!((&changed["changed"]["goal"], &changed["habit"]["step"], &changed["habit"]["unit"]), (&json!({ "was": 10, "now": 6 }), &json!(6), &json!("pages")));
    for (name, args, says) in [
        (EDIT, json!({ "action": "update", "habit_id": 2, "set": { "goal": 6 } }), "`kind` amount"),
        (EDIT, json!({ "action": "update", "habit_id": 2, "set": { "kind": "amount" } }), "needs a `goal`"),
        (EDIT, json!({ "action": "update", "habit_id": 1, "set": { "color": "red" } }), "It takes: name"),
        (EDIT, json!({ "action": "update", "habit_id": 1, "set": { "freq": { "type": "weekly", "n": 9 } } }), "1 to 6"),
        (EDIT, json!({ "action": "update", "habit_id": 1 }), "needs `set`"),
        (SETTINGS, json!({ "action": "set_week_start", "week_start": "friday" }), "monday or sunday"),
        (SAMPLE, json!({ "action": "load" }), "no habits"),
        (EDIT_RECORD, json!({ "action": "write", "records": [{ "habit_id": 1, "action": "add" }] }), "does not take `action`"),
        (EDIT, json!({ "action": "burn" }), "must be one of: add"),
    ] {
        let said = refused(&app, name, args);
        assert!(said.contains(says), "{said}");
    }
    tool(&app, EDIT, json!({ "action": "archive", "habit_id": 1 }));
    assert!(refused(&app, EDIT_RECORD, json!({ "action": "write", "records": [{ "habit_id": 1, "how": "done" }] })).contains("Restore"));
    tool(&app, EDIT, json!({ "action": "restore", "habit_id": 1 }));
    assert_eq!(call(&app, "state", json!({}))["active"], 2);
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = sample();
    let run = |name: &str, args: &Value, stamp: &Value| tools::call(&app, name, args, Some(stamp), false);
    let days = json!({ "action": "clear", "days": [{ "habit_id": 1, "date": "2026-12-29" }, { "habit_id": 2, "date": "2026-12-15" }] });
    assert!(refused(&app, EDIT_RECORD, days.clone()).contains("approval"));
    let card = tools::card(&app, EDIT_RECORD, &days, "ko").unwrap();
    assert_eq!(card["rows"][0]["value"], "물 마시기, 2026-12-29: 2잔\n책 읽기, 2026-12-15: 못 했어요, 메모 “야근하고 바로 잠”");
    press(&app, 1, "2026-12-29", "add");
    assert!(run(EDIT_RECORD, &days, &card["stamp"]).unwrap_err().1.contains("changed"));
    assert_eq!(rows_amount(&app, 1), 3);
    run(EDIT_RECORD, &days, &tools::card(&app, EDIT_RECORD, &days, "en").unwrap()["stamp"]).unwrap();
    assert_eq!(rows_amount(&app, 1), 0);
    assert!(refused(&app, EDIT_RECORD, days).contains("nothing is written"));

    let delete = json!({ "action": "delete", "habit_ids": [5, 5] });
    let card = tools::card(&app, EDIT, &delete, "ko").unwrap();
    assert_eq!(card["rows"][0]["value"], "화분 돌보기: 기록 11일");
    run(EDIT, &delete, &card["stamp"]).unwrap();
    let clear = json!({ "action": "clear" });
    let card = tools::card(&app, SAMPLE, &clear, "ko").unwrap();
    assert_eq!(card["rows"][0], json!({ "label": "습관", "value": "4개" }));
    run(SAMPLE, &clear, &card["stamp"]).unwrap();
    assert_eq!(call(&app, "state", json!({}))["active"], 0);
    assert!(tools::card(&app, EDIT, &json!({ "action": "archive", "habit_id": 1 }), "ko").is_err());
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = App::test("en", TUESDAY);
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    let list = server.handle(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })).unwrap()["result"]["tools"].clone();
    let list = list.as_array().unwrap();
    assert!(list.iter().all(|t| t["ask"].is_null() && t["covers"].is_null()));
    let actions = |name: &str| list.iter().find(|t| t["name"] == name).unwrap()["inputSchema"]["properties"]["action"]["enum"].clone();
    assert_eq!([EDIT, EDIT_RECORD, SAMPLE].map(actions), [json!(["add", "update", "archive", "restore"]), json!(["write"]), json!(["load"])]);
    assert!(server.call(SAMPLE, &json!({ "action": "load" }))["isError"].is_null());
    for (name, args) in [(EDIT, json!({ "action": "delete", "habit_ids": [1] })), (EDIT_RECORD, json!({ "action": "clear", "days": [{ "habit_id": 1, "date": "2026-12-29" }] })), (SAMPLE, json!({ "action": "clear" }))] {
        let said = server.call(name, &args);
        assert!(said["isError"] == true && said["content"][0]["text"].as_str().unwrap().contains("inside the app"), "{said}");
    }
    assert_eq!(server.call("habits_nothing", &json!({}))["isError"], true);
    assert_eq!(server.call(OVERVIEW, &Value::Null)["content"][0]["text"], "5 habits. 1 of 5 done on 2026-12-29.");
}

#[test]
fn every_part_of_the_screen_and_the_storage_is_declared() {
    let (told, list) = (tools::contract(), tools::list(false));
    let covered: Vec<&str> = list.iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    for m in METHODS {
        assert!(covered.contains(&m) != told["left_out"][m].is_string(), "{m} is either covered or left out");
    }
    assert!(covered.iter().copied().chain(told["left_out"].as_object().unwrap().keys().map(String::as_str)).all(|m| METHODS.contains(&m)));
    assert_eq!(told["asks"], json!(["habit.delete", "sample.clear"]));
    let app = App::test("en", TUESDAY);
    let tables = db::all(&app.db().unwrap(), "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name", [], |r| r.get::<_, String>(0)).unwrap();
    let mut named: Vec<&String> = told["data"].as_object().unwrap().keys().collect();
    named.sort();
    assert_eq!(named, tables.iter().collect::<Vec<_>>());
}

#[test]
fn tools_read_what_was_put_away() {
    let app = sample();
    tool(&app, EDIT, json!({ "action": "archive", "habit_id": 1 }));
    let water = tool(&app, OVERVIEW, json!({}))["archived"][0].clone();
    assert_eq!((&water["goal"], &water["freq"]["type"], &water["total_days"], &water["away"]), (&json!(8), &json!("days"), &json!(24), &json!([{ "from": "2026-12-29", "to": null }])));
    assert_eq!(water["total_amount"], habit(&app, 1)["amount_all"]);
    app.set_now("2027-01-02T10:00");
    tool(&app, EDIT, json!({ "action": "restore", "habit_id": 1 }));
    assert_eq!(tool(&app, OVERVIEW, json!({}))["habits"][0]["away"], json!([{ "from": "2026-12-29", "to": "2027-01-01" }]));
}

#[test]
fn tools_know_what_was_decided_on_the_screen() {
    let app = sample();
    assert_eq!(tool(&app, REVIEW, json!({}))["on_screen"], Value::Null);
    call(&app, "review.run", json!({}));
    let left = || {
        let r = tool(&app, REVIEW, json!({}));
        r["habits"].as_array().unwrap().iter().map(|x| (x["habit_id"].as_i64().unwrap(), x["change"].clone(), x["left_as_it_is"] == true)).collect::<Vec<_>>()
    };
    let before = left();
    assert!(before.len() == 3 && before.iter().all(|x| !x.2));
    call(&app, "review.keep", json!({ "habit_id": before[0].0 }));
    assert_eq!(left().iter().map(|x| x.2).collect::<Vec<_>>(), [true, false, false]);
    before.iter().for_each(|x| drop(call(&app, "review.keep", json!({ "habit_id": x.0 }))));
    assert!(left().iter().all(|x| x.2));

    app.set_now("2027-01-05T10:00");
    let next = left();
    assert!(next.iter().any(|x| before.iter().any(|y| (y.0, &y.1) == (x.0, &x.1))) && next.iter().all(|x| !x.2), "the same change, from other weeks: {next:?}");
    app.set_now("2027-01-26T10:00");
    for (id, day) in [(2, "04"), (2, "11"), (2, "18"), (1, "05"), (1, "06"), (1, "07"), (1, "08")] {
        press(&app, id, &format!("2027-01-{day}"), "done");
    }
    let book = |of: &[(i64, Value, bool)]| of.iter().find(|x| x.0 == 2).cloned();
    assert_eq!((book(&before).map(|x| x.1), book(&left())), (Some(Value::Null), Some((2, json!({ "kind": "weekly", "n": 1 }), false))));
    assert_eq!(tool(&app, REVIEW, json!({}))["on_screen"]["to"], "2026-12-27");
}

#[test]
fn a_decision_holds_for_the_change_it_was_made_on() {
    let app = sample();
    call(&app, "review.run", json!({}));
    let water = || tool(&app, REVIEW, json!({}))["habits"].as_array().unwrap().iter().find(|x| x["habit_id"] == 1).unwrap().clone();
    call(&app, "review.keep", json!({ "habit_id": 1 }));
    assert_eq!((&water()["change"]["goal"], &water()["left_as_it_is"]), (&json!(6), &json!(true)));
    tool(&app, EDIT, json!({ "action": "update", "habit_id": 1, "set": { "goal": 5 } }));
    assert_eq!((&water()["change"], &water()["left_as_it_is"]), (&Value::Null, &json!(false)), "another suggestion in the same weeks");
}

#[test]
fn every_change_is_seen() {
    let app = sample();
    let rev = || call(&app, "rev", json!({}))["rev"].as_i64().unwrap();
    let before = rev();
    tool(&app, EDIT_RECORD, json!({ "action": "write", "records": [{ "habit_id": 1, "how": "add" }] }));
    assert_eq!(rev(), before + 1);
    tool(&app, SETTINGS, json!({ "action": "set_week_start", "week_start": "sunday" }));
    assert_eq!(rev(), before + 2);
    call(&app, "text.keep", json!({ "text": "x" }));
    assert_eq!(rev(), before + 2);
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
