use super::{call, jobs};
use crate::app::App;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::sync::Arc;

/// What 0.1.3 left behind, as it is in the file.
const STORED: &str = r#"
INSERT INTO settings (key, value) VALUES ('lang', '"ko"'), ('config', '{"model":"auto"}'), ('rev', '41'), ('recent', '["navy","basic"]'),
  ('view', '{"starred":["navy"],"sort":"name","tab.1":"experience"}'),
  ('experiences', '{"experiences":[{"id":"1","title":"축제 부스","period":"","body":"줄을 나눴다."}],"read_on":1766900000000}');
INSERT INTO resumes (id, name, made, edited, sample, doc) VALUES (1, '지원서', 1766000000000, 1766900000000, 0,
  '{"about":{"rev":1,"name":"지원서","level":2,"lang":"ko","target":{"on":true,"title":"마케터","company":"한빛","post":""}},"contact":{"rev":2,"name":"김하늘","email":"a@example.com","phone":"010-0000-0000"},"summary":{"rev":3,"text":"<b>온라인</b> 판매"},"sections":[{"kind":"summary","rev":0,"title":"","shown":true,"by_date":false,"entries":[]},{"kind":"experience","rev":4,"title":"일","shown":true,"by_date":true,"entries":[{"id":5,"rev":6,"hidden":false,"about_on":false,"f":{"company":"한빛대 축제","role":"축제 부스","start":"2022-04","end":"2022-09"},"did":["줄을 나눴다."],"from":{"plugin":"job_applications","id":"1"}},{"id":7,"rev":8,"hidden":true,"f":{"company":"카페"},"did":[]}]}],"look":{"rev":9,"template":"navy","size":10.0},"last":9}');
INSERT INTO steps (resume, side, n, part, grp, doc) VALUES (1, 'undo', 1, 'summary', '', '{"about":{"name":"지원서","lang":"ko"},"last":3}');
INSERT INTO versions (id, resume, at, why, doc) VALUES (3, 1, 1766800000000, 'pdf', '{"about":{"name":"옛 이름","lang":"ko"},"last":3}');
INSERT INTO drafts (resume, part, base, body, at) VALUES (1, 'experience/5', 6, '{"f":{"company":"한빛대"},"did":[],"about_on":false}', 1766900000000);
INSERT INTO photos (resume, jpg) VALUES (1, x'FFD8FF00');
"#;

pub fn stored() -> Arc<App> {
    let app = App::test("ko");
    let file = app.env().db;
    let _ = std::fs::remove_file(&file);
    let c = Connection::open(&file).unwrap();
    c.execute_batch(include_str!("../../migrations/0001_init.sql")).unwrap();
    c.execute_batch(STORED).unwrap();
    c.pragma_update(None, "user_version", 1).unwrap();
    app
}

#[test]
fn what_an_earlier_version_kept_is_still_there() {
    let app = stored();
    let s = call(&app, "state", json!({}));
    assert_eq!((&s["rev"], &s["starred"], &s["recent"], &s["view"]["sort"]), (&json!(41), &json!(["navy"]), &json!(["navy", "basic"]), &json!("name")));
    assert_eq!((&s["list"][0]["name"], &s["list"][0]["company"]), (&json!("지원서"), &json!("한빛")));
    let open = call(&app, "open", json!({ "id": 1 }));
    assert_eq!(jobs(&open), ["한빛대 축제", "카페"]);
    let doc = &open["doc"];
    assert_eq!((&doc["contact"]["phone"], &doc["summary"]["text"], &doc["look"]["template"], &doc["sections"][1]["title"]), (&json!("010-0000-0000"), &json!("<b>온라인</b> 판매"), &json!("navy"), &json!("일")));
    assert_eq!((&open["undo"], &open["has_photo"], &open["drafts"]["experience/5"]["body"]["f"]["company"]), (&json!(1), &json!(true), &json!("한빛대")));
    let versions: Value = call(&app, "versions", json!({ "id": 1 }));
    assert_eq!((versions.as_array().unwrap().len(), &versions[0]["why"]), (1, &json!("pdf")));
    let back = call(&app, "version.restore", json!({ "id": 1, "version": 3 }));
    assert_eq!(back["open"]["doc"]["about"]["name"], "옛 이름");
}
