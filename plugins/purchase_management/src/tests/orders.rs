use super::*;

#[test]
fn a_new_order_is_filled_from_vendor_item_and_settings() {
    let shop = Shop::new();
    let v = id(&shop.call("vendors.save", json!({ "name": "봄들", "terms": "next_month_end" }))["vendor"]);
    let i = shop.item("원두", v, 1_700);
    shop.price(v, i, 5, 1_720, 4);
    let o = shop.call("orders.create", json!({ "vendor_id": v, "lines": [{ "item_id": i }] }))["order"].clone();
    assert_eq!((&o["number"], &o["terms"], &o["deadline"], &o["arrival"]), (&json!("P00001"), &json!("next_month_end"), &json!("2026-12-31"), &json!("2027-01-04")));
    assert_eq!((&o["lines"][0]["qty"], &o["lines"][0]["price"], &o["lines"][0]["unit"]), (&json!(5_000), &json!(17_200_000), &json!("개")));
    assert_eq!(shop.no("orders.create", json!({})), "error.vendor_needed");
    assert_eq!(shop.draft(v, &[])["number"], "P00002");
}

#[test]
fn the_price_follows_quantity_and_day() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("원두", v, 1_700);
    let old = shop.price(v, i, 5, 1_720, 4);
    let o = shop.draft(v, &[(i, 4)]);
    let line = &o["lines"][0];
    assert_eq!((&line["price"], &line["hint"]), (&json!(17_000_000), &json!({ "min_qty": 5_000, "price": 17_200_000 })));
    let set = |field: &str, value: Value| shop.call("lines.set", json!({ "id": line["id"], "field": field, "value": value }))["order"]["lines"][0].clone();
    assert_eq!((&set("qty", json!(5_000))["price"], &set("qty", json!(4_000))["price"]), (&json!(17_200_000), &json!(17_000_000)));

    let own = set("price", json!(9_000_000));
    assert_eq!((&own["own_price"], &set("qty", json!(6_000))["price"]), (&json!(true), &json!(9_000_000)));
    let back = set("price", Value::Null);
    assert_eq!((&back["own_price"], &back["price"]), (&json!(false), &json!(17_200_000)));

    // The cheapest after the discount, only on the days it holds, both ends counted.
    shop.call("prices.save", json!({ "vendor_id": v, "item_id": i, "min_qty": 5_000, "price": 20_000_000, "discount": 5_000, "from_day": "2026-12-01", "to_day": "2026-12-31" }));
    let cheap = set("qty", json!(7_000));
    assert_eq!((&cheap["price"], &cheap["discount"]), (&json!(20_000_000), &json!(5_000)));
    let after = shop.call("orders.set", json!({ "id": o["id"], "field": "deadline", "value": "2027-01-01" }))["order"]["lines"][0].clone();
    assert_eq!((&after["price"], &after["discount"], &after["arrival"]), (&json!(17_200_000), &json!(0), &json!("2027-01-05")));
    // Of two that cost the same the one written later holds.
    shop.price(v, i, 5, 1_720, 9);
    assert_eq!(set("qty", json!(8_000))["arrival"], "2027-01-10");
    shop.call("prices.delete", json!({ "id": old }));
}

#[test]
fn without_a_price_list_the_last_order_tells_and_then_the_cost() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let (i, none) = (shop.item("원두", v, 1_700), id(&shop.call("items.save", json!({ "name": "설탕" }))["item"]));
    let first = shop.draft(v, &[(i, 2), (none, 1)]);
    assert_eq!(all(&first["lines"], "price"), [json!(17_000_000), json!(0)]);
    let line = first["lines"][0]["id"].clone();
    shop.call("lines.set", json!({ "id": line, "field": "price", "value": 15_000_000 }));
    shop.call("lines.set", json!({ "id": line, "field": "discount", "value": 1_000 }));
    shop.call("lines.set", json!({ "id": line, "field": "arrival", "value": "2027-01-03" }));
    assert_eq!(shop.draft(v, &[(i, 2)])["lines"][0]["price"], 17_000_000);
    shop.call("orders.confirm", json!({ "ids": [first["id"]] }));
    let next = shop.draft(v, &[(i, 2)])["lines"][0].clone();
    assert_eq!((&next["price"], &next["discount"], &next["arrival"]), (&json!(15_000_000), &json!(1_000), &json!("2027-01-03")));
}

#[test]
fn a_discount_and_a_day_of_the_person_stay() {
    let shop = Shop::new();
    let (v, w) = (shop.vendor("봄들"), shop.vendor("하늘"));
    let i = shop.item("원두", v, 1_700);
    shop.price(v, i, 1, 1_000, 4);
    shop.price(w, i, 1, 900, 2);
    let o = shop.draft(v, &[(i, 3), (i, 1)]);
    let line = o["lines"][0]["id"].clone();
    shop.call("lines.set", json!({ "id": line, "field": "discount", "value": 500 }));
    shop.call("lines.set", json!({ "id": line, "field": "arrival", "value": "2027-02-01" }));
    let o = shop.call("orders.set", json!({ "id": o["id"], "field": "vendor_id", "value": w }))["order"].clone();
    assert_eq!(all(&o["lines"], "price"), [json!(9_000_000), json!(9_000_000)]);
    assert_eq!(all(&o["lines"], "discount"), [json!(500), json!(0)]);
    assert_eq!(all(&o["lines"], "arrival"), [json!("2027-02-01"), json!("2027-01-02")]);
    // Also when the vendor's own discount changes.
    shop.call("prices.save", json!({ "vendor_id": w, "item_id": i, "min_qty": 2_000, "price": 8_000_000, "discount": 100, "lead_days": 2 }));
    let more = |line: &Value| shop.call("lines.set", json!({ "id": line["id"], "field": "qty", "value": 4_000 }))["order"]["lines"].clone();
    assert_eq!((&more(&o["lines"][0])[0]["discount"], &more(&o["lines"][1])[1]["discount"]), (&json!(500), &json!(100)));
    // The day at the head goes to every line, and an empty one gives them back theirs.
    let set = |day: &str| shop.call("orders.set", json!({ "id": o["id"], "field": "arrival", "value": day }))["order"].clone();
    assert_eq!(all(&set("2027-03-01")["lines"], "arrival"), [json!("2027-03-01"), json!("2027-03-01")]);
    assert_eq!(set("")["arrival"], "2027-01-02");
}

#[test]
fn sums_leave_out_sections_and_round_each_rate_once() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("시럽", v, 0);
    let o = shop.call("orders.create", json!({ "vendor_id": v, "lines": [{ "item_id": i, "qty": 3_000, "price": 12_505_000 }, { "item_id": i, "qty": 1_000, "price": 500_000 }] }))["order"].clone();
    shop.call("lines.set", json!({ "id": o["lines"][0]["id"], "field": "discount", "value": 1_000 }));
    shop.call("lines.set", json!({ "id": o["lines"][0]["id"], "field": "tax", "value": 1_000 }));
    let o = shop.call("lines.add", json!({ "order_id": o["id"], "kind": "section", "name": "겨울 메뉴", "before": o["lines"][0]["id"] }))["order"].clone();
    assert_eq!(o["lines"][0]["kind"], "section");
    assert_eq!((&o["net"], &o["total"], &o["items"]), (&json!(3_426), &json!(3_764), &json!(2)));
    assert_eq!(o["taxes"], json!([{ "rate": 0, "net": 50, "tax": 0 }, { "rate": 1_000, "net": 3_376, "tax": 338 }]));
    shop.call("lines.set", json!({ "id": o["lines"][1]["id"], "field": "qty", "value": 999_999_999_000_i64 }));
    let before = shop.get(&o)["total"].clone();
    assert_eq!(shop.no("lines.set", json!({ "id": o["lines"][1]["id"], "field": "price", "value": 9_007_199_254_740_991_i64 })), "error.amount_large");
    assert_eq!(shop.get(&o)["total"], before);
}

#[test]
fn input_is_checked_where_it_comes_in() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let o = shop.draft(v, &[(shop.item("원두", v, 1), 1)]);
    let line = |field: &str, value: Value| shop.no("lines.set", json!({ "id": o["lines"][0]["id"], "field": field, "value": value }));
    assert_eq!([line("qty", json!(-1)), line("qty", json!("2")), line("qty", json!(1.5)), line("discount", json!(10_001)), line("arrival", json!("2026-02-30"))], ["error.number", "error.number", "error.number", "error.number", "error.day"]);
    let head = |field: &str, value: Value| shop.no("orders.set", json!({ "id": o["id"], "field": field, "value": value }));
    assert_eq!([head("terms", json!("soon")), head("buyer", json!("가".repeat(121))), head("deadline", json!(""))], ["error.terms", "error.text_long", "error.day"]);
    assert!(head("rev", json!(1)).starts_with("no such field"));
    assert_eq!(shop.no("orders.get", json!({ "id": 99 })), "error.gone");
}

#[test]
fn a_field_changed_meanwhile_is_told_and_not_overwritten() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let o = shop.draft(v, &[(shop.item("원두", v, 1), 10)]);
    let line = &o["lines"][0]["id"];
    let set = |value: i64, was: i64, force: bool| shop.call("lines.set", json!({ "id": line, "field": "qty", "value": value, "was": was, "force": force }));
    set(12_000, 10_000, false);
    assert_eq!(set(15_000, 10_000, false), json!({ "clash": { "field": "qty", "now": 12_000 } }));
    assert_eq!(set(12_000, 10_000, false)["order"]["lines"][0]["qty"], 12_000);
    assert_eq!(set(15_000, 10_000, true)["order"]["lines"][0]["qty"], 15_000);
    let head = shop.call("orders.set", json!({ "id": o["id"], "field": "note", "value": "문 앞", "was": "창고" }));
    assert_eq!(head, json!({ "clash": { "field": "note", "now": "" } }));
    // Another field changed does not matter.
    assert_eq!(shop.call("orders.set", json!({ "id": o["id"], "field": "note", "value": "문 앞", "was": "" }))["order"]["note"], "문 앞");
}

#[test]
fn lines_move_and_go_and_come_back() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let (a, b, c) = (shop.item("가", v, 1), shop.item("나", v, 1), shop.item("다", v, 1));
    let o = shop.draft(v, &[(a, 1), (b, 1), (c, 1)]);
    let names = |o: &Value| all(&o["lines"], "name");
    let moved = shop.call("lines.move", json!({ "id": o["lines"][2]["id"], "before": o["lines"][0]["id"] }));
    assert_eq!(names(&moved["order"]), ["다", "가", "나"]);
    assert_eq!(names(&shop.call("lines.move", json!({ "id": o["lines"][2]["id"], "before": null }))["order"]), ["가", "나", "다"]);
    let gone = shop.call("lines.delete", json!({ "id": o["lines"][1]["id"] }));
    assert_eq!(names(&gone["order"]), ["가", "다"]);
    shop.call("undo", json!({ "token": gone["undo"] }));
    assert_eq!(names(&shop.get(&o)), ["가", "나", "다"]);
    assert_eq!(shop.no("undo", json!({ "token": gone["undo"] })), "error.undo_gone");
}

#[test]
fn confirming_twice_makes_one_receipt() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let (i, j) = (shop.item("원두", v, 1_000), shop.item("컵", v, 10));
    shop.price(v, i, 1, 1_000, 4);
    let empty = shop.draft(v, &[(i, 0)]);
    assert_eq!(shop.no("orders.confirm", json!({ "ids": [empty["id"]] })), "error.no_lines");
    let o = shop.draft(v, &[(i, 3), (j, 0)]);
    let first = shop.call("orders.confirm", json!({ "ids": [o["id"]] }));
    let again = shop.call("orders.confirm", json!({ "ids": [o["id"]] }));
    assert!(again["undo"].is_null() && again["done"] == json!([o["id"]]));
    let o = shop.get(&o);
    assert_eq!((&o["state"], &o["received"], &o["billed"], &o["next"], &o["due"]), (&json!("order"), &json!("none"), &json!("nothing"), &json!("receive"), &json!("2027-01-04")));
    assert_eq!(o["receipts"].as_array().unwrap().len(), 1);
    // A line without a quantity is not waited for.
    assert_eq!(shop.open_receipt(&o)["lines"].as_array().unwrap().len(), 1);
    shop.call("undo", json!({ "token": first["undo"] }));
    let back = shop.get(&o);
    assert_eq!((&back["state"], &back["confirmed_day"], back["receipts"].as_array().unwrap().len()), (&json!("draft"), &json!(""), 0));
}

#[test]
fn a_late_confirmation_counts_the_days_from_today() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let (i, j) = (shop.item("원두", v, 1_000), shop.item("컵", v, 10));
    shop.price(v, i, 1, 1_000, 4);
    shop.price(v, j, 1, 10, 6);
    let o = shop.draft(v, &[(i, 3), (j, 1)]);
    shop.call("orders.set", json!({ "id": o["id"], "field": "deadline", "value": "2026-12-28" }));
    shop.call("lines.set", json!({ "id": o["lines"][1]["id"], "field": "arrival", "value": "2027-01-20" }));
    let o = shop.call("orders.confirm", json!({ "ids": [o["id"]] }))["order"].clone();
    assert_eq!(all(&o["lines"], "arrival"), [json!("2027-01-04"), json!("2027-01-20")]);
    assert_eq!(o["due"], "2027-01-04");
}

#[test]
fn an_order_of_a_large_amount_waits_for_an_approval() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("원두", v, 100);
    shop.sql("UPDATE meta SET value = json_set(value, '$.approve_from', 1000, '$.lock', json('true')) WHERE key = 'settings'");
    let o = shop.draft(v, &[(i, 10)]);
    let ids = json!({ "ids": [o["id"]] });
    assert_eq!(shop.call("orders.confirm", ids.clone())["order"]["state"], "approval");
    assert_eq!(shop.call("orders.confirm", ids.clone())["order"]["next"], "approve");
    let back = shop.call("orders.reject", json!({ "id": o["id"], "why": "비싸요" }))["order"].clone();
    assert_eq!((&back["state"], &back["history"][0]["body"]), (&json!("draft"), &json!("비싸요")));
    shop.call("orders.confirm", ids);
    assert_eq!(shop.no("orders.approve", json!({ "id": o["id"], "by": " " })), "error.approver_needed");
    let o = shop.call("orders.approve", json!({ "id": o["id"], "by": "이도현" }))["order"].clone();
    assert_eq!((&o["state"], &o["approved_by"], &o["locked"], o["receipts"].as_array().unwrap().len()), (&json!("order"), &json!("이도현"), &json!(true), 1));
    assert_eq!(shop.no("orders.approve", json!({ "id": o["id"], "by": "이도현" })), "error.not_waiting");

    // One that was under the amount asks for the name once it reaches it, and is left alone until then.
    let small = shop.order(v, &[(i, 9)]);
    shop.call("orders.lock", json!({ "id": small["id"], "on": false }));
    let more = |by: Value| shop.call("lines.set", json!({ "id": small["lines"][0]["id"], "field": "qty", "value": 12_000, "approver": by }));
    assert_eq!(more(Value::Null), json!({ "needs_approval": true, "total": 1_200 }));
    let same = shop.get(&small);
    assert_eq!((&same["total"], &shop.open_receipt(&small)["lines"][0]["due_qty"]), (&json!(900), &json!(9_000)));
    let done = more(json!("이도현"));
    assert_eq!((&done["order"]["total"], &done["order"]["approved_by"]), (&json!(1_200), &json!("이도현")));
}

#[test]
fn a_confirmed_order_keeps_its_lines_and_a_locked_one_everything() {
    let shop = Shop::new();
    let (v, w) = (shop.vendor("봄들"), shop.vendor("하늘"));
    let (i, j) = (shop.item("원두", v, 1_000), shop.item("컵", v, 10));
    let o = shop.order(v, &[(i, 3)]);
    let line = o["lines"][0]["id"].clone();
    assert_eq!(shop.no("lines.delete", json!({ "id": line })), "error.line_fixed");
    assert_eq!(shop.no("catalog.set", json!({ "order_id": o["id"], "item_id": i, "qty": 0 })), "error.line_fixed");
    assert_eq!(shop.no("lines.set", json!({ "id": line, "field": "item_id", "value": j })), "error.item_fixed");
    assert_eq!(shop.no("orders.set", json!({ "id": o["id"], "field": "vendor_id", "value": w })), "error.vendor_fixed");
    assert_eq!(shop.call("lines.add", json!({ "order_id": o["id"], "kind": "item", "item_id": j, "qty": 2_000 }))["order"]["items"], 2);
    assert_eq!(all(&shop.open_receipt(&o)["lines"], "due_qty"), [json!(3_000), json!(2_000)]);

    shop.call("orders.lock", json!({ "id": o["id"], "on": true }));
    assert_eq!(shop.no("lines.set", json!({ "id": line, "field": "qty", "value": 1 })), "error.locked");
    assert_eq!(shop.no("orders.cancel", json!({ "ids": [o["id"]] })), "error.locked");
    // Goods and bills still go through.
    shop.receive(&o, &[3, 2], Value::Null);
    assert_eq!(shop.bill_of(&o)["total"], 3_020);
    assert_eq!(shop.no("orders.lock", json!({ "id": shop.draft(v, &[])["id"], "on": true })), "error.lock_confirmed");
}

#[test]
fn cancelling_is_refused_while_there_are_goods_or_bills() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("원두", v, 1_000);
    let (free, came) = (shop.order(v, &[(i, 1)]), shop.order(v, &[(i, 2)]));
    let done = shop.receive(&came, &[1], json!("later"));
    assert_eq!(shop.no("orders.cancel", json!({ "ids": [came["id"]] })), "error.has_receipt");
    shop.bill_of(&came);
    assert_eq!(shop.no("orders.cancel", json!({ "ids": [came["id"]] })), "error.has_bill");
    // Of several the ones that can be are cancelled.
    let out = shop.call("orders.cancel", json!({ "ids": [came["id"], free["id"]] }));
    assert_eq!((&out["done"], &out["refused"][0]["number"], &out["refused"][0]["error"]), (&json!([free["id"]]), &came["number"], &json!("error.has_bill")));
    assert_eq!(shop.no("undo", json!({ "token": done["undo"] })), "error.undo_changed");

    let free_now = shop.get(&free);
    assert_eq!((&free_now["state"], &free_now["due"], free_now["receipts"].as_array().unwrap().len()), (&json!("cancelled"), &json!(""), 0));
    assert_eq!(shop.no("orders.delete", json!({ "ids": [came["id"]] })), "error.cancel_first");
    let again = shop.call("orders.reopen", json!({ "ids": [free["id"]] }))["order"].clone();
    assert_eq!((&again["state"], &again["confirmed_at"]), (&json!("draft"), &Value::Null));
    shop.call("orders.confirm", json!({ "ids": [free["id"]] }));
    assert_eq!(shop.open_receipt(&free)["number"], "IN00004");
    shop.call("orders.cancel", json!({ "ids": [free["id"]] }));
    shop.call("orders.delete", json!({ "ids": [free["id"]] }));
    assert_eq!(shop.no("orders.get", json!({ "id": free["id"] })), "error.gone");
    // A number is not given again.
    assert_eq!(shop.draft(v, &[])["number"], "P00003");
}

#[test]
fn an_order_can_go_after_all_goods_went_back() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("원두", v, 1_000);
    let o = shop.order(v, &[(i, 2)]);
    let done = shop.receive(&o, &[2], Value::Null)["receipt"].clone();
    shop.call("receipts.return", json!({ "id": done["id"], "lines": [{ "order_line_id": done["lines"][0]["order_line_id"], "qty": 2_000 }], "reason": "", "again": false }));
    assert_eq!(shop.get(&o)["received"], "none");
    shop.call("orders.cancel", json!({ "ids": [o["id"]] }));
    shop.call("orders.delete", json!({ "ids": [o["id"]] }));
    assert_eq!(shop.call("items.get", json!({ "id": i }))["moves"], json!([]));
}

#[test]
fn an_id_that_comes_back_does_not_find_an_old_history() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("원두", v, 1_000);
    shop.call("rules.set", json!({ "item_id": i, "min": 5_000 }));
    let made = shop.call("need.order", json!({ "items": null }));
    shop.call("undo", json!({ "token": made["undo"] }));
    let o = shop.draft(v, &[]);
    assert_eq!((&o["id"], o["history"].as_array().unwrap().len()), (&made["orders"][0]["id"], 1));
}

#[test]
fn a_copy_starts_today() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("원두", v, 1_000);
    shop.price(v, i, 1, 900, 4);
    let o = shop.draft(v, &[(i, 3)]);
    shop.call("orders.set", json!({ "id": o["id"], "field": "deadline", "value": "2026-12-01" }));
    shop.call("lines.set", json!({ "id": o["lines"][0]["id"], "field": "arrival", "value": "2026-12-20" }));
    shop.call("orders.set", json!({ "id": o["id"], "field": "note", "value": "문 앞" }));
    let new = shop.call("orders.copy", json!({ "ids": [o["id"]] }))["order"].clone();
    assert_eq!((&new["number"], &new["deadline"], &new["arrival"], &new["note"], &new["total"]), (&json!("P00002"), &json!("2026-12-31"), &json!("2027-01-04"), &json!("문 앞"), &json!(2_700)));
}

#[test]
fn quotes_to_one_vendor_become_one() {
    let shop = Shop::new();
    let (v, w) = (shop.vendor("봄들"), shop.vendor("하늘"));
    let (i, j) = (shop.item("원두", v, 100), shop.item("컵", v, 10));
    let make = |vendor: i64, item: i64, qty: i64, price: i64, day: &str| {
        let o = shop.call("orders.create", json!({ "vendor_id": vendor, "deadline": day, "lines": [{ "item_id": item, "qty": qty * 1000, "price": price * 10_000 }] }))["order"].clone();
        id(&o)
    };
    let (late, first, same_day, alone) = (make(v, i, 10, 100, "2027-01-09"), make(v, i, 5, 90, "2027-01-08"), make(v, j, 1, 10, "2027-01-08"), make(w, i, 1, 1, "2027-01-01"));
    shop.call("lines.add", json!({ "order_id": late, "kind": "note", "name": "깨지기 쉬움" }));
    shop.call("orders.set", json!({ "id": late, "field": "vendor_ref", "value": "B-2" }));
    shop.call("orders.set", json!({ "id": first, "field": "vendor_ref", "value": "A-1" }));
    let ids = json!({ "ids": [late, same_day, alone, first] });
    let plan = shop.call("orders.merge_plan", ids.clone());
    assert_eq!((&plan["groups"][0]["into"]["id"], &plan["left"][0]["id"]), (&json!(first), &json!(alone)));
    let out = shop.call("orders.merge", ids.clone());
    assert_eq!(out["gone"].as_array().unwrap().len(), 2);
    let o = shop.call("orders.get", json!({ "id": first }))["order"].clone();
    assert_eq!((&o["lines"][0]["qty"], &o["lines"][0]["price"], &o["vendor_ref"], &o["total"]), (&json!(15_000), &json!(900_000), &json!("A-1, B-2"), &json!(1_360)));
    assert_eq!(all(&o["lines"], "kind"), ["item", "item", "note"]);
    assert_eq!(shop.call("orders.get", json!({ "id": late }))["order"]["state"], "cancelled");
    assert_eq!(shop.no("orders.merge", ids), "error.merge_two");

    let (dear, cheap) = (make(v, i, 10, 100, "2027-01-08"), make(v, i, 5, 90, "2027-01-09"));
    shop.call("orders.merge", json!({ "ids": [cheap, dear] }));
    assert_eq!(shop.call("orders.get", json!({ "id": dear }))["order"]["total"], 1_350);

    // Two days apart a line stays by itself.
    let (a, b) = (make(v, i, 1, 100, "2027-01-08"), make(v, i, 1, 100, "2027-01-10"));
    shop.call("orders.merge", json!({ "ids": [a, b] }));
    assert_eq!(shop.call("orders.get", json!({ "id": a }))["order"]["items"], 2);
}

#[test]
fn the_example_and_the_own_never_meet() {
    let shop = Shop::new();
    let (v, w) = (shop.vendor("봄들"), shop.vendor("하늘"));
    let (i, j) = (shop.item("원두", v, 100), shop.item("컵", v, 10));
    shop.sql(&format!("UPDATE vendors SET sample = 1 WHERE id = {v}; UPDATE items SET sample = 1 WHERE id = {i}"));
    assert_eq!(shop.no("orders.create", json!({ "vendor_id": v, "lines": [{ "item_id": j }] })), "error.sample_mixed");
    assert_eq!(shop.no("orders.create", json!({ "vendor_id": w, "lines": [{ "item_id": i }] })), "error.sample_mixed");
    let o = shop.draft(v, &[(i, 1)]);
    assert_eq!(o["sample"], true);
    assert_eq!(shop.no("orders.set", json!({ "id": o["id"], "field": "vendor_id", "value": w })), "error.sample_mixed");
    assert_eq!(shop.no("prices.save", json!({ "vendor_id": w, "item_id": i, "price": 1 })), "error.sample_mixed");
    assert_eq!(shop.no("items.save", json!({ "id": i, "vendor_id": w })), "error.sample_mixed");
    assert_eq!(shop.no("bills.create", json!({ "vendor_id": v, "lines": [{ "item_id": j, "qty": 1, "price": 1 }] })), "error.sample_mixed");
    let cards = shop.call("catalog.get", json!({ "order_id": o["id"], "on": false, "all": true }))["cards"].clone();
    assert_eq!(all(&cards, "item_id"), [json!(i)]);
    // An empty document takes the kind of its vendor.
    let empty = shop.draft(v, &[]);
    assert_eq!(shop.call("orders.set", json!({ "id": empty["id"], "field": "vendor_id", "value": w }))["order"]["sample"], false);
}

#[test]
fn lists_filter_group_and_add_up() {
    let shop = Shop::new();
    let (v, w) = (shop.vendor("봄들"), shop.vendor("하늘 100%"));
    let (i, j) = (shop.item("원두", v, 100), shop.item("컵_큰", w, 10));
    let (a, b, c) = (shop.draft(v, &[(i, 1)]), shop.order(w, &[(j, 2)]), shop.draft(v, &[(i, 3)]));
    shop.call("orders.set", json!({ "id": a["id"], "field": "star", "value": true }));
    shop.call("orders.set", json!({ "id": c["id"], "field": "deadline", "value": "2026-12-30" }));
    let ids = |filter: Value| all(&shop.call("orders.list", filter)["rows"], "id");
    let list = shop.call("orders.list", json!({}));
    assert_eq!((all(&list["rows"], "id"), &list["n"], &list["sum"]), (vec![a["id"].clone(), c["id"].clone(), b["id"].clone()], &json!(3), &json!(420)));
    assert_eq!(ids(json!({ "q": "컵_" })), [b["id"].clone()]);
    assert_eq!(ids(json!({ "q": "%" })), [b["id"].clone()]);
    assert_eq!((ids(json!({ "tile": "overdue" })), ids(json!({ "tile": "noack" }))), (vec![c["id"].clone()], vec![b["id"].clone()]));
    assert_eq!(ids(json!({ "deadline": ["2026-12-31", null], "states": ["draft"] })), [a["id"].clone()]);
    let groups = shop.call("orders.list", json!({ "group": "vendor" }));
    assert_eq!((all(&groups["groups"], "sum"), &groups["rows"]), (vec![json!(400), json!(20)], &json!([])));
    assert_eq!(ids(json!({ "group": "vendor", "key": groups["groups"][1]["key"] })), [b["id"].clone()]);
    let days = shop.call("orders.calendar", json!({ "from": "2026-12-31", "to": "2026-12-31" }));
    assert_eq!(all(&days["rows"], "id"), [a["id"].clone(), b["id"].clone()]);
    shop.call("orders.cancel", json!({ "ids": [a["id"]] }));
    assert_eq!(ids(json!({ "states": ["cancelled"] })), [a["id"].clone()]);
    assert_eq!(ids(json!({})).len(), 2);
}

#[test]
fn an_order_is_late_only_after_its_day() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let o = shop.order(v, &[(shop.item("원두", v, 100), 2)]);
    let late = || shop.call("orders.summary", json!({}))["tiles"]["late"]["all"].clone();
    assert_eq!(late(), 0);
    dates::pretend("2027-01-01");
    assert_eq!((late(), &shop.get(&o)["late"]), (json!(1), &json!(true)));
    shop.receive(&o, &[1], json!("close"));
    assert_eq!((late(), &shop.get(&o)["received"]), (json!(0), &json!("closed")));
}

#[test]
fn on_time_counts_what_came_by_the_first_day() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("원두", v, 100);
    let o = shop.order(v, &[(i, 100)]);
    let on_time = || shop.call("orders.summary", json!({}))["on_time"]["all"].clone();
    assert_eq!(on_time(), Value::Null);
    let done = shop.receive(&o, &[60], json!("later"))["receipt"].clone();
    shop.call("orders.set", json!({ "id": o["id"], "field": "arrival", "value": "2027-01-09" }));
    dates::pretend("2027-01-05");
    shop.receive(&o, &[40], Value::Null);
    assert_eq!(on_time(), 6_000);
    shop.call("receipts.return", json!({ "id": done["id"], "lines": [{ "order_line_id": done["lines"][0]["order_line_id"], "qty": 5_000 }], "reason": "", "again": false }));
    assert_eq!((on_time(), &shop.call("vendors.list", json!({}))["rows"][0]["on_time"]), (json!(6_000), &json!(6_000)));
}

#[test]
fn days_to_an_order_are_a_mean_with_one_digit() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("원두", v, 100);
    assert_eq!(shop.call("orders.summary", json!({}))["days"]["all"], Value::Null);
    for days in [1, 2] {
        let o = shop.order(v, &[(i, 1)]);
        let from = dates::parse("2026-12-20").unwrap().and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp_millis();
        shop.sql(&format!("UPDATE orders SET created_at = {from}, confirmed_at = {} WHERE id = {}", from + days * 86_400_000, o["id"]));
    }
    assert_eq!(shop.call("orders.summary", json!({}))["days"]["all"], 15);
}

#[test]
fn past_prices_are_weighted_by_quantity() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("시럽", v, 0);
    // 10 at 287, 29 at 285.6551...: together 39 for 11,154.
    for (qty, price) in [(10_000, 2_870_000), (28_000, 2_850_000), (1_000, 3_040_000)] {
        let o = shop.call("orders.create", json!({ "vendor_id": v, "lines": [{ "item_id": i, "qty": qty, "price": price }] }))["order"].clone();
        shop.call("orders.confirm", json!({ "ids": [o["id"]] }));
    }
    let now = shop.draft(v, &[(i, 1)]);
    assert_eq!(now["price_count"], 3);
    let item = shop.call("orders.prices", json!({ "order_id": now["id"] }))["items"][0].clone();
    assert_eq!((&item["n"], &item["qty"], &item["amount"], &item["mean"]), (&json!(3), &json!(39_000), &json!(11_154), &json!(2_860_000)));
    assert_eq!(all(&item["rows"], "best"), [json!(false), json!(true), json!(false)]);
    dates::pretend("2027-12-31");
    let none = shop.call("orders.prices", json!({ "item_id": i }))["items"][0].clone();
    assert_eq!((&none["n"], &none["mean"]), (&json!(0), &Value::Null));
}

#[test]
fn the_report_fills_months_without_orders() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let (i, j) = (shop.item("원두", v, 100), shop.item("컵", v, 10));
    shop.call("items.save", json!({ "id": j, "category": "포장", "tax": 1_000 }));
    shop.order(v, &[(i, 1), (j, 2), (i, 1)]);
    let get = |value: &str, by: &str| shop.call("report.get", json!({ "value": value, "by": by, "from": "2026-11-01", "to": "2026-12-31" }));
    let months = get("total", "month");
    assert_eq!((all(&months["rows"], "key"), all(&months["rows"], "value")), (vec![json!("2026-11"), json!("2026-12")], vec![json!(0), json!(222)]));
    assert_eq!(all(&get("net", "item")["rows"], "value"), [json!(200), json!(20)]);
    assert_eq!(get("count", "item")["rows"][0]["value"], 1);
    assert_eq!(get("qty", "category")["sum"], 4_000);
    assert_eq!(get("net", "week")["rows"].as_array().unwrap().len(), 10);
    assert_eq!(shop.no("report.get", json!({ "by": "day", "from": "2020-01-01", "to": "2026-12-31" })), "error.range_long");
}
