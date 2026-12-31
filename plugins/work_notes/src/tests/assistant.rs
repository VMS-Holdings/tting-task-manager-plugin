use super::*;
use crate::app::METHODS;
use crate::db;
use crate::mcp::Server;
use crate::tools::{self, EDIT, EDIT_TASK, SAMPLE};

fn change(app: &App, name: &str, args: Value) -> Result<Value, String> {
    tools::call(app, name, &args, None, false).map(|v| v["result"].clone()).map_err(|e| e.1)
}

fn edit(app: &App, args: Value) -> Result<Value, String> {
    change(app, EDIT, args)
}

pub fn tool(app: &App, name: &str, args: Value) -> Value {
    tools::call(app, name, &args, None, false).unwrap_or_else(|e| panic!("{name}: {e:?}"))["result"].clone()
}

#[test]
fn adds_and_changes_for_an_assistant() {
    let app = App::test("ko", TODAY);
    let add = json!({ "action": "add", "source": "회의 가격 결정", "notes": [{ "title": "회의", "kind": "meeting", "body": "- 가격 결정", "tasks": [{ "text": "견적 받기", "owner": "준호", "due": "2026-12-20" }] }] });
    let r = edit(&app, add.clone()).unwrap();
    let (id, task) = (r["ids"][0].clone(), r["task_ids"][0].clone());
    let again = edit(&app, add.clone()).unwrap();
    assert_eq!((&again["ids"], &again["already_there"]["id"]), (&json!([]), &id));
    let mut more = add;
    more["allow_duplicate"] = json!(true);
    assert_eq!(edit(&app, more).unwrap()["ids"].as_array().unwrap().len(), 1);
    let r = edit(&app, json!({ "action": "update", "id": id, "set": { "title": "가격 회의" }, "append": "끝 문단\n- [ ] 사진 찍기" })).unwrap();
    assert_eq!((&r["note"]["title"], &r["note"]["body"], &r["before"]["body"]), (&json!("가격 회의"), &json!("- 가격 결정\n끝 문단"), &json!("- 가격 결정")));
    let r = change(&app, EDIT_TASK, json!({ "action": "update", "updates": [{ "id": task, "set": { "status": "done", "due": null } }] })).unwrap();
    assert_eq!(r["before"][0]["due"], "2026-12-20");
    let read = tool(&app, "work_notes_read", json!({ "ids": [id, 99], "source": true }));
    assert_eq!((&read["notes"][0]["source"], read["notes"][0]["tasks"].as_array().unwrap().len(), &read["missing"]), (&json!("회의 가격 결정"), 2, &json!([99])));
    let open = tool(&app, "work_notes_tasks", json!({ "due": "late", "owner": "준호" }));
    assert_eq!((&open["count"], &open["late"]), (&json!(1), &json!(1)));
    let found = tool(&app, "work_notes_find", json!({ "text": "견적", "kind": "meeting" }));
    assert_eq!((found["notes"].as_array().unwrap().len(), &found["notes"][0]["line"], &found["sample"]), (2, &json!("견적 받기 (준호)"), &json!(false)));
    for (name, args, says) in [
        (EDIT, json!({ "action": "add", "notes": [{ "title": "x", "kind": "plan", "body": "" }] }), "`notes[0].kind` must be one of: meeting, log"),
        (EDIT, json!({ "action": "add", "notes": [{ "title": "x", "kind": "memo", "body": "", "owner": "a" }] }), "does not take `owner`"),
        (EDIT, json!({ "action": "add", "notes": [{ "title": "x", "kind": "memo", "body": "", "tasks": [{ "text": "a", "done": true }] }] }), "`notes[0].tasks[0]` does not take `done`"),
        (EDIT, json!({ "action": "add", "notes": [{ "title": "x", "kind": "memo", "body": "" }], "allow_duplicate": "false" }), "`allow_duplicate` must be true or false"),
        (EDIT, json!({ "action": "update", "id": "1", "set": { "title": "x" } }), "`id` must be a whole number"),
        (EDIT, json!({ "action": "update", "id": id, "set": { "body": "x" } }), "does not take `body`"),
        (EDIT, json!({ "action": "update", "id": id, "set": { "title": null } }), "`set.title` must be text"),
        (EDIT, json!({ "action": "update", "id": id, "set": { "tags": "a" } }), "`set.tags` must be a list"),
        (EDIT, json!({ "action": "update", "id": id }), "needs `set`, `append` or both"),
        (EDIT, json!({ "action": "trash", "ids": (0..21).collect::<Vec<_>>() }), "1 to 20"),
        (EDIT, json!({ "action": "add_tasks", "tasks": [{ "text": "a" }] }), "`action` must be one of: add, update, replace_body"),
        (EDIT_TASK, json!({ "action": "add", "tasks": [{ "text": "a" }, { "text": "b", "due": "내일" }] }), "Task 2: `due` must be a real day"),
        (EDIT_TASK, json!({ "action": "update", "updates": [{ "id": 77, "set": { "status": "done" } }] }), "no such note or task"),
        (EDIT_TASK, json!({ "action": "update", "updates": [{ "id": task, "status": "done" }] }), "`updates[0]` does not take `status`"),
        (EDIT_TASK, json!({ "action": "update", "updates": [{ "id": task, "set": {} }] }), "names no field"),
        (SAMPLE, json!({ "action": "load", "ids": [1] }), "`load` takes nothing, not `ids`"),
        ("work_notes_find", json!({ "query": "a" }), "does not take `query`"),
        ("work_notes_find", json!({ "from": "2026-02-30" }), "`from` must be a real day"),
        ("work_notes_tasks", json!({ "due": "today" }), "`due` must be one of: late"),
        ("work_notes_read", json!({}), "needs `ids`"),
    ] {
        let e = change(&app, name, args.clone()).unwrap_err();
        assert!(e.contains(says), "{args}: {e}");
    }
    assert_eq!(state(&app)["tasks"]["all"], 3);
}

#[test]
fn does_only_what_the_card_showed() {
    let app = sample();
    let run_in = |name: &str, args: &Value, stamp: &Value| tools::call(&app, name, args, Some(stamp), false);
    let card_of = |name: &str, args: &Value| tools::card(&app, name, args, "ko").unwrap();
    let (run, card) = (|args: &Value, stamp: &Value| run_in(EDIT, args, stamp), |args: &Value| card_of(EDIT, args));
    let ids: Vec<Value> = all(&state(&app)["tasks"]["rows"], "id").into_iter().take(7).collect();
    let delete = json!({ "action": "delete", "ids": ids });
    assert!(change(&app, EDIT_TASK, delete.clone()).unwrap_err().contains("approval"));
    let shown = card_of(EDIT_TASK, &delete);
    let lines = shown["rows"][1]["value"].as_str().unwrap().to_string();
    assert!(shown["rows"][0]["value"] == "7" && lines.starts_with("행사 설문 정리하기 · 서연 · 2026-12-27\n") && lines.ends_with("2개 더"), "{shown}");
    call(&app, "task.update", json!({ "id": ids[0], "set": { "status": "doing" } }));
    assert!(run_in(EDIT_TASK, &delete, &shown["stamp"]).unwrap_err().1.contains("no longer"));
    run_in(EDIT_TASK, &delete, &card_of(EDIT_TASK, &delete)["stamp"]).unwrap();
    assert_eq!(state(&app)["tasks"]["all"], 1);

    let id = note_id(&app, "영수증 다시 보내는 방법");
    let replace = json!({ "action": "replace_body", "id": id, "body": "새 본문" });
    let shown = card(&replace);
    assert_eq!((&shown["rows"][0]["value"], &shown["rows"][2]["value"]), (&json!("영수증 다시 보내는 방법"), &json!("새 본문")));
    assert_eq!(shown["rows"][1]["value"].as_str().unwrap().lines().count(), 6);
    let r = run(&replace, &shown["stamp"]).unwrap();
    assert!(r["result"]["before"].as_str().unwrap().contains("주문번호 받기"));
    assert!(run(&replace, &shown["stamp"]).is_err());

    let purge = json!({ "action": "purge", "ids": [id] });
    assert!(tools::card(&app, EDIT, &purge, "ko").unwrap_err().1.contains("with `trash`"));
    edit(&app, json!({ "action": "trash", "ids": [id] })).unwrap();
    let shown = card(&purge);
    edit(&app, json!({ "action": "restore", "ids": [id] })).unwrap();
    assert!(run(&purge, &shown["stamp"]).is_err());
    let clear = json!({ "action": "clear" });
    run_in(SAMPLE, &clear, &card_of(SAMPLE, &clear)["stamp"]).unwrap();
    assert_eq!(state(&app)["notes"]["all"], 1);
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let server = Server(sample());
    let list = server.handle(&json!({ "id": 1, "method": "tools/list" })).unwrap();
    let offered = list["result"]["tools"].as_array().unwrap();
    assert!(offered.iter().all(|t| t["ask"].is_null() && t["covers"].is_null()));
    let actions = |name: &str| offered.iter().find(|t| t["name"] == name).unwrap()["inputSchema"]["properties"]["action"]["enum"].clone();
    assert_eq!((actions(EDIT), actions(EDIT_TASK), actions(SAMPLE)), (json!(["add", "update", "trash", "restore"]), json!(["add", "update"]), json!(["load"])));
    for (name, args) in [(EDIT, json!({ "action": "purge", "ids": [1] })), (EDIT_TASK, json!({ "action": "delete", "ids": [1] })), (SAMPLE, json!({ "action": "clear" }))] {
        assert_eq!(server.call(name, &args)["isError"], true, "{name}");
    }
    assert!(server.call("work_notes_tasks", &json!({}))["content"][0]["text"].as_str().unwrap().contains("8 tasks, 2 done, 1 late"));
    assert!(server.handle(&json!({ "method": "notifications/initialized" })).is_none());
}

#[test]
fn gives_the_tasks_with_a_due_date_through_the_tool() {
    let app = App::test("ko", TODAY);
    let note = json!({ "title": "회의", "kind": "meeting", "body": "비밀 본문", "tasks": [{ "text": "견적 받기", "owner": "준호", "due": "2026-12-31" }] });
    let trashed = json!({ "title": "버린 것", "kind": "memo", "body": "", "tasks": [{ "text": "버린 일", "due": "2026-12-31" }] });
    call(&app, "note.add", json!({ "note": note }));
    let gone = call(&app, "note.add", json!({ "note": trashed }))["id"].clone();
    call(&app, "note.trash", json!({ "ids": [gone] }));
    call(&app, "task.add", json!({ "items": [{ "text": "늦은 일", "status": "doing", "due": "2026-12-01" }, { "text": "끝난 일", "status": "done", "due": "2026-12-30" }, { "text": "날짜 없음" }] }));
    let of_state: Vec<Value> = state(&app)["tasks"]["rows"].as_array().unwrap().iter().filter(|t| t["status"] != "done" && !t["due"].is_null())
        .map(|t| json!({ "id": t["id"], "text": t["text"], "due": t["due"] })).collect();
    assert_eq!(of_state.iter().map(|t| t["text"].as_str().unwrap()).collect::<Vec<_>>(), ["늦은 일", "견적 받기"]);
    let want = json!({ "summary": "2 tasks.", "result": { "tasks": of_state } });
    assert_eq!(call(&app, "work_notes_due_tasks", json!({})), want);
    call(&app, "sample.load", json!({}));
    call(&app, "view.set", json!({ "view": { "tasks": { "status": ["done"] } } }));
    assert_eq!(call(&app, "work_notes_due_tasks", json!({})), want, "neither the sample nor the filter of the screen changes it");
    assert_eq!(fails(&app, "work_notes_due_tasks", json!({ "due": "late" })), "`work_notes_due_tasks` takes nothing, not `due`");
    let on = app.handle("activate", &json!({ "host": { "data_dir": app.env().data, "db_path": app.env().db, "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    for name in tools::GIVES {
        assert!(on["methods"].as_array().unwrap().contains(&json!(name)), "{name}");
        let tool = on["tools"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
    }
}

#[test]
fn every_part_of_the_screen_and_the_storage_is_declared() {
    let (told, list) = (tools::contract(), tools::list(false));
    let covered: Vec<&str> = list.iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    for m in METHODS {
        assert!(covered.contains(&m) != told["left_out"][m].is_string(), "{m} is either covered or left out");
    }
    assert!(covered.iter().copied().chain(told["left_out"].as_object().unwrap().keys().map(String::as_str)).all(|m| METHODS.contains(&m)));
    assert_eq!(told["asks"], json!(["note.purge", "task.delete", "sample.clear"]));
    let app = App::test("ko", TODAY);
    let tables = db::all(&app.db().unwrap(), "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name", [], |r| r.get::<_, String>(0)).unwrap();
    let mut named: Vec<&String> = told["data"].as_object().unwrap().keys().collect();
    named.sort();
    assert_eq!(named, tables.iter().collect::<Vec<_>>());
    let names: Vec<&str> = list.iter().map(|t| t["name"].as_str().unwrap()).collect();
    for tool in told["data"].as_object().unwrap().values().flat_map(|d| [&d["reads"], &d["changes"]]).flat_map(|d| d.as_array().unwrap()) {
        assert!(names.contains(&tool.as_str().unwrap()), "{tool}");
    }
}

#[test]
fn finds_what_is_in_the_trash_and_the_rows_after_the_first() {
    let app = sample();
    let (meeting, memo) = (note_id(&app, "선물세트 준비 회의"), note_id(&app, "봄에 해 보고 싶은 것"));
    edit(&app, json!({ "action": "trash", "ids": [meeting, memo] })).unwrap();
    let bin = tool(&app, "work_notes_find", json!({ "in_trash": true }));
    assert_eq!((all(&bin["notes"], "id"), &bin["notes"][0]["days_left"], &bin["notes"][1]["tasks"]["all"]), (vec![json!(memo), json!(meeting)], &json!(30), &json!(3)));
    assert_eq!(all(&tool(&app, "work_notes_find", json!({ "in_trash": true, "text": "39,000원" }))["notes"], "id"), [meeting]);
    assert_eq!(tool(&app, "work_notes_find", json!({ "skip": 2, "in_trash": null }))["notes"].as_array().unwrap().len(), 3);
    let many: Vec<Value> = (0..50).map(|n| json!({ "text": format!("일 {n}") })).collect();
    for _ in 0..4 {
        change(&app, EDIT_TASK, json!({ "action": "add", "tasks": many })).unwrap();
    }
    let first = tool(&app, "work_notes_tasks", json!({}));
    let rest = tool(&app, "work_notes_tasks", json!({ "skip": 200 }));
    assert_eq!((first["tasks"].as_array().unwrap().len(), &first["more"], rest["tasks"].as_array().unwrap().len(), &rest["more"]), (200, &json!(5), 5, &json!(0)));
}
