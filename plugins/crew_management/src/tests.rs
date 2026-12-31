use crate::app::App;
use crate::book::Book;
use crate::dates::{self, Of};
use crate::mcp::Server;
use crate::rpc::{Fault, lock};
use crate::rules::{self, Day, Paper, day, iso, plus};
use crate::{LANGS, find_app_env, tools};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

const TODAY: &str = "2026-07-07";
/// Month ends, both sides of leap days, and the turn of the year.
const DAYS: [&str; 14] = [
    "2026-07-07",
    "2026-01-31",
    "2026-02-28",
    "2026-03-31",
    "2026-08-31",
    "2026-12-31",
    "2027-01-01",
    "2027-01-31",
    "2028-01-31",
    "2028-02-28",
    "2028-02-29",
    "2028-03-01",
    "2029-02-28",
    "2027-11-30",
];

fn d(text: &str) -> Day {
    day(text).unwrap_or_else(|| panic!("{text}"))
}

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fault(app: &App, method: &str, args: Value) -> String {
    match app.call(method, &args) {
        Err(Fault(_, m)) => m,
        Ok(v) => panic!("{method} worked: {v}"),
    }
}

fn saved(app: &App, method: &str, args: Value) -> Value {
    let out = call(app, method, args);
    assert_eq!(out["ok"], true, "{method}: {out}");
    out
}

fn tool(app: &App, name: &str, args: Value) -> Value {
    tools::call(app, name, &args, None, false).unwrap_or_else(|e| panic!("{name}: {e:?}"))["result"].clone()
}

fn tool_fault(app: &App, name: &str, args: Value) -> String {
    tools::call(app, name, &args, None, false).expect_err(name).1
}

fn rows<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().unwrap_or_else(|| panic!("{k} in {v}"))
}

/// What the model was given.
fn given(p: &Value) -> Value {
    p["input"].as_str().map_or_else(|| p["input"].clone(), |t| serde_json::from_str(t).unwrap())
}

/// Puts `answer` in place of the app's model, and keeps what it was asked.
fn answers(app: &App, answer: impl Fn(&Value) -> Value + Send + Sync + 'static) -> Arc<Mutex<Vec<Value>>> {
    let asked: Arc<Mutex<Vec<Value>>> = Arc::default();
    let kept = asked.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        lock(&kept).push(p.clone());
        Ok(json!({ "value": answer(p) }))
    }));
    asked
}

fn at(day: &str) -> Arc<App> {
    let app = App::test("ko");
    app.at(day);
    app
}

fn sampled(day: &str) -> Arc<App> {
    let app = at(day);
    assert_eq!(saved(&app, "sample.load", json!({}))["people"], 42);
    app
}

fn ship(app: &App, name: &str) -> i64 {
    saved(app, "vessel.save", json!({ "name": name }))["id"].as_i64().unwrap()
}

fn type_id(app: &App, key: &str) -> i64 {
    rows(&call(app, "state", json!({})), "types").iter().find(|t| t["key"] == key).unwrap()["id"].as_i64().unwrap()
}

/// A person with every needed paper until 2030.
fn person(app: &App, name: &str, rank: &str) -> i64 {
    let id = saved(app, "person.save", json!({ "name": name, "rank": rank }))["id"].as_i64().unwrap();
    for key in ["license", "passport", "seaman_book", "medical"] {
        cert(app, id, key, "2025-01-01", "2030-01-01");
    }
    id
}

fn cert(app: &App, person: i64, key: &str, issued: &str, expires: &str) -> i64 {
    saved(app, "cert.save", json!({ "person_id": person, "type_id": type_id(app, key), "issued": issued, "expires": expires }))["id"]
        .as_i64()
        .unwrap()
}

fn aboard(app: &App, person: i64, vessel: i64, rank: &str, seat: i64, on: &str, due: Option<&str>) -> i64 {
    saved(app, "stint.add", json!({ "person_id": person, "vessel_id": vessel, "rank": rank, "seat": seat, "on": on, "due": due, "force": true }))["id"].as_i64().unwrap()
}

fn next(app: &App, prev: i64, person: i64, on: &str, due: Option<&str>) -> i64 {
    saved(app, "next.set", json!({ "stint_id": prev, "person_id": person, "on": on, "due": due, "force": true }))["id"].as_i64().unwrap()
}

fn stint(app: &App, id: i64) -> Value {
    call(app, "stint", json!({ "id": id }))
}

// ---------- the rules ----------
#[test]
fn rule_1_days_left() {
    let left = |e: &str| rules::left(Some(d(e)), d(TODAY));
    assert_eq!([left("2026-07-10"), left("2026-07-31"), left("2026-07-07"), left("2026-07-01")], [Some(3), Some(24), Some(0), Some(-6)]);
    assert_eq!(rules::left(None, d(TODAY)), None);
}

#[test]
fn rule_2_within_months() {
    for (from, n, last) in [
        ("2026-07-07", 1, "2026-08-07"),
        ("2026-07-07", 2, "2026-09-07"),
        ("2027-01-31", 1, "2027-02-28"),
        ("2028-01-31", 1, "2028-02-29"),
        ("2026-12-31", 2, "2027-02-28"),
    ] {
        assert!(rules::within(Some(d(last)), d(from), n), "{from}");
        assert!(!rules::within(Some(plus(d(last), 1)), d(from), n), "{from}");
    }
    assert!(rules::within(Some(d("2020-01-01")), d(TODAY), 1));
    assert!(!rules::within(None, d(TODAY), 1));
}

#[test]
fn rule_3_fills_a_term() {
    for (from, n, last) in
        [("2025-07-11", 12, "2026-07-10"), ("2026-05-11", 11, "2027-04-10"), ("2026-08-31", 6, "2027-02-27"), ("2028-02-29", 12, "2029-02-27")]
    {
        assert_eq!(iso(rules::fill(d(from), n)), last);
    }
}

#[test]
fn rules_4_5_6_the_length_of_a_stay_and_of_a_gap() {
    assert_eq!(rules::days_aboard(d("2025-10-28"), d(TODAY)), 253);
    assert_eq!(rules::days_aboard(d(TODAY), d(TODAY)), 1);
    let (a, b, c) = (Some(d("2026-06-22")), Some(d("2026-06-25")), Some(d("2026-06-01")));
    assert_eq!(
        [rules::end(None, None, b), rules::end(None, a, b), rules::end(c, a, b), rules::end(None, a, None), rules::end(None, None, None)],
        [b, a, c, a, None]
    );
    assert_eq!(rules::between(d("2026-06-22"), d("2026-06-25")), 3);
    assert_eq!(rules::between(d("2025-09-29"), d("2026-05-12")), 225);
    assert_eq!(rules::between(d("2026-12-30"), d("2027-01-02")), 3);
}

#[test]
fn rule_7_a_paper_against_a_stay() {
    let paper = |e: &str| rules::paper(Some(d(e)), d("2026-06-25"), d("2026-12-24"));
    assert!(paper("2026-09-01") == Paper::During && paper("2026-06-25") == Paper::During);
    assert!(paper("2026-12-24") == Paper::Ok && paper("2026-06-24") == Paper::Before);
    assert!(rules::paper(None, d("2026-06-25"), d("2026-12-24")) == Paper::Ok, "a paper without a last day");
}

#[test]
fn rule_9_groups_changes() {
    let days = |t: &[&str]| t.iter().map(|t| d(t)).collect::<Vec<_>>();
    assert_eq!(
        rules::grouped(&days(&["2026-07-03", "2026-07-10", "2026-07-16", "2026-07-30"]), 0, d("2026-07-01")),
        days(&["2026-07-03", "2026-07-03", "2026-07-03", "2026-07-30"])
    );
    assert_eq!(
        rules::grouped(&days(&["2026-07-22", "2026-06-25", "2026-07-21"]), 1, d(TODAY)),
        days(&["2026-07-22", "2026-07-07", "2026-07-07", "2026-07-07"])
    );
    assert_eq!(rules::grouped(&[], 2, d(TODAY)), days(&["2026-07-14", "2026-07-14"]));
}

#[test]
fn rule_10_what_to_do() {
    let act = |status, e, end: Option<&str>| rules::act(status, d(e), end.map(d), d(TODAY));
    assert_eq!(act("aboard", "2026-07-20", Some("2026-08-10")), "renew_aboard");
    assert_eq!(act("aboard", "2026-08-10", Some("2026-08-10")), "renew_after");
    assert_eq!(act("aboard", "2026-07-20", None), "set_due");
    assert_eq!(act("aboard", "2026-07-01", None), "renew_aboard");
    assert_eq!([act("planned", "2026-07-20", None), act("idle", "2026-07-20", None)], ["renew_before", "renew"]);
}

#[test]
fn rule_11_the_bars() {
    assert_eq!(rules::years(2026), (d("2025-01-01"), 730));
    assert_eq!(rules::years(2028).1, 731);
    // 1.788 px a day: 536 px from the left and 429 px wide.
    let (left, days) = rules::cut(rules::years(2026), d("2025-10-28"), Some(d("2026-06-25"))).unwrap();
    assert_eq!((left, days), (300, 240));
    let px = (976.0 / 546.0 * 1000.0_f64).round() / 1000.0;
    assert_eq!(((left as f64 * px).round(), (days as f64 * px).round()), (536.0, 429.0));
    assert_eq!(rules::cut(rules::years(2026), d("2020-01-01"), Some(d("2025-01-11"))), Some((0, 10)));
    assert_eq!(rules::cut(rules::years(2026), d("2020-01-01"), Some(d("2024-01-11"))), None);
    assert_eq!(rules::cut(rules::years(2026), d("2026-12-01"), None), Some((699, 31)));
}

#[test]
fn reads_days_as_people_write_them() {
    let one = |t: &str, of, lang| dates::one(t, of, lang, d(TODAY)).map(|f| (f.day.map(iso).unwrap_or_default(), f.sure));
    for t in ["2026-07-10", "2026.7.10", "2026년 7월 10일", "10 JUL 2026", "260710"] {
        assert_eq!(one(t, Of::Expires, "ko"), Some(("2026-07-10".into(), true)), "{t}");
    }
    assert_eq!(one("03/04/2026", Of::Expires, "en"), Some(("2026-03-04".into(), false)));
    assert_eq!(one("03/04/2026", Of::Expires, "ko"), Some(("2026-04-03".into(), false)));
    assert_eq!(one("25/12/2026", Of::Expires, "en"), Some(("2026-12-25".into(), true)));
    assert_eq!(one("800102", Of::Born, "ko"), Some(("1980-01-02".into(), true)));
    assert_eq!(one("2026-02-30", Of::Expires, "ko"), Some((String::new(), false)));
    assert_eq!(one("7월 10일", Of::Expires, "ko"), Some(("2026-07-10".into(), false)));
    assert_eq!(one("7월 7일", Of::Expires, "ko"), Some(("2026-07-07".into(), false)));
    assert_eq!(one("7월 6일", Of::Expires, "ko"), Some(("2027-07-06".into(), false)));
    assert_eq!(one("7월 10일", Of::Issued, "ko"), Some(("2025-07-10".into(), false)));
    assert_eq!(one("7월 7일", Of::Issued, "ko"), Some(("2026-07-07".into(), false)));
    assert_eq!(one(" - ", Of::Expires, "ko"), None);
    assert_eq!(["11개월 계약", "1년간 유효", "2 years"].map(|t| dates::term(t, d(TODAY))), [Some(11), Some(12), Some(24)]);
}

// ---------- what is stopped and what is said ----------
#[test]
fn stops_what_cannot_be() {
    let app = at(TODAY);
    let v = ship(&app, "A");
    assert_eq!(call(&app, "vessel.save", json!({ "name": " a " }))["errors"]["name"]["key"], "bad.same_name");
    assert_eq!(call(&app, "person.save", json!({ "rank": "ab" }))["errors"]["name"]["key"], "bad.name");
    assert_eq!(call(&app, "person.save", json!({ "name": "가" }))["errors"]["rank"]["key"], "bad.required");
    let (p, q) = (person(&app, "가", "master"), person(&app, "나", "master"));
    let of = |key: &str, issued: Value, expires: Value| {
        call(&app, "cert.save", json!({ "person_id": p, "type_id": type_id(&app, key), "issued": issued, "expires": expires }))
    };
    assert_eq!(of("safety", json!("2026-02-01"), json!("2026-01-31"))["errors"]["expires"]["key"], "bad.before_issued");
    assert_eq!(of("contract", json!("2026-02-01"), Value::Null)["errors"]["expires"]["key"], "bad.required");
    let add = |p: i64, on: &str, due: Option<&str>| {
        call(&app, "stint.add", json!({ "person_id": p, "vessel_id": v, "rank": "master", "seat": 1, "on": on, "due": due, "force": true }))
    };
    assert_eq!(add(p, "2026-07-08", None)["errors"]["on"]["key"], "bad.future");
    assert_eq!(add(p, "2026-07-01", Some("2026-06-01"))["errors"]["due"]["key"], "bad.before_on");
    let a = aboard(&app, p, v, "master", 1, "2026-03-01", Some("2026-08-01"));
    assert_eq!(add(q, "2026-07-01", None)["errors"]["seat"]["key"], "bad.overlap_seat");
    assert_eq!(fault(&app, "person.delete", json!({ "id": p })), "bad.person_used");
    assert_eq!(fault(&app, "vessel.delete", json!({ "id": v })), "bad.vessel_used");
    assert_eq!(call(&app, "vessel.save", json!({ "id": v, "seats": { "master": 0 } }))["errors"]["master"]["key"], "bad.seat_used");
    let tomorrow = call(&app, "stint.off", json!({ "id": a, "date": "2026-07-08" }));
    assert_eq!(tomorrow["errors"]["date"]["key"], "bad.future");
    assert_eq!(fault(&app, "type.delete", json!({ "id": type_id(&app, "passport") })), "bad.type_used");
}

#[test]
fn touching_days_are_no_overlap() {
    let app = at(TODAY);
    let (v, w) = (ship(&app, "A"), ship(&app, "B"));
    let (p, q) = (person(&app, "가", "master"), person(&app, "나", "master"));
    let a = aboard(&app, p, v, "master", 1, "2026-03-01", Some("2026-08-01"));
    next(&app, a, q, "2026-08-01", Some("2026-12-01"));
    // The one who leaves on the 1st boards the other ship the same day, not a day before.
    let other = |on: &str| call(&app, "next.set", json!({ "vessel_id": w, "rank": "master", "seat": 1, "person_id": p, "on": on, "force": true }));
    assert_eq!(other("2026-07-31")["errors"]["person_id"]["key"], "bad.overlap_person");
    assert_eq!(other("2026-08-01")["ok"], true);
}

#[test]
fn warns_and_saves_when_told_to() {
    let app = at(TODAY);
    let v = ship(&app, "A");
    let (p, q) = (person(&app, "가", "master"), person(&app, "나", "officer1"));
    cert(&app, q, "contract", "2026-07-01", "2027-06-30");
    cert(&app, q, "alcohol", "2026-01-01", "2026-09-01");
    let a = aboard(&app, p, v, "master", 1, "2026-03-01", None);
    let ask = json!({ "stint_id": a, "person_id": q, "on": "2026-08-01", "due": null });
    let out = call(&app, "next.set", ask.clone());
    let keys: Vec<&str> = rows(&out, "warnings").iter().filter_map(|w| w["key"].as_str()).collect();
    assert_eq!(keys, ["warn.rank", "warn.during"]);
    let mut sure = ask;
    sure["force"] = json!(true);
    let n = saved(&app, "next.set", sure)["id"].as_i64().unwrap();
    assert_eq!(stint(&app, a)["due"], "2026-08-01", "the one before leaves that day");
    assert_eq!(stint(&app, n)["check"]["level"], "warn");
}

#[test]
fn the_day_to_leave_and_the_next_one() {
    let app = at(TODAY);
    let v = ship(&app, "A");
    let (p, q) = (person(&app, "가", "master"), person(&app, "나", "master"));
    let a = aboard(&app, p, v, "master", 1, "2026-03-01", Some("2026-07-20"));
    let out = saved(&app, "next.set", json!({ "stint_id": a, "person_id": q, "on": "2026-07-23", "force": true }));
    assert_eq!((&out["gap"], &stint(&app, a)["due"]), (&json!(3), &json!("2026-07-20")));
    let later = call(&app, "due.set", json!({ "id": a, "due": "2026-08-01" }));
    assert_eq!(later["ask"], json!({ "kind": "move_next", "next_on": "2026-07-23" }));
    saved(&app, "due.set", json!({ "id": a, "due": "2026-08-01", "move_next": true }));
    assert_eq!(stint(&app, out["id"].as_i64().unwrap())["on"], "2026-08-01");
    saved(&app, "next.clear", json!({ "id": out["id"] }));
    assert_eq!(stint(&app, a)["due"], "2026-08-01", "stays when the plan goes");
}

// ---------- two at once, and taking back ----------
#[test]
fn an_old_rev_is_not_saved_over() {
    let app = at(TODAY);
    let p = person(&app, "가", "master");
    let rev = call(&app, "person", json!({ "id": p }))["rev"].clone();
    saved(&app, "person.save", json!({ "id": p, "rev": rev, "agency": "다른 곳" }));
    let out = call(&app, "person.save", json!({ "id": p, "rev": rev, "note": "내 글" }));
    assert_eq!((&out["ok"], &out["conflict"]["gone"], &out["conflict"]["fields"]), (&json!(false), &json!(false), &json!(["agency"])));
    // Only what was sent is saved, so the other change stays.
    saved(&app, "person.save", json!({ "id": p, "rev": out["conflict"]["now"]["rev"], "note": "내 글" }));
    let now = call(&app, "person", json!({ "id": p }));
    assert_eq!((&now["agency"], &now["note"]), (&json!("다른 곳"), &json!("내 글")));
    let c = cert(&app, p, "safety", "2026-01-01", "2027-01-01");
    saved(&app, "cert.delete", json!({ "id": c }));
    let out = call(&app, "cert.save", json!({ "id": c, "rev": 1, "number": "1" }));
    assert_eq!(out["conflict"]["gone"], true);
}

#[test]
fn takes_changes_back() {
    let app = at(TODAY);
    let p = person(&app, "가", "master");
    let before = call(&app, "person", json!({ "id": p }));
    let token = saved(&app, "person.delete", json!({ "id": p }))["undo"].clone();
    assert_eq!(fault(&app, "person", json!({ "id": p })), "error.gone");
    saved(&app, "undo", json!({ "token": token }));
    let after = call(&app, "person", json!({ "id": p }));
    assert_eq!((&after["name"], after["certs"].as_array().map(Vec::len)), (&before["name"], before["certs"].as_array().map(Vec::len)));
    assert_eq!(fault(&app, "undo", json!({ "token": token })), "error.undo_late", "only once");
    // Changed again meanwhile.
    let token = saved(&app, "person.save", json!({ "id": p, "note": "1" }))["undo"].clone();
    saved(&app, "person.save", json!({ "id": p, "note": "2" }));
    assert_eq!(fault(&app, "undo", json!({ "token": token })), "bad.undo_changed");
    assert_eq!(call(&app, "person", json!({ "id": p }))["note"], "2");
}

#[test]
fn a_change_of_crew_goes_through_and_back() {
    let app = at(TODAY);
    let v = ship(&app, "A");
    let (p, q) = (person(&app, "가", "master"), person(&app, "나", "master"));
    let a = aboard(&app, p, v, "master", 1, "2026-03-01", None);
    let n = next(&app, a, q, "2026-07-10", Some("2026-12-31"));
    let group = call(&app, "carry.list", json!({ "vessel": v }))["groups"][0].clone();
    let item = &group["items"][0];
    let wrong = call(&app, "carry.out", json!({ "date": "2026-07-06", "items": [{ "stint_id": n, "rev": 99, "prev_rev": 1 }] }));
    assert_eq!(wrong["changed"], json!([n]));
    let out =
        saved(&app, "carry.out", json!({ "date": "2026-07-06", "items": [{ "stint_id": n, "rev": item["rev"], "prev_rev": item["off"]["rev"] }] }));
    let state = |id| stint(&app, id)["status"].clone();
    assert_eq!([state(a), state(n)], ["done", "aboard"]);
    let moves = call(&app, "person", json!({ "id": q }))["moves"].clone();
    assert_eq!((&moves[0]["kind"], &moves[0]["date"]), (&json!("on"), &json!("2026-07-06")));
    // No matter how much later, from the list of the past.
    let old = crate::cx::now() - 10 * 24 * 3600 * 1000;
    app.db().unwrap().execute("UPDATE journal SET at = ?1", [old]).unwrap();
    crate::files::tidy(&app).unwrap();
    let last = call(&app, "past", json!({}))["last"].clone();
    assert_eq!((&last["token"], &last["n"]), (&out["undo"], &json!(1)));
    saved(&app, "undo", json!({ "token": last["token"] }));
    assert_eq!([state(a), state(n)], ["aboard", "planned"]);
    assert_eq!(stint(&app, n)["on"], "2026-07-10");
    assert!(rows(&call(&app, "person", json!({ "id": q })), "moves").is_empty());
}

#[test]
fn codes_are_not_given_twice_and_names_follow() {
    let app = at(TODAY);
    let v = ship(&app, "A");
    let first = saved(&app, "person.save", json!({ "name": "가", "rank": "ab" }));
    assert_eq!(first["code"], "P000001");
    saved(&app, "person.delete", json!({ "id": first["id"] }));
    let p = saved(&app, "person.save", json!({ "name": "나", "rank": "master" }));
    assert_eq!(p["code"], "P000002");
    let a = aboard(&app, p["id"].as_i64().unwrap(), v, "master", 1, "2026-03-01", None);
    saved(&app, "person.save", json!({ "id": p["id"], "name": "다" }));
    assert_eq!(stint(&app, a)["name"], "다");
}

#[test]
fn a_renewal_takes_the_place_and_gives_it_back() {
    let app = at(TODAY);
    let p = person(&app, "가", "master");
    let old = cert(&app, p, "safety", "2025-08-01", "2026-07-20");
    let new = saved(&app, "cert.renew", json!({ "id": old, "issued": "2026-07-01", "expires": "2027-06-30", "number": "N" }))["id"].clone();
    let list = |key: &str| call(&app, "certs", json!({ "type": type_id(&app, key) }));
    assert_eq!((&list("safety")["total"], &list("safety")["rows"][0]["id"]), (&json!(1), &new));
    assert_eq!(call(&app, "cert", json!({ "id": new }))["history"][0]["id"], json!(old));
    saved(&app, "cert.delete", json!({ "id": new }));
    assert_eq!(list("safety")["rows"][0]["id"], json!(old));
}

// ---------- the sample ----------
#[test]
fn the_sample_is_the_same_on_any_day() {
    for day in DAYS {
        let app = sampled(day);
        let state = call(&app, "state", json!({}));
        let aboard: Vec<&Value> = rows(&state, "vessels").iter().map(|v| &v["aboard"]).collect();
        assert_eq!((aboard, &state["vessels"][0]["total"]), (vec![&json!(16), &json!(17)], &json!(17)), "{day}");
        assert_eq!((&state["alert"]["soon"], &state["alert"]["past"], &state["counts"]["people"]), (&json!(12), &json!(2), &json!(42)), "{day}");
        let people = call(&app, "people", json!({}));
        let n = |s: &str| rows(&people, "rows").iter().filter(|p| p["status"] == s).count();
        assert_eq!([n("aboard"), n("planned"), n("idle")], [33, 2, 7], "{day}");
        let board = call(&app, "board", json!({}));
        let late = rows(&board, "rows").iter().filter(|r| r["stint"]["late"].as_i64() > Some(0)).count();
        let vacant: Vec<&Value> = rows(&board, "rows").iter().filter(|r| r["stint"].is_null()).collect();
        assert_eq!((late, vacant.len(), &vacant[0]["rank"]), (1, 1, &json!("officer1")), "{day}");
        assert!(vacant[0]["next"].is_null());
        assert_eq!(rules::between(d(vacant[0]["vacant_from"].as_str().unwrap()), d(day)), 214);

        // Six leave within 60 days with nobody after them, and the vacant seat.
        let plan = call(&app, "plan.seats", json!({ "days": 60 }));
        let items: Vec<&Value> = rows(&plan, "groups").iter().flat_map(|g| rows(g, "items")).collect();
        assert_eq!((items.len(), items.iter().filter(|i| !i["stint_id"].is_null()).count()), (7, 6), "{day}");
        let empty: Vec<&&Value> = items.iter().filter(|i| i["person_id"].is_null()).collect();
        assert_eq!((empty.len(), &empty[0]["rank"], empty[0]["options"].as_array().map(Vec::len)), (1, &json!("officer3"), Some(0)), "{day}");
        let mut during = HashSet::new();
        for i in &items {
            for o in rows(i, "options").iter().filter(|o| o["level"] == "warn") {
                during.insert(o["code"].as_str().unwrap().to_string());
            }
        }
        assert_eq!(during.len(), 1, "{day}: {during:?}");
        // One change is planned already, for two.
        let groups = call(&app, "carry.list", json!({}))["groups"].clone();
        assert_eq!((groups.as_array().map(Vec::len), &groups[0]["n"]), (Some(1), &json!(2)), "{day}");
        let same: Vec<&Value> = rows(&board, "rows")
            .iter()
            .filter(|r| r["vessel_id"] == state["vessels"][0]["id"] && r["stint"]["on"] == json!(iso(plus(d(day), -148))))
            .collect();
        assert_eq!(same.len(), 8, "{day}");
    }
}

#[test]
fn nobody_of_the_sample_is_in_two_places() {
    let app = sampled("2028-02-29");
    app.read(|x| {
        let book = Book::load(x)?;
        for s in &book.stints {
            assert!(crate::stints::clash(&book, s.id).is_none(), "{} {}", s.name, s.on);
        }
        for a in &book.stints {
            for b in book.stints.iter().filter(|b| b.id > a.id && b.code == a.code) {
                assert!(!rules::overlap((a.on, book.end(a)), (b.on, book.end(b))), "{} {} {}", a.name, a.on, b.on);
            }
        }
        let first = book.stints.iter().map(|s| s.on).min().unwrap();
        assert!(rules::between(first, x.today) >= 540, "{first}");
        Ok(())
    })
    .unwrap();
}

#[test]
fn the_sample_goes_and_what_a_person_added_stays() {
    let app = at(TODAY);
    let mine = ship(&app, "예시 1호");
    let p = person(&app, "가", "master");
    saved(&app, "sample.load", json!({}));
    let names: Vec<String> = rows(&call(&app, "state", json!({})), "vessels").iter().map(|v| v["name"].as_str().unwrap().into()).collect();
    assert_eq!(names.iter().collect::<HashSet<_>>().len(), 3);
    assert_eq!(saved(&app, "sample.load", json!({}))["people"], 0, "once is enough");
    assert_eq!(call(&app, "state", json!({}))["counts"]["people"], 43);
    // A paper the person gives a made-up one keeps that one.
    let made_up = rows(&call(&app, "people", json!({})), "rows")[1]["id"].as_i64().unwrap();
    cert(&app, made_up, "appointment", "2026-01-01", "2027-01-01");
    let out = saved(&app, "sample.clear", json!({}));
    let state = call(&app, "state", json!({}));
    assert_eq!(
        (&state["counts"]["people"], state["vessels"].as_array().map(Vec::len), &state["vessels"][0]["id"]),
        (&json!(2), Some(1), &json!(mine))
    );
    assert_eq!(call(&app, "person", json!({ "id": p }))["name"], "가");
    saved(&app, "undo", json!({ "token": out["undo"] }));
    assert_eq!(call(&app, "state", json!({}))["counts"]["people"], 43);
}

#[test]
fn every_row_of_the_lists_opens() {
    let app = sampled(TODAY);
    let ids = |app: &App, list: &str| rows(&call(app, list, json!({})), "rows").iter().map(|r| r["id"].clone()).collect::<Vec<_>>();
    let before = ids(&app, "people");
    for again in [false, true] {
        if again {
            saved(&app, "sample.clear", json!({}));
            saved(&app, "sample.load", json!({}));
        }
        ids(&app, "people").iter().for_each(|id| assert_eq!(call(&app, "person", json!({ "id": id }))["id"], *id));
        ids(&app, "certs").iter().for_each(|id| assert_eq!(call(&app, "cert", json!({ "id": id }))["id"], *id));
    }
    // A window left open on somebody who is gone must not show somebody else.
    assert_eq!(fault(&app, "person", json!({ "id": before[0] })), "error.gone");
}

#[test]
fn the_window_shows_once_a_day_and_after_the_sample() {
    let app = sampled(TODAY);
    assert_eq!(rows(&call(&app, "state", json!({}))["alert"], "rows").len(), 14);
    saved(&app, "alert.seen", json!({}));
    assert!(call(&app, "state", json!({}))["alert"].is_null());
    app.at("2026-07-08");
    assert!(call(&app, "state", json!({}))["alert"].is_object());
}

// ---------- the answers have what the screen reads ----------
const ROW: &str = "id rev person_id code name rank type_id type kind issued expires left vessel_id vessel aboard number copies";
const NEXT: &str = "id rev person_id code name agency on due gap warn";
const PLAN: &str =
    "vessel_id vessel rank seat seats stint_id rev off_name off_code off_on off_due on due person_id name code agency reason check flag options why";

fn has(v: &Value, keys: &str, what: &str) {
    let o = v.as_object().unwrap_or_else(|| panic!("{what}: {v}"));
    for k in keys.split(' ') {
        assert!(o.contains_key(k), "{what} has no {k}: {v}");
    }
}

fn each(v: &Value, k: &str, keys: &str) {
    let all = rows(v, k);
    assert!(!all.is_empty(), "{k} is empty");
    for r in all {
        has(r, keys, k);
    }
}

#[test]
fn answers_keep_their_shape() {
    let app = sampled(TODAY);
    let state = call(&app, "state", json!({}));
    has(&state, "rev today sample empty ranks types vessels agencies nationalities months company alert counts default_seats", "state");
    each(&state, "ranks", "id short officer");
    each(&state, "types", "id key name kind needed used rev");
    each(&state, "vessels", "id name used rev seats total aboard");
    each(&state["alert"], "rows", ROW);
    has(&call(&app, "rev", json!({})), "rev today", "rev");
    let today = call(&app, "today", json!({}));
    has(&today["numbers"], "aboard rotate alone vacant expiring", "numbers");
    each(&today, "alone", "vessel_id vessel on left n stint_id");
    has(&today["todo"], "at by items", "todo");
    each(&today["todo"], "items", "key cert_id stint_id person_id name rank type act text date left done");
    each(&today, "vessels", "id name rev seats total aboard vacant next cells");
    has(&today["vessels"][0]["next"], "on n left", "next");
    each(&today["vessels"][0], "cells", "rank seat state");
    each(&today, "expiring", ROW);
    assert_eq!(rows(&today, "expiring").len(), 8);
    each(&today, "upcoming", "vessel_id vessel on left n items");
    let item = &today["upcoming"][0]["items"][0];
    has(item, "stint_id rev rank seat seats off on blocked", "item");
    has(&item["off"], "id rev name on", "off");
    has(&item["on"], "person_id name agency due", "on");
    let board = call(&app, "board", json!({ "vessel": 1 }));
    each(&board, "rows", "no vessel_id vessel rank seat seats stint next vacant_from");
    let bosun = rows(&board, "rows").iter().find(|r| r["rank"] == "bosun").unwrap();
    has(&bosun["stint"], "id rev person_id code name agency on due end late alone", "stint");
    has(&bosun["next"], NEXT, "next");
    let chart = call(&app, "chart", json!({ "vessel": 1, "year": 2026, "all": true }));
    has(&chart, "vessel_id vessel year from days today today_left rows", "chart");
    each(&chart, "rows", "rank seat seats bars gaps");
    each(&chart["rows"][0], "bars", "stint_id person_id name status on end left days late color");
    let vacant = rows(&chart, "rows").iter().find(|r| r["rank"] == "officer1").unwrap();
    each(vacant, "gaps", "from to left days length");
    let past = call(&app, "past", json!({}));
    has(&past, "rows last", "past");
    each(&past, "rows", "stint_id vessel rank seat seats name code on off days next_name");
    let one = stint(&app, bosun["stint"]["id"].as_i64().unwrap());
    has(
        &one,
        "id rev person_id code name agency vessel_id vessel rank seat seats on due off status end days late contract_end next prev check",
        "stint",
    );
    has(&one["next"], NEXT, "next");
    has(&one["prev"], "name on off", "prev");
    each(&one["check"], "items", "type state expires");
    let found = call(&app, "candidates", json!({ "vessel_id": 1, "rank": "officer2", "seat": 1, "on": "2026-07-25" }));
    each(&found, "rows", "person_id code name agency rank rest_days check contract_end");
    for method in ["plan.seats", "plan.make"] {
        let plan = call(&app, method, json!({ "days": 60 }));
        has(&plan, "by days groups", method);
        each(&plan, "groups", "vessel_id vessel on items");
        each(&plan["groups"][0], "items", PLAN);
        each(&plan["groups"][0]["items"][0], "options", "person_id name code agency rest_days level lacks");
    }
    let certs = call(&app, "certs", json!({ "within": "2" }));
    has(&certs, "rows total basis", "certs");
    each(&certs, "rows", ROW);
    let with_copy = rows(&certs, "rows").iter().find(|r| r["copies"] != json!([])).unwrap();
    each(with_copy, "copies", "id name image");
    each(&call(&app, "stats", json!({})), "rows", "type_id name kind valid soon past none na");
    let one = call(&app, "cert", json!({ "id": with_copy["id"] }));
    has(&one, ROW, "cert");
    has(&one, "status needed history", "cert");
    let people = call(&app, "people", json!({}));
    each(&people, "rows", "id code name name_en rank agency nationality status vessel urgent");
    let one = call(&app, "person", json!({ "id": people["rows"][0]["id"] }));
    has(
        &one,
        "id rev code name name_en rank agency nationality joined born email phone mobile emergency address address_en note photo sample status vessel main certs moves planned",
        "person",
    );
    has(&one["main"], "license radio passport seaman_book medical contract", "main");
    each(&one["main"], "passport", "id type number expires left");
    has(&one["main"]["contract"], "id from to left", "contract");
    each(&one, "certs", ROW);
    let contract = rows(&one, "certs").iter().find(|c| c["history"] != json!([])).unwrap();
    each(contract, "history", "id issued expires number copies");
    each(&one, "moves", "date kind vessel rank seat");
    let planned = rows(&people, "rows").iter().find(|p| p["status"] == "planned").unwrap();
    each(&call(&app, "person", json!({ "id": planned["id"] })), "planned", "id rev vessel rank seat on due prev_name");
}

#[test]
fn counts_and_filters_agree() {
    let app = sampled(TODAY);
    let stats = call(&app, "stats", json!({}));
    for r in rows(&stats, "rows") {
        let n = |k: &str| r[k].as_i64().unwrap();
        assert_eq!(n("valid") + n("soon") + n("past") + n("none") + n("na"), 42, "{r}");
        for k in ["valid", "soon", "past", "none"] {
            assert_eq!(call(&app, "certs", json!({ "type": r["type_id"], "state": k }))["total"], r[k], "{k} {r}");
        }
    }
    let total = |f: Value| call(&app, "certs", f)["total"].as_i64().unwrap();
    assert_eq!((total(json!({ "within": "1" })), total(json!({ "within": "past" }))), (14, 2));
    assert_eq!(total(json!({ "aboard": "yes" })) + total(json!({ "aboard": "no" })), total(json!({})));
    assert_eq!(total(json!({ "class": "officer" })) + total(json!({ "class": "rating" })), total(json!({})));
    let shown: Vec<Option<String>> = rows(&call(&app, "certs", json!({})), "rows").iter().map(|r| r["expires"].as_str().map(String::from)).collect();
    assert!(shown.is_sorted());
}

// ---------- the plan ----------
#[test]
fn candidates_come_in_order() {
    let app = sampled(TODAY);
    let ask = |any: bool| call(&app, "candidates", json!({ "vessel_id": 1, "rank": "officer2", "seat": 1, "on": "2026-07-25", "any_rank": any }));
    let found = ask(false);
    let levels: Vec<&Value> = rows(&found, "rows").iter().map(|r| &r["check"]["level"]).collect();
    assert_eq!(levels, ["ok", "warn"]);
    assert_eq!(found["rows"][0]["rest_days"], 128);
    assert!(rows(&ask(true), "rows").len() > 2);
}

#[test]
fn the_plan_of_the_model_is_checked() {
    let app = sampled(TODAY);
    let asked = answers(&app, |p| {
        let input = given(p);
        let seats = rows(&input, "seats");
        // The first seat gets somebody unknown, the second a day too far ahead, the others what the first two are not.
        let row = |(i, s): (usize, &Value)| {
            let code = s["candidates"][0]["code"].as_str().unwrap_or_default();
            json!({ "seat": s["id"], "code": if i == 0 { "P999999" } else { code }, "date": if i == 1 { json!("2027-01-01") } else { s["suggested_date"].clone() }, "reason": format!("{code} 님이 좋아요") })
        };
        json!({ "rows": seats.iter().enumerate().map(row).collect::<Vec<_>>() })
    });
    let plan = call(&app, "plan.make", json!({ "days": 60 }));
    assert_eq!(plan["by"], "model");
    let items: Vec<&Value> = rows(&plan, "groups").iter().flat_map(|g| rows(g, "items")).collect();
    assert_eq!(items.iter().filter(|i| i["flag"] == true).count(), 2);
    let used: Vec<&str> = items.iter().filter_map(|i| i["code"].as_str()).collect();
    assert_eq!(used.len(), used.iter().collect::<HashSet<_>>().len());
    let said = items.iter().find(|i| i["reason"] != "").unwrap();
    assert_eq!(said["reason"], format!("{} 님이 좋아요", said["name"].as_str().unwrap()), "codes read as names");
    assert!(items.iter().filter(|i| !i["person_id"].is_null()).all(|i| i["reason"] != "" || i["why"].is_object()));
    let sent = lock(&asked)[0].to_string();
    for p in rows(&call(&app, "people", json!({})), "rows") {
        assert!(!sent.contains(p["name"].as_str().unwrap()), "a name was sent");
    }
    assert!(!sent.contains("SAMPLE-"));

    // What was planned can be saved, and then those seats are done.
    let ready: Vec<&&Value> = items.iter().filter(|i| !i["person_id"].is_null()).collect();
    let mut stale = json!(ready);
    stale[0]["rev"] = json!(99);
    let key = format!("{}-{}-{}", ready[0]["vessel_id"], ready[0]["rank"].as_str().unwrap(), ready[0]["seat"]);
    if !ready[0]["stint_id"].is_null() {
        assert_eq!(call(&app, "plan.save", json!({ "items": stale }))["changed"], json!([key]));
    }
    let out = saved(&app, "plan.save", json!({ "items": ready }));
    assert_eq!(out["n"], json!(ready.len()));
    let left = call(&app, "plan.seats", json!({ "days": 60 }));
    assert_eq!(rows(&left, "groups").iter().flat_map(|g| rows(g, "items")).count(), 1);
    saved(&app, "undo", json!({ "token": out["undo"] }));
    let seats = |app: &App| {
        let plan = call(app, "plan.seats", json!({ "days": 60 }));
        let mut all: Vec<Value> = rows(&plan, "groups").iter().flat_map(|g| rows(g, "items").to_vec()).collect();
        // A row that was put back has a new rev.
        all.iter_mut().for_each(|i| i["rev"] = Value::Null);
        all
    };
    assert_eq!(seats(&app), seats(&sampled(TODAY)), "as before");
}

#[test]
fn plans_without_the_model() {
    let app = sampled(TODAY);
    let plan = call(&app, "plan.make", json!({ "days": 60 }));
    assert_eq!(plan["by"], "rules");
    assert_eq!(plan["groups"], call(&app, "plan.seats", json!({ "days": 60 }))["groups"]);
    let first = &plan["groups"][0];
    assert_eq!(first["on"], TODAY, "the late one and the vacant seat first");
    let all: Vec<&Value> = rows(&plan, "groups").iter().flat_map(|g| rows(g, "items")).collect();
    assert!(all.iter().all(|i| i["flag"] == false));
}

// ---------- what to take care of ----------
#[test]
fn todo_follows_the_rules_and_takes_the_words_of_the_model() {
    let app = sampled(TODAY);
    let before = call(&app, "today", json!({}))["todo"].clone();
    assert_eq!((&before["by"], rows(&before, "items").len()), (&json!("rules"), 10));
    let none = call(&app, "todo.make", json!({}));
    assert_eq!((&none["by"], &none["failed"]), (&json!("rules"), &json!(true)));
    let asked = answers(&app, |p| {
        let input = given(p);
        let items = rows(&input, "items");
        let of_paper: Vec<&Value> = items.iter().filter(|i| !i["paper"].is_null()).collect();
        let (first, second, last) = (of_paper[0], of_paper[1], of_paper[of_paper.len() - 1]);
        json!({ "items": [{ "key": last["key"], "text": format!("{} {}부터 챙겨요", last["code"].as_str().unwrap(), last["paper"].as_str().unwrap()) }, { "key": first["key"], "text": format!("{} 2031-01-01 까지 하세요", first["paper"].as_str().unwrap()) }, { "key": second["key"], "text": "먼저 챙겨요" }, { "key": "c99999", "text": "없는 일" }] })
    });
    let todo = call(&app, "todo.make", json!({}));
    let items = rows(&todo, "items");
    assert_eq!(todo["by"], "model");
    assert_eq!(items[0]["text"], format!("{} {}부터 챙겨요", items[0]["name"].as_str().unwrap(), items[0]["type"].as_str().unwrap()));
    assert!(items[1]["text"].is_null(), "a day nobody gave");
    assert!(items[2]["text"].is_null(), "no word of which paper");
    assert_eq!(items[1]["key"], rows(&before, "items").iter().find(|i| !i["cert_id"].is_null()).unwrap()["key"]);
    let sent = lock(&asked)[0].to_string();
    assert!(!sent.contains(items[0]["name"].as_str().unwrap()));
    // Ticked: there for the day, gone the next.
    let key = items[0]["key"].clone();
    saved(&app, "todo.done", json!({ "key": key, "done": true }));
    let has = |app: &App| rows(&call(app, "today", json!({}))["todo"], "items").iter().find(|i| i["key"] == key).map(|i| i["done"].clone());
    assert_eq!(has(&app), Some(json!(true)));
    app.at("2026-07-08");
    assert_eq!(has(&app), None);
}

#[test]
fn the_notice_goes_once_a_day_after_nine() {
    let app = sampled(TODAY);
    let clock = |h: u32| *lock(&app.clock) = d(TODAY).and_hms_opt(h, 0, 0);
    let tick = || app.handle("tick", &json!({})).unwrap();
    let sent = || lock(&app.host.notices).clone();
    clock(8);
    tick();
    assert!(sent().is_empty());
    clock(9);
    app.set_config(json!({ "daily": "false" }));
    tick();
    assert!(sent().is_empty());
    app.set_config(json!({ "daily": true, "months": "7" }));
    tick();
    tick();
    assert_eq!(sent(), [("notice.daily".to_string(), json!({ "certs": 14, "people": 0 }))]);
    assert_eq!(call(&app, "state", json!({}))["months"], 7);
    let quiet = at(TODAY);
    quiet.handle("tick", &json!({})).unwrap();
    assert!(lock(&quiet.host.notices).is_empty());
}

// ---------- reading ----------
fn read(app: &App, text: &str) -> Value {
    call(app, "read", json!({ "text": text }))
}

#[test]
fn reads_a_table_without_the_model() {
    let app = at(TODAY);
    ship(&app, "A호");
    let text = "이름\t직책\t국적\t생년월일\t승선선박\t승선일\t하선예정일\t여권번호\t여권 만료일\t신체검사 만료일\n홍가나\t2항사\t대한민국\t900102\tA호\t2026-05-01\t2026-11-01\tM123\t2030.1.2\t03/04/2027\nDoe Ana\tAB\tPhilippines\t\t새 배\t2026-08-01\t\tP77\t10 JUL 2026\t\n";
    let out = read(&app, text);
    assert_eq!((&out["by"], &out["n"]), (&json!("model"), &json!(3)), "{out}");
    let r = rows(&out, "rows");
    has(
        &r[0],
        "name name_en code rank nationality agency born vessel on due type_id type number issued expires how person_id choices flags new_vessel pick errors",
        "row",
    );
    assert_eq!(
        [&r[0]["rank"], &r[0]["nationality"], &r[0]["born"], &r[0]["type"], &r[0]["number"], &r[0]["expires"], &r[0]["how"]],
        ["officer2", "KR", "1990-01-02", "여권", "M123", "2030-01-02", "new"]
    );
    assert_eq!((&r[1]["type"], &r[1]["expires"], &r[1]["flags"]), (&json!("신체검사"), &json!("2027-04-03"), &json!(["expires"])));
    assert_eq!((&r[2]["nationality"], &r[2]["new_vessel"], &r[2]["expires"]), (&json!("PH"), &json!(true), &json!("2026-07-10")));

    let mut all = json!(r);
    all[2]["new_vessel_ok"] = json!(true);
    let saved_ = saved(&app, "read.save", json!({ "rows": all }));
    assert_eq!((&saved_["people"], &saved_["certs"]), (&json!(2), &json!(3)));
    let state = call(&app, "state", json!({}));
    assert_eq!((state["vessels"].as_array().map(Vec::len), &state["counts"]["people"]), (Some(2), &json!(2)));
    let people = call(&app, "people", json!({}));
    let status: Vec<&Value> = rows(&people, "rows").iter().map(|p| &p["status"]).collect();
    assert_eq!(status, ["aboard", "planned"]);
    // The same again adds nothing.
    let again = read(&app, text);
    assert!(rows(&again, "rows").iter().all(|r| r["how"] == "same" && r["pick"] == false), "{again}");
    saved(&app, "undo", json!({ "token": saved_["undo"] }));
    let state = call(&app, "state", json!({}));
    assert_eq!((state["vessels"].as_array().map(Vec::len), &state["counts"]["people"]), (Some(1), &json!(0)));
}

#[test]
fn finds_who_a_line_is_about() {
    let app = at(TODAY);
    let p = person(&app, "홍 가나", "master");
    saved(&app, "person.save", json!({ "id": p, "born": "1980-05-05" }));
    let line = |more: Value| {
        let mut r = json!({ "name": "홍가나", "rank": "", "type": "여권", "expires": "2035-01-01", "flags": [] });
        for (k, v) in more.as_object().unwrap() {
            r[k] = v.clone();
        }
        call(&app, "read.check", json!({ "rows": [r] }))["rows"][0].clone()
    };
    let r = line(json!({}));
    assert_eq!((&r["how"], &r["person_id"], &r["rank"]), (&json!("renew"), &json!(p), &json!("master")));
    assert_eq!(line(json!({ "expires": "2030-01-01" }))["how"], "same");
    assert_eq!(line(json!({ "expires": "2029-01-01" }))["pick"], false);
    assert_eq!(line(json!({ "type": "임명장" }))["how"], "add");
    let other = line(json!({ "born": "1999-09-09" }));
    assert_eq!((&other["how"], &other["errors"]["rank"]["key"]), (&json!("new"), &json!("bad.required")));
    assert_eq!(line(json!({ "code": "P000001", "name": "누구" }))["person_id"], json!(p));
    // Two with one name: the person chooses.
    let q = person(&app, "홍가나", "ab");
    let r = line(json!({}));
    assert_eq!((&r["how"], r["choices"].as_array().map(Vec::len)), (&json!("choose"), Some(2)));
    assert_eq!(line(json!({ "how": "add", "person_id": q }))["person_id"], json!(q));
    assert_eq!(line(json!({ "how": "new", "rank": "ab" }))["how"], "new");
    // All or nothing.
    let bad = json!([{ "name": "새 사람", "rank": "ab", "pick": true }, { "name": "", "rank": "ab", "pick": true }]);
    let out = call(&app, "read.save", json!({ "rows": bad }));
    assert_eq!((&out["ok"], &out["rows"][1]["errors"]["name"]["key"]), (&json!(false), &json!("bad.name")));
    assert_eq!(call(&app, "state", json!({}))["counts"]["people"], 2);
}

#[test]
fn reads_a_text_with_and_without_the_model() {
    let app = at(TODAY);
    let text =
        "이름: 홍가나\n직책: 2항사\n여권 M1234567 발급 2021-03-01 만료 2031-02-28\n신체검사 2027-01-15 까지\n\n김다라 AB, 선원수첩 만료 2028.5.6";
    let out = read(&app, text);
    let r = rows(&out, "rows");
    assert_eq!((&out["by"], r.len()), (&json!("rules"), 3), "{out}");
    assert_eq!(
        [&r[0]["name"], &r[0]["rank"], &r[0]["type"], &r[0]["number"], &r[0]["issued"], &r[0]["expires"]],
        ["홍가나", "officer2", "여권", "M1234567", "2021-03-01", "2031-02-28"]
    );
    assert_eq!([&r[1]["name"], &r[1]["type"], &r[1]["expires"]], ["홍가나", "신체검사", "2027-01-15"]);
    assert_eq!([&r[2]["name"], &r[2]["rank"], &r[2]["type"], &r[2]["expires"]], ["김다라", "ab", "선원수첩", "2028-05-06"]);
    assert_eq!(r[2]["flags"], json!(["name"]), "guessed");

    answers(&app, |_| {
        let row = |name: &str, number: &str, issued: &str, period: &str| json!({ "name": name, "name_en": "", "code": "", "rank": "AB", "nationality": "", "agency": "", "born": "", "vessel": "", "on": "", "due": "", "type": "employment contract", "number": number, "issued": issued, "expires": "", "period": period });
        json!({ "rows": [row("Ana Doe", "C-1", "11 May 2026", "11 months"), row("Bo Roe", "X-9", "", "")] })
    });
    let out = read(&app, "Ana Doe, AB, employment contract C-1 from 11 May 2026, 11 months");
    let r = rows(&out, "rows");
    assert_eq!([&out["by"], &r[0]["type"], &r[0]["issued"], &r[0]["expires"]], ["model", "근로계약", "2026-05-11", "2027-04-10"]);
    assert_eq!(r[1]["flags"], json!(["name", "number"]), "not in the text");
    assert_eq!(r[1]["errors"]["expires"]["key"], "bad.required", "a contract has both days");
}

#[test]
fn the_model_sees_five_lines_of_a_table() {
    let app = at(TODAY);
    let asked = answers(
        &app,
        |_| json!({ "columns": [{ "column": 1, "means": "agency", "paper": "" }, { "column": 0, "means": "code", "paper": "" }, { "column": 99, "means": "rank", "paper": "" }] }),
    );
    let mut text = String::from("이름,보낸 곳,직책\n");
    for i in 0..20 {
        text += &format!("사람{i},곳{i},AB\n");
    }
    let out = read(&app, &text);
    assert_eq!((&out["n"], &out["rows"][19]["agency"], &out["rows"][19]["name"]), (&json!(20), &json!("곳19"), &json!("사람19")));
    let sent = lock(&asked)[0].to_string();
    assert!(sent.contains("곳4") && !sent.contains("곳5"));
}

fn send(app: &App, name: &str, bytes: &[u8]) -> Value {
    let mut token = Value::Null;
    let parts: Vec<&[u8]> = bytes.chunks(700_000).collect();
    for (i, part) in parts.iter().enumerate() {
        token = call(app, "upload", json!({ "token": token, "name": name, "data": STANDARD.encode(part), "last": i + 1 == parts.len() }))["token"]
            .clone();
    }
    token
}

#[test]
fn reads_files_by_what_is_in_them() {
    let app = at(TODAY);
    let read = |name: &str, bytes: &[u8]| app.call("read", &json!({ "token": send(&app, name, bytes) })).map_err(|e| e.1);
    let table = "이름,직책,여권 만료일\n홍가나,갑판수,2030-01-02\n";
    let korean = encoding_rs::EUC_KR.encode(table).0.into_owned();
    for bytes in [table.as_bytes(), korean.as_slice(), &[b"\xEF\xBB\xBF", table.as_bytes()].concat()] {
        let out = read("a.csv", bytes).unwrap();
        assert_eq!((&out["rows"][0]["name"], &out["rows"][0]["rank"]), (&json!("홍가나"), &json!("ab")));
    }
    let mut book = rust_xlsxwriter::Workbook::new();
    let sheet = book.add_worksheet();
    for (c, h) in ["Name", "Rank", "Passport expiry"].iter().enumerate() {
        sheet.write_string(1, c as u16, *h).unwrap();
    }
    sheet.write_string(2, 0, "Ana Doe").unwrap();
    sheet.write_string(2, 1, "C/O").unwrap();
    let days = rust_xlsxwriter::Format::new().set_num_format("yyyy-mm-dd");
    sheet.write_datetime_with_format(2, 2, rust_xlsxwriter::ExcelDateTime::from_ymd(2030, 1, 2).unwrap(), &days).unwrap();
    let out = read("a.xlsx", &book.save_to_buffer().unwrap()).unwrap();
    assert_eq!((&out["rows"][0]["rank"], &out["rows"][0]["expires"]), (&json!("officer1"), &json!("2030-01-02")));
    assert_eq!(read("a.png", b"\x89PNG\r\n").unwrap_err(), "error.no_text");
    assert_eq!(read("a.pdf", b"%PDF-1.7 broken").unwrap_err(), "error.no_text");
    assert_eq!(read("a.zip", b"PK\x03\x04 not a sheet").unwrap_err(), "error.file_kind");
    assert_eq!(read("a.bin", b"\x01\x00\x02").unwrap_err(), "error.file_kind");
    assert_eq!(fault(&app, "read", json!({ "text": " " })), "error.nothing");
    assert_eq!(fault(&app, "read", json!({ "text": "가".repeat(20_001) })), "error.too_long");
    let long = format!("이름\t직책\n{}", "가나\tAB\n".repeat(520));
    assert_eq!(fault(&app, "read", json!({ "text": long })), "error.too_many");
}

// ---------- files ----------
#[test]
fn copies_are_kept_shown_and_thrown_away() {
    let app = at(TODAY);
    let p = person(&app, "가", "master");
    let c = cert(&app, p, "safety", "2026-01-01", "2027-01-01");
    let png = b"\x89PNG\r\n\x1a\nxyz";
    let big = [b"%PDF-1.7".as_slice(), &vec![7; 900_000]].concat();
    saved(&app, "copy.add", json!({ "cert_id": c, "tokens": [send(&app, "../교육.png", png), send(&app, "b.pdf", &big)] }));
    let copies = call(&app, "cert", json!({ "id": c }))["copies"].clone();
    assert_eq!((&copies[0]["image"], &copies[1]["image"]), (&json!(true), &json!(false)));
    let shown = call(&app, "copy.read", json!({ "id": copies[0]["id"] }));
    assert_eq!(shown["url"], format!("data:image/png;base64,{}", STANDARD.encode(png)));
    let out = call(&app, "copy.export", json!({ "id": copies[1]["id"] }));
    assert_eq!(std::fs::read(app.env().data.join(out["file"].as_str().unwrap())).unwrap(), big);
    assert_eq!(fault(&app, "copy.add", json!({ "cert_id": c, "tokens": [send(&app, "a.png", b"<svg/>")] })), "error.copy_kind");
    let many: Vec<Value> = (0..9).map(|_| send(&app, "a.png", png)).collect();
    assert_eq!(fault(&app, "copy.add", json!({ "cert_id": c, "tokens": many })), "bad.copies");
    let files = || std::fs::read_dir(app.env().data.join("files")).unwrap().count();
    let kept = files();
    let undo = saved(&app, "copy.delete", json!({ "id": copies[0]["id"] }))["undo"].clone();
    crate::files::tidy(&app).unwrap();
    assert_eq!(files(), kept, "until it is too late to take it back");
    saved(&app, "undo", json!({ "token": undo }));
    assert_eq!(rows(&call(&app, "cert", json!({ "id": c })), "copies").len(), 2);
    saved(&app, "copy.delete", json!({ "id": copies[0]["id"] }));
    app.db().unwrap().execute("UPDATE trash SET at = 0", []).unwrap();
    crate::files::tidy(&app).unwrap();
    assert_eq!(files(), kept - 1);
}

#[test]
fn nothing_outside_the_folder_is_taken() {
    let app = at(TODAY);
    let p = person(&app, "가", "master");
    let data = app.env().data;
    let secret = data.with_extension("secret");
    std::fs::write(&secret, "x").unwrap();
    std::os::unix::fs::symlink(&secret, data.join("link")).unwrap();
    let up = format!("../{}", secret.file_name().unwrap().to_string_lossy());
    for path in [up.as_str(), secret.to_str().unwrap(), "link", "test.sqlite", "", "none"] {
        assert_eq!(fault(&app, "upload.take", json!({ "path": path })), "error.file_gone", "{path}");
    }
    for token in ["../test.sqlite", "a/b", ""] {
        assert_eq!(fault(&app, "photo.set", json!({ "person_id": p, "token": token })), "error.file_gone", "{token}");
    }
    std::fs::remove_file(secret).unwrap();
    std::fs::write(data.join("in.png"), b"\x89PNG\r\n").unwrap();
    let token = call(&app, "upload.take", json!({ "path": "in.png" }))["token"].clone();
    saved(&app, "photo.set", json!({ "person_id": p, "token": token }));
    assert!(call(&app, "person", json!({ "id": p }))["photo"].as_str().unwrap().starts_with("data:image/png"));
}

// ---------- documents and sheets ----------
#[test]
fn documents_escape_what_people_wrote() {
    let app = sampled(TODAY);
    let evil = "<script>alert(1)</script>";
    let first = rows(&call(&app, "carry.list", json!({ "vessel": 1 })), "groups")[0].clone();
    saved(&app, "person.save", json!({ "id": first["items"][0]["on"]["person_id"], "name": evil }));
    for lang in LANGS {
        let plan =
            call(&app, "doc.preview", json!({ "kind": "plan", "vessel": 1, "from": TODAY, "to": "2026-10-07", "company": evil, "lang": lang }));
        let notice = call(
            &app,
            "doc.preview",
            json!({ "kind": "notice", "vessel": 1, "on": first["on"], "place": evil, "company": "", "lang": lang, "text": null }),
        );
        for page in [&plan, &notice] {
            let html = page["html"].as_str().unwrap();
            assert_eq!(page["empty"], false);
            assert!(!html.contains("<script") && html.contains("&lt;script&gt;") && html.contains("@page"), "{lang}");
            assert!(
                !html.contains("paper.") && !html.contains("http://") || html.matches("http://").count() == html.matches("http://www.w3.org").count(),
                "{lang}"
            );
        }
        assert!(notice["text"].is_string() && plan["html"].as_str().unwrap().contains("<svg"));
    }
    let made = call(&app, "doc.save", json!({ "kind": "plan", "vessel": 1, "from": TODAY, "to": "2026-10-07", "lang": "ko" }));
    assert_eq!(made["name"], "교대계획서_예시1호_20260707.html");
    let none = json!({ "kind": "plan", "vessel": 2, "from": "2026-07-08", "to": "2026-07-09", "lang": "ko" });
    assert_eq!(call(&app, "doc.preview", none)["empty"], true);
}

#[test]
fn the_words_of_a_notice() {
    let app = sampled(TODAY);
    let on = call(&app, "carry.list", json!({ "vessel": 1 }))["groups"][0]["on"].clone();
    let ask = json!({ "vessel": 1, "on": on, "place": "부산", "lang": "ko" });
    let set = call(&app, "doc.notice_text", ask.clone());
    assert_eq!(set["by"], "rules");
    assert!(set["text"].as_str().unwrap().contains("부산"));
    let day = on.as_str().unwrap().to_string();
    let asked = answers(&app, move |_| json!({ "text": format!("교대는 {day} 부산에서 해요.") }));
    assert_eq!(call(&app, "doc.notice_text", ask.clone())["by"], "model");
    let sent = lock(&asked)[0].to_string();
    for p in rows(&call(&app, "people", json!({})), "rows") {
        assert!(!sent.contains(p["name"].as_str().unwrap()));
    }
    answers(&app, |_| json!({ "text": "교대는 2030-01-01 에 해요." }));
    assert_eq!(call(&app, "doc.notice_text", ask)["by"], "rules", "a day the change does not have");
    let asked = answers(&app, |_| json!({ "text": "교대가 있어요." }));
    assert_eq!(call(&app, "doc.notice_text", json!({ "vessel": 1, "on": "2026-12-31", "place": "", "lang": "ko" }))["by"], "rules");
    assert!(lock(&asked).is_empty(), "no change that day");
}

#[test]
fn sheets_hold_days_as_days_and_text_as_text() {
    use calamine::{Data, Reader};
    let app = sampled(TODAY);
    let p = saved(&app, "person.save", json!({ "name": "=1+1", "rank": "ab" }))["id"].as_i64().unwrap();
    cert(&app, p, "safety", "2026-01-01", "2026-07-08");
    let open = |out: &Value| {
        let bytes = std::fs::read(app.env().data.join(out["file"].as_str().unwrap())).unwrap();
        let mut book = calamine::open_workbook_auto_from_rs(std::io::Cursor::new(bytes)).unwrap();
        let name = book.sheet_names()[0].clone();
        (book.worksheet_range(&name).unwrap(), book.worksheet_formula(&name).unwrap())
    };
    let (sheet, formulas) = open(&call(&app, "export", json!({ "what": "certs", "filters": { "within": "1" } })));
    assert_eq!(sheet.get_size().0, 16);
    let row = sheet.rows().find(|r| r[1] == Data::String("=1+1".into())).unwrap();
    assert!(matches!(row[5], Data::DateTime(_)));
    assert!(formulas.used_cells().next().is_none());
    let (sheet, _) = open(&call(&app, "export", json!({ "what": "board", "filters": { "vessel": 1 } })));
    assert_eq!(sheet.get_size(), (18, 10));
    let (sheet, _) = open(&call(&app, "export", json!({ "what": "people", "filters": { "status": "idle" } })));
    assert_eq!(sheet.get_size().0, 9);
}

// ---------- tools ----------
#[test]
fn tools_are_well_formed() {
    let all = tools::list(false);
    assert_eq!(all.len(), 18);
    for t in &all {
        let name = t["name"].as_str().unwrap();
        assert!(name.starts_with("crew_") && name.len() <= 64 && !name.contains("__"));
        assert!(!t["description"].as_str().unwrap().is_empty() && t["inputSchema"]["type"] == "object");
    }
    let asks = |n: &str| all.iter().find(|t| t["name"] == n).unwrap()["ask"].clone();
    assert_eq!(
        [asks("crew_edit_rotation"), asks("crew_edit_person"), asks("crew_sample"), asks("crew_edit_todo")],
        [json!(["add", "change", "sign_on", "sign_off", "take_back", "delete"]), json!(["delete_photo", "delete"]), json!(["clear"]), Value::Null]
    );
    let outside = tools::list(true);
    assert_eq!(outside.len(), 18, "every tool has an action that needs no card");
    assert!(outside.iter().all(|t| t["ask"].is_null() && t["covers"].is_null()));
    assert!(!json!(outside).to_string().contains("copy_id") && !json!(outside).to_string().contains("take_back"));
}

/// What the screen can do, the assistant can do too, or the contract says why not.
#[test]
fn every_method_and_table_is_in_the_contract() {
    let made = tools::contract();
    let all = rows(&made, "tools");
    let covered: HashSet<&str> = all.iter().flat_map(|t| rows(t, "covers")).filter_map(Value::as_str).collect();
    let left: HashSet<&str> = made["left_out"].as_object().unwrap().keys().map(String::as_str).collect();
    let methods: HashSet<&str> = crate::app::METHODS.iter().copied().collect();
    assert_eq!(covered.union(&left).copied().collect::<HashSet<_>>(), methods);
    assert!(covered.is_disjoint(&left));
    let asks: HashSet<&str> = rows(&made, "asks").iter().filter_map(Value::as_str).collect();
    assert!(asks.is_subset(&covered));

    let sql = include_str!("../migrations/0001_init.sql");
    let tables: HashSet<&str> = sql.split("CREATE TABLE ").skip(1).filter_map(|t| t.split(|c: char| !c.is_alphanumeric() && c != '_').next()).collect();
    let data = made["data"].as_object().unwrap();
    assert_eq!(data.keys().map(String::as_str).collect::<HashSet<_>>(), tables);
    let reads = |name: &Value| all.iter().find(|t| t["name"] == *name).unwrap()["annotations"]["readOnlyHint"].clone();
    for (table, d) in data {
        assert!(rows(d, "reads").iter().all(|n| reads(n) == true) && rows(d, "changes").iter().all(|n| reads(n) == false), "{table}");
        assert!(!rows(d, "changes").is_empty() || !d["why"].as_str().unwrap().is_empty(), "{table}");
    }
}

#[test]
fn a_tool_says_what_it_does_not_take() {
    let app = sampled(TODAY);
    let before = call(&app, "rev", json!({}));
    for (name, args, said) in [
        ("crew_overview", json!({ "vessel": 1 }), "There is no `vessel`"),
        ("crew_todos", json!({ "all": true }), "There is no `all`"),
        ("crew_rotation", json!({ "stint_id": "1" }), "`stint_id` must be of the type integer"),
        ("crew_rotation", json!({ "stint_id": 1, "vessel": 1 }), "goes alone"),
        ("crew_certificates", json!({ "types": true }), "There is no `types`"),
        ("crew_certificates", json!({ "within": "1", "state": "past" }), "either"),
        ("crew_certificate_types", json!({ "type": "Passport" }), "There is no `type`"),
        ("crew_people", json!({ "status": "gone" }), "must be one of"),
        ("crew_vessels", json!({ "vessel": "없는 배" }), "No such ship"),
        ("crew_candidates", json!({ "vessel": 1, "rank": "master" }), "`on` is missing"),
        ("crew_suggest_plan", json!({ "plan": true }), "There is no `plan`"),
        ("crew_document", json!({ "kind": "plan", "vessel": 1, "place": "Busan" }), "takes no `place`"),
        ("crew_document", json!({ "kind": "copy" }), "`kind` must be one of"),
        ("crew_edit_todo", json!({ "action": "done", "key": "none" }), "No such item"),
        ("crew_edit_rotation", json!({ "action": "update", "stint_id": 1, "date": TODAY }), "takes no `date`"),
        ("crew_edit_rotation", json!({ "action": "plan", "changes": [{ "vessel": 1, "rank": "master", "who": 1 }] }), "no `changes[0].who`"),
        ("crew_edit_rotation", json!({ "action": "plan", "changes": ["master"] }), "wrong type"),
        ("crew_edit_certificate", json!({ "action": "add", "id": 1 }), "needs `certificates`"),
        ("crew_edit_certificate", json!({ "action": "add", "certificates": [{ "person": "P000001", "type": "Forklift", "new_type": true }] }), "new_type"),
        ("crew_edit_certificate_type", json!({ "action": "remove" }), "`action` must be one of"),
        ("crew_edit_person", json!({ "action": "add", "name": "가", "rank": "master", "person": 1 }), "takes no `person`"),
        ("crew_edit_vessel", json!({ "action": "add", "name": "A", "seats": { "cook": 1, "pilot": 1 } }), "no `seats.pilot`"),
        ("crew_settings", json!({ "action": "save", "company": 5 }), "of the type string"),
        ("crew_sample", json!({}), "`action` must be one of"),
    ] {
        let fault = tool_fault(&app, name, args.clone());
        assert!(fault.contains(said), "{name} {args}: {fault}");
    }
    assert_eq!(call(&app, "rev", json!({})), before);
}

/// The card, and what the tool does once the person allowed it.
fn allowed(app: &App, name: &str, args: Value) -> Value {
    let card = app.handle("tool_card", &json!({ "name": name, "args": args, "lang": "ko" })).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    app.handle("tool", &json!({ "name": name, "args": args, "stamp": card["stamp"] })).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    card
}

#[test]
fn the_assistant_puts_people_aboard_and_takes_the_last_change_back() {
    let app = at(TODAY);
    let v = ship(&app, "A");
    person(&app, "가", "master");
    saved(&app, "person.save", json!({ "name": "나", "rank": "officer1" }));
    let stays = json!([{ "vessel": "A", "rank": "master", "person": "가", "on": "2026-03-01", "due": "2026-07-07" }, { "vessel": v, "rank": "officer1", "person": "나", "on": "2026-05-01" }]);
    let card = allowed(&app, "crew_edit_rotation", json!({ "action": "add", "stays": stays }));
    let papers = card["rows"][1]["value"].as_str().unwrap();
    assert!(card["rows"][0]["value"].as_str().unwrap().contains("가") && papers.contains("나") && !papers.contains("가: 여권"), "{card}");
    let seats = tool(&app, "crew_rotation", json!({ "vessel": "A" }));
    assert_eq!(seats["can_take_back"], Value::Null);
    let id = rows(&seats, "seats")[0]["stays"][0]["stint_id"].clone();

    let out = tool(&app, "crew_edit_rotation", json!({ "action": "update", "stint_id": id, "on": "2026-03-05", "due": "" }));
    assert_eq!((&out["on"], &out["due"]), (&json!("2026-03-05"), &Value::Null));
    let one = tool(&app, "crew_rotation", json!({ "stint_id": id }));
    assert_eq!((&one["on"], &one["status"], &one["followed_by"]), (&json!("2026-03-05"), &json!("aboard"), &Value::Null));

    person(&app, "다", "master");
    tool(&app, "crew_edit_rotation", json!({ "action": "plan", "changes": [{ "vessel": "A", "rank": "master", "person": "다", "on": TODAY }] }));
    allowed(&app, "crew_edit_rotation", json!({ "action": "change", "vessel": "A" }));
    let after = tool(&app, "crew_rotation", json!({ "vessel": "A", "rank": "master" }));
    assert_eq!((&after["seats"][0]["stays"][0]["person"], &after["can_take_back"]["date"]), (&json!("다"), &json!(TODAY)));
    let card = allowed(&app, "crew_edit_rotation", json!({ "action": "take_back" }));
    assert_eq!((&card["rows"][2]["value"], &card["rows"][3]["value"]), (&json!("가"), &json!("다")));
    let back = tool(&app, "crew_rotation", json!({ "vessel": "A", "rank": "master" }));
    assert_eq!((&back["seats"][0]["stays"][0]["person"], &back["can_take_back"]), (&json!("가"), &Value::Null));
    let args = json!({ "action": "take_back" });
    assert!(app.handle("tool_card", &json!({ "name": "crew_edit_rotation", "args": args, "lang": "ko" })).unwrap_err().1.contains("no change of crew"));
}

#[test]
fn the_assistant_deletes_a_copy_and_a_photo() {
    let app = at(TODAY);
    let p = person(&app, "가", "master");
    let png = b"\x89PNG\r\n\x1a\n0000";
    let c = rows(&call(&app, "person", json!({ "id": p })), "certs")[0]["id"].clone();
    saved(&app, "copy.add", json!({ "cert_id": c, "tokens": [send(&app, "a.png", png), send(&app, "b.png", png)] }));
    saved(&app, "photo.set", json!({ "person_id": p, "token": send(&app, "me.png", png) }));

    let copies = tool(&app, "crew_certificates", json!({ "id": c }))["copies"].clone();
    assert_eq!((copies.as_array().unwrap().len(), &copies[0]["name"]), (2, &json!("a.png")));
    let out = call(&app, "copy.export", json!({ "id": copies[0]["id"] }));
    assert_eq!(std::fs::read(app.env().data.join(out["file"].as_str().unwrap())).unwrap(), png);
    for outside in [false, true] {
        assert!(tools::call(&app, "crew_document", &json!({ "kind": "copy" }), None, outside).is_err(), "a scan leaves the plugin only by the hand of the person");
    }
    let card = allowed(&app, "crew_edit_certificate", json!({ "action": "delete_copy", "copy_id": copies[0]["id"] }));
    assert_eq!(card["rows"][0]["value"], "a.png");
    assert_eq!(rows(&tool(&app, "crew_certificates", json!({ "id": c })), "copies").len(), 1);

    assert_eq!(tool(&app, "crew_people", json!({ "person": p }))["photo"], true);
    allowed(&app, "crew_edit_person", json!({ "action": "delete_photo", "person": p }));
    assert_eq!(tool(&app, "crew_people", json!({ "person": p }))["photo"], false);
}

#[test]
fn the_assistant_ticks_a_to_do_and_names_the_company() {
    let app = sampled(TODAY);
    let list = || tool(&app, "crew_todos", json!({}))["items"].clone();
    let first = list()[0].clone();
    assert!(first["done"] == false && first["to_do"].as_str().unwrap().len() > 5 && first["person"].is_string(), "{first}");
    let find = || list().as_array().unwrap().iter().find(|i| i["key"] == first["key"]).unwrap()["done"].clone();
    tool(&app, "crew_edit_todo", json!({ "action": "done", "key": first["key"] }));
    assert_eq!(find(), true);
    tool(&app, "crew_edit_todo", json!({ "action": "reopen", "key": first["key"] }));
    assert_eq!(find(), false);

    assert_eq!(tool(&app, "crew_overview", json!({}))["company"], "");
    tool(&app, "crew_settings", json!({ "action": "save", "company": "Example Shipping" }));
    assert_eq!(tool(&app, "crew_overview", json!({}))["company"], "Example Shipping");
}

#[test]
fn the_assistant_corrects_a_paper_and_a_ship() {
    let app = at(TODAY);
    let p = person(&app, "가", "master");
    let c = rows(&call(&app, "person", json!({ "id": p })), "certs")[0]["id"].clone();
    tool(&app, "crew_edit_certificate", json!({ "action": "update", "changes": [{ "id": c, "number": "K-1", "expires": "" }] }));
    let now = tool(&app, "crew_certificates", json!({ "id": c }));
    assert_eq!((&now["number"], &now["expires"], &now["issued"]), (&json!("K-1"), &Value::Null, &json!("2025-01-01")));
    allowed(&app, "crew_edit_certificate", json!({ "action": "delete", "id": c }));
    assert!(tool_fault(&app, "crew_certificates", json!({ "id": c })).contains("already been deleted"));

    let made = tool(&app, "crew_edit_vessel", json!({ "action": "add", "name": "A", "seats": { "ab": 3 } }));
    tool(&app, "crew_edit_vessel", json!({ "action": "update", "vessel": "A", "name": "B" }));
    let ships = tool(&app, "crew_vessels", json!({}));
    assert_eq!((&ships["vessels"][0]["id"], &ships["vessels"][0]["name"], &ships["vessels"][0]["seats"]["ab"]), (&made["id"], &json!("B"), &json!(3)));
    allowed(&app, "crew_edit_vessel", json!({ "action": "delete", "vessel": "B" }));
    assert!(rows(&tool(&app, "crew_vessels", json!({})), "vessels").is_empty());
}

/// Some assistants send every argument there is, with null for those they do not mean.
#[test]
fn an_argument_that_is_null_was_not_given() {
    let app = at(TODAY);
    let p = person(&app, "가", "master");
    saved(&app, "person.save", json!({ "id": p, "note": "메모", "born": "1980-01-02" }));
    tool(&app, "crew_edit_person", json!({ "action": "update", "person": p, "phone": "1", "note": null, "born": null }));
    let one = tool(&app, "crew_people", json!({ "person": p }));
    assert_eq!((&one["phone"], &one["note"], &one["born"]), (&json!("1"), &json!("메모"), &json!("1980-01-02")));

    let before = rows(&one, "certs")[0].clone();
    assert!(before["expires"].is_string());
    tool(&app, "crew_edit_certificate", json!({ "action": "update", "changes": [{ "id": before["id"], "number": "K-1", "expires": null }] }));
    let now = tool(&app, "crew_certificates", json!({ "id": before["id"] }));
    assert_eq!((&now["number"], &now["expires"]), (&json!("K-1"), &before["expires"]));
}

/// The tools name the built-in kinds in English, the screen in its own language.
#[test]
fn a_built_in_kind_keeps_its_name_and_is_not_added_twice() {
    let app = at(TODAY);
    let edit = |args: Value| tool(&app, "crew_edit_certificate_type", args);
    let name = |key: &str| rows(&call(&app, "state", json!({})), "types").iter().find(|t| t["key"] == key).unwrap()["name"].clone();
    for taken in ["Passport", "passport", "여권", "パスポート"] {
        assert!(tool_fault(&app, "crew_edit_certificate_type", json!({ "action": "add", "name": taken })).contains("already in use"), "{taken}");
    }
    assert!(tool_fault(&app, "crew_edit_certificate_type", json!({ "action": "update", "type": "Medical", "name": "Passport" })).contains("already in use"));
    edit(json!({ "action": "update", "type": "passport", "name": "Passport", "needed": "officers" }));
    assert_eq!(name("passport"), "여권");

    edit(json!({ "action": "update", "type": "Passport", "name": "여권 원본" }));
    assert_eq!(name("passport"), "여권 원본");
    edit(json!({ "action": "update", "type": "여권 원본", "name": "Passport" }));
    assert_eq!(name("passport"), "Passport");
    edit(json!({ "action": "add", "name": "crane" }));
    assert_eq!(edit(json!({ "action": "update", "type": "crane", "name": "Crane" }))["name"], "Crane");
}

#[test]
fn a_sheet_takes_only_what_narrows_it() {
    let app = sampled(TODAY);
    for args in [
        json!({ "kind": "people", "vessel": 1 }),
        json!({ "kind": "people", "filters": { "state": "past" } }),
        json!({ "kind": "board", "filters": { "nation": "KR" } }),
    ] {
        assert!(tool_fault(&app, "crew_document", args.clone()).contains("takes no"), "{args}");
    }
    for args in [
        json!({ "kind": "people", "rank": "master", "filters": { "q": "P0" } }),
        json!({ "kind": "board", "filters": { "vessel": 1, "rank": "ab" } }),
        json!({ "kind": "certificates", "vessel": 1, "filters": { "within": "3", "class": "officer" } }),
    ] {
        tool(&app, "crew_document", args);
    }
}

#[test]
fn a_list_that_is_cut_says_how_long_it_is() {
    let app = at(TODAY);
    person(&app, "가", "ab");
    let c = app.db().unwrap();
    for i in 0..230 {
        c.execute("INSERT INTO people (code, name, rank) VALUES (?1, ?1, 'ab')", [format!("Q{i:05}")]).unwrap();
        let p = c.last_insert_rowid();
        c.execute("INSERT INTO certs (person_id, type_id, expires) SELECT ?1, id, '2026-07-10' FROM cert_types WHERE key = 'passport'", [p]).unwrap();
        c.execute("INSERT INTO stints (person_id, person_name, person_code, vessel_name, rank, seat, on_date, off_date, status) VALUES (?1, 'x', 'x', '없는 배', 'ab', 1, '2026-01-01', '2026-02-01', 'done')", [p]).unwrap();
    }
    let gone = tool(&app, "crew_rotation", json!({ "from": "2026-01-01" }));
    assert_eq!((rows(&gone, "seats_gone").len(), &gone["total_seats_gone"]), (200, &json!(230)));
    let out = tools::call(&app, "crew_todos", &json!({}), None, false).unwrap();
    assert_eq!((rows(&out["result"], "items").len(), &out["result"]["total"]), (200, &json!(230)));
    assert!(out["summary"].as_str().unwrap().starts_with("230 "), "{}", out["summary"]);
}

#[test]
fn the_rotation_tool_keeps_the_past_of_what_was_deleted() {
    let app = at(TODAY);
    let (v, w) = (ship(&app, "A"), ship(&app, "B"));
    for (name, ship, seat) in [("가", v, 1), ("나", w, 2)] {
        let id = aboard(&app, person(&app, name, "ab"), ship, "ab", seat, "2026-03-01", None);
        let rev = stint(&app, id)["rev"].clone();
        saved(&app, "stint.off", json!({ "id": id, "rev": rev, "date": "2026-06-01" }));
    }
    allowed(&app, "crew_edit_vessel", json!({ "action": "delete", "vessel": "A" }));
    tool(&app, "crew_edit_vessel", json!({ "action": "update", "vessel": "B", "seats": { "ab": 1 } }));

    let gone = tool(&app, "crew_rotation", json!({ "from": "2026-01-01" }));
    let found: Vec<_> = rows(&gone, "seats_gone").iter().map(|s| (s["person"].as_str().unwrap(), s["vessel"].as_str().unwrap(), s["left_on"].as_str().unwrap())).collect();
    assert_eq!(found, [("가", "A", "2026-06-01"), ("나", "B", "2026-06-01")]);
    assert!(rows(&tool(&app, "crew_rotation", json!({})), "seats_gone").is_empty());
    assert_eq!(rows(&tool(&app, "crew_rotation", json!({ "vessel": "B", "to": TODAY })), "seats_gone").len(), 1);
}

#[test]
fn tools_read_and_write_what_the_screen_does() {
    let app = at(TODAY);
    assert_eq!(tool(&app, "crew_sample", json!({ "action": "load" }))["people"], 42);
    let all = tool(&app, "crew_overview", json!({}));
    assert_eq!((&all["aboard"], &all["vacant_seats"], &all["expiring_total"]), (&json!(33), &json!(1), &json!(14)));
    assert_eq!(tool(&app, "crew_rotation", json!({}))["total_seats"], 34);
    let past = tool(&app, "crew_rotation", json!({ "vessel": "예시1호", "rank": "officer1", "from": "2025-01-01" }));
    assert!(past["seats"][0]["vacant_now"] == true && !rows(&past["seats"][0], "stays").is_empty());
    assert_eq!(tool(&app, "crew_certificates", json!({ "within": "1" }))["total"], 14);
    assert_eq!(rows(&tool(&app, "crew_certificates", json!({ "stats": true })), "rows").len(), 11);
    let list = tool(&app, "crew_people", json!({ "status": "idle" }));
    assert_eq!(list["total"], 7);
    assert!(list["people"][0]["mobile"].is_null(), "contacts only for one person");
    let one = tool(&app, "crew_people", json!({ "person": "P000001" }));
    assert_eq!((&one["code"], &one["mobile"]), (&json!("P000001"), &json!("")));
    assert_eq!(tool(&app, "crew_candidates", json!({ "vessel": 1, "rank": "officer2", "on": "2026-07-25" }))["total"], 2);

    let code = tool(&app, "crew_edit_person", json!({ "action": "add", "name": "홍가나", "rank": "officer3", "nationality": "Philippines" }))["code"].clone();
    assert_eq!(tool(&app, "crew_people", json!({ "person": code }))["nationality"], "PH");
    assert!(tool_fault(&app, "crew_edit_person", json!({ "action": "add", "name": "이름만" })).contains("needs `rank`"));
    let paper = |expires: &str| {
        tool(&app, "crew_edit_certificate", json!({ "action": "add", "certificates": [{ "person": code, "type": "Passport", "expires": expires }] }))["saved"][0]["how"].clone()
    };
    assert_eq!([paper("2027-01-01"), paper("2027-01-01"), paper("2032-01-01")], ["added", "there already", "renewed"]);
    let two =
        json!({ "action": "add", "certificates": [{ "person": code, "type": "medical", "expires": "2030-01-01" }, { "person": "없는 사람", "type": "medical" }] });
    tool_fault(&app, "crew_edit_certificate", two);
    assert_eq!(tool(&app, "crew_certificates", json!({ "q": code }))["total"], 1, "all or none");
    assert!(tool_fault(&app, "crew_edit_certificate", json!({ "action": "add", "certificates": [{ "person": code, "type": "Forklift" }] })).contains("Forklift"));

    let plan = tool(&app, "crew_suggest_plan", json!({}));
    assert_eq!((&plan["saved"], &call(&app, "carry.list", json!({}))["groups"][0]["n"]), (&json!(false), &json!(2)));
    let made = tool(
        &app,
        "crew_edit_rotation",
        json!({ "action": "plan", "changes": [{ "vessel": "예시 2호", "rank": "officer3", "leaves": "2026-08-17", "person": code, "on": "2026-08-17", "due": "2027-02-01" }] }),
    );
    assert!(rows(&made, "warnings").len() >= 3, "{made}");
    let row = rows(&call(&app, "board", json!({ "vessel": 2, "rank": "officer3" })), "rows")[0].clone();
    assert_eq!((&row["next"]["code"], &row["next"]["on"]), (&code, &json!("2026-08-17")));
    tool(&app, "crew_edit_rotation", json!({ "action": "plan", "changes": [{ "vessel": 2, "rank": "officer3", "on": "2026-08-20" }] }));
    assert_eq!(call(&app, "board", json!({ "vessel": 2, "rank": "officer3" }))["rows"][0]["next"]["due"], "2027-02-01", "what is left out stays");

    let out = tools::call(&app, "crew_document", &json!({ "kind": "notice", "vessel": "예시 1호" }), None, false).unwrap();
    assert!(app.env().data.join(out["files"][0].as_str().unwrap()).is_file());
    let out = tools::call(&app, "crew_document", &json!({ "kind": "certificates", "filters": { "type": "Passport" } }), None, true).unwrap();
    assert!(out["files"].is_null() && std::path::Path::new(out["result"]["paths"][0].as_str().unwrap()).is_absolute());
    assert!(!tool(&app, "crew_edit_vessel", json!({ "action": "update", "vessel": 1, "seats": { "ab": 4 } }))["seats"].is_null());
    assert!(tool_fault(&app, "crew_nothing", json!({})).contains("unknown tool"));
}

#[test]
fn a_card_holds_only_while_nothing_changed() {
    let app = sampled(TODAY);
    let args = json!({ "action": "change", "vessel": "예시 1호" });
    let card = |args: &Value| app.handle("tool_card", &json!({ "name": "crew_edit_rotation", "args": args, "lang": "ko" })).unwrap();
    let run = |stamp: Value| app.handle("tool", &json!({ "name": "crew_edit_rotation", "args": args, "stamp": stamp }));
    let first = card(&args);
    assert_eq!((&first["title"], &first["rows"][0]), (&json!("교대 하기"), &json!({ "label": "배", "value": "예시 1호" })));
    assert_eq!(call(&app, "carry.list", json!({}))["groups"][0]["n"], 2, "the card does nothing");
    assert!(run(Value::Null).unwrap_err().1.contains("approval"));
    // Somebody moves the day after the card was shown.
    let group = call(&app, "carry.list", json!({}))["groups"][0].clone();
    let one = &group["items"][0];
    saved(&app, "stint.save", json!({ "id": one["stint_id"], "due": "2027-03-01" }));
    assert!(run(first["stamp"].clone()).unwrap_err().1.contains("changed after"));
    run(card(&args)["stamp"].clone()).unwrap();
    assert!(rows(&call(&app, "carry.list", json!({})), "groups").is_empty());
    assert!(tools::call(&app, "crew_edit_rotation", &args, None, true).unwrap_err().1.contains("inside the app"));
    // What cannot be done gets no card.
    let used = json!({ "name": "crew_edit_vessel", "args": { "action": "delete", "vessel": 1 }, "lang": "ko" });
    assert!(app.handle("tool_card", &used).is_err());
    let idle = rows(&call(&app, "people", json!({ "status": "idle" })), "rows")[0].clone();
    let args = json!({ "action": "delete", "person": idle["code"] });
    let card = app.handle("tool_card", &json!({ "name": "crew_edit_person", "args": args, "lang": "ko" })).unwrap();
    assert!(call(&app, "person", json!({ "id": idle["id"] })).is_object());
    app.handle("tool", &json!({ "name": "crew_edit_person", "args": args, "stamp": card["stamp"] })).unwrap();
    assert_eq!(fault(&app, "person", json!({ "id": idle["id"] })), "error.gone");
}

#[test]
fn the_server_outside_lists_and_calls() {
    let server = Server(at(TODAY));
    let ask = |method: &str, params: Value| {
        server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params })).unwrap()["result"].clone()
    };
    assert_eq!(ask("tools/list", json!({}))["tools"].as_array().unwrap().len(), 18);
    let out = ask("tools/call", json!({ "name": "crew_sample", "arguments": { "action": "clear" } }));
    assert_eq!(out["isError"], true);
    let out = ask("tools/call", json!({ "name": "crew_overview", "arguments": {} }));
    assert!(out["content"][0]["text"].as_str().unwrap().starts_with("0 aboard"));
}

// ---------- the process ----------
#[test]
fn every_method_is_there() {
    let app = at(TODAY);
    for m in crate::app::METHODS {
        if let Err(Fault(code, _)) = app.call(m, &json!({})) {
            assert_ne!(code, crate::rpc::NOT_FOUND, "{m}");
        }
    }
    assert_eq!(app.call("nothing", &json!({})).unwrap_err().0, crate::rpc::NOT_FOUND);
}

#[test]
fn reads_the_variables_of_both_apps() {
    let read = |key: &str| (key == "TTING_OS_LANG").then(|| "ko".to_string());
    assert_eq!(find_app_env("LANG", read).as_deref(), Some("ko"));
    assert_eq!(find_app_env("PLUGIN_DIR", read), None);
}

#[test]
fn the_sample_has_a_name_for_everyone_in_every_language() {
    let texts = App::test("en").env().texts;
    for lang in LANGS {
        let n = |k: &str| texts.list(lang, k).iter().collect::<HashSet<_>>().len();
        assert_eq!([n("sample.people"), n("sample.agencies")], [42, 3], "{lang}");
        assert!(n("sample.past") >= 17, "{lang}: one for each seat");
    }
}

/// A list saved here can be read back without the AI, in every language.
#[test]
fn own_headings_are_known() {
    let texts = App::test("en").env().texts;
    for lang in crate::LANGS {
        for key in ["code", "name", "rank", "agency", "nationality", "vessel", "on", "due", "type", "issued", "expires", "number"] {
            let head = texts.t(lang, &format!("col.{key}"), &[]);
            assert_eq!(crate::words::column(&head), Some(key), "{lang} {key} {head}");
        }
    }
}

// ---------- what the first review found ----------
#[test]
fn who_leaves_with_nobody_after_them_is_in_sight() {
    let app = at(TODAY);
    let v = ship(&app, "A");
    let on = |name: &str, rank: &str, due: Option<&str>| aboard(&app, person(&app, name, rank), v, rank, 1, "2026-03-01", due);
    let (a, b) = (on("가", "master", Some("2026-07-28")), on("나", "officer1", Some("2026-08-18")));
    on("다", "officer2", None);
    on("라", "officer3", Some("2026-12-01"));
    let today = call(&app, "today", json!({}));
    assert_eq!((&today["numbers"]["rotate"], &today["numbers"]["alone"]), (&json!(1), &json!(1)));
    let said: Vec<(&Value, &Value, &Value)> = rows(&today["todo"], "items").iter().map(|i| (&i["key"], &i["act"], &i["left"])).collect();
    let (ka, kb) = (json!(format!("n{a}")), json!(format!("n{b}")));
    let act = json!("set_next");
    assert_eq!(said, [(&ka, &act, &json!(21)), (&kb, &act, &json!(42))]);
    each(&today, "alone", "vessel_id vessel on left n stint_id");
    assert_eq!(rows(&today, "alone").iter().map(|g| &g["on"]).collect::<Vec<_>>(), ["2026-07-28", "2026-08-18"]);
    let board = call(&app, "board", json!({}));
    let alone: Vec<&Value> = rows(&board, "rows").iter().filter(|r| r["stint"]["alone"] == true).map(|r| &r["rank"]).collect();
    assert_eq!(alone, ["master", "officer1"]);

    answers(&app, |p| json!({ "items": [{ "key": given(p)["items"][0]["key"], "text": "2026-07-28 전에 다음 선장을 정해요" }] }));
    assert_eq!(call(&app, "todo.make", json!({}))["items"][0]["text"], "2026-07-28 전에 다음 선장을 정해요");
    next(&app, a, person(&app, "마", "master"), "2026-07-28", None);
    let today = call(&app, "today", json!({}));
    assert_eq!((&today["numbers"]["rotate"], &today["numbers"]["alone"]), (&json!(1), &json!(0)));
    assert_eq!(rows(&today["todo"], "items").iter().map(|i| &i["key"]).collect::<Vec<_>>(), [&kb]);
}

#[test]
fn somebody_of_the_rank_who_lacks_papers_is_shown_but_not_planned() {
    let app = at(TODAY);
    let v = ship(&app, "A");
    aboard(&app, person(&app, "가", "officer1"), v, "officer1", 1, "2026-03-01", Some("2026-07-28"));
    let bare = saved(&app, "person.save", json!({ "name": "나", "rank": "officer1" }))["id"].clone();
    cert(&app, bare.as_i64().unwrap(), "license", "2025-01-01", "2030-01-01");
    person(&app, "다", "officer2");
    let ask = |any: bool| call(&app, "candidates", json!({ "vessel_id": v, "rank": "officer1", "seat": 1, "on": "2026-07-28", "any_rank": any }));
    assert_eq!((&ask(false)["rows"][0]["person_id"], rows(&ask(false), "rows").len()), (&bare, 1));
    assert_eq!(rows(&ask(true), "rows").len(), 2);
    let plan = call(&app, "plan.seats", json!({ "days": 30 }));
    let item = rows(&plan, "groups").iter().flat_map(|g| rows(g, "items")).find(|i| i["rank"] == "officer1").unwrap();
    assert!(item["person_id"].is_null());
    assert_eq!((&item["options"][0]["level"], &item["options"][0]["lacks"]), (&json!("bad"), &json!(["여권", "선원수첩", "신체검사", "근로계약"])));
    let said = tool(&app, "crew_suggest_plan", json!({ "days": 30 })).to_string();
    assert!(said.contains("Passport") && said.contains("P000002"), "{said}");
    // The model is not offered them, and what it says of them is not taken.
    let asked = answers(&app, |p| {
        let row = |s: &Value| json!({ "seat": s["id"], "code": "P000002", "date": s["suggested_date"], "reason": "" });
        json!({ "rows": rows(&given(p), "seats").iter().map(row).collect::<Vec<_>>() })
    });
    let better = person(&app, "라", "officer1");
    cert(&app, better, "contract", "2026-07-01", "2027-06-30");
    let plan = call(&app, "plan.make", json!({ "days": 30 }));
    let item = rows(&plan, "groups").iter().flat_map(|g| rows(g, "items")).find(|i| i["rank"] == "officer1").unwrap();
    assert_eq!(item["person_id"], better);
    assert_eq!(rows(item, "options").iter().map(|o| &o["level"]).collect::<Vec<_>>(), ["ok", "bad"]);
    assert!(!lock(&asked)[0].to_string().contains("P000002"));
}

#[test]
fn a_plan_says_since_when_somebody_without_a_day_is_aboard() {
    let app = at(TODAY);
    let v = ship(&app, "A");
    aboard(&app, person(&app, "가", "master"), v, "master", 1, "2025-09-01", None);
    let plan = call(&app, "plan.seats", json!({ "days": 30 }));
    let item = rows(&plan, "groups").iter().flat_map(|g| rows(g, "items")).find(|i| i["rank"] == "master").unwrap();
    assert_eq!((&item["off_due"], &item["off_on"], &item["on"]), (&Value::Null, &json!("2025-09-01"), &json!(TODAY)));
}

#[test]
fn common_english_names_are_the_kinds_that_are_there() {
    let texts = App::test("ko").env().texts;
    for (key, names) in [
        ("license", "Certificate of Competency|Certificate of Competency (COC)|COC|License|Officer's Licence|Certificate of Competence|National License"),
        ("radio", "GMDSS|GMDSS GOC|GMDSS General Operator's Certificate|General Operator Certificate|GOC|Radio Operator's License"),
        ("passport", "Passport|PASSPORT|International Passport|Passport (PPT)"),
        ("seaman_book", "Seaman's Book|Seaman Book|Seafarer's Book|Seafarer's Identity Document|SID|Seafarer’s Identification and Record Book|SIRB|Continuous Discharge Certificate|CDC|Discharge Book"),
        ("medical", "Medical|Medical Certificate|Medical Examination|Medical Fitness Certificate|Seafarer's Medical Certificate|Certificate of Medical Fitness|Health Certificate|PEME|Medical Check-up"),
        ("contract", "Contract of Employment|Employment Contract|Seafarer's Employment Agreement|Seafarers Employment Agreement (SEA)|SEA|Crew Contract|Seafarer Employment Contract|Labour Contract"),
        ("safety", "Basic Safety Training|Basic Safety|BST|STCW Basic Safety Training|Basic Training|Basic Safety Training Certificate|Certificate of Proficiency in Basic Safety Training"),
        ("rights", "Seafarer's Labor · HumanRights|Seafarer's Labour and Human Rights|Human Rights Training|Labor & Human Rights Training|Human Rights"),
        ("alcohol", "Drug & Alcohol Test|Drug and Alcohol Test|Drug/Alcohol Test|Alcohol & Drug Test|D&A Test|D & A|Drug Test|Alcohol Test"),
        ("chemical", "Chemical Test|Chemical Substance Test|Chemical Exposure Test"),
        ("appointment", "Letter of Appointment|Appointment Letter|Appointment|Certificate of Appointment"),
    ] {
        for name in names.split('|') {
            assert_eq!(crate::words::type_key(&texts, name), Some(key), "{name}");
        }
    }
    for other in ["Medical First Aid", "Medical Care", "Forklift", "Certificate", "Advanced Fire Fighting", "Ship Security Officer", "Yellow Fever"] {
        assert_eq!(crate::words::type_key(&texts, other), None, "{other}");
    }
}

#[test]
fn the_assistant_looks_after_the_kinds_of_paper() {
    let app = sampled(TODAY);
    let list = || tool(&app, "crew_certificate_types", json!({}))["types"].clone();
    let find = |name: &str| list().as_array().unwrap().iter().find(|t| t["name"] == name).cloned();
    assert_eq!(find("Passport").unwrap()["used"], true);
    tool(&app, "crew_edit_certificate_type", json!({ "action": "add", "name": "Forklift", "kind": "training", "needed": "officers" }));
    let made = find("Forklift").unwrap();
    assert_eq!((&made["kind"], &made["needed"], &made["used"]), (&json!("training"), &json!("officers"), &json!(false)));
    tool(&app, "crew_edit_certificate_type", json!({ "action": "update", "type": "Forklift", "name": "Crane", "needed": "none" }));
    let now = find("Crane").unwrap();
    assert_eq!((&now["id"], &now["kind"], &now["needed"]), (&made["id"], &json!("training"), &json!("none")));
    assert!(tool_fault(&app, "crew_edit_certificate_type", json!({ "action": "update", "type": "Unknown", "needed": "all" })).contains("Crane"));
    assert!(tool_fault(&app, "crew_edit_certificate_type", json!({ "action": "add", "name": "Crane" })).starts_with("name: "));
    let card = |name: &str| app.handle("tool_card", &json!({ "name": "crew_edit_certificate_type", "args": { "action": "delete", "type": name }, "lang": "ko" }));
    assert!(card("Passport").is_err(), "in use");
    let shown = card("Crane").unwrap();
    assert_eq!((&shown["title"], &shown["rows"][0]["value"]), (&json!("자격이름 지우기"), &json!("Crane")));
    assert!(find("Crane").is_some());
    app.handle("tool", &json!({ "name": "crew_edit_certificate_type", "args": { "action": "delete", "type": "Crane" }, "stamp": shown["stamp"] })).unwrap();
    assert!(find("Crane").is_none());
}

#[test]
fn a_ship_says_whether_it_can_go() {
    let app = at(TODAY);
    let (v, w) = (ship(&app, "A"), ship(&app, "B"));
    saved(&app, "next.set", json!({ "vessel_id": v, "rank": "master", "seat": 1, "person_id": person(&app, "가", "master"), "on": "2026-08-01", "force": true }));
    let state = call(&app, "state", json!({}));
    let used = |id: i64| rows(&state, "vessels").iter().find(|s| s["id"] == id).unwrap()["used"].clone();
    assert_eq!([used(v), used(w)], [json!(true), json!(false)]);
}

// ---------- what a review found ----------
#[test]
fn undo_stops_when_something_new_hangs_on_what_it_would_remove() {
    let app = at(TODAY);
    let refused = |made: &Value| assert_eq!(fault(&app, "undo", json!({ "token": made["undo"] })), "bad.undo_changed", "{made}");
    let p = saved(&app, "person.save", json!({ "name": "가", "rank": "master" }));
    let v = saved(&app, "vessel.save", json!({ "name": "A" }));
    let t = saved(&app, "type.save", json!({ "name": "지게차", "kind": "training", "needed": "none" }));
    let c = saved(&app, "cert.save", json!({ "person_id": p["id"], "type_id": t["id"], "expires": "2027-01-01" }));
    refused(&p);
    refused(&t);
    let copy = saved(&app, "copy.add", json!({ "cert_id": c["id"], "tokens": [send(&app, "a.pdf", b"%PDF-1.7")] }));
    refused(&c);
    let s = saved(
        &app,
        "stint.add",
        json!({ "person_id": p["id"], "vessel_id": v["id"], "rank": "master", "seat": 1, "on": "2026-03-01", "force": true }),
    );
    refused(&v);
    assert_eq!(rows(&call(&app, "cert", json!({ "id": c["id"] })), "copies").len(), 1);
    // From the last to the first, all of it goes.
    for made in [&s, &copy, &c, &t, &v, &p] {
        saved(&app, "undo", json!({ "token": made["undo"] }));
    }
    assert_eq!(call(&app, "state", json!({}))["empty"], true);
}

#[test]
fn the_assistant_moves_the_day_and_who_follows() {
    let app = at(TODAY);
    let v = ship(&app, "A");
    let (p, q) = (person(&app, "가", "master"), person(&app, "나", "master"));
    let a = aboard(&app, p, v, "master", 1, "2026-03-01", Some("2027-02-01"));
    let n = next(&app, a, q, "2027-02-01", Some("2027-08-01"));
    tool(
        &app,
        "crew_edit_rotation",
        json!({ "action": "plan", "changes": [{ "vessel": v, "rank": "master", "leaves": "2027-02-10", "move_next": true, "due": "2027-08-10" }] }),
    );
    assert_eq!(
        (&stint(&app, a)["due"], &stint(&app, n)["on"], &stint(&app, n)["due"]),
        (&json!("2027-02-10"), &json!("2027-02-10"), &json!("2027-08-10"))
    );
}

#[test]
fn one_birthday_in_the_file_is_for_every_line_of_that_name() {
    let count = |born: [&str; 3]| {
        let app = at(TODAY);
        let line = |b: &str, kind: &str| format!("홍가나\t선장\t{b}\t{kind}\t2030-01-01\n");
        let text = format!("이름\t직책\t생년월일\t자격\t만료일\n{}{}{}", line(born[0], "여권"), line(born[1], "신체검사"), line(born[2], "선원수첩"));
        let read = read(&app, &text)["rows"].clone();
        let n = saved(&app, "read.save", json!({ "rows": read }))["people"].as_i64().unwrap();
        assert_eq!(call(&app, "state", json!({}))["counts"]["people"], n);
        n
    };
    assert_eq!(count(["1980-05-05", "", ""]), 1);
    assert_eq!(count(["", "", "1980-05-05"]), 1);
    assert_eq!(count(["1980-05-05", "1990-01-01", ""]), 3);
}

#[test]
fn of_several_renewals_only_the_last_counts() {
    for order in [["2027-12-31", "2028-12-31"], ["2028-12-31", "2027-12-31"]] {
        for had in [true, false] {
            let app = at(TODAY);
            let p = saved(&app, "person.save", json!({ "name": "가", "rank": "master" }))["id"].as_i64().unwrap();
            if had {
                cert(&app, p, "medical", "2025-12-31", "2026-12-31");
            }
            let text = format!("이름\t직책\t자격\t만료일\n가\t선장\t신체검사\t{}\n가\t선장\t신체검사\t{}\n", order[0], order[1]);
            let read = read(&app, &text)["rows"].clone();
            assert_eq!(saved(&app, "read.save", json!({ "rows": read }))["certs"], 2);
            let now = call(&app, "certs", json!({ "type": type_id(&app, "medical") }));
            assert_eq!((&now["total"], &now["rows"][0]["expires"]), (&json!(1), &json!("2028-12-31")), "{order:?} {had}");
            let before = call(&app, "cert", json!({ "id": now["rows"][0]["id"] }))["history"].clone();
            let before: Vec<&Value> = before.as_array().unwrap().iter().map(|h| &h["expires"]).collect();
            assert_eq!(before, if had { vec!["2027-12-31", "2026-12-31"] } else { vec!["2027-12-31"] });
        }
    }
}

#[test]
fn the_assistant_does_not_put_an_old_paper_on_top() {
    let app = at(TODAY);
    let p = saved(&app, "person.save", json!({ "name": "가", "rank": "master" }));
    cert(&app, p["id"].as_i64().unwrap(), "passport", "2021-01-01", "2031-01-01");
    let put = |more: Value| {
        let mut c = json!({ "person": p["code"], "type": "Passport", "expires": "2024-01-01" });
        c.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        tool(&app, "crew_edit_certificate", json!({ "action": "add", "certificates": [c] }))["saved"][0].clone()
    };
    let total = || call(&app, "certs", json!({ "type": type_id(&app, "passport") }))["total"].clone();
    let said = put(json!({}));
    assert!(said["id"].is_null() && said["there"]["expires"] == "2031-01-01" && said["how"].as_str().unwrap().contains("separate"), "{said}");
    assert_eq!(total(), 1);
    assert_eq!(put(json!({ "separate": true }))["how"], "added");
    assert_eq!(total(), 2);
}

#[test]
fn a_paper_removed_from_the_middle_hands_on_its_place() {
    let app = at(TODAY);
    let p = person(&app, "가", "master");
    let renew = |id: &Value, e: &str| saved(&app, "cert.renew", json!({ "id": id, "expires": e }))["id"].clone();
    let a = json!(cert(&app, p, "safety", "2024-01-01", "2025-01-01"));
    let b = renew(&a, "2026-01-01");
    let c = renew(&b, "2027-01-01");
    let total = || call(&app, "certs", json!({ "type": type_id(&app, "safety") }))["total"].clone();
    let before = || {
        let h = call(&app, "cert", json!({ "id": c }))["history"].clone();
        h.as_array().unwrap().iter().map(|h| h["id"].clone()).collect::<Vec<_>>()
    };
    let gone = saved(&app, "cert.delete", json!({ "id": b }));
    assert_eq!((total(), before()), (json!(1), vec![a.clone()]));
    saved(&app, "undo", json!({ "token": gone["undo"] }));
    assert_eq!((total(), before()), (json!(1), vec![b, a]));
}

#[test]
fn earlier_papers_go_where_the_renewed_one_goes() {
    let app = at(TODAY);
    let (p, q) = (person(&app, "가", "master"), person(&app, "나", "master"));
    let a = cert(&app, p, "safety", "2024-01-01", "2025-01-01");
    let b = saved(&app, "cert.renew", json!({ "id": a, "expires": "2026-01-01" }))["id"].clone();
    let c = saved(&app, "cert.renew", json!({ "id": b, "expires": "2027-01-01" }))["id"].clone();
    let one = |id: &Value| call(&app, "cert", json!({ "id": id }));
    let moved = saved(&app, "cert.save", json!({ "id": c, "person_id": q, "type_id": type_id(&app, "rights") }));
    assert_eq!(one(&c)["history"].as_array().map(Vec::len), Some(2));
    for id in [&json!(a), &b, &c] {
        assert_eq!((&one(id)["person_id"], &one(id)["type_id"]), (&json!(q), &json!(type_id(&app, "rights"))));
    }
    saved(&app, "undo", json!({ "token": moved["undo"] }));
    for id in [&json!(a), &b, &c] {
        assert_eq!((&one(id)["person_id"], &one(id)["type_id"]), (&json!(p), &json!(type_id(&app, "safety"))));
    }
}

#[test]
fn stays_on_a_ship_that_was_not_added_are_told() {
    let app = at(TODAY);
    let text = "이름\t직책\t선박\t승선일\t자격\t만료일\n가\t선장\t새 배\t2026-05-01\t여권\t2030-01-01\n가\t선장\t새 배\t2026-05-01\t신체검사\t2027-01-01\n나\t갑판수\t다른 배\t2026-05-01\t여권\t2030-01-01\n";
    let mut lines = read(&app, text)["rows"].clone();
    let out = saved(&app, "read.save", json!({ "rows": lines }));
    assert_eq!((&out["people"], &out["left"]), (&json!(2), &json!({ "n": 2, "vessels": ["새 배", "다른 배"] })));
    saved(&app, "undo", json!({ "token": out["undo"] }));
    for r in lines.as_array_mut().unwrap() {
        r["new_vessel_ok"] = json!(true);
    }
    assert_eq!(saved(&app, "read.save", json!({ "rows": lines }))["left"], json!({ "n": 0, "vessels": [] }));
}

#[test]
fn a_title_above_the_headings_does_not_choose_the_delimiter() {
    let app = at(TODAY);
    for by in [",", ";", "\t", "|"] {
        for top in ["Crew list 2026\n", "\n", "\n\n", "Crew list, as of today\n", ""] {
            let text = format!("{top}Name,Rank,Expiry\nKim,Master,2027-01-01\nLee,Bosun,2027-02-01\n")
                .replace("list,", "list\u{1}")
                .replace(',', by)
                .replace('\u{1}', ",");
            for out in [call(&app, "read", json!({ "token": send(&app, "a.csv", text.as_bytes()) })), read(&app, &text)] {
                assert_eq!(
                    (&out["n"], &out["rows"][0]["name"], &out["rows"][0]["rank"]),
                    (&json!(2), &json!("Kim"), &json!("master")),
                    "{text:?} {out}"
                );
            }
        }
    }
}

#[test]
fn a_term_of_years_and_months_is_both() {
    let term = |t: &str| dates::term(t, d(TODAY));
    for t in ["1년 6개월", "1년6개월", "1 year 6 months", "1 year and 6 months", "1年6か月", "1 año y 6 meses", "1 an et 6 mois", "1 ano e 6 meses"]
    {
        assert_eq!(term(t), Some(18), "{t}");
    }
    for t in ["12 months (1 year)", "1년(12개월)", "1 year (12 months)", "1년 12개월"] {
        assert_eq!(term(t), Some(12), "{t}");
    }
    let out =
        read(&at(TODAY), "이름\t직책\t자격\t발급일\t유효기간\n가\t선장\t신체검사\t2026-01-01\t1년 6개월\n나\t선장\t신체검사\t2026-01-01\t12개월\n");
    assert_eq!(out["rows"][0]["expires"], "2027-06-30", "{out}");
}

#[test]
fn a_paper_with_another_number_can_go_in_beside() {
    let app = at(TODAY);
    let p = saved(&app, "person.save", json!({ "name": "가", "rank": "master" }));
    let visa = saved(&app, "type.save", json!({ "name": "Visa", "kind": "paper", "needed": "none" }))["id"].clone();
    saved(&app, "cert.save", json!({ "person_id": p["id"], "type_id": visa, "expires": "2028-01-01", "number": "A1" }));
    let line = |number: &str| read(&app, &format!("이름\t직책\t자격\t번호\t만료일\n가\t선장\tVisa\t{number}\t2028-01-01\n"))["rows"][0].clone();
    assert_eq!((&line("a 1")["how"], &line("")["how"]), (&json!("same"), &json!("same")));
    let mut other = line("B2");
    assert_eq!((&other["how"], &other["pick"]), (&json!("twin"), &json!(false)));
    let put = |more: Value| {
        let mut c = json!({ "person": p["code"], "type": "Visa", "expires": "2028-01-01", "number": "C3" });
        c.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        tool(&app, "crew_edit_certificate", json!({ "action": "add", "certificates": [c] }))["saved"][0].clone()
    };
    let total = || call(&app, "certs", json!({ "type": visa }))["total"].clone();
    let said = put(json!({}));
    assert!(said["id"].is_null() && said["there"]["number"] == "A1" && said["how"].as_str().unwrap().contains("separate"), "{said}");
    other["pick"] = json!(true);
    assert_eq!(saved(&app, "read.save", json!({ "rows": [other] }))["certs"], 1);
    assert_eq!(total(), 2);
    assert_eq!(put(json!({ "separate": true }))["how"], "added");
    assert_eq!(total(), 3);
}

#[test]
fn what_stays_after_the_sample_is_no_sample() {
    let app = sampled(TODAY);
    let made_up = rows(&call(&app, "people", json!({})), "rows")[1]["id"].as_i64().unwrap();
    cert(&app, made_up, "appointment", "2026-01-01", "2027-01-01");
    let mine = person(&app, "가", "ab");
    saved(&app, "vessel.save", json!({ "id": 2, "seats": { "master": 2 } }));
    saved(&app, "stint.add", json!({ "person_id": mine, "vessel_id": 2, "rank": "master", "seat": 2, "on": "2026-05-01", "force": true }));
    let sample = || call(&app, "state", json!({}))["sample"].clone();
    let before = sample();
    let out = saved(&app, "sample.clear", json!({}));
    assert_eq!((sample(), &call(&app, "state", json!({}))["counts"]["people"]), (json!(0), &json!(2)));
    let left = app.db().unwrap().query_row("SELECT COUNT(*) FROM certs WHERE sample = 1", [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(left, 0);
    saved(&app, "undo", json!({ "token": out["undo"] }));
    assert_eq!(sample(), before);
    saved(&app, "sample.clear", json!({}));
    assert_eq!(saved(&app, "sample.load", json!({}))["people"], 42);
}

#[test]
fn a_plan_shows_who_leaves_before_the_next_one_joins() {
    let app = at("2026-12-20");
    let v = ship(&app, "A");
    let (p, q) = (person(&app, "내리는이", "master"), person(&app, "타는이", "master"));
    let a = aboard(&app, p, v, "master", 1, "2026-06-01", Some("2027-03-25"));
    next(&app, a, q, "2027-04-05", None);
    let page = |to: &str| {
        let out = call(&app, "doc.preview", json!({ "kind": "plan", "vessel": v, "from": "2027-01-01", "to": to, "company": "", "lang": "ko" }));
        let html = out["html"].as_str().unwrap().to_string();
        (out["empty"].clone(), html.split("<h2>교대 막대표").next().unwrap().to_string())
    };
    let (empty, html) = page("2027-03-31");
    assert_eq!(empty, false);
    assert!(
        html.contains("교대일 2027-03-25") && html.contains("내리는이") && html.contains("타는이 (2027-04-05)") && !html.contains("정하지 않음"),
        "{html}"
    );
    let (_, html) = page("2027-04-30");
    assert_eq!((html.matches("내리는이").count(), html.contains("교대일 2027-04-05")), (1, true), "once");
}

#[test]
fn a_notice_abroad_calls_people_as_its_table_does() {
    let app = at(TODAY);
    let v = ship(&app, "A");
    let (p, q) = (person(&app, "가", "master"), person(&app, "홍가나", "master"));
    let code = saved(&app, "person.save", json!({ "id": q, "name_en": "HONG Gana" }))["code"].clone();
    let code = code.as_str().map_or_else(|| call(&app, "person", json!({ "id": q }))["code"].as_str().unwrap().to_string(), String::from);
    let a = aboard(&app, p, v, "master", 1, "2026-03-01", None);
    next(&app, a, q, "2026-08-01", None);
    answers(&app, move |_| json!({ "text": format!("{code} joins the ship.") }));
    let text = |lang: &str| call(&app, "doc.notice_text", json!({ "vessel": v, "on": "2026-08-01", "place": "", "lang": lang }))["text"].clone();
    assert_eq!([text("en"), text("ko")], ["HONG Gana joins the ship.", "홍가나 joins the ship."]);
}

#[test]
fn a_long_name_keeps_its_ending() {
    use crate::files::clean;
    for (name, end) in
        [("가".repeat(125) + ".pdf", ".pdf"), ("a".repeat(400) + ".jpeg", ".jpeg"), ("😀".repeat(100) + ".html", ".html"), ("가".repeat(200), "가")]
    {
        let kept = clean(&name);
        assert!(kept.ends_with(end) && kept.len() <= 240 && kept.len() > 200, "{} {kept}", kept.len());
    }
    // What stands after the last dot of a long sentence is no ending.
    assert!(clean(&format!("a.{}", "가".repeat(200))).len() <= 240);
    assert_eq!(clean("증서 1.pdf"), "증서 1.pdf");
    let app = at(TODAY);
    let c = cert(&app, person(&app, "가", "master"), "safety", "2026-01-01", "2027-01-01");
    saved(&app, "copy.add", json!({ "cert_id": c, "tokens": [send(&app, &("가".repeat(125) + ".pdf"), b"%PDF-1.7")] }));
    let copy = call(&app, "cert", json!({ "id": c }))["copies"][0]["id"].clone();
    let out = call(&app, "copy.export", json!({ "id": copy }));
    assert!(out["name"].as_str().unwrap().ends_with(".pdf"), "{out}");
    assert!(app.env().data.join(out["file"].as_str().unwrap()).is_file());
}

#[test]
fn a_renewed_paper_of_the_sample_is_the_users_own() {
    let app = sampled(TODAY);
    let had = call(&app, "certs", json!({ "type": type_id(&app, "passport") }));
    let had = rows(&had, "rows");
    let (one, two) = (&had[0], &had[1]);
    saved(&app, "cert.renew", json!({ "id": one["id"], "issued": "2026-07-01", "expires": "2041-07-01", "number": "MINE1" }));
    let code = call(&app, "person", json!({ "id": two["person_id"] }))["code"].clone();
    let said = tool(
        &app,
        "crew_edit_certificate",
        json!({ "action": "add", "certificates": [{ "person": code, "type": "Passport", "expires": "2041-07-02", "number": "MINE2" }] }),
    );
    assert_eq!(said["saved"][0]["how"], "renewed", "{said}");
    let mine = || {
        let all = call(&app, "certs", json!({}));
        let mut now: Vec<String> =
            rows(&all, "rows").iter().filter_map(|c| c["number"].as_str().map(String::from)).filter(|n| n.starts_with("MINE")).collect();
        now.sort();
        now
    };
    let out = saved(&app, "sample.clear", json!({}));
    assert_eq!(mine(), ["MINE1", "MINE2"]);
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["sample"], &state["counts"]["people"]), (&json!(0), &json!(2)));
    saved(&app, "undo", json!({ "token": out["undo"] }));
    assert_eq!((mine().len(), &call(&app, "state", json!({}))["counts"]["people"]), (2, &json!(42)));
}

#[test]
fn a_line_that_another_line_renews_asks_to_be_looked_at() {
    let app = at(TODAY);
    let p = saved(&app, "person.save", json!({ "name": "가", "rank": "master" }))["id"].as_i64().unwrap();
    cert(&app, p, "medical", "2025-12-31", "2026-12-31");
    let looked = |lines: &[&str]| {
        let text = format!("이름\t직책\t자격\t번호\t만료일\n{}\n", lines.join("\n"));
        let all = read(&app, &text);
        let all = rows(&all, "rows");
        assert!(all.iter().all(|r| r["pick"] == true), "{all:?}");
        all.iter().map(|r| r["flags"] == json!(["expires"])).collect::<Vec<_>>()
    };
    // There already, in either order, with and without a kind that is known.
    assert_eq!(looked(&["가\t선장\t비자\tA1\t2027-05-01", "가\t선장\t비자\tB2\t2028-05-01"]), [true, false]);
    assert_eq!(looked(&["가\t선장\t여권\tB2\t2028-05-01", "가\t선장\t여권\tA1\t2027-05-01"]), [false, true]);
    assert_eq!(looked(&["가\t선장\t신체검사\tA1\t2027-12-31", "가\t선장\t신체검사\tB2\t2028-12-31"]), [true, false]);
    // New crew.
    assert_eq!(looked(&["나\t선장\t비자\tA1\t2027-05-01", "나\t선장\t비자\tB2\t2028-05-01"]), [true, false]);
    // The same day, another kind, another person.
    assert_eq!(looked(&["나\t선장\t비자\tA1\t2027-05-01", "나\t선장\t비자\tB2\t2027-05-01"]), [false, false]);
    assert_eq!(looked(&["나\t선장\t비자\tA1\t2027-05-01", "나\t선장\t여권\tB2\t2028-05-01"]), [false, false]);
    assert_eq!(looked(&["나\t선장\t비자\tA1\t2027-05-01", "다\t선장\t비자\tB2\t2028-05-01"]), [false, false]);
    // One that stays a paper of its own is not marked.
    assert_eq!(looked(&["나\t선장\t비자\tA1\t2027-05-01", "나\t선장\t비자\tB2\t2027-05-01", "나\t선장\t비자\tC3\t2028-05-01"]), [false, true, false]);
}

#[test]
fn two_renewals_of_one_day_both_count() {
    let app = at(TODAY);
    let p = saved(&app, "person.save", json!({ "name": "가", "rank": "master" }))["id"].as_i64().unwrap();
    cert(&app, p, "medical", "2025-12-31", "2026-12-31");
    let text = "이름\t직책\t자격\t번호\t만료일\n가\t선장\t신체검사\tA1\t2027-12-31\n가\t선장\t신체검사\tB2\t2027-12-31\n";
    let read = read(&app, text)["rows"].clone();
    saved(&app, "read.save", json!({ "rows": read }));
    let now = call(&app, "certs", json!({ "type": type_id(&app, "medical") }));
    let history: Vec<usize> = rows(&now, "rows").iter().map(|c| rows(&call(&app, "cert", json!({ "id": c["id"] })), "history").len()).collect();
    assert_eq!((history.len(), history.iter().sum::<usize>()), (2, 1));
    let first = rows(&now, "rows").iter().find(|c| c["number"] == "A1").unwrap();
    assert_eq!(rows(&call(&app, "cert", json!({ "id": first["id"] })), "history").len(), 1, "the first line renews");
}
