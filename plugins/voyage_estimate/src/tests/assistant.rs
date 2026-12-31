use super::*;

fn tool(app: &App, name: &str, a: Value) -> Value {
    app.tool(&format!("voyage_estimate_{name}"), &a, None, false).unwrap_or_else(|e| panic!("{name} {a}: {e:?}"))["result"].take()
}

fn refused(app: &App, name: &str, a: Value) -> String {
    app.tool(&format!("voyage_estimate_{name}"), &a, None, false).unwrap_err().1
}

/// Presses yes on the card.
fn allow(app: &App, name: &str, a: Value) -> Value {
    let name = format!("voyage_estimate_{name}");
    let card = app.card(&name, &a, "ko").unwrap();
    app.tool(&name, &a, Some(&card["stamp"]), false).unwrap()["result"].take()
}

#[test]
fn declares_everything_it_does() {
    assert_eq!(app().problems(), Vec::<String>::new());
}

#[test]
fn makes_an_estimate_from_nothing() {
    let app = app();
    let ship = tool(&app, "edit_vessel", json!({ "action": "add", "values": { "name": "Test Ship", "dwt": 50000, "sets": [{ "name": "Full", "ballast": 13, "laden": 12, "main": { "fuel": "VLSFO", "ballast": 20, "laden": 22, "idle": 2, "work": 4 } }] } }));
    assert!(tool(&app, "vessels", json!({ "id": ship["id"] }))["rows"][0]["sets"][0]["id"].is_string());
    let made = tool(&app, "edit", json!({ "action": "add", "name": "Steel" }));
    let id = made["option_id"].clone();
    tool(&app, "edit_option", json!({ "action": "take_vessel", "id": id, "vessel_id": ship["id"] }));
    tool(&app, "edit_option", json!({ "action": "add_row", "id": id, "list": "cargo", "row": { "name": "Coils", "load": "Busan", "discharge": "Singapore", "qty": 40000, "rate": 20 } }));
    tool(&app, "edit_option", json!({ "action": "set", "id": id, "sets": [{ "path": "start", "value": "2027-01-07T08:00" }, { "path": "hire", "value": 9000 }, { "path": "prices/VLSFO", "value": 500 }] }));
    let filled = tool(&app, "edit_option", json!({ "action": "fill_distance", "id": id }));
    assert!(n(&filled["filled"]) >= 1.0 && filled["undo"].as_str().unwrap().contains("undo"));
    let v = tool(&app, "options", json!({ "id": id }));
    assert!(v["body"]["start"].as_str().unwrap().starts_with("2027-01-07T08:00"));
    assert!(n(&v["calc"]["profit"]) > 0.0 && v["calc"]["profit"] == filled["profit"]);
    let found = tool(&app, "find", json!({ "q": "steel" }));
    assert_eq!((&found["rows"][0]["id"], &found["more"]), (&made["id"], &json!(false)));
}

#[test]
fn every_change_of_an_option_can_be_taken_back() {
    let (app, id, doc) = own();
    let estimate = get(&app, &doc)["estimate"]["id"].clone();
    let was = get(&app, &doc)["body"].clone();
    let act = |a: Value| {
        let mut a = a;
        a["id"] = json!(id);
        tool(&app, "edit_option", a)
    };
    for a in [
        json!({ "action": "set", "sets": [{ "path": "hire", "value": 1, "old": 12000 }] }),
        json!({ "action": "add_row", "list": "other", "row": { "name": "Survey", "amount": 500 } }),
        json!({ "action": "remove_row", "list": "legs", "ids": ["l3"] }),
        json!({ "action": "add_canal", "leg": "l3", "canal": "suez" }),
        json!({ "action": "currency", "currency": "EUR", "how": "keep" }),
    ] {
        act(a.clone());
        assert_ne!(get(&app, &doc)["body"], was, "{a}");
        act(json!({ "action": "undo" }));
        assert!(crate::val::same(&get(&app, &doc)["body"], &was), "{a}");
    }
    act(json!({ "action": "redo" }));
    act(json!({ "action": "undo" }));
    let e = refused(&app, "edit_option", json!({ "action": "set", "id": id, "sets": [{ "path": "hire", "value": 1, "old": 5 }] }));
    assert!(e.contains("hire is now 12000"), "{e}");
    let named = act(json!({ "action": "rename", "name": "Other" }));
    assert!(named["was"].is_string());
    act(json!({ "action": "move", "to": 1 }));
    let batch = tool(&app, "edit_option", json!({ "action": "set_all", "estimate_id": estimate, "values": { "hire": 5 } }))["batch"].clone();
    tool(&app, "edit_option", json!({ "action": "undo_all", "batch": batch }));
    assert!(crate::val::same(&get(&app, &doc)["body"], &was));
    let copy = act(json!({ "action": "copy" }))["doc"].as_str().unwrap()[7..].parse::<i64>().unwrap();
    tool(&app, "edit_option", json!({ "action": "convert", "id": copy, "kind": "relet" }));
    tool(&app, "edit_option", json!({ "action": "delete", "id": copy }));
    tool(&app, "edit_option", json!({ "action": "restore", "id": copy }));
    tool(&app, "edit_option", json!({ "action": "add", "estimate_id": estimate, "kind": "tc" }));
}

#[test]
fn estimates_as_a_whole() {
    let (app, id, doc) = own();
    let estimate = get(&app, &doc)["estimate"]["id"].clone();
    assert_eq!(tool(&app, "edit", json!({ "action": "rename", "id": estimate, "name": "New" }))["was"], "Own");
    tool(&app, "edit", json!({ "action": "main", "id": estimate, "option_id": id }));
    tool(&app, "edit", json!({ "action": "copy", "id": estimate, "name": "Copy" }));
    tool(&app, "edit", json!({ "action": "delete", "id": estimate }));
    let gone = tool(&app, "trash", json!({}));
    assert_eq!((&gone["rows"][0]["id"], &gone["rows"][0]["restore_with"]), (&estimate, &json!("voyage_estimate_edit")));
    tool(&app, "edit", json!({ "action": "restore", "id": estimate }));
    assert!(refused(&app, "options", json!({ "id": 999 })).starts_with("There is nothing with that id"));
}

#[test]
fn lists_stop_at_the_limit() {
    let app = app();
    for i in 0..3 {
        tool(&app, "edit", json!({ "action": "add", "name": format!("E{i}") }));
    }
    let got = tool(&app, "find", json!({ "limit": 2 }));
    assert_eq!((got["rows"].as_array().unwrap().len(), &got["more"]), (2, &json!(true)));
    assert_eq!(tool(&app, "find", json!({ "limit": 2, "offset": 2 }))["rows"].as_array().unwrap().len(), 1);
}

#[test]
fn keeps_a_voyage() {
    let (app, option, _) = own();
    let v = tool(&app, "edit_voyage", json!({ "action": "start", "option_id": option, "no": "2701" }));
    let id = v["voyage_id"].clone();
    let whole = tool(&app, "voyages", json!({ "id": id }));
    let start = whole["body"]["start"].as_str().unwrap().to_string();
    let arrive = whole["calc"]["legs"]["l2"]["arrive"].clone();
    let act = |a: Value| {
        let mut a = a;
        a["id"] = id.clone();
        tool(&app, "edit_voyage", a)
    };
    act(json!({ "action": "record", "leg": "l1", "values": { "sailed": start, "rob_out": { "VLSFO": 600 } } }));
    let v = act(json!({ "action": "record", "leg": "l2", "values": { "arrived": arrive, "charge": { "amount": 52300, "state": "done" } } }));
    assert!(v["left"].as_array().unwrap().iter().all(|l| !(l["leg"] == "l2" && l["what"] == "charge")));
    assert_eq!(tool(&app, "voyages", json!({ "id": id }))["body"]["legs"][1]["record"]["arrived"], arrive);
    act(json!({ "action": "undo" }));
    act(json!({ "action": "redo" }));
    act(json!({ "action": "terms", "sets": [{ "path": "hire", "value": 12500 }] }));
    act(json!({ "action": "split_discharge", "cargo": "c1", "port": "Busan", "qty": 5000 }));
    act(json!({ "action": "reason", "text": "Longer in port." }));
    let stop = json!({ "action": "add", "voyage_id": id, "values": { "where": "port", "leg": "l2", "from": arrive, "to": "2099-01-01T00:00", "pct": 50, "reason": "Crane" } });
    let added = tool(&app, "edit_offhire", stop)["added"].clone();
    assert_eq!(tool(&app, "edit_offhire", json!({ "action": "set", "id": added, "values": { "pct": 40 } }))["was"]["pct"], 50);
    assert_eq!(tool(&app, "offhires", json!({ "voyage_id": id }))["offhires"][0]["from"], arrive);
    tool(&app, "edit_offhire", json!({ "action": "delete", "id": added }));
    tool(&app, "edit_offhire", json!({ "action": "restore", "id": added }));
    let stone = tool(&app, "edit_milestone", json!({ "action": "add", "voyage_id": id, "name": "Loaded" }))["added"].clone();
    tool(&app, "edit_milestone", json!({ "action": "rename", "id": stone, "name": "All in" }));
    near(&tool(&app, "edit_milestone", json!({ "action": "set", "id": stone, "sets": [{ "path": "hire", "value": 1 }] }))["was"][0]["value"], 12500.0);
    assert_eq!(tool(&app, "milestones", json!({ "voyage_id": id }))["rows"].as_array().unwrap().len(), 3);
    tool(&app, "milestones", json!({ "id": stone }));
    tool(&app, "edit_milestone", json!({ "action": "delete", "id": stone }));
    tool(&app, "edit_milestone", json!({ "action": "restore", "id": stone }));
    assert_eq!(tool(&app, "voyages", json!({ "q": "2701" }))["rows"].as_array().unwrap().len(), 1);
}

#[test]
fn deleting_a_voyage_asks_with_what_goes() {
    let s = sample();
    let a = json!({ "action": "delete", "id": s.voyage });
    assert!(refused(&s.app, "edit_voyage", a.clone()).contains("approval"));
    let card = s.app.card("voyage_estimate_edit_voyage", &a, "ko").unwrap();
    let values: Vec<&str> = card["rows"].as_array().unwrap().iter().map(|r| r["value"].as_str().unwrap()).collect();
    assert_eq!(values, ["한빛 스타", "2601", "3", "1", "1"]);
    // Changed after the card: nothing happens.
    put(&s.app, &format!("voyage:{}", s.voyage), &[("hire", json!(1))]);
    assert!(s.app.tool("voyage_estimate_edit_voyage", &a, Some(&card["stamp"]), false).unwrap_err().1.contains("no longer"));
    allow(&s.app, "edit_voyage", a);
    assert_eq!(fails(&s.app, "voyages.get", json!({ "id": s.voyage })), "error.gone");
}

#[test]
fn clearing_asks_too() {
    let s = sample();
    put(&s.app, &s.docs[0], &[("hire", json!(1))]);
    let card = s.app.card("voyage_estimate_sample", &json!({ "action": "clear" }), "ko").unwrap();
    assert_eq!((&card["rows"][0]["value"], &card["rows"][1]["value"]), (&json!("5"), &json!("1")));
    allow(&s.app, "sample", json!({ "action": "clear" }));
    tool(&s.app, "sample", json!({ "action": "load" }));
    let copy = tool(&s.app, "edit", json!({ "action": "add", "name": "Gone" }));
    tool(&s.app, "edit", json!({ "action": "delete", "id": copy["id"] }));
    let card = s.app.card("voyage_estimate_empty_trash", &json!({ "action": "empty" }), "ko").unwrap();
    assert_eq!(card["rows"], json!([{ "label": "견적", "value": "1" }]));
    allow(&s.app, "empty_trash", json!({ "action": "empty" }));
    assert!(tool(&s.app, "trash", json!({}))["rows"].as_array().unwrap().is_empty());
}

#[test]
fn ports_and_distances() {
    let app = app();
    let port = tool(&app, "edit_port", json!({ "action": "add", "values": { "name": "Test Quay", "country": "KR", "lat": 35.05, "lon": 128.9, "tz": "Asia/Seoul" } }))["id"].clone();
    assert_eq!(tool(&app, "edit_port", json!({ "action": "set", "id": port, "values": { "zone": true } }))["was"]["zone"], false);
    assert_eq!(tool(&app, "ports", json!({ "q": "test quay" }))["rows"][0]["zone"], true);
    tool(&app, "edit_port", json!({ "action": "delete", "id": port }));
    tool(&app, "edit_port", json!({ "action": "restore", "id": port }));
    let shown = |app: &App| tool(app, "ports", json!({ "q": "singapore" }))["rows"].as_array().unwrap().len();
    let all = shown(&app);
    tool(&app, "edit_port", json!({ "action": "hide", "name": "Singapore" }));
    assert_eq!(shown(&app), all - 1);
    tool(&app, "edit_port", json!({ "action": "show", "name": "Singapore" }));
    let d = tool(&app, "edit_distance", json!({ "action": "set", "values": { "a": "Test Quay", "b": "Singapore", "miles": 2500 } }))["id"].clone();
    let between = tool(&app, "distances", json!({ "from": "Singapore", "to": "Test Quay" }));
    near(&between["remembered"]["miles"], 2500.0);
    tool(&app, "edit_distance", json!({ "action": "delete", "id": d }));
    tool(&app, "edit_distance", json!({ "action": "restore", "id": d }));
    assert_eq!(tool(&app, "distances", json!({}))["rows"].as_array().unwrap().len(), 1);
    assert!(tool(&app, "ports", json!({ "charges_of": "Singapore" }))["rows"].as_array().unwrap().is_empty());
}

#[test]
fn reads_compares_and_prints() {
    let s = sample();
    let ids: Vec<i64> = s.docs.iter().map(|d| d[7..].parse().unwrap()).collect();
    assert_eq!(tool(&s.app, "compare", json!({ "ids": ids }))["columns"].as_array().unwrap().len(), 4);
    let t = tool(&s.app, "analyze", json!({ "doc": s.docs[0], "what": "target", "total": 100000 }));
    let applied = tool(&s.app, "edit_option", json!({ "action": "set", "id": ids[0], "sets": t["sets"] }));
    assert!((n(&applied["profit"]) - 100000.0).abs() < 10.0, "{applied}");
    let made = tool(&s.app, "export", json!({ "docs": [s.docs[0], s.docs[1]], "lang": "ko" }));
    assert!(std::fs::read(made["path"].as_str().unwrap()).unwrap().starts_with(b"%PDF"));
    let made = tool(&s.app, "export", json!({ "docs": [format!("voyage:{}", s.voyage)], "as": "xlsx" }));
    assert!(std::path::Path::new(made["path"].as_str().unwrap()).exists());
    let read = tool(&s.app, "read_text", json!({ "kind": "charge", "text": "Pilotage USD 12,000\nTowage USD 8,000\nTotal USD 20,000" }));
    assert!(!read["items"].as_array().unwrap().is_empty());
    let set = tool(&s.app, "edit_settings", json!({ "action": "set", "key": "alert", "value": 5000 }));
    assert_eq!((&set["was"], &set["value"]), (&json!(10000), &json!(5000.0)));
    assert_eq!(tool(&s.app, "settings", json!({}))["settings"]["alert"], 5000.0);
}

#[test]
fn other_plugins_get_dates_without_the_sample_or_money() {
    let s = sample();
    let day = |d: i64| crate::clock::day(plugin_kit::now_ms() + d * 86_400_000);
    let ask = |app: &App| app.call("voyage_estimate_dates", &json!({ "from": day(-30), "to": day(60) })).unwrap()["result"].take();
    assert_eq!(ask(&s.app)["dates"], json!([]));
    let made = call(&s.app, "estimates.copy", json!({ "id": s.estimate, "name": "Own" }));
    call(&s.app, "voyages.start", json!({ "option_id": made["option_id"], "no": "2701" }));
    let got = ask(&s.app);
    let rows = got["dates"].as_array().unwrap();
    assert_eq!(rows.len(), 5);
    assert_eq!((&rows[1]["kind"], &rows[1]["port"], &rows[1]["planned"]), (&json!("arrival"), &json!("Taboneo"), &json!(true)));
    let mut keys: Vec<&String> = rows[0].as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["at", "id", "kind", "planned", "port", "tz", "vessel", "voyage"]);
    assert!(rows.windows(2).all(|w| w[0]["at"].as_i64() <= w[1]["at"].as_i64()));
    assert!(refused(&s.app, "dates", json!({ "from": day(0), "to": day(400) })).contains("366"));
}

#[test]
fn a_laytime_result_goes_into_its_port() {
    let (app, option, _) = own();
    let id = call(&app, "voyages.start", json!({ "option_id": option, "no": "2701" }))["voyage"]["id"].clone();
    let seen = crate::clock::day(plugin_kit::now_ms());
    app.host.stand_in(move |method, _| {
        assert_eq!(method, "host.plugins.call");
        Ok(json!({ "summary": "", "result": { "rows": [{ "id": 7, "vessel": "한빛 스타", "voyage": "2701", "party": "A", "role": "charterer", "ended_on": seen, "kind": "demurrage", "amount": 1200000, "currency": "USD", "agreed": true }], "more": false } }))
    });
    let v = tool(&app, "voyages", json!({ "id": id, "laytime": true }));
    let row = v["laytime"]["rows"][0]["id"].clone();
    assert!(!row.is_null(), "{}", v["laytime"]);
    let before = v["calc"]["profit"].clone();
    let after = tool(&app, "edit_voyage", json!({ "action": "take_laytime", "id": id, "row": row, "leg": "l3" }))["profit"].clone();
    near(&json!((n(&after) - n(&before)).abs()), 12000.0);
}
