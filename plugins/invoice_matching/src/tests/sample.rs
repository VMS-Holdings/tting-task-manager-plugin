use super::{call, codes, get, head, invoice, matched, notes, open};
use crate::dates;
use plugin_kit::App;
use plugin_kit::serde_json::{Value, json};

fn find(app: &App, number: &str) -> Value {
    let rows = call(app, "invoices", json!({}))["rows"].clone();
    let id = rows.as_array().unwrap().iter().find(|r| r["number"] == number).unwrap_or_else(|| panic!("no {number}"))["id"].clone();
    get(app, &id)
}

#[test]
fn nine_invoices_as_the_table_has_them() {
    let app = open();
    assert_eq!(call(&app, "sample.load", json!({}))["added"], 9);
    // number, result, state, lines, difference of the totals, first reason
    let table = [
        ("TL-2041", "ok", "approved", (3, 3), Value::Null, ""),
        ("NV-8830", "look", "new", (5, 6), json!("380"), "over_total"),
        ("PC-5512", "look", "new", (2, 3), json!("7.00"), "over_total"),
        ("PC-5470", "ok", "approved", (1, 1), json!("-1680.00"), ""),
        ("PC-5519", "look", "new", (0, 1), json!("420.00"), "over_total"),
        ("KB-318", "look", "new", (0, 1), Value::Null, "cost_over"),
        ("KB-319", "stop", "new", (1, 1), Value::Null, "account_changed"),
        ("TL 2041", "look", "hold", (0, 3), json!("18892.00"), "same_number"),
        ("PC-5440", "ok", "rejected", (1, 1), Value::Null, ""),
    ];
    for (number, result, state, of, diff, why) in table {
        let v = find(&app, number);
        let first = codes(&v).first().cloned().unwrap_or_default();
        let total = v["head"].as_array().unwrap().iter().find(|h| h["field"] == "total").map_or(Value::Null, |h| h["diff"].clone());
        assert_eq!((v["result"].as_str(), v["state"].as_str(), matched(&v), first.as_str()), (Some(result), Some(state), of, why), "{number}: {:?}", codes(&v));
        assert_eq!(total, diff, "{number}");
        assert_eq!(v["sample"], true);
    }
    assert!(notes(&find(&app, "PC-5470")).contains(&"partial".to_string()));
    assert_eq!(head(&find(&app, "NV-8830"), "total")["ok"], false);
    assert_eq!((find(&app, "NV-8830")["base_total"].as_str(), find(&app, "KB-318")["cost"][0]["left"].as_str()), (Some("2932.67"), Some("-700.00")));
    assert_eq!(call(&app, "sample.load", json!({}))["added"], 0);
}

#[test]
fn the_numbers_above_the_list() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let l = call(&app, "invoices", json!({}));
    let tile = |k: &str| (l["tiles"][k]["n"].as_i64().unwrap(), l["tiles"][k]["amount"].as_str().unwrap_or_default().to_string());
    assert_eq!(tile("new"), (5, "24522.07".into()));
    assert_eq!((tile("hold"), tile("rejected"), tile("approved")), ((1, "18892.00".into()), (1, "90.00".into()), (2, "21412.00".into())));
    assert_eq!((tile("look").0, tile("late").0, l["figures"].as_str()), (6, 1, Some("sample")));
    let order: Vec<&str> = l["rows"].as_array().unwrap().iter().map(|r| r["number"].as_str().unwrap()).collect();
    assert_eq!(order[..2], ["KB-319", "NV-8830"]);
    let nv = find(&app, "NV-8830");
    let doc = nv["files"].as_array().unwrap().iter().find(|f| f["what"] == "invoice").unwrap();
    assert_eq!(call(&app, "file.get", json!({ "id": doc["id"] }))["doc"]["total"], "458230");
}

#[test]
fn the_sample_stays_apart_and_goes_at_once() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let mine = invoice(&app, "M-1", "", "USD", json!([{ "text": "Rope", "amount": "5.00" }]), "5.00");
    call(&app, "invoice.save", json!({ "id": mine["id"], "set": { "due": dates::iso(dates::today()) } }));
    let l = call(&app, "invoices", json!({}));
    assert_eq!((l["figures"].as_str(), l["tiles"]["new"]["n"].as_i64(), l["count"].as_i64()), (Some("mine"), Some(1), Some(10)));
    let out = call(&app, "export", json!({}));
    assert_eq!(out["n"], 1);
    assert!(std::path::Path::new(out["path"].as_str().unwrap()).is_file());
    let days = |n| dates::iso(dates::today() + chrono::Days::new(n));
    let due = call(&app, "invoice_matching_due_dates", json!({ "from": days(0), "to": days(60) }));
    let numbers: Vec<&Value> = due["result"]["dates"].as_array().unwrap().iter().map(|d| &d["number"]).collect();
    assert_eq!(numbers, ["M-1"]);
    assert_eq!(call(&app, "invoice_matching_billed", json!({ "order": "PO-26-0117" }))["result"]["orders"], json!([]));
    call(&app, "sample.clear", json!({}));
    assert_eq!(call(&app, "invoices", json!({}))["count"], 1);
    assert_eq!(call(&app, "state", json!({}))["has"], json!({ "mine": true, "sample": false }));
    assert_eq!(call(&app, "suppliers", json!({ "q": "" }))["rows"].as_array().unwrap().len(), 1);
    let left = app.db().unwrap().query_row("SELECT (SELECT count(*) FROM files) + (SELECT count(*) FROM memories) + (SELECT count(*) FROM accounts) + (SELECT count(*) FROM order_lines)", [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(left, 0);
}
