use crate::app::{App, Cx};
use crate::clock::{self, DAY};
use crate::rpc::{Out, lock};
use serde_json::{Value, json};
use std::sync::Arc;

mod ai;
mod files;
mod glance;
mod items;
mod old;
mod records;
mod rules;
mod sample;
mod share;
mod tools;

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn wrong(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).expect_err(method).1
}

/// Puts `answer` in place of the app's model.
fn answers(app: &App, answer: Value) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer }))));
}

/// Does `work` as if it were `now`.
fn at<T>(app: &App, now: i64, work: impl FnOnce(&Cx) -> Out<T>) -> T {
    app.quietly(now, work).unwrap()
}

fn item(app: &App, name: &str, initial: Value) -> i64 {
    call(app, "item.save", json!({ "name": name, "initial": initial }))["id"].as_i64().unwrap()
}

fn stock(app: &App, id: i64) -> Value {
    call(app, "item.get", json!({ "id": id }))["item"]["stock"].clone()
}

fn sheet(kind: &str, item: i64, qty: Value) -> Value {
    json!({ "kind": kind, "at": null, "partner": null, "lines": [{ "item": item, "qty": qty }], "memo": "", "files": [] })
}

fn record(app: &App, kind: &str, item: i64, qty: Value) -> i64 {
    call(app, "tx.save", sheet(kind, item, qty))["id"].as_i64().unwrap()
}

/// An item as old as `days`, with nothing in it.
fn old_item(app: &App, name: &str, days: i64) -> i64 {
    at(app, clock::now() - days * DAY, |cx| crate::items::save(cx, &json!({ "name": name })))["id"].as_i64().unwrap()
}

fn with(mut base: Value, more: Value) -> Value {
    for (k, v) in more.as_object().unwrap() {
        base[k] = v.clone();
    }
    base
}
