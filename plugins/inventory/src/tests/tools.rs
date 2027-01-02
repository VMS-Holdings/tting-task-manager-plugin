use super::*;
use crate::mcp::Server;
use crate::tools;

fn ask(app: &App, name: &str, args: Value) -> Value {
    tools::call(app, name, &args, None, false).unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

fn refuse(app: &App, name: &str, args: Value, stamp: Option<&Value>) -> String {
    tools::call(app, name, &args, stamp, false).unwrap_err().1
}

#[test]
fn records_by_sku_and_says_what_is_left() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    let found = ask(&app, "inventory_find", json!({ "text": "고무장갑 m" }));
    assert_eq!((&found["result"]["item"]["stock"], found["result"]["log"].as_array().unwrap().len()), (&json!(6), 1));
    assert_eq!(ask(&app, "inventory_find", json!({ "status": "low" }))["result"]["total"], 5);
    let done = ask(&app, "inventory_record", json!({ "action": "in", "lines": [{ "item": "HG-1001", "quantity": 24 }], "partner": "새봄유통", "at": clock::before(clock::day(clock::now()), 1).to_string() }));
    assert_eq!((&done["result"]["lines"][0]["before"], &done["result"]["lines"][0]["after"]), (&json!(12), &json!(36)));
    let id = done["result"]["id"].clone();
    let shown = ask(&app, "inventory_history", json!({ "id": id }));
    assert!(shown["result"]["at"].as_str().unwrap().ends_with("12:00"));
    assert!(refuse(&app, "inventory_record", json!({ "action": "in", "lines": [{ "item": "HG-1001", "quantity": 1 }], "partner": "골목상점" }), None).contains("No supplier"));
    let said = refuse(&app, "inventory_record", json!({ "action": "out", "lines": [{ "item": "HG-1005", "quantity": 1 }] }), None);
    assert!(said.contains("_over") && said.contains("Nothing was done"), "{said}");
    let draft = ask(&app, "inventory_edit_drafts", json!({ "action": "save", "kind": "out", "lines": [{ "item": "HG-1005", "quantity": 1 }] }));
    assert_eq!(draft["result"]["rev"], 1);
    assert!(refuse(&app, "inventory_edit_drafts", json!({ "action": "finish", "ids": [draft["result"]["id"]] }), None).contains("_over"));
}

#[test]
fn does_only_what_the_card_showed() {
    let app = App::test("ko");
    let id = call(&app, "item.save", json!({ "name": "컵", "sku": "C-1", "initial": 5 }))["id"].as_i64().unwrap();
    let args = json!({ "action": "out_over", "lines": [{ "item": id, "quantity": 7 }] });
    assert!(refuse(&app, "inventory_record", args.clone(), None).contains("approval"));
    let card = tools::card(&app, "inventory_record", &args, "ko").unwrap();
    assert_eq!((&card["title"], &card["rows"][0]["value"]), (&json!("재고보다 많이 출고하기"), &json!("컵 (C-1) 5 → -2")));
    assert_eq!(stock(&app, id), 5);
    let tx = record(&app, "in", id, json!(1));
    assert!(refuse(&app, "inventory_record", args.clone(), Some(&card["stamp"])).contains("no longer"));
    let card = tools::card(&app, "inventory_record", &args, "en").unwrap();
    tools::call(&app, "inventory_record", &args, Some(&card["stamp"]), false).unwrap();
    assert_eq!(stock(&app, id), -1);
    let args = json!({ "action": "edit", "id": tx, "lines": [{ "item": id, "quantity": 4 }], "memo": "고침" });
    let card = tools::card(&app, "inventory_record", &args, "ko").unwrap();
    assert_eq!(card["rows"][2]["value"], "컵 (C-1) -1 → 2");
    let done = tools::call(&app, "inventory_record", &args, Some(&card["stamp"]), false).unwrap();
    assert_eq!((stock(&app, id), done["result"]["id"].clone()), (json!(2), json!(tx)));
    for args in [json!({ "action": "revert", "id": tx, "version": 1 }), json!({ "action": "delete", "id": tx })] {
        let card = tools::card(&app, "inventory_record", &args, "ko").unwrap();
        tools::call(&app, "inventory_record", &args, Some(&card["stamp"]), false).unwrap();
    }
    assert_eq!(stock(&app, id), -2);
}

#[test]
fn shows_a_card_for_all_that_needs_one() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    let s = call(&app, "state", json!({}));
    let draft = call(&app, "drafts.list", json!({ "kind": "out" }))["drafts"][0]["id"].clone();
    let tx = record(&app, "in", s["items"][11]["id"].as_i64().unwrap(), json!(1));
    let args = |tool: &str, action: &str| match (tool, action) {
        ("inventory_record", "out_over") => json!({ "lines": [{ "item": "HG-1005", "quantity": 9 }] }),
        ("inventory_edit_drafts", _) => json!({ "ids": [draft] }),
        ("inventory_record", "revert") => json!({ "id": call(&app, "tx.list", json!({ "filter": { "changed": ["edited"] } }))["rows"][0]["id"], "version": 1 }),
        ("inventory_record", "edit") => json!({ "id": tx, "memo": "고침" }),
        ("inventory_record", _) => json!({ "id": tx }),
        ("inventory_edit_items", "edit_many") => json!({ "items": ["HG-1001", "HG-1002"], "set": { "safety": 3, "attributes": { "브랜드": "새것" } } }),
        ("inventory_edit_items", _) => json!({ "items": ["HG-1001"] }),
        ("inventory_edit_attributes", _) => json!({ "id": s["attrs"][0]["id"] }),
        ("inventory_edit_partners", _) => json!({ "ids": [s["partners"][0]["id"]] }),
        _ => json!({}),
    };
    let mut n = 0;
    for t in tools::list(false) {
        let tool = t["name"].as_str().unwrap();
        for action in t["ask"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            let args = with(args(tool, action), json!({ "action": action }));
            let card = tools::card(&app, tool, &args, "ko").unwrap_or_else(|e| panic!("{tool} {action}: {e:?}"));
            assert!(!card["title"].as_str().unwrap().contains("card.") && !card["rows"].as_array().unwrap().is_empty(), "{card}");
            assert_eq!(tools::card(&app, tool, &args, "ja").unwrap()["stamp"], card["stamp"]);
            assert!(refuse(&app, tool, args, None).contains("approval"));
            n += 1;
        }
    }
    assert_eq!(n, 11);
    assert_eq!(call(&app, "state", json!({}))["items"].as_array().unwrap().len(), 12);
}

#[test]
fn sets_up_items_and_exports() {
    let app = App::test("ko");
    let made = ask(&app, "inventory_edit_items", json!({ "action": "add_options", "name": "티셔츠", "options": [{ "attribute": "카테고리", "values": ["빨강", "파랑"] }, { "attribute": "브랜드", "values": ["S", "M", "L"] }], "initial": 1 }));
    assert_eq!(made["result"]["items"].as_array().unwrap().len(), 6);
    let sku = made["result"]["items"][0]["sku"].clone();
    ask(&app, "inventory_edit_items", json!({ "action": "edit", "item": sku, "attributes": { "브랜드": "XL" } }));
    let set = ask(&app, "inventory_edit_safety", json!({ "action": "set", "rows": [{ "item": sku, "safety": 1 }] }));
    assert_eq!(set["result"]["items"][0]["status"], "low");
    assert_eq!(ask(&app, "inventory_low", json!({}))["result"]["low"][0]["gap"], 0);
    assert_eq!(ask(&app, "inventory_suggest_safety", json!({}))["result"]["rows"].as_array().unwrap().len(), 6);
    assert_eq!(ask(&app, "inventory_summary", json!({}))["result"]["total"]["adjust"], 6);
    assert!(refuse(&app, "inventory_edit_items", json!({ "action": "add", "new_items": [{ "name": "a", "sku": sku }] }), None).contains("sku"));
    for action in ["items", "history", "low", "summary", "partners", "drafts"] {
        let out = ask(&app, "inventory_export", json!({ "action": action }));
        assert!(app.env().data.join(out["files"][0].as_str().unwrap()).exists());
    }
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = App::test("en");
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    assert_eq!(tools::list(true).len(), tools::list(false).len());
    for (inside, outside) in tools::list(false).iter().zip(tools::list(true)) {
        assert!(outside["ask"].is_null() && outside["covers"].is_null());
        let acts = outside["inputSchema"]["properties"]["action"]["enum"].as_array().cloned().unwrap_or_default();
        for a in inside["ask"].as_array().into_iter().flatten() {
            assert!(!acts.contains(a), "{a}");
            let said = server.call(inside["name"].as_str().unwrap(), &json!({ "action": a }));
            assert!(said["isError"] == true && said["content"][0]["text"].as_str().unwrap().contains("inside the app"), "{said}");
        }
    }
    item(&app, "Cup", json!(2));
    let said = server.call("inventory_find", &json!({ "text": "cup" }));
    assert_eq!(said["content"][0]["text"], "Cup: 2 in stock.");
    let out = server.call("inventory_export", &json!({ "action": "items" }));
    let result: Value = serde_json::from_str(out["content"][1]["text"].as_str().unwrap()).unwrap();
    assert!(std::path::Path::new(result["path"].as_str().unwrap()).exists());
    assert_eq!(server.call("inventory_nothing", &json!({}))["isError"], true);
}

#[test]
fn reads_and_changes_everything_it_keeps() {
    let app = App::test("en");
    let given = app.handle("activate", &json!({ "host": { "data_dir": app.env().data, "db_path": app.env().db } })).unwrap();
    let covered: Vec<&str> = given["tools"].as_array().unwrap().iter().flat_map(|t| t["covers"].as_array().unwrap()).filter_map(Value::as_str).collect();
    for m in given["methods"].as_array().unwrap().iter().filter_map(Value::as_str).filter(|m| !tools::GIVES.contains(m)) {
        assert!(covered.contains(&m) != given["left_out"][m].is_string(), "{m}");
    }
    let asks: Vec<&str> = given["asks"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert_eq!(asks, ["tx.delete", "tx.revert", "drafts.delete", "items.bulk_set", "import.apply", "items.delete", "attrs.delete", "partners.delete", "sample.clear"]);
    let tables = app.quietly(0, |cx| Ok(crate::db::all(cx.c, "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'", [], |r| r.get::<_, String>(0))?)).unwrap();
    assert!(tables.iter().all(|t| given["data"][t].is_object()) && given["data"].as_object().unwrap().len() == tables.len(), "{tables:?}");
}

#[test]
fn refuses_what_it_cannot_use_down_to_the_last_field() {
    let app = App::test("en");
    let id = item(&app, "Cup", json!(5));
    let no = |tool: &str, args: Value| refuse(&app, tool, args, None);
    for (tool, args, said) in [
        ("inventory_find", json!({ "word": "cup" }), "`inventory_find` does not take `word`"),
        ("inventory_find", json!({ "id": id, "text": "cup" }), "Leave out `text`"),
        ("inventory_find", json!({ "in_stock": "false" }), "`in_stock` must be true or false"),
        ("inventory_find", json!({ "limit": 500 }), "`limit` must be from 1 to 200"),
        ("inventory_history", json!({ "version": 1 }), "`version` goes with the `id`"),
        ("inventory_history", json!({ "kinds": ["inn"] }), "`kinds[0]` must be one of"),
        ("inventory_record", json!({ "action": "in", "lines": [{ "item": id, "quantity": "3" }] }), "`lines[0].quantity` must be a number or null"),
        ("inventory_record", json!({ "action": "in", "lines": [{ "item": id, "quantity": 3, "price": 1 }] }), "`lines[0]` does not take `price`"),
        ("inventory_record", json!({ "action": "in", "lines": [{ "item": id }] }), "`lines[0]` needs `quantity`"),
        ("inventory_record", json!({ "action": "in", "lines": [{ "item": id, "quantity": 3 }], "draft": true }), "`in` does not take `draft`"),
        ("inventory_record", json!({ "action": "adjust", "lines": [{ "item": id, "quantity": 3 }], "partner": 1 }), "`adjust` does not take `partner`"),
        ("inventory_record", json!({ "action": "in", "lines": [] }), "`lines` must hold 1 to 200"),
        ("inventory_record", json!({ "action": "edit", "id": 1 }), "`edit` needs what to change"),
        ("inventory_edit_items", json!({ "action": "add", "new_items": [{ "name": "a", "stock": 3 }] }), "`new_items[0]` does not take `stock`"),
        ("inventory_edit_items", json!({ "action": "add", "new_items": [{ "name": "a", "attributes": { "Brand": true } }] }), "`new_items[0].attributes.Brand` must be text or a number"),
        ("inventory_edit_items", json!({ "action": "edit", "item": id, "same_barcode_ok": true }), "`edit` needs what to change"),
        ("inventory_edit_items", json!({ "action": "edit", "item": id, "buy": -1 }), "`buy` must be 0 or more"),
        ("inventory_edit_items", json!({ "action": "restore", "ids": [id] }), "No deleted item"),
        ("inventory_edit_safety", json!({ "action": "set", "rows": [{ "item": id, "safety": 1 }, { "item": id, "safety": 2 }] }), "names an item twice"),
        ("inventory_edit_attributes", json!({ "action": "order", "ids": [99] }), "No attribute 99"),
        ("inventory_edit_partners", json!({ "action": "restore", "ids": [99] }), "No deleted partner 99"),
        ("inventory_settings", json!({ "action": "set_alarm", "on": true, "times": ["25:00"] }), "no time of the day"),
        ("inventory_settings", json!({ "action": "set_alarm", "on": "true" }), "`on` must be true or false"),
        ("inventory_sample", json!({ "action": "load", "lang": "ko" }), "`load` takes nothing, not `lang`"),
        ("inventory_fix", json!({}), "unknown tool"),
    ] {
        let got = no(tool, args);
        assert!(got.contains(said), "{got}");
    }
    assert_eq!(stock(&app, id), 5);
    ask(&app, "inventory_edit_safety", json!({ "action": "set", "rows": [{ "item": id, "safety": 3 }] }));
    // Null stands for "not set" where a field has such a thing, and for "left out" where it has not.
    ask(&app, "inventory_edit_items", json!({ "action": "edit", "item": id, "sell": 9, "buy": null, "name": null }));
    ask(&app, "inventory_edit_safety", json!({ "action": "set", "rows": [{ "item": id, "safety": null }] }));
    let now = ask(&app, "inventory_find", json!({ "id": id }))["result"]["item"].clone();
    assert_eq!((&now["name"], &now["sell"], &now["safety"]), (&json!("Cup"), &json!(9), &Value::Null));
}

#[test]
fn reaches_what_only_the_screen_did() {
    let app = App::test("en");
    let allowed = |tool: &str, args: Value| {
        let card = tools::card(&app, tool, &args, "en").unwrap();
        (card.clone(), tools::call(&app, tool, &args, Some(&card["stamp"]), false).unwrap())
    };
    let add = |name: &str| call(&app, "files.add", json!({ "name": name, "mime": "text/plain", "b64": "aGk=" }))["id"].clone();
    let (cup, bill, note) = (item(&app, "Cup", json!(5)), add("bill.txt"), add("note.txt"));
    let tx = call(&app, "tx.save", with(sheet("in", cup, json!(2)), json!({ "files": [bill, note] })))["id"].clone();
    let seen = ask(&app, "inventory_history", json!({ "id": tx }))["result"]["files"].clone();
    assert_eq!((&seen[0]["name"], &seen[1]["name"]), (&json!("bill.txt"), &json!("note.txt")));
    let out = ask(&app, "inventory_export", json!({ "action": "file", "id": bill }));
    assert!(app.env().data.join(out["files"][0].as_str().unwrap()).exists());
    let (card, _) = allowed("inventory_record", json!({ "action": "edit", "id": tx, "files": [note] }));
    assert_eq!(card["rows"][1]["value"], "Files: bill.txt, note.txt → note.txt");
    assert_eq!(ask(&app, "inventory_history", json!({ "id": tx }))["result"]["files"].as_array().unwrap().len(), 1);
    assert!(tools::card(&app, "inventory_record", &json!({ "action": "edit", "id": tx, "files": [bill] }), "en").unwrap_err().1.contains("No file of this record"));

    call(&app, "item.save", json!({ "id": cup, "photo": "art:cup" }));
    let made = ask(&app, "inventory_edit_items", json!({ "action": "make_barcodes", "items": [cup] }));
    assert_eq!((&made["result"]["n"], made["result"]["items"][0]["barcode"].as_str().unwrap().len()), (&json!(1), 13));
    ask(&app, "inventory_edit_items", json!({ "action": "edit", "item": cup, "remove_photo": true }));
    assert_eq!(ask(&app, "inventory_find", json!({ "id": cup }))["result"]["item"]["has_photo"], false);
    allowed("inventory_edit_items", json!({ "action": "delete", "items": [cup] }));
    assert_eq!(ask(&app, "inventory_find", json!({}))["result"]["total"], 0);
    assert_eq!(ask(&app, "inventory_find", json!({ "deleted": true }))["result"]["item"]["id"], cup);
    ask(&app, "inventory_edit_items", json!({ "action": "restore", "ids": [cup] }));
    assert_eq!(ask(&app, "inventory_find", json!({ "text": "cup" }))["result"]["item"]["stock"], 7);

    let shop = ask(&app, "inventory_edit_partners", json!({ "action": "add", "name": "Corner shop", "partner_kind": "customer", "phone": "000" }))["result"]["id"].clone();
    ask(&app, "inventory_edit_partners", json!({ "action": "edit", "id": shop, "email": "a@example.com" }));
    let found = ask(&app, "inventory_partners", json!({ "text": "corner a@", "partner_kind": "customer" }))["result"]["partners"][0].clone();
    assert_eq!((&found["phone"], &found["email"]), (&json!("000"), &json!("a@example.com")));
    allowed("inventory_edit_partners", json!({ "action": "delete", "ids": [shop] }));
    assert_eq!(ask(&app, "inventory_partners", json!({}))["result"]["partners"], json!([]));
    assert_eq!(ask(&app, "inventory_partners", json!({ "deleted": true }))["result"]["partners"][0]["id"], shop);
    ask(&app, "inventory_settings", json!({ "action": "set_alarm", "on": true, "times": ["17:00", "9:05"] }));
    assert_eq!(ask(&app, "inventory_low", json!({}))["result"]["alarm"], json!({ "on": true, "times": ["09:05", "17:00"] }));
    assert_eq!(ask(&app, "inventory_attributes", json!({}))["result"]["attributes"][0]["name"], "Category");
}

#[test]
fn a_draft_of_a_count_remembers_what_it_was_counted_against() {
    let app = App::test("en");
    let id = item(&app, "Cup", json!(5));
    let draft = ask(&app, "inventory_edit_drafts", json!({ "action": "save", "kind": "adjust", "lines": [{ "item": id, "quantity": 4 }] }))["result"]["id"].clone();
    assert!(refuse(&app, "inventory_edit_drafts", json!({ "action": "save", "id": draft, "kind": "in" }), None).contains("cannot be changed"));
    record(&app, "in", id, json!(3));
    assert!(refuse(&app, "inventory_edit_drafts", json!({ "action": "finish", "ids": [draft] }), None).contains("stock changed"));
    ask(&app, "inventory_edit_drafts", json!({ "action": "save", "id": draft, "lines": [{ "item": id, "quantity": 4 }] }));
    // The screen had the draft open since before that.
    let mine = with(sheet("adjust", id, json!(9)), json!({ "draft": draft, "draft_rev": 1 }));
    assert_eq!(call(&app, "tx.save", mine), json!({ "conflict": "changed" }));
    ask(&app, "inventory_edit_drafts", json!({ "action": "finish", "ids": [draft] }));
    assert_eq!((stock(&app, id), ask(&app, "inventory_drafts", json!({}))["result"]["drafts"].clone()), (json!(4), json!([])));
}

#[test]
fn does_not_write_over_what_changed_in_an_open_window() {
    let app = App::test("en");
    let a = call(&app, "state", json!({}))["attrs"][0].clone();
    ask(&app, "inventory_edit_attributes", json!({ "action": "rename", "id": a["id"], "name": "Group" }));
    let mine = json!({ "id": a["id"], "name": "Type", "seen": a["name"] });
    assert_eq!(call(&app, "attrs.save", mine.clone()), json!({ "conflict": "changed" }));
    call(&app, "attrs.save", with(mine, json!({ "force": true })));
    assert_eq!(call(&app, "state", json!({}))["attrs"][0]["name"], "Type");
    let seen = call(&app, "state", json!({}))["alarm"].clone();
    ask(&app, "inventory_settings", json!({ "action": "set_alarm", "on": false }));
    let mine = json!({ "on": true, "times": ["10:00"], "seen": seen });
    assert_eq!(call(&app, "alarm.save", mine.clone()), json!({ "conflict": "changed" }));
    assert_eq!(call(&app, "alarm.save", with(mine, json!({ "force": true })))["times"], json!(["10:00"]));
}
