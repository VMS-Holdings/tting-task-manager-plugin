use super::*;
use crate::tools;
use rusqlite::Connection;

/// What 0.1.1 left behind, as it is in the file.
const STORED: &str = r#"
INSERT INTO settings (key, value) VALUES ('lang', '"ko"'), ('config', '{"model":"auto"}'), ('rev', '41'), ('week_start', '"sunday"'), ('text', '"물 두 잔"'),
  ('review', '{"at":1798510000000,"from":"2026-11-29","to":"2026-12-26","by":"model","of":[1,2],"praise":{"fact":"rate","habit_id":2,"name":"걷기","emoji":"🚶","now":null,"per":null,"rate":75,"sentence":"걷기를 75% 지켰어요"},
    "cards":[{"habit_id":1,"name":"물 마시기","emoji":"💧","unit":"cups","unit_name":"","fact":"partial","facts":{"days":9,"near":7},"notes":[],"change":{"kind":"goal","goal":6},"now":68,"then":93,"restarts":false,"sentence":"6잔은 마셨어요","reason":null,"kept":true,"was":{"goal":8,"freq":{"type":"days","days":[0,1,2,3,4,5,6]}}}]}');
INSERT INTO habits (id, name, emoji, motto, kind, goal, unit, unit_name, step, start, slot, reminders, archived, sample, ver, created_at) VALUES
  (1, '물 마시기', '💧', '한 잔씩', 'amount', 800, 'cups', '', 100, '2026-12-01', 'morning', '["07:30"]', 0, 0, 38, 1),
  (2, '걷기', '🚶', '', 'check', 100, 'times', '', 100, '2026-12-01', 'any', '[]', 0, 0, 12, 1),
  (4, '일기', '⭐', '', 'amount', 50, 'custom', '장', 50, '2026-12-01', 'evening', '[]', 1, 0, 30, 1);
INSERT INTO freqs (habit_id, since, type, days, n, base) VALUES (1, '', 'days', 127, 0, ''), (2, '', 'days', 31, 0, ''), (2, '2026-12-20', 'weekly', 0, 2, ''), (4, '', 'interval', 0, 3, '');
INSERT INTO pauses (habit_id, from_day, to_day) VALUES (1, '2026-12-05', '2026-12-07'), (4, '2026-12-20', NULL);
INSERT INTO records (habit_id, day, amount, goal, mark, note, ver) VALUES
  (1, '2026-12-26', 1000, 1000, '', '', 20), (1, '2026-12-27', 800, 800, '', '', 21), (1, '2026-12-28', 800, 800, '', '아침에', 22), (1, '2026-12-29', 250, 800, '', '', 41),
  (2, '2026-12-22', 100, 100, '', '', 23), (2, '2026-12-24', 100, 100, '', '', 24), (2, '2026-12-28', 0, 100, 'missed', '야근', 25), (4, '2026-12-10', 50, 50, '', '', 9);
INSERT INTO undo (batch, at, items) VALUES ('b', 1, '[{"habit":1,"day":"2026-12-29","was":{"amount":100,"goal":800,"mark":"","note":""},"ver":41}]');
INSERT INTO told (habit_id, day, time) VALUES (1, '2026-12-29', '07:30');
"#;

#[test]
fn what_an_earlier_version_kept_is_still_there() {
    let app = App::test("ko", TUESDAY);
    let file = app.db().unwrap().path().unwrap().to_string();
    std::fs::remove_file(&file).unwrap();
    let c = Connection::open(&file).unwrap();
    c.execute_batch(include_str!("../../migrations/0001_init.sql")).unwrap();
    c.execute_batch(STORED).unwrap();
    c.pragma_update(None, "user_version", 1).unwrap();
    drop(c);

    let s = call(&app, "state", json!({}));
    assert_eq!((&s["rev"], &s["week_start"], &s["text"], &s["active"], &s["archived"][0]["name"]), (&json!(41), &json!("sunday"), &json!("물 두 잔"), &json!(2), &json!("일기")));
    let water = rows(&s).into_iter().find(|r| r["habit"]["id"] == 1).unwrap();
    assert_eq!((&water["record"]["amount"], &water["streak"]["now"], &water["habit"]["reminders"], &water["habit"]["motto"]), (&json!(2.5), &json!(3), &json!(["07:30"]), &json!("한 잔씩")));
    let look = call(&app, "review.get", json!({}))["result"].clone();
    assert_eq!((&look["praise"]["sentence"], &look["cards"][0]["kept"], &look["cards"][0]["stale"]), (&json!("걷기를 75% 지켰어요"), &json!(true), &json!(false)));

    let o = tools::call(&app, "habits_overview", &json!({}), None, false).unwrap()["result"].clone();
    assert_eq!((&o["habits"][0]["away"], &o["habits"][1]["freq"], &o["archived"][0]["unit_name"], &o["archived"][0]["goal"]), (&json!([{ "from": "2026-12-05", "to": "2026-12-07" }]), &json!({ "type": "weekly", "n": 2 }), &json!("장"), &json!(0.5)));
    assert_eq!(o["habits"][1]["last_week"]["d"], 2);
    let h = tools::call(&app, "habits_history", &json!({}), None, false).unwrap()["result"].clone();
    assert_eq!((h["records"].as_array().unwrap().len(), &h["records"][0]["note"]), (8, &json!("")));

    assert_eq!(remind::check(&app).unwrap(), None);
    call(&app, "undo", json!({ "batch": "b" }));
    assert_eq!(rows_amount(&app, 1), 1);
}
