use crate::app::App;
use crate::ask::Receipt;
use crate::lines::{Match, Target, match_receipt};
use crate::receipts::settle_read;
use crate::rpc::USER_ERROR;
use crate::{dates, limits, money};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use std::sync::Arc;

fn app() -> Arc<App> {
    App::test("ko")
}

fn call(app: &App, name: &str, args: Value) -> Value {
    app.call(name, &args).unwrap_or_else(|e| panic!("{name} {args}: {e:?}"))
}

fn fails(app: &App, name: &str, args: Value) -> String {
    let e = app.call(name, &args).expect_err(name);
    assert_eq!(e.0, USER_ERROR);
    e.1
}

fn state(app: &App) -> Value {
    call(app, "state", json!({}))
}

fn find<'a>(s: &'a Value, list: &str, key: &str, value: impl Into<Value>) -> &'a Value {
    let value = value.into();
    s[list].as_array().unwrap().iter().find(|x| x[key] == value).unwrap_or_else(|| panic!("no {key} {value} in {list}"))
}

#[test]
fn the_sample_adds_up() {
    let app = app();
    assert_eq!(state(&app)["first"], true);
    assert_eq!(call(&app, "sample.load", json!({})), json!({ "added": true }));
    let s = state(&app);
    let r = find(&s, "reports", "title", "회의·이동 경비");
    assert_eq!((&r["total"], &r["refund"], &r["over"]), (&json!(89_100), &json!(66_600), &json!(22_500)));
    assert_eq!((&r["violations"], &r["odd"], &r["state"]), (&json!(3), &json!(1), &json!("review")));
    let r = find(&s, "reports", "title", "내 경비");
    assert_eq!((&r["total"], &r["violations"], &r["odd"]), (&json!(37_100), &json!(0), &json!(0)));
    let r = find(&s, "reports", "title", "영업팀 경비");
    assert_eq!((&r["total"], &r["violations"], &r["odd"]), (&json!(70_300), &json!(0), &json!(0)));
    let j = call(&app, "journal", json!({ "exported": "no" }));
    assert_eq!((&j["n"], &j["debit"], &j["credit"]), (&json!(5), &json!(70_300), &json!(70_300)));
    let tax: i64 = j["rows"].as_array().unwrap().iter().flat_map(|r| r["debit"].as_array().unwrap()).filter(|d| d["what"] == "vat").map(|d| d["amount"].as_i64().unwrap()).sum();
    assert_eq!(tax, 3_391);
    let loose: Vec<&Value> = s["expenses"].as_array().unwrap().iter().filter(|e| e["state"] == "loose").collect();
    assert_eq!(loose.len(), 3);
    assert_eq!(loose.iter().filter(|e| e["violations"][0]["kind"] == "duplicate").count(), 2);
    call(&app, "sample.clear", json!({}));
    let s = state(&app);
    assert_eq!((&s["first"], &s["sample"]), (&json!(true), &json!(false)));
    assert_eq!(s["policy"]["max"]["on"], false);
    assert!(s["categories"].as_array().unwrap().iter().all(|c| c["limit_kind"] == "none" && c["need_memo"] == false));
    assert_eq!(s["people"].as_array().unwrap().len(), 1);
}

fn add(app: &App, more: Value) -> i64 {
    let mut args = json!({ "amount": 10_000, "shop": "가온상회", "date": "2026-12-01", "method": "personal_card" });
    args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    call(app, "expense.save", args)["id"].as_i64().unwrap()
}

fn expense(app: &App, id: i64) -> Value {
    find(&state(app), "expenses", "id", id).clone()
}

fn rev(app: &App, list: &str, id: i64) -> i64 {
    find(&state(app), list, "id", id)["rev"].as_i64().unwrap()
}

fn change(app: &App, id: i64, more: Value) -> Value {
    let mut args = json!({ "id": id, "rev": rev(app, "expenses", id) });
    args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    call(app, "expense.save", args)
}

fn category(app: &App, name: &str, rules: Value) -> i64 {
    let id = find(&state(app), "categories", "full", name)["id"].as_i64().unwrap();
    let mut args = json!({ "id": id, "rev": rev(app, "categories", id) });
    args.as_object_mut().unwrap().extend(rules.as_object().unwrap().clone());
    assert_eq!(call(app, "category.save", args)["id"], id);
    id
}

fn policy(app: &App, change: Value) {
    let mut args = json!({ "rev": state(app)["policy"]["rev"] });
    args.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
    assert!(call(app, "policy.save", args)["rev"].is_i64());
}

fn person(app: &App, name: &str, inside: bool) -> i64 {
    call(app, "person.save", json!({ "name": name, "inside": inside }))["id"].as_i64().unwrap()
}

fn report(app: &App, ids: &[i64]) -> i64 {
    call(app, "report.create", json!({ "expenses": ids }))["id"].as_i64().unwrap()
}

fn kinds(e: &Value, list: &str) -> Vec<String> {
    e[list].as_array().unwrap().iter().map(|v| v["kind"].as_str().unwrap().to_string()).collect()
}

fn counted(e: &Value) -> Vec<i64> {
    e["attendees"].as_array().unwrap().iter().map(|a| a["counted"].as_i64().unwrap()).collect()
}

fn lines(app: &App, rows: Value) -> Value {
    call(app, "table.save", json!({ "to": "cards", "rows": rows }))
}

#[test]
fn tax_inside_an_amount() {
    for (amount, tax) in [(50_000, 4_545), (12_000, 1_091), (11_000, 1_000), (25_200, 2_291), (5, 0), (6, 1), (0, 0), (-11, 0)] {
        assert_eq!(money::vat(amount, 10), tax, "{amount}");
    }
    assert_eq!(money::vat(11_000, 0), 0);
    assert_eq!(money::vat(money::MOST, 10), 90_909_090_909);
}

#[test]
fn tax_on_the_way_in() {
    let app = app();
    let id = add(&app, json!({ "amount": 12_000 }));
    assert_eq!(expense(&app, id)["vat"], 1_091);
    let all = add(&app, json!({ "amount": 700, "vat": 700 }));
    assert_eq!((&expense(&app, all)["vat"], &expense(&app, all)["vat_manual"]), (&json!(700), &json!(true)));
    assert_eq!(fails(&app, "expense.save", json!({ "amount": 700, "vat": 701, "shop": "a", "date": "2026-12-01", "method": "cash" })), "error.vat_over");
    change(&app, id, json!({ "amount": 22_000 }));
    assert_eq!(expense(&app, id)["vat"], 2_000);
    change(&app, id, json!({ "vat": 1_500 }));
    change(&app, id, json!({ "amount": 33_000 }));
    assert_eq!(expense(&app, id)["vat"], 1_500);
    change(&app, id, json!({ "vat_manual": false }));
    assert_eq!(expense(&app, id)["vat"], 3_000);
    let company = add(&app, json!({ "amount": 11_000, "method": "corp" }));
    assert_eq!((&expense(&app, company)["vat"], &expense(&app, company)["refund"]), (&json!(0), &json!(false)));
}

#[test]
fn money_from_abroad() {
    assert_eq!(money::exchange(4_250, "USD", "1450.3", "KRW"), Some(61_638));
    assert_eq!(money::exchange(1, "JPY", "0.0001", "KRW"), Some(0));
    assert_eq!(money::rate_text("01450.30").as_deref(), Some("1450.3"));
    assert_eq!((money::rate_text("0"), money::rate_text("-1"), money::rate_text("a"), money::rate_text("")), (None, None, None, None));
    let app = app();
    let args = |rate: Value| json!({ "amount": 4_250, "currency": "USD", "rate": rate, "shop": "a", "date": "2026-12-01", "method": "cash" });
    let id = call(&app, "expense.save", args(json!("1450.3")))["id"].as_i64().unwrap();
    assert_eq!((&expense(&app, id)["base"], &expense(&app, id)["vat"]), (&json!(61_638), &json!(0)));
    for rate in [Value::Null, json!("0"), json!("-3"), json!("")] {
        assert_eq!(fails(&app, "expense.save", args(rate)), "error.need_rate");
    }
    assert_eq!(fails(&app, "expense.save", json!({ "amount": 1, "currency": "JPY", "rate": "0.001", "shop": "a", "date": "2026-12-01", "method": "cash" })), "error.zero_base");
    assert_eq!(fails(&app, "expense.save", json!({ "amount": 1, "currency": "XXX", "shop": "a", "date": "2026-12-01", "method": "cash" })), "error.bad_currency");
}

#[test]
fn equal_parts() {
    assert_eq!(money::split(14_000, 2), [7_000, 7_000]);
    assert_eq!(money::split(41_600, 4), [10_400; 4]);
    assert_eq!(money::split(23_999, 3), [8_000, 8_000, 7_999]);
    assert_eq!(money::split(2, 4), [1, 1, 0, 0]);
    assert_eq!(money::alike_parts(61_638, &[1_000, 3_250]).iter().sum::<i64>(), 61_638);
}

#[test]
fn limit_for_each() {
    let app = app();
    let c = category(&app, "회의비", json!({ "limit_kind": "each", "limit": 8_000 }));
    let (p, q) = (person(&app, "가", true), person(&app, "나나", true));
    let me = state(&app)["people"][0]["id"].clone();
    let one = add(&app, json!({ "amount": 9_900, "category": c }));
    let three = add(&app, json!({ "amount": 35_400, "category": c, "attendees": [me, p, q], "shop": "b" }));
    let two = add(&app, json!({ "amount": 25_200, "category": c, "attendees": [me, p], "shop": "c" }));
    for (id, n) in [(one, 8_000), (three, 24_000), (two, 16_000)] {
        assert_eq!(expense(&app, id)["refund_amount"], n);
        assert_eq!(kinds(&expense(&app, id), "violations"), ["each"]);
    }
    let r = report(&app, &[one, three, two]);
    let r = find(&state(&app), "reports", "id", r).clone();
    assert_eq!((&r["total"], &r["refund"], &r["over"]), (&json!(70_500), &json!(48_000), &json!(22_500)));
    let exact = add(&app, json!({ "amount": 8_000, "category": c, "shop": "d" }));
    assert!(kinds(&expense(&app, exact), "violations").is_empty());
    let uneven = add(&app, json!({ "amount": 23_999, "category": c, "attendees": [me, p, q], "shop": "e" }));
    assert!(kinds(&expense(&app, uneven), "violations").is_empty());
    category(&app, "회의비", json!({ "limit": 0 }));
    assert_eq!((&expense(&app, exact)["refund_amount"], kinds(&expense(&app, exact), "violations")), (&json!(0), vec!["each".to_string()]));
}

#[test]
fn limits_of_a_day_and_a_month() {
    let app = app();
    let c = category(&app, "교통비 - 택시", json!({ "limit_kind": "day", "limit": 10_000 }));
    let ids: Vec<i64> = [(7_000, "01:00"), (5_000, "09:00"), (2_000, "")].iter().map(|(n, t)| add(&app, json!({ "amount": n, "time": t, "category": c, "shop": format!("가{t}") }))).collect();
    assert_eq!(ids.iter().map(|id| counted(&expense(&app, *id))[0]).collect::<Vec<_>>(), [7_000, 3_000, 0]);
    let next = add(&app, json!({ "amount": 10_000, "date": "2026-12-02", "category": c }));
    assert!(kinds(&expense(&app, next), "violations").is_empty());

    let app = self::app();
    let c = category(&app, "교통비 - 택시", json!({ "limit_kind": "month", "limit": 100_000 }));
    let me = state(&app)["people"][0]["id"].clone();
    let others: Vec<i64> = ["가", "나나", "다"].iter().map(|n| person(&app, n, true)).collect();
    add(&app, json!({ "amount": 99_614, "category": c, "date": "2026-11-30", "shop": "x" }));
    add(&app, json!({ "amount": 99_614, "category": c, "date": "2026-12-01", "shop": "y" }));
    let shared = add(&app, json!({ "amount": 41_600, "category": c, "date": "2026-12-31", "attendees": [me, others[0], others[1], others[2]] }));
    let e = expense(&app, shared);
    assert_eq!(counted(&e), [386, 10_400, 10_400, 10_400]);
    assert_eq!((&e["refund_amount"], kinds(&e, "violations")), (&json!(31_586), vec!["month".to_string()]));
    let january = add(&app, json!({ "amount": 100_000, "category": c, "date": "2027-01-01" }));
    assert!(kinds(&expense(&app, january), "violations").is_empty());
}

#[test]
fn who_takes_from_a_limit_first() {
    let app = app();
    let c = category(&app, "교통비 - 택시", json!({ "limit_kind": "month", "limit": 10_000 }));
    let loose = add(&app, json!({ "amount": 4_000, "date": "2026-12-01", "category": c }));
    let sent = add(&app, json!({ "amount": 6_000, "date": "2026-12-05", "category": c, "shop": "b" }));
    let r = report(&app, &[sent]);
    call(&app, "report.submit", json!({ "id": r }));
    assert_eq!((counted(&expense(&app, sent)), counted(&expense(&app, loose))), (vec![6_000], vec![4_000]));
    let company = add(&app, json!({ "amount": 7_000, "date": "2026-12-20", "category": c, "method": "corp", "shop": "c" }));
    assert_eq!((counted(&expense(&app, company)), counted(&expense(&app, sent)), counted(&expense(&app, loose))), (vec![7_000], vec![3_000], vec![0]));
    assert!(kinds(&expense(&app, company), "violations").is_empty());
    let more = add(&app, json!({ "amount": 5_000, "date": "2026-12-21", "category": c, "method": "corp", "shop": "d" }));
    assert_eq!((counted(&expense(&app, more)), kinds(&expense(&app, more), "violations")), (vec![5_000], vec!["month".to_string()]));
    assert_eq!(counted(&expense(&app, sent)), [0]);
    // Approved: what counted then stays, and comes off first.
    call(&app, "expense.trash", json!({ "ids": [company, more] }));
    call(&app, "report.approve", json!({ "ids": [r] }));
    call(&app, "expense.restore", json!({ "ids": [company] }));
    assert_eq!(counted(&expense(&app, sent)), [6_000]);
    assert_eq!(kinds(&expense(&app, company), "violations"), ["month"]);
}

#[test]
fn how_much_of_a_limit_is_used() {
    let app = app();
    let me = state(&app)["people"][0]["id"].clone();
    let c = category(&app, "교통비 - 택시", json!({ "limit_kind": "month", "limit": 100_000 }));
    for (n, shop) in [(61_800, "a"), (35_500, "b"), (121_300, "c")] {
        add(&app, json!({ "amount": n, "shop": shop, "category": c }));
    }
    let u = call(&app, "usage", json!({ "person": me, "category": c, "on": "2026-12-15" }));
    assert_eq!((&u["used"], &u["left"], &u["over"], &u["open"]), (&json!(218_600), &json!(0), &json!(118_600), &json!(218_600)));
    assert_eq!((&u["from"], &u["to"], u["rows"].as_array().unwrap().len()), (&json!("2026-12-01"), &json!("2026-12-31"), 3));
    let u = call(&app, "usage", json!({ "person": me, "category": c, "on": "2028-02-10" }));
    assert_eq!((&u["to"], &u["left"]), (&json!("2028-02-29"), &json!(100_000)));
    category(&app, "교통비 - 택시", json!({ "limit": 200_000 }));
    let app = self::app();
    let c = category(&app, "교통비 - 택시", json!({ "limit_kind": "month", "limit": 200_000 }));
    for (n, shop) in [(77_000, "a"), (46_200, "b"), (30_800, "c")] {
        add(&app, json!({ "amount": n, "shop": shop, "category": c }));
    }
    let u = call(&app, "usage", json!({ "person": state(&app)["people"][0]["id"], "category": c, "on": "2026-12-15" }));
    assert_eq!((&u["used"], &u["left"], &u["over"]), (&json!(154_000), &json!(46_000), &json!(0)));
}

#[test]
fn refund_by_hand() {
    let app = app();
    let c = category(&app, "회의비", json!({ "limit_kind": "each", "limit": 8_000 }));
    let id = add(&app, json!({ "amount": 9_900, "category": c }));
    let args = |n: i64| json!({ "id": id, "rev": rev(&app, "expenses", id), "refund_manual": n });
    assert_eq!(fails(&app, "expense.save", args(8_001)), "error.bad_refund");
    assert_eq!(fails(&app, "expense.save", args(-1)), "error.bad_refund");
    call(&app, "expense.save", args(5_000));
    assert_eq!(expense(&app, id)["refund_amount"], 5_000);
    category(&app, "회의비", json!({ "limit": 3_000 }));
    assert_eq!(expense(&app, id)["refund_amount"], 3_000);
    let done = change(&app, id, json!({ "amount": 9_000 }));
    assert_eq!(done["notes"], json!(["saved_note.refund_reset"]));
    assert_eq!(expense(&app, id)["refund_manual"], Value::Null);
    change(&app, id, json!({ "refund": false }));
    assert_eq!(expense(&app, id)["refund_amount"], 0);
}

#[test]
fn hours() {
    for (time, ok) in [("23:40", true), ("02:10", true), ("12:00", false), ("21:00", true), ("06:00", true), ("06:01", false)] {
        assert_eq!(limits::in_hours(time, "21:00", "06:00"), ok, "{time}");
    }
    assert!(limits::in_hours("14:00", "11:00", "14:00") && !limits::in_hours("14:01", "11:00", "14:00"));
    let app = app();
    let c = category(&app, "식대비 - 야근", json!({ "from": "21:00", "to": "06:00" }));
    let args = json!({ "id": c, "rev": rev(&app, "categories", c), "to": "21:00" });
    assert_eq!(fails(&app, "category.save", args), "error.need_hours");
    let id = add(&app, json!({ "category": c, "time": "12:00" }));
    assert_eq!(kinds(&expense(&app, id), "violations"), ["hours"]);
    change(&app, id, json!({ "time": "" }));
    let e = expense(&app, id);
    assert!(kinds(&e, "violations").is_empty() && e["notes"].as_array().unwrap().contains(&json!("no_time")));
    // Inside the hours of its category it is no odd hour.
    change(&app, id, json!({ "time": "23:40" }));
    assert!(kinds(&expense(&app, id), "odd").is_empty());
}

#[test]
fn days_to_file() {
    assert_eq!(limits::days_between("2026-12-24", "2026-12-31", false), 7);
    assert_eq!(limits::days_between("2026-12-24", "2026-12-31", true), 5);
    assert_eq!(limits::days_between("2026-12-31", "2026-12-31", false), 0);
    assert_eq!(limits::days_between("2027-01-05", "2026-12-31", true), 0);
    for (from, to) in [("2026-01-03", "2026-12-31"), ("2026-02-27", "2026-03-02"), ("2026-12-26", "2026-12-27")] {
        let (a, b) = (dates::parse(from).unwrap(), dates::parse(to).unwrap());
        assert_eq!(limits::days_between(from, to, true), (a + 1..=b).filter(|n| dates::weekday(*n) < 5).count() as i64);
    }
    let app = app();
    app.change_env(|e| e.today = "2026-12-31".into());
    policy(&app, json!({ "expiry": { "on": true, "days": 5 } }));
    let id = add(&app, json!({ "date": "2026-12-24" }));
    let r = report(&app, &[id]);
    assert_eq!(call(&app, "report.check", json!({ "id": r }))["blocks"][0]["kind"], "expired");
    assert_eq!(fails(&app, "report.submit", json!({ "id": r })), "error.blocked");
    policy(&app, json!({ "expiry": { "weekdays": true } }));
    call(&app, "report.submit", json!({ "id": r }));
    let args = |days: i64| json!({ "rev": state(&app)["policy"]["rev"], "expiry": { "on": true, "days": days } });
    assert_eq!((fails(&app, "policy.save", args(0)), fails(&app, "policy.save", args(366))), ("error.need_days".into(), "error.need_days".into()));
}

#[test]
fn receipts_that_are_needed() {
    let app = app();
    policy(&app, json!({ "receipt_min": { "on": true, "amount": 30_000 } }));
    let (at, below) = (add(&app, json!({ "amount": 30_000 })), add(&app, json!({ "amount": 29_999 })));
    assert_eq!((kinds(&expense(&app, at), "violations"), kinds(&expense(&app, below), "violations")), (vec!["receipt".to_string()], vec![]));
    let c = category(&app, "기타", json!({ "receipt": "none" }));
    change(&app, at, json!({ "category": c }));
    assert!(kinds(&expense(&app, at), "violations").is_empty());
    category(&app, "기타", json!({ "receipt": "need" }));
    change(&app, below, json!({ "category": c }));
    assert_eq!(kinds(&expense(&app, below), "violations"), ["receipt"]);
    lines(&app, json!([{ "shop": "나루상회", "date": "2026-12-03", "amount": "50000", "approval_no": "777", "last4": "1234" }]));
    let line = state(&app)["lines"][0]["id"].clone();
    let paid = call(&app, "line.convert", json!({ "ids": [line] }))["ids"][0].as_i64().unwrap();
    assert!(kinds(&expense(&app, paid), "violations").is_empty());
    policy(&app, json!({ "real_receipt": { "on": true } }));
    assert_eq!(kinds(&expense(&app, paid), "violations"), ["real_receipt"]);
    call(&app, "receipt.attach", json!({ "expense": paid, "files": [{ "name": "a.png", "b64": PNG }] }));
    assert!(kinds(&expense(&app, paid), "violations").is_empty());
    policy(&app, json!({ "real_receipt": { "on": false }, "receipt_min": { "amount": 0 } }));
    let small = add(&app, json!({ "amount": 1, "shop": "z" }));
    assert_eq!(kinds(&expense(&app, small), "violations"), ["receipt"]);
}

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

#[test]
fn guests_through_a_year() {
    let app = app();
    policy(&app, json!({ "guest_year": { "on": true, "amount": 300_000 } }));
    let guest = person(&app, "손님", false);
    let me = state(&app)["people"][0]["id"].clone();
    let a = add(&app, json!({ "amount": 600_000, "attendees": [me, guest], "date": "2026-01-01" }));
    assert!(kinds(&expense(&app, a), "violations").is_empty());
    let b = add(&app, json!({ "amount": 2, "attendees": [me, guest], "date": "2026-12-31" }));
    assert_eq!(expense(&app, b)["violations"][0]["person"], guest);
    call(&app, "expense.trash", json!({ "ids": [b] }));
    add(&app, json!({ "amount": 2, "attendees": [me, guest], "date": "2025-12-31" }));
    assert!(kinds(&expense(&app, a), "violations").is_empty());
}

#[test]
fn other_rules() {
    let app = app();
    policy(&app, json!({ "max": { "on": true, "amount": 500_000 } }));
    let (at, over) = (add(&app, json!({ "amount": 500_000 })), add(&app, json!({ "amount": 500_001 })));
    assert_eq!((kinds(&expense(&app, at), "violations"), kinds(&expense(&app, over), "violations")), (vec![], vec!["max".to_string()]));
    let c = category(&app, "접대비", json!({ "need_others": true, "need_memo": true }));
    let args = json!({ "id": at, "rev": rev(&app, "expenses", at), "category": c });
    assert_eq!(fails(&app, "expense.save", args), "error.need_memo");
    change(&app, at, json!({ "category": c, "memo": "재계약" }));
    assert_eq!(kinds(&expense(&app, at), "violations"), ["alone"]);
    let args = json!({ "rev": state(&app)["policy"]["rev"], "guest_year": { "on": true } });
    assert_eq!(fails(&app, "policy.save", args), "error.need_limit");
}

#[test]
fn twice_the_same() {
    let app = app();
    let a = add(&app, json!({ "shop": "(주)한빛 식당", "amount": 18_700 }));
    let b = add(&app, json!({ "shop": "한빛식당성수점", "amount": 18_700 }));
    let other = add(&app, json!({ "shop": "푸른식당", "amount": 18_700 }));
    assert_eq!(expense(&app, a)["violations"][0]["others"], json!([b]));
    assert!(kinds(&expense(&app, other), "violations").is_empty());
    call(&app, "expense.pair", json!({ "a": b, "b": a, "act": "keep" }));
    assert!(kinds(&expense(&app, a), "violations").is_empty());
    change(&app, b, json!({ "shop": "한빛식당" }));
    assert_eq!(kinds(&expense(&app, a), "violations"), ["duplicate"]);
    call(&app, "expense.trash", json!({ "ids": [b] }));
    assert!(kinds(&expense(&app, a), "violations").is_empty());
    // Two numbers: bought twice.
    let row = |no: &str| json!({ "shop": "마루전자", "date": "2026-12-03", "amount": "5,000", "approval_no": no, "last4": "1234" });
    lines(&app, json!([row("1"), row("2")]));
    let ids: Vec<Value> = state(&app)["lines"].as_array().unwrap().iter().map(|l| l["id"].clone()).collect();
    for id in call(&app, "line.convert", json!({ "ids": ids }))["ids"].as_array().unwrap() {
        assert!(kinds(&expense(&app, id.as_i64().unwrap()), "violations").is_empty());
    }
}

#[test]
fn merging_two() {
    let app = app();
    lines(&app, json!([{ "shop": "푸른서점", "date": "2026-12-03", "amount": "18700", "vat": "1700", "approval_no": "9", "last4": "1234" }]));
    let card = call(&app, "line.convert", json!({ "ids": [state(&app)["lines"][0]["id"]] }))["ids"][0].as_i64().unwrap();
    let typed = add(&app, json!({ "shop": "푸른서점 본점", "date": "2026-12-03", "amount": 18_700, "memo": "책" }));
    for id in [card, typed] {
        call(&app, "receipt.attach", json!({ "expense": id, "files": [{ "name": "a.png", "b64": PNG }] }));
    }
    let kept = call(&app, "expense.pair", json!({ "a": typed, "b": card, "act": "merge", "take": { "shop": "a", "memo": "a" } }))["id"].as_i64().unwrap();
    assert_eq!(kept, card);
    let e = expense(&app, card);
    assert_eq!((&e["shop"], &e["memo"], e["receipts"].as_array().unwrap().len(), &expense(&app, typed)["state"]), (&json!("푸른서점"), &json!("책"), 2, &json!("trash")));
    let other = add(&app, json!({}));
    let r = report(&app, &[other]);
    call(&app, "report.submit", json!({ "id": r }));
    assert_eq!(fails(&app, "expense.pair", json!({ "a": card, "b": other, "act": "merge" })), "error.pair_state");
}

#[test]
fn split_into_parts() {
    let app = app();
    let id = add(&app, json!({ "amount": 100_000 }));
    assert_eq!(expense(&app, id)["vat"], 9_091);
    let ids = call(&app, "expense.split", json!({ "id": id, "rev": rev(&app, "expenses", id), "rows": [{ "category": null, "amount": 20_000 }] }))["ids"].clone();
    let (first, second) = (expense(&app, id), expense(&app, ids[1].as_i64().unwrap()));
    assert_eq!((&first["amount"], &first["vat"], &second["amount"], &second["vat"]), (&json!(80_000), &json!(7_273), &json!(20_000), &json!(1_818)));
    assert!(first["notes"].as_array().unwrap().contains(&json!("split")));
    let split = |rows: Value| fails(&app, "expense.split", json!({ "id": id, "rev": rev(&app, "expenses", id), "rows": rows }));
    assert_eq!(split(json!([{ "amount": 80_000 }])), "error.split_rows");
    assert_eq!(split(json!([{ "amount": 1 }, { "amount": null }])), "error.split_rows");
    assert_eq!(split(json!([])), "error.split_rows");
    assert_eq!(split(json!([{ "amount": i64::MAX }, { "amount": i64::MAX }])), "error.split_rows");
    assert_eq!(split(json!(vec![json!({ "amount": 1 }); 20])), "error.split_many");
    // Parts of one expense are not the same expense twice.
    call(&app, "expense.split", json!({ "id": id, "rev": rev(&app, "expenses", id), "rows": [{ "amount": 40_000 }] }));
    assert!(kinds(&expense(&app, id), "violations").is_empty());
    let none = add(&app, json!({ "amount": 900, "vat": 0, "shop": "x" }));
    let ids = call(&app, "expense.split", json!({ "id": none, "rev": rev(&app, "expenses", none), "rows": [{ "amount": 300 }] }))["ids"].clone();
    assert_eq!(expense(&app, ids[1].as_i64().unwrap())["vat"], 0);
}

#[test]
fn shares_by_hand() {
    let app = app();
    let me = state(&app)["people"][0]["id"].clone();
    let p = person(&app, "가", true);
    let args = |shares: Value| json!({ "amount": 10_000, "shop": "a", "date": "2026-12-01", "method": "cash", "attendees": [me, p], "share_mode": "manual", "shares": shares });
    assert_eq!(fails(&app, "expense.save", args(json!([1, 2]))), "error.share_sum");
    assert_eq!(fails(&app, "expense.save", args(json!([10_000]))), "error.share_sum");
    let id = call(&app, "expense.save", args(json!([9_000, 1_000])))["id"].as_i64().unwrap();
    change(&app, id, json!({ "memo": "그대로" }));
    assert_eq!(expense(&app, id)["attendees"][0]["share"], 9_000);
    assert_eq!(change(&app, id, json!({ "amount": 8_000 }))["notes"], json!(["saved_note.share_reset"]));
    assert_eq!((&expense(&app, id)["share_mode"], &expense(&app, id)["attendees"][0]["share"]), (&json!("equal"), &json!(4_000)));
    change(&app, id, json!({ "attendees": [p] }));
    assert_eq!(expense(&app, id)["attendees"].as_array().unwrap().len(), 2);
}

#[test]
fn paid_in_pieces() {
    let app = app();
    policy(&app, json!({ "max": { "on": true, "amount": 500_000 } }));
    let row = |time: &str, no: &str, n: i64| json!({ "shop": "마루전자", "date": "2026-12-03", "time": time, "amount": n.to_string(), "approval_no": no, "last4": "1234" });
    lines(&app, json!([row("13:02", "1", 290_000), row("13:05", "2", 290_000), row("14:06", "3", 290_000)]));
    let ids: Vec<Value> = state(&app)["lines"].as_array().unwrap().iter().map(|l| l["id"].clone()).collect();
    call(&app, "line.convert", json!({ "ids": ids }));
    let odd = |time: &str| kinds(find(&state(&app), "expenses", "time", time), "odd");
    assert_eq!((odd("13:02"), odd("13:05"), odd("14:06")), (vec!["split_pay".into()], vec!["split_pay".into()], Vec::<String>::new()));
    policy(&app, json!({ "max": { "on": false } }));
    assert!(odd("13:02").is_empty());
    // Past midnight, and without a time on the same day.
    let app = self::app();
    policy(&app, json!({ "max": { "on": true, "amount": 500_000 } }));
    let a = add(&app, json!({ "amount": 300_000, "date": "2026-12-03", "time": "23:50" }));
    add(&app, json!({ "amount": 300_001, "date": "2026-12-04", "time": "00:20" }));
    assert!(kinds(&expense(&app, a), "odd").contains(&"split_pay".into()));
    let b = add(&app, json!({ "amount": 250_001, "date": "2026-12-08", "shop": "나나" }));
    add(&app, json!({ "amount": 250_000, "date": "2026-12-08", "time": "10:00", "shop": "나나" }));
    assert_eq!(kinds(&expense(&app, b), "odd"), ["split_pay"]);
}

#[test]
fn odd_hours_and_days() {
    let app = app();
    let odd = |time: &str, date: &str| kinds(&call(&app, "expense.preview", json!({ "amount": 1, "shop": "a", "date": date, "time": time, "method": "cash" })), "odd");
    for (time, night) in [("23:40", true), ("05:59", true), ("06:00", false), ("22:00", true), ("21:59", false), ("", false)] {
        assert_eq!(odd(time, "2026-12-03"), if night { vec!["night"] } else { vec![] }, "{time}");
    }
    assert_eq!((odd("", "2026-12-05"), odd("", "2026-12-06"), odd("", "2026-12-25")), (vec!["holiday".into()], vec!["holiday".into()], vec![]));
    app.db().unwrap().execute("INSERT INTO holidays VALUES ('KR', 2026, '[\"2026-12-25\"]')", []).unwrap();
    assert_eq!(odd("", "2026-12-25"), ["holiday"]);
}

#[test]
fn cancellations() {
    let app = app();
    let paid = json!({ "shop": "나래여행", "date": "2026-12-02", "time": "10:00", "amount": "44,000", "vat": "4,000", "approval_no": "5", "last4": "1234" });
    let undo = |day: &str| json!({ "shop": "나래여행", "date": day, "amount": "-11,000", "approval_no": "5", "last4": "1234" });
    lines(&app, json!([undo("2026-12-04"), paid]));
    let line = |app: &App| state(app)["lines"][0].clone();
    assert_eq!((&line(&app)["left_total"], &line(&app)["left_vat"], &line(&app)["partial"]), (&json!(33_000), &json!(3_000), &json!(true)));
    let id = call(&app, "line.convert", json!({ "ids": [line(&app)["id"]] }))["ids"][0].as_i64().unwrap();
    assert_eq!(lines(&app, json!([undo("2026-12-05")]))["changed"], 1);
    let e = expense(&app, id);
    assert_eq!((&line(&app)["left_total"], &line(&app)["left_vat"], &e["amount"], &e["vat"]), (&json!(22_000), &json!(2_000), &json!(22_000), &json!(2_000)));
    assert_eq!(lines(&app, json!([{ "shop": "나래여행", "date": "2026-12-06", "amount": "22000", "remark": "승인취소", "approval_no": "5", "last4": "1234" }]))["trashed"], 1);
    assert_eq!((&line(&app)["state"], &expense(&app, id)["state"]), (&json!("canceled"), &json!("trash")));
    // Without a number: the nearest earlier payment with enough left.
    let app = self::app();
    let row = |date: &str, n: &str| json!({ "shop": "다온", "date": date, "amount": n, "last4": "1234" });
    lines(&app, json!([row("2026-12-01", "9000"), row("2026-12-03", "9000"), row("2026-12-03", "3000"), row("2026-12-09", "9000"), row("2026-12-04", "-5000"), row("2026-11-01", "-100")]));
    let s = state(&app);
    let on = |d: &str, n: i64| s["lines"].as_array().unwrap().iter().find(|l| l["date"] == d && l["total"] == n).unwrap().clone();
    assert_eq!((&on("2026-12-03", 9_000)["left_total"], &on("2026-12-01", 9_000)["left_total"], &on("2026-11-01", -100)["state"]), (&json!(4_000), &json!(9_000), &json!("orphan")));
    assert_eq!(call(&app, "line.convert", json!({ "ids": [on("2026-11-01", -100)["id"]] })), json!({ "ids": [], "skipped": 1 }));
}

#[test]
fn a_cancellation_after_it_was_handed_in() {
    let app = app();
    lines(&app, json!([{ "shop": "나래", "date": "2026-12-02", "amount": "5000", "approval_no": "5", "last4": "1234" }]));
    let id = call(&app, "line.convert", json!({ "ids": [state(&app)["lines"][0]["id"]] }))["ids"][0].as_i64().unwrap();
    let r = report(&app, &[id]);
    call(&app, "report.submit", json!({ "id": r }));
    lines(&app, json!([{ "shop": "나래", "date": "2026-12-03", "amount": "-5000", "approval_no": "5", "last4": "1234" }]));
    let e = expense(&app, id);
    assert_eq!((&e["amount"], &e["state"]), (&json!(5_000), &json!("review")));
    assert!(e["notes"].as_array().unwrap().contains(&json!("card_canceled")));
}

#[test]
fn the_same_file_twice() {
    let app = app();
    let rows = json!([
        { "shop": "가게", "date": "2026-12-02", "time": "10:00", "amount": "5000", "approval_no": "5", "last4": "1234" },
        { "shop": "자판기", "date": "2026-12-02", "amount": "1000", "last4": "1234" },
        { "shop": "자판기", "date": "2026-12-02", "amount": "1000", "last4": "1234" },
        { "shop": "", "date": "", "amount": "" }
    ]);
    let checked = call(&app, "table.check", json!({ "to": "cards", "rows": rows }));
    assert_eq!((&checked["count"], &checked["known"], &checked["total"], &checked["errors"]), (&json!(3), &json!(0), &json!(7_000), &json!([])));
    assert_eq!(lines(&app, rows.clone())["added"], 3);
    let again = lines(&app, rows);
    assert_eq!((&again["added"], &again["known"], state(&app)["lines"].as_array().unwrap().len()), (&json!(0), &json!(3), 3));
}

#[test]
fn a_table_with_mistakes() {
    let app = app();
    let rows = json!([{ "shop": "", "date": "2026-02-30", "amount": "x" }, { "shop": "a", "date": "2026-12-01", "amount": "-5", "method": "현금" }, { "shop": "a", "date": "2026-12-01", "amount": "5", "currency": "ZZZ", "vat": "9", "method": "?" }]);
    let e = call(&app, "table.check", json!({ "to": "expenses", "rows": rows }))["errors"].clone();
    let has = |row: i64, field: &str, key: &str| e.as_array().unwrap().contains(&json!({ "row": row, "field": field, "key": key }));
    assert!(has(0, "shop", "error.need_shop") && has(0, "date", "error.bad_date") && has(0, "amount", "error.bad_amount") && has(0, "method", "error.need_method"));
    assert!(has(1, "amount", "error.negative") && has(2, "currency", "error.bad_currency") && has(2, "vat", "error.vat_over") && has(2, "method", "error.bad_method"));
    assert_eq!(fails(&app, "table.save", json!({ "to": "expenses", "rows": rows })), "error.table_wrong");
    let good = json!([{ "shop": "a", "date": "2026-12-01", "amount": "5,000", "method": "개인카드", "refund": "아니요", "person": "새사람" }]);
    assert_eq!(call(&app, "table.save", json!({ "to": "expenses", "rows": good }))["added"], 1);
    let s = state(&app);
    assert_eq!((&s["expenses"][0]["refund"], &s["expenses"][0]["source"], &s["people"][1]["name"]), (&json!(false), &json!("table"), &json!("새사람")));
    assert_eq!(fails(&app, "table.check", json!({ "to": "cards", "rows": vec![json!({ "shop": "a" }); 501] })), "error.rows_many");
    assert_eq!(fails(&app, "table.save", json!({ "to": "cards", "rows": [] })), "error.nothing");
}

#[test]
fn a_line_becomes_an_expense_once() {
    let app = app();
    call(&app, "wallet.save", json!({ "last4": "1234", "kind": "corp", "name": "법인" }));
    lines(&app, json!([{ "shop": "나래", "date": "2026-12-02", "amount": "5500", "vat": "500", "approval_no": "5", "last4": "1234" }, { "shop": "간이", "date": "2026-12-02", "amount": "5500", "vat": "500", "remark": "간이과세자", "approval_no": "6", "last4": "1234" }]));
    let s = state(&app);
    let line = find(&s, "lines", "shop", "나래")["id"].clone();
    let id = call(&app, "line.convert", json!({ "ids": [line] }))["ids"][0].as_i64().unwrap();
    assert_eq!((&expense(&app, id)["method"], &expense(&app, id)["locked"], &expense(&app, id)["card_name"]), (&json!("corp"), &json!(true), &json!("법인")));
    let args = json!({ "id": id, "rev": rev(&app, "expenses", id), "amount": 1 });
    assert_eq!(fails(&app, "expense.save", args), "error.locked");
    assert_eq!(call(&app, "line.convert", json!({ "ids": [line] }))["skipped"], 1);
    assert_eq!(call(&app, "line.delete", json!({ "ids": [line] })), json!({ "n": 0, "skipped": 1 }));
    call(&app, "expense.trash", json!({ "ids": [id] }));
    assert_eq!(find(&state(&app), "lines", "id", line.clone())["state"], "converted");
    call(&app, "expense.purge", json!({ "ids": [id] }));
    assert_eq!(find(&state(&app), "lines", "id", line)["state"], "open");
    let simple = call(&app, "line.convert", json!({ "ids": [find(&s, "lines", "shop", "간이")["id"]] }))["ids"][0].as_i64().unwrap();
    assert_eq!(expense(&app, simple)["vat"], 0);
}

fn approved(app: &App, more: Value) -> (i64, Value) {
    let id = add(app, more);
    let r = report(app, &[id]);
    call(app, "report.submit", json!({ "id": r }));
    call(app, "report.approve", json!({ "ids": [r] }));
    (r, call(app, "journal", json!({ "report": r }))["rows"][0].clone())
}

#[test]
fn entries_for_the_books() {
    let app = app();
    let amounts = |n: &Value| (n["debit"].as_array().unwrap().iter().map(|d| d["amount"].as_i64().unwrap()).collect::<Vec<_>>(), n["credit"][0]["amount"].as_i64());
    let supplies = category(&app, "사무용품비", json!({}));
    let (_, n) = approved(&app, json!({ "amount": 12_000, "vat": 1_091, "method": "corp", "category": supplies }));
    assert_eq!((amounts(&n), &n["debit"][0]["code"], &n["debit"][1]["code"], &n["credit"][0]["code"], &n["missing"]), ((vec![10_909, 1_091], Some(12_000)), &json!("830"), &json!("135"), &json!("253"), &json!([])));
    let client = category(&app, "접대비", json!({}));
    let (_, n) = approved(&app, json!({ "amount": 33_000, "vat": 3_000, "method": "corp", "category": client }));
    assert_eq!(amounts(&n), (vec![33_000], Some(33_000)));
    let meeting = category(&app, "회의비", json!({ "limit_kind": "each", "limit": 8_000 }));
    let me = state(&app)["people"][0]["id"].clone();
    let p = person(&app, "가", true);
    let (_, n) = approved(&app, json!({ "amount": 25_200, "category": meeting, "attendees": [me, p] }));
    assert_eq!(amounts(&n), (vec![14_545, 1_455], Some(16_000)));
    let (_, n) = approved(&app, json!({ "amount": 25_200, "vat": 2_291, "method": "corp", "category": meeting }));
    assert_eq!(amounts(&n), (vec![22_909, 2_291], Some(25_200)));
    let (_, n) = approved(&app, json!({ "amount": 5_000, "refund": false, "category": supplies }));
    assert_eq!((&n["none"], &n["debit"], &n["credit"]), (&json!(true), &json!([]), &json!([])));
    let (_, n) = approved(&app, json!({ "amount": 5_000, "refund_manual": 0, "category": supplies }));
    assert_eq!(n["none"], true);
    let (_, n) = approved(&app, json!({ "amount": 5_500 }));
    assert_eq!((&n["missing"], amounts(&n)), (&json!(["category"]), (vec![5_000, 500], Some(5_500))));
    let other = category(&app, "기타", json!({}));
    let (_, n) = approved(&app, json!({ "amount": 5_500, "category": other }));
    assert_eq!(n["missing"], json!(["code"]));
    let j = call(&app, "journal", json!({ "exported": "all" }));
    assert_eq!(j["debit"], j["credit"]);
}

#[test]
fn what_each_state_allows() {
    let app = app();
    let (a, b) = (add(&app, json!({})), add(&app, json!({ "shop": "b" })));
    let r = report(&app, &[a]);
    let id = json!({ "id": r });
    assert_eq!(fails(&app, "report.recall", id.clone()), "error.not_review");
    assert_eq!(fails(&app, "report.reopen", id.clone()), "error.not_approved");
    assert_eq!(call(&app, "report.approve", json!({ "ids": [r] })), json!({ "n": 0, "skipped": 1 }));
    let empty = report(&app, &[]);
    assert_eq!(fails(&app, "report.submit", json!({ "id": empty })), "error.empty_report");
    call(&app, "report.submit", id.clone());
    assert_eq!(fails(&app, "report.put", json!({ "id": r, "ids": [b] })), "error.not_draft");
    assert_eq!(fails(&app, "report.take", json!({ "id": r, "ids": [a] })), "error.not_draft");
    assert_eq!(call(&app, "report.delete", json!({ "ids": [r] })), json!({ "n": 0, "skipped": 1 }));
    assert_eq!(call(&app, "expense.trash", json!({ "ids": [a] })), json!({ "n": 0, "skipped": 1 }));
    change(&app, a, json!({ "memo": "고침" }));
    let free = category(&app, "통신비", json!({}));
    let limited = category(&app, "회의비", json!({ "limit_kind": "each", "limit": 8_000 }));
    change(&app, a, json!({ "category": free }));
    let args = json!({ "id": a, "rev": rev(&app, "expenses", a), "category": limited });
    assert_eq!(fails(&app, "expense.save", args), "error.limited_category");
    call(&app, "report.recall", id.clone());
    assert_eq!(find(&state(&app), "reports", "id", r)["submitted_on"], Value::Null);
    call(&app, "report.submit", id.clone());
    call(&app, "report.approve", json!({ "ids": [r] }));
    let args = json!({ "id": a, "rev": rev(&app, "expenses", a), "memo": "x" });
    assert_eq!(fails(&app, "expense.save", args), "error.approved");
    assert_eq!(call(&app, "expense.bulk", json!({ "ids": [a, b], "set": { "memo": "한꺼번에" } }))["skipped"], 1);
    assert_eq!(fails(&app, "receipt.attach", json!({ "expense": a, "files": [{ "name": "a", "b64": PNG }] })), "error.approved");
    assert_eq!(fails(&app, "report.return", json!({ "id": r, "reason": "x" })), "error.not_review");
    call(&app, "report.reopen", id);
    assert_eq!(expense(&app, a)["state"], "review");
}

#[test]
fn given_back() {
    let app = app();
    let ids: Vec<i64> = ["a", "b", "c"].iter().map(|s| add(&app, json!({ "shop": s }))).collect();
    let r = report(&app, &ids);
    call(&app, "report.submit", json!({ "id": r }));
    assert_eq!(fails(&app, "report.return", json!({ "id": r, "reason": " " })), "error.need_reason");
    assert_eq!(fails(&app, "report.return", json!({ "id": r, "reason": "가".repeat(501) })), "error.too_long");
    let title = find(&state(&app), "reports", "id", r)["title"].as_str().unwrap().to_string();
    let moved = call(&app, "report.return", json!({ "id": r, "ids": [ids[1]], "reason": "영수증" }))["moved"].as_i64().unwrap();
    let s = state(&app);
    let new = find(&s, "reports", "id", moved);
    assert_eq!((&new["state"], &new["expenses"], &new["return_reason"], &new["title"]), (&json!("draft"), &json!([ids[1]]), &json!("영수증"), &json!(format!("{title} (반려)"))));
    assert_eq!((&find(&s, "reports", "id", r)["state"], &expense(&app, ids[1])["returned"]["date"]), (&json!("review"), &json!("2026-12-30")));
    assert_eq!(call(&app, "report.return", json!({ "id": r, "ids": [ids[0], ids[2]], "reason": "모두" }))["moved"], Value::Null);
    let first = find(&state(&app), "reports", "id", r)["submitted_on"].clone();
    app.change_env(|e| e.today = "2026-12-31".into());
    policy(&app, json!({ "block_new_after_return": { "on": true } }));
    let late = add(&app, json!({ "shop": "d" }));
    assert_eq!(fails(&app, "report.put", json!({ "id": r, "ids": [late] })), "error.put_after_return");
    policy(&app, json!({ "block_new_after_return": { "on": false } }));
    call(&app, "report.put", json!({ "id": r, "ids": [late] }));
    policy(&app, json!({ "block_new_after_return": { "on": true } }));
    assert_eq!(call(&app, "report.check", json!({ "id": r }))["blocks"][0], json!({ "kind": "new_after_return", "ids": [late], "label": "" }));
    call(&app, "report.take", json!({ "id": r, "ids": [late] }));
    call(&app, "report.submit", json!({ "id": r }));
    let s = state(&app);
    assert_eq!((&find(&s, "reports", "id", r)["submitted_on"], &find(&s, "reports", "id", r)["resubmitted_on"]), (&first, &json!("2026-12-31")));
}

#[test]
fn rules_that_stop_a_report() {
    let app = app();
    let id = add(&app, json!({ "amount": 600_000 }));
    let r = report(&app, &[id]);
    policy(&app, json!({ "max": { "on": true, "amount": 500_000 }, "block_no_category": { "on": true }, "block_violation": { "on": true } }));
    call(&app, "field.save", json!({ "label": "부서", "kind": "text", "required": true }));
    let c = call(&app, "report.check", json!({ "id": r }));
    assert_eq!(kinds(&c, "blocks"), ["no_category", "violation", "field"]);
    assert_eq!((&c["violations"][0]["kind"], &c["violations"][0]["ids"]), (&json!("max"), &json!([id])));
    assert_eq!(fails(&app, "report.submit", json!({ "id": r })), "error.blocked");
    policy(&app, json!({ "block_no_category": { "on": false }, "block_violation": { "on": false } }));
    assert_eq!(fails(&app, "report.submit", json!({ "id": r })), "error.need_field");
    let field = call(&app, "report.get", json!({ "id": r }))["fields"][0]["id"].clone();
    call(&app, "report.save", json!({ "id": r, "rev": rev(&app, "reports", r), "fields": { field.to_string(): "영업" } }));
    call(&app, "report.submit", json!({ "id": r }));
    call(&app, "field.delete", json!({ "id": field }));
    let got = call(&app, "report.get", json!({ "id": r }));
    assert_eq!((&got["fields"][0]["label"], &got["fields"][0]["value"]), (&json!("부서"), &json!("영업")));
}

#[test]
fn a_limit_is_held_once_handed_in() {
    let app = app();
    let c = category(&app, "회의비", json!({ "limit_kind": "each", "limit": 8_000 }));
    let id = add(&app, json!({ "amount": 9_000, "category": c }));
    let r = report(&app, &[id]);
    call(&app, "report.submit", json!({ "id": r }));
    category(&app, "회의비", json!({ "limit": 100_000 }));
    assert_eq!(expense(&app, id)["refund_amount"], 8_000);
    call(&app, "category.delete", json!({ "id": c }));
    let e = expense(&app, id);
    assert_eq!((&e["category_name"], &e["category"], &e["refund_amount"]), (&json!("회의비"), &Value::Null, &json!(8_000)));
    call(&app, "report.approve", json!({ "ids": [r] }));
    assert_eq!(call(&app, "journal", json!({}))["rows"][0]["debit"][0]["code"], "811");
}

#[test]
fn someone_else_was_faster() {
    let app = app();
    let id = add(&app, json!({}));
    let old = rev(&app, "expenses", id);
    change(&app, id, json!({ "memo": "먼저" }));
    let c = call(&app, "expense.save", json!({ "id": id, "rev": old, "amount": 7 }))["conflict"].clone();
    assert_eq!((&c["gone"], &c["fields"], &c["now"]["memo"], &c["now"]["amount"]), (&json!(""), &json!(["memo"]), &json!("먼저"), &json!(10_000)));
    let before = call(&app, "rev", json!({}));
    call(&app, "expense.save", json!({ "id": id, "rev": old, "amount": 7 }));
    assert_eq!(call(&app, "rev", json!({})), before);
    call(&app, "expense.save", json!({ "id": id, "rev": old, "amount": 7, "force": true }));
    assert_eq!((&expense(&app, id)["amount"], &expense(&app, id)["memo"]), (&json!(7), &json!("먼저")));
    let now = rev(&app, "expenses", id);
    call(&app, "expense.trash", json!({ "ids": [id] }));
    assert_eq!(call(&app, "expense.save", json!({ "id": id, "rev": now, "amount": 8 }))["conflict"]["gone"], "trash");
    call(&app, "expense.purge", json!({ "ids": [id] }));
    assert_eq!(call(&app, "expense.save", json!({ "id": id, "rev": now, "amount": 8 }))["conflict"]["gone"], "purged");
    let (r, _) = approved(&app, json!({}));
    let e = find(&state(&app), "expenses", "report", r).clone();
    assert_eq!(call(&app, "expense.save", json!({ "id": e["id"], "rev": 1, "amount": 8, "force": true }))["conflict"]["gone"], "approved");
    let c = category(&app, "회의비", json!({}));
    let old = rev(&app, "categories", c);
    category(&app, "회의비", json!({ "code": "900" }));
    assert_eq!(call(&app, "category.save", json!({ "id": c, "rev": old, "name": "x" }))["conflict"]["fields"], json!(["code"]));
    assert_eq!(call(&app, "policy.save", json!({ "rev": 0, "max": { "on": true, "amount": 1 } }))["conflict"]["now"]["max"]["on"], false);
    let d = report(&app, &[]);
    assert_eq!(call(&app, "report.save", json!({ "id": d, "rev": 99, "title": "x" }))["conflict"]["gone"], "");
}

#[test]
fn a_title_that_follows() {
    let app = app();
    let r = report(&app, &[]);
    let title = |app: &App| find(&state(app), "reports", "id", r)["title"].as_str().unwrap().to_string();
    assert_eq!(title(&app), "새 지출결의서");
    let (a, b) = (add(&app, json!({ "date": "2026-12-03" })), add(&app, json!({ "date": "2026-12-09", "shop": "b" })));
    call(&app, "report.put", json!({ "id": r, "ids": [a, b] }));
    assert_eq!(title(&app), "나 2026-12-03 ~ 2026-12-09");
    change(&app, a, json!({ "date": "2026-12-01" }));
    assert_eq!(title(&app), "나 2026-12-01 ~ 2026-12-09");
    call(&app, "settings.save", json!({ "title_form": "{month} {submitter}" }));
    assert_eq!(title(&app), "2026-12 나");
    call(&app, "report.save", json!({ "id": r, "rev": rev(&app, "reports", r), "title": "내 제목" }));
    call(&app, "report.take", json!({ "id": r, "ids": [a] }));
    assert_eq!(title(&app), "내 제목");
}

#[test]
fn mistakes_in_the_order_of_the_window() {
    let app = app();
    let full = json!({ "amount": 10, "shop": "a", "date": "2026-12-01", "method": "cash" });
    for (key, value, error) in [
        ("amount", Value::Null, "error.need_amount"),
        ("amount", json!(0), "error.bad_amount"),
        ("amount", json!(-5), "error.bad_amount"),
        ("amount", json!(1_000_000_000_000_i64), "error.bad_amount"),
        ("amount", json!(1.5), "error.bad_amount"),
        ("shop", json!("  "), "error.need_shop"),
        ("shop", json!("가".repeat(101)), "error.too_long"),
        ("date", json!(""), "error.need_date"),
        ("date", json!("2026-02-30"), "error.bad_date"),
        ("time", json!("25:00"), "error.bad_time"),
        ("method", json!(""), "error.need_method"),
        ("method", json!("gold"), "error.bad_method"),
        ("vat", json!(11), "error.vat_over"),
        ("vat", json!(-1), "error.negative"),
        ("memo", json!("가".repeat(201)), "error.long_memo"),
        ("category", json!(999), "error.gone"),
        ("person", json!(999), "error.gone"),
        ("attendees", json!([999]), "error.gone"),
    ] {
        let mut args = full.clone();
        args[key] = value;
        assert_eq!(fails(&app, "expense.save", args), error, "{key}");
    }
    assert_eq!(fails(&app, "expense.save", json!({ "vat": 9 })), "error.need_amount");
    add(&app, json!({ "amount": money::MOST }));
}

#[test]
fn nothing_breaks_on_odd_input() {
    let app = app();
    call(&app, "sample.load", json!({}));
    let odd = [json!(null), json!({}), json!([]), json!("x"), json!({ "id": 99_999, "rev": 1, "ids": [99_999, 99_999], "report": 99_999, "reason": "x", "expense": 99_999, "job": 9, "file": "../../x", "text": "x" }),
        json!({ "id": "x", "ids": "x", "rows": 5, "files": 5, "set": 5, "changes": 5, "what": 5, "pages": 5, "take": 5, "fields": 5 }),
        json!({ "id": i64::MAX, "ids": [i64::MIN], "amount": i64::MIN, "rows": [{ "amount": i64::MIN }], "files": [{ "path": "/etc/passwd" }], "date": "9999-99-99" })];
    for name in crate::app::METHODS {
        for args in &odd {
            if let Err(e) = app.call(name, args) {
                assert!(e.1.starts_with("error.") && e.1 != "error.storage", "{name} {args}: {}", e.1);
            }
        }
    }
    assert!(app.call("nope", &json!({})).is_err());
}

#[test]
fn files_stay_inside() {
    let app = app();
    call(&app, "rev", json!({}));
    let data = app.env().data;
    std::fs::create_dir_all(data.join("drops")).unwrap();
    std::fs::write(data.join("secret.png"), b"\x89PNG").unwrap();
    std::fs::write(data.join("drops/a.png"), b"\x89PNG1").unwrap();
    assert_eq!(fails(&app, "file.put", json!({ "files": [{ "name": "a", "path": "drops/../secret.png" }] })), "error.gone");
    let id = call(&app, "file.put", json!({ "files": [{ "name": "a.png", "path": "drops/a.png" }] }))["ids"][0].clone();
    assert!(!data.join("drops/a.png").exists());
    assert_eq!(call(&app, "file.get", json!({ "id": id }))["type"], "image/png");
    assert_eq!(fails(&app, "file.get", json!({ "id": "../test.sqlite" })), "error.gone");
    assert_eq!(fails(&app, "file.put", json!({ "files": [{ "name": "a.png", "b64": "aGVsbG8=" }] })), "error.file_type");
    let out = call(&app, "file.save", json!({ "id": id }));
    assert!(out["file"].as_str().unwrap().starts_with("out/") && data.join(out["file"].as_str().unwrap()).exists());
    let e = add(&app, json!({ "receipts": [id] }));
    call(&app, "expense.trash", json!({ "ids": [e] }));
    call(&app, "expense.purge", json!({ "ids": [e] }));
    assert!(!data.join("files").join(id.as_str().unwrap()).exists());
}

fn wait(app: &App) -> Value {
    for _ in 0..200 {
        let job = state(app)["jobs"][0].clone();
        if job["state"] != "reading" {
            return job;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("still reading")
}

#[test]
fn the_sample_receipt_finds_its_line() {
    let app = app();
    call(&app, "sample.load", json!({}));
    call(&app, "receipt.sample", json!({}));
    let job = wait(&app);
    assert_eq!((&job["state"], &job["shop"], &job["amount"]), (&json!("matched"), &json!("한빛분식"), &json!(23_000)));
    let s = state(&app);
    assert_eq!(find(&s, "lines", "shop", "한빛분식")["expense"], job["expense"]);
    assert_eq!(find(&s, "expenses", "id", job["expense"].clone())["receipts"].as_array().unwrap().len(), 1);
    // A picture without a model is a receipt that could not be read.
    call(&app, "receipt.add", json!({ "files": [{ "name": "a.png", "b64": PNG }] }));
    let job = wait(&app);
    assert_eq!((&job["state"], &job["error"]), (&json!("failed"), &json!("error.ai")));
    let id = add(&app, json!({ "job": job["id"] }));
    assert_eq!((&expense(&app, id)["source"], expense(&app, id)["receipts"].as_array().unwrap().len()), (&json!("receipt"), 1));
    assert_eq!(state(&app)["jobs"][0]["state"], "made");
}

fn paper(shop: &str, total: i64, date: &str) -> Receipt {
    Receipt { count: 1, shop: shop.into(), total: Some(total), currency: "KRW".into(), date: date.into(), ..Receipt::default() }
}

fn data(app: &App) -> crate::model::Data {
    app.read(|a| a.data()).unwrap()
}

#[test]
fn receipts_and_their_payments() {
    let app = app();
    let row = |shop: &str, date: &str, n: &str, no: &str| json!({ "shop": shop, "date": date, "amount": n, "approval_no": no, "last4": "1234" });
    lines(&app, json!([row("한빛분식", "2026-12-02", "23000", "100"), row("다온", "2026-12-02", "5000", "101"), row("다온", "2026-12-02", "5000", "102"), row("PAY*7781", "2026-12-07", "9000", "103")]));
    let d = data(&app);
    let sure = |r: &Receipt| match match_receipt(&d, r) {
        Match::Sure(Target::Line(id)) => d.line(id).map(|l| l.approval_no.clone()),
        _ => None,
    };
    assert_eq!(sure(&paper("한빛분식", 23_000, "2026-12-02")).as_deref(), Some("100"));
    assert_eq!(sure(&paper("한빛분식", 23_000, "2026-12-03")).as_deref(), Some("100"));
    assert_eq!(match_receipt(&d, &paper("한빛분식", 23_000, "2026-12-04")), Match::None);
    assert_eq!(match_receipt(&d, &paper("한빛분식", 23_001, "2026-12-02")), Match::None);
    assert!(matches!(match_receipt(&d, &paper("다온", 5_000, "2026-12-02")), Match::Maybe(all) if all.len() == 2));
    assert_eq!(sure(&Receipt { approval_no: "102".into(), ..paper("다온", 5_000, "2026-12-02") }).as_deref(), Some("102"));
    assert!(matches!(match_receipt(&d, &paper("나루식당", 9_000, "2026-12-07")), Match::Maybe(all) if all.len() == 1));
    // One that has its receipt is no longer looked at.
    let line = d.lines.iter().find(|l| l.approval_no == "100").unwrap().id;
    let id = call(&app, "line.convert", json!({ "ids": [line] }))["ids"][0].clone();
    assert!(matches!(match_receipt(&data(&app), &paper("한빛분식", 23_000, "2026-12-02")), Match::Sure(Target::Expense(_))));
    call(&app, "receipt.attach", json!({ "expense": id, "files": [{ "name": "a", "b64": PNG }] }));
    assert_eq!(match_receipt(&data(&app), &paper("한빛분식", 23_000, "2026-12-02")), Match::None);
}

#[test]
fn a_receipt_a_person_has_to_place() {
    let app = app();
    lines(&app, json!([{ "shop": "PAY*7781", "date": "2026-12-07", "amount": "9000", "approval_no": "103", "last4": "1234" }]));
    let job = |app: &App| {
        app.act("person", |a| {
            let file = crate::receipts::store_picture(a, "a.png", b"\x89PNG", false)?;
            a.c.execute("INSERT INTO receipt_jobs (file, state, created_at) VALUES (?1, 'reading', 0)", [file])?;
            Ok(json!(a.c.last_insert_rowid()))
        })
        .unwrap()
        .as_i64()
        .unwrap()
    };
    let one = job(&app);
    settle_read(&app, one, &data(&app), &paper("나루식당", 9_000, "2026-12-07")).unwrap();
    let j = state(&app)["jobs"][0].clone();
    assert_eq!((&j["state"], j["candidates"].as_array().unwrap().len()), (&json!("ask"), 1));
    let id = call(&app, "receipt.answer", json!({ "job": one, "line": j["candidates"][0]["line"] }))["expense"].as_i64().unwrap();
    assert_eq!(expense(&app, id)["card_line"], j["candidates"][0]["line"]);
    let two = job(&app);
    settle_read(&app, two, &data(&app), &Receipt { vat: Some(9_999), last4: "9999".into(), ..paper("새가게", 9_000, "2025-01-07") }).unwrap();
    let made = expense(&app, state(&app)["jobs"][0]["expense"].as_i64().unwrap());
    assert_eq!((&made["method"], &made["source"], &made["doubts"]), (&json!("personal_card"), &json!("receipt"), &json!(["vat", "date", "method"])));
    assert!(made["notes"].as_array().unwrap().contains(&json!("ai_read")));
}

#[test]
fn rules_for_a_shop() {
    let app = app();
    let c = category(&app, "통신비", json!({}));
    let empty = add(&app, json!({ "shop": "(주)가온 통신" }));
    let filled = add(&app, json!({ "shop": "가온통신", "memo": "내 메모" }));
    assert_eq!(call(&app, "expense.preview", json!({ "shop": "가온통신", "amount": 1 }))["existing"], 2);
    let done = call(&app, "rule.save", json!({ "shop": "가온통신", "category": c, "memo": "요금", "existing": true }));
    assert_eq!(done["filled"], 2);
    assert_eq!((&expense(&app, empty)["memo"], &expense(&app, filled)["memo"], &expense(&app, filled)["category"]), (&json!("요금"), &json!("내 메모"), &json!(c)));
    let new = add(&app, json!({ "shop": "가온 통신", "category": null }));
    assert_eq!((&expense(&app, new)["category"], &expense(&app, new)["category_by"]), (&json!(c), &json!("rule")));
    assert_eq!(state(&app)["recent"]["categories"], json!([]));
    let mine = category(&app, "기타", json!({}));
    add(&app, json!({ "shop": "z", "category": mine }));
    assert_eq!(state(&app)["recent"]["categories"], json!([mine]));
    let picks = call(&app, "expense.suggest", json!({ "draft": { "shop": "z", "amount": 5 } }));
    assert_eq!((&picks["by"], &picks["list"][0]["picks"][0]["from"], &picks["list"][0]["picks"][0]["category"]), (&json!("rules"), &json!("last"), &json!(mine)));
}

#[test]
fn categories_in_a_file() {
    let app = app();
    category(&app, "회의비", json!({ "limit_kind": "each", "limit": 8_000, "memo_hint": "=1+1, \"누구와\"" }));
    let out = call(&app, "category.csv", json!({}));
    let bytes = std::fs::read(app.env().data.join(out["file"].as_str().unwrap())).unwrap();
    let read = call(&app, "category.csv_read", json!({ "name": "c.csv", "b64": STANDARD.encode(&bytes) }));
    assert_eq!(read["errors"], json!([]));
    assert!(read["rows"].as_array().unwrap().iter().all(|r| r["what"] == "same"), "{read}");
    let text = "No.,Status,First category,Second category,Erp code,Limit type,Price limit,Extra\n1,on,회의비,,811,daily_expense,\"9,000\",x\n2,on,새상위,새하위,900,,,\n3,on,회의비,,,weekly,5,\n4,on,,,,,,\n";
    let read = call(&app, "category.csv_read", json!({ "name": "c.csv", "b64": STANDARD.encode(text) }));
    assert_eq!((&read["rows"][0]["what"], &read["rows"][1]["what"]), (&json!("change"), &json!("new")));
    assert_eq!(read["errors"], json!([{ "line": 4, "key": "error.need_limit" }, { "line": 5, "key": "error.need_name" }]));
    assert_eq!(call(&app, "category.csv_save", json!({ "rows": read["rows"] }))["n"], 2);
    let s = state(&app);
    assert_eq!((&find(&s, "categories", "full", "회의비")["limit"], &find(&s, "categories", "full", "새상위 - 새하위")["code"]), (&json!(9_000), &json!("900")));
}

#[test]
fn categories_and_what_is_below() {
    let app = app();
    let meal = category(&app, "식대비", json!({ "limit_kind": "each", "limit": 5_000, "children": true }));
    let s = state(&app);
    let lunch = find(&s, "categories", "full", "식대비 - 점심");
    assert_eq!((&lunch["limit"], &lunch["code_used"], &lunch["code"]), (&json!(5_000), &json!("811"), &json!("")));
    assert_eq!(fails(&app, "category.save", json!({ "parent": lunch["id"], "name": "x" })), "error.deep");
    assert_eq!(fails(&app, "category.save", json!({ "parent": meal, "name": "점심" })), "error.same_name");
    let new = call(&app, "category.save", json!({ "parent": meal, "name": "아침" }))["id"].clone();
    assert_eq!(find(&state(&app), "categories", "id", new)["limit"], 5_000);
    category(&app, "식대비", json!({ "on": false }));
    assert_eq!(find(&state(&app), "categories", "full", "식대비 - 점심")["on"], false);
    assert_eq!(fails(&app, "expense.save", json!({ "amount": 1, "shop": "a", "date": "2026-12-01", "method": "cash", "category": lunch["id"] })), "error.category_off");
    let id = category(&app, "통신비", json!({}));
    let e = add(&app, json!({ "category": id }));
    call(&app, "category.delete", json!({ "id": id }));
    assert_eq!(expense(&app, e)["category"], Value::Null);
}

#[test]
fn out_to_other_programs() {
    let app = app();
    call(&app, "sample.load", json!({}));
    let done = call(&app, "export", json!({ "what": ["journal", "purchase", 1, 3], "format": "xlsx" }));
    assert_eq!((done["files"].as_array().unwrap().len(), &done["missing"], &done["again"]), (4, &json!([]), &json!(0)));
    assert_eq!(done["files"][0]["name"], "분개_2026-11.xlsx");
    assert_eq!(call(&app, "journal", json!({ "exported": "yes" }))["n"], 0);
    call(&app, "export.done", json!({ "token": done["token"] }));
    assert_eq!((&call(&app, "journal", json!({ "exported": "yes" }))["n"], &call(&app, "journal", json!({ "exported": "no" }))["n"]), (&json!(5), &json!(0)));
    assert_eq!(fails(&app, "export.done", json!({ "token": done["token"] })), "error.gone");
    // Booked entries keep their accounts.
    call(&app, "settings.save", json!({ "accounts": { "corp": { "code": "999" } } }));
    let n = call(&app, "journal", json!({ "exported": "yes" }))["rows"][0].clone();
    assert_eq!(n["credit"][0]["code"], "253");
    let all: Vec<Value> = call(&app, "journal", json!({}))["rows"].as_array().unwrap().iter().map(|r| r["expense"].clone()).collect();
    assert_eq!(call(&app, "export", json!({ "what": ["journal"], "format": "csv", "expenses": all }))["again"], 5);
    let (_, open) = approved(&app, json!({ "amount": 5_000 }));
    let ask = |more: Value| {
        let mut args = json!({ "what": ["journal"], "format": "csv", "expenses": [open["expense"], n["expense"]] });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        call(&app, "export", args)
    };
    let first = ask(json!({}));
    assert_eq!((&first["files"], &first["missing"]), (&json!([]), &json!([open["expense"]])));
    let count = |v: Value| String::from_utf8(std::fs::read(app.env().data.join(v["files"][0]["file"].as_str().unwrap())).unwrap()).unwrap().lines().count();
    let (without, with) = (count(ask(json!({ "leave_missing": true }))), count(ask(json!({ "keep_missing": true }))));
    assert_eq!(with, without + 3);
}

#[test]
fn the_review_by_rules() {
    let app = app();
    call(&app, "sample.load", json!({}));
    let v = call(&app, "review.rules", json!({}));
    assert_eq!((&v["by"], &v["checked"], &v["passed"], &v["to_check"]), (&json!("rules"), &json!(4), &json!(0), &json!(4)));
    assert_eq!(v["items"][0]["badge"], "policy");
    assert!(v["items"][0]["why"].as_str().unwrap().contains("8,000"));
    let id = v["items"][0]["expense"].clone();
    call(&app, "review.run", json!({}));
    assert_eq!(expense(&app, id.as_i64().unwrap())["review"], json!({ "badge": "policy", "fine": false, "stale": false }));
    call(&app, "review.fine", json!({ "expense": id, "on": true }));
    assert_eq!(call(&app, "review.rules", json!({}))["to_check"], 3);
    change(&app, id.as_i64().unwrap(), json!({ "memo": "바뀜" }));
    assert_eq!(call(&app, "review.rules", json!({}))["to_check"], 4);
    assert_eq!(expense(&app, id.as_i64().unwrap())["review"]["stale"], true);
}

fn with_model(app: &App, answer: impl Fn(&Value) -> Value + Send + Sync + 'static) {
    *crate::rpc::lock(&app.host.stand_in) = Some(Arc::new(move |p: &Value| Ok(json!({ "value": answer(p) }))));
}

#[test]
fn the_model_cannot_wave_a_rule_through() {
    let app = app();
    call(&app, "sample.load", json!({}));
    let seen = Arc::new(std::sync::Mutex::new(String::new()));
    let log = seen.clone();
    with_model(&app, move |p| {
        *log.lock().unwrap() = p["input"].as_str().unwrap_or_default().to_string();
        json!({ "list": [] })
    });
    let v = call(&app, "review.run", json!({}));
    assert_eq!((&v["passed"], &v["to_check"]), (&json!(0), &json!(4)));
    let sent = seen.lock().unwrap().clone();
    assert!(sent.contains("9,900원") && !sent.contains("오라온") && !sent.contains("4821"), "{sent}");
}

#[test]
fn the_books_in_another_currency() {
    for (lang, base) in [("en", "USD"), ("ja", "JPY"), ("fr", "EUR"), ("pt-BR", "BRL"), ("zh-Hans", "CNY"), ("es", "MXN")] {
        let app = App::test(lang);
        call(&app, "settings.save", json!({ "base_currency": base, "vat_rate": 0 }));
        call(&app, "sample.load", json!({}));
        let s = state(&app);
        let r = s["reports"].as_array().unwrap().iter().find(|r| r["state"] == "review").unwrap();
        assert_eq!((&r["violations"], &r["odd"]), (&json!(3), &json!(1)), "{base}");
        assert_eq!(r["total"].as_i64(), Some(r["refund"].as_i64().unwrap() + r["over"].as_i64().unwrap()));
        let j = call(&app, "journal", json!({}));
        assert!(j["debit"] == j["credit"] && j["debit"].as_i64() > Some(0), "{base}");
        assert!(s["reports"].as_array().unwrap().iter().filter(|r| r["state"] != "review").all(|r| r["violations"] == 0), "{base}");
        assert_eq!(fails(&app, "settings.save", json!({ "base_currency": "KRW" })), "error.base_locked");
    }
}

#[test]
fn the_sample_leaves_mine_alone() {
    let app = app();
    call(&app, "sample.load", json!({}));
    let mine = add(&app, json!({}));
    let r = find(&state(&app), "reports", "title", "내 경비")["id"].clone();
    call(&app, "report.put", json!({ "id": r, "ids": [mine] }));
    category(&app, "회의비", json!({ "limit": 9_000 }));
    assert_eq!(call(&app, "sample.load", json!({})), json!({ "added": false }));
    call(&app, "sample.clear", json!({}));
    let s = state(&app);
    assert_eq!((s["expenses"].as_array().unwrap().len(), &expense(&app, mine)["state"]), (1, &json!("loose")));
    assert_eq!((&find(&s, "categories", "full", "회의비")["limit"], &find(&s, "categories", "full", "교통비 - 택시")["limit_kind"]), (&json!(9_000), &json!("none")));
}

#[test]
fn thousands_are_quick() {
    let app = app();
    call(&app, "rev", json!({}));
    app.act("person", |a| {
        let d = a.data()?;
        for i in 0..3_000_i64 {
            let e = crate::model::Expense { amount: 1_000 + i % 50, base: 1_000 + i % 50, shop: format!("가게 {}", i % 40), date: dates::text(20_500 + i % 60), time: "12:00".into(), method: "cash".into(), ..crate::expenses::blank(&d) };
            crate::expenses::add(a, &d, e)?;
        }
        Ok(Value::Null)
    })
    .unwrap();
    let from = std::time::Instant::now();
    assert_eq!(state(&app)["expenses"].as_array().unwrap().len(), 3_000);
    assert!(from.elapsed().as_millis() < 3_000, "{:?}", from.elapsed());
    eprintln!("{:?}", from.elapsed());
}

#[test]
fn amounts_as_people_write_them() {
    for (lang, text) in [("ko", "1,234,567"), ("es", "1.234.567"), ("fr", "1\u{202f}234\u{202f}567"), ("pt-BR", "1.234.567")] {
        assert_eq!(money::written(1_234_567, "KRW", lang), text);
    }
    assert_eq!((money::written(123_450, "USD", "en"), money::written(-5, "USD", "fr"), money::written(1_234, "KRW", "es")), ("1,234.50".into(), "-0,05".into(), "1234".into()));
}

fn tool(app: &App, name: &str, args: Value) -> Value {
    crate::tools::call(app, &format!("expense_report_{name}"), &args, None, false).unwrap_or_else(|e| panic!("{name} {args}: {e:?}"))["result"].clone()
}

fn card(app: &App, name: &str, args: &Value) -> Value {
    crate::tools::card(app, &format!("expense_report_{name}"), args, "ko").unwrap_or_else(|e| panic!("{name} {args}: {e:?}"))
}

fn allowed(app: &App, name: &str, args: &Value, stamp: &Value) -> Result<Value, String> {
    crate::tools::call(app, &format!("expense_report_{name}"), args, Some(stamp), false).map_err(|e| e.1)
}

#[test]
fn twelve_tools() {
    let all = crate::tools::list(false);
    assert_eq!(all.len(), 12);
    let outside = crate::tools::list(true);
    let names: Vec<&str> = outside.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!((names.len(), names.iter().any(|n| n.ends_with("decide_reports") || n.ends_with("delete") || n.ends_with("edit_policy"))), (9, false));
    let edit = outside.iter().find(|t| t["name"] == "expense_report_edit_expenses").unwrap();
    assert!(edit.get("ask").is_none() && !edit["inputSchema"]["properties"]["action"]["enum"].as_array().unwrap().contains(&json!("split")));
    assert!(all.iter().all(|t| t["description"].as_str().unwrap().is_ascii() && t["inputSchema"]["additionalProperties"] == false));
}

#[test]
fn an_assistant_adds_and_finds() {
    let app = app();
    let added = tool(&app, "add_expenses", json!({ "rows": [{ "amount": 9_900, "shop": "가온상회", "date": "2026-12-01", "method": "cash", "memo": "펜" }] }));
    let id = added["ids"][0].as_i64().unwrap();
    assert_eq!(expense(&app, id)["source"], "ai");
    let bad = crate::tools::call(&app, "expense_report_add_expenses", &json!({ "rows": [{ "amount": 1, "shop": "a", "date": "2026-12-01", "method": "cash" }, { "amount": 1, "shop": "", "date": "2026-12-01", "method": "cash" }] }), None, false);
    assert!(bad.unwrap_err().1.starts_with("Row 2") && state(&app)["expenses"].as_array().unwrap().len() == 1);
    tool(&app, "add_expenses", json!({ "to": "cards", "rows": [{ "amount": 5_000, "shop": "나루", "date": "2026-12-01", "last4": "1234", "approval_no": "7" }] }));
    let found = tool(&app, "find", json!({ "what": "lines", "state": "open" }));
    assert_eq!((&found["count"], &found["found"][0]["total"]), (&json!(1), &json!(5_000)));
    tool(&app, "edit_expenses", json!({ "action": "convert_lines", "ids": [found["found"][0]["id"]] }));
    assert_eq!(tool(&app, "find", json!({ "what": "expenses", "text": "가온" }))["count"], 1);
    assert_eq!(tool(&app, "find", json!({ "what": "expenses", "from": "2026-12-02" }))["count"], 0);
    let old = rev(&app, "expenses", id);
    tool(&app, "edit_expenses", json!({ "action": "edit", "id": id, "rev": old, "fields": { "memo": "연필" } }));
    let late = tool(&app, "edit_expenses", json!({ "action": "edit", "id": id, "rev": old, "fields": { "memo": "공책" } }));
    assert_eq!((&late["changed"], &late["now"]["memo"], &expense(&app, id)["memo"]), (&json!(false), &json!("연필"), &json!("연필")));
    let r = tool(&app, "edit_reports", json!({ "action": "create", "expenses": [id], "title": "제목" }))["id"].clone();
    let got = tool(&app, "get", json!({ "report": r }));
    assert_eq!((&got["history"][0]["who"], &got["expenses"][0]["id"]), (&json!("ai"), &json!(id)));
    assert!(tool(&app, "status", json!({}))["categories"].as_array().unwrap().len() > 10);
}

#[test]
fn a_card_and_then_the_work() {
    let app = app();
    call(&app, "sample.load", json!({}));
    let s = state(&app);
    let r = find(&s, "reports", "title", "회의·이동 경비")["id"].clone();
    let args = json!({ "action": "approve", "ids": [r] });
    let c = card(&app, "decide_reports", &args);
    let text = c.to_string();
    assert!(text.contains("89,100원") && text.contains("회의·이동 경비") && c["title"] == "지출결의서 승인", "{text}");
    assert_eq!(find(&state(&app), "reports", "id", r.clone())["state"], "review");
    assert_eq!(state(&app)["rev"], s["rev"]);
    // Read in one language, worked in another.
    assert_eq!(crate::tools::card(&app, "expense_report_decide_reports", &args, "fr").unwrap()["stamp"], c["stamp"]);
    assert!(allowed(&app, "decide_reports", &args, &Value::Null).is_err());
    let e = find(&s, "expenses", "report", r.clone())["id"].as_i64().unwrap();
    change(&app, e, json!({ "memo": "바뀜" }));
    assert!(allowed(&app, "decide_reports", &args, &c["stamp"]).unwrap_err().contains("no longer"));
    assert_eq!(find(&state(&app), "reports", "id", r.clone())["state"], "review");
    let c = card(&app, "decide_reports", &args);
    allowed(&app, "decide_reports", &args, &c["stamp"]).unwrap();
    assert_eq!(find(&state(&app), "reports", "id", r.clone())["state"], "approved");
    let outside = crate::tools::call(&app, "expense_report_decide_reports", &json!({ "action": "reopen", "id": r }), Some(&json!("x")), true);
    assert!(outside.unwrap_err().1.contains("inside the app"));
}

#[test]
fn cards_for_every_kind_of_change() {
    let app = app();
    call(&app, "sample.load", json!({}));
    let s = state(&app);
    let find_id = |list: &str, key: &str, v: &str| find(&s, list, key, v)["id"].clone();
    let do_it = |name: &str, args: Value| {
        let c = card(&app, name, &args);
        assert!(!c["rows"].as_array().unwrap().is_empty() && !c["title"].as_str().unwrap().contains("card."), "{c}");
        allowed(&app, name, &args, &c["stamp"]).unwrap_or_else(|e| panic!("{name} {args}: {e}"));
        c
    };
    let c = find(&s, "categories", "full", "회의비");
    let shown = do_it("edit_policy", json!({ "action": "category", "id": c["id"], "rev": c["rev"], "fields": { "limit": 9_000 } }));
    assert_eq!(shown["rows"].as_array().unwrap().len(), 1);
    assert!(shown["rows"][0]["value"] == "8,000 → 9,000", "{shown}");
    assert!(crate::tools::card(&app, "expense_report_edit_policy", &json!({ "action": "category", "id": c["id"], "rev": c["rev"], "fields": { "limit": 1 } }), "ko").is_err());
    do_it("edit_policy", json!({ "action": "common", "rev": s["policy"]["rev"], "fields": { "max": { "on": true, "amount": 1_000 } } }));
    do_it("edit_policy", json!({ "action": "person", "fields": { "name": "새사람", "team": "총무" } }));
    do_it("edit_policy", json!({ "action": "extra_field", "fields": { "label": "부서", "kind": "text" } }));
    do_it("edit_policy", json!({ "action": "settings", "fields": { "accounts": { "corp": { "code": "777" } } } }));
    do_it("edit_policy", json!({ "action": "form", "fields": { "unit": "report", "name": "짧게", "columns": ["title"] } }));
    do_it("edit_policy", json!({ "action": "card", "fields": { "last4": "5555", "name": "새 카드" } }));
    let software = find_id("expenses", "shop", "구름메모 구독");
    let id = software.as_i64().unwrap();
    do_it("edit_expenses", json!({ "action": "split", "id": id, "rev": rev(&app, "expenses", id), "rows": [{ "amount": 9_000 }] }));
    let books: Vec<Value> = s["expenses"].as_array().unwrap().iter().filter(|e| e["shop"] == "푸른서점").map(|e| e["id"].clone()).collect();
    do_it("edit_expenses", json!({ "action": "merge", "a": books[0], "b": books[1] }));
    let mine = find_id("reports", "title", "내 경비");
    do_it("decide_reports", json!({ "action": "submit", "id": mine }));
    let part = state(&app)["reports"].as_array().unwrap().iter().find(|r| r["id"] == mine).unwrap()["expenses"][0].clone();
    do_it("decide_reports", json!({ "action": "return_part", "id": mine, "ids": [part], "reason": "다시" }));
    do_it("decide_reports", json!({ "action": "recall", "id": mine }));
    do_it("delete", json!({ "action": "reports", "ids": [mine] }));
    call(&app, "expense.trash", json!({ "ids": [id] }));
    do_it("delete", json!({ "action": "expenses", "ids": [id] }));
    do_it("delete", json!({ "action": "lines", "ids": [find_id("lines", "shop", "다온주유소")] }));
    do_it("delete", json!({ "action": "category", "id": find_id("categories", "full", "식대비") }));
    do_it("delete", json!({ "action": "person", "id": find_id("people", "name", "한여울") }));
    do_it("delete", json!({ "action": "card", "last4": "5555" }));
    do_it("delete", json!({ "action": "sample" }));
    assert_eq!(state(&app)["sample"], false);
}

#[test]
fn a_card_deletes_no_file() {
    let app = app();
    let id = add(&app, json!({}));
    let file = call(&app, "receipt.attach", json!({ "expense": id, "files": [{ "name": "a.png", "b64": PNG }] }))["receipts"][0].clone();
    call(&app, "expense.trash", json!({ "ids": [id] }));
    let args = json!({ "action": "expenses", "ids": [id] });
    let c = card(&app, "delete", &args);
    assert_eq!(call(&app, "file.get", json!({ "id": file }))["b64"], PNG);
    allowed(&app, "delete", &args, &c["stamp"]).unwrap();
    assert!(!app.env().data.join("files").join(file.as_str().unwrap()).exists());
}

#[test]
fn an_assistant_exports() {
    let app = app();
    call(&app, "sample.load", json!({}));
    let out = crate::tools::call(&app, "expense_report_export", &json!({ "what": ["journal"] }), None, false).unwrap();
    assert!(app.env().data.join(out["files"][0].as_str().unwrap()).exists());
    assert_eq!(call(&app, "journal", json!({ "exported": "no" }))["n"], 0);
    let pdf = crate::tools::call(&app, "expense_report_export", &json!({ "what": ["journal"], "format": "pdf" }), None, false);
    assert!(pdf.unwrap_err().1.contains("PDF button"));
    let review = crate::tools::call(&app, "expense_report_review", &json!({}), None, false).unwrap();
    assert!(review["summary"].as_str().unwrap().starts_with("4 checked, 0 fine, 4 to look at."));
}

#[test]
fn a_sign_of_money_decides_the_currency() {
    let app = app();
    let row = |currency: &str, amount: &str| json!({ "to": "expenses", "rows": [{ "shop": "a", "date": "2026-11-02", "currency": currency, "amount": amount, "method": "cash" }] });
    assert_eq!(call(&app, "table.check", row("KRW", "$5"))["errors"][0]["key"], "error.currency_sign");
    let blank = call(&app, "table.check", row("", "$5"));
    assert_eq!((&blank["shown"][0]["currency"], &blank["shown"][0]["amount"]), (&json!("USD"), &json!(500)));
    assert_eq!(call(&app, "table.check", row("KRW", "₩5,000"))["errors"], json!([]));
}

#[test]
fn knows_its_own_column_names_in_every_language() {
    let app = app();
    let texts = app.env().texts;
    for lang in crate::LANGS {
        let names = ["date", "shop", "amount", "last4", "kind", "approval_no", "biz_no"];
        let titles: Vec<String> = names.iter().map(|c| texts.t(lang, &format!("col.{c}"), &[])).collect();
        let got = call(&app, "table.columns", json!({ "to": "cards", "titles": titles, "rows": [] }));
        assert_eq!(got["map"], json!(names), "{lang}: {titles:?}");
    }
}

#[test]
fn a_memo_that_is_missing_breaks_the_rule() {
    let app = app();
    let c = category(&app, "접대비", json!({}));
    let id = call(&app, "expense.save", json!({ "amount": 33_000, "shop": "가", "date": "2026-11-02", "method": "cash" }))["id"].as_i64().unwrap();
    call(&app, "expense.save", json!({ "id": id, "rev": expense(&app, id)["rev"], "category": c }));
    let r = call(&app, "report.create", json!({ "expenses": [id] }))["id"].clone();
    assert_eq!(kinds(&expense(&app, id), "violations"), Vec::<String>::new());
    let rev = find(&state(&app), "categories", "id", json!(c))["rev"].clone();
    call(&app, "category.save", json!({ "id": c, "rev": rev, "need_memo": true }));
    call(&app, "policy.save", json!({ "rev": state(&app)["policy"]["rev"], "block_violation": { "on": true } }));
    assert_eq!(kinds(&expense(&app, id), "violations"), ["memo"]);
    assert_eq!(call(&app, "report.check", json!({ "id": r }))["blocks"][0]["kind"], "violation");
    assert_eq!(app.call("report.submit", &json!({ "id": r })).unwrap_err().1, "error.blocked");
    let v = call(&app, "review.rules", json!({ "report": r }));
    assert_eq!((&v["items"][0]["badge"], v["items"][0]["why"].as_str().unwrap().contains("메모")), (&json!("policy"), true));
    assert_eq!(tool(&app, "get", json!({ "expense": id })).to_string().matches("\"memo\"").count() > 1, true);
    change(&app, id, json!({ "memo": "재계약 논의" }));
    call(&app, "report.submit", json!({ "id": r }));
}

#[test]
fn the_first_part_of_a_split_takes_a_category_too() {
    let app = app();
    let (c, other) = (category(&app, "회의비", json!({})), category(&app, "통신비", json!({})));
    let id = call(&app, "expense.save", json!({ "amount": 156_000, "shop": "가", "date": "2026-11-02", "method": "cash" }))["id"].as_i64().unwrap();
    call(&app, "expense.split", json!({ "id": id, "rev": expense(&app, id)["rev"], "first": { "category": c }, "rows": [{ "category": other, "amount": 56_000 }] }));
    let e = expense(&app, id);
    assert_eq!((&e["category"], &e["amount"]), (&json!(c), &json!(100_000)));
}

#[test]
fn reads_a_category_csv_with_marks_in_its_heads() {
    let app = app();
    let read = |text: &str| app.call("category.csv_read", &json!({ "name": "a.csv", "b64": base64::Engine::encode(&base64::engine::general_purpose::STANDARD, text) }));
    let got = read("No.,Status [Required],First category [Required],Second category*,Limit type,Price limit,Check distance,Check tag,Related tags,Receipt rule\n1,On,탐사비,,expense_by_case,\"8,000\",N,N,,required\n2,On,탐사비,장비,,,N,N,,under_policy\n3,Off,홍보비,,,,N,Y,a,not_required\n").unwrap();
    assert_eq!((got["rows"].as_array().unwrap().len(), &got["errors"]), (3, &json!([])), "{got}");
    assert_eq!((&got["rows"][0]["receipt"], &got["rows"][1]["receipt"], &got["rows"][2]["receipt"], &got["rows"][2]["on"]), (&json!("need"), &json!("common"), &json!("none"), &json!(false)));
    assert_eq!(read("이름,코드\n가,1\n").unwrap_err().1, "error.csv_head");
}
