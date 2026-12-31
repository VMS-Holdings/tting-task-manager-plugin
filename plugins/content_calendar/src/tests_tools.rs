use crate::LANGS;
use crate::app::App;
use crate::mcp::Server;
use crate::tests::{call, card, channel, clock, draft, mwf, seoul};
use crate::tools::{self, ACTS, DELETE, IDEAS, IMPORT, POSTED, POSTS, SETUP};
use serde_json::{Value, json};

fn tool(app: &App, name: &str, args: Value) -> Value {
    tools::call(app, name, &args, None, false).unwrap_or_else(|e| panic!("{name} {args}: {}", e.1))["result"].clone()
}

fn refused(app: &App, name: &str, args: Value) -> String {
    tools::call(app, name, &args, None, false).map(|v| panic!("{name} {args} worked: {v}")).unwrap_err().1
}

/// Shows the card, approves it and runs the call.
fn approved(app: &App, name: &str, args: Value) -> (Value, Value) {
    let card = tools::card(app, name, &args, "ko").unwrap_or_else(|e| panic!("{name} {args}: {}", e.1));
    assert!(refused(app, name, args.clone()).contains("approval"));
    let done = tools::call(app, name, &args, Some(&card["stamp"]), false).unwrap_or_else(|e| panic!("{name} {args}: {}", e.1));
    (card, done["result"].clone())
}

fn rev(app: &App, id: i64) -> Value {
    card(app, id)["rev"].clone()
}

#[test]
fn describes_every_field_of_every_action() {
    for outside in [false, true] {
        for t in tools::list(outside) {
            let props = t["inputSchema"]["properties"].as_object().unwrap();
            assert!(t["description"].as_str().unwrap().is_ascii(), "{}", t["name"]);
            for a in ACTS.iter().filter(|a| t["name"] == a.tool && !(outside && a.asks)) {
                for f in a.needs.iter().chain(a.may) {
                    let f = if *f == "how_in" { "how" } else { f };
                    assert!(props.contains_key(f), "{} {}: {f}", a.tool, a.name);
                }
            }
        }
    }
    let ask = |name: &str| tools::list(false).into_iter().find(|t| t["name"] == name).unwrap()["ask"].clone();
    assert_eq!([ask(SETUP), ask(DELETE), ask(IMPORT), ask(POSTS)], [json!(["replace_schedule", "shuffle"]), json!(true), json!(true), Value::Null]);
    assert_eq!(tools::list(false).len(), 10);
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = seoul();
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    let names: Vec<Value> = tools::list(true).iter().map(|t| t["name"].clone()).collect();
    assert_eq!(names.len(), 8);
    assert!(!names.contains(&json!(DELETE)) && !names.contains(&json!(IMPORT)));
    assert!(!tools::list(true).iter().any(|t| t["ask"].is_array() || t["description"].as_str().unwrap().contains("`shuffle`")));
    let said = server.call("content_calendar_overview", &json!({}));
    assert!(said["content"][0]["text"].as_str().unwrap().contains("Asia/Seoul"));
    let ch = channel(&app, "x", "a", json!([]));
    assert_eq!(server.call(DELETE, &json!({ "action": "channel", "id": ch }))["isError"], true);
    assert_eq!(server.call(SETUP, &json!({ "action": "shuffle", "channel": ch }))["isError"], true);
    assert_eq!(server.call("content_calendar_nothing", &json!({}))["isError"], true);
}

#[test]
fn plans_a_week_with_the_tools() {
    let app = seoul();
    let made = tool(&app, SETUP, json!({ "action": "add_channel", "service": "bluesky", "name": "@bread", "schedule": { "mon": ["09:00"], "fri": ["18:30"] }, "goal": 2 }));
    let ch = made["id"].as_i64().unwrap();
    tool(&app, SETUP, json!({ "action": "save_tag", "name": "Tip", "color": "green" }));
    assert!(refused(&app, IDEAS, json!({ "action": "add", "ideas": [{ "title": "a", "tags": ["Tipp"] }] })).contains("Tipp"));
    let ideas = tool(&app, IDEAS, json!({ "action": "add", "ideas": [{ "title": "a", "body": "Cold butter", "tags": ["tip"] }, { "title": "b" }] }))["ids"].clone();
    let found = tool(&app, "content_calendar_find", json!({ "what": "ideas", "with_tags": ["Tip"] }));
    assert_eq!((&found["total"], &found["ideas"][0]["title"], &found["ideas"][0]["tags"]), (&json!(1), &json!("a"), &json!(["Tip"])));
    let stage = call(&app, "state", json!({}))["stages"][2]["id"].clone();
    let moved = tool(&app, IDEAS, json!({ "action": "move", "id": ideas[0], "rev": 1, "stage": stage }));
    assert!(refused(&app, IDEAS, json!({ "action": "update", "id": ideas[0], "rev": 1, "title": "c" })).len() > 5);
    tool(&app, IDEAS, json!({ "action": "update", "id": ideas[0], "rev": moved["rev"], "title": "c" }));
    let post = tool(&app, POSTS, json!({ "action": "from_idea", "idea": ideas[0], "channels": [ch] }))["posts"][0].clone();
    assert_eq!((&post["text"], &post["status"]), (&json!("Cold butter"), &json!("undated")));
    let id = post["id"].as_i64().unwrap();
    let done = tool(&app, POSTS, json!({ "action": "schedule", "id": id, "rev": post["rev"], "how": "next" }));
    assert_eq!((&done["posts"][0]["when"], &done["time_zone"]), (&json!("2027-01-01 18:30"), &json!("Asia/Seoul")));
    assert!(refused(&app, POSTS, json!({ "action": "set_day", "id": id, "rev": 1, "when": "2027-01-02" })).len() > 5, "an old rev");
    let done = tool(&app, POSTS, json!({ "action": "set_day", "id": id, "rev": rev(&app, id), "when": "2027-01-02 08:00" }));
    assert_eq!(done["posts"][0]["when"], "2027-01-02 08:00");
    assert!(refused(&app, POSTS, json!({ "action": "set_day", "id": id, "rev": rev(&app, id), "when": "tomorrow" })).contains("YYYY-MM-DD"));
    tool(&app, POSTS, json!({ "action": "repeat", "id": id, "rev": rev(&app, id), "every": 1, "unit": "week", "times": 3 }));
    tool(&app, POSTS, json!({ "action": "note", "id": id, "text": "check the light" }));
    let long = tool(&app, POSTS, json!({ "action": "add", "posts": [{ "variants": [{ "channel": ch, "parts": ["a".repeat(301)] }] }] }))["posts"][0]["id"].clone();
    let why = refused(&app, POSTS, json!({ "action": "schedule", "id": long, "rev": 1, "how": "next" }));
    assert!(why.contains("1 over the limit"), "{why}");
    clock("2027-01-02 09:00");
    assert_eq!(tool(&app, "content_calendar_overview", json!({}))["due"][0]["id"], id);
    let done = tool(&app, POSTED, json!({ "action": "mark", "id": id, "rev": rev(&app, id) }));
    assert_eq!((&done["posts"][0]["when"], &done["posts"][1]["when"]), (&json!("2027-01-02 08:00"), &json!("2027-01-09 08:00")));
    let whole = tool(&app, "content_calendar_find", json!({ "what": "posts", "ids": [id] }));
    assert_eq!((&whole["posts"][0]["notes"][0]["text"], &whole["posts"][0]["variants"][0]["parts"]), (&json!("check the light"), &json!(["Cold butter"])));
    let posted = tool(&app, "content_calendar_find", json!({ "what": "posts", "status": ["posted"], "from": "2027-01-02", "to": "2027-01-02", "in_channels": [ch], "words": "butter cold" }));
    assert_eq!(posted["total"], 1);
    assert!(tool(&app, "content_calendar_find", json!({ "what": "templates" }))["total"].as_u64().unwrap() >= 40);
    let open = tool(&app, "content_calendar_free_times", json!({ "from": "2027-01-04", "to": "2027-01-10" }));
    assert_eq!(open["times"].as_array().unwrap().iter().map(|t| t["when"].clone()).collect::<Vec<_>>(), ["2027-01-04 09:00", "2027-01-08 18:30"]);
    let old = tool(&app, "content_calendar_free_times", json!({ "from": "2020-01-01", "to": "2020-02-01" }));
    assert_eq!(old["total"], 0);
}

#[test]
fn asks_before_many_posts_move() {
    let app = seoul();
    let ch = channel(&app, "x", "a", mwf(&["09:00", "17:00"]));
    for n in 0..7 {
        let id = draft(&app, &[ch], &format!("p{n}"));
        call(&app, "post.schedule", json!({ "id": id, "how": "next" }));
    }
    let args = |action: &str| json!({ "action": action, "channel": ch, "rev": 1, "schedule": { "tue": ["10:00"] } });
    assert!(refused(&app, SETUP, args("set_schedule")).contains("replace_schedule"));
    assert_eq!(call(&app, "state", json!({}))["channels"][0]["schedule"], mwf(&["09:00", "17:00"]));
    let (card, done) = approved(&app, SETUP, args("replace_schedule"));
    assert_eq!((&card["rows"][0]["value"], &card["rows"][1]["value"], &done["moved"]), (&json!("a"), &json!("글 7개"), &json!(7)));
    let (_, _) = approved(&app, SETUP, json!({ "action": "shuffle", "channel": ch }));
}

#[test]
fn deletes_only_what_the_card_showed() {
    let app = seoul();
    let ch = channel(&app, "x", "a", json!([]));
    let ids: Vec<i64> = (0..7).map(|n| draft(&app, &[ch], &format!("p{n}"))).collect();
    let args = json!({ "action": "posts", "ids": ids });
    let card = tools::card(&app, DELETE, &args, "ko").unwrap();
    assert_eq!((&card["title"], &card["rows"][0]["value"], &card["rows"][1]["value"]), (&json!("글 지우기"), &json!("7"), &json!("p0\np1\np2\np3\np4\n2개 더")));
    call(&app, "post.move", json!({ "id": ids[0], "date": "2027-01-05" }));
    assert!(tools::call(&app, DELETE, &args, Some(&card["stamp"]), false).unwrap_err().1.contains("no longer"));
    assert_eq!(call(&app, "state", json!({}))["posts"].as_array().unwrap().len(), 7);
    approved(&app, DELETE, args);
    assert!(call(&app, "state", json!({}))["posts"].as_array().unwrap().is_empty());
    assert!(tools::card(&app, DELETE, &json!({ "action": "posts", "ids": [999] }), "ko").unwrap_err().1.contains("999"));

    let tag = call(&app, "tag.save", json!({ "name": "t" }))["id"].clone();
    let stage = call(&app, "state", json!({}))["stages"][0]["id"].clone();
    call(&app, "idea.save", json!({ "title": "i", "tags": [tag], "stage_id": stage }));
    let (card, _) = approved(&app, DELETE, json!({ "action": "stage", "id": stage }));
    assert_eq!(card["rows"][1]["value"], "아이디어 1개는 미분류로 옮겨요");
    let (card, _) = approved(&app, DELETE, json!({ "action": "tag", "id": tag }));
    assert_eq!(card["rows"][1]["value"], "글과 아이디어 1개에서 빠져요");
    let group = call(&app, "feeds", json!({}))["groups"][0]["id"].clone();
    approved(&app, DELETE, json!({ "action": "feed_group", "id": group }));
    draft(&app, &[ch], "x");
    approved(&app, DELETE, json!({ "action": "drafts", "id": ch }));
    let (card, _) = approved(&app, DELETE, json!({ "action": "channel", "id": ch }));
    assert_eq!(card["rows"][1]["value"], "글 0개");
    call(&app, "sample.load", json!({}));
    approved(&app, DELETE, json!({ "action": "sample" }));
    assert!(refused(&app, DELETE, json!({ "action": "sample" })).contains("no sample"));
}

#[test]
fn puts_a_plan_in_after_a_card() {
    let app = seoul();
    let ch = channel(&app, "x", "a", mwf(&["09:00"]));
    let args = json!({ "rows": [{ "text": "one", "when": "2027-01-05 10:00", "tags": ["new"] }, { "text": "two" }], "channels": [ch], "how": "schedule" });
    let (card, done) = approved(&app, IMPORT, args);
    assert_eq!((&card["rows"][0]["value"], &card["rows"][3]["value"]), (&json!("2"), &json!("2027-01-05 10:00 · one\ntwo")));
    assert_eq!((&done["n"], &done["drafts"], &done["new_tags"]), (&json!(2), &json!(0), &json!(["new"])));
    assert!(refused(&app, IMPORT, json!({ "rows": [{ "text": "a" }], "channels": [99], "how": "draft" })).contains("99"));
}

/// Texts the plugin writes itself have only `{name}` places, in every language, and none is missing.
#[test]
fn has_its_own_texts_in_every_language() {
    let texts = seoul().env().texts;
    let read = |lang: &str| -> Value { serde_json::from_str(&std::fs::read_to_string(format!("{}/locales/{lang}.json", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap() };
    for lang in LANGS {
        let all = read(lang);
        for part in ["card", "notice", "stage", "tpl", "sample"] {
            fn each(v: &Value, f: &mut dyn FnMut(&str)) {
                match v {
                    Value::Object(m) => m.values().for_each(|v| each(v, f)),
                    v => f(v.as_str().unwrap()),
                }
            }
            assert!(all[part].is_object(), "{lang}: `{part}` is not translated yet");
            each(&all[part], &mut |t| assert!(!t.contains("plural"), "{lang} {part}: {t}"));
        }
        for key in ["service.x", "feeds.mine", "post.empty_text", "error.past", "stage.todo", "notice.due", "notice.due_many"] {
            assert_ne!(texts.t(lang, key, &[]), key, "{lang}");
        }
        let notice = texts.t(lang, "notice.due", &[]);
        assert!(notice.contains("{text}") && notice.contains("{channel}") && !notice.contains(&texts.t(lang, "name", &[])), "{lang}: {notice}");
    }
}

/// `cargo test many_posts -- --ignored --nocapture` tells how long the state of 2,000 posts takes.
#[test]
#[ignore]
fn reads_many_posts_quickly() {
    let app = seoul();
    let ch: Vec<i64> = (0..5).map(|n| channel(&app, "x", &format!("c{n}"), mwf(&["09:00", "17:00"]))).collect();
    let tag = call(&app, "tag.save", json!({ "name": "t" }))["id"].as_i64().unwrap();
    app.write(|cx| {
        for n in 0..2000i64 {
            let v = crate::model::Variant { channel: Some(ch[n as usize % 5]), parts: vec![format!("{n} {}", "봄 신상 ".repeat(30))], ..Default::default() };
            let at = cx.now + (n - 1000) * crate::when::HOUR;
            let mut p = crate::model::Post { tags: vec![tag], at: Some(at), ..crate::model::Post::draft(cx.now, vec![v]) };
            if n < 1000 {
                (p.status, p.posted_at) = ("posted".into(), Some(at));
            } else if n % 2 == 0 {
                p.status = "scheduled".into();
            }
            p.insert(cx)?;
        }
        Ok(())
    })
    .unwrap();
    for (method, args) in [("state", json!({})), ("rev", json!({})), ("slots", json!({ "from": "2026-12-28", "to": "2027-02-07" })), ("post.get", json!({ "id": 1500 }))] {
        let from = std::time::Instant::now();
        let size = call(&app, method, args).to_string().len();
        println!("{method}: {:?}, {} KB", from.elapsed(), size / 1024);
    }
}
