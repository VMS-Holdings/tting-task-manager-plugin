//! What comes from the plugins next to this one.
use crate::app::App;
use crate::contract::EDIT_FROM;
use crate::rpc::lock;
use crate::{book, db, day, tools};
use serde_json::{Value, json};
use std::sync::Arc;

const TODAY: &str = "2026-12-29";
const M: &str = "2026-11";
const LATE: &str = "host.plugins.call timed out";

type Answer = Result<Value, String>;

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).unwrap_err().1
}

fn state(app: &App) -> Value {
    call(app, "state", json!({ "month": M }))
}

/// The answer as a tool gives it. A tool refuses an argument it does not know.
fn told(p: &Value, args: Value, answer: &Answer) -> Answer {
    assert_eq!(p["args"], args, "{p}");
    answer.clone().map(|v| json!({ "summary": "2026-11, in words.", "result": v }))
}

fn others(app: &App, sales: Answer, owed: Answer, pay: Answer) -> Value {
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| match (p["id"].as_str(), p["method"].as_str()) {
        (Some("sales_ledger"), Some("sales_ledger_month_sales")) => told(p, json!({ "month": M }), &sales),
        (Some("sales_ledger"), Some("sales_ledger_owed_on_day")) => told(p, json!({ "day": "2026-11-30" }), &owed),
        (Some("payroll"), Some("payroll_month_pay")) => told(p, json!({ "month": M }), &pay),
        (Some("inventory"), Some("inventory_on_day")) => gone(),
        _ => panic!("{p}"),
    }));
    call(app, "others.read", json!({ "month": M }))["others"].clone()
}

fn sold(n: i64) -> Answer {
    Ok(json!({ "month": M, "currency": "KRW", "until": "2026-11-30", "count": 3, "supply": n }))
}

fn owing(rows: Value) -> Answer {
    Ok(json!({ "day": "2026-11-30", "currency": "KRW", "rows": rows }))
}

fn customers() -> Value {
    json!([{ "id": "1", "name": "달빛 상회", "balance": 220_000, "oldest": "2026-11-20" }, { "id": "2", "name": "구름 문구", "balance": -50_000, "oldest": null }])
}

fn paid(state: &str, pay: Value) -> Answer {
    Ok(json!({ "month": M, "currency": "KRW", "state": state, "pay": pay }))
}

fn gone() -> Answer {
    Err("plugin sales_ledger is not running".into())
}

fn offer(all: &Value, list: &str) -> Value {
    all["offers"].as_array().unwrap().iter().find(|o| o["list"] == list).cloned().unwrap_or(Value::Null)
}

fn take(app: &App, list: &str, stay: Value) -> Value {
    let stamp = offer(&state(app)["others"], list)["stamp"].clone();
    call(app, "others.take", json!({ "month": M, "values": [{ "list": list, "stamp": stamp, "stay": stay }] }))
}

/// The lines of a group, or the customers, with their amounts.
fn lines(app: &App, list: &str) -> Vec<(String, i64)> {
    let m = book::month(&app.db().unwrap(), M).unwrap();
    match book::group(list) {
        Some(g) => m.groups[g].iter().map(|l| (l.name.clone(), l.amount)).collect(),
        None => m.owed.iter().flat_map(|l| &l.rows).map(|r| (r.name.clone(), r.balance)).collect(),
    }
}

fn write(app: &App, group: &str, rows: &[(&str, i64)]) {
    let rows: Vec<Value> = rows.iter().map(|(n, a)| json!({ "name": n, "amount_text": a.to_string() })).collect();
    call(app, "month.save", json!({ "month": M, "groups": { group: { "rows": rows } }, "people_text": "" }));
}

fn named(rows: &[(&str, i64)]) -> Vec<(String, i64)> {
    rows.iter().map(|(n, a)| (n.to_string(), *a)).collect()
}

#[test]
fn nothing_goes_in_until_the_person_puts_it_in() {
    let app = App::test("ko", TODAY);
    let seen = others(&app, sold(900_000), owing(customers()), paid("closed", json!(7_000_000)));
    let of = |list: &str| { let o = offer(&seen, list); (o["plugin"].clone(), o["sum"].clone(), o["asks"].clone()) };
    assert_eq!([of("sales"), of("receivables"), of("labor")], [(json!("sales_ledger"), json!(900_000), json!(false)), (json!("sales_ledger"), json!(220_000), json!(false)), (json!("payroll"), json!(7_000_000), json!(false))]);
    assert_eq!((state(&app)["empty"].clone(), lines(&app, "sales").len()), (json!(true), 0));
    let values: Vec<Value> = seen["offers"].as_array().unwrap().iter().map(|o| json!({ "list": o["list"], "stamp": o["stamp"] })).collect();
    call(&app, "others.take", json!({ "month": M, "values": values }));
    assert_eq!((lines(&app, "sales"), lines(&app, "labor")), (named(&[("매출 (매출 장부)", 900_000)]), named(&[("급여 (급여대장)", 7_000_000)])));
    assert_eq!(lines(&app, "receivables"), named(&[("달빛 상회", 220_000), ("구름 문구", -50_000)]));
    let s = state(&app);
    assert_eq!((&s["receivables"]["as_of"], &s["receivables"]["rows"][0]["days"], &s["others"]["offers"]), (&json!("2026-11-30"), &json!(10), &json!([])));
    assert_eq!((&s["from"]["sales"]["plugin"], &s["from"]["labor"]["plugin"], s["from"]["receivables"]["keys"].as_array().unwrap().len()), (&json!("sales_ledger"), &json!("payroll"), 2));
    assert_eq!(call(&app, "undo", json!({})), json!({ "month": M, "draft": false }));
    let s = state(&app);
    assert_eq!((&s["empty"], &s["from"], s["others"]["offers"].as_array().unwrap().len()), (&json!(true), &json!({}), 3));
}

#[test]
fn asks_which_to_use_when_the_person_wrote_one() {
    let app = App::test("ko", TODAY);
    write(&app, "labor", &[("직원급여", 6_500_000), ("복리후생비", 400_000)]);
    let o = offer(&others(&app, gone(), gone(), paid("closed", json!(7_000_000))), "labor");
    assert_eq!((&o["asks"], &o["now"], o["own"].as_array().unwrap().len()), (&json!(true), &json!(6_900_000), 2));
    let without = json!({ "month": M, "values": [{ "list": "labor", "stamp": o["stamp"] }] });
    assert_eq!(fails(&app, "others.take", without), "error.choose");
    assert_eq!(lines(&app, "labor").len(), 2);

    call(&app, "others.decline", json!({ "month": M, "list": "labor", "on": true }));
    assert_eq!((&offer(&state(&app)["others"], "labor")["declined"], lines(&app, "labor").len()), (&json!(true), 2));
    let benefits = o["own"][1]["key"].clone();
    take(&app, "labor", json!([benefits]));
    assert_eq!(lines(&app, "labor"), named(&[("복리후생비", 400_000), ("급여 (급여대장)", 7_000_000)]));
    assert_eq!(state(&app)["others"]["offers"], json!([]));

    let o = offer(&others(&app, gone(), gone(), paid("closed", json!(7_200_000))), "labor");
    assert_eq!((&o["again"], o["own"].as_array().unwrap().len(), &o["declined"]), (&json!(true), 1, &json!(false)), "the pay taken before is not the person's own");
    take(&app, "labor", json!([]));
    assert_eq!(lines(&app, "labor"), named(&[("급여 (급여대장)", 7_200_000)]));

    write(&app, "labor", &[("급여 (급여대장)", 7_100_000)]);
    let o = offer(&state(&app)["others"], "labor");
    assert_eq!((&o["asks"], &o["own"][0]["same_name"], &state(&app)["from"]), (&json!(true), &json!(true), &json!({})), "corrected by hand it is the person's own");
}

#[test]
fn a_group_said_to_be_none_and_the_same_number_are_no_silent_change() {
    let app = App::test("ko", TODAY);
    call(&app, "none.set", json!({ "month": M, "group": "sales", "on": true }));
    let o = offer(&others(&app, sold(900_000), gone(), gone()), "sales");
    assert_eq!((&o["asks"], &o["none"], &o["now"]), (&json!(true), &json!(true), &json!(0)));
    take(&app, "sales", json!([]));
    assert_eq!(state(&app)["cards"][0]["amount"], 900_000);
    write(&app, "sales", &[("책상", 500_000), ("의자", 400_000)]);
    assert_eq!(state(&app)["others"]["offers"], json!([]), "the same sum");
}

#[test]
fn customers_are_never_there_twice() {
    let app = App::test("ko", TODAY);
    for (name, balance) in [("달빛상회", "100,000"), ("바람 식당", "30,000")] {
        call(&app, "receivable.save", json!({ "month": M, "name": name, "balance_text": balance, "oldest": "" }));
    }
    let o = offer(&others(&app, gone(), owing(customers()), gone()), "receivables");
    let same: Vec<&Value> = o["own"].as_array().unwrap().iter().map(|x| &x["same_name"]).collect();
    assert_eq!(same, [true, false]);
    let all: Vec<Value> = o["own"].as_array().unwrap().iter().map(|x| x["key"].clone()).collect();
    take(&app, "receivables", json!(all));
    assert_eq!(lines(&app, "receivables"), named(&[("바람 식당", 30_000), ("달빛 상회", 220_000), ("구름 문구", -50_000)]));
    let row = db::one(&app.db().unwrap(), "SELECT plugin, row FROM taken WHERE amount = 220000", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).unwrap();
    assert_eq!(row, Some(("sales_ledger".into(), "1".into())));
}

#[test]
fn says_why_a_number_does_not_come() {
    let app = App::test("ko", TODAY);
    let why = |seen: Value| seen["notes"].as_array().unwrap().iter().map(|n| n["why"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(why(others(&app, gone(), gone(), paid("open", Value::Null))), ["open"]);
    assert_eq!(why(others(&app, gone(), gone(), paid("one_person", Value::Null))), ["one_person"]);
    assert!(why(others(&app, gone(), gone(), paid("none", Value::Null))).is_empty());
    let dollars = Ok(json!({ "month": M, "currency": "USD", "until": "2026-11-30", "count": 1, "supply": 500 }));
    let seen = others(&app, dollars.clone(), gone(), gone());
    assert_eq!((&seen["offers"], &seen["notes"][0]["why"], &seen["notes"][0]["currency"]), (&json!([]), &json!("currency"), &json!("USD")));
    write(&app, "sales", &[("책상", 500_000)]);
    assert_eq!(others(&app, dollars, gone(), gone()), json!({ "offers": [], "notes": [] }), "nothing is missing here");
}

#[test]
fn works_on_when_the_others_are_not_there_or_late() {
    let app = App::test("ko", TODAY);
    let nothing = json!({ "offers": [], "notes": [] });
    let late = || Err(LATE.to_string());
    assert_eq!(others(&app, late(), late(), late()), nothing);
    for why in ["plugin payroll is not running", "forbidden: requires.plugins", "forbidden: payroll 0.2.0 is not in range \"^0.1\"", "forbidden: payroll does not provide payroll_month_pay", "method not found: payroll_month_pay"] {
        assert_eq!(offer(&others(&app, sold(900_000), gone(), gone()), "sales")["read_on"], Value::Null);
        let o = offer(&others(&app, late(), late(), late()), "sales");
        assert_eq!((&o["sum"], &o["read_on"]), (&json!(900_000), &json!(TODAY)));
        let gone = || Err(why.to_string());
        assert_eq!(others(&app, gone(), gone(), gone()), nothing, "{why}");
        assert_eq!(others(&app, late(), late(), late()), nothing, "nothing is kept after {why}");
    }
    let other = Ok(json!({ "month": "2026-10", "currency": "KRW", "until": "2026-10-31", "count": 1, "supply": 1 }));
    assert_eq!(others(&app, other, Ok(json!({})), Ok(json!([]))), nothing, "an answer about another month is none");
}

#[test]
fn another_language_puts_no_second_line_in() {
    let app = App::test("ko", TODAY);
    others(&app, gone(), gone(), paid("closed", json!(7_000_000)));
    take(&app, "labor", json!([]));
    app.handle("lang_changed", &json!({ "lang": "en" })).unwrap();
    assert_eq!(others(&app, gone(), gone(), paid("closed", json!(7_000_000))), json!({ "offers": [], "notes": [] }));
    let o = offer(&others(&app, gone(), gone(), paid("closed", json!(7_200_000))), "labor");
    assert_eq!((&o["asks"], &o["again"]), (&json!(false), &json!(true)));
    let args = json!({ "action": "take_from_plugins", "month": M, "values": [{ "value": "labor" }] });
    let card = tools::card(&app, EDIT_FROM, &args, "en").unwrap();
    tools::call(&app, EDIT_FROM, &args, Some(&card["stamp"]), false).unwrap();
    assert_eq!(lines(&app, "labor"), named(&[("Pay (Payroll)", 7_200_000)]));
}

/// Payroll 0.1.3 and Sales ledger 0.1.2 do not have the tools yet.
#[test]
fn what_is_put_in_stays_with_an_older_plugin() {
    let app = App::test("ko", TODAY);
    write(&app, "other", &[("임차료", 700_000)]);
    let all = || others(&app, sold(900_000), owing(customers()), paid("closed", json!(7_000_000)));
    all();
    take(&app, "sales", json!([]));
    let old = |why: &str| Err(why.to_string());
    let seen = others(&app, old("forbidden: sales_ledger does not provide sales_ledger_month_sales"), old("method not found: sales_ledger_owed_on_day"), old("forbidden: payroll does not provide payroll_month_pay"));
    assert_eq!(seen, json!({ "offers": [], "notes": [] }));
    assert_eq!((lines(&app, "sales"), lines(&app, "other")), (named(&[("매출 (매출 장부)", 900_000)]), named(&[("임차료", 700_000)])));
    assert_eq!(state(&app)["from"]["sales"]["plugin"], "sales_ledger");
    assert_eq!(all()["offers"].as_array().unwrap().len(), 2, "updated, they are offered again");
}

#[test]
fn what_changed_meanwhile_is_not_put_in() {
    let app = App::test("ko", TODAY);
    let stamp = offer(&others(&app, sold(900_000), gone(), gone()), "sales")["stamp"].clone();
    let args = json!({ "month": M, "values": [{ "list": "sales", "stamp": stamp }] });
    write(&app, "sales", &[("책상", 500_000)]);
    assert_eq!(fails(&app, "others.take", args), "error.others_changed");
    assert_eq!((lines(&app, "sales"), fails(&app, "others.take", json!({ "month": M, "values": [] }))), (named(&[("책상", 500_000)]), "error.nothing_on".into()));
}

#[test]
fn a_month_of_the_sample_is_left_alone() {
    let app = App::test("ko", TODAY);
    call(&app, "sample.load", json!({}));
    *lock(&app.host.stand_in) = Some(Arc::new(|_| Ok(json!({ "month": "2026-10", "currency": "KRW", "until": "2026-10-31", "count": 3, "supply": 5 }))));
    assert_eq!(call(&app, "others.read", json!({ "month": "2026-10" }))["others"]["offers"], json!([]));
}

#[test]
fn an_assistant_does_the_same_with_a_card() {
    let app = App::test("ko", TODAY);
    write(&app, "labor", &[("직원급여", 6_500_000), ("복리후생비", 400_000)]);
    others(&app, sold(900_000), gone(), paid("closed", json!(7_000_000)));
    let seen = tools::call(&app, "business_overview_from_plugins", &json!({ "month": M }), None, false).unwrap()["result"].clone();
    assert_eq!((&seen["values"][0]["amount"], &seen["values"][0]["yours"], &seen["values"][1]["yours"]["sum"]), (&json!(900_000), &Value::Null, &json!(6_900_000)));
    let args = |labor: Value| json!({ "action": "take_from_plugins", "month": M, "values": [{ "value": "sales" }, labor] });
    let refused = tools::card(&app, EDIT_FROM, &args(json!({ "value": "labor" })), "ko").unwrap_err().1;
    assert!(refused.contains("Ask the user") && refused.contains("직원급여"), "{refused}");
    let args = args(json!({ "value": "labor", "stays": ["복리후생비"] }));
    assert!(tools::call(&app, EDIT_FROM, &args, None, false).is_err() && tools::call(&app, EDIT_FROM, &args, None, true).is_err());
    let card = tools::card(&app, EDIT_FROM, &args, "ko").unwrap();
    let said = card["rows"].to_string();
    assert!(said.contains("6,900,000원 → 7,400,000원") && said.contains("인건비 (급여대장)") && said.contains("직원급여"), "{card}");
    tools::call(&app, EDIT_FROM, &args, Some(&card["stamp"]), false).unwrap();
    assert_eq!((lines(&app, "sales").len(), lines(&app, "labor")), (1, named(&[("복리후생비", 400_000), ("급여 (급여대장)", 7_000_000)])));
    let all = tools::call(&app, "business_overview_overview", &json!({ "month": M }), None, false).unwrap();
    assert_eq!(all["result"]["from_plugins"], json!({ "sales": "sales_ledger", "labor": "payroll" }));
}

#[test]
fn an_assistant_keeps_the_number_of_the_user() {
    let app = App::test("ko", TODAY);
    write(&app, "labor", &[("직원급여", 6_500_000)]);
    others(&app, sold(900_000), gone(), paid("closed", json!(7_000_000)));
    let keep = |value: &str, on: bool| tools::call(&app, EDIT_FROM, &json!({ "action": "keep_own", "month": M, "value": value, "on": on }), None, false);
    let declined = || offer(&state(&app)["others"], "labor")["declined"].clone();
    keep("labor", true).unwrap();
    assert_eq!((declined(), lines(&app, "labor")), (json!(true), named(&[("직원급여", 6_500_000)])));
    keep("labor", false).unwrap();
    assert_eq!(declined(), json!(false));
    assert!(keep("sales", true).unwrap_err().1.contains("no `sales` of the user's own"));
    assert!(keep("receivables", true).unwrap_err().1.contains("no `receivables` to put in"));
}

#[test]
fn a_kept_file_of_the_first_version_goes_on() {
    let dir = std::env::temp_dir().join(format!("business_overview-old-{}-{}", std::process::id(), day::now_ms()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("test.sqlite");
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch(include_str!("../migrations/0001_init.sql")).unwrap();
    old.execute_batch(
        r#"PRAGMA user_version = 1; INSERT INTO lines (month, grp, name, key, amount) VALUES ('2026-11', 'sales', '책상', '책상', 500);
           INSERT INTO settings VALUES ('undo', '{"month":"2026-11","before":{"items":[],"months":{"2026-11":{"lines":[[1,"2026-11","sales","의자","의자",300,0]]}}},"draft":{"text":"글","status":"text"}}')"#,
    )
    .unwrap();
    drop(old);
    let c = db::open(&path).unwrap();
    let sum = || book::month(&c, M).unwrap().sum(book::SALES);
    assert_eq!((db::count(&c, "PRAGMA user_version", []).unwrap(), sum()), (3, Some(500)));
    book::restore(&c, &db::setting(&c, "undo").unwrap()["before"]).unwrap();
    assert_eq!(sum(), Some(300), "what the first version kept to undo still goes back");
    book::restore(&c, &json!({ "items": [], "months": { "2026-11": { "taken": [["2026-11", "sales", "의자", "sales_ledger", "", 300]] } } })).unwrap();
    assert_eq!(db::count(&c, "SELECT amount FROM taken WHERE qty IS NULL", []).unwrap(), 300, "and so does what 0.1.1 kept");
}

/// Only the inventory answers.
fn stocked(app: &App, answer: Answer) -> Value {
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| if p["id"] == "inventory" {
        assert_eq!((&p["method"], &p["args"]), (&json!("inventory_on_day"), &json!({ "day": "2026-11-30" })), "the last day of a month that is over");
        answer.clone().map(|v| json!({ "summary": "4 items at the end of 2026-11-30.", "result": v }))
    } else { gone() }));
    call(app, "others.read", json!({ "month": M }))["others"].clone()
}

fn goods(items: Value, unknown: i64) -> Answer {
    Ok(json!({ "day": "2026-11-30", "currency": null, "items": items, "unknown": unknown }))
}

fn thing(id: i64, name: &str, stock: Value, price: Value, amount: Value) -> Value {
    json!({ "id": id, "name": name, "detail": "", "sku": format!("S-{id}"), "stock": stock, "price": price, "amount": amount })
}

fn shelf() -> Value {
    json!([thing(1, "머그컵", json!(10), json!(3000), json!(30_000)), thing(2, "접시", json!(4), json!(null), json!(null)), thing(3, "쟁반", json!(-2), json!(5000), json!(-10_000)), thing(4, "원두", json!(0.1234), json!(100_000), json!(12_340))])
}

fn stock_rows(app: &App) -> Vec<(String, i64, Option<i64>)> {
    book::month(&app.db().unwrap(), M).unwrap().stock.iter().flat_map(|l| &l.rows).map(|r| (r.name.clone(), r.qty, r.amount())).collect()
}

#[test]
fn stock_comes_with_what_does_not_count() {
    let app = App::test("ko", TODAY);
    let o = offer(&stocked(&app, goods(shelf(), 1)), "stock");
    assert_eq!((&o["sum"], &o["until"], &o["left"], &o["no_currency"], &o["asks"]), (&json!(42_340), &json!("2026-11-30"), &json!(1), &json!(true), &json!(false)));
    let outs: Vec<&Value> = o["rows"].as_array().unwrap().iter().map(|r| &r["out"]).collect();
    assert_eq!(outs, [&json!(null), &json!("no_price"), &json!("negative"), &json!(null)]);
    assert_eq!((&o["rows"][1]["amount"], stock_rows(&app).len()), (&json!(null), 0), "without a price it is not 0, and nothing is in yet");
    take(&app, "stock", json!([]));
    let s = state(&app);
    assert_eq!((&s["stock"]["sum"], &s["stock"]["as_of"], &s["from"]["stock"]["all"], &s["others"]["offers"]), (&json!(42_340), &json!("2026-11-30"), &json!(true), &json!([])));
    assert_eq!(stock_rows(&app)[3], ("원두".into(), 123, Some(12_340)));
    assert!(s["stock"]["rows"].as_array().unwrap().iter().all(|r| !r["marks"].to_string().contains("mismatch")), "{}", s["stock"]["rows"]);
    call(&app, "undo", json!({}));
    assert_eq!((stock_rows(&app).len(), &state(&app)["from"]), (0, &json!({})));
}

#[test]
fn stock_of_the_persons_own_is_asked_about() {
    let app = App::test("ko", TODAY);
    for (name, qty, price) in [("머그 컵", "8", "3000"), ("포장 상자", "100", "50")] {
        call(&app, "stock.save", json!({ "month": M, "name": name, "qty_text": qty, "price_text": price, "amount_text": "", "safety_text": "" }));
    }
    let o = offer(&stocked(&app, goods(shelf(), 0)), "stock");
    assert_eq!((&o["asks"], &o["now"], &o["own"][0]["same_name"], &o["own"][1]["same_name"]), (&json!(true), &json!(29_000), &json!(true), &json!(false)));
    let bare = json!({ "month": M, "values": [{ "list": "stock", "stamp": o["stamp"] }] });
    assert_eq!((fails(&app, "others.take", bare), stock_rows(&app).len()), ("error.choose".into(), 2));
    take(&app, "stock", json!([o["own"][1]["key"]]));
    assert_eq!((stock_rows(&app).len(), &state(&app)["stock"]["sum"], &state(&app)["from"]["stock"]["all"]), (5, &json!(47_340), &json!(false)));

    call(&app, "month.delete", json!({ "month": M, "parts": ["amounts"] }));
    let row = state(&app)["stock"]["rows"].as_array().unwrap().iter().find(|r| r["name"] == "접시").unwrap().clone();
    assert_eq!(state(&app)["others"]["offers"], json!([]), "its marks stay when only the amounts go");
    call(&app, "stock.save", json!({ "month": M, "id": row["id"], "name": "접시", "qty_text": "6", "price_text": "", "amount_text": "", "safety_text": "" }));
    let o = offer(&state(&app)["others"], "stock");
    let own: Vec<&Value> = o["own"].as_array().unwrap().iter().map(|r| &r["name"]).collect();
    assert_eq!((&o["again"], own), (&json!(true), vec![&json!("포장 상자"), &json!("접시")]), "a quantity corrected by hand is the person's own, also without a price");
}

#[test]
fn stock_says_when_it_cannot_all_come() {
    let app = App::test("ko", TODAY);
    let many = |n: i64| goods((0..n).map(|i| thing(i, &format!("품목 {i}"), json!(1), json!(10), json!(10))).collect(), 0);
    let o = offer(&stocked(&app, many(2000)), "stock");
    assert_eq!((&o["sum"], o["rows"].as_array().unwrap().len(), &o["left"]), (&json!(20_000), 2000, &json!(0)));
    let note = |seen: Value| { let n = &seen["notes"][0]; (seen["offers"].clone(), n["why"].clone(), n["n"].clone()) };
    assert_eq!(note(stocked(&app, many(2001))), (json!([]), json!("many"), json!(2001)));
    assert_eq!(note(stocked(&app, goods(json!([]), 3))), (json!([]), json!("left"), json!(3)));
    assert_eq!(stocked(&app, goods(json!([]), 0)), json!({ "offers": [], "notes": [] }));
    let o = offer(&stocked(&app, goods(json!([thing(1, "컵", json!(1), json!(10), json!(10)), thing(2, "금괴", json!(900_000_000), json!(900_000_000), json!(8.1e17))]), 1)), "stock");
    assert_eq!((&o["sum"], &o["left"]), (&json!(10), &json!(2)), "a number that is too large is told, not dropped");
    let dollars = Ok(json!({ "day": "2026-11-30", "currency": "USD", "items": shelf(), "unknown": 0 }));
    assert_eq!(stocked(&app, dollars)["notes"][0]["why"], "currency");
}

#[test]
fn products_of_one_name_stay_apart() {
    let app = App::test("ko", TODAY);
    let named = |id: i64, name: &str, detail: &str, sku: &str| json!({ "id": id, "name": name, "detail": detail, "sku": sku, "stock": 1, "price": 10, "amount": 10 });
    let long = "가".repeat(200);
    let all = json!([named(1, "티셔츠", "S", "A"), named(2, "티셔츠", "M", "B"), named(3, "티셔츠", "M", "C"), named(4, "모자", "", "H-1"), named(5, "모 자", "", "H-2"), named(6, "모자", "", "H2"), named(7, &long, "", "L-1"), named(8, &long, "", "L-2")]);
    let o = offer(&stocked(&app, goods(all, 0)), "stock");
    let names: Vec<&str> = o["rows"].as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap()).collect();
    assert_eq!(names[..6], ["티셔츠 (S)", "티셔츠 (M)", "티셔츠 (M, C)", "모자", "모 자 (H-2)", "모자 (6)"]);
    assert!(names[7].ends_with("(L-2)") && names[7].chars().count() == book::PRODUCT_MAX);
    assert_eq!((&o["sum"], &o["left"]), (&json!(80), &json!(0)));
}

#[test]
fn stock_works_on_without_the_inventory() {
    let app = App::test("ko", TODAY);
    let nothing = json!({ "offers": [], "notes": [] });
    for why in ["plugin inventory is not running", "forbidden: inventory 0.2.0 is not in range \"^0.1\"", "forbidden: inventory does not provide inventory_on_day", "method not found: inventory_on_day"] {
        stocked(&app, goods(shelf(), 0));
        assert_eq!(offer(&stocked(&app, Err(LATE.into())), "stock")["read_on"], json!(TODAY));
        assert_eq!(stocked(&app, Err(why.into())), nothing, "{why}");
    }
    let mut today = goods(shelf(), 0).unwrap();
    today["day"] = json!(TODAY);
    assert_eq!(stocked(&app, Ok(today)), nothing, "today's stock is not that of November");
}

#[test]
fn an_assistant_puts_the_stock_in() {
    let app = App::test("ko", TODAY);
    stocked(&app, goods(shelf(), 1));
    let seen = tools::call(&app, "business_overview_from_plugins", &json!({ "month": M }), None, false).unwrap()["result"]["values"][0].clone();
    assert_eq!((&seen["value"], &seen["amount"], &seen["products_not_read"], &seen["products"][1]), (&json!("stock"), &json!(42_340), &json!(1), &json!({ "name": "접시", "quantity": 4.0, "amount": null, "left_out": "no_price" })));
    let args = json!({ "action": "take_from_plugins", "month": M, "values": [{ "value": "stock" }] });
    let card = tools::card(&app, EDIT_FROM, &args, "ko").unwrap();
    assert!(card["rows"].to_string().contains("재고 (재고 관리)"), "{card}");
    tools::call(&app, EDIT_FROM, &args, Some(&card["stamp"]), false).unwrap();
    assert_eq!(stock_rows(&app).len(), 4);
}
