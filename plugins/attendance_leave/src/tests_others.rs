//! What goes to and comes from the plugins next to this one.
use crate::app::App;
use crate::rpc::lock;
use crate::tests::{app_on, call, fails, id_of, person, record, state, today, with_sample};
use crate::{contract, db, tools};
use serde_json::{Value, json};
use std::sync::Arc;

/// The app answers with this for the HR records plugin.
fn hr(app: &Arc<App>, answer: Result<Value, String>) -> Value {
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        assert_eq!(*p, json!({ "id": "hr_records", "method": "hr_records_own_staff", "args": {} }));
        answer.clone()
    }));
    call(app, "hr.read", json!({}))
}

fn them(id: &str, name: &str, dept: &str, joined: &str, left: Value) -> Value {
    json!({ "id": id, "name": name, "dept": dept, "joined": joined, "left": left })
}

fn people(all: &[Value]) -> Result<Value, String> {
    Ok(json!({ "summary": format!("{} employees.", all.len()), "result": { "people": all } }))
}

fn take(app: &Arc<App>, rows: Value) -> Value {
    call(app, "hr.take", json!({ "rows": rows }))
}

fn work(app: &Arc<App>, month: &str) -> Value {
    call(app, "attendance_leave_month_work", json!({ "month": month }))["result"].clone()
}

#[test]
fn someone_new_comes_in_only_when_picked() {
    let app = today();
    let seen = hr(&app, people(&[them("7", "한서윤", "영업팀", "2026-12-01", Value::Null), them("8", "오래전", "", "2020-01-01", json!("2026-10-31"))]));
    assert_eq!((seen["rows"].as_array().unwrap().len(), &seen["rows"][0]["state"]), (1, &json!("new")), "who left long ago is not offered");
    assert!(state(&app)["staff"].as_array().unwrap().is_empty(), "reading adds nothing");
    assert_eq!(take(&app, json!([{ "id": "7", "as": "new" }])), json!({ "added": 1, "changed": 0, "matched": 1 }));
    let s = state(&app)["staff"][0].clone();
    assert_eq!((&s["name"], &s["joined"], &s["last_day"], &s["starts"]), (&json!("한서윤"), &json!("2026-12-01"), &Value::Null, &json!("09:00")));
    assert_eq!(call(&app, "hr.read", json!({})), Value::Null, "nothing differs any more");
    assert_eq!(fails(&app, "hr.take", json!({ "rows": [{ "id": "7", "as": "new" }] })), "error.take");
}

#[test]
fn a_name_is_never_matched_by_itself() {
    let app = today();
    let id = person(&app, "김하늘", "2024-03-04");
    let both = || people(&[them("1", "김하늘", "영업팀", "2024-03-04", json!("2026-12-31")), them("2", "김 하늘", "개발팀", "2026-12-01", Value::Null)]);
    let seen = hr(&app, both());
    let rows = seen["rows"].as_array().unwrap();
    assert!(rows.iter().all(|r| r["state"] == "who" && r["likely"] == false && r["options"][0]["staff"] == id), "{seen}");
    assert_eq!(rows[1]["called"], "김 하늘 (개발팀)");
    assert_eq!(fails(&app, "hr.take", json!({ "rows": [{ "id": "2", "as": "new", "name": "김하늘" }] })), "bad.name_taken");
    take(&app, json!([{ "id": "1", "as": id }]));
    assert_eq!(state(&app)["staff"][0]["last_day"], Value::Null, "only who it is was kept");
    let seen = hr(&app, both());
    assert_eq!((&seen["rows"][0]["state"], &seen["rows"][0]["staff"]), (&json!("change"), &json!(id)));
    assert_eq!(seen["rows"][0]["changes"], json!([{ "k": "last_day", "from": null, "to": "2026-12-31" }]));
    assert_eq!(seen["rows"][1]["state"], "new", "the only one of the name is taken");
    for wrong in [json!([]), json!([{ "id": "1", "as": id, "fields": [] }]), json!([{ "id": "1", "as": id, "fields": ["joined"] }]), json!([{ "id": "1", "as": "new" }]), json!([{ "id": "2", "as": id }]), json!([{ "id": "9", "as": "new" }])] {
        assert_eq!(fails(&app, "hr.take", json!({ "rows": wrong })), "error.take", "{wrong}");
    }
    take(&app, json!([{ "id": "1", "as": id, "fields": ["last_day"] }, { "id": "2", "as": "new", "name": "김하늘B" }]));
    assert_eq!(hr(&app, both()), Value::Null);
    let seen = hr(&app, people(&[them("1", "박서준", "", "2024-03-04", json!("2026-12-31"))]));
    assert_eq!((&seen["rows"][0]["state"], &seen["rows"][0]["options"][0]["staff"]), (&json!("who"), &json!(id)), "another name under the id is asked about");
}

#[test]
fn trying_keeps_nothing_and_says_whose_days_move() {
    let app = today();
    let id = person(&app, "김하늘", "2024-03-04");
    hr(&app, people(&[them("1", "김하늘", "", "2022-03-02", Value::Null)]));
    let rows = json!([{ "id": "1", "as": id, "fields": ["joined"] }]);
    let tried = call(&app, "hr.take", json!({ "rows": rows, "dry": true }));
    assert_eq!(tried["changes"][0]["staff"], id);
    assert_eq!(state(&app)["staff"][0]["joined"], "2024-03-04");
    assert_eq!(hr(&app, people(&[them("1", "김하늘", "", "2022-03-02", Value::Null)]))["rows"][0]["state"], "who");
}

#[test]
fn an_earlier_answer_stands_in_only_while_the_plugin_is_there() {
    let app = today();
    let late = || Err("host.plugins.call timed out".to_string());
    let one = || people(&[them("7", "한서윤", "", "2026-12-01", Value::Null)]);
    assert_eq!(hr(&app, late()), Value::Null);
    assert_eq!(hr(&app, one())["read_on"], Value::Null);
    assert_eq!(hr(&app, late())["read_on"], "2026-12-29");
    assert_eq!(hr(&app, Ok(json!({ "people": [] })))["read_on"], "2026-12-29", "an answer of another shape is no answer");
    for gone in ["plugin hr_records is not running", "forbidden: hr_records is not in requires.plugins"] {
        hr(&app, one());
        assert_eq!(hr(&app, Err(gone.into())), Value::Null, "{gone}");
        assert_eq!(hr(&app, late()), Value::Null, "nothing is kept after {gone}");
    }
}

#[test]
fn versions_that_do_not_fit_are_told_and_what_was_read_stays() {
    for old in ["forbidden: hr_records does not provide hr_records_own_staff", "forbidden: hr_records 0.2.0 is not in range \"^0.1\"", "method not found: hr_records_own_staff"] {
        let app = today();
        assert_eq!(hr(&app, Err(old.into())), json!({ "rows": [], "same": 0, "read_on": null, "old": true }), "{old}");
        assert_eq!(hr(&app, people(&[them("7", "한서윤", "", "2026-12-01", Value::Null)])).get("old"), None);
        let kept = hr(&app, Err(old.into()));
        assert_eq!((&kept["rows"][0]["name"], &kept["read_on"], &kept["old"]), (&json!("한서윤"), &json!("2026-12-29"), &json!(true)));
        let told = tools::call(&app, contract::FROM_HR, &json!({}), None, false).unwrap();
        assert!(told["summary"].as_str().unwrap().contains("update both plugins") && told["result"]["note"].is_string(), "{told}");
        assert_eq!(take(&app, json!([{ "id": "7", "as": "new" }]))["added"], 1);
        assert_eq!(hr(&app, Err(old.into()))["rows"], json!([]));
    }
}

#[test]
fn the_payroll_gets_a_month_without_what_is_private() {
    let app = today();
    let id = person(&app, "한서윤", "2026-01-05");
    // Two hours past the plan, a Saturday of ten hours, a holiday, and a night.
    for (on, came, went) in [("2026-12-01", "09:00", "20:00"), ("2026-12-02", "09:00", "18:00"), ("2026-12-05", "09:00", "20:00"), ("2026-12-25", "10:00", "13:00"), ("2026-12-28", "09:00", "23:00")] {
        record(&app, id, on, came, went);
    }
    call(&app, "holiday.save", json!({ "rows": [{ "day": "2026-12-25", "name": "성탄절" }] }));
    call(&app, "record.save", json!({ "staff": id, "day": "2026-12-03", "came": "09:00", "went": null, "next": false, "rest": null, "note": "비밀" }));
    for (kind, day, label) in [("annual", "2026-12-04", ""), ("other", "2026-12-07", "병가"), ("am", "2026-12-08", "")] {
        let l = call(&app, "leave.save", json!({ "staff": id, "kind": kind, "label": label, "from": day, "to": day, "reason": "수술" }));
        call(&app, "leave.decide", json!({ "ids": [l["id"]], "to": "approved" }));
    }
    record(&app, id, "2026-12-08", "09:00", "18:00");
    let v = work(&app, "2026-12");
    let p = &v["people"][0];
    assert_eq!((&v["until"], &p["name"], &p["from"]), (&json!("2026-12-28"), &json!("한서윤"), &Value::Null));
    assert_eq!(p["overtime"], json!([{ "day": "2026-12-01", "minutes": 120 }, { "day": "2026-12-28", "minutes": 300 }]), "a day of leave is not in it");
    assert_eq!(p["day_off_work"], json!([{ "day": "2026-12-05", "minutes": 600 }, { "day": "2026-12-25", "minutes": 180 }]));
    assert_eq!([&p["leave"], &p["other_leave"], &p["leave_worked"], &p["nights"], &p["missing"]], [&json!(1.5), &json!(1), &json!(1), &json!(1), &json!(1)]);
    let mut keys: Vec<&String> = p.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["absent", "day_off_work", "from", "id", "joined", "leave", "leave_worked", "missing", "name", "nights", "other_leave", "overtime", "worked"]);
    assert!(["비밀", "병가", "수술", "성탄절"].iter().all(|w| !v.to_string().contains(w)));
    assert_eq!((&work(&app, "2026-11")["until"], fails(&app, "share.month_work", json!({ "month": "2026-12" }))), (&Value::Null, "method not found: share.month_work".into()));
}

#[test]
fn the_payroll_gets_who_it_is_in_hr_records_and_no_sample() {
    let app = with_sample();
    let id = person(&app, "한서윤", "2026-01-05");
    hr(&app, people(&[them("7", "한서윤", "", "2026-01-05", Value::Null)]));
    take(&app, json!([{ "id": "7", "as": id }]));
    record(&app, id, "2026-12-25", "10:00", "13:00");
    let v = work(&app, "2026-12");
    assert_eq!((v["people"].as_array().unwrap().len(), &v["people"][0]["from"]), (1, &json!({ "plugin": "hr_records", "id": "7", "name": "한서윤" })));
    assert_eq!((&v["people"][0]["overtime"], &v["people"][0]["day_off_work"]), (&json!([]), &json!([])), "a holiday of the sample is no day off");
    call(&app, "staff.delete", json!({ "id": id }));
    assert_eq!(hr(&app, people(&[them("7", "한서윤", "", "2026-01-05", Value::Null)]))["rows"][0]["state"], "new", "a deleted person is not remembered");
}

/// The other plugin may be read again, by a tool too, while the person is still choosing.
#[test]
fn a_pick_from_an_older_answer_takes_nothing() {
    let app = app_on("ko", "2026-12-29 13:50");
    let id = person(&app, "김하늘", "2024-03-04");
    let of = |joined: &str| people(&[them("1", "김하늘", "영업팀", joined, Value::Null)]);
    let seen = hr(&app, of("2024-03-05"))["rows"][0].clone();
    let pick = |seen: &Value, dry: bool| json!({ "rows": [{ "id": "1", "as": id, "fields": ["joined"], "seen": seen }], "dry": dry });
    let shown = hr(&app, of("2020-01-01"))["rows"][0].clone();
    let was = state(&app);
    for dry in [true, false] {
        assert_eq!(call(&app, "hr.take", pick(&seen, dry)), json!({ "stale": true }));
    }
    assert_eq!(state(&app), was);
    assert_eq!(call(&app, "hr.take", pick(&shown, false))["matched"], 1);
}

#[test]
fn an_assistant_takes_over_what_was_picked() {
    let app = app_on("ko", "2026-12-29 13:50");
    person(&app, "김하늘", "2024-03-04");
    hr(&app, people(&[them("1", "김하늘", "영업팀", "2026-12-01", Value::Null)]));
    let tool = |name: &str, args: Value| tools::call(&app, name, &args, None, false);
    let row = tool("attendance_leave_from_hr", json!({})).unwrap()["result"]["people"][0].clone();
    assert_eq!((&row["state"], &row["called"]), (&json!("who"), &json!("김하늘 (영업팀)")));
    tool("attendance_leave_edit_staff", json!({ "action": "take_hr", "people": [{ "id": "1", "staff": "new" }] })).unwrap();
    assert!(id_of(&app, "김하늘 (영업팀)") > 0);
    assert!(tool("attendance_leave_edit_staff", json!({ "action": "take_hr", "people": [{ "id": "1", "staff": "new" }] })).unwrap_err().1.contains("attendance_leave_from_hr"));
}

#[test]
fn a_kept_file_of_the_first_version_goes_on() {
    let dir = std::env::temp_dir().join(format!("attendance_leave-old-{}", crate::day::batch()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("test.sqlite");
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch(include_str!("../migrations/0001_init.sql")).unwrap();
    old.execute_batch("PRAGMA user_version = 1; INSERT INTO staff (name, key, joined, weekdays, starts, ends) VALUES ('한서윤', '한서윤', '2026-01-05', '12345', 540, 1080);
        INSERT INTO records (staff, day, came, went) VALUES (1, '2026-12-01', 540, 1200)").unwrap();
    drop(old);
    let c = db::open(&path).unwrap();
    let n = |sql: &str| db::count(&c, sql, []).unwrap();
    assert_eq!((n("PRAGMA user_version"), n("SELECT count(*) FROM staff"), n("SELECT went FROM records"), n("SELECT count(*) FROM links")), (2, 1, 1200, 0));
}

#[test]
fn gives_the_same_month_through_the_tool() {
    let app = with_sample();
    let given = app.handle("activate", &json!({ "host": { "data_dir": app.env().data, "db_path": app.env().db, "lang": "ko", "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    for name in contract::GIVES {
        assert!(given["methods"].as_array().unwrap().contains(&json!(name)), "{name}");
        let tool = given["tools"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
    }
    let month = || call(&app, "attendance_leave_month_work", json!({ "month": "2026-12" }));
    assert_eq!(month()["result"]["people"], json!([]));
    let id = person(&app, "한서윤", "2026-01-05");
    record(&app, id, "2026-12-01", "09:00", "20:00");
    let found = month();
    assert_eq!(found["result"], work(&app, "2026-12"));
    assert_eq!((&found["result"]["people"][0]["overtime"], &found["summary"]), (&json!([{ "day": "2026-12-01", "minutes": 120 }]), &json!("1 person in 2026-12, without the sample.")));
    for args in [json!({}), json!({ "month": "12월" })] {
        assert_eq!(fails(&app, "attendance_leave_month_work", args), "`month` must be YYYY-MM");
    }
    assert!(fails(&app, "attendance_leave_month_work", json!({ "month": "2026-12", "staff": id })).contains("does not take `staff`"));
}
