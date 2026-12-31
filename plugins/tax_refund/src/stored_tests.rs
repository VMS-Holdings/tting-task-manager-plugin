//! What an earlier version kept in the file is still there, and can be read and changed.
use crate::app::App;
use crate::fields::{EDIT_FOUND, EDIT_SPENDING, SPENDINGS, SUMMARY};
use crate::tests::{call, state};
use crate::tools;
use rusqlite::Connection;
use serde_json::{Value, json};

/// What 0.1.1 works out from the rows below.
const ESTIMATE: i64 = 772_783;

/// Rows of 0.1.1, as they are in the file.
const STORED: &str = r#"
INSERT INTO records (id, kind, body, sample, v) VALUES
  (1, 'job', '{"name":"가나상사","from":1,"to":12,"pay_kind":"annual","pay":48000000,"bonus":3000000,"held_kind":"total","pension":2280000,"health":1952000,"employment":459000,"income_tax":2760000,"local_tax":276000,"bonus_tax":null,"sme":"none","docs":[]}', 0, 3),
  (2, 'side', '{"name":"번역","month":4,"gross":1200000}', 0, 1),
  (4, 'family', '{"relation":"parent","name":"어머니","birth_year":1959,"disabled":false,"low_income":"yes","claimed":"no","born":"no","docs":["parent"]}', 0, 2),
  (5, 'spend', '{"category":"glasses","title":"안경","amount":180000,"refunded":0,"from":3,"to":3,"person":0,"stage":"school","cap":600,"docs":["glasses"]}', 0, 1),
  (6, 'spend', '{"category":"medical","title":"","amount":3100000,"refunded":400000,"from":7,"to":7,"person":4,"stage":"school","cap":600,"docs":[]}', 0, 1),
  (7, 'todo', '{"text":"IRP 넣기","due":"2026-12-31","category":"irp","amount":1000000,"done":false,"spend":null}', 0, 1);
INSERT INTO settings (key, value) VALUES ('lang', '"ko"'), ('config', '{"model":"auto"}'), ('rev', '41'), ('hide', 'true'), ('offer', '"done"'),
  ('me', '{"body":{"birth_year":1992,"disabled":"unknown","no_home":"yes","householder":"yes","married":"this_year","nope":["rent"],"docs":[]},"v":5,"sample":[]}'),
  ('note', '{"text":"5월에 혼인신고를 했다.","v":2,"from":null}'),
  ('draft', '{"text":"적다 만 글","preview":null}'),
  ('dismissed', '[{"claim":"religious","text":"헌금","run":40,"at":0,"card":{"key":"f40-1","claim":"religious","evidence":[{"kind":"note","text":"헌금"}],"docs":[]}}]'),
  ('finds', '{"by":"model","run":40,"mark":"x","cards":[{"key":"f40-2","claim":"marriage","person":null,"why":"w","ask":"a","evidence":[{"kind":"note","text":"5월에 혼인신고를 했다."}],"docs":[],"sample":false}]}');
INSERT INTO undo (token, body) VALUES ('t-1', '{"lines":[{"id":7,"was":null,"v":1}],"settings":[]}');
"#;

#[test]
fn what_an_earlier_version_kept_is_still_there() {
    let app = App::test("ko");
    let file = app.env().db;
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let c = Connection::open(&file).unwrap();
    c.execute_batch(include_str!("../migrations/0001_init.sql")).unwrap();
    c.execute_batch(STORED).unwrap();
    c.pragma_update(None, "user_version", 1).unwrap();
    drop(c);

    let st = state(&app);
    assert_eq!((&st["rev"], &st["hide"], &st["note"]["text"], &st["draft"]["text"]), (&json!(41), &json!(true), &json!("5월에 혼인신고를 했다."), &json!("적다 만 글")));
    assert_eq!((&st["me"]["married"], &st["me"]["nope"], &st["me"]["v"]), (&json!("this_year"), &json!(["rent"]), &json!(5)));
    assert_eq!((&st["jobs"][0]["gross"], &st["jobs"][0]["v"], &st["sides"][0]["gross"], &st["family"][0]["docs"]), (&json!(51_000_000), &json!(3), &json!(1_200_000), &json!(["parent"])));
    assert_eq!((&st["spends"][1]["who"], &st["todos"][0]["text"], &st["finds"]["cards"][0]["key"], &st["dismissed"][0]["claim"]), (&json!("어머니"), &json!("IRP 넣기"), &json!("f40-2"), &json!("religious")));
    assert_eq!((&st["result"]["kind"], &st["result"]["amount"]), (&json!("refund"), &json!(ESTIMATE)));

    let tool = |name: &str, args: Value| tools::call(&app, name, &args, None, false).unwrap()["result"].clone();
    assert_eq!(tool(SUMMARY, json!({}))["estimate"]["amount"], ESTIMATE);
    assert_eq!(tool(SPENDINGS, json!({ "person": 4 }))["spendings"][0]["id"], 6);
    tool(EDIT_SPENDING, json!({ "action": "update", "changes": [{ "id": 5, "v": 1, "set": { "amount": 200_000 } }] }));
    tool(EDIT_FOUND, json!({ "action": "restore", "n": 0 }));
    call(&app, "undo", json!({ "token": "t-1" }));
    let st = state(&app);
    assert_eq!((&st["spends"][0]["amount"], &st["spends"][0]["docs"], &st["dismissed"], &st["todos"], st["finds"]["cards"].as_array().unwrap().len()), (&json!(200_000), &json!(["glasses"]), &json!([]), &json!([]), 2));
}
