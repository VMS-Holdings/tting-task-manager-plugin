use super::*;
use crate::db;

/// What 0.1.4 left behind, as it is in the file: one of each state, a rate, a text with its rows, and a look at what to cancel.
const STORED: &str = r#"
INSERT INTO settings (key, value) VALUES ('lang', '"ko"'), ('config', '{"model":"auto"}'), ('currency', '"KRW"'), ('rev', '12'), ('last_id', '9'),
  ('draft', '{"text":"12/04 무비나무 17,000","preview":{"by":"rules","rows":[],"missed":[],"rest":["12/04 무비나무 17,000"]}}'),
  ('review', '{"by":"model","lang":"ko","groups":[{"ids":[1,2],"job":"영상 보기","sentence":"둘 다 영상을 봐요."}],"sentences":[],"seen":[1,2,3]}');
INSERT INTO subs (id, name, note, category, amount, currency, every, unit, anchor, anchor_day, trial, autorenew, status, kept_on, to_cancel_on, cancelled_on, usage, was_amount, url, remind, reminded_for, sample, batch, created_at, updated_at) VALUES
  (1, '무비나무', '가족', 'video', 17000, 'KRW', 1, 'month', '2026-10-31', 31, 0, 1, 'active', NULL, NULL, NULL, 'often', 13500, 'https://movie.example/stop', 7, '2026-11-30', 0, 'a', 1, 1),
  (2, '온플레이', '', 'video', 10900, 'KRW', 1, 'month', '2027-01-12', 12, 0, 1, 'active', NULL, NULL, NULL, NULL, NULL, '', 7, NULL, 0, 'a', 1, 1),
  (3, '그림 도구', '', 'work', 1250, 'USD', 1, 'month', '2027-01-05', 5, 0, 1, 'to_cancel', NULL, '2026-12-20', NULL, NULL, NULL, '', 0, NULL, 0, 'b', 1, 1),
  (4, '튼튼헬스', '', 'fitness', 55000, 'KRW', 1, 'month', '2026-10-01', 1, 0, 1, 'cancelled', NULL, NULL, '2026-10-20', 'rarely', NULL, '', 7, NULL, 0, 'b', 1, 1);
INSERT INTO rates (currency, micro) VALUES ('USD', 1400000000);
"#;

#[test]
fn what_an_earlier_version_kept_is_still_there() {
    let dir = std::env::temp_dir().join(format!("subscriptions-old-{}", subs::batch()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("old.sqlite");
    let old = rusqlite::Connection::open(&file).unwrap();
    old.execute_batch(include_str!("../../migrations/0001_init.sql")).unwrap();
    old.execute_batch(STORED).unwrap();
    old.pragma_update(None, "user_version", 1).unwrap();
    drop(old);
    let app = new();
    app.handle("activate", &json!({ "host": { "data_dir": dir, "db_path": file, "lang": "ko" } })).unwrap();
    call(&app, "clock.set", json!({ "today": TODAY }));
    let s = state(&app);
    assert_eq!((&s["rev"], &s["currency"], &s["draft"]["text"], &s["draft"]["preview"]["rest"][0]), (&json!(12), &json!("KRW"), &json!("12/04 무비나무 17,000"), &json!("12/04 무비나무 17,000")));
    assert_eq!((&s["top"]["month"], &s["saved"], &s["rates"][0]["rate"]), (&json!(45_400), &json!({ "year": 660_000, "so_far": 110_000 }), &json!("1400")));
    let movie = sub(&s, "무비나무");
    assert_eq!((&movie["next"], &movie["usage"], &movie["was_amount"], &movie["note"], &movie["url"]), (&json!("2026-12-31"), &json!("often"), &json!(13_500), &json!("가족"), &json!("https://movie.example/stop")));
    assert_eq!((&s["review"]["cards"][0]["job"], &s["review"]["cards"][0]["sentence"]), (&json!("영상 보기"), &json!("둘 다 영상을 봐요.")));
    let january = call(&app, "subscriptions_month_payments", json!({ "month": "2027-01" }))["result"]["rows"].clone();
    assert_eq!(january.as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect::<Vec<_>>(), ["3:2027-01-05", "2:2027-01-12", "1:2027-01-31"]);
    assert_eq!(db::count(&db::open(&file).unwrap(), "SELECT count(*) FROM subs WHERE batch IN ('a', 'b')", []).unwrap(), 4);
    assert_eq!(one(&app, json!({ "name": "새것", "amount": 1 })), 10, "an id is never used again");
}
