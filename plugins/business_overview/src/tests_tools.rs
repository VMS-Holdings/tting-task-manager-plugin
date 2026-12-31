//! What the assistant is told it can do, and that a call does that and nothing else.
use crate::app::{App, METHODS};
use crate::contract::{self, EDIT_AMOUNTS, EDIT_FROM, EDIT_OWED, EDIT_STOCK, EDIT_TODOS, LOOK, OVERVIEW, PROFIT, SAMPLE, SETTINGS, STOCK, TODOS};
use crate::rpc::lock;
use crate::{db, tools};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::sync::Arc;

const TODAY: &str = "2026-12-29";
const M: &str = "2026-10";

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn tool(app: &App, name: &str, args: Value) -> Result<Value, String> {
    tools::call(app, name, &args, None, false).map_err(|e| e.1)
}

fn allowed(app: &App, name: &str, args: Value) -> Value {
    let card = tools::card(app, name, &args, "ko").unwrap_or_else(|e| panic!("{args}: {e:?}"));
    tools::call(app, name, &args, Some(&card["stamp"]), false).unwrap_or_else(|e| panic!("{args}: {e:?}"))
}

fn state(app: &App) -> Value {
    call(app, "state", json!({ "month": M }))
}

fn sample() -> Arc<App> {
    let app = App::test("ko", TODAY);
    call(&app, "sample.load", json!({}));
    app
}

fn texts(v: &Value) -> BTreeSet<String> {
    v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()
}

#[test]
fn the_screen_can_do_nothing_the_assistant_is_not_told_about() {
    let all = contract::all();
    let covered: BTreeSet<String> = all["tools"].as_array().unwrap().iter().flat_map(|t| texts(&t["covers"])).collect();
    let left: BTreeSet<String> = all["left_out"].as_object().unwrap().keys().cloned().collect();
    assert_eq!(covered.intersection(&left).count(), 0);
    assert_eq!(covered.union(&left).cloned().collect::<BTreeSet<_>>(), METHODS.iter().map(|m| m.to_string()).collect());
    assert_eq!(all["asks"], json!(["draft.drop", "month.delete", "receivable.delete", "sample.clear", "stock.delete", "todo.delete"]));
    let app = App::test("en", TODAY);
    let tables: Vec<String> = db::all(&app.db().unwrap(), "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'", [], |r| r.get(0)).unwrap();
    assert_eq!(all["data"].as_object().unwrap().keys().cloned().collect::<BTreeSet<_>>(), tables.into_iter().collect());
}

/// Some assistants send every argument there is, null for those they do not mean.
#[test]
fn null_is_an_argument_that_was_not_given() {
    let app = sample();
    for t in contract::list(false) {
        let (name, acts) = (t["name"].as_str().unwrap(), &t["inputSchema"]["properties"]["action"]["enum"]);
        let mut args: Map<String, Value> = t["inputSchema"]["properties"].as_object().unwrap().keys().map(|k| (k.clone(), Value::Null)).collect();
        if acts.is_null() {
            if name != LOOK {
                assert_eq!(tool(&app, name, args.into()), tool(&app, name, json!({})), "{name}");
            }
            continue;
        }
        for act in acts.as_array().unwrap() {
            args.insert("action".into(), act.clone());
            let bare = json!({ "action": act });
            let said = |args: &Value| tools::card(&app, name, args, "en").map(|c| c["rows"].clone()).map_err(|e| e.1);
            assert_eq!(said(&args.clone().into()), said(&bare), "{name} {act}");
        }
    }
    assert_eq!(tool(&app, OVERVIEW, Value::Null), tool(&app, OVERVIEW, json!({})));
    let product = state(&app)["stock"]["rows"][0]["name"].clone();
    let safety = || state(&app)["stock"]["rows"][0]["safety"].clone();
    let before = safety();
    tool(&app, EDIT_STOCK, json!({ "action": "set_items", "items": [{ "name": product, "not_stock": false }], "month": null })).unwrap();
    assert_eq!(safety(), before);
    tool(&app, EDIT_STOCK, json!({ "action": "set_items", "items": [{ "name": product, "safety_stock": null }] })).unwrap();
    assert!(!before.is_null() && safety().is_null(), "here null has a meaning");
}

#[test]
fn what_nobody_reads_is_refused() {
    let app = sample();
    let rev = || call(&app, "rev", json!({}))["rev"].clone();
    let before = rev();
    for (name, args, says) in [
        (PROFIT, json!({ "group": "sale" }), "must be one of: sales, purchase"),
        (STOCK, json!({ "only": "lows" }), "must be one of: low, check"),
        (STOCK, json!({ "customer": "가" }), "takes no `customer`"),
        (TODOS, json!({ "open": true }), "takes no `open`"),
        (EDIT_AMOUNTS, json!({ "action": "delete_month", "month": M, "group": "sales" }), "takes no `group`"),
        (EDIT_AMOUNTS, json!({ "action": "put_amounts", "month": M, "people": 7.5 }), "`people` must be of type integer"),
        (EDIT_AMOUNTS, json!({ "action": "put_amounts", "month": M, "group": "sales", "lines": [{ "name": "가", "amount": 1, "tax": 1 }] }), "`lines[0]` takes no `tax`"),
        (EDIT_OWED, json!({ "action": "edit_line", "name": "가", "amount": 3 }), "takes no `amount`"),
        (EDIT_OWED, json!({ "action": "put_stock", "products": [] }), "`action` of business_overview_edit_receivables must be one of"),
        (EDIT_STOCK, json!({ "action": "delete", "month": M, "names": [] }), "`names` must hold 1 or more"),
        (EDIT_TODOS, json!({ "action": "add_todos", "todos": [{ "title": "가", "done": true }] }), "takes no `done`"),
        (EDIT_TODOS, json!({ "action": "update_todos", "todos": [{ "title": "가" }] }), "needs its `id`"),
        (EDIT_TODOS, json!({ "action": "keep_look", "month": M, "n": 0 }), "`n` must be 1 or more"),
        (EDIT_FROM, json!({ "action": "keep_own", "month": M, "value": "purchase", "on": true }), "must be one of: sales, receivables"),
        (SETTINGS, json!({ "action": "change_settings", "old_days": 400 }), "must be from 30 to 365"),
        (SAMPLE, json!({ "action": "load_sample", "month": M }), "takes no `month`"),
    ] {
        let said = tool(&app, name, args.clone()).unwrap_err();
        assert!(said.contains(says), "{args}: {said}");
    }
    assert_eq!(rev(), before);
}

#[test]
fn puts_right_a_day_a_mark_and_a_month() {
    let app = sample();
    let said = tool(&app, EDIT_OWED, json!({ "action": "set_as_of", "month": M, "as_of": "2026-10-30" })).unwrap();
    assert_eq!((&said["result"]["before"], &state(&app)["receivables"]["as_of"], &state(&app)["stock"]["as_of"]), (&json!("2026-10-31"), &json!("2026-10-30"), &json!("2026-10-31")));
    assert!(tool(&app, EDIT_OWED, json!({ "action": "set_as_of", "month": M, "as_of": "2026-10-01" })).unwrap_err().contains("`oldest`"));
    assert!(tool(&app, EDIT_STOCK, json!({ "action": "set_as_of", "month": M, "as_of": "2026-11-01" })).is_err());
    assert!(tool(&app, EDIT_STOCK, json!({ "action": "set_as_of", "month": "2026-12", "as_of": "2026-12-01" })).unwrap_err().contains("has no stock"));

    let none = |on: bool| tool(&app, EDIT_AMOUNTS, json!({ "action": "put_amounts", "month": "2026-12", "group": "cogs", "none": on }));
    let missing = || call(&app, "state", json!({ "month": "2026-12" }))["profit"]["missing"].to_string();
    none(true).unwrap();
    assert!(!missing().contains("cogs"));
    none(false).unwrap();
    assert!(missing().contains("cogs"));

    allowed(&app, EDIT_AMOUNTS, json!({ "action": "delete_month", "month": M }));
    let s = state(&app);
    assert!(!texts(&s["months"]).contains(M) && s["receivables"]["as_of"].is_null() && s["stock"]["as_of"].is_null());
}

#[test]
fn todos_say_how_many_there_are_and_change_what_is_given() {
    let app = App::test("ko", TODAY);
    for n in 0..303 {
        call(&app, "todo.add", json!({ "title": format!("할 일 {n}"), "body": "", "month": M }));
    }
    let seen = tool(&app, TODOS, json!({})).unwrap();
    assert_eq!((&seen["result"]["all"], seen["result"]["todos"].as_array().unwrap().len()), (&json!(303), 300));
    assert_eq!(seen["summary"], "303 to-dos, 303 open. Only the first 300 are listed.");
    let id = seen["result"]["todos"][0]["id"].clone();
    tool(&app, EDIT_TODOS, json!({ "action": "update_todos", "todos": [{ "id": id, "month": "2026-09" }] })).unwrap();
    let now = tool(&app, TODOS, json!({})).unwrap()["result"]["todos"][0].clone();
    assert_eq!((&now["month"], &now["title"], &now["done"]), (&json!("2026-09"), &json!("할 일 302"), &json!(false)));
    assert!(tool(&app, EDIT_TODOS, json!({ "action": "update_todos", "todos": [{ "id": id }] })).unwrap_err().contains("nothing to change"));
}

#[test]
fn the_sample_leaves_the_text_a_person_is_writing() {
    let app = App::test("ko", TODAY);
    call(&app, "draft.save", json!({ "text": "우리 회사 11월 매출 1,200만 원", "csv": false }));
    let said = tool(&app, SAMPLE, json!({ "action": "load_sample" })).unwrap();
    assert!(said["summary"].as_str().unwrap().contains("left out"), "{said}");
    let s = state(&app);
    assert_eq!((&s["draft"]["text"], &s["sample"]["on"]), (&json!("우리 회사 11월 매출 1,200만 원"), &json!(true)));
    let empty = App::test("ko", TODAY);
    tool(&empty, SAMPLE, json!({ "action": "load_sample" })).unwrap();
    assert_eq!(state(&empty)["draft"]["sample"], true);
}

/// Something stands out in the month, and the model finds one thing to do.
fn looks(app: &App, meanwhile: impl Fn() + Send + Sync + 'static) {
    let answer = json!({ "summary": "매출이 줄었어요.", "acts": [{ "signals": ["s1"], "title": "거래처에 전화하기", "why": "매출이 줄었어요.", "do": "전화하세요." }] });
    tool(app, EDIT_AMOUNTS, json!({ "action": "put_amounts", "month": M, "group": "other", "lines": [{ "name": "행사", "amount": 90_000_000 }], "merge": true })).unwrap();
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        meanwhile();
        Ok(json!({ "value": answer }))
    }));
}

#[test]
fn a_thing_to_do_of_a_look_is_kept_once() {
    let app = sample();
    looks(&app, || {});
    let seen = tool(&app, LOOK, json!({ "month": M })).unwrap();
    assert_eq!(seen["result"]["acts"][0]["title"], "거래처에 전화하기");
    let keep = json!({ "action": "keep_look", "month": M, "n": 1 });
    tool(&app, EDIT_TODOS, keep.clone()).unwrap();
    assert!(tool(&app, EDIT_TODOS, keep).unwrap_err().contains("already"));
    assert!(tool(&app, EDIT_TODOS, json!({ "action": "keep_look", "month": M, "n": 2 })).unwrap_err().contains("has 1 things"));
    let s = state(&app);
    assert_eq!((s["todos"].as_array().unwrap().len(), &s["look"]["acts"][0]["kept"]), (1, &json!(true)));
    assert_eq!(tool(&app, OVERVIEW, json!({ "month": M })).unwrap()["result"]["last_look"]["acts"][0]["kept"], true);
}

#[test]
fn a_month_with_no_sales_is_looked_at() {
    let app = App::test("ko", TODAY);
    let put = |more: Value| tool(&app, EDIT_AMOUNTS, more).unwrap();
    put(json!({ "action": "put_amounts", "month": "2026-09", "group": "sales", "lines": [{ "name": "의자", "amount": 9_000_000 }] }));
    put(json!({ "action": "put_amounts", "month": M, "group": "sales", "none": true }));
    *lock(&app.host.stand_in) = Some(Arc::new(|_| Ok(json!({ "value": { "summary": "매출이 없어요.", "acts": [{ "signals": ["s1"], "title": "거래처에 전화하기", "why": "매출이 없어요.", "do": "전화하세요." }] } }))));
    let seen = tool(&app, LOOK, json!({ "month": M })).unwrap();
    assert_eq!(seen["result"]["acts"][0]["title"], "거래처에 전화하기", "{seen}");
    assert_eq!(state(&app)["look"]["summary"], "매출이 없어요.");
    allowed(&app, EDIT_AMOUNTS, json!({ "action": "delete_month", "month": M }));
    assert_eq!(db::count(&app.db().unwrap(), "SELECT count(*) FROM looks", []).unwrap(), 0);
}

#[test]
fn a_look_does_not_come_back_to_a_month_deleted_meanwhile() {
    let app = sample();
    let other = Arc::downgrade(&app);
    looks(&app, move || drop(call(&other.upgrade().unwrap(), "sample.clear", json!({}))));
    assert!(tool(&app, LOOK, json!({ "month": M })).unwrap_err().contains("deleted meanwhile"));
    assert_eq!(db::count(&app.db().unwrap(), "SELECT count(*) FROM looks", []).unwrap(), 0);
}
