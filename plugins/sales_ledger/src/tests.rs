use crate::app::App;
use crate::rpc::Fault;
use serde_json::{Value, json};
use std::sync::Arc;

mod ai;
mod ledger;
mod share;

/// The day the examples of the plan are counted from.
pub const TODAY: &str = "2026-12-29";

/// A new ledger in Korean won.
pub fn ko() -> Arc<App> {
    App::test("ko", TODAY)
}

pub fn call(app: &Arc<App>, name: &str, args: Value) -> Value {
    app.call(name, &args).unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

pub fn fail(app: &Arc<App>, name: &str, args: Value) -> String {
    match app.call(name, &args) {
        Err(Fault(_, key)) => key,
        Ok(v) => panic!("{name} gave {v}"),
    }
}

/// The locale key that says what is wrong with a field.
pub fn wrong(app: &Arc<App>, name: &str, args: Value, field: &str) -> String {
    let out = call(app, name, args);
    out["wrong"][field]["key"].as_str().unwrap_or_else(|| panic!("{field} is not wrong in {out}")).to_string()
}

pub fn customer(app: &Arc<App>, args: Value) -> i64 {
    let out = call(app, "customer.save", args);
    out["id"].as_i64().unwrap_or_else(|| panic!("{out}"))
}

pub fn item(app: &Arc<App>, name: &str, price: Option<i64>) -> i64 {
    call(app, "item.save", json!({ "name": name, "price": price.map(won) }))["id"].as_i64().unwrap()
}

/// A price in whole won, as the ledger keeps it.
pub fn won(price: i64) -> i64 {
    price * crate::money::PRICE
}

/// A line with a price typed by hand. Quantity in whole ones.
pub fn line(name: &str, qty: i64, price: i64) -> Value {
    json!({ "name": name, "qty": qty * 1000, "price": won(price), "by": "hand" })
}

pub fn sell(app: &Arc<App>, customer_id: i64, date: &str, lines: Value) -> i64 {
    let out = call(app, "sale.save", json!({ "customer_id": customer_id, "date": date, "lines": lines, "allow_over": true }));
    out["id"].as_i64().unwrap_or_else(|| panic!("{out}"))
}

pub fn pay(app: &Arc<App>, customer_id: i64, date: &str, amount: i64) -> i64 {
    let out = call(app, "payment.save", json!({ "customer_id": customer_id, "date": date, "amount": amount, "method": "bank" }));
    out["id"].as_i64().unwrap_or_else(|| panic!("{out}"))
}

/// A customer or an item in `state`, by name.
pub fn named(app: &Arc<App>, list: &str, name: &str) -> Value {
    let state = call(app, "state", json!({}));
    state[list].as_array().unwrap().iter().find(|v| v["name"] == json!(name)).cloned().unwrap_or_else(|| panic!("no {name}"))
}
