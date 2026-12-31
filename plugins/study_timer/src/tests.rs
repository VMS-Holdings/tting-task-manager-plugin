use crate::app::App;
use crate::clock::{self, HOUR, MINUTE};
use crate::mcp::Server;
use crate::rpc::lock;
use crate::{LANGS, db, find_app_env, stats, tools};
use chrono::{LocalResult, NaiveDate};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A Wednesday.
const NOW: &str = "2026-12-30T10:00";

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).unwrap_err().1
}

fn state(app: &App) -> Value {
    call(app, "state", json!({}))
}

/// Puts `answer` in place of the app's model.
fn answers(app: &App, answer: Value) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer }))));
}

fn subject(app: &App, name: &str, goal: Option<i64>) -> i64 {
    call(app, "subject.save", json!({ "name": name, "goal_min": goal }))["subject"]["id"].as_i64().unwrap()
}

/// Adds an entry of `minutes` and gives what the screen got.
fn entry(app: &App, subject: Option<i64>, date: &str, from: &str, minutes: i64) -> Value {
    call(app, "entry.save", json!({ "date": date, "from": from, "secs": minutes * MINUTE, "subject_id": subject, "memo": "" }))
}

fn len(v: &Value) -> usize {
    v.as_array().unwrap().len()
}

fn show(app: &App, secs: &Value) -> String {
    app.ctx().dur(secs.as_i64().unwrap())
}

/// Name, time and percent of each line of the table.
fn table(app: &App, v: &Value) -> Vec<String> {
    v["subjects"].as_array().unwrap().iter().map(|x| format!("{} {} {}%", x["name"].as_str().unwrap_or("-"), show(app, &x["secs"]), x["percent"])).collect()
}

/// `date from~to` of an entry or a row.
fn span(v: &Value) -> String {
    format!("{} {}~{}", v["date"].as_str().unwrap(), v["from"].as_str().unwrap(), v["to"].as_str().unwrap_or("?"))
}

// ---- days and lengths

#[test]
fn reads_lengths_as_people_type_them() {
    let min = |n: i64| Some(n * MINUTE);
    let good = [
        ("45", min(45)), ("1:30", min(90)), ("1:30:20", Some(5420)), ("2h", min(120)), ("1.5시간", min(90)), ("1시간 20분", min(80)), ("90", min(90)),
        ("1h 20m", min(80)), ("1 hour 5 minutes", min(65)), ("1,5 h", min(90)), ("1h30", min(90)), ("1 heure 5 minutes", min(65)), ("2 horas", min(120)), ("40 minutos", min(40)),
        ("30 segundos", Some(30)), ("1時間20分", min(80)), ("1小时20分钟", min(80)), ("1小時5分鐘", min(65)), ("４５", min(45)), ("１：３０", min(90)), ("12초", Some(12)), ("3 hrs", min(180)),
    ];
    for (text, secs) in good {
        assert_eq!(clock::read_length(text), secs, "{text}");
    }
    for text in ["1:75", "0", "", "0분", "1.5", "1.5분", "30분 1시간", "1h 1h", "공부", "3 math", "1:2:3:4", "-5", "99999999999", "1시간 90분"] {
        assert_eq!(clock::read_length(text), None, "{text}");
    }
}

#[test]
fn shows_lengths_that_can_be_typed_back() {
    let app = App::test("ko", NOW);
    for (secs, text) in [(5400, "1시간 30분"), (1840, "30분"), (12, "12초"), (3680, "1시간 1분"), (7200, "2시간"), (3605, "1시간"), (-5, "0초")] {
        assert_eq!(app.ctx().dur(secs), text);
    }
    for lang in LANGS {
        let ctx = App::test(lang, NOW).ctx();
        for secs in [12, 45 * MINUTE, 2 * HOUR, 80 * MINUTE] {
            assert_eq!(clock::read_length(&ctx.dur(secs)), Some(secs), "{lang}: {}", ctx.dur(secs));
        }
    }
}

#[test]
fn settles_times_that_a_clock_change_skips_or_repeats() {
    let time = |h, m| NaiveDate::from_ymd_opt(2026, 3, 29).unwrap().and_hms_opt(h, m, 0).unwrap();
    let plain = |t: chrono::NaiveDateTime| t.and_utc().timestamp();
    let skips = |t: chrono::NaiveDateTime| if t >= time(2, 0) && t < time(3, 0) { LocalResult::None } else { LocalResult::Single(plain(t)) };
    assert_eq!(clock::settle(time(2, 10), skips), plain(time(3, 0)));
    assert_eq!(clock::settle(time(1, 59), skips), plain(time(1, 59)));
    assert_eq!(clock::settle(time(2, 30), |t| LocalResult::Ambiguous(plain(t), plain(t) + HOUR)), plain(time(2, 30)));
    assert_eq!(clock::settle(time(2, 30), |t| LocalResult::Ambiguous(plain(t) + HOUR, plain(t))), plain(time(2, 30)));
    assert_eq!(clock::settle(time(2, 30), |_| LocalResult::None), plain(time(2, 30)));
}

#[test]
fn adds_up_days_and_overlaps() {
    let app = App::test("ko", NOW);
    entry(&app, None, "2026-12-29", "06:00", 90);
    assert_eq!(entry(&app, None, "2026-12-29", "07:00", 30)["overlap"], 30 * MINUTE);
    let day = |app: &App| (state(app)["days"][0]["secs"].clone(), state(app)["days"][0]["overlap"].clone());
    assert_eq!(day(&app), (json!(120 * MINUTE), json!(30 * MINUTE)));
    assert_eq!(entry(&app, None, "2026-12-29", "07:30", 30)["overlap"], 0);
    assert_eq!(day(&app), (json!(150 * MINUTE), json!(30 * MINUTE)));

    let app = App::test("ko", NOW);
    let late = entry(&app, None, "2026-12-28", "23:30", 60)["entry"].clone();
    assert_eq!((span(&late).as_str(), &late["next_day"]), ("2026-12-28 23:30~00:30", &json!(true)));
    let v = call(&app, "stats", json!({ "period": "week" }));
    assert_eq!((&v["bars"][0]["secs"], &v["bars"][1]["secs"]), (&json!(HOUR), &json!(0)));
}

#[test]
fn drops_seconds_only_when_shown() {
    let app = App::test("ko", NOW);
    for from in ["06:00", "07:00"] {
        let v = call(&app, "entry.save", json!({ "date": "2026-12-30", "from": from, "secs": 1840 }));
        assert_eq!(show(&app, &v["entry"]["secs"]), "30분");
    }
    assert_eq!(show(&app, &state(&app)["sums"]["today"]), "1시간 1분");
}

// ---- the timer

#[test]
fn measures_one_subject_at_a_time() {
    let app = App::test("ko", NOW);
    let (math, english) = (subject(&app, "수학", None), subject(&app, "영어", None));
    let first = call(&app, "timer.start", json!({ "subject_id": math, "memo": " 문제집\n2단원 " }));
    assert_eq!((&first["entry"]["memo"], &first["stopped"], &first["same"]), (&json!("문제집 2단원"), &Value::Null, &json!(false)));
    app.set_now("2026-12-30T10:32");
    let rev = state(&app)["rev"].clone();
    let again = call(&app, "timer.start", json!({ "subject_id": math, "memo": "다른 것" }));
    assert_eq!((&again["same"], &again["entry"]["memo"], &state(&app)["rev"]), (&json!(true), &json!("문제집 2단원"), &rev));
    let next = call(&app, "timer.start", json!({ "subject_id": english }));
    assert_eq!((&next["stopped"]["name"], &next["stopped"]["secs"]), (&json!("수학"), &json!(32 * MINUTE)));
    app.set_now("2026-12-30T11:00");
    let on = call(&app, "timer.continue", json!({ "id": next["stopped"]["id"] }));
    assert_eq!((&on["entry"]["name"], &on["entry"]["memo"], &on["stopped"]["name"]), (&json!("수학"), &json!("문제집 2단원"), &json!("영어")));
    call(&app, "timer.stop", json!({}));
    assert_eq!(state(&app)["running"], Value::Null);
    assert_eq!(fails(&app, "timer.stop", json!({})), "error.not_running");
    assert_eq!(fails(&app, "timer.start", json!({ "subject_id": 99 })), "error.gone");
}

#[test]
fn counts_the_running_time_only_on_the_timer() {
    let app = App::test("ko", NOW);
    entry(&app, None, "2026-12-30", "05:00", 180);
    call(&app, "timer.start", json!({}));
    app.set_now("2026-12-30T10:30");
    let s = state(&app);
    assert_eq!((&s["sums"]["today"], &s["running"]["secs"], &s["running"]["in_today"], &s["running"]["in_week"]), (&json!(3 * HOUR), &json!(1800), &json!(true), &json!(true)));
    let v = call(&app, "stats", json!({ "period": "today" }));
    assert_eq!((&v["total"], &v["running"]), (&json!(3 * HOUR), &json!(1800)));
    let said = tools::call(&app, "study_timer_status", &json!({}), None, false).unwrap();
    assert_eq!(said["result"]["today"], json!({ "minutes": 210, "time": "3시간 30분" }));
}

#[test]
fn discards_and_takes_it_back() {
    let app = App::test("ko", NOW);
    call(&app, "timer.start", json!({ "memo": "a" }));
    let start = state(&app)["running"]["start"].clone();
    app.set_now("2026-12-30T10:05");
    let removed = call(&app, "timer.discard", json!({}))["removed"].clone();
    assert_eq!((&state(&app)["running"], len(&state(&app)["days"])), (&Value::Null, 0));
    call(&app, "timer.start", json!({}));
    assert_eq!(fails(&app, "entries.restore", json!({ "removed": removed })), "error.other_running");
    call(&app, "timer.discard", json!({}));
    call(&app, "entries.restore", json!({ "removed": removed }));
    assert_eq!((&state(&app)["running"]["start"], &state(&app)["running"]["memo"]), (&start, &json!("a")));
}

#[test]
fn asks_after_four_hours_and_wants_an_end_after_a_day() {
    let app = App::test("ko", NOW);
    let math = subject(&app, "수학", None);
    let start = call(&app, "timer.start", json!({ "subject_id": math }))["entry"]["start"].as_i64().unwrap();
    assert_eq!(state(&app)["running"]["ask_at"], start + 4 * HOUR);
    app.set_now("2026-12-30T15:00");
    call(&app, "timer.keep", json!({}));
    assert_eq!(state(&app)["running"]["ask_at"], start + 9 * HOUR);
    app.set_now("2026-12-31T10:01");
    assert_eq!(state(&app)["running"]["over_day"], true);
    assert_eq!(fails(&app, "timer.stop", json!({})), "error.need_end");
    assert_eq!(fails(&app, "timer.start", json!({})), "error.need_end");
    assert_eq!(call(&app, "timer.start", json!({ "subject_id": math }))["same"], true);
    for (args, field, key) in [
        (json!({ "date": "2026-12-30", "time": "10:00" }), "time", "bad.zero"),
        (json!({ "date": "2026-12-31", "time": "10:30" }), "time", "bad.future"),
        (json!({ "date": "2026-12-31", "time": "10:01" }), "time", "bad.too_long"),
        (json!({ "date": "", "time": "x" }), "time", "bad.time"),
        (json!({ "date": "12/30", "time": "11:00" }), "date", "bad.date"),
    ] {
        assert_eq!(call(&app, "timer.stop", args)["wrong"], json!([{ "field": field, "key": key }]));
    }
    assert_eq!(span(&call(&app, "timer.stop", json!({ "time": "11:00" }))["entry"]), "2026-12-30 10:00~11:00");
}

#[test]
fn corrects_what_runs() {
    let app = App::test("ko", NOW);
    let math = subject(&app, "수학", None);
    call(&app, "timer.start", json!({}));
    let v = call(&app, "timer.update", json!({ "subject_id": math, "memo": "b", "time": "09:20" }));
    assert_eq!((&v["entry"]["name"], &v["entry"]["from"], &v["entry"]["memo"]), (&json!("수학"), &json!("09:20"), &json!("b")));
    assert_eq!(call(&app, "timer.update", json!({ "time": "10:01" }))["wrong"][0]["key"], "bad.start_future");
    assert_eq!(call(&app, "timer.update", json!({ "date": "2026-12-29", "time": "09:59" }))["wrong"][0]["key"], "bad.start_far");
    assert_eq!(call(&app, "timer.update", json!({ "subject_id": null }))["entry"]["name"], Value::Null);
    assert_eq!(state(&app)["running"]["from"], "09:20");
}

#[test]
fn records_a_second_when_the_clock_was_set_back() {
    let app = App::test("ko", NOW);
    call(&app, "timer.start", json!({}));
    assert_eq!(call(&app, "timer.stop", json!({}))["entry"]["secs"], 1);
    call(&app, "timer.start", json!({}));
    app.set_now("2026-12-30T09:00");
    assert_eq!(state(&app)["running"]["secs"], 0);
    assert_eq!(call(&app, "timer.stop", json!({}))["entry"]["secs"], 1);
}

// ---- entries by hand

#[test]
fn starts_a_form_where_the_last_entry_ended() {
    let app = App::test("ko", NOW);
    let fresh = |date: &str| span(&call(&app, "entry.defaults", json!({ "date": date })));
    assert_eq!((fresh("2026-12-30"), fresh("2026-12-28")), ("2026-12-30 09:00~10:00".into(), "2026-12-28 09:00~10:00".into()));
    entry(&app, None, "2026-12-30", "09:20", 25);
    entry(&app, None, "2026-12-28", "19:00", 30);
    entry(&app, None, "2026-12-27", "23:30", 60);
    assert_eq!((fresh("2026-12-30"), fresh("2026-12-28")), ("2026-12-30 09:45~10:00".into(), "2026-12-28 19:30~20:30".into()));
    assert_eq!(fresh("2026-12-27"), "2026-12-27 09:00~10:00");
    entry(&app, None, "2026-12-30", "09:45", 15);
    assert_eq!(fresh("2026-12-30"), "2026-12-30 09:00~10:00");
    app.set_now("2026-12-31T00:20");
    assert_eq!(span(&call(&app, "entry.defaults", json!({}))), "2026-12-30 23:20~00:20");
}

#[test]
fn moves_the_other_boxes_of_a_form() {
    let app = App::test("ko", NOW);
    let math = subject(&app, "수학", None);
    entry(&app, Some(math), "2026-12-29", "19:00", 90);
    let form = |from: &str, to: &str, length: &str, changed: &str| {
        call(&app, "entry.check", json!({ "date": "2026-12-29", "from": from, "to": to, "length": length, "secs": 3600, "changed": changed }))
    };
    assert_eq!(span(&form("21:00", "11:00", "1시간", "from")), "2026-12-29 21:00~22:00");
    let v = form("20:00", "20:40", "1시간", "to");
    assert_eq!((&v["secs"], &v["length"]), (&json!(2400), &json!("40분")));
    assert_eq!(v["overlaps"], json!([{ "name": "수학", "from": "19:00", "to": "20:30", "secs": 1800 }]));
    let v = form("23:30", "00:30", "", "to");
    assert_eq!((&v["secs"], &v["next_day"]), (&json!(3600), &json!(true)));
    let v = form("08:00", "09:00", "1:30", "length");
    assert_eq!((v["to"].as_str(), v["length"].as_str()), (Some("09:30"), Some("1:30")));
    let v = form("08:00", "09:00", "1:75", "length");
    assert_eq!((&v["wrong"], &v["length"]), (&json!([{ "field": "length", "key": "bad.length" }]), &json!("1:75")));
    assert_eq!(form("08:00", "08:00", "", "to")["wrong"][0]["key"], "bad.zero");
    assert_eq!(form("08:00", "x", "", "to")["wrong"][0], json!({ "field": "to", "key": "bad.time" }));
}

#[test]
fn refuses_what_cannot_have_happened() {
    let app = App::test("ko", NOW);
    let bad = |date: &str, from: &str, secs: Value| call(&app, "entry.save", json!({ "date": date, "from": from, "secs": secs }))["wrong"][0].clone();
    assert_eq!(bad("2026-12-30", "09:30", json!(3600)), json!({ "field": "to", "key": "bad.future" }));
    assert_eq!(bad("2026-12-30", "11:00", json!(60)), json!({ "field": "from", "key": "bad.future" }));
    assert_eq!(bad("2026-12-31", "09:00", json!(60)), json!({ "field": "date", "key": "bad.future" }));
    assert_eq!(bad("2026-12-28", "09:00", json!(86_401)), json!({ "field": "length", "key": "bad.too_long" }));
    assert_eq!(bad("2026-12-28", "09:00", json!(0)), json!({ "field": "length", "key": "bad.zero" }));
    assert_eq!(bad("2026-12-28", "09:00", Value::Null), json!({ "field": "length", "key": "bad.no_length" }));
    assert_eq!(bad("2026-02-30", "09:00", json!(60)), json!({ "field": "date", "key": "bad.date" }));
    assert_eq!(entry(&app, None, "2026-12-28", "09:00", 1440)["entry"]["secs"], 86_400);
}

#[test]
fn keeps_the_seconds_of_an_entry_that_did_not_move() {
    let app = App::test("ko", NOW);
    let start = clock::at(NaiveDate::from_ymd_opt(2026, 12, 29).unwrap(), 540) + 40;
    app.write(|c| crate::entries::add(c, None, "", (start, Some(start + 1510)), "timer", false, "").map(Value::from)).unwrap();
    let e = state(&app)["days"][0]["groups"][0]["entries"][0].clone();
    let save = |from: &str, secs: i64| call(&app, "entry.save", json!({ "id": e["id"], "date": "2026-12-29", "from": from, "secs": secs, "memo": "m" }))["entry"].clone();
    let v = save("09:00", 1510);
    assert_eq!((&v["start"], &v["secs"], &v["memo"], &v["how"]), (&json!(start), &json!(1510), &json!("m"), &json!("timer")));
    assert_eq!(save("09:10", 1510)["start"], start - 40 + 600);
}

#[test]
fn lists_groups_deletes_and_restores() {
    let app = App::test("ko", NOW);
    let math = subject(&app, "수학", None);
    for (day, from) in [("2026-12-29", "09:00"), ("2026-12-29", "11:00"), ("2026-12-28", "09:00"), ("2026-12-27", "09:00")] {
        entry(&app, Some(math), day, from, 30);
    }
    entry(&app, None, "2026-12-29", "10:00", 10);
    let day = state(&app)["days"][0].clone();
    assert_eq!((len(&day["groups"]), &day["groups"][0]["secs"], len(&day["groups"][0]["entries"])), (2, &json!(3600), 2));
    assert_eq!(day["groups"][0]["entries"][0]["from"], "11:00");
    let two = call(&app, "state", json!({ "days": 2 }));
    assert_eq!((len(&two["days"]), &two["more"], &state(&app)["more"]), (2, &json!(true), &json!(false)));
    let found = call(&app, "entries.list", json!({ "from": "2026-12-28", "subjects": [math], "limit": 1 }));
    assert_eq!((len(&found["entries"]), &found["count"], &found["secs"]), (1, &json!(3), &json!(5400)));
    assert_eq!(call(&app, "entries.list", json!({ "subjects": [0] }))["count"], 1);
    let ids: Vec<Value> = day["groups"][0]["entries"].as_array().unwrap().iter().map(|e| e["id"].clone()).collect();
    let removed = call(&app, "entries.delete", json!({ "ids": ids }))["removed"].clone();
    assert_eq!(state(&app)["sums"]["week"], 40 * MINUTE);
    assert_eq!(call(&app, "entries.restore", json!({ "removed": removed }))["n"], 2);
    assert_eq!(state(&app)["days"][0], day);
}

// ---- subjects

#[test]
fn keeps_one_subject_for_each_name() {
    let app = App::test("ko", NOW);
    let id = subject(&app, "한국사", Some(180));
    let save = |args: Value| call(&app, "subject.save", args);
    assert_eq!(save(json!({ "name": "한국 사" }))["wrong"], json!([{ "field": "name", "key": "bad.name_taken" }]));
    call(&app, "subject.archive", json!({ "id": id, "on": true }));
    assert_eq!(save(json!({ "name": " 한국 사 " }))["archived"], json!({ "id": id, "name": "한국사" }));
    assert_eq!(call(&app, "subject.archive", json!({ "id": id, "on": false }))["subject"]["archived"], false);
    assert_eq!(save(json!({ "name": " " }))["wrong"][0]["key"], "bad.name");
    assert_eq!(save(json!({ "name": "가".repeat(41) }))["wrong"][0]["key"], "bad.name_long");
    for goal in [json!(0), json!(6001), json!("x")] {
        assert_eq!(save(json!({ "name": "a", "goal_min": goal }))["wrong"][0], json!({ "field": "goal", "key": "bad.goal" }));
    }
    assert_eq!(save(json!({ "id": id, "name": "역사" }))["subject"]["goal_min"], 180);
    assert_eq!(save(json!({ "id": id, "goal_min": null }))["subject"]["goal_min"], Value::Null);
    let colors: Vec<Value> = (0..8).map(|n| save(json!({ "name": format!("s{n}") }))["subject"]["color"].clone()).collect();
    assert_eq!(colors, [1, 2, 3, 4, 5, 6, 7, 0].map(Value::from));
}

#[test]
fn deletes_a_subject_with_or_without_its_entries() {
    let app = App::test("ko", NOW);
    for with in [false, true] {
        let id = subject(&app, "수학", None);
        entry(&app, Some(id), "2026-12-29", "09:00", 30);
        call(&app, "timer.start", json!({ "subject_id": id }));
        assert_eq!(call(&app, "subject.delete", json!({ "id": id, "with_entries": with }))["entries"], 1);
        let s = state(&app);
        assert_eq!((s["running"].is_null(), len(&s["subjects"]), &s["sums"]["week"]), (with, 0, &json!(1800)));
        assert_eq!(s["days"][0]["groups"][0]["name"], Value::Null);
        if !with {
            call(&app, "timer.discard", json!({}));
        }
    }
}

// ---- what a period adds up to

#[test]
fn averages_over_every_day_that_has_come() {
    let app = App::test("ko", "2026-12-29T22:00");
    entry(&app, None, "2026-12-28", "09:00", 60);
    entry(&app, None, "2026-12-29", "09:00", 120);
    let v = call(&app, "stats", json!({ "period": "week" }));
    assert_eq!((show(&app, &v["average"]), &v["of"], &v["studied"], len(&v["bars"])), ("1시간 30분".into(), &json!(2), &json!(2), 7));
    let v = call(&app, "stats", json!({ "period": "last_week" }));
    assert_eq!((&v["of"], &v["average"], &v["any"], &v["review_can"]), (&json!(0), &json!(0), &json!(false), &json!("none")));
}

#[test]
fn shares_a_hundred_percent() {
    assert_eq!(stats::percents(&[150, 30]), [83, 17]);
    assert_eq!(stats::percents(&[60, 60, 60]), [34, 33, 33]);
    assert_eq!(stats::percents(&[1000, 1]), [100, 0]);
    assert_eq!(stats::percents(&[0, 0]), [0, 0]);
    let app = App::test("ko", NOW);
    let (a, b) = (subject(&app, "a", None), subject(&app, "b", None));
    entry(&app, Some(a), "2026-12-28", "00:00", 1000);
    entry(&app, Some(b), "2026-12-29", "09:00", 1);
    let v = call(&app, "stats", json!({}));
    assert_eq!((&v["subjects"][1]["percent"], &v["subjects"][1]["under_one"], &v["subjects"][0]["under_one"]), (&json!(0), &json!(true), &json!(false)));
}

#[test]
fn walks_through_periods() {
    let app = App::test("ko", NOW);
    entry(&app, None, "2026-12-01", "09:00", 60);
    let v = |args: Value| {
        let v = call(&app, "stats", args);
        format!("{}~{} {} {}", v["from"].as_str().unwrap(), v["to"].as_str().unwrap(), v["unit"].as_str().unwrap_or("-"), v["can_next"])
    };
    assert_eq!(v(json!({ "period": "today" })), "2026-12-30~2026-12-30 - false");
    assert_eq!(v(json!({ "period": "last7", "offset": -1 })), "2026-12-17~2026-12-23 day true");
    assert_eq!(v(json!({ "period": "week" })), "2026-12-28~2027-01-03 day false");
    assert_eq!(v(json!({ "period": "last_week" })), "2026-12-21~2026-12-27 day false");
    assert_eq!(v(json!({ "period": "month", "offset": -10 })), "2026-02-01~2026-02-28 day true");
    assert_eq!(v(json!({ "period": "custom", "from": "2026-11-05", "to": "2026-12-30" })), "2026-11-05~2026-12-30 week false");
    let long = call(&app, "stats", json!({ "period": "custom", "from": "2026-11-05", "to": "2026-12-30" }));
    assert_eq!((&long["bars"][0]["to"], &long["bars"][4]["secs"], &long["review_can"]), (&json!("2026-11-08"), &json!(3600), &json!("too_long")));
    let bad = |from: &str, to: &str| call(&app, "stats", json!({ "period": "custom", "from": from, "to": to }))["wrong"][0]["key"].clone();
    assert_eq!((bad("2026-12-02", "2026-12-01"), bad("2025-01-01", "2026-12-01"), bad("", "2026-12-01")), (json!("bad.range"), json!("bad.range_long"), json!("bad.date")));
    app.handle("config_changed", &json!({ "config": { "week_start": "sunday" } })).unwrap();
    assert_eq!(v(json!({ "period": "week" })), "2026-12-27~2027-01-02 day false");
}

#[test]
fn suggests_rested_subjects_after_the_goals() {
    let app = App::test("ko", NOW);
    let (goal, old, new) = (subject(&app, "목표", Some(200)), subject(&app, "오래", None), subject(&app, "최근", None));
    subject(&app, "처음", None);
    entry(&app, Some(goal), "2026-12-29", "09:00", 60);
    entry(&app, Some(old), "2026-12-25", "09:00", 60);
    entry(&app, Some(new), "2026-12-27", "09:00", 60);
    let next = call(&app, "stats", json!({ "period": "today" }))["next"].clone();
    assert_eq!(next, json!([
        { "subject_id": goal, "name": "목표", "color": 0, "what": "이어서 공부하기", "minutes": 60, "why": "한 주 목표까지 2시간 20분 남았어요" },
        { "subject_id": old, "name": "오래", "color": 1, "what": "이어서 공부하기", "minutes": 30, "why": "5일 동안 쉬었어요" },
    ]));
}

// ---- the example

fn sample(now: &str) -> Arc<App> {
    let app = App::test("ko", now);
    assert_eq!(call(&app, "sample.add", json!({}))["added"], true);
    app
}

#[test]
fn fills_in_the_example_with_its_known_sums() {
    let app = sample(NOW);
    assert_eq!(call(&app, "sample.add", json!({}))["added"], false);
    assert_eq!(state(&app)["sample"], json!({ "subjects": 4, "entries": 19, "mine": 0, "hint": true }));
    let v = call(&app, "stats", json!({ "period": "last7" }));
    assert_eq!((show(&app, &v["total"]), show(&app, &v["average"]), &v["studied"], &v["of"]), ("10시간 55분".into(), "1시간 33분".into(), &json!(7), &json!(7)));
    assert_eq!(table(&app, &v), ["수학 5시간 45분 53%", "영어 2시간 40분 24%", "과학 1시간 50분 17%", "한국사 40분 6%"]);
    let goals: Vec<i64> = v["subjects"].as_array().unwrap().iter().map(|x| x["goal"]["percent"].as_i64().unwrap()).collect();
    assert_eq!(goals, [95, 66, 91, 22]);
    assert_eq!(v["subjects"][0]["goal"], json!({ "min": 360, "percent": 95, "left": 900, "done": false, "past": false }));
    let next: Vec<String> = v["next"].as_array().unwrap().iter().map(|n| format!("{} {}", n["name"].as_str().unwrap(), n["minutes"])).collect();
    assert_eq!(next, ["한국사 60", "영어 60", "수학 15"]);
    let v = call(&app, "stats", json!({ "period": "week" }));
    assert_eq!((show(&app, &v["total"]), show(&app, &v["average"]), &v["studied"], &v["of"]), ("4시간 25분".into(), "1시간 28분".into(), &json!(3), &json!(3)));
    assert_eq!(table(&app, &v), ["수학 2시간 40분 60%", "영어 1시간 5분 25%", "한국사 40분 15%", "과학 0초 0%"]);
    let twice = state(&app)["days"][4]["groups"][0].clone();
    assert_eq!((len(&twice["entries"]), show(&app, &twice["secs"])), (2, "1시간 35분".into()));
    assert_eq!(call(&app, "stats", json!({ "period": "week", "subjects": [0] }))["total"], 0);
    assert_eq!(state(&sample("2026-12-30T00:59"))["sample"]["entries"], 18);
}

#[test]
fn clears_the_example_and_keeps_what_is_the_persons() {
    let app = sample(NOW);
    let math = state(&app)["subjects"].as_array().unwrap().iter().find(|x| x["name"] == "수학").unwrap()["id"].as_i64();
    let mine = subject(&app, "물리", None);
    entry(&app, math, "2026-12-29", "08:00", 10);
    entry(&app, Some(mine), "2026-12-29", "08:10", 10);
    entry(&app, None, "2026-12-29", "08:20", 10);
    call(&app, "timer.start", json!({ "subject_id": math }));
    call(&app, "draft.text", json!({ "text": "x" }));
    assert_eq!(call(&app, "sample.remove", json!({})), json!({ "subjects": 3, "entries": 19, "mine": 2 }));
    let s = state(&app);
    assert_eq!((len(&s["subjects"]), &s["sums"]["week"], &s["running"]["subject_id"], &s["draft"]["text"]), (2, &json!(1800), &json!(math), &json!("x")));
    assert_eq!(s["sample"], json!({ "subjects": 0, "entries": 0, "mine": 0, "hint": false }));
    assert!(s["subjects"].as_array().unwrap().iter().all(|x| x["sample"] == false));
    assert_eq!(call(&app, "timer.stop", json!({}))["error"], Value::Null);
}

#[test]
fn clears_the_example_text_with_the_example() {
    let app = sample(NOW);
    let text = app.ctx().t("sample.text", &[]);
    call(&app, "draft.text", json!({ "text": text }));
    assert_eq!(call(&app, "sample.remove", json!({})), json!({ "subjects": 4, "entries": 19, "mine": 0 }));
    assert_eq!((&state(&app)["empty"], &state(&app)["draft"]["text"]), (&json!(true), &json!("")));
}

// ---- writing as text

/// An item of the model: `half` is for both times.
fn said(quote: &str, subject: &str, start: &str, end: &str, half: &str) -> Value {
    json!({ "quote": quote, "subject": subject, "memo": "", "days_ago": null, "weekday": "", "month": null, "day_of_month": null, "start": start, "start_half": half, "end": end, "end_half": half,
        "minutes": null, "rest_minutes": null, "follows": false })
}

fn with(mut item: Value, more: Value) -> Value {
    for (k, v) in more.as_object().unwrap() {
        item[k] = v.clone();
    }
    item
}

/// Reads the text "공부" as these items.
fn draft_of(app: &App, items: Vec<Value>) -> Value {
    answers(app, json!({ "items": items }));
    call(app, "draft.read", json!({ "text": "공부", "replace": true }));
    state(app)["draft"].clone()
}

fn keys(row: &Value) -> Vec<&str> {
    row["checks"].as_array().unwrap().iter().map(|c| c["key"].as_str().unwrap()).collect()
}

/// What a good model says about the example text.
fn sample_items() -> Value {
    let yesterday = |v: Value, memo: &str| with(v, json!({ "days_ago": 1, "memo": memo }));
    json!({ "items": [
        yesterday(said("어제 저녁 7시부터 8시 20분까지 수학 문제집 3단원을 풀었어", "수학", "7:00", "8:20", "pm"), "문제집 3단원"),
        with(yesterday(said("이어서 영어 단어를 40분 외웠고", "영어", "", "", "unknown"), "단어"), json!({ "minutes": 40, "follows": true })),
        yesterday(said("밤 9시 반부터 10시 15분까지는 한국사 2장을 읽었어", "한국사", "9:30", "10:15", "pm"), "2장 읽기"),
    ] })
}

#[test]
fn turns_the_example_text_into_entries_and_back() {
    let app = sample(NOW);
    let text = app.ctx().t("sample.text", &[]);
    answers(&app, sample_items());
    assert_eq!(call(&app, "draft.read", json!({ "text": text })), json!({ "started": true }));
    let d = state(&app)["draft"].clone();
    assert_eq!((&d["state"], &d["by"], &d["on"], &d["secs"], &d["text"]), (&json!("ready"), &json!("model"), &json!(3), &json!(165 * MINUTE), &json!(text)));
    let rows: Vec<String> = d["rows"].as_array().unwrap().iter().map(|r| format!("{} {} {} {:?}", span(r), r["subject"].as_str().unwrap(), r["overlap"], keys(r))).collect();
    assert_eq!(rows, ["2026-12-29 19:00~20:20 수학 0 []", "2026-12-29 20:20~21:00 영어 0 [\"check.joined\"]", "2026-12-29 21:30~22:15 한국사 0 []"]);
    assert_eq!(state(&app)["sums"]["week"], 265 * MINUTE);

    let done = call(&app, "draft.apply", json!({}));
    assert_eq!((&done["n"], &done["secs"]), (&json!(3), &json!(165 * MINUTE)));
    let v = call(&app, "stats", json!({ "period": "last7" }));
    assert_eq!((show(&app, &v["total"]), show(&app, &v["average"]), &v["studied"]), ("13시간 40분".into(), "1시간 57분".into(), &json!(7)));
    assert_eq!(table(&app, &v), ["수학 7시간 5분 52%", "영어 3시간 20분 24%", "과학 1시간 50분 14%", "한국사 1시간 25분 10%"]);
    let s = state(&app);
    assert_eq!((&s["draft"]["state"], &s["draft"]["text"], &s["sample"]["hint"], &s["sample"]["mine"]), (&json!("none"), &json!(""), &json!(false), &json!(3)));
    assert_eq!(call(&app, "draft.undo", json!({ "batch": done["batch"] }))["n"], 3);
    assert_eq!(state(&app)["sums"]["week"], 265 * MINUTE);
}

#[test]
fn settles_the_half_of_the_day() {
    let app = App::test("ko", NOW);
    let one = |item: Value| {
        let row = draft_of(&app, vec![item])["rows"][0].clone();
        (span(&row), row["on"] == true, row["checks"].as_array().unwrap().iter().map(|c| c["key"].as_str().unwrap().to_string()).collect::<Vec<_>>(), row["bad"].clone())
    };
    let vague = |start: &str, end: &str| said("공부", "", start, end, "unknown");
    assert_eq!(one(vague("11:00", "1:00")), ("2026-12-30 11:00~13:00".into(), false, vec!["check.am".into()], json!("bad.future")));
    assert_eq!(one(with(vague("11:00", "1:00"), json!({ "days_ago": 1 }))), ("2026-12-29 11:00~13:00".into(), true, vec!["check.am".into()], Value::Null));
    assert_eq!(one(vague("3:00", "5:00")).0, "2026-12-30 03:00~05:00");
    assert_eq!(one(with(vague("3:00", "5:00"), json!({ "days_ago": 1 }))).2, ["check.pm"]);
    assert_eq!(one(with(vague("12:00", "1:00"), json!({ "days_ago": 1 }))).0, "2026-12-29 12:00~13:00");
    assert_eq!(one(with(vague("19:00", "8:30"), json!({ "days_ago": 1 }))), ("2026-12-29 19:00~20:30".into(), true, vec![], Value::Null));
    assert_eq!(one(with(said("공부", "", "11:00", "1:00", "pm"), json!({ "days_ago": 1, "end_half": "am" }))).0, "2026-12-29 23:00~01:00");
    assert_eq!(one(with(said("공부", "", "12:00", "1:00", "am"), json!({ "days_ago": 1 }))).0, "2026-12-29 00:00~01:00");
}

#[test]
fn ends_a_morning_after_noon() {
    let app = App::test("ko", NOW);
    let one = |start: &str, end: &str, half: &str, end_half: &str| {
        let row = draft_of(&app, vec![with(said("공부", "", start, end, half), json!({ "days_ago": 1, "end_half": end_half }))])["rows"][0].clone();
        format!("{} {} {:?}", span(&row), show(&app, &row["secs"]), keys(&row))
    };
    assert_eq!(one("9:00", "12:00", "am", "am"), "2026-12-29 09:00~12:00 3시간 [\"check.pm\"]");
    assert_eq!(one("11:00", "1:00", "am", "am"), "2026-12-29 11:00~13:00 2시간 [\"check.pm\"]");
    assert_eq!(one("10:00", "12:30", "am", "am"), "2026-12-29 10:00~12:30 2시간 30분 [\"check.pm\"]");
    assert_eq!(one("10:00", "2:00", "am", "unknown"), "2026-12-29 10:00~14:00 4시간 []");
    assert_eq!(one("10:00", "1:00", "pm", "am"), "2026-12-29 22:00~01:00 3시간 []");
    assert_eq!(one("11:00", "1:00", "pm", "pm"), "2026-12-29 23:00~01:00 2시간 [\"check.am\"]");
}

#[test]
fn settles_the_day() {
    let app = App::test("ko", NOW);
    let day = |more: Value| {
        let row = draft_of(&app, vec![with(said("공부", "", "9:00", "9:30", "am"), more)])["rows"][0].clone();
        (row["date"].as_str().unwrap().to_string(), len(&row["checks"]))
    };
    assert_eq!(day(json!({ "days_ago": 2 })), ("2026-12-28".into(), 0));
    assert_eq!(day(json!({ "weekday": "wednesday" })), ("2026-12-30".into(), 0));
    assert_eq!(day(json!({ "weekday": "thursday" })), ("2026-12-24".into(), 0));
    assert_eq!(day(json!({ "month": 12, "day_of_month": 30 })), ("2026-12-30".into(), 0));
    assert_eq!(day(json!({ "month": 12, "day_of_month": 31 })), ("2025-12-31".into(), 1));
    assert_eq!(day(json!({ "month": 13, "day_of_month": 1 })), ("2026-12-30".into(), 0));
}

#[test]
fn places_what_has_only_a_length() {
    let app = App::test("ko", NOW);
    let only = |minutes: Value, more: Value| with(with(said("공부", "", "", "", "unknown"), json!({ "minutes": minutes })), more);
    let rows = |items: Vec<Value>| draft_of(&app, items)["rows"].as_array().unwrap().iter().map(|r| format!("{} {:?}", span(r), keys(r))).collect::<Vec<_>>();
    let yesterday = json!({ "days_ago": 1 });
    assert_eq!(rows(vec![only(json!(40), yesterday.clone()), only(json!(20), yesterday.clone())]), ["2026-12-29 09:00~09:40 [\"check.placed\"]", "2026-12-29 09:40~10:00 [\"check.joined\"]"]);
    entry(&app, None, "2026-12-29", "19:00", 30);
    assert_eq!(rows(vec![only(json!(40), yesterday.clone())]), ["2026-12-29 19:30~20:10 [\"check.placed\"]"]);
    assert_eq!(rows(vec![only(json!(90), json!({}))]), ["2026-12-30 08:30~10:00 [\"check.pulled\"]"]);
    assert_eq!(rows(vec![with(only(json!(90), yesterday.clone()), json!({ "end": "9:00", "end_half": "pm" }))]), ["2026-12-29 19:30~21:00 []"]);
    // Neither a start nor a length: nothing is made up from the end.
    let d = draft_of(&app, vec![only(Value::Null, json!({ "end": "9:00", "end_half": "pm", "days_ago": 1 })), only(Value::Null, json!({ "start": "7:00", "start_half": "pm", "days_ago": 1 }))]);
    for (row, from) in [(0, "19:30"), (1, "19:00")] {
        let r = &d["rows"][row];
        assert_eq!((r["from"].as_str(), &r["secs"], &r["bad"], &r["on"], r["length"].as_str()), (Some(from), &Value::Null, &json!("bad.no_length"), &json!(false), Some("")));
    }
    assert_eq!(call(&app, "draft.update", json!({ "row": 1, "set": { "on": true } }))["wrong"], json!([{ "field": "on", "key": "bad.no_length" }]));
    let filled = call(&app, "draft.update", json!({ "row": 1, "set": { "length": "45", "on": true } }))["draft"]["rows"][1].clone();
    assert_eq!((span(&filled), &filled["on"]), ("2026-12-29 19:00~19:45".into(), &json!(true)));
}

#[test]
fn places_a_length_where_nothing_is() {
    let app = App::test("ko", NOW);
    entry(&app, None, "2026-12-29", "09:00", 90);
    entry(&app, None, "2026-12-29", "14:00", 45);
    let place = |quote: &str, minutes: i64| {
        answers(&app, json!({ "items": [with(said(quote, "", "", "", "unknown"), json!({ "minutes": minutes, "days_ago": 1 }))] }));
        call(&app, "draft.read", json!({ "text": quote, "replace": true }));
        let row = state(&app)["draft"]["rows"][0].clone();
        assert!(row["overlap"] == 0 || row["on"] == false, "{row}");
        format!("{} {} {:?}", span(&row), row["on"], keys(&row))
    };
    assert_eq!(place("어제 수학 2시간", 120), "2026-12-29 14:45~16:45 true [\"check.placed\"]");
    assert_eq!(place("어제 오전에 수학 1시간", 60), "2026-12-29 10:30~11:30 true [\"check.placed\"]");
    assert_eq!(place("어제 오후에 수학 두 시간", 120), "2026-12-29 12:00~14:00 true [\"check.placed\"]");
    assert_eq!(place("어제 저녁에 수학 두 시간", 120), "2026-12-29 18:00~20:00 true [\"check.placed\"]");
    assert_eq!(place("math for two hours yesterday evening", 120), "2026-12-29 18:00~20:00 true [\"check.placed\"]");
    assert_eq!(place("어제 오전에 수학 두 시간", 120), "2026-12-29 07:00~09:00 true [\"check.placed\"]");
    assert_eq!(place("어제 오전에 수학 네 시간", 240), "2026-12-29 06:00~10:00 false [\"check.no_room\"]");
    entry(&app, None, "2026-12-29", "15:00", 530);
    assert_eq!(place("어제 수학 2시간", 120), "2026-12-29 10:30~12:30 true [\"check.placed\"]");
    assert_eq!(place("어제 수학 10시간", 600), "2026-12-29 09:00~19:00 false [\"check.no_room\"]");
}

#[test]
fn takes_breaks_out() {
    let app = App::test("ko", NOW);
    let rest = |n: i64| draft_of(&app, vec![with(said("공부", "", "7:00", "8:00", "pm"), json!({ "days_ago": 1, "rest_minutes": n }))])["rows"][0].clone();
    let r = rest(10);
    assert_eq!((span(&r).as_str(), &r["checks"]), ("2026-12-29 19:00~19:50", &json!([{ "field": "length", "key": "check.rest", "vars": { "secs": 600 } }])));
    assert_eq!((&rest(60)["bad"], &rest(60)["secs"]), (&json!("bad.no_length"), &Value::Null));
}

#[test]
fn leaves_out_what_the_text_does_not_say() {
    let app = App::test("ko", NOW);
    answers(&app, json!({ "items": [said("수학을 1 시간", "수학", "7:00", "8:00", "am"), said("영어도 했다", "영어", "8:00", "9:00", "am"), said("", "x", "8:00", "9:00", "am")] }));
    call(&app, "draft.read", json!({ "text": "오늘 수학을\n1시간 했다" }));
    let d = state(&app)["draft"].clone();
    assert_eq!((len(&d["rows"]), &d["dropped"], &d["rows"][0]["is_new"], &d["rows"][0]["subject_id"]), (1, &json!(2), &json!(true), &Value::Null));
    let d = draft_of(&app, vec![]);
    assert_eq!((&d["state"], &d["text"]), (&json!("nothing"), &json!("공부")));
}

#[test]
fn marks_what_is_there_overlaps_or_comes_back() {
    let app = App::test("ko", NOW);
    let (math, art) = (subject(&app, "수학", None), subject(&app, "미술", None));
    entry(&app, Some(math), "2026-12-30", "07:00", 60);
    call(&app, "subject.archive", json!({ "id": art, "on": true }));
    let d = draft_of(&app, vec![said("공부", "수 학", "7:00", "8:00", "am"), said("공부", "미술", "7:30", "8:30", "am"), said("공부", "물리", "8:00", "9:00", "am"), said("공부", "물 리", "9:00", "9:30", "am")]);
    let row = |n: usize| &d["rows"][n];
    assert_eq!((&row(0)["there"], &row(0)["on"], &row(0)["subject"], &row(0)["overlap"]), (&json!(true), &json!(false), &json!("수학"), &json!(0)));
    assert_eq!((&row(1)["restores"], &row(1)["overlap"], &row(2)["overlap"]), (&json!(true), &json!(3600), &json!(1800)));
    let done = call(&app, "draft.apply", json!({}));
    let names = |app: &App| {
        let mut all: Vec<String> = state(app)["subjects"].as_array().unwrap().iter().map(|x| format!("{}{}", x["name"].as_str().unwrap(), if x["archived"] == true { "*" } else { "" })).collect();
        all.sort();
        all
    };
    assert_eq!(names(&app), ["물리", "미술", "수학"]);
    call(&app, "draft.undo", json!({ "batch": done["batch"] }));
    assert_eq!(names(&app), ["미술*", "수학"]);
    draft_of(&app, vec![said("공부", "물리", "8:00", "9:00", "am")]);
    let done = call(&app, "draft.apply", json!({}));
    let physics = state(&app)["subjects"].as_array().unwrap().iter().find(|x| x["name"] == "물리").unwrap()["id"].as_i64();
    entry(&app, physics, "2026-12-29", "09:00", 10);
    call(&app, "draft.undo", json!({ "batch": done["batch"] }));
    assert_eq!(names(&app), ["물리", "미술*", "수학"]);
}

#[test]
fn corrects_a_row_and_its_checks() {
    let app = App::test("ko", NOW);
    draft_of(&app, vec![with(said("공부", "수학", "7:00", "8:00", "unknown"), json!({ "days_ago": 1 }))]);
    let set = |set: Value| call(&app, "draft.update", json!({ "row": 0, "set": set }))["draft"]["rows"][0].clone();
    let r = set(json!({ "to": "08:30", "memo": "  a  b " }));
    assert_eq!((span(&r).as_str(), &r["memo"], keys(&r)), ("2026-12-29 07:00~08:30", &json!("a b"), vec!["check.am"]));
    let r = set(json!({ "from": "19:00" }));
    assert_eq!((span(&r).as_str(), len(&r["checks"])), ("2026-12-29 19:00~20:30", 0));
    assert_eq!(set(json!({ "date": "2026-12-30" }))["bad"], "bad.future");
    assert_eq!(fails(&app, "draft.apply", json!({})), "error.nothing_checked");
    assert_eq!(call(&app, "draft.update", json!({ "row": 0, "set": { "length": "x" } }))["wrong"][0], json!({ "field": "length", "key": "bad.length" }));
    assert_eq!(fails(&app, "draft.update", json!({ "row": 9, "set": {} })), "error.gone");
}

#[test]
fn asks_before_a_draft_is_lost_and_limits_the_text() {
    let app = App::test("ko", NOW);
    let rev = state(&app)["rev"].clone();
    call(&app, "draft.text", json!({ "text": "쓰는 중" }));
    assert_eq!((&state(&app)["draft"]["text"], &state(&app)["rev"]), (&json!("쓰는 중"), &rev));
    assert_eq!(fails(&app, "draft.read", json!({ "text": " \n" })), "error.nothing");
    assert_eq!(fails(&app, "draft.read", json!({ "text": "가".repeat(2001) })), "error.too_long");
    draft_of(&app, vec![said("공부", "", "7:00", "8:00", "am")]);
    assert_eq!(call(&app, "draft.read", json!({ "text": "공부" })), json!({ "confirm": 1 }));
    call(&app, "draft.discard", json!({}));
    let d = state(&app)["draft"].clone();
    assert_eq!((&d["state"], &d["text"], len(&d["rows"])), (&json!("none"), &json!("공부"), 0));
}

#[test]
fn reads_by_rules_after_two_tries() {
    let app = App::test("ko", NOW);
    subject(&app, "영어", None);
    let tries = Arc::new(AtomicUsize::new(0));
    let count = tries.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        count.fetch_add(1, Ordering::Relaxed);
        Err("busy".into())
    }));
    call(&app, "draft.read", json!({ "text": "어제 7시부터 8시 20분까지 수학, 영어 단어 40분 외움.\n물리 07:00 ~ 08:20! 1.5시간 독서" }));
    assert_eq!(tries.load(Ordering::Relaxed), 2);
    let d = state(&app)["draft"].clone();
    assert_eq!((&d["state"], &d["by"]), (&json!("ready"), &json!("rules")));
    let rows: Vec<String> = d["rows"].as_array().unwrap().iter().map(|r| format!("{} [{}] {}", span(r), r["subject"].as_str().unwrap(), r["memo"].as_str().unwrap())).collect();
    assert_eq!(rows, ["2026-12-29 09:00~09:40 [영어] 영어 단어 40분 외움", "2026-12-29 07:00~08:20 [] 물리 07:00 ~ 08:20", "2026-12-29 09:40~11:10 [] 1.5시간 독서"]);
    assert_eq!(keys(&d["rows"][0]), ["check.placed", "check.rules"]);
    assert_eq!((&d["rows"][0]["on"], &d["rows"][1]["on"], keys(&d["rows"][1])), (&json!(true), &json!(false), vec!["check.no_subject", "check.rules"]));
    call(&app, "draft.read", json!({ "text": "공부했다", "replace": true }));
    assert_eq!((&state(&app)["draft"]["state"], &state(&app)["draft"]["text"]), (&json!("failed"), &json!("공부했다")));
}

#[test]
fn reads_days_and_subjects_without_the_model() {
    let apps = ["ko", "en", "ja"].map(|lang| {
        let app = App::test(lang, NOW);
        for name in ["수학", "영어", "한국사"] {
            subject(&app, name, None);
        }
        *lock(&app.host.stand_in) = Some(Arc::new(|_| Err("busy".into())));
        (lang, app)
    });
    let of = |lang: &str| apps.iter().find(|x| x.0 == lang).unwrap().1.clone();
    let read = |lang: &str, text: &str| -> Vec<String> {
        let app = of(lang);
        call(&app, "draft.read", json!({ "text": text, "replace": true }));
        let d = state(&app)["draft"].clone();
        let line = |r: &Value| {
            let boxes: Vec<&str> = r["checks"].as_array().unwrap().iter().filter(|c| c["key"].as_str().unwrap().starts_with("check.no_")).map(|c| c["field"].as_str().unwrap()).collect();
            format!("{} {} [{}] {} {}", if r["on"] == true { "on" } else { "off" }, r["date"].as_str().unwrap(), r["subject"].as_str().unwrap(), show(&app, &r["secs"]), boxes.join(","))
        };
        d["rows"].as_array().unwrap().iter().map(|r| line(r).trim().to_string()).collect()
    };
    let app = of("ko");
    assert_eq!(read("ko", "어제 수학 2시간"), ["on 2026-12-29 [수학] 2시간"]);
    assert_eq!(read("ko", "어제 영어 40분 단어 외웠고 한국사 30분 읽었어"), ["on 2026-12-29 [영어] 40분", "on 2026-12-29 [한국사] 30분"]);
    assert_eq!(read("ko", "12월 27일 수학 19:00~20:30"), ["on 2026-12-27 [수학] 1시간 30분"]);
    assert_eq!(span(&state(&app)["draft"]["rows"][0]), "2026-12-27 19:00~20:30");
    assert_eq!(read("ko", "수학 2시간"), ["off 2026-12-30 [수학] 2시간 date"]);
    assert_eq!(read("ko", "어제 물리 2시간"), ["off 2026-12-29 [] 2시간 subject"]);
    assert_eq!(read("ko", "지난주에 수학 2시간"), ["off 2026-12-30 [수학] 2시간 date"]);
    assert_eq!(read("ko", "월요일 수학 1시간, 그저께 영어 30분"), ["on 2026-12-28 [수학] 1시간", "on 2026-12-28 [영어] 30분"]);
    assert_eq!(read("en", "Yesterday 수학 for 2 hours"), ["on 2026-12-29 [수학] 2h"]);
    assert_eq!(read("ja", "昨日 수학 2時間"), ["on 2026-12-29 [수학] 2時間"]);
    // A row that is not chosen can be, once the box is filled in.
    read("ko", "어제 물리 2시간");
    let row = call(&app, "draft.update", json!({ "row": 0, "set": { "subject": "수학", "on": true } }))["draft"]["rows"][0].clone();
    assert_eq!((&row["on"], keys(&row)), (&json!(true), vec!["check.placed"]));
}

/// Answers with `answer`, after the person did `method` while the model was working.
fn answers_after(app: &Arc<App>, method: &'static str, answer: Value) {
    let me = Arc::downgrade(app);
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        call(&me.upgrade().unwrap(), method, json!({}));
        Ok(json!({ "value": answer }))
    }));
}

#[test]
fn drops_an_answer_that_comes_after_the_stop() {
    let app = sample(NOW);
    answers_after(&app, "draft.stop", sample_items());
    let text = app.ctx().t("sample.text", &[]);
    call(&app, "draft.read", json!({ "text": text }));
    let d = state(&app)["draft"].clone();
    assert_eq!((&d["state"], len(&d["rows"]), &d["text"]), (&json!("none"), 0, &json!(text)));
    answers_after(&app, "review.stop", json!({ "line": "좋아요", "did": [], "next": [] }));
    call(&app, "review.write", json!({ "from": "2026-12-24", "to": "2026-12-30" }));
    assert_eq!((&state(&app)["reviewing"], &call(&app, "stats", json!({}))["review"]), (&Value::Null, &Value::Null));
}

// ---- looking back

const WEEK: [&str; 2] = ["2026-12-24", "2026-12-30"];

fn write_review(app: &App) -> Value {
    call(app, "review.write", json!({ "from": WEEK[0], "to": WEEK[1] }));
    call(app, "stats", json!({}))["review"].clone()
}

/// The ids of the example by name.
fn id_of(app: &App, name: &str) -> i64 {
    state(app)["subjects"].as_array().unwrap().iter().find(|x| x["name"] == name).unwrap()["id"].as_i64().unwrap()
}

fn entries_of(app: &App, subject: i64) -> Vec<i64> {
    let all = call(app, "entries.list", json!({ "subjects": [subject], "from": WEEK[0] }))["entries"].clone();
    all.as_array().unwrap().iter().map(|e| e["id"].as_i64().unwrap()).collect()
}

#[test]
fn keeps_only_what_the_entries_bear_out() {
    let app = sample(NOW);
    let (math, english, history, science) = (id_of(&app, "수학"), id_of(&app, "영어"), id_of(&app, "한국사"), id_of(&app, "과학"));
    let (m, e, s) = (entries_of(&app, math), entries_of(&app, english), entries_of(&app, science));
    answers(&app, json!({
        "line": "7일 내내 공부했어요",
        "did": [
            { "subject": english, "text": "단어장 12과와 본문 읽기 4과", "entries": [e[0], 9999, m[0]] },
            { "subject": math, "text": "문제집 2단원과 오답 정리", "entries": m },
            { "subject": history, "text": "1장 읽기", "entries": [m[0]] },
            { "subject": science, "text": "실험 보고서 88쪽", "entries": s },
            { "subject": 777, "text": "없는 과목", "entries": m },
        ],
        "next": [
            { "subject": math, "what": "문제집 이어서 풀기", "minutes": 33, "why": "흐름을 이어 가요" },
            { "subject": math, "what": "또 수학", "minutes": 30, "why": "" },
            { "subject": science, "what": "화학식 5단원", "minutes": 30, "why": "모자라요" },
            { "subject": 777, "what": "없는 과목", "minutes": 30, "why": "a" },
        ],
    }));
    let r = write_review(&app);
    assert_eq!((&r["line"], &r["by"], &r["failed"], &r["changed"], &r["at_day"], &r["at_time"]), (&json!(""), &json!("model"), &json!(false), &json!(false), &json!("2026-12-30"), &json!("10:00")));
    let did: Vec<(&str, usize)> = r["did"].as_array().unwrap().iter().map(|d| (d["name"].as_str().unwrap(), len(&d["entries"]))).collect();
    assert_eq!(did, [("수학", 5), ("영어", 1)]);
    let next: Vec<String> = r["next"].as_array().unwrap().iter().map(|n| format!("{} {} {}", n["name"].as_str().unwrap(), n["what"].as_str().unwrap(), n["minutes"])).collect();
    assert_eq!(next, ["수학 문제집 이어서 풀기 35", "한국사 이어서 공부하기 60", "영어 이어서 공부하기 60"]);
    // The reasons are the code's own.
    let why: Vec<&str> = r["next"].as_array().unwrap().iter().map(|n| n["why"].as_str().unwrap()).collect();
    assert_eq!(why, ["한 주 목표까지 15분 남았어요", "한 주 목표까지 2시간 20분 남았어요", "한 주 목표까지 1시간 20분 남았어요"]);

    call(&app, "entries.delete", json!({ "ids": [e[0]] }));
    let r = call(&app, "stats", json!({}))["review"].clone();
    assert_eq!((&r["changed"], len(&r["did"][1]["entries"])), (&json!(true), 0));
}

#[test]
fn tells_the_model_what_the_code_worked_out() {
    let app = sample(NOW);
    *lock(&app.host.stand_in) = Some(Arc::new(|p| {
        let input: Value = serde_json::from_str(p["input"].as_str().unwrap()).unwrap();
        assert_eq!((&input["total_minutes"], len(&input["entries"]), len(&input["candidates"]), &input["language"]), (&json!(655), 12, 3, &json!("ko")));
        assert_eq!((&input["subjects"][0]["minutes"], &input["subjects"][0]["minutes_before"], &input["candidates"][0]["minutes_short"]), (&json!(345), &json!(170), &json!(140)));
        Ok(json!({ "value": { "line": "꾸준히 이어 갔어요", "did": [], "next": [] } }))
    }));
    assert_eq!(write_review(&app)["line"], "꾸준히 이어 갔어요");
}

#[test]
fn drops_a_rest_that_was_none() {
    let app = sample(NOW);
    let history = id_of(&app, "한국사");
    let e = entries_of(&app, history);
    let line = |line: &str| {
        answers(&app, json!({ "line": line, "did": [{ "subject": history, "text": "1장 읽기", "entries": e }], "next": [{ "subject": history, "what": "오랜만에 한국사 펴기", "minutes": 30, "why": "쉬었던 과목이에요" }] }));
        let r = write_review(&app);
        assert_eq!((&r["next"][0]["what"], &r["next"][0]["why"]), (&json!("이어서 공부하기"), &json!("한 주 목표까지 2시간 20분 남았어요")));
        r["line"].as_str().unwrap().to_string()
    };
    assert_eq!(line("수학을 이어 갔고, 한국사는 조금 쉬었어요"), "");
    assert_eq!(line("주말에는 쉬었어요"), "주말에는 쉬었어요");
}

#[test]
fn keeps_the_last_review_when_the_next_one_fails() {
    let app = sample(NOW);
    let r = write_review(&app);
    assert_eq!((&r["by"], &r["failed"], &r["line"], len(&r["next"])), (&json!("rules"), &json!(true), &json!(""), 3));
    answers(&app, json!({ "line": "꾸준했어요", "did": [], "next": [] }));
    assert_eq!(write_review(&app)["failed"], false);
    *lock(&app.host.stand_in) = None;
    let r = write_review(&app);
    assert_eq!((&r["by"], &r["failed"], &r["line"]), (&json!("model"), &json!(true), &json!("꾸준했어요")));
    assert_eq!(fails(&app, "review.write", json!({ "from": "2026-11-29", "to": "2026-12-30" })), "error.review_long");
    assert_eq!(fails(&app, "review.write", json!({ "from": "2026-01-01", "to": "2026-01-02" })), "error.review_empty");
}

#[test]
fn gives_up_what_an_earlier_run_left_open() {
    let app = App::test("ko", NOW);
    entry(&app, None, "2026-12-29", "09:00", 30);
    let c = app.db().unwrap();
    db::put_setting(&c, "draft", &json!({ "state": "reading", "text": "글", "job": "old" })).unwrap();
    db::put_setting(&c, "reviewing", &json!({ "from": WEEK[0], "to": WEEK[1], "job": "old" })).unwrap();
    assert_eq!(fails(&app, "draft.read", json!({ "text": "a" })), "error.busy");
    assert_eq!(fails(&app, "review.write", json!({ "from": WEEK[0], "to": WEEK[1] })), "error.busy");
    let path = std::path::PathBuf::from(c.path().unwrap());
    let dir = env!("CARGO_MANIFEST_DIR");
    let alone = App::alone(path.parent().unwrap().to_path_buf(), std::path::Path::new(dir));
    assert_eq!(alone.handle("rev", &json!({})).unwrap_err().0, crate::rpc::NOT_FOUND);
    assert_eq!(state(&app)["draft"]["state"], "reading");
    let host = json!({ "data_dir": path.parent(), "db_path": path, "dir": dir, "lang": "ko", "config": {} });
    assert_eq!(len(&app.handle("activate", &json!({ "host": host })).unwrap()["tools"]), 13);
    let s = state(&app);
    assert_eq!((&s["draft"]["state"], &s["draft"]["text"], &s["reviewing"]), (&json!("failed"), &json!("글"), &Value::Null));
    assert_eq!(call(&app, "stats", json!({}))["review"]["failed"], true);
}

// ---- the assistant

fn tool(app: &App, name: &str, args: Value) -> Value {
    tools::call(app, name, &args, None, false).unwrap_or_else(|e| panic!("{name}: {e:?}"))["result"].clone()
}

fn refuses(app: &App, name: &str, args: Value) -> String {
    tools::call(app, name, &args, None, false).unwrap_err().1
}

#[test]
fn a_number_in_place_of_a_text_empties_nothing() {
    let app = App::test("ko", NOW);
    let row = json!({ "date": "2026-12-28", "from": "09:00", "minutes": 30, "memo": "chapter 3" });
    let id = tool(&app, "edit_study_timer_entry", json!({ "action": "create", "entries": [row] }))["entries"][0]["id"].clone();
    assert!(refuses(&app, "edit_study_timer_entry", json!({ "action": "update", "entries": [{ "id": id, "memo": 5 }] })).contains("`memo` must be text, not 5"));
    tool(&app, "edit_study_timer_entry", json!({ "action": "update", "entries": [{ "id": id, "memo": null, "from": "10:00" }] }));
    assert_eq!(tool(&app, "study_timer_entries", json!({ "text": "chapter" }))["entries"][0]["memo"], "chapter 3");
    let subject = tool(&app, "edit_study_timer_subject", json!({ "action": "create", "name": "Math" }))["subject"]["id"].clone();
    assert!(refuses(&app, "edit_study_timer_subject", json!({ "action": "update", "subject": subject, "name": 7 })).contains("`name` must be text, not 7"));
}

#[test]
fn runs_the_timer_for_an_assistant() {
    let app = App::test("ko", NOW);
    assert!(refuses(&app, "study_timer_control", json!({ "action": "start", "subject": "수학" })).contains("edit_study_timer_subject"));
    assert!(refuses(&app, "study_timer_control", json!({ "action": "start", "create_subject": true })).contains("does not belong"));
    tool(&app, "edit_study_timer_subject", json!({ "action": "create", "name": "수학" }));
    tool(&app, "study_timer_control", json!({ "action": "start", "subject": "수학" }));
    app.set_now("2026-12-30T10:32");
    let v = tool(&app, "study_timer_control", json!({ "action": "start" }));
    assert_eq!((&v["stopped"]["subject"], &v["stopped"]["minutes"], &v["stopped"]["time"]), (&json!("수학"), &json!(32), &json!("32분")));
    assert!(refuses(&app, "study_timer_control", json!({ "action": "update", "from": "23:00" })).starts_with("`from` must not be later"));
    app.set_now("2026-12-31T12:00");
    assert_eq!(tool(&app, "study_timer_status", json!({}))["running"]["over_24_hours"], true);
    assert!(refuses(&app, "study_timer_control", json!({ "action": "stop" })).contains("`end`"));
    let v = tool(&app, "study_timer_control", json!({ "action": "stop", "end": "2026-12-30 11:00" }));
    assert_eq!(v["entry"]["minutes"], 28);
    assert!(refuses(&app, "study_timer_control", json!({ "action": "stop" })).contains("not running"));
    assert!(refuses(&app, "study_timer_control", json!({ "action": "fly" })).contains("discard"));
    assert!(refuses(&app, "study_timer_status", json!({ "x": 1 })).contains("`x`"));
}

#[test]
fn edits_entries_for_an_assistant() {
    let app = App::test("ko", NOW);
    let math = subject(&app, "수학", None);
    let v = tool(&app, "edit_study_timer_entry", json!({ "action": "create", "entries": [
        { "subject": "수학", "date": "2026-12-29", "from": "19:00", "to": "20:00", "memo": "2단원" }, { "subject": math, "date": "2026-12-29", "from": "19:30", "minutes": 60 }] }));
    assert_eq!((&v["entries"][0]["overlap"]["minutes"], &v["entries"][1]["to"]), (&json!(30), &json!("20:30")));
    let id = v["entries"][0]["id"].clone();
    let v = tool(&app, "edit_study_timer_entry", json!({ "action": "update", "entries": [{ "id": id, "from": "18:00", "subject": null }] }));
    assert_eq!((&v["entries"][0]["to"], &v["entries"][0]["subject"], &v["entries"][0]["memo"]), (&json!("19:00"), &Value::Null, &json!("2단원")));
    let twice = json!({ "action": "create", "entries": [{ "date": "2026-12-28", "from": "09:00", "minutes": 5 }, { "date": "2026-12-30", "from": "09:00", "to": "11:00" }] });
    assert!(refuses(&app, "edit_study_timer_entry", twice).starts_with("Entry 2 of 2: `to` must not be later than now"));
    assert!(refuses(&app, "edit_study_timer_entry", json!({ "action": "create", "entries": [{ "date": "2026-12-28", "from": "09:00" }] })).contains("`minutes`"));
    assert!(refuses(&app, "edit_study_timer_entry", json!({ "action": "update", "entries": [{ "id": 999, "memo": "a" }] })).contains("study_timer_entries"));
    let v = tool(&app, "study_timer_entries", json!({ "subject": "수 학" }));
    assert_eq!((&v["count"], &v["total"]["time"]), (&json!(1), &json!("1시간")));
    assert_eq!(tool(&app, "study_timer_entries", json!({ "text": "2단원", "subject": 0 }))["count"], 1);
    assert_eq!(tool(&app, "study_timer_entries", json!({}))["count"], 2);
}

#[test]
fn shows_an_assistant_the_numbers_of_the_screen() {
    let app = sample(NOW);
    let v = tool(&app, "study_timer_stats", json!({}));
    assert_eq!((&v["total"], &v["average_a_day"]["time"], &v["days_studied"], len(&v["by_day"])), (&json!({ "minutes": 655, "time": "10시간 55분" }), &json!("1시간 33분"), &json!(7), 7));
    assert_eq!((&v["by_subject"][0]["weekly_goal"]["percent"], &v["next"][0]["subject"]), (&json!(95), &json!("한국사")));
    assert_eq!(tool(&app, "study_timer_stats", json!({ "from": "2026-12-28", "to": "2026-12-29", "subjects": ["영어"] }))["total"]["minutes"], 40);
    assert!(refuses(&app, "study_timer_stats", json!({ "period": "custom", "from": "2026-12-28" })).starts_with("`to`"));
    assert!(refuses(&app, "study_timer_stats", json!({ "subjects": ["물리"] })).contains("study_timer_subjects"));
    assert_eq!(tool(&app, "study_timer_subjects", json!({}))["subjects"][0]["color"], "coral");
    let v = tool(&app, "edit_study_timer_subject", json!({ "action": "update", "subject": "영어", "goal_minutes": 300, "color": "teal" }));
    assert_eq!((&v["subject"]["weekly_goal"]["time"], &v["subject"]["color"]), (&json!("5시간"), &json!("teal")));
    tool(&app, "edit_study_timer_subject", json!({ "action": "archive", "subject": "영어" }));
    assert!(refuses(&app, "edit_study_timer_subject", json!({ "action": "create", "name": "영어" })).contains("restore"));
    assert!(refuses(&app, "study_timer_control", json!({ "action": "start", "subject": "영어" })).contains("archived"));
}

#[test]
fn drafts_and_reviews_for_an_assistant() {
    let app = sample(NOW);
    answers(&app, sample_items());
    let text = tool(&app, "study_timer_samples", json!({ "action": "add" }))["text"].clone();
    assert_eq!(tool(&app, "study_timer_read_text", json!({ "text": text }))["started"], true);
    assert_eq!(tool(&app, "study_timer_read_text", json!({ "text": text }))["rows_waiting"], 3);
    let v = tool(&app, "study_timer_draft", json!({}));
    assert_eq!((&v["included"], &v["total"]["time"], &v["rows"][1]["check"][0]["why"]), (&json!(3), &json!("2시간 45분"), &json!("앞 공부에 이어 붙였어요")));
    let v = tool(&app, "edit_study_timer_draft", json!({ "action": "update", "row": 1, "minutes": 30, "include": true }));
    assert_eq!((&v["rows"][1]["to"], &v["total"]["minutes"]), (&json!("20:50"), &json!(155)));
    assert_eq!(tool(&app, "edit_study_timer_draft", json!({ "action": "apply" }))["entries"], 3);
    assert!(refuses(&app, "study_timer_read_text", json!({})).contains("`text`"));
    assert_eq!(tool(&app, "study_timer_review", json!({}))["state"], "none");
    answers(&app, json!({ "line": "꾸준했어요", "did": [], "next": [] }));
    tool(&app, "edit_study_timer_review", json!({ "action": "write" }));
    assert!(refuses(&app, "study_timer_review", json!({ "action": "write" })).contains("`action`"));
    let v = tool(&app, "study_timer_review", json!({}));
    assert_eq!((&v["state"], &v["line"], &v["written"]), (&json!("ready"), &json!("꾸준했어요"), &json!("2026-12-30 10:00")));
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = sample(NOW);
    let approve = |name: &str, args: &Value| {
        assert!(tools::call(&app, name, args, None, false).unwrap_err().1.contains("approval"));
        tools::card(&app, name, args, "ko").unwrap()
    };
    let ids: Vec<Value> = tool(&app, "study_timer_entries", json!({ "limit": 12 }))["entries"].as_array().unwrap().iter().map(|e| e["id"].clone()).collect();
    let args = json!({ "action": "delete", "ids": ids });
    let card = approve("edit_study_timer_entry", &args);
    assert_eq!((&card["title"], &card["rows"][0]), (&json!("공부 기록 지우기"), &json!({ "label": "기록 수", "value": "12" })));
    let lines: Vec<&str> = card["rows"][2]["value"].as_str().unwrap().lines().collect();
    assert_eq!((lines.len(), lines[0], lines[10]), (11, "2026-12-30 09:20~09:45 · 영어 · 단어장 12과 · 25분", "그 밖에 2개"));
    call(&app, "entry.save", json!({ "id": ids[0], "date": "2026-12-30", "from": "09:00", "secs": 60 }));
    assert!(tools::call(&app, "edit_study_timer_entry", &args, Some(&card["stamp"]), false).unwrap_err().1.contains("changed"));
    let card = approve("edit_study_timer_entry", &args);
    tools::call(&app, "edit_study_timer_entry", &args, Some(&card["stamp"]), false).unwrap();
    assert_eq!(state(&app)["sample"]["entries"], 7);
    assert!(refuses(&app, "edit_study_timer_entry", json!({ "action": "delete", "ids": [ids[0]] })).contains("nothing was removed"));

    call(&app, "timer.start", json!({ "subject_id": id_of(&app, "수학") }));
    let args = json!({ "action": "delete", "subject": "수학", "with_entries": true });
    let card = approve("edit_study_timer_subject", &args);
    let values: Vec<&str> = card["rows"].as_array().unwrap().iter().map(|r| r["value"].as_str().unwrap()).collect();
    assert_eq!(values, ["수학", "2", "함께 지워요", "함께 버려요"]);
    assert_eq!(approve("study_timer_control", &json!({ "action": "discard" }))["rows"][0]["value"], "수학");
    let args = json!({ "action": "remove" });
    let card = approve("study_timer_samples", &args);
    assert_eq!(card["rows"][2], json!({ "label": "남겨 둘 내 기록 수", "value": "1" }));
    tools::call(&app, "study_timer_samples", &args, Some(&card["stamp"]), false).unwrap();
    assert_eq!((len(&state(&app)["subjects"]), &state(&app)["running"]["name"]), (1, &json!("수학")));
    assert!(tools::card(&app, "study_timer_samples", &args, "ko").is_err());
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = App::test("en", NOW);
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!((&init["result"]["protocolVersion"], &init["result"]["serverInfo"]["name"]), (&json!("2024-11-05"), &json!("study_timer")));
    let listed = server.handle(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })).unwrap()["result"]["tools"].clone();
    assert_eq!(len(&listed), 13);
    assert!(listed.as_array().unwrap().iter().all(|t| t["ask"].is_null() && t["covers"].is_null() && !t["description"].as_str().unwrap().contains("on a card")));
    assert_eq!(listed[12]["inputSchema"]["properties"]["action"]["enum"], json!(["add"]));
    let asks: Vec<Value> = tools::list(false).iter().filter(|t| !t["ask"].is_null()).map(|t| json!([t["name"], t["ask"]])).collect();
    assert_eq!(json!(asks), json!([["study_timer_control", ["discard"]], ["edit_study_timer_entry", ["delete"]], ["edit_study_timer_subject", ["delete"]], ["study_timer_samples", ["remove"]]]));
    call(&app, "sample.add", json!({}));
    assert_eq!(server.call("study_timer_status", &json!({}))["content"][0]["text"], "The timer is not running.");
    assert_eq!(server.call("study_timer_samples", &json!({ "action": "remove" }))["isError"], true);
    assert_eq!(server.call("study_timer_nothing", &json!({}))["isError"], true);
}

#[test]
fn keeps_the_text_of_the_draft_for_an_assistant() {
    let app = App::test("ko", NOW);
    let text = |to: &str| json!({ "action": "text", "text": to });
    let before = state(&app)["rev"].clone();
    tool(&app, "edit_study_timer_draft", text("어제 수학 30분"));
    assert_eq!((&tool(&app, "study_timer_draft", json!({}))["text"], &state(&app)["draft"]["text"]), (&json!("어제 수학 30분"), &json!("어제 수학 30분")));
    assert_ne!(state(&app)["rev"], before);
    assert!(refuses(&app, "edit_study_timer_draft", text(&"가".repeat(2001))).contains("2000"));
    assert!(refuses(&app, "edit_study_timer_draft", json!({ "action": "text", "text": 3 })).contains("`text`"));
    draft_of(&app, vec![said("공부", "", "7:00", "8:00", "am")]);
    tool(&app, "edit_study_timer_draft", text(""));
    let v = tool(&app, "study_timer_draft", json!({}));
    assert_eq!((&v["text"], len(&v["rows"])), (&json!(""), 1));
    app.write(|c| crate::draft::begin(c, "글", true).map(|_| Value::Null)).unwrap();
    assert!(refuses(&app, "edit_study_timer_draft", text("다른 글")).contains("wait"));
}

#[test]
fn reaches_every_method_and_table() {
    let app = App::test("en", NOW);
    let (tools, left_out, data) = (tools::list(false), tools::left_out(), tools::data());
    let covered: Vec<&str> = tools.iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    for m in crate::app::METHODS {
        assert!(covered.contains(&m) != left_out[m].is_string(), "{m}");
    }
    let mut asks = tools::asking();
    asks.sort_unstable();
    assert_eq!(asks, ["entries.delete", "sample.remove", "subject.delete", "timer.discard"]);
    let mut tables = crate::db::all(&app.db().unwrap(), "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'", [], |r| r.get::<_, String>(0)).unwrap();
    tables.sort_unstable();
    assert_eq!(json!(tables), json!(data.as_object().unwrap().keys().collect::<Vec<_>>()));
}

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

#[test]
fn has_every_text_it_writes_in_every_language() {
    let source = [include_str!("clock.rs"), include_str!("subjects.rs"), include_str!("reader.rs"), include_str!("tools.rs"), include_str!("sample.rs")].concat();
    let quoted = source.split('"').filter(|t| ["dur.", "next.", "check.", "card.", "common.", "sample."].iter().any(|p| t.starts_with(p)) && !t.contains(['{', ' ', '\\']) && !crate::app::METHODS.contains(t));
    let texts = App::test("en", NOW).ctx().texts;
    for key in quoted {
        for lang in LANGS {
            assert_ne!(texts.t(lang, key, &[]), key, "{lang}");
        }
    }
}

// ---- what a review of the first version found

#[test]
fn never_gives_a_number_to_something_else() {
    let app = App::test("ko", NOW);
    let first = subject(&app, "화학", None);
    let id = entry(&app, Some(first), "2026-12-29", "09:00", 30)["entry"]["id"].clone();
    call(&app, "subject.delete", json!({ "id": first, "with_entries": true }));
    let second = subject(&app, "물리", None);
    assert_ne!((json!(first), id), (json!(second), entry(&app, Some(second), "2026-12-29", "09:00", 30)["entry"]["id"].clone()));
    assert_ne!(first, second);
}

/// What is read without the model from a text: on or off, day, times and length of each row.
fn by_rules(app: &Arc<App>, text: &str) -> Vec<String> {
    *lock(&app.host.stand_in) = Some(Arc::new(|_| Err("busy".into())));
    call(app, "draft.read", json!({ "text": text, "replace": true }));
    state(app)["draft"]["rows"].as_array().unwrap().iter().map(|r| format!("{} {} {}", if r["on"] == true { "on" } else { "off" }, span(r), show(app, &r["secs"]))).collect()
}

#[test]
fn reads_a_12_hour_clock_without_the_model() {
    let app = App::test("ko", NOW);
    subject(&app, "수학", None);
    for (text, row) in [
        ("어제 11:00~1:00 수학", "on 2026-12-29 11:00~13:00 2시간"),
        ("어제 11:00~1:00 2시간 수학", "on 2026-12-29 11:00~13:00 2시간"),
        ("어제 점심 12:00~1:00 수학", "on 2026-12-29 12:00~13:00 1시간"),
        ("어제 새벽 12:30~2:00 수학", "on 2026-12-29 00:30~02:00 1시간 30분"),
        ("어제 밤 11:00~1:00 2시간 수학", "on 2026-12-29 23:00~01:00 2시간"),
        ("어제 밤 12:00~1:00 수학", "on 2026-12-30 00:00~01:00 1시간"),
        ("昨晚12:00~1:00 수학", "on 2026-12-30 00:00~01:00 1시간"),
        ("어제 23:00~1:00 수학", "on 2026-12-29 23:00~01:00 2시간"),
        ("어제 19:00~20:30 수학", "on 2026-12-29 19:00~20:30 1시간 30분"),
    ] {
        assert_eq!(by_rules(&app, text), [row], "{text}");
    }
}

#[test]
fn reads_half_hours_and_leaves_other_numbers_alone() {
    let min = |n: i64| Some(n * MINUTE);
    for text in ["1시간 반", "1시간반", "1時間半", "1小时半", "1个半小时", "1 hour and a half", "1 hora y media", "1 heure et demie", "1 hora e meia", "1h y media"] {
        assert_eq!(clock::read_length(text), min(90), "{text}");
    }
    assert_eq!(clock::read_length("1 hour 20"), min(80));
    for text in ["1시간 반복", "1시간 반 20분", "30분 반"] {
        assert_eq!(clock::read_length(text), None, "{text}");
    }
    let app = App::test("ko", NOW);
    subject(&app, "math", None);
    for (text, row) in [
        ("yesterday math 1 hour 20 problems", "on 2026-12-29 09:00~10:00 1시간"),
        ("yesterday math 1h30 problems", "on 2026-12-29 09:00~10:30 1시간 30분"),
        ("어제 math 1시간 반", "on 2026-12-29 09:00~10:30 1시간 30분"),
        ("어제 math 1시간 반 동안", "on 2026-12-29 09:00~10:30 1시간 30분"),
        ("어제 math 1시간 반복 연습", "on 2026-12-29 09:00~10:00 1시간"),
        ("어제 math 1시간 반비례", "on 2026-12-29 09:00~10:00 1시간"),
    ] {
        assert_eq!(by_rules(&app, text), [row], "{text}");
    }
}

/// The rows that a text gives with these items of the model: on or off, day and times, and the checks.
fn by_model(app: &App, text: &str, items: Vec<Value>) -> Vec<String> {
    answers(app, json!({ "items": items }));
    call(app, "draft.read", json!({ "text": text, "replace": true }));
    state(app)["draft"]["rows"].as_array().unwrap().iter().map(|r| format!("{} {} {:?}", if r["on"] == true { "on" } else { "off" }, span(r), keys(r))).collect()
}

#[test]
fn takes_the_start_nearest_before_an_end_it_knows() {
    let app = App::test("ko", NOW);
    let one = |start: &str, end: &str, end_half: &str| by_model(&app, "공부", vec![with(said("공부", "", start, end, "unknown"), json!({ "days_ago": 1, "end_half": end_half }))]).remove(0);
    assert_eq!(one("8:00", "10:00", "pm"), "on 2026-12-29 20:00~22:00 [\"check.pm\"]");
    assert_eq!(one("9:00", "6:00", "pm"), "on 2026-12-29 09:00~18:00 [\"check.am\"]");
    assert_eq!(one("11:00", "1:00", "am"), "on 2026-12-29 23:00~01:00 [\"check.pm\"]");
    assert_eq!(one("8:00", "8:00", "pm"), "on 2026-12-29 08:00~20:00 [\"check.am\"]");
    assert_eq!(one("8:00", "22:00", "unknown"), "on 2026-12-29 08:00~22:00 [\"check.am\"]");
}

#[test]
fn puts_midnight_after_the_evening_it_belongs_to() {
    let app = App::test("ko", NOW);
    let one = |text: &str, more: Value| by_model(&app, text, vec![with(said(text, "", "12:00", "1:00", "am"), more)]).remove(0);
    assert_eq!(one("어제 밤 12시부터 1시까지", json!({ "days_ago": 1 })), "on 2026-12-30 00:00~01:00 []");
    assert_eq!(one("last night from 12 to 1", json!({ "days_ago": 1 })), "on 2026-12-30 00:00~01:00 []");
    assert_eq!(one("월요일 밤 12시부터 1시까지", json!({ "weekday": "monday" })), "on 2026-12-29 00:00~01:00 []");
    assert_eq!(one("어제 새벽 12시부터 1시까지", json!({ "days_ago": 1 })), "on 2026-12-29 00:00~01:00 []");
    // The next midnight is still to come.
    assert_eq!(one("오늘 밤 12시부터 1시까지", json!({ "days_ago": 0 })), "on 2026-12-30 00:00~01:00 []");
    app.set_now("2026-12-30T00:30");
    assert_eq!(one("어제 밤 12시부터 1시까지", json!({ "days_ago": 1 })), "on 2026-12-29 00:00~01:00 []");
}

#[test]
fn counts_a_weekday_of_last_week_from_last_week() {
    let app = App::test("ko", NOW);
    let item = |quote: &str, more: Value| with(said(quote, "", "7:00", "8:00", "am"), more);
    let on = |day: &str| json!({ "weekday": day });
    let days = |text: &str, items: Vec<Value>| by_model(&app, text, items).iter().map(|r| r.replace(" 07:00~08:00", "")).collect::<Vec<_>>();
    assert_eq!(days("지난주 월요일에 수학", vec![item("지난주 월요일에 수학", on("monday"))]), ["on 2026-12-21 []"]);
    assert_eq!(days("I did math last week on Friday", vec![item("math last week on Friday", on("friday"))]), ["on 2026-12-25 []"]);
    // It holds for the days after it, also when the item does not quote it.
    assert_eq!(
        days("지난 주에는 월요일에 수학, 화요일에 영어, 어제는 과학, 월요일에 미술", vec![item("월요일에 수학", on("monday")), item("화요일에 영어", on("tuesday")), item("어제는 과학", json!({ "days_ago": 1 })), item("월요일에 미술", on("monday"))]),
        ["on 2026-12-21 []", "on 2026-12-22 []", "on 2026-12-29 []", "on 2026-12-28 []"]
    );
    assert_eq!(days("지난주 월요일에 수학, 이번 주 월요일에 영어", vec![item("지난주 월요일에 수학", on("monday")), item("이번 주 월요일에 영어", on("monday"))]), ["on 2026-12-21 []", "on 2026-12-28 []"]);
    // Which week is meant is not told: the person chooses.
    assert_eq!(days("지난주 금요일에 수학, 월요일에 영어", vec![item("지난주 금요일에 수학", on("friday")), item("월요일에 영어", on("monday"))])[1], "off 2026-12-21 [\"check.no_day\"]");
    assert_eq!(days("지지난주 월요일에 수학", vec![item("지지난주 월요일에 수학", on("monday"))]), ["off 2026-12-28 [\"check.no_day\"]"]);
    assert_eq!(days("지난주에 수학", vec![item("지난주에 수학", json!({}))]), ["off 2026-12-30 [\"check.no_day\"]"]);
}

#[test]
fn gives_the_reason_of_today_for_what_is_next() {
    let app = App::test("ko", NOW);
    let math = subject(&app, "수학", Some(180));
    entry(&app, Some(math), "2026-12-21", "09:00", 60);
    answers(&app, json!({ "line": "시작했어요", "did": [], "next": [{ "subject": math, "what": "이어서 풀기", "minutes": 30, "why": "" }] }));
    let week = json!({ "period": "custom", "from": "2026-12-21", "to": "2026-12-27" });
    call(&app, "review.write", week.clone());
    let why = || call(&app, "stats", week.clone())["review"]["next"][0]["why"].clone();
    assert_eq!(why(), "한 주 목표까지 3시간 남았어요");
    entry(&app, Some(math), "2026-12-29", "09:00", 60);
    assert_eq!(why(), "한 주 목표까지 2시간 남았어요");
    entry(&app, Some(math), "2026-12-29", "12:00", 240);
    assert_eq!(why(), "");
}

#[test]
fn refuses_numbers_that_are_not_whole() {
    let app = App::test("ko", NOW);
    let id = entry(&app, None, "2026-12-29", "09:00", 60)["entry"]["id"].as_i64().unwrap();
    let edit = |row: Value| json!({ "action": "update", "entries": [row] });
    assert!(refuses(&app, "edit_study_timer_entry", edit(json!({ "id": id.to_string(), "date": "2026-12-29", "from": "11:00", "minutes": 30 }))).contains("`id`"));
    assert!(refuses(&app, "edit_study_timer_entry", edit(json!({ "id": id, "minutes": 45.5 }))).contains("`minutes`"));
    let all = call(&app, "entries.list", json!({}));
    assert_eq!((&all["count"], &all["secs"]), (&json!(1), &json!(HOUR)));
    assert_eq!(tool(&app, "edit_study_timer_entry", edit(json!({ "id": id, "minutes": 45.0 })))["entries"][0]["minutes"], 45);
    draft_of(&app, vec![said("공부", "", "7:00", "8:00", "am")]);
    assert!(refuses(&app, "edit_study_timer_draft", json!({ "action": "update", "row": 0, "minutes": 45.5 })).contains("`minutes`"));
}

/// Runs in the time zone that `keeps_the_hour_that_comes_twice` sets.
#[test]
#[ignore]
fn in_new_york() {
    let app = App::test("ko", NOW);
    // 1 November 2026, 01:30:15 summer time, an hour before the clock shows 01:30 again.
    let first = 1_793_511_015;
    assert_eq!(clock::at(NaiveDate::from_ymd_opt(2026, 11, 1).unwrap(), 90), first - 15);
    for start in [first, first + HOUR] {
        let id = app.write(|c| crate::entries::add(c, None, "", (start, Some(start + 600)), "timer", false, "").map(Value::from)).unwrap();
        let save = |secs: i64| call(&app, "entry.save", json!({ "id": id, "date": "2026-11-01", "from": "01:30", "secs": secs, "memo": "m" }))["entry"]["start"].clone();
        assert_eq!(save(600), start);
        assert_eq!(save(1200), start - 15);
    }
}

#[test]
#[cfg(unix)]
fn keeps_the_hour_that_comes_twice() {
    let me = std::env::current_exe().unwrap();
    let ran = std::process::Command::new(me).env("TZ", "America/New_York").args(["--ignored", "--exact", "tests::in_new_york"]).output().unwrap();
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stdout));
}

#[test]
fn changes_only_the_run_that_the_screen_shows() {
    let app = App::test("ko", NOW);
    let (math, english) = (subject(&app, "수학", None), subject(&app, "영어", None));
    let shown = call(&app, "timer.start", json!({ "subject_id": math }))["entry"]["id"].clone();
    app.set_now("2026-12-30T10:20");
    call(&app, "timer.start", json!({ "subject_id": english, "memo": "단어" }));
    for (method, args) in [("timer.stop", json!({ "id": shown })), ("timer.discard", json!({ "id": shown })), ("timer.update", json!({ "id": shown, "time": "09:50" })), ("timer.update", json!({ "id": shown, "subject_id": null }))] {
        assert_eq!(fails(&app, method, args), "error.switched");
    }
    // What was being written goes to what it was written for.
    let v = call(&app, "timer.update", json!({ "id": shown, "memo": "문제집" }));
    assert_eq!((&v["entry"]["name"], &v["entry"]["memo"], &v["entry"]["secs"]), (&json!("수학"), &json!("문제집"), &json!(20 * MINUTE)));
    let run = state(&app)["running"].clone();
    assert_eq!((&run["name"], &run["memo"]), (&json!("영어"), &json!("단어")));
    call(&app, "timer.stop", json!({ "id": run["id"] }));
    assert_eq!(call(&app, "timer.update", json!({ "id": run["id"], "memo": "단어 2" }))["entry"]["memo"], "단어 2");
    call(&app, "entries.delete", json!({ "ids": [run["id"]] }));
    assert_eq!(fails(&app, "timer.update", json!({ "id": run["id"], "memo": "x" })), "error.gone");
}

#[test]
fn keeps_what_was_written_after_the_reading() {
    let app = App::test("ko", NOW);
    draft_of(&app, vec![said("공부", "", "7:00", "8:00", "am")]);
    call(&app, "draft.text", json!({ "text": "공부\n물리도 30분" }));
    assert_eq!(call(&app, "draft.apply", json!({}))["text"], "공부\n물리도 30분");
    let d = state(&app)["draft"].clone();
    assert_eq!((&d["state"], &d["text"], len(&d["rows"])), (&json!("none"), &json!("공부\n물리도 30분"), 0));
    draft_of(&app, vec![said("공부", "", "8:00", "9:00", "am")]);
    assert_eq!(call(&app, "draft.apply", json!({}))["text"], "");
    assert_eq!(state(&app)["draft"]["text"], "");
}

#[test]
fn shows_a_change_together_with_its_number() {
    let app = App::test("ko", NOW);
    let before = state(&app)["rev"].as_i64().unwrap();
    let other = app.clone();
    let writer = std::thread::spawn(move || (0..150).for_each(|n| drop(entry(&other, None, "2026-12-28", &format!("{:02}:{:02}", n / 60, n % 60), 1))));
    while !writer.is_finished() {
        let s = state(&app);
        assert_eq!(s["sums"]["week"], (s["rev"].as_i64().unwrap() - before) * MINUTE);
    }
    writer.join().unwrap();
}

#[test]
fn tells_an_assistant_when_numbers_hold_made_up_data() {
    let app = sample(NOW);
    let holds = |name: &str, args: Value| tool(&app, name, args)["sample"].clone();
    for day in ["2026-12-29", "2026-11-02"] {
        let period = json!({ "period": "custom", "from": day, "to": day });
        assert_eq!((holds("study_timer_stats", period.clone()), holds("study_timer_review", period)), (json!(day == "2026-12-29"), json!(day == "2026-12-29")));
    }
    assert_eq!(holds("study_timer_status", json!({})), true);
    call(&app, "sample.remove", json!({}));
    entry(&app, None, "2026-12-29", "09:00", 30);
    assert_eq!(holds("study_timer_status", json!({})), false);
    assert_eq!(holds("study_timer_stats", json!({})), false);
}
