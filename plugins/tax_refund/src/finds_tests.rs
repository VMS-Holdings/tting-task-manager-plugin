//! What is found in the lines of this year, with an answer put in the model's place and without one.
use crate::app::App;
use crate::calc;
use crate::calc_tests::{data, mother, sample};
use crate::finds;
use crate::model::*;
use crate::rpc::lock;
use serde_json::{Value, json};
use std::sync::Arc;

fn run(d: &Data, note: &str, dismissed: Value, answer: Option<Value>) -> Value {
    let app = App::test("ko");
    if let Some(answer) = answer {
        *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer }))));
    }
    finds::run(&app, d, note, &dismissed).unwrap_or_else(|e| panic!("{e:?}"))
}

fn note() -> String {
    App::test("ko").env().texts.t("ko", "sample.note", &[])
}

fn claims(out: &Value) -> Vec<&str> {
    out["cards"].as_array().unwrap().iter().map(|c| c["claim"].as_str().unwrap()).collect()
}

fn view(d: &Data, card: &Value) -> Value {
    let env = App::test("ko").env();
    finds::view(d, &calc::people(d, &env.texts, "ko"), card)
}

fn find(key: &str, lines: &[i64], prefill: Value) -> Value {
    let evidence: Vec<Value> = lines.iter().map(|n| json!({ "kind": "note", "id": n })).collect();
    json!({ "key": key, "evidence": evidence, "why": "받을 수 있을지도 몰라요", "ask": "맞나요?", "prefill": prefill })
}

fn answer() -> Value {
    json!({ "finds": [
        find("marriage", &[1], json!({})),
        find("parent", &[2], json!({ "relation": "parent", "birth_year": 1959, "person": "어머니" })),
        find("medical", &[3], json!({ "person": "어머니", "category": "medical", "title": "보청기" })),
        find("religious", &[4], json!({ "person": null, "category": "religious", "title": "교회 헌금" })),
    ] })
}

#[test]
fn the_sample_gives_four_cards() {
    for given in [None, Some(answer())] {
        let by = if given.is_some() { "model" } else { "rules" };
        let mut d = sample(true);
        let out = run(&d, &note(), json!([]), given);
        assert_eq!((out["by"].as_str().unwrap(), claims(&out)), (by, vec!["marriage", "parent", "medical", "religious"]));
        let cards = out["cards"].as_array().unwrap();
        let seen: Vec<Value> = cards.iter().map(|c| view(&d, c)).collect();
        assert_eq!(seen.iter().map(|c| c["gain"].as_i64()).collect::<Vec<_>>(), [Some(550_000), Some(247_500), None, None]);
        assert_eq!(seen.iter().map(|c| c["need_amount"] == true).collect::<Vec<_>>(), [false, false, true, true]);
        assert_eq!(seen.iter().map(|c| c["docs"].clone()).collect::<Vec<_>>(), [json!([]), json!(["parent"]), json!(["device"]), json!(["religious"])]);
        assert_eq!((&seen[0]["asks"][0]["key"], &seen[0]["open"], &seen[0]["person"]), (&json!("ask.married"), &Value::Null, &Value::Null));
        assert_eq!(seen[1]["open"], json!({ "kind": "family", "preset": { "relation": "parent", "name": "어머니", "birth_year": 1959 } }));
        assert_eq!((&seen[2]["open"]["preset"]["category"], &seen[2]["open"]["preset"]["title"], &seen[2]["person"]), (&json!("medical"), &json!("보청기"), &json!("어머니")));
        assert_eq!(seen[1]["evidence"], json!([{ "kind": "note", "text": note().lines().nth(1) }]));
        assert!(seen.iter().all(|c| c["done"] == false && !c["why"].as_str().unwrap().is_empty() && !c["ask"].as_str().unwrap().is_empty()));

        // Once she is written down, what was bought for her is tied to her.
        mother(&mut d);
        d.me.married = Married::ThisYear;
        assert_eq!((view(&d, &cards[0])["done"] == true, view(&d, &cards[1])["done"] == true), (true, true));
        let hearing = view(&d, &cards[2]);
        assert_eq!((&hearing["open"]["preset"]["person"], &hearing["done"]), (&json!(90), &json!(false)));
        // Until she is written down it is nobody's, not the user's own.
        assert_eq!((&seen[2]["open"]["preset"]["person"], &seen[3]["open"]["preset"]["person"]), (&Value::Null, &json!(0)));
        assert_eq!(claims(&run(&d, &note(), json!([]), None)), ["medical", "religious"]);
    }
}

#[test]
fn a_find_the_text_does_not_bear_out_is_dropped() {
    let d = sample(true);
    let of = |finds: Value| run(&d, &note(), json!([]), Some(json!({ "finds": finds })));
    assert_eq!(claims(&of(json!([find("lottery", &[1], json!({})), find("birth", &[], json!({})), find("birth", &[9, 0], json!({}))]))), [""; 0]);
    let twice = of(json!([find("parent", &[2], json!({ "person": "어머니" })), find("parent", &[3], json!({ "person": "어머니" }))]));
    assert_eq!((claims(&twice), &twice["cards"][0]["prefill"]["birth_year"]), (vec!["parent"], &json!(1959)));
    let mut money = find("marriage", &[1], json!({}));
    money["why"] = json!("50만 원을 돌려받아요");
    money["ask"] = json!("");
    let card = of(json!([money]))["cards"][0].clone();
    assert_eq!((card["why"].as_str(), card["ask"].as_str()), (Some("올해 혼인신고를 했다면 받을 수 있을지도 몰라요."), Some("2026년에 구청에 혼인신고를 했나요?")));
    assert_eq!(of(json!([]))["by"], "model");
    assert_eq!(of(json!("none"))["by"], "rules");
    // Told by a spending instead of the note.
    let out = of(json!([{ "key": "glasses", "evidence": [{ "kind": "spend", "id": 1 }, { "kind": "spend", "id": 99 }], "why": "x", "ask": "y", "prefill": {} }]));
    assert_eq!(claims(&out), [""; 0], "glasses for oneself are there already");
}

#[test]
fn what_was_turned_down_does_not_come_back() {
    let d = sample(true);
    let text = note();
    let mother = text.lines().nth(1).unwrap();
    let out = run(&d, &text, json!([{ "claim": "parent", "text": mother }, { "claim": "religious", "text": "다른 글" }]), None);
    assert_eq!(claims(&out), ["marriage", "medical", "religious"]);
    let both = "어머니 1959년생, 아버지 1955년생";
    let out = run(&d, both, json!([]), None);
    let who = |c: &Value| (c["person_word"].as_str().unwrap().to_string(), c["prefill"]["birth_year"].as_i64());
    assert_eq!(out["cards"].as_array().unwrap().iter().map(who).collect::<Vec<_>>(), [("어머니".into(), Some(1959)), ("아버지".into(), Some(1955))]);
    let left = run(&d, both, json!([{ "claim": "parent", "text": both, "card": out["cards"][0] }]), None);
    assert_eq!(left["cards"][0]["person_word"], "아버지");
}

#[test]
fn other_words_of_a_note() {
    let d = data(json!({ "jobs": [{ "name": "A", "pay": 40_000_000, "income_tax": 100_000 }], "me": { "birth_year": 1995 } }));
    let found = |note: &str| {
        let out = run(&d, note, json!([]), None);
        out["cards"].as_array().unwrap().iter().map(|c| view(&d, c)).collect::<Vec<_>>()
    };
    let of = |note: &str| found(note).iter().map(|c| c["claim"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(of("딸이 6월에 태어났다\n중소기업에 다닌다\n아버지가 장애 등록을 했다"), ["birth", "sme", "parent", "disabled"]);
    assert_eq!(of("작년에 혼인신고를 했다"), [""; 0]);
    assert_eq!(of("아이가 초등학교에 입학했다\n회사를 옮겼다"), [""; 0]);
    assert_eq!(of("월세로 이사\n교복\n렌즈\n피아노\n성당\n중소기업").len(), 5);
    let cards = found("딸이 태어났다\n중소기업에 다닌다\n아버지가 장애 등록을 했다");
    assert_eq!(cards[0]["open"]["preset"], json!({ "relation": "child", "birth_year": 2026, "born": "first" }));
    assert_eq!((&cards[1]["open"], cards[1]["asks"].as_array().unwrap().len()), (&Value::Null, 1));
    assert_eq!(cards[3]["open"]["preset"]["disabled"], true);
    assert!(cards.iter().all(|c| c["gain"].as_i64().unwrap() > 0), "{cards:?}");
}

#[test]
fn no_amount_goes_to_the_model() {
    let d = sample(true);
    let app = App::test("ko");
    let seen = Arc::new(std::sync::Mutex::new(String::new()));
    let kept = seen.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        *lock(&kept) = p["input"].as_str().unwrap_or_default().into();
        Err("off".into())
    }));
    finds::run(&app, &d, "계좌 110-234-567890", &json!([])).unwrap();
    let sent = lock(&seen).clone();
    assert!(sent.contains("card_debit") && !sent.contains("567890"));
    for s in d.spends.iter().map(|s| s.body.amount).chain(d.jobs.iter().map(|j| j.body.pay)) {
        assert!(!sent.contains(&s.to_string()), "{s}");
    }
}

#[test]
fn the_sample_note_gives_the_same_finds_in_every_language() {
    for lang in crate::LANGS {
        let app = App::test(lang);
        let note = app.env().texts.t(lang, "sample.note", &[]);
        let out = finds::run(&app, &sample(true), &note, &json!([])).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!((out["by"].as_str().unwrap(), claims(&out)), ("rules", vec!["marriage", "parent", "medical", "religious"]), "{lang}");
        assert_eq!(out["cards"][1]["prefill"]["birth_year"], 1959, "{lang}");
    }
}

#[test]
fn a_word_inside_a_joined_word_is_another_person() {
    let app = App::test("fr");
    let out = finds::run(&app, &sample(true), "Ma grand-mère est née en 1940.", &json!([])).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(claims(&out), ["parent"]);
}

#[test]
fn a_person_told_elsewhere_in_the_paragraph_is_not_tied_to_the_rest() {
    let text = "8월에 안경을 40만원 주고 맞췄다. 교회에 120만원 헌금했다. 시골에 따로 사는 어머니(1958년생)께 용돈을 드린다. 대학원 등록금을 300만원 냈다.";
    let mut d = Data { spends: vec![], ..sample(false) };
    // The model names her for everything.
    let finds: Vec<Value> = [("glasses", 1), ("religious", 2), ("parent", 3), ("tuition", 4)].map(|(k, n)| find(k, &[n], json!({ "person": "어머니" }))).into();
    for answer in [None, Some(json!({ "finds": finds }))] {
        let out = run(&d, text, json!([]), answer);
        let words: Vec<(&str, &Value)> = out["cards"].as_array().unwrap().iter().map(|c| (c["claim"].as_str().unwrap(), &c["person_word"])).collect();
        assert_eq!(words[..3], [("glasses", &Value::Null), ("religious", &Value::Null), ("parent", &json!("어머니"))]);
        assert!(words[3..].iter().all(|w| *w == ("tuition", &Value::Null)));
    }
    mother(&mut d);
    let out = run(&d, text, json!([]), Some(json!({ "finds": [find("tuition", &[4], json!({ "person": "어머니" }))] })));
    assert_eq!(view(&d, &out["cards"][0])["open"]["preset"]["person"], 0);
}
