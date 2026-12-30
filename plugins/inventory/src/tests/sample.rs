use super::*;
use crate::{LANGS, codes};

const TABLE: [(&str, i64, Option<i64>, Option<&str>); 12] = [
    ("주방세제 500ml", 12, Some(30), Some("low")),
    ("수세미 3개입", 8, Some(10), Some("low")),
    ("고무장갑 M", 6, Some(8), Some("low")),
    ("종이컵 1,000개", 4, Some(5), Some("low")),
    ("키친타월 6롤", 0, Some(6), Some("low")),
    ("위생백 100매", 29, Some(25), Some("soon")),
    ("물티슈 100매", 23, Some(20), Some("soon")),
    ("핸드워시 리필", 12, Some(10), Some("soon")),
    ("쓰레기봉투 50L", 85, Some(20), Some("over")),
    ("고무장갑 L", 11, Some(8), Some("ok")),
    ("행주 10매", 25, Some(20), Some("ok")),
    ("빨대 200개", 8, None, None),
];
/// Started with, came in, went out, corrected.
const SUMS: [[i64; 4]; 12] = [[40, 60, 88, 0], [25, 30, 47, 0], [20, 20, 33, -1], [12, 10, 18, 0], [10, 20, 30, 0], [50, 0, 21, 0], [60, 80, 117, 0], [18, 24, 30, 0], [100, 0, 15, 0], [15, 0, 4, 0], [30, 40, 45, 0], [8, 0, 0, 0]];

#[test]
fn has_the_numbers_of_the_plan() {
    let app = App::test("ko");
    assert_eq!(call(&app, "sample.load", json!({})), json!({ "added": true }));
    assert_eq!(call(&app, "sample.load", json!({})), json!({ "added": false }));
    let s = call(&app, "state", json!({}));
    let c = &s["counts"];
    assert_eq!([&c["low"], &c["soon"], &c["over"], &c["safety"], &c["txs"], &c["drafts"]["out"]], [&json!(5), &json!(3), &json!(1), &json!(11), &json!(31), &json!(1)]);
    assert_eq!((&s["sample"], &s["tags"]), (&json!(true), &json!(["급함", "행사"])));
    let mut barcodes = std::collections::HashSet::new();
    for ((i, want), sums) in s["items"].as_array().unwrap().iter().zip(TABLE).zip(SUMS) {
        assert_eq!((&i["name"], &i["stock"], &i["safety"], &i["status"]), (&json!(want.0), &json!(want.1), &json!(want.2), &json!(want.3)));
        let code = i["barcode"].as_str().unwrap();
        assert!(code.len() == 13 && code.starts_with("20") && codes::check_digit(&code[..12]).to_string() == code[12..] && barcodes.insert(code.to_string()), "{code}");
        let moves = call(&app, "item.get", json!({ "id": i["id"] }))["moves"].clone();
        let moves = moves.as_array().unwrap();
        assert!(moves.iter().all(|m| m["after"].as_f64().unwrap() >= 0.0), "{}", want.0);
        let sum = |kind: &str, first: bool| moves.iter().filter(|m| m["kind"] == kind && m["initial"] == first).map(|m| m["delta"].as_i64().unwrap()).sum::<i64>();
        assert_eq!([sum("adjust", true), sum("in", false), -sum("out", false), sum("adjust", false)], sums, "{}", want.0);
        let today = clock::day(clock::now());
        let days: Vec<i64> = moves.iter().map(|m| (today - clock::day(m["at"].as_i64().unwrap())).num_days()).collect();
        assert!(days.iter().all(|d| (1..=45).contains(d)), "{days:?}");
    }
    let edited = call(&app, "tx.list", json!({ "filter": { "changed": ["edited"] }, "limit": 9 }));
    assert_eq!(edited["total"], 1);
    assert_eq!(call(&app, "tx.get", json!({ "id": edited["rows"][0]["id"] }))["version"], 2);
}

#[test]
fn has_every_text_in_every_language() {
    for lang in LANGS {
        let app = App::test(lang);
        app.read(|cx| crate::sample::count_texts(cx).map(|_| Value::Null)).unwrap_or_else(|e| panic!("{lang}: {e:?}"));
    }
}

fn example(app: &App) -> String {
    let yesterday = clock::before(clock::day(clock::now()), 1).to_string();
    app.env().texts.t("ko", "read.sample_in", &[("partner", "새봄유통".into()), ("date", yesterday)])
}

#[test]
fn takes_five_low_items_to_none_in_a_minute() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    let read = call(&app, "read.text", json!({ "kind": "in", "text": example(&app), "ai": false }));
    let rows = read["rows"].as_array().unwrap();
    assert_eq!((&read["by"], &read["partner"]["name"], &read["bad_date"], rows.len()), (&json!("rules"), &json!("새봄유통"), &json!(false), 5));
    assert_eq!(rows.iter().map(|r| r["qty"].as_i64().unwrap()).collect::<Vec<_>>(), [24, 12, 10, 10, 12]);
    // The rules do not know that "medium" is M, and a box is not a cup.
    assert_eq!(rows.iter().map(|r| r["check"].as_bool().unwrap()).collect::<Vec<_>>(), [false, false, true, true, false]);
    assert_eq!(rows[2]["item"], Value::Null);
    let items = call(&app, "state", json!({}))["items"].clone();
    let lines: Vec<Value> = rows.iter().enumerate().map(|(n, r)| json!({ "item": items[n]["id"], "qty": r["qty"] })).collect();
    let done = call(&app, "tx.save", json!({ "kind": "in", "at": read["at"], "partner": read["partner"]["id"], "lines": lines, "memo": "" }));
    assert_eq!((&done["n"], &done["total"]), (&json!(5), &json!(68)));
    let c = call(&app, "state", json!({}))["counts"].clone();
    assert_eq!((&c["low"], &c["soon"]), (&json!(0), &json!(4)));
}

#[test]
fn clears_only_what_is_made_up() {
    let app = App::test("ko");
    let mine = item(&app, "내 것", json!(3));
    let before = call(&app, "state", json!({}));
    call(&app, "sample.load", json!({}));
    assert_eq!(call(&app, "sample.info", json!({})), json!({ "items": 12, "txs": 31, "kept": 0 }));
    assert_eq!(call(&app, "sample.clear", json!({})), json!({ "n": 12 }));
    let after = call(&app, "state", json!({}));
    for k in ["items", "attrs", "partners", "tags", "counts", "sample"] {
        assert_eq!(before[k], after[k], "{k}");
    }
    assert_eq!(stock(&app, mine), 3);
}

#[test]
fn keeps_what_a_person_wrote_or_changed() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    let items = call(&app, "state", json!({}))["items"].clone();
    let (used, changed, drafted) = (items[0]["id"].as_i64().unwrap(), items[1]["id"].as_i64().unwrap(), items[2]["id"].as_i64().unwrap());
    record(&app, "in", used, json!(1));
    call(&app, "item.save", json!({ "id": changed, "name": "내 수세미" }));
    call(&app, "draft.save", sheet("in", drafted, json!(1)));
    let info = call(&app, "sample.info", json!({}));
    assert_eq!((&info["items"], &info["kept"]), (&json!(9), &json!(3)));
    call(&app, "sample.clear", json!({}));
    let s = call(&app, "state", json!({}));
    assert_eq!((s["items"].as_array().unwrap().len(), &s["sample"], &s["counts"]["drafts"]["in"]), (3, &json!(false), &json!(1)));
    assert_eq!((stock(&app, used), stock(&app, changed), stock(&app, drafted)), (json!(13), json!(8), json!(6)));
    for r in call(&app, "tx.list", json!({ "filter": {}, "limit": 100 }))["rows"].as_array().unwrap() {
        let t = call(&app, "tx.get", json!({ "id": r["id"] }));
        assert!(t["lines"].as_array().unwrap().iter().all(|l| l["item"].is_object()), "{t}");
    }
}
