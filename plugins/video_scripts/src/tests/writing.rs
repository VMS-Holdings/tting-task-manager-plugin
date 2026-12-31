use super::*;
use crate::jobs::Desk;
use std::time::{Duration, Instant};

/// The app is there, as after `activate`.
fn started(app: &Arc<App>) -> Arc<Model> {
    let model = Model::of(app);
    app.plugin().started(app);
    model
}

fn job(app: &App, script: i64) -> Value {
    call(app, "job.get", json!({ "script": script }))["job"].clone()
}

fn wait(what: &str, ready: impl Fn() -> bool) {
    let from = Instant::now();
    while !ready() {
        assert!(from.elapsed() < Duration::from_secs(20), "still not: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn go(app: &App, script: i64, kind: &str) {
    call(app, "write.start", json!({ "script": script, "kind": kind, "research": false }));
}

fn over(app: &App, script: i64) {
    wait("over", || !["running", "waiting"].contains(&job(app, script)["state"].as_str().unwrap_or_default()));
}

fn text(app: &App, script: i64) -> Value {
    call(app, "script.get", json!({ "id": script }))["text"].clone()
}

fn state(job: &Value, step: &str) -> Value {
    job["steps"].as_array().unwrap().iter().find(|s| s["step"] == step).unwrap()["state"].clone()
}

fn blank(app: &App) -> i64 {
    call(app, "script.add", json!({ "title": "Pans" }))["id"].as_i64().unwrap()
}

#[test]
fn writes_a_script_in_eight_steps() {
    let app = open("en");
    let model = started(&app);
    let id = blank(&app);
    go(&app, id, "all");
    over(&app, id);
    let done = job(&app, id);
    assert_eq!((&done["state"], &done["percent"], &done["step"]), (&json!("done"), &json!(100), &Value::Null));
    let steps: Vec<Value> = ["read", "search", "outline", "hook", "write", "hold", "voice", "check"].iter().map(|s| state(&done, s)).collect();
    assert_eq!(steps, ["skipped", "skipped", "done", "done", "done", "done", "done", "done"]);
    let made = text(&app, id);
    let whole = made["text"].as_str().unwrap();
    assert!(whole.starts_with("## Part 1\n") && whole.contains("held") && whole.contains("polished"), "{whole}");
    assert_eq!((&made["n"], &made["why"], made["sections"].as_array().unwrap().len()), (&json!(1), &json!("made"), 6));
    assert_eq!((model.count("section"), model.count("outline")), (5, 1), "the first beginning is the first section");
    let s = call(&app, "script.get", json!({ "id": id }));
    assert_eq!((&s["hooks"][0]["used"], s["hooks"].as_array().unwrap().len()), (&json!(true), 3));
    assert_eq!(call(&app, "scripts.list", json!({}))["rows"][0]["job"], Value::Null);
    call(&app, "write.stop", json!({ "script": id }));
    assert_eq!(job(&app, id), Value::Null);
}

#[test]
fn keeps_an_outline_that_is_there() {
    let app = open("en");
    let model = started(&app);
    let id = script(&app, "Pans");
    go(&app, id, "all");
    over(&app, id);
    assert_eq!(model.count("outline"), 0);
    assert!(text(&app, id)["text"].as_str().unwrap().starts_with("## Hook\n"));
    call(&app, "write.start", json!({ "script": id, "kind": "all", "research": false, "fresh": true }));
    over(&app, id);
    assert_eq!((model.count("outline"), text(&app, id)["n"].as_i64()), (1, Some(2)));
}

#[test]
fn stops_at_once_and_drops_what_comes_late() {
    let app = open("en");
    let model = started(&app);
    model.allow(2);
    let id = blank(&app);
    go(&app, id, "all");
    wait("the third section is asked for", || model.count("section") == 3);
    let now = job(&app, id);
    assert_eq!((&now["sections_done"], &now["percent"], &now["step"]), (&json!(3), &json!(56), &json!("write")));
    assert_eq!(fails(&app, "write.start", json!({ "script": id, "kind": "all" })), "error.writing");
    assert_eq!(fails(&app, "text.save", json!({ "script": id, "side": "script", "n": 0, "rev": 0, "text": "x" })), "error.writing");
    assert_eq!(fails(&app, "outline.make", json!({ "script": id })), "error.writing");
    let rev = call(&app, "script.get", json!({ "id": id }))["rev"].clone();
    assert!(refused(&app, "edit_script", json!({ "action": "write_script", "id": id, "rev": rev, "text": "x" })).contains("stop_writing"));
    call(&app, "script.save", json!({ "id": id, "rev": 0, "was": { "title": "Pans" }, "set": { "title": "Other pans" } }));
    call(&app, "write.stop", json!({ "script": id }));
    let stopped = job(&app, id);
    assert_eq!((&stopped["state"], state(&stopped, "write")), (&json!("stopped"), json!("left")));
    let kept = text(&app, id);
    assert_eq!((&kept["n"], kept["sections"].as_array().unwrap().len()), (&json!(1), 3));
    model.allow(100);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!((text(&app, id), job(&app, id)["sections_done"].clone()), (kept, json!(3)), "the late section is dropped");
}

#[test]
fn goes_on_after_the_steps_that_are_done() {
    let app = open("en");
    let model = started(&app);
    model.allow(1);
    let id = blank(&app);
    go(&app, id, "all");
    wait("the second section is asked for", || model.count("section") == 2);
    call(&app, "write.stop", json!({ "script": id }));
    let kept = text(&app, id)["text"].as_str().unwrap().to_string();
    write(&app, id, "script", &kept.replace("Why does it burn?", "I changed this."));
    model.allow(100);
    call(&app, "write.resume", json!({ "script": id }));
    over(&app, id);
    assert!(text(&app, id)["text"].as_str().unwrap().contains("I changed this."));
    assert_eq!((model.count("outline"), model.count("hooks")), (1, 1));
    assert_eq!(text(&app, id)["sections"].as_array().unwrap().len(), 6);
}

#[test]
fn a_silent_model_ends_only_the_steps_that_need_it() {
    let app = open("en");
    let model = started(&app);
    for kind in ["hooks", "hold", "polish"] {
        model.fail(kind, true);
    }
    let id = blank(&app);
    go(&app, id, "all");
    over(&app, id);
    let done = job(&app, id);
    assert_eq!((&done["state"], state(&done, "hook"), state(&done, "hold"), state(&done, "voice")), (&json!("done"), json!("skipped"), json!("skipped"), json!("skipped")));
    assert_eq!(model.count("section"), 6);
    let other = blank(&app);
    model.fail("section", true);
    go(&app, other, "all");
    over(&app, other);
    let failed = job(&app, other);
    assert_eq!((&failed["state"], state(&failed, "write"), &failed["step"]), (&json!("failed"), json!("failed"), &json!("write")));
    model.fail("section", false);
    call(&app, "write.resume", json!({ "script": other }));
    over(&app, other);
    assert_eq!(job(&app, other)["state"], "done");
    let third = blank(&app);
    model.fail("outline", true);
    go(&app, third, "all");
    over(&app, third);
    assert_eq!((&job(&app, third)["state"], &text(&app, third)["n"]), (&json!("failed"), &json!(0)));
}

#[test]
fn two_scripts_at_once_and_the_third_waits() {
    let app = open("en");
    let model = started(&app);
    model.allow(0);
    let ids: Vec<i64> = (0..3).map(|_| blank(&app)).collect();
    ids.iter().for_each(|id| go(&app, *id, "all"));
    wait("two are writing", || model.count("section") == 2);
    assert_eq!(job(&app, ids[2])["state"], "waiting");
    call(&app, "write.stop", json!({ "script": ids[0] }));
    wait("the third has its turn", || model.count("section") == 3);
    assert_eq!(job(&app, ids[2])["state"], "running");
    call(&app, "script.delete", json!({ "id": ids[1] }));
    model.allow(100);
    over(&app, ids[2]);
    assert_eq!(job(&app, ids[2])["state"], "done");
    assert_eq!(fails(&app, "job.get", json!({ "script": ids[1] })), "error.gone");
}

#[test]
fn a_draft_follows_the_outline_and_the_voice_works_over_all() {
    let app = open("en");
    let model = started(&app);
    let id = blank(&app);
    assert_eq!(fails(&app, "write.start", json!({ "script": id, "kind": "draft" })), "error.no_outline");
    assert_eq!(fails(&app, "write.start", json!({ "script": id, "kind": "voice" })), "error.no_text");
    let id = script(&app, "Pans");
    go(&app, id, "draft");
    over(&app, id);
    assert_eq!(job(&app, id), Value::Null, "nothing was skipped, so there is nothing to say");
    assert_eq!((model.count("section"), model.count("hold"), model.count("polish")), (3, 0, 0));
    assert_eq!(text(&app, id)["why"], "made");
    go(&app, id, "voice");
    over(&app, id);
    let now = text(&app, id);
    assert_eq!((&now["why"], &now["n"], now["text"].as_str().unwrap().matches("polished").count()), (&json!("voiced"), &json!(2), 3));
    model.fail("polish", true);
    go(&app, id, "voice");
    over(&app, id);
    assert_eq!((&job(&app, id)["state"], &text(&app, id)["n"]), (&json!("failed"), &json!(2)));
}

#[test]
fn work_of_a_process_that_ended_is_stopped_and_loose_sources_go() {
    let app = open("en");
    let id = script(&app, "Pans");
    let add = |text: &str| call(&app, "source.add", json!({ "script": id, "kind": "text", "text": text }))["source"]["id"].clone();
    let (used, loose, starred) = (add("used"), add("loose"), add("starred"));
    call(&app, "source.star", json!({ "id": starred, "on": true }));
    call(&app, "source.detach", json!({ "script": id, "ids": [loose, starred] }));
    let steps = json!([{ "step": "write", "state": "now" }, { "step": "check", "state": "left" }]).to_string();
    let parts = json!([{ "title": "Hook", "body": "Written." }]).to_string();
    app.db().unwrap().execute("INSERT INTO jobs (script, kind, state, steps, parts, sections, sections_done, started) VALUES (?1, 'draft', 'running', ?2, ?3, 3, 1, 1)", (id, steps, parts)).unwrap();
    let model = started(&app);
    assert_eq!(job(&app, id)["state"], "stopped");
    assert_eq!(text(&app, id)["text"], "## Hook\nWritten.");
    assert_eq!(model.count("section"), 0, "it does not begin again by itself");
    assert_eq!(fails(&app, "source.get", json!({ "id": loose })), "error.gone");
    call(&app, "source.get", json!({ "id": used }));
    call(&app, "source.get", json!({ "id": starred }));
    model.allow(0);
    call(&app, "write.resume", json!({ "script": id }));
    wait("it goes on", || model.count("section") == 1);
    app.plugin().started(&app);
    assert_eq!(job(&app, id)["state"], "running", "another activate leaves running work alone");
    model.allow(9);
    over(&app, id);
    assert_eq!(text(&app, id)["sections"].as_array().unwrap().len(), 3);
}

#[test]
fn an_assistant_starts_and_stops_the_writing() {
    let app = open("en");
    let model = started(&app);
    model.allow(0);
    let id = blank(&app);
    tool(&app, "edit_script", json!({ "action": "write_all", "id": id, "research": false }));
    wait("it writes", || model.count("section") == 1);
    assert_eq!(tool(&app, "scripts", json!({ "id": id }))["script"]["job"]["state"], "running");
    tool(&app, "edit_script", json!({ "action": "stop_writing", "id": id }));
    assert_eq!(job(&app, id)["state"], "stopped");
    assert!(!Desk::default().in_app());
}
