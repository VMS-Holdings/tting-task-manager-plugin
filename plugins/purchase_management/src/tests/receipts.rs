use super::*;

/// From a part of the goods to the rest, a return and the money back.
#[test]
fn part_later_return_and_refund() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let (i, j) = (shop.item("원두", v, 100), shop.item("컵", v, 10));
    let o = shop.order(v, &[(i, 183), (j, 70)]);
    let open = shop.open_receipt(&o);
    assert_eq!((&open["number"], all(&open["lines"], "qty")), (&json!("IN00001"), vec![json!(183_000), json!(70_000)]));

    shop.call("receipts.line", json!({ "id": open["lines"][0]["id"], "field": "qty", "value": 100_000 }));
    shop.call("receipts.line", json!({ "id": open["lines"][1]["id"], "field": "qty", "value": 0 }));
    let rev = shop.receipt(&open["id"])["rev"].clone();
    let short = shop.call("receipts.complete", json!({ "id": open["id"], "rev": rev }));
    assert_eq!(all(&short["short"], "left"), [json!(83_000), json!(70_000)]);
    assert_eq!(shop.stock(i), 0);
    let done = shop.call("receipts.complete", json!({ "id": open["id"], "rev": rev, "rest": "later" }));
    assert_eq!((&done["next"]["number"], &done["receipt"]["state"]), (&json!("IN00002"), &json!("done")));
    assert_eq!(shop.no("receipts.complete", json!({ "id": open["id"], "rev": rev, "rest": "later" })), "error.receipt_done");
    let now = shop.get(&o);
    assert_eq!((&now["received"], &now["billed"], &now["ack_day"], shop.stock(i)), (&json!("part"), &json!("waiting"), &json!("2026-12-31"), 100_000));
    assert_eq!(all(&now["lines"], "to_bill"), [json!(100_000), json!(0)]);
    let item = shop.call("items.get", json!({ "id": i }))["item"].clone();
    assert_eq!((&item["coming"], &item["forecast"]), (&json!(83_000), &json!(183_000)));

    let bill = shop.bill_of(&o);
    assert_eq!((&bill["total"], &bill["kind"], bill["lines"].as_array().unwrap().len()), (&json!(10_000), &json!("bill"), 1));
    // Everything that came is billed though not everything came: the first line in full, the second not at all.
    let now = shop.get(&o);
    assert_eq!((&now["billed"], &now["received"], &now["match"]), (&json!("all"), &json!("part"), &json!(5_000)));

    let rest = shop.receive(&o, &[83, 70], Value::Null);
    assert_eq!((&rest["next"], &rest["receipt"]["lines"][0]["before"], &rest["receipt"]["from"]["number"]), (&Value::Null, &json!(100_000), &json!("IN00001")));
    assert_eq!(shop.get(&o)["received"], "all");
    shop.bill_of(&o);

    let line = rest["receipt"]["lines"][0]["order_line_id"].clone();
    let send = |qty: i64, again: bool| json!({ "id": rest["receipt"]["id"], "rev": shop.receipt(&rest["receipt"]["id"])["rev"], "lines": [{ "order_line_id": line, "qty": qty }], "reason": "깨짐", "again": again });
    assert_eq!(shop.no("receipts.return", send(84_000, false)), "error.return_more");
    let back = shop.call("receipts.return", send(10_000, false));
    assert_eq!((&back["receipt"]["number"], &back["receipt"]["kind"], &back["next"]), (&json!("RT00001"), &json!("return"), &Value::Null));
    assert_eq!(shop.no("receipts.return", send(74_000, false)), "error.return_more");
    let now = shop.get(&o);
    assert_eq!((&now["received"], &now["billed"], &now["lines"][0]["to_bill"], shop.stock(i)), (&json!("closed"), &json!("waiting"), &json!(-10_000), 173_000));
    let refund = shop.post(&shop.bill_of(&o));
    assert_eq!((&refund["kind"], &refund["total"], &refund["left"]), (&json!("refund"), &json!(-1_000), &json!(-1_000)));
    let paid = shop.call("payments.add", json!({ "bill_id": refund["id"], "rev": refund["rev"], "amount": 400 }))["bill"].clone();
    assert_eq!((&paid["left"], &paid["pay"]), (&json!(-600), &json!("part")));

    // The same goods once more.
    let again = shop.call("receipts.return", send(3_000, true));
    assert_eq!(again["next"]["number"], "IN00003");
    assert_eq!(shop.get(&o)["received"], "part");
    shop.receive(&o, &[3], Value::Null);
    assert_eq!((&shop.get(&o)["lines"][0]["received"], shop.stock(i)), (&json!(173_000), 173_000));
}

#[test]
fn the_rest_can_stay_away() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("원두", v, 100);
    let o = shop.order(v, &[(i, 183)]);
    let done = shop.receive(&o, &[100], json!("close"));
    assert_eq!((&done["receipt"]["closed"], &done["next"], &done["receipt"]["billed_state"]), (&json!(true), &Value::Null, &json!("waiting")));
    let now = shop.get(&o);
    assert_eq!((&now["received"], &now["due"], &now["next"]), (&json!("closed"), &json!(""), &json!("bill")));
    assert_eq!(shop.call("items.get", json!({ "id": i }))["item"]["coming"], 0);
    // Only what is added comes then.
    shop.call("lines.set", json!({ "id": o["lines"][0]["id"], "field": "qty", "value": 190_000 }));
    assert_eq!(shop.open_receipt(&o)["lines"][0]["due_qty"], 7_000);
}

#[test]
fn nothing_received_is_not_a_receipt_and_more_is_taken() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("원두", v, 100);
    let o = shop.order(v, &[(i, 10)]);
    let open = shop.open_receipt(&o);
    let zero = shop.call("receipts.set", json!({ "id": open["id"], "field": "all", "value": "zero" }))["receipt"].clone();
    assert_eq!(zero["lines"][0]["qty"], 0);
    assert_eq!(shop.no("receipts.complete", json!({ "id": open["id"], "rev": zero["rev"], "rest": "later" })), "error.receive_nothing");
    let more = shop.receive(&o, &[13], Value::Null);
    assert_eq!(more["next"], Value::Null);
    let now = shop.get(&o);
    assert_eq!((&now["received"], &now["lines"][0]["to_bill"]), (&json!("all"), &json!(13_000)));
}

#[test]
fn a_receipt_changed_meanwhile_is_not_completed() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let o = shop.order(v, &[(shop.item("원두", v, 100), 10)]);
    let open = shop.open_receipt(&o);
    shop.call("receipts.line", json!({ "id": open["lines"][0]["id"], "field": "qty", "value": 4_000, "was": 10_000 }));
    assert_eq!(shop.no("receipts.complete", json!({ "id": open["id"], "rev": open["rev"], "rest": "later" })), "error.changed");
    assert_eq!(shop.call("receipts.line", json!({ "id": open["lines"][0]["id"], "field": "qty", "value": 5_000, "was": 10_000 })), json!({ "clash": { "field": "qty", "now": 4_000 } }));
    assert_eq!(shop.no("receipts.set", json!({ "id": open["id"], "field": "done_day", "value": "2027-01-01" })), "error.day_future");
    // A change of the order changes what is to come, and with it the receipt.
    let rev = shop.open_receipt(&o)["rev"].clone();
    shop.call("lines.set", json!({ "id": o["lines"][0]["id"], "field": "qty", "value": 12_000 }));
    assert_eq!(shop.no("receipts.complete", json!({ "id": open["id"], "rev": rev, "rest": "later" })), "error.changed");
}

#[test]
fn completing_can_be_taken_back_until_something_follows() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("원두", v, 100);
    let o = shop.order(v, &[(i, 10)]);
    let done = shop.receive(&o, &[4], json!("later"));
    shop.call("undo", json!({ "token": done["undo"] }));
    let back = shop.get(&o);
    assert_eq!((&back["received"], &back["ack_day"], back["receipts"].as_array().unwrap().len(), shop.stock(i)), (&json!("none"), &json!(""), 1, 0));
    assert_eq!(shop.open_receipt(&o)["lines"][0]["qty"], 4_000);

    let done = shop.receive(&o, &[4], json!("later"));
    shop.receive(&o, &[6], Value::Null);
    assert_eq!(shop.no("undo", json!({ "token": done["undo"] })), "error.undo_changed");
    let other = shop.order(v, &[(i, 1)]);
    let done = shop.receive(&other, &[1], Value::Null);
    shop.bill_of(&other);
    assert_eq!(shop.no("undo", json!({ "token": done["undo"] })), "error.undo_changed");
}

#[test]
fn another_quantity_changes_what_is_to_come() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("원두", v, 100);
    let o = shop.order(v, &[(i, 183)]);
    shop.receive(&o, &[100], json!("later"));
    let line = o["lines"][0]["id"].clone();
    let set = |qty: i64| shop.call("lines.set", json!({ "id": line, "field": "qty", "value": qty * 1000 }))["order"].clone();
    set(150);
    let open = shop.open_receipt(&o)["lines"][0].clone();
    assert_eq!((&open["due_qty"], &open["qty"]), (&json!(50_000), &json!(50_000)));
    let less = set(90);
    assert_eq!((&less["received"], &less["due"], &less["lines"][0]["received"]), (&json!("all"), &json!(""), &json!(100_000)));
    assert_eq!(all(&less["receipts"], "state"), ["done"]);
    set(120);
    assert_eq!(shop.open_receipt(&o)["lines"][0]["due_qty"], 20_000);
    // The price that was agreed on stays.
    shop.price(v, i, 1, 50, 0);
    assert_eq!(set(200)["lines"][0]["price"], 1_000_000);
}

#[test]
fn receipts_are_grouped_by_when_they_come() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("원두", v, 100);
    // 2026-12-31 is a Thursday: its week ends on 2027-01-03.
    for day in ["2026-12-30", "2026-12-31", "2027-01-03", "2027-01-04"] {
        let o = shop.draft(v, &[(i, 1)]);
        shop.call("orders.set", json!({ "id": o["id"], "field": "arrival", "value": day }));
        shop.call("orders.confirm", json!({ "ids": [o["id"]] }));
    }
    let list = shop.call("receipts.list", json!({ "show": "open" }));
    assert_eq!((all(&list["groups"], "key"), all(&list["rows"], "late")), (vec![json!("late"), json!("today"), json!("week"), json!("later")], vec![json!(true), json!(false), json!(false), json!(false)]));
    let first = shop.receipt(&list["rows"][0]["id"]);
    shop.call("receipts.complete", json!({ "id": first["id"], "rev": first["rev"] }));
    assert_eq!(shop.call("receipts.list", json!({ "show": "done", "q": "원두" }))["rows"][0]["group"], "done");
}

#[test]
fn what_was_read_is_marked_until_a_person_touches_it() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let o = shop.order(v, &[(shop.item("원두", v, 100), 10)]);
    let open = shop.open_receipt(&o);
    let line = id(&open["lines"][0]);
    let env = shop.0.env();
    shop.0.write(|c| crate::receipts::fill_read(&crate::cx::Cx::new(c, &env, "me"), id(&open), &[(line, 8_000)])).unwrap();
    let read = shop.open_receipt(&o)["lines"][0].clone();
    assert_eq!((&read["read"], &read["qty"]), (&json!(true), &json!(8_000)));
    let now = shop.call("receipts.line", json!({ "id": line, "field": "qty", "value": 9_000 }))["receipt"]["lines"][0].clone();
    assert_eq!(now["read"], false);
}

#[test]
fn taking_a_receipt_back_leaves_no_history_for_the_next_one() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let o = shop.order(v, &[(shop.item("원두", v, 100), 5)]);
    let open = shop.open_receipt(&o);
    let done = shop.receive(&o, &[2], json!("later"));
    let next = done["next"]["id"].clone();
    shop.call("note.add", json!({ "doc": "receipt", "id": next, "text": "문 앞에" }));
    shop.call("undo", json!({ "token": done["undo"] }));
    let back = shop.receipt(&open["id"]);
    assert_eq!((&back["state"], &back["history"][0]["kind"]), (&json!("open"), &json!("undone")));
    let again = shop.receive(&o, &[2], json!("later"));
    assert_eq!(again["next"]["id"], next);
    assert!(shop.receipt(&next)["history"].as_array().unwrap().iter().all(|h| h["kind"] != "note"));
}

#[test]
fn a_quantity_that_changes_later_does_not_bring_back_what_was_given_up() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let o = shop.order(v, &[(shop.item("원두", v, 100), 100)]);
    shop.receive(&o, &[60], json!("close"));
    let line = o["lines"][0]["id"].clone();
    let due = |qty: i64| {
        shop.call("lines.set", json!({ "id": line, "field": "qty", "value": qty * 1000 }));
        shop.get(&o)["receipts"].as_array().unwrap().iter().find(|r| r["state"] == "open").map_or(0, |r| shop.receipt(&r["id"])["lines"][0]["due_qty"].as_i64().unwrap() / 1000)
    };
    assert_eq!([110, 120, 115, 95, 105].map(due), [10, 20, 15, 0, 10]);
}

#[test]
fn a_quantity_that_changes_after_a_return_adds_only_the_difference() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let o = shop.order(v, &[(shop.item("원두", v, 100), 100)]);
    let done = shop.receive(&o, &[100], Value::Null)["receipt"].clone();
    let line = o["lines"][0]["id"].clone();
    shop.call("receipts.return", json!({ "id": done["id"], "rev": done["rev"], "lines": [{ "order_line_id": line, "qty": 30_000 }], "reason": "", "again": false }));
    for (qty, due) in [(110_000, 10_000), (130_000, 30_000)] {
        shop.call("lines.set", json!({ "id": line, "field": "qty", "value": qty }));
        assert_eq!(shop.open_receipt(&o)["lines"][0]["due_qty"], due);
    }
}
