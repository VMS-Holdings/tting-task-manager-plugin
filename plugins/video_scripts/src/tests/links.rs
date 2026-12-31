use super::*;

/// Puts `answer` in place of the Content calendar.
fn calendar(app: &App, answer: Result<Value, &'static str>) {
    app.host.stand_in(move |method, params| {
        assert_eq!((method, &params["id"], &params["method"]), ("host.plugins.call", &json!("content_calendar"), &json!("content_calendar_planned_posts")));
        assert!(params["args"]["from"].as_str().unwrap() < params["args"]["to"].as_str().unwrap());
        answer.clone().map_err(String::from)
    });
}

fn posts() -> Value {
    let row = |id: &str, title: Value| json!({ "id": id, "title": title, "at": "2027-01-02T01:00:00Z", "draft": false, "channels": ["YouTube"] });
    json!({ "summary": "", "result": { "dates": [row("7", json!("New year list")), row("8", Value::Null), row("9", json!("Soup"))], "more": false } })
}

#[test]
fn offers_planned_posts_once() {
    let app = open("en");
    calendar(&app, Ok(posts()));
    let seen = call(&app, "calendar.planned", json!({}));
    assert_eq!(seen["state"], "ok");
    assert_eq!(seen["rows"], json!([{ "id": "7", "title": "New year list", "at": "2027-01-02T01:00:00Z", "channels": ["YouTube"] }, { "id": "9", "title": "Soup", "at": "2027-01-02T01:00:00Z", "channels": ["YouTube"] }]));
    let id = call(&app, "calendar.take", json!({ "channel": null, "ids": ["7"] }))["ids"][0].clone();
    assert_eq!(call(&app, "idea.get", json!({ "id": id }))["source"], "calendar");
    assert_eq!(call(&app, "calendar.take", json!({ "channel": null, "ids": ["7"] }))["ids"], json!([]), "a second press adds nothing");
    assert_eq!(call(&app, "calendar.planned", json!({}))["rows"].as_array().unwrap().len(), 1);
    assert_eq!(fails(&app, "calendar.take", json!({ "ids": ["8"] })), "error.calendar");
    call(&app, "idea.delete", json!({ "id": id }));
    assert_eq!(call(&app, "calendar.planned", json!({}))["rows"].as_array().unwrap().len(), 2);
}

#[test]
fn a_late_calendar_leaves_its_last_answer_and_a_missing_one_nothing() {
    let app = open("en");
    calendar(&app, Err("host.plugins.call timed out"));
    assert_eq!(call(&app, "calendar.planned", json!({})), json!({ "state": "late", "rows": [], "read_on": null }));
    calendar(&app, Ok(posts()));
    call(&app, "calendar.planned", json!({}));
    calendar(&app, Err("host.plugins.call timed out"));
    let late = call(&app, "calendar.planned", json!({}));
    assert_eq!((&late["state"], late["rows"].as_array().unwrap().len(), late["read_on"].is_i64()), (&json!("late"), 2, true));
    calendar(&app, Ok(json!({ "result": {} })));
    assert_eq!(call(&app, "calendar.planned", json!({}))["state"], "late", "an answer of another shape is no empty calendar");
    for refusal in ["content_calendar is not running", "0.2.0 is not in range ^0.1", "requires.plugins does not name it", "it does not provide this", "method not found: x"] {
        calendar(&app, Err(refusal));
        assert_eq!(call(&app, "calendar.planned", json!({})), json!({ "state": "none", "rows": [], "read_on": null }), "{refusal}");
    }
}

#[test]
fn tells_other_plugins_only_what_is_written() {
    let app = open("en");
    call(&app, "sample.load", json!({}));
    let id = script(&app, "Pans");
    assert_eq!(call(&app, "video_scripts_written", json!({}))["result"], json!({ "scripts": [], "more": false }));
    write(&app, id, "script", &"word ".repeat(160));
    let given = call(&app, "video_scripts_written", json!({}))["result"]["scripts"].clone();
    assert_eq!(given.as_array().unwrap().len(), 1);
    let row = given[0].as_object().unwrap();
    assert_eq!((&row["id"], &row["title"], &row["seconds"]), (&json!(id.to_string()), &json!("Pans"), &json!(60)));
    assert_eq!(row["updated"].as_str().unwrap().len(), 10);
    let mut keys: Vec<&str> = row.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["id", "language", "seconds", "title", "topic", "updated"]);
}
