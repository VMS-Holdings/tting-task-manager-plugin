use super::*;
use crate::llm;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

const SVG: &str = "<svg viewBox=\"0 0 400 300\"><rect x=\"40\" y=\"200\" width=\"300\" height=\"20\" fill=\"ink\"/><circle cx=\"200\" cy=\"150\" r=\"50\" fill=\"accent\"/><rect x=\"90\" y=\"90\" width=\"60\" height=\"110\" fill=\"second\"/></svg>";

fn input(params: &Value) -> Value {
    plugin_kit::serde_json::from_str(params["input"].as_str().unwrap()).unwrap()
}

/// Which of the calls this is, by what its answer looks like.
fn asked(params: &Value) -> &'static str {
    let props = &params["schema"]["properties"];
    let slide = &props["slides"]["items"]["properties"];
    if props["svg"].is_object() {
        "draw"
    } else if slide["points"].is_object() && slide["layout"].is_null() {
        "outline"
    } else if slide["points"].is_null() {
        "plan"
    } else if slide["of"].is_object() {
        "ask"
    } else {
        "write"
    }
}

fn blank_slide() -> Value {
    json!({ "layout": "body", "title": "", "text": "", "points": [], "items": [], "quote": "", "by": "", "chart": "", "rows": [], "notes": "", "picture": "" })
}

fn with(more: Value) -> Value {
    let mut v = blank_slide();
    v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    v
}

/// A model that does what it is asked.
fn good(params: &Value) -> Value {
    let i = input(params);
    let slides = || i["slides"].as_array().unwrap().clone();
    let value = match asked(params) {
        "outline" => {
            let count = i["count"].as_u64().unwrap();
            json!({ "slides": (1..=count).map(|n| json!({ "title": format!("제목 {n}번째"), "points": ["하나를 말해요", "둘을 말해요", "- 셋을 말해요"] })).collect::<Vec<_>>() })
        }
        "plan" => json!({ "slides": slides().iter().map(|s| json!({ "n": s["n"], "layout": (["cover", "boxes", "text_pic"][(s["n"].as_u64().unwrap() as usize - 1) % 3]), "picture": "A cup" })).collect::<Vec<_>>() }),
        "write" => json!({ "slides": slides().iter().map(|s| {
            let mut v = with(json!({ "n": s["n"], "title": format!("쓴 제목 {}", s["layout"].as_str().unwrap()), "notes": "말할 것" }));
            if s["layout"] == "boxes" { v["items"] = json!([{ "title": "가", "text": "글", "value": "", "icon": "" }, { "title": "나", "text": "글", "value": "", "icon": "" }]) } else { v["points"] = json!(["**쓴** 점 하나", "쓴 점 둘"]) }
            v
        }).collect::<Vec<_>>() }),
        "ask" => json!({ "slides": slides().iter().map(|s| { let mut v = s.clone(); v["of"] = s["n"].clone(); v["title"] = json!(format!("고친 {}", s["title"].as_str().unwrap())); v }).collect::<Vec<_>>(), "remove": [] }),
        _ => json!({ "svg": SVG }),
    };
    json!({ "value": value })
}

fn draft(app: &App, set: Value) -> Value {
    let mut whole = json!({ "input": "동네 카페", "count": 3, "lang": "ko" });
    whole.as_object_mut().unwrap().extend(set.as_object().unwrap().clone());
    call(app, "draft.save", json!({ "id": 0, "set": whole }))
}

fn outlined(app: &App, set: Value) -> Value {
    let d = draft(app, set);
    let job = wait(app, &call(app, "draft.outline", json!({ "id": d["id"] }))["job"]);
    assert_eq!(job["state"], "done", "{job}");
    d["id"].clone()
}

fn slides(app: &App, deck: &Value) -> Vec<Value> {
    call(app, "deck.get", json!({ "id": deck }))["slides"].as_array().unwrap().iter().map(|v| v["slide"].clone()).collect()
}

#[test]
fn makes_an_outline_and_then_slides() {
    let app = open("ko");
    app.host.stand_in(|_, p| Ok(good(p)));
    let id = outlined(&app, json!({}));
    let d = call(&app, "draft.get", json!({ "id": id }));
    assert_eq!((d["step"].as_str(), d["count"].as_i64()), (Some("outline"), Some(3)));
    assert_eq!(d["items"][0]["text"], "제목 1번째\n- 하나를 말해요\n- 둘을 말해요\n- 셋을 말해요");
    let made = call(&app, "make", json!({ "draft": id }));
    let job = wait(&app, &made["job"]);
    assert_eq!((job["state"].as_str(), job["done"].as_i64(), job["result"]["by"].as_str()), (Some("done"), Some(3), Some("model")), "{job}");
    let all = slides(&app, &made["deck"]);
    assert_eq!(all.iter().map(|s| s["layout"].as_str().unwrap()).collect::<Vec<_>>(), ["cover", "boxes", "text_pic"]);
    assert_eq!(all[2]["blocks"][0]["items"][0]["runs"][0]["t"], "쓴 점 하나");
    assert_eq!(all[2]["notes"], "말할 것");
    assert!(all[0]["accent"]["pic"].as_i64().unwrap() > 0 && all[2]["accent"]["pic"].as_i64().unwrap() > 0 && all[1]["accent"]["pic"] == 0);
    let d = call(&app, "deck.get", json!({ "id": made["deck"] }));
    assert_eq!((&d["waiting"], &d["undo"], d["name"].as_str()), (&json!(0), &json!(false), Some("제목 1번째")));
    assert_eq!(call(&app, "versions", json!({ "deck": made["deck"] }))["rows"][0]["why"], "what.made");
    assert_eq!(call(&app, "draft.get", json!({ "id": id }))["step"], "done");
    assert!(call(&app, "decks", json!({}))["drafts"].as_array().unwrap().is_empty());
}

#[test]
fn a_new_outline_can_be_taken_back() {
    let app = open("ko");
    let d = draft(&app, json!({}));
    let first = call(&app, "draft.outline", json!({ "id": d["id"], "ai": false }))["draft"].clone();
    assert_eq!(first["items"][1]["title"], "왜 중요한가");
    app.host.stand_in(|_, p| Ok(good(p)));
    wait(&app, &call(&app, "draft.outline", json!({ "id": d["id"] }))["job"]);
    let owner = json!({ "owner": format!("draft:{}", d["id"]) });
    let back = call(&app, "undo", owner.clone());
    assert_eq!(back["items"][1]["title"], "왜 중요한가");
    assert_eq!(call(&app, "redo", owner)["items"][1]["title"], "제목 2번째");
}

#[test]
fn goes_on_by_rules_when_there_is_no_model() {
    let app = open("ko");
    let calls = Arc::new(AtomicUsize::new(0));
    let n = calls.clone();
    app.host.stand_in(move |_, _| { n.fetch_add(1, SeqCst); Err("no model is connected".into()) });
    let d = draft(&app, json!({}));
    let job = wait(&app, &call(&app, "draft.outline", json!({ "id": d["id"] }))["job"]);
    assert_eq!((job["state"].as_str(), job["error"].as_str()), (Some("failed"), Some("error.outline_no_model")));
    assert_eq!(calls.load(SeqCst), 1);
    assert_eq!(call(&app, "draft.get", json!({ "id": d["id"] }))["items"][2]["title"], "정리와 다음 할 일");
    assert_eq!(call(&app, "start", json!({}))["model"], false);
    let made = call(&app, "make", json!({ "draft": d["id"] }));
    let job = wait(&app, &made["job"]);
    assert_eq!((job["state"].as_str(), job["result"]["by"].as_str(), calls.load(SeqCst)), (Some("done"), Some("rules"), 2));
    assert!(slides(&app, &made["deck"]).iter().all(|s| s["state"] == "outline"));
}

#[test]
fn asks_once_more_for_a_useless_answer_and_keeps_the_outline_of_those_two() {
    let app = open("ko");
    let writes = Arc::new(AtomicUsize::new(0));
    let n = writes.clone();
    app.host.stand_in(move |_, p| {
        if asked(p) == "write" && input(p)["slides"][0]["n"] == 1 {
            n.fetch_add(1, SeqCst);
            return Ok(json!({ "value": { "slides": "nonsense" } }));
        }
        Ok(good(p))
    });
    let id = outlined(&app, json!({}));
    let made = call(&app, "make", json!({ "draft": id }));
    wait(&app, &made["job"]);
    let all = slides(&app, &made["deck"]);
    assert_eq!(all.iter().map(|s| s["state"].as_str().unwrap()).collect::<Vec<_>>(), ["outline", "outline", "done"]);
    assert_eq!((all[1]["title"][0]["t"].as_str(), writes.load(SeqCst)), (Some("제목 2번째"), 2));
    app.host.stand_in(|_, p| Ok(good(p)));
    wait(&app, &call(&app, "make", json!({ "again": made["deck"] }))["job"]);
    let all = slides(&app, &made["deck"]);
    assert!(all.iter().all(|s| s["state"] == "done") && all[1]["title"][0]["t"] == "쓴 제목 boxes");
    assert_eq!(fault(&app, "make", json!({ "again": made["deck"] })), "error.nothing_waits");
}

#[test]
fn an_answer_that_comes_late_leaves_the_words_of_the_person() {
    let app = open("ko");
    let go = Arc::new(AtomicBool::new(false));
    let open_door = go.clone();
    app.host.stand_in(move |_, p| {
        while asked(p) == "write" && !go.load(SeqCst) {
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(good(p))
    });
    let id = outlined(&app, json!({}));
    let made = call(&app, "make", json!({ "draft": id }));
    let deck = &made["deck"];
    assert_eq!(call(&app, "deck.get", json!({ "id": deck }))["waiting"], 3);
    assert_eq!(fault(&app, "make", json!({ "again": deck })), "error.busy");
    assert_eq!(fault(&app, "ask", json!({ "deck": deck, "words": "짧게" })), "error.no_slides");
    let ids = order(&app, deck);
    call(&app, "slide.part", json!({ "deck": deck, "slide": ids[1], "part": "title", "value": [{ "t": "내가 쓴 제목" }] }));
    call(&app, "slide.delete", json!({ "deck": deck, "ids": [ids[2]] }));
    open_door.store(true, SeqCst);
    wait(&app, &made["job"]);
    assert_eq!(titles(&app, deck), ["쓴 제목 cover", "내가 쓴 제목"]);
}

#[test]
fn stopping_fills_the_rest_with_the_outline_and_drops_the_late_answer() {
    let app = open("ko");
    let go = Arc::new(AtomicBool::new(false));
    let door = go.clone();
    app.host.stand_in(move |_, p| {
        while asked(p) == "write" && input(p)["slides"][0]["n"] == 3 && !go.load(SeqCst) {
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(good(p))
    });
    let id = outlined(&app, json!({}));
    let made = call(&app, "make", json!({ "draft": id }));
    while call(&app, "deck.get", json!({ "id": made["deck"] }))["waiting"] != 1 {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(call(&app, "job.stop", json!({ "key": made["job"]["key"] }))["state"], "stopped");
    door.store(true, SeqCst);
    std::thread::sleep(Duration::from_millis(150));
    let all = slides(&app, &made["deck"]);
    assert_eq!(all.iter().map(|s| s["state"].as_str().unwrap()).collect::<Vec<_>>(), ["done", "done", "outline"]);
    assert_eq!(all[2]["title"][0]["t"], "제목 3번째");
}

#[test]
fn goes_on_after_the_app_was_closed() {
    let app = open("ko");
    app.host.stand_in(|_, p| Ok(good(p)));
    let id = outlined(&app, json!({}));
    let deck = call(&app, "make", json!({ "draft": id }));
    wait(&app, &deck["job"]);
    // As it would be when the app closed before the second slide was there.
    let two = order(&app, &deck["deck"])[1];
    let c = app.db().unwrap();
    c.execute("UPDATE slides SET data = json_set(data, '$.state', 'wait', '$.outline', '남은 것' || char(10) || '- 점', '$.blocks', json('[]')) WHERE id = ?1", [two]).unwrap();
    c.execute("UPDATE decks SET data = json_set(data, '$.waiting', 1)", []).unwrap();
    c.execute("UPDATE drafts SET step = 'making'", []).unwrap();
    let list = call(&app, "decks", json!({}));
    assert_eq!((&list["rows"][0]["making"], &list["drafts"][0]["done"]), (&json!({ "done": 2, "total": 3 }), &json!(2)));
    wait(&app, &call(&app, "make", json!({ "again": deck["deck"] }))["job"]);
    assert_eq!(call(&app, "deck.get", json!({ "id": deck["deck"] }))["waiting"], 0);
    assert_eq!(slides(&app, &deck["deck"])[1]["blocks"][0]["items"].as_array().unwrap().len(), 2);
}

#[test]
fn keeps_the_words_of_the_person_letter_for_letter() {
    let app = open("ko");
    app.host.stand_in(|_, p| if asked(p) == "write" { panic!("nothing to write") } else { Ok(good(p)) });
    let text = "첫 장\n원문 그대로 2024년\n---\n둘째\n- 이름: 글\n- 둘: 글 40%";
    let d = draft(&app, json!({ "way": "text", "input": text, "split": "mine", "handling": "keep", "pictures": "none" }));
    let o = call(&app, "draft.outline", json!({ "id": d["id"], "ai": true }));
    assert_eq!(o["draft"]["items"].as_array().unwrap().len(), 2);
    let made = call(&app, "make", json!({ "draft": d["id"] }));
    wait(&app, &made["job"]);
    let shown: String = slides(&app, &made["deck"]).iter().map(|s| crate::words::of(&plugin_kit::serde_json::from_value(s.clone()).unwrap()).shown() + "\n").collect();
    let plain = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    assert_eq!(plain(&shown), plain(text));
}

#[test]
fn marks_figures_and_shortens_once() {
    let app = open("ko");
    let tries = Arc::new(AtomicUsize::new(0));
    let n = tries.clone();
    app.host.stand_in(move |_, p| {
        if asked(p) != "write" {
            return Ok(good(p));
        }
        let long = input(p)["too_long"].is_null();
        n.fetch_add(1, SeqCst);
        let all: Vec<Value> = input(p)["slides"].as_array().unwrap().iter().map(|s| with(json!({ "n": s["n"], "title": "제목", "text": if long && s["n"] == 3 { "말 ".repeat(91) } else { "손님이 40% 늘었어요".to_string() } }))).collect();
        Ok(json!({ "value": { "slides": all } }))
    });
    let id = outlined(&app, json!({ "pictures": "none" }));
    let made = call(&app, "make", json!({ "draft": id }));
    wait(&app, &made["job"]);
    let all = slides(&app, &made["deck"]);
    assert_eq!((tries.load(SeqCst), &all[2]["numbers"]), (3, &json!(["40%"])));
    let id = order(&app, &made["deck"])[2];
    call(&app, "slide.set", json!({ "deck": made["deck"], "slides": [id], "set": { "numbers": [] } }));
    assert!(slides(&app, &made["deck"])[2]["numbers"].as_array().unwrap().is_empty());
}

#[test]
fn a_change_is_seen_before_it_is_taken() {
    let app = open("ko");
    app.host.stand_in(|_, p| Ok(good(p)));
    let id = outlined(&app, json!({ "pictures": "none" }));
    let deck = call(&app, "make", json!({ "draft": id, "ai": false }))["deck"].clone();
    let ids = order(&app, &deck);
    let ask = |a: Value| { let mut a = a; a["deck"] = deck.clone(); wait(&app, &call(&app, "ask", a)["job"]) };
    assert_eq!(fault(&app, "ask", json!({ "deck": deck })), "error.ask_empty");
    assert_eq!(fault(&app, "ask", json!({ "deck": deck, "quick": "translate" })), "error.bad_value");
    assert_eq!(ask(json!({ "ids": [ids[1]], "quick": "improve" }))["state"], "done");
    let s = call(&app, "suggestion", json!({ "deck": deck }));
    assert_eq!((s["slides"].as_array().unwrap().len(), &s["slides"][0]["of"], &s["stale"]), (1, &json!(ids[1]), &json!(false)));
    assert_eq!(titles(&app, &deck)[1], "제목 2번째");
    call(&app, "slide.part", json!({ "deck": deck, "slide": ids[1], "part": "title", "value": [{ "t": "그사이" }] }));
    assert_eq!(fault(&app, "suggestion.take", json!({ "deck": deck })), "error.suggestion_old");
    call(&app, "suggestion.take", json!({ "deck": deck, "force": true }));
    assert_eq!(titles(&app, &deck)[1], "고친 제목 2번째");
    assert_eq!(call(&app, "suggestion", json!({ "deck": deck })), Value::Null);
    call(&app, "undo", json!({ "owner": format!("deck:{deck}") }));
    assert_eq!(titles(&app, &deck)[1], "그사이");
    ask(json!({ "words": "모두 고쳐 줘" }));
    call(&app, "suggestion.take", json!({ "deck": deck }));
    assert!(titles(&app, &deck).iter().all(|t| t.starts_with("고친")));
    assert_eq!(call(&app, "versions", json!({ "deck": deck }))["rows"][0]["why"], "what.before_ask");
}

#[test]
fn a_change_can_add_and_remove_slides() {
    let app = open("ko");
    app.host.stand_in(|_, p| Ok(good(p)));
    let id = outlined(&app, json!({ "pictures": "none" }));
    let deck = call(&app, "make", json!({ "draft": id, "ai": false }))["deck"].clone();
    let ids = order(&app, &deck);
    app.host.stand_in(|_, p| {
        let first = input(p)["slides"][0].clone();
        let new = |t: &str| with(json!({ "of": 0, "title": t, "points": ["점"] }));
        let mut same = first.clone();
        same["of"] = first["n"].clone();
        Ok(json!({ "value": { "slides": [same, new("새 하나"), new("새 둘")], "remove": [2] } }))
    });
    wait(&app, &call(&app, "ask", json!({ "deck": deck, "words": "나눠 줘" }))["job"]);
    let s = call(&app, "suggestion", json!({ "deck": deck }));
    assert_eq!(s["slides"].as_array().unwrap().iter().map(|e| (e["of"].as_i64().unwrap(), e["gone"] == true)).collect::<Vec<_>>(), [(0, false), (0, false), (ids[1], true)]);
    call(&app, "suggestion.take", json!({ "deck": deck }));
    assert_eq!(titles(&app, &deck), ["제목 1번째", "새 하나", "새 둘", "제목 3번째"]);
    wait(&app, &call(&app, "ask", json!({ "deck": deck, "words": "한 장 더", "add_after": ids[2], "count": 1 }))["job"]);
    call(&app, "suggestion.take", json!({ "deck": deck }));
    assert_eq!(titles(&app, &deck).len(), 7);
    app.host.stand_in(|_, _| Err("no model".into()));
    let job = wait(&app, &call(&app, "ask", json!({ "deck": deck, "quick": "shorter" }))["job"]);
    assert_eq!(job["error"], "error.no_model");
    app.host.stand_in(|_, p| Ok(json!({ "value": { "slides": input(p)["slides"].as_array().unwrap().iter().map(|s| { let mut v = s.clone(); v["of"] = s["n"].clone(); v }).collect::<Vec<_>>(), "remove": [] } })));
    let job = wait(&app, &call(&app, "ask", json!({ "deck": deck, "quick": "spelling" }))["job"]);
    assert_eq!(job["error"], "error.ask_same");
}

#[test]
fn draws_one_picture_and_says_when_it_is_no_good() {
    let app = open("ko");
    app.host.stand_in(|_, p| Ok(good(p)));
    let deck = call(&app, "deck.blank", json!({}))["deck"].clone();
    let slide = order(&app, &deck)[0];
    let draw = || wait(&app, &call(&app, "picture.draw", json!({ "deck": deck, "slide": slide, "part": "accent", "words": "컵" }))["job"]);
    assert_eq!(draw()["state"], "done");
    let pic = slides(&app, &deck)[0]["accent"]["pic"].clone();
    assert!(pic.as_i64().unwrap() > 0);
    assert_eq!(call(&app, "picture.info", json!({ "ids": [pic] }))["pictures"][pic.to_string()]["source"], "ai");
    app.host.stand_in(|_, _| Ok(json!({ "value": { "svg": "<svg viewBox='0 0 400 300'><text>no</text></svg>" } })));
    assert_eq!(draw()["error"], "error.drawing");
    assert_eq!(slides(&app, &deck)[0]["accent"]["pic"], pic);
}

#[test]
fn outline_items_part_and_join() {
    let app = open("ko");
    let d = draft(&app, json!({ "count": 2 }));
    let d = call(&app, "draft.outline", json!({ "id": d["id"], "ai": false }))["draft"].clone();
    let (id, first, second) = (d["id"].clone(), d["items"][0]["id"].clone(), d["items"][1]["id"].clone());
    let set = |text: &str, seen: Value| app.call("item.set", &json!({ "draft": id, "id": first, "text": text, "seen": seen }));
    let seen = d["items"][0]["rev"].clone();
    set("가나다\n- 점", seen.clone()).unwrap();
    assert_eq!(set("다른", seen).unwrap_err().1, "error.changed_elsewhere");
    let v = call(&app, "item.split", json!({ "draft": id, "id": first, "texts": ["가", "나\n- 점"] }));
    assert_eq!(v["count"], 3);
    let new = v["items"][1]["id"].clone();
    let v = call(&app, "item.merge", json!({ "draft": id, "id": new }));
    assert_eq!((v["items"][0]["text"].as_str(), v["caret"].as_i64()), (Some("가\n나\n- 점"), Some(2)));
    assert_eq!(fault(&app, "item.merge", json!({ "draft": id, "id": first })), "error.no_item_above");
    let v = call(&app, "item.move", json!({ "draft": id, "id": second, "after": 0 }));
    assert_eq!(v["items"][0]["id"], second);
    call(&app, "item.delete", json!({ "draft": id, "id": second }));
    let v = call(&app, "item.delete", json!({ "draft": id, "id": first }));
    assert_eq!((v["items"].as_array().unwrap().len(), v["items"][0]["text"].as_str()), (1, Some("")));
    assert_eq!(fault(&app, "make", json!({ "draft": id, "ai": false })), "error.outline_empty");
    call(&app, "draft.delete", json!({ "id": id }));
    assert_eq!(fault(&app, "draft.get", json!({ "id": id })), "error.draft_gone");
    call(&app, "draft.restore", json!({ "id": id }));
    call(&app, "undo", json!({ "owner": format!("draft:{id}") }));
}

#[test]
fn an_empty_draft_is_not_kept() {
    let app = open("ko");
    assert_eq!(call(&app, "draft.save", json!({ "id": 0, "set": { "input": "  " } })), Value::Null);
    assert_eq!(fault(&app, "draft.save", json!({ "id": 0, "set": { "input": "가", "count": 101 } })), "error.bad_value");
    assert_eq!(fault(&app, "draft.save", json!({ "id": 0, "set": { "input": "가", "nothing": 1 } })), "error.bad_value");
    assert_eq!(fault(&app, "draft.save", json!({ "id": 0, "set": { "way": "text", "input": "a".repeat(100_001) } })), "error.too_long");
    let d = draft(&app, json!({ "input": "가".repeat(501) }));
    assert_eq!(fault(&app, "draft.outline", json!({ "id": d["id"] })), "error.topic_long");
    let marks = vec!["가"; 112].join("\n---\n");
    let d = draft(&app, json!({ "way": "text", "input": marks, "split": "mine", "handling": "keep" }));
    let v = call(&app, "draft.outline", json!({ "id": d["id"] }))["draft"].clone();
    assert_eq!((&v["count"], &v["shown_count"], &v["items"][99]["over"], &v["items"][100]["over"]), (&json!(100), &json!(112), &json!(false), &json!(true)));
}

#[test]
fn every_choice_of_a_model_is_a_layout() {
    assert!(llm::layouts().contains(&"timeline") && !llm::layouts().contains(&"free") && !llm::layouts().contains(&"pics2"));
}

/// Makes a deck with a real model and writes it as a page: `SHOTS=<folder> MODEL=<command> TOPIC=<words> cargo test -- --ignored real`.
/// The command gets the folder of `system`, `input` and `schema`, and prints the answer.
#[test]
#[ignore = "asks a real model"]
fn real() {
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let (dir, command) = (std::path::PathBuf::from(env("SHOTS")), env("MODEL"));
    let app = open("ko");
    let n = AtomicUsize::new(0);
    let base = dir.clone();
    app.host.stand_in(move |_, p| {
        let call = base.join(format!("call-{}-{}", n.fetch_add(1, SeqCst), asked(p)));
        std::fs::create_dir_all(&call).map_err(|e| e.to_string())?;
        std::fs::write(call.join("system"), p["system"].as_str().unwrap()).unwrap();
        std::fs::write(call.join("input"), p["input"].as_str().unwrap()).unwrap();
        std::fs::write(call.join("schema"), p["schema"].to_string()).unwrap();
        let out = std::process::Command::new(&command).arg(&call).output().map_err(|e| e.to_string())?;
        std::fs::write(call.join("answer"), &out.stdout).unwrap();
        Ok(json!({ "value": plugin_kit::serde_json::from_slice::<Value>(&out.stdout).map_err(|e| e.to_string())? }))
    });
    let set: Value = plugin_kit::serde_json::from_str(&env("DRAFT")).unwrap();
    let patient = |job: &Value| loop {
        let j = call(&app, "job", json!({ "key": job["key"] }));
        if j["state"] != "running" {
            break j;
        }
        std::thread::sleep(Duration::from_millis(500));
    };
    let d = call(&app, "draft.save", json!({ "id": 0, "set": set }));
    println!("{}", patient(&call(&app, "draft.outline", json!({ "id": d["id"] }))["job"]));
    let made = call(&app, "make", json!({ "draft": d["id"] }));
    println!("{}", patient(&made["job"]));
    let ids = order(&app, &made["deck"]);
    let mut page = String::from("<body style='margin:0;display:grid;grid-template-columns:repeat(3,640px);gap:8px;background:#888'>");
    for v in call(&app, "slides.view", json!({ "deck": made["deck"], "ids": ids, "mode": "show" }))["slides"].as_array().unwrap() {
        println!("{} {} {} {}", v["slide"]["layout"], v["slide"]["state"], v["slide"]["numbers"], v["scene"]["over"]);
        page += &format!("<div>{}</div>", v["scene"]["svg"].as_str().unwrap());
    }
    std::fs::write(dir.join("real.html"), page).unwrap();
}
