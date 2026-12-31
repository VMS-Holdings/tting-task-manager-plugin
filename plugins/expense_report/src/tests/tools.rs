use super::{PNG, add, app, call, change, expense, find, report, rev, state, wait};
use crate::app::{App, METHODS};
use crate::mcp::Server;
use crate::tools::{self, *};
use serde_json::{Value, json};

fn tool(app: &App, name: &str, args: Value) -> Value {
    tools::call(app, name, &args, None, false).unwrap_or_else(|e| panic!("{name} {args}: {e:?}"))["result"].clone()
}

fn refused(app: &App, name: &str, args: Value) -> String {
    tools::call(app, name, &args, None, false).expect_err(&format!("{name} {args}")).1
}

fn card(app: &App, name: &str, args: &Value) -> Value {
    tools::card(app, name, args, "ko").unwrap_or_else(|e| panic!("{name} {args}: {e:?}"))
}

fn allowed(app: &App, name: &str, args: &Value, stamp: &Value) -> Result<Value, String> {
    tools::call(app, name, args, Some(stamp), false).map_err(|e| e.1)
}

/// Shows the card and says yes to it. Gives the card.
fn agreed(app: &App, name: &str, args: Value) -> Value {
    let c = card(app, name, &args);
    let rows = c["rows"].as_array().unwrap();
    assert!(!rows.is_empty() && !c.to_string().contains("card.") && !c.to_string().contains("card_field."), "{c}");
    allowed(app, name, &args, &c["stamp"]).unwrap_or_else(|e| panic!("{name} {args}: {e}"));
    c
}

fn names(tools: &[Value]) -> Vec<&str> {
    tools.iter().map(|t| t["name"].as_str().unwrap()).collect()
}

#[test]
fn one_tool_for_one_kind_of_thing() {
    let all = tools::list(false);
    assert_eq!(all.len(), 26);
    assert!(all.iter().all(|t| t["description"].as_str().unwrap().is_ascii() && t["inputSchema"]["additionalProperties"] == false));
    let outside = tools::list(true);
    let left: Vec<&str> = names(&all).into_iter().filter(|n| !names(&outside).contains(n)).collect();
    assert_eq!(left, [EDIT_PERSON, EDIT_CARD, EDIT_FORM, SETTINGS]);
    assert!(outside.iter().all(|t| t.get("ask").is_none() && t.get("covers").is_none() && !t["description"].as_str().unwrap().contains("on a card")));
    let edit = outside.iter().find(|t| t["name"] == EDIT_EXPENSE).unwrap();
    assert!(!edit["inputSchema"]["properties"]["action"]["enum"].as_array().unwrap().contains(&json!("split")));
}

#[test]
fn every_method_and_every_table_is_told() {
    let told = tools::contract();
    let all = tools::list(false);
    let covered: Vec<&str> = all.iter().flat_map(|t| t["covers"].as_array().unwrap()).filter_map(Value::as_str).collect();
    let left = told["left_out"].as_object().unwrap();
    for m in METHODS {
        assert!(covered.contains(&m) != left.contains_key(m), "{m} is in a tool or in left_out, and not in both");
    }
    assert!(covered.iter().copied().chain(left.keys().map(String::as_str)).chain(told["asks"].as_array().unwrap().iter().filter_map(Value::as_str)).all(|m| METHODS.contains(&m)));
    let app = app();
    state(&app);
    let c = app.db().unwrap();
    let tables = crate::db::all(&c, "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'", [], |r| r.get::<_, String>(0)).unwrap();
    let data = told["data"].as_object().unwrap();
    assert!(tables.iter().all(|t| data.contains_key(t)) && tables.len() == data.len());
    for t in data.values().flat_map(|d| [&d["reads"], &d["changes"]]).flat_map(|l| l.as_array().unwrap()) {
        assert!(names(&all).contains(&t.as_str().unwrap()), "{t}");
    }
}

#[test]
fn an_assistant_adds_and_finds() {
    let app = app();
    let added = tool(&app, EDIT_EXPENSE, json!({ "action": "add", "rows": [{ "amount": 9_900, "shop": "가온상회", "date": "2026-12-01", "method": "cash", "memo": "펜" }] }));
    let id = added["ids"][0].as_i64().unwrap();
    assert_eq!(expense(&app, id)["source"], "ai");
    let bad = refused(&app, EDIT_EXPENSE, json!({ "action": "add", "rows": [{ "amount": 1, "shop": "a", "date": "2026-12-01", "method": "cash" }, { "amount": 1, "shop": "", "date": "2026-12-01", "method": "cash" }] }));
    assert!(bad.starts_with("Row 2") && state(&app)["expenses"].as_array().unwrap().len() == 1, "{bad}");
    tool(&app, EDIT_LINE, json!({ "action": "add", "rows": [{ "amount": 5_000, "shop": "나루", "date": "2026-12-01", "last4": "1234", "approval_no": "7", "supply": 4_545, "vat": 455, "deductible": true, "remark": "비고" }] }));
    let found = tool(&app, LINES, json!({ "state": "open", "last4": "1234" }));
    let l = &found["lines"][0];
    assert_eq!((&found["count"], &l["total"], &l["supply"], &l["vat"], &l["deductible"], &l["remark"]), (&json!(1), &json!(5_000), &json!(4_545), &json!(455), &json!(true), &json!("비고")));
    tool(&app, EDIT_LINE, json!({ "action": "convert", "ids": [l["id"]] }));
    assert_eq!(tool(&app, EXPENSES, json!({ "text": "가온" }))["count"], 1);
    assert_eq!(tool(&app, EXPENSES, json!({ "from": "2026-12-02" }))["count"], 0);
    assert_eq!(tool(&app, EXPENSES, json!({ "skip": 1 }))["expenses"].as_array().unwrap().len(), 1);
    let old = rev(&app, "expenses", id);
    tool(&app, EDIT_EXPENSE, json!({ "action": "update", "id": id, "rev": old, "fields": { "memo": "연필" } }));
    let late = tool(&app, EDIT_EXPENSE, json!({ "action": "update", "id": id, "rev": old, "fields": { "memo": "공책" } }));
    assert_eq!((&late["changed"], &late["now"]["memo"], &expense(&app, id)["memo"]), (&json!(false), &json!("연필"), &json!("연필")));
    let r = tool(&app, EDIT_REPORT, json!({ "action": "create", "expenses": [id], "title": "제목" }))["id"].clone();
    let got = tool(&app, REPORTS, json!({ "id": r }));
    assert_eq!((&got["history"][0]["who"], &got["expenses"][0]["id"], &got["blocks"]), (&json!("ai"), &json!(id), &json!([])));
    assert_eq!(tool(&app, REPORTS, json!({ "text": "제목", "state": "draft" }))["count"], 1);
}

#[test]
fn says_what_is_wrong_and_changes_nothing() {
    let app = app();
    call(&app, "sample.load", json!({}));
    let s = state(&app);
    let (e, mine) = (find(&s, "expenses", "shop", "구름메모 구독"), find(&s, "reports", "title", "내 경비"));
    let row = json!({ "amount": 1, "shop": "a", "date": "2026-12-01", "method": "cash" });
    let with = |k: &str, v: Value| {
        let mut r = row.clone();
        r[k] = v;
        json!({ "action": "add", "rows": [row, r] })
    };
    let line = json!({ "amount": 1, "shop": "a", "date": "2026-12-01", "category": 1 });
    for (name, args, says) in [
        (EDIT_EXPENSE, json!({ "action": "purge" }), "`action` must be one of: add, update"),
        (EDIT_EXPENSE, json!({ "action": "trash", "id": 1, "ids": [1] }), "There is no `id`"),
        (EDIT_EXPENSE, json!({ "action": "trash", "ids": ["1"] }), "`ids[0]` must be a whole number"),
        (EDIT_EXPENSE, json!({ "action": "trash", "ids": [] }), "must hold at least 1"),
        (EDIT_EXPENSE, with("approval_no", json!("1")), "There is no `rows[1].approval_no`"),
        (EDIT_EXPENSE, with("amount", json!("1")), "`rows[1].amount` must be a whole number"),
        (EDIT_EXPENSE, with("memo", Value::Null), "`rows[1].memo` must be a text"),
        (EDIT_EXPENSE, with("refund", json!("false")), "`rows[1].refund` must be true or false"),
        (EDIT_EXPENSE, with("method", json!("card")), "`rows[1].method` must be one of"),
        (EDIT_EXPENSE, json!({ "action": "update_many", "ids": [e["id"]], "fields": { "shop": "a" } }), "There is no `fields.shop`"),
        (EDIT_EXPENSE, json!({ "action": "update", "id": e["id"], "fields": {} }), "`rev` is missing"),
        (EDIT_EXPENSE, json!({ "action": "split", "id": e["id"], "rev": e["rev"], "rows": [{ "amount": 1, "memo": "a" }] }), "There is no `rows[0].memo`"),
        (EDIT_LINE, json!({ "action": "add", "rows": [line] }), "There is no `rows[0].category`"),
        (EDIT_RECEIPT, json!({ "action": "attach", "receipt": 1 }), "one of the two"),
        (EDIT_RECEIPT, json!({ "action": "read_again", "receipt": 99 }), "error.gone"),
        (EDIT_REPORT, json!({ "action": "update", "id": mine["id"], "rev": mine["rev"], "extra": { "99": "a" } }), "no extra field 99"),
        (EDIT_REPORT, json!({ "action": "update", "id": mine["id"], "rev": mine["rev"], "fields": {} }), "There is no `fields`"),
        (EDIT_REPORT, json!({ "action": "mark_fine", "expense": e["id"], "fine": "yes" }), "`fine` must be true or false"),
        (EDIT_CATEGORY, json!({ "action": "order", "ids": [999] }), "999 is not among"),
        (EDIT_FIELD, json!({ "action": "order", "ids": [999] }), "999 is not among"),
        (EDIT_SHOP_RULE, json!({ "action": "save", "shop": "a", "id": 99, "memo": "b" }), "No rule 99"),
        (SAMPLE, json!({ "action": "load", "all": true }), "There is no `all`"),
        (EXPENSES, json!({ "states": "draft" }), "There is no `states`"),
        (EXPENSES, json!({ "from": "2026-13-01" }), "must be a day"),
        (EXPENSES, json!({ "id": e["id"], "state": "draft" }), "`id` goes alone"),
        (REPORTS, json!({ "state": "returned" }), "`state` must be one of"),
        (CATEGORIES, json!({ "person": 1 }), "go with `usage`"),
        (JOURNAL, json!({ "report": 99 }), "No report 99"),
        (EXPORT_TOOL, json!({ "what": ["ledger"] }), "no \"ledger\""),
        (EXPORT_TOOL, json!({}), "Give `what` or `files`"),
        (EDIT_CATEGORY, json!({ "action": "delete", "id": 1 }), "needs the user's approval"),
    ] {
        let told = refused(&app, name, args.clone());
        assert!(told.contains(says), "{name} {args}: {told}");
    }
    let refuses = |name: &str, args: Value, says: &str| {
        let told = tools::card(&app, name, &args, "ko").unwrap_err().1;
        assert!(told.contains(says), "{name} {args}: {told}");
    };
    refuses(EDIT_CARD, json!({ "action": "save", "last4": "12345", "fields": { "name": "a" } }), "four digits");
    refuses(EDIT_FORM, json!({ "action": "add", "fields": { "unit": "expense", "name": "a", "columns": ["total"] } }), "no column `total`");
    refuses(EDIT_CATEGORY, json!({ "action": "update", "id": 1, "rev": 1, "fields": { "parent": 2 } }), "There is no `fields.parent`");
    refuses(SETTINGS, json!({ "action": "set_rules", "rev": 1, "rules": { "max": { "on": "true" } } }), "`rules.max.on` must be true or false");
    refuses(SETTINGS, json!({ "action": "set_books" }), "change nothing");
    refuses(EDIT_REPORT, json!({ "action": "detach_file", "id": mine["id"], "file": "x" }), "no such file");
    refuses(EDIT_EXPENSE, json!({ "action": "trash", "ids": [e["id"]] }), "needs no approval");
    assert_eq!(state(&app)["rev"], s["rev"]);
}

#[test]
fn a_card_and_then_the_work() {
    let app = app();
    call(&app, "sample.load", json!({}));
    let s = state(&app);
    let r = find(&s, "reports", "title", "회의·이동 경비")["id"].clone();
    let args = json!({ "action": "approve", "ids": [r] });
    let c = card(&app, EDIT_REPORT, &args);
    let text = c.to_string();
    assert!(text.contains("89,100원") && text.contains("회의·이동 경비") && c["title"] == "지출결의서 승인", "{text}");
    assert_eq!(find(&state(&app), "reports", "id", r.clone())["state"], "review");
    assert_eq!(state(&app)["rev"], s["rev"]);
    // Read in one language, worked in another.
    assert_eq!(tools::card(&app, EDIT_REPORT, &args, "fr").unwrap()["stamp"], c["stamp"]);
    assert!(allowed(&app, EDIT_REPORT, &args, &Value::Null).is_err());
    let e = find(&s, "expenses", "report", r.clone())["id"].as_i64().unwrap();
    change(&app, e, json!({ "memo": "바뀜" }));
    assert!(allowed(&app, EDIT_REPORT, &args, &c["stamp"]).unwrap_err().contains("no longer"));
    assert_eq!(find(&state(&app), "reports", "id", r.clone())["state"], "review");
    agreed(&app, EDIT_REPORT, args);
    assert_eq!(find(&state(&app), "reports", "id", r.clone())["state"], "approved");
    let outside = tools::call(&app, EDIT_REPORT, &json!({ "action": "reopen", "id": r }), Some(&json!("x")), true);
    assert!(outside.unwrap_err().1.contains("inside the app"));
}

#[test]
fn cards_for_every_kind_of_change() {
    let app = app();
    call(&app, "sample.load", json!({}));
    let s = state(&app);
    let find_id = |list: &str, key: &str, v: &str| find(&s, list, key, v)["id"].clone();
    let last = |list: &str| state(&app)[list].as_array().unwrap().iter().map(|x| x["id"].as_i64().unwrap()).max().unwrap();
    let c = find(&s, "categories", "full", "회의비");
    let shown = agreed(&app, EDIT_CATEGORY, json!({ "action": "update", "id": c["id"], "rev": c["rev"], "fields": { "limit": 9_000 } }));
    assert_eq!(shown["rows"], json!([{ "label": "회의비: 한도 금액", "value": "8,000 → 9,000" }]));
    assert!(tools::card(&app, EDIT_CATEGORY, &json!({ "action": "update", "id": c["id"], "rev": c["rev"], "fields": { "limit": 1 } }), "ko").is_err());
    agreed(&app, EDIT_CATEGORY, json!({ "action": "add", "fields": { "name": "다과", "parent": c["id"] } }));
    agreed(&app, SETTINGS, json!({ "action": "set_rules", "rev": s["policy"]["rev"], "rules": { "max": { "on": true, "amount": 1_000 } } }));
    agreed(&app, SETTINGS, json!({ "action": "set_accounts", "accounts": { "corp": { "code": "777" } } }));
    agreed(&app, SETTINGS, json!({ "action": "set_books", "vat_rate": 7, "title_form": "{month} 경비" }));
    let shown = agreed(&app, EDIT_PERSON, json!({ "action": "add", "fields": { "name": "새사람", "inside": false } }));
    assert_eq!(shown["rows"], json!([{ "label": "새사람: 이름", "value": "(없음) → 새사람" }]));
    let shown = agreed(&app, EDIT_PERSON, json!({ "action": "update", "id": last("people"), "fields": { "name": "새 사람" } }));
    assert_eq!(shown["rows"], json!([{ "label": "새사람: 이름", "value": "새사람 → 새 사람" }]));
    agreed(&app, EDIT_FIELD, json!({ "action": "add", "fields": { "label": "부서", "kind": "text" } }));
    agreed(&app, EDIT_FIELD, json!({ "action": "update", "id": last("fields"), "fields": { "required": true } }));
    agreed(&app, EDIT_FIELD, json!({ "action": "delete", "id": last("fields") }));
    agreed(&app, EDIT_FORM, json!({ "action": "add", "fields": { "unit": "report", "name": "짧게", "columns": ["title"] } }));
    agreed(&app, EDIT_FORM, json!({ "action": "update", "id": last("forms"), "fields": { "columns": ["title", "total"] } }));
    agreed(&app, EDIT_FORM, json!({ "action": "delete", "id": last("forms") }));
    agreed(&app, EDIT_CARD, json!({ "action": "save", "last4": "5555", "fields": { "name": "새 카드" } }));
    tool(&app, EDIT_SHOP_RULE, json!({ "action": "save", "shop": "가온", "memo": "펜" }));
    agreed(&app, EDIT_SHOP_RULE, json!({ "action": "delete", "id": last("rules") }));
    let id = find_id("expenses", "shop", "구름메모 구독").as_i64().unwrap();
    agreed(&app, EDIT_EXPENSE, json!({ "action": "split", "id": id, "rev": rev(&app, "expenses", id), "rows": [{ "amount": 9_000 }] }));
    let books: Vec<Value> = s["expenses"].as_array().unwrap().iter().filter(|e| e["shop"] == "푸른서점").map(|e| e["id"].clone()).collect();
    agreed(&app, EDIT_EXPENSE, json!({ "action": "merge", "a": books[0], "b": books[1] }));
    let mine = find_id("reports", "title", "내 경비");
    agreed(&app, EDIT_REPORT, json!({ "action": "submit", "id": mine }));
    let part = find(&state(&app), "reports", "id", mine.clone())["expenses"][0].clone();
    agreed(&app, EDIT_REPORT, json!({ "action": "return_part", "id": mine, "ids": [part], "reason": "다시" }));
    agreed(&app, EDIT_REPORT, json!({ "action": "recall", "id": mine }));
    agreed(&app, EDIT_REPORT, json!({ "action": "delete", "ids": [mine] }));
    call(&app, "expense.trash", json!({ "ids": [id] }));
    agreed(&app, EDIT_EXPENSE, json!({ "action": "delete", "ids": [id] }));
    agreed(&app, EDIT_LINE, json!({ "action": "delete", "ids": [find_id("lines", "shop", "다온주유소")] }));
    agreed(&app, EDIT_CATEGORY, json!({ "action": "delete", "id": find_id("categories", "full", "식대비") }));
    agreed(&app, EDIT_PERSON, json!({ "action": "delete", "id": find_id("people", "name", "한여울") }));
    agreed(&app, EDIT_CARD, json!({ "action": "delete", "last4": "5555" }));
    agreed(&app, SAMPLE, json!({ "action": "clear" }));
    assert_eq!(state(&app)["sample"], false);
}

#[test]
fn a_card_deletes_no_file() {
    let app = app();
    let id = add(&app, json!({}));
    let picture = json!([{ "name": "a.png", "b64": PNG }]);
    let files = call(&app, "receipt.attach", json!({ "expense": id, "files": [picture[0], picture[0]] }))["receipts"].clone();
    let there = |file: &Value| app.env().data.join("files").join(file.as_str().unwrap()).exists();
    let detach = json!({ "action": "detach", "expense": id, "file": files[0] });
    card(&app, EDIT_RECEIPT, &detach);
    assert!(there(&files[0]));
    agreed(&app, EDIT_RECEIPT, detach);
    assert!(!there(&files[0]) && there(&files[1]));
    call(&app, "expense.trash", json!({ "ids": [id] }));
    let args = json!({ "action": "delete", "ids": [id] });
    let c = card(&app, EDIT_EXPENSE, &args);
    assert_eq!(call(&app, "file.get", json!({ "id": files[1] }))["b64"], PNG);
    allowed(&app, EDIT_EXPENSE, &args, &c["stamp"]).unwrap();
    assert!(!there(&files[1]));
    let r = report(&app, &[]);
    call(&app, "report.attach", json!({ "id": r, "files": picture }));
    let file = tool(&app, REPORTS, json!({ "id": r }))["report"]["files"][0]["id"].clone();
    let shown = agreed(&app, EDIT_REPORT, json!({ "action": "detach_file", "id": r, "file": file }));
    assert!(shown.to_string().contains("a.png") && !there(&file));
}

#[test]
fn a_receipt_is_placed_and_dropped() {
    let app = app();
    call(&app, "sample.load", json!({}));
    tool(&app, SAMPLE, json!({ "action": "read_receipt" }));
    wait(&app);
    let got = tool(&app, RECEIPTS, json!({}));
    let one = &got["receipts"][0];
    assert_eq!((&got["user_agreed"], &one["state"]), (&json!(false), &json!("matched")));
    let detail = tool(&app, EXPENSES, json!({ "id": one["expense"] }));
    assert_eq!((&detail["files"][0]["id"], &detail["files"][0]["type"]), (&one["file"], &json!("text/plain")));
    let c = app.db().unwrap();
    c.execute("UPDATE receipt_jobs SET state = 'ask', candidates = '[]'", []).unwrap();
    let to = find(&state(&app), "expenses", "shop", "구름메모 구독")["id"].clone();
    tool(&app, EDIT_RECEIPT, json!({ "action": "attach", "receipt": one["id"], "expense": to }));
    let detail = tool(&app, EXPENSES, json!({ "id": to }));
    assert_eq!((detail["files"].as_array().unwrap().len(), &detail["history"][0]["who"]), (1, &json!("ai")));
    agreed(&app, EDIT_RECEIPT, json!({ "action": "drop", "receipt": one["id"] }));
    assert_eq!((&tool(&app, RECEIPTS, json!({}))["receipts"], &tool(&app, EXPENSES, json!({ "id": to }))["files"][0]["id"]), (&json!([]), &one["file"]));
}

#[test]
fn everything_kept_can_be_read() {
    let app = app();
    call(&app, "sample.load", json!({}));
    let s = state(&app);
    let me = find(&s, "people", "me", true)["id"].clone();
    let status = tool(&app, STATUS, json!({}));
    assert_eq!((&status["me"]["id"], &status["rules"], &status["settings"]["accounts"], &status["open_lines"]), (&me, &s["policy"], &s["settings"]["accounts"], &json!(5)));
    let of = |state: &str| s["expenses"].as_array().unwrap().iter().filter(|e| e["state"] == state).map(|e| e["base"].as_i64().unwrap()).sum::<i64>();
    assert_eq!((&status["expenses"]["loose"]["sum"], &status["expenses"]["draft"]["sum"]), (&json!(of("loose")), &json!(of("draft"))));
    let review = find(&s, "reports", "state", "review");
    assert_eq!((&status["in_review"][0]["id"], &status["in_review"][0]["total"]), (&review["id"], &review["total"]));
    let taxi = find(&s, "categories", "limit_kind", "month");
    let used = tool(&app, CATEGORIES, json!({ "usage": taxi["id"], "on": status["today"] }));
    assert_eq!((&status["limits"][0]["category"], &status["limits"][0]["left"], &status["limits"][0]["limit"]), (&taxi["id"], &used["left"], &used["limit"]));
    assert_eq!(tool(&app, CATEGORIES, json!({}))["categories"], s["categories"]);
    assert_eq!(tool(&app, PEOPLE, json!({}))["people"], s["people"]);
    assert_eq!(tool(&app, CARDS, json!({}))["cards"].as_array().unwrap().len(), s["cards"].as_array().unwrap().len());
    assert_eq!((&tool(&app, FORMS, json!({}))["forms"], &tool(&app, FIELDS, json!({}))["fields"]), (&s["forms"], &s["fields"]));
    let journal = tool(&app, JOURNAL, json!({ "exported": "no" }));
    assert_eq!((&journal["debit"], &journal["count"]), (&journal["credit"], &json!(5)));
    let (a, b) = (add(&app, json!({})), add(&app, json!({})));
    tool(&app, EDIT_EXPENSE, json!({ "action": "not_same", "a": a, "b": b }));
    assert_eq!(tool(&app, EXPENSES, json!({ "id": b }))["not_same"], json!([a]));
    change(&app, b, json!({ "amount": 77_000 }));
    assert_eq!(tool(&app, EXPENSES, json!({ "id": b }))["not_same"], json!([]));
    let fine = json!({ "action": "mark_fine", "expense": review["expenses"][0], "fine": true });
    tool(&app, EDIT_REPORT, fine);
    assert_eq!(tool(&app, REPORTS, json!({ "id": review["id"] }))["review"]["items"][0]["fine"], true);
    let ids: Vec<Value> = s["categories"].as_array().unwrap().iter().filter(|c| c["parent"].is_null()).map(|c| c["id"].clone()).rev().collect();
    tool(&app, EDIT_CATEGORY, json!({ "action": "order", "ids": ids }));
    assert_eq!(state(&app)["categories"][0]["id"], ids[0]);
}

#[test]
fn an_assistant_exports() {
    let app = app();
    call(&app, "sample.load", json!({}));
    let picture = add(&app, json!({}));
    let file = call(&app, "receipt.attach", json!({ "expense": picture, "files": [{ "name": "a.png", "b64": PNG }] }))["receipts"][0].clone();
    let out = tools::call(&app, EXPORT_TOOL, &json!({ "what": ["journal", "categories"], "files": [file] }), None, false).unwrap();
    let files = out["files"].as_array().unwrap();
    assert!(files.len() == 3 && files.iter().all(|f| app.env().data.join(f.as_str().unwrap()).exists()), "{out}");
    assert_eq!(call(&app, "journal", json!({ "exported": "no" }))["n"], 0);
    assert!(refused(&app, EXPORT_TOOL, json!({ "what": ["journal"], "format": "pdf" })).contains("PDF button"));
    let server = Server(app.clone());
    let told = server.call(EXPORT_TOOL, &json!({ "what": ["categories"] }));
    assert!(told["content"][1]["text"].as_str().unwrap().contains(".csv") && told.get("isError").is_none(), "{told}");
    let review = tools::call(&app, "expense_report_review", &json!({}), None, false).unwrap();
    assert!(review["summary"].as_str().unwrap().starts_with("4 checked, 0 fine, 4 to look at."));
}
