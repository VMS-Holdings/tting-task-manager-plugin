use super::*;

/// Writes the sample as a page to look at: `SHOTS=<folder> cargo test -- --ignored shots`.
#[test]
#[ignore = "for looking at, not for checking"]
fn shots() {
    let dir = std::path::PathBuf::from(std::env::var("SHOTS").expect("a folder"));
    let app = open("ko");
    call(&app, "sample.load", json!({}));
    let mut page = String::from("<body style='margin:0;display:grid;grid-template-columns:repeat(3,640px);gap:8px;background:#888'>");
    for row in call(&app, "decks", json!({}))["rows"].as_array().unwrap() {
        let ids = order(&app, &row["id"]);
        for v in call(&app, "slides.view", json!({ "deck": row["id"], "ids": ids, "mode": "show" }))["slides"].as_array().unwrap() {
            page += &format!("<div>{}</div>", v["scene"]["svg"].as_str().unwrap());
        }
    }
    std::fs::write(dir.join("sample.html"), page).unwrap();
}

const TWO: &str = "하나\n---\n둘\n---\n셋";

/// A deck of three slides made without a model.
fn three(app: &App) -> Value {
    let d = call(app, "draft.save", json!({ "id": 0, "set": { "way": "text", "input": TWO, "split": "mine", "pictures": "none" } }));
    let o = call(app, "draft.outline", json!({ "id": d["id"], "ai": false }));
    assert_eq!(o["draft"]["count"], 3);
    call(app, "make", json!({ "draft": d["id"], "ai": false }))["deck"].clone()
}

fn owner(deck: &Value) -> Value {
    json!({ "owner": format!("deck:{deck}") })
}

fn title_to(app: &App, deck: &Value, slide: i64, text: &str) -> Value {
    call(app, "slide.part", json!({ "deck": deck, "slide": slide, "part": "title", "value": [{ "t": text }] }))
}

/// Moves the last change into the past, so that the next one does not join it.
fn later(app: &App) {
    app.db().unwrap().execute("UPDATE changes SET at = at - 3000", []).unwrap();
}

#[test]
fn opens_a_blank_deck_and_lists_it() {
    let app = open("ko");
    assert_eq!(call(&app, "start", json!({}))["any"], false);
    let deck = call(&app, "deck.blank", json!({ "lang": "ko" }))["deck"].clone();
    let d = call(&app, "deck.get", json!({ "id": deck }));
    assert_eq!((d["name"].as_str(), d["slides"].as_array().unwrap().len(), &d["undo"]), (Some("제목 없음"), 1, &json!(false)));
    assert!(d["slides"][0]["scene"]["svg"].as_str().unwrap().starts_with("<svg"));
    title_to(&app, &deck, order(&app, &deck)[0], "겨울 난방비");
    let find = |words: &str| call(&app, "decks", json!({ "find": words }))["rows"].as_array().unwrap().len();
    assert_eq!((find("난방"), find("여름"), find("%")), (1, 0, 0));
    assert!(call(&app, "covers", json!({ "ids": [deck] }))["covers"][deck.to_string()]["svg"].as_str().unwrap().contains("난방비"));
    assert_eq!(call(&app, "start", json!({}))["ideas"].as_array().unwrap().len(), 24);
}

#[test]
fn undoes_and_redoes_every_kind_of_change() {
    let app = open("ko");
    let deck = three(&app);
    let state = || {
        let d = call(&app, "deck.get", json!({ "id": deck }));
        let slides: Vec<Value> = d["slides"].as_array().unwrap().iter().map(|v| { let mut s = v["slide"].clone(); s["rev"] = json!(0); s["title_rev"] = json!(0); s["last_block"] = json!(0); s["blocks"].as_array_mut().unwrap().iter_mut().for_each(|b| b["rev"] = json!(0)); s }).collect();
        json!({ "slides": slides, "theme": d["theme"], "title": d["title"], "header": d["header"] })
    };
    let ids = order(&app, &deck);
    let changes = [
        ("slide.part", json!({ "slide": ids[0], "part": "title", "value": [{ "t": "새 제목", "b": true }] })),
        ("slide.block", json!({ "slide": ids[1], "op": "add", "after": 0, "block": { "t": "text", "kind": "body", "runs": [{ "t": "글" }] } })),
        ("slide.layout", json!({ "slide": ids[1], "layout": "cols3" })),
        ("slide.move", json!({ "ids": [ids[2]], "after": 0 })),
        ("slide.delete", json!({ "ids": [ids[0], ids[1]] })),
        ("slide.add", json!({ "after": ids[2] })),
        ("slide.duplicate", json!({ "ids": [ids[2]] })),
        ("slide.merge", json!({ "slide": 0 })),
        ("slide.set", json!({ "slides": [ids[2]], "set": { "hidden": true, "notes": "노트", "ground": { "color": "3" } } })),
        ("deck.set", json!({ "id": deck, "theme": "ember" })),
        ("deck.set", json!({ "id": deck, "header": { "br": { "kind": "number" } } })),
    ];
    let mut seen = vec![state()];
    for (method, args) in &changes {
        let mut args = args.clone();
        args["deck"] = deck.clone();
        if *method == "slide.merge" {
            args["slide"] = json!(order(&app, &deck)[1]);
        }
        call(&app, method, args);
        seen.push(state());
        assert_ne!(seen[seen.len() - 1], seen[seen.len() - 2], "{method}");
    }
    for n in (0..changes.len()).rev() {
        call(&app, "undo", owner(&deck));
        assert_eq!(state(), seen[n], "undo of {}", changes[n].0);
    }
    assert_eq!(order(&app, &deck), ids);
    assert_eq!(fault(&app, "undo", owner(&deck)), "error.no_undo");
    for n in 1..seen.len() {
        call(&app, "redo", owner(&deck));
        assert_eq!(state(), seen[n], "redo of {}", changes[n - 1].0);
    }
    call(&app, "undo", owner(&deck));
    title_to(&app, &deck, ids[2], "다르게");
    assert_eq!(fault(&app, "redo", owner(&deck)), "error.no_redo");
}

#[test]
fn writing_on_in_one_place_is_one_change() {
    let app = open("ko");
    let deck = three(&app);
    let id = order(&app, &deck)[0];
    for text in ["가", "가나", "가나다"] {
        title_to(&app, &deck, id, text);
    }
    later(&app);
    title_to(&app, &deck, id, "가나다라");
    call(&app, "undo", owner(&deck));
    assert_eq!(titles(&app, &deck)[0], "가나다");
    let d = call(&app, "undo", owner(&deck));
    assert_eq!((titles(&app, &deck)[0].as_str(), &d["deck"]["undo"]), ("하나", &json!(false)));
    title_to(&app, &deck, id, "나");
    title_to(&app, &deck, id, "하나");
    assert_eq!(call(&app, "deck.get", json!({ "id": deck }))["undo"], false);
}

#[test]
fn keeps_both_when_two_places_change_and_stops_at_the_same_one() {
    let app = open("ko");
    let deck = three(&app);
    let id = order(&app, &deck)[0];
    let block = |text: &str| json!({ "deck": deck, "slide": id, "op": "add", "after": 0, "block": { "t": "text", "kind": "body", "runs": [{ "t": text }] } });
    let (a, b) = (call(&app, "slide.block", block("가"))["block"].clone(), call(&app, "slide.block", block("나"))["block"].clone());
    let seen = call(&app, "slides.view", json!({ "deck": deck, "ids": [id] }))["slides"][0]["slide"]["rev"].clone();
    let write = |b: &Value, text: &str, force: bool| app.call("slide.part", &json!({ "deck": deck, "slide": id, "part": format!("b{b}"), "value": [{ "t": text }], "seen": seen, "force": force }));
    write(&a, "가가", false).unwrap();
    write(&b, "나나", false).unwrap();
    assert_eq!(write(&a, "내 글", false).unwrap_err().1, "error.changed_elsewhere");
    write(&a, "내 글", true).unwrap();
    call(&app, "slide.delete", json!({ "deck": deck, "ids": [id] }));
    assert_eq!(write(&a, "늦은 글", true).unwrap_err().1, "error.slide_gone");
    call(&app, "deck.trash", json!({ "ids": [deck] }));
    assert_eq!(write(&a, "늦은 글", true).unwrap_err().1, "error.deck_trashed");
    call(&app, "deck.purge", json!({ "ids": [deck] }));
    assert_eq!(write(&a, "늦은 글", true).unwrap_err().1, "error.deck_gone");
}

#[test]
fn moves_after_a_slide_that_is_gone_go_to_the_end() {
    let app = open("ko");
    let deck = three(&app);
    let ids = order(&app, &deck);
    assert_eq!(call(&app, "slide.move", json!({ "deck": deck, "ids": [ids[0]], "after": 9999 }))["lost"], true);
    assert_eq!(order(&app, &deck), [ids[1], ids[2], ids[0]]);
    assert_eq!(call(&app, "slide.move", json!({ "deck": deck, "ids": [ids[1], ids[0]], "after": ids[0] }))["lost"], false);
    assert_eq!(order(&app, &deck), [ids[2], ids[1], ids[0]]);
}

#[test]
fn replaces_a_block_with_several() {
    let app = open("ko");
    let deck = three(&app);
    let id = order(&app, &deck)[0];
    let text = |id: u32, t: &str| json!({ "id": id, "t": "text", "kind": "body", "runs": [{ "t": t }] });
    let first = call(&app, "slide.block", json!({ "deck": deck, "slide": id, "op": "add", "after": 0, "block": text(0, "가나") }))["block"].as_u64().unwrap() as u32;
    let blocks = || call(&app, "slides.view", json!({ "deck": deck, "ids": [id] }))["slides"][0]["slide"]["blocks"].as_array().unwrap().iter().map(|b| (b["id"].as_u64().unwrap() as u32, b["runs"][0]["t"].as_str().unwrap().to_string())).collect::<Vec<_>>();
    let new = call(&app, "slide.block", json!({ "deck": deck, "slide": id, "op": "replace", "block": first, "blocks": [text(first, "가"), text(0, "사이"), text(0, "나")] }))["blocks"].clone();
    assert_eq!(new[0], first);
    assert_eq!(blocks().iter().map(|b| b.1.as_str()).collect::<Vec<_>>(), ["가", "사이", "나"]);
    call(&app, "undo", owner(&deck));
    assert_eq!(blocks(), [(first, "가나".to_string())]);
    call(&app, "slide.block", json!({ "deck": deck, "slide": id, "op": "replace", "block": first, "blocks": [] }));
    assert!(blocks().is_empty());
}

#[test]
fn versions_come_by_themselves_and_go_back() {
    let app = open("ko");
    let deck = three(&app);
    let id = order(&app, &deck)[0];
    let whys = || call(&app, "versions", json!({ "deck": deck }))["rows"].as_array().unwrap().iter().map(|r| r["why"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(whys(), ["what.made"]);
    title_to(&app, &deck, id, "처음");
    assert_eq!(whys().len(), 1);
    app.db().unwrap().execute("UPDATE versions SET at = at - 600001", []).unwrap();
    title_to(&app, &deck, id, "나중");
    assert_eq!(whys(), ["what.auto", "what.made"]);
    call(&app, "deck.set", json!({ "id": deck, "theme": "sand" }));
    call(&app, "slide.delete", json!({ "deck": deck, "ids": [id] }));
    let version = call(&app, "versions", json!({ "deck": deck }))["rows"][0].clone();
    assert_eq!(version["why"], "what.before_theme");
    assert_eq!(call(&app, "version.view", json!({ "id": version["id"], "from": 0 }))["slides"][0]["slide"]["title"][0]["t"], "나중");
    let back = call(&app, "version.restore", json!({ "id": version["id"] }));
    assert_eq!((&back["all"], &back["deck"]["theme"], back["deck"]["order"][0].as_i64()), (&json!(true), &json!("paper"), Some(id)));
    call(&app, "undo", owner(&deck));
    assert_eq!(order(&app, &deck).len(), 2);
    let copy = call(&app, "version.copy", json!({ "id": version["id"] }))["deck"].clone();
    assert_eq!(titles(&app, &copy)[0], "나중");
    for n in 0..60 {
        call(&app, "deck.set", json!({ "id": deck, "theme": if n % 2 == 0 { "mono" } else { "peach" } }));
    }
    assert_eq!(whys().len(), 50);
    for n in 0..45 {
        call(&app, "deck.set", json!({ "id": deck, "starred": n % 2 == 0 }));
    }
    assert_eq!(app.db().unwrap().query_row("SELECT count(*) FROM changes WHERE owner = ?1", [format!("deck:{deck}")], |r| r.get::<_, i64>(0)).unwrap(), 100);
}

#[test]
fn refuses_what_is_not_allowed() {
    let app = open("ko");
    let deck = three(&app);
    let id = order(&app, &deck)[0];
    let title = |v: Value| fault(&app, "slide.part", json!({ "deck": deck, "slide": id, "part": "title", "value": v }));
    assert_eq!(title(json!([{ "t": "a".repeat(501) }])), "error.too_long");
    assert_eq!(title(json!([{ "t": "a", "a": "javascript:alert(1)" }])), "error.link_bad");
    assert_eq!(title(json!([{ "t": "a", "c": 6 }])), "error.bad_value");
    assert_eq!(title(json!("a")), "error.bad_value");
    title_to(&app, &deck, id, "ok");
    call(&app, "slide.part", json!({ "deck": deck, "slide": id, "part": "title", "value": [{ "t": "a", "a": "mailto:a@example.com" }] }));
    for set in [json!({ "valign": "side" }), json!({ "ground": { "color": "red" } }), json!({ "ground": { "dim": 101 } }), json!({ "id": 3 }), json!({ "accent": { "at": "under" } })] {
        assert_eq!(fault(&app, "slide.set", json!({ "deck": deck, "slides": [id], "set": set })), "error.bad_value");
    }
    assert_eq!(fault(&app, "deck.set", json!({ "id": deck, "theme": "none" })), "error.bad_value");
    assert_eq!(fault(&app, "deck.set", json!({ "id": deck, "header": { "from": 10000 } })), "error.bad_value");
    assert_eq!(fault(&app, "upload", json!({ "id": "../x", "part": 0, "data": "" })), "error.bad_value");
    assert_eq!(fault(&app, "file.read", json!({ "path": "/etc/hosts", "name": "hosts.txt" })), "error.file_outside");
}

#[test]
fn a_changed_sample_stays_and_loses_its_mark() {
    let app = open("ko");
    assert_eq!(call(&app, "sample.load", json!({}))["added"], true);
    assert_eq!(call(&app, "sample.load", json!({}))["added"], false);
    let list = call(&app, "decks", json!({}));
    assert_eq!((&list["sample"], list["drafts"].as_array().unwrap().len(), &list["rows"][0]["starred"]), (&json!(2), 1, &json!(true)));
    let (cafe, week) = (list["rows"][0]["id"].clone(), list["rows"][1]["id"].clone());
    assert_eq!((order(&app, &cafe).len(), order(&app, &week).len()), (8, 6));
    for deck in [&cafe, &week] {
        let marks = call(&app, "deck.get", json!({ "id": deck }))["marks"].clone();
        assert!(marks.as_object().unwrap().values().all(|m| m["over"] == false), "{marks}");
    }
    call(&app, "deck.set", json!({ "id": week, "starred": true }));
    title_to(&app, &cafe, order(&app, &cafe)[0], "우리 카페");
    assert_eq!(call(&app, "sample.clear", json!({})), json!({ "removed": 1, "kept": 1 }));
    let list = call(&app, "decks", json!({}));
    assert_eq!((list["rows"].as_array().unwrap().len(), &list["rows"][0]["sample"], list["drafts"].as_array().unwrap().len()), (1, &json!(false), 0));
}

#[test]
fn the_same_slide_is_worked_out_once() {
    let app = open("ko");
    let deck = three(&app);
    let look = || call(&app, "deck.get", json!({ "id": deck }))["slides"].clone();
    let first = look();
    title_to(&app, &deck, order(&app, &deck)[1], "바뀐 글");
    let then = look();
    assert_eq!((&first[0], &first[2]), (&then[0], &then[2]));
    assert!(then[1]["scene"]["svg"].as_str().unwrap().contains("바뀐"));
    let id = order(&app, &deck)[1];
    call(&app, "undo", owner(&deck));
    let back = call(&app, "slides.view", json!({ "deck": deck, "ids": [id] }))["slides"][0].clone();
    assert_eq!(back["scene"]["svg"], first[1]["scene"]["svg"]);
}

#[test]
fn folds_open_only_for_the_view() {
    let app = open("ko");
    let deck = three(&app);
    let id = order(&app, &deck)[1];
    let b = call(&app, "slide.block", json!({ "deck": deck, "slide": id, "op": "add", "after": 0, "block": { "t": "fold", "title": [{ "t": "제목" }], "runs": [{ "t": "숨은글" }], "open": false } }))["block"].clone();
    let svg = |open: Value| call(&app, "slides.view", json!({ "deck": deck, "ids": [id], "mode": "show", "open": open }))["slides"][0]["scene"]["svg"].as_str().unwrap().to_string();
    assert!(!svg(Value::Null).contains("숨은글"));
    assert!(svg(json!({ id.to_string(): [b] })).contains("숨은글"));
    assert!(!svg(Value::Null).contains("숨은글"));
}

#[test]
fn ten_thousand_decks_open_quickly() {
    let app = open("ko");
    let deck = call(&app, "deck.blank", json!({}))["deck"].clone();
    app.write(|c| {
        c.execute("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 10000) INSERT INTO decks (title, data, slides, created, edited) SELECT 'Deck ' || i, (SELECT data FROM decks WHERE id = ?1), 0, i, i FROM n", [deck.as_i64()])?;
        Ok(Value::Null)
    })
    .unwrap();
    let began = std::time::Instant::now();
    let list = call(&app, "decks", json!({ "sort": "title", "before": 9000 }));
    assert_eq!((list["rows"].as_array().unwrap().len(), &list["more"], &list["count"]), (60, &json!(true), &json!(10001)));
    call(&app, "decks", json!({ "find": "deck 99" }));
    assert!(began.elapsed() < Duration::from_millis(500), "{:?}", began.elapsed());
}

#[test]
fn a_long_deck_opens_within_a_second() {
    let app = open("ko");
    let deck = call(&app, "deck.blank", json!({}))["deck"].clone();
    let slides: Vec<Value> = (0..499).map(|n| json!({ "layout": "body", "title": [{ "t": format!("장 {n}") }], "blocks": [{ "id": 1, "t": "text", "kind": "body", "runs": [{ "t": format!("{n} 여러 줄에 걸친 긴 글이에요. ").repeat(12) }] }], "last_block": 1 })).collect();
    call(&app, "slide.add", json!({ "deck": deck, "after": 0, "slides": slides }));
    let began = std::time::Instant::now();
    assert_eq!(call(&app, "deck.get", json!({ "id": deck }))["order"].as_array().unwrap().len(), 500);
    assert!(began.elapsed() < Duration::from_secs(1), "{:?}", began.elapsed());
    let one = json!({ "layout": "body" });
    assert_eq!(fault(&app, "slide.add", json!({ "deck": deck, "after": 0, "slides": [one] })), "error.slides_many");
}

#[test]
fn checks_and_saves_a_file() {
    let app = open("ko");
    let deck = three(&app);
    let ids = order(&app, &deck);
    call(&app, "slide.set", json!({ "deck": deck, "slides": [ids[1]], "set": { "hidden": true } }));
    let check = |slides: Value| call(&app, "export.check", json!({ "deck": deck, "slides": slides }));
    assert_eq!((&check(Value::Null)["count"], &check(Value::Null)["hidden"]), (&json!(2), &json!(1)));
    assert_eq!(check(json!("1-3"))["count"], 3);
    assert_eq!(check(json!("4"))["bad"], "error.range_gone");
    assert_eq!(check(json!([ids[1]]))["count"], 1);
    let done = wait(&app, &call(&app, "export", json!({ "deck": deck, "format": "pdf" }))["job"]);
    assert_eq!((done["state"].as_str(), done["result"]["name"].as_str()), (Some("done"), Some("하나.pdf")), "{done}");
    let file = done["result"]["file"].as_str().unwrap();
    assert!(file.starts_with("exports/") && app.env().data.join(file).exists());
}

#[test]
fn takes_a_file_in_parts() {
    use base64::Engine;
    let app = open("ko");
    let part = |id: &str, n: usize, text: &str, last: bool| app.call("upload", &json!({ "id": id, "part": n, "last": last, "data": base64::engine::general_purpose::STANDARD.encode(text) }));
    part("f1", 0, "첫 줄\n", false).unwrap();
    assert_eq!(part("f1", 2, "x", true).unwrap_err().1, "error.upload_broken");
    part("f1", 1, "둘째 줄", true).unwrap();
    let read = wait(&app, &call(&app, "file.read", json!({ "upload": "f1", "name": "글.txt" }))["job"]);
    assert_eq!(read["result"]["text"], "첫 줄\n둘째 줄", "{read}");
    assert_eq!(fault(&app, "file.read", json!({ "upload": "f1", "name": "글.txt" })), "error.file_gone");
}
