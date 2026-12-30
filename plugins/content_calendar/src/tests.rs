use crate::app::App;
use crate::rpc::lock;
use crate::when::{self, CLOCK};
use crate::{find_app_env, rules};
use serde_json::{Value, json};
use std::sync::Arc;

pub const SEOUL: &str = "Asia/Seoul";

pub fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method} {args}: {e:?}"))
}

pub fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).map(|v| panic!("{method} {args} worked: {v}")).unwrap_err().1
}

/// Puts `answer` in place of the app's model.
pub fn answers(app: &App, answer: Value) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer }))));
}

/// The model does not answer.
pub fn silent(app: &App) {
    *lock(&app.host.stand_in) = Some(Arc::new(|_| Err("no answer".into())));
}

/// Now is this wall clock time in Seoul.
pub fn clock(wall: &str) {
    let wall = chrono::NaiveDateTime::parse_from_str(wall, "%Y-%m-%d %H:%M").unwrap();
    CLOCK.set(Some(when::instant(wall, when::zone(SEOUL).unwrap())));
}

/// An app in Seoul on Wednesday 2026-12-30 at 10:00, with weeks from Monday.
pub fn seoul() -> Arc<App> {
    clock("2026-12-30 10:00");
    let app = App::test("ko");
    call(&app, "settings.set", json!({ "tz": SEOUL, "week_start": 1 }));
    app
}

/// Mondays, Wednesdays and Fridays at these times.
pub fn mwf(times: &[&str]) -> Value {
    (0..7).map(|d| if [0, 2, 4].contains(&d) { json!({ "on": true, "times": times }) } else { json!({ "on": false, "times": [] }) }).collect()
}

pub fn channel(app: &App, service: &str, name: &str, schedule: Value) -> i64 {
    call(app, "channel.save", json!({ "service": service, "name": name, "tz": SEOUL, "schedule": schedule, "goal": 3 }))["id"].as_i64().unwrap()
}

pub fn said(channel: Option<i64>, text: &str) -> Value {
    json!({ "channel": channel, "kind": "", "parts": [text], "extra": {}, "files": [] })
}

pub fn draft(app: &App, channels: &[i64], text: &str) -> i64 {
    let variants: Vec<Value> = if channels.is_empty() { vec![said(None, text)] } else { channels.iter().map(|c| said(Some(*c), text)).collect() };
    call(app, "post.save", json!({ "variants": variants, "tags": [], "kept": true }))["id"].as_i64().unwrap()
}

fn queue(app: &App, ch: i64, text: &str) -> i64 {
    let id = draft(app, &[ch], text);
    call(app, "post.schedule", json!({ "id": id, "how": "next" }));
    id
}

fn at(app: &App, ch: i64, text: &str, date: &str, time: &str) -> i64 {
    let id = draft(app, &[ch], text);
    call(app, "post.schedule", json!({ "id": id, "how": "at", "date": date, "time": time }));
    id
}

pub fn card(app: &App, id: i64) -> Value {
    call(app, "post.get", json!({ "id": id }))["post"].clone()
}

fn when_of(app: &App, id: i64) -> String {
    let c = card(app, id);
    format!("{} {}", c["date"].as_str().unwrap_or("-"), c["time"].as_str().unwrap_or("-"))
}

fn left(service: &str, text: &str) -> i64 {
    let s = rules::service(service);
    rules::limit(s) as i64 - rules::count(s, text) as i64
}

// ---------- counting ----------

#[test]
fn counts_letters_as_each_service_does() {
    assert_eq!(left("x", &"a".repeat(50)), 230);
    assert_eq!(left("x", &"a".repeat(285)), -5);
    assert_eq!(left("x", ""), 280);
    assert_eq!(left("x", &"가".repeat(140)), 0);
    assert_eq!(left("x", &"가".repeat(141)), -2);
    assert_eq!(left("x", "봄 신상 https://example.com/a/very/long"), 249);
    assert_eq!(left("x", "👩‍👩‍👧"), 278);
    assert_eq!(left("x", "🇰🇷👍🏽1️⃣"), 274);
    assert_eq!(left("x", "\u{1100}\u{1161}\u{11A8}e\u{301}"), 277, "letters in pieces weigh as the letter they make");
    assert_eq!(left("bluesky", &"가".repeat(50)), 250);
    assert_eq!(left("bluesky", " a\n👩‍👩‍👧 "), 295);
}

#[test]
fn counts_hashtags_that_are_not_numbers() {
    let n = |t: &str| rules::hashtags(t).len();
    assert_eq!((n("#봄 #봄 #1"), n("# #"), n("#1월 #a_b,#c")), (2, 0, 3));
    let insta = rules::service("instagram");
    let ask = |tags: usize| rules::problems(insta, "post", &["#a ".repeat(tags)], &Default::default(), &["image"]);
    assert!(ask(5).is_empty());
    assert_eq!(ask(6), [("tags".to_string(), 1)]);
    assert_eq!(rules::first_hashtags("글 #가 #나\n#다 끝", 1), "글 #가\n 끝");
}

#[test]
fn asks_for_what_each_service_needs() {
    let ask = |s: &str, kind: &str, text: &str, extra: Value, files: &[&str]| {
        rules::problems(rules::service(s), kind, &[text.to_string()], extra.as_object().unwrap(), files).into_iter().map(|p| p.0).collect::<Vec<_>>()
    };
    let none = || json!({});
    assert_eq!(ask("x", "", " \n", none(), &[]), ["empty"]);
    assert!(ask("x", "", "", none(), &["image"]).is_empty());
    assert_eq!(ask("instagram", "post", "a", none(), &[]), ["media"]);
    assert_eq!(ask("instagram", "reel", "a", none(), &["image", "video"]), ["video"], "a reel takes only the first file");
    assert_eq!(ask("youtube", "", "a", none(), &["video"]), ["title"]);
    assert_eq!(ask("google", "offer", "a", json!({ "title": "t", "start": "2027-01-05", "end": "2027-01-04" }), &[]), ["dates"]);
    assert!(ask("google", "news", "a", json!({ "start": "x" }), &[]).is_empty(), "hidden boxes do not count");
    assert_eq!(ask("google", "news", "a", json!({ "button": "book" }), &[]), ["button_link"]);
    assert!(ask("google", "news", "a", json!({ "button": "call" }), &[]).is_empty());
    assert_eq!(ask("pinterest", "", "a", json!({ "link": "example.com" }), &["image"]), ["url"]);
    assert_eq!(ask("linkedin", "", "a", json!({ "comment": "가".repeat(1251) }), &[]), ["comment"]);
    let parts: Vec<String> = vec!["a".into(); 26];
    assert_eq!(rules::problems(rules::service("x"), "", &parts, &Default::default(), &[]), [("parts".to_string(), 0)]);
}

#[test]
fn cuts_at_paragraphs_then_sentences_then_words() {
    let x = rules::service("bluesky");
    let parts = rules::split(x, &format!("{}\n\n{}", "가".repeat(200), "나".repeat(200)));
    assert_eq!(parts, ["가".repeat(200), "나".repeat(200)]);
    let parts = rules::split(x, &format!("{}. {}", "a".repeat(250), "b ".repeat(100)));
    assert!(parts[0].ends_with("a.") && parts.iter().all(|p| rules::count(x, p) <= 300));
    let parts = rules::split(x, &"낱말 ".repeat(300));
    assert!(parts.iter().all(|p| p.ends_with("낱말") && rules::count(x, p) <= 300));
    assert_eq!(rules::split(x, &"x".repeat(900)).len(), 3);
    assert_eq!(rules::split(x, "").len(), 1);
}

// ---------- the calendar ----------

#[test]
fn finds_the_next_open_time() {
    let app = seoul();
    let ch = channel(&app, "x", "a", mwf(&["09:00", "17:00"]));
    let a = at(&app, ch, "a", "2026-12-30", "17:00");
    let n = queue(&app, ch, "n");
    assert_eq!(when_of(&app, n), "2027-01-01 09:00");
    call(&app, "post.delete", json!({ "ids": [a, n] }));
    clock("2026-12-30 17:00");
    let n = queue(&app, ch, "n");
    assert_eq!(when_of(&app, n), "2027-01-01 09:00", "a time that is now has passed");
    let dated = call(&app, "post.save", json!({ "variants": [said(Some(ch), "d")], "tags": [], "date": "2027-01-01", "time": "17:00", "kept": true }));
    assert_eq!(card(&app, dated["id"].as_i64().unwrap())["status"], "draft");
    let m = queue(&app, ch, "m");
    assert_eq!(when_of(&app, m), "2027-01-04 09:00", "a draft with a date holds its time");
}

#[test]
fn says_when_there_is_no_open_time() {
    let app = seoul();
    let none = channel(&app, "x", "none", json!([]));
    let off = channel(&app, "x", "off", json!([{ "on": false, "times": ["09:00"] }]));
    for ch in [none, off] {
        let id = draft(&app, &[ch], "a");
        for how in ["next", "first"] {
            assert_eq!(fails(&app, "post.schedule", json!({ "id": id, "how": how })), "error.no_slot");
        }
    }
    let id = draft(&app, &[], "a");
    assert_eq!(fails(&app, "post.schedule", json!({ "id": id, "how": "next" })), "error.no_channel");
}

#[test]
fn moves_the_queue_back_for_a_post_at_the_front() {
    let app = seoul();
    let ch = channel(&app, "x", "a", mwf(&["09:00", "17:00"]));
    let (a, b) = (queue(&app, ch, "a"), queue(&app, ch, "b"));
    let n = draft(&app, &[ch], "n");
    let done = call(&app, "post.schedule", json!({ "id": n, "how": "first" }));
    assert_eq!([n, a, b].map(|i| when_of(&app, i)), ["2026-12-30 17:00", "2027-01-01 09:00", "2027-01-01 17:00"]);
    assert_eq!(call(&app, "undo", json!({ "token": done["undo"] }))["changed"], false);
    assert_eq!([a, b].map(|i| when_of(&app, i)), ["2026-12-30 17:00", "2027-01-01 09:00"]);
    assert_eq!((card(&app, n)["status"].clone(), card(&app, n)["at"].clone()), (json!("draft"), Value::Null));

    call(&app, "post.delete", json!({ "ids": [b] }));
    at(&app, ch, "fixed", "2027-01-01", "09:00");
    let b = queue(&app, ch, "b");
    call(&app, "post.schedule", json!({ "id": n, "how": "first" }));
    assert_eq!([n, a, b].map(|i| when_of(&app, i)), ["2026-12-30 17:00", "2027-01-01 17:00", "2027-01-04 09:00"]);
}

#[test]
fn closes_the_gap_when_a_queued_post_leaves() {
    let app = seoul();
    let ch = channel(&app, "x", "a", mwf(&["09:00", "17:00"]));
    let three = || [queue(&app, ch, "a"), queue(&app, ch, "b"), queue(&app, ch, "c")];
    let times = ["2026-12-30 17:00", "2027-01-01 09:00", "2027-01-01 17:00"];
    let [a, b, c] = three();
    assert_eq!([a, b, c].map(|i| when_of(&app, i)), times);
    call(&app, "post.delete", json!({ "ids": [a] }));
    assert_eq!([b, c].map(|i| when_of(&app, i)), times[..2]);
    let undo = call(&app, "post.draft", json!({ "id": b }))["undo"].clone();
    assert_eq!((when_of(&app, b), when_of(&app, c)), (times[0].into(), times[0].into()), "the day stays on the draft");
    call(&app, "undo", json!({ "token": undo }));
    assert_eq!([b, c].map(|i| when_of(&app, i)), times[..2]);
    call(&app, "post.move", json!({ "id": b, "date": "2027-01-10", "time": null }));
    assert_eq!([b, c].map(|i| when_of(&app, i)), ["2027-01-10 17:00", times[0]]);
    assert_eq!(card(&app, b)["mode"], "custom");
    let early = queue(&app, ch, "d");
    call(&app, "post.posted", json!({ "id": c }));
    assert_eq!(when_of(&app, early), times[0]);
    clock("2026-12-31 10:00");
    call(&app, "note.save", json!({ "post_id": early, "text": "x" }));
    assert_eq!((when_of(&app, early), card(&app, early)["due"].clone()), (times[0].into(), json!(true)), "time alone moves nothing");
}

#[test]
fn follows_a_changed_schedule() {
    let app = seoul();
    let ch = channel(&app, "x", "a", mwf(&["09:00", "17:00"]));
    let (a, b) = (queue(&app, ch, "a"), queue(&app, ch, "b"));
    let to = |schedule: Value, tz: &str, dry: bool| call(&app, "channel.save", json!({ "id": ch, "name": "a", "tz": tz, "schedule": schedule, "goal": 3, "dry": dry }));
    assert_eq!(to(mwf(&["20:00"]), SEOUL, true)["moves"], 2);
    assert_eq!(when_of(&app, a), "2026-12-30 17:00");
    let undo = to(mwf(&["20:00"]), SEOUL, false)["undo"].clone();
    assert_eq!([a, b].map(|i| when_of(&app, i)), ["2026-12-30 20:00", "2027-01-01 20:00"]);
    assert_eq!(call(&app, "undo", json!({ "token": undo }))["changed"], false);
    assert_eq!([a, b].map(|i| when_of(&app, i)), ["2026-12-30 17:00", "2027-01-01 09:00"]);
    assert_eq!(call(&app, "state", json!({}))["channels"][0]["schedule"], mwf(&["09:00", "17:00"]));
    to(mwf(&["09:00"]), "Europe/Paris", false);
    assert_eq!([a, b].map(|i| when_of(&app, i)), ["2026-12-30 17:00", "2027-01-01 17:00"], "09:00 in Paris");
    assert_eq!(to(json!([]), SEOUL, false)["moves"], 0);
    assert_eq!(when_of(&app, a), "2026-12-30 17:00", "without a schedule the times stay");
    to(mwf(&["11:00"]), SEOUL, false);
    assert_eq!(when_of(&app, a), "2026-12-30 11:00");
    assert_eq!(fails(&app, "channel.save", json!({ "id": ch, "name": "a", "tz": "Mars/One", "schedule": [] })), "error.zone");
    assert_eq!(fails(&app, "channel.save", json!({ "id": ch, "rev": 1, "name": "a", "schedule": [] })), "error.changed");
}

#[test]
fn swaps_only_posts_of_the_schedule() {
    let app = seoul();
    let ch = channel(&app, "x", "a", mwf(&["09:00", "17:00"]));
    let (a, b) = (queue(&app, ch, "a"), queue(&app, ch, "b"));
    let undo = call(&app, "post.swap", json!({ "id": a, "with": b }))["undo"].clone();
    assert_eq!([a, b].map(|i| when_of(&app, i)), ["2027-01-01 09:00", "2026-12-30 17:00"]);
    call(&app, "undo", json!({ "token": undo }));
    assert_eq!(when_of(&app, a), "2026-12-30 17:00");
    let fixed = at(&app, ch, "c", "2027-01-02", "10:00");
    assert_eq!(fails(&app, "post.swap", json!({ "id": a, "with": fixed })), "error.fixed_time");
    call(&app, "post.top", json!({ "id": fixed }));
    assert_eq!([fixed, a, b].map(|i| when_of(&app, i)), ["2026-12-30 17:00", "2027-01-01 09:00", "2027-01-01 17:00"]);
    call(&app, "post.next", json!({ "id": fixed }));
    assert_eq!([a, b, fixed].map(|i| when_of(&app, i)), ["2026-12-30 17:00", "2027-01-01 09:00", "2027-01-01 17:00"]);
    let done = call(&app, "channel.shuffle", json!({ "id": ch }));
    assert_eq!(done["n"], 3);
    let mut all = [a, b, fixed].map(|i| when_of(&app, i));
    assert_ne!(all, ["2026-12-30 17:00", "2027-01-01 09:00", "2027-01-01 17:00"]);
    all.sort();
    assert_eq!(all, ["2026-12-30 17:00", "2027-01-01 09:00", "2027-01-01 17:00"]);
    call(&app, "undo", json!({ "token": done["undo"] }));
    assert_eq!(when_of(&app, a), "2026-12-30 17:00");
}

#[test]
fn moves_on_the_calendar() {
    let app = seoul();
    let ch = channel(&app, "x", "a", json!([]));
    let a = at(&app, ch, "a", "2026-12-31", "22:30");
    let to = |date: Value, time: Value| call(&app, "post.move", json!({ "id": a, "date": date, "time": time }))["post"]["date"].clone();
    assert_eq!(to(json!("2027-01-01"), Value::Null), "2027-01-01");
    assert_eq!(when_of(&app, a), "2027-01-01 22:30");
    to(json!("2027-01-02"), json!("16:00"));
    assert_eq!(when_of(&app, a), "2027-01-02 16:00");
    to(json!("2027-01-02"), json!("08:00"));
    assert_eq!(fails(&app, "post.move", json!({ "id": a, "date": "2026-12-30", "time": null })), "error.past");
    assert_eq!(fails(&app, "post.move", json!({ "id": a, "date": null })), "error.changed", "only a draft can lose its day");
    let d = draft(&app, &[], "d");
    call(&app, "post.move", json!({ "id": d, "date": "2027-01-03", "time": null }));
    assert_eq!(when_of(&app, d), "2027-01-03 12:00");
    call(&app, "post.move", json!({ "id": d, "date": null }));
    assert_eq!(when_of(&app, d), "- -");
    clock("2026-12-30 14:20");
    call(&app, "post.move", json!({ "id": d, "date": "2026-12-30", "time": null }));
    assert_eq!(when_of(&app, d), "2026-12-30 15:00");
    call(&app, "post.move", json!({ "id": d, "date": null }));
    clock("2026-12-31 23:30");
    call(&app, "post.move", json!({ "id": d, "date": "2026-12-31", "time": null }));
    assert_eq!(when_of(&app, d), "2027-01-01 00:00");
}

#[test]
fn keeps_the_moment_when_the_zone_changes() {
    let app = seoul();
    let ch = channel(&app, "x", "a", json!([]));
    let a = at(&app, ch, "a", "2026-12-31", "08:00");
    let before = card(&app, a)["at"].clone();
    call(&app, "settings.set", json!({ "tz": "America/New_York" }));
    assert_eq!((card(&app, a)["at"].clone(), when_of(&app, a)), (before, "2026-12-30 18:00".into()));
    // Clocks skip 02:00 to 03:00 on 2027-03-14, and 01:00 to 02:00 comes twice on 2027-11-07.
    call(&app, "post.move", json!({ "id": a, "date": "2027-03-14", "time": "02:30" }));
    assert_eq!(when_of(&app, a), "2027-03-14 03:30");
    let new_york = when::zone("America/New_York").unwrap();
    let twice = when::instant("2027-11-07T01:30:00".parse().unwrap(), new_york);
    assert_eq!(chrono::DateTime::from_timestamp_millis(twice).unwrap().to_rfc3339(), "2027-11-07T05:30:00+00:00");
    assert_eq!(fails(&app, "settings.set", json!({ "tz": "Nowhere" })), "error.zone");
}

// ---------- repeats ----------

#[test]
fn repeats_from_the_first_day() {
    let days = |first: &str, unit: &str, every: i64, n: i64| {
        let first: chrono::NaiveDateTime = format!("{first}T09:00:00").parse().unwrap();
        (0..n).map(|i| when::date_text(when::repeat_at(first, unit, every, i).date())).collect::<Vec<_>>()
    };
    assert_eq!(days("2027-01-31", "month", 1, 4), ["2027-01-31", "2027-02-28", "2027-03-31", "2027-04-30"]);
    assert_eq!(days("2027-12-30", "week", 2, 3), ["2027-12-30", "2028-01-13", "2028-01-27"]);
    assert_eq!(days("2028-02-29", "month", 12, 2), ["2028-02-29", "2029-02-28"]);
}

#[test]
fn makes_the_next_of_a_repeat_and_skips_what_passed() {
    let app = seoul();
    let ch = channel(&app, "x", "a", json!([]));
    let a = at(&app, ch, "a", "2027-01-04", "09:00");
    for (every, times, unit) in [(0, 4, "week"), (31, 4, "week"), (1, 1, "week"), (1, 53, "week"), (1, 4, "year")] {
        assert_eq!(fails(&app, "post.repeat", json!({ "id": a, "every": every, "unit": unit, "times": times })), "error.repeat");
    }
    call(&app, "post.repeat", json!({ "id": a, "every": 1, "unit": "week", "times": 4 }));
    assert_eq!(card(&app, a)["repeat"], json!({ "until": "2027-01-25", "left": 3 }));
    clock("2027-01-20 10:00");
    let done = call(&app, "post.posted", json!({ "id": a }));
    assert_eq!((&done["next"]["date"], &done["next"]["time"], &done["next"]["repeat"]["left"]), (&json!("2027-01-25"), &json!("09:00"), &json!(0)));
    assert_eq!(done["posts"][0]["date"], "2027-01-04", "posted at the time it was due");
    call(&app, "undo", json!({ "token": done["undo"] }));
    assert_eq!(card(&app, a)["repeat"]["left"], 3);
    assert_eq!(call(&app, "state", json!({}))["posts"].as_array().unwrap().len(), 1);
    clock("2027-01-26 10:00");
    let done = call(&app, "post.posted", json!({ "id": a }));
    assert_eq!((&done["next"], &done["ended"]), (&Value::Null, &json!(true)));
    let b = at(&app, ch, "b", "2027-02-04", "09:00");
    call(&app, "post.repeat", json!({ "id": b, "every": 1, "unit": "day", "times": 3 }));
    let done = call(&app, "post.posted", json!({ "id": b }));
    assert_eq!(done["next"]["date"], "2027-02-05", "posted early, the next is the second time");
    let c = done["next"]["id"].as_i64().unwrap();
    call(&app, "post.draft", json!({ "id": c }));
    assert_eq!(card(&app, c)["repeat"], Value::Null);
}

// ---------- posts ----------

#[test]
fn saves_a_draft_and_tells_what_changed_elsewhere() {
    let app = seoul();
    let ch = channel(&app, "x", "a", json!([]));
    assert_eq!(call(&app, "post.save", json!({ "variants": [said(Some(ch), " ")], "tags": [] }))["id"], Value::Null);
    let a = call(&app, "post.save", json!({ "variants": [said(Some(ch), "a")], "tags": [], "kept": false }));
    assert_eq!(call(&app, "state", json!({}))["resume"], a["id"]);
    let b = call(&app, "post.save", json!({ "id": a["id"], "content_rev": a["content_rev"], "variants": [said(Some(ch), "b")], "tags": [], "kept": true }));
    assert_eq!((&b["content_rev"], call(&app, "state", json!({}))["resume"].clone()), (&json!(2), Value::Null));
    let old = call(&app, "post.save", json!({ "id": a["id"], "content_rev": 1, "variants": [said(Some(ch), "c")], "tags": [] }));
    assert_eq!(old, json!({ "conflict": "changed" }));
    call(&app, "post.move", json!({ "id": a["id"], "date": "2027-01-05", "time": "10:00" }));
    let merged = call(&app, "post.save", json!({ "id": a["id"], "content_rev": 2, "rev": b["rev"], "variants": [said(Some(ch), "c")], "tags": [], "date": null }));
    assert_eq!(merged["merged"], json!({ "status": "draft", "date": "2027-01-05", "time": "10:00" }));
    let gone = call(&app, "post.save", json!({ "id": a["id"], "content_rev": 3, "variants": [said(Some(99), "c")], "tags": [77] }));
    assert_eq!(gone["dropped"], json!({ "channels": [99], "tags": [77] }));
    assert_eq!(card(&app, a["id"].as_i64().unwrap())["channels"], json!([]));
    call(&app, "post.delete", json!({ "ids": [a["id"]] }));
    assert_eq!(call(&app, "post.save", json!({ "id": a["id"], "variants": [], "tags": [] })), json!({ "conflict": "gone" }));
}

#[test]
fn parts_a_draft_into_one_post_for_each_channel() {
    let app = seoul();
    let (x, y) = (channel(&app, "x", "a", mwf(&["17:00"])), channel(&app, "bluesky", "b", mwf(&["18:00"])));
    let id = draft(&app, &[x, y], "good morning");
    call(&app, "note.save", json!({ "post_id": id, "text": "memo" }));
    let done = call(&app, "post.schedule", json!({ "id": id, "how": "next" }));
    let posts = done["posts"].as_array().unwrap();
    assert_eq!((posts.len(), &posts[0]["time"], &posts[1]["time"], &posts[1]["group_n"], &posts[1]["notes_n"]), (2, &json!("17:00"), &json!("18:00"), &json!(2), &json!(1)));
    assert_eq!(call(&app, "post.get", json!({ "id": id }))["group"].as_array().unwrap().len(), 1);
    assert_eq!(call(&app, "undo", json!({ "token": done["undo"] }))["changed"], false);
    let state = call(&app, "state", json!({}));
    assert_eq!((state["posts"].as_array().unwrap().len(), &state["posts"][0]["channels"]), (1, &json!([x, y])));

    let done = call(&app, "post.schedule", json!({ "id": id, "how": "at", "date": "2027-01-05", "time": "09:00" }));
    call(&app, "post.move", json!({ "id": done["posts"][1]["id"], "date": "2027-01-06" }));
    assert_eq!(call(&app, "undo", json!({ "token": done["undo"] }))["changed"], true, "one of them changed, so neither goes back");
    assert_eq!(call(&app, "state", json!({}))["posts"].as_array().unwrap().len(), 2);
    assert_eq!(fails(&app, "undo", json!({ "token": done["undo"] })), "error.gone");
}

#[test]
fn schedules_only_what_is_ready() {
    let app = seoul();
    let ch = channel(&app, "x", "a", json!([]));
    let long = draft(&app, &[ch], &"a".repeat(281));
    assert_eq!(card(&app, long)["problem"], true);
    assert_eq!(fails(&app, "post.schedule", json!({ "id": long, "how": "at", "date": "2027-01-05", "time": "09:00" })), "error.not_ready");
    let ok = draft(&app, &[ch], &"a".repeat(280));
    assert_eq!(fails(&app, "post.schedule", json!({ "id": ok, "how": "at", "date": "2026-12-30", "time": "10:00" })), "error.past");
    call(&app, "post.schedule", json!({ "id": ok, "how": "at", "date": "2027-01-05", "time": "09:00" }));
    assert_eq!(fails(&app, "post.save", json!({ "id": ok, "variants": [said(Some(ch), &"a".repeat(281))], "tags": [] })), "error.not_ready");
    call(&app, "post.posted", json!({ "id": long }));
    assert_eq!(when_of(&app, long), "2026-12-30 10:00", "what is up is up");
    call(&app, "post.save", json!({ "id": long, "variants": [said(Some(ch), "other")], "tags": [] }));
    assert!(card(&app, long)["text"].as_str().unwrap().starts_with("aaa"), "a posted text stays");
}

#[test]
fn marks_when_it_was_posted() {
    let app = seoul();
    let ch = channel(&app, "x", "a", json!([]));
    let a = at(&app, ch, "a", "2026-12-30", "11:00");
    assert_eq!(fails(&app, "post.posted", json!({ "id": a, "date": "2026-12-30", "time": "10:01" })), "error.future");
    clock("2026-12-30 12:00");
    assert_eq!(card(&app, a)["due"], true);
    call(&app, "post.posted", json!({ "id": a }));
    assert_eq!(when_of(&app, a), "2026-12-30 11:00");
    assert_eq!(fails(&app, "post.posted_at", json!({ "id": a, "date": "2026-12-31", "time": "10:00" })), "error.future");
    call(&app, "post.posted_at", json!({ "id": a, "date": "2026-12-29", "time": "10:00" }));
    assert_eq!(when_of(&app, a), "2026-12-29 10:00");
    call(&app, "post.unpost", json!({ "id": a }));
    assert_eq!((card(&app, a)["due"].clone(), when_of(&app, a)), (json!(true), "2026-12-30 11:00".into()));
    let twin = draft(&app, &[ch], "a");
    assert_eq!(card(&app, twin)["twin"], json!([ch]));
}

// ---------- weeks ----------

#[test]
fn counts_weeks_from_the_chosen_day() {
    let day = |s: &str| when::read_date(s).unwrap();
    assert_eq!(when::week_of(day("2027-01-02"), 0), day("2026-12-27"));
    assert_eq!(when::week_of(day("2027-01-03"), 0), day("2027-01-03"));
    assert_eq!(when::week_of(day("2027-01-03"), 1), day("2026-12-28"));
}

#[test]
fn counts_the_weeks_in_a_row() {
    let app = seoul();
    let streak = || call(&app, "state", json!({}))["streak"].clone();
    assert_eq!(streak(), Value::Null);
    let ch = channel(&app, "x", "a", json!([]));
    let posted = |date: &str| {
        let id = draft(&app, &[ch], date);
        call(&app, "post.posted", json!({ "id": id, "date": date, "time": "09:00" }));
        id
    };
    for d in ["2026-12-22", "2026-12-24", "2026-12-15", "2026-12-08", "2026-12-09", "2026-12-10"] {
        posted(d);
    }
    assert_eq!(streak(), json!({ "weeks": 3, "state": "risk" }));
    let a = at(&app, ch, "a", "2027-01-02", "09:00");
    assert_eq!(streak()["state"], "track");
    let this = posted("2026-12-28");
    assert_eq!(streak(), json!({ "weeks": 4, "state": "done" }));
    let c = &call(&app, "state", json!({}))["channels"][0];
    assert_eq!((&c["week"], &c["upcoming"]), (&json!({ "posted": 1, "scheduled": 1 }), &json!(1)));
    call(&app, "post.delete", json!({ "ids": [this, a] }));
    clock("2027-01-06 10:00");
    assert_eq!(streak(), json!({ "weeks": 0, "state": "risk" }), "last week had none");
}

#[test]
fn recommends_times() {
    let tips = |n: i64, taken: Value| call(&App::test("en"), "times.tips", json!({ "n": n, "taken": taken }))["schedule"].clone();
    let three = tips(3, json!([]));
    assert_eq!([&three[0], &three[2], &three[4]].map(|d| d["times"][0].clone()), ["09:00", "13:00", "17:00"]);
    assert_eq!(when::per_week(&when::read_schedule(&tips(0, json!([])))), 3);
    assert_eq!(when::per_week(&when::read_schedule(&tips(99, mwf(&["09:00", "08:15"])))), 24, "21 and the three that were there");
    let app = seoul();
    let ch = channel(&app, "x", "a", json!([{ "on": true, "times": ["07:10"] }]));
    assert_eq!(call(&app, "channel.fit", json!({ "id": ch }))["n"], 2);
    let s = call(&app, "state", json!({}))["channels"][0].clone();
    assert_eq!((&s["schedule"][0]["times"], &s["schedule"][2]["times"], &s["per_week"]), (&json!(["07:10", "09:00"]), &json!(["13:00"]), &json!(3)));
}

#[test]
fn shows_open_times_on_the_calendar() {
    let app = seoul();
    let slots = |from: &str, to: &str| {
        let all = call(&app, "slots", json!({ "from": from, "to": to }));
        all["slots"].as_array().unwrap().iter().map(|s| format!("{} {} {} {}", s["channel"], s["date"].as_str().unwrap(), s["time"].as_str().unwrap(), s["kind"].as_str().unwrap())).collect::<Vec<_>>()
    };
    let (a, b, c) = (channel(&app, "x", "a", json!([])), channel(&app, "x", "b", json!([])), channel(&app, "x", "c", json!([])));
    let of = |ch: i64, days: [&str; 3]| days.map(|d| format!("{ch} 2027-01-{d} tip"));
    let mut all = [of(a, ["04 09:00", "06 13:00", "08 17:00"]), of(b, ["05 09:00", "07 13:00", "09 17:00"]), of(c, ["06 09:00", "08 13:00", "10 17:00"])].concat();
    let mut shown = slots("2027-01-04", "2027-01-10");
    all.sort();
    shown.sort();
    assert_eq!(shown, all);
    at(&app, a, "a", "2027-01-09", "10:00");
    assert!(!slots("2027-01-04", "2027-01-10").iter().any(|s| s.starts_with(&format!("{a} "))), "a week with a post needs no tip");
    assert!(slots("2026-12-28", "2027-01-03").iter().all(|s| !s.contains("2026-12-30 09:00")), "what passed is not shown");
    let d = channel(&app, "x", "d", mwf(&["09:00", "17:00"]));
    assert_eq!(slots("2026-12-28", "2027-01-01"), [format!("{d} 2026-12-30 17:00 slot"), format!("{d} 2027-01-01 09:00 slot"), format!("{d} 2027-01-01 17:00 slot")], "four channels show no tips");
    call(&app, "channel.pause", json!({ "id": d, "on": true }));
    assert!(slots("2026-12-28", "2027-01-01").is_empty());
}

#[test]
fn starts_again_after_a_pause() {
    let app = seoul();
    let ch = channel(&app, "x", "a", mwf(&["09:00", "17:00"]));
    let (a, b) = (queue(&app, ch, "a"), queue(&app, ch, "b"));
    let fixed = at(&app, ch, "c", "2026-12-31", "10:00");
    call(&app, "channel.pause", json!({ "id": ch, "on": true }));
    clock("2027-01-02 10:00");
    call(&app, "channel.pause", json!({ "id": ch, "on": false }));
    assert_eq!([a, b].map(|i| when_of(&app, i)), ["2027-01-04 09:00", "2027-01-04 17:00"]);
    assert_eq!(card(&app, fixed)["due"], true);
}

// ---------- ideas, tags and the rest ----------

fn titles(app: &App, stage: Value) -> Vec<String> {
    let state = call(app, "state", json!({}));
    state["ideas"].as_array().unwrap().iter().filter(|i| i["stage_id"] == stage).map(|i| i["title"].as_str().unwrap().to_string()).collect()
}

#[test]
fn keeps_ideas_in_their_stages() {
    let app = seoul();
    let state = call(&app, "state", json!({}));
    let stages: Vec<Value> = state["stages"].as_array().unwrap().iter().map(|s| s["id"].clone()).collect();
    assert_eq!(state["stages"][0]["name"], "할 일");
    assert_eq!(stages.len(), 4);
    let new = |title: &str| call(&app, "idea.save", json!({ "title": title, "body": "", "stage_id": stages[0], "tags": [], "files": [] }))["id"].clone();
    let (a, _b) = (new("a"), new("b"));
    assert_eq!(fails(&app, "idea.save", json!({ "title": " ", "body": "\n" })), "error.nothing");
    assert_eq!(fails(&app, "idea.save", json!({ "title": "가".repeat(151) })), "error.too_long");
    assert_eq!(titles(&app, stages[0].clone()), ["b", "a"]);
    call(&app, "idea.duplicate", json!({ "id": a }));
    assert_eq!(titles(&app, stages[0].clone()), ["b", "a", "a"]);
    let undo = call(&app, "idea.move", json!({ "id": a, "stage_id": stages[1], "before": null }))["undo"].clone();
    assert_eq!(titles(&app, stages[1].clone()), ["a"]);
    assert_eq!(call(&app, "undo", json!({ "token": undo }))["changed"], false);
    assert_eq!(titles(&app, stages[0].clone()), ["b", "a", "a"]);
    let undo = call(&app, "idea.move", json!({ "id": a, "stage_id": null }))["undo"].clone();
    call(&app, "idea.save", json!({ "id": a, "title": "a2", "body": "", "stage_id": null }));
    assert_eq!(call(&app, "undo", json!({ "token": undo }))["changed"], true);
    assert_eq!(call(&app, "idea.save", json!({ "id": a, "rev": 1, "title": "x" })), json!({ "conflict": "changed" }));
    assert_eq!(call(&app, "stage.delete", json!({ "id": stages[0] }))["moved"], 2);
    assert_eq!(titles(&app, Value::Null), ["a2", "b", "a"]);
    assert_eq!(fails(&app, "stage.save", json!({ "name": "확인" })), "error.same_name");
    let made = call(&app, "ideas.add", json!({ "items": [{ "title": "1" }, { "title": "", "body": "2" }, { "title": "" }], "stage_id": stages[1] }));
    assert_eq!(titles(&app, stages[1].clone()), ["1", ""]);
    call(&app, "undo", json!({ "token": made["undo"] }));
    assert!(titles(&app, stages[1].clone()).is_empty());
    call(&app, "stage.move", json!({ "id": stages[1], "by": 1 }));
    assert_eq!(call(&app, "state", json!({}))["stages"][1]["id"], stages[1]);
}

#[test]
fn a_post_stays_when_its_idea_tag_or_channel_goes() {
    let app = seoul();
    let (x, y) = (channel(&app, "x", "a", json!([])), channel(&app, "x", "b", json!([])));
    let tag = call(&app, "tag.save", json!({ "name": "Recipe", "color": "pink" }))["id"].clone();
    assert_eq!(fails(&app, "tag.save", json!({ "name": "recipe" })), "error.same_name");
    let idea = call(&app, "idea.save", json!({ "title": "i", "body": "", "tags": [tag] }))["id"].clone();
    let both = call(&app, "post.save", json!({ "variants": [said(Some(x), "a"), said(Some(y), "b")], "tags": [tag], "idea_id": idea, "kept": true }))["id"].as_i64().unwrap();
    let only = draft(&app, &[x], "c");
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["ideas"][0]["posts"], &state["tags"][0]["used"]), (&json!([both]), &json!(2)));
    call(&app, "tag.delete", json!({ "id": tag }));
    call(&app, "idea.delete", json!({ "ids": [idea] }));
    assert_eq!((card(&app, both)["tags"].clone(), card(&app, both)["idea_id"].clone()), (json!([]), Value::Null));
    assert_eq!(call(&app, "channel.lost", json!({ "id": x }))["posts"], 1);
    call(&app, "channel.delete", json!({ "id": x }));
    assert_eq!((card(&app, both)["channels"].clone(), card(&app, both)["text"].clone()), (json!([y]), json!("b")));
    assert_eq!(fails(&app, "post.get", json!({ "id": only })), "error.gone");
    assert_eq!(call(&app, "channel.empty", json!({ "id": y, "what": "drafts" }))["n"], 1);
}

#[test]
fn keeps_small_things_within_their_limits() {
    let app = seoul();
    let id = call(&app, "hashtags.save", json!({ "name": "빵", "text": "#a ".repeat(30) }))["id"].clone();
    assert_eq!(fails(&app, "hashtags.save", json!({ "name": "빵", "text": "#a ".repeat(31) })), "error.hashtags_many");
    assert_eq!(fails(&app, "hashtags.save", json!({ "id": id, "rev": 9, "name": "빵", "text": "#a" })), "error.changed");
    call(&app, "template.save", json!({ "emoji": "🍞", "title": "", "body": "첫 줄\n둘째" }));
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["templates"][0]["title"], &state["hashtags"][0]["name"]), (&json!("첫 줄"), &json!("빵")));
    for n in 0..25 {
        call(&app, "view.save", json!({ "name": format!("v{n}"), "data": { "n": n } }));
    }
    assert_eq!(fails(&app, "view.save", json!({ "name": "one more", "data": {} })), "error.full");
}

#[test]
fn counts_only_real_changes() {
    let app = seoul();
    let rev = || call(&app, "rev", json!({}))["rev"].as_i64().unwrap();
    let before = rev();
    call(&app, "settings.set", json!({ "look": { "area": "plan" } }));
    assert_eq!((rev(), call(&app, "state", json!({}))["look"]["area"].clone()), (before, json!("plan")));
    let id = draft(&app, &[], "a");
    assert_eq!(rev(), before + 1);
    call(&app, "post.save", json!({ "id": id, "variants": [said(None, "a")], "tags": [], "kept": true }));
    assert_eq!(rev(), before + 1, "the same text again is no change");
}

// ---------- sample ----------

#[test]
fn the_sample_has_one_post_due_at_any_hour() {
    for time in ["00:00", "00:30", "03:00", "06:30", "09:00", "14:32", "19:00", "23:59"] {
        let app = seoul();
        clock(&format!("2026-12-30 {time}"));
        call(&app, "sample.load", json!({}));
        let state = call(&app, "state", json!({}));
        let posts = state["posts"].as_array().unwrap();
        let n = |f: &dyn Fn(&&Value) -> bool| posts.iter().filter(f).count();
        assert_eq!(n(&|p| p["due"] == true), 1, "{time}");
        assert_eq!(n(&|p| p["overdue"] == true), 1, "{time}");
        assert_eq!(n(&|p| p["status"] == "draft" && p["at"].is_null()), 3, "{time}");
        assert!(posts.iter().all(|p| p["status"] != "posted" || p["at"].as_i64().unwrap() <= when::now()), "{time}");
        assert_eq!(n(&|p| p["status"] == "scheduled" && p["problem"] == true), 0, "{time}");
        assert_eq!((state["channels"].as_array().unwrap().len(), state["ideas"].as_array().unwrap().len(), &state["sample"], &state["started"]), (3, 9, &json!(true), &json!(true)));
        assert!(posts.iter().all(|p| !p["text"].as_str().unwrap().contains("sample.")), "{time}");
    }
}

#[test]
fn clearing_the_sample_keeps_what_the_person_wrote() {
    let app = seoul();
    let own = channel(&app, "x", "mine", json!([]));
    call(&app, "sample.load", json!({}));
    call(&app, "sample.load", json!({}));
    let state = call(&app, "state", json!({}));
    assert_eq!(state["channels"].as_array().unwrap().len(), 4);
    let sample = state["channels"].as_array().unwrap().iter().find(|c| c["service"] == "threads").unwrap()["id"].as_i64().unwrap();
    let mine = at(&app, sample, "mine", "2027-01-05", "10:00");
    call(&app, "sample.clear", json!({}));
    let state = call(&app, "state", json!({}));
    let names: Vec<i64> = state["channels"].as_array().unwrap().iter().map(|c| c["id"].as_i64().unwrap()).collect();
    assert_eq!((names, &state["sample"]), (vec![own, sample], &json!(false)));
    assert_eq!((state["posts"].as_array().unwrap().len(), card(&app, mine)["status"].clone()), (1, json!("scheduled")));
    assert!(state["ideas"].as_array().unwrap().is_empty() && state["tags"].as_array().unwrap().is_empty());
    assert_eq!(std::fs::read_dir(app.env().data.join("files")).unwrap().count(), 0);
}

// ---------- the app ----------

#[test]
fn reads_the_variables_of_either_app() {
    for prefix in ["TTING_TASK_MANAGER_", "TTING_OS_"] {
        let read = |key: &str| (key == format!("{prefix}PLUGIN_DB")).then(|| prefix.into());
        assert_eq!(find_app_env("PLUGIN_DB", read).as_deref(), Some(prefix));
    }
    let empty_first = |key: &str| Some(if key.starts_with("TTING_OS_") { "os" } else { "" }.to_string());
    assert_eq!(find_app_env("PLUGIN_DB", empty_first).as_deref(), Some("os"));
    assert_eq!(find_app_env("PLUGIN_DB", |_| None), None);
}
