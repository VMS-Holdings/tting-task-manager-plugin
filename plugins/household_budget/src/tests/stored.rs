use super::*;
use crate::db;
use rusqlite::Connection;

#[test]
fn a_file_of_the_first_version_keeps_its_entries() {
    let dir = std::env::temp_dir().join(format!("household-budget-old-{}", crate::ledger::batch()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("old.sqlite");
    let old = Connection::open(&file).unwrap();
    old.execute_batch(include_str!("../../migrations/0001_init.sql")).unwrap();
    old.execute_batch(
        "INSERT INTO entries (kind, date, amount, category, memo, batch, created_at, updated_at) VALUES ('expense', '2026-12-10', 17000, 'culture', '무비나무', 'b', 1, 1);
         INSERT INTO budgets (target, amount) VALUES ('total', 100000); PRAGMA user_version = 1;",
    )
    .unwrap();
    drop(old);
    for _ in 0..2 {
        let c = db::open(&file).unwrap();
        let count = |sql: &str| db::count(&c, sql, []).unwrap();
        assert_eq!((count("PRAGMA user_version"), count("SELECT sum(amount) FROM entries"), count("SELECT amount FROM budgets"), count("SELECT count(*) FROM offers")), (2, 17_000, 100_000, 0));
    }
}

/// What 0.1.4 left behind, as it is in the file: a payment taken as an entry, one put aside, and one told apart.
const STORED: &str = r#"
INSERT INTO settings (key, value) VALUES ('lang', '"ko"'), ('currency', '"KRW"'), ('rev', '12'), ('draft', '{"text":"점심 9000원","preview":null}'),
  ('offers.subscriptions', '{"2026-12":{"read_on":"2026-12-27","rows":[{"amount":17000,"currency":"KRW","date":"2026-12-10","id":"1:2026-12-10","name":"무비나무"},{"amount":8900,"currency":"KRW","date":"2026-12-12","id":"2:2026-12-12","name":"소리숲"}]}}'),
  ('offers.quotes_invoices', '{"2026-12":{"read_on":"2026-12-27","rows":[{"amount":500000,"currency":"KRW","date":"2026-12-15","id":"4-99","name":"가나상사"}]}}');
INSERT INTO entries (id, kind, date, time, amount, category, method, memo, sample, batch, created_at, updated_at) VALUES
  (1, 'expense', '2026-12-10', NULL, 17000, 'culture', 'card', '영화 구독', 0, 'a', 1, 1),
  (2, 'expense', '2026-12-28', '12:10', 9000, 'food', NULL, '점심', 0, 'b', 2, 2),
  (3, 'income', '2026-12-14', NULL, 500000, 'side', 'bank', '입금', 0, 'c', 3, 3),
  (4, 'expense', '2026-12-27', NULL, 6000, 'grocery', NULL, '우유, 계란', 0, 'd', 4, 4);
INSERT INTO budgets (target, amount, sample) VALUES ('total', 100000, 0), ('food', 20000, 0);
INSERT INTO learned (kind, memo, category) VALUES ('expense', '별 카페', 'culture');
INSERT INTO looks (month, body, print) VALUES ('2026-12', '{"by":"model","cards":[{"fact":"pace_ok","kind":"pace_ok","category":null,"memo":null,"nums":{"forecast":35000,"budget":100000,"left":65000},"sentence":"예산 안에서 잘 쓰고 있어요.","group":null,"action":null}]}', 'x');
INSERT INTO offers (plugin, row, entry_id, mark) VALUES ('subscriptions', '1:2026-12-10', 1, NULL), ('subscriptions', '2:2026-12-12', NULL, 'done'),
  ('quotes_invoices', '4-99', NULL, 'apart'), ('grocery_list', '1:2026-12-27', 4, NULL), ('grocery_list', '2:2026-12-27', 4, NULL), ('grocery_list', '3:2026-12-26', NULL, 'done');
"#;

fn earlier() -> Arc<App> {
    let app = App::test("ko", TODAY);
    let c = app.db().unwrap();
    c.execute_batch(STORED).unwrap();
    app
}

#[test]
fn what_an_earlier_version_kept_is_still_there() {
    let app = earlier();
    let s = state(&app, "2026-12");
    assert_eq!((&s["month"]["spend"], &s["month"]["income"], &s["currency"], &s["draft"]["text"], &s["rev"]), (&json!(32_000), &json!(500_000), &json!("KRW"), &json!("점심 9000원"), &json!(12)));
    assert_eq!((&s["month"]["bars"][0]["left"], &s["look"]["cards"][0]["sentence"]), (&json!(68_000), &json!("예산 안에서 잘 쓰고 있어요.")));
    assert_eq!(names(&s["offers"]), ["가나상사"], "from the answers kept last");
    let month = tool(&app, "household_budget_month", json!({})).unwrap();
    assert_eq!(month["on_screen"], json!({ "cards": [{ "fact": "pace_ok", "sentence": "예산 안에서 잘 쓰고 있어요.", "group": null }], "outdated": true }));
    assert_eq!(tool(&app, "household_budget_learned", json!({})).unwrap()["memos"], json!([{ "memo": "별 카페", "kind": "expense", "category": "culture" }]));
}

/// The calls of the other plugins have new names. Their rows have the ids of before.
#[test]
fn an_offer_settled_before_the_update_does_not_come_back() {
    let app = earlier();
    others(&app, &[
        (SUBS, json!([due("1:2026-12-10", "무비나무", 17_000), due("2:2026-12-12", "소리숲", 8_900), due("3:2026-12-20", "구름서랍", 2_900)])),
        (QUOTES, json!([{ "id": "4-99", "name": "가나상사", "date": "2026-12-15", "amount": 500_000, "currency": "KRW" }])),
        (GROCERY, json!([thing(1, "12-27", "우유"), thing(2, "12-27", "계란"), thing(3, "12-26", "두부")])),
    ]);
    let o = offers(&app);
    assert_eq!(names(&o), ["구름서랍", "가나상사"], "only the new one, and the one nobody settled");
    assert_eq!(offer_of(&o, "가나상사")["twin"], Value::Null, "told apart from the entry before");
    assert_eq!((&o["planned"]["count"], &o["planned"]["written"]), (&json!(1), &json!(1)));
    call(&app, "offers.mark", json!({ "offers": [{ "plugin": SUBS, "rows": ["2:2026-12-12"] }], "mark": "open" }));
    assert!(names(&offers(&app)).contains(&"소리숲"), "what was put aside can still be brought back");
}
