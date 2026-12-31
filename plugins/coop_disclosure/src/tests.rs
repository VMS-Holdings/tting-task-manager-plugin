use crate::app::This;
use crate::business::{Sum, enough};
use crate::{dates, others, rules};
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, LANGS, db};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const TODAY: &str = "2026-02-10";
const T: &str = "coop_disclosure_";

fn at(day: &str) -> Arc<App> {
    let app = App::test(This, env!("CARGO_MANIFEST_DIR"), "ko");
    set_day(&app, day);
    app
}
fn open() -> Arc<App> {
    at(TODAY)
}
fn set_day(app: &App, day: &str) {
    db::put_setting(&app.db().unwrap(), "test_today", &json!(day)).unwrap();
}
fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method} {args}: {e:?}"))
}
fn refused(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).expect_err(method).1
}
fn tool(app: &App, name: &str, args: Value) -> Value {
    app.tool(&format!("{T}{name}"), &args, None, false).unwrap_or_else(|e| panic!("{name} {args}: {e:?}"))["result"].clone()
}
fn sample(app: &App) -> i64 {
    call(app, "sample.load", json!({}))["id"].as_i64().unwrap()
}
fn add(app: &App, kind: &str) -> i64 {
    call(app, "filing.add", json!({ "kind": kind, "end": "2025-12-31" }))["id"].as_i64().unwrap()
}
fn view(app: &App, id: i64) -> Value {
    call(app, "state", json!({ "id": id }))["filing"].clone()
}
fn put(app: &App, id: i64, rows: &[(&str, &str, i64)]) -> Value {
    put_unit(app, id, &rows.iter().map(|(i, s, v)| (*i, *s, *v, 1)).collect::<Vec<_>>())
}
fn put_unit(app: &App, id: i64, rows: &[(&str, &str, i64, i64)]) -> Value {
    let rows: Vec<Value> = rows.iter().map(|(item, side, value, unit)| json!({ "item": item, "side": side, "value": value, "unit": unit })).collect();
    call(app, "value.put", json!({ "id": id, "rows": rows }))
}
fn decide(app: &App, id: i64, item: &str, side: &str) {
    let stamp = view(app, id)["items"][item]["stamp"].clone();
    assert_eq!(call(app, "value.decide", json!({ "id": id, "item": item, "side": side, "reason": "확인함", "stamp": stamp })), json!({}));
}

#[test]
fn every_method_and_table_is_declared() {
    assert_eq!(open().problems(), Vec::<String>::new());
}

// ---------- who, until when ----------
#[test]
fn a_general_cooperative_discloses_from_200_members_or_3_billion() {
    let v = |m, c| rules::judge("general", m, c);
    assert_eq!(v(Some(199), Some(2_999_999_999)).verdict, "no");
    assert_eq!(v(Some(200), Some(100_000_000)).why, ["members"]);
    assert_eq!(v(Some(50), Some(3_000_000_000)).why, ["capital"]);
    assert_eq!(v(None, Some(3_000_000_000)).verdict, "yes");
    let unknown = v(Some(0), None);
    assert_eq!((unknown.verdict, unknown.missing), ("unknown", vec!["capital"]));
    for kind in ["social", "social_union", "mixed_union"] {
        assert_eq!(rules::judge(kind, Some(5), Some(1_500_000)).why, ["kind"]);
    }
}

#[test]
fn the_deadline_is_four_months_after_the_end() {
    for (end, due) in [
        ("2025-12-31", "2026-04-30"), ("2026-02-28", "2026-06-30"), ("2028-02-29", "2028-06-30"), ("2025-06-30", "2025-10-31"),
        ("2026-10-31", "2027-02-28"), ("2026-03-15", "2026-07-15"), ("2025-10-30", "2026-02-28"),
    ] {
        assert_eq!(rules::due(end), due, "{end}");
    }
    assert_eq!(dates::between("2026-12-31", "2027-02-28"), 59);
    assert!(dates::weekend("2027-02-28") && !dates::weekend("2026-04-30"));
    assert_eq!(dates::plus("2028-02-28", 2), "2028-03-01");
    assert_eq!(dates::year_start("2026-02-28"), "2025-03-01");
    assert_eq!(dates::parse("2025-02-29"), None);
}

#[test]
fn members_come_from_the_decision_then_the_roster_then_the_approved_report() {
    let app = open();
    let id = add(&app, "general");
    put(&app, id, &[("members_total", "approved", 198), ("capital", "approved", 1), ("capital", "book", 5_000_000_000)]);
    let j = view(&app, id)["judge"].clone();
    assert_eq!((j["verdict"].clone(), j["members_from"].clone(), j["capital"].clone()), (json!("no"), json!("approved"), json!(1)));
    put(&app, id, &[("members_total", "roster", 201)]);
    let j = view(&app, id)["judge"].clone();
    assert_eq!((j["verdict"].clone(), j["approved_differs"].clone(), j["tell_office"].clone()), (json!("yes"), json!(true), json!(true)));
    decide(&app, id, "members_total", "approved");
    assert_eq!(view(&app, id)["judge"]["members_from"], "decided");
    assert_eq!(view(&app, id)["judge"]["verdict"], "no");
}

#[test]
fn the_office_is_told_once() {
    let app = open();
    let first = call(&app, "filing.add", json!({ "kind": "general", "end": "2024-12-31", "members": 220 }))["id"].as_i64().unwrap();
    let next = call(&app, "filing.add", json!({ "kind": "general", "end": "2025-12-31", "members": 230 }))["id"].as_i64().unwrap();
    assert_eq!(view(&app, first)["judge"]["tell_office"], true);
    assert_eq!(view(&app, next)["judge"]["tell_office"], false);
}

#[test]
fn a_federation_of_general_cooperatives_counts_the_members_of_its_members() {
    let app = open();
    let id = call(&app, "filing.add", json!({ "kind": "general_union", "end": "2025-12-31", "members": 240, "capital": 10 }))["id"].as_i64().unwrap();
    let f = view(&app, id);
    assert_eq!(f["items"]["members_all"]["use"], 240);
    assert_eq!(f["judge"]["why"], json!(["members"]));
    assert!(f["items"]["members_producer"].is_null());
}

// ---------- filings ----------
#[test]
fn a_fiscal_year_is_at_most_a_year_and_overlaps_no_other() {
    let app = open();
    let id = add(&app, "social");
    let f = view(&app, id);
    assert_eq!((f["start"].clone(), f["year"].clone()), (json!("2025-01-01"), json!(2025)));
    assert_eq!(refused(&app, "filing.add", json!({ "kind": "social", "end": "2026-06-30" })), "error.overlap");
    assert_eq!(refused(&app, "filing.add", json!({ "kind": "social", "start": "2026-01-01", "end": "2027-01-01" })), "error.period");
    assert_eq!(refused(&app, "filing.add", json!({ "kind": "social", "start": "2026-03-01", "end": "2026-02-01" })), "error.period");
    let short = call(&app, "filing.add", json!({ "kind": "social", "start": "2026-03-01", "end": "2026-12-31" }))["id"].as_i64().unwrap();
    assert_eq!(view(&app, short)["due"]["ended"], false);
    // Named after the year it begins in.
    let app = open();
    let id = call(&app, "filing.add", json!({ "kind": "social", "end": "2026-02-28" }))["id"].clone();
    assert_eq!(view(&app, id.as_i64().unwrap())["year"], 2025);
}

#[test]
fn a_new_year_takes_over_what_stays_the_same() {
    let app = open();
    let old = call(&app, "filing.add", json!({ "kind": "social", "end": "2024-12-31" }))["id"].as_i64().unwrap();
    for (key, value) in [("name", "가온"), ("unmet", "까닭"), ("microloan", "no")] {
        call(&app, "text.put", json!({ "id": old, "key": key, "value": value }));
    }
    call(&app, "officer.put", json!({ "id": old, "row": { "post": "chair", "name": "한가온", "career": "", "employee": false } }));
    call(&app, "record.put", json!({ "id": old, "row": { "kind": "history", "day": "2020-01-01", "body": "설립" } }));
    call(&app, "record.put", json!({ "id": old, "row": { "kind": "community", "day": "2024-05-01", "body": "나눔" } }));
    call(&app, "business.put", json!({ "id": old, "row": { "type": "local", "main": true, "name": "반찬" } }));
    put(&app, old, &[("debt", "book", 5)]);
    let f = view(&app, add(&app, "social"));
    assert_eq!(f["texts"].as_object().unwrap().keys().collect::<Vec<_>>(), ["name"]);
    assert_eq!((f["officers"].as_array().unwrap().len(), f["records"].as_array().unwrap().len()), (1, 1));
    assert_eq!(f["tables"][0]["rows"][0]["name"], "반찬");
    assert_eq!(f["items"]["debt"]["status"], "empty");
}

#[test]
fn a_submitted_filing_is_locked_until_a_revision_that_marks_what_changed() {
    let app = open();
    let id = add(&app, "social");
    put(&app, id, &[("debt", "book", 5)]);
    for day in ["2025-12-31", "2026-02-11"] {
        assert_eq!(refused(&app, "filing.submit", json!({ "id": id, "day": day })), "error.submit_day");
    }
    call(&app, "filing.submit", json!({ "id": id, "day": "2026-02-01" }));
    for (method, args) in [
        ("value.put", json!({ "rows": [{ "item": "debt", "side": "book", "value": 6 }] })), ("text.put", json!({ "key": "name", "value": "가" })), ("filing.edit", json!({ "kind": "general" })),
        ("check.put", json!({ "key": "form", "on": true })), ("take", json!({ "side": "book" })), ("table.set", json!({ "type": "local" })), ("attachment.put", json!({ "key": "bylaws" })), ("value.clear", json!({ "item": "debt", "side": "book" })),
    ] {
        let mut args = args;
        args["id"] = json!(id);
        assert_eq!(refused(&app, method, args), "error.locked", "{method}");
    }
    assert_eq!(refused(&app, "filing.revise", json!({ "id": id, "reason": " " })), "error.reason");
    call(&app, "filing.revise", json!({ "id": id, "reason": "부채를 잘못 적음" }));
    put(&app, id, &[("debt", "book", 6)]);
    call(&app, "text.put", json!({ "id": id, "key": "name", "value": "가온" }));
    let f = view(&app, id);
    assert_eq!((f["status"].clone(), f["fixed"].clone()), (json!("revising"), json!(["debt", "text.name"])));
    assert_eq!(f["items"]["debt"]["fixed"], true);
    call(&app, "filing.submit", json!({ "id": id, "day": TODAY }));
    assert_eq!(view(&app, id)["status"], "revised");
    call(&app, "filing.unsubmit", json!({ "id": id }));
    assert_eq!(view(&app, id)["status"], "revising");
}

#[test]
fn days_late_are_counted_from_the_deadline() {
    let app = at("2026-05-20");
    let id = add(&app, "social");
    assert_eq!(view(&app, id)["due"]["left"], -20);
    call(&app, "filing.submit", json!({ "id": id, "day": "2026-05-03" }));
    assert_eq!(view(&app, id)["late"], 3);
}

// ---------- the sources against each other ----------
#[test]
fn values_are_the_same_within_the_larger_unit() {
    let app = open();
    let id = add(&app, "general");
    let status = |book: i64, unit: i64| {
        put_unit(&app, id, &[("capital", "approved", 19_500_000, 1), ("capital", "book", book, unit)]);
        let e = view(&app, id)["items"]["capital"].clone();
        (e["status"].as_str().unwrap().to_string(), e["use"].clone(), e["diff"].clone())
    };
    assert_eq!(status(19_000_000, 1_000_000), ("same".into(), json!(19_500_000), Value::Null));
    assert_eq!(status(20_000_000, 1_000_000).0, "same");
    assert_eq!(status(21_000_000, 1_000_000), ("diff".into(), Value::Null, json!(1_500_000)));
    assert_eq!(status(19_500_001, 1).0, "diff");
    assert_eq!(status(20_000_000, 1).2, 500_000);
    // Two rounded values that differ by one unit are not the same.
    put_unit(&app, id, &[("capital", "approved", 20_000_000, 1_000_000), ("capital", "book", 19_000_000, 1_000_000)]);
    assert_eq!(view(&app, id)["items"]["capital"]["status"], "diff");
}

#[test]
fn a_difference_has_a_kind_and_nothing_written_is_not_zero() {
    let app = open();
    let id = add(&app, "general");
    for (a, b, kind) in [(5_000_000, 5_000, "unit"), (3_000_000, 3, "unit"), (-700, 700, "sign"), (5, 9, "amount"), (0, 9, "amount")] {
        put(&app, id, &[("tax", "approved", a), ("tax", "book", b)]);
        assert_eq!(view(&app, id)["items"]["tax"]["kind"], kind, "{a} {b}");
    }
    put(&app, id, &[("members_total", "approved", 3), ("members_total", "roster", 4), ("debt", "approved", 0)]);
    let f = view(&app, id);
    assert_eq!(f["items"]["members_total"]["kind"], "count");
    assert_eq!((f["items"]["debt"]["status"].clone(), f["items"]["debt"]["use"].clone()), (json!("single"), json!(0)));
    assert_eq!(f["items"]["equity"]["status"], "empty");
    assert_eq!(refused(&app, "value.put", json!({ "id": id, "rows": [{ "item": "debt", "side": "book", "value": -1 }] })), "error.negative");
    assert_eq!(refused(&app, "value.put", json!({ "id": id, "rows": [{ "item": "debt", "side": "roster", "value": 1 }] })), "error.side");
    assert_eq!(refused(&app, "value.put", json!({ "id": id, "rows": [{ "item": "debt", "side": "book", "value": 1_000_000_000_000_001i64 }] })), "error.too_big");
}

#[test]
fn the_closing_is_calculated_as_in_the_statements() {
    let app = open();
    let id = add(&app, "general");
    put(&app, id, &[
        ("debt", "book", 30_000_000), ("equity", "book", 45_000_000), ("sales", "book", 120_000_000), ("cogs", "book", 70_000_000), ("sga", "book", 56_000_000),
        ("nonop_income", "book", 12_000_000), ("nonop_cost", "book", 1_000_000), ("tax", "book", 500_000), ("carried", "book", -500_000),
    ]);
    let used = |key: &str| view(&app, id)["items"][key]["use"].clone();
    for (key, n) in [("assets", 75_000_000), ("gross", 50_000_000), ("operating", -6_000_000), ("pretax", 5_000_000), ("net", 4_500_000), ("retained", 4_000_000)] {
        assert_eq!(used(key), n, "{key}");
    }
    put(&app, id, &[("tax", "book", -500_000), ("equity", "book", -5_000_000)]);
    assert_eq!((used("net"), used("assets")), (json!(5_500_000), json!(25_000_000)));
    call(&app, "value.clear", json!({ "id": id, "item": "nonop_cost", "side": "book" }));
    put(&app, id, &[("pretax", "book", 9)]);
    let f = view(&app, id);
    assert_eq!((f["items"]["pretax"]["use"].clone(), f["inner"].clone()), (json!(9), json!([])));
}

#[test]
fn what_follows_from_a_difference_waits_for_it() {
    let app = open();
    let id = sample(&app);
    let f = view(&app, id);
    for key in ["net", "retained"] {
        assert_eq!((f["items"][key]["status"].clone(), f["items"][key]["waits"].clone()), (json!("derived"), json!(["tax"])), "{key}");
    }
    decide(&app, id, "tax", "book");
    let f = view(&app, id);
    assert_eq!((f["items"]["net"]["use"].clone(), f["items"]["net"]["waits"].clone()), (json!(4_350_000), json!([])));
    assert_eq!(f["items"]["retained"]["use"], 3_850_000);
}

#[test]
fn a_decision_falls_when_a_source_changes() {
    let app = open();
    let id = sample(&app);
    let stamp = view(&app, id)["items"]["tax"]["stamp"].clone();
    assert_eq!(refused(&app, "value.decide", json!({ "id": id, "item": "tax", "side": "book", "reason": "", "stamp": stamp })), "error.reason");
    decide(&app, id, "tax", "book");
    assert_eq!(view(&app, id)["items"]["tax"]["use"], 650_000);
    put(&app, id, &[("tax", "book", 660_000)]);
    let e = view(&app, id)["items"]["tax"].clone();
    assert_eq!((e["status"].clone(), e["use"].clone(), e["past"][0]["value"].clone()), (json!("stale"), Value::Null, json!(650_000)));
    assert_eq!(call(&app, "value.decide", json!({ "id": id, "item": "tax", "side": "book", "reason": "x", "stamp": stamp })), json!({ "conflict": true }));
    let stamp = e["stamp"].clone();
    call(&app, "value.decide", json!({ "id": id, "item": "tax", "side": "other", "value": 640_000, "reason": "세무 조정", "stamp": stamp }));
    assert_eq!(view(&app, id)["items"]["tax"]["use"], 640_000);
    call(&app, "value.undecide", json!({ "id": id, "item": "tax" }));
    assert_eq!(view(&app, id)["items"]["tax"]["status"], "diff");
}

#[test]
fn hints_name_the_same_amount_elsewhere() {
    let app = open();
    let id = add(&app, "general");
    put(&app, id, &[("tax", "approved", 500), ("tax", "book", 650), ("reserve", "approved", 1000), ("reserve", "book", 1150), ("sga", "book", 150), ("cogs", "book", 0)]);
    let hints = view(&app, id)["items"]["tax"]["hints"].clone();
    assert_eq!(hints, json!([{ "how": "same_diff", "item": "reserve", "side": null }, { "how": "same_value", "item": "sga", "side": "book" }]));
}

#[test]
fn a_sum_printed_wrong_is_shown_apart() {
    let app = open();
    let id = add(&app, "social");
    put(&app, id, &[("debt", "approved", 30), ("equity", "approved", 45), ("assets", "approved", 100)]);
    put(&app, id, &[("staff_total", "only", 4), ("staff_male", "only", 1), ("staff_female", "only", 2), ("staff_regular", "only", 4)]);
    let f = view(&app, id);
    assert_eq!(f["inner"][0], json!({ "side": "approved", "item": "assets", "printed": 100, "sum": 75, "diff": 25 }));
    assert_eq!((f["inner"][1]["item"].clone(), f["inner"].as_array().unwrap().len()), (json!("staff_sex"), 2));
}

#[test]
fn costs_that_differ_from_the_books_are_only_looked_at() {
    let app = open();
    let id = sample(&app);
    let e = view(&app, id)["items"]["spend_total"].clone();
    // 70,000,000 + 56,000,000 against the results.
    assert_eq!((e["status"].clone(), e["use"].clone()), (json!("same"), json!(126_000_000)));
    put(&app, id, &[("cogs", "book", 71_000_000)]);
    let f = view(&app, id);
    assert_eq!((f["items"]["spend_total"]["status"].clone(), f["items"]["spend_total"]["use"].clone()), (json!("check"), json!(126_000_000)));
    assert_eq!(f["counts"]["check"], 1);
    let stamp = f["items"]["spend_total"]["stamp"].clone();
    call(&app, "value.ack", json!({ "id": id, "item": "spend_total", "stamp": stamp }));
    assert_eq!(view(&app, id)["items"]["spend_total"]["status"], "checked");
    put(&app, id, &[("cogs", "book", 72_000_000)]);
    assert_eq!(view(&app, id)["items"]["spend_total"]["status"], "check");
    // With two tables about cost it is not known what belongs where.
    call(&app, "table.set", json!({ "id": id, "type": "benefit", "on": true }));
    assert!(view(&app, id)["items"]["spend_total"].is_null());
}

// ---------- the reserve ----------
#[test]
fn the_least_reserve_is_rounded_up_and_stops_at_three_times_the_capital() {
    let min = |retained, rate, capital, reserve| rules::reserve_min(retained, rate, capital, reserve);
    let big = Some(1_000_000_000);
    assert_eq!(min(4_500_000, 30, big, Some(0)), (1_350_000, false));
    assert_eq!(min(4_500_000, 10, big, Some(0)), (450_000, false));
    assert_eq!(min(4_500_000, 30, Some(20_000_000), Some(59_000_000)), (1_000_000, true));
    assert_eq!(min(4_500_000, 30, Some(20_000_000), Some(61_000_000)).0, 0);
    assert_eq!(min(1, 30, big, Some(0)).0, 1);
    assert_eq!((min(0, 30, None, None).0, min(-9, 30, None, None).0, min(10, 30, None, None).0), (0, 0, 3));
    assert_eq!((rules::reserve_rate("general", true), rules::reserve_rate("mixed_union", false), rules::reserve_rate("mixed_union", true), rules::reserve_rate("social", false)), (10, 10, 30, 30));
}

#[test]
fn the_reserve_goes_by_the_approved_report_until_the_values_are_decided() {
    let app = open();
    let id = sample(&app);
    let r = view(&app, id)["reserve"].clone();
    assert_eq!((r["min"].clone(), r["short"].clone(), r["approved_basis"].clone()), (json!(1_200_000), json!(200_000), json!(true)));
    decide(&app, id, "tax", "book");
    let r = view(&app, id)["reserve"].clone();
    assert_eq!((r["min"].clone(), r["approved_basis"].clone()), (json!(1_155_000), json!(false)));
}

#[test]
fn a_loss_with_earnings_kept_from_before_is_only_advice() {
    let app = open();
    let id = add(&app, "general");
    put(&app, id, &[("net", "approved", -100), ("carried", "approved", 1_100), ("reserve_put", "approved", 0)]);
    let r = view(&app, id)["reserve"].clone();
    assert_eq!((r["min"].clone(), r["short"].clone(), r["advice"].clone(), r["no_cap"].clone()), (json!(100), json!(100), json!(true), json!(true)));
}

// ---------- the main business ----------
#[test]
fn forty_percent_is_never_rounded_up_to() {
    let sum = |main, other| Sum { main, other, blank: vec![], rows: 2 };
    let a = sum(50_400_000, 75_600_000);
    assert_eq!((a.tenths(), a.ok()), (Some(400), Some(true)));
    assert_eq!((sum(38, 62).tenths(), sum(38, 62).ok()), (Some(380), Some(false)));
    let b = sum(39_960_000, 60_040_000);
    assert_eq!((b.tenths(), b.ok()), (Some(399), Some(false)));
    assert_eq!((sum(0, 0).tenths(), sum(0, 0).ok(), sum(0, 0).nothing()), (None, None, true));
    assert_eq!(enough(&[sum(25, 75), sum(15, 85)]), Some(true));
    assert_eq!(enough(&[sum(1, 2), sum(1, 15)]), Some(false));
    assert_eq!(enough(&[sum(1, 2), sum(0, 0)]), None);
    assert_eq!(Sum::of(&[(1, true, Some(5)), (2, false, None)]).tenths(), None);
}

#[test]
fn a_share_under_forty_or_no_results_needs_a_reason() {
    let app = open();
    let id = add(&app, "social");
    let row = |main: bool| call(&app, "business.put", json!({ "id": id, "row": { "type": "local", "main": main, "name": "가" } }))["id"].as_i64().unwrap();
    let (a, b) = (row(true), row(false));
    let done = |x: i64, y: i64| put(&app, id, &[(&format!("biz.{a}.done"), "result", x), (&format!("biz.{b}.done"), "result", y)]);
    assert_eq!(view(&app, id)["ratio"]["done"]["ok"], Value::Null);
    assert_eq!(view(&app, id)["tables"][0]["done"]["blank"], json!([a, b]));
    done(38, 62);
    let f = view(&app, id);
    assert_eq!((f["unmet_needed"].clone(), f["tables"][0]["done"]["tenths"].clone()), (json!(true), json!(380)));
    assert!(f["steps"][3]["missing"].as_array().unwrap().contains(&json!({ "what": "text", "key": "unmet" })));
    done(0, 0);
    assert_eq!(view(&app, id)["ratio"]["done"], json!({ "ok": null, "none": true }));
    assert_eq!(view(&app, id)["unmet_needed"], true);
    done(40, 60);
    assert_eq!(view(&app, id)["unmet_needed"], false);
}

#[test]
fn another_basis_empties_the_numbers_and_two_types_have_two_rows() {
    let app = open();
    let id = add(&app, "social");
    call(&app, "table.set", json!({ "id": id, "type": "service", "on": true }));
    let t = view(&app, id)["tables"][0].clone();
    assert_eq!((t["basis"].clone(), t["rows"].as_array().unwrap().len()), (json!("people"), 2));
    let row = t["rows"][0]["id"].as_i64().unwrap();
    put(&app, id, &[(&format!("biz.{row}.done"), "result", 40)]);
    assert_eq!(refused(&app, "table.set", json!({ "id": id, "type": "service", "basis": "cost" })), "error.side");
    assert_eq!(refused(&app, "business.delete", json!({ "id": id, "row": row })), "error.status");
    // Off hides, and keeps.
    call(&app, "table.set", json!({ "id": id, "type": "service", "on": false }));
    assert!(view(&app, id)["items"][format!("biz.{row}.done")].is_null());
    call(&app, "table.set", json!({ "id": id, "type": "service", "on": true }));
    assert_eq!(view(&app, id)["items"][format!("biz.{row}.done")]["use"], 40);
    call(&app, "table.set", json!({ "id": id, "type": "service", "basis": "hours" }));
    assert_eq!(view(&app, id)["items"][format!("biz.{row}.done")]["status"], "empty");
}

#[test]
fn entrusted_results_are_held_against_the_books() {
    let app = open();
    let id = add(&app, "social");
    let row = call(&app, "business.put", json!({ "id": id, "row": { "type": "entrusted", "main": true, "name": "위탁" } }))["id"].as_i64().unwrap();
    let key = format!("biz.{row}.done");
    put(&app, id, &[(&key, "book", 900), (&key, "result", 1000)]);
    let e = view(&app, id)["items"][&key].clone();
    assert_eq!((e["status"].clone(), e["use"].clone()), (json!("check"), json!(1000)));
}

// ---------- meetings ----------
fn meet(app: &App, id: i64, side: &str, kind: &str, day: &str, more: Value) -> i64 {
    let mut row = json!({ "side": side, "kind": kind, "day": day });
    more.as_object().unwrap().iter().for_each(|(k, v)| row[k] = v.clone());
    call(app, "meeting.put", json!({ "id": id, "row": row }))["id"].as_i64().unwrap()
}
fn pairs(app: &App, id: i64) -> Vec<String> {
    view(app, id)["pairs"].as_array().unwrap().iter().map(|p| p["state"].as_str().unwrap().to_string()).collect()
}

#[test]
fn minutes_pair_with_the_list_by_kind_and_day() {
    let app = open();
    let id = add(&app, "social");
    meet(&app, id, "minutes", "board", "2025-03-02", json!({ "place": "사무실", "total": 5, "present": 5 }));
    meet(&app, id, "activity", "board", "2025-03-02", json!({ "place": "사 무실", "total": 5, "present": 4 }));
    assert_eq!(view(&app, id)["pairs"][0]["fields"], json!(["present"]));
    let lone = meet(&app, id, "activity", "board", "2025-06-02", json!({}));
    assert_eq!(pairs(&app, id), ["content", "no_minutes"]);
    let other = meet(&app, id, "minutes", "board", "2025-06-03", json!({}));
    assert_eq!(pairs(&app, id), ["content", "day"]);
    call(&app, "meeting.delete", json!({ "id": id, "row": other }));
    call(&app, "meeting.waive", json!({ "id": id, "row": lone, "reason": "서면으로 대신함" }));
    assert_eq!(pairs(&app, id), ["content", "waived"]);
    assert_eq!(view(&app, id)["counts"]["decide"], 1);
    assert_eq!(refused(&app, "meeting.put", json!({ "id": id, "row": { "side": "minutes", "kind": "board", "day": "2025-03-02", "total": 3, "present": 4 } })), "error.present");
}

#[test]
fn two_on_one_day_pair_by_time_first() {
    let app = open();
    let id = add(&app, "social");
    for (side, time, n) in [("minutes", "10:00", 1), ("minutes", "15:00", 2), ("activity", "15:00", 2), ("activity", "10:00", 1)] {
        meet(&app, id, side, "board", "2025-03-02", json!({ "time": time, "present": n }));
    }
    assert_eq!(pairs(&app, id), ["same", "same"]);
}

#[test]
fn meetings_outside_the_year_are_pointed_at_except_the_closing() {
    let app = open();
    let id = add(&app, "social");
    let row = meet(&app, id, "activity", "general", "2026-01-25", json!({ "note": "regular" }));
    assert_eq!(view(&app, id)["meetings"][0]["outside"], true);
    call(&app, "meeting.put", json!({ "id": id, "row": { "id": row, "side": "activity", "kind": "general", "day": "2026-01-25", "note": "regular", "closing_ok": true } }));
    assert_eq!(view(&app, id)["meetings"][0]["outside"], false);
    call(&app, "meeting.put", json!({ "id": id, "row": { "id": row, "side": "activity", "kind": "general", "day": "2025-12-31", "note": "regular", "closing_ok": true } }));
    assert_eq!(view(&app, id)["approvals"]["closing_early"], true);
}

#[test]
fn the_closing_assembly_comes_first_in_the_last_month() {
    let app = at("2026-03-30");
    let id = add(&app, "social");
    assert_eq!(view(&app, id)["closing_first"], false);
    set_day(&app, "2026-03-31");
    let f = view(&app, id);
    assert_eq!((f["closing_first"].clone(), f["todo"][0]["what"].clone()), (json!(true), json!("closing_first")));
    meet(&app, id, "minutes", "general", "2026-01-25", json!({ "closing_ok": true }));
    assert_eq!(view(&app, id)["closing_first"], false);
}

#[test]
fn only_a_small_cooperative_goes_without_a_board() {
    let app = open();
    let id = add(&app, "social");
    put(&app, id, &[("members_total", "approved", 10)]);
    assert_eq!(refused(&app, "filing.edit", json!({ "id": id, "no_board": true })), "error.no_board");
    put(&app, id, &[("members_total", "approved", 9)]);
    meet(&app, id, "activity", "board", "2025-06-02", json!({}));
    call(&app, "filing.edit", json!({ "id": id, "no_board": true }));
    let f = view(&app, id);
    assert_eq!(f["pairs"], json!([]));
    assert!(!f["attachments"].as_array().unwrap().iter().any(|a| a["key"] == "minutes_board"));
    put(&app, id, &[("members_total", "approved", 12)]);
    let f = view(&app, id);
    assert_eq!((f["no_board"].clone(), f["warn"].clone()), (json!(true), json!([{ "what": "board", "key": "board" }])));
}

// ---------- the sample ----------
#[test]
fn the_sample_shows_what_was_planned() {
    for day in ["2026-12-31", "2026-02-10", "2028-04-30", "2027-03-01"] {
        let app = at(day);
        let id = sample(&app);
        let f = view(&app, id);
        let left = f["due"]["left"].as_i64().unwrap();
        assert!((59..=92).contains(&left), "{day}: {left}");
        let of = |status: &str| f["items"].as_object().unwrap().iter().filter(|(_, e)| e["status"] == status).map(|(k, _)| k.clone()).collect::<Vec<_>>();
        assert_eq!((of("diff"), of("derived")), (vec!["capital".to_string(), "tax".into()], vec!["net".to_string(), "retained".into()]));
        assert_eq!((f["counts"]["decide"].clone(), f["counts"]["write"].clone()), (json!(3), json!(1)));
        assert_eq!((f["tables"][0]["plan"]["tenths"].clone(), f["tables"][0]["done"]["tenths"].clone()), (json!(421), json!(400)));
        assert_eq!((f["inner"].clone(), f["warn"].clone()), (json!([]), json!([])));
        assert_eq!(f["attachments"].as_array().unwrap().iter().filter(|a| a["ready"] == true).count(), 3);
        assert_eq!(call(&app, "sample.load", json!({}))["added"], false);
        // Beside it, the person's own is what is shown.
        let own = call(&app, "filing.add", json!({ "kind": "social", "end": "2025-12-31" }))["id"].clone();
        assert_eq!(call(&app, "state", json!({}))["filing"]["id"], own);
        assert_eq!(call(&app, "sample.clear", json!({}))["n"], 1);
        assert_eq!(call(&app, "state", json!({}))["filings"].as_array().unwrap().len(), 1);
    }
}

#[test]
fn a_filing_can_be_finished() {
    let app = open();
    let id = sample(&app);
    decide(&app, id, "tax", "approved");
    decide(&app, id, "capital", "approved");
    let lone = view(&app, id)["pairs"].as_array().unwrap().iter().find(|p| p["state"] == "no_minutes").unwrap()["activity"].clone();
    call(&app, "meeting.waive", json!({ "id": id, "row": lone, "reason": "없음" }));
    put(&app, id, &[("reserve_put", "approved", 1_200_000), ("reserve_put", "book", 1_200_000)]);
    call(&app, "text.put", json!({ "id": id, "key": "microloan", "value": "no" }));
    for key in ["closing_report", "minutes_closing"] {
        call(&app, "attachment.put", json!({ "id": id, "key": key, "ready": true, "cleaned": true }));
    }
    let f = view(&app, id);
    for c in f["checks"].as_array().unwrap().iter().filter(|c| c["auto"] == false && c["ok"] == false) {
        call(&app, "check.put", json!({ "id": id, "key": c["key"], "on": true }));
    }
    // Values typed by hand have no place in a paper.
    let rows: Vec<Value> = view(&app, id)["items"].as_object().unwrap().iter().flat_map(|(k, e)| e["sides"].as_object().unwrap().iter().filter(|(_, c)| c["ver"].is_i64() && c["spot"] == "").map(|(s, c)| json!({ "item": k, "side": s, "value": c["value"], "doc": "자료", "spot": "1쪽" })).collect::<Vec<_>>()).collect();
    call(&app, "value.put", json!({ "id": id, "rows": rows }));
    let f = view(&app, id);
    assert_eq!((f["done"].clone(), f["counts"].clone()), (json!(true), json!({ "decide": 0, "write": 0, "check": 0, "files": 0, "checks": 0 })));
}

// ---------- the same thing changed in two places ----------
#[test]
fn a_change_on_an_old_state_is_not_saved() {
    let app = open();
    let id = add(&app, "social");
    put(&app, id, &[("debt", "book", 5)]);
    let save = |ver: i64| call(&app, "value.put", json!({ "id": id, "rows": [{ "item": "equity", "side": "book", "value": 1 }, { "item": "debt", "side": "book", "value": 6, "ver": ver }] }));
    put(&app, id, &[("debt", "book", 7)]);
    assert_eq!(save(1)["conflict"], json!({ "item": "debt", "side": "book", "value": 7, "ver": 2 }));
    // All or none.
    assert_eq!(view(&app, id)["items"]["equity"]["status"], "empty");
    assert_eq!(save(2)["vers"]["debt/book"], 3);
    call(&app, "value.clear", json!({ "id": id, "item": "debt", "side": "book", "ver": 3 }));
    assert_eq!(save(3), json!({ "gone": true }));
    call(&app, "text.put", json!({ "id": id, "key": "name", "value": "가" }));
    assert_eq!(call(&app, "text.put", json!({ "id": id, "key": "name", "value": "나", "ver": 9 }))["conflict"]["value"], "가");
    let row = call(&app, "officer.put", json!({ "id": id, "row": { "post": "chair", "name": "가", "career": "", "employee": false } }))["id"].clone();
    assert_eq!(call(&app, "officer.put", json!({ "id": id, "row": { "id": row, "post": "chair", "name": "나", "ver": 9 } }))["conflict"]["name"], "가");
    call(&app, "officer.delete", json!({ "id": id, "row": row }));
    assert_eq!(call(&app, "officer.put", json!({ "id": id, "row": { "id": row, "post": "chair", "name": "나", "ver": 1 } })), json!({ "gone": true }));
}

#[test]
fn what_was_removed_comes_back() {
    let app = open();
    let id = sample(&app);
    let bare = |f: &Value| {
        let names = |k: &str, n: &str| f[k].as_array().unwrap().iter().map(|x| x[n].clone()).collect::<Vec<_>>();
        (names("officers", "name").len(), names("records", "body").len(), names("meetings", "day").len(), f["tables"][0]["plan"]["total"].clone(), f["items"]["tax"]["sides"]["book"]["value"].clone())
    };
    let before = view(&app, id);
    for (method, key) in [("officer.delete", "officers"), ("record.delete", "records"), ("meeting.delete", "meetings")] {
        let removed = call(&app, method, json!({ "id": id, "row": before[key][0]["id"] }))["removed"].clone();
        assert_ne!(bare(&view(&app, id)), bare(&before));
        call(&app, "restore", json!({ "id": id, "removed": removed }));
        assert_eq!(bare(&view(&app, id)), bare(&before), "{method}");
    }
    let row = before["tables"][0]["rows"][0]["id"].clone();
    let removed = call(&app, "business.delete", json!({ "id": id, "row": row }))["removed"].clone();
    assert_eq!(view(&app, id)["tables"][0]["plan"]["total"], 88_000_000);
    call(&app, "restore", json!({ "id": id, "removed": removed }));
    let removed = call(&app, "value.clear", json!({ "id": id, "item": "tax", "side": "book" }))["removed"].clone();
    call(&app, "restore", json!({ "id": id, "removed": removed }));
    assert_eq!(bare(&view(&app, id)), bare(&before));
}

// ---------- a printed sum and its parts ----------
#[test]
fn a_printed_sum_no_part_explains_is_decided_by_the_person() {
    let app = open();
    let id = add(&app, "social");
    for (item, n) in [("sales", 120_000_000), ("cogs", 70_000_000), ("sga", 56_000_000), ("nonop_income", 12_000_000), ("tax", 500_000)] {
        put(&app, id, &[(item, "approved", n), (item, "book", n)]);
    }
    put(&app, id, &[("nonop_cost", "book", 1_300_000), ("net", "approved", 4_500_000), ("assets", "approved", 100), ("debt", "book", 50), ("equity", "book", 40)]);
    let f = view(&app, id);
    for (key, diff) in [("net", -300_000), ("assets", -10)] {
        let e = &f["items"][key];
        assert_eq!((&e["status"], &e["use"], &e["diff"]), (&json!("diff"), &Value::Null, &json!(diff)), "{key}");
    }
    assert_eq!(f["counts"]["decide"], 2);
    decide(&app, id, "net", "approved");
    assert_eq!(view(&app, id)["items"]["net"]["use"], 4_500_000);
    // Both papers print the same sum, and neither is the sum of its parts.
    put(&app, id, &[("assets", "book", 100)]);
    let e = view(&app, id)["items"]["assets"].clone();
    assert_eq!((e["status"].clone(), e["use"].clone(), e["diff"].clone(), e["kind"].clone()), (json!("diff"), Value::Null, json!(-10), json!("amount")));
}

#[test]
fn members_decided_by_kind_count_for_the_duty() {
    let app = open();
    let id = add(&app, "general");
    put(&app, id, &[("capital", "approved", 1_000), ("members_producer", "approved", 99), ("members_consumer", "approved", 100), ("members_producer", "roster", 100), ("members_consumer", "roster", 100)]);
    for key in ["members_staff", "members_volunteer", "members_backer"] {
        put(&app, id, &[(key, "approved", 0), (key, "roster", 0)]);
    }
    assert_eq!(view(&app, id)["judge"]["approved_differs"], true);
    decide(&app, id, "members_producer", "approved");
    let j = view(&app, id)["judge"].clone();
    assert_eq!((&j["members"], &j["members_from"], &j["verdict"], &j["approved_differs"]), (&json!(199), &json!("decided"), &json!("no"), &json!(false)));
}

#[test]
fn a_wrong_sum_in_the_books_does_not_lower_the_reserve() {
    let app = open();
    let id = add(&app, "social");
    for side in ["approved", "book"] {
        put(&app, id, &[("carried", side, 4_000_000), ("net", side, 6_000_000), ("capital", side, 100_000_000), ("reserve", side, 0), ("reserve_put", side, 2_000_000)]);
    }
    put(&app, id, &[("retained", "approved", 10_000_000), ("retained", "book", 5_000_000)]);
    let r = view(&app, id)["reserve"].clone();
    assert_eq!((&r["min"], &r["short"]), (&json!(3_000_000), &json!(1_000_000)));
    decide(&app, id, "retained", "book");
    assert_eq!(view(&app, id)["reserve"]["min"], 1_500_000);
}

#[test]
fn what_was_seen_empty_is_not_written_over() {
    let app = open();
    let id = add(&app, "social");
    let put_new = |n: i64| call(&app, "value.put", json!({ "id": id, "rows": [{ "item": "debt", "side": "book", "value": n, "ver": 0 }] }));
    assert_eq!(put_new(100)["vers"]["debt/book"], 1);
    assert_eq!(put_new(200)["conflict"]["value"], 100);
    let text = |value: &str| call(&app, "text.put", json!({ "id": id, "key": "phone", "value": value, "ver": 0 }));
    assert_eq!(text("1")["ver"], 1);
    assert_eq!(text("2")["conflict"]["value"], "1");
}

#[test]
fn a_business_comes_back_with_its_decisions() {
    let app = open();
    let id = add(&app, "social");
    let row = call(&app, "business.put", json!({ "id": id, "row": { "type": "local", "main": true, "name": "반찬" } }))["id"].as_i64().unwrap();
    let plan = format!("biz.{row}.plan");
    put(&app, id, &[(&plan, "approved", 100), (&plan, "result", 90)]);
    decide(&app, id, &plan, "result");
    decide(&app, id, &plan, "approved");
    let before = view(&app, id);
    let removed = call(&app, "business.delete", json!({ "id": id, "row": row }))["removed"].clone();
    for _ in 0..2 {
        call(&app, "restore", json!({ "id": id, "removed": removed }));
        let f = view(&app, id);
        assert_eq!(f["items"][&plan], before["items"][&plan]);
        assert_eq!(f["tables"][0]["rows"].as_array().unwrap().len(), 1);
    }
}

#[test]
fn taking_a_removal_back_is_no_change() {
    let app = open();
    let id = add(&app, "social");
    let row = call(&app, "record.put", json!({ "id": id, "row": { "kind": "history", "day": "2020-01-01", "body": "설립" } }))["id"].clone();
    call(&app, "filing.submit", json!({ "id": id, "day": "2026-02-01" }));
    call(&app, "filing.revise", json!({ "id": id, "reason": "잘못 적음" }));
    call(&app, "filing.edit", json!({ "id": id, "kind": "social_union" }));
    let removed = call(&app, "record.delete", json!({ "id": id, "row": row }))["removed"].clone();
    assert_eq!(view(&app, id)["fixed"], json!(["filing", "record.history"]));
    call(&app, "restore", json!({ "id": id, "removed": removed }));
    assert_eq!(view(&app, id)["fixed"], json!(["filing"]));
}

#[test]
fn a_tool_neither_empties_a_text_nor_decides_what_is_not_open() {
    let app = open();
    let id = sample(&app);
    let f = view(&app, id);
    let run = |name: &str, args: Value| app.tool(&format!("{T}{name}"), &args, None, false);
    for (key, value) in [("purpose", ""), ("name", " "), ("targets", "king")] {
        let e = run("edit_text", json!({ "filing": id, "action": "set", "key": key, "value": value, "ver": f["texts"][key]["ver"] })).unwrap_err();
        assert!(e.1.contains("clear"), "{}", e.1);
    }
    let args = json!({ "filing": id, "action": "clear", "key": "purpose" });
    assert!(run("edit_text", args.clone()).is_err());
    assert_eq!(view(&app, id)["texts"], f["texts"]);
    let name = format!("{T}edit_text");
    let card = app.card(&name, &args, "ko").unwrap();
    app.tool(&name, &args, Some(&card["stamp"]), false).unwrap();
    assert!(view(&app, id)["texts"]["purpose"].is_null());

    let decide = |item: &str| run("edit_value", json!({ "filing": id, "action": "decide", "item": item, "side": "approved", "reason": "확인함", "stamp": f["items"][item]["stamp"] }));
    let e = decide("net").unwrap_err();
    assert!(e.1.contains("tax") && e.1.contains("법인세등"), "{}", e.1);
    assert!(decide("sales").is_err());
    assert_eq!(view(&app, id)["items"]["net"], f["items"]["net"]);
    let args = json!({ "id": id, "item": "net", "side": "approved", "reason": "확인함", "stamp": f["items"]["net"]["stamp"] });
    assert_eq!(refused(&app, "value.decide", args), "error.status");
}

// ---------- reading ----------
/// The person picks the type of the businesses a report names without one.
fn placed(read: &Value) -> Value {
    let mut rows = read["businesses"].clone();
    rows.as_array_mut().unwrap().iter_mut().filter(|b| b["type"].is_null()).for_each(|b| b["type"] = json!("local"));
    rows
}

#[test]
fn what_was_read_goes_in_except_where_it_changed_meanwhile() {
    let app = open();
    let id = add(&app, "social");
    put(&app, id, &[("debt", "approved", 1)]);
    let text = call(&app, "sample.text", json!({ "side": "approved" }))["text"].clone();
    let r = call(&app, "read", json!({ "id": id, "side": "approved", "doc": "결산", "text": text, "ai": false }));
    let row = |key: &str| r["rows"].as_array().unwrap().iter().find(|x| x["item"] == key).unwrap().clone();
    assert_eq!((row("debt")["on"].clone(), row("debt")["now"].clone(), row("equity")["on"].clone()), (json!(false), json!(1), json!(true)));
    put(&app, id, &[("equity", "approved", 3)]);
    let out = call(&app, "take", json!({ "id": id, "side": "approved", "doc": "결산", "rows": r["rows"], "businesses": placed(&r) }));
    assert_eq!(out["skipped"], json!([{ "item": "equity", "side": "approved", "mine": 45_000_000, "now": 3, "ver": 1 }]));
    let f = view(&app, id);
    assert_eq!((f["items"]["debt"]["use"].clone(), f["items"]["debt"]["sides"]["approved"]["doc"].clone()), (json!(30_000_000), json!("결산")));
    assert_eq!(f["tables"][0]["plan"]["tenths"], 421);
    // The results fill the same businesses.
    let text = call(&app, "sample.text", json!({ "side": "result" }))["text"].clone();
    let r = call(&app, "read", json!({ "id": id, "side": "result", "doc": "지출", "text": text, "ai": false }));
    call(&app, "take", json!({ "id": id, "side": "result", "doc": "지출", "businesses": placed(&r) }));
    let t = view(&app, id)["tables"][0].clone();
    assert_eq!((t["rows"].as_array().unwrap().len(), t["done"]["tenths"].clone()), (4, json!(400)));
}

#[test]
fn papers_and_minutes_go_in_once() {
    let app = open();
    let id = add(&app, "social");
    for _ in 0..2 {
        for side in ["papers", "minutes"] {
            let text = call(&app, "sample.text", json!({ "side": side }))["text"].clone();
            let mut r = call(&app, "read", json!({ "id": id, "side": side, "doc": "자료", "text": text, "ai": false }));
            r["id"] = json!(id);
            r["side"] = json!(side);
            r["doc"] = json!("자료");
            call(&app, "take", r);
        }
    }
    let f = view(&app, id);
    let n = |k: &str| f[k].as_array().unwrap().len();
    assert_eq!((n("officers"), n("records"), n("meetings")), (5, 2, 1));
    assert_eq!(f["items"]["staff_total"]["use"], 4);
    // The example meeting stands in the year of the made-up cooperative.
    assert_eq!(f["meetings"][0]["day"], "2026-01-25");
}

#[test]
fn a_business_nobody_placed_is_not_taken() {
    let app = open();
    let id = add(&app, "social");
    let row = json!({ "name": "가", "type": "local", "main": null, "plan": 1, "unit": 1 });
    assert_eq!(refused(&app, "take", json!({ "id": id, "side": "result", "businesses": [row], "texts": [{ "key": "name", "value": "가" }] })), "error.undecided");
    assert_eq!(view(&app, id)["texts"], json!({}));
}

// ---------- other plugins ----------
/// What a reading tool of another plugin answers.
fn told(result: Value) -> Value {
    json!({ "summary": "Said.", "result": result })
}
fn people() -> Value {
    told(json!({ "people": [
        { "joined": "2020-01-01", "left": null }, { "joined": "2025-12-31", "left": null }, { "joined": "2020-01-01", "left": "2025-12-31" },
        { "joined": "2020-01-01", "left": "2025-12-30" }, { "joined": "2026-01-01", "left": null }, { "joined": "", "left": null },
    ] }))
}
fn month(count: i64, currency: &str) -> Value {
    told(json!({ "currency": currency, "count": count, "supply": 1_000 * count }))
}

#[test]
fn other_plugins_offer_the_staff_and_the_sales_of_the_year() {
    let app = open();
    let id = add(&app, "social");
    // The tools refuse an argument they do not know.
    app.host.stand_in(|_, p| match (p["id"].as_str(), p["method"].as_str()) {
        (Some("hr_records"), Some("hr_records_own_staff")) if p["args"] == json!({}) => Ok(people()),
        (Some("sales_ledger"), Some("sales_ledger_month_sales")) if p["args"].as_object().is_some_and(|a| a.len() == 1 && a["month"].is_string()) => Ok(month(2, "KRW")),
        _ => Err(format!("method not found: {}", p["method"])),
    });
    let offers = call(&app, "offers", json!({ "id": id }))["offers"].clone();
    assert_eq!(offers[1], json!({ "item": "staff_total", "plugin": "hr_records", "plugin_name": "인사 기록", "value": 3, "more": 1, "day": TODAY }));
    assert_eq!((offers[0]["item"].clone(), offers[0]["value"].clone()), (json!("sales"), json!(24_000)));
    assert_eq!(view(&app, id)["items"]["staff_total"]["status"], "empty");
    // Late: the last answer stays with its day. Not there: nothing.
    set_day(&app, "2026-02-11");
    app.host.stand_in(|_, _| Err("host.plugins.call timed out".into()));
    assert_eq!(call(&app, "offers", json!({ "id": id }))["offers"], offers);
    // Not there, without the call in its list, or an older version that does not know it.
    for why in ["hr_records is not installed", "sales_ledger does not provide it", "method not found: sales_ledger_month_sales"] {
        app.host.stand_in(|_, p| Ok(if p["id"] == "hr_records" { people() } else { month(2, "KRW") }));
        assert_eq!(call(&app, "offers", json!({ "id": id }))["offers"].as_array().unwrap().len(), 2, "{why}");
        app.host.stand_in(move |_, _| Err(why.into()));
        assert_eq!(call(&app, "offers", json!({ "id": id }))["offers"], json!([]), "{why}");
    }
}

#[test]
fn no_sales_are_offered_from_an_incomplete_year() {
    let offered = |end: &str, start: &str, answer: fn(usize) -> Result<Value, String>| {
        let app = open();
        let id = call(&app, "filing.add", json!({ "kind": "social", "start": start, "end": end }))["id"].clone();
        let n = AtomicUsize::new(0);
        app.host.stand_in(move |_, p| if p["id"] == "hr_records" { Err("is not installed".into()) } else { answer(n.fetch_add(1, Ordering::Relaxed)) });
        call(&app, "offers", json!({ "id": id }))["offers"].as_array().unwrap().len()
    };
    let (year, first) = ("2025-12-31", "2025-01-01");
    assert_eq!(offered(year, first, |_| Ok(month(1, "KRW"))), 1);
    assert_eq!(offered(year, first, |n| if n == 7 { Err("x".into()) } else { Ok(month(1, "KRW")) }), 0);
    assert_eq!(offered(year, first, |_| Ok(month(1, "USD"))), 0);
    assert_eq!(offered(year, first, |_| Ok(month(0, "KRW"))), 0);
    assert_eq!(offered(year, "2025-02-01", |_| Ok(month(1, "KRW"))), 0);
    assert_eq!(offered("2026-12-31", "2026-01-01", |_| Ok(month(1, "KRW"))), 0);
}

#[test]
fn a_slow_plugin_is_waited_for_five_seconds_in_all() {
    let app = open();
    let id = add(&app, "social");
    app.host.stand_in(|_, p| {
        std::thread::sleep(Duration::from_millis(900));
        Ok(if p["id"] == "hr_records" { people() } else { month(1, "KRW") })
    });
    let from = std::time::Instant::now();
    let offers = call(&app, "offers", json!({ "id": id }))["offers"].clone();
    assert!(from.elapsed() < Duration::from_millis(6500), "{:?}", from.elapsed());
    assert_eq!((offers.as_array().unwrap().len(), offers[0]["item"].clone()), (1, json!("staff_total")));
}

#[test]
fn deadlines_go_to_other_plugins_without_the_sample_and_the_submitted() {
    let app = open();
    sample(&app);
    let id = add(&app, "social");
    let ask = |app: &App, from: &str, to: &str| app.call("coop_disclosure_dates", &json!({ "from": from, "to": to })).unwrap()["result"]["dates"].clone();
    assert_eq!(ask(&app, "2026-04-30", "2026-04-30"), json!([{ "id": id, "kind": "disclosure_due", "title": "2025 회계연도 경영공시 마감", "date": "2026-04-30" }]));
    assert_eq!(ask(&app, "2026-05-01", "2026-12-31"), json!([]));
    assert!(app.call("coop_disclosure_dates", &json!({ "from": "2026-05-01" })).is_err());
    call(&app, "filing.submit", json!({ "id": id, "day": TODAY }));
    assert_eq!(ask(&app, "2026-01-01", "2026-12-31"), json!([]));
    call(&app, "filing.revise", json!({ "id": id, "reason": "x" }));
    assert_eq!(ask(&app, "2026-01-01", "2026-12-31"), json!([]));
}

// ---------- reminders ----------
#[test]
fn reminds_once_at_30_7_and_1_days() {
    let app = open();
    let id = add(&app, "social");
    let n = |day: &str| {
        set_day(&app, day);
        others::due_now(&app).unwrap().iter().map(|(_, v)| v["n"].as_i64().unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(n("2026-03-30"), [0i64; 0]);
    assert_eq!(n("2026-03-31"), [30]);
    assert_eq!(n("2026-04-01"), [0i64; 0]);
    assert_eq!(n("2026-04-29"), [1]);
    assert_eq!(n("2026-04-30"), [0i64; 0]);
    assert_eq!(n("2026-05-01"), [0i64; 0]);
    call(&app, "filing.edit", json!({ "id": id, "start": "2025-02-01", "end": "2026-01-31" }));
    assert_eq!(n("2026-05-28"), [3]);
    // Not for one that does not have to disclose, nor for the sample.
    let app = at("2026-04-25");
    call(&app, "filing.add", json!({ "kind": "general", "end": "2025-12-31", "members": 5, "capital": 5 }));
    sample(&app);
    assert_eq!(others::due_now(&app).unwrap().len(), 0);
}

// ---------- the widget and the sheet ----------
#[test]
fn the_widget_shows_the_nearest_deadline() {
    let app = open();
    let w = || call(&app, "widget", json!({}));
    assert_eq!(w(), json!({ "state": "none" }));
    sample(&app);
    assert_eq!((w()["state"].clone(), w()["sample"].clone()), (json!("open"), json!(true)));
    let id = add(&app, "social");
    assert_eq!((w()["id"].clone(), w()["left"].clone(), w()["date"].clone()), (json!(id), json!(79), json!("2026-04-30")));
    call(&app, "filing.submit", json!({ "id": id, "day": "2026-02-01" }));
    assert_eq!((w()["state"].clone(), w()["submitted_on"].clone()), (json!("submitted"), json!("2026-02-01")));
}

#[test]
fn a_step_is_copied_in_the_order_of_the_site() {
    let app = open();
    let id = sample(&app);
    let rows = |step: i64| call(&app, "sheet", json!({ "id": id, "step": step }))["rows"].as_array().unwrap().clone();
    let of = |step: i64, label: &str| rows(step).into_iter().find(|r| r["label"] == label).unwrap();
    assert_eq!((of(2, "매출액")["value"].clone(), of(2, "매출액")["shown"].clone()), (json!("120000000"), json!("120,000,000")));
    assert_eq!((of(2, "법인세등")["state"].clone(), of(2, "법인세등")["value"].clone()), (json!("decide"), json!("")));
    assert_eq!(of(4, "주 사업 비율(결산)")["value"], "40.0%");
    assert_eq!(rows(3).len(), 6);
    assert_eq!(of(1, "사업자등록번호")["value"], "없음");
    put(&app, id, &[("cogs", "approved", 130_000_000), ("cogs", "book", 130_000_000)]);
    assert_eq!((of(2, "매출총손익")["value"].clone(), of(2, "매출총손익")["shown"].clone()), (json!("10000000"), json!("손실 10,000,000")));
}

// ---------- the assistant ----------
#[test]
fn tools_answer_for_the_persons_own_filing() {
    let app = open();
    assert_eq!(tool(&app, "overview", json!({})), json!({ "none": true }));
    let sample = sample(&app);
    let id = add(&app, "social");
    for name in ["overview", "compare", "texts", "officers", "records", "meetings", "businesses", "attachments", "checklist", "suggestions"] {
        assert_eq!(tool(&app, name, json!({}))["filing"]["id"], id, "{name}");
        assert_eq!(tool(&app, name, json!({ "filing": sample }))["filing"]["sample"], true, "{name}");
    }
    assert_eq!(tool(&app, "filings", json!({}))["filings"].as_array().unwrap().len(), 2);
    assert_eq!(tool(&app, "compare", json!({ "filing": sample, "only": "open" }))["items"].as_array().unwrap().len(), 4);
    assert_eq!(tool(&app, "check_rule", json!({ "kind": "general", "end": "2025-12-31", "members": 200 }))["due"]["date"], "2026-04-30");
    let text = call(&app, "sample.text", json!({ "side": "roster" }))["text"].clone();
    let read = tool(&app, "read_document", json!({ "source": "roster", "text": text }));
    assert_eq!(read["total"], 7);
    assert!(!read.to_string().contains("한가온"));
    assert!(tool(&app, "fill_sheet", json!({ "filing": sample, "step": 2 }))["text"].as_str().unwrap().contains("120000000"));
}

#[test]
fn tools_write_nothing_over_that_they_did_not_read() {
    let app = open();
    let id = add(&app, "social");
    let set = |value: i64, ver: Value| tool(&app, "edit_value", json!({ "action": "set", "rows": [{ "item": "debt", "side": "book", "value": value, "ver": ver }] }));
    assert_eq!(set(5, Value::Null)["n"], 1);
    assert_eq!(set(6, Value::Null)["conflict"]["value"], 5);
    assert_eq!(set(6, json!(1))["n"], 1);
    assert_eq!(view(&app, id)["items"]["debt"]["sides"]["book"]["by"], "ai");
    let row = tool(&app, "edit_officer", json!({ "action": "save", "post": "chair", "name": "한가온", "career": "부엌" }))["id"].clone();
    let renamed = |ver: Value| tool(&app, "edit_officer", json!({ "action": "save", "row": row, "name": "서도담", "ver": ver }));
    assert_eq!(renamed(Value::Null)["conflict"]["name"], "한가온");
    renamed(json!(1));
    let o = view(&app, id)["officers"][0].clone();
    assert_eq!((o["name"].clone(), o["career"].clone()), (json!("서도담"), json!("부엌")));
    let table = tool(&app, "edit_business", json!({ "action": "table", "type": "local" }));
    assert_eq!(table["ver"], 1);
    call(&app, "filing.submit", json!({ "id": id, "day": "2026-02-01" }));
    let e = app.tool("coop_disclosure_edit_text", &json!({ "action": "set", "key": "name", "value": "가" }), None, false).unwrap_err();
    assert!(e.1.contains("action revise"), "{}", e.1);
}

#[test]
fn removing_shows_a_card_first() {
    let app = open();
    let id = sample(&app);
    let f = view(&app, id);
    let row = f["tables"][0]["rows"][0]["id"].clone();
    let asked = [
        ("edit_value", json!({ "action": "clear", "item": "tax", "side": "book" })), ("edit_officer", json!({ "action": "delete", "row": f["officers"][0]["id"] })),
        ("edit_record", json!({ "action": "delete", "row": f["records"][0]["id"] })), ("edit_meeting", json!({ "action": "delete", "row": f["meetings"][0]["id"] })),
        ("edit_business", json!({ "action": "delete", "row": row })), ("edit_business", json!({ "action": "change_basis", "type": "local", "basis": "hours" })),
        ("edit_filing", json!({ "action": "delete", "filing": id })), ("sample", json!({ "action": "clear" })),
    ];
    for (name, mut args) in asked {
        if name != "sample" && args["filing"].is_null() {
            args["filing"] = json!(id);
        }
        let name = format!("{T}{name}");
        let card = app.card(&name, &args, "ko").unwrap();
        assert!(!card["rows"].as_array().unwrap().is_empty());
        assert!(app.tool(&name, &args, None, false).is_err(), "{name}");
        if args["action"] == "clear" && name.ends_with("value") {
            // Changed after the person read the card.
            put(&app, id, &[("tax", "book", 1)]);
            assert!(app.tool(&name, &args, Some(&card["stamp"]), false).is_err());
        }
        if name.ends_with("filing") {
            assert_eq!(card["rows"][0]["value"], "2025 회계연도 공시");
            continue;
        }
        let card = app.card(&name, &args, "ko").unwrap();
        app.tool(&name, &args, Some(&card["stamp"]), false).unwrap_or_else(|e| panic!("{name} {args}: {e:?}"));
    }
    assert_eq!(call(&app, "state", json!({}))["filings"], json!([]));
}

#[test]
fn a_reason_is_drafted_from_the_facts_only() {
    let app = open();
    let id = sample(&app);
    app.host.stand_in(|_, p| {
        assert!(p["input"].as_str().unwrap().contains("법인세등"));
        Ok(json!({ "value": { "first": "결산보고서", "reason": "세무 조정으로 150,000원이 늘었다. 가산세 99,000원이 붙었다." } }))
    });
    let r = call(&app, "reason", json!({ "id": id, "item": "tax" }));
    assert_eq!((r["by"].clone(), r["odd"].clone()), (json!("ai"), json!(["가산세 99,000원이 붙었다."])));
    app.host.stand_in(|_, _| Err("no model".into()));
    assert_eq!(call(&app, "reason", json!({ "id": id, "item": "tax" }))["by"], "none");
}

#[test]
fn files_arrive_as_text() {
    let app = open();
    // "부채 총계\t5" in UTF-8
    let r = call(&app, "file.text", json!({ "name": "a.txt", "data": "67aA7LGEIOy0neqzhAk1" }));
    assert_eq!(r["text"].as_str().unwrap().trim(), "부채 총계\t5");
    assert_eq!(refused(&app, "file.text", json!({ "name": "a.hwp", "data": "AAAA" })), "error.file_hwp");
    assert_eq!(refused(&app, "file.text", json!({ "name": "a.txt", "data": "*" })), "error.file_unread");
}

/// The keys the server asks for are there in every language that is there.
#[test]
fn every_language_has_the_words() {
    for lang in LANGS {
        let path = format!("{}/locales/{lang}.json", env!("CARGO_MANIFEST_DIR"));
        if !std::path::Path::new(&path).exists() {
            continue;
        }
        let app = App::test(This, env!("CARGO_MANIFEST_DIR"), lang);
        let id = sample(&app);
        let f = view(&app, id);
        assert!(!f["name"].as_str().unwrap().starts_with("sample."), "{lang}");
        for step in 1..=4 {
            let sheet = call(&app, "sheet", json!({ "id": id, "step": step }));
            assert!(!["item.", "text.", "sheet.", "sample.", "basis."].iter().any(|k| sheet["text"].as_str().unwrap().contains(k)), "{lang} {}", sheet["text"]);
        }
    }
}
