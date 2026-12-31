//! Whole invoices beside an order or a cost: the cases of the original, with made-up names.
use super::{MAKER, call, codes, fails, get, head, invoice, limits, lines, matched, notes, open, order};
use crate::words;
use plugin_kit::App;
use plugin_kit::serde_json::{Value, json};

#[test]
fn all_six_lines_match() {
    let app = open();
    let rows = [("Cylinder oil", "10000", "L", "2.12"), ("System oil", "6000", "L", "1.97"), ("Gear oil", "2000", "L", "2.12"), ("Compressor oil", "100", "L", "18.30"), ("Hydraulic oil", "60", "L", "18.11"), ("Delivery", "1", "PC", "1850.00")];
    order(&app, "A-1", "USD", &rows);
    let mut sent = lines(&rows);
    for (i, amount) in ["21200.00", "11820.00", "4240.00", "1829.80", "1086.36", "1850.00"].iter().enumerate() {
        sent[i]["amount"] = json!(amount);
    }
    let v = invoice(&app, "T-1", "A-1", "USD", sent, "42026.16");
    assert_eq!((v["result"].as_str(), matched(&v), codes(&v)), (Some("ok"), (6, 6), vec![]));
}

#[test]
fn a_line_that_was_not_ordered() {
    let app = open();
    let ordered: Vec<(String, &str)> = (1..=9).map(|n| (format!("Spare part number {n}"), "127200")).chain([("Gasket set".to_string(), "10150")]).collect();
    let mut rows: Vec<super::Row> = ordered.iter().map(|(t, p)| (t.as_str(), "1", "PC", *p)).collect();
    let o = order(&app, "A-1", "JPY", &rows);
    assert_eq!(o["total"], "1154950");
    rows.push(("Freight charge", "1", "", "350"));
    let v = invoice(&app, "T-1", "A-1", "JPY", lines(&rows), "1155300");
    assert_eq!((v["result"].as_str(), matched(&v)), (Some("look"), (10, 11)));
    assert_eq!((head(&v, "total")["diff"].as_str(), v["lines"][10]["extra"].as_bool()), (Some("350"), Some(true)));
    assert_eq!(codes(&v), ["over_total", "extra_line", "over_subtotal"]);
}

#[test]
fn lines_with_the_same_text_pair_one_by_one() {
    let app = open();
    let ring = ("O-ring", "2", "PC", "3760");
    let o = order(&app, "A-1", "JPY", &[ring, ring, ring]);
    let v = invoice(&app, "T-1", "A-1", "JPY", lines(&[ring, ring, ring, ring]), "30080");
    let on: Vec<&Value> = v["lines"].as_array().unwrap().iter().map(|l| &l["order_line"]).collect();
    assert_eq!(on, [&o["lines"][0]["id"], &o["lines"][1]["id"], &o["lines"][2]["id"], &Value::Null]);
    assert_eq!(matched(&v), (3, 4));
}

#[test]
fn a_likely_text_pairs_and_an_unlikely_one_does_not() {
    let alike = |a: &str, b: &str| words::Alike::of(&words::words(a), &words::words(b)).enough();
    assert!(alike("Cotton working gloves, size L", "Working gloves cotton L"));
    assert!(!alike("O-ring", "Casing ring"));
    assert!(!alike("", ""));
}

#[test]
fn units_and_currencies_that_differ() {
    let app = open();
    order(&app, "A-1", "USD", &[("Rope", "2", "PC", "5.00")]);
    let v = invoice(&app, "1", "A-1", "USD", lines(&[("Rope", "2", "pcs", "5.00")]), "10.00");
    assert_eq!(v["result"], "ok");
    let id = v["lines"][0]["order_line"].clone();
    let far = json!([{ "text": "Rope", "qty": "2", "unit": "MTR", "price": "9.00", "order_line": id, "hand": true }]);
    let v = call(&app, "invoice.save", json!({ "id": v["id"], "lines": far }))["invoice"].clone();
    assert!(codes(&v).contains(&"line_unit".to_string()) && !codes(&v).contains(&"line_price".to_string()));
    let v = invoice(&app, "2", "A-1", "EUR", lines(&[("Rope", "9", "PC", "50.00")]), "450.00");
    assert_eq!(codes(&v)[0], "currency");
    assert!(codes(&v).contains(&"line_qty".to_string()) && !codes(&v).iter().any(|c| c.starts_with("over_") || c == "line_price"));
}

#[test]
fn a_cost_that_goes_over_its_expected_amount() {
    let app = open();
    call(&app, "cost.save", json!({ "set": { "ship": "Lanternfish", "voyage": "26-07", "kind": "port", "first": "120000", "revised": "131400", "before": "62300" } }));
    let bill = |n: &str, amount: &str| {
        let set = json!({ "number": n, "supplier": MAKER, "issued": "2026-07-13", "currency": "USD", "total": amount, "ship": "M/V Lanternfish", "voyage": "26-07", "mode": "cost" });
        call(&app, "invoice.save", json!({ "set": set, "lines": [{ "text": "Port dues", "amount": amount, "kind": "port" }] }))["invoice"].clone()
    };
    let v = bill("1", "70000.00");
    assert_eq!((v["result"].as_str(), v["cost"][0]["left"].as_str(), codes(&v)), (Some("look"), Some("-900.00"), vec!["cost_over".to_string()]));
    call(&app, "invoice.delete", json!({ "id": v["id"] }));
    let v = bill("2", "69100.00");
    assert_eq!((v["result"].as_str(), v["cost"][0]["left"].as_str()), (Some("ok"), Some("0.00")));
    let row = call(&app, "costs", json!({ "q": "", "only": "" }))["groups"][0]["rows"][0].clone();
    assert_eq!((row["left"].as_str(), row["billed"].as_str()), (Some("0.00"), Some("69100.00")));
    let none = call(&app, "invoice.save", json!({ "id": v["id"], "set": { "voyage": "26-08" } }))["invoice"].clone();
    assert_eq!(codes(&none), ["no_expected"]);
}

#[test]
fn the_same_invoice_twice() {
    let app = open();
    order(&app, "A-1", "USD", &[("Rope", "9", "PC", "5.00")]);
    let one = [("Rope", "1", "PC", "5.00")];
    let first = invoice(&app, "TL-2041", "A-1", "USD", lines(&one), "5.00");
    let again = invoice(&app, "tl 2041", "A-1", "USD", lines(&one), "5.00");
    assert_eq!((codes(&again)[0].as_str(), again["dup"]["id"].clone()), ("same_number", first["id"].clone()));
    assert_eq!(get(&app, &first["id"])["result"], "ok");
    let alike = invoice(&app, "TL-2042", "A-1", "USD", lines(&one), "5.00");
    assert_eq!(codes(&alike), ["alike"]);
    for v in [&first, &alike] {
        call(&app, "invoice.decide", json!({ "id": v["id"], "state": "rejected", "opinion": "x" }));
    }
    let again = get(&app, &again["id"]);
    assert_eq!((again["result"].as_str(), notes(&again).contains(&"same_rejected".to_string())), (Some("ok"), true));
}

fn with_account(app: &App, n: &str, account: &str) -> Value {
    let v = invoice(app, n, "A-1", "USD", lines(&[("Rope", "1", "PC", "5.00")]), "5.00");
    call(app, "invoice.save", json!({ "id": v["id"], "set": { "account": account, "issued": format!("2026-07-1{n}") } }))["invoice"].clone()
}

#[test]
fn a_reopened_approval_no_longer_vouches_for_its_account() {
    let app = open();
    order(&app, "A-1", "USD", &[("Rope", "9", "PC", "1.00")]);
    let approve = |v: &Value| call(&app, "invoice.decide", json!({ "id": v["id"], "state": "approved", "opinion": "ok" }));
    let status = |v: &Value| get(&app, &v["id"])["account"]["status"].clone();
    let (first, second) = (with_account(&app, "1", "XX11 TIDE 0000 4455"), with_account(&app, "2", "XX11 TIDE 0000 4455"));
    approve(&first);
    assert_eq!(status(&second), "same");
    call(&app, "invoice.reopen", json!({ "id": first["id"] }));
    assert_eq!((status(&first), status(&second)), (json!("first"), json!("first")));
    approve(&first);
    approve(&second);
    call(&app, "invoice.reopen", json!({ "id": first["id"] }));
    assert_eq!(status(&first), "same");
}

#[test]
fn another_account_stops_the_invoice_until_it_was_checked() {
    let app = open();
    order(&app, "A-1", "USD", &[("Rope", "9", "PC", "5.00")]);
    let first = with_account(&app, "1", "XX11 TIDE 0000 4455");
    assert_eq!((first["result"].as_str(), first["account"]["status"].as_str()), (Some("ok"), Some("first")));
    call(&app, "invoice.decide", json!({ "id": first["id"], "state": "approved", "opinion": "" }));
    assert_eq!(with_account(&app, "2", "xx11tide00004455")["account"]["status"], "same");
    let v = with_account(&app, "3", "XX11 TIDE 0000 9999");
    assert_eq!((v["result"].as_str(), codes(&v)[0].as_str()), (Some("stop"), "account_changed"));
    let approve = json!({ "id": v["id"], "state": "approved", "opinion": "ok" });
    assert_eq!(fails(&app, "invoice.decide", approve.clone()), "error.stopped");
    assert_eq!(fails(&app, "invoice.account", json!({ "id": v["id"], "how": " " })), "error.how");
    let v = call(&app, "invoice.account", json!({ "id": v["id"], "how": "called" }))["invoice"].clone();
    assert_eq!((v["result"].as_str(), v["account"]["checked"]["how"].as_str()), (Some("ok"), Some("called")));
    let moved = call(&app, "invoice.save", json!({ "id": v["id"], "set": { "account": "XX11 TIDE 0000 8888" } }))["invoice"].clone();
    assert_eq!(moved["result"], "stop");
}

#[test]
fn nothing_to_compare_with() {
    let app = open();
    let v = invoice(&app, "1", "A-404", "USD", lines(&[("Rope", "1", "PC", "5.00")]), "5.00");
    assert_eq!((v["result"].as_str(), v["order_missing"].as_bool()), (Some("none"), Some(true)));
    // The order comes later, and the invoice finds it.
    let made = call(&app, "order.save", json!({ "set": { "number": "a404", "supplier": MAKER, "currency": "USD" }, "lines": lines(&[("Rope", "1", "PC", "5.00")]) }));
    assert_eq!(made["linked"], 1);
    assert_eq!(get(&app, &v["id"])["result"], "ok");
}

#[test]
fn needed_fields_keep_an_invoice_from_being_approved() {
    let app = open();
    order(&app, "A-1", "USD", &[("Rope", "1", "PC", "5.00")]);
    let v = invoice(&app, "1", "A-1", "USD", lines(&[("Rope", "1", "PC", "5.00")]), "5.00");
    let v = call(&app, "invoice.save", json!({ "id": v["id"], "set": { "issued": "" } }))["invoice"].clone();
    assert_eq!(codes(&v), ["missing"]);
    assert_eq!(fails(&app, "invoice.decide", json!({ "id": v["id"], "state": "approved", "opinion": "x" })), "error.missing");
}

#[test]
fn supplier_and_ship_come_before_the_totals() {
    let app = open();
    limits(&app, "0", "percent", "0", "0");
    call(&app, "order.save", json!({ "set": { "number": "A-1", "supplier": MAKER, "currency": "USD", "ship": "등불호 (Lanternfish)" }, "lines": lines(&[("Rope", "1", "PC", "5.00")]) }));
    let v = invoice(&app, "1", "A-1", "USD", lines(&[("Rope", "1", "PC", "9.00")]), "9.00");
    let same = call(&app, "invoice.save", json!({ "id": v["id"], "set": { "ship": "MV LANTERNFISH" } }))["invoice"].clone();
    assert!(!codes(&same).contains(&"ship".to_string()));
    let other = call(&app, "invoice.save", json!({ "id": v["id"], "set": { "ship": "Seahorse" } }))["invoice"].clone();
    assert_eq!(codes(&other)[..2], ["ship", "over_total"]);
}

#[test]
fn a_ship_is_named_without_its_mark() {
    for (written, name) in [("M/V Seahorse", "Seahorse"), ("mv. Seahorse", "Seahorse"), ("MV", "MV"), ("MVP One", "MVP One"), ("새벽호", "새벽호")] {
        assert_eq!(words::ship_name(written), name);
    }
}

fn from(app: &App, supplier: &str, qty: &str) -> Value {
    call(app, "order.save", json!({ "set": { "number": "PO-77", "supplier": supplier, "currency": "USD" }, "lines": lines(&[("Rope", qty, "PC", "1.00")]) }))
}

#[test]
fn an_invoice_moves_to_the_order_of_its_own_supplier() {
    let app = open();
    let one = from(&app, "Sup One", "10")["order"].clone();
    let bill = |n: &str| {
        let set = json!({ "number": n, "supplier": "Sup Two", "order_no": "PO-77", "issued": "2026-07-13", "currency": "USD", "subtotal": "10.00", "total": "10.00" });
        call(&app, "invoice.save", json!({ "set": set, "lines": lines(&[("Rope", "10", "PC", "1.00")]) }))["invoice"].clone()
    };
    let (open_one, chosen, own) = (bill("1"), bill("2"), invoice(&app, "3", "PO-77", "USD", lines(&[]), "1.00"));
    assert_eq!(codes(&open_one)[0], "supplier");
    call(&app, "invoice.save", json!({ "id": chosen["id"], "order_id": one["id"] }));
    let two = from(&app, "Sup Two", "20");
    assert_eq!((two["linked"].as_i64(), two["order"]["invoices"].as_array().unwrap().len()), (Some(1), 1));
    let moved = get(&app, &open_one["id"]);
    assert_eq!((&moved["order"]["id"], moved["result"].as_str(), codes(&moved)), (&two["order"]["id"], Some("ok"), vec![]));
    // Chosen by hand, or of a third supplier: it stays, and is compared with what is left there.
    for v in [&chosen, &own] {
        assert_eq!(get(&app, &v["id"])["order"]["id"], one["id"]);
    }
    let stays = get(&app, &chosen["id"]);
    assert!(!codes(&stays).iter().any(|c| c == "line_qty"), "{:?}", codes(&stays));
}

#[test]
fn suppliers_that_become_one_bring_the_invoice_to_their_order() {
    let app = open();
    from(&app, "Sup One", "10");
    let two = from(&app, "Sup Two", "20")["order"].clone();
    let set = json!({ "number": "1", "supplier": "Second Supplies", "order_no": "PO-77", "issued": "2026-07-13", "currency": "USD", "total": "20.00" });
    let v = call(&app, "invoice.save", json!({ "set": set, "lines": lines(&[("Rope", "20", "PC", "1.00")]) }))["invoice"].clone();
    call(&app, "supplier.merge", json!({ "id": v["supplier"]["id"], "from": v["supplier"]["id"], "into": two["supplier"]["id"] }));
    let v = get(&app, &v["id"]);
    assert_eq!((&v["order"]["id"], v["result"].as_str()), (&two["id"], Some("ok")));
}

#[test]
fn the_list_of_orders_goes_past_a_hundred() {
    let app = open();
    for n in 0..110 {
        order(&app, &format!("L-{n}"), "USD", &[]);
    }
    let seen = |args: Value| {
        let out = call(&app, "orders", args);
        (out["rows"].as_array().unwrap().len(), out["count"].as_i64(), out["more"].as_bool())
    };
    assert_eq!(seen(json!({ "limit": 200, "offset": 0 })), (110, Some(110), Some(false)));
    assert_eq!(seen(json!({ "q": "" })), (100, Some(110), Some(true)));
}

#[test]
fn costs_that_were_there_already_are_counted() {
    let app = open();
    let row = |ship: &str, voyage: &str, kind: &str, first: &str| json!({ "ship": ship, "voyage": voyage, "kind": kind, "first": first });
    call(&app, "cost.save", json!({ "set": row("Vessel A", "V1", "agency", "1000") }));
    let added = call(&app, "cost.add_many", json!({ "rows": [row("Vessel A", "V1", "agency", "5"), row("Vessel C", "V9", "fuel", "700")] }));
    assert_eq!(added, json!({ "n": 1, "skipped": 1 }));
}
