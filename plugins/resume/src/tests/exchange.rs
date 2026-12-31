use super::{call, job, jobs, make};
use crate::app::App;
use crate::rpc::lock;
use crate::{exchange, tools};
use serde_json::{Value, json};
use std::sync::Arc;

/// The app answers with this for the Job applications plugin.
fn applications(app: &App, answer: Result<Value, String>) -> Value {
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        assert_eq!(*p, json!({ "id": "job_applications", "method": "job_applications_own_experiences", "args": {} }));
        answer.clone().map(|v| json!({ "summary": "", "result": v }))
    }));
    call(app, "experiences.read", json!({}))
}

fn story(id: &str, title: &str, from: Value) -> Value {
    json!({ "id": id, "title": title, "period": "2022.4 ~ 2022.9", "body": "손님이 돌아갔다. 줄을 <둘>로 나눴다.\n- 판매가 1.5배가 됐다.", "from": from })
}

fn stories() -> Result<Value, String> {
    Ok(json!({ "experiences": [story("1", "축제 부스", Value::Null), story("2", "카페", Value::Null)] }))
}

fn careers(app: &App) -> Vec<Value> {
    call(app, "resume_own_careers", json!({}))["result"]["careers"].as_array().unwrap().clone()
}

fn entries(open: &Value) -> Vec<Value> {
    open["doc"]["sections"].as_array().unwrap().iter().find(|s| s["kind"] == "experience").unwrap()["entries"].as_array().unwrap().clone()
}

#[test]
fn other_plugins_get_each_job_once() {
    let app = App::test("ko");
    let id = make(&app, "지원서");
    call(&app, "contact.save", json!({ "id": id, "force": true, "contact": { "name": "김하늘", "phone": "010-0000-0000" } }));
    let entry = job(&app, id, "점장", "들꽃상점", "2020.3 ~ 현재", &["<b>매출</b> 3억"]);
    let own = careers(&app);
    let mut keys: Vec<&String> = own[0].as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["company", "did", "end", "from", "id", "role", "start"]);
    assert_eq!((own.len(), &own[0]["start"], &own[0]["end"], &own[0]["did"]), (1, &json!("2020-03"), &json!("now"), &json!(["매출 3억"])));

    let copy = call(&app, "duplicate", json!({ "id": id }))["id"].clone();
    assert_eq!(careers(&app), own);
    call(&app, "entry.save", json!({ "id": copy, "section": "experience", "entry": entry, "force": true, "f": { "company": "들꽃상점", "role": "총괄" }, "did": [] }));
    let now = careers(&app);
    assert_eq!((now.len(), &now[0]["id"], &now[0]["role"]), (1, &own[0]["id"], &json!("총괄")), "the resume edited last speaks for the job");
    call(&app, "delete", json!({ "id": id }));
    assert_eq!(careers(&app)[0]["id"], own[0]["id"], "the number stays when the first resume is gone");

    let other = make(&app, "새로 쓴 것");
    for _ in 0..2 {
        job(&app, other, "알바", "카페", "2019", &[]);
    }
    assert_eq!(careers(&app).len(), 2, "the same words are one job");
}

#[test]
fn the_sample_is_not_given_even_as_a_copy() {
    let app = App::test("ko");
    let sample = call(&app, "sample.load", json!({}))["id"].clone();
    assert!(careers(&app).is_empty());
    let copy = call(&app, "duplicate", json!({ "id": sample }))["id"].clone();
    let again = call(&app, "duplicate", json!({ "id": copy }))["id"].clone();
    assert!(careers(&app).is_empty());
    let entry = entries(&call(&app, "open", json!({ "id": again })))[0]["id"].clone();
    call(&app, "entry.hide", json!({ "id": again, "section": "experience", "entry": entry, "hidden": true }));
    assert!(careers(&app).is_empty());
    call(&app, "entry.save", json!({ "id": again, "section": "experience", "entry": entry, "force": true, "f": { "company": "진짜 회사" }, "did": [] }));
    assert_eq!(careers(&app).iter().map(|c| c["company"].clone()).collect::<Vec<_>>(), ["진짜 회사"]);
}

#[test]
fn takes_only_the_picked_experiences_and_each_once() {
    let app = App::test("ko");
    let id = make(&app, "지원서");
    job(&app, id, "점장", "원래 회사", "2024", &["그대로"]);
    assert_eq!(applications(&app, stories())["rows"].as_array().unwrap().len(), 2);
    assert_eq!(jobs(&call(&app, "open", json!({ "id": id }))), ["원래 회사"], "reading adds nothing");
    let take = |rows: Value| app.call("experiences.take", &json!({ "id": id, "rows": rows }));
    assert_eq!(take(json!([{ "id": "1", "company": " " }])).unwrap()["problem"]["fields"], json!(["company"]));
    let out = take(json!([{ "id": "1", "company": "한빛대 축제" }])).unwrap();
    assert_eq!(jobs(&out["open"]), ["원래 회사", "한빛대 축제"]);
    let new = entries(&out["open"])[1].clone();
    assert_eq!((&new["id"], &new["f"]["role"], &new["f"]["start"], &new["f"]["end"]), (&out["id"], &json!("축제 부스"), &json!("2022-04"), &json!("2022-09")));
    assert_eq!(new["did"], json!(["손님이 돌아갔다.", "줄을 &lt;둘&gt;로 나눴다.", "판매가 1.5배가 됐다."]));
    assert_eq!(new["from"], json!({ "plugin": "job_applications", "id": "1" }));
    for wrong in [json!([{ "id": "1", "company": "a" }]), json!([{ "id": "2", "company": "a" }, { "id": "1", "company": "a" }]), json!([{ "id": "2", "company": "a" }, { "id": "2", "company": "a" }]), json!([{ "id": "9", "company": "a" }]), json!([]), Value::Null] {
        assert_eq!(take(wrong).unwrap_err().1, "error.take");
    }
    call(&app, "entry.save", json!({ "id": id, "section": "experience", "entry": new["id"], "force": true, "f": { "company": "고친 이름" }, "did": [] }));
    assert_eq!(careers(&app)[1]["from"], json!({ "plugin": "job_applications", "id": "1" }), "an edit keeps where it is from");
    call(&app, "undo", json!({ "id": id }));
    assert_eq!(jobs(&call(&app, "undo", json!({ "id": id }))["open"]), ["원래 회사"]);
    take(json!([{ "id": "1", "company": "다시" }])).unwrap();
    let other = make(&app, "다른 지원서");
    call(&app, "experiences.take", json!({ "id": other, "rows": [{ "id": "1", "company": "a" }] }));
}

#[test]
fn does_not_take_its_own_jobs_back() {
    let app = App::test("ko");
    let (mine, other) = (json!({ "plugin": "resume", "id": "1-1-1" }), json!({ "plugin": "somewhere", "id": "1" }));
    let seen = applications(&app, Ok(json!({ "experiences": [story("1", "a", mine.clone()), story("2", "b", other)] })));
    assert_eq!((seen["rows"].as_array().unwrap().len(), &seen["rows"][0]["id"]), (1, &json!("2")));
    assert_eq!(applications(&app, Ok(json!({ "experiences": [story("1", "a", mine)] }))), Value::Null);
}

#[test]
fn an_earlier_answer_stands_in_only_while_the_plugin_is_there() {
    let app = App::test("ko");
    let late = || Err("host.plugins.call timed out".to_string());
    assert_eq!(applications(&app, late()), Value::Null);
    applications(&app, stories());
    let seen = applications(&app, late());
    assert!(seen["rows"].as_array().unwrap().len() == 2 && seen["read_on"].is_i64());
    for gone in ["plugin job_applications is not running", "forbidden: job_applications does not provide job_applications_own_experiences", "forbidden: job_applications 0.2.0 is not in range \"^0.1\""] {
        applications(&app, stories());
        assert_eq!(applications(&app, Err(gone.into())), Value::Null, "{gone}");
        assert_eq!(applications(&app, late()), Value::Null, "nothing is kept after {gone}");
    }
}

#[test]
fn a_story_becomes_sentences_without_losing_words() {
    let bare = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    for (body, n) in [("한 줄", 1), ("1. 부스를 맡았다\n2. 줄을 나눴다", 2), ("We cut costs by 3.5 percent, e.g. milk. It held.", 2), ("売上を伸ばした。人も増えた。", 2)] {
        let out = exchange::sentences(body);
        assert_eq!((out.len(), bare(&out.concat())), (n, bare(body)), "{out:?}");
    }
    for body in ["가".repeat(3000), "가나다 ".repeat(750), "했다. ".repeat(750), "줄\n".repeat(1500)] {
        let out = exchange::sentences(&body);
        assert!(out.len() <= 20 && out.iter().all(|s| s.chars().count() <= 500 && !s.is_empty()), "{}", out.len());
        assert_eq!(bare(&out.concat()), bare(&body));
    }
}

#[test]
fn a_tool_takes_experiences_like_the_screen() {
    let app = App::test("ko");
    let id = make(&app, "지원서");
    let read = || tools::call(&app, "resume_from_job_applications", &json!({ "resume": id }), None, false).unwrap()["result"].clone();
    assert_eq!(read(), json!({ "experiences": [] }));
    applications(&app, stories());
    let take = |company: &str| tools::call(&app, "resume_edit_entry", &json!({ "action": "take_experiences", "resume": id, "experiences": [{ "id": "2", "company": company, "role": "주말 담당" }] }), None, false);
    assert!(take("").unwrap_err().1.contains("`company`"));
    assert_eq!(take("한빛카페").unwrap()["result"]["entries"].as_array().unwrap().len(), 1);
    assert!(take("한빛카페").unwrap_err().1.contains("resume_from_job_applications"));
    assert_eq!((&read()["experiences"][0]["taken"], &read()["experiences"][1]["taken"]), (&json!(false), &json!(true)));
}

#[test]
fn gives_the_same_through_the_tool() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    let id = make(&app, "지원서");
    job(&app, id, "점장", "들꽃상점", "2020.3 ~ 현재", &["<b>매출</b> 3억"]);
    let given = call(&app, "resume_own_careers", json!({}));
    assert_eq!((given.as_object().unwrap().len(), &given["summary"]), (2, &json!("1 jobs.")));
    assert!(app.call("share.careers", &json!({})).is_err(), "the call of earlier versions is gone");
    assert_eq!(given["result"]["careers"][0]["company"], "들꽃상점");
    let on = app.handle("activate", &json!({ "host": { "data_dir": app.env().data, "db_path": app.env().db, "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    for name in tools::GIVES {
        assert!(on["methods"].as_array().unwrap().contains(&json!(name)), "{name}");
        let tool = on["tools"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
    }
}

/// Version 0.1.3 read the same experiences with another call. What was taken then is not offered again.
#[test]
fn what_an_earlier_version_took_is_still_marked() {
    let app = super::stored::stored();
    let seen = applications(&app, stories());
    assert_eq!(seen["rows"].as_array().unwrap().len(), 2);
    let of = tools::call(&app, "resume_from_job_applications", &json!({ "resume": 1 }), None, false).unwrap()["result"]["experiences"].clone();
    assert_eq!((&of[0]["id"], &of[0]["taken"], &of[1]["taken"]), (&json!("1"), &json!(true), &json!(false)));
    let again = app.call("experiences.take", &json!({ "id": 1, "rows": [{ "id": "1", "company": "a" }] }));
    assert_eq!(again.unwrap_err().1, "error.take");
}
