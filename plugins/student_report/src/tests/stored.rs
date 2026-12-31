use super::*;
use crate::tools;
use rusqlite::Connection;

/// What 0.1.1 left behind, as it is in the file.
const STORED: &str = r#"
INSERT INTO settings (key, value) VALUES ('lang', '"ko"'), ('config', '{"model":"auto"}'), ('writer', '"한서진"'), ('rev', '41'),
  ('form', '{"id":null,"rev":0,"class_id":1,"class":"수학","name":"쓰던 리포트","start":"2026-12-01","end":"2026-12-30","with_marks":true,"with_scores":true,"with_average":true,"exams":[1],"opinion":"","writer":"한서진","done_at":null,"students":[{"row":null,"student_id":1,"name":"김하늘","on":true,"phrase":2,"touched":true,"opinion":"쓰던 글","draft":"","doubt":false,"files":[]}]}');
INSERT INTO classes (id, name, sample, at) VALUES (1, '수학', 0, 1);
INSERT INTO students (id, class_id, name, sample, at) VALUES (1, 1, '김하늘', 0, 1), (2, 1, '박도윤', 0, 1);
INSERT INTO marks (student_id, day, state, tag) VALUES (1, '2026-12-01', 'present', 'late'), (2, '2026-12-01', 'absent', '');
INSERT INTO exams (id, class_id, day, kind, name, graded, unit, full, items, scope, note, hidden, sample, rev, at) VALUES (1, 1, '2026-12-05', 'quiz', '쪽지', 1, 'count', 20, NULL, '["일차함수"]', '2단원', 0, 0, 3, 1);
INSERT INTO scores (exam_id, student_id, tenths, comment) VALUES (1, 1, 185, '꼼꼼해요'), (1, 2, 130, '');
INSERT INTO reports (id, class_id, class_name, name, start, end, with_marks, with_scores, with_average, opinion, writer, done_at, material, created_at, saved_at, sample, rev) VALUES
  (1, 1, '옛 수학', '11월', '2026-11-01', '2026-11-30', 1, 1, 1, '잘했어요', '한서진', 1764500000000, '{"students":[{"student_id":1,"row":1,"name":"김하늘","marks":{"present":9,"late":1,"makeup":0,"early":0,"absent":1},"took":[]}],"exams":[]}', 1, 2, 0, 4),
  (2, 1, '', '12월', '2026-12-01', '2026-12-30', 1, 1, 1, '', '한서진', NULL, NULL, 1, 2, 0, 1);
INSERT INTO report_exams (report_id, exam_id) VALUES (2, 1);
INSERT INTO files (id, name, size, at) VALUES ('1a-2b-3', '오답.pdf', 10, 1);
INSERT INTO report_students (id, report_id, student_id, name, included, phrase, touched, opinion, draft, doubt, files, paper) VALUES
  (1, 1, 1, '김하늘', 1, 3, 1, '지난달 글', '', 0, '[]', '{"student":"김하늘","class":"옛 수학","name":"11월","opinion":"지난달 글"}'),
  (2, 2, 1, '김하늘', 1, 1, 0, 'AI 가 쓴 글', 'ai', 1, '[{"id":"1a-2b-3","name":"오답.pdf","size":10}]', NULL), (3, 2, 2, '박도윤', 1, 1, 0, '', '', 0, '[]', NULL);
INSERT INTO imports (id, name, kind, at, counts, undo) VALUES (1, '출석.xlsx', 'attendance', 1, '{"students":0,"marks":1,"exams":0,"scores":0}', '{"days":["2026-12-01"],"marks":[[2,0,4,0]]}');
"#;

#[test]
fn what_an_earlier_version_kept_is_still_there() {
    let app = App::test("ko");
    let file = app.env().db;
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let c = Connection::open(&file).unwrap();
    c.execute_batch(include_str!("../../migrations/0001_init.sql")).unwrap();
    c.execute_batch(STORED).unwrap();
    c.pragma_update(None, "user_version", 1).unwrap();
    drop(c);

    let state = call(&app, "state", json!({}));
    assert_eq!((&state["form"]["students"][0]["opinion"], &state["writer"], &state["classes"][0]["students"], &state["rev"]), (&json!("쓰던 글"), &json!("한서진"), &json!(2), &json!(41)));
    let exam = call(&app, "exam", json!({ "id": 1 }));
    assert_eq!((&exam["students"][0]["score"], &exam["average"], &exam["scope"][0], &exam["rev"]), (&json!(18.5), &json!(15.75), &json!("일차함수"), &json!(3)));
    let rows = call(&app, "reports", json!({ "status": "all" }))["rows"].clone();
    let of = |id: i64| rows.as_array().unwrap().iter().find(|r| r["id"] == id).unwrap();
    assert_eq!((&of(1)["class"], &of(1)["count"], &of(1)["done"]), (&json!("옛 수학"), &json!(1), &json!(true)));
    assert_eq!((&of(2)["count"], &of(2)["blank"], &of(2)["unread"]), (&json!(2), &json!(1), &json!(1)));
    let draft = call(&app, "report", json!({ "id": 2 }));
    assert_eq!((&draft["form"]["students"][0]["files"][0]["name"], &draft["form"]["exams"], &draft["material"]["students"][0]["marks"]["late"]), (&json!("오답.pdf"), &json!([1]), &json!(1)));
    let page = tools::call(&app, tools::REPORTS, &json!({ "report": 1, "student": "김하늘" }), None, false).unwrap()["result"].clone();
    assert_eq!((&page["class"], &page["opinion"]), (&json!("옛 수학"), &json!("지난달 글")));

    call(&app, "import.undo", json!({ "id": 1 }));
    assert_eq!(call(&app, "day", json!({ "class_id": 1, "day": "2026-12-01" }))["rows"].as_array().unwrap().iter().filter(|r| r["state"].is_null()).count(), 0, "a record changed since then stays");
    save(&app, &draft["form"], true);
    assert!(call(&app, "report", json!({ "id": 2 }))["form"]["done_at"].is_string());
}
