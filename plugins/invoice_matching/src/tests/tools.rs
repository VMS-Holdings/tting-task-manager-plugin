//! The assistant does what the screen does, asks where it must and never gets a full account.
use super::{MAKER, call, get, invoice, lines, open, order};
use plugin_kit::App;
use plugin_kit::serde_json::{Value, json};

const ACCOUNT: &str = "XX11 TIDE 0000 4455";

fn name(tool: &str) -> String {
    format!("invoice_matching_{tool}")
}

fn tool(app: &App, tool: &str, args: Value) -> Value {
    app.tool(&name(tool), &args, None, false).unwrap_or_else(|e| panic!("{tool}: {e:?}"))["result"].clone()
}

fn refused(app: &App, tool: &str, args: Value) -> String {
    app.tool(&name(tool), &args, None, false).map_or_else(|e| e.1, |v| panic!("{tool} went through: {v}"))
}

/// Shows the card, and does the work with its stamp.
fn approved(app: &App, tool: &str, args: Value) -> (Value, Value) {
    let card = app.card(&name(tool), &args, "ko").unwrap_or_else(|e| panic!("{tool}: {e:?}"));
    assert!(refused(app, tool, args.clone()).contains("approval"));
    let done = app.tool(&name(tool), &args, Some(&card["stamp"]), false).unwrap_or_else(|e| panic!("{tool}: {e:?}"));
    (card, done)
}

fn told(card: &Value) -> String {
    card["rows"].as_array().unwrap().iter().map(|r| format!("{}: {}\n", r["label"].as_str().unwrap(), r["value"].as_str().unwrap())).collect()
}

#[test]
fn from_an_invoice_to_its_approval() {
    let app = open();
    let o = tool(&app, "edit_order", json!({ "action": "add", "set": { "number": "A-1", "supplier": MAKER, "currency": "USD" }, "lines": [{ "text": "Rope", "qty": "2", "unit": "PC", "price": "5.00" }] }));
    let set = json!({ "number": "T-1", "supplier": MAKER, "order_no": "A-1", "issued": "2026-07-13", "currency": "USD", "subtotal": "12.00", "total": "12.00", "account": ACCOUNT });
    let v = tool(&app, "edit_invoice", json!({ "action": "add", "set": set, "lines": [{ "text": "Rope", "qty": "2", "unit": "PC", "price": "6.00" }] }));
    assert_eq!((v["result"].as_str(), &v["order_id"]), (Some("look"), &o["id"]));
    assert!(!refused(&app, "decide", json!({ "action": "approve", "id": v["id"], "opinion": "" })).starts_with("error."));
    let (card, _) = approved(&app, "decide", json!({ "action": "approve", "id": v["id"], "opinion": "agreed on the phone" }));
    let text = told(&card);
    for part in [MAKER, "T-1", "12.00 USD", "확인 필요", "Rope", "agreed on the phone"] {
        assert!(text.contains(part), "{part} is not in\n{text}");
    }
    assert!(!text.contains("reason.") && !text.contains("field.") && !text.contains('{'), "{text}");
    let seen = tool(&app, "invoices", json!({ "id": v["id"] }));
    assert_eq!((seen["state"].as_str(), seen["set"]["account"].as_str(), seen["events"][0]["who"].as_str()), (Some("approved"), Some("…4455"), Some("assistant")));
    let everything = format!("{seen}{}{}", tool(&app, "suppliers", json!({ "id": seen["supplier"]["id"] })), tool(&app, "invoices", json!({})));
    assert!(!everything.contains(ACCOUNT) && !everything.contains("0000"));
}

#[test]
fn a_card_is_void_once_something_changed() {
    let app = open();
    order(&app, "A-1", "USD", &[("Rope", "2", "PC", "5.00")]);
    let v = invoice(&app, "1", "A-1", "USD", lines(&[("Rope", "2", "PC", "5.00")]), "10.00");
    let args = json!({ "action": "approve", "id": v["id"], "opinion": "" });
    let card = app.card(&name("decide"), &args, "ko").unwrap();
    call(&app, "invoice.save", json!({ "id": v["id"], "set": { "total": "11.00" } }));
    assert!(app.tool(&name("decide"), &args, Some(&card["stamp"]), false).is_err());
    assert_eq!(get(&app, &v["id"])["state"], "new");
    assert!(app.tool(&name("decide"), &args, None, true).is_err());
}

#[test]
fn an_account_is_checked_on_a_card() {
    let app = open();
    order(&app, "A-1", "USD", &[("Rope", "9", "PC", "5.00")]);
    let add = |n: &str, account: &str| {
        let v = invoice(&app, n, "A-1", "USD", lines(&[("Rope", "1", "PC", "5.00")]), "5.00");
        tool(&app, "edit_invoice", json!({ "action": "change", "id": v["id"], "set": { "account": account, "issued": format!("2026-07-1{n}") } }))
    };
    approved(&app, "decide", json!({ "action": "approve", "id": add("1", ACCOUNT)["id"], "opinion": "" }));
    let v = add("2", "XX99 TIDE 7777 1234");
    assert_eq!(v["result"], "stop");
    refused(&app, "decide", json!({ "action": "approve", "id": v["id"], "opinion": "yes" }));
    let (card, done) = approved(&app, "decide", json!({ "action": "account", "id": v["id"], "how": "called the known number" }));
    assert!(told(&card).contains("1234") && !told(&card).contains("7777") && told(&card).contains("called"));
    assert_eq!(done["result"]["result"], "ok");
    let seen = tool(&app, "invoices", json!({ "id": v["id"] }));
    assert_eq!(seen["account"]["was"], "…4455");
    let supplier = tool(&app, "suppliers", json!({ "id": seen["supplier"]["id"] }));
    let (card, _) = approved(&app, "edit_supplier", json!({ "action": "drop_account", "account": supplier["accounts"][0]["id"] }));
    assert!(told(&card).contains("4455") && !told(&card).contains("0000"));
}

#[test]
fn lines_change_one_by_one() {
    let app = open();
    let o = order(&app, "A-1", "USD", &[("Rope", "2", "PC", "5.00"), ("Tar", "1", "PC", "1.00")]);
    let v = invoice(&app, "1", "A-1", "USD", lines(&[("Rope", "2", "PC", "5.00"), ("Pitch", "1", "PC", "1.00"), ("Soap", "1", "PC", "2.00")]), "13.00");
    let id = |n: usize| v["lines"][n]["id"].clone();
    tool(&app, "edit_invoice", json!({ "action": "lines", "id": v["id"], "lines": [{ "id": id(0), "qty": "1" }, { "id": id(1), "order_line": o["lines"][1]["id"] }, { "id": id(2), "remove": true }, { "text": "Brush", "amount": "3.00", "kind": "stores" }] }));
    let now = get(&app, &v["id"]);
    let rows: Vec<(&str, &str)> = now["lines"].as_array().unwrap().iter().map(|l| (l["text"].as_str().unwrap(), l["amount"].as_str().unwrap_or_default())).collect();
    assert_eq!(rows, [("Rope", "5.00"), ("Pitch", "1.00"), ("Brush", "3.00")]);
    assert_eq!((&now["lines"][1]["order_line"], now["lines"][1]["hand"].as_bool()), (&o["lines"][1]["id"], Some(true)));
    assert!(refused(&app, "edit_invoice", json!({ "action": "lines", "id": v["id"], "lines": [{ "id": 999, "qty": "1" }] })).contains("999"));
    tool(&app, "edit_order", json!({ "action": "lines", "id": o["id"], "lines": [{ "id": o["lines"][0]["id"], "price": "6.00" }] }));
    let changed = tool(&app, "orders", json!({ "id": o["id"] }));
    assert_eq!((changed["lines"][0]["amount"].as_str(), changed["lines"][1]["text"].as_str()), (Some("12.00"), Some("Tar")));
    tool(&app, "edit_order", json!({ "action": "received", "id": o["id"], "rows": [{ "line": o["lines"][0]["id"], "received": "2" }] }));
    assert_eq!(tool(&app, "orders", json!({ "id": o["id"] }))["lines"][0]["received"], "2");
}

#[test]
fn what_cannot_be_undone_shows_a_card() {
    let app = open();
    let o = order(&app, "A-1", "USD", &[("Rope", "2", "PC", "5.00")]);
    let v = invoice(&app, "1", "A-1", "USD", lines(&[("Rope", "2", "PC", "5.00")]), "10.00");
    tool(&app, "edit_cost", json!({ "action": "add", "rows": [{ "ship": "Seahorse", "voyage": "7", "kind": "port", "first": "100" }] }));
    let cost = tool(&app, "costs", json!({}))["costs"][0].clone();
    tool(&app, "edit_cost", json!({ "action": "change", "id": cost["id"], "set": { "revised": "120" } }));
    let (card, _) = approved(&app, "edit_cost", json!({ "action": "delete", "id": cost["id"] }));
    assert!(told(&card).contains("120.00 USD"));
    let (card, _) = approved(&app, "edit_order", json!({ "action": "delete", "id": o["id"] }));
    assert!(told(&card).contains("A-1"));
    assert_eq!(get(&app, &v["id"])["result"], "none");
    call(&app, "file.add", json!({ "name": "more.txt", "data": "cGxhaW4=", "what": "extra", "invoice": v["id"] }));
    let file = get(&app, &v["id"])["files"].as_array().unwrap().iter().find(|f| f["what"] == "extra").unwrap()["id"].clone();
    let (card, _) = approved(&app, "edit_invoice", json!({ "action": "delete_file", "file": file }));
    assert!(told(&card).contains("more.txt"));
    let other = invoice(&app, "2", "", "USD", lines(&[]), "1.00");
    call(&app, "invoice.save", json!({ "id": other["id"], "set": { "supplier": "Lampwick Supply" } }));
    let other = get(&app, &other["id"]);
    let (card, _) = approved(&app, "edit_supplier", json!({ "action": "merge", "from": other["supplier"]["id"], "into": v["supplier"]["id"] }));
    assert!(told(&card).contains("Lampwick Supply") && told(&card).contains(MAKER));
    approved(&app, "edit_invoice", json!({ "action": "delete", "ids": [v["id"], other["id"]] }));
    assert_eq!(tool(&app, "invoices", json!({}))["count"], 0);
    approved(&app, "edit_supplier", json!({ "action": "delete", "id": v["supplier"]["id"] }));
}

#[test]
fn text_is_read_without_the_app_too() {
    let app = open();
    let text = "Tidemark Chandlers\nInvoice No: X-1\nDate: 2026-07-13\nTotal: USD 5.00\nRope  1  PC  5.00  5.00";
    let v = tool(&app, "edit_invoice", json!({ "action": "add_text", "text": text }));
    assert_eq!(v["reading"], "");
    assert_eq!(get(&app, &v["id"])["set"]["number"], "X-1");
    tool(&app, "edit_invoice", json!({ "action": "read_again", "id": v["id"], "replace_lines": true }));
    let r = tool(&app, "sample", json!({ "action": "read" }));
    assert_eq!(get(&app, &r["id"])["set"]["number"], "PC-5525");
}

#[test]
fn the_rest_answers() {
    let app = open();
    tool(&app, "sample", json!({ "action": "load" }));
    assert_eq!(tool(&app, "overview", json!({}))["tiles"]["look"]["n"], 6);
    let l = tool(&app, "invoices", json!({ "result": "look" }));
    assert_eq!((l["count"].as_i64(), l["more"].as_bool()), (Some(6), Some(false)));
    assert!(l["invoices"][0]["why"][0].as_str().unwrap().chars().count() > 5);
    let letter = tool(&app, "ask_supplier", json!({ "id": l["invoices"][1]["id"] }));
    assert!(letter["text"].as_str().unwrap().contains("NV-8830"));
    assert_eq!(tool(&app, "costs", json!({ "only": "unbilled" }))["costs"].as_array().unwrap().len(), 2);
    assert_eq!(tool(&app, "suppliers", json!({}))["count"], 4);
    assert!(tool(&app, "export", json!({}))["n"].as_i64() == Some(9));
    assert_eq!(tool(&app, "settings", json!({ "action": "change", "set": { "price_percent": "5" } }))["price_percent"], "5");
    assert!(refused(&app, "edit_cost", json!({ "action": "add", "rows": [{ "ship": "x", "kind": "nope", "first": "1" }] })).chars().any(|c| ('가'..='힣').contains(&c)));
    let kind = tool(&app, "edit_cost", json!({ "action": "add_kind", "name": "Dry dock" }))["key"].clone();
    assert!(tool(&app, "costs", json!({}))["kinds"].as_array().unwrap().iter().any(|k| k["key"] == kind && k["name"] == "Dry dock"));
    tool(&app, "sample", json!({ "action": "clear" }));
    assert_eq!(tool(&app, "invoices", json!({}))["count"], 0);
}

#[test]
fn what_other_plugins_get() {
    let app = open();
    order(&app, "A-1", "USD", &[("Rope", "9", "PC", "5.00")]);
    let one = |n: &str, qty: &str, total: &str| {
        let v = invoice(&app, n, "A-1", "USD", lines(&[("Rope", qty, "PC", "5.00")]), total);
        call(&app, "invoice.save", json!({ "id": v["id"], "set": { "due": format!("2026-08-0{n}"), "account": ACCOUNT, "note": "secret" } }))["invoice"]["id"].clone()
    };
    let ids = [one("3", "2", "10.00"), one("1", "3", "15.00"), one("2", "1", "5.00")];
    call(&app, "invoice.decide", json!({ "id": ids[0], "state": "approved", "opinion": "" }));
    call(&app, "invoice.decide", json!({ "id": ids[2], "state": "rejected", "opinion": "x" }));
    let due = call(&app, "invoice_matching_due_dates", json!({ "from": "2026-08-01", "to": "2026-08-03" }));
    assert_eq!(due["result"], json!({ "more": false, "dates": [
        { "id": ids[1], "number": "1", "name": MAKER, "date": "2026-08-01", "amount": 1500, "currency": "USD", "state": "new" },
        { "id": ids[0], "number": "3", "name": MAKER, "date": "2026-08-03", "amount": 1000, "currency": "USD", "state": "approved" }] }));
    assert!(app.call("invoice_matching_due_dates", &json!({ "from": "2026-01-01", "to": "2027-12-31" })).is_err());
    let billed = call(&app, "invoice_matching_billed", json!({ "order": "a 1" }))["result"]["orders"].clone();
    assert_eq!(billed, json!([{ "number": "A-1", "supplier": MAKER, "currency": "USD", "lines": [{ "line": 1, "part_no": "", "text": "Rope", "unit": "PC", "billed": "5", "amount": 2500, "approved": "2" }] }]));
}
