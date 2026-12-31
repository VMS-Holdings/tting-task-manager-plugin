use super::*;
use crate::mcp::Server;
use crate::app::METHODS;
use crate::tools::{self, ATTENDANCE, CLASSES, EDIT_ATTENDANCE, EDIT_CLASS, EDIT_EXAM, EDIT_REPORT, EDIT_STUDENT, EXAMS, IMPORT, IMPORTS, PERIOD, REPORTS, SAMPLE, STUDENTS};

fn tool(app: &Arc<App>, name: &str, args: Value) -> Value {
    tools::call(app, name, &args, None, false).unwrap_or_else(|e| panic!("{args}: {}", e.1))["result"].clone()
}

fn refuse(app: &Arc<App>, name: &str, args: Value) -> String {
    fault(tools::call(app, name, &args, None, false))
}

fn approve(app: &Arc<App>, name: &str, args: &Value) -> Rpc {
    let card = tools::card(app, name, args, "ko")?;
    let lines: usize = card["rows"].as_array().unwrap().iter().map(|r| r["value"].as_str().unwrap().lines().count().max(1)).sum();
    assert!((1..=12).contains(&lines), "{card}");
    assert!(!card.to_string().contains("card."), "{card}");
    tools::call(app, name, args, Some(&card["stamp"]), false)
}

#[test]
fn an_assistant_does_what_the_screen_does() {
    let app = App::test("ko");
    let edit = |name: &str, args: Value| tool(&app, name, args);
    let made = edit(EDIT_CLASS, json!({ "action": "add", "name": "수학" }));
    let made = edit(EDIT_STUDENT, json!({ "action": "add", "class": made["class_id"], "names": ["김민지", "김민지 2", "박도윤", "이서아"] }));
    assert_eq!(made["added"], 4);
    edit(EDIT_CLASS, json!({ "action": "add", "name": "영어" }));
    edit(EDIT_STUDENT, json!({ "action": "add", "class": "영어", "names": ["박도윤"] }));
    assert!(refuse(&app, EDIT_STUDENT, json!({ "action": "rename", "student": "박도윤", "name": "박" })).contains("fits 2 students"));
    edit(EDIT_STUDENT, json!({ "action": "rename", "student": "박도윤", "class": "영어", "name": "오은별" }));

    let marked = edit(EDIT_ATTENDANCE, json!({ "action": "mark", "class": "수학", "day": "2026-12-01", "marks": [{ "student": "김민지", "state": "late" }], "rest": "present" }));
    assert_eq!(marked["marked"], 4);
    let again = edit(EDIT_ATTENDANCE, json!({ "action": "mark", "class": "수학", "day": "2026-12-01", "marks": [{ "student": "김민지", "state": "absent" }] }));
    assert_eq!((&again["marked"], &again["left"][0]["state"]), (&json!(0), &json!("late")));
    assert!(refuse(&app, EDIT_ATTENDANCE, json!({ "action": "mark", "class": "수학", "day": "2999-01-01", "rest": "present" })).contains("after today"));
    let found = tool(&app, ATTENDANCE, json!({ "class": "수학", "state": "late" }));
    assert_eq!((found["rows"].as_array().unwrap().len(), &found["rows"][0]["student"]), (1, &json!("김민지")));

    let exam = edit(EDIT_EXAM, json!({ "action": "add", "class": "수학", "day": "2026-12-05", "kind": "quiz", "name": "쪽지", "full": 20, "scores": [{ "student": "김민지", "score": 18 }] }));
    edit(EDIT_EXAM, json!({ "action": "update", "exam": exam["exam"], "note": "2단원", "scores": [{ "student": "이서아", "score": 13 }] }));
    assert!(refuse(&app, EDIT_EXAM, json!({ "action": "update", "exam": exam["exam"], "scores": [{ "student": "이서아", "score": 14 }] })).contains("change_scores"));
    let seen = tool(&app, EXAMS, json!({ "exam": exam["exam"] }));
    assert_eq!((&seen["average"], &seen["note"]), (&json!(15.5), &json!("2단원")));

    let report = edit(EDIT_REPORT, json!({ "action": "add", "class": "수학", "name": "12월", "start": "2026-12-01", "end": "2026-12-30", "students": [{ "student": "이서아", "include": false }, { "student": "김민지", "comment": "18점이에요", "phrase": 2 }] }));
    assert_eq!((&report["students"], report["exams"].as_array().unwrap().len()), (&json!(3), 1));
    let id = report["report"].clone();
    let page = tool(&app, REPORTS, json!({ "report": id, "student": "김민지" }));
    assert_eq!((&page["opinion"], &page["scores"]["exams"][0]["score"], &page["marks"]["late"]), (&json!("18점이에요"), &json!(18), &json!(1)));
    let page = tool(&app, PERIOD, json!({ "class": "수학", "start": "2026-12-01", "end": "2026-12-30", "student": "이서아" }));
    assert_eq!(page["scores"]["exams"][0]["score"], 13);
    assert_eq!(tool(&app, REPORTS, json!({ "report": id }))["not_in_report"][0]["name"], "이서아");

    // What the teacher wrote is not written over without being told so.
    let mut f = call(&app, "report", json!({ "id": id }))["form"].clone();
    f["students"][0]["opinion"] = json!("선생님 글");
    f["students"][0]["draft"] = json!("");
    save(&app, &f, false);
    let change = json!({ "action": "update", "report": id, "students": [{ "student": "김민지", "comment": "새 글" }] });
    assert!(refuse(&app, EDIT_REPORT, change.clone()).contains("replace_text"));
    let mut sure = change;
    sure["replace_text"] = json!(true);
    assert_eq!(edit(EDIT_REPORT, sure)["before"][0]["comment"], "선생님 글");

    stand_in(&app, |input| Ok(json!({ "students": input["students"].as_array().unwrap().iter().map(|s| json!({ "n": s["n"], "opinion": "꾸준해요", "phrase": 5 })).collect::<Vec<_>>() })));
    let drafted = edit(EDIT_REPORT, json!({ "action": "draft_comments", "report": id }));
    assert_eq!((&drafted["written"], &drafted["left"]), (&json!(2), &json!(0)));
    assert!(call(&app, "report", json!({ "id": id }))["form"]["students"].as_array().unwrap().iter().all(|s| s["draft"] == "ai"));

    let finish = json!({ "action": "finish", "report": id });
    let card = tools::card(&app, EDIT_REPORT, &finish, "ko").unwrap();
    assert_eq!((&card["title"], &card["rows"][3]["value"], &card["rows"][5]["value"]), (&json!("리포트 완료하기"), &json!("3"), &json!("3")));
    let row = tool(&app, REPORTS, json!({}))["rows"][0].clone();
    assert_eq!((&row["count"], &row["blank"], &row["unread"]), (&json!(3), &json!(0), &json!(3)));
    let finished = approve(&app, EDIT_REPORT, &finish).unwrap();
    assert!(finished["result"]["on_screen"].as_str().unwrap().contains("그림으로 저장"));
    assert_eq!(tool(&app, REPORTS, json!({}))["rows"][0]["unread"], 0);
    assert!(fault(tools::card(&app, EDIT_REPORT, &json!({ "action": "delete", "report": id }), "ko")).contains("cannot be removed"));
    edit(EDIT_REPORT, json!({ "action": "reopen", "report": id }));
    assert!(refuse(&app, EDIT_REPORT, json!({ "action": "reopen", "report": id })).contains("draft already"));
}

#[test]
fn a_card_runs_only_while_it_is_true() {
    let app = App::test("ko");
    let (c, k) = class(&app, "수학", &["가", "나", "다", "라", "마", "바", "사"]);
    let id = exam(&app, c, "2026-12-05", 100, &k.iter().map(|k| (*k, json!(60))).collect::<Vec<_>>());
    call(&app, "mark.all", json!({ "class_id": c, "day": "2026-12-05" }));
    let gone = |name: &str, args: Value, change: &dyn Fn()| {
        assert!(refuse(&app, name, args.clone()).contains("approval"));
        let card = tools::card(&app, name, &args, "ko").unwrap();
        change();
        assert!(fault(tools::call(&app, name, &args, Some(&card["stamp"]), false)).contains("no longer"), "{args}");
        approve(&app, name, &args).unwrap();
    };
    let everybody = json!(["가", "나", "다", "라", "마", "바", "사"]);
    let marks: Vec<Value> = everybody.as_array().unwrap().iter().map(|n| json!({ "student": n, "state": "late" })).collect();
    gone(EDIT_ATTENDANCE, json!({ "action": "change", "class": "수학", "day": "2026-12-05", "marks": marks }), &|| mark(&app, k[0], "2026-12-05", "early"));
    gone(EDIT_ATTENDANCE, json!({ "action": "clear", "class": "수학", "day": "2026-12-05", "names": everybody }), &|| mark(&app, k[0], "2026-12-05", "absent"));
    assert_eq!(call(&app, "class.count", json!({ "id": c }))["marks"], 0);
    let touch = |note: &str| {
        let mut e = call(&app, "exam", json!({ "id": id }));
        e["note"] = json!(note);
        call(&app, "exam.save", json!({ "exam": e }));
    };
    gone(EDIT_EXAM, json!({ "action": "change_scores", "exam": id, "scores": [{ "student": "가", "score": 90 }, { "student": "나", "remove": true }] }), &|| touch("a"));
    assert_eq!(call(&app, "exam", json!({ "id": id }))["average"], 65);
    gone(EDIT_EXAM, json!({ "action": "delete", "exam": id }), &|| touch("b"));
    let report = save(&app, &form(&app, c, "2026-12-01", "2026-12-30"), false)["id"].clone();
    gone(EDIT_REPORT, json!({ "action": "delete", "report": report }), &|| {
        save(&app, &call(&app, "report", json!({ "id": report }))["form"], false);
    });
    gone(EDIT_STUDENT, json!({ "action": "delete", "student": "가" }), &|| mark(&app, k[0], "2026-12-06", "early"));
    gone(EDIT_CLASS, json!({ "action": "delete", "class": "수학" }), &|| mark(&app, k[1], "2026-12-06", "early"));
    tool(&app, SAMPLE, json!({ "action": "load" }));
    let first = call(&app, "state", json!({}))["classes"][0]["id"].clone();
    gone(SAMPLE, json!({ "action": "clear" }), &|| {
        call(&app, "students.add", json!({ "class_id": first, "names": ["더한"] }));
    });
    assert_eq!(call(&app, "state", json!({}))["empty"], true);
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = App::test("en");
    let server = Server(app.clone());
    let list = tools::list(true);
    assert!(list.iter().all(|t| t["ask"].is_null() && t["covers"].is_null()));
    let actions = |name: &str| list.iter().find(|t| t["name"] == name).map(|t| t["inputSchema"]["properties"]["action"]["enum"].clone());
    assert_eq!((actions(EDIT_ATTENDANCE), actions(EDIT_REPORT)), (Some(json!(["mark"])), Some(json!(["add", "update", "reopen"]))));
    assert_eq!((actions(IMPORT), actions(SAMPLE)), (Some(json!(["check", "save"])), Some(json!(["load"]))));
    assert_eq!(server.call(EDIT_CLASS, &json!({ "action": "add", "name": "Math" }))["isError"], Value::Null);
    for (tool, args) in [(EDIT_CLASS, json!({ "action": "delete", "class": "Math" })), (EDIT_REPORT, json!({ "action": "draft_comments", "report": 1 })), (SAMPLE, json!({ "action": "clear" })), ("student_report_nothing", json!({}))] {
        assert_eq!(server.call(tool, &args)["isError"], true, "{tool}");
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
    assert_eq!(told["asks"], json!(["class.delete", "student.delete", "exam.delete", "report.finish", "report.delete", "import.undo", "sample.clear"]));
    let app = App::test("ko");
    let tables = db::all(&app.db().unwrap(), "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name", [], |r| r.get::<_, String>(0)).unwrap();
    let mut named: Vec<&String> = told["data"].as_object().unwrap().keys().collect();
    named.sort();
    assert_eq!(named, tables.iter().collect::<Vec<_>>());
    for t in &list {
        for (name, about) in t["inputSchema"]["properties"].as_object().unwrap() {
            assert!(!about["type"].is_null(), "{} {name}", t["name"]);
        }
    }
}

#[test]
fn says_what_does_not_fit_instead_of_leaving_it_out() {
    let app = App::test("ko");
    let (c, _) = class(&app, "수학", &["가", "나"]);
    let no = |name: &str, args: Value, why: &str| {
        let said = refuse(&app, name, args.clone());
        assert!(said.contains(why), "{args}: {said}");
    };
    no(STUDENTS, json!({ "klass": "수학" }), "does not take `klass`");
    no(IMPORTS, json!({ "class": "수학" }), "It takes: nothing");
    no(PERIOD, json!({}), "needs `class`");
    no(PERIOD, json!({ "class": c, "start": "2026-02-30" }), "real day");
    no(ATTENDANCE, json!({ "skip": "1" }), "whole number from 0");
    no(EXAMS, json!({ "exam": 1, "class": "수학" }), "does not go with `class`");
    no(EDIT_CLASS, json!({ "action": "add", "name": "영어", "names": ["다"] }), "does not take `names`");
    no(EDIT_CLASS, json!({ "action": "add", "name": 3 }), "must be a text");
    no(EDIT_CLASS, json!({ "action": "add", "name": "가".repeat(61) }), "at most 60");
    no(EDIT_ATTENDANCE, json!({ "action": "mark", "class": c, "day": "2026-12-01", "marks": [{ "student": "가", "state": "late", "memo": "x" }] }), "does not take `memo`");
    no(EDIT_ATTENDANCE, json!({ "action": "mark", "class": c, "day": "2026-12-01", "marks": [{ "student": "가", "state": "sick" }] }), "one of: present");
    no(EDIT_EXAM, json!({ "action": "add", "class": c, "name": "쪽지", "day": "2026-12-01", "kind": "quiz", "scores": [{ "student": "가", "score": "90" }] }), "`score` must be a number");
    no(EDIT_REPORT, json!({ "action": "add", "class": c, "name": "12월", "with_scores": "false" }), "true or false");
    no(EDIT_REPORT, json!({ "action": "add", "class": c, "name": "12월", "students": [{ "student": "가", "phrase": 11 }] }), "from 1 to 10");
    no(EDIT_REPORT, json!({ "action": "add", "class": c, "name": "12월", "students": [{ "student": "가", "files": ["x"] }] }), "is not kept here");
    no(IMPORT, json!({ "action": "check", "text": "a", "settle": { "signs": { "/": "sick" } } }), "one of: present");
    no(IMPORT, json!({ "action": "check", "text": "a", "settle": { "exams": [{ "name": "a", "date": "2026-12-01" }] } }), "does not take `date`");
    assert_eq!((call(&app, "state", json!({}))["classes"].as_array().unwrap().len(), tool(&app, REPORTS, json!({}))["rows"].clone()), (1, json!([])));
}

#[test]
fn reads_everything_there_is_page_by_page() {
    let app = App::test("ko");
    let names: Vec<String> = (0..230).map(|n| format!("학생 {n:03}")).collect();
    let (c, k) = class(&app, "큰 반", &names.iter().map(String::as_str).collect::<Vec<_>>());
    class(&app, "빈 반", &[]);
    let ids = |answer: &Value| answer["rows"].as_array().unwrap().iter().map(|r| r["id"].as_i64().unwrap()).collect::<Vec<_>>();
    let first = tool(&app, STUDENTS, json!({ "class": c }));
    let rest = tool(&app, STUDENTS, json!({ "class": c, "skip": 200 }));
    assert_eq!((&first["more"], &rest["more"], [ids(&first), ids(&rest)].concat()), (&json!(true), &json!(false), k.clone()));

    let today = store::day_of(store::now());
    for (id, word) in k.iter().zip(["present", "late", "early", "absent"]) {
        mark(&app, *id, &today, word);
    }
    let rows = tool(&app, CLASSES, json!({}))["rows"].clone();
    assert_eq!((&rows[0]["today"], &rows[1]["students"], &rows[1]["attendance_records"]), (&json!({ "present": 0, "early": 0, "absent": 0, "blank": 0 }), &json!(230), &json!(4)));
    // The widget, the tool and the tiles of the screen count the same.
    let (day, shown) = (call(&app, "today", json!({}))["rows"][1].clone(), call(&app, "day", json!({ "class_id": c, "day": today }))["rows"].clone());
    let on_screen = |state: Value| shown.as_array().unwrap().iter().filter(|r| r["state"] == state).count();
    for (key, state) in [("present", json!("present")), ("early", json!("early")), ("absent", json!("absent")), ("blank", Value::Null)] {
        assert_eq!((&day[key], &rows[1]["today"][key]), (&json!(on_screen(state.clone())), &json!(on_screen(state))), "{key}");
    }
    let blank = tool(&app, ATTENDANCE, json!({ "class": c, "state": "none", "from": today, "skip": 200 }));
    assert_eq!((blank["rows"].as_array().unwrap().len(), &blank["more"]), (26, &json!(false)));
    assert_eq!(tool(&app, ATTENDANCE, json!({ "class": c }))["totals"].as_array().unwrap().len(), 4);
}

#[test]
fn an_attachment_comes_off_a_page_and_back() {
    let app = App::test("ko");
    let (c, k) = class(&app, "수학", &["가", "나"]);
    let file = upload(&app, "오답.pdf", b"0123456789");
    let mut f = form(&app, c, "2026-12-01", "2026-12-30");
    f["students"][0]["files"] = json!([file]);
    let id = save(&app, &f, false)["id"].clone();
    let files = || tool(&app, REPORTS, json!({ "report": id }))["report"]["students"][0]["files"].clone();
    assert_eq!(files(), json!([file]));
    for (keep, left) in [(json!([]), json!([])), (json!([file["id"]]), json!([file]))] {
        tool(&app, EDIT_REPORT, json!({ "action": "update", "report": id, "students": [{ "student": k[0], "files": keep }] }));
        assert_eq!(files(), left);
    }
}

#[test]
fn a_table_goes_in_is_written_over_and_taken_back_by_tools() {
    let app = App::test("en");
    let marks = |state: &str| db::count(&app.db().unwrap(), "SELECT count(*) FROM marks WHERE state = ?1", [state]).unwrap();
    let import = |args: Value| tools::call(&app, IMPORT, &args, None, false).unwrap();
    let text = "Name,2026-12-01,2026-12-02\nAna,present,/\nBo,late,absent";
    let seen = import(json!({ "action": "check", "text": text, "class": "Math" }));
    assert_eq!(seen["result"]["decide"][0]["what"], "signs");
    let asked = import(json!({ "action": "save", "text": text, "class": "Math" }));
    assert!(asked["summary"].as_str().unwrap().starts_with("Nothing was saved"), "{asked}");
    assert_eq!(asked["result"]["decide"][0]["signs"][0]["sign"], "/");
    let settle = json!({ "signs": { "/": "absent" } });
    let put = import(json!({ "action": "save", "text": text, "class": "Math", "settle": settle }));
    assert_eq!((&put["result"]["saved"], marks("present"), marks("absent")), (&json!(true), 2, 2));

    let other = json!({ "action": "replace", "class": "Math", "text": text, "settle": { "signs": { "/": "present" } } });
    assert!(import(json!({ "action": "save", "text": text, "class": "Math", "settle": other["settle"] }))["summary"].as_str().unwrap().contains("`replace`"));
    let card = tools::card(&app, IMPORT, &other, "en").unwrap();
    tools::call(&app, IMPORT, &other, Some(&card["stamp"]), false).unwrap();
    assert_eq!((marks("present"), marks("absent")), (3, 1));

    assert_eq!(tool(&app, IMPORTS, json!({}))["rows"].as_array().unwrap().len(), 2);
    for left in [(2, 2), (0, 0)] {
        let undo = json!({ "action": "undo" });
        let card = tools::card(&app, IMPORT, &undo, "en").unwrap();
        tools::call(&app, IMPORT, &undo, Some(&card["stamp"]), false).unwrap();
        assert_eq!((marks("present"), marks("absent")), left);
    }
}
