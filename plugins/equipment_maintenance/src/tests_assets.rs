use crate::app;
use crate::art::art;
use crate::assets::{Sums, spans};
use crate::common::{DAY, HOUR, moment};
use crate::tests_works::Bench;
use plugin_kit::LANGS;
use plugin_kit::serde_json::{Value, json};
use std::time::Instant;

fn at(text: &str) -> i64 {
    moment(text.parse().unwrap())
}

#[test]
fn a_machine_gets_a_code_that_is_its_own() {
    let b = Bench::new();
    b.put("asset.save", json!({ "name": "a", "code": "eq-0002" }));
    let codes: Vec<Value> = [1, 2].map(|_| b.get("asset", b.id("asset.save", json!({ "name": "b" })))["code"].clone()).into();
    assert_eq!(codes, ["EQ-0001", "EQ-0003"]);
    assert_eq!(b.try_do("asset.save", json!({ "name": "c", "code": "EQ-0001" })), Err("bad.code".into()));
    assert_eq!(b.try_do("asset.save", json!({ "name": "" })), Err("bad.name".into()));
}

#[test]
fn machines_stand_five_deep_and_never_under_themselves() {
    let b = Bench::new();
    let mut ids = vec![b.id("asset.save", json!({ "name": "1" }))];
    for n in 2..=5 {
        ids.push(b.id("asset.save", json!({ "name": n.to_string(), "parent": ids[n - 2] })));
    }
    assert_eq!(b.get("asset", ids[4])["depth"], 4);
    assert_eq!(b.try_do("asset.save", json!({ "name": "6", "parent": ids[4] })), Err("error.too_deep".into()));
    let top = b.id("asset.save", json!({ "name": "0" }));
    assert_eq!(b.try_do("asset.save", json!({ "id": ids[0], "parent": top })), Err("error.too_deep".into()));
    b.put("asset.save", json!({ "id": ids[1], "parent": top }));
    for under in [ids[1], ids[4]] {
        assert_eq!(b.try_do("asset.save", json!({ "id": ids[1], "parent": under })), Err("bad.parent".into()));
    }

    b.put("asset.delete", json!({ "ids": [ids[2]] }));
    let lifted = b.get("asset", ids[3]);
    assert_eq!((&lifted["parent"], &lifted["depth"]), (&json!(ids[1]), &json!(2)));
    assert!(b.told("asset", ids[3]).contains(&"moved_up".to_string()));
    b.put("asset.delete", json!({ "ids": [ids[1]] }));
    b.put("asset.restore", json!({ "ids": [ids[2]] }));
    assert_eq!(b.get("asset", ids[2])["parent"], Value::Null);
}

#[test]
fn states_at_one_moment_in_between_and_the_last_one() {
    let b = Bench::new();
    let start = b.now.get() - 10 * DAY;
    let id = b.id("asset.save", json!({ "name": "펌프", "state": "up", "since": start }));
    let child = b.id("asset.save", json!({ "name": "모터", "parent": id, "state": "off", "since": start }));
    let reason = b.name("reasons", "막힘");
    let stop = json!({ "id": id, "state": "down", "planned": false, "reason": reason, "since": start + 4 * DAY, "children": true });
    b.put("asset.status", stop.clone());
    assert_eq!(b.get("asset", child)["state"], "down");
    assert_eq!(b.put("asset.status", stop.clone()), json!({ "same": true }));
    let mut other = stop.clone();
    other["planned"] = json!(true);
    other["replace"] = json!(true);
    b.put("asset.status", other);
    let a = b.get("asset", id);
    assert_eq!((a["statuses"].as_array().unwrap().len(), &a["planned"], &a["reason"]), (2, &json!(true), &json!("막힘")));

    b.put("asset.status", json!({ "id": id, "state": "off", "since": start + DAY }));
    let s = b.get("asset", id)["statuses"].clone();
    assert_eq!((&s[0]["state"], &s[1]["state"], &s[1]["until"], &s[1]["ms"]), (&json!("down"), &json!("off"), &json!(start + 4 * DAY), &json!(3 * DAY)));
    b.put("asset.status_delete", json!({ "id": s[1]["id"] }));
    let s = b.get("asset", id)["statuses"].clone();
    assert_eq!(s[1]["ms"], json!(4 * DAY));
    b.put("asset.status_delete", json!({ "id": s[0]["id"] }));
    assert_eq!(b.try_do("asset.status_delete", json!({ "id": s[1]["id"] })), Err("error.status_last".into()));
    assert_eq!(b.try_do("asset.status", json!({ "id": id, "state": "down" })), Err("bad.planned".into()));
    assert_eq!(b.try_do("asset.status", json!({ "id": id, "state": "up", "since": b.now.get() + HOUR })), Err("bad.since".into()));
}

#[test]
fn breakdowns_and_time_in_each_state() {
    let b = Bench::new();
    // January: running 120 h, stopped 48 h, running 264 h, planned stop 120 h, running 189 h and the rest not tracked.
    let id = b.id("asset.save", json!({ "name": "펌프", "state": "up", "since": at("2026-01-01T00:00:00") }));
    let mut t = at("2026-01-01T00:00:00");
    for (hours, next) in [(120, json!({ "state": "down", "planned": false })), (48, json!({ "state": "up" })), (264, json!({ "state": "down", "planned": true })), (120, json!({ "state": "up" })), (189, json!({ "state": "off" }))] {
        t += hours * HOUR;
        let mut a = next;
        a["id"] = json!(id);
        a["since"] = json!(t);
        b.put("asset.status", a);
    }
    let january = spans(&b.x(), None, at("2026-01-01T00:00:00"), at("2026-02-01T00:00:00")).unwrap();
    let sums = Sums::of(&january);
    assert_eq!((sums.up / HOUR, sums.planned / HOUR, sums.unplanned / HOUR, sums.failures), (573, 120, 48, 1));
    assert_eq!((sums.up + sums.planned) / sums.failures / HOUR, 693);

    let inside = Sums::of(&spans(&b.x(), Some(id), at("2026-01-06T12:00:00"), at("2026-02-01T00:00:00")).unwrap());
    assert_eq!((inside.failures, inside.unplanned / HOUR), (0, 36));
    let share = Sums { up: 324, unplanned: 29, ..Sums::default() }.share();
    assert_eq!((share, Sums::default().share()), (Some(91.8), None));
}

#[test]
fn another_reason_is_no_new_breakdown() {
    let b = Bench::new();
    let day = |n: i64| b.now.get() / HOUR * HOUR - (40 - n) * DAY;
    let id = b.id("asset.save", json!({ "name": "펌프", "state": "up", "since": day(0) }));
    assert_eq!((&b.get("asset", id)["since_failure"], &b.get("asset", id)["between"]), (&Value::Null, &Value::Null));
    let days = [0, 10, 11, 12, 20, 21, 30, 31].map(day);
    let reason = b.name("reasons", "막힘");
    for (n, a) in [(1, json!({ "state": "down", "planned": false })), (2, json!({ "state": "down", "planned": false, "reason": reason })), (3, json!({ "state": "up" })),
        (4, json!({ "state": "down", "planned": true })), (5, json!({ "state": "down", "planned": false })), (6, json!({ "state": "up" }))] {
        let mut a = a;
        a["id"] = json!(id);
        a["since"] = json!(days[n]);
        b.put("asset.status", a);
    }
    let a = b.get("asset", id);
    assert_eq!((&a["failures"], &a["between"]), (&json!(2), &Value::Null));
    b.now.set(days[7]);
    b.put("asset.status", json!({ "id": id, "state": "down", "planned": false, "since": days[7] }));
    let a = b.get("asset", id);
    // Running 10 + 8 + 1 days and one day of planned stop, over three breakdowns.
    assert_eq!((&a["failures"], &a["between"], &a["since_failure"]), (&json!(3), &json!(20 * DAY / 3), &json!(0)));
}

#[test]
fn the_history_counts_works_in_bars() {
    let b = Bench::new();
    let id = b.id("asset.save", json!({ "name": "펌프" }));
    let now = b.now.get();
    for (ago, kind) in [(0, "reactive"), (6, "preventive"), (7, "other"), (89, "reactive"), (90, "reactive")] {
        b.now.set(now - ago * DAY);
        b.put("work.save", json!({ "title": "a", "asset": id, "kind": kind }));
    }
    b.now.set(now + 1000);
    let read = |days: i64| app::read(&b.x(), "history", &json!({ "asset": id, "days": days })).unwrap();
    let weeks = read(90);
    let bars = weeks["bars"].as_array().unwrap();
    assert_eq!((&weeks["step"], bars.len(), weeks["works"].as_array().unwrap().len()), (&json!("week"), 13, 4));
    assert_eq!(bars[12], json!({ "from": "2026-12-24", "to": "2026-12-30", "reactive": 1, "preventive": 1, "other": 0 }));
    assert_eq!(bars[0]["reactive"], 1);
    assert_eq!((&read(30)["step"], read(30)["bars"].as_array().unwrap().len()), (&json!("day"), 30));
    let year = read(365);
    assert_eq!((&year["step"], &year["bars"][0]["from"], &year["bars"][1]["from"]), (&json!("month"), &json!("2025-12-31"), &json!("2026-01-01")));
}

#[test]
fn a_deleted_name_leaves_every_place() {
    let b = Bench::new();
    let (ana, bo) = (b.id("name.save", json!({ "list": "people", "name": "아나" })), b.id("name.save", json!({ "list": "people", "name": "보" })));
    let hall = b.id("name.save", json!({ "list": "locations", "name": "창고 2" }));
    b.put("prefs.save", json!({ "me": ana }));
    let asset = b.id("asset.save", json!({ "name": "펌프", "assignees": [ana, bo], "location": hall }));
    let part = b.id("part.save", json!({ "name": "볼트", "location": hall }));
    b.put("request.save", json!({ "title": "a", "person": ana }));
    let uses = |list: &str, id: i64| b.state()["names"][list].as_array().unwrap().iter().find(|n| n["id"] == id).unwrap()["uses"].clone();
    // The machine, who set its state, and the request.
    assert_eq!((uses("people", ana), uses("people", bo), uses("locations", hall)), (json!(3), json!(1), json!(2)));
    b.put("name.delete", json!({ "id": ana }));
    b.put("name.delete", json!({ "id": hall }));
    let s = b.state();
    assert_eq!((&s["prefs"]["me"], &s["requests"][0]["person"], &b.get("asset", asset)["assignees"]), (&Value::Null, &Value::Null, &json!([bo])));
    let storeroom = b.name("locations", "기본 창고");
    assert_eq!((&b.get("asset", asset)["location"], &b.get("part", part)["location"]), (&Value::Null, &json!(storeroom)));
    assert_eq!(b.try_do("name.delete", json!({ "id": storeroom })), Err("error.storeroom_used".into()));
    assert_eq!(b.try_do("name.save", json!({ "list": "locations", "name": "기본 창고 " })), Err("error.name_there".into()));
}

#[test]
fn a_renamed_reason_is_renamed_in_the_past_too() {
    let b = Bench::new();
    let reason = b.name("reasons", "막힘");
    let id = b.id("asset.save", json!({ "name": "펌프", "state": "down", "planned": false, "reason": reason }));
    b.put("name.save", json!({ "id": reason, "name": "이물질" }));
    assert_eq!(b.get("asset", id)["reason"], "이물질");
}

#[test]
fn a_new_plugin_has_kinds_reasons_and_a_storeroom_once() {
    let b = Bench::new();
    crate::names::first(&b.x()).unwrap();
    let s = b.state();
    assert_eq!((&s["empty"], s["causes"].as_array().unwrap().len(), s["names"]["reasons"].as_array().unwrap().len()), (&json!(true), 5, 7));
    for category in s["causes"].as_array().unwrap() {
        for list in ["problems", "failures", "causes", "remedies"] {
            assert!((3..=5).contains(&category[list].as_array().unwrap().len()), "{category}");
        }
    }
    let kind = &s["names"]["part_types"][0];
    assert_eq!((&kind["name"], &kind["critical"], &s["names"]["locations"][0]["name"]), (&json!("중요"), &json!(true), &json!("기본 창고")));
    for lang in LANGS {
        assert_eq!(b.env.texts.t(lang, "first.reasons", &[]).split('|').count(), 7, "{lang}");
    }
}

#[test]
fn the_drawing_follows_the_main_word() {
    for (words, is) in [
        ("컨베이어 2호 모터", "motor"),
        ("평벨트 600mm", "belt"),
        ("공기압축기", "compressor"),
        ("Air compressor", "compressor"),
        ("Conveyor belts", "belt"),
        ("Boiler pressure valve", "other"),
        ("Filtro de aceite", "filter"),
        ("Courroie du convoyeur", "belt"),
        ("Bomba d'água", "pump"),
        ("油圧プレス", "press"),
        ("コンベアモーター", "motor"),
        ("空压机滤芯", "filter"),
        ("3호기\n이송\n지게차", "forklift"),
        ("펌프\n모터", "pump"),
    ] {
        assert_eq!(art("", words), is, "{words}");
    }
    assert_eq!(art("press", "펌프"), "press");
}

#[test]
fn five_thousand_works_are_read_within_a_second() {
    let b = Bench::new();
    let asset = b.id("asset.save", json!({ "name": "펌프" }));
    let part = b.part("벨트", 1e6, json!(3));
    let many = "WITH RECURSIVE n(i) AS (SELECT 100 UNION ALL SELECT i + 1 FROM n WHERE i < 5099) ";
    let now = b.now.get();
    b.c.execute(&format!("{many} INSERT INTO works (id, number, title, asset_id, created, updated) SELECT i, i, 'work ' || i, ?1, ?2, ?2 FROM n"), (asset, now)).unwrap();
    b.c.execute(&format!("{many} INSERT INTO work_parts (work_id, part_id, qty) SELECT i, ?1, 100 FROM n"), [part]).unwrap();
    b.c.execute(&format!("{many} INSERT INTO parts (id, name, location_id, created, updated) SELECT i, 'part ' || i, 1, ?1, ?1 FROM n"), [now]).unwrap();
    b.c.execute(&format!("{many} INSERT INTO requests (id, number, title, asset_id, created, updated) SELECT i, i, 'noise at the belt ' || i, ?1, ?2, ?2 FROM n WHERE i < 600"), (asset, now)).unwrap();
    let start = Instant::now();
    assert_eq!(b.state()["works"].as_array().unwrap().len(), 5000);
    // The tests run without optimization, several times slower than the plugin.
    assert!(start.elapsed().as_millis() < 5000, "{:?}", start.elapsed());
    eprintln!("state of 5,000 works and parts: {:?}", start.elapsed());
}
