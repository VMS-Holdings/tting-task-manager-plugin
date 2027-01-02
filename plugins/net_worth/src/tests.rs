//! The example values of the spec, and what must hold whatever a person writes.
mod budget;
mod changing;
mod reading;
mod stored;
mod sums;
mod tools;

use crate::app::App;
use crate::rpc::lock;
use serde_json::{Value, json};
use std::sync::Arc;

const TODAY: &str = "2026-12-29";

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).unwrap_err().1
}

fn state(app: &App) -> Value {
    call(app, "state", json!({}))
}

fn net(app: &App) -> i64 {
    state(app)["sum"]["net"].as_i64().unwrap()
}

/// The sample just loaded.
fn sampled(lang: &str) -> Arc<App> {
    let app = App::test(lang, TODAY);
    call(&app, "sample.load", json!({}));
    app
}

fn read(app: &App, text: &str) -> Value {
    call(app, "read", json!({ "text": text }))["preview"].clone()
}

/// The sample with the sample text read by the plain rules and saved.
fn saved() -> (Arc<App>, Value) {
    let app = sampled("ko");
    let text = call(&app, "sample.text", json!({}))["text"].as_str().unwrap().to_string();
    let p = read(&app, &text);
    let r = call(&app, "preview.save", json!({ "preview": p }));
    assert_eq!(r["n"], 9, "{r}");
    (app, r)
}

fn item(app: &App, name: &str) -> Value {
    let s = state(app);
    s["items"].as_array().unwrap().iter().find(|i| i["name"] == name).unwrap_or_else(|| panic!("no {name}")).clone()
}

fn id(app: &App, name: &str) -> i64 {
    item(app, name)["id"].as_i64().unwrap()
}

/// `amount` or `qty avg price` and so on, as boxes.
fn boxes(of: &[(&str, &str)]) -> Value {
    let mut v = json!({});
    of.iter().for_each(|(k, x)| v[*k] = json!(x));
    v
}

fn cash(name: &str, amount: &str) -> Value {
    json!({ "kind": "cash", "name": name, "currency": "KRW", "boxes": { "amount": amount } })
}

fn answers(app: &App, answer: Value) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer }))));
}

/// One entry of a model's answer, with only the given fields filled in.
fn entry(lines: &[i64], kind: &str, name: &str, more: Value) -> Value {
    let mut v = json!({ "lines": lines, "kind": kind, "name": name, "place": null, "currency": "KRW", "op": "set", "all": false, "qty": null, "avg_price": null, "price": null, "cost": null, "value": null,
        "profit": null, "profit_rate": null, "amount": null, "rate": null, "end_date": null, "match_id": null, "guessed": [] });
    more.as_object().unwrap().iter().for_each(|(k, x)| v[k] = x.clone());
    v
}

fn answer(items: Vec<Value>, ignored: Value) -> Value {
    json!({ "items": items, "ignored": ignored, "rates": [] })
}

fn saves(app: &App, preview: &Value) -> Value {
    let r = call(app, "preview.save", json!({ "preview": preview }));
    assert!(r["wrong"].is_null(), "{r}");
    r
}
