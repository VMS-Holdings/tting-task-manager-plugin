use super::*;
use crate::{db, tools};
use rusqlite::Connection;

/// What 0.1.3 left behind, as it is in the file.
const STORED: &str = r#"
INSERT INTO settings (key, value) VALUES ('lang', '"ko"'), ('config', '{"model":"auto"}'), ('currency', '"KRW"'), ('hide', 'true'), ('rev', '41'), ('changes', '7'), ('sample_offer', 'null'),
  ('draft', '{"text":"별빛전자 3주","preview":null}'),
  ('budget', '[{"from":"2026-11-21","to":"2026-12-28","currency":"KRW","income":3200000,"expense":2450000,"entries":9,"read_on":"2026-12-28"}]');
INSERT INTO items (id, kind, name, place, memo, currency, mode, amount, qty, avg, price, cost, value, rate, end_date, checked_on, existing, closed_on, closed_value, sample, created_at, updated_at) VALUES
  (1, 'cash', '정기예금', '구름은행', '만기에 옮기기', 'KRW', NULL, 5000000, NULL, NULL, NULL, NULL, NULL, '3.2', '2027-01-20', '2026-12-28', 0, NULL, NULL, 0, 1, 2),
  (3, 'invest', 'ETF', '새벽증권', '', 'USD', 'units', NULL, '2.5', '400.123456', '468.5', NULL, NULL, NULL, NULL, '2026-12-28', 1, NULL, NULL, 0, 1, 2),
  (4, 'invest', '펀드', '', '', 'KRW', 'total', NULL, NULL, NULL, NULL, 1000000, 900000, NULL, NULL, '2026-11-20', 0, '2026-12-28', 900000, 0, 1, 2),
  (5, 'loan', '전세대출', '', '', 'KRW', NULL, 2000000, NULL, NULL, NULL, NULL, NULL, '4.2', NULL, '2026-12-28', 0, NULL, NULL, 0, 1, 2);
INSERT INTO rates (currency, value, set_on, sample) VALUES ('USD', '1400.5', '2026-12-28', 0);
INSERT INTO records (date, rates) VALUES ('2026-11-20', '{"USD":"1380"}'), ('2026-12-28', '{"USD":"1400.5"}');
INSERT INTO record_items (date, item_id, mode, amount, qty, avg, price, cost, value) VALUES
  ('2026-11-20', 1, NULL, 4000000, NULL, NULL, NULL, NULL, NULL), ('2026-11-20', 4, 'total', NULL, NULL, NULL, NULL, 1000000, 900000), ('2026-11-20', 5, NULL, 2000000, NULL, NULL, NULL, NULL, NULL),
  ('2026-12-28', 1, NULL, 5000000, NULL, NULL, NULL, NULL, NULL), ('2026-12-28', 3, 'units', NULL, '2.5', '400.123456', '468.5', NULL, NULL), ('2026-12-28', 5, NULL, 2000000, NULL, NULL, NULL, NULL, NULL);
INSERT INTO looks (a, b, body, print) VALUES ('2026-11-20', '2026-12-28', '{"by":"model","headline":"모은 돈으로 늘었어요","cards":[]}', 'x');
"#;

#[test]
fn what_an_earlier_version_kept_is_still_there() {
    let app = App::test("ko", TODAY);
    let file = app.db().unwrap().path().unwrap().to_string();
    std::fs::remove_file(&file).unwrap();
    let c = Connection::open(&file).unwrap();
    c.execute_batch(include_str!("../../migrations/0001_init.sql")).unwrap();
    c.execute_batch(STORED).unwrap();
    c.pragma_update(None, "user_version", 1).unwrap();
    drop(c);

    let s = state(&app);
    assert_eq!((&s["sum"]["net"], &s["hide"], &s["base"], &s["draft"]["text"], &s["look"]["headline"]), (&json!(5_000_000 + 1_640_336 - 2_000_000), &json!(true), &json!("KRW"), &json!("별빛전자 3주"), &json!("모은 돈으로 늘었어요")));
    assert_eq!((s["items"].as_array().unwrap().len(), &s["closed"][0]["name"], &s["records"][0]["net"]), (3, &json!("펀드"), &json!(2_900_000)));
    assert_eq!((&item(&app, "ETF")["boxes"]["avg"], &item(&app, "정기예금")["memo"], &item(&app, "정기예금")["days_left"]), (&json!("400.123456"), &json!("만기에 옮기기"), &json!(22)));
    let kept = |sql: &str| db::all(&app.db().unwrap(), sql, [], |r| r.get::<_, String>(0)).unwrap();
    assert_eq!(kept("SELECT value FROM settings WHERE key = 'budget'").len(), 1);

    let ch = tools::call(&app, "net_worth_changes", &json!({}), None, false).unwrap()["result"].clone();
    assert_eq!((&ch["household_budget"]["left"], &ch["household_budget"]["read_on"]), (&json!(750_000), &json!("2026-12-28")), "the answer kept before still stands in");
    call(&app, "item.save", json!({ "id": 1, "item": { "name": "정기예금", "boxes": { "amount": "6,000,000", "rate": "3.2", "end_date": "2027-01-20" } } }));
    assert_eq!((net(&app), state(&app)["records"].as_array().unwrap().len()), (5_640_336, 3));
}
