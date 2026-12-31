use super::*;
use plugin_kit::LANGS;
use plugin_kit::mcp::Server;

fn tool(app: &App, name: &str, args: Value) -> Value {
    app.tool(&format!("presentations_{name}"), &args, None, false).unwrap_or_else(|e| panic!("{name} {args}: {}", e.1))["result"].clone()
}

fn refused(app: &App, name: &str, args: Value) -> String {
    match app.tool(&format!("presentations_{name}"), &args, None, false) {
        Err(e) => {
            assert!(!e.1.starts_with("error."), "{name}: {}", e.1);
            e.1
        }
        Ok(v) => panic!("{name} should have refused: {v}"),
    }
}

/// A deck of three slides, made with tools alone.
fn made(app: &App) -> Value {
    let d = tool(app, "edit_draft", json!({ "action": "add", "settings": { "input": "카페", "lang": "ko", "pictures": "none" } }));
    tool(app, "edit_draft", json!({ "action": "set_outline", "draft": d["draft"], "outline": ["하나\n- 가\n- 나", "둘\n- 매출: 40\n- 비용: 25", "셋\n- 다"] }));
    tool(app, "make", json!({ "what": "slides", "draft": d["draft"], "ai": false }))["deck"].clone()
}

#[test]
fn every_part_of_the_screen_is_declared() {
    let app = open("en");
    assert_eq!(app.problems(), Vec::<String>::new());
    assert_eq!(app.contract()["asks"], json!(["deck.purge", "make", "page.read", "picture.from_url", "picture.search"]));
    assert_eq!(app.contract()["tools"].as_array().unwrap().len(), 18);
}

#[test]
fn an_assistant_goes_the_whole_way() {
    let app = open("ko");
    let deck = made(&app);
    let all = tool(&app, "slides", json!({ "deck": deck }));
    assert_eq!((all["count"].as_i64(), all["slides"][1]["layout"].as_str(), all["slides"][1]["rows"][1][1].as_str()), (Some(3), Some("chart"), Some("40")));
    let ids: Vec<i64> = all["slides"].as_array().unwrap().iter().map(|s| s["id"].as_i64().unwrap()).collect();
    let edit = |v: Value| { let mut v = v; v["deck"] = deck.clone(); tool(&app, "edit_slide", v) };
    edit(json!({ "action": "change", "slide": ids[0], "content": { "title": "새 표지", "notes": "인사해요" } }));
    edit(json!({ "action": "change", "slide": ids[2], "content": { "points": ["라", "  마"] } }));
    let new = edit(json!({ "action": "add", "after": ids[0], "content": { "layout": "timeline", "title": "일정", "items": [{ "title": "1주", "text": "준비" }, { "title": "2주", "text": "열기" }] } }))["slide"].clone();
    edit(json!({ "action": "set_layout", "slide": new, "layout": "steps" }));
    edit(json!({ "action": "set_background", "slides": [new], "background": { "color": "3", "words_at": "middle" } }));
    edit(json!({ "action": "move", "slides": [new], "after": 0 }));
    edit(json!({ "action": "hide", "slides": [ids[1]], "hidden": true }));
    let s = tool(&app, "slides", json!({ "deck": deck, "detail": true }))["slides"].clone();
    assert_eq!((s[0]["layout"].as_str(), s[0]["ground"]["color"].as_str(), &s[1]["title"], &s[1]["notes"], &s[2]["hidden"]), (Some("steps"), Some("3"), &json!("새 표지"), &json!("인사해요"), &json!(true)));
    assert_eq!(s[3]["points"], json!(["라", "  마"]));
    let b = s[3]["blocks"][0]["id"].clone();
    edit(json!({ "action": "change", "slide": ids[2], "blocks": [{ "id": b, "t": "list", "style": "todo", "items": [{ "runs": [{ "t": "굵게", "b": true }], "lv": 0, "done": true }] }, { "id": 0, "t": "text", "kind": "small", "runs": [{ "t": "끝" }] }] }));
    assert_eq!(tool(&app, "slides", json!({ "deck": deck, "from": 3 }))["slides"][0]["points"], json!(["[x] 굵게"]));
    tool(&app, "undo", json!({ "deck": deck }));
    assert_eq!(tool(&app, "slides", json!({ "deck": deck, "from": 3 }))["slides"][0]["points"], json!(["라", "  마"]));
    tool(&app, "edit", json!({ "action": "set_look", "deck": deck, "theme": "sand" }));
    tool(&app, "edit", json!({ "action": "set_header", "deck": deck, "header": { "br": { "kind": "number" } } }));
    let one = tool(&app, "find", json!({ "deck": deck }));
    assert_eq!((one["theme"].as_str(), one["header"]["br"]["kind"].as_str(), one["too_full"].as_array().map(Vec::len)), (Some("sand"), Some("number"), Some(0)));
    let v = tool(&app, "versions", json!({ "deck": deck }))["versions"][0]["id"].clone();
    assert_eq!(tool(&app, "versions", json!({ "version": v }))["slides"].as_array().unwrap().len(), 4);
    tool(&app, "edit_version", json!({ "action": "restore", "version": v }));
    let other = tool(&app, "edit", json!({ "action": "add_blank", "language": "ko" }))["deck"].clone();
    edit(json!({ "action": "copy_to", "slides": [ids[0]], "to": other, "after": 0 }));
    assert_eq!(tool(&app, "find", json!({}))["count"], 2);
    let out = app.tool("presentations_export", &json!({ "deck": deck, "format": "pdf", "slides": "1-2" }), None, false).unwrap();
    assert!(out["files"][0].as_str().unwrap().starts_with("exports/") && app.env().data.join(out["files"][0].as_str().unwrap()).exists());
}

#[test]
fn says_what_to_send_instead() {
    let app = open("en");
    let deck = made(&app);
    let id = tool(&app, "slides", json!({ "deck": deck }))["slides"][0]["id"].clone();
    assert!(refused(&app, "slides", json!({ "deck": 99 })).contains("presentations_find"));
    assert!(refused(&app, "slides", json!({})).contains("`deck`"));
    let e = refused(&app, "edit_slide", json!({ "action": "delete", "deck": deck, "slides": [9999] }));
    assert!(e.contains("9999") && e.contains(&format!("{id} (1. 하나)")), "{e}");
    let e = refused(&app, "edit_slide", json!({ "action": "set_layout", "deck": deck, "slide": id, "layout": "bars" }));
    assert!(e.contains("can be:") && e.contains("cols2") && !e.contains("rings"), "{e}");
    assert!(refused(&app, "edit_slide", json!({ "action": "change", "deck": deck, "slide": id })).contains("`content`"));
    assert!(refused(&app, "edit_slide", json!({ "action": "change", "deck": deck, "slide": id, "blocks": [{ "id": 77 }] })).contains("no block 77"));
    assert!(refused(&app, "edit", json!({ "action": "set_look", "deck": deck, "theme": "blue" })).contains("schema"));
    assert!(refused(&app, "edit_draft", json!({ "action": "add", "settings": { "input": " " } })).contains("settings.input"));
    assert!(refused(&app, "undo", json!({})).contains("`draft`"));
    assert!(refused(&app, "export", json!({ "deck": deck, "format": "pdf", "slides": "9" })).contains("1-3, 5"));
    assert!(refused(&app, "stop", json!({ "key": "make:0" })).contains("presentations_progress"));
}

#[test]
fn removes_for_good_only_what_the_card_showed() {
    let app = open("ko");
    let deck = made(&app);
    let args = json!({ "action": "purge", "decks": [deck] });
    let run = |stamp: Option<&Value>| app.tool("presentations_edit", &args, stamp, false);
    assert!(run(None).unwrap_err().1.contains("approval"));
    let card = app.card("presentations_edit", &args, "ko").unwrap();
    assert!(card["rows"][0]["value"].as_str().unwrap().contains("하나 (3장)"), "{card}");
    tool(&app, "edit", json!({ "action": "rename", "deck": deck, "title": "바뀜" }));
    assert!(run(Some(&card["stamp"])).unwrap_err().1.contains("no longer"));
    let card = app.card("presentations_edit", &args, "ko").unwrap();
    run(Some(&card["stamp"])).unwrap();
    assert_eq!(tool(&app, "find", json!({ "show": "trash" }))["count"], 0);
    assert_eq!(tool(&app, "find", json!({}))["count"], 0);
}

#[test]
fn photos_are_looked_for_only_with_a_card() {
    let app = open("ko");
    let d = tool(&app, "edit_draft", json!({ "action": "add", "settings": { "input": "카페", "pictures": "photo" } }))["draft"].clone();
    let args = json!({ "action": "slides", "draft": d });
    assert!(app.card("presentations_make_with_photos", &args, "ko").unwrap_err().1.contains("set_outline"));
    tool(&app, "edit_draft", json!({ "action": "set_outline", "draft": d, "outline": ["하나", "둘"] }));
    assert!(refused(&app, "make", json!({ "what": "slides", "draft": d })).contains("presentations_make_with_photos"));
    let card = app.card("presentations_make_with_photos", &args, "ko").unwrap();
    assert!(card["rows"][1]["value"] == "2장" && card["rows"][2]["value"].as_str().unwrap().contains("Wikimedia Commons"));
    // The model does not answer, so there are no words to search with and nothing leaves.
    app.host.stand_in(|_, _| Err("no model".into()));
    let made = app.tool("presentations_make_with_photos", &args, Some(&card["stamp"]), false).unwrap()["result"].clone();
    let job = wait(&app, &json!({ "key": made["key"] }));
    assert_eq!(job["state"], "done", "{job}");
    assert_eq!(tool(&app, "progress", json!({ "key": made["key"] }))["jobs"][0]["state"], "done");
    let id = tool(&app, "slides", json!({ "deck": made["deck"] }))["slides"][0]["id"].clone();
    let find = |more: Value| { let mut v = json!({ "action": "find_picture", "deck": made["deck"], "slide": id }); v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone()); app.card("presentations_edit_slide", &v, "ko") };
    assert_eq!(find(json!({ "words": "coffee cup" })).unwrap()["rows"][1]["value"], "Wikimedia Commons");
    assert_eq!(find(json!({ "url": "https://example.com/a.png" })).unwrap()["rows"][1]["value"], "example.com");
    assert!(find(json!({ "url": "file:///etc/hosts" })).is_err() && find(json!({})).is_err());
    let page = app.card("presentations_read_page", &json!({ "action": "read", "url": "example.com/a" }), "ko").unwrap();
    assert_eq!(page["rows"][0]["value"], "https://example.com/a");
}

#[test]
fn suggests_and_accepts() {
    let app = open("ko");
    let deck = made(&app);
    app.host.stand_in(|_, p| {
        let i: Value = plugin_kit::serde_json::from_str(p["input"].as_str().unwrap()).unwrap();
        let all: Vec<Value> = i["slides"].as_array().unwrap().iter().map(|s| { let mut v = s.clone(); v["of"] = s["n"].clone(); v["title"] = json!("고침"); v }).collect();
        Ok(json!({ "value": { "slides": all, "remove": [] } }))
    });
    let key = tool(&app, "edit_suggestion", json!({ "action": "ask", "deck": deck, "quick": "shorter" }))["key"].clone();
    wait(&app, &json!({ "key": key }));
    let s = tool(&app, "suggestions", json!({ "deck": deck }));
    assert_eq!((s["slides"][0]["before"]["title"].as_str(), s["slides"][0]["after"]["title"].as_str()), (Some("하나"), Some("고침")));
    tool(&app, "edit_suggestion", json!({ "action": "accept", "deck": deck }));
    assert_eq!(titles(&app, &deck), ["고침"; 3]);
    assert!(refused(&app, "edit_suggestion", json!({ "action": "accept", "deck": deck })).contains("no suggestion"));
}

#[test]
fn works_for_an_assistant_outside_the_app() {
    // Not started by the app: nothing can run after an answer.
    let app = App::test(This::default(), env!("CARGO_MANIFEST_DIR"), "ko");
    let deck = made(&app);
    let server = Server(app.clone());
    let out = server.call("presentations_export", &json!({ "deck": deck, "format": "pdf" }));
    assert!(out["content"][0]["text"].as_str().unwrap().starts_with("Saved as"), "{out}");
    assert_eq!(server.call("presentations_edit", &json!({ "action": "purge", "decks": [deck] }))["isError"], true);
    let d = tool(&app, "edit_draft", json!({ "action": "add", "settings": { "input": "카페", "pictures": "none" } }))["draft"].clone();
    assert_eq!(server.call("presentations_make", &json!({ "what": "outline", "draft": d }))["isError"], Value::Null);
    let made = server.call("presentations_make", &json!({ "what": "slides", "draft": d }));
    assert!(made["content"][0]["text"].as_str().unwrap().contains("ready"), "{made}");
    assert!(server.call("presentations_edit_suggestion", &json!({ "action": "ask", "deck": deck, "quick": "fit" }))["content"][0]["text"].as_str().unwrap().contains("inside the app"));
}

/// Every text the server names is there in every language.
#[test]
fn every_text_is_there() {
    let texts = open("en").env().texts;
    let source = [include_str!("../app.rs"), include_str!("../ask.rs"), include_str!("../check.rs"), include_str!("../cx.rs"), include_str!("../drafts.rs"), include_str!("../edits.rs"), include_str!("../export.rs"), include_str!("../files.rs"), include_str!("../forms.rs"),
        include_str!("../import.rs"), include_str!("../jobs.rs"), include_str!("../make.rs"), include_str!("../photos.rs"), include_str!("../pictures.rs"), include_str!("../rules.rs"), include_str!("../sample.rs"), include_str!("../slides.rs"), include_str!("../store.rs"),
        include_str!("../tools/act.rs"), include_str!("../view.rs"), include_str!("../web.rs")];
    let named = crate::rules::regex(r#""((?:error|what|card|notice)\.[a-z_]*[a-z])""#);
    let mut seen = 0;
    for key in source.iter().flat_map(|s| named.captures_iter(s)).map(|m| m[1].to_string()) {
        seen += 1;
        for lang in LANGS {
            assert_ne!(texts.t(lang, &key, &[]), key, "{lang}");
        }
    }
    assert!(seen > 100, "{seen}");
    for lang in LANGS {
        let has = |key: &str, vars: &[&str]| vars.iter().all(|v| texts.t(lang, key, &[]).contains(&format!("{{{v}}}")));
        assert!(has("notice.made", &["title", "count"]) && has("notice.asked", &["title"]) && has("notice.exported", &["name"]) && has("frame.more", &["n"]) && has("what.copy_of", &["title"]), "{lang}");
    }
}
