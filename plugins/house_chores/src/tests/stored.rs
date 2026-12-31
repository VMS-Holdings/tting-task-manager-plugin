use super::*;
use crate::{notices, tools};
use rusqlite::Connection;

/// What 0.1.1 left behind, as it is in the file. Its last day was 2026-12-29.
const STORED: &str = r#"
INSERT INTO settings (key, value) VALUES ('lang', '"ko"'), ('config', '{"model":"auto","sound":false}'), ('rev', '41'), ('planned', '"2026-12-29"'), ('stale', 'false'),
  ('view', '{"me":2,"all":true,"mine":false,"room_sort":true,"task_sort":"hard"}');
INSERT INTO members (id, name, photo, leader, limited, hint, points, alarm, alarmed, rev, sample) VALUES
  (1, '수진', 'data:image/jpeg;base64,AAAA', 1, 0, '', '[5,5,5,5,5,9,0]', '19:00', '2026-12-29', 4, 0),
  (2, '민호', 'face:2', 0, 0, '허리가 아파요', '[7,7,7,7,7,7,7]', NULL, NULL, 1, 0),
  (4, '하나', 'face:10', 0, 1, '여덟 살', '[3,3,3,3,3,3,3]', NULL, NULL, 2, 0);
INSERT INTO rooms (id, kind, name, rev, sample) VALUES (1, 'kitchen', '주방', 1, 0), (3, 'custom', '다락방', 5, 0);
INSERT INTO room_members (room, member) VALUES (3, 2), (3, 4);
INSERT INTO tasks (id, room, name, every, unit, due, effort, memo, made, base, base_set, own, rotate, turn, must, days, months, ended, rev, sample) VALUES
  (1, 1, '설거지', 1, 'day', NULL, 1, '', 1798000000000, 1798000000000, 1798000000000, 1, 0, NULL, 0, NULL, NULL, 0, 1, 0),
  (2, 1, '분리수거', 1, 'day', NULL, 1, '상자는 접어요', 1798000000000, 1798000000000, 1798000000000, 0, 1, 2, 1, '[1,3]', NULL, 0, 3, 0),
  (5, 3, '커튼 떼기', NULL, NULL, '2027-01-02', 2, '', 1798000000000, NULL, 1798000000000, 0, 0, NULL, 0, NULL, NULL, 0, 1, 0),
  (6, 3, '난로 청소', 2, 'week', NULL, 3, '', 1798000000000, 1798000000000, 1798000000000, 0, 0, NULL, 0, NULL, '[1,2,12]', 0, 1, 0),
  (7, 3, '전구 갈기', NULL, NULL, '2026-12-28', 1, '', 1798000000000, NULL, 1798000000000, 0, 0, NULL, 0, NULL, NULL, 1, 1, 0);
INSERT INTO task_members (task, member) VALUES (1, 1);
INSERT INTO plan (id, task, member, day, pinned, remind, reminded) VALUES (10, 1, 1, '2026-12-30', 1, '20:30', NULL), (11, 6, 2, '2026-12-30', 1, NULL, NULL), (12, 5, 4, '2027-01-02', 1, NULL, NULL);
INSERT INTO skips (task, day) VALUES (2, '2026-12-31');
"#;

#[test]
fn what_an_earlier_version_kept_is_still_there() {
    let app = App::test("ko");
    at(&app, "2026-12-30T11:00");
    let file = app.db().unwrap().path().unwrap().to_string();
    std::fs::remove_file(&file).unwrap();
    let c = Connection::open(&file).unwrap();
    c.execute_batch(include_str!("../../migrations/0001_init.sql")).unwrap();
    c.execute_batch(STORED).unwrap();
    let noon = |day: &str| moment(crate::time::read_day(day).unwrap(), Default::default()) + 43_200_000;
    for (id, task, member, day, waiting, task_name, member_name) in
        [(1, Some(1), Some(1), "2026-12-29", false, "설거지", "수진"), (2, None, None, "2026-12-27", false, "창틀 닦기", "지훈"), (3, Some(7), Some(2), "2026-12-28", false, "전구 갈기", "민호"), (4, Some(6), Some(4), "2026-10-01", true, "난로 청소", "하나")]
    {
        let sql = "INSERT INTO records (id, task, member, room, at, noted, points, waiting, task_name, room_name, member_name) VALUES (?1, ?2, ?3, 1, ?4, 1798500000000, 2, ?5, ?6, '주방', ?7)";
        c.execute(sql, rusqlite::params![id, task, member, noon(day), waiting, task_name, member_name]).unwrap();
    }
    c.pragma_update(None, "user_version", 1).unwrap();
    drop(c);

    let s = state(&app);
    assert_eq!((&s["me"], &s["view"], &s["waiting"], &s["sample"]), (&json!(2), &json!({ "room_sort": true, "task_sort": "hard", "mine": false, "all": true }), &json!(1), &json!(false)));
    assert_eq!((&s["members"][0]["photo"], &s["members"][0]["alarm"], &s["members"][2]["hint"], &s["rooms"][1]["members"]), (&json!("data:image/jpeg;base64,AAAA"), &json!("19:00"), &json!("여덟 살"), &json!([2, 4])));
    assert_eq!(s["tasks"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect::<Vec<_>>(), ["설거지", "분리수거", "커튼 떼기", "난로 청소"]);
    assert_eq!((&s["tasks"][1]["turn"], &s["tasks"][1]["days"], &s["tasks"][3]["wait"]["record"]), (&json!(2), &json!([1, 3]), &json!(4)));

    let read = |tool: &str, args: Value| tools::call(&app, &format!("house_chores_{tool}"), &args, None, false).unwrap()["result"].clone();
    let day = read("schedule", json!({ "all": true }));
    let of = |name: &str| day["rows"].as_array().unwrap().iter().find(|r| r["name"] == name).unwrap().clone();
    assert_eq!((&of("난로 청소")["row"], &of("난로 청소")["member_name"], &of("설거지")["row"], &of("설거지")["remind"]), (&json!(11), &json!("민호"), &json!(10), &json!("20:30")));
    assert_eq!(read("schedule", json!({ "day": "2026-12-31" }))["taken_off"], json!([{ "task": 2, "name": "분리수거" }]));
    assert_eq!(read("schedule", json!({ "day": "2027-01-02", "all": true }))["rows"].as_array().unwrap().iter().filter(|r| r["row"] == 12).count(), 1);
    let log = read("history", json!({}));
    assert_eq!((log["records"].as_array().unwrap().len(), &log["records"][2]["member_name"], &log["waiting"][0]["day"]), (3, &json!("지훈"), &json!("2026-10-01")));
    assert_eq!(read("members", json!({}))["members"][0]["photo"], "picture");

    at(&app, "2026-12-30T20:30");
    assert_eq!(app.write(None, |d| Ok(json!(notices::due(d)?.len()))).unwrap(), 1);
}
