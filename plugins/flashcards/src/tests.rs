use crate::app::{App, METHODS};
use crate::mcp::Server;
use crate::rpc::lock;
use crate::rules::{self, back_matches, front_key, front_matches, move_box, parts, percent};
use crate::{LANGS, day, find_app_env, tools};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const T: &str = "2026-12-29";

fn call(app: &Arc<App>, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fault(app: &Arc<App>, method: &str, args: Value) -> String {
    app.call(method, &args).unwrap_err().1
}

fn tool(app: &Arc<App>, name: &str, args: Value) -> Value {
    tools::call(app, name, &args, None, false).unwrap_or_else(|e| panic!("{name}: {e:?}"))["result"].clone()
}

/// Puts `answer` in place of the app's model.
fn answers(app: &App, answer: Value) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer }))));
}

fn deck(app: &Arc<App>, kind: &str, cards: &[(&str, &str)]) -> (i64, Vec<i64>) {
    let id = call(app, "decks.add", json!({ "name": format!("deck {kind}"), "kind": kind }))["id"].as_i64().unwrap();
    let rows: Vec<Value> = cards.iter().map(|(f, b)| json!({ "front": f, "back": b, "example": "" })).collect();
    let ids = call(app, "cards.add", json!({ "deck": id, "rows": rows }))["ids"].as_array().unwrap().iter().filter_map(Value::as_i64).collect();
    (id, ids)
}

/// Box and next day of a card.
fn place(app: &Arc<App>, card: i64) -> (i64, String) {
    let c = call(app, "cards.get", json!({ "id": card }));
    (c["box"].as_i64().unwrap(), c["due"].as_str().unwrap().into())
}

fn on(app: &Arc<App>, date: &str) {
    app.set_today(date);
}

fn one_answer(app: &Arc<App>, card: i64, verdict: &str) -> i64 {
    call(app, "study.start", json!({ "source": "due", "method": "flip" }));
    call(app, "study.answer", json!({ "card": card, "verdict": verdict }))["answer"]["id"].as_i64().unwrap()
}

fn finished(app: &Arc<App>) -> Value {
    for _ in 0..400 {
        let m = call(app, "make.state", json!({}));
        if m["state"] != "reading" {
            return m;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("still reading")
}

#[test]
fn moves_a_card_by_box_and_day() {
    let go = |b, d: &str, ok| {
        let (to, due) = move_box(b, day::read(d).unwrap(), ok);
        (to, day::write(due))
    };
    assert_eq!(go(1, "2026-12-29", true), (2, "2027-01-01".into()));
    assert_eq!(go(2, "2027-01-01", false), (1, "2027-01-02".into()));
    assert_eq!(go(3, "2026-12-29", true), (4, "2027-01-12".into()));
    assert_eq!(go(5, "2026-12-29", true), (5, "2027-01-28".into()));
}

#[test]
fn compares_letters() {
    assert!(back_matches("word", "지연, 늦어짐", "늦어 짐"));
    assert!(back_matches("word", "(짐을) 부치다", "부치다"));
    assert!(back_matches("word", "ＡＢＣ", "abc!"));
    assert!(!back_matches("word", "지연, 늦어짐", "취소"));
    assert!(!back_matches("term", "빛, 물", "물"));
    assert!(!back_matches("word", "지연", " . "));
    assert!(!back_matches("word", "C++", "C"));
    assert!(front_matches("word", "colour/color", "Color"));
    assert!(!front_matches("term", "colour/color", "Color"));
    assert!(!front_matches("word", "luggage", "lugage"));
    assert!(!front_matches("word", "café", "cafe"));
    assert!(front_matches("word", "give up", "  Give   up. "));
    assert_eq!(front_key("Delay "), front_key("delay"));
}

#[test]
fn does_not_take_part_of_an_answer_for_all_of_it() {
    assert!(!back_matches("word", "(길, 강 등을) 건너다", "길"));
    assert!(back_matches("word", "(길, 강 등을) 건너다", "건너다"));
    assert!(back_matches("word", "부치다 (짐을), 맡기다", "부치다 짐을"));
}

#[test]
fn keeps_the_signs_that_make_a_number_or_a_name() {
    for (back, said) in [("1.5", "15"), ("1/2", "12"), ("1/2", "2"), ("-273", "273"), ("1,000원", "1"), ("C#", "C"), ("50%", "50")] {
        assert!(!back_matches("word", back, said), "{back}: {said}");
        assert!(back_matches("word", back, back), "{back}");
    }
    assert_ne!(front_key("C#"), front_key("C"));
    for (back, said) in [("1,000원", "1000원"), ("코로나-19", "코로나19"), ("−5", "-5"), ("셋, 3", "3"), ("a) 하나, b) 둘", "b) 둘"), ("지연 (늦음, 연착", "연착")] {
        assert!(back_matches("word", back, said), "{back}: {said}");
    }
}

#[test]
fn takes_an_answer_that_is_only_a_sign() {
    for (front, back, direction) in [("exclamation mark", "!", "forward"), ("!", "exclamation mark", "reverse")] {
        let app = App::test("en", T);
        let (_, ids) = deck(&app, "term", &[(front, back)]);
        call(&app, "study.start", json!({ "source": "due", "direction": direction }));
        assert_eq!(call(&app, "study.answer", json!({ "card": ids[0], "said": "!" }))["answer"]["verdict"], "right", "{direction}");
    }
}

#[test]
fn ends_a_long_line_after_a_sentence() {
    assert_eq!(rules::sentences("One. Two, three.", 20), "One. Two, three.");
    assert_eq!(rules::sentences("One is. Two is longer", 15), "One is.");
    assert_eq!(rules::sentences("one two three four", 12), "one two…");
}

#[test]
fn does_not_bring_back_a_removed_round() {
    let app = App::test("en", T);
    call(&app, "sample.load", json!({}));
    call(&app, "study.start", json!({ "source": "due" }));
    call(&app, "sample.clear", json!({}));
    call(&app, "sample.load", json!({}));
    assert_eq!(call(&app, "state", json!({}))["study"], Value::Null);
}

#[test]
fn scores_round_a_half_up() {
    assert_eq!(percent(6, 9), Some(67));
    assert_eq!(percent(1, 8), Some(13));
    assert_eq!(percent(0, 0), None);
}

#[test]
fn splits_a_table() {
    let s = rules::split("apple\t사과\tI ate an apple.\tx\n\n관성: 움직임을 이어 가려는 성질\nbanana\nwell-known – 유명한: 널리\n\t없음");
    let row = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
    assert_eq!(s.rows, [row("apple", "사과", "I ate an apple."), row("관성", "움직임을 이어 가려는 성질", ""), row("well-known", "유명한: 널리", "")]);
    assert_eq!((s.skipped, s.cut), (vec![4, 6], false));
    let many = rules::split(&"a\tb\n".repeat(301));
    assert_eq!((many.rows.len(), many.cut), (300, true));
}

#[test]
fn cuts_a_text_at_empty_lines_and_a_list_by_items() {
    let text = format!("{}\n\n{}\n{}", "a".repeat(50), "b".repeat(30), "c".repeat(30));
    assert_eq!(parts(&text, 100, 20).iter().map(String::len).collect::<Vec<_>>(), [50, 61]);
    assert_eq!(parts(&"가".repeat(250), 100, 20).iter().map(|p| p.chars().count()).collect::<Vec<_>>(), [100, 100, 50]);
    let list = (0..45).map(|n| format!("word{n}")).collect::<Vec<_>>().join("\n");
    assert_eq!(parts(&list, 6000, 20).len(), 3);
}

#[test]
fn counts_the_sample_as_promised() {
    for lang in LANGS {
        let app = App::test(lang, T);
        assert_eq!(call(&app, "sample.load", json!({}))["added"], true);
        assert_eq!(call(&app, "sample.load", json!({}))["added"], false);
        let s = call(&app, "state", json!({}));
        assert_eq!((&s["due"], &s["tomorrow"], &s["cards"], &s["sample"]), (&json!(5), &json!(2), &json!(13), &json!(true)), "{lang}");
        let mut order = vec![];
        let mut study = call(&app, "study.start", json!({ "source": "due", "method": "flip" }));
        while let Some(card) = study["question"]["card"].as_i64() {
            order.push(card);
            study = call(&app, "study.answer", json!({ "card": card, "verdict": "right" }))["study"].clone();
        }
        // luggage, delay, evaporation, departure, customs
        assert_eq!(order, [1, 2, 10, 8, 7], "{lang}");
        let app = App::test(lang, T);
        call(&app, "sample.load", json!({}));
        let v = call(&app, "stats", json!({}));
        assert_eq!((&v["boxes"], &v["answered"], &v["right"], &v["percent"]), (&json!([3, 3, 5, 2, 0]), &json!(21), &json!(15), &json!(71)));
        let often: Vec<(i64, i64)> = v["often"].as_array().unwrap().iter().map(|o| (o["id"].as_i64().unwrap(), o["wrong"].as_i64().unwrap())).collect();
        assert_eq!(often, [(3, 3), (10, 2), (5, 2)]);
        assert_eq!(v["ahead"].as_array().unwrap().iter().map(|a| a["n"].as_i64().unwrap()).collect::<Vec<_>>(), [5, 2, 1, 0, 0, 2, 1]);
    }
}

#[test]
fn clears_the_sample_and_keeps_what_is_the_persons() {
    let app = App::test("ko", T);
    call(&app, "sample.load", json!({}));
    call(&app, "cards.update", json!({ "id": 3, "front": "refund", "back": "돌려받는 돈", "example": "" }));
    call(&app, "study.start", json!({ "source": "due" }));
    call(&app, "sample.clear", json!({}));
    let s = call(&app, "state", json!({}));
    assert_eq!((&s["sample"], &s["cards"], &s["decks"].as_array().unwrap().len(), &s["study"]), (&json!(false), &json!(1), &1, &Value::Null));
    assert_eq!(s["decks"][0]["sample"], false);
    assert_eq!(call(&app, "make.state", json!({}))["text"], "");
    call(&app, "decks.update", json!({ "id": s["decks"][0]["id"], "name": "여행 영어" }));
    call(&app, "sample.load", json!({}));
    let names: Vec<Value> = call(&app, "state", json!({}))["decks"].as_array().unwrap().iter().map(|d| d["name"].clone()).collect();
    assert!(names.contains(&json!("여행 영어 (예시)")), "{names:?}");
}

#[test]
fn changes_a_verdict_from_what_the_card_was() {
    let app = App::test("en", T);
    let (_, ids) = deck(&app, "word", &[("a", "b")]);
    one_answer(&app, ids[0], "right");
    assert_eq!(place(&app, ids[0]), (2, "2027-01-01".into()));
    on(&app, "2027-01-01");
    let second = one_answer(&app, ids[0], "right");
    assert_eq!(place(&app, ids[0]), (3, "2027-01-08".into()));
    let a = call(&app, "study.verdict", json!({ "id": second, "verdict": "wrong" }));
    assert_eq!((&a["box"]["from"], &a["box"]["to"]), (&json!(2), &json!(1)));
    assert_eq!(place(&app, ids[0]), (1, "2027-01-02".into()));
    assert_eq!(fault(&app, "study.verdict", json!({ "id": 1, "verdict": "wrong" })), "error.later_review");
}

#[test]
fn practice_leaves_the_day_alone() {
    let app = App::test("en", T);
    let (d, ids) = deck(&app, "word", &[("a", "b")]);
    one_answer(&app, ids[0], "right");
    call(&app, "study.start", json!({ "source": "deck", "deck": d, "method": "flip" }));
    let a = call(&app, "study.answer", json!({ "card": ids[0], "verdict": "wrong" }))["answer"].clone();
    assert_eq!((&a["review"], &a["box"]), (&json!(false), &Value::Null));
    assert_eq!(place(&app, ids[0]), (2, "2027-01-01".into()));
}

#[test]
fn grades_by_meaning_and_keeps_an_open_answer_due() {
    let app = App::test("ko", T);
    let (_, ids) = deck(&app, "word", &[("luggage", "짐, 여행 가방")]);
    call(&app, "study.start", json!({ "source": "due" }));
    let r = call(&app, "study.answer", json!({ "card": ids[0], "said": "들고 가는 것" }));
    let id = r["answer"]["id"].as_i64().unwrap();
    assert_eq!((&r["answer"]["ask_ai"], &r["answer"]["grading"], &r["study"]["done"]), (&json!(true), &json!(true), &json!(true)));
    let a = call(&app, "study.grade", json!({ "id": id }));
    assert_eq!((&a["verdict"], &a["failed"]), (&Value::Null, &json!(true)));
    assert_eq!(call(&app, "state", json!({}))["due"], 1);

    call(&app, "study.start", json!({ "source": "due" }));
    let again = call(&app, "study.answer", json!({ "card": ids[0], "said": "들고 가는 것" }))["answer"]["id"].clone();
    // The open answer gave its turn to the new one.
    assert_eq!(call(&app, "study.verdict", json!({ "id": id, "verdict": "wrong" }))["review"], false);
    answers(&app, json!({ "verdict": "right", "why": "뜻이 같아요.", "hint": "x" }));
    let a = call(&app, "study.grade", json!({ "id": again }));
    assert_eq!((&a["verdict"], &a["by"], &a["why"], &a["hint"], &a["box"]["to"]), (&json!("right"), &json!("ai"), &json!("뜻이 같아요."), &json!(""), &json!(2)));
    let a = call(&app, "study.verdict", json!({ "id": again, "verdict": "wrong" }));
    assert_eq!((&a["by"], &a["why"]), (&json!("person"), &json!("")));
}

#[test]
fn counts_only_judged_answers_in_the_score() {
    let app = App::test("en", T);
    let (_, ids) = deck(&app, "word", &[("a", "x"), ("b", "y"), ("c", "z"), ("d", "w")]);
    call(&app, "study.start", json!({ "source": "due" }));
    for (id, said) in ids.iter().zip(["x", "y", "", "other"]) {
        call(&app, "study.answer", json!({ "card": id, "said": said }));
    }
    call(&app, "study.grade", json!({ "id": 4 }));
    let r = call(&app, "study.state", json!({}))["result"].clone();
    assert_eq!((&r["decided"], &r["right"], &r["percent"], &r["open"]), (&json!(3), &json!(2), &json!(67), &json!(1)));
}

#[test]
fn a_person_is_faster_than_the_model() {
    let app = App::test("en", T);
    let (_, ids) = deck(&app, "word", &[("a", "b")]);
    call(&app, "study.start", json!({ "source": "due" }));
    let id = call(&app, "study.answer", json!({ "card": ids[0], "said": "c" }))["answer"]["id"].clone();
    let (late, card) = (app.clone(), id.clone());
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        late.call("study.verdict", &json!({ "id": card, "verdict": "wrong" })).unwrap();
        Ok(json!({ "value": { "verdict": "right", "why": "x", "hint": "" } }))
    }));
    let a = call(&app, "study.grade", json!({ "id": id }));
    assert_eq!((&a["verdict"], &a["by"]), (&json!("wrong"), &json!("person")));
}

#[test]
fn goes_through_batches_and_skips_removed_cards() {
    let app = App::test("en", T);
    let names: Vec<String> = (0..25).map(|n| format!("w{n}")).collect();
    let rows: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "x")).collect();
    let (_, ids) = deck(&app, "word", &rows);
    let mut study = call(&app, "study.start", json!({ "source": "due", "method": "flip" }));
    let mut sizes = vec![];
    loop {
        sizes.push(study["total"].as_i64().unwrap());
        while let Some(card) = study["question"]["card"].as_i64() {
            study = call(&app, "study.answer", json!({ "card": card, "verdict": "wrong" }))["study"].clone();
        }
        if study["left"] == 0 {
            break;
        }
        study = call(&app, "study.next", json!({}));
    }
    assert_eq!(sizes, [10, 10, 5]);
    on(&app, "2026-12-30");
    call(&app, "study.start", json!({ "source": "due", "method": "flip" }));
    call(&app, "cards.delete", json!({ "ids": [ids[0]] }));
    let study = call(&app, "study.state", json!({}));
    assert_eq!((&study["question"]["card"], &study["total"]), (&json!(ids[1]), &json!(9)));
    // Pressed twice: one answer.
    let first = call(&app, "study.answer", json!({ "card": ids[1], "verdict": "right" }))["answer"]["id"].clone();
    assert_eq!(call(&app, "study.answer", json!({ "card": ids[1], "verdict": "wrong" }))["answer"]["id"], first);
    assert_eq!(call(&app, "study.start", json!({ "source": "due", "method": "flip" }))["result"]["answers"], json!([]));
}

#[test]
fn keeps_only_cards_the_text_bears_out() {
    let app = App::test("ko", T);
    call(&app, "sample.load", json!({}));
    let text = call(&app, "make.state", json!({}))["text"].as_str().unwrap().to_string();
    let card = |f: &str, b: &str, e: &str, q: &str| json!({ "front": f, "back": b, "example": e, "quote": q });
    answers(
        &app,
        json!({ "name": "기차 여행", "cards": [
            card("cancel", "취소하다", "After a long delay, our train was cancelled because of heavy snow.", "train  was cancelled"),
            card("delay", "지연", "", "long delay"),
            card("Delay ", "늦음", "", "long delay"),
            card("ghost", "유령", "", "a ghost"),
            card("queue", "", "", "queue"),
            card("voucher", "교환권", "I have a voucher.", "a voucher")
        ] }),
    );
    call(&app, "make.target", json!({ "deck": 1 }));
    assert_eq!(call(&app, "make.start", json!({ "text": text, "kind": "word", "level": "auto" }))["started"], true);
    let m = finished(&app);
    let rows = m["rows"].as_array().unwrap();
    assert_eq!(rows.iter().map(|r| r["front"].as_str().unwrap()).collect::<Vec<_>>(), ["cancel", "delay", "voucher"]);
    assert_eq!((&m["state"], &m["dropped"], &m["chosen"]), (&json!("done"), &json!(1), &json!(2)));
    assert_eq!((&rows[0]["back_ai"], &rows[0]["example_ai"], &rows[2]["example_ai"]), (&json!(true), &json!(false), &json!(true)));
    assert_eq!((&rows[1]["duplicate"], &rows[1]["chosen"]), (&json!(true), &json!(false)));
    let m = call(&app, "make.target", json!({ "deck": null }));
    assert_eq!((&m["target"]["name"], &m["chosen"]), (&json!("기차 여행"), &json!(3)));
    assert_eq!(call(&app, "make.update", json!({ "id": rows[0]["id"], "back": "취소" }))["back_ai"], false);
    assert_eq!(call(&app, "make.start", json!({ "text": text, "kind": "word", "level": "auto" }))["waiting"], 3);
    let saved = call(&app, "make.save", json!({}));
    assert_eq!((&saved["n"], &saved["name"]), (&json!(3), &json!("기차 여행")));
    // Made from the sample's own text: gone with the sample, except the one that was corrected.
    call(&app, "sample.clear", json!({}));
    assert_eq!(call(&app, "state", json!({}))["cards"], 1);
}

#[test]
fn tries_twice_and_keeps_what_was_made_before_it_failed() {
    let app = App::test("en", T);
    let tries = Arc::new(AtomicUsize::new(0));
    let seen = tries.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| match seen.fetch_add(1, Ordering::Relaxed) {
        1 => Ok(json!({ "value": { "name": "n", "cards": [{ "front": "word0", "back": "b", "example": "", "quote": "word0" }] } })),
        _ => Err("no answer".into()),
    }));
    let list = (0..30).map(|n| format!("word{n}")).collect::<Vec<_>>().join("\n");
    call(&app, "make.start", json!({ "text": list, "kind": "word", "level": "auto" }));
    let m = finished(&app);
    assert_eq!((&m["state"], &m["done"], &m["total"], m["rows"].as_array().unwrap().len()), (&json!("failed"), &json!(1), &json!(2), 1));
    assert_eq!(tries.load(Ordering::Relaxed), 4);
    assert_eq!(m["text"], list);
}

#[test]
fn stops_making_cards() {
    let app = App::test("en", T);
    let late = app.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        late.call("make.stop", &json!({})).unwrap();
        Ok(json!({ "value": { "name": "n", "cards": [{ "front": "a", "back": "b", "example": "", "quote": "a" }] } }))
    }));
    call(&app, "make.start", json!({ "text": "a", "kind": "word", "level": "auto" }));
    let m = finished(&app);
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert_eq!((&m["state"], call(&app, "make.state", json!({}))["rows"].as_array().unwrap().len()), (&json!("stopped"), 0));
}

#[test]
fn checks_names_cards_and_duplicates() {
    let app = App::test("en", T);
    let (d, ids) = deck(&app, "word", &[("Delay", "x")]);
    assert_eq!(fault(&app, "decks.add", json!({ "name": " DECK  word ", "kind": "word" })), "bad.name_taken");
    assert_eq!(fault(&app, "decks.add", json!({ "name": " " })), "bad.name");
    assert_eq!(call(&app, "cards.add", json!({ "deck": d, "rows": [{ "front": "delay ", "back": "y" }] })), json!({ "ids": [], "duplicates": [0] }));
    assert_eq!(fault(&app, "cards.add", json!({ "deck": d, "rows": [{ "front": "a".repeat(201), "back": "y" }] })), "bad.front_long");
    assert_eq!(call(&app, "make.split", json!({ "text": "delay\ta\nnew\tb\nnew\tc", "kind": "word" }))["n"], 3);
    let m = call(&app, "make.target", json!({ "deck": d }));
    assert_eq!(m["rows"].as_array().unwrap().iter().map(|r| r["chosen"].as_bool().unwrap()).collect::<Vec<_>>(), [false, true, false]);
    let first = m["rows"][1]["id"].clone();
    call(&app, "make.update", json!({ "id": first, "back": "" }));
    assert_eq!(call(&app, "make.save", json!({}))["wrong"], json!([{ "id": first, "bad": "bad.back" }]));
    call(&app, "decks.delete", json!({ "id": d }));
    assert_eq!(fault(&app, "cards.get", json!({ "id": ids[0] })), "error.no_card");
    assert_eq!(fault(&app, "deck", json!({ "id": d })), "error.no_deck");
}

#[test]
fn quizzes_without_telling_the_answer() {
    let app = App::test("ko", T);
    tool(&app, "flashcards_samples", json!({ "action": "add" }));
    let q = tool(&app, "flashcards_study", json!({ "action": "start" }));
    assert_eq!(q["question"]["ask"], "luggage");
    assert!(!q.to_string().contains("여행 가방") && !q.to_string().contains("too heavy"));
    answers(&app, json!({ "verdict": "wrong", "why": "w", "hint": "h" }));
    let a = tool(&app, "flashcards_study", json!({ "action": "answer", "card_id": q["question"]["card_id"], "said": "비행기" }));
    assert_eq!((&a["answer"]["verdict"], &a["answer"]["right_answer"], &a["answer"]["hint"]), (&json!("wrong"), &json!("짐, 여행 가방"), &json!("h")));
    let v = tool(&app, "flashcards_study", json!({ "action": "set_verdict", "answer_id": a["answer"]["answer_id"], "verdict": "right" }));
    assert_eq!(v["box"]["to"], 4);
    assert_eq!(tool(&app, "flashcards_study", json!({ "action": "start" }))["question"]["ask"], "delay");
    assert_eq!(tool(&app, "flashcards_study", json!({ "action": "result" }))["right"], 1);
    assert_eq!(tool(&app, "flashcards_today", json!({}))["due"], 4);
    assert!(tools::call(&app, "flashcards_cards", &json!({ "deck_id": 99 }), None, false).unwrap_err().1.contains("flashcards_decks"));
}

#[test]
fn saves_proposals_for_an_assistant() {
    let app = App::test("en", T);
    let (d, _) = deck(&app, "word", &[("a", "x")]);
    let p = tool(&app, "flashcards_make", json!({ "text": "a\t1\nb\t2\nc\t3", "split": true }));
    let ids: Vec<Value> = p["proposals"].as_array().unwrap().iter().map(|r| r["id"].clone()).collect();
    assert!(tools::call(&app, "flashcards_make", &json!({ "text": "z\t1", "split": true }), None, false).unwrap_err().1.contains("3 proposed"));
    let s = tool(&app, "edit_flashcard_proposals", json!({ "action": "save", "deck_id": d, "ids": [ids[0], ids[1]] }));
    assert_eq!((&s["saved"], &s["skipped_duplicates"][0]["front"]), (&json!(1), &json!("a")));
    let s = tool(&app, "edit_flashcard_proposals", json!({ "action": "save", "deck_name": "New", "allow_duplicates": true }));
    assert_eq!((&s["deck_name"], call(&app, "make.state", json!({}))["rows"].as_array().unwrap().len()), (&json!("New"), 0));
}

#[test]
fn leaves_the_choice_of_the_others_as_it_was() {
    let app = App::test("en", T);
    let p = tool(&app, "flashcards_make", json!({ "text": "a\t1\nb\t2\nc\t3", "split": true }));
    let id = |n: usize| p["proposals"][n]["id"].clone();
    call(&app, "make.update", json!({ "id": id(1), "chosen": false }));
    tool(&app, "edit_flashcard_proposals", json!({ "action": "save", "deck_name": "One", "ids": [id(0)] }));
    let rows = call(&app, "make.state", json!({}))["rows"].clone();
    assert_eq!((&rows[0]["chosen"], &rows[1]["chosen"]), (&json!(false), &json!(true)));
    assert_eq!(tool(&app, "edit_flashcard_proposals", json!({ "action": "save", "deck_name": "Two" }))["saved"], 1);
}

#[test]
fn takes_a_number_as_a_keyboard_writes_it() {
    for (card, said) in [("6·25 전쟁", "6.25 전쟁"), ("1990–2000", "1990-2000"), ("½", "1/2"), ("1,000", "1000"), ("−5", "-5")] {
        assert!(front_matches("word", card, said), "front {card}: {said}");
        assert!(back_matches("word", card, said), "back {card}: {said}");
    }
}

#[test]
fn does_not_keep_the_text_of_cards_that_are_saved() {
    let app = App::test("en", T);
    let kept = || crate::db::count(&app.db().unwrap(), "SELECT count(*) FROM settings WHERE value LIKE '%private%'", []).unwrap();
    call(&app, "make.split", json!({ "text": "private\t1", "kind": "word" }));
    assert_ne!(kept(), 0);
    call(&app, "make.save", json!({}));
    assert_eq!(kept(), 0);
}

#[test]
fn keeps_the_next_text_when_cards_are_saved() {
    let app = App::test("en", T);
    let save = |next: &str| {
        call(&app, "make.split", json!({ "text": "a\t1", "kind": "word" }));
        call(&app, "make.draft", json!({ "text": next }));
        call(&app, "make.save", json!({}));
        call(&app, "make.state", json!({}))["text"].clone()
    };
    assert_eq!(save("a\t1"), "");
    assert_eq!(save("the next text"), "the next text");
}

#[test]
fn does_not_choose_again_what_was_left_out() {
    let app = App::test("en", T);
    let (d, _) = deck(&app, "word", &[("b", "2"), ("c", "3")]);
    let chosen = |m: Value| m["rows"].as_array().unwrap().iter().map(|r| r["chosen"] == true).collect::<Vec<_>>();
    call(&app, "make.split", json!({ "text": "a\t1\nb\t2\nc\t3", "kind": "word" }));
    call(&app, "make.update", json!({ "id": 2, "chosen": false }));
    assert_eq!(chosen(call(&app, "make.target", json!({ "deck": d }))), [true, false, false]);
    assert_eq!(chosen(call(&app, "make.target", json!({ "deck": null }))), [true, false, true]);
}

#[test]
fn keeps_a_sample_card_corrected_before_it_was_saved() {
    let app = App::test("ko", T);
    call(&app, "sample.load", json!({}));
    let text = call(&app, "make.state", json!({}))["text"].clone();
    let card = |word: &str| json!({ "front": word, "back": "x", "example": "", "quote": word });
    answers(&app, json!({ "name": "n", "cards": [card("train"), card("snow")] }));
    call(&app, "make.start", json!({ "text": text, "kind": "word" }));
    let id = finished(&app)["rows"][0]["id"].clone();
    call(&app, "make.update", json!({ "id": id, "back": "mine" }));
    call(&app, "make.save", json!({}));
    call(&app, "sample.clear", json!({}));
    let s = call(&app, "state", json!({}));
    assert_eq!((&s["cards"], &s["decks"][0]["sample"]), (&json!(1), &json!(false)));
}

#[test]
fn does_not_start_what_needs_the_model_outside_the_app() {
    let app = App::test("en", T);
    let server = Server(app.clone());
    server.call("flashcards_make", &json!({ "text": "a\t1", "split": true }));
    assert_eq!(server.call("flashcards_make", &json!({ "text": "b" }))["isError"], true);
    let m = call(&app, "make.state", json!({}));
    assert_eq!((&m["state"], &m["rows"][0]["front"]), (&json!("done"), &json!("a")));
}

#[test]
fn counts_all_cards_often_missed() {
    let app = App::test("en", T);
    let names: Vec<String> = (0..12).map(|n| format!("w{n}")).collect();
    let rows: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "x")).collect();
    let (d, _) = deck(&app, "word", &rows);
    for _ in 0..2 {
        let mut study = call(&app, "study.start", json!({ "source": "deck", "deck": d, "method": "flip" }));
        loop {
            while let Some(card) = study["question"]["card"].as_i64() {
                study = call(&app, "study.answer", json!({ "card": card, "verdict": "wrong" }))["study"].clone();
            }
            if study["left"] == 0 {
                break;
            }
            study = call(&app, "study.next", json!({}));
        }
    }
    assert_eq!(tool(&app, "flashcards_cards", json!({ "often_wrong": true }))["total"], 12);
    assert_eq!(call(&app, "stats", json!({}))["often"].as_array().unwrap().len(), 10);
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = App::test("en", T);
    let (d, ids) = deck(&app, "word", &[("a", "x"), ("b", "y")]);
    let args = json!({ "action": "delete", "deck_id": d });
    assert!(tools::call(&app, "edit_flashcard_deck", &args, None, false).unwrap_err().1.contains("approval"));
    let card = tools::card_for(&app, "edit_flashcard_deck", &args, "ko").unwrap();
    assert_eq!((&card["title"], &card["rows"][1]["value"]), (&json!("단어장 지우기"), &json!("2")));
    call(&app, "cards.delete", json!({ "ids": [ids[0]] }));
    assert!(tools::call(&app, "edit_flashcard_deck", &args, Some(&card["stamp"]), false).is_err());
    let args = json!({ "action": "delete", "ids": [ids[1]] });
    let card = tools::card_for(&app, "edit_flashcard", &args, "ko").unwrap();
    assert_eq!(card["rows"][0]["value"], "b");
    tools::call(&app, "edit_flashcard", &args, Some(&card["stamp"]), false).unwrap();
    assert_eq!(call(&app, "state", json!({}))["cards"], 0);
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = App::test("en", T);
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    assert_eq!(tools::list(false).len(), 11);
    assert!(tools::list(true).iter().all(|t| t["ask"].is_null() && !t["description"].as_str().unwrap().contains("approves")));
    server.call("flashcards_samples", &json!({ "action": "add" }));
    assert_eq!(call(&app, "state", json!({}))["cards"], 13);
    assert_eq!(server.call("flashcards_samples", &json!({ "action": "remove" }))["isError"], true);
    assert_eq!(server.call("flashcards_nothing", &json!({}))["isError"], true);
}

#[test]
fn every_part_of_the_screen_is_declared() {
    let (left_out, data) = (tools::left_out(), tools::data());
    let all = tools::list(false);
    let covered: Vec<&str> = all.iter().flat_map(|t| t["covers"].as_array().unwrap()).filter_map(Value::as_str).collect();
    for m in METHODS {
        assert_ne!(covered.contains(m), left_out[m].is_string(), "{m} is either covered or left out");
    }
    assert!(covered.iter().chain(&tools::asking()).all(|m| METHODS.contains(m)));
    assert_eq!(tools::asking(), ["make.discard", "decks.delete", "cards.delete", "sample.clear"]);
    let c = App::test("en", T).db().unwrap();
    let tables = crate::db::all(&c, "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'", [], |r| r.get::<_, String>(0)).unwrap();
    assert!(!tables.is_empty() && tables.iter().all(|t| data[t]["reads"][0].is_string() && data[t]["changes"][0].is_string()));
}

#[test]
fn sets_for_an_assistant_what_the_screen_sets() {
    let app = App::test("en", T);
    let (d, _) = deck(&app, "word", &[("a", "x")]);
    tool(&app, "flashcards_make", json!({ "text": "a\t1\nb\t2", "split": true }));
    let p = tool(&app, "edit_flashcard_proposals", json!({ "action": "set_deck", "deck_id": d }));
    assert_eq!((&p["deck_id"], &p["proposals"][0]["duplicate"]), (&json!(d), &json!(true)));
    let p = tool(&app, "edit_flashcard_proposals", json!({ "action": "choose_all", "chosen": false }));
    assert_eq!(p["proposals"][1]["chosen"], false);
    assert_eq!(tool(&app, "flashcards_proposals", json!({}))["box"]["text"], "a\t1\nb\t2");
    tool(&app, "flashcards_study", json!({ "action": "set_options", "direction": "reverse", "method": "flip" }));
    assert_eq!(tool(&app, "flashcards_today", json!({}))["screen_starts_with"], json!({ "direction": "reverse", "method": "flip" }));
    tool(&app, "flashcards_study", json!({ "action": "start" }));
    tool(&app, "flashcards_study", json!({ "action": "end" }));
    assert_eq!(tool(&app, "flashcards_today", json!({}))["open_round"], Value::Null);
}

#[test]
fn drops_only_the_proposals_the_card_showed() {
    let app = App::test("en", T);
    let args = json!({ "action": "discard" });
    tool(&app, "flashcards_make", json!({ "text": "a\t1\nb\t2", "split": true }));
    assert!(tools::call(&app, "edit_flashcard_proposals", &args, None, false).unwrap_err().1.contains("approval"));
    let card = tools::card_for(&app, "edit_flashcard_proposals", &args, "ko").unwrap();
    assert_eq!((&card["title"], &card["rows"][0]["value"]), (&json!("제안 버리기"), &json!("a\nb")));
    call(&app, "make.update", json!({ "id": 1, "back": "mine" }));
    assert!(tools::call(&app, "edit_flashcard_proposals", &args, Some(&card["stamp"]), false).is_err());
    let card = tools::card_for(&app, "edit_flashcard_proposals", &args, "ko").unwrap();
    tools::call(&app, "edit_flashcard_proposals", &args, Some(&card["stamp"]), false).unwrap();
    assert_eq!(call(&app, "make.state", json!({}))["rows"], json!([]));
}

#[test]
fn reads_the_variables_of_either_app() {
    for prefix in ["TTING_TASK_MANAGER_", "TTING_OS_"] {
        let read = |key: &str| (key == format!("{prefix}PLUGIN_DB")).then(|| prefix.into());
        assert_eq!(find_app_env("PLUGIN_DB", read).as_deref(), Some(prefix));
    }
    let empty_first = |key: &str| Some(if key.starts_with("TTING_OS_") { "os" } else { "" }.to_string());
    assert_eq!(find_app_env("PLUGIN_DB", empty_first).as_deref(), Some("os"));
}
