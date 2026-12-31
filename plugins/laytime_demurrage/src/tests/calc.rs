//! Every example of the spec. The numbers come from its reference script.
use crate::begin;
use crate::calc::{self, Kind, Settled};
use crate::doc::{self, Case, port_mut};
use crate::num::{at_text, money};
use plugin_kit::serde_json::{Value, json};

/// Kind, from, to, rate.
type Rec = (&'static str, &'static str, &'static str, i64);

/// A calculation of one port at 12,000 a day, half of it for despatch.
fn one(term: &str, allowed: i64, from: &str, to: &str, records: &[Rec]) -> Value {
    let mut d = doc::new_calc("USD", "A");
    fill(&mut d, "p1", term, allowed, from, to, records);
    d
}

fn fill(d: &mut Value, id: &str, term: &str, allowed: i64, from: &str, to: &str, records: &[Rec]) {
    let p = port_mut(d, id).unwrap();
    p["term"] = doc::term(term).unwrap();
    p["allowed"] = json!(allowed);
    p["dem"] = json!("12000");
    p["start"] = json!(from);
    p["end"] = if to.is_empty() { Value::Null } else { json!(to) };
    p["records"] = records.iter().enumerate().map(|(i, r)| json!({ "id": format!("r{id}{i}"), "kind": r.0, "from": r.1, "to": r.2, "pct": r.3, "why": "", "quote": "", "src": "hand" })).collect();
}

fn run(d: &Value) -> Settled {
    calc::run(&Case::of(d))
}

/// `dem 13750.00`, `des 5781.25` or `even 0.00`.
fn last(d: &Value) -> String {
    let t = run(d).total.sum;
    let kind = match t.kind {
        Some(Kind::Demurrage) => "dem",
        Some(Kind::Despatch) => "des",
        Some(Kind::Even) => "even",
        None => return t.problem.unwrap_or_default().to_string(),
    };
    format!("{kind} {}", money(t.amount.unwrap(), 2))
}

fn with(mut d: Value, key: &str, v: Value) -> Value {
    d[key] = v;
    d
}

fn in_port(mut d: Value, id: &str, key: &str, v: Value) -> Value {
    port_mut(&mut d, id).unwrap()[key] = v;
    d
}

fn dem_at(d: &Value) -> Option<String> {
    run(d).total.sum.dem_at.map(at_text)
}

/// 1d 02:30 as hundredths of a minute.
fn dh(d: i64, h: i64, m: i64) -> i64 {
    (d * 1440 + h * 60 + m) * 100
}

const RAIN_A: &[Rec] = &[("stop", "2021-08-28 07:00", "2021-08-28 18:00", 0), ("stop", "2021-08-29 02:00", "2021-08-29 04:00", 0), ("stop", "2021-08-30 15:00", "2021-08-30 21:00", 0)];

#[test]
fn whole_example_a() {
    let mut d = one("shinc", 0, "2021-08-27 19:30", "2021-09-03 08:00", RAIN_A);
    let p = port_mut(&mut d, "p1").unwrap();
    (p["allowed"], p["qty"], p["rate"], p["start"], p["nor"]) = (Value::Null, json!("55000"), json!("12000"), Value::Null, json!("2021-08-27 07:30"));
    let s = run(&d);
    assert_eq!(s.ports[0].sum.start.map(at_text).as_deref(), Some("2021-08-27 19:30"));
    assert_eq!((s.total.sum.allowed, s.total.sum.used), (Some(660_000), Some(dh(5, 17, 30))));
    assert_eq!(dem_at(&d).as_deref(), Some("2021-09-02 04:30"));
    assert_eq!(last(&d), "dem 13,750.00");
}

#[test]
fn whole_example_b() {
    let mut d = two(
        ("2020-08-17 19:00", "2020-08-21 15:00", &[("stop", "2020-08-18 14:30", "2020-08-18 21:00", 0), ("stop", "2020-08-19 01:30", "2020-08-19 09:45", 0), ("stop", "2020-08-20 18:00", "2020-08-20 21:00", 0)]),
        ("2020-10-14 20:00", "2020-10-16 14:00", &[]),
        "reversible",
    );
    (d["pools"][0]["half"], d["pools"][0]["des"]) = (json!(false), json!("5000"));
    let s = run(&d);
    assert_eq!((s.total.sum.allowed, s.total.sum.used), (Some(dh(6, 0, 0)), Some(dh(4, 20, 15))));
    assert_eq!(last(&d), "des 5,781.25");
}

/// Two ports with three days each.
fn two(a: (&str, &str, &[Rec]), b: (&str, &str, &[Rec]), way: &str) -> Value {
    let mut d = one("shinc", 4320, a.0, a.1, a.2);
    d["ports"].as_array_mut().unwrap().push(doc::new_port("p2", "dis", "B"));
    fill(&mut d, "p2", "shinc", 4320, b.0, b.1, b.2);
    if way != "port" {
        d["pools"] = json!([{ "id": "g1", "name": "", "way": way, "dem": "12000", "des": null, "half": true }]);
        for p in d["ports"].as_array_mut().unwrap() {
            p["pool"] = json!("g1");
        }
    }
    d
}

fn april(way: &str) -> Value {
    two(("2027-04-01 00:00", "2027-04-06 00:00", &[("stop", "2027-04-05 00:00", "2027-04-05 12:00", 0)]), ("2027-04-20 00:00", "2027-04-22 12:00", &[("stop", "2027-04-21 00:00", "2027-04-21 06:00", 0)]), way)
}

#[test]
fn three_ways_to_settle() {
    let by_port = run(&april("port"));
    assert_eq!((by_port.total.dem, by_port.total.des), (2_400_000, 450_000));
    assert_eq!(last(&april("port")), "dem 19,500.00");
    assert_eq!(last(&april("average")), "dem 15,000.00");
    let pooled = run(&april("reversible"));
    assert_eq!((pooled.total.sum.allowed, pooled.total.sum.used), (Some(dh(6, 0, 0)), Some(dh(6, 18, 0))));
    assert_eq!(dem_at(&april("reversible")).as_deref(), Some("2027-04-21 18:00"));
    assert_eq!(last(&april("reversible")), "dem 9,000.00");
    for way in ["average", "reversible"] {
        assert_eq!(last(&with(april(way), "once", json!(false))), "dem 9,000.00", "{way}");
    }
}

#[test]
fn demurrage_goes_on_in_the_next_port_of_a_pool() {
    let mut d = april("reversible");
    port_mut(&mut d, "p1").unwrap()["allowed"] = json!(0);
    let s = run(&d);
    // Three days are over in the first port, so the rain in the second counts.
    assert_eq!(s.ports[1].sum.used, Some(dh(2, 12, 0)));
    assert!(s.ports[1].rows.iter().all(|r| r.late) && s.ports[1].rows.iter().any(|r| r.over));
}

#[test]
fn ports_of_a_pool_must_follow_each_other() {
    let d = in_port(april("reversible"), "p2", "start", json!("2027-04-05 23:00"));
    let s = run(&d);
    assert_eq!((s.ports[0].sum.problem, s.ports[1].sum.problem, s.total.sum.problem), (None, Some("order"), Some("order")));
    assert_eq!(s.total.sum.amount, None);
}

#[test]
fn allowed_time_is_rounded_to_the_minute() {
    let allowed = |qty: &str, rate: &str, minute: &str| {
        let mut d = with(doc::new_calc("USD", "A"), "minute", json!(minute));
        let p = port_mut(&mut d, "p1").unwrap();
        (p["qty"], p["rate"]) = (json!(qty), json!(rate));
        run(&d).ports[0].sum.allowed.map(|a| a / 100)
    };
    assert_eq!([allowed("55000", "12000", "up"), allowed("56730", "20000", "up"), allowed("45000", "7000", "up")], [Some(6600), Some(4085), Some(9258)]);
    // 45,000 / 7,000 is 9,257.14 minutes.
    assert_eq!([allowed("45000", "7000", "half"), allowed("45000", "7000", "down")], [Some(9257), Some(9257)]);
    assert_eq!([allowed("45000", "0", "up"), allowed("0", "7000", "up")], [None, Some(0)]);
}

fn march(allowed: i64) -> Value {
    one("shinc", allowed, "2027-03-01 00:00", "2027-03-05 00:00", &[("stop", "2027-03-03 12:00", "2027-03-04 00:00", 0)])
}

#[test]
fn once_on_demurrage() {
    let off = |d: Value| with(d, "once", json!(false));
    assert_eq!([last(&march(2880)), last(&off(march(2880)))], ["dem 24,000.00", "dem 18,000.00"]);
    // Laytime runs out in the minute the rain begins.
    assert_eq!([last(&march(3600)), last(&off(march(3600)))], ["dem 18,000.00", "dem 12,000.00"]);
    assert_eq!(dem_at(&march(3600)).as_deref(), Some("2027-03-03 12:00"));
    // Used up to the minute, and nothing allowed.
    assert_eq!((last(&off(march(5040))), dem_at(&off(march(5040)))), ("even 0.00".into(), None));
    assert_eq!((last(&off(march(0))), dem_at(&off(march(0)))), ("dem 42,000.00".into(), Some("2027-03-01 00:00".into())));
}

#[test]
fn demurrage_begins_inside_a_partial_rate() {
    let d = one("shinc", 1440, "2027-03-01 12:00", "2027-03-03 12:00", &[("delay", "2027-03-02 00:00", "2027-03-03 00:00", 75)]);
    assert_eq!(dem_at(&d).as_deref(), Some("2027-03-02 16:00"));
    assert_eq!([last(&d), last(&with(d.clone(), "once", json!(false)))], ["dem 10,000.00", "dem 9,000.00"]);
    let rows = &run(&d).ports[0].rows;
    let shown: Vec<_> = rows.iter().map(|r| (at_text(r.from), r.pct, r.late, r.over)).collect();
    assert_eq!(shown[1], ("2027-03-02 00:00".into(), 75, false, false));
    assert_eq!(shown[2], ("2027-03-02 16:00".into(), 100, true, true));
    assert_eq!(rows[2].begins.map(at_text).as_deref(), Some("2027-03-02 16:00"));
}

#[test]
fn left_out_time_over_the_new_year() {
    let d = |uu: &str| {
        let d = one("sat12", 2880, "2026-12-31 18:00", "2027-01-05 06:00", &[("work", "2027-01-02 12:00", "2027-01-02 20:00", 100)]);
        in_port(in_port(d, "p1", "holidays", json!([{ "date": "2027-01-01", "name": "", "on": true, "from": "hand", "part": false }])), "p1", "uu", json!(uu))
    };
    assert_eq!([last(&d("none")), last(&d("half")), last(&d("all"))], ["even 0.00", "dem 2,000.00", "dem 4,000.00"]);
    assert_eq!(run(&d("none")).ports[0].sum.warn, ["term_uncounted_worked"]);
    // A holiday on a weekend is left out once.
    let twice = in_port(d("none"), "p1", "holidays", json!([{ "date": "2027-01-01", "name": "", "on": true }, { "date": "2027-01-03", "name": "", "on": true }]));
    assert_eq!(run(&twice).total.sum.used, run(&d("none")).total.sum.used);
}

#[test]
fn leap_day_overlap_and_partial_rate() {
    assert_eq!(run(&one("shinc", 1440, "2028-02-28 12:00", "2028-03-01 12:00", &[])).total.sum.used, Some(dh(2, 0, 0)));
    let d = one("shinc", 1440, "2027-03-01 00:00", "2027-03-02 00:00", &[("delay", "2027-03-01 06:00", "2027-03-01 12:00", 50), ("stop", "2027-03-01 10:00", "2027-03-01 14:00", 0)]);
    let s = run(&d);
    assert_eq!(s.total.sum.used, Some(dh(0, 18, 0)));
    let o = &s.ports[0].overlaps;
    assert_eq!((o.len(), at_text(o[0].from), at_text(o[0].to), o[0].pct), (1, "2027-03-01 10:00".into(), "2027-03-01 12:00".into(), 0));
    let part = one("shinc", 1440, "2027-03-01 21:00", "2027-03-02 00:00", &[("delay", "2027-03-01 21:00", "2027-03-02 00:00", 75)]);
    assert_eq!(run(&part).total.sum.used, Some(dh(0, 2, 15)));
}

#[test]
fn money_half_up() {
    let over = |days: i64, h: i64, m: i64| one("shinc", 0, "2027-03-01 00:00", &at_text(crate::num::at("2027-03-01 00:00").unwrap() + days * 1440 + h * 60 + m), &[]);
    assert_eq!(last(&over(1, 3, 30)), "dem 13,750.00");
    assert_eq!(last(&in_port(over(1, 3, 45), "p1", "dem", json!("5000"))), "dem 5,781.25");
    // A minute at 7.20 a day is half a cent.
    assert_eq!(last(&in_port(over(0, 0, 1), "p1", "dem", json!("7.2"))), "dem 0.01");
    assert_eq!(last(&in_port(over(1, 0, 0), "p1", "dem", Value::Null)), "price");
    assert_eq!(last(&in_port(over(1, 0, 0), "p1", "dem", json!("0"))), "dem 0.00");
}

#[test]
fn rates_in_steps() {
    let tiers = json!([{ "days": "5", "dem": "1000", "des": "500" }, { "days": "10", "dem": "2000", "des": "1000" }, { "days": null, "dem": "3000", "des": "1500" }]);
    let over = |to: &str| with(one("shinc", 0, "2027-03-01 00:00", to, &[]), "tiers", tiers.clone());
    assert_eq!(["2027-03-08 00:00", "2027-03-18 00:00", "2027-03-06 12:00", "2027-03-06 00:00"].map(|to| last(&over(to))), ["dem 9,000.00", "dem 31,000.00", "dem 6,000.00", "dem 5,000.00"]);
    let saved = with(one("shinc", 7 * 1440, "2027-03-01 00:00", "2027-03-01 00:00", &[]), "tiers", tiers.clone());
    assert_eq!(last(&saved), "des 4,500.00");
    // A pool goes through the steps once, with the sum.
    let mut pool = with(april("average"), "tiers", tiers);
    port_mut(&mut pool, "p1").unwrap()["allowed"] = json!(0);
    assert_eq!(last(&pool), "dem 4,250.00");
}

#[test]
fn used_time_rounded_to_the_hour() {
    let d = |round: &str, allowed: i64| with(one("shinc", allowed, "2021-08-27 19:30", "2021-09-03 08:00", RAIN_A), "round", json!(round));
    assert_eq!(["none", "up", "down"].map(|r| run(&d(r, 6600)).total.sum.used.unwrap()), [dh(5, 17, 30), dh(5, 18, 0), dh(5, 17, 0)]);
    assert_eq!(dem_at(&d("up", 6600)), dem_at(&d("none", 6600)));
    // 5d 17:10 allowed and 5d 17:00 used after rounding: no demurrage any more.
    assert_eq!((dem_at(&d("down", 5 * 1440 + 1030)), run(&d("down", 5 * 1440 + 1030)).ports[0].rows.iter().any(|r| r.late)), (None, false));
}

#[test]
fn cap_and_agreed_amount() {
    let capped = with(april("port"), "cap", json!("15000"));
    assert_eq!((last(&capped), run(&capped).total.uncapped), ("dem 15,000.00".into(), Some(1_950_000)));
    let saved = with(one("shinc", 1440, "2027-03-01 00:00", "2027-03-01 12:00", &[]), "cap", json!("100"));
    assert_eq!((last(&saved), run(&saved).total.uncapped), ("des 3,000.00".into(), None));
    let gap = |key: &str, v: &str| run(&with(april("port"), key, json!(v))).total.gap;
    assert_eq!([gap("agreed_dem", "19000"), gap("agreed_dem", "0"), gap("agreed_des", "500")], [Some(-50_000), Some(-1_950_000), Some(-2_000_000)]);
    assert_eq!(run(&april("port")).total.gap, None);
}

#[test]
fn starts() {
    let start = |begin: &str, term: &str, nor: &str| {
        let d = in_port(in_port(in_port(doc::new_calc("USD", "A"), "p1", "begin", json!(begin)), "p1", "term", doc::term(term).unwrap()), "p1", "nor", json!(nor));
        let d = in_port(d, "p1", "holidays", json!([{ "date": "2027-01-01", "name": "", "on": true }]));
        begin::auto(&Case::of(&d).ports[0]).map(|(t, by)| format!("{} {by}", at_text(t)))
    };
    let is = |a: Option<String>, b: &str| assert_eq!(a.as_deref(), Some(format!("{b} rule").as_str()));
    is(start("12h", "shinc", "2026-12-31 18:00"), "2027-01-01 06:00");
    is(start("nor", "shinc", "2026-12-31 18:00"), "2026-12-31 18:00");
    is(start("6h", "shinc", "2026-12-31 18:00"), "2027-01-01 00:00");
    is(start("24h", "shinc", "2026-12-31 18:00"), "2027-01-01 18:00");
    is(start("cal7", "sun", "2026-12-31 10:00"), "2027-01-01 07:00");
    is(start("cal8", "sun", "2026-12-31 10:00"), "2027-01-01 08:00");
    is(start("work8", "sun", "2026-12-31 10:00"), "2027-01-02 08:00");
    is(start("work8", "satsun", "2026-12-31 10:00"), "2027-01-04 08:00");
    is(start("work730", "satsun", "2026-12-31 10:00"), "2027-01-04 07:30");
    is(start("work7", "shinc", "2027-01-02 10:00"), "2027-01-04 07:00");
    is(start("shift7", "sun", "2026-12-30 06:00"), "2026-12-30 07:00");
    is(start("shift8", "sun", "2026-12-31 08:01"), "2027-01-02 08:00");
    is(start("two", "sun", "2026-12-31 10:00"), "2026-12-31 14:00");
    is(start("two", "sun", "2026-12-31 14:00"), "2026-12-31 14:00");
    is(start("two", "sun", "2026-12-31 15:00"), "2027-01-01 08:00");
    is(start("or_work9", "sun", "2026-12-31 10:00"), "2027-01-02 09:00");
    let worked = |begin: &str| {
        let d = one("shinc", 0, "", "", &[("work", "2026-12-30 08:00", "2026-12-30 09:00", 100), ("work", "2026-12-30 13:00", "2026-12-30 20:00", 100)]);
        let d = in_port(in_port(in_port(d, "p1", "start", Value::Null), "p1", "nor", json!("2026-12-30 10:00")), "p1", "begin", json!(begin));
        begin::auto(&Case::of(&d).ports[0]).map(|(t, by)| format!("{} {by}", at_text(t)))
    };
    assert_eq!(worked("or_6h").as_deref(), Some("2026-12-30 13:00 work"));
    assert_eq!(worked("6h").as_deref(), Some("2026-12-30 16:00 rule"));
    assert_eq!(start("12h", "sun", ""), None);
}

#[test]
fn sixty_days_without_work_leave_the_start_open() {
    let days: Vec<Value> = (0..61).map(|n| json!({ "date": crate::num::day_text(crate::num::day_of("2027-01-02").unwrap() + n), "name": "", "on": true })).collect();
    let d = in_port(in_port(in_port(doc::new_calc("USD", "A"), "p1", "begin", json!("work8")), "p1", "nor", json!("2027-01-01 10:00")), "p1", "holidays", json!(days));
    assert_eq!(begin::auto(&Case::of(&d).ports[0]), None);
}

fn estimate(rate: &str, actual: &str, est: Value, uu: &str) -> (String, String, String, String) {
    let mut d = one("sun", 0, "", "", &[]);
    let p = port_mut(&mut d, "p1").unwrap();
    (p["allowed"], p["qty"], p["rate"], p["uu"]) = (Value::Null, json!("25000"), json!(rate), json!(uu));
    p["est"] = crate::view::with(p["est"].clone(), est);
    p["est"]["rate"] = json!(actual);
    let e = calc::estimate(&Case::of(&d)).total;
    let t = |f: Option<crate::num::Frac>| f.map(|f| f.text()).unwrap_or_default();
    (t(e.saved), e.amount.map(|a| money(a, 2)).unwrap_or_default(), t(e.idle), t(e.stay))
}

fn is(got: (String, String, String, String), want: [&str; 4]) {
    assert_eq!([got.0, got.1, got.2, got.3], want);
}

#[test]
fn estimates() {
    let three = json!({ "holidays": "3", "worked": "1", "uncounted": "0.5", "margin": "0.5" });
    is(estimate("5000", "5000", three.clone(), "none"), ["1.500000", "9,000.00", "2.500000", "7.500000"]);
    is(estimate("5000", "5000", three.clone(), "all"), ["0.500000", "3,000.00", "2.500000", "7.500000"]);
    is(estimate("5000", "5000", three.clone(), "half"), ["1.000000", "6,000.00", "2.500000", "7.500000"]);
    is(estimate("5000", "4000", json!({}), "none"), ["-1.250000", "15,000.00", "0.000000", "6.250000"]);
    is(estimate("5000", "5000", json!({ "by": "const", "const": "2.625", "uncounted": "0.5", "margin": "0.5" }), "none"), ["0.500000", "3,000.00", "2.375000", "7.375000"]);
    is(estimate("5000", "0", three.clone(), "none"), ["", "", "", ""]);
    is(estimate("0", "5000", three, "none"), ["", "", "", ""]);
}

#[test]
fn a_running_port() {
    let mut d = one("sun", 6720, "2026-12-28 20:00", "", &[("stop", "2026-12-30 03:00", "2026-12-30 11:00", 0)]);
    port_mut(&mut d, "p1").unwrap()["holidays"] = json!([{ "date": "2027-01-01", "name": "", "on": true }]);
    let t = run(&d).total.sum;
    assert_eq!((t.used, t.amount, t.problem, t.running), (Some(dh(1, 7, 0)), None, Some("running"), true));
    assert_eq!((t.upto.map(at_text).as_deref(), t.forecast.map(at_text).as_deref()), (Some("2026-12-30 11:00"), Some("2027-01-04 20:00")));
    let none = in_port(d, "p1", "records", json!([]));
    assert_eq!((run(&none).total.sum.used, run(&none).total.sum.upto), (Some(0), None));
    let far = in_port(none, "p1", "allowed", json!(400 * 1440));
    assert_eq!(run(&far).total.sum.forecast, None);
}

#[test]
fn a_pool_forecasts_only_its_open_port() {
    let d = in_port(april("reversible"), "p2", "end", Value::Null);
    let s = run(&d);
    assert_eq!((s.ports[0].sum.forecast, s.ports[1].sum.forecast.map(at_text).as_deref()), (None, Some("2027-04-21 18:00")));
    assert_eq!((s.total.sum.amount, s.total.sum.problem), (None, Some("running")));
    let both = in_port(d, "p1", "end", Value::Null);
    assert_eq!(run(&both).ports[1].sum.forecast, None);
}

#[test]
fn edges() {
    let empty = one("shinc", 1440, "2027-03-01 00:00", "2027-03-01 00:00", &[("stop", "2027-02-01 00:00", "2027-02-02 00:00", 0), ("stop", "2027-03-01 00:00", "2027-03-01 00:00", 0)]);
    let s = run(&empty);
    assert_eq!((s.total.sum.used, s.ports[0].out), (Some(0), 2));
    assert_eq!(last(&in_port(empty.clone(), "p1", "end", json!("2027-02-28 00:00"))), "end_before");
    assert_eq!(last(&in_port(empty.clone(), "p1", "end", json!("2028-04-04 00:01"))), "days");
    assert_eq!(last(&in_port(empty.clone(), "p1", "start", Value::Null)), "start");
    assert_eq!(last(&in_port(empty, "p1", "allowed", Value::Null)), "rate");
}

/// What the timetable counts and what the list of deductions takes off are the same sum, minute by minute.
#[test]
fn cuts_are_the_other_half_of_the_rows() {
    let mut d = one(
        "sat12_mon8",
        3000,
        "2026-12-30 13:00",
        "2027-01-12 09:30",
        &[
            ("stop", "2026-12-31 07:00", "2027-01-01 03:00", 0),
            ("delay", "2027-01-02 08:00", "2027-01-02 15:00", 40),
            ("work", "2027-01-02 10:00", "2027-01-03 05:00", 100),
            ("delay", "2027-01-02 11:00", "2027-01-04 10:00", 75),
            ("stop", "2027-01-20 00:00", "2027-01-21 00:00", 0),
        ],
    );
    let p = port_mut(&mut d, "p1").unwrap();
    (p["uu"], p["holidays"]) = (json!("half"), json!([{ "date": "2027-01-01", "name": "x", "on": true }]));
    p["rows"] = json!([{ "id": "w9", "from": "2027-01-06 03:00", "to": "2027-01-06 09:00", "pct": 20, "why": "x" }]);
    for once in [true, false] {
        d["once"] = json!(once);
        let case = Case::of(&d);
        let s = &calc::run(&case).ports[0];
        let stay: i64 = s.rows.iter().map(|r| (r.to - r.from) * 100).sum();
        assert_eq!(stay - s.cuts.iter().map(|c| c.cut).sum::<i64>(), s.sum.used.unwrap(), "{once}");
        assert_eq!(s.sum.used, Some(by_minute(&case)), "{once}");
        assert!(s.rows.windows(2).all(|w| w[0].to == w[1].from) && s.rows.iter().all(|r| r.from < r.to && r.from.div_euclid(1440) == (r.to - 1).div_euclid(1440)));
    }
}

/// The same rules the slow way, as in the reference script.
fn by_minute(case: &Case) -> i64 {
    let p = &case.ports[0];
    let (mut used, mut late) = (0, false);
    for t in p.start.unwrap()..p.end.unwrap() {
        let on: Vec<_> = p.records.iter().filter(|r| r.from <= t && t < r.to).collect();
        let week = crate::num::weekday(t.div_euclid(1440)) * 1440 + t.rem_euclid(1440);
        let out = p.holidays.contains_key(&t.div_euclid(1440)) || p.windows.iter().any(|(a, b)| if a > b { week >= *a || week < *b } else { (*a..*b).contains(&week) });
        let term = if !out { 100 } else if on.iter().any(|r| r.kind == "work") { p.uu } else { 0 };
        let own = p.own.iter().find(|o| o.from <= t && t < o.to).and_then(|o| o.pct);
        used += own.unwrap_or(if late { 100 } else { on.iter().map(|r| r.pct).min().unwrap_or(100).min(term) });
        late |= case.once && used >= p.hand.unwrap() * 100;
    }
    used
}

#[test]
fn the_longest_stay_is_quick() {
    let mut d = one("sat12", 1440 * 10, "2026-01-01 00:00", "2027-02-04 00:00", &[]);
    let from = crate::num::at("2026-01-01 03:00").unwrap();
    let records: Vec<Value> = (0..500).map(|i| json!({ "id": format!("r{i}"), "kind": "stop", "from": at_text(from + i * 1100), "to": at_text(from + i * 1100 + 1500), "pct": 0, "why": "" })).collect();
    port_mut(&mut d, "p1").unwrap()["records"] = json!(records);
    let t = std::time::Instant::now();
    let s = run(&d);
    assert!(s.ports[0].rows.len() > 400 && t.elapsed().as_millis() < 400, "{:?}", t.elapsed());
}
