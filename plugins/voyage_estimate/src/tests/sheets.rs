use super::*;
use crate::clock;

#[test]
fn keeps_out_what_cannot_be() {
    let (app, _, doc) = own();
    for (path, v, why) in [
        ("cargo/c1/qty", json!(-1), "bad.range"),
        ("cargo/c1/qty", json!("many"), "bad.number"),
        ("cargo/c1/address", json!(99), "bad.percent"),
        ("legs/l2/zone_miles", json!(900), "bad.zone_miles"),
        ("vessel/sets/s1/ballast", json!(0), "bad.speed"),
        ("currency", json!("EUR"), "bad.path"),
        ("nothing/here", json!(1), "bad.path"),
        ("legs/l1/type", json!("load"), "bad.first_leg"),
    ] {
        assert_eq!(fails(&app, "doc.set", json!({ "doc": doc, "sets": sets(&[(path, v)]) })), why, "{path}");
    }
    assert_eq!(get(&app, &doc)["undo"], false, "a refused change leaves no step");
}

#[test]
fn one_bad_cell_saves_none() {
    let (app, _, doc) = own();
    fails(&app, "doc.set", json!({ "doc": doc, "sets": sets(&[("hire", json!(1)), ("cargo/c1/qty", json!(-1))]) }));
    near(&get(&app, &doc)["body"]["hire"], 12000.0);
}

#[test]
fn somebody_elses_value_is_not_written_over() {
    let (app, _, doc) = own();
    put(&app, &doc, &[("hire", json!(12500))]);
    let stale = json!({ "doc": doc, "sets": [{ "path": "hire", "old": 12000, "new": 13000 }, { "path": "hold", "new": 1 }] });
    let v = call(&app, "doc.set", stale);
    assert_eq!(v["conflicts"], json!([{ "path": "hire", "now": 12500 }]));
    near(&get(&app, &doc)["body"]["hold"]["v"], 5000.0);
}

#[test]
fn undo_takes_back_only_its_own_side() {
    let (app, id, doc) = own();
    put(&app, &doc, &[("hire", json!(12500)), ("hold", json!(1))]);
    app.tool("voyage_estimate_edit_option", &json!({ "action": "set", "id": id, "sets": [{ "path": "hire", "value": 13000 }] }), None, false).unwrap();
    let v = call(&app, "doc.undo", json!({ "doc": doc }));
    assert_eq!(v["skipped"], 1);
    near(&v["body"]["hire"], 13000.0);
    near(&v["body"]["hold"]["v"], 5000.0);
    assert_eq!((&v["undo"], &v["redo"]), (&json!(false), &json!(true)));
    let v = call(&app, "doc.redo", json!({ "doc": doc }));
    near(&v["body"]["hold"]["v"], 1.0);
}

#[test]
fn rows_come_back_where_they_were() {
    let (app, _, doc) = own();
    let v = call(&app, "doc.add", json!({ "doc": doc, "list": "legs", "after": "l2", "row": { "type": "bunker", "port": "Singapore" } }));
    let before = v["body"]["legs"].clone();
    let id = v["added"].clone();
    assert_eq!(before[2]["id"], id);
    let v = call(&app, "doc.move", json!({ "doc": doc, "list": "legs", "id": id, "to": 3 }));
    assert_eq!(v["body"]["legs"][3]["id"], id);
    call(&app, "doc.remove", json!({ "doc": doc, "list": "legs", "ids": [id] }));
    call(&app, "doc.undo", json!({ "doc": doc }));
    let v = call(&app, "doc.undo", json!({ "doc": doc }));
    assert_eq!(v["body"]["legs"], before);
}

#[test]
fn a_window_can_be_left_without_a_trace() {
    let (app, _, doc) = own();
    let seq = get(&app, &doc)["seq"].clone();
    let was = get(&app, &doc)["body"].clone();
    put(&app, &doc, &[("hire", json!(1))]);
    put(&app, &doc, &[("hold", json!(2))]);
    assert_eq!(call(&app, "doc.reset", json!({ "doc": doc, "seq": seq }))["body"], was);
}

#[test]
fn the_same_values_in_every_option() {
    let s = sample();
    let before = get(&s.app, &s.docs[1])["body"].clone();
    let values = json!({ "hire": 11000, "prices": { "VLSFO": 600 }, "charge": { "gwangyang": 90000 } });
    let dry = call(&s.app, "options.set_all", json!({ "estimate_id": s.estimate, "values": values, "dry": true }));
    assert_eq!(get(&s.app, &s.docs[1])["body"], before);
    let got = call(&s.app, "options.set_all", json!({ "estimate_id": s.estimate, "values": values }));
    assert_eq!(dry["rows"], got["rows"]);
    assert_eq!(got["rows"].as_array().unwrap().len(), 4);
    let v = get(&s.app, &s.docs[1]);
    near(&v["calc"]["profit"], n(&got["rows"][1]["after"]));
    near(&v["body"]["legs"][2]["charge"]["one"]["v"], 90000.0);
    call(&s.app, "options.unset_all", json!({ "batch": got["batch"] }));
    assert_eq!(get(&s.app, &s.docs[1])["body"], before);
}

#[test]
fn options_come_and_go() {
    let (app, id, _) = own();
    let v = call(&app, "options.copy", json!({ "id": id }));
    let copy = v["doc"].as_str().unwrap()[7..].parse::<i64>().unwrap();
    assert_eq!(v["estimate"]["options"][1]["id"], copy);
    let v = call(&app, "options.delete", json!({ "id": copy }));
    assert_eq!(v["deleted"], copy);
    assert_eq!(call(&app, "trash.list", json!({}))["rows"][0]["kind"], "option");
    assert_eq!(call(&app, "options.restore", json!({ "id": copy }))["doc"], format!("option:{copy}"));
    let relet = call(&app, "options.convert", json!({ "id": copy, "kind": "relet" }));
    assert_eq!(relet["kind"], "relet");
    let estimate = relet["estimate"]["id"].clone();
    for o in relet["estimate"]["options"].as_array().unwrap() {
        call(&app, "options.delete", json!({ "id": o["id"] }));
    }
    let list = call(&app, "estimates.list", json!({}));
    let left = list["rows"].as_array().unwrap().iter().find(|r| r["id"] == estimate).unwrap();
    assert_eq!(left["options"].as_array().unwrap().len(), 1, "a blank one takes the place of the last");
}

#[test]
fn deleted_things_leave_after_a_month() {
    let (app, id, _) = own();
    let estimate = call(&app, "options.get", json!({ "id": id }))["estimate"]["id"].clone();
    call(&app, "estimates.delete", json!({ "id": estimate }));
    assert_eq!(fails(&app, "options.get", json!({ "id": id })), "error.gone");
    let age = |days: i64| {
        let c = app.db().unwrap();
        c.execute("UPDATE estimates SET deleted_at = ?1 WHERE deleted_at IS NOT NULL", [plugin_kit::now_ms() - days * 86_400_000]).unwrap();
        crate::server::upkeep(&app).unwrap();
        call(&app, "trash.list", json!({}))["rows"].as_array().unwrap().len()
    };
    assert_eq!(age(29), 1);
    assert_eq!(age(31), 0);
    let kept = plugin_kit::db::count(&app.db().unwrap(), "SELECT count(*) FROM options WHERE estimate_id = ?1", [estimate.as_i64()]).unwrap();
    assert_eq!(kept, 0);
}

#[test]
fn clocks_that_change() {
    let at = |s: &str, tz: &str| clock::read(s, tz).unwrap();
    // Two in the morning does not exist in New York on this day, and half past one is there twice in November.
    let (gap, note) = at("2027-03-14T02:30", "America/New_York");
    assert_eq!((clock::shown(gap, "America/New_York").as_str(), note), ("2027-03-14 03:00", Some("note.time_gap")));
    let (first, note) = at("2027-11-07T01:30", "America/New_York");
    assert_eq!((clock::shown(first, "UTC").as_str(), note), ("2027-11-07 05:30", Some("note.time_twice")));
    assert_eq!(at("2026-12-31T23:30", "Asia/Seoul").0 + 3_600_000, at("2026-12-31T15:30", "UTC").0);
}

#[test]
fn a_voyage_over_new_year_keeps_its_days() {
    let (app, _, doc) = own();
    let days = get(&app, &doc)["calc"]["days"].clone();
    let v = put(&app, &doc, &[("start", json!("2026-12-28T08:00"))]);
    assert_eq!(v["calc"]["days"], days);
    let end = v["calc"]["legs"]["l3"]["sail"].as_i64().unwrap();
    assert!(clock::shown(end, "Asia/Seoul").starts_with("2027-01-20"), "{}", clock::shown(end, "Asia/Seoul"));
}

#[test]
fn filling_leaves_what_was_typed_and_says_what_is_a_guess() {
    let (app, _, doc) = own();
    put(&app, &doc, &[("legs/l3/miles", Value::Null)]);
    let v = call(&app, "doc.fill", json!({ "doc": doc }));
    assert_eq!(v["filled"], 1);
    near(&v["body"]["legs"][1]["miles"], 880.0);
    assert_eq!(v["body"]["legs"][2]["by"], "guess");
}

#[test]
fn guessed_distances_are_near_the_known_ones() {
    let app = app();
    // Rounded published distances between big ports.
    for (a, b, canals, known) in [
        ("Singapore", "Rotterdam", json!(["suez"]), 8300.0),
        ("Busan", "Los Angeles", json!([]), 5250.0),
        ("Santos", "Qingdao", json!([]), 11100.0),
        ("Singapore", "Busan", json!([]), 2500.0),
        ("New York", "Rotterdam", json!([]), 3350.0),
    ] {
        let v = app.tool("voyage_estimate_distances", &json!({ "from": a, "to": b, "canals": canals }), None, false).unwrap();
        let miles = n(&v["result"]["estimates"]["plain"]["miles"]);
        assert!((miles / known - 1.0).abs() < 0.08, "{a} - {b}: {miles} against {known} {v}");
    }
}

#[test]
fn a_ship_changed_on_both_sides() {
    let app = app();
    let id = call(&app, "vessels.save", json!({ "id": null, "values": { "name": "Test Ship", "dwt": 50000 } }))["id"].clone();
    let old = call(&app, "vessels.list", json!({}))["rows"][0].clone();
    call(&app, "vessels.save", json!({ "id": id, "values": { "dwt": 51000 } }));
    let with = |k: &str, v: f64| {
        let mut new = old.clone();
        new[k] = json!(v);
        call(&app, "vessels.save", json!({ "id": id, "values": new, "old": old }))
    };
    assert_eq!(with("dwt", 52000.0)["conflicts"][0]["path"], "dwt");
    assert!(with("gt", 30000.0)["conflicts"].is_null());
    let now = call(&app, "vessels.list", json!({}))["rows"][0].clone();
    near(&now["dwt"], 51000.0);
    near(&now["gt"], 30000.0);
}

#[test]
fn one_change_goes_back_alone() {
    let (app, _, doc) = own();
    let before = get(&app, &doc);
    let gone = call(&app, "doc.remove", json!({ "doc": doc, "list": "cargo", "ids": ["c1"] }));
    put(&app, &doc, &[("hire", json!(13000))]);
    let v = call(&app, "doc.undo", json!({ "doc": doc, "seq": gone["seq"] }));
    assert_eq!((&v["body"]["cargo"], &v["body"]["legs"]), (&before["body"]["cargo"], &before["body"]["legs"]));
    near(&v["body"]["hire"], 13000.0);
    let again = call(&app, "doc.undo", json!({ "doc": doc, "seq": gone["seq"] }));
    assert_eq!(again["body"], v["body"]);
    assert_eq!(call(&app, "doc.undo", json!({ "doc": doc }))["body"], before["body"]);
}

#[test]
fn the_kind_goes_back_with_its_change() {
    let (app, id, doc) = own();
    let to = |kind: &str| call(&app, "options.convert", json!({ "id": id, "kind": kind }));
    let before = get(&app, &doc);
    to("relet");
    let v = call(&app, "doc.undo", json!({ "doc": doc }));
    assert_eq!((&v["kind"], &v["body"]), (&json!("voyage"), &before["body"]));
    near(&v["calc"]["profit"], 139435.65);
    assert_eq!(call(&app, "doc.redo", json!({ "doc": doc }))["kind"], "relet");
    put(&app, &doc, &[("cargo/c1/out/rate", json!(13.9))]);
    to("voyage");
    near(&to("relet")["body"]["cargo"][0]["out"]["rate"], 13.9);
    let v = call(&app, "doc.reset", json!({ "doc": doc, "seq": before["seq"] }));
    assert_eq!((&v["kind"], &v["body"]), (&json!("voyage"), &before["body"]));
}

#[test]
fn the_same_time_twice_is_no_conflict() {
    let (app, _, doc) = own();
    let old = get(&app, &doc)["body"]["start"].clone();
    let set = |new: &str| call(&app, "doc.set", json!({ "doc": doc, "sets": [{ "path": "start", "old": old, "new": new }] }));
    set("2027-01-10T08:00");
    assert!(set("2027-01-10T08:00")["conflicts"].is_null());
    assert!(set("2027-01-11T08:00")["conflicts"].is_array());
}
