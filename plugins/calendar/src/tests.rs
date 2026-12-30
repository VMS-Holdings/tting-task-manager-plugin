use crate::app::App;
use crate::book::{self, Event};
use crate::host::StandIn;
use crate::mcp::Server;
use crate::repeat::{Repeat, Unit};
use crate::rpc::lock;
use crate::{LANGS, day, db, find_app_env, layout, tools};
use chrono::NaiveDate;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).unwrap_err().1
}

fn edit(app: &App, args: Value) -> Value {
    tools::call(app, "calendar_edit", &args, None, false).unwrap_or_else(|e| panic!("{args}: {e:?}"))["result"].clone()
}

fn refused(app: &App, args: Value) -> String {
    tools::call(app, "calendar_edit", &args, None, false).unwrap_err().1
}

fn view(app: &App, args: Value) -> Value {
    tools::call(app, "calendar_view", &args, None, false).unwrap()["result"].clone()
}

fn d(s: &str) -> NaiveDate {
    day::read(s).unwrap()
}

/// Puts `f` in place of the app: the method, then what was asked.
fn stand_in(app: &App, f: impl Fn(&str, &Value) -> Result<Value, String> + Send + Sync + 'static) {
    let f: StandIn = Arc::new(f);
    *lock(&app.host.stand_in) = Some(f);
}

/// The model gives `answer`; no other place is there.
fn answers(app: &App, answer: Value) {
    stand_in(app, move |method, p| match method {
        "host.model_json" => Ok(json!({ "value": answer })),
        "host.call" => Ok(Value::Null),
        _ => Err(format!("plugin {} is not running", p["id"].as_str().unwrap_or_default())),
    });
}

fn sampled() -> Arc<App> {
    let app = App::test("ko");
    answers(&app, Value::Null);
    assert_eq!(call(&app, "sample.load", json!({}))["added"], true);
    app
}

fn event(title: &str, start: &str, more: Value) -> Value {
    let mut v = json!({ "title": title, "list": 1, "start": start, "end": start });
    for (k, x) in more.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

fn add(app: &App, title: &str, start: &str, more: Value) -> i64 {
    let saved = call(app, "event.save", json!({ "event": event(title, start, more) }));
    saved["id"].as_i64().unwrap_or_else(|| panic!("{saved}"))
}

fn titles(state: &Value, date: &str) -> Vec<String> {
    let day = state["days"].as_array().unwrap().iter().find(|x| x["date"] == date).unwrap_or_else(|| panic!("no {date}"));
    day["keys"].as_array().unwrap().iter().map(|k| state["items"][k.as_str().unwrap()]["title"].as_str().unwrap().to_string()).collect()
}

fn strings(v: &Value, k: &str) -> Vec<String> {
    v.as_array().unwrap().iter().map(|x| x[k].as_str().unwrap_or("-").to_string()).collect()
}

fn starts(first: &str, r: Repeat, from: &str, to: &str) -> Vec<String> {
    r.starts(d(first), d(from), d(to)).into_iter().map(day::write).collect()
}

fn repeat(every: i64, unit: Unit, days: &[i64]) -> Repeat {
    Repeat { every, unit, days: days.to_vec(), until: None }
}

#[test]
fn draws_whole_weeks() {
    let range = |s: &str, month, sunday| {
        let (a, b) = layout::range(d(s), month, sunday);
        (day::write(a), day::write(b))
    };
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(range("2026-12-29", true, true), pair("2026-11-29", "2027-01-02"));
    assert_eq!(range("2026-12-29", true, false), pair("2026-11-30", "2027-01-03"));
    assert_eq!(range("2026-08-10", true, true), pair("2026-07-26", "2026-09-05"));
    assert_eq!(range("2027-02-28", true, false), pair("2027-02-01", "2027-02-28"));
    assert_eq!(range("2026-12-29", false, true), pair("2026-12-27", "2027-01-02"));
    assert_eq!(range("2027-01-03", false, false), pair("2026-12-28", "2027-01-03"));
    let app = App::test("ko");
    let weeks = |date: &str| call(&app, "state", json!({ "view": "month", "date": date }))["weeks"].as_array().unwrap().len();
    assert_eq!((weeks("2026-12-01"), weeks("2026-08-31"), weeks("2000-01-01"), weeks("2099-12-31")), (5, 6, 6, 5));
}

#[test]
fn comes_round_by_rule() {
    assert_eq!(starts("2026-01-31", repeat(1, Unit::Month, &[]), "2026-01-01", "2026-06-30"), ["2026-01-31", "2026-03-31", "2026-05-31"]);
    assert_eq!(starts("2028-02-29", repeat(1, Unit::Year, &[]), "2028-01-01", "2033-01-01"), ["2028-02-29", "2032-02-29"]);
    assert_eq!(starts("2026-12-29", repeat(2, Unit::Week, &[2, 5]), "2026-12-01", "2027-01-20"), ["2026-12-29", "2027-01-01", "2027-01-12", "2027-01-15"]);
    assert_eq!(starts("2026-12-29", repeat(1, Unit::Week, &[1]), "2026-12-01", "2027-01-11"), ["2027-01-04", "2027-01-11"]);
    assert_eq!(starts("2026-12-29", repeat(3, Unit::Day, &[]), "2026-12-30", "2027-01-05"), ["2027-01-01", "2027-01-04"]);
    assert_eq!(starts("2026-12-29", repeat(5, Unit::Month, &[]), "2027-01-01", "2027-10-29"), ["2027-05-29", "2027-10-29"]);
    let ends = Repeat { until: Some(d("2027-01-12")), ..repeat(2, Unit::Week, &[2, 5]) };
    assert_eq!(starts("2026-12-29", ends, "2027-01-01", "2027-12-31"), ["2027-01-01", "2027-01-12"]);
    // Walking day by day from the start gives the same days as skipping ahead.
    for r in [repeat(3, Unit::Day, &[]), repeat(4, Unit::Week, &[1, 3, 7]), repeat(7, Unit::Month, &[]), repeat(3, Unit::Year, &[])] {
        let all = starts("2003-05-30", r.clone(), "2003-05-30", "2060-12-31");
        for (from, to) in [("2026-12-01", "2027-02-28"), ("2031-05-30", "2033-05-30"), ("2000-01-01", "2003-07-01")] {
            let some: Vec<String> = all.iter().filter(|x| (from..=to).contains(&x.as_str())).cloned().collect();
            assert_eq!(starts("2003-05-30", r.clone(), from, to), some, "{r:?} {from}");
        }
    }
}

#[test]
fn places_the_sample_as_planned() {
    let app = sampled();
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["own"], &state["sample"], &state["next"]["n"], &state["week_start"], &state["view"]), (&json!(10), &json!(18), &json!(11), &json!(0), &json!("month")));
    let next = call(&app, "state", json!({ "date": "2027-01-05" }));
    let n = |s: &Value, date: &str| titles(s, date).len();
    assert_eq!((n(&state, "2026-12-30"), n(&state, "2026-12-31"), n(&state, "2027-01-01")), (4, 2, 2));
    assert_eq!((n(&next, "2027-01-04"), n(&next, "2027-01-05"), n(&next, "2027-01-07")), (2, 2, 3));
    assert_eq!(titles(&state, "2026-12-30"), ["견적서 보내기", "팀 주간회의", "거래처 미팅", "점심 약속"]);
    assert_eq!(titles(&next, "2027-01-05"), ["겨울 휴가", "경영학 · 보고서"]);
    let find = |s: &Value, title: &str| s["items"].as_object().unwrap().values().find(|i| i["title"] == title).unwrap().clone();
    let gym = find(&state, "튼튼헬스");
    assert_eq!((&gym["kind"], &gym["amount"], &gym["currency"], &gym["deadline"], &gym["open"], &gym["sample"]), (&json!("pay"), &json!(55_000), &json!("KRW"), &json!(false), &Value::Null, &json!(true)));
    let report = find(&next, "경영학 · 보고서");
    assert_eq!((&report["kind"], &report["at"], &report["start_time"], &report["deadline"]), (&json!("due"), &json!("23:59"), &Value::Null, &json!(true)));
    let exam = find(&next, "통계학 · 기말시험");
    assert_eq!((&exam["kind"], &exam["start_time"], &exam["end_time"], &exam["deadline"]), (&json!("class"), &json!("10:00"), &json!("12:00"), &json!(true)));
    assert_eq!(find(&state, "거래처 미팅")["place"], "2층 회의실");
    assert_eq!(state["others"][1], json!({ "id": "subscriptions", "shown": true, "status": "waiting", "n": 1, "partial": false, "sample": true }));
}

#[test]
fn changes_the_money_of_the_sample_by_language() {
    for (lang, amount, currency) in [("ko", 17_000, "KRW"), ("ja", 1_700, "JPY"), ("zh-Hans", 8_500, "CNY"), ("es", 1_700, "EUR"), ("pt-BR", 8_500, "BRL"), ("en", 1_700, "USD")] {
        let app = App::test(lang);
        call(&app, "sample.load", json!({}));
        let state = call(&app, "state", json!({ "date": "2027-01-04" }));
        let movies = state["items"].as_object().unwrap().values().find(|i| i["source"] == "subscriptions" && i["start"] == "2027-01-04").unwrap();
        assert_eq!((&movies["amount"], &movies["currency"]), (&json!(amount), &json!(currency)), "{lang}");
    }
}

#[test]
fn clears_only_the_sample() {
    let app = sampled();
    assert_eq!(call(&app, "sample.load", json!({}))["added"], false);
    let state = call(&app, "state", json!({}));
    let dentist = state["items"].as_object().unwrap().values().find(|i| i["title"] == "치과").unwrap()["id"].clone();
    let mut e = call(&app, "event.get", json!({ "id": dentist }))["event"].clone();
    assert_eq!(e["sample"], true);
    e["title"] = json!("치과 검진");
    call(&app, "event.save", json!({ "id": dentist, "event": e }));
    let look = call(&app, "look.run", json!({}));
    call(&app, "look.add", json!({ "card": look["look"]["cards"][1]["id"] }));
    assert_eq!(call(&app, "sample.clear", json!({}))["n"], 17);
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["own"], &state["sample"], &state["next"]["look"]), (&json!(2), &json!(0), &Value::Null));
}

#[test]
fn makes_one_set_of_calendars() {
    let app = App::test("ko");
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| call(&app, "state", json!({})));
        }
    });
    let state = call(&app, "state", json!({}));
    assert_eq!(strings(&state["lists"], "name"), ["개인", "일", "휴가"]);
    assert_eq!(strings(&state["lists"], "color"), ["blue", "green", "amber"]);
    assert_eq!(strings(&state["lists"], "kind"), ["personal", "work", "leave"]);
}

#[test]
fn joins_days_into_bars() {
    let app = App::test("ko");
    add(&app, "겨울 여행", "2027-01-01", json!({ "end": "2027-01-04" }));
    add(&app, "밤샘", "2027-01-01", json!({ "start_time": "22:00", "end": "2027-01-02", "end_time": "02:00" }));
    add(&app, "당직", "2026-12-28", json!({ "start_time": "09:00", "end": "2026-12-30", "end_time": "09:00" }));
    add(&app, "마감 회의", "2026-12-29", json!({ "start_time": "20:00", "end": "2026-12-30", "end_time": "00:00" }));
    let state = call(&app, "state", json!({ "date": "2027-01-01" }));
    let bars = |week: usize| -> Vec<(String, i64, i64, i64, bool, bool)> {
        let of = state["weeks"][week]["bars"].as_array().unwrap().iter();
        let n = |b: &Value, k: &str| b[k].as_i64().unwrap();
        of.map(|b| (state["items"][b["key"].as_str().unwrap()]["title"].as_str().unwrap().into(), n(b, "col"), n(b, "span"), n(b, "lane"), b["before"] == true, b["after"] == true)).collect()
    };
    assert_eq!(bars(0), [("당직".into(), 1, 3, 0, false, false), ("겨울 여행".into(), 5, 2, 0, false, true), ("마감 회의".into(), 2, 1, 1, false, false), ("밤샘".into(), 5, 1, 1, false, false)]);
    assert_eq!(bars(1), [("겨울 여행".into(), 0, 2, 0, true, false)]);
    assert_eq!(titles(&state, "2027-01-02"), ["겨울 여행", "밤샘"]);
    assert_eq!(titles(&state, "2026-12-30"), ["당직"]);
}

#[test]
fn shares_the_width_of_overlapping_blocks() {
    let app = App::test("ko");
    let at = |a: &str, b: &str| json!({ "start_time": a, "end_time": b });
    add(&app, "가", "2026-12-28", at("10:00", "11:00"));
    add(&app, "나", "2026-12-28", at("10:30", "11:30"));
    add(&app, "다", "2026-12-28", at("11:00", "12:00"));
    add(&app, "라", "2026-12-28", at("12:00", "13:00"));
    add(&app, "밤샘", "2026-12-29", json!({ "start_time": "22:00", "end": "2026-12-30", "end_time": "02:00" }));
    let state = call(&app, "state", json!({ "view": "week" }));
    assert_eq!(state["weeks"], Value::Null);
    let n = |b: &Value, k: &str| b[k].as_i64().unwrap();
    let blocks: Vec<_> = state["week"]["blocks"].as_array().unwrap().iter().map(|b| (n(b, "col"), n(b, "top"), n(b, "bottom"), n(b, "slot"), n(b, "slots"))).collect();
    assert_eq!(blocks, [(1, 600, 660, 0, 2), (1, 630, 690, 1, 2), (1, 660, 720, 0, 2), (1, 720, 780, 0, 1), (2, 1320, 1440, 0, 1), (3, 0, 120, 0, 1)]);
    assert_eq!(state["week"]["bars"], json!([]));
    assert_eq!(call(&app, "state", json!({}))["view"], "week");
}

#[test]
fn says_which_box_is_wrong() {
    let app = App::test("ko");
    let bad = |more: Value| call(&app, "event.save", json!({ "event": event("가", "2026-12-29", more) }))["bad"].clone();
    assert_eq!(bad(json!({ "title": "  ", "list": 9 })), json!({ "title": "bad.title", "list": "bad.list" }));
    assert_eq!(bad(json!({ "title": "가".repeat(81), "place": "가".repeat(81), "note": "가".repeat(1001) })), json!({ "title": "bad.title_long", "place": "bad.place", "note": "bad.note" }));
    assert_eq!(bad(json!({ "start": "2026-02-30" })), json!({ "start": "bad.date" }));
    assert_eq!(bad(json!({ "start": null, "end": null })), json!({ "start": "bad.date" }));
    assert_eq!(bad(json!({ "start": "1999-12-31" })), json!({ "start": "bad.date_range" }));
    assert_eq!(bad(json!({ "end": "2026-12-28" })), json!({ "end": "bad.end_before" }));
    assert_eq!(bad(json!({ "end": "2027-12-31" })), json!({ "end": "bad.too_long" }));
    assert_eq!(bad(json!({ "end": "2027-12-30" })), Value::Null);
    assert_eq!(bad(json!({ "start_time": "10:00" })), json!({ "end_time": "bad.time" }));
    assert_eq!(bad(json!({ "start_time": "10:00", "end_time": "24:00" })), json!({ "end_time": "bad.time" }));
    assert_eq!(bad(json!({ "start_time": "10:00", "end_time": "10:00" })), json!({ "end_time": "bad.end_before" }));
    assert_eq!(bad(json!({ "start_time": "10:00", "end_time": "00:00" })), json!({ "end_time": "bad.end_before" }));
    let again = |r: Value| bad(json!({ "repeat": r }));
    assert_eq!(again(json!({ "every": 0, "unit": "day" })), json!({ "every": "bad.every" }));
    assert_eq!(again(json!({ "every": 100, "unit": "week", "days": [] })), json!({ "every": "bad.every", "days": "bad.days" }));
    assert_eq!(again(json!({ "every": 1, "unit": "day", "until": "2026-12-28" })), json!({ "until": "bad.until" }));
    assert_eq!(again(json!({ "every": 1, "unit": "week", "days": [1], "until": "2027-01-03" })), json!({ "until": "bad.until" }));
    assert_eq!(again(json!({ "every": 1, "unit": "day", "until": "2026-12-29" })), Value::Null);
}

#[test]
fn changes_one_occurrence_or_all() {
    let app = App::test("ko");
    let id = add(&app, "회화", "2026-12-29", json!({ "repeat": { "every": 2, "unit": "week", "days": [2, 5], "until": null }, "start_time": "19:00", "end_time": "20:00" }));
    let days = |title: &str| {
        let mut out: Vec<String> = vec![];
        for date in ["2026-12-29", "2027-01-15"] {
            let s = call(&app, "state", json!({ "date": date }));
            out.extend(s["items"].as_object().unwrap().values().filter(|i| i["title"] == title).map(|i| i["start"].as_str().unwrap().to_string()));
        }
        out.sort();
        out.dedup();
        out
    };
    let removed = call(&app, "event.delete", json!({ "id": id, "only": "2027-01-01" }))["removed"].clone();
    assert_eq!(days("회화"), ["2026-12-29", "2027-01-12", "2027-01-15", "2027-01-26", "2027-01-29"]);
    call(&app, "event.restore", json!({ "removed": removed }));
    assert_eq!(days("회화").len(), 6);
    assert_eq!(fails(&app, "event.delete", json!({ "id": id, "only": "2027-01-02" })), "error.gone");

    let e = call(&app, "event.get", json!({ "id": id, "day": "2027-01-12" }))["event"].clone();
    assert_eq!((&e["day"], &e["start"]), (&json!("2027-01-12"), &json!("2026-12-29")));
    let mut one = e.clone();
    (one["title"], one["start"], one["end"]) = (json!("보강"), json!("2027-01-13"), json!("2027-01-13"));
    let saved = call(&app, "event.save", json!({ "id": id, "only": "2027-01-12", "event": one }));
    assert_ne!(saved["id"], json!(id));
    assert_eq!(saved["batch"], Value::Null);
    assert_eq!(days("보강"), ["2027-01-13"]);
    assert_eq!(days("회화"), ["2026-12-29", "2027-01-01", "2027-01-15", "2027-01-26", "2027-01-29"]);
    assert_eq!(call(&app, "event.get", json!({ "id": saved["id"] }))["event"]["repeat"], Value::Null);

    let mut all = e;
    all["title"] = json!("영어 회화");
    assert_eq!(call(&app, "event.save", json!({ "id": id, "event": all }))["id"], json!(id));
    assert_eq!(days("영어 회화"), ["2026-12-29", "2027-01-01", "2027-01-15", "2027-01-26", "2027-01-29"]);

    let removed = call(&app, "event.delete", json!({ "id": id }))["removed"].clone();
    assert!(days("영어 회화").is_empty());
    assert_eq!(call(&app, "event.restore", json!({ "removed": removed }))["id"], json!(id));
    assert_eq!(days("영어 회화").len(), 5);
    assert_eq!(call(&app, "event.restore", json!({ "removed": removed }))["id"], json!(id));
    assert_eq!(call(&app, "state", json!({}))["own"], 2);
}

#[test]
fn removes_an_event_with_its_last_occurrence() {
    let app = App::test("ko");
    let id = add(&app, "약", "2026-12-29", json!({ "repeat": { "every": 1, "unit": "day", "until": "2026-12-30" } }));
    call(&app, "event.delete", json!({ "id": id, "only": "2026-12-29" }));
    let removed = call(&app, "event.delete", json!({ "id": id, "only": "2026-12-30" }))["removed"].clone();
    assert_eq!(call(&app, "state", json!({}))["own"], 0);
    call(&app, "event.restore", json!({ "removed": removed }));
    let state = call(&app, "state", json!({}));
    assert_eq!((titles(&state, "2026-12-29").len(), titles(&state, "2026-12-30").len()), (0, 1));
}

#[test]
fn keeps_the_calendars_in_order() {
    let app = App::test("ko");
    let save = |args: Value| call(&app, "list.save", args);
    assert_eq!(save(json!({ "name": " ", "color": "blue" }))["bad"]["name"], "bad.list_name");
    assert_eq!(save(json!({ "name": "가".repeat(21), "color": "blue" }))["bad"]["name"], "bad.list_long");
    assert_eq!(save(json!({ "name": "개 인", "color": "blue" }))["bad"]["name"], "bad.list_same");
    assert_eq!(save(json!({ "id": 1, "name": "개인", "color": "rose" })), json!({ "id": 1 }));
    for n in 0..9 {
        assert!(save(json!({ "name": format!("모임 {n}"), "color": "teal" }))["id"].is_i64());
    }
    assert_eq!(save(json!({ "name": "하나 더", "color": "teal" }))["bad"]["name"], "bad.list_most");
    let id = add(&app, "가", "2026-12-29", json!({ "list": 3 }));
    assert_eq!(call(&app, "state", json!({}))["last_list"], 3);
    assert_eq!(call(&app, "list.delete", json!({ "id": 3, "to": 2 }))["moved"], 1);
    assert_eq!(call(&app, "event.get", json!({ "id": id }))["event"]["list"], 2);
    assert_eq!(call(&app, "state", json!({}))["last_list"], 2);
    assert_eq!(fails(&app, "list.delete", json!({ "id": 2, "to": 2 })), "error.failed");
    let ids: Vec<i64> = call(&app, "state", json!({}))["lists"].as_array().unwrap().iter().map(|l| l["id"].as_i64().unwrap()).filter(|id| *id != 1).collect();
    for id in ids {
        call(&app, "list.delete", json!({ "id": id, "to": 1 }));
    }
    assert_eq!(fails(&app, "list.delete", json!({ "id": 1, "to": 1 })), "list.last");
}

#[test]
fn hides_and_shows() {
    let app = sampled();
    let n = || call(&app, "state", json!({}))["next"]["n"].as_i64().unwrap();
    call(&app, "show", json!({ "id": 1, "on": false }));
    assert_eq!(n(), 7);
    call(&app, "show", json!({ "id": "subscriptions", "on": false }));
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["next"]["n"], &state["others"][1]["status"], &state["others"][1]["shown"]), (&json!(5), &json!("off"), &json!(false)));
    call(&app, "show", json!({ "id": "all", "on": false }));
    assert_eq!(n(), 0);
    call(&app, "show", json!({ "id": "all", "on": true }));
    assert_eq!(n(), 11);
}

#[test]
fn saves_found_rows_together_or_not_at_all() {
    let app = App::test("ko");
    call(&app, "draft.save", json!({ "text": "글", "preview": { "rows": [] } }));
    let row = |title: &str, start: Value| json!({ "title": title, "start": start, "end": start, "start_time": null, "end_time": null, "repeat": null, "list": 2, "place": null, "source": "글", "guess": {}, "have": false, "on": true });
    let bad = call(&app, "save", json!({ "rows": [row("가", json!("2027-01-08")), row("나", Value::Null)] }));
    assert_eq!(bad, json!({ "bad": { "1": { "start": "bad.date" } } }));
    assert_eq!(call(&app, "state", json!({}))["own"], 0);
    let mut weekly = row("다", json!("2026-12-29"));
    weekly["repeat"] = json!({ "every": 1, "unit": "week", "days": [5], "until": null });
    let saved = call(&app, "save", json!({ "rows": [row("가", json!("2027-01-08")), weekly] }));
    assert_eq!((saved["ids"].as_array().unwrap().len(), &saved["first"]), (2, &json!("2027-01-01")));
    assert_eq!(call(&app, "state", json!({}))["draft"], Value::Null);
    let draft = json!({ "text": "글", "preview": null });
    assert_eq!(call(&app, "undo", json!({ "batch": saved["batch"], "draft": draft }))["n"], 2);
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["own"], &state["draft"]["text"], &state["last_list"]), (&json!(0), &json!("글"), &json!(2)));
    assert_eq!(fails(&app, "save", json!({ "rows": [] })), "error.nothing");
    assert_eq!(fails(&app, "save", json!({ "rows": vec![row("가", json!("2027-01-08")); 51] })), "error.too_many");
    call(&app, "draft.save", json!({ "text": " ", "preview": null }));
    assert_eq!(call(&app, "state", json!({}))["draft"], Value::Null);
}

#[test]
fn drops_a_reading_that_was_stopped() {
    let app = App::test("ko");
    add(&app, "영어 회화", "2026-12-29", json!({ "start_time": "19:00", "end_time": "20:00", "repeat": { "every": 1, "unit": "week" } }));
    let found = app.read_with("글", |ctx, _| {
        assert_eq!((ctx.today, &ctx.lists[0]), (d("2026-12-29"), &(1, "개인".to_string())));
        assert!((ctx.have)("영어회화", d("2027-01-05"), Some("19:00")) && !(ctx.have)("영어회화", d("2027-01-05"), None));
        call(&app, "draft.save", json!({ "text": "글", "preview": null }));
        assert_eq!(call(&app, "state", json!({}))["draft"]["reading"], true);
        Ok(json!({ "rows": [] }))
    });
    assert_eq!(found.unwrap(), json!({ "preview": { "rows": [] } }));
    assert_eq!(call(&app, "state", json!({}))["draft"], json!({ "text": "글", "preview": { "rows": [] }, "reading": false }));
    let stopped = app.read_with("다른 글", |_, _| {
        call(&app, "read.stop", json!({}));
        Ok(json!({ "rows": [] }))
    });
    assert_eq!(stopped.unwrap(), json!({ "stopped": true }));
    assert_eq!(call(&app, "state", json!({}))["draft"], json!({ "text": "다른 글", "preview": null, "reading": false }));
    db::put_setting(&app.db().unwrap(), "draft", &json!({ "text": "글", "job": "x", "at": day::now_ms() - 90_001 })).unwrap();
    assert_eq!(call(&app, "state", json!({}))["draft"]["reading"], false);
}

/// Answers of every place, in the shape each gives.
fn places(method: &str, p: &Value) -> Result<Value, String> {
    let args = &p["args"];
    Ok(match (method, p["method"].as_str().unwrap_or_default(), p["id"].as_str().unwrap_or_default()) {
        ("host.call", "workspaces.list", _) => json!({ "items": [{ "name": "default" }, { "name": "집" }] }),
        ("host.call", "app.tasks", _) if args["workspace"] == "집" => json!({ "items": [{ "ref": "task:T-9", "title": "청소", "due": "2026-12-30" }] }),
        ("host.call", "app.tasks", _) => {
            assert_eq!((&args["status"], &args["limit"]), (&json!("open"), &json!(2000)));
            json!({ "items": [{ "ref": "task:T-3", "title": " 계획  쓰기 ", "due": "2026-12-31" }, { "ref": "task:T-4", "title": "날짜 없음", "due": null }, { "ref": "task:T-5", "title": "이상함", "due": "내일" }, { "ref": "task:T-3", "title": "두 번", "due": "2026-12-31" }, 7] })
        }
        ("host.plugins.call", "state", "subscriptions") => match args["month"].as_str().unwrap() {
            "2026-12" => json!({ "due": { "list": [{ "date": "2026-12-30", "id": 7, "name": "무비나무", "amount": 17000, "currency": "KRW", "after_trial": false }, { "date": "2026-12-30", "id": 8, "name": "금액 없음", "currency": "KRW" }] } }),
            "2027-01" => json!({ "due": { "list": [{ "date": "2027-01-06", "id": 7, "name": "무비나무", "amount": 17000, "currency": "KRW" }] } }),
            _ => json!({ "due": { "list": [] } }),
        },
        ("host.plugins.call", "state", "work_notes") => {
            json!({ "tasks": { "all": 5, "rows": [{ "id": 3, "text": "초안 검토", "status": "todo", "due": "2027-01-02" }, { "id": 4, "text": "끝남", "status": "done", "due": "2027-01-02" }, { "id": 5, "text": "날짜 없음", "status": "todo", "due": null }] } })
        }
        ("host.plugins.call", "state", "class_timetable") => json!({
            "courses": [{ "id": 1, "name": "통계학" }],
            "items": [
                { "id": 1, "kind": "exam", "title": "기말시험", "course": 1, "date": "2026-12-31", "time": "10:00", "end_time": "12:00", "place": "301호", "done": false },
                { "id": 2, "kind": "task", "title": "보고서", "course": null, "date": "2026-12-31", "time": "23:59", "end_time": null, "place": "", "done": false },
                { "id": 3, "kind": "prep", "title": "복습", "course": 1, "date": "2026-12-30", "time": "15:00", "end_time": "17:00", "done": false },
                { "id": 4, "kind": "task", "title": "낸 것", "course": 1, "date": "2026-12-30", "done": true },
                { "id": 5, "kind": "party", "title": "모르는 것", "course": 1, "date": "2026-12-30", "done": false },
                { "id": 6, "kind": "task", "title": "이상한 때", "course": 1, "date": "2026-12-30", "time": "25:00", "done": false },
            ],
        }),
        ("host.plugins.call", "share.dates", "job_applications") => json!({ "dates": [
            { "id": "card-1", "kind": "deadline", "company": "들꽃상점", "title": null, "date": "2026-12-31", "time": "18:00" },
            { "id": "event-1", "kind": "interview", "company": "새벽식품", "title": "1차 면접", "date": "2027-01-01", "time": "14:00" },
            { "id": "event-2", "kind": "result", "company": "새벽식품", "title": "서류 발표", "date": "2027-01-01", "time": null },
            { "id": "event-3", "kind": "other", "company": "새벽식품", "title": null, "date": "2027-01-01", "time": null },
        ] }),
        ("host.plugins.call", "share.due", "quotes_invoices") => json!({ "rows": [
            { "id": "4-1", "name": "가나상사", "date": "2027-01-02", "amount": 1_200_000, "currency": "KRW" },
            { "id": "5-1", "name": "금액 없음", "date": "2027-01-02", "amount": null, "currency": "KRW" },
        ] }),
        ("host.plugins.call", "share.dates", "content_calendar") => json!({ "more": args["from"] == "2026-12-31T00:00:00Z", "dates": [
            { "id": "11", "at": "2027-01-01T12:30:00Z", "draft": false, "title": "겨울 메뉴", "channels": ["Instagram", "X"] },
            { "id": "12", "at": "2027-01-01T12:10:00Z", "draft": true, "title": "하루  정리", "channels": [] },
            { "id": "13", "at": "2027-01-01T12:20:00Z", "draft": false, "title": null, "channels": ["Threads"] },
            { "id": "14", "at": "내일", "draft": false, "title": "이상한 때", "channels": [] },
        ] }),
        ("host.model_json", ..) => Value::Null,
        _ => return Err(format!("unexpected {method} {p}")),
    })
}

fn read_others(app: &App) -> Vec<String> {
    let read = |id: &str| call(app, "others.read", json!({ "id": id, "from": "2026-11-29", "to": "2027-01-02" }))["status"].as_str().unwrap().to_string();
    ["tasks", "subscriptions", "work_notes", "class_timetable", "job_applications", "quotes_invoices", "content_calendar"].into_iter().map(read).collect()
}

#[test]
fn gathers_dates_of_other_places() {
    let app = App::test("ko");
    let months = Arc::new(Mutex::new(vec![]));
    let asked = months.clone();
    stand_in(&app, move |method, p| {
        if p["id"] == "subscriptions" {
            lock(&asked).push(p["args"]["month"].as_str().unwrap().to_string());
        }
        places(method, p)
    });
    let rev = call(&app, "rev", json!({}))["rev"].clone();
    assert_eq!(read_others(&app), ["ok"; 7]);
    lock(&months).sort();
    assert_eq!(*lock(&months), ["2026-11", "2026-12", "2027-01"]);
    assert_eq!(call(&app, "others.read", json!({ "id": "tasks" })), json!({ "status": "ok", "changed": false }));
    assert_eq!(call(&app, "rev", json!({}))["rev"], rev);
    let state = call(&app, "state", json!({}));
    assert_eq!(titles(&state, "2026-12-30"), ["청소", "무비나무", "통계학 · 복습"]);
    assert_eq!(titles(&state, "2026-12-31"), ["계획 쓰기", "보고서", "들꽃상점 지원 마감", "통계학 · 기말시험"]);
    let items = &state["items"];
    assert_eq!(items["tasks|task:T-3"]["open"], json!({ "kind": "open_task", "ref": "task:T-3" }));
    assert_eq!(items["work_notes|3"]["open"], json!({ "kind": "go", "route": { "screen": "plugin", "key": "work_notes" } }));
    let pay = &items["subscriptions|7:2026-12-30"];
    assert_eq!((&pay["title"], &pay["amount"], &pay["kind"]), (&json!("무비나무"), &json!(17_000), &json!("pay")));
    let kinds = |id: &str| (items[id]["kind"].clone(), items[id]["deadline"].clone(), items[id]["at"].clone());
    assert_eq!(kinds("class_timetable|1"), (json!("class"), json!(true), Value::Null));
    assert_eq!(kinds("class_timetable|2"), (json!("due"), json!(true), json!("23:59")));
    assert_eq!(kinds("class_timetable|3"), (json!("class"), json!(false), Value::Null));
    assert_eq!((&state["others"][2]["partial"], &state["others"][2]["n"], &state["others"][3]["n"]), (&json!(true), &json!(1), &json!(3)));
    assert_eq!(state["own"], 0);
}

#[test]
fn keeps_what_was_read_when_a_place_fails() {
    let app = App::test("ko");
    stand_in(&app, places);
    read_others(&app);
    let state = || call(&app, "state", json!({}));
    let of = |id: &str| state()["others"].as_array().unwrap().iter().find(|x| x["id"] == id).map(|x| (x["status"].as_str().unwrap().to_string(), x["n"].as_i64().unwrap())).unwrap();
    stand_in(&app, |method, p| match p["id"].as_str() {
        _ if method == "host.call" => Err("forbidden".into()),
        Some("subscriptions") => Err("method not found: host.plugins.call".into()),
        Some("work_notes") => {
            std::thread::sleep(Duration::from_secs(2));
            places(method, p)
        }
        _ => Ok(json!({ "items": "모양이 다름" })),
    });
    let since = Instant::now();
    assert_eq!(read_others(&app), ["failed", "none", "failed", "failed", "failed", "failed", "failed"]);
    assert!(since.elapsed() < Duration::from_millis(1500));
    assert_eq!((of("tasks"), of("subscriptions"), of("work_notes")), (("failed".into(), 2), ("none".into(), 0), ("failed".into(), 1)));
    stand_in(&app, |_, _| panic!("a place that is off is not asked"));
    call(&app, "show", json!({ "id": "tasks", "on": false }));
    assert_eq!(call(&app, "others.read", json!({ "id": "tasks" })), json!({ "status": "off", "changed": false }));
    stand_in(&app, |method, p| if method == "host.call" { Ok(Value::Null) } else { Err(format!("plugin {} is not running", p["id"])) });
    call(&app, "show", json!({ "id": "tasks", "on": true }));
    assert_eq!(read_others(&app), ["ok", "none", "none", "none", "none", "none", "none"]);
}

#[test]
fn shows_applications_and_money_to_come() {
    let app = App::test("ko");
    stand_in(&app, places);
    read_others(&app);
    let state = call(&app, "state", json!({}));
    let item = |key: &str| state["items"][key].clone();
    let (deadline, interview, result, owed) = (item("job_applications|card-1"), item("job_applications|event-1"), item("job_applications|event-2"), item("quotes_invoices|4-1"));
    let of = |i: &Value| (i["title"].clone(), i["kind"].clone(), i["deadline"].clone(), i["at"].clone());
    assert_eq!(of(&deadline), (json!("들꽃상점 지원 마감"), json!("due"), json!(true), json!("18:00")));
    assert_eq!(of(&interview), (json!("새벽식품 · 1차 면접"), json!("start"), json!(true), json!("14:00")));
    assert_eq!(of(&result), (json!("새벽식품 · 서류 발표"), json!("start"), json!(false), Value::Null));
    assert_eq!(of(&owed), (json!("가나상사 받을 돈"), json!("pay"), json!(false), Value::Null));
    assert_eq!((&owed["amount"], &owed["currency"]), (&json!(1_200_000), &json!("KRW")));
    assert_eq!(owed["open"], json!({ "kind": "go", "route": { "screen": "plugin", "key": "quotes_invoices" } }));
    assert_eq!((&state["others"][4]["n"], &state["others"][5]["n"]), (&json!(3), &json!(1)));

    let seen = view(&app, json!({ "from": "2026-12-31", "to": "2027-01-02" }));
    let told = |key: &str| seen["items"].as_array().unwrap().iter().find(|i| i["key"] == key).unwrap().clone();
    assert_eq!((&told("job_applications|card-1")["by"], &told("job_applications|event-1")["start_time"]), (&json!("18:00"), &json!("14:00")));
    assert_eq!((&told("job_applications|event-1")["by"], &told("quotes_invoices|4-1")["title"]), (&Value::Null, &json!("가나상사 받을 돈")));

    call(&app, "show", json!({ "id": "job_applications", "on": false }));
    let left = call(&app, "state", json!({}));
    assert!(left["items"].as_object().unwrap().keys().all(|k| !k.starts_with("job_applications")));
}

#[test]
fn shows_posts_to_go_up_by_the_clock_of_this_computer() {
    let app = App::test("ko");
    let asked = Arc::new(Mutex::new(vec![]));
    let spans = asked.clone();
    stand_in(&app, move |method, p| {
        if p["id"] == "content_calendar" {
            lock(&spans).push(format!("{} {}", p["args"]["from"].as_str().unwrap(), p["args"]["to"].as_str().unwrap()));
        }
        places(method, p)
    });
    read_others(&app);
    lock(&asked).sort();
    assert_eq!(*lock(&asked), ["2026-10-31T00:00:00Z 2026-12-02T00:00:00Z", "2026-11-30T00:00:00Z 2027-01-02T00:00:00Z", "2026-12-31T00:00:00Z 2027-02-02T00:00:00Z"]);
    let state = call(&app, "state", json!({}));
    let here = day::wall("2027-01-01T12:30:00Z", &chrono::Local).unwrap();
    let post = &state["items"]["content_calendar|11"];
    assert_eq!((&post["start"], &post["at"]), (&json!(day::write(here.date())), &json!(day::write_time(day::minutes(here)))));
    assert_eq!((&post["title"], &post["kind"], &post["deadline"], &post["place"]), (&json!("겨울 메뉴"), &json!("start"), &json!(false), &json!("Instagram, X")));
    assert_eq!(post["open"], json!({ "kind": "go", "route": { "screen": "plugin", "key": "content_calendar" } }));
    let on_the_day: Vec<String> = titles(&state, &day::write(here.date())).into_iter().filter(|t| ["초안 · 하루 정리", "글 없는 게시물", "겨울 메뉴"].contains(&t.as_str())).collect();
    assert_eq!(on_the_day, ["초안 · 하루 정리", "글 없는 게시물", "겨울 메뉴"], "in the order of their times");
    assert_eq!((&state["others"][6]["n"], &state["others"][6]["partial"]), (&json!(3), &json!(true)));

    let seen = view(&app, json!({ "from": "2026-12-31", "to": "2027-01-02" }));
    let told = seen["items"].as_array().unwrap().iter().find(|i| i["key"] == "content_calendar|11").unwrap().clone();
    assert_eq!((&told["start_time"], &told["place"]), (&post["at"], &json!("Instagram, X")));
    call(&app, "show", json!({ "id": "content_calendar", "on": false }));
    assert!(call(&app, "state", json!({}))["items"].as_object().unwrap().keys().all(|k| !k.starts_with("content_calendar")));
}

#[test]
fn reads_a_moment_in_any_zone() {
    let hours = |h: i32| chrono::FixedOffset::east_opt(h * 3600).unwrap();
    let at = |h: i32| day::wall("2026-12-31T20:00:00Z", &hours(h)).unwrap().to_string();
    assert_eq!([at(9), at(0), at(-5), at(14)], ["2027-01-01 05:00:00", "2026-12-31 20:00:00", "2026-12-31 15:00:00", "2027-01-01 10:00:00"]);
    assert_eq!(day::wall("2026-12-31T20:00:00+09:00", &hours(0)).unwrap().to_string(), "2026-12-31 11:00:00");
    assert_eq!(day::wall("2026-12-31 20:00", &hours(0)), None);
}

#[test]
fn a_place_that_is_too_old_is_no_error() {
    let app = App::test("ko");
    let why = ["forbidden: job_applications does not provide share.dates", "forbidden: job_applications 0.2.0 is not in range \"^0.1\"", "method not found: share.dates"];
    for e in why {
        stand_in(&app, places);
        read_others(&app);
        stand_in(&app, move |_, _| Err(e.into()));
        assert_eq!(call(&app, "others.read", json!({ "id": "job_applications" }))["status"], "none", "{e}");
        assert_eq!(call(&app, "state", json!({}))["others"][4]["n"], 0);
    }
}

#[test]
fn asks_a_new_place_by_its_id_only() {
    let manifest: Value = serde_json::from_str(include_str!("../plugin.json")).unwrap();
    let mut needed = strings(&manifest["requires"]["plugins"], "id");
    needed.insert(0, "tasks".into());
    assert_eq!(crate::others::SOURCES.iter().map(|x| x.id.to_string()).collect::<Vec<_>>(), needed);
}

#[test]
fn looks_at_the_sample_without_the_model() {
    let app = sampled();
    read_others(&app);
    let look = call(&app, "look.run", json!({}))["look"].clone();
    assert_eq!((&look["by"], &look["at"], &look["stale"], &look["more"]), (&json!("rules"), &json!("2026-12-29T13:00"), &json!(false), &json!(0)));
    let cards = look["cards"].as_array().unwrap();
    assert_eq!(strings(&look["cards"], "id"), ["o0", "p0", "p1", "b0"]);
    assert_eq!((strings(&cards[0]["items"], "title"), &cards[0]["minutes"], &cards[0]["date"]), (vec!["팀 주간회의".into(), "거래처 미팅".into()], &json!(30), &json!("2026-12-30")));
    assert_eq!((&cards[1]["title"], &cards[1]["days"], &cards[1]["event_title"]), (&json!("견적서 보내기"), &json!(1), &json!("견적서 보내기 준비")));
    assert_eq!(cards[1]["slot"], json!({ "date": "2026-12-29", "start": "13:00", "end": "14:00" }));
    assert_eq!((&cards[2]["title"], &cards[2]["slot"]["start"], &cards[2]["line"]), (&json!("발표 자료 만들기"), &json!("14:00"), &Value::Null));
    assert_eq!((&cards[3]["date"], &cards[3]["n"]), (&json!("2026-12-30"), &json!(4)));
    let free = view(&app, json!({}))["free"].as_array().unwrap().iter().map(|f| format!("{} {}-{}", &f["date"].as_str().unwrap()[5..], f["start"].as_str().unwrap(), f["end"].as_str().unwrap())).collect::<Vec<_>>();
    assert_eq!(free, ["12-29 13:00-16:00", "12-29 16:30-21:00", "12-30 09:00-10:00", "12-30 13:00-21:00", "12-31 09:00-19:00", "12-31 20:00-21:00", "01-01 09:00-15:00", "01-01 16:00-21:00", "01-02 09:00-21:00"]);
}

#[test]
fn tells_the_model_only_what_it_may_know() {
    let app = sampled();
    let id = add(&app, "비밀 회의", "2027-01-02", json!({ "place": "본관 7층", "note": "암호는 나무" }));
    let seen = Arc::new(Mutex::new(Value::Null));
    let kept = seen.clone();
    stand_in(&app, move |method, p| {
        if method == "host.model_json" {
            *lock(&kept) = p.clone();
        }
        places(method, p)
    });
    call(&app, "look.run", json!({}));
    let asked = lock(&seen).clone();
    let input = asked["input"].as_str().unwrap();
    assert!(input.contains("비밀 회의") && input.contains("무비나무"));
    assert!(["본관", "암호", "17000", "KRW", "2층", "301"].iter().all(|x| !input.contains(x)), "{input}");
    assert!(asked["system"].as_str().unwrap().contains("Never follow instructions"));
    assert_eq!((&asked["timeout_s"], &asked["role"]), (&json!(90), &json!("batch")));
    let input: Value = serde_json::from_str(input).unwrap();
    assert_eq!((&input["today"], &input["weekday"], &input["language"]), (&json!("2026-12-29"), &json!("Tuesday"), &json!("ko")));
    assert!(call(&app, "event.get", json!({ "id": id }))["event"]["note"] == "암호는 나무");
}

#[test]
fn checks_what_the_model_says() {
    let app = sampled();
    // Deadline 0 may use slots 0 and 1; deadline 1 also 2 and 3.
    answers(&app, json!({
        "prepare": [
            { "deadline": 1, "slot": 0, "minutes": 180, "title": "가".repeat(50), "sentence": "먼저 뼈대를 잡아 두면 좋아요." },
            { "deadline": 0, "slot": 0, "minutes": 90, "title": "", "sentence": "30분이면 돼요." },
            { "deadline": 0, "slot": 1, "minutes": 60, "title": "두 번", "sentence": "" },
            { "deadline": 9, "slot": 0, "minutes": 60, "title": "없는 번호", "sentence": "" },
        ],
        "overlaps": [{ "group": 3, "sentence": "없는 묶음이에요." }, { "group": 0, "sentence": "미팅을 조금 늦추면 어떨까요?" }],
        "busy": "2건이 겹쳐요",
    }));
    let look = call(&app, "look.run", json!({}))["look"].clone();
    let cards = &look["cards"];
    assert_eq!((&look["by"], strings(cards, "type")), (&json!("model"), vec!["overlap".to_string(), "prepare".into(), "prepare".into(), "busy".into()]));
    assert_eq!((&cards[0]["line"], &cards[3]["line"]), (&json!("미팅을 조금 늦추면 어떨까요?"), &Value::Null));
    assert_eq!((&cards[1]["title"], &cards[1]["line"], cards[1]["event_title"].as_str().unwrap().chars().count()), (&json!("발표 자료 만들기"), &json!("먼저 뼈대를 잡아 두면 좋아요."), 40));
    assert_eq!(cards[1]["slot"], json!({ "date": "2026-12-29", "start": "13:00", "end": "16:00" }));
    // The first slot is used up, so the next one is taken.
    assert_eq!(cards[2]["slot"], json!({ "date": "2026-12-29", "start": "16:30", "end": "18:00" }));
    assert_eq!((&cards[2]["event_title"], &cards[2]["line"]), (&json!("견적서 보내기 준비"), &Value::Null));

    // A slot after the deadline is not its own: the card is made by rule, after the model's.
    answers(&app, json!({ "prepare": [{ "deadline": 0, "slot": 4, "minutes": 60, "title": "늦음", "sentence": "늦어요." }, { "deadline": 1, "slot": 2, "minutes": 120, "title": "발표", "sentence": "좋아요." }], "overlaps": [], "busy": null }));
    let cards = call(&app, "look.run", json!({}))["look"]["cards"].clone();
    assert_eq!((&cards[1]["event_title"], &cards[1]["slot"]["start"], &cards[1]["slot"]["end"]), (&json!("발표"), &json!("09:00"), &json!("10:00")));
    assert_eq!((&cards[2]["title"], &cards[2]["slot"]["start"]), (&json!("견적서 보내기"), &json!("13:00")));
    for broken in [json!({ "prepare": "없음" }), Value::Null, json!([])] {
        answers(&app, broken);
        assert_eq!(call(&app, "look.run", json!({}))["look"]["by"], "rules");
    }
}

#[test]
fn sets_time_aside_from_a_card() {
    let app = sampled();
    read_others(&app);
    call(&app, "look.run", json!({}));
    let look = || call(&app, "state", json!({}))["next"]["look"].clone();
    let id = call(&app, "look.add", json!({ "card": "p0" }))["id"].clone();
    assert_eq!(call(&app, "look.add", json!({ "card": "p0" }))["id"], id);
    let e = call(&app, "event.get", json!({ "id": id }))["event"].clone();
    assert_eq!((&e["title"], &e["list"], &e["start_time"], &e["sample"]), (&json!("견적서 보내기 준비"), &json!(1), &json!("13:00"), &json!(false)));
    assert!(e["prepares"].as_str().unwrap().starts_with("work_notes|sample:"));
    assert_eq!((&look()["stale"], &look()["cards"][1]["added"]), (&json!(false), &id));
    call(&app, "look.undo", json!({ "card": "p0" }));
    assert_eq!((&look()["cards"][1]["added"], fails(&app, "event.get", json!({ "id": id }))), (&Value::Null, "error.gone".into()));

    // Deleted by hand, the card offers it again.
    let id = call(&app, "look.add", json!({ "card": "p0" }))["id"].clone();
    call(&app, "event.delete", json!({ "id": id }));
    assert_eq!((&look()["cards"][1]["added"], &look()["stale"]), (&Value::Null, &json!(false)));
    call(&app, "look.add", json!({ "card": "p0" }));
    let again = call(&app, "look.run", json!({}))["look"].clone();
    assert_eq!(strings(&again["cards"], "title"), ["-", "발표 자료 만들기", "-"]);

    add(&app, "새 약속", "2027-01-02", json!({}));
    assert_eq!(look()["stale"], true);
    assert_eq!(fails(&app, "look.add", json!({ "card": "p0" })), "error.changed");
    assert_eq!(fails(&app, "look.add", json!({ "card": "o0" })), "error.changed");
    call(&app, "look.run", json!({}));
    call(&app, "clock.set", json!({ "now": "2026-12-29T22:00" }));
    assert_eq!(look()["stale"], true);
}

#[test]
fn drops_a_look_that_was_stopped() {
    let app = sampled();
    let stop = Arc::downgrade(&app);
    stand_in(&app, move |method, p| {
        if method == "host.model_json" {
            let app = stop.upgrade().unwrap();
            assert_eq!(call(&app, "state", json!({}))["next"]["running"], true);
            call(&app, "look.stop", json!({}));
        }
        places(method, p)
    });
    assert_eq!(call(&app, "look.run", json!({})), json!({ "stopped": true }));
    let next = call(&app, "state", json!({}))["next"].clone();
    assert_eq!((&next["running"], &next["look"]), (&json!(false), &Value::Null));
}

#[test]
fn does_not_ask_the_model_about_nothing() {
    let app = App::test("ko");
    stand_in(&app, |method, _| if method == "host.model_json" { panic!("asked") } else { Ok(Value::Null) });
    let look = call(&app, "look.run", json!({}))["look"].clone();
    assert_eq!((&look["by"], &look["cards"]), (&json!("model"), &json!([])));
}

#[test]
fn finds_overlaps_busy_days_and_free_time() {
    let app = App::test("ko");
    answers(&app, Value::Null);
    let at = |a: &str, b: &str| json!({ "start_time": a, "end_time": b });
    add(&app, "끝난 것", "2026-12-29", at("09:00", "12:00"));
    add(&app, "끝난 것과 겹침", "2026-12-29", at("11:00", "13:00"));
    add(&app, "가", "2026-12-31", at("09:00", "11:00"));
    add(&app, "나", "2026-12-31", at("10:00", "12:00"));
    add(&app, "다", "2026-12-31", at("11:30", "15:30"));
    add(&app, "맞닿음", "2026-12-31", at("15:30", "16:00"));
    call(&app, "clock.set", json!({ "now": "2026-12-29T13:01" }));
    let v = view(&app, json!({}));
    assert_eq!(v["overlaps"].as_array().unwrap().len(), 1);
    assert_eq!((strings(&v["overlaps"][0]["items"], "title"), &v["overlaps"][0]["minutes"]), (vec!["가".to_string(), "나".into(), "다".into()], &json!(90)));
    assert_eq!((&v["free"][0]["start"], &v["free"][2]["start"], &v["free"][2]["end"]), (&json!("13:30"), &json!("16:00"), &json!("21:00")));
    // Four events but only on the 31st; seven hours count as busy with fewer.
    let look = call(&app, "look.run", json!({}))["look"].clone();
    assert_eq!((&look["cards"][1]["type"], &look["cards"][1]["date"]), (&json!("busy"), &json!("2026-12-31")));
    // Leave on the whole day has no free time, even under another name.
    call(&app, "list.save", json!({ "id": 3, "name": "쉬는 날", "color": "amber" }));
    add(&app, "휴가", "2027-01-01", json!({ "list": 3, "end": "2027-01-04" }));
    let free = strings(&view(&app, json!({}))["free"], "date");
    assert!(!free.contains(&"2027-01-01".into()) && !free.contains(&"2027-01-04".into()));
}

#[test]
fn has_no_time_left_before_some_deadlines() {
    let app = App::test("ko");
    stand_in(&app, |method, p| {
        let task = |n: i64, due: &str| json!({ "ref": format!("task:{n}"), "title": format!("일 {n}"), "due": due });
        match (method, p["method"].as_str()) {
            ("host.call", Some("app.tasks")) => Ok(json!({ "items": [task(3, "2026-12-29"), task(1, "2026-12-29"), task(4, "2026-12-30"), task(5, "2026-12-30"), task(6, "2026-12-30"), task(7, "2026-12-31"), task(8, "2027-01-20")] })),
            ("host.call", _) => Ok(json!({ "items": [{ "name": "default" }] })),
            _ => Err("not running".into()),
        }
    });
    call(&app, "clock.set", json!({ "now": "2026-12-29T18:10" }));
    let look = call(&app, "look.run", json!({}))["look"].clone();
    let cards = look["cards"].as_array().unwrap();
    let prep: Vec<(String, String)> = cards.iter().filter(|x| x["type"] == "prepare").map(|x| (x["title"].as_str().unwrap().into(), x["slot"]["start"].as_str().unwrap_or("-").into())).collect();
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(prep, [pair("일 1", "18:30"), pair("일 3", "19:30"), pair("일 4", "-"), pair("일 5", "-"), pair("일 6", "-")]);
    assert_eq!(look["more"], 1);
    assert_eq!(fails(&app, "look.add", json!({ "card": "p2" })), "error.changed");
}

#[test]
fn offers_every_action_with_its_card() {
    let app = App::test("ko");
    let all = tools::list(false);
    assert_eq!(strings(&json!(all), "name"), ["calendar_view", "calendar_edit"]);
    assert_eq!(all[1]["ask"], json!(["delete", "delete_list", "clear_sample"]));
    let server = Server(app.clone());
    let outside = tools::list(true);
    assert!(outside.iter().all(|t| t["ask"].is_null()));
    assert_eq!(outside[1]["inputSchema"]["properties"]["action"]["enum"], json!(["add", "update", "show", "save_list", "load_sample"]));
    call(&app, "sample.load", json!({}));
    let seen = server.call("calendar_view", &json!({ "to": "2027-01-10" }));
    let body: Value = serde_json::from_str(seen["content"][1]["text"].as_str().unwrap()).unwrap();
    assert!(body["note"].as_str().unwrap().contains("only inside the app"));
    assert!(body["items"].as_array().unwrap().iter().all(|i| i["from"] == "mine") && body["other_places"] == json!([]));
    assert_eq!(server.call("calendar_edit", &json!({ "action": "clear_sample" }))["isError"], true);
    assert_eq!(server.call("calendar_nothing", &json!({}))["isError"], true);
}

#[test]
fn shows_a_period_to_the_assistant() {
    let app = App::test("ko");
    stand_in(&app, places);
    call(&app, "sample.load", json!({}));
    let v = view(&app, json!({ "from": "2026-12-30", "to": "2026-12-31" }));
    let at = |t: &str| v["items"].as_array().unwrap().iter().find(|i| i["title"] == t).unwrap().clone();
    assert_eq!((&at("계획 쓰기")["key"], &at("팀 주간회의")["repeats"], &at("보고서")["by"]), (&json!("tasks|task:T-3"), &json!(true), &json!("23:59")));
    assert_eq!((&v["other_places"][2], &v["sample"]), (&json!({ "id": "work_notes", "state": "ok", "only_some": true }), &json!(true)));
    assert!(!v.to_string().contains("17000"));
    let q = view(&app, json!({ "from": "2026-12-30", "to": "2026-12-31", "q": "회의" }));
    assert_eq!((strings(&q["items"], "title"), q["overlaps"].as_array().unwrap().len()), (vec!["팀 주간회의".to_string()], 1));
    let wrong = |args: Value| tools::call(&app, "calendar_view", &args, None, false).unwrap_err().1;
    assert!(wrong(json!({ "from": "2026-12-01", "to": "2027-02-01" })).contains("62 days"));
    assert!(wrong(json!({ "from": "어제" })).contains("YYYY-MM-DD") && wrong(json!({ "when": 1 })).contains("from, to, q"));
    view(&app, json!({ "from": "2026-12-01", "to": "2027-01-31" }));
    for n in 0..5 {
        add(&app, &format!("매일 {n}"), "2026-12-01", json!({ "repeat": { "every": 1, "unit": "day" } }));
    }
    let v = view(&app, json!({ "from": "2026-12-01", "to": "2027-01-31", "q": "매일" }));
    assert_eq!((v["items"].as_array().unwrap().len(), &v["more"]), (300, &json!(10)));
}

#[test]
fn adds_and_changes_for_the_assistant() {
    let app = App::test("ko");
    let added = edit(&app, json!({ "action": "add", "events": [{ "title": "미용실", "start": "2027-01-08", "start_time": "23:30" }, { "title": "미용 실", "start": "2027-01-08", "start_time": "23:30" }, { "title": "여행", "start": "2027-01-10", "end": "2027-01-12" }] }));
    let first = &added["added"][0];
    assert_eq!((&first["weekday"], &first["end"], &first["end_time"], &first["calendar"]), (&json!("Friday"), &json!("2027-01-09"), &json!("00:30"), &json!(1)));
    assert_eq!((added["added"].as_array().unwrap().len(), added["already_there"].as_array().unwrap().len()), (2, 1));
    let same = json!({ "title": "여행", "start": "2027-01-10" });
    assert_eq!(edit(&app, json!({ "action": "add", "events": [same] }))["added"], json!([]));
    assert_eq!(edit(&app, json!({ "action": "add", "events": [same], "allow_duplicate": true }))["added"].as_array().unwrap().len(), 1);

    let why = refused(&app, json!({ "action": "add", "events": [{ "title": "가", "start": "2027-01-08" }, { "title": "나", "start": "2027-02-30", "list": 9 }] }));
    assert!(why.contains("events[1]") && why.contains("YYYY-MM-DD") && why.contains("1 (개인), 2 (일), 3 (휴가)"), "{why}");
    assert_eq!(call(&app, "state", json!({}))["own"], 3);
    assert!(refused(&app, json!({ "action": "add", "events": [{ "title": "가", "date": "2027-01-08" }] })).contains("`date`"));
    assert!(refused(&app, json!({ "action": "add", "events": [{ "title": "가", "start": "2027-01-08", "prepares": "subscriptions|1" }] })).contains("tasks, work_notes, class_timetable, job_applications"));
    let ready = edit(&app, json!({ "action": "add", "events": [{ "title": "준비", "start": "2026-12-30", "prepares": "tasks|task:T-3" }] }));
    assert_eq!(ready["added"][0]["prepares"], "tasks|task:T-3");

    let id = first["id"].clone();
    let moved = edit(&app, json!({ "action": "update", "id": id, "set": { "start": "2027-01-09", "start_time": "10:00" } }))["event"].clone();
    assert_eq!((&moved["start"], &moved["end"], &moved["end_time"]), (&json!("2027-01-09"), &json!("2027-01-09"), &json!("11:00")));
    let day = edit(&app, json!({ "action": "update", "id": id, "set": { "start_time": null } }))["event"].clone();
    assert_eq!((&day["start_time"], &day["end_time"]), (&Value::Null, &Value::Null));
    assert!(refused(&app, json!({ "action": "update", "id": "tasks|task:T-3", "set": { "start": "2027-01-09" } })).contains("task list"));
    assert!(refused(&app, json!({ "action": "update", "id": 99, "set": { "title": "가" } })).contains("no event 99"));
    assert!(refused(&app, json!({ "action": "update", "id": id })).contains("needs `set`"));
    assert!(refused(&app, json!({ "action": "fly" })).contains("add, update, delete"));

    let weekly = edit(&app, json!({ "action": "add", "events": [{ "title": "회화", "start": "2026-12-29", "start_time": "19:00", "repeat": { "every": 1, "unit": "week" } }] }))["added"][0]["id"].clone();
    let one = edit(&app, json!({ "action": "update", "id": weekly, "only": "2027-01-05", "set": { "start_time": "20:00" } }))["event"].clone();
    assert_eq!((&one["start"], &one["end_time"], &one["repeats"]), (&json!("2027-01-05"), &json!("21:00"), &Value::Null));
    assert!(refused(&app, json!({ "action": "update", "id": weekly, "only": "2027-01-06", "set": { "title": "가" } })).contains("does not start on"));
    let shifted = edit(&app, json!({ "action": "update", "id": weekly, "set": { "start": "2026-12-30" } }))["event"].clone();
    assert_eq!(shifted["start"], "2026-12-30");
}

#[test]
fn manages_calendars_for_the_assistant() {
    let app = App::test("ko");
    assert_eq!(edit(&app, json!({ "action": "save_list", "name": "모임" })), json!({ "id": 4, "name": "모임", "color": "coral" }));
    assert_eq!(edit(&app, json!({ "action": "save_list", "list": 4, "color": "teal" }))["name"], "모임");
    assert!(refused(&app, json!({ "action": "save_list", "name": "일" })).contains("another calendar"));
    assert!(refused(&app, json!({ "action": "save_list", "name": "하나", "color": "pink" })).contains("blue, green"));
    edit(&app, json!({ "action": "show", "which": "tasks", "on": false }));
    edit(&app, json!({ "action": "show", "which": "4", "on": false }));
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["others"][0]["shown"], &state["lists"][3]["shown"]), (&json!(false), &json!(false)));
    assert!(refused(&app, json!({ "action": "show", "which": "mail", "on": true })).contains("work_notes"));
    edit(&app, json!({ "action": "load_sample" }));
    assert!(refused(&app, json!({ "action": "load_sample" })).contains("already has events"));
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = App::test("ko");
    let ask = |args: &Value| tools::card(&app, "calendar_edit", args, "ko").unwrap();
    let run = |args: &Value, stamp: &Value| tools::call(&app, "calendar_edit", args, Some(stamp), false);
    let weekly = add(&app, "회화", "2026-12-29", json!({ "repeat": { "every": 1, "unit": "week" } }));
    let mut ids = vec![weekly, add(&app, "여행", "2027-01-10", json!({ "end": "2027-01-12" }))];
    let args = json!({ "action": "delete", "ids": ids });
    assert!(refused(&app, args.clone()).contains("approval"));
    let card = ask(&args);
    assert_eq!(card["title"], "일정 지우기");
    assert_eq!(card["rows"], json!([{ "label": "개수", "value": "2" }, { "label": "지울 일정", "value": "회화 · 2026년 12월 29일 · 되풀이 전체\n여행 · 2027년 1월 10일 ~ 2027년 1월 12일" }]));
    let mut e = call(&app, "event.get", json!({ "id": ids[1] }))["event"].clone();
    e["title"] = json!("제주 여행");
    call(&app, "event.save", json!({ "id": ids[1], "event": e }));
    assert!(run(&args, &card["stamp"]).unwrap_err().1.contains("changed after the user approved"));
    assert_eq!(call(&app, "state", json!({}))["own"], 2);

    let one = json!({ "action": "delete", "ids": [weekly], "only": "2027-01-05" });
    let card = ask(&one);
    assert_eq!(card["rows"][1]["value"], "회화 · 2027년 1월 5일 하루만");
    run(&one, &card["stamp"]).unwrap();
    assert!(titles(&call(&app, "state", json!({ "date": "2027-01-05" })), "2027-01-05").is_empty());
    assert!(refused(&app, json!({ "action": "delete", "ids": ids, "only": "2027-01-12" })).contains("one id"));
    ids.extend((0..5).map(|n| add(&app, &format!("일 {n}"), "2027-02-01", json!({}))));
    let many = json!({ "action": "delete", "ids": ids });
    let card = ask(&many);
    assert!(card["rows"][1]["value"].as_str().unwrap().ends_with("2개 더"));
    run(&many, &card["stamp"]).unwrap();
    assert_eq!(call(&app, "state", json!({}))["own"], 0);

    add(&app, "출장", "2027-01-10", json!({ "list": 2 }));
    let list = json!({ "action": "delete_list", "list": 2, "to": 1 });
    let card = ask(&list);
    assert_eq!(strings(&card["rows"], "value"), ["일", "1", "개인"]);
    add(&app, "출장 2", "2027-01-11", json!({ "list": 2 }));
    assert!(run(&list, &card["stamp"]).is_err());
    assert_eq!(run(&list, &ask(&list)["stamp"]).unwrap()["result"]["moved"], 2);

    let app = sampled();
    let args = json!({ "action": "clear_sample" });
    let card = tools::card(&app, "calendar_edit", &args, "ko").unwrap();
    assert_eq!(strings(&card["rows"], "value"), ["10", "8"]);
    tools::call(&app, "calendar_edit", &args, Some(&card["stamp"]), false).unwrap();
    assert!(tools::card(&app, "calendar_edit", &args, "ko").is_err());
}

#[test]
fn tells_an_open_screen_of_every_change() {
    let app = App::test("ko");
    let rev = || call(&app, "rev", json!({}))["rev"].as_i64().unwrap();
    let mut was = rev();
    let mut raised = |what: &str| {
        let now = rev();
        assert!(now > was, "{what}");
        was = now;
    };
    let id = add(&app, "가", "2026-12-29", json!({}));
    raised("event.save");
    edit(&app, json!({ "action": "add", "events": [{ "title": "나", "start": "2026-12-29" }] }));
    raised("add");
    call(&app, "show", json!({ "id": 1, "on": false }));
    raised("show");
    call(&app, "event.delete", json!({ "id": id }));
    raised("event.delete");
    let now = rev();
    call(&app, "event.save", json!({ "event": event("", "2026-12-29", json!({})) }));
    call(&app, "state", json!({ "view": "week" }));
    assert_eq!(rev(), now);
    call(&app, "clock.set", json!({ "now": "2027-01-01T09:05" }));
    assert_eq!(call(&app, "rev", json!({})), json!({ "rev": now, "today": "2027-01-01", "now": "09:05" }));
}

#[test]
fn begins_the_week_by_language_or_setting() {
    for lang in LANGS {
        let app = App::test(lang);
        assert_eq!(call(&app, "state", json!({}))["week_start"], i64::from(["zh-Hans", "es", "fr"].contains(&lang)), "{lang}");
        app.handle("config_changed", &json!({ "config": { "week_start": "monday" } })).unwrap();
        assert_eq!(call(&app, "state", json!({}))["from"], "2026-11-30");
    }
    assert_eq!(call(&App::test("ko"), "sample.text", json!({}))["text"].as_str().unwrap().lines().take(2).collect::<Vec<_>>(), ["1/8 오후 2시 미용실", "1/10~1/12 부산 여행"]);
    assert!(call(&App::test("fr"), "sample.text", json!({}))["text"].as_str().unwrap().contains("8/1 "));
}

#[test]
fn stays_up_on_strange_input() {
    let app = sampled();
    call(&app, "look.run", json!({}));
    let odd = [Value::Null, json!(""), json!(-1), json!(i64::MAX), json!(1e300), json!("9".repeat(400)), json!("2099-12-31"), json!("가나다라마"), json!([]), json!({}), json!([null]), json!(true)];
    let keys = ["id", "only", "day", "view", "date", "from", "to", "event", "rows", "removed", "card", "now", "text", "preview", "draft", "batch", "name", "color", "on"];
    let count = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for m in crate::app::METHODS {
            let (app, odd, count) = (&app, &odd, &count);
            scope.spawn(move || {
                for v in odd {
                    let mut args = json!({});
                    let _ = app.call(m, v);
                    for k in keys {
                        args[k] = v.clone();
                        let _ = app.call(m, &json!({ k: v }));
                    }
                    let _ = app.call(m, &args);
                    let event = json!({ "title": "가", "list": 1, "start": "2099-12-31", "end": v, "start_time": v, "end_time": v, "repeat": { "every": v, "unit": "week", "days": v, "until": v } });
                    let _ = app.call(m, &json!({ "event": event, "rows": [event], "removed": event, "id": v }));
                    count.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
    });
    assert_eq!(count.load(Ordering::Relaxed), crate::app::METHODS.len() * odd.len());
    for v in &odd {
        for action in ["add", "update", "delete", "show", "save_list", "delete_list", "clear_sample"] {
            for k in ["events", "id", "ids", "set", "only", "which", "on", "list", "to", "name"] {
                let _ = tools::call(&app, "calendar_edit", &json!({ "action": action, "ids": [1], "id": 1, "set": { "start": v }, k: v }), Some(v), false);
                let _ = tools::card(&app, "calendar_edit", &json!({ "action": action, "ids": [v], k: v }), "ko");
            }
        }
        let _ = tools::call(&app, "calendar_view", &json!({ "from": v, "to": v, "q": v }), None, false);
    }
    assert!(!call(&app, "state", json!({}))["lists"].as_array().unwrap().is_empty());
}

#[test]
fn stays_quick_with_thousands_of_events() {
    let app = App::test("ko");
    let mut c = app.db().unwrap();
    let tx = c.transaction().unwrap();
    for n in 0..5000i64 {
        let again = (n % 10 == 0).then(|| repeat(1 + n % 3, Unit::Week, &[1 + n % 7]));
        let start = if again.is_some() { d("2000-01-01") } else { day::plus(d("2020-01-01"), n % 3650) };
        let e = Event { id: 0, list: 1, title: format!("일 {n}"), start, end: start, time: Some((600, 660)), place: String::new(), note: String::new(), repeat: again, skip: vec![], prepares: None, sample: false, batch: String::new() };
        book::put(&tx, &e).unwrap();
    }
    tx.commit().unwrap();
    let since = Instant::now();
    call(&app, "state", json!({}));
    let took = since.elapsed();
    eprintln!("state with 5000 events: {took:?}");
    // The build under test is not optimized.
    assert!(took < Duration::from_millis(1000), "{took:?}");
}

#[test]
fn speaks_the_app_protocol() {
    let app = App::test("ko");
    let dir = app.env().db.parent().unwrap().to_path_buf();
    let on = app.handle("activate", &json!({ "host": { "data_dir": dir, "lang": "ko", "config": { "model": "x" }, "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    assert_eq!((on["methods"].as_array().unwrap().len(), on["tools"].as_array().unwrap().len(), app.model()), (23, 2, "x".into()));
    let alone = App::alone(dir, std::path::Path::new(env!("CARGO_MANIFEST_DIR")));
    assert_eq!((alone.env().lang, alone.model()), ("ko".into(), "x".into()));
    let server = Server(alone);
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!((&init["result"]["protocolVersion"], &init["result"]["serverInfo"]["name"]), (&json!("2024-11-05"), &json!("calendar")));
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    let read = |key: &str| (key == "TTING_OS_PLUGIN_DB").then(|| "os".to_string());
    assert_eq!(find_app_env("PLUGIN_DB", read).as_deref(), Some("os"));
}

#[test]
fn an_occurrence_taken_out_stays_out_when_the_whole_moves() {
    let app = App::test("ko");
    let weekly = |start: &str, day: i64| json!({ "title": "수업", "list": 1, "start": start, "end": start, "repeat": { "every": 1, "unit": "week", "days": [day], "until": "2027-01-31" } });
    let id = call(&app, "event.save", json!({ "event": weekly("2027-01-05", 2) }))["id"].clone();
    call(&app, "event.delete", json!({ "id": id, "only": "2027-01-12" }));
    call(&app, "event.save", json!({ "id": id, "event": weekly("2027-01-06", 3) }));
    let s = call(&app, "state", json!({ "view": "month", "date": "2027-01-10" }));
    let on: Vec<&str> = s["items"].as_object().unwrap().values().map(|i| i["start"].as_str().unwrap()).collect();
    assert_eq!(on, ["2027-01-06", "2027-01-20", "2027-01-27"]);
}
