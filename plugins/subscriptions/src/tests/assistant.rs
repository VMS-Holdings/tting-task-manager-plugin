use super::*;
use crate::app::METHODS;
use crate::db;
use crate::mcp::Server;
use crate::tools::{EDIT, LIST, OVERVIEW, RATE, RATES, SAMPLE, SETTINGS};

fn tool(app: &App, name: &str, args: Value) -> Result<Value, String> {
    tools::call(app, name, &args, None, false).map(|v| v["result"].clone()).map_err(|e| e.1)
}

fn edit(app: &App, args: Value) -> Result<Value, String> {
    tool(app, EDIT, args)
}

fn approved(app: &App, name: &str, args: &Value) -> Result<Value, String> {
    let card = tools::card(app, name, args, "ko").map_err(|e| e.1)?;
    tools::call(app, name, args, Some(&card["stamp"]), false).map(|v| v["result"].clone()).map_err(|e| e.1)
}

#[test]
fn adds_and_corrects_for_an_assistant() {
    let app = new();
    let movie = json!({ "name": "무비나무", "amount": 17_000, "next_payment": "2026-12-04" });
    let r = edit(&app, json!({ "action": "add", "subs": [movie, { "name": "그림 도구", "amount": 12.5, "currency": "USD" }] })).unwrap();
    assert_eq!((&r["added"][0]["next_payment"], &r["added"][1]["amount"], &r["added"][1]["a_month"]), (&json!("2027-01-04"), &json!(12.5), &Value::Null));
    let again = edit(&app, json!({ "action": "add", "subs": [movie] })).unwrap();
    assert_eq!((&again["ids"], &again["already_there"][0]["id"]), (&json!([]), &r["ids"][0]));
    assert_eq!(edit(&app, json!({ "action": "add", "subs": [movie], "allow_duplicate": true })).unwrap()["ids"].as_array().unwrap().len(), 1);

    let r = edit(&app, json!({ "action": "update", "id": 1, "set": { "amount": 18_000, "usage": "rarely" } })).unwrap();
    assert_eq!((&r["before"]["amount"], &r["sub"]["amount"], &r["sub"]["usage"], &r["sub"]["next_payment"]), (&json!(17_000), &json!(18_000), &json!("rarely"), &json!("2027-01-04")));
    let r = tool(&app, RATE, json!({ "action": "set", "currency": "USD", "rate": 1_400 })).unwrap();
    assert_eq!((&r["before"], &r["rate"]), (&Value::Null, &json!(1400.0)));
    assert_eq!(tool(&app, RATE, json!({ "action": "remove", "currency": "USD" })).unwrap()["before"], 1400.0);
    let r = edit(&app, json!({ "action": "decide", "ids": [1], "to": "cancelled" })).unwrap();
    assert_eq!((&r["less_a_year"], &r["subs"][0]["cancelled_on"]), (&json!(216_000), &json!(TODAY)));
}

#[test]
fn gives_an_assistant_the_same_numbers() {
    let app = tour();
    let r = tool(&app, OVERVIEW, json!({})).unwrap();
    assert_eq!((&r["a_month"], &r["a_year"], &r["a_month_more_after_trials"], &r["sample"]), (&json!(177_617), &json!(2_131_400), &json!(14_900), &json!(11)));
    assert_eq!((&r["next_7_days"]["count"], &r["next_7_days"]["sum"], &r["next_30_days"]["count"], &r["next_30_days"]["sum"]), (&json!(4), &json!(89_400), &json!(13), &json!(276_600)));
    assert_eq!((&r["next_12_months"][3]["sum"], &r["largest_month"], &r["saved_by_cancelling"]), (&json!(227_600), &json!("2027-01"), &json!({ "a_year": 276_000, "so_far": 46_000 })));
    assert_eq!((r["worth_a_look"].as_array().unwrap().len(), &r["overlaps"]), (4, &json!([])));
    call(&app, "review.run", json!({}));
    let r = tool(&app, OVERVIEW, json!({})).unwrap();
    assert_eq!(r["overlaps"][1], json!({ "job": "영상", "ids": [2, 4] }));

    let list = |args: Value| tool(&app, LIST, args);
    assert_eq!(list(json!({ "status": "cancelled" })).unwrap()["subs"][0]["saved_so_far"], 46_000);
    assert_eq!(list(json!({ "category": "video", "text": "무비" })).unwrap()["subs"].as_array().unwrap().len(), 1);
    assert!(list(json!({ "status": "ended" })).unwrap_err().contains("to_cancel"));
    let many: Vec<Value> = (0..60).map(|n| json!({ "name": format!("많은 것 {n}"), "amount": 1 })).collect();
    for _ in 0..2 {
        edit(&app, json!({ "action": "add", "subs": many, "allow_duplicate": true })).unwrap();
    }
    assert_eq!((list(json!({})).unwrap()["subs"].as_array().unwrap().len(), &list(json!({})).unwrap()["more"]), (100, &json!(31)));
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = eight();
    let args = json!({ "action": "delete", "ids": [1, 2, 3, 4, 5, 6, 7] });
    assert!(edit(&app, args.clone()).unwrap_err().contains("approval"));
    let card = tools::card(&app, EDIT, &args, "ko").unwrap();
    assert_eq!((&card["title"], &card["rows"][0]["value"]), (&json!("구독 지우기"), &json!("7")));
    let named = card["rows"][1]["value"].as_str().unwrap();
    assert!(named.starts_with("튼튼헬스 · 55,000원 · 매월\n") && named.lines().count() == 6 && named.ends_with("2개 더"), "{named}");
    call(&app, "subs.usage", json!({ "id": 3, "usage": "often" }));
    let with = |stamp: &Value| tools::call(&app, EDIT, &args, Some(stamp), false);
    assert!(with(&card["stamp"]).unwrap_err().1.contains("changed after"));
    assert_eq!(state(&app)["subs"].as_array().unwrap().len(), 8);
    assert_eq!(approved(&app, EDIT, &args).unwrap()["removed"].as_array().unwrap().len(), 7);

    let to = json!({ "action": "set_currency", "currency": "USD" });
    assert_eq!(tools::card(&app, SETTINGS, &to, "ko").unwrap()["rows"][1]["value"], "없어요");
    tool(&app, RATE, json!({ "action": "set", "currency": "USD", "rate": 1_400.5 })).unwrap();
    let card = tools::card(&app, SETTINGS, &to, "ko").unwrap();
    assert_eq!((&card["rows"][0]["value"], &card["rows"][1]["value"]), (&json!("KRW → USD"), &json!("1 USD = 1400.5 KRW")));
    assert_eq!(approved(&app, SETTINGS, &to).unwrap()["rates_removed"][0]["currency"], "USD");
    assert_eq!(state(&app)["currency"], "USD");

    let app = tour();
    let clear = json!({ "action": "clear" });
    assert_eq!(tools::card(&app, SAMPLE, &clear, "ko").unwrap()["rows"][0]["value"], "11");
    assert_eq!(approved(&app, SAMPLE, &clear).unwrap()["removed"], 11);
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let server = Server(tour());
    let list = server.handle(&json!({ "id": 1, "method": "tools/list" })).unwrap();
    let list = list["result"]["tools"].as_array().unwrap();
    assert!(list.iter().all(|t| t["ask"].is_null() && t["covers"].is_null()));
    let actions = |name: &str| list.iter().find(|t| t["name"] == name).map(|t| t["inputSchema"]["properties"]["action"]["enum"].clone());
    assert_eq!((actions(EDIT), actions(RATE), actions(SAMPLE)), (Some(json!(["add", "update", "decide"])), Some(json!(["set", "remove"])), Some(json!(["load"]))));
    assert_eq!(actions(SETTINGS), None, "all it does needs a card");
    for (name, args) in [(EDIT, json!({ "action": "delete", "ids": [1] })), (SETTINGS, json!({ "action": "set_currency", "currency": "USD" })), (SAMPLE, json!({ "action": "clear" }))] {
        let r = server.call(name, &args);
        assert!(r["isError"] == true && r["content"][0]["text"].as_str().unwrap().contains("inside the app"), "{name}: {r}");
    }
    assert!(server.call(OVERVIEW, &json!({}))["content"][1]["text"].as_str().unwrap().contains("\"currency\":\"KRW\""));
    assert!(server.handle(&json!({ "method": "notifications/initialized" })).is_none());
}

#[test]
fn every_part_of_the_screen_and_the_storage_is_declared() {
    let app = new();
    let told = app.handle("activate", &json!({ "host": { "data_dir": app.env().data, "db_path": app.env().db, "lang": "ko" } })).unwrap();
    let covered: Vec<&str> = told["tools"].as_array().unwrap().iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    for m in METHODS {
        assert!(covered.contains(&m) != told["left_out"][m].is_string(), "{m} is either covered or left out");
    }
    assert!(covered.iter().copied().chain(told["left_out"].as_object().unwrap().keys().map(String::as_str)).all(|m| METHODS.contains(&m)));
    assert_eq!(told["asks"], json!(["subs.delete", "currency.set", "sample.clear"]));
    let tables = db::all(&app.db().unwrap(), "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name", [], |r| r.get::<_, String>(0)).unwrap();
    let mut named: Vec<&String> = told["data"].as_object().unwrap().keys().collect();
    named.sort();
    assert_eq!(named, tables.iter().collect::<Vec<_>>());
}

#[test]
fn says_what_is_wrong_and_changes_nothing() {
    let app = eight();
    let before = state(&app);
    let add = |sub: Value| json!({ "action": "add", "subs": [{ "name": "빵", "amount": 1 }, sub] });
    let set = |set: Value| json!({ "action": "update", "id": 1, "set": set });
    for (name, args, says) in [
        (OVERVIEW, json!({ "month": "2026-12" }), "takes nothing, not `month`"),
        (LIST, json!({ "status": "ended" }), "`status` must be one of: active, to_cancel, cancelled"),
        (LIST, json!({ "text": 3 }), "`text` must be a text"),
        (LIST, json!({ "limit": 3 }), "does not take `limit`"),
        ("subscriptions_month_payments", json!({ "month": "2027-01", "sample": true }), "does not take `sample`"),
        (EDIT, add(json!({ "name": "a" })), "`subs[1]` needs `amount`"),
        (EDIT, add(json!({ "name": "a", "amount": null })), "`subs[1]` needs `amount`"),
        (EDIT, add(json!({ "name": "a", "amount": "5000" })), "`subs[1].amount` must be a number"),
        (EDIT, add(json!({ "name": "a", "amount": 1.5 })), "Subscription 2: `amount` must be above 0, with no more decimals"),
        (EDIT, add(json!({ "name": "a", "amount": 1, "date": TODAY })), "`subs[1]` does not take `date`"),
        (EDIT, add(json!({ "name": "a", "amount": 1, "category": "pets" })), "video, music"),
        (EDIT, add(json!({ "name": "a", "amount": 1, "every": "2" })), "`subs[1].every` must be a whole number"),
        (EDIT, add(json!({ "name": "a", "amount": 1, "every": 100 })), "`subs[1].every` must be from 1 to 99"),
        (EDIT, add(json!({ "name": "a", "amount": 1, "autorenew": "false" })), "`subs[1].autorenew` must be true or false"),
        (EDIT, add(json!({ "name": "a", "amount": 1, "remind": 5 })), "`subs[1].remind` must be one of: 0, 1, 3"),
        (EDIT, add(json!({ "name": "가".repeat(41), "amount": 1 })), "`subs[1].name` must have at most 40 characters"),
        (EDIT, add(json!({ "name": "a", "amount": 1, "trial": true })), "first payment"),
        (EDIT, add(json!({ "name": "a", "amount": 1, "next_payment": "내일" })), "`next_payment` must be a real day"),
        (EDIT, add(json!("빵")), "`subs[1]` must be an object"),
        (EDIT, json!({ "action": "add", "subs": [] }), "`subs` must hold 1 to 60"),
        (EDIT, json!({ "action": "add", "subs": [{ "name": "a", "amount": 1 }], "allow_duplicate": "false" }), "`allow_duplicate` must be true or false"),
        (EDIT, set(json!({ "usage": "daily" })), "`set.usage` must be one of: often, sometimes"),
        (EDIT, set(json!({ "autorenew": null })), "`set.autorenew` must be true or false"),
        (EDIT, set(json!({ "status": "cancelled" })), "`set` does not take `status`"),
        (EDIT, set(json!({})), "`update` needs `set`"),
        (EDIT, json!({ "action": "update", "id": "1", "set": { "amount": 1 } }), "`id` must be a whole number"),
        (EDIT, json!({ "action": "update", "id": 77, "set": { "usage": "often" } }), "No subscription 77"),
        (EDIT, json!({ "action": "decide", "ids": [1], "to": "gone" }), "keep, to_cancel"),
        (EDIT, json!({ "action": "decide", "ids": [1], "to": "cancelled", "cancelled_on": "2026-12-30" }), "not after today"),
        (EDIT, json!({ "action": "decide", "ids": [1], "to": "to_cancel", "cancelled_on": TODAY }), "only with `to` `cancelled`"),
        (EDIT, json!({ "action": "decide", "ids": (1..22).collect::<Vec<_>>(), "to": "keep" }), "1 to 20"),
        (EDIT, json!({ "action": "delete", "ids": [1, "2"] }), "`ids[1]` must be a whole number"),
        (EDIT, json!({ "action": "set_rate", "currency": "USD", "rate": 1 }), "`action` must be one of: add, update, decide, delete"),
        (RATE, json!({ "action": "set", "currency": "USD" }), "needs `rate`"),
        (RATE, json!({ "action": "set", "currency": "USD", "rate": "1400" }), "`rate` must be a number"),
        (RATE, json!({ "action": "set", "currency": "USD", "rate": 0 }), "above 0"),
        (RATE, json!({ "action": "set", "currency": "KRW", "rate": 1 }), "main currency"),
        (RATE, json!({ "action": "set", "currency": "XYZ", "rate": 1 }), "`currency` must be one of"),
        (RATE, json!({ "action": "remove", "currency": "USD", "rate": 1 }), "does not take `rate`"),
        (RATE, json!({ "action": "remove", "currency": "USD" }), "no rate for USD"),
        (SETTINGS, json!({ "action": "set_currency", "currency": "KRW" }), "KRW already"),
        (SAMPLE, json!({ "action": "load", "id": 1 }), "takes nothing"),
        (SAMPLE, json!({ "action": "clear" }), "no sample"),
    ] {
        let said = tool(&app, name, args.clone()).unwrap_err();
        assert!(said.contains(says), "{name} {args}: {said}");
    }
    let taken = tool(&app, SAMPLE, json!({ "action": "load" })).unwrap_err();
    assert!(!taken.starts_with("error."), "{taken}");
    assert_eq!(state(&app), before);
}

#[test]
fn null_leaves_a_field_of_a_new_one_out_and_empties_one_that_is_there() {
    let app = new();
    let new = json!({ "name": "책방", "amount": 9_900, "note": null, "autorenew": null, "next_payment": null, "usage": null });
    let r = edit(&app, json!({ "action": "add", "subs": [new], "allow_duplicate": null })).unwrap();
    assert_eq!((&r["added"][0]["autorenew"], &r["added"][0]["next_payment"]), (&json!(true), &Value::Null));
    let set = |set: Value| edit(&app, json!({ "action": "update", "id": 1, "set": set })).unwrap()["sub"].clone();
    set(json!({ "next_payment": "2027-01-31", "usage": "often" }));
    let sub = set(json!({ "next_payment": null, "usage": null }));
    assert_eq!((&sub["next_payment"], &sub["usage"], &sub["amount"]), (&Value::Null, &Value::Null, &json!(9_900)));
}

#[test]
fn notes_the_day_something_was_cancelled() {
    let app = eight();
    let decide = |more: Value| {
        let mut args = json!({ "action": "decide", "ids": [1], "to": "cancelled" });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        edit(&app, args).unwrap()["subs"][0]["cancelled_on"].clone()
    };
    assert_eq!(decide(json!({ "cancelled_on": "2026-11-20" })), "2026-11-20");
    assert_eq!(decide(json!({})), "2026-11-20", "said again, the day stays");
    assert_eq!(decide(json!({ "cancelled_on": "2026-12-01" })), "2026-12-01");
}

#[test]
fn reads_the_rates_and_the_main_currency() {
    let app = eight();
    one(&app, json!({ "name": "그림 도구", "amount": "12.50", "currency": "USD" }));
    assert_eq!(tool(&app, RATES, json!({})).unwrap(), json!({ "currency": "KRW", "rates": [{ "currency": "USD", "rate": null, "used": true }] }));
    tool(&app, RATE, json!({ "action": "set", "currency": "USD", "rate": 1_400 })).unwrap();
    tool(&app, RATE, json!({ "action": "set", "currency": "JPY", "rate": 9.5 })).unwrap();
    let rates = tool(&app, RATES, json!({})).unwrap()["rates"].clone();
    assert!(rates.as_array().unwrap().contains(&json!({ "currency": "USD", "rate": 1400.0, "used": true })) && rates.as_array().unwrap().contains(&json!({ "currency": "JPY", "rate": 9.5, "used": false })), "{rates}");
}

#[test]
fn other_plugins_get_the_payments_of_one_month_without_the_sample() {
    let app = eight();
    let month = |app: &App, month: &str| call(app, "subscriptions_month_payments", json!({ "month": month }))["result"].clone();
    let january = month(&app, "2027-01");
    assert_eq!((&january["month"], january["rows"].as_array().unwrap().len()), (&json!("2027-01"), 8));
    let gym = id(&app, "튼튼헬스");
    assert_eq!(january["rows"][0], json!({ "id": format!("{gym}:2027-01-01"), "name": "튼튼헬스", "date": "2027-01-01", "amount": 55_000, "currency": "KRW" }));
    call(&app, "clock.set", json!({ "today": "2027-01-20" }));
    assert_eq!(month(&app, "2027-01")["rows"], january["rows"], "payments of this month that are past stay");
    call(&app, "subs.decide", json!({ "ids": [gym], "to": "cancelled" }));
    assert_eq!(month(&app, "2027-01")["rows"].as_array().unwrap().len(), 7);
    assert_eq!(month(&tour(), "2027-01")["rows"], json!([]));
}

#[test]
fn gives_the_payments_only_through_a_tool_that_reads() {
    let app = eight();
    let given = app.handle("activate", &json!({ "host": { "data_dir": app.env().data, "db_path": app.env().db, "lang": "ko" } })).unwrap();
    for name in tools::GIVES {
        assert!(given["methods"].as_array().unwrap().contains(&json!(name)), "{name}");
        let tool = given["tools"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
    }
    assert!(!given["methods"].as_array().unwrap().contains(&json!("share.month_payments")));
    assert_eq!(call(&app, "subscriptions_month_payments", json!({ "month": "2027-01" }))["summary"], "8 payments in 2027-01.");
    assert_eq!(fails(&app, "subscriptions_month_payments", json!({ "month": "1월" })), "`month` must be YYYY-MM");
    assert!(fails(&app, "subscriptions_month_payments", json!({})).contains("needs `month`"));
}
