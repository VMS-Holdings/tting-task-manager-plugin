use crate::clock::typed;
use crate::guard::bench::{Bench, whys};
use crate::permits::{call, detail, list, span};
use crate::store::{self, Cx};
use plugin_kit::serde_json::{Value, json};

const DAY: &str = "2026-12-30T08:00";
const HOUR: i64 = 60 * 60_000;

fn set(more: Value) -> Value {
    let mut set = json!({ "type": "isolation", "title": "펌프 정비", "zone": "펌프실", "start": DAY, "end": "12:00", "holder": { "name": "윤하람" },
        "crew": [{ "name": "정예린" }], "points": [{ "name": "V-12 밸브", "energy": "valve" }] });
    set.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    set
}

fn ask(cx: &Cx, more: Value) -> Value {
    let r = call(cx, "permit.save", &json!({ "set": set(more) })).unwrap();
    assert!(r["record"].is_object(), "{r}");
    r["record"].clone()
}

fn see(cx: &Cx, p: &Value) -> Value {
    detail(cx, &json!({ "id": p["id"] })).unwrap()
}

/// Confirms every point and issues it, having seen `overlaps`.
fn issue(cx: &Cx, p: &Value, overlaps: Value) -> Value {
    for x in p["points"].as_array().unwrap() {
        call(cx, "permit.point", &json!({ "id": p["id"], "point": x["id"], "method": "tag", "by": { "name": "한도윤" } })).unwrap();
    }
    call(cx, "permit.issue", &json!({ "id": p["id"], "by": { "name": "한도윤" }, "checks": vec![true; 9], "overlaps": overlaps })).unwrap()
}

fn act(cx: &Cx, method: &str, p: &Value, more: Value) -> Value {
    let mut args = json!({ "id": p["id"], "by": { "name": "한도윤" } });
    args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    call(cx, method, &args).unwrap()
}

#[test]
fn an_end_not_after_the_start_is_the_next_day() {
    let hours = |start: &str, end: &str| span(start, end).map(|(a, b)| (b - a) / HOUR);
    assert_eq!(hours("2026-12-30T22:00", "02:00"), Some(4));
    assert_eq!(hours("2026-12-31T08:00", "08:00"), Some(24));
    assert_eq!((hours("2026-02-30T08:00", "10:00"), hours(DAY, "25:00")), (None, None));
    let b = Bench::new();
    let cx = &b.at(DAY);
    let long = call(cx, "permit.save", &json!({ "set": set(json!({ "end": "08:00" })) })).unwrap();
    assert_eq!(long["blocked"][0], json!({ "why": "block.too_long", "vars": { "hours": 12 } }));
    assert_eq!(ask(cx, json!({ "end": "20:00" }))["status"], "asked", "as long as the most there is");
    let mut open = set(json!({}));
    open.as_object_mut().unwrap().remove("end");
    let r = call(cx, "permit.save", &json!({ "set": open })).unwrap();
    assert_eq!(r["record"]["end"], typed("2026-12-30T12:00").unwrap());
}

/// The time zone is read once in a process, so the clock change is tried in another one.
#[test]
#[cfg(unix)]
fn a_night_with_a_clock_change_counts_real_hours() {
    let out = std::process::Command::new(std::env::current_exe().unwrap()).env("TZ", "America/New_York")
        .args(["--exact", "permits_tests::in_new_york", "--ignored"]).output().unwrap();
    assert!(out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"), "{}", String::from_utf8_lossy(&out.stdout));
}

#[test]
#[cfg(unix)]
#[ignore = "run by the test above in its own time zone"]
fn in_new_york() {
    let hours = |start: &str, end: &str| span(start, end).map(|(a, b)| (b - a) / HOUR);
    assert_eq!(hours("2026-03-07T22:00", "04:00"), Some(5));
    assert_eq!(hours("2026-10-31T22:00", "04:00"), Some(7));
}

#[test]
fn what_a_kind_asks_for_must_be_there() {
    let b = Bench::new();
    let cx = &b.at(DAY);
    let save = |more: Value| whys(&call(cx, "permit.save", &json!({ "set": set(more) })).unwrap());
    assert_eq!(save(json!({ "points": [] })), ["point_need"]);
    assert_eq!(save(json!({ "type": "confined", "extra": { "watch": "정예린" } })), ["extra"]);
    assert_eq!(save(json!({ "type": "high", "points": [], "extra": { "height": "4", "fall": "안전대" } })), Vec::<String>::new());
}

#[test]
fn issuing_names_everything_in_the_way() {
    let b = Bench::new();
    let cx = &b.at(DAY);
    let first = ask(cx, json!({}));
    assert!(issue(cx, &first, json!([]))["record"].is_object());
    let p = ask(cx, json!({ "zone": "기계실", "points": [{ "name": "v-12 밸브 " }, { "name": "E-04" }] }));
    let answer = call(&b.at("2026-12-30T12:00"), "permit.issue", &json!({ "id": p["id"], "by": p["holder"], "checks": [true] })).unwrap();
    assert_eq!(whys(&answer), ["points", "ended", "checks", "overlap", "same_person"]);
    assert_eq!((&answer["blocked"][2]["vars"]["n"], &answer["blocked"][3]["vars"]["nos"]), (&json!(3), &json!("P-0001")));
    assert_eq!(see(cx, &p)["overlaps"][0]["why"], "point");
    assert_eq!(whys(&issue(cx, &p, json!([]))), ["overlap"], "an overlap that came while the window was open");
    let ok = issue(cx, &p, json!([first["id"]]));
    assert_eq!((&ok["record"]["status"], &ok["record"]["issuer"]["name"]), (&json!("working"), &json!("한도윤")));
    assert!(call(cx, "permit.issue", &json!({ "id": p["id"], "rev": 1, "force": true })).unwrap()["conflict"].is_object());
}

#[test]
fn time_left_runs_out() {
    let b = Bench::new();
    let cx = &b.at(DAY);
    let p = ask(cx, json!({}));
    issue(cx, &p, json!([]));
    let at = |t: &str| see(&b.at(t), &p);
    let half = at("2026-12-30T10:00");
    assert_eq!((&half["left_ms"], &half["part"], &half["soon"]), (&json!(2 * HOUR), &json!(0.5), &json!(false)));
    assert_eq!(at("2026-12-30T07:00")["part"], 0.0);
    assert_eq!((&at("2026-12-30T10:59")["soon"], &at("2026-12-30T11:00")["soon"]), (&json!(false), &json!(true)));
    let over = at("2026-12-30T12:00");
    assert_eq!((&over["status"], &over["left_ms"], &over["can"]), (&json!("expired"), &json!(0), &json!(["return", "again"])));
    let after = &b.at("2026-12-30T12:00");
    assert_eq!(whys(&act(after, "permit.extend", &p, json!({ "rechecked": true, "end": "2026-12-30T14:00" }))), ["state"]);
    let shown = list(after, &json!({ "kind": "permit", "f": { "tile": "close" } })).unwrap();
    assert_eq!((&shown["total"], &shown["counts"]["working"]), (&json!(1), &json!(0)));
}

#[test]
fn readings_come_due_and_a_failed_one_stops_the_work() {
    let b = Bench::new();
    let cx = &b.at("2026-12-30T09:00");
    let p = ask(cx, json!({ "type": "confined", "extra": { "watch": "정예린", "rescue": "삼각대" }, "end": "15:00" }));
    issue(cx, &p, json!([]));
    let on_time = see(&b.at("2026-12-30T10:00"), &p);
    assert_eq!((&on_time["next_reading"], &on_time["reading_late"]), (&json!(typed("2026-12-30T10:00")), &json!(false)));
    let late = &b.at("2026-12-30T10:01");
    assert_eq!((&see(late, &p)["reading_late"], &see(late, &p)["status"]), (&json!(true), &json!("working")));
    let failed = act(late, "permit.read", &p, json!({ "ok": false, "value": "산소 17%" }))["record"].clone();
    assert_eq!((&failed["status"], &failed["pause"]["why"], &failed["pause"]["auto"], &failed["next_reading"]), (&json!("paused"), &json!("측정 실패"), &json!(true), &Value::Null));
    assert_eq!(whys(&act(late, "permit.resume", &p, json!({}))), ["reading", "recheck"]);
    act(late, "permit.read", &p, json!({ "ok": true, "value": "산소 20.8%" }));
    let again = act(&b.at("2026-12-30T10:30"), "permit.resume", &p, json!({ "rechecked": true }))["record"].clone();
    assert_eq!((&again["status"], &again["next_reading"]), (&json!("working"), &json!(typed("2026-12-30T11:30"))));
}

#[test]
fn extending_needs_the_first_issuer_and_a_later_end() {
    let b = Bench::new();
    let cx = &b.at(DAY);
    let p = ask(cx, json!({}));
    issue(cx, &p, json!([]));
    let no = act(cx, "permit.extend", &p, json!({ "by": { "name": "문가람" }, "end": "2026-12-30T12:00" }));
    assert_eq!(whys(&no), ["recheck", "issuer", "later"]);
    assert_eq!(whys(&act(cx, "permit.extend", &p, json!({ "rechecked": true, "end": "2026-12-30T20:01" }))), ["too_long"]);
    let ok = act(cx, "permit.extend", &p, json!({ "rechecked": true, "end": "2026-12-30T20:00" }));
    assert_eq!((&ok["record"]["extended"], &ok["record"]["end"]), (&json!(1), &json!(typed("2026-12-30T20:00"))));
}

#[test]
fn locks_hold_the_permit_and_a_shared_point_stays_locked() {
    let b = Bench::new();
    let cx = &b.at(DAY);
    let (p, other) = (ask(cx, json!({})), ask(cx, json!({ "zone": "옥상" })));
    issue(cx, &p, json!([]));
    issue(cx, &other, json!([p["id"]]));
    let worker = &p["crew"][0]["id"];
    assert_eq!(call(cx, "permit.lock", &json!({ "id": p["id"], "who": worker, "on": true })).unwrap_err().1, "error.required");
    call(cx, "permit.lock", &json!({ "id": p["id"], "who": worker, "on": true, "lock": "07" })).unwrap();
    assert_eq!(whys(&call(cx, "permit.save", &json!({ "id": p["id"], "set": { "crew": [] } })).unwrap()), ["lock_on"]);
    assert_eq!(whys(&call(cx, "permit.save", &json!({ "id": p["id"], "set": { "zone": "1동" } })).unwrap()), ["state"]);
    assert_eq!(whys(&act(cx, "permit.return", &p, json!({}))), ["locks"]);
    call(cx, "permit.lock", &json!({ "id": p["id"], "who": worker, "on": false })).unwrap();
    assert_eq!(act(cx, "permit.return", &p, json!({ "note": "정리함" }))["record"]["status"], "returned");
    assert_eq!(whys(&act(cx, "permit.close", &p, json!({ "by": p["holder"], "ok": true, "note": "돌려 봄" }))), ["same_person"]);
    let tried = act(cx, "permit.close", &p, json!({ "ok": false, "note": "소리가 남" }))["record"].clone();
    assert_eq!((&tried["status"], tried["tests"].as_array().unwrap().len()), (&json!("returned"), 1));
    let closed = act(cx, "permit.close", &p, json!({ "ok": true, "note": "정상" }))["record"].clone();
    assert_eq!((&closed["status"], &closed["points"][0]["shared"], &closed["points"][0]["ok"]), (&json!("closed"), &json!(true), &json!(true)));
    act(cx, "permit.return", &other, json!({}));
    act(cx, "permit.close", &other, json!({ "ok": true, "note": "정상" }));
    let free = see(cx, &p);
    assert_eq!((&free["points"][0]["shared"], &free["points"][0]["ok"]), (&json!(false), &json!(false)));
    assert_eq!(call(cx, "permit.archive", &json!({ "ids": [p["id"]] })).unwrap()["n"], 1);
}

#[test]
fn cancelling_frees_the_points_and_several_stop_at_once() {
    let b = Bench::new();
    let cx = &b.at(DAY);
    let (p, waiting) = (ask(cx, json!({})), ask(cx, json!({ "zone": "옥상", "points": [{ "name": "E-1" }] })));
    issue(cx, &p, json!([]));
    let stopped = call(cx, "permit.pause", &json!({ "ids": [p["id"], waiting["id"]], "why": "비가 옴" })).unwrap();
    assert_eq!((&stopped["n"], &stopped["failed"][0]["no"]), (&json!(1), &json!("P-0002")));
    call(cx, "permit.point", &json!({ "id": waiting["id"], "point": "p1", "method": "dead", "by": { "name": "한도윤" } })).unwrap();
    assert_eq!(call(cx, "permit.cancel", &json!({ "id": waiting["id"] })).unwrap_err().1, "error.required");
    let gone = act(cx, "permit.cancel", &waiting, json!({ "why": "미룸" }))["record"].clone();
    assert_eq!((&gone["status"], &gone["points"][0]["ok"]), (&json!("cancelled"), &json!(false)));
    let again = call(cx, "permit.again", &json!({ "id": p["id"] })).unwrap()["set"].clone();
    assert!(call(cx, "permit.save", &json!({ "set": again })).unwrap()["record"].is_object());
}

#[test]
fn a_changed_kind_counts_from_the_next_request() {
    let b = Bench::new();
    let cx = &b.at(DAY);
    let old = ask(cx, json!({}));
    let shorter = json!({ "set": { "types": { "isolation": { "max": 2, "checks": ["하나"] } } } });
    let kept = crate::prefs::call(cx, "prefs.save", &shorter).unwrap();
    assert_eq!(kept["prefs"]["types"], json!({ "isolation": { "max": 2, "checks": ["하나"] } }));
    assert_eq!(whys(&call(cx, "permit.save", &json!({ "set": set(json!({})) })).unwrap()), ["too_long"]);
    assert_eq!(see(cx, &old)["form"]["max"], 12);
    crate::prefs::call(cx, "prefs.save", &json!({ "set": { "types": { "isolation": null } } })).unwrap();
    assert_eq!(store::prefs(cx.c).unwrap()["types"], json!({}));
}
