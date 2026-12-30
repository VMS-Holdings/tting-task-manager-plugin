use super::*;

#[test]
fn saves_checks_and_logs_an_item() {
    let app = App::test("ko");
    let s = call(&app, "state", json!({}));
    assert_eq!(s["attrs"].as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap()).collect::<Vec<_>>(), ["카테고리", "브랜드"]);
    let (cat, brand) = (s["attrs"][0]["id"].to_string(), s["attrs"][1]["id"].to_string());
    let bad = call(&app, "item.save", json!({ "name": "", "buy": -1, "sell": 1.0001, "safety": -1, "initial": -1, "values": { &cat: "가".repeat(256) } }));
    assert_eq!(bad["errors"], json!({ "name": "bad.name_empty", "buy": "bad.price", "sell": "bad.price", "safety": "bad.safety", "initial": "bad.new_qty", format!("attr:{cat}"): "bad.long" }));
    let id = call(&app, "item.save", json!({ "name": " 컵 ", "sku": "A-1", "buy": 1.5, "safety": 0, "values": { &cat: "주방", &brand: "담다", "999": "x" }, "initial": 3 }))["id"].clone();
    let got = call(&app, "item.get", json!({ "id": id }));
    assert_eq!([&got["item"]["name"], &got["item"]["line"], &got["item"]["safety"], &got["item"]["status"], &got["item"]["stock"]], [&json!("컵"), &json!("주방 / 담다"), &json!(0), &json!("ok"), &json!(3)]);
    assert_eq!((&got["moves"][0]["initial"], &got["moves"][0]["kind"]), (&json!(true), &json!("adjust")));
    assert_eq!(call(&app, "item.save", json!({ "name": "솔", "sku": "a-1" }))["errors"]["sku"], "bad.sku_taken");
    call(&app, "item.save", json!({ "id": id, "rev": 1, "sell": 2, "safety": null, "values": { &brand: "" } }));
    let log = call(&app, "item.log", json!({ "id": id }))["log"].clone();
    let has = |field: &str, before: &str, after: &str| log.as_array().unwrap().iter().any(|l| l["field"] == field && l["before"] == before && l["after"] == after);
    assert!(has("sell", "0", "2") && has("safety", "0", "") && has("attr", "담다", ""), "{log}");
    assert_eq!(call(&app, "item.save", json!({ "id": id, "rev": 1, "name": "x" })), json!({ "conflict": "changed" }));
    assert_eq!(call(&app, "item.save", json!({ "id": id, "rev": 1, "force": true, "name": "x" }))["id"], id);
    call(&app, "items.delete", json!({ "ids": [id] }));
    assert_eq!(call(&app, "item.save", json!({ "id": id, "name": "y" })), json!({ "conflict": "gone" }));
}

#[test]
fn asks_about_a_barcode_that_is_in_use() {
    let app = App::test("ko");
    let one = |more: Value| call(&app, "item.save", with(json!({ "name": "컵", "barcode": "0123" }), more));
    let id = one(json!({}))["id"].clone();
    assert_eq!(one(json!({})), json!({ "dup": ["컵"] }));
    assert_eq!(call(&app, "state", json!({}))["items"].as_array().unwrap().len(), 1);
    assert!(one(json!({ "dup_ok": true }))["id"].is_i64());
    assert_eq!(call(&app, "item.save", json!({ "id": id, "name": "컵 2", "barcode": "0123" }))["id"], id);
}

#[test]
fn deletes_and_restores_with_the_stock() {
    let app = App::test("ko");
    let id = call(&app, "item.save", json!({ "name": "컵", "sku": "A", "initial": 4 }))["id"].clone();
    call(&app, "items.delete", json!({ "ids": [id] }));
    assert_eq!(call(&app, "items.deleted", json!({}))["items"][0]["stock"], 4);
    call(&app, "item.save", json!({ "name": "솔", "sku": "a" }));
    let back = call(&app, "items.restore", json!({ "ids": [id] }));
    assert!(back["n"] == 1 && back["renamed"][0]["sku"].as_str().unwrap().starts_with("SKU-"), "{back}");
    assert_eq!(stock(&app, id.as_i64().unwrap()), 4);
}

#[test]
fn adds_many_or_none() {
    let app = App::test("ko");
    let bad = call(&app, "items.add_many", json!({ "items": [{ "name": "a", "sku": "x" }, { "name": "", "sku": "X" }] }));
    assert_eq!(bad["errors"].as_array().unwrap().len(), 2);
    assert_eq!(call(&app, "state", json!({}))["items"], json!([]));
    assert!(bad["errors"].as_array().unwrap().contains(&json!({ "row": 1, "field": "sku", "key": "bad.sku_twice" })));
    let ids = call(&app, "items.add_many", json!({ "items": [{ "name": "a", "initial": 2 }, { "name": "b" }] }))["ids"].clone();
    assert_eq!(call(&app, "items.bulk_set", json!({ "ids": ids, "field": "barcode_missing" }))["n"], 2);
    assert_eq!(call(&app, "items.bulk_set", json!({ "ids": ids, "field": "buy", "value": -1 })), json!({ "errors": { "value": "bad.price" } }));
    assert_eq!(call(&app, "items.bulk_set", json!({ "ids": ids, "field": "safety", "value": 2 }))["n"], 2);
    let s = call(&app, "state", json!({}));
    assert_eq!((&s["counts"]["low"], s["items"][0]["barcode"].as_str().unwrap().len()), (&json!(2), 13));
    assert_eq!(call(&app, "item.codes", json!({ "kind": "sku", "n": 20 }))["codes"].as_array().unwrap().len(), 20);
}

#[test]
fn keeps_photos_out_of_the_state() {
    let app = App::test("ko");
    let url = "data:image/png;base64,iVBORw0KGgo=";
    let id = call(&app, "item.save", json!({ "name": "컵", "photo": url }))["id"].clone();
    let key = call(&app, "state", json!({}))["items"][0]["photo"].clone();
    assert_eq!(key, format!("p:{id}:1"));
    assert_eq!(call(&app, "photos", json!({ "ids": [id] }))["photos"][id.to_string()], url);
    call(&app, "item.save", json!({ "id": id, "name": "솔", "photo": key }));
    assert_eq!(call(&app, "photos", json!({ "ids": [id] }))["photos"][id.to_string()], url);
    assert_eq!(call(&app, "item.save", json!({ "name": "x", "photo": "data:text/html;base64,AAAA" }))["errors"]["photo"], "bad.photo_kind");
}

#[test]
fn keeps_attributes_in_order() {
    let app = App::test("ko");
    let add = |name: &str, kind: &str| call(&app, "attrs.save", json!({ "name": name, "kind": kind }))["id"].as_i64().unwrap();
    let (n, d) = (add("무게", "number"), add("기한", "date"));
    assert_eq!(wrong(&app, "attrs.save", json!({ "name": "무게", "kind": "text" })), "bad.attr_taken");
    assert_eq!(wrong(&app, "attrs.save", json!({ "name": " ", "kind": "text" })), "bad.attr_empty");
    let save = |v: Value| call(&app, "item.save", json!({ "name": "컵", "values": v }));
    assert_eq!(save(json!({ n.to_string(): "x", d.to_string(): "2026-02-30" }))["errors"], json!({ format!("attr:{n}"): "bad.number", format!("attr:{d}"): "bad.date" }));
    save(json!({ n.to_string(): "-01.50", d.to_string(): "2026/2/3" }));
    call(&app, "attrs.order", json!({ "ids": [d, n] }));
    let s = call(&app, "state", json!({}));
    assert_eq!((&s["attrs"][0]["id"], &s["items"][0]["line"]), (&json!(d), &json!("2026-02-03 / -1.5")));
    assert_eq!(call(&app, "attrs.delete", json!({ "id": n })), json!({ "n": 1 }));
    for a in call(&app, "state", json!({}))["attrs"].as_array().unwrap() {
        call(&app, "attrs.delete", json!({ "id": a["id"] }));
    }
    app.quietly(clock::now(), crate::sample::first_open).unwrap();
    assert_eq!(call(&app, "state", json!({}))["attrs"], json!([]));
}

#[test]
fn asks_before_two_partners_have_one_name() {
    let app = App::test("ko");
    let p = json!({ "kind": "supplier", "name": "새봄" });
    let id = call(&app, "partner.save", p.clone())["id"].clone();
    assert_eq!(call(&app, "partner.save", p.clone()), json!({ "dup": true }));
    assert!(call(&app, "partner.save", with(p, json!({ "kind": "customer" })))["id"].is_i64());
    assert_eq!(call(&app, "partner.save", json!({ "id": id, "rev": 1, "kind": "supplier", "name": "" }))["errors"]["name"], "bad.partner_empty");
    let cup = item(&app, "컵", json!(1));
    let tx = call(&app, "tx.save", with(sheet("in", cup, json!(1)), json!({ "partner": id })))["id"].clone();
    call(&app, "partners.delete", json!({ "ids": [id] }));
    assert_eq!(call(&app, "tx.get", json!({ "id": tx }))["partner"], json!({ "id": id, "name": "새봄", "gone": true }));
    assert_eq!(call(&app, "partner.save", json!({ "id": id, "kind": "supplier", "name": "새봄" })), json!({ "conflict": "gone" }));
    assert_eq!(call(&app, "partners.restore", json!({ "ids": [id] })), json!({ "n": 1 }));
}

#[test]
fn asks_when_a_safety_stock_was_changed_elsewhere() {
    let app = App::test("ko");
    let (a, b) = (item(&app, "컵", json!(1)), item(&app, "솔", json!(1)));
    call(&app, "safety.save", json!({ "rows": [{ "id": a, "safety": 5, "seen": null }] }));
    let rows = json!([{ "id": a, "safety": 7, "seen": null }, { "id": b, "safety": 2, "seen": null }]);
    assert_eq!(call(&app, "safety.save", json!({ "rows": rows })), json!({ "changed": [{ "id": a, "name": "컵", "now": 5 }] }));
    assert_eq!(call(&app, "safety.save", json!({ "rows": rows, "force": true })), json!({ "n": 2 }));
    assert_eq!(call(&app, "safety.save", json!({ "rows": [{ "id": a, "safety": -1 }] })), json!({ "errors": { a.to_string(): "bad.safety" } }));
}

#[test]
fn counts_changes_but_not_the_look() {
    let app = App::test("ko");
    let rev = || call(&app, "rev", json!({}))["rev"].as_i64().unwrap();
    let start = rev();
    item(&app, "컵", json!(1));
    assert_eq!(rev(), start + 1);
    call(&app, "ui.save", json!({ "key": "per_page", "value": 50 }));
    call(&app, "item.save", json!({ "name": "" }));
    assert_eq!(rev(), start + 1);
    assert_eq!(call(&app, "state", json!({}))["ui"], json!({ "per_page": 50 }));
}

#[test]
fn every_method_is_there() {
    let app = App::test("ko");
    for m in crate::app::METHODS {
        if let Err(e) = app.call(m, &json!({})) {
            assert_ne!(e.0, crate::rpc::NOT_FOUND, "{m}");
        }
    }
}
