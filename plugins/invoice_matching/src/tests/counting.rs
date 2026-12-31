//! The table of the rules of counting, row by row.
use super::{call, codes, get, head, invoice, limits, lines, matched, notes, open, order};
use crate::compare::real_price;
use crate::dates::{self, Order};
use crate::model::{Line, product};
use crate::num::{self, Dec, beyond, convert, money, money_text, percent, read, slack};
use plugin_kit::serde_json::json;

fn d(t: &str) -> Dec {
    Dec::of(t).unwrap()
}

#[test]
fn a_line_is_price_times_quantity_less_the_discount() {
    let net = |p: &str, q: &str, off| product(Some(d(p)), Some(d(q)), off, "USD");
    assert_eq!(net("0.48", "25", None), Some(1200));
    assert_eq!(net("10.00", "3", Some(250)), Some(2750));
    assert_eq!(product(None, Some(d("3")), None, "USD"), None);
    assert_eq!(Line { amount: Some(777), price: Some(d("1")), qty: Some(d("2")), ..Line::default() }.net("USD"), Some(777));
    assert_eq!([5162, 1200, 19058, 2978, 7544].iter().sum::<i64>(), 35942);
}

#[test]
fn rounding_is_half_the_last_place_of_the_price() {
    assert_eq!(slack(Some(d("18.30")), Some(d("100"))), d("0.5"));
    assert_eq!(slack(Some(d("18.11")), Some(d("-60"))), d("0.3"));
    assert!(slack(Some(d("3600")), Some(d("100"))).is_zero());
}

#[test]
fn a_line_that_does_not_add_up_is_said() {
    let app = open();
    order(&app, "A-1", "USD", &[("Rope", "10", "PC", "5.00")]);
    let v = invoice(&app, "S-1", "A-1", "USD", json!([{ "text": "Rope", "qty": "10", "unit": "PC", "price": "5.00", "amount": "49.00" }]), "49.00");
    assert_eq!(codes(&v), ["line_sum"]);
}

#[test]
fn sums_are_checked_only_when_both_sides_are_there() {
    let app = open();
    order(&app, "A-1", "JPY", &[("Shaft", "1", "PC", "458230")]);
    let of = |number: &str, subtotal: &str, tax: &str, total: &str| {
        let set = json!({ "number": number, "supplier": "Tidemark Chandlers", "order_no": "A-1", "issued": "2026-07-13", "currency": "JPY", "subtotal": subtotal, "tax": tax, "total": total });
        let v = call(&app, "invoice.save", json!({ "set": set, "lines": [{ "text": "Shaft", "qty": "1", "unit": "PC", "price": "458230" }], "dry": true }))["invoice"].clone();
        codes(&v)
    };
    assert!(of("1", "458230", "", "458230").is_empty());
    assert!(of("2", "", "", "458230").is_empty());
    assert!(of("3", "457850", "", "457850").contains(&"sum_lines".to_string()));
    assert!(of("4", "458230", "", "458000").contains(&"maybe_tax".to_string()));
    assert!(of("5", "458230", "100", "458000").contains(&"sum_total".to_string()));
}

#[test]
fn the_real_price_counts_charges_and_discounts() {
    let l = |p: &str, q: &str, amount| Line { price: Some(d(p)), qty: Some(d(q)), amount: Some(amount), ..Line::default() };
    assert_eq!(real_price(&l("55.40", "4", 27160), d("55.38"), "USD"), Some(d("67.90")));
    assert_eq!(real_price(&l("18.30", "100", 182_980), d("18.30"), "USD"), Some(d("18.30")));
    assert_eq!(real_price(&l("18.30", "0", 100), d("18.30"), "USD"), None);
}

#[test]
fn percent_of_a_price_and_its_limit() {
    let over = |new: &str, old: &str| percent(d(new).sub(d(old)).unwrap(), d(old)).unwrap().to_string();
    assert_eq!(over("67.90", "55.38"), "22.61");
    assert_eq!(d(&over("41.00", "40.00")), d("2.5"));
    assert_eq!(d(&over("14.70", "14.00")), d("5"));
    assert!(!beyond(d("0.80"), d("40"), d("2")));
    assert!(beyond(d("0.81"), d("40"), d("2")));
}

#[test]
fn price_limit_in_an_invoice() {
    let app = open();
    limits(&app, "2", "percent", "100", "0");
    order(&app, "A-1", "USD", &[("Pump", "1", "PC", "40.00"), ("Gift", "1", "PC", "0"), ("Open", "1", "PC", "")]);
    let try_it = |a: &str, b: &str, c: &str| {
        let sum = d(a).add(d(b)).unwrap().add(d(c)).unwrap().to_string();
        let v = invoice(&app, "1", "A-1", "USD", lines(&[("Pump", "1", "PC", a), ("Gift", "1", "PC", b), ("Open", "1", "PC", c)]), &sum);
        call(&app, "invoice.delete", json!({ "id": v["id"] }));
        v
    };
    let v = try_it("41.00", "0", "9.00");
    assert_eq!((v["lines"][0]["ok"].as_bool(), v["lines"][0]["percent"].as_str()), (Some(false), Some("2.5")));
    assert_eq!((v["lines"][1]["ok"].as_bool(), v["lines"][2]["why"].to_string()), (Some(true), "[]".into()));
    assert_eq!(try_it("40.80", "0", "0")["lines"][0]["ok"], true);
    let cheap = try_it("30.00", "0", "0");
    assert_eq!((cheap["lines"][0]["ok"].as_bool(), cheap["lines"][0]["diff"].as_str()), (Some(true), Some("-10.00")));
    assert!(codes(&try_it("40.00", "1.00", "0")).contains(&"line_price_new".to_string()));
}

#[test]
fn quantity_adds_up_over_invoices() {
    let app = open();
    let o = order(&app, "A-1", "USD", &[("Filter", "100", "PC", "42.00")]);
    let first = invoice(&app, "1", "A-1", "USD", lines(&[("Filter", "60", "PC", "42.00")]), "2520.00");
    assert_eq!((first["result"].as_str(), notes(&first).contains(&"partial".to_string()), first["lines"][0]["left"].as_str()), (Some("ok"), true, Some("40")));
    let second = invoice(&app, "2", "A-1", "USD", lines(&[("Filter", "50", "PC", "42.00")]), "2100.00");
    let why = second["reasons"].as_array().unwrap().iter().find(|r| r["code"] == "line_qty").unwrap();
    assert_eq!((why["vars"]["qty"].as_str(), second["lines"][0]["billed_before"].as_str()), (Some("10"), Some("60")));
    assert_eq!(head(&second, "total")["diff"], "420.00");
    // The later one goes, and nothing about the earlier one was touched by it.
    assert_eq!(get(&app, &first["id"])["result"], "ok");
    call(&app, "invoice.decide", json!({ "id": first["id"], "state": "rejected", "opinion": "x" }));
    assert_eq!(get(&app, &second["id"])["result"], "ok");
    assert_eq!(call(&app, "order.get", json!({ "id": o["id"] }))["lines"][0]["billed"], "50");
}

#[test]
fn received_is_compared_only_when_known() {
    let app = open();
    let o = order(&app, "A-1", "USD", &[("Valve", "4", "PC", "5.00")]);
    let v = invoice(&app, "1", "A-1", "USD", lines(&[("Valve", "4", "PC", "5.00")]), "20.00");
    assert_eq!(v["result"], "ok");
    call(&app, "order.received", json!({ "id": o["id"], "rows": [{ "line": o["lines"][0]["id"], "received": "0" }] }));
    let v = get(&app, &v["id"]);
    assert_eq!((v["result"].as_str(), codes(&v)), (Some("look"), vec!["line_received".to_string()]));
}

#[test]
fn a_line_billed_in_parts_goes_over_with_the_third() {
    let app = open();
    limits(&app, "10", "both", "15", "500");
    order(&app, "A-1", "USD", &[("Paint", "1000", "L", "10.00")]);
    let part = |n: &str, qty: &str, total: &str| invoice(&app, n, "A-1", "USD", lines(&[("Paint", qty, "L", "10.80")]), total);
    assert_eq!(part("1", "800", "8640.00")["result"], "ok");
    assert_eq!(part("2", "100", "1080.00")["result"], "ok");
    let third = part("3", "200", "2160.00");
    let over = third["reasons"].as_array().unwrap().iter().find(|r| r["code"] == "line_amount").unwrap().clone();
    assert_eq!((over["vars"]["amount"].as_str(), third["result"].as_str()), (Some("1880.00"), Some("look")));
}

#[test]
fn rounding_is_no_excess_even_without_a_limit() {
    let app = open();
    limits(&app, "0", "both", "0", "0");
    order(&app, "A-1", "USD", &[("Bolt", "100", "PC", "18.30")]);
    let v = invoice(&app, "1", "A-1", "USD", json!([{ "text": "Bolt", "qty": "100", "unit": "PC", "price": "18.30", "amount": "1830.20" }]), "1830.20");
    assert_eq!((v["result"].as_str(), codes(&v)), (Some("ok"), vec![]));
}

#[test]
fn a_money_limit_needs_a_rate_in_another_currency() {
    let app = open();
    limits(&app, "100", "both", "50", "1");
    order(&app, "A-1", "JPY", &[("Shaft", "1", "PC", "10000")]);
    let v = invoice(&app, "1", "A-1", "JPY", lines(&[("Shaft", "1", "PC", "11000")]), "11000");
    assert_eq!(v["result"], "ok");
    assert!(notes(&v).contains(&"percent_only".to_string()));
    let v = call(&app, "invoice.save", json!({ "id": v["id"], "rev": v["rev"], "set": { "rate": "0.0064" } }))["invoice"].clone();
    assert_eq!(v["result"], "look");
}

#[test]
fn money_goes_into_the_base_currency_and_adds_up() {
    assert_eq!(convert(458_230, "JPY", d("0.0064"), "USD"), Some(293_267));
    let app = open();
    let rows = json!([{ "text": "a", "amount": "100", "kind": "port" }, { "text": "b", "amount": "100", "kind": "port" }, { "text": "c", "amount": "101", "kind": "agency" }]);
    let set = json!({ "number": "1", "mode": "cost", "currency": "JPY", "rate": "0.00333", "total": "301", "ship": "Lanternfish" });
    let v = call(&app, "invoice.save", json!({ "set": set, "lines": rows }))["invoice"].clone();
    assert_eq!(v["base_total"], "1.00");
    let parts: i64 = v["cost"].as_array().unwrap().iter().map(|x| money(read(x["now"].as_str().unwrap()).unwrap(), "USD").unwrap()).sum();
    assert_eq!(parts, 100);
    for bad in ["0", "-1"] {
        assert_eq!(super::fails(&app, "invoice.save", json!({ "id": v["id"], "set": { "rate": bad } })), "error.rate");
    }
    let list = call(&app, "invoices", json!({}));
    assert_eq!(list["no_rate"], 0);
    call(&app, "invoice.save", json!({ "id": v["id"], "set": { "rate": "" } }));
    assert_eq!(call(&app, "invoices", json!({}))["no_rate"], 1);
}

#[test]
fn due_dates_follow_the_terms() {
    let due = |d: &str, t: &str| dates::due(d, t);
    assert_eq!(due("2026-07-13", "45").as_deref(), Some("2026-08-27"));
    assert_eq!(due("2026-04-21", "30").as_deref(), Some("2026-05-21"));
    assert_eq!(due("2027-01-31", "30").as_deref(), Some("2027-03-02"));
    assert_eq!(due("2026-07-13", "0").as_deref(), Some("2026-07-13"));
    let eom = dates::terms_text("30 days EOM").unwrap();
    assert_eq!(due("2026-07-13", &eom).as_deref(), Some("2026-08-31"));
    assert_eq!(due("", "30"), None);
    let day = |t: &str| dates::of(t).unwrap();
    assert_eq!((dates::left("2026-07-12", day("2026-07-13")), dates::left("2026-07-13", day("2026-07-13"))), (Some(-1), Some(0)));
}

#[test]
fn numbers_and_dates_are_read_in_both_styles() {
    let n = |t: &str| read(t).map(|s| s.value.trim().to_string());
    assert_eq!(n("1,234.50").as_deref(), Some("1234.5"));
    assert_eq!(n("1.234,50").as_deref(), Some("1234.5"));
    assert_eq!(n("(120.00)").as_deref(), Some("-120"));
    assert_eq!(n("-120.00").as_deref(), Some("-120"));
    assert_eq!(n("1,234").as_deref(), Some("1234"));
    assert_eq!(n("abc"), None);
    let day = |t: &str, o| dates::read(t, o).map(|(d, unclear)| (dates::iso(d), unclear));
    for t in ["2026-07-13", "13 Jul 2026", "2026년 7월 13일", "13/07/26"] {
        assert_eq!(day(t, None), Some(("2026-07-13".into(), false)), "{t}");
    }
    assert_eq!(day("10-07-2026", None), Some(("2026-07-10".into(), true)));
    assert_eq!(day("10-07-2026", Some(Order::Mdy)), Some(("2026-10-07".into(), false)));
    assert_eq!(day("30 Feb 2026", None), None);
    assert_eq!(day("가나다라마바사아", None), None);
    assert_eq!(day("éééé", None), None);
}

#[test]
fn numbers_too_large_are_refused_and_nothing_breaks() {
    let app = open();
    let big = "9".repeat(60);
    for field in ["total", "tax", "rate", "subtotal"] {
        super::fails(&app, "invoice.save", json!({ "set": { "currency": "USD", field: big } }));
    }
    for field in ["qty", "price", "amount", "discount"] {
        super::fails(&app, "invoice.save", json!({ "set": { "currency": "USD" }, "lines": [{ "text": "x", field: big }] }));
    }
    let top = "999999999999";
    let v = call(&app, "invoice.save", json!({ "set": { "currency": "KWD", "mode": "cost", "rate": "1000" }, "lines": [{ "text": "x", "qty": "99999999", "price": "99999999" }, { "text": "y", "qty": "99999999", "price": "99999999" }], "dry": true }));
    assert!(v["invoice"].is_object());
    assert_eq!(d(&"9".repeat(30)).mul(d(top)), None);
    assert_eq!(money_text(i128::MAX, "USD").len(), 40);
    assert_eq!(num::read(&"1".repeat(400)).map(|_| ()), None);
}

#[test]
fn drift_of_a_supplier() {
    let app = open();
    limits(&app, "5", "percent", "5", "0");
    order(&app, "A-1", "USD", &[("Service", "100", "PC", "1500.00")]);
    for n in 1..=6 {
        let v = invoice(&app, &format!("D-{n}"), "A-1", "USD", lines(&[("Service", "1", "PC", "1527.00")]), "1527.00");
        // Six the same on one day would look like one that came twice.
        let v = call(&app, "invoice.save", json!({ "id": v["id"], "set": { "issued": dates::iso(dates::today() - chrono::Days::new(n)) } }))["invoice"].clone();
        assert_eq!(v["result"], "ok", "{:?}", codes(&v));
    }
    let row = call(&app, "suppliers", json!({ "q": "" }))["rows"][0].clone();
    assert_eq!((row["drift"][0]["amount"].as_str(), row["drift"][0]["percent"].as_str(), row["flag"].as_bool()), (Some("162.00"), Some("1.8"), Some(true)));
}

#[test]
fn money_back_is_taken_off_and_not_called_too_much() {
    let app = open();
    let o = order(&app, "A-1", "USD", &[("Filter", "100", "PC", "42.00")]);
    invoice(&app, "1", "A-1", "USD", lines(&[("Filter", "100", "PC", "42.00")]), "4200.00");
    let back = invoice(&app, "2", "A-1", "USD", lines(&[("Filter", "-10", "PC", "42.00")]), "-420.00");
    assert_eq!((back["result"].as_str(), back["refund"].as_bool(), matched(&back)), (Some("ok"), Some(true), (1, 1)));
    assert_eq!(call(&app, "order.get", json!({ "id": o["id"] }))["lines"][0]["billed"], "90");
}
