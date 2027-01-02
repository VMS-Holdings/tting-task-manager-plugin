use super::*;
use plugin_kit::rusqlite::Connection;

/// What 0.1.0 left behind: the tables of its one migration, and rows as it wrote them.
const WRITTEN: &str = r#"
INSERT INTO settings VALUES ('currency', '"USD"'), ('me', '"이서준"'), ('rev', '41');
INSERT INTO stages (id, name, kind, prob, color, pos, required, folded) VALUES (1, '첫 상담', 'open', 20, 1, 0, '[]', 0), (2, '제안', 'open', 60, 3, 1, '["amount"]', 1), (3, '성사', 'won', 100, 7, 2, '[]', 0), (4, '실패', 'lost', 0, 8, 3, '["lost_reason"]', 0);
INSERT INTO owners (name) VALUES ('이서준');
INSERT INTO records (id, kind, name, created_at) VALUES (1, 'company', '새벽물류', 1700000000000);
INSERT INTO records (id, kind, last, first, owner, created_at) VALUES (2, 'contact', '오', '유진', '이서준', 1700000000000);
INSERT INTO records (id, kind, name, stage, amount, close, pos, created_at) VALUES (3, 'deal', '설치', 2, 1250, '2027-01-08', 0, 1700000000000);
INSERT INTO addresses (record, value, main) VALUES (2, 'yj@dawn.example', 1);
INSERT INTO links (record, other, main, at) VALUES (2, 1, 1, 0), (1, 2, 0, 0), (3, 1, 1, 0), (1, 3, 0, 0);
INSERT INTO stage_log (deal, stage, in_at) VALUES (3, 2, 1700000000000);
INSERT INTO activities (id, type, body, at, outcome, created_at) VALUES (1, 'call', '견적 이야기', 1700000000000, 'connected', 1700000000000);
INSERT INTO activities (id, type, title, at, due, task_type, created_at) VALUES (2, 'task', '견적 보내기', 1700000000000, '2026-12-30', 'email', 1700000000000);
INSERT INTO activity_links (activity, record) VALUES (1, 3), (2, 3);
INSERT INTO comments (activity, body, at) VALUES (1, '확인함', 1700000000000);
INSERT INTO history (record, field, old, new, at, how) VALUES (3, 'amount', '1000', '1250', 1700000000000, 'assistant');
INSERT INTO views (id, kind, name, data, pos) VALUES (1, 'deal', '큰 거래', '{"filter":{"quick":[{"key":"amount","op":"gte","value":1000}],"any":[]},"sort":[],"columns":["name","amount"],"pins":["name"],"layout":"table"}', 0), (2, 'contact', '전부', '{"filter":{"quick":[],"any":[]},"sort":[],"columns":["name"],"pins":["name"],"layout":"table"}', 1), (3, 'company', '전부', '{"filter":{"quick":[],"any":[]},"sort":[],"columns":["name"],"pins":["name"],"layout":"table"}', 2);
INSERT INTO sources VALUES (1, 'sales_ledger', '7');
"#;

#[test]
fn opens_what_the_version_before_stored() {
    let d = desk();
    let db = d.0.env().db;
    std::fs::create_dir_all(db.parent().unwrap()).unwrap();
    let old = Connection::open(&db).unwrap();
    old.execute_batch(include_str!("../../../migrations/0001_init.sql")).unwrap();
    old.execute_batch(WRITTEN).unwrap();
    old.pragma_update(None, "user_version", 1).unwrap();
    drop(old);

    let boot = d.go("boot", json!({}));
    assert_eq!((&boot["settings"]["currency"], &boot["settings"]["me"], &boot["stages"][1]["folded"]), (&json!("USD"), &json!("이서준"), &json!(true)));
    assert_eq!((&boot["views"]["deal"][0]["name"], &boot["tasks"]["today"]), (&json!("큰 거래"), &json!(1)));
    let tool = |name: &str, args: Value| d.0.tool(name, &args, None, false).unwrap()["result"].clone();
    let deal = tool("customer_management_read", json!({ "record": "설치", "history": true }));
    assert_eq!((&deal["record"]["values"]["amount"], &deal["record"]["values"]["stage"], &deal["companies"][0]["name"]), (&json!(12.5), &json!("제안"), &json!("새벽물류")));
    assert_eq!((&deal["history"][0]["how"], deal["activities"].as_array().unwrap().len()), (&json!("assistant"), 2));
    let call = deal["activities"].as_array().unwrap().iter().find(|a| a["type"] == "call").unwrap();
    assert_eq!(call["comments"][0]["text"], "확인함");
    assert_eq!(tool("customer_management_companies", json!({}))["companies"][0]["from"][0]["id"], "7");
    let line = deal["history"][0]["id"].clone();
    tool("customer_management_undo", json!({ "action": "value", "line": line }));
    assert_eq!(d.rec(3)["v"]["amount"], 1000);
}

#[test]
fn many_first_requests_at_once_wait_for_each_other() {
    let d = desk();
    let app = &d.0;
    app.db().unwrap();
    std::thread::scope(|s| {
        let all: Vec<_> = (0..16).map(|n| s.spawn(move || local(app, How::Person, if n % 2 == 0 { "boot" } else { "trash" }, &json!({})).map(|_| ()))).collect();
        for one in all {
            one.join().unwrap().unwrap();
        }
    });
    assert_eq!(d.go("boot", json!({}))["stages"].as_array().unwrap().len(), 7);
}

#[test]
fn a_window_with_old_stages_or_an_old_comment_overwrites_nothing() {
    let d = desk();
    let stages = d.go("boot", json!({}))["stages"].clone();
    let was: Vec<Value> = stages.as_array().unwrap().iter().map(|s| json!({ "id": s["id"], "name": s["name"], "prob": s["prob"], "color": s["color"], "required": s["required"] })).collect();
    let mut mine = was.clone();
    mine[0]["name"] = json!("첫 만남");
    assert_eq!(d.go("stages.save", json!({ "stages": mine, "was": was }))["stages"][0]["name"], "첫 만남");
    assert_eq!(d.go("stages.save", json!({ "stages": was, "was": was }))["changed"], true);
    assert_eq!(d.go("boot", json!({}))["stages"][0]["name"], "첫 만남");

    let firm = d.add("company", json!({ "name": "새벽물류" }));
    let note = d.act("note", json!({ "body": "메모" }), &[firm]);
    let comment = id(&d.go("comment.save", json!({ "activity": note, "body": "하나" })));
    d.go("comment.save", json!({ "id": comment, "body": "둘", "was": "하나" }));
    assert_eq!(d.go("comment.save", json!({ "id": comment, "body": "셋", "was": "하나" }))["clash"]["now"], "둘");
}
