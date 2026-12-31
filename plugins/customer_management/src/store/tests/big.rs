//! Ten thousand contacts, two thousand deals and fifty thousand activities.
use super::*;
use plugin_kit::rusqlite::Connection;
use std::time::Instant;

const SECONDS: f32 = if cfg!(debug_assertions) { 5.0 } else { 1.0 };

fn fill(c: &Connection, now: i64) {
    let numbers = |n: i64| format!("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {n})");
    for (n, rest) in [
        (1_000, "INSERT INTO records (id, kind, name, created_at) SELECT i, 'company', '회사 ' || i, ?1 - i FROM n".to_string()),
        (10_000, "INSERT INTO records (id, kind, last, first, phone, created_at) SELECT 10000 + i, 'contact', '김', '고객' || i, '010-0000-' || i, ?1 - i FROM n".into()),
        (10_000, "INSERT INTO addresses (record, value, main) SELECT 10000 + i, 'c' || i || '@a.example', ?1 > 0 FROM n".into()),
        (2_000, "INSERT INTO records (id, kind, name, stage, amount, pos, created_at) SELECT 30000 + i, 'deal', '거래 ' || i, 1 + i % 7, i * 1000, i, ?1 - i FROM n".into()),
        (2_000, "INSERT INTO stage_log (deal, stage, in_at) SELECT 30000 + i, 1 + i % 7, ?1 - i * 100000 FROM n".into()),
        (10_000, "INSERT INTO links (record, other, main, at) SELECT 10000 + i, 1 + i % 1000, 1, ?1 FROM n".into()),
        (10_000, "INSERT INTO links (record, other, main, at) SELECT 1 + i % 1000, 10000 + i, 0, ?1 FROM n".into()),
        (2_000, "INSERT INTO links (record, other, main, at) SELECT 30000 + i, 1 + i % 1000, 1, ?1 FROM n".into()),
        (50_000, "INSERT INTO activities (id, type, body, at, created_at) SELECT i, CASE i % 3 WHEN 0 THEN 'note' WHEN 1 THEN 'call' ELSE 'message' END, '내용 ' || i, ?1 - i * 60000, ?1 FROM n".into()),
        (50_000, "INSERT INTO activity_links (activity, record) SELECT i, 10001 + i % 10000 FROM n WHERE ?1".into()),
        (50_000, "INSERT INTO activity_links (activity, record) SELECT i, 30001 + i % 2000 FROM n WHERE ?1".into()),
        (50_000, "INSERT INTO activity_links (activity, record) SELECT i, 1 + i % 1000 FROM n WHERE ?1".into()),
    ] {
        c.execute(&rest.replacen("INSERT", &format!("{} INSERT", numbers(n)), 1), [now]).unwrap();
    }
}

#[test]
fn stays_quick() {
    let d = desk();
    d.go("boot", json!({}));
    d.0.write(|c| {
        fill(c, crate::cx::now());
        Ok(Value::Null)
    })
    .unwrap();
    let quiet = json!({ "quick": [{ "key": "quiet_days", "op": "gte", "value": 1 }] });
    for (method, args) in [
        ("boot", json!({})),
        ("list", json!({ "kind": "contact" })),
        ("list", json!({ "kind": "contact", "q": "고객 77", "sort": [{ "key": "last_activity", "dir": "desc" }] })),
        ("list", json!({ "kind": "contact", "filter": quiet, "sort": [{ "key": "last_activity", "dir": "desc" }] })),
        ("list", json!({ "kind": "company", "sort": [{ "key": "activities_n", "dir": "desc" }] })),
        ("board", json!({})),
        ("board", json!({ "sort": { "key": "last_activity", "dir": "asc" } })),
        ("numbers", json!({})),
        ("find", json!({ "q": "고객99" })),
        ("dups", json!({ "kind": "contact" })),
        ("record", json!({ "id": 5 })),
    ] {
        let start = Instant::now();
        let out = d.go(method, args.clone());
        let took = start.elapsed().as_secs_f32();
        println!("{method} {args}: {took:.2}s");
        assert!(took < SECONDS, "{method} {args} took {took}s");
        assert!(out.is_object());
    }
    let start = Instant::now();
    let change = d.go("rec.bulk", json!({ "all": { "kind": "contact" }, "field": "city", "value": "서울" }));
    println!("bulk: {:.2}s", start.elapsed().as_secs_f32());
    assert_eq!((&change["n"], &d.undo(&change)["n"]), (&json!(10_000), &json!(10_000)));
    println!("and back: {:.2}s", start.elapsed().as_secs_f32());
}
