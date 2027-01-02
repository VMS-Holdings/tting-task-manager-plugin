use crate::app;
use crate::assets::{Span, Sums};
use crate::common::{DAY, HOUR, moment};
use crate::report::{between_and_repair, by_reason, cut, months};
use crate::tests_works::{Bench, morning};
use plugin_kit::serde_json::{Value, json};

fn span(state: &str, planned: bool, reason: &str, from: i64, hours: i64) -> Span {
    Span { asset: 1, state: state.into(), planned, reason: reason.into(), from: from * HOUR, to: (from + hours) * HOUR, failure: state == "down" && !planned }
}

#[test]
fn tells_the_time_between_breakdowns() {
    let january = [span("up", false, "", 0, 120), span("down", true, "", 120, 120), span("up", false, "", 240, 264), span("down", false, "", 504, 48), span("up", false, "", 552, 189)];
    assert_eq!(between_and_repair(&Sums::of(&january)), (Some(693.0), Some(48.0)));
    assert_eq!(between_and_repair(&Sums::of(&january[..3])), (None, None));
    let part = Sums { up: 324 * HOUR, planned: 20 * HOUR, unplanned: 9 * HOUR, failures: 0 };
    assert_eq!((part.share(), Sums::default().share()), (Some(91.8), None));
}

#[test]
fn adds_up_reasons() {
    let many = |reason: &str, n: usize| vec![span("down", false, reason, 0, 1); n];
    let all: Vec<Span> = [many("b", 3), many("a", 5), many("", 2)].concat();
    assert_eq!(by_reason(&all), [("a".into(), 5, 50.0), ("b".into(), 3, 80.0), (String::new(), 2, 100.0)]);
    let even: Vec<Span> = [many("", 1), many("b", 1), many("a", 1)].concat();
    assert_eq!(by_reason(&even).iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["a", "b", ""]);
    assert!(by_reason(&[]).is_empty());
}

#[test]
fn cuts_months_at_midnight() {
    let day = |s: &str| s.parse().unwrap();
    let m = months(day("2026-11-15"), day("2027-01-02"));
    assert_eq!(m.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), ["2026-11", "2026-12", "2027-01"]);
    assert_eq!((m[0].1, m[1].1, m[2].2), (moment("2026-11-15T00:00:00".parse().unwrap()), m[0].2, moment("2027-01-03T00:00:00".parse().unwrap())));
    let night = [span("down", false, "", 20, 10)];
    let (first, second) = (cut(&night, 0, 24 * HOUR), cut(&night, 24 * HOUR, 48 * HOUR));
    assert_eq!((Sums::of(&first), Sums::of(&second)), (Sums { unplanned: 4 * HOUR, failures: 1, ..Sums::default() }, Sums { unplanned: 6 * HOUR, ..Sums::default() }));
}

#[test]
fn reports_machines_costs_and_reasons() {
    let b = Bench::new();
    let now = morning();
    b.now.set(now - 60 * DAY);
    let asset = b.id("asset.save", json!({ "name": "Press", "criticality": "critical" }));
    let calm = b.id("asset.save", json!({ "name": "Pump" }));
    let part = b.id("part.save", json!({ "name": "Seal", "stock": 5, "price": 1000 }));
    let reason = b.name("reasons", "Jam");
    b.now.set(now);
    for (state, ago) in [("down", 10), ("up", 9)] {
        b.put("asset.status", json!({ "id": asset, "state": state, "planned": false, "reason": reason, "since": now - ago * DAY }));
    }
    let work = b.id("work.save", json!({ "title": "w", "asset": asset, "priority": "high", "parts": [{ "part": part, "qty": 2 }] }));
    b.put("work.time", json!({ "work": work, "kind": "work", "minutes": 25, "rate": 20001 }));
    b.put("work.cost", json!({ "work": work, "kind": "travel", "amount": 777 }));
    let ask = |more: Value| {
        let mut a = json!({ "from": "2026-12-01", "to": "2026-12-31" });
        crate::state::add(&mut a, more);
        app::read(&b.x(), "report", &a).unwrap()
    };
    assert_eq!((&ask(json!({}))["tiles"]["high"], &ask(json!({}))["assets"][0]["cost"]), (&json!(1), &json!(0)));
    b.put("work.complete", json!({ "id": work }));
    let r = ask(json!({}));
    assert_eq!(r["tiles"], json!({ "high": 0, "late": 0, "pending": 0, "done7": 1 }));
    assert_eq!((r["assets"].as_array().unwrap().len(), &r["assets"][0]["cost"], &r["assets"][0]["unplanned"]), (1, &json!(10_334), &json!(24.0)));
    assert_eq!(r["reasons"], json!([{ "reason": "Jam", "failures": 1, "share": 100.0, "assets": [{ "id": asset, "failures": 1 }] }]));
    assert_eq!((&r["months"][0]["repair"], &r["total"]["failures"]), (&json!(24.0), &json!(1)));
    let other = ask(json!({ "asset": calm }));
    assert_eq!((&other["total"]["between"], &other["total"]["share"], &other["reasons"]), (&Value::Null, &json!(100.0), &json!([])));
    assert_eq!(ask(json!({ "asset": [calm], "location": [], "criticality": [] }))["total"]["failures"], 0);
    assert_eq!(ask(json!({ "asset": [calm, asset] }))["total"]["failures"], 1);
    assert_eq!(ask(json!({ "criticality": ["normal", "important"] }))["total"]["failures"], 0);
    assert_eq!(ask(json!({ "criticality": "critical" }))["total"]["failures"], 1);
    assert!(app::read(&b.x(), "report", &json!({ "from": "2026-12-02", "to": "2026-12-01" })).is_err());
}
