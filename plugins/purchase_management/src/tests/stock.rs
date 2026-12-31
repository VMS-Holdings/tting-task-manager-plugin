use super::*;

fn used(shop: &Shop, item: i64, day: &str, qty: i64) {
    shop.call("stock.use", json!({ "rows": [{ "item_id": item, "day": day, "qty": qty * 1000 }] }));
}

fn row(shop: &Shop, item: i64) -> Value {
    let rows = shop.call("need.list", json!({ "show": "all" }))["rows"].clone();
    rows.as_array().unwrap().iter().find(|r| r["item_id"] == item).unwrap().clone()
}

#[test]
fn stock_is_the_sum_up_to_today_and_the_forecast_looks_ahead() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("원두", v, 100);
    let first = shop.call("stock.count", json!({ "item_id": i, "qty": 16_000 }));
    assert_eq!((&first["move"]["kind"], &first["was"]), (&json!("start"), &json!(0)));
    used(&shop, i, "2027-01-10", 30);
    used(&shop, i, "2027-03-10", 5);
    let item = shop.call("items.get", json!({ "id": i }))["item"].clone();
    assert_eq!((&item["stock"], &item["forecast"]), (&json!(16_000), &json!(-14_000)));
    // What is late is still counted, what comes after the chosen day is not.
    let late = shop.draft(v, &[(i, 3)]);
    shop.call("orders.set", json!({ "id": late["id"], "field": "arrival", "value": "2026-12-01" }));
    shop.call("orders.confirm", json!({ "ids": [late["id"]] }));
    let far = shop.draft(v, &[(i, 100)]);
    shop.call("orders.set", json!({ "id": far["id"], "field": "arrival", "value": "2027-02-01" }));
    shop.call("orders.confirm", json!({ "ids": [far["id"]] }));
    let item = shop.call("items.get", json!({ "id": i }))["item"].clone();
    assert_eq!((&item["forecast"], &item["coming"]), (&json!(-11_000), &json!(103_000)));
    let points = shop.call("need.forecast", json!({ "item_id": i, "days": 90 }))["points"].clone();
    assert_eq!((all(&points, "qty"), all(&points, "day")[1].clone()), (vec![json!(16_000), json!(19_000), json!(-11_000), json!(89_000), json!(84_000)], json!("2026-12-31")));
}

#[test]
fn counting_writes_the_difference() {
    let shop = Shop::new();
    let i = shop.item("원두", shop.vendor("봄들"), 100);
    shop.call("stock.count", json!({ "item_id": i, "qty": 10_000, "day": "2026-12-01" }));
    used(&shop, i, "2026-12-10", 12);
    assert_eq!(shop.stock(i), -2_000);
    let counted = shop.call("stock.count", json!({ "item_id": i, "qty": 5_000 }));
    assert_eq!((&counted["move"]["qty"], &counted["was"], &counted["move"]["kind"]), (&json!(7_000), &json!(-2_000), &json!("count")));
    assert_eq!(shop.call("stock.count", json!({ "item_id": i, "qty": 5_000 })), json!({ "move": null, "was": 5_000 }));
    assert_eq!(shop.no("stock.count", json!({ "item_id": i, "qty": 1, "day": "2027-01-01" })), "error.day_future");
    let moves = shop.call("items.get", json!({ "id": i }))["moves"].clone();
    shop.call("stock.set", json!({ "id": moves[1]["id"], "qty": 2_000 }));
    assert_eq!(shop.stock(i), 15_000);
    let gone = shop.call("stock.delete", json!({ "id": moves[1]["id"] }));
    shop.call("undo", json!({ "token": gone["undo"] }));
    assert_eq!(shop.stock(i), 15_000);
}

#[test]
fn moves_of_receipts_are_not_changed_by_hand() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("원두", v, 100);
    shop.receive(&shop.order(v, &[(i, 1)]), &[1], Value::Null);
    let mv = shop.call("items.get", json!({ "id": i }))["moves"][0].clone();
    assert_eq!((&mv["own"], &mv["ref"]), (&json!(false), &json!("IN00001")));
    assert_eq!(shop.no("stock.delete", json!({ "id": mv["id"] })), "error.move_fixed");
    let undo = shop.call("stock.use", json!({ "rows": [{ "item_id": i, "day": "2026-12-31", "qty": 1 }, { "item_id": i, "day": "2026-12-31", "qty": 2 }] }))["undo"].clone();
    shop.call("undo", json!({ "token": undo }));
    assert_eq!(shop.stock(i), 1_000);
    assert_eq!(shop.no("stock.use", json!({ "rows": [{ "item_id": i, "day": "2026-12-31", "qty": 0 }] })), "error.number");
}

#[test]
fn a_draft_counts_as_coming_so_nothing_is_ordered_twice() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("원두", v, 100);
    shop.call("stock.count", json!({ "item_id": i, "qty": 5_000 }));
    let rule = |a: Value| {
        let mut a = a;
        a["item_id"] = json!(i);
        shop.call("rules.set", a)["row"].clone()
    };
    assert_eq!(rule(json!({ "min": 9_000, "max": 24_000 }))["qty"], 19_000);
    assert_eq!(rule(json!({ "multiple": 12_000 }))["qty"], 24_000);
    assert_eq!(rule(json!({ "multiple": 0, "max": 0 }))["qty"], 4_000);
    assert_eq!(rule(json!({ "min": 5_000 }))["qty"], 0);
    rule(json!({ "min": 9_000, "max": 24_000 }));
    let made = shop.call("need.order", json!({ "items": null }));
    assert_eq!((&made["n"], &made["orders"][0]["number"]), (&json!(1), &json!("P00001")));
    let r = row(&shop, i);
    assert_eq!((&r["drafted"], &r["forecast"], &r["qty"]), (&json!(19_000), &json!(5_000), &json!(0)));
    assert_eq!(shop.no("need.order", json!({ "items": null })), "error.nothing_short");
    shop.call("undo", json!({ "token": made["undo"] }));
    assert_eq!((row(&shop, i)["qty"].clone(), &shop.call("orders.list", json!({}))["n"]), (json!(19_000), &json!(0)));
    let told = shop.call("rules.set", json!({ "item_id": i, "min": 1_000, "was": { "min": 2_000 } }));
    assert_eq!(told, json!({ "clash": { "field": "min", "now": 9_000 } }));
}

#[test]
fn short_items_go_to_one_draft_for_each_vendor() {
    let shop = Shop::new();
    let (v, w) = (shop.vendor("봄들"), shop.vendor("하늘"));
    let (a, b, c) = (shop.item("가", v, 1), shop.item("나", v, 1), shop.item("다", w, 1));
    let none = id(&shop.call("items.save", json!({ "name": "라" }))["item"]);
    let there = shop.draft(v, &[(a, 1)]);
    for item in [a, b, c, none] {
        shop.call("rules.set", json!({ "item_id": item, "min": 10_000, "auto": item == c }));
    }
    let list = shop.call("need.list", json!({}));
    assert_eq!((&list["n"], &list["no_vendor"]), (&json!({ "short": 4, "all": 4, "auto": 1, "manual": 3, "snoozed": 0 }), &json!(1)));
    assert_eq!(shop.no("need.order", json!({ "items": [{ "item_id": none }] })), "error.no_vendor");
    shop.call("rules.snooze", json!({ "item_id": b, "until": "2027-01-01" }));
    let made = shop.call("need.order", json!({ "items": null }));
    // The emptiest is first, and that is the one of the other vendor.
    assert_eq!((&made["n"], &made["no_vendor"], &made["orders"][1]["id"], made["orders"].as_array().unwrap().len()), (&json!(2), &json!(1), &there["id"], 2));
    let o = shop.get(&there);
    assert_eq!((&o["items"], &o["lines"][0]["qty"]), (&json!(1), &json!(10_000)));
    dates::pretend("2027-01-01");
    assert_eq!(shop.call("need.list", json!({}))["n"]["short"], 2);
}

#[test]
fn a_rule_orders_by_itself_and_not_for_the_example() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let (a, b) = (shop.item("가", v, 1), shop.item("나", v, 1));
    for (item, auto) in [(a, true), (b, false)] {
        shop.call("rules.set", json!({ "item_id": item, "min": 10_000, "auto": auto }));
    }
    let env = shop.0.env();
    let run = || shop.0.write(|c| Ok(json!(crate::need::order_auto(&crate::cx::Cx::new(c, &env, "auto"), 30)?))).unwrap();
    let made = run();
    let o = shop.call("orders.get", json!({ "id": made["orders"][0]["id"] }))["order"].clone();
    assert_eq!((&o["auto"], &o["items"], &o["history"][0]["who"], &o["state"]), (&json!(true), &json!(1), &json!("auto"), &json!("draft")));
    assert_eq!(run(), Value::Null);
}

#[test]
fn suggested_limits_follow_the_need() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("원두", v, 100);
    shop.price(v, i, 1, 100, 9);
    let get = |a: Value| {
        let mut a = a;
        a["item_id"] = json!(i);
        shop.call("need.suggest", a)
    };
    shop.call("rules.set", json!({ "item_id": i, "min": 3_000, "max": 4_000 }));
    let none = get(json!({ "min_days": 9, "gap_days": 15 }));
    assert_eq!((&none["none"], &none["min"], &none["max"]), (&json!(true), &json!(3_000), &json!(4_000)));
    used(&shop, i, "2026-12-02", 40);
    used(&shop, i, "2026-12-01", 99);
    used(&shop, i, "2027-01-05", 99);
    let some = get(json!({ "basis": "d30", "pct": 100, "min_days": 9, "gap_days": 15 }));
    assert_eq!((&some["min"], &some["max"], &some["covers"], &some["daily"]), (&json!(12_000), &json!(32_000), &json!("same"), &json!(1_314)));
    assert_eq!((&get(json!({ "min_days": 8 }))["covers"], &get(json!({ "min_days": 10 }))["covers"]), (&json!("shorter"), &json!("longer")));
    let own = get(json!({ "basis": "own", "daily": 2_000, "min_days": 3, "gap_days": 5, "pct": 50 }));
    assert_eq!((&own["min"], &own["max"], &own["daily"]), (&json!(6_000), &json!(16_000), &json!(2_000)));
    let info = shop.call("need.info", json!({ "item_id": i, "days": 30 }));
    assert_eq!((&info["path"]["arrival"], &info["path"]["until"], &info["vendors"][0]["main"]), (&json!("2027-01-09"), &json!("2027-01-30"), &json!(true)));
}

#[test]
fn the_catalog_suggests_and_fills_the_order() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let (a, b, c) = (shop.item("가", v, 100), shop.item("나", v, 100), shop.item("다", v, 100));
    shop.price(v, b, 5, 90, 0);
    used(&shop, a, "2026-12-15", 40);
    shop.call("stock.count", json!({ "item_id": a, "qty": 0 }));
    let o = shop.draft(v, &[(a, 2), (a, 3), (c, 7)]);
    let get = |a: Value| {
        let mut a = a;
        a["order_id"] = o["id"].clone();
        shop.call("catalog.get", a)
    };
    let seen = get(json!({ "on": true, "basis": "d30", "days": 14, "pct": 100 }));
    assert_eq!((all(&seen["cards"], "suggest"), all(&seen["cards"], "in_order"), &seen["total"], &seen["no_use"]), (vec![json!(19_000), json!(0)], vec![json!(5_000), json!(7_000)], &json!(1_900), &json!(2)));
    assert_eq!(all(&get(json!({ "on": false }))["cards"], "put"), [json!(1_000), json!(5_000), json!(1_000)]);
    let done = shop.call("catalog.add_all", json!({ "order_id": o["id"], "basis": "d30", "days": 14, "pct": 100 }));
    assert_eq!((&done["n"], all(&done["order"]["lines"], "qty")), (&json!(1), vec![json!(19_000)]));
    shop.call("undo", json!({ "token": done["undo"] }));
    assert_eq!(all(&shop.get(&o)["lines"], "qty"), [json!(2_000), json!(3_000), json!(7_000)]);
    let set = |qty: i64| all(&shop.call("catalog.set", json!({ "order_id": o["id"], "item_id": a, "qty": qty }))["order"]["lines"], "qty");
    assert_eq!((set(6_000), set(0)), (vec![json!(6_000), json!(7_000)], vec![json!(7_000)]));

    // From the forecast: 30 are planned and nothing is there.
    used(&shop, b, "2027-01-02", 14);
    let ahead = get(json!({ "basis": "forecast", "days": 5, "pct": 120, "q": "나" }))["cards"][0].clone();
    assert_eq!((&ahead["suggest"], &ahead["forecast"]), (&json!(17_000), &json!(-14_000)));
    shop.call("catalog.keep", json!({ "vendor_id": v, "basis": "m3", "days": 21, "pct": 80 }));
    let kept = get(json!({}));
    assert_eq!((&kept["basis"], &kept["days"], &kept["pct"]), (&json!("m3"), &json!(21), &json!(80)));
    assert_eq!(shop.no("catalog.get", json!({ "order_id": o["id"], "days": 1_000 })), "error.number");
}

#[test]
fn vendors_and_items_in_documents_are_hidden_and_not_deleted() {
    let shop = Shop::new();
    let v = shop.vendor("봄들");
    let i = shop.item("원두", v, 100);
    shop.draft(v, &[(i, 1)]);
    assert_eq!((shop.no("vendors.delete", json!({ "id": v })), shop.no("items.delete", json!({ "id": i }))), ("error.vendor_used".into(), "error.item_used".into()));
    shop.call("vendors.hide", json!({ "id": v, "on": true }));
    assert_eq!((&shop.call("vendors.list", json!({}))["n"], &shop.call("vendors.list", json!({ "hidden": true }))["n"]), (&json!(0), &json!(1)));
    let same = shop.call("vendors.save", json!({ "name": "봄들" }));
    assert_eq!(same["twin"], true);
    shop.call("vendors.delete", json!({ "id": same["vendor"]["id"] }));
    let told = shop.call("vendors.save", json!({ "id": v, "name": "봄", "phone": "1", "was": { "name": "봄들", "phone": "2" } }));
    assert_eq!(told, json!({ "clash": { "field": "phone", "now": "" } }));
    assert_eq!(shop.call("vendors.get", json!({ "id": v }))["vendor"]["name"], "봄들");
    shop.call("items.save", json!({ "id": i, "code": "A-1" }));
    assert_eq!(shop.no("items.save", json!({ "name": "컵", "code": "A-1" })), "error.code_taken");
    assert_eq!(shop.no("vendors.save", json!({ "name": "  " })), "error.name_needed");
    // Old documents keep the words they were written with.
    shop.call("items.save", json!({ "id": i, "name": "새 이름" }));
    assert_eq!(shop.call("orders.list", json!({}))["rows"][0]["first"], "원두");
}
