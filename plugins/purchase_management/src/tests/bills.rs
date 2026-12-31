use super::*;

fn direct(shop: &Shop, vendor: i64, day: &str, due: &str, amount: i64) -> Value {
    let bill = shop.call("bills.create", json!({ "vendor_id": vendor, "day": day, "due": due, "lines": [{ "name": "배송비", "qty": 1_000, "price": amount * 10_000, "tax": 0 }] }))["bill"].clone();
    shop.post(&bill)
}

#[test]
fn only_what_came_is_billed_and_only_once() {
    let shop = Shop::new();
    let (v, w) = (shop.vendor("봄들"), shop.vendor("하늘"));
    let (i, service) = (shop.item("원두", v, 100), shop.item("설치", v, 500));
    shop.call("items.save", json!({ "id": service, "billing": "ordered" }));
    let (a, b, other) = (shop.order(v, &[(i, 10)]), shop.order(v, &[(i, 2), (service, 1)]), shop.order(w, &[(shop.item("컵", w, 10), 1)]));
    assert_eq!(shop.no("bills.from_orders", json!({ "ids": [a["id"]] })), "error.nothing_to_bill");
    shop.receive(&a, &[4], json!("later"));
    let made = shop.call("bills.from_orders", json!({ "ids": [a["id"], b["id"], other["id"]] }));
    assert_eq!((made["bills"].as_array().unwrap().len(), &made["skipped"][0]["id"]), (1, &other["id"]));
    let bill = shop.bill(&made["bills"][0]["id"]);
    assert_eq!((&bill["total"], &bill["day"], bill["orders"].as_array().unwrap().len()), (&json!(900), &json!("2026-12-31"), 2));
    assert_eq!(shop.no("bills.from_orders", json!({ "ids": [a["id"], b["id"]] })), "error.nothing_to_bill");
    // A cancelled bill lets go of what it was for.
    let gone = shop.call("bills.cancel", json!({ "id": bill["id"] }));
    assert_eq!(shop.get(&a)["billed"], "waiting");
    shop.call("undo", json!({ "token": gone["undo"] }));
    assert_eq!(shop.get(&a)["billed"], "all");
}

#[test]
fn posting_needs_a_day_and_gives_a_number_of_its_month() {
    let shop = Shop::new();
    let v = id(&shop.call("vendors.save", json!({ "name": "봄들", "terms": "next_month_end" }))["vendor"]);
    let make = |day: &str, no: &str| shop.call("bills.create", json!({ "vendor_id": v, "day": day, "vendor_ref": no, "lines": [{ "name": "a", "qty": 1_000, "price": 10_000 }] }))["bill"].clone();
    let bill = make("", "A-1");
    assert_eq!(shop.no("bills.post", json!({ "id": bill["id"], "rev": bill["rev"] })), "error.no_day");
    let bill = shop.call("bills.set", json!({ "id": bill["id"], "field": "day", "value": "2026-12-31", "was": "" }))["bill"].clone();
    assert_eq!(bill["due"], "2027-01-31");
    assert_eq!(shop.no("bills.post", json!({ "id": bill["id"], "rev": 0 })), "error.changed");
    let posted = shop.post(&bill);
    assert_eq!((&posted["number"], &posted["pay"], &posted["days_late"]), (&json!("BILL/2026/12/0001"), &json!("open"), &json!(-31)));
    assert_eq!(shop.no("bills.post", json!({ "id": bill["id"], "rev": posted["rev"] })), "error.bill_posted");

    let same = make("2027-01-02", "a-1");
    let told = shop.call("bills.post", json!({ "id": same["id"], "rev": same["rev"] }));
    assert_eq!(told["twin"]["number"], "BILL/2026/12/0001");
    let forced = shop.call("bills.post", json!({ "id": same["id"], "rev": same["rev"], "force": true }))["bill"].clone();
    assert_eq!(forced["number"], "BILL/2027/01/0001");
    // A draft again keeps its number.
    shop.call("bills.reopen", json!({ "id": bill["id"] }));
    assert_eq!(shop.call("bills.post", json!({ "id": bill["id"], "force": true }))["bill"]["number"], "BILL/2026/12/0001");
    let empty = shop.call("bills.create", json!({ "vendor_id": v, "day": "2026-12-01", "lines": [] }))["bill"].clone();
    assert_eq!(shop.no("bills.post", json!({ "id": empty["id"], "rev": empty["rev"] })), "error.bill_empty");
}

#[test]
fn a_due_day_of_the_person_stays_until_it_is_taken_back() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let bill = shop.call("bills.create", json!({ "vendor_id": v, "day": "2026-12-31", "lines": [] }))["bill"].clone();
    let set = |field: &str, value: Value| shop.call("bills.set", json!({ "id": bill["id"], "field": field, "value": value }))["bill"].clone();
    assert_eq!(set("terms", json!("days:30"))["due"], "2027-01-30");
    assert_eq!(set("due", json!("2027-01-15"))["own_due"], true);
    assert_eq!(set("day", json!("2027-01-01"))["due"], "2027-01-15");
    assert_eq!(set("due", Value::Null)["due"], "2027-01-31");
}

#[test]
fn the_tax_of_the_paper_can_differ() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let bill = shop.call("bills.create", json!({ "vendor_id": v, "day": "2026-12-31", "lines": [{ "name": "a", "qty": 1_000, "price": 33_760_000, "tax": 1_000 }] }))["bill"].clone();
    let set = |tax: Value| shop.call("bills.set", json!({ "id": bill["id"], "field": "tax_own", "value": { "rate": 1_000, "tax": tax } }))["bill"].clone();
    let own = set(json!(337));
    assert_eq!((&own["total"], &own["taxes"][0]["tax"], &own["taxes"][0]["counted"]), (&json!(3_713), &json!(337), &json!(338)));
    assert_eq!(set(Value::Null)["total"], 3_714);
    assert_eq!(shop.no("bills.set", json!({ "id": bill["id"], "field": "tax_own", "value": { "rate": 500, "tax": 1 } })), "error.no_rate");
}

#[test]
fn payments_go_down_to_nothing_and_not_further() {
    let shop = Shop::new();
    shop.vendor("봄들");
    shop.sql("UPDATE meta SET value = json_set(value, '$.currency', 'USD') WHERE key = 'settings'");
    let v = shop.vendor("하늘");
    let lines = [4_018, 4_092, 3_500].map(|p| json!({ "name": "a", "qty": 1_000, "price": p * 10_000, "tax": 1_500 }));
    let bill = shop.post(&shop.call("bills.create", json!({ "vendor_id": v, "day": "2026-12-31", "lines": lines }))["bill"]);
    assert_eq!((&bill["tax"], &bill["total"]), (&json!(174_150), &json!(1_335_150)));
    let pay = |amount: i64, rev: &Value| json!({ "bill_id": bill["id"], "rev": rev, "amount": amount, "day": "2026-12-31", "method": "transfer", "note": "" });
    let part = shop.call("payments.add", pay(500_000, &bill["rev"]))["bill"].clone();
    assert_eq!((&part["left"], &part["pay"]), (&json!(835_150), &json!("part")));
    // The same press a second time.
    assert_eq!(shop.no("payments.add", pay(500_000, &bill["rev"])), "error.changed");
    assert_eq!(shop.no("payments.add", pay(835_151, &part["rev"])), "error.pay_more");
    assert_eq!(shop.no("payments.add", pay(0, &part["rev"])), "error.number");
    assert_eq!(shop.no("bills.reopen", json!({ "id": bill["id"] })), "error.has_payments");
    assert_eq!(shop.no("bills.cancel", json!({ "id": bill["id"] })), "error.has_payments");
    let all = shop.call("payments.add", pay(835_150, &part["rev"]))["bill"].clone();
    assert_eq!((&all["left"], &all["pay"]), (&json!(0), &json!("paid")));
    assert_eq!(shop.no("payments.add", pay(1, &all["rev"])), "error.paid_up");
    let less = shop.call("payments.set", json!({ "id": all["payments"][1]["id"], "amount": 100_000 }))["bill"].clone();
    assert_eq!(less["left"], 735_150);
    let back = shop.call("payments.delete", json!({ "id": all["payments"][0]["id"] }));
    assert_eq!(back["bill"]["left"], 1_235_150);
    shop.call("undo", json!({ "token": back["undo"] }));
    assert_eq!(shop.bill(&bill["id"])["left"], 735_150);
}

#[test]
fn a_bill_of_nothing_is_paid_at_once() {
    let shop = Shop::new();
    let bill = direct(&shop, shop.vendor("봄들"), "2026-12-31", "", 0);
    assert_eq!((&bill["pay"], &bill["left"]), (&json!("paid"), &json!(0)));
}

#[test]
fn a_bill_line_finds_its_order_line() {
    let shop = Shop::new();
    let (v, w) = (shop.vendor("봄들"), shop.vendor("하늘"));
    let i = shop.item("원두", v, 287);
    let o = shop.order(v, &[(i, 10)]);
    shop.receive(&o, &[10], Value::Null);
    let make = |vendor: i64| shop.call("bills.create", json!({ "vendor_id": vendor, "day": "2026-12-31", "lines": [{ "name": "원두 1kg", "qty": 12_000, "price": 2_950_000 }] }))["bill"].clone();
    let bill = make(v);
    let line = bill["lines"][0]["id"].clone();
    let open = shop.call("bills.match", json!({ "id": bill["id"] }));
    assert_eq!((&open["share"], &open["order_lines"][0]["to_bill"], &open["order_lines"][0]["net"]), (&Value::Null, &json!(10_000), &json!(2_870)));
    let to = open["order_lines"][0]["id"].clone();
    let done = shop.call("bills.join", json!({ "bill_line_id": line, "order_line_id": to }));
    assert_eq!((&done["share"], &done["bill_lines"][0]["note"], &done["bill_lines"][0]["order_price"]), (&json!(10_000), &json!(["price", "over"]), &json!(2_870_000)));
    // Billed 2 too much: that waits to be settled.
    assert_eq!((&shop.get(&o)["lines"][0]["to_bill"], &shop.get(&o)["billed"]), (&json!(-2_000), &json!("waiting")));
    assert_eq!(shop.no("bills.set", json!({ "id": bill["id"], "field": "vendor_id", "value": w })), "error.bill_has_orders");
    shop.call("bills.part", json!({ "bill_line_id": line }));
    assert_eq!(shop.get(&o)["lines"][0]["billed"], 0);
    let strange = make(w);
    assert_eq!(shop.no("bills.join", json!({ "bill_line_id": strange["lines"][0]["id"], "order_line_id": to })), "error.other_vendor");
}

#[test]
fn the_share_counts_a_line_without_goods_as_nothing() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let items: Vec<(i64, i64)> = ["가", "나", "다", "라"].iter().map(|n| (shop.item(n, v, 1), 1)).collect();
    let o = shop.order(v, &items);
    shop.receive(&o, &[1, 1, 1, 0], json!("later"));
    shop.bill_of(&o);
    assert_eq!(shop.get(&o)["match"], 7_500);
}

#[test]
fn owed_by_how_long_it_is_due() {
    let late = |n: i64| crate::owed::bucket(n, 30);
    assert_eq!([-5, 0, 1, 30, 31, 60, 61, 90, 91, 120, 121].map(late), [0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5]);
    let shop = Shop::new();
    let (v, w, even) = (shop.vendor("봄들"), shop.vendor("하늘"), shop.vendor("고운"));
    direct(&shop, v, "2026-12-01", "2027-01-31", 1_000);
    let old = direct(&shop, v, "2026-11-01", "2026-11-30", 500);
    direct(&shop, w, "2026-12-01", "2026-12-30", 300);
    direct(&shop, w, "2027-01-01", "2027-01-01", 900);
    direct(&shop, even, "2026-12-01", "2026-12-01", 70);
    let refund = shop.call("bills.create", json!({ "vendor_id": even, "day": "2026-12-01", "lines": [{ "name": "a", "qty": -1_000, "price": 700_000, "tax": 0 }] }))["bill"].clone();
    shop.post(&refund);
    shop.call("bills.create", json!({ "vendor_id": w, "lines": [] }));
    shop.call("payments.add", json!({ "bill_id": old["id"], "amount": 100, "day": "2026-12-31" }));
    shop.call("payments.add", json!({ "bill_id": old["id"], "amount": 50, "day": "2027-01-01" }));
    let get = |by: &str, day: &str| shop.call("owed.get", json!({ "by": by, "day": day, "span": 30 }));
    let due = get("due", "2026-12-31");
    assert_eq!((&due["buckets"], &due["sum"], &due["late"], &due["drafts"]), (&json!([1_000, 300, 400, 0, 0, 0]), &json!(1_700), &json!(700), &json!(1)));
    assert_eq!(all(&due["rows"], "vendor"), ["봄들", "하늘"]);
    assert_eq!(get("day", "2026-12-31")["buckets"], json!([0, 1_300, 400, 0, 0, 0]));
    assert_eq!(get("due", "2027-01-01")["sum"], 2_550);
    assert_eq!(shop.no("owed.get", json!({ "span": 0 })), "error.number");
}

#[test]
fn tiles_and_list_of_bills_agree() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    for (due, amount) in [("2026-12-30", 1), ("2026-12-31", 2), ("2027-01-07", 4), ("2027-01-08", 8)] {
        direct(&shop, v, "2026-12-01", due, amount);
    }
    let sums = shop.call("bills.summary", json!({}));
    assert_eq!((&sums["late"]["sum"], &sums["today"]["sum"], &sums["week"]["sum"]), (&json!(1), &json!(2), &json!(4)));
    let week = shop.call("bills.list", json!({ "tile": "week" }));
    assert_eq!((&week["n"], &week["left"], &week["rows"][0]["due"]), (&json!(1), &json!(4), &json!("2027-01-07")));
    assert_eq!(shop.call("bills.list", json!({ "q": "배송", "unpaid": true }))["sum"], 15);
}

#[test]
fn bill_lines_change_and_come_back() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("원두", v, 100);
    let o = shop.order(v, &[(i, 10)]);
    shop.receive(&o, &[10], Value::Null);
    let bill = shop.bill_of(&o);
    let line = bill["lines"][0]["id"].clone();
    let gone = shop.call("bills.line_delete", json!({ "id": line }));
    assert_eq!((&gone["bill"]["total"], &shop.get(&o)["billed"]), (&json!(0), &json!("waiting")));
    shop.call("undo", json!({ "token": gone["undo"] }));
    assert_eq!((&shop.bill(&bill["id"])["total"], &shop.get(&o)["billed"]), (&json!(1_000), &json!("all")));
    let clash = shop.call("bills.line_set", json!({ "id": line, "field": "qty", "value": 5_000, "was": 3_000 }));
    assert_eq!(clash["clash"]["now"], 10_000);
    let added = shop.call("bills.line_add", json!({ "bill_id": bill["id"], "item_id": i, "qty": 2_000 }));
    assert_eq!(added["bill"]["total"], 1_200);
    shop.post(&bill);
    assert_eq!(shop.no("bills.line_set", json!({ "id": line, "field": "qty", "value": 5_000 })), "error.bill_posted");
    assert_eq!(shop.no("bills.delete", json!({ "id": bill["id"] })), "error.cancel_first");
    shop.call("bills.cancel", json!({ "id": bill["id"] }));
    shop.call("bills.delete", json!({ "id": bill["id"] }));
    assert_eq!(shop.no("bills.get", json!({ "id": bill["id"] })), "error.gone");
}
