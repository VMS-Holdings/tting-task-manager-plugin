use super::*;
use crate::db;

fn tool(app: &App, name: &str, args: Value, stamp: Option<&Value>) -> Result<Value, String> {
    tools::call(app, &format!("quotes_invoices_{name}"), &args, stamp, false).map(|v| v["result"].clone()).map_err(|e| e.1)
}

fn card(app: &App, name: &str, args: &Value) -> Value {
    tools::card(app, &format!("quotes_invoices_{name}"), args, "ko").unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

/// Allowed on its card.
fn allowed(app: &App, name: &str, args: Value) -> Value {
    let stamp = card(app, name, &args)["stamp"].clone();
    tool(app, name, args, Some(&stamp)).unwrap()
}

#[test]
fn an_assistant_works_from_quote_to_payment() {
    let app = App::test("ko");
    let who = tool(&app, "edit_contact", json!({ "action": "add", "company": "초록지붕" }), None).unwrap()["id"].clone();
    let quote = tool(&app, "edit_document", json!({ "action": "create", "kind": "quote", "contact_id": who, "lines": [{ "name": "로고", "rate": 1200000 }, { "name": "교정", "qty": 2.5, "rate": "4000" }] }), None).unwrap();
    assert_eq!((&quote["total"], &quote["number"]), (&json!("1210000"), &json!("EST-000001")));
    let err = tool(&app, "edit_document", json!({ "action": "create", "kind": "quote", "contact_id": who, "lines": [] }), None).unwrap_err();
    assert!(err.contains("품목을 한 줄 이상"), "{err}");
    let edited = tool(&app, "edit_document", json!({ "action": "edit_draft", "id": quote["id"], "rev": quote["rev"], "note": "고맙습니다" }), None).unwrap();
    assert_eq!((&edited["note"], &edited["total"]), (&json!("고맙습니다"), &json!("1210000")));
    assert!(tool(&app, "edit_document", json!({ "action": "edit_draft", "id": quote["id"], "rev": quote["rev"], "note": "x" }), None).unwrap_err().contains("changed since"));
    tool(&app, "edit_document", json!({ "action": "sent", "ids": [quote["id"]] }), None).unwrap();
    let made = tool(&app, "edit_document", json!({ "action": "from_quote", "id": quote["id"], "terms": "net15" }), None).unwrap();
    assert_eq!((&made["due"], &made["quote"]["id"], &made["total"]), (&json!("2027-01-13"), &quote["id"], &json!("1210000")));
    assert!(tool(&app, "edit_document", json!({ "action": "from_quote", "id": quote["id"] }), None).unwrap_err().contains("already became"));
    let paid = json!({ "action": "add", "payments": [{ "doc_id": made["id"], "amount": "1000000" }] });
    assert!(tools::card(&app, "quotes_invoices_edit_payment", &paid, "ko").unwrap_err().1.contains("draft"));
    tool(&app, "edit_document", json!({ "action": "sent", "ids": [made["id"]] }), None).unwrap();
    let shown = card(&app, "edit_payment", &paid);
    assert_eq!((&shown["rows"][0]["value"], &shown["rows"][1]["value"]), (&json!("1"), &json!("INV-000001 초록지붕  1,000,000원  2026. 12. 29.")));
    // Looking at the card wrote nothing down.
    assert_eq!(get(&app, made["id"].as_i64().unwrap())["paid"], "0");
    let done = tool(&app, "edit_payment", paid.clone(), Some(&shown["stamp"])).unwrap();
    assert_eq!((&done["payments"][0]["balance"], &done["payments"][0]["state"]), (&json!("210000"), &json!("partial")));
    assert!(tool(&app, "edit_payment", paid, Some(&shown["stamp"])).is_err());
    let rows = call(&app, "history", json!({ "doc_id": made["id"] }))["rows"].clone();
    assert!(rows.as_array().unwrap().iter().all(|r| r["ai"] == true));
    let found = tool(&app, "documents", json!({ "kind": "invoice", "state": "unpaid", "query": "초록" }), None).unwrap();
    assert_eq!((&found["count"], &found["rows"][0]["balance"]), (&json!(1), &json!("210000")));
    assert_eq!(tool(&app, "unpaid", json!({}), None).unwrap()["sum"]["total"], "210000");
}

#[test]
fn does_only_what_the_card_showed() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    let id = invoice(&app, who, "2026-12-01", "2026-12-20", "700");
    let rev = get(&app, id)["rev"].clone();
    let edit = json!({ "action": "edit_sent", "id": id, "rev": rev, "lines": [{ "name": "work", "rate": "900" }] });
    assert!(tool(&app, "edit_document", edit.clone(), None).unwrap_err().contains("approval"));
    let shown = card(&app, "edit_document", &edit);
    assert_eq!((&shown["rows"][1]["value"], &shown["rows"][2]["value"], &shown["rows"][3]["value"]), (&json!("700원"), &json!("900원"), &json!("품목")));
    pay(&app, id, "2026-12-29", "100");
    assert!(tool(&app, "edit_document", edit.clone(), Some(&shown["stamp"])).unwrap_err().contains("not what the user approved"));
    assert_eq!(get(&app, id)["total"], "700");
    allowed(&app, "edit_document", edit);
    assert_eq!(get(&app, id)["balance"], "800");

    let off = json!({ "action": "write_off", "id": id, "reason": "폐업" });
    assert_eq!(card(&app, "edit_document", &off)["rows"][2]["value"], "800원");
    allowed(&app, "edit_document", off);
    assert_eq!(get(&app, id)["state"], "paid");
    allowed(&app, "edit_document", json!({ "action": "undo_write_off", "id": id }));
    assert!(tools::card(&app, "quotes_invoices_edit_document", &json!({ "action": "void", "id": id, "reason": "x" }), "ko").unwrap_err().1.contains("입금 기록이 1건"));

    let gone = json!({ "action": "delete", "ids": [id] });
    assert!(tools::card(&app, "quotes_invoices_edit_document", &gone, "ko").unwrap_err().1.contains("입금 기록이 있어"));
    let payment = get(&app, id)["payments"][0]["id"].clone();
    allowed(&app, "edit_payment", json!({ "action": "delete", "ids": [payment] }));
    allowed(&app, "edit_document", gone);
    assert_eq!(list(&app, "invoice", "all").len(), 0);

    let bank = json!({ "action": "update", "me": { "bank": "나은행 1", "name": "나" } });
    let shown = card(&app, "edit_settings", &bank);
    assert_eq!((&shown["rows"][0]["value"], &shown["rows"][1]["value"]), (&json!("비어 있음"), &json!("나은행 1")));
    allowed(&app, "edit_settings", bank);
    assert_eq!(call(&app, "boot", json!({}))["settings"]["me"]["bank"], "나은행 1");
    tool(&app, "sample", json!({ "action": "load" }), None).unwrap();
    assert!(tool(&app, "sample", json!({ "action": "clear" }), None).is_err());
    assert_eq!(card(&app, "sample", &json!({ "action": "clear" }))["rows"][0]["value"], "14");
    allowed(&app, "sample", json!({ "action": "clear" }));
}

#[test]
fn every_tool_is_declared_as_the_app_takes_it() {
    let app = App::test("ko");
    let all = tools::list(false);
    assert_eq!(all.len(), 21);
    let actions = |t: &Value| t["inputSchema"]["properties"]["action"]["enum"].as_array().cloned().unwrap_or_default();
    for t in &all {
        let name = s(t, "name");
        assert!(name.len() <= 64 && !name.contains("__") && !s(t, "description").is_empty() && t["inputSchema"]["type"] == "object", "{name}");
        if let Some(asks) = t["ask"].as_array() {
            assert!(asks.iter().all(|a| actions(t).contains(a)), "{name}");
        }
        for a in actions(t) {
            assert!(s(t, "description").contains(&format!("`{}`", a.as_str().unwrap())), "{name}: {a}");
        }
        // Every one of them is wired: a call without arguments fails with a reason or works, but is known.
        let out = tools::call(&app, &name, &json!({}), None, false);
        assert!(out.is_ok_and(|v| v["summary"].is_string()) || !tools::call(&app, &name, &json!({}), None, false).unwrap_err().1.contains("unknown"), "{name}");
    }
    let file = tools::call(&app, "quotes_invoices_make_file", &json!({ "format": "csv", "what": "quote" }), None, false).unwrap();
    assert!(file["files"][0].as_str().unwrap().starts_with("out/"));
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = App::test("ko");
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    let out = tools::list(true);
    assert_eq!(out.len(), 19);
    assert!(!out.iter().any(|t| ["quotes_invoices_edit_payment", "quotes_invoices_edit_settings"].contains(&t["name"].as_str().unwrap())), "only cards");
    assert!(out.iter().all(|t| t["ask"].is_null() && !s(t, "description").contains("card")), "{out:?}");
    assert_eq!(server.call("quotes_invoices_sample", &json!({ "action": "load" }))["isError"], Value::Null);
    let id = call(&app, "docs.list", json!({ "kind": "invoice", "filter": "sent" }))["rows"][0]["id"].clone();
    let rev = get(&app, id.as_i64().unwrap())["rev"].clone();
    for (name, args) in [("sample", json!({ "action": "clear" })), ("edit_document", json!({ "action": "delete", "ids": [id] })), ("edit_payment", json!({ "action": "delete", "ids": [1] })), ("edit_document", json!({ "action": "edit_sent", "id": id, "rev": rev, "note": "x" })), ("nothing", json!({}))] {
        assert_eq!(server.call(&format!("quotes_invoices_{name}"), &args)["isError"], true, "{name}");
    }
    let made = server.call("quotes_invoices_make_file", &json!({ "format": "csv", "what": "invoice" }));
    assert!(made["content"][1]["text"].as_str().unwrap().contains("/out/"), "{made}");
}

#[test]
fn gives_other_plugins_a_tool_of_each_and_no_older_call() {
    let app = App::test("ko");
    let id = invoice(&app, contact(&app, "가나상사"), "2026-11-01", "2026-12-31", "5000");
    pay(&app, id, "2026-12-22", "1000");
    let given = app.handle("activate", &json!({ "host": { "data_dir": app.env().data, "db_path": app.env().db, "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    for (name, args) in [("quotes_invoices_money_due", json!({})), ("quotes_invoices_money_received", json!({ "month": "2026-12" }))] {
        assert!(tools::GIVES.contains(&name) && given["methods"].as_array().unwrap().contains(&json!(name)), "{name}");
        let t = given["tools"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(t["annotations"]["readOnlyHint"], true, "{name}");
        let found = call(&app, name, args);
        assert_eq!(found["result"]["rows"].as_array().unwrap().len(), 1, "{name}");
        assert!(found["summary"].as_str().unwrap().starts_with("1 "), "{name}");
    }
    assert_eq!(fails(&app, "quotes_invoices_money_received", json!({ "month": "2026-13" })), "`month` must be YYYY-MM");
    assert_eq!(fails(&app, "quotes_invoices_money_received", json!({})), "`quotes_invoices_money_received` needs `month`");
    for old in ["share.due", "share.received"] {
        assert_eq!(app.call(old, &json!({ "month": "2026-12" })).unwrap_err().0, NOT_FOUND);
    }
}

fn strings(rows: &Value) -> Vec<&str> {
    rows.as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect()
}

#[test]
fn every_part_of_the_screen_and_the_storage_is_declared() {
    let (told, list) = (tools::contract(), tools::list(false));
    let covered: Vec<&str> = list.iter().flat_map(|t| strings(&t["covers"])).collect();
    for m in METHODS {
        assert!(covered.contains(&m) != told["left_out"][m].is_string(), "{m} is either covered or left out");
    }
    assert!(covered.iter().copied().chain(told["left_out"].as_object().unwrap().keys().map(String::as_str)).all(|m| METHODS.contains(&m)));
    assert_eq!(
        strings(&told["asks"]),
        ["bank.save", "contact.delete", "doc.delete", "doc.save_sent", "doc.unwriteoff", "doc.void", "doc.writeoff", "file.remove", "item.delete", "note.delete", "payment.delete", "payment.save",
            "sample.clear", "settings.save", "tax.delete"]
    );
    let app = App::test("ko");
    let tables = db::all(&app.db().unwrap(), "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name", [], |r| r.get::<_, String>(0)).unwrap();
    let mut named: Vec<&String> = told["data"].as_object().unwrap().keys().collect();
    named.sort();
    assert_eq!(named, tables.iter().collect::<Vec<_>>());
}

/// Every action that showed a card before still does, whatever tool it is in.
#[test]
fn asks_for_all_it_asked_for_before() {
    let asks: Vec<(String, Vec<String>)> = tools::list(false).iter().filter(|t| !t["ask"].is_null()).map(|t| (s(t, "name").replace("quotes_invoices_", ""), strings(&t["ask"]).into_iter().map(String::from).collect())).collect();
    let of = |name: &str, acts: &[&str]| (name.to_string(), acts.iter().map(|a| a.to_string()).collect::<Vec<_>>());
    assert_eq!(asks, [
        of("edit_document", &["edit_sent", "void", "undo_void", "write_off", "undo_write_off", "remove_files", "delete"]),
        of("edit_contact", &["delete"]),
        of("edit_item", &["delete"]),
        of("edit_tax", &["delete"]),
        of("edit_payment", &["add", "update", "delete"]),
        of("edit_note", &["delete"]),
        of("edit_settings", &["update"]),
        of("sample", &["clear"]),
    ]);
}

#[test]
fn drops_nothing_it_was_given_without_a_word() {
    let app = App::test("ko");
    let who = contact(&app, "A");
    let quote = tool(&app, "edit_document", json!({ "action": "create", "kind": "quote", "contact_id": who, "lines": [{ "name": "일", "rate": 5 }] }), None).unwrap();
    let (id, rev) = (&quote["id"], &quote["rev"]);
    let sent = invoice(&app, who, "2026-12-01", "2026-12-20", "700");
    let new = |line: Value| json!({ "action": "create", "kind": "quote", "contact_id": who, "lines": [line] });
    for (name, args, says) in [
        ("documents", json!({ "state": "late" }), "`state` must be one of: all, draft"),
        ("documents", json!({ "stat": "sent" }), "does not take `stat`"),
        ("documents", json!({ "id": id, "kind": "quote" }), "`id` does not go together with `kind`"),
        ("documents", json!({ "from": "어제" }), "`from` must be a day"),
        ("documents", json!({ "from": "2026-12-02", "to": "2026-12-01" }), "or later"),
        ("contacts", json!({ "currency": "USD" }), "give `id` too"),
        ("items", json!({ "contact_id": who }), "goes with `charged_for`"),
        ("payments", json!({ "doc_id": "1" }), "`doc_id` must be a whole number"),
        ("notes", json!({}), "Give `doc_id` or `contact_id`"),
        ("taxes", json!({ "query": "부" }), "takes nothing, not `query`"),
        ("unpaid", json!({ "as_of": "2027-01-01" }), "today, 2026-12-29, or earlier"),
        ("unpaid", json!({ "span": 7 }), "`span` must be one of: 15, 30"),
        ("unpaid", json!({ "currency": "USD" }), "There is: KRW"),
        ("statement", json!({ "contact_id": who, "from": "2026-12-01", "to": "2026-12-31", "currency": "USD" }), "There is: KRW"),
        ("write_message", json!({ "use": "invoice", "id": id }), "is a quote: use `quote`"),
        ("write_message", json!({ "use": "statement", "id": id }), "Give `statement`"),
        ("make_file", json!({ "format": "pdf", "ids": [id], "what": "quote" }), "does not take `what`"),
        ("make_file", json!({ "format": "csv", "what": "payment", "state": "paid" }), "does not take `state`"),
        ("make_file", json!({ "format": "csv" }), "need `what`"),
        ("edit_document", new(json!({ "name": "일", "price": 5 })), "`lines[0]` does not take `price`"),
        ("edit_document", new(json!({ "name": "일", "rate": true })), "`lines[0].rate` must be text or a number"),
        ("edit_document", new(json!({ "header": true, "name": "일", "rate": 5 })), "holds only a `name`"),
        ("edit_document", json!({ "action": "edit_draft", "id": id, "rev": "1", "note": "x" }), "`rev` must be a whole number"),
        ("edit_document", json!({ "action": "edit_draft", "id": id, "rev": rev }), "Nothing to save"),
        ("edit_document", json!({ "action": "edit_draft", "id": id, "rev": rev, "terms": "net15" }), "A quote has no `terms`"),
        ("edit_document", json!({ "action": "from_quote", "id": id, "terms": "net15", "due": "2027-02-01" }), "different days"),
        ("edit_document", json!({ "action": "sent", "ids": [id], "date": "2026-12-29" }), "`sent` does not take `date`"),
        ("edit_document", json!({ "action": "sent", "ids": [] }), "`ids` must hold 1 to 100"),
        ("edit_document", json!({ "action": "expected", "ids": [sent], "date": "2027-01-05", "quiet": "false" }), "`quiet` must be true or false"),
        ("edit_document", json!({ "action": "expected", "ids": [sent], "date": "", "note": "x" }), "Leave out `note`"),
        ("edit_contact", json!({ "action": "add", "company": "B", "mail": "b@example.com" }), "`add` does not take `mail`"),
        ("edit_contact", json!({ "action": "add", "company": "B", "emails": ["b@example.com", 5] }), "`emails[1]` must be text"),
        ("edit_contact", json!({ "action": "hide", "ids": [99] }), "No customer 99"),
        ("edit_note", json!({ "action": "add", "text": "x" }), "one of them"),
        ("edit_payment", json!({ "action": "add", "payments": [{ "doc_id": sent, "amount": 5, "currency": "KRW" }] }), "`payments[0]` does not take `currency`"),
        ("edit_payment", json!({ "action": "update", "id": 1 }), "`update` needs `rev`"),
        ("edit_settings", json!({ "action": "update", "me": { "bnak": "1" } }), "`me` does not take `bnak`"),
        ("edit_settings", json!({ "action": "update", "notify": "false" }), "`notify` must be true or false"),
        ("edit_settings", json!({ "action": "update", "methods": ["가".repeat(41)] }), "1 to 40 characters"),
        ("sample", json!({ "action": "load", "lang": "ko" }), "takes nothing, not `lang`"),
    ] {
        let said = tool(&app, name, args.clone(), None).unwrap_err();
        assert!(said.contains(says), "{name} {args}: {said}");
    }
    assert_eq!(get(&app, id.as_i64().unwrap())["rev"], *rev);
}

#[test]
fn reads_each_kind_of_thing_and_changes_it() {
    let app = App::test("ko");
    let done = |name: &str, args: Value| tool(&app, name, args.clone(), None).unwrap_or_else(|e| panic!("{name} {args}: {e}"));
    let who = done("edit_contact", json!({ "action": "add", "company": "초록지붕", "emails": ["a@example.com"] }))["id"].clone();
    let row = done("contacts", json!({ "query": "초록" }))["rows"][0].clone();
    done("edit_contact", json!({ "action": "update", "id": who, "rev": row["rev"], "phone": "010" }));
    done("edit_contact", json!({ "action": "hide", "ids": [who] }));
    let page = done("contacts", json!({ "id": who }));
    assert_eq!((&page["phone"], &page["emails"][0], &page["hidden"]), (&json!("010"), &json!("a@example.com"), &json!(true)));
    done("edit_contact", json!({ "action": "show", "ids": [who] }));

    let tax = done("taxes", json!({}))["rows"][0].clone();
    let item = done("edit_item", json!({ "action": "add", "name": "로고", "rate": 1000, "tax_id": tax["id"] }))["id"].clone();
    let quote = done("edit_document", json!({ "action": "create", "kind": "quote", "contact_id": who, "lines": [{ "header": true, "name": "1부" }, { "item_id": item }, { "item_id": item, "tax_id": null }] }));
    assert_eq!((&quote["total"], &quote["lines"][2]["tax"]), (&json!("2100"), &Value::Null));
    let rev = done("items", json!({ "query": "로고" }))["rows"][0]["rev"].clone();
    done("edit_item", json!({ "action": "update", "id": item, "rev": rev, "tax_id": null }));
    assert_eq!(done("items", json!({}))["rows"][0]["tax_id"], Value::Null);
    assert_eq!(done("items", json!({ "charged_for": "로고", "contact_id": who }))["rows"][0]["rate"], "1000");
    allowed(&app, "edit_item", json!({ "action": "delete", "ids": [item] }));
    assert_eq!(done("items", json!({}))["count"], 0);
    let other = done("edit_tax", json!({ "action": "add", "name": "지방세", "rate": 1 }))["id"].clone();
    done("edit_tax", json!({ "action": "add", "name": "둘", "parts": [tax["id"], other] }));
    assert_eq!(done("taxes", json!({}))["rows"][2]["rate"], "11");
    allowed(&app, "edit_tax", json!({ "action": "delete", "ids": [other] }));
    assert_eq!(done("taxes", json!({}))["rows"].as_array().unwrap().len(), 1, "with the group it was in");

    let id = quote["id"].clone();
    let sent = done("edit_document", json!({ "action": "sent", "ids": [id] }));
    assert_eq!(done("documents", json!({ "id": id }))["state"], "sent");
    done("edit_document", json!({ "action": "undo", "key": sent["undo"] }));
    assert_eq!(done("documents", json!({ "id": id }))["state"], "draft");
    assert!(tool(&app, "edit_document", json!({ "action": "undo", "key": sent["undo"] }), None).is_err());

    let bill = invoice(&app, who.as_i64().unwrap(), "2026-12-01", "2026-12-20", "700");
    let paid = allowed(&app, "edit_payment", json!({ "action": "add", "payments": [{ "doc_id": bill, "amount": 300, "fee": "10" }] }))["payments"][0]["id"].clone();
    let one = done("payments", json!({ "doc_id": bill }))["rows"][0].clone();
    assert_eq!((&one["fee"], &one["method"]), (&json!("10"), &json!("transfer")));
    let change = json!({ "action": "update", "id": paid, "rev": one["rev"], "amount": "400" });
    assert_eq!(card(&app, "edit_payment", &change)["title"], "입금 기록을 고쳐요");
    allowed(&app, "edit_payment", change);
    assert_eq!(done("documents", json!({ "kind": "invoice", "state": "unpaid" }))["rows"][0]["balance"], "300");
    let all = done("documents", json!({}));
    assert_eq!((&all["count"], &all["more"], &all["rows"][0]["kind"]), (&json!(2), &json!(0), &json!("quote")));
    assert_eq!(done("documents", json!({ "skip": 1 }))["rows"][0]["kind"], "invoice");

    let note = done("edit_note", json!({ "action": "add", "doc_id": bill, "text": "전화함" }))["id"].clone();
    let rows = done("notes", json!({ "doc_id": bill }))["rows"].clone();
    assert_eq!((&rows[0]["id"], &rows[0]["text"], &rows[0]["note"], &rows[0]["by_assistant"]), (&note, &json!("전화함"), &json!(true), &json!(true)));
    assert!(rows[1]["text"].as_str().unwrap().contains("400원"), "{rows}");
    allowed(&app, "edit_note", json!({ "action": "delete", "ids": [note] }));

    call(&app, "file.add", json!({ "doc_id": bill, "name": "계약.txt", "b64": "YQ==" }));
    let file = done("documents", json!({ "id": bill }))["files"][0].clone();
    assert_eq!(done("make_file", json!({ "format": "attached", "file_id": file["id"] }))["names"][0], "계약.txt");
    allowed(&app, "edit_document", json!({ "action": "remove_files", "ids": [file["id"]] }));
    assert_eq!(done("documents", json!({ "id": bill }))["files"], json!([]));

    allowed(&app, "edit_settings", json!({ "action": "update", "methods": ["간편 송금"], "mail": "outlook" }));
    let set = done("settings", json!({}));
    assert_eq!((&set["methods"][0], &set["mail"], &set["me"]["logo"], &set["sample"]), (&json!("간편 송금"), &json!("outlook"), &json!(false), &json!(false)));
    call(&app, "draft.keep", json!({ "kind": "quote", "doc": { "note": "쓰는 중" } }));
    let unfinished = done("documents", json!({ "unfinished": true }));
    assert_eq!((&unfinished["quote"]["note"], &unfinished["invoice"]), (&json!("쓰는 중"), &Value::Null));
}

#[test]
fn sums_up_for_the_widgets_as_the_screens_do() {
    let app = App::test("ko");
    assert_eq!(call(&app, "glance", json!({}))["empty"], true);
    call(&app, "sample.load", json!({}));
    let who = contact(&app, "Overseas");
    let doc = json!({ "kind": "invoice", "number": "U1", "date": "2026-12-01", "due": "2026-12-20", "contact_id": who, "currency": "USD", "lines": [line("work", "1", "99.5")] });
    let id = save(&app, &doc)["id"].clone();
    call(&app, "doc.mark", json!({ "ids": [id], "to": "sent" }));
    let g = call(&app, "glance", json!({}));
    assert_eq!((g["empty"].clone(), g["money"].as_array().unwrap().len()), (json!(false), 2));
    let strip = call(&app, "docs.list", json!({ "kind": "invoice" }))["strip"].clone();
    assert_eq!(g["money"][0], strip);
    assert_eq!((&g["money"][1]["currency"], &g["money"][1]["overdue"]), (&json!("USD"), &json!("99.50")));
    assert_eq!(g["care"], call(&app, "care.list", json!({}))["rows"]);
    let late: Vec<&Value> = g["care"].as_array().unwrap().iter().map(|c| &c["doc_id"]).collect();
    assert!(!g["soon"].as_array().unwrap().is_empty() && g["soon"].as_array().unwrap().iter().all(|r| !late.contains(&&r["id"])));
}
