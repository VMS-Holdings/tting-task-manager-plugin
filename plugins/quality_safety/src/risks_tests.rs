use crate::guard::bench::{Bench, whys};
use crate::risks::{call, detail, from_inspection, list};
use crate::store::{self, Cx, insert};
use plugin_kit::serde_json::{Value, json};

const DAY: &str = "2026-12-30T10:00";

fn risk(cx: &Cx, l: i64, s: i64, more: Value) -> Value {
    let mut set = json!({ "title": "끼임", "likelihood": l, "severity": s, "place": "1동" });
    set.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    call(cx, "risk.save", &json!({ "set": set })).unwrap()["record"].clone()
}

fn control(cx: &Cx, risk: &Value, weight: &str, evidence: &str) -> i64 {
    let args = json!({ "set": { "title": format!("대책 {weight}"), "evidence": evidence, "type": "engineer" }, "risk": risk["id"], "link": { "weight": weight } });
    call(cx, "control.save", &args).unwrap()["record"]["id"].as_i64().unwrap()
}

fn see(cx: &Cx, kind: &str, id: &Value) -> Value {
    detail(cx, &json!({ "kind": kind, "id": id })).unwrap()
}

#[test]
fn what_is_left_follows_the_checks() {
    let b = Bench::new();
    let cx = &b.at(DAY);
    let r = risk(cx, 4, 5, json!({}));
    assert_eq!((&r["status"], &r["now"]["level"], &r["over"], &r["no"]), (&json!("open"), &json!(4), &json!(true), &json!("RSK-01")));
    assert_eq!(r["register"]["title"], "위험 등록부");
    let (strong, some) = (control(cx, &r, "high", "high"), control(cx, &r, "mid", "mid"));
    assert_eq!(see(cx, "risk", &r["id"])["left"]["score"], 20, "a new control is not checked yet");
    let check = |id: i64, result: &str, date: &str| call(cx, "control.check", &json!({ "id": id, "result": result, "date": date, "by": { "name": "한도윤" } }));
    check(strong, "pass", "2026-12-29").unwrap();
    check(some, "part", "2026-12-29").unwrap();
    let now = see(cx, "risk", &r["id"]);
    assert_eq!((&now["left"]["score"], &now["left"]["level"], &now["why"]["exact"], &now["over"]), (&json!(5), &json!(2), &json!(0.65), &json!(false)));
    assert_eq!(now["controls"][1]["effect"], 0.1875);
    check(strong, "fail", "2026-12-28").unwrap();
    assert_eq!(see(cx, "control", &json!(strong))["health"], "good", "an older day does not count");
    check(strong, "fail", "2026-12-29").unwrap();
    assert_eq!(see(cx, "risk", &r["id"])["left"]["score"], 20);
    assert_eq!(check(strong, "pass", "2026-12-31").unwrap_err().1, "error.future");
    call(cx, "control.delete", &json!({ "ids": [strong] })).unwrap();
    assert_eq!(see(cx, "risk", &r["id"])["controls"].as_array().unwrap().len(), 1);
}

#[test]
fn an_inspection_checks_the_controls_of_its_checklist() {
    let b = Bench::new();
    let cx = &b.at(DAY);
    let r = risk(cx, 4, 5, json!({}));
    let id = control(cx, &r, "high", "high");
    let list = insert(cx, "checklist", "", "순회", &json!({}), false).unwrap();
    call(cx, "control.save", &json!({ "id": id, "set": { "verify": "checklist", "checklist": list.id } })).unwrap();
    let done = insert(cx, "inspection", "done", "순회 점검", &json!({ "checklist": { "id": list.id, "title": "순회" }, "at": cx.now, "inspector": null }), false).unwrap();
    let checks = || see(cx, "control", &json!(id))["checks"].as_array().unwrap().clone();
    for (pct, result) in [(92.3, "pass"), (70.0, "part"), (69.99, "fail")] {
        from_inspection(cx, &done, Some(pct)).unwrap();
        assert_eq!((checks().len(), &checks()[0]["result"]), (1, &json!(result)));
    }
    from_inspection(cx, &done, None).unwrap();
    assert!(checks().is_empty(), "without a score nothing is recorded");
    let bad = json!({ "id": id, "set": { "pass": 70, "part": 70 } });
    assert_eq!(call(cx, "control.save", &bad).unwrap_err().1, "error.invalid");
}

#[test]
fn an_acceptance_holds_until_its_day_and_for_its_score() {
    let b = Bench::new();
    let cx = &b.at(DAY);
    let r = risk(cx, 3, 4, json!({}));
    let id = r["id"].clone();
    let step = |name: &str, until: &str| call(cx, "risk.accept", &json!({ "id": id, "step": name, "why": "설비를 바꿀 때까지", "by": { "name": "한도윤" }, "until": until }));
    assert_eq!(step("ask", "2026-12-30").unwrap_err().1, "error.past");
    assert_eq!(whys(&step("accept", "2027-03-31").unwrap()), ["state"]);
    step("ask", "2027-03-31").unwrap();
    let ok = step("accept", "2027-03-31").unwrap()["record"].clone();
    assert_eq!((&ok["over"], &ok["accepted_until"], &ok["acceptance"]["valid"]), (&json!(false), &json!("2027-03-31"), &json!(true)));
    assert_eq!(see(&b.at("2027-03-31T23:59"), "risk", &id)["over"], false);
    let late = see(&b.at("2027-04-01T00:00"), "risk", &id);
    assert_eq!((&late["over"], &late["accepted_until"]), (&json!(true), &Value::Null));
    let worse = call(cx, "risk.save", &json!({ "id": id, "set": { "severity": 5 } })).unwrap();
    assert_eq!((&worse["record"]["left"]["score"], &worse["record"]["over"]), (&json!(15), &json!(true)));
    assert_eq!(step("withdraw", "").unwrap()["record"]["acceptance"]["state"], "withdrawn");
}

#[test]
fn nothing_is_over_a_register_without_a_limit() {
    let b = Bench::new();
    let cx = &b.at(DAY);
    let g = call(cx, "register.save", &json!({ "title": "정비동", "accept": null, "cycle": 1 })).unwrap()["record"]["id"].clone();
    assert_eq!(risk(cx, 5, 5, json!({ "register": g }))["over"], false);
    assert_eq!(risk(cx, 3, 3, json!({ "title": "아홉" }))["over"], false);
    assert_eq!(risk(cx, 2, 5, json!({ "title": "열", "register": null }))["over"], false, "in the first register");
}

#[test]
fn the_next_review_counts_from_opening_and_from_each_review() {
    let b = Bench::new();
    let cx = &b.at("2027-01-31T09:00");
    let r = risk(cx, 2, 2, json!({ "cycle": 1 }));
    assert_eq!((&r["next_review"], &r["review_due"]), (&json!("2027-02-28"), &json!(false)));
    let later = &b.at("2027-02-14T09:00");
    assert_eq!(see(later, "risk", &r["id"])["review_due"], true, "14 days before");
    let done = call(later, "risk.review", &json!({ "id": r["id"], "result": "same", "note": "" })).unwrap()["record"].clone();
    assert_eq!((&done["next_review"], &done["reviews"][0]["by"]), (&json!("2027-03-14"), &json!("박서진")));
    let none = call(later, "risk.save", &json!({ "id": r["id"], "set": { "cycle": 0 } })).unwrap();
    assert_eq!(none["record"]["next_review"], Value::Null);
}

#[test]
fn rows_that_cannot_come_in_say_why() {
    let b = Bench::new();
    let cx = &b.at(DAY);
    let rows = json!([{ "title": "추락", "likelihood": 9, "severity": "높음" }, { "title": "끼임", "likelihood": 2.5 }, { "title": "" }, { "title": "가".repeat(201) }, { "title": "감전", "likelihood": "", "severity": 3 }]);
    let added = call(cx, "risk.add", &json!({ "rows": rows })).unwrap();
    let why: Vec<&str> = added["skipped"].as_array().unwrap().iter().map(|x| x["why"].as_str().unwrap()).collect();
    assert_eq!((&added["n"], &added["skipped"][0]["title"], why), (&json!(1), &json!("추락"), vec!["sheet_bad.scale", "sheet_bad.scale", "sheet_bad.no_title", "sheet_bad.long"]));
}

#[test]
fn drafts_are_opened_only_with_both_numbers() {
    let b = Bench::new();
    let cx = &b.at(DAY);
    let rows = json!([{ "title": "추락", "place": "옥상", "likelihood": null, "severity": 5, "controls": [{ "name": "난간", "type": "engineer" }] },
        { "title": " 추락 ", "place": "옥상" }, { "title": "추락", "place": "창고", "likelihood": 2, "severity": 5, "controls": [{ "name": "난간" }] }]);
    let added = call(cx, "risk.add", &json!({ "rows": rows })).unwrap();
    assert_eq!((&added["n"], &added["skipped"][0]["why"]), (&json!(2), &json!("skip.same")));
    let id = &added["ids"][0];
    assert_eq!(whys(&call(cx, "risk.move", &json!({ "id": id, "to": "open" })).unwrap()), ["risk_score"]);
    let all = list(cx, &json!({ "kind": "risk", "f": {} })).unwrap();
    assert_eq!((&all["counts"]["draft"], &all["counts"]["open"], &all["counts"]["grid"]["now"][1][4]), (&json!(2), &json!(0), &json!(0)));
    assert_eq!(list(cx, &json!({ "kind": "control" })).unwrap()["rows"][0]["risks"], 2, "one control for both");
    call(cx, "risk.move", &json!({ "id": added["ids"][1], "to": "open" })).unwrap();
    let hit = list(cx, &json!({ "kind": "risk", "f": { "cell": { "likelihood": 2, "severity": 5, "which": "now" }, "bare": false } })).unwrap();
    assert_eq!((&hit["total"], &hit["counts"]["grid"]["now"][1][4]), (&json!(1), &json!(1)));
    assert_eq!(call(cx, "risk.move", &json!({ "id": added["ids"][1], "to": "closed" })).unwrap_err().1, "error.required");
    assert_eq!(whys(&call(cx, "risk.delete", &json!({ "ids": [added["ids"][1]] })).unwrap()), ["state"]);
    assert_eq!(call(cx, "risk.delete", &json!({ "ids": [id] })).unwrap()["n"], 1);
    let many = vec![json!({ "title": "x" }); 501];
    assert_eq!(call(cx, "risk.add", &json!({ "rows": many })).unwrap_err().1, "error.many");
}

#[test]
fn an_old_revision_is_not_saved() {
    let b = Bench::new();
    let cx = &b.at(DAY);
    let r = risk(cx, 3, 4, json!({}));
    let save = |rev: i64, force: bool| call(cx, "risk.save", &json!({ "id": r["id"], "rev": rev, "force": force, "set": { "place": format!("{rev}동") } })).unwrap();
    assert_eq!(save(1, false)["record"]["rev"], 2);
    assert_eq!(save(1, false)["conflict"]["place"], "1동");
    assert!(save(1, true)["record"].is_object());
    let moved = call(cx, "risk.move", &json!({ "id": r["id"], "rev": 1, "force": true, "to": "archived" })).unwrap();
    assert!(moved["conflict"].is_object(), "a state never goes over a newer one");
    let lines = store::history(cx.c, r["id"].as_i64().unwrap()).unwrap();
    assert_eq!(lines.len(), 1, "the same place again is no change");
    call(cx, "risk.save", &json!({ "id": r["id"], "set": { "owner": { "name": "한도윤" }, "place": "2동" } })).unwrap();
    let lines = store::history(cx.c, r["id"].as_i64().unwrap()).unwrap();
    assert_eq!((&lines[0]["field"], &lines[0]["new"], &lines[1]["old"]), (&json!("field.owner"), &json!("한도윤"), &json!("1동")));
}

#[test]
fn every_pack_is_complete() {
    let b = Bench::new();
    let packs = call(&b.at(DAY), "packs", &json!({})).unwrap();
    for p in packs["rows"].as_array().unwrap() {
        assert_eq!(p["risks"].as_array().unwrap().len(), 6);
        for r in p["risks"].as_array().unwrap() {
            let controls = r["controls"].as_array().unwrap();
            assert!((1..=3).contains(&controls.len()) && controls.iter().all(|c| c["name"] != "") && r["category"] != "", "{r}");
        }
        let n = |lang: &str| (1..=6).map(|n| b.env.texts.t(lang, &format!("pack.{}.r{n}", p["key"].as_str().unwrap()), &[]).split('|').count()).collect::<Vec<_>>();
        for lang in plugin_kit::LANGS.iter().filter(|l| b.env.texts.t(l, "pack.metal.name", &[]) != "pack.metal.name") {
            assert_eq!(n(lang), n("ko"), "{lang}");
        }
    }
}
