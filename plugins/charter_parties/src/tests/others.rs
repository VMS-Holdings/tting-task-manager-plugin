use super::*;
use crate::{alerts, others};
use std::time::{Duration, Instant};

fn names(app: &App, field: &str, q: &str) -> Vec<(String, Value)> {
    let v = call(app, "suggest", json!({ "field": field, "q": q }));
    v["rows"].as_array().unwrap().iter().map(|r| (r["name"].as_str().unwrap().to_string(), r["from"].clone())).collect()
}

fn partners(app: &Arc<App>, wait: u64, answer: Result<(), &'static str>) {
    others::started(app);
    app.host.stand_in(move |method, params| {
        std::thread::sleep(Duration::from_millis(wait));
        answer?;
        assert_eq!(method, "host.plugins.call");
        match params["method"].as_str() {
            Some("customer_management_companies") => Ok(json!({ "summary": "2 companies", "result": { "total": 2, "companies": [{ "id": "c1", "name": "Narae Grain", "from": [] }, { "id": "c2", "name": "narae maritime", "from": [] }] } })),
            Some("hr_records_own_staff") if params["args"] == json!({}) => {
                Ok(json!({ "summary": "2 people", "result": { "people": [{ "id": 1, "name": "김나래", "dept": "", "joined": "2020-01-01", "left": null }, { "id": 2, "name": "김떠남", "dept": "", "joined": "2020-01-01", "left": "2026-01-01" }] } }))
            }
            _ => Err("method not found".into()),
        }
    });
}

#[test]
fn names_come_from_partners_after_the_own_ones() {
    let app = app();
    make(&app, "tc", "in", json!({ "vessel": "Solbaram", "party": "Narae Maritime" }));
    partners(&app, 0, Ok(()));
    assert_eq!(names(&app, "party", "nar"), [("Narae Maritime".to_string(), Value::Null), ("Narae Grain".to_string(), json!("customers"))]);
    assert_eq!(names(&app, "staff", "김"), [("김나래".to_string(), json!("staff"))]);
}

#[test]
fn without_partners_only_the_own_names_are_there() {
    let app = app();
    make(&app, "tc", "in", json!({ "vessel": "Solbaram", "party": "Narae Maritime" }));
    partners(&app, 0, Err("customer_management is not installed"));
    assert_eq!(names(&app, "party", "nar").len(), 1);
    assert!(names(&app, "staff", "").is_empty());
}

#[test]
fn a_late_partner_holds_nothing_up() {
    let app = app();
    make(&app, "tc", "in", json!({ "vessel": "Solbaram", "party": "Narae Maritime" }));
    partners(&app, 700, Ok(()));
    let begin = Instant::now();
    assert_eq!(names(&app, "party", "nar").len(), 1);
    assert!(begin.elapsed() < Duration::from_millis(600));
    std::thread::sleep(Duration::from_millis(900));
    assert_eq!(names(&app, "party", "nar").len(), 2);
}

fn told(app: &App) -> Vec<(&'static str, Value)> {
    alerts::now(app).unwrap()
}

fn task(app: &App, name: &str, date: &str) -> Value {
    call(app, "task.save", json!({ "name": name, "date": date, "base": "none" }))["task"]["id"].clone()
}

#[test]
fn a_day_is_told_once_in_the_morning() {
    let app = app();
    call(&app, "sample.load", json!({}));
    at("2026-12-31 07:59", 0);
    task(&app, "Call", "2027-01-01");
    assert!(told(&app).is_empty());
    at("2026-12-31 08:00", 0);
    assert_eq!(told(&app), [("notice.alone", json!({ "what": "Call" }))]);
    assert!(told(&app).is_empty());
    at("2027-01-01 08:30", 0);
    assert_eq!(told(&app).len(), 1);
}

#[test]
fn many_are_told_as_one_and_missed_ones_too() {
    let app = app();
    for n in 0..4 {
        task(&app, &format!("T{n}"), "2027-01-01");
    }
    task(&app, "Late", "2027-01-03");
    assert_eq!(told(&app), [("notice.many", json!({ "n": "4" }))]);
    at("2027-01-05 10:00", 0);
    assert_eq!(told(&app), [("notice.missed", json!({ "n": "5" }))]);
}

#[test]
fn nothing_is_told_when_it_is_turned_off() {
    let app = app();
    task(&app, "Call", "2027-01-01");
    call(&app, "settings.save", json!({ "set": { "notify": false } }));
    assert!(told(&app).is_empty());
}

#[test]
fn timetables() {
    let app = app();
    let ship = |side: &str, from: &str, months: i64| {
        make(&app, "tc", side, json!({ "vessel": "MV Solbaram", "party": side, "delivery": { "est": from }, "period": { "min": months, "max": months, "less": 0, "more": 0 }, "hire": [{ "id": "h1", "rate": "100" }] }))
    };
    ship("in", "2027-01-01 00:00", 4);
    ship("out", "2027-02-01 00:00", 2);
    ship("out", "2027-04-15 00:00", 2);
    let v = call(&app, "schedule", json!({ "what": "vessels", "from": "2027-01-01", "to": "2027-06-30" }));
    let lane = &v["lanes"][0];
    let bars: Vec<(&str, &str, &str)> = lane["bars"].as_array().unwrap().iter().map(|b| (b["what"].as_str().unwrap(), b["from"].as_str().unwrap(), b["to"].as_str().unwrap())).collect();
    assert_eq!(bars, [
        ("free", "2027-01-01 00:00", "2027-02-01 00:00"), ("out", "2027-02-01 00:00", "2027-04-01 00:00"), ("free", "2027-04-01 00:00", "2027-04-15 00:00"), ("out", "2027-04-15 00:00", "2027-06-15 00:00"),
    ]);
    assert_eq!((&lane["name"], &lane["bars"][3]["over"], &lane["bars"][1]["over"], lane["back"].as_array().unwrap().len()), (&json!("Solbaram"), &json!(true), &json!(false), 1));
    let v = call(&app, "schedule", json!({ "what": "hire", "from": "2030-01-01", "to": "2030-02-01" }));
    assert_eq!((&v["lanes"], &v["near"]), (&json!([]), &json!("2027-06-15")));
    assert_eq!(refused(&app, "schedule", json!({ "what": "hire", "from": "2027-01-01", "to": "2031-01-01" })), "error.schedule_long");
}

#[test]
fn a_table_for_a_spreadsheet() {
    let app = app();
    make(&app, "tc", "in", json!({ "vessel": "=1+1", "party": "A, \"B\"" }));
    let v = call(&app, "csv", json!({ "view": "all", "cols": ["title", "party"] }));
    let text = std::fs::read_to_string(app.env().data.join(v["file"].as_str().unwrap())).unwrap();
    assert!(text.starts_with('\u{feff}') && text.contains("'=1+1,\"A, \"\"B\"\"\"\r\n"), "{text}");
}

#[test]
fn a_dropped_file_comes_only_from_the_data_folder() {
    let app = sampled();
    let data = app.env().data;
    std::fs::create_dir_all(data.join("drops")).unwrap();
    std::fs::write(data.join("drops/a"), "MV X").unwrap();
    let outside = std::env::temp_dir().join(format!("outside-{}", plugin_kit::unique()));
    std::fs::write(&outside, "secret").unwrap();
    let put = |p: &std::path::Path| json!({ "path": p.to_str().unwrap(), "name": "a.txt" });
    let token = call(&app, "file.put", put(&data.join("drops/a")))["token"].clone();
    assert_eq!(call(&app, "file.add", json!({ "id": 1, "token": token }))["files"][0]["name"], "a.txt");
    for p in [outside.clone(), app.env().db, data.join("drops/../../x")] {
        assert_eq!(refused(&app, "file.put", put(&p)), "error.file_gone");
    }
    std::fs::remove_file(outside).unwrap();
}
