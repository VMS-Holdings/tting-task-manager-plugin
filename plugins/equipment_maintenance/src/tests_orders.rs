use crate::common::{PRICE, QTY};
use crate::orders::{Extra, state_of, sums};
use crate::tests_works::Bench;
use plugin_kit::serde_json::{Value, json};

#[test]
fn adds_up_an_order() {
    let lines = [(5, 299.0), (1, 200.15), (4, 105.65)].map(|(q, p)| (q * QTY, (p * PRICE as f64).round() as i64));
    assert_eq!(sums(lines.into_iter(), &[], "USD").total, 211_775);
    let extra = |percent: bool, value: i64| Extra { name: String::new(), percent, value: value * PRICE };
    let s = sums(lines.into_iter(), &[extra(true, 10), extra(false, -100)], "USD");
    assert_eq!((s.subtotal, s.extras, s.total), (211_775, vec![21_178, -10_000], 222_953));
    assert_eq!(sums([(150, 15_000)].into_iter(), &[], "KRW").total, 2);
}

#[test]
fn knows_how_much_came() {
    assert_eq!(state_of(&[(3500, 4500)]), "received");
    assert_eq!(state_of(&[(3500, 3500), (100, 0)]), "partial");
    assert_eq!(state_of(&[(3500, 0)]), "approved");
}

fn order(b: &Bench, part: i64) -> i64 {
    b.id("order.save", json!({ "items": [{ "part": part, "qty": 35, "price": 12 }, { "name": "Freight pallet", "qty": 1, "price": 5 }] }))
}

#[test]
fn goes_from_asked_to_done() {
    let b = Bench::new();
    let part = b.id("part.save", json!({ "name": "Belt", "stock": 4, "price": 10, "high": 20 }));
    let id = order(&b, part);
    let o = b.get("order", id);
    assert_eq!((&o["number"], &o["status"], &o["items"][0]["over"], &o["items"][1]["over"]), (&json!("PO-1"), &json!("waiting"), &json!(true), &json!(false)));
    assert_eq!(b.get("part", part)["counts"]["ordered"], 35);
    let first = o["items"][0]["id"].as_i64().unwrap();
    let get = |qty: i64| json!({ "id": id, "lines": [{ "item": first, "qty": qty }], "note": "" });
    assert_eq!(b.try_do("order.receive", get(6)), Err("error.order_moved".into()));
    b.put("order.approve", json!({ "id": id }));
    assert_eq!(b.try_do("order.approve", json!({ "id": id })), Err("error.order_moved".into()));
    b.put("order.receive", get(6));
    let p = b.get("part", part);
    assert_eq!((&p["stock"], &p["price"], &p["counts"]["ordered"], &p["log"][0]["ref_text"]), (&json!(10), &json!(11.2), &json!(29), &json!("PO-1")));
    assert_eq!(b.get("order", id)["status"], "partial");
    assert_eq!(b.try_do("order.cancel", json!({ "id": id })), Err("error.order_received".into()));
    assert_eq!(b.try_do("order.receive", get(-7)), Err("bad.qty".into()));
    b.put("order.receive", get(39));
    assert_eq!(b.get("part", part)["counts"]["ordered"], 0);
    assert_eq!(b.get("order", id)["status"], "partial");
    b.put("order.complete", json!({ "id": id }));
    assert_eq!(b.try_do("order.receive", get(1)), Err("error.order_moved".into()));
    assert_eq!(b.try_do("order.save", json!({ "id": id, "note": "x" })), Err("error.order_closed".into()));
    b.put("order.reopen", json!({ "id": id }));
    b.put("order.receive", get(-45));
    assert_eq!((&b.get("order", id)["status"], &b.get("part", part)["stock"]), (&json!("approved"), &json!(4)));
    b.put("order.cancel", json!({ "id": id, "reason": "" }));
    assert_eq!((&b.get("order", id)["status"], &b.get("part", part)["counts"]["ordered"]), (&json!("cancelled"), &json!(0)));
}

#[test]
fn receives_all_lines_or_none() {
    let b = Bench::new();
    let part = b.id("part.save", json!({ "name": "Belt", "stock": 4 }));
    let id = order(&b, part);
    b.put("order.approve", json!({ "id": id }));
    let first = b.get("order", id)["items"][0]["id"].clone();
    assert!(b.try_do("order.receive", json!({ "id": id, "lines": [{ "item": first, "qty": 1 }, { "item": 999, "qty": 1 }] })).is_err());
    assert_eq!((&b.get("part", part)["stock"], b.get("order", id)["receipts"].as_array().unwrap().len()), (&json!(4), 0));
}

#[test]
fn sends_a_rejected_order_again() {
    let b = Bench::new();
    let part = b.id("part.save", json!({ "name": "Belt" }));
    let id = order(&b, part);
    b.put("order.reject", json!({ "id": id, "reason": "too much" }));
    assert_eq!((&b.get("order", id)["reason"], &b.get("part", part)["counts"]["ordered"]), (&json!("too much"), &json!(0)));
    b.put("order.save", json!({ "id": id, "items": [{ "part": part, "qty": 5, "price": 12 }] }));
    let o = b.get("order", id);
    assert_eq!((&o["status"], &o["reason"], &o["total"], o["items"].as_array().unwrap().len()), (&json!("waiting"), &json!(""), &json!(60), 1));
}

#[test]
fn checks_what_a_form_sends() {
    let b = Bench::new();
    let part = b.id("part.save", json!({ "name": "Belt" }));
    let with = |more: Value| {
        let mut a = json!({ "items": [{ "part": part, "qty": 1, "price": 10 }] });
        crate::state::add(&mut a, more);
        b.try_do("order.save", a)
    };
    assert_eq!(with(json!({ "items": [] })), Err("bad.items".into()));
    assert_eq!(with(json!({ "items": [{ "name": "", "qty": 1 }] })), Err("bad.items".into()));
    assert_eq!(with(json!({ "items": [{ "part": part, "qty": 0 }] })), Err("bad.qty".into()));
    assert_eq!(with(json!({ "due": "2026-02-30" })), Err("bad.due".into()));
    assert_eq!(with(json!({ "extras": [{ "name": "", "kind": "amount", "value": -11 }] })), Err("bad.extras".into()));
    with(json!({ "number": "PO-1", "extras": [{ "name": "", "kind": "amount", "value": -10 }] })).unwrap();
    assert_eq!(with(json!({ "number": "po-1" })), Err("bad.number".into()));
    assert_eq!(with(json!({})).unwrap()["number"], "PO-2");
}

#[test]
fn refuses_a_third_place_instead_of_rounding() {
    let b = Bench::new();
    let part = b.id("part.save", json!({ "name": "Belt", "stock": 4 }));
    assert_eq!(b.try_do("part.stock", json!({ "id": part, "delta": 1.239 })), Err("bad.delta".into()));
    assert_eq!(b.try_do("part.save", json!({ "id": part, "low": 2.005 })), Err("bad.low".into()));
    assert_eq!(b.try_do("part.save", json!({ "id": part, "stock": 1.001 })), Err("bad.stock".into()));
    assert_eq!(b.try_do("order.save", json!({ "items": [{ "part": part, "qty": 1.005 }] })), Err("bad.qty".into()));
    b.put("part.stock", json!({ "id": part, "delta": 0.29 }));
    assert_eq!(b.get("part", part)["stock"], 4.29);
    b.put("prefs.save", json!({ "goal_repair": 2.5 }));
    assert_eq!(b.state()["prefs"]["goal_repair"], 2.5);
}
