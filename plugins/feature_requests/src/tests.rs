//! The whole way through, with a stand-in for the AI.
use crate::app::App;
use crate::rpc::{Out, lock};
use crate::{LANGS, mcp, samples, tools};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::sleep;
use std::time::Duration;

fn call(app: &Arc<App>, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method} {args}: {}", e.1))
}

fn fails(app: &Arc<App>, method: &str, args: Value) -> String {
    app.call(method, &args).expect_err(method).1
}

fn answers(app: &App, f: impl Fn(&Value) -> Result<Value, String> + Send + Sync + 'static) {
    *lock(&app.host.stand_in) = Some(Arc::new(f));
}

fn settled(app: &Arc<App>) {
    for _ in 0..500 {
        if app.reading().is_none() {
            return;
        }
        sleep(Duration::from_millis(10));
    }
    panic!("still reading");
}

fn titles(v: &Value) -> Vec<&str> {
    v["rows"].as_array().unwrap().iter().map(|r| r["title"].as_str().unwrap()).collect()
}

fn id_of(app: &Arc<App>, title: &str) -> i64 {
    call(app, "requests.list", json!({ "status": "all" }))["rows"].as_array().unwrap().iter().find(|r| r["title"] == title).unwrap_or_else(|| panic!("{title}"))["id"].as_i64().unwrap()
}

fn entry(quote: &str, person: &str, company: &str, priority: &str) -> Value {
    json!({ "quote": quote, "person": person, "company": company, "priority": priority, "row": 0 })
}

fn found(candidate: &str, title: &str, evidence: Value) -> Value {
    json!({ "existing_request": candidate, "title": title, "description": "", "area": "일정", "reason": "까닭이에요.", "evidence": evidence })
}

/// What a good model says about the example text.
fn sample_answer(input: &Value) -> Result<Value, String> {
    let excel = input["existing_requests"].as_array().unwrap().iter().find(|c| c["title"] == "목록을 엑셀로 내보내기").map(|c| c["id"].as_str().unwrap().to_string()).unwrap_or_default();
    Ok(json!({ "requests": [
        found(&excel, "", json!([entry("매주 월요일마다 재고 목록을 손으로 엑셀에\n옮겨 적고 있어요.", "유나", "고래물류", "must"), entry("예약표를 표 파일로 내려받고 싶어요.", "이안", "토끼풀의원", "nice")])),
        found("", "일정에 사진 붙이기", json!([entry("현장 사진을 일정에 붙일 수 있으면 좋겠어요.", "태오", "종이배건설", "nice"), entry("지어낸 말이에요.", "태오", "종이배건설", "nice")])),
        found("r999", "바뀐 일정 색 표시", json!([entry("일정이 바뀌면 달력에서 색으로 표시해 주세요.", "하린", "없는회사", "urgent")])),
        found("", "지어낸 요청", json!([entry("없는 문장", "", "", "")])),
    ] }))
}

fn with_samples() -> (Arc<App>, String) {
    let app = App::test();
    answers(&app, sample_answer);
    let text = call(&app, "samples.add", json!({}))["text"].as_str().unwrap().to_string();
    (app, text)
}

fn read_sample() -> Arc<App> {
    let (app, text) = with_samples();
    call(&app, "inbox.read", json!({ "text": text, "kind": "chat" }));
    settled(&app);
    app
}

#[test]
fn the_example_stands_in_the_same_order_in_every_language() {
    let ko = ["휴대폰 알림 켜고 끄기", "목록을 엑셀로 내보내기", "여러 지점 재고 한 번에 보기", "어두운 화면", "직원마다 권한 나누기"];
    let (app, _) = with_samples();
    assert_eq!(titles(&call(&app, "requests.list", json!({}))), ko);
    assert_eq!(titles(&call(&app, "requests.list", json!({ "sort": "revenue" }))), [ko[2], ko[4], ko[0], ko[1], ko[3]]);
    assert_eq!(call(&app, "samples.add", json!({}))["added"], false);
    let shape = |app: &Arc<App>, sort: &str| -> Vec<(i64, i64, i64, i64)> {
        let v = call(app, "requests.list", json!({ "status": "all", "sort": sort }));
        v["rows"].as_array().unwrap().iter().map(|r| (r["votes"].as_i64().unwrap(), r["revenue_unknown"].as_i64().unwrap(), r["must"].as_i64().unwrap(), r["evidence"].as_i64().unwrap())).collect()
    };
    assert_eq!(shape(&app, "votes")[..2], [(4, 1, 0, 4), (3, 0, 1, 3)]);
    for lang in LANGS {
        let other = App::test();
        other.speak(lang);
        call(&other, "samples.add", json!({}));
        for sort in ["votes", "revenue", "recent"] {
            assert_eq!(shape(&other, sort), shape(&app, sort), "{lang} {sort}");
        }
        assert!(samples::is_text(&crate::calc::squeeze(samples::text(lang))));
    }
}

#[test]
fn finds_requests_and_moves_them_up_once_approved() {
    let app = read_sample();
    let cards = call(&app, "inbox.list", json!({}));
    let cards = cards.as_array().unwrap();
    assert_eq!(cards.iter().map(|c| c["kind"].as_str().unwrap()).collect::<Vec<_>>(), ["new", "new", "attach"]);
    let color = &cards[0];
    assert_eq!((color["title"].as_str().unwrap(), color["evidence"][0]["company"].as_str().unwrap(), color["evidence"][0]["priority"].as_str().unwrap()), ("바뀐 일정 색 표시", "", ""));
    let excel = &cards[2];
    assert_eq!((excel["request"]["title"].as_str().unwrap(), excel["evidence"].as_array().unwrap().len()), ("목록을 엑셀로 내보내기", 2));
    let text = &call(&app, "inbox.texts", json!({}))[0];
    assert_eq!((&text["state"], &text["attached"], &text["made"], &text["dropped"]), (&json!("done"), &json!(1), &json!(2), &json!(2)));

    let v = call(&app, "inbox.approve", json!({ "ids": [excel["id"]] }));
    let change = &v["changes"][0];
    assert_eq!(change["votes"], json!({ "before": 3, "after": 5 }));
    assert_eq!(change["rank"], json!({ "before": 2, "after": 1 }));
    assert_eq!(change["revenue"], json!({ "before": 80_000_000, "after": 200_000_000 }));
    assert_eq!(titles(&call(&app, "requests.list", json!({ "sort": "revenue" })))[1], "목록을 엑셀로 내보내기");
    assert_eq!(fails(&app, "inbox.approve", json!({ "ids": [excel["id"]] })), "error.not_waiting");

    call(&app, "inbox.undo", json!({ "ids": [excel["id"]] }));
    let rows = call(&app, "requests.list", json!({}));
    assert_eq!((&rows["rows"][1]["votes"], call(&app, "inbox.list", json!({})).as_array().unwrap().len()), (&json!(3), 3));

    let v = call(&app, "inbox.approve", json!({ "ids": [color["id"]] }));
    assert_eq!((&v["changes"][0]["new"], &v["changes"][0]["rank"]["before"]), (&json!(true), &Value::Null));
    let made = v["changes"][0]["id"].clone();
    call(&app, "inbox.undo", json!({ "ids": [color["id"]] }));
    assert_eq!(fails(&app, "requests.get", json!({ "id": made })), "error.no_request");
    let v = call(&app, "inbox.approve", json!({ "ids": cards.iter().map(|c| c["id"].clone()).collect::<Vec<_>>() }));
    assert_eq!((v["changes"].as_array().unwrap().len(), &v["changes"][0]["title"]), (3, &json!("목록을 엑셀로 내보내기")));
}

#[test]
fn an_undone_approval_follows_the_evidence() {
    let app = read_sample();
    let cards = call(&app, "inbox.list", json!({}));
    let (color, photo, excel) = (cards[0]["id"].clone(), cards[1]["id"].clone(), cards[2]["id"].clone());
    call(&app, "inbox.approve", json!({ "ids": [color, photo, excel] }));
    let (from, into, dark) = (id_of(&app, "목록을 엑셀로 내보내기"), id_of(&app, "여러 지점 재고 한 번에 보기"), id_of(&app, "바뀐 일정 색 표시"));
    call(&app, "requests.merge", json!({ "into": into, "from": from }));
    let merged = call(&app, "requests.get", json!({ "id": into }));
    assert_eq!((merged["evidence"].as_array().unwrap().len(), &merged["history"][0]["was"]["title"]), (7, &json!("목록을 엑셀로 내보내기")));
    call(&app, "inbox.undo", json!({ "ids": [excel] }));
    assert_eq!(call(&app, "requests.get", json!({ "id": into }))["evidence"].as_array().unwrap().len(), 5);
    assert_eq!(call(&app, "inbox.list", json!({}))[0]["request"]["id"], into);
    call(&app, "requests.remove", json!({ "id": dark }));
    assert_eq!(fails(&app, "inbox.undo", json!({ "ids": [color] })), "error.request_gone");
    // What waited to join a deleted request becomes a new one of its title.
    call(&app, "requests.remove", json!({ "id": into }));
    let card = call(&app, "inbox.list", json!({}))[0].clone();
    assert_eq!((&card["kind"], &card["title"]), (&json!("new"), &json!("여러 지점 재고 한 번에 보기")));
}

#[test]
fn cards_can_be_changed_before_they_are_approved() {
    let app = read_sample();
    let cards = call(&app, "inbox.list", json!({}));
    let (color, photo, excel) = (cards[0]["id"].clone(), cards[1]["id"].clone(), cards[2]["id"].clone());
    let target = id_of(&app, "목록을 엑셀로 내보내기");
    call(&app, "inbox.attach", json!({ "ids": [color, photo], "to": target }));
    let now = call(&app, "inbox.list", json!({}));
    assert_eq!((now.as_array().unwrap().len(), now[0]["evidence"].as_array().unwrap().len()), (1, 4));
    let card = now[0]["id"].clone();
    let _ = excel;
    for q in now[0]["evidence"].as_array().unwrap() {
        call(&app, "inbox.remove_evidence", json!({ "quote_id": q["id"] }));
    }
    assert_eq!(call(&app, "inbox.list", json!({})), json!([]));
    call(&app, "inbox.restore", json!({ "ids": [card] }));
    call(&app, "inbox.as_new", json!({ "ids": [card] }));
    let one = call(&app, "inbox.list", json!({}))[0].clone();
    assert_eq!((&one["kind"], one["title"].as_str().unwrap()), (&json!("new"), crate::calc::title_of(one["evidence"][0]["quote"].as_str().unwrap()).as_str()));
    call(&app, "inbox.edit", json!({ "id": card, "title": "새 제목", "area": " 데이터 " }));
    assert_eq!(call(&app, "inbox.list", json!({}))[0]["area"], "데이터");
}

#[test]
fn the_reason_goes_once_a_person_moves_the_card() {
    let app = read_sample();
    let cards = call(&app, "inbox.list", json!({}));
    let (color, photo, excel) = (cards[0]["id"].clone(), cards[1]["id"].clone(), cards[2]["id"].clone());
    let reason = |id: &Value| {
        let cards = call(&app, "inbox.list", json!({}));
        cards.as_array().unwrap().iter().find(|c| c["id"] == *id).unwrap()["reason"].as_str().unwrap().to_string()
    };
    let (own, phone) = (id_of(&app, "목록을 엑셀로 내보내기"), id_of(&app, "휴대폰 알림 켜고 끄기"));
    call(&app, "inbox.edit", json!({ "id": color, "title": "새 제목", "area": "화면" }));
    assert_eq!(reason(&color), "까닭이에요.");
    call(&app, "inbox.attach", json!({ "ids": [excel], "to": own }));
    assert_eq!(reason(&excel), "까닭이에요.");
    call(&app, "inbox.as_new", json!({ "ids": [excel] }));
    assert_eq!(reason(&excel), "");
    call(&app, "inbox.attach", json!({ "ids": [photo], "to": phone }));
    assert_eq!(reason(&photo), "");
}

#[test]
fn the_example_goes_away_and_leaves_what_the_person_added() {
    let app = read_sample();
    let cards = call(&app, "inbox.list", json!({}));
    call(&app, "inbox.approve", json!({ "ids": [cards[2]["id"], cards[1]["id"]] }));
    let dark = id_of(&app, "어두운 화면");
    call(&app, "requests.add_evidence", json!({ "id": dark, "quote": "눈이 부셔요", "person": "나래", "company": "고래물류" }));
    assert_eq!(fails(&app, "requests.add_evidence", json!({ "id": dark, "quote": " 눈이  부셔요", "person": "나래", "company": "㈜고래물류" })), "error.same_evidence");
    call(&app, "requests.add", json!({ "title": "내 요청" }));
    call(&app, "samples.remove", json!({}));
    let left = call(&app, "requests.list", json!({ "status": "all" }));
    assert_eq!(titles(&left), ["어두운 화면", "내 요청"]);
    assert_eq!((&left["rows"][0]["votes"], &left["rows"][0]["evidence"]), (&json!(1), &json!(1)));
    let firms = call(&app, "companies.list", json!({}));
    assert_eq!((firms.as_array().unwrap().len(), &firms[0]["name"], &firms[0]["revenue"]), (1, &json!("고래물류"), &Value::Null));
    assert_eq!((call(&app, "inbox.list", json!({})), call(&app, "inbox.texts", json!({}))), (json!([]), json!([])));
    assert_eq!(call(&app, "base.meta", json!({}))["samples"]["on"], false);
}

#[test]
fn reading_goes_on_where_it_stopped() {
    let app = App::test();
    static ASKED: AtomicUsize = AtomicUsize::new(0);
    answers(&app, |input| {
        let n = ASKED.fetch_add(1, Ordering::Relaxed);
        // The second piece fails twice, then works.
        if n == 1 || n == 2 {
            return Err("busy".into());
        }
        let known = input["existing_requests"].as_array().unwrap().first().map(|c| c["id"].as_str().unwrap().to_string()).unwrap_or_default();
        Ok(json!({ "requests": [found(&known, "글씨 키우기", json!([entry(if n == 0 { "앞글" } else { "뒷글" }, "", "", "")]))] }))
    });
    let text = format!("앞글 {}\n\n뒷글 끝", "가".repeat(5998));
    call(&app, "inbox.read", json!({ "text": text }));
    settled(&app);
    let state = |app: &Arc<App>| call(app, "inbox.texts", json!({}))[0].clone();
    assert_eq!((state(&app)["state"].as_str().unwrap(), state(&app)["done"].as_i64()), ("failed", Some(1)));
    // The same text again goes on instead of starting over.
    assert_eq!(call(&app, "inbox.read", json!({ "text": text }))["resumed"], true);
    settled(&app);
    assert_eq!((state(&app)["state"].as_str().unwrap(), state(&app)["made"].as_i64()), ("done", Some(1)));
    let cards = call(&app, "inbox.list", json!({}));
    assert_eq!((cards.as_array().unwrap().len(), cards[0]["evidence"].as_array().unwrap().len()), (1, 2));
    assert_eq!(call(&app, "inbox.read", json!({ "text": format!("  {text} ") }))["already"], true);
    assert_eq!(fails(&app, "inbox.read", json!({ "text": "가".repeat(20_001) })), "error.text_long");

    answers(&app, |_| {
        sleep(Duration::from_millis(300));
        Ok(json!({ "requests": [found("", "늦은 답", json!([entry("새 글", "", "", "")]))] }))
    });
    call(&app, "inbox.read", json!({ "text": "새 글" }));
    assert_eq!(fails(&app, "inbox.read", json!({ "text": "다른 글" })), "error.reading");
    call(&app, "inbox.stop", json!({}));
    assert_eq!(state(&app)["state"], "stopped");
    sleep(Duration::from_millis(500));
    assert_eq!(call(&app, "inbox.list", json!({})).as_array().unwrap().len(), 1);
    call(&app, "inbox.remove_text", json!({ "id": state(&app)["id"] }));
}

#[test]
fn reads_files_row_by_row() {
    let app = App::test();
    answers(&app, |input| {
        assert_eq!(input["rows"][0]["company"], "고래물류");
        Ok(json!({ "requests": [found("", "사진 붙이기", json!([{ "quote": "사진을 붙이고 싶어요", "person": "엉뚱", "company": "", "priority": "nice", "row": 7 }]))] }))
    });
    let csv = "회사,이름,내용,매출\n고래물류,유나,안녕하세요,\"1,000\"\n종이배건설,태오,사진을  붙이고 싶어요,2000\n,,,\n솜사탕,하린,,5";
    let look = call(&app, "inbox.csv", json!({ "csv": csv }));
    assert_eq!((&look["rows"], &look["blank"], &look["seen"]), (&json!(2), &json!(1), &json!(0)));
    call(&app, "inbox.read", json!({ "csv": csv, "map": look["map"], "name": "a.csv" }));
    settled(&app);
    let card = call(&app, "inbox.list", json!({}))[0].clone();
    let e = &card["evidence"][0];
    assert_eq!((&e["person"], &e["company"], &e["row"]), (&json!("태오"), &json!("종이배건설"), &json!(2)));
    assert_eq!(call(&app, "inbox.texts", json!({}))[0]["quiet_rows"], 1);
    call(&app, "inbox.approve", json!({ "ids": [card["id"]] }));
    assert_eq!(call(&app, "companies.list", json!({}))[0]["revenue"], 200_000);
    assert_eq!(call(&app, "inbox.csv", json!({ "csv": csv }))["seen"], 2);
    assert_eq!(call(&app, "inbox.read", json!({ "csv": csv }))["already"], true);
}

#[test]
fn sums_up_evidence() {
    let (app, _) = with_samples();
    let excel = id_of(&app, "목록을 엑셀로 내보내기");
    answers(&app, |input| {
        assert_eq!(input["evidence"].as_array().unwrap().len(), 3);
        Ok(json!({ "problem": "표로 못 받아요.", "splits": [{ "text": "주기가 달라요.", "evidence": ["e1", "e1", "e9"] }, { "text": "근거 없음", "evidence": ["e9"] }], "questions": ["얼마나 자주 쓰나요?"] }))
    });
    let v = tools::call(&app, "edit_feature_request", &json!({ "action": "summarize", "id": excel, "save": true }), None, false).unwrap();
    let summary = &v["result"]["summary"];
    assert_eq!((summary["splits"].as_array().unwrap().len(), summary["splits"][0]["evidence"].as_array().unwrap().len(), &summary["used"]), (1, 1, &json!(3)));
    assert!(v["result"]["description"].as_str().unwrap().ends_with("- 얼마나 자주 쓰나요?"), "{v}");
    assert_eq!(call(&app, "requests.get", json!({ "id": excel }))["summary_old"], false);
    call(&app, "requests.add_evidence", json!({ "id": excel, "quote": "저도요" }));
    assert_eq!(call(&app, "requests.get", json!({ "id": excel }))["summary_old"], true);
    answers(&app, |_| Err("no".into()));
    assert!(tools::call(&app, "edit_feature_request", &json!({ "action": "summarize", "id": excel }), None, false).is_err());
    let after = call(&app, "requests.get", json!({ "id": excel }));
    assert_eq!((&after["summary_state"], &after["summary"]["problem"]), (&json!("failed"), &json!("표로 못 받아요.")));
}

#[test]
fn changes_keep_their_history() {
    let (app, _) = with_samples();
    let (dark, excel) = (id_of(&app, "어두운 화면"), id_of(&app, "목록을 엑셀로 내보내기"));
    let v = call(&app, "requests.update", json!({ "id": dark, "status": "done", "area": "  데이터" }));
    assert_eq!((&v["history"][0], &v["area"], &v["title"]), (&json!({ "at": v["history"][0]["at"], "what": "status", "was": "open", "now": "done" }), &json!("데이터"), &json!("어두운 화면")));
    assert_eq!(fails(&app, "requests.update", json!({ "id": dark, "status": "nope" })), "error.bad_status");
    assert_eq!(call(&app, "requests.similar", json!({ "title": "엑셀 내보내기" }))[0]["id"], excel);
    let e = call(&app, "requests.get", json!({ "id": excel }))["evidence"][0]["id"].clone();
    let moved = call(&app, "requests.move_evidence", json!({ "evidence_id": e }));
    let split = call(&app, "requests.get", json!({ "id": moved["to"] }));
    assert_eq!((&split["votes"], &split["area"]), (&json!(1), &json!("데이터")));
    assert_eq!(fails(&app, "companies.save", json!({ "name": "주식회사 고래물류", "revenue": "1" })), "error.company_exists");
    assert_eq!(fails(&app, "companies.save", json!({ "name": "새 회사", "revenue": "-5" })), "error.money");
    let whale = call(&app, "companies.list", json!({})).as_array().unwrap().iter().find(|c| c["name"] == "고래물류").unwrap()["id"].clone();
    assert_eq!(fails(&app, "companies.remove", json!({ "id": whale })), "error.company_used");
    let v = call(&app, "companies.paste", json!({ "text": "고래물류\t2.000,50\n새 회사, 100\n빈칸" }));
    assert_eq!((&v["new"], &v["changed"], v["bad"].as_array().unwrap().len()), (&json!(1), &json!(1), 1));
}

#[test]
fn tools_do_what_the_screens_do() {
    let (app, text) = with_samples();
    let tool = |name: &str, args: Value| -> Out<Value> { tools::call(&app, name, &args, None, false) };
    let list = tool("feature_requests_list", json!({ "sort": "revenue", "limit": 2 })).unwrap();
    assert_eq!((&list["result"]["total"], &list["result"]["rows"][0]["revenue"], &list["result"]["currency"]), (&json!(5), &json!(3_200_000), &json!("KRW")));
    tool("edit_feature_request_text", json!({ "action": "add", "text": text })).unwrap();
    settled(&app);
    let inbox = tool("feature_requests_inbox", json!({})).unwrap();
    assert_eq!((inbox["result"]["rows"].as_array().unwrap().len(), &inbox["result"]["latest_text"]["state"]), (3, &json!("done")));
    assert!(tool("edit_feature_request_text", json!({ "action": "add", "text": text })).unwrap()["summary"].as_str().unwrap().contains("again"));
    assert!(tool("feature_requests_get", json!({ "id": 999 })).unwrap_err().1.contains("feature_requests_list"));
    assert!(tool("edit_feature_request", json!({ "action": "update", "id": 1, "save": true })).unwrap_err().1.contains("does not take"));

    let (from, into) = (id_of(&app, "어두운 화면"), id_of(&app, "목록을 엑셀로 내보내기"));
    let args = json!({ "action": "merge", "id": into, "from": from });
    assert!(tool("edit_feature_request", args.clone()).unwrap_err().1.contains("approval"));
    let card = tools::card(&app, "edit_feature_request", &args, "ko").unwrap();
    assert!(card["rows"].as_array().unwrap().iter().any(|r| r["value"] == "950,000원"), "{card}");
    tools::call(&app, "edit_feature_request", &args, card.get("stamp"), false).unwrap();
    assert!(tools::call(&app, "edit_feature_request", &args, card.get("stamp"), false).is_err());
    for (tool, args) in [
        ("edit_feature_request", json!({ "action": "delete", "id": into })),
        ("edit_feature_request_evidence", json!({ "action": "delete", "evidence_id": 1 })),
        ("edit_feature_request_text", json!({ "action": "delete", "text_id": 1 })),
        ("feature_requests_samples", json!({ "action": "remove" })),
    ] {
        let card = tools::card(&app, tool, &args, "fr").unwrap();
        assert!(!card.to_string().contains("card.") && !card.to_string().contains("kind."), "{card}");
        tools::call(&app, tool, &args, card.get("stamp"), false).unwrap_or_else(|e| panic!("{tool} {args} {}", e.1));
    }
    tool("edit_feature_request_company", json!({ "action": "save", "companies": [{ "name": "새 회사", "revenue": 12.5 }] })).unwrap();
    let firm = call(&app, "companies.list", json!({}))[0].clone();
    assert_eq!(firm["revenue"], 1250);
    assert!(tools::card(&app, "edit_feature_request_company", &json!({ "action": "delete", "company_id": firm["id"] }), "ko").is_ok());
}

#[test]
fn outside_the_app_there_is_neither_model_nor_card() {
    let (app, _) = with_samples();
    let list = mcp::handle(&app, &json!({ "id": 1, "method": "tools/list" })).unwrap();
    let all = list["result"]["tools"].as_array().unwrap();
    assert!(all.iter().all(|t| t["ask"].is_null() && t["covers"].is_null() && t["name"] != "edit_feature_request_text"));
    let actions = |name: &str| all.iter().find(|t| t["name"] == name).unwrap()["inputSchema"]["properties"]["action"]["enum"].clone();
    assert_eq!((actions("edit_feature_request"), actions("edit_feature_request_evidence")), (json!(["create", "update", "save_summary"]), json!(["add", "update", "move"])));
    let ask = |args: Value| mcp::handle(&app, &json!({ "id": 2, "method": "tools/call", "params": args })).unwrap()["result"].clone();
    assert_eq!(ask(json!({ "name": "feature_requests_samples", "arguments": { "action": "remove" } }))["isError"], true);
    assert!(ask(json!({ "name": "feature_requests_list", "arguments": {} }))["content"][1]["text"].as_str().unwrap().contains("엑셀"));
    assert!(mcp::handle(&app, &json!({ "method": "notifications/initialized" })).is_none());
}

#[test]
fn undoing_keeps_what_the_person_wrote() {
    let app = App::test();
    answers(&app, |_| Ok(json!({ "requests": [found("", "사진", json!([entry("사진 붙이고 싶어요", "", "", "")]))] })));
    call(&app, "inbox.read", json!({ "text": "사진 붙이고 싶어요" }));
    settled(&app);
    let card = call(&app, "inbox.list", json!({}))[0]["id"].clone();
    let made = call(&app, "inbox.approve", json!({ "ids": [card] }))["changes"][0]["id"].clone();
    call(&app, "requests.update", json!({ "id": made, "title": "고친 제목", "body": "길게 쓴 설명", "area": "화면" }));
    call(&app, "inbox.undo", json!({ "ids": [card] }));
    let back = call(&app, "inbox.list", json!({}))[0].clone();
    assert_eq!((&back["title"], &back["body"], &back["area"]), (&json!("고친 제목"), &json!("길게 쓴 설명"), &json!("화면")));
}

#[test]
fn a_short_title_in_the_text_is_among_the_candidates() {
    let app = App::test();
    call(&app, "requests.add", json!({ "title": "다크 모드" }));
    for i in 0..200 {
        call(&app, "requests.add", json!({ "title": format!("재고 목록과 일정 목록을 한 화면에서 같이 보기 {i}") }));
    }
    answers(&app, |input| {
        let known = input["existing_requests"].as_array().unwrap();
        let dark = known.iter().find(|c| c["title"] == "다크 모드").map(|c| c["id"].as_str().unwrap()).unwrap_or_default();
        Ok(json!({ "requests": [found(dark, "새 요청", json!([entry("다크 모드 넣어 주세요.", "", "", "")]))] }))
    });
    call(&app, "inbox.read", json!({ "text": "다크 모드 넣어 주세요. 그리고 재고 목록과 일정 목록을 매번 따로 열어 한 화면에서 못 보고 있어요." }));
    settled(&app);
    assert_eq!(call(&app, "inbox.list", json!({}))[0]["request"]["title"], "다크 모드");
}

#[test]
fn outside_the_app_the_settings_are_the_ones_of_the_app() {
    let (app, dir) = (App::test(), std::path::Path::new(env!("CARGO_MANIFEST_DIR")));
    let data = std::env::temp_dir().join(format!("feature-requests-kept-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let outside = App::alone(&data, dir);
    let currency = || {
        let told = mcp::handle(&outside, &json!({ "id": 1, "method": "tools/call", "params": { "name": "feature_requests_companies", "arguments": {} } })).unwrap();
        serde_json::from_str::<Value>(told["result"]["content"][1]["text"].as_str().unwrap()).unwrap()["currency"].clone()
    };
    app.handle("activate", &json!({ "host": { "data_dir": data, "dir": dir, "lang": "en", "config": { "currency": "KRW" } } })).unwrap();
    assert_eq!(currency(), "KRW");
    app.handle("config_changed", &json!({ "config": { "currency": "auto" } })).unwrap();
    app.handle("lang_changed", &json!({ "lang": "ja" })).unwrap();
    assert_eq!(currency(), "JPY");
}

#[test]
fn an_approval_is_undone_after_its_request_was_merged() {
    let app = App::test();
    answers(&app, |_| Ok(json!({ "requests": [found("", "사진", json!([entry("사진 붙이고 싶어요", "", "", "")]))] })));
    call(&app, "inbox.read", json!({ "text": "사진 붙이고 싶어요" }));
    settled(&app);
    let card = call(&app, "inbox.list", json!({}))[0]["id"].clone();
    let made = call(&app, "inbox.approve", json!({ "ids": [card] }))["changes"][0]["id"].clone();
    let into = call(&app, "requests.add", json!({ "title": "일정 꾸미기" }))["id"].clone();
    call(&app, "requests.merge", json!({ "into": into, "from": made }));
    call(&app, "inbox.undo", json!({ "ids": [card] }));
    assert_eq!(call(&app, "inbox.list", json!({}))[0]["title"], "사진");
}

#[test]
fn every_method_and_every_table_has_its_tool() {
    let said = tools::contract();
    let list = said["tools"].as_array().unwrap();
    let covered: Vec<&str> = list.iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    let all: Vec<String> = crate::app::METHODS.iter().flat_map(|(s, m)| m.iter().map(move |m| format!("{s}.{m}"))).collect();
    for m in &all {
        assert!(covered.contains(&m.as_str()) != said["left_out"][m].is_string(), "{m} belongs either to a tool or to `left_out`");
    }
    assert!(covered.iter().all(|m| all.iter().any(|x| x == m)));
    assert_eq!(said["asks"], json!(["companies.remove", "inbox.remove_text", "requests.merge", "requests.remove", "requests.remove_evidence", "samples.remove"]));

    let c = App::test().db().unwrap();
    let tables = crate::db::all(&c, "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'", [], |r| r.get::<_, String>(0)).unwrap();
    let data = said["data"].as_object().unwrap();
    assert!(tables.len() == data.len() && tables.iter().all(|t| data.contains_key(t)), "{tables:?}");
    let reads = |name: &Value| list.iter().find(|t| t["name"] == *name).unwrap_or_else(|| panic!("no tool {name}"))["annotations"]["readOnlyHint"] == true;
    for (table, t) in data {
        let (r, w) = (t["reads"].as_array().unwrap(), t["changes"].as_array().unwrap());
        assert!(r.iter().all(reads) && !w.iter().any(reads), "{table}");
        assert!(!(r.is_empty() || w.is_empty()) || t["why"] != "", "{table}");
    }
}

#[test]
fn evidence_and_companies_have_tools_of_their_own() {
    let (app, _) = with_samples();
    let tool = |name: &str, args: Value| -> Out<Value> { tools::call(&app, name, &args, None, false).map(|v| v["result"].clone()) };
    let excel = id_of(&app, "목록을 엑셀로 내보내기");
    let evidence = || tool("feature_requests_get", json!({ "id": excel })).unwrap()["evidence"].clone();
    tool("edit_feature_request_evidence", json!({ "action": "add", "request_id": excel, "quote": "표로 받고 싶어요", "person": "나래", "company": "새벽상사" })).unwrap();
    let new = evidence().as_array().unwrap().iter().find(|e| e["quote"] == "표로 받고 싶어요").unwrap()["id"].clone();
    tool("edit_feature_request_evidence", json!({ "action": "update", "evidence_id": new, "priority": "must" })).unwrap();
    assert!(evidence().as_array().unwrap().iter().any(|e| e["id"] == new && e["priority"] == "must" && e["person"] == "나래"));
    assert!(tool("edit_feature_request_evidence", json!({ "action": "update", "evidence_id": new, "id": 1 })).unwrap_err().1.contains("does not take `id`"));
    assert!(tool("edit_feature_request", json!({ "action": "delete_evidence", "evidence_id": new })).unwrap_err().1.contains("must be one of"));

    let firm = tool("feature_requests_companies", json!({})).unwrap()["rows"].as_array().unwrap().iter().find(|c| c["name"] == "새벽상사").unwrap()["id"].clone();
    let one = tool("feature_requests_companies", json!({ "id": firm })).unwrap();
    assert_eq!((&one["requests"][0]["id"], &one["currency"]), (&json!(excel), &json!("KRW")));
    assert!(tool("feature_requests_companies", json!({ "id": 999 })).unwrap_err().1.contains("feature_requests_companies"));
    assert!(tool("feature_requests_companies", json!({ "name": "새벽상사" })).unwrap_err().1.contains("does not take `name`"));

    assert!(tool("edit_feature_request", json!({ "action": "save_summary", "id": excel })).unwrap_err().1.contains("no summary yet"));
    answers(&app, |_| Ok(json!({ "problem": "표로 못 받아요.", "splits": [], "questions": ["얼마나 자주 쓰나요?"] })));
    tool("edit_feature_request", json!({ "action": "summarize", "id": excel })).unwrap();
    tool("edit_feature_request", json!({ "action": "save_summary", "id": excel })).unwrap();
    assert!(tool("feature_requests_get", json!({ "id": excel })).unwrap()["body"].as_str().unwrap().ends_with("- 얼마나 자주 쓰나요?"));
}

#[test]
fn a_file_is_read_by_the_names_of_its_columns() {
    let app = App::test();
    let tool = |args: Value| -> Out<Value> { tools::call(&app, "edit_feature_request_text", &args, None, false).map(|v| v["result"].clone()) };
    let texts = |args: Value| -> Out<Value> { tools::call(&app, "feature_requests_texts", &args, None, false).map(|v| v["result"].clone()) };
    answers(&app, |_| Ok(json!({ "requests": [found("", "사진 붙이기", json!([{ "quote": "사진을 붙이고 싶어요", "person": "", "company": "", "priority": "", "row": 1 }]))] })));
    let csv = "하나,둘,셋\n고래물류,유나,사진을 붙이고 싶어요\n종이배건설,태오,사진을 붙이고 싶어요";
    assert!(tool(json!({ "action": "add", "csv": csv, "columns": { "body": "넷" } })).unwrap_err().1.contains("하나, 둘, 셋"));
    assert!(tool(json!({ "action": "add", "csv": csv, "person": "유나" })).unwrap_err().1.contains("`person` goes with `text`"));
    let v = tool(json!({ "action": "add", "csv": csv, "columns": { "body": "셋", "person": "둘", "company": "하나" } })).unwrap();
    assert_eq!((&v["started"], &v["columns"]), (&json!(true), &json!({ "body": "셋", "person": "둘", "company": "하나" })));
    settled(&app);

    let all = texts(json!({})).unwrap();
    let id = all["rows"][0]["id"].clone();
    let whole = texts(json!({ "id": id })).unwrap();
    assert_eq!((whole["rows"].as_array().unwrap().len(), &whole["rows"][1]["person"], &whole["next_row"]), (2, &json!("태오"), &Value::Null));
    assert_eq!(texts(json!({ "id": id, "from_row": 2 })).unwrap()["rows"].as_array().unwrap().len(), 1);
    assert!(texts(json!({ "id": 999 })).unwrap_err().1.contains("feature_requests_texts"));

    let card = call(&app, "inbox.list", json!({}))[0]["id"].clone();
    tools::call(&app, "edit_feature_request_inbox", &json!({ "action": "as_new", "ids": [card], "description": "길게 쓴 설명" }), None, false).unwrap();
    assert_eq!(call(&app, "inbox.list", json!({}))[0]["body"], "길게 쓴 설명");
}

#[test]
fn a_widget_hears_of_what_it_shows() {
    let (app, _) = with_samples();
    let rev = || call(&app, "base.rev", json!({}));
    let was = rev();
    assert_eq!(rev(), was);
    call(&app, "requests.add_evidence", json!({ "id": id_of(&app, "어두운 화면"), "quote": "눈이 부셔요", "person": "나래" }));
    assert_ne!(rev(), was);
}
