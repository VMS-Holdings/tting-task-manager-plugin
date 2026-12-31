use super::*;
use crate::db;
use rusqlite::Connection;

/// What 0.1.5 left behind, as it is in the file.
const STORED: &str = r#"
INSERT INTO settings (key, value) VALUES ('lang', '"ko"'), ('config', '{"model":"auto"}'), ('rev', '41'), ('noticed', '"2026-12-28"'), ('care_hidden', '{"date":"2026-12-29","keys":["doc:3"]}'),
  ('prefs', '{"me":{"company":"윤슬","name":"윤하늘","address":"","email":"","phone":"","biz_no":"","bank":"가나 1","logo":""},"look":{"style":"table","color":"blue"},"currency":"KRW","numbers":{"quote":{"auto":true,"prefix":"견-","next":"000008"},"invoice":{"auto":true,"prefix":"INV-","next":"000012"}},"defaults":{"terms":"net15","note_quote":"","note_invoice":"고맙습니다","conditions_quote":"","conditions_invoice":"","disc_after_tax":false,"round_to":10},"methods":["간편 송금"],"notify":true,"mail":"outlook","ask_draft_payment":false,"simple":true,"rev":5}');
INSERT INTO taxes (id, name, rate, parts, rev, created) VALUES (1, '부가세', '10', '[]', 1, 1), (2, '지방세', '1', '[]', 2, 1), (3, '둘', '', '[1,2]', 1, 1);
INSERT INTO contacts (id, name, company, emails, phone, terms, hidden, rev, created, updated) VALUES (1, '김', '한빛', '["a@example.com"]', '010', 'net30', 0, 3, 1, 1), (2, '이', '', '[]', '', '', 1, 1, 1, 1);
INSERT INTO items (id, name, unit, rate, tax_id, rev, created, updated) VALUES (1, '로고', '건', '1000', 1, 1, 1, 1);
INSERT INTO docs (id, kind, number, date, due, terms, contact_id, currency, status, before_status, quote_id, total, frozen, expect_date, expect_note, expect_quiet, reminders, reminded_on, rev, created, updated) VALUES
  (1, 'quote', '견-000007', '2026-11-01', '', '', 1, 'KRW', 'invoiced', 'accepted', NULL, '2200', '{"me":{"company":"옛 이름"},"to":{"name":"김","company":"한빛","address":""},"look":{"style":"basic","color":"black"}}', '', '', 0, 0, '', 4, 100, 100),
  (3, 'invoice', 'INV-000010', '2026-11-20', '2026-12-05', 'net15', 1, 'KRW', 'sent', '', 1, '2200', '', '2027-01-04', '월초', 0, 2, '2026-12-20', 2, 200, 200),
  (4, 'invoice', 'INV-000011', '2026-12-20', '2027-01-04', 'net15', 1, 'KRW', 'draft', '', NULL, '1100', '', '', '', 0, 0, '', 1, 300, 300);
INSERT INTO lines (doc_id, pos, item_id, name, qty, unit, rate, tax_id, tax, amount) VALUES
  (1, 0, 1, '로고', '2', '건', '1000', 1, '{"name":"부가세","rate":"10","parts":[]}', '2000'), (3, 0, 1, '로고', '2', '건', '1000', 1, '{"name":"부가세","rate":"10","parts":[]}', '2000'),
  (4, 0, 1, '로고', '1', '건', '1000', 1, '{"name":"부가세","rate":"10","parts":[]}', '1000');
INSERT INTO payments (id, no, doc_id, date, method, ref, amount, fee, note, rev, created, updated) VALUES (1, 1, 3, '2026-12-10', '간편 송금', 'R1', '700', '20', '먼저', 1, 250, 250);
INSERT INTO history (id, doc_id, contact_id, at, key, vars, text, ai) VALUES (1, 3, NULL, 200, 'history.sent', '{}', '', 0), (2, 3, NULL, 260, '', '{}', '월초에 준다고 함', 0), (3, NULL, 1, 100, 'history.contact_created', '{}', '', 1);
INSERT INTO drafts (kind, doc, at) VALUES ('quote', '{"kind":"quote","note":"쓰는 중","lines":[]}', 300);
INSERT INTO undo (token, data, at) VALUES ('change:doc:3:2', '["state"]', 200);
"#;

#[test]
fn what_an_earlier_version_kept_is_still_there() {
    let app = App::test("ko");
    let file = app.db().unwrap().path().unwrap().to_string();
    std::fs::remove_file(&file).unwrap();
    let c = Connection::open(&file).unwrap();
    c.execute_batch(include_str!("../../migrations/0001_init.sql")).unwrap();
    c.execute_batch(STORED).unwrap();
    c.pragma_update(None, "user_version", 1).unwrap();
    drop(c);

    let boot = call(&app, "boot", json!({}));
    assert_eq!((&boot["rev"], &boot["settings"]["me"]["bank"], &boot["settings"]["methods"][0], &boot["settings"]["simple"]), (&json!(41), &json!("가나 1"), &json!("간편 송금"), &json!(true)));
    assert_eq!((&boot["taxes"][2]["rate"], &boot["contacts"][1]["hidden"], &boot["drafts"]["quote"]), (&json!("11"), &json!(true), &json!(true)));
    let doc = get(&app, 3);
    assert_eq!((&doc["balance"], &doc["state"], &doc["days"], &doc["expect"]["note"], &doc["quote"]["number"]), (&json!("1500"), &json!("overdue"), &json!(24), &json!("월초"), &json!("견-000007")));
    assert_eq!((&doc["payments"][0]["method"], &doc["payments"][0]["fee"], &doc["lines"][0]["tax"]["rate"]), (&json!("간편 송금"), &json!("20"), &json!("10")));
    assert_eq!(call(&app, "glance", json!({}))["care"], json!([]), "what was put away today stays away");
    assert!(call(&app, "doc.paper", json!({ "id": 1 })).to_string().contains("옛 이름"), "a sent document prints what it was sent with");

    let read = |name: &str, args: Value| tools::call(&app, &format!("quotes_invoices_{name}"), &args, None, false).unwrap()["result"].clone();
    assert_eq!(read("notes", json!({ "contact_id": 1 }))["rows"][0]["text"], "월초에 준다고 함");
    assert_eq!(read("documents", json!({ "unfinished": true }))["quote"]["note"], "쓰는 중");
    let late = call(&app, "doc.save", json!({ "doc": { "id": 3, "rev": 1, "note": "x" } }));
    assert_eq!(late["conflict"]["fields"], json!(["state"]));
    let made = read("edit_document", json!({ "action": "create", "kind": "quote", "contact_id": 1, "lines": [{ "item_id": 1 }] }));
    assert_eq!((&made["number"], &made["total"]), (&json!("견-000008"), &json!("1100")));
    assert_eq!(db::count(&app.db().unwrap(), "SELECT count(*) FROM docs", []).unwrap(), 4);
}
