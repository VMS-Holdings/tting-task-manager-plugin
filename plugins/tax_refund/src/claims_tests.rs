use crate::calc::{Names, calc};
use crate::calc_tests::{data, job, mother, sample, spend};
use crate::model::*;
use crate::{claims, day, explain, simulate};
use serde_json::{Value, json};

fn list(d: &Data, on: &str) -> Vec<Value> {
    let names: Names = d.family.iter().map(|p| (p.id, format!("P{}", p.id))).collect();
    claims::list(d, day::read(on).unwrap(), &names)
}
fn row(rows: &[Value], key: &str) -> Value {
    rows.iter().find(|r| r["key"] == key).cloned().unwrap_or_default()
}
const NOW: &str = "2026-12-29";

#[test]
fn what_each_deduction_takes_off_the_sample() {
    let rows = list(&sample(true), NOW);
    for (key, saves) in [("rent", 1_234_200), ("card", 322_691), ("pension", 247_500), ("insurance", 126_720), ("housing_sub", 79_200)] {
        assert_eq!(row(&rows, key)["saves"], saves, "{key}");
    }
    let areas = claims::areas(&sample(true));
    let medical = areas.as_array().unwrap().iter().find(|a| a["key"] == "medical").unwrap();
    assert_eq!(medical["saves"], 57_750);
    assert_eq!(row(&rows, "marriage")["gain"], 550_000);
    assert_eq!(row(&rows, "marriage")["status"], "ask");
}

#[test]
fn what_more_money_does() {
    let d = sample(true);
    for (cat, amount, less) in [(Cat::Irp, 3_000_000, 495_000), (Cat::CardDebit, 1_000_000, 49_500), (Cat::CardCredit, 1_000_000, 24_750), (Cat::Hometown, 100_000, 100_000), (Cat::Hometown, 200_000, 144_000), (Cat::HousingSub, 1_800_000, 118_800)] {
        assert_eq!(simulate::saves(&d, cat, amount), less, "{cat:?} {amount}");
    }
    let mut d = d;
    assert_eq!(claims::gain(&d, &claims::with(&d, mother)), 247_500);
    d.me.married = Married::ThisYear;
    mother(&mut d);
    assert_eq!(simulate::saves(&d, Cat::Irp, 3_000_000), 386_424);
    assert_eq!(simulate::need(&d, Cat::Irp), Some(2_350_000));
    assert_eq!(simulate::room(&d, Cat::HousingSub), Some(1_800_000));
    let sim = simulate::run(&d, &json!({ "irp": 2_350_000, "person": 1 }), day::read(NOW).unwrap());
    assert_eq!((&sim["after"]["amount"], &sim["more"]), (&json!(3_036_000), &json!(386_424)));
}

#[test]
fn a_gift_is_asked_for_only_as_far_as_it_comes_back() {
    assert_eq!(simulate::need(&sample(true), Cat::Hometown), Some(100_000));
}

#[test]
fn nothing_more_to_fill_after_the_year_or_without_tax() {
    assert!(list(&sample(true), NOW).iter().any(|r| r["status"] == "more"));
    assert!(list(&sample(true), "2027-01-01").iter().all(|r| r["status"] != "more"));
    let low = data(json!({ "jobs": [job(12_000_000, 0, 0, 50_000, 5_000)] }));
    assert!(list(&low, NOW).iter().all(|r| r["status"] != "more"));
}

#[test]
fn an_unanswered_question_keeps_it_out_and_says_what_it_is_worth() {
    let mut d = sample(true);
    d.me.no_home = Tri::Unknown;
    let rent = row(&list(&d, NOW), "rent");
    assert_eq!((&rent["status"], &rent["asks"][0]["key"]), (&json!("ask"), &json!("ask.no_home")));
    assert_eq!(calc(&d).rent, 0);
    assert!(rent["gain"].as_i64().unwrap() > 1_000_000);
    d.me.no_home = Tri::No;
    let rent = row(&list(&d, NOW), "rent");
    assert_eq!((&rent["status"], &rent["notes"][0]["key"]), (&json!("no"), &json!("why.home_no")));
}

#[test]
fn says_why_a_person_or_a_spending_is_out() {
    let mut d = sample(false);
    mother(&mut d);
    d.family[0].body.birth_year = Some(1970);
    let mum = row(&list(&d, NOW), "parent");
    assert_eq!((&mum["status"], &mum["notes"][0]["key"]), (&json!("no"), &json!("why.age_under")));
    d.family[0].body.birth_year = Some(1959);
    d.family[0].body.claimed = Tri::Unknown;
    assert_eq!(row(&list(&d, NOW), "parent")["asks"][0]["key"], "ask.claimed");
    d.spends.push(crate::calc_tests::rec(70, Spend { category: Cat::Medical, amount: 1_000_000, ..Spend::default() }));
    let (counted, notes) = claims::spend_view(&d, 70, &Names::new());
    assert_eq!((counted, notes[0].key), (0, "why.medical_floor"));
    d.spends.push(crate::calc_tests::rec(71, Spend { category: Cat::Medical, amount: 1_000_000, person: 999, ..Spend::default() }));
    assert_eq!(claims::spend_view(&d, 71, &Names::new()).1[0].key, "why.person_gone");
}

#[test]
fn the_standard_credit_leaves_the_others_out() {
    let d = data(json!({ "jobs": [job(30_000_000, 1_350_000, 0, 600_000, 60_000)], "spends": [spend("insurance", 300_000)] }));
    let insurance = row(&list(&d, NOW), "insurance");
    assert_eq!((&insurance["status"], &insurance["notes"][0]["key"]), (&json!("no"), &json!("why.standard")));
}

#[test]
fn the_steps_add_up() {
    for d in [sample(false), sample(true), data(json!({ "jobs": [job(40_000_000, 1_800_000, 1_600_000, 1_500_000, 150_000)], "sides": [{ "month": 5, "gross": 6_000_000 }] }))] {
        let r = explain::result(&d, &Names::new());
        for s in r["steps"].as_array().unwrap() {
            let subs: i64 = s["sub"].as_array().unwrap().iter().map(|x| x["amount"].as_i64().unwrap()).sum();
            if ["earned", "income_deduct", "credit", "tax", "paid"].contains(&s["key"].as_str().unwrap()) {
                assert_eq!(s["amount"], subs, "{}", s["key"]);
            }
        }
    }
    let r = explain::result(&data(json!({ "jobs": [job(40_000_000, 1_800_000, 1_600_000, 1_500_000, 150_000)], "spends": [spend("card_credit", 12_000_000)], "sides": [{ "month": 5, "gross": 6_000_000 }] })), &Names::new());
    assert_eq!((&r["kind"], &r["amount"], &r["feb"], &r["may"]), (&json!("owe"), &json!(254_760), &json!(-97_350), &json!(-157_410)));
}

/// Every key the calculation writes has its text.
#[test]
fn every_reason_has_a_text() {
    let ko: Value = serde_json::from_str(include_str!("../locales/ko.json")).unwrap();
    let has = |key: &str| ko.pointer(&format!("/{}", key.replace('.', "/"))).is_some();
    let read = |text: &str| -> Vec<String> { text.split('"').filter(|w| ["why.", "est.", "ask.", "claims.", "common."].iter().any(|p| w.starts_with(p)) && !w.ends_with('.') && !w.contains('{')).map(String::from).collect() };
    for key in [include_str!("who.rs"), include_str!("claims.rs"), include_str!("simulate.rs"), include_str!("explain.rs")].iter().flat_map(|t| read(t)) {
        assert!(has(&key), "{key}");
    }
    for key in claims::all_keys() {
        assert!(has(&format!("claim.{key}.name")), "{key}");
    }
}

#[test]
fn shows_what_was_paid_before_the_questions_are_answered() {
    let d = data(json!({ "me": { "no_home": "unknown" }, "jobs": [job(50_000_000, 0, 0, 0, 0)], "spends": [spend("rent", 7_200_000)] }));
    assert_eq!(row(&list(&d, NOW), "rent")["amount"], 7_200_000);
}

#[test]
fn the_tax_already_paid_is_what_is_known_of_it() {
    let mut open = job(12_000_000, 0, 0, 0, 0);
    open["income_tax"] = Value::Null;
    let paid = |jobs: Value| explain::result(&data(json!({ "jobs": jobs })), &Names::new())["paid"].clone();
    assert_eq!(paid(json!([job(50_000_000, 0, 0, 3_000_000, 300_000), open])), 3_300_000);
    assert_eq!(paid(json!([open])), Value::Null);
}
