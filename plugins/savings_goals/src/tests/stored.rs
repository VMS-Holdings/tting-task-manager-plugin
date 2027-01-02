use super::*;
use crate::db;
use rusqlite::Connection;

/// What 0.1.2 left behind, as it is in the file.
const STORED: &str = r#"
INSERT INTO settings (key, value) VALUES ('lang', '"ko"'), ('config', '{"model":"auto"}'), ('currency', '"KRW"'), ('capacity', '400000'), ('rev', '12'),
  ('draft', '{"text":"카메라 80만원","preview":null}'),
  ('budget', '{"sums":{"month":"2026-11","currency":"KRW","income":3200000,"expense":2450000},"read_on":"2026-12-28"}');
INSERT INTO goals (id, name, kind, target, due, monthly, memo, paused, ended_on, ended_held, pos, sample) VALUES
  (1, '여행', 'travel', 3000000, '2027-06', NULL, '제주', NULL, NULL, NULL, 1, 0),
  (2, '비상금', 'emergency', 5000000, NULL, 100000, '', '2026-12', NULL, NULL, 2, 0),
  (4, '책상', 'home', 300000, '2026-11', NULL, '', NULL, '2026-12-02', 300000, 4, 0);
INSERT INTO moves (seq, batch, day, kind, src, src_goal, src_name, dst, dst_goal, dst_name, amount, memo, sample) VALUES
  (1, 'a', '2026-10-01', 'start', 'out', NULL, '', 'goal', 1, '여행', 600000, '', 0),
  (2, 'a', '2026-10-01', 'start', 'out', NULL, '', 'goal', 2, '비상금', 0, '', 0),
  (3, 'a', '2026-10-01', 'start', 'out', NULL, '', 'goal', 3, '노트북', 50000, '', 0),
  (4, 'b', '2026-11-10', 'start', 'out', NULL, '', 'goal', 4, '책상', 300000, '', 0),
  (5, 'c', '2026-12-02', 'move', 'goal', 4, '책상', 'pool', NULL, '', 300000, '', 0),
  (6, 'd', '2026-12-10', 'in', 'out', NULL, '', 'pool', NULL, '', 500000, '', 0),
  (7, 'd', '2026-12-10', 'assign', 'pool', NULL, '', 'goal', 1, '여행', 200000, '', 0);
INSERT INTO changes (id, token, body) VALUES (1, 'd', '{"goals":[],"moves":[[6,null,{"seq":6,"batch":"d","day":"2026-12-10","kind":"in","src":"out","src_goal":null,"src_name":"","dst":"pool","dst_goal":null,"dst_name":"","amount":500000,"memo":"","sample":0}],[7,null,{"seq":7,"batch":"d","day":"2026-12-10","kind":"assign","src":"pool","src_goal":null,"src_name":"","dst":"goal","dst_goal":1,"dst_name":"여행","amount":200000,"memo":"","sample":0}]],"settings":{},"places":["1","pool"],"last":7,"draft":null}');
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
    assert_eq!((&s["pool"], &s["saved"], &s["capacity"], &s["currency"], &s["draft"]["text"], &s["rev"]), (&json!(600_000), &json!(800_000), &json!(400_000), &json!("KRW"), &json!("카메라 80만원"), &json!(12)));
    let trip = goal(&app, "여행");
    assert_eq!((&trip["held"], &trip["start"], &trip["put"], &trip["need"], &trip["memo"]), (&json!(800_000), &json!(600_000), &json!(200_000), &json!(342_858), &json!("제주")));
    assert_eq!((&goal(&app, "비상금")["state"], &s["ended"][0]["name"], &s["ended"][0]["ended_held"]), (&json!("paused"), &json!("책상"), &json!(300_000)));
    let first = call(&app, "records", json!({ "limit": 9 }))["groups"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(first["moves"][1]["to"]["name"], "노트북", "a removed goal keeps its name");

    *lock(&app.host.stand_in) = Some(Arc::new(|_| Err("host.plugins.call timed out".into())));
    let seen = call(&app, "budget.read", json!({}));
    assert_eq!((&seen["amount"], &seen["read_on"]), (&json!(750_000), &json!("2026-12-28")), "the answer kept before still stands in");

    tools::call(&app, "savings_goals_undo", &json!({ "undo": "d" }), None, false).unwrap();
    assert_eq!((&state(&app)["pool"], &goal(&app, "여행")["held"]), (&json!(300_000), &json!(600_000)));
    assert_eq!(db::count(&app.db().unwrap(), "SELECT count(*) FROM moves", []).unwrap(), 5);
}
