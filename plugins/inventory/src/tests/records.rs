use super::*;

fn afters(app: &App, id: i64) -> Vec<Value> {
    let mut all: Vec<Value> = call(app, "item.get", json!({ "id": id }))["moves"].as_array().unwrap().iter().map(|m| m["after"].clone()).collect();
    all.reverse();
    all
}

#[test]
fn adds_up_in_the_order_of_time() {
    let app = App::test("ko");
    let id = old_item(&app, "컵", 20);
    let now = clock::now();
    let put = |kind: &str, qty: i64, ago: i64| call(&app, "tx.save", with(sheet(kind, id, json!(qty)), json!({ "at": now - ago * DAY })));
    put("in", 10, 9);
    let fix = put("adjust", 7, 7)["id"].clone();
    put("out", 2, 5);
    assert_eq!(afters(&app, id), [json!(10), json!(7), json!(5)]);
    put("in", 5, 8);
    assert_eq!(afters(&app, id), [json!(10), json!(15), json!(12), json!(10)]);
    let seen = call(&app, "tx.get", json!({ "id": fix }));
    assert_eq!((&seen["lines"][0]["qty"], &seen["lines"][0]["delta"]), (&json!(12), &json!(-3)));
    let saved = call(&app, "tx.save", with(sheet("adjust", id, json!(8)), json!({ "id": fix, "version": 1 })));
    assert_eq!((&saved["lines"][0]["before"], &saved["lines"][0]["after"]), (&json!(15), &json!(8)));
    assert_eq!(stock(&app, id), 6);
}

#[test]
fn keeps_decimals_exact() {
    let app = App::test("ko");
    let id = item(&app, "끈", json!(1));
    record(&app, "out", id, json!(0.2));
    assert_eq!(stock(&app, id), json!(0.8));
    record(&app, "out", id, json!(0.1));
    assert_eq!(stock(&app, id), json!(0.7));
    let id = item(&app, "줄", json!(0));
    assert_eq!(call(&app, "item.get", json!({ "id": id }))["moves"], json!([]));
    for _ in 0..3 {
        record(&app, "in", id, json!(0.1));
    }
    assert_eq!(stock(&app, id), json!(0.3));
    record(&app, "adjust", id, json!(0.3));
    assert_eq!(call(&app, "item.get", json!({ "id": id }))["moves"][0]["delta"], 0);
}

#[test]
fn asks_before_more_goes_out_than_there_is() {
    let app = App::test("ko");
    let id = item(&app, "컵", json!(48));
    let check = |qty: i64| call(&app, "tx.check", sheet("out", id, json!(qty)))["lines"][0].clone();
    assert_eq!((check(48)["over"].clone(), check(49)["over"].clone(), check(49)["after"].clone()), (json!(false), json!(true), json!(-1)));
    let asked = call(&app, "tx.save", sheet("out", id, json!(49)));
    assert_eq!(asked, json!({ "ask": "over", "items": [{ "id": id, "name": "컵", "have": 48, "after": -1 }] }));
    assert_eq!(stock(&app, id), 48);
    let out = record(&app, "out", id, json!(48));
    // Its own 48 do not count against it.
    let check = call(&app, "tx.check", with(sheet("out", id, json!(48)), json!({ "tx": out })));
    assert_eq!((&check["lines"][0]["over"], &check["lines"][0]["now"]), (&json!(false), &json!(0)));
    assert_eq!(call(&app, "tx.check", sheet("out", id, json!(1)))["lines"][0]["over"], true);
    call(&app, "tx.save", with(sheet("out", id, json!(2)), json!({ "over_ok": true })));
    assert_eq!(stock(&app, id), -2);
}

#[test]
fn a_past_day_also_looks_at_the_stock_now() {
    let app = App::test("ko");
    let id = old_item(&app, "컵", 20);
    let now = clock::now();
    call(&app, "tx.save", with(sheet("in", id, json!(10)), json!({ "at": now - 9 * DAY })));
    call(&app, "tx.save", with(sheet("out", id, json!(8)), json!({ "at": now - DAY })));
    let line = call(&app, "tx.check", with(sheet("out", id, json!(5)), json!({ "at": now - 5 * DAY })))["lines"][0].clone();
    assert_eq!((&line["before"], &line["now"], &line["over"]), (&json!(10), &json!(2), &json!(true)));
}

#[test]
fn one_press_is_one_record() {
    let app = App::test("ko");
    let id = item(&app, "컵", json!(0));
    let s = with(sheet("in", id, json!(5)), json!({ "token": "a" }));
    let first = call(&app, "tx.save", s.clone());
    assert_eq!(call(&app, "tx.save", s)["id"], first["id"]);
    assert_eq!(stock(&app, id), 5);
    let edit = with(sheet("in", id, json!(6)), json!({ "token": "b", "id": first["id"], "version": 1 }));
    call(&app, "tx.save", edit.clone());
    assert_eq!(call(&app, "tx.save", edit)["id"], first["id"]);
    assert_eq!(call(&app, "tx.get", json!({ "id": first["id"] }))["version"], 2);
}

#[test]
fn keeps_versions_and_goes_back() {
    let app = App::test("ko");
    let (a, b) = (item(&app, "컵", json!(10)), item(&app, "솔", json!(10)));
    let id = record(&app, "out", a, json!(3));
    let edit = json!({ "id": id, "version": 1, "lines": [{ "item": b, "qty": 4 }], "memo": "#급함", "files": [] });
    assert_eq!(call(&app, "tx.save", with(edit.clone(), json!({ "version": 9 }))), json!({ "conflict": "changed" }));
    call(&app, "tx.save", edit);
    assert_eq!((stock(&app, a), stock(&app, b)), (json!(10), json!(6)));
    let old = call(&app, "tx.get", json!({ "id": id, "version": 1 }));
    assert_eq!((&old["lines"][0]["qty"], &old["lines"][0]["before"], &old["latest"]), (&json!(3), &Value::Null, &json!(2)));
    assert_eq!(call(&app, "tx.revert", json!({ "id": id, "version": 1, "current": 1 })), json!({ "conflict": "changed" }));
    assert_eq!(call(&app, "tx.revert", json!({ "id": id, "version": 1, "current": 2 })), json!({ "version": 3 }));
    assert_eq!((stock(&app, a), stock(&app, b)), (json!(7), json!(10)));
    assert_eq!(call(&app, "tx.delete", json!({ "id": id, "version": 3, "reason": "잘못" })), json!({ "n": 1 }));
    assert_eq!(stock(&app, a), 10);
    assert_eq!(call(&app, "tx.delete", json!({ "id": id, "version": 3 })), json!({ "conflict": "gone" }));
    let count = |filter: Value| call(&app, "tx.list", json!({ "filter": filter, "sort": "at", "limit": 50, "offset": 0 }))["total"].clone();
    assert_eq!((count(json!({ "kinds": ["out"] })), count(json!({ "changed": ["deleted"] })), count(json!({ "changed": ["edited"] }))), (json!(0), json!(1), json!(0)));
}

#[test]
fn asks_when_the_stock_moved_under_a_count() {
    let app = App::test("ko");
    let id = item(&app, "컵", json!(19));
    record(&app, "in", id, json!(6));
    let count = json!({ "kind": "adjust", "lines": [{ "item": id, "qty": 17, "seen": 19 }] });
    assert_eq!(call(&app, "tx.save", count.clone()), json!({ "ask": "moved", "items": [{ "id": id, "name": "컵", "seen": 19, "now": 25, "qty": 17 }] }));
    let saved = call(&app, "tx.save", with(count, json!({ "moved_ok": true })));
    assert_eq!((&saved["total"], &saved["lines"][0]["before"]), (&json!(0), &json!(25)));
    assert_eq!(stock(&app, id), 17);
}

#[test]
fn finishes_drafts_all_or_none_and_once() {
    let app = App::test("ko");
    let id = item(&app, "컵", json!(5));
    let draft = |qty: Value| call(&app, "draft.save", sheet("out", id, qty))["id"].as_i64().unwrap();
    let (a, b, c) = (draft(json!(3)), draft(json!(3)), draft(Value::Null));
    assert_eq!(stock(&app, id), 5);
    assert_eq!(call(&app, "state", json!({}))["counts"]["drafts"]["out"], 3);
    assert_eq!(call(&app, "drafts.finish", json!({ "ids": [a, c] })), json!({ "blocked": [{ "draft": c, "why": "no_qty" }] }));
    // Each fits alone, but not both.
    assert_eq!(call(&app, "drafts.finish", json!({ "ids": [a, b] }))["ask"], "over");
    assert_eq!(stock(&app, id), 5);
    let made = call(&app, "tx.save", with(sheet("out", id, json!(3)), json!({ "draft": a, "token": "x" })));
    assert_eq!(call(&app, "tx.save", with(sheet("out", id, json!(3)), json!({ "draft": a, "token": "y" }))), json!({ "already": made["id"] }));
    assert_eq!(call(&app, "drafts.finish", json!({ "ids": [b], "over_ok": true }))["n"], 1);
    assert_eq!(stock(&app, id), -1);
    let saved = call(&app, "draft.save", with(sheet("out", id, json!(1)), json!({ "id": c, "rev": 1 })));
    assert_eq!(saved["rev"], 2);
    assert_eq!(call(&app, "draft.save", with(sheet("out", id, json!(1)), json!({ "id": c, "rev": 1 }))), json!({ "conflict": "changed" }));
    let empty = call(&app, "draft.save", json!({ "kind": "in", "lines": [] }))["id"].clone();
    assert_eq!(call(&app, "drafts.finish", json!({ "ids": [empty] }))["blocked"][0]["why"], "empty");
    assert_eq!(call(&app, "draft.save", with(sheet("in", id, json!(1)), json!({ "id": 999 }))), json!({ "conflict": "gone" }));
}

#[test]
fn keeps_deleted_items_out_of_new_records() {
    let app = App::test("ko");
    let id = item(&app, "컵", json!(5));
    let tx = record(&app, "in", id, json!(1));
    call(&app, "items.delete", json!({ "ids": [id] }));
    assert_eq!(call(&app, "tx.save", sheet("in", id, json!(1))), json!({ "blocked": "item_gone", "items": ["컵"] }));
    assert_eq!(call(&app, "tx.save", with(sheet("in", id, json!(2)), json!({ "id": tx, "version": 1 })))["n"], 1);
    assert_eq!(call(&app, "tx.get", json!({ "id": tx }))["lines"][0]["item"]["gone"], true);
}

#[test]
fn refuses_what_a_field_cannot_hold() {
    let app = App::test("ko");
    let id = item(&app, "컵", json!(5));
    for (kind, qty, key) in [("in", json!(0), "bad.qty"), ("out", json!(-1), "bad.qty"), ("adjust", json!(-1), "bad.new_qty"), ("in", json!(1.00001), "bad.qty"), ("in", json!(1_000_000_000), "bad.too_big")] {
        assert_eq!(wrong(&app, "tx.save", sheet(kind, id, qty)), key);
    }
    assert_eq!(wrong(&app, "tx.save", with(sheet("in", id, json!(1)), json!({ "at": clock::now() + 60_000 }))), "bad.future");
    assert_eq!(wrong(&app, "tx.save", with(sheet("in", id, json!(1)), json!({ "memo": "가".repeat(2001) }))), "bad.memo_long");
    assert_eq!(call(&app, "tx.save", sheet("adjust", id, json!(0)))["n"], 1);
}

#[test]
fn says_what_is_low_from_now_on() {
    let app = App::test("ko");
    let id = item(&app, "컵", json!(12));
    call(&app, "safety.save", json!({ "rows": [{ "id": id, "safety": 10, "seen": null }] }));
    assert_eq!(call(&app, "tx.save", sheet("out", id, json!(2)))["newly_low"], json!(["컵"]));
    assert_eq!(call(&app, "tx.save", sheet("out", id, json!(1)))["newly_low"], json!([]));
}

#[test]
fn sums_up_a_period() {
    let app = App::test("ko");
    let id = old_item(&app, "컵", 30);
    let today = clock::day(clock::now());
    let day = |ago: u64| clock::start(clock::before(today, ago));
    let put = |kind: &str, qty: i64, at: i64| call(&app, "tx.save", with(sheet(kind, id, json!(qty)), json!({ "at": at })));
    put("in", 9085, day(10));
    put("in", 25, day(5));
    put("out", 178, day(4) + 1000);
    put("adjust", 8868, day(3) - 1);
    // Midnight belongs to the new day, which is outside.
    put("out", 1, day(3));
    let all = call(&app, "summary", json!({ "from": day(5), "to": day(3) }));
    let row = &all["rows"][0];
    assert_eq!([&row["in"], &row["out"], &row["adjust"], &row["end"]], [&json!(25), &json!(178), &json!(-64), &json!(8868)]);
    assert_eq!(all["days"].as_array().unwrap().iter().map(|d| (d["day"].as_str().unwrap().to_string(), d["total"]["end"].clone())).collect::<Vec<_>>(), [(clock::before(today, 4).to_string(), json!(8868)), (clock::before(today, 5).to_string(), json!(9110))]);
    assert_eq!(call(&app, "summary", json!({ "from": null, "to": null }))["total"]["end"], 8867);
    assert_eq!(call(&app, "summary", json!({ "from": day(2), "to": null }))["rows"], json!([]));
}

#[test]
fn answers_fast_with_many_items() {
    let app = App::test("ko");
    app.quietly(clock::now(), |cx| {
        cx.c.execute_batch(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 5000) INSERT INTO items (name, sku, safety, created_at) SELECT 'item ' || i, 'S' || i, 50000, 1 FROM n;
            WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 20000) INSERT INTO txs (kind, at, memo, created_at, updated_at) SELECT 'in', i, '#a b', i, i FROM n;
            INSERT INTO tx_lines SELECT id, id % 5000 + 1, 0, 10000 FROM txs;
            INSERT INTO item_values SELECT i.id, a.id, 'v' || (i.id % 7) FROM items i, attrs a;",
        )?;
        Ok(())
    })
    .unwrap();
    let start = std::time::Instant::now();
    let s = call(&app, "state", json!({}));
    let took = start.elapsed();
    eprintln!("state: {took:?}");
    assert_eq!((s["items"].as_array().unwrap().len(), &s["counts"]["low"]), (5000, &json!(5000)));
    assert!(took.as_millis() < if cfg!(debug_assertions) { 3000 } else { 300 }, "{took:?}");
}
