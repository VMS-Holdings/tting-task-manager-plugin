use crate::app::This;
use crate::read;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use plugin_kit::App;
use plugin_kit::serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn app() -> Arc<App> {
    App::test(This::default(), env!("CARGO_MANIFEST_DIR"), "ko")
}

#[track_caller]
fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method} {args}: {e:?}"))
}

#[track_caller]
fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).expect_err(method).1
}

#[track_caller]
fn state(app: &App) -> Value {
    call(app, "state", json!({}))
}

fn keys(s: &Value) -> Vec<&str> {
    s["issues"].as_array().unwrap().iter().map(|i| i["key"].as_str().unwrap()).collect()
}

#[track_caller]
fn issue<'a>(s: &'a Value, kind: &str) -> &'a Value {
    s["issues"].as_array().unwrap().iter().find(|i| i["kind"] == kind).unwrap_or_else(|| panic!("no {kind} in {}", s["issues"]))
}

fn cell<'a>(s: &'a Value, group: &str) -> &'a Value {
    s["strip"].as_array().unwrap().iter().find(|c| c["group"] == group).unwrap()
}

#[track_caller]
fn figure(app: &App, id: &str) -> Value {
    let all = call(app, "figures", json!({}));
    all["figures"].as_array().unwrap().iter().find(|f| f["id"] == id).unwrap_or_else(|| panic!("no {id}"))["value"].clone()
}

fn rows(app: &App, table: &str) -> Vec<Value> {
    call(app, "rows", json!({ "table": table }))["rows"].as_array().unwrap().clone()
}

/// The two examples, with the first one open.
fn sample() -> Arc<App> {
    let app = app();
    call(&app, "sample.load", json!({}));
    app
}

const M: &str = "2026-12";

/// One organization of the person's own in December 2026.
fn own() -> Arc<App> {
    let app = app();
    call(&app, "save", json!({ "table": "orgs", "rows": [{ "values": { "name": "Org", "owner": "Han" } }] }));
    call(&app, "state", json!({ "month": M }));
    app
}

#[track_caller]
fn add(app: &App, table: &str, all: Value) -> Vec<i64> {
    let rows: Vec<Value> = all.as_array().unwrap().iter().map(|v| json!({ "values": v })).collect();
    call(app, "save", json!({ "table": table, "rows": rows }))["ids"].as_array().unwrap().iter().map(|n| n.as_i64().unwrap()).collect()
}

fn get(app: &App, table: &str, id: i64) -> Value {
    rows(app, table).into_iter().find(|r| r["id"] == id).unwrap_or(Value::Null)
}

#[track_caller]
fn link(app: &App, kind: &str, row: &Value, txs: &[(&Value, Option<i64>)]) -> Result<Value, String> {
    let txs: Vec<Value> = txs.iter().map(|(t, n)| if let Some(n) = n { json!({ "id": t["id"], "rev": t["rev"], "amount": n }) } else { json!({ "id": t["id"], "rev": t["rev"] }) }).collect();
    app.call("link", &json!({ "kind": kind, "row": row["id"], "row_rev": row["rev"], "txs": txs })).map_err(|e| e.1)
}

// ---------- what is declared ----------
#[test]
fn declarations_hold() {
    let app = app();
    assert_eq!(app.problems(), Vec::<String>::new());
    let mut asks: Vec<String> = app.contract()["asks"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_string()).collect();
    asks.sort();
    let mut want = ["link", "sign", "save", "import.save", "delete", "org.delete", "import.undo", "close", "reopen", "stray.add", "voucher.add", "sample.clear"];
    want.sort();
    assert_eq!(asks, want);
}

// ---------- the example ----------
#[test]
fn the_example_has_five_items_and_one_link_leaves_four() {
    let app = sample();
    let s = state(&app);
    assert_eq!(s["month"], json!(read::first_month(read::today())));
    assert_eq!(s["counts"], json!({ "open": 5, "waiting": 0, "reason": 0, "reason_amount": 0 }));
    assert_eq!(s["issues"].as_array().unwrap().iter().map(|i| i["kind"].as_str().unwrap()).collect::<Vec<_>>(), ["share", "spend", "sign", "sign", "sign"]);
    assert_eq!(s["matched"], json!({ "total": 87, "shares": 4, "spending": 0, "signs": 77, "book": 6 }));
    let shares = cell(&s, "shares");
    assert_eq!((&shares["have"], &shares["want"], &shares["diff"]), (&json!(1_150_000), &json!(1_250_000), &json!(100_000)));
    let spend = cell(&s, "spending");
    assert_eq!((&spend["diff"], &spend["paid"], &spend["shared"]), (&json!(30_000), &json!(120_000), &json!(150_000)));
    let signs = cell(&s, "signs");
    assert_eq!((&signs["signed"], &signs["needed"], &signs["percent"]), (&json!(77), &json!(80), &json!(96)));
    assert_eq!((&cell(&s, "book")["state"], &cell(&s, "book")["balance_diff"]), (&json!("fit"), &json!(0)));

    let key = issue(&s, "share")["key"].as_str().unwrap().to_string();
    let d = call(&app, "issue", json!({ "key": key }));
    assert_eq!(d["candidates"].as_array().unwrap().len(), 1);
    let c = &d["candidates"][0];
    assert_eq!((&c["same_payer"], &c["same_name"], &c["after"], &c["tx"]["payer"]), (&json!(true), &json!(false), &json!(0), &json!("정우진")));
    let args = json!({ "kind": "share", "row": d["entry"]["id"], "row_rev": d["entry"]["rev"], "txs": [{ "id": c["tx"]["id"], "rev": c["tx"]["rev"] }], "set_normal": true });
    let done = call(&app, "link", args);
    assert_eq!(done["diff"], 0);
    let s = state(&app);
    assert_eq!((&cell(&s, "shares")["have"], &cell(&s, "shares")["diff"], &s["counts"]["open"]), (&json!(1_250_000), &json!(0), &json!(4)));
    assert_eq!(call(&app, "rows", json!({ "table": "members", "filter": "pending" }))["total"], 0);

    call(&app, "undo", json!({ "token": done["undo"] }));
    let s = state(&app);
    assert_eq!((&cell(&s, "shares")["have"], &s["counts"]["open"]), (&json!(1_150_000), &json!(5)));
    assert_eq!(call(&app, "rows", json!({ "table": "members", "filter": "pending" }))["total"], 1);
}

#[test]
fn the_figures_of_the_example_and_their_rows_agree() {
    let app = sample();
    for (id, value) in [
        ("shares_in", 1_250_000),
        ("shares_fit", 1_150_000),
        ("shares_back", 0),
        ("shares_total", 20_000_000),
        ("members", 5),
        ("card_paid", 120_000),
        ("shared", 150_000),
        ("people", 30),
        ("visits", 80),
        ("minutes", 9_600),
        ("signed", 77),
        ("bank_in", 1_250_000),
        ("bank_out", 600_000),
        ("balance", 12_650_000),
    ] {
        assert_eq!(figure(&app, id), value, "{id}");
    }
    let all = call(&app, "figures", json!({}))["figures"].clone();
    for f in all.as_array().unwrap() {
        assert_eq!(call(&app, "evidence", json!({ "figure": f["id"] }))["sum"], f["value"], "{}", f["id"]);
    }
    let left: Vec<&Value> = all.as_array().unwrap().iter().filter(|f| f["id"].as_str().unwrap().starts_with("left.")).map(|f| &f["value"]).collect();
    assert_eq!(left, [420_000, 330_000]);
}

#[test]
fn the_second_example_is_clean_and_both_go_without_a_trace_in_my_data() {
    let app = own();
    add(&app, "members", json!([{ "no": "A-1", "name": "Kim" }]));
    call(&app, "sample.load", json!({}));
    assert_eq!(call(&app, "sample.load", json!({}))["added"], false);
    let s = call(&app, "state", json!({ "org": 0 }));
    assert_eq!((&s["org"], &s["issues"]), (&json!(0), &json!([])));
    let open: Vec<&Value> = s["table"].as_array().unwrap().iter().map(|o| &o["open"]).collect();
    assert_eq!(open, [0, 5, 0]);
    let w = call(&app, "widget", json!({}));
    assert_eq!(w["open"], 5);
    assert!(!w.to_string().contains("정다은"), "{w}");
    assert_eq!(call(&app, "sample.clear", json!({})), json!({ "n": 2 }));
    let s = state(&app);
    assert_eq!((s["orgs"].as_array().unwrap().len(), &s["has_sample"], &s["empty"]), (1, &json!(false), &json!(false)));
    assert_eq!(rows(&app, "members").len(), 1);
}

#[test]
fn the_first_month_and_dates_are_read_from_the_day() {
    let first = |t: &str| read::first_month(read::day(t).unwrap());
    assert_eq!([first("2027-01-05"), first("2026-12-31"), first("2026-12-20"), first("2026-12-21")], ["2026-12", "2026-12", "2026-11", "2026-12"]);
    let date = |t: &str| read::date(t, M, false).map(|(d, _)| d);
    for t in ["2026-12-05", "2026.12.5", "26/12/05", "20261205", "2026-12-05 00:30", "12/5"] {
        assert_eq!(date(t).as_deref(), Some("2026-12-05"), "{t}");
    }
    assert_eq!(date("1/3").as_deref(), Some("2027-01-03"));
    assert_eq!(date("2026-02-29"), None);
    for (t, n) in [("2시간", 120), ("1.5시간", 90), ("90분", 90), ("1:30", 90), ("09:00~11:00", 120), ("23:00~01:00", 120)] {
        assert_eq!(read::minutes(t, false), Some(n), "{t}");
    }
    for (t, n) in [("30,000원", Some(30_000)), ("(30,000)", Some(-30_000)), ("△30,000", Some(-30_000)), ("-30,000", Some(-30_000)), ("30.5", None), ("abc", None)] {
        assert_eq!(read::won(t), n, "{t}");
    }
}

// ---------- spending ----------
#[test]
fn a_corrected_share_moves_the_budget_and_keeps_the_old_value() {
    let app = sample();
    let share = |n: i64| rows(&app, "card_payments")[0]["shares"].as_array().unwrap().iter().find(|r| r["amount"] == n).cloned();
    let care = share(70_000).unwrap();
    let args = |n: Value| json!({ "table": "allocations", "rows": [{ "id": care["id"], "rev": care["rev"], "values": { "amount": n } }], "reason": "typo" });
    let done = call(&app, "save", args(json!(40_000)));
    assert_eq!(cell(&state(&app), "spending")["diff"], 0);
    assert_eq!(state(&app)["counts"]["open"], 4);
    let left = |app: &App| rows(app, "projects").iter().map(|p| p["left"].clone()).collect::<Vec<_>>();
    assert_eq!(left(&app), [420_000, 360_000]);
    let c = &share(40_000).unwrap()["corrections"][0];
    assert_eq!((c["was"].to_string().contains("70000"), &c["reason"], &c["by"]), (true, &json!("typo"), &json!("me")));

    // Somebody else changed it since it was read.
    let late = call(&app, "save", args(json!(10_000)));
    assert_eq!(late["conflict"]["now"]["amount"], 40_000);
    assert!(share(40_000).is_some());

    call(&app, "undo", json!({ "token": done["undo"] }));
    assert_eq!(left(&app), [420_000, 330_000]);
    assert_eq!(cell(&state(&app), "spending")["diff"], 30_000);
}

#[test]
fn overspending_and_cancelled_payments_stay_below_zero() {
    let app = own();
    let p = add(&app, "projects", json!([{ "name": "Care", "plan": 50_000 }, { "name": "Free" }]));
    add(&app, "card_payments", json!([
        { "code": "A", "date": "2026-12-03", "amount": 120_000, "cancelled": 20_000 },
        { "code": "B", "date": "2026-12-04", "amount": 100_000 },
        { "code": "C", "date": "2026-12-05", "amount": 30_000 },
        { "code": "D", "date": "2026-12-06", "amount": 10_000, "cancelled": 15_000 },
    ]));
    add(&app, "allocations", json!([
        { "code": "A", "project": p[0], "amount": 70_000 },
        { "code": "A", "project": p[1], "amount": 80_000 },
        { "code": "B", "project": p[1], "amount": 90_000 },
        { "code": "E", "project": "Free", "amount": 5_000 },
    ]));
    let s = state(&app);
    let of = |code: &str| s["issues"].as_array().unwrap().iter().find(|i| i["vars"]["code"] == code).map(|i| (i["vars"]["case"].as_str().unwrap().to_string(), i["vars"]["diff"].as_i64().unwrap()));
    assert_eq!(of("A"), Some(("over".into(), 50_000)));
    assert_eq!(of("B"), Some(("under".into(), -10_000)));
    assert_eq!(of("C"), Some(("none".into(), -30_000)));
    assert_eq!(of("D").unwrap().0, "negative");
    assert_eq!(of("E").unwrap().0, "no_card");
    let left = rows(&app, "projects");
    assert_eq!((&left[0]["spent"], &left[0]["left"]), (&json!(70_000), &json!(-20_000)));
    assert_eq!((&left[1]["spent"], &left[1]["left"]), (&json!(175_000), &Value::Null));
    // 100,000 + 100,000 + 30,000 - 5,000
    assert_eq!(figure(&app, "card_paid"), 225_000);
}

// ---------- shares ----------
fn shares(app: &App, pays: Value, txs: Value) -> (Vec<i64>, Vec<i64>) {
    add(app, "members", json!([{ "no": "M-01", "name": "Kim" }, { "no": "M-011", "name": "Lee" }, { "no": "M-03", "name": "Park", "payer": "Choi" }]));
    let e = add(app, "share_entries", pays);
    (e, add(app, "bank_txs", txs))
}

#[test]
fn only_what_is_certain_is_paired_by_itself() {
    let app = own();
    let (e, _) = shares(
        &app,
        json!([
            { "member": "M-01", "date": "2026-12-31", "amount": 100 },
            { "member": "M-011", "date": "2026-12-10", "amount": 200 },
            { "member": "M-03", "date": "2026-12-10", "amount": 300 },
            { "member": "M-01", "date": "2026-12-01", "amount": 400 },
        ]),
        json!([
            // Seven days on, in the next year.
            { "date": "2027-01-07", "payer": "x", "memo": "M-01 share", "dir": "in", "amount": 100 },
            // The number of another member that only begins the same.
            { "date": "2026-12-10", "payer": "x", "memo": "M-01", "dir": "in", "amount": 200 },
            // The payer on the application is only a candidate.
            { "date": "2026-12-10", "payer": "Choi", "memo": "", "dir": "in", "amount": 300 },
            // Eight days on.
            { "date": "2026-12-09", "payer": "Kim", "memo": "", "dir": "in", "amount": 400 },
        ]),
    );
    let s = state(&app);
    assert_eq!((&cell(&s, "shares")["have"], &cell(&s, "shares")["want"], &cell(&s, "shares")["diff"]), (&json!(100), &json!(1_000), &json!(900)));
    let open = keys(&s);
    assert!(!open.contains(&format!("share-{}", e[0]).as_str()));
    for id in &e[1..] {
        assert!(open.contains(&format!("share-{id}").as_str()), "{id}: {open:?}");
    }
}

#[test]
fn two_equal_deposits_are_left_to_the_person() {
    let app = own();
    let tx = json!({ "date": "2026-12-10", "payer": "Kim", "dir": "in", "amount": 100 });
    shares(&app, json!([{ "member": "M-01", "date": "2026-12-10", "amount": 100 }]), json!([tx, tx]));
    let s = state(&app);
    assert_eq!(issue(&s, "share")["vars"]["candidates"], 2);
    assert_eq!(cell(&s, "shares")["have"], 0);
}

#[test]
fn a_payment_can_come_in_parts_and_a_deposit_can_be_for_two() {
    let app = own();
    let (e, t) = shares(
        &app,
        json!([{ "member": "M-01", "date": "2026-12-10", "amount": 100_000 }, { "member": "M-011", "date": "2026-12-10", "amount": 30_000 }]),
        json!([{ "date": "2026-12-10", "payer": "a", "dir": "in", "amount": 60_000 }, { "date": "2026-12-11", "payer": "b", "dir": "in", "amount": 70_000 }]),
    );
    let (a, b) = (get(&app, "bank_txs", t[0]), get(&app, "bank_txs", t[1]));
    let one = get(&app, "share_entries", e[0]);
    assert_eq!(link(&app, "share", &one, &[(&a, None)]).unwrap()["diff"], 70_000);
    assert_eq!(issue(&state(&app), "share")["vars"]["rest"], 40_000);
    let one = get(&app, "share_entries", e[0]);
    assert_eq!(link(&app, "share", &one, &[(&b, Some(50_000))]).unwrap_err(), "error.too_much");
    assert_eq!(link(&app, "share", &one, &[(&b, Some(40_000))]).unwrap()["diff"], 30_000);
    let two = get(&app, "share_entries", e[1]);
    let b = get(&app, "bank_txs", t[1]);
    assert_eq!(link(&app, "share", &two, &[(&b, Some(30_000))]).unwrap()["diff"], 0);
    // Making the entry smaller than what is paired with it opens it again.
    let one = get(&app, "share_entries", e[0]);
    call(&app, "save", json!({ "table": "share_entries", "rows": [{ "id": e[0], "rev": one["rev"], "values": { "amount": 90_000 } }], "reason": "r" }));
    assert_eq!(cell(&state(&app), "shares")["want"], 120_000);
    assert!(cell(&state(&app), "shares")["diff"].as_i64().unwrap() > 0);
}

#[test]
fn a_taken_deposit_names_who_has_it_and_a_loosened_pair_stays_loose() {
    let app = own();
    let (e, t) = shares(
        &app,
        json!([{ "member": "M-01", "date": "2026-12-10", "amount": 100 }, { "member": "M-03", "date": "2026-12-10", "amount": 100 }]),
        json!([{ "date": "2026-12-10", "payer": "Kim", "dir": "in", "amount": 100 }]),
    );
    let (tx, other) = (get(&app, "bank_txs", t[0]), get(&app, "share_entries", e[1]));
    assert_eq!(link(&app, "share", &other, &[(&tx, None)]).unwrap()["taken"], json!({ "name": "Kim", "no": "M-01" }));
    let id = get(&app, "share_entries", e[0])["links"][0]["id"].clone();
    let done = call(&app, "unlink", json!({ "link": id }));
    assert_eq!(done["diff"], 200);
    add(&app, "members", json!([{ "no": "M-09", "name": "New" }]));
    assert_eq!(cell(&state(&app), "shares")["have"], 0);
    call(&app, "undo", json!({ "token": done["undo"] }));
    assert_eq!(cell(&state(&app), "shares")["have"], 100);
}

#[test]
fn a_deposit_without_an_entry_can_be_put_into_the_ledger() {
    let app = own();
    shares(&app, json!([{ "member": "M-03", "date": "2026-12-01", "amount": 5 }]), json!([{ "date": "2026-12-20", "payer": "Kim", "dir": "in", "amount": 300 }, { "date": "2026-12-21", "payer": "Shop", "dir": "in", "amount": 7 }]));
    let s = state(&app);
    let stray = issue(&s, "stray");
    assert_eq!((&stray["amount"], &stray["vars"]["no"]), (&json!(300), &json!("M-01")));
    assert_eq!(s["issues"].as_array().unwrap().iter().filter(|i| i["kind"] == "stray").count(), 1);
    let d = call(&app, "issue", json!({ "key": stray["key"] }));
    call(&app, "stray.add", json!({ "tx": d["tx"]["id"], "member": d["member"]["id"] }));
    let s = state(&app);
    assert_eq!((&cell(&s, "shares")["want"], &cell(&s, "shares")["have"]), (&json!(305), &json!(300)));
}

#[test]
fn the_total_starts_at_the_last_carried_balance_and_may_be_negative() {
    let app = own();
    add(&app, "members", json!([{ "no": "1", "name": "Kim", "opening": 1_000 }, { "no": "2", "name": "Lee", "opening": 100 }]));
    add(&app, "share_entries", json!([
        { "member": "1", "date": "2026-11-30", "kind": "carry", "amount": 5_000 },
        { "member": "1", "date": "2026-11-10", "amount": 700 },
        { "member": "1", "date": "2026-12-02", "amount": 300 },
        { "member": "2", "date": "2026-12-02", "kind": "refund", "amount": 9_000 },
        { "member": "2", "date": "2027-01-02", "amount": 50 },
    ]));
    // Kim 5,000 + 300, Lee 100 - 9,000.
    assert_eq!(figure(&app, "shares_total"), -3_600);
    assert_eq!((figure(&app, "shares_in"), figure(&app, "shares_back")), (json!(300), json!(9_000)));
    let s = state(&app);
    assert_eq!((&cell(&s, "shares")["state"], &cell(&s, "shares")["need"]), (&json!("none"), &json!("bank_txs")));
    assert_eq!(s["issues"], json!([]));
}

// ---------- books ----------
#[test]
fn vouchers_and_the_bank() {
    let app = own();
    add(&app, "bank_txs", json!([
        { "date": "2026-12-05", "time": "09:00", "payer": "Rent", "dir": "out", "amount": 600, "balance": 400 },
        { "date": "2026-12-05", "time": "08:00", "payer": "Kim", "dir": "in", "amount": 50, "balance": 1_000 },
        { "date": "2026-12-06", "payer": "Card", "dir": "out", "amount": 70, "balance": 330, "mark": "card" },
        { "date": "2026-12-09", "payer": "Lee", "dir": "in", "amount": 20, "balance": 350 },
    ]));
    let v = add(&app, "vouchers", json!([
        { "date": "2026-12-08", "summary": "rent", "debit": "임차료", "credit": "보통예금", "amount": 600, "approval_no": "A-1" },
        { "date": "2026-12-30", "summary": "late", "debit": "보통예금", "credit": "기타", "amount": 20 },
    ]));
    assert_eq!((get(&app, "vouchers", v[0])["dir"].clone(), get(&app, "vouchers", v[1])["dir"].clone()), (json!("out"), json!("in")));
    let s = state(&app);
    let kinds: Vec<&str> = s["issues"].as_array().unwrap().iter().map(|i| i["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds.iter().filter(|k| **k == "voucher").count(), 1);
    assert_eq!(kinds.iter().filter(|k| **k == "tx").count(), 2, "{kinds:?}");
    assert!(!kinds.contains(&"approval") && !kinds.contains(&"balance"));
    add(&app, "approvals", json!([{ "no": "A-1", "status": "review", "amount": 600 }]));
    let s = state(&app);
    assert_eq!(issue(&s, "approval")["vars"]["case"], "waiting");

    // 200 - 350
    call(&app, "save", json!({ "table": "months", "rows": [{ "rev": s["month_rev"], "values": { "book_balance": 200 } }] }));
    let s = state(&app);
    assert_eq!((&issue(&s, "balance")["amount"], &cell(&s, "book")["balance_diff"]), (&json!(-150), &json!(-150)));

    let tx = s["issues"].as_array().unwrap().iter().find(|i| i["kind"] == "tx" && i["amount"] == 50).unwrap();
    let d = call(&app, "issue", json!({ "key": tx["key"] }));
    assert_eq!((&d["draft"]["amount"], &d["draft"]["dir"]), (&json!(50), &json!("in")));
    let done = call(&app, "voucher.add", json!({ "tx": d["tx"]["id"], "values": { "summary": "dues" } }));
    assert_eq!(rows(&app, "vouchers").len(), 3);
    call(&app, "undo", json!({ "token": done["undo"] }));
    assert_eq!(rows(&app, "vouchers").len(), 2);
}

#[test]
fn equal_amounts_are_told_apart_by_the_name_in_the_summary() {
    let app = own();
    let tx = |payer: &str, date: &str| json!({ "date": date, "payer": payer, "dir": "in", "amount": 100 });
    add(&app, "bank_txs", json!([tx("Kim", "2026-12-10"), tx("Lee", "2026-12-10"), tx("Park", "2026-12-20"), tx("Park", "2026-12-20"), tx("Choi", "2026-12-29")]));
    let v = |text: &str, date: &str| json!({ "date": date, "summary": text, "debit": "보통예금", "amount": 100 });
    let ids = add(&app, "vouchers", json!([v("dues Lee", "2026-12-10"), v("dues Kim", "2026-12-13"), v("dues Park", "2026-12-20"), v("dues Choi", "2026-12-25")]));
    let with = |id: i64| get(&app, "vouchers", id)["links"].as_array().unwrap().iter().map(|l| (l["other"]["label"].as_str().unwrap().contains("Lee"), l["why"].clone())).collect::<Vec<_>>();
    assert_eq!(with(ids[0]), [(true, json!("name_in_summary"))]);
    assert_eq!(with(ids[1]), [(false, json!("name_in_summary"))]);
    // Two of the same name, and four days apart.
    assert_eq!((with(ids[2]).len(), with(ids[3]).len()), (0, 0));
}

// ---------- signatures ----------
#[test]
fn a_cancelled_service_leaves_every_count() {
    let app = sample();
    let s = state(&app);
    let find = |user: &str| s["issues"].as_array().unwrap().iter().find(|i| i["vars"]["user_no"] == user).unwrap()["key"].as_str().unwrap()[5..].parse::<i64>().unwrap();
    let done = call(&app, "sign", json!({ "ids": [find("U-07")], "to": "cancelled" }));
    assert_eq!((&done["needed"], &done["signed"]), (&json!(79), &json!(77)));
    // 79 x 120 minutes; the person has other records.
    assert_eq!((figure(&app, "visits"), figure(&app, "minutes"), figure(&app, "people")), (json!(79), json!(9_480), json!(30)));
    call(&app, "undo", json!({ "token": done["undo"] }));
    let done = call(&app, "sign", json!({ "ids": [find("U-07"), find("U-13"), find("U-24")], "to": "signed" }));
    assert_eq!((&done["needed"], &done["signed"]), (&json!(80), &json!(80)));
    assert_eq!(cell(&state(&app), "signs")["state"], "fit");
}

#[test]
fn numbers_of_people_are_compared_as_written_and_progress_is_not_rounded_up() {
    let app = own();
    let one = |user: &str, signed: bool| json!({ "user_no": user, "date": "2026-12-03", "project": "Care", "signed": signed });
    for part in 0..3 {
        add(&app, "services", (0..100).map(|n| one("7", part + n > 0)).collect());
    }
    assert_eq!(cell(&state(&app), "signs")["percent"], 99);
    add(&app, "services", json!([one(" 007 ", true)]));
    assert_eq!((figure(&app, "people"), figure(&app, "visits")), (json!(2), json!(301)));
}

// ---------- decisions ----------
#[test]
fn a_reason_holds_until_the_values_change() {
    let app = sample();
    let key = issue(&state(&app), "spend")["key"].clone();
    let done = call(&app, "decide", json!({ "keys": [key], "state": "waiting", "text": "asked", "person": "Han" }));
    assert_eq!((&state(&app)["counts"]["open"], &state(&app)["counts"]["waiting"]), (&json!(4), &json!(1)));
    call(&app, "undo", json!({ "token": done["undo"] }));
    assert_eq!(state(&app)["counts"]["open"], 5);
    assert_eq!(fails(&app, "decide", json!({ "keys": [key], "state": "reason", "text": " " })), "error.need_reason");
    call(&app, "decide", json!({ "keys": [key], "state": "reason", "text": "grant" }));
    let s = state(&app);
    assert_eq!((&s["counts"]["reason"], &s["counts"]["reason_amount"], &cell(&s, "spending")["diff"]), (&json!(1), &json!(30_000), &json!(30_000)));
    let share = rows(&app, "card_payments")[0]["shares"][0].clone();
    call(&app, "save", json!({ "table": "allocations", "rows": [{ "id": share["id"], "rev": share["rev"], "values": { "amount": 90_000 } }], "reason": "r" }));
    let s = state(&app);
    let i = issue(&s, "spend");
    assert_eq!((&i["state"], &i["came_back"], &i["amount"]), (&json!("open"), &json!(true), &json!(40_000)));
}

// ---------- closing ----------
#[test]
fn a_closed_month_is_locked_and_keeps_its_figures() {
    let app = sample();
    assert_eq!(fails(&app, "close", json!({})), "error.need_reason");
    let key = issue(&state(&app), "share")["key"].clone();
    let d = call(&app, "issue", json!({ "key": key }));
    call(&app, "close", json!({ "reason": "waiting for answers" }));
    let s = state(&app);
    assert_eq!(s["closed"]["reason"], "waiting for answers");
    let (row, tx) = (&d["entry"], &d["candidates"][0]["tx"]);
    assert_eq!(link(&app, "share", row, &[(tx, None)]).unwrap_err(), "error.closed");
    let member = row["member"].clone();
    let month = s["month"].as_str().unwrap();
    let entry = json!({ "table": "share_entries", "rows": [{ "values": { "member": member, "date": format!("{month}-20"), "amount": 1 } }] });
    assert_eq!(fails(&app, "save", entry), "error.closed");
    assert_eq!(fails(&app, "delete", json!({ "table": "share_entries", "ids": [row["id"]] })), "error.closed");
    assert_eq!(fails(&app, "decide", json!({ "keys": [key], "state": "waiting", "text": "" })), "error.closed");
    assert_eq!(figure(&app, "shares_fit"), 1_150_000);

    assert_eq!(fails(&app, "reopen", json!({ "reason": "" })), "error.need_reason");
    call(&app, "reopen", json!({ "reason": "found it" }));
    link(&app, "share", row, &[(tx, None)]).unwrap();
    call(&app, "close", json!({ "reason": "rest" }));
    let all = call(&app, "figures", json!({}));
    let fit = all["figures"].as_array().unwrap().iter().find(|f| f["id"] == "shares_fit").unwrap();
    assert_eq!((&fit["value"], &fit["was"]), (&json!(1_250_000), &json!(1_150_000)));
    let log = call(&app, "log", json!({}));
    let acts: Vec<&str> = log["rows"].as_array().unwrap().iter().map(|l| l["act"].as_str().unwrap()).collect();
    assert_eq!(acts.iter().filter(|a| **a == "close").count(), 2);
    assert!(acts.contains(&"reopen"));
}

#[test]
fn a_month_without_data_cannot_be_closed() {
    assert_eq!(fails(&own(), "close", json!({ "reason": "r" })), "error.no_data");
}

// ---------- rows ----------
#[test]
fn bad_rows_are_refused_as_a_whole() {
    let app = own();
    add(&app, "members", json!([{ "no": "1", "name": "Kim" }]));
    let save = |table: &str, rows: Value| fails(&app, "save", json!({ "table": table, "rows": rows }));
    assert_eq!(save("members", json!([{ "values": { "no": "2", "name": "Lee" } }, { "values": { "no": "1", "name": "Park" } }])), "error.duplicate");
    assert_eq!(rows(&app, "members").len(), 1);
    assert_eq!(save("members", json!([{ "values": { "no": "3" } }])), "error.need_name");
    assert_eq!(save("share_entries", json!([{ "values": { "member": "1", "date": "2026-02-29", "amount": 1 } }])), "error.bad_date");
    assert_eq!(save("share_entries", json!([{ "values": { "member": "1", "date": "2026-12-01", "amount": 0 } }])), "error.bad_amount");
    assert_eq!(save("share_entries", json!([{ "values": { "member": "1", "date": "2026-12-01", "amount": 1_000_000_000_000_i64 } }])), "error.bad_amount");
    assert_eq!(fails(&app, "state", json!({ "month": "2026-13" })), "error.bad_month");
    add(&app, "share_entries", json!([{ "member": "1", "date": "2026-12-01", "amount": 999_999_999_999_i64 }]));
    let id = rows(&app, "members")[0]["id"].clone();
    assert!(!call(&app, "delete.check", json!({ "table": "members", "ids": [id] }))["used"].is_null());
    assert_eq!(fails(&app, "delete", json!({ "table": "members", "ids": [id] })), "error.used");
}

#[test]
fn several_organizations_need_a_choice() {
    let app = own();
    call(&app, "save", json!({ "table": "orgs", "rows": [{ "values": { "name": "Two" } }] }));
    call(&app, "state", json!({ "org": 0 }));
    assert_eq!(fails(&app, "rows", json!({ "table": "members" })), "error.choose_org");
}

#[test]
fn an_undo_does_not_step_on_a_later_change() {
    let app = own();
    let id = add(&app, "members", json!([{ "no": "1", "name": "Kim" }]))[0];
    let save = |rev: i64, role: &str| call(&app, "save", json!({ "table": "members", "rows": [{ "id": id, "rev": rev, "values": { "role": role } }] }));
    let first = save(1, "a");
    save(2, "b");
    assert_eq!(fails(&app, "undo", json!({ "token": first["undo"] })), "error.undo_late");
    assert_eq!(rows(&app, "members")[0]["role"], "b");
}

// ---------- files ----------
const BANK: &str = "거래일시,보낸분/받는분,적요,출금액,입금액,거래후잔액\n2026-12-03 14:02,김하늘,M-01 출자금,0,\"500,000\",\"1,500,000\"\n2026-12-04 09:00,임대인,임차료,\"600,000\",,\"900,000\"\n2026-12-04 09:00,임대인,임차료,\"600,000\",,\"300,000\"\n";

struct Table {
    args: Value,
}

#[track_caller]
fn open(app: &App, read: Value) -> Table {
    let r = call(app, "import.read", read);
    let map = call(app, "import.map", json!({ "token": r["token"], "sheet": r["sheet"], "ai": false }));
    let columns: plugin_kit::serde_json::Map<String, Value> =
        map["columns"].as_array().unwrap().iter().filter(|c| c["field"] != "" && c["field"] != "skip").map(|c| (c["at"].to_string(), c["field"].clone())).collect();
    Table { args: json!({ "token": r["token"], "kind": map["kind"], "sheet": 0, "header": map["header"], "columns": columns, "fixes": {}, "over": [], "name": "f.csv" }) }
}

fn counts(v: &Value) -> [i64; 5] {
    ["new", "same", "unread", "changed", "closed"].map(|k| v[k].as_i64().unwrap())
}

#[test]
fn the_same_file_twice_adds_nothing() {
    let app = own();
    let t = open(&app, json!({ "text": BANK }));
    assert_eq!((&t.args["kind"], &t.args["columns"]), (&json!("bank_txs"), &json!({ "0": "date", "1": "payer", "2": "memo", "3": "out", "4": "in", "5": "balance" })));
    let c = call(&app, "import.check", t.args.clone());
    assert_eq!((counts(&c), &c["months"]), ([3, 0, 0, 0, 0], &json!([{ "month": M, "n": 3 }])));
    let saved = call(&app, "import.save", t.args.clone());
    assert_eq!((&saved["added"], &saved["changed"]), (&json!(3), &json!(0)));
    assert_eq!((figure(&app, "bank_in"), figure(&app, "bank_out"), figure(&app, "balance")), (json!(500_000), json!(1_200_000), json!(300_000)));
    let first = rows(&app, "bank_txs").into_iter().find(|r| r["dir"] == "in").unwrap();
    assert_eq!((&first["time"], &first["payer"]), (&json!("14:02"), &json!("김하늘")));

    assert_eq!(counts(&call(&app, "import.check", t.args.clone())), [0, 3, 0, 0, 0]);
    assert_eq!(fails(&app, "import.save", t.args.clone()), "error.nothing");
    // Equal lines are counted: three of them where two are known is one more.
    let more = "거래일,보낸분,적요,출금액,입금액\n2026-12-20,a,b,,10\n2026-12-20,a,b,,10\n";
    call(&app, "import.save", open(&app, json!({ "text": more })).args);
    let three = open(&app, json!({ "text": format!("{more}2026-12-20,a,b,,10\n") }));
    assert_eq!(counts(&call(&app, "import.check", three.args)), [1, 2, 0, 0, 0]);

    let batch = call(&app, "batches", json!({}))["rows"].as_array().unwrap().iter().find(|b| b["id"] == saved["batch"]).unwrap().clone();
    assert_eq!((&batch["rows"], &batch["file"], &batch["undone"], &batch["blocked"]), (&json!(3), &json!("f.csv"), &json!(false), &Value::Null));
    assert_eq!(call(&app, "import.undo", json!({ "batch": saved["batch"] }))["removed"], 3);
    assert_eq!(rows(&app, "bank_txs").len(), 2);
    assert_eq!(fails(&app, "import.undo", json!({ "batch": saved["batch"] })), "error.gone");
}

#[test]
fn a_corrected_row_is_still_the_same_row_of_the_file() {
    let app = own();
    let t = open(&app, json!({ "text": BANK }));
    call(&app, "import.save", t.args.clone());
    let r = rows(&app, "bank_txs").into_iter().find(|r| r["dir"] == "in").unwrap();
    call(&app, "save", json!({ "table": "bank_txs", "rows": [{ "id": r["id"], "rev": r["rev"], "values": { "amount": 400_000 } }], "reason": "r" }));
    assert_eq!(counts(&call(&app, "import.check", t.args)), [0, 3, 0, 0, 0]);
}

#[test]
fn a_renamed_project_or_number_is_still_the_one_of_the_file() {
    let app = own();
    let give = |text: &str| open(&app, json!({ "text": text })).args;
    let splits = "승인번호,사업,배부금액\nC-1,가,1000\nC-2,가,2000\n";
    let visits = "이용자번호,제공일,사업,제공시간\nU-1,2026-12-03,가,60\n";
    let people = "조합원번호,이름,가입일\nM-1,Kim,2025-01-02\n";
    let pays = "조합원번호,납입일,납입액\nM-1,2026-12-03,500\n";
    for text in [splits, visits, people, pays] {
        call(&app, "import.save", give(text));
    }
    let rename = |table: &str, field: &str, to: &str| {
        let r = rows(&app, table)[0].clone();
        call(&app, "save", json!({ "table": table, "rows": [{ "id": r["id"], "rev": r["rev"], "values": { field: to } }] }));
    };
    rename("projects", "name", "가 사업");
    rename("members", "no", "A-1");
    let same = |text: &str| counts(&call(&app, "import.check", give(text)));
    assert_eq!([splits, visits, people, pays].map(same), [[0, 2, 0, 0, 0], [0, 1, 0, 0, 0], [0, 1, 0, 0, 0], [0, 1, 0, 0, 0]]);
    // What is new in the file goes to the project under its name of now.
    call(&app, "import.save", give(&format!("{splits}C-3,가,500\n")));
    assert_eq!((rows(&app, "projects").len(), figure(&app, "shared")), (1, json!(3_500)));
    // Another project takes the old name: the rows of the file stay where they are.
    add(&app, "projects", json!([{ "name": "가" }]));
    assert_eq!(same(splits), [0, 2, 0, 0, 0]);
}

#[test]
fn a_statement_with_the_newest_on_top_ends_with_the_right_balance() {
    let app = own();
    let text = "거래일,적요,출금액,입금액,잔액\n2026-12-20,c,,1,103\n2026-12-20,b,,1,102\n2026-12-20,a,,1,101\n";
    call(&app, "import.save", open(&app, json!({ "text": text })).args);
    assert_eq!(figure(&app, "balance"), 103);
}

#[test]
fn unreadable_lines_can_be_fixed_and_closed_months_are_left_out() {
    let app = own();
    let text = "거래일,적요,출금액,입금액\n2026-11-30,old,,5\n2026-12-01,ok,,10\n2026-02-29,x,,20\n2026-12-02,y,,많이\n";
    add(&app, "bank_txs", json!([{ "date": "2026-11-02", "dir": "in", "amount": 1 }]));
    call(&app, "close", json!({ "month": "2026-11", "reason": "r" }));
    let mut t = open(&app, json!({ "text": text }));
    let c = call(&app, "import.check", t.args.clone());
    assert_eq!(counts(&c), [1, 0, 2, 0, 1]);
    let errors: Vec<(&Value, &Value)> = c["rows"].as_array().unwrap().iter().filter(|r| r["state"] == "unread").map(|r| (&r["line"], &r["errors"])).collect();
    assert_eq!(errors, [(&json!(3), &json!({ "date": "bad_date" })), (&json!(4), &json!({ "in": "bad_amount" }))]);
    t.args["fixes"] = json!({ "3": { "date": "2026-12-03" }, "4": { "in": "40" } });
    assert_eq!(counts(&call(&app, "import.check", t.args.clone())), [3, 0, 0, 0, 1]);
    call(&app, "import.save", t.args);
    assert_eq!(figure(&app, "bank_in"), 70);
    let batch = call(&app, "batches", json!({}))["rows"][0]["id"].clone();
    call(&app, "close", json!({ "reason": "r" }));
    assert_eq!(fails(&app, "import.undo", json!({ "batch": batch })), "error.batch_closed");
}

#[test]
fn a_known_member_is_changed_only_when_chosen() {
    let app = own();
    add(&app, "members", json!([{ "no": "M-01", "name": "Kim", "role": "chair" }]));
    let mut t = open(&app, json!({ "text": "조합원번호\t이름\t역할\t연락처\nM-01\tKim\tmember\t010-1234-5678\nM-02\tLee\tmember\t010-1111-2222\n" }));
    assert_eq!(t.args["columns"], json!({ "0": "no", "1": "name", "2": "role" }));
    let c = call(&app, "import.check", t.args.clone());
    assert_eq!((counts(&c), &c["rows"][0]["was"]), ([1, 0, 0, 1, 0], &json!({ "role": "chair" })));
    t.args["over"] = json!([1]);
    assert_eq!(call(&app, "import.save", t.args)["changed"], 1);
    let all = rows(&app, "members");
    let kim = all.iter().find(|r| r["no"] == "M-01").unwrap();
    assert_eq!((&kim["role"], &kim["corrections"][0]["was"]), (&json!("member"), &json!("chair")));
    assert_eq!(all.len(), 2);
}

#[test]
fn private_columns_are_neither_shown_nor_kept() {
    let app = own();
    let text = "이용자번호,성명,연락처,제공일,제공시간,사업명,서명여부\nU-1,홍길동,010-1234-5678,2026-12-03,2시간,돌봄,O\nU-2,홍길순,010-1234-5679,2026-12-04,90분,돌봄,X\n";
    let r = call(&app, "import.read", json!({ "text": text }));
    let map = call(&app, "import.map", json!({ "token": r["token"], "ai": false }));
    assert_eq!(map["kind"], "services");
    assert_eq!((&map["columns"][1]["field"], &map["columns"][2]["field"]), (&json!("skip"), &json!("skip")));
    assert!(!map["first"].to_string().contains("홍길동") && !map["first"].to_string().contains("1234"));
    call(&app, "import.save", open(&app, json!({ "text": text })).args);
    assert_eq!((figure(&app, "minutes"), figure(&app, "signed"), figure(&app, "people")), (json!(210), json!(1), json!(2)));
    assert_eq!(rows(&app, "projects")[0]["name"], "돌봄");
}

#[test]
fn a_minus_line_of_a_card_is_a_cancelled_amount() {
    let app = own();
    let text = "승인번호,이용일,가맹점,이용금액\nC-1,2026-12-03,a,\"120,000\"\nC-1,2026-12-05,a,\"-20,000\"\n";
    call(&app, "import.save", open(&app, json!({ "text": text })).args);
    assert_eq!(figure(&app, "card_paid"), 100_000);
}

#[test]
fn a_csv_in_cp949_is_read() {
    let app = own();
    let (bytes, _, _) = encoding_rs::EUC_KR.encode(BANK);
    assert!(std::str::from_utf8(&bytes).is_err());
    let t = open(&app, json!({ "name": "a.csv", "data": STANDARD.encode(&bytes) }));
    call(&app, "import.save", t.args);
    assert!(rows(&app, "bank_txs").iter().any(|r| r["payer"] == "김하늘" && r["amount"] == 500_000));
}

#[test]
fn a_dropped_file_is_read_only_from_the_own_folder_and_removed() {
    let app = own();
    let folder = app.env().data;
    std::fs::write(folder.join("bank.csv"), BANK).unwrap();
    open(&app, json!({ "name": "bank.csv", "path": folder.join("bank.csv") }));
    assert!(!folder.join("bank.csv").exists());
    let outside = std::env::temp_dir().join(format!("month-end-{}.csv", plugin_kit::unique()));
    std::fs::write(&outside, BANK).unwrap();
    for path in [outside.to_str().unwrap(), "test.sqlite", "none.csv"] {
        assert_eq!(fails(&app, "import.read", json!({ "path": path })), "error.file_type");
    }
    assert!(outside.exists());
    std::fs::remove_file(outside).unwrap();
    assert_eq!(state(&app)["orgs"].as_array().unwrap().len(), 1);
}

fn crc(b: &[u8]) -> u32 {
    !b.iter().fold(!0, |c, x| (0..8).fold(c ^ u32::from(*x), |c, _| if c & 1 == 1 { (c >> 1) ^ 0xedb8_8320 } else { c >> 1 }))
}

/// A zip without compression.
fn zip(files: &[(&str, &str)]) -> Vec<u8> {
    let (mut out, mut dir) = (vec![], vec![]);
    for (name, text) in files {
        let at = out.len() as u32;
        let mut head = vec![20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0];
        for n in [crc(text.as_bytes()), text.len() as u32, text.len() as u32] {
            head.extend(n.to_le_bytes());
        }
        head.extend((name.len() as u16).to_le_bytes());
        head.extend([0, 0]);
        out.extend(b"PK\x03\x04");
        out.extend(&head);
        out.extend(name.as_bytes());
        out.extend(text.as_bytes());
        dir.extend(b"PK\x01\x02\x14\x00");
        dir.extend(&head);
        dir.extend([0; 10]);
        dir.extend(at.to_le_bytes());
        dir.extend(name.as_bytes());
    }
    let (at, len, n) = (out.len() as u32, dir.len() as u32, files.len() as u16);
    out.extend(dir);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend(n.to_le_bytes());
    out.extend(n.to_le_bytes());
    out.extend(len.to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0, 0]);
    out
}

fn book(rows: &str) -> Vec<u8> {
    const NS: &str = "http://schemas.openxmlformats.org";
    zip(&[
        ("[Content_Types].xml", &format!(r#"<?xml version="1.0"?><Types xmlns="{NS}/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>"#)),
        ("_rels/.rels", &format!(r#"<?xml version="1.0"?><Relationships xmlns="{NS}/package/2006/relationships"><Relationship Id="r1" Type="{NS}/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#)),
        ("xl/workbook.xml", &format!(r#"<?xml version="1.0"?><workbook xmlns="{NS}/spreadsheetml/2006/main" xmlns:r="{NS}/officeDocument/2006/relationships"><sheets><sheet name="Bank" sheetId="1" r:id="r1"/></sheets></workbook>"#)),
        ("xl/_rels/workbook.xml.rels", &format!(r#"<?xml version="1.0"?><Relationships xmlns="{NS}/package/2006/relationships"><Relationship Id="r1" Type="{NS}/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#)),
        ("xl/worksheets/sheet1.xml", &format!(r#"<?xml version="1.0"?><worksheet xmlns="{NS}/spreadsheetml/2006/main"><sheetData>{rows}</sheetData></worksheet>"#)),
    ])
}

fn text_cell(at: &str, t: &str) -> String {
    format!(r#"<c r="{at}" t="inlineStr"><is><t>{t}</t></is></c>"#)
}

#[test]
fn a_spreadsheet_is_read_below_its_title() {
    let app = own();
    // 46360 is 2026-12-04.
    let rows_xml = format!(
        r#"<row r="1">{}</row><row r="3">{}{}{}</row><row r="4"><c r="A4"><v>46360</v></c><c r="B4"><v>70000</v></c>{}</row>"#,
        text_cell("A1", "December"),
        text_cell("A3", "거래일"),
        text_cell("B3", "입금액"),
        text_cell("C3", "보낸분"),
        text_cell("C4", "Kim"),
    );
    let bytes = book(&rows_xml);
    let r = call(&app, "import.read", json!({ "name": "a.xlsx", "data": STANDARD.encode(&bytes) }));
    assert_eq!(r["sheets"][0]["name"], "Bank");
    let t = open(&app, json!({ "name": "a.xlsx", "data": STANDARD.encode(&bytes) }));
    assert_eq!(t.args["header"], 2);
    call(&app, "import.save", t.args);
    let tx = &rows(&app, "bank_txs")[0];
    assert_eq!((&tx["date"], &tx["amount"], &tx["payer"], &tx["dir"]), (&json!("2026-12-04"), &json!(70_000), &json!("Kim"), &json!("in")));
    // Cut anywhere, it is an error and nothing worse.
    for cut in (4..bytes.len()).step_by(97) {
        let mut broken = bytes[..cut].to_vec();
        assert!(app.call("import.read", &json!({ "name": "a.xlsx", "data": STANDARD.encode(&broken) })).is_err(), "{cut}");
        broken.extend(&bytes[cut + 1..]);
        let _ = app.call("import.read", &json!({ "name": "a.xlsx", "data": STANDARD.encode(&broken) }));
    }
}

/// The container Office puts an encrypted workbook in, with only the names of its streams.
fn locked() -> Vec<u8> {
    let mut b = vec![0u8; 512 * 4];
    b[..8].copy_from_slice(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
    let mut put = |at: usize, v: &[u8]| b[at..at + v.len()].copy_from_slice(v);
    let end = 0xffff_fffe_u32.to_le_bytes();
    let free = 0xffff_ffff_u32.to_le_bytes();
    put(24, &[0x3e, 0, 3, 0, 0xfe, 0xff, 9, 0, 6, 0]);
    put(44, &1u32.to_le_bytes());
    put(48, &1u32.to_le_bytes());
    put(56, &4096u32.to_le_bytes());
    put(60, &end);
    put(68, &end);
    put(76, &0u32.to_le_bytes());
    for n in 1..109 {
        put(76 + n * 4, &free);
    }
    for n in 0..128 {
        put(512 + n * 4, &free);
    }
    put(512, &0xffff_fffd_u32.to_le_bytes());
    put(516, &end);
    for (n, (name, kind)) in [("Root Entry", 5u8), ("EncryptionInfo", 2), ("EncryptedPackage", 2)].iter().enumerate() {
        let at = 1024 + n * 128;
        for (i, u) in name.encode_utf16().enumerate() {
            put(at + i * 2, &u.to_le_bytes());
        }
        put(at + 64, &((name.len() as u16 + 1) * 2).to_le_bytes());
        put(at + 66, &[*kind, 1]);
        for k in [68, 72, 76] {
            put(at + k, &free);
        }
        put(at + 116, &end);
        // Root to the first stream, and from it to the second.
        if n < 2 {
            put(at + [76, 72][n], &(n as u32 + 1).to_le_bytes());
        }
    }
    b
}

#[test]
fn files_that_cannot_be_read_say_why() {
    let app = own();
    let data = |b: &[u8]| fails(&app, "import.read", json!({ "name": "x", "data": STANDARD.encode(b) }));
    assert_eq!(data(&locked()), "error.file_locked");
    assert_eq!(data(b"%PDF-1.7 abc"), "error.file_type");
    assert_eq!(data(&[0xd0, 0xcf, 0x11, 0xe0, 1, 2, 3]), "error.file_type");
    assert_eq!(data(b"PK\x03\x04 nothing"), "error.file_type");
    assert_eq!(data(b""), "error.file_empty");
    assert_eq!(data(&vec![b'a'; 10 * 1024 * 1024 + 1]), "error.file_big");
    assert_eq!(fails(&app, "import.read", json!({ "text": " \n " })), "error.file_empty");
    assert_eq!(fails(&app, "import.map", json!({ "token": "none" })), "error.file_gone");
    let long = |n: usize| format!("거래일,적요,입금액\n{}", "2026-12-01,a,1\n".repeat(n));
    let over = app.call("import.read", &json!({ "text": long(10_001) })).and_then(|r| {
        app.call("import.check", &json!({ "token": r["token"], "kind": "bank_txs", "sheet": 0, "header": 0, "columns": { "0": "date", "2": "in" } }))
    });
    assert_eq!(over.unwrap_err().1, "error.file_rows");
    assert_eq!(counts(&call(&app, "import.check", open(&app, json!({ "text": long(10_000) })).args)), [10_000, 0, 0, 0, 0]);
}

// ---------- the model ----------
fn answers(app: &App, value: Value) -> Arc<AtomicUsize> {
    let n = Arc::new(AtomicUsize::new(0));
    let seen = n.clone();
    app.host.stand_in(move |_, _| {
        seen.fetch_add(1, Ordering::Relaxed);
        Ok(json!({ "value": value }))
    });
    n
}

fn key(app: &App, kind: &str) -> Value {
    issue(&state(app), kind)["key"].clone()
}

#[test]
fn without_a_model_the_rules_answer() {
    let app = sample();
    app.host.stand_in(|_, _| Err("timed out".into()));
    let a = call(&app, "ai.issue", json!({ "key": key(&app, "share") }));
    assert_eq!((&a["by"], &a["order"][0]["why_key"]), (&json!("rules"), &json!("same_payer")));
    let s = state(&app);
    let of = |user: &str| s["issues"].as_array().unwrap().iter().find(|i| i["vars"]["user_no"] == user).unwrap()["key"].clone();
    let a = call(&app, "ai.issue", json!({ "key": of("U-07") }));
    assert_eq!((&a["by"], &a["verdict"]), (&json!("rules"), &json!("cancelled")));
    assert!(!a["quote"].as_str().unwrap().is_empty());
    assert_eq!(call(&app, "ai.issue", json!({ "key": of("U-24") }))["verdict"], Value::Null);
    let a = call(&app, "ai.issue", json!({ "key": key(&app, "spend") }));
    let text = a["text"].as_str().unwrap();
    assert!(["C-1024", "120,000", "150,000", "30,000"].iter().all(|n| text.contains(n)) && !text.contains('{'), "{text}");
    assert_eq!(a["person"], "한지수");
    let a = call(&app, "ai.report", json!({}));
    let text = a["text"].as_str().unwrap();
    assert!(text.contains("1,250,000") && !text.contains('{'), "{text}");
    assert_eq!(fails(&app, "ai.issue", json!({ "key": "share-999" })), "error.gone");
}

#[test]
fn an_invented_answer_is_thrown_away() {
    let app = sample();
    let share = key(&app, "share");
    answers(&app, json!({ "order": [{ "n": 9, "why": "x", "quote": "정우진" }] }));
    assert_eq!(call(&app, "ai.issue", json!({ "key": share }))["by"], "rules");
    answers(&app, json!({ "order": [{ "n": 1, "why": "말이 됨", "quote": "없는 글자" }] }));
    let a = call(&app, "ai.issue", json!({ "key": share }));
    assert_eq!((&a["order"][0]["why"], &a["order"][0]["why_key"]), (&json!(""), &json!("same_payer")));
    answers(&app, json!({ "verdict": "missed", "quote": "일지에 없는 문장" }));
    assert_eq!(call(&app, "ai.issue", json!({ "key": key(&app, "sign") }))["by"], "rules");
    for text in ["{code} 에서 {secret}", "{code} 가 30,000원 많습니다", "30,000원 {code}", "5건 {month}", ""] {
        answers(&app, json!({ "text": text }));
        assert_eq!(call(&app, "ai.issue", json!({ "key": key(&app, "spend") }))["by"], "rules", "{text}");
        assert_eq!(call(&app, "ai.report", json!({}))["by"], "rules", "{text}");
    }
}

#[test]
fn a_good_answer_is_filled_in_and_asked_for_once() {
    let app = sample();
    let n = answers(&app, json!({ "text": "{code} 확인 부탁드립니다. {diff} 차이입니다." }));
    let args = json!({ "key": key(&app, "spend") });
    let a = call(&app, "ai.issue", args.clone());
    assert_eq!((&a["by"], &a["text"]), (&json!("model"), &json!("C-1024 확인 부탁드립니다. 30,000원 차이입니다.")));
    call(&app, "ai.issue", args.clone());
    assert_eq!(n.load(Ordering::Relaxed), 1);
    app.handle("config_changed", &json!({ "config": { "ai": false } })).unwrap();
    assert_eq!(call(&app, "ai.issue", args)["by"], "rules");
    assert_eq!(n.load(Ordering::Relaxed), 1);
}

#[test]
fn the_model_gets_neither_the_number_of_a_person_nor_names_of_a_file() {
    let app = sample();
    let asked = Arc::new(std::sync::Mutex::new(String::new()));
    let kept = asked.clone();
    app.host.stand_in(move |_, p| {
        kept.lock().unwrap().push_str(&p.to_string());
        Err("no".into())
    });
    call(&app, "ai.issue", json!({ "key": key(&app, "sign") }));
    assert!(!asked.lock().unwrap().contains("U-"));
    let r = call(&app, "import.read", json!({ "text": "거래일,보낸분,연락처,입금액\n2026-12-03,홍길동,010-1234-5678,700\n" }));
    call(&app, "import.map", json!({ "token": r["token"] }));
    let sent = asked.lock().unwrap().clone();
    assert!(sent.contains("보낸분") && !sent.contains("홍길동") && !sent.contains("1234-5678"));
}

#[test]
fn the_report_is_written_from_what_stands_now() {
    let app = sample();
    let asked = Arc::new(std::sync::Mutex::new(String::new()));
    let kept = asked.clone();
    app.host.stand_in(move |_, p| {
        *kept.lock().unwrap() = p.to_string();
        Err("no".into())
    });
    let sent = |app: &App| {
        call(app, "ai.report", json!({}));
        asked.lock().unwrap().clone()
    };
    let before = sent(&app);
    assert!(!before.contains("auto_link") && !before.contains("found to be cancelled"), "{before}");
    let id = issue(&state(&app), "sign")["key"].as_str().unwrap().rsplit('-').next().unwrap().parse::<i64>().unwrap();
    let r = call(&app, "sign", json!({ "ids": [id], "to": "cancelled" }));
    assert!(sent(&app).contains("found to be cancelled"));
    call(&app, "undo", json!({ "token": r["undo"] }));
    assert!(!sent(&app).contains("found to be cancelled"));
}

#[test]
fn the_message_to_send_has_no_subject_and_no_marks() {
    assert_eq!(crate::ai::plain("**Subject: Card {code}**\n\nGood morning, **please** check."), "Good morning, please check.");
    assert_eq!(crate::ai::plain("件名：{code}の確認\nお疲れさまです。"), "お疲れさまです。");
    assert_eq!(crate::ai::plain("Good morning: please check.\nThanks."), "Good morning: please check.\nThanks.");
}

#[test]
fn the_model_may_name_a_column_but_not_open_a_private_one() {
    let app = own();
    let text = "일자,뭐지,연락처,들어온 돈\n2026-12-03,Kim,010-1234-5678,700\n";
    let r = call(&app, "import.read", json!({ "text": text }));
    let map = |app: &App| call(app, "import.map", json!({ "token": r["token"] }));
    answers(&app, json!({ "kind": "bank_txs", "columns": [{ "at": 0, "field": "date" }, { "at": 1, "field": "payer" }, { "at": 2, "field": "memo" }, { "at": 3, "field": "in" }] }));
    let m = map(&app);
    assert_eq!((&m["kind"], &m["by"]), (&json!("bank_txs"), &json!("ai")));
    assert_eq!((&m["columns"][1]["field"], &m["columns"][1]["by"], &m["columns"][2]["field"]), (&json!("payer"), &json!("ai"), &json!("skip")));
    answers(&app, json!({ "kind": "bank_txs", "columns": [{ "at": 0, "field": "date" }, { "at": 1, "field": "date" }] }));
    assert_eq!(map(&app)["by"], "rule");
}

// ---------- tools ----------
#[track_caller]
fn tool(app: &App, name: &str, args: Value) -> Value {
    app.tool(name, &args, None, false).unwrap_or_else(|e| panic!("{name} {args}: {e:?}"))["result"].clone()
}

#[track_caller]
fn approve(app: &App, name: &str, args: Value) -> (Value, Value) {
    let before = state(app);
    let card = app.card(name, &args, "ko").unwrap_or_else(|e| panic!("{name} {args}: {e:?}"));
    assert_eq!(state(app), before, "a card changed something");
    assert!(!card["title"].as_str().unwrap().contains("card."), "{card}");
    assert!(card["rows"].as_array().is_some_and(|r| !r.is_empty()) && !card.to_string().contains("card."), "{card}");
    let out = app.tool(name, &args, Some(&card["stamp"]), false).unwrap_or_else(|e| panic!("{name} {args}: {e:?}"));
    (card, out["result"].clone())
}

#[test]
fn an_assistant_links_only_after_a_card() {
    let app = sample();
    let list = tool(&app, "month_issues", json!({}));
    let d = tool(&app, "month_issues", json!({ "key": issue(&list, "share")["key"] }));
    let args = json!({ "action": "link", "kind": "share", "row": d["entry"]["id"], "row_rev": d["entry"]["rev"], "txs": [{ "id": d["candidates"][0]["tx"]["id"], "rev": d["candidates"][0]["tx"]["rev"] }] });
    assert!(app.tool("month_link", &args, None, true).is_err());
    let stale = app.card("month_link", &args, "ko").unwrap();
    let (card, out) = approve(&app, "month_link", args.clone());
    assert!(card.to_string().contains("정다은") && card.to_string().contains("100,000원"), "{card}");
    assert_eq!(out["diff"], 0);
    assert!(app.tool("month_link", &args, Some(&stale["stamp"]), false).is_err());
    let log = tool(&app, "month_log", json!({}));
    let l = log["rows"].as_array().unwrap().iter().find(|l| l["act"] == "link").unwrap();
    assert_eq!(l["by"], "ai");
    let fits = tool(&app, "month_issues", json!({ "group": "shares" }));
    assert_eq!(fits["rows"].as_array().unwrap().len(), 5);
}

#[test]
fn an_assistant_edits_texts_but_amounts_need_a_card() {
    let app = sample();
    let r = rows(&app, "card_payments")[0]["shares"][1].clone();
    let args = |action: &str, rev: Value, values: Value| json!({ "action": action, "rows": [{ "id": r["id"], "rev": rev, "values": values }], "reason": "r" });
    tool(&app, "month_edit_allocation", args("edit", r["rev"].clone(), json!({ "used_for": "snack" })));
    let e = app.tool("month_edit_allocation", &args("edit", json!(2), json!({ "amount": 40_000 })), None, false).unwrap_err().1;
    assert!(e.contains("correct"), "{e}");
    let e = app.card("month_edit_allocation", &args("correct", r["rev"].clone(), json!({ "amount": 40_000 })), "ko").unwrap_err().1;
    assert!(e.contains("70000"), "the value now: {e}");
    let (card, _) = approve(&app, "month_edit_allocation", args("correct", json!(2), json!({ "amount": 40_000 })));
    assert!(card.to_string().contains("70,000원") && card.to_string().contains("40,000원"), "{card}");
    assert_eq!(cell(&state(&app), "spending")["diff"], 0);
}

#[test]
fn what_moves_a_figure_or_a_pair_needs_a_card() {
    let app = sample();
    let pay = rows(&app, "card_payments")[0]["payments"][0].clone();
    let split = rows(&app, "card_payments")[0]["shares"][0].clone();
    let before = (state(&app)["issues"].clone(), figure(&app, "shares_total"));
    let first = |table: &str| rows(&app, table)[0].clone();
    let tries = [
        ("month_edit_share", first("share_entries"), json!({ "kind": "refund" })),
        ("month_edit_share", first("share_entries"), json!({ "date": "2026-11-03" })),
        ("month_edit_transaction", first("bank_txs"), json!({ "dir": "out" })),
        ("month_edit_transaction", first("bank_txs"), json!({ "mark": "internal" })),
        ("month_edit_transaction", first("bank_txs"), json!({ "memo": "x", "payer": "y" })),
        ("month_edit_voucher", first("vouchers"), json!({ "debit": "x", "credit": "예금" })),
        ("month_edit_card_payment", pay, json!({ "code": "X" })),
        ("month_edit_allocation", split, json!({ "month": "2026-11" })),
        ("month_edit_service", first("services"), json!({ "user_no": "U-99" })),
        ("month_edit_service", first("services"), json!({ "minutes": 5 })),
    ];
    for (name, r, values) in tries {
        let args = json!({ "action": "edit", "rows": [{ "id": r["id"], "rev": r["rev"], "values": values }], "reason": "r" });
        let e = app.tool(name, &args, None, false).expect_err(name).1;
        assert!(e.contains("correct"), "{name} {args}: {e}");
    }
    assert_eq!((state(&app)["issues"].clone(), figure(&app, "shares_total")), before);
    let r = first("share_entries");
    let (card, _) = approve(&app, "month_edit_share", json!({ "action": "correct", "rows": [{ "id": r["id"], "rev": r["rev"], "values": { "kind": "refund" } }], "reason": "r" }));
    assert!(card.to_string().contains("환급"), "{card}");
    let rev = tool(&app, "month_figures", json!({}))["month_rev"].clone();
    approve(&app, "month_close", json!({ "action": "balance", "book_balance": 1_234, "month_rev": rev, "reason": "r" }));
    assert_eq!(state(&app)["book_balance"], 1_234);
}

#[test]
fn an_unpaired_voucher_is_found_behind_many_paired_ones() {
    let app = own();
    let day = |i: i64| format!("2026-12-{:02}", i % 28 + 1);
    let txs: Vec<Value> = (0..60).map(|i| json!({ "date": day(i), "payer": format!("P{i}"), "dir": "in", "amount": 10_000 })).collect();
    let books: Vec<Value> = (0..60).map(|i| json!({ "date": day(i), "summary": format!("P{i} 회비"), "dir": "in", "amount": 10_000 })).collect();
    let (txs, books) = (add(&app, "bank_txs", json!(txs)), add(&app, "vouchers", json!(books)));
    for (t, b) in txs.iter().zip(&books) {
        let (t, b) = (get(&app, "bank_txs", *t), get(&app, "vouchers", *b));
        if b["links"].as_array().is_none_or(|l| l.is_empty()) {
            link(&app, "book", &b, &[(&t, None)]).unwrap();
        }
    }
    let tx = add(&app, "bank_txs", json!([{ "date": "2026-12-03", "payer": "Q", "dir": "in", "amount": 10_000 }]))[0];
    let late = add(&app, "vouchers", json!([{ "date": "2026-12-29", "summary": "늦은 회비", "dir": "in", "amount": 10_000 }]))[0];
    for find in ["10000", "회비", ""] {
        let found = call(&app, "tx.find", json!({ "key": format!("tx-{tx}"), "find": find }));
        let ids: Vec<&Value> = found["rows"].as_array().unwrap().iter().map(|r| &r["voucher"]["id"]).collect();
        assert_eq!(ids, [&json!(late)], "{find}");
    }
}

#[test]
fn an_assistant_signs_closes_and_deletes_with_cards() {
    let app = sample();
    let s = state(&app);
    let id = issue(&s, "sign")["key"].as_str().unwrap()[5..].parse::<i64>().unwrap();
    let (_, out) = approve(&app, "month_edit_service", json!({ "action": "signed", "ids": [id] }));
    assert_eq!(out["signed"], 78);
    tool(&app, "month_decide", json!({ "action": "wait", "keys": [key(&app, "spend")], "text": "?", "person": "Han" }));
    assert_eq!(state(&app)["counts"]["waiting"], 1);

    let e = app.card("month_close", &json!({ "action": "close" }), "ko").unwrap_err().1;
    assert!(e.contains("reason"), "{e}");
    // The link, two signatures and the one that waits.
    let (card, _) = approve(&app, "month_close", json!({ "action": "close", "reason": "later" }));
    assert!(card.to_string().contains("4건"), "{card}");
    let e = app.card("month_edit_service", &json!({ "action": "delete", "ids": [id] }), "ko").unwrap_err().1;
    assert!(e.contains("closed"), "{e}");
    approve(&app, "month_close", json!({ "action": "reopen", "reason": "again" }));

    let entry = rows(&app, "share_entries").into_iter().find(|r| r["amount"] == 500_000).unwrap();
    let (_, out) = approve(&app, "month_edit_share", json!({ "action": "delete", "ids": [entry["id"]] }));
    assert_eq!(out["removed"], 1);
    assert_eq!(cell(&state(&app), "shares")["want"], 750_000);
    let org = state(&app)["org"].clone();
    let (_, _) = approve(&app, "month_edit_org", json!({ "action": "delete", "org": org }));
    assert_eq!(state(&app)["orgs"].as_array().unwrap().len(), 1);
    approve(&app, "month_sample", json!({ "action": "clear" }));
    assert_eq!(state(&app)["orgs"], json!([]));
}

#[test]
fn an_assistant_starts_from_nothing_and_brings_in_a_table() {
    let app = app();
    tool(&app, "month_edit_org", json!({ "action": "add", "rows": [{ "values": { "name": "Org" } }] }));
    let p = tool(&app, "month_import", json!({ "action": "preview", "month": M, "text": BANK }));
    assert_eq!(p["new"], 3);
    assert_eq!(call(&app, "rows", json!({ "table": "bank_txs", "month": M }))["total"], 0);
    let mut args = p["use"].clone();
    args["action"] = json!("save");
    args["month"] = json!(M);
    args["name"] = json!("bank");
    let (card, out) = approve(&app, "month_import", args);
    assert!(card.to_string().contains("3줄"), "{card}");
    assert_eq!(out["added"], 3);
    let (_, out) = approve(&app, "month_import", json!({ "action": "undo", "month": M, "batch": out["batch"] }));
    assert_eq!(out["removed"], 3);
}

#[test]
fn a_journal_is_told_only_with_its_item() {
    let app = sample();
    let all = tool(&app, "month_rows", json!({ "table": "services" }));
    assert_eq!(all["total"], 80);
    assert!(all["rows"][0].get("journal").is_none() && all["rows"][0]["has_journal"] == true);
    let d = tool(&app, "month_issues", json!({ "key": key(&app, "sign") }));
    assert!(!d["row"]["journal"].as_str().unwrap().is_empty());
}

#[test]
fn a_thousand_equal_amounts_are_counted_once_each() {
    let app = own();
    let n = 1_000;
    let lines = |head: &str, line: &dyn Fn(usize) -> String| format!("{head}\n{}", (0..n).map(line).collect::<Vec<_>>().join("\n"));
    for text in [
        lines("조합원번호,이름", &|i| format!("M-{i},Name{i}")),
        lines("조합원번호,납입일,납입액", &|i| format!("M-{i},2026-12-10,10000")),
        lines("거래일,보낸분,적요,출금액,입금액", &|i| format!("2026-12-11,Zed{i},x,,10000")),
        lines("전표일,적요,차변,대변,금액", &|_| "2026-12-11,x,보통예금,출자금,10000".into()),
    ] {
        call(&app, "import.save", open(&app, json!({ "text": text })).args);
    }
    add(&app, "projects", json!([{ "name": "P" }]));
    let s = state(&app);
    // Every payment and every voucher is open; the deposits are asked about there.
    assert_eq!(s["counts"]["open"], 2_000);
    assert_eq!(issue(&s, "share")["vars"]["candidates"], 1_000);
    call(&app, "rows", json!({ "table": "bank_txs" }));
}

#[test]
fn a_voucher_knows_its_direction_in_every_language() {
    for lang in plugin_kit::LANGS {
        let app = App::test(This::default(), env!("CARGO_MANIFEST_DIR"), lang);
        let env = app.env();
        let say = |key: &str| crate::words::Say::of(&env).t(key, &[]);
        let (bank, rent) = (say("sample.deposit"), say("sample.rent_account"));
        assert_eq!((crate::rows::direction(&bank, &rent), crate::rows::direction(&rent, &bank)), ("in", "out"), "{lang}");
    }
}
