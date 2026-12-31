use super::*;
use crate::texts::{MOST, TYPED_FOR};

fn versions(app: &App, script: i64, side: &str) -> Vec<(i64, String)> {
    let rows = call(app, "version.list", json!({ "script": script, "side": side }))["rows"].clone();
    rows.as_array().unwrap().iter().map(|r| (r["n"].as_i64().unwrap(), r["why"].as_str().unwrap().to_string())).collect()
}

fn text(app: &App, script: i64) -> Value {
    call(app, "script.get", json!({ "id": script }))["text"].clone()
}

#[test]
fn typing_goes_into_one_version_for_half_an_hour() {
    let app = open("en");
    let id = script(&app, "Pans");
    write(&app, id, "script", "One.");
    let second = write(&app, id, "script", "One. Two.");
    assert_eq!((&second["text"]["n"], &second["text"]["rev"]), (&json!(1), &json!(2)));
    let age = |ms: i64| app.db().unwrap().execute("UPDATE versions SET started = started - ?1 WHERE side = 'script'", [ms]).unwrap();
    age(TYPED_FOR - 60_000);
    assert_eq!(write(&app, id, "script", "Three.")["text"]["n"], 1);
    age(60_000);
    assert_eq!(write(&app, id, "script", "Four.")["text"]["n"], 2);
    let after_ai = tool(&app, "edit_script", json!({ "action": "write_script", "id": id, "rev": call(&app, "script.get", json!({ "id": id }))["rev"], "text": "Five." }));
    assert_eq!(after_ai["script"]["n"], 3);
    assert_eq!(write(&app, id, "script", "Six.")["text"]["n"], 4, "what the person types does not change the version of the AI");
    assert_eq!(versions(&app, id, "script").iter().map(|v| v.1.as_str()).collect::<Vec<_>>(), ["typed", "made", "typed", "typed"]);
}

#[test]
fn keeps_the_last_fifty_versions() {
    let app = open("en");
    let id = script(&app, "Pans");
    write(&app, id, "script", "First.");
    for _ in 0..MOST + 4 {
        call(&app, "version.restore", json!({ "script": id, "side": "script", "n": text(&app, id)["n"] }));
    }
    let left = versions(&app, id, "script");
    assert_eq!((left.len() as i64, left[0].0, left.last().unwrap().0), (MOST, MOST + 5, 6));
    assert_eq!(fails(&app, "version.get", json!({ "script": id, "side": "script", "n": 5 })), "error.gone");
}

#[test]
fn a_late_save_changes_nothing_and_both_texts_can_stay() {
    let app = open("en");
    let id = script(&app, "Pans");
    let read = write(&app, id, "script", "Old.")["text"].clone();
    write(&app, id, "script", "Theirs.");
    let late = json!({ "script": id, "side": "script", "n": read["n"], "rev": read["rev"], "text": "Mine." });
    assert_eq!(call(&app, "text.save", late)["clash"]["text"], "Theirs.");
    assert_eq!(text(&app, id)["text"], "Theirs.");
    call(&app, "text.keep", json!({ "script": id, "side": "script", "text": "Mine.", "over": false }));
    assert_eq!(text(&app, id)["text"], "Theirs.");
    let n = text(&app, id)["n"].as_i64().unwrap() - 1;
    assert_eq!(call(&app, "version.get", json!({ "script": id, "side": "script", "n": n }))["text"], "Mine.");
    let over = call(&app, "text.keep", json!({ "script": id, "side": "script", "text": "Mine.", "over": true }));
    assert_eq!(over["text"]["text"], "Mine.");
}

#[test]
fn swaps_only_what_is_there_exactly_once() {
    let app = open("en");
    let id = script(&app, "Pans");
    write(&app, id, "script", "Hot pan. Cold pan. Hot oil.");
    let swap = |old: &str| json!({ "script": id, "side": "script", "old": old, "new": "Warm oil." });
    assert_eq!(fails(&app, "text.swap", swap("Hot")), "error.moved");
    assert_eq!(fails(&app, "text.swap", swap("Cool")), "error.moved");
    let done = call(&app, "text.swap", swap("Hot oil."));
    assert_eq!((&done["text"]["text"], &done["text"]["why"]), (&json!("Hot pan. Cold pan. Warm oil."), &json!("mended")));
}

#[test]
fn a_proposal_of_the_talk_is_taken_once() {
    let app = open("en");
    let id = script(&app, "Pans");
    write(&app, id, "script", "Hot oil.");
    let c = app.db().unwrap();
    c.execute("INSERT INTO messages (script, who, text, old, new, swap, at) VALUES (?1, 'ai', 'x', 'Hot', 'Warm', 'waiting', 1)", [id]).unwrap();
    let args = json!({ "script": id, "side": "script", "old": "Hot", "new": "Warm", "message": c.last_insert_rowid() });
    call(&app, "text.swap", args.clone());
    assert_eq!(call(&app, "script.get", json!({ "id": id }))["messages"][0]["swap"], "swapped");
    assert_eq!(fails(&app, "text.swap", args), "error.moved");
}

#[test]
fn starts_over_and_comes_back() {
    let app = open("en");
    let id = script(&app, "Pans");
    write(&app, id, "script", "All of it.");
    call(&app, "script.save", json!({ "id": id, "rev": 0, "was": { "answers": "" }, "set": { "answers": "Mine" } }));
    let was = call(&app, "script.start_over", json!({ "id": id }));
    assert_eq!(was, json!({ "outline": 1, "script": 1 }));
    assert_eq!(text(&app, id)["text"], "");
    assert_eq!(call(&app, "scripts.list", json!({ "channel": null }))["rows"][0]["stage"], "plan");
    for side in ["outline", "script"] {
        call(&app, "version.restore", json!({ "script": id, "side": side, "n": was[side] }));
    }
    let now = call(&app, "script.get", json!({ "id": id }));
    assert_eq!((&now["text"]["text"], &now["stage"], &now["answers"]), (&json!("All of it."), &json!("script"), &json!("Mine")));
    assert!(now["outline"]["text"].as_str().unwrap().starts_with("## Hook"));
}

#[test]
fn a_beginning_takes_the_place_of_the_first_section() {
    assert_eq!(crate::texts::begin_with("## A\nold\n\n## B\nstays", "new"), "## A\nnew\n\n## B\nstays");
    assert_eq!(crate::texts::begin_with("old\n\nstays", "new"), "new\n\nstays");
    let app = open("en");
    let id = script(&app, "Pans");
    Model::of(&app);
    let hooks = call(&app, "hooks.make", json!({ "script": id }))["hooks"].clone();
    assert_eq!(hooks.as_array().unwrap().len(), 3);
    let used = call(&app, "hook.use", json!({ "id": hooks[1]["id"] }));
    assert_eq!(used["text"]["text"], "## Hook\nIt burned again.");
    assert_eq!(call(&app, "script.get", json!({ "id": id }))["hooks"][1]["used"], true);
}

#[test]
fn measures_a_script_the_way_the_plan_says() {
    let app = open("ko");
    let id = call(&app, "script.add", json!({ "channel": null, "title": "화분" }))["id"].clone();
    let saved = call(&app, "text.save", json!({ "script": id, "side": "script", "n": 0, "rev": 0, "text": "## 여는 말\n몬스테라가 시드는 건 물이 모자라서가 아니에요.\n[화면: 젖은 흙]\n**지금** 화분을 들어 보세요." }));
    assert_eq!(saved["text"]["measure"], json!({ "count": 30, "unit": "chars", "seconds": 5, "time": "5초", "about": "약 5초" }));
    let row = call(&app, "script.get", json!({ "id": id }));
    assert_eq!((&row["target"]["count"], &row["target"]["time"]), (&json!(2800), &json!("8분")));
    let outline = call(&app, "text.save", json!({ "script": id, "side": "outline", "n": 0, "rev": 0, "text": "## 가\n- 1\n## 나\n- 2\n## 다\n- 3\n## 라\n- 4\n## 마\n- 5\n## 바\n- 6" }));
    app.db().unwrap().execute("UPDATE versions SET shares = '[8,24,24,24,12,8]' WHERE side = 'outline'", []).unwrap();
    let sections = call(&app, "script.get", json!({ "id": id }))["outline"]["sections"].clone();
    let counts: Vec<i64> = sections.as_array().unwrap().iter().map(|s| s["measure"]["count"].as_i64().unwrap()).collect();
    assert_eq!((outline["text"]["sections"].as_array().unwrap().len(), counts), (6, vec![224, 672, 672, 672, 336, 224]));
    assert_eq!((&sections[0]["at"], &sections[1]["at"]), (&json!("0:00"), &json!("0:38")));
}

#[test]
fn numbers_nobody_gave_are_shown_until_checked() {
    let app = open("ko");
    let id = call(&app, "script.add", json!({ "channel": null, "title": "숫자" }))["id"].clone();
    call(&app, "source.add", json!({ "script": id, "kind": "text", "title": "표", "text": "모두 1,200명이 답했다." }));
    let saved = call(&app, "text.save", json!({ "script": id, "side": "script", "n": 0, "rev": 0, "text": "1200명 가운데 37%가 웃었어요." }));
    let found = saved["numbers"].as_array().unwrap().clone();
    assert_eq!((found.len(), &found[0]["number"]), (1, &json!("37%")));
    let left = call(&app, "number.ok", json!({ "script": id, "number": "37%", "sentence": found[0]["sentence"] }));
    assert_eq!(left["numbers"], json!([]));
    let again = call(&app, "text.save", json!({ "script": id, "side": "script", "n": 1, "rev": 1, "text": "1200명 가운데 37%가 크게 웃었어요." }));
    assert_eq!(again["numbers"].as_array().unwrap().len(), 1, "another sentence is checked again");
}

#[test]
fn puts_the_outline_into_the_script_without_a_model() {
    let app = open("en");
    let id = script(&app, "Pans");
    call(&app, "outline.to_script", json!({ "script": id }));
    let now = text(&app, id)["text"].as_str().unwrap().to_string();
    assert!(now.starts_with("## Hook\n[") && now.contains("why") && !now.contains("- "), "{now}");
    assert_eq!(text(&app, id)["measure"]["count"], 0, "points are not read aloud");
}

#[test]
fn fills_the_outline_from_the_template_when_the_model_is_silent() {
    let app = open("ko");
    let id = call(&app, "script.add", json!({ "channel": null, "title": "실험", "template": "experiment" }))["id"].clone();
    let model = Model::of(&app);
    model.fail("outline", true);
    model.fail("questions", true);
    assert_eq!(call(&app, "outline.make", json!({ "script": id }))["by"], "template");
    let s = call(&app, "script.get", json!({ "id": id }));
    assert!(s["outline"]["text"].as_str().unwrap().starts_with("## 물음\n- 답이"), "{}", s["outline"]["text"]);
    assert_eq!(call(&app, "questions.make", json!({ "script": id }))["by"], "fixed");
    assert_eq!(call(&app, "script.get", json!({ "id": id }))["questions"].as_array().unwrap().len(), 4);
    assert_eq!(s["not_in_outline"], false);
    call(&app, "script.save", json!({ "id": id, "rev": 0, "was": { "length": 480 }, "set": { "length": 600 } }));
    assert_eq!(call(&app, "script.get", json!({ "id": id }))["not_in_outline"], true);
}
