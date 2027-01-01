use super::*;
use crate::app::local;
use crate::cx::{self, NOW};
use crate::tests::open;
use plugin_kit::serde_json::json;
use std::time::Instant;

/// Wednesday, December 30, 2026.
pub fn at(time: &str) -> i64 {
    on("2026-12-30", time)
}

pub fn on(day: &str, time: &str) -> i64 {
    cx::moment(cx::day(day).unwrap(), cx::time(time).unwrap())
}

/// A plugin in Korean at 10:00 of that day.
pub fn app() -> Arc<App> {
    NOW.set(Some(at("10:00")));
    open("ko")
}

pub fn go(app: &App, method: &str, args: Value) -> Value {
    if METHODS.contains(&method) { app.call(method, &args).unwrap() } else { local(app, How::Person, method, &args).unwrap() }
}

pub fn add(app: &App, kind: &str, v: Value, links: Value) -> i64 {
    let out = go(app, "rec.add", json!({ "kind": kind, "v": v, "links": links }));
    out["id"].as_i64().unwrap_or_else(|| panic!("{out}"))
}

pub fn act(app: &App, args: Value) -> i64 {
    let out = go(app, "act.add", args);
    out["id"].as_i64().unwrap_or_else(|| panic!("{out}"))
}

pub fn count(app: &App, sql: &str) -> i64 {
    db::count(&app.db().unwrap(), sql, []).unwrap()
}

/// What the model says next, and a place where its input can be read.
pub fn model(app: &App, answer: Value) -> Arc<std::sync::Mutex<Value>> {
    let heard = Arc::new(std::sync::Mutex::new(Value::Null));
    let input = heard.clone();
    app.host.stand_in(move |method, params| {
        assert_eq!(method, "host.model_json");
        *input.lock().unwrap() = plugin_kit::serde_json::from_str(params["input"].as_str().unwrap()).unwrap();
        if answer.is_null() { Err("host.model_json timed out".into()) } else { Ok(json!({ "value": answer })) }
    });
    heard
}

// ---------- other plugins ----------
type Answers = Value;

fn others(app: &App, answers: Answers) {
    app.host.stand_in(move |method, p| {
        assert_eq!(method, "host.plugins.call");
        let v = &answers[p["id"].as_str().unwrap()];
        let asked = match p["id"].as_str().unwrap() {
            "hr_records" => ("hr_records_own_staff", json!({})),
            "sales_ledger" => ("sales_ledger_owed_on_day", json!({ "day": "2026-12-30" })),
            _ => ("quotes_invoices_money_due", json!({})),
        };
        assert_eq!((p["method"].as_str().unwrap(), &p["args"]), (asked.0, &asked.1));
        v.as_str().map_or_else(|| Ok(v.clone()), |e| Err(e.to_string()))
    });
}

fn full() -> Answers {
    json!({
        "hr_records": { "summary": "3 people", "result": { "people": [{ "id": 1, "name": "이서준", "dept": "영업" }, { "id": 2, "name": "박지우", "left": "2026-12-29" }, { "id": 3, "name": "최도윤", "left": "2026-12-30" }] } },
        "sales_ledger": { "summary": "3 customers", "result": { "rows": [{ "id": 7, "name": "새벽물류", "balance": 100 }, { "id": 8, "name": "한빛 상사" }, { "id": 9, "name": " " }] } },
        "quotes_invoices": { "summary": "2 invoices.", "result": { "rows": [{ "id": "i1", "name": "새벽 물류" }, { "id": "i2", "name": "온누리" }] } },
    })
}

#[test]
fn offers_names_of_other_plugins_once() {
    let app = app();
    add(&app, "company", json!({ "name": "한빛상사" }), json!([]));
    others(&app, full());
    let got = go(&app, "suggest.names", json!({}));
    assert_eq!(got["staff"], json!([{ "id": "1", "name": "이서준", "dept": "영업", "plugin": "hr_records" }, { "id": "3", "name": "최도윤", "dept": null, "plugin": "hr_records" }]));
    assert_eq!(got["companies"], json!([{ "id": "7", "name": "새벽물류", "plugin": "sales_ledger" }, { "id": "i2", "name": "온누리", "plugin": "quotes_invoices" }]));
    assert_eq!(got["read_on"], Value::Null);
    go(&app, "rec.add", json!({ "kind": "company", "v": { "name": "새벽물류 부산" }, "source": { "plugin": "sales_ledger", "row": "7" } }));
    go(&app, "owner.add", json!({ "name": "이서준" }));
    let got = go(&app, "suggest.names", json!({}));
    assert_eq!((got["staff"][0]["name"].as_str(), got["companies"][0]["id"].as_str()), (Some("최도윤"), Some("i1")));
}

#[test]
fn a_plugin_that_is_not_there_offers_nothing() {
    let app = app();
    assert_eq!(go(&app, "suggest.names", json!({})), json!({ "staff": [], "companies": [], "read_on": null }));
    others(&app, full());
    go(&app, "suggest.names", json!({}));
    others(&app, json!({ "hr_records": "hr_records is not running", "sales_ledger": "0.0.9 is not in range ^0.1", "quotes_invoices": "it does not provide quotes_invoices_money_due" }));
    assert_eq!(go(&app, "suggest.names", json!({})), json!({ "staff": [], "companies": [], "read_on": null }));
}

#[test]
fn a_late_or_odd_answer_leaves_the_last_one_with_its_day() {
    let app = app();
    others(&app, json!({ "hr_records": "timed out", "sales_ledger": 3, "quotes_invoices": { "result": { "rows": "?" } } }));
    assert_eq!(go(&app, "suggest.names", json!({})), json!({ "staff": [], "companies": [], "read_on": null }));
    others(&app, full());
    go(&app, "suggest.names", json!({}));
    NOW.set(Some(on("2027-01-02", "10:00")));
    app.host.stand_in(|_, p| match p["id"].as_str().unwrap() {
        "hr_records" => Err("host.plugins.call timed out".into()),
        "sales_ledger" => Ok(json!([1, 2])),
        _ => Ok(json!({ "result": { "rows": [null, 5, { "id": {}, "name": "가" }, { "id": 1, "name": "바람상회" }] } })),
    });
    let got = go(&app, "suggest.names", json!({}));
    assert_eq!(got["read_on"], "2026-12-30");
    assert_eq!(got["staff"].as_array().unwrap().len(), 1, "one has left since: {got}");
    let names: Vec<&str> = got["companies"].as_array().unwrap().iter().filter_map(|c| c["name"].as_str()).collect();
    assert_eq!(names, ["새벽물류", "한빛 상사", "바람상회"]);
}

// ---------- what others may read ----------
/// As another plugin asks for it through the app.
fn given(app: &App, tool: &str, args: Value) -> Value {
    app.call(&format!("customer_management_{tool}"), &args).unwrap()["result"].clone()
}

#[test]
fn shares_dates_without_what_is_private() {
    let app = app();
    go(&app, "sample.load", json!({}));
    let firm = add(&app, "company", json!({ "name": "새벽물류" }), json!([]));
    let deal = add(&app, "deal", json!({ "name": "설치", "amount": 5000, "close": "2027-01-08" }), json!([firm]));
    act(&app, json!({ "type": "task", "title": "견적 보내기", "due": "2027-01-04", "due_time": "15:00", "links": [deal] }));
    let done = act(&app, json!({ "type": "task", "title": "끝난 일", "due": "2027-01-04" }));
    go(&app, "act.done", json!({ "ids": [done], "done": true }));
    act(&app, json!({ "type": "meeting", "body": "비밀 이야기", "at": on("2027-01-03", "23:30"), "end_at": on("2027-01-04", "00:30"), "outcome": "scheduled", "links": [firm] }));
    act(&app, json!({ "type": "meeting", "body": "취소", "at": on("2027-01-05", "10:00"), "outcome": "canceled", "links": [firm] }));
    let got = given(&app, "dates", json!({ "from": "2027-01-04", "to": "2027-01-08" }));
    let short: Vec<String> = got["dates"].as_array().unwrap().iter().map(|d| format!("{} {} {} {} {} {}", d["kind"].as_str().unwrap(), d["title"].as_str().unwrap(), d["date"], d["time"], d["end_date"], d["end_time"])).collect();
    assert_eq!(short, [
        r#"meeting 새벽물류 만남 "2027-01-03" "23:30" "2027-01-04" "00:30""#, r#"task 견적 보내기 "2027-01-04" "15:00" null null"#, r#"close 설치 "2027-01-08" null null null"#,
    ]);
    assert_eq!(got["more"], false);
    assert!(!got.to_string().contains("비밀") && !got.to_string().contains("5000"));
    go(&app, "rec.trash", json!({ "ids": [deal] }));
    assert_eq!(given(&app, "dates", json!({ "from": "2027-01-08", "to": "2027-01-08" }))["dates"], json!([]));
    assert!(app.call("customer_management_dates", &json!({ "from": "어제", "to": "2027-01-08" })).is_err());
}

#[test]
fn shares_no_more_than_500_dates() {
    let app = app();
    for i in 0..501 {
        act(&app, json!({ "type": "task", "title": format!("일 {i}"), "due": if i == 0 { "2027-01-02" } else { "2027-01-01" } }));
    }
    let got = given(&app, "dates", json!({ "from": "2027-01-01", "to": "2027-01-31" }));
    assert_eq!((got["dates"].as_array().unwrap().len(), &got["more"]), (500, &json!(true)));
    assert!(got["dates"].as_array().unwrap().iter().all(|d| d["date"] == "2027-01-01"));
}

#[test]
fn shares_company_names() {
    let app = app();
    go(&app, "sample.load", json!({}));
    go(&app, "rec.add", json!({ "kind": "company", "v": { "name": "새벽물류 부산", "phone": "010-0000-1234" }, "source": { "plugin": "sales_ledger", "row": "7" } }));
    add(&app, "company", json!({ "name": "한빛상사" }), json!([]));
    let gone = add(&app, "company", json!({ "name": "새벽유통" }), json!([]));
    go(&app, "rec.trash", json!({ "ids": [gone] }));
    let got = given(&app, "companies", json!({ "q": "부산 새벽" }));
    assert_eq!((&got["total"], &got["companies"][0]["name"], &got["companies"][0]["from"]), (&json!(1), &json!("새벽물류 부산"), &json!([{ "plugin": "sales_ledger", "id": "7" }])));
    assert!(!got.to_string().contains("1234"));
    let got = given(&app, "companies", json!({ "limit": 1 }));
    assert_eq!((&got["total"], got["companies"].as_array().unwrap().len()), (&json!(2), 1));
}

// ---------- notices ----------
fn task(app: &App, title: &str, due: &str, time: Value, remind: Value) -> i64 {
    act(app, json!({ "type": "task", "title": title, "due": due, "due_time": time, "remind": remind }))
}

#[test]
fn tells_of_a_task_once_when_its_time_comes() {
    let app = app();
    let told = || remind::told(&app, false).unwrap();
    let id = task(&app, "견적 보내기", "2026-12-30", json!("14:00"), json!(30));
    task(&app, "시각 없음", "2026-12-31", Value::Null, json!(0));
    task(&app, "알림 없음", "2026-12-30", json!("14:00"), Value::Null);
    task(&app, "이미 지난 때", "2026-12-30", json!("09:00"), json!(0));
    NOW.set(Some(at("13:29")));
    assert_eq!(told(), []);
    NOW.set(Some(at("13:30")));
    assert_eq!(told(), [("notice.task", json!({ "title": "견적 보내기", "when": "오늘 14:00" }))]);
    assert_eq!(told(), []);
    go(&app, "act.edit", json!({ "id": id, "set": { "due_time": "15:00" } }));
    NOW.set(Some(at("14:30")));
    assert_eq!(told().len(), 1, "another time is another notice");
    NOW.set(Some(on("2026-12-31", "09:00")));
    assert_eq!(told(), [("notice.task", json!({ "title": "시각 없음", "when": "오늘" }))]);
}

#[test]
fn does_not_tell_of_what_is_done_removed_or_made_up() {
    let app = app();
    go(&app, "sample.load", json!({}));
    let (done, gone) = (task(&app, "끝냄", "2026-12-30", json!("14:00"), json!(0)), task(&app, "지움", "2026-12-30", json!("14:00"), json!(0)));
    go(&app, "act.done", json!({ "ids": [done], "done": true }));
    go(&app, "act.trash", json!({ "ids": [gone] }));
    NOW.set(Some(on("2027-01-02", "10:00")));
    assert_eq!(remind::told(&app, false).unwrap(), []);
}

#[test]
fn after_a_start_what_was_missed_is_one_notice() {
    let app = app();
    task(&app, "가", "2026-12-30", json!("14:00"), json!(0));
    task(&app, "나", "2026-12-31", Value::Null, json!(0));
    task(&app, "다", "2027-01-01", json!("09:30"), json!(0));
    NOW.set(Some(on("2027-01-01", "08:00")));
    assert_eq!(remind::told(&app, true).unwrap(), [("notice.late", json!({ "n": 1 }))], "the first is older than a day");
    NOW.set(Some(on("2027-01-01", "09:30")));
    assert_eq!(remind::told(&app, true).unwrap(), [("notice.late", json!({ "n": 1 }))]);
    assert_eq!(remind::told(&app, true).unwrap(), []);
}

#[test]
fn a_minute_without_anything_leaves_the_screens_alone() {
    let app = app();
    go(&app, "boot", json!({}));
    let id = act(&app, json!({ "type": "task", "title": "월말 정산", "due": "2026-12-31", "repeat": { "every": 1, "unit": "month" } }));
    let rev = || go(&app, "rev", json!({}))["rev"].as_i64().unwrap();
    let was = rev();
    tick(&app).unwrap();
    assert_eq!(rev(), was);
    NOW.set(Some(on("2027-01-01", "09:00")));
    tick(&app).unwrap();
    assert!(rev() > was);
    assert_eq!(count(&app, &format!("SELECT count(*) FROM activities WHERE due = '2027-01-31' AND id <> {id}")), 1);
    let was = rev();
    tick(&app).unwrap();
    assert_eq!(rev(), was);
}

// ---------- files ----------
#[test]
fn exports_the_view_as_it_is() {
    let app = app();
    let firm = add(&app, "company", json!({ "name": "=새벽물류", "phone": "+82 2-000-0000", "revenue": 5000 }), json!([]));
    add(&app, "deal", json!({ "name": "설치, \"2차\"", "amount": 12_500_000, "close": "2027-01-08", "priority": "high" }), json!([firm]));
    add(&app, "deal", json!({ "name": "점검" }), json!([]));
    let args = json!({ "kind": "deal", "sort": [{ "key": "amount", "dir": "desc" }], "columns": ["name", "stage", "amount", "close", "priority", "company", "created"] });
    let got = go(&app, "export", args.clone());
    assert_eq!((&got["name"], &got["n"]), (&json!("거래 2026-12-30.csv"), &json!(2)));
    let text = std::fs::read_to_string(app.env().data.join(got["file"].as_str().unwrap())).unwrap();
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().collect();
    assert!(text.starts_with('\u{feff}'));
    assert_eq!(lines[0], "이름,단계,금액,마감 예정일,우선순위,거래처,만든 날");
    assert!(lines[1].starts_with("\"설치, \"\"2차\"\"\",") && lines[1].ends_with(",12500000,2027-01-08,높음,'=새벽물류,2026-12-30 10:00"), "{}", lines[1]);
    let some = go(&app, "export", json!({ "kind": "company", "columns": ["phone", "revenue"], "ids": [firm] }));
    let text = std::fs::read_to_string(app.env().data.join(some["file"].as_str().unwrap())).unwrap();
    assert!(text.ends_with("'+82 2-000-0000,5000\r\n"), "{text}");
    assert_eq!(app.call("export", &json!({ "kind": "contact" })).unwrap_err().1, "error.nothing");
}

#[test]
fn what_was_exported_can_come_back() {
    let app = app();
    add(&app, "contact", json!({ "last": "김", "first": "하늘", "email": "sky@a.example", "phone": "+82 10-0000-1234", "lifecycle": "lead" }), json!([]));
    let file = go(&app, "export", json!({ "kind": "contact", "columns": ["email", "last", "first", "phone", "lifecycle"] }));
    let table = go(&app, "import.split", json!({ "text": std::fs::read_to_string(app.env().data.join(file["file"].as_str().unwrap())).unwrap() }));
    let map = go(&app, "import.map", json!({ "what": "contact", "head": table["head"], "rows": [] }));
    assert_eq!(map["left"], json!([]));
    let got = go(&app, "import.check", json!({ "what": "contact", "mode": "both", "map": map["map"], "table": table }));
    assert_eq!((&got["added"], &got["edited"], &got["skipped"], &got["wrong"]), (&json!(0), &json!(0), &json!(1), &json!([])), "{got} {map}");
}

#[test]
fn many_lines_take_a_few_seconds() {
    let app = app();
    let rows: Vec<Value> = (0..csv::ROWS).map(|i| json!([format!("김하{i}"), format!("p{i}@f{}.example", i % 900), format!("거래처 {}", i % 900), format!("010-{:04}-{:04}", i / 100, i)])).collect();
    let args = json!({ "what": "both", "mode": "both", "table": { "head": ["이름", "이메일", "회사명", "전화"], "rows": rows },
        "map": [{ "kind": "contact", "key": "first" }, { "kind": "contact", "key": "email" }, { "kind": "company", "key": "name" }, { "kind": "contact", "key": "phone" }] });
    let start = Instant::now();
    let got = go(&app, "import.run", args);
    println!("5,000 lines: {:?}", start.elapsed());
    assert_eq!((&got["added"], &got["linked"]), (&json!(5900), &json!(5000)), "{got}");
}

#[test]
fn a_repeating_task_made_at_a_late_start_is_told_of() {
    let app = app();
    act(&app, json!({ "type": "task", "title": "매일", "due": "2026-12-30", "due_time": "11:00", "remind": 0, "repeat": { "every": 1, "unit": "day" } }));
    NOW.set(Some(at("11:00")));
    assert_eq!(remind::told(&app, false).unwrap().len(), 1);
    NOW.set(Some(on("2026-12-31", "12:00")));
    assert!(store::roll(&Cx::new(&app, How::Auto), &app.db().unwrap()).unwrap());
    assert_eq!(remind::told(&app, true).unwrap(), [("notice.late", json!({ "n": 1 }))]);
}

#[test]
fn a_deal_without_a_company_exports_none() {
    let app = app();
    let person = add(&app, "contact", json!({ "last": "김", "first": "하나" }), json!([]));
    add(&app, "deal", json!({ "name": "고객만 이은 거래" }), json!([person]));
    let got = go(&app, "export", json!({ "kind": "deal", "columns": ["name", "company", "contact"] }));
    let text = std::fs::read_to_string(app.env().data.join(got["file"].as_str().unwrap())).unwrap();
    assert!(text.contains("고객만 이은 거래,,김하나"), "{text}");
}
