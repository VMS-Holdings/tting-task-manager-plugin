use crate::app::App;
use crate::mcp::Server;
use crate::rpc::lock;
use crate::{amount, find_app_env, remind, subs, tools};
use serde_json::{Value, json};
use std::sync::Arc;

const TODAY: &str = "2026-12-29";

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).unwrap_err().1
}

fn state(app: &App) -> Value {
    call(app, "state", json!({}))
}

fn new() -> Arc<App> {
    App::test("ko", TODAY)
}

/// What the finding makes of the sample statement.
fn found() -> Vec<Value> {
    let row = |name: &str, amount: i64, date: &str, category: &str| json!({ "name": name, "amount": amount, "date": date, "category": category });
    let mut rows = vec![
        row("튼튼헬스", 55_000, "2027-01-01", "fitness"),
        row("한걸음영어", 14_900, "2027-01-03", "learning"),
        row("무비나무", 17_000, "2027-01-04", "video"),
        row("소리숲뮤직", 8_900, "2027-01-07", "music"),
        row("온플레이", 10_900, "2027-01-12", "video"),
        row("구름서랍", 2_900, "2027-01-16", "storage"),
        row("모두드라이브", 49_000, "2027-01-18", "storage"),
        row("든든모바일", 48_000, "2027-01-25", "telecom"),
    ];
    rows[1]["trial"] = json!(true);
    rows[2]["was_amount"] = json!(13_500);
    rows[6]["unit"] = json!("year");
    rows
}

fn eight() -> Arc<App> {
    let app = new();
    call(&app, "subs.save", json!({ "items": found() }));
    app
}

fn tour() -> Arc<App> {
    let app = new();
    call(&app, "sample.load", json!({}));
    app
}

fn sub(s: &Value, name: &str) -> Value {
    s["subs"].as_array().unwrap().iter().find(|x| x["name"] == name).unwrap_or_else(|| panic!("{name}")).clone()
}

fn id(app: &App, name: &str) -> i64 {
    sub(&state(app), name)["id"].as_i64().unwrap()
}

fn one(app: &App, item: Value) -> i64 {
    let r = call(app, "subs.save", json!({ "items": [item] }));
    r["ids"][0].as_i64().unwrap_or_else(|| panic!("{r}"))
}

fn by_id(app: &App, id: i64) -> Value {
    state(app)["subs"].as_array().unwrap().iter().find(|x| x["id"] == id).unwrap().clone()
}

fn bad(app: &App, item: Value) -> Vec<(String, String)> {
    let r = call(app, "sum", json!({ "items": [item] }));
    r["rows"][0]["bad"].as_array().unwrap().iter().map(|b| (b["field"].as_str().unwrap().into(), b["key"].as_str().unwrap().into())).collect()
}

fn at(app: &App, today: &str) {
    call(app, "clock.set", json!({ "today": today }));
}

fn months(s: &Value) -> Vec<i64> {
    s["due"]["months"].as_array().unwrap().iter().map(|m| m["sum"].as_i64().unwrap()).collect()
}

fn answers(app: &App, answer: Value) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer }))));
}

/// Names, kinds of the facts of each, and the cut of every card.
fn cards(s: &Value) -> Vec<(Vec<String>, Vec<String>, i64)> {
    let name = |id: &Value| s["subs"].as_array().unwrap().iter().find(|x| x["id"] == *id).unwrap()["name"].as_str().unwrap().to_string();
    let list = s["review"]["cards"].as_array().unwrap();
    list.iter()
        .map(|c| {
            let subs = c["subs"].as_array().unwrap();
            let facts = subs.iter().map(|x| x["facts"].as_array().unwrap().iter().map(|f| f["kind"].as_str().unwrap()).collect::<Vec<_>>().join("+"));
            (subs.iter().map(|x| name(&x["id"])).collect(), facts.collect(), c["cut"].as_i64().unwrap())
        })
        .collect()
}

fn card(names: &[&str], facts: &[&str], cut: i64) -> (Vec<String>, Vec<String>, i64) {
    (names.iter().map(|x| x.to_string()).collect(), facts.iter().map(|x| x.to_string()).collect(), cut)
}

// ---------- the numbers of the spec ----------

#[test]
fn adds_up_the_tour_as_the_spec_says() {
    let app = tour();
    let s = state(&app);
    assert_eq!((&s["empty"], &s["sample"], s["subs"].as_array().unwrap().len()), (&json!(false), &json!(11), 11));
    assert_eq!(s["top"], json!({ "month": 177_617, "year": 2_131_400, "week": { "n": 4, "sum": 89_400 }, "saved_year": 276_000, "trial_month": 14_900, "no_rate": 0 }));
    assert_eq!((&s["due"]["n"], &s["due"]["sum"], &s["due"]["month"], &s["due"]["peak"]), (&json!(13), &json!(276_600), &Value::Null, &json!("2027-01")));
    assert_eq!(months(&s), [279_100, 167_600, 167_600, 227_600, 170_100, 167_600, 230_100, 167_600, 167_600, 230_100, 167_600, 167_600]);
    assert_eq!(s["due"]["months"][11]["month"], "2027-12");
    assert_eq!(s["saved"], json!({ "year": 276_000, "so_far": 46_000 }));
    let art = sub(&s, "그림공방");
    assert_eq!((&art["saved_year"], &art["saved_so_far"], &art["status"], &art["cancelled_on"]), (&json!(276_000), &json!(46_000), &json!("cancelled"), &json!("2026-10-20")));
    let movie = sub(&s, "무비나무");
    assert_eq!((&movie["next"], &movie["days"], &movie["was_amount"], &movie["usage"], &movie["saved_year"]), (&json!("2027-01-04"), &json!(6), &json!(13_500), &json!("often"), &Value::Null));
    assert_eq!(fails(&app, "sample.load", json!({})), "error.not_empty");
}

#[test]
fn makes_the_cards_of_the_tour() {
    let app = tour();
    assert_eq!((&state(&app)["review"]["by"], &state(&app)["review"]["cards"], &state(&app)["review"]["why_empty"]), (&Value::Null, &json!([]), &Value::Null));
    assert_eq!(call(&app, "review.run", json!({})), json!({}));
    let s = state(&app);
    assert_eq!((&s["review"]["by"], &s["review"]["fresh"], &s["review"]["running"]), (&json!("rules"), &json!(0), &json!(false)));
    assert_eq!(
        cards(&s),
        [
            card(&["한걸음영어"], &["trial_ending"], 178_800),
            card(&["구름서랍", "모두드라이브"], &["", "long_soon"], 34_800),
            card(&["튼튼헬스"], &["rarely+biggest"], 660_000),
            card(&["무비나무", "온플레이"], &["price_up", ""], 130_800),
        ]
    );
    let c = &s["review"]["cards"];
    assert_eq!(c[0]["subs"][0]["facts"][0], json!({ "kind": "trial_ending", "days": 5 }));
    assert_eq!(c[1]["subs"][1]["facts"][0], json!({ "kind": "long_soon", "days": 20, "every": 1, "unit": "year" }));
    assert_eq!(c[3]["subs"][0]["facts"][0], json!({ "kind": "price_up", "from": 13_500, "to": 17_000, "currency": "KRW" }));
    assert_eq!((&c[0]["job"], &c[1]["job"], &c[3]["job"]), (&Value::Null, &json!("저장 공간"), &json!("영상")));
    assert!(c[2]["sentence"].as_str().unwrap().starts_with("거의 안 쓴다고"));
    assert_eq!(call(&app, "sample.clear", json!({})), json!({ "n": 11 }));
    let s = state(&app);
    assert_eq!((&s["empty"], &s["review"]["by"], &s["review"]["why_empty"]), (&json!(true), &Value::Null, &json!("no_target")));
}

#[test]
fn adds_up_the_eight_of_the_statement() {
    let app = new();
    let sum = call(&app, "sum", json!({ "items": found() }));
    assert_eq!((&sum["month"], &sum["year"], &sum["no_rate"], &sum["rows"][2]), (&json!(146_783), &json!(1_761_400), &json!(0), &json!({ "next": "2027-01-04", "amount": 17_000, "bad": [] })));
    let r = call(&app, "subs.save", json!({ "items": found() }));
    assert_eq!((r["ids"].as_array().unwrap().len(), &r["year"]), (8, &json!(1_761_400)));
    let s = state(&app);
    assert_eq!(s["top"], json!({ "month": 146_783, "year": 1_761_400, "week": { "n": 3, "sum": 86_900 }, "saved_year": null, "trial_month": 14_900, "no_rate": 0 }));
    assert_eq!((&s["due"]["n"], &s["due"]["sum"], &s["due"]["left"]), (&json!(8), &json!(206_600), &json!({ "n": 0, "sum": 0 })));
    let mut all = vec![157_600; 12];
    all[0] = 206_600;
    assert_eq!(months(&s), all);
    let first = &s["due"]["list"][0];
    assert_eq!(*first, json!({ "date": "2027-01-01", "id": 1, "name": "튼튼헬스", "amount": 55_000, "currency": "KRW", "base": 55_000, "after_trial": false }));
    assert_eq!((&s["due"]["list"][1]["name"], &s["due"]["list"][1]["after_trial"]), (&json!("한걸음영어"), &json!(true)));
    let shares: Vec<(&str, i64)> = s["shares"].as_array().unwrap().iter().map(|x| (x["category"].as_str().unwrap(), x["percent"].as_i64().unwrap())).collect();
    assert_eq!(shares, [("fitness", 37), ("telecom", 33), ("video", 19), ("music", 6), ("storage", 5)]);
    let february = call(&app, "state", json!({ "month": "2027-02" }))["due"].clone();
    assert_eq!((&february["month"], &february["n"], &february["sum"]), (&json!("2027-02"), &json!(7), &json!(157_600)));
    assert_eq!(fails(&app, "state", json!({ "month": "2027-13" })), "bad.date");

    call(&app, "review.run", json!({}));
    assert_eq!(
        cards(&state(&app)),
        [
            card(&["한걸음영어"], &["trial_ending"], 178_800),
            card(&["구름서랍", "모두드라이브"], &["", "long_soon"], 34_800),
            card(&["튼튼헬스"], &["biggest"], 660_000),
            card(&["무비나무", "온플레이"], &["price_up", ""], 130_800),
        ]
    );

    let done = call(&app, "subs.decide", json!({ "ids": [id(&app, "튼튼헬스")], "to": "cancelled" }));
    assert_eq!(done["year"], 660_000);
    let s = state(&app);
    assert_eq!((&s["top"]["month"], &s["top"]["year"], &s["top"]["saved_year"]), (&json!(91_783), &json!(1_101_400), &json!(660_000)));
    assert_eq!(s["saved"], json!({ "year": 660_000, "so_far": 0 }));
}

#[test]
fn counts_what_was_saved_since() {
    let app = new();
    let art = one(&app, json!({ "name": "그림공방", "amount": 23_000, "date": "2026-11-04" }));
    assert_eq!(by_id(&app, art)["next"], "2027-01-04");
    let item = json!({ "name": "그림공방", "amount": 23_000, "date": "2027-01-04" });
    let edit = |on: &str| call(&app, "subs.update", json!({ "id": art, "item": item, "status": "cancelled", "cancelled_on": on }));
    // The anchor is after the day it was cancelled: the payments before it count too.
    edit("2026-10-20");
    assert_eq!((&by_id(&app, art)["saved_so_far"], &by_id(&app, art)["saved_year"]), (&json!(46_000), &json!(276_000)));
    edit("2026-12-04");
    assert_eq!(by_id(&app, art)["saved_so_far"], 0);
    at(&app, "2027-01-04");
    assert_eq!(by_id(&app, art)["saved_so_far"], 23_000);
    at(&app, TODAY);
    let r = edit("2026-12-30");
    assert_eq!(r["wrong"][0]["bad"], json!([{ "field": "cancelled_on", "key": "bad.cancelled_on" }]));

    let trial = one(&app, json!({ "name": "체험", "amount": 1_000, "date": "2027-01-10", "trial": true }));
    call(&app, "subs.decide", json!({ "ids": [trial], "to": "cancelled" }));
    at(&app, "2027-02-11");
    assert_eq!(by_id(&app, trial)["saved_so_far"], 2_000);
    let ends = one(&app, json!({ "name": "끝나는 것", "amount": 5_000, "date": "2027-03-01", "autorenew": false }));
    call(&app, "subs.decide", json!({ "ids": [ends], "to": "cancelled" }));
    assert_eq!((&by_id(&app, ends)["saved_year"], &by_id(&app, ends)["saved_so_far"]), (&json!(0), &json!(0)));
}

#[test]
fn knows_when_one_may_have_been_paid_again() {
    let app = new();
    at(&app, "2026-12-01");
    let x = one(&app, json!({ "name": "무비나무", "amount": 17_000, "date": "2026-12-04" }));
    call(&app, "subs.decide", json!({ "ids": [x], "to": "to_cancel" }));
    assert_eq!(by_id(&app, x)["maybe_paid"], false);
    at(&app, TODAY);
    let s = by_id(&app, x);
    assert_eq!((&s["maybe_paid"], &s["to_cancel_on"], &s["next"]), (&json!(true), &json!("2026-12-01"), &json!("2027-01-04")));
    assert_eq!(state(&app)["top"]["month"], 17_000);
}

// ---------- other currencies ----------

#[test]
fn leaves_out_what_has_no_rate() {
    let app = new();
    one(&app, json!({ "name": "그림 도구", "amount": "12.50", "currency": "USD", "date": "2027-01-02" }));
    one(&app, json!({ "name": "무비나무", "amount": "17,000", "date": "2027-01-04" }));
    let s = state(&app);
    assert_eq!((&s["top"]["month"], &s["top"]["no_rate"], &s["top"]["week"]), (&json!(17_000), &json!(1), &json!({ "n": 2, "sum": 17_000 })));
    assert_eq!((&sub(&s, "그림 도구")["amount"], &sub(&s, "그림 도구")["month"], &s["due"]["list"][0]["base"]), (&json!(1250), &Value::Null, &Value::Null));
    assert_eq!(s["rates"], json!([{ "currency": "USD", "rate": "", "used": true }]));

    let wrong = call(&app, "rates.save", json!({ "rates": { "USD": "0", "EUR": "1,500", "KRW": "1" } }))["wrong"].clone();
    assert_eq!(wrong, json!([{ "currency": "KRW", "key": "bad.currency" }, { "currency": "USD", "key": "bad.rate" }]));
    assert_eq!(state(&app)["rates"].as_array().unwrap().len(), 1);
    call(&app, "rates.save", json!({ "rates": { "USD": "1,400", "EUR": "" } }));
    let s = state(&app);
    assert_eq!((&sub(&s, "그림 도구")["month"], &sub(&s, "그림 도구")["year"], &s["top"]["month"], &s["top"]["no_rate"]), (&json!(17_500), &json!(210_000), &json!(34_500), &json!(0)));
    assert_eq!(s["rates"], json!([{ "currency": "USD", "rate": "1400", "used": true }]));

    call(&app, "currency.set", json!({ "currency": "KRW" }));
    assert_eq!(state(&app)["rates"][0]["rate"], "1400");
    call(&app, "currency.set", json!({ "currency": "USD" }));
    let s = state(&app);
    assert_eq!((&s["currency"], &s["top"]["month"], &s["rates"]), (&json!("USD"), &json!(1250), &json!([{ "currency": "KRW", "rate": "", "used": true }])));
    call(&app, "rates.save", json!({ "rates": { "KRW": "0.0007" } }));
    assert_eq!(state(&app)["top"]["month"], 2440);
    assert_eq!(fails(&app, "currency.set", json!({ "currency": "XYZ" })), "bad.currency");
}

#[test]
fn reads_rates_the_way_each_language_writes_them() {
    for (text, lang, micro) in [
        ("1,400", "ko", Some(1_400_000_000)),
        ("1400.5", "ko", Some(1_400_500_000)),
        ("0.000725", "en", Some(725)),
        ("1.400,25", "es", Some(1_400_250_000)),
        ("0,92", "fr", Some(920_000)),
        ("0.92", "pt-BR", Some(920_000)),
        ("1 400", "fr", Some(1_400_000_000)),
        ("0.0000001", "en", None),
        ("0", "en", None),
        ("-3", "en", None),
        ("1,40", "en", None),
        ("abc", "en", None),
        ("99999999999", "en", None),
    ] {
        assert_eq!(subs::read_rate(&json!(text), lang), micro, "{text} {lang}");
    }
    assert_eq!((subs::rate_text(1_400_000_000, "ko"), subs::rate_text(920_000, "fr"), subs::rate_text(725, "en")), ("1400".into(), "0,92".into(), "0.000725".into()));
    for lang in crate::LANGS {
        assert_eq!(subs::read_rate(&json!(subs::rate_text(1_234_500_000, lang)), lang), Some(1_234_500_000));
        assert_eq!(subs::read_rate(&json!(subs::rate_text(1_234_000, lang)), lang), Some(1_234_000), "{lang}");
    }
}

#[test]
fn does_not_change_the_currency_with_the_language() {
    let app = new();
    app.handle("lang_changed", &json!({ "lang": "ja" })).unwrap();
    assert_eq!(state(&app)["currency"], "JPY");
    one(&app, json!({ "name": "映画", "amount": 1_000 }));
    app.handle("lang_changed", &json!({ "lang": "en" })).unwrap();
    assert_eq!((&state(&app)["currency"], &state(&app)["top"]["month"]), (&json!("JPY"), &json!(1_000)));
}

// ---------- reading and keeping ----------

#[test]
fn tells_which_box_is_wrong() {
    let app = new();
    let with = |k: &str, v: Value| {
        let mut x = json!({ "name": "무비나무", "amount": "17,000", "date": "2027-01-04" });
        x[k] = v;
        bad(&app, x)
    };
    let is = |field: &str, key: &str| vec![(field.to_string(), key.to_string())];
    assert_eq!(with("name", json!("  ")), is("name", "bad.name"));
    assert_eq!(with("amount", json!("")), is("amount", "bad.amount"));
    assert_eq!(with("amount", json!("0")), is("amount", "bad.amount"));
    assert_eq!(with("amount", json!("-5")), is("amount", "bad.amount"));
    assert_eq!(with("amount", json!("12.5")), is("amount", "bad.amount"));
    assert_eq!(with("amount", json!("1,000,000,000,001")), is("amount", "bad.amount_top"));
    assert_eq!(with("amount", json!("1,000,000,000,000")), []);
    assert_eq!(with("currency", json!("XYZ")), is("currency", "bad.currency"));
    assert_eq!(with("every", json!("0")), is("every", "bad.cycle"));
    assert_eq!(with("every", json!("")), is("every", "bad.cycle"));
    assert_eq!(with("every", json!(100)), is("every", "bad.cycle"));
    assert_eq!(with("unit", json!("hour")), is("every", "bad.cycle"));
    assert_eq!(with("date", json!("2027-02-30")), is("date", "bad.date"));
    assert_eq!(with("category", json!("pets")), is("category", "bad.category"));
    assert_eq!(bad(&app, json!({ "name": "a", "amount": 1, "trial": true })), is("date", "bad.trial_date"));
    assert_eq!(bad(&app, json!({ "name": "a", "amount": 1, "trial": true, "date": TODAY })), is("date", "bad.trial_past"));
    assert_eq!(bad(&app, json!({ "name": "a", "amount": 1, "autorenew": false })), is("date", "bad.end_date"));
    for url in ["example.com", "javascript:alert(1)", "https://", "https://a b.com", "https://bank.com@evil.com/", "https://evil.com\\@bank.com", "ftp://a.com", "https://nodot"] {
        assert_eq!(with("url", json!(url)), is("url", "bad.url"), "{url}");
    }
    assert_eq!(subs::site("HTTPS://My.Example.com:8080/cancel?a@b"), Some("my.example.com".into()));

    let mut wrong = found();
    wrong[3]["amount"] = json!("");
    wrong[5]["name"] = json!("");
    let r = call(&app, "subs.save", json!({ "items": wrong }));
    assert_eq!(r, json!({ "wrong": [{ "row": 3, "bad": [{ "field": "amount", "key": "bad.amount" }] }, { "row": 5, "bad": [{ "field": "name", "key": "bad.name" }] }] }));
    assert_eq!(state(&app)["empty"], true);
    assert_eq!(fails(&app, "subs.save", json!({ "items": [] })), "error.nothing");
}

#[test]
fn keeps_the_day_a_payment_was_made_for() {
    let app = new();
    let item = |date: &str| json!({ "name": "보험", "amount": 32_000, "date": date });
    let dates = |app: &App, x: i64| {
        ["2026-12-31", "2027-01-31", "2027-02-01", "2027-03-01"].map(|d| {
            at(app, d);
            by_id(app, x)["next"].as_str().unwrap().to_string()
        })
    };
    let x = one(&app, item("2026-12-31"));
    assert_eq!(dates(&app, x), ["2026-12-31", "2027-01-31", "2027-02-28", "2027-03-31"]);
    // Saved again in February with the day as it was shown.
    at(&app, "2027-02-10");
    call(&app, "subs.update", json!({ "id": x, "item": { "name": "실손보험", "amount": 33_000, "date": "2027-02-28" } }));
    at(&app, "2027-03-05");
    assert_eq!((&by_id(&app, x)["next"], &by_id(&app, x)["name"]), (&json!("2027-03-31"), &json!("실손보험")));
    // Another cycle with the same day goes on from that day.
    call(&app, "subs.update", json!({ "id": x, "item": { "name": "실손보험", "amount": 33_000, "date": "2027-03-31", "every": 3 } }));
    assert_eq!(by_id(&app, x)["next"], "2027-03-31");
    at(&app, "2027-04-01");
    assert_eq!(by_id(&app, x)["next"], "2027-06-30");
    // Another day is a new start.
    call(&app, "subs.update", json!({ "id": x, "item": { "name": "실손보험", "amount": 33_000, "date": "2027-04-15" } }));
    at(&app, "2027-04-20");
    assert_eq!(by_id(&app, x)["next"], "2027-05-15");

    at(&app, TODAY);
    let mut row = item("2027-02-28");
    row["day"] = json!(31);
    let y = one(&app, row.clone());
    row["day"] = json!(30);
    let z = one(&app, row.clone());
    row["day"] = json!(27);
    let w = one(&app, row);
    at(&app, "2027-03-01");
    assert_eq!([y, z, w].map(|x| by_id(&app, x)["next"].clone()), [json!("2027-03-31"), json!("2027-03-30"), json!("2027-03-28")]);
    assert_eq!(by_id(&app, one(&app, item("2020-01-31")))["next"], "2027-03-31");
}

#[test]
fn turns_a_trial_into_a_paid_one_by_itself() {
    let app = new();
    let x = one(&app, json!({ "name": "한걸음영어", "amount": 14_900, "date": "2027-01-03", "trial": true, "category": "learning" }));
    assert_eq!((&by_id(&app, x)["trial"], &state(&app)["top"]["month"], &state(&app)["top"]["trial_month"]), (&json!(true), &json!(0), &json!(14_900)));
    at(&app, "2027-01-02");
    assert_eq!(by_id(&app, x)["trial"], true);
    at(&app, "2027-01-03");
    let s = state(&app);
    assert_eq!((&by_id(&app, x)["trial"], &s["top"]["month"], &s["top"]["trial_month"], &s["top"]["week"]["sum"]), (&json!(false), &json!(14_900), &Value::Null, &json!(14_900)));
    at(&app, "2027-01-20");
    assert_eq!(by_id(&app, x)["next"], "2027-02-03");
    call(&app, "subs.update", json!({ "id": x, "item": { "name": "한걸음 영어", "amount": 14_900, "date": "2027-02-03", "trial": false } }));
    assert_eq!((&by_id(&app, x)["next"], &by_id(&app, x)["trial"]), (&json!("2027-02-03"), &json!(false)));
}

#[test]
fn leaves_one_that_ends_out_of_the_sums() {
    let app = new();
    let x = one(&app, json!({ "name": "연간 이용권", "amount": 60_000, "date": "2027-01-10", "autorenew": false, "unit": "year" }));
    let s = state(&app);
    assert_eq!((&s["top"]["month"], &s["due"]["n"], &by_id(&app, x)["ended"], &by_id(&app, x)["days"]), (&json!(0), &json!(0), &json!(false), &json!(12)));
    assert_eq!((&s["shares"], &s["review"]["why_empty"]), (&json!([]), &json!("no_target")));
    at(&app, "2027-01-11");
    assert_eq!((&by_id(&app, x)["ended"], &by_id(&app, x)["days"]), (&json!(true), &json!(-1)));
    // It can be corrected after it ended.
    let r = call(&app, "subs.update", json!({ "id": x, "item": { "name": "이용권", "amount": 60_000, "date": "2027-01-10", "autorenew": false, "unit": "year" } }));
    assert_eq!(r, json!({ "ids": [x] }));
}

#[test]
fn tells_apart_the_ones_without_a_day() {
    let app = new();
    let x = one(&app, json!({ "name": "헬스장", "amount": "15만", "every": 3 }));
    one(&app, json!({ "name": "무비나무", "amount": 17_000, "date": "2027-01-04" }));
    let s = state(&app);
    assert_eq!((&s["top"]["month"], &s["due"]["no_date"], &s["subs"][1]["id"], &by_id(&app, x)["next"]), (&json!(67_000), &json!([x]), &json!(x), &Value::Null));
}

#[test]
fn does_not_break_on_large_numbers() {
    let app = App::test("en", TODAY);
    let top = |name: &str, every: i64, unit: &str| json!({ "name": name, "amount": 10_000_000_000i64, "date": TODAY, "every": every, "unit": unit });
    let rows: Vec<Value> = (0..200).map(|n| top(&format!("d{n}"), 1, "day")).chain([top("slow", 99, "year")]).collect();
    call(&app, "subs.save", json!({ "items": rows }));
    let krw = App::test("ko", TODAY);
    one(&krw, json!({ "name": "a", "amount": 10_000_000_000i64, "currency": "USD", "unit": "day", "date": TODAY }));
    one(&krw, json!({ "name": "old", "amount": 1, "unit": "day", "date": "2000-01-01" }));
    call(&krw, "rates.save", json!({ "rates": { "USD": "1000000000" } }));
    for app in [app, krw] {
        call(&app, "review.run", json!({}));
        let s = state(&app);
        assert!(s["top"]["year"].as_i64().unwrap() > 0 && s["due"]["sum"].as_i64().unwrap() > 0);
        let all: Vec<i64> = s["subs"].as_array().unwrap().iter().map(|x| x["id"].as_i64().unwrap()).collect();
        call(&app, "subs.decide", json!({ "ids": all, "to": "cancelled" }));
        at(&app, "2095-01-01");
        let s = state(&app);
        assert!(s["saved"]["so_far"].as_i64().unwrap() > 0);
        assert!(s["subs"].as_array().unwrap().iter().all(|x| x["next"].is_string()));
        // A day beyond 2100 can be saved again as it was shown.
        if let Some(slow) = s["subs"].as_array().unwrap().iter().find(|x| x["name"] == "slow") {
            assert_eq!(slow["next"], "2125-12-29");
            let r = call(&app, "subs.update", json!({ "id": slow["id"], "item": { "name": "slow", "amount": 1, "date": slow["next"], "every": 99, "unit": "year" } }));
            assert_eq!(r["ids"], json!([slow["id"]]));
        }
        tools::call(&app, "subscriptions_overview", &json!({}), None, false).unwrap();
    }
}

#[test]
fn finds_the_largest_month_only_when_they_differ() {
    let app = new();
    assert_eq!(state(&app)["due"]["peak"], Value::Null);
    one(&app, json!({ "name": "a", "amount": 1_000, "date": "2027-01-04" }));
    assert_eq!(state(&app)["due"]["peak"], Value::Null);
    one(&app, json!({ "name": "b", "amount": 1_000, "date": "2027-03-04", "every": 6 }));
    assert_eq!(state(&app)["due"]["peak"], "2027-03");
}

// ---------- changing and taking back ----------

#[test]
fn changes_the_one_that_is_there_and_takes_it_back() {
    let app = new();
    let x = one(&app, json!({ "name": "무비나무", "amount": 13_500, "date": "2027-01-04", "category": "video", "note": "가족", "usage": "often", "url": "https://example.com/cancel" }));
    call(&app, "subs.decide", json!({ "ids": [x], "to": "cancelled" }));
    let before = by_id(&app, x);
    let row = json!({ "name": "무비 나무*", "amount": 17_000, "date": "2027-01-06", "category": "other", "was_amount": 13_500, "there": { "id": x }, "note": "새 메모" });
    let draft = json!({ "text": "붙여 넣은 글", "preview": { "rows": [row], "by": "model" } });
    call(&app, "draft.save", draft.clone());
    let r = call(&app, "subs.save", json!({ "items": [row, row, { "name": "다른 곳", "amount": 1_000, "there": { "id": x } }], "close_draft": true }));
    let ids: Vec<i64> = r["ids"].as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect();
    assert!(ids[0] == x && ids[1] != x && ids[2] != x, "{ids:?}");
    let now = by_id(&app, x);
    assert_eq!((&now["amount"], &now["next"], &now["was_amount"], &now["status"], &now["cancelled_on"]), (&json!(17_000), &json!("2027-01-06"), &json!(13_500), &json!("active"), &Value::Null));
    assert_eq!((&now["name"], &now["category"], &now["note"], &now["usage"]), (&json!("무비나무"), &json!("video"), &json!("가족"), &json!("often")));
    assert_eq!(state(&app)["draft"], json!({ "text": "", "preview": null, "finding": false }));

    assert_eq!(fails(&app, "subs.undo", json!({ "batch": "other" })), "error.too_far");
    call(&app, "subs.undo", json!({ "batch": r["batch"] }));
    let s = state(&app);
    assert_eq!((s["subs"].as_array().unwrap().len(), &by_id(&app, x)), (1, &before));
    assert_eq!((&s["draft"]["text"], &s["draft"]["preview"]), (&draft["text"], &draft["preview"]));
    assert_eq!(fails(&app, "subs.undo", json!({ "batch": r["batch"] })), "error.too_far");
}

#[test]
fn takes_back_only_the_last_save_and_only_untouched() {
    let app = new();
    let save = |name: &str| call(&app, "subs.save", json!({ "items": [{ "name": name, "amount": 1_000 }] }));
    let (first, second) = (save("a"), save("b"));
    assert_eq!(fails(&app, "subs.undo", json!({ "batch": first["batch"] })), "error.too_far");
    call(&app, "subs.usage", json!({ "id": second["ids"][0], "usage": "often" }));
    assert_eq!(fails(&app, "subs.undo", json!({ "batch": second["batch"] })), "error.too_far");
    call(&app, "subs.usage", json!({ "id": second["ids"][0], "usage": null }));
    call(&app, "subs.undo", json!({ "batch": second["batch"] }));
    assert_eq!(state(&app)["subs"].as_array().unwrap().len(), 1);
    // The id of a removed one is not given again.
    assert!(save("c")["ids"][0].as_i64() > second["ids"][0].as_i64());
}

#[test]
fn keeps_a_day_and_a_price_the_pasted_text_does_not_have() {
    let app = new();
    let x = one(&app, json!({ "name": "무비나무", "amount": 17_000, "date": "2027-01-31", "was_amount": 13_500 }));
    one(&app, json!({ "name": "무비나무", "amount": 17_000, "there": { "id": x } }));
    assert_eq!((&by_id(&app, x)["next"], &by_id(&app, x)["was_amount"]), (&json!("2027-01-31"), &json!(13_500)));
    one(&app, json!({ "name": "무비나무", "amount": 18_000, "date": "2027-01-31", "there": { "id": x } }));
    assert_eq!(by_id(&app, x)["was_amount"], Value::Null);
}

#[test]
fn decides_and_takes_it_back() {
    let app = eight();
    let (gym, movie) = (id(&app, "튼튼헬스"), id(&app, "무비나무"));
    let r = call(&app, "subs.decide", json!({ "ids": [gym, movie, gym], "to": "to_cancel" }));
    assert_eq!(r["year"], 660_000 + 204_000);
    assert_eq!((&by_id(&app, gym)["status"], &by_id(&app, gym)["to_cancel_on"], &state(&app)["top"]["month"]), (&json!("to_cancel"), &json!(TODAY), &json!(146_783)));
    call(&app, "subs.undecide", json!({ "before": r["before"] }));
    assert_eq!((&by_id(&app, gym)["status"], &by_id(&app, gym)["to_cancel_on"]), (&json!("active"), &Value::Null));
    call(&app, "subs.decide", json!({ "ids": [gym], "to": "cancelled" }));
    call(&app, "subs.decide", json!({ "ids": [gym], "to": "active" }));
    assert_eq!((&by_id(&app, gym)["status"], &by_id(&app, gym)["cancelled_on"], &by_id(&app, gym)["kept_on"]), (&json!("active"), &Value::Null, &Value::Null));
    call(&app, "subs.decide", json!({ "ids": [gym], "to": "keep" }));
    assert_eq!(by_id(&app, gym)["kept_on"], TODAY);
    assert_eq!(fails(&app, "subs.decide", json!({ "ids": [gym, 999], "to": "cancelled" })), "error.gone");
    assert_eq!(by_id(&app, gym)["status"], "active");
    assert_eq!(call(&app, "subs.delete", json!({ "ids": [gym, 999] })), json!({ "n": 1 }));
    assert_eq!(fails(&app, "subs.update", json!({ "id": gym, "item": {} })), "error.gone");
}

#[test]
fn is_no_sample_once_a_person_corrected_it() {
    let app = tour();
    let movie = sub(&state(&app), "무비나무");
    let edit = |more: Value| {
        let mut item = movie.clone();
        (item["date"], item["amount"]) = (movie["next"].clone(), json!("17,000"));
        item.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        call(&app, "subs.update", json!({ "id": movie["id"], "item": item }));
        by_id(&app, movie["id"].as_i64().unwrap())
    };
    call(&app, "subs.decide", json!({ "ids": [movie["id"]], "to": "keep" }));
    let same = edit(json!({ "usage": "rarely" }));
    assert_eq!((&same["sample"], &same["usage"], &same["was_amount"]), (&json!(true), &json!("rarely"), &json!(13_500)));
    let mine = edit(json!({ "amount": "18,000" }));
    assert_eq!((&mine["sample"], &mine["was_amount"]), (&json!(false), &Value::Null));
    assert_eq!(call(&app, "sample.clear", json!({})), json!({ "n": 10 }));
    assert_eq!(state(&app)["subs"].as_array().unwrap().len(), 1);
}

// ---------- the pasted text ----------

#[test]
fn writes_the_statement_of_the_contract() {
    let app = new();
    let text = call(&app, "sample.text", json!({}))["text"].as_str().unwrap().to_string();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 18 + 8 + 3);
    assert_eq!(
        lines[..7],
        ["10/01 튼튼헬스 역앞점 55,000", "10/04 무비나무*프리미엄 13,500", "10/07 소리숲뮤직 정기결제 8,900", "10/12 온플레이 영상 10,900", "10/16 구름서랍 200기가 2,900", "10/25 든든모바일 통신요금 48,000", "10/30 달빛커피 4,500"]
    );
    assert_eq!(
        lines[25..],
        [
            "12/26 별마트 38,200",
            "이번 달 결제 금액 합계 231,700원",
            "한걸음영어 무료 체험을 시작했어요. 1월 3일부터 월 14,900원이 자동 결제돼요",
            "모두드라이브 연간 이용권이 1월 18일에 49,000원으로 자동 갱신될 예정이에요"
        ]
    );
    assert!(lines.contains(&"12/04 무비나무*프리미엄 17,000") && lines.contains(&"12/17 하늘택시 12,800"));
    for (lang, first, amount) in [
        ("en", "10/01 ", " 55.00"),
        ("ja", "10/01 ", " 5,500"),
        ("zh-Hans", "10/01 ", " 275.00"),
        ("es", "01/10 ", " 55,00"),
        ("fr", "01/10 ", " 55,00"),
        ("pt-BR", "01/10 ", " 275,00"),
    ] {
        let text = call(&App::test(lang, TODAY), "sample.text", json!({}))["text"].as_str().unwrap().to_string();
        let line = text.lines().next().unwrap();
        assert!(line.starts_with(first) && line.ends_with(amount), "{lang}: {line}");
        assert!(text.lines().count() == 29 && !text.contains(['{', '}']) && !text.contains("sample."), "{lang}: {text}");
    }
}

/// Every text the process writes itself or hands to the app is there in every language, with nothing left to fill in.
#[test]
fn speaks_every_language() {
    for lang in crate::LANGS {
        let app = App::test(lang, TODAY);
        call(&app, "sample.load", json!({}));
        call(&app, "review.run", json!({}));
        let s = state(&app);
        assert_eq!(s["review"]["cards"].as_array().unwrap().len(), 4, "{lang}");
        let texts = app.env().texts;
        let delete = tools::card(&app, "subscriptions_edit", &json!({ "action": "delete", "ids": [1, 2, 3, 4, 5, 6] }), lang).unwrap();
        let clear = tools::card(&app, "subscriptions_edit", &json!({ "action": "clear_sample" }), lang).unwrap();
        let money = tools::card(&app, "subscriptions_edit", &json!({ "action": "set_currency", "currency": "GBP" }), lang).unwrap();
        let said = json!([s["subs"], s["review"], delete["title"], delete["rows"], clear["title"], clear["rows"], money["title"], money["rows"]]).to_string();
        for part in ["sample.", "sentence.", "cat.", "card.", "{n}", "{name}"] {
            assert!(!said.contains(part), "{lang}: {part} in {said}");
        }
        for (key, vars) in [
            ("pay_one", &["name", "amount"][..]),
            ("pay_many", &["name", "n", "amount"]),
            ("pay_one_plain", &["name"]),
            ("pay_many_plain", &["name", "n"]),
            ("end_one", &["name"]),
            ("end_many", &["name", "n"]),
            ("both", &["name", "n"]),
        ] {
            let text = texts.t(lang, &format!("notice.{key}"), &[]);
            assert!(vars.iter().filter(|v| **v != "n").all(|v| text.contains(&format!("{{{v}}}"))) && vars.contains(&"n") == text.contains("{n, plural"), "{lang} {key}: {text}");
        }
    }
}

#[test]
fn drops_an_answer_that_comes_too_late() {
    let app = new();
    let at = Arc::downgrade(&app);
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        let app = at.upgrade().unwrap();
        call(&app, "review.stop", json!({}));
        assert_eq!(state(&app)["review"]["running"], false);
        Ok(json!({ "value": { "overlaps": [], "cards": [] } }))
    }));
    call(&app, "sample.load", json!({}));
    assert_eq!(call(&app, "review.run", json!({})), json!({ "stopped": true }));
    assert_eq!(state(&app)["review"]["by"], Value::Null);

    let at = Arc::downgrade(&app);
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        let app = at.upgrade().unwrap();
        assert_eq!(state(&app)["review"]["running"], true);
        call(&app, "sample.clear", json!({}));
        Ok(json!({ "value": { "overlaps": [], "cards": [] } }))
    }));
    call(&app, "review.run", json!({}));
    assert_eq!((&state(&app)["review"]["by"], &state(&app)["review"]["running"]), (&Value::Null, &json!(false)));
}

#[test]
fn ends_a_job_once() {
    let job = crate::app::Job::default();
    let first = job.start();
    let second = job.start();
    assert!(job.running() && job.settle(first, || Ok(())).unwrap().is_none() && job.running());
    assert!(job.settle(second, || Ok(())).unwrap().is_some() && !job.running());
    let third = job.start();
    job.stop();
    assert!(!job.running() && job.settle(third, || Ok(())).unwrap().is_none());
}

#[test]
fn keeps_the_text_and_the_corrected_preview() {
    let app = new();
    assert_eq!(fails(&app, "find", json!({ "text": " \n" })), "error.nothing");
    let text = call(&app, "sample.text", json!({}))["text"].clone();
    let p = call(&app, "find", json!({ "text": text }))["preview"].clone();
    assert_eq!((&p["sample"], &state(&app)["draft"]["preview"], &state(&app)["draft"]["text"]), (&json!(true), &p, &text));
    assert_eq!(call(&app, "find", json!({ "text": format!("{}\n12/01 빵 1000", text.as_str().unwrap()) }))["preview"]["sample"], false);
    let kept = json!({ "rows": [{ "name": "a", "text": "1,000", "mine": 1 }] });
    call(&app, "draft.save", json!({ "text": " 글 ", "preview": kept }));
    assert_eq!(state(&app)["draft"], json!({ "text": " 글 ", "preview": kept, "finding": false }));
    call(&app, "draft.save", json!({ "text": "", "preview": null }));
    assert_eq!(state(&app)["draft"], json!({ "text": "", "preview": null, "finding": false }));
}

#[test]
fn reads_only_a_file_the_app_put_there() {
    let app = new();
    let data = app.env().data;
    std::fs::create_dir_all(&data).unwrap();
    let file = data.join("a.csv");
    std::fs::write(&file, [0xb0, 0xa1]).unwrap();
    assert_eq!(call(&app, "file.read", json!({ "path": file })), json!({ "bytes": [0xb0, 0xa1] }));
    assert!(!file.exists());
    std::fs::write(&file, vec![b'a'; 2 * 1024 * 1024 + 1]).unwrap();
    assert_eq!(fails(&app, "file.read", json!({ "path": file })), "error.file_big");
    assert_eq!(fails(&app, "file.read", json!({ "path": concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml") })), "error.file");
}

// ---------- what to stop ----------

#[test]
fn keeps_only_what_the_subscriptions_bear_out() {
    let app = eight();
    let of = |name: &str| id(&app, name);
    let (movie, play, music, cloud, drive, gym, phone, english) = (of("무비나무"), of("온플레이"), of("소리숲뮤직"), of("구름서랍"), of("모두드라이브"), of("튼튼헬스"), of("든든모바일"), of("한걸음영어"));
    answers(
        &app,
        json!({
            "overlaps": [
                { "ids": [movie, play, 999, play], "job": "영상 보기", "sentence": "둘 다 영상을 보는 곳이에요. 하나만 있어도 될까요?" },
                { "ids": [play, music], "job": "듣기", "sentence": "먼저 나온 묶음에 든 것만 남아요." },
                { "ids": [cloud, drive, phone], "job": "2개", "sentence": "2개가 겹쳐요." },
            ],
            "cards": [
                { "id": english, "sentence": "체험이 곧 끝나요. 계속 배우고 싶은가요?" },
                { "id": gym, "sentence": "1년에 660,000원이나 나가요." },
                { "id": music, "sentence": "사실이 없는 구독이에요." },
                { "id": movie, "sentence": "값이 올랐어요." },
            ],
        }),
    );
    call(&app, "review.run", json!({}));
    let s = state(&app);
    let c = &s["review"]["cards"];
    assert_eq!(s["review"]["by"], "model");
    assert_eq!(cards(&s).iter().map(|x| x.0.len()).collect::<Vec<_>>(), [1, 2, 1, 2]);
    assert_eq!((&c[0]["sentence"], &c[3]["job"]), (&json!("체험이 곧 끝나요. 계속 배우고 싶은가요?"), &json!("영상 보기")));
    assert_eq!((&c[1]["job"], &c[1]["sentence"]), (&json!("저장 공간"), &json!("하는 일이 비슷해 보여요. 하나만 있어도 되는지 살펴보세요.")));
    assert!(c[2]["sentence"].as_str().unwrap().starts_with("구독 가운데 가장 많이"));

    // One of the two is decided on: the other stands alone with its own fact and its own sentence.
    call(&app, "subs.decide", json!({ "ids": [play], "to": "keep" }));
    let s = state(&app);
    let last = s["review"]["cards"].as_array().unwrap().last().unwrap().clone();
    assert_eq!((&last["job"], &last["sentence"], &last["cut"]), (&Value::Null, &json!("값이 올랐어요."), &json!(204_000)));
    // Another first fact needs another sentence.
    call(&app, "subs.usage", json!({ "id": english, "usage": "rarely" }));
    call(&app, "subs.usage", json!({ "id": movie, "usage": "rarely" }));
    let s = state(&app);
    let all = s["review"]["cards"].as_array().unwrap();
    assert_eq!(all[0]["sentence"], "체험이 곧 끝나요. 계속 배우고 싶은가요?");
    assert!(all.last().unwrap()["sentence"].as_str().unwrap().starts_with("거의 안 쓴다고"));
    app.handle("lang_changed", &json!({ "lang": "en" })).unwrap();
    assert_ne!(state(&app)["review"]["cards"][0]["sentence"], "체험이 곧 끝나요. 계속 배우고 싶은가요?");
}

#[test]
fn sends_no_amounts_and_falls_back_when_the_shape_is_wrong() {
    let app = eight();
    let sent = Arc::new(std::sync::Mutex::new(Value::Null));
    let keep = sent.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        *lock(&keep) = p.clone();
        Ok(json!({ "value": { "overlaps": "none", "cards": [] } }))
    }));
    call(&app, "review.run", json!({}));
    assert_eq!((&state(&app)["review"]["by"], state(&app)["review"]["cards"].as_array().unwrap().len()), (&json!("rules"), 4));
    let p = lock(&sent).clone();
    let input: Value = serde_json::from_str(p["input"].as_str().unwrap()).unwrap();
    assert_eq!((&p["timeout_s"], &input["language"], input["subscriptions"].as_array().unwrap().len()), (&json!(90), &json!("ko"), 7));
    assert_eq!(input["subscriptions"][1], json!({ "id": 2, "name": "한걸음영어", "note": "", "category": "배움", "how_often": "unknown", "facts": ["trial_ending"] }));
    assert!(!p["input"].as_str().unwrap().contains("17000"));
}

#[test]
fn says_why_there_is_nothing_to_look_at() {
    let app = new();
    let why = |app: &App| state(app)["review"]["why_empty"].clone();
    one(&app, json!({ "name": "든든모바일", "amount": 48_000, "category": "telecom" }));
    assert_eq!(why(&app), "no_target");
    assert_eq!(call(&app, "review.run", json!({})), json!({}));
    let music = one(&app, json!({ "name": "소리숲뮤직", "amount": 8_900, "category": "music" }));
    assert_eq!(why(&app), Value::Null);
    call(&app, "review.run", json!({}));
    assert_eq!((why(&app), &state(&app)["review"]["fresh"]), (json!("clear"), &json!(0)));
    let gym = one(&app, json!({ "name": "튼튼헬스", "amount": 55_000, "usage": "rarely" }));
    assert_eq!((why(&app), &state(&app)["review"]["fresh"]), (Value::Null, &json!(1)));
    call(&app, "review.run", json!({}));
    call(&app, "subs.decide", json!({ "ids": [gym], "to": "to_cancel" }));
    assert_eq!(why(&app), "decided");
    call(&app, "subs.decide", json!({ "ids": [music], "to": "keep" }));
    assert_eq!(why(&app), "decided");
}

#[test]
fn asks_again_after_a_while_and_before_a_trial_ends() {
    let app = new();
    let kept = |app: &App, x: i64| {
        let c = app.db().unwrap();
        !crate::review::targets(&app.book(&c).unwrap()).iter().any(|(t, _)| t.id == x)
    };
    let trial = one(&app, json!({ "name": "한걸음영어", "amount": 14_900, "date": "2027-01-20", "trial": true }));
    let paid = one(&app, json!({ "name": "튼튼헬스", "amount": 55_000, "date": "2027-01-01" }));
    call(&app, "subs.decide", json!({ "ids": [trial, paid], "to": "keep" }));
    assert!(kept(&app, trial) && kept(&app, paid));
    at(&app, "2027-01-05");
    assert!(kept(&app, trial));
    at(&app, "2027-01-06");
    assert!(!kept(&app, trial) && kept(&app, paid));
    call(&app, "subs.decide", json!({ "ids": [trial], "to": "keep" }));
    assert!(kept(&app, trial));
    at(&app, "2027-03-28");
    assert!(kept(&app, paid));
    at(&app, "2027-03-29");
    assert!(!kept(&app, paid));
}

#[test]
fn has_no_cut_without_a_rate() {
    let app = new();
    one(&app, json!({ "name": "a", "amount": 10, "currency": "USD", "category": "video" }));
    one(&app, json!({ "name": "b", "amount": 9_000, "category": "video" }));
    call(&app, "review.run", json!({}));
    assert_eq!(state(&app)["review"]["cards"][0]["cut"], Value::Null);
    assert_eq!(call(&app, "subs.decide", json!({ "ids": [1, 2], "to": "to_cancel" }))["year"], Value::Null);
}

// ---------- notices ----------

#[test]
fn tells_each_payment_once() {
    let app = eight();
    let told = |app: &App| remind::check(app).unwrap();
    assert_eq!(told(&app), Some(("notice.pay_many", json!({ "name": "튼튼헬스", "n": 2, "amount": "86,900원" }))));
    assert_eq!(told(&app), None);
    at(&app, "2026-12-31");
    assert_eq!(told(&app), Some(("notice.pay_one", json!({ "name": "소리숲뮤직", "n": 0, "amount": "8,900원" }))));
    // The next round of the first one.
    at(&app, "2027-01-25");
    assert_eq!(told(&app).unwrap().1["name"], "든든모바일");
}

#[test]
fn leaves_the_amount_out_when_it_does_not_know_it() {
    let app = tour();
    assert_eq!(remind::check(&app).unwrap(), None);
    let app = new();
    one(&app, json!({ "name": "그림 도구", "amount": 20, "currency": "USD", "date": "2027-01-02" }));
    one(&app, json!({ "name": "조용한 것", "amount": 1_000, "date": "2027-01-02", "remind": 0 }));
    let gone = one(&app, json!({ "name": "끊은 것", "amount": 1_000, "date": "2027-01-02" }));
    call(&app, "subs.decide", json!({ "ids": [gone], "to": "cancelled" }));
    assert_eq!(remind::check(&app).unwrap(), Some(("notice.pay_one_plain", json!({ "name": "그림 도구", "n": 0 }))));
    one(&app, json!({ "name": "이용권", "amount": 1_000, "date": "2027-01-05", "autorenew": false }));
    one(&app, json!({ "name": "끝난 것", "amount": 1_000, "date": "2026-12-20", "autorenew": false }));
    assert_eq!(remind::check(&app).unwrap(), Some(("notice.end_one", json!({ "name": "이용권", "n": 0 }))));
    one(&app, json!({ "name": "이용권 둘", "amount": 1_000, "date": "2027-01-05", "autorenew": false }));
    one(&app, json!({ "name": "빵", "amount": 1_000, "date": "2027-01-04" }));
    assert_eq!(remind::check(&app).unwrap(), Some(("notice.both", json!({ "name": "빵", "n": 1 }))));
}

// ---------- the assistant's tools ----------

fn edit(app: &App, args: Value) -> Result<Value, String> {
    tools::call(app, "subscriptions_edit", &args, None, false).map(|v| v["result"].clone()).map_err(|e| e.1)
}

fn approved(app: &App, args: &Value) -> Result<Value, String> {
    let card = tools::card(app, "subscriptions_edit", args, "ko").map_err(|e| e.1)?;
    tools::call(app, "subscriptions_edit", args, Some(&card["stamp"]), false).map(|v| v["result"].clone()).map_err(|e| e.1)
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
    let r = edit(&app, json!({ "action": "set_rate", "currency": "USD", "rate": 1_400 })).unwrap();
    assert_eq!((&r["before"], &r["rate"]), (&Value::Null, &json!(1400.0)));
    assert_eq!(edit(&app, json!({ "action": "set_rate", "currency": "USD", "rate": null })).unwrap()["before"], 1400.0);
    let r = edit(&app, json!({ "action": "decide", "ids": [1], "to": "cancelled" })).unwrap();
    assert_eq!((&r["less_a_year"], &r["subs"][0]["cancelled_on"]), (&json!(216_000), &json!(TODAY)));

    for (args, says) in [
        (json!({ "action": "add", "subs": [{ "name": "a" }] }), "`amount` must be above 0"),
        (json!({ "action": "add", "subs": [{ "name": "a", "amount": 1.5 }] }), "decimals"),
        (json!({ "action": "add", "subs": [movie, { "name": "a", "amount": 1, "date": TODAY }] }), "Subscription 2: a subscription does not take `date`"),
        (json!({ "action": "add", "subs": [{ "name": "a", "amount": 1, "category": "pets" }] }), "video, music"),
        (json!({ "action": "add", "subs": [{ "name": "a", "amount": 1, "trial": true }] }), "first payment"),
        (json!({ "action": "update", "id": 1, "set": { "usage": "daily" } }), "often, sometimes"),
        (json!({ "action": "update", "id": 77, "set": { "usage": "often" } }), "No subscription 77"),
        (json!({ "action": "decide", "ids": [1], "to": "gone" }), "keep, to_cancel"),
        (json!({ "action": "set_rate", "currency": "USD" }), "needs `rate`"),
        (json!({ "action": "set_rate", "currency": "KRW", "rate": 1 }), "main currency"),
        (json!({ "action": "set_rate", "currency": "USD", "rate": 0 }), "above 0"),
        (json!({ "action": "load_sample", "id": 1 }), "does not take"),
        (json!({ "action": "clear_sample" }), "no sample"),
        (json!({ "action": "nope" }), "must be one of"),
    ] {
        let e = if says == "no sample" { approved(&app, &args) } else { edit(&app, args.clone()) }.unwrap_err();
        assert!(e.contains(says), "{args}: {e}");
    }
    assert!(!edit(&app, json!({ "action": "load_sample" })).unwrap_err().starts_with("error."));
}

#[test]
fn gives_an_assistant_the_same_numbers() {
    let app = tour();
    let r = tools::call(&app, "subscriptions_overview", &json!({}), None, false).unwrap()["result"].clone();
    assert_eq!((&r["a_month"], &r["a_year"], &r["a_month_more_after_trials"], &r["sample"]), (&json!(177_617), &json!(2_131_400), &json!(14_900), &json!(11)));
    assert_eq!((&r["next_7_days"]["count"], &r["next_7_days"]["sum"], &r["next_30_days"]["count"], &r["next_30_days"]["sum"]), (&json!(4), &json!(89_400), &json!(13), &json!(276_600)));
    assert_eq!((&r["next_12_months"][3]["sum"], &r["largest_month"], &r["saved_by_cancelling"]), (&json!(227_600), &json!("2027-01"), &json!({ "a_year": 276_000, "so_far": 46_000 })));
    assert_eq!((r["worth_a_look"].as_array().unwrap().len(), &r["overlaps"]), (4, &json!([])));
    call(&app, "review.run", json!({}));
    let r = tools::call(&app, "subscriptions_overview", &json!({}), None, false).unwrap()["result"].clone();
    assert_eq!(r["overlaps"][1], json!({ "job": "영상", "ids": [2, 4] }));

    let list = |args: Value| tools::call(&app, "subscriptions_list", &args, None, false).map(|v| v["result"].clone());
    assert_eq!(list(json!({ "status": "cancelled" })).unwrap()["subs"][0]["saved_so_far"], 46_000);
    assert_eq!(list(json!({ "category": "video", "text": "무비" })).unwrap()["subs"].as_array().unwrap().len(), 1);
    assert!(list(json!({ "status": "ended" })).unwrap_err().1.contains("to_cancel"));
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
    let card = tools::card(&app, "subscriptions_edit", &args, "ko").unwrap();
    assert_eq!((&card["title"], &card["rows"][0]["value"]), (&json!("구독 지우기"), &json!("7")));
    let named = card["rows"][1]["value"].as_str().unwrap();
    assert!(named.starts_with("튼튼헬스 · 55,000원 · 매월\n") && named.lines().count() == 6 && named.ends_with("2개 더"), "{named}");
    call(&app, "subs.usage", json!({ "id": 3, "usage": "often" }));
    let with = |stamp: &Value| tools::call(&app, "subscriptions_edit", &args, Some(stamp), false);
    assert!(with(&card["stamp"]).unwrap_err().1.contains("changed after"));
    assert_eq!(state(&app)["subs"].as_array().unwrap().len(), 8);
    assert_eq!(approved(&app, &args).unwrap()["removed"].as_array().unwrap().len(), 7);

    let to = json!({ "action": "set_currency", "currency": "USD" });
    assert_eq!(tools::card(&app, "subscriptions_edit", &to, "ko").unwrap()["rows"][1]["value"], "없어요");
    edit(&app, json!({ "action": "set_rate", "currency": "USD", "rate": 1_400.5 })).unwrap();
    let card = tools::card(&app, "subscriptions_edit", &to, "ko").unwrap();
    assert_eq!((&card["rows"][0]["value"], &card["rows"][1]["value"]), (&json!("KRW → USD"), &json!("1 USD = 1400.5 KRW")));
    assert_eq!(approved(&app, &to).unwrap()["rates_removed"][0]["currency"], "USD");
    assert_eq!(state(&app)["currency"], "USD");

    let app = tour();
    let clear = json!({ "action": "clear_sample" });
    assert_eq!(tools::card(&app, "subscriptions_edit", &clear, "ko").unwrap()["rows"][0]["value"], "11");
    assert_eq!(approved(&app, &clear).unwrap()["removed"], 11);
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let server = Server(tour());
    let list = server.handle(&json!({ "id": 1, "method": "tools/list" })).unwrap();
    let all = list["result"]["tools"].as_array().unwrap();
    assert!(all.iter().all(|t| t["ask"].is_null()));
    assert_eq!(all[2]["inputSchema"]["properties"]["action"]["enum"], json!(["add", "update", "decide", "set_currency", "set_rate", "load_sample"]));
    assert_eq!(server.call("subscriptions_edit", &json!({ "action": "delete", "ids": [1] }))["isError"], true);
    let to = |currency: &str| server.call("subscriptions_edit", &json!({ "action": "set_currency", "currency": currency }))["isError"] == true;
    assert!(!to("USD"));
    server.call("subscriptions_edit", &json!({ "action": "set_rate", "currency": "KRW", "rate": 0.0007 }));
    assert!(to("KRW"));
    assert!(server.call("subscriptions_overview", &json!({}))["content"][1]["text"].as_str().unwrap().contains("\"currency\":\"USD\""));
    assert!(server.handle(&json!({ "method": "notifications/initialized" })).is_none());
    assert_eq!(tools::list(false)[2]["ask"], json!(["delete", "set_currency", "clear_sample"]));
}

// ---------- the rest ----------

#[test]
fn answers_every_method_it_names() {
    let app = new();
    for name in crate::app::METHODS {
        if let Err(e) = app.call(name, &json!({})) {
            assert_ne!(e.0, crate::rpc::NOT_FOUND, "{name}");
        }
    }
    assert_eq!(app.call("nope", &json!({})).unwrap_err().0, crate::rpc::NOT_FOUND);
    let rev = |app: &App| call(app, "rev", json!({}))["rev"].as_i64().unwrap();
    let was = rev(&app);
    call(&app, "draft.save", json!({ "text": "글" }));
    assert_eq!(rev(&app), was);
    one(&app, json!({ "name": "a", "amount": 1 }));
    assert!(rev(&app) > was);
}

#[test]
fn reads_the_variables_of_either_app() {
    for prefix in ["TTING_TASK_MANAGER_", "TTING_OS_"] {
        let read = |key: &str| (key == format!("{prefix}PLUGIN_DB")).then(|| "file".to_string());
        assert_eq!(find_app_env("PLUGIN_DB", read).as_deref(), Some("file"));
    }
    assert_eq!(find_app_env("PLUGIN_DB", |_| Some(String::new())), None);
    assert!(crate::LANGS.iter().all(|lang| amount::CURRENCIES.contains(&amount::of_lang(lang))));
}

/// The words the plain rules look for and the sample texts of each language have to fit together.
#[test]
fn finds_the_sample_statement_by_rules_in_every_language() {
    for lang in crate::LANGS {
        let app = App::test(lang, "2026-12-29");
        let text = call(&app, "sample.text", json!({}))["text"].clone();
        let p = call(&app, "find", json!({ "text": text }))["preview"].clone();
        assert_eq!((&p["by"], &p["sample"], &p["missed"]), (&json!("rules"), &json!(true), &json!([])), "{lang}: {p}\n{text}");
        call(&app, "sample.load", json!({}));
        let look = |v: &Value, date: &str| json!([v[date], v["amount"], v["currency"], v["every"], v["unit"], v["trial"], v["was_amount"]]);
        let found: Vec<Value> = p["rows"].as_array().unwrap().iter().map(|r| look(r, "date")).collect();
        let days = ["01-01", "01-03", "01-04", "01-07", "01-12", "01-16", "01-18", "01-25"].map(|d| json!(format!("2027-{d}")));
        let subs = state(&app)["subs"].clone();
        let real: Vec<Value> = subs.as_array().unwrap().iter().filter(|x| x["status"] == "active" && days.contains(&x["next"])).map(|x| look(x, "next")).collect();
        assert_eq!(found, real, "{lang}\n{text}");
        for r in p["rows"].as_array().unwrap() {
            let name = r["name"].as_str().unwrap_or_default();
            let known = subs.as_array().unwrap().iter().any(|x| crate::finder::same(name).starts_with(&crate::finder::same(x["name"].as_str().unwrap())));
            assert!(known && name.chars().count() <= 30, "{lang}: {name}");
        }
    }
}

#[test]
fn other_plugins_get_the_payments_of_one_month_without_the_sample() {
    let app = eight();
    let month = |app: &App, month: &str| call(app, "share.month_payments", json!({ "month": month }));
    let january = month(&app, "2027-01");
    assert_eq!((&january["month"], january["rows"].as_array().unwrap().len()), (&json!("2027-01"), 8));
    let gym = id(&app, "튼튼헬스");
    assert_eq!(january["rows"][0], json!({ "id": format!("{gym}:2027-01-01"), "name": "튼튼헬스", "date": "2027-01-01", "amount": 55_000, "currency": "KRW" }));
    call(&app, "clock.set", json!({ "today": "2027-01-20" }));
    assert_eq!(month(&app, "2027-01")["rows"], january["rows"], "payments of this month that are past stay");
    call(&app, "subs.decide", json!({ "ids": [gym], "to": "cancelled" }));
    assert_eq!(month(&app, "2027-01")["rows"].as_array().unwrap().len(), 7);
    assert_eq!(month(&tour(), "2027-01")["rows"], json!([]));
    assert_eq!(fails(&app, "share.month_payments", json!({})), "bad.date");
}

#[test]
fn gives_the_same_payments_through_the_tool() {
    let app = eight();
    let given = app.handle("activate", &json!({ "host": { "data_dir": app.env().data, "db_path": app.env().db, "lang": "ko" } })).unwrap();
    for name in tools::GIVES {
        assert!(given["methods"].as_array().unwrap().contains(&json!(name)), "{name}");
        let tool = given["tools"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
    }
    let january = call(&app, "subscriptions_month_payments", json!({ "month": "2027-01" }));
    assert_eq!(january["result"], call(&app, "share.month_payments", json!({ "month": "2027-01" })));
    assert_eq!((january["result"]["rows"].as_array().unwrap().len(), &january["summary"]), (8, &json!("8 payments in 2027-01.")));
    assert_eq!(call(&tour(), "subscriptions_month_payments", json!({ "month": "2027-01" }))["result"]["rows"], json!([]));
    for args in [json!({}), json!({ "month": "1월" })] {
        assert_eq!(fails(&app, "subscriptions_month_payments", args), "`month` must be YYYY-MM");
    }
}
