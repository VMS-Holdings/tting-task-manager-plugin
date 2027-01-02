use crate::alerts::{calm_days, find, learning, usual};
use crate::app;
use crate::common::{DAY, HOUR, READING, moment, plus};
use crate::meters::{Reading, Rule};
use crate::tests_works::{Bench, morning};
use plugin_kit::serde_json::{Value, json};

const USUAL: [f64; 14] = [62.0, 63.0, 61.0, 62.0, 64.0, 62.0, 61.0, 63.0, 62.0, 63.0, 62.0, 61.0, 63.0, 62.0];

fn rule(test: &str, value: f64, times: &str) -> Rule {
    let value = (value * READING as f64).round() as i64;
    Rule { id: 1, meter: 1, test: test.into(), value, times: times.into(), n: 1, m: 1, minutes: 0, base: None, act: "request".into(), priority: "none".into(), only_after: true, active: true, held: false }
}

/// The places at which a rule fires, one reading every half hour.
fn fired(mut r: Rule, values: &[f64]) -> Vec<usize> {
    let rows: Vec<Reading> = values.iter().enumerate().map(|(n, v)| Reading { id: 0, at: n as i64 * HOUR / 2, value: (v * READING as f64).round() as i64, places: 0 }).collect();
    (0..rows.len()).filter(|n| r.fires(&rows[..=*n])).collect()
}

#[test]
fn a_value_on_the_limit_is_not_over_it() {
    assert_eq!(fired(rule("above", 80.0, "each"), &[80.0, 80.1, 80.0001]), [1, 2]);
    assert_eq!(fired(rule("below", 80.0, "each"), &[80.0, 79.9]), [1]);
    assert_eq!(fired(rule("equal", 80.0, "each"), &[80.0, 80.0001, 80.0]), [0, 2]);
}

#[test]
fn fires_once_until_it_comes_back() {
    assert_eq!(fired(rule("above", 80.0, "crossing"), &[79.0, 81.0, 82.0, 79.0, 81.0]), [1, 4]);
    assert_eq!(fired(rule("above", 80.0, "crossing"), &[81.0]), [0]);
}

#[test]
fn counts_how_many_of_the_last() {
    let r = Rule { n: 5, m: 3, ..rule("above", 80.0, "m_of_n") };
    assert_eq!(fired(r.clone(), &[81.0, 81.0, 81.0]), [2]);
    assert_eq!(fired(r.clone(), &[81.0, 70.0, 81.0, 70.0, 81.0, 81.0, 70.0, 70.0, 81.0, 81.0]), [4, 8]);
    assert_eq!(fired(r, &[81.0, 70.0, 70.0, 70.0, 81.0, 81.0]), [0_usize; 0]);
}

#[test]
fn measures_how_long_it_lasts() {
    let r = Rule { minutes: 60, ..rule("above", 80.0, "lasting") };
    assert_eq!(fired(r.clone(), &[81.0, 81.0, 81.0, 81.0, 81.0]), [2]);
    assert_eq!(fired(r.clone(), &[81.0]), [0_usize; 0]);
    assert_eq!(fired(r, &[81.0, 81.0, 80.0, 81.0, 81.0, 81.0]), [5]);
}

#[test]
fn counts_up_in_steps() {
    let from = |base: i64| Rule { base: Some(base * READING), ..rule("every_up", 500.0, "each") };
    assert_eq!(fired(from(1000), &[1480.0, 1510.0, 1990.0, 2000.0]), [1, 3]);
    assert_eq!(fired(from(1000), &[2600.0, 2990.0, 3000.0]), [0, 2]);
    assert_eq!(fired(from(1000), &[10.0, 509.0, 510.0]), [2]);
    assert_eq!(fired(rule("every_up", 500.0, "each"), &[1000.0, 1500.0]), [1]);
    let down = Rule { base: Some(100 * READING), ..rule("every_down", 10.0, "each") };
    assert_eq!(fired(down, &[91.0, 90.0, 65.0, 61.0, 60.0, 200.0, 190.0]), [1, 2, 4, 6]);
}

fn seen(base: &[f64], last: [f64; 5]) -> Vec<&'static str> {
    let all: Vec<f64> = base.iter().copied().chain(last).collect();
    find(&all, 0).map(|f| f.kinds).unwrap_or_default()
}

#[test]
fn finds_what_is_unusual() {
    let (m, s) = usual(&USUAL, 0);
    assert_eq!((m, s), (62.0, 1.4826));
    assert!(seen(&USUAL, [63.0, 62.0, 61.0, 63.0, 62.0]).is_empty());
    assert_eq!(seen(&USUAL, [62.0, 63.0, 62.0, 61.0, 75.0]), ["spike"]);
    assert_eq!(seen(&USUAL, [67.0, 68.0, 67.0, 68.0, 67.0]), ["shift"]);
    assert_eq!(seen(&USUAL, [62.0, 63.0, 64.0, 65.0, 67.0]), ["drift"]);
    assert!(seen(&[0.0; 14], [0.0, 0.0, 0.0, 0.0, 1.0]).is_empty());
    assert_eq!(seen(&[0.0; 14], [0.0, 0.0, 0.0, 0.0, 5.0]), ["spike"]);
    assert_eq!(seen(&USUAL, [56.0, 57.0, 56.0, 57.0, 50.0]), ["shift", "spike"]);
    let all: Vec<f64> = USUAL.iter().copied().chain([57.0, 56.0, 57.0, 56.0, 57.0]).collect();
    assert_eq!(find(&all, 0).map(|f| (f.high, f.since)), Some((false, 14)));
    assert_eq!(find(&[1.0, 2.0], 0), None);
}

#[test]
fn waits_until_it_has_learned() {
    let daily = |n: i64| (0..n).map(|d| morning() + d * DAY).collect::<Vec<_>>();
    assert_eq!(learning(&daily(3)), 12);
    assert_eq!(learning(&daily(15)), 5);
    assert_eq!((learning(&daily(19)), learning(&daily(20))), (1, 0));
}

#[test]
fn counts_calm_days_in_a_row() {
    let on = |d: i64, h: i64, z: f64| (morning() + d * DAY + h * HOUR, z);
    assert_eq!(calm_days(&[on(0, 0, 1.0), on(0, 5, 1.0), on(1, 0, -1.9)]), 2);
    assert_eq!(calm_days(&[on(0, 0, 1.0), on(1, 0, 2.0), on(2, 0, 0.0)]), 1);
}

// ---------- with storage ----------
struct Desk {
    b: Bench,
    asset: i64,
    meter: i64,
}

impl Desk {
    fn new() -> Self {
        let b = Bench::new();
        b.now.set(morning() - 100 * DAY);
        let asset = b.id("asset.save", json!({ "name": "Press" }));
        let meter = b.id("meter.save", json!({ "name": "Heat", "unit": "C", "asset": asset, "every": "day" }));
        Desk { b, asset, meter }
    }

    /// Notes values, one a day, the last one `ago` days before the morning of the tests.
    fn days(&self, values: &[f64], ago: i64) -> Value {
        let mut out = Value::Null;
        for (n, v) in values.iter().enumerate() {
            let day = ago + (values.len() - 1 - n) as i64;
            let at = moment(plus(crate::common::day_of(morning()), -day).and_hms_opt(9, 0, 0).unwrap());
            self.b.now.set(at);
            out = self.b.put("reading.add", json!({ "meter": self.meter, "rows": [{ "at": at, "value": v }] }));
        }
        out
    }

    fn usual(&self, ago: i64) {
        let long: Vec<f64> = USUAL.iter().chain(&USUAL).copied().collect();
        self.days(&long, ago);
    }

    fn alert(&self, id: i64) -> Value {
        self.b.get("alert", id)
    }
}

#[test]
fn follows_an_alert_to_its_end() {
    let d = Desk::new();
    d.usual(20);
    let id = d.days(&[67.0, 68.0, 67.0, 68.0, 67.0], 15)["alert"].as_i64().expect("an alert");
    let a = d.alert(id);
    assert_eq!((&a["kinds"], &a["high"], &a["status"], &a["finds"][0]["m"]), (&json!(["shift"]), &json!(true), &json!("review"), &json!(62.0)));
    assert_eq!((&a["written"], a["observed"].as_str().unwrap().contains("67~68")), (&json!("rules"), true));
    assert_eq!(d.days(&[68.0], 14)["alert"], Value::Null, "the same thing is not told again");

    let work = d.b.id("work.save", json!({ "title": "w", "asset": d.asset, "alert": id }));
    assert_eq!((&d.alert(id)["status"], &d.alert(id)["work"]), (&json!("open"), &json!(work)));
    d.b.put("work.cancel", json!({ "id": work }));
    assert_eq!((&d.alert(id)["status"], &d.alert(id)["work"]), (&json!("needed"), &Value::Null));
    d.b.put("work.set", json!({ "ids": [work], "status": "open" }));
    assert_eq!(d.alert(id)["status"], "open");
    d.days(&[62.0, 61.0, 62.0], 11);
    assert_eq!(d.alert(id)["status"], "open", "it ends only after the work");
    assert!(d.alert(id)["finds"][0]["until"].is_i64());

    d.b.put("work.complete", json!({ "id": work }));
    assert_eq!(d.alert(id)["status"], "checking");
    d.days(&[62.0, 63.0], 9);
    assert_eq!(d.alert(id)["days_ok"], 2);
    d.days(&[68.0], 8);
    assert_eq!(d.alert(id)["days_ok"], 0);
    assert!(d.b.told("alert", id).contains(&"alert_again".to_string()));
    d.days(&[62.0, 63.0, 62.0], 5);
    let a = d.alert(id);
    assert_eq!((&a["status"], &a["days_ok"], a["closed"].is_i64()), (&json!("solved"), &json!(3), true));
    assert_eq!(d.b.state()["alerts"].as_array().unwrap().len(), 1);
}

#[test]
fn asks_for_values_after_a_quiet_week() {
    let d = Desk::new();
    d.usual(20);
    let id = d.days(&[62.0, 62.0, 62.0, 62.0, 75.0], 15)["alert"].as_i64().unwrap();
    let work = d.b.id("work.save", json!({ "title": "w", "alert": id }));
    d.b.put("work.complete", json!({ "id": work }));
    d.b.now.set(d.b.now.get() + 6 * DAY);
    assert_eq!(d.alert(id)["quiet"], false);
    d.b.now.set(d.b.now.get() + DAY);
    assert_eq!(d.alert(id)["quiet"], true);
}

#[test]
fn keeps_one_open_alert_for_a_machine() {
    let d = Desk::new();
    d.usual(20);
    let id = d.days(&[67.0, 68.0, 67.0, 68.0, 67.0], 15)["alert"].as_i64().unwrap();
    let other = d.b.id("meter.save", json!({ "name": "Amps", "unit": "A", "asset": d.asset }));
    let rows: Vec<Value> = (0..30).map(|n| json!({ "at": d.b.now.get() - (30 - n) * DAY, "value": if n > 24 { 9.0 } else { 4.0 } })).collect();
    let out = d.b.put("reading.add", json!({ "meter": other, "rows": rows }));
    assert_eq!((&out["added"], &out["alert"]), (&json!(30), &json!(id)));
    assert_eq!(d.alert(id)["meters"], json!([d.meter, other]));
    d.b.put("meter.delete", json!({ "id": d.meter }));
    assert_eq!(d.alert(id)["meter"], other);
    d.b.put("meter.delete", json!({ "id": other }));
    assert!(d.b.state()["alerts"].as_array().unwrap().is_empty());
}

#[test]
fn stays_silent_after_a_dismissal() {
    let d = Desk::new();
    d.usual(40);
    let id = d.days(&[67.0, 68.0, 67.0, 68.0, 67.0], 35)["alert"].as_i64().unwrap();
    assert_eq!(d.b.try_do("alert.dismiss", json!({ "id": id })), Err("bad.reason".into()));
    d.b.put("alert.dismiss", json!({ "id": id, "reason": "minor" }));
    assert_eq!(d.b.try_do("alert.review", json!({ "id": id, "act": "watch" })), Err("error.alert_closed".into()));
    assert_eq!(d.days(&[68.0, 67.0, 80.0], 32)["alert"], Value::Null);
    d.days(&[62.0, 62.0, 62.0], 29);
    assert!(d.days(&[62.0, 62.0, 80.0], 26)["alert"].is_i64(), "it looks again after 3 usual days");
}

#[test]
fn learns_anew_after_a_known_change() {
    let d = Desk::new();
    d.usual(60);
    let id = d.days(&[67.0, 68.0, 67.0, 68.0, 67.0], 55)["alert"].as_i64().unwrap();
    d.b.put("alert.dismiss", json!({ "id": id, "reason": "known" }));
    let row = d.b.state()["meters"][0].clone();
    assert_eq!(row["learning"], 10);
    d.days(&[67.0; 25], 30);
    assert_eq!(d.b.state()["alerts"].as_array().unwrap().len(), 1);
    d.days(&[60.0; 5], 25);
    assert_eq!(d.b.state()["alerts"].as_array().unwrap().len(), 2, "what was usual before is unusual now");
}

#[test]
fn leaves_out_values_of_a_machine_that_stands() {
    let d = Desk::new();
    d.usual(20);
    let at = d.b.now.get();
    d.b.now.set(at + HOUR);
    d.b.put("asset.status", json!({ "id": d.asset, "state": "down", "planned": true, "since": at + HOUR }));
    assert_eq!(d.days(&[20.0; 6], 14)["alert"], Value::Null);
}

#[test]
fn marks_an_alert_whose_values_were_corrected() {
    let d = Desk::new();
    d.usual(20);
    let id = d.days(&[62.0, 63.0, 62.0, 61.0, 75.0], 15)["alert"].as_i64().unwrap();
    assert_eq!(d.alert(id)["gone"], false);
    let rows = app::read(&d.b.x(), "readings", &json!({ "meter": d.meter, "days": 0 })).unwrap();
    let last = rows["rows"].as_array().unwrap().last().unwrap()["id"].clone();
    d.b.put("reading.save", json!({ "id": last, "value": 62 }));
    assert_eq!((&d.alert(id)["gone"], &d.alert(id)["status"]), (&json!(true), &json!("review")));
}

#[test]
fn makes_a_work_and_no_request_for_one_value() {
    let d = Desk::new();
    let rule = |value: i64, act: &str| d.b.id("rule.save", json!({ "meter": d.meter, "test": "above", "value": value, "act": act, "priority": "high" }));
    let (low, high) = (rule(80, "request"), rule(100, "work"));
    let out = d.days(&[105.0], 40);
    assert_eq!((out["made"].as_array().unwrap().len(), &out["made"][0]["kind"]), (1, &json!("work")));
    let work = d.b.get("work", out["made"][0]["id"].as_i64().unwrap());
    assert_eq!((&work["rule"], &work["asset"], &work["priority"]), (&json!(high), &json!(d.asset), &json!("high")));
    assert!(work["about"].as_str().unwrap().contains("105"));
    let m = d.b.get("meter", d.meter);
    assert_eq!((&m["rules"][0]["id"], &m["rules"][0]["log"][0]["outcome"], &m["rules"][1]["log"][0]["outcome"]), (&json!(low), &json!("joined"), &json!("made")));
    assert_eq!(m["state"], "caught");
    let out = d.days(&[70.0, 105.0], 38);
    assert_eq!(out["made"], json!([]), "the first work is still open");
    assert_eq!(d.b.get("meter", d.meter)["rules"][1]["log"][0]["outcome"], "waiting");
    d.b.put("work.complete", json!({ "id": work["id"] }));
    assert_eq!(d.days(&[70.0, 105.0], 36)["made"].as_array().unwrap().len(), 1);
}

#[test]
fn takes_a_paste_in_the_order_of_time() {
    let d = Desk::new();
    d.b.id("rule.save", json!({ "meter": d.meter, "test": "above", "value": 80, "act": "request", "only_after": false }));
    d.b.now.set(morning());
    let row = |ago: i64, v: i64| json!({ "at": morning() - ago * HOUR, "value": v });
    let out = d.b.put("reading.add", json!({ "meter": d.meter, "rows": [row(1, 81), row(4, 81), row(3, 70), row(3, 71)] }));
    assert_eq!((&out["added"], &out["skipped"], out["made"].as_array().unwrap().len()), (&json!(3), &json!(1), 1));
    let old = d.b.put("reading.add", json!({ "meter": d.meter, "rows": [row(2, 99)] }));
    assert_eq!(old["made"], json!([]));
    assert_eq!(d.b.try_do("reading.add", json!({ "meter": d.meter, "rows": [row(-1, 1)] })), Err("bad.at".into()));
    assert_eq!(d.b.try_do("reading.add", json!({ "meter": d.meter, "rows": [{ "value": "x" }] })), Err("bad.value".into()));
    let m = d.b.get("meter", d.meter);
    assert_eq!((&m["last"]["value"], &m["readings_count"], &m["overdue"]), (&json!(81), &json!(4), &json!(false)));
}

#[test]
fn checks_meters_and_rules() {
    let b = Bench::new();
    let meter = |more: Value| {
        let mut a = json!({ "name": "Heat", "unit": "C" });
        crate::state::add(&mut a, more);
        b.try_do("meter.save", a)
    };
    assert_eq!(meter(json!({ "unit": "" })), Err("bad.unit".into()));
    assert_eq!(meter(json!({ "warn": 80, "alarm": 80 })), Err("bad.alarm".into()));
    assert_eq!(meter(json!({ "warn": 10, "alarm": 20, "side": "low" })), Err("bad.alarm".into()));
    assert_eq!(meter(json!({ "every_n": 0 })), Err("bad.every_n".into()));
    let id = meter(json!({ "warn": 20, "alarm": 10, "side": "low" })).unwrap()["id"].clone();
    assert_eq!(b.state()["meters"][0]["state"], "empty");
    let rule = |more: Value| {
        let mut a = json!({ "meter": id, "test": "above", "value": 1, "act": "work" });
        crate::state::add(&mut a, more);
        b.try_do("rule.save", a)
    };
    assert_eq!(rule(json!({ "test": "every_up", "value": 0 })), Err("bad.value".into()));
    assert_eq!(rule(json!({ "times": "m_of_n", "n": 21, "m": 1 })), Err("bad.n".into()));
    assert_eq!(rule(json!({ "times": "m_of_n", "n": 3, "m": 4 })), Err("bad.m".into()));
    assert_eq!(rule(json!({ "times": "lasting" })), Err("bad.minutes".into()));
    let r = rule(json!({})).unwrap()["id"].clone();
    b.put("rule.save", json!({ "id": r, "active": false }));
    assert_eq!(b.put("reading.add", json!({ "meter": id, "rows": [{ "value": 5 }] }))["made"], json!([]));
}

#[test]
fn learns_from_two_weeks_of_hourly_values_too() {
    let hour = 3_600_000;
    let at = |n: i64| (0..n).map(|i| 1_767_225_600_000 + i * hour).collect::<Vec<_>>();
    assert!(crate::alerts::learning(&at(200)) > 0);
    assert_eq!(crate::alerts::learning(&at(14 * 24 + 6)), 0);
}

#[test]
fn a_meter_outlives_its_machine() {
    let b = Bench::new();
    let asset = b.id("asset.save", json!({ "name": "Pump" }));
    let meter = b.id("meter.save", json!({ "name": "Heat", "unit": "C", "asset": asset }));
    b.id("rule.save", json!({ "meter": meter, "test": "above", "value": 80, "times": "crossing", "act": "request" }));
    let request = b.id("request.save", json!({ "title": "Noise", "asset": asset }));
    b.put("asset.delete", json!({ "ids": [asset] }));
    let made = b.put("reading.add", json!({ "meter": meter, "rows": [{ "at": b.x().now - 1000, "value": 95 }] }))["made"][0].clone();
    assert_eq!(b.get("request", made["id"].as_i64().unwrap())["asset"], Value::Null);
    b.put("meter.save", json!({ "id": meter, "name": "Heat 2", "asset": asset }));
    let work = b.put("request.approve", json!({ "id": request, "work": {} }))["work"].as_i64().unwrap();
    assert_eq!((&b.get("work", work)["asset"], &b.get("request", request)["asset"]), (&Value::Null, &json!(asset)));
}

#[test]
fn a_rule_goes_on_after_its_work_was_deleted() {
    let b = Bench::new();
    let meter = b.id("meter.save", json!({ "name": "Heat", "unit": "C" }));
    b.id("rule.save", json!({ "meter": meter, "test": "above", "value": 80, "times": "crossing", "act": "request" }));
    let add = |ago: i64, value: i64| b.put("reading.add", json!({ "meter": meter, "rows": [{ "at": b.x().now - ago * 1000, "value": value }] }))["made"].clone();
    let request = add(50, 95)[0]["id"].as_i64().unwrap();
    let work = b.put("request.approve", json!({ "id": request, "work": {} }))["work"].clone();
    add(40, 70);
    assert_eq!(add(30, 96), json!([]), "it still stands");
    b.put("work.delete", json!({ "ids": [work] }));
    add(20, 70);
    assert_eq!(add(10, 96).as_array().unwrap().len(), 1);
    b.put("request.decide", json!({ "id": request, "act": "reject", "reason": "gone" }));
}

#[test]
fn what_came_while_a_rule_was_off_is_not_counted() {
    let b = Bench::new();
    let meter = b.id("meter.save", json!({ "name": "Hours", "unit": "h", "kind": "counter" }));
    let add = |ago: i64, value: i64| b.put("reading.add", json!({ "meter": meter, "rows": [{ "at": b.x().now - ago * 1000, "value": value }] }))["made"].clone();
    let rule = json!({ "meter": meter, "test": "every_up", "value": 500, "base": 9000, "act": "work", "active": true });
    let id = b.id("rule.save", rule.clone());
    let whole = |active: bool| { let mut r = rule.clone(); r["id"] = json!(id); r["active"] = json!(active); b.put("rule.save", r) };
    whole(false);
    assert_eq!(add(30, 12_000), json!([]));
    whole(true);
    assert_eq!(add(20, 12_001), json!([]));
    assert_eq!(add(10, 12_500).as_array().unwrap().len(), 1);
}

#[test]
fn a_part_to_order_is_told_once_until_it_is_settled() {
    let b = Bench::new();
    let part = b.id("part.save", json!({ "name": "Belt", "stock": 0, "low": 2 }));
    let told = |days: i64| { let mut x = b.x(); x.now += days * crate::common::DAY; crate::notices::news(&x, true).unwrap().iter().filter(|n| n.0 == "notice.order").count() };
    assert_eq!((told(0), told(1), told(8), told(20)), (1, 0, 0, 0));
    b.put("part.stock", json!({ "id": part, "delta": 5 }));
    assert_eq!(told(21), 0);
    b.put("part.stock", json!({ "id": part, "delta": -5, "note": "used" }));
    assert_eq!(told(22), 1);
}

#[test]
fn a_saved_filter_holds_only_what_the_screen_knows() {
    let b = Bench::new();
    for wrong in [json!({ "asset": null }), json!({ "foo": [1] }), json!({ "status": "open" }), json!([])] {
        assert_eq!(b.try_do("view.save", json!({ "name": "a", "filter": wrong })), Err("bad.filter".into()));
    }
    b.put("view.save", json!({ "name": "a", "filter": { "status": ["open"], "assignee": [0, 3] } }));
}
