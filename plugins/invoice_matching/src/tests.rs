//! Everything goes in the way the screen and the assistant do it. Names and numbers are made up.
use crate::app::This;
use plugin_kit::App;
use plugin_kit::serde_json::{Value, json};
use std::sync::Arc;

mod counting;
mod matching;
mod reading;
mod sample;
mod saving;
mod tools;

fn open() -> Arc<App> {
    App::test(This, env!("CARGO_MANIFEST_DIR"), "ko")
}

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).map_or_else(|e| e.1, |v| panic!("{method} went through: {v}"))
}

/// text, quantity, unit, price
type Row<'a> = (&'a str, &'a str, &'a str, &'a str);

fn lines(rows: &[Row]) -> Value {
    rows.iter().map(|r| json!({ "text": r.0, "qty": r.1, "unit": r.2, "price": r.3 })).collect()
}

const MAKER: &str = "Tidemark Chandlers";

fn order(app: &App, number: &str, currency: &str, rows: &[Row]) -> Value {
    call(app, "order.save", json!({ "set": { "number": number, "supplier": MAKER, "currency": currency }, "lines": lines(rows) }))["order"].clone()
}

/// An invoice with every field it needs, its totals the sum of its lines.
fn invoice(app: &App, number: &str, order: &str, currency: &str, rows: Value, total: &str) -> Value {
    let set = json!({ "number": number, "supplier": MAKER, "order_no": order, "issued": "2026-07-13", "currency": currency, "subtotal": total, "total": total });
    call(app, "invoice.save", json!({ "set": set, "lines": rows }))["invoice"].clone()
}

fn get(app: &App, id: &Value) -> Value {
    call(app, "invoice.get", json!({ "id": id, "list": {} }))
}

fn codes(v: &Value) -> Vec<String> {
    v["reasons"].as_array().unwrap().iter().map(|r| r["code"].as_str().unwrap().to_string()).collect()
}

fn notes(v: &Value) -> Vec<String> {
    v["notes"].as_array().unwrap().iter().map(|r| r["code"].as_str().unwrap().to_string()).collect()
}

fn matched(v: &Value) -> (i64, i64) {
    (v["matched"]["n"].as_i64().unwrap(), v["matched"]["of"].as_i64().unwrap())
}

fn head<'a>(v: &'a Value, field: &str) -> &'a Value {
    v["head"].as_array().unwrap().iter().find(|h| h["field"] == field).unwrap()
}

fn limits(app: &App, price: &str, how: &str, percent: &str, money: &str) {
    call(app, "settings.save", json!({ "price_percent": price, "amount_how": how, "amount_percent": percent, "amount_money": money }));
}

#[test]
fn everything_is_declared() {
    assert_eq!(open().problems(), Vec::<String>::new());
}
