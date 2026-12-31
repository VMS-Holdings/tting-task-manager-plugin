use crate::app::{self, This};
use crate::common::{Cx, DAY, HOUR, moment};
use crate::works::took;
use crate::works_parts::excess;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, Env};
use std::cell::Cell;

/// One storage whose clock the test sets.
pub struct Bench {
    pub c: Connection,
    pub env: Env,
    pub now: Cell<i64>,
}

/// 2026-12-30 09:00 on this computer.
pub fn morning() -> i64 {
    moment("2026-12-30T09:00:00".parse().unwrap())
}

impl Bench {
    pub fn new() -> Self {
        let app = App::test(This, env!("CARGO_MANIFEST_DIR"), "ko");
        app::ready(&app).unwrap();
        Bench { c: app.db().unwrap(), env: app.env(), now: Cell::new(morning()) }
    }

    pub fn x(&self) -> Cx<'_> {
        Cx { c: &self.c, env: &self.env, now: self.now.get() }
    }

    /// One call in one transaction, a millisecond after the last.
    pub fn try_do(&self, method: &str, args: Value) -> Result<Value, String> {
        self.now.set(self.now.get() + 1);
        self.c.execute_batch("SAVEPOINT one").unwrap();
        let out = app::write(&self.x(), method, &args);
        self.c.execute_batch(if out.is_ok() { "RELEASE one" } else { "ROLLBACK TO one; RELEASE one" }).unwrap();
        out.map_err(|e| e.1)
    }

    pub fn put(&self, method: &str, args: Value) -> Value {
        self.try_do(method, args.clone()).unwrap_or_else(|e| panic!("{method} {args}: {e}"))
    }

    pub fn id(&self, method: &str, args: Value) -> i64 {
        self.put(method, args)["id"].as_i64().unwrap()
    }

    pub fn get(&self, kind: &str, id: i64) -> Value {
        app::read(&self.x(), "detail", &json!({ "kind": kind, "id": id })).unwrap_or_else(|e| panic!("{kind} {id}: {e:?}"))
    }

    pub fn state(&self) -> Value {
        app::read(&self.x(), "state", &json!({})).unwrap()
    }

    pub fn name(&self, list: &str, name: &str) -> i64 {
        crate::names::find_or_make(&self.x(), list, name).unwrap()
    }

    pub fn part(&self, name: &str, stock: f64, price: Value) -> i64 {
        let location = self.name("locations", "기본 창고");
        self.id("part.save", json!({ "name": name, "location": location, "stock": stock, "price": price }))
    }

    pub fn stock(&self, part: i64) -> Value {
        self.get("part", part)["stock"].clone()
    }

    pub fn told(&self, kind: &str, id: i64) -> Vec<String> {
        self.get(kind, id)["story"].as_array().unwrap().iter().map(|s| s["what"].as_str().unwrap().to_string()).collect()
    }
}

#[test]
fn a_new_work_has_its_number_and_defaults() {
    let b = Bench::new();
    let made = b.put("work.save", json!({ "title": " 벨트 교체 ", "due": b.now.get() + DAY }));
    let w = b.get("work", made["id"].as_i64().unwrap());
    assert_eq!((&w["number"], &w["title"], &w["status"], &w["kind"], &w["priority"]), (&json!(1), &json!("벨트 교체"), &json!("open"), &json!("reactive"), &json!("none")));
    assert_eq!(w["due"], json!(moment("2026-12-31T12:00:00".parse().unwrap())));
    assert_eq!((&w["due_time"], &w["ready"], &w["took"]), (&json!(false), &Value::Null, &Value::Null));
    assert_eq!(b.try_do("work.save", json!({ "title": " " })), Err("bad.title".into()));
    assert_eq!(b.try_do("work.save", json!({ "title": "가".repeat(256) })), Err("bad.title".into()));
    assert_eq!(b.try_do("work.save", json!({ "title": "a", "asset": 99 })), Err("bad.asset".into()));
    assert_eq!(b.put("work.save", json!({ "title": "둘째" }))["number"], 2);
    b.put("work.delete", json!({ "ids": [2] }));
    assert_eq!(b.put("work.save", json!({ "title": "셋째" }))["number"], 3);
}

#[test]
fn late_begins_after_the_due_time() {
    let b = Bench::new();
    let noon = moment("2026-12-30T12:00:00".parse().unwrap());
    let id = b.id("work.save", json!({ "title": "a", "due": noon }));
    b.now.set(noon);
    assert_eq!(b.get("work", id)["late"], false);
    b.now.set(noon + 60_000);
    assert_eq!(b.get("work", id)["late"], true);
    b.put("work.complete", json!({ "id": id }));
    assert_eq!(b.get("work", id)["late"], false);
}

#[test]
fn a_form_opened_before_a_change_does_not_overwrite_it() {
    let b = Bench::new();
    let id = b.id("work.save", json!({ "title": "a" }));
    let version = b.get("work", id)["version"].clone();
    b.put("work.save", json!({ "id": id, "version": version, "title": "b" }));
    let clash = b.put("work.save", json!({ "id": id, "version": version, "title": "c" }));
    assert_eq!((&clash["conflict"], &clash["now"]["title"]), (&json!(true), &json!("b")));
    b.put("work.save", json!({ "id": id, "version": version, "title": "c", "force": true }));
    assert_eq!(b.get("work", id)["title"], "c");
    assert_eq!(b.put("work.save", json!({ "id": 77, "title": "c" })), json!({ "gone": true }));
    let told = b.get("work", id)["story"][1].clone();
    assert_eq!((&told["what"], &told["data"]), (&json!("changed"), &json!({ "field": "title", "from": "a", "to": "b" })));
}

#[test]
fn the_first_start_is_kept_and_many_change_at_once() {
    let b = Bench::new();
    let ids = [b.id("work.save", json!({ "title": "a" })), b.id("work.save", json!({ "title": "b", "priority": "high", "due": b.now.get() }))];
    b.put("work.set", json!({ "ids": [ids[0]], "status": "doing" }));
    let started = b.get("work", ids[0])["started"].clone();
    assert!(started.is_i64());
    b.put("work.set", json!({ "ids": [ids[0]], "status": "hold" }));
    b.put("work.set", json!({ "ids": ids, "status": "doing", "priority": null, "due": null }));
    let (one, two) = (b.get("work", ids[0]), b.get("work", ids[1]));
    assert_eq!(one["started"], started);
    assert_eq!((&two["status"], &two["priority"], &two["due"]), (&json!("doing"), &json!("none"), &Value::Null));
    assert_eq!(b.try_do("work.set", json!({ "ids": ids, "status": "done" })), Err("bad.status".into()));
}

#[test]
fn finishing_twice_takes_the_parts_once() {
    let b = Bench::new();
    let part = b.part("평벨트", 5.0, json!(100));
    let asset = b.id("asset.save", json!({ "name": "컨베이어", "state": "down", "planned": false }));
    let request = b.id("request.save", json!({ "title": "소리", "asset": asset }));
    let work = b.put("request.approve", json!({ "id": request, "work": { "parts": [{ "part": part, "qty": 1.5 }] } }))["work"].as_i64().unwrap();
    let done = b.put("work.complete", json!({ "id": work, "repair": "바꿈", "up": true }));
    assert_eq!(done["issued"], json!([{ "part": part, "qty": 1.5, "stock": 3.5 }]));
    assert_eq!(b.put("work.complete", json!({ "id": work })), json!({ "id": work, "issued": [] }));
    assert_eq!(b.stock(part), json!(3.5));
    let w = b.get("work", work);
    assert_eq!((&w["status"], &w["repair"], &w["parts"][0]["state"]), (&json!("done"), &json!("바꿈"), &json!("issued")));
    assert_eq!((&b.get("request", request)["status"], &b.get("asset", asset)["state"]), (&json!("done"), &json!("up")));

    b.put("work.set", json!({ "ids": [work], "status": "open" }));
    assert_eq!((b.stock(part), &b.get("request", request)["status"], &b.get("work", work)["done"]), (json!(3.5), &json!("approved"), &Value::Null));
    b.put("work.part_state", json!({ "work": work, "state": "assigned" }));
    assert_eq!(b.stock(part), json!(5));
}

#[test]
fn an_issued_part_keeps_its_price() {
    let b = Bench::new();
    let part = b.part("오일", 4.0, json!(10));
    let work = b.id("work.save", json!({ "title": "a", "parts": [{ "part": part, "qty": 1 }] }));
    b.put("work.complete", json!({ "id": work }));
    b.put("part.stock", json!({ "id": part, "delta": 6, "price": 50 }));
    assert_eq!(b.get("work", work)["total"], 10);
    assert_ne!(b.get("part", part)["price"], json!(10));
}

#[test]
fn holding_more_than_there_is_asks_first() {
    assert_eq!((excess(120, 150), excess(-2, 3), excess(3, 3)), (30, 3, 0));
    let b = Bench::new();
    let part = b.part("필터", 3.0, Value::Null);
    let with = |qty: i64| b.id("work.save", json!({ "title": "a", "parts": [{ "part": part, "qty": qty }] }));
    let (one, two) = (with(2), with(2));
    b.put("work.part_state", json!({ "work": one, "state": "reserved" }));
    assert_eq!(b.get("part", part)["available"], 1);
    assert_eq!((&b.get("work", one)["ready"], &b.get("work", two)["ready"]), (&json!("all"), &json!("no")));

    let ask = b.put("work.part_state", json!({ "work": two, "state": "kitted" }))["over"][0].clone();
    let held = b.get("work", one)["parts"][0]["id"].clone();
    assert_eq!((&ask["stock"], &ask["committed"], &ask["over"], &ask["others"][0]["id"], &ask["others"][0]["number"]), (&json!(3), &json!(4), &json!(1), &held, &json!(1)));
    assert_eq!(b.get("work", two)["parts"][0]["state"], "assigned");

    b.put("work.part_state", json!({ "work": two, "state": "kitted", "force": true }));
    assert_eq!((&b.get("work", one)["clash"], &b.get("work", two)["clash"], &b.get("work", two)["ready"]), (&json!(true), &json!(true), &json!("no")));
    // Between states that hold, nothing more is held.
    assert!(b.put("work.part_state", json!({ "work": two, "state": "staged" }))["over"].is_null());

    b.put("work.part_state", json!({ "work": two, "state": "assigned" }));
    b.put("work.part_state", json!({ "work": two, "state": "reserved", "release": [held] }));
    assert_eq!((&b.get("work", one)["parts"][0]["state"], &b.get("work", two)["parts"][0]["state"]), (&json!("assigned"), &json!("reserved")));
    assert!(b.told("work", one).contains(&"part_released".to_string()));
    let line = b.get("work", two)["parts"][0]["id"].clone();
    assert_eq!(b.put("work.part", json!({ "id": line, "qty": 4 }))["over"][0]["over"], 1);
    assert_eq!(b.get("work", two)["parts"][0]["qty"], 2);
}

#[test]
fn some_parts_ready_is_some() {
    let b = Bench::new();
    let (there, short) = (b.part("볼트", 2.0, Value::Null), b.part("패킹", 0.0, Value::Null));
    let work = b.id("work.save", json!({ "title": "a", "parts": [{ "part": there, "qty": 2 }, { "part": short, "qty": 1 }] }));
    assert_eq!(b.get("work", work)["ready"], "some");
    b.put("part.delete", json!({ "ids": [there] }));
    let w = b.get("work", work);
    assert_eq!((&w["ready"], &w["parts"][0]["gone"], &w["parts"][0]["name"]), (&json!("no"), &json!(true), &json!("볼트")));
}

#[test]
fn one_part_is_one_line_unless_its_price_differs() {
    let b = Bench::new();
    let part = b.part("볼트", 20.0, json!(2));
    let work = b.id("work.save", json!({ "title": "a" }));
    let first = b.id("work.part", json!({ "work": work, "part": part, "qty": 1.25 }));
    assert_eq!(b.id("work.part", json!({ "work": work, "part": part, "qty": 2 })), first);
    b.put("work.part", json!({ "work": work, "part": part, "qty": 1, "price": 3 }));
    let w = b.get("work", work);
    let lines: Vec<(Value, Value)> = w["parts"].as_array().unwrap().iter().map(|l| (l["qty"].clone(), l["price"].clone())).collect();
    assert_eq!(lines, [(json!(3.25), json!(2)), (json!(1), json!(3))]);
    for qty in [json!(0), json!(-1), json!(1.005), json!("x")] {
        assert_eq!(b.try_do("work.part", json!({ "work": work, "part": part, "qty": qty })), Err("bad.qty".into()));
    }
}

#[test]
fn sums_round_each_line_and_count_what_has_no_price() {
    let b = Bench::new();
    let (priced, free) = (b.part("벨트", 9.0, json!(1850.2)), b.part("나사", 9.0, Value::Null));
    let work = b.id("work.save", json!({ "title": "a", "parts": [{ "part": priced, "qty": 3 }, { "part": free, "qty": 1 }] }));
    b.put("work.time", json!({ "work": work, "kind": "work", "minutes": 50, "rate": 30000 }));
    b.put("work.time", json!({ "work": work, "kind": "inspection", "minutes": 25, "rate": 20001 }));
    let sums = b.get("work", work)["sums"].clone();
    assert_eq!(sums, json!({ "parts": 5551, "times": 33334, "costs": 0, "total": 38885, "unpriced": 1 }));
    b.put("prefs.save", json!({ "currency": "USD" }));
    b.put("work.cost", json!({ "work": work, "kind": "travel", "amount": 679.9 }));
    let sums = b.get("work", work)["sums"].clone();
    assert_eq!((&sums["parts"], &sums["costs"]), (&json!(5550.6), &json!(679.9)));
    assert_eq!(b.try_do("work.cost", json!({ "work": work, "kind": "travel", "amount": 0 })), Err("bad.amount".into()));
    assert_eq!(b.try_do("work.time", json!({ "work": work, "kind": "work", "minutes": 0 })), Err("bad.minutes".into()));
    assert_eq!(b.try_do("work.time", json!({ "work": work, "kind": "work", "minutes": 59_941 })), Err("bad.minutes".into()));
}

#[test]
fn another_currency_keeps_the_numbers() {
    let b = Bench::new();
    let work = b.id("work.save", json!({ "title": "a" }));
    b.put("work.cost", json!({ "work": work, "kind": "travel", "amount": 12000 }));
    b.put("prefs.save", json!({ "currency": "EUR" }));
    assert_eq!(b.get("work", work)["costs"][0]["amount"], 12000);
    b.put("prefs.save", json!({ "currency": "JPY", "rate": 1.5 }));
    assert_eq!(b.get("work", work)["total"], 12000);
    assert_eq!((&b.state()["prefs"]["digits"], &b.state()["prefs"]["rate"]), (&json!(0), &json!(1.5)));
}

#[test]
fn a_copy_takes_the_parts_and_no_more() {
    let b = Bench::new();
    let part = b.part("벨트", 9.0, json!(5));
    let work = b.id("work.save", json!({ "title": "a", "priority": "high", "due": b.now.get(), "parts": [{ "part": part, "qty": 2, "price": 7 }] }));
    b.put("work.time", json!({ "work": work, "kind": "work", "minutes": 5 }));
    b.put("comment.save", json!({ "kind": "work", "of": work, "text": "메모" }));
    b.put("work.complete", json!({ "id": work, "repair": "바꿈" }));
    let copy = b.get("work", b.id("work.save", json!({ "copy": work })));
    assert_eq!((&copy["title"], &copy["priority"], &copy["status"], &copy["due"], &copy["repair"]), (&json!("a"), &json!("high"), &json!("open"), &Value::Null, &json!("")));
    assert_eq!((&copy["parts"][0]["state"], &copy["parts"][0]["own_price"], copy["times"].as_array().unwrap().len()), (&json!("assigned"), &json!(7), 0));
    assert_eq!(b.told("work", copy["id"].as_i64().unwrap()), ["copied"]);
}

#[test]
fn a_cancelled_or_deleted_work_lets_go_of_its_parts() {
    let b = Bench::new();
    let part = b.part("벨트", 5.0, Value::Null);
    let request = b.id("request.save", json!({ "title": "소리" }));
    let work = b.put("request.approve", json!({ "id": request, "work": { "parts": [{ "part": part, "qty": 2 }] } }))["work"].as_i64().unwrap();
    b.put("work.part_state", json!({ "work": work, "state": "staged" }));
    b.put("work.cancel", json!({ "id": work, "reason": "중복" }));
    assert_eq!(b.get("part", part)["available"], 5);
    let r = b.get("request", request);
    assert_eq!((&r["status"], &r["reason"]), (&json!("cancelled"), &json!("중복")));
    assert_eq!(b.try_do("work.part", json!({ "work": work, "part": part, "qty": 1 })), Err("error.work_finished".into()));
    b.put("work.set", json!({ "ids": [work], "status": "open" }));
    assert_eq!((&b.get("request", request)["status"], &b.get("work", work)["reason"]), (&json!("approved"), &json!("")));

    b.put("work.part_state", json!({ "work": work, "state": "issued" }));
    b.put("work.part", json!({ "work": work, "part": part, "qty": 1 }));
    b.put("work.part_state", json!({ "work": work, "ids": [b.get("work", work)["parts"][1]["id"]], "state": "reserved" }));
    b.put("work.delete", json!({ "ids": [work] }));
    assert_eq!((b.stock(part), &b.get("part", part)["available"], &b.get("request", request)["work_deleted"]), (json!(3), &json!(3), &json!(true)));
    assert_eq!(b.state()["trash"]["works"][0]["number"], 1);
    b.put("work.restore", json!({ "ids": [work] }));
    let w = b.get("work", work);
    assert_eq!((&w["parts"][0]["state"], &w["parts"][1]["state"]), (&json!("issued"), &json!("assigned")));
    assert_eq!(b.get("request", request)["work_deleted"], false);
}

#[test]
fn took_is_from_the_start_unless_it_lies_after_the_end() {
    assert_eq!(took(Some(8 * HOUR), 0, 17 * HOUR), 9 * HOUR);
    assert_eq!(took(Some(18 * HOUR), 7 * HOUR, 17 * HOUR), 10 * HOUR);
    assert_eq!(took(None, 7 * HOUR, 17 * HOUR), 10 * HOUR);
}

#[test]
fn comments_and_causes_stand_in_the_story() {
    let b = Bench::new();
    let me = b.id("name.save", json!({ "list": "people", "name": "한소라" }));
    b.put("prefs.save", json!({ "me": me }));
    let asset = b.id("asset.save", json!({ "name": "펌프" }));
    let work = b.id("work.save", json!({ "title": "a", "asset": asset }));
    let comment = b.id("comment.save", json!({ "kind": "work", "of": work, "text": "확인 중" }));
    b.put("comment.save", json!({ "id": comment, "text": "확인함" }));
    let told = b.get("work", work)["story"][1].clone();
    assert_eq!((&told["body"], &told["by"], told["edited"].is_i64()), (&json!("확인함"), &json!(me), true));
    assert_eq!(b.try_do("comment.save", json!({ "kind": "work", "of": work, "text": " " })), Err("bad.text".into()));
    assert_eq!(b.try_do("comment.save", json!({ "kind": "work", "of": 99, "text": "a" })), Err("error.gone".into()));

    let mut cause = json!({ "work": work, "category": "기계", "problems": ["소음", "소음"], "failures": ["마모"], "causes": ["오래 씀"], "remedies": [] });
    assert_eq!(b.try_do("cause.save", cause.clone()), Err("bad.remedies".into()));
    cause["remedies"] = json!(["교체"]);
    let id = b.id("cause.save", cause);
    let kept = b.get("asset", asset)["causes"][0].clone();
    assert_eq!((&kept["work_number"], &kept["problems"]), (&json!(1), &json!(["소음"])));
    let category = b.state()["causes"][0].clone();
    b.put("choice.delete", json!({ "id": category["id"] }));
    assert_eq!(b.get("work", work)["causes"][0]["category"], "기계");
    b.put("cause.delete", json!({ "id": id }));
    b.put("comment.delete", json!({ "id": comment }));
    assert_eq!(b.told("work", work), ["made", "cause_added", "cause_removed"]);
}
