//! What an assistant can do: the tools of each kind of thing, their cards, and that nothing is missing from them.
use crate::app::{App, METHODS};
use crate::fields::*;
use crate::mcp::Server;
use crate::tests::{call, job, put, state};
use crate::{db, tools};
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn tool(app: &App, name: &str, args: Value) -> Value {
    tools::call(app, name, &args, None, false).unwrap_or_else(|e| panic!("{name} {args}: {e:?}"))["result"].clone()
}
fn refused(app: &App, name: &str, args: Value) -> String {
    tools::call(app, name, &args, None, false).unwrap_err().1
}
fn len(v: &Value) -> usize {
    v.as_array().unwrap().len()
}

#[test]
fn adds_once() {
    let app = App::test("ko");
    let mother = json!({ "action": "add", "records": [{ "relation": "parent", "birth_year": 1959 }] });
    let who = tool(&app, EDIT_FAMILY, mother.clone())["added"][0]["id"].clone();
    let care = json!({ "action": "add", "records": [{ "category": "medical", "amount": 500_000, "person": who }] });
    assert_eq!(tool(&app, EDIT_SPENDING, care.clone())["added"][0]["record"], 0);
    let company = json!({ "action": "add", "records": [{ "kind": "side", "month": 3, "gross": 100_000 }, { "kind": "job", "name": "가나상사", "pay": 40_000_000 }] });
    let out = tool(&app, EDIT_INCOME, company.clone());
    assert_eq!((len(&out["added"]), &out["estimate"]["before"]["kind"], &out["estimate"]["after"]["kind"]), (2, &json!("no_income"), &json!("tax_only")));
    assert_eq!(state(&app)["spends"][0]["person"], state(&app)["family"][0]["id"]);
    for (name, args, n) in [(EDIT_FAMILY, mother, 1), (EDIT_SPENDING, care, 1), (EDIT_INCOME, company, 2)] {
        let again = tool(&app, name, args);
        assert_eq!((len(&again["added"]), len(&again["already_there"])), (0, n), "{name}");
    }
    tool(&app, EDIT_INCOME, json!({ "action": "add", "allow_duplicate": true, "records": [{ "kind": "job", "name": "가나상사", "pay": 40_000_000 }] }));
    assert_eq!(len(&state(&app)["jobs"]), 2);
}

#[test]
fn says_what_is_wrong_and_does_all_or_nothing() {
    let app = App::test("ko");
    for (name, args, says) in [
        (EDIT_SPENDING, json!({ "action": "add", "records": [{ "category": "rent", "amount": 1 }, { "category": "food", "amount": 0 }] }), "records[1] `amount` must be a whole number of won, 1 or more"),
        (EDIT_SPENDING, json!({ "action": "add", "records": [{ "category": "food", "amount": 1 }] }), "card_credit"),
        (EDIT_SPENDING, json!({ "action": "add", "records": [{ "category": "rent", "amount": 1, "month": 3 }] }), "`month` is not a field of `spend`"),
        (EDIT_SPENDING, json!({ "action": "add", "records": [{ "category": "medical", "amount": 1, "person": "mom" }] }), "from tax_refund_family"),
        (EDIT_INCOME, json!({ "action": "add", "records": [{ "kind": "job", "name": "가".repeat(41), "pay": 1 }] }), "at most 40"),
        (EDIT_INCOME, json!({ "action": "add", "records": [{ "kind": "spend", "category": "rent", "amount": 1 }] }), "`kind` must be one of: job, side"),
        (EDIT_FAMILY, json!({ "action": "add", "records": [{ "relation": "parent" }] }), "`birth_year` is needed"),
        (EDIT_INCOME, json!({ "action": "fly" }), "must be one of: add"),
        (EDIT_INCOME, json!({ "action": "add" }), "needs `records`"),
        (EDIT_ANSWERS, json!({ "action": "set", "answers": { "no_home": "maybe" } }), "yes, no, unknown"),
        (EDIT_NOTE, json!({ "action": "append", "text": 3 }), "must be a text"),
        (SETTINGS, json!({ "action": "hide_amounts", "on": "yes" }), "true or false"),
        (SAMPLE, json!({ "action": "load", "on": true }), "takes nothing else"),
        (FAMILY, json!({ "text": "x" }), "takes nothing"),
        (SPENDINGS, json!({ "kind": "x" }), "does not take `kind`"),
        (SPENDINGS, json!({ "category": "food" }), "cannot be `food`"),
        ("tax_refund_edit", json!({ "action": "add" }), "unknown tool"),
    ] {
        let said = refused(&app, name, args.clone());
        assert!(said.contains(says), "{name} {args}: {said}");
    }
    assert_eq!(state(&app)["empty"], true);
    let id = put(&app, "job", job())["id"].clone();
    let said = refused(&app, EDIT_INCOME, json!({ "action": "update", "changes": [{ "id": id, "set": { "pay": 5 } }, { "id": 99, "set": {} }] }));
    assert!(said.contains("no record 99"), "{said}");
    assert!(refused(&app, EDIT_INCOME, json!({ "action": "update", "changes": [{ "id": id, "v": 7, "set": { "pay": 5 } }] })).contains("changed since you read it"));
    assert_eq!(state(&app)["jobs"][0]["pay"], 40_000_000);
    let out = tool(&app, EDIT_INCOME, json!({ "action": "update", "changes": [{ "id": id, "v": 1, "set": { "pay": 5, "sme": "youth" }, "docs": { "sme": true } }] }));
    assert_eq!((&out["changed"][0]["before"]["pay"], &out["changed"][0]["after"]["pay"], &out["changed"][0]["after"]["docs"]), (&json!(40_000_000), &json!(5), &json!(["sme"])));
}

#[test]
fn a_tool_changes_only_its_own_kind() {
    let app = App::test("ko");
    let ids = [
        (EDIT_INCOME, put(&app, "job", job())["id"].clone()),
        (EDIT_INCOME, put(&app, "side", json!({ "month": 1, "gross": 10 }))["id"].clone()),
        (EDIT_FAMILY, put(&app, "family", json!({ "relation": "spouse" }))["id"].clone()),
        (EDIT_SPENDING, put(&app, "spend", json!({ "category": "rent", "amount": 10 }))["id"].clone()),
        (EDIT_TODO, put(&app, "todo", json!({ "text": "IRP" }))["id"].clone()),
    ];
    for (own, id) in &ids {
        for name in [EDIT_INCOME, EDIT_FAMILY, EDIT_SPENDING, EDIT_TODO].iter().filter(|n| *n != own) {
            let change = if *name == EDIT_TODO { json!({ "action": "update", "todos": [{ "id": id, "done": true }] }) } else { json!({ "action": "update", "changes": [{ "id": id, "set": { "name": "x" } }] }) };
            let delete = json!({ "action": "delete", "ids": [id] });
            assert!(refused(&app, name, change).contains(&format!("change it with {own}")), "{name} {id}");
            assert!(tools::card(&app, name, &delete, "ko").unwrap_err().1.contains(own), "{name} {id}");
        }
        assert!(tools::card(&app, own, &json!({ "action": "delete", "ids": [id] }), "ko").is_ok());
    }
}

#[test]
fn changes_answers_the_note_and_things_to_do() {
    let app = App::test("ko");
    let out = tool(&app, EDIT_ANSWERS, json!({ "action": "set", "answers": { "no_home": "yes", "disabled": "yes", "docs": { "disabled": true } } }));
    assert_eq!((&out["changed"]["no_home"], &out["changed"]["docs"]["after"]), (&json!({ "before": "unknown", "after": "yes" }), &json!(["disabled"])));
    let read = tool(&app, ANSWERS, json!({}));
    assert_eq!((&read["answers"]["no_home"], &read["answers"]["v"]), (&json!("yes"), &out["v"]));
    assert_eq!(tool(&app, NOTE, json!({}))["text"], "");
    let note = |action: &str, text: &str| tool(&app, EDIT_NOTE, json!({ "action": action, "text": text }));
    note("append", "하나");
    assert_eq!(note("append", "둘")["text"], "하나\n둘");
    assert_eq!(note("replace", "셋")["old_text"], "하나\n둘");
    assert_eq!(tool(&app, NOTE, json!({}))["text"], "셋");
    assert_eq!(note("replace", "")["text"], "");
    let id = tool(&app, EDIT_TODO, json!({ "action": "add", "todos": [{ "text": "IRP", "category": "irp", "amount": 10, "due": "2026-01-02" }] }))["todos"][0]["id"].clone();
    let todos = tool(&app, TODOS, json!({}));
    assert_eq!((&todos["total"], &todos["todos"][0]["id"], &todos["todos"][0]["late"]), (&json!(1), &id, &json!(true)));
    let out = tool(&app, EDIT_TODO, json!({ "action": "update", "todos": [{ "id": id, "done": true, "record": true }] }));
    assert_eq!((&out["todos"][0]["now"]["done"], &out["todos"][0]["spending"]), (&json!(true), &state(&app)["spends"][0]["id"]));
}

#[test]
fn hides_the_amounts_on_the_screen_only() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    let rev = state(&app)["rev"].clone();
    tool(&app, SETTINGS, json!({ "action": "hide_amounts", "on": true }));
    let (st, said) = (state(&app), tool(&app, SUMMARY, json!({})));
    assert!(st["hide"] == true && st["rev"] != rev);
    assert_eq!((&said["amounts_hidden"], &said["estimate"]["amount"]), (&json!(true), &json!(408_293)));
    tool(&app, SETTINGS, json!({ "action": "hide_amounts", "on": false }));
    assert_eq!(state(&app)["hide"], false);
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = App::test("ko");
    let who = put(&app, "family", json!({ "relation": "parent", "birth_year": 1959 }))["id"].clone();
    let spend = put(&app, "spend", json!({ "category": "medical", "amount": 1_234_567, "person": who }))["id"].clone();
    let ask = |id: &Value| json!({ "action": "delete", "ids": [id] });
    assert!(refused(&app, EDIT_FAMILY, ask(&who)).contains("approval"));
    let card = tools::card(&app, EDIT_FAMILY, &ask(&who), "ko").unwrap();
    assert_eq!((&card["title"], &card["rows"][1]["value"]), (&json!("세금 환급 자료 지우기"), &json!("부모 1959년생")));
    assert_eq!(card["rows"][2], json!({ "label": "계산에서 빠질 지출", "value": "1" }));
    call(&app, "record.save", json!({ "id": who, "body": { "name": "어머니" } }));
    let run = |name: &str, args: &Value, card: &Value| tools::call(&app, name, args, Some(&card["stamp"]), false);
    assert!(run(EDIT_FAMILY, &ask(&who), &card).unwrap_err().1.contains("changed after"));
    let card = tools::card(&app, EDIT_SPENDING, &ask(&spend), "ko").unwrap();
    assert_eq!((&card["rows"][1]["value"], &card["rows"][2]), (&json!("의료비 1,234,567원"), &Value::Null));
    run(EDIT_SPENDING, &ask(&spend), &card).unwrap();
    let card = tools::card(&app, EDIT_FAMILY, &ask(&who), "ko").unwrap();
    assert_eq!((&card["rows"][1]["value"], &card["rows"][2]["value"]), (&json!("어머니"), &json!("0")));
    run(EDIT_FAMILY, &ask(&who), &card).unwrap();
    assert_eq!(state(&app)["empty"], true);
    tool(&app, SAMPLE, json!({ "action": "load" }));
    let clear = json!({ "action": "clear" });
    let card = tools::card(&app, SAMPLE, &clear, "ko").unwrap();
    assert_eq!(card["rows"][0]["value"], "8");
    run(SAMPLE, &clear, &card).unwrap();
    assert_eq!(state(&app)["empty"], true);
    assert!(refused(&app, SAMPLE, clear).contains("no sample"));
}

#[test]
fn reads_what_the_screen_shows() {
    let app = App::test("ko");
    let read = |name: &str, args: Value| tools::call(&app, name, &args, None, false).unwrap();
    assert_eq!(read(SUMMARY, json!({}))["result"]["estimate"]["kind"], "no_income");
    call(&app, "sample.load", json!({}));
    let said = read(SUMMARY, json!({}));
    assert_eq!((&said["result"]["estimate"]["amount"], &said["result"]["sample"]["mixed_in"]), (&json!(408_293), &json!(true)));
    assert!(said["summary"].as_str().unwrap().contains("estimate") && said["summary"].as_str().unwrap().contains("Made-up"));
    let earned = tool(&app, INCOMES, json!({ "text": "별숲" }));
    assert_eq!((&earned["total"], &earned["incomes"][0]["kind"], &earned["incomes"][0]["gross"]), (&json!(1), &json!("job"), &state(&app)["jobs"][0]["gross"]));
    assert_eq!(tool(&app, INCOMES, json!({ "text": "없는 이름" }))["total"], 0);
    assert_eq!((&tool(&app, SPENDINGS, json!({}))["total"], &tool(&app, SPENDINGS, json!({ "category": "insurance" }))["total"]), (&json!(5), &json!(1)));
    assert_eq!(len(&tool(&app, SPENDINGS, json!({ "offset": 3 }))["spendings"]), 2);
    let who = put(&app, "family", json!({ "relation": "parent", "birth_year": 1959 }))["id"].clone();
    let family = tool(&app, FAMILY, json!({}));
    assert!(family["family"][0]["id"] == who && family["family"][0]["note"].is_string(), "{family}");
    assert_eq!(tool(&app, SPENDINGS, json!({ "person": who }))["total"], 0);
    assert_eq!(tool(&app, ANSWERS, json!({}))["answers"]["birth_year"], 1992);
    let tried = read(SIMULATE, json!({ "amounts": { "irp": 3_000_000 } }));
    assert_eq!((&tried["result"]["before"]["amount"], len(&state(&app)["spends"])), (&json!(408_293), 5));
    assert!(refused(&app, SIMULATE, json!({ "amounts": { "gold": 1 } })).contains("pension_saving"));
    // Nothing a person reads is left as a key, a plural form or an open brace.
    for said in [read(SUMMARY, json!({})), read(CHECK, json!({})), read(SPENDINGS, json!({})), tried, family] {
        let text = said.to_string();
        assert!(!text.contains("plural") && !text.contains("claim.") && !text.contains("why.") && !text.contains("{n"), "{text}");
    }
}

/// Every call a question or a card of `tax_refund_check` offers.
fn offered(v: &Value) -> Vec<Value> {
    match v {
        Value::Object(m) if m.contains_key("tool") => vec![v.clone()],
        Value::Object(m) => m.values().flat_map(offered).collect(),
        Value::Array(l) => l.iter().flat_map(offered).collect(),
        _ => vec![],
    }
}

#[test]
fn what_a_question_offers_to_call_fits_the_tool() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    call(&app, "finds.run", json!({ "turn": "a" }));
    let check = tool(&app, CHECK, json!({}));
    let married = check["deductions"].as_array().unwrap().iter().find(|c| c["key"] == "marriage").unwrap();
    assert_eq!(married["questions"][0]["options"][0]["call"], json!({ "tool": EDIT_ANSWERS, "args": { "action": "set", "answers": { "married": "this_year" } } }));
    let found = check["found"]["cards"].as_array().unwrap();
    let gift = &found.iter().find(|c| c["claim"] == "religious").unwrap()["if_yes"];
    assert_eq!((&gift["call"]["tool"], &gift["call"]["args"]["records"][0]["category"]), (&json!(EDIT_SPENDING), &json!("religious")));
    let calls = offered(&check);
    let tools_named: BTreeSet<&str> = calls.iter().map(|c| c["tool"].as_str().unwrap()).collect();
    assert_eq!(tools_named, BTreeSet::from([EDIT_ANSWERS, EDIT_FAMILY, EDIT_INCOME, EDIT_SPENDING]));
    for call in calls {
        // What is still to be asked is missing. Everything else has to be right.
        if let Err(e) = tools::call(&app, call["tool"].as_str().unwrap(), &call["args"], None, false) {
            assert!(e.1.contains("is needed") || e.1.contains("1 or more") || e.1.contains("changed since"), "{call}: {}", e.1);
        }
    }
    let card = tool(&app, CHECK, json!({}))["found"]["cards"][0]["card"].clone();
    tool(&app, EDIT_FOUND, json!({ "action": "dismiss", "card": card }));
    assert_eq!(len(&tool(&app, CHECK, json!({}))["dismissed"]), 1);
    tool(&app, EDIT_FOUND, json!({ "action": "restore", "n": 0 }));
    assert!(refused(&app, EDIT_FOUND, json!({ "action": "restore", "n": 0 })).contains("no such record or card"));
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = App::test("ko");
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    let listed = server.handle(&json!({ "id": 2, "method": "tools/list" })).unwrap()["result"]["tools"].as_array().unwrap().clone();
    assert!(listed.iter().all(|t| t["ask"].is_null() && t["covers"].is_null()));
    let actions = |name: &str| listed.iter().find(|t| t["name"] == name).unwrap()["inputSchema"]["properties"]["action"]["enum"].clone();
    for name in [EDIT_INCOME, EDIT_FAMILY, EDIT_SPENDING, EDIT_TODO] {
        assert_eq!(actions(name), json!(["add", "update"]));
        assert_eq!(server.call(name, &json!({ "action": "delete", "ids": [1] }))["isError"], true);
    }
    assert_eq!(actions(SAMPLE), json!(["load"]));
    call(&app, "sample.load", json!({}));
    assert_eq!(server.call(SAMPLE, &json!({ "action": "clear" }))["isError"], true);
    assert_eq!(server.call("tax_refund_nothing", &json!({}))["isError"], true);
    assert!(server.call(SUMMARY, &json!({}))["content"][0]["text"].as_str().unwrap().contains("408,293"));
}

#[test]
fn every_part_of_the_screen_and_the_storage_is_declared() {
    let (told, list) = (tools::contract(), tools::list(false));
    let covered: Vec<&str> = list.iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    for m in METHODS {
        assert!(covered.contains(&m) != told["left_out"][m].is_string(), "{m} is either covered or left out");
    }
    assert!(covered.iter().copied().chain(told["left_out"].as_object().unwrap().keys().map(String::as_str)).all(|m| METHODS.contains(&m)));
    assert_eq!(told["asks"], json!(["record.delete", "sample.clear"]));
    let app = App::test("ko");
    let tables = db::all(&app.db().unwrap(), "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name", [], |r| r.get::<_, String>(0)).unwrap();
    let mut named: Vec<&String> = told["data"].as_object().unwrap().keys().collect();
    named.sort();
    assert_eq!(named, tables.iter().collect::<Vec<_>>());
}

#[test]
fn the_same_money_under_another_name_is_noticed() {
    let app = App::test("ko");
    tool(&app, EDIT_SPENDING, json!({ "action": "add", "records": [{ "category": "rent", "title": "월세 60만원 x 12개월", "amount": 7_200_000 }] }));
    let seen = call(&app, "preview.look", json!({ "items": [{ "key": "p1", "type": "spend", "on": true, "value": { "category": "rent", "title": "월세", "amount": 7_200_000, "from": 1, "to": 12, "person": 0 } }] }));
    assert_eq!((&seen["items"][0]["same"], &seen["items"][0]["alike"]), (&json!(true), &json!("월세 60만원 x 12개월")));
    let again = tool(&app, EDIT_SPENDING, json!({ "action": "add", "records": [{ "category": "rent", "title": "집세", "amount": 7_200_000 }] }));
    assert_eq!((again["added"].as_array().unwrap().len(), &again["already_there"][0]["name"]), (0, &json!("월세 60만원 x 12개월")));
    let mine = json!({ "category": "rent", "title": "집세", "amount": 7_200_000, "from": 1, "to": 6 });
    assert_eq!(tool(&app, EDIT_SPENDING, json!({ "action": "add", "records": [mine] }))["added"].as_array().unwrap().len(), 1);
}
