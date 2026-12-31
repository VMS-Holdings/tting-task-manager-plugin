use crate::app::{App, METHODS};
use crate::mcp::Server;
use crate::rpc::lock;
use crate::store::{Card, Store};
use crate::{LANGS, board, count, day, find_app_env, sample, tools};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const EDIT: &str = "job_applications_edit";

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).unwrap_err().1
}

fn state(app: &App) -> Value {
    call(app, "state", json!({}))
}

fn sampled() -> Arc<App> {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    app
}

fn at(app: &App, now: &str) {
    call(app, "clock.set", json!({ "now": now }));
}

fn add(app: &App, card: Value) -> i64 {
    call(app, "card.add", json!({ "card": card }))["id"].as_i64().unwrap()
}

fn full(app: &App, id: i64) -> Value {
    call(app, "card.get", json!({ "id": id }))["card"].clone()
}

/// A card with one question, and the id of the question.
fn asked(app: &App, company: &str, answer: &str) -> (i64, i64) {
    let id = add(app, json!({ "company": company, "questions": [{ "text": "지원한 이유", "limit": 700, "answer": answer }] }));
    (id, full(app, id)["questions"][0]["id"].as_i64().unwrap())
}

fn strings(rows: &Value, k: &str) -> Vec<String> {
    rows.as_array().unwrap().iter().map(|r| r[k].as_str().unwrap_or_default().to_string()).collect()
}

fn column(state: &Value, key: &str) -> Vec<String> {
    strings(&state["columns"].as_array().unwrap().iter().find(|c| c["key"] == key).unwrap()["cards"], "company")
}

fn sample_card(app: &App, company: &str) -> Value {
    let s = state(app);
    let found = s["columns"].as_array().unwrap().iter().flat_map(|c| c["cards"].as_array().unwrap()).find(|c| c["company"] == company).unwrap();
    full(app, found["id"].as_i64().unwrap())
}

fn edit(app: &App, args: Value) -> Value {
    tools::call(app, EDIT, &args, None, false).unwrap_or_else(|e| panic!("{args}: {e:?}"))["result"].clone()
}

fn refused(app: &App, args: Value) -> String {
    tools::call(app, EDIT, &args, None, false).unwrap_err().1
}

/// Puts `answer` in place of the app's model.
fn answers(app: &App, answer: Value) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer }))));
}

/// A model that says when it is asked, and answers when it is told to.
fn slow(app: &App, answer: Value) -> (Receiver<()>, Sender<()>) {
    let ((asked, is_asked), (go, may_go)) = (mpsc::channel(), mpsc::channel());
    let (asked, may_go) = (Mutex::new(asked), Mutex::new(may_go));
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        lock(&asked).send(()).unwrap();
        lock(&may_go).recv_timeout(Duration::from_secs(10)).map_err(|e| e.to_string())?;
        Ok(json!({ "value": answer }))
    }));
    (is_asked, go)
}

fn asked_soon(asked: &Receiver<()>) {
    asked.recv_timeout(Duration::from_secs(10)).expect("the model was not asked");
}

fn written(text: &str, uses: Value) -> Value {
    json!({ "paragraphs": [{ "text": text, "uses": uses }], "asks": [] })
}

/// Keeps a draft as if it had been written.
fn put_draft(app: &App, question: i64, text: &str) {
    app.write(|s| {
        let (q, _) = s.question(question)?;
        let paragraphs = json!([{ "text": text, "uses": [], "check": null, "marks": [] }]);
        s.put_draft(question, &json!({ "kind": "new", "by": "model", "paragraphs": paragraphs, "asks": [], "at": "2026-12-29T13:00:00.000", "question": q.text, "limit": q.limit() }))?;
        Ok(Value::Null)
    })
    .unwrap();
}

#[test]
fn shows_the_sample_board() {
    let app = App::test("ko");
    assert_eq!(state(&app)["empty"], true);
    assert_eq!(call(&app, "sample.load", json!({}))["added"], 16);
    let s = state(&app);
    let sizes: Vec<usize> = s["columns"].as_array().unwrap().iter().map(|c| c["cards"].as_array().unwrap().len()).collect();
    assert_eq!((strings(&s["columns"], "key"), sizes), (board::COLUMNS.map(String::from).to_vec(), vec![4, 1, 1, 1, 0, 0, 5]));
    assert_eq!((&s["total"], &s["shown"], &s["mine"], &s["empty"]), (&json!(12), &json!(12), &json!(0), &json!(false)));
    assert_eq!(s["sample"], json!({ "cards": 12, "experiences": 4 }));
    assert_eq!((&s["now"], &s["today"]), (&json!("2026-12-29T13:00"), &json!("2026-12-29")));
    assert_eq!(column(&s, "writing"), ["도토리숲식품", "종이배모빌리티", "솔방울은행", "조약돌전자"]);
    assert_eq!(column(&s, "stopped"), ["물결통신", "벽돌나라건설", "모래시계출판", "솜사탕화장품", "반딧불게임즈"]);
    assert_eq!(strings(&s["experiences"], "title"), ["학과 축제 먹거리 부스", "카페 주말 아르바이트", "동네 빵집 소식 계정", "통계 수업 설문 과제"]);
    assert_eq!(s["experiences"][0]["tags"], json!(["문제 해결", "협업"]));
    let seasons: Vec<(&Value, &Value)> = s["seasons"].as_array().unwrap().iter().map(|x| (&x["key"], &x["n"])).collect();
    assert_eq!(seasons, [(&json!("2026-2"), &json!(11)), (&json!("2026-1"), &json!(1))]);
}

#[test]
fn shows_the_sample_pass_rates() {
    let rate = |key: &str, pass: i64, of: i64, percent: i64| json!({ "key": key, "pass": pass, "of": of, "percent": percent });
    let app = sampled();
    assert_eq!(state(&app)["rates"], json!([rate("doc", 4, 6, 67), rate("first", 2, 3, 67), rate("second", 1, 1, 100), rate("final", 0, 1, 0)]));
    let few = call(&app, "state", json!({ "q": "조약돌" }));
    assert_eq!((&few["shown"], &few["rates"][0]["percent"], &few["rates"][3]), (&json!(2), &json!(100), &json!({ "key": "final", "pass": 0, "of": 0, "percent": null })));
}

#[test]
fn shows_what_to_look_after_in_the_sample() {
    let app = sampled();
    let rows = |season: &str| {
        let s = call(&app, "state", json!({ "season": season }));
        let row = |t: &Value| (t["company"].as_str().unwrap().to_string(), t["type"].as_str().unwrap().to_string(), t["due"]["kind"].as_str().unwrap().to_string(), t["due"]["n"].as_i64().unwrap());
        s["todo"].as_array().unwrap().iter().map(row).collect::<Vec<_>>()
    };
    let want = [("조약돌소프트", "event", "days", 1), ("도토리숲식품", "deadline", "days", 2), ("돌고래물류", "event", "days", 3), ("종이배모빌리티", "deadline", "days", 6), ("솔방울은행", "late", "past", 0)];
    let want = want.map(|(a, b, c, n)| (a.to_string(), b.to_string(), c.to_string(), n));
    assert_eq!(rows(""), want);
    assert_eq!(rows("2026-1"), want);
    let s = state(&app);
    assert_eq!(strings(&s["todo"], "title"), ["1차 면접", "", "서류 발표", "", ""]);
}

#[test]
fn counts_the_sample_answers() {
    let app = sampled();
    let a1 = sample_card(&app, "도토리숲식품");
    let counts: Vec<Value> = a1["questions"].as_array().unwrap().iter().map(|q| json!([q["count"], q["limit"], q["status"], q["over"]])).collect();
    assert_eq!(json!(counts), json!([[213, 500, "done", 0], [0, 700, "empty", 0], [161, 150, "over", 11]]));
    assert_eq!((&a1["progress"], &a1["left"]), (&json!({ "done": 1, "total": 3 }), &json!(2)));
    let todo = state(&app)["todo"].clone();
    assert_eq!((&todo[1]["left"], &todo[1]["total"], &todo[1]["question_id"]), (&json!(2), &json!(3), &a1["questions"][1]["id"]));
    assert_eq!((&todo[3]["left"], &todo[0]["question_id"]), (&json!(2), &Value::Null));
    assert_eq!(a1["wants"], json!(["손님의 말을 먼저 듣는 분", "해 보고 고치는 분"]));
    let kept = call(&app, "answer.history", json!({ "id": a1["questions"][0]["id"] }))["rows"].clone();
    assert_eq!((kept.as_array().unwrap().len(), &kept[0]["why"], &kept[0]["at"]), (1, &json!("auto"), &json!("2026-12-27T13:00:00.000")));
    assert_eq!(sample_card(&app, "조약돌전자")["questions"][0]["status"], "done");
}

#[test]
fn keeps_one_sample_answer_over_its_limit_in_every_language() {
    let texts = App::test("ko").env().texts;
    for lang in LANGS {
        let answer = texts.t(lang, "sample.a1.a3", &[]);
        let (long, most) = (count::count(&answer, "chars", true) as f64, sample::short_limit(&answer) as f64);
        let less = (long - most) / long;
        assert!((0.05..=0.15).contains(&less), "{lang}: {long} letters, limit {most}");
    }
}

#[test]
fn tells_the_time_left() {
    let now = day::read_moment("2026-12-29T13:00").unwrap();
    let due = |date: &str, time: Option<&str>| {
        let d = board::due(date, time, now);
        (d["kind"].as_str().unwrap().to_string(), d["n"].as_i64().unwrap(), d["hot"].as_bool().unwrap())
    };
    for (date, time, kind, n, hot) in [
        ("2026-12-31", Some("18:00"), "days", 2, true),
        ("2026-12-29", Some("20:30"), "hours", 7, true),
        ("2026-12-29", Some("13:20"), "minutes", 20, true),
        ("2026-12-30", Some("13:00"), "days", 1, true),
        ("2026-12-30", Some("12:59"), "hours", 23, true),
        ("2026-12-29", Some("14:00"), "hours", 1, true),
        ("2026-12-29", Some("13:59"), "minutes", 59, true),
        ("2026-12-29", Some("13:00"), "past", 0, true),
        ("2028-02-29", None, "days", 427, false),
        ("2027-01-08", Some("18:00"), "days", 10, false),
        ("2027-01-04", None, "days", 6, false),
        ("2026-12-31", Some("09:00"), "days", 2, true),
        ("2027-01-06", Some("10:00"), "days", 8, false),
        ("2027-01-06", Some("23:59"), "days", 8, false),
        ("2027-01-06", None, "days", 8, false),
        ("2027-01-01", None, "days", 3, true),
        ("2027-01-02", None, "days", 4, false),
        ("2026-12-29", None, "today", 0, true),
        ("2026-12-28", None, "past", 0, true),
    ] {
        assert_eq!(due(date, time), (kind.into(), n, hot), "{date} {time:?}");
    }
    let half_a_minute = board::due("2026-12-29", Some("13:01"), now + chrono::Duration::seconds(30));
    assert_eq!((&half_a_minute["kind"], &half_a_minute["n"]), (&json!("minutes"), &json!(1)));
}

#[test]
fn counts_the_same_days_with_and_without_a_time() {
    let app = App::test("ko");
    call(&app, "clock.set", json!({ "now": "2026-12-29T17:08" }));
    for (company, date, time) in [("가", "2027-01-06", Some("14:00")), ("나", "2027-01-06", None), ("다", "2027-01-05", Some("09:00"))] {
        let id = add(&app, json!({ "company": company, "deadline": { "kind": "date", "date": date, "time": time }, "events": [{ "title": "면접", "date": "2027-01-08", "time": "14:00" }] }));
        let n = if date.ends_with("06") { 8 } else { 7 };
        let card = full(&app, id);
        assert_eq!((&card["due"]["n"], &card["events"][0]["due"]["n"]), (&json!(n), &json!(10)));
        let found = tools::call(&app, "job_applications_find", &json!({ "text": company }), None, false).unwrap();
        assert_eq!(found["result"]["cards"][0]["due"], card["due"]);
    }
    assert_eq!(strings(&state(&app)["todo"], "company"), ["다"]);
}

#[test]
fn shows_a_deadline_only_while_writing() {
    let app = App::test("ko");
    let id = add(&app, json!({ "company": "가", "deadline": { "kind": "always" }, "events": [{ "title": "발표", "date": "2026-12-28" }, { "title": "면접", "date": "2027-01-05", "time": "10:00" }, { "title": "시험", "date": "2026-12-29" }] }));
    let card = full(&app, id);
    assert_eq!((&card["due"]["kind"], &card["due"]["hot"], &card["progress"], &card["next"]["title"]), (&json!("always"), &json!(false), &Value::Null, &json!("시험")));
    assert_eq!(strings(&card["events"], "title"), ["시험", "면접", "발표"]);
    assert_eq!(card["events"][2]["past"], true);
    call(&app, "card.stage", json!({ "id": id, "from": "writing", "to": "stopped" }));
    let card = full(&app, id);
    assert_eq!((&card["due"], &card["next"], &card["column"], &card["stage"]), (&Value::Null, &Value::Null, &json!("stopped"), &json!("missed")));
    assert!(state(&app)["todo"].as_array().unwrap().is_empty());
}

#[test]
fn counts_a_later_round_as_passing_the_earlier_ones() {
    let app = App::test("ko");
    for stage in ["writing", "submitted", "missed"] {
        add(&app, json!({ "company": stage, "stage": stage }));
    }
    let rates = |app: &App| state(app)["rates"].as_array().unwrap().iter().map(|r| json!([r["pass"], r["of"], r["percent"]])).collect::<Vec<_>>();
    assert_eq!(rates(&app), vec![json!([0, 0, null]); 4]);
    for stage in ["doc_fail", "final_pass", "second_pass", "second_fail", "first_fail", "first_fail", "first_fail", "first_fail"] {
        add(&app, json!({ "company": stage, "stage": stage }));
    }
    // 7/8 is 87.5: half rounds up.
    assert_eq!(rates(&app), [json!([7, 8, 88]), json!([3, 7, 43]), json!([2, 3, 67]), json!([1, 1, 100])]);
}

#[test]
fn puts_january_into_the_half_before() {
    let app = App::test("ko");
    let mut ids = vec![];
    for day in ["2026-07-31", "2026-08-01", "2027-01-31", "2027-02-01"] {
        at(&app, &format!("{day}T23:59"));
        ids.push(add(&app, json!({ "company": day })));
    }
    let seasons: Vec<Value> = ids.iter().map(|id| full(&app, *id)["season"].clone()).collect();
    assert_eq!(seasons, ["2026-1", "2026-2", "2026-2", "2027-1"]);
    let s = call(&app, "state", json!({ "season": "2026-2" }));
    assert_eq!((&s["shown"], &s["total"]), (&json!(2), &json!(4)));
    assert_eq!(strings(&s["seasons"], "key"), ["2027-1", "2026-2", "2026-1"]);
    assert_eq!((&s["seasons"][1]["year"], &s["seasons"][1]["half"]), (&json!(2026), &json!(2)));
}

#[test]
fn orders_the_columns() {
    let app = App::test("ko");
    let card = |company: &str, date: Value, time: Value| add(&app, json!({ "company": company, "deadline": { "kind": if date.is_null() { "until_filled" } else { "date" }, "date": date, "time": time } }));
    card("날짜 없음", Value::Null, Value::Null);
    card("오래 지남", json!("2026-12-01"), Value::Null);
    card("그날 끝", json!("2026-12-30"), Value::Null);
    card("막 지남", json!("2026-12-29"), json!("12:59"));
    card("그날 저녁", json!("2026-12-30"), json!("18:00"));
    assert_eq!(column(&state(&app), "writing"), ["그날 저녁", "그날 끝", "막 지남", "오래 지남", "날짜 없음"]);
    let app = App::test("ko");
    for (n, (company, date)) in [("먼저 옮김", None), ("나중 옮김", None), ("먼 일정", Some("2027-02-01")), ("가까운 일정", Some("2027-01-03")), ("지난 일정", Some("2026-12-01"))].into_iter().enumerate() {
        at(&app, &format!("2026-12-29T13:0{n}"));
        let id = add(&app, json!({ "company": company, "events": date.map_or(json!([]), |d| json!([{ "title": "면접", "date": d }])) }));
        call(&app, "card.stage", json!({ "id": id, "from": "writing", "to": "submitted" }));
    }
    assert_eq!(column(&state(&app), "submitted"), ["가까운 일정", "먼 일정", "지난 일정", "나중 옮김", "먼저 옮김"]);
}

#[test]
fn moves_cards_and_takes_it_back() {
    let app = App::test("ko");
    for (from, to) in [("writing", "missed"), ("submitted", "doc_fail"), ("doc_pass", "first_fail"), ("first_pass", "second_fail"), ("second_pass", "final_fail"), ("final_pass", "final_fail"), ("doc_fail", "doc_fail")] {
        let id = add(&app, json!({ "company": from, "stage": from }));
        assert_eq!(call(&app, "card.stage", json!({ "id": id, "from": from, "to": "stopped" }))["stage"], to);
    }
    let (id, _) = asked(&app, "가", "");
    at(&app, "2026-12-29T14:00");
    let moved = call(&app, "card.stage", json!({ "id": id, "from": "writing", "to": "submitted" }));
    assert_eq!(moved, json!({ "stage": "submitted", "was": { "stage": "writing", "stage_at": "2026-12-29T13:00:00.000" }, "left": 1 }));
    assert_eq!(call(&app, "card.stage", json!({ "id": id, "from": "writing", "to": "doc_pass" })), json!({ "moved": "submitted" }));
    assert_eq!(fails(&app, "card.unstage", json!({ "id": id, "stage": "doc_pass", "was": moved["was"] })), "error.changed");
    call(&app, "card.unstage", json!({ "id": id, "stage": "submitted", "was": moved["was"] }));
    assert_eq!((full(&app, id)["stage"].clone(), full(&app, id)["stage_at"].clone()), (json!("writing"), json!("2026-12-29T13:00:00.000")));
    assert_eq!(fails(&app, "card.stage", json!({ "id": id, "to": "nowhere" })), "error.failed");
}

#[test]
fn keeps_both_changes_of_different_fields() {
    let app = App::test("ko");
    let id = add(&app, json!({ "company": "가", "role": "나" }));
    let update = |base: Value, set: Value, force: bool| call(&app, "card.update", json!({ "id": id, "base": base, "set": set, "force": force }));
    assert_eq!(update(json!({ "company": "가" }), json!({ "company": "다" }), false)["card"]["rev"], 2);
    let both = update(json!({ "memo": "" }), json!({ "memo": "메모\r\n둘" }), false);
    assert_eq!((&both["card"]["company"], &both["card"]["memo"]), (&json!("다"), &json!("메모\n둘")));
    assert_eq!(update(json!({ "company": "가", "role": "나" }), json!({ "company": "라", "role": "마" }), false), json!({ "conflict": { "company": "다" } }));
    assert_eq!(full(&app, id)["role"], "나");
    assert_eq!(update(json!({ "company": "가" }), json!({ "company": "다" }), false)["card"]["rev"], 3);
    assert_eq!(update(json!({ "company": "가" }), json!({ "company": "라" }), true)["card"]["company"], "라");
    let none = json!({ "kind": "unknown", "date": null, "time": null });
    let day = json!({ "kind": "date", "date": "2027-01-08", "time": "18:00" });
    assert_eq!(update(json!({ "deadline": none }), json!({ "deadline": day }), false)["card"]["due"]["n"], 10);
    assert_eq!(update(json!({ "deadline": none }), json!({ "deadline": { "kind": "always" } }), false), json!({ "conflict": { "deadline": day } }));
}

#[test]
fn says_when_what_is_changed_is_gone() {
    let app = App::test("ko");
    let (id, q) = asked(&app, "가", "답");
    let e = call(&app, "event.add", json!({ "card_id": id, "event": { "title": "면접", "date": "2027-01-05" } }))["id"].clone();
    let exp = call(&app, "experience.add", json!({ "rows": [{ "body": "한 일" }] }))["ids"][0].clone();
    let calls = [
        ("card.update", json!({ "id": id, "base": { "role": "" }, "set": { "role": "나" } })),
        ("card.stage", json!({ "id": id, "from": "writing", "to": "submitted" })),
        ("question.add", json!({ "card_id": id, "questions": [{ "text": "문항" }] })),
        ("question.update", json!({ "id": q, "base": { "text": "지원한 이유" }, "set": { "text": "새 글" } })),
        ("question.move", json!({ "id": q, "by": 1 })),
        ("question.delete", json!({ "id": q })),
        ("answer.save", json!({ "id": q, "base": "답", "text": "새 답", "why": "auto" })),
        ("event.add", json!({ "card_id": id, "event": { "title": "면접", "date": "2027-01-05" } })),
        ("event.update", json!({ "id": e, "base": { "title": "면접" }, "set": { "title": "시험" } })),
        ("event.delete", json!({ "id": e })),
        ("draft.write", json!({ "question_id": q, "kind": "new" })),
    ];
    call(&app, "card.trash", json!({ "ids": [id] }));
    assert_eq!(full(&app, id)["trashed"], true);
    for (method, args) in &calls {
        assert_eq!(call(&app, method, args.clone()), json!({ "gone": "trash" }), "{method}");
    }
    assert_eq!(call(&app, "trash.purge", json!({ "ids": [id] }))["n"], 1);
    for (method, args) in &calls {
        assert_eq!(call(&app, method, args.clone()), json!({ "gone": "deleted" }), "{method}");
    }
    assert_eq!(call(&app, "card.get", json!({ "id": id })), json!({ "gone": "deleted" }));
    call(&app, "experience.delete", json!({ "ids": [exp] }));
    assert_eq!(call(&app, "experience.update", json!({ "id": exp, "base": {}, "set": { "body": "다른 일" } })), json!({ "gone": "deleted" }));
}

#[test]
fn asks_when_an_answer_changed_elsewhere() {
    let app = App::test("ko");
    let (_, q) = asked(&app, "가", "처음");
    let save = |base: &str, text: &str, force: bool| call(&app, "answer.save", json!({ "id": q, "base": base, "text": text, "why": "auto", "force": force }));
    let history = || call(&app, "answer.history", json!({ "id": q }))["rows"].as_array().unwrap().iter().map(|r| format!("{} {}", r["why"].as_str().unwrap(), r["text"].as_str().unwrap())).collect::<Vec<_>>();
    edit(&app, json!({ "action": "write_answer", "question_id": q, "text": "AI 의 답", "rev": 1 }));
    assert_eq!(history(), ["elsewhere 처음"]);
    assert_eq!(save("처음", "내 답", false), json!({ "conflict": { "answer": "AI 의 답" } }));
    call(&app, "answer.keep", json!({ "id": q, "text": "내 답" }));
    assert_eq!(history(), ["elsewhere 내 답", "elsewhere 처음"]);
    assert_eq!(save("처음", "내 답", true)["question"]["answer"], "내 답");
    assert_eq!(history()[0], "elsewhere AI 의 답");
    assert_eq!(fails(&app, "answer.save", json!({ "id": q, "base": "내 답", "text": "가".repeat(20_001) })), "error.answer_long");
    assert_eq!(save("내 답", &"가".repeat(20_000), false)["question"]["answer"].as_str().unwrap().chars().count(), 20_000);
}

#[test]
fn keeps_versions_by_the_rules() {
    let app = App::test("ko");
    let (_, q) = asked(&app, "가", "");
    let mut last = String::new();
    let mut save = |text: &str, why: &str| {
        let kept = call(&app, "answer.save", json!({ "id": q, "base": last, "text": text, "why": why }))["kept"].as_bool().unwrap();
        last = text.into();
        kept
    };
    let whys = || strings(&call(&app, "answer.history", json!({ "id": q }))["rows"], "why");
    assert!(!save("  ", "manual"));
    assert!(save("하나", "auto"));
    at(&app, "2026-12-29T13:04");
    assert!(!save("둘", "auto"));
    at(&app, "2026-12-29T13:05");
    assert!(!save("둘", "auto"));
    assert!(save("셋", "auto"));
    assert!(!save("셋", "leave"));
    assert!(save("넷", "leave"));
    assert!(!save("넷", "manual"));
    assert!(save("다섯", "manual"));
    assert_eq!(whys(), ["manual", "auto", "auto", "auto"]);
    let rows = call(&app, "answer.history", json!({ "id": q }))["rows"].clone();
    assert_eq!(strings(&rows, "text"), ["다섯", "넷", "셋", "하나"]);
    save("여섯", "auto");
    let back = call(&app, "answer.restore", json!({ "id": q, "history_id": rows[3]["id"] }));
    assert_eq!((&back["question"]["answer"], whys()[0].as_str()), (&json!("하나"), "before_restore"));
    assert_eq!(fails(&app, "answer.restore", json!({ "id": q, "history_id": 999 })), "error.gone");
    last = "하나".into();
    for n in 0..40 {
        call(&app, "answer.save", json!({ "id": q, "base": last, "text": format!("답 {n}"), "why": "manual" }));
        last = format!("답 {n}");
    }
    let rows = call(&app, "answer.history", json!({ "id": q }))["rows"].clone();
    assert_eq!((rows.as_array().unwrap().len(), &rows[0]["text"], &rows[29]["text"]), (30, &json!("답 39"), &json!("답 10")));
}

#[test]
fn empties_the_trash_after_thirty_days() {
    let app = App::test("ko");
    let ids = [add(&app, json!({ "company": "가", "stage": "doc_pass" })), add(&app, json!({ "company": "나" }))];
    call(&app, "card.trash", json!({ "ids": [ids[0]] }));
    let left = |app: &App| call(app, "trash.list", json!({}))["cards"].as_array().unwrap().iter().map(|c| c["days_left"].as_i64().unwrap()).collect::<Vec<_>>();
    assert_eq!(left(&app), [30]);
    at(&app, "2026-12-30T00:01");
    call(&app, "card.trash", json!({ "ids": ids }));
    assert_eq!(left(&app), [30, 29]);
    assert_eq!((&state(&app)["trash"], &state(&app)["total"], &state(&app)["empty"]), (&json!(2), &json!(0), &json!(false)));
    call(&app, "card.restore", json!({ "ids": [ids[1]] }));
    at(&app, "2027-01-27T23:59");
    assert_eq!((left(&app), state(&app)["trash"].clone()), (vec![1], json!(1)));
    at(&app, "2027-01-28T00:00");
    assert_eq!((state(&app)["trash"].clone(), left(&app)), (json!(0), vec![]));
    assert_eq!(call(&app, "card.get", json!({ "id": ids[0] })), json!({ "gone": "deleted" }));
    assert_eq!(call(&app, "trash.purge", json!({ "ids": [ids[1]] }))["n"], 0);
}

#[test]
fn adds_the_sample_once_and_clears_only_the_sample() {
    let app = App::test("ko");
    add(&app, json!({ "company": "내 회사" }));
    let other = app.clone();
    std::thread::scope(|t| {
        t.spawn(|| call(&other, "sample.load", json!({})));
        t.spawn(|| call(&app, "sample.load", json!({})));
    });
    assert_eq!(state(&app)["total"], 13);
    assert_eq!(call(&app, "sample.load", json!({}))["added"], 0);
    let (a1, a2, a3) = (sample_card(&app, "도토리숲식품"), sample_card(&app, "종이배모빌리티"), sample_card(&app, "조약돌전자"));
    call(&app, "answer.save", json!({ "id": a1["questions"][1]["id"], "base": "", "text": "내가 쓴 답", "why": "auto" }));
    call(&app, "card.stage", json!({ "id": a2["id"], "from": "writing", "to": "submitted" }));
    call(&app, "card.trash", json!({ "ids": [a3["id"]] }));
    assert_eq!((full(&app, a1["id"].as_i64().unwrap())["sample"].clone(), full(&app, a2["id"].as_i64().unwrap())["sample"].clone()), (json!(false), json!(true)));
    let exp = state(&app)["experiences"][0].clone();
    call(&app, "experience.append", json!({ "id": exp["id"], "text": "더 한 일" }));
    assert_eq!(call(&app, "sample.clear", json!({}))["n"], 14);
    let s = state(&app);
    assert_eq!((column(&s, "writing"), &s["trash"], s["experiences"].as_array().unwrap().len()), (vec!["도토리숲식품".to_string(), "내 회사".into()], &json!(0), 1));
    assert_eq!(call(&app, "sample.load", json!({}))["added"], 14);
    assert_eq!(state(&app)["total"], 13);
    let app = App::test("ko");
    assert_eq!(call(&app, "sample.load", json!({ "only": "experiences" }))["added"], 4);
    assert_eq!(state(&app)["total"], 0);
}

#[test]
fn saves_a_preview_whole_and_takes_it_back() {
    let app = App::test("ko");
    let card = |company: &str, on: bool| {
        json!({ "on": on, "same": null, "company": company, "role": "기획", "employment": "new", "stage": "writing", "deadline_kind": "date", "deadline_date": "2027-01-08", "deadline_time": "18:00", "wants": ["듣는 분"],
            "questions": [{ "text": "지원한 이유", "limit": 500, "unit": "bytes2", "spaces": false, "line": 3, "check": { "unit": "bytes2" } }], "events": [{ "title": "발표", "kind": "result", "date": "2027-01-15", "time": null, "note": "", "line": 4, "check": {} }], "lines": {}, "check": {} })
    };
    let save = |cards: Value| app.call("cards.save", &json!({ "cards": cards, "source": "공고 원문\n둘째 줄", "allow_same": true }));
    call(&app, "paste.save", json!({ "text": "공고 원문", "open": true, "preview": { "cards": [] } }));
    assert_eq!(save(json!([card("가", true), card("", true)])).unwrap_err().1, "error.company");
    assert_eq!((state(&app)["total"].clone(), state(&app)["paste"]["open"].clone()), (json!(0), json!(true)));
    assert_eq!(save(json!([card("가", false)])).unwrap_err().1, "error.nothing");
    let saved = save(json!([card("가", true), card("나", true), card("다", false)])).unwrap();
    let ids = crate::store::ids(&saved["ids"]);
    assert_eq!((ids.len(), state(&app)["paste"].clone()), (2, json!({ "text": "", "open": false, "preview": null, "running": false })));
    let first = full(&app, ids[0]);
    assert_eq!((&first["source"], &first["due"]["n"], &first["wants"][0]), (&json!("공고 원문\n둘째 줄"), &json!(10), &json!("듣는 분")));
    let q = &first["questions"][0];
    assert_eq!((&q["limit"], &q["unit"], &q["spaces"], &first["events"][0]["kind"]), (&json!(500), &json!("bytes2"), &json!(false), &json!("result")));
    let sources = || crate::db::count(&app.db().unwrap(), "SELECT count(*) FROM sources", []).unwrap();
    call(&app, "card.trash", json!({ "ids": [ids[0]] }));
    call(&app, "trash.purge", json!({ "ids": [ids[0]] }));
    assert_eq!(sources(), 1);
    assert_eq!(fails(&app, "cards.undo", json!({ "batch": saved["batch"] })), "error.changed");
    let saved = save(json!([card("라", true)])).unwrap();
    assert_eq!(call(&app, "cards.undo", json!({ "batch": saved["batch"] }))["n"], 1);
    assert_eq!(sources(), 1);
    let saved = save(json!([card("마", true)])).unwrap();
    let id = saved["ids"][0].as_i64().unwrap();
    call(&app, "answer.save", json!({ "id": full(&app, id)["questions"][0]["id"], "base": "", "text": "답", "why": "auto" }));
    assert_eq!(fails(&app, "cards.undo", json!({ "batch": saved["batch"] })), "error.changed");
}

#[test]
fn asks_before_adding_the_same_application() {
    let app = App::test("ko");
    let id = add(&app, json!({ "company": "Acorn 식품", "role": "마케팅" }));
    let cards = json!([{ "on": true, "company": "새 회사", "role": "" }, { "on": true, "company": "acorn식품", "role": "마 케팅" }]);
    let same = call(&app, "cards.save", json!({ "cards": cards, "source": "", "allow_same": false }));
    assert_eq!(same, json!({ "same": [{ "n": 2, "id": id, "company": "Acorn 식품", "role": "마케팅" }] }));
    let given = json!([{ "company": "acorn식품", "role": "마케팅" }]);
    assert_eq!(edit(&app, json!({ "action": "add_cards", "cards": given }))["already_there"][0]["id"], id);
    assert_eq!(state(&app)["total"], 1);
    assert_eq!(edit(&app, json!({ "action": "add_cards", "cards": given, "allow_duplicate": true }))["ids"].as_array().unwrap().len(), 1);
    assert_eq!(call(&app, "cards.save", json!({ "cards": cards, "source": "", "allow_same": true }))["ids"].as_array().unwrap().len(), 2);
}

#[test]
fn edits_questions_and_dates() {
    let app = App::test("ko");
    let (id, first) = asked(&app, "가", "쓴 답");
    let ids = call(&app, "question.add", json!({ "card_id": id, "questions": [{ "text": "둘" }, { "text": "셋", "limit": 0 }] }))["ids"].clone();
    let texts = || strings(&full(&app, id)["questions"], "text");
    call(&app, "question.move", json!({ "id": ids[1], "by": -1 }));
    call(&app, "question.move", json!({ "id": first, "by": -1 }));
    assert_eq!(texts(), ["지원한 이유", "셋", "둘"]);
    call(&app, "question.delete", json!({ "id": ids[1] }));
    let card = full(&app, id);
    assert_eq!((texts(), &card["questions"][1]["n"], &card["questions"][1]["limit"]), (vec!["지원한 이유".to_string(), "둘".into()], &json!(2), &Value::Null));
    let limit = |limit: Value| app.call("question.update", &json!({ "id": first, "base": { "limit": { "limit": 700, "unit": "chars", "spaces": true } }, "set": { "limit": { "limit": limit, "unit": "bytes2", "spaces": false } } }));
    for wrong in [json!(-1), json!(1.5), json!("칠백"), json!(20_001)] {
        assert_eq!(limit(wrong).unwrap_err().1, "error.limit");
    }
    let q = limit(json!(20_000)).unwrap()["question"].clone();
    assert_eq!((&q["limit"], &q["unit"], &q["spaces"], &q["rev"]), (&json!(20_000), &json!("bytes2"), &json!(false), &json!(2)));
    assert_eq!(fails(&app, "question.add", json!({ "card_id": id, "questions": [{ "text": " " }] })), "error.question_text");
    assert_eq!(fails(&app, "question.add", json!({ "card_id": id, "questions": vec![json!({ "text": "문항" }); 19] })), "error.too_many_questions");
    for (event, key) in [(json!({ "title": "", "date": "2027-01-05" }), "error.event_title"), (json!({ "title": "면접", "date": "2027-02-30" }), "error.date"), (json!({ "title": "면접", "date": "2027-01-05", "time": "24:00" }), "error.date")] {
        assert_eq!(fails(&app, "event.add", json!({ "card_id": id, "event": event })), key);
    }
    let e = call(&app, "event.add", json!({ "card_id": id, "event": { "title": "면접", "kind": "interview", "date": "2027-01-05", "time": "14:00", "note": "2층" } }))["id"].clone();
    let removed = call(&app, "event.delete", json!({ "id": e }))["removed"].clone();
    call(&app, "event.restore", json!({ "removed": removed }));
    call(&app, "event.restore", json!({ "removed": removed }));
    let events = full(&app, id)["events"].clone();
    assert_eq!((events.as_array().unwrap().len(), &events[0]["id"], &events[0]["note"]), (1, &e, &json!("2층")));
    let moved = call(&app, "event.update", json!({ "id": e, "base": { "date": "2027-01-05" }, "set": { "date": "2026-12-29", "time": null }, "force": true }));
    assert_eq!((&moved["event"]["due"]["kind"], &moved["event"]["rev"]), (&json!("today"), &json!(2)));
}

#[test]
fn keeps_experiences() {
    let app = App::test("ko");
    let rows = call(&app, "experience.split", json!({ "text": "첫 제목\r\n첫 내용\n둘째 줄\n\n \n한 줄뿐인 경험\n\n" }))["rows"].clone();
    assert_eq!(rows, json!([{ "title": "첫 제목", "body": "첫 내용\n둘째 줄" }, { "title": "", "body": "한 줄뿐인 경험" }]));
    let ids = call(&app, "experience.add", json!({ "rows": rows }))["ids"].clone();
    let long = "가나다라마바사아자차카타파하 가나다라마바사아자차카타파하";
    let update = |set: Value| call(&app, "experience.update", json!({ "id": ids[1], "base": {}, "set": set, "force": true }))["experience"].clone();
    assert_eq!(strings(&state(&app)["experiences"], "title"), ["첫 제목", "한 줄뿐인 경험"]);
    assert_eq!(update(json!({ "title": "", "body": long, "tags": ["#숫자", "숫자", "협업"] }))["title"], long.chars().take(20).collect::<String>());
    let removed = call(&app, "experience.delete", json!({ "ids": ids }))["removed"].clone();
    assert_eq!(call(&app, "experience.restore", json!({ "removed": removed }))["n"], 2);
    assert_eq!(call(&app, "experience.restore", json!({ "removed": removed }))["n"], 0);
    assert_eq!(state(&app)["experiences"].as_array().unwrap().iter().find(|e| e["id"] == ids[1]).unwrap()["tags"], json!(["숫자", "협업"]));
    assert_eq!(fails(&app, "experience.add", json!({ "rows": [{ "title": "제목만" }] })), "error.body");
    assert_eq!(fails(&app, "experience.add", json!({ "rows": vec![json!({ "body": "일" }); 51] })), "error.too_many");
    assert_eq!(call(&app, "experience.append", json!({ "id": ids[0], "text": " 더 " }))["experience"]["body"], "첫 내용\n둘째 줄\n더");
}

#[test]
fn copies_every_answer() {
    let app = App::test("ko");
    let id = add(&app, json!({ "company": "가", "role": "기획", "questions": [{ "text": "하나", "limit": 500, "answer": "답이다" }, { "text": "둘", "unit": "words" }] }));
    assert_eq!(call(&app, "card.copy", json!({ "id": id }))["text"], "가 - 기획\n\n1. 하나\n답이다\n(3/500자)\n\n2. 둘\n(아직 안 씀)\n(0낱말)");
}

#[test]
fn finds_materials() {
    let app = sampled();
    let rows = |args: Value| call(&app, "materials", args)["rows"].clone();
    let a1 = sample_card(&app, "도토리숲식품");
    let found = rows(json!({ "question_id": a1["questions"][1]["id"], "q": "우유 4주" }));
    assert_eq!(found.as_array().unwrap().iter().map(|r| r["type"].as_str().unwrap()).collect::<Vec<_>>(), ["experience", "answer"]);
    assert_eq!((&found[0]["title"], &found[1]["company"]), (&json!("카페 주말 아르바이트"), &json!("조약돌전자")));
    assert!(rows(json!({ "question_id": a1["questions"][1]["id"], "q": "도토리숲식품" })).as_array().unwrap().is_empty());
    call(&app, "card.trash", json!({ "ids": [sample_card(&app, "조약돌전자")["id"]] }));
    assert_eq!(rows(json!({ "question_id": a1["questions"][1]["id"], "q": "" })).as_array().unwrap().len(), 4);
}

#[test]
fn takes_the_nearest_experiences_first() {
    let app = sampled();
    let a1 = sample_card(&app, "도토리숲식품");
    let titles = |n: usize| strings(&call(&app, "materials", json!({ "question_id": a1["questions"][n]["id"], "q": "" }))["rows"], "title");
    assert_eq!(titles(1)[..2], ["학과 축제 먹거리 부스", "카페 주말 아르바이트"]);
    assert_eq!(titles(2)[0], "통계 수업 설문 과제");
    let desk = call(&app, "draft.get", json!({ "question_id": a1["questions"][1]["id"] }));
    assert_eq!(strings(&desk["experiences"], "title")[..2], ["학과 축제 먹거리 부스", "카페 주말 아르바이트"]);
    assert!(desk["draft"].is_null() && desk["experiences"].as_array().unwrap().iter().all(|e| e["on"] == true));
}

#[test]
fn writes_a_draft_and_puts_it_into_the_answer() {
    let app = sampled();
    let a1 = sample_card(&app, "도토리숲식품");
    let (first, second) = (a1["questions"][0].clone(), a1["questions"][1].clone());
    let e1 = state(&app)["experiences"][0]["id"].clone();
    answers(&app, written("메뉴를 3개로 줄였습니다.", json!([format!("E{e1}")])));
    let draft = call(&app, "draft.write", json!({ "question_id": first["id"], "kind": "new", "experiences": [e1], "answers": null, "extra": "" }))["draft"].clone();
    assert_eq!((&draft["by"], &draft["kind"], &draft["text"], &draft["changed"]), (&json!("model"), &json!("new"), &json!("메뉴를 3개로 줄였습니다."), &json!(false)));
    assert_eq!(draft["paragraphs"][0]["uses"], json!([{ "type": "experience", "id": e1, "name": "학과 축제 먹거리 부스" }]));
    assert_eq!(draft["count"], 14);
    assert_eq!(call(&app, "draft.get", json!({ "question_id": first["id"] }))["draft"], draft);
    assert!(call(&app, "draft.get", json!({ "question_id": second["id"] }))["draft"].is_null());
    call(&app, "question.update", json!({ "id": first["id"], "base": {}, "set": { "limit": { "limit": 10 } }, "force": true }));
    let recounted = call(&app, "draft.get", json!({ "question_id": first["id"] }))["draft"].clone();
    assert_eq!((&recounted["changed"], &recounted["over"]), (&json!(true), &json!(4)));
}

#[test]
fn uses_a_draft_and_takes_it_back() {
    let app = sampled();
    let q = sample_card(&app, "도토리숲식품")["questions"][0].clone();
    let id = q["id"].as_i64().unwrap();
    put_draft(&app, id, "초안");
    let used = call(&app, "draft.use", json!({ "question_id": id, "how": "append" }));
    assert_eq!(used["question"]["answer"], format!("{}\n\n초안", q["answer"].as_str().unwrap()));
    assert!(call(&app, "draft.get", json!({ "question_id": id }))["draft"].is_null());
    assert_eq!(call(&app, "answer.history", json!({ "id": id }))["rows"][0]["why"], "before_draft");
    assert_eq!(sample_card(&app, "도토리숲식품")["sample"], true);
    let back = call(&app, "draft.unuse", json!({ "question_id": id, "undo": used["undo"] }));
    assert_eq!(back["question"]["answer"], q["answer"]);
    assert_eq!(call(&app, "draft.get", json!({ "question_id": id }))["draft"]["text"], "초안");
    assert_eq!(fails(&app, "draft.unuse", json!({ "question_id": id, "undo": used["undo"] })), "error.changed");
    let used = call(&app, "draft.use", json!({ "question_id": id, "how": "replace" }));
    assert_eq!(used["question"]["answer"], "초안");
    assert_eq!(fails(&app, "draft.use", json!({ "question_id": id, "how": "replace" })), "error.gone");
    put_draft(&app, id, "다른 초안");
    call(&app, "draft.drop", json!({ "question_id": id }));
    assert!(call(&app, "draft.get", json!({ "question_id": id }))["draft"].is_null());
}

#[test]
fn refuses_a_draft_it_cannot_write() {
    let app = App::test("ko");
    let (id, q) = asked(&app, "가", "");
    let write = |kind: &str| app.call("draft.write", &json!({ "question_id": q, "kind": kind, "experiences": null, "answers": null, "extra": "" }));
    assert_eq!(write("new").unwrap(), json!({ "need": "experience" }));
    assert_eq!(write("fit").unwrap_err().1, "error.nothing");
    let free = call(&app, "question.add", json!({ "card_id": id, "questions": [{ "text": "자유", "answer": "답" }] }))["ids"][0].clone();
    assert_eq!(fails(&app, "draft.write", json!({ "question_id": free, "kind": "fit" })), "error.no_limit");
    call(&app, "experience.add", json!({ "rows": vec![json!({ "body": "일" }); 11] }));
    let all: Vec<Value> = state(&app)["experiences"].as_array().unwrap().iter().map(|e| e["id"].clone()).collect();
    assert_eq!(fails(&app, "draft.write", json!({ "question_id": q, "kind": "new", "experiences": all })), "error.too_many");
}

#[test]
fn drops_a_draft_that_comes_after_a_stop() {
    let app = sampled();
    let a1 = sample_card(&app, "도토리숲식품");
    let q = a1["questions"][1]["id"].clone();
    let write = |q: &Value| app.call("draft.write", &json!({ "question_id": q, "kind": "new", "experiences": null, "answers": null, "extra": "" }));
    let (asked, go) = slow(&app, written("늦은 글입니다.", json!([])));
    std::thread::scope(|t| {
        let late = t.spawn(|| write(&q));
        asked_soon(&asked);
        assert_eq!(state(&app)["drafting"], json!({ "question_id": q, "kind": "new" }));
        assert_eq!(write(&a1["questions"][0]["id"]).unwrap_err().1, "error.busy");
        call(&app, "draft.stop", json!({}));
        assert!(call(&app, "rev", json!({}))["drafting"].is_null());
        go.send(()).unwrap();
        assert_eq!(late.join().unwrap().unwrap(), json!({ "stopped": true }));
    });
    assert!(call(&app, "draft.get", json!({ "question_id": q }))["draft"].is_null());

    let (asked, go) = slow(&app, written("지워진 문항의 글입니다.", json!([])));
    std::thread::scope(|t| {
        let late = t.spawn(|| write(&q));
        asked_soon(&asked);
        call(&app, "question.delete", json!({ "id": q }));
        go.send(()).unwrap();
        assert_eq!(late.join().unwrap().unwrap(), json!({ "gone": "deleted" }));
    });
    assert!(state(&app)["drafting"].is_null());
}

#[test]
fn drops_a_reading_that_comes_after_a_stop() {
    let app = App::test("ko");
    let text = "달팽이문구 신입 채용\n접수 기간: 1/8 18:00 까지";
    let (asked, go) = slow(&app, json!({ "cards": [] }));
    std::thread::scope(|t| {
        let late = t.spawn(|| app.call("read", &json!({ "text": text })));
        asked_soon(&asked);
        assert_eq!(state(&app)["paste"], json!({ "text": text, "open": true, "preview": null, "running": true }));
        call(&app, "paste.save", json!({ "text": text, "open": false, "preview": null }));
        assert_eq!((state(&app)["paste"]["running"].clone(), call(&app, "rev", json!({}))["reading"].clone()), (json!(true), json!(true)));
        call(&app, "read.stop", json!({}));
        go.send(()).unwrap();
        assert_eq!(late.join().unwrap().unwrap(), json!({ "stopped": true }));
    });
    assert_eq!(state(&app)["paste"], json!({ "text": text, "open": false, "preview": null, "running": false }));
}

#[test]
fn keeps_the_preview_of_a_reading() {
    let app = App::test("ko");
    let sample = call(&app, "read.sample", json!({}))["text"].clone();
    let read = call(&app, "read", json!({ "text": sample }));
    assert_eq!((&read["preview"]["by"], &read["preview"]["cards"][0]["deadline_date"]), (&json!("rules"), &json!("2027-01-08")));
    assert_eq!(state(&app)["paste"], json!({ "text": sample, "open": true, "preview": read["preview"], "running": false }));
    let saved = call(&app, "cards.save", json!({ "cards": read["preview"]["cards"], "source": sample, "allow_same": false }));
    assert_eq!(full(&app, saved["ids"][0].as_i64().unwrap())["questions"].as_array().unwrap().len(), 3);
}

#[test]
fn refuses_a_text_it_cannot_read() {
    let app = App::test("ko");
    assert_eq!(fails(&app, "read", json!({ "text": " \n" })), "error.nothing");
    assert_eq!(fails(&app, "read", json!({ "text": "가".repeat(15_001) })), "error.too_long");
    call(&app, "paste.save", json!({ "text": "가".repeat(15_001), "open": true, "preview": null }));
    assert_eq!(state(&app)["paste"]["text"].as_str().unwrap().chars().count(), 15_001);
}

#[test]
fn tools_and_screen_do_the_same() {
    let app = App::test("ko");
    let card = json!({ "company": "가 상사", "role": "기획", "employment": "new", "stage": "submitted", "deadline": { "kind": "date", "date": "2027-01-08", "time": "18:00" }, "memo": "메모", "wants": ["듣는 분"],
        "questions": [{ "text": "이유", "limit": 700, "unit": "chars", "spaces": true }], "events": [{ "title": "발표", "kind": "result", "date": "2027-01-15", "time": null, "note": "" }] });
    let same = |a: &Value, b: &Value| {
        let bare = |v: &Value| {
            let mut v = v.clone();
            let o = v.as_object_mut().unwrap();
            ["id", "source"].iter().for_each(|k| drop(o.remove(*k)));
            for k in ["questions", "events"] {
                o[k].as_array_mut().unwrap().iter_mut().for_each(|x| ["id", "card_id"].iter().for_each(|k| drop(x.as_object_mut().unwrap().remove(*k))));
            }
            o["next"].as_object_mut().into_iter().for_each(|n| ["id", "card_id"].iter().for_each(|k| drop(n.remove(*k))));
            v
        };
        assert_eq!(bare(a), bare(b));
    };
    let (mine, its) = (add(&app, card.clone()), edit(&app, json!({ "action": "add_cards", "cards": [card], "allow_duplicate": true }))["ids"][0].as_i64().unwrap());
    let read = |id: i64| tools::call(&app, "job_applications_read", &json!({ "ids": [id] }), None, false).unwrap()["result"]["cards"][0].clone();
    same(&full(&app, mine), &read(its));
    call(&app, "card.update", json!({ "id": mine, "base": { "memo": "메모", "employment": "new" }, "set": { "memo": "둘", "employment": null } }));
    edit(&app, json!({ "action": "update_cards", "cards": [{ "id": its, "rev": 1, "memo": "둘", "employment": null }] }));
    let q = |id: i64| full(&app, id)["questions"][0]["id"].clone();
    call(&app, "question.update", json!({ "id": q(mine), "base": { "limit": { "limit": 700, "unit": "chars", "spaces": true } }, "set": { "limit": { "limit": 500, "unit": "chars", "spaces": true } } }));
    edit(&app, json!({ "action": "set_questions", "card_id": its, "questions": [{ "id": q(its), "rev": 1, "limit": 500 }] }));
    call(&app, "answer.save", json!({ "id": q(mine), "base": "", "text": "답입니다", "why": "auto" }));
    edit(&app, json!({ "action": "write_answer", "question_id": q(its), "text": "답입니다" }));
    // The screen keeps the text it saves, a tool the text before it.
    assert_eq!((&full(&app, mine)["questions"][0]["history"], &full(&app, its)["questions"][0]["history"]), (&json!(1), &json!(0)));
    call(&app, "answer.keep", json!({ "id": q(its), "text": "답입니다" }));
    call(&app, "event.add", json!({ "card_id": mine, "event": { "title": "면접", "date": "2027-01-20" } }));
    edit(&app, json!({ "action": "set_events", "card_id": its, "events": [{ "title": "면접", "date": "2027-01-20" }] }));
    call(&app, "card.stage", json!({ "id": mine, "from": "submitted", "to": "stopped" }));
    let rev = full(&app, its)["rev"].clone();
    edit(&app, json!({ "action": "update_cards", "cards": [{ "id": its, "rev": rev, "stage": "stopped" }] }));
    same(&full(&app, mine), &read(its));
    assert_eq!(read(its)["stage"], "doc_fail");

    let app = sampled();
    let (s, found) = (state(&app), tools::call(&app, "job_applications_find", &json!({}), None, false).unwrap()["result"].clone());
    assert_eq!((&found["todo"], &found["rates"], &found["sample"], &found["columns"]["stopped"]), (&s["todo"], &s["rates"], &json!(true), &json!(5)));
    let stopped = tools::call(&app, "job_applications_find", &json!({ "stage": "stopped", "text": "출판" }), None, false).unwrap();
    assert_eq!(strings(&stopped["result"]["cards"], "company"), ["모래시계출판"]);
    let q = sample_card(&app, "도토리숲식품")["questions"][1]["id"].clone();
    let rows = tools::call(&app, "job_applications_materials", &json!({ "question_id": q }), None, false).unwrap()["result"]["rows"].clone();
    assert_eq!(rows, call(&app, "materials", json!({ "question_id": q, "q": "" }))["rows"]);
}

#[test]
fn a_tool_changes_nothing_with_an_old_number() {
    let app = App::test("ko");
    let (id, q) = asked(&app, "가", "쓴 답");
    let other = add(&app, json!({ "company": "나" }));
    call(&app, "card.update", json!({ "id": id, "base": { "memo": "" }, "set": { "memo": "사람이 적음" } }));
    let args = json!({ "action": "update_cards", "cards": [{ "id": other, "rev": 1, "memo": "x" }, { "id": id, "rev": 1, "memo": "x" }] });
    let out = edit(&app, args);
    assert_eq!((&out["changed"], &out["now"][0]["memo"], &out["now"][0]["rev"]), (&json!(false), &json!("사람이 적음"), &json!(2)));
    assert_eq!(full(&app, other)["memo"], "");
    assert!(refused(&app, json!({ "action": "update_cards", "cards": [{ "id": id, "memo": "x" }] })).contains("needs `rev`"));
    assert!(refused(&app, json!({ "action": "write_answer", "question_id": q, "text": "새 답" })).contains("needs `rev`"));
    assert_eq!(edit(&app, json!({ "action": "write_answer", "question_id": q, "text": "새 답", "rev": 9 }))["now"][0]["answer"], "쓴 답");
    edit(&app, json!({ "action": "write_answer", "question_id": q, "text": "덧붙임", "how": "append" }));
    let now = full(&app, id)["questions"][0].clone();
    assert_eq!((&now["answer"], &now["rev"]), (&json!("쓴 답\n\n덧붙임"), &json!(2)));
    let read = tools::call(&app, "job_applications_read", &json!({ "ids": [id], "history": true }), None, false).unwrap()["result"]["cards"][0].clone();
    let version = &read["questions"][0]["history"][0];
    assert_eq!(version["text"], "쓴 답");
    edit(&app, json!({ "action": "restore_answer", "question_id": q, "history_id": version["id"], "rev": 2 }));
    assert_eq!(full(&app, id)["questions"][0]["answer"], "쓴 답");
}

#[test]
fn a_tool_adds_all_or_none_and_says_what_is_wrong() {
    let app = App::test("ko");
    let wrong = |args: Value, said: &str| {
        let text = refused(&app, args);
        assert!(text.contains(said) && !text.contains('#') && !text.contains("error."), "{text}");
        assert_eq!(state(&app)["total"], 0);
    };
    wrong(json!({ "action": "add_cards", "cards": [{ "company": "가" }, { "role": "나" }] }), "Card 2: `company` is needed. Nothing was changed.");
    wrong(json!({ "action": "add_cards", "cards": [{ "company": "가", "questions": [{ "text": "문항", "limit": 0.5 }] }] }), "from 1 to 20000");
    wrong(json!({ "action": "add_cards", "cards": [{ "company": "가", "deadline": { "date": "1/8" } }] }), "YYYY-MM-DD");
    wrong(json!({ "action": "add_cards", "cards": [{ "company": "가", "salary": 1 }] }), "does not take `salary`");
    wrong(json!({ "action": "add_cards", "cards": [{ "company": "가".repeat(61) }] }), "`company` can have at most 60");
    wrong(json!({ "action": "add_cards", "cards": [{ "company": "가", "stage": "won" }] }), "`stage` must be one of");
    wrong(json!({ "action": "win" }), "`action` must be one of");
    wrong(json!({ "action": "trash_cards", "ids": [7] }), "no such item");
    let id = add(&app, json!({ "company": "가", "questions": [{ "text": "하나" }, { "text": "둘" }] }));
    let q = full(&app, id)["questions"].clone();
    assert!(refused(&app, json!({ "action": "set_questions", "card_id": id, "order": [q[0]["id"]] })).contains("every question"));
    let set = edit(&app, json!({ "action": "set_questions", "card_id": id, "order": [q[1]["id"], q[0]["id"]], "questions": [{ "text": "셋", "limit": 300, "unit": "bytes3" }] }));
    assert_eq!(strings(&set["questions"], "text"), ["둘", "하나", "셋"]);
    let e = edit(&app, json!({ "action": "save_experiences", "experiences": [{ "body": "한 일" }] }))["experiences"][0].clone();
    let saved = edit(&app, json!({ "action": "save_experiences", "experiences": [{ "id": e["id"], "rev": e["rev"], "period": "8개월" }] }));
    assert_eq!((&saved["before"][0]["period"], &saved["experiences"][0]["rev"]), (&json!(""), &json!(2)));
    edit(&app, json!({ "action": "trash_cards", "ids": [id] }));
    assert!(refused(&app, json!({ "action": "set_events", "card_id": id, "events": [{ "title": "면접", "date": "2027-01-05" }] })).contains("restore_cards"));
    edit(&app, json!({ "action": "restore_cards", "ids": [id] }));
    assert_eq!(state(&app)["total"], 1);
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = App::test("ko");
    let (id, q) = asked(&app, "가 상사", "첫 줄\n둘째 줄\n셋째 줄");
    let e = call(&app, "event.add", json!({ "card_id": id, "event": { "title": "면접", "date": "2027-01-05", "time": "14:00" } }))["id"].clone();
    let exps = call(&app, "experience.add", json!({ "rows": (1..=7).map(|n| json!({ "body": format!("일 {n}") })).collect::<Vec<_>>() }))["ids"].clone();
    let ask = |args: &Value| tools::card(&app, EDIT, args, "ko").unwrap();
    let run = |args: &Value, stamp: &Value| tools::call(&app, EDIT, args, Some(stamp), false);
    let questions = json!({ "action": "delete_questions", "ids": [q] });
    assert!(refused(&app, questions.clone()).contains("approval"));
    let card = ask(&questions);
    assert_eq!((&card["title"], strings(&card["rows"], "value")), (&json!("문항 지우기"), vec!["1".to_string(), "가 상사".into(), "지원한 이유".into(), "첫 줄\n둘째 줄 …".into()]));
    call(&app, "answer.save", json!({ "id": q, "base": "첫 줄\n둘째 줄\n셋째 줄", "text": "바뀐 답", "why": "auto" }));
    assert!(run(&questions, &card["stamp"]).unwrap_err().1.contains("changed after"));
    assert_eq!(full(&app, id)["questions"][0]["answer"], "바뀐 답");
    run(&questions, &ask(&questions)["stamp"]).unwrap();
    assert!(full(&app, id)["questions"].as_array().unwrap().is_empty());

    let events = json!({ "action": "delete_events", "ids": [e] });
    let card = ask(&events);
    assert_eq!(card["rows"][1]["value"], "가 상사 · 면접 · 2027-01-05 14:00");
    call(&app, "event.update", json!({ "id": e, "base": { "time": "14:00" }, "set": { "time": "15:00" } }));
    assert!(run(&events, &card["stamp"]).is_err());
    run(&events, &ask(&events)["stamp"]).unwrap();

    let experiences = json!({ "action": "delete_experiences", "ids": exps });
    let card = ask(&experiences);
    assert_eq!((&card["rows"][0]["value"], &card["rows"][1]["value"]), (&json!("7"), &json!("일 1\n일 2\n일 3\n일 4\n일 5\n2개 더")));
    run(&experiences, &card["stamp"]).unwrap();
    assert!(state(&app)["experiences"].as_array().unwrap().is_empty());

    let purge = json!({ "action": "purge_cards", "ids": [id] });
    assert!(tools::card(&app, EDIT, &purge, "ko").unwrap_err().1.contains("not in the trash"));
    call(&app, "card.trash", json!({ "ids": [id] }));
    let card = ask(&purge);
    call(&app, "card.restore", json!({ "ids": [id] }));
    assert!(run(&purge, &card["stamp"]).is_err());
    call(&app, "card.trash", json!({ "ids": [id] }));
    run(&purge, &ask(&purge)["stamp"]).unwrap();
    assert_eq!(state(&app)["empty"], true);

    let clear = json!({ "action": "clear_sample" });
    assert!(tools::card(&app, EDIT, &clear, "ko").is_err());
    edit(&app, json!({ "action": "load_sample" }));
    let card = ask(&clear);
    assert_eq!(strings(&card["rows"], "value"), ["12", "4"]);
    run(&clear, &card["stamp"]).unwrap();
    assert_eq!(state(&app)["empty"], true);
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = App::test("ko");
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    let asking = json!(["delete_questions", "delete_events", "delete_experiences", "purge_cards", "clear_sample"]);
    assert_eq!(tools::list(false)[3]["ask"], asking);
    let outside = tools::list(true);
    assert!(outside.len() == 7 && outside.iter().all(|t| t["ask"].is_null()));
    let actions = outside[3]["inputSchema"]["properties"]["action"]["enum"].as_array().unwrap().clone();
    assert!(actions.len() == 11 && actions.iter().all(|a| !asking.as_array().unwrap().contains(a)));
    assert_eq!(server.call(EDIT, &json!({ "action": "load_sample" }))["content"][1]["text"], json!({ "added": 16 }).to_string());
    assert_eq!(server.call(EDIT, &json!({ "action": "clear_sample" }))["isError"], true);
    assert_eq!(server.call("job_applications_nothing", &json!({}))["isError"], true);
    assert_eq!(state(&app)["total"], 12);
}

#[test]
fn tells_an_open_screen_of_every_change() {
    let app = App::test("ko");
    let rev = || call(&app, "rev", json!({}))["rev"].as_i64().unwrap();
    let mut was = rev();
    let mut raised = |what: &str| {
        let now = rev();
        assert!(now > was, "{what}");
        was = now;
    };
    let (id, q) = asked(&app, "가", "");
    raised("card.add");
    call(&app, "answer.save", json!({ "id": q, "base": "", "text": "답", "why": "auto" }));
    raised("answer.save");
    edit(&app, json!({ "action": "set_events", "card_id": id, "events": [{ "title": "면접", "date": "2027-01-05" }] }));
    raised("set_events");
    call(&app, "card.stage", json!({ "id": id, "from": "writing", "to": "submitted" }));
    raised("card.stage");
    call(&app, "card.trash", json!({ "ids": [id] }));
    raised("card.trash");
    let now = rev();
    call(&app, "card.trash", json!({ "ids": [id] }));
    call(&app, "paste.save", json!({ "text": "글", "open": true, "preview": null }));
    state(&app);
    assert_eq!(rev(), now);
    assert_eq!(call(&app, "rev", json!({})), json!({ "rev": now, "today": "2026-12-29", "drafting": null, "reading": false }));
}

#[test]
fn stays_quick_with_hundreds_of_cards() {
    let app = App::test("ko");
    app.write(|s: &Store| {
        for n in 0..500 {
            let questions = vec![json!({ "text": "문항", "limit": 700, "answer": "가나다라 ".repeat(130) }); 3];
            s.add_card(&json!({ "company": format!("회사 {n}"), "questions": questions, "events": [{ "title": "면접", "date": "2027-01-05" }] }))?;
        }
        Ok(Value::Null)
    })
    .unwrap();
    let since = Instant::now();
    assert_eq!(state(&app)["total"], 500);
    let took = since.elapsed();
    eprintln!("state with 500 cards: {took:?}");
    // The build under test is not optimized.
    assert!(took < Duration::from_millis(1500), "{took:?}");
}

#[test]
fn stays_up_on_strange_input() {
    let app = sampled();
    let odd = [Value::Null, json!(""), json!(-1), json!(i64::MAX), json!(1e300), json!("9".repeat(400)), json!("2099-12-31"), json!("2099-12-31T23:59"), json!("가#나"), json!([]), json!({}), json!([null]), json!([1]), json!(true)];
    let keys = ["id", "ids", "base", "set", "card", "cards", "card_id", "question_id", "questions", "event", "removed", "rows", "text", "was", "undo", "by", "season", "q", "now", "history_id"];
    let count = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for m in METHODS {
            let (app, odd, count) = (&app, &odd, &count);
            scope.spawn(move || {
                for v in odd {
                    let mut args = json!({});
                    let _ = app.call(m, v);
                    for k in keys {
                        args[k] = v.clone();
                        let _ = app.call(m, &json!({ k: v, "id": 1 }));
                    }
                    let _ = app.call(m, &args);
                    let card = json!({ "company": "가", "deadline": v, "wants": v, "questions": [{ "text": "나", "limit": v }], "events": [{ "title": "다", "date": v, "time": v }] });
                    let _ = app.call(m, &json!({ "card": card, "cards": [card], "source": v, "id": 1, "set": { "deadline": v, "limit": v, "wants": v }, "force": true }));
                    count.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
    });
    assert_eq!(count.load(Ordering::Relaxed), METHODS.len() * odd.len());
    let actions = tools::list(false)[3]["inputSchema"]["properties"]["action"]["enum"].clone();
    for v in &odd {
        for action in actions.as_array().unwrap() {
            for k in ["cards", "ids", "questions", "events", "experiences", "careers", "order", "text", "rev"] {
                let args = json!({ "action": action, "card_id": 1, "question_id": 1, "ids": [1], k: v });
                let _ = tools::call(&app, EDIT, &args, Some(v), false);
                let _ = tools::card(&app, EDIT, &json!({ "action": action, k: v }), "ko");
            }
        }
        for name in ["job_applications_find", "job_applications_read", "job_applications_materials"] {
            let _ = tools::call(&app, name, &json!({ "text": v, "ids": v, "season": v }), None, false);
        }
    }
    at(&app, "2026-12-29T13:00");
    assert_eq!(state(&app)["columns"].as_array().unwrap().len(), 7);
}

#[test]
fn has_a_text_for_every_error_and_card() {
    let texts = App::test("ko").env().texts;
    let mut keys: Vec<String> = ["app", "store", "tools", "board", "exchange"]
        .iter()
        .flat_map(|f| std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("src/{f}.rs"))).unwrap().split('"').map(String::from).collect::<Vec<_>>())
        .filter(|s| ["error.", "card.count", "card.more", "card.sample_"].iter().any(|p| s.starts_with(p)) && !s.contains(['`', ' ']) && s.len() > 6)
        .collect();
    keys.extend(tools::list(false)[3]["ask"].as_array().unwrap().iter().map(|a| format!("card.{}", a.as_str().unwrap())));
    keys.extend(crate::store::UNITS.iter().flat_map(|u| [format!("copy.{u}"), format!("copy.of_{u}")]));
    let missing: Vec<&String> = keys.iter().filter(|k| texts.t("ko", k, &[]) == **k).collect();
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn speaks_the_app_protocol() {
    let app = App::test("ko");
    let dir = app.env().db.parent().unwrap().to_path_buf();
    let on = app.handle("activate", &json!({ "host": { "data_dir": dir, "lang": "ko", "config": { "model": "x" }, "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    assert_eq!((on["methods"].as_array().unwrap().len(), on["tools"].as_array().unwrap().len(), app.model()), (METHODS.len() + tools::GIVES.len(), 7, "x".into()));
    let alone = App::alone(dir, Path::new(env!("CARGO_MANIFEST_DIR")));
    assert_eq!((alone.env().lang, alone.model()), ("ko".into(), "x".into()));
    for m in METHODS {
        assert_ne!(app.call(m, &json!({})).map_err(|f| f.0), Err(crate::rpc::NOT_FOUND), "{m}");
    }
}

#[test]
fn reads_the_variables_of_either_app() {
    for prefix in ["TTING_TASK_MANAGER_", "TTING_OS_"] {
        let read = |key: &str| (key == format!("{prefix}PLUGIN_DB")).then(|| prefix.into());
        assert_eq!(find_app_env("PLUGIN_DB", read).as_deref(), Some(prefix));
    }
    let empty_first = |key: &str| Some(if key.starts_with("TTING_OS_") { "os" } else { "" }.to_string());
    assert_eq!(find_app_env("PLUGIN_DB", empty_first).as_deref(), Some("os"));
    assert_eq!(find_app_env("PLUGIN_DB", |_| None), None);
}

#[test]
fn a_card_knows_when_it_stopped() {
    let app = App::test("ko");
    let id = add(&app, json!({ "company": "가", "stage": "final_fail" }));
    let mut found: Option<Card> = None;
    app.look(|s| {
        found = Some(s.card(id)?);
        Ok(Value::Null)
    })
    .unwrap();
    assert!(found.is_some_and(|c| c.stopped() && c.name() == "가"));
}

/// The app answers with this for the Resume plugin.
fn resume(app: &App, answer: Result<Value, String>) -> Value {
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        assert_eq!(*p, json!({ "id": "resume", "method": "share.careers", "args": {} }));
        answer.clone()
    }));
    call(app, "careers.read", json!({}))
}

fn job(id: &str, role: &str) -> Value {
    json!({ "id": id, "company": "들꽃상점", "role": role, "start": "2023-03", "end": "now", "did": ["단골을 늘렸다", "매출을 20% 올렸다"], "from": null })
}

fn jobs() -> Result<Value, String> {
    Ok(json!({ "careers": [job("a", "마케터"), job("b", "점장")] }))
}

#[test]
fn other_plugins_get_experiences_without_the_sample() {
    let app = sampled();
    assert_eq!(call(&app, "share.experiences", json!({})), json!({ "experiences": [] }));
    let id = call(&app, "experience.add", json!({ "rows": [{ "title": "축제 부스", "period": "3학년 봄", "body": "줄을 나눴다", "tags": ["협업"] }] }))["ids"][0].clone();
    asked(&app, "가", "비밀 답");
    let want = json!({ "id": id.to_string(), "title": "축제 부스", "period": "3학년 봄", "body": "줄을 나눴다", "from": null });
    assert_eq!(call(&app, "share.experiences", json!({})), json!({ "experiences": [want] }));
}

#[test]
fn takes_only_the_picked_jobs_and_each_once() {
    let app = App::test("ko");
    call(&app, "experience.add", json!({ "rows": [{ "title": "내 것", "body": "그대로" }] }));
    let seen = resume(&app, jobs());
    assert_eq!(seen["rows"][0], json!({ "id": "a", "title": "들꽃상점 · 마케터", "period": "2023-03 - 현재", "body": "단골을 늘렸다\n매출을 20% 올렸다", "cut": false }));
    assert_eq!(state(&app)["experiences"].as_array().unwrap().len(), 1, "reading adds nothing");
    let ids = call(&app, "careers.take", json!({ "ids": ["a"] }))["ids"].clone();
    let all = state(&app)["experiences"].clone();
    assert_eq!(strings(&all, "title"), ["들꽃상점 · 마케터", "내 것"]);
    assert_eq!((&all[0]["from"], &all[1]["from"]), (&json!({ "plugin": "resume", "id": "a" }), &Value::Null));
    for wrong in [json!(["a"]), json!(["b", "a"]), json!(["b", "b"]), json!(["x"])] {
        assert_eq!(fails(&app, "careers.take", json!({ "ids": wrong })), "error.take");
    }
    let removed = call(&app, "experience.delete", json!({ "ids": ids }))["removed"].clone();
    call(&app, "experience.restore", json!({ "removed": removed }));
    assert_eq!(state(&app)["experiences"][0]["from"]["id"], "a", "an undo keeps where it is from");
    call(&app, "experience.delete", json!({ "ids": ids }));
    call(&app, "careers.take", json!({ "ids": ["a", "b"] }));
    assert_eq!(call(&app, "experience.restore", json!({ "removed": removed }))["n"], 0, "taken again meanwhile");
    assert_eq!(call(&app, "share.experiences", json!({}))["experiences"][0]["from"], json!({ "plugin": "resume", "id": "a" }));
}

#[test]
fn does_not_take_its_own_experiences_back() {
    let app = App::test("ko");
    let mut mine = job("c", "부스 운영");
    mine["from"] = json!({ "plugin": "job_applications", "id": "7" });
    let mut other = job("d", "점장");
    other["from"] = json!({ "plugin": "somewhere", "id": "7" });
    assert_eq!(strings(&resume(&app, Ok(json!({ "careers": [mine, other] })))["rows"], "id"), ["d"]);
    assert_eq!(resume(&app, Ok(json!({ "careers": [mine] }))), Value::Null);
}

#[test]
fn says_when_a_job_is_too_long() {
    let app = App::test("ko");
    let mut long = job("a", &"긴".repeat(80));
    long["did"] = json!(vec!["가".repeat(499); 9]);
    let row = resume(&app, Ok(json!({ "careers": [long] })))["rows"][0].clone();
    assert_eq!((&row["cut"], row["body"].as_str().unwrap().chars().count()), (&json!(true), 6 * 500 - 1));
    let mut bare = job("b", "");
    bare["did"] = json!([]);
    assert_eq!(resume(&app, Ok(json!({ "careers": [bare, { "id": 3 }, null] })))["rows"][0]["body"], "들꽃상점");
    call(&app, "careers.take", json!({ "ids": ["b"] }));
}

#[test]
fn an_earlier_answer_stands_in_only_while_the_resume_is_there() {
    let app = App::test("ko");
    let late = || Err("host.plugins.call timed out".to_string());
    assert_eq!(resume(&app, late()), Value::Null);
    resume(&app, jobs());
    let seen = resume(&app, late());
    assert_eq!((seen["rows"].as_array().unwrap().len(), &seen["read_on"]), (2, &json!("2026-12-29")));
    for gone in ["plugin resume is not running", "forbidden: resume does not provide share.careers", "forbidden: resume 0.2.0 is not in range \"^0.1\""] {
        resume(&app, jobs());
        assert_eq!(resume(&app, Err(gone.into())), Value::Null, "{gone}");
        assert_eq!(resume(&app, late()), Value::Null, "nothing is kept after {gone}");
        assert_eq!(fails(&app, "careers.take", json!({ "ids": ["a"] })), "error.take");
    }
}

#[test]
fn a_tool_takes_jobs_like_the_screen() {
    let app = App::test("ko");
    let read = || tools::call(&app, "job_applications_from_resume", &json!({}), None, false).unwrap()["result"].clone();
    assert_eq!(read(), json!({ "careers": [] }));
    resume(&app, jobs());
    assert_eq!(edit(&app, json!({ "action": "take_careers", "careers": ["b"] }))["ids"].as_array().unwrap().len(), 1);
    assert_eq!((&read()["careers"][0]["taken"], &read()["careers"][1]["taken"]), (&json!(false), &json!(true)));
    assert!(refused(&app, json!({ "action": "take_careers", "careers": ["b"] })).contains("job_applications_from_resume"));
}

#[test]
fn keeps_experiences_of_the_first_version() {
    let app = App::test("ko");
    let path = app.env().db;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch(include_str!("../migrations/0001_init.sql")).unwrap();
    old.execute_batch("PRAGMA user_version = 1; INSERT INTO experiences (title, body, created_at, updated_at) VALUES ('하나', '한 일', '2026-12-01T09:00:00.000', '2026-12-01T09:00:00.000'), ('둘', '또 한 일', '2026-12-02T09:00:00.000', '2026-12-02T09:00:00.000')").unwrap();
    drop(old);
    let kept = state(&app)["experiences"].clone();
    assert_eq!((strings(&kept, "title"), &kept[0]["from"]), (vec!["둘".to_string(), "하나".into()], &Value::Null));
    resume(&app, jobs());
    call(&app, "careers.take", json!({ "ids": ["a"] }));
    assert_eq!(state(&app)["experiences"].as_array().unwrap().len(), 3);
}

#[test]
fn other_plugins_get_the_dates_of_applications_that_go_on() {
    let app = sampled();
    assert_eq!(call(&app, "share.dates", json!({})), json!({ "dates": [] }));
    let card = |stage: &str| {
        let events = json!([{ "title": "면접", "kind": "interview", "date": "2027-01-05", "time": "10:00", "note": "비밀 메모" }]);
        add(&app, json!({ "company": stage, "stage": stage, "memo": "비밀 메모", "deadline": { "kind": "date", "date": "2027-01-02", "time": "18:00" }, "events": events }))
    };
    let ids: Vec<i64> = crate::store::STAGES.into_iter().map(card).collect();
    add(&app, json!({ "company": "상시", "deadline": { "kind": "always" } }));
    let dates = || call(&app, "share.dates", json!({}))["dates"].clone();
    let all = dates();
    assert_eq!(all[0], json!({ "id": format!("card-{}", ids[0]), "kind": "deadline", "company": "writing", "title": null, "date": "2027-01-02", "time": "18:00" }));
    assert_eq!((&all[1]["kind"], &all[1]["title"], &all[1]["date"], &all[1]["time"]), (&json!("interview"), &json!("면접"), &json!("2027-01-05"), &json!("10:00")));
    let mut on = strings(&all, "company");
    on.sort();
    assert_eq!(on, ["doc_pass", "first_pass", "second_pass", "submitted", "writing", "writing"]);
    assert!(!all.to_string().contains("비밀"));
    call(&app, "card.trash", json!({ "ids": [ids[0]] }));
    assert_eq!(dates().as_array().unwrap().len(), 4);
}

#[test]
fn gives_the_same_through_the_tools() {
    let app = sampled();
    call(&app, "experience.add", json!({ "rows": [{ "title": "축제 부스", "period": "3학년 봄", "body": "줄을 나눴다", "tags": ["협업"] }] }));
    add(&app, json!({ "company": "가", "memo": "비밀 메모", "deadline": { "kind": "date", "date": "2027-01-02" } }));
    let on = app.handle("activate", &json!({ "host": { "data_dir": app.env().db.parent(), "db_path": app.env().db, "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    for (name, old, said) in [("job_applications_own_experiences", "share.experiences", "1 experiences."), ("job_applications_open_dates", "share.dates", "1 dates.")] {
        assert!(tools::GIVES.contains(&name) && on["methods"].as_array().unwrap().contains(&json!(name)), "{name}");
        let tool = on["tools"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
        assert_eq!(call(&app, name, json!({})), json!({ "summary": said, "result": call(&app, old, json!({})) }));
        assert!(app.call(name, &json!({ "q": "가" })).unwrap_err().1.contains("takes nothing else, not `q`"));
    }
}
