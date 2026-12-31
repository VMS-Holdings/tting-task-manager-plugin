//! What the app is told of the tools, how their arguments are read, and answers of a model that come too late.
use crate::app::App;
use crate::contract::{self, ACTS};
use crate::rpc::lock;
use crate::tests::{call, company, fails, item, put, sheet};
use crate::{db, tools};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};
use std::time::Duration;

const M: &str = "2026-12";

fn activated(app: &App) -> Value {
    app.handle("activate", &json!({ "host": { "data_dir": app.env().data, "db_path": app.env().db, "lang": "ko", "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap()
}

fn names(v: &Value) -> BTreeSet<String> {
    v.as_array().into_iter().flatten().map(|x| x.as_str().unwrap().to_string()).collect()
}

fn tool(app: &App, name: &str, args: Value) -> Value {
    tools::call(app, name, &args, None, false).unwrap_or_else(|e| panic!("{name}: {e:?}"))["result"].clone()
}

fn refused(app: &App, name: &str, args: Value) -> String {
    tools::call(app, name, &args, None, false).unwrap_err().1
}

/// The rows of the card as text, and the result of the call with its stamp.
fn approved(app: &App, name: &str, args: Value) -> (String, Value) {
    let card = tools::card(app, name, &args, "ko").unwrap_or_else(|e| panic!("{name}: {e:?}"));
    assert!(!card.to_string().contains("card."), "{card}");
    (card["rows"].to_string(), tools::call(app, name, &args, Some(&card["stamp"]), false).unwrap_or_else(|e| panic!("{name}: {e:?}"))["result"].clone())
}

#[test]
fn every_method_is_covered_or_left_out_with_a_reason() {
    let v = activated(&App::test("ko"));
    let methods = names(&v["methods"]);
    let covered: BTreeSet<String> = v["tools"].as_array().unwrap().iter().flat_map(|t| names(&t["covers"])).collect();
    let left: BTreeSet<String> = v["left_out"].as_object().unwrap().keys().cloned().collect();
    let mut all = &covered | &left;
    all.extend(contract::GIVES.map(String::from));
    assert_eq!(all, methods);
    assert_eq!(&covered & &left, BTreeSet::new());
    assert!(names(&v["asks"]).is_subset(&methods));
    for ask in ["ledger.close", "ledger.reopen", "ledger.delete", "staff.delete", "sample.clear", "roster.apply", "draft.apply", "record.set", "rate.save", "export"] {
        assert!(names(&v["asks"]).contains(ask), "{ask}");
    }
    let tools: Vec<&str> = v["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    for (table, by) in v["data"].as_object().unwrap() {
        assert!(names(&by["reads"]).iter().chain(&names(&by["changes"])).all(|t| tools.contains(&t.as_str())), "{table}");
    }
    let c = App::test("ko").db().unwrap();
    let tables = db::all(&c, "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%'", [], |r| r.get::<_, String>(0)).unwrap();
    assert!(tables.iter().all(|t| v["data"].get(t).is_some()), "{tables:?}");
}

#[test]
fn one_tool_changes_one_kind_of_thing() {
    for a in &ACTS {
        assert_eq!(ACTS.iter().filter(|b| b.name == a.name).count(), 1, "{}", a.name);
    }
    let app = company("ko");
    for (tool, action) in [("payroll_edit_item", "set_rate"), ("payroll_edit_rate", "set_settings"), ("payroll_edit_settings", "add_item"), ("payroll_edit_ledger", "clear_sample"), ("payroll_edit_staff", "close_ledger")] {
        assert!(refused(&app, tool, json!({ "action": action })).contains("must be one of"), "{tool}");
    }
}

#[test]
fn null_is_the_same_as_not_given() {
    let app = company("ko");
    let all = |name: &str| -> Value {
        let list = contract::list(false);
        let props = list.iter().find(|t| t["name"] == name).unwrap()["inputSchema"]["properties"].as_object().unwrap().clone();
        props.keys().map(|k| (k.clone(), Value::Null)).collect::<serde_json::Map<_, _>>().into()
    };
    for name in ["payroll_ledgers", "payroll_ledger", "payroll_compare", "payroll_issues", "payroll_staff", "payroll_setup", "payroll_from_hr", "payroll_from_attendance"] {
        assert_eq!(tool(&app, name, all(name)), tool(&app, name, json!({})), "{name}");
        assert_eq!(tool(&app, name, Value::Null), tool(&app, name, json!({})), "{name}");
    }
    let mut row = json!({ "staff": null, "name": "새 사람", "joined": "2026-12-01", "dept": null, "title": null, "number": null, "left": null });
    assert_eq!(tool(&app, "payroll_edit_staff", json!({ "action": "add_staff", "staff_rows": [row], "month": null, "terms": null }))["ids"], json!([7]));
    row = json!({ "staff": 7, "name": null, "dept": "관리팀", "title": null, "left": null });
    tool(&app, "payroll_edit_staff", json!({ "action": "fill_staff", "staff_rows": [row] }));
    // Where it has a meaning it stays: empty.
    let (shown, _) = approved(&app, "payroll_edit_staff", json!({ "action": "change_staff", "staff_rows": [{ "staff": 7, "dept": null }] }));
    assert!(shown.contains("관리팀 → 없음"), "{shown}");
    put(&app, M, 3, "overtime", json!(2));
    approved(&app, "payroll_records", json!({ "month": null, "records": [{ "staff": 3, "item": "overtime", "value": null, "how": null, "quote": null }] }));
    assert_eq!(sheet(&app, M).line(3).unwrap().cell(item(&app, "overtime")).unwrap().value, None);
    approved(&app, "payroll_edit_item", json!({ "action": "add_item", "name": "자격수당", "side": "pay", "kind": "month", "own": null, "times": null, "ordinary": null, "free": null, "active": null, "item": null, "items": null }));
}

#[test]
fn a_value_that_would_be_left_aside_is_refused() {
    let app = company("ko");
    for (name, args, why) in [
        ("payroll_ledger", json!({ "detail": "short" }), "`detail` must be one of"),
        ("payroll_ledger", json!({ "month": 202_612 }), "`month` must be of type string"),
        ("payroll_ledger", json!({ "offset": "many" }), "`offset` must be of type integer"),
        ("payroll_ledger", json!({ "staff": ["곽민재"] }), "`staff` must be of type"),
        ("payroll_ledger", json!({ "name": "곽민재" }), "does not take `name`"),
        ("payroll_setup", json!({ "month": M }), "does not take `month`"),
        ("payroll_edit_ledger", json!({ "action": "pass_issue", "issue": "midmonth:6:0", "seen": "no" }), "`seen` must be of type boolean"),
        ("payroll_edit_staff", json!({ "action": "add_staff", "staff_rows": [{ "name": "새 사람", "joined": 2026 }] }), "`staff_rows[0].joined` must be of type string"),
        ("payroll_edit_staff", json!({ "action": "add_staff", "staff_rows": [], "item": 1 }), "does not take `item`"),
    ] {
        let e = refused(&app, name, args.clone());
        assert!(e.contains(why), "{args}: {e}");
    }
    assert_eq!(tool(&app, "payroll_ledger", json!({ "offset": "0", "detail": "sums" })), tool(&app, "payroll_ledger", json!({ "detail": "sums" })), "a number as text is that number");
    for (more, why) in [
        (json!({ "side": "pay", "kind": "month", "times": 2 }), "`times` is only for"), (json!({ "side": "pay", "kind": "once", "own": true }), "`own` is only for"),
        (json!({ "side": "pay", "kind": "hours", "ordinary": true }), "`ordinary` is only for"), (json!({ "side": "deduct", "kind": "once", "free": "meal" }), "`free` is only for"),
    ] {
        let mut args = json!({ "action": "add_item", "name": "새 항목" });
        more.as_object().unwrap().iter().for_each(|(k, x)| args[k] = x.clone());
        let e = tools::card(&app, "payroll_edit_item", &args, "ko").unwrap_err().1;
        assert!(e.contains(why), "{args}: {e}");
    }
}

#[test]
fn an_english_name_is_no_second_item() {
    let app = company("ko");
    let items = || call(&app, "setup", json!({}))["items"].as_array().unwrap().len();
    let was = items();
    let mut english = app.say();
    english.lang = "en".into();
    let name = english.t("item.overtime", &[]);
    let e = tools::card(&app, "payroll_edit_item", &json!({ "action": "add_item", "name": name, "side": "pay", "kind": "hours" }), "ko").unwrap_err().1;
    assert!(e.contains("is there already") && e.contains("연장근로수당"), "{e}");
    let bonus = item(&app, "bonus");
    assert!(tools::card(&app, "payroll_edit_item", &json!({ "action": "change_item", "item": bonus, "name": name }), "ko").is_err());
    let e = tools::card(&app, "payroll_edit_item", &json!({ "action": "change_item", "item": "overtime", "name": name }), "ko").unwrap_err().1;
    assert!(e.contains("already so"), "its own English name changes nothing: {e}");
    assert_eq!(items(), was);
    // And it is found by it.
    approved(&app, "payroll_records", json!({ "records": [{ "staff": 3, "item": name, "value": 8 }] }));
}

#[test]
fn a_list_that_is_cut_says_how_many_there_are() {
    let app = company("ko");
    let rows: Vec<Value> = (0..150).map(|n| json!({ "name": format!("사람{n}"), "joined": "2026-12-01" })).collect();
    tool(&app, "payroll_edit_staff", json!({ "action": "add_staff", "staff_rows": rows }));
    let v = tool(&app, "payroll_ledger", json!({}));
    assert_eq!((v["people"].as_array().unwrap().len(), &v["totals"]["people"], &v["next_offset"]), (50, &json!(156), &json!(50)));
    let said = tools::call(&app, "payroll_ledger", &json!({}), None, false).unwrap()["summary"].clone();
    assert!(said.as_str().unwrap().contains("156"), "{said}");
    let v = tool(&app, "payroll_staff", json!({}));
    assert_eq!((v["people"].as_array().unwrap().len(), &v["found"], &v["next_offset"]), (100, &json!(156), &json!(100)));
    let e = refused(&app, "payroll_slip", json!({ "staff": "사람" }));
    assert!(e.contains("and 130 more, 150 in all"), "{e}");
    let v = tool(&app, "payroll_issues", json!({}));
    assert!(v["found"].as_u64().unwrap() >= v["issues"].as_array().unwrap().len() as u64 && v["found"].as_u64().unwrap() > 100, "{}", v["found"]);
}

#[test]
fn items_left_out_of_an_order_come_after() {
    let app = company("ko");
    let ids = || call(&app, "setup", json!({}))["items"].as_array().unwrap().iter().map(|i| i["id"].as_i64().unwrap()).collect::<Vec<_>>();
    let was = ids();
    let (bonus, holiday) = (item(&app, "bonus"), item(&app, "holiday"));
    tool(&app, "payroll_edit_item", json!({ "action": "order_items", "items": ["holiday", "상여·포상"] }));
    let now = ids();
    assert_eq!(now[..2], [holiday, bonus]);
    assert_eq!(now[2..], was.iter().copied().filter(|i| *i != bonus && *i != holiday).collect::<Vec<_>>());
}

#[test]
fn what_waits_on_the_screen_is_entered_thrown_away_and_taken_back() {
    let app = company("ko");
    let left = || draft(&app)["rows"].as_array().map(Vec::len);
    let edit = |action: &str| approved(&app, "payroll_edit_ledger", json!({ "action": action }));
    let none = |action: &str| tools::card(&app, "payroll_edit_ledger", &json!({ "action": action }), "ko").unwrap_err().1;
    assert!(["enter_waiting", "drop_waiting", "undo_waiting"].iter().all(|a| !none(a).contains("error.")));
    let was = sheet(&app, M);
    call(&app, "read", json!({ "month": M, "text": "이름,연장근로수당\n곽민재,8\n없는이,3\n" }));
    assert_eq!((left(), &tool(&app, "payroll_ledger", json!({}))["entries_waiting_on_screen"]), (Some(2), &json!(true)));
    let (shown, v) = edit("enter_waiting");
    assert!(shown.contains("곽민재: 연장근로수당 없음 → 8시간"), "{shown}");
    assert_eq!((&v["saved"], &v["still_waiting"], left()), (&json!(1), &json!(1), Some(1)));
    assert!(!v.to_string().contains("없는이"), "what the person pasted stays with the person: {v}");
    let (shown, v) = edit("undo_waiting");
    assert!(shown.contains("8시간 → 없음") && v["taken_back"] == 1, "{shown} {v}");
    assert_eq!((sheet(&app, M), left()), (was, Some(2)));
    let (shown, _) = edit("drop_waiting");
    assert!(shown.contains("\"2\""), "{shown}");
    assert_eq!(left(), None);
}

#[test]
fn glances_without_any_amount_or_name() {
    let app = App::test("ko");
    let v = call(&app, "glance", json!({}));
    assert_eq!((&v["ledger"], &v["staff"]), (&Value::Null, &json!(false)));
    let app = company("ko");
    let v = call(&app, "glance", json!({}));
    let state = call(&app, "state", json!({}));
    assert_eq!((&v["ledger"]["month"], &v["ledger"]["closed"], &v["ledger"]["sample"], &v["rev"]), (&json!(M), &json!(false), &json!(true), &state["rev"]));
    assert_eq!(v["ledger"]["to_check"], tool(&app, "payroll_issues", json!({}))["to_check"]);
    let text = v.to_string();
    let sums = sheet(&app, M).totals();
    assert!(!text.contains(&sums.net.to_string()) && !text.contains(&sums.pay.to_string()) && !text.contains("남지후"), "{text}");
    call(&app, "ledger.close", json!({ "month": M, "anyway": true }));
    assert_eq!((&call(&app, "glance", json!({}))["ledger"]["closed"], &call(&app, "glance", json!({}))["ledger"]["to_check"]), (&json!(true), &json!(0)));
}

#[test]
fn what_the_screen_no_longer_shows_is_not_changed_by_it() {
    let app = company("ko");
    let read = |text: &str| call(&app, "read", json!({ "month": M, "text": text }));
    read("이름,연장근로수당\n곽민재,8\n");
    let (key, id) = (draft(&app)["key"].clone(), draft(&app)["rows"][0]["id"].clone());
    call(&app, "draft.row", json!({ "month": M, "key": key, "id": id, "value": 7 }));
    read("이름,연장근로수당\n하윤슬,5\n");
    let was = draft(&app);
    for (method, more) in [("draft.row", json!({ "id": id, "value": 1 })), ("draft.apply", json!({})), ("draft.clear", json!({}))] {
        let mut args = more;
        (args["month"], args["key"]) = (json!(M), key.clone());
        assert_eq!(fails(&app, method, args), "error.draft_other", "{method}");
    }
    assert_eq!(draft(&app), was);
    // Terms of a month that were deleted meanwhile are not mixed into those of another.
    let base = item(&app, "base").to_string();
    let terms = |was: &str, since: &str| json!({ "staff": 3, "was": was, "since": since, "amounts": { base.clone(): 1 } });
    assert_eq!(fails(&app, "terms.save", terms("2026-10", "2026-12")), "error.no_terms");
}

#[test]
fn taking_back_after_other_columns_loses_no_row() {
    let app = company("ko");
    call(&app, "read", json!({ "month": M, "text": "이름,연장근로수당,메모\n곽민재,8,1\n없는이,3,2\n" }));
    call(&app, "draft.apply", json!({ "month": M }));
    let (over, bonus) = (item(&app, "overtime").to_string(), item(&app, "bonus").to_string());
    call(&app, "draft.columns", json!({ "month": M, "as": { "0": "name", "1": over, "2": bonus } }));
    let was = draft(&app)["rows"].as_array().unwrap().len();
    call(&app, "undo", json!({ "month": M }));
    assert_eq!((was, draft(&app)["rows"].as_array().unwrap().len()), (4, 4));
}

#[test]
fn a_card_for_one_table_does_not_throw_away_another() {
    let app = company("ko");
    let args = json!({ "action": "drop_waiting" });
    let read = |text: &str| call(&app, "read", json!({ "month": M, "text": text }));
    read("이름,연장근로수당\n곽민재,8\n");
    let card = tools::card(&app, "payroll_edit_ledger", &args, "ko").unwrap();
    read("이름,연장근로수당\n하윤슬,5\n");
    let was = draft(&app);
    assert!(tools::call(&app, "payroll_edit_ledger", &args, Some(&card["stamp"]), false).is_err());
    assert_eq!(draft(&app), was);
}

// ---------- late answers ----------

/// The model answers `with` only after `meanwhile` has run.
fn late(app: &Arc<App>, what: &str, args: Value, with: Value, meanwhile: impl FnOnce()) -> Value {
    let (asked, go) = (Arc::new(Barrier::new(2)), Arc::new(Barrier::new(2)));
    let (a, b, first) = (asked.clone(), go.clone(), AtomicBool::new(true));
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        if first.swap(false, Ordering::SeqCst) {
            a.wait();
            b.wait();
        }
        Ok(json!({ "value": with.clone() }))
    }));
    call(app, what, args);
    asked.wait();
    meanwhile();
    go.wait();
    for _ in 0..500 {
        let job = app.job(what, Some(M));
        if job["busy"] != true {
            return job;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("still at it");
}

fn entries(app: &App) -> Value {
    json!({ "entries": [{ "name": "곽민재", "staff": 3, "item": item(app, "overtime"), "value": 8, "quote": "곽민재 8시간" }] })
}

fn draft(app: &App) -> Value {
    call(app, "state", json!({ "month": M }))["ledger"]["draft"].clone()
}

#[test]
fn a_late_reading_leaves_what_was_put_there_meanwhile() {
    let app = company("ko");
    let args = json!({ "month": M, "text": "곽민재 8시간" });
    call(&app, "read", json!({ "month": M, "text": "이름,연장근로수당\n하윤슬,5\n" }));
    let id = draft(&app)["rows"][0]["id"].clone();
    let job = late(&app, "read", args.clone(), entries(&app), || drop(call(&app, "draft.row", json!({ "month": M, "id": id, "value": 6 }))));
    assert_eq!((&job["error"], &draft(&app)["rows"][0]["staff"], &draft(&app)["rows"][0]["value"]), (&json!("error.read_late"), &json!(2), &json!(6)));
    // Untouched, it takes the place of what was there when it began.
    let job = late(&app, "read", args, entries(&app), || ());
    assert_eq!((job, &draft(&app)["rows"][0]["staff"]), (Value::Null, &json!(3)));
}

#[test]
fn a_late_reading_does_not_go_into_a_ledger_made_anew() {
    let app = company("ko");
    let args = json!({ "month": M, "text": "곽민재 8시간" });
    let job = late(&app, "read", args.clone(), entries(&app), || {
        approved(&app, "payroll_edit_ledger", json!({ "action": "delete_ledger", "month": M }));
        call(&app, "ledger.new", json!({ "month": M }));
    });
    assert_eq!((job, draft(&app)), (Value::Null, Value::Null));
    let job = late(&app, "read", args, entries(&app), || {
        call(&app, "ledger.delete", json!({ "month": M }));
        call(&app, "ledger.new", json!({ "month": M }));
    });
    assert_eq!((job, draft(&app)), (Value::Null, Value::Null));
}

#[test]
fn a_late_text_leaves_what_the_person_wrote_meanwhile() {
    let app = company("ko");
    let review = || call(&app, "state", json!({ "month": M }))["ledger"]["review"].clone();
    let said = json!({ "title": "새 제목", "body": "새 본문", "reasons": [] });
    late(&app, "review", json!({ "month": M }), said.clone(), || ());
    let job = late(&app, "review", json!({ "month": M }), said, || drop(call(&app, "review.save", json!({ "month": M, "body": "내가 고친 글" }))));
    assert_eq!((&job["error"], &review()["body"]), (&json!("error.review_late"), &json!("내가 고친 글")));
    assert!(fails(&app, "review.save", json!({ "month": "2026-10", "body": "글" })).starts_with("error."));
}
