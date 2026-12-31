//! What a call of a tool may hold, and what the app is told of the tools.
use super::*;
use crate::{db, form};

const DRAFT: &str = "edit_class_timetable_draft";
const SEMESTER: &str = "edit_class_timetable_semester";
const READ: &str = "class_timetable_read_text";

/// Every argument the tool takes, all null: some assistants send what they leave out this way.
fn padded(name: &str, args: Value) -> Value {
    let all = contract::list(false);
    let props = all.iter().find(|t| t["name"] == name).unwrap()["inputSchema"]["properties"].as_object().unwrap();
    let mut out: serde_json::Map<String, Value> = props.keys().map(|k| (k.clone(), Value::Null)).collect();
    out.extend(args.as_object().unwrap().clone());
    out.into()
}

fn approved(app: &Arc<App>, name: &str, args: Value) -> Value {
    let card = tools::card(app, name, &args, "ko").unwrap();
    tools::call(app, name, &args, Some(&card["stamp"]), false).unwrap()["result"].clone()
}

#[test]
fn null_is_an_argument_that_was_not_given() {
    let app = spring("2027-03-10 09:00:00");
    for name in ["class_timetable_week", "class_timetable_items", "class_timetable_courses", "class_timetable_free_time", "class_timetable_drafts"] {
        tool(&app, name, padded(name, json!({}))).unwrap();
        tool(&app, name, Value::Null).unwrap();
    }
    tool(&app, "class_timetable_open_dates", json!({ "semester": null })).unwrap();
    let set = json!({ "name": "모의 수학", "teacher": "가람", "credits": 3, "color": null, "grading": "기말 50%", "memo": "메모", "times": [{ "day": 1, "start": "10:00", "end": "11:00", "room": null }] });
    let id = tool(&app, COURSE, padded(COURSE, json!({ "action": "create", "set": set }))).unwrap()["id"].clone();
    let was = find(&state(&app)["courses"], "id", id.clone()).clone();
    tool(&app, COURSE, padded(COURSE, json!({ "action": "update", "id": id, "set": { "name": "새 이름", "teacher": null, "color": null, "grading": null, "memo": null, "times": null } }))).unwrap();
    let now = find(&state(&app)["courses"], "id", id.clone()).clone();
    assert_eq!(now, form::over(was, &json!({ "name": "새 이름" })));
    // Here null has a meaning of its own.
    tool(&app, COURSE, json!({ "action": "update", "id": id, "set": { "credits": null } })).unwrap();
    assert_eq!(find(&state(&app)["courses"], "id", id.clone())["credits"], Value::Null);

    let exam = item(&app, json!({ "kind": "exam", "title": "시험", "course": id, "date": "2027-04-21", "time": "10:00", "end_time": "11:00", "place": "301호", "scope": "1장", "memo": "메모" }));
    let was = find(&state(&app)["items"], "id", json!(exam)).clone();
    tool(&app, ITEM, padded(ITEM, json!({ "action": "update", "id": exam, "set": { "kind": null, "title": null, "place": null, "scope": null, "memo": null, "weight": 20 } }))).unwrap();
    assert_eq!(*find(&state(&app)["items"], "id", json!(exam)), form::over(was, &json!({ "weight": 20.0 })));
    approved(&app, ITEM, padded(ITEM, json!({ "action": "delete", "ids": [exam] })));
}

#[test]
fn null_in_a_row_of_a_draft_changes_nothing() {
    let app = spring("2027-03-10 09:00:00");
    let line = "모의 수학 월 09:00-10:00, 중간고사 4월 21일";
    let v = read(&app, line, json!({ "courses": [listed("모의 수학", vec![class("mon", "09:00", "10:00", line)])], "items": [said(json!({ "course": "모의 수학", "month": 4, "day": 21, "quote": "중간고사 4월 21일" }))] }));
    let was = tool(&app, "class_timetable_drafts", json!({ "id": v["id"] })).unwrap()["drafts"][0].clone();
    assert_eq!((all(&was["courses"], "on"), all(&was["items"], "on")), (vec![json!(true)], vec![json!(true)]));
    let nothing = |props: &str| -> Value {
        let tools = contract::list(false);
        let one = &tools.iter().find(|t| t["name"] == DRAFT).unwrap()["inputSchema"]["properties"][props]["items"]["properties"];
        one.as_object().unwrap().iter().filter(|(k, p)| *k != "n" && !p["type"].is_array()).map(|(k, _)| (k.clone(), Value::Null)).collect::<serde_json::Map<_, _>>().into()
    };
    let row = |props: &str| json!([form::over(nothing(props), &json!({ "n": 1 }))]);
    let now = tool(&app, DRAFT, json!({ "action": "update", "id": v["id"], "courses": row("courses"), "items": row("items") })).unwrap()["draft"].clone();
    assert_eq!(now, was);
}

#[test]
fn a_value_of_another_kind_wipes_nothing() {
    let app = spring("2027-03-10 09:00:00");
    let id = course(&app, "모의 수학", &[(1, "10:00", "11:00")]);
    call(&app, "course.update", json!({ "id": id, "teacher": "가람" }));
    let exam = item(&app, json!({ "kind": "exam", "title": "시험", "date": "2027-04-21" }));
    let before = state(&app);
    let error = |name: &str, args: Value| tool(&app, name, args).unwrap_err();
    assert_eq!(error(COURSE, json!({ "action": "update", "id": id, "set": { "teacher": 30012345 } })), "`set.teacher` must be of type string. Nothing was done.");
    assert_eq!(error(COURSE, json!({ "action": "update", "id": id, "set": { "times": "Monday" } })), "`set.times` must be of type array. Nothing was done.");
    assert_eq!(error(COURSE, json!({ "action": "update", "id": id, "set": { "times": [{ "day": 1, "start": "10:00", "end": "11:00", "place": "301" }] } })), "`set.times[0]` does not take `place`. It takes: day, end, room, start. Nothing was done.");
    assert_eq!(error(ITEM, json!({ "action": "update", "id": exam, "set": { "memo": ["글"] } })), "`set.memo` must be of type string. Nothing was done.");
    assert_eq!(error(ITEM, json!({ "action": "delete", "ids": [exam, "둘"] })), "`ids[1]` must be of type integer. Nothing was done.");
    assert_eq!(error(ITEM, json!({ "action": "done", "ids": [] })), "`ids` must hold 1 to 100. Nothing was done.");
    assert_eq!(error("class_timetable_items", json!({ "limit": 500 })), "`limit` must be from 1 to 100. Nothing was done.");
    assert_eq!(error("class_timetable_items", json!({ "due": "2027-04-21" })), "class_timetable_items does not take `due`. It takes: course, from, kind, limit, semester, status, to. Nothing was done.");
    assert_eq!(error("class_timetable_free_time", json!({ "from": 20270412 })), "`from` must be of type string. Nothing was done.");
    assert_eq!(error(READ, json!({ "text": 5 })), "`text` must be of type string. Nothing was done.");
    assert_eq!(state(&app), before);
}

#[test]
fn a_row_the_draft_does_not_have_is_said() {
    let app = spring("2027-03-10 09:00:00");
    let line = "모의 수학 월 09:00-10:00";
    let v = read(&app, line, json!({ "courses": [listed("모의 수학", vec![class("mon", "09:00", "10:00", line)])], "items": [] }));
    let change = |rows: Value| tool(&app, DRAFT, form::over(json!({ "action": "update", "id": v["id"] }), &rows));
    assert_eq!(change(json!({ "courses": [{ "n": 1, "name": "새 이름" }, { "n": 7, "name": "없는 줄" }] })).unwrap_err(), "The draft has no course n=7, so nothing was changed. class_timetable_drafts lists its rows.");
    assert_eq!(change(json!({ "items": [{ "n": 1, "title": "없는 줄" }] })).unwrap_err(), "The draft has no item n=1, so nothing was changed. class_timetable_drafts lists its rows.");
    assert_eq!(change(json!({})).unwrap_err(), "`update` needs `courses` or `items`.");
    assert_eq!(state(&app)["drafts"][0]["courses"][0]["name"], "모의 수학");
}

#[test]
fn a_list_that_was_cut_says_of_how_many() {
    let app = spring("2027-03-08 07:00:00");
    for n in 0..7 {
        let v = read(&app, &format!("글 {n}"), json!({ "courses": [], "items": [] }));
        call(&app, "draft.discard", json!({ "id": v["id"] }));
    }
    let v = tool(&app, "class_timetable_drafts", json!({})).unwrap();
    assert_eq!((v["past"].as_array().unwrap().len(), &v["past_total"], &v["total"]), (5, &json!(7), &json!(0)));
    // A class in the middle of every hour leaves 15 free times on each weekday, which is more than 60 in three weeks.
    for day in 1..=5 {
        let times: Vec<(i64, String, String)> = (9..22).map(|h| (day, format!("{h:02}:30"), format!("{h:02}:31"))).collect();
        let times: Vec<(i64, &str, &str)> = times.iter().map(|(d, a, b)| (*d, a.as_str(), b.as_str())).collect();
        course(&app, &format!("과목 {day}"), &times);
    }
    let f = tool(&app, "class_timetable_free_time", json!({ "from": "2027-03-08", "to": "2027-03-26" })).unwrap();
    let (shown, total) = (f["free"].as_array().unwrap().len(), f["total"].as_u64().unwrap() as usize);
    assert!(shown == 60 && total > 60, "{shown} of {total}");
}

#[test]
fn a_draft_that_is_ready_is_read_again_only_on_a_card() {
    let app = spring("2027-03-10 09:00:00");
    let line = "모의 수학 월 09:00-10:00";
    let v = read(&app, line, json!({ "courses": [listed("모의 수학", vec![class("mon", "09:00", "10:00", line)])], "items": [] }));
    let id = &v["id"];
    call(&app, "draft.update", json!({ "id": id, "courses": [{ "n": 1, "name": "고친 이름" }] }));
    assert!(tool(&app, READ, json!({ "draft": id })).unwrap_err().contains("`read_again`"));
    let args = json!({ "action": "read_again", "id": id });
    assert!(tool(&app, DRAFT, args.clone()).unwrap_err().contains("approval"));
    let stale = tools::card(&app, DRAFT, &args, "ko").unwrap();
    assert_eq!(stale["title"], "다시 읽기");
    call(&app, "draft.update", json!({ "id": id, "courses": [{ "n": 1, "teacher": "가람" }] }));
    assert!(tools::call(&app, DRAFT, &args, Some(&stale["stamp"]), false).unwrap_err().1.contains("changed"));
    assert_eq!(state(&app)["drafts"][0]["courses"][0]["name"], "고친 이름");
    let made = approved(&app, DRAFT, args.clone());
    assert_eq!(made, json!({ "draft": id, "state": "reading" }));
    let v = wait(&app, id.as_i64().unwrap());
    assert_eq!(v["courses"][0]["name"], "모의 수학");
    assert!(contract::list(true).iter().all(|t| !t["description"].as_str().unwrap().contains("read_again")));
}

#[test]
fn reading_a_text_takes_one_thing_at_a_time() {
    let app = spring("2027-03-10 09:00:00");
    let error = |args: Value| tool(&app, READ, args).unwrap_err();
    assert!(error(json!({ "text": "글", "draft": 1 })).contains("either `text` or `draft`"));
    assert!(error(json!({ "stop": true })).contains("needs `draft`"));
    assert!(error(json!({ "text": "글", "stop": true })).contains("either `text` or `draft`"));
    assert_eq!(state(&app)["drafts"], json!([]));
}

#[test]
fn a_semester_needs_its_fields() {
    let app = spring("2027-03-10 09:00:00");
    assert_eq!(tool(&app, SEMESTER, json!({ "action": "create", "set": { "name": "지어낸 학기", "start": "2027-09-01" } })).unwrap_err(), "`set` needs `end`.");
}

#[test]
fn every_action_of_the_screen_has_a_tool_or_a_reason() {
    let app = spring("2027-03-10 09:00:00");
    let given = app.handle("activate", &json!({ "host": { "data_dir": app.env().db.parent(), "db_path": app.env().db, "lang": "ko", "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    let covered: Vec<Value> = given["tools"].as_array().unwrap().iter().flat_map(|t| t["covers"].as_array().unwrap().clone()).collect();
    for m in crate::app::METHODS {
        assert!(covered.contains(&json!(m)) != given["left_out"][m].is_string(), "{m}");
    }
    assert_eq!(given["asks"], json!(["course.delete", "draft.again", "draft.delete", "draft.undo", "item.delete", "sample.clear", "semester.delete"]));
    let c = app.db().unwrap();
    let tables = db::all(&c, "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name", [], |r| r.get::<_, String>(0)).unwrap();
    assert_eq!(given["data"].as_object().unwrap().keys().cloned().collect::<Vec<_>>(), tables);
}

#[test]
fn a_value_that_changed_meanwhile_is_not_written_over() {
    let app = spring("2027-03-10 09:00:00");
    let id = course(&app, "모의 수학", &[(1, "10:00", "11:00")]);
    let times = find(&state(&app)["courses"], "id", id)["times"].clone();
    tool(&app, COURSE, json!({ "action": "update", "id": id, "set": { "teacher": "도구가 적은 이름", "times": [{ "day": 2, "start": "10:00", "end": "11:00" }] } })).unwrap();
    let before = state(&app);
    assert_eq!(call(&app, "course.update", json!({ "id": id, "teacher": "사람", "was": { "teacher": "" } })), json!({ "moved": ["teacher"] }));
    assert_eq!(call(&app, "course.update", json!({ "id": id, "times": [], "was": { "times": times } })), json!({ "moved": ["times"] }));
    assert_eq!(state(&app), before);
    call(&app, "course.update", json!({ "id": id, "memo": "사람", "credits": 3, "was": { "memo": "", "credits": null } }));
    call(&app, "course.update", json!({ "id": id, "credits": 2, "was": { "credits": 3 } }));
    let now = find(&state(&app)["courses"], "id", id).clone();
    assert_eq!((&now["teacher"], &now["memo"], &now["credits"]), (&json!("도구가 적은 이름"), &json!("사람"), &json!(2.0)));

    let one = item(&app, json!({ "title": "과제", "date": "2027-03-12" }));
    assert_eq!(call(&app, "item.update", json!({ "id": one, "date": "2027-03-20", "was": { "date": "2027-03-11" } })), json!({ "moved": ["date"] }));
    let s = state(&app)["semester"]["id"].clone();
    assert_eq!(call(&app, "semester.update", json!({ "id": s, "name": "새 이름", "was": { "name": "옛 이름" } })), json!({ "moved": ["name"] }));
}

#[test]
fn a_row_of_a_draft_that_changed_meanwhile_is_not_written_over() {
    let app = spring("2027-03-10 09:00:00");
    let line = "모의 수학 월 09:00-10:00, 중간고사 4월 21일";
    let v = read(&app, line, json!({ "courses": [listed("모의 수학", vec![class("mon", "09:00", "10:00", line)])], "items": [said(json!({ "month": 4, "day": 21, "quote": "중간고사 4월 21일" }))] }));
    let seen = v["courses"][0]["times"].clone();
    tool(&app, DRAFT, json!({ "action": "update", "id": v["id"], "courses": [{ "n": 1, "times": [{ "day": 1, "start": "09:00", "end": "10:30" }] }], "items": [{ "n": 1, "title": "도구가 적은 시험" }] })).unwrap();
    let before = state(&app);
    let args = json!({ "id": v["id"], "courses": [{ "n": 1, "times": seen, "was": { "times": seen } }], "items": [{ "n": 1, "title": "사람", "was": { "title": "중간고사" } }] });
    assert_eq!(call(&app, "draft.update", args), json!({ "moved": [{ "of": "course", "n": 1, "field": "times" }, { "of": "item", "n": 1, "field": "title" }] }));
    assert_eq!(state(&app), before);
    let now = call(&app, "draft.update", json!({ "id": v["id"], "items": [{ "n": 1, "memo": "사람", "was": { "memo": null } }], "courses": [{ "n": 1, "times_do": "keep", "was": { "times_do": v["courses"][0]["times_do"] } }] }));
    assert_eq!((&now["items"][0]["title"], &now["items"][0]["memo"]), (&json!("도구가 적은 시험"), &json!("사람")));
}

#[test]
fn what_is_new_goes_into_the_semester_the_person_saw() {
    let app = spring("2027-03-10 09:00:00");
    let seen = state(&app)["semester"]["id"].clone();
    tool(&app, SEMESTER, json!({ "action": "create", "set": { "name": "도구가 연 학기", "start": "2027-09-01", "end": "2027-12-20" } })).unwrap();
    call(&app, "course.create", json!({ "semester": seen, "name": "모의 수학" }));
    call(&app, "item.create", json!({ "semester": seen, "items": [{ "title": "과제" }] }));
    answers(&app, json!({ "courses": [], "items": [] }));
    let id = call(&app, "draft.read", json!({ "semester": seen, "text": "글" }))["id"].as_i64().unwrap();
    assert_eq!(wait(&app, id)["semester"], seen);
    assert_eq!((&state(&app)["courses"], &state(&app)["items"]), (&json!([]), &json!([])));
    call(&app, "semester.select", json!({ "id": seen }));
    assert_eq!((all(&state(&app)["courses"], "name"), all(&state(&app)["items"], "title")), (vec![json!("모의 수학")], vec![json!("과제")]));
    call(&app, "semester.delete", json!({ "id": seen }));
    assert_eq!(try_call(&app, "course.create", json!({ "semester": seen, "name": "없는 학기" })).unwrap_err(), "error.gone");
}

#[test]
fn a_course_that_is_gone_is_told_at_its_field() {
    let app = spring("2027-03-10 09:00:00");
    let (math, club) = (course(&app, "모의 수학", &[]), course(&app, "동아리", &[]));
    let one = item(&app, json!({ "title": "과제", "course": math }));
    let line = "중간고사 4월 21일, 기말고사 6월 9일";
    let v = read(&app, line, json!({ "courses": [], "items": [said(json!({ "month": 4, "day": 21, "quote": "중간고사 4월 21일" })), said(json!({ "title": "기말고사", "month": 6, "day": 9, "quote": "기말고사 6월 9일" }))] }));
    call(&app, "course.delete", json!({ "id": club }));
    let before = state(&app);
    let wrong = |place: Value| json!({ "wrong": [form::over(json!({ "field": "course", "key": "bad.course", "vars": {} }), &place)] });
    assert_eq!(call(&app, "item.update", json!({ "id": one, "title": "새 제목", "course": club })), wrong(json!({})));
    assert_eq!(call(&app, "item.create", json!({ "items": [{ "title": "하나" }, { "title": "둘", "course": club }] })), wrong(json!({ "index": 1 })));
    let rows = json!([{ "n": 1, "title": "새 제목" }, { "n": 2, "course": format!("c{club}") }]);
    assert_eq!(call(&app, "draft.update", json!({ "id": v["id"], "items": rows })), wrong(json!({ "of": "item", "n": 2 })));
    assert!(tool(&app, ITEM, json!({ "action": "update", "id": one, "set": { "course": club } })).unwrap_err().contains("`course`"));
    assert!(tool(&app, DRAFT, json!({ "action": "update", "id": v["id"], "items": rows })).unwrap_err().contains(&format!("no course \"c{club}\"")));
    assert_eq!(state(&app), before);
    // Only what is itself not there is gone.
    assert_eq!(try_call(&app, "item.update", json!({ "id": 999, "title": "없는 과제" })).unwrap_err(), "error.gone");
    assert_eq!(try_call(&app, "draft.update", json!({ "id": v["id"], "items": [{ "n": 9, "title": "없는 줄" }] })).unwrap_err(), "error.gone");
}
