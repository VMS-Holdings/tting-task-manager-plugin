//! What comes from the plugins next to this one.
use crate::app::App;
use crate::rpc::lock;
use crate::tests::{call, company, fails, item, sheet};
use crate::{contract, day, db, tools};
use serde_json::{Value, json};
use std::sync::Arc;

const M: &str = "2026-12";

/// The tools of the two plugins answer with these.
fn others(app: &App, hr: Result<Value, String>, work: Result<Value, String>) {
    let said = |v: Value| json!({ "summary": "", "result": v });
    let (hr, work) = (hr.map(said), work.map(said));
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| match (p["id"].as_str(), p["method"].as_str()) {
        (Some("hr_records"), Some("hr_records_own_staff")) => hr.clone(),
        (Some("attendance_leave"), Some("attendance_leave_month_work")) => work.clone(),
        _ => panic!("{p}"),
    }));
}

fn gone<T>() -> Result<T, String> {
    Err("plugin is not running".into())
}

fn hr(app: &App, all: &[Value]) -> Value {
    others(app, Ok(json!({ "people": all })), gone());
    call(app, "hr.read", json!({}))
}

fn them(id: &str, name: &str, dept: &str, joined: &str, left: Value) -> Value {
    json!({ "id": id, "name": name, "dept": dept, "joined": joined, "left": left })
}

fn worked(id: &str, name: &str, more: Value) -> Value {
    let mut v = json!({ "id": id, "name": name, "joined": "2024-01-02", "from": null, "worked": 9600, "overtime": [], "day_off_work": [], "leave": 0, "other_leave": 0, "absent": 0, "leave_worked": 0, "nights": 0, "missing": 0 });
    more.as_object().unwrap().iter().for_each(|(k, x)| v[k] = x.clone());
    v
}

fn attendance(app: &App, all: &[Value]) -> Value {
    others(app, gone(), Ok(json!({ "month": M, "until": "2026-12-24", "people": all })));
    call(app, "hours.read", json!({ "month": M }));
    call(app, "hours.take", json!({ "month": M }));
    draft(app)
}

fn draft(app: &App) -> Value {
    call(app, "state", json!({ "month": M }))["ledger"]["draft"].clone()
}

fn month_pay(app: &App, month: &str) -> Value {
    call(app, "payroll_month_pay", json!({ "month": month }))["result"].clone()
}

/// Two people of the person's own in a ledger that is open.
fn small() -> Arc<App> {
    let app = App::test("ko");
    for (name, dept) in [("김하늘", "영업팀"), ("박서준", "개발팀")] {
        let base = item(&app, "base").to_string();
        call(&app, "staff.save", json!({ "name": name, "dept": dept, "joined": "2024-01-02", "terms": { "since": "2026-01", "amounts": { base: 3_135_000 } } }));
    }
    call(&app, "ledger.new", json!({ "month": M }));
    app
}

fn hours(app: &App, staff: i64, code: &str) -> Option<i64> {
    sheet(app, M).line(staff).unwrap().cell(item(app, code)).unwrap().value
}

#[test]
fn employees_come_from_hr_records_only_when_picked() {
    let app = small();
    let all = [them("1", "김하늘", "마케팅팀", "2024-01-02", json!("2026-12-10")), them("2", "한서윤", "개발팀", "2026-12-14", Value::Null), them("3", "박서준", "개발팀", "2024-01-02", Value::Null), them("4", "옛사람", "", "2020-01-01", json!("2026-11-30"))];
    let seen = hr(&app, &all);
    let states: Vec<&Value> = seen["rows"].as_array().unwrap().iter().map(|r| &r["state"]).collect();
    assert_eq!(states, ["who", "new", "who"]);
    assert!(!seen.to_string().contains("3135000"), "no pay in it");
    assert_eq!(sheet(&app, M).lines.len(), 2);
    let out = call(&app, "hr.take", json!({ "rows": [{ "id": "1", "as": 1, "fields": ["left"] }, { "id": "2", "as": "new" }] }));
    assert_eq!(out, json!({ "added": 1, "changed": 1, "matched": 2 }));
    let s = sheet(&app, M);
    assert_eq!((s.line(1).unwrap().days, s.line(1).unwrap().staff.dept.as_str(), s.line(3).unwrap().terms.is_none()), ((10, 31), "영업팀", true));
    let seen = hr(&app, &all);
    assert_eq!((&seen["rows"][0]["state"], &seen["rows"][0]["changes"]), (&json!("change"), &json!([{ "k": "dept", "from": "영업팀", "to": "마케팅팀" }])));
    for wrong in [json!([]), json!([{ "id": "1", "as": 1 }]), json!([{ "id": "1", "as": 2, "fields": ["dept"] }]), json!([{ "id": "3", "as": 1 }]), json!([{ "id": "3", "as": 2 }, { "id": "3", "as": 2 }])] {
        assert_eq!(fails(&app, "hr.take", json!({ "rows": wrong })), "error.take", "{wrong}");
    }
}

#[test]
fn two_of_one_name_are_told_apart_by_the_person() {
    let app = small();
    let all = [them("1", "박서준", "개발팀", "2024-01-02", Value::Null), them("2", "박서준", "영업팀", "2026-12-01", Value::Null)];
    let seen = hr(&app, &all);
    assert!(seen["rows"].as_array().unwrap().iter().all(|r| r["state"] == "who" && r["likely"] == false));
    call(&app, "hr.take", json!({ "rows": [{ "id": "1", "as": 2 }, { "id": "2", "as": "new" }] }));
    assert_eq!(hr(&app, &all), Value::Null);
    assert_eq!(hr(&app, &[them("1", "이도윤", "개발팀", "2024-01-02", Value::Null)])["rows"][0]["options"][0]["staff"], 2, "another name under the id is asked about");
}

#[test]
fn hours_become_rows_and_the_rest_is_told() {
    let app = small();
    let d = attendance(&app, &[worked("11", "김하늘", json!({ "overtime": [{ "day": "2026-12-01", "minutes": 90 }, { "day": "2026-12-03", "minutes": 20 }], "day_off_work": [{ "day": "2026-12-05", "minutes": 600 }, { "day": "2026-12-25", "minutes": 180 }], "nights": 2, "leave": 1.5 }))]);
    let rows = d["rows"].as_array().unwrap();
    let values: Vec<(&Value, &Value)> = rows.iter().map(|r| (&r["item"], &r["value"])).collect();
    assert_eq!(values, [(&json!(item(&app, "overtime")), &json!(1.84)), (&json!(item(&app, "holiday")), &json!(11)), (&json!(item(&app, "holiday_over")), &json!(2))]);
    assert_eq!(rows[1]["quotes"], json!(["근태와 연차: 12-05 8:00, 12-25 3:00"]));
    assert_eq!((&d["by"], &d["notes"]["until"], &d["notes"]["people"][0]["nights"]), (&json!("attendance"), &json!("2026-12-24"), &json!(2)));
    assert!(rows.iter().all(|r| r["state"] == "fix" && r["fix"] == "이 사람이 맞나요?" && r["staff"] == 1), "the name alone does not say who it is");
    assert_eq!(fails(&app, "draft.apply", json!({ "month": M })), "error.nothing_on");

    call(&app, "draft.row", json!({ "month": M, "id": "r1", "staff": 1 }));
    assert!(draft(&app)["rows"].as_array().unwrap().iter().all(|r| r["state"] == "new" && r["on"] == true), "one answer is for every row of the person");
    call(&app, "draft.apply", json!({ "month": M }));
    assert_eq!([hours(&app, 1, "overtime"), hours(&app, 1, "holiday"), hours(&app, 1, "holiday_over"), hours(&app, 1, "night"), hours(&app, 1, "leave")], [Some(184), Some(1100), Some(200), None, None]);

    let again = attendance(&app, &[worked("11", "김하늘", json!({ "overtime": [{ "day": "2026-12-01", "minutes": 60 }], "day_off_work": [{ "day": "2026-12-05", "minutes": 600 }, { "day": "2026-12-25", "minutes": 180 }] }))]);
    let states: Vec<(&Value, &Value)> = again["rows"].as_array().unwrap().iter().map(|r| (&r["state"], &r["on"])).collect();
    assert_eq!(states, [(&json!("change"), &json!(false)), (&json!("same"), &json!(false)), (&json!("same"), &json!(false))], "nothing is counted twice, and a value that is there stays until it is picked");
    call(&app, "undo", json!({ "month": M }));
    assert_eq!((hours(&app, 1, "overtime"), &again["notes"]["read_on"]), (None, &Value::Null));
    others(&app, gone(), Err("host.plugins.call timed out".into()));
    call(&app, "hours.read", json!({ "month": M }));
    call(&app, "hours.take", json!({ "month": M }));
    assert_eq!(draft(&app)["notes"]["read_on"], day::write(day::today()));
}

#[test]
fn the_same_name_twice_is_asked_about_and_an_answer_can_be_corrected() {
    let app = small();
    call(&app, "staff.save", json!({ "name": "김하늘", "dept": "개발팀", "joined": "2026-12-01" }));
    let over = json!({ "overtime": [{ "day": "2026-12-01", "minutes": 60 }] });
    let all = [worked("11", "김하늘", over.clone()), worked("12", "김하늘 (개발팀)", over.clone())];
    let d = attendance(&app, &all);
    assert!(d["rows"].as_array().unwrap().iter().all(|r| r["staff"].is_null() && r["candidates"] == json!([1, 3])), "{d}");
    call(&app, "draft.row", json!({ "month": M, "id": "r1", "staff": 3 }));
    call(&app, "draft.row", json!({ "month": M, "id": "r2", "staff": 3 }));
    let d = draft(&app);
    assert_eq!((&d["rows"][0]["state"], &d["rows"][1]["staff"]), (&json!("fix"), &json!(3)), "one employee is one person there");
    call(&app, "draft.row", json!({ "month": M, "id": "r1", "staff": 1 }));
    let d = attendance(&app, &all);
    assert_eq!([&d["rows"][0]["staff"], &d["rows"][1]["staff"]], [1, 3]);
    assert!(d["rows"].as_array().unwrap().iter().all(|r| r["state"] == "new"), "remembered by the ids");
}

#[test]
fn who_is_matched_in_both_to_hr_records_is_not_asked_about_again() {
    let app = small();
    hr(&app, &[them("7", "박서준", "개발팀", "2024-01-02", Value::Null)]);
    call(&app, "hr.take", json!({ "rows": [{ "id": "7", "as": 2 }] }));
    let one = |name: &str| worked("12", "박서준B", json!({ "overtime": [{ "day": "2026-12-01", "minutes": 60 }], "from": { "plugin": "hr_records", "id": "7", "name": name } }));
    assert_eq!(attendance(&app, &[one("박서준")])["rows"][0]["staff"], 2);
    assert_eq!(attendance(&app, &[one("다른 이름")])["rows"][0]["staff"], Value::Null);
}

#[test]
fn a_closed_ledger_stays_as_it_is() {
    let app = small();
    attendance(&app, &[worked("11", "김하늘", json!({ "overtime": [{ "day": "2026-12-01", "minutes": 60 }] }))]);
    call(&app, "draft.clear", json!({ "month": M }));
    call(&app, "ledger.close", json!({ "month": M, "anyway": true }));
    let was = sheet(&app, M);
    assert_eq!(call(&app, "hours.read", json!({ "month": M })), Value::Null);
    assert_eq!(fails(&app, "hours.take", json!({ "month": M })), "error.closed");
    hr(&app, &[them("1", "김하늘", "마케팅팀", "2024-01-02", json!("2026-12-10")), them("2", "한서윤", "", "2026-12-14", Value::Null)]);
    call(&app, "hr.take", json!({ "rows": [{ "id": "1", "as": 1, "fields": ["dept", "left"] }, { "id": "2", "as": "new" }] }));
    assert_eq!(sheet(&app, M), was);
}

#[test]
fn works_on_when_the_others_are_not_there_or_late() {
    let app = small();
    let late = || Err("host.plugins.call timed out".to_string());
    let month = json!({ "month": M });
    let read = |what: &str| call(&app, what, month.clone());
    others(&app, late(), late());
    assert_eq!((read("hr.read"), read("hours.read")), (Value::Null, Value::Null));
    assert_eq!(fails(&app, "hours.take", month.clone()), "error.no_attendance");
    let some = || (Ok(json!({ "people": [them("2", "한서윤", "", "2026-12-14", Value::Null)] })), Ok(json!({ "until": "2026-12-24", "people": [worked("11", "김하늘", json!({}))] })));
    for why in ["plugin is not running", "forbidden: x 0.2.0 is not in range \"^0.1\"", "forbidden: requires.plugins"] {
        others(&app, some().0, some().1);
        assert_eq!((&read("hr.read")["read_on"], &read("hours.read")["read_on"]), (&Value::Null, &Value::Null));
        others(&app, late(), late());
        let today = json!(day::write(day::today()));
        assert_eq!((&read("hr.read")["read_on"], &read("hours.read")["read_on"]), (&today, &today));
        assert_eq!(call(&app, "hours.read", json!({ "month": "2026-11" })), Value::Null, "another month is no answer");
        others(&app, Err(why.into()), Err(why.into()));
        assert_eq!((read("hr.read"), read("hours.read")), (Value::Null, Value::Null), "{why}");
        others(&app, late(), late());
        assert_eq!((read("hr.read"), read("hours.read")), (Value::Null, Value::Null), "nothing is kept after {why}");
    }
}

#[test]
fn an_older_plugin_without_the_tool_keeps_what_was_seen_and_says_why() {
    let app = small();
    let read = |what: &str, month: &str| call(&app, what, json!({ "month": month }));
    for why in ["forbidden: x does not provide y", "method not found: y"] {
        let old = || Err(why.to_string());
        for key in ["hr", "attendance"] {
            db::put_setting(&app.db().unwrap(), key, &Value::Null).unwrap();
        }
        others(&app, old(), old());
        assert_eq!((read("hr.read", M), read("hours.read", M)), (Value::Null, Value::Null), "nobody used it: {why}");
        let over = json!({ "overtime": [{ "day": "2026-12-01", "minutes": 60 }] });
        others(&app, Ok(json!({ "people": [them("2", "한서윤", "", "2026-12-14", Value::Null)] })), Ok(json!({ "until": "2026-12-24", "people": [worked("11", "김하늘", over)] })));
        assert_eq!((&read("hr.read", M)["old"], &read("hours.read", M)["old"]), (&json!(false), &json!(false)));
        others(&app, old(), old());
        let (hr, work, today) = (read("hr.read", M), read("hours.read", M), json!(day::write(day::today())));
        assert_eq!((&hr["old"], &hr["read_on"], &hr["rows"][0]["name"]), (&json!(true), &today, &json!("한서윤")), "{why}");
        assert_eq!((&work["old"], &work["read_on"], &work["people"]), (&json!(true), &today, &json!(1)), "{why}");
        assert_eq!(read("hours.read", "2026-11"), Value::Null, "no ledger");
        call(&app, "ledger.new", json!({ "month": "2027-01" }));
        assert_eq!(read("hours.read", "2027-01"), json!({ "people": 0, "read_on": null, "old": true }), "another month is no answer");
        call(&app, "ledger.delete", json!({ "month": "2027-01" }));
        let v = tools::call(&app, "payroll_from_attendance", &json!({}), None, false).unwrap();
        assert!(v["result"]["update_needed"] == true && v["result"]["people"][0]["id"] == "11" && v["summary"].as_str().unwrap().contains("update"), "{v}");
        let v = tools::call(&app, "payroll_from_hr", &json!({}), None, false).unwrap();
        assert!(v["result"]["update_needed"] == true && v["summary"].as_str().unwrap().contains("update"), "{v}");
    }
}

#[test]
fn an_answer_that_is_not_one_is_no_answer() {
    let app = small();
    for bad in [json!(null), json!({ "people": [] }), json!({ "summary": "", "result": [] })] {
        *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(bad.clone())));
        assert_eq!((call(&app, "hr.read", json!({})), call(&app, "hours.read", json!({ "month": M }))), (Value::Null, Value::Null));
    }
    assert!(db::setting(&app.db().unwrap(), "hr").unwrap().is_null());
}

#[test]
fn the_sample_is_not_matched_to_anyone() {
    let app = company("ko");
    let seen = hr(&app, &[them("1", "남지후", "", "2022-03-02", Value::Null)]);
    assert_eq!(seen["rows"][0]["state"], "new");
}

#[test]
fn an_assistant_does_the_same_with_a_card() {
    let app = small();
    let run = |name: &str, args: Value| {
        let card = tools::card(&app, name, &args, "ko").unwrap_or_else(|e| panic!("{e:?}"));
        tools::call(&app, name, &args, Some(&card["stamp"]), false).unwrap_or_else(|e| panic!("{e:?}"));
        card["rows"].to_string()
    };
    let look = |name: &str| tools::call(&app, name, &json!({}), None, false).unwrap()["result"].clone();
    hr(&app, &[them("1", "김하늘", "마케팅팀", "2024-01-02", Value::Null), them("2", "한서윤", "개발팀", "2026-12-14", Value::Null)]);
    assert_eq!(look("payroll_from_hr")["people"][0]["options"][0]["staff"], 1);
    let card = run("payroll_edit_staff", json!({ "action": "take_hr", "hr_people": [{ "id": "1", "staff": 1, "fields": ["dept"] }, { "id": "2", "staff": "new" }] }));
    assert!(card.contains("부서 영업팀 → 마케팅팀") && card.contains("한서윤 (새 직원)") && card.contains("인사기록의 사람과 같은 직원"), "{card}");
    attendance(&app, &[worked("11", "박서준", json!({ "overtime": [{ "day": "2026-12-01", "minutes": 120 }], "nights": 1 }))]);
    let v = look("payroll_from_attendance");
    assert_eq!((&v["people"][0]["staff"], &v["people"][0]["options"][0]["staff"], &v["only_told"][0]["nights"]), (&Value::Null, &json!(2), &json!(1)));
    let args = json!({ "action": "take_attendance", "attendance": [{ "id": "11" }] });
    assert!(tools::card(&app, "payroll_edit_ledger", &args, "ko").unwrap_err().1.contains("Ask the user who it is"));
    let card = run("payroll_edit_ledger", json!({ "action": "take_attendance", "attendance": [{ "id": "11", "staff": 2 }] }));
    assert!(card.contains("연장근로수당 없음 → 2시간"), "{card}");
    assert_eq!((hours(&app, 2, "overtime"), &look("payroll_from_attendance")["people"][0]["staff"]), (Some(200), &json!(2)));
}

#[test]
fn a_kept_file_of_the_first_version_goes_on() {
    let dir = std::env::temp_dir().join(format!("payroll-old-{}", day::batch()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("test.sqlite");
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch(include_str!("../migrations/0001_init.sql")).unwrap();
    old.execute_batch("PRAGMA user_version = 1; INSERT INTO staff (name, joined) VALUES ('한서윤', '2026-01-05'); INSERT INTO ledgers (month, pay_day, memo) VALUES ('2026-12', '2026-12-31', '메모')").unwrap();
    drop(old);
    let c = db::open(&path).unwrap();
    let n = |sql: &str| db::count(&c, sql, []).unwrap();
    assert_eq!((n("PRAGMA user_version"), n("SELECT count(*) FROM staff"), n("SELECT count(*) FROM ledgers WHERE memo = '메모'"), n("SELECT count(*) FROM links")), (2, 1, 1, 0));
}

#[test]
fn gives_the_pay_of_a_finalized_month_in_one_sum() {
    let app = small();
    let pay = |month: &str| month_pay(&app, month);
    let said = |month: &str, state: &str, pay: Value| json!({ "month": month, "currency": "KRW", "state": state, "pay": pay });
    assert_eq!((pay(M), pay("2026-11")), (said(M, "open", Value::Null), said("2026-11", "none", Value::Null)));
    call(&app, "ledger.close", json!({ "month": M, "anyway": true }));
    let sum = sheet(&app, M).totals();
    assert!(sum.pay > sum.net);
    assert_eq!(pay(M), said(M, "closed", json!(sum.pay)), "before deductions");
    call(&app, "ledger.reopen", json!({ "month": M }));
    assert_eq!(pay(M)["state"], "open");
    assert_eq!(fails(&app, "share.month_pay", json!({ "month": M })), "method not found: share.month_pay");
}

#[test]
fn does_not_give_what_would_be_one_persons_pay() {
    let app = small();
    let state = || month_pay(&app, M);
    call(&app, "ledger.save", json!({ "month": M, "leave_out": [2] }));
    call(&app, "ledger.close", json!({ "month": M, "anyway": true }));
    assert_eq!((&state()["state"], &state()["pay"]), (&json!("one_person"), &Value::Null));
    call(&app, "ledger.reopen", json!({ "month": M }));
    call(&app, "ledger.save", json!({ "month": M, "put_back": [2] }));
    call(&app, "terms.save", json!({ "staff": 2, "since": M, "amounts": { item(&app, "base").to_string(): 0 }, "pension": false, "health": false, "employ": false }));
    call(&app, "ledger.close", json!({ "month": M, "anyway": true }));
    assert_eq!((sheet(&app, M).lines.len(), &state()["state"]), (2, &json!("one_person")), "someone paid nothing hides nobody");
}

#[test]
fn gives_nothing_of_the_sample() {
    let app = company("ko");
    let months = call(&app, "state", json!({}))["months"].clone();
    for m in months.as_array().unwrap() {
        let month = m["month"].as_str().or(m.as_str()).unwrap();
        assert_eq!(month_pay(&app, month)["state"], "none", "{month}");
    }
}

#[test]
fn gives_the_sum_with_words_and_no_more() {
    let app = small();
    let given = app.handle("activate", &json!({ "host": { "data_dir": app.env().data, "db_path": app.env().db, "lang": "ko", "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    for name in contract::GIVES {
        assert!(given["methods"].as_array().unwrap().contains(&json!(name)), "{name}");
        let tool = given["tools"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
    }
    let said = |month: &str, state: &str| {
        let found = call(&app, "payroll_month_pay", json!({ "month": month }));
        assert_eq!(found["result"]["state"], state);
        found
    };
    said("2026-11", "none");
    said(M, "open");
    call(&app, "ledger.close", json!({ "month": M, "anyway": true }));
    let sum = sheet(&app, M).totals().pay;
    let closed = said(M, "closed");
    assert_eq!((&closed["result"]["pay"], &closed["summary"]), (&json!(sum), &json!(format!("Gross pay of 2026-12: {sum} won."))));
    call(&app, "ledger.reopen", json!({ "month": M }));
    call(&app, "ledger.save", json!({ "month": M, "leave_out": [2] }));
    call(&app, "ledger.close", json!({ "month": M, "anyway": true }));
    let one = said(M, "one_person");
    assert!(one["result"]["pay"].is_null() && !one.to_string().contains(&sheet(&app, M).totals().pay.to_string()), "{one}");
    for args in [json!({}), json!({ "month": "12월" })] {
        assert_eq!(fails(&app, "payroll_month_pay", args), "`month` must be YYYY-MM");
    }
    assert!(fails(&app, "payroll_month_pay", json!({ "month": M, "staff": 1 })).contains("does not take `staff`"));
}
