use super::*;
use rusqlite::Connection;

/// What 0.1.4 left behind, as it is in the file.
const STORED: &str = r#"
INSERT INTO settings (key, value) VALUES ('lang', '"ko"'), ('config', '{"model":"auto"}'), ('rev', '41'),
  ('paste', '{"text":"달팽이문구 공고","open":true,"preview":{"by":"rules","source":"달팽이문구 공고","cards":[{"company":"달팽이문구","on":true,"questions":[],"events":[],"wants":[]}]}}'),
  ('careers', '{"careers":[{"id":"a","company":"들꽃상점","role":"마케터","start":"2023-03","end":"now","did":["단골을 늘렸다"],"from":null},{"id":"b","company":"들꽃상점","role":"점장","start":"","end":"","did":[],"from":null}],"read_on":"2026-12-28"}');
INSERT INTO sources (id, text) VALUES (1, '가 상사 채용 공고');
INSERT INTO cards (id, company, role, employment, stage, stage_at, deadline_kind, deadline_date, deadline_time, memo, wants, source_id, trashed_at, rev, created_at, updated_at) VALUES
  (1, '가 상사', '기획', 'new', 'writing', '2026-12-20T09:00:00.000', 'date', '2027-01-02', '18:00', '사진 필요', '["듣는 분"]', 1, NULL, 3, '2026-12-20T09:00:00.000', '2026-12-28T09:00:00.000'),
  (2, '나 은행', '', NULL, 'doc_pass', '2026-12-21T09:00:00.000', 'unknown', NULL, NULL, '', '[]', NULL, NULL, 1, '2026-12-01T09:00:00.000', '2026-12-21T09:00:00.000'),
  (3, '다 상점', '', NULL, 'missed', '2026-12-21T09:00:00.000', 'always', NULL, NULL, '', '[]', NULL, '2026-12-25T09:00:00.000', 1, '2026-12-01T09:00:00.000', '2026-12-25T09:00:00.000');
INSERT INTO questions (id, card_id, pos, text, most, unit, spaces, answer, rev, updated_at) VALUES (1, 1, 1, '지원한 이유', 700, 'bytes2', 0, '쓴 답', 4, '2026-12-28T09:00:00.000'), (2, 1, 2, '해 본 일', NULL, 'chars', 1, '', 1, '2026-12-20T09:00:00.000');
INSERT INTO history (id, question_id, at, why, answer) VALUES (1, 1, '2026-12-27T09:00:00.000', 'manual', '먼저 쓴 답');
INSERT INTO drafts (question_id, value) VALUES (2, '{"kind":"new","by":"model","paragraphs":[{"text":"줄을 나눴습니다.","uses":[],"marks":[],"check":null}],"asks":[],"at":"2026-12-28T09:00:00.000","question":"해 본 일","limit":{"limit":null,"unit":"chars","spaces":true}}');
INSERT INTO events (id, card_id, title, kind, date, time, note, rev) VALUES (1, 2, '1차 면접', 'interview', '2026-12-30', '14:00', '본사 3층', 2);
INSERT INTO experiences (id, title, period, body, tags, rev, created_at, updated_at, from_plugin, from_id) VALUES
  (1, '축제 부스', '3학년 봄', '줄을 나눴다', '["협업"]', 2, '2026-12-01T09:00:00.000', '2026-12-02T09:00:00.000', NULL, NULL),
  (2, '들꽃상점 · 마케터', '2023-03 - 현재', '단골을 늘렸다', '[]', 1, '2026-12-03T09:00:00.000', '2026-12-03T09:00:00.000', 'resume', 'a');
"#;

fn stored() -> Arc<App> {
    let app = App::test("ko");
    let path = app.env().db;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let c = Connection::open(&path).unwrap();
    c.execute_batch(include_str!("../../migrations/0001_init.sql")).unwrap();
    c.execute_batch(include_str!("../../migrations/0002_experience_from.sql")).unwrap();
    c.execute_batch(STORED).unwrap();
    c.pragma_update(None, "user_version", 2).unwrap();
    app
}

#[test]
fn what_an_earlier_version_kept_is_still_there() {
    let app = stored();
    let s = state(&app);
    assert_eq!((&s["rev"], &s["total"], &s["trash"], &s["going"], &s["paste"]["preview"]["cards"][0]["company"]), (&json!(41), &json!(2), &json!(1), &json!(2), &json!("달팽이문구")));
    assert_eq!((column(&s, "writing"), column(&s, "doc_pass"), strings(&s["experiences"], "title")), (vec!["가 상사".to_string()], vec!["나 은행".to_string()], vec!["들꽃상점 · 마케터".to_string(), "축제 부스".into()]));
    let card = full(&app, 1);
    assert_eq!((&card["source"], &card["memo"], &card["wants"], &card["rev"]), (&json!("가 상사 채용 공고"), &json!("사진 필요"), &json!(["듣는 분"]), &json!(3)));
    let q = ask(&app, "job_applications_questions", json!({ "card_ids": [1], "history": true }))["questions"].clone();
    assert_eq!((&q[0]["answer"], &q[0]["unit"], &q[0]["spaces"], &q[0]["history"][0]["text"], &q[1]["draft"]["text"]), (&json!("쓴 답"), &json!("bytes2"), &json!(false), &json!("먼저 쓴 답"), &json!("줄을 나눴습니다.")));
    let e = ask(&app, "job_applications_events", json!({}))["events"][0].clone();
    assert_eq!((&e["title"], &e["note"], &e["rev"], &e["company"]), (&json!("1차 면접"), &json!("본사 3층"), &json!(2), &json!("나 은행")));
}

#[test]
fn what_was_taken_from_a_resume_is_not_offered_again() {
    let app = stored();
    resume(&app, jobs());
    let seen = ask(&app, "job_applications_from_resume", json!({}))["careers"].clone();
    assert_eq!((&seen[0]["id"], &seen[0]["taken"], &seen[1]["id"], &seen[1]["taken"]), (&json!("a"), &json!(true), &json!("b"), &json!(false)));
    assert_eq!(state(&app)["experiences"][0]["from"], json!({ "plugin": "resume", "id": "a" }), "the screen marks it by this");
    assert_eq!(fails(&app, "careers.take", json!({ "ids": ["a"] })), "error.take");
    assert_eq!(given(&app, "job_applications_own_experiences")["experiences"][0]["from"], json!({ "plugin": "resume", "id": "a" }), "the resume knows its own by this");
    assert_eq!(strings(&given(&app, "job_applications_open_dates")["dates"], "id"), ["card-1", "event-1"], "the calendar knows them by these");
}
