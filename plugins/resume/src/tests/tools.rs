use super::{call, job, jobs, make};
use crate::app::App;
use crate::mcp::Server;
use crate::tools;
use base64::Engine as _;
use serde_json::{Value, json};

fn edit(app: &App, args: Value) -> Value {
    tools::call(app, "resume_edit", &args, None, false).unwrap_or_else(|e| panic!("{args}: {e:?}"))["result"].clone()
}

fn refused(app: &App, args: Value) -> String {
    tools::call(app, "resume_edit", &args, None, false).unwrap_err().1
}

fn get(app: &App, id: &Value) -> Value {
    tools::call(app, "resume_get", &json!({ "resume": id }), None, false).unwrap()["result"].clone()
}

#[test]
fn writes_a_whole_resume_by_tools() {
    let app = App::test("ko");
    let id = edit(&app, json!({ "action": "create", "name": "지원서", "level": 2 }))["resume"].clone();
    let r = get(&app, &id);
    edit(&app, json!({ "action": "contact", "resume": id, "rev": r["contact"]["rev"], "contact": { "name": "김하늘", "linkedin": "https://linkedin.com/in/ha/" } }));
    edit(&app, json!({ "action": "summary", "resume": id, "rev": r["summary"]["rev"], "text": "온라인 판매를 맡아 온 마케터" }));
    let added = tools::call(&app, "resume_edit", &json!({ "action": "add", "resume": id, "section": "projects", "entries": [
        { "f": { "title": "입점 돕기", "start": "2022.4 ~ 2022.9" }, "did": ["• 가게 [__]곳 지원"] }, { "f": { "title": "지도 만들기", "start": "2024" } } ] }), None, false).unwrap();
    assert!(added["summary"].as_str().unwrap().contains("[__] is left in 1"));
    let first = added["result"]["entries"].as_array().unwrap().iter().find(|e| e["rev"].is_i64()).unwrap().clone();
    let r = get(&app, &id);
    assert_eq!((&r["contact"]["linkedin"], &r["pages"], r["blanks"].as_array().unwrap().len()), (&json!("ha"), &json!(1), 1));
    let projects = r["sections"].as_array().unwrap().iter().find(|s| s["kind"] == "projects").unwrap();
    assert_eq!((&projects["shown"], &projects["entries"][1]["did"][0], &projects["entries"][1]["f"]["end"]), (&json!(true), &json!("가게 [__]곳 지원"), &json!("2022-09")));
    assert!(r["check"][format!("projects/{}", projects["entries"][1]["id"])].is_array());

    let update = |rev: &Value| json!({ "action": "update", "resume": id, "section": "projects", "entry": first["entry"], "rev": rev, "f": { "org": "봉사 모임" } });
    edit(&app, update(&first["rev"]));
    assert!(refused(&app, update(&first["rev"])).contains("changed after you read it"));
    assert!(refused(&app, json!({ "action": "add", "resume": id, "section": "awards", "entries": [{ "f": { "name": "상" } }] })).contains("`issuer`"));
    assert!(refused(&app, json!({ "action": "add", "resume": id, "section": "awards", "entries": [{ "f": { "prize": "상" } }] })).contains("no field `prize`"));
    assert!(refused(&app, json!({ "action": "move", "resume": id, "section": "projects", "entry": first["entry"], "to": 0 })).contains("by_date"));
    assert!(refused(&app, json!({ "action": "look", "resume": id, "look": { "template": "fancy" } })).contains("basic"));
    assert!(refused(&app, json!({ "action": "update", "resume": id })).contains("needs `section`, `entry`, `rev`"));
    assert!(refused(&app, json!({ "action": "undo", "resume": 99 })).contains("resume_list"));

    edit(&app, json!({ "action": "move", "resume": id, "section": "projects", "to": 0 }));
    assert_eq!(get(&app, &id)["sections"][0]["kind"], "projects");
    edit(&app, json!({ "action": "hide", "resume": id, "section": "projects" }));
    edit(&app, json!({ "action": "show", "resume": id, "section": "projects" }));
    edit(&app, json!({ "action": "hide", "resume": id, "section": "projects", "ids": [first["entry"]] }));
    edit(&app, json!({ "action": "look", "resume": id, "look": { "template": "navy", "size": 40 } }));
    assert_eq!(get(&app, &id)["look"]["size"], 16.0);
    edit(&app, json!({ "action": "undo", "resume": id }));
    assert_eq!(get(&app, &id)["look"]["template"], "basic");
    assert_eq!(edit(&app, json!({ "action": "fit", "resume": id }))["pages"], 1);
    let only = tools::call(&app, "resume_get", &json!({ "resume": id, "sections": ["projects"] }), None, false).unwrap()["result"].clone();
    assert!(only["contact"].is_null() && only["sections"].as_array().unwrap().len() == 1);
    assert_eq!(tools::call(&app, "resume_choices", &json!({}), None, false).unwrap()["result"]["templates"].as_array().unwrap().len(), 18);
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = App::test("ko");
    let id = make(&app, "지원서");
    let ids: Vec<i64> = (0..7).map(|n| job(&app, id, "점장", &format!("가게 {n}"), "", &[])).collect();
    let args = json!({ "action": "delete_entries", "resume": id, "section": "experience", "ids": ids });
    assert!(refused(&app, args.clone()).contains("approval"));
    let card = tools::card(&app, "resume_edit", &args, "ko").unwrap();
    let rows: Vec<(&str, &str)> = card["rows"].as_array().unwrap().iter().map(|r| (r["label"].as_str().unwrap(), r["value"].as_str().unwrap())).collect();
    assert_eq!(rows[..3], [("이력서", "지원서"), ("구역", "경력"), ("수", "7")]);
    assert_eq!(rows[3].1.lines().count(), 6);
    call(&app, "entry.save", json!({ "id": id, "section": "experience", "entry": ids[0], "force": true, "f": { "company": "새 이름" }, "did": [] }));
    assert!(tools::call(&app, "resume_edit", &args, Some(&card["stamp"]), false).unwrap_err().1.contains("changed after"));
    let card = tools::card(&app, "resume_edit", &args, "ko").unwrap();
    tools::call(&app, "resume_edit", &args, Some(&card["stamp"]), false).unwrap();
    assert!(jobs(&call(&app, "open", json!({ "id": id }))).is_empty());
    assert_eq!(jobs(&call(&app, "undo", json!({ "id": id }))["open"]).len(), 7);

    let jpg = base64::engine::general_purpose::STANDARD.encode([0xFF, 0xD8, 0xFF, 0]);
    call(&app, "photo.put", json!({ "id": id, "jpg": jpg }));
    call(&app, "sample.load", json!({}));
    for args in [json!({ "action": "clear_photo", "resume": id }), json!({ "action": "clear_sample" }), json!({ "action": "delete", "resume": id })] {
        let card = tools::card(&app, "resume_edit", &args, "ko").unwrap();
        assert!(!card.to_string().contains("card."), "{card}");
        tools::call(&app, "resume_edit", &args, Some(&card["stamp"]), false).unwrap();
    }
    assert_eq!(call(&app, "state", json!({}))["list"], json!([]));
    assert!(tools::card(&app, "resume_edit", &json!({ "action": "undo", "resume": 1 }), "ko").is_err());
}

#[test]
fn makes_a_file_only_without_blanks() {
    let app = App::test("ko");
    let id = make(&app, "지원서");
    let export = |v: Value| tools::call(&app, "resume_export", &json!({ "resume": id, "kind": "pdf", "allow_blanks": v }), None, false);
    assert!(export(json!(null)).unwrap_err().1.contains("empty"));
    job(&app, id, "", "A", "", &["매출 [__]% 개선"]);
    let no = export(json!(null)).unwrap();
    assert_eq!((&no["result"]["made"], &no["result"]["blanks"][0]["field"], &no["files"]), (&json!(false), &json!("did"), &Value::Null));
    let yes = export(json!(true)).unwrap();
    assert!(app.env().data.join(yes["files"][0].as_str().unwrap()).exists());
}

#[test]
fn reads_a_pasted_resume() {
    let app = App::test("ko");
    let v = edit(&app, json!({ "action": "import_text", "text": "김하늘\na@example.com\n취미는 등산\n\n경력\n들꽃상점 2020.3 - 현재\n- 매출 3억 달성" }));
    assert_eq!((&v["read_by"], &v["not_placed"]), (&json!("rules"), &json!(["취미는 등산"])));
    assert_eq!(jobs(&call(&app, "open", json!({ "id": v["resume"] }))), ["들꽃상점"]);
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = App::test("ko");
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    assert!(tools::list(true).iter().all(|t| t["ask"].is_null()));
    assert_eq!(tools::list(false)[3]["ask"], json!(["delete_entries", "delete", "clear_photo", "clear_sample"]));
    let names: Vec<Value> = tools::list(false).iter().map(|t| t["name"].clone()).collect();
    assert_eq!(names, ["resume_list", "resume_get", "resume_choices", "resume_edit", "resume_export", "resume_from_job_applications", "resume_own_careers"]);
    assert!(tools::list(false)[3]["inputSchema"]["properties"].as_object().unwrap().values().all(|v| !v.is_null()));
    let made = server.call("resume_edit", &json!({ "action": "load_sample" }));
    assert!(made["isError"].is_null());
    assert_eq!(server.call("resume_edit", &json!({ "action": "clear_sample" }))["isError"], true);
    assert_eq!(server.call("resume_nothing", &json!({}))["isError"], true);
    assert!(server.call("resume_list", &json!({}))["content"][0]["text"].as_str().unwrap().starts_with("1 resume"));
}
