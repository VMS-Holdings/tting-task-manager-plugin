//! Saving, taking back, the sample and the tools. The sums themselves are tried in `calc_tests` and `claims_tests`.
use crate::app::App;
use crate::mcp::Server;
use crate::{day, find_app_env, tools};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

const EDIT: &str = "tax_refund_edit";

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}
fn fault(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).unwrap_err().1
}
fn state(app: &App) -> Value {
    call(app, "state", json!({}))
}
fn put(app: &App, kind: &str, body: Value) -> Value {
    let out = call(app, "record.save", json!({ "kind": kind, "body": body }));
    assert!(out["id"].is_i64(), "{kind}: {out}");
    out
}
fn undo(app: &App, out: &Value) -> Value {
    call(app, "undo", json!({ "token": out["undo"] }))
}
fn tool(app: &App, args: Value) -> Value {
    tools::call(app, EDIT, &args, None, false).unwrap_or_else(|e| panic!("{args}: {e:?}"))["result"].clone()
}
fn refused(app: &App, args: Value) -> String {
    tools::call(app, EDIT, &args, None, false).unwrap_err().1
}
fn item(key: &str, kind: &str, value: Value) -> Value {
    json!({ "key": key, "type": kind, "on": true, "lines": [1], "source": "", "guessed": [], "check": [], "computed": [], "value": value })
}
fn job() -> Value {
    json!({ "name": "가나상사", "pay": 40_000_000, "held_kind": "total", "income_tax": 1_500_000 })
}
fn sample_text(app: &App) -> String {
    app.env().texts.t("ko", "sample.text", &[])
}
/// What the sample text says.
fn sample_items() -> Value {
    let spend = |key: &str, cat: &str, title: &str, amount: i64, from: i64, to: i64| item(key, "spend", json!({ "category": cat, "title": title, "amount": amount, "from": from, "to": to, "person": 0, "refunded": if cat == "medical" { 400_000 } else { 0 } }));
    json!([
        spend("p1", "rent", "월세", 6_600_000, 1, 12),
        spend("p2", "card_debit", "체크카드", 382_000, 11, 11),
        spend("p3", "card_transit", "대중교통", 64_000, 12, 12),
        spend("p4", "glasses", "안경", 180_000, 3, 3),
        spend("p5", "medical", "새봄치과 임플란트", 2_100_000, 7, 7),
        spend("p6", "pension_saving", "연금저축", 300_000, 12, 12),
        spend("p7", "housing_sub", "청약저축", 1_200_000, 1, 12),
    ])
}

#[test]
fn the_sample_goes_from_the_first_look_to_an_empty_screen() {
    let app = App::test("ko");
    let first = state(&app);
    assert_eq!((&first["empty"], &first["result"], &first["jobs"], &first["sides"], &first["family"], &first["spends"], &first["todos"]), (&json!(true), &Value::Null, &json!([]), &json!([]), &json!([]), &json!([]), &json!([])));
    call(&app, "sample.load", json!({}));
    let st = state(&app);
    assert_eq!((&st["result"]["amount"], &st["sample"], &st["sample_try"], &st["sample_offer"]), (&json!(408_293), &json!(8), &json!(true), &json!(false)));
    assert_eq!(fault(&app, "sample.load", json!({})), "error.has_data");

    let look = call(&app, "preview.look", json!({ "items": sample_items() }));
    assert_eq!((&look["before"]["amount"], &look["after"]["amount"], &look["n"], &look["checks"]), (&json!(408_293), &json!(1_852_076), &json!(7), &json!(0)));
    let saved = call(&app, "preview.save", json!({ "items": look["items"], "text": sample_text(&app) }));
    assert_eq!(saved["n"], 7);
    let st = state(&app);
    assert_eq!((&st["result"]["amount"], &st["sample"], &st["sample_try"], &st["sample_offer"]), (&json!(1_852_076), &json!(15), &json!(false), &json!(false)));
    call(&app, "me.save", json!({ "v": st["me"]["v"], "body": { "married": "this_year" } }));
    assert_eq!(state(&app)["result"]["amount"], 2_402_076);
    let mother = put(&app, "family", json!({ "relation": "parent", "birth_year": 1959, "low_income": "yes", "claimed": "no" }));
    let st = state(&app);
    assert_eq!((&st["result"]["amount"], &st["sample_offer"]), (&json!(2_649_576), &json!(true)));

    call(&app, "sample.keep", json!({}));
    assert_eq!(state(&app)["sample_offer"], false);
    assert_eq!(call(&app, "sample.clear", json!({}))["n"], 15);
    let st = state(&app);
    assert_eq!((&st["sample"], &st["me"]["married"], &st["me"]["birth_year"], &st["note"]["text"]), (&json!(0), &json!("this_year"), &Value::Null, &json!("")));
    assert_eq!(st["family"][0]["id"], mother["id"]);
    call(&app, "record.delete", json!({ "ids": [mother["id"]] }));
    call(&app, "me.save", json!({ "body": { "married": "unknown" } }));
    assert_eq!((&state(&app)["empty"], &state(&app)["result"]), (&json!(true), &Value::Null));
}

#[test]
fn keeps_what_the_person_changed_in_the_sample_answers_and_note() {
    let app = App::test("ko");
    let loaded = call(&app, "sample.load", json!({}));
    let note = state(&app)["note"].clone();
    call(&app, "me.save", json!({ "body": { "birth_year": 1980, "no_home": "yes" } }));
    assert_eq!(fault(&app, "undo", json!({ "token": loaded["undo"] })), "error.undo_late");
    call(&app, "note.save", json!({ "text": format!("{} 이사도 했다.", note["text"].as_str().unwrap()), "v": note["v"] }));
    call(&app, "sample.clear", json!({}));
    let st = state(&app);
    assert_eq!((&st["me"]["birth_year"], &st["me"]["no_home"]), (&json!(1980), &json!("unknown")));
    assert!(st["note"]["text"].as_str().unwrap().ends_with("이사도 했다."));
    assert_eq!(st["empty"], false);
}

#[test]
fn takes_the_sample_back_and_keeps_what_was_planned_with_it() {
    let app = App::test("ko");
    let loaded = call(&app, "sample.load", json!({}));
    undo(&app, &loaded);
    assert_eq!(state(&app)["empty"], true);
    call(&app, "sample.load", json!({}));
    assert_eq!(call(&app, "todos.keep", json!({ "add": { "irp": 3_000_000, "card_debit": 0, "person": 1 } }))["n"], 1);
    let todo = state(&app)["todos"][0].clone();
    assert_eq!((&todo["sample"], &todo["due"], &todo["category"]), (&json!(false), &json!("2026-12-31"), &json!("irp")));
    assert!(todo["text"].as_str().unwrap().contains("3,000,000"));
    assert_eq!(state(&app)["sample_offer"], false);
    call(&app, "todo.done", json!({ "id": todo["id"], "on": true, "record": true }));
    call(&app, "sample.clear", json!({}));
    let left = state(&app);
    assert_eq!((left["todos"].as_array().unwrap().len(), left["spends"].as_array().unwrap().len(), &left["spends"][0]["category"]), (1, 1, &json!("irp")));
    assert_eq!((&left["sample"], &left["jobs"]), (&json!(0), &json!([])));
}

#[test]
fn says_which_field_is_wrong_and_saves_nothing() {
    let app = App::test("ko");
    let wrong = |kind: &str, body: Value| call(&app, "record.save", json!({ "kind": kind, "body": body }))["wrong"].clone();
    assert_eq!(wrong("job", json!({})), json!({ "name": "bad.required", "pay": "bad.required" }));
    assert_eq!(wrong("job", json!({ "name": "a", "pay": 10_000_000_001_i64, "from": 5, "to": 3, "pension": -1 })), json!({ "pay": "bad.too_big", "to": "bad.months", "pension": "bad.amount" }));
    assert_eq!(wrong("side", json!({ "month": 13, "gross": 0 })), json!({ "month": "bad.months", "gross": "bad.amount_min" }));
    assert_eq!(wrong("family", json!({ "relation": "parent" })), json!({ "birth_year": "bad.required" }));
    assert_eq!(wrong("family", json!({ "relation": "child", "birth_year": 2027 })), json!({ "birth_year": "bad.birth" }));
    assert_eq!(wrong("spend", json!({ "category": null, "amount": "x", "person": 99 })), json!({ "category": "bad.choose", "amount": "bad.amount_min", "person": "bad.choose" }));
    assert_eq!(wrong("spend", json!({ "category": "tuition", "amount": 1, "stage": "univ" })), json!({ "stage": "bad.stage" }));
    assert_eq!(wrong("todo", json!({ "text": "x", "due": "2026-02-30" })), json!({ "due": "bad.date" }));
    assert_eq!(wrong("nothing", json!({})), json!({ "kind": "bad.choose" }));
    assert_eq!(call(&app, "me.save", json!({ "body": { "side_rate": 1001, "no_home": 3 } }))["wrong"], json!({ "side_rate": "bad.rate", "no_home": "bad.choose" }));
    put(&app, "family", json!({ "relation": "spouse" }));
    assert_eq!(wrong("family", json!({ "relation": "spouse", "birth_year": 1990 })), json!({ "relation": "bad.spouse_one" }));
    let mut first = job();
    first["sme"] = json!("youth");
    let id = put(&app, "job", first)["id"].clone();
    assert_eq!(wrong("job", json!({ "name": "b", "pay": 1, "sme": "other" })), json!({ "sme": "bad.sme_mixed" }));
    assert!(call(&app, "record.save", json!({ "id": id, "body": { "sme": "other" } }))["v"] == 2);
    let st = state(&app);
    assert_eq!((st["jobs"].as_array().unwrap().len(), st["family"].as_array().unwrap().len(), st["spends"].as_array().unwrap().len()), (1, 1, 0));
}

#[test]
fn stops_at_the_most_records() {
    let app = App::test("ko");
    let jobs = |n: usize| Value::from_iter((0..n).map(|n| json!({ "kind": "job", "name": format!("회사 {n}"), "pay": 1 })));
    tool(&app, json!({ "action": "add", "records": jobs(20) }));
    assert_eq!(call(&app, "record.save", json!({ "kind": "job", "body": { "name": "하나 더", "pay": 1 } }))["wrong"]["name"], "bad.jobs_full");
    let todos = Value::from_iter((0..50).map(|n| json!({ "text": format!("{n}") })));
    tool(&app, json!({ "action": "todo_add", "todos": todos }));
    assert_eq!(call(&app, "record.save", json!({ "kind": "todo", "body": { "text": "하나 더" } }))["wrong"]["text"], "bad.todos_full");
    assert_eq!(fault(&app, "todos.keep", json!({ "add": { "irp": 1 } })), "bad.todos_full");
}

#[test]
fn changes_only_the_given_fields_and_notices_another_change() {
    let app = App::test("ko");
    let id = put(&app, "job", job())["id"].clone();
    let saved = call(&app, "record.save", json!({ "id": id, "v": 1, "body": { "bonus": 5, "from": 3 } }));
    assert_eq!(saved["v"], 2);
    let kept = state(&app)["jobs"][0].clone();
    assert_eq!((&kept["bonus"], &kept["from"], &kept["income_tax"], &kept["name"]), (&json!(5), &json!(3), &json!(1_500_000), &json!("가나상사")));
    let late = call(&app, "record.save", json!({ "id": id, "v": 1, "body": { "bonus": 6 } }));
    assert_eq!((&late["conflict"]["bonus"], &late["conflict"]["v"]), (&json!(5), &json!(2)));
    call(&app, "me.save", json!({ "v": 0, "body": { "no_home": "yes" } }));
    assert_eq!(call(&app, "me.save", json!({ "v": 0, "body": { "no_home": "no" } }))["conflict"]["no_home"], "yes");
    call(&app, "note.save", json!({ "v": 0, "text": "하나" }));
    assert_eq!(call(&app, "note.save", json!({ "v": 0, "text": "둘" }))["conflict"], json!({ "text": "하나", "v": 1, "sample": false }));
    assert_eq!(fault(&app, "note.save", json!({ "text": "가".repeat(2001) })), "error.note_long");
    // The total holds the bonus already.
    call(&app, "record.save", json!({ "id": id, "body": { "pay_kind": "total" } }));
    assert_eq!(state(&app)["jobs"][0]["bonus"], Value::Null);
    call(&app, "record.delete", json!({ "ids": [id] }));
    assert_eq!(call(&app, "record.save", json!({ "id": id, "v": 2, "body": {} })), json!({ "gone": true }));
}

#[test]
fn takes_one_change_back_unless_it_changed_again() {
    let app = App::test("ko");
    let added = put(&app, "job", job());
    let id = added["id"].clone();
    let one = call(&app, "record.save", json!({ "id": id, "body": { "pay": 1 } }));
    let two = call(&app, "record.save", json!({ "id": id, "body": { "pay": 2 } }));
    assert_eq!(fault(&app, "undo", json!({ "token": one["undo"] })), "error.undo_late");
    assert_eq!(fault(&app, "undo", json!({ "token": added["undo"] })), "error.undo_late");
    undo(&app, &two);
    let now = state(&app)["jobs"][0].clone();
    assert_eq!((&now["pay"], &now["v"]), (&json!(1), &json!(4)));
    assert_eq!(fault(&app, "undo", json!({ "token": two["undo"] })), "error.undo_late");
    assert_eq!(fault(&app, "undo", json!({})), "error.undo_late");
    let me = call(&app, "me.save", json!({ "body": { "disabled": "yes" } }));
    undo(&app, &me);
    assert_eq!((&state(&app)["me"]["disabled"], &state(&app)["me"]["v"]), (&json!("unknown"), &json!(2)));
    let old = put(&app, "side", json!({ "month": 1, "gross": 1 }));
    for n in 0..20 {
        call(&app, "note.save", json!({ "text": format!("{n}") }));
    }
    assert_eq!(fault(&app, "undo", json!({ "token": old["undo"] })), "error.undo_late");
}

#[test]
fn a_person_who_comes_back_has_their_spending_again() {
    let app = App::test("ko");
    put(&app, "job", job());
    let who = put(&app, "family", json!({ "relation": "spouse", "low_income": "yes", "claimed": "no" }))["id"].clone();
    put(&app, "spend", json!({ "category": "medical", "amount": 3_000_000, "person": who }));
    let gone = call(&app, "record.delete", json!({ "ids": [who] }));
    let spend = state(&app)["spends"][0].clone();
    assert_eq!((&spend["person"], &spend["who"], &spend["counted"]), (&who, &Value::Null, &json!(0)));
    // The rest of the row can be corrected before a new person is picked.
    assert!(call(&app, "record.save", json!({ "id": spend["id"], "body": { "title": "검진", "person": who } }))["v"] == 2);
    undo(&app, &gone);
    let st = state(&app);
    assert_eq!((&st["family"][0]["id"], &st["spends"][0]["who"]), (&who, &json!("배우자")));
    assert!(st["spends"][0]["counted"].as_i64().unwrap() > 0);
    let gone = call(&app, "record.delete", json!({ "ids": [who] }));
    put(&app, "family", json!({ "relation": "spouse" }));
    assert_eq!(fault(&app, "undo", json!({ "token": gone["undo"] })), "error.undo_late");
    assert_eq!(state(&app)["family"].as_array().unwrap().len(), 1);
}

#[test]
fn saves_a_preview_whole_with_the_new_person_in_it() {
    let app = App::test("ko");
    let spend = item("p1", "spend", json!({ "category": "medical", "title": "", "amount": 10, "person": "p2" }));
    let mut child = item("p2", "family", json!({ "relation": "child", "birth_year": null }));
    let items = json!([spend, child]);
    call(&app, "draft.save", json!({ "text": "글", "preview": { "by": "rules", "items": items, "left": [{ "line": 3 }], "unread": [] } }));
    let wrong = call(&app, "preview.save", json!({ "items": items, "text": "글" }));
    assert_eq!(wrong, json!({ "wrong": [{ "key": "p2", "bad": { "birth_year": "bad.required" } }] }));
    assert_eq!(state(&app)["empty"], true);
    child["value"]["birth_year"] = json!(2015);
    let saved = call(&app, "preview.save", json!({ "items": [spend, child], "text": "글" }));
    let st = state(&app);
    assert_eq!((&st["spends"][0]["person"], &st["draft"], &st["sample"]), (&st["family"][0]["id"], &Value::Null, &json!(0)));
    let back = undo(&app, &saved);
    assert_eq!((&back["draft"]["text"], back["draft"]["preview"]["items"].as_array().unwrap().len(), &back["draft"]["preview"]["left"][0]["line"]), (&json!("글"), 2, &json!(3)));
    let st = state(&app);
    assert_eq!((&st["empty"], &st["draft"]["text"]), (&json!(true), &json!("글")));
    child["on"] = json!(false);
    let look = call(&app, "preview.look", json!({ "items": [spend, child] }));
    assert_eq!((&look["n"], &look["items"][0]["bad"]), (&json!(1), &json!({ "person": "bad.choose" })));
}

#[test]
fn does_not_write_over_a_text_begun_after_saving() {
    let app = App::test("ko");
    let saved = call(&app, "preview.save", json!({ "items": [item("p1", "job", job())], "text": "앞의 글" }));
    call(&app, "draft.save", json!({ "text": "새 글", "preview": null }));
    assert_eq!(undo(&app, &saved)["draft"], Value::Null);
    assert_eq!(state(&app)["draft"]["text"], "새 글");
    call(&app, "draft.save", json!({ "text": " ", "preview": null }));
    assert_eq!(state(&app)["draft"], Value::Null);
}

#[test]
fn lays_a_reading_over_the_job_that_is_there() {
    let app = App::test("ko");
    let id = put(&app, "job", job())["id"].clone();
    let mut read = item("p1", "job", json!({ "name": "(가나)상사", "from": 1, "to": 12, "pay_kind": "month", "pay": 3_800_000, "held_kind": "month", "pension": 180_500, "income_tax": null }));
    read["guessed"] = json!(["from", "to"]);
    let d = app.data().unwrap();
    let dressed = crate::preview::dress(&app, &d, json!({ "by": "model", "items": [read], "left": [], "unread": [] }));
    let one = &dressed["items"][0];
    assert_eq!((&one["match"]["id"], &one["value"]["name"], &one["value"]["pay"], &one["value"]["held_kind"]), (&id, &json!("가나상사"), &json!(3_800_000), &json!("month")));
    // Withheld in a year before: one month of it now.
    assert_eq!((&one["value"]["income_tax"], &one["computed"], &one["guessed"], &one["on"]), (&json!(125_000), &json!(["income_tax"]), &json!([]), &json!(true)));
    call(&app, "record.save", json!({ "id": id, "body": { "bonus": 700, "pay": 9 } }));
    let look = call(&app, "preview.look", json!({ "items": dressed["items"] }));
    let one = &look["items"][0];
    assert_eq!((&one["match"]["before"]["pay"], &one["value"]["bonus"], &one["value"]["pay"], &one["match"]["v"]), (&json!(9), &json!(700), &json!(3_800_000), &json!(2)));
    call(&app, "record.delete", json!({ "ids": [id] }));
    let look = call(&app, "preview.look", json!({ "items": look["items"] }));
    assert_eq!((&look["items"][0]["match"], &look["items"][0]["job_gone"]), (&Value::Null, &json!(true)));
    call(&app, "preview.save", json!({ "items": look["items"], "text": "" }));
    assert_ne!(state(&app)["jobs"][0]["id"], id);
}

#[test]
fn leaves_out_what_is_there_already() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    call(&app, "preview.save", json!({ "items": sample_items(), "text": "내 글" }));
    let st = state(&app);
    assert_eq!((&st["sample"], &st["sample_offer"], &st["sample_try"]), (&json!(8), &json!(true), &json!(true)));
    let again = crate::preview::dress(&app, &app.data().unwrap(), json!({ "by": "rules", "items": sample_items(), "left": [], "unread": [] }));
    assert_eq!(again["n"], 0);
    assert!(again["items"].as_array().unwrap().iter().all(|i| i["same"] == true && i["on"] == false));
}

#[test]
fn a_panel_says_what_saving_would_change() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    let look = call(&app, "panel.look", json!({ "kind": "spend", "body": { "category": "irp", "amount": 3_000_000 } }));
    assert_eq!((&look["wrong"], &look["counted"]), (&json!({}), &json!(3_000_000)));
    assert!(look["change"].as_i64().unwrap() > 0);
    let look = call(&app, "panel.look", json!({ "kind": "job", "body": { "pay": 12_000_000, "income_tax": 10_000 } }));
    assert_eq!((&look["wrong"], &look["gross"], &look["held"]), (&json!({ "name": "bad.required" }), &json!(12_000_000), &json!(132_000)));
    let look = call(&app, "panel.look", json!({ "kind": "job", "body": { "name": "가" } }));
    assert_eq!((&look["wrong"], &look["gross"], &look["change"]), (&json!({ "pay": "bad.required" }), &Value::Null, &Value::Null));
    assert_eq!(call(&app, "panel.look", json!({ "kind": "me", "body": { "married": "this_year" } }))["change"], 550_000);
    assert_eq!(state(&app)["spends"].as_array().unwrap().len(), 5);
}

#[test]
fn writes_a_finished_todo_down_once() {
    let app = App::test("ko");
    let first = call(&app, "todos.keep", json!({ "add": { "irp": 1_000_000, "hometown": 100_000 } }));
    assert_eq!(first["n"], 2);
    call(&app, "todos.keep", json!({ "add": { "irp": 2_000_000 } }));
    let todos = state(&app)["todos"].clone();
    assert_eq!((todos.as_array().unwrap().len(), &todos[0]["amount"], &todos[0]["sample"]), (2, &json!(2_000_000), &json!(false)));
    let id = &todos[0]["id"];
    let done = call(&app, "todo.done", json!({ "id": id, "on": true, "record": true }));
    let spend = state(&app)["spends"][0].clone();
    assert_eq!((&spend["id"], &spend["category"], &spend["from"], &spend["to"], &spend["amount"]), (&done["spend"], &json!("irp"), &json!(12), &json!(12), &json!(2_000_000)));
    call(&app, "todo.done", json!({ "id": id, "on": false }));
    let again = call(&app, "todo.done", json!({ "id": id, "on": true, "record": true }));
    assert_eq!((&again["spend"], state(&app)["spends"].as_array().unwrap().len()), (&done["spend"], 1));
    call(&app, "todos.keep", json!({ "add": { "irp": 5 } }));
    assert_eq!(state(&app)["todos"].as_array().unwrap().len(), 3);
    let other = call(&app, "todo.done", json!({ "id": todos[1]["id"], "on": true, "record": true }));
    undo(&app, &other);
    let st = state(&app);
    assert_eq!((&st["todos"][1]["done"], st["spends"].as_array().unwrap().len()), (&json!(false), 1));
    assert_eq!(fault(&app, "todo.done", json!({ "id": 999, "on": true })), "error.gone");
}

#[test]
fn ticks_papers() {
    let app = App::test("ko");
    let id = put(&app, "spend", json!({ "category": "glasses", "amount": 10 }))["id"].clone();
    call(&app, "doc.set", json!({ "rec": id, "doc": "glasses", "on": true }));
    assert_eq!(state(&app)["docs"][0]["on"], true);
    call(&app, "doc.set", json!({ "rec": id, "doc": "glasses", "on": false }));
    assert_eq!(state(&app)["docs"][0]["on"], false);
    call(&app, "me.save", json!({ "body": { "disabled": "yes" } }));
    call(&app, "doc.set", json!({ "rec": "me", "doc": "disabled", "on": true }));
    assert!(state(&app)["docs"].as_array().unwrap().iter().any(|d| d["rec"] == "me" && d["on"] == true));
    assert_eq!(fault(&app, "doc.set", json!({ "rec": 99, "doc": "glasses", "on": true })), "error.gone");
}

/// Two cards as a search keeps them.
fn found(app: &App) -> Vec<Value> {
    let cards = json!({ "by": "rules", "cards": [
        { "key": "f1", "claim": "marriage", "person": null, "why": "w", "ask": "a", "evidence": [{ "kind": "note", "text": "5월에 혼인신고를 했다." }], "docs": [] },
        { "key": "f2", "claim": "religious", "person": null, "why": "w", "ask": "a", "evidence": [{ "kind": "note", "text": "교회에 매달 헌금한다." }], "docs": [] },
    ] });
    app.write(|c| crate::cards::keep_finds(c, &cards, &crate::cards::mark(c)?)).unwrap();
    state(app)["finds"]["cards"].as_array().unwrap().clone()
}

#[test]
fn a_card_is_done_by_saving_and_the_sample_takes_it_along() {
    let app = App::test("ko");
    call(&app, "sample.load", json!({}));
    let cards = found(&app);
    let yes = call(&app, "me.save", json!({ "body": { "married": "this_year" }, "find": cards[0]["key"] }));
    let st = state(&app);
    assert_eq!((&st["finds"]["cards"][0]["done"], &st["finds"]["stale"]), (&json!(true), &json!(false)));
    undo(&app, &yes);
    let st = state(&app);
    assert_eq!((&st["finds"]["cards"][0]["done"] == true, &st["finds"]["stale"], &st["me"]["married"]), (false, &json!(false), &json!("unknown")));
    call(&app, "me.save", json!({ "body": { "married": "this_year" }, "find": cards[0]["key"] }));
    let gift = json!({ "kind": "spend", "body": { "category": "religious", "amount": 600_000 }, "find": cards[1]["key"] });
    let saved = call(&app, "record.save", gift.clone());
    assert_eq!(call(&app, "record.save", gift)["id"], saved["id"]);
    let own = put(&app, "side", json!({ "month": 1, "gross": 10 }));
    assert_eq!(state(&app)["finds"]["stale"], true);
    call(&app, "sample.clear", json!({}));
    let st = state(&app);
    assert_eq!((&st["finds"], &st["me"]["married"], &st["spends"], &st["sides"][0]["id"]), (&Value::Null, &json!("unknown"), &json!([]), &own["id"]));
}

#[test]
fn a_dismissed_card_can_come_back() {
    let app = App::test("ko");
    call(&app, "note.save", json!({ "text": "5월에 혼인신고를 했다." }));
    let cards = found(&app);
    call(&app, "finds.dismiss", json!({ "key": cards[0]["key"] }));
    let st = state(&app);
    assert_eq!((&st["dismissed"], st["finds"]["cards"].as_array().unwrap().len()), (&json!([{ "claim": "marriage", "text": "5월에 혼인신고를 했다." }]), 1));
    call(&app, "finds.restore", json!({ "n": 0 }));
    let st = state(&app);
    assert_eq!((&st["dismissed"], &st["finds"]["cards"][0]["claim"]), (&json!([]), &json!("marriage")));
    assert_eq!(fault(&app, "finds.restore", json!({ "n": 0 })), "error.gone");
    assert_eq!(fault(&app, "finds.dismiss", json!({ "key": "f1" })), "error.gone");
}

#[test]
fn drops_the_answer_of_a_search_that_was_stopped() {
    let app = App::test("ko");
    call(&app, "note.save", json!({ "text": "5월에 혼인신고를 했다." }));
    call(&app, "finds.stop", json!({ "turn": "a" }));
    call(&app, "finds.run", json!({ "turn": "a" }));
    assert_eq!(state(&app)["finds"], Value::Null);
    call(&app, "finds.run", json!({ "turn": "b" }));
    assert_eq!(state(&app)["finds"]["stale"], false);
}

#[test]
fn a_tool_adds_once_and_names_people_in_the_same_call() {
    let app = App::test("ko");
    let records = json!([
        { "kind": "spend", "category": "medical", "amount": 500_000, "person": "mom" },
        { "kind": "family", "ref": "mom", "relation": "parent", "birth_year": 1959 },
        { "kind": "job", "name": "가나상사", "pay": 40_000_000 },
    ]);
    let out = tool(&app, json!({ "action": "add", "records": records }));
    assert_eq!((out["added"].as_array().unwrap().len(), &out["estimate"]["before"]["kind"], &out["estimate"]["after"]["kind"]), (3, &json!("no_income"), &json!("tax_only")));
    let st = state(&app);
    assert_eq!(st["spends"][0]["person"], st["family"][0]["id"]);
    let again = tool(&app, json!({ "action": "add", "records": records }));
    assert_eq!((again["added"].as_array().unwrap().len(), again["already_there"].as_array().unwrap().len()), (0, 3));
    tool(&app, json!({ "action": "add", "allow_duplicate": true, "records": [records[2]] }));
    assert_eq!(state(&app)["jobs"].as_array().unwrap().len(), 2);
}

#[test]
fn a_tool_says_what_is_wrong_and_does_all_or_nothing() {
    let app = App::test("ko");
    let said = refused(&app, json!({ "action": "add", "records": [{ "kind": "side", "month": 3, "gross": 10 }, { "kind": "spend", "category": "food", "amount": 0 }] }));
    assert!(said.contains("records[1] `amount` must be a whole number of won, 1 or more") && said.contains("card_credit"), "{said}");
    assert_eq!(state(&app)["empty"], true);
    assert!(refused(&app, json!({ "action": "add", "records": [{ "kind": "spend", "category": "rent", "amount": 1, "month": 3 }] })).contains("`month` is not a field of `spend`"));
    assert!(refused(&app, json!({ "action": "add", "records": [{ "kind": "job", "name": "가".repeat(41), "pay": 1 }] })).contains("at most 40"));
    assert!(refused(&app, json!({ "action": "fly" })).contains("must be one of: add"));
    assert!(refused(&app, json!({ "action": "add" })).contains("needs `records`"));
    assert!(refused(&app, json!({ "action": "answers", "answers": { "no_home": "maybe" } })).contains("yes, no, unknown"));
    let id = put(&app, "job", job())["id"].clone();
    let said = refused(&app, json!({ "action": "update", "changes": [{ "id": id, "set": { "pay": 5 } }, { "id": 99, "set": {} }] }));
    assert!(said.contains("no record 99"), "{said}");
    assert!(refused(&app, json!({ "action": "update", "changes": [{ "id": id, "v": 7, "set": { "pay": 5 } }] })).contains("changed since you read it"));
    assert_eq!(state(&app)["jobs"][0]["pay"], 40_000_000);
    let out = tool(&app, json!({ "action": "update", "changes": [{ "id": id, "v": 1, "set": { "pay": 5, "sme": "youth" }, "docs": { "sme": true } }] }));
    assert_eq!((&out["changed"][0]["before"]["pay"], &out["changed"][0]["after"]["pay"], &out["changed"][0]["after"]["docs"]), (&json!(40_000_000), &json!(5), &json!(["sme"])));
}

#[test]
fn a_tool_changes_answers_the_note_and_things_to_do() {
    let app = App::test("ko");
    let out = tool(&app, json!({ "action": "answers", "answers": { "no_home": "yes" } }));
    assert_eq!(out["changed"]["no_home"], json!({ "before": "unknown", "after": "yes" }));
    tool(&app, json!({ "action": "note", "text": "하나" }));
    assert_eq!(tool(&app, json!({ "action": "note", "text": "둘", "append": true }))["text"], "하나\n둘");
    assert_eq!(tool(&app, json!({ "action": "note", "text": "셋" }))["old_text"], "하나\n둘");
    let id = tool(&app, json!({ "action": "todo_add", "todos": [{ "text": "IRP", "category": "irp", "amount": 10 }] }))["todos"][0]["id"].clone();
    let out = tool(&app, json!({ "action": "todo_update", "todos": [{ "id": id, "done": true, "record": true }] }));
    assert_eq!((&out["todos"][0]["now"]["done"], &out["todos"][0]["spending"]), (&json!(true), &state(&app)["spends"][0]["id"]));
    assert!(refused(&app, json!({ "action": "todo_update", "todos": [{ "id": out["todos"][0]["spending"], "done": true }] })).contains("thing to do"));
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = App::test("ko");
    let who = put(&app, "family", json!({ "relation": "parent", "birth_year": 1959 }))["id"].clone();
    let spend = put(&app, "spend", json!({ "category": "medical", "amount": 1_234_567, "person": who }))["id"].clone();
    let ask = |ids: Value| json!({ "action": "delete", "ids": ids });
    assert!(refused(&app, ask(json!([who]))).contains("approval"));
    let card = tools::card(&app, EDIT, &ask(json!([who])), "ko").unwrap();
    assert_eq!(card["rows"][1]["value"], "부모 1959년생");
    assert_eq!(card["rows"][2], json!({ "label": "계산에서 빠질 지출", "value": "1" }));
    call(&app, "record.save", json!({ "id": who, "body": { "name": "어머니" } }));
    assert!(tools::call(&app, EDIT, &ask(json!([who])), Some(&card["stamp"]), false).unwrap_err().1.contains("changed after"));
    let both = ask(json!([who, spend]));
    let card = tools::card(&app, EDIT, &both, "ko").unwrap();
    assert_eq!((&card["rows"][1]["value"], &card["rows"][2]["value"]), (&json!("어머니\n의료비 1,234,567원"), &json!("0")));
    tools::call(&app, EDIT, &both, Some(&card["stamp"]), false).unwrap();
    assert_eq!(state(&app)["empty"], true);
    tool(&app, json!({ "action": "load_sample" }));
    let clear = json!({ "action": "clear_sample" });
    let card = tools::card(&app, EDIT, &clear, "ko").unwrap();
    assert_eq!(card["rows"][0]["value"], "8");
    tools::call(&app, EDIT, &clear, Some(&card["stamp"]), false).unwrap();
    assert_eq!(state(&app)["empty"], true);
    assert!(refused(&app, clear).contains("no sample"));
}

#[test]
fn the_tools_read_what_the_screen_shows() {
    let app = App::test("ko");
    let read = |name: &str, args: Value| tools::call(&app, name, &args, None, false).unwrap();
    assert_eq!(read("tax_refund_summary", json!({}))["result"]["estimate"]["kind"], "no_income");
    call(&app, "sample.load", json!({}));
    let said = read("tax_refund_summary", json!({}));
    assert_eq!((&said["result"]["estimate"]["amount"], &said["result"]["sample"]["mixed_in"]), (&json!(408_293), &json!(true)));
    assert!(said["summary"].as_str().unwrap().contains("estimate") && said["summary"].as_str().unwrap().contains("Made-up"));
    let all = read("tax_refund_records", json!({}));
    assert_eq!((&all["result"]["total"], &all["result"]["answers"]["birth_year"]), (&json!(6), &json!(1992)));
    assert_eq!(read("tax_refund_records", json!({ "category": "insurance" }))["result"]["total"], 1);
    assert_eq!(read("tax_refund_records", json!({ "kinds": ["job"], "text": "별숲" }))["result"]["total"], 1);
    let check = read("tax_refund_check", json!({}));
    let married = check["result"]["deductions"].as_array().unwrap().iter().find(|c| c["key"] == "marriage").unwrap().clone();
    assert_eq!(married["questions"][0]["options"][0]["tax_refund_edit"], json!({ "action": "answers", "answers": { "married": "this_year" } }));
    let tried = read("tax_refund_simulate", json!({ "amounts": { "irp": 3_000_000 } }));
    assert_eq!((&tried["result"]["before"]["amount"], state(&app)["spends"].as_array().unwrap().len()), (&json!(408_293), 5));
    assert!(tools::call(&app, "tax_refund_simulate", &json!({ "amounts": { "gold": 1 } }), None, false).unwrap_err().1.contains("pension_saving"));
    // Nothing a person reads is left as a key, a plural form or an open brace.
    for said in [read("tax_refund_summary", json!({})), check, tried] {
        let text = said.to_string();
        assert!(!text.contains("plural") && !text.contains("claim.") && !text.contains("{n"), "{text}");
    }
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = App::test("ko");
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    let names: Vec<Value> = tools::list(true).iter().map(|t| t["name"].clone()).collect();
    assert_eq!(names, ["tax_refund_summary", "tax_refund_records", "tax_refund_check", "tax_refund_simulate", EDIT]);
    assert!(tools::list(true).iter().all(|t| t["ask"].is_null() && !t.to_string().contains("clear_sample")));
    assert_eq!(tools::list(false)[4]["ask"], json!(["delete", "clear_sample"]));
    call(&app, "sample.load", json!({}));
    assert_eq!(server.call(EDIT, &json!({ "action": "clear_sample" }))["isError"], true);
    assert_eq!(server.call("tax_refund_nothing", &json!({}))["isError"], true);
    assert!(server.call("tax_refund_summary", &json!({}))["content"][0]["text"].as_str().unwrap().contains("408,293"));
}

#[test]
fn does_not_fall_over_on_odd_input() {
    let app = App::test("ko");
    let odd = [Value::Null, json!([]), json!("x"), json!({ "items": [1, { "type": "spend", "on": true, "value": [] }, { "value": {} }], "ids": "x", "body": 3, "kind": 5, "add": [] }), json!({ "id": i64::MAX, "v": -1, "body": { "pay": i64::MIN, "from": 1e300 }, "n": -1, "rec": {}, "token": 4, "items": {}, "add": { "irp": i64::MAX } })];
    for method in crate::app::METHODS {
        for args in &odd {
            let _ = app.call(method, args);
        }
    }
    for t in tools::list(false) {
        for args in odd.iter().chain(&[json!({ "action": "add", "records": [3] }), json!({ "action": "answers", "answers": [] }), json!({ "action": "todo_add", "todos": [null] }), json!({ "action": "update", "changes": ["x"] })]) {
            let _ = tools::call(&app, t["name"].as_str().unwrap(), args, None, false);
        }
    }
    state(&app);
}

#[test]
fn a_thousand_spendings_open_at_once() {
    let app = App::test("ko");
    put(&app, "job", job());
    app.write(|c| {
        let mut tape = crate::db::Tape::new(c);
        for n in 0..1000 {
            tape.insert("spend", &json!({ "category": if n % 2 == 0 { "medical" } else { "card_credit" }, "amount": 10_000 + n, "from": 1, "to": 12 }), false)?;
        }
        Ok(json!(tape.finish()?))
    })
    .unwrap();
    let at = std::time::Instant::now();
    assert_eq!(state(&app)["spends"].as_array().unwrap().len(), 1000);
    assert!(at.elapsed().as_secs() < 8, "{:?}", at.elapsed());
    eprintln!("state of 1000: {:?}", at.elapsed());
}

#[test]
fn counts_changes_and_tells_the_day() {
    let app = App::test("ko");
    let rev = call(&app, "rev", json!({}))["rev"].as_i64().unwrap();
    call(&app, "hide.set", json!({ "on": true }));
    let now = call(&app, "rev", json!({}));
    assert_eq!((now["rev"].as_i64().unwrap(), &now["today"]), (rev + 1, &json!(day::today().to_string())));
    assert_eq!(state(&app)["hide"], true);
}

#[test]
fn reads_the_variables_of_either_app() {
    for prefix in ["TTING_TASK_MANAGER_", "TTING_OS_"] {
        let read = |key: &str| (key == format!("{prefix}PLUGIN_DB")).then(|| prefix.into());
        assert_eq!(find_app_env("PLUGIN_DB", read).as_deref(), Some(prefix));
    }
    assert_eq!(find_app_env("PLUGIN_DB", |_| None), None);
}

#[test]
fn two_windows_write_at_once() {
    let app = App::test("ko");
    state(&app);
    let threads: Vec<_> = (0..8).map(|n| {
        let app: Arc<App> = app.clone();
        std::thread::spawn(move || put(&app, "side", json!({ "month": 1 + n, "gross": 10 })))
    }).collect();
    threads.into_iter().for_each(|t| drop(t.join().unwrap()));
    assert_eq!(state(&app)["sides"].as_array().unwrap().len(), 8);
}

#[test]
fn reads_only_a_text_file_dropped_on_the_screen() {
    let app = App::test("ko");
    call(&app, "state", json!({}));
    let data = app.env().data;
    let file = data.join("a.csv");
    std::fs::write(&file, "ab").unwrap();
    assert_eq!(call(&app, "file.read", json!({ "path": file }))["bytes"], json!([97, 98]));
    assert!(!file.exists());
    for path in [app.env().db, data.join("none.txt"), Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")] {
        assert!(app.call("file.read", &json!({ "path": path })).is_err());
    }
    assert!(app.env().db.exists());
}

#[test]
fn the_same_money_under_another_name_is_noticed() {
    let app = App::test("ko");
    tool(&app, json!({ "action": "add", "records": [{ "kind": "spend", "category": "rent", "title": "월세 60만원 x 12개월", "amount": 7_200_000 }] }));
    let seen = call(&app, "preview.look", json!({ "items": [{ "key": "p1", "type": "spend", "on": true, "value": { "category": "rent", "title": "월세", "amount": 7_200_000, "from": 1, "to": 12, "person": 0 } }] }));
    assert_eq!((&seen["items"][0]["same"], &seen["items"][0]["alike"]), (&json!(true), &json!("월세 60만원 x 12개월")));
    let again = tool(&app, json!({ "action": "add", "records": [{ "kind": "spend", "category": "rent", "title": "집세", "amount": 7_200_000 }] }));
    assert_eq!((again["added"].as_array().unwrap().len(), &again["already_there"][0]["name"]), (0, &json!("월세 60만원 x 12개월")));
    let mine = json!({ "kind": "spend", "category": "rent", "title": "집세", "amount": 7_200_000, "from": 1, "to": 6 });
    assert_eq!(tool(&app, json!({ "action": "add", "records": [mine] }))["added"].as_array().unwrap().len(), 1);
}
