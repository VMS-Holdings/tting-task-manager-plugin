use super::{MAKER, call, codes, fails, get, invoice, lines, open, order};
use crate::{dates, rates};
use plugin_kit::App;
use plugin_kit::rpc::lock;
use plugin_kit::serde_json::{Value, json};
use std::time::Instant;

const ROPE: [super::Row; 1] = [("Rope", "1", "PC", "5.00")];

fn save(app: &App, args: Value) -> Value {
    call(app, "invoice.save", args)
}

#[test]
fn two_windows_on_one_invoice() {
    let app = open();
    let v = invoice(&app, "1", "", "USD", lines(&ROPE), "5.00");
    let (id, rev) = (&v["id"], &v["rev"]);
    save(&app, json!({ "id": id, "rev": rev, "set": { "note": "first" } }));
    let other = save(&app, json!({ "id": id, "rev": rev, "set": { "ship": "Seahorse" } }));
    assert_eq!((other["invoice"]["set"]["note"].as_str(), other["invoice"]["set"]["ship"].as_str()), (Some("first"), Some("Seahorse")));
    let clash = save(&app, json!({ "id": id, "rev": rev, "set": { "note": "second" } }));
    assert_eq!(clash["conflict"], json!([{ "field": "note", "now": "first", "mine": "second" }]));
    assert_eq!(get(&app, id)["set"]["note"], "first");
    let forced = save(&app, json!({ "id": id, "rev": clash["rev"], "force": true, "set": { "note": "second" } }));
    assert_eq!(forced["invoice"]["set"]["note"], "second");
    let more = json!([{ "text": "Rope" }, { "text": "Tar" }]);
    save(&app, json!({ "id": id, "rev": forced["invoice"]["rev"], "lines": more }));
    let clash = save(&app, json!({ "id": id, "rev": forced["invoice"]["rev"], "lines": [] }));
    assert_eq!(clash["conflict"][0]["field"], "lines");
    call(&app, "invoice.decide", json!({ "id": id, "state": "rejected", "opinion": "x" }));
    assert_eq!(save(&app, json!({ "id": id, "set": { "note": "" } }))["locked"], "rejected");
    call(&app, "invoice.delete", json!({ "id": id }));
    assert_eq!(save(&app, json!({ "id": id, "set": { "note": "" } }))["gone"], true);
}

#[test]
fn a_dry_save_keeps_nothing() {
    let app = open();
    let rev = call(&app, "rev", json!({}));
    let v = save(&app, json!({ "dry": true, "set": { "number": "1", "supplier": MAKER, "currency": "USD" }, "lines": [{ "text": "a" }, { "text": "b", "price": "1.2340", "qty": "2" }] }));
    assert_eq!((v["invoice"]["lines"].as_array().unwrap().len(), v["invoice"]["lines"][1]["price"].as_str()), (2, Some("1.2340")));
    assert_eq!((call(&app, "rev", json!({})), call(&app, "invoices", json!({}))["count"].as_i64()), (rev, Some(0)));
    assert!(call(&app, "state", json!({}))["suppliers"].as_array().unwrap().is_empty());
}

#[test]
fn deciding_needs_an_opinion_and_what_was_on_the_screen() {
    let app = open();
    order(&app, "A-1", "USD", &ROPE);
    let v = invoice(&app, "1", "A-1", "USD", lines(&[("Rope", "1", "PC", "9.00")]), "9.00");
    let decide = |args: Value| call(&app, "invoice.decide", args);
    assert_eq!(fails(&app, "invoice.decide", json!({ "id": v["id"], "state": "approved", "opinion": "" })), "error.opinion");
    assert_eq!(fails(&app, "invoice.decide", json!({ "id": v["id"], "state": "rejected", "opinion": " " })), "error.opinion");
    assert!(decide(json!({ "id": v["id"], "state": "approved", "opinion": "x", "seen": { "result": "ok", "total": "9.00" } }))["changed"].is_object());
    let done = decide(json!({ "id": v["id"], "state": "approved", "opinion": "agreed", "seen": { "result": "look", "total": "9.00" } }))["invoice"].clone();
    assert_eq!((done["state"].as_str(), done["decided"]["changed"].as_bool()), (Some("approved"), Some(false)));
    assert_eq!(fails(&app, "invoice.delete", json!({ "id": v["id"] })), "error.approved_first");
    let o = call(&app, "orders", json!({ "q": "" }))["rows"][0]["id"].clone();
    assert_eq!(fails(&app, "order.delete", json!({ "id": o })), "error.approved_attached");
    let line = call(&app, "order.get", json!({ "id": o }))["lines"][0].clone();
    call(&app, "order.save", json!({ "id": o, "lines": [{ "id": line["id"], "text": "Rope", "qty": "1", "unit": "PC", "price": "9.00" }] }));
    let later = get(&app, &v["id"]);
    assert_eq!((later["state"].as_str(), later["result"].as_str(), later["decided"]["changed"].as_bool()), (Some("approved"), Some("ok"), Some(true)));
    let back = call(&app, "invoice.reopen", json!({ "id": v["id"] }))["invoice"].clone();
    assert_eq!((back["state"].as_str(), back["opinion"].as_str()), (Some("new"), Some("")));
}

#[test]
fn the_same_order_or_cost_is_opened_and_not_doubled() {
    let app = open();
    let o = order(&app, "A-1", "USD", &ROPE);
    assert_eq!(call(&app, "order.save", json!({ "set": { "number": "a 1", "supplier": MAKER, "currency": "USD" }, "lines": [] }))["exists"]["id"], o["id"]);
    let cost = |ship: &str| call(&app, "cost.save", json!({ "set": { "ship": ship, "voyage": "7", "kind": "port", "first": "10" } }));
    let first = cost("Seahorse")["cost"].clone();
    assert_eq!(cost("M/V SEAHORSE")["exists"]["id"], first["id"]);
    assert_eq!(fails(&app, "settings.save", json!({ "base": "EUR" })), "error.base_locked");
}

#[test]
fn corrections_are_remembered_for_the_supplier() {
    let app = open();
    let o = order(&app, "A-1", "USD", &[("Deck brush long", "5", "PC", "3.00")]);
    let v = invoice(&app, "1", "A-1", "USD", lines(&[("Scrubber", "1", "PC", "3.00")]), "3.00");
    let l = &v["lines"][0];
    save(&app, json!({ "id": v["id"], "lines": [{ "id": l["id"], "text": "Scrubber", "qty": "1", "unit": "PC", "price": "3.00", "order_line": o["lines"][0]["id"], "hand": true }], "set": { "terms": "30" } }));
    call(&app, "supplier.save", json!({ "id": v["supplier"]["id"], "set": { "terms": "30" } }));
    let next = invoice(&app, "2", "A-1", "USD", lines(&[("scrubber", "1", "PC", "3.00")]), "3.00");
    assert_eq!((&next["lines"][0]["order_line"], next["set"]["terms"].as_str(), next["set"]["due"].as_str()), (&o["lines"][0]["id"], Some("30"), Some("2026-08-12")));
    let s = call(&app, "supplier.get", json!({ "id": v["supplier"]["id"] }));
    assert_eq!((s["memories"][0]["what"].as_str(), s["terms"].as_str()), (Some("pair"), Some("30")));
    let after = call(&app, "memory.delete", json!({ "id": s["memories"][0]["id"] }));
    assert_eq!(after["supplier"]["memories"], json!([]));
}

#[test]
fn suppliers_merge_with_all_they_have() {
    let app = open();
    let a = invoice(&app, "1", "", "USD", lines(&ROPE), "5.00");
    let b = save(&app, json!({ "set": { "number": "1", "supplier": "Tidemark Chandlers Trading", "currency": "USD" }, "lines": [] }))["invoice"].clone();
    assert_eq!(codes(&b).first().map(String::as_str), Some("no_match"));
    call(&app, "supplier.merge", json!({ "from": b["supplier"]["id"], "into": a["supplier"]["id"] }));
    let b = get(&app, &b["id"]);
    assert_eq!((b["supplier"]["name"].as_str(), codes(&b).contains(&"same_number".to_string())), (Some(MAKER), true));
    let again = save(&app, json!({ "set": { "supplier": "TIDEMARK CHANDLERS TRADING" }, "lines": [], "dry": true }));
    assert_eq!(again["invoice"]["supplier"]["id"], a["supplier"]["id"]);
    assert_eq!(fails(&app, "supplier.delete", json!({ "id": a["supplier"]["id"] })), "error.has_invoices");
}

#[test]
fn a_rate_keeps_its_digits() {
    let app = open();
    *lock(&rates::GET) = |url| url.contains("base=JPY&symbols=USD").then(|| r#"{"amount":1.0,"base":"JPY","date":"2026-07-10","rates":{"USD":0.0064123}}"#.into());
    assert_eq!(call(&app, "invoice.rate", json!({ "currency": "JPY", "date": "2026-07-12" })), json!({ "rate": "0.0064123", "date": "2026-07-10" }));
    assert_eq!(fails(&app, "invoice.rate", json!({ "currency": "KWD", "date": "" })), "error.rate_failed");
    assert_eq!(call(&app, "invoice.rate", json!({ "currency": "USD", "date": "2026-07-12" }))["rate"], "1");
}

/// Asks the real service: `cargo test -- --ignored`.
#[test]
#[ignore = "needs the internet"]
fn a_rate_from_the_bank() {
    let r = call(&open(), "invoice.rate", json!({ "currency": "JPY", "date": "2026-07-12" }));
    assert_eq!(r["date"], "2026-07-10");
    eprintln!("{r}");
}

#[test]
fn two_thousand_invoices_stay_quick() {
    let app = open();
    order(&app, "A-1", "USD", &[("Rope", "100000", "PC", "5.00")]);
    let first = invoice(&app, "Q-0", "A-1", "USD", lines(&ROPE), "5.00");
    app.write(|c| {
        c.execute_batch(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000)
             INSERT INTO invoices (number, number_key, supplier_id, issued, received, due, currency, total, result, state, at, rev, order_no)
             SELECT 'Q-' || i, 'q' || i, (SELECT min(id) FROM suppliers), '2026-07-13', '2026-07-14', '2026-08-13', 'USD', i, 'ok', 'new', i, 1, 'Z' FROM n;
             INSERT INTO invoice_lines (invoice_id, n, text) SELECT id, 1, 'Rope ' || id FROM invoices WHERE order_id IS NULL;",
        )?;
        Ok(Value::Null)
    })
    .unwrap();
    let time = |what: &str, args: Value| {
        let t = Instant::now();
        call(&app, what, args);
        let ms = t.elapsed().as_millis();
        eprintln!("{what}: {ms} ms");
        ms
    };
    // Ten on each order of one supplier: what touches the supplier touches them all.
    app.write(|c| {
        c.execute_batch(
            "INSERT INTO orders (number, number_key, supplier_id, currency, at) SELECT 'B-' || n, 'b' || n, (SELECT min(id) FROM suppliers), 'USD', n FROM (SELECT id / 10 AS n FROM invoices GROUP BY 1);
             INSERT INTO order_lines (order_id, n, text, qty, unit, price) SELECT id, 1, 'Rope', '100', 'PC', '5.00' FROM orders WHERE number LIKE 'B-%';
             UPDATE invoices SET order_id = (SELECT o.id FROM orders o WHERE o.number = 'B-' || (invoices.id / 10)) WHERE number <> 'Q-0';",
        )?;
        Ok(Value::Null)
    })
    .unwrap();
    // A build without optimization, on a busy computer.
    assert!(time("invoices", json!({ "q": "rope" })) < 6000);
    assert!(time("rev", json!({})) < 1000);
    assert!(time("invoice.get", json!({ "id": first["id"], "list": {} })) < 6000);
    assert!(time("invoice.save", json!({ "id": first["id"], "set": { "note": dates::iso(dates::today()) } })) < 6000);
    assert!(time("settings.save", json!({ "price_percent": "3" })) < 60_000);
    assert!(time("invoice.decide", json!({ "id": first["id"], "state": "rejected", "opinion": "x" })) < 6000);
}
