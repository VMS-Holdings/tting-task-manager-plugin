use super::*;

fn setup() -> (Arc<App>, i64, i64) {
    let app = App::test("ko");
    let (m, cup) = (item(&app, "고무장갑 M", json!(1)), item(&app, "종이컵", json!(1)));
    call(&app, "partner.save", json!({ "kind": "supplier", "name": "새봄유통" }));
    (app, m, cup)
}

fn row(source: &str, item: Value, quantity: Value) -> Value {
    json!({ "source": source, "item": item, "quantity": quantity, "sure": true })
}

#[test]
fn keeps_only_what_the_text_bears_out() {
    let (app, m, cup) = setup();
    let text = "새봄유통\n고무장갑 중간 사이즈 10\n종이컵 3개 x 4\n빗자루 2개";
    answers(&app, json!({ "partner": "없는회사", "date": null, "time": null, "rows": [row("고무장갑 중간 사이즈 10", json!(m), json!(10)), row("종이컵 3개 x 4", json!(cup), json!(12)), row("빗자루 2개", json!(777), json!(2)), row("지어낸 줄", json!(null), json!(null))] }));
    let read = call(&app, "read.text", json!({ "kind": "in", "text": text, "ai": true }));
    assert_eq!((&read["by"], &read["partner"]["name"], &read["at"]), (&json!("model"), &json!("새봄유통"), &Value::Null));
    let rows: Vec<_> = read["rows"].as_array().unwrap().iter().map(|r| (r["item"].clone(), r["qty"].clone(), r["check"].clone())).collect();
    assert_eq!(rows, [(json!(m), json!(10), json!(false)), (json!(cup), json!(12), json!(true)), (Value::Null, json!(2), json!(true))]);
}

#[test]
fn joins_the_same_item_and_offers_a_new_partner() {
    let (app, _, cup) = setup();
    let text = "한빛상회\n종이컵 3개\n종이컵 4개";
    answers(&app, json!({ "partner": "한빛상회", "date": "2999-01-01", "time": null, "rows": [row("종이컵 3개", json!(cup), json!(3)), row("종이컵 4개", json!(cup), json!(4))] }));
    let read = |kind: &str| call(&app, "read.text", json!({ "kind": kind, "text": text, "ai": true }));
    assert_eq!((&read("in")["rows"][0]["qty"], &read("in")["partner"], &read("in")["bad_date"]), (&json!(7), &json!({ "id": null, "name": "한빛상회" }), &json!(true)));
    assert_eq!((&read("adjust")["rows"][0]["qty"], &read("adjust")["partner"]), (&json!(4), &Value::Null));
}

#[test]
fn goes_on_by_rules_without_the_model() {
    let (app, _, cup) = setup();
    let read = call(&app, "read.text", json!({ "kind": "in", "text": "종이컵 5개\n합계 5개", "ai": true }));
    assert_eq!(read, json!({ "by": "rules", "partner": null, "at": null, "bad_date": false, "rows": [{ "src": "종이컵 5개", "item": cup, "qty": 5, "check": false }] }));
    assert_eq!(wrong(&app, "read.text", json!({ "kind": "in", "text": " " })), "error.nothing");
    assert_eq!(wrong(&app, "read.text", json!({ "kind": "in", "text": "a".repeat(10_001) })), "error.too_long");
    assert_eq!(wrong(&app, "read.text", json!({ "kind": "in", "text": "a\n".repeat(200) + "a" })), "error.too_long");
}

#[test]
fn a_letter_with_an_accent_goes_on_as_a_word() {
    let app = App::test("pt-BR");
    old_item(&app, "Luvas M", 60);
    let read = call(&app, "read.text", json!({ "kind": "in", "text": "Luvas médias 10\nLuvas M 5", "ai": false }));
    assert_eq!((&read["rows"][0]["item"], read["rows"][1]["item"].is_i64()), (&Value::Null, true));
}

#[test]
fn leaves_one_time_records_out_of_a_suggestion() {
    let app = App::test("ko");
    let id = old_item(&app, "컵", 60);
    let other = old_item(&app, "솔", 60);
    let idle = old_item(&app, "줄", 60);
    let put = |item: i64, kind: &str, qty: i64, ago: i64, memo: &str| call(&app, "tx.save", with(sheet(kind, item, json!(qty)), json!({ "at": clock::now() - ago * DAY, "memo": memo })));
    put(id, "in", 500, 50, "");
    put(other, "in", 500, 50, "");
    put(id, "out", 90, 9, "");
    put(id, "out", 60, 5, "#행사");
    put(other, "out", 8, 4, "견본");
    let rows = |ai: bool| {
        let all = call(&app, "safety.suggest", json!({ "ai": ai }));
        (all["by"].clone(), all["rows"].as_array().unwrap().iter().map(|r| (r["id"].as_i64().unwrap(), r["n"].clone(), r["why"].clone())).collect::<Vec<_>>())
    };
    let plain = (json!("rules"), vec![(id, json!(35), json!("rules")), (other, json!(2), json!("rules")), (idle, Value::Null, json!("none"))]);
    assert_eq!(rows(false), plain);
    assert_eq!(rows(true), plain);
    answers(&app, json!({ "once": [{ "n": 1, "why": "행사는 뺐어요" }, { "n": 2, "why": "견본이에요" }, { "n": 99, "why": "x" }] }));
    assert_eq!(rows(true), (json!("model"), vec![(id, json!(21), json!("model")), (other, Value::Null, json!("once")), (idle, Value::Null, json!("none"))]));
}

#[test]
fn fills_only_empty_attributes() {
    let app = App::test("ko");
    let attrs = call(&app, "state", json!({}))["attrs"].clone();
    let (cat, brand) = (attrs[0]["id"].clone(), attrs[1]["id"].clone());
    let a = call(&app, "item.save", json!({ "name": "컵", "values": { cat.to_string(): "Kitchen" } }))["id"].clone();
    let b = call(&app, "item.save", json!({ "name": "컵" }))["id"].clone();
    let value = |ai: bool| {
        let all = call(&app, "fill.suggest", json!({ "ids": [a, b], "ai": ai }));
        all["rows"].as_array().unwrap().iter().map(|r| (r["id"].clone(), r["attr"].clone(), r["value"].as_str().unwrap().to_string())).collect::<Vec<_>>()
    };
    assert_eq!(value(false), [(a.clone(), brand.clone(), "".into()), (b.clone(), cat.clone(), "Kitchen".into()), (b.clone(), brand.clone(), "".into())]);
    answers(&app, json!({ "rows": [{ "item": a, "attribute": cat, "value": "다른 값" }, { "item": b, "attribute": cat, "value": "kitchen" }, { "item": b, "attribute": brand, "value": "담다" }] }));
    assert_eq!(value(true), [(a.clone(), brand.clone(), "".into()), (b.clone(), cat.clone(), "Kitchen".into()), (b.clone(), brand.clone(), "담다".into())]);
    assert_eq!(call(&app, "fill.apply", json!({ "rows": [{ "id": a, "attr": cat, "value": "x" }, { "id": b, "attr": cat, "value": "주방" }] })), json!({ "n": 1 }));
}

#[test]
fn matches_columns_and_makes_tables() {
    let app = App::test("ko");
    let args = json!({ "target": "items", "cols": ["상품명칭", "입고가", "SKU"], "rows": [["컵", "100", "A"]] });
    assert_eq!(call(&app, "import.map", args.clone()), json!({ "by": "rules", "map": {}, "cols": null, "rows": null }));
    answers(&app, json!({ "rows": [{ "field": "name", "column": 0 }, { "field": "buy", "column": 1 }, { "field": "sell", "column": 1 }, { "field": "safety", "column": 9 }, { "field": "x", "column": 0 }] }));
    assert_eq!(call(&app, "import.map", args)["map"], json!({ "sku": 2, "name": 0, "buy": 1 }));
    answers(&app, json!({ "rows": [{ "cells": [{ "field": "name", "value": "종이컵" }, { "field": "buy", "value": "1200" }, { "field": "sku", "value": "지어냄" }] }] }));
    let table = call(&app, "import.map", json!({ "target": "items", "text": "종이컵은 1,200원이에요" }));
    assert_eq!((&table["map"], &table["rows"]), (&json!({ "name": 0, "buy": 1 }), &json!([["종이컵", "1200"]])));
}
