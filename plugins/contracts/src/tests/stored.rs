use crate::app::App;
use crate::tools;
use rusqlite::Connection;
use serde_json::{Value, json};

/// What 0.1.1 left behind, as it is in the file.
const STORED: &str = r#"
INSERT INTO settings (key, value) VALUES ('lang', '"ko"'), ('config', '{"model":"auto"}'), ('currency', '"KRW"'), ('country', '"KR"'), ('guide.folder', '"물건을 사면 구매"'), ('rev', '41');
INSERT INTO folders (id, name, parent, ord, basic) VALUES (1, '기본', NULL, 0, 1), (2, '구매', NULL, 1, 0), (3, '사무용품', 2, 2, 0);
INSERT INTO types (id, key, name, ord) VALUES (1, 'use', '이용', 1), (2, 'supply', '공급', 2), (3, 'etc', '그 밖', 3);
INSERT INTO fields (id, name, kind, by, about, scope, scope_id, options, ord) VALUES (1, '등급', 'choice', 'me', '중요한 정도', 'type', 2, '["상","하"]', 1);
INSERT INTO contracts (id, name, folder, type, state, why, ended, created, changed) VALUES (1, '사무용품 공급', 3, 2, 'ok', '', 0, 1764500000000, 1764500000000), (2, '읽지 못한 계약', 1, 3, 'fail', 'error.no_text', 0, 1764500000000, 1764500000000);
INSERT INTO vals (contract, key, value, more, by, file, quote, doubt, at) VALUES (1, 'party', '모아상사', '{}', 'ai', 1, '모아상사', 0, 1), (1, 'ends', '2099-12-31', '{}', 'renew', NULL, '', 0, 1),
  (1, 'amount', '1200000', '{"cur":"KRW"}', 'me', NULL, '', 0, 1), (1, 'auto', '1', '{}', 'me', NULL, '', 0, 1), (1, 'notice', '2099-09-30', '{"n":3,"unit":"m"}', 'ai', NULL, '', 1, 1), (1, 'f1', '상', '{}', 'me', NULL, '', 0, 1);
INSERT INTO files (id, contract, kind, title, label, doc, text, at) VALUES (1, 1, 'text', '공급계약서', '별지', '{"b":[{"t":"h1","s":[{"x":"공급계약서"}]},{"t":"p","s":[{"x":"모아상사는 사무용품을 공급한다."}]}]}', '', 1);
INSERT INTO logs (contract, at, by, what) VALUES (1, 1, 'me', '등록했어요');
INSERT INTO imports (id, at, options) VALUES (1, 1, '{"folder":1,"naming":"ai","check":true}');
INSERT INTO import_files (id, import, name, state, why, contract) VALUES (1, 1, '스캔.pdf', 'fail', 'error.no_text', 2);
INSERT INTO alerts (id, kind, active, plan, since) VALUES (1, 'before', 1, '{"folder":null,"type":null,"filter":null,"key":"notice","points":[{"n":7,"side":"before","time":"09:00"}]}', 1), (2, 'event', 0, '{"name":"보험 서류","date":"2099-01-15","points":[{"n":1,"side":"before","time":"10:00"}]}', 1);
INSERT INTO sent (at, alert, title, test, late, body) VALUES (1, 1, '통지 기한 7일 전', 0, 1, '[{"key":"a","from":7,"to":7,"rows":[{"contract":1,"name":"사무용품 공급","date":"2098-12-31"}]}]');
INSERT INTO fired (what, at) VALUES ('r1:1:2098-12-31', 1);
INSERT INTO rules (id, name, active, plan, since) VALUES (1, '한 달 전', 1, '{"kind":"renew","folder":null,"type":null,"filter":null,"key":"due","n":30,"side":"before","about":"먼저 전화","auto":true}', 1);
INSERT INTO works (id, contract, rule, rule_name, kind, state, way, by, title, old_end, new_end, at) VALUES (1, 1, 1, '한 달 전', 'renew', 'wait', '', '', '', '', '', 1), (2, 1, 1, '한 달 전', 'renew', 'done', 'renew', 'me', '1년 연장', '2098-12-31', '2099-12-31', 1);
INSERT INTO reviews (id, name, contract, topic, step, answers, parties, doc, rev, checks, changed) VALUES (1, '공급 검토', 1, 'supply', 'finish', '{"mode":"all","side":"a","topics":[],"notes":""}', '[{"key":"a","name":"누리","role":"갑"},{"key":"b","name":"모아상사","role":"을"}]',
  '{"b":[{"t":"p","s":[{"x":"대금은 60일 안에 준다."}]}]}', 3, '{"rows":[{"text":"기한이 서로 달라요","quote":"대금은 90일","place":"","by":"ai"}],"ai":true,"at":1}', 1);
INSERT INTO versions (review, n, name, doc, at) VALUES (1, 1, '처음', '{"b":[{"t":"p","s":[{"x":"대금은 90일 안에 준다."}]}]}', 1);
INSERT INTO issues (id, review, ord, risk, title, kind, old, new, state, reason, comment, undo, by, judged) VALUES (1, 1, 1, 'high', '대금이 늦다', 'change', '90일', '60일', 'done', '늦다', '줄여 주세요', 'null', 'ai', 1);
INSERT INTO drafts (id, title, form, answers, doc, free, rev, changed) VALUES (1, '비밀유지', 'nda', '{"a_name":"누리상사"}', '{"b":[{"t":"h1","s":[{"x":"비밀유지계약서"}]}]}', 1, 5, 1);
INSERT INTO chats (id, kind, scope, title, at) VALUES (1, 'ask', '{"kind":"contract","id":1}', '언제 끝나?', 1);
INSERT INTO turns (chat, who, text, more, at) VALUES (1, 'me', '언제 끝나?', '{}', 1), (1, 'ai', '2099년에 끝나요', '{"cites":[{"contract":1,"quote":"끝"}]}', 2);
INSERT INTO jobs (id, kind, ref, input, state, result, at) VALUES (1, 'ask', 1, '{}', 'ok', '{"ok":true}', 1);
"#;

#[test]
fn what_an_earlier_version_kept_is_still_there() {
    let app = App::test("ko");
    let file = app.env().db;
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let c = Connection::open(&file).unwrap();
    c.execute_batch(include_str!("../../migrations/0001_init.sql")).unwrap();
    c.execute_batch(STORED).unwrap();
    c.pragma_update(None, "user_version", 1).unwrap();
    drop(c);

    let read = |tool: &str, args: Value| tools::call(&app, &format!("contracts_{tool}"), &args, None, false).unwrap_or_else(|e| panic!("{tool} {args}: {}", e.1))["result"].take();
    let one = read("read", json!({ "contract_id": 1 }));
    let field = |key: &str| one["fields"].as_array().unwrap().iter().find(|f| f["key"] == key).unwrap().clone();
    assert_eq!((&one["folder"]["name"], &field("amount")["value"], &field("notice")["n"], &field("f1")["value"]), (&json!("사무용품"), &json!("1200000"), &json!(3), &json!("상")));
    assert_eq!((one["history"].as_array().unwrap().len(), &one["reviews"][0]["id"], &one["waiting_renewal_id"], &one["files"][0]["label"]), (1, &json!(1), &json!(1), &json!("별지")));
    assert!(read("files", json!({ "file_id": 1 }))["text"].as_str().unwrap().contains("사무용품을 공급한다"));
    assert_eq!(read("find", json!({ "what": "contracts", "state": "wait" }))["contracts"][0]["why"], app.env().texts.t("en", "error.no_text", &[]));
    assert_eq!(read("imports", json!({}))["imports"][0]["files"][0]["contract"], 2);
    assert_eq!(read("folders", json!({}))["guide"], "물건을 사면 구매");
    assert_eq!(read("alerts", json!({ "what": "alerts" }))["alerts"].as_array().unwrap().len(), 2);
    assert_eq!(read("alerts", json!({ "what": "sent" }))["sent"][0]["groups"][0]["rows"][0]["contract"], 1);
    assert_eq!((&read("rules", json!({}))["rules"][0]["auto"], &read("rules", json!({}))["rules"][0]["about"]), (&json!(true), &json!("먼저 전화")));
    let renewals = read("renewals", json!({ "what": "list", "done": true }));
    assert_eq!((&renewals["wait"], &renewals["rows"][0]["new_end"]), (&json!(1), &json!("2099-12-31")));
    let review = read("reviews", json!({ "what": "get", "id": 1 }));
    assert_eq!((&review["issues"][0]["comment"], &review["checks"]["rows"][0]["gone"], &review["versions"][0]["name"]), (&json!("줄여 주세요"), &json!(true), &json!("처음")));
    assert_eq!(read("reviews", json!({ "what": "compare", "id": 1, "version": 1, "other_version": 1 }))["count"], 0);
    let draft = read("drafts", json!({ "what": "get", "id": 1 }));
    assert_eq!((&draft["answers"]["a_name"], &draft["free"]), (&json!("누리상사"), &json!(true)));
    assert_eq!(read("chats", json!({ "what": "get", "id": 1 }))["said"][1]["text"], "2099년에 끝나요");
    assert_eq!(read("job", json!({ "job_id": 1 }))["state"], "ok");
    assert_eq!((&read("settings", json!({}))["country"], &app.call("rev", &json!({})).unwrap()["rev"]), (&json!("KR"), &json!(41)));
    assert_eq!(app.call("glance", &json!({})).unwrap()["ends"][0]["type"], "공급");

    app.call("issues.reopen", &json!({ "id": 1 })).unwrap();
    app.call("contracts.set", &json!({ "id": 1, "key": "ends", "value": "2100-06-30", "was": "2099-12-31" })).unwrap();
    assert_eq!(app.call("contracts.get", &json!({ "id": 1 })).unwrap()["vals"]["notice"]["value"], "2100-03-30");
}
