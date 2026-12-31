use super::*;
use crate::more::tests::{act, add, app, at, count, go, on};
use plugin_kit::serde_json::json;
use std::sync::Arc;

fn tool(app: &App, name: &str, args: Value) -> Rpc {
    app.tool(&format!("customer_management_{name}"), &args, None, false)
}

fn ok(app: &App, name: &str, args: Value) -> Value {
    tool(app, name, args).unwrap()["result"].clone()
}

fn no(app: &App, name: &str, args: Value) -> String {
    tool(app, name, args).unwrap_err().1
}

fn card(app: &App, name: &str, args: &Value) -> Value {
    app.card(&format!("customer_management_{name}"), args, "ko").unwrap()
}

fn row(card: &Value, label: &str) -> String {
    card["rows"].as_array().unwrap().iter().find(|r| r["label"] == label).map(|r| r["value"].as_str().unwrap().to_string()).unwrap_or_else(|| panic!("no {label} in {card}"))
}

/// As the person says yes to the card.
fn approve(app: &App, name: &str, args: Value) -> Value {
    assert!(no(app, name, args.clone()).contains("approval"));
    let card = card(app, name, &args);
    app.tool(&format!("customer_management_{name}"), &args, Some(&card["stamp"]), false).unwrap()
}

struct Set {
    app: Arc<App>,
    firm: i64,
    person: i64,
    deal: i64,
}

fn set() -> Set {
    let app = app();
    let firm = add(&app, "company", json!({ "name": "새벽물류", "domain": "dawn.example" }), json!([]));
    let person = add(&app, "contact", json!({ "last": "오", "first": "유진", "email": "yj@dawn.example" }), json!([]));
    let deal = add(&app, "deal", json!({ "name": "설치", "amount": 1_000_000 }), json!([firm, person]));
    Set { app, firm, person, deal }
}

#[test]
fn declares_every_method() {
    let app = app();
    assert_eq!(app.problems(), Vec::<String>::new());
    let mut names: Vec<&str> = TOOLS.iter().map(|t| t.name).chain(EDITS.iter().map(|e| e.name)).filter_map(|n| n.strip_prefix("customer_management_")).collect();
    names.sort_unstable();
    assert_eq!(names, ["add", "arrange", "duplicates", "edit", "export", "find", "import", "merge", "pipeline", "read", "remove", "setup", "tasks"]);
}

#[test]
fn asks_for_what_cannot_be_taken_back_or_leaves() {
    let app = app();
    assert_eq!(app.contract()["asks"], json!([
        "act.bulk", "act.purge", "act.trash", "comment.remove", "export", "file.out", "file.purge", "file.trash", "import.run", "merge",
        "rec.bulk", "rec.purge", "rec.trash", "sample.clear", "view.remove",
    ]));
}

#[test]
fn finds_and_reads_in_the_words_of_people() {
    let s = set();
    act(&s.app, json!({ "type": "call", "body": "견적 이야기", "at": on("2026-12-29", "15:00"), "links": [s.deal], "people": [s.person] }));
    let found = ok(&s.app, "find", json!({ "kind": "deal", "where": [{ "key": "amount", "op": "gte", "value": 500_000 }, { "key": "stage", "op": "in", "value": ["첫 상담"] }] }));
    assert_eq!((&found["total"], &found["records"][0]["values"]["amount"], &found["records"][0]["values"]["stage"]), (&json!(1), &json!(1_000_000), &json!("첫 상담")));
    assert_eq!(ok(&s.app, "find", json!({ "q": "새벽" }))["company"][0]["name"], "새벽물류");
    let read = ok(&s.app, "read", json!({ "record": "설치", "history": true }));
    assert_eq!((&read["companies"][0]["name"], &read["contacts"][0]["name"]), (&json!("새벽물류"), &json!("오유진")));
    let call = read["activities"].as_array().unwrap().iter().find(|a| a["type"] == "call").unwrap();
    assert_eq!((&call["at"], &call["body"], &call["people"]), (&json!("2026-12-29T15:00"), &json!("견적 이야기"), &json!(["오유진"])));
    let board = ok(&s.app, "pipeline", json!({}));
    assert_eq!((&board["stages"][0]["count"], &board["stages"][0]["weighted"], &board["numbers"]["all"]["sum"]), (&json!(1), &json!(200_000), &json!(1_000_000)));
    let setup = ok(&s.app, "setup", json!({}));
    assert!(setup["fields"]["deal"].as_array().unwrap().iter().any(|f| f["key"] == "stage") && setup["views"]["deal"].is_array());
    assert_eq!(ok(&s.app, "duplicates", json!({ "kind": "contact" }))["total"], 0);
    assert!(no(&s.app, "find", json!({ "kind": "deal", "where": [{ "key": "없음", "op": "is", "value": "x" }] })).contains("error.filter"));
}

#[test]
fn amounts_are_in_whole_units() {
    let s = set();
    go(&s.app, "settings.save", json!({ "currency": "USD" }));
    ok(&s.app, "edit", json!({ "action": "values", "record": s.deal, "values": { "amount": 12.5 } }));
    assert_eq!(go(&s.app, "record", json!({ "id": s.deal }))["rec"]["v"]["amount"], 1250);
    assert_eq!(ok(&s.app, "read", json!({ "record": s.deal }))["record"]["values"]["amount"], 12.5);
}

#[test]
fn adds_records_and_talks() {
    let s = set();
    let person = ok(&s.app, "add", json!({ "what": "contact", "values": { "last": "김", "first": "하늘", "email": "sky@a.example" }, "new_company": "한빛상사" }));
    let read = ok(&s.app, "read", json!({ "record": person["id"] }));
    assert_eq!(read["companies"][0]["name"], "한빛상사");
    let dup = no(&s.app, "add", json!({ "what": "contact", "values": { "first": "누구", "email": "SKY@a.example" } }));
    assert!(dup.contains("김하늘") && dup.contains("Nothing was changed"), "{dup}");
    let call = ok(&s.app, "add", json!({ "what": "call", "records": ["오유진"], "text": "통화함", "at": "2026-12-29T15:00", "outcome": "connected" }));
    assert_eq!(call["records"].as_array().unwrap().len(), 3, "the company and the open deal too");
    let note = ok(&s.app, "add", json!({ "what": "note", "records": ["오유진"], "text": "메모", "only_these": true }));
    assert_eq!(note["records"], json!([s.person]));
    ok(&s.app, "add", json!({ "what": "comment", "activity": call["id"], "text": "확인" }));
    ok(&s.app, "add", json!({ "what": "task", "title": "견적 메일 보내기", "due": "2027-01-04", "records": ["설치"], "remind": 30 }));
    let tasks = ok(&s.app, "tasks", json!({ "tab": "coming" }));
    assert_eq!((&tasks["counts"]["coming"], &tasks["tasks"][0]["task_type"]), (&json!(1), &json!("email")));
    assert!(no(&s.app, "add", json!({ "what": "note", "text": "어디에?" })).contains("records"));
    assert!(no(&s.app, "add", json!({ "what": "call", "records": [s.deal], "text": "x", "at": "어제" })).contains("YYYY-MM-DDTHH:MM"));
}

#[test]
fn a_name_of_several_changes_nothing() {
    let s = set();
    let other = add(&s.app, "contact", json!({ "last": "오", "first": "유진", "job": "대리" }), json!([]));
    let said = no(&s.app, "edit", json!({ "action": "values", "record": "오유진", "values": { "job": "과장" } }));
    assert!(said.contains(&format!("id {other}")) && said.contains(&format!("id {}", s.person)) && said.contains("Nothing was changed"), "{said}");
    assert_eq!(count(&s.app, "SELECT count(*) FROM records WHERE job = '과장'"), 0);
    assert!(no(&s.app, "edit", json!({ "action": "values", "record": "없는 사람", "values": { "job": "x" } })).contains("Nothing is named"));
}

#[test]
fn a_change_of_the_assistant_is_kept_as_its_own() {
    let s = set();
    let out = ok(&s.app, "edit", json!({ "action": "values", "record": "오유진", "values": { "job": "과장", "lifecycle": "customer" } }));
    assert_eq!(go(&s.app, "history", json!({ "id": s.person, "field": "job" }))["rows"][0]["how"], "assistant");
    ok(&s.app, "edit", json!({ "action": "undo", "batch": out["batch"] }));
    assert_eq!(go(&s.app, "record", json!({ "id": s.person }))["rec"]["v"]["job"], Value::Null);
    let odd = no(&s.app, "edit", json!({ "action": "values", "record": s.person, "values": { "quiet_days": 1 } }));
    assert!(odd.contains("no field `quiet_days`") && odd.contains("lifecycle"), "{odd}");
}

#[test]
fn moves_a_deal_only_when_the_stage_has_what_it_needs() {
    let s = set();
    let to = |values: Value| json!({ "action": "move", "record": "설치", "stage": "실패", "values": values });
    let said = no(&s.app, "edit", to(json!({})));
    assert!(said.contains("lost_reason") && said.contains("Nothing was changed"), "{said}");
    ok(&s.app, "edit", to(json!({ "lost_reason": "예산" })));
    let rec = ok(&s.app, "read", json!({ "record": s.deal }))["record"].clone();
    assert_eq!((&rec["values"]["stage"], &rec["values"]["close"]), (&json!("실패"), &json!("2026-12-30")));
    assert!(no(&s.app, "edit", json!({ "action": "move", "record": "설치", "stage": "공룡" })).contains("첫 상담"));
}

#[test]
fn links_copies_and_marks() {
    let s = set();
    let firm = add(&s.app, "company", json!({ "name": "한빛상사" }), json!([]));
    ok(&s.app, "edit", json!({ "action": "link", "record": "설치", "records": ["한빛상사"] }));
    ok(&s.app, "edit", json!({ "action": "primary", "record": s.deal, "company": firm }));
    assert_eq!(ok(&s.app, "read", json!({ "record": s.deal }))["record"]["company"], "한빛상사");
    ok(&s.app, "edit", json!({ "action": "unlink", "record": s.deal, "records": [s.firm] }));
    let copy = ok(&s.app, "edit", json!({ "action": "copy", "record": "오유진", "values": { "first": "유나" } }));
    let read = ok(&s.app, "read", json!({ "record": copy["id"] }));
    assert_eq!((&read["record"]["name"], &read["record"]["values"]["email"], &read["companies"][0]["name"]), (&json!("오유나"), &Value::Null, &json!("새벽물류")));
    let task = act(&s.app, json!({ "type": "task", "title": "전화", "due": "2026-12-30", "links": [s.deal] }));
    ok(&s.app, "edit", json!({ "action": "activity", "activity": task, "title": "전화하기", "due": "2027-01-05" }));
    ok(&s.app, "edit", json!({ "action": "pin", "activity": task, "record": s.deal }));
    ok(&s.app, "edit", json!({ "action": "done", "activity": task }));
    assert_eq!(count(&s.app, "SELECT count(*) FROM activities WHERE title = '전화하기' AND done_at IS NOT NULL"), 1);
}

#[test]
fn many_at_once_show_a_card() {
    let s = set();
    let args = json!({ "action": "values_many", "records": ["오유진"], "values": { "lifecycle": "customer" } });
    let shown = card(&s.app, "edit", &args);
    assert_eq!((row(&shown, "개수"), row(&shown, "대상"), row(&shown, "관계 단계")), ("1".into(), "오유진".into(), "고객".into()));
    approve(&s.app, "edit", args.clone());
    let old = card(&s.app, "edit", &args);
    go(&s.app, "rec.edit", json!({ "id": s.person, "set": { "job": "과장" } }));
    let late = s.app.tool("customer_management_edit", &args, Some(&old["stamp"]), false).unwrap_err().1;
    assert!(late.contains("no longer"), "{late}");
    approve(&s.app, "edit", json!({ "action": "move_many", "records": [s.deal], "stage": "제안" }));
    approve(&s.app, "edit", json!({ "action": "task_for_each", "records": [s.deal, s.firm], "title": "인사", "due": "2027-01-04" }));
    let ids: Vec<Value> = ok(&s.app, "tasks", json!({}))["tasks"].as_array().unwrap().iter().map(|t| t["id"].clone()).collect();
    assert_eq!(ids.len(), 2);
    approve(&s.app, "edit", json!({ "action": "done_many", "activities": ids }));
    assert_eq!(ok(&s.app, "tasks", json!({}))["counts"]["done"], 2);
}

#[test]
fn removes_restores_and_purges() {
    let s = set();
    act(&s.app, json!({ "type": "note", "body": "여기에만", "links": [s.person] }));
    act(&s.app, json!({ "type": "note", "body": "거래처에도", "links": [s.person, s.firm] }));
    let args = json!({ "action": "records", "records": ["오유진"] });
    let shown = card(&s.app, "remove", &args);
    assert_eq!((row(&shown, "대상"), row(&shown, "함께 사라지는 활동")), ("오유진".into(), "1".into()));
    approve(&s.app, "remove", args);
    assert_eq!(ok(&s.app, "setup", json!({}))["trash"][0]["id"], s.person);
    ok(&s.app, "edit", json!({ "action": "restore", "records": [s.person] }));
    assert!(no(&s.app, "remove", json!({ "action": "purge", "records": [s.person] })).contains("not in the trash"));
    approve(&s.app, "remove", json!({ "action": "records", "records": [s.person] }));
    assert_eq!(row(&card(&s.app, "remove", &json!({ "action": "purge", "records": [s.person] })), "알아 둘 점"), "되살릴 수 없어요.");
    approve(&s.app, "remove", json!({ "action": "purge", "records": [s.person] }));
    assert_eq!(count(&s.app, &format!("SELECT count(*) FROM records WHERE id = {}", s.person)), 0);
    let note = act(&s.app, json!({ "type": "note", "body": "지울 메모", "links": [s.firm, s.deal] }));
    let shown = card(&s.app, "remove", &json!({ "action": "activities", "activities": [note] }));
    assert_eq!((row(&shown, "대상"), row(&shown, "사라지는 자리(기록 수)")), ("지울 메모".into(), "2".into()));
    let comment = go(&s.app, "comment.save", json!({ "activity": note, "body": "댓글" }))["id"].clone();
    approve(&s.app, "remove", json!({ "action": "comment", "comment": comment }));
    assert!(no(&s.app, "remove", json!({ "action": "sample" })).contains("no sample"));
    ok(&s.app, "add", json!({ "what": "sample" }));
    approve(&s.app, "remove", json!({ "action": "sample" }));
    assert_eq!(count(&s.app, "SELECT count(*) FROM records WHERE sample = 1"), 0);
}

#[test]
fn a_merge_shows_every_value_that_stays() {
    let s = set();
    let other = add(&s.app, "contact", json!({ "last": "오", "first": "유진아", "job": "과장", "city": "부산" }), json!([]));
    go(&s.app, "rec.edit", json!({ "id": s.person, "set": { "city": "서울" } }));
    let args = json!({ "action": "merge", "keep": s.person, "drop": other, "take": ["city"] });
    let shown = card(&s.app, "merge", &args);
    assert_eq!((row(&shown, "남는 기록"), row(&shown, "직함"), row(&shown, "도시"), row(&shown, "이메일")), ("오유진".into(), "과장".into(), "부산".into(), "yj@dawn.example".into()));
    approve(&s.app, "merge", args);
    let v = go(&s.app, "record", json!({ "id": s.person }))["rec"]["v"].clone();
    assert_eq!((&v["job"], &v["city"], &v["first"]), (&json!("과장"), &json!("부산"), &json!("유진")));
    assert!(no(&s.app, "merge", json!({ "action": "merge", "keep": s.person, "drop": s.firm })).contains("is a company"));
}

#[test]
fn imports_with_the_numbers_on_the_card() {
    let s = set();
    let args = json!({ "action": "run", "what": "contact", "text": "이름,메일주소록,직함\n오유진,yj@dawn.example,과장\n김하늘,sky@a.example,\n박하나,틀린메일,", "columns": [{ "title": "메일주소록", "field": "contact.email" }] });
    let mut look = args.clone();
    look["action"] = json!("check");
    let was = count(&s.app, "SELECT count(*) FROM records");
    let got = ok(&s.app, "import", look);
    assert_eq!((&got["counts"]["added"], &got["columns"][1]["field"]), (&json!(1), &json!("contact.email")));
    let shown = card(&s.app, "import", &args);
    assert_eq!(["새로 만듦", "고침", "건너뜀", "틀려서 빼는 줄"].map(|l| row(&shown, l)), ["1", "1", "0", "1"]);
    assert_eq!(count(&s.app, "SELECT count(*) FROM records"), was);
    let done = approve(&s.app, "import", args)["result"].clone();
    assert_eq!((&done["added"], &done["edited"]), (&json!(1), &json!(1)));
    let back = json!({ "action": "undo", "batch": done["batch"] });
    assert!(no(&s.app, "edit", back.clone()).contains("import"));
    let shown = card(&s.app, "import", &back);
    assert_eq!((row(&shown, "사라지는 기록"), row(&shown, "값을 되돌리는 기록")), ("1".into(), "1".into()));
    approve(&s.app, "import", back);
    assert_eq!(count(&s.app, "SELECT count(*) FROM records"), was);
}

#[test]
fn an_export_gives_the_app_its_file() {
    let s = set();
    let args = json!({ "action": "csv", "kind": "deal", "columns": ["name", "amount"], "where": [{ "key": "amount", "op": "gte", "value": 1 }] });
    assert_eq!((row(&card(&s.app, "export", &args), "개수"), row(&card(&s.app, "export", &args), "열")), ("1".into(), "이름, 금액".into()));
    let out = approve(&s.app, "export", args);
    let file = s.app.env().data.join(out["files"][0].as_str().unwrap());
    assert!(std::fs::read_to_string(file).unwrap().contains("설치,1000000"));
    assert!(no(&s.app, "export", json!({ "action": "csv", "kind": "deal", "q": "없는 것" })).contains("Nothing fits"));
}

#[test]
fn arranges_stages_views_and_settings() {
    let s = set();
    let names = || go(&s.app, "boot", json!({}))["stages"].as_array().unwrap().iter().map(|x| x["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    ok(&s.app, "arrange", json!({ "action": "stage_add", "name": "시연", "prob": 50, "before": "제안" }));
    assert_eq!(names()[..4], ["첫 상담", "조건 확인", "시연", "제안"]);
    ok(&s.app, "arrange", json!({ "action": "stage_edit", "stage": "시연", "name": "현장 시연", "required": ["amount"] }));
    let mut order: Vec<String> = names().into_iter().filter(|n| n != "성사" && n != "실패").collect();
    order.swap(0, 1);
    ok(&s.app, "arrange", json!({ "action": "stage_order", "stages": order }));
    assert_eq!(names()[..2], ["조건 확인", "첫 상담"]);
    assert!(no(&s.app, "arrange", json!({ "action": "stage_remove", "stage": "첫 상담" })).contains("cannot be removed"));
    approve(&s.app, "arrange", json!({ "action": "stage_remove", "stage": "현장 시연" }));
    assert_eq!(names().len(), 7);
    let view = ok(&s.app, "arrange", json!({ "action": "view", "kind": "deal", "name": "큰 거래", "where": [{ "key": "amount", "op": "gte", "value": 10 }], "layout": "table" }));
    let shown = card(&s.app, "arrange", &json!({ "action": "view_remove", "view": view["id"] }));
    assert_eq!((row(&shown, "보기"), row(&shown, "종류")), ("큰 거래".into(), "거래".into()));
    approve(&s.app, "arrange", json!({ "action": "view_remove", "view": view["id"] }));
    ok(&s.app, "arrange", json!({ "action": "settings", "me": "이서준" }));
    let money = json!({ "action": "currency", "currency": "USD" });
    assert_eq!((row(&card(&s.app, "arrange", &money), "통화"), row(&card(&s.app, "arrange", &money), "금액이 있는 거래")), ("원 → 달러".into(), "1".into()));
    approve(&s.app, "arrange", money);
    assert_eq!(go(&s.app, "record", json!({ "id": s.deal }))["rec"]["v"]["amount"], 100_000_000);
}

#[test]
fn a_change_reaches_the_open_screen() {
    let s = set();
    let rev = || go(&s.app, "rev", json!({}))["rev"].as_i64().unwrap();
    let was = rev();
    ok(&s.app, "add", json!({ "what": "note", "records": [s.deal], "text": "메모" }));
    let then = rev();
    ok(&s.app, "edit", json!({ "action": "values", "record": s.deal, "values": { "priority": "high" } }));
    assert!(was < then && then < rev());
    assert_eq!(at("10:00"), crate::cx::now());
}

#[test]
fn names_every_deal_that_stands_still() {
    let s = set();
    let app = &s.app;
    let c = app.db().unwrap();
    let ids: Vec<i64> = (0..55).map(|n| add(app, "deal", json!({ "name": format!("멈춤 {n}") }), json!([]))).collect();
    let stage = "(SELECT stage FROM records WHERE id = ?1)";
    for n in 0..3 {
        let won = add(app, "deal", json!({ "name": format!("성사 {n}") }), json!([]));
        c.execute(&format!("INSERT INTO stage_log (deal, stage, in_at, out_at) VALUES (?1, {stage}, 0, 172800000)"), [won]).unwrap();
        c.execute("UPDATE records SET stage = (SELECT id FROM stages WHERE kind = 'won') WHERE id = ?1", [won]).unwrap();
    }
    for id in &ids {
        c.execute("UPDATE stage_log SET in_at = in_at - 30 * 86400000 WHERE deal = ?1", [id]).unwrap();
    }
    let board = ok(app, "pipeline", json!({}));
    assert_eq!((board["stuck_total"].as_i64(), board["stuck"].as_array().map(Vec::len)), (Some(55), Some(55)));
}
