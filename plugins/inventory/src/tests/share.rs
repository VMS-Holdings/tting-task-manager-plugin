use super::*;
use crate::tools;

fn goods(app: &App, name: &str, more: Value) -> i64 {
    call(app, "item.save", with(json!({ "name": name }), more))["id"].as_i64().unwrap()
}

/// Color and size, in this order after the category and the brand.
fn attrs(app: &App) -> (String, String) {
    let add = |name: &str| call(app, "attrs.save", json!({ "name": name, "kind": "text" }))["id"].to_string();
    (add("색상"), add("사이즈"))
}

fn own(app: &App, args: Value) -> Value {
    call(app, "inventory_own_items", args)["result"].take()
}

fn give(app: &App, args: Value) -> (i64, Vec<(String, String)>) {
    let got = own(app, args);
    let one = |i: &Value| (i["name"].as_str().unwrap().to_string(), i["detail"].as_str().unwrap().to_string());
    (got["total"].as_i64().unwrap(), got["items"].as_array().unwrap().iter().map(one).collect())
}

#[test]
fn gives_items_by_name_sku_or_barcode_only() {
    let app = App::test("ko");
    assert_eq!(own(&app, json!({})), json!({ "total": 0, "items": [] }));
    let (color, _) = attrs(&app);
    let id = goods(&app, "나무 의자", json!({ "sku": "CH-1", "barcode": "88001", "buy": 7700, "safety": 3, "initial": 0.7, "values": { color: "검정" } }));
    let desk = goods(&app, "가죽 책상", json!({ "sku": "DK-1" }));
    let over = with(sheet("out", desk, json!(2)), json!({ "over_ok": true }));
    call(&app, "tx.save", over);
    let rev = call(&app, "rev", json!({}));
    assert_eq!(
        own(&app, json!({})),
        json!({ "total": 2, "items": [{ "id": desk, "name": "가죽 책상", "detail": "", "sku": "DK-1", "stock": -2 }, { "id": id, "name": "나무 의자", "detail": "", "sku": "CH-1", "stock": 0.7 }] })
    );
    for q in ["의자 나무", "ch-1", "8800", " 의자  CH "] {
        assert_eq!(give(&app, json!({ "text": q })).0, 1, "{q}");
    }
    for q in ["7700", "검정", "의자 DK"] {
        assert_eq!(give(&app, json!({ "text": q })), (0, vec![]), "{q}");
    }
    assert_eq!(give(&app, json!({ "text": format!("의자{}검정", " ".repeat(120)) })).0, 1);
    assert_eq!(call(&app, "rev", json!({})), rev);
}

#[test]
fn gives_as_many_as_asked_within_bounds() {
    let app = App::test("ko");
    for n in 0..53 {
        goods(&app, &format!("품목 {n:02}"), json!({}));
    }
    for (limit, most) in [(json!(null), 20), (json!(1), 1), (json!(50), 50)] {
        let (total, items) = give(&app, json!({ "limit": limit }));
        assert_eq!((total, items.len(), items[0].0.as_str()), (53, most, "품목 00"), "{limit}");
    }
    for limit in [json!(0), json!(51)] {
        assert_eq!(wrong(&app, "inventory_own_items", json!({ "limit": limit })), "`limit` must be from 1 to 50");
    }
    assert_eq!(wrong(&app, "inventory_own_items", json!({ "limit": "20" })), "`limit` must be a whole number");
}

#[test]
fn tells_items_of_one_name_apart() {
    let app = App::test("ko");
    let (color, size) = attrs(&app);
    let shirt = |s: &str| goods(&app, "긴팔 티셔츠", json!({ "values": { &color: "옐로우", &size: s } }));
    let (small, _) = (shirt("S"), shirt("M"));
    goods(&app, "모자", json!({ "values": { &color: "옐로우" } }));
    let said = |s: &str, d: &str| (s.to_string(), d.to_string());
    assert_eq!(give(&app, json!({})).1, [said("긴팔 티셔츠", "S"), said("긴팔 티셔츠", "M"), said("모자", "")]);
    call(&app, "items.delete", json!({ "ids": [small] }));
    assert_eq!(give(&app, json!({})), (2, vec![said("긴팔 티셔츠", ""), said("모자", "")]));
}

#[test]
fn leaves_the_sample_out_until_it_is_the_persons_own() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    assert_eq!(give(&app, json!({})), (0, vec![]));
    let first = call(&app, "state", json!({}))["items"][0].clone();
    call(&app, "item.save", with(first, json!({ "name": "우리 세제" })));
    assert_eq!(give(&app, json!({})).1, [("우리 세제".to_string(), String::new())]);
}

#[test]
fn cards_tell_items_of_one_name_apart() {
    let app = App::test("ko");
    let (color, size) = attrs(&app);
    let shirt = |s: &str, sku: &str| goods(&app, "긴팔 티셔츠", json!({ "sku": sku, "initial": 5, "values": { &color: "옐로우", &size: s } }));
    let (small, _) = (shirt("S", "T-1"), shirt("M", "T-2"));
    let twin = shirt("M", "T-3");
    let bare = goods(&app, "모자", json!({ "sku": "H-1" }));
    let value = |name: &str, args: Value, row: usize| tools::card(&app, name, &args, "ko").unwrap()["rows"][row]["value"].clone();
    let delete = json!({ "action": "delete", "items": [small, twin, bare] });
    assert_eq!(value("inventory_edit_items", delete.clone(), 1), "긴팔 티셔츠 (옐로우 / S)\n긴팔 티셔츠 (옐로우 / M, T-3)\n모자 (H-1)");
    assert_eq!(value("inventory_edit_items", delete, 2), "긴팔 티셔츠 (옐로우 / S) 5\n긴팔 티셔츠 (옐로우 / M, T-3) 5\n모자 (H-1) 0");
    let many = value("inventory_edit_items", json!({ "action": "edit_many", "items": [small, bare], "set": { "buy": 10 } }), 1);
    assert!(many.as_str().unwrap().starts_with("긴팔 티셔츠 (옐로우 / S) · 구매가: 0 → 10"), "{many}");
    assert_eq!(value("inventory_record", json!({ "action": "out_over", "lines": [{ "item": small, "quantity": 7 }] }), 0), "긴팔 티셔츠 (옐로우 / S) 5 → -2");
    let tx = record(&app, "in", twin, json!(3));
    assert_eq!(value("inventory_record", json!({ "action": "delete", "id": tx }), 1), "긴팔 티셔츠 (옐로우 / M, T-3) 8 → 5");
}

#[test]
fn says_when_a_number_is_too_large() {
    let app = App::test("ko");
    let id = goods(&app, "컵", json!({ "sku": "C-1" }));
    assert_eq!(wrong(&app, "tx.save", sheet("in", id, json!(1_000_000_000_000i64))), "bad.too_big");
    assert_eq!(wrong(&app, "tx.save", sheet("in", id, json!(0))), "bad.qty");
    assert_eq!(call(&app, "item.save", json!({ "name": "컵", "buy": 1e12, "safety": -1 }))["errors"], json!({ "buy": "bad.too_big", "safety": "bad.safety" }));
    let checked = call(&app, "import.check", json!({ "target": "qty", "kind": "in", "rows": [{ "sku": "C-1", "qty": "99999999999999" }, { "sku": "C-1", "qty": "1.23456" }] }));
    assert_eq!((&checked["rows"][0]["errors"], &checked["rows"][1]["errors"]), (&json!({ "qty": "bad.too_big" }), &json!({ "qty": "bad.qty" })));
}

#[test]
fn says_whether_the_open_record_still_fits() {
    let app = App::test("ko");
    let id = goods(&app, "컵", json!({}));
    let tx = record(&app, "in", id, json!(3));
    let has = |filter: Value| call(&app, "tx.list", json!({ "filter": filter, "has": tx }))["has"].clone();
    assert_eq!((has(json!({})), has(json!({ "kinds": ["out"] }))), (json!(true), json!(false)));
}

fn day_ago(days: i64) -> String {
    clock::day(clock::now() - days * DAY).to_string()
}

fn on(app: &App, days: i64) -> Value {
    call(app, "inventory_on_day", json!({ "day": day_ago(days) }))["result"].take()
}

fn told(got: &Value) -> Vec<(&str, &Value, &Value, &Value)> {
    got["items"].as_array().unwrap().iter().map(|i| (i["name"].as_str().unwrap(), &i["stock"], &i["price"], &i["amount"])).collect()
}

#[test]
fn gives_quantities_and_amounts_without_the_rest() {
    let app = App::test("ko");
    let id = goods(&app, "나무 의자", json!({ "sku": "CH-1", "buy": 7700.5, "sell": 9900, "initial": 0.7 }));
    let desk = goods(&app, "가죽 책상", json!({ "sku": "DK-1", "buy": 100 }));
    goods(&app, "연필", json!({ "sku": "P-1", "initial": 3 }));
    call(&app, "tx.save", with(sheet("out", desk, json!(2)), json!({ "over_ok": true, "memo": "비밀" })));
    let one = |id: i64, name: &str, sku: &str, stock: Value, price: Value, amount: Value| json!({ "id": id, "name": name, "detail": "", "sku": sku, "stock": stock, "price": price, "amount": amount });
    let all = json!([one(desk, "가죽 책상", "DK-1", json!(-2), json!(100), json!(-200)), one(id, "나무 의자", "CH-1", json!(0.7), json!(7700.5), json!(5390.35)), one(desk + 1, "연필", "P-1", json!(3), json!(null), json!(null))]);
    assert_eq!(on(&app, 0), json!({ "day": day_ago(0), "currency": null, "items": all, "unknown": 0 }));
    assert_eq!(wrong(&app, "inventory_on_day", json!({ "day": "2026-13-01" })), "`day` must be a day as YYYY-MM-DD");
}

#[test]
fn gives_every_item_however_many() {
    let app = App::test("ko");
    app.quietly(clock::now(), |cx| {
        for n in 0..1200 {
            crate::items::save(cx, &json!({ "name": format!("품목 {n}"), "buy": 10, "initial": 1 }))?;
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(on(&app, 0)["items"].as_array().unwrap().len(), 1200);
}

#[test]
fn a_past_day_has_the_stock_and_the_price_of_then() {
    let app = App::test("ko");
    let ago = |days: i64| clock::now() - days * DAY;
    let save = |days: i64, args: Value| at(&app, ago(days), |cx| crate::items::save(cx, &args))["id"].as_i64().unwrap();
    let cup = save(40, json!({ "name": "컵", "buy": 1000, "initial": 5 }));
    let bowl = save(40, json!({ "name": "그릇", "initial": 2 }));
    let gone = save(40, json!({ "name": "접시", "buy": 10, "initial": 1 }));
    save(5, json!({ "name": "새 컵", "buy": 10, "initial": 9 }));
    record(&app, "in", cup, json!(20));
    at(&app, ago(3), |cx| crate::items::save(cx, &json!({ "id": cup, "name": "컵", "buy": 1200 })));
    at(&app, ago(2), |cx| crate::items::save(cx, &json!({ "id": cup, "name": "컵", "buy": 1500 })));
    at(&app, ago(2), |cx| crate::items::save(cx, &json!({ "id": bowl, "name": "그릇", "buy": 300 })));
    call(&app, "items.delete", json!({ "ids": [gone] }));
    let then = on(&app, 10);
    assert_eq!(told(&then), [("그릇", &json!(2), &json!(300), &json!(600)), ("접시", &json!(1), &json!(10), &json!(10)), ("컵", &json!(5), &json!(1000), &json!(5000))]);
    assert_eq!(told(&on(&app, 0)).iter().map(|x| (x.0, x.1.clone())).collect::<Vec<_>>(), [("그릇", json!(2)), ("새 컵", json!(9)), ("컵", json!(25))]);
    assert_eq!(on(&app, 60)["items"], json!([]));
}

#[test]
fn says_how_many_have_no_stock_that_can_be_told() {
    let app = App::test("ko");
    let back = |id: i64| call(&app, "tx.save", with(sheet("in", id, json!(4)), json!({ "at": clock::now() - 20 * DAY })));
    let (counted, whole) = (item(&app, "컵", json!(9)), item(&app, "그릇", json!(0)));
    [counted, whole].into_iter().for_each(|id| _ = back(id));
    let then = on(&app, 10);
    assert_eq!((told(&then), &then["unknown"]), (vec![("그릇", &json!(4), &json!(null), &json!(null))], &json!(1)));
}

#[test]
fn keeps_the_sample_out_of_the_stock() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    assert_eq!((&on(&app, 0)["items"], &on(&app, 0)["unknown"]), (&json!([]), &json!(0)));
}

#[test]
fn names_what_it_gives_and_nothing_older() {
    let app = App::test("ko");
    let id = goods(&app, "나무 의자", json!({ "sku": "CH-1", "buy": 7700, "initial": 3 }));
    goods(&app, "연필", json!({ "sku": "P-1", "initial": 3 }));
    let given = App::test("en").handle("activate", &json!({ "host": { "data_dir": App::test("en").env().data } })).unwrap();
    let manifest: Value = serde_json::from_str(include_str!("../../plugin.json")).unwrap();
    assert_eq!(manifest["provides"].as_array().unwrap().iter().map(|p| p["method"].as_str().unwrap()).collect::<Vec<_>>(), tools::GIVES);
    for name in tools::GIVES {
        assert!(given["methods"].as_array().unwrap().contains(&json!(name)), "{name}");
        let t = given["tools"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(t["annotations"]["readOnlyHint"], true, "{name}");
    }
    for old in ["share.items", "share.stock"] {
        assert!(wrong(&app, old, json!({})).contains("not found"));
    }
    let found = call(&app, "inventory_own_items", json!({ "text": "의자" }));
    assert_eq!((&found["result"]["items"][0]["id"], &found["summary"]), (&json!(id), &json!("1 items.")));
    assert_eq!(wrong(&app, "inventory_on_day", json!({})), "`inventory_on_day` needs `day`");
    assert_eq!(wrong(&app, "inventory_own_items", json!({ "q": "의자" })), "`inventory_own_items` does not take `q`. It takes: `limit`, `text`");
}
