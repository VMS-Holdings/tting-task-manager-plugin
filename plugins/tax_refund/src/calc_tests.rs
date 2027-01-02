//! The figures the plan of the plugin gives for made-up people.
use crate::calc::*;
use crate::model::*;
use serde_json::{Value, json};

pub fn rec<T>(id: i64, body: T) -> Rec<T> {
    Rec { id, v: 1, sample: false, body }
}

fn list(v: &Value) -> impl Iterator<Item = Value> {
    v.as_array().cloned().unwrap_or_default().into_iter()
}

/// `jobs`, `sides`, `family`, `spends` and `me` as the screen writes them. Ids count up from 1 in this order.
pub fn data(v: Value) -> Data {
    let mut n = 0;
    let mut next = || {
        n += 1;
        n
    };
    let mut me = json!({ "no_home": "yes", "householder": "yes", "rent_home_ok": "yes", "mortgage_home_ok": "yes" });
    for (k, x) in v["me"].as_object().into_iter().flatten() {
        me[k] = x.clone();
    }
    Data {
        me: serde_json::from_value(me).unwrap(),
        jobs: list(&v["jobs"]).map(|b| rec(next(), serde_json::from_value(b).unwrap())).collect(),
        sides: list(&v["sides"]).map(|b| rec(next(), serde_json::from_value(b).unwrap())).collect(),
        family: list(&v["family"]).map(|b| rec(next(), serde_json::from_value(b).unwrap())).collect(),
        spends: list(&v["spends"]).map(|b| rec(next(), serde_json::from_value(b).unwrap())).collect(),
    }
}
pub fn job(pay: i64, pension: i64, health: i64, tax: i64, local: i64) -> Value {
    json!({ "name": "A", "pay": pay, "held_kind": "total", "pension": pension, "health": health, "employment": 0, "income_tax": tax, "local_tax": local })
}
pub fn spend(category: &str, amount: i64) -> Value {
    json!({ "category": category, "amount": amount })
}
fn back(d: &Data) -> i64 {
    let c = calc(d);
    c.paid.unwrap() - c.tax()
}

/// The sample of the plugin, then with the seven rows of the sample text.
pub fn sample(more: bool) -> Data {
    let mut spends = vec![
        json!({ "category": "card_credit", "amount": 14_800_000, "to": 11 }),
        json!({ "category": "card_debit", "amount": 4_200_000, "to": 10 }),
        json!({ "category": "card_transit", "amount": 620_000, "to": 11 }),
        spend("insurance", 960_000),
        spend("pension_saving", 1_200_000),
    ];
    if more {
        spends.extend([
            spend("rent", 6_600_000),
            json!({ "category": "card_debit", "amount": 382_000, "from": 11, "to": 11 }),
            json!({ "category": "card_transit", "amount": 64_000, "from": 12 }),
            json!({ "category": "glasses", "amount": 180_000, "from": 3, "to": 3 }),
            json!({ "category": "medical", "amount": 2_100_000, "refunded": 400_000, "from": 7, "to": 7 }),
            json!({ "category": "pension_saving", "amount": 300_000, "from": 12 }),
            spend("housing_sub", 1_200_000),
        ]);
    }
    data(json!({
        "me": { "birth_year": 1992, "mortgage_home_ok": "unknown" },
        "jobs": [{ "name": "별숲문구", "pay": 48_000_000, "bonus": 3_000_000, "held_kind": "total", "pension": 2_280_000, "health": 1_952_000, "employment": 459_000, "income_tax": 2_760_000, "local_tax": 276_000 }],
        "spends": spends,
    }))
}
pub fn mother(d: &mut Data) {
    d.family.push(rec(90, Person { relation: Relation::Parent, birth_year: Some(1959), low_income: Tri::Yes, claimed: Tri::No, ..Person::default() }));
}

#[test]
fn an_office_worker_with_rent() {
    let d = data(json!({ "jobs": [job(50_000_000, 2_250_000, 1_950_000, 3_000_000, 300_000)], "spends": [
        spend("card_credit", 15_000_000), spend("card_debit", 5_000_000), spend("card_transit", 1_000_000), spend("insurance", 1_000_000), spend("medical", 1_000_000), spend("rent", 7_200_000)] }));
    let c = calc(&d);
    assert_eq!((c.card, c.base, c.gross_tax, c.decided, back(&d)), (2_275_000, 29_775_000, 3_206_250, 1_202_250, 1_977_525));
}

#[test]
fn the_standard_credit_when_it_is_better() {
    let d = data(json!({ "jobs": [job(30_000_000, 1_350_000, 1_170_000, 600_000, 60_000)] }));
    let c = calc(&d);
    assert_eq!((c.path, c.decided, back(&d)), (Path::Standard, 490_000, 121_000));
}

#[test]
fn a_family_of_four() {
    let d = data(json!({ "jobs": [job(72_000_000, 3_000_000, 2_800_000, 5_000_000, 500_000)],
        "family": [{ "relation": "spouse", "low_income": "yes", "claimed": "no" }, { "relation": "child", "birth_year": 2014, "low_income": "yes", "claimed": "no" }, { "relation": "child", "birth_year": 2016, "low_income": "yes", "claimed": "no" }],
        "spends": [spend("card_credit", 20_000_000), spend("card_debit", 12_000_000), spend("card_market", 1_000_000), spend("card_transit", 500_000), spend("pension_saving", 4_000_000), spend("insurance", 1_200_000),
            json!({ "category": "medical", "amount": 3_000_000, "person": 2 }), json!({ "category": "tuition", "amount": 1_000_000, "person": 3 })] }));
    let c = calc(&d);
    assert_eq!((c.card, c.gross_tax, c.decided, back(&d)), (3_600_000, 5_227_500, 3_301_500, 1_868_350));
}

#[test]
fn income_with_3_3_percent_held() {
    let only = data(json!({ "sides": [{ "month": 1, "gross": 20_000_000 }] }));
    let c = calc(&only);
    assert_eq!((c.fi, c.decided, back(&only)), (7_180_000, 270_800, 362_120));
    let mut both = data(json!({ "jobs": [job(40_000_000, 1_800_000, 1_600_000, 1_500_000, 150_000)], "spends": [spend("card_credit", 12_000_000)], "sides": [{ "month": 5, "gross": 6_000_000 }] }));
    assert_eq!(back(&both), -254_760);
    both.sides.clear();
    assert_eq!(back(&both), -97_350);
    let spent = data(json!({ "me": { "side_expense": 8_000_000 }, "sides": [{ "month": 1, "gross": 5_000_000 }] }));
    assert_eq!((calc(&spent).fi, back(&spent)), (0, 165_000));
    let over = data(json!({ "sides": [{ "month": 1, "gross": 45_000_000 }], "spends": [spend("public_pension", 1_200_000)] }));
    assert_eq!((calc(&over).fi, calc(&over).decided, back(&over)), (16_875_000, 796_250, 609_125));
    let big = data(json!({ "me": { "side_big": "yes" }, "sides": [{ "month": 1, "gross": 5_000_000 }] }));
    assert_eq!((calc(&big).fi, calc(&big).side_lacks), (5_000_000, true));
}

#[test]
fn a_young_worker_of_a_small_company() {
    let mut j = job(60_000_000, 2_700_000, 2_800_000, 4_500_000, 450_000);
    j["sme"] = json!("youth");
    let d = data(json!({ "jobs": [j] }));
    let c = calc(&d);
    assert_eq!((c.sme, c.job_credit, c.decided, back(&d)), (2_000_000, 383_704, 2_393_796, 2_316_825));
}

#[test]
fn the_edges() {
    let low = data(json!({ "jobs": [job(12_000_000, 0, 0, 50_000, 5_000)] }));
    assert_eq!((calc(&low).decided, back(&low)), (0, 55_000));
    let high = data(json!({ "jobs": [job(10_000_000_000, 0, 0, 0, 0)] }));
    assert_eq!((calc(&high).gross_tax, calc(&high).decided), (4_424_385_000, 4_424_055_000));
    assert_eq!(short(&Data::default())["kind"], "no_income");
    for (g, off) in [(0, 0), (500, 350), (1_500, 750), (4_500, 1_200), (10_000, 1_475), (40_000, 2_000)] {
        assert_eq!(job_deduction(g * 10_000), off * 10_000, "{g}");
    }
    for (base, tax) in [(0, 0), (1_400, 840_000), (5_000, 6_240_000), (8_800, 15_360_000), (15_000, 37_060_000), (30_000, 94_060_000)] {
        assert_eq!(gross_tax(base * 10_000), tax, "{base}");
    }
    for (given, off) in [(0, 0), (100_000, 90_909), (200_000, 130_909), (300_000, 145_909)] {
        assert_eq!(hometown(given), off);
    }
}

#[test]
fn cards_at_the_edges() {
    let of = |g: i64, spends: Vec<Value>| calc(&data(json!({ "jobs": [job(g, 0, 0, 0, 0)], "spends": spends }))).card;
    let many = || vec![spend("card_credit", 17_500_000), spend("card_debit", 20_000_000), spend("card_market", 5_000_000), spend("card_transit", 3_000_000), spend("card_culture", 2_000_000)];
    assert_eq!(of(51_000_000, vec![spend("card_credit", 12_750_000)]), 0);
    assert_eq!(of(70_000_000, many()), 6_000_000);
    assert_eq!(of(70_000_001, many()), 4_500_000);
}

#[test]
fn medical_spending_at_the_edges() {
    let of = |spends: Vec<Value>| calc(&data(json!({ "jobs": [job(51_000_000, 5_000_000, 5_000_000, 0, 0)], "family": [{ "relation": "spouse", "claimed": "no" }], "spends": spends }))).medical;
    let spouse = |n: i64| json!({ "category": "medical", "amount": n, "person": 2 });
    assert_eq!(of(vec![spend("medical", 1_880_000), spend("rent", 5_000_000)]), 52_500);
    assert_eq!(of(vec![spouse(1_000_000), spend("medical", 1_880_000)]), 202_500);
    assert_eq!(of(vec![spouse(10_000_000)]), 1_050_000);
    assert_eq!(of(vec![spouse(1_530_000)]), 0);
}

#[test]
fn guesses_premiums_that_were_left_empty() {
    let of = |pay: i64| premiums_of(&Job { pay, ..Job::default() });
    assert_eq!(of(51_000_000), [2_422_500, 2_074_356, 459_000]);
    assert_eq!(of(120_000_000), [3_630_900, 4_880_856, 1_080_000]);
}
fn premiums_of(j: &Job) -> [i64; 3] {
    let g = job_guess(j);
    ["pension", "health", "employment"].map(|k| g[k].as_i64().unwrap())
}

#[test]
fn a_pay_slip_alone() {
    let d = data(json!({ "jobs": [{ "name": "A", "pay_kind": "month", "pay": 3_800_000, "held_kind": "month", "pension": 180_500, "health": 154_560, "employment": 34_200, "income_tax": 195_960, "local_tax": 19_590 }] }));
    assert_eq!((calc(&d).g, back(&d)), (45_600_000, 138_185));
}

#[test]
fn the_sample_step_by_step() {
    let step = |d: &Data| {
        let c = calc(d);
        (c.card, c.base, c.decided, c.tax(), back(d))
    };
    assert_eq!(step(&sample(false)), (1_815_500, 30_693_500, 2_388_825, 2_627_707, 408_293));
    let mut d = sample(true);
    assert_eq!(step(&d), (1_955_700, 30_073_300, 1_076_295, 1_183_924, 1_852_076));
    d.me.married = Married::ThisYear;
    assert_eq!(step(&d), (1_955_700, 30_073_300, 576_295, 633_924, 2_402_076));
    mother(&mut d);
    assert_eq!(step(&d), (1_955_700, 28_573_300, 351_295, 386_424, 2_649_576));
}

#[test]
fn counts_only_the_months_with_a_job() {
    let mut j = job(24_000_000, 0, 0, 0, 0);
    j["to"] = json!(6);
    let d = data(json!({ "jobs": [j], "spends": [spend("card_credit", 12_000_000)] }));
    assert_eq!(calc(&d).g, 12_000_000);
    assert_eq!(crate::who::counts(&d, &d.spends[0].body, earned(&d), &Names::new()).0, 6_000_000);
}

#[test]
fn an_empty_income_tax_is_not_zero() {
    let mut j = job(50_000_000, 0, 0, 0, 0);
    j["income_tax"] = Value::Null;
    let d = data(json!({ "jobs": [j] }));
    assert_eq!((calc(&d).paid, short(&d)["kind"].clone()), (None, json!("tax_only")));
}
