use super::*;
use rusqlite::Connection;

/// What 0.1.4 left behind, as it is in the file.
const STORED: &str = r#"
INSERT INTO settings (key, value) VALUES ('lang', '"ko"'), ('config', '{"model":"auto"}'), ('rev', '41'), ('view', '"month"'), ('last_list', '4'), ('off', '["content_calendar","tasks"]'),
  ('draft', '{"text":"금요일 회식","preview":{"by":"model","missed":[],"rows":[{"title":"회식","start":"2027-01-01","end":"2027-01-01","start_time":null,"end_time":null,"repeat":null,"list":1,"place":"","source":"금요일 회식","guess":{},"have":false,"on":true}]}}'),
  ('look', '{"by":"rules","at":"2026-12-29T12:00","more":0,"print":"x","cards":[{"id":"p0","type":"prepare","key":"work_notes|3","source":"work_notes","title":"초안 검토","date":"2027-01-02","at":null,"days":4,"event_title":"초안 검토 준비","line":null,"added":3,"slot":{"date":"2026-12-29","start":"13:00","end":"14:00"}}]}');
INSERT INTO lists (id, name, color, shown, kind, pos) VALUES (1, '개인', 'blue', 1, 'personal', 1), (2, '회사', 'rose', 0, 'work', 2), (3, '휴가', 'amber', 1, 'leave', 3), (4, '모임', 'teal', 1, '', 4);
INSERT INTO events (id, list_id, title, start_date, end_date, start_time, end_time, place, note, repeat, skip, prepares, sample, batch) VALUES
  (1, 1, '회화', '2026-12-29', '2026-12-29', '19:00', '20:00', '강남', '교재 3과', '{"every":1,"unit":"week","days":[2],"until":null}', '["2027-01-05"]', NULL, 0, 'a'),
  (2, 2, '비밀 회의', '2026-12-30', '2026-12-30', NULL, NULL, '', '', NULL, '[]', NULL, 0, 'a'),
  (3, 1, '초안 검토 준비', '2026-12-29', '2026-12-29', '13:00', '14:00', '', '', NULL, '[]', 'work_notes|3', 0, 'b'),
  (4, 4, '면접 준비', '2026-12-30', '2026-12-30', '10:00', '11:00', '', '', NULL, '[]', 'job_applications|event-1', 0, 'c');
"#;

fn stored() -> Arc<App> {
    let app = App::test("ko");
    let file = app.db().unwrap().path().unwrap().to_string();
    std::fs::remove_file(&file).unwrap();
    let c = Connection::open(&file).unwrap();
    c.execute_batch(include_str!("../../migrations/0001_init.sql")).unwrap();
    c.execute_batch(STORED).unwrap();
    c.pragma_update(None, "user_version", 1).unwrap();
    app
}

#[test]
fn what_an_earlier_version_kept_is_still_there() {
    let app = stored();
    let s = call(&app, "state", json!({}));
    assert_eq!((&s["rev"], &s["last_list"], &s["draft"]["preview"]["rows"][0]["title"], &s["own"]), (&json!(41), &json!(4), &json!("회식"), &json!(4)));
    assert_eq!((strings(&s["lists"], "name"), &s["lists"][1]["shown"]), (vec!["개인".to_string(), "회사".into(), "휴가".into(), "모임".into()], &json!(false)));
    assert_eq!(titles(&s, "2026-12-29"), ["초안 검토 준비", "회화"]);
    let off: Vec<&str> = s["others"].as_array().unwrap().iter().filter(|o| o["shown"] == false).map(|o| o["id"].as_str().unwrap()).collect();
    assert_eq!(off, ["tasks", "content_calendar"]);
    let e = tool(&app, "calendar_events", json!({ "ids": [1] }))["events"][0].clone();
    assert_eq!((&e["note"], &e["taken_out"], &e["repeat"]["days"]), (&json!("교재 3과"), &json!(["2027-01-05"]), &json!([2])));
}

#[test]
fn what_was_set_aside_for_a_deadline_still_belongs_to_it() {
    let app = stored();
    stand_in(&app, places);
    read_others(&app);
    let s = call(&app, "state", json!({}));
    for key in ["work_notes|3", "job_applications|event-1", "quotes_invoices|4-1", "subscriptions|7:2026-12-30"] {
        assert!(s["items"][key].is_object(), "{key} is named as before");
    }
    let card = &s["next"]["look"]["cards"][0];
    assert_eq!((&card["key"], &card["added"]), (&json!("work_notes|3"), &json!(3)));
    let again = call(&app, "look.run", json!({}))["look"]["cards"].clone();
    let asked: Vec<&str> = again.as_array().unwrap().iter().filter_map(|c| c["key"].as_str()).collect();
    assert!(!asked.is_empty() && !asked.contains(&"work_notes|3") && !asked.contains(&"job_applications|event-1"), "{asked:?}: a deadline with time set aside is not offered again");
}
