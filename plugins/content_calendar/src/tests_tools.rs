use crate::LANGS;
use crate::app::App;
use crate::mcp::Server;
use crate::tests::{call, card, channel, clock, draft, mwf, seoul};
use crate::app::METHODS;
use crate::db;
use crate::tools::{self, CHANNEL, FEED, FEEDS, FIND_IDEAS, FIND_POSTS, FREE, HASHTAGS, IDEA, IMPORT, OVERVIEW, PLANNED, POST, SAMPLE, SETTINGS, STAGE, TAG, TEMPLATE, TEMPLATES, VIEW};
use rusqlite::Connection;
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

fn names(list: &[Value]) -> Vec<&str> {
    list.iter().map(|t| t["name"].as_str().unwrap()).collect()
}

#[test]
fn has_a_tool_for_each_kind_of_thing() {
    let all = tools::list(false);
    assert_eq!(names(&all), [OVERVIEW, FIND_POSTS, FIND_IDEAS, FREE, TEMPLATES, FEEDS, PLANNED, POST, IMPORT, IDEA, CHANNEL, STAGE, TAG, TEMPLATE, HASHTAGS, FEED, VIEW, SETTINGS, SAMPLE]);
    assert!(all.iter().all(|t| t["description"].as_str().unwrap().is_ascii()));
    let ask = |name: &str| all.iter().find(|t| t["name"] == name).unwrap()["ask"].clone();
    assert_eq!(ask(CHANNEL), json!(["replace_schedule", "shuffle", "empty_queue", "empty_drafts", "delete"]));
    assert_eq!([ask(POST), ask(IMPORT), ask(FEED), ask(SAMPLE), ask(SETTINGS)], [json!(["delete_note", "delete"]), json!(true), json!(["delete", "delete_group"]), json!(["clear"]), Value::Null]);
    for name in [IDEA, STAGE, TAG, TEMPLATE, HASHTAGS, VIEW] {
        assert_eq!(ask(name), json!(["delete"]), "{name}");
    }
}

#[test]
fn every_part_of_the_screen_and_the_storage_is_declared() {
    let (told, list) = (tools::contract(), tools::list(false));
    let covered: Vec<&str> = list.iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    for m in METHODS {
        assert!(covered.contains(m) != told["left_out"][m].is_string(), "{m} is either covered or left out");
    }
    assert!(covered.iter().copied().chain(told["left_out"].as_object().unwrap().keys().map(String::as_str)).all(|m| METHODS.contains(&m)));
    let asks: Vec<&str> = told["asks"].as_array().unwrap().iter().map(|m| m.as_str().unwrap()).collect();
    assert_eq!(asks, [
        "note.delete", "post.delete", "import.apply", "idea.delete", "channel.shuffle", "channel.empty", "channel.delete", "stage.delete", "tag.delete", "template.delete", "hashtags.delete", "feed.delete",
        "feed.group_delete", "view.delete", "sample.clear"
    ]);
    let app = seoul();
    let tables = db::all(&app.db().unwrap(), "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name", [], |r| r.get::<_, String>(0)).unwrap();
    let mut named: Vec<&String> = told["data"].as_object().unwrap().keys().collect();
    named.sort();
    assert_eq!(named, tables.iter().collect::<Vec<_>>());
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = seoul();
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    let outside = tools::list(true);
    assert_eq!(outside.len(), 18);
    assert!(!names(&outside).contains(&IMPORT));
    assert!(outside.iter().all(|t| t["ask"].is_null() && t["covers"].is_null() && !t["description"].as_str().unwrap().contains("on a card")));
    let said = server.call(OVERVIEW, &json!({}));
    assert!(said["content"][0]["text"].as_str().unwrap().contains("Asia/Seoul"));
    let ch = channel(&app, "x", "a", json!([]));
    for (name, args) in [(CHANNEL, json!({ "action": "delete", "channel": ch })), (CHANNEL, json!({ "action": "shuffle", "channel": ch })), (IMPORT, json!({ "rows": [{ "text": "a" }], "channels": [ch], "how": "draft" })), ("content_calendar_nothing", json!({}))] {
        assert_eq!(server.call(name, &args)["isError"], true, "{name}");
    }
}

#[test]
fn drops_nothing_it_was_given_without_a_word() {
    let app = seoul();
    let (x, insta) = (channel(&app, "x", "a", json!([])), channel(&app, "instagram", "b", json!([])));
    let id = draft(&app, &[x], "text");
    let post = |v: Value| json!({ "action": "add", "posts": [{ "variants": [v] }] });
    for (name, args, says) in [
        (OVERVIEW, json!({ "all": true }), "takes nothing, not `all`"),
        (FIND_POSTS, json!({ "what": "posts" }), "does not take `what`"),
        (FIND_POSTS, json!({ "ids": [id.to_string()] }), "`ids[0]` must be a whole number"),
        (FIND_POSTS, json!({ "ids": [id, 99] }), "There is no post 99"),
        (FIND_POSTS, json!({ "in_channels": [99] }), "There is no channel 99"),
        (FIND_POSTS, json!({ "from": "2027-01-02", "to": "2027-01-01" }), "`to` is before `from`"),
        (FIND_POSTS, json!({ "status": ["late"] }), "`status[0]` must be one of"),
        (FIND_IDEAS, json!({ "in_stage": 99 }), "There is no stage 99"),
        (FIND_IDEAS, json!({ "limit": 0 }), "must be from 1 to 100"),
        (FEEDS, json!({ "group": 99 }), "There is no group 99"),
        (POST, json!({ "action": "write" }), "`action` must be one of: add, from_idea"),
        (POST, json!({ "action": "update", "id": id.to_string(), "rev": 1, "tags": [] }), "`id` must be a whole number"),
        (POST, json!({ "action": "update", "id": id, "rev": 1 }), "needs one of `variants`, `tags`"),
        (POST, json!({ "action": "update", "id": id, "rev": 1, "text": "b" }), "does not take `text`"),
        (POST, json!({ "action": "schedule", "id": id }), "needs `rev`, `how`"),
        (POST, json!({ "action": "set_day", "id": id, "rev": 1 }), "needs `when`"),
        (POST, json!({ "action": "repeat", "id": id, "rev": 1, "every": "1", "unit": "week", "times": 3 }), "`every` must be a whole number"),
        (POST, post(json!({ "channel": x.to_string(), "parts": ["a"] })), "`posts[0].variants[0].channel` must be a whole number or null"),
        (POST, post(json!({ "channel": x, "text": "a" })), "`posts[0].variants[0]` does not take `text`"),
        (POST, post(json!({ "channel": x, "parts": "a" })), "`posts[0].variants[0].parts` must be a list"),
        (POST, post(json!({ "channel": insta, "parts": ["a"], "kind": "reels" })), "instagram has no kind `reels`. Its kinds: post, reel, story"),
        (POST, post(json!({ "channel": insta, "parts": ["a"], "extra": { "title": "b" } })), "instagram has no extra box `title`"),
        (POST, post(json!({ "channel": insta, "parts": ["a"], "extra": { "comment": 5 } })), "`posts[0].variants[0].extra.comment` must be text or true or false"),
        (POST, post(json!({ "channel": insta, "parts": ["a"], "extra": { "comment": true } })), "`extra.comment` must be text"),
        (POST, post(json!({ "channel": null, "parts": ["a"], "kind": "reel" })), "belong to a channel"),
        (POST, json!({ "action": "add", "posts": [{ "variants": [{ "channel": x, "parts": ["a"] }, { "channel": x, "parts": ["b"] }] }] }), "two texts for the same channel"),
        (POST, json!({ "action": "add", "posts": [{ "variants": [{ "channel": x, "parts": ["a"] }], "idea": 99 }] }), "There is no idea 99"),
        (POST, json!({ "action": "save_note", "id": id, "text": "a", "note_id": 99 }), "has no note 99"),
        (POST, json!({ "action": "delete_note", "note_id": 99 }), "There is no note 99"),
        (POST, json!({ "action": "delete", "ids": [] }), "`ids` must hold 1 to 100"),
        (IDEA, json!({ "action": "add", "ideas": [{ "title": "a", "stage": "1" }] }), "`ideas[0].stage` must be a whole number or null"),
        (IDEA, json!({ "action": "add", "ideas": [{ "title": "a".repeat(151) }] }), "`ideas[0].title` must be at most 150 letters"),
        (CHANNEL, json!({ "action": "add", "service": "x", "name": "c", "schedule": { "monday": ["09:00"] } }), "`schedule` does not take `monday`"),
        (CHANNEL, json!({ "action": "add", "service": "x", "name": "c", "schedule": { "mon": ["9 am"] } }), "write HH:mm"),
        (CHANNEL, json!({ "action": "pause", "channel": x, "on": "false" }), "`on` must be true or false"),
        (CHANNEL, json!({ "action": "pause", "channel": 99, "on": true }), "There is no channel 99"),
        (CHANNEL, json!({ "action": "order", "channels": [x, 99] }), "There is no channel 99"),
        (STAGE, json!({ "action": "rename", "name": "a" }), "`rename` needs `id`"),
        (TAG, json!({ "action": "add", "name": "a", "color": "purple" }), "`color` must be one of"),
        (TEMPLATE, json!({ "action": "update", "id": 99, "title": "a" }), "There is no 99"),
        (VIEW, json!({ "action": "add", "name": "a", "channels": [99] }), "There is no channel 99"),
        (FEED, json!({ "action": "refresh", "feeds": [99] }), "There is no feed 99"),
        (FEED, json!({ "action": "add", "url": "example.com", "group": 99 }), "There is no group 99"),
        (SETTINGS, json!({}), "needs one of `time_zone`"),
        (SETTINGS, json!({ "show_free_times": "no" }), "`show_free_times` must be true or false"),
        (SAMPLE, json!({ "action": "load", "lang": "ko" }), "takes nothing, not `lang`"),
        (IMPORT, json!({ "rows": [{ "text": "a", "date": "2027-01-05" }], "channels": [x], "how": "draft" }), "`rows[0]` does not take `date`"),
    ] {
        let said = refused(&app, name, args.clone());
        assert!(said.contains(says), "{name} {args}: {said}");
    }
    assert_eq!(call(&app, "state", json!({}))["posts"].as_array().unwrap().len(), 1);
}

#[test]
fn changes_the_small_things_and_keeps_what_is_not_named() {
    let app = seoul();
    let ch = channel(&app, "x", "a", json!([]));
    let all = || tool(&app, OVERVIEW, json!({}));
    let stage = all()["stages"][0].clone();
    assert!(refused(&app, STAGE, json!({ "action": "move", "id": stage["id"], "side": "left" })).contains("already"));
    tool(&app, STAGE, json!({ "action": "move", "id": stage["id"], "side": "right" }));
    tool(&app, STAGE, json!({ "action": "rename", "id": stage["id"], "name": "Later", "rev": stage["rev"] }));
    assert_eq!((&all()["stages"][1]["id"], &all()["stages"][1]["name"]), (&stage["id"], &json!("Later")));
    assert!(refused(&app, STAGE, json!({ "action": "rename", "id": stage["id"], "name": "x", "rev": stage["rev"] })).to_lowercase().contains("changed"));
    let tag = tool(&app, TAG, json!({ "action": "add", "name": "Tip", "color": "green" }))["id"].clone();
    tool(&app, TAG, json!({ "action": "update", "id": tag, "color": "red" }));
    assert_eq!((&all()["tags"][0]["name"], &all()["tags"][0]["color"]), (&json!("Tip"), &json!("red")));
    let own = tool(&app, TEMPLATE, json!({ "action": "add", "body": "Hello [name]", "title": "Hi", "emoji": "🍞" }))["id"].clone();
    tool(&app, TEMPLATE, json!({ "action": "update", "id": own, "body": "Bye [name]" }));
    let found = tool(&app, TEMPLATES, json!({ "words": "bye" }))["templates"][0].clone();
    assert_eq!((&found["emoji"], &found["title"], &found["own"], &found["rev"]), (&json!("🍞"), &json!("Hi"), &json!(true), &json!(2)));
    let kept = tool(&app, HASHTAGS, json!({ "action": "add", "name": "Bread", "text": "#bread" }))["id"].clone();
    tool(&app, HASHTAGS, json!({ "action": "update", "id": kept, "text": "#bread #baking" }));
    assert_eq!((&all()["hashtags"][0]["name"], &all()["hashtags"][0]["text"]), (&json!("Bread"), &json!("#bread #baking")));
    tool(&app, SETTINGS, json!({ "topic": "Baking class", "show_free_times": false }));
    tool(&app, SETTINGS, json!({ "audience": "Neighbours", "week_start": "sunday" }));
    assert_eq!(all()["settings"], json!({ "time_zone": "Asia/Seoul", "week_start": "sunday", "show_free_times": false, "topic": "Baking class", "audience": "Neighbours" }));
    assert_eq!(call(&app, "state", json!({}))["who"], json!({ "what": "Baking class", "whom": "Neighbours" }));

    let screen = json!({ "sched": "list", "span": "week", "list_tab": "drafts", "group": "tag", "filter": { "channels": [ch, 0], "tags": [tag, 0], "looks": ["late"] } });
    let view = call(&app, "view.save", json!({ "name": "Mine", "data": screen }))["id"].clone();
    let read = || all()["views"][0].clone();
    assert_eq!(read(), json!({ "id": view, "name": "Mine", "look": "list", "channels": [ch, 0], "tags": ["Tip", ""], "status": ["overdue"] }));
    tool(&app, VIEW, json!({ "action": "update", "id": view, "status": ["overdue", "draft"], "tags": [""] }));
    let data = call(&app, "state", json!({}))["views"][0]["data"].clone();
    assert_eq!(data, json!({ "sched": "list", "span": "week", "list_tab": "drafts", "group": "tag", "filter": { "channels": [ch, 0], "tags": [0], "looks": ["draft", "late"] } }));
    let group = tool(&app, FEED, json!({ "action": "add_group", "name": "News" }))["id"].clone();
    tool(&app, FEED, json!({ "action": "rename_group", "group": group, "name": "Papers" }));
    let feeds = tool(&app, FEEDS, json!({}));
    assert_eq!((&feeds["groups"][1]["name"], feeds["suggested"].as_array().unwrap().len()), (&json!("Papers"), 12));
}

#[test]
fn reads_all_of_a_long_list_in_parts() {
    let app = seoul();
    for n in 0..5 {
        tool(&app, IDEA, json!({ "action": "add", "ideas": (0..21).map(|i| json!({ "title": format!("{n}-{i}") })).collect::<Vec<_>>() }));
    }
    let part = |args: Value| { let r = tool(&app, FIND_IDEAS, args); (r["ideas"].as_array().unwrap().len(), r["total"].clone(), r["more"].clone()) };
    assert_eq!([part(json!({})), part(json!({ "skip": 100 })), part(json!({ "skip": 200 })), part(json!({ "limit": 2 }))], [(100, json!(105), json!(5)), (5, json!(105), json!(0)), (0, json!(105), json!(0)), (2, json!(105), json!(103))]);
}

#[test]
fn lets_two_waiting_posts_change_places() {
    let app = seoul();
    let ch = channel(&app, "x", "a", mwf(&["11:00"]));
    let next = |text: &str| json!({ "variants": [{ "channel": ch, "parts": [text] }], "how": "next", "note": "n" });
    let made = tool(&app, POST, json!({ "action": "add", "posts": [next("one"), next("two")] }))["posts"].clone();
    let when = |n: usize| tool(&app, FIND_POSTS, json!({ "ids": [made[n]["id"]] }))["posts"][0]["when"].clone();
    assert_eq!((when(0), when(1)), (json!("2026-12-30 11:00"), json!("2027-01-01 11:00")));
    tool(&app, POST, json!({ "action": "swap", "id": made[0]["id"], "rev": made[0]["rev"], "with": made[1]["id"] }));
    assert_eq!((when(0), when(1)), (json!("2027-01-01 11:00"), json!("2026-12-30 11:00")));
    let id = made[0]["id"].as_i64().unwrap();
    tool(&app, POST, json!({ "action": "set_day", "id": id, "rev": rev(&app, id), "when": "2027-01-04 08:00" }));
    assert!(refused(&app, POST, json!({ "action": "swap", "id": id, "rev": rev(&app, id), "with": made[1]["id"] })).contains("set_day"));
    let note = tool(&app, FIND_POSTS, json!({ "ids": [id] }))["posts"][0]["notes"][0]["id"].clone();
    tool(&app, POST, json!({ "action": "save_note", "id": id, "note_id": note, "text": "m" }));
    let (card, _) = approved(&app, POST, json!({ "action": "delete_note", "note_id": note }));
    assert_eq!((&card["title"], &card["rows"][0]["value"]), (&json!("메모 지우기"), &json!("m")));
}

#[test]
fn tells_the_desktop_what_is_next_and_how_the_week_goes() {
    let app = seoul();
    assert_eq!(call(&app, "glance", json!({}))["started"], false);
    let ch = tool(&app, CHANNEL, json!({ "action": "add", "service": "x", "name": "a", "goal": 3 }))["id"].clone();
    let at = |text: &str, when: &str| tool(&app, POST, json!({ "action": "add", "posts": [{ "variants": [{ "channel": ch, "parts": [text] }], "how": "at", "when": when }] }))["posts"][0].clone();
    let (first, _, _) = (at("one", "2026-12-30 11:00"), at("two", "2026-12-30 12:00"), at("three", "2027-01-08 09:00"));
    draft(&app, &[], "later");
    clock("2026-12-30 12:00");
    let seen = call(&app, "glance", json!({}));
    let state = call(&app, "state", json!({}));
    assert_eq!((&seen["due"], &seen["scheduled"], &seen["drafts"], &seen["started"]), (&json!(2), &json!(3), &json!(1), &json!(true)));
    assert_eq!(seen["next"].as_array().unwrap().iter().map(|p| p["text"].as_str().unwrap()).collect::<Vec<_>>(), ["one", "two", "three"]);
    assert_eq!((&seen["next"][0], &seen["channels"], &seen["streak"]), (&state["posts"][0], &state["channels"], &state["streak"]), "the same as on the screen");
    tool(&app, POST, json!({ "action": "mark_posted", "id": first["id"], "rev": rev(&app, first["id"].as_i64().unwrap()) }));
    assert_eq!(call(&app, "glance", json!({}))["channels"][0]["week"], json!({ "posted": 1, "scheduled": 1 }));
}

/// What 0.1.3 left behind, as it is in the file.
const STORED: &str = r##"
INSERT INTO settings (key, value) VALUES ('tz', '"Asia/Seoul"'), ('week_start', '1'), ('rev', '41'), ('lang', '"ko"'), ('config', '{"model":"auto"}'), ('started', 'true'), ('show_slots', 'false'), ('who', '{"what":"빵 수업","whom":"이웃"}'),
  ('look', '{"area":"schedule","sched":"list","span":"week","list_tab":"drafts","filter":{"channels":[],"tags":[],"looks":[]}}');
INSERT INTO channels (id, service, name, tz, schedule, paused, goal, pos) VALUES (3, 'instagram', '들꽃상점', 'Asia/Seoul', '[{"on":true,"times":["09:00"]},{"on":false,"times":["10:00"]},{"on":false,"times":[]},{"on":false,"times":[]},{"on":false,"times":[]},{"on":false,"times":[]},{"on":false,"times":[]}]', 1, 2, 1);
INSERT INTO stages (id, name, pos, rev) VALUES (5, '찍는 중', 0, 3);
INSERT INTO tags (id, name, color) VALUES (7, '레시피', 'green_soft');
INSERT INTO files (id, name, mime, kind, size, path, thumb, w, h, created) VALUES (2, '식빵.jpg', 'image/jpeg', 'image', 10, 'files/2.jpg', NULL, 4, 3, 1798000000000);
INSERT INTO ideas (id, title, body, stage_id, pos, files, tags, created) VALUES (4, '식빵', '버터는 차갑게', 5, 0, '[2]', '[7]', 1798000000000);
INSERT INTO posts (id, status, at, mode, grp, idea_id, tags, repeat, created, posted_at, kept) VALUES
  (10, 'scheduled', 1798765200000, 'custom', 'g', 4, '[7]', '{"first":"2027-01-01T10:00","tz":"Asia/Seoul","every":1,"unit":"week","times":4,"i":0}', 1798000000000, NULL, 1),
  (11, 'posted', 1798000000000, 'slot', 'g', NULL, '[]', NULL, 1797000000000, 1798000060000, 1);
INSERT INTO variants (post_id, channel_id, pos, kind, parts, extra, files) VALUES (10, 3, 0, 'post', '["겨울 식빵"]', '{"comment":"#식빵"}', '[2]'), (11, 3, 0, 'story', '["올린 글"]', '{}', '[]');
INSERT INTO notes (id, post_id, text, at) VALUES (6, 10, '빛 확인', 1798000000000);
INSERT INTO templates (id, emoji, title, body, created) VALUES (1, '🍞', '인사', '안녕하세요 [이름]', 1798000000000);
INSERT INTO hashtags (id, name, text) VALUES (1, '빵', '#식빵 #홈베이킹');
INSERT INTO views (id, name, data, pos) VALUES (1, '이번 달', '{"sched":"board","span":"month","list_tab":"queue","group":"tag","filter":{"channels":[3],"tags":[7],"looks":["due"]}}', 1);
INSERT INTO feed_groups (id, name, pos) VALUES (1, '내 묶음', 0);
INSERT INTO feeds (id, group_id, url, title, site, fetched, error) VALUES (1, 1, 'https://example.com/feed', '빵 소식', 'https://example.com', 1798000000000, NULL);
INSERT INTO feed_items (id, feed_id, title, summary, url, at) VALUES (1, 1, '새 글', '요약', 'https://example.com/1', 1798000000000);
"##;

#[test]
fn what_an_earlier_version_kept_is_still_there() {
    let app = seoul();
    let file = app.db().unwrap().path().unwrap().to_string();
    for end in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{file}{end}"));
    }
    let c = Connection::open(&file).unwrap();
    c.execute_batch(include_str!("../migrations/0001_init.sql")).unwrap();
    c.execute_batch(STORED).unwrap();
    c.pragma_update(None, "user_version", 1).unwrap();
    drop(c);
    let s = call(&app, "state", json!({}));
    assert_eq!((&s["rev"], &s["show_slots"], &s["who"]["whom"], &s["look"]["list_tab"]), (&json!(41), &json!(false), &json!("이웃"), &json!("drafts")));
    assert_eq!((s["posts"].as_array().unwrap().len(), &s["channels"][0]["paused"], &s["ideas"][0]["posts"], &s["views"][0]["data"]["group"]), (2, &json!(true), &json!([10]), &json!("tag")));
    let post = tool(&app, FIND_POSTS, json!({ "ids": [10] }))["posts"][0].clone();
    assert_eq!((&post["when"], &post["tags"], &post["repeat"]["left"], &post["notes"][0]["text"], &post["made_with"]), (&json!("2027-01-01 10:00"), &json!(["레시피"]), &json!(3), &json!("빛 확인"), &json!([11])));
    assert_eq!(post["variants"][0], json!({ "channel": 3, "kind": "post", "parts": ["겨울 식빵"], "extra": { "comment": "#식빵" }, "files": [{ "name": "식빵.jpg", "kind": "image", "missing": true }] }));
    let seen = tool(&app, OVERVIEW, json!({}));
    assert_eq!((&seen["channels"][0]["schedule"], &seen["views"][0]["status"], &seen["hashtags"][0]["text"], &seen["stages"][0]["name"]), (&json!({ "mon": ["09:00"] }), &json!(["due"]), &json!("#식빵 #홈베이킹"), &json!("찍는 중")));
    assert_eq!((&tool(&app, FEEDS, json!({}))["items"][0]["title"], &tool(&app, TEMPLATES, json!({}))["templates"][0]["title"]), (&json!("새 글"), &json!("인사")));
}

#[test]
fn plans_a_week_with_the_tools() {
    let app = seoul();
    let made = tool(&app, CHANNEL, json!({ "action": "add", "service": "bluesky", "name": "@bread", "schedule": { "mon": ["09:00"], "fri": ["18:30"] }, "goal": 2 }));
    let ch = made["id"].as_i64().unwrap();
    tool(&app, TAG, json!({ "action": "add", "name": "Tip", "color": "green" }));
    assert!(refused(&app, IDEA, json!({ "action": "add", "ideas": [{ "title": "a", "tags": ["Tipp"] }] })).contains("Tipp"));
    let ideas = tool(&app, IDEA, json!({ "action": "add", "ideas": [{ "title": "a", "body": "Cold butter", "tags": ["tip"] }, { "title": "b" }] }))["ids"].clone();
    let found = tool(&app, FIND_IDEAS, json!({ "with_tags": ["Tip"] }));
    assert_eq!((&found["total"], &found["ideas"][0]["title"], &found["ideas"][0]["tags"]), (&json!(1), &json!("a"), &json!(["Tip"])));
    let stage = call(&app, "state", json!({}))["stages"][2]["id"].clone();
    let moved = tool(&app, IDEA, json!({ "action": "move", "id": ideas[0], "rev": 1, "stage": stage }));
    assert!(refused(&app, IDEA, json!({ "action": "update", "id": ideas[0], "rev": 1, "title": "c" })).len() > 5);
    tool(&app, IDEA, json!({ "action": "update", "id": ideas[0], "rev": moved["rev"], "title": "c" }));
    let post = tool(&app, POST, json!({ "action": "from_idea", "idea": ideas[0], "channels": [ch] }))["posts"][0].clone();
    assert_eq!((&post["text"], &post["status"]), (&json!("Cold butter"), &json!("undated")));
    let id = post["id"].as_i64().unwrap();
    let done = tool(&app, POST, json!({ "action": "schedule", "id": id, "rev": post["rev"], "how": "next" }));
    assert_eq!((&done["posts"][0]["when"], &done["time_zone"]), (&json!("2027-01-01 18:30"), &json!("Asia/Seoul")));
    assert!(refused(&app, POST, json!({ "action": "set_day", "id": id, "rev": 1, "when": "2027-01-02" })).len() > 5, "an old rev");
    let done = tool(&app, POST, json!({ "action": "set_day", "id": id, "rev": rev(&app, id), "when": "2027-01-02 08:00" }));
    assert_eq!(done["posts"][0]["when"], "2027-01-02 08:00");
    assert!(refused(&app, POST, json!({ "action": "set_day", "id": id, "rev": rev(&app, id), "when": "tomorrow" })).contains("YYYY-MM-DD"));
    tool(&app, POST, json!({ "action": "repeat", "id": id, "rev": rev(&app, id), "every": 1, "unit": "week", "times": 3 }));
    tool(&app, POST, json!({ "action": "save_note", "id": id, "text": "check the light" }));
    let long = tool(&app, POST, json!({ "action": "add", "posts": [{ "variants": [{ "channel": ch, "parts": ["a".repeat(301)] }] }] }))["posts"][0]["id"].clone();
    let why = refused(&app, POST, json!({ "action": "schedule", "id": long, "rev": 1, "how": "next" }));
    assert!(why.contains("1 over the limit"), "{why}");
    clock("2027-01-02 09:00");
    assert_eq!(tool(&app, OVERVIEW, json!({}))["due"][0]["id"], id);
    let done = tool(&app, POST, json!({ "action": "mark_posted", "id": id, "rev": rev(&app, id) }));
    assert_eq!((&done["posts"][0]["when"], &done["posts"][1]["when"]), (&json!("2027-01-02 08:00"), &json!("2027-01-09 08:00")));
    let whole = tool(&app, FIND_POSTS, json!({ "ids": [id] }));
    assert_eq!((&whole["posts"][0]["notes"][0]["text"], &whole["posts"][0]["variants"][0]["parts"]), (&json!("check the light"), &json!(["Cold butter"])));
    let posted = tool(&app, FIND_POSTS, json!({ "status": ["posted"], "from": "2027-01-02", "to": "2027-01-02", "in_channels": [ch], "words": "butter cold" }));
    assert_eq!(posted["total"], 1);
    assert!(tool(&app, TEMPLATES, json!({}))["total"].as_u64().unwrap() >= 40);
    let open = tool(&app, FREE, json!({ "from": "2027-01-04", "to": "2027-01-10" }));
    assert_eq!(open["times"].as_array().unwrap().iter().map(|t| t["when"].clone()).collect::<Vec<_>>(), ["2027-01-04 09:00", "2027-01-08 18:30"]);
    let old = tool(&app, FREE, json!({ "from": "2020-01-01", "to": "2020-02-01" }));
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
    assert!(refused(&app, CHANNEL, args("set_schedule")).contains("replace_schedule"));
    assert_eq!(call(&app, "state", json!({}))["channels"][0]["schedule"], mwf(&["09:00", "17:00"]));
    let (card, done) = approved(&app, CHANNEL, args("replace_schedule"));
    assert_eq!((&card["rows"][0]["value"], &card["rows"][1]["value"], &done["moved"]), (&json!("a"), &json!("글 7개"), &json!(7)));
    let (_, _) = approved(&app, CHANNEL, json!({ "action": "shuffle", "channel": ch }));
}

#[test]
fn deletes_only_what_the_card_showed() {
    let app = seoul();
    let ch = channel(&app, "x", "a", json!([]));
    let ids: Vec<i64> = (0..7).map(|n| draft(&app, &[ch], &format!("p{n}"))).collect();
    let args = json!({ "action": "delete", "ids": ids });
    let card = tools::card(&app, POST, &args, "ko").unwrap();
    assert_eq!((&card["title"], &card["rows"][0]["value"], &card["rows"][1]["value"]), (&json!("글 지우기"), &json!("7"), &json!("p0\np1\np2\np3\np4\n2개 더")));
    call(&app, "post.move", json!({ "id": ids[0], "date": "2027-01-05" }));
    assert!(tools::call(&app, POST, &args, Some(&card["stamp"]), false).unwrap_err().1.contains("no longer"));
    assert_eq!(call(&app, "state", json!({}))["posts"].as_array().unwrap().len(), 7);
    approved(&app, POST, args);
    assert!(call(&app, "state", json!({}))["posts"].as_array().unwrap().is_empty());
    assert!(tools::card(&app, POST, &json!({ "action": "delete", "ids": [999] }), "ko").unwrap_err().1.contains("999"));

    let tag = call(&app, "tag.save", json!({ "name": "t" }))["id"].clone();
    let stage = call(&app, "state", json!({}))["stages"][0]["id"].clone();
    call(&app, "idea.save", json!({ "title": "i", "tags": [tag], "stage_id": stage }));
    let (card, _) = approved(&app, STAGE, json!({ "action": "delete", "id": stage }));
    assert_eq!(card["rows"][1]["value"], "아이디어 1개는 미분류로 옮겨요");
    let (card, _) = approved(&app, TAG, json!({ "action": "delete", "id": tag }));
    assert_eq!(card["rows"][1]["value"], "글과 아이디어 1개에서 빠져요");
    let group = call(&app, "feeds", json!({}))["groups"][0]["id"].clone();
    approved(&app, FEED, json!({ "action": "delete_group", "group": group }));
    draft(&app, &[ch], "x");
    approved(&app, CHANNEL, json!({ "action": "empty_drafts", "channel": ch }));
    let (card, _) = approved(&app, CHANNEL, json!({ "action": "delete", "channel": ch }));
    assert_eq!(card["rows"][1]["value"], "글 0개");
    call(&app, "sample.load", json!({}));
    approved(&app, SAMPLE, json!({ "action": "clear" }));
    assert!(refused(&app, SAMPLE, json!({ "action": "clear" })).contains("no sample"));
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
