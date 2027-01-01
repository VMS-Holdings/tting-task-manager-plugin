use crate::app::App;
use crate::course::Course;
use crate::day::{self, Now, date};
use crate::free::Slot;
use crate::item::Item;
use crate::mcp::Server;
use crate::rpc::lock;
use crate::semester::Semester;
use crate::{LANGS, contract, draft, find_app_env, free, plan, reader, tools, week};
use chrono::{NaiveDate, NaiveDateTime};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

mod calls;

fn try_call(app: &Arc<App>, method: &str, args: Value) -> Result<Value, String> {
    app.call(method, &args).map_err(|e| e.1)
}

fn call(app: &Arc<App>, method: &str, args: Value) -> Value {
    try_call(app, method, args).unwrap_or_else(|e| panic!("{method}: {e}"))
}

fn at(s: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").unwrap()
}

fn d(s: &str) -> NaiveDate {
    day::read(s).unwrap()
}

/// The app at a moment.
fn app(now: &str) -> Arc<App> {
    let app = App::test("ko");
    set(&app, now);
    app
}

fn set(app: &App, now: &str) {
    *lock(&app.clock) = Some(at(now));
}

/// The semester of the examples in the spec: week 1 starts on Monday 2027-03-01.
fn spring(now: &str) -> Arc<App> {
    let app = app(now);
    call(&app, "semester.create", json!({ "name": "봄", "start": "2027-03-02", "end": "2027-06-18" }));
    app
}

fn state(app: &Arc<App>) -> Value {
    call(app, "state", json!({}))
}

fn course(app: &Arc<App>, name: &str, times: &[(i64, &str, &str)]) -> i64 {
    let times: Vec<Value> = times.iter().map(|(day, start, end)| json!({ "day": day, "start": start, "end": end, "room": "" })).collect();
    let made = call(app, "course.create", json!({ "name": name, "times": times }));
    made["id"].as_i64().unwrap_or_else(|| panic!("{made}"))
}

fn item(app: &Arc<App>, v: Value) -> i64 {
    let made = call(app, "item.create", json!({ "items": [v] }));
    made["ids"][0].as_i64().unwrap_or_else(|| panic!("{made}"))
}

fn find<'a>(list: &'a Value, k: &str, v: impl Into<Value>) -> &'a Value {
    let v = v.into();
    list.as_array().unwrap().iter().find(|x| x[k] == v).unwrap_or_else(|| panic!("no {k} {v} in {list}"))
}

fn all(list: &Value, k: &str) -> Vec<Value> {
    list.as_array().unwrap().iter().map(|x| x[k].clone()).collect()
}

/// Puts `answer` in place of the app's model.
fn answers(app: &App, answer: Value) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer }))));
}

fn wait(app: &Arc<App>, id: i64) -> Value {
    for _ in 0..500 {
        let s = state(app);
        let one = find(&s["drafts"], "id", id);
        if one["state"] != "reading" {
            return one.clone();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("still reading");
}

fn read(app: &Arc<App>, text: &str, answer: Value) -> Value {
    answers(app, answer);
    let id = call(app, "draft.read", json!({ "text": text }))["id"].as_i64().unwrap();
    wait(app, id)
}

/// One item as the model gives it, with nothing said but `over`.
fn said(over: Value) -> Value {
    let base = json!({ "kind": "exam", "title": "중간고사", "course": null, "weight": null, "place": null, "scope": null, "memo": null, "year": null, "month": null, "day": null,
        "weeks": [], "weekday": null, "start": null, "end": null, "in_class": false, "quote": "중간고사" });
    crate::form::over(base, &over)
}

fn class(weekday: &str, start: &str, end: &str, quote: &str) -> Value {
    json!({ "weekday": weekday, "start": start, "end": end, "from_period": null, "to_period": null, "room": null, "quote": quote })
}

fn listed(name: &str, times: Vec<Value>) -> Value {
    json!({ "name": name, "teacher": null, "credits": null, "grading": null, "times": times })
}

fn keys(v: &Value) -> Vec<String> {
    v["checks"].as_array().unwrap().iter().map(|c| c["key"].as_str().unwrap().to_string()).collect()
}

// ---------- rule 1 ----------

#[test]
fn touching_classes_fit_and_overlapping_ones_do_not() {
    let app = spring("2027-03-10 09:00:00");
    let sea = course(&app, "해양생물학 입문", &[(1, "10:00", "12:00")]);
    course(&app, "통계", &[(1, "12:00", "13:00")]);
    let rev = call(&app, "rev", json!({}));
    let wrong = call(&app, "course.create", json!({ "name": "겹침", "times": [{ "day": 2, "start": "09:00", "end": "10:00" }, { "day": 1, "start": "09:00", "end": "10:01" }] }));
    assert_eq!(wrong["wrong"], json!([{ "field": "times", "row": 1, "key": "bad.overlap", "vars": { "name": "해양생물학 입문", "day": 1, "start": "10:00", "end": "12:00" } }]));
    let wrong = call(&app, "course.create", json!({ "name": "겹침", "times": [{ "day": 1, "start": "11:59", "end": "13:00" }] }));
    assert_eq!(wrong["wrong"][0]["key"], "bad.overlap");
    assert_eq!(call(&app, "rev", json!({})), rev);
    // Its own old time is not in the way, its other new time is.
    let moved = json!({ "id": sea, "times": [{ "day": 1, "start": "10:30", "end": "12:00" }] });
    assert_eq!(call(&app, "course.update", moved)["id"], sea);
    let twice = json!({ "id": sea, "times": [{ "day": 5, "start": "10:00", "end": "12:00" }, { "day": 5, "start": "11:00", "end": "13:00" }] });
    assert_eq!(call(&app, "course.update", twice)["wrong"][0]["vars"]["name"], "해양생물학 입문");
}

#[test]
fn a_preparation_over_a_class_is_saved_and_told() {
    let app = spring("2027-03-10 09:00:00");
    course(&app, "통계", &[(1, "14:00", "15:30")]);
    let made = call(&app, "item.create", json!({ "items": [{ "kind": "prep", "title": "복습", "date": "2027-03-15", "time": "15:00", "end_time": "16:00" }] }));
    assert_eq!(made["overlaps"], json!([{ "index": 0, "name": "통계", "day": 1, "start": "14:00", "end": "15:30" }]));
    let moved = call(&app, "item.update", json!({ "id": made["ids"][0], "time": "15:30", "end_time": "16:30" }));
    assert_eq!(moved["overlaps"], json!([]));
}

// ---------- rules 2 and 3 ----------

fn semester(start: &str, end: &str) -> Semester {
    Semester { start: d(start), end: d(end), ..Semester::usual(d(start)) }
}

#[test]
fn weeks_become_days() {
    let s = semester("2027-03-02", "2027-06-18");
    let of = |week, weekday| day::write(reader::of_week(&s, week, weekday));
    assert_eq!([of(8, 4), of(7, 4), of(12, 2), of(16, 2)], ["2027-04-22", "2027-04-15", "2027-05-18", "2027-06-15"]);
}

#[test]
fn a_day_without_its_year_falls_in_the_semester() {
    let s = semester("2026-09-01", "2027-01-15");
    assert_eq!(reader::guess_year(&s, 1, 8), date(2027, 1, 8));
    assert_eq!(reader::guess_year(&s, 8, 20), date(2026, 8, 20));
    assert_eq!(reader::guess_year(&s, 2, 30), None);
}

#[test]
fn periods_become_times() {
    let mut s = semester("2027-03-02", "2027-06-18");
    assert_eq!(reader::periods(&s, 3, 4), Some((11 * 60, 13 * 60)));
    s.period_minutes = 75;
    assert_eq!(reader::periods(&s, 2, 2), Some((10 * 60 + 15, 11 * 60 + 30)));
    assert_eq!(reader::periods(&s, 14, 14), None);
}

#[test]
fn an_item_gets_its_day_from_what_the_text_says() {
    let app = spring("2027-03-10 09:00:00");
    course(&app, "통계", &[(3, "14:00", "15:30"), (1, "14:00", "15:30")]);
    let text = "중간고사 통계";
    let one = |v: Value| read(&app, text, json!({ "courses": [], "items": [said(v)] }))["items"][0].clone();
    let i = one(json!({ "month": 4, "day": 21 }));
    assert_eq!((&i["date"], keys(&i)), (&json!("2027-04-21"), vec!["check.year".to_string()]));
    let i = one(json!({ "year": 2027, "month": 4, "day": 21, "start": "14:00", "end": "14:50" }));
    assert_eq!((&i["date"], &i["end_time"], keys(&i).len()), (&json!("2027-04-21"), &json!("14:50"), 0));
    // The end is in the text although the model left it out.
    for (quote, end) in [("시험 9:00 ~ 10:30", json!("10:30")), ("시험 09:00, 10:30", Value::Null), ("시험 09:00~08:00", Value::Null)] {
        let v = read(&app, quote, json!({ "courses": [], "items": [said(json!({ "month": 4, "day": 21, "start": "09:00", "quote": quote }))] }));
        assert_eq!(v["items"][0]["end_time"], end, "{quote}");
    }
    // The first class of the week, at the time of that class.
    let i = one(json!({ "weeks": [8], "course": "통계" }));
    assert_eq!((&i["date"], &i["time"], &i["end_time"]), (&json!("2027-04-19"), &json!("14:00"), &json!("15:30")));
    assert_eq!(keys(&i), ["check.week_class", "check.class_time"]);
    let i = one(json!({ "weeks": [8] }));
    assert_eq!((&i["date"], &i["time"], keys(&i)), (&json!("2027-04-23"), &Value::Null, vec!["check.week_friday".to_string()]));
    let i = one(json!({ "weeks": [8], "weekday": "thu", "in_class": true, "course": "통계" }));
    assert_eq!((&i["date"], &i["time"], &i["checks"][0]["vars"]), (&json!("2027-04-22"), &Value::Null, &json!({ "week": 8, "day": 4 })));
    // An exam without its day has to wait for one; an assignment can go in without.
    for (kind, key) in [("exam", "check.no_date"), ("task", "check.no_due")] {
        let i = one(json!({ "kind": kind, "weekday": "thu" }));
        assert_eq!((&i["date"], &i["on"], keys(&i)), (&Value::Null, &json!(false), vec![key.to_string()]));
    }
    assert!(one(json!({ "month": 2, "day": 30 }))["date"].is_null());
}

// ---------- rule 4 ----------

#[test]
fn minutes_left_are_rounded_up() {
    let app = spring("2027-03-08 11:45:00");
    course(&app, "해양", &[(1, "10:00", "12:00"), (3, "10:00", "11:00")]);
    let left = |now: &str| {
        set(&app, now);
        state(&app)["now_class"]["minutes_left"].clone()
    };
    assert_eq!([left("2027-03-08 11:45:00"), left("2027-03-08 11:45:30"), left("2027-03-08 11:59:59")], [json!(15), json!(15), json!(1)]);
    assert_eq!([left("2027-03-08 12:00:00"), left("2027-03-08 09:59:59")], [Value::Null, Value::Null]);
    let next = |now: &str| {
        set(&app, now);
        let n = state(&app)["next_class"].clone();
        (n["date"].clone(), n["days_left"].clone())
    };
    assert_eq!(next("2027-03-08 09:59:59"), (json!("2027-03-08"), json!(0)));
    assert_eq!(next("2027-03-08 12:00:00"), (json!("2027-03-10"), json!(2)));
    // No class outside the semester: week 1 has no Monday.
    assert_eq!(next("2027-03-01 08:00:00"), (json!("2027-03-03"), json!(2)));
    assert_eq!(next("2027-06-18 08:00:00"), (Value::Null, Value::Null));
}

#[test]
fn days_left_do_not_look_at_the_time() {
    let app = spring("2027-04-20 23:50:00");
    let id = item(&app, json!({ "kind": "task", "title": "보고서", "date": "2027-04-22", "time": "00:10" }));
    assert_eq!(find(&state(&app)["items"], "id", id)["days_left"], 2);
}

#[test]
fn groups_and_order_follow_the_clock() {
    // Wednesday of week 8.
    let app = spring("2027-04-21 12:00:00");
    let exam = |title: &str, date: &str, time: Value, end: Value| json!({ "kind": "exam", "title": title, "date": date, "time": time, "end_time": end });
    let task = |title: &str, date: Value, time: Value| json!({ "kind": "task", "title": title, "date": date, "time": time });
    call(&app, "item.create", json!({ "items": [
        task("old", json!("2027-04-20"), Value::Null), task("noon passed", json!("2027-04-21"), json!("11:59")), task("today", json!("2027-04-21"), Value::Null),
        task("now", json!("2027-04-21"), json!("12:00")), exam("exam over", "2027-04-21", json!("10:00"), json!("12:00")), exam("exam no end", "2027-04-21", json!("09:00"), Value::Null),
        task("sunday", json!("2027-04-25"), Value::Null), task("monday", json!("2027-04-26"), Value::Null), exam("later", "2027-05-03", Value::Null, Value::Null),
        task("free 1", Value::Null, Value::Null), task("free 2", Value::Null, json!("10:00")), { "kind": "prep", "title": "prep over", "date": "2027-04-21", "time": "10:00", "end_time": "11:00" },
        exam("a exam", "2027-04-26", Value::Null, Value::Null), exam("long ago", "2027-03-20", Value::Null, Value::Null)
    ] }));
    let s = state(&app);
    let shown: Vec<String> = s["items"].as_array().unwrap().iter().map(|i| format!("{}:{}", i["group"].as_str().unwrap(), i["title"].as_str().unwrap())).collect();
    assert_eq!(shown, ["overdue:old", "overdue:prep over", "overdue:noon passed", "this_week:exam no end", "this_week:now", "this_week:today", "this_week:sunday", "next_week:a exam", "next_week:monday",
        "later:later", "undated:free 2", "undated:free 1", "ended:exam over", "ended:long ago"]);
    assert_eq!(s["upcoming"].as_array().unwrap().len(), 5);
    let ids: Vec<Value> = all(&s["items"], "id");
    assert_eq!(s["upcoming"], json!(ids[..5]));
}

#[test]
fn an_assignment_without_a_deadline_never_gets_late() {
    let app = spring("2027-04-21 12:00:00");
    let id = item(&app, json!({ "title": "책 찾기", "time": "10:00" }));
    set(&app, "2027-06-01 12:00:00");
    let s = state(&app);
    let i = find(&s["items"], "id", id);
    assert_eq!((&i["kind"], &i["group"], &i["days_left"], &i["time"]), (&json!("task"), &json!("undated"), &Value::Null, &Value::Null));
    assert_eq!(s["upcoming"], json!([]));
    assert_eq!(try_call(&app, "plan", json!({ "id": id, "minutes": 60 })).unwrap_err(), "error.undated");
    let old = item(&app, json!({ "title": "지난 과제", "date": "2027-05-20" }));
    let recent = item(&app, json!({ "title": "이번 과제", "date": "2027-06-03" }));
    call(&app, "item.done", json!({ "ids": [id, old, recent], "done": true }));
    // Done on 1 June, so between the two.
    assert_eq!(all(&state(&app)["items"], "id"), [json!(recent), json!(id), json!(old)]);
    call(&app, "item.done", json!({ "ids": [id], "done": false }));
    assert_eq!(find(&state(&app)["items"], "id", id)["group"], "undated");
}

#[test]
fn taking_the_deadline_away_keeps_the_preparations() {
    let app = spring("2027-04-21 12:00:00");
    let id = item(&app, json!({ "title": "보고서", "date": "2027-05-20", "time": "18:00" }));
    item(&app, json!({ "kind": "prep", "title": "초안", "date": "2027-05-19", "time": "18:00", "end_time": "19:00", "prep_of": id }));
    call(&app, "item.update", json!({ "id": id, "date": null }));
    let s = state(&app);
    let i = find(&s["items"], "id", id);
    assert_eq!((&i["date"], &i["time"], &i["preps"]), (&Value::Null, &Value::Null, &json!(1)));
    assert_eq!(call(&app, "item.update", json!({ "id": id, "kind": "exam" }))["wrong"][0]["key"], "bad.date");
    assert_eq!(call(&app, "item.delete", json!({ "ids": [id] }))["items"], 2);
}

// ---------- rule 5 ----------

fn a_course(times: &[(i64, i64, i64)]) -> Course {
    let s = semester("2027-03-02", "2027-06-18");
    let times = times.iter().map(|&(day, start, end)| crate::course::Time { day, start, end, room: String::new() }).collect();
    Course { times, ..crate::course::blank(&s, &[]) }
}

fn spans(slots: &[Slot]) -> Vec<String> {
    slots.iter().map(|x| format!("{} {}-{}", x.date.format("%m-%d"), day::write_time(x.start), day::write_time(x.end))).collect()
}

#[test]
fn free_time_is_what_classes_leave() {
    let s = semester("2027-03-02", "2027-06-18");
    let courses = [a_course(&[(1, 600, 720), (1, 840, 930)])];
    let now = Now::at(at("2027-03-05 12:00:00"));
    let monday = d("2027-03-08");
    let slots = free::between(&s, &courses, &[], monday, monday, None, &now);
    assert_eq!(spans(&slots), ["03-08 09:00-10:00", "03-08 12:00-14:00", "03-08 15:30-22:00"]);
    assert_eq!(slots.iter().map(Slot::minutes).sum::<i64>(), 570);
}

#[test]
fn free_time_ends_at_the_deadline_and_starts_after_now() {
    let s = semester("2027-03-02", "2027-06-18");
    let one = |kind: &str, time: Option<i64>| Item { kind: kind.into(), date: Some(d("2027-03-09")), time, ..Item::blank(1) };
    let before = |i: &Item, others: &[Item]| spans(&free::before(&s, &[], others, i, &Now::at(at("2027-03-08 20:01:00"))));
    assert_eq!(before(&one("task", Some(600)), &[]), ["03-08 20:30-22:00", "03-09 09:00-10:00"]);
    assert_eq!(before(&one("task", None), &[]), ["03-08 20:30-22:00", "03-09 09:00-22:00"]);
    assert_eq!(before(&one("exam", None), &[]), ["03-08 20:30-22:00"]);
    // An exam without an end takes an hour. What is left under 30 minutes is no free time.
    assert_eq!(before(&one("task", None), &[one("exam", Some(560))]), ["03-08 20:30-22:00", "03-09 10:20-22:00"]);
    let far = Item { date: Some(d("2027-05-20")), ..one("task", None) };
    assert_eq!(spans(&free::before(&s, &[], &[], &far, &Now::at(at("2027-03-08 20:00:00")))).first().unwrap(), "04-29 09:00-22:00");
    // More than 60: the longest 60, by day.
    let every_day: Vec<(i64, i64, i64)> = (1..=7).flat_map(|day| [(day, 600, 660), (day, 720, 780), (day, 840, 900)]).collect();
    let many = free::before(&s, &[a_course(&every_day)], &[], &far, &Now::at(at("2027-03-08 20:00:00")));
    assert_eq!(many.len(), 60);
    assert!(many.is_sorted_by_key(|x| (x.date, x.start)) && many.iter().filter(|x| x.minutes() == 7 * 60).count() == 22);
}

// ---------- rules 6, 7 and 8 ----------

#[test]
fn names_are_the_same_without_spaces_and_case() {
    let app = spring("2027-03-10 09:00:00");
    course(&app, "해양 생물학 입문", &[]);
    course(&app, "Biology 1", &[]);
    for name in ["해양생물학 입문", " biology1 "] {
        assert_eq!(call(&app, "course.create", json!({ "name": name }))["wrong"][0]["key"], "bad.same_name");
    }
    assert_eq!(call(&app, "course.create", json!({ "name": " " }))["wrong"][0]["key"], "bad.name");
}

#[test]
fn the_grid_grows_with_what_is_in_it() {
    let s = semester("2027-03-02", "2027-06-18");
    let now = Now::at(at("2027-03-10 09:00:00"));
    let hours = |courses: &[Course], items: &[Item]| {
        let w = week::week(&s, courses, items, d("2027-03-10"), &now);
        (w["from_hour"].as_i64().unwrap(), w["to_hour"].as_i64().unwrap(), w["days"].as_array().unwrap().iter().filter(|d| d["shown"] == true).count())
    };
    assert_eq!(hours(&[], &[]), (9, 18, 5));
    assert_eq!(hours(&[a_course(&[(1, 510, 600), (4, 1080, 1210)])], &[]), (8, 21, 5));
    let prep = Item { kind: "prep".into(), date: Some(d("2027-03-13")), time: Some(420), end: Some(1320), ..Item::blank(1) };
    assert_eq!(hours(&[], &[prep]), (7, 22, 6));
    assert_eq!(hours(&[a_course(&[(7, 600, 660)])], &[]), (9, 18, 6));
}

#[test]
fn weeks_outside_the_semester_have_no_classes() {
    let app = spring("2027-03-10 09:00:00");
    course(&app, "통계", &[(1, "14:00", "15:30")]);
    let week = |day: &str| {
        let w = call(&app, "state", json!({ "week": day }))["week"].clone();
        (w["phase"].clone(), w["number"].clone(), w["days"][0]["classes"].as_array().unwrap().len())
    };
    assert_eq!(week("2027-02-28"), (json!("before"), Value::Null, 0));
    // The semester starts on this Tuesday.
    assert_eq!(week("2027-03-01"), (json!("in"), json!(1), 0));
    assert_eq!(week("2027-06-18"), (json!("in"), json!(16), 1));
    assert_eq!(week("2027-06-21"), (json!("after"), Value::Null, 0));
}

#[test]
fn credits_add_up() {
    let app = app("2027-03-10 09:00:00");
    call(&app, "sample.load", json!({}));
    assert_eq!(state(&app)["credits"], 12.0);
}

// ---------- what is saved ----------

#[test]
fn refuses_wrong_values_and_saves_nothing() {
    let app = spring("2027-03-10 09:00:00");
    let wrong = |method: &str, args: Value| all(&call(&app, method, args)["wrong"], "key");
    assert_eq!(wrong("semester.create", json!({ "name": "", "start": "2027-03-02", "end": "2027-03-01", "period_minutes": 20 })), ["bad.name", "bad.date_order", "bad.period"]);
    assert_eq!(wrong("semester.create", json!({ "name": "a", "start": "2027-03-02", "end": "2028-03-03" })), ["bad.date_long"]);
    assert_eq!(wrong("semester.create", json!({ "name": "a", "study_from": "22:00", "study_to": "09:00" })), ["bad.time_order"]);
    assert_eq!(wrong("course.create", json!({ "name": "a", "credits": 1.3, "color": "pink", "times": [{ "day": 8, "start": "09:00", "end": "10:00" }] })), ["bad.credits", "bad.color", "bad.time"]);
    assert_eq!(wrong("course.create", json!({ "name": "a", "times": [{ "day": 1, "start": "10:00", "end": "10:00" }] })), ["bad.time_order"]);
    let many: Vec<Value> = (0..15).map(|n| json!({ "day": 1, "start": format!("{n:02}:00"), "end": format!("{n:02}:30") })).collect();
    assert_eq!(wrong("course.create", json!({ "name": "a", "times": many })), ["bad.times_many"]);
    let items = json!({ "items": [{ "title": "ok" }, { "kind": "exam", "title": "시험" }, { "kind": "prep", "title": "준비", "date": "2027-03-11" }, { "title": "", "date": "2027-02-30", "weight": 101 }, { "kind": "x", "title": "x" }] });
    let v = call(&app, "item.create", items)["wrong"].clone();
    let got: Vec<(i64, &str)> = v.as_array().unwrap().iter().map(|w| (w["index"].as_i64().unwrap(), w["key"].as_str().unwrap())).collect();
    assert_eq!(got, [(1, "bad.date"), (2, "bad.time"), (2, "bad.time"), (3, "bad.title"), (3, "bad.date"), (3, "bad.weight"), (4, "bad.kind")]);
    let s = state(&app);
    assert_eq!((s["courses"].as_array().unwrap().len(), s["items"].as_array().unwrap().len()), (0, 0));
    for method in ["course.update", "course.delete", "item.update", "semester.select", "semester.delete", "draft.apply", "draft.undo", "draft.text", "plan"] {
        assert_eq!(try_call(&app, method, json!({ "id": 999 })).unwrap_err(), "error.gone", "{method}");
    }
}

#[test]
fn long_texts_are_cut_and_colors_take_turns() {
    let app = spring("2027-03-10 09:00:00");
    course(&app, &"가".repeat(90), &[]);
    course(&app, "둘", &[]);
    let s = state(&app);
    assert_eq!(s["courses"][0]["name"].as_str().unwrap().chars().count(), 80);
    assert_eq!(all(&s["courses"], "color"), ["blue", "coral"]);
    let id = s["courses"][0]["id"].clone();
    call(&app, "course.update", json!({ "id": id, "color": "ink" }));
    course(&app, "셋", &[]);
    assert_eq!(state(&app)["courses"][2]["color"], "blue");
}

#[test]
fn a_semester_goes_with_all_it_holds() {
    let app = spring("2027-03-10 09:00:00");
    let first = state(&app)["semester"]["id"].clone();
    let c = course(&app, "통계", &[]);
    item(&app, json!({ "title": "과제", "course": c }));
    let second = call(&app, "semester.create", json!({ "name": "대안", "start": "2027-03-01", "end": "2027-06-18" }))["id"].clone();
    assert_eq!(state(&app)["semester"]["id"], second);
    assert_eq!(state(&app)["courses"], json!([]));
    // An item cannot point into another semester.
    assert_eq!(call(&app, "item.create", json!({ "items": [{ "title": "x", "course": c }] }))["wrong"][0]["key"], "bad.course");
    let listed = state(&app);
    let one = find(&listed["semesters"], "id", first.clone());
    assert_eq!((&one["courses"], &one["items"]), (&json!(1), &json!(1)));
    call(&app, "semester.delete", json!({ "id": second }));
    assert_eq!(state(&app)["semester"]["id"], first);
    assert_eq!(call(&app, "course.delete", json!({ "id": c }))["items"], 1);
    call(&app, "semester.delete", json!({ "id": first }));
    let s = state(&app);
    assert_eq!((&s["semester"], &s["week"], &s["new_semester"]["end"]), (&Value::Null, &Value::Null, &json!("2027-06-25")));
}

// ---------- reading ----------

#[test]
fn leaves_out_what_is_not_in_the_text() {
    let app = spring("2027-03-10 09:00:00");
    let text = "통계의 기초\n월 14:00 ~\n 15:30\n중간고사 4월 21일";
    let times = vec![class("mon", "14:00", "15:30", "월 14:00 ~ 15:30"), class("wed", "14:00", "15:30", "수 14:00~15:30")];
    let answer = json!({ "courses": [listed("통계의 기초", times)], "items": [said(json!({ "month": 4, "day": 21, "quote": "중간고사 4월21일" })), said(json!({ "title": "기말고사", "quote": "기말고사" })), said(json!({ "quote": "" }))] });
    let v = read(&app, text, answer);
    assert_eq!((v["courses"][0]["times"].as_array().unwrap().len(), v["items"].as_array().unwrap().len(), &v["dropped"]), (1, 1, &json!(3)));
    assert_eq!(v["head"], "통계의 기초 월 14:00 ~ 15:30 중간고사 4월 21일");
}

#[test]
fn weekly_work_becomes_one_for_each_week() {
    let app = spring("2027-03-10 09:00:00");
    let weeks: Vec<i64> = (2..=14).collect();
    let answer = json!({ "courses": [], "items": [said(json!({ "title": "퀴즈", "weight": 10, "weeks": weeks, "weekday": "fri", "quote": "매주 금요일 퀴즈" }))] });
    let v = read(&app, "매주 금요일 퀴즈 (2~14주차)", answer);
    assert_eq!(v["items"].as_array().unwrap().len(), 13);
    assert_eq!((&v["items"][0]["title"], &v["items"][0]["date"], &v["items"][12]["date"]), (&json!("퀴즈 (2주차)"), &json!("2027-03-12"), &json!("2027-06-04")));
    // 10% is what the 13 are worth together.
    assert_eq!(v["items"][0]["weight"], Value::Null);
    let many = vec![said(json!({ "title": "퀴즈", "weeks": (1..=16).collect::<Vec<_>>(), "quote": "퀴즈" })); 5];
    assert_eq!(read(&app, "퀴즈", json!({ "courses": [], "items": many }))["items"].as_array().unwrap().len(), 60);
}

#[test]
fn values_out_of_bounds_are_left_empty() {
    let app = spring("2027-03-10 09:00:00");
    let mut odd = listed("통계", vec![class("mon", "25:00", "26:00", "월 3~4교시"), json!({ "weekday": "tue", "start": null, "end": null, "from_period": 3, "to_period": 4, "room": null, "quote": "월 3~4교시" })]);
    odd["credits"] = json!(99);
    let answer = json!({ "courses": [odd], "items": [said(json!({ "kind": "task", "title": "과제", "month": 4, "day": 2, "weight": 300, "end": "24:00", "scope": "1장", "quote": "월" }))] });
    let v = read(&app, "통계 월 3~4교시", answer);
    let c = &v["courses"][0];
    assert_eq!((&c["credits"], &c["times"][0]["start"]), (&Value::Null, &Value::Null));
    assert_eq!((&c["times"][1]["start"], &c["times"][1]["end"], &c["times"][1]["checks"]), (&json!("11:00"), &json!("13:00"), &json!([{ "key": "check.period", "vars": { "from": 3, "to": 4 } }])));
    let i = &v["items"][0];
    assert_eq!((&i["weight"], &i["time"], &i["end_time"], &i["scope"]), (&Value::Null, &json!("23:59"), &Value::Null, &json!("")));
    // A time that is missing is asked for, not lost.
    let wrong = call(&app, "draft.apply", json!({ "id": v["id"] }));
    assert_eq!(wrong["wrong"], json!([{ "of": "course", "n": 1, "field": "times", "row": 0, "key": "bad.time", "vars": {} }]));
}

#[test]
fn a_course_that_is_there_is_only_filled() {
    let app = spring("2027-03-10 09:00:00");
    let id = course(&app, "통계의 기초", &[(1, "14:00", "15:30")]);
    call(&app, "course.update", json!({ "id": id, "teacher": "남누리" }));
    let exam = item(&app, json!({ "kind": "exam", "title": "중간", "course": id, "date": "2027-04-21" }));
    let task = item(&app, json!({ "title": "문제 풀이", "course": id }));
    let mut one = listed("통계의기초", vec![class("tue", "14:00", "15:30", "화")]);
    one["teacher"] = json!("다른 사람");
    one["grading"] = json!("기말 100%");
    let of = |v: Value| crate::form::over(said(json!({ "course": "통계의 기초", "quote": "화" })), &v);
    let answer = json!({ "courses": [one], "items": [
        of(json!({ "title": "중간고사", "month": 4, "day": 21 })), of(json!({ "month": 4, "day": 22 })),
        of(json!({ "kind": "task", "title": "문제풀이" })), of(json!({ "kind": "task", "title": "다른 과제" }))] });
    let v = read(&app, "화", answer);
    let c = &v["courses"][0];
    assert_eq!((&c["exists"], &c["differ"], &c["times_do"], &c["times"][0]["conflict"]), (&json!(id), &json!(true), &json!("keep"), &Value::Null));
    assert_eq!(all(&v["items"], "exists"), [true, false, true, false]);
    assert_eq!(all(&v["items"], "on"), [false, true, false, false]);
    assert_eq!(call(&app, "draft.apply", json!({ "id": v["id"] })), json!({ "courses": 0, "changed": 1, "tasks": 0, "exams": 1 }));
    let s = state(&app);
    let c = find(&s["courses"], "id", id);
    assert_eq!((&c["teacher"], &c["grading"], &c["times"][0]["day"], &c["items"]), (&json!("남누리"), &json!("기말 100%"), &json!(1), &json!(3)));
    assert!(s["past"][0]["made"] == json!({ "courses": 0, "changed": 1, "tasks": 0, "exams": 1 }) && exam > 0 && task > 0);
}

#[test]
fn replaced_times_go_back_unless_changed_or_taken() {
    let app = spring("2027-03-10 09:00:00");
    let id = course(&app, "통계", &[(1, "14:00", "15:30")]);
    let answer = json!({ "courses": [listed("통계", vec![class("tue", "14:00", "15:30", "화")])], "items": [] });
    let v = read(&app, "화", answer);
    call(&app, "draft.update", json!({ "id": v["id"], "courses": [{ "n": 1, "times_do": "replace" }] }));
    let day = || state(&app)["courses"][0]["times"][0]["day"].clone();
    let apply = || call(&app, "draft.apply", json!({ "id": v["id"] }));
    apply();
    assert_eq!(day(), 2);
    call(&app, "draft.undo", json!({ "id": v["id"] }));
    assert_eq!(day(), 1);
    // Another course took the old place.
    apply();
    let other = course(&app, "새 과목", &[(1, "15:00", "16:00")]);
    assert_eq!(call(&app, "draft.undo_check", json!({ "id": v["id"] }))["times_kept"], json!(["통계"]));
    assert_eq!(call(&app, "draft.undo", json!({ "id": v["id"] }))["times_kept"], json!(["통계"]));
    assert_eq!(day(), 2);
    call(&app, "course.delete", json!({ "id": other }));
    call(&app, "course.update", json!({ "id": id, "times": [{ "day": 1, "start": "14:00", "end": "15:30" }] }));
    // The person moved it after the draft did.
    apply();
    call(&app, "course.update", json!({ "id": id, "times": [{ "day": 5, "start": "14:00", "end": "15:30" }] }));
    assert_eq!(call(&app, "draft.undo", json!({ "id": v["id"] }))["times_kept"], json!([]));
    assert_eq!(day(), 5);
}

#[test]
fn a_replaced_course_is_counted_as_changed() {
    let app = spring("2027-03-10 09:00:00");
    course(&app, "국제정치학", &[(1, "10:00", "12:00")]);
    let v = read(&app, "국제정치학 월 09:00-10:00", json!({ "courses": [listed("국제정치학", vec![class("mon", "09:00", "10:00", "월 09:00-10:00")])], "items": [] }));
    call(&app, "draft.update", json!({ "id": v["id"], "courses": [{ "n": 1, "times_do": "replace" }] }));
    let made = json!({ "courses": 0, "changed": 1, "tasks": 0, "exams": 0 });
    assert_eq!(call(&app, "draft.apply", json!({ "id": v["id"] })), made);
    assert_eq!(state(&app)["past"][0]["made"], made);
}

#[test]
fn a_room_code_in_the_line_is_kept() {
    let app = spring("2027-03-10 09:00:00");
    for (name, line, room) in [("미술사", "미술사 교101 화 15:00-16:30", "교101"), ("물리101", "물리101 화 15:00-16:30", ""), ("채플", "채플 월3 (공학관204호)", "공학관204호"), ("체육", "체육 3학점 화 15:00", "")] {
        let v = read(&app, line, json!({ "courses": [listed(name, vec![class("tue", "15:00", "16:30", line)])], "items": [] }));
        assert_eq!(v["courses"][0]["times"][0]["room"], room, "{line}");
    }
}

#[test]
fn what_was_not_taken_is_told() {
    let app = spring("2027-03-10 09:00:00");
    course(&app, "기타 동아리", &[(4, "18:00", "20:00")]);
    let v = read(&app, "미술사 화 15:00-16:30\n알바 토 10:00-14:00", json!({ "courses": [listed("미술사", vec![class("tue", "15:00", "16:30", "미술사 화 15:00-16:30")])], "items": [] }));
    assert_eq!((&v["state"], &v["missed_lines"], &v["courses"][0]["name_in_text"]), (&json!("ready"), &json!(["알바 토 10:00-14:00"]), &json!(true)));
    let v = read(&app, "금 16:00-17:00 동아리 총회", json!({ "courses": [], "items": [] }));
    assert_eq!((&v["error"], &v["missed_lines"]), (&json!("error.empty"), &json!(["금 16:00-17:00 동아리 총회"])));
}

#[test]
fn a_course_that_only_shares_a_word_is_a_new_one() {
    let app = spring("2027-03-10 09:00:00");
    for (n, name) in ["기타 동아리", "통계의 기초", "Guitar Club", "Operating Systems"].into_iter().enumerate() {
        course(&app, name, &[(n as i64 + 1, "18:00", "20:00")]);
    }
    for (taken_for, line, name) in [
        ("기타 동아리", "금 16:00-17:00 동아리 총회", "동아리 총회"),
        ("동아리", "금 16:00-17:00 동아리 총회", "동아리 총회"),
        ("Guitar Club", "Book Club Fri 4:00-5:00 PM B12", "Book Club"),
        ("기타 동아리", "동아리 금 16:00-17:00", "기타 동아리"),
        ("통계의 기초", "통계 수업 금 16:00-17:00", "통계의 기초"),
        ("통계의 기초", "기초 통계 금 16:00-17:00", "통계의 기초"),
        ("Operating Systems", "OS Fri 16:00-17:00", "Operating Systems"),
    ] {
        let v = read(&app, line, json!({ "courses": [listed(taken_for, vec![class("fri", "16:00", "17:00", line)])], "items": [] }));
        let c = &v["courses"][0];
        let new = name != taken_for;
        assert_eq!((&c["name"], &c["exists"].is_null(), &c["name_in_text"]), (&json!(name), &new, &json!(new)), "{line}");
    }
}

#[test]
fn an_overlap_has_to_be_settled_first() {
    let app = spring("2027-03-10 09:00:00");
    course(&app, "통계", &[(1, "14:00", "15:30")]);
    let answer = json!({ "courses": [listed("가", vec![class("mon", "15:00", "16:00", "월"), class("wed", "10:00", "11:00", "수")]), listed("나", vec![class("wed", "10:30", "12:00", "수")])], "items": [] });
    let v = read(&app, "월 수", answer);
    assert_eq!((&v["blocked"], &v["courses"][0]["times"][0]["conflict"]["name"], &v["courses"][1]["times"][0]["conflict"]["name"]), (&json!(true), &json!("통계"), &json!("가")));
    let id = &v["id"];
    let wrong = call(&app, "draft.apply", json!({ "id": id }));
    assert_eq!((wrong["wrong"].as_array().unwrap().len(), &wrong["wrong"][0]["vars"]["name"]), (3, &json!("통계")));
    assert_eq!(state(&app)["courses"].as_array().unwrap().len(), 1);
    let mut times = v["courses"][0]["times"].clone();
    times[0]["on"] = json!(false);
    times[1]["start"] = json!("09:00");
    times[1]["end"] = json!("10:30");
    let v = call(&app, "draft.update", json!({ "id": id, "courses": [{ "n": 1, "times": times }] }));
    assert_eq!((&v["blocked"], &v["courses"][0]["times"][1]["quote"]), (&json!(false), &json!("수")));
    assert_eq!(call(&app, "draft.apply", json!({ "id": id }))["courses"], 2);
}

#[test]
fn reads_twice_then_keeps_the_text() {
    let app = spring("2027-03-10 09:00:00");
    let tries = Arc::new(AtomicUsize::new(0));
    let n = tries.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        n.fetch_add(1, Ordering::Relaxed);
        Err("no answer".into())
    }));
    let id = call(&app, "draft.read", json!({ "text": " 중간고사 " }))["id"].as_i64().unwrap();
    let v = wait(&app, id);
    assert_eq!((&v["state"], &v["error"], tries.load(Ordering::Relaxed)), (&json!("failed"), &json!("error.model"), 2));
    assert_eq!(call(&app, "draft.text", json!({ "id": id }))["text"], "중간고사");
    answers(&app, json!({ "courses": [], "items": [] }));
    call(&app, "draft.again", json!({ "id": id }));
    assert_eq!(wait(&app, id)["error"], "error.empty");
    answers(&app, json!({ "courses": [], "items": [said(json!({ "month": 4, "day": 21 }))] }));
    call(&app, "draft.again", json!({ "id": id }));
    assert_eq!(wait(&app, id)["state"], "ready");
    assert_eq!(try_call(&app, "draft.read", json!({ "text": " " })).unwrap_err(), "error.nothing");
    assert_eq!(try_call(&app, "draft.read", json!({ "text": "가".repeat(20_001) })).unwrap_err(), "error.too_long");
}

/// The model answers only once the returned sender says so, and tells when it is asked.
fn held(app: &App) -> (std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>) {
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let (asking, asked) = std::sync::mpsc::channel::<()>();
    let rx = std::sync::Mutex::new(rx);
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        let rx = lock(&rx);
        let _ = asking.send(());
        let _ = rx.recv();
        Ok(json!({ "value": { "courses": [], "items": [said(json!({ "month": 4, "day": 21 }))] } }))
    }));
    (tx, asked)
}

#[test]
fn a_stopped_reading_changes_nothing() {
    let app = spring("2027-03-10 09:00:00");
    let (answer, asked) = held(&app);
    let id = call(&app, "draft.read", json!({ "text": "중간고사" }))["id"].as_i64().unwrap();
    asked.recv().unwrap();
    assert_eq!(try_call(&app, "draft.read", json!({ "text": "다른 글" })).unwrap_err(), "error.reading");
    call(&app, "draft.stop", json!({ "id": id }));
    let v = wait(&app, id);
    assert_eq!((&v["state"], &v["error"]), (&json!("failed"), &json!("error.stopped")));
    // The answer of the first reading does not end the second.
    call(&app, "draft.again", json!({ "id": id }));
    answer.send(()).unwrap();
    asked.recv().unwrap();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(all(&state(&app)["drafts"], "state"), ["reading"]);
    call(&app, "draft.delete", json!({ "id": id }));
    drop(answer);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(state(&app)["drafts"], json!([]));
}

#[test]
fn only_the_app_closes_a_reading_that_was_left() {
    let app = spring("2027-03-10 09:00:00");
    let (answer, _asked) = held(&app);
    let id = call(&app, "draft.read", json!({ "text": "중간고사" }))["id"].as_i64().unwrap();
    let path = app.env().db;
    let dir = path.parent().unwrap();
    std::fs::copy(&path, dir.join("class_timetable.sqlite")).unwrap();
    let other = Server(App::alone(dir.into(), Path::new(env!("CARGO_MANIFEST_DIR"))));
    let seen = other.call("class_timetable_drafts", &json!({}));
    assert!(seen["content"][1]["text"].as_str().unwrap().contains("\"state\":\"reading\""), "{seen}");
    let host = json!({ "host": { "data_dir": dir, "db_path": path, "lang": "ko", "dir": env!("CARGO_MANIFEST_DIR"), "config": {} } });
    assert!(app.handle("activate", &host).unwrap()["tools"].as_array().unwrap().len() > 5);
    assert_eq!(wait(&app, id)["error"], "error.closed");
    drop(answer);
}

#[test]
fn the_last_try_must_have_time_to_answer() {
    assert_eq!(reader::time_left(None, 500), Some(90));
    assert_eq!([0, 5, 60, 90, 95, 96, 200].map(|spent| reader::time_left(Some(110), spent)), [Some(90), Some(90), Some(50), Some(20), Some(15), None, None]);
}

// ---------- the sample syllabus ----------

/// What the model says about the sample syllabus.
fn stars() -> Value {
    let line = "수업: 화, 목 10:00~11:30 / 천문관 302호";
    let time = |day: &str| crate::form::over(class(day, "10:00", "11:30", line), &json!({ "room": "천문관 302호" }));
    let of = |v: Value| crate::form::over(said(json!({ "course": "별자리와 신화" })), &v);
    json!({ "courses": [{ "name": "별자리와 신화", "teacher": "한여울", "credits": 3, "grading": "중간고사 30%, 기말고사 35%, 과제 25%, 출석 10%", "times": [time("tue"), time("thu")] }], "items": [
        of(json!({ "kind": "task", "title": "관측 일지", "weeks": [7], "weekday": "thu", "start": "23:59", "quote": "7주차 목요일 밤 11시 59분까지 관측 일지 제출" })),
        of(json!({ "weight": 30, "scope": "1~7주차", "weeks": [8], "weekday": "thu", "in_class": true, "quote": "8주차  중간고사 (목요일 수업 시간, 범위: 1~7주차)" })),
        of(json!({ "kind": "task", "title": "신화 비교 보고서", "memo": "A4 3쪽", "weeks": [12], "weekday": "tue", "quote": "12주차  화요일까지 신화 비교 보고서 제출 (A4 3쪽)" })),
        of(json!({ "title": "기말고사", "weight": 35, "scope": "9~15주차", "weeks": [16], "weekday": "tue", "start": "10:00", "end": "11:30", "quote": "16주차  기말고사 (화요일 10:00~11:30, 범위: 9~15주차)" }))] })
}

#[test]
fn the_sample_syllabus_is_read_put_in_and_taken_out() {
    let app = app("2027-04-07 11:00:00");
    call(&app, "sample.load", json!({}));
    let s = state(&app);
    assert_eq!((&s["semester"]["start"], &s["week"]["number"], &s["sample_hint"]), (&json!("2027-03-01"), &json!(6), &json!(true)));
    let v = read(&app, s["sample_text"].as_str().unwrap(), stars());
    let c = &v["courses"][0];
    assert_eq!((&c["credits"], c["times"].as_array().unwrap().len(), &v["blocked"], &v["dropped"]), (&json!(3.0), 2, &json!(false), &json!(0)));
    let shown = |i: &Value| json!([i["kind"], i["title"], i["date"], i["time"], i["end_time"], i["weight"], i["on"]]);
    assert_eq!(v["items"].as_array().unwrap().iter().map(shown).collect::<Vec<_>>(), [
        json!(["task", "관측 일지", "2027-04-15", "23:59", null, null, true]),
        json!(["exam", "중간고사", "2027-04-22", "10:00", "11:30", 30.0, true]),
        json!(["task", "신화 비교 보고서", "2027-05-18", null, null, null, true]),
        json!(["exam", "기말고사", "2027-06-15", "10:00", "11:30", 35.0, true])]);
    let s = state(&app);
    assert_eq!((&s["sample_text"], &s["sample_hint"], &s["ready"]), (&Value::Null, &json!(false), &json!(1)));

    let id = &v["id"];
    assert_eq!(call(&app, "draft.apply", json!({ "id": id })), json!({ "courses": 1, "changed": 0, "tasks": 2, "exams": 2 }));
    let s = state(&app);
    assert_eq!((&s["credits"], &s["past"][0]["made"]["exams"], &s["drafts"]), (&json!(15.0), &json!(2), &json!([])));
    let exam = find(&s["items"], "title", "중간고사").clone();
    assert_eq!(exam["course"], find(&s["courses"], "name", "별자리와 신화")["id"]);
    assert_eq!(try_call(&app, "draft.apply", json!({ "id": id })).unwrap_err(), "error.gone");

    // A preparation the person added for one of them goes too.
    item(&app, json!({ "kind": "prep", "title": "복습", "date": "2027-04-20", "time": "18:00", "end_time": "19:00", "prep_of": exam["id"] }));
    let would = json!({ "courses": 1, "items": 5, "kept": 0, "times_kept": [] });
    assert_eq!(call(&app, "draft.undo_check", json!({ "id": id })), would);
    assert_eq!(state(&app)["credits"], 15.0);
    assert_eq!(call(&app, "draft.undo", json!({ "id": id })), would);
    let s = state(&app);
    assert_eq!((&s["credits"], s["items"].as_array().unwrap().len(), &s["drafts"][0]["state"]), (&json!(12.0), 7, &json!("ready")));
}

#[test]
fn taking_out_leaves_what_the_person_did() {
    let app = spring("2027-03-10 09:00:00");
    let there = course(&app, "통계", &[]);
    let mut stats = listed("통계", vec![]);
    stats["teacher"] = json!("남누리");
    stats["grading"] = json!("기말 100%");
    let answer = json!({ "courses": [listed("새 과목", vec![class("tue", "10:00", "11:00", "화")]), stats], "items": [said(json!({ "kind": "task", "title": "날짜 없는 과제", "course": "새 과목", "quote": "화" }))] });
    let v = read(&app, "화", answer);
    let id = &v["id"];
    assert_eq!(v["items"][0]["on"], false);
    let v = call(&app, "draft.update", json!({ "id": id, "items": [{ "n": 1, "on": true }] }));
    assert_eq!(v["items"][0]["on"], true);
    assert_eq!(call(&app, "draft.apply", json!({ "id": id })), json!({ "courses": 1, "changed": 1, "tasks": 1, "exams": 0 }));
    let s = state(&app);
    let made = find(&s["courses"], "name", "새 과목")["id"].clone();
    let own = item(&app, json!({ "title": "내 과제", "course": made }));
    call(&app, "course.update", json!({ "id": there, "teacher": "내가 고침" }));
    assert_eq!(call(&app, "draft.undo", json!({ "id": id })), json!({ "courses": 0, "items": 1, "kept": 1, "times_kept": [] }));
    let s = state(&app);
    let stats = find(&s["courses"], "id", there);
    assert_eq!((&stats["teacher"], &stats["grading"]), (&json!("내가 고침"), &json!("")));
    assert_eq!((all(&s["items"], "id"), find(&s["courses"], "id", made.clone())["id"].clone()), (vec![json!(own)], made));
}

#[test]
fn an_id_is_never_given_twice() {
    let app = spring("2027-03-10 09:00:00");
    let v = read(&app, "중간고사", json!({ "courses": [], "items": [said(json!({ "month": 4, "day": 21 }))] }));
    call(&app, "draft.apply", json!({ "id": v["id"] }));
    let made = state(&app)["items"][0]["id"].clone();
    call(&app, "item.delete", json!({ "ids": [made] }));
    let own = item(&app, json!({ "title": "내 과제" }));
    assert_eq!(call(&app, "draft.undo", json!({ "id": v["id"] }))["items"], 0);
    assert_eq!(all(&state(&app)["items"], "id"), [json!(own)]);
}

#[test]
fn a_draft_is_corrected_thrown_away_and_brought_back() {
    let app = spring("2027-03-10 09:00:00");
    let answer = json!({ "courses": [listed("가", vec![])], "items": [said(json!({ "weekday": "mon", "course": "가" })), said(json!({ "title": "퀴즈", "weeks": [3], "weekday": "mon", "course": "가" }))] });
    let v = read(&app, "중간고사", answer);
    let id = &v["id"];
    let update = |v: Value| call(&app, "draft.update", crate::form::over(v, &json!({ "id": id })));
    assert_eq!(update(json!({ "items": [{ "n": 1, "on": true }] }))["items"][0]["on"], false);
    let v = update(json!({ "items": [{ "n": 1, "on": true, "date": "2027-04-21" }, { "n": 2, "date": "2027-03-16", "weight": 150 }], "courses": [{ "n": 1, "on": false }] }));
    assert_eq!((&v["items"][0]["on"], &v["items"][0]["checks"], &v["items"][1]["checks"]), (&json!(true), &json!([]), &json!([])));
    assert_eq!(call(&app, "draft.apply", json!({ "id": id }))["wrong"][0], json!({ "of": "item", "n": 2, "field": "weight", "key": "bad.weight", "vars": {} }));
    update(json!({ "items": [{ "n": 2, "weight": null }] }));
    call(&app, "draft.discard", json!({ "id": id }));
    let s = state(&app);
    assert_eq!((&s["drafts"], &s["past"][0]["state"], &s["past"][0]["made"]), (&json!([]), &json!("discarded"), &Value::Null));
    call(&app, "draft.restore", json!({ "id": id }));
    // The course is off, so its items go in without one.
    assert_eq!(call(&app, "draft.apply", json!({ "id": id })), json!({ "courses": 0, "changed": 0, "tasks": 0, "exams": 2 }));
    assert_eq!(all(&state(&app)["items"], "course"), [Value::Null, Value::Null]);
    call(&app, "draft.delete", json!({ "id": id }));
    let s = state(&app);
    assert_eq!((&s["past"], s["items"].as_array().unwrap().len()), (&json!([]), 2));
}

#[test]
fn a_draft_that_failed_comes_back_failed() {
    let app = spring("2027-03-10 09:00:00");
    let back = |id: &Value| {
        call(&app, "draft.discard", json!({ "id": id }));
        call(&app, "draft.restore", json!({ "id": id }));
        let v = state(&app)["drafts"][0].clone();
        (v["state"].clone(), v["error"].clone())
    };
    let v = read(&app, "중간고사", json!({ "courses": [], "items": [] }));
    assert_eq!(back(&v["id"]), (json!("failed"), json!("error.empty")));
    *lock(&app.host.stand_in) = Some(Arc::new(|_| Err("no answer".into())));
    call(&app, "draft.again", json!({ "id": v["id"] }));
    wait(&app, v["id"].as_i64().unwrap());
    assert_eq!(back(&v["id"]), (json!("failed"), json!("error.model")));
    let answer = json!({ "courses": [], "items": [said(json!({ "month": 4, "day": 21 }))] });
    answers(&app, answer);
    call(&app, "draft.again", json!({ "id": v["id"] }));
    wait(&app, v["id"].as_i64().unwrap());
    assert_eq!(back(&v["id"]), (json!("ready"), Value::Null));
}

#[test]
fn a_reading_that_cannot_be_saved_ends() {
    let app = spring("2027-03-10 09:00:00");
    app.db().unwrap().execute_batch("CREATE TRIGGER full BEFORE UPDATE ON drafts WHEN NEW.data IS NOT NULL BEGIN SELECT RAISE(ABORT, 'full'); END").unwrap();
    let v = read(&app, "중간고사", json!({ "courses": [], "items": [said(json!({ "month": 4, "day": 21 }))] }));
    assert_eq!((&v["state"], &v["error"]), (&json!("failed"), &json!("error.storage")));
    assert_eq!(tool(&app, "class_timetable_drafts", json!({})).unwrap()["drafts"][0]["error"], "The draft could not be saved on this computer. Read it again.");
}

#[test]
fn a_value_that_cannot_be_read_changes_no_draft() {
    let app = spring("2027-03-10 09:00:00");
    let answer = json!({ "courses": [listed("통계", vec![class("mon", "14:00", "15:30", "월")])], "items": [said(json!({ "month": 4, "day": 21, "start": "14:00", "weight": 30, "quote": "월" }))] });
    let v = read(&app, "월", answer);
    let time = |over: Value| json!({ "courses": [{ "n": 1, "times": [crate::form::over(json!({ "day": 1, "start": "14:00", "end": "15:30" }), &over)] }] });
    for (args, key) in [
        (json!({ "items": [{ "n": 1, "date": "2027/04/22", "title": "x" }] }), "bad.date"),
        (json!({ "items": [{ "n": 1, "time": "3pm" }] }), "bad.time"),
        (json!({ "items": [{ "n": 1, "end_time": "25:00" }] }), "bad.time"),
        (json!({ "items": [{ "n": 1, "weight": "a third" }] }), "bad.weight"),
        (json!({ "courses": [{ "n": 1, "credits": "three" }] }), "bad.credits"),
        (time(json!({ "start": "2pm" })), "bad.time"),
        (time(json!({ "day": 8 })), "bad.time"),
    ] {
        let args = crate::form::over(args, &json!({ "id": v["id"] }));
        assert_eq!(all(&call(&app, "draft.update", args.clone())["wrong"], "key"), [key], "{args}");
        assert_eq!(state(&app)["drafts"][0], v, "{args}");
        let mut args = args;
        args["action"] = json!("update");
        let said = tools::call(&app, "edit_class_timetable_draft", &args, None, false).unwrap_err().1;
        assert!(said.starts_with("Nothing was saved: ") || said.ends_with(" Nothing was done."), "{said}");
    }
    let v = call(&app, "draft.update", json!({ "id": v["id"], "items": [{ "n": 1, "date": null, "time": "" }] }));
    assert_eq!((&v["items"][0]["date"], &v["items"][0]["time"]), (&Value::Null, &Value::Null));
}

#[test]
fn weekly_work_never_pushes_out_an_exam() {
    let app = spring("2027-03-10 09:00:00");
    let weekly = said(json!({ "kind": "task", "title": "과제", "weeks": (1..=16).collect::<Vec<_>>(), "quote": "매주 과제" }));
    let mut items = vec![weekly; 4];
    items.push(said(json!({ "title": "기말고사", "month": 6, "day": 15, "quote": "기말고사" })));
    let v = read(&app, "매주 과제 4종\n기말고사 6월 15일", json!({ "courses": [], "items": items }));
    let last = v["items"].as_array().unwrap().last().unwrap();
    assert_eq!((v["items"].as_array().unwrap().len(), &last["title"], &last["n"], &v["left_out"], &v["dropped"]), (60, &json!("기말고사"), &json!(60), &json!(5), &json!(0)));
}

#[test]
fn a_quote_covers_only_its_own_line() {
    let app = spring("2027-03-10 09:00:00");
    let quoted = |text: &str, quote: &str| read(&app, text, json!({ "courses": [listed("통계", vec![class("tue", "10:00", "11:30", quote)])], "items": [] }))["missed_lines"].clone();
    assert_eq!(quoted("통계 A반 화 10:00-11:30\n알바 화 10:00-11:30", "화 10:00-11:30"), json!(["알바 화 10:00-11:30"]));
    assert_eq!(quoted("알바 화 17:00-18:00\n통계 화 10:00-11:30", "화"), json!(["알바 화 17:00-18:00"]));
    // The same line twice says nothing new.
    assert_eq!(quoted("통계 화 10:00-11:30\n\n통계  화 10:00-11:30", "화 10:00-11:30"), json!([]));
    let days = json!({ "courses": [listed("통계", vec![class("tue", "10:00", "11:30", "10:00-11:30"), class("thu", "10:00", "11:30", "10:00-11:30")])], "items": [] });
    assert_eq!(read(&app, "통계\n화 10:00-11:30\n목 10:00-11:30", days)["missed_lines"], json!([]));
    let both = json!({ "courses": [listed("알바", vec![class("tue", "10:00", "11:30", "화 10:00-11:30")]), listed("통계", vec![class("tue", "10:00", "11:30", "화 10:00-11:30")])], "items": [] });
    assert_eq!(read(&app, "통계\n화 10:00-11:30\n알바\n화 10:00-11:30", both)["missed_lines"], json!([]));
}

#[test]
fn times_are_kept_unless_the_person_said_to_replace_them() {
    let app = spring("2027-03-10 09:00:00");
    let stats = course(&app, "통계", &[]);
    let books = course(&app, "회계", &[(4, "14:00", "15:30")]);
    let answer = json!({ "courses": [listed("통계", vec![class("tue", "10:00", "11:00", "화")])], "items": [] });
    let v = read(&app, "통계 화", answer);
    assert_eq!(v["courses"][0]["times_do"], "replace");
    let name = |name: &str| call(&app, "draft.update", json!({ "id": v["id"], "courses": [{ "n": 1, "name": name }] }))["courses"][0]["times_do"].clone();
    assert_eq!(name("회계"), "keep");
    call(&app, "draft.apply", json!({ "id": v["id"] }));
    let times = |id: i64| all(&find(&state(&app)["courses"], "id", id)["times"], "day");
    assert_eq!(times(books), [4]);
    call(&app, "draft.undo", json!({ "id": v["id"] }));
    // What was said about one course does not hold for another.
    assert_eq!(name("통계"), "replace");
    // Null says nothing.
    assert_eq!(call(&app, "draft.update", json!({ "id": v["id"], "courses": [{ "n": 1, "times_do": null }] }))["courses"][0]["times_do"], "replace");
    call(&app, "draft.update", json!({ "id": v["id"], "courses": [{ "n": 1, "times_do": "replace" }] }));
    assert_eq!(name("회계"), "keep");
    assert_eq!(name("통계"), "replace");
    // Times the person entered while the draft was waiting.
    call(&app, "course.update", json!({ "id": stats, "times": [{ "day": 5, "start": "09:00", "end": "10:00" }] }));
    assert_eq!(state(&app)["drafts"][0]["courses"][0]["times_do"], "keep");
    call(&app, "draft.apply", json!({ "id": v["id"] }));
    assert_eq!(times(stats), [5]);
}

#[test]
fn items_go_with_the_course_that_got_its_own_name() {
    let app = spring("2027-03-10 09:00:00");
    course(&app, "기타 동아리", &[(4, "18:00", "20:00")]);
    let line = "금 16:00-17:00 동아리 총회";
    let exam = |of: &str| said(json!({ "course": of, "month": 4, "day": 23, "quote": "발표 4월 23일" }));
    let wrongly = |taken_for: &str| listed(taken_for, vec![class("fri", "16:00", "17:00", line)]);
    let text = format!("{line}\n발표 4월 23일\n동아리 목 18:00-20:00");
    let v = read(&app, &text, json!({ "courses": [wrongly("기타 동아리")], "items": [exam("기타 동아리")] }));
    assert_eq!((&v["courses"][0]["name"], &v["items"][0]["course"]), (&json!("동아리 총회"), &json!("d1")));
    // One that kept the name comes first.
    let own = listed("동아리", vec![class("thu", "18:00", "20:00", "동아리 목 18:00-20:00")]);
    let v = read(&app, &text, json!({ "courses": [wrongly("동아리"), own], "items": [exam("동아리")] }));
    assert_eq!((&v["courses"][0]["name"], &v["courses"][1]["name"], &v["items"][0]["course"]), (&json!("동아리 총회"), &json!("동아리"), &json!("d2")));
}

#[test]
fn the_teacher_in_a_line_is_not_part_of_the_name() {
    let app = spring("2027-03-10 09:00:00");
    course(&app, "기초 통계학", &[(1, "10:00", "12:00")]);
    course(&app, "Intro Statistics", &[(2, "10:00", "12:00")]);
    for (name, teacher, day, line) in [("기초 통계학", "남누리", "mon", "통계학 남누리 교수 월 10:00-12:00"), ("기초 통계학", "남누리", "mon", "통계학 남누리교수님 월 10:00-12:00"), ("Intro Statistics", "Dr. Ada Moon", "tue", "Statistics Prof. Ada Moon Tue 10:00-12:00")] {
        let mut one = listed(name, vec![class(day, "10:00", "12:00", line)]);
        one["teacher"] = json!(teacher);
        let v = read(&app, line, json!({ "courses": [one], "items": [] }));
        assert_eq!((&v["courses"][0]["name"], &v["blocked"], &v["courses"][0]["name_in_text"]), (&json!(name), &json!(false), &json!(false)), "{line}");
    }
}

// ---------- preparing ----------

#[test]
fn pieces_fill_the_free_time_in_turn() {
    let slot = |date: &str, start, end| Slot { date: d(date), start, end };
    let slots = [slot("2027-03-08", 780, 930), slot("2027-03-09", 540, 600)];
    let piece = |slot: i64, minutes: i64| json!({ "slot": slot, "minutes": minutes, "title": "복습" });
    let placed = |pieces: Vec<Value>, minutes| {
        let rows = plan::place(&slots, &json!({ "pieces": pieces }), minutes);
        rows.iter().map(|r| format!("{} {}-{}", r["date"].as_str().unwrap(), r["start"].as_str().unwrap(), r["end"].as_str().unwrap())).collect::<Vec<_>>()
    };
    assert_eq!(placed(vec![piece(1, 60); 4], 600), ["2027-03-08 13:00-14:00", "2027-03-08 14:00-15:00", "2027-03-08 15:00-15:30"]);
    // 130 of 150 minutes are used: 20 are too few for another.
    assert_eq!(placed(vec![piece(1, 65), piece(1, 65), piece(1, 30)], 600).len(), 2);
    assert_eq!(placed(vec![piece(0, 60), piece(3, 60), piece(2, 60)], 600), ["2027-03-09 09:00-10:00"]);
    assert_eq!(placed(vec![piece(1, 60), piece(2, 60)], 60).len(), 1);
}

#[test]
fn a_plan_is_a_preview() {
    let app = spring("2027-03-10 09:00:00");
    let id = item(&app, json!({ "kind": "exam", "title": "쪽지 시험", "date": "2027-03-12", "time": "14:00" }));
    answers(&app, json!({ "pieces": [{ "slot": 1, "minutes": 60, "title": "2장 정리하기" }] }));
    let v = call(&app, "plan", json!({ "id": id, "minutes": 60 }));
    assert_eq!((&v["failed"], &v["rows"][0]["date"], v["slots"].as_array().unwrap().len()), (&json!(false), &json!("2027-03-10"), 3));
    assert_eq!(state(&app)["items"].as_array().unwrap().len(), 1);
    answers(&app, json!({ "pieces": [{ "slot": 99, "minutes": 60, "title": "없는 자리" }] }));
    let v = call(&app, "plan", json!({ "id": id, "minutes": 60 }));
    assert_eq!((&v["failed"], &v["rows"], v["slots"].as_array().unwrap().len()), (&json!(true), &json!([]), 3));
    set(&app, "2027-03-12 13:45:00");
    *lock(&app.host.stand_in) = Some(Arc::new(|_| panic!("asked without free time")));
    assert_eq!(call(&app, "plan", json!({ "id": id, "minutes": 60 })), json!({ "failed": false, "slots": [], "rows": [] }));
    set(&app, "2027-03-13 09:00:00");
    assert_eq!(try_call(&app, "plan", json!({ "id": id, "minutes": 60 })).unwrap_err(), "error.ended");
}

// ---------- files ----------

#[test]
fn reads_text_files_of_three_encodings() {
    use base64::Engine;
    let app = App::test("ko");
    let open = |name: &str, bytes: &[u8]| try_call(&app, "file.text", json!({ "name": name, "data": base64::engine::general_purpose::STANDARD.encode(bytes) }));
    let utf16: Vec<u8> = [0xFEFF].into_iter().chain("시험".encode_utf16()).flat_map(u16::to_le_bytes).collect();
    for bytes in ["시험".as_bytes().to_vec(), utf16, encoding_rs::EUC_KR.encode("시험").0.into_owned()] {
        assert_eq!(open("a.TXT", &bytes).unwrap(), json!({ "text": "시험", "cut": false }));
    }
    assert_eq!(open("a.docx", b"x").unwrap_err(), "error.file_kind");
    assert_eq!(open("a.pdf", b"%PDF-1.4 broken").unwrap_err(), "error.file_broken");
    assert_eq!(open("a.txt", &vec![b'a'; 5 * 1024 * 1024 + 1]).unwrap_err(), "error.file_big");
    assert_eq!(open("a.pdf", &small_pdf("BT /F1 12 Tf 20 100 Td (Midterm week 8) Tj ET")).unwrap()["text"], "Midterm week 8");
    assert_eq!(open("a.pdf", &small_pdf("")).unwrap_err(), "error.file_no_text");
}

fn small_pdf(content: &str) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
    ];
    let mut out = "%PDF-1.4\n".to_string();
    let mut places = vec![];
    for (n, o) in objects.iter().enumerate() {
        places.push(out.len());
        out += &format!("{} 0 obj\n{o}\nendobj\n", n + 1);
    }
    let start = out.len();
    out += &format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for p in places {
        out += &format!("{p:010} 00000 n \n");
    }
    out += &format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n", objects.len() + 1);
    out.into_bytes()
}

// ---------- the sample ----------

#[test]
fn the_sample_fills_once_and_clears_only_itself() {
    let app = spring("2027-04-07 11:00:00");
    course(&app, "내 과목", &[]);
    let id = call(&app, "sample.load", json!({}))["id"].clone();
    let s = state(&app);
    assert_eq!((s["courses"].as_array().unwrap().len(), s["items"].as_array().unwrap().len()), (6, 7));
    let of = |title: &str| {
        let i = find(&s["items"], "title", title);
        format!("{} {} {}", i["group"].as_str().unwrap(), i["date"].as_str().unwrap_or("-"), i["time"].as_str().unwrap_or("-"))
    };
    assert_eq!([of("에세이 초고"), of("통계 2장 문제 풀기"), of("조개 관찰 보고서")], ["overdue 2027-04-06 23:59", "this_week 2027-04-08 17:00", "this_week 2027-04-09 23:59"]);
    assert_eq!([of("색상환 만들기"), of("쪽지 시험"), of("자기소개 글")], ["this_week 2027-04-11 18:00", "next_week 2027-04-14 14:00", "ended 2027-04-01 -"]);
    assert_eq!(find(&s["items"], "title", "쪽지 시험")["preps"], 1);
    assert_eq!(s["items"].as_array().unwrap().iter().filter(|i| i["group"] == "undated").count(), 1);
    assert_eq!(s["now_class"], Value::Null);
    assert_eq!(s["next_class"]["start"], "14:00");
    assert_eq!(call(&app, "sample.load", json!({}))["id"], id);
    assert_eq!(state(&app)["semesters"].as_array().unwrap().len(), 2);
    call(&app, "sample.clear", json!({}));
    let s = state(&app);
    assert_eq!((all(&s["semesters"], "name"), all(&s["courses"], "name")), (vec![json!("봄")], vec![json!("내 과목")]));
    assert_eq!(s["sample_text"], Value::Null);
}

#[test]
fn every_language_has_the_sample_and_the_cards() {
    let texts = crate::text::Texts::load(Path::new(env!("CARGO_MANIFEST_DIR")));
    let ko: Value = serde_json::from_str(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/locales/ko.json")).unwrap()).unwrap();
    let mut missing = vec![];
    for lang in LANGS {
        let own: Value = serde_json::from_str(&std::fs::read_to_string(format!("{}/locales/{lang}.json", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap();
        for group in ["card", "sample"] {
            missing.extend(ko[group].as_object().unwrap().keys().filter(|k| !own[group][k.as_str()].is_string()).map(|k| format!("{lang} {group}.{k}")));
        }
        if !own["sample"]["library"].is_string() {
            missing.push(format!("{lang} sample.library"));
        }
        if !texts.t(lang, "week.number", &[]).contains("{n}") {
            missing.push(format!("{lang} week.number"));
        }
    }
    assert!(missing.is_empty(), "{missing:?}");
}

// ---------- tools ----------

fn tool(app: &Arc<App>, name: &str, args: Value) -> Result<Value, String> {
    tools::call(app, name, &args, None, false).map(|v| v["result"].clone()).map_err(|e| e.1)
}

const ITEM: &str = "edit_class_timetable_item";
const COURSE: &str = "edit_class_timetable_course";

#[test]
fn removes_only_what_the_card_showed() {
    let app = spring("2027-03-10 09:00:00");
    let exam = item(&app, json!({ "kind": "exam", "title": "중간고사", "date": "2027-04-21" }));
    let args = json!({ "action": "delete", "ids": [exam] });
    assert!(tool(&app, ITEM, args.clone()).unwrap_err().contains("approval"));
    let card = tools::card(&app, ITEM, &args, "ko").unwrap();
    assert_eq!((&card["title"], &card["rows"]), (&json!("일정 지우기"), &json!([{ "label": "이름", "value": "중간고사" }, { "label": "날짜", "value": "2027-04-21" }, { "label": "함께 지워지는 준비", "value": "0개" }])));
    item(&app, json!({ "kind": "prep", "title": "복습", "date": "2027-04-20", "time": "10:00", "end_time": "11:00", "prep_of": exam }));
    assert!(tools::call(&app, ITEM, &args, Some(&card["stamp"]), false).unwrap_err().1.contains("changed"));
    let card = tools::card(&app, ITEM, &args, "ko").unwrap();
    assert_eq!(tools::call(&app, ITEM, &args, Some(&card["stamp"]), false).unwrap()["result"]["items"], 2);
    assert_eq!(state(&app)["items"], json!([]));
}

#[test]
fn every_card_counts_what_goes() {
    let app = app("2027-04-07 11:00:00");
    call(&app, "sample.load", json!({}));
    let v = read(&app, state(&app)["sample_text"].as_str().unwrap(), stars());
    let s = state(&app);
    let value = |name: &str, args: Value, row: usize| tools::card(&app, name, &args, "ko").unwrap()["rows"][row]["value"].clone();
    assert_eq!(value(COURSE, json!({ "action": "delete", "id": s["courses"][2]["id"] }), 1), "2개");
    assert_eq!(value("edit_class_timetable_semester", json!({ "action": "delete", "id": s["semester"]["id"] }), 1), "6개");
    let undo = json!({ "action": "undo", "id": v["id"] });
    assert!(tools::card(&app, "edit_class_timetable_draft", &undo, "ko").is_err());
    let made = tool(&app, "edit_class_timetable_draft", json!({ "action": "apply", "id": v["id"] })).unwrap();
    assert_eq!(made, json!({ "courses": 1, "changed": 0, "tasks": 2, "exams": 2 }));
    assert_eq!(value("edit_class_timetable_draft", undo.clone(), 1), "1개\n별자리와 신화");
    assert!(value("edit_class_timetable_draft", undo.clone(), 2).as_str().unwrap().starts_with("4개\n관측 일지 · 2027-04-15\n"));
    // Looking at the card took nothing out.
    assert_eq!(state(&app)["credits"], 15.0);
    let card = tools::card(&app, "edit_class_timetable_draft", &undo, "ko").unwrap();
    tools::call(&app, "edit_class_timetable_draft", &undo, Some(&card["stamp"]), false).unwrap();
    assert_eq!(state(&app)["credits"], 12.0);
    let clear = json!({ "action": "remove" });
    assert_eq!(value("class_timetable_samples", clear.clone(), 1), "7개");
    let card = tools::card(&app, "class_timetable_samples", &clear, "ko").unwrap();
    tools::call(&app, "class_timetable_samples", &clear, Some(&card["stamp"]), false).unwrap();
    assert_eq!(state(&app)["semesters"], json!([]));
}

#[test]
fn outside_the_app_there_is_no_card_and_no_model() {
    let app = spring("2027-03-10 09:00:00");
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    let (inside, outside) = (contract::list(false), contract::list(true));
    assert_eq!((inside.len(), outside.len()), (12, 11));
    assert!(outside.iter().all(|t| t["ask"].is_null() && t["name"] != "class_timetable_read_text"));
    let actions = |list: &[Value]| find(&json!(list), "name", ITEM)["inputSchema"]["properties"]["action"]["enum"].clone();
    assert_eq!(actions(&inside), json!(["create", "update", "done", "reopen", "plan", "delete"]));
    assert_eq!(actions(&outside), json!(["create", "update", "done", "reopen"]));
    let asks: Vec<Value> = inside.iter().filter(|t| !t["ask"].is_null()).map(|t| t["ask"].clone()).collect();
    assert_eq!(asks, [json!(["read_again", "undo", "delete"]), json!(["delete"]), json!(["delete"]), json!(["delete"]), json!(["remove"])]);
    let id = item(&app, json!({ "title": "과제", "date": "2027-03-12" }));
    for (name, args) in [(ITEM, json!({ "action": "delete", "ids": [id] })), (ITEM, json!({ "action": "plan", "id": id })), ("class_timetable_read_text", json!({ "text": "글" })), ("nothing", json!({}))] {
        assert_eq!(server.call(name, &args)["isError"], true, "{name} {args}");
    }
    assert_eq!(server.call(ITEM, &json!({ "action": "done", "ids": [id] }))["isError"], Value::Null);
}

#[test]
fn tools_answer_like_the_screen() {
    let app = app("2027-04-07 11:00:00");
    assert!(tool(&app, "class_timetable_week", json!({})).unwrap_err().contains("There is no semester yet"));
    let added = tool(&app, "class_timetable_samples", json!({ "action": "add" })).unwrap();
    assert!(added["text"].as_str().unwrap().starts_with("별자리와 신화"));
    let w = tool(&app, "class_timetable_week", json!({})).unwrap();
    assert_eq!((&w["week"], &w["overdue"][0]["title"], &w["next_class"]["name"]), (&json!(6), &json!("에세이 초고"), &json!("통계의 기초")));
    let v = tool(&app, "class_timetable_items", json!({ "status": "open", "limit": 2 })).unwrap();
    assert_eq!((v["items"].as_array().unwrap().len(), &v["total"]), (2, &json!(6)));
    // With a period, what has no deadline is left out.
    assert_eq!(tool(&app, "class_timetable_items", json!({ "status": "open", "from": "2000-01-01" })).unwrap()["total"], 5);
    let c = tool(&app, "class_timetable_courses", json!({})).unwrap();
    assert_eq!((c["courses"].as_array().unwrap().len(), &c["credits"]), (6, &json!(12.0)));
    let f = tool(&app, "class_timetable_free_time", json!({ "from": "2027-04-12", "to": "2027-04-12" })).unwrap();
    assert_eq!(f["minutes"], 570);
    assert!(tool(&app, "class_timetable_free_time", json!({ "from": "2027-04-12", "to": "2027-05-03" })).unwrap_err().contains("21 days"));
}

#[test]
fn tools_say_what_is_wrong() {
    let app = spring("2027-03-10 09:00:00");
    course(&app, "통계", &[(1, "14:00", "15:30")]);
    let error = |name: &str, args: Value| tool(&app, name, args).unwrap_err();
    let clash = json!({ "action": "create", "set": { "name": "x", "times": [{ "day": 1, "start": "15:00", "end": "16:00" }] } });
    assert_eq!(error(COURSE, clash), "Nothing was saved: time 1: it overlaps 통계 (Monday 14:00-15:30).");
    assert_eq!(error(ITEM, json!({ "action": "create", "items": [{ "kind": "exam", "title": "x" }] })), "Nothing was saved: item 1: `date` must be a real day as YYYY-MM-DD.");
    assert!(error(ITEM, json!({ "action": "create", "items": [{ "titel": "x" }] })).contains("does not take `titel`"));
    assert!(error(ITEM, json!({ "action": "create" })).contains("needs `items`"));
    assert!(error(ITEM, json!({ "action": "update", "id": 99, "set": { "title": "x" } })).contains("class_timetable_items"));
    assert!(error(COURSE, json!({ "action": "rename" })).contains("create, update, delete"));
    let id = item(&app, json!({ "title": "책 찾기" }));
    assert!(error(ITEM, json!({ "action": "plan", "id": id })).contains("no deadline"));
    assert!(error("class_timetable_read_text", json!({ "text": "" })).contains("empty"));
}

#[test]
fn a_conversation_hears_of_changed_courses() {
    let app = spring("2027-03-10 09:00:00");
    for (name, start, end) in [("국제정치학", "10:00", "12:00"), ("미술사", "13:00", "14:00")] {
        course(&app, name, &[(1, start, end)]);
    }
    let line = "월 09:00-10:00";
    let apply = |courses: Value, rows: Value| {
        let v = read(&app, line, json!({ "courses": courses, "items": [] }));
        call(&app, "draft.update", json!({ "id": v["id"], "courses": rows }));
        tools::call(&app, "edit_class_timetable_draft", &json!({ "action": "apply", "id": v["id"] }), None, false).unwrap()["summary"].clone()
    };
    let one = |name: &str, start: &str, end: &str| listed(name, vec![class("mon", start, end, line)]);
    let replace = |n: i64| json!({ "n": n, "times_do": "replace" });
    assert_eq!(apply(json!([one("국제정치학", "09:00", "10:00")]), json!([replace(1)])), "Put in: 0 courses, 0 assignments, 0 exams. Changed 1 course that was there.");
    assert_eq!(apply(json!([one("국제정치학", "10:00", "11:00"), one("미술사", "14:00", "15:00")]), json!([replace(1), replace(2)])), "Put in: 0 courses, 0 assignments, 0 exams. Changed 2 courses that were there.");
    assert_eq!(apply(json!([one("체육", "18:00", "19:00")]), json!([])), "Put in: 1 courses, 0 assignments, 0 exams.");
}

#[test]
fn a_text_is_read_in_a_conversation() {
    let app = spring("2027-03-10 09:00:00");
    let (answer, _asked) = held(&app);
    let id = tool(&app, "class_timetable_read_text", json!({ "text": "중간고사" })).unwrap()["draft"].as_i64().unwrap();
    assert!(tool(&app, "class_timetable_read_text", json!({ "text": "다른 글" })).unwrap_err().contains("Another text"));
    tool(&app, "class_timetable_read_text", json!({ "draft": id, "stop": true })).unwrap();
    assert_eq!(tool(&app, "class_timetable_drafts", json!({})).unwrap()["drafts"][0]["error"], "Reading was stopped.");
    drop(answer);
    tool(&app, "class_timetable_read_text", json!({ "draft": id })).unwrap();
    wait(&app, id);
    let v = tool(&app, "class_timetable_drafts", json!({ "id": id })).unwrap();
    assert_eq!(v["drafts"][0]["items"][0]["checks"], json!(["the year is not in the text: the one that fits the semester was taken"]));
}

#[test]
fn every_change_is_counted() {
    let app = spring("2027-03-10 09:00:00");
    let rev = || call(&app, "rev", json!({}))["rev"].as_i64().unwrap();
    let before = rev();
    let id = item(&app, json!({ "title": "과제" }));
    let added = rev();
    call(&app, "item.done", json!({ "ids": [id], "done": true }));
    assert!(before < added && added < rev());
    assert!(draft::list(&app.db().unwrap()).unwrap().is_empty());
}

#[test]
fn pdf_text_keeps_its_spaces() {
    assert_eq!(crate::file::tidy("바다\u{1}글쓰기\u{1}(2학점)\n\n\n담당:\tA \n"), "바다 글쓰기 (2학점)\n\n담당: A");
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

/// What the calendar reads from an answer: id, kind, course, title, date, time, end and place of what is open and has a date.
fn for_calendar(rows: &Value, courses: Option<&Value>) -> Vec<Value> {
    let course = |v: &Value| courses.map_or_else(|| v["course"].clone(), |all| if v["course"].is_null() { Value::Null } else { find(all, "id", v["course"].clone())["name"].clone() });
    let open = rows.as_array().unwrap().iter().filter(|v| !v["date"].is_null() && v["done"] != true);
    let mut out: Vec<Value> = open.map(|v| json!([v["id"], v["kind"], course(v), v["title"], v["date"], v["time"], v["end_time"], v["place"]])).collect();
    out.sort_by_key(|v| v[0].as_i64());
    out
}

#[test]
fn gives_the_dates_of_the_screen_through_the_tool() {
    let app = spring("2027-04-20 09:00:00");
    let given = app.handle("activate", &json!({ "host": { "data_dir": app.env().db.parent(), "db_path": app.env().db, "lang": "ko", "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    for name in contract::GIVES {
        assert!(given["methods"].as_array().unwrap().contains(&json!(name)), "{name}");
        let tool = given["tools"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
    }
    let stats = course(&app, "통계학", &[(1, "10:00", "11:00")]);
    let exam = item(&app, json!({ "kind": "exam", "title": "기말시험", "course": stats, "date": "2027-06-14", "time": "10:00", "end_time": "12:00", "place": "301호", "scope": "비밀 범위", "memo": "비밀 메모" }));
    let past = item(&app, json!({ "kind": "exam", "title": "쪽지시험", "course": stats, "date": "2027-04-12" }));
    let prep = item(&app, json!({ "kind": "prep", "title": "복습", "prep_of": exam, "date": "2027-06-13", "time": "15:00", "end_time": "17:00" }));
    let whole_day = item(&app, json!({ "title": "독후감", "date": "2027-06-13" }));
    item(&app, json!({ "title": "언젠가" }));
    let handed_in = item(&app, json!({ "title": "낸 것", "date": "2027-06-01" }));
    call(&app, "item.done", json!({ "ids": [handed_in], "done": true }));

    let found = call(&app, "class_timetable_open_dates", json!({}));
    let dates = &found["result"]["dates"];
    assert_eq!((all(dates, "id"), &found["summary"]), (vec![json!(past), json!(prep), json!(whole_day), json!(exam)], &json!("4 dates.")));
    assert_eq!(dates[3], json!({ "id": exam, "kind": "exam", "course": "통계학", "title": "기말시험", "date": "2027-06-14", "time": "10:00", "end_time": "12:00", "place": "301호" }));
    let screen = state(&app);
    assert_eq!(for_calendar(dates, None), for_calendar(&screen["items"], Some(&screen["courses"])));
    assert_eq!(app.call("class_timetable_open_dates", &json!({ "semester": 1 })).unwrap_err().1, "class_timetable_open_dates takes nothing, not `semester`. Nothing was done.");

    call(&app, "sample.load", json!({}));
    assert_eq!(call(&app, "class_timetable_open_dates", json!({}))["result"], json!({ "dates": [] }), "the sample stays here");
    call(&app, "sample.clear", json!({}));
    assert_eq!(call(&app, "class_timetable_open_dates", json!({})), found);
}
