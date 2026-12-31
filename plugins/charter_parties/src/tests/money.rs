//! Every example of the rules of calculation.
use crate::cargo::{self, share, starts};
use crate::clock;
use crate::doc;
use crate::hire::{Hire, Rules};
use crate::num::{Frac, dec};
use crate::period::{self, span};
use plugin_kit::serde_json::{Value, json};

fn tc(v: Value) -> Value {
    let mut bad = vec![];
    let d = doc::whole("tc", &v, &mut bad);
    assert!(bad.is_empty(), "{bad:?}");
    d
}

fn at(s: &str) -> i64 {
    clock::stamp(s).or_else(|| clock::day(s).map(clock::start_of)).unwrap()
}

fn show(m: Option<i64>) -> String {
    m.map(clock::show).unwrap_or_default()
}

const RULES: Rules = Rules { whole_month: true, soon: 3 };

/// The installments of terms that run from one moment to another.
fn turns(from: &str, to: &str, more: Value) -> Vec<Value> {
    let mut v = json!({ "delivery": { "act": from }, "redelivery": { "est": to }, "cycle": "365" });
    for (k, x) in more.as_object().unwrap() {
        v[k] = x.clone();
    }
    let d = tc(v);
    let h = Hire::new(&d, &span(&d), RULES);
    assert_eq!(h.why, None);
    let all: Vec<Value> = (0..h.turns.len()).map(|n| h.turn(n, &[])).collect();
    all.iter().enumerate().for_each(|(n, t)| assert_eq!(json!(h.total(n, None, &[])), t["total"]));
    all
}

fn one(from: &str, to: &str, more: Value) -> Value {
    let all = turns(from, to, more);
    assert_eq!(all.len(), 1);
    all[0].clone()
}

fn flat(rate: &str, unit: &str) -> Value {
    json!([{ "id": "h1", "rate": rate, "unit": unit }])
}

#[test]
fn months_end_on_the_last_day_there_is() {
    let add = |s: &str, n: u32| clock::show(clock::add_months(at(s), n));
    assert_eq!(add("2017-07-21", 5), "2017-12-21 00:00");
    assert_eq!(add("2027-01-31", 1), "2027-02-28 00:00");
    assert_eq!(add("2028-01-31", 1), "2028-02-29 00:00");
    assert_eq!(add("2028-02-29", 12), "2029-02-28 00:00");
    assert_eq!(add("2027-01-31", 2), "2027-03-31 00:00");
}

#[test]
fn first_and_last_redelivery() {
    let s = |period: Value| span(&tc(json!({ "delivery": { "act": "2017-07-21 00:00" }, "period": period })));
    let plain = s(json!({ "min": "5", "max": "6" }));
    assert_eq!((show(plain.first), show(plain.last)), ("2017-12-21 00:00".into(), "2018-01-21 00:00".into()));
    let wide = s(json!({ "min": "5", "max": "6", "less": "15", "more": "15" }));
    assert_eq!((show(wide.first), show(wide.last)), ("2017-12-06 00:00".into(), "2018-02-05 00:00".into()));
    assert_eq!(s(json!({ "min": "5", "max": "0" })).last, None);
    assert_eq!(show(s(json!({ "min": "3", "min_unit": "day", "less": "10", "max": "6" })).first), "2017-07-21 00:00");
    let kept = s(json!({ "min": "5", "max": "6", "last": "2018-03-01 12:00", "last_lock": true }));
    assert_eq!(show(kept.last), "2018-03-01 12:00");
    assert_eq!(span(&tc(json!({ "period": { "min": "5", "max": "6" } }))).first, None);
}

#[test]
fn estimated_redelivery_by_every_basis() {
    let s = |basis: &str, days: Value| span(&tc(json!({ "delivery": { "act": "2017-07-21 00:00" }, "period": { "min": "5", "max": "6", "less": "2", "more": "3", "basis": basis, "basis_days": days } })));
    assert_eq!(show(s("min", Value::Null).est), "2017-12-19 00:00");
    assert_eq!(show(s("min_net", Value::Null).est), "2017-12-21 00:00");
    assert_eq!(show(s("max", Value::Null).est), "2018-01-24 00:00");
    assert_eq!(show(s("custom", json!("365")).est), "2018-07-21 00:00");
    let mid = span(&tc(json!({ "delivery": { "act": "2017-07-21 00:00" }, "period": { "min": "5", "max": "6", "basis": "mid" } })));
    assert_eq!(show(mid.est), "2018-01-05 12:00");
    assert!(s("option", Value::Null).why.is_some());
}

#[test]
fn hours_between_what_was_planned_and_what_came() {
    let d = tc(json!({ "delivery": { "act": "2024-01-01 00:00" }, "redelivery": { "est": "2025-01-02 00:00", "act": "2024-11-11 00:00" } }));
    assert_eq!(period::json(&d, &span(&d))["diff"]["redelivery"], "1248.00");
    let late = tc(json!({ "delivery": { "act": "2024-01-01 00:00" }, "redelivery": { "est": "2025-01-02 00:00", "act": "2025-01-03 06:00" } }));
    assert_eq!(period::json(&late, &span(&late))["diff"]["redelivery"], "-30.00");
}

#[test]
fn hire_rows_reach_the_last_redelivery_and_follow_the_delivery() {
    let d = |act: &str| tc(json!({ "delivery": { "act": act }, "period": { "min": "5", "max": "6" }, "hire": flat("10000", "day") }));
    let first = d("2017-07-21 00:00");
    let j = period::json(&first, &span(&first));
    assert_eq!(j["hire"]["h1"]["days"], "184");
    assert_eq!(j["hire"]["h1"]["to"], "2018-01-21 00:00");
    let later = d("2017-07-21 12:00");
    assert_eq!(period::json(&later, &span(&later))["hire"]["h1"]["from"], "2017-07-21 12:00");
    let own = tc(json!({ "delivery": { "act": "2017-07-21 00:00" }, "redelivery": { "est": "2017-08-01 00:00" }, "hire": [{ "id": "h1", "rate": "1", "from": "2017-07-22 00:00", "own_from": true }] }));
    assert_eq!(period::json(&own, &span(&own))["hire"]["h1"]["note"], "differs");
}

#[test]
fn installments_of_a_number_of_days() {
    let all = turns("2017-07-21 00:00", "2018-01-21 00:00", json!({ "cycle": "15", "hire": flat("10000", "day"), "comms": [{ "id": "c1", "rate": "2.5" }] }));
    assert_eq!((all.len(), &all[12]["days"]), (13, &json!("4")));
    let sum = |key: &str| all.iter().map(|t| crate::num::minor(t[key].as_str().unwrap(), 2).unwrap()).sum::<i128>();
    assert_eq!((sum("hire"), sum("total")), (184_000_000, 179_400_000));
}

#[test]
fn installments_of_a_month() {
    let from = |more: Value| turns("2027-01-31 06:00", "2027-05-31 06:00", more).iter().map(|t| t["from"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(from(json!({ "cycle": "month", "hire": flat("1", "day") })), ["2027-01-31 06:00", "2027-02-28 06:00", "2027-03-31 06:00", "2027-04-30 06:00"]);
    assert_eq!(from(json!({ "cycle": "month", "natural": true, "hire": flat("1", "day") }))[..4], ["2027-01-31 06:00", "2027-02-01 00:00", "2027-03-01 00:00", "2027-04-01 00:00"]);
    let full = turns("2027-01-01 00:00", "2027-02-10 00:00", json!({ "cycle": "month", "natural": true, "hire": flat("1", "day") }));
    assert_eq!(full[0]["to"], "2027-02-01 00:00");
}

#[test]
fn due_at_the_start_in_advance_and_at_the_end_in_arrears() {
    let due = |advance: bool| turns("2026-11-18 06:00", "2027-04-18 06:00", json!({ "cycle": "15", "advance": advance, "hire": flat("1", "day") }))[3]["due"].clone();
    assert_eq!((due(true), due(false)), (json!("2027-01-02 06:00"), json!("2027-01-17 06:00")));
}

/// 13.041667 days.
const SHORT: (&str, &str) = ("2027-03-01 00:00", "2027-03-14 01:00");

#[test]
fn hire_by_the_day() {
    assert_eq!(one(SHORT.0, SHORT.1, json!({ "hire": flat("8000", "day") }))["hire"], "104333.33");
    assert_eq!(one(SHORT.0, SHORT.1, json!({ "hire": flat("0", "day") }))["hire"], "0.00");
    let open = one(SHORT.0, SHORT.1, json!({ "hire": [{ "id": "h1", "rate": null }] }));
    assert_eq!((&open["total"], &open["warn"][0]["key"]), (&Value::Null, &json!("rate_open")));
}

#[test]
fn hire_and_extras_by_the_month() {
    assert_eq!(one("2021-02-28 12:45", "2021-03-31 12:45", json!({ "hire": flat("1062500", "month") }))["hire"], "1064221.36");
    for (from, to, want) in [
        ("2023-02-01 00:00", "2023-03-04 00:00", "1645.16"),
        ("2023-02-04 00:00", "2023-03-04 00:00", "1500.00"),
        ("2024-02-28 03:00", "2024-03-28 03:00", "1500.00"),
        ("2023-02-28 03:00", "2023-03-29 03:00", "1407.76"),
    ] {
        let t = one(from, to, json!({ "hire": flat("0", "day"), "extras": [{ "id": "x1", "unit": "month", "amount": "1500" }] }));
        assert_eq!(t["extra"], want, "{from}");
    }
}

#[test]
fn whole_months_can_be_counted_by_their_days() {
    let d = tc(json!({ "delivery": { "act": "2023-02-04 00:00" }, "redelivery": { "est": "2023-03-04 00:00" }, "cycle": "365", "hire": flat("1500", "month") }));
    let t = Hire::new(&d, &span(&d), Rules { whole_month: false, soon: 3 }).turn(0, &[]);
    // 25 of 28 days and 3 of 31.
    assert_eq!(t["hire"], "1484.45");
}

#[test]
fn extras_by_thirty_days_and_by_the_average_month() {
    let extra = |from: &str, to: &str, unit: &str| one(from, to, json!({ "hire": flat("0", "day"), "extras": [{ "id": "x1", "unit": unit, "amount": "1500" }] }))["extra"].clone();
    assert_eq!(extra(SHORT.0, SHORT.1, "per30"), "652.08");
    assert_eq!(extra("2027-03-01 00:00", "2027-04-01 00:00", "per30"), "1550.00");
    assert_eq!(extra("2027-03-01 00:00", "2027-04-01 00:00", "average"), "1528.77");
    assert_eq!(extra("2027-12-20 00:00", "2028-01-20 00:00", "average"), "1526.21");
}

#[test]
fn a_rate_that_changes_within_an_installment() {
    let rows = json!([
        { "id": "h1", "rate": "10000", "to": "2027-03-09 12:00", "own_to": true },
        { "id": "h2", "rate": "12000", "from": "2027-03-09 12:00", "own_from": true },
    ]);
    let t = |comm: Value| one("2027-03-01 00:00", "2027-03-16 00:00", json!({ "hire": rows, "comms": [comm] }));
    let whole = t(json!({ "id": "c1", "rate": "2.5" }));
    assert_eq!((&whole["hire"], &whole["comm"]), (&json!("163000.00"), &json!("-4075.00")));
    assert_eq!(t(json!({ "id": "c1", "rate": "2.5", "from": "2027-03-09 12:00" }))["comm"], "-1950.00");
}

#[test]
fn days_without_a_hire_row_count_nothing_and_are_told() {
    let rows = json!([
        { "id": "h1", "rate": "100", "to": "2027-03-05 00:00", "own_to": true },
        { "id": "h2", "rate": "100", "from": "2027-03-07 00:00", "own_from": true },
    ]);
    let t = one("2027-03-01 00:00", "2027-03-16 00:00", json!({ "hire": rows }));
    assert_eq!((&t["hire"], &t["warn"][0]["key"], &t["warn"][0]["days"]), (&json!("1300.00"), &json!("no_line"), &json!("2")));
}

#[test]
fn a_last_installment_with_fuel_that_goes_back() {
    let more = json!({
        "hire": flat("8000", "day"), "comms": [{ "id": "c1", "rate": "1.25" }], "extras": [{ "id": "x1", "unit": "per30", "amount": "1500" }, { "id": "x2", "unit": "lump", "amount": "3400" }],
        "fuels": [{ "id": "f1", "name": "VLSFO", "red_est": "1", "red_act": "1640.33", "red_price": "500" }],
    });
    let t = one(SHORT.0, SHORT.1, more);
    assert_eq!((&t["comm"], &t["extra"], &t["fuel"], &t["total"]), (&json!("-1304.17"), &json!("4052.08"), &json!("-820165.00"), &json!("-713083.76")));
}

#[test]
fn a_commission_that_is_paid_apart_is_not_in_the_total() {
    let t = one("2027-03-01 00:00", "2027-03-11 00:00", json!({ "hire": flat("1000", "day"), "comms": [{ "id": "c1", "rate": "5", "how": "apart" }, { "id": "c2", "rate": "10", "unit": "day" }] }));
    assert_eq!((&t["total"], &t["comm"], &t["apart"]), (&json!("9900.00"), &json!("-100.00"), &json!("500.00")));
}

#[test]
fn a_gap_after_the_last_hire_row() {
    let d = tc(json!({ "delivery": { "act": "2017-07-21 00:00" }, "redelivery": { "proj": "2018-07-21 00:00" }, "hire": [{ "id": "h1", "rate": "1", "to": "2018-01-21 00:00", "own_to": true }] }));
    let h = Hire::new(&d, &span(&d), RULES);
    let j = h.json(&[], &[]);
    assert_eq!((&j["gap"]["days"], h.turns.last().map(|t| clock::show(t.1))), (&json!("181"), Some("2018-01-21 00:00".into())));
}

#[test]
fn days_of_notices() {
    let notices = |follow: &str| {
        let rows: Vec<Value> = [20, 10, 5, 3, 2, 1].iter().enumerate().map(|(i, n)| json!({ "id": format!("n{i}"), "at": "redelivery", "days": n })).collect();
        let d = tc(json!({ "delivery": { "act": "2017-07-21 00:00" }, "redelivery": { "est": "2018-01-21 00:00", "proj": "2018-01-25 00:00" }, "follow": { "redelivery": follow }, "notices": rows }));
        let j = period::json(&d, &span(&d));
        (0..6).map(|i| j["notices"][format!("n{i}")]["date"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(notices("est"), ["2018-01-01", "2018-01-11", "2018-01-16", "2018-01-18", "2018-01-19", "2018-01-20"]);
    assert_eq!(notices("act")[2], "2018-01-20");
    assert_eq!(crate::save::notice_days("20/10, 5 3/3"), Some(vec![20, 10, 5, 3]));
    assert_eq!((crate::save::notice_days("20/x"), crate::save::notice_days(" / "), crate::save::notice_days("366")), (None, None, None));
}

#[test]
fn more_or_less_of_a_quantity() {
    let l = |v: Value| {
        let d = doc::whole("voyage", &v, &mut vec![]);
        let (a, b, full) = cargo::limits(&d);
        (a.map(|n| n.text(3)), b.map(|n| n.text(3)), full)
    };
    let of = |tol: &str, pct: &str| l(json!({ "qty": "50000", "tol": tol, "tol_pct": pct }));
    let some = |a: &str, b: &str| (Some(a.to_string()), Some(b.to_string()), false);
    assert_eq!(of("MOLOO", "10"), some("45000", "55000"));
    assert_eq!(of("MOLCO", "0"), some("50000", "50000"));
    assert_eq!(of("MOLOO", "100"), some("0", "100000"));
    assert_eq!(of("MOO", "10"), some("50000", "55000"));
    assert_eq!(of("LCO", "10"), some("45000", "50000"));
    assert_eq!(of("NOOPT", "10"), some("50000", "50000"));
    assert_eq!(l(json!({ "qty": "50000", "tol": "MNMX", "min": "48000" })), (Some("48000".into()), None, true));
    assert_eq!(l(json!({ "tol_pct": "10" })), (None, None, false));
    let mut bad = vec![];
    doc::whole("voyage", &json!({ "tol_pct": "101" }), &mut bad);
    assert_eq!(bad[0].key, "range");
}

#[test]
fn liftings_over_a_period() {
    let s = |from: &str, days: i128, n: i64| starts(at(from), Frac::int(days), n).into_iter().map(clock::show).collect::<Vec<_>>();
    assert_eq!(s("2015-07-12", 366, 12)[..4], ["2015-07-12 00:00", "2015-08-11 12:00", "2015-09-11 00:00", "2015-10-11 12:00"]);
    assert_eq!(s("2027-01-01", 365, 7)[1], "2027-02-22 03:25");
    assert_eq!(s("2027-01-01", 0, 2)[1], "2027-01-01 00:00");
    let q = |total: i128, n: i64| share(Frac::int(total), n).into_iter().map(|q| q.text(3)).collect::<Vec<_>>();
    assert_eq!(q(600_000, 12)[11], "50000");
    assert_eq!((q(100_000, 7)[0].as_str(), q(100_000, 7)[6].as_str()), ("14285.714", "14285.716"));
}

#[test]
fn the_freight_row_that_fits() {
    let pick = |rows: Value| {
        let d = doc::whole("voyage", &json!({ "cargo": "Coal", "ports": [{ "way": "load", "port": "Newcastle" }, { "way": "dis", "port": "Pohang" }], "freight": rows }), &mut vec![]);
        cargo::fits(&d, doc::rows(&d, "freight")).map(|r| r["id"].as_str().unwrap().to_string())
    };
    assert_eq!(pick(json!([{ "id": "a", "load": " newcastle " }, { "id": "b", "load": "Newcastle", "dis": "POHANG", "cargo": "coal" }])).as_deref(), Some("b"));
    assert_eq!(pick(json!([{ "id": "a" }, { "id": "b" }])).as_deref(), Some("a"));
    assert_eq!(pick(json!([{ "id": "a", "dis": "Busan" }])), None);
}

#[test]
fn numbers_never_run_over() {
    let top = Frac::new(i128::MAX, 1);
    let _ = (top * top + top).round(4);
    let _ = (Frac::new(1, i128::MAX) * Frac::new(1, i128::MAX) - top).text(6);
    assert_eq!(dec("1e5"), None);
    assert_eq!((crate::num::minor("0.005", 2), crate::num::minor("-0.005", 2), crate::num::minor("1234.5", 0)), (Some(1), Some(-1), Some(1235)));
}

#[test]
fn hire_rows_count_by_their_days_and_not_by_their_order() {
    let (late, early) = (json!({ "id": "h1", "rate": "12000", "from": "2027-03-09 12:00", "own_from": true }), json!({ "id": "h2", "rate": "10000", "from": "2027-03-01 00:00", "own_from": true, "to": "2027-03-09 12:00", "own_to": true }));
    let mut open = early.clone();
    (open["from"], open["own_from"]) = (Value::Null, json!(false));
    let bare = json!({ "id": "h2", "rate": "10000" });
    for rows in [json!([late, early]), json!([early, late]), json!([late, open]), json!([late, bare]), json!([bare, late])] {
        let t = one("2027-03-01 00:00", "2027-03-16 00:00", json!({ "hire": rows }));
        assert_eq!((&t["hire"], &t["warn"]), (&json!("163000.00"), &json!([])), "{rows}");
    }
}
