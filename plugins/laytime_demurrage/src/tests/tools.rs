use super::{app, samples};
use plugin_kit::App;
use plugin_kit::serde_json::{Value, json};

fn act(app: &App, tool: &str, args: Value) -> Value {
    app.tool(tool, &args, None, false).unwrap_or_else(|e| panic!("{tool}: {}", e.1))
}

fn refused(app: &App, tool: &str, args: Value) -> String {
    app.tool(tool, &args, None, false).expect_err("must not work").1
}

/// Approves the card and runs the action.
fn approve(app: &App, tool: &str, args: Value) -> (Value, Value) {
    let card = app.card(tool, &args, "ko").unwrap_or_else(|e| panic!("{tool}: {}", e.1));
    let out = app.tool(tool, &args, Some(&card["stamp"]), false).unwrap_or_else(|e| panic!("{tool}: {}", e.1));
    (card, out)
}

#[test]
fn the_declaration_holds() {
    assert_eq!(app().problems(), Vec::<String>::new());
}

#[test]
fn an_assistant_makes_a_whole_calculation() {
    let app = app();
    let made = act(&app, "laytime_save", json!({ "action": "create", "fields": { "vessel": "Sample Star", "voyage": "1", "port/p1/qty": "30000", "port/p1/rate": "8000", "port/p1/dem": "9000", "port/p1/term": { "key": "sat12" }, "port/p1/nor": "2026-12-07 06:00", "port/p1/end": "2026-12-10 20:00" } }));
    let id = made["result"]["id"].clone();
    let r = act(&app, "laytime_records", json!({ "action": "add", "id": id, "port": "p1", "records": [{ "kind": "stop", "from": "2026-12-08 04:00", "to": "2026-12-08 09:00", "why": "Rain" }] }));
    assert!(r["summary"].as_str().unwrap().contains("despatch USD 3,937.50 from the owner to the charterer"), "{r}");
    let record = r["result"]["record_ids"][0].clone();
    act(&app, "laytime_records", json!({ "action": "change", "id": id, "port": "p1", "record": record, "pct": 100 }));
    let read = act(&app, "laytime_read", json!({ "id": id, "paper": true }));
    let k = &read["result"];
    assert_eq!((&k["ports"][0]["records"][0]["why"], &k["ports"][0]["records"][0]["pct"], &k["paper"]["lang"]), (&json!("Rain"), &json!(100), &json!("en")));
    assert_eq!(k["ports"][0]["timetable"][0], json!({ "at": "2026-12-07 18:00", "laytime": "starts" }));
    assert_eq!(k["undo_steps"], 2);
    act(&app, "laytime_undo", json!({ "action": "undo", "id": id }));
    let found = act(&app, "laytime_list", json!({ "q": "sample star" }));
    assert!(found["result"]["rows"][0]["result"].as_str().unwrap().contains("3,937.50"));
    let added = act(&app, "laytime_save", json!({ "action": "add_port", "id": id, "kind": "dis" }))["result"]["added"].clone();
    let v = act(&app, "laytime_save", json!({ "action": "way", "id": id, "way": "reversible" }));
    assert_eq!(v["result"]["pools"][0]["way"], "reversible");
    let (_, v) = approve(&app, "laytime_delete", json!({ "action": "port", "id": id, "port": added }));
    assert_eq!(v["result"]["ports"].as_array().unwrap().len(), 1);
    let hour = act(&app, "laytime_save", json!({ "action": "set", "id": id, "per": "hour", "fields": { "port/p1/rate": "100" } }));
    assert!(hour["summary"].as_str().unwrap().starts_with("Saved."));
    assert_eq!(act(&app, "laytime_read", json!({ "id": id }))["result"]["ports"][0]["rate"], "2400");
}

#[test]
fn settled_results_for_other_plugins() {
    let app = app();
    samples(&app);
    let year = json!({ "from": "2026-01-01", "to": "2026-12-31" });
    assert_eq!(act(&app, "laytime_results", year.clone())["result"]["rows"], json!([]), "samples stay out");
    let make = |end: &str, name: &str| act(&app, "laytime_save", json!({ "action": "create", "fields": { "vessel": name, "port/p1/allowed": 1440, "port/p1/dem": "1000", "port/p1/start": "2026-03-01 00:00", "port/p1/end": end } }))["result"]["id"].clone();
    let id = make("2026-03-04 00:00", "One");
    make("2026-03-02 00:00", "Nothing due");
    act(&app, "laytime_save", json!({ "action": "set", "id": id, "fields": { "agreed_dem": "1500" } }));
    let r = act(&app, "laytime_results", year);
    let row = json!({ "id": id, "vessel": "One", "voyage": "", "party": "", "role": "charterer", "ended_on": "2026-03-04", "kind": "demurrage", "amount": 150_000, "agreed": true, "currency": "USD" });
    assert_eq!((&r["result"]["rows"], &r["result"]["more"]), (&json!([row]), &json!(false)));
    assert!(refused(&app, "laytime_results", json!({ "from": "2026-01-01", "to": "2027-03-01" })).contains("366"));
}

#[test]
fn a_log_goes_in_after_it_was_read() {
    let app = app();
    app.host.stand_in(|_, _| Err("offline".into()));
    let [_, id, _] = samples(&app);
    let read = act(&app, "laytime_import_read", json!({ "id": id, "port": "p1", "text": "8 Dec 2026 0400-0900 Rain\n9 Dec 2026 0100-0300 Crane breakdown" }));
    let v = read["result"]["v"].clone();
    let records: Vec<Value> = read["result"]["ports"][0]["records"].as_array().unwrap().iter().map(|r| json!({ "kind": r["kind"], "from": r["from"], "to": r["to"], "why": r["why"] })).collect();
    assert_eq!(records.len(), 2);
    let parts = json!([{ "port": "p1", "records": records }]);
    assert!(refused(&app, "laytime_import", json!({ "action": "add", "id": id, "v": 0, "parts": parts })).contains("changed since it was read"));
    let (card, _) = approve(&app, "laytime_import", json!({ "action": "replace", "id": id, "v": v, "parts": parts }));
    assert!(card.to_string().contains("체선료") || card.to_string().contains("조출료"), "{card}");
    let k = act(&app, "laytime_read", json!({ "id": id }));
    assert_eq!(k["result"]["ports"][0]["records"].as_array().unwrap().len(), 2);
}

#[test]
fn clause_holidays_terms_and_rows() {
    let app = app();
    let [_, id, _] = samples(&app);
    app.host.stand_in(|_, _| Err("offline".into()));
    assert!(refused(&app, "laytime_clause", json!({ "action": "read", "id": id, "port": "p1", "text": "SHEX" })).contains("The model did not answer"));
    let v = act(&app, "laytime_read", json!({ "id": id }))["result"]["v"].clone();
    act(&app, "laytime_clause", json!({ "action": "apply", "id": id, "port": "p1", "v": v, "text": "SHEX", "fields": [{ "at": "port/p1/term", "value": { "key": "sun" } }] }));
    let r = act(&app, "laytime_holidays", json!({ "action": "set", "id": id, "port": "p1", "days": [{ "date": "2026-12-08", "name": "Day" }, { "date": "2026-12-09", "name": "Other", "on": false }] }));
    assert_eq!(r["result"]["holidays"].as_array().unwrap().len(), 2);
    let r = act(&app, "laytime_holidays", json!({ "action": "set", "id": id, "port": "p1", "days": [{ "date": "2026-12-09", "on": true }], "remove": ["2026-12-08"] }));
    assert_eq!(r["result"]["holidays"], json!([{ "date": "2026-12-09", "name": "Other", "on": true, "from": "hand", "part": false }]));
    act(&app, "laytime_terms", json!({ "action": "save", "name": "Mine", "windows": [[0, 60]], "holidays": true }));
    let term = act(&app, "laytime_term_list", json!({}))["result"]["rows"][0]["id"].clone();
    let (card, _) = approve(&app, "laytime_terms", json!({ "action": "delete", "terms": [term] }));
    assert!(card.to_string().contains("Mine"));
    let rows = act(&app, "laytime_read", json!({ "id": id }))["result"]["ports"][0]["timetable"].clone();
    let row = &rows[1];
    act(&app, "laytime_rows", json!({ "action": "set", "id": id, "port": "p1", "from": row["from"], "to": row["to"], "pct": row["pct"], "new_pct": 30, "why": "Slow" }));
    let now = act(&app, "laytime_read", json!({ "id": id }))["result"]["ports"][0]["timetable"][1].clone();
    assert_eq!((&now["pct"], &now["why"], &now["set_by_hand"]), (&json!(30), &json!("Slow"), &json!(true)));
}

#[test]
fn what_cannot_be_taken_back_asks() {
    let app = app();
    let [a, b, _] = samples(&app);
    let gone = json!({ "action": "calculation", "ids": [a] });
    assert!(app.tool("laytime_delete", &gone, None, false).is_err());
    let card = app.card("laytime_delete", &gone, "ko").unwrap();
    assert!(card.to_string().contains("43,050.00"), "{card}");
    // Changed after the card was shown: nothing is deleted.
    act(&app, "laytime_save", json!({ "action": "set", "id": a, "fields": { "voyage": "x" } }));
    assert!(app.tool("laytime_delete", &gone, Some(&card["stamp"]), false).is_err());
    approve(&app, "laytime_delete", gone);
    let r = act(&app, "laytime_paper", json!({ "action": "make", "id": b }));
    assert!(app.env().data.join(r["files"][0].as_str().unwrap()).is_file());
    act(&app, "laytime_paper", json!({ "action": "set", "settings": { "head": ["Example Shipping"] } }));
    approve(&app, "laytime_paper", json!({ "action": "clear" }));
    assert_eq!(approve(&app, "laytime_sample", json!({ "action": "clear" })).1["result"]["deleted"], 2);
    assert!(refused(&app, "laytime_read", json!({ "id": a })).contains("laytime_list"));
}

#[test]
fn the_rate_of_a_port_in_a_pool_is_the_rate_of_the_pool() {
    let app = app();
    let [id, ..] = samples(&app);
    let r = act(&app, "laytime_save", json!({ "action": "set", "id": id, "fields": { "port/p1/dem": "20000" } }));
    assert!(r.to_string().contains("61,500.00"), "{r}");
    let two = refused(&app, "laytime_save", json!({ "action": "set", "id": id, "fields": { "port/p1/dem": "20000", "port/p2/dem": "21000" } }));
    assert!(two.contains("pool"), "{two}");
}
