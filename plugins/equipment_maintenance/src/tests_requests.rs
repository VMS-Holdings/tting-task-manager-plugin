use crate::common::DAY;
use crate::requests::{overlap, pairs};
use crate::tests_works::Bench;
use plugin_kit::serde_json::{Value, json};

fn alike(a: &str, b: &str) -> f64 {
    let (both, sum) = overlap(&pairs(a), &pairs(b));
    if sum == 0 { 0.0 } else { (both as f64 / sum as f64 * 100.0).round() / 100.0 }
}

#[test]
fn titles_are_alike_by_their_pairs_of_letters() {
    assert_eq!(alike("컨베이어 2호 벨트 소음", "2호 컨베이어 벨트에서 소리가 나요"), 0.43);
    assert_eq!(alike("유압 프레스 기름 샘", "프레스 바닥에 기름이 샘"), 0.38);
    assert_eq!(alike("컨베이어 2호 벨트 소음", "컨베이어 2호 비상정지 버튼 파손"), 0.45);
    assert_eq!((alike("샘", "샘"), alike("", ""), alike("Belt!", "belt")), (0.0, 0.0, 1.0));
}

#[test]
fn a_request_takes_the_place_of_its_machine_only_when_it_has_none() {
    let b = Bench::new();
    let (hall, yard) = (b.name("locations", "2공장"), b.name("locations", "마당"));
    let asset = b.id("asset.save", json!({ "name": "펌프", "location": hall }));
    let one = b.id("request.save", json!({ "title": "샘", "asset": asset }));
    let two = b.id("request.save", json!({ "title": "샘", "asset": asset, "location": yard }));
    assert_eq!((&b.get("request", one)["location"], &b.get("request", two)["location"]), (&json!(hall), &json!(yard)));
    assert_eq!((&b.get("request", one)["art"], b.state()["counts"]["requests"].clone()), (&json!("pump"), json!(2)));
    b.put("request.read", json!({ "id": one, "read": true }));
    assert_eq!(b.state()["counts"]["requests"], 1);
}

#[test]
fn a_request_and_its_stop_are_saved_together_or_not_at_all() {
    let b = Bench::new();
    let asset = b.id("asset.save", json!({ "name": "펌프" }));
    let ahead = json!({ "title": "멈춤", "asset": asset, "stop": { "planned": false, "since": b.now.get() + DAY } });
    assert_eq!(b.try_do("request.save", ahead), Err("bad.since".into()));
    assert_eq!(b.state()["requests"], json!([]));
    assert_eq!(b.try_do("request.save", json!({ "title": "멈춤", "stop": { "planned": false } })), Err("bad.asset".into()));
    b.put("request.save", json!({ "title": "멈춤", "asset": asset, "stop": { "planned": false } }));
    let a = b.get("asset", asset);
    assert_eq!((&a["state"], &a["planned"], &a["failures"]), (&json!("down"), &json!(false), &json!(1)));
}

#[test]
fn only_one_answer_counts() {
    let b = Bench::new();
    let id = b.id("request.save", json!({ "title": "소리", "priority": "high" }));
    let made = b.put("request.approve", json!({ "id": id, "work": { "title": "벨트 교체" } }));
    let w = b.get("work", made["work"].as_i64().unwrap());
    assert_eq!((&w["title"], &w["priority"], &w["request"], &w["request_number"]), (&json!("벨트 교체"), &json!("high"), &json!(id), &json!(1)));
    assert_eq!(b.try_do("request.approve", json!({ "id": id })), Err("error.request_taken".into()));
    assert_eq!(b.try_do("request.decide", json!({ "id": id, "act": "cancel", "reason": "a" })), Err("error.request_taken".into()));
    assert_eq!(b.try_do("request.save", json!({ "id": id, "title": "b" })), Err("error.request_locked".into()));
    assert_eq!(b.state()["works"].as_array().unwrap().len(), 1);
    b.put("request.delete", json!({ "ids": [id] }));
    assert_eq!(b.try_do("request.approve", json!({ "id": id })), Err("error.gone".into()));
    assert_eq!((&b.state()["works"], &b.state()["trash"]["works"][0]["title"]), (&json!([]), &json!("벨트 교체")));
}

#[test]
fn a_rejected_request_can_be_approved_again() {
    let b = Bench::new();
    let id = b.id("request.save", json!({ "title": "소리" }));
    assert_eq!(b.try_do("request.decide", json!({ "id": id, "act": "reject", "reason": " " })), Err("bad.reason".into()));
    b.put("request.decide", json!({ "id": id, "act": "reject", "reason": "정상" }));
    assert_eq!(b.try_do("request.approve", json!({ "id": id })), Err("error.request_rejected".into()));
    b.put("request.approve", json!({ "id": id, "again": true }));
    let r = b.get("request", id);
    assert_eq!((&r["status"], &r["reason"], &r["story"][1]["data"]["reason"]), (&json!("approved"), &json!(""), &json!("정상")));
}

#[test]
fn an_approval_whose_work_fails_leaves_the_request_waiting() {
    let b = Bench::new();
    let id = b.id("request.save", json!({ "title": "소리" }));
    assert_eq!(b.try_do("request.approve", json!({ "id": id, "work": { "parts": [{ "part": 9, "qty": 1 }] } })), Err("bad.part".into()));
    assert_eq!((&b.get("request", id)["status"], &b.state()["works"]), (&json!("pending"), &json!([])));
}

#[test]
fn similar_requests_are_near_in_place_and_time() {
    let b = Bench::new();
    let line = b.id("asset.save", json!({ "name": "컨베이어 2호" }));
    let motor = b.id("asset.save", json!({ "name": "모터", "parent": line }));
    let other = b.id("asset.save", json!({ "name": "컨베이어 3호" }));
    let hall = b.name("locations", "1공장");
    b.now.set(b.now.get() - 15 * DAY);
    b.put("request.save", json!({ "title": "컨베이어 2호 벨트 소음", "asset": line }));
    b.now.set(b.now.get() + 15 * DAY);
    let one = b.id("request.save", json!({ "title": "컨베이어 2호 벨트 소음", "asset": line, "location": hall }));
    let two = b.id("request.save", json!({ "title": "2호 컨베이어 벨트에서 소리가 나요", "asset": motor }));
    b.put("request.save", json!({ "title": "컨베이어 2호 벨트 소음", "asset": other, "location": hall }));
    let nowhere = b.id("request.save", json!({ "title": "컨베이어 2호 벨트 소음", "location": hall }));
    let near = |id: i64| -> Vec<(Value, Value)> { b.get("request", id)["similar"].as_array().unwrap().iter().map(|s| (s["number"].clone(), s["score"].clone())).collect() };
    assert_eq!(near(one), [(json!(5), json!(1.0)), (json!(3), json!(0.43))]);
    assert_eq!(near(nowhere).len(), 2);
    assert_eq!(b.state()["requests"].as_array().unwrap().iter().find(|r| r["id"] == two).unwrap()["similar"], 1);

    let work = b.put("request.approve", json!({ "id": two }))["work"].clone();
    assert_eq!(near(one).len(), 2);
    b.put("work.complete", json!({ "id": work }));
    assert_eq!(near(one).len(), 1);
    b.put("request.merge", json!({ "keep": one, "reject": [nowhere] }));
    let r = b.get("request", nowhere);
    assert_eq!((&r["status"], &r["reason"]), (&json!("rejected"), &json!("#2 와 같은 신고")));
    assert_eq!(b.try_do("request.merge", json!({ "keep": one, "reject": [nowhere] })), Err("error.request_taken".into()));
}

#[test]
fn a_file_goes_with_the_work_and_stays_with_the_request() {
    let b = Bench::new();
    b.c.execute("INSERT INTO files (id, name, mime, size, path, created) VALUES (7, 'a.png', 'image/png', 1, 'a', 1)", []).unwrap();
    let id = b.id("request.save", json!({ "title": "소리", "files": [7] }));
    let work = b.put("request.approve", json!({ "id": id }))["work"].as_i64().unwrap();
    assert_eq!((&b.get("request", id)["files"][0]["id"], &b.get("work", work)["files"][0]["name"]), (&json!(7), &json!("a.png")));
    b.put("request.save", json!({ "title": "x" }));
    assert_eq!(b.told("work", work), ["made_from_request"]);
}
