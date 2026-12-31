//! What the assistant is told it can do, and that a call does that and nothing else.
use crate::app::{App, METHODS};
use crate::contract::{self, ACCRUAL, BALANCE, FROM_HR, GIVES, MONTH, RECORDS, REQUESTS, SETUP, TIDY};
use crate::tests::{approved, call, edit, fails, holder, id_of, person, record, refused, state, today, tool, with_sample};
use crate::{db, tools};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::sync::Arc;

fn texts(v: &Value) -> BTreeSet<String> {
    v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()
}

fn said(app: &Arc<App>, name: &str, args: Value) -> String {
    match tools::call(app, name, &args, None, false) {
        Ok(v) => v["summary"].as_str().unwrap().into(),
        Err(e) => e.1,
    }
}

fn request(app: &Arc<App>, id: &Value) -> Value {
    tool(app, REQUESTS, json!({}))["requests"].as_array().unwrap().iter().find(|l| l["id"] == *id).unwrap().clone()
}

#[test]
fn the_screen_can_do_nothing_the_assistant_is_not_told_about() {
    let all = contract::all();
    let covered: BTreeSet<String> = all["tools"].as_array().unwrap().iter().flat_map(|t| texts(&t["covers"])).collect();
    let left: BTreeSet<String> = all["left_out"].as_object().unwrap().keys().cloned().collect();
    assert_eq!(covered.intersection(&left).count(), 0);
    assert_eq!(covered.union(&left).cloned().collect::<BTreeSet<_>>(), METHODS.iter().map(|m| m.to_string()).collect());
    assert_eq!(all["asks"], json!(["adjust.delete", "draft.clear", "leave.approve", "leave.decide", "record.delete", "sample.clear", "staff.delete"]));
    let app = App::test("en");
    let tables: Vec<String> = db::all(&app.db().unwrap(), "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'", [], |r| r.get(0)).unwrap();
    assert_eq!(all["data"].as_object().unwrap().keys().cloned().collect::<BTreeSet<_>>(), tables.into_iter().collect());
}

/// Some assistants send every argument there is, null for those they do not mean.
#[test]
fn null_is_an_argument_that_was_not_given() {
    let app = with_sample();
    for t in contract::list(false) {
        let (name, acts) = (t["name"].as_str().unwrap(), &t["inputSchema"]["properties"]["action"]["enum"]);
        let mut args: Map<String, Value> = t["inputSchema"]["properties"].as_object().unwrap().keys().map(|k| (k.clone(), Value::Null)).collect();
        if acts.is_null() {
            if name != TIDY {
                assert_eq!(said(&app, name, args.into()), said(&app, name, json!({})), "{name}");
            }
            continue;
        }
        for act in acts.as_array().unwrap() {
            args.insert("action".into(), act.clone());
            let bare = json!({ "action": act });
            let card = |args: &Value| tools::card(&app, name, args, "en").map(|c| c["rows"].clone()).map_err(|e| e.1);
            assert_eq!(card(&args.clone().into()), card(&bare), "{name} {act}");
        }
    }
    let minjae = |k: &str| state(&app)["staff"].as_array().unwrap().iter().find(|s| s["name"] == "정민재").unwrap()[k].clone();
    let before = [minjae("joined"), minjae("starts"), minjae("weekdays")];
    edit(&app, json!({ "action": "save_staff", "staff": "정민재", "name": null, "joined": null, "weekdays": null, "starts": null, "ends": "19:00", "used": null, "last_day": "2027-01-31" }));
    assert_eq!([minjae("joined"), minjae("starts"), minjae("weekdays")], before);
    edit(&app, json!({ "action": "save_staff", "staff": "정민재", "last_day": null }));
    assert_eq!((minjae("last_day"), minjae("ends")), (Value::Null, json!("19:00")), "here null has a meaning");
}

#[test]
fn what_nobody_reads_is_refused() {
    let app = with_sample();
    let rev = || call(&app, "rev", json!({}))["rev"].clone();
    let before = rev();
    for (name, args, says) in [
        (MONTH, json!({ "person": "김하늘" }), "does not take `person`"),
        (MONTH, json!({ "staff": "없는이" }), "There is no `staff`"),
        (RECORDS, json!({ "staff": "김하늘", "from": "2026-12-01", "to": "2026-12-02", "state": "absent" }), "does not take `state`"),
        (BALANCE, json!({ "month": "2026-12" }), "does not take `month`"),
        (ACCRUAL, json!({ "joined": "2025-09-01", "basis": "fiscal", "round": "up" }), "must be one of: exact, half"),
        (ACCRUAL, json!({ "joined": "2025-09-01", "basis": "none" }), "must be one of: joined, fiscal"),
        (REQUESTS, json!({ "state": "waiting" }), "must be one of: pending"),
        (REQUESTS, json!({ "kind": "annual" }), "does not take `kind`"),
        (REQUESTS, json!({ "from": "2026-12-31", "to": "2026-12-01" }), "`to`"),
        (SETUP, json!({ "staff": "김하늘" }), "does not take `staff`"),
        (GIVES[0], json!({ "month": "2026-12", "staff": 1 }), "does not take `staff`"),
    ] {
        let said = tools::call(&app, name, &args, None, false).unwrap_err().1;
        assert!(said.contains(says), "{args}: {said}");
    }
    let waiting = tool(&app, REQUESTS, json!({ "state": "pending" }))["requests"][0]["id"].clone();
    for (args, says) in [
        (json!({ "action": "put_records", "records": [{ "staff": "김하늘", "day": "2026-12-24", "out": "18:00" }] }), "`records[0]` does not take `out`"),
        (json!({ "action": "put_records", "records": [] }), "must hold 1 to 100"),
        (json!({ "action": "delete_record", "staff": "김하늘", "day": "2026-12-28", "records": [] }), "does not take `records`"),
        (json!({ "action": "request_leave", "staff": "김하늘", "kind": "am", "from": "2027-01-04", "to": "2027-01-06" }), "`to`"),
        (json!({ "action": "request_leave", "staff": "김하늘", "kind": "annual", "from": "2027-01-04", "label": "병가" }), "`label`"),
        (json!({ "action": "request_leave", "staff": "김하늘", "kind": "other", "from": "2027-01-04", "label": "가".repeat(41) }), "40"),
        (json!({ "action": "change_leave", "id": waiting, "decision": "approved" }), "does not take `decision`"),
        (json!({ "action": "change_leave", "id": waiting, "kind": "" }), "must be one of"),
        (json!({ "action": "decide_leave", "ids": [waiting], "decision": "approved", "why": "바빠서" }), "`why`"),
        (json!({ "action": "decide_leave", "ids": [waiting], "decision": "rejected", "why": "가".repeat(201) }), "200"),
        (json!({ "action": "decide_leave", "ids": ["1"], "decision": "approved" }), "`ids[0]` must be of type integer"),
        (json!({ "action": "adjust", "staff": "김하늘", "sign": "used", "days": 1, "until": "2027-12-31" }), "`until`"),
        (json!({ "action": "adjust", "staff": "김하늘", "sign": "minus", "days": 1 }), "must be one of: add, used"),
        (json!({ "action": "save_staff", "staff": "김하늘", "weekdays": [1, 8] }), "must be from 1 to 7"),
        (json!({ "action": "save_staff", "staff": "김하늘", "last_day": "" }), "`last_day`"),
        (json!({ "action": "put_holidays", "holidays": [{ "day": "2027-03-01", "name": "가".repeat(41) }] }), "40"),
        (json!({ "action": "remove_holiday", "day": "2026-12-25", "holidays": [] }), "does not take `holidays`"),
        (json!({ "action": "set_settings", "grace": 200 }), "must be from 0 to 120"),
        (json!({ "action": "set_settings", "basis": "yearly" }), "must be one of: joined, fiscal, none"),
        (json!({ "action": "seen", "issue": "pending:1", "on": true }), "of the kind absent"),
        (json!({ "action": "clear_sample", "staff": 1 }), "does not take `staff`"),
    ] {
        let said = refused(&app, args.clone());
        assert!(said.contains(says), "{args}: {said}");
    }
    for (name, action) in [("attendance_leave_edit", "put_records"), ("attendance_leave_edit_records", "request_leave"), ("attendance_leave_edit_holidays", "save_staff")] {
        assert!(tools::call(&app, name, &json!({ "action": action }), None, false).is_err(), "{name} {action}");
    }
    assert_eq!(rev(), before);
}

#[test]
fn an_empty_text_removes_only_what_it_is_said_to() {
    let app = with_sample();
    let id = edit(&app, json!({ "action": "request_leave", "staff": "김하늘", "kind": "annual", "from": "2027-01-04", "to": "2027-01-06", "reason": "이사" }))["request"]["id"].clone();
    edit(&app, json!({ "action": "change_leave", "id": id, "staff": "", "from": "", "to": "", "label": "" }));
    let l = request(&app, &id);
    assert_eq!([&l["from"], &l["to"], &l["reason"]], ["2027-01-04", "2027-01-06", "이사"]);
    edit(&app, json!({ "action": "change_leave", "id": id, "reason": "" }));
    assert_eq!(request(&app, &id)["reason"], "");

    let day = |app: &Arc<App>| tool(app, RECORDS, json!({ "staff": "김하늘", "from": "2026-12-28", "to": "2026-12-28" }))["days"][0].clone();
    let replace = |fields: Value| {
        let mut r = json!({ "staff": "김하늘", "day": "2026-12-28" });
        r.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        json!({ "action": "replace_records", "records": [r] })
    };
    for k in ["came", "went"] {
        assert!(refused(&app, replace(json!({ k: "" }))).contains(k), "{k}");
    }
    let came = day(&app)["came"].clone();
    approved(&app, replace(json!({ "note": "현장" })));
    approved(&app, replace(json!({ "went": null, "note": "" })));
    let d = day(&app);
    assert_eq!([&d["came"], &d["went"], &d["note"]], [&came, &Value::Null, &Value::Null]);
}

#[test]
fn a_day_off_keeps_its_name() {
    let app = with_sample();
    let name = |on: &str| state(&app)["holidays"].as_array().unwrap().iter().find(|h| h["day"] == on).map(|h| h["name"].clone());
    assert_eq!(name("2026-12-25"), Some(json!("성탄절")));
    let out = edit(&app, json!({ "action": "put_holidays", "holidays": [{ "day": "2026-12-25" }, { "day": "2027-03-01", "name": "삼일절" }, { "day": "2026-12-25", "name": "" }] }));
    assert_eq!((name("2026-12-25"), name("2027-03-01"), &out["renamed"]), (Some(json!("성탄절")), Some(json!("삼일절")), &json!([])));
    let out = edit(&app, json!({ "action": "put_holidays", "holidays": [{ "day": "2026-12-25", "name": "Christmas" }] }));
    assert_eq!(out["renamed"], json!([{ "day": "2026-12-25", "before": "성탄절", "after": "Christmas" }]));
    let out = edit(&app, json!({ "action": "remove_holiday", "day": "2027-03-01" }));
    assert_eq!((&out["removed"], name("2027-03-01")), (&json!({ "day": "2027-03-01", "name": "삼일절" }), None));
}

#[test]
fn a_leave_of_many_days_does_not_shrink_to_half_a_day_unsaid() {
    let app = with_sample();
    let id = edit(&app, json!({ "action": "request_leave", "staff": "김하늘", "kind": "annual", "from": "2027-01-04", "to": "2027-01-06" }))["request"]["id"].clone();
    assert!(refused(&app, json!({ "action": "change_leave", "id": id, "kind": "pm" })).contains("`from`"));
    assert_eq!(request(&app, &id)["to"], "2027-01-06");
    let l = edit(&app, json!({ "action": "change_leave", "id": id, "kind": "pm", "from": "2027-01-05" }))["request"].clone();
    assert_eq!([&l["from"], &l["to"], &l["kind"]], ["2027-01-05", "2027-01-05", "pm"]);
    let l = edit(&app, json!({ "action": "change_leave", "id": id, "kind": "other", "label": "교육" }))["request"].clone();
    assert_eq!([&l["from"], &l["label"]], ["2027-01-05", "교육"]);
    assert!(refused(&app, json!({ "action": "change_leave", "id": id, "kind": "annual", "label": "교육" })).contains("`label`"));
}

/// More than fits: how many there are is told, and that some are missing.
#[test]
fn a_cut_list_says_so() {
    let app = today();
    let id = person(&app, "김하늘", "2020-03-04");
    let c = app.db().unwrap();
    for n in 0..310 {
        let on = crate::day::write(crate::day::plus(crate::day::read("2026-01-01").unwrap(), n));
        c.execute("INSERT INTO leaves (staff, kind, label, first, last, reason, state) VALUES (?1, 'other', '교육', ?2, ?2, '', 'cancelled')", (id, on)).unwrap();
    }
    let out = tools::call(&app, REQUESTS, &json!({}), None, false).unwrap();
    let r = &out["result"];
    assert_eq!((r["requests"].as_array().unwrap().len(), &r["total"], &r["more"]), (300, &json!(310), &json!(10)));
    assert_eq!(out["summary"], "310 requests. Only the first 300 are listed.");
    assert_eq!(said(&app, REQUESTS, json!({ "to": "2026-01-01" })), "1 request.");
    for n in 0..25 {
        person(&app, &format!("사람{n:02}"), "2026-01-05");
    }
    assert!(refused(&app, json!({ "action": "delete_staff", "staff": "없는이" })).contains("and 6 more"));
}

/// A name in another language is another person or day off, never a second one of the sample by itself.
#[test]
fn the_sample_is_in_the_language_of_the_app() {
    let app = today();
    edit(&app, json!({ "action": "load_sample" }));
    assert!(id_of(&app, "김하늘") > 0);
    assert!(refused(&app, json!({ "action": "load_sample" })).contains("staff already"));
    assert_eq!(tool(&app, SETUP, json!({}))["staff"].as_array().unwrap().len(), 5);
}

#[test]
fn asking_on_the_screen_never_approves() {
    let app = with_sample();
    let ask = |day: &str| json!({ "staff": id_of(&app, "김하늘"), "kind": "annual", "from": day, "to": day, "approve": true });
    let id = call(&app, "leave.save", ask("2027-01-04"))["id"].clone();
    assert_eq!(request(&app, &id)["state"], "pending");
    let id = call(&app, "leave.approve", ask("2027-01-05"))["id"].clone();
    assert_eq!(request(&app, &id)["state"], "approved");
}

/// The table was looked at, then the assistant wrote the same day.
#[test]
fn what_was_read_goes_in_only_as_it_was_looked_at() {
    let app = today();
    let id = person(&app, "김하늘", "2024-03-04");
    call(&app, "read", json!({ "text": "이름\t날짜\t출근\t퇴근\n김하늘\t2026-12-24\t09:00\t18:00\n김하늘\t2026-12-28\t09:00\t18:00", "base": null }));
    let seen = state(&app)["draft"].clone();
    assert_eq!(seen["rows"].as_array().unwrap().len(), 2, "{seen}");
    record(&app, id, "2026-12-28", "10:00", "19:00");
    assert_eq!(fails(&app, "draft.apply", json!({ "stamp": seen["stamp"] })), "error.draft_changed");
    let now = state(&app)["draft"].clone();
    assert_eq!((&now["rows"][1]["state"], &now["rows"][1]["on"]), (&json!("change"), &json!(false)));
    call(&app, "draft.apply", json!({ "stamp": now["stamp"] }));
    let kept = tool(&app, RECORDS, json!({ "staff": id, "from": "2026-12-24", "to": "2026-12-28" }));
    assert_eq!([&kept["days"][0]["came"], &kept["days"][4]["came"]], ["09:00", "10:00"]);
}

/// What the screen shows may be older than what is kept: a save tells what it was made from.
#[test]
fn a_save_made_from_an_older_screen_keeps_nothing() {
    for (name, args) in [
        ("record.save", json!({ "staff": 1, "day": "2026-12-24", "came": "09:00", "went": "18:00" })),
        ("staff.save", json!({ "id": 1, "ends": "18:00" })),
        ("staff.save", json!({ "id": 1, "ends": "18:00", "dry": true })),
        ("leave.save", json!({ "staff": 1, "kind": "am", "from": "2027-01-04" })),
        ("leave.approve", json!({ "staff": 1, "kind": "annual", "from": "2027-01-04" })),
        ("leave.decide", json!({ "ids": [1], "to": "cancelled" })),
        ("holiday.save", json!({ "rows": [{ "day": "2026-12-25", "name": "" }] })),
        ("holiday.delete", json!({ "day": "2026-12-25" })),
        ("settings.save", json!({ "grace": 5 })),
    ] {
        let app = with_sample();
        let mut args = args;
        args["rev"] = state(&app)["rev"].clone();
        edit(&app, json!({ "action": "save_staff", "staff": 1, "ends": "19:00" }));
        let now = state(&app);
        assert_eq!(call(&app, name, args.clone()), json!({ "stale": true }), "{name}");
        assert_eq!(state(&app), now, "{name}");
        args["rev"] = now["rev"].clone();
        assert_eq!(call(&app, name, args).get("stale"), None, "{name}");
    }
}

#[test]
fn a_day_off_added_again_keeps_its_name() {
    let app = with_sample();
    let name = || state(&app)["holidays"].as_array().unwrap().iter().find(|h| h["day"] == "2026-12-25").map(|h| h["name"].clone());
    call(&app, "holiday.save", json!({ "rows": [{ "day": "2026-12-25", "name": "" }] }));
    call(&app, "holiday.save", json!({ "text": "2026-12-25" }));
    assert_eq!(name(), Some(json!("성탄절")));
    call(&app, "holiday.save", json!({ "rows": [{ "day": "2026-12-25", "name": "옛 이름" }], "back": true }));
    assert_eq!(name(), Some(json!("성탄절")), "putting back a removed one leaves what is there by now");
    call(&app, "holiday.save", json!({ "rows": [{ "day": "2026-12-25", "name": "" }], "rename": true }));
    assert_eq!(name(), Some(json!("")));
}

#[test]
fn every_action_has_one_tool() {
    let mut all: Vec<String> = contract::list(false).iter().filter_map(|t| t["inputSchema"]["properties"]["action"]["enum"].as_array()).flatten().map(|a| a.as_str().unwrap().to_string()).collect();
    let n = all.len();
    all.sort();
    all.dedup();
    assert_eq!((n, all.len()), (17, 17));
    assert_eq!(holder(&json!({ "action": "take_hr" })), contract::EDIT_STAFF);
    assert_eq!(said(&with_sample(), FROM_HR, json!({})), "0 people differ from HR records.");
}
