use super::{Rig, call, person, wrong};
use plugin_kit::serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier};

const LATE: &str = "no answer in 5 s";
const MISSING: &str = "the plugin hr_records is not running";
/// What the app says of a version without the tool, and what such a version would say itself.
const OLD: [&str; 2] = ["forbidden: hr_records does not provide hr_records_own_staff", "method not found: hr_records_own_staff"];

fn people(p: &Value) -> Result<Value, String> {
    assert_eq!((&p["id"], &p["method"]), (&json!("hr_records"), &json!("hr_records_own_staff")));
    assert_eq!(p["args"], json!({}), "it refuses what it does not know");
    Ok(json!({ "text": "5 employees.", "result": { "people": [
        { "id": "1", "name": "a", "dept": "x", "joined": "2024-01-02", "left": null },
        { "id": "2", "name": "b", "joined": "2024-01-02", "left": "2025-12-31" },
        { "id": "3", "name": "c", "joined": "2024-01-02", "left": "2025-12-30" },
        { "id": "4", "name": "d", "joined": "2026-01-01", "left": null },
        { "id": "5", "name": "e", "joined": null, "left": null },
    ] } }))
}

#[test]
fn people_who_worked_on_the_last_day() {
    let r = Rig::new();
    r.app.host.stand_in(|_, p| people(p));
    let v = call(&r.app, "link.staff", json!({ "id": r.id }));
    let of = |k: &str| v["people"].as_array().unwrap().iter().map(|p| p[k].clone()).collect::<Vec<_>>();
    assert_eq!((of("on"), &v["old"]), (vec![json!(true), json!(true), json!(false), json!(false), json!(false)], &json!(false)));
    assert_eq!(of("left")[..3], [Value::Null, json!("2026-01-01"), json!("2025-12-31")]);

    let add = json!({ "id": r.id, "people": ["1", "2"] });
    assert_eq!(call(&r.app, "link.staff.add", add.clone())["added"], 2);
    let b = r.book();
    let l = b.of("staff").next().unwrap();
    assert_eq!((l.origin.as_str(), l.outer.as_deref(), &l.data["group"], &l.data["wage"]), ("plugin", Some("1"), &Value::Null, &Value::Null));
    // A name corrected here does not bring the person in once more.
    r.change("staff", &json!({ "name": "bb" }));
    assert_eq!(call(&r.app, "link.staff.add", add)["skipped"], 2);
    let v = call(&r.app, "link.staff", json!({ "id": r.id }));
    assert_eq!((&v["people"][1]["there"], &v["people"][1]["on"]), (&json!(true), &json!(false)));
    assert_eq!(wrong(&r.app, "link.staff.add", json!({ "id": r.id, "people": ["9"] })), "error.nothing_picked");
}

#[test]
fn typed_in_by_hand_before() {
    let r = Rig::new();
    r.app.host.stand_in(|_, p| people(p));
    r.add("staff", person("a", json!({ "joined": "2024-01-02" })));
    assert_eq!(call(&r.app, "link.staff", json!({ "id": r.id }))["people"][0]["there"], true);
}

#[test]
fn no_people() {
    let r = Rig::new();
    let ask = || call(&r.app, "link.staff", json!({ "id": r.id }));
    r.app.host.stand_in(|_, _| Err(LATE.into()));
    assert_eq!(ask(), json!({ "none": true }));
    r.app.host.stand_in(|_, p| people(p));
    let at = ask()["at"].clone();
    for bad in [Err(LATE.to_string()), Ok(json!({ "x": 1 })), Ok(json!({ "people": [] }))] {
        r.app.host.stand_in(move |_, _| bad.clone());
        let v = ask();
        assert_eq!((&v["old"], &v["at"], v["people"].as_array().unwrap().len()), (&json!(true), &at, 5));
    }
    r.app.host.stand_in(|_, _| Err(MISSING.into()));
    assert_eq!(ask(), json!({ "none": true }));
    r.app.host.stand_in(|_, _| Err(LATE.into()));
    assert_eq!(ask(), json!({ "none": true }), "a plugin that was removed leaves no names behind");
}

#[test]
fn a_version_without_the_new_tool() {
    let r = Rig::new();
    let ask = |method: &str| call(&r.app, method, json!({ "id": r.id }));
    for old in OLD {
        r.app.host.stand_in(|_, _| Err(MISSING.into()));
        ask("link.staff");
        r.app.host.stand_in(|_, _| Err(old.into()));
        assert_eq!(ask("link.staff"), json!({ "none": true, "update": true }), "nothing was read before");
        assert_eq!(ask("link.sales"), json!({ "none": true, "update": true }));
        r.app.host.stand_in(|_, p| people(p));
        let at = ask("link.staff")["at"].clone();
        r.app.host.stand_in(|_, _| Err(old.into()));
        let v = ask("link.staff");
        assert_eq!((&v["update"], &v["old"], &v["at"], v["people"].as_array().unwrap().len()), (&json!(true), &json!(true), &at, 5), "{old}");
    }
    r.app.host.stand_in(|_, _| Err(LATE.into()));
    let v = ask("link.staff");
    assert_eq!((&v["update"], v["people"].as_array().unwrap().len()), (&json!(false), 5), "slow is not old");
    r.app.host.stand_in(|_, _| Err("the plugin sales_ledger is not running".into()));
    assert_eq!(ask("link.sales"), json!({ "none": true }));
}

fn month(p: &Value) -> Value {
    assert_eq!(p["args"].as_object().map(|a| a.len()), Some(1));
    json!({ "result": { "month": p["args"]["month"], "currency": "KRW", "until": "2025-12-31", "count": 1, "supply": 10 } })
}

#[test]
fn twelve_months_at_once() {
    let r = Rig::new();
    // Nobody gets past the barrier unless all twelve were asked before the first answer.
    let (all, n) = (Arc::new(Barrier::new(12)), Arc::new(AtomicUsize::new(0)));
    let count = n.clone();
    r.app.host.stand_in(move |_, p| {
        assert_eq!((&p["id"], &p["method"]), (&json!("sales_ledger"), &json!("sales_ledger_month_sales")));
        count.fetch_add(1, Ordering::Relaxed);
        all.wait();
        Ok(month(p))
    });
    assert_eq!(call(&r.app, "link.sales", json!({ "id": r.id })), json!({ "sum": 120 }));
    assert_eq!(n.load(Ordering::Relaxed), 12);
}

#[test]
fn no_sales() {
    let r = Rig::new();
    let ask = || call(&r.app, "link.sales", json!({ "id": r.id }));
    let june = |p: &Value| p["args"]["month"] == "2025-06";
    r.app.host.stand_in(move |_, p| if june(p) { Err(LATE.into()) } else { Ok(month(p)) });
    assert_eq!(ask(), json!({ "none": true }));
    for (k, v) in [("currency", json!("USD")), ("supply", Value::Null), ("month", json!("2025-01"))] {
        r.app.host.stand_in(move |_, p| {
            let mut m = month(p);
            if june(p) {
                m["result"][k] = v.clone();
            }
            Ok(m)
        });
        assert_eq!(ask(), json!({ "none": true }), "{k}");
    }
    r.app.host.stand_in(|_, p| {
        let mut m = month(p);
        m["result"]["count"] = json!(0);
        Ok(m)
    });
    assert_eq!(ask(), json!({ "none": true }));
}
