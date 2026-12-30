use super::*;
use crate::mcp::Server;
use crate::rpc::Rpc;
use crate::{LANGS, find_app_env, tools};
use std::path::Path;

const TODAY: &str = "2026-12-30";

fn edit(h: &Home, args: Value) -> Rpc {
    tools::call(&h.app, "house_chores_edit", &args, None, false)
}

fn ok(h: &Home, args: Value) -> Value {
    edit(h, args.clone()).unwrap_or_else(|e| panic!("{args}: {e:?}"))["result"].clone()
}

fn refused(h: &Home, args: Value) -> String {
    edit(h, args).unwrap_err().1
}

fn read(h: &Home, tool: &str, args: Value) -> Value {
    tools::call(&h.app, tool, &args, None, false).unwrap()["result"].clone()
}

/// Shows the card and does what it says.
fn approved(h: &Home, args: Value) -> (Value, Value) {
    let card = tools::card(&h.app, "house_chores_edit", &args, "ko").unwrap();
    let out = tools::call(&h.app, "house_chores_edit", &args, Some(&card["stamp"]), false).unwrap();
    (card, out["result"].clone())
}

#[test]
fn there_are_four_tools_and_cards_only_in_the_app() {
    let inside = tools::list(false);
    let names: Vec<&str> = inside.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["house_chores_home", "house_chores_schedule", "house_chores_history", "house_chores_edit"]);
    let asks = json!(["review", "replan", "delete_task", "delete_room", "delete_member", "delete_record", "clear_sample"]);
    assert_eq!((&inside[3]["ask"], inside[3]["inputSchema"]["properties"]["action"]["enum"].as_array().unwrap().len()), (&asks, 23));
    let outside = tools::list(true);
    assert!(outside.iter().all(|t| t["ask"].is_null()));
    let left = outside[3]["inputSchema"]["properties"]["action"]["enum"].as_array().unwrap();
    assert!(left.len() == 16 && left.iter().all(|a| !asks.as_array().unwrap().contains(a)));
    assert!(outside[3]["inputSchema"]["properties"]["record"].is_null());
    let all: String = inside.iter().map(Value::to_string).collect();
    assert!(all.is_ascii());

    let h = home();
    let t = h.task("a", json!({}));
    let server = Server(h.app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(server.call("house_chores_edit", &json!({ "action": "delete_task", "task": t }))["isError"], true);
    assert!(server.call("house_chores_edit", &json!({ "action": "complete", "task": t }))["isError"].is_null());
    assert_eq!(server.call("house_chores_nothing", &json!({}))["isError"], true);
}

#[test]
fn builds_and_reads_a_house_by_id() {
    let app = App::test("ko");
    at(&app, "2026-12-30T11:00");
    let h = Home { app, ana: 1, bo: 2, cy: 3, room: 1 };
    assert_eq!(ok(&h, json!({ "action": "add_member", "name": "Ana" }))["id"], 1);
    ok(&h, json!({ "action": "add_member", "name": "Bo" }));
    ok(&h, json!({ "action": "add_member", "name": "Cy", "limited": true }));
    ok(&h, json!({ "action": "update_member", "member": h.cy, "hint": "여섯 살" }));
    ok(&h, json!({ "action": "set_points", "member": h.bo, "points": [1, 2, 3, 4, 5, 6, 7] }));
    ok(&h, json!({ "action": "set_alarm", "member": h.bo, "at": "19:00" }));
    let tasks = json!([
        { "name": "설거지", "type": "repeat", "every": 1, "unit": "day", "members": [1], "rotate": false },
        { "name": "분리수거", "type": "repeat", "every": 1, "unit": "day", "days": ["tue", "thu"], "must": true },
        { "name": "커튼 떼기", "type": "once", "due": "2027-01-01", "effort": 2 }
    ]);
    ok(&h, json!({ "action": "add_room", "kind": "kitchen", "tasks": tasks }));
    let v = read(&h, "house_chores_home", json!({}));
    assert_eq!(
        (&v["rooms"][0]["name"], &v["members"][2]["role"], &v["members"][2]["hint"], &v["members"][1]["alarm"]),
        (&json!("주방"), &json!("limited"), &json!("여섯 살"), &json!("19:00"))
    );
    assert_eq!(v["members"][1]["points"], json!([1, 2, 3, 4, 5, 6, 7]));
    assert_eq!((&v["tasks"][1]["days"], &v["tasks"][1]["due"], &v["tasks"][2]["due"]), (&json!(["tue", "thu"]), &json!("2026-12-31"), &json!("2027-01-01")));
    assert_eq!(read(&h, "house_chores_home", json!({ "find": "설거" }))["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(read(&h, "house_chores_home", json!({ "member": h.bo }))["tasks"].as_array().unwrap().len(), 2);

    ok(&h, json!({ "action": "update_task", "task": 1, "change": { "effort": 3, "members": [], "months": [1, 12] } }));
    let t = h.get(1);
    assert_eq!((&t["effort"], &t["follow"], &t["months"], &t["every"], &t["clean"]), (&json!(3), &json!(true), &json!([1, 12]), &json!(1), &json!(60)));
    ok(&h, json!({ "action": "update_task", "task": 2, "change": { "days": [], "name": "재활용" } }));
    assert_eq!((&h.get(2)["days"], &h.get(2)["must"], &h.get(2)["name"]), (&Value::Null, &json!(true), &json!("재활용")));
    ok(&h, json!({ "action": "copy_room", "room": 1, "name": "작은 주방" }));
    ok(&h, json!({ "action": "update_room", "room": 2, "members": [h.bo] }));
    let room = &state(&h.app)["rooms"][1];
    assert_eq!((&room["name"], &room["kind"], &room["members"], &room["count"]), (&json!("작은 주방"), &json!("kitchen"), &json!([h.bo]), &json!(3)));
    ok(&h, json!({ "action": "add_tasks", "room": 2, "tasks": [{ "name": "x", "type": "demand" }] }));
    ok(&h, json!({ "action": "switch_member", "member": h.bo }));
    assert_eq!(state(&h.app)["me"], h.bo);
    assert!(refused(&h, json!({ "action": "load_sample" })).len() > 10);
}

#[test]
fn moves_the_plan_and_marks_done_for_someone() {
    let h = home();
    let t = h.task("설거지", json!({ "members": [h.ana] }));
    let day = read(&h, "house_chores_schedule", json!({}));
    let line = &day["rows"][0];
    assert_eq!((&line["name"], &line["member_name"], &line["room"]), (&json!("설거지"), &json!("Ana"), &json!("주방")));
    assert!(day["text"].as_str().unwrap().contains("- 설거지"));
    let row = line["row"].clone();
    ok(&h, json!({ "action": "assign", "row": row, "member": h.bo, "day": "2027-01-01" }));
    assert_eq!((h.lines(TODAY), h.row("2027-01-01", t)["member"].clone()), (vec![], json!(h.bo)));
    assert!(refused(&h, json!({ "action": "assign", "row": row, "member": h.bo })).contains("No line"));
    ok(&h, json!({ "action": "assign", "task": t, "member": h.cy }));
    let row = h.row(TODAY, t)["id"].clone();
    ok(&h, json!({ "action": "remind", "row": row, "at": "20:00" }));
    assert_eq!(h.row(TODAY, t)["remind"], "20:00");
    ok(&h, json!({ "action": "remind", "row": row, "at": "" }));
    ok(&h, json!({ "action": "pin", "row": row, "pinned": false }));
    assert_eq!((&h.row(TODAY, t)["remind"], &h.row(TODAY, t)["pinned"]), (&Value::Null, &json!(false)));
    ok(&h, json!({ "action": "unassign", "row": row }));
    assert!(h.lines(TODAY).is_empty());

    assert_eq!(ok(&h, json!({ "action": "complete", "task": t, "by": h.bo }))["points"], 1);
    let again = edit(&h, json!({ "action": "complete", "task": t, "by": h.ana })).unwrap();
    assert!(again["summary"].as_str().unwrap().contains("again") && again["result"]["again"] == true);
    ok(&h, json!({ "action": "complete", "task": t, "by": h.ana, "day": "2026-12-29" }));
    let log = read(&h, "house_chores_history", json!({ "span": "week" }));
    assert_eq!((log["records"].as_array().unwrap().len(), &log["records"][0]["member_name"], &log["ranking"]["rows"][0]["points"]), (2, &json!("Bo"), &json!(1)));
    assert_eq!(read(&h, "house_chores_history", json!({ "from": TODAY }))["records"].as_array().unwrap().len(), 1);
}

#[test]
fn says_what_is_wrong_and_changes_nothing() {
    let h = home();
    let t = h.task("a", json!({}));
    let before = state(&h.app);
    for (args, word) in [
        (json!({ "action": "fly" }), "`action`"),
        (json!({ "action": "complete" }), "`task`"),
        (json!({ "action": "complete", "task": 99 }), "99"),
        (json!({ "action": "complete", "task": t, "by": 88 }), "88"),
        (json!({ "action": "add_tasks", "room": 77, "tasks": [] }), "77"),
        (json!({ "action": "set_points", "member": h.bo, "points": [1] }), "seven"),
        (json!({ "action": "set_alarm", "member": h.bo, "at": "7pm" }), "HH:MM"),
        (json!({ "action": "add_tasks", "room": h.room, "tasks": [{ "name": "x", "type": "repeat", "every": 1, "unit": "day", "days": ["today"] }] }), "days"),
        (json!({ "action": "add_tasks", "room": h.room, "tasks": [{ "name": "x", "type": "repeat" }] }), "Nothing was changed"),
        (json!({ "action": "assign", "row": h.row(TODAY, t)["id"], "member": h.bo, "day": "2027-02-01" }), "seven days"),
        (json!({ "action": "delete_task", "task": t }), "approval"),
        (json!({ "action": "set_points", "member": h.ana, "points": [1, 1, 1, 1, 1, 1, 1], "by": h.cy }), "Nothing was changed"),
    ] {
        let said = refused(&h, args.clone());
        assert!(said.contains(word), "{args}: {said}");
    }
    assert_eq!(state(&h.app), before);
    h.me(h.cy);
    assert!(tools::call(&h.app, "house_chores_schedule", &json!({ "all": true }), None, false).is_err());
}

#[test]
fn does_only_what_the_card_showed() {
    let h = home();
    let (a, b) = (h.task("설거지", json!({ "members": [h.ana] })), h.task("b", json!({ "members": [h.cy], "effort": 2 })));
    let args = json!({ "action": "delete_task", "task": a });
    let card = tools::card(&h.app, "house_chores_edit", &args, "ko").unwrap();
    let want = json!([{ "label": "할 일", "value": "설거지" }, { "label": "방", "value": "주방" }, { "label": "함께 빠지는 일정", "value": "7" }, { "label": "남는 것", "value": "한 일 기록과 점수" }]);
    assert_eq!((&card["title"], &card["rows"]), (&json!("할 일 지우기"), &want));
    h.call("task.update", json!({ "id": a, "room": h.room, "task": { "name": "큰 설거지", "every": 1, "unit": "day", "effort": 1 } }));
    let late = tools::call(&h.app, "house_chores_edit", &args, Some(&card["stamp"]), false).unwrap_err().1;
    assert!(late.contains("different now"));
    assert_eq!(h.get(a)["name"], "큰 설거지");
    approved(&h, args);
    assert_eq!(h.get(a), Value::Null);

    let record = ok(&h, json!({ "action": "complete", "task": b, "by": h.cy }))["record"].clone();
    assert_eq!(read(&h, "house_chores_history", json!({}))["waiting"][0]["record"], record);
    let args = json!({ "action": "review", "record": record, "ok": true });
    assert!(tools::card(&h.app, "house_chores_edit", &json!({ "action": "review", "record": record, "ok": true, "by": h.cy }), "ko").is_err());
    let (card, done) = approved(&h, args.clone());
    assert_eq!((&card["title"], &card["rows"][1]["value"], &done["points"]), (&json!("한 일 수락하기"), &json!("Cy"), &json!(2)));
    assert!(tools::card(&h.app, "house_chores_edit", &args, "ko").is_err());
    let (card, _) = approved(&h, json!({ "action": "delete_record", "record": record }));
    assert_eq!(card["rows"][2]["value"], TODAY);
    assert_eq!(h.get(b)["done_today"], false);

    approved(&h, json!({ "action": "replan" }));
    assert!(tools::card(&h.app, "house_chores_edit", &json!({ "action": "delete_member", "member": h.ana }), "ko").is_err());
    let (card, _) = approved(&h, json!({ "action": "delete_member", "member": h.cy }));
    assert_eq!(card["rows"][0]["value"], "Cy");
    let (card, _) = approved(&h, json!({ "action": "delete_room", "room": h.room }));
    assert_eq!(card["rows"][1], json!({ "label": "함께 지워지는 할 일", "value": "1" }));
    assert!(tools::card(&h.app, "house_chores_edit", &json!({ "action": "clear_sample" }), "ko").is_err());

    let app = App::test("ko");
    let h = Home { app, ana: 1, bo: 2, cy: 3, room: 1 };
    ok(&h, json!({ "action": "load_sample" }));
    let (card, _) = approved(&h, json!({ "action": "clear_sample" }));
    assert_eq!((&card["rows"][0]["value"], &card["rows"][1]["value"]), (&json!("4"), &json!("6")));
    assert_eq!(state(&h.app)["members"], json!([]));
}

#[test]
fn starts_the_way_the_app_calls_it() {
    let app = App::test("ko");
    let dir = std::env::temp_dir().join(format!("house_chores-activate-{}", std::process::id()));
    let host = json!({ "host": { "data_dir": dir, "db_path": dir.join("a.sqlite"), "lang": "ko", "config": { "sound": false }, "dir": env!("CARGO_MANIFEST_DIR") } });
    let got = app.handle("activate", &host).unwrap();
    assert_eq!((&got["tick"], got["methods"].as_array().unwrap().len(), got["tools"].as_array().unwrap().len()), (&json!(true), crate::app::METHODS.len(), 4));
    assert_eq!(state(&app)["sound"], false);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn notices_leave_the_plugin_name_to_the_app() {
    let texts = crate::text::Texts::load(Path::new(env!("CARGO_MANIFEST_DIR")));
    for lang in LANGS {
        for (key, var) in [("notice.daily", "{count"), ("notice.task", "{task}"), ("notice.tasks", "{count")] {
            let notice = texts.t(lang, key, &[]);
            assert!(notice.contains("{name}") && notice.contains(var) && !notice.contains(&texts.t(lang, "name", &[])), "{lang}: {notice}");
        }
    }
}

#[test]
fn reads_the_variables_of_either_app() {
    for prefix in ["TTING_TASK_MANAGER_", "TTING_OS_"] {
        let read = |key: &str| (key == format!("{prefix}PLUGIN_DB")).then(|| prefix.into());
        assert_eq!(find_app_env("PLUGIN_DB", read).as_deref(), Some(prefix));
    }
    assert_eq!(find_app_env("PLUGIN_DB", |_| None), None);
}
