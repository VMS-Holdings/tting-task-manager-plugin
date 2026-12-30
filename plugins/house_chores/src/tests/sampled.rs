use super::*;
use crate::db::count;
use crate::time::{plus, read_day};
use std::collections::HashSet;

fn loaded(when: &str) -> Arc<App> {
    let app = App::test("ko");
    at(&app, when);
    call(&app, "sample.load", json!({}));
    app
}

fn n(app: &App, sql: &str) -> i64 {
    count(&app.db().unwrap(), sql, []).unwrap()
}

fn list(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap()
}

/// The first day of a month, a Monday, New Year's Eve, a leap day, and just after midnight, among others.
fn moments() -> Vec<String> {
    let from = read_day("2026-12-24").unwrap();
    let mut all: Vec<String> = (0..14).flat_map(|n| ["00:00", "00:10", "11:00", "19:40", "23:59"].map(|t| format!("{}T{t}", plus(from, n)))).collect();
    all.extend(["2027-07-01T00:10", "2027-07-05T15:00", "2028-02-29T08:00", "2028-03-01T00:01", "2027-10-03T21:30"].map(String::from));
    all
}

#[test]
fn every_day_of_the_family_is_full_whenever_it_is_loaded() {
    for when in moments() {
        let app = loaded(&when);
        let s = state(&app);
        let (today, now) = (read_day(s["today"].as_str().unwrap()).unwrap(), s["now"].as_i64().unwrap());
        assert_eq!(n(&app, &format!("SELECT count(*) FROM records WHERE at > {now}")), 0, "{when}: a record lies ahead");
        assert_eq!((list(&s["members"]).len(), list(&s["rooms"]).len(), &s["waiting"], &s["short"]), (4, 6, &json!(2), &json!(0)), "{when}");
        for m in list(&s["members"]) {
            for ahead in 0..7 {
                let day = call(&app, "day", json!({ "member": m["id"], "day": plus(today, ahead).to_string() }));
                assert!(list(&day["rows"]).len() >= 2, "{when}: {} has {} on day {ahead}", m["name"], list(&day["rows"]).len());
            }
        }

        let day = call(&app, "day", json!({}));
        let task = |r: &Value| list(&s["tasks"]).iter().find(|t| t["id"] == r["task"]).unwrap();
        let rows = list(&day["rows"]);
        let having = |f: &dyn Fn(&Value) -> bool| rows.iter().filter(|r| f(r)).count();
        let pct = day["points"]["pct"].as_i64().unwrap();
        assert!((30..=60).contains(&pct) && (3..=5).contains(&rows.len()), "{when}: {pct}% {}", rows.len());
        assert!((2..=3).contains(&list(&day["did"]).len()), "{when}");
        assert_eq!((having(&|r| r["pinned"] == true), having(&|r| r["remind"].is_string())), (1, 1), "{when}");
        assert_eq!((having(&|r| task(r)["must"] == true), having(&|r| task(r)["rotate"] == true)), (1, 1), "{when}");
        assert!(having(&|r| task(r)["clean"].as_i64().unwrap() <= 25) >= 2, "{when}");

        let points: HashSet<i64> = list(&call(&app, "board", json!({ "span": "all" }))["rows"]).iter().map(|r| r["points"].as_i64().unwrap()).collect();
        assert_eq!(points.len(), 4, "{when}: {points:?}");
        for span in ["week", "month", "year"] {
            assert!(call(&app, "board", json!({ "span": span }))["rows"][0]["points"].as_i64().unwrap() > 0, "{when}: {span}");
        }
    }
}

#[test]
fn the_family_shows_one_of_each_thing() {
    for when in ["2026-12-30T11:00", "2027-07-05T11:00"] {
        let app = loaded(when);
        let s = state(&app);
        let tasks = list(&s["tasks"]);
        let some = |f: &dyn Fn(&Value) -> bool| tasks.iter().filter(|t| f(t)).count();
        assert_eq!(some(&|t| t["rotate"] == true), 1);
        assert_eq!(some(&|t| t["must"] == true), 2);
        assert_eq!(some(&|t| t["days"].is_array()), 2);
        assert_eq!((some(&|t| t["months"].is_array()), some(&|t| t["paused"] == true)), (1, 1));
        assert_eq!((some(&|t| t["type"] == "once"), some(&|t| t["type"] == "demand")), (1, 2));
        assert_eq!(some(&|t| t["memo"] != ""), 2);
        let clean = |low: i64, high: i64| some(&|t| t["clean"].as_i64().is_some_and(|c| (low..=high).contains(&c)));
        assert!(clean(51, 100) > 2 && clean(26, 50) > 0 && clean(0, 25) > 1 && some(&|t| t["late"] == true) > 0);
        assert!((24..=30).contains(&tasks.len()), "{}", tasks.len());
        let records = n(&app, "SELECT count(*) FROM records WHERE NOT waiting");
        assert!((40..=52).contains(&records), "{records}");
        assert!(tasks.iter().all(|t| !t["name"].as_str().unwrap().contains('.')));
        assert_eq!(list(&s["members"]).iter().map(|m| m["photo"].as_str().unwrap()).collect::<Vec<_>>(), ["face:1", "face:2", "face:3", "face:10"]);
        assert_eq!(list(&s["members"]).iter().map(|m| m["role"].as_str().unwrap()).collect::<Vec<_>>(), ["leader", "member", "limited", "limited"]);
    }
}

#[test]
fn loads_only_into_an_empty_house() {
    let app = loaded("2026-12-30T11:00");
    assert_eq!(error(&app, "sample.load", json!({})), "error.not_empty");
    assert_eq!(error(&home().app, "sample.load", json!({})), "error.not_empty");
}

#[test]
fn clears_the_family_and_nothing_else() {
    let app = loaded("2026-12-30T11:00");
    let s = state(&app);
    // Trying it out leaves nothing behind.
    let row = &call(&app, "day", json!({}))["rows"][0];
    call(&app, "done", json!({ "task": row["task"] }));
    call(&app, "sample.clear", json!({}));
    let after = state(&app);
    assert_eq!((&after["me"], &after["sample"], &after["members"], &after["rooms"]), (&Value::Null, &json!(false), &json!([]), &json!([])));
    assert_eq!(n(&app, "SELECT (SELECT count(*) FROM records) + (SELECT count(*) FROM plan) + (SELECT count(*) FROM tasks)"), 0);
    assert_ne!(s["members"], after["members"]);
    call(&app, "sample.load", json!({}));
    assert_eq!(state(&app)["sample"], true);
}

#[test]
fn what_people_added_stays_with_its_room_and_a_leader() {
    let app = loaded("2026-12-30T11:00");
    let s = state(&app);
    let room = s["rooms"][1]["id"].clone();
    let kid = id(&call(&app, "member.add", json!({ "name": "Kid", "limited": true })));
    let own = id(&call(&app, "member.add", json!({ "name": "Own" })));
    let task = json!({ "name": "내 할 일", "type": "repeat", "every": 1, "unit": "day", "members": [s["members"][0]["id"]] });
    let t = id(&call(&app, "task.add", json!({ "room": room, "task": task })));
    call(&app, "done", json!({ "task": t }));
    call(&app, "sample.clear", json!({}));
    let after = state(&app);
    assert_eq!((list(&after["rooms"]).len(), &after["rooms"][0]["id"], &after["rooms"][0]["sample"]), (1, &room, &json!(false)));
    assert_eq!((list(&after["tasks"]).len(), &after["tasks"][0]["id"], &after["tasks"][0]["follow"], &after["tasks"][0]["done_today"]), (1, &json!(t), &json!(true), &json!(true)));
    let role = |n: usize| (after["members"][n]["id"].as_i64().unwrap(), after["members"][n]["role"].as_str().unwrap().to_string());
    assert_eq!((role(0), role(1), &after["me"]), ((kid, "limited".into()), (own, "leader".into()), &json!(own)));
    assert_eq!(after["sample"], false);
}

#[test]
fn a_child_left_alone_leads_without_the_limit() {
    let app = loaded("2026-12-30T11:00");
    call(&app, "member.add", json!({ "name": "Kid", "limited": true }));
    call(&app, "sample.clear", json!({}));
    assert_eq!(state(&app)["members"][0]["role"], "leader");
}
