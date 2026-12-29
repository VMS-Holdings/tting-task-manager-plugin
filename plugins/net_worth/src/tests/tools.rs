use super::*;
use crate::mcp::Server;
use crate::{find_app_env, tools};

const EDIT: &str = "net_worth_edit";

fn tool(app: &App, name: &str, args: Value) -> Value {
    tools::call(app, name, &args, None, false).unwrap_or_else(|e| panic!("{name} {args}: {e:?}"))["result"].clone()
}

fn refused(app: &App, args: Value) -> String {
    tools::call(app, EDIT, &args, None, false).unwrap_err().1
}

#[test]
fn answers_with_the_numbers_of_the_screen() {
    let (app, _) = saved();
    let s = tool(&app, "net_worth_summary", json!({}));
    assert_eq!((&s["net_worth"], &s["loans"], &s["investment_gain"]["percent"], &s["monthly_interest"]["amount"], &s["sample"]), (&json!(73_410_200), &json!(45_600_000), &json!(8.15), &json!(159_600), &json!(true)));
    assert_eq!((&s["ending_soon"][0]["name"], &s["ending_soon"][0]["in_days"], &s["rates"][0]["rate"]), (&json!("정기예금"), &json!(23), &json!(1400)));
    let i = tool(&app, "net_worth_items", json!({ "kind": "invest", "text": "500 etf" }));
    let etf = &i["items"][0];
    assert_eq!((i["items"].as_array().unwrap().len(), &etf["price"], &etf["cost"], &etf["in_base_currency"], &etf["gain"]["amount"]), (1, &json!(468.5), &json!(3280), &json!(5_247_200), &json!(468)));
    let h = tool(&app, "net_worth_history", json!({}));
    assert_eq!((h["records"].as_array().unwrap().len(), &h["records"][0]["net_worth"]), (5, &json!(73_410_200)));
    let ch = tool(&app, "net_worth_changes", json!({}));
    assert_eq!((&ch["difference"], &ch["parts"][0]["amount"], &ch["percent"]), (&json!(2_955_000), &json!(2_582_000), &json!(4.2)));
    assert_eq!(ch["facts"].as_array().unwrap().iter().map(|f| f["fact"].as_str().unwrap()).collect::<Vec<_>>(), ["saved", "market", "fx", "maturity"]);
    assert!(tools::call(&app, "net_worth_changes", &json!({ "from": "2026-01-01" }), None, false).unwrap_err().1.contains("no record"));
}

#[test]
fn changes_items_as_the_screen_does() {
    let app = App::test("ko", TODAY);
    let r = tool(&app, EDIT, json!({ "action": "add", "items": [
        { "kind": "cash", "name": "통장", "place": "구름은행", "amount": 1_000_000 },
        { "kind": "invest", "name": "별빛전자", "qty": 10.5, "avg_price": 70_000 },
        { "kind": "invest", "name": "달러 펀드", "currency": "USD", "cost": 12.5 },
    ] }));
    let ids: Vec<i64> = r["ids"].as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect();
    assert_eq!((ids.len(), &r["added"][1]["gain"]), (3, &json!("unknown: no price now, counted with its cost")));
    let again = tool(&app, EDIT, json!({ "action": "add", "items": [{ "kind": "cash", "name": "통 장", "place": "구름은행", "amount": 5 }] }));
    assert_eq!((&again["ids"], &again["already_there"][0]["id"]), (&json!([]), &json!(ids[0])));
    let r = tool(&app, EDIT, json!({ "action": "update", "updates": [{ "id": ids[0], "set": { "amount": 1_200_000, "rate": 2.1 } }, { "id": ids[1], "set": { "price": 80_000 } }] }));
    assert_eq!((&r["before"][0]["amount"], &r["items"][0]["rate"], &r["items"][1]["value"], &r["items"][1]["avg_price"]), (&json!(1_000_000), &json!(2.1), &json!(840_000), &json!(70_000)));
    let r = tool(&app, EDIT, json!({ "action": "trade", "id": ids[1], "side": "sell", "qty": 10.5 }));
    assert_eq!((&r["closed"], &r["items"][0]["value_when_closed"]), (&json!(true), &json!(840_000)));
    tool(&app, EDIT, json!({ "action": "reopen", "id": ids[1] }));
    tool(&app, EDIT, json!({ "action": "set_rate", "currency": "USD", "rate": 1400.5 }));
    assert_eq!(state(&app)["sum"]["net"], 1_200_000 + 840_000 + 17_506);
    tool(&app, EDIT, json!({ "action": "set_rate", "currency": "USD", "rate": null }));
    assert_eq!(tool(&app, "net_worth_summary", json!({}))["left_out_of_sums"][0]["id"], ids[2]);
    call(&app, "clock.set", json!({ "date": "2026-12-31" }));
    tool(&app, EDIT, json!({ "action": "update", "updates": [{ "id": ids[0], "set": { "amount": 1_200_000 } }] }));
    assert_eq!((&item(&app, "통장")["age"], &item(&app, "별빛전자")["age"]), (&json!(0), &json!(2)));
}

#[test]
fn says_what_is_wrong_and_changes_nothing() {
    let (app, _) = saved();
    let before = state(&app);
    let stock = id(&app, "별빛전자");
    for (args, says) in [
        (json!({ "action": "x" }), "`action` must be one of"),
        (json!({ "action": "close", "ids": [1] }), "does not take `ids`"),
        (json!({ "action": "add", "items": [{ "kind": "cash", "name": "a", "amount": 1 }, { "kind": "cash", "name": "b" }] }), "Item 2: `amount` must be 0 or more"),
        (json!({ "action": "add", "items": [{ "kind": "cash", "name": "b", "amount": 1.5 }] }), "no more decimals"),
        (json!({ "action": "add", "items": [{ "kind": "loan", "name": "b", "amount": -5 }] }), "`amount` must be 0 or more"),
        (json!({ "action": "add", "items": [{ "kind": "invest", "name": "b", "amount": 1 }] }), "`amount` is not for an investment"),
        (json!({ "action": "update", "updates": [{ "id": stock, "set": { "value": 5 } }] }), "worked out from `qty`"),
        (json!({ "action": "update", "updates": [{ "id": stock, "set": { "kind": "cash" } }] }), "`kind` cannot change"),
        (json!({ "action": "update", "updates": [{ "id": 999, "set": { "name": "a" } }] }), "no open item 999"),
        (json!({ "action": "trade", "id": stock, "side": "sell", "qty": 31 }), "only 30 are there to sell"),
        (json!({ "action": "trade", "id": stock, "side": "buy", "qty": 1 }), "needs `qty` and `price`"),
        (json!({ "action": "trade", "id": stock, "side": "plus", "amount": 1 }), "takes `buy` or `sell`"),
        (json!({ "action": "set_rate", "currency": "KRW", "rate": 1 }), "must be a foreign one"),
        (json!({ "action": "set_rate", "currency": "USD", "rate": 0 }), "above 0"),
        (json!({ "action": "set_rate", "currency": "USD" }), "needs `rate`"),
        (json!({ "action": "set_currency", "currency": "USD" }), "cannot change once there is an item"),
        (json!({ "action": "load_sample" }), "only when there is no item"),
        (json!({ "action": "delete_record", "date": TODAY }), "newest record"),
    ] {
        let said = refused(&app, args.clone());
        assert!(said.contains(says), "{args}: {said}");
    }
    assert_eq!(state(&app)["items"], before["items"]);
}

#[test]
fn asks_with_a_card_before_removing() {
    let (app, _) = saved();
    let names = ["별빛전자", "입출금통장", "정기예금", "연금펀드", "전세대출", "전세보증금"];
    let args = json!({ "action": "delete", "ids": names.map(|n| id(&app, n)) });
    assert!(refused(&app, args.clone()).contains("approval"));
    let card = tools::card(&app, EDIT, &args, "ko").unwrap();
    let rows: Vec<(&str, &str)> = card["rows"].as_array().unwrap().iter().map(|r| (r["label"].as_str().unwrap(), r["value"].as_str().unwrap())).collect();
    assert_eq!((&card["title"], rows[0], rows[2]), (&json!("순자산 항목 지우기"), ("지울 항목", "6개"), ("함께 바뀌는 기록", "5개")));
    assert!(rows[1].1.lines().count() == 6 && rows[1].1.contains("별빛전자 (새벽증권) · 2,145,000원") && rows[1].1.ends_with("외 1개"), "{}", rows[1].1);
    let with = |args: &Value, stamp: &Value| tools::call(&app, EDIT, args, Some(stamp), false);
    let bank = |amount: &str| call(&app, "item.save", json!({ "id": id(&app, "입출금통장"), "item": { "name": "입출금통장", "place": "구름은행", "boxes": { "amount": amount } } }));
    bank("1");
    assert!(with(&args, &card["stamp"]).unwrap_err().1.contains("changed after"));
    bank("3,250,000");
    with(&args, &card["stamp"]).unwrap();
    assert_eq!(state(&app)["items"].as_array().unwrap().len(), 3);

    let args = json!({ "action": "delete_record", "date": "2026-08-29" });
    let card = tools::card(&app, EDIT, &args, "ko").unwrap();
    assert_eq!(card["rows"][0], json!({ "label": "날짜", "value": "2026-08-29" }));
    with(&args, &card["stamp"]).unwrap();
    let args = json!({ "action": "clear_sample" });
    let card = tools::card(&app, EDIT, &args, "ko").unwrap();
    assert_eq!((&card["rows"][0]["value"], &card["rows"][1]["value"]), (&json!("3개"), &json!("4개")));
    with(&args, &card["stamp"]).unwrap();
    assert_eq!(state(&app)["empty"], true);
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let (app, _) = saved();
    assert_eq!(tools::list(false)[4]["ask"], json!(["delete", "delete_record", "clear_sample"]));
    let server = Server(app);
    let list = server.handle(&json!({ "id": 1, "method": "tools/list" })).unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().all(|t| t["ask"].is_null()));
    assert_eq!(tools[4]["inputSchema"]["properties"]["action"]["enum"], json!(["add", "update", "trade", "close", "reopen", "set_rate", "set_currency", "load_sample"]));
    assert_eq!(server.call(EDIT, &json!({ "action": "delete", "ids": [1] }))["isError"], true);
    assert!(server.call("net_worth_summary", &json!({}))["content"][1]["text"].as_str().unwrap().contains("\"net_worth\":73410200"));
    assert!(server.handle(&json!({ "method": "notifications/initialized" })).is_none());
}

#[test]
fn reads_the_variables_of_either_app() {
    for prefix in ["TTING_TASK_MANAGER_", "TTING_OS_"] {
        let read = |key: &str| (key == format!("{prefix}PLUGIN_DB")).then(|| "file".to_string());
        assert_eq!(find_app_env("PLUGIN_DB", read).as_deref(), Some("file"));
    }
    assert_eq!(find_app_env("PLUGIN_DB", |_| Some(String::new())), None);
}
