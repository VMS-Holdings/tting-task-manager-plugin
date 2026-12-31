use super::*;
use crate::app::METHODS;
use crate::db;
use crate::mcp::Server;
use crate::tools::{BUDGET, EDIT, LEARNED, OFFER, SAMPLE, SETTINGS};

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let server = Server(book());
    let list = server.handle(&json!({ "id": 1, "method": "tools/list" })).unwrap();
    let list = list["result"]["tools"].as_array().unwrap();
    assert!(list.iter().all(|t| t["ask"].is_null() && t["covers"].is_null()));
    let actions = |name: &str| list.iter().find(|t| t["name"] == name).unwrap()["inputSchema"]["properties"]["action"]["enum"].clone();
    assert_eq!((actions(EDIT), actions(BUDGET), actions(SAMPLE)), (json!(["add", "update"]), json!(["set"]), json!(["load"])));
    for (name, args) in [(EDIT, json!({ "action": "delete", "ids": [1] })), (BUDGET, json!({ "action": "remove", "target": "food" })), (SAMPLE, json!({ "action": "clear" }))] {
        assert_eq!(server.call(name, &args)["isError"], true, "{name}");
    }
    assert!(server.call("household_budget_month", &json!({}))["content"][1]["text"].as_str().unwrap().contains("\"spending\":65000"));
    assert!(server.handle(&json!({ "method": "notifications/initialized" })).is_none());
}

#[test]
fn every_part_of_the_screen_and_the_storage_is_declared() {
    let (told, list) = (tools::contract(), tools::list(false));
    let covered: Vec<&str> = list.iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    for m in METHODS {
        assert!(covered.contains(&m) != told["left_out"][m].is_string(), "{m} is either covered or left out");
    }
    assert!(covered.iter().copied().chain(told["left_out"].as_object().unwrap().keys().map(String::as_str)).all(|m| METHODS.contains(&m)));
    assert_eq!(told["asks"], json!(["entries.delete", "sample.clear"]));
    let app = App::test("ko", TODAY);
    let tables = db::all(&app.db().unwrap(), "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name", [], |r| r.get::<_, String>(0)).unwrap();
    let mut named: Vec<&String> = told["data"].as_object().unwrap().keys().collect();
    named.sort();
    assert_eq!(named, tables.iter().collect::<Vec<_>>());
}

#[test]
fn says_what_is_wrong_and_changes_nothing() {
    let app = book();
    everything(&app);
    offers(&app);
    let before = state(&app, "2026-12");
    let id = id_of(&before, "버스");
    let paid = "quotes_invoices|4-99";
    for (name, args, says) in [
        ("household_budget_month", json!({ "month": 12 }), "`month` must be a text"),
        ("household_budget_month", json!({ "year": "2026" }), "does not take `year`"),
        ("household_budget_entries", json!({ "kind": "refund" }), "`kind` must be one of: expense, income"),
        ("household_budget_budgets", json!({ "month": "2026-12" }), "takes nothing"),
        (EDIT, json!({ "action": "add", "entries": [{ "date": TODAY, "amount": 1, "note": "빵" }] }), "does not take `entries[0].note`"),
        (EDIT, json!({ "action": "add", "entries": [{ "date": TODAY, "amount": "5000" }] }), "`entries[0].amount` must be a number"),
        (EDIT, json!({ "action": "add", "entries": [{ "date": TODAY }] }), "`entries[0].amount` is needed"),
        (EDIT, json!({ "action": "add", "entries": [{ "date": TODAY, "amount": 5000 }], "allow_duplicate": "false" }), "`allow_duplicate` must be true or false"),
        (EDIT, json!({ "action": "update", "id": id.to_string(), "set": { "amount": 1 } }), "`id` must be a whole number"),
        (EDIT, json!({ "action": "update", "id": id, "set": { "kind": null } }), "`set.kind` must be a text"),
        (EDIT, json!({ "action": "update", "id": id, "set": { "sample": true } }), "does not take `set.sample`"),
        (EDIT, json!({ "action": "delete", "ids": [id, "2"] }), "`ids[1]` must be a whole number"),
        (EDIT, json!({ "action": "set_budget", "target": "food", "amount": 1 }), "`action` must be one of: add, update, delete"),
        (BUDGET, json!({ "action": "set", "target": "salary", "amount": 1 }), "`target` must be one of: total, food"),
        (BUDGET, json!({ "action": "set", "target": "food", "amount": 0 }), "above 0"),
        (OFFER, json!({ "action": "take", "offer": paid, "category": "food" }), "`category` of an income"),
        (OFFER, json!({ "action": "take", "offer": paid, "ids": [1] }), "does not take `ids`"),
        (OFFER, json!({ "action": "mark", "offers": [paid], "mark": "gone" }), "`mark` must be one of: done, apart, open"),
        (LEARNED, json!({ "action": "set", "memo": "빵", "category": "bread" }), "`category` must be one of"),
        (LEARNED, json!({ "action": "forget", "memo": "빵" }), "No category is remembered"),
        (SETTINGS, json!({ "action": "set_currency", "currency": "USD" }), SAMPLE),
        (SAMPLE, json!({ "action": "clear" }), "no sample"),
        (SAMPLE, json!({ "action": "load", "months": 3 }), "takes nothing else"),
    ] {
        let said = tool(&app, name, args.clone()).unwrap_err();
        assert!(said.contains(says), "{name} {args}: {said}");
    }
    assert_eq!(state(&app, "2026-12"), before);
}

#[test]
fn budgets_are_set_and_removed_one_by_one() {
    let app = book();
    let of = |target: &str| tool(&app, "household_budget_budgets", json!({})).unwrap()["budgets"].as_array().unwrap().iter().find(|b| b["target"] == target).unwrap().clone();
    assert_eq!((of("total"), of("grocery")["spent_last_month"].clone()), (json!({ "target": "total", "name": "전체", "budget": 100_000, "sample": false, "spent_last_month": 50_000 }), json!(50_000)));
    assert_eq!(of("grocery")["budget"], Value::Null);
    let set = tool(&app, BUDGET, json!({ "action": "set", "target": "food", "amount": 30_000 })).unwrap();
    assert_eq!((&set["before"], of("food")["budget"].clone()), (&json!(20_000), json!(30_000)));
    let args = json!({ "action": "remove", "target": "food" });
    assert!(tool(&app, BUDGET, args.clone()).unwrap_err().contains("approval"));
    let card = tools::card(&app, BUDGET, &args, "ko").unwrap();
    assert_eq!(card["rows"], json!([{ "label": "대상", "value": "식비" }, { "label": "지금 금액", "value": "30,000원" }]));
    tools::call(&app, BUDGET, &args, Some(&card["stamp"]), false).unwrap();
    assert_eq!(of("food")["budget"], Value::Null);
}

#[test]
fn what_is_remembered_for_a_memo_can_be_read_and_corrected() {
    let app = App::test("ko", TODAY);
    let set = |category: &str| tool(&app, LEARNED, json!({ "action": "set", "memo": "별  카페", "category": category })).unwrap();
    assert_eq!((&set("food")["before"], &set("culture")["before"]), (&Value::Null, &json!("food")));
    tool(&app, LEARNED, json!({ "action": "set", "memo": "별 카페", "category": "side" })).unwrap();
    let kept = |args: Value| tool(&app, "household_budget_learned", args).unwrap()["memos"].clone();
    assert_eq!(kept(json!({ "text": "카페" })), json!([{ "memo": "별 카페", "kind": "expense", "category": "culture" }, { "memo": "별 카페", "kind": "income", "category": "side" }]));
    let coffee = json!({ "action": "add", "entries": [{ "date": TODAY, "amount": 4000, "memo": "별 카페" }] });
    assert_eq!(edit(&app, coffee).unwrap()["added"][0]["category"], "culture");
    tool(&app, LEARNED, json!({ "action": "forget", "memo": "별 카페" })).unwrap();
    assert_eq!(kept(json!({})), json!([{ "memo": "별 카페", "kind": "income", "category": "side" }]));
    let tea = json!({ "action": "add", "entries": [{ "date": TODAY, "amount": 5000, "memo": "별 카페" }] });
    assert_eq!(edit(&app, tea).unwrap()["added"][0]["category"], "other");
}

#[test]
fn a_waiting_preview_does_not_outlive_its_currency() {
    let app = App::test("ko", TODAY);
    read(&app, "빵 1000원");
    tool(&app, SETTINGS, json!({ "action": "set_currency", "currency": "USD" })).unwrap();
    let s = state(&app, "2026-12");
    assert_eq!((&s["currency"], &s["draft"]), (&json!("USD"), &json!({ "text": "빵 1000원" })));
}
