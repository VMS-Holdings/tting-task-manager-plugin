use super::*;
use crate::db;
use crate::mcp::Server;

const VIEW: &str = "grocery_list_view";
const PURCHASES: &str = "grocery_list_purchases";
const SUGGESTIONS: &str = "grocery_list_suggestions";
const AISLES_NOW: &str = "grocery_list_aisles";

#[test]
fn tools_and_screen_show_the_same() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    let s = state(&app);
    let water = told(&app, PURCHASES, json!({ "name": "생수" }));
    let same = |tool: &str, list: &str, fields: &[&str]| {
        let seen = told(&app, tool, json!({}));
        for f in fields {
            assert_eq!(column(&seen[list], f), column(&s[list], f), "{tool} {list}.{f}");
        }
        seen
    };
    let seen = same(VIEW, "to_buy", &["id", "name", "qty", "aisle"]);
    assert_eq!((&seen["copy"], &seen["sample"], column(&seen["to_buy"], "aisle_name")), (&s["copy"], &s["sample"], vec!["채소·과일".to_string(), "쌀·면".into(), "욕실·건강".into()]));
    assert_eq!(seen["writing"], json!({ "text": s["draft"]["text"], "rows": [] }));
    same(SUGGESTIONS, "due", &["name", "gap", "left", "next", "qty"]);
    same(PURCHASES, "bought", &["id", "name", "on", "times"]);
    assert_eq!(column(&same(AISLES_NOW, "aisles", &["id", "name"])["aisles"], "to_buy")[0], "1");
    assert_eq!(water["thing"], json!({ "name": "생수", "on_list": false, "days": ["2026-12-18", "2026-12-09", "2026-11-30"], "gap": 9, "last_qty": "6병" }));
}

#[test]
fn shows_what_is_being_written_until_it_is_on_the_list() {
    let app = App::test("ko");
    assert_eq!(told(&app, VIEW, json!({}))["writing"], Value::Null);
    silent(&app);
    let p = sorted(&app, "양파 1개\n두부 1모 (부침용)");
    let rows = json!([{ "name": "양파", "qty": "1개", "note": "", "chosen": true }, { "name": "두부", "qty": "1모", "note": "부침용", "chosen": true }]);
    assert_eq!(told(&app, VIEW, json!({}))["writing"], json!({ "text": "양파 1개\n두부 1모 (부침용)", "rows": rows }));
    call(&app, "preview.put", json!({ "preview": p }));
    assert_eq!(told(&app, VIEW, json!({}))["writing"], Value::Null);
}

#[test]
fn tells_what_rests_and_what_is_never_suggested() {
    let app = App::test("ko");
    for name in ["전구", "두부"] {
        bought(&app, name, &["2026-12-08", "2026-12-15", "2026-12-22"]);
    }
    told(&app, SUGGESTION, json!({ "action": "later", "name": "전구" }));
    told(&app, SUGGESTION, json!({ "action": "never", "name": "두부" }));
    let seen = told(&app, SUGGESTIONS, json!({}));
    assert_eq!((&seen["due"], &seen["resting"], &seen["never"]), (&json!([]), &json!([{ "name": "전구", "until": "2026-12-31" }]), &json!([{ "name": "두부" }])));
    told(&app, SUGGESTION, json!({ "action": "again", "name": "전구" }));
    assert_eq!(column(&told(&app, SUGGESTIONS, json!({}))["due"], "name"), ["전구"]);
    at(&app, "2026-12-31T09:00");
    assert_eq!(told(&app, SUGGESTIONS, json!({}))["resting"], json!([]));
}

#[test]
fn an_assistant_keeps_the_aisles() {
    let app = App::test("ko");
    let made = told(&app, AISLE, json!({ "action": "add", "name": "약국" }))["id"].clone();
    told(&app, AISLE, json!({ "action": "rename", "aisle": made, "name": "큰 약국" }));
    let mut order = column(&told(&app, AISLES_NOW, json!({}))["aisles"], "id");
    order.rotate_right(2);
    let now = told(&app, AISLE, json!({ "action": "order", "aisles": order }))["aisles"].clone();
    assert_eq!((&now[0]["name"], &now[14]["id"]), (&json!("큰 약국"), &json!("other")));
}

#[test]
fn says_what_is_wrong_and_changes_nothing() {
    let app = App::test("ko");
    call(&app, "add", json!({ "text": "우유, 양파" }));
    let (milk, onion) = (find(&app, "우유")["id"].clone(), find(&app, "양파")["id"].clone());
    let before = state(&app);
    let add = |item: Value| json!({ "action": "add", "items": [{ "name": "두부" }, item] });
    for (name, args, says) in [
        (VIEW, json!({ "name": "우유" }), "There is no `name`. It takes: nothing"),
        (VIEW, json!([]), "must be an object"),
        (PURCHASES, json!({ "name": 3 }), "`name` must be a text"),
        (PURCHASES, json!({ "name": "가".repeat(41) }), "41 letters"),
        (EDIT, json!({}), "`action` must be one of: add"),
        (EDIT, json!({ "action": "forget", "name": "우유" }), "`forget` is an action of grocery_list_edit_purchase"),
        (EDIT, json!({ "action": "add" }), "`add` needs `items`"),
        (EDIT, json!({ "action": "add", "items": [] }), "`items` must hold 1 to 80"),
        (EDIT, json!({ "action": "add", "items": ["우유"] }), "`items[0]` must be an object"),
        (EDIT, add(json!({ "name": "" })), "`items[1].name` must be a text of 1 to 40"),
        (EDIT, add(json!({ "qty": "1개" })), "`items[1].name` is missing"),
        (EDIT, add(json!({ "name": "가".repeat(41) })), "41 letters"),
        (EDIT, add(json!({ "name": "가", "qty": "0" })), "more than 0"),
        (EDIT, add(json!({ "name": "가", "qty": 2 })), "`items[1].qty` must be a text"),
        (EDIT, add(json!({ "name": "가", "price": 1000 })), "There is no `items[1].price`. It takes: aisle, dish"),
        (EDIT, add(json!({ "name": "가", "mark": "now" })), "must be one of: empty, must, maybe"),
        (EDIT, add(json!({ "name": "가", "aisle": "x" })), "produce (채소·과일)"),
        (EDIT, json!({ "action": "add", "items": [{ "name": "두부" }], "id": 1 }), "`add` does not take `id`. It takes: items"),
        (EDIT, json!({ "action": "update", "id": milk, "set": {} }), "at least one of"),
        (EDIT, json!({ "action": "update", "id": milk, "set": { "name": "양파" } }), "on the list already"),
        (EDIT, json!({ "action": "update", "id": milk, "set": { "bought": true } }), "There is no `set.bought`"),
        (EDIT, json!({ "action": "update", "id": milk.to_string(), "set": { "qty": "1" } }), "`id` must be a whole number"),
        (EDIT, json!({ "action": "update", "id": 999, "set": { "qty": "1" } }), "id 999"),
        (EDIT, json!({ "action": "update", "id": milk }), "`update` needs `set`"),
        (EDIT, json!({ "action": "move", "moves": [{ "id": milk, "aisle": "pet" }, { "id": onion }] }), "`moves[1].aisle` is missing"),
        (EDIT, json!({ "action": "buy" }), "exactly one of"),
        (EDIT, json!({ "action": "buy", "all": true, "ids": [onion] }), "exactly one of"),
        (EDIT, json!({ "action": "buy", "all": "true" }), "`all` must be true or false"),
        (EDIT, json!({ "action": "buy", "all": false }), "`all` must be true"),
        (EDIT, json!({ "action": "buy", "ids": [milk, 999] }), "id 999"),
        (EDIT, json!({ "action": "buy", "ids": [milk, "2"] }), "`ids[1]` must be a whole number"),
        (EDIT, json!({ "action": "buy", "items": [{ "name": "우유", "note": "저지방" }] }), "does not take `items[0].note`"),
        (PURCHASE, json!({ "action": "unbuy", "ids": [milk] }), "on the list already"),
        (PURCHASE, json!({ "action": "forget", "name": "우유" }), "no record"),
        (PURCHASE, json!({ "action": "hide", "ids": [1] }), "It takes: nothing else"),
        (SUGGESTION, json!({ "action": "again", "name": "전구" }), "never on the list"),
        (AISLE, json!({ "action": "add", "name": "빵" }), "already"),
        (AISLE, json!({ "action": "add", "name": "가".repeat(21) }), "21 letters"),
        (AISLE, json!({ "action": "order", "aisles": ["pet"] }), "does not match"),
        (AISLE, json!({ "action": "delete", "aisle": "other" }), "cannot"),
        (AISLE, json!({ "action": "delete", "aisle": "x" }), "must be the id of an aisle"),
        (SAMPLE, json!({ "action": "load" }), "already"),
        (SAMPLE, json!({ "action": "clear" }), "no sample"),
        ("grocery_list_nothing", json!({}), "unknown tool"),
    ] {
        let said = refused(&app, name, args.clone());
        assert!(said.contains(says), "{name} {args}: {said}");
    }
    assert_eq!(state(&app), before);
    // Left out as null, which is how some assistants do it.
    told(&app, EDIT, json!({ "action": "buy", "all": true, "ids": null, "items": null }));
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = App::test("ko");
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    let list = server.handle(&json!({ "id": 1, "method": "tools/list" })).unwrap()["result"]["tools"].as_array().unwrap().clone();
    assert!(list.iter().all(|t| t["ask"].is_null() && t["covers"].is_null()));
    let actions = |name: &str| list.iter().find(|t| t["name"] == name).unwrap()["inputSchema"]["properties"]["action"]["enum"].clone();
    assert_eq!((actions(EDIT), actions(PURCHASE)), (json!(["add", "update", "move", "buy"]), json!(["unbuy", "hide"])));
    assert_eq!((actions(AISLE), actions(SAMPLE)), (json!(["add", "rename", "order"]), json!(["load"])));
    let said = server.call(EDIT, &json!({ "action": "add", "items": [{ "name": "우유" }] }));
    assert_eq!(said["content"][0]["text"], "1 added, 0 raised, 0 there already.");
    for (name, args) in [(EDIT, json!({ "action": "remove", "ids": [find(&app, "우유")["id"]] })), (AISLE, json!({ "action": "reset" })), ("nothing", json!({}))] {
        assert_eq!(server.call(name, &args)["isError"], true, "{name}");
    }
    assert_eq!(server.call(VIEW, &Value::Null)["isError"], Value::Null);
    assert_eq!(listed(&app), ["우유"]);
}

#[test]
fn every_part_of_the_screen_and_the_storage_is_declared() {
    let (told, list) = (tools::contract(), tools::list(false));
    let covered: Vec<&str> = list.iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    for m in METHODS {
        assert!(covered.contains(m) != told["left_out"][*m].is_string(), "{m} is either covered or left out");
    }
    assert!(covered.iter().copied().chain(told["left_out"].as_object().unwrap().keys().map(String::as_str)).all(|m| METHODS.contains(&m)));
    assert_eq!(told["asks"], json!(["remove", "bought.forget", "aisles.delete", "aisles.reset", "sample.clear"]));
    let app = App::test("ko");
    let tables = db::all(&app.db().unwrap(), "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name", [], |r| r.get::<_, String>(0)).unwrap();
    let mut named: Vec<&String> = told["data"].as_object().unwrap().keys().collect();
    named.sort();
    assert_eq!(named, tables.iter().collect::<Vec<_>>());
}
