//! What the ledger gives other plugins.
use super::*;
use crate::tools;

fn month(app: &Arc<App>, month: &str) -> (i64, i64) {
    let v = call(app, "share.month_sales", json!({ "month": month }));
    (v["count"].as_i64().unwrap(), v["supply"].as_i64().unwrap())
}

fn owed(app: &Arc<App>, day: &str) -> Value {
    let v = call(app, "share.receivables", json!({ "day": day }));
    json!(v["rows"].as_array().unwrap().iter().map(|r| json!([r["name"], r["balance"], r["oldest"]])).collect::<Vec<_>>())
}

#[test]
fn a_month_of_sales_is_without_tax_and_without_returns() {
    let app = ko();
    let a = customer(&app, json!({ "name": "달빛 상회" }));
    sell(&app, a, "2026-11-30", json!([line("컵", 10, 10_000)]));
    let sold = sell(&app, a, "2026-12-01", json!([line("컵", 20, 10_000)]));
    let back = call(&app, "sale.save", json!({ "customer_id": a, "date": "2026-12-05", "origin_id": sold, "lines": [line("컵", -5, 10_000)], "allow_over": true }));
    assert!(back["id"].is_i64(), "{back}");
    assert_eq!((month(&app, "2026-11"), month(&app, "2026-12"), month(&app, "2026-10")), ((1, 100_000), (2, 150_000), (0, 0)));
    assert_eq!(call(&app, "share.month_sales", json!({ "month": "2026-12" })), json!({ "month": "2026-12", "currency": "KRW", "until": TODAY, "count": 2, "supply": 150_000 }));
    assert_eq!(fail(&app, "share.month_sales", json!({ "month": "12월" })), "bad.date");
}

#[test]
fn balances_are_those_of_the_day() {
    let app = ko();
    let (a, b, c) = (customer(&app, json!({ "name": "달빛 상회", "phone": "02-000-0000" })), customer(&app, json!({ "name": "구름 문구" })), customer(&app, json!({ "name": "바람 식당" })));
    sell(&app, a, "2026-10-10", json!([line("컵", 10, 10_000)]));
    sell(&app, a, "2026-11-20", json!([line("컵", 20, 10_000)]));
    pay(&app, a, "2026-11-25", 110_000);
    pay(&app, a, "2026-12-03", 220_000);
    pay(&app, b, "2026-11-28", 50_000);
    sell(&app, c, "2026-12-10", json!([line("컵", 1, 10_000)]));
    assert_eq!(owed(&app, "2026-10-31"), json!([["달빛 상회", 110_000, "2026-10-10"]]));
    assert_eq!(owed(&app, "2026-11-30"), json!([["달빛 상회", 220_000, "2026-11-20"], ["구름 문구", -50_000, null]]), "with tax, and the money of December is not in it");
    assert_eq!(owed(&app, TODAY), json!([["바람 식당", 11_000, "2026-12-10"], ["구름 문구", -50_000, null]]));
    assert!(!call(&app, "share.receivables", json!({ "day": TODAY })).to_string().contains("02-000"));
    assert_eq!(fail(&app, "share.receivables", json!({})), "bad.date");
}

#[test]
fn the_sample_is_given_to_nobody() {
    let app = ko();
    call(&app, "sample.load", json!({}));
    assert_eq!((month(&app, "2026-12"), owed(&app, TODAY)), ((0, 0), json!([])));
    let a = customer(&app, json!({ "name": "달빛 상회" }));
    sell(&app, a, "2026-12-01", json!([line("컵", 1, 10_000)]));
    assert_eq!((month(&app, "2026-12"), owed(&app, TODAY)), ((1, 10_000), json!([["달빛 상회", 11_000, "2026-12-01"]])));
}

#[test]
fn gives_the_same_through_the_tools() {
    let app = ko();
    call(&app, "sample.load", json!({}));
    let a = customer(&app, json!({ "name": "달빛 상회" }));
    sell(&app, a, "2026-12-01", json!([line("컵", 2, 10_000)]));
    let given = app.handle("activate", &json!({ "host": { "data_dir": app.env().data, "db_path": app.env().db, "lang": "ko", "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    for (name, old, args, says) in [
        ("sales_ledger_month_sales", "share.month_sales", json!({ "month": "2026-12" }), "20,000"),
        ("sales_ledger_owed_on_day", "share.receivables", json!({ "day": TODAY }), "1 customers"),
    ] {
        assert!(tools::GIVES.contains(&name) && given["methods"].as_array().unwrap().contains(&json!(name)), "{name}");
        let tool = given["tools"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap();
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
        let found = call(&app, name, args.clone());
        assert_eq!(found["result"], call(&app, old, args), "{name}");
        assert!(found["summary"].as_str().unwrap().contains(says), "{found}");
        assert!(fail(&app, name, json!({ "customer": a })).contains("does not take `customer`"), "{name}");
        assert!(fail(&app, name, json!({})).contains("needs `"), "{name}");
    }
    assert_eq!(call(&app, "sales_ledger_owed_on_day", json!({ "day": TODAY }))["result"]["rows"][0]["balance"], 22_000);
    // A currency with cents tells the smallest unit from the usual one.
    let us = App::test("en", TODAY);
    let b = customer(&us, json!({ "name": "Moonlight" }));
    sell(&us, b, "2026-12-01", json!([line("Cup", 2, 1_250)]));
    for (name, old, args) in [("sales_ledger_month_sales", "share.month_sales", json!({ "month": "2026-12" })), ("sales_ledger_owed_on_day", "share.receivables", json!({ "day": TODAY }))] {
        let found = call(&us, name, args.clone())["result"].clone();
        assert_eq!((&found, &found["currency"]), (&call(&us, old, args), &json!("USD")), "{name}");
    }
    assert_eq!(fail(&app, "sales_ledger_month_sales", json!({ "month": "12월" })), "`month` must be YYYY-MM");
    assert_eq!(fail(&app, "sales_ledger_owed_on_day", json!({ "day": "어제" })), "`day` must be a day as YYYY-MM-DD");
}
