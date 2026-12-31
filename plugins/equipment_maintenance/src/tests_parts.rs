use crate::common::{DAY, PRICE};
use crate::parts::{Counts, average, is_short, proposal};
use crate::tests_works::Bench;
use plugin_kit::db;
use plugin_kit::serde_json::{Value, json};

#[test]
fn counts_what_can_be_used() {
    let c = Counts { stock: 4400, assigned: 200, reserved: 100, ..Counts::default() };
    assert_eq!(c.available(), 4300);
    assert_eq!(Counts { stock: -200, ..Counts::default() }.available(), -200);
    assert!(is_short(500, Some(600)) && !is_short(600, Some(600)));
    assert!(!is_short(0, None) && !is_short(0, Some(0)));
}

#[test]
fn averages_the_price() {
    let p = |n: f64| Some((n * PRICE as f64).round() as i64);
    assert_eq!(average(400, p(10.0), 600, p(12.0)), p(11.2));
    assert_eq!(average(0, p(10.0), 600, p(12.0)), p(12.0));
    assert_eq!(average(-200, p(10.0), 600, p(12.0)), p(12.0));
    assert_eq!(average(400, None, 600, p(12.0)), p(12.0));
    assert_eq!(average(400, p(10.0), 600, None), p(10.0));
    assert_eq!(average(400, p(10.0), -100, p(12.0)), p(10.0));
    assert_eq!(average(400, p(10.0), 400, Some(0)), p(5.0));
    assert_eq!(average(200, p(1.0), 100, p(2.0)), Some(13_333));
}

#[test]
fn proposes_how_many_to_order() {
    assert_eq!(proposal(4400, 1200, None, Some(6000)), Some(400));
    assert_eq!(proposal(-200, 0, None, Some(1000)), Some(1200));
    assert_eq!(proposal(900, 200, Some(100), Some(1000)), None);
    assert_eq!(proposal(500, 0, Some(600), None), Some(100));
    assert_eq!(proposal(600, 0, Some(600), None), None);
    assert_eq!(proposal(0, 0, None, None), None);
}

fn kept_right(b: &Bench) {
    let wrong = "SELECT COUNT(*) FROM parts p WHERE stock <> (SELECT COALESCE(SUM(delta), 0) FROM stock_log WHERE part_id = p.id)
        OR stock <> COALESCE((SELECT stock FROM stock_log WHERE part_id = p.id ORDER BY id DESC LIMIT 1), 0)";
    assert_eq!(db::count(&b.c, wrong, []).unwrap(), 0);
}

#[test]
fn keeps_every_change_of_the_stock() {
    let b = Bench::new();
    let id = b.id("part.save", json!({ "name": "Belt", "stock": 4, "price": 10, "low": 5, "high": 12 }));
    assert_eq!(b.get("part", id)["log"][0]["why"], "start");
    b.put("part.stock", json!({ "id": id, "delta": 6, "price": 12 }));
    let p = b.get("part", id);
    assert_eq!((&p["stock"], &p["price"], &p["short"], &p["suggest"]), (&json!(10), &json!(11.2), &json!(false), &json!(2)));
    assert_eq!(b.try_do("part.stock", json!({ "id": id, "delta": -1 })), Err("bad.note_needed".into()));
    assert_eq!(b.try_do("part.stock", json!({ "id": id, "delta": 0 })), Err("bad.delta".into()));
    b.put("part.stock", json!({ "id": id, "delta": -12.5, "note": "lost" }));
    b.put("part.save", json!({ "id": id, "stock": 1.25 }));
    let p = b.get("part", id);
    let why: Vec<&str> = p["log"].as_array().unwrap().iter().map(|l| l["why"].as_str().unwrap()).collect();
    assert_eq!((why, &p["stock"], &p["price"]), (vec!["edit", "take", "restock", "start"], &json!(1.25), &json!(11.2)));
    kept_right(&b);
}

#[test]
fn checks_what_a_form_sends() {
    let b = Bench::new();
    for (args, wrong) in [
        (json!({ "name": " " }), "bad.name"),
        (json!({ "name": "a", "location": null }), "bad.location"),
        (json!({ "name": "a", "location": 999 }), "bad.location"),
        (json!({ "name": "a", "low": 5, "high": 4 }), "bad.high"),
        (json!({ "name": "a", "low": -1 }), "bad.low"),
        (json!({ "name": "a", "lead": -1 }), "bad.lead"),
        (json!({ "name": "a", "price": "x" }), "bad.price"),
        (json!({ "name": "a", "stock": "x" }), "bad.stock"),
    ] {
        assert_eq!(b.try_do("part.save", args), Err(wrong.into()));
    }
    let id = b.id("part.save", json!({ "name": "a", "low": 5, "high": 5, "lead": 0 }));
    let p = b.get("part", id);
    assert_eq!((&p["lead_days"], &p["lead_from"], &p["unit"]), (&json!(0), &json!("own"), &json!("개")));
}

#[test]
fn warns_of_the_same_part_and_of_a_change_meanwhile() {
    let b = Bench::new();
    let id = b.id("part.save", json!({ "name": "Belt", "code": "B-1", "vendor_code": "V-1" }));
    let same = |args: Value| b.put("part.save", args)["same"][0]["by"].clone();
    assert_eq!(same(json!({ "name": "belt" })), "name");
    assert_eq!(same(json!({ "name": "x", "vendor_code": "v-1" })), "vendor_code");
    assert_eq!(same(json!({ "name": "x", "code": "b-1" })), "code");
    b.id("part.save", json!({ "name": "belt", "force_same": true }));
    b.put("part.save", json!({ "id": id, "version": 1, "bin": "A" }));
    let clash = b.put("part.save", json!({ "id": id, "version": 1, "bin": "B" }));
    assert_eq!((&clash["conflict"], &clash["now"]["bin"]), (&json!(true), &json!("A")));
    b.put("part.save", json!({ "id": id, "version": 1, "bin": "B", "force": true }));
    assert_eq!(b.get("part", id)["bin"], "B");
    assert_eq!(b.put("part.save", json!({ "id": 999, "bin": "B" }))["gone"], true);
}

#[test]
fn lets_go_of_a_deleted_part_and_takes_it_back() {
    let b = Bench::new();
    let id = b.id("part.save", json!({ "name": "Belt", "stock": 5 }));
    let work = b.id("work.save", json!({ "title": "w", "parts": [{ "part": id, "qty": 2 }] }));
    b.put("work.part_state", json!({ "work": work, "state": "reserved" }));
    assert_eq!(b.get("part", id)["available"], 3);
    b.put("part.delete", json!({ "ids": [id] }));
    let line = b.get("work", work)["parts"][0].clone();
    assert_eq!((&line["gone"], &line["state"]), (&json!(true), &json!("assigned")));
    let twin = b.id("part.save", json!({ "name": "Belt" }));
    assert_eq!(b.put("part.restore", json!({ "ids": [id] }))["same"][0]["id"], twin);
    assert!(!b.state()["parts"].as_array().unwrap().iter().any(|p| p["id"] == id));
    b.put("part.restore", json!({ "ids": [id], "force_same": true }));
    assert_eq!(b.get("part", id)["counts"]["assigned"], 2);
}

#[test]
fn shows_what_was_used_by_month() {
    let b = Bench::new();
    let id = b.id("part.save", json!({ "name": "Belt", "stock": 5 }));
    b.now.set(b.now.get() - 40 * DAY);
    let work = b.id("work.save", json!({ "title": "w", "parts": [{ "part": id, "qty": 2 }] }));
    b.put("work.complete", json!({ "id": work }));
    b.now.set(b.now.get() + 40 * DAY);
    let p = b.get("part", id);
    assert_eq!((p["months"].as_array().unwrap().len(), &p["months"][10]), (12, &json!({ "month": "2026-11", "used": 2 })));
    assert_eq!((&p["log"][1]["ref_text"], &p["works"][0]), (&json!("#1"), &json!(work)));
    kept_right(&b);
}
