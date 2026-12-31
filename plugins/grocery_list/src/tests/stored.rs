use super::*;
use rusqlite::Connection;

/// What 0.1.2 left behind, as it is in the file: things to buy, purchases with a hidden one, a changed aisle and an open note.
const STORED: &str = r#"
INSERT INTO items (id, name, key, qty, note, mark, aisle, dish, state, added_at, bought_on, bought_at, hidden, sample, rev) VALUES
  (1, '우유', '우유', '2개', '저지방', 'must', 'dairy', '', 'to_buy', 1, NULL, NULL, 0, 0, 3),
  (2, '반창고', '반창고', '', '', '', 'c1', '', 'to_buy', 2, NULL, NULL, 0, 0, 1),
  (3, '전구', '전구', '1개', '', '', 'household', '', 'bought', 3, '2026-12-08', 1796698800000, 1, 0, 2),
  (4, '전구', '전구', '1개', '', '', 'household', '', 'bought', 4, '2026-12-15', 1797303600000, 0, 0, 1),
  (5, '전구', '전구', '2개', '', '', 'household', '', 'bought', 5, '2026-12-22', 1797908400000, 0, 0, 1);
INSERT INTO things (key, name, aisle, aisle_by, never, rest_until, sample, rev) VALUES
  ('우유', '우유', NULL, NULL, 0, NULL, 0, 1), ('반창고', '반창고', 'c1', 'user', 0, NULL, 0, 2),
  ('전구', '전구', 'household', 'ai', 0, NULL, 0, 1), ('껌', '껌', NULL, NULL, 1, NULL, 0, 1);
INSERT INTO aisles (id, name, pos) VALUES ('c1', '약국', 0);
UPDATE aisles SET name = '고양이' WHERE id = 'pet';
INSERT INTO undo (batch, at, data) VALUES ('old', 1, '{"items":[{"id":2,"was":null,"rev":1}],"things":[],"draft":null}');
INSERT INTO settings (key, value) VALUES ('lang', '"ko"'), ('config', '{"model":"auto"}'), ('rev', '12'), ('aisle_seq', '1'), ('draft', '{"text":"김치찌개","preview":null}');
PRAGMA user_version = 1;
"#;

#[test]
fn what_an_earlier_version_kept_is_still_there() {
    let app = App::test("ko");
    let file = app.env().db;
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let old = Connection::open(&file).unwrap();
    old.execute_batch(include_str!("../../migrations/0001_init.sql")).unwrap();
    old.execute_batch(STORED).unwrap();
    drop(old);
    let s = state(&app);
    assert_eq!((listed(&app), &s["rev"], &s["draft"]["text"]), (vec!["반창고".to_string(), "우유 2개 (저지방) must".into()], &json!(12), &json!("김치찌개")));
    assert_eq!((column(&s["bought"], "name"), &s["bought"][0]["times"], column(&s["due"], "name"), column(&s["never"], "name")), (vec!["전구".to_string()], &json!(3), vec!["전구".to_string()], vec!["껌".to_string()]));
    assert_eq!((&s["aisles"][0]["name"], column(&s["aisles"], "name").contains(&"고양이".to_string())), (&json!("약국"), true));
    let december = call(&app, BOUGHT, json!({ "month": "2026-12" }));
    assert_eq!(column(&december["result"]["rows"], "id"), ["3:2026-12-08", "4:2026-12-15", "5:2026-12-22"]);
    assert_eq!(call(&app, "undo", json!({ "batch": "old" })), json!({ "n": 1, "kept": 0 }));
    assert_eq!(listed(&app), ["우유 2개 (저지방) must"]);
}
