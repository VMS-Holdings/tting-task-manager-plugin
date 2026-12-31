use super::*;
use crate::tools;
use rusqlite::Connection;

/// What 0.1.1 left behind, as it is in the file.
const STORED: &str = r#"
INSERT INTO settings (key, value) VALUES ('lang', '"ko"'), ('config', '{"model":"auto"}'), ('rev', '41'), ('turn', '9'),
  ('ui', '{"learn_way":"custom","prefs":{"aim":"deep","level":"mid","start":"idea","shape":"text","tone":"easy","job":"영업","extra":""},"tip":true,"mine":{"grouped":false,"fav":false,"status":"all","sort":"name","desc":false,"shut":[]}}'),
  ('recent.role', '["t03"]');
INSERT INTO enrolled (course, at, fav, seq, last_unit, left_at, sample) VALUES ('c02', 1000, 1, 1, 'task', NULL, 0), ('c03', 900, 0, 0, 'read', 950, 0), ('m1', 1100, 0, 0, 'ch2', NULL, 0);
INSERT INTO units (course, unit, status, done_at, score, picked, sample) VALUES ('c02', 'read', 'done', 1001, NULL, '{"pick":"2","ok":true}', 0), ('c02', 'steps', 'done', 1002, NULL, NULL, 0), ('c02', 'task', 'failed', NULL, 40.0, NULL, 0),
  ('c03', 'read', 'done', 901, NULL, NULL, 0), ('m1', 'ch1', 'done', 1101, NULL, NULL, 0), ('m1', 'quiz', 'doing', NULL, NULL, NULL, 0);
INSERT INTO task_time (course, unit, limit_min, due, due_time, ends, started_at, closed_at) VALUES ('c02', 'task', 30, '2099-01-02', '18:00', 'sent', NULL, NULL);
INSERT INTO drafts (course, unit, text, rev, at) VALUES ('c02', 'task', '쓰던 글', 5, 1003);
INSERT INTO files (id, name, path, size, text, at) VALUES (1, '답.txt', 'files/1-답.txt', 9, '파일 답', 1003), (2, '자료.md', 'files/2-자료.md', 6, '자료', 1100);
INSERT INTO subs (id, course, unit, kind, text, file, session, at, state, goals, score, comment, pass, by_who, auto, ends, sample) VALUES
  (1, 'c02', 'task', 'file', '', 1, NULL, 1004, 'done', '[]', 40, '아쉬워요', 0, 'me', 0, 'graded', 0), (2, 'c02', 'task', 'chat', '나: 네', NULL, 1, 1005, 'done', '[{"goal":"가","v":"some","quote":"네"}]', 50, '', 0, 'ai', 1, 'graded', 0);
INSERT INTO tests (id, course, unit, questions, answers, at, done_at, score, pass, sample) VALUES
  (1, 'c02', 'test', '[{"type":"one","options":[{"id":"1","text":"예"},{"id":"2","text":"아니요"}],"left":[],"right":[],"ask":"맞나요?","why":"까닭","answer":"1"},{"type":"blank","options":[],"left":[],"right":[],"ask":"__","why":"","answer":"답","accept":"답|정답"}]', '["1"]', 1006, NULL, NULL, NULL, 0);
INSERT INTO sessions (id, kind, state, topic, person, title, scene, goals, me, ai, prompt, opening, first, course, unit, secs, score, result, by_who, at, done_at) VALUES
  (1, 'try', 'done', '답장', '', '답장', '상황', '["가"]', '나', '고객', '너는', '여보세요', 'ai', 'c02', 'task', 90, 50, '{"analysis":"분석","good":[],"better":[],"goals":[{"goal":"가","v":"some","quote":"네"}]}', 'ai', 1004, 1005),
  (2, 'drill', 'live', '표', '영업', '표', '', '[]', '', '', '', '', 'ai', NULL, NULL, 0, NULL, NULL, NULL, 1200, NULL), (3, 'story', 'live', '갈등', '', '갈등', '', '[]', '', '', '', '', 'ai', NULL, NULL, 0, NULL, NULL, NULL, 1300, NULL);
INSERT INTO messages (session, who, text, at) VALUES (1, 'ai', '여보세요', 1004), (1, 'me', '네', 1004);
INSERT INTO questions (id, session, ask, options, answer, level, shown, at) VALUES (1, 2, '무엇?', '[{"text":"가","why":""},{"text":"나","why":""},{"text":"다","why":""},{"text":"라","why":""}]', 2, 'easy', 1, 1200);
INSERT INTO scenes (session, text, art, options, at) VALUES (3, '첫 장면', 'phone', '[{"title":"하나","line":"a","remark":"r","score":90},{"title":"둘","line":"b","remark":"r","score":50},{"title":"셋","line":"c","remark":"r","score":10}]', 1300);
INSERT INTO made (id, topic, person, title, about, way, prefs, file, lang, at, quiz, picks, task, told) VALUES (1, '거절', '영업', '거절하기', '소개', 'deep', '{}', 2, 'ko', 1100, '[{"ask":"물음","options":["가","나","다","라"],"answer":1,"why":"까닭"}]', '[1]', NULL, 1);
INSERT INTO chapters (made, n, title, covers, text, art, read_at) VALUES (1, 1, '첫 장', '', '글이에요', 'mail', 1101), (1, 2, '둘째 장', '', '글이에요', 'mail', NULL), (1, 3, '셋째 장', '', NULL, 'mail', NULL), (1, 4, '넷째 장', '', '글이에요', 'mail', NULL);
INSERT INTO jobs (key, what, state, turn, slow, at) VALUES ('made:1:3', 'chapter', 'failed', 8, 0, 1100);
"#;

#[test]
fn what_an_earlier_version_kept_is_still_there() {
    let app = App::test("ko");
    let file = app.env().db;
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let c = Connection::open(&file).unwrap();
    c.execute_batch(include_str!("../../migrations/0001_init.sql")).unwrap();
    c.execute_batch(STORED).unwrap();
    // The helper forgets its talk after three hours.
    c.execute("INSERT INTO helper (course, unit, msgs, back, at) VALUES ('c02', 'read', '[{\"who\":\"me\",\"kind\":\"free\",\"text\":\"왜요?\"}]', NULL, ?1)", [app.now()]).unwrap();
    c.pragma_update(None, "user_version", 1).unwrap();
    drop(c);

    let state = call(&app, "state", json!({}));
    assert_eq!((&state["rev"], &state["ui"]["prefs"]["job"], &state["ui"]["mine"]["sort"], list(&state["courses"]).len()), (&json!(41), &json!("영업"), &json!("name"), 13));
    let c02 = course(&app, "c02");
    assert_eq!((&c02["fav"], &c02["seq"], &c02["last"], &c02["progress"], &c02["units"][3]["open"]), (&json!(true), &json!(true), &json!("task"), &json!(50), &json!(false)));
    assert_eq!((&course(&app, "c03")["enrolled"], &course(&app, "c03")["progress"], &course(&app, "m1")["units"][2]["state"]), (&json!(false), &json!(25), &json!("failed")));
    let task = unit(&app, "c02", "task");
    assert_eq!((&task["draft"], &task["time"]["limit"], &task["time"]["ends"]), (&json!({ "text": "쓰던 글", "rev": 5 }), &json!(30), &json!("sent")));
    assert_eq!((&task["subs"][0]["score"], &task["subs"][0]["auto"], &task["subs"][1]["file"]["name"], &task["subs"][1]["by"]), (&json!(50), &json!(true), &json!("답.txt"), &json!("me")));

    let read = |tool: &str, args: Value| tools::call(&app, &format!("ai_practice_{tool}"), &args, None, false).unwrap()["result"].clone();
    assert_eq!(read("tasks", json!({ "submission": 1 }))["file"]["text"], "파일 답");
    assert_eq!(read("tests", json!({ "course": "m1" }))["score"], 100);
    assert_eq!((&read("courses", json!({ "course": "m1" }))["wish"]["source"], &read("settings", json!({}))["prefs"]["aim"]), (&json!("자료.md"), &json!("deep")));
    assert_eq!((&session(&app, &json!(1))["result"]["analysis"], &session(&app, &json!(1))["msgs"][1]["text"]), (&json!("분석"), &json!("네")));
    assert_eq!((&session(&app, &json!(2))["drill"]["question"]["ask"], &session(&app, &json!(3))["story"]["scenes"][0]["text"]), (&json!("무엇?"), &json!("첫 장면")));
    assert_eq!(read("helper", json!({ "course": "c02", "unit": "read" }))["msgs"][0]["text"], "왜요?");

    // The test that was open goes on with the questions it began with, although the order of units shuts it.
    call(&app, "seq", json!({ "course": "c02", "on": false }));
    let answer = tools::call(&app, "ai_practice_edit_test", &json!({ "action": "answer", "course": "c02", "answer": "정답" }), None, false).unwrap();
    assert_eq!(answer["result"]["result"]["score"], 100);
}
