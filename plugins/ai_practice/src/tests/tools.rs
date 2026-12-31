use super::*;
use crate::app::CALLS;
use crate::mcp::Server;
use crate::rpc::Rpc;
use crate::tools::{self, COURSES, EDIT_COURSE, EDIT_HELPER, EDIT_SESSION, EDIT_SETTINGS, EDIT_TASK, EDIT_TEST, HELPER, SAMPLE, SESSIONS, SETTINGS, TASKS, TESTS, TOPICS, UNIT};

fn tool(app: &Arc<App>, name: &str, args: Value) -> Value {
    tools::call(app, name, &args, None, false).unwrap_or_else(|e| panic!("{name} {args}: {}", e.1))["result"].clone()
}

fn refuse(app: &Arc<App>, name: &str, args: Value) -> String {
    let said = tools::call(app, name, &args, None, false).expect_err(&format!("{name} {args}")).1;
    assert!(!said.contains("error."), "{said}");
    said
}

fn approve(app: &Arc<App>, name: &str, args: &Value) -> Rpc {
    let card = tools::card(app, name, args, "ko")?;
    assert!(!card.to_string().contains("card.") && !list(&card["rows"]).is_empty(), "{card}");
    tools::call(app, name, args, Some(&card["stamp"]), false)
}

fn hidden(text: &str) -> bool {
    !text.contains("\"answer\"") && !text.contains("\"why\"") && !text.contains("\"accept\"")
}

#[test]
fn reads_everything_without_giving_answers() {
    let app = with_model("ko");
    tool(&app, SAMPLE, json!({ "action": "load" }));
    let found = |args: Value| list(&tool(&app, COURSES, args)["courses"]).iter().map(|c| c["key"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(found(json!({ "cats": ["mail"] })), ["c02", "c03"]);
    assert_eq!(found(json!({ "status": "failed" })), ["c07"]);
    assert_eq!(found(json!({ "mine": true })), ["m1", "c02", "c05", "c07"]);
    assert_eq!((found(json!({ "mine": false })).len(), found(json!({ "favorite": true }))), (9, vec!["c05".to_string()]));
    assert!(found(json!({ "text": "  회의록 " })).contains(&"c05".to_string()));
    let one = tool(&app, COURSES, json!({ "course": "c07" }));
    assert_eq!((&one["failed_unit"], &one["next_course"]["key"]), (&json!("test"), &json!("c08")));
    assert_eq!(tool(&app, COURSES, json!({ "course": "m1" }))["wish"]["way"], "brief");

    for (course, unit) in [("c02", "read"), ("m1", "ch1")] {
        assert!(hidden(&tool(&app, UNIT, json!({ "course": course, "unit": unit })).to_string()), "{course} {unit}");
    }
    assert!(tool(&app, UNIT, json!({ "course": "c02", "unit": "steps" })).to_string().contains("\"why\""));
    let rows = tool(&app, TASKS, json!({}))["tasks"].clone();
    assert_eq!(list(&rows).iter().map(|r| (r["course"].as_str().unwrap(), r["handed_in"].as_i64().unwrap())).collect::<Vec<_>>(), [("c02", 2), ("c05", 0), ("c07", 1), ("m1", 0)]);
    let task = tool(&app, TASKS, json!({ "course": "c02", "unit": "task" }));
    assert_eq!(task["subs"][0]["score"], 70);
    assert_eq!(list(&tool(&app, TASKS, json!({ "course": "c02", "unit": "task", "before": task["subs"][0]["id"] }))["subs"]).len(), 1);
    assert_eq!(tool(&app, TASKS, json!({ "submission": task["subs"][1]["id"] }))["score"], 60);

    let tests = tool(&app, TESTS, json!({}))["tests"].clone();
    assert_eq!(list(&tests).iter().map(|r| r["score"].clone()).collect::<Vec<_>>(), [json!(80), json!(null), json!(40), json!(null)]);
    for course in ["c02", "c07", "m1"] {
        assert!(hidden(&tool(&app, TESTS, json!({ "course": course })).to_string()), "{course}");
    }
    for row in list(&tool(&app, SESSIONS, json!({}))["rows"]).iter().filter(|r| !r["id"].is_null()) {
        let text = tool(&app, SESSIONS, json!({ "session": row["id"] })).to_string();
        assert!(hidden(&text) && (row["kind"] != "story" || text.matches("\"score\"").count() == 1), "{text}");
    }
    assert_eq!(list(&tool(&app, TOPICS, json!({ "kind": "role" }))["topics"]).len(), 6);
}

#[test]
fn a_course_from_its_first_page_to_its_test() {
    let app = with_model("ko");
    let edit = |name: &str, args: Value| tool(&app, name, args);
    assert!(refuse(&app, EDIT_COURSE, json!({ "action": "favorite", "course": "c02", "on": true })).contains("enroll"));
    edit(EDIT_COURSE, json!({ "action": "enroll", "course": "c02" }));
    edit(EDIT_COURSE, json!({ "action": "favorite", "course": "c02", "on": true }));
    assert!(refuse(&app, EDIT_COURSE, json!({ "action": "complete_unit", "course": "c02", "unit": "read" })).contains("option"));
    assert!(refuse(&app, EDIT_COURSE, json!({ "action": "complete_unit", "course": "c02", "unit": "task" })).contains("grade"));
    let right = texts().raw("ko", "course.c02.read.check.a").unwrap();
    let options = tool(&app, UNIT, json!({ "course": "c02", "unit": "read" }))["check"]["options"].clone();
    let right = list(&options).iter().find(|o| o["text"] == right).unwrap()["id"].clone();
    let wrong = if right == "1" { "2" } else { "1" };
    assert_eq!(edit(EDIT_COURSE, json!({ "action": "complete_unit", "course": "c02", "unit": "read", "option": wrong }))["right"], false);
    assert_eq!(edit(EDIT_COURSE, json!({ "action": "complete_unit", "course": "c02", "unit": "read", "option": right }))["next"], "steps");

    let mut q = edit(EDIT_TEST, json!({ "action": "start", "course": "c02" }));
    assert_eq!((&q["number"], &q["total"]), (&json!(1), &json!(5)));
    assert!(refuse(&app, EDIT_TEST, json!({ "action": "answer", "course": "c02", "answer": { "x": "y" } })).contains("shape"));
    let id = q["test"].as_i64().unwrap();
    for n in 0..5 {
        assert!(hidden(&q.to_string()));
        q = edit(EDIT_TEST, json!({ "action": "answer", "course": "c02", "answer": answer_for(&app, id, n, true) }));
    }
    assert_eq!(q, json!({ "result": { "score": 100, "pass": true, "best": 100 } }));
    assert!(refuse(&app, EDIT_TEST, json!({ "action": "answer", "course": "c02", "answer": "1" })).contains("No test is open"));
    edit(EDIT_COURSE, json!({ "action": "leave", "course": "c02" }));
    assert_eq!((&course(&app, "c02")["enrolled"], &course(&app, "c02")["progress"]), (&json!(false), &json!(50)));
}

#[test]
fn a_task_is_written_handed_in_and_graded() {
    let app = with_model("ko");
    at(&app, local("2026-12-30", "09:00"));
    let with = |action: &str, more: Value| {
        let mut v = json!({ "action": action, "course": "c02", "unit": "task" });
        more.as_object().unwrap().iter().for_each(|(k, x)| v[k] = x.clone());
        v
    };
    let edit = |args: Value| tool(&app, EDIT_TASK, args);
    edit(with("save_draft", json!({ "text": "하나" })));
    assert_eq!(edit(with("save_draft", json!({ "text": "둘" })))["clash"], true);
    assert_eq!(edit(with("save_draft", json!({ "text": "둘", "rev": 1 })))["before"], "하나");
    assert!(refuse(&app, EDIT_TASK, with("submit", json!({}))).contains("either"));
    let sub = edit(with("submit", json!({ "text": "죄송해요. 3시까지 알려 드릴게요." })))["submission"].clone();
    settle(&app);
    // The draft went with what was handed in: a new one needs no number.
    assert_eq!(edit(with("save_draft", json!({ "text": "새 글" })))["clash"], false);
    assert_eq!(unit(&app, "c02", "task")["subs"][0]["score"], 70);
    assert_eq!(edit(json!({ "action": "grade", "submission": sub, "pass": true, "score": 90 }))["was"]["score"], 70);
    for other in [json!({ "action": "grade", "submission": sub, "pass": false }), json!({ "action": "regrade", "submission": sub }), json!({ "action": "grade_by_goals", "submission": sub, "marks": ["yes"] })] {
        assert!(refuse(&app, EDIT_TASK, other).contains("replace_grade"));
    }
    let anew = json!({ "action": "replace_grade", "submission": sub });
    assert!(refuse(&app, EDIT_TASK, json!({ "action": "replace_grade", "submission": sub, "score": 3 })).contains("`pass`"));
    approve(&app, EDIT_TASK, &anew).unwrap();
    settle(&app);
    assert_eq!(unit(&app, "c02", "task")["subs"][0]["by"], "ai");

    let set = edit(with("set_time", json!({ "limit": 30, "due": "2026-12-31", "due_time": "18:00" })));
    assert_eq!((&set["was"]["limit"], &set["time"]["limit"], &set["time"]["due_time"]), (&json!(null), &json!(30), &json!("18:00")));
    assert_eq!(tool(&app, TASKS, json!({}))["tasks"][0]["time"]["end_at"], local("2026-12-31", "18:00"));
    let clock = edit(with("start_clock", json!({})));
    assert_eq!(clock["time"]["end_at"], local("2026-12-30", "09:30"));
    assert!(refuse(&app, EDIT_TASK, with("set_time", json!({ "due_time": "18:00" }))).contains("`due`"));
    assert!(refuse(&app, EDIT_TASK, with("set_time", json!({ "due": "2026-12-01" }))).contains("passed"));
    assert!(refuse(&app, EDIT_TASK, json!({ "action": "start_clock", "course": "c03", "unit": "task" })).contains("set_time"));

    let failing = App::test("ko");
    answers(&failing, |_| Err("down".into()));
    let sub = tool(&failing, EDIT_TASK, with("submit", json!({ "text": "답" })))["submission"].clone();
    settle(&failing);
    assert!(refuse(&failing, EDIT_TASK, json!({ "action": "grade_by_goals", "submission": sub, "marks": ["yes"] })).contains("5 goals"));
    assert_eq!(tool(&failing, EDIT_TASK, json!({ "action": "grade_by_goals", "submission": sub, "marks": ["yes", "yes", "yes", "some", "no"] }))["score"], 70);
}

#[test]
fn the_words_of_a_file_are_read() {
    let app = with_model("ko");
    let file = call(&app, "file.put", json!({ "name": "답.txt", "use": "task", "data": data64_of("파일에 쓴 답") }))["id"].clone();
    let sub = call(&app, "task.send", json!({ "course": "c02", "unit": "task", "kind": "file", "file": file }))["id"].clone();
    assert_eq!(tool(&app, TASKS, json!({ "submission": sub }))["file"]["text"], "파일에 쓴 답");
}

#[test]
fn practices_go_on_by_tools() {
    let app = with_model("ko");
    let edit = |args: Value| {
        let v = tool(&app, EDIT_SESSION, args);
        settle(&app);
        v["session"].clone()
    };
    let talk = edit(json!({ "action": "start_task", "course": "c02", "unit": "task", "goals": ["하나만"] }));
    assert!(refuse(&app, EDIT_SESSION, json!({ "action": "change", "session": talk, "title": "x" })).contains("restart"));
    edit(json!({ "action": "say", "session": talk, "text": "죄송해요" }));
    edit(json!({ "action": "end", "session": talk }));
    assert_eq!((&session(&app, &talk)["goals"], &session(&app, &talk)["state"]), (&json!(["하나만"]), &json!("done")));
    assert!(refuse(&app, EDIT_SESSION, json!({ "action": "grade_by_goals", "session": talk, "marks": ["yes"] })).contains("without a result"));
    let again = edit(json!({ "action": "restart", "session": talk, "goals": ["가", "나"] }));
    assert_eq!((&session(&app, &again)["goals"], &session(&app, &again)["state"], &session(&app, &talk)["goals"]), (&json!(["가", "나"]), &json!("live"), &json!(["하나만"])));

    let role = edit(json!({ "action": "start", "kind": "role", "topic": "일정" }));
    edit(json!({ "action": "change", "session": role, "title": "새 제목" }));
    assert_eq!((&session(&app, &role)["title"], &session(&app, &role)["state"]), (&json!("새 제목"), &json!("ready")));
    edit(json!({ "action": "begin", "session": role, "me": "신입" }));
    assert_eq!((&session(&app, &role)["me"], &session(&app, &role)["state"]), (&json!("신입"), &json!("live")));

    let drill = edit(json!({ "action": "start", "kind": "drill", "topic": "표" }));
    assert!(refuse(&app, EDIT_SESSION, json!({ "action": "next_question", "session": drill })).contains("not answered"));
    let told = tool(&app, EDIT_SESSION, json!({ "action": "answer_question", "session": drill, "option": "1" }));
    assert!(hidden(&told.to_string()));
    settle(&app);
    assert!(refuse(&app, EDIT_SESSION, json!({ "action": "answer_question", "session": drill, "option": "1" })).contains("next_question"));
    edit(json!({ "action": "next_question", "session": drill }));
    assert_eq!(session(&app, &drill)["drill"]["question"]["picked"], json!(null));

    let story = edit(json!({ "action": "start", "kind": "story", "topic": "표" }));
    assert!(refuse(&app, EDIT_SESSION, json!({ "action": "choose", "session": story, "option": "4" })).contains("1, 2 or 3"));
    edit(json!({ "action": "choose", "session": story, "option": "2" }));
    assert_eq!(session(&app, &story)["story"]["scenes"][0]["picked"], 1);
    assert!(refuse(&app, EDIT_SESSION, json!({ "action": "restart", "session": story, "title": "x" })).contains("Only a talk"));
    for (action, why) in [("retry", "Nothing failed"), ("stop", "not working")] {
        assert!(refuse(&app, EDIT_SESSION, json!({ "action": action, "session": story })).contains(why));
    }
    refuse(&app, EDIT_SESSION, json!({ "action": "say", "session": 999, "text": "x" }));

    answers(&app, |_| Err("down".into()));
    edit(json!({ "action": "say", "session": again, "text": "네" }));
    answers(&app, |p| Ok(good(p)));
    edit(json!({ "action": "retry", "session": again }));
    assert_eq!(list(&session(&app, &again)["msgs"]).last().unwrap()["who"], "ai");
    answers(&app, |_| Err("down".into()));
    edit(json!({ "action": "end", "session": again }));
    edit(json!({ "action": "grade_by_goals", "session": again, "marks": ["yes", "some"] }));
    assert_eq!((&session(&app, &again)["result"]["score"], &session(&app, &again)["result"]["by"]), (&json!(75), &json!("me")));
}

#[test]
fn the_model_is_stopped_by_a_tool() {
    let app = App::test("ko");
    let (asked, answer) = held(&app);
    let id = tool(&app, EDIT_SESSION, json!({ "action": "start", "kind": "role", "topic": "일정" }))["session"].clone();
    asked.recv_timeout(SEEN).unwrap();
    assert!(refuse(&app, EDIT_SESSION, json!({ "action": "restart", "session": id })).contains("retry"));
    tool(&app, EDIT_SESSION, json!({ "action": "stop", "session": id }));
    assert_eq!(session(&app, &id)["state"], "failed");
    answer.send(Err("late".into())).unwrap();
    let here = json!({ "course": "c02", "unit": "read" });
    let to_helper = |action: &str| json!({ "action": action, "course": here["course"], "unit": here["unit"] });
    let mut ask = to_helper("ask");
    ask["kind"] = json!("short");
    tool(&app, EDIT_HELPER, ask);
    asked.recv_timeout(SEEN).unwrap();
    assert_eq!(tool(&app, HELPER, here.clone())["busy"], true);
    tool(&app, EDIT_HELPER, to_helper("stop"));
    assert_eq!(tool(&app, HELPER, here)["busy"], false);
    answer.send(Err("late".into())).unwrap();
}

#[test]
fn a_course_is_written_answered_and_written_again() {
    let app = with_model("ko");
    let first = tool(&app, EDIT_SETTINGS, json!({ "action": "set_writing", "way": "custom", "prefs": { "level": "high", "job": "영업" } }));
    assert_eq!((&first["was"]["way"], &first["now"]["prefs"]), (&json!("brief"), &json!({ "level": "high", "job": "영업" })));
    tool(&app, EDIT_SETTINGS, json!({ "action": "set_writing", "prefs": { "level": "mid" } }));
    assert_eq!(tool(&app, SETTINGS, json!({})), json!({ "way": "custom", "prefs": { "level": "mid", "job": "영업" } }));
    assert_eq!(call(&app, "state", json!({}))["ui"]["learn_way"], "custom");
    let made = tool(&app, EDIT_COURSE, json!({ "action": "make", "topic": "거절", "source": "거절은 짧게 해요" }));
    let key = made["course"].clone();
    settle(&app);
    let wish = tool(&app, COURSES, json!({ "course": key }))["wish"].clone();
    assert_eq!((&wish["way"], &wish["prefs"]["job"], &wish["source"]), (&json!("custom"), &json!("영업"), &json!("source.txt")));
    assert_eq!(tool(&app, EDIT_COURSE, json!({ "action": "complete_unit", "course": key, "unit": "ch1" }))["next"], "ch2");
    assert!(refuse(&app, EDIT_COURSE, json!({ "action": "write_missing", "course": key })).contains("Nothing is missing"));
    assert!(refuse(&app, EDIT_COURSE, json!({ "action": "rewrite_part", "course": "c02", "part": "1" })).contains("came with the plugin"));

    assert!(refuse(&app, EDIT_TEST, json!({ "action": "start", "course": key })).contains("answer_quiz"));
    let restart = json!({ "action": "restart_quiz", "course": key });
    assert!(tools::card(&app, EDIT_TEST, &restart, "ko").unwrap_err().1.contains("No question"));
    let ok = tool(&app, EDIT_TEST, json!({ "action": "answer_quiz", "course": key, "n": 0, "option": "1" }));
    assert!(ok["ok"].is_boolean() && hidden(&tool(&app, TESTS, json!({ "course": key })).to_string()));
    let card = tools::card(&app, EDIT_TEST, &restart, "ko").unwrap();
    assert_eq!(card["rows"][1]["value"], "1/6");
    tool(&app, EDIT_TEST, json!({ "action": "answer_quiz", "course": key, "n": 1, "option": "1" }));
    assert!(tools::call(&app, EDIT_TEST, &restart, Some(&card["stamp"]), false).unwrap_err().1.contains("new card"));
    approve(&app, EDIT_TEST, &restart).unwrap();
    assert!(list(&tool(&app, TESTS, json!({ "course": key }))["items"]).iter().all(|q| q["picked"].is_null()));

    let part = json!({ "action": "rewrite_part", "course": key, "part": "1" });
    approve(&app, EDIT_COURSE, &part).unwrap();
    settle(&app);
    assert_eq!(tool(&app, UNIT, json!({ "course": key, "unit": "ch1" }))["state"], "ready");
}

#[test]
fn the_helper_answers_and_is_answered() {
    let app = with_model("ko");
    let edit = |action: &str, more: Value| {
        let mut v = json!({ "action": action, "course": "c02", "unit": "read" });
        more.as_object().unwrap().iter().for_each(|(k, x)| v[k] = x.clone());
        v
    };
    let read = || tool(&app, HELPER, json!({ "course": "c02", "unit": "read" }));
    assert!(refuse(&app, EDIT_HELPER, edit("ask", json!({}))).contains("`text`"));
    assert!(refuse(&app, EDIT_HELPER, json!({ "action": "ask", "course": "c02", "unit": "test", "kind": "short" })).contains("nothing to help"));
    tool(&app, EDIT_HELPER, edit("ask", json!({ "text": "왜요?" })));
    settle(&app);
    tool(&app, EDIT_HELPER, edit("ask", json!({ "kind": "quiz" })));
    settle(&app);
    let said = read();
    assert_eq!((list(&said["msgs"]).len(), &said["msgs"][3]["n"], &said["msgs"][3]["q"]["many"]), (4, &json!(3), &json!(true)));
    assert_eq!(tool(&app, EDIT_HELPER, edit("answer", json!({ "n": 3, "picked": ["1"] })))["ok"], false);
    assert!(hidden(&read().to_string()));
    let clear = edit("clear", json!({}));
    assert!(refuse(&app, EDIT_HELPER, clear.clone()).contains("approval"));
    approve(&app, EDIT_HELPER, &clear).unwrap();
    assert!(list(&read()["msgs"]).is_empty());
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = with_model("ko");
    tool(&app, SAMPLE, json!({ "action": "load" }));
    let gone = |name: &str, args: &Value, change: &dyn Fn()| {
        assert!(refuse(&app, name, args.clone()).contains("approval"));
        let card = tools::card(&app, name, args, "ko").unwrap();
        change();
        assert!(tools::call(&app, name, args, Some(&card["stamp"]), false).unwrap_err().1.contains("new card"), "{args}");
        approve(&app, name, args).unwrap();
        card
    };
    let answer = json!({ "course": "m1", "unit": "task", "kind": "text", "text": "답" });
    let card = gone(EDIT_COURSE, &json!({ "action": "delete", "course": "m1" }), &|| {
        call(&app, "task.send", answer.clone());
    });
    assert_eq!((&card["title"], &card["rows"][1]["value"]), (&json!("만든 과정 지우기"), &json!("0")));
    assert!(tools::card(&app, EDIT_COURSE, &json!({ "action": "delete", "course": "c02" }), "ko").unwrap_err().1.contains("leave"));

    let sub = unit(&app, "c02", "task")["subs"][0]["id"].clone();
    let change = json!({ "action": "replace_grade", "submission": sub, "pass": false, "score": 20 });
    assert!(tools::card(&app, EDIT_TASK, &change, "ko").is_err());
    let grade = |score: i64| call(&app, "task.grade", json!({ "id": sub, "score": score, "comment": "", "pass": true }));
    grade(80);
    let card = gone(EDIT_TASK, &change, &|| {
        grade(85);
    });
    assert_eq!((&card["rows"][1]["value"], &card["rows"][2]["value"]), (&json!("80 · 통과"), &json!("20 · 통과 못함")));
    assert_eq!(unit(&app, "c02", "task")["subs"][0]["score"], 20);

    let rows = call(&app, "sessions", json!({}))["rows"].clone();
    let drill = list(&rows).iter().find(|r| r["kind"] == "drill").unwrap()["id"].clone();
    let ids: Vec<Value> = list(&rows).iter().map(|r| r["id"].clone()).collect();
    gone(EDIT_SESSION, &json!({ "action": "delete", "sessions": ids }), &|| {
        tool(&app, EDIT_SESSION, json!({ "action": "answer_question", "session": drill, "option": "1" }));
    });
    assert_eq!(call(&app, "sessions", json!({}))["total"], 0);
    let clear = json!({ "action": "clear" });
    approve(&app, SAMPLE, &clear).unwrap();
    assert!(tools::card(&app, SAMPLE, &clear, "en").unwrap_err().1.contains("no sample"));
}

#[test]
fn offers_everything_but_cards_and_the_model_outside_the_app() {
    let app = App::test("en");
    let server = Server(app.clone());
    let list = tools::list(true);
    assert!(list.iter().all(|t| t["ask"].is_null() && t["covers"].is_null()));
    let actions = |name: &str| list.iter().find(|t| t["name"] == name).map(|t| t["inputSchema"]["properties"]["action"]["enum"].clone());
    assert_eq!(actions(EDIT_COURSE), Some(json!(["enroll", "leave", "favorite", "set_order", "complete_unit"])));
    assert_eq!((actions(EDIT_HELPER), actions(SAMPLE)), (Some(json!(["answer"])), Some(json!(["load"]))));
    let run = |name: &str, args: Value| server.call(name, &args);
    for (name, args, why) in [
        (EDIT_COURSE, json!({ "action": "make", "topic": "x" }), "app's model"),
        (EDIT_SESSION, json!({ "action": "start", "kind": "role", "topic": "x" }), "app's model"),
        (SAMPLE, json!({ "action": "clear" }), "approve"),
        ("ai_practice_nothing", json!({}), "unknown tool"),
    ] {
        let out = run(name, args);
        assert!(out["isError"] == true && out["content"][0]["text"].as_str().unwrap().contains(why), "{out}");
    }
    let sent = run(EDIT_TASK, json!({ "action": "submit", "course": "c02", "unit": "task", "text": "Sorry" }));
    assert!(sent["isError"].is_null(), "{sent}");
    assert_eq!(unit(&app, "c02", "task")["subs"][0]["error"], true);
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
}

#[test]
fn every_part_of_the_screen_and_the_storage_is_declared() {
    let (told, all) = (tools::contract(), tools::list(false));
    let methods: Vec<&str> = CALLS.iter().map(|c| c.0).collect();
    let covered: Vec<&str> = all.iter().flat_map(|t| list(&t["covers"])).map(|m| m.as_str().unwrap()).collect();
    for m in &methods {
        assert!(covered.contains(m) != told["left_out"][m].is_string(), "{m} is either covered or left out");
    }
    assert!(covered.iter().copied().chain(told["left_out"].as_object().unwrap().keys().map(String::as_str)).all(|m| methods.contains(&m)));
    assert_eq!(told["asks"], json!(["made.retry", "made.delete", "task.regrade", "quiz.again", "session.delete", "helper.clear", "sample.clear"]));
    let app = App::test("ko");
    let tables = db::all(&app.db().unwrap(), "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name", [], |r| r.get::<_, String>(0)).unwrap();
    let mut named: Vec<&String> = told["data"].as_object().unwrap().keys().collect();
    named.sort();
    assert_eq!(named, tables.iter().collect::<Vec<_>>());
    for t in &all {
        for (name, about) in t["inputSchema"]["properties"].as_object().unwrap() {
            assert!(!about["type"].is_null() && (name == "action" || about["description"].is_string()), "{} {name}", t["name"]);
        }
    }
}

#[test]
fn says_what_does_not_fit_instead_of_leaving_it_out() {
    let app = App::test("ko");
    at(&app, local("2026-12-30", "09:00"));
    tool(&app, SAMPLE, json!({ "action": "load" }));
    let before = call(&app, "state", json!({}));
    let task = |more: Value| {
        let mut v = json!({ "action": "set_time", "course": "c02", "unit": "task" });
        more.as_object().unwrap().iter().for_each(|(k, x)| v[k] = x.clone());
        v
    };
    for (name, args, why) in [
        (COURSES, json!({ "category": "mail" }), "does not take `category`"),
        (COURSES, json!({ "course": "c02", "mine": true }), "does not go with `mine`"),
        (COURSES, json!({ "cats": ["mail", "post"] }), "each of `cats` must be one of"),
        (COURSES, json!({ "mine": "false" }), "true or false"),
        (SETTINGS, json!({ "way": "deep" }), "It takes: nothing"),
        (UNIT, json!({ "course": "c02" }), "needs `unit`"),
        (UNIT, json!({ "course": "c02", "unit": "test" }), TESTS),
        (UNIT, json!({ "course": "c02", "unit": "task" }), TASKS),
        (TASKS, json!({ "course": "c02" }), "both"),
        (TASKS, json!({ "course": "c02", "unit": "read" }), "no task"),
        (SESSIONS, json!({ "session": "1" }), "a whole number"),
        (SESSIONS, json!({ "offset": -1 }), "from 0"),
        (EDIT_COURSE, json!({ "action": "enrol", "course": "c02" }), "must be one of: enroll"),
        (EDIT_COURSE, json!({ "action": "enroll", "course": "c02", "unit": "read" }), "does not take `unit`"),
        (EDIT_COURSE, json!({ "action": "make", "topic": "x", "way": "custom", "prefs": { "levels": "high" } }), "does not take `levels`"),
        (EDIT_COURSE, json!({ "action": "make", "topic": "x", "way": "custom", "prefs": { "level": 3 } }), "`level` must be a text"),
        (EDIT_COURSE, json!({ "action": "make", "topic": "x", "way": "deep", "prefs": { "level": "high" } }), "only with"),
        (EDIT_COURSE, json!({ "action": "set_order", "course": "m1", "on": true }), "no order"),
        (EDIT_TASK, task(json!({ "limit": "30" })), "a whole number"),
        (EDIT_TASK, task(json!({ "limit": 601 })), "from 1 to 600"),
        (EDIT_TASK, task(json!({ "due": "2027-02-30" })), "real day"),
        (EDIT_TASK, task(json!({ "due": "2027-02-03", "due_time": "9:00" })), "HH:MM"),
        (EDIT_TASK, json!({ "action": "grade", "submission": 1, "pass": true, "score": 101 }), "from 0 to 100"),
        (EDIT_TASK, json!({ "action": "grade_by_goals", "submission": 1, "marks": ["maybe"] }), "one of: yes"),
        (EDIT_TEST, json!({ "action": "answer", "course": "c02", "answer": 1 }), "a text or a list or an object"),
        (EDIT_TEST, json!({ "action": "answer_quiz", "course": "m1", "n": 6, "option": "1" }), "from 0 to 5"),
        (EDIT_SESSION, json!({ "action": "delete", "sessions": [] }), "a list of 1 to 50"),
        (EDIT_SESSION, json!({ "action": "delete", "sessions": ["1"] }), "each of `sessions`"),
        (EDIT_SESSION, json!({ "action": "say", "session": 1 }), "needs `text`"),
        (EDIT_SESSION, json!({ "action": "say", "session": 1, "text": "가".repeat(2001) }), "at most 2000"),
        (EDIT_SETTINGS, json!({ "action": "set_writing" }), "or both"),
    ] {
        let said = refuse(&app, name, args.clone());
        assert!(said.contains(why), "{args}: {said}");
    }
    assert_eq!(call(&app, "state", json!({})), before);
}

#[test]
fn a_widget_does_not_count_as_looking() {
    let app = App::test("ko");
    call(&app, "state", json!({ "widget": true }));
    call(&app, "rev", json!({ "widget": true }));
    let seen = lock(&app.seen).clone();
    assert_eq!((seen.state, seen.asked), (0, 0));
    call(&app, "rev", json!({}));
    assert!(lock(&app.seen).asked > 0);
}
