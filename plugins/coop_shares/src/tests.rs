use crate::app::App;
use crate::book::{Book, Check, Standing};
use crate::coop::{self, Data, mask, mask_phones};
use crate::mcp::Server;
use crate::parse::{self, How};
use crate::rpc::{Fault, lock};
use crate::{LANGS, find_app_env, tools};
use base64::Engine;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const TODAY: &str = "2026-12-31";

fn app_on(lang: &str, today: &str) -> Arc<App> {
    let app = App::test(lang);
    *lock(&app.clock) = Some(today.into());
    app
}

fn app() -> Arc<App> {
    app_on("ko", TODAY)
}

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fails(app: &App, method: &str, args: Value) -> String {
    match app.call(method, &args) {
        Err(Fault(_, key)) => key,
        Ok(v) => panic!("{method} did not fail: {v}"),
    }
}

fn data(app: &App) -> Data {
    Data::load(&app.db().unwrap()).unwrap()
}

fn setup(app: &App, kind: &str) {
    call(app, "setup.save", json!({ "kind": kind, "unit": 10_000, "currency": "KRW" }));
}

fn member(app: &App, name: &str, joined: &str, shares: i64) -> i64 {
    call(app, "members.save", json!({ "name": name, "no": "", "joined": joined, "shares": shares, "phone": "", "aliases": [], "due": "", "note": "" }))["id"].as_i64().unwrap()
}

fn deposit(app: &App, date: &str, name: &str, amount: i64) -> i64 {
    call(app, "deposits.save", json!({ "date": date, "time": "", "name": name, "amount": amount, "memo": "" }))["id"].as_i64().unwrap()
}

fn change(app: &App, member: i64, kind: &str, date: &str, shares: i64) -> Result<Value, Fault> {
    app.call("changes.save", &json!({ "member_id": member, "kind": kind, "date": date, "shares": shares, "refund": null }))
}

fn refund(app: &App, member: i64, date: &str, paid: i64, closed: i64) -> i64 {
    call(app, "refunds.save", json!({ "member_id": member, "date": date, "paid": paid, "closed": closed, "note": "" }))["id"].as_i64().unwrap()
}

fn get(app: &App, member: i64, at: &str) -> Value {
    call(app, "members.get", json!({ "id": member, "at": at }))["member"].clone()
}

fn dep(app: &App, id: i64) -> Value {
    call(app, "deposits.get", json!({ "id": id }))
}

fn link(app: &App, id: i64, member: i64, remember: bool) -> Value {
    let d = dep(app, id);
    call(app, "deposits.resolve", json!({ "items": [{ "id": id, "ver": d["ver"], "parts": [{ "kind": "share", "member_id": member, "amount": d["amount"], "note": "" }], "remember": remember }] }))
}

fn cands(d: &Value) -> Vec<(i64, &str)> {
    d["cands"].as_array().unwrap().iter().map(|c| (c["member"]["id"].as_i64().unwrap(), c["why"].as_str().unwrap())).collect()
}

fn strs(v: &Value) -> Vec<&str> {
    v.as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect()
}

fn answers(app: &App, answer: Value) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer }))));
}

/// The sums say the same thing on every screen, whatever happened before.
fn proves(app: &App) {
    let d = data(app);
    for at in ["2024-06-01", "2025-12-31", TODAY] {
        let c = Check::new(&d, at);
        assert!(c.holds(), "{at}");
        let confirmed: i64 = Book::new(&d, at).everyone().map(Standing::confirmed).sum();
        assert_eq!(confirmed, c.confirmed(), "{at}");
    }
}

/// The register and deposits of the plan's two days. Gives the ids of the members and of the deposits.
fn two_days() -> (Arc<App>, Vec<i64>, Vec<i64>) {
    let app = app();
    setup(&app, "social");
    let who = [("김하늘", "2024-03-02", 10), ("이준호", "2025-01-15", 5), ("이준호", "2025-06-20", 5), ("박서연", "2025-09-01", 20), ("최민재", "2024-05-01", 3)].map(|(n, d, s)| member(&app, n, d, s)).to_vec();
    let refund = json!({ "date": "2026-11-30", "paid": 30_000, "closed": 30_000 });
    let money = [("2024-03-02", "김하늘", 100_000), ("2024-05-01", "최민재", 30_000), ("2025-01-15", "이준호", 50_000), ("2025-09-03", "박서연", 150_000), ("2026-02-10", "정우진", 50_000), ("2026-05-10", "김하늘 박서연", 100_000), ("2026-06-02", "김하늘", 35_000)];
    let money = money.map(|(d, n, a)| deposit(&app, d, n, a)).to_vec();
    call(&app, "changes.save", json!({ "member_id": who[4], "kind": "leave", "date": "2026-11-30", "shares": null, "refund": refund }));
    (app, who, money)
}

// ---------- figures ----------
#[test]
fn figures_of_the_last_day() {
    let (app, who, money) = two_days();
    let home = call(&app, "home", json!({ "from": "", "to": TODAY, "by": "month" }));
    assert_eq!((&home["members"], &home["shares"], &home["amount"]), (&json!(4), &json!(40), &json!(400_000)));
    let c = &home["check"];
    assert_eq!((&c["held"], &c["confirmed"], &c["total"], &c["paid"]), (&json!({ "n": 4, "amount": 235_000 }), &json!(250_000), &json!(515_000), &json!(30_000)));
    assert_eq!(home["gaps"], json!({ "gap": 3, "pending": 0, "paying": 0 }));
    let gaps: Vec<i64> = who.iter().map(|id| get(&app, *id, "")["gap"].as_i64().unwrap()).collect();
    assert_eq!(gaps, [0, -50_000, -50_000, -50_000, 0]);
    let list = call(&app, "gaps", json!({ "at": "", "show": "all", "left": true }));
    assert_eq!(list["total"], json!({ "shares": 40, "book": 400_000, "confirmed": 250_000, "gap": -150_000 }));
    let why: Vec<Value> = money[2..].iter().map(|id| dep(&app, *id)["reasons"].clone()).collect();
    assert_eq!(why, [json!(["same_name"]), json!([]), json!(["unknown"]), json!(["combined"]), json!(["uneven"])]);
    proves(&app);
}

#[test]
fn figures_of_an_earlier_day() {
    let (app, who, _) = two_days();
    let home = call(&app, "home", json!({ "from": "", "to": "2025-12-31", "by": "month" }));
    assert_eq!((&home["members"], &home["shares"], &home["amount"]), (&json!(5), &json!(43), &json!(430_000)));
    assert_eq!((&home["check"]["confirmed"], &home["check"]["held"], &home["check"]["total"]), (&json!(280_000), &json!({ "n": 1, "amount": 50_000 }), &json!(330_000)));
    let day = |at: &str| {
        let m = get(&app, who[4], at);
        (m["status"].clone(), m["shares"].clone())
    };
    assert_eq!(day("2026-11-29"), (json!("in"), json!(3)));
    assert_eq!(day("2026-11-30"), (json!("out"), json!(0)));
    // The day of joining counts, and a day to come is today.
    assert_eq!(call(&app, "members.list", json!({ "at": "2025-09-01", "status": "in" }))["counts"], json!({ "in": 5, "out": 0, "all": 5 }));
    assert_eq!(call(&app, "members.list", json!({ "at": "2030-01-01", "status": "all" }))["at"], TODAY);
}

#[test]
fn what_moved_in_a_period() {
    let (app, who, _) = two_days();
    let m = call(&app, "moves", json!({ "from": "2026-01-01", "to": TODAY }));
    assert_eq!(m["total"], json!({ "open": 43, "up": 0, "down": 3, "close": 40 }));
    let all = call(&app, "moves", json!({ "from": "", "to": TODAY }));
    assert_eq!(all["total"], json!({ "open": 0, "up": 43, "down": 3, "close": 40 }));
    // Nothing moved and nothing left: not in the table.
    change(&app, who[0], "leave", TODAY, 0).unwrap();
    let ids = |v: &Value| v["rows"].as_array().unwrap().iter().map(|r| r["member"]["id"].as_i64().unwrap()).collect::<Vec<_>>();
    assert_eq!(ids(&call(&app, "moves", json!({ "from": "2026-12-01", "to": TODAY }))), [who[0], who[1], who[2], who[3]]);
    assert_eq!(fails(&app, "moves", json!({ "from": "2026-02-01", "to": "2026-01-01" })), "error.date_bad");
    let home = call(&app, "home", json!({ "from": "2026-01-01", "to": TODAY, "by": "year" }));
    assert_eq!((&home["shares_up"], &home["shares_down"], &home["left"], &home["joined"]), (&json!(0), &json!(13), &json!(2), &json!(0)));
    assert_eq!(home["joins"], json!([{ "at": "2022", "n": 0 }, { "at": "2023", "n": 0 }, { "at": "2024", "n": 2 }, { "at": "2025", "n": 3 }, { "at": "2026", "n": 0 }]));
    let net = home["net"].as_array().unwrap();
    assert_eq!((net.len(), &net[10], &net[11]), (12, &json!({ "at": "2026-11", "amount": -30_000 }), &json!({ "at": "2026-12", "amount": -100_000 })));
}

#[test]
fn refunds_missing_partly_paid_and_too_much() {
    let app = app();
    setup(&app, "ordinary");
    let id = member(&app, "최민재", "2024-05-01", 3);
    deposit(&app, "2024-05-01", "최민재", 30_000);
    change(&app, id, "leave", "2026-11-30", 0).unwrap();
    let now = || {
        let m = get(&app, id, "");
        (m["gap"].as_i64().unwrap(), m["pending"].as_i64().unwrap(), m["state"].as_str().unwrap().to_string(), m["next"]["key"].clone())
    };
    assert_eq!(now(), (30_000, 30_000, "pending".into(), json!("refund")));
    assert_eq!(call(&app, "refunds.suggest", json!({ "member_id": id, "date": "" })), json!({ "pending": 30_000, "confirmed": 30_000 }));
    let r = refund(&app, id, "2026-12-01", 10_000, 10_000);
    assert_eq!(now(), (20_000, 20_000, "pending".into(), json!("refund")));
    let ver = |app: &App| call(app, "refunds.list", json!({ "q": "" }))["rows"][0]["ver"].clone();
    let set = |paid: i64, closed: i64| call(&app, "refunds.save", json!({ "id": r, "ver": ver(&app), "member_id": id, "date": "2026-12-01", "paid": paid, "closed": closed, "note": "" }));
    set(30_000, 30_000);
    assert_eq!(now(), (0, 0, "ok".into(), Value::Null));
    set(40_000, 40_000);
    assert_eq!(now(), (-10_000, 0, "over".into(), json!("over")));
    set(27_000, 30_000);
    assert_eq!(now(), (0, 0, "ok".into(), Value::Null));
    assert_eq!(call(&app, "members.get", json!({ "id": id, "at": "" }))["stake"], 3_000);
    assert_eq!(call(&app, "home", json!({ "from": "", "to": "", "by": "month" }))["check"]["stake"], 3_000);
    proves(&app);
}

#[test]
fn six_states() {
    let of = |linked: i64, closed: i64, shares: i64, reduced: i64, due: Option<&str>| Standing { linked, closed, shares, reduced, book: shares * 10, ..Standing::default() }.state(10, due, TODAY);
    assert_eq!(of(50, 0, 5, 0, None), "ok");
    assert_eq!(of(80, 0, 5, 3, None), "pending");
    assert_eq!(of(0, 10, 0, 0, None), "over");
    assert_eq!(of(30, 0, 5, 0, Some(TODAY)), "paying");
    assert_eq!(of(30, 0, 5, 0, Some("2026-12-30")), "less");
    assert_eq!(of(30, 0, 5, 0, None), "less");
    assert_eq!(of(100, 0, 5, 3, None), "more");
}

#[test]
fn sample_adds_up() {
    for lang in LANGS {
        let app = app_on(lang, TODAY);
        assert_eq!(call(&app, "sample.load", json!({})), json!({}));
        let home = call(&app, "home", json!({ "from": "", "to": "", "by": "month" }));
        assert_eq!((&home["members"], &home["shares"], &home["amount"]), (&json!(11), &json!(104), &json!(1_040_000)), "{lang}");
        let c = &home["check"];
        assert_eq!(c["held"], json!({ "n": 5, "amount": 235_000 }), "{lang}");
        assert_eq!(c["out"], json!({ "n": 1, "amount": 50_000 }));
        assert_eq!((&c["confirmed"], &c["total"], &c["paid"]), (&json!(840_000), &json!(1_155_000), &json!(30_000)));
        assert_eq!(home["gaps"], json!({ "gap": 6, "pending": 1, "paying": 1 }), "{lang}");
        let gaps = call(&app, "gaps", json!({ "at": "", "show": "gap", "left": false }));
        let state = |r: &Value| (r["no"].as_str().unwrap().to_string(), r["state"].as_str().unwrap().to_string());
        let states: Vec<_> = gaps["rows"].as_array().unwrap().iter().map(state).collect();
        assert_eq!(states, [("2", "less"), ("3", "less"), ("4", "less"), ("9", "less"), ("11", "more"), ("12", "less")].map(|(a, b)| (a.into(), b.into())), "{lang}");
        assert_eq!(call(&app, "gaps", json!({ "at": "", "show": "pending", "left": false }))["rows"][0]["pending"], 40_000);
        assert_eq!(call(&app, "gaps", json!({ "at": "", "show": "paying", "left": false }))["rows"][0]["gap"], -50_000);
        assert_eq!(call(&app, "gaps", json!({ "at": "", "show": "all", "left": true }))["total"]["gap"], -200_000);
        proves(&app);
    }
}

#[test]
fn sample_can_be_settled_to_no_difference() {
    let app = app();
    call(&app, "sample.load", json!({}));
    let held = call(&app, "deposits.list", json!({ "state": "held", "q": "", "reason": "", "limit": 100 }))["rows"].as_array().unwrap().clone();
    let of = |amount: i64, name: &str| held.iter().find(|d| d["amount"] == amount && d["name"].as_str().unwrap().contains(name)).unwrap().clone();
    let spouse = of(50_000, "정우진");
    assert_eq!(cands(&spouse)[0], (4, "note"));
    assert_eq!((&spouse["cands"][0]["gap"], &spouse["cands"][0]["after"]), (&json!(-50_000), &json!(0)));
    link(&app, spouse["id"].as_i64().unwrap(), 4, true);
    assert_eq!(data(&app).members[&4].aliases, ["정우진"]);
    assert_eq!(call(&app, "state", json!({}))["counts"]["held"], 4);
    let twins: Vec<i64> = held.iter().filter(|d| d["reasons"] == json!(["same_name"])).map(|d| d["id"].as_i64().unwrap()).collect();
    link(&app, twins[0], 2, false);
    link(&app, twins[1], 3, false);
    // Both at once, with what the split form starts with.
    let parts = |d: &Value| d["fill"].as_array().unwrap().iter().filter(|p| !p["amount"].is_null()).map(|p| json!({ "kind": p["kind"], "member_id": p["member"]["id"], "amount": p["amount"], "note": "" })).collect::<Vec<_>>();
    let (both, odd) = (of(70_000, "장은우"), of(15_000, "한도윤"));
    assert_eq!(parts(&both), [json!({ "kind": "share", "member_id": 12, "amount": 50_000, "note": "" }), json!({ "kind": "share", "member_id": 9, "amount": 20_000, "note": "" })]);
    assert_eq!(parts(&odd), [json!({ "kind": "fee", "member_id": 7, "amount": 15_000, "note": "" })]);
    let item = |d: &Value| json!({ "id": d["id"], "ver": d["ver"], "parts": parts(d), "remember": false });
    call(&app, "deposits.resolve", json!({ "items": [item(&both), item(&odd)] }));
    assert_eq!(get(&app, 11, "")["next"], json!({ "key": "add", "n": 3, "money": 30_000 }));
    change(&app, 11, "add", TODAY, 3).unwrap();
    assert_eq!(call(&app, "home", json!({ "from": "", "to": "", "by": "month" }))["gaps"]["gap"], 0);
    let fees = call(&app, "members.get", json!({ "id": 7, "at": "" }))["fees"].clone();
    assert_eq!((&fees[0]["id"], &fees[0]["deposit_id"], &fees[0]["amount"]), (&Value::Null, &odd["id"], &json!(15_000)));
    proves(&app);
}

#[test]
fn sample_leaves_only_what_is_the_persons_own() {
    let app = app();
    call(&app, "setup.save", json!({ "kind": "ordinary", "unit": 5_000, "currency": "KRW" }));
    call(&app, "sample.load", json!({}));
    assert_eq!(fails(&app, "sample.load", json!({})), "error.sample_busy");
    call(&app, "sample.clear", json!({}));
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["setup"]["unit"], &state["sample"], &state["counts"]["members"]), (&json!(5_000), &json!(false), &json!(0)));
    call(&app, "sample.load", json!({}));
    let mine = deposit(&app, TODAY, "김하늘", 100_000);
    assert_eq!(dep(&app, mine)["state"], "ok");
    call(&app, "sample.clear", json!({}));
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["setup"]["unit"], &state["sample"], &state["counts"]["deposits"]), (&json!(10_000), &json!(false), &json!(1)));
    assert_eq!(dep(&app, mine)["state"], "held");
    let log = call(&app, "log", json!({ "member_id": null, "from": "", "to": "", "before": null }));
    assert_eq!((&log["rows"][0]["act"], &log["rows"][1]["act"]), (&json!("deposit_reheld"), &json!("sample_clear")));
    assert!(log["rows"].as_array().unwrap().iter().all(|r| r["act"] != "sample_load"));
}

// ---------- whose money ----------
#[test]
fn candidates_come_in_the_order_that_helps() {
    let (app, who, money) = two_days();
    assert_eq!(cands(&dep(&app, money[2])), [(who[1], "short_same"), (who[2], "short_same")]);
    assert_eq!(cands(&dep(&app, money[5])), [(who[0], "in_name"), (who[3], "in_name")]);
    assert_eq!(cands(&dep(&app, money[6])), [(who[0], "same_name")]);
    // Nothing in the register: everyone short by just this much.
    assert_eq!(cands(&dep(&app, money[4])), [(who[1], "short_same"), (who[2], "short_same"), (who[3], "short_same")]);
    // Linked once under this name, then written in the note, then the same money.
    link(&app, money[4], who[3], true);
    let m = get(&app, who[0], "");
    call(&app, "members.save", json!({ "id": who[0], "ver": m["ver"], "name": "김하늘", "no": "1", "joined": "2024-03-02", "phone": "", "aliases": [], "due": "", "note": "정우진 이모" }));
    let again = deposit(&app, "2026-07-01", "정우진", 50_000);
    let d = dep(&app, again);
    assert_eq!((strs(&d["reasons"]), cands(&d)), (vec!["unknown"], vec![(who[3], "alias"), (who[0], "note"), (who[1], "short_same"), (who[2], "short_same")]));
    assert_eq!(d["cands"][1]["vars"]["note"], "정우진 이모");
    let odd = dep(&app, deposit(&app, "2026-07-02", "김하늘출자", 5_000));
    assert_eq!((strs(&odd["reasons"]), cands(&odd)[0]), (vec!["unknown", "uneven"], (who[0], "in_name")));
    let others = dep(&app, deposit(&app, "2026-07-03", "박서연 외 2명", 50_000));
    assert_eq!((strs(&others["reasons"]), cands(&others)), (vec!["combined"], vec![(who[3], "in_name")]));
    let late = dep(&app, deposit(&app, "2026-12-01", "최민재", 10_000));
    assert_eq!((strs(&late["reasons"]), cands(&late)), (vec!["after_leave"], vec![(who[4], "left")]));
    assert_eq!(late["cands"][0]["vars"]["date"], "2026-11-30");
    let nameless = dep(&app, deposit(&app, "2026-07-04", "", 10_000));
    assert_eq!(strs(&nameless["reasons"]), ["unknown"]);
}

#[test]
fn a_name_in_the_memo_goes_before_the_same_money() {
    let (app, who, money) = two_days();
    link(&app, money[4], who[3], false);
    let one = |name: &str, memo: &str| {
        let id = call(&app, "deposits.save", json!({ "date": "2026-08-01", "time": "", "name": name, "amount": 50_000, "memo": memo }))["id"].as_i64().unwrap();
        dep(&app, id)
    };
    let d = one("정가람", "박서연 엄마, 출자금");
    assert_eq!((&d["state"], strs(&d["reasons"]), cands(&d)), (&json!("held"), vec!["unknown"], vec![(who[3], "in_memo"), (who[1], "short_same"), (who[2], "short_same")]));
    assert_eq!(d["fill"][0]["member"]["id"], who[3]);
    let two = one("도담", "김하늘 박서연");
    assert_eq!((cands(&two)[0].1, cands(&two)[1].1, &two["fill"][0]["member"]), ("in_memo", "in_memo", &Value::Null));
}

#[test]
fn taking_a_link_back_forgets_the_name_it_added() {
    let (app, who, _) = two_days();
    let aliases = |id: i64| get(&app, id, "")["aliases"].clone();
    let reopen = |id: i64| call(&app, "deposits.reopen", json!({ "ids": [id] }));
    let (a, b) = (deposit(&app, "2026-08-01", "정가람", 50_000), deposit(&app, "2026-08-02", "정가람", 50_000));
    link(&app, a, who[1], true);
    link(&app, b, who[1], true);
    assert_eq!(aliases(who[1]), json!(["정가람"]));
    // The other link still stands for the name.
    reopen(a);
    assert_eq!(aliases(who[1]), json!(["정가람"]));
    let back = reopen(b);
    assert_eq!(aliases(who[1]), json!([]));
    assert_eq!(cands(&dep(&app, b)).iter().filter(|c| c.1 == "alias").count(), 0);
    call(&app, "undo", json!({ "id": back["undo"] }));
    assert_eq!(aliases(who[1]), json!(["정가람"]));
    reopen(b);

    // Written by a person, before the link or again after it: it stays.
    let write = |names: Value| {
        let m = get(&app, who[2], "");
        call(&app, "members.save", json!({ "id": who[2], "ver": m["ver"], "name": m["name"], "no": m["no"], "joined": m["joined"], "phone": "", "aliases": names, "due": "", "note": "" }));
    };
    write(json!(["정가람"]));
    link(&app, a, who[2], true);
    reopen(a);
    assert_eq!(aliases(who[2]), json!(["정가람"]));
    write(json!([]));
    link(&app, a, who[2], true);
    write(json!([]));
    write(json!(["정가람"]));
    reopen(a);
    assert_eq!(aliases(who[2]), json!(["정가람"]));
}

#[test]
fn two_of_a_name_are_told_apart_everywhere() {
    let (app, who, money) = two_days();
    let m = get(&app, who[2], "");
    call(&app, "members.save", json!({ "id": who[2], "ver": m["ver"], "name": "이준호", "no": "3", "joined": "2025-06-20", "phone": "0937", "aliases": [], "due": "", "note": "" }));
    link(&app, money[2], who[2], false);
    let to = dep(&app, money[2])["parts"][0]["member"].clone();
    assert_eq!((&to["same_name"], &to["no"]), (&json!(true), &json!("3")));
    let log = call(&app, "log", json!({ "member_id": null, "from": "", "to": "", "before": null }))["rows"].clone();
    let line = log.as_array().unwrap().iter().find(|l| l["member_id"] == who[2] && l["after"].to_string().contains("(3번")).unwrap_or_else(|| panic!("{log}"));
    assert_eq!(line["twin"], json!({ "no": "3", "phone4": "0937" }));
    assert!(log.as_array().unwrap().iter().filter(|l| l["member_id"] == who[0]).all(|l| l["twin"].is_null()));
    let todo = call(&app, "gaps", json!({ "at": "", "show": "gap", "left": false }))["todo"]["rows"].clone();
    assert!(todo.as_array().unwrap().iter().filter(|r| r["member"]["name"] == "이준호").all(|r| r["member"]["same_name"] == true));
}

#[test]
fn back_on_hold_stays_on_hold() {
    let (app, who, money) = two_days();
    assert_eq!(call(&app, "deposits.reopen", json!({ "ids": [money[0]] }))["n"], 1);
    let d = dep(&app, money[0]);
    assert_eq!((strs(&d["reasons"]), cands(&d)), (vec!["returned"], vec![(who[0], "returned")]));
    deposit(&app, "2026-07-01", "새봄", 10_000);
    assert_eq!(dep(&app, money[0])["state"], "held");
}

#[test]
fn a_name_inside_a_longer_one_does_not_count() {
    let app = app();
    setup(&app, "social");
    let ids: Vec<i64> = ["이준", "이준호", "Ana", "Mariana"].iter().map(|n| member(&app, n, "2026-01-01", 1)).collect();
    let why = |name: &str| {
        let d = dep(&app, deposit(&app, "2026-02-01", name, 10_000));
        (strs(&d["reasons"]).join(","), cands(&d).iter().filter(|c| c.1 == "in_name").map(|c| c.0).collect::<Vec<_>>())
    };
    assert_eq!(why("이준호출자"), ("unknown".into(), vec![ids[1]]));
    assert_eq!(why("이준호 이준"), ("combined".into(), vec![ids[1], ids[0]]));
    assert_eq!(why("Mariana Souza"), ("unknown".into(), vec![ids[3]]));
    assert_eq!(why("pago ANA"), ("unknown".into(), vec![ids[2]]));
    assert_eq!(dep(&app, deposit(&app, "2026-02-02", " mari ana", 10_000))["parts"][0]["member"]["id"], ids[3]);
}

#[test]
fn the_order_things_came_in_does_not_matter() {
    let people = [("김하늘", "2024-03-02", 10), ("이준호", "2025-01-15", 5), ("이준호", "2025-06-20", 5), ("박서연", "2025-09-01", 20)];
    let money = [("2024-03-02", "김하늘", 100_000), ("2025-01-15", "이준호", 50_000), ("2025-09-03", "박서연", 150_000), ("2025-10-03", "박서연", 15_000)];
    let state = |first: bool| {
        let app = app();
        setup(&app, "social");
        let add_money = || money.iter().for_each(|(d, n, a)| _ = deposit(&app, d, n, *a));
        if first {
            add_money();
        }
        people.iter().for_each(|(n, d, s)| _ = member(&app, n, d, *s));
        if !first {
            add_money();
        }
        data(&app).deposits.values().map(|d| (d.name.clone(), d.first_member())).collect::<Vec<_>>()
    };
    assert_eq!(state(true), state(false));
}

#[test]
fn a_second_member_of_the_name_puts_links_back_on_hold() {
    let (app, who, money) = two_days();
    let out = call(&app, "members.save", json!({ "name": "김하늘", "no": "", "joined": "2026-01-01", "shares": 1, "phone": "", "aliases": [], "due": "", "note": "" }));
    assert_eq!(out["reheld"], 1);
    assert_eq!(strs(&dep(&app, money[0])["reasons"]), ["same_name"]);
    let log = call(&app, "log", json!({ "member_id": null, "from": "", "to": "", "before": null }));
    assert_eq!((&log["rows"][0]["act"], &log["rows"][0]["who"], &log["rows"][0]["vars"]["n"]), (&json!("deposit_reheld"), &json!("auto"), &json!(1)));
    call(&app, "undo", json!({ "id": out["undo"] }));
    assert_eq!(dep(&app, money[0])["parts"][0]["member"]["id"], who[0]);
}

// ---------- changing ----------
#[test]
fn undo_brings_a_deleted_member_back_whole() {
    let (app, who, money) = two_days();
    call(&app, "fees.save", json!({ "member_id": who[0], "date": "2026-01-01", "kind": "fee", "amount": 5_000, "note": "" }));
    link(&app, money[6], who[0], false);
    let before = data(&app);
    assert_eq!(call(&app, "members.delete_check", json!({ "id": who[0] })), json!({ "name": "김하늘", "deposits": 2, "records": 1, "left": false }));
    let out = call(&app, "members.delete", json!({ "id": who[0] }));
    let log = |app: &App| call(app, "log", json!({ "member_id": who[0], "from": "", "to": "", "before": null }))["rows"].as_array().unwrap().clone();
    assert!(log(&app).iter().all(|r| r["vars"].get("name").is_none_or(Value::is_null) && r["before"].is_null() && r["after"].is_null()));
    assert_eq!(data(&app).fees.len(), 0);
    call(&app, "undo", json!({ "id": out["undo"] }));
    let after = data(&app);
    assert_eq!((&after.members[&who[0]].name, after.changes.len(), after.fees.len()), (&"김하늘".to_string(), before.changes.len(), 1));
    assert_eq!(after.deposits[&money[6]].parts, before.deposits[&money[6]].parts);
    assert!(log(&app).iter().any(|r| r["act"] == "member_add" && r["vars"]["name"] == "김하늘" && r["after"]["shares"] == 10));
    proves(&app);
}

#[test]
fn undo_stops_when_the_same_row_changed_again() {
    let (app, who, money) = two_days();
    let linked = link(&app, money[4], who[3], false);
    call(&app, "deposits.reopen", json!({ "ids": [money[4]] }));
    assert_eq!(fails(&app, "undo", json!({ "id": linked["undo"] })), "error.undo_changed");
    // A link made by itself meanwhile is no change of a person's.
    let added = call(&app, "deposits.save", json!({ "date": "2026-08-01", "time": "", "name": "새봄", "amount": 10_000, "memo": "" }));
    member(&app, "새봄", "2026-01-01", 1);
    assert_eq!(dep(&app, added["id"].as_i64().unwrap())["state"], "ok");
    call(&app, "undo", json!({ "id": added["undo"] }));
    assert_eq!(fails(&app, "deposits.get", json!({ "id": added["id"] })), "error.gone");
    assert_eq!(fails(&app, "undo", json!({ "id": added["undo"] })), "error.undo_changed");
}

#[test]
fn a_form_opened_before_a_change_is_told() {
    let (app, who, money) = two_days();
    let m = get(&app, who[0], "");
    let save = json!({ "id": who[0], "ver": m["ver"], "name": "김하늘", "no": "1", "joined": "2024-03-02", "phone": "010-1234-5678", "aliases": [], "due": "", "note": "" });
    call(&app, "members.save", save.clone());
    assert_eq!(get(&app, who[0], "")["phone4"], "5678");
    assert_eq!(fails(&app, "members.save", save), "error.changed");
    assert_eq!(fails(&app, "members.save", json!({ "id": 99, "ver": 1, "name": "가" })), "error.gone");
    let d = dep(&app, money[4]);
    link(&app, money[4], who[3], false);
    let again = json!({ "items": [{ "id": money[4], "ver": d["ver"], "parts": [{ "kind": "share", "member_id": who[1], "amount": 50_000 }], "remember": false }] });
    assert_eq!(fails(&app, "deposits.resolve", again), "error.settled");
}

#[test]
fn shares_never_go_below_zero_on_any_day() {
    let app = app();
    setup(&app, "social");
    let id = member(&app, "윤채원", "2026-01-01", 5);
    let err = |r: Result<Value, Fault>| r.unwrap_err().1;
    change(&app, id, "reduce", "2026-08-01", 4).unwrap();
    assert_eq!(err(change(&app, id, "reduce", "2026-07-01", 2)), r#"error.short_shares {"date":"2026-08-01"}"#);
    assert_eq!(err(change(&app, id, "reduce", "2026-07-01", 1)), "error.reduce_all");
    assert_eq!(err(change(&app, id, "join", "2026-09-01", 1)), "error.joined_already");
    change(&app, id, "leave", "2026-10-01", 0).unwrap();
    assert_eq!(err(change(&app, id, "add", "2026-11-01", 1)), "error.left_already");
    assert_eq!(err(change(&app, id, "join", "2026-10-01", 1)), "error.rejoin_early");
    change(&app, id, "join", "2026-10-02", 2).unwrap();
    assert_eq!(err(change(&app, id, "add", "2027-01-01", 1)), "error.date_future");
    let one = call(&app, "members.get", json!({ "id": id, "at": "" }));
    assert_eq!(one["changes"].as_array().unwrap().iter().map(|c| c["left"].as_i64().unwrap()).collect::<Vec<_>>(), [5, 1, 0, 2]);
    assert_eq!(fails(&app, "changes.delete", json!({ "id": one["first"] })), "error.first_join");
    assert_eq!(fails(&app, "changes.delete", json!({ "id": one["changes"][2]["id"] })), "error.joined_already");
    let m = &one["member"];
    let late = json!({ "id": id, "ver": m["ver"], "name": "윤채원", "no": "1", "joined": "2026-09-01", "aliases": [] });
    assert_eq!(fails(&app, "members.save", late), "error.join_late");
}

#[test]
fn limits_are_kept() {
    let (app, who, _) = two_days();
    let money = |date: &str, amount: i64| json!({ "date": date, "time": "", "name": "가", "amount": amount, "memo": "" });
    assert_eq!(fails(&app, "deposits.save", money("2027-01-01", 1)), "error.date_future");
    assert_eq!(fails(&app, "deposits.save", money("2026-02-30", 1)), "error.date_bad");
    assert_eq!(fails(&app, "deposits.save", money(TODAY, 0)), "error.amount_bad");
    assert!(app.call("deposits.save", &money(TODAY, 1_000_000_000_001)).is_err());
    assert!(change(&app, who[0], "add", TODAY, 1_000_001).is_err());
    call(&app, "setup.save", json!({ "kind": "social", "unit": 100_000_000, "currency": "KRW" }));
    assert!(change(&app, who[0], "add", TODAY, 9_991).is_err());
    let found = call(&app, "members.find", json!({ "q": "" }));
    assert_eq!(found["rows"].as_array().unwrap().len(), 5);
    proves(&app);
}

#[test]
fn a_new_amount_frees_even_a_persons_link() {
    let (app, who, money) = two_days();
    link(&app, money[4], who[3], false);
    let d = dep(&app, money[4]);
    let save = |amount: i64, name: &str, ver: &Value| call(&app, "deposits.save", json!({ "id": money[4], "ver": ver, "date": "2026-02-10", "time": "", "name": name, "amount": amount, "memo": "" }));
    assert_eq!(save(50_000, "정 우진", &d["ver"])["state"], "ok");
    assert_eq!(save(60_000, "정 우진", &dep(&app, money[4])["ver"])["state"], "held");
    proves(&app);
}

#[test]
fn a_split_must_add_up_and_name_a_member() {
    let (app, who, money) = two_days();
    let d = dep(&app, money[5]);
    let tries = |parts: Value| fails(&app, "deposits.resolve", json!({ "items": [{ "id": money[5], "ver": d["ver"], "parts": parts, "remember": false }] }));
    assert_eq!(tries(json!([{ "kind": "share", "member_id": who[3], "amount": 50_000 }])), "error.split_sum");
    assert_eq!(tries(json!([{ "kind": "fee", "member_id": null, "amount": 100_000 }])), "error.member_missing");
    assert_eq!(tries(json!([{ "kind": "share", "member_id": who[3], "amount": 100_001 }, { "kind": "other", "member_id": null, "amount": -1 }])), "error.amount_bad");
    call(&app, "deposits.resolve", json!({ "items": [{ "id": money[5], "ver": d["ver"], "parts": [{ "kind": "share", "member_id": who[3], "amount": 50_000 }, { "kind": "annual", "member_id": who[0], "amount": 30_000 }, { "kind": "other", "member_id": null, "amount": 20_000, "note": "책값" }], "remember": false }] }));
    let c = call(&app, "home", json!({ "from": "", "to": "", "by": "month" }))["check"].clone();
    assert_eq!((&c["confirmed"], &c["out"]["amount"], &c["held"]["n"]), (&json!(300_000), &json!(50_000), &json!(3)));
    proves(&app);
}

#[test]
fn a_new_share_price_tells_what_it_does_first() {
    let (app, _, _) = two_days();
    let next = json!({ "kind": "social", "unit": 20_000, "currency": "KRW" });
    assert_eq!(call(&app, "setup.check", next.clone()), json!({ "before": 400_000, "after": 800_000, "reheld": 2 }));
    assert_eq!(call(&app, "setup.save", next)["reheld"], 2);
    assert_eq!(fails(&app, "setup.save", json!({ "kind": "social", "unit": 1_000, "currency": "USD" })), "error.currency_digits");
    assert_eq!(fails(&app, "setup.save", json!({ "kind": "social", "unit": 0, "currency": "KRW" })), "error.unit_range");
    proves(&app);
}

#[test]
fn a_whole_above_thirty_percent_is_told_only_above_it() {
    let app = app();
    setup(&app, "social");
    let ids: Vec<i64> = [("가온", 30), ("나래", 31), ("다솜", 39)].iter().map(|(n, s)| member(&app, n, "2026-01-01", *s)).collect();
    let pct = |id: i64| call(&app, "members.get", json!({ "id": id, "at": "" }))["pct"].clone();
    assert_eq!((pct(ids[0]), pct(ids[1]), pct(ids[2])), (Value::Null, json!(31), json!(39)));
}

/// The screen warns of a limit in Korean law. The tool answers a question, so the currency does not matter.
#[test]
fn an_assistant_reads_a_part_above_thirty_percent_in_any_currency() {
    let app = app_on("en", TODAY);
    approve(&app, "setup", json!({ "action": "save", "kind": "social", "share_price": 12.5, "currency": "USD" })).1.unwrap();
    edit(&app, "member", json!({ "action": "add", "members": [{ "name": "Ana Lee", "joined": "2026-01-02", "shares": 6 }, { "name": "Bo Kim", "joined": "2026-01-02", "shares": 3 }, { "name": "Cy Roe", "joined": "2026-06-01", "shares": 1 }] })).unwrap();
    let part = |args: Value| tool(&app, "coop_shares_members", args).unwrap()["result"]["percent_of_all_shares"].clone();
    assert_eq!((part(json!({ "member": "Ana Lee" })), part(json!({ "member": "Bo Kim" }))), (json!(60), Value::Null));
    assert_eq!(part(json!({ "member": "Bo Kim", "date": "2026-02-01" })), json!(34));
    assert_eq!(call(&app, "members.get", json!({ "id": 1, "at": "" }))["pct"], Value::Null);
}

// ---------- reading days and amounts ----------
fn how(lang: &'static str) -> How<'static> {
    How { today: "2026-12-30", lang, order: None }
}

#[test]
fn reads_days() {
    let read = |s: &str, lang| parse::date(s, &how(lang)).map(|d| (d.date, d.time, d.unsure));
    let sure = |d: &str, t: &str| Some((d.to_string(), t.to_string(), false));
    for s in ["2026-05-10", "2026.5.10", "2026. 5. 10.", "26/05/10", "20260510", "5월 10일", "2026년 5월 10일", "２０２６－０５－１０", "2026/05/10 (일)", "5/10"] {
        assert_eq!(read(s, "ko").map(|d| d.0), Some("2026-05-10".into()), "{s}");
    }
    assert_eq!(read("2026-05-10 14:30:05", "ko"), sure("2026-05-10", "14:30:05"));
    assert_eq!(read("2026.05.10 오후 2:30", "ko"), sure("2026-05-10", "14:30"));
    assert_eq!(read("2026-05-10T09:05:00", "ko"), sure("2026-05-10", "09:05:00"));
    assert_eq!(read("20260510143005", "ko"), sure("2026-05-10", "14:30:05"));
    assert_eq!(read("1/5", "ko").unwrap().0, "2026-01-05");
    assert_eq!(read("12/31", "ko").unwrap(), ("2025-12-31".into(), "".into(), false));
    assert_eq!(read("12/30", "ko").unwrap().0, "2026-12-30");
    for s in ["2/29", "2월 30일", "2026-02-30", "2026-13-01", "가나다", "", "100,000", "2026-05-10 25:00"] {
        assert_eq!(read(s, "ko"), None, "{s}");
    }
    assert_eq!(read("05/10/2026", "en"), Some(("2026-05-10".into(), "".into(), true)));
    for lang in ["es", "fr", "pt-BR"] {
        assert_eq!(read("05/10/2026", lang), Some(("2026-10-05".into(), "".into(), true)));
    }
    assert_eq!(read("13/10/2026", "en"), sure("2026-10-13", ""));
    let day_first = How { order: parse::order_of(["05/10/2026", "13/10/2026"].into_iter()), ..how("en") };
    assert_eq!(parse::date("05/10/2026", &day_first).map(|d| (d.date, d.unsure)), Some(("2026-10-05".into(), false)));
}

#[test]
fn reads_times() {
    let all = [("14:30", "14:30"), ("9:05", "09:05"), ("오전 12:10", "00:10"), ("오후 12:10", "12:10"), ("2:30 PM", "14:30"), ("오후 3시", "15:00"), ("15시 5분", "15:05"), ("143005", "14:30:05")];
    for (s, t) in all {
        assert_eq!(parse::time(s).as_deref(), Some(t), "{s}");
    }
    assert_eq!(parse::time("24:10"), None);
}

#[test]
fn reads_amounts() {
    for (s, n) in [("100,000원", 100_000), ("₩100,000", 100_000), ("10만원", 100_000), ("1만 5천원", 15_000), ("1만5000", 15_000), ("만원", 10_000), ("1.5만원", 15_000), ("1억 2,000만", 120_000_000), ("-5,000", -5_000), ("(5,000)", -5_000), ("100.000", 100_000), ("100,000.00", 100_000), ("０", 0)] {
        assert_eq!(parse::money(s, 0), Some(n), "{s}");
    }
    for s in ["1.5", "10만원 900101", "", "열 좌", "1,00", "12a", "1,0000", "."] {
        assert_eq!(parse::money(s, 0), None, "{s}");
    }
    for (s, n) in [("1,234.50", 123_450), ("1.234,50 €", 123_450), ("$12.5", 1_250), ("1.500", 150_000), ("R$ 1.000,00", 100_000), ("1\u{202f}000,00", 100_000), ("7", 700)] {
        assert_eq!(parse::money(s, 2), Some(n), "{s}");
    }
    for lang in LANGS {
        for (n, digits) in [(1_234_567, 0), (123_456_789, 2), (5, 2)] {
            assert_eq!(parse::money(&coop::plain(n, digits, lang), digits), Some(n), "{lang}");
        }
    }
}

// ---------- bringing in ----------
fn read(app: &App, what: &str, text: &str) -> Value {
    call(app, "import.read", json!({ "what": what, "text": text }))
}

fn save(app: &App, what: &str, rows: &Value) -> Value {
    call(app, "import.save", json!({ "what": what, "rows": rows, "change_date": "" }))
}

fn row(p: &Value, line: u64) -> Value {
    p["rows"].as_array().unwrap().iter().find(|r| r["line"] == line).cloned().unwrap_or_else(|| panic!("no line {line}: {p}"))
}

#[test]
fn a_bank_table_goes_in_and_out_as_one() {
    let (app, _, _) = two_days();
    let text = "우리마을 통장\t\t\t\t\n거래일시\t기재내용\t입금액(원)\t출금액(원)\t계좌번호\n\
        2026-06-02 10:00:00\t김하늘\t35,000\t0\t110-222-333444\n2026-06-02 11:00:00\t김하늘\t35,000\t0\t110-222-333444\n\
        2026-06-03 09:30:01\t박서연\t50,000\t\t110-222-333444\n2026-06-04 09:30\t문구점\t0\t12,000\t110-222-333444\n\t\t\t\t\n합계\t\t120,000\t12,000\t\n";
    let p = read(&app, "deposits", text);
    assert_eq!((&p["by"], &p["mapped_by"], &p["missing"]), (&json!("table"), &json!("names"), &json!([])));
    assert_eq!(p["skipped"], json!({ "in": 0, "out": 1, "blank": 2 }));
    // The account number cannot be chosen, nor seen.
    assert!(p["columns"].as_array().unwrap().iter().all(|c| c["n"] != 4) && !p.to_string().contains("333444"));
    // One is kept already: of two alike only the first is.
    assert_eq!((&row(&p, 3)["status"], &row(&p, 3)["on"], &row(&p, 4)["status"], &row(&p, 4)["on"]), (&json!("same"), &json!(false), &json!("new"), &json!(true)));
    assert_eq!(row(&p, 5)["cells"], json!({ "date": "2026-06-03", "time": "09:30:01", "payer": "박서연", "in": "50,000", "memo": "" }));
    let out = save(&app, "deposits", &p["rows"]);
    assert_eq!((&out["n"], &out["ok"], &out["held"]), (&json!(2), &json!(1), &json!(1)));
    call(&app, "undo", json!({ "id": out["undo"] }));
    assert_eq!(call(&app, "state", json!({}))["counts"]["deposits"], 7);
}

#[test]
fn a_missing_column_is_named_and_can_be_chosen() {
    let app = app();
    setup(&app, "social");
    let p = read(&app, "members", "성명\t언제부터\t좌수\n강이든\t2026-03-02\t10\n");
    assert_eq!((&p["missing"], &p["rows"]), (&json!(["joined"]), &json!([])));
    assert_eq!(p["columns"][1], json!({ "n": 1, "title": "언제부터", "sample": "2026-03-02" }));
    let p = call(&app, "import.map", json!({ "what": "members", "table": p["table"], "map": { "name": 0, "joined": 1, "shares": 2 }, "change_date": "" }));
    assert_eq!((&p["missing"], &p["rows"][0]["cells"]["joined"]), (&json!([]), &json!("2026-03-02")));
    // The model may match it instead, but only to a column that bears it out.
    for (column, found) in [(1, true), (0, false)] {
        answers(&app, json!({ "map": [{ "field": "joined", "column": column }] }));
        let p = read(&app, "members", "성명\t언제부터\t좌수\n강이든\t2026-03-02\t10\n");
        assert_eq!((p["mapped_by"] == "model", p["missing"] == json!([])), (found, found));
    }
}

#[test]
fn a_register_corrects_adds_and_asks() {
    let app = app();
    setup(&app, "social");
    let kim = member(&app, "김하늘", "2024-03-02", 5);
    let lee = member(&app, "이준호", "2025-01-15", 5);
    member(&app, "박서연", "2025-09-01", 5);
    let text = "번호\t이름\t가입일\t좌수\t탈퇴일\t연락처\n1\t김하늘\t2024-03-02\t8\t\t010-1111-0937\n\t이준호\t2025-06-20\t3\t\t\n\t새나리\t2026-02-01\t4\t\t\n9\t도담\t2025-02-01\t0\t2026-03-01\t\n\t먼훗날\t2027-02-01\t1\t\t\n\t셈\t2026-02-30\t두좌\t\t\n";
    let p = read(&app, "members", text);
    assert_eq!(p["absent"], 2);
    let r = row(&p, 2);
    assert_eq!((&r["status"], &r["member"]["id"], &r["change"], &r["cells"]["phone"]), (&json!("update"), &json!(kim), &json!({ "from": 5, "to": 8, "kind": "add", "shares": 3 }), &json!("0937")));
    let r = row(&p, 3);
    assert_eq!((&r["status"], &r["choices"][0]["id"]), (&json!("who"), &json!(lee)));
    assert_eq!(row(&p, 4)["status"], "new");
    assert_eq!(row(&p, 5)["bad"], json!({ "shares": "bad.left_shares" }));
    assert_eq!(row(&p, 6)["bad"], json!({ "joined": "bad.date_future" }));
    assert_eq!(row(&p, 7)["bad"], json!({ "joined": "bad.date", "shares": "bad.shares" }));
    // What needs a person comes first.
    let lines: Vec<u64> = p["rows"].as_array().unwrap().iter().map(|r| r["line"].as_u64().unwrap()).collect();
    assert_eq!(lines, [3, 5, 6, 7, 2, 4]);
    assert_eq!(fails(&app, "import.save", json!({ "what": "members", "rows": p["rows"], "change_date": "" })), "error.unread");
    let mut rows = p["rows"].clone();
    rows[0]["pick"] = json!("new");
    rows[1]["cells"]["shares"] = json!("0");
    rows[2]["on"] = json!(false);
    rows[3]["on"] = json!(false);
    let rows = call(&app, "import.check", json!({ "what": "members", "rows": rows, "change_date": "2026-12-01" }))["rows"].clone();
    assert_eq!((&rows[0]["status"], &rows[1]["bad"], &rows[2]["on"]), (&json!("new"), &json!({}), &json!(false)));
    let out = call(&app, "import.save", json!({ "what": "members", "rows": rows, "change_date": "2026-12-01" }));
    assert_eq!((&out["added"], &out["updated"]), (&json!(3), &json!(1)));
    let d = data(&app);
    assert_eq!(d.history(kim).iter().map(|c| (c.date.as_str(), c.kind.name(), c.shares)).collect::<Vec<_>>(), [("2024-03-02", "join", 5), ("2026-12-01", "add", 3)]);
    let no = |name: &str| d.members.values().filter(|m| m.name == name).map(|m| m.no.clone()).collect::<Vec<_>>();
    assert_eq!((no("이준호"), no("새나리"), no("도담")), (vec!["2".to_string(), "10".into()], vec!["11".into()], vec!["9".into()]));
    // The same file again changes nothing.
    let p = read(&app, "members", text);
    assert_eq!((&row(&p, 2)["status"], &row(&p, 2)["on"]), (&json!("unchanged"), &json!(false)));
}

#[test]
fn a_refund_goes_to_the_only_one_of_the_name() {
    let (app, who, _) = two_days();
    let p = read(&app, "refunds", "날짜\t이름\t금액\n2026-11-30\t최민재\t30,000\n2026-12-01\t이준호\t10,000\n2026-12-02\t모르는이\t10,000\n");
    assert_eq!((&row(&p, 2)["status"], &row(&p, 2)["on"]), (&json!("same"), &json!(false)));
    assert_eq!((&row(&p, 3)["status"], row(&p, 3)["choices"].as_array().unwrap().len()), (&json!("who"), 2));
    assert_eq!(row(&p, 4)["status"], "who");
    let mut rows = p["rows"].clone();
    rows[0]["pick"] = json!(who[1]);
    rows[1]["on"] = json!(false);
    let rows = call(&app, "import.check", json!({ "what": "refunds", "rows": rows, "change_date": "" }))["rows"].clone();
    assert_eq!(rows[0]["member"]["id"], who[1]);
    assert_eq!(save(&app, "refunds", &rows)["n"], 1);
}

#[test]
fn money_that_came_in_is_never_a_refund() {
    let (app, who, _) = two_days();
    for (out, came) in [("출금액", "입금액"), ("찾으신금액", "맡기신금액")] {
        let text = format!(
            "거래일시\t적요\t기재내용\t{out}\t{came}\t거래후잔액\t취급점\n2026-06-02 10:00\t타행이체\t김하늘\t0\t35,000\t135,000\t본점\n\
             2026-06-03 10:00\t타행이체\t박서연\t\t50,000\t185,000\t본점\n2026-06-04 10:00\t반환\t최민재\t20,000\t0\t165,000\t본점\n"
        );
        // The model may answer whatever it likes.
        answers(&app, json!({ "map": [{ "field": "paid", "column": 4 }] }));
        let p = read(&app, "refunds", &text);
        assert_eq!((&p["mapped_by"], &p["map"]["paid"], &p["map"]["name"], &p["map"]["note"]), (&json!("names"), &json!(3), &json!(2), &json!(1)), "{out}");
        assert_eq!((&p["skipped"], p["rows"].as_array().unwrap().len()), (&json!({ "in": 2, "out": 0, "blank": 0 }), 1));
        assert_eq!((&row(&p, 4)["member"]["id"], &row(&p, 4)["cells"]["paid"]), (&json!(who[4]), &json!("20,000")));
        assert!(p["columns"].as_array().unwrap().iter().all(|c| c["n"] != 4));
        let chosen = app.call("import.map", &json!({ "what": "refunds", "table": p["table"], "map": { "date": 0, "name": 2, "paid": 4 }, "change_date": "" }));
        assert!(chosen.is_err() || chosen.unwrap()["rows"] == json!([]));
    }
}

#[test]
fn a_column_with_both_signs_gives_what_went_out() {
    let (app, _, _) = two_days();
    let p = read(&app, "refunds", "거래일시\t기재내용\t거래금액\n2026-06-02\t김하늘\t35,000\n2026-06-04\t최민재\t-20,000\n");
    assert_eq!((&p["skipped"]["in"], p["rows"].as_array().unwrap().len(), &row(&p, 3)["cells"]["paid"]), (&json!(1), 1, &json!("20,000")));
    let p = read(&app, "refunds", "날짜\t이름\t금액\n2026-06-04\t최민재\t20,000\n");
    assert_eq!((&p["skipped"]["in"], p["rows"].as_array().unwrap().len()), (&json!(0), 1));
}

#[test]
fn one_by_hand_that_is_there_already_is_asked_about() {
    let (app, who, _) = two_days();
    let mut d = json!({ "date": "2025-01-15", "time": "", "name": "이 준호", "amount": 50_000, "memo": "" });
    let told = fails(&app, "deposits.save", d.clone());
    assert!(told.starts_with("error.same_deposit {") && told.contains("2025-01-15") && told.contains("50,000"), "{told}");
    assert_eq!(data(&app).deposits.len(), 7);
    d["again"] = json!(true);
    call(&app, "deposits.save", d.clone());
    d["again"] = json!(false);
    // Another time of the day is another deposit, an edit is none.
    for (time, name) in [("09:30", "새봄"), ("11:00", "새봄")] {
        call(&app, "deposits.save", json!({ "date": "2026-07-01", "time": time, "name": name, "amount": 10_000, "memo": "" }));
    }
    assert!(fails(&app, "deposits.save", json!({ "date": "2026-07-01", "time": "09:30:12", "name": "새봄", "amount": 10_000, "memo": "" })).starts_with("error.same_deposit"));

    let r = json!({ "member_id": who[4], "date": "2026-11-30", "paid": 30_000, "closed": 30_000, "note": "" });
    assert!(fails(&app, "refunds.save", r.clone()).starts_with("error.same_refund"));
    let mut again = r;
    again["again"] = json!(true);
    call(&app, "refunds.save", again);
    refund(&app, who[1], "2026-06-01", 10_000, 10_000);
    let mut less = json!({ "member_id": who[1], "kind": "reduce", "date": "2026-06-01", "shares": 1, "refund": { "date": "2026-06-01", "paid": 10_000, "closed": 10_000 } });
    let told = fails(&app, "changes.save", less.clone());
    assert!(told.starts_with("error.same_refund") && told.contains("이준호 (2번)"), "{told}");
    less["again"] = json!(true);
    call(&app, "changes.save", less);
}

#[test]
fn a_row_that_was_added_meanwhile_stops_the_save() {
    let app = app();
    setup(&app, "social");
    let p = read(&app, "deposits", "날짜\t입금자\t입금액\n2026-03-02\t강이든\t100,000\n");
    deposit(&app, "2026-03-02", "강이든", 100_000);
    assert_eq!(fails(&app, "import.save", json!({ "what": "deposits", "rows": p["rows"], "change_date": "" })), "error.import_changed");
    let mut rows = call(&app, "import.check", json!({ "what": "deposits", "rows": p["rows"], "change_date": "" }))["rows"].clone();
    assert_eq!((&rows[0]["status"], &rows[0]["on"]), (&json!("same"), &json!(false)));
    // The person may still say it is another one.
    rows[0]["on"] = json!(true);
    assert_eq!(save(&app, "deposits", &rows)["n"], 1);
}

#[test]
fn files_of_other_encodings_and_workbooks() {
    let app = app();
    setup(&app, "social");
    let file = |name: &str, data: &[u8]| app.call("import.read", &json!({ "what": "deposits", "name": name, "data": base64::engine::general_purpose::STANDARD.encode(data) }));
    let csv = "거래일자,보낸분,맡기신금액\r\n2026-03-02,\"강이든, 새나리\",\"100,000\"\r\n";
    let (cp949, _, _) = encoding_rs::EUC_KR.encode(csv);
    let mut bom = vec![0xef, 0xbb, 0xbf];
    bom.extend(csv.as_bytes());
    for data in [&cp949[..], &bom, csv.as_bytes()] {
        let p = file("a.csv", data).unwrap();
        assert_eq!((&p["rows"][0]["cells"]["payer"], &p["rows"][0]["cells"]["in"]), (&json!("강이든, 새나리"), &json!("100,000")));
    }
    let mut book = rust_xlsxwriter::Workbook::new();
    let ws = book.add_worksheet();
    let day = rust_xlsxwriter::Format::new().set_num_format("yyyy-mm-dd hh:mm");
    for (c, t) in ["거래일시", "내용", "입금"].iter().enumerate() {
        ws.write_string(3, c as u16, *t).unwrap();
    }
    ws.write_number_with_format(4, 0, 46083.5, &day).unwrap();
    ws.write_string(4, 1, "강이든").unwrap().write_number(4, 2, 100_000).unwrap();
    ws.write_number(5, 0, 46084).unwrap().write_string(5, 1, "새나리").unwrap().write_number(5, 2, 1.5).unwrap();
    // One stray cell at the end of the sheet.
    ws.write_string(1_000_000, 3, "끝").unwrap();
    let p = file("a.xlsx", &book.save_to_buffer().unwrap()).unwrap();
    assert_eq!(row(&p, 5)["cells"], json!({ "date": "2026-03-02", "time": "12:00:00", "payer": "강이든", "in": "100,000", "memo": "" }));
    assert_eq!((&row(&p, 6)["cells"]["date"], &row(&p, 6)["bad"]), (&json!("2026-03-03"), &json!({ "in": "bad.amount" })));
    assert_eq!(file("a.xls", &[0xd0, 0xcf, 0x11, 0xe0, 0, 0]).unwrap_err().1, "error.file_kind");
    assert_eq!(file("a.csv", &vec![b'a'; parse::FILE_TOP + 1]).unwrap_err().1, "error.too_big");
    let many = format!("날짜,입금자,입금액\n{}", "2026-03-02,가,1\n".repeat(5001));
    assert_eq!(file("a.csv", many.as_bytes()).unwrap_err().1, "error.too_many");
    // Only a file the app put into the plugin's own folder.
    std::fs::write(app.env().data.join("in.csv"), csv).unwrap();
    assert_eq!(call(&app, "import.read", json!({ "what": "deposits", "name": "in.csv", "path": "in.csv" }))["rows"][0]["cells"]["in"], "100,000");
    assert_eq!(fails(&app, "import.read", json!({ "what": "deposits", "name": "x", "path": "/etc/hosts" })), "error.file_kind");
    assert_eq!(fails(&app, "import.read", json!({ "what": "deposits", "name": "x", "path": "../../../../../../etc/hosts" })), "error.file_kind");
}

#[test]
fn an_unsure_day_is_told_until_it_is_corrected() {
    let app = app_on("en", TODAY);
    setup(&app, "social");
    let p = read(&app, "deposits", "Date\tPayer\tDeposit\n05/10/2026\tAna\t100\n".replace("Date\tPayer\tDeposit", "날짜\t입금자\t입금액").as_str());
    assert_eq!((&p["rows"][0]["cells"]["date"], &p["rows"][0]["warn"]), (&json!("2026-05-10"), &json!(["date_order"])));
    let same = call(&app, "import.check", json!({ "what": "deposits", "rows": p["rows"], "change_date": "" }));
    assert_eq!(same["rows"][0]["warn"], json!(["date_order"]));
    let mut rows = p["rows"].clone();
    rows[0]["cells"]["date"] = json!("2026-10-05");
    assert_eq!(call(&app, "import.check", json!({ "what": "deposits", "rows": rows, "change_date": "" }))["rows"][0]["warn"], json!([]));
}

// ---------- the model ----------
#[test]
fn a_note_is_read_by_the_model_and_checked() {
    let app = app();
    setup(&app, "social");
    let note = "5월 10일 강이든 10만원 보냄\n새나리님도 1만 5천원";
    answers(&app, json!({ "rows": [
        { "date": "5월 10일", "time": "", "payer": "강이든", "in": "10만원", "memo": "" },
        { "date": "5월 10일", "time": "", "payer": "새나리", "in": "15,000", "memo": "" },
        { "date": "2026-05-11", "time": "", "payer": "없는이", "in": "70,000", "memo": "" }
    ] }));
    let p = read(&app, "deposits", note);
    assert_eq!((&p["by"], &p["columns"]), (&json!("model"), &json!([])));
    let all: Vec<(&str, &str, bool)> = p["rows"].as_array().unwrap().iter().map(|r| (r["cells"]["date"].as_str().unwrap(), r["cells"]["in"].as_str().unwrap(), r["warn"] == json!(["not_written"]))).collect();
    assert_eq!(all, [("2026-05-10", "100,000", false), ("2026-05-10", "15,000", false), ("2026-05-11", "70,000", true)]);
}

#[test]
fn a_note_is_read_by_rules_when_the_model_does_not_answer() {
    let app = app();
    setup(&app, "social");
    let p = read(&app, "deposits", "5월 10일 강이든 10만원\n2026-05-11 14:30 새나리 35,000원\n안녕하세요");
    assert_eq!(p["by"], "rules");
    let cells = |n: usize| p["rows"].as_array().unwrap().iter().find(|r| r["line"] == n).unwrap()["cells"].clone();
    assert_eq!(cells(1), json!({ "date": "2026-05-10", "time": "", "payer": "강이든", "in": "100,000", "memo": "" }));
    assert_eq!(cells(2), json!({ "date": "2026-05-11", "time": "14:30", "payer": "새나리", "in": "35,000", "memo": "" }));
    assert_eq!(cells(3)["in"], "");
    let p = read(&app, "members", "강이든 2026-03-02 10좌");
    assert_eq!((&p["rows"][0]["cells"]["name"], &p["rows"][0]["cells"]["shares"], &p["rows"][0]["cells"]["joined"]), (&json!("강이든"), &json!("10"), &json!("2026-03-02")));
    assert_eq!(fails(&app, "import.read", json!({ "what": "deposits", "text": "가".repeat(8001) })), "error.too_long");
}

#[test]
fn suggestions_that_do_not_hold_are_dropped() {
    let (app, who, money) = two_days();
    let part = |member: Value, amount: i64| json!({ "kind": "share", "member_id": member, "amount": amount, "note": "" });
    answers(&app, json!({ "suggestions": [
        { "id": money[4], "parts": [part(json!(who[3]), 50_000)], "why": "배우자 이름이에요 ".repeat(30) },
        { "id": money[5], "parts": [part(json!(who[0]), 50_000), part(json!(who[3]), 40_000)], "why": "합이 달라요" },
        { "id": money[6], "parts": [part(json!(999), 35_000)], "why": "없는 조합원" },
        { "id": money[2], "parts": [part(json!(who[1]), 60_000), part(json!(who[2]), -10_000)], "why": "음수" },
        { "id": 12345, "parts": [part(json!(who[1]), 1)], "why": "없는 입금" }
    ] }));
    assert_eq!(call(&app, "deposits.ask", json!({ "ids": [] })), json!({ "by": "model", "n": 1 }));
    let hint = dep(&app, money[4])["hint"].clone();
    assert_eq!((&hint["parts"][0]["member"]["id"], hint["why"].as_str().unwrap().chars().count() <= 240), (&json!(who[3]), true));
    assert!([2, 5, 6].iter().all(|i| dep(&app, money[*i])["hint"].is_null()));
    // It does not count until a person links it, and goes when the member changes.
    assert_eq!(dep(&app, money[4])["state"], "held");
    change(&app, who[3], "add", TODAY, 1).unwrap();
    assert!(dep(&app, money[4])["hint"].is_null());
    *lock(&app.host.stand_in) = None;
    assert_eq!(call(&app, "deposits.ask", json!({ "ids": [] })), json!({ "by": "failed", "n": 0 }));
}

#[test]
fn what_a_person_settled_meanwhile_gets_no_suggestion() {
    let (app, who, money) = two_days();
    let (a, m, d) = (app.clone(), who[3], money[4]);
    let first = AtomicBool::new(true);
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        if first.swap(false, Ordering::Relaxed) {
            link(&a, d, m, false);
        }
        Ok(json!({ "value": { "suggestions": [{ "id": d, "parts": [{ "kind": "share", "member_id": m, "amount": 50_000, "note": "" }], "why": "이름" }] } }))
    }));
    assert_eq!(call(&app, "deposits.ask", json!({ "ids": [] }))["n"], 0);
    assert_eq!((&dep(&app, d)["state"], &dep(&app, d)["hint"]), (&json!("ok"), &Value::Null));
}

#[test]
fn waiting_can_be_stopped() {
    let (app, _, money) = two_days();
    *lock(&app.host.stand_in) = Some(Arc::new(|_| {
        std::thread::sleep(Duration::from_secs(3));
        Err("late".into())
    }));
    let begun = Instant::now();
    let a = app.clone();
    let ask = std::thread::spawn(move || call(&a, "deposits.ask", json!({ "ids": [] })));
    std::thread::sleep(Duration::from_millis(300));
    // Nothing else waits for the model.
    call(&app, "deposits.reopen", json!({ "ids": [money[0]] }));
    call(&app, "ask.stop", json!({}));
    assert_eq!(ask.join().unwrap(), json!({ "by": "stopped", "n": 0 }));
    assert!(begun.elapsed() < Duration::from_secs(2));
}

#[test]
fn things_to_do_keep_to_what_was_sent() {
    let (app, who, money) = two_days();
    let rules = call(&app, "gaps", json!({ "at": "", "show": "gap", "left": false }))["todo"].clone();
    assert_eq!((&rules["by"], &rules["rows"][0]["next"]["key"], &rules["rows"][0]["text"]), (&json!("rules"), &json!("held"), &Value::Null));
    let say = |text: &str, member: Value, deposit: Value| json!({ "text": text, "member_id": member, "deposit_id": deposit });
    answers(&app, json!({ "rows": [
        say("박서연의 50,000원과 정우진 입금을 견줘 보세요", json!(who[3]), json!(money[4])),
        say("이준호 5만원을 확인하세요", json!(who[1]), Value::Null),
        say("박서연에게 77,000원을 받으세요", json!(who[3]), Value::Null),
        say("박서연에게 7만 7천원을 받으세요", json!(who[3]), Value::Null),
        say("모르는 사람", json!(999), Value::Null),
        say("끝난 입금", Value::Null, json!(money[0]))
    ] }));
    let todo = call(&app, "gaps.ask", json!({ "at": "" }));
    assert_eq!(todo["by"], "model");
    assert_eq!(todo["rows"].as_array().unwrap().iter().map(|r| r["member"]["id"].as_i64().unwrap()).collect::<Vec<_>>(), [who[3], who[1]]);
    assert_eq!(todo["rows"][0]["deposit_id"], money[4]);
    *lock(&app.host.stand_in) = None;
    let failed = call(&app, "gaps.ask", json!({ "at": "" }));
    assert_eq!((&failed["by"], &failed["rows"]), (&json!("failed"), &rules["rows"]));
}

#[test]
fn private_numbers_are_neither_kept_nor_sent() {
    assert_eq!(mask("주민 900101-1234567 확인"), "주민 ••• 확인");
    assert_eq!(mask("110-222-333444"), "•••");
    assert_eq!(mask("1102223334"), "•••");
    assert_eq!(mask("2026-05-10 100,000원 010-123"), "2026-05-10 100,000원 010-123");
    assert_eq!(mask_phones("010-1234-5678"), "•••5678");
    let app = app();
    setup(&app, "social");
    let sent: Arc<std::sync::Mutex<String>> = Arc::default();
    let seen = sent.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |v| {
        lock(&seen).push_str(&v.to_string());
        Err("no".into())
    }));
    let p = read(&app, "deposits", "5월 10일 강이든 10만원 900101-1234567 계좌 110222333444");
    assert!(!p.to_string().contains("1234567") && !p.to_string().contains("333444"), "{p}");
    call(&app, "deposits.save", json!({ "date": TODAY, "time": "", "name": "강이든", "amount": 10_000, "memo": "계좌 110-222-333444" }));
    call(&app, "deposits.ask", json!({ "ids": [] }));
    read(&app, "members", "누구\t언제\t몇\t전화\n강이든\t2026-01-01\t3\t010-1234-5678\n");
    let sent = lock(&sent).clone();
    assert!(sent.contains("강이든") && ["1234567", "333444", "010-1234"].iter().all(|n| !sent.contains(n)), "{sent}");
}

// ---------- the workbook ----------
#[test]
fn the_workbook_keeps_text_as_text() {
    use calamine::{Data as Cell, Reader};
    let (app, _, _) = two_days();
    member(&app, "=1+1", "2026-01-01", 1);
    std::fs::create_dir_all(app.env().data.join("exports")).unwrap();
    let old = app.env().data.join("exports/old.xlsx");
    let file = std::fs::File::create(&old).unwrap();
    file.set_modified(std::time::SystemTime::now() - Duration::from_secs(7200)).unwrap();
    let out = call(&app, "export", json!({ "at": "", "from": "" }));
    assert_eq!((&out["name"], &out["file"]), (&json!("출자금_2026-12-31.xlsx"), &json!("exports/출자금_2026-12-31.xlsx")));
    assert!(!old.exists());
    let mut book: calamine::Xlsx<_> = calamine::open_workbook(app.env().data.join(out["file"].as_str().unwrap())).unwrap();
    assert_eq!(book.sheet_names(), ["명부", "증감표", "미확인 입금", "차이"]);
    let sheet = book.worksheet_range("명부").unwrap();
    let last = sheet.rows().next_back().unwrap().to_vec();
    assert_eq!((&last[5], &last[6]), (&Cell::Float(41.0), &Cell::Float(410_000.0)));
    assert!(sheet.rows().any(|r| r[1] == Cell::String("=1+1".into())));
    assert!(book.worksheet_formula("명부").unwrap().is_empty());
    let moves = book.worksheet_range("증감표").unwrap();
    assert_eq!(moves.rows().next_back().unwrap()[3..7], [43.0, 1.0, 3.0, 41.0].map(Cell::Float));
    assert_eq!(book.worksheet_range("미확인 입금").unwrap().rows().count(), 2 + 4 + 1);
}

// ---------- tools ----------
fn tool(app: &App, name: &str, args: Value) -> Result<Value, String> {
    tools::call(app, name, &args, None, false).map_err(|e| e.1)
}

/// `kind` is what the tool changes: `member` is `coop_shares_edit_member`.
fn edit(app: &App, kind: &str, args: Value) -> Result<Value, String> {
    tool(app, &named(kind), args)
}

#[test]
fn what_an_assistant_did_not_mean_empties_nothing() {
    let app = App::test("en");
    setup(&app, "social");
    let add = |kind: &str, args: Value| edit(&app, kind, args).unwrap();
    add("member", json!({ "action": "add", "members": [{ "name": "Kim", "joined": "2026-01-05", "shares": 3, "phone": "010-0000-1234", "note": "pays late", "aliases": ["Kim Shop"], "due": "2026-12-01" }] }));
    let kept = || {
        let m = &call(&app, "members.list", json!({}))["rows"][0];
        assert_eq!(m["phone4"], "1234");
        json!([m["phone4"], m["note"], m["aliases"], m["due"]])
    };
    let before = kept();
    add("member", json!({ "action": "update", "member": "Kim", "set": { "joined": "2026-01-06", "no": null, "phone": null, "note": null, "aliases": null, "due": null } }));
    assert_eq!(kept(), before);
    // Whoever meant to clear it with null hears that it stayed, and how to.
    let said = |set: Value| edit(&app, "member", json!({ "action": "update", "member": "Kim", "set": set })).unwrap()["summary"].clone();
    assert_eq!(said(json!({ "no": "1", "due": null, "note": null })), "Kim was corrected. Left as they were, because null changes nothing: `due`, `note`. An empty text or list clears a field.");
    assert_eq!(said(json!({ "no": "1" })), "Kim was corrected.");
    for (field, value, says) in [("phone", json!(5678), "`phone` must be text, not 5678"), ("note", json!({ "a": 1 }), "`note` must be text"), ("aliases", json!("Kim Mart"), "`aliases` must be a list")] {
        assert!(edit(&app, "member", json!({ "action": "update", "member": "Kim", "set": { field: value } })).unwrap_err().contains(says), "{field}");
    }
    assert_eq!(kept(), before);
    assert!(edit(&app, "member", json!({ "action": "update", "member": "Kim", "set": { "note": null } })).unwrap_err().contains("`set` is empty. An empty text or list clears a field, null does not."));
    add("member", json!({ "action": "update", "member": "Kim", "set": { "note": "", "aliases": [] } }));
    assert_eq!((&kept()[1], &kept()[2]), (&json!(""), &json!([])));
    // A new row says so too, in place of losing it.
    assert!(edit(&app, "member", json!({ "action": "add", "members": [{ "name": "Lee", "joined": "2026-01-05", "shares": 1, "phone": 1234 }] })).unwrap_err().contains("`phone` must be text"));
    add("fee", json!({ "action": "add", "fees": [{ "date": "2026-02-01", "member": "Kim", "kind": "annual", "amount": 5000, "note": "for 2026" }] }));
    let fees = || tool(&app, "coop_shares_fees", json!({})).unwrap()["result"].clone();
    let id = fees()["rows"][0]["id"].clone();
    add("fee", json!({ "action": "update", "id": id, "set": { "amount": 6000, "note": null, "member": null } }));
    assert_eq!((&fees()["rows"][0]["amount"], &fees()["rows"][0]["note"]), (&json!(6000), &json!("for 2026")));
}

fn named(kind: &str) -> String {
    if ["setup", "sample"].contains(&kind) { format!("coop_shares_{kind}") } else { format!("coop_shares_edit_{kind}") }
}

/// Shows the card and allows it.
fn approve(app: &App, kind: &str, args: Value) -> (Value, Result<Value, String>) {
    let card = tools::card(app, &named(kind), &args, "ko").unwrap();
    let out = tools::call(app, &named(kind), &args, Some(&card["stamp"]), false).map_err(|e| e.1);
    (card, out)
}

#[test]
fn an_assistant_needs_a_card_for_what_a_person_decides() {
    let app = app();
    assert!(edit(&app, "deposit", json!({ "action": "add", "deposits": [{ "date": TODAY, "payer": "가", "amount": 1 }] })).unwrap_err().contains("setup"));
    let first = json!({ "action": "save", "kind": "social", "share_price": 10_000, "currency": "KRW" });
    assert!(edit(&app, "setup", first.clone()).unwrap_err().contains("card"));
    let (card, out) = approve(&app, "setup", first);
    assert_eq!(card["rows"][1], json!({ "label": "1좌 금액", "value": "10,000원" }));
    out.unwrap();
    let out = edit(&app, "member", json!({ "action": "add", "members": [{ "name": "강이든", "joined": "2026-01-02", "shares": 5 }, { "name": "새나리", "joined": "2026-01-02", "shares": 5, "due": "2027-01-01" }] })).unwrap();
    assert_eq!(out["result"]["ids"], json!([1, 2]));
    let add = json!({ "action": "add", "deposits": [{ "date": "2026-01-02", "payer": "강이든", "amount": 50_000 }, { "date": "2026-01-03", "payer": "모르는이", "amount": 50_000 }] });
    let out = edit(&app, "deposit", add.clone()).unwrap();
    assert_eq!((&out["result"]["held"][0]["reasons"], &out["result"]["skipped_rows"]), (&json!(["unknown"]), &json!([])));
    assert!(edit(&app, "deposit", add).unwrap_err().contains("there already"));
    let id = out["result"]["ids"][1].clone();
    let link = json!({ "action": "link", "links": [{ "id": id, "parts": [{ "kind": "share", "member": "새나리", "amount": 50_000 }] }] });
    let card = tools::card(&app, "coop_shares_edit_deposit", &link, "ko").unwrap();
    assert_eq!(card["rows"][1]["value"], "2026-01-03 모르는이 50,000원 → 출자금 새나리 50,000원");
    // The deposit changed after the card was shown.
    let d = dep(&app, id.as_i64().unwrap());
    call(&app, "deposits.save", json!({ "id": id, "ver": d["ver"], "date": "2026-01-04", "time": "", "name": "모르는이", "amount": 50_000, "memo": "" }));
    let stale = tools::call(&app, "coop_shares_edit_deposit", &link, Some(&card["stamp"]), false).unwrap_err().1;
    assert!(stale.contains("new card") && dep(&app, id.as_i64().unwrap())["state"] == "held");
    approve(&app, "deposit", link).1.unwrap();
    assert_eq!(dep(&app, id.as_i64().unwrap())["state"], "ok");
    let log = call(&app, "log", json!({ "member_id": 2, "from": "", "to": "", "before": null }));
    assert_eq!((&log["rows"][0]["who"], &log["rows"][0]["act"]), (&json!("assistant"), &json!("deposit_link")));
    let (card, out) = approve(&app, "member", json!({ "action": "delete", "who": ["새나리"] }));
    assert_eq!(card["rows"][2]["value"], "보류로 돌아가는 입금 1건, 함께 지워지는 환급과 조합비 0건");
    out.unwrap();
    assert_eq!(call(&app, "state", json!({}))["counts"]["held"], 1);
    proves(&app);
}

#[test]
fn an_assistant_does_not_choose_between_two_of_a_name() {
    let (app, who, money) = two_days();
    let said = edit(&app, "change", json!({ "action": "increase", "member": "이준호", "date": TODAY, "shares": 1 })).unwrap_err();
    assert!(said.contains(&format!("id:{}", who[1])) && said.contains(&format!("id:{}", who[2])), "{said}");
    edit(&app, "change", json!({ "action": "increase", "member": format!("id:{}", who[2]), "date": TODAY, "shares": 1 })).unwrap();
    assert_eq!(get(&app, who[2], "")["shares"], 6);
    assert!(edit(&app, "member", json!({ "action": "add", "members": [{ "name": "김하늘", "joined": "2026-01-02", "shares": 5 }] })).unwrap_err().contains("new: true"));
    edit(&app, "deposit", json!({ "action": "update", "id": money[4], "set": { "payer": "박서연" } })).unwrap();
    assert_eq!(dep(&app, money[4])["parts"][0]["member"]["id"], who[3]);
    edit(&app, "member", json!({ "action": "update", "member": "박서연", "set": { "note": "메모" } })).unwrap();
    edit(&app, "member", json!({ "action": "leave", "member": "김하늘", "date": TODAY, "refund": { "date": TODAY, "paid": 100_000 } })).unwrap();
    assert_eq!(get(&app, who[0], "")["state"], "ok");
    edit(&app, "refund", json!({ "action": "add", "refunds": [{ "date": TODAY, "member": "박서연", "paid": 10_000 }] })).unwrap();
    edit(&app, "fee", json!({ "action": "add", "fees": [{ "date": TODAY, "member": "박서연", "kind": "annual", "amount": 10_000 }] })).unwrap();
    edit(&app, "deposit", json!({ "action": "hold", "ids": [money[0]] })).unwrap();
    approve(&app, "deposit", json!({ "action": "delete", "ids": [money[0], money[1]] })).1.unwrap();
    proves(&app);
}

#[test]
fn an_assistant_reads_the_same_figures() {
    let (app, who, _) = two_days();
    let v = tool(&app, "coop_shares_overview", json!({})).unwrap()["result"].clone();
    assert_eq!((&v["members"], &v["check"]["held"]["n"], &v["gaps"]["gap"]), (&json!(4), &json!(4), &json!(3)));
    let find = |kind: &str, args: Value| tool(&app, &format!("coop_shares_{kind}"), args).unwrap()["result"].clone();
    assert_eq!(find("members", json!({ "q": "이준호" }))["count"], 2);
    assert_eq!(find("deposits", json!({ "state": "held", "member": format!("id:{}", who[3]) }))["count"], 2);
    assert_eq!(find("changes", json!({ "member": "최민재" }))["count"], 2);
    assert_eq!(find("refunds", json!({  }))["rows"][0]["paid"], 30_000);
    assert_eq!(find("log", json!({  }))["rows"].as_array().unwrap().len(), find("log", json!({  }))["rows"].as_array().unwrap().len());
    for what in ["members", "gaps", "moves", "held"] {
        let out = tool(&app, "coop_shares_report", json!({ "what": what, "file": what == "held" })).unwrap();
        assert_eq!(out.get("files").is_some(), what == "held");
    }
}

#[test]
fn amounts_for_an_assistant_are_in_the_main_unit() {
    let app = app_on("en", TODAY);
    approve(&app, "setup", json!({ "action": "save", "kind": "social", "share_price": 12.5, "currency": "USD" })).1.unwrap();
    edit(&app, "member", json!({ "action": "add", "members": [{ "name": "Ana Lee", "joined": "2026-01-02", "shares": 2 }] })).unwrap();
    edit(&app, "deposit", json!({ "action": "add", "deposits": [{ "date": "2026-01-02", "payer": "Ana Lee", "amount": 25 }] })).unwrap();
    assert_eq!(data(&app).deposits[&1].amount, 2_500);
    let v = tool(&app, "coop_shares_overview", json!({})).unwrap()["result"].clone();
    assert_eq!((&v["amount"], &v["check"]["confirmed"], &v["gaps"]["gap"]), (&json!(25.0), &json!(25.0), &json!(0.0)));
    assert!(edit(&app, "fee", json!({ "action": "add", "fees": [{ "date": TODAY, "member": "Ana Lee", "kind": "fee", "amount": 1.234 }] })).unwrap_err().contains("decimals"));
}

#[test]
fn outside_the_app_nothing_that_needs_a_card() {
    let (app, _, money) = two_days();
    let server = Server(app.clone());
    let asking: Vec<(String, Value)> = tools::list(false).into_iter().filter(|t| t.get("ask").is_some()).map(|t| (t["name"].as_str().unwrap().into(), t["ask"].clone())).collect();
    assert_eq!(asking.iter().map(|(name, ask)| (name.trim_start_matches("coop_shares_"), strs(ask))).collect::<Vec<_>>(), [
        ("edit_member", vec!["delete"]), ("edit_change", vec!["delete"]), ("edit_deposit", vec!["link", "delete"]), ("edit_refund", vec!["delete"]), ("edit_fee", vec!["delete"]), ("setup", vec!["save"]), ("sample", vec!["clear"]),
    ]);
    for t in tools::list(true) {
        let ask = asking.iter().find(|(name, _)| t["name"] == **name).map_or(vec![], |(_, ask)| strs(ask));
        assert!(t.get("ask").is_none() && t.get("covers").is_none());
        assert!(t["inputSchema"]["properties"]["action"]["enum"].as_array().into_iter().flatten().all(|a| !ask.contains(&a.as_str().unwrap())), "{t}");
    }
    assert!(!tools::list(true).iter().any(|t| t["name"] == "coop_shares_setup"));
    let out = server.call("coop_shares_edit_deposit", &json!({ "action": "delete", "ids": [money[0]] }));
    assert_eq!(out["isError"], true);
    assert_eq!(server.call("coop_shares_overview", &json!({}))["content"].as_array().unwrap().len(), 2);
}

/// What `check --run` looks at too, without building the plugin.
#[test]
fn every_method_and_every_table_has_its_tool() {
    let app = app();
    let c = tools::contract();
    let all = c["tools"].as_array().unwrap();
    let covered: Vec<&str> = all.iter().flat_map(|t| strs(&t["covers"])).collect();
    let left = c["left_out"].as_object().unwrap();
    for m in crate::app::METHODS {
        assert!(covered.contains(m) != left.contains_key(*m), "{m}");
    }
    assert!(covered.iter().copied().chain(left.keys().map(String::as_str)).chain(strs(&c["asks"])).all(|m| crate::app::METHODS.contains(&m)));
    assert_eq!(strs(&c["asks"]), ["changes.delete", "deposits.delete", "deposits.resolve", "fees.delete", "members.delete", "refunds.delete", "sample.clear", "setup.save"]);
    let tables = crate::db::all(&app.db().unwrap(), "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name", [], |r| r.get::<_, String>(0)).unwrap();
    assert_eq!(c["data"].as_object().unwrap().keys().cloned().collect::<Vec<_>>(), tables);
    for (table, d) in c["data"].as_object().unwrap() {
        for (kind, reads) in [("reads", true), ("changes", false)] {
            assert!(!strs(&d[kind]).is_empty() || !d["why"].as_str().unwrap().is_empty(), "{table} {kind}");
            for name in strs(&d[kind]) {
                assert!(all.iter().any(|t| t["name"] == name && t["annotations"]["readOnlyHint"] == reads), "{table} {kind} {name}");
            }
        }
    }
}

#[test]
fn each_kind_is_corrected_and_deleted_with_its_own_tool() {
    let (app, who, money) = two_days();
    let row = |kind: &str, args: Value| tool(&app, &format!("coop_shares_{kind}"), args).unwrap()["result"]["rows"][0].clone();
    let him = format!("id:{}", who[3]);
    edit(&app, "change", json!({ "action": "reduce", "member": him, "date": "2026-12-01", "shares": 2, "refund": { "date": "2026-12-02", "paid": 20_000 } })).unwrap();
    let change = row("changes", json!({ "member": him }));
    assert_eq!((&change["kind"], &change["shares"]), (&json!("reduce"), &json!(2)));
    edit(&app, "change", json!({ "action": "update", "id": change["id"], "set": { "shares": 3 } })).unwrap();
    assert_eq!(get(&app, who[3], "")["shares"], 17);
    let refund = row("refunds", json!({ "member": him }));
    edit(&app, "refund", json!({ "action": "update", "id": refund["id"], "set": { "paid": 30_000 } })).unwrap();
    assert_eq!((&row("refunds", json!({ "member": him }))["paid"], &row("refunds", json!({ "member": him }))["closed"]), (&json!(30_000), &json!(30_000)));
    edit(&app, "fee", json!({ "action": "add", "fees": [{ "date": TODAY, "member": him, "kind": "fee", "amount": 5_000 }] })).unwrap();
    let fee = row("fees", json!({ "member": him }));
    edit(&app, "fee", json!({ "action": "update", "id": fee["id"], "set": { "amount": 7_000, "kind": "annual" } })).unwrap();
    assert_eq!((&row("fees", json!({}))["amount"], &row("fees", json!({}))["kind"]), (&json!(7_000), &json!("annual")));
    // An id is looked for among the tool's own kind only, and leaves the others alone.
    let was = data(&app);
    for (kind, args) in [("refund", json!({ "action": "delete", "ids": [money[6]] })), ("fee", json!({ "action": "delete", "ids": [money[6]] })), ("change", json!({ "action": "delete", "ids": [999] }))] {
        assert!(tools::card(&app, &named(kind), &args, "ko").unwrap_err().1.contains("Nothing was deleted"), "{kind}");
    }
    for (kind, args, why) in [
        ("fee", json!({ "action": "update", "id": fee["id"], "set": { "paid": 1 } }), "has no `paid`"),
        ("fee", json!({ "action": "update", "id": fee["id"], "set": { "kind": "gift" } }), "must be one of: fee, annual"),
        ("refund", json!({ "action": "add", "refunds": [], "record": "fee" }), "takes no `record`"),
        ("deposit", json!({ "action": "update", "id": money[0] }), "needs `set`"),
        ("change", json!({ "action": "leave" }), "must be one of: increase, reduce, update, delete"),
        ("member", json!({ "action": "update", "member": him, "set": { "shares": 1 } }), "coop_shares_edit_change"),
    ] {
        let said = edit(&app, kind, args).unwrap_err();
        assert!(said.contains(why), "{kind}: {said}");
    }
    let left = row("changes", json!({ "member": format!("id:{}", who[4]) }));
    assert!(edit(&app, "change", json!({ "action": "update", "id": left["id"], "set": { "shares": 1 } })).unwrap_err().contains("all shares"));
    assert!(tool(&app, "coop_shares_edit", json!({ "action": "leave" })).unwrap_err().contains("unknown tool"));
    let now = data(&app);
    assert_eq!((now.members.len(), now.changes.len(), now.deposits.len(), now.refunds.len(), now.fees.len()), (was.members.len(), was.changes.len(), was.deposits.len(), was.refunds.len(), was.fees.len()));
    for (kind, id) in [("change", &change["id"]), ("refund", &refund["id"]), ("fee", &fee["id"])] {
        approve(&app, kind, json!({ "action": "delete", "ids": [id] })).1.unwrap();
    }
    assert_eq!((get(&app, who[3], "")["shares"].clone(), data(&app).fees.len()), (json!(20), 0));
    edit(&app, "member", json!({ "action": "rejoin", "member": "최민재", "date": TODAY, "shares": 2 })).unwrap();
    assert_eq!(get(&app, who[4], "")["shares"], 2);
    proves(&app);
}

#[test]
fn an_assistant_reads_what_the_screens_show() {
    let (app, who, _) = two_days();
    let read = |kind: &str, args: Value| tool(&app, &format!("coop_shares_{kind}"), args).unwrap()["result"].clone();
    let home = call(&app, "home", json!({ "from": "2026-01-01", "to": TODAY, "by": "year" }));
    let v = read("overview", json!({ "from": "2026-01-01", "by": "year" }));
    assert_eq!((&v["period"]["shares_down"], &v["period"]["amount_down"], &v["over_time"]["joins"]), (&home["shares_down"], &home["amount_down"], &home["joins"]));
    let list = call(&app, "members.list", json!({ "status": "in", "joined_from": "2025-01-01", "joined_to": "2025-12-31" }));
    let v = read("members", json!({ "status": "in", "joined_from": "2025-01-01", "joined_to": "2025-12-31" }));
    assert_eq!((&v["count"], &v["total"]), (&json!(3), &list["total"]));
    let one = read("members", json!({ "member": format!("id:{}", who[3]) }));
    assert_eq!((&one["percent_of_all_shares"], &one["stake"]), (&json!(50), &json!(0)));
    assert_eq!(read("deposits", json!({}))["total"], json!({ "amount": 515_000 }));
    assert_eq!(read("refunds", json!({}))["total"], json!({ "paid": 30_000, "closed": 30_000 }));
}

// ---------- the rest ----------
#[test]
fn a_large_cooperative_answers_at_once() {
    let app = app();
    setup(&app, "social");
    let name = |i: usize| ["가", "나", "다", "라", "마", "바", "사", "아", "자", "차"].iter().cycle().skip(i % 10).step_by(1 + i / 100 % 9).take(2).copied().collect::<String>() + &format!("{}", char::from_u32(0xac00 + i as u32 * 7).unwrap());
    let people: String = (0..1000).map(|i| format!("{}\t2025-{:02}-{:02}\t{}\n", name(i), i % 12 + 1, i % 28 + 1, i % 20 + 1)).collect();
    let p = read(&app, "members", &format!("이름\t가입일\t좌수\n{people}"));
    save(&app, "members", &p["rows"]);
    let money: String = (0..5000).map(|i| format!("2026-{:02}-{:02}\t{}\t{}\n", i % 12 + 1, i % 28 + 1, if i % 3 == 0 { format!("모름{i}") } else { name(i % 1000) }, (i % 9 + 1) * 5_000)).collect();
    let p = read(&app, "deposits", &format!("날짜\t입금자\t입금액\n{money}"));
    save(&app, "deposits", &p["rows"]);
    assert_eq!((data(&app).members.len(), data(&app).deposits.len()), (1000, 5000));
    let top = Duration::from_millis(if cfg!(debug_assertions) { 3000 } else { 300 });
    for (method, args) in [("state", json!({})), ("home", json!({ "from": "", "to": "", "by": "month" })), ("deposits.list", json!({ "state": "held", "q": "", "reason": "", "limit": 100 })), ("gaps", json!({ "at": "", "show": "gap", "left": false })), ("members.list", json!({ "status": "all" }))] {
        // A busy machine can slow one run down, slow code slows them all.
        let took = |_| {
            let begun = Instant::now();
            call(&app, method, args.clone());
            begun.elapsed()
        };
        let runs: Vec<Duration> = (0..5).map(took).collect();
        assert!(runs.iter().min() < Some(&top), "{method}: {runs:?}");
    }
}

#[test]
fn every_text_the_server_writes_is_there_in_every_language() {
    let texts = App::test("en").env().texts;
    let mut keys: Vec<String> = vec![];
    for file in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("src")).unwrap().flatten().filter(|f| f.file_name() != "tests.rs") {
        let source = std::fs::read_to_string(file.path()).unwrap();
        for piece in source.split('"').skip(1) {
            let key = piece.split(' ').next().unwrap_or("");
            let known = ["error.", "bad.", "card.", "sheet.", "sample.", "field.", "members.", "gaps.", "moves."].iter().any(|p| key.starts_with(p) && key.len() > p.len());
            if known && key.chars().all(|c| c.is_ascii_lowercase() || c == '.' || c == '_') && !crate::app::METHODS.contains(&key) {
                keys.push(key.into());
            }
        }
    }
    let of = |prefix: &str, all: &[&str]| all.iter().map(|k| format!("{prefix}.{k}")).collect::<Vec<_>>();
    keys.extend(of("reason", &["same_name", "combined", "unknown", "uneven", "after_leave", "returned"]));
    keys.extend(of("state", &["ok", "pending", "over", "paying", "less", "more"]));
    keys.extend(of("split", &["share", "fee", "annual", "other"]));
    keys.extend(of("change", &["join", "add", "reduce", "leave"]));
    keys.extend(of("kind", &["ordinary", "social"]));
    keys.extend(of("cols", &["name", "joined", "shares", "no", "left", "phone", "aliases", "note", "date", "time", "payer", "in", "memo", "out", "paid", "total"]));
    assert!(keys.len() > 60);
    for lang in LANGS {
        let missing: Vec<&String> = keys.iter().filter(|k| texts.t(lang, k, &[]) == **k).collect();
        assert!(missing.is_empty(), "{lang}: {missing:?}");
        assert_eq!(texts.t(lang, "sample.names", &[]).split('|').count(), 12, "{lang}");
    }
}

#[test]
fn reads_what_either_app_passes() {
    let read = |key: &str| (key == "TTING_OS_PLUGIN_DB").then(|| "x".to_string());
    assert_eq!(find_app_env("PLUGIN_DB", read), Some("x".into()));
}
