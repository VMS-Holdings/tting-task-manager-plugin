use super::*;

/// What 0.1.5 left on the disk: its one migration and rows as it wrote them.
const BEFORE: &str = r##"
INSERT INTO settings VALUES ('opened', 'true'), ('rev', '41'), ('lang', '"ko"'), ('config', '{"model":"auto"}'), ('ui', '{"slim":true,"columns":["-barcode"],"per_page":50}'), ('alarm', '{"on":true,"times":["08:30"]}'), ('alarm_done', '{"2026-12-30":["08:30"]}');
INSERT INTO attrs VALUES (1, '카테고리', 'text', 0, 0), (2, '설명서', 'file', 1, 0);
INSERT INTO items VALUES (1, '컵', 'C-1', '88', 'f:1', 1000500, 2000000, 50000, 1700000000000, NULL, 3, 0), (2, '솔', 'S-1', '', '', 0, 0, NULL, 1700000000000, 1700000500000, 2, 0);
INSERT INTO files VALUES (1, 'photo', 'image/png', 2, x'6869', 1700000000000), (2, 'bill.pdf', 'application/pdf', 2, x'6869', 1700000000000);
INSERT INTO item_values VALUES (1, 1, '주방'), (1, 2, '2');
INSERT INTO item_log VALUES (1, 1, 1700000000000, 'add', '', '', '', ''), (2, 1, 1700000100000, 'edit', 'buy', '', '900', '1000.5');
INSERT INTO partners VALUES (1, 'supplier', '새봄유통', '000', '', '', '', 1700000000000, NULL, 1, 0);
INSERT INTO txs VALUES (1, 'in', 1700000200000, 1, '#급함', 0, 2, 1700000200000, 1700000300000, NULL, '', 'tok', 0), (2, 'out', 1700000400000, NULL, '', 0, 1, 1700000400000, 1700000450000, 1700000450000, '잘못', NULL, 0);
INSERT INTO tx_lines VALUES (1, 1, 0, 75000), (2, 1, 0, -10000);
INSERT INTO tx_files VALUES (1, 2, 0);
INSERT INTO tx_versions VALUES (1, 1, 1700000200000, '{"kind":"in","at":1700000200000,"partner":1,"memo":"","files":[],"lines":[{"item":1,"qty":70000,"delta":70000}],"token":"tok"}'), (1, 2, 1700000300000, '{"kind":"in","at":1700000200000,"partner":1,"memo":"#급함","files":[2],"lines":[{"item":1,"qty":75000,"delta":75000}]}'), (2, 1, 1700000400000, '{"kind":"out","at":1700000400000,"partner":null,"memo":"","files":[],"lines":[{"item":1,"qty":10000,"delta":-10000}]}');
INSERT INTO drafts VALUES (1, 'adjust', NULL, NULL, '세다 만 것', '[{"item":1,"qty":null,"seen":75000}]', '[]', 1700000000000, 1700000000000, 1, 0);
PRAGMA user_version = 1;
"##;

#[test]
fn opens_what_the_version_before_stored() {
    let app = App::test("en");
    let db = app.env().data.join("before.sqlite");
    let c = rusqlite::Connection::open(&db).unwrap();
    c.execute_batch(include_str!("../../migrations/0001_init.sql")).unwrap();
    c.execute_batch(BEFORE).unwrap();
    drop(c);
    app.handle("activate", &json!({ "host": { "data_dir": app.env().data, "db_path": db, "lang": "ko", "dir": env!("CARGO_MANIFEST_DIR") } })).unwrap();
    let s = call(&app, "state", json!({}));
    let cup = &s["items"][0];
    assert_eq!((s["items"].as_array().unwrap().len(), &s["rev"], &s["ui"]["per_page"], &s["alarm"]["times"][0]), (1, &json!(41), &json!(50), &json!("08:30")));
    assert_eq!((&cup["stock"], &cup["buy"], &cup["safety"], &cup["values"]["1"], &cup["values"]["2"]["name"]), (&json!(7.5), &json!(1000.5), &json!(5), &json!("주방"), &json!("bill.pdf")));
    assert_eq!(call(&app, "items.deleted", json!({}))["items"][0]["name"], "솔");
    assert_eq!(call(&app, "photos", json!({ "ids": [1] }))["photos"]["1"], "data:image/png;base64,aGk=");
    let t = call(&app, "tx.get", json!({ "id": 1 }));
    assert_eq!((&t["versions"][1]["version"], &t["files"][0]["name"], &t["partner"]["name"], &t["lines"][0]["qty"]), (&json!(1), &json!("bill.pdf"), &json!("새봄유통"), &json!(7.5)));
    assert_eq!(call(&app, "tx.list", json!({ "filter": { "changed": ["deleted"] } }))["rows"][0]["id"], 2);
    assert_eq!((&call(&app, "drafts.list", json!({}))["drafts"][0]["lines"][0]["seen"], &call(&app, "glance", json!({}))["groups"][1]["n"]), (&json!(7.5), &json!(0)));
}
