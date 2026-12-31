use super::*;
use crate::app::METHODS;
use crate::tools::{EDIT, EDIT_LIST, SAMPLE, SETTINGS};

fn refused(app: &App, name: &str, args: Value) -> String {
    tools::call(app, name, &args, None, false).unwrap_err().1
}

fn name_of(args: &Value) -> &'static str {
    if args["list"].is_null() { EDIT } else { EDIT_LIST }
}

#[test]
fn offers_every_action_but_cards_outside_the_app() {
    let app = App::test("ko");
    let all = tools::list(false);
    assert_eq!(strings(&json!(all), "name"), ["calendar_view", "calendar_events", "calendar_lists", EDIT, EDIT_LIST, SETTINGS, SAMPLE]);
    let server = Server(app.clone());
    let outside = tools::list(true);
    assert!(outside.iter().all(|t| t["ask"].is_null() && t["covers"].is_null()));
    let actions = |name: &str| outside.iter().find(|t| t["name"] == name).unwrap()["inputSchema"]["properties"]["action"]["enum"].clone();
    assert_eq!((actions(EDIT), actions(EDIT_LIST), actions(SAMPLE)), (json!(["add", "update"]), json!(["add", "update"]), json!(["load"])));
    call(&app, "sample.load", json!({}));
    let seen = server.call("calendar_view", &json!({ "to": "2027-01-10" }));
    let body: Value = serde_json::from_str(seen["content"][1]["text"].as_str().unwrap()).unwrap();
    assert!(body["note"].as_str().unwrap().contains("only inside the app"));
    assert!(body["items"].as_array().unwrap().iter().all(|i| i["from"] == "mine") && body["other_places"] == json!([]));
    for (name, args) in [(SAMPLE, json!({ "action": "clear" })), (EDIT, json!({ "action": "delete", "ids": [1] })), (EDIT_LIST, json!({ "action": "delete", "list": 1, "to": 2 })), ("calendar_nothing", json!({}))] {
        assert_eq!(server.call(name, &args)["isError"], true, "{name}");
    }
    assert_eq!(call(&app, "state", json!({}))["own"], 10);
}

#[test]
fn every_part_of_the_screen_and_the_storage_is_declared() {
    let (told, list) = (tools::contract(), tools::list(false));
    let covered: Vec<&str> = list.iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    for m in METHODS {
        assert!(covered.contains(&m) != told["left_out"][m].is_string(), "{m} is either covered or left out");
    }
    assert!(covered.iter().copied().chain(told["left_out"].as_object().unwrap().keys().map(String::as_str)).all(|m| METHODS.contains(&m)));
    assert_eq!(told["asks"], json!(["event.delete", "list.delete", "sample.clear"]));
    let app = App::test("ko");
    let tables = db::all(&app.db().unwrap(), "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name", [], |r| r.get::<_, String>(0)).unwrap();
    let mut named: Vec<&String> = told["data"].as_object().unwrap().keys().collect();
    named.sort();
    assert_eq!(named, tables.iter().collect::<Vec<_>>());
}

#[test]
fn finds_events_with_everything_written_in_them() {
    let app = App::test("ko");
    let weekly = add(&app, "회화", "2026-12-29", json!({ "start_time": "19:00", "end_time": "20:00", "note": "교재 3과", "place": "강남", "repeat": { "every": 1, "unit": "week", "until": "2027-03-01" } }));
    let far = add(&app, "콘서트", "2028-05-01", json!({ "list": 2 }));
    let old = add(&app, "지난 여행", "2020-01-30", json!({ "end": "2020-02-02" }));
    call(&app, "event.delete", json!({ "id": weekly, "only": "2027-01-05" }));
    call(&app, "show", json!({ "id": 2, "on": false }));
    let ids = |args: Value| tool(&app, "calendar_events", args)["events"].as_array().unwrap().iter().map(|e| e["id"].as_i64().unwrap()).collect::<Vec<_>>();
    assert_eq!(ids(json!({})), [old, weekly, far]);
    assert_eq!((ids(json!({ "q": "교재" })), ids(json!({ "list": 2 })), ids(json!({ "ids": [far, 99] })), ids(json!({ "skip": 2 }))), (vec![weekly], vec![far], vec![far], vec![far]));
    assert_eq!((ids(json!({ "from": "2020-02-01", "to": "2020-02-01" })), ids(json!({ "to": "2020-12-31" })), ids(json!({ "from": "2027-01-01" }))), (vec![old], vec![old], vec![weekly, far]));
    assert_eq!(ids(json!({ "from": "2027-01-05", "to": "2027-01-05" })), [0i64; 0], "the day that was taken out");
    let e = tool(&app, "calendar_events", json!({ "ids": [weekly] }))["events"][0].clone();
    assert_eq!(e, json!({ "id": weekly, "title": "회화", "calendar": 1, "start": "2026-12-29", "end": "2026-12-29", "start_time": "19:00", "end_time": "20:00", "place": "강남", "note": "교재 3과",
        "repeat": { "every": 1, "unit": "week", "days": [2], "until": "2027-03-01" }, "taken_out": ["2027-01-05"] }));
    for n in 0..100 {
        add(&app, &format!("일 {n}"), "2027-02-01", json!({}));
    }
    let all = tool(&app, "calendar_events", json!({}));
    assert_eq!((all["events"].as_array().unwrap().len(), &all["more"]), (100, &json!(3)));
    assert!(refused(&app, "calendar_events", json!({ "from": "2027-01-02", "to": "2027-01-01" })).contains("or later"));
}

#[test]
fn drops_nothing_it_was_given_without_a_word() {
    let app = App::test("ko");
    let id = add(&app, "가", "2026-12-30", json!({ "place": "강남" }));
    let new = |more: Value| json!({ "action": "add", "events": [event("나", "2026-12-30", more)] });
    for (tool, args, says) in [
        ("calendar_view", json!({ "q": 5 }), "`q` must be text"),
        ("calendar_view", json!({ "form": "2026-12-30" }), "`calendar_view` does not take `form`. It takes: `from`, `q`, `to`"),
        ("calendar_events", json!({ "ids": ["1"] }), "`ids[0]` must be a whole number"),
        ("calendar_events", json!({ "skip": -1 }), "`skip` must be 0 or more"),
        ("calendar_lists", json!({ "all": true }), "takes nothing, not `all`"),
        (EDIT, json!({ "action": "update", "id": id.to_string(), "set": { "title": "다" } }), "`id` must be a whole number"),
        (EDIT, json!({ "action": "update", "id": id, "set": {} }), "must hold the fields"),
        (EDIT, json!({ "action": "update", "id": id, "set": { "prepares": "tasks|1" } }), "does not take `prepares`"),
        (EDIT, json!({ "action": "update", "id": id, "set": { "place": 7 } }), "`set.place` must be text"),
        (EDIT, json!({ "action": "update", "id": id, "set": { "repeat": { "every": 1, "unit": "month", "days": [2] } } }), "only with the unit `week`"),
        (EDIT, json!({ "action": "delete", "ids": [] }), "`ids` must hold 1 to 50"),
        (EDIT, new(json!({ "list": "1" })), "`events[0].list` must be a whole number"),
        (EDIT, new(json!({ "note": 5 })), "`events[0].note` must be text"),
        (EDIT, new(json!({ "colour": "red" })), "`events[0]` does not take `colour`"),
        (EDIT, new(json!({ "repeat": "weekly" })), "`events[0].repeat` must be an object or null"),
        (EDIT, new(json!({ "repeat": { "every": "2", "unit": "week" } })), "`events[0].repeat.every` must be a whole number"),
        (EDIT, new(json!({ "repeat": { "every": 0, "unit": "week" } })), "must be from 1 to 99"),
        (EDIT, new(json!({ "repeat": { "every": 1, "unit": "week", "days": [1, 9] } })), "`events[0].repeat.days[1]` must be from 1 to 7"),
        (EDIT, new(json!({ "repeat": { "every": 1, "unit": "week", "on": [1] } })), "`events[0].repeat` does not take `on`"),
        (EDIT, new(json!({ "repeat": { "every": 1, "unit": "day", "days": [1] } })), "only with the unit `week`"),
        (EDIT, json!({ "action": "add", "events": [event("나", "2026-12-30", json!({}))], "allow_duplicate": "yes" }), "`allow_duplicate` must be true or false"),
        (EDIT, json!({ "action": "add", "events": "나" }), "`events` must be a list"),
        (EDIT_LIST, json!({ "action": "update", "list": 1, "on": "false" }), "`on` must be true or false"),
        (EDIT_LIST, json!({ "action": "delete", "list": "1", "to": 2 }), "`list` must be a whole number"),
        (SETTINGS, json!({ "action": "show_places", "places": "tasks", "on": true }), "`places` must be a list"),
        (SETTINGS, json!({ "action": "show_places", "places": ["tasks"] }), "needs `on`"),
        (SAMPLE, json!({ "action": "load", "lang": "ko" }), "takes nothing, not `lang`"),
    ] {
        let said = refused(&app, tool, args.clone());
        assert!(said.contains(says), "{tool} {args}: {said}");
    }
    assert_eq!(call(&app, "state", json!({}))["own"], 1);
    let cleared = tool(&app, EDIT, json!({ "action": "update", "id": id, "set": { "place": null } }))["event"].clone();
    assert_eq!(cleared["place"], Value::Null, "null empties what may be empty");
}

#[test]
fn shows_a_period_to_the_assistant() {
    let app = App::test("ko");
    stand_in(&app, places);
    call(&app, "sample.load", json!({}));
    let v = view(&app, json!({ "from": "2026-12-30", "to": "2026-12-31" }));
    let at = |t: &str| v["items"].as_array().unwrap().iter().find(|i| i["title"] == t).unwrap().clone();
    assert_eq!((&at("계획 쓰기")["key"], &at("팀 주간회의")["repeats"], &at("보고서")["by"]), (&json!("tasks|task:T-3"), &json!(true), &json!("23:59")));
    assert_eq!((&v["other_places"][2], &v["sample"]), (&json!({ "id": "work_notes", "state": "ok", "only_some": false }), &json!(true)));
    assert!(!v.to_string().contains("17000"));
    let q = view(&app, json!({ "from": "2026-12-30", "to": "2026-12-31", "q": "회의" }));
    assert_eq!((strings(&q["items"], "title"), q["overlaps"].as_array().unwrap().len()), (vec!["팀 주간회의".to_string()], 1));
    let wrong = |args: Value| tools::call(&app, "calendar_view", &args, None, false).unwrap_err().1;
    assert!(wrong(json!({ "from": "2026-12-01", "to": "2027-02-01" })).contains("62 days"));
    assert!(wrong(json!({ "from": "어제" })).contains("YYYY-MM-DD") && wrong(json!({ "when": 1 })).contains("`from`, `q`, `to`"));
    view(&app, json!({ "from": "2026-12-01", "to": "2027-01-31" }));
    for n in 0..5 {
        add(&app, &format!("매일 {n}"), "2026-12-01", json!({ "repeat": { "every": 1, "unit": "day" } }));
    }
    let v = view(&app, json!({ "from": "2026-12-01", "to": "2027-01-31", "q": "매일" }));
    assert_eq!((v["items"].as_array().unwrap().len(), &v["more"]), (300, &json!(10)));
}


#[test]
fn adds_and_changes_for_the_assistant() {
    let app = App::test("ko");
    let added = tool(&app, EDIT, json!({ "action": "add", "events": [{ "title": "미용실", "start": "2027-01-08", "start_time": "23:30" }, { "title": "미용 실", "start": "2027-01-08", "start_time": "23:30" }, { "title": "여행", "start": "2027-01-10", "end": "2027-01-12" }] }));
    let first = &added["added"][0];
    assert_eq!((&first["weekday"], &first["end"], &first["end_time"], &first["calendar"]), (&json!("Friday"), &json!("2027-01-09"), &json!("00:30"), &json!(1)));
    assert_eq!((added["added"].as_array().unwrap().len(), added["already_there"].as_array().unwrap().len()), (2, 1));
    let same = json!({ "title": "여행", "start": "2027-01-10" });
    assert_eq!(tool(&app, EDIT, json!({ "action": "add", "events": [same] }))["added"], json!([]));
    assert_eq!(tool(&app, EDIT, json!({ "action": "add", "events": [same], "allow_duplicate": true }))["added"].as_array().unwrap().len(), 1);

    let why = refused(&app, EDIT, json!({ "action": "add", "events": [{ "title": "가", "start": "2027-01-08" }, { "title": "나", "start": "2027-02-30", "list": 9 }] }));
    assert!(why.contains("events[1]") && why.contains("YYYY-MM-DD") && why.contains("1 (개인), 2 (일), 3 (휴가)"), "{why}");
    assert_eq!(call(&app, "state", json!({}))["own"], 3);
    assert!(refused(&app, EDIT, json!({ "action": "add", "events": [{ "title": "가", "date": "2027-01-08" }] })).contains("`date`"));
    assert!(refused(&app, EDIT, json!({ "action": "add", "events": [{ "title": "가", "start": "2027-01-08", "prepares": "subscriptions|1" }] })).contains("tasks, work_notes, class_timetable, job_applications"));
    let ready = tool(&app, EDIT, json!({ "action": "add", "events": [{ "title": "준비", "start": "2026-12-30", "prepares": "tasks|task:T-3" }] }));
    assert_eq!(ready["added"][0]["prepares"], "tasks|task:T-3");

    let id = first["id"].clone();
    let moved = tool(&app, EDIT, json!({ "action": "update", "id": id, "set": { "start": "2027-01-09", "start_time": "10:00" } }))["event"].clone();
    assert_eq!((&moved["start"], &moved["end"], &moved["end_time"]), (&json!("2027-01-09"), &json!("2027-01-09"), &json!("11:00")));
    let day = tool(&app, EDIT, json!({ "action": "update", "id": id, "set": { "start_time": null } }))["event"].clone();
    assert_eq!((&day["start_time"], &day["end_time"]), (&Value::Null, &Value::Null));
    assert!(refused(&app, EDIT, json!({ "action": "update", "id": "tasks|task:T-3", "set": { "start": "2027-01-09" } })).contains("task list"));
    assert!(refused(&app, EDIT, json!({ "action": "update", "id": 99, "set": { "title": "가" } })).contains("no event 99"));
    assert!(refused(&app, EDIT, json!({ "action": "update", "id": id })).contains("needs `set`"));
    assert!(refused(&app, EDIT, json!({ "action": "fly" })).contains("add, update, delete"));

    let weekly = tool(&app, EDIT, json!({ "action": "add", "events": [{ "title": "회화", "start": "2026-12-29", "start_time": "19:00", "repeat": { "every": 1, "unit": "week" } }] }))["added"][0]["id"].clone();
    let one = tool(&app, EDIT, json!({ "action": "update", "id": weekly, "only": "2027-01-05", "set": { "start_time": "20:00" } }))["event"].clone();
    assert_eq!((&one["start"], &one["end_time"], &one["repeats"]), (&json!("2027-01-05"), &json!("21:00"), &Value::Null));
    assert!(refused(&app, EDIT, json!({ "action": "update", "id": weekly, "only": "2027-01-06", "set": { "title": "가" } })).contains("does not start on"));
    let shifted = tool(&app, EDIT, json!({ "action": "update", "id": weekly, "set": { "start": "2026-12-30" } }))["event"].clone();
    assert_eq!(shifted["start"], "2026-12-30");
}


#[test]
fn manages_calendars_for_the_assistant() {
    let app = App::test("ko");
    let list = |args: Value| tool(&app, EDIT_LIST, args);
    let wrong = |args: Value| refused(&app, EDIT_LIST, args);
    assert_eq!(list(json!({ "action": "add", "name": "모임" })), json!({ "id": 4, "name": "모임", "color": "coral", "on": true }));
    assert_eq!(list(json!({ "action": "update", "list": 4, "color": "teal", "on": false })), json!({ "id": 4, "name": "모임", "color": "teal", "on": false }));
    assert_eq!(list(json!({ "action": "update", "list": 4, "name": "동호회" }))["on"], false);
    assert!(wrong(json!({ "action": "add", "name": "일" })).contains("another calendar"));
    assert!(wrong(json!({ "action": "add", "name": "하나", "color": "pink" })).contains("blue, green"));
    assert!(wrong(json!({ "action": "update", "list": 4 })).contains("needs `name`, `color` or `on`"));
    assert!(wrong(json!({ "action": "update", "list": 9, "on": true })).contains("4 (동호회)"));

    let places = tool(&app, SETTINGS, json!({ "action": "show_places", "places": ["tasks", "work_notes"], "on": false }))["other_places"].clone();
    assert_eq!((&places[0]["on"], &places[1]["on"], &places[2]["on"]), (&json!(false), &json!(true), &json!(false)));
    tool(&app, SETTINGS, json!({ "action": "show_places", "places": ["work_notes"], "on": true }));
    assert!(refused(&app, SETTINGS, json!({ "action": "show_places", "places": ["mail"], "on": true })).contains("work_notes"));
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["others"][0]["shown"], &state["others"][2]["shown"], &state["lists"][3]["shown"]), (&json!(false), &json!(true), &json!(false)));

    let told = tool(&app, "calendar_lists", json!({}));
    assert_eq!(told["calendars"][3], json!({ "id": 4, "name": "동호회", "color": "teal", "on": false, "events": 0 }));
    assert_eq!((&told["other_places"][0]["id"], &told["other_places"][0]["on"], &told["used_last"], &told["screen"]), (&json!("tasks"), &json!(false), &json!(1), &json!("month")));
    tool(&app, SAMPLE, json!({ "action": "load" }));
    assert!(refused(&app, SAMPLE, json!({ "action": "load" })).contains("already has events"));
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = App::test("ko");
    let ask = |args: &Value| tools::card(&app, name_of(args), args, "ko").unwrap();
    let run = |args: &Value, stamp: &Value| tools::call(&app, name_of(args), args, Some(stamp), false);
    let weekly = add(&app, "회화", "2026-12-29", json!({ "repeat": { "every": 1, "unit": "week" } }));
    let mut ids = vec![weekly, add(&app, "여행", "2027-01-10", json!({ "end": "2027-01-12" }))];
    let args = json!({ "action": "delete", "ids": ids });
    assert!(refused(&app, EDIT, args.clone()).contains("approval"));
    let card = ask(&args);
    assert_eq!(card["title"], "일정 지우기");
    assert_eq!(card["rows"], json!([{ "label": "개수", "value": "2" }, { "label": "지울 일정", "value": "회화 · 2026년 12월 29일 · 되풀이 전체\n여행 · 2027년 1월 10일 ~ 2027년 1월 12일" }]));
    let mut e = call(&app, "event.get", json!({ "id": ids[1] }))["event"].clone();
    e["title"] = json!("제주 여행");
    call(&app, "event.save", json!({ "id": ids[1], "event": e }));
    assert!(run(&args, &card["stamp"]).unwrap_err().1.contains("changed after the user approved"));
    assert_eq!(call(&app, "state", json!({}))["own"], 2);

    let one = json!({ "action": "delete", "ids": [weekly], "only": "2027-01-05" });
    let card = ask(&one);
    assert_eq!(card["rows"][1]["value"], "회화 · 2027년 1월 5일 하루만");
    run(&one, &card["stamp"]).unwrap();
    assert!(titles(&call(&app, "state", json!({ "date": "2027-01-05" })), "2027-01-05").is_empty());
    assert!(refused(&app, EDIT, json!({ "action": "delete", "ids": ids, "only": "2027-01-12" })).contains("one id"));
    ids.extend((0..5).map(|n| add(&app, &format!("일 {n}"), "2027-02-01", json!({}))));
    let many = json!({ "action": "delete", "ids": ids });
    let card = ask(&many);
    assert!(card["rows"][1]["value"].as_str().unwrap().ends_with("2개 더"));
    run(&many, &card["stamp"]).unwrap();
    assert_eq!(call(&app, "state", json!({}))["own"], 0);

    add(&app, "출장", "2027-01-10", json!({ "list": 2 }));
    let list = json!({ "action": "delete", "list": 2, "to": 1 });
    let card = ask(&list);
    assert_eq!(strings(&card["rows"], "value"), ["일", "1", "개인"]);
    add(&app, "출장 2", "2027-01-11", json!({ "list": 2 }));
    assert!(run(&list, &card["stamp"]).is_err());
    assert_eq!(run(&list, &ask(&list)["stamp"]).unwrap()["result"]["moved"], 2);

    let app = sampled();
    let args = json!({ "action": "clear" });
    let card = tools::card(&app, SAMPLE, &args, "ko").unwrap();
    assert_eq!(strings(&card["rows"], "value"), ["10", "8"]);
    tools::call(&app, SAMPLE, &args, Some(&card["stamp"]), false).unwrap();
    assert!(tools::card(&app, SAMPLE, &args, "ko").is_err());
}
