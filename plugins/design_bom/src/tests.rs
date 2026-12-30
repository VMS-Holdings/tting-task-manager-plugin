use crate::app::{Cx, This};
use crate::changes::{need, outcome};
use crate::effect::{self, Now, Rel};
use crate::model::{Exact, day_of, next_lot, number_text, plus, qty, qty_text, rev_after, rev_fits, rev_next, today};
use crate::out::{Sent, standing};
use crate::{docs, home, sample};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use plugin_kit::rpc::Rpc;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn open() -> Arc<App> {
    App::test(This, env!("CARGO_MANIFEST_DIR"), "ko")
}

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fails(app: &App, method: &str, args: Value) -> String {
    match app.call(method, &args) {
        Err(e) => e.1.split('|').next().unwrap_or_default().trim_start_matches("error.").to_string(),
        Ok(v) => panic!("{method} did not fail: {v}"),
    }
}

fn list(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap_or_else(|| panic!("not a list: {v}"))
}

fn n(v: &Value) -> i64 {
    v.as_i64().unwrap_or_else(|| panic!("not a number: {v}"))
}

/// Runs with the clock set back or ahead.
fn on_day(app: &App, day: &str, work: impl FnOnce(&Cx) -> Rpc) -> Value {
    let done = app.write(|c| {
        let mut cx = Cx::new(app, c, "me");
        cx.at = crate::model::noon(day);
        cx.today = day.into();
        work(&cx)
    });
    done.unwrap_or_else(|e| panic!("{e:?}"))
}

fn item(app: &App, name: &str, category: &str) -> i64 {
    n(&call(app, "items.save", json!({ "name": name, "category": category }))["id"])
}

fn row(item: i64, qty: &str) -> Value {
    json!({ "item": item, "qty": qty })
}

fn bom(app: &App, id: i64, rows: Value) -> Value {
    call(app, "items.save", json!({ "id": id, "bom": rows }))
}

fn upload(app: &App, name: &str, bytes: &[u8]) -> Value {
    let token = format!("{:x}", bytes.iter().fold(name.len() as u64 + 7, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(*b))));
    call(app, "upload.part", json!({ "token": token, "n": 0, "base64": STANDARD.encode(bytes) }));
    json!({ "token": token, "name": name })
}

fn change(app: &App, kind: &str, items: &[(i64, &str)], more: Value) -> i64 {
    let lines: Vec<Value> = items.iter().map(|(i, status)| json!({ "item": i, "next_status": status })).collect();
    let mut args = json!({ "kind": kind, "name": "변경", "lines": lines });
    for (k, v) in more.as_object().into_iter().flatten() {
        args[k] = v.clone();
    }
    n(&call(app, "changes.save", args)["id"])
}

fn approve(app: &App, id: i64) -> Value {
    let sent = call(app, "changes.submit", json!({ "id": id }));
    assert_eq!(sent["state"], "open", "{sent}");
    let done = call(app, "changes.decide", json!({ "id": id, "decision": "yes" }));
    assert_eq!(done["result"], "approved", "{done}");
    done
}

fn release(app: &App, items: &[(i64, &str)]) -> Value {
    approve(app, change(app, "eco", items, json!({})))
}

fn get(app: &App, id: i64) -> Value {
    call(app, "items.get", json!({ "id": id }))
}

fn named<'a>(rows: &'a Value, item: i64) -> &'a Value {
    list(rows).iter().find(|r| r["item"]["id"] == item).unwrap_or_else(|| panic!("no {item} in {rows}"))
}

fn keys(checks: &Value) -> Vec<&str> {
    list(checks).iter().map(|c| c["key"].as_str().unwrap().trim_start_matches("check.")).collect()
}

// ---------- plain arithmetic ----------
#[test]
fn versions_follow_each_other() {
    let after = |r: &str| rev_after(r).unwrap_or_else(|| "none".into());
    for (a, b) in [("A", "B"), ("H", "J"), ("N", "P"), ("P", "R"), ("R", "T"), ("W", "Y"), ("Y", "AA"), ("AH", "AJ"), ("AY", "BA"), ("YW", "YY"), ("YY", "none")] {
        assert_eq!(after(a), b, "after {a}");
    }
    for (a, b) in [("1", "2"), ("99", "100"), ("998", "999"), ("999", "none"), ("0", "none"), ("01", "none"), ("-1", "none"), ("I", "none")] {
        assert_eq!(after(a), b, "after {a}");
    }
}

#[test]
fn a_change_gives_the_version_of_its_status() {
    let next = |released, status, rev, to| rev_next(released, status, rev, to).unwrap_or_else(|| "none".into());
    assert_eq!(next(true, "proto", "1", "proto"), "2");
    assert_eq!(next(true, "proto", "1", "prod"), "A");
    assert_eq!(next(false, "design", "3", "proto"), "1");
    assert_eq!(next(false, "design", "", "prod"), "A");
    assert_eq!(next(true, "prod", "C", "old"), "C");
    assert_eq!(next(true, "proto", "2", "old"), "A");
    assert_eq!(next(true, "prod", "YY", "prod"), "none");
    assert_eq!(next(true, "proto", "999", "proto"), "none");
    for (status, rev, fits) in [("design", "", true), ("design", "999", true), ("design", "O", false), ("design", "01", false), ("proto", "B", false), ("proto", "7", true), ("prod", "1", false), ("prod", "AA", true), ("prod", "", false), ("prod", "a", false)] {
        assert_eq!(rev_fits(status, rev), fits, "{status} {rev}");
    }
}

#[test]
fn votes_decide() {
    assert_eq!([1, 2, 3, 4].map(|p| need("majority", p)), [1, 2, 2, 3]);
    assert_eq!((need("first", 5), need("all", 5)), (1, 5));
    assert_eq!(outcome("majority", 4, 0, 1), None);
    assert_eq!(outcome("majority", 4, 0, 2), Some(false));
    assert_eq!(outcome("majority", 4, 3, 1), Some(true));
    assert_eq!(outcome("majority", 2, 1, 0), None);
    assert_eq!(outcome("majority", 2, 1, 1), Some(false));
    assert_eq!(outcome("majority", 1, 1, 0), Some(true));
    assert_eq!(outcome("all", 3, 2, 0), None);
    assert_eq!(outcome("all", 3, 2, 1), Some(false));
    assert_eq!(outcome("all", 3, 3, 0), Some(true));
    assert_eq!((outcome("first", 3, 1, 0), outcome("first", 3, 0, 1), outcome("first", 3, 0, 0)), (Some(true), Some(false), None));
}

#[test]
fn quantities_are_exact() {
    assert_eq!(qty("2"), Some(20_000));
    assert_eq!(qty("999999.9999"), Some(9_999_999_999));
    assert_eq!(qty("0"), Some(0));
    for bad in ["", "-1", "1000000", "1.23456", "1.", ".5", "1e3", "2개", "1.2.3"] {
        assert_eq!(qty(bad), None, "{bad}");
    }
    assert_eq!((qty_text(3_333), qty_text(20_000), qty_text(36_000)), ("0.3333".into(), "2".into(), "3.6".into()));
    let of = |t: &str| Exact::parse(t).unwrap();
    let small = of("0.3333").times(of("0.3333")).unwrap();
    assert_eq!((small.text(), small.shown()), ("0.11108889".into(), "0.1111".into()));
    assert_eq!(of("3").times(of("0.1")).unwrap().text(), "0.3");
    assert_eq!(of("0.00005").shown(), "0.0001");
    assert_eq!(of("0.1").plus(of("0.2")).unwrap().text(), "0.3");
    let deep = (0..12).try_fold(Exact::ONE, |a, _| a.times(of("0.3333")));
    assert_eq!(deep.unwrap().shown(), "0");
    assert!((0..7).try_fold(Exact::ONE, |a, _| a.times(of("999999.9999"))).is_none());
}

#[test]
fn numbers_are_read_as_they_are_written() {
    let read = |t: &str, lang: &str| number_text(t, lang).unwrap_or_else(|| "none".into());
    for lang in ["ko", "es"] {
        for (text, want) in [("1,5", "1.5"), ("0,5", "0.5"), ("1,25", "1.25"), ("0,125", "0.125"), ("1.250", "1.250"), ("12,500.5", "12500.5"), ("12.500,5", "12500.5"), ("1,234,567", "1234567"),
            ("1.234.567", "1234567"), (" 1 200 ", "1200"), (".5", "0.5"), ("１２．５", "12.5"), ("1234,567", "1234.567"), ("1,23,4", "none"), ("1,2.3,4", "none"), ("1.", "none"), ("-5", "none"), ("2개", "none"), ("", "none"), (",", "none")] {
            assert_eq!(read(text, lang), want, "{text} {lang}");
        }
    }
    for (text, ko, es) in [("1,000", "1000", "1.000"), ("1,250", "1250", "1.250")] {
        assert_eq!((read(text, "ko"), read(text, "es"), read(text, "fr"), read(text, "pt-BR")), (ko.into(), es.into(), es.into(), es.into()));
    }
}

#[test]
fn a_decimal_comma_is_not_lost() {
    let app = open();
    let (p, c) = (item(&app, "조립", "assembly"), item(&app, "볼트", "fastener"));
    let m = call(&app, "bom.match", json!({ "rows": [["볼트", "1,5"], ["볼트", "0,5"], ["볼트", "1,000"], ["볼트", "1,5,0"]], "header": null, "columns": ["name", "qty"] }));
    assert_eq!([0, 1, 2, 3].map(|i| m["rows"][i]["qty"].clone()), ["1.5", "0.5", "1000", "1,5,0"].map(|t| json!(t)));
    assert_eq!((&m["errors"], &m["rows"][3]["problem"]), (&json!(1), &json!("qty")));
    call(&app, "items.save", json!({ "id": p, "weight": "0,5", "bom": [row(c, "1,25")] }));
    assert_eq!((&get(&app, p)["weight"], &call(&app, "bom.tree", json!({ "id": p }))["rows"][0]["qty"]), (&json!("0.5"), &json!("1.25")));
    release(&app, &[(c, "prod")]);
    assert_eq!(fails(&app, "lots.make", json!({ "item": c, "qty": "1,5", "due": today() })), "run");
}

fn rel(id: i64, rev: &str, day: &str, dates: Option<(&str, &str)>, lot: Option<i64>) -> Rel {
    Rel { id, rev: rev.into(), status: "prod".into(), day: day.into(), start: dates.map(|d| d.0.into()), end: dates.map(|d| d.1.into()), lot }
}

fn at(today: &str, next_lot: i64, oldest: Option<i64>) -> Now {
    Now { today: today.into(), next_lot, oldest }
}

fn a_and_b() -> Vec<Rel> {
    vec![rel(1, "A", "2027-01-04", None, None), rel(2, "B", "2027-01-28", Some(("2027-02-01", "2027-02-05")), None)]
}

#[test]
fn the_version_in_use_depends_on_the_day() {
    let rels = a_and_b();
    let now = |day: &str| effect::when(&rels, &at(day, 1, None));
    let phases = |day: &str| [0, 1].map(|i| effect::phase(&rels, i, &at(day, 1, None)));
    assert_eq!((now("2027-01-31")["rev"].as_str(), now("2027-02-01")["rev"].as_str()), (Some("A"), Some("B")));
    assert_eq!(now("2027-01-31")["next"], json!({ "rev": "B", "start": "2027-02-01", "lot": null }));
    assert_eq!(phases("2027-01-31"), ["usable", "soon"]);
    assert_eq!(phases("2027-02-01"), ["usable", "usable"]);
    assert_eq!(phases("2027-02-05"), ["usable", "usable"]);
    assert_eq!(phases("2027-02-06"), ["done", "usable"]);
    let mut more = rels.clone();
    more.push(rel(3, "C", "2027-02-10", None, None));
    let on = at("2027-02-10", 1, None);
    assert_eq!([0, 1, 2].map(|i| effect::phase(&more, i, &on)), ["done", "done", "usable"]);
    assert_eq!(effect::when(&[], &on)["kind"], "none");
    let coming = vec![rel(1, "A", "2027-01-01", Some(("2027-02-01", "2027-02-01")), None)];
    let soon = effect::when(&coming, &at("2027-01-15", 1, None));
    assert_eq!((&soon["kind"], &soon["rev"], &soon["next"]["rev"]), (&json!("soon"), &json!(""), &json!("A")));
}

#[test]
fn a_first_lot_alone_does_not_end_the_old_version() {
    let rels = vec![rel(1, "A", "2027-01-04", None, None), rel(2, "B", "2027-01-28", None, Some(12))];
    let now = effect::when(&rels, &at("2027-03-01", 10, Some(9)));
    assert_eq!((&now["kind"], &now["rev"], &now["next"]), (&json!("lot"), &json!("A"), &json!({ "rev": "B", "start": null, "lot": 12 })));
    assert_eq!(effect::phase(&rels, 0, &at("2027-03-01", 12, Some(11))), "usable");
    assert_eq!(effect::phase(&rels, 0, &at("2027-03-01", 12, None)), "done");
    assert_eq!(effect::phase(&rels, 0, &at("2027-03-01", 14, Some(12))), "done");
    assert_eq!(effect::when(&rels, &at("2027-03-01", 14, Some(12)))["rev"], "B");
}

#[test]
fn a_lot_takes_its_version() {
    let pick = |rels: &[Rel], n, day: &str| effect::for_lot(rels, n, day).map(|(i, future)| (rels[i].rev.clone(), future));
    let by_lot = vec![rel(1, "A", "2027-01-04", None, None), rel(2, "B", "2027-01-28", Some(("2027-02-01", "2027-02-05")), Some(12))];
    assert_eq!([11, 12, 13].map(|n| pick(&by_lot, n, "2027-01-29").unwrap().0), ["A", "B", "B"]);
    let rels = a_and_b();
    assert_eq!(pick(&rels, 1, "2027-01-31"), Some(("A".into(), false)));
    assert_eq!(effect::change_ahead(&rels, 0, 1, "2027-01-31").unwrap()["vars"], json!({ "day": "2027-02-01", "rev": "B" }));
    assert_eq!(effect::change_ahead(&by_lot, 0, 11, "2027-01-31").unwrap()["vars"]["lot"], "LOT-00012");
    let coming = vec![rel(1, "A", "2027-01-04", Some(("2027-05-01", "2027-05-01")), None), rel(2, "B", "2027-01-05", Some(("2027-04-01", "2027-04-01")), None)];
    assert_eq!(pick(&coming, 1, "2027-01-31"), Some(("B".into(), true)));
    assert_eq!(pick(&[], 1, "2027-01-31"), None);
}

#[test]
fn lots_are_warned_about_an_old_version() {
    let warn = |rels: &[Rel], n, day: &str, due: &str| effect::warn(rels, 0, n, day, due).map_or("none".into(), |w| format!("{} {}", w["level"].as_str().unwrap(), w["why"].as_str().unwrap()));
    let rels = a_and_b();
    assert_eq!(warn(&rels, 1, "2027-02-03", "2027-02-20"), "amber due");
    assert_eq!(warn(&rels, 1, "2027-02-06", "2027-02-20"), "red date");
    assert_eq!(warn(&rels, 1, "2027-02-05", "2027-02-05"), "none");
    let by_lot = |lot| vec![rel(1, "A", "2027-01-04", None, None), rel(2, "B", "2027-01-28", Some(("2027-02-01", "2027-02-05")), Some(lot))];
    assert_eq!(warn(&by_lot(12), 12, "2027-01-29", "2027-01-30"), "red lot");
    assert_eq!(warn(&by_lot(13), 12, "2027-03-01", "2027-03-30"), "none");
    let mut old = a_and_b();
    old[1].status = "old".into();
    assert_eq!(warn(&old, 1, "2027-02-06", "2027-02-20"), "red old");
}

#[test]
fn days_go_over_months_and_leap_years() {
    let first = |d: &str| effect::first_days(d);
    assert_eq!(first("2026-12-31"), ("2027-01-01".into(), "2027-01-02".into()));
    assert_eq!(first("2027-01-31"), ("2027-02-01".into(), "2027-02-02".into()));
    assert_eq!(first("2028-02-28"), ("2028-02-29".into(), "2028-03-01".into()));
}

fn sent(rel: i64, rev: &str, due: &str, opened: bool, confirmed: bool) -> Sent {
    Sent { line: rel, delivery: rel, rel, rev: rev.into(), status: "prod".into(), due: Some(due.into()), day: "2027-01-01".into(), opened, confirmed }
}

#[test]
fn suppliers_stand_where_their_answers_put_them() {
    let state = |sent: &[Sent]| standing("B", "prod", sent, "2027-01-10").state;
    let a = sent(1, "A", "2027-01-02", true, true);
    assert_eq!(state(&[]), "none");
    assert_eq!(state(std::slice::from_ref(&a)), "old");
    assert_eq!(state(&[a.clone(), sent(2, "B", "2027-01-10", false, false)]), "waiting");
    assert_eq!(state(&[a.clone(), sent(2, "B", "2027-01-10", true, false)]), "opened");
    assert_eq!(state(&[a.clone(), sent(2, "B", "2027-01-09", true, false)]), "late");
    assert_eq!(standing("B", "prod", &[sent(2, "B", "2027-01-07", false, false)], "2027-01-10").days_late, 3);
    assert_eq!(state(&[a, sent(2, "B", "2027-01-01", true, true)]), "latest");
    assert_eq!(standing("B", "old", &[sent(2, "B", "2027-01-01", true, true)], "2027-01-10").state, "old");
    assert_eq!(state(&[sent(2, "B", "2027-01-01", true, true), sent(5, "B", "2027-01-20", false, false)]), "waiting");
}

#[test]
fn file_names_work_everywhere() {
    assert_eq!(docs::safe_name("a/b:c*?.pdf"), "a_b_c__.pdf");
    assert_eq!(docs::safe_name("CON.txt"), "_CON.txt");
    assert_eq!(docs::safe_name(" .. "), "file");
    assert_eq!(docs::safe_name("이름.  .xlsx"), "이름.xlsx");
    assert!(docs::safe_name(&"가".repeat(300)).len() <= 180);
}

// ---------- items ----------
#[test]
fn numbers_are_given_once() {
    let app = open();
    let a = call(&app, "items.save", json!({ "name": "가", "category": "made" }));
    assert_eq!(a["number"], "100-00001");
    let b = call(&app, "items.save", json!({ "name": "나", "category": "made" }));
    call(&app, "items.delete", json!({ "id": b["id"] }));
    assert_eq!(call(&app, "items.save", json!({ "name": "다", "category": "made" }))["number"], "100-00003");
    assert_eq!(call(&app, "items.category", json!({ "id": a["id"], "category": "raw" }))["number"], "500-00001");
    app.db().unwrap().execute("UPDATE counters SET n = 99999 WHERE key = '100'", []).unwrap();
    assert_eq!(call(&app, "items.save", json!({ "name": "라", "category": "made" }))["number"], "100-100000");
}

#[test]
fn fields_are_checked() {
    let app = open();
    let with = |more: Value| {
        let mut a = json!({ "name": "가", "category": "made" });
        a.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        a
    };
    assert_eq!(fails(&app, "items.save", with(json!({ "name": " " }))), "name");
    assert_eq!(fails(&app, "items.save", with(json!({ "name": "가".repeat(121) }))), "name_long");
    assert_eq!(fails(&app, "items.save", with(json!({ "ext": "x".repeat(26) }))), "ext_long");
    assert_eq!(fails(&app, "items.save", with(json!({ "weight": "-1" }))), "weight");
    let a = call(&app, "items.save", with(json!({ "ext": " Ab-1 ", "weight": "0.42", "labels": ["a, b", "a", " "] })));
    assert_eq!(fails(&app, "items.save", with(json!({ "ext": "aB-1" }))), "ext_used");
    let one = get(&app, n(&a["id"]));
    assert_eq!((&one["weight"], &one["labels"], &one["status"], &one["rev"]), (&json!("0.42"), &json!(["a", "b"]), &json!("design"), &json!("")));
    let same = call(&app, "items.save", json!({ "id": a["id"], "v": a["v"], "name": "가" }));
    assert_eq!(same["v"], a["v"], "nothing changed, so nothing is written down");
}

#[test]
fn two_hands_on_one_item() {
    let app = open();
    let (p, c) = (item(&app, "조립", "assembly"), item(&app, "볼트", "fastener"));
    let first = bom(&app, p, json!([row(c, "2")]));
    let key = call(&app, "bom.tree", json!({ "id": p }))["rows"][0]["key"].clone();
    app.write(|conn| crate::app::route(&Cx::new(&app, conn, "ai"), "items.save", &json!({ "id": p, "bom": [{ "key": key, "item": c, "qty": "3", "seq": "1" }] }))).unwrap();
    let args = json!({ "id": p, "v": first["v"], "name": "내 것" });
    let said = call(&app, "items.save", args.clone())["conflict"].clone();
    assert_eq!((&said["by"], &said["gone"]), (&json!("ai"), &json!(false)));
    assert_eq!(said["diffs"], json!([{ "field": "bom:400-00001 볼트", "old": "2", "new": "3" }]));
    assert_eq!(get(&app, p)["name"], "조립");
    let mut mine = args;
    mine["force"] = json!(true);
    call(&app, "items.save", mine);
    assert_eq!(get(&app, p)["name"], "내 것");
    let gone = item(&app, "잠깐", "made");
    call(&app, "items.delete", json!({ "id": gone }));
    assert_eq!(call(&app, "items.save", json!({ "id": gone, "v": 1, "name": "x" }))["conflict"]["gone"], true);
    assert_eq!(fails(&app, "items.save", json!({ "id": gone, "name": "x" })), "gone");
}

#[test]
fn a_locked_item_says_which_change_holds_it() {
    let app = open();
    let a = item(&app, "가", "made");
    let id = change(&app, "eco", &[(a, "prod")], json!({}));
    assert_eq!(get(&app, a)["draft"]["state"], "draft");
    call(&app, "changes.submit", json!({ "id": id }));
    assert_eq!(fails(&app, "items.save", json!({ "id": a, "name": "x" })), "locked");
    let v = get(&app, a)["v"].clone();
    assert_eq!(call(&app, "items.save", json!({ "id": a, "v": v, "name": "x" }))["conflict"]["locked"]["number"], "ECO-00001");
    assert_eq!(fails(&app, "docs.link", json!({ "item": a, "docs": [] })), "locked");
    assert_eq!(get(&app, a)["can"]["delete"]["key"], "in_change");
    call(&app, "changes.withdraw", json!({ "id": id }));
    call(&app, "items.save", json!({ "id": a, "name": "x" }));
    assert_eq!(fails(&app, "changes.reopen", json!({ "id": id })), "not_open");
}

#[test]
fn the_changed_mark_goes_when_all_is_as_released() {
    let app = open();
    let (p, c) = (item(&app, "조립", "assembly"), item(&app, "볼트", "fastener"));
    bom(&app, p, json!([row(c, "2")]));
    release(&app, &[(p, "prod"), (c, "prod")]);
    assert_eq!(get(&app, p)["changed"], false);
    bom(&app, p, json!([row(c, "3")]));
    assert_eq!(get(&app, p)["changed"], true);
    bom(&app, p, json!([row(c, "2")]));
    assert_eq!(get(&app, p)["changed"], false);
    release(&app, &[(c, "prod")]);
    assert_eq!(get(&app, p)["changed"], false, "a child that moved on is not a change here");
    call(&app, "items.save", json!({ "id": p, "descr": "x", "bom": [] }));
    let look = call(&app, "items.revert_look", json!({ "id": p }));
    assert_eq!((list(&look["diffs"]).len(), list(&look["lost"]).len()), (2, 0));
    call(&app, "items.revert", json!({ "id": p }));
    let back = get(&app, p);
    assert_eq!((&back["changed"], &back["descr"], &back["bom_count"]), (&json!(false), &json!(""), &json!(1)));
    assert_eq!(fails(&app, "items.revert", json!({ "id": p })), "nothing");
    assert_eq!(fails(&app, "items.delete", json!({ "id": p })), "released");
}

#[test]
fn deleting_copying_and_naming_a_design() {
    let app = open();
    let (p, c) = (item(&app, "조립", "assembly"), item(&app, "볼트", "fastener"));
    call(&app, "items.save", json!({ "id": p, "ext": "P-1", "bom": [row(c, "2")] }));
    assert_eq!(fails(&app, "items.delete", json!({ "id": c })), "in_bom");
    assert_eq!(fails(&app, "items.category", json!({ "id": p, "category": "made" })), "category_kept");
    let copy = get(&app, n(&call(&app, "items.copy", json!({ "id": p, "suffix": " (복사)" }))["id"]));
    assert_eq!((&copy["name"], &copy["ext"], &copy["bom_count"], &copy["rev"]), (&json!("조립 (복사)"), &json!(""), &json!(1), &json!("")));
    call(&app, "items.label", json!({ "id": p, "rev": "aa", "memo": "보고용" }));
    call(&app, "items.label", json!({ "id": p, "rev": "AA", "memo": "" }));
    assert_eq!(get(&app, p)["rev"], "AA");
    assert_eq!(fails(&app, "items.label", json!({ "id": p, "rev": "O" })), "rev_bad");
    assert_eq!(list(&call(&app, "items.history", json!({ "id": p }))["rows"]).iter().filter(|h| h["kind"] == "label").count(), 2);
    call(&app, "items.delete", json!({ "id": p }));
    assert_eq!(fails(&app, "items.get", json!({ "id": p })), "gone");
}

#[test]
fn the_list_finds_filters_and_sorts() {
    let app = open();
    for (name, category) in [("나 50%", "made"), ("가", "assembly"), ("다", "doc")] {
        item(&app, name, category);
    }
    let names = |a: Value| list(&call(&app, "items.list", a)["rows"]).iter().map(|r| r["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names(json!({ "sort": "name" })), ["가", "나 50%", "다"]);
    assert_eq!(names(json!({ "sort": "name", "desc": true, "limit": 1, "offset": 1 })), ["나 50%"]);
    assert_eq!(names(json!({ "q": "0%" })), ["나 50%"]);
    assert_eq!(names(json!({ "q": "%" })), ["나 50%"]);
    assert_eq!(names(json!({ "kind": "part" })), ["나 50%"]);
    assert_eq!(names(json!({ "kind": "doc", "status": "design" })), ["다"]);
    assert_eq!(names(json!({ "changed": true })), Vec::<String>::new());
    assert_eq!(call(&app, "search", json!({ "q": "가" }))["items"][0]["name"], "가");
}

// ---------- BOM ----------
#[test]
fn quantities_add_up_along_every_path() {
    let app = open();
    let (part, low, high, product) = (item(&app, "부품", "made"), item(&app, "하위조립", "assembly"), item(&app, "상위조립", "assembly"), item(&app, "제품", "product"));
    bom(&app, low, json!([row(part, "2")]));
    bom(&app, high, json!([row(part, "5"), row(low, "1")]));
    bom(&app, product, json!([row(part, "3"), row(high, "1")]));
    let used = call(&app, "items.used", json!({ "id": part }))["rows"].clone();
    let q = |i| named(&used, i)["qty"].as_str().unwrap().to_string();
    assert_eq!((q(low), q(high), q(product)), ("2".into(), "5".into(), "10".into()));
    let through = call(&app, "items.used", json!({ "id": low }))["rows"].clone();
    assert_eq!((list(&through).len(), &named(&through, product)["indirect"]), (2, &json!(true)));
    let sum = call(&app, "bom.rollup", json!({ "id": product }))["rows"].clone();
    assert_eq!((list(&sum).len(), &named(&sum, part)["qty"]), (1, &json!("10")));
    let empty = item(&app, "빈 조립", "assembly");
    bom(&app, product, json!([row(empty, "4"), row(part, "0")]));
    let sum = call(&app, "bom.rollup", json!({ "id": product }))["rows"].clone();
    assert_eq!((&named(&sum, empty)["qty"], &named(&sum, part)["qty"]), (&json!("4"), &json!("0")));
    let tree = call(&app, "bom.tree", json!({ "id": high }))["rows"].clone();
    assert_eq!(list(&tree).iter().map(|r| n(&r["level"])).collect::<Vec<_>>(), [1, 1, 2]);
    assert_eq!((&tree[2]["parent_key"], &tree[1]["has"]), (&tree[1]["key"], &json!(true)));
}

#[test]
fn a_number_too_large_is_not_shown() {
    let app = open();
    let mut below = item(&app, "부품", "made");
    for i in 0..8 {
        let up = item(&app, &format!("단계 {i}"), "assembly");
        bom(&app, up, json!([row(below, "999999.9999")]));
        below = up;
    }
    assert_eq!(call(&app, "bom.rollup", json!({ "id": below }))["rows"][0]["qty"], Value::Null);
}

#[test]
fn nothing_holds_itself() {
    let app = open();
    let (a, b, c) = (item(&app, "가", "assembly"), item(&app, "나", "assembly"), item(&app, "다", "assembly"));
    bom(&app, a, json!([row(b, "1")]));
    bom(&app, b, json!([row(c, "1")]));
    assert_eq!(fails(&app, "items.save", json!({ "id": c, "bom": [row(a, "1")] })), "loop");
    assert_eq!(fails(&app, "items.save", json!({ "id": c, "bom": [row(c, "1")] })), "self");
    assert_eq!(call(&app, "bom.can_add", json!({ "id": c, "items": [a, b, c] }))["no"], json!({ a.to_string(): "loop", b.to_string(): "loop", c.to_string(): "self" }));
    let linked = json!({ "id": c, "mode": "add", "rows": [{ "line": 1, "level": 1, "act": "link", "item": { "id": a }, "qty": "1", "name": "가" }] });
    assert_eq!(fails(&app, "bom.import", linked), "loop");
    release(&app, &[(a, "prod"), (b, "prod"), (c, "prod")]);
    bom(&app, b, json!([]));
    bom(&app, c, json!([row(b, "1")]));
    assert_eq!(fails(&app, "items.revert", json!({ "id": b })), "loop");
    let pinned = json!([{ "item": a, "qty": "1", "pin": get(&app, a)["last"]["rel"] }]);
    assert_eq!(fails(&app, "items.save", json!({ "id": c, "bom": pinned })), "loop", "the pinned version still holds it");
}

#[test]
fn rows_keep_their_key_and_take_the_next_place() {
    let app = open();
    let (p, a, b) = (item(&app, "조립", "assembly"), item(&app, "가", "made"), item(&app, "나", "made"));
    bom(&app, p, json!([row(a, "1"), { "item": b, "qty": "2", "seq": "30" }, row(a, "3")]));
    let first = call(&app, "bom.tree", json!({ "id": p }))["rows"].clone();
    assert_eq!(list(&first).iter().map(|r| r["seq"].as_str().unwrap()).collect::<Vec<_>>(), ["1", "30", "31"]);
    let kept = json!([row(b, "9"), { "key": first[2]["key"], "item": a, "qty": "3", "seq": "31" }, { "key": first[0]["key"], "item": a, "qty": "1", "seq": "1" }]);
    bom(&app, p, kept);
    let then = call(&app, "bom.tree", json!({ "id": p }))["rows"].clone();
    assert_eq!((&then[1]["key"], &then[2]["key"], &then[0]["qty"]), (&first[2]["key"], &first[0]["key"], &json!("9")));
    assert_eq!(fails(&app, "items.save", json!({ "id": p, "bom": [row(a, "")] })), "qty_empty");
    assert_eq!(fails(&app, "items.save", json!({ "id": p, "bom": [row(a, "1000000")] })), "qty");
    assert_eq!(fails(&app, "items.save", json!({ "id": a, "bom": [row(b, "1")] })), "no_bom");
}

#[test]
fn a_pinned_row_tells_about_a_newer_version() {
    let app = open();
    let (p, c) = (item(&app, "조립", "assembly"), item(&app, "볼트", "fastener"));
    release(&app, &[(c, "prod")]);
    bom(&app, p, json!([{ "item": c, "qty": "1", "pin": get(&app, c)["last"]["rel"] }]));
    release(&app, &[(c, "prod")]);
    let r = call(&app, "bom.tree", json!({ "id": p }))["rows"][0].clone();
    assert_eq!((&r["rev"], &r["newer"]), (&json!("A"), &json!("B")));
}

#[test]
fn rows_of_a_file_find_their_items() {
    let app = open();
    let top = item(&app, "조립", "assembly");
    let bolt = n(&call(&app, "items.save", json!({ "name": "볼트", "category": "fastener", "ext": "B-1" }))["id"]);
    let (_x, _y) = (item(&app, "와셔", "fastener"), item(&app, "와셔", "fastener"));
    let done = item(&app, "하위", "assembly");
    release(&app, &[(done, "prod")]);
    let rows = json!([["품번", "이름", "수량", "단계"], ["", "", "", ""], [" b-1 ", "", "1,200", "1"], ["", "와셔", "2", "1"], ["", "새 조립", "1", "1"], ["", "새 부품", "", "2"],
        ["800-00002", "", "1", "1"], ["", "안쪽", "1", "2"], ["", "먼 것", "1", "4"], ["800-00001", "", "1", "1"]]);
    let m = call(&app, "bom.match", json!({ "id": top, "rows": rows, "header": 0, "columns": ["number", "name", "qty", "level"] }));
    let r = &m["rows"];
    let of = |i: usize, k: &str| r[i][k].clone();
    assert_eq!((of(0, "line"), of(0, "how"), of(0, "qty"), r[0]["item"]["id"].clone()), (json!(2), json!("ext"), json!("1200"), json!(bolt)));
    assert_eq!((of(1, "act"), list(&r[1]["choices"]).len(), of(1, "item")), (json!("choose"), 2, Value::Null));
    assert_eq!((of(2, "act"), of(3, "problem"), of(4, "kept_bom")), (json!("new"), json!("qty"), json!(true)));
    assert_eq!((of(6, "problem"), of(7, "problem"), &m["errors"]), (json!("level"), json!("loop"), &json!(3)));
    let hinted = call(&app, "bom.match", json!({ "rows": [["볼트류", "1"]], "header": null, "columns": ["name", "qty"], "hints": { "0": bolt } }));
    assert_eq!((&hinted["rows"][0]["how"], &hinted["rows"][0]["act"]), (&json!("ai"), &json!("link")));
}

#[test]
fn an_import_builds_every_level() {
    let app = open();
    let done = item(&app, "끝난 조립", "assembly");
    release(&app, &[(done, "prod")]);
    let new = |level: i64, name: &str, qty: &str| json!({ "level": level, "act": "new", "name": name, "qty": qty });
    let kept = json!({ "level": 1, "act": "link", "item": { "id": done }, "qty": "1" });
    let rows = json!([new(1, "모듈", "2"), new(2, "부품", "3"), kept, new(2, "안 들어감", "1"), { "level": 1, "act": "skip", "name": "뺌" }, new(2, "같이 빠짐", ""), new(1, "부품", "1")]);
    let made = call(&app, "bom.import", json!({ "parent": { "name": "새 제품", "category": "product" }, "mode": "add", "rows": rows }));
    assert_eq!((&made["made"], &made["kept"]), (&json!(2), &json!(["800-00001 끝난 조립"])));
    let tree = call(&app, "bom.tree", json!({ "id": made["id"] }))["rows"].clone();
    assert_eq!(list(&tree).iter().map(|r| r["item"]["name"].as_str().unwrap()).collect::<Vec<_>>(), ["모듈", "부품", "끝난 조립", "부품"]);
    assert_eq!(call(&app, "bom.rollup", json!({ "id": made["id"] }))["rows"][0]["qty"], "7");
    let again = json!({ "id": made["id"], "v": made["v"], "mode": "replace", "rows": [new(1, "하나", "1")] });
    call(&app, "bom.import", again.clone());
    assert_eq!(get(&app, n(&made["id"]))["bom_count"], 1);
    assert_eq!(call(&app, "bom.import", again)["conflict"]["gone"], false);
    assert_eq!(fails(&app, "bom.import", json!({ "id": made["id"], "rows": [{ "level": 1, "act": "choose" }] })), "rows_open");
    assert_eq!(fails(&app, "bom.import", json!({ "id": made["id"], "rows": vec![new(1, "x", "1"); 2001] })), "rows_many");
}

#[test]
fn an_import_says_what_it_left_out() {
    let app = open();
    let top = item(&app, "제품", "product");
    let done = item(&app, "끝난 조립", "assembly");
    release(&app, &[(done, "prod")]);
    let new = |level: i64, name: &str| json!({ "level": level, "act": "new", "name": name, "qty": "1" });
    let rows = json!([{ "level": 1, "act": "skip", "name": "조립 A", "qty": "1" }, new(2, "a"), new(2, "b"), new(1, "c")]);
    let out = call(&app, "bom.import", json!({ "id": top, "mode": "add", "rows": rows }));
    assert_eq!((&out["put"], &out["made"], &out["left"]), (&json!(1), &json!(1), &json!(2)));
    let rows = json!([{ "level": 1, "act": "link", "item": { "id": done }, "qty": "1" }, new(2, "d")]);
    let out = call(&app, "bom.import", json!({ "id": top, "mode": "add", "rows": rows }));
    assert_eq!((&out["put"], &out["made"], &out["left"], list(&out["kept"]).len()), (&json!(1), &json!(0), &json!(1), 1));
}

#[test]
fn a_picked_item_is_checked_again() {
    let app = open();
    let (top, low, part, other) = (item(&app, "위", "assembly"), item(&app, "아래", "assembly"), item(&app, "부품", "made"), item(&app, "가운데", "assembly"));
    bom(&app, top, json!([row(low, "1")]));
    let doc = item(&app, "도면", "doc");
    let ask = |id: i64, picks: Value| {
        let rows = json!([["700-00001", "", "1", "1"], ["800-00001", "", "1", "1"], ["", "x", "1", "1"]]);
        call(&app, "bom.match", json!({ "id": id, "rows": rows, "header": null, "columns": ["number", "name", "qty", "level"], "picks": picks }))["rows"].clone()
    };
    let r = ask(low, json!({}));
    assert_eq!((&r[0]["item"]["id"], &r[0]["problem"], &r[1]["problem"], &r[2]["problem"]), (&json!(doc), &json!("doc"), &json!("loop"), &Value::Null));
    let r = ask(low, json!({ "0": part, "1": part, "2": top }));
    assert_eq!((&r[0]["problem"], &r[1]["problem"], &r[2]["problem"]), (&Value::Null, &Value::Null, &json!("loop")));
    assert_eq!((&r[0]["how"], &r[0]["act"]), (&json!("pick"), &json!("link")));
    let nested = json!([["", "가운데", "1", "1"], ["", "부품", "1", "2"], ["", "아래", "1", "1"], ["", "위", "1", "2"]]);
    let m = call(&app, "bom.match", json!({ "id": other, "rows": nested, "header": null, "columns": ["number", "name", "qty", "level"] }));
    assert_eq!((&m["rows"][0]["problem"], &m["rows"][1]["problem"], &m["rows"][3]["problem"]), (&json!("loop"), &Value::Null, &json!("loop")));
}

#[test]
fn the_rows_to_edit_are_never_cut() {
    let app = open();
    let mut below = item(&app, "부품", "made");
    for i in 0..5 {
        let up = item(&app, &format!("단계 {i}"), "assembly");
        bom(&app, up, json!([row(below, "1"), row(below, "1"), row(below, "1"), row(below, "1"), row(below, "1"), row(below, "1"), row(below, "1"), row(below, "1")]));
        below = up;
    }
    let all = call(&app, "bom.tree", json!({ "id": below }));
    assert_eq!((list(&all["rows"]).len(), &all["more"]), (20_000, &json!(true)));
    let first = call(&app, "bom.tree", json!({ "id": below, "depth": 1 }));
    assert_eq!((list(&first["rows"]).len(), &first["rows"][7]["has"], first["more"].is_null()), (8, &json!(true), true));
}

// ---------- drawings ----------
#[test]
fn an_old_version_of_a_drawing_shows_its_own_file() {
    let app = open();
    let (part, other) = (item(&app, "부품", "made"), item(&app, "다른 것", "made"));
    let doc = n(&call(&app, "docs.add", json!({ "item": part, "rows": [{ "upload": upload(&app, "a.svg", b"<svg/>"), "name": "도면" }] }))["ids"][0]);
    release(&app, &[(part, "prod")]);
    let find = |id: i64| list(&call(&app, "items.history", json!({ "id": id }))["rows"]).iter().find(|h| h["kind"] == "release").unwrap()["id"].clone();
    let (then, of_part) = (find(doc), find(part));
    call(&app, "docs.file", json!({ "doc": doc, "upload": upload(&app, "b.svg", b"<svg></svg>") }));
    call(&app, "docs.draws", json!({ "doc": doc, "draws": other }));
    let old = call(&app, "docs.files", json!({ "doc": doc, "hist": then }));
    assert_eq!((list(&old["rows"]).len(), &old["rows"][0]["n"], &old["rows"][0]["now"]), (1, &json!(1), &json!(true)));
    assert_eq!((&old["draws"]["id"], &old["draws_rev"], &old["doc"]["rev"]), (&json!(part), &json!("A"), &json!("A")));
    assert_eq!(call(&app, "items.get", json!({ "id": doc, "hist": then }))["file"]["name"], "a.svg");
    let in_part = call(&app, "items.get", json!({ "id": part, "hist": of_part }))["docs"][0].clone();
    assert_eq!((&in_part["file"]["n"], &in_part["draws"]["id"], &in_part["draws_rev"]), (&json!(1), &json!(part), &json!("A")));
    let now = call(&app, "docs.files", json!({ "doc": doc }));
    assert_eq!((list(&now["rows"]).len(), &now["draws"]["id"], &now["draws_rev"]), (2, &json!(other), &Value::Null));
}

#[test]
fn a_number_or_version_that_cannot_be_used_is_refused() {
    let app = open();
    let part = n(&call(&app, "items.save", json!({ "name": "부품", "category": "made", "ext": "AX-1" }))["id"]);
    let add = |rows: Value| app.call("docs.add", &json!({ "item": part, "rows": rows })).map_err(|e| e.1);
    let up = upload(&app, "a.pdf", b"1");
    let r = |name: &str, number: &str, rev: &str| json!({ "upload": up, "name": name, "number": number, "rev": rev });
    let said = |e: Result<Value, String>| { let e = e.unwrap_err(); let (k, v) = e.split_once('|').unwrap(); (k.to_string(), plugin_kit::serde_json::from_str::<Value>(v).unwrap()) };
    assert_eq!(said(add(json!([r("하나", "", "A"), r("둘", "ax-1", "")]))), ("error.ext_used".into(), json!({ "ext": "ax-1", "name": "100-00001 부품", "row": 1 })));
    assert_eq!(said(add(json!([r("하나", "", "I")]))), ("error.rev_bad".into(), json!({ "rev": "I", "row": 0 })));
    assert_eq!(said(add(json!([r("하나", &"x".repeat(26), "")]))), ("error.ext_long".into(), json!({ "row": 0 })));
    assert_eq!(said(add(json!([r("하나", "D-1", ""), r("둘", "d-1", "")]))), ("error.ext_used".into(), json!({ "ext": "d-1", "name": "하나", "row": 1 })));
    assert_eq!(call(&app, "items.list", json!({}))["total"], 1);
    let made = add(json!([r("하나", "D-1", "2")])).unwrap();
    let one = get(&app, n(&made["ids"][0]));
    assert_eq!((&one["ext"], &one["rev"]), (&json!("D-1"), &json!("2")));
}

#[test]
fn drawings_keep_every_file() {
    let app = open();
    let part = item(&app, "부품", "made");
    let up = upload(&app, "part_A.svg", b"<svg/>");
    let doc = n(&call(&app, "docs.add", json!({ "item": part, "rows": [{ "upload": up, "name": "부품 도면", "number": "DWG-1", "memo": "처음" }] }))["ids"][0]);
    let d = get(&app, part)["docs"][0].clone();
    assert_eq!((&d["item"]["ext"], &d["draws"]["id"], &d["file"]["n"], &d["file"]["ext"]), (&json!("DWG-1"), &json!(part), &json!(1), &json!("svg")));
    assert_eq!(call(&app, "docs.file", json!({ "doc": doc, "upload": up, "memo": "" }))["same"], true);
    assert_eq!(call(&app, "docs.file", json!({ "doc": doc, "upload": upload(&app, "part.dwg", b"xyz"), "memo": "둘" }))["n"], 2);
    assert_eq!(fails(&app, "files.data", json!({ "doc": doc })), "not_picture");
    assert_eq!(call(&app, "files.data", json!({ "doc": doc, "n": 1 }))["mime"], "image/svg+xml");
    assert_eq!(call(&app, "docs.restore", json!({ "doc": doc, "n": 1 }))["n"], 3);
    let files = call(&app, "docs.files", json!({ "doc": doc }));
    assert_eq!((list(&files["rows"]).len(), &files["rows"][0]["memo"], &files["rows"][0]["now"]), (3, &json!("1번에서 되살림"), &json!(true)));
    assert_eq!(std::fs::read_dir(app.env().data.join("files")).unwrap().count(), 2, "each content is kept once");
    let taken = call(&app, "docs.take", json!({ "doc": doc }))["files"][0].as_str().unwrap().to_string();
    assert_eq!(std::fs::read(app.env().data.join(taken)).unwrap(), b"<svg/>");
    call(&app, "docs.unlink", json!({ "link": d["link"] }));
    assert_eq!(get(&app, part)["doc_count"], 0);
    assert_eq!(fails(&app, "docs.link", json!({ "item": part, "docs": [part] })), "self");
}

#[test]
fn a_drawing_shows_which_version_it_is_of() {
    let app = open();
    let part = item(&app, "부품", "made");
    let doc = n(&call(&app, "docs.add", json!({ "item": part, "rows": [{ "upload": upload(&app, "a.pdf", b"1"), "name": "도면" }] }))["ids"][0]);
    let first = release(&app, &[(part, "prod")]);
    assert_eq!((&first["count"], &first["lines"][1]["auto"], &first["lines"][1]["for"]), (&json!(2), &json!(true), &json!([part])));
    let row = |app: &App| get(app, part)["docs"][0].clone();
    assert_eq!((&row(&app)["draws_rev"], &row(&app)["stale"], &row(&app)["rev"]), (&json!("A"), &Value::Null, &json!("A")));
    call(&app, "items.save", json!({ "id": part, "descr": "x" }));
    let second = release(&app, &[(part, "prod")]);
    assert_eq!(second["count"], 1, "a released drawing that did not change stays out");
    assert_eq!(row(&app)["stale"], "A");
    call(&app, "docs.still", json!({ "doc": doc }));
    assert_eq!(row(&app)["stale"], Value::Null);
    call(&app, "docs.file", json!({ "doc": doc, "upload": upload(&app, "a.pdf", b"2") }));
    let third = release(&app, &[(part, "prod")]);
    assert_eq!((&third["count"], &row(&app)["draws_rev"], &row(&app)["stale"]), (&json!(2), &json!("C"), &Value::Null));
}

#[test]
fn uploads_stay_in_the_data_folder() {
    let app = open();
    let part = |token: &str, n: i64, text: &str| json!({ "token": token, "n": n, "base64": STANDARD.encode(text) });
    call(&app, "upload.part", part("ab12", 0, "가나"));
    assert_eq!(call(&app, "upload.part", part("ab12", 1, "다"))["size"], 9);
    assert_eq!(fails(&app, "upload.part", part("ab12", 1, "다")), "file_gone");
    assert_eq!(fails(&app, "upload.part", part("../x", 0, "다")), "file_gone");
    let env = app.env();
    let read = |up: Value| docs::upload_bytes(&env, &up);
    assert_eq!(read(json!({ "token": "ab12", "name": "C:\\x\\글.txt" })).unwrap(), ("글.txt".into(), "가나다".into()));
    std::fs::create_dir_all(env.data.join("drops")).unwrap();
    std::fs::write(env.data.join("drops/a.txt"), "1").unwrap();
    std::fs::write(env.data.join("drops/none.txt"), "").unwrap();
    assert_eq!(read(json!({ "path": env.data.join("drops/a.txt") })).unwrap().0, "a.txt");
    assert_eq!(read(json!({ "path": "drops/none.txt" })).unwrap_err().1, "error.file_empty");
    let outside = std::env::temp_dir().join(format!("outside-{}", plugin_kit::unique()));
    std::fs::write(&outside, "secret").unwrap();
    assert_eq!(read(json!({ "path": outside })).unwrap_err().1, "error.file_gone");
    assert_eq!(read(json!({ "path": format!("drops/../../{}", outside.file_name().unwrap().to_string_lossy()) })).unwrap_err().1, "error.file_gone");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, env.data.join("drops/link")).unwrap();
        assert_eq!(read(json!({ "path": "drops/link" })).unwrap_err().1, "error.file_gone");
    }
    std::fs::create_dir_all(env.data.join("out")).unwrap();
    std::fs::File::options().write(true).open(env.data.join("drops/a.txt")).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(90_000)).unwrap();
    docs::sweep(&env);
    assert!(!env.data.join("drops/a.txt").exists() && !env.data.join("out").exists() && env.data.join("tmp/ab12").exists());
}

// ---------- changes ----------
#[test]
fn an_approval_fixes_everything_at_once() {
    let app = open();
    let (p, c) = (item(&app, "조립", "assembly"), item(&app, "볼트", "fastener"));
    bom(&app, p, json!([row(c, "2")]));
    release(&app, &[(c, "proto"), (p, "proto")]);
    let id = change(&app, "eco", &[(p, "prod"), (c, "prod")], json!({}));
    approve(&app, id);
    assert_eq!((&get(&app, p)["rev"], &get(&app, c)["status"]), (&json!("A"), &json!("prod")));
    release(&app, &[(c, "prod")]);
    let rows = call(&app, "items.history", json!({ "id": p }))["rows"].clone();
    let newest = list(&rows).iter().find(|h| h["kind"] == "release").unwrap();
    let then = call(&app, "bom.tree", json!({ "id": p, "hist": newest["id"] }))["rows"][0].clone();
    assert_eq!((&then["rev"], &then["item"]["rev"]), (&json!("A"), &json!("B")), "the snapshot names the child's version of that moment");
    let before = list(&rows).iter().filter(|h| h["kind"] == "release").nth(1).unwrap();
    let diffs = call(&app, "compare", json!({ "refs": [{ "item": p, "hist": before["id"] }, { "item": p, "hist": newest["id"] }] }));
    assert_eq!((&diffs["bom"][0]["state"], &diffs["bom"][0]["values"][0][0]["text"]), (&json!("changed"), &json!("1")));
    let last = n(&get(&app, p)["last"]["rel"]);
    let c2 = app.db().unwrap();
    let words = crate::history::diff_of(&Cx::new(&app, &c2, "me"), p, None, last).unwrap();
    assert_eq!(words[0], json!({ "field": "rev", "old": "1", "new": "A" }));
}

#[test]
fn an_approval_that_fails_the_check_changes_nothing() {
    let app = open();
    let (a, b) = (item(&app, "가", "made"), item(&app, "나", "made"));
    release(&app, &[(a, "proto")]);
    let id = change(&app, "eco", &[(a, "proto"), (b, "proto")], json!({}));
    call(&app, "changes.submit", json!({ "id": id }));
    app.db().unwrap().execute("INSERT INTO releases (item, rev, status, at, day, snap) VALUES (?1, '1', 'proto', 0, '2026-01-01', '{}')", [b]).unwrap();
    let said = call(&app, "changes.decide", json!({ "id": id, "decision": "yes" }));
    assert_eq!((keys(&said["checks"]), said["state"].is_null()), (vec!["rev_used"], true));
    let now = call(&app, "changes.get", json!({ "id": id }));
    assert_eq!((&now["state"], &now["result"], &now["approvers"][0]["decision"], &get(&app, a)["rev"]), (&json!("open"), &json!("none"), &Value::Null, &json!("1")));
}

#[test]
fn checks_say_what_is_wrong() {
    let app = open();
    let (p, c, z) = (item(&app, "조립", "assembly"), item(&app, "볼트", "fastener"), item(&app, "빈", "made"));
    bom(&app, p, json!([row(c, "0")]));
    let plan = |a: Value| call(&app, "changes.plan", a);
    let line = |i: i64, status: &str, rev: &str| json!({ "item": i, "next_status": status, "next_rev": rev });
    assert_eq!(keys(&plan(json!({}))["checks"]), ["name", "empty"]);
    let eff = |e: Value| keys(&plan(json!({ "name": "x", "lines": [line(z, "prod", "A")], "eff": e }))["checks"]).iter().map(|k| k.to_string()).collect::<Vec<_>>();
    assert_eq!(eff(json!({ "by_date": true, "start": "", "end": "2027-01-01" })), ["eff_dates"]);
    assert_eq!(eff(json!({ "by_date": true, "start": plus(&today(), 3), "end": plus(&today(), 2) })), ["eff_order"]);
    assert_eq!(eff(json!({ "by_date": true, "start": plus(&today(), 2), "end": plus(&today(), 2) })), Vec::<String>::new());
    assert_eq!(eff(json!({ "by_date": true, "start": plus(&today(), -2), "end": plus(&today(), 2) })), ["past"]);
    assert_eq!(eff(json!({ "by_lot": true, "lot": 0 })), ["eff_lot"]);
    assert_eq!(eff(json!({ "by_lot": true, "lot": null })), Vec::<String>::new());
    let first = plan(json!({ "eff": { "by_date": true } }))["eff"].clone();
    assert_eq!((&first["start"], &first["end"]), (&json!(plus(&today(), 1)), &json!(plus(&today(), 2))));
    assert_eq!(keys(&plan(json!({ "name": "x", "lines": [line(p, "prod", "A")] }))["checks"]), ["child_low", "child_zero"]);
    assert_eq!(keys(&plan(json!({ "name": "x", "lines": [line(p, "proto", "B"), line(c, "design", "")] }))["checks"]), ["rev_bad", "child_low", "child_zero", "design"]);
    assert_eq!(keys(&plan(json!({ "name": "x", "kind": "dco", "lines": [line(z, "prod", "A")] }))["checks"]), ["dco_new"]);
    release(&app, &[(z, "old")]);
    let gone = plan(json!({ "name": "x", "lines": [line(z, "old", "")] }));
    assert_eq!((keys(&gone["checks"]), &gone["lines"][0]["check"]), (vec!["old"], &json!("error")));
    assert_eq!(fails(&app, "items.save", json!({ "id": z, "name": "x" })), "is_old");
    let held = change(&app, "eco", &[(c, "prod")], json!({}));
    call(&app, "changes.submit", json!({ "id": held }));
    assert_eq!(keys(&plan(json!({ "name": "x", "lines": [line(c, "prod", "A")] }))["checks"]), ["other"]);
    let id = change(&app, "eco", &[(p, "design")], json!({}));
    let said = call(&app, "changes.submit", json!({ "id": id }));
    assert_eq!((said["lines"].is_null(), call(&app, "changes.get", json!({ "id": id }))["state"].clone()), (true, json!("draft")));
}

#[test]
fn drawings_come_along_while_it_is_a_draft() {
    let app = open();
    let (a, b) = (item(&app, "가", "made"), item(&app, "나", "made"));
    let doc = n(&call(&app, "docs.add", json!({ "item": a, "rows": [{ "upload": upload(&app, "a.pdf", b"1"), "name": "도면" }] }))["ids"][0]);
    call(&app, "docs.link", json!({ "item": b, "docs": [doc] }));
    let id = change(&app, "eco", &[(a, "proto"), (b, "proto")], json!({}));
    let lines = |x: &Value| list(&x["lines"]).iter().map(|l| n(&l["item"]["id"])).collect::<Vec<_>>();
    let now = call(&app, "changes.get", json!({ "id": id }));
    assert_eq!((lines(&now), &now["lines"][1]["for"], &now["lines"][1]["next_rev"], &now["lines"][1]["touched"]), (vec![a, doc, b], &json!([a, b]), &json!("1"), &json!(false)));
    let set = json!({ "item": doc, "auto": true, "next_status": "prod", "next_rev": "C" });
    let own = call(&app, "changes.save", json!({ "id": id, "lines": [{ "item": b, "next_status": "proto" }, set] }));
    assert_eq!((lines(&own), &own["lines"][1]["next_rev"], &own["lines"][1]["touched"]), (vec![b, doc], &json!("C"), &json!(true)));
    call(&app, "changes.submit", json!({ "id": id }));
    let back = call(&app, "changes.reopen", json!({ "id": id }));
    assert_eq!((&back["state"], &back["lines"][1]["next_rev"]), (&json!("draft"), &json!("C")));
    let none = call(&app, "changes.save", json!({ "id": id, "lines": [set] }));
    assert_eq!(lines(&none), Vec::<i64>::new());
    let direct = call(&app, "changes.save", json!({ "id": id, "lines": [{ "item": doc, "next_status": "prod" }] }));
    assert_eq!((lines(&direct), &direct["lines"][0]["auto"]), (vec![doc], &json!(false)));
}

#[test]
fn several_people_decide() {
    let app = open();
    let a = item(&app, "가", "made");
    let id = change(&app, "eco", &[(a, "prod")], json!({ "mode": "majority", "approvers": ["나", "윤슬", "가람", "다온"] }));
    let sent = call(&app, "changes.submit", json!({ "id": id }));
    assert_eq!((&sent["need"], list(&sent["approvers"]).len()), (&json!(3), 4));
    let say = |name: Value, yes: &str| json!({ "id": id, "name": name, "decision": yes, "day": plus(&today(), -1) });
    assert_eq!(fails(&app, "changes.decide", say(json!("없음"), "yes")), "approver_none");
    let one = call(&app, "changes.decide", say(json!("윤슬"), "no"));
    assert_eq!((&one["result"], &one["approvers"][1]["proxy"]), (&json!("none"), &json!(true)));
    assert_eq!(day_of(n(&one["approvers"][1]["at"])), plus(&today(), -1));
    assert_eq!(fails(&app, "changes.decide", say(json!("윤슬"), "yes")), "approver_done");
    let two = call(&app, "changes.decide", say(Value::Null, "no"));
    assert_eq!((&two["state"], &two["result"], &get(&app, a)["lock"]), (&json!("open"), &json!("rejected"), &Value::Null));
    assert_eq!(fails(&app, "changes.decide", say(json!("가람"), "yes")), "not_open");
    let back = call(&app, "changes.reopen", json!({ "id": id }));
    assert!(list(&back["approvers"]).iter().all(|x| x["decision"].is_null()));
    assert!(list(&back["log"]).iter().any(|l| l["what"] == "vote_no" && l["name"] == "윤슬"));
    assert_eq!(fails(&app, "changes.save", json!({ "id": id, "approvers": ["윤슬", "윤슬"] })), "approver_used");
}

#[test]
fn my_name_may_become_that_of_another_approver() {
    let app = open();
    let a = item(&app, "가", "made");
    let id = change(&app, "eco", &[(a, "prod")], json!({ "mode": "all", "approvers": ["나", "김철수"] }));
    call(&app, "prefs.set", json!({ "me": "김철수" }));
    let kept = call(&app, "changes.save", json!({ "id": id, "approvers": ["김철수", "김철수"] }));
    assert_eq!(list(&kept["approvers"]).iter().map(|x| x["me"].as_bool().unwrap()).collect::<Vec<_>>(), [true, false]);
    call(&app, "changes.submit", json!({ "id": id }));
    // As it was kept before: the person's row under a name.
    app.db().unwrap().execute("UPDATE approvers SET name = '나' WHERE me = 1", []).unwrap();
    let mine = call(&app, "changes.decide", json!({ "id": id, "decision": "yes" }));
    assert_eq!((&mine["approvers"][0]["decision"], &mine["approvers"][1]["decision"]), (&json!("yes"), &Value::Null));
    let both = call(&app, "changes.decide", json!({ "id": id, "name": "김철수", "decision": "yes" }));
    assert_eq!((&both["result"], &both["approvers"][1]["proxy"]), (&json!("approved"), &json!(true)));
    let next = change(&app, "eco", &[(a, "prod")], json!({}));
    assert_eq!(fails(&app, "changes.save", json!({ "id": next, "approvers": ["김철수", "김철수"] })), "approver_used");
    assert_eq!(list(&call(&app, "changes.save", json!({ "id": next, "approvers": ["김철수", "나"] }))["approvers"]).len(), 2);
}

#[test]
fn numbers_of_changes_follow_the_kind() {
    let app = open();
    let id = change(&app, "eco", &[], json!({}));
    let v = call(&app, "changes.get", json!({ "id": id }))["v"].clone();
    assert_eq!(call(&app, "changes.save", json!({ "id": id, "kind": "mco" }))["number"], "MCO-00001");
    assert_eq!(call(&app, "changes.save", json!({ "id": id, "kind": "eco", "name": "둘" }))["number"], "ECO-00002");
    let said = call(&app, "changes.save", json!({ "id": id, "v": v, "name": "셋" }))["conflict"].clone();
    assert_eq!(said["diffs"], json!([{ "field": "name", "old": "변경", "new": "둘" }]));
    call(&app, "changes.delete", json!({ "id": id }));
    assert_eq!(call(&app, "changes.get", json!({ "id": change(&app, "eco", &[], json!({})) }))["number"], "ECO-00003");
}

#[test]
fn a_document_change_keeps_the_version_and_its_days() {
    let app = open();
    let a = item(&app, "가", "made");
    release(&app, &[(a, "prod")]);
    let eff = json!({ "by_date": true, "start": plus(&today(), 1), "end": plus(&today(), 2), "by_lot": true, "lot": null });
    approve(&app, change(&app, "eco", &[(a, "prod")], json!({ "eff": eff })));
    let old = n(&get(&app, a)["last"]["rel"]);
    let lot = n(&call(&app, "lots.make", json!({ "item": a, "rel": old, "qty": 5, "due": today() }))["id"]);
    call(&app, "items.save", json!({ "id": a, "descr": "오타 고침" }));
    let later = json!({ "by_date": true, "start": plus(&today(), 5), "end": plus(&today(), 6) });
    let id = change(&app, "dco", &[(a, "old")], json!({ "eff": later }));
    let plan = call(&app, "changes.check", json!({ "id": id }));
    assert_eq!((&plan["lines"][0]["next_rev"], &plan["lines"][0]["next_status"], keys(&plan["checks"])), (&json!("B"), &json!("prod"), vec!["dco_eff"]));
    approve(&app, id);
    let now = get(&app, a);
    let uses = list(&now["when"]["uses"]);
    assert_eq!((uses.len(), &uses[1]["start"], &uses[1]["lot"], &now["changed"]), (2, &json!(plus(&today(), 1)), &json!(1), &json!(false)));
    assert_ne!(uses[1]["rel"], old);
    let made = call(&app, "lots.get", json!({ "id": lot }));
    assert_eq!((&made["rev"], &made["warn"]), (&json!("B"), &Value::Null), "the same version is not a newer one");
    approve(&app, change(&app, "dco", &[(a, "prod")], json!({ "eff": { "by_date": true, "start": plus(&today(), 5), "end": plus(&today(), 6), "override": true } })));
    assert_eq!(get(&app, a)["when"]["uses"][1]["start"], plus(&today(), 5));
}

#[test]
fn a_document_change_does_not_make_a_lot_old() {
    let app = open();
    let a = item(&app, "가", "made");
    release(&app, &[(a, "prod")]);
    let old = call(&app, "lots.make", json!({ "item": a, "qty": 1, "due": plus(&today(), 9) }))["id"].clone();
    let second = change(&app, "eco", &[(a, "prod")], json!({}));
    approve(&app, second);
    let new = call(&app, "lots.make", json!({ "item": a, "qty": 1, "due": plus(&today(), 9) }))["id"].clone();
    release_as(&app, "dco", a);
    let lots = call(&app, "changes.get", json!({ "id": second }))["lots"].clone();
    assert_eq!(lots, json!([{ "id": old, "number": "LOT-00001" }]));
    assert_eq!(call(&app, "lots.get", json!({ "id": new }))["warn"], Value::Null);
}

fn release_as(app: &App, kind: &str, item: i64) {
    approve(app, change(app, kind, &[(item, "prod")], json!({})));
}

#[test]
fn an_effect_can_be_set_without_an_approval() {
    let app = open();
    let a = item(&app, "가", "made");
    assert_eq!(fails(&app, "effect.set", json!({ "item": a, "start": null, "end": null, "lot": 3 })), "no_release");
    release(&app, &[(a, "prod")]);
    release(&app, &[(a, "prod")]);
    let set = |start: Value, end: Value, lot: Value| json!({ "item": a, "start": start, "end": end, "lot": lot });
    assert_eq!(fails(&app, "effect.set", set(json!("2027-01-01"), Value::Null, Value::Null)), "dates_both");
    assert_eq!(fails(&app, "effect.set", set(json!("2027-01-03"), json!("2027-01-01"), Value::Null)), "dates_order");
    assert_eq!(fails(&app, "effect.set", set(json!("2027-02-30"), json!("2027-03-01"), Value::Null)), "date");
    assert_eq!(fails(&app, "effect.set", set(Value::Null, Value::Null, json!(0))), "lot_number");
    call(&app, "effect.set", set(Value::Null, Value::Null, json!(3)));
    assert_eq!((&get(&app, a)["when"]["kind"], &get(&app, a)["changed"]), (&json!("lot"), &json!(false)));
    let h = call(&app, "items.history", json!({ "id": a }))["rows"][0].clone();
    assert_eq!((&h["kind"], &h["diffs"]), (&json!("effect"), &json!([{ "field": "lot", "old": null, "new": "3" }])));
    call(&app, "effect.set", set(Value::Null, Value::Null, Value::Null));
    assert_eq!(get(&app, a)["when"]["kind"], "now");
}

#[test]
fn a_warning_offers_the_lot_after_those_running() {
    let app = open();
    let a = item(&app, "가", "made");
    release(&app, &[(a, "prod")]);
    call(&app, "lots.make", json!({ "item": a, "qty": 1, "due": plus(&today(), 9) }));
    call(&app, "lots.make", json!({ "item": a, "qty": 1, "due": plus(&today(), 9) }));
    let line = json!([{ "item": a, "next_status": "prod" }]);
    let plan = call(&app, "changes.plan", json!({ "name": "x", "lines": line }));
    assert_eq!((keys(&plan["checks"]), &plan["checks"][0]["fix"]), (vec!["lot_run"], &json!({ "lot": 3 })));
    assert_eq!(keys(&call(&app, "changes.plan", json!({ "name": "x", "lines": line, "eff": { "by_lot": true, "lot": 3 } }))["checks"]), Vec::<&str>::new());
    let done = approve(&app, change(&app, "eco", &[(a, "prod")], json!({ "eff": { "by_lot": true, "lot": null } })));
    assert_eq!((&done["eff"]["lot"], &done["lots"]), (&json!(3), &json!([])));
    let done = approve(&app, change(&app, "eco", &[(a, "prod")], json!({ "eff": { "by_lot": true, "lot": 2 } })));
    assert_eq!(done["lots"], json!([{ "id": 2, "number": "LOT-00002" }]));
}

#[test]
fn history_folds_edits_under_what_they_led_to() {
    let app = open();
    let a = item(&app, "가", "made");
    call(&app, "items.save", json!({ "id": a, "descr": "1" }));
    release(&app, &[(a, "prod")]);
    call(&app, "items.save", json!({ "id": a, "descr": "2" }));
    call(&app, "items.save", json!({ "id": a, "descr": "3" }));
    let rows = call(&app, "items.history", json!({ "id": a }))["rows"].clone();
    let of = |i: usize| (rows[i]["kind"].as_str().unwrap(), rows[i]["under"].clone());
    assert_eq!([of(0), of(1), of(2), of(3), of(4)], [("edit", Value::Null), ("edit", rows[0]["id"].clone()), ("release", Value::Null), ("edit", rows[2]["id"].clone()), ("new", rows[2]["id"].clone())]);
    assert_eq!((&rows[0]["changed"], &rows[2]["change"]["number"], &rows[1]["diffs"][0]["new"]), (&json!(true), &json!("ECO-00001"), &json!("2")));
    let old = call(&app, "items.get", json!({ "id": a, "hist": rows[3]["id"] }));
    assert_eq!((&old["descr"], &old["rev"], &old["old"]["hist"], &old["can"]["edit"]["key"]), (&json!("1"), &json!(""), &rows[3]["id"], &json!("old_version")));
}

#[test]
fn a_comparison_pairs_the_same_lines() {
    let app = open();
    let (p, a, b) = (item(&app, "조립", "assembly"), item(&app, "가", "made"), item(&app, "나", "made"));
    let at = |item: i64, qty: &str, refs: &str| json!({ "item": item, "qty": qty, "seq": "1", "refs": refs });
    bom(&app, p, json!([at(a, "0", ""), at(a, "5", ""), at(b, "1", "R1")]));
    let first = call(&app, "items.history", json!({ "id": p }))["rows"][0]["id"].clone();
    bom(&app, p, json!([at(a, "10", ""), at(a, "5", ""), at(b, "1", "R2")]));
    let c = call(&app, "compare", json!({ "refs": [{ "item": p, "hist": first }, { "item": p }] }));
    let states: Vec<&str> = list(&c["bom"]).iter().map(|r| r["state"].as_str().unwrap()).collect();
    assert_eq!(states, ["changed", "same", "removed", "added"]);
    assert_eq!(c["bom"][0]["values"], json!([[{ "field": "qty", "text": "0" }], [{ "field": "qty", "text": "10" }]]));
    assert_eq!(c["fields"][0]["key"], "name");
    let three = call(&app, "compare", json!({ "refs": [{ "item": p, "hist": first }, { "item": p }, { "item": p }] }));
    assert_eq!(three["bom"][0]["state"], "differs");
    assert_eq!(fails(&app, "compare", json!({ "refs": [{ "item": p }] })), "compare");
}

// ---------- lots ----------
#[test]
fn a_lot_fixes_versions_and_quantities() {
    let app = open();
    let (p, a, b, none) = (item(&app, "조립", "assembly"), item(&app, "가", "made"), item(&app, "나", "raw"), item(&app, "아직", "made"));
    bom(&app, p, json!([row(a, "2"), row(b, "0.1"), row(none, "1"), row(a, "1")]));
    assert_eq!(fails(&app, "lots.plan", json!({ "item": p, "qty": 1 })), "no_release");
    release(&app, &[(p, "prod"), (a, "prod"), (b, "prod")]);
    let plan = call(&app, "lots.plan", json!({ "item": p, "qty": 3, "children": true, "set": { format!("{b}:{}", get(&app, b)["last"]["rel"]): "7,5" } }));
    let r = plan["rows"].clone();
    assert_eq!((&named(&r, a)["per"], &named(&r, a)["qty"], &named(&r, b)["qty"], &named(&r, b)["manual"]), (&json!("3"), &json!("9"), &json!("7.5"), &json!(true)));
    assert_eq!((&named(&r, none)["none"], &named(&r, none)["rel"], &plan["number"]), (&json!(true), &Value::Null, &json!("LOT-00001")));
    let make = |qty: Value, due: Value| json!({ "item": p, "qty": qty, "due": due, "children": true, "off": [format!("{b}:{}", get(&app, b)["last"]["rel"])], "labels": ["초도, 급함"] });
    for bad in [json!(0), json!("1.5"), json!(10_000_000), Value::Null] {
        assert_eq!(fails(&app, "lots.make", make(bad, json!(today()))), "run");
    }
    assert_eq!(fails(&app, "lots.make", make(json!(3), Value::Null)), "due");
    let id = call(&app, "lots.make", make(json!(3), json!(today())))["id"].clone();
    let lot = call(&app, "lots.get", json!({ "id": id }));
    assert_eq!((list(&lot["rows"]).len(), &named(&lot["rows"], b)["qty"], &lot["labels"]), (2, &json!("0"), &json!(["초도", "급함"])));
    call(&app, "lots.save", json!({ "id": id, "qty": 4 }));
    let lot = call(&app, "lots.get", json!({ "id": id }));
    assert_eq!((&named(&lot["rows"], a)["qty"], &named(&lot["rows"], b)["qty"]), (&json!("12"), &json!("0")));
    call(&app, "lots.save", json!({ "id": id, "state": "run" }));
    assert_eq!(fails(&app, "lots.save", json!({ "id": id, "qty": 5 })), "lot_started");
    let part = call(&app, "lots.list", json!({ "item": a }));
    assert_eq!((&part["total"], &part["qty"], &part["rows"][0]["role"], &part["rows"][0]["made"]), (&json!(1), &json!(4), &json!("child"), &json!("A")));
    call(&app, "lots.delete", json!({ "id": id }));
    assert_eq!(call(&app, "lots.plan", json!({ "item": p, "qty": 1 }))["number"], "LOT-00002");
}

#[test]
fn one_item_in_two_versions_has_two_rows() {
    let app = open();
    let (p, a) = (item(&app, "조립", "assembly"), item(&app, "가", "made"));
    release(&app, &[(a, "prod")]);
    let first = get(&app, a)["last"]["rel"].clone();
    release(&app, &[(a, "prod")]);
    let second = get(&app, a)["last"]["rel"].clone();
    bom(&app, p, json!([{ "item": a, "qty": "2", "pin": first }, row(a, "3")]));
    release(&app, &[(p, "prod")]);
    let key = |rel: &Value| format!("{a}:{rel}");
    let qty = |v: &Value| list(&v["rows"]).iter().map(|r| r["qty"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let ask = json!({ "item": p, "qty": 10, "children": true, "set": { key(&first): "7" } });
    assert_eq!(qty(&call(&app, "lots.plan", ask)), ["7", "30"]);
    let made = call(&app, "lots.make", json!({ "item": p, "qty": 10, "due": today(), "children": true, "off": [key(&second)] }));
    assert_eq!(qty(&call(&app, "lots.get", json!({ "id": made["id"] }))), ["20", "0"]);
}

#[test]
fn a_lot_is_warned_for_what_is_in_it() {
    let app = open();
    let (p, a) = (item(&app, "조립", "assembly"), item(&app, "가", "made"));
    bom(&app, p, json!([row(a, "2")]));
    let before = plus(&today(), -5);
    let id = change(&app, "eco", &[(p, "prod"), (a, "prod")], json!({}));
    on_day(&app, &before, |cx| {
        crate::changes::submit(cx, &json!({ "id": id }))?;
        crate::changes::decide(cx, &json!({ "id": id, "decision": "yes" }))
    });
    let lot = call(&app, "lots.make", json!({ "item": p, "qty": 1, "due": plus(&today(), 30), "children": true }))["id"].clone();
    release(&app, &[(a, "old")]);
    let seen = call(&app, "lots.list", json!({ "old": true }));
    assert_eq!((&seen["total"], &seen["rows"][0]["warn"]["item"]["id"], &seen["rows"][0]["warn"]["why"]), (&json!(1), &json!(a), &json!("old")));
    assert_eq!(fails(&app, "lots.plan", json!({ "item": a, "qty": 1 })), "lot_old");
    call(&app, "lots.save", json!({ "id": lot, "state": "done" }));
    assert_eq!(call(&app, "lots.list", json!({ "old": true }))["total"], 0);
}

// ---------- suppliers ----------
#[test]
fn deliveries_go_from_ready_to_confirmed() {
    let app = open();
    let a = item(&app, "가", "made");
    let who = call(&app, "suppliers.save", json!({ "name": "가상정밀" }))["id"].clone();
    assert_eq!(fails(&app, "deliveries.save", json!({ "supplier": who, "items": [{ "item": a }] })), "no_release");
    let id = change(&app, "eco", &[(a, "prod")], json!({ "suppliers": [who] }));
    let done = approve(&app, id);
    assert_eq!((&done["made"], &done["ready"]), (&json!(1), &json!(1)));
    let d = call(&app, "deliveries.list", json!({ "state": "ready" }))["rows"][0].clone();
    assert_eq!((&d["reply_due"], &d["change"]["id"]), (&json!(plus(&today(), 7)), &json!(id)));
    let (me, line) = (d["id"].clone(), d["lines"][0]["id"].clone());
    let pair = |app: &App| call(app, "suppliers.pair", json!({ "supplier": who, "item": a }));
    assert_eq!(pair(&app)["state"], "none");
    let ack = json!({ "rows": [{ "line": line, "kind": "confirmed", "time": "9:05", "person": "김", "note": "네" }] });
    assert_eq!(fails(&app, "deliveries.ack", ack.clone()), "not_sent");
    let sent = call(&app, "deliveries.sent", json!({ "id": me, "v": d["v"], "how": "mail" }));
    assert!(call(&app, "deliveries.sent", json!({ "id": me, "v": d["v"], "how": "mail" }))["conflict"].is_object(), "a second press does nothing");
    assert_eq!(pair(&app)["state"], "waiting");
    assert_eq!(fails(&app, "deliveries.delete", json!({ "id": me })), "sent_already");
    call(&app, "deliveries.save", json!({ "id": me, "v": sent["v"], "reply_due": plus(&today(), -3) }));
    assert_eq!((&pair(&app)["state"], &pair(&app)["days_late"]), (&json!("late"), &json!(3)));
    let with = |k: &str, v: &str| {
        let mut a = ack.clone();
        a["rows"][0][k] = json!(v);
        a
    };
    assert_eq!(fails(&app, "deliveries.ack", with("day", "2026-02-30")), "date");
    assert_eq!(fails(&app, "deliveries.ack", with("time", "25:00")), "time");
    assert_eq!(call(&app, "deliveries.ack", ack.clone()), json!({ "n": 1, "skipped": 0 }));
    assert_eq!(call(&app, "deliveries.ack", ack.clone()), json!({ "n": 0, "skipped": 1 }));
    assert_eq!(fails(&app, "deliveries.ack", with("day", "2026-02-30")), "date");
    let now = call(&app, "deliveries.get", json!({ "id": me }));
    assert_eq!((&now["state"], &now["lines"][0]["opened"]["time"]), (&json!("done"), &json!("09:05")));
    assert_eq!(call(&app, "deliveries.unack", json!({ "line": line, "kind": "confirmed" }))["n"], 1);
    let log = pair(&app)["log"].clone();
    assert_eq!(list(&log).iter().map(|l| l["kind"].as_str().unwrap()).filter(|k| *k == "undone").count(), 1);
    assert_eq!(list(&log).len(), 3);
    call(&app, "suppliers.stop", json!({ "supplier": who, "item": a, "on": true }));
    assert_eq!(list(&call(&app, "suppliers.board", json!({ "need": true }))["rows"]).len(), 0);
    assert_eq!(call(&app, "suppliers.board", json!({}))["rows"][0]["pairs"][0]["stopped"], true);
    assert_eq!(fails(&app, "suppliers.delete", json!({ "id": who })), "supplier_used");
}

#[test]
fn a_bundle_holds_drawings_bom_and_a_guide() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let open_one = call(&app, "changes.list", json!({ "state": "open" }))["rows"][0]["id"].clone();
    call(&app, "changes.decide", json!({ "id": open_one, "decision": "yes" }));
    let d = call(&app, "deliveries.list", json!({ "state": "ready" }))["rows"][0].clone();
    assert!(d["message"].as_str().unwrap().contains("모터 브래킷"), "{}", d["message"]);
    let file = call(&app, "deliveries.pack", json!({ "id": d["id"] }))["files"][0].as_str().unwrap().to_string();
    assert_eq!(file, format!("out/ECO-00003_{}.zip", d["supplier"]["name"].as_str().unwrap()));
    let zip = std::fs::File::open(app.env().data.join(&file)).unwrap();
    let zip = zip::ZipArchive::new(zip).unwrap();
    let names: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
    for want in ["700-00001_B.svg", "800-00001_B_BOM.xlsx", "안내.txt"] {
        assert!(names.iter().any(|n| n == want), "no {want} in {names:?}");
    }
}

#[test]
fn boms_and_histories_go_into_a_spreadsheet() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let cart = call(&app, "items.list", json!({ "kind": "product" }))["rows"][0]["id"].clone();
    for what in ["tree", "flat", "rollup", "history"] {
        let file = call(&app, "export", json!({ "what": what, "id": cart }))["files"][0].as_str().unwrap().to_string();
        let grid = crate::sheet::read(&file, &std::fs::read(app.env().data.join(&file)).unwrap(), None).unwrap();
        assert!(grid.rows.len() > 2, "{what}");
        if what == "tree" {
            let pipe = grid.rows.iter().find(|r| r[1].trim() == "500-00001").unwrap();
            assert_eq!((pipe[0].as_str(), pipe[3].as_str(), pipe[5].as_str()), ("2", "3.6", "-*"));
        }
    }
}

#[test]
fn nothing_new_goes_to_a_supplier_that_ended() {
    let app = open();
    let a = item(&app, "가", "made");
    let supplier = |name: &str| call(&app, "suppliers.save", json!({ "name": name }))["id"].clone();
    let (who, gone) = (supplier("새솔"), supplier("한결"));
    let id = change(&app, "eco", &[(a, "prod")], json!({ "suppliers": [who, gone] }));
    call(&app, "suppliers.save", json!({ "id": gone, "ended": true }));
    assert_eq!(approve(&app, id)["made"], 1);
    assert_eq!(fails(&app, "deliveries.save", json!({ "supplier": gone, "items": [{ "item": a }] })), "supplier_ended");
    assert_eq!(fails(&app, "changes.save", json!({ "name": "x", "suppliers": [gone] })), "supplier_ended");
    let d = call(&app, "deliveries.save", json!({ "supplier": who, "items": [{ "item": a }] }))["id"].clone();
    assert_eq!(fails(&app, "deliveries.save", json!({ "id": d, "supplier": gone })), "supplier_ended");
    call(&app, "deliveries.save", json!({ "id": d, "supplier": who, "change": id }));
    assert_eq!(call(&app, "deliveries.get", json!({ "id": d }))["change"]["number"], "ECO-00001");
    assert_eq!(fails(&app, "deliveries.save", json!({ "id": d, "change": 99 })), "gone");
    call(&app, "deliveries.save", json!({ "id": d, "message": "x" }));
    assert_eq!(call(&app, "deliveries.get", json!({ "id": d }))["change"]["id"], id);
    call(&app, "deliveries.save", json!({ "id": d, "change": null }));
    assert_eq!(call(&app, "deliveries.get", json!({ "id": d }))["change"], Value::Null);
}

#[test]
fn a_reply_is_awaited_only_for_what_is_open() {
    let app = open();
    let (a, b) = (item(&app, "가", "made"), item(&app, "나", "made"));
    release(&app, &[(a, "prod"), (b, "prod")]);
    let who = call(&app, "suppliers.save", json!({ "name": "가상정밀" }))["id"].clone();
    let d = call(&app, "deliveries.save", json!({ "supplier": who, "items": [{ "item": a }, { "item": b }], "reply_due": plus(&today(), -1) }))["id"].clone();
    call(&app, "deliveries.sent", json!({ "id": d }));
    let dates = || call(&app, "share.dates", json!({ "from": "2020-01-01", "to": "2099-12-31" }))["dates"].clone();
    let one = || call(&app, "deliveries.get", json!({ "id": d }));
    assert_eq!(dates()[0]["title"], "100-00001 A");
    call(&app, "deliveries.ack", json!({ "rows": [{ "line": one()["lines"][0]["id"], "kind": "confirmed" }] }));
    assert_eq!((&dates()[0]["title"], &one()["late"]), (&json!("100-00002 A"), &json!(true)));
    call(&app, "suppliers.stop", json!({ "supplier": who, "item": b, "on": true }));
    assert_eq!((dates(), &one()["late"]), (json!([]), &json!(false)));
}

// ---------- the first screen, notices and other plugins ----------
#[test]
fn the_sample_shows_each_thing_to_look_after() {
    let app = open();
    let own = call(&app, "items.save", json!({ "name": "내 것", "category": "made", "ext": "HM-350" }));
    assert_eq!(call(&app, "sample.load", json!({}))["added"], 18);
    let s = call(&app, "state", json!({}));
    let h = &s["home"];
    assert_eq!(["lots", "pairs", "approvals", "ready"].map(|k| list(&h[k]).len()), [1, 2, 1, 0]);
    assert_eq!(s["counts"], json!({ "items": 19, "changes": 4, "lots": 4, "suppliers": 3, "todo": 4, "open_changes": 1 }));
    assert_eq!((&h["pairs"][0]["state"], &h["pairs"][0]["days_late"], &h["pairs"][1]["state"]), (&json!("late"), &json!(3), &json!("old")));
    assert_eq!((&h["lots"][0]["warn"]["from"], &h["lots"][0]["warn"]["rev"], list(&h["recent"]).len()), (&json!("LOT-00002"), &json!("B"), 8));
    assert_eq!((&h["soon"][0]["kind"], &h["soon"][0]["day"]), (&json!("open"), &json!(plus(&today(), 7))));
    let open_one = call(&app, "changes.get", json!({ "id": h["approvals"][0]["id"] }));
    assert_eq!((list(&open_one["lines"]).len(), &open_one["lines"][1]["auto"], keys(&open_one["checks"])), (3, &json!(true), vec!["child_low", "doc_same"]));
    let done = call(&app, "changes.decide", json!({ "id": open_one["id"], "decision": "yes" }));
    let after = call(&app, "state", json!({}));
    assert_eq!((&done["made"], list(&after["home"]["ready"]).len(), list(&after["home"]["lots"]).len()), (&json!(2), 2, 1));
    assert_eq!(call(&app, "sample.load", json!({}))["added"], 0);
    assert_eq!(call(&app, "sample.clear", json!({}))["kept"], 0);
    let s = call(&app, "state", json!({}));
    assert_eq!((&s["sample"], &s["counts"]["items"], &s["counts"]["todo"], list(&s["home"]["recent"]).len(), &s["next_lot"]), (&json!(false), &json!(1), &json!(0), 1, &json!("LOT-00001")));
    assert_eq!(call(&app, "items.save", json!({ "name": "다음", "category": "made" }))["number"], "100-00002");
    assert_eq!(get(&app, n(&own["id"]))["ext"], "HM-350");
}

#[test]
fn samples_the_person_uses_stay() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let find = |name: &str| call(&app, "items.list", json!({ "q": name, "kind": "part" }))["rows"][0]["id"].as_i64().unwrap();
    let (housing, bolt) = (find("축 하우징"), find("육각볼트"));
    let drive = call(&app, "items.list", json!({ "q": "구동부", "kind": "assembly" }))["rows"][0]["id"].clone();
    let mine = item(&app, "내 조립", "assembly");
    bom(&app, mine, json!([{ "item": drive, "qty": "1" }]));
    call(&app, "lots.make", json!({ "item": housing, "qty": 1, "due": today() }));
    let gone = call(&app, "sample.clear", json!({}));
    let kept = get(&app, bolt);
    change(&app, "eco", &[], json!({}));
    let releases = call(&app, "items.history", json!({ "id": bolt }))["rows"].clone();
    assert!(list(&releases).iter().all(|h| h["change"].is_null()), "a new change must not take the place of one that is gone");
    assert_eq!((&kept["sample"], &kept["can"]["edit"]), (&json!(false), &Value::Null));
    assert!(n(&gone["kept"]) >= 7, "{gone}");
    assert_eq!(list(&call(&app, "bom.tree", json!({ "id": mine }))["rows"]).len(), 7);
    let s = call(&app, "state", json!({}));
    assert_eq!((&s["sample"], &s["counts"]["lots"], &s["counts"]["changes"], &s["next_lot"]), (&json!(false), &json!(1), &json!(1), &json!("LOT-00006")));
}

#[test]
fn notices_come_once_a_day_as_one() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let tell = |day: &str| {
        let mut out = None;
        on_day(&app, day, |cx| {
            out = home::take_notice(cx)?;
            Ok(Value::Null)
        });
        out
    };
    let day = today();
    assert_eq!(tell(&day), None, "samples are not told about");
    let a = item(&app, "가", "made");
    release(&app, &[(a, "prod")]);
    let lot = call(&app, "lots.make", json!({ "item": a, "qty": 1, "due": plus(&day, 30) }))["number"].clone();
    let eff = json!({ "by_date": true, "start": plus(&day, 1), "end": plus(&day, 2) });
    approve(&app, change(&app, "eco", &[(a, "prod")], json!({ "eff": eff })));
    assert_eq!(tell(&day), None);
    assert_eq!(tell(&plus(&day, 1)), Some(("notice.start", json!({ "name": "가", "rev": "B" }))));
    assert_eq!(tell(&plus(&day, 1)), None);
    let who = call(&app, "suppliers.save", json!({ "name": "가상정밀" }))["id"].clone();
    let d = call(&app, "deliveries.save", json!({ "supplier": who, "items": [{ "item": a }], "reply_due": plus(&day, 3) }))["id"].clone();
    call(&app, "deliveries.sent", json!({ "id": d, "how": "chat" }));
    assert_eq!(tell(&plus(&day, 2)), None);
    assert_eq!(tell(&plus(&day, 3)), Some(("notice.lot_old", json!({ "lot": lot }))));
    assert_eq!(tell(&plus(&day, 4)), Some(("notice.reply_late", json!({ "name": "가상정밀" }))));
    assert_eq!(tell(&plus(&day, 5)), None);
    call(&app, "prefs.set", json!({ "notify": false, "me": "가람" }));
    assert_eq!(call(&app, "state", json!({}))["me"], "가람");
    home::notices(&app).unwrap();
}

#[test]
fn other_plugins_get_days_without_samples() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let range = json!({ "from": "2020-01-01", "to": "2099-12-31" });
    assert_eq!(call(&app, "share.dates", range.clone()), json!({ "dates": [], "more": false }));
    let a = item(&app, "가", "made");
    release(&app, &[(a, "prod")]);
    call(&app, "lots.make", json!({ "item": a, "qty": 1, "due": plus(&today(), 1) }));
    let eff = json!({ "by_date": true, "start": plus(&today(), 2), "end": plus(&today(), 3) });
    approve(&app, change(&app, "eco", &[(a, "prod")], json!({ "eff": eff })));
    let who = call(&app, "suppliers.save", json!({ "name": "가상정밀" }))["id"].clone();
    let d = call(&app, "deliveries.save", json!({ "supplier": who, "items": [{ "item": a }] }))["id"].clone();
    let kinds = |a: Value| list(&call(&app, "share.dates", a)["dates"]).iter().map(|d| format!("{} {}", d["kind"].as_str().unwrap(), d["title"].as_str().unwrap())).collect::<Vec<_>>();
    let mine = |rev: &str| format!("{} {rev}", get(&app, a)["number"].as_str().unwrap());
    let three = [format!("lot_due {}", "LOT-00005"), format!("new_version {}", mine("B")), format!("old_version_ends {}", mine("A"))];
    assert_eq!(kinds(range.clone()), three);
    call(&app, "deliveries.sent", json!({ "id": d }));
    assert_eq!(kinds(range)[3], format!("reply_due {}", mine("B")));
    assert_eq!(kinds(json!({ "from": plus(&today(), 2), "to": plus(&today(), 2) })).len(), 1);
    assert_eq!(fails(&app, "share.dates", json!({ "from": "x", "to": "y" })), "date");
}

#[test]
fn a_large_bom_stays_quick() {
    let app = open();
    let levels: Vec<Value> = (0..2000)
        .map(|i| {
            let level = if i % 20 < 10 { i % 20 + 1 } else { 10 };
            json!({ "line": i, "level": level, "act": "new", "name": format!("부품 {i}"), "qty": "2" })
        })
        .collect();
    let made = call(&app, "bom.import", json!({ "parent": { "name": "큰 제품", "category": "product" }, "mode": "add", "rows": levels }));
    let timed = |method: &str, a: Value| {
        let from = Instant::now();
        let out = call(&app, method, a);
        println!("{method}: {:?}", from.elapsed());
        assert!(from.elapsed() < Duration::from_secs(3), "{method} took {:?}", from.elapsed());
        out
    };
    assert_eq!(list(&timed("bom.tree", json!({ "id": made["id"] }))["rows"]).len(), 2000);
    assert_eq!(timed("items.list", json!({}))["total"], 2001);
    timed("state", json!({}));
    assert_eq!(list(&timed("bom.rollup", json!({ "id": made["id"] }))["rows"]).len(), 1100);
    timed("bom.can_add", json!({ "id": made["id"], "items": (1..300).collect::<Vec<_>>() }));
}

#[test]
fn drawings_of_the_sample_are_whole() {
    let all = sample::pictures("이름 <&>");
    let mut seen = std::collections::HashSet::new();
    for svg in &all {
        assert!(svg.starts_with("<svg") && svg.ends_with("</svg>") && !svg.contains("<&>"));
        assert!(seen.insert(svg));
    }
    if let Ok(dir) = std::env::var("DRAWINGS") {
        for (i, svg) in all.iter().enumerate() {
            std::fs::write(format!("{dir}/{i}.svg"), svg).unwrap();
        }
    }
}

#[test]
fn every_text_of_the_server_is_there() {
    let app = open();
    let ko: Value = plugin_kit::serde_json::from_str(include_str!("../locales/ko.json")).unwrap();
    let source = [
        include_str!("model.rs"),
        include_str!("items.rs"),
        include_str!("bom.rs"),
        include_str!("docs.rs"),
        include_str!("history.rs"),
        include_str!("changes.rs"),
        include_str!("effect.rs"),
        include_str!("lots.rs"),
        include_str!("out.rs"),
        include_str!("home.rs"),
    ]
    .concat();
    let quoted = |head: &str| source.split(head).skip(1).map(|t| t.split('"').next().unwrap().to_string()).collect::<Vec<_>>();
    for (group, heads) in [("error", ["user(\"error.", "no(\""]), ("lot_hint", ["\"lot_hint.", "key: \"lot_hint."]), ("notice", ["\"notice.", "text: \"notice."])] {
        for key in heads.into_iter().flat_map(quoted).filter(|k| !k.contains('{')) {
            assert!(ko[group][&key].is_string(), "no text {group}.{key}");
        }
    }
    assert_eq!(next_lot(&Cx::new(&app, &app.db().unwrap(), "me")).unwrap(), 1);
    assert_eq!(db::rev(&app.db().unwrap()).unwrap(), 0);
}
