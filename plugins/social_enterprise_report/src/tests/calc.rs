use super::{Rig, day, person};
use crate::calc::{reaches, tenths, thousands};
use crate::day as d;
use plugin_kit::serde_json::{Value, json};

#[test]
fn shares_are_cut_and_limits_are_whole() {
    for (part, all, percent, want, met) in [
        (29, 97, 30, Some(298), false), (1, 5, 20, Some(200), true), (2997, 10_000, 30, Some(299), false), (40_000_000, 100_000_000, 40, Some(400), true),
        (39_999_999, 100_000_000, 40, Some(399), false), (49_999_999, 100_000_000, 50, Some(499), false), (60, 180, 30, Some(333), true),
    ] {
        assert_eq!((tenths(part, all), reaches(part, all, percent)), (want, met), "{part} of {all}");
    }
    assert_eq!(tenths(1, 0), None);
    assert_eq!([30_000_999, 999, -1_234_567, 1_500_600 + 2_500_700].map(thousands), [30_000, 0, -1_234, 4_001]);
}

#[test]
fn days() {
    let year = |s| d::suggested_year(day(s));
    assert_eq!(["2026-12-31", "2027-01-01", "2027-04-30", "2027-05-01"].map(year), [2026, 2026, 2026, 2027]);
    let left = |y, s| (d::due(y) - day(s)).num_days();
    assert_eq!((left(2026, "2026-12-31"), left(2026, "2027-04-30"), left(2027, "2028-02-29")), (120, 0, 61));
    let told = |s| d::write(d::articles_due(day(s)));
    assert_eq!(["2025-09-10", "2025-12-20", "2024-02-16"].map(told), ["2025-09-24", "2026-01-03", "2024-03-01"]);
    assert_eq!(d::write(d::day_after(day("2025-12-31"))), "2026-01-01");
    let months = |a, b| d::months(day(a), day(b), 2025);
    assert_eq!((months("2025-01-15", "2025-12-10"), months("2024-11-01", "2025-02-28"), months("2025-01-31", "2025-02-01"), months("2024-01-01", "2024-12-31")), (12, 2, 2, 0));
}

#[test]
fn who_is_on_the_list() {
    for (with, want) in [
        (json!({ "joined": "2025-04-01" }), 1), (json!({ "joined": "2023-01-01", "left": "2026-01-01" }), 1), (json!({ "joined": "2025-12-31" }), 1), (json!({ "left": "2025-12-31" }), 0),
        (json!({ "joined": "2026-01-01" }), 0), (json!({ "joined": null }), 0), (json!({ "excluded": "rep" }), 0), (json!({ "excluded": "parent" }), 0),
    ] {
        let r = Rig::new();
        r.add("staff", person("a", with.clone()));
        assert_eq!(r.calc()["staff.all.n"], want, "{with}");
    }
}

#[test]
fn who_is_vulnerable() {
    for (with, want) in [
        (json!({ "group": "disabled", "group_since": "2025-06-01" }), 1), (json!({ "group": "disabled", "group_since": "2026-01-01" }), 0), (json!({ "group": "elder" }), 1),
        (json!({ "group": "low_income", "group_since": "2025-06-01" }), 0), (json!({ "group": "low_income", "group_since": "2024-01-02" }), 1), (json!({ "group": "none" }), 0), (json!({ "group": null }), 0),
    ] {
        let r = Rig::new();
        r.add("staff", person("a", with.clone()));
        assert_eq!(r.calc()["staff.weak.n"], want, "{with}");
    }
}

#[test]
fn own_and_means() {
    let r = Rig::new();
    let c = r.calc();
    assert_eq!((&c["staff.all.n"], &c["staff.all.wage"], &c["staff.ratio"]), (&json!(0), &Value::Null, &Value::Null));
    r.add("staff", person("a", json!({ "social_job": "jobs", "other_support": "yes", "wage": 1, "hours": 1 })));
    r.add("staff", person("b", json!({ "social_job": "experts", "wage": 2, "hours": 2 })));
    r.add("staff", person("c", json!({ "wage": null, "hours": null })));
    let c = r.calc();
    let of = |k: &str| c[format!("staff.all.{k}")].as_i64().unwrap();
    assert_eq!(["n", "own", "paid", "other", "wage", "hours", "no_wage", "no_hours"].map(of), [3, 1, 2, 1, 2, 2, 1, 1]);
}

#[test]
fn the_area() {
    let r = Rig::new();
    for (name, group, local) in [("a", "elder", json!(true)), ("b", "elder", json!(true)), ("c", "elder", Value::Null), ("d", "none", json!(true))] {
        r.add("staff", person(name, json!({ "group": group, "local": local })));
    }
    let c = r.calc();
    assert_eq!((&c["staff.local_ratio"], &c["staff.local_unknown"]), (&json!(500), &json!(1)));
}

#[test]
fn meetings() {
    let r = Rig::new();
    let body = r.add("body", json!({ "kind": "board" }));
    let meet = |date: &str, roles: &[&str]| r.add("meeting", json!({ "body": body, "date": date, "people": roles.iter().map(|x| json!({ "name": "a", "role": x })).collect::<Vec<_>>() }));
    meet("2025-06-30", &["exec", "worker", "skip"]);
    meet("2025-07-01", &["exec", "worker", "other", "ask"]);
    meet("2025-08-01", &["exec", "worker", "other"]);
    meet("2025-09-01", &[]);
    let c = r.calc();
    let of = |k: &str| c[format!("meet.{body}.{k}")].as_i64().unwrap();
    assert_eq!(["exec", "worker", "other", "user", "count", "first", "second"].map(of), [3, 3, 2, 0, 4, 1, 3]);
    for (key, n) in [("first", 1), ("second", 3), ("count", 4)] {
        let e = crate::evidence::of(&r.c(), &r.book(), &format!("meet.{body}.{key}")).unwrap();
        assert_eq!(e["used"].as_array().unwrap().len(), n, "{key}");
    }
}

#[test]
fn served() {
    let r = Rig::new();
    assert_eq!(r.calc()["services.ratio"], Value::Null);
    let add = |by: &str, times: i64, targets: Value, excluded: Value| r.add("service", json!({ "name": "a", "from": "2025-01-15", "by": by, "times": times, "targets": targets, "excluded": excluded }));
    add("times", 12, json!([{ "who": "elder", "n": 5 }, { "who": "none", "n": 10 }]), Value::Null);
    let c = r.calc();
    assert_eq!((&c["served.elder"], &c["served_all"], &c["services.ratio"]), (&json!(60), &json!(180), &json!(333)));
    add("months", 12, json!([{ "who": "disabled", "n": 1 }]), Value::Null);
    add("people", 99, json!([{ "who": "none", "n": 7 }]), Value::Null);
    add("times", 3, json!([{ "who": "elder", "n": 0 }]), Value::Null);
    add("times", 3, json!([{ "who": "elder", "n": 5 }]), json!("donation"));
    let c = r.calc();
    assert_eq!((&c["served.disabled"], &c["served_all"], &c["served_weak"]), (&json!(12), &json!(199), &json!(72)));
}

fn money(r: &Rig, values: &[(&str, i64)]) {
    for (k, v) in values {
        r.set(&format!("finance.{k}"), json!(v));
    }
}

#[test]
fn statements() {
    let r = Rig::new();
    money(&r, &[("sales", 300_000_000), ("public_sales", 120_000_000), ("cogs", 140_000_000), ("sga", 130_000_000), ("other_income", 5_000_000), ("other_cost", 2_000_000), ("staff_cost", 90_000_000), ("labor", 60_000_000)]);
    assert_eq!(r.calc()["finance.net"], Value::Null, "an empty field is not 0");
    money(&r, &[("tax", 3_000_000)]);
    let c = r.calc();
    let of = |k: &str| c[format!("finance.{k}")].as_i64().unwrap();
    assert_eq!(["private", "gross", "operating", "pretax", "net", "labor_all", "ratio"].map(of), [180_000_000, 160_000_000, 30_000_000, 33_000_000, 30_000_000, 150_000_000, 2000]);
    assert_eq!((&c["local.suggest_income"], &c["local.suggest_spending"]), (&json!(305_000_000), &json!(272_000_000)));

    let r = Rig::new();
    money(&r, &[("sales", 0), ("public_sales", 1), ("cogs", 0), ("sga", 5_000_000), ("other_income", 0), ("other_cost", 0), ("tax", 0), ("staff_cost", 0)]);
    r.set("finance.no_sheet", json!(true));
    let c = r.calc();
    assert_eq!((&c["finance.net"], &c["finance.private"], &c["finance.ratio"]), (&json!(-5_000_000), &json!(-1), &Value::Null));
}

#[test]
fn profit() {
    for (net, reserve, profit, base) in [(33_000_000, 3_000_000, 30_000_000, 20_000_000), (10_000_000, 0, 10_000_000, 6_666_667), (-1, 0, 0, 0), (5, 5, 0, 0)] {
        let r = Rig::new();
        r.set("profit.prev_net", json!(net));
        assert_eq!(r.calc()["reinvest.base"], Value::Null);
        r.set("profit.prev_reserve", json!(reserve));
        let c = r.calc();
        assert_eq!((&c["reinvest.profit"], &c["reinvest.base"], &c["reinvest.short"]), (&json!(profit), &json!(base), &json!(base)));
    }
    let r = Rig::new();
    money(&r, &[("sales", 33_000_002), ("cogs", 0), ("sga", 0), ("other_income", 0), ("other_cost", 0), ("tax", 0)]);
    r.set("profit.reserve", json!(3_000_000));
    assert_eq!(r.calc()["dividend.limit"], 10_000_000);
}

#[test]
fn sums_of_lists() {
    let r = Rig::new();
    for _ in 0..3 {
        r.add("owner", json!({ "name": "a", "share": 3333 }));
    }
    for (kind, amount) in [("gov_jobs", 5), ("gov_fund", 100), ("priv_finance", 100), ("priv_etc", 2)] {
        r.add("support", json!({ "kind": kind, "amount": amount }));
    }
    r.set("finance.other_income", json!(10));
    let c = r.calc();
    assert_eq!((&c["owners.sum"], &c["support.income"], &c["support.diff"], &c["support.gov"]), (&json!(9999), &json!(7), &json!(3), &json!(105)));
    assert_eq!([9999, 1, 10_000, 3330].map(crate::checks::percent), ["99.99", "0.01", "100", "33.3"]);
}
