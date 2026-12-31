//! The person and the assistant write in the same place at the same time.
use super::*;
use crate::tools::{self, EDIT, EDIT_TASK};

fn note(app: &App) -> Value {
    let made = call(app, "note.add", json!({ "note": { "title": "회의", "kind": "meeting", "people": ["민지", "준호"], "tags": ["Gift"], "body": "하나", "tasks": [{ "text": "견적", "owner": "민지" }] } }));
    call(app, "note.get", json!({ "id": made["id"] }))
}

fn assistant(app: &App, name: &str, args: Value) {
    tools::call(app, name, &args, None, false).unwrap();
}

#[test]
fn a_name_added_by_either_stays() {
    let app = App::test("ko", TODAY);
    let was = note(&app);
    assistant(&app, EDIT, json!({ "action": "update", "id": was["id"], "set": { "people": ["준호", "서연"], "tags": ["Gift", "가격"] } }));
    let r = call(&app, "note.update", json!({ "id": was["id"], "set": { "people": ["민지", "준호", "하늘"] }, "seen": { "people": was["people"] } }));
    assert_eq!((&r["note"]["people"], &r["theirs"]), (&json!(["준호", "서연", "하늘"]), &json!({})));
    let r = call(&app, "note.update", json!({ "id": was["id"], "set": { "tags": ["상자"] }, "seen": { "tags": ["gift"] } }));
    assert_eq!(r["note"]["tags"], json!(["가격", "상자"]));
}

#[test]
fn a_field_both_wrote_is_told_with_what_it_replaced() {
    let app = App::test("ko", TODAY);
    let was = note(&app);
    let id = &was["id"];
    assistant(&app, EDIT, json!({ "action": "update", "id": id, "set": { "title": "가격 회의", "summary": "정했다" } }));
    let r = call(&app, "note.update", json!({ "id": id, "set": { "title": "내 제목" }, "seen": { "title": "회의" } }));
    assert_eq!((&r["note"]["title"], &r["note"]["summary"], &r["theirs"]), (&json!("내 제목"), &json!("정했다"), &json!({ "title": "가격 회의" })));
    let same = call(&app, "note.update", json!({ "id": id, "set": { "summary": "정했다" }, "seen": { "summary": "" } }));
    assert_eq!(same["theirs"], json!({}));
    let task = &was["items"][0]["id"];
    assistant(&app, EDIT_TASK, json!({ "action": "update", "updates": [{ "id": task, "set": { "owner": "준호", "due": "2027-01-02" } }] }));
    let r = call(&app, "task.update", json!({ "id": task, "set": { "owner": "서연", "due": "2027-01-03", "status": "doing" }, "seen": { "owner": "민지", "due": null, "status": "todo" } }));
    assert_eq!(r["theirs"], json!({ "owner": "준호", "due": "2027-01-02" }));
}

#[test]
fn undoing_a_save_keeps_what_was_written_since() {
    let app = App::test("ko", TODAY);
    let one = |title: &str| json!({ "title": title, "kind": "memo", "tasks": [{ "text": format!("{title} 할 일") }] });
    let made = call(&app, "save", json!({ "text": "글", "notes": [one("그대로"), one("고침"), one("할 일 더함")], "tasks": [{ "text": "따로" }, { "text": "따로 고침" }] }));
    // The clock of a change has to move on.
    std::thread::sleep(std::time::Duration::from_millis(3));
    assistant(&app, EDIT, json!({ "action": "update", "id": made["note_ids"][1], "append": "AI 가 쓴 글" }));
    assistant(&app, EDIT_TASK, json!({ "action": "add", "tasks": [{ "text": "AI 가 더한 일", "note_id": made["note_ids"][2] }] }));
    assistant(&app, EDIT_TASK, json!({ "action": "update", "updates": [{ "id": made["task_ids"][4], "set": { "owner": "준호" } }] }));
    call(&app, "undo", json!({ "batch": made["batch"] }));
    let s = state(&app);
    assert_eq!((&s["notes"]["all"], all(&s["tasks"]["rows"], "text"), &s["trash"]), (&json!(0), vec![json!("따로 고침")], &json!(2)));
    call(&app, "note.restore", json!({ "ids": [made["note_ids"][1], made["note_ids"][2]] }));
    assert_eq!(state(&app)["tasks"]["all"], 4);
    assert_eq!(call(&app, "note.get", json!({ "id": made["note_ids"][1] }))["body"], "AI 가 쓴 글");
}

#[test]
fn the_widget_counts_what_the_screen_counts() {
    let app = sample();
    call(&app, "view.set", json!({ "view": { "tab": "notes", "tasks": { "status": ["done"] } } }));
    let g = call(&app, "glance", json!({}));
    assert_eq!((&g["tasks"], &g["open"], &g["late"], &g["due_today"], g["rows"].as_array().unwrap().len()), (&json!(8), &json!(6), &json!(1), &json!(1), 6));
    assert_eq!((&g["rows"][0]["text"], &g["rows"][0]["late"], &g["rows"][5]["due"]), (&json!("행사 설문 정리하기"), &json!(true), &Value::Null));
    assert!(!g.to_string().contains("body"));
}
