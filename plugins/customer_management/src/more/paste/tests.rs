use super::*;
use crate::more::tests::{act, add, app, at, count, go, model, on};

const TEXT: &str = "새벽물류 오유진 과장이랑 통화함. 설치비 180만 원 더해서 3,380만 원으로 다시 견적 달라고 함. 1월 8일 오전에 결정한대. 다음 주 월요일까지 새 견적 보내기로.";

fn blank(v: Value, keys: &[&str]) -> Value {
    let mut v = v;
    for k in keys {
        if v[*k].is_null() {
            v[*k] = json!("");
        }
    }
    v
}
fn firm(v: Value) -> Value {
    blank(v, &["ref", "name", "domain", "phone", "industry", "city"])
}
fn person(v: Value) -> Value {
    blank(v, &["ref", "last", "first", "email", "phone", "job", "company"])
}
fn answer() -> Value {
    json!({
        "companies": [firm(json!({ "ref": "b1", "name": "새벽물류", "city": "부산" }))],
        "contacts": [person(json!({ "ref": "c1", "last": "오", "first": "유진", "job": "과장", "company": "b1", "phone": "010-9999-9999" }))],
        "deals": [{ "ref": "d1", "known_id": 0, "name": "새벽물류 설치", "stage": "", "amount": "3,380만 원", "close": "1월 8일 오전", "next_step": "새 견적 보내기", "company": "b1", "contacts": ["c1"] }],
        "activities": [{ "type": "call", "text": "설치비 180만 원 더해서 3,380만 원으로 다시 견적 달라고 함.", "when": "", "planned": false, "outcome": "connected", "direction": "", "channel": "", "about": ["b1", "c1", "d1"] }],
        "tasks": [{ "title": "새 견적 보내기", "when": "다음 주 월요일까지", "task_type": "email", "about": ["d1"] }],
    })
}
fn paste(app: &App, text: &str) -> Value {
    go(app, "ai.paste", json!({ "text": text }))
}
fn of<'a>(got: &'a Value, what: &str) -> Vec<&'a Value> {
    got["items"].as_array().unwrap().iter().filter(|x| x["what"] == what).collect()
}

#[test]
fn makes_cards_of_a_talk() {
    let app = app();
    let heard = model(&app, answer());
    let got = paste(&app, TEXT);
    assert_eq!(got["by"], "model");
    assert_eq!(heard.lock().unwrap()["today"], "2026-12-30 Wednesday");
    let first = store::stages(&app.db().unwrap()).unwrap()[0].id;
    assert_eq!((&of(&got, "company")[0]["op"], &of(&got, "company")[0]["v"]), (&json!("new"), &json!({ "name": "새벽물류" })), "a city the text does not have is dropped");
    assert_eq!((&of(&got, "contact")[0]["v"], &of(&got, "contact")[0]["name"], &of(&got, "contact")[0]["links"]), (&json!({ "last": "오", "first": "유진", "job": "과장" }), &json!("오유진"), &json!(["b1"])));
    assert_eq!(of(&got, "deal")[0]["v"], json!({ "name": "새벽물류 설치", "stage": first, "amount": 33_800_000, "close": "2027-01-08", "next_step": "새 견적 보내기" }));
    let call = of(&got, "activity")[0];
    assert_eq!((&call["v"]["at"], &call["v"]["outcome"], &call["links"], &call["check"]), (&json!(at("10:00")), &json!("connected"), &json!(["b1", "c1", "d1"]), &json!([])));
    assert_eq!(of(&got, "task")[0]["v"], json!({ "title": "새 견적 보내기", "due": "2027-01-04", "due_time": null, "task_type": "email" }));
    let saved = go(&app, "paste.save", json!({ "items": got["items"] }));
    assert_eq!((&saved["n"], saved["ids"].as_array().unwrap().len()), (&json!(5), 5), "{saved}");
    let deal = go(&app, "record", json!({ "id": saved["ids"][0] }));
    assert_eq!((&deal["rec"]["name"], &deal["ties"]["company"][0]["name"], &deal["ties"]["contact"][0]["name"], &deal["total"]), (&json!("새벽물류 설치"), &json!("새벽물류"), &json!("오유진"), &json!(2)));
    go(&app, "undo", json!({ "batch": saved["batch"] }));
    assert_eq!((count(&app, "SELECT count(*) FROM records"), count(&app, "SELECT count(*) FROM activities")), (0, 0), "one undo takes all of it back");
}

#[test]
fn ties_to_the_records_that_are_there() {
    let app = app();
    let company = add(&app, "company", json!({ "name": "(주)새벽물류" }), json!([]));
    let contact = add(&app, "contact", json!({ "last": "오", "first": "유진", "job": "대리" }), json!([company]));
    let deal = add(&app, "deal", json!({ "name": "지게차", "amount": 32_000_000 }), json!([company]));
    let mut said = answer();
    said["deals"][0]["known_id"] = json!(deal);
    let heard = model(&app, said);
    let got = paste(&app, TEXT);
    assert_eq!(heard.lock().unwrap()["known"]["deals"][0]["known_id"], deal);
    assert_eq!((&of(&got, "company")[0]["op"], &of(&got, "company")[0]["id"]), (&json!("tie"), &json!(company)));
    let person = of(&got, "contact")[0];
    assert_eq!((&person["op"], &person["id"], &person["v"], &person["was"]), (&json!("edit"), &json!(contact), &json!({ "job": "과장" }), &json!({ "job": "대리" })));
    let sold = of(&got, "deal");
    assert_eq!((sold.len(), &sold[0]["was"]["amount"], &sold[0]["v"]["name"]), (1, &json!(32_000_000), &Value::Null));
    let saved = go(&app, "paste.save", json!({ "items": got["items"] }));
    assert_eq!(saved["n"], 4, "{saved}");
    let rec = go(&app, "record", json!({ "id": deal }));
    assert_eq!((&rec["rec"]["v"]["amount"], rec["ties"]["contact"].as_array().unwrap().len()), (&json!(33_800_000), 1));
    assert_eq!(go(&app, "history", json!({ "id": contact, "field": "job" }))["rows"][0]["how"], "ai");
}

#[test]
fn offers_a_choice_between_those_alike() {
    let app = app();
    let ids = [0, 1].map(|_| add(&app, "contact", json!({ "last": "오", "first": "유진" }), json!([])));
    model(&app, answer());
    let got = paste(&app, TEXT);
    let person = of(&got, "contact")[0];
    assert_eq!((&person["op"], &person["id"]), (&json!("new"), &Value::Null));
    assert_eq!(person["choices"].as_array().unwrap().iter().map(|c| c["id"].as_i64().unwrap()).collect::<Vec<_>>(), ids);
}

#[test]
fn asks_to_look_at_a_day_that_does_not_exist() {
    let app = app();
    let mut said = answer();
    said["deals"][0]["close"] = json!("2월 30일");
    said["tasks"][0]["when"] = json!("2월 30일");
    said["activities"] = json!([{ "type": "meeting", "text": "만나기로", "when": "1월 5일 2시부터 2시간", "planned": true, "outcome": "", "direction": "", "channel": "", "about": [] },
        { "type": "message", "text": "새벽 문자, 500만 원 깎아 주기로", "when": "어제", "planned": false, "outcome": "", "direction": "in", "channel": "text", "about": [] }]);
    model(&app, said);
    let text = format!("{TEXT} 2월 30일. 1월 5일 2시부터 2시간 만나기로. 어제 문자 옴.");
    let got = paste(&app, &text);
    assert_eq!((&of(&got, "deal")[0]["v"]["close"], &of(&got, "deal")[0]["check"]), (&Value::Null, &json!(["close"])));
    assert_eq!((&of(&got, "task")[0]["v"]["due"], &of(&got, "task")[0]["check"]), (&Value::Null, &json!(["due"])));
    let meeting = &of(&got, "activity")[0]["v"];
    assert_eq!((&meeting["at"], &meeting["end_at"], &meeting["outcome"]), (&json!(on("2027-01-05", "14:00")), &json!(on("2027-01-05", "16:00")), &json!("scheduled")));
    let message = &of(&got, "activity")[1]["v"];
    assert_eq!((&message["at"], &message["body"], &message["channel"]), (&json!(on("2026-12-29", "09:00")), &json!(text), &json!("text")), "an amount nobody wrote is not kept");
}

#[test]
fn opened_from_a_record_the_text_is_about_it() {
    let app = app();
    let company = add(&app, "company", json!({ "name": "바람상회" }), json!([]));
    let deal = add(&app, "deal", json!({ "name": "점검" }), json!([company]));
    let mut said = answer();
    for k in ["companies", "contacts", "deals", "tasks"] {
        said[k] = json!([]);
    }
    said["activities"][0]["about"] = json!([]);
    let heard = model(&app, said);
    let got = go(&app, "ai.paste", json!({ "text": TEXT, "record": deal }));
    assert_eq!(heard.lock().unwrap()["about"], json!({ "kind": "deal", "name": "점검" }));
    assert_eq!((&of(&got, "deal")[0]["ref"], &of(&got, "deal")[0]["op"], &of(&got, "company")[0]["id"]), (&json!("r"), &json!("tie"), &json!(company)));
    assert_eq!(of(&got, "activity")[0]["links"].as_array().unwrap().len(), 2);
}

#[test]
fn rules_find_the_records_and_keep_the_text() {
    let app = app();
    let company = add(&app, "company", json!({ "name": "새벽물류" }), json!([]));
    let contact = add(&app, "contact", json!({ "first": "Ann", "email": "ann@a.example" }), json!([]));
    let phone = add(&app, "contact", json!({ "first": "하늘", "phone": "010-0000-1234" }), json!([]));
    model(&app, Value::Null);
    let text = "어제 새벽물류와 통화. ANN@a.example, +82 10 0000 1234\n1월 5일에 다시 전화하기로. 내일 견적 메일 보내기";
    let got = paste(&app, text);
    assert_eq!(got["by"], "rules");
    let ids: Vec<&Value> = ["company", "contact"].iter().flat_map(|k| of(&got, k)).map(|x| &x["id"]).collect();
    assert_eq!(ids, [&json!(company), &json!(contact), &json!(phone)]);
    let note = of(&got, "activity")[0];
    assert_eq!((&note["v"]["type"], &note["v"]["body"], &note["v"]["at"], note["links"].as_array().unwrap().len()), (&json!("note"), &json!(text), &json!(on("2026-12-29", "09:00")), 3));
    let tasks = of(&got, "task");
    assert_eq!((tasks.len(), &tasks[0]["v"]["due"], &tasks[0]["v"]["task_type"]), (1, &json!("2026-12-31"), &json!("email")), "1월 5일 could be the last one or the next");
    assert_eq!(go(&app, "paste.save", json!({ "items": got["items"] }))["n"], 2);
    model(&app, json!({ "companies": "?" }));
    assert_eq!(paste(&app, text)["by"], "rules");
}

#[test]
fn saves_all_or_nothing() {
    let app = app();
    add(&app, "contact", json!({ "first": "하늘", "email": "sky@a.example" }), json!([]));
    let item = |r: &str, what: &str, v: Value| json!({ "ref": r, "what": what, "op": "new", "id": null, "v": v, "was": {}, "links": [] });
    let was = count(&app, "SELECT count(*) FROM records");
    let save = |items: Value| go(&app, "paste.save", json!({ "items": items }));
    let dup = save(json!([item("b1", "company", json!({ "name": "새벽물류" })), item("c1", "contact", json!({ "email": "sky@a.example" }))]));
    assert_eq!((&dup["ref"], &dup["dup"]["name"]), (&json!("c1"), &json!("하늘")));
    let lost = store::stages(&app.db().unwrap()).unwrap().into_iter().find(|s| s.kind == "lost").unwrap().id;
    let missing = save(json!([item("b1", "company", json!({ "name": "새벽물류" })), item("d1", "deal", json!({ "name": "설치", "stage": lost }))]));
    assert_eq!((&missing["ref"], &missing["missing"], &missing["stage"]), (&json!("d1"), &json!(["lost_reason"]), &json!(lost)));
    let bad = save(json!([item("b1", "company", json!({ "name": "새벽물류" })), item("t1", "task", json!({ "title": "일", "due": "2027-02-30" }))]));
    assert_eq!(bad["ref"], "t1");
    assert_eq!(count(&app, "SELECT count(*) FROM records"), was);
}

#[test]
fn a_card_that_was_left_out_is_no_link() {
    let app = app();
    let company = add(&app, "company", json!({ "name": "새벽물류" }), json!([]));
    act(&app, json!({ "type": "note", "body": "전", "links": [company] }));
    let items = json!([{ "ref": "k", "what": "company", "op": "tie", "id": company, "v": {}, "links": [] }, { "ref": "a1", "what": "activity", "op": "new", "id": null, "v": { "type": "call", "body": "통화", "at": at("09:00") }, "links": ["k", "gone"] }]);
    assert_eq!(go(&app, "paste.save", json!({ "items": items }))["n"], 1);
    assert_eq!(go(&app, "record", json!({ "id": company }))["total"], 2);
}

#[test]
fn takes_a_text_of_8000_characters() {
    let app = app();
    model(&app, Value::Null);
    assert!(app.call("ai.paste", &json!({ "text": "가".repeat(8000) })).is_ok());
    assert_eq!(app.call("ai.paste", &json!({ "text": "가".repeat(8001) })).unwrap_err().1, "error.too_long");
    assert_eq!(app.call("ai.paste", &json!({ "text": " " })).unwrap_err().1, "error.nothing");
}

#[test]
fn a_shorter_title_does_not_replace_a_fuller_one() {
    let app = app();
    add(&app, "contact", json!({ "last": "오", "first": "유진", "job": "구매과장" }), json!([]));
    model(&app, answer());
    let got = paste(&app, TEXT);
    assert_eq!(of(&got, "contact")[0]["v"]["job"], Value::Null);
}
