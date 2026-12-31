//! The sample in and out.
use super::*;

#[test]
fn comes_as_the_spec_counts_it() {
    let d = desk();
    assert_eq!(d.go("boot", json!({}))["empty"], true);
    assert_eq!(d.go("sample.load", json!({}))["added"], 54);
    assert_eq!(d.go("sample.load", json!({}))["added"], 0);
    let boot = d.go("boot", json!({}));
    assert_eq!(
        (&boot["counts"], &boot["sample"], &boot["empty"]),
        (&json!({ "contact": 12, "company": 7, "deal": 10, "trash": 0 }), &json!(true), &json!(false))
    );
    assert_eq!(boot["tasks"], json!({ "late": 1, "today": 1 }));
    let lanes = d.go("board", json!({}))["lanes"].clone();
    let counts: Vec<i64> = lanes.as_array().unwrap().iter().map(|l| l["count"].as_i64().unwrap()).collect();
    assert_eq!(counts, [2, 1, 1, 1, 1, 3, 1]);
    let stuck = d.go("list", json!({ "kind": "deal", "filter": { "quick": [{ "key": "stuck", "op": "eq", "value": true }] } }));
    assert_eq!(names(&stuck["rows"]), ["창고 선반 40칸 교체"]);
}

#[test]
fn reads_well_in_every_language() {
    for lang in plugin_kit::LANGS {
        clock("2026-12-30", "10:00");
        let d = Desk(open(lang));
        d.go("sample.load", json!({}));
        for kind in ["contact", "company", "deal"] {
            let rows = d.go("list", json!({ "kind": kind })).to_string();
            assert!(!rows.contains("sample.") && !rows.contains("{n}"), "{lang} {kind}");
        }
        let first = d.go("list", json!({ "kind": "contact" }))["ids"][0].clone();
        let lines = d.go("activities", json!({ "id": first })).to_string();
        assert!(!lines.contains("{amount}") && !lines.contains("{limit}") && !lines.contains("sample.a"), "{lang}");
    }
}

#[test]
fn leaves_what_the_person_made() {
    let d = desk();
    let own = d.add("contact", json!({ "first": "내", "email": "me@dawn.example" }));
    d.go("sample.load", json!({}));
    assert!(d.rec(own)["primary"].is_null());
    assert!(d.rec(d.add("contact", json!({ "email": "new@dawn.example" })))["primary"].is_null());
    let sample = d.go("find", json!({ "q": "창고 선반" }))["deal"][0]["id"].as_i64().unwrap();
    d.go("link", json!({ "a": own, "b": [sample], "on": true }));
    let shared = d.act("note", json!({ "body": "함께" }), &[own, sample]);
    d.act("note", json!({ "body": "예시에만" }), &[sample]);
    d.go("stages.save", json!({ "stages": d.go("boot", json!({}))["stages"] }));
    let about = d.go("sample.about", json!({}));
    assert_eq!(about, json!({ "n": 54, "mine": 1 }));
    assert_eq!(d.go("sample.clear", json!({}))["n"], 54);
    let boot = d.go("boot", json!({}));
    assert_eq!((&boot["counts"]["contact"], &boot["counts"]["deal"], &boot["sample"]), (&json!(2), &json!(0), &json!(false)));
    assert_eq!((d.act_of(own, shared)["body"].clone(), d.go("tasks", json!({ "tab": "all" }))["counts"]["all"].clone()), (json!("함께"), json!(0)));
}

#[test]
fn never_pairs_with_the_persons_own() {
    let d = desk();
    d.go("sample.load", json!({}));
    let own = d.add("company", json!({ "name": "새벽물류" }));
    assert_eq!(d.go("dups", json!({ "kind": "company" }))["pairs"], json!([]));
    let sample = d.go("find", json!({ "q": "새벽물류" }))["company"].as_array().unwrap().iter().map(id).find(|i| *i != own).unwrap();
    assert_eq!(d.fails("merge", json!({ "keep": own, "drop": sample, "take": {} })), "error.merge_sample");
}
