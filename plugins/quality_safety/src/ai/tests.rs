use super::*;
use crate::app::This;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use std::sync::{Arc, Mutex};

fn open() -> Arc<App> {
    App::test(This, env!("CARGO_MANIFEST_DIR"), "ko")
}

/// Puts `answer` in place of the app's model and gives what it was asked.
fn answers_with(app: &App, answer: Value) -> Arc<Mutex<Value>> {
    let asked = Arc::new(Mutex::new(Value::Null));
    let keep = asked.clone();
    app.host.stand_in(move |method, p| {
        if method != "host.model_json" {
            return Err("not here".into());
        }
        *keep.lock().unwrap() = p.clone();
        Ok(json!({ "value": answer }))
    });
    asked
}

fn silent(app: &App) {
    app.host.stand_in(|_, _| Err("no model".into()));
}

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

/// An inspection with a yes-or-no question for each of `asks`.
fn inspection_of(app: &App, asks: &str) -> Value {
    silent(app);
    let made = call(app, "ai.checklist", json!({ "text": asks }));
    let list = call(app, "checklist.save", json!({ "title": "순회", "form": made["form"] }))["record"]["id"].clone();
    call(app, "inspection.start", json!({ "checklist": list }))["record"].clone()
}

#[test]
fn a_checklist_from_words_a_table_and_a_file() {
    let app = open();
    silent(&app);
    let rules = call(&app, "ai.checklist", json!({ "text": "1. 통로가 비어 있나요?\n2. 소화기 압력\n" }));
    assert_eq!((&rules["by"], &rules["title"], &rules["cut"]), (&json!("rules"), &json!("새 체크리스트"), &json!(false)));
    assert_eq!(rules["form"]["pages"][0]["sections"][0]["items"][1]["ask"], "소화기 압력");
    let file = |name: &str, bytes: &[u8]| json!({ "file": { "name": name, "data": BASE64_STANDARD.encode(bytes) } });
    let table = call(&app, "ai.checklist", file("지게차 점검.csv", "번호,항목\n1,타이어\n2,경적\n".as_bytes()));
    assert_eq!((&table["title"], &table["form"]["pages"][0]["sections"][0]["items"][1]["ask"]), (&json!("지게차 점검"), &json!("타이어")));
    // Pictures and PDF files need the model.
    for bytes in [&b"%PDF-1.4 x"[..], &[0x89, b'P', b'N', b'G', 1]] {
        assert_eq!(app.call("ai.checklist", &file("a", bytes)).unwrap_err().1, "error.unread");
    }
    assert_eq!(app.call("ai.checklist", &json!({ "text": "" })).unwrap_err().1, "error.nothing");
    let seen = json!({ "title": "지게차", "description": "", "cover": [], "pages": [{ "title": "", "sections": [{ "title": "", "items": [{ "ask": "경적이 울리나요?", "type": "choice", "options": [] }] }] }] });
    app.host.stand_in(move |method, p| {
        assert_eq!((method, &p["cmd"], &p["timeout_ms"]), ("host.run", &json!("claude"), &json!(60_000)));
        assert!(p["args"].as_array().unwrap().windows(2).any(|w| w[0] == "--tools" && w[1] == "") && p["stdin"].as_str().unwrap().contains("image/png"));
        Ok(json!({ "code": 0, "stdout": json!({ "type": "result", "structured_output": seen }).to_string() }))
    });
    let read = call(&app, "ai.checklist", file("a.png", &[0x89, b'P', b'N', b'G', 1]));
    assert_eq!((&read["by"], &read["form"]["pages"][0]["sections"][0]["items"][0]["ask"]), (&json!("model"), &json!("경적이 울리나요?")));
}

#[test]
fn spoken_answers_are_only_what_was_said() {
    let app = open();
    let rec = inspection_of(&app, "소화기 압력이 맞나요?\n통로가 비어 있나요?\n조명이 켜지나요?\n표지가 보이나요?");
    let id = &rec["id"];
    let row = |item: &str, option: &str, from: &str, rest: bool, note: &str| json!({ "item": item, "option": [option], "text": "", "ticked": false, "note": note, "from": from, "rest": rest });
    let said = "소화기 압력 낮음, 2번 통로 막힘, 나머지 이상 없음. 010-1234-5678";
    let asked = answers_with(&app, json!({ "left": "지어낸 말", "rows": [
        row("i1", "o2", "소화기 압력 낮음", false, "압력 낮음"), row("i2", "o2", "2번 통로 막힘", false, "7번 통로 막힘"), row("i3", "o1", "나머지 이상 없음", true, ""),
        row("i4", "o2", "나머지 이상 없음", true, ""), row("i4", "o1", "2번 통로 막힘", true, ""), row("i9", "o1", "소화기", false, ""), row("i4", "o1", "표지는 좋음", false, "")] }));
    let got = call(&app, "ai.answers", json!({ "id": id, "text": said }));
    assert!(!asked.lock().unwrap().to_string().contains("1234-5678"));
    let rows: Vec<(Value, Value, Value)> = list(&got["rows"]).map(|r| (r["item"].clone(), r["value"].clone(), r["note"].clone())).collect();
    assert_eq!(rows, [(json!("i1"), json!("o2"), json!("압력 낮음")), (json!("i2"), json!("o2"), json!("")), (json!("i3"), json!("o1"), json!(""))]);
    assert_eq!((&got["left"], &got["rows"][0]["shown"], &got["rows"][0]["answered"]), (&json!("010-1234-5678"), &json!("아니요"), &json!(false)));
    // Suggestions change nothing.
    assert_eq!(call(&app, "get", json!({ "kind": "inspection", "id": id }))["done"], 0);
    silent(&app);
    assert_eq!(call(&app, "ai.answers", json!({ "id": id, "text": said })), json!({ "by": "rules", "rows": [], "left": said }));
}

#[test]
fn nothing_that_was_said_gets_lost() {
    let app = open();
    let id = inspection_of(&app, "소화기 압력이 맞나요?\n통로가 비어 있나요?\n조명이 켜지나요?")["id"].clone();
    let row = |item: &str, option: &str, from: &str, rest: bool| json!({ "item": item, "option": [option], "text": "", "ticked": false, "note": "", "from": from, "rest": rest });
    let read = |text: &str, rows: Value| {
        answers_with(&app, json!({ "left": "", "rows": rows }));
        let got = call(&app, "ai.answers", json!({ "id": id, "text": text }));
        (got["rows"].as_array().unwrap().len(), got["left"].as_str().unwrap().to_string())
    };
    let said = "사다리차가 밖에 서 있었음. 소화기 압력 낮음. 신입 두 명 교육 예정. 2번 통로 막힘. 날씨 흐림";
    let two = json!([row("i1", "o2", "소화기 압력 낮음", false), row("i2", "o2", "2번 통로 막힘", false)]);
    assert_eq!(read(said, two), (2, "사다리차가 밖에 서 있었음\n신입 두 명 교육 예정\n날씨 흐림".into()));
    // An answer that does not fit is not taken over, but its words are given back.
    assert_eq!(read("소화기 압력 낮음, 통로 막힘", json!([row("i1", "o9", "소화기 압력 낮음", false), row("i2", "o2", "통로 막힘", false)])), (1, "소화기 압력 낮음".into()));
    for (said, first, rest) in [("소화기 압력 낮고 나머진 다 괜찮아요", "소화기 압력 낮", "나머진 다 괜찮아요"), ("소화기 압력 낮은 것 말고는 다 정상이에요", "소화기 압력 낮은", "말고는 다 정상이에요")] {
        let one = row("i1", "o2", first, false);
        assert_eq!(read(said, json!([one, row("i2", "o1", rest, true), row("i3", "o1", rest, true)])).0, 3, "{said}");
        assert!(read(said, json!([one])).1.contains(rest), "{said}");
    }
    assert_eq!(read("消火器の圧力が低い。天気は曇り、通路は空いている", json!([row("i1", "o2", "消火器の圧力が低い", false)])).1, "天気は曇り\n通路は空いている");
}

#[test]
fn drafts_of_actions_and_the_summary_have_rules_behind_them() {
    let app = open();
    let rec = inspection_of(&app, "소화기 압력이 맞나요?\n통로가 비어 있나요?");
    let id = rec["id"].clone();
    for (item, note) in [("i1", "3번 소화기 압력 낮음"), ("i2", "")] {
        call(&app, "inspection.answer", json!({ "id": id, "item": item, "set": { "value": "o2", "note": note } }));
    }
    let open_one = call(&app, "action.save", json!({ "set": { "title": "소화기 압력 확인" } }))["record"].clone();
    let rules = call(&app, "ai.actions", json!({ "id": id }));
    assert_eq!((&rules["by"], &rules["rows"][0]["title"], &rules["rows"][1]["title"]), (&json!("rules"), &json!("3번 소화기 압력 낮음"), &json!("통로가 비어 있나요?")));
    assert_eq!((&rules["rows"][0]["priority"], &rules["rows"][0]["same"]), (&json!("medium"), &Value::Null));
    let row = |item: &str, title: &str, same: i64| json!({ "item": item, "title": title, "description": "", "type": "repair", "priority": "high", "same": same });
    answers_with(&app, json!({ "rows": [row("i1", "3번 소화기 바꾸기", open_one["id"].as_i64().unwrap()), row("i2", "17번 통로 치우기", 9999)] }));
    let made = call(&app, "ai.actions", json!({ "id": id }));
    assert_eq!((&made["by"], &made["rows"][0]["title"], &made["rows"][0]["same"]["no"], &made["rows"][0]["type"]), (&json!("model"), &json!("3번 소화기 바꾸기"), &open_one["no"], &json!("repair")));
    // A number nobody gave: the rule stands.
    assert_eq!((&made["rows"][1]["title"], &made["rows"][1]["same"]), (&json!("통로가 비어 있나요?"), &Value::Null));
    answers_with(&app, json!({ "bad": ["3번 소화기 압력이 낮아요.", "99곳이 막혔어요.", "통로가 막혀 있어요."], "todo": [], "next": ["a", "b", "c", "d"] }));
    let summary = call(&app, "ai.summary", json!({ "id": id }));
    assert_eq!(summary["summary"], json!({ "bad": "3번 소화기 압력이 낮아요.\n통로가 막혀 있어요.", "todo": "", "next": "a\nb\nc" }));
    silent(&app);
    let summary = call(&app, "ai.summary", json!({ "id": id }));
    assert_eq!((&summary["by"], &summary["summary"]["bad"]), (&json!("rules"), &json!("점수 0 / 2 (0%)\n문제 답 2개: 소화기 압력이 맞나요?, 통로가 비어 있나요?")));
}

#[test]
fn risks_leave_out_what_the_register_has() {
    let app = open();
    silent(&app);
    call(&app, "risk.save", json!({ "set": { "title": "사다리에서 떨어짐", "likelihood": 3, "severity": 4 } }));
    let row = |title: &str, likelihood: i64| json!({ "title": title, "hazard": "", "category": "", "likelihood": likelihood, "severity": 4, "why": "", "controls": [{ "name": "안전대", "type": "ppe" }, { "name": "", "type": "ppe" }] });
    answers_with(&app, json!({ "rows": [row("사다리에서  떨어짐", 3), row("용접 불티로 화재", 9)], "already": ["없는 것"] }));
    let got = call(&app, "ai.risks", json!({ "text": "사다리 위에서 용접" }));
    assert_eq!((&got["known"], got["rows"].as_array().unwrap().len()), (&json!(["사다리에서 떨어짐"]), 1));
    assert_eq!((&got["rows"][0]["likelihood"], &got["rows"][0]["severity"], &got["rows"][0]["controls"]), (&Value::Null, &json!(4), &json!([{ "name": "안전대", "type": "ppe" }])));
    silent(&app);
    let packs = call(&app, "ai.risks", json!({ "text": "용접 작업을 해요" }));
    assert_eq!(packs["by"], "rules");
    assert!(!packs["rows"].as_array().unwrap().is_empty(), "{packs}");
    assert_eq!(call(&app, "ai.risks", json!({ "text": "ㅁㅁㅁ" }))["rows"], json!([]));
}

#[test]
fn a_job_is_described_in_one_line() {
    let app = open();
    silent(&app);
    let got = call(&app, "ai.job", json!({ "text": "2호 보일러 배관을 용접해요" }));
    assert_eq!((&got["by"], &got["set"]["hazards"], &got["words"], &got["steps"]), (&json!("rules"), &json!(["hot"]), &json!({ "hot": "용접" }), &json!([])));
    let step = json!({ "title": "배관 자르기", "hazard": "불티", "controls": ["불티막"], "permits": ["hot", "live"], "hold": true });
    answers_with(&app, json!({ "title": "보일러 배관 용접", "place": "없는 곳", "equipment": "2호 보일러", "hazards": [{ "kind": "isolation", "word": "배관" }, { "kind": "live", "word": "활선" }], "risks": [77], "steps": [step] }));
    let got = call(&app, "ai.job", json!({ "text": "2호 보일러 배관을 용접해요" }));
    assert_eq!(got["set"], json!({ "title": "보일러 배관 용접", "place": "", "equipment": "2호 보일러", "hazards": ["hot", "isolation"], "risks": [] }));
    assert_eq!((&got["steps"][0]["permits"], &got["steps"][0]["hold"]), (&json!(["hot"]), &json!(true)));
    silent(&app);
    assert_eq!(call(&app, "ai.job", json!({ "text": "작업자 전원이 모여 창고 바닥을 쓸고 정리해요" }))["set"]["hazards"], json!([]));
}

#[test]
fn a_permit_is_asked_for_in_words() {
    let app = open();
    silent(&app);
    let person = call(&app, "person.save", json!({ "name": "김하늘", "dept": "" }))["person"].clone();
    let text = "내일 14시부터 3시간 2호 보일러 배관 용접, 김하늘";
    let tomorrow = clock::iso(clock::plus_days(clock::day(plugin_kit::now_ms()), 1));
    let got = call(&app, "ai.permit", json!({ "text": text }));
    assert_eq!(got["set"], json!({ "holder": { "id": person["id"], "name": "김하늘" }, "start": format!("{tomorrow}T14:00"), "end": "17:00" }));
    assert_eq!(got["unsure"], json!(["type", "title", "zone"]));
    answers_with(&app, json!({ "type": "hot", "title": "2호 보일러 배관 용접", "description": "", "zone": "지어낸 구역", "place": "", "equipment": "2호 보일러", "holder": "박지어" }));
    let got = call(&app, "ai.permit", json!({ "text": text }));
    assert_eq!((&got["set"]["type"], &got["set"]["holder"]["id"], &got["set"]["equipment"], &got["set"]["zone"]), (&json!("hot"), &person["id"], &json!("2호 보일러"), &Value::Null));
    assert_eq!((&got["unsure"], &got["over"]), (&json!(["zone"]), &Value::Null));
    let got = call(&app, "ai.permit", json!({ "text": "내일 14시부터 30시간 배관 용접" }));
    assert_eq!((&got["set"]["start"], &got["set"]["end"], &got["over"]), (&json!(format!("{tomorrow}T14:00")), &Value::Null, &json!(8)));
    assert!(list(&got["unsure"]).any(|k| k == "end"));
    let got = call(&app, "ai.permit", json!({ "text": "내일 17시까지 배관 용접" }));
    assert_eq!((&got["set"]["start"], &got["set"]["end"]), (&Value::Null, &json!("17:00")));
    assert!(list(&got["unsure"]).any(|k| k == "start"));
}

#[test]
fn columns_with_other_names_are_matched() {
    let app = open();
    answers_with(&app, json!({ "title": 0, "hazard": 1, "description": -1, "category": 7, "place": 1, "likelihood": 2, "severity": -1, "controls": -1 }));
    let args = json!({ "columns": ["위험", "어디서", "얼마나 자주"], "rows": [["끼임", "가공동", "4"]] });
    assert_eq!(call(&app, "ai.columns", args.clone())["map"], json!({ "title": 0, "hazard": 1, "likelihood": 2 }));
    silent(&app);
    assert_eq!(call(&app, "ai.columns", args), json!({ "by": "rules", "map": { "title": 0 } }));
}

#[test]
fn the_talk_of_the_day_has_its_facts_without_a_model() {
    let app = open();
    silent(&app);
    assert_eq!(call(&app, "ai.meeting", json!({ "day": "2030-01-01" }))["jobs"], json!([]));
    let day = clock::iso(clock::day(plugin_kit::now_ms()));
    let job = call(&app, "job.save", json!({ "set": { "title": "배관 용접", "place": "기계실", "hazards": ["hot"], "day": day } }))["record"]["id"].clone();
    let got = call(&app, "ai.meeting", json!({ "day": day }));
    assert_eq!((&got["by"], &got["jobs"], &got["topic"]), (&json!("rules"), &json!([job]), &json!("오늘 작업: 배관 용접")));
    assert!(got["notes"].as_str().unwrap().contains("배관 용접 (기계실): 화기"), "{got}");
}
