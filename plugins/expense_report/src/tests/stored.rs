use super::*;
use crate::tools;
use rusqlite::Connection;

/// What 0.1.1 left behind, as it is in the file.
const STORED: &str = r#"
INSERT INTO settings (key, value) VALUES ('started', 'true'), ('rev', '57'), ('lang', '"ko"'), ('config', '{"model":"auto"}'), ('country', '"KR"'), ('base_currency', '"KRW"'), ('vat_rate', '10'),
  ('title_form', '"{submitter} {month}"'), ('ai_notice', 'true'), ('policy_rev', '3'),
  ('policy', '{"max":{"on":true,"amount":500000},"receipt_min":{"on":false,"amount":null},"real_receipt":{"on":false},"guest_year":{"on":false,"amount":null},"block_no_category":{"on":true},"block_violation":{"on":false},"expiry":{"on":true,"days":60,"weekdays":true},"expiry_returned":{"on":false,"days":null,"weekdays":false},"block_new_after_return":{"on":false}}'),
  ('accounts', '{"personal_corp":{"code":"253","name":"미지급금"},"corp":{"code":"253","name":"미지급금"},"personal_card":{"code":"253","name":"미지급금"},"other_card":{"code":"253","name":"미지급금"},"cash":{"code":"101","name":"현금"},"vat":{"code":"135","name":"부가세대급금"}}');
INSERT INTO people (id, rev, name, team, inside, me, created_at, updated_at) VALUES (1, 2, '서지안', '영업', 1, 1, 1, 1), (2, 1, '한여울', '', 1, 0, 1, 1), (3, 1, '손님', '거래처', 0, 0, 1, 1);
INSERT INTO wallet (last4, name, kind, person) VALUES ('4821', '출장 카드', 'corp', 1);
INSERT INTO categories (id, rev, parent, name, code, sort, limit_kind, limit_amount, time_from, time_to, need_memo, created_at, updated_at) VALUES
  (1, 1, NULL, '식대비', '811', 0, 'none', NULL, '', '', 0, 1, 1), (2, 4, 1, '점심', '', 0, 'day', 12000, '11:00', '14:00', 0, 1, 1), (3, 1, NULL, '접대비', '813', 1, 'month', 300000, '', '', 1, 1, 1);
INSERT INTO auto_rules (id, shop, shop_key, category, memo, created_at) VALUES (1, '골목식당', '골목식당', 2, '점심', 1);
INSERT INTO reports (id, rev, title, title_auto, state, submitter, approver, submitted_on, submitted_at, approved_on, fields, created_at, updated_at) VALUES
  (1, 3, '11월 경비', 0, 'review', '서지안', '한여울', '2026-12-01', 1, NULL, '[{"id":1,"label":"부서","kind":"text","required":true,"hint":"","options":[],"initial":"","value":"영업"}]', 1, 1),
  (2, 1, '서지안 2026-12', 1, 'draft', '서지안', '', NULL, NULL, NULL, '[{"id":1,"value":"총무"}]', 1, 1);
INSERT INTO report_fields (id, label, kind, required, sort) VALUES (1, '부서', 'text', 1, 0);
INSERT INTO forms (id, unit, name, columns, first, sort) VALUES (1, 'expense', '지출 목록', '["date","shop","amount"]', 1, 0), (2, 'report', '짧게', '["title","total"]', 0, 1);
INSERT INTO card_lines (id, date, time, issuer, last4, approval_no, shop, vat, total, currency, created_at, updated_at) VALUES
  (1, '2026-11-20', '12:10', '가온카드', '4821', '30011', '골목식당', 1000, 11000, 'KRW', 1, 1), (2, '2026-12-20', '', '가온카드', '4821', '30012', '문구점', 0, 5000, 'KRW', 1, 1);
INSERT INTO expenses (id, rev, amount, currency, base, vat, shop, date, time, method, last4, person, category, category_by, memo, memo_by, refund, source, card_line, report, held, created_at, updated_at) VALUES
  (1, 2, 11000, 'KRW', 11000, 1000, '골목식당', '2026-11-20', '12:10', 'corp', '4821', 1, 2, 'rule', '점심', 'rule', 0, 'card', 1, 1, '{"category":2,"name":"식대비 - 점심","code":"811","limit_kind":"day","limit":12000,"no_deduct":false}', 1, 1),
  (2, 1, 33000, 'KRW', 33000, 3000, '손님맞이', '2026-12-03', '', 'personal_card', '', 1, 3, '', '계약 이야기', '', 1, 'manual', NULL, 2, NULL, 1, 1),
  (3, 1, 7000, 'KRW', 7000, 636, '찻집', '2026-12-29', '', 'cash', '', 1, NULL, '', '', '', 1, 'receipt', NULL, NULL, NULL, 1, 1),
  (4, 1, 7000, 'KRW', 7000, 636, '찻집', '2026-12-29', '', 'cash', '', 1, NULL, '', '', '', 1, 'manual', NULL, NULL, NULL, 1, 1);
UPDATE expenses SET trashed_at = 5 WHERE id = 4;
INSERT INTO attendees (expense, person, sort, share) VALUES (1, 1, 0, 11000), (2, 1, 0, 16500), (2, 3, 1, 16500), (3, 1, 0, 7000), (4, 1, 0, 7000);
INSERT INTO files (id, name, type, size, created_at) VALUES ('f1', '찻집.png', 'image/png', 68, 1), ('f2', '견적.pdf', 'application/pdf', 9, 1), ('f3', '흐림.jpg', 'image/jpeg', 9, 1);
INSERT INTO receipts (expense, file, sort) VALUES (3, 'f1', 0);
INSERT INTO report_files (report, file, sort) VALUES (1, 'f2', 0);
INSERT INTO receipt_jobs (id, file, state, error, created_at) VALUES (1, 'f3', 'failed', 'error.blurred', 1);
INSERT INTO history (report, expense, at, who, what, field, before, after, shop) VALUES (1, NULL, 1, 'person', 'submitted', '', '', '', ''), (1, 1, 1, 'person', 'edited', 'memo', '', '점심', '골목식당');
INSERT INTO comments (report, who, at, text) VALUES (1, 'person', 1, '확인 부탁드려요');
INSERT INTO reviews (expense, by, at, print, answer, fine) VALUES (1, 'rules', 1, 'old', '{}', 1);
"#;

#[test]
fn what_an_earlier_version_kept_is_still_there() {
    let app = app();
    let file = app.db().unwrap().path().unwrap().to_string();
    std::fs::remove_file(&file).unwrap();
    let c = Connection::open(&file).unwrap();
    c.execute_batch(include_str!("../../migrations/0001_init.sql")).unwrap();
    c.execute_batch(STORED).unwrap();
    c.pragma_update(None, "user_version", 1).unwrap();
    drop(c);

    let s = state(&app);
    assert_eq!((&s["rev"], &s["ai_notice"], &s["policy"]["expiry"], &s["settings"]["title_form"], &s["settings"]["accounts"]["cash"]["code"]), (&json!(57), &json!(true), &json!({ "on": true, "days": 60, "weekdays": true }), &json!("{submitter} {month}"), &json!("101")));
    let lunch = find(&s, "categories", "id", 2);
    assert_eq!((&lunch["full"], &lunch["limit"], &lunch["from"], &lunch["code_used"], &lunch["rev"]), (&json!("식대비 - 점심"), &json!(12_000), &json!("11:00"), &json!("811"), &json!(4)));
    let states: Vec<&str> = s["expenses"].as_array().unwrap().iter().map(|e| e["state"].as_str().unwrap()).collect();
    assert_eq!((states.len(), states.iter().filter(|x| **x == "trash").count(), &s["jobs"][0]["error"]), (4, 1, &json!("error.blurred")));

    let read = |tool: &str, args: Value| tools::call(&app, tool, &args, None, false).unwrap()["result"].clone();
    let status = read(tools::STATUS, json!({}));
    assert_eq!((&status["expenses"]["loose"], &status["open_lines"], &status["receipts_to_answer"]), (&json!({ "count": 1, "sum": 7_000 }), &json!(1), &json!(1)));
    assert_eq!((&status["limits"][1]["name"], &status["limits"][1]["used"], &status["limits"][1]["left"]), (&json!("접대비"), &json!(16_500), &json!(283_500)));
    let r = read(tools::REPORTS, json!({ "id": 1 }));
    assert_eq!((&r["report"]["title"], &r["fields"][0]["value"], &r["comments"][0]["text"], &r["report"]["files"][0]["name"], &r["expenses"][0]["memo"]), (&json!("11월 경비"), &json!("영업"), &json!("확인 부탁드려요"), &json!("견적.pdf"), &json!("점심")));
    let e = read(tools::EXPENSES, json!({ "id": 3 }));
    assert_eq!((&e["files"][0]["name"], &e["expense"]["attendees"][0]["name"]), (&json!("찻집.png"), &json!("서지안")));
    assert_eq!((&read(tools::SHOP_RULES, json!({}))["rules"][0]["category_name"], &read(tools::CARDS, json!({}))["cards"][0]["name"]), (&json!("식대비 - 점심"), &json!("출장 카드")));
    assert_eq!(read(tools::LINES, json!({ "state": "open" }))["lines"][0]["shop"], "문구점");
    change(&app, 3, json!({ "category": 2, "memo": "차" }));
    call(&app, "report.approve", json!({ "ids": [1] }));
    assert_eq!(read(tools::JOURNAL, json!({}))["entries"][0]["debit"][0]["code"], "811");
}
