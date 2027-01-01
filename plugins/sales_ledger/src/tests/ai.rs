//! Reading a text, writing to customers and the tools, without a model: a stand-in gives the answers.
use super::won;
use crate::app::App;
use crate::rpc::lock;
use crate::contract::{self, EDITS};
use crate::{chase, draft, reader, tools};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const TODAY: &str = "2026-12-29";

fn app() -> Arc<App> {
    App::test("ko", TODAY)
}

fn call(app: &Arc<App>, name: &str, args: Value) -> Value {
    app.call(name, &args).unwrap_or_else(|e| panic!("{name}: {}", e.1))
}

fn fails(app: &Arc<App>, name: &str, args: Value) -> String {
    app.call(name, &args).expect_err(name).1
}

/// With the made-up ledger in it.
fn loaded() -> Arc<App> {
    let app = app();
    call(&app, "sample.load", json!({}));
    app
}

fn answers(app: &App, f: impl Fn(&Value) -> Result<Value, String> + Send + Sync + 'static) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |asked| f(asked).map(|v| json!({ "value": v }))));
}

/// Reads a text to the end with this answer of the model.
fn read(app: &Arc<App>, text: &str, answer: Value) -> Value {
    answers(app, move |_| Ok(answer.clone()));
    let (id, run) = app.write(|cx| draft::begin(cx, &json!({ "text": text }))).unwrap();
    reader::work(app, id, &run);
    call(app, "draft.get", json!({ "id": id }))
}

fn sale(customer: &str, quote: &str, lines: Value) -> Value {
    json!({ "customer": customer, "customer_id": null, "date": TODAY, "tax": null, "same_as_last": false, "is_return": false, "memo": "", "quotes": [quote], "lines": lines })
}

fn line(item: &str, qty: Value) -> Value {
    json!({ "item": item, "item_id": null, "qty": qty, "unit": null, "price": null })
}

fn paid(payer: &str, amount: Value, quote: &str) -> Value {
    json!({ "payer": payer, "customer_id": null, "date": TODAY, "amount": amount, "method": "bank", "memo": "", "quotes": [quote] })
}

fn sales(of: Vec<Value>) -> Value {
    json!({ "sales": of, "payments": [] })
}

fn payments(of: Vec<Value>) -> Value {
    json!({ "sales": [], "payments": of })
}

fn with(mut v: Value, more: Value) -> Value {
    more.as_object().unwrap().iter().for_each(|(k, x)| v[k] = x.clone());
    v
}

/// The marks of a card without the common part of their keys.
fn marks(v: &Value) -> Vec<String> {
    let name = |m: &Value| format!("{}:{}", m["level"].as_str().unwrap(), m["key"].as_str().unwrap().trim_start_matches("draft.mark."));
    v["marks"].as_array().unwrap().iter().map(name).collect()
}

fn state(app: &Arc<App>) -> Value {
    call(app, "state", json!({}))
}

fn customer(app: &Arc<App>, name: &str) -> Value {
    state(app)["customers"].as_array().unwrap().iter().find(|c| c["name"] == name).cloned().unwrap_or_else(|| panic!("no {name}"))
}

fn item(app: &Arc<App>, name: &str) -> Value {
    state(app)["items"].as_array().unwrap().iter().find(|c| c["name"] == name).cloned().unwrap_or_else(|| panic!("no {name}"))
}

/// The ledger without what only counts looks.
fn ledger(app: &Arc<App>) -> Value {
    let s = state(app);
    json!([s["customers"], s["items"], s["top"], call(app, "sales.list", json!({ "limit": 1000 }))])
}

/// The answer to the sample text, as a model gives it.
fn sample_answer() -> Value {
    json!({
        "sales": [
            with(sale("달팽이 카페", "달팽이 카페: 안녕하세요! 종이컵 10박스, 냅킨 3박스 부탁드려요. 내일 오전까지 받을 수 있을까요?", json!([with(line("종이컵", json!(10)), json!({ "unit": "박스" })), with(line("냅킨", json!(3)), json!({ "unit": "박스" }))])), json!({ "memo": "내일 오전까지" })),
            with(sale("솔방울 식당", "솔방울 식당: 저희는 지난번이랑 똑같이 보내 주세요", json!([])), json!({ "same_as_last": true })),
        ],
        "payments": [paid("달팽이카페", json!(484000), "12/29 10:12 입금 484,000원 달팽이카페"), paid("한노을", json!(165000), "12/29 13:05 입금 165,000원 한노을")],
    })
}

#[test]
fn the_sample_text_goes_in_and_comes_back() {
    let app = loaded();
    let was = ledger(&app);
    let text = call(&app, "sample.text", json!({}))["text"].as_str().unwrap().to_string();
    let d = read(&app, &text, sample_answer());
    assert_eq!((&d["state"], &d["lost"], &d["can_apply"]), (&json!("ready"), &json!(0), &json!(true)));
    let (a, b) = (&d["sales"][0], &d["sales"][1]);
    assert_eq!((&a["total"], &a["memo"], &a["lines"][0]["price"], &a["lines"][1]["price"]), (&json!(431_200), &json!("내일 오전까지"), &json!(won(32_000)), &json!(won(24_000))));
    assert_eq!((marks(a), a["on"].clone()), (vec![], json!(true)));
    assert_eq!((&b["total"], &b["over"], marks(b)), (&json!(616_000), &json!(232_000), vec!["check:over".into(), "info:same_as_last".into()]));
    assert_eq!((marks(&d["payments"][0]), marks(&d["payments"][1])), (vec!["info:same_amount".to_string()], vec!["info:same_amount".to_string()]));
    assert_eq!(d["payments"][0]["marks"][0]["vars"]["date"], "2026-11-26");
    assert_eq!(d["payments"][1]["customer_id"], customer(&app, "노을 꽃집")["id"]);
    let unused: Vec<&str> = d["unused"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
    assert_eq!(unused.len(), 4);
    assert!(unused[1].starts_with("물결 서점:") && unused[3].contains("출금"));
    assert_eq!(ledger(&app), was);

    let d = call(&app, "draft.apply", json!({ "id": d["id"] }));
    let told = &d["applied"];
    assert_eq!((&told["sales"], &told["payments"], &told["customers"], &told["before"], &told["after"]), (&json!(2), &json!(2), &json!(0), &json!(867_100), &json!(383_100)));
    assert_eq!(state(&app)["top"]["receivable"], 2_657_900);
    let first = call(&app, "sale.get", json!({ "id": told["sale_ids"][0] }));
    assert_eq!((&first["before"], &first["after"]), (&json!(765_600), &json!(1_196_800)));
    // Pressed twice.
    assert_eq!(call(&app, "draft.apply", json!({ "id": d["id"] }))["applied"], *told);
    assert_eq!(state(&app)["draft"]["state"], "applied");

    assert_eq!(call(&app, "draft.undo_check", json!({ "id": d["id"] })), json!({ "can": true, "kept": 0 }));
    assert_eq!(call(&app, "draft.undo", json!({ "id": d["id"] })), json!({ "kept": 0 }));
    assert_eq!(ledger(&app), was);
    assert_eq!(state(&app)["draft"]["state"], "ready");
}

#[test]
fn names_lead_to_what_is_there() {
    let app = loaded();
    let text = "(주)달팽이  카페 종이컵 1\n한노을 종이컵 1\n모르는집 종이컵 1\n달팽 종이컵 1";
    let (snail, sunset) = (customer(&app, "달팽이 카페")["id"].clone(), customer(&app, "노을 꽃집")["id"].clone());
    let one = || json!([line("종이컵", json!(1))]);
    let d = read(&app, text, sales(vec![
        // A name that is there is stronger than the id the model pointed at.
        with(sale("(주)달팽이 카페", "(주)달팽이 카페 종이컵 1", one()), json!({ "customer_id": sunset })),
        sale("한노을", "한노을 종이컵 1", one()),
        with(sale("모르는집", "모르는집 종이컵 1", one()), json!({ "customer_id": 9999 })),
        with(sale("달팽", "달팽 종이컵 1", one()), json!({ "customer_id": snail })),
    ]));
    let of = |n: usize| d["sales"][n]["customer_id"].clone();
    assert_eq!((of(0), of(1), of(2), of(3)), (snail.clone(), sunset, Value::Null, snail));
    assert_eq!((marks(&d["sales"][2]), &d["sales"][2]["on"]), (vec!["fix:customer".to_string()], &json!(false)));
}

#[test]
fn money_that_may_be_a_sum_is_not_taken_as_a_price() {
    let app = loaded();
    let l = |amount: i64| json!([with(line("종이컵", json!(3)), json!({ "amount": amount }))]);
    let text = "달팽이 카페 종이컵 3박스 31000원\n물결 서점 종이컵 3박스 105600원";
    let d = read(&app, text, sales(vec![sale("달팽이 카페", "달팽이 카페 종이컵 3박스 31000원", l(31_000)), sale("물결 서점", "물결 서점 종이컵 3박스 105600원", l(105_600))]));
    assert_eq!((marks(&d["sales"][0]), &d["sales"][0]["lines"][0]["price"]), (vec!["check:sum".to_string()], &json!(won(32_000))));
    assert_eq!(marks(&d["sales"][1]), Vec::<String>::new());
    // A price that a person typed settles it.
    let mut typed = d["sales"].clone();
    (typed[0]["lines"][0]["price"], typed[0]["lines"][0]["by"]) = (json!(won(30_000)), json!("hand"));
    let d = call(&app, "draft.edit", json!({ "id": d["id"], "sales": typed, "payments": [] }));
    assert_eq!((marks(&d["sales"][0]), &d["sales"][0]["lines"][0]["from"]["kind"]), (vec![], &json!("hand")));
}

#[test]
fn whoever_paid_is_not_asked_again() {
    let app = loaded();
    answers(&app, |_| Err("no".into()));
    assert_eq!(write(&app, "soft")["rows"].as_array().unwrap().len(), 2);
    let snail = call(&app, "state", json!({}))["customers"].as_array().unwrap().iter().find(|c| c["name"] == "달팽이 카페").unwrap()["id"].clone();
    call(&app, "payment.save", json!({ "customer_id": snail, "date": TODAY, "amount": 484_000, "method": "bank" }));
    let c = state(&app)["chase"].clone();
    assert_eq!((c["rows"].as_array().unwrap().iter().any(|r| r["customer_id"] == snail), &c["stale"]), (false, &json!(true)));
    call(&app, "sample.clear", json!({}));
    assert_eq!(state(&app)["chase"], Value::Null);
}

#[test]
fn numbers_that_the_text_does_not_have_are_marked() {
    let app = loaded();
    let text = "달팽이 카페 입금 48만원\n달팽이 카페 입금 1,250,000원\n달팽이 카페 종이컵 2박스 31000원\n달팽이 카페 냅킨 2박스 2.3만";
    let l = |name: &str, price: i64| json!([with(line(name, json!(2)), json!({ "price": price }))]);
    let d = read(&app, text, json!({
        "sales": [sale("달팽이 카페", "달팽이 카페 종이컵 2박스 31000원", l("종이컵", 31000)), sale("달팽이 카페", "달팽이 카페 냅킨 2박스 2.3만", l("냅킨", 23000))],
        "payments": [paid("달팽이 카페", json!(480000), "달팽이 카페 입금 48만원"), paid("달팽이 카페", json!(1250000), "입금 1,250,000원")],
    }));
    assert_eq!((marks(&d["payments"][0]), marks(&d["payments"][1])), (vec!["check:number".to_string()], vec![]));
    assert_eq!(d["payments"][0]["marks"][0]["vars"]["n"], "480,000");
    assert_eq!((marks(&d["sales"][0]), marks(&d["sales"][1])), (vec![], vec!["check:number".to_string()]));
    assert_eq!((&d["sales"][0]["lines"][0]["from"]["kind"], &d["sales"][0]["lines"][0]["price"]), (&json!("text"), &json!(won(31000))));
    // Still to be checked, not blocked.
    assert_eq!(d["payments"][0]["on"], true);
}

#[test]
fn units_days_and_missing_values_are_marked() {
    let app = loaded();
    let text = "달팽이 카페 종이컵 3개\n달팽이 카페 냅킨\n달팽이 카페 새것 1\n달팽이 카페 쇼핑백 1\n노을 꽃집 쇼핑백 1\n달팽이 카페 아무거나";
    let q = |l: Value, day: Value, quote: &str| with(sale("달팽이 카페", quote, l), json!({ "date": day }));
    let d = read(&app, text, sales(vec![
        q(json!([with(line("종이컵", json!(3)), json!({ "unit": "개" }))]), Value::Null, "달팽이 카페 종이컵 3개"),
        q(json!([line("냅킨", Value::Null)]), json!(TODAY), "달팽이 카페 냅킨"),
        q(json!([line("새것", json!(1))]), json!(TODAY), "달팽이 카페 새것 1"),
        q(json!([line("쇼핑백", json!(1))]), json!("2026-12-30"), "달팽이 카페 쇼핑백 1"),
        with(q(json!([line("쇼핑백", json!(1))]), json!("2026-01-01"), "노을 꽃집 쇼핑백 1"), json!({ "customer": "노을 꽃집" })),
        q(json!([]), json!(TODAY), "달팽이 카페 아무거나"),
    ]));
    let of = |n: usize| marks(&d["sales"][n]);
    assert_eq!(of(0), ["check:date_guess", "check:unit"]);
    assert_eq!(d["sales"][0]["marks"][1]["vars"], json!({ "text": "개", "item": "박스" }));
    assert_eq!(d["sales"][0]["date"], TODAY);
    assert_eq!(of(1), ["fix:qty"]);
    assert_eq!(of(2), ["fix:item", "fix:price"]);
    assert_eq!(of(3), ["fix:date_late"]);
    assert_eq!(of(4), ["fix:date_opening"]);
    assert_eq!(of(5), ["fix:no_lines"]);
    assert_eq!(d["can_apply"], true);
    assert_eq!(fails(&app, "draft.undo", json!({ "id": d["id"] })), "error.changed");
}

#[test]
fn what_is_there_already_stays_out_unless_told() {
    let app = loaded();
    // Five days ago: 8 cups. 30 days ago: 422,400 received.
    let text = "달팽이 카페 종이컵 8\n달팽이 카페 422,400";
    let answer = json!({ "sales": [with(sale("달팽이 카페", "달팽이 카페 종이컵 8", json!([line("종이컵", json!(8))])), json!({ "date": "2026-12-24" }))],
        "payments": [with(paid("달팽이 카페", json!(422400), "달팽이 카페 422,400"), json!({ "date": "2026-11-29" }))] });
    let d = read(&app, text, answer);
    assert_eq!((marks(&d["sales"][0]), marks(&d["payments"][0])), (vec!["check:there".to_string()], vec!["check:there".to_string()]));
    assert_eq!((&d["sales"][0]["on"], &d["sales"][0]["blocked"], &d["can_apply"]), (&json!(false), &json!(false), &json!(false)));
    assert_eq!(fails(&app, "draft.apply", json!({ "id": d["id"] })), "error.nothing_on");
    let mut sent = d.clone();
    sent["payments"][0]["chosen"] = json!({ "on": true, "there": true });
    let d = call(&app, "draft.edit", sent);
    assert_eq!((&d["payments"][0]["on"], &d["sales"][0]["on"]), (&json!(true), &json!(false)));
    assert_eq!(call(&app, "draft.apply", json!({ "id": d["id"] }))["applied"]["payments"], 1);
}

#[test]
fn the_same_as_last_time_is_copied() {
    let app = loaded();
    let snail = customer(&app, "달팽이 카페")["id"].clone();
    let (cup, bag) = (item(&app, "종이컵"), item(&app, "쇼핑백"));
    call(&app, "sale.save", json!({ "customer_id": snail, "date": "2026-12-28", "tax_mode": "included", "lines": [
        { "item_id": cup["id"], "qty": 2000, "price": won(30000), "by": "hand" }, { "item_id": bag["id"], "qty": 1500, "price": won(16000), "by": "hand" }, { "discount": true, "name": "할인", "qty": 1000, "price": won(-1000), "by": "hand" }] }));
    let text = "달팽이 카페 지난번처럼\n달팽이 카페 지난번처럼 쇼핑백 5\n달팽이 카페 지난번에서 쇼핑백 빼고 냅킨 1\n새집 지난번처럼";
    let same = |quote: &str, lines: Value| with(sale("달팽이 카페", quote, lines), json!({ "same_as_last": true }));
    let d = read(&app, text, sales(vec![
        same("달팽이 카페 지난번처럼", json!([])),
        same("달팽이 카페 지난번처럼 쇼핑백 5", json!([line("쇼핑백", json!(5))])),
        same("달팽이 카페 지난번에서 쇼핑백 빼고 냅킨 1", json!([line("쇼핑백", json!(0)), line("냅킨", json!(1))])),
        with(same("새집 지난번처럼", json!([])), json!({ "customer": "새집" })),
    ]));
    let got = |n: usize| d["sales"][n]["lines"].as_array().unwrap().iter().map(|l| (l["name"].as_str().unwrap(), l["qty"].as_i64().unwrap(), l["price"].as_i64().map(|p| p / won(1)))).collect::<Vec<_>>();
    // The discount of last time is not copied.
    assert_eq!(got(0), [("종이컵", 2000, Some(30000)), ("쇼핑백", 1500, Some(16000))]);
    assert_eq!((&d["sales"][0]["tax_mode"], marks(&d["sales"][0]).contains(&"info:same_as_last".to_string())), (&json!("included"), true));
    assert_eq!(got(1), [("종이컵", 2000, Some(30000)), ("쇼핑백", 5000, Some(16000))]);
    assert_eq!(got(2).iter().map(|l| (l.0, l.1)).collect::<Vec<_>>(), [("종이컵", 2000), ("냅킨", 1000)]);
    assert_eq!(marks(&d["sales"][3]), ["fix:customer", "fix:no_lines"]);
    // Once the new name has a customer, there is no last sale to copy.
    let d = call(&app, "draft.pick", json!({ "id": d["id"], "what": "customer", "said": "새집", "to": "new" }));
    assert!(marks(&d["sales"][3]).iter().any(|m| m.starts_with("fix:no_")));
    let d = call(&app, "draft.pick", json!({ "id": d["id"], "what": "customer", "said": "새집", "to": customer(&app, "물결 서점")["id"] }));
    assert_eq!((marks(&d["sales"][3]), &d["sales"][3]["lines"][0]["name"]), (vec!["info:same_as_last".to_string()], &json!("쇼핑백")));
}

#[test]
fn prices_follow_the_customers_discount_and_returns_turn_the_quantity() {
    let app = loaded();
    let text = "초록지붕 공방 종이컵 10\n물결 서점 쇼핑백 2 반품";
    let d = read(&app, text, sales(vec![
        sale("초록지붕 공방", "초록지붕 공방 종이컵 10", json!([line("종이컵", json!(10))])),
        with(sale("물결 서점", "물결 서점 쇼핑백 2 반품", json!([line("쇼핑백", json!(2))])), json!({ "is_return": true })),
    ]));
    let l = &d["sales"][0]["lines"][0];
    assert_eq!((&l["price"], &l["from"], &l["by"]), (&json!(won(28_800)), &json!({ "kind": "base", "rate": 1000 }), &json!("auto")));
    assert_eq!((&d["sales"][1]["lines"][0]["qty"], &d["sales"][1]["total"]), (&json!(-2000), &json!(-33_000)));
}

#[test]
fn a_payer_is_taught_and_forgotten_again() {
    let app = loaded();
    let was = ledger(&app);
    let d = read(&app, "입금 100원 김모름", payments(vec![paid("김모름", json!(100), "입금 100원 김모름")]));
    assert_eq!((marks(&d["payments"][0]), &d["payments"][0]["learn"]), (vec!["fix:customer".to_string()], &json!(false)));
    let d = call(&app, "draft.pick", json!({ "id": d["id"], "what": "payer", "said": "김모름", "to": customer(&app, "물결 서점")["id"] }));
    let p = &d["payments"][0];
    assert_eq!((&p["learn"], &p["remember"], &p["on"], marks(p)), (&json!(true), &json!(true), &json!(true), vec![]));
    call(&app, "draft.apply", json!({ "id": d["id"] }));
    assert_eq!(customer(&app, "물결 서점")["payers"], json!(["김모름"]));
    let e = read(&app, "입금 200원 김모름", payments(vec![paid("김모름", json!(200), "입금 200원 김모름")]));
    assert_eq!(e["payments"][0]["customer_id"], customer(&app, "물결 서점")["id"]);
    call(&app, "draft.undo", json!({ "id": d["id"] }));
    assert_eq!(ledger(&app), was);
}

#[test]
fn a_tick_outlives_a_card_that_was_blocked() {
    let app = loaded();
    let d = read(&app, "달팽이 카페 종이컵 3\n달팽이 카페 냅킨 3", sales(vec![sale("달팽이 카페", "달팽이 카페 종이컵 3", json!([line("종이컵", json!(3))])), sale("달팽이 카페", "달팽이 카페 냅킨 3", json!([line("냅킨", json!(3))]))]));
    let change = |d: &Value, f: &dyn Fn(&mut Value)| {
        let mut sent = d.clone();
        f(&mut sent["sales"][0]);
        call(&app, "draft.edit", sent)
    };
    let d = change(&d, &|s| s["chosen"] = json!({ "on": false, "there": false }));
    assert_eq!((&d["sales"][0]["on"], &d["sales"][1]["on"]), (&json!(false), &json!(true)));
    let d = change(&d, &|s| s["lines"][0]["qty"] = Value::Null);
    assert_eq!(d["sales"][0]["blocked"], true);
    let d = change(&d, &|s| s["lines"][0]["qty"] = json!(4000));
    assert_eq!((&d["sales"][0]["blocked"], &d["sales"][0]["on"]), (&json!(false), &json!(false)));
    // Ticked before it became one that is there already: that has to be said again.
    let d = change(&d, &|s| s["chosen"] = json!({ "on": true, "there": false }));
    assert_eq!(d["sales"][0]["on"], true);
    let d = change(&d, &|s| (s["date"], s["lines"][0]["qty"]) = (json!("2026-12-24"), json!(8000)));
    assert_eq!((marks(&d["sales"][0]), &d["sales"][0]["on"]), (vec!["check:there".to_string()], &json!(false)));
}

#[test]
fn a_payer_that_was_corrected_is_the_one_that_is_picked() {
    let app = loaded();
    let d = read(&app, "입금 100원 김모룸\n입금 200원 김모룸", payments(vec![paid("김모룸", json!(100), "입금 100원 김모룸"), paid("김모룸", json!(200), "입금 200원 김모룸")]));
    let mut sent = d.clone();
    sent["payments"][0]["payer"] = json!("김모름");
    let d = call(&app, "draft.edit", sent);
    let wave = customer(&app, "물결 서점")["id"].clone();
    let d = call(&app, "draft.pick", json!({ "id": d["id"], "what": "payer", "said": "김모름", "to": wave }));
    assert_eq!((&d["payments"][0]["customer_id"], &d["payments"][1]["customer_id"]), (&wave, &Value::Null));
}

#[test]
fn a_typed_unit_stays_when_the_item_is_made() {
    let app = loaded();
    let d = read(&app, "달팽이 카페 리본 2 500", sales(vec![sale("달팽이 카페", "달팽이 카페 리본 2 500", json!([with(line("리본", json!(2)), json!({ "price": 500 }))]))]));
    let mut sent = d.clone();
    sent["sales"][0]["lines"][0]["unit"] = json!("롤");
    call(&app, "draft.edit", sent);
    let pick = |to: Value| call(&app, "draft.pick", json!({ "id": d["id"], "what": "item", "said": "리본", "to": to }))["sales"][0]["lines"][0]["unit"].clone();
    assert_eq!(pick(json!("new")), "롤");
    // The unit of an item goes with the item.
    assert_eq!((pick(item(&app, "종이컵")["id"].clone()), pick(json!("plain"))), (json!("박스"), json!("")));
}

#[test]
fn what_was_copied_goes_with_the_customer_it_is_from() {
    let app = loaded();
    let (snail, cup) = (customer(&app, "달팽이 카페")["id"].clone(), item(&app, "종이컵"));
    // The same item at two prices: only one of them is the usual one.
    call(&app, "sale.save", json!({ "customer_id": snail, "date": "2026-12-28", "tax_mode": "included", "lines": [
        { "item_id": cup["id"], "qty": 2000, "price": won(30000), "by": "hand" }, { "item_id": cup["id"], "qty": 1000, "price": won(10000), "by": "hand" }] }));
    let new: Vec<i64> = ["가집", "나집"].iter().map(|n| call(&app, "customer.save", json!({ "name": n }))["id"].as_i64().unwrap()).collect();
    let d = read(&app, "달팽이 카페 지난번처럼", sales(vec![with(sale("달팽이 카페", "달팽이 카페 지난번처럼", json!([])), json!({ "same_as_last": true }))]));
    assert_eq!((&d["sales"][0]["tax_mode"], d["sales"][0]["lines"].as_array().unwrap().len()), (&json!("included"), 2));
    // Another item does not take the price that was only copied.
    let mut sent = d.clone();
    let n = d["sales"][0]["lines"].as_array().unwrap().iter().position(|l| l["by"] == "hand").unwrap();
    sent["sales"][0]["lines"][n]["item_id"] = item(&app, "냅킨")["id"].clone();
    let l = call(&app, "draft.edit", sent)["sales"][0]["lines"][n].clone();
    assert_eq!((&l["name"], &l["by"], &l["price"]), (&json!("냅킨"), &json!("auto"), &json!(won(26400))));

    let pick = |to: i64| call(&app, "draft.pick", json!({ "id": d["id"], "what": "customer", "said": "달팽이 카페", "to": to }));
    let d = pick(new[0]);
    assert_eq!((&d["sales"][0]["tax_mode"], &d["sales"][0]["lines"]), (&json!("excluded"), &json!([])));
    // Lines written by hand are of nobody's last sale.
    let mut sent = d.clone();
    sent["sales"][0]["lines"] = json!([{ "said": "", "name": "리본", "plain": true, "qty": 1000, "price": won(5), "by": "hand" }]);
    call(&app, "draft.edit", sent);
    assert_eq!(pick(new[1])["sales"][0]["lines"][0]["name"], "리본");
}

#[test]
fn the_currency_waits_for_a_draft_with_amounts() {
    let app = app();
    let open = || state(&app)["currency_open"].clone();
    let d = read(&app, "가게 컵 3", sales(vec![sale("가게", "가게 컵 3", json!([line("컵", json!(3))]))]));
    assert_eq!(open(), true);
    call(&app, "draft.discard", json!({ "id": d["id"] }));
    let d = read(&app, "입금 100원 김모름", payments(vec![paid("김모름", json!(100), "입금 100원 김모름")]));
    assert_eq!(open(), false);
    assert_eq!(call(&app, "settings.save", json!({ "currency": "USD" }))["wrong"]["currency"]["key"], "bad.currency");
    // What was put in and deleted again cannot come back as amounts of another currency.
    call(&app, "draft.pick", json!({ "id": d["id"], "what": "payer", "said": "김모름", "to": "new" }));
    call(&app, "draft.apply", json!({ "id": d["id"] }));
    let made = call(&app, "ledger", json!({ "customer_id": customer(&app, "김모름")["id"] }))["rows"][0]["id"].clone();
    call(&app, "payment.delete", json!({ "ids": [made] }));
    assert_eq!(open(), true);
    call(&app, "settings.save", json!({ "currency": "USD" }));
    assert_eq!(fails(&app, "draft.undo", json!({ "id": d["id"] })), "error.gone");
}

#[test]
fn new_names_are_made_once_and_taken_back() {
    let app = loaded();
    let was = ledger(&app);
    let text = "새 집 리본 2 500원\n새집 리본 1 500원\n새집 입금 1,650";
    let l = |qty: i64| json!([with(line("리본", json!(qty)), json!({ "price": 500, "unit": "개" }))]);
    let d = read(&app, text, json!({ "sales": [sale("새 집", "새 집 리본 2 500원", l(2)), sale("새집", "새집 리본 1 500원", l(1))], "payments": [paid("새집", json!(1650), "새집 입금 1,650")] }));
    assert_eq!(fails(&app, "draft.apply", json!({ "id": d["id"] })), "error.draft");
    call(&app, "draft.pick", json!({ "id": d["id"], "what": "customer", "said": "새 집", "to": "new" }));
    let d = call(&app, "draft.pick", json!({ "id": d["id"], "what": "item", "said": "리본", "to": "new" }));
    assert_eq!((&d["sales"][1]["new_customer"], &d["sales"][1]["on"], &d["payments"][0]["on"], &d["sales"][0]["lines"][0]["unit"]), (&json!("새 집"), &json!(true), &json!(true), &json!("개")));
    let done = call(&app, "draft.apply", json!({ "id": d["id"] }));
    assert_eq!((&done["applied"]["customers"], &done["applied"]["items"]), (&json!(1), &json!(1)));
    assert_eq!(customer(&app, "새 집")["balance"], 0);
    call(&app, "draft.undo", json!({ "id": d["id"] }));
    assert_eq!(ledger(&app), was);

    // An item by its name alone makes no item.
    let d = call(&app, "draft.pick", json!({ "id": d["id"], "what": "item", "said": "리본", "to": "plain" }));
    assert_eq!((&d["sales"][0]["lines"][0]["plain"], &d["sales"][0]["blocked"]), (&json!(true), &json!(false)));
    assert_eq!(call(&app, "draft.apply", json!({ "id": d["id"] }))["applied"]["items"], 0);
}

#[test]
fn what_a_person_changed_stays_when_a_draft_is_taken_back() {
    let app = loaded();
    let l = || json!([with(line("리본", json!(1)), json!({ "price": 500 }))]);
    let d = read(&app, "가집 리본 1 500\n나집 리본 1 500", sales(vec![sale("가집", "가집 리본 1 500", l()), sale("나집", "나집 리본 1 500", l())]));
    for (what, said) in [("customer", "가집"), ("customer", "나집"), ("item", "리본")] {
        call(&app, "draft.pick", json!({ "id": d["id"], "what": what, "said": said, "to": "new" }));
    }
    let done = call(&app, "draft.apply", json!({ "id": d["id"] }));
    call(&app, "sale.save", json!({ "id": done["applied"]["sale_ids"][0], "memo": "내가 고침" }));
    // The sale, its customer and its item stay.
    assert_eq!(call(&app, "draft.undo_check", json!({ "id": d["id"] })), json!({ "can": true, "kept": 3 }));
    assert_eq!(call(&app, "sales.list", json!({ "text": "가집" }))["count"], 1);
    assert_eq!(call(&app, "draft.undo", json!({ "id": d["id"] })), json!({ "kept": 3 }));
    assert_eq!((call(&app, "sales.list", json!({ "text": "가집" }))["count"].clone(), call(&app, "sales.list", json!({ "text": "나집" }))["count"].clone()), (json!(1), json!(0)));
    // What stayed belongs to the person now: the names lead to it.
    let d = call(&app, "draft.get", json!({ "id": d["id"] }));
    assert_eq!(d["sales"][0]["customer_id"], customer(&app, "가집")["id"]);
}

#[test]
fn a_draft_goes_in_whole_or_not_at_all() {
    let app = loaded();
    let d = read(&app, "새집 리본 1 500", sales(vec![sale("새집", "새집 리본 1 500", json!([with(line("리본", json!(1)), json!({ "price": 500 }))]))]));
    call(&app, "draft.pick", json!({ "id": d["id"], "what": "customer", "said": "새집", "to": "new" }));
    let mut d = call(&app, "draft.pick", json!({ "id": d["id"], "what": "item", "said": "리본", "to": "new" }));
    let was = ledger(&app);
    // Longer than the ledger takes: refused in the last step, after the customer and the item were made.
    let c = app.db().unwrap();
    d["sales"][0]["memo"] = json!("가".repeat(501));
    c.execute("UPDATE drafts SET body = json_set(body, '$.sales[0].memo', ?1)", [d["sales"][0]["memo"].as_str().unwrap()]).unwrap();
    assert_eq!(fails(&app, "draft.apply", json!({ "id": d["id"] })), "error.draft");
    assert_eq!((ledger(&app), state(&app)["draft"]["state"].clone()), (was, json!("ready")));
}

#[test]
fn quotes_have_to_be_in_the_text() {
    let app = loaded();
    let text = "달팽이 카페\n종이컵   10 박스\n입금 확인 부탁";
    let answer = json!({ "sales": [with(sale("달팽이 카페", "", json!([line("종이컵", json!(10))])), json!({ "quotes": ["달팽이카페", "종이컵 10박스"] })), sale("물결 서점", "물결 서점 쇼핑백 3", json!([line("쇼핑백", json!(3))]))],
        "payments": [paid("한노을", json!(165000), "입금 165,000원 한노을")] });
    let d = read(&app, text, answer);
    assert_eq!((d["sales"].as_array().unwrap().len(), d["payments"].as_array().unwrap().len(), &d["lost"]), (1, 0, &json!(2)));
    assert_eq!(d["unused"], json!(["입금 확인 부탁"]));
    let d = read(&app, "안녕하세요", json!({ "sales": [], "payments": [] }));
    assert_eq!((&d["nothing"], &d["unused"], &d["can_apply"]), (&json!(true), &json!(["안녕하세요"]), &json!(false)));
}

#[test]
fn bad_answers_leave_the_ledger_and_the_text() {
    let app = loaded();
    let was = ledger(&app);
    let bad: [fn() -> Result<Value, String>; 5] = [
        || Err("late".into()),
        || Ok(Value::Null),
        || Ok(json!({ "sales": "all of them" })),
        || Ok(json!({ "sales": [1, 2], "payments": [] })),
        || panic!("broken"),
    ];
    for f in bad {
        let tried = Arc::new(AtomicUsize::new(0));
        let n = tried.clone();
        answers(&app, move |_| {
            n.fetch_add(1, Ordering::Relaxed);
            f()
        });
        let (id, run) = app.write(|cx| draft::begin(cx, &json!({ "text": "종이컵 10" }))).unwrap();
        reader::work(&app, id, &run);
        let d = call(&app, "draft.get", json!({ "id": id }));
        assert_eq!((&d["state"], &d["text"]), (&json!("failed"), &json!("종이컵 10")));
        assert!((1..=2).contains(&tried.load(Ordering::Relaxed)));
    }
    // Rows of the asked form with nonsense in them.
    let d = read(&app, "달팽이 카페 종이컵 10", json!({ "sales": [{ "quotes": ["달팽이 카페 종이컵 10"], "customer": 5, "lines": [{ "item": null, "qty": "많이", "price": -3 }] }, { "quotes": 7 }], "payments": [{}] }));
    assert_eq!((&d["state"], &d["lost"], &d["sales"][0]["blocked"]), (&json!("ready"), &json!(2), &json!(true)));
    assert_eq!(ledger(&app), was);
}

#[test]
fn an_answer_after_stopping_is_dropped() {
    let app = loaded();
    let (id, run) = app.write(|cx| draft::begin(cx, &json!({ "text": "달팽이 카페 종이컵 10" }))).unwrap();
    assert_eq!(fails(&app, "draft.read", json!({ "text": "다른 글" })), "error.busy");
    let other = Arc::downgrade(&app);
    answers(&app, move |_| {
        other.upgrade().unwrap().call("draft.stop", &json!({ "id": id })).unwrap();
        Ok(sales(vec![sale("달팽이 카페", "달팽이 카페 종이컵 10", json!([line("종이컵", json!(10))]))]))
    });
    reader::work(&app, id, &run);
    let d = call(&app, "draft.get", json!({ "id": id }));
    assert_eq!((&d["state"], d["sales"].as_array().unwrap().len()), (&json!("failed"), 0));
    // Left behind when the app closed.
    let (id, _) = app.write(|cx| draft::begin(cx, &json!({ "text": "가" }))).unwrap();
    draft::settle(&app.db().unwrap()).unwrap();
    assert_eq!(call(&app, "draft.get", json!({ "id": id }))["state"], "failed");
    assert_eq!(fails(&app, "draft.read", json!({ "text": "가".repeat(6001) })), "error.too_long");
    assert_eq!(fails(&app, "draft.read", json!({ "text": " \n" })), "error.nothing");
}

#[test]
fn the_model_is_told_names_and_no_money() {
    let app = loaded();
    call(&app, "customer.save", json!({ "id": customer(&app, "달팽이 카페")["id"], "phone": "010-9999-8888", "reg_no": "123-45-67890" }));
    call(&app, "customer.hide", json!({ "ids": [customer(&app, "물결 서점")["id"]], "on": true }));
    answers(&app, |asked| {
        let input = asked["input"].as_str().unwrap().to_string();
        assert!(input.contains("한노을") && input.contains("종이컵") && input.contains("Tue"));
        assert!(!["9999", "67890", "1500000", "32000", "물결"].iter().any(|x| input.contains(x)));
        Ok(json!({ "sales": [], "payments": [] }))
    });
    let (id, run) = app.write(|cx| draft::begin(cx, &json!({ "text": "안녕" }))).unwrap();
    reader::work(&app, id, &run);
    assert_eq!(call(&app, "draft.get", json!({ "id": id }))["state"], "ready");
}

// ---- writing to customers

fn write(app: &Arc<App>, tone: &str) -> Value {
    let run = app.write(|cx| chase::begin(cx, &json!({ "tone": tone }))).unwrap();
    chase::work(app, &run);
    state(app)["chase"].clone()
}

fn told(no: i64, reason: &str, text: &str) -> Value {
    json!({ "no": no, "reason": reason, "text": text })
}

#[test]
fn words_with_unknown_numbers_become_the_fixed_ones() {
    let app = loaded();
    // 1 is the snail, 484,000 since 11/26. 2 is the roof, 383,100 since 11/11.
    answers(&app, |_| Ok(json!({ "customers": [
        told(2, "가장 오래 밀렸어요. 18일 지났어요.", "안녕하세요. 11월 11일 거래분 383,100원 확인 부탁드려요. {account}"),
        told(2, "한 번 더", "한 번 더"),
        told(7, "없는 곳", "없는 곳"),
        told(1, "3달째 밀렸고 90%가 남았어요.", "11/26 거래분 500,000원을 보내 주세요."),
    ] })));
    let c = write(&app, "soft");
    assert_eq!((&c["by"], &c["writing"], &c["stale"], c["rows"].as_array().unwrap().len()), (&json!("model"), &json!(false), &json!(false), 2));
    let (roof, snail) = (&c["rows"][0], &c["rows"][1]);
    assert_eq!((&roof["name"], &roof["fixed"], &roof["days"], &roof["overdue"]), (&json!("초록지붕 공방"), &json!(false), &json!(18), &json!(383_100)));
    assert!(roof["text"].as_str().unwrap().ends_with("예시은행 000-000-000000") && roof["reason"].is_string());
    assert_eq!((&snail["fixed"], &snail["reason"]), (&json!(true), &Value::Null));
    assert_eq!(snail["text"], "안녕하세요, 예시포장입니다. 11/26 거래분 484,000원이 아직 확인되지 않아 연락드립니다. 확인 부탁드립니다. 예시은행 000-000-000000");
}

#[test]
fn numbers_and_days_are_known_only_as_they_were_given() {
    let app = loaded();
    let row = |text: &'static str| {
        answers(&app, move |_| Ok(json!({ "customers": [told(1, "x", text)] })));
        write(&app, "firm")["rows"][0].clone()
    };
    for ok in ["11/26 거래분 484,000원", "2026-11-26 거래분 484000원", "11월 26일 거래분, 기한 12/26, 484 000원", "마지막 입금 422,400원"] {
        assert_eq!(row(ok)["fixed"], false, "{ok}");
    }
    // The last: known numbers, but not a known day.
    for bad in ["48만원", "484,001원", "내일 12/30까지", "484,000원, 7회", "12/11 거래분", "{amount}원", "", "11/26 거래분 484천원"] {
        assert_eq!(row(bad)["fixed"], true, "{bad}");
    }
    let long: &'static str = Box::leak("가".repeat(301).into_boxed_str());
    assert_eq!(row(long)["fixed"], true);
    // A place left out gets the account at the end; without an account the sentence around the place goes.
    assert!(row("484,000원 부탁드려요.")["text"].as_str().unwrap().ends_with("\n예시은행 000-000-000000"));
    call(&app, "settings.save", json!({ "us": { "account": "" } }));
    assert_eq!(row("484,000원 부탁드려요. 계좌는 {account} 입니다. 감사합니다.")["text"], "484,000원 부탁드려요. 감사합니다.");
}

#[test]
fn a_sentence_does_not_end_at_a_decimal_point() {
    let app = App::test("en", TODAY);
    let id = call(&app, "customer.save", json!({ "name": "Ann" }))["id"].clone();
    call(&app, "sale.save", json!({ "customer_id": id, "date": "2026-10-01", "tax_mode": "none", "lines": [{ "name": "Cup", "qty": 1000, "price": won(48450), "by": "hand" }] }));
    answers(&app, |_| Ok(json!({ "customers": [told(1, "x", "Good day. Please send $484.50 to {account}. Thank you.")] })));
    assert_eq!(write(&app, "soft")["rows"][0]["text"], "Good day. Thank you.");
}

#[test]
fn a_writing_that_was_left_behind_does_not_hold_up_the_next() {
    let app = loaded();
    let keep = |v: Value| app.write(|cx| Ok(crate::db::put_setting(cx.c, "chase", &v)?)).unwrap();
    let left = json!({ "run": format!("1-{}", crate::day::now_ms() - 300_000), "tone": "firm" });
    keep(json!({ "next": left }));
    assert_eq!(state(&app)["chase"], Value::Null);
    answers(&app, |_| Err("late".into()));
    assert_eq!(tool(&app, "chase", json!({}))["rows"].as_array().unwrap().len(), 2);
    let app_now = call(&app, "state", json!({}))["chase"].clone();
    let mut kept = app.read(None, |cx| Ok(crate::db::setting(cx.c, "chase")?)).unwrap();
    kept["next"] = left;
    keep(kept);
    let c = state(&app)["chase"].clone();
    assert_eq!((&c["writing"], &c["tone"], &c["rows"]), (&json!(false), &json!("soft"), &app_now["rows"]));
}

#[test]
fn chasing_ends_also_without_a_model() {
    let app = loaded();
    for f in [|| Err("late".to_string()), || Ok(Value::Null), || Ok(json!({ "customers": [] })), || panic!("broken")] as [fn() -> Result<Value, String>; 4] {
        answers(&app, move |_| f());
        let c = write(&app, "soft");
        assert_eq!(c["writing"], false);
        if c["by"] == "rules" && !c["rows"].as_array().unwrap().is_empty() {
            assert_eq!((c["rows"].as_array().unwrap().len(), &c["rows"][0]["fixed"], &c["rows"][0]["name"]), (2, &json!(true), &json!("달팽이 카페")));
        }
    }
    answers(&app, |_| Err("late".into()));
    let c = write(&app, "soft");
    assert_eq!((&c["by"], &c["stale"]), (&json!("rules"), &json!(false)));
    let snail = customer(&app, "달팽이 카페")["id"].clone();
    call(&app, "chase.edit", json!({ "customer_id": snail, "text": "내가 쓴 글" }));
    call(&app, "payment.save", json!({ "customer_id": snail, "date": TODAY, "amount": 100, "method": "bank" }));
    let c = state(&app)["chase"].clone();
    assert_eq!((&c["edited"], &c["rows"][0]["text"], &c["stale"]), (&json!(true), &json!("내가 쓴 글"), &json!(true)));
}

#[test]
fn an_older_writing_does_not_replace_a_newer_one() {
    let app = loaded();
    let old = app.write(|cx| chase::begin(cx, &json!({ "tone": "soft" }))).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(2));
    let new = app.write(|cx| chase::begin(cx, &json!({ "tone": "firm" }))).unwrap();
    answers(&app, |_| panic!("not to be asked"));
    chase::work(&app, &old);
    assert_eq!((&state(&app)["chase"]["writing"], &state(&app)["chase"]["tone"]), (&json!(true), &json!("firm")));
    answers(&app, |_| Err("late".into()));
    chase::work(&app, &new);
    assert_eq!(state(&app)["chase"]["writing"], false);
    // With nobody late the model is not asked.
    let app = self::app();
    answers(&app, |_| panic!("not to be asked"));
    let c = write(&app, "soft");
    assert_eq!((&c["writing"], &c["rows"]), (&json!(false), &json!([])));
}

// ---- the tools

/// The tool of a name. `edit`: the one that has the action.
fn full(name: &str, args: &Value) -> String {
    let has = |e: &&contract::Edit| e.acts.iter().any(|a| args["action"] == a.name && a.needs.iter().all(|k| a.name != "clear_values" || args.get(*k).is_some()));
    if name == "edit" { EDITS.iter().find(has).map_or(EDITS[0].name, |e| e.name).into() } else { format!("sales_ledger_{name}") }
}

fn tool(app: &Arc<App>, name: &str, args: Value) -> Value {
    tools::call(app, &full(name, &args), &args, None, false).unwrap_or_else(|e| panic!("{name} {args}: {}", e.1))["result"].clone()
}

fn no_tool(app: &Arc<App>, name: &str, args: Value) -> String {
    match tools::call(app, &full(name, &args), &args, None, false) {
        Err(e) => e.1,
        Ok(v) => panic!("{name} {args} gave {v}"),
    }
}

/// The card, and then the action as the person allowed it.
fn approved(app: &Arc<App>, args: Value) -> (Value, Value) {
    let was = ledger(app);
    let card = tools::card(app, &full("edit", &args), &args, "ko").unwrap_or_else(|e| panic!("{args}: {}", e.1));
    assert_eq!(ledger(app), was, "a card changes nothing");
    assert!(card["rows"].as_array().unwrap().len() <= 12 && !card["title"].as_str().unwrap().contains("card."));
    let done = tools::call(app, &full("edit", &args), &args, Some(&card["stamp"]), false).unwrap_or_else(|e| panic!("{args}: {}", e.1));
    (card, done["result"].clone())
}

fn value<'a>(card: &'a Value, label: &str) -> &'a str {
    card["rows"].as_array().unwrap().iter().find(|r| r["label"] == label).unwrap_or_else(|| panic!("no {label} in {card}"))["value"].as_str().unwrap()
}

#[test]
fn the_tools_go_round_a_new_ledger() {
    let app = app();
    let made = tool(&app, "edit", json!({ "action": "save_items", "items": [{ "name": "컵", "spec": "큰", "unit": "박스", "price": 10000 }, { "name": "컵", "spec": "작은", "unit": "박스" }, { "name": "리본", "no_tax": true, "price": 500 }] }));
    assert_eq!(made["added"].as_array().unwrap().len(), 3);
    let made = tool(&app, "edit", json!({ "action": "save_customers", "customers": [{ "name": "가게 하나", "discount": 10, "limit": 100000, "term": "next_month_end", "payers": ["김하나"] }, { "name": "가게 둘", "opening": 5000, "opening_date": "2026-12-01", "term": 7 }] }));
    assert_eq!((&made["added"][1]["discount"], &made["added"][1]["limit"], &made["added"][0]["balance"]), (&json!(10), &json!(100000), &json!(5000)));

    let sold = tool(&app, "edit", json!({ "action": "add_sales", "sales": [{ "customer": "하나", "lines": [{ "item": "컵 큰", "qty": 2.5 }, { "item": "리본", "qty": 2 }, { "discount": 1000 }] }] }));
    // 22,500 + 900 - 1,000 without tax; no tax on the ribbon.
    let one = &sold["added"][0];
    assert_eq!((&one["supply"], &one["tax"], &one["total"], &one["due"]), (&json!(22400), &json!(2150), &json!(24550), &json!("2027-01-31")));
    assert_eq!((&one["balance_before"], &one["balance_after"], &one["lines"][0]["qty"], &one["lines"][0]["price"]), (&json!(0), &json!(24550), &json!(2.5), &json!(9000)));
    let number = one["number"].clone();

    let again = tool(&app, "edit", json!({ "action": "add_sales", "sales": [{ "customer": "가게하나", "same_as_last": true, "lines": [{ "item": "리본", "qty": 0 }, { "item": "컵 큰", "qty": 1 }] }] }));
    assert_eq!((&again["added"][0]["total"], again["added"][0]["lines"].as_array().unwrap().len()), (&json!(9900), 1));
    let back = tool(&app, "edit", json!({ "action": "return_sale", "sale": number, "lines": [{ "item": "컵 큰", "qty": 1 }] }));
    assert_eq!(back["total"], -9900);

    let paid = tool(&app, "edit", json!({ "action": "add_payments", "payments": [{ "payer": "김하나", "amount": 24550 }, { "customer": "가게 둘", "amount": 5000, "method": "cash" }] }));
    assert_eq!((&paid["added"][0]["balance_after"], &paid["added"][1]["balance_after"]), (&json!(0), &json!(0)));
    let paid = tool(&app, "edit", json!({ "action": "add_payments", "payments": [{ "customer": "가게 둘", "amount": 5000 }, { "customer": "가게 둘", "amount": 1 }] }));
    assert_eq!((paid["already_there"].as_array().unwrap().len(), paid["added"].as_array().unwrap().len()), (1, 1));

    let one = tool(&app, "sales", json!({ "sale": number }));
    assert_eq!((&one["sale"]["paid"]["state"], &one["sale"]["lines"][0]["name"], one["returns"].as_array().unwrap().len()), (&json!("paid"), &json!("컵"), 1));
    let list = tool(&app, "sales", json!({ "customer": "하나", "limit": 2 }));
    assert_eq!((&list["count"], &list["more"], &list["total"]), (&json!(3), &json!(1), &json!(24550)));
    let l = tool(&app, "ledger", json!({ "customer": "가게 둘" }));
    assert_eq!((&l["end"], &l["rows"][0]["kind"]), (&json!(-1), &json!("opening")));
    let id = l["rows"][1]["id"].clone();
    let (card, _) = approved(&app, json!({ "action": "update_payment", "payment_id": id, "payment_set": { "amount": 4000 } }));
    assert_eq!(value(&card, "잔액"), "가게 둘: -1원 → 999원");
    let (_, gone) = approved(&app, json!({ "action": "delete_payments", "payment_ids": [id] }));
    assert_eq!(gone["balances"][0]["balance_after"], 4999);
    assert_eq!(tool(&app, "receivables", json!({}))["receivable"], 4999);
    assert_eq!(tool(&app, "receivables", json!({ "customer": "가게 둘" }))["open"][0]["left"], 4999);

    let r = tool(&app, "report", json!({ "period": "this_month", "group": "item", "split": "customer" }));
    assert_eq!((&r["supply"], &r["rows"][0]["name"], &r["rows"][0]["qty"], &r["rows"][0]["parts"][0]["name"]), (&json!(22400), &json!("컵"), &json!(2.5), &json!("가게 하나")));
    assert_eq!(tool(&app, "book", json!({ "what": "price_history", "item": "컵 큰", "customer": "하나" }))["customer"][0]["price"], 9000);
    assert_eq!(tool(&app, "book", json!({ "what": "items", "text": "컵" }))["items"].as_array().unwrap().len(), 2);

    let (card, set) = approved(&app, json!({ "action": "save_settings", "settings": { "tax_rate": 7.5, "company": { "name": "우리" }, "statement_shows": { "due": false } } }));
    assert_eq!((&set["changed"], value(&card, "바꾼 뒤").lines().next()), (&json!(3), Some("상호: 우리")));
    let settings = tool(&app, "book", json!({ "what": "settings" }));
    assert_eq!((&settings["tax_rate"], &settings["company"]["name"], &settings["statement_shows"]["due"]), (&json!(7.5), &json!("우리"), &json!(false)));
    let (card, _) = approved(&app, json!({ "action": "set_opening", "customer": "가게 둘", "amount": null }));
    assert_eq!((value(&card, "바꾸기 전"), value(&card, "바꾼 뒤")), ("5,000원 (2026-12-01)", "비어 있음"));
    approved(&app, json!({ "action": "delete_items", "item_refs": ["컵 작은"] }));
    assert_eq!(tool(&app, "edit", json!({ "action": "hide_items", "item_refs": ["리본"] }))["hidden"], true);
}

#[test]
fn the_same_as_last_takes_all_that_was_said_of_a_line() {
    let app = app();
    let add = |v: Value| tool(&app, "edit", json!({ "action": "add_sales", "sales": [v] }))["added"][0].clone();
    add(json!({ "customer": "가게", "new_customer": true, "lines": [{ "item": "컵", "new_item": true, "qty": 1, "price": 1000 }] }));
    let one = add(json!({ "customer": "가게", "same_as_last": true, "lines": [{ "item": "컵", "qty": 2, "no_tax": true, "note": "급함" }] }));
    assert_eq!((&one["supply"], &one["tax"]), (&json!(2000), &json!(0)));
    assert_eq!(call(&app, "sale.get", json!({ "id": one["id"] }))["sale"]["lines"][0]["note"], "급함");
}

#[test]
fn a_name_that_fits_several_is_never_chosen() {
    let app = app();
    tool(&app, "edit", json!({ "action": "save_customers", "customers": [{ "name": "서울 상회" }, { "name": "서울 상점" }, { "name": "부산" }] }));
    tool(&app, "edit", json!({ "action": "save_items", "items": [{ "name": "컵", "spec": "큰" }, { "name": "컵", "spec": "작은" }] }));
    let sale = |who: &str, what: &str| json!({ "action": "add_sales", "sales": [{ "customer": "부산", "lines": [{ "item": "컵 큰", "qty": 1, "price": 10 }] }, { "customer": who, "lines": [{ "item": what, "qty": 1, "price": 10 }] }] });
    let why = no_tool(&app, "edit", sale("서울", "컵 큰"));
    assert!(why.contains("Sale 2") && why.contains("서울 상회 (id 1)") && why.contains("서울 상점 (id 2)"), "{why}");
    let why = no_tool(&app, "edit", sale("부산", "컵"));
    assert!(why.contains("컵 큰 (id 1)") && why.contains("컵 작은 (id 2)"), "{why}");
    assert!(no_tool(&app, "edit", sale("대전", "컵 큰")).contains("new_customer"));
    assert!(no_tool(&app, "edit", sale("부산", "모자")).contains("new_item"));
    assert!(no_tool(&app, "ledger", json!({ "customer": 77 })).contains("77"));
    // The first of each call was good, and nothing of it stayed.
    assert_eq!(state(&app)["top"]["receivable"], 0);
    assert_eq!(call(&app, "sales.list", json!({}))["count"], 0);
}

#[test]
fn a_sale_over_the_limit_waits_for_the_users_word() {
    let app = loaded();
    let was = ledger(&app);
    let args = json!({ "action": "add_sales", "sales": [{ "customer": "노을", "lines": [{ "item": "종이컵", "qty": 1 }] }, { "customer": "솔방울", "same_as_last": true }] });
    let why = no_tool(&app, "edit", args.clone());
    assert!(why.contains("솔방울 식당 would be 232,000원 over") && why.contains("allow_over"), "{why}");
    assert_eq!(ledger(&app), was);
    let done = tool(&app, "edit", with(args, json!({ "allow_over": true })));
    assert_eq!((&done["added"][1]["total"], &done["added"][1]["balance_after"]), (&json!(616_000), &json!(1_232_000)));
    // Once more the same day.
    let done = tool(&app, "edit", json!({ "action": "add_sales", "sales": [{ "customer": "노을", "lines": [{ "item": "종이컵", "qty": 1 }] }] }));
    assert_eq!(done["added"][0]["same_one_was_there"], true);
}

#[test]
fn what_cannot_be_taken_back_needs_the_card() {
    let app = loaded();
    let snail = customer(&app, "달팽이 카페")["id"].clone();
    let last = call(&app, "sales.list", json!({ "customer_id": snail }))["rows"][0].clone();
    let args = json!({ "action": "delete_sales", "sale_refs": [last["number"]] });
    assert!(no_tool(&app, "edit", args.clone()).contains("approval"));
    let card = tools::card(&app, &full("edit", &args), &args, "ko").unwrap();
    assert_eq!((&card["title"], value(&card, "잔액")), (&json!("판매 지우기"), "달팽이 카페: 765,600원 → 484,000원"));
    // The same in another language has the same stamp.
    assert_eq!(tools::card(&app, &full("edit", &args), &args, "fr").unwrap()["stamp"], card["stamp"]);
    let was = ledger(&app);
    let wrong = tools::call(&app, &full("edit", &args), &args, Some(&json!("0")), false).unwrap_err().1;
    assert!(wrong.contains("changed"));
    assert_eq!(ledger(&app), was);
    // Money that came in after the card was shown.
    call(&app, "payment.save", json!({ "customer_id": snail, "date": TODAY, "amount": 100, "method": "bank" }));
    let was = ledger(&app);
    assert!(tools::call(&app, &full("edit", &args), &args, Some(&card["stamp"]), false).unwrap_err().1.contains("changed after"));
    assert_eq!(ledger(&app), was);
    approved(&app, args);
    assert!(no_tool(&app, "sales", json!({ "sale": last["number"] })).contains("no sale"));

    // Every action with a card is refused without one, also when it is known by name.
    for act in EDITS.iter().flat_map(|e| e.acts).filter(|a| a.asks) {
        let (name, args) = (act.name, json!({ "action": act.name }));
        assert!(tools::call(&app, &full("edit", &args), &args, None, false).is_err() && tools::card(&app, &full("edit", &args), &args, "ko").is_err() == (name != "clear_sample"));
    }
}

#[test]
fn cards_tell_what_changes() {
    let app = loaded();
    let list = call(&app, "sales.list", json!({ "text": "물결" }));
    let sold = list["rows"].as_array().unwrap().iter().find(|r| r["total"] == 495_000).unwrap()["number"].clone();
    let (card, done) = approved(&app, json!({ "action": "update_sale", "sale": sold, "sale_set": { "lines": [{ "item": "쇼핑백", "qty": 40 }], "memo": "고침" } }));
    assert_eq!(value(&card, "바꾼 뒤"), "2026-11-19 · 물결 서점 · 부가세 별도\n쇼핑백 소 40묶음 × 15,000\n합계 660,000원 · 결제 기한 2026-12-04\n고침");
    assert_eq!((value(&card, "잔액"), &done["sale"]["total"]), ("물결 서점: 330,000원 → 495,000원", &json!(660_000)));
    // Another day has another last day to pay.
    let (_, done) = approved(&app, json!({ "action": "update_sale", "sale": sold, "sale_set": { "date": "2026-11-20" } }));
    assert_eq!(done["sale"]["due"], "2026-12-05");
    let (card, _) = approved(&app, json!({ "action": "delete_sales", "sale_refs": [done["sale"]["number"]] }));
    assert_eq!(value(&card, "이어진 수금과 반품"), "1 · 남고 이음만 풀려요");
    // Over the limit is told on the card.
    let pine = call(&app, "sales.list", json!({ "text": "솔방울" }))["rows"][0]["number"].clone();
    let (card, _) = approved(&app, json!({ "action": "update_sale", "sale": pine, "sale_set": { "lines": [{ "item": "종이컵", "qty": 40 }] } }));
    assert_eq!(value(&card, "한도를 넘는 금액"), "408,000원");
    assert!(no_tool(&app, "edit", json!({ "action": "save_customers", "customers": [{ "customer": "노을", "opening": 1 }] })).contains("set_opening"));
    let in_use = tools::card(&app, "sales_ledger_edit_customer", &json!({ "action": "delete_customers", "customer_refs": ["노을"] }), "ko").unwrap_err().1;
    assert!(in_use.contains("hide_customers"), "{in_use}");
    let own = customer(&app, "노을 꽃집")["id"].clone();
    call(&app, "payment.save", json!({ "customer_id": own, "date": TODAY, "amount": 7, "method": "bank" }));
    let (card, _) = approved(&app, json!({ "action": "clear_sample" }));
    assert_eq!(value(&card, "함께 사라지는 직접 넣은 거래"), "1");
    assert_eq!((&state(&app)["empty"], &state(&app)["sample"]["on"]), (&json!(true), &json!(false)));
    assert_eq!(tool(&app, "edit", json!({ "action": "load_sample" }))["added"], 30);
}

#[test]
fn a_value_is_emptied_only_on_a_card() {
    let app = app();
    tool(&app, "edit", json!({ "action": "save_items", "items": [{ "name": "컵", "unit": "박스", "price": 12.5 }] }));
    tool(&app, "edit", json!({ "action": "save_customers", "customers": [{ "name": "가게", "limit": 1000, "discount": 7.5, "payers": ["김하나", "김둘"], "phone": "010" }] }));
    let was = (state(&app)["customers"].clone(), state(&app)["items"].clone());
    for (k, v) in [("phone", json!(" ")), ("payers", json!([])), ("payers", json!(["김하나"]))] {
        let why = no_tool(&app, "edit", json!({ "action": "save_customers", "customers": [{ "customer": "가게", "memo": "x", k: v }] }));
        assert!(why.contains("clear_values"), "{why}");
    }
    // Null says nothing about a field.
    tool(&app, "edit", json!({ "action": "save_items", "items": [{ "item": "컵", "price": null, "unit": null }] }));
    tool(&app, "edit", json!({ "action": "save_customers", "customers": [{ "customer": "가게", "limit": null, "discount": null, "payers": null, "phone": null, "term": null }] }));
    assert_eq!((state(&app)["customers"].clone(), state(&app)["items"].clone()), was);
    // What was empty before may be sent as empty, and a name may be added.
    tool(&app, "edit", json!({ "action": "save_customers", "customers": [{ "customer": "가게", "email": "", "payers": ["김둘", "김하나", "김셋"] }] }));

    let args = json!({ "action": "clear_values", "customer": "가게", "fields": ["discount", "limit", "email"] });
    assert!(no_tool(&app, "edit", args.clone()).contains("approval"));
    let (card, _) = approved(&app, args.clone());
    assert_eq!((value(&card, "바꾸기 전"), value(&card, "바꾼 뒤")), ("한도: 1,000원\n할인율(%): 7.5", "한도: 비어 있음\n할인율(%): 비어 있음"));
    let c = &state(&app)["customers"][0];
    assert_eq!((&c["limit"], &c["discount"], &c["phone"]), (&json!(null), &json!(null), &json!("010")));
    assert!(tools::card(&app, &full("edit", &args), &args, "ko").unwrap_err().1.contains("empty already"));
    let (card, _) = approved(&app, json!({ "action": "clear_values", "item": "컵", "fields": ["price"] }));
    assert_eq!((value(&card, "바꾸기 전"), &state(&app)["items"][0]["price"]), ("기본 단가: 12.5", &json!(null)));
    assert!(no_tool(&app, "edit_item", json!({ "action": "clear_values", "item": "컵", "fields": ["limit"] })).contains("`fields[0]` must be one of: price, unit, spec"));
}

#[test]
fn a_price_with_decimals_goes_through_text_and_tools() {
    let app = app();
    let d = read(&app, "가게 컵 1000개 @12.5", sales(vec![sale("가게", "가게 컵 1000개 @12.5", json!([with(line("컵", json!(1000)), json!({ "price": 12.5 }))]))]));
    let l = &d["sales"][0]["lines"][0];
    assert_eq!((&l["price"], &l["supply"], marks(&d["sales"][0]).contains(&"check:number".to_string())), (&json!(12_500_000), &json!(12_500), false));

    let sold = tool(&app, "edit", json!({ "action": "add_sales", "sales": [{ "customer": "가게", "new_customer": true, "lines": [{ "item": "컵", "new_item": true, "qty": 11, "price": 9090.909091 }] }] }));
    let one = &sold["added"][0];
    assert_eq!((&one["supply"], &one["tax"], &one["lines"][0]["price"]), (&json!(100_000), &json!(10_000), &json!(9090.909091)));
    assert_eq!(tool(&app, "book", json!({ "what": "price_history", "item": "컵", "customer": "가게" }))["customer"][0]["price"], json!(9090.909091));
    let made = tools::call(&app, "sales_ledger_document", &json!({ "what": "sales_csv" }), None, false).unwrap();
    let csv = std::fs::read_to_string(app.env().data.join(made["files"][0].as_str().unwrap())).unwrap();
    assert!(csv.contains(",9090.909091,"), "{csv}");
}

#[test]
fn outside_the_app_no_action_needs_a_card() {
    let app = loaded();
    let given = contract::list(true);
    assert!(given.iter().all(|t| t.get("ask").is_none() && t.get("covers").is_none()));
    // All it does needs a card.
    assert!(!given.iter().any(|t| t["name"] == "sales_ledger_edit_settings"));
    let edit = given.iter().find(|t| t["name"] == "sales_ledger_edit_sale").unwrap();
    assert_eq!(edit["inputSchema"]["properties"]["action"]["enum"], json!(["add_sales", "return_sale"]));
    assert!(!edit["description"].as_str().unwrap().contains("delete_sales") && edit["inputSchema"]["properties"].get("sale_set").is_none());
    for args in [json!({ "action": "delete_sales", "sale_refs": [1] }), json!({ "action": "clear_sample" })] {
        // Also with a stamp made up or taken from somewhere.
        for stamp in [None, Some(json!("x"))] {
            assert!(tools::call(&app, &full("edit", &args), &args, stamp.as_ref(), true).unwrap_err().1.contains("inside the app"));
        }
    }
    let sold = call(&app, "sales.list", json!({}))["rows"][0]["number"].clone();
    let made = tools::call(&app, "sales_ledger_document", &json!({ "what": "statement", "sales": [sold], "save": true }), None, true).unwrap();
    assert!(made.get("files").is_none());
    assert!(std::fs::read_to_string(made["result"]["path"].as_str().unwrap()).unwrap().contains("달팽이 카페"));
}

#[test]
fn papers_and_tables_come_as_files() {
    let app = loaded();
    let rows = call(&app, "sales.list", json!({ "text": "달팽이" }))["rows"].clone();
    let doc = |args: Value| tools::call(&app, "sales_ledger_document", &args, None, false).unwrap_or_else(|e| panic!("{}", e.1));
    let text = doc(json!({ "what": "statement", "sales": [rows[0]["number"], rows[1]["id"]] }));
    assert!(text["result"]["text"].as_str().unwrap().contains("달팽이 카페") && text["result"].get("html").is_none() && text.get("files").is_none());
    for args in [json!({ "what": "statement", "sales": [rows[0]["id"]], "save": true }), json!({ "what": "ledger", "customer": "달팽이" }), json!({ "what": "sales_csv", "status": "unpaid" }), json!({ "what": "receivables_csv" }), json!({ "what": "ledger_csv", "customer": "물결" }), json!({ "what": "report_csv", "group": "item" })] {
        let made = doc(args.clone());
        let file = made["files"][0].as_str().unwrap();
        assert!(app.env().data.join(file).is_file() && file.ends_with(made["result"]["file"].as_str().unwrap()), "{args}");
    }
    assert!(no_tool(&app, "document", json!({ "what": "ledger" })).contains("customer"));
    assert!(no_tool(&app, "document", json!({ "what": "statement", "sales": [rows[0]["id"], call(&app, "sales.list", json!({ "text": "물결" }))["rows"][0]["id"]] })).contains("same customer"));
}

#[test]
fn arguments_that_do_not_fit_are_told() {
    let app = loaded();
    let told = |name: &str, args: Value, part: &str| {
        let why = no_tool(&app, name, args);
        assert!(why.contains(part), "{why}");
    };
    told("sales", json!({ "costumer": "달팽이" }), "does not take `costumer`");
    told("sales", json!({ "status": "late" }), "`status` must be one of: unpaid");
    told("sales", json!({ "from": "2026-13-01" }), "`from` must be a day");
    told("edit_sale", json!({ "action": "remove" }), "`action` must be one of: add_sales, return_sale, update_sale, delete_sales");
    told("edit_sale", json!({ "action": "delete_items", "item_refs": [1] }), "is one of sales_ledger_edit_item");
    told("edit", json!({ "action": "add_sales" }), "needs `sales`");
    told("edit", json!({ "action": "add_sales", "sales": [], "customers": [] }), "does not take `customers`");
    told("edit", json!({ "action": "add_sales", "sales": [{ "customer": "달팽이", "lines": [{ "item": "종이컵", "qty": "10" }] }] }), "`sales[0].lines[0].qty` must be");
    told("edit", json!({ "action": "add_sales", "sales": [{ "customer": "달팽이", "lines": [{ "item": "종이컵", "qty": 1.0001 }] }] }), "3 decimals");
    told("edit", json!({ "action": "add_sales", "sales": [{ "customer": "달팽이", "lines": [{ "item": "종이컵", "qty": 1, "price": 10.1234567 }] }] }), "6 decimals");
    told("edit", json!({ "action": "add_sales", "sales": [{ "customer": "달팽이" }] }), "Sale 1: `lines`");
    told("edit", json!({ "action": "add_payments", "payments": [{ "payer": "아무개", "amount": 5 }] }), "아무개");
    told("edit", json!({ "action": "add_payments", "payments": [{ "customer": "달팽이", "amount": 5, "date": "2027-01-01" }] }), "`date`");
    // Left out as null, the way some models do.
    assert_eq!(tool(&app, "sales", json!({ "customer": null, "status": null, "limit": 1 }))["rows"].as_array().unwrap().len(), 1);
    let app = App::test("en", TODAY);
    tool(&app, "edit", json!({ "action": "save_items", "items": [{ "name": "Cup", "price": 12.5 }] }));
    let sold = tool(&app, "edit", json!({ "action": "add_sales", "sales": [{ "customer": "Ann", "new_customer": true, "lines": [{ "item": "cup", "qty": 3 }, { "item": "Hat", "new_item": true, "qty": 1, "price": 0.99 }] }] }));
    assert_eq!((&sold["added"][0]["supply"], &sold["added"][0]["tax"], &sold["currency"]), (&json!(38.49), &json!(3.85), &json!("USD")));
}

#[test]
fn messages_to_customers_come_through_the_tool() {
    let app = loaded();
    let asked = Arc::new(AtomicUsize::new(0));
    let n = asked.clone();
    answers(&app, move |_| {
        n.fetch_add(1, Ordering::Relaxed);
        Ok(json!({ "customers": [told(2, "가장 오래됐어요.", "383,100원 확인 부탁드려요.")] }))
    });
    let c = tool(&app, "chase", json!({}));
    assert_eq!((&c["rows"][0]["name"], &c["rows"][0]["overdue"], &c["by"], &c["currency"]), (&json!("초록지붕 공방"), &json!(383_100), &json!("model"), &json!("KRW")));
    tool(&app, "chase", json!({ "tone": "soft" }));
    assert_eq!(asked.load(Ordering::Relaxed), 1);
    tool(&app, "edit", json!({ "action": "write_message", "customer": "초록", "text": "직접 쓴 글" }));
    assert_eq!(tool(&app, "chase", json!({}))["rows"][0]["text"], "직접 쓴 글");
    // What was changed is lost only on a card.
    for args in [json!({ "tone": "firm" }), json!({ "rewrite": true })] {
        assert!(no_tool(&app, "chase", args).contains("`rewrite_messages` of sales_ledger_edit_message"));
    }
    let args = json!({ "action": "rewrite_messages", "tone": "firm" });
    let card = tools::card(&app, "sales_ledger_edit_message", &args, "ko").unwrap();
    assert_eq!((value(&card, "대상"), value(&card, "말투"), value(&card, "바꾼 뒤")), ("초록지붕 공방", "분명하게", "직접 고친 글이 사라져요."));
    // Another change after the card was shown.
    tool(&app, "edit", json!({ "action": "write_message", "customer": "초록", "text": "다시 쓴 글" }));
    assert!(tools::call(&app, "sales_ledger_edit_message", &args, Some(&card["stamp"]), false).unwrap_err().1.contains("changed after"));
    let (_, c) = approved(&app, args.clone());
    assert_eq!((&c["tone"], &c["edited"], &c["writing"]), (&json!("firm"), &Value::Null, &Value::Null));
    assert!(tools::card(&app, "sales_ledger_edit_message", &args, "ko").unwrap_err().1.contains("nothing would be lost"));
    // Nobody to ask outside the app: the fixed words.
    *lock(&app.host.stand_in) = None;
    let c = tools::call(&app, "sales_ledger_chase", &json!({ "rewrite": true }), None, true).unwrap()["result"].clone();
    assert_eq!((&c["by"], &c["rows"][0]["fixed"]), (&json!("rules"), &json!(true)));
}

/// The words of a person or a tool, written while the model was still at it, outlive its answer.
#[test]
fn what_is_changed_during_a_writing_stays() {
    let app = loaded();
    answers(&app, |_| Err("late".into()));
    write(&app, "soft");
    let snail = customer(&app, "달팽이 카페")["id"].clone();
    let roof = customer(&app, "초록지붕 공방")["id"].clone();
    // Changed before: the person agreed to lose it.
    call(&app, "chase.edit", json!({ "customer_id": roof, "text": "앞서 고친 글" }));
    let run = app.write(|cx| chase::begin(cx, &json!({ "tone": "firm" }))).unwrap();
    call(&app, "chase.edit", json!({ "customer_id": snail, "text": "쓰는 동안 고친 글" }));
    chase::work(&app, &run);
    let c = state(&app)["chase"].clone();
    let text = |id: &Value| c["rows"].as_array().unwrap().iter().find(|r| r["customer_id"] == *id).map(|r| (r["text"].clone(), r["edited"].clone())).unwrap();
    assert_eq!(text(&snail), (json!("쓰는 동안 고친 글"), json!(true)));
    assert_ne!(text(&roof).0, "앞서 고친 글");
    assert_eq!((text(&roof).1, &c["tone"], &c["rows"][0]["during"]), (json!(false), &json!("firm"), &Value::Null));
    // And it is asked about before the next one.
    assert!(no_tool(&app, "chase", json!({ "rewrite": true })).contains("rewrite_messages"));
}

#[test]
fn messages_beyond_the_first_twenty_are_counted() {
    let app = app();
    answers(&app, |_| Err("late".into()));
    for n in 0..23 {
        let id = super::customer(&app, json!({ "name": format!("가게 {n:02}") }));
        super::sell(&app, id, "2026-10-01", json!([super::line("컵", 1, 1000 + n)]));
    }
    let c = tool(&app, "chase", json!({}));
    assert_eq!((c["rows"].as_array().unwrap().len(), &c["more"]), (20, &json!(3)));
}

/// The prices of one item are cut at five, and the answer says how many there are beside them.
#[test]
fn a_price_history_tells_what_it_leaves_out() {
    let app = app();
    let cup = super::item(&app, "컵", Some(100));
    let (a, b) = (super::customer(&app, json!({ "name": "하나" })), super::customer(&app, json!({ "name": "둘" })));
    for day in 1..=7 {
        super::sell(&app, a, &format!("2026-12-{day:02}"), json!([{ "item_id": cup, "qty": 1000, "price": won(100 + day), "by": "hand" }]));
    }
    super::sell(&app, b, "2026-12-01", json!([{ "item_id": cup, "qty": 1000, "price": won(90), "by": "hand" }]));
    let h = tool(&app, "book", json!({ "what": "price_history", "item": "컵", "customer": "하나" }));
    assert_eq!((h["customer"].as_array().unwrap().len(), &h["more"]), (5, &json!({ "customer": 2, "others": 0 })));
    let h = tool(&app, "book", json!({ "what": "price_history", "item": "컵" }));
    assert_eq!((h["others"].as_array().unwrap().len(), &h["more"]), (5, &json!({ "customer": 0, "others": 3 })));
}

/// What has no effect in a call is refused and not passed over.
#[test]
fn filters_without_effect_are_refused() {
    let app = loaded();
    let number = call(&app, "sales.list", json!({}))["rows"][0]["number"].clone();
    for (name, args, part) in [
        ("sales", json!({ "sale": number, "customer": "달팽이" }), "`sale` does not take `customer`"),
        ("book", json!({ "what": "settings", "text": "x" }), "`settings` does not take `text`"),
        ("book", json!({ "what": "customers", "item": "컵" }), "`customers` does not take `item`"),
        ("book", json!({ "what": "price_history", "item": "종이컵", "offset": 5 }), "`price_history` does not take `offset`"),
        ("document", json!({ "what": "ledger", "customer": "달팽이", "status": "unpaid" }), "`ledger` does not take `status`"),
        ("document", json!({ "what": "receivables_csv", "from": "2026-12-01" }), "`receivables_csv` does not take `from`"),
        ("document", json!({ "what": "statement", "sales": [number], "customer": "달팽이" }), "`statement` does not take `customer`"),
        ("document", json!({ "what": "sales_csv", "group": "item" }), "`sales_csv` does not take `group`"),
        ("report", json!({ "period": "this_month", "from": "2026-01-01" }), "only with `period` custom"),
        ("report", json!({ "split": "customer" }), "another one than `group`"),
        ("ledger", json!({ "customer": "달팽이", "item": "컵" }), "does not take `item`"),
    ] {
        let why = no_tool(&app, name, args);
        assert!(why.contains(part), "{why}");
    }
    let r = tool(&app, "report", json!({ "period": "custom", "from": "2026-12-01", "to": "2026-12-10", "group": "item", "split": "customer" }));
    assert_eq!((&r["from"], &r["to"]), (&json!("2026-12-01"), &json!("2026-12-10")));
}

/// Some models send every argument they know, with null for what they do not mean.
#[test]
fn null_is_the_same_as_left_out() {
    let app = loaded();
    let all = |tool: &str, given: Value| {
        let tools = contract::list(false);
        let props = tools.iter().find(|t| t["name"] == format!("sales_ledger_{tool}")).unwrap()["inputSchema"]["properties"].clone();
        let mut out: serde_json::Map<String, Value> = props.as_object().unwrap().keys().filter(|k| *k != "amount").map(|k| (k.clone(), Value::Null)).collect();
        out.extend(given.as_object().unwrap().clone());
        Value::Object(out)
    };
    let number = call(&app, "sales.list", json!({}))["rows"][0]["number"].clone();
    for (name, args) in [
        ("sales", json!({})), ("sales", json!({ "sale": number })), ("receivables", json!({})), ("report", json!({ "period": "this_month" })), ("book", json!({ "what": "settings" })),
        ("book", json!({ "what": "price_history", "item": "종이컵" })), ("ledger", json!({ "customer": "달팽이" })), ("month_sales", json!({ "month": "2026-12" })), ("owed_on_day", json!({ "day": TODAY })),
    ] {
        assert_eq!(tool(&app, name, all(name, args.clone())), tool(&app, name, args), "{name}");
    }
    let sold = tool(&app, "edit_sale", all("edit_sale", json!({ "action": "add_sales", "sales": [{ "customer": "달팽이", "tax": null, "due": null, "memo": null, "same_as_last": null, "lines": [{ "item": "종이컵", "qty": 1, "price": null, "note": null, "discount": null, "no_tax": null }] }] })));
    assert_eq!(sold["added"][0]["lines"][0]["price"], 32_000);
    let number = &sold["added"][0]["number"];
    // Null takes nothing out, and where it is a value of its own it still is one.
    call(&app, "sale.save", json!({ "id": sold["added"][0]["id"], "memo": "적은 말", "customer_id": customer(&app, "달팽이 카페")["id"], "date": TODAY, "lines": [{ "name": "종이컵", "item_id": item(&app, "종이컵")["id"], "qty": 1000, "price": won(32_000), "by": "hand" }], "allow_over": true }));
    let (_, done) = approved(&app, json!({ "action": "update_sale", "sale": number, "sale_set": { "date": "2026-12-28", "memo": null, "customer": null, "lines": null, "tax": null, "due": null } }));
    assert_eq!((&done["sale"]["memo"], &done["sale"]["date"], done["sale"]["lines"].as_array().unwrap().len()), (&json!("적은 말"), &json!("2026-12-28"), 1));
    let paid = tool(&app, "edit_payment", json!({ "action": "add_payments", "payments": [{ "customer": "달팽이", "amount": 10, "sale": done["sale"]["number"], "payer": "김달", "memo": null }] }))["added"][0]["id"].clone();
    let (_, done) = approved(&app, json!({ "action": "update_payment", "payment_id": paid, "payment_set": { "amount": 20, "payer": null, "memo": null, "date": null, "method": null, "customer": null } }));
    assert_eq!((&done["payment"]["payer"], done["payment"]["sale_id"].is_i64()), (&json!("김달"), true));
    let (_, done) = approved(&app, json!({ "action": "update_payment", "payment_id": paid, "payment_set": { "sale": null } }));
    assert_eq!((&done["payment"]["sale_id"], &done["payment"]["amount"]), (&Value::Null, &json!(20)));
    assert!(no_tool(&app, "edit_payment", json!({ "action": "delete_payments", "payment_ids": [null] })).contains("must be: integer"));
}

/// A number where a text belongs would be read as an empty text and take out what is kept.
#[test]
fn a_number_in_a_text_field_is_refused() {
    let app = loaded();
    let was = ledger(&app);
    for args in [
        json!({ "action": "save_customers", "customers": [{ "customer": "달팽이", "phone": 1012345678 }] }),
        json!({ "action": "save_customers", "customers": [{ "customer": "달팽이", "payers": [7] }] }),
        json!({ "action": "save_items", "items": [{ "item": "종이컵", "unit": 3 }] }),
        json!({ "action": "add_sales", "sales": [{ "customer": "달팽이", "memo": 5, "lines": [{ "item": "종이컵", "qty": 1 }] }] }),
        json!({ "action": "add_payments", "payments": [{ "customer": "달팽이", "amount": 5, "memo": 5 }] }),
    ] {
        let why = no_tool(&app, "edit", args);
        assert!(why.contains("must be: string"), "{why}");
    }
    for args in [
        json!({ "action": "update_sale", "sale": 1, "sale_set": { "memo": 5 } }),
        json!({ "action": "update_payment", "payment_id": 1, "payment_set": { "payer": 5 } }),
        json!({ "action": "save_settings", "settings": { "company": { "reg_no": 1234567890 } } }),
    ] {
        let why = tools::card(&app, &full("edit", &args), &args, "ko").unwrap_err().1;
        assert!(why.contains("must be: string"), "{why}");
    }
    assert_eq!(ledger(&app), was);
}

/// Everything the screen can do is in a tool or has a reason, and nothing is named that is not there.
#[test]
fn the_contract_names_every_method_once() {
    let app = app();
    let told = app.handle("activate", &json!({ "host": { "data_dir": app.env().data, "db_path": app.env().db, "lang": "ko", "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    let list = |v: &Value| v.as_array().unwrap().iter().map(|m| m.as_str().unwrap().to_string()).collect::<Vec<_>>();
    let methods = list(&told["methods"]);
    let covered: Vec<String> = told["tools"].as_array().unwrap().iter().filter(|t| !t["covers"].is_null()).flat_map(|t| list(&t["covers"])).collect();
    let left_out = told["left_out"].as_object().unwrap();
    for m in methods.iter().filter(|m| !contract::GIVES.contains(&m.as_str())) {
        assert!(covered.contains(m) != left_out.contains_key(m), "{m}");
    }
    let asks = list(&told["asks"]);
    for m in covered.iter().chain(left_out.keys()).chain(&asks) {
        assert!(methods.contains(m), "{m}");
    }
    assert_eq!(asks, ["sale.delete", "payment.delete", "customer.delete", "item.delete", "settings.save", "chase.write", "sample.clear", "draft.discard"]);
    let mut tables: Vec<String> = crate::db::all(&app.db().unwrap(), "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name", [], |r| r.get(0)).unwrap();
    tables.sort();
    assert_eq!(told["data"].as_object().unwrap().keys().cloned().collect::<Vec<_>>(), tables);
}

/// The widget is always in sight: sums, and nobody's name.
#[test]
fn the_glance_has_sums_and_no_names() {
    let app = loaded();
    let (g, top) = (call(&app, "glance", json!({})), state(&app)["top"].clone());
    for k in ["receivable", "overdue", "overdue_customers", "prepaid"] {
        assert_eq!(g["owing"][k], top[k], "{k}");
    }
    assert_eq!((&g["sample"], &g["empty"], g.to_string().contains("달팽이")), (&json!(true), &json!(false), false));
}

#[test]
fn long_answers_are_cut_and_say_so() {
    let app = app();
    let many: Vec<Value> = (0..100).map(|n| json!({ "name": format!("가게 {n:03}") })).collect();
    tool(&app, "edit", json!({ "action": "save_customers", "customers": many }));
    tool(&app, "edit", json!({ "action": "save_customers", "customers": [{ "name": "나머지" }] }));
    let b = tool(&app, "book", json!({ "what": "customers" }));
    assert_eq!((b["customers"].as_array().unwrap().len(), &b["more"]), (100, &json!(1)));
    assert_eq!(tool(&app, "book", json!({ "what": "customers", "offset": 100 }))["customers"][0]["name"], "나머지");
    let c = app.db().unwrap();
    for n in 0..205 {
        c.execute("INSERT INTO payments (date, customer_id, amount, method) VALUES (?1, 1, ?2, 'bank')", (TODAY, n + 1)).unwrap();
    }
    let l = tool(&app, "ledger", json!({ "customer": 1 }));
    assert_eq!((l["rows"].as_array().unwrap().len(), &l["more"], &l["rows"][199]["paid"]), (200, &json!(5), &json!(205)));
    let ids: Vec<i64> = (1..=8).collect();
    let card = tools::card(&app, "sales_ledger_edit_payment", &json!({ "action": "delete_payments", "payment_ids": ids }), "ko").unwrap();
    assert_eq!((value(&card, "대상").lines().count(), value(&card, "대상").lines().last()), (6, Some("3개 더")));
}
