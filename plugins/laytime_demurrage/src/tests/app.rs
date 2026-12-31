use super::{app, call, samples, wrong};
use crate::num::{self, DAY, at, day_of};
use crate::{calc, doc, holidays, sample};
use plugin_kit::serde_json::{Value, json};
use std::time::{Duration, Instant};

fn set(at: &str, old: Value, value: Value) -> Value {
    json!({ "at": at, "old": old, "value": value })
}

#[test]
fn samples_come_to_the_amounts_of_the_plan_and_end_before_today() {
    let app = app();
    let [a, b, c] = samples(&app);
    let one = call(&app, "open", json!({ "id": a }));
    assert_eq!((&one["total"]["kind"], &one["total"]["amount"]), (&json!("demurrage"), &json!(4_305_000)));
    assert_eq!((one["total"]["allowed"].as_i64(), one["total"]["used"].as_i64()), (Some((7 * DAY + 19 * 60 + 12) * 100), Some((10 * DAY + 21 * 60) * 100)));
    assert!(one["total"]["dem_at"].as_str().unwrap().ends_with("07:12"));
    let p = &one["calc"]["ports"][0];
    assert!(["arrived", "nor", "nor_ok", "end"].iter().all(|k| p[*k].is_string()), "{p}");
    assert_eq!(one["ports"]["p1"]["start_by"], "rule");
    let two = call(&app, "open", json!({ "id": b }));
    assert_eq!((&two["total"]["kind"], &two["total"]["amount"]), (&json!("despatch"), &json!(393_750)));
    let three = call(&app, "open", json!({ "id": c }));
    assert_eq!(three["total"]["running"], true);
    assert_eq!(three["total"]["allowed"], json!((4 * DAY + 16 * 60) * 100));
    let today = num::today();
    for v in [&one, &two] {
        for p in v["calc"]["ports"].as_array().unwrap() {
            assert!(p["end"].as_str().and_then(at).unwrap() < today * DAY);
        }
    }
    assert_eq!(call(&app, "sample.load", Value::Null), json!({ "added": false, "ids": [a, b, c] }));
    assert_eq!(call(&app, "list", Value::Null)["sample"], 3);
    assert_eq!(call(&app, "running", Value::Null)["rows"].as_array().unwrap().len(), 1);
    assert_eq!(call(&app, "sample.clear", Value::Null)["n"], 3);
}

#[test]
fn samples_hold_on_every_day_of_a_year() {
    let app = app();
    for day in 0..366 {
        let today = day_of("2026-12-31").unwrap() + day;
        let docs = sample::docs(&app.env(), today);
        let amounts: Vec<Option<i64>> = docs[..2].iter().map(|d| calc::run(&doc::Case::of(d)).total.sum.amount).collect();
        assert_eq!(amounts, [Some(4_305_000), Some(393_750)]);
        let ends: Vec<i64> = docs[..2].iter().flat_map(|d| doc::list(d, "ports")).filter_map(|p| p["end"].as_str().and_then(at)).collect();
        assert!(ends.iter().all(|e| *e < today * DAY) && ends.iter().any(|e| *e >= (today - 7) * DAY));
        assert_eq!(calc::run(&doc::Case::of(&docs[2])).ports[0].sum.start, Some((today - 3) * DAY + 20 * 60));
    }
}

#[test]
fn a_field_changed_elsewhere_is_shown_and_the_others_are_saved() {
    let app = app();
    let id = call(&app, "create", json!({ "set": { "vessel": "One" } }))["calc"]["id"].clone();
    call(&app, "save", json!({ "id": id, "set": [set("vessel", json!("One"), json!("Two"))] }));
    let r = call(&app, "save", json!({ "id": id, "set": [set("vessel", json!("One"), json!("Three")), set("voyage", json!(""), json!("7"))] }));
    assert_eq!(r["conflict"], json!([{ "at": "vessel", "now": "Two", "mine": "Three" }]));
    assert_eq!((&r["view"]["calc"]["vessel"], &r["view"]["calc"]["voyage"]), (&json!("Two"), &json!("7")));
}

#[test]
fn rates_by_the_hour_are_kept_by_the_day_and_half_follows() {
    let app = app();
    let id = call(&app, "create", Value::Null)["calc"]["id"].clone();
    let v = call(&app, "save", json!({ "id": id, "set": [{ "at": "port/p1/rate", "old": null, "value": "400", "basis": "hour" }, { "at": "port/p1/dem", "old": null, "value": "500", "basis": "hour" }] }));
    let p = &v["calc"]["ports"][0];
    assert_eq!((&p["rate"], &p["dem"], &p["des"]), (&json!("9600"), &json!("12000"), &json!("6000")));
    for (at, value, key) in [("port/p1/rate", "0", "rate"), ("port/p1/dem", "-1", "negative"), ("port/p1/qty", "x", "number"), ("cp_date", "2026-02-30", "date")] {
        assert_eq!(wrong(app.call("save", &json!({ "id": id, "set": [{ "at": at, "value": value }] }))), format!("error.{key}"), "{at}");
    }
}

#[test]
fn one_call_is_one_step_and_fifty_are_kept() {
    let app = app();
    let first = call(&app, "create", Value::Null);
    let id = first["calc"]["id"].clone();
    assert_eq!(first["undo"], 0);
    for n in 0..60 {
        call(&app, "save", json!({ "id": id, "set": [{ "at": "voyage", "value": n.to_string() }] }));
    }
    let mut v = call(&app, "open", json!({ "id": id }));
    assert_eq!(v["undo"], 50);
    for _ in 0..50 {
        v = call(&app, "undo", json!({ "id": id }));
    }
    assert_eq!((&v["calc"]["voyage"], &v["undo"], &v["redo"]), (&json!("9"), &json!(0), &json!(50)));
    assert_eq!(wrong(app.call("undo", &json!({ "id": id }))), "error.nothing_undo");
    assert_eq!(call(&app, "redo", json!({ "id": id }))["calc"]["voyage"], "10");
    assert_eq!(call(&app, "save", json!({ "id": id, "set": [{ "at": "voyage", "value": "x" }] }))["redo"], 0);
}

#[test]
fn rows_are_changed_split_joined_and_put_back() {
    let app = app();
    let [_, id, _] = samples(&app);
    let v = call(&app, "open", json!({ "id": id }));
    let total = v["total"].clone();
    let row = |v: &Value, n: usize| v["ports"]["p1"]["rows"].as_array().unwrap().iter().filter(|r| r["mark"].is_null()).nth(n).cloned().unwrap();
    let key = |r: &Value| json!({ "id": id, "port": "p1", "from": r["from"], "to": r["to"], "pct": r["pct"] });
    let with = |mut a: Value, k: &str, v: Value| {
        a[k] = v;
        a
    };
    let r = row(&v, 0);
    let changed = call(&app, "row.set", with(key(&r), "set", json!({ "pct": 40, "why": "One gang" })));
    let now = row(&changed, 0);
    assert_eq!((&now["pct"], &now["own"], &now["why"]), (&json!(40), &json!(true), &json!("One gang")));
    assert_eq!(wrong(app.call("row.set", &with(key(&r), "set", json!({ "pct": 10 })))), "error.changed");
    let noon = format!("{} 12:00", r["from"].as_str().unwrap().split(' ').next().unwrap());
    assert_eq!(wrong(app.call("row.split", &with(key(&now), "at", json!(noon)))), "error.row_split");
    let at = r["from"].as_str().and_then(num::at).unwrap() + 60;
    let split = call(&app, "row.split", with(key(&now), "at", json!(num::at_text(at))));
    let second = row(&split, 1);
    assert_eq!(second["from"], json!(num::at_text(at)));
    let joined = call(&app, "row.merge", key(&second));
    assert_eq!(row(&joined, 0)["to"], r["to"]);
    assert_eq!(call(&app, "rows.reset", json!({ "id": id }))["total"]["amount"], total["amount"]);
}

#[test]
fn ports_and_pools() {
    let app = app();
    let id = call(&app, "create", Value::Null)["calc"]["id"].clone();
    let v = call(&app, "port.add", json!({ "id": id, "name": "B" }));
    assert_eq!(v["added"], "p2");
    let v = call(&app, "pool.save", json!({ "id": id, "way": "average", "ports": ["p1", "p2"] }));
    let pool = v["added"].clone();
    assert_eq!((&v["calc"]["ports"][1]["pool"], &v["calc"]["pools"][0]["name"]), (&pool, &json!("평균 1")));
    let v = call(&app, "port.delete", json!({ "id": id, "port": "p2" }));
    assert_eq!(v["calc"]["pools"].as_array().unwrap().len(), 1);
    assert_eq!(wrong(app.call("port.delete", &json!({ "id": id, "port": "p1" }))), "error.last_port");
    let v = call(&app, "port.move", json!({ "id": id, "port": "p1", "to": 0, "pool": null }));
    assert_eq!(v["calc"]["pools"], json!([]));
    assert_eq!(wrong(app.call("pool.save", &json!({ "id": id, "way": "average", "ports": [] }))), "error.pool_ports");
    let v = call(&app, "way", json!({ "id": id, "way": "reversible" }));
    assert_eq!(v["calc"]["pools"][0]["way"], "reversible");
    assert_eq!(call(&app, "way", json!({ "id": id, "way": "port" }))["calc"]["pools"], json!([]));
}

#[test]
fn records_have_limits_and_old_values() {
    let app = app();
    let [_, id, _] = samples(&app);
    let v = call(&app, "open", json!({ "id": id }));
    let r = v["calc"]["ports"][0]["records"][0].clone();
    let change = json!({ "id": id, "port": "p1", "record": r["id"], "old": r, "kind": "stop", "from": r["from"], "to": r["to"], "why": "Wind" });
    assert_eq!(call(&app, "record.save", change.clone())["calc"]["ports"][0]["records"][0]["why"], "Wind");
    assert_eq!(wrong(app.call("record.save", &change)), "error.changed");
    let bad = |kind: &str, from: &str, to: &str, pct: i64| wrong(app.call("record.save", &json!({ "id": id, "port": "p1", "kind": kind, "from": from, "to": to, "pct": pct })));
    assert_eq!(bad("stop", "2026-12-02 10:00", "2026-12-02 09:00", 0), "error.end_before");
    assert_eq!(bad("stop", "2026-12-02 10:00", "2026-12-02 11:00", 101), "error.pct");
    assert_eq!(bad("", "2026-12-02 10:00", "2026-12-02 11:00", 0), "error.kind");
    let v = call(&app, "record.save", json!({ "id": id, "port": "p1", "kind": "stop", "from": "2001-01-01 10:00", "to": "2001-01-01 11:00" }));
    assert_eq!(v["ports"]["p1"]["out"], 1);
    assert_eq!(call(&app, "record.clean", json!({ "id": id }))["n"], 1);
    let day = day_of("2026-11-01").unwrap();
    let many: Vec<Value> = (0..501).map(|n| json!({ "kind": "stop", "from": num::at_text(day * DAY + n * 60), "to": num::at_text(day * DAY + n * 60 + 30) })).collect();
    let v = call(&app, "open", json!({ "id": id }));
    let parts = json!([{ "port": "p1", "times": [], "records": many }]);
    assert_eq!(wrong(app.call("import.apply", &json!({ "id": id, "v": v["calc"]["v"], "mode": "add", "parts": parts }))), "error.limit_records");
}

#[test]
fn copies_drop_what_was_agreed_and_deleted_ones_are_gone() {
    let app = app();
    let [a, ..] = samples(&app);
    call(&app, "save", json!({ "id": a, "set": [{ "at": "agreed_dem", "value": "40000" }] }));
    let v = call(&app, "open", json!({ "id": a }));
    assert_eq!((&v["total"]["agreed"], &v["total"]["gap"]), (&json!(4_000_000), &json!(-305_000)));
    let copy = call(&app, "copy", json!({ "id": a }));
    assert!(copy["title"].as_str().unwrap().ends_with("(2)") && copy["calc"]["agreed_dem"].is_null() && copy["calc"]["sample"] == false);
    assert_eq!(call(&app, "delete", json!({ "ids": [a] }))["n"], 1);
    assert_eq!(wrong(app.call("open", &json!({ "id": a }))), "error.gone");
    assert_eq!(wrong(app.call("nothing", &Value::Null)), "method not found: nothing");
}

#[test]
fn own_terms_are_copied_into_the_calculation() {
    let app = app();
    let r = call(&app, "term.save", json!({ "name": "Night", "windows": [[1080, 1440]], "holidays": false }));
    let id = call(&app, "create", Value::Null)["calc"]["id"].clone();
    let v = call(&app, "save", json!({ "id": id, "set": [{ "at": "port/p1/term", "value": { "term": r["term"] } }] }));
    assert_eq!(v["calc"]["ports"][0]["term"], json!({ "key": "own", "name": "Night", "windows": [[1080, 1440]], "holidays": false }));
    assert_eq!(call(&app, "term.delete", json!({ "terms": [r["term"]] }))["rows"], json!([]));
    assert_eq!(wrong(app.call("term.save", &json!({ "name": "x", "windows": [] }))), "error.windows");
    assert_eq!(call(&app, "open", json!({ "id": id }))["calc"]["ports"][0]["term"]["name"], "Night");
}

fn days(year: i64, country: &str) -> Result<Option<Value>, String> {
    match country {
        "KR" => Ok(Some(json!([
            { "date": format!("{year}-11-05"), "localName": "가", "name": "A", "global": true, "types": ["Public"] },
            { "date": format!("{year}-11-06"), "localName": "나", "name": "B", "global": false, "types": ["Public"] },
            { "date": format!("{year}-11-07"), "localName": "다", "name": "C", "global": true, "types": ["Bank"] },
            { "date": format!("{year}-01-01"), "localName": "라", "name": "D", "global": true, "types": ["Public"] },
        ]))),
        "ZZ" => Ok(None),
        _ => Err("offline".into()),
    }
}

#[test]
fn holidays_of_the_stay() {
    let app = app();
    let id = call(&app, "create", json!({ "set": { "port/p1/term": { "key": "sun" }, "port/p1/nor": "2026-11-02 09:00", "port/p1/end": "2026-11-10 09:00" } }))["calc"]["id"].clone();
    let load = |country: &str, get: holidays::Get| holidays::load(&app, &json!({ "id": id, "port": "p1", "country": country }), get);
    assert_eq!(wrong(load("ZZ", days)), "error.country");
    assert_eq!(wrong(load("KOR", days)), "error.country");
    let none = load("DE", days).unwrap();
    assert_eq!((&none["got"], &none["calc"]["ports"][0]["holidays"]), (&json!("none"), &json!([])));
    let v = load("kr", days).unwrap();
    let list = v["calc"]["ports"][0]["holidays"].clone();
    assert_eq!(list, json!([{ "date": "2026-11-05", "name": "가", "on": true, "from": "net", "part": false }, { "date": "2026-11-06", "name": "나", "on": false, "from": "net", "part": true }]));
    assert_eq!((&v["got"], &v["calc"]["ports"][0]["country"]), (&json!("net"), &json!("KR")));
    let mut chosen = list;
    chosen[0]["on"] = json!(false);
    chosen.as_array_mut().unwrap().push(json!({ "date": "2026-11-09", "name": "Own", "on": true, "from": "hand", "part": false }));
    call(&app, "holidays.set", json!({ "id": id, "port": "p1", "days": chosen }));
    // Kept answers are used without the network, and what the person chose stays.
    let v = load("KR", |_, _| Err("offline".into())).unwrap();
    let on: Vec<&Value> = v["calc"]["ports"][0]["holidays"].as_array().unwrap().iter().map(|h| &h["on"]).collect();
    assert_eq!(on, [false, false, true]);
    app.write(|c| Ok(json!(c.execute("UPDATE holidays SET got_at = 1", [])?))).unwrap();
    let v = load("KR", |_, _| Err("offline".into())).unwrap();
    assert_eq!((&v["got"], &v["got_at"]), (&json!("kept"), &json!(1)));
}

#[test]
fn a_full_storage_answers_quickly() {
    let app = app();
    let [a, ..] = samples(&app);
    app.write(|c| {
        c.execute("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 1997) INSERT INTO calcs (doc, v, sample, name, vessel, voyage, party, brief, ended_on, created_at, updated_at) SELECT doc, v, 0, name || i, vessel, voyage, party, brief, ended_on, created_at, updated_at + i FROM calcs, n WHERE id = ?1", [a])?;
        Ok(Value::Null)
    })
    .unwrap();
    assert_eq!(wrong(app.call("create", &Value::Null)), "error.limit_calcs");
    // One second is for a release build on a free computer: this one is neither.
    let quick = |method: &str, args: Value| {
        let start = Instant::now();
        let r = call(&app, method, args);
        assert!(start.elapsed() < Duration::from_secs(4), "{method}: {:?}", start.elapsed());
        r
    };
    assert_eq!(quick("list", json!({ "sort": "amount", "desc": true }))["rows"].as_array().unwrap().len(), 2000);
    quick("list", json!({ "q": "2611", "sort": "name" }));
    quick("open", json!({ "id": a }));
    quick("running", Value::Null);
}

#[test]
fn sorting_puts_what_is_not_known_last() {
    let app = app();
    samples(&app);
    let kinds = |desc: bool| -> Vec<Value> { call(&app, "list", json!({ "sort": "amount", "desc": desc }))["rows"].as_array().unwrap().iter().map(|r| r["kind"].clone()).collect() };
    assert_eq!(kinds(true)[..2], [json!("demurrage"), json!("despatch")]);
    assert_eq!(kinds(false)[..2], [json!("despatch"), json!("demurrage")]);
}
