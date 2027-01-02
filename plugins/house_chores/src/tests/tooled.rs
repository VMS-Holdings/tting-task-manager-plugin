use super::*;
use crate::app::METHODS;
use crate::mcp::Server;
use crate::rpc::Rpc;
use crate::{LANGS, find_app_env, tools};
use std::path::Path;

const TODAY: &str = "2026-12-30";

/// The kind of thing is written before the action: `task.update` is `update` of house_chores_edit_task.
fn asked(args: Value) -> (String, Value) {
    let (kind, action) = args["action"].as_str().unwrap().split_once('.').map(|(k, a)| (k.to_string(), a.to_string())).unwrap();
    let name = if ["settings", "sample"].contains(&kind.as_str()) { format!("house_chores_{kind}") } else { format!("house_chores_edit_{kind}") };
    let mut args = args;
    args["action"] = json!(action);
    (name, args)
}

fn edit(h: &Home, args: Value) -> Rpc {
    let (name, args) = asked(args);
    tools::call(&h.app, &name, &args, None, false)
}

fn card(h: &Home, args: Value) -> Rpc {
    let (name, args) = asked(args);
    tools::card(&h.app, &name, &args, "ko")
}

fn ok(h: &Home, args: Value) -> Value {
    edit(h, args.clone()).unwrap_or_else(|e| panic!("{args}: {e:?}"))["result"].clone()
}

fn refused(h: &Home, args: Value) -> String {
    edit(h, args).unwrap_err().1
}

fn read(h: &Home, tool: &str, args: Value) -> Value {
    tools::call(&h.app, &format!("house_chores_{tool}"), &args, None, false).unwrap_or_else(|e| panic!("{tool} {args}: {e:?}"))["result"].clone()
}

/// Shows the card and does what it says.
fn approved(h: &Home, args: Value) -> (Value, Value) {
    let shown = card(h, args.clone()).unwrap();
    let (name, args) = asked(args);
    let out = tools::call(&h.app, &name, &args, Some(&shown["stamp"]), false).unwrap();
    (shown, out["result"].clone())
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let inside = tools::list(false);
    let short = |t: &Value| t["name"].as_str().unwrap().trim_start_matches("house_chores_").to_string();
    let names: Vec<String> = inside.iter().map(short).collect();
    assert_eq!(names, ["home", "members", "rooms", "tasks", "schedule", "history", "edit_member", "edit_room", "edit_task", "edit_schedule", "edit_record", "settings", "sample"]);
    let asks: Vec<(String, Value)> = inside.iter().filter(|t| !t["ask"].is_null()).map(|t| (short(t), t["ask"].clone())).collect();
    let want = [("edit_member", json!(["delete"])), ("edit_room", json!(["delete"])), ("edit_task", json!(["delete"])), ("edit_schedule", json!(["replan"])), ("edit_record", json!(["review", "delete"])), ("sample", json!(["clear"]))];
    assert_eq!(asks, want.map(|(n, a)| (n.to_string(), a)));
    let outside = tools::list(true);
    assert!(outside.len() == inside.len() && outside.iter().all(|t| t["ask"].is_null() && t["covers"].is_null()));
    let actions = |name: &str| outside.iter().find(|t| short(t) == name).unwrap()["inputSchema"]["properties"].clone();
    assert_eq!((&actions("edit_record")["action"]["enum"], &actions("edit_record")["record"], &actions("sample")["action"]["enum"]), (&json!(["complete"]), &Value::Null, &json!(["load"])));
    assert!(inside.iter().map(Value::to_string).collect::<String>().is_ascii());

    let h = home();
    let t = h.task("a", json!({}));
    let server = Server(h.app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(server.call("house_chores_edit_task", &json!({ "action": "delete", "task": t }))["isError"], true);
    assert!(server.call("house_chores_edit_record", &json!({ "action": "complete", "task": t }))["isError"].is_null());
    assert!(server.call("house_chores_home", &Value::Null)["isError"].is_null());
    assert_eq!(server.call("house_chores_nothing", &json!({}))["isError"], true);
}

#[test]
fn every_part_of_the_screen_and_the_storage_is_declared() {
    let (told, list) = (tools::contract(), tools::list(false));
    let covered: Vec<&str> = list.iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    for m in METHODS {
        assert!(covered.contains(m) != told["left_out"][m].is_string(), "{m} is either covered or left out");
    }
    assert!(covered.iter().copied().chain(told["left_out"].as_object().unwrap().keys().map(String::as_str)).all(|m| METHODS.contains(&m)));
    assert_eq!(told["asks"], json!(["member.delete", "room.delete", "task.delete", "plan.replan", "review", "record.delete", "sample.clear"]));
    let app = App::test("ko");
    let sql = "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name";
    let tables = crate::db::all(&app.db().unwrap(), sql, [], |r| r.get::<_, String>(0)).unwrap();
    let mut named: Vec<&String> = told["data"].as_object().unwrap().keys().collect();
    named.sort();
    assert_eq!(named, tables.iter().collect::<Vec<_>>());
}

#[test]
fn builds_and_reads_a_house_by_id() {
    let app = App::test("ko");
    at(&app, "2026-12-30T11:00");
    let h = Home { app, ana: 1, bo: 2, cy: 3, room: 1 };
    assert_eq!(ok(&h, json!({ "action": "member.add", "name": "Ana" }))["id"], 1);
    ok(&h, json!({ "action": "member.add", "name": "Bo" }));
    ok(&h, json!({ "action": "member.add", "name": "Cy", "limited": true }));
    ok(&h, json!({ "action": "member.update", "member": h.cy, "hint": "여섯 살" }));
    ok(&h, json!({ "action": "member.set_points", "member": h.bo, "points": [1, 2, 3, 4, 5, 6, 7] }));
    ok(&h, json!({ "action": "member.set_alarm", "member": h.bo, "at": "19:00" }));
    let tasks = json!([
        { "name": "설거지", "type": "repeat", "every": 1, "unit": "day", "members": [1], "rotate": false },
        { "name": "분리수거", "type": "repeat", "every": 1, "unit": "day", "days": ["tue", "thu"], "must": true },
        { "name": "커튼 떼기", "type": "once", "due": "2027-01-01", "effort": 2 }
    ]);
    assert_eq!(ok(&h, json!({ "action": "room.add", "kind": "kitchen" }))["id"], 1);
    assert_eq!(ok(&h, json!({ "action": "task.add", "room": 1, "tasks": tasks }))["ids"], json!([1, 2, 3]));
    let (v, people) = (read(&h, "tasks", json!({})), read(&h, "members", json!({}))["members"].clone());
    assert_eq!(
        (&read(&h, "rooms", json!({}))["rooms"][0]["name"], &people[2]["role"], &people[2]["hint"], &people[1]["alarm"]),
        (&json!("주방"), &json!("limited"), &json!("여섯 살"), &json!("19:00"))
    );
    assert_eq!(people[1]["points"], json!([1, 2, 3, 4, 5, 6, 7]));
    assert_eq!((&v["tasks"][1]["days"], &v["tasks"][1]["due"], &v["tasks"][2]["due"]), (&json!(["tue", "thu"]), &json!("2026-12-31"), &json!("2027-01-01")));
    assert_eq!(read(&h, "tasks", json!({ "find": "설거" }))["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(read(&h, "tasks", json!({ "member": h.bo }))["tasks"].as_array().unwrap().len(), 2);

    ok(&h, json!({ "action": "task.update", "task": 1, "change": { "effort": 3, "members": [], "months": [1, 12] } }));
    let t = h.get(1);
    assert_eq!((&t["effort"], &t["follow"], &t["months"], &t["every"], &t["clean"]), (&json!(3), &json!(true), &json!([1, 12]), &json!(1), &json!(60)));
    ok(&h, json!({ "action": "task.update", "task": 2, "change": { "days": [], "name": "재활용" } }));
    assert_eq!((&h.get(2)["days"], &h.get(2)["must"], &h.get(2)["name"]), (&Value::Null, &json!(true), &json!("재활용")));
    ok(&h, json!({ "action": "room.copy", "room": 1, "name": "작은 주방" }));
    ok(&h, json!({ "action": "room.update", "room": 2, "members": [h.bo] }));
    let room = &state(&h.app)["rooms"][1];
    assert_eq!((&room["name"], &room["kind"], &room["members"], &room["count"]), (&json!("작은 주방"), &json!("kitchen"), &json!([h.bo]), &json!(3)));
    ok(&h, json!({ "action": "task.add", "room": 2, "tasks": [{ "name": "x", "type": "demand" }] }));
    ok(&h, json!({ "action": "settings.switch_member", "member": h.bo }));
    assert_eq!(state(&h.app)["me"], h.bo);
    assert!(refused(&h, json!({ "action": "sample.load" })).len() > 10);
}

#[test]
fn moves_the_plan_and_marks_done_for_someone() {
    let h = home();
    let t = h.task("설거지", json!({ "members": [h.ana] }));
    let day = read(&h, "schedule", json!({}));
    let line = &day["rows"][0];
    assert_eq!((&line["name"], &line["member_name"], &line["room"]), (&json!("설거지"), &json!("Ana"), &json!("주방")));
    assert!(day["text"].as_str().unwrap().contains("- 설거지"));
    let row = line["row"].clone();
    ok(&h, json!({ "action": "schedule.assign", "row": row, "member": h.bo, "day": "2027-01-01" }));
    assert_eq!((h.lines(TODAY), h.row("2027-01-01", t)["member"].clone()), (vec![], json!(h.bo)));
    assert!(refused(&h, json!({ "action": "schedule.assign", "row": row, "member": h.bo })).contains("No line"));
    ok(&h, json!({ "action": "schedule.assign", "task": t, "member": h.cy }));
    let row = h.row(TODAY, t)["id"].clone();
    ok(&h, json!({ "action": "schedule.remind", "row": row, "at": "20:00" }));
    assert_eq!(h.row(TODAY, t)["remind"], "20:00");
    ok(&h, json!({ "action": "schedule.remind", "row": row, "at": "" }));
    ok(&h, json!({ "action": "schedule.pin", "row": row, "pinned": false }));
    assert_eq!((&h.row(TODAY, t)["remind"], &h.row(TODAY, t)["pinned"]), (&Value::Null, &json!(false)));
    ok(&h, json!({ "action": "schedule.unassign", "row": row }));
    assert!(h.lines(TODAY).is_empty());

    assert_eq!(ok(&h, json!({ "action": "record.complete", "task": t, "by": h.bo }))["points"], 1);
    let again = edit(&h, json!({ "action": "record.complete", "task": t, "by": h.ana })).unwrap();
    assert!(again["summary"].as_str().unwrap().contains("again") && again["result"]["again"] == true);
    ok(&h, json!({ "action": "record.complete", "task": t, "by": h.ana, "day": "2026-12-29" }));
    let log = read(&h, "history", json!({ "span": "week" }));
    assert_eq!((log["records"].as_array().unwrap().len(), &log["records"][0]["member_name"], &log["ranking"]["rows"][0]["points"]), (2, &json!("Bo"), &json!(1)));
    assert_eq!(read(&h, "history", json!({ "from": TODAY }))["records"].as_array().unwrap().len(), 1);
}

#[test]
fn says_what_is_wrong_and_changes_nothing() {
    let h = home();
    let t = h.task("a", json!({}));
    let before = state(&h.app);
    for (args, word) in [
        (json!({ "action": "task.fly" }), "`action`"),
        (json!({ "action": "record.complete" }), "`task`"),
        (json!({ "action": "record.complete", "task": 99 }), "99"),
        (json!({ "action": "record.complete", "task": t, "by": 88 }), "88"),
        (json!({ "action": "task.add", "room": 77, "tasks": [{ "name": "x", "type": "demand" }] }), "77"),
        (json!({ "action": "member.set_points", "member": h.bo, "points": [1] }), "must hold 7"),
        (json!({ "action": "member.set_alarm", "member": h.bo, "at": "7pm" }), "HH:MM"),
        (json!({ "action": "task.add", "room": h.room, "tasks": [{ "name": "x", "type": "repeat", "every": 1, "unit": "day", "days": ["today"] }] }), "`tasks[0].days[0]` must be one of"),
        (json!({ "action": "task.add", "room": h.room, "tasks": [{ "name": "x", "type": "repeat" }] }), "Nothing was changed"),
        (json!({ "action": "schedule.assign", "row": h.row(TODAY, t)["id"], "member": h.bo, "day": "2027-02-01" }), "seven days"),
        (json!({ "action": "task.delete", "task": t }), "approval"),
        (json!({ "action": "task.delete", "task": t, "room": h.room }), "There is no `room`"),
        (json!({ "action": "task.delete", "task": t.to_string() }), "`task` must be a whole number"),
        (json!({ "action": "member.add", "name": "D", "limited": "false" }), "`limited` must be true or false"),
        (json!({ "action": "task.update", "task": t, "change": { "type": "once" } }), "There is no `change.type`"),
        (json!({ "action": "task.update", "task": t, "change": { "due": "2027-01-03" } }), "not for a task of type `repeat`"),
        (json!({ "action": "task.update", "task": t, "change": { "turn": h.bo } }), "with `rotate`"),
        (json!({ "action": "task.update", "task": t, "change": {} }), "empty"),
        (json!({ "action": "task.add", "room": h.room, "tasks": [{ "name": "x", "type": "demand", "colour": "red" }] }), "There is no `tasks[0].colour`"),
        (json!({ "action": "task.add", "room": h.room, "tasks": [{ "name": "x", "type": "demand" }, { "name": "y", "type": "demand", "every": 2 }] }), "`tasks[1].every`"),
        (json!({ "action": "room.update", "room": h.room }), "at least one of: kind, name, members"),
        (json!({ "action": "settings.set_view" }), "at least one of"),
        (json!({ "action": "member.set_points", "member": h.ana, "points": [1, 1, 1, 1, 1, 1, 1], "by": h.cy }), "Nothing was changed"),
    ] {
        let said = refused(&h, args.clone());
        assert!(said.contains(word), "{args}: {said}");
    }
    assert_eq!(state(&h.app), before);
    for (tool, args, word) in [("tasks", json!({ "room": "1" }), "whole number"), ("history", json!({ "who": 1 }), "There is no `who`"), ("schedule", json!({ "day": "today" }), "YYYY-MM-DD")] {
        assert!(tools::call(&h.app, &format!("house_chores_{tool}"), &args, None, false).unwrap_err().1.contains(word), "{tool}");
    }
    h.me(h.cy);
    assert!(tools::call(&h.app, "house_chores_schedule", &json!({ "all": true }), None, false).is_err());
}

#[test]
fn does_only_what_the_card_showed() {
    let h = home();
    let (a, b) = (h.task("설거지", json!({ "members": [h.ana] })), h.task("b", json!({ "members": [h.cy], "effort": 2 })));
    let args = json!({ "action": "task.delete", "task": a });
    let shown = card(&h, args.clone()).unwrap();
    let want = json!([{ "label": "할 일", "value": "설거지" }, { "label": "방", "value": "주방" }, { "label": "함께 빠지는 일정", "value": "7" }, { "label": "남는 것", "value": "한 일 기록과 점수" }]);
    assert_eq!((&shown["title"], &shown["rows"]), (&json!("할 일 지우기"), &want));
    h.call("task.update", json!({ "id": a, "room": h.room, "task": { "name": "큰 설거지", "every": 1, "unit": "day", "effort": 1 } }));
    let (name, bare) = asked(args.clone());
    let late = tools::call(&h.app, &name, &bare, Some(&shown["stamp"]), false).unwrap_err().1;
    assert!(late.contains("different now"));
    assert_eq!(h.get(a)["name"], "큰 설거지");
    approved(&h, args);
    assert_eq!(h.get(a), Value::Null);

    let record = ok(&h, json!({ "action": "record.complete", "task": b, "by": h.cy }))["record"].clone();
    assert_eq!(read(&h, "history", json!({}))["waiting"][0]["record"], record);
    let args = json!({ "action": "record.review", "record": record, "ok": true });
    assert!(card(&h, json!({ "action": "record.review", "record": record, "ok": true, "by": h.cy })).is_err());
    let (shown, done) = approved(&h, args.clone());
    assert_eq!((&shown["title"], &shown["rows"][1]["value"], &done["points"]), (&json!("한 일 수락하기"), &json!("Cy"), &json!(2)));
    assert!(card(&h, args.clone()).is_err());
    let (shown, _) = approved(&h, json!({ "action": "record.delete", "record": record }));
    assert_eq!(shown["rows"][2]["value"], TODAY);
    assert_eq!(h.get(b)["done_today"], false);

    approved(&h, json!({ "action": "schedule.replan" }));
    assert!(card(&h, json!({ "action": "member.delete", "member": h.ana })).is_err());
    let (shown, _) = approved(&h, json!({ "action": "member.delete", "member": h.cy }));
    assert_eq!(shown["rows"][0]["value"], "Cy");
    let (shown, _) = approved(&h, json!({ "action": "room.delete", "room": h.room }));
    assert_eq!(shown["rows"][1], json!({ "label": "함께 지워지는 할 일", "value": "1\nb" }));
    assert!(card(&h, json!({ "action": "sample.clear" })).is_err());

    let app = App::test("ko");
    let h = Home { app, ana: 1, bo: 2, cy: 3, room: 1 };
    ok(&h, json!({ "action": "sample.load" }));
    let (shown, _) = approved(&h, json!({ "action": "sample.clear" }));
    assert_eq!((&shown["rows"][0]["value"], &shown["rows"][1]["value"]), (&json!("4"), &json!("6")));
    assert_eq!(state(&h.app)["members"], json!([]));
}

#[test]
fn answers_with_what_was_there_before() {
    let h = home();
    let t = h.task("설거지", json!({ "members": [h.ana], "days": [2, 3], "memo": "m" }));
    let before = |args: Value| ok(&h, args)["before"].clone();
    assert_eq!(before(json!({ "action": "task.update", "task": t, "change": { "name": "큰 설거지", "days": [], "members": [], "must": true, "due": null } })), json!({ "name": "설거지", "days": ["wed", "thu"], "members": [h.ana], "must": false, "due": TODAY }));
    assert_eq!(before(json!({ "action": "task.update", "task": t, "change": { "members": [h.bo], "days": ["wed"] } })), json!({ "members": [], "days": [] }));
    assert_eq!(before(json!({ "action": "member.update", "member": h.cy, "limited": false })), json!({ "limited": true }));
    assert_eq!(before(json!({ "action": "member.set_alarm", "member": h.bo, "at": "19:00" })), json!({ "at": null }));
    assert_eq!(before(json!({ "action": "member.set_points", "member": h.bo, "points": [9, 9, 9, 9, 9, 9, 9] })), json!({ "points": [5, 5, 5, 5, 5, 5, 5] }));
    assert_eq!(before(json!({ "action": "room.update", "room": h.room, "name": "부엌" })), json!({ "name": "주방" }));
    let row = h.row(TODAY, t)["id"].clone();
    let line = json!({ "task": t, "member": h.bo, "day": TODAY, "pinned": false, "remind": null });
    assert_eq!(ok(&h, json!({ "action": "schedule.assign", "row": row, "member": h.cy })), json!({ "before": line }));
    let was = before(json!({ "action": "schedule.unassign", "row": h.row(TODAY, t)["id"] }));
    assert_eq!((&was["member"], &was["pinned"]), (&json!(h.cy), &json!(true)));
    assert_eq!(read(&h, "schedule", json!({ "all": true }))["taken_off"], json!([{ "task": t, "name": "큰 설거지" }]));
    ok(&h, json!({ "action": "schedule.assign", "task": t, "member": was["member"], "day": was["day"] }));
    assert_eq!((h.lines(TODAY), read(&h, "schedule", json!({}))["taken_off"].clone()), (vec![(t, h.cy)], json!([])));
}

#[test]
fn the_screen_is_set_as_a_person_sets_it() {
    let h = home();
    let old = json!({ "only_mine": false, "everyone": false, "dirty_rooms_first": false, "task_order": "added" });
    assert_eq!(read(&h, "home", json!({}))["view"], old);
    assert_eq!(ok(&h, json!({ "action": "settings.set_view", "everyone": true, "task_order": "hard" }))["before"], json!({ "everyone": false, "task_order": "added" }));
    assert_eq!(state(&h.app)["view"], json!({ "room_sort": false, "task_sort": "hard", "mine": false, "all": true }));
    ok(&h, json!({ "action": "settings.set_view", "task_order": "added" }));
    assert_eq!(state(&h.app)["view"]["task_sort"], Value::Null);
    assert_eq!(ok(&h, json!({ "action": "settings.switch_member", "member": h.bo }))["before"], json!({ "member": h.ana }));
    let v = read(&h, "home", json!({}));
    assert_eq!((&v["using_now"], &v["members"][2], &v["rooms"][0]["name"], &v["waiting"], &v["sample"]), (&json!(h.bo), &json!({ "id": h.cy, "name": "Cy", "role": "limited" }), &json!("주방"), &json!(0), &json!(false)));
}

#[test]
fn a_long_list_comes_in_parts_and_old_checks_are_not_forgotten() {
    let h = home();
    let tasks: Vec<Value> = (0..250).map(|n| json!({ "name": format!("T{n}"), "type": "demand" })).collect();
    h.call("task.add", json!({ "room": h.room, "tasks": tasks }));
    let (first, rest) = (read(&h, "tasks", json!({})), read(&h, "tasks", json!({ "skip": 200 })));
    assert_eq!((first["tasks"].as_array().unwrap().len(), &first["more"], rest["tasks"].as_array().unwrap().len(), &rest["more"], &rest["tasks"][0]["name"]), (200, &json!(50), 50, &json!(0), &json!("T200")));
    for n in 0..205 {
        h.call("done", json!({ "task": first["tasks"][n % 200]["id"], "again": true }));
    }
    let log = read(&h, "history", json!({}));
    assert_eq!((log["records"].as_array().unwrap().len(), &log["more"], read(&h, "history", json!({ "skip": 200 }))["records"].as_array().unwrap().len()), (200, &json!(5), 5));
    let record = ok(&h, json!({ "action": "record.complete", "task": rest["tasks"][0]["id"], "by": h.cy, "day": "2026-06-01" }))["record"].clone();
    let log = read(&h, "history", json!({}));
    assert_eq!((&log["waiting"][0]["record"], &log["waiting"][0]["day"], &log["records"][0]["waiting"]), (&record, &json!("2026-06-01"), &Value::Null));
}

#[test]
fn starts_the_way_the_app_calls_it() {
    let app = App::test("ko");
    let dir = std::env::temp_dir().join(format!("house_chores-activate-{}", std::process::id()));
    let host = json!({ "host": { "data_dir": dir, "db_path": dir.join("a.sqlite"), "lang": "ko", "config": { "sound": false }, "dir": env!("CARGO_MANIFEST_DIR") } });
    let got = app.handle("activate", &host).unwrap();
    assert_eq!((&got["tick"], got["methods"].as_array().unwrap().len(), got["tools"].as_array().unwrap().len()), (&json!(true), METHODS.len(), 13));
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
