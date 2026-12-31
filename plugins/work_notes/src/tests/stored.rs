use super::*;
use rusqlite::Connection;

/// What 0.1.5 left behind, as it is in the file.
const STORED: &str = r##"
INSERT INTO settings (key, value) VALUES ('lang', '"ko"'), ('config', '{"model":"auto"}'), ('rev', '41'), ('trash_order', '[4,3]'),
  ('view', '{"tab":"tasks","notes":{"layout":"board","kind":["meeting"],"tag":[],"person":[],"period":"all","sort":null},"tasks":{"layout":"table","status":[],"owner":["준호"],"due":"all","sort":{"by":"due","desc":true}}}'),
  ('draft', '{"text":"쓰다 만 글","preview":null}');
INSERT INTO sources (id, text, same) VALUES (1, '회의 가격 결정', '회의 가격 결정');
INSERT INTO notes (id, title, kind, date, people, tags, summary, body, links, source_id, sample, batch, created_at, updated_at, trashed_on) VALUES
  (1, '가격 회의', 'meeting', '2026-12-20', '["민지","준호"]', '["선물세트"]', '정했다', '# 정한 것
- 가격', '[[],[1]]', 1, 0, 'a', 1, 2, NULL),
  (2, '예시', 'memo', '2026-12-21', '[]', '[]', '', '', '[]', NULL, 1, 'b', 1, 1, NULL),
  (3, '먼저 버린 것', 'log', '2026-12-01', '[]', '[]', '', '본문', '[]', NULL, 0, 'c', 1, 1, '2026-12-28'),
  (4, '나중에 버린 것', 'log', '2026-12-01', '[]', '[]', '', '', '[]', NULL, 0, 'c', 1, 1, '2026-12-28');
INSERT INTO tasks (id, note_id, text, status, owner, due, sample, batch, created_at, updated_at) VALUES
  (1, 1, '견적 받기', 'doing', '준호', '2026-12-30', 0, 'a', 1, 1), (2, NULL, '전화하기', 'todo', '', NULL, 0, 'd', 1, 1), (3, 3, '버린 일', 'todo', '', '2026-12-29', 0, 'c', 1, 1);
"##;

#[test]
fn what_an_earlier_version_kept_is_still_there() {
    let app = App::test("ko", TODAY);
    let file = app.db().unwrap().path().unwrap().to_string();
    std::fs::remove_file(&file).unwrap();
    let c = Connection::open(&file).unwrap();
    c.execute_batch(include_str!("../../migrations/0001_init.sql")).unwrap();
    c.execute_batch(&STORED.replace("\\n", "\n")).unwrap();
    c.pragma_update(None, "user_version", 1).unwrap();
    drop(c);
    let s = state(&app);
    assert_eq!((&s["rev"], &s["draft"]["text"], &s["trash"], &s["sample"]["notes"]), (&json!(41), &json!("쓰다 만 글"), &json!(2), &json!(1)));
    assert_eq!((&s["view"]["tab"], &s["view"]["notes"]["layout"], all(&s["tasks"]["rows"], "text")), (&json!("tasks"), &json!("board"), vec![json!("견적 받기")]));
    let n = call(&app, "note.get", json!({ "id": 1 }));
    assert_eq!((&n["body"], &n["source"], &n["links"], &n["people"], &n["items"][0]["due"]), (&json!("# 정한 것\n- 가격"), &json!("회의 가격 결정"), &json!([[], [1]]), &json!(["민지", "준호"]), &json!("2026-12-30")));
    assert_eq!(all(&call(&app, "trash.list", json!({}))["rows"], "id"), [3, 4], "the last one thrown away first");
    assert_eq!(call(&app, "work_notes_due_tasks", json!({}))["result"]["tasks"], json!([{ "id": 1, "text": "견적 받기", "due": "2026-12-30" }]));
}
