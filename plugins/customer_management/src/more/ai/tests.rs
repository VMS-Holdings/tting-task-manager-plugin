use super::*;
use crate::more::tests::{act, add, app, at, go, model, on};
use std::sync::Arc;

/// A deal with a call and an open task.
fn deal(app: &App) -> (i64, i64, i64) {
    go(app, "settings.save", json!({ "me": "이서준" }));
    let person = add(app, "contact", json!({ "last": "오", "first": "유진" }), json!([]));
    let id = add(app, "deal", json!({ "name": "새벽물류 설치", "amount": 32_000_000, "close": "2026-12-31" }), json!([person]));
    let call = act(app, json!({ "type": "call", "body": "설치비 더해서 3,380만 원으로 다시 견적 달라고 함. 다음 주 금요일에 결정한대.", "at": on("2026-12-28", "11:00"), "outcome": "connected", "links": [id], "people": [person] }));
    let task = act(app, json!({ "type": "task", "title": "견적 다시 보내기", "due": "2027-01-04", "links": [id] }));
    (id, call, task)
}

#[test]
fn shows_the_model_only_what_it_may_know() {
    let app = app();
    let (id, call, _) = deal(&app);
    let heard = model(&app, json!({ "says": [{ "text": "견적을 기다려요.", "refs": [call] }] }));
    go(&app, "ai.summary", json!({ "id": id }));
    let input = heard.lock().unwrap().clone();
    assert_eq!((&input["today"], &input["language"]), (&json!("2026-12-30 Wednesday"), &json!("Korean")));
    assert_eq!((&input["record"]["values"]["stage"], &input["record"]["values"]["amount"]), (&json!("첫 상담"), &json!("32000000 KRW")));
    let said = input["activities"].as_array().unwrap().iter().find(|a| a["id"] == call).unwrap();
    assert_eq!((&said["day"], &said["with"]), (&json!("2026-12-28 Monday"), &json!(["오유진"])));
}

#[test]
fn sends_30_activities_and_12000_characters_at_most() {
    let app = app();
    let id = add(&app, "company", json!({ "name": "새벽물류" }), json!([]));
    for i in 0..40 {
        act(&app, json!({ "type": "note", "body": "가".repeat(500), "at": at("09:00") - i * 60_000, "links": [id] }));
    }
    let story = story(&app, &json!(id), None).unwrap();
    let input = story.input();
    let texts: usize = input["activities"].as_array().unwrap().iter().filter_map(|a| a["text"].as_str()).map(|t| t.chars().count()).sum();
    assert_eq!((input["activities"].as_array().unwrap().len(), texts, story.total), (30, 12_000, 40));
}

#[test]
fn drops_sentences_nothing_bears_out() {
    let app = app();
    let (id, call, task) = deal(&app);
    model(&app, json!({ "says": [{ "text": "견적을 다시 달라고 했어요.", "refs": [call, task] }, { "text": "지어낸 말이에요.", "refs": [999] }, { "text": "근거가 없어요.", "refs": [] }] }));
    let got = go(&app, "ai.summary", json!({ "id": id }));
    assert_eq!((&got["by"], &got["stale"], &got["says"]), (&json!("model"), &json!(false), &json!([{ "text": "견적을 다시 달라고 했어요.", "refs": [call, task] }])));
    let kept = || go(&app, "record", json!({ "id": id }))["summary"].clone();
    assert_eq!((&kept()["says"], &kept()["stale"]), (&got["says"], &json!(false)));
    act(&app, json!({ "type": "note", "body": "새 소식", "links": [id] }));
    assert_eq!(kept()["stale"], true);
}

#[test]
fn an_activity_written_while_the_model_reads_makes_the_answer_old() {
    let app = app();
    let (id, call, _) = deal(&app);
    let weak = Arc::downgrade(&app);
    let now = cx::NOW.get();
    app.host.stand_in(move |_, _| {
        cx::NOW.set(now);
        act(&weak.upgrade().unwrap(), json!({ "type": "note", "body": "그사이", "links": [id] }));
        Ok(json!({ "value": { "says": [{ "text": "정리했어요.", "refs": [call] }] } }))
    });
    assert_eq!(go(&app, "ai.summary", json!({ "id": id }))["stale"], true);
}

#[test]
fn a_summary_without_the_model_says_the_facts() {
    let app = app();
    let (id, call, task) = deal(&app);
    for answer in [Value::Null, json!({ "says": [{ "text": "지어냄", "refs": [999] }] }), json!("?")] {
        model(&app, answer);
        let got = go(&app, "ai.summary", json!({ "id": id }));
        assert_eq!((&got["by"], &got["facts"]["last"]["id"], &got["facts"]["next"]["id"], &got["facts"]["n"]), (&json!("rules"), &json!(call), &json!(task), &json!(2)));
    }
    let empty = add(&app, "company", json!({ "name": "빈 곳" }), json!([]));
    app.host.stand_in(|_, _| panic!("nothing to ask about"));
    assert_eq!(go(&app, "ai.summary", json!({ "id": empty })), json!({ "none": true }));
}

#[test]
fn answers_a_question_or_finds_the_words() {
    let app = app();
    let (id, call, _) = deal(&app);
    model(&app, json!({ "says": [{ "text": "3,380만 원이에요.", "refs": [call] }] }));
    let ask = || go(&app, "ai.ask", json!({ "id": id, "q": "설치비를 더하면 얼마?" }));
    assert_eq!(ask(), json!({ "by": "model", "says": [{ "text": "3,380만 원이에요.", "refs": [call] }], "found": [] }));
    model(&app, json!({ "says": [] }));
    assert_eq!(ask(), json!({ "by": "model", "says": [], "found": [] }));
    model(&app, Value::Null);
    assert_eq!((&ask()["by"], &ask()["found"][0]["id"]), (&json!("rules"), &json!(call)));
    assert_eq!(ask::words("설치비를 언제까지 내나요? 見積書"), ["설치비", "언제", "내나요", "見積", "積書"]);
}

#[test]
fn suggests_steps_with_a_reason() {
    let app = app();
    let (id, call, _) = deal(&app);
    let step = |refs: Value, days: i64| json!({ "title": "견적 보내기", "why": "다시 달라고 했어요.", "refs": refs, "in_days": days, "task_type": "email" });
    model(&app, json!({ "steps": [step(json!([call]), 2), step(json!([77]), 1), step(json!([]), 1)] }));
    let got = go(&app, "ai.next", json!({ "id": id }));
    assert_eq!(got["steps"], json!([{ "title": "견적 보내기", "why": "다시 달라고 했어요.", "refs": [call], "due": "2027-01-01", "task_type": "email", "rule": null }]));
    assert_eq!(go(&app, "record", json!({ "id": id }))["next"]["steps"], got["steps"]);
}

#[test]
fn steps_by_rules() {
    let app = app();
    model(&app, Value::Null);
    let rules = |id: i64| {
        let got = go(&app, "ai.next", json!({ "id": id }));
        assert_eq!(got["by"], "rules");
        got["steps"].as_array().unwrap().iter().map(|s| s["rule"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    let (id, ..) = deal(&app);
    assert_eq!(rules(id), Vec::<String>::new());
    let quiet = add(&app, "deal", json!({ "name": "조용한 거래", "close": "2026-12-29" }), json!([]));
    act(&app, json!({ "type": "call", "body": "통화", "at": on("2026-12-16", "10:00"), "links": [quiet] }));
    assert_eq!(rules(quiet), ["nothing", "closed"], "14 days are not yet too long");
    cx::NOW.set(Some(on("2026-12-31", "10:00")));
    assert_eq!(rules(quiet), ["nothing", "silent", "closed"]);
    let late = act(&app, json!({ "type": "task", "title": "전화하기", "due": "2026-12-30", "links": [quiet] }));
    let got = go(&app, "ai.next", json!({ "id": quiet }));
    assert_eq!((&got["steps"][0]["title"], &got["steps"][0]["refs"], &got["steps"][0]["task_type"]), (&json!("지난 할 일부터 하기: 전화하기"), &json!([late]), &json!("call")));
}

#[test]
fn a_mail_holds_no_amount_or_day_nobody_said() {
    let app = app();
    let (id, ..) = deal(&app);
    let write = |body: &str| {
        model(&app, json!({ "subject": "견적 안내", "body": body }));
        go(&app, "ai.mail", json!({ "id": id, "about": "견적 보내기" }))
    };
    let fair = "안녕하세요, 오유진 과장님. 28일에 말씀하신 대로 33,800,000원으로 견적을 다시 보내 드립니다.\n1월 8일에 결정하신다고 들었습니다.\n이서준 드림";
    assert_eq!(write(fair)["body"], fair);
    let more = write(&format!("{fair}\n지금 계약하시면 300만 원을 빼 드립니다. 1월 3일까지 답을 주세요."));
    assert_eq!((&more["by"], &more["body"]), (&json!("model"), &json!(fair)));
    let bad = write("안녕하세요. 500만 원에 맞춰 드릴게요. 2월 20일까지 답 주시면 됩니다.");
    assert_eq!(bad["by"], "rules");
    assert_eq!(bad["body"], "오유진 님, 안녕하세요.\n\n12월 28일에 나눈 이야기 이어서 연락드립니다.\n\n편하신 때에 답장 부탁드려요. 감사합니다.\n\n이서준");
}

#[test]
fn finds_changed_values_and_reads_them_itself() {
    let app = app();
    let (id, call, _) = deal(&app);
    let row = |field: &str, value: &str, activity: i64| json!({ "field": field, "value": value, "activity": activity });
    model(&app, json!({ "rows": [
        row("amount", "3,380만 원", call), row("amount", "9,000만 원", call), row("close", "다음 주 금요일", call), row("stage", "제안", call), row("stage", "없는 단계", call),
        row("next_step", "견적 다시 보내기", call), row("descr", "500만 원 할인 약속", call), row("next_step", "근거 없음", 99),
    ] }));
    let got = go(&app, "ai.values", json!({ "id": id }));
    let rows: Vec<(&str, &Value)> = got["rows"].as_array().unwrap().iter().map(|r| (r["field"].as_str().unwrap(), &r["value"])).collect();
    let offer = store::stages(&app.db().unwrap()).unwrap().into_iter().find(|s| s.name == "제안").unwrap().id;
    // Friday of the week after December 28, the day of the call.
    assert_eq!(rows, [("amount", &json!(33_800_000)), ("close", &json!("2027-01-08")), ("stage", &json!(offer)), ("next_step", &json!("견적 다시 보내기"))]);
    assert_eq!((&got["rows"][0]["now"], &got["rows"][0]["at"]), (&json!(32_000_000), &json!(on("2026-12-28", "11:00"))));
    assert!(got["rows"][0]["value_text"].as_str().unwrap().contains("33,800,000"));
    go(&app, "ai.refuse", json!({ "id": id, "field": "amount", "activity": call }));
    go(&app, "rec.edit", json!({ "id": id, "set": { "close": "2027-01-08" } }));
    let again = go(&app, "ai.values", json!({ "id": id, "activity": call }));
    assert_eq!(again["rows"].as_array().unwrap().iter().map(|r| r["field"].as_str().unwrap()).collect::<Vec<_>>(), ["stage", "next_step"]);
    model(&app, Value::Null);
    assert_eq!(go(&app, "ai.values", json!({ "id": id })), json!({ "by": "rules", "rows": [] }));
}

#[test]
fn a_record_that_is_gone_is_an_error() {
    assert_eq!(app().call("ai.summary", &json!({ "id": 5 })).unwrap_err().1, "error.not_found");
}

#[test]
fn a_plan_counts_its_days_from_when_it_was_written() {
    let app = app();
    let (id, ..) = deal(&app);
    let visit = act(&app, json!({ "type": "meeting", "body": "다음 주 화요일 오전 10시에 방문 미팅을 잡음", "at": on("2027-01-05", "10:00"), "links": [id] }));
    let heard = model(&app, json!({ "subject": "방문 안내", "body": "1월 5일 화요일에 찾아뵙겠습니다. 편하게 말씀해 주세요.\n1월 12일 화요일에 찾아뵙겠습니다." }));
    let mail = go(&app, "ai.mail", json!({ "id": id }));
    assert_eq!(mail["body"], "1월 5일 화요일에 찾아뵙겠습니다. 편하게 말씀해 주세요.");
    let said = heard.lock().unwrap()["activities"].as_array().unwrap().iter().find(|a| a["id"] == visit).unwrap().clone();
    assert_eq!((&said["day"], &said["starts"]), (&json!("2026-12-30 Wednesday"), &json!("2027-01-05 Tuesday 10:00")));
    let step = |text: &str| json!({ "field": "next_step", "value": text, "activity": visit });
    model(&app, json!({ "rows": [step("1월 12일 오전 10시에 방문 미팅")] }));
    assert_eq!(go(&app, "ai.values", json!({ "id": id }))["rows"], json!([]));
    model(&app, json!({ "rows": [step("1월 5일 오전 10시에 방문 미팅")] }));
    assert_eq!(go(&app, "ai.values", json!({ "id": id }))["rows"][0]["value"], "1월 5일 오전 10시에 방문 미팅");
}
