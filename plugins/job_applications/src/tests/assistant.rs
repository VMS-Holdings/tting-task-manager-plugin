use super::*;
use crate::db;

const QUESTIONS: &str = "job_applications_questions";
const EVENTS: &str = "job_applications_events";
const EXPERIENCES: &str = "job_applications_experiences";

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = App::test("ko");
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    let outside = tools::list(true);
    assert!(outside.len() == 14 && outside.iter().all(|t| t["ask"].is_null() && t["covers"].is_null()));
    for (name, asking, others) in [
        (EDIT, json!(["purge"]), json!(["add", "update", "trash", "restore"])),
        (EDIT_QUESTION, json!(["delete", "drop_draft"]), json!(["add", "update", "order", "write_answer", "restore_answer", "use_draft"])),
        (EDIT_EVENT, json!(["delete"]), json!(["add", "update"])),
        (EDIT_EXPERIENCE, json!(["delete"]), json!(["add", "update", "take_careers"])),
        (SAMPLE, json!(["clear"]), json!(["load"])),
    ] {
        let of = |list: &[Value]| list.iter().find(|t| t["name"] == name).unwrap().clone();
        assert_eq!((&of(&tools::list(false))["ask"], &of(&outside)["inputSchema"]["properties"]["action"]["enum"]), (&asking, &others), "{name}");
    }
    assert_eq!(server.call(SAMPLE, &json!({ "action": "load" }))["content"][1]["text"], json!({ "added": 16 }).to_string());
    assert_eq!(server.call(SAMPLE, &json!({ "action": "clear" }))["isError"], true);
    assert_eq!(server.call("job_applications_nothing", &json!({}))["isError"], true);
    assert_eq!(state(&app)["total"], 12);
}

#[test]
fn every_part_of_the_screen_and_the_storage_is_declared() {
    let (told, list) = (tools::contract(), tools::list(false));
    let covered: Vec<&str> = list.iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    for m in METHODS {
        assert!(covered.contains(&m) != told["left_out"][m].is_string(), "{m} is either covered or left out");
    }
    assert!(covered.iter().copied().chain(told["left_out"].as_object().unwrap().keys().map(String::as_str)).all(|m| METHODS.contains(&m)));
    assert_eq!(told["asks"], json!(["trash.purge", "question.delete", "draft.drop", "event.delete", "experience.delete", "sample.clear"]));
    let names = strings(&json!(list), "name");
    let app = App::test("ko");
    let tables = db::all(&app.db().unwrap(), "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name", [], |r| r.get::<_, String>(0)).unwrap();
    let data = told["data"].as_object().unwrap();
    let mut named: Vec<&String> = data.keys().collect();
    named.sort();
    assert_eq!(named, tables.iter().collect::<Vec<_>>());
    assert!(data.values().flat_map(|d| [&d["reads"], &d["changes"]]).flat_map(|l| l.as_array().unwrap()).all(|t| names.iter().any(|n| t == n)));
}

#[test]
fn drops_nothing_it_was_given_without_a_word() {
    let app = App::test("ko");
    let (id, q) = asked(&app, "가", "답");
    let new = |more: Value| {
        let mut card = json!({ "company": "나" });
        card.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        json!({ "action": "add", "cards": [card] })
    };
    for (tool, args, says) in [
        ("job_applications_find", json!({ "text": 5 }), "`text` must be text"),
        ("job_applications_find", json!({ "stage": "won" }), "`stage` must be one of"),
        ("job_applications_find", json!({ "trash": "true" }), "`trash` must be true or false"),
        ("job_applications_find", json!({ "trash": true, "text": "가" }), "cannot be asked for together"),
        ("job_applications_read", json!({}), "needs `ids`"),
        ("job_applications_read", json!({ "ids": ["1"] }), "`ids[0]` must be a whole number"),
        ("job_applications_read", json!({ "ids": [1], "history": true }), "does not take `history`"),
        (QUESTIONS, json!({ "history": "false" }), "`history` must be true or false"),
        (QUESTIONS, json!({ "skip": -1 }), "`skip` must be 0 or more"),
        (EVENTS, json!({ "from": "어제" }), "`from` must be a real day"),
        (EVENTS, json!({ "from": "2027-01-02", "to": "2027-01-01" }), "or later"),
        (EXPERIENCES, json!({ "tags": ["협업"] }), "does not take `tags`"),
        ("job_applications_materials", json!({ "question_id": "1" }), "`question_id` must be a whole number"),
        ("job_applications_from_resume", json!({ "all": true }), "takes nothing, not `all`"),
        (EDIT, new(json!({ "salary": 1 })), "`cards[0]` does not take `salary`"),
        (EDIT, new(json!({ "rev": 1 })), "`cards[0]` does not take `rev`"),
        (EDIT, new(json!({ "memo": 5 })), "`cards[0].memo` must be text"),
        (EDIT, new(json!({ "deadline": { "day": "2027-01-01" } })), "`cards[0].deadline` does not take `day`"),
        (EDIT, new(json!({ "questions": [{ "text": "이유", "spaces": "false" }] })), "`cards[0].questions[0].spaces` must be true or false"),
        (EDIT, new(json!({ "questions": [{ "text": "이유", "limit": "700" }] })), "`cards[0].questions[0].limit` must be a whole number or null"),
        (EDIT, new(json!({ "questions": [{ "text": "이유", "answer": "답" }] })), "does not take `answer`"),
        (EDIT, new(json!({ "events": [{ "title": "면접", "date": "2027-01-05", "at": "10:00" }] })), "`cards[0].events[0]` does not take `at`"),
        (EDIT, json!({ "action": "add", "cards": [{ "company": "나" }], "allow_duplicate": "yes" }), "`allow_duplicate` must be true or false"),
        (EDIT, json!({ "action": "update", "cards": [{ "id": id.to_string(), "rev": 1, "memo": "x" }] }), "`cards[0].id` must be a whole number"),
        (EDIT, json!({ "action": "update", "cards": [{ "id": id, "rev": 1, "questions": [] }] }), "`cards[0]` does not take `questions`"),
        (EDIT, json!({ "action": "trash", "ids": [] }), "`ids` must hold 1 to 20"),
        (EDIT_QUESTION, json!({ "action": "update", "questions": [{ "id": q, "rev": 1, "limits": 5 }] }), "`questions[0]` does not take `limits`"),
        (EDIT_QUESTION, json!({ "action": "write_answer", "question_id": q, "text": ["답"], "rev": 1 }), "`text` must be text"),
        (EDIT_QUESTION, json!({ "action": "write_answer", "question_id": q, "text": "답", "rev": 1, "how": "after" }), "`how` must be one of"),
        (EDIT_EVENT, json!({ "action": "add", "card_id": id, "events": [{ "title": "면접" }] }), "`events[0]` needs `date`"),
        (EDIT_EVENT, json!({ "action": "delete", "ids": ["1"] }), "`ids[0]` must be a whole number"),
        (EDIT_EXPERIENCE, json!({ "action": "add", "experiences": [{ "title": "하나" }] }), "`experiences[0]` needs `body`"),
        (EDIT_EXPERIENCE, json!({ "action": "add", "experiences": [{ "body": "한 일", "tags": "협업" }] }), "`experiences[0].tags` must be a list"),
        (SAMPLE, json!({ "action": "load", "lang": "ko" }), "does not take `lang`"),
        (SAMPLE, json!({ "action": "clear", "all": true }), "takes nothing, not `all`"),
    ] {
        let said = refused(&app, tool, args.clone());
        assert!(said.contains(says), "{tool} {args}: {said}");
    }
    let s = state(&app);
    assert_eq!((&s["total"], &s["experiences"], &full(&app, id)["rev"]), (&json!(1), &json!([]), &json!(1)));
}

#[test]
fn a_null_empties_only_what_may_be_empty() {
    let app = App::test("ko");
    let id = add(&app, json!({ "company": "가", "role": "기획", "employment": "new", "memo": "메모", "events": [{ "title": "면접", "date": "2027-01-05", "time": "10:00", "note": "본사" }] }));
    edit(&app, EDIT, json!({ "action": "update", "cards": [{ "id": id, "rev": 1, "role": null, "employment": null, "memo": null }] }));
    let card = full(&app, id);
    assert_eq!((&card["role"], &card["employment"], &card["memo"]), (&json!("기획"), &Value::Null, &json!("메모")));
    let e = &card["events"][0];
    edit(&app, EDIT_EVENT, json!({ "action": "update", "events": [{ "id": e["id"], "rev": e["rev"], "time": null, "note": null }] }));
    let e = full(&app, id)["events"][0].clone();
    assert_eq!((&e["time"], &e["note"]), (&Value::Null, &json!("본사")));
}

#[test]
fn finds_questions_of_every_application() {
    let app = sampled();
    let all = ask(&app, QUESTIONS, json!({}));
    assert_eq!((all["questions"].as_array().unwrap().len(), &all["more"], &all["sample"]), (7, &json!(0), &json!(true)));
    let ids = |args: Value| ask(&app, QUESTIONS, args)["questions"].as_array().unwrap().iter().map(|q| q["status"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let open = ids(json!({ "status": "open" }));
    assert!(!open.is_empty() && !open.contains(&"done".to_string()) && open.len() + ids(json!({ "status": "done" })).len() == 7, "{open:?}");
    let first = sample_card(&app, "도토리숲식품");
    let q = ask(&app, QUESTIONS, json!({ "card_ids": [first["id"]], "history": true }))["questions"][0].clone();
    assert_eq!((&q["company"], &q["n"], &q["versions"], q["history"].as_array().unwrap().len(), &q["draft"]), (&json!("도토리숲식품"), &json!(1), &json!(1), 1, &Value::Null));
    assert_eq!(ask(&app, QUESTIONS, json!({ "text": "우유 요일별" }))["questions"][0]["company"], "조약돌전자");
    for n in 0..4 {
        let questions: Vec<Value> = (0..20).map(|n| json!({ "text": format!("문항 {n}") })).collect();
        add(&app, json!({ "company": format!("회사 {n}"), "questions": questions }));
    }
    let part = ask(&app, QUESTIONS, json!({ "skip": 60 }));
    assert_eq!((part["questions"].as_array().unwrap().len(), &part["more"]), (20, &json!(7)));
    call(&app, "card.trash", json!({ "ids": [first["id"]] }));
    assert_eq!(ask(&app, QUESTIONS, json!({ "ids": [q["id"]] }))["questions"], json!([]));
}

#[test]
fn finds_dates_and_experiences() {
    let app = App::test("ko");
    let events = json!([{ "title": "2차 면접", "kind": "interview", "date": "2027-02-01", "time": "10:00", "note": "본사 3층" }, { "title": "발표", "kind": "result", "date": "2026-12-01" }]);
    let (a, b) = (add(&app, json!({ "company": "가", "events": events })), add(&app, json!({ "company": "나", "stage": "final_fail", "events": [{ "title": "인적성", "kind": "test", "date": "2027-01-05" }] })));
    let titles = |args: Value| strings(&ask(&app, EVENTS, args)["events"], "title");
    assert_eq!(titles(json!({})), ["발표", "인적성", "2차 면접"]);
    assert_eq!((titles(json!({ "card_ids": [b] })), titles(json!({ "from": "2027-01-05", "to": "2027-01-05" })), titles(json!({ "kind": "result" })), titles(json!({ "text": "가 3층" })), titles(json!({ "skip": 2 }))),
        (vec!["인적성".to_string()], vec!["인적성".to_string()], vec!["발표".to_string()], vec!["2차 면접".to_string()], vec!["2차 면접".to_string()]));
    call(&app, "card.trash", json!({ "ids": [a] }));
    assert_eq!(titles(json!({})), ["인적성"]);
    let trashed = ask(&app, "job_applications_find", json!({ "trash": true }))["cards"].clone();
    assert_eq!((&trashed[0]["id"], &trashed[0]["days_left"]), (&json!(a), &json!(30)));

    let rows: Vec<Value> = (0..32).map(|n| json!({ "title": format!("일 {n}"), "body": "한 일", "tags": [if n == 3 { "숫자" } else { "협업" }] })).collect();
    edit(&app, EDIT_EXPERIENCE, json!({ "action": "add", "experiences": rows }));
    let found = ask(&app, EXPERIENCES, json!({}));
    assert_eq!((&found["experiences"][0]["title"], found["experiences"].as_array().unwrap().len(), &found["more"]), (&json!("일 0"), 30, &json!(2)), "as the screen shows them");
    assert_eq!(strings(&ask(&app, EXPERIENCES, json!({ "tag": "숫자" }))["experiences"], "title"), ["일 3"]);
    assert_eq!(strings(&ask(&app, EXPERIENCES, json!({ "text": "한 31" }))["experiences"], "title"), ["일 31"]);
}

#[test]
fn keeps_the_posting_an_application_was_read_from() {
    let app = App::test("ko");
    let ids = edit(&app, EDIT, json!({ "action": "add", "cards": [{ "company": "가" }, { "company": "나" }], "source": "가와 나를 뽑아요\n" }))["ids"].clone();
    let source = |args: Value| ask(&app, "job_applications_read", args)["cards"][0]["source"].clone();
    assert_eq!((source(json!({ "ids": [ids[1]], "source": true })), source(json!({ "ids": [ids[1]] }))), (json!("가와 나를 뽑아요"), json!("kept: ask with `source`")));
    assert!(refused(&app, EDIT, json!({ "action": "add", "cards": [{ "company": "다" }], "source": "가".repeat(15_001) })).contains("at most 15000"));
    assert_eq!(state(&app)["total"], 2);
}

#[test]
fn a_draft_beside_an_answer_is_used_or_thrown_away() {
    let app = App::test("ko");
    let (_, q) = asked(&app, "가", "쓴 답");
    assert!(refused(&app, EDIT_QUESTION, json!({ "action": "use_draft", "question_id": q, "rev": 1 })).contains("No draft"));
    assert!(tools::card(&app, EDIT_QUESTION, &json!({ "action": "drop_draft", "question_id": q }), "ko").is_err());
    put_draft(&app, q, "초안입니다");
    let seen = || ask(&app, QUESTIONS, json!({ "ids": [q] }))["questions"][0].clone();
    assert_eq!(seen()["draft"]["text"], "초안입니다");
    let drop = json!({ "action": "drop_draft", "question_id": q });
    let card = tools::card(&app, EDIT_QUESTION, &drop, "ko").unwrap();
    assert_eq!((&card["title"], strings(&card["rows"], "value")), (&json!("초안 버리기"), vec!["가".to_string(), "지원한 이유".into(), "초안입니다".into()]));
    put_draft(&app, q, "다시 쓴 초안");
    assert!(tools::call(&app, EDIT_QUESTION, &drop, Some(&card["stamp"]), false).unwrap_err().1.contains("changed after"));
    let card = tools::card(&app, EDIT_QUESTION, &drop, "ko").unwrap();
    tools::call(&app, EDIT_QUESTION, &drop, Some(&card["stamp"]), false).unwrap();
    assert_eq!((&seen()["draft"], &seen()["answer"]), (&Value::Null, &json!("쓴 답")));
    put_draft(&app, q, "초안입니다");
    assert_eq!(edit(&app, EDIT_QUESTION, json!({ "action": "use_draft", "question_id": q, "rev": 7 }))["changed"], false);
    edit(&app, EDIT_QUESTION, json!({ "action": "use_draft", "question_id": q, "rev": seen()["rev"], "how": "append" }));
    assert_eq!((&seen()["answer"], &seen()["draft"], &seen()["versions"]), (&json!("쓴 답\n\n초안입니다"), &Value::Null, &json!(1)));
}

#[test]
fn a_widget_names_companies_only_when_asked_to() {
    let app = App::test("ko");
    let names = || (state(&app)["names"].clone(), call(&app, "rev", json!({}))["names"].clone());
    assert_eq!(names(), (json!(false), json!(false)));
    app.handle("config_changed", &json!({ "config": { "widget_company": true } })).unwrap();
    assert_eq!(names(), (json!(true), json!(true)));
}
