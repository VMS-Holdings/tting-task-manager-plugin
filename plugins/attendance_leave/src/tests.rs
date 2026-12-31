use crate::accrual::{self, Grant};
use crate::app::App;
use crate::book::{Basis, Kind, Rules, Staff};
use crate::mcp::Server;
use crate::rpc::lock;
use crate::{LANGS, contract, day, find_app_env, form, judge, reader, table, tools, words};
use base64::Engine;
use chrono::{NaiveDate, NaiveDateTime};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// ---------- the bench ----------

fn d(s: &str) -> NaiveDate {
    day::read(s).unwrap_or_else(|| panic!("{s}"))
}

fn at(s: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
}

pub fn app_on(lang: &str, now: &str) -> Arc<App> {
    let app = App::test(lang);
    *lock(&app.clock) = Some(at(now));
    app
}

/// The day the examples of the plan are worked out for.
pub fn today() -> Arc<App> {
    app_on("ko", "2026-12-29 13:50")
}

pub fn with_sample() -> Arc<App> {
    let app = today();
    call(&app, "sample.load", json!({}));
    app
}

pub fn call(app: &Arc<App>, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

pub fn fails(app: &Arc<App>, method: &str, args: Value) -> String {
    app.call(method, &args).expect_err(method).1
}

pub fn state(app: &Arc<App>) -> Value {
    call(app, "state", json!({}))
}

fn list<'a>(v: &'a Value, k: &str) -> &'a Vec<Value> {
    v[k].as_array().unwrap_or_else(|| panic!("no list {k} in {v}"))
}

fn named<'a>(rows: &'a Value, name: &str) -> &'a Value {
    rows.as_array().unwrap().iter().find(|r| r["name"] == name).unwrap_or_else(|| panic!("no {name}"))
}

pub fn id_of(app: &Arc<App>, name: &str) -> i64 {
    named(&state(app)["staff"], name)["id"].as_i64().unwrap()
}

fn cell(app: &Arc<App>, name: &str, on: &str) -> Value {
    let s = call(app, "state", json!({ "month": &on[..7] }));
    list(named(&s["rows"], name), "cells").iter().find(|c| c["day"] == on).unwrap().clone()
}

pub fn person(app: &Arc<App>, name: &str, joined: &str) -> i64 {
    call(app, "staff.save", json!({ "name": name, "joined": joined, "weekdays": [1, 2, 3, 4, 5], "starts": "09:00", "ends": "18:00" }))["id"].as_i64().unwrap()
}

pub fn record(app: &Arc<App>, staff: i64, on: &str, came: &str, went: &str) {
    assert_eq!(call(app, "record.save", json!({ "staff": staff, "day": on, "came": came, "went": went, "next": false, "rest": null, "note": null })), json!({ "ok": true }));
}

/// Answers in place of the app's model. Returns what each call was asked.
fn model(app: &Arc<App>, answer: impl Fn(usize, &Value) -> Result<Value, String> + Send + Sync + 'static) -> Arc<Mutex<Vec<Value>>> {
    let asked: Arc<Mutex<Vec<Value>>> = Arc::default();
    let (n, seen) = (AtomicUsize::new(0), asked.clone());
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        lock(&seen).push(p.clone());
        let input = serde_json::from_str(p["input"].as_str().unwrap()).unwrap();
        answer(n.fetch_add(1, Ordering::SeqCst), &input).map(|v| json!({ "value": v }))
    }));
    asked
}

fn until(what: &str, f: impl Fn() -> bool) {
    let from = Instant::now();
    while !f() {
        assert!(from.elapsed() < Duration::from_secs(20), "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn read_all(app: &Arc<App>) -> Value {
    until("the reading does not end", || state(app)["reading"]["state"] != "reading");
    state(app)
}

fn read_text(app: &Arc<App>, text: &str) -> Value {
    assert_eq!(call(app, "read", json!({ "text": text, "base": null })), json!({ "by": "model" }));
    read_all(app)
}

fn problem(row: &Value, field: &str) -> String {
    row["problems"][field]["key"].as_str().unwrap_or_default().into()
}

// ---------- hours ----------

#[test]
fn takes_rest_off_without_a_longer_stay_counting_less() {
    let of = |h: i64, m: i64| day::write_length(judge::work(h * 60 + m, 0, None, true));
    let table = [((4, 0), "4:00"), ((4, 1), "4:00"), ((4, 10), "4:00"), ((4, 30), "4:00"), ((4, 31), "4:01"), ((8, 0), "7:30"), ((8, 30), "8:00"), ((8, 40), "8:00"), ((9, 0), "8:00"), ((9, 1), "8:01"), ((9, 17), "8:17")];
    for ((h, m), worked) in table {
        assert_eq!(of(h, m), worked, "{h}:{m}");
    }
    for planned in [0, 240, 300, 540] {
        assert!((0..1440).all(|m| judge::work(m + 1, planned, None, true) >= judge::work(m, planned, None, true)), "{planned}");
    }
    assert_eq!(judge::work(540, 540, Some(30), true), 510);
    assert_eq!(judge::work(540, 540, Some(0), true), 540);
    assert_eq!(judge::work(515, 540, None, false), 515);
}

#[test]
fn a_shorter_day_keeps_its_planned_rest() {
    let app = today();
    let id = person(&app, "가람", "2026-01-05");
    let short = person(&app, "나래", "2026-01-05");
    call(&app, "staff.save", json!({ "id": short, "starts": "10:00", "ends": "15:00" }));
    let half = call(&app, "leave.approve", json!({ "staff": id, "kind": "pm", "from": "2026-12-23", "to": "2026-12-23", "reason": "" }));
    assert!(half["bad"].is_null(), "{half}");
    // 12/26 is a Saturday.
    let table = [
        (id, "가람", "2026-12-21", "08:58", "18:15", "8:17", 17), (id, "가람", "2026-12-22", "09:25", "18:00", "7:35", 0), (id, "가람", "2026-12-24", "09:00", "14:00", "4:00", 0),
        (id, "가람", "2026-12-28", "09:00", "09:30", "0:00", 0), (short, "나래", "2026-12-21", "10:00", "19:00", "8:00", 210), (id, "가람", "2026-12-23", "08:57", "13:02", "4:00", 0),
        (id, "가람", "2026-12-26", "09:00", "14:00", "4:30", 270),
    ];
    for (staff, name, on, came, went, worked, extra) in table {
        record(&app, staff, on, came, went);
        let c = cell(&app, name, on);
        assert_eq!((day::write_length(c["worked"].as_i64().unwrap()).as_str(), c["extra"].as_i64().unwrap()), (worked, extra), "{name} {on}");
    }
}

#[test]
fn a_night_shift_begun_after_midnight_is_late_not_early() {
    let app = today();
    let id = call(&app, "staff.save", json!({ "name": "가람", "joined": "2026-01-05", "weekdays": [1, 2, 3, 4, 5], "starts": "22:00", "ends": "06:00" }))["id"].as_i64().unwrap();
    for (came, went, next, late, early) in [("00:10", "06:00", false, 130, 0), ("00:10", "05:00", false, 130, 60), ("22:30", "06:00", true, 30, 0), ("21:50", "05:30", true, 0, 30), ("", "05:00", false, 0, 60), ("", "05:00", true, 0, 60)] {
        call(&app, "record.save", json!({ "staff": id, "day": "2026-12-22", "came": came, "went": went, "next": next, "rest": null, "note": null }));
        let c = cell(&app, "가람", "2026-12-22");
        assert_eq!((&c["late"], &c["early"]), (&json!(late), &json!(early)), "{came}-{went}");
    }
}

#[test]
fn half_a_day_off_moves_the_planned_times() {
    let mut s = Staff::new(1, "a", d("2026-01-01"));
    let of = |s: &Staff, half| {
        let p = judge::plan(s, true, half);
        (day::write_time(p.from), day::write_time(p.to), p.hours)
    };
    assert_eq!(of(&s, None), ("09:00".into(), "18:00".into(), 480));
    assert_eq!(of(&s, Some(Kind::Am)), ("14:00".into(), "18:00".into(), 240));
    assert_eq!(of(&s, Some(Kind::Pm)), ("09:00".into(), "13:00".into(), 240));
    assert_eq!(judge::plan(&s, false, None).hours, 540);
    // 8:41 of work: half of it is cut to whole minutes.
    s.ends = 540 + 581;
    assert_eq!(judge::plan(&s, true, Some(Kind::Pm)).hours, 260);
}

#[test]
fn late_counts_whole_and_only_past_the_grace() {
    let app = today();
    let id = person(&app, "가람", "2026-01-05");
    record(&app, id, "2026-12-21", "09:25", "17:30");
    let of = |grace: i64| {
        assert_eq!(call(&app, "settings.save", json!({ "grace": grace })), json!({ "ok": true }));
        let c = cell(&app, "가람", "2026-12-21");
        (c["late"].as_i64().unwrap(), c["early"].as_i64().unwrap())
    };
    assert_eq!(of(0), (25, 30));
    assert_eq!(of(24), (25, 30));
    assert_eq!(of(25), (0, 30));
    assert_eq!(of(30), (0, 0));
    record(&app, id, "2026-12-22", "09:25", "");
    of(0);
    assert_eq!((&cell(&app, "가람", "2026-12-22")["late"], &cell(&app, "가람", "2026-12-22")["state"]), (&json!(25), &json!("no_out")));
}

#[test]
fn judges_each_kind_of_day() {
    let app = today();
    let id = person(&app, "가람", "2026-12-02");
    let state_of = |on: &str| cell(&app, "가람", on)["state"].as_str().unwrap().to_string();
    record(&app, id, "2026-12-03", "08:58", "18:15");
    assert_eq!((&cell(&app, "가람", "2026-12-03")["worked"], &cell(&app, "가람", "2026-12-03")["extra"]), (&json!(497), &json!(17)));
    record(&app, id, "2026-12-05", "10:00", "14:00");
    let c = cell(&app, "가람", "2026-12-05");
    assert_eq!((&c["state"], &c["extra"], &c["late"]), (&json!("off_work"), &json!(240), &json!(0)));
    record(&app, id, "2026-12-07", "", "18:00");
    record(&app, id, "2026-12-01", "09:00", "18:00");
    let c = cell(&app, "가람", "2026-12-01");
    assert_eq!((&c["state"], &c["worked"], &c["has"]), (&json!("out"), &json!(null), &json!(true)));
    record(&app, id, "2026-12-29", "09:00", "");
    assert_eq!([state_of("2026-12-07"), state_of("2026-12-29"), state_of("2026-12-08"), state_of("2026-12-06"), state_of("2026-12-30")], ["no_in", "working", "absent", "off", "blank"]);
    // Judged up to yesterday, because the last record is of today.
    assert_eq!(state(&app)["until"], "2026-12-28");
    call(&app, "leave.approve", json!({ "staff": id, "kind": "other", "label": "교육", "from": "2026-12-03", "to": "2026-12-03" }));
    call(&app, "leave.approve", json!({ "staff": id, "kind": "other", "label": "교육", "from": "2026-12-08", "to": "2026-12-09" }));
    let c = cell(&app, "가람", "2026-12-03");
    assert_eq!((&c["state"], &c["worked"], &c["extra"]), (&json!("leave_work"), &json!(497), &json!(0)));
    assert_eq!(state_of("2026-12-08"), "leave");
    // The night shift is still going on.
    call(&app, "staff.save", json!({ "id": id, "starts": "22:00", "ends": "07:00" }));
    record(&app, id, "2026-12-28", "21:55", "");
    *lock(&app.clock) = Some(at("2026-12-29 06:00"));
    assert_eq!(state_of("2026-12-28"), "working");
    *lock(&app.clock) = Some(at("2026-12-29 07:00"));
    assert_eq!(state_of("2026-12-28"), "no_out");
}

#[test]
fn a_month_without_records_has_no_absence() {
    let app = today();
    person(&app, "가람", "2026-01-05");
    let s = state(&app);
    assert_eq!((&s["until"], &s["rows"][0]["sum"]["absent"], &s["rows"][0]["sum"]["workdays"]), (&json!(null), &json!(0), &json!(23)));
}

#[test]
fn a_week_counts_whole_across_months_and_only_past_its_limit() {
    let app = app_on("ko", "2026-10-09 13:00");
    let id = person(&app, "가람", "2026-01-05");
    // 28 September to 4 October: ten hours a day, and two on Sunday.
    for on in ["2026-09-28", "2026-09-29", "2026-09-30", "2026-10-01", "2026-10-02"] {
        record(&app, id, on, "09:00", "20:00");
    }
    record(&app, id, "2026-10-04", "09:00", "11:00");
    let week = |month: &str| list(&call(&app, "state", json!({ "month": month })), "issues").iter().find(|i| i["kind"] == "week").cloned();
    assert_eq!(week("2026-09"), None);
    record(&app, id, "2026-10-04", "09:00", "11:01");
    for month in ["2026-09", "2026-10"] {
        let i = week(month).unwrap();
        assert_eq!((&i["id"], &i["worked"], &i["limit"]), (&json!(format!("week:{id}:2026-09-28")), &json!(3121), &json!(52)));
    }
    let s = state(&app);
    assert_eq!(s["rows"][0]["weeks"][0], json!({ "from": "2026-09-28", "to": "2026-10-04", "worked": 3121, "left": -1 }));
    call(&app, "seen", json!({ "id": format!("week:{id}:2026-09-28"), "on": true }));
    assert_eq!(week("2026-10"), None);
}

// ---------- annual leave ----------

fn rules(basis: Basis, half: bool) -> Rules {
    Rules { basis, half, grace: 0, auto_rest: true, week_limit: 52 }
}

#[test]
fn grants_leave_by_the_first_day_and_by_the_year() {
    let of = |basis, joined: &str, on: &str| accrual::granted(d(joined), None, &rules(basis, false), d(on));
    assert_eq!(of(Basis::Joined, "2023-03-15", "2026-12-29"), 1600);
    assert_eq!(of(Basis::Joined, "2026-06-10", "2026-12-29"), 600);
    assert_eq!(of(Basis::Joined, "1995-01-02", "2026-12-29"), 2500);
    assert_eq!(of(Basis::Fiscal, "2026-01-01", "2026-12-29"), 1100);
    assert_eq!(of(Basis::Fiscal, "2025-09-01", "2026-03-02"), 1101);
    assert_eq!(accrual::granted(d("2025-09-01"), None, &rules(Basis::Fiscal, true), d("2026-03-02")), 1150);
    assert_eq!(of(Basis::None, "2023-03-15", "2026-12-29"), 0);
    // The third calendar year: 15 again, and 16 in the fifth.
    assert_eq!([of(Basis::Fiscal, "2023-05-01", "2025-06-01"), of(Basis::Fiscal, "2023-05-01", "2027-06-01")], [1500, 1600]);
    // Nothing is granted after the last day.
    assert_eq!(accrual::granted(d("2026-06-10"), Some(d("2026-09-10")), &rules(Basis::Joined, false), d("2026-12-29")), 300);
}

#[test]
fn who_joined_on_the_first_of_january_gets_the_same_on_both_bases() {
    for on in ["2020-06-01", "2021-06-01", "2022-06-01", "2023-06-01", "2025-06-01", "2060-06-01"] {
        let of = |basis| accrual::granted(d("2020-01-01"), None, &rules(basis, false), d(on));
        assert_eq!(of(Basis::Fiscal), of(Basis::Joined), "{on}");
    }
}

#[test]
fn a_month_without_the_day_uses_its_last_one() {
    assert_eq!(day::add_months(d("2026-01-31"), 1), d("2026-02-28"));
    assert_eq!(day::add_months(d("2024-02-29"), 12), d("2025-02-28"));
    assert_eq!(day::add_months(d("2024-02-29"), 48), d("2028-02-29"));
    let of = |on: &str| accrual::granted(d("2026-01-31"), None, &rules(Basis::Joined, false), d(on));
    assert_eq!([of("2026-02-27"), of("2026-02-28"), of("2026-03-31"), of("2027-01-30"), of("2027-01-31")], [0, 100, 200, 1100, 1500]);
}

#[test]
fn uses_what_ends_first() {
    let grant = |days, from: &str, until: &str| Grant { kind: "add", days, from: d(from), until: d(until) };
    let grants = [grant(500, "2026-01-01", "2026-12-31"), grant(100, "2026-05-10", "2026-06-09")];
    assert_eq!(accrual::spend(&grants, &[(d("2026-06-01"), 200)]), (vec![100, 100], 0));
    assert_eq!(accrual::spend(&grants, &[(d("2026-06-09"), 100), (d("2026-06-10"), 100)]), (vec![100, 100], 0));
    assert_eq!(accrual::spend(&grants, &[(d("2027-01-01"), 50)]), (vec![0, 0], 50));
    // Of two that end together, the one granted first.
    let grants = [grant(100, "2026-02-01", "2026-12-31"), grant(100, "2026-01-01", "2026-12-31")];
    assert_eq!(accrual::spend(&grants, &[(d("2026-06-01"), 100)]).0, [0, 100]);
}

#[test]
fn leave_over_a_weekend_takes_its_workdays() {
    let app = today();
    let id = person(&app, "가람", "2023-03-15");
    let ask = |kind: &str, from: &str, to: &str| call(&app, "leave.check", json!({ "staff": id, "kind": kind, "label": "", "from": from, "to": to }));
    assert_eq!(ask("annual", "2027-01-08", "2027-01-11"), json!({ "days": 2, "workdays": 2, "as_of": "2027-01-08", "before": 16, "after": 14 }));
    assert_eq!(ask("am", "2027-01-08", "2027-01-11")["days"], 0.5);
    call(&app, "holiday.save", json!({ "rows": [{ "day": "2027-01-11", "name": "쉬는 날" }] }));
    assert_eq!(ask("annual", "2027-01-08", "2027-01-11")["days"], 1);
    assert_eq!(ask("annual", "2027-01-09", "2027-01-10")["bad"]["from"]["key"], "bad.no_workday");
    assert_eq!(ask("other", "2027-01-08", "2027-01-08")["bad"]["label"]["key"], "bad.label_empty");
    assert_eq!(ask("annual", "2027-01-08", "2027-01-07")["bad"]["to"]["key"], "bad.range");
    assert_eq!(ask("annual", "2027-01-08", "2028-01-09")["bad"]["to"]["key"], "bad.range_long");
}

#[test]
fn refuses_leave_that_is_not_there_or_meets_another() {
    let app = today();
    // Six days so far, the seventh on 10 January.
    let id = person(&app, "가람", "2026-06-10");
    let save = |kind: &str, from: &str, to: &str| call(&app, "leave.save", json!({ "staff": id, "kind": kind, "label": "", "from": from, "to": to, "reason": "" }));
    assert_eq!(save("annual", "2027-01-01", "2027-01-08")["after"], 0);
    assert_eq!(save("pm", "2027-01-08", "2027-01-08")["bad"]["from"], json!({ "key": "bad.overlap", "vars": { "from": "2027-01-01", "to": "2027-01-08" } }));
    assert_eq!(save("annual", "2026-12-30", "2026-12-30")["bad"]["from"], json!({ "key": "bad.short", "vars": { "n": 1 } }));
    assert_eq!(save("am", "2026-12-30", "2026-12-30")["bad"]["from"]["vars"]["n"], 0.5);
    assert_eq!(save("am", "2027-01-11", "2027-01-11")["after"], 0.5);
    assert_eq!(save("pm", "2027-01-11", "2027-01-11")["after"], 0);
    assert_eq!(save("pm", "2027-01-11", "2027-01-11")["bad"]["from"]["key"], "bad.overlap");
    let b = &state(&app)["balances"][0];
    assert_eq!([&b["granted"], &b["used"], &b["pending"], &b["left"], &b["free"]], [&json!(6), &json!(0), &json!(6), &json!(6), &json!(0)]);
}

#[test]
fn of_two_that_wait_for_the_last_day_the_first_is_approved() {
    let app = today();
    let id = person(&app, "가람", "2026-06-10");
    let save = |from: &str| call(&app, "leave.save", json!({ "staff": id, "kind": "annual", "from": from, "to": from }))["id"].clone();
    let (late, early) = (save("2026-12-31"), save("2026-12-30"));
    // Five of the six days turn out to be used.
    call(&app, "adjust.save", json!({ "staff": id, "sign": "used", "days": 5, "day": "2026-12-29" }));
    let out = call(&app, "leave.decide", json!({ "ids": [late, early], "to": "approved" }));
    assert_eq!(out["done"], json!([early]));
    assert_eq!(out["failed"][0]["say"], json!({ "key": "bad.short", "vars": { "n": 1 } }));
    let again = call(&app, "leave.decide", json!({ "ids": [early], "to": "approved" }));
    assert_eq!(again["failed"][0]["say"]["key"], "bad.not_pending");
    assert_eq!(state(&app)["balances"][0]["left"], 0);
    call(&app, "leave.decide", json!({ "ids": [early], "to": "cancelled" }));
    assert_eq!(state(&app)["balances"][0]["left"], 1);
}

#[test]
fn tells_whose_days_left_would_change() {
    let app = with_sample();
    let id = id_of(&app, "김하늘");
    let dry = call(&app, "settings.save", json!({ "basis": "none", "dry": true }));
    assert_eq!(named(&dry["changes"], "김하늘"), &json!({ "staff": id, "name": "김하늘", "before": 12, "after": 0 }));
    assert_eq!(state(&app)["settings"]["basis"], "joined");
    let rev = call(&app, "rev", json!({}))["rev"].clone();
    // The day off gives the day of approved leave back.
    let on = state(&app)["leaves"].as_array().unwrap().iter().find(|l| l["name"] == "최유나").unwrap()["from"].clone();
    let dry = call(&app, "holiday.save", json!({ "rows": [{ "day": on, "name": "" }], "dry": true }));
    assert_eq!(dry["changes"], json!([{ "staff": id_of(&app, "최유나"), "name": "최유나", "before": 12, "after": 13 }]));
    let dry = call(&app, "staff.save", json!({ "id": id, "joined": "2026-12-01", "dry": true }));
    assert_eq!(dry["changes"][0]["after"], 0);
    assert_eq!(call(&app, "rev", json!({}))["rev"], rev);
}

// ---------- the sample ----------

#[test]
fn the_sample_adds_up_to_the_table_of_the_plan() {
    let app = with_sample();
    let s = state(&app);
    assert_eq!((&s["month"], &s["until"], &s["sample"], &s["records"]), (&json!("2026-12"), &json!("2026-12-28"), &json!(true), &json!(92)));
    let sum = |name: &str| {
        let x = &named(&s["rows"], name)["sum"];
        let time = |k: &str| day::write_length(x[k].as_i64().unwrap());
        format!("{} {} {} {}/{} {}/{} {} {} {}", x["came"], time("worked"), time("extra"), x["late"]["n"], x["late"]["min"], x["early"]["n"], x["early"]["min"], x["absent"], x["missing"], x["leave"])
    };
    assert_eq!(sum("김하늘"), "19 145:30 1:55 1/25 0/0 0 1 0");
    assert_eq!(sum("이서준"), "19 147:36 3:36 0/0 0/0 0 1 0");
    assert_eq!(sum("박도윤"), "18 149:46 5:46 0/0 0/0 1 0 0");
    assert_eq!(sum("최유나"), "18 145:46 3:10 0/0 1/90 0 0 1");
    assert_eq!(sum("정민재"), "18 143:03 3:03 0/0 0/0 1 0 0.5");
    assert!(list(&s, "rows").iter().all(|r| r["sum"]["workdays"] == 22));
    assert_eq!(s["holidays"], json!([{ "day": "2026-12-25", "name": "성탄절", "sample": true }]));
    let issues: Vec<(&str, &str, &str)> = list(&s, "issues").iter().map(|i| (i["kind"].as_str().unwrap(), i["name"].as_str().unwrap(), i["day"].as_str().unwrap())).collect();
    assert_eq!(issues, [("no_out", "이서준", "2026-12-23"), ("pending", "정민재", "2026-12-23"), ("no_out", "김하늘", "2026-12-24"), ("absent", "박도윤", "2026-12-28")]);
    assert_eq!(s["issues"][1]["absent"], true);
    let c = cell(&app, "정민재", "2026-12-22");
    assert_eq!((&c["came"], &c["went"], &c["worked"], &c["extra"], &c["plan"]["to"]), (&json!("08:57"), &json!("13:02"), &json!(240), &json!(0), &json!("13:00")));
    let text = s["input"]["text"].as_str().unwrap();
    for part in ["[사내 메신저] 2026년 12월 24일 목요일\n김하늘: ", "저도 12/23에", "\n2026년 12월 28일 월요일\n박도윤: ", "이서준: 1/4 오후 반차"] {
        assert!(text.contains(part), "{part} in {text}");
    }
    assert_eq!(s["input"]["base"], "2026-12-29");
}

#[test]
fn the_sample_shows_the_same_on_any_day() {
    let days = ["2026-12-29", "2027-01-01", "2027-01-15", "2027-01-18", "2026-03-01", "2026-03-31", "2028-02-29", "2027-02-28", "2028-03-01", "2026-07-31", "2026-10-31", "2026-11-16", "2024-12-31", "2026-05-14", "2026-05-15"];
    for on in days {
        let app = app_on("ko", &format!("{on} 09:00"));
        call(&app, "sample.load", json!({}));
        let s = state(&app);
        let balances: Vec<[f64; 4]> = list(&s, "balances").iter().map(|b| ["granted", "used", "left", "short"].map(|k| b[k].as_f64().unwrap())).collect();
        assert_eq!(balances, [[16.0, 4.0, 12.0, 0.0], [6.0, 1.0, 5.0, 0.0], [15.0, 12.5, 2.5, 0.0], [18.0, 6.0, 12.0, 0.0], [15.0, 3.0, 12.0, 0.0]], "{on}");
        let kinds: Vec<&str> = list(&s, "issues").iter().map(|i| i["kind"].as_str().unwrap()).collect();
        assert_eq!((kinds.len(), kinds.iter().filter(|k| **k == "no_out").count(), kinds.contains(&"absent"), kinds.contains(&"pending")), (4, 2, true, true), "{on}: {kinds:?}");
        let sum = &named(&s["rows"], "김하늘")["sum"];
        assert_eq!((&sum["late"], &named(&s["rows"], "최유나")["sum"]["early"]["min"]), (&json!({ "n": 1, "min": 25 }), &json!(90)), "{on}");
    }
}

#[test]
fn clears_the_sample_and_keeps_what_the_person_made() {
    let app = with_sample();
    let id = person(&app, "가람", "2026-01-05");
    record(&app, id, "2026-12-28", "09:00", "18:00");
    record(&app, id_of(&app, "김하늘"), "2026-12-28", "09:00", "19:00");
    call(&app, "holiday.save", json!({ "text": "2027-01-01 새해 첫날" }));
    assert_eq!(fails(&app, "sample.load", json!({})), "error.has_staff");
    call(&app, "sample.clear", json!({}));
    let s = state(&app);
    assert_eq!((list(&s, "staff").len(), &s["records"], &s["sample"], &s["input"]["text"]), (1, &json!(1), &json!(false), &json!("")));
    assert_eq!((&s["leaves"], &s["holidays"][0]["name"], list(&s, "holidays").len()), (&json!([]), &json!("새해 첫날"), 1));
    call(&app, "staff.delete", json!({ "id": id }));
    call(&app, "input.save", json!({ "text": "내가 쓴 글", "base": null }));
    call(&app, "sample.load", json!({}));
    call(&app, "sample.clear", json!({}));
    assert_eq!(state(&app)["input"]["text"], "내가 쓴 글");
}

// ---------- reading ----------

/// What a good model says to the made-up text.
fn sample_answer() -> Value {
    json!({
        "records": [
            { "name": "김하늘", "day": "2026-12-24", "came": null, "went": "18:20", "next_day": false, "quote": "오늘 퇴근 찍는 걸 깜빡했어요. 18시 20분에 나왔습니다" },
            { "name": "이서준", "date_words": "12/23에", "day": "2026-12-24", "came": null, "went": "18:55", "next_day": false, "quote": "저도 12/23에 안 찍었네요.  저녁 7시 5분 전에\n나왔어요" },
        ],
        "leaves": [
            { "name": "박도윤", "kind": "annual", "from": "2026-12-28", "to": "2026-12-28", "reason": "아이가 아파서", "quote": "아이가 아파서 오늘 하루 연차 쓸게요" },
            { "name": "이서준", "kind": "pm", "from": "2027-01-04", "to": "2027-01-04", "reason": "병원 예약", "quote": "1/4 오후 반차 쓸게요. 병원 예약이 있어요" },
            { "name": "최유나", "kind": "annual", "from": "2027-01-05", "to": "2027-01-05", "reason": null, "quote": "다음 주에 쉴게요" },
        ],
    })
}

fn read_sample() -> Arc<App> {
    let app = with_sample();
    model(&app, |_, _| Ok(sample_answer()));
    let text = state(&app)["input"]["text"].as_str().unwrap().to_string();
    read_text(&app, &text);
    app
}

fn sum(app: &Arc<App>, name: &str) -> (String, String, i64) {
    let s = state(app);
    let x = &named(&s["rows"], name)["sum"];
    (day::write_length(x["worked"].as_i64().unwrap()), day::write_length(x["extra"].as_i64().unwrap()), x["missing"].as_i64().unwrap())
}

#[test]
fn reads_the_made_up_text_applies_it_and_takes_it_back() {
    let app = read_sample();
    let s = state(&app);
    let draft = &s["draft"];
    assert_eq!((&draft["by"], &draft["dropped"], &draft["sample"], &s["reading"]), (&json!("model"), &json!(1), &json!(true), &json!(null)));
    let rows: Vec<String> = list(draft, "rows").iter().map(|r| format!("{} {} {} {}→{}", r["who"].as_str().unwrap(), r["state"].as_str().unwrap(), r["on"], r["before"], if r["kind"] == "record" { &r["after"]["went"] } else { &r["after"] })).collect();
    assert_eq!(rows, ["김하늘 fill true null→\"18:20\"", "이서준 fill true null→\"18:55\"", "박도윤 leave true 2.5→1.5", "이서준 leave true 5→4.5"]);
    assert_eq!(sum(&app, "김하늘").2, 1);

    let out = call(&app, "draft.apply", json!({}));
    assert_eq!(out, json!({ "n": 4, "changed": [{ "what": "no_out", "from": 2, "to": 0 }, { "what": "pending", "from": 1, "to": 3 }] }));
    assert_eq!(sum(&app, "김하늘"), ("153:56".into(), "2:21".into(), 0));
    assert_eq!(sum(&app, "이서준"), ("156:36".into(), "4:36".into(), 0));
    let s = state(&app);
    assert_eq!((&s["draft"], &s["input"]["text"], &s["undo"]), (&json!(null), &json!(""), &json!(true)));
    let kinds: Vec<&str> = list(&s, "issues").iter().map(|i| i["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["pending"; 3]);

    let id = list(&s, "issues").iter().find(|i| i["name"] == "박도윤").unwrap()["leave"]["id"].clone();
    call(&app, "leave.decide", json!({ "ids": [id], "to": "approved" }));
    let s = state(&app);
    let park = &named(&s["rows"], "박도윤")["sum"];
    assert_eq!((&park["absent"], &park["leave"], &named(&s["balances"], "박도윤")["left"]), (&json!(0), &json!(1), &json!(1.5)));

    // The approved leave is not taken back, nor a record changed since.
    record(&app, id_of(&app, "이서준"), "2026-12-23", "09:00", "19:30");
    assert_eq!(call(&app, "undo", json!({})), json!({ "undone": 2, "kept": 2 }));
    let s = state(&app);
    assert_eq!((sum(&app, "김하늘").2, &s["undo"], list(&s["draft"], "rows").len()), (1, &json!(false), 4));
    assert!(s["input"]["text"].as_str().unwrap().contains("김하늘"));
    assert_eq!(fails(&app, "undo", json!({})), "error.no_undo");
}

#[test]
fn takes_everything_back() {
    let app = read_sample();
    let before = state(&app);
    call(&app, "draft.apply", json!({}));
    assert_eq!(call(&app, "undo", json!({})), json!({ "undone": 4, "kept": 0 }));
    let after = state(&app);
    for k in ["rows", "leaves", "balances", "issues", "draft", "input"] {
        assert_eq!(before[k], after[k], "{k}");
    }
}

#[test]
fn asks_the_model_for_each_piece_with_the_day_above_it() {
    let app = with_sample();
    let asked = model(&app, |_, _| Ok(json!({ "records": [], "leaves": [] })));
    let line = "이서준: 점심 회식은 어디로 갈까요? 다들 좋은 곳을 알려 주세요\n";
    let text = format!("2026년 12월 24일 목요일\n{}", line.repeat(250));
    let s = read_text(&app, &text);
    assert_eq!((&s["reading"], &s["draft"]["rows"]), (&json!(null), &json!([])));
    let asked = lock(&asked).clone();
    assert!(asked.len() > 2);
    let inputs: Vec<Value> = asked.iter().map(|p| serde_json::from_str(p["input"].as_str().unwrap()).unwrap()).collect();
    assert_eq!(inputs.iter().map(|i| i["text"].as_str().unwrap()).collect::<String>(), text);
    assert!(inputs.iter().all(|i| i["text"].as_str().unwrap().chars().count() <= 4000));
    assert_eq!((&inputs[0]["date_line"], &inputs[1]["date_line"]), (&json!(null), &json!("2026년 12월 24일 목요일")));
    assert_eq!((&inputs[0]["base_date"], &inputs[0]["base_weekday"], &inputs[0]["language"]), (&json!("2026-12-29"), &json!("Tuesday"), &json!("ko")));
    assert_eq!(inputs[0]["staff"][0].as_object().unwrap().keys().collect::<Vec<_>>(), ["ends", "name", "starts", "workdays"]);
    assert_eq!(asked[0]["timeout_s"], 90);
}

#[test]
fn a_failed_reading_keeps_what_was_read_and_goes_on_from_there() {
    let app = with_sample();
    let text = format!("김하늘: 2026-12-28 18:30 퇴근\n{}박도윤: 2026-12-28 10:00 출근", "점심은 어디로 갈까요?\n".repeat(400));
    let row = |name: &str, came: Value, went: Value, quote: &str| json!({ "name": name, "day": "2026-12-28", "came": came, "went": went, "next_day": false, "quote": quote });
    let first = json!({ "records": [row("김하늘", json!(null), json!("18:30"), "18:30 퇴근")], "leaves": [] });
    let (a, last) = (first.clone(), json!({ "records": [row("박도윤", json!("10:00"), json!(null), "10:00 출근")], "leaves": [] }));
    let asked = model(&app, move |n, _| if n == 0 { Ok(a.clone()) } else { Err("no answer".into()) });
    let s = read_text(&app, &text);
    // The second piece was asked for twice.
    assert_eq!((lock(&asked).len(), &s["reading"]["state"], &s["reading"]["done"]), (3, &json!("failed"), &json!(1)));
    assert_eq!(list(&s["draft"], "rows").len(), 1);
    assert_eq!(s["input"]["text"], text);
    model(&app, move |_, i| Ok(if i["text"].as_str().unwrap().contains("박도윤") { last.clone() } else { json!({ "records": [], "leaves": [] }) }));
    call(&app, "read.resume", json!({}));
    let s = read_all(&app);
    assert_eq!((&s["reading"], list(&s["draft"], "rows").len()), (&json!(null), 2));
}

#[test]
fn applying_keeps_what_is_not_read_yet() {
    let app = with_sample();
    let text = format!("김하늘: 2026-12-24 18:20 퇴근\n{}박도윤: 2026-12-28 10:00 출근", "점심은 어디로 갈까요?\n".repeat(400));
    let row = |name: &str, day: &str, came: Value, went: Value, quote: &str| json!({ "records": [{ "name": name, "day": day, "came": came, "went": went, "next_day": false, "quote": quote }], "leaves": [] });
    let (a, last) = (row("김하늘", "2026-12-24", json!(null), json!("18:20"), "18:20 퇴근"), row("박도윤", "2026-12-28", json!("10:00"), json!(null), "10:00 출근"));
    model(&app, move |n, _| if n == 0 { Ok(a.clone()) } else { Err("no answer".into()) });
    let before = read_text(&app, &text);
    call(&app, "draft.apply", json!({}));
    let s = state(&app);
    assert_eq!((&s["draft"], &s["reading"]["state"], &s["reading"]["done"], &s["input"]["text"]), (&json!(null), &json!("failed"), &json!(1), &json!(text)));
    call(&app, "undo", json!({}));
    let s = state(&app);
    assert_eq!((&s["draft"], &s["input"], list(&s["draft"], "rows").len()), (&before["draft"], &before["input"], 1));

    call(&app, "draft.apply", json!({}));
    model(&app, move |_, i| Ok(if i["text"].as_str().unwrap().contains("박도윤") { last.clone() } else { json!({ "records": [], "leaves": [] }) }));
    call(&app, "read.resume", json!({}));
    let s = read_all(&app);
    assert_eq!((&s["reading"], list(&s["draft"], "rows").len(), &s["draft"]["rows"][0]["who"]), (&json!(null), 1, &json!("박도윤")));
    call(&app, "draft.apply", json!({}));
    assert_eq!(state(&app)["input"]["text"], "");
}

#[test]
fn emptying_the_box_ends_a_reading_that_was_left() {
    let app = with_sample();
    let text = format!("김하늘: 2026-12-24 18:20 퇴근\n{}", "점심은 어디로 갈까요?\n".repeat(400));
    let row = json!({ "records": [{ "name": "김하늘", "day": "2026-12-24", "came": null, "went": "18:20", "next_day": false, "quote": "18:20 퇴근" }], "leaves": [] });
    model(&app, move |n, _| if n == 0 { Ok(row.clone()) } else { Err("no answer".into()) });
    read_text(&app, &text);
    let empty = || call(&app, "input.save", json!({ "text": " ", "base": null }));
    empty();
    assert_eq!(state(&app)["reading"]["done"], 1, "its rows are still there");
    call(&app, "draft.apply", json!({}));
    call(&app, "input.save", json!({ "text": "다른 글", "base": null }));
    assert_eq!(state(&app)["reading"]["done"], 1);
    empty();
    assert_eq!(state(&app)["reading"], json!(null));
}

#[test]
fn applying_keeps_a_text_the_rows_are_not_from() {
    let app = with_sample();
    call(&app, "input.save", json!({ "text": "아직 읽지 않은 글", "base": null }));
    file(&app, "a.csv", "이름,날짜,퇴근\n김하늘,2026-12-24,18:20\n".as_bytes(), json!(null));
    call(&app, "draft.apply", json!({}));
    assert_eq!(state(&app)["input"]["text"], "아직 읽지 않은 글");
}

#[test]
fn reads_every_line_of_many_short_ones() {
    let app = today();
    let answer = |i: &Value| {
        let row = |l: &str| json!({ "name": l.split(' ').next(), "date_words": null, "day": "2026-12-28", "came": "09:00", "went": null, "next_day": false, "quote": l });
        json!({ "records": i["text"].as_str().unwrap().lines().map(row).take(100).collect::<Vec<_>>(), "leaves": [] })
    };
    model(&app, move |_, i| Ok(answer(i)));
    let s = read_text(&app, &(0..250).map(|n| format!("직원{n:03} 9:{:02} 출근\n", n % 60)).collect::<String>());
    assert_eq!((list(&s["draft"], "rows").len(), &s["draft"]["dropped"]), (250, &json!(0)));
    // A week on one line is up to five records.
    let week = "가람 월 9:00-18:00 화 9:00-18:00 수 9:00-18:00 목 9:00-18:00 금 9:00-18:00\n";
    assert!(reader::pieces(&week.repeat(40)).iter().all(|p| p.lines().count() <= 20));
}

#[test]
fn tells_when_an_answer_was_as_long_as_it_may_be() {
    let app = today();
    let of = |n: usize| {
        let row = json!({ "name": "가람", "date_words": null, "day": null, "came": "09:00", "went": null, "next_day": false, "quote": "모두 9시" });
        model(&app, move |_, _| Ok(json!({ "records": vec![row.clone(); n], "leaves": [] })));
        read_text(&app, "모두 9시에 왔어요")["draft"]["full"].clone()
    };
    assert_eq!((of(99), of(100)), (json!(false), json!(true)));
}

#[test]
fn a_day_without_a_year_is_the_one_nearest_to_the_base() {
    let app = today();
    person(&app, "가람", "2020-01-05");
    let of = |base: &str, day: &str| {
        let (quote, words) = (format!("{day} 09:00 출근"), day.to_string());
        model(&app, move |_, _| Ok(json!({ "records": [{ "name": "가람", "date_words": words, "day": null, "came": "09:00", "went": null, "next_day": false, "quote": quote }], "leaves": [] })));
        call(&app, "read", json!({ "text": format!("가람: {day} 09:00 출근"), "base": base }));
        let read = read_all(&app)["draft"]["rows"][0]["day"].clone();
        call(&app, "read", json!({ "text": format!("이름,날짜,출근\n가람,{day},09:00\n"), "base": base }));
        assert_eq!(state(&app)["draft"]["rows"][0]["day"], read, "{base} {day}");
        read
    };
    let table = [("2026-12-27", "12/29", "2026-12-29"), ("2026-12-27", "12/30", "2025-12-30"), ("2026-12-29", "12/28", "2026-12-28"), ("2025-01-10", "12/28", "2024-12-28"), ("2025-01-10", "1/13", "2025-01-13")];
    for (base, day, date) in table {
        assert_eq!(of(base, day), date, "{base} {day}");
    }
}

/// A model that answers only when it is let go.
fn held(app: &Arc<App>, answer: Value) -> (Arc<Mutex<Vec<Value>>>, Arc<Mutex<bool>>) {
    let go = Arc::new(Mutex::new(false));
    let wait = go.clone();
    let asked = model(app, move |_, _| {
        while !*lock(&wait) {
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(answer.clone())
    });
    (asked, go)
}

#[test]
fn a_late_answer_does_not_come_back_after_stopping_or_clearing() {
    for (method, left) in [("read.stop", json!("stopped")), ("draft.clear", json!(null)), ("sample.clear", json!(null))] {
        let app = with_sample();
        let (asked, go) = held(&app, sample_answer());
        let text = state(&app)["input"]["text"].clone();
        call(&app, "read", json!({ "text": text, "base": null }));
        until("asked", || !lock(&asked).is_empty());
        // Other work goes on while the model thinks.
        assert_eq!(state(&app)["reading"], json!({ "state": "reading", "done": 0, "total": 1 }));
        assert_eq!(call(&app, "rev", json!({}))["reading"], true);
        call(&app, "seen", json!({ "id": "holiday:2026-12-01", "on": false }));
        assert_eq!(fails(&app, "read", json!({ "text": text })), "error.busy");
        assert_eq!(fails(&app, "draft.apply", json!({})), "error.busy");
        call(&app, method, json!({}));
        *lock(&go) = true;
        until("the thread ends", || lock(&app.reading).is_empty());
        let s = state(&app);
        assert_eq!((&s["reading"]["state"], &s["draft"]), (&left, &json!(null)), "{method}");
    }
}

#[test]
fn a_reading_cut_off_by_a_restart_is_stopped_and_can_go_on() {
    let app = with_sample();
    let (asked, go) = held(&app, sample_answer());
    let text = state(&app)["input"]["text"].clone();
    call(&app, "read", json!({ "text": text, "base": null }));
    until("asked", || !lock(&asked).is_empty());
    // As after a restart: the job is kept, its thread is not.
    lock(&app.reading).clear();
    assert_eq!(state(&app)["reading"]["state"], "stopped");
    model(&app, |_, _| Ok(sample_answer()));
    call(&app, "read.resume", json!({}));
    assert_eq!(list(&read_all(&app)["draft"], "rows").len(), 4);
    *lock(&go) = true;
}

#[test]
fn checks_what_the_model_said() {
    let app = with_sample();
    let r = |name: &str, on: Value, came: Value, went: Value| json!({ "name": name, "day": on, "came": came, "went": went, "next_day": false, "quote": "메모" });
    let l = |name: &str, kind: &str, from: Value, to: Value| json!({ "name": name, "kind": kind, "from": from, "to": to, "reason": null, "quote": "메모" });
    let answer = json!({
        "records": [
            r("김하늘 대리님", json!("2026-12-30"), json!("09:00"), json!(null)), r("김하늘", json!(null), json!("09:00"), json!(null)), r("김하늘", json!("2026-12-28"), json!("9시쯤"), json!(null)),
            r("김하늘", json!("2026-12-28"), json!(null), json!(null)), r("모르는이", json!("2026-12-28"), json!("09:00"), json!("18:00")), { "name": "김하늘", "day": "2026-12-28", "came": "09:00", "went": null, "next_day": false, "quote": "" },
        ],
        "leaves": [l("최유나", "병가", json!("2026-12-30"), json!("2026-12-30")), l("최유나", "연차", json!("2026-12-31"), json!("2026-12-30")), l("최유나", "annual", json!(null), json!(null)), l("박도윤", "annual", json!("2026-12-29"), json!("2027-01-05"))],
    });
    model(&app, move |_, _| Ok(answer.clone()));
    let s = read_text(&app, "메모");
    let rows = list(&s["draft"], "rows");
    assert_eq!((rows.len(), &s["draft"]["dropped"]), (9, &json!(1)));
    assert_eq!([problem(&rows[0], "day"), problem(&rows[1], "day"), problem(&rows[2], "came"), problem(&rows[3], "came"), problem(&rows[4], "staff")], ["bad.future", "bad.day", "bad.time", "bad.no_times", "bad.person"]);
    assert_eq!((&rows[5]["leave_kind"], &rows[5]["label"], &rows[5]["state"], &rows[5]["days"]), (&json!("other"), &json!("병가"), &json!("leave"), &json!(0)));
    assert_eq!((&rows[6]["leave_kind"], problem(&rows[6], "to"), problem(&rows[7], "from")), (&json!("annual"), "bad.range".into(), "bad.day".into()));
    assert_eq!(rows[8]["problems"]["from"], json!({ "key": "bad.short", "vars": { "n": 3.5 } }));
    assert!(rows.iter().all(|r| (r["state"] == "fix") != (r["on"] == true)));
}

#[test]
fn a_quote_may_have_plain_quotation_marks() {
    let app = with_sample();
    model(&app, |_, _| Ok(json!({ "records": [{ "name": "이서준", "day": "2026-12-23", "came": null, "went": "18:55", "next_day": false, "quote": "didn't clock out" }], "leaves": [] })));
    let s = read_text(&app, "이서준: I didn’t clock out. It was 18:55");
    assert_eq!((list(&s["draft"], "rows").len(), &s["draft"]["dropped"]), (1, &json!(0)));
}

// ---------- the table to check ----------

fn paste(app: &Arc<App>, text: &str) -> Vec<Value> {
    assert_eq!(call(app, "read", json!({ "text": text, "base": "2026-12-29" })), json!({ "by": "table" }));
    list(&state(app)["draft"], "rows").clone()
}

#[test]
fn a_pasted_table_needs_no_model() {
    let app = with_sample();
    let rows = paste(&app, "이름\t날짜\t출근\t퇴근\t휴게(분)\t비고\n김하늘\t2026-12-24\t\t18:20\t\t\n김하늘\t12/28\t08:30\t26:10\t30\t야근\n이서준\t12월 28일\t오전 9:05\t6:10 PM\t\t\n박도윤\t2026-12-40\t10:00\t19:00\t\t\n최유나\t12/28\t9시쯤\t18:00\t\t\n");
    assert_eq!(rows.iter().map(|r| r["state"].as_str().unwrap()).collect::<Vec<_>>(), ["fill", "change", "change", "fix", "fix"]);
    assert_eq!((&rows[1]["went"], &rows[1]["next"], &rows[1]["rest"], &rows[1]["on"]), (&json!("02:10"), &json!(true), &json!(30), &json!(false)));
    assert_eq!((&rows[2]["came"], &rows[2]["went"], &rows[2]["quote"]), (&json!("09:05"), &json!("18:10"), &json!(null)));
    assert_eq!((problem(&rows[3], "day"), rows[3]["day"].as_str().unwrap()), ("bad.day".into(), "2026-12-40"));
    assert_eq!((problem(&rows[4], "came"), rows[4]["quote"].as_str().unwrap()), ("bad.time".into(), "최유나 | 12/28 | 9시쯤 | 18:00 |  |"));
    // Corrected, the row can go in.
    call(&app, "draft.set", json!({ "id": rows[3]["id"], "set": { "day": "2026-12-28" } }));
    let row = state(&app)["draft"]["rows"][3].clone();
    assert_eq!((&row["state"], &row["on"], &row["by_hand"], &row["after"]["went"]), (&json!("new"), &json!(true), &json!(true), &json!("19:00")));
}

#[test]
fn puts_the_rows_of_one_day_together() {
    let app = today();
    person(&app, "가람", "2026-01-05");
    let rows = paste(&app, "직원,일자,출근,퇴근\n가람,2026-12-28,09:10,\n가 람,2026-12-28,08:50,12:00\n가람님,2026-12-28,,18:05\n가람,2026-12-27,22:00,06:00\n");
    assert_eq!(rows.len(), 2);
    assert_eq!((&rows[0]["after"]["came"], &rows[0]["after"]["went"]), (&json!("08:50"), &json!("18:05")));
    assert_eq!((&rows[1]["after"]["went"], &rows[1]["next"]), (&json!("06:00"), &json!(true)));
    let edited = |set: Value| {
        call(&app, "draft.set", json!({ "id": rows[1]["id"], "set": set }));
        state(&app)["draft"]["rows"][1].clone()
    };
    let r = edited(json!({ "came": "22:00", "went": "06:00", "next": false }));
    assert_eq!((problem(&r, "went"), &r["next"], &r["on"]), ("bad.went_early".into(), &json!(false), &json!(false)));
    assert_eq!(edited(json!({ "went": "07:00" }))["next"], true);
}

#[test]
fn a_row_turned_off_stays_by_itself() {
    let app = with_sample();
    let rows = paste(&app, "이름,날짜,퇴근\n하늘이,2026-12-24,21:00\n김하늘,2026-12-24,18:20\n");
    call(&app, "draft.set", json!({ "id": rows[0]["id"], "set": { "on": false } }));
    call(&app, "draft.link", json!({ "who": "하늘이", "staff": id_of(&app, "김하늘") }));
    assert_eq!(list(&state(&app)["draft"], "rows").len(), 2);
    call(&app, "draft.apply", json!({}));
    assert_eq!(cell(&app, "김하늘", "2026-12-24")["went"], "18:20");
}

#[test]
fn the_same_time_twice_is_not_a_whole_day() {
    let app = today();
    person(&app, "가람", "2026-01-05");
    let rows = paste(&app, "이름,날짜,출근,퇴근\n가람,2026-12-28,09:00,09:00\n가람,2026-12-24,09:00,09:00\n가람,2026-12-24,18:00,18:00\n");
    assert_eq!((problem(&rows[0], "went"), &rows[0]["on"]), ("bad.went_early".into(), &json!(false)));
    assert_eq!((&rows[1]["after"]["came"], &rows[1]["after"]["went"], &rows[1]["next"]), (&json!("09:00"), &json!("18:00"), &json!(false)));
    call(&app, "draft.set", json!({ "id": rows[0]["id"], "set": { "next": true } }));
    assert_eq!(state(&app)["draft"]["rows"][0]["state"], "new");
}

#[test]
fn the_coming_of_a_night_fills_a_blank() {
    let app = today();
    let id = person(&app, "가람", "2026-01-05");
    record(&app, id, "2026-12-22", "", "06:00");
    let rows = paste(&app, "이름,날짜,출근\n가람,2026-12-22,22:00\n");
    assert_eq!((&rows[0]["state"], &rows[0]["on"], &rows[0]["after"]["next"]), (&json!("fill"), &json!(true), &json!(true)));
    let rows = paste(&app, "이름,날짜,출근,퇴근\n가람,2026-12-22,22:00,07:00\n");
    assert_eq!(rows[0]["state"], "change");
}

#[test]
fn a_name_that_is_told_leaves_the_rows_with_a_person() {
    let app = today();
    let (a, b) = (person(&app, "가람", "2026-01-05"), person(&app, "나루", "2026-01-05"));
    let rows = paste(&app, "이름,날짜,출근\n민수,2026-12-21,09:00\n민수,2026-12-23,09:00\n");
    call(&app, "draft.set", json!({ "id": rows[0]["id"], "set": { "staff": a } }));
    call(&app, "draft.link", json!({ "who": "민수", "staff": b }));
    let s = state(&app);
    assert_eq!((&s["draft"]["rows"][0]["staff"], &s["draft"]["rows"][1]["staff"]), (&json!(a), &json!(b)));
}

#[test]
fn taking_back_leaves_a_person_who_was_changed() {
    let app = today();
    let add = || {
        paste(&app, "이름,날짜,출근\n새로미,2026-12-28,09:00\n");
        call(&app, "draft.link", json!({ "who": "새로미", "joined": "2026-12-01" }));
        call(&app, "draft.apply", json!({}));
        id_of(&app, "새로미")
    };
    let names = || list(&state(&app), "staff").iter().map(|s| s["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let id = add();
    call(&app, "staff.save", json!({ "id": id, "starts": "10:00", "ends": "19:00" }));
    assert_eq!(call(&app, "undo", json!({})), json!({ "undone": 1, "kept": 1 }));
    assert_eq!(names(), ["새로미"]);
    call(&app, "staff.delete", json!({ "id": id }));
    call(&app, "draft.clear", json!({}));

    // Nor is another one taken for the person who was added.
    let id = add();
    call(&app, "staff.delete", json!({ "id": id }));
    assert!(person(&app, "나루", "2026-01-05") > id);
    call(&app, "undo", json!({}));
    assert_eq!(names(), ["나루"]);
}

#[test]
fn says_once_who_a_name_is() {
    let app = with_sample();
    let rows = paste(&app, "이름,날짜,출근,퇴근\n하늘이,2026-12-24,,18:20\n하늘이,2026-12-05,09:00,12:00\n새로미 대리,2026-12-28,09:00,18:00\n새로미,2026-12-24,09:00,18:00\n");
    assert!(rows.iter().all(|r| problem(r, "staff") == "bad.person"));
    let id = id_of(&app, "김하늘");
    call(&app, "draft.link", json!({ "who": "하늘이", "staff": id }));
    assert_eq!(call(&app, "draft.link", json!({ "who": "새로미", "joined": "언젠가" }))["bad"]["joined"]["key"], "bad.day");
    call(&app, "draft.link", json!({ "who": "새로미", "joined": "2026-12-01" }));
    let rows = state(&app)["draft"]["rows"].clone();
    assert_eq!(rows.as_array().unwrap().iter().map(|r| r["state"].as_str().unwrap()).collect::<Vec<_>>(), ["fill", "new", "new", "new"]);
    assert_eq!((&rows[0]["staff"], &rows[2]["staff"], &rows[2]["joined"]), (&json!(id), &json!(null), &json!("2026-12-01")));
    call(&app, "draft.set", json!({ "id": rows[1]["id"], "set": { "on": false } }));
    let out = call(&app, "draft.apply", json!({}));
    assert_eq!((&out["n"], out["changed"].as_array().unwrap().iter().find(|c| c["what"] == "staff").unwrap()), (&json!(3), &json!({ "what": "staff", "from": 5, "to": 6 })));
    assert_eq!((&cell(&app, "새로미", "2026-12-24")["state"], &cell(&app, "김하늘", "2026-12-05")["state"]), (&json!("done"), &json!("off")));
    call(&app, "undo", json!({}));
    assert_eq!(list(&state(&app), "staff").len(), 5);
}

#[test]
fn a_row_can_become_leave_and_the_next_sees_it() {
    let app = with_sample();
    let rows = paste(&app, "이름,날짜,출근,퇴근\n박도윤,2026-12-28,10:00,19:00\n박도윤,2026-12-29,10:00,19:00\n");
    for r in &rows {
        call(&app, "draft.set", json!({ "id": r["id"], "set": { "kind": "leave" } }));
    }
    let rows = state(&app)["draft"]["rows"].clone();
    assert_eq!([&rows[0]["before"], &rows[0]["after"], &rows[1]["before"], &rows[1]["after"]], [&json!(2.5), &json!(1.5), &json!(1.5), &json!(0.5)]);
    call(&app, "draft.drop", json!({ "ids": [rows[0]["id"]] }));
    assert_eq!(state(&app)["draft"]["rows"][0]["before"], 2.5);
    call(&app, "draft.set", json!({ "id": rows[1]["id"], "set": { "on": false } }));
    assert_eq!(fails(&app, "draft.apply", json!({})), "error.nothing");
}

// ---------- files, days and times ----------

fn file(app: &Arc<App>, name: &str, bytes: &[u8], map: Value) -> Value {
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    call(app, "read.file", json!({ "name": name, "data": data, "base": "2026-12-29", "map": map }))
}

#[test]
fn keeps_commas_and_lines_inside_quotes() {
    let rows = table::split("이름,메모\r\n\"김, 하늘\",\"두 줄\n\"\"인용\"\"\"\r\n\r\n이서준,", ',');
    assert_eq!(rows, [vec!["이름", "메모"], vec!["김, 하늘", "두 줄\n\"인용\""], vec!["이서준", ""]]);
}

#[test]
fn reads_older_encodings_of_the_language() {
    let text = "이름,날짜,출근\n";
    assert_eq!(table::decode(&encoding_rs::EUC_KR.encode(text).0, "ko"), text);
    assert_eq!(table::decode(text.as_bytes(), "ko"), text);
    assert_eq!(table::decode(&[&b"\xff\xfe"[..], &text.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>()].concat(), "en"), text);
    assert_eq!(table::decode(&encoding_rs::SHIFT_JIS.encode("氏名,出勤").0, "ja"), "氏名,出勤");
    assert_eq!(table::decode(&encoding_rs::GB18030.encode("姓名,上班").0, "zh-Hans"), "姓名,上班");
    assert_eq!(table::decode(b"employ\xe9", "fr"), "employé");
}

#[test]
fn reads_files_and_asks_for_columns_it_does_not_know() {
    let app = with_sample();
    let euc = encoding_rs::EUC_KR.encode("이름;날짜;퇴근\n김하늘;2026-12-24;18:20\n").0.into_owned();
    assert_eq!(file(&app, "근태.CSV", &euc, json!(null)), json!({ "by": "table" }));
    assert_eq!(state(&app)["draft"]["rows"][0]["state"], "fill");
    let odd = "a,b,c\n12/24,김하늘,18:20\n12/23,이서준,18:55\n".as_bytes();
    assert_eq!(file(&app, "x.csv", odd, json!(null)), json!({ "by": "columns", "head": ["a", "b", "c"], "rows": [["12/24", "김하늘", "18:20"], ["12/23", "이서준", "18:55"]], "n": 2 }));
    assert_eq!(file(&app, "x.csv", odd, json!({ "name": 1, "day": 0 }))["bad"]["file"]["key"], "bad.columns");
    assert_eq!(file(&app, "x.csv", odd, json!({ "name": 1, "day": 0, "went": 2, "first": false })), json!({ "by": "table" }));
    assert_eq!(list(&state(&app)["draft"], "rows").len(), 2);
    file(&app, "x.csv", odd, json!({ "name": 1, "day": 0, "went": 2, "first": true }));
    assert_eq!(list(&state(&app)["draft"], "rows").len(), 3);
    assert_eq!(file(&app, "x.txt", "글".as_bytes(), json!(null)), json!({ "by": "text", "text": "글" }));
    assert_eq!(file(&app, "x.pdf", b"x", json!(null))["bad"]["file"]["key"], "bad.file_kind");
    assert_eq!(file(&app, "x.csv", b" \n", json!(null))["bad"]["file"]["key"], "bad.file_empty");
}

#[test]
fn stops_what_is_too_long_before_reading_it() {
    let app = with_sample();
    let bad = |v: Value, k: &str| v["bad"][k].clone();
    assert_eq!(bad(call(&app, "read", json!({ "text": "가".repeat(10_003) })), "text"), json!({ "key": "bad.text_long", "vars": { "n": 3 } }));
    assert_eq!(bad(call(&app, "read", json!({ "text": " \n" })), "text")["key"], "bad.text_empty");
    let rows = |n: usize| format!("이름,날짜,출근\n{}", "김하늘,12/24,9:00\n".repeat(n));
    assert_eq!(bad(file(&app, "x.csv", rows(2001).as_bytes(), json!(null)), "file"), json!({ "key": "bad.rows_long", "vars": { "n": 1 } }));
    assert_eq!(file(&app, "x.csv", rows(2000).as_bytes(), json!(null)), json!({ "by": "table" }));
    assert_eq!(bad(file(&app, "x.csv", &vec![b'a'; 2 * 1024 * 1024 + 1025], json!(null)), "file"), json!({ "key": "bad.file_big", "vars": { "n": 2 } }));
    assert_eq!(bad(file(&app, "x.txt", "a".repeat(10_001).as_bytes(), json!(null)), "file")["key"], "bad.text_long");
}

#[test]
fn reads_days_as_people_write_them() {
    let base = d("2026-12-29");
    let of = |s: &str, lang: &str| words::date(s, base, lang).map(day::write).unwrap_or_default();
    for s in ["2026-12-24", "2026.12.24", "2026. 12. 24.", "2026/12/24", "20261224", "12/24", "12월 24일", "12월 24일(목)", "2026년 12월 24일 목요일", "2026-12-24 00:00:00", "26.12.24"] {
        assert_eq!(of(s, "ko"), "2026-12-24", "{s}");
    }
    assert_eq!([of("12/29", "ko"), of("12/30", "ko"), of("2/29", "ko")], ["2026-12-29", "2025-12-30", "2024-02-29"]);
    assert_eq!([of("03/04/2026", "en"), of("03/04/2026", "fr"), of("03/04/2026", "es"), of("03/04/2026", "pt-BR")], ["2026-03-04", "2026-04-03", "2026-04-03", "2026-04-03"]);
    assert_eq!([of("24/12/2026", "en"), of("12/24/2026", "fr"), of("3/4", "fr")], ["2026-12-24", "2026-12-24", "2026-04-03"]);
    for s in ["2026-13-01", "2026-02-30", "어제", "", "12", "1224", "9:05", "2026-12"] {
        assert_eq!(of(s, "ko"), "", "{s}");
    }
}

#[test]
fn reads_times_as_people_write_them() {
    let of = |s: &str| words::time(s).map(|t| format!("{}:{:02}", t / 60, t % 60)).unwrap_or_default();
    for s in ["9:05", "09:05", "09:05:30", "0905", "905", "오전 9:05", "9:05 AM", "9시 5분", "午前9:05"] {
        assert_eq!(of(s), "9:05", "{s}");
    }
    assert_eq!([of("9:05 PM"), of("오후 6시"), of("오후 12:10"), of("오전 12:10"), of("6시 반"), of("24:00"), of("29:59")], ["21:05", "18:00", "12:10", "0:10", "6:30", "24:00", "29:59"]);
    for s in ["30:00", "9:60", "9", "9시쯤", "", "아침", "12345"] {
        assert_eq!(of(s), "", "{s}");
    }
}

#[test]
fn finds_the_lines_that_tell_the_day() {
    for s in ["[사내 메신저] 2026년 12월 24일 목요일", "--------------- 2026-12-24 ---------------", "December 24, 2026", "12/28 (월)", "12월 28일"] {
        assert!(words::is_day_line(s), "{s}");
    }
    for s in ["이서준: 저도 12/23에 안 찍었네요. 저녁 7시 5분 전에 나왔어요", "18시 20분에 나왔습니다", "점심 회식"] {
        assert!(!words::is_day_line(s), "{s}");
    }
    let long = "가".repeat(9000);
    assert_eq!(reader::pieces(&long).iter().map(|p| p.chars().count()).collect::<Vec<_>>(), [4000, 4000, 1000]);
}

// ---------- the fields ----------

#[test]
fn names_the_fields_that_are_wrong() {
    let app = today();
    let id = person(&app, "김 하늘", "2026-01-05");
    let bad = |method: &str, args: Value| {
        let out = call(&app, method, args);
        out["bad"].as_object().unwrap_or_else(|| panic!("{out}")).iter().map(|(k, v)| format!("{k}={}", v["key"].as_str().unwrap())).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(bad("staff.save", json!({ "name": "김하늘", "joined": "", "last_day": null, "weekdays": [], "starts": "25:00", "ends": "18:00", "used": -1 })), "joined=bad.day name=bad.name_taken starts=bad.time used=bad.days weekdays=bad.weekdays");
    assert_eq!(bad("staff.save", json!({ "id": id, "name": " ", "last_day": "2026-01-04" })), "last_day=bad.last_before_joined name=bad.name_empty");
    let day = |v: Value| {
        let mut x = json!({ "staff": id, "day": "2026-12-28", "came": null, "went": null, "next": false, "rest": null, "note": null });
        x.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
        x
    };
    assert_eq!(bad("record.save", day(json!({}))), "came=bad.no_times");
    assert_eq!(bad("record.save", day(json!({ "came": "09:00", "went": "10:00", "next": true }))), "went=bad.stay_long");
    for went in ["08:30", "09:00"] {
        assert_eq!(bad("record.save", day(json!({ "came": "09:00", "went": went }))), "went=bad.went_early");
    }
    assert_eq!(bad("record.save", day(json!({ "came": "09:00", "went": "10:00", "rest": 60 }))), "rest=bad.rest_long");
    assert_eq!(bad("record.save", day(json!({ "came": "x", "rest": -1, "note": "가".repeat(201), "day": "2026-12-30" }))), "came=bad.time day=bad.future note=bad.note_long rest=bad.rest");
    assert_eq!(bad("adjust.save", json!({ "staff": id, "sign": "add", "days": 0.001, "day": "2026-12-28", "until": "2026-12-27", "note": "" })), "days=bad.days until=bad.range");
    assert_eq!(bad("settings.save", json!({ "grace": 121, "week_limit": 169 })), "grace=bad.grace week_limit=bad.week_limit");
    assert_eq!(bad("holiday.save", json!({ "text": "언젠가" })), "text=bad.holiday_text");
    assert_eq!(form::hundredths(&json!(2.555)), None);
}

#[test]
fn removes_and_puts_back() {
    let app = with_sample();
    let id = id_of(&app, "김하늘");
    let before = state(&app);
    let removed = call(&app, "record.delete", json!({ "staff": id, "day": "2026-12-28" }))["removed"].clone();
    assert_eq!(cell(&app, "김하늘", "2026-12-28")["has"], false);
    call(&app, "record.restore", json!({ "removed": removed }));
    let adjustment = named(&before["balances"], "김하늘")["adjustments"][0]["id"].clone();
    let removed = call(&app, "adjust.delete", json!({ "id": adjustment }))["removed"].clone();
    assert_eq!(named(&state(&app)["balances"], "김하늘")["left"], 16);
    call(&app, "adjust.restore", json!({ "removed": removed }));
    let after = state(&app);
    for k in ["rows", "balances", "issues"] {
        assert_eq!(before[k], after[k], "{k}");
    }
}

#[test]
fn a_new_person_starts_with_the_days_already_used() {
    let app = today();
    assert_eq!(call(&app, "staff.peek", json!({ "joined": "2023-03-15" })), json!({ "granted": 16 }));
    assert_eq!(call(&app, "staff.peek", json!({ "joined": "2023-3" })), json!({ "granted": null }));
    call(&app, "staff.save", json!({ "name": "가람", "joined": "2023-03-15", "weekdays": [1, 2], "starts": "09:00", "ends": "18:00", "used": 3.5 }));
    let b = &state(&app)["balances"][0];
    assert_eq!((&b["left"], &b["years"], &b["months"], &b["next"], &b["soon"]), (&json!(12.5), &json!(3), &json!(9), &json!({ "days": 12.5, "until": "2027-03-14" }), &json!(false)));
    // The period before, this one and the next.
    assert_eq!(b["grants"].as_array().unwrap().iter().map(|g| (g["days"].as_i64().unwrap(), g["state"].as_str().unwrap())).collect::<Vec<_>>(), [(15, "expired"), (16, "granted"), (16, "planned")]);
}

#[test]
fn an_empty_day_may_be_a_day_off() {
    let app = today();
    let (a, b) = (person(&app, "가람", "2026-01-05"), person(&app, "나루", "2026-01-05"));
    for on in ["2026-12-21", "2026-12-23"] {
        record(&app, a, on, "09:00", "18:00");
        record(&app, b, on, "09:00", "18:00");
    }
    let ids = || list(&state(&app), "issues").iter().map(|i| i["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(ids(), ["holiday:2026-12-22"]);
    assert_eq!((&state(&app)["issues"][0]["n"], &state(&app)["issues"][0]["staff"]), (&json!(2), &json!(null)));
    call(&app, "seen", json!({ "id": "holiday:2026-12-22", "on": true }));
    assert_eq!((ids().len(), &state(&app)["rows"][0]["sum"]["absent"]), (0, &json!(1)));
    call(&app, "seen", json!({ "id": "holiday:2026-12-22", "on": false }));
    record(&app, a, "2026-12-22", "09:00", "18:00");
    assert_eq!(ids(), [format!("absent:{b}:2026-12-22")]);
    call(&app, "seen", json!({ "id": format!("absent:{b}:2026-12-22"), "on": true }));
    assert!(ids().is_empty());
    call(&app, "record.delete", json!({ "staff": a, "day": "2026-12-22" }));
    call(&app, "seen", json!({ "id": format!("absent:{b}:2026-12-22"), "on": false }));
    call(&app, "holiday.save", json!({ "text": "2026-12-22 창립기념일\n모르는 줄" }));
    assert!(ids().is_empty());
    assert_eq!(state(&app)["rows"][0]["sum"]["absent"], 0);
}

// ---------- summing up ----------

fn review(app: &Arc<App>) -> Value {
    assert_eq!(call(app, "review", json!({ "month": "2026-12" })), json!({ "ok": true }));
    until("the review does not end", || state(app)["reviewing"] != "running");
    state(app)
}

#[test]
fn shows_only_numbers_it_was_given() {
    let app = with_sample();
    let ids: Vec<i64> = ["김하늘", "이서준", "박도윤", "최유나"].map(|n| id_of(&app, n)).to_vec();
    let who = ids.clone();
    let answer = move |summary: &str| {
        json!({
            "summary": summary,
            "todos": [{ "text": "퇴근 시각을 물어보세요.", "issues": [format!("no_out:{}:2026-12-24", who[0]), "no_out:99:2026-12-24"] }, { "text": "없는 일이에요.", "issues": ["nothing"] }],
            "messages": [
                { "staff": who[0], "text": "12월 24일 퇴근 시각이 비어 있어요. 몇 시에 나가셨어요?" }, { "staff": who[1], "text": "12월 23일 18시 47분에 나가셨어요?" },
                { "staff": who[2], "text": "12월 28일 기록이 없어요." }, { "staff": who[2], "text": "두 번째" }, { "staff": who[3], "text": "확인할 것이 없는 사람" },
            ],
        })
    };
    let good = answer.clone();
    let asked = model(&app, move |_, _| Ok(good("퇴근 누락이 2건, 승인 대기가 1건 있어요. 박도윤님은 149:46 일했어요.")));
    let r = review(&app)["review"].clone();
    assert_eq!((&r["hidden"], &r["stale"], r["at"].is_i64()), (&json!(false), &json!(false), true));
    assert_eq!(r["todos"], json!([{ "text": "퇴근 시각을 물어보세요.", "issues": [format!("no_out:{}:2026-12-24", ids[0])] }]));
    let said: Vec<(&str, bool)> = list(&r, "messages").iter().map(|m| (m["text"].as_str().unwrap(), m["fixed"].as_bool().unwrap())).collect();
    assert_eq!(said, [("12월 24일 퇴근 시각이 비어 있어요. 몇 시에 나가셨어요?", false), ("12월 23일 퇴근 시각이 비어 있어요. 몇 시에 퇴근했는지 알려 주세요.", true), ("12월 28일 기록이 없어요.", false)]);
    // Neither reasons nor notes are given away.
    let input = lock(&asked)[0]["input"].as_str().unwrap().to_string();
    assert!(!input.contains("이사") && !input.contains("reason") && !input.contains("note"), "{input}");

    let wrong = answer.clone();
    model(&app, move |_, _| Ok(wrong("모두 587시간 일했어요.")));
    let r = review(&app)["review"].clone();
    assert_eq!((&r["hidden"], &r["summary"]), (&json!(true), &json!("")));
    record(&app, ids[0], "2026-12-24", "08:54", "18:20");
    assert_eq!(state(&app)["review"]["stale"], true);

    model(&app, |_, _| Err("no".into()));
    let s = review(&app);
    assert_eq!((&s["reviewing"], s["review"].is_object()), (&json!("failed"), true));
    call(&app, "sample.clear", json!({}));
    let s = call(&app, "state", json!({ "month": "2026-12" }));
    assert_eq!((&s["reviewing"], &s["review"]), (&json!(null), &json!(null)));
}

// ---------- files to take along ----------

fn exported(app: &Arc<App>, what: &str) -> (String, Value) {
    let out = call(app, "export", json!({ "what": what, "month": "2026-12" }));
    let file = out["file"].as_str().unwrap();
    assert!(file.starts_with("tmp/export/") && file.ends_with(".csv"), "{file}");
    (std::fs::read_to_string(app.env().data.join(file)).unwrap(), out["n"].clone())
}

#[test]
fn exports_without_formulas() {
    let app = with_sample();
    let id = person(&app, "=1+1", "2026-01-05");
    call(&app, "record.save", json!({ "staff": id, "day": "2026-12-28", "came": "22:00", "went": "06:00", "note": "@a, \"b\"" }));
    call(&app, "leave.save", json!({ "staff": id, "kind": "other", "label": "+병가", "from": "2027-01-04", "to": "2027-01-04", "reason": "-사유" }));
    let (sums, n) = exported(&app, "sums");
    assert!(sums.starts_with("\u{feff}직원,소정근로일,출근일,근로,연장,지각,") && sums.contains("\r\n김하늘,22,19,145:30,1:55,1,25,0,0,0,1,0\r\n"), "{sums}");
    assert!(sums.contains("\r\n'=1+1,") && n == 6);
    let (records, n) = exported(&app, "records");
    assert!(records.contains("'=1+1,2026-12-28,22:00,06:00,+1일,,7:00,,780,,출근,\"'@a, \"\"b\"\"\"\r\n"), "{records}");
    assert_eq!(n, 93);
    let (leaves, n) = exported(&app, "leaves");
    assert!(leaves.contains("'=1+1,'+병가,2027-01-04,2027-01-04,0,'-사유,대기,\r\n"), "{leaves}");
    assert_eq!(n, 4);
    // What was written can be read again.
    call(&app, "draft.clear", json!({}));
    let rows = paste(&app, &records.lines().take(3).collect::<Vec<_>>().join("\n"));
    assert!(rows.iter().all(|r| r["state"] == "same"), "{rows:?}");
    assert_eq!(fails(&today(), "export", json!({ "what": "records", "month": "2026-12" })), "error.no_export");
}

// ---------- the assistant ----------

/// The tool that has this action.
pub fn holder(args: &Value) -> String {
    let has = |t: &Value| t["inputSchema"]["properties"]["action"]["enum"].as_array().is_some_and(|a| a.contains(&args["action"]));
    contract::list(false).iter().find(|t| has(t)).unwrap_or_else(|| panic!("no tool for {args}"))["name"].as_str().unwrap().into()
}

pub fn edit(app: &Arc<App>, args: Value) -> Value {
    tool(app, &holder(&args), args)
}

pub fn tool(app: &Arc<App>, name: &str, args: Value) -> Value {
    tools::call(app, name, &args, None, false).unwrap_or_else(|e| panic!("{name}: {e:?}"))["result"].clone()
}

pub fn refused(app: &Arc<App>, args: Value) -> String {
    tools::call(app, &holder(&args), &args, None, false).unwrap_err().1
}

pub fn approved(app: &Arc<App>, args: Value) -> (Value, Value) {
    let card = tools::card(app, &holder(&args), &args, "ko").unwrap();
    let out = tools::call(app, &holder(&args), &args, Some(&card["stamp"]), false).unwrap_or_else(|e| panic!("{e:?}"));
    (card, out["result"].clone())
}

#[test]
fn the_assistant_sees_the_same_numbers() {
    let app = with_sample();
    let m = tool(&app, "attendance_leave_month", json!({ "staff": "김하늘" }));
    assert_eq!((&m["month"], &m["sums"][0]["worked"], &m["sums"][0]["overtime"], list(&m, "issues").len()), (&json!("2026-12"), &json!("145:30"), &json!("1:55"), 1));
    let r = tool(&app, "attendance_leave_records", json!({ "staff": "김하늘 대리", "from": "2026-12-24", "to": "2026-12-25" }));
    assert_eq!((&r["days"][0]["state"], &r["days"][1]["holiday"]), (&json!("no_out"), &json!("성탄절")));
    assert_eq!(tool(&app, "attendance_leave_balance", json!({ "staff": "박도윤" }))["balances"][0]["left"], 2.5);
    assert_eq!(tool(&app, "attendance_leave_accrual", json!({ "joined": "2025-09-01", "as_of": "2026-03-02", "basis": "fiscal" }))["granted"], 11.01);
    assert_eq!(list(&tool(&app, "attendance_leave_requests", json!({ "state": "pending" })), "requests").len(), 1);
    assert_eq!(list(&tool(&app, "attendance_leave_setup", json!({})), "staff").len(), 5);
    let long = tools::call(&app, "attendance_leave_records", &json!({ "staff": "김하늘", "from": "2026-01-01", "to": "2026-12-25" }), None, false);
    assert!(long.unwrap_err().1.contains("92"));
}

#[test]
fn the_assistant_fills_only_what_is_empty() {
    let app = with_sample();
    let args = json!({ "action": "put_records", "records": [{ "staff": "김하늘", "day": "2026-12-24", "went": "18:20" }, { "staff": "이서준", "day": "2026-12-28", "went": "20:00" }] });
    let out = edit(&app, args);
    assert_eq!((list(&out, "written").len(), &out["conflicts"][0]["name"], &out["conflicts"][0]["asked"]["went"]), (1, &json!("이서준"), &json!("20:00")));
    assert_eq!(sum(&app, "김하늘").0, "153:56");
    let args = json!({ "action": "replace_records", "records": [{ "staff": "이서준", "day": "2026-12-28", "went": "20:00" }] });
    assert!(refused(&app, args.clone()).contains("approval"));
    let (card, _) = approved(&app, args);
    assert_eq!(card["title"], "출퇴근 기록 바꾸기");
    assert!(card["rows"][1]["value"].as_str().unwrap().contains("→"));
    assert_eq!(cell(&app, "이서준", "2026-12-28")["went"], "20:00");
    assert!(refused(&app, json!({ "action": "put_records", "records": [{ "staff": "김하늘", "day": "2026-12-24", "went": "저녁" }] })).contains("HH:MM"));
    let night = |next: Value| json!({ "action": "replace_records", "records": [{ "staff": "이서준", "day": "2026-12-28", "came": "22:00", "went": "06:00", "next": next }] });
    assert!(refused(&app, night(json!(false))).contains("`next` to true"));
    approved(&app, night(json!(true)));
    assert_eq!(cell(&app, "이서준", "2026-12-28")["next"], true);
}

#[test]
fn a_card_holds_only_for_what_it_showed() {
    let app = with_sample();
    let id = tool(&app, "attendance_leave_requests", json!({ "state": "pending" }))["requests"][0]["id"].clone();
    let args = json!({ "action": "decide_leave", "ids": [id], "decision": "approved" });
    let card = tools::card(&app, &holder(&args), &args, "ko").unwrap();
    assert_eq!((&card["title"], &card["rows"][2]["value"]), (&json!("휴가 승인"), &json!("정민재: 12 → 11")));
    // A day is used meanwhile: the balance on the card is not the one any more.
    edit(&app, json!({ "action": "adjust", "staff": "정민재", "sign": "used", "days": 1 }));
    assert!(tools::call(&app, &holder(&args), &args, Some(&card["stamp"]), false).unwrap_err().1.contains("nothing was done"));
    let (card, out) = approved(&app, args.clone());
    assert_eq!((&card["rows"][2]["value"], &out["done"]), (&json!("정민재: 11 → 10"), &json!([id])));
    assert!(refused(&app, args).contains("not waiting"));

    let staff = json!({ "action": "delete_staff", "staff": "정민재" });
    let card = tools::card(&app, &holder(&staff), &staff, "ko").unwrap();
    assert_eq!([&card["rows"][1]["value"], &card["rows"][2]["value"], &card["rows"][3]["value"]], ["18", "2", "2"]);
    record(&app, id_of(&app, "정민재"), "2026-12-23", "09:00", "18:00");
    assert!(tools::call(&app, &holder(&staff), &staff, Some(&card["stamp"]), false).is_err());
    approved(&app, staff);
    assert_eq!(list(&state(&app), "staff").len(), 4);

    let (card, _) = approved(&app, json!({ "action": "set_settings", "basis": "fiscal", "auto_rest": false }));
    assert_eq!(card["rows"][0], json!({ "label": "연차 발생 기준", "value": "입사일 → 회계연도(1월 1일)" }));
    assert_eq!(card["rows"][1], json!({ "label": "자동 휴게", "value": "켬 → 끔" }));
    approved(&app, json!({ "action": "delete_record", "staff": "김하늘", "day": "2026-12-28" }));
    let correction = tool(&app, "attendance_leave_balance", json!({ "staff": "김하늘" }))["balances"][0]["adjustments"][0]["id"].clone();
    approved(&app, json!({ "action": "delete_adjustment", "id": correction }));
    approved(&app, json!({ "action": "clear_sample" }));
    assert!(list(&state(&app), "staff").is_empty());
}

#[test]
fn the_assistant_is_told_why_not() {
    let app = with_sample();
    let said = refused(&app, json!({ "action": "request_leave", "staff": "박도윤", "kind": "annual", "from": "2026-12-29", "to": "2026-12-31" }));
    assert!(said.contains("0.5 days"), "{said}");
    let out = edit(&app, json!({ "action": "request_leave", "staff": "박도윤", "kind": "annual", "from": "2026-12-30" }));
    assert_eq!((&out["before"], &out["after"]), (&json!(2.5), &json!(1.5)));
    let out = edit(&app, json!({ "action": "change_leave", "id": out["request"]["id"], "kind": "am" }));
    assert_eq!((&out["request"]["kind"], &out["after"]), (&json!("am"), &json!(2)));
    edit(&app, json!({ "action": "save_staff", "name": "김하늘B", "joined": "2026-03-02" }));
    let said = refused(&app, json!({ "action": "delete_staff", "staff": "하늘" }));
    assert!(said.contains("김하늘 (id") && said.contains("김하늘B (id"), "{said}");
    assert!(refused(&app, json!({ "action": "delete_staff", "staff": "없는이" })).contains("There is no"));
    let out = edit(&app, json!({ "action": "save_staff", "staff": "김하늘B", "joined": "2026-10-02" }));
    assert_eq!((&out["days_left_changed"][0]["before"], &out["days_left_changed"][0]["after"]), (&json!(9), &json!(2)));
    let issue = format!("absent:{}:2026-12-28", id_of(&app, "박도윤"));
    edit(&app, json!({ "action": "seen", "issue": issue, "on": true }));
    edit(&app, json!({ "action": "put_holidays", "holidays": [{ "day": "2027-01-01" }] }));
    edit(&app, json!({ "action": "remove_holiday", "day": "2027-01-01" }));
    assert!(refused(&app, json!({ "action": "load_sample" })).contains("staff already"));
}

#[test]
fn the_assistant_waits_for_the_summary() {
    let app = with_sample();
    model(&app, |_, _| Ok(json!({ "summary": "확인할 것이 4건 있어요.", "todos": [], "messages": [] })));
    assert_eq!(tool(&app, "attendance_leave_tidy", json!({}))["summary"], "확인할 것이 4건 있어요.");
    assert_eq!(state(&app)["review"]["summary"], "확인할 것이 4건 있어요.");
    model(&app, |_, _| Err("no".into()));
    assert!(tools::call(&app, "attendance_leave_tidy", &json!({}), None, false).unwrap_err().1.contains("did not answer"));
}

#[test]
fn offers_everything_but_cards_and_the_model_outside_the_app() {
    let app = with_sample();
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    let (inside, outside) = (contract::list(false), contract::list(true));
    assert_eq!((inside.len(), outside.len()), (17, 15));
    assert!(outside.iter().all(|t| t["ask"].is_null()));
    let asking: Vec<&Value> = inside.iter().filter_map(|t| t["ask"].as_array()).flatten().collect();
    assert_eq!(asking, ["replace_records", "delete_record", "decide_leave", "delete_adjustment", "delete_staff", "set_settings", "clear_sample"]);
    assert!(!server.call("attendance_leave_month", &json!({}))["content"][0]["text"].as_str().unwrap().is_empty());
    assert_eq!(server.call("attendance_leave_sample", &json!({ "action": "clear_sample" }))["isError"], true);
    assert_eq!(server.call("attendance_leave_tidy", &json!({}))["isError"], true);
}

// ---------- the frame ----------

#[test]
fn every_text_the_server_writes_is_there() {
    let texts = App::test("en").env().texts;
    let mut keys: Vec<String> = ["sample.names", "sample.text", "sample.used_note", "sample.christmas", "sample.new_year", "sample.family", "sample.checkup", "sample.moving", "card.more", "draft.empty_time"].map(String::from).to_vec();
    keys.extend(["no_in", "no_out", "absent", "leave_work"].map(|k| format!("review.ask_{k}")));
    keys.extend(["replace_records", "delete_record", "approve", "reject", "cancel", "delete_adjustment", "delete_staff", "set_settings", "clear_sample"].map(|k| format!("card.{k}")));
    keys.extend(["out", "off", "off_work", "leave", "leave_work", "working", "no_out", "no_in", "done", "absent", "blank"].map(|k| format!("cell.{k}")));
    for lang in LANGS {
        for key in &keys {
            let text = texts.t(lang, key, &[]);
            assert!(text != *key && !text.contains(", plural"), "{lang}: {key}");
        }
        for (key, n) in [("sample.names", 5), ("date.months", 12), ("date.weekdays", 7)] {
            assert_eq!(texts.t(lang, key, &[]).split('|').count(), n, "{lang}: {key}");
        }
    }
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
