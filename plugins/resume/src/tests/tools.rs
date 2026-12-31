use super::{call, job, jobs, make};
use crate::app::App;
use crate::mcp::Server;
use crate::tools::{self, EDIT, EDIT_ENTRY, EDIT_LOOK, EDIT_PHOTO, EDIT_VERSION, SAMPLE};
use crate::{app::METHODS, db};
use base64::Engine as _;
use serde_json::{Value, json};

fn run(app: &App, tool: &str, args: Value) -> Value {
    tools::call(app, tool, &args, None, false).unwrap_or_else(|e| panic!("{tool} {args}: {e:?}"))["result"].clone()
}

fn refused(app: &App, tool: &str, args: Value) -> String {
    tools::call(app, tool, &args, None, false).unwrap_err().1
}

fn get(app: &App, id: &Value) -> Value {
    tools::call(app, "resume_get", &json!({ "resume": id }), None, false).unwrap()["result"].clone()
}

#[test]
fn writes_a_whole_resume_by_tools() {
    let app = App::test("ko");
    let id = run(&app, EDIT, json!({ "action": "create", "name": "지원서", "level": 2 }))["resume"].clone();
    let r = get(&app, &id);
    run(&app, EDIT, json!({ "action": "contact", "resume": id, "rev": r["contact"]["rev"], "contact": { "name": "김하늘", "linkedin": "https://linkedin.com/in/ha/" } }));
    run(&app, EDIT, json!({ "action": "summary", "resume": id, "rev": r["summary"]["rev"], "text": "온라인 판매를 맡아 온 마케터" }));
    let added = tools::call(&app, EDIT_ENTRY, &json!({ "action": "add", "resume": id, "section": "projects", "entries": [
        { "f": { "title": "입점 돕기", "start": "2022.4 ~ 2022.9" }, "did": ["• 가게 [__]곳 지원"] }, { "f": { "title": "지도 만들기", "start": "2024" } } ] }), None, false).unwrap();
    assert!(added["summary"].as_str().unwrap().contains("[__] is left in 1"));
    let first = added["result"]["entries"].as_array().unwrap().iter().find(|e| e["rev"].is_i64()).unwrap().clone();
    let r = get(&app, &id);
    assert_eq!((&r["contact"]["linkedin"], &r["pages"], r["blanks"].as_array().unwrap().len()), (&json!("ha"), &json!(1), 1));
    let projects = r["sections"].as_array().unwrap().iter().find(|s| s["kind"] == "projects").unwrap();
    assert_eq!((&projects["shown"], &projects["entries"][1]["did"][0], &projects["entries"][1]["f"]["end"]), (&json!(true), &json!("가게 [__]곳 지원"), &json!("2022-09")));
    assert!(r["check"][format!("projects/{}", projects["entries"][1]["id"])].is_array());

    let update = |rev: &Value| json!({ "action": "update", "resume": id, "section": "projects", "entry": first["entry"], "rev": rev, "f": { "org": "봉사 모임" } });
    run(&app, EDIT_ENTRY, update(&first["rev"]));
    assert!(refused(&app, EDIT_ENTRY, update(&first["rev"])).contains("changed after you read it"));
    assert!(refused(&app, EDIT_ENTRY, json!({ "action": "add", "resume": id, "section": "awards", "entries": [{ "f": { "name": "상" } }] })).contains("`issuer`"));
    assert!(refused(&app, EDIT_ENTRY, json!({ "action": "add", "resume": id, "section": "awards", "entries": [{ "f": { "prize": "상" } }] })).contains("no field `prize`"));
    assert!(refused(&app, EDIT_ENTRY, json!({ "action": "move", "resume": id, "section": "projects", "entry": first["entry"], "to": 0 })).contains("by_date"));
    assert!(refused(&app, EDIT_LOOK, json!({ "action": "set", "resume": id, "look": { "template": "fancy" } })).contains("basic"));
    assert!(refused(&app, EDIT_ENTRY, json!({ "action": "update", "resume": id })).contains("`update` needs `section`"));
    assert!(refused(&app, EDIT, json!({ "action": "undo", "resume": 99 })).contains("resume_list"));

    run(&app, EDIT, json!({ "action": "section", "resume": id, "section": "projects", "to": 0 }));
    assert_eq!(get(&app, &id)["sections"][0]["kind"], "projects");
    run(&app, EDIT, json!({ "action": "usual_order", "resume": id }));
    assert_eq!(get(&app, &id)["sections"][0]["kind"], "summary");
    run(&app, EDIT, json!({ "action": "section", "resume": id, "section": "projects", "shown": false, "title": "해 본 일" }));
    assert_eq!(get(&app, &id)["sections"][2]["title"], "해 본 일");
    run(&app, EDIT, json!({ "action": "undo", "resume": id }));
    run(&app, EDIT_ENTRY, json!({ "action": "hide", "resume": id, "section": "projects", "ids": [first["entry"]] }));
    run(&app, EDIT_LOOK, json!({ "action": "set", "resume": id, "look": { "template": "navy", "size": 16 } }));
    assert_eq!(get(&app, &id)["look"]["size"], 16.0);
    run(&app, EDIT, json!({ "action": "undo", "resume": id }));
    assert_eq!(get(&app, &id)["look"]["template"], "basic");
    assert_eq!(run(&app, EDIT_LOOK, json!({ "action": "fit", "resume": id }))["pages"], 1);
    let only = tools::call(&app, "resume_get", &json!({ "resume": id, "sections": ["projects"] }), None, false).unwrap()["result"].clone();
    assert!(only["contact"].is_null() && only["sections"].as_array().unwrap().len() == 1);
    assert_eq!(tools::call(&app, "resume_choices", &json!({}), None, false).unwrap()["result"]["templates"].as_array().unwrap().len(), 18);
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = App::test("ko");
    let id = make(&app, "지원서");
    let ids: Vec<i64> = (0..7).map(|n| job(&app, id, "점장", &format!("가게 {n}"), "", &[])).collect();
    let args = json!({ "action": "delete", "resume": id, "section": "experience", "ids": ids });
    assert!(refused(&app, EDIT_ENTRY, args.clone()).contains("approval"));
    let card = tools::card(&app, EDIT_ENTRY, &args, "ko").unwrap();
    let rows: Vec<(&str, &str)> = card["rows"].as_array().unwrap().iter().map(|r| (r["label"].as_str().unwrap(), r["value"].as_str().unwrap())).collect();
    assert_eq!(rows[..3], [("이력서", "지원서"), ("구역", "경력"), ("수", "7")]);
    assert_eq!(rows[3].1.lines().count(), 6);
    call(&app, "entry.save", json!({ "id": id, "section": "experience", "entry": ids[0], "force": true, "f": { "company": "새 이름" }, "did": [] }));
    assert!(tools::call(&app, EDIT_ENTRY, &args, Some(&card["stamp"]), false).unwrap_err().1.contains("changed after"));
    let card = tools::card(&app, EDIT_ENTRY, &args, "ko").unwrap();
    tools::call(&app, EDIT_ENTRY, &args, Some(&card["stamp"]), false).unwrap();
    assert!(jobs(&call(&app, "open", json!({ "id": id }))).is_empty());
    assert_eq!(jobs(&call(&app, "undo", json!({ "id": id }))["open"]).len(), 7);

    let jpg = base64::engine::general_purpose::STANDARD.encode([0xFF, 0xD8, 0xFF, 0]);
    call(&app, "photo.put", json!({ "id": id, "jpg": jpg }));
    call(&app, "sample.load", json!({}));
    for (tool, args) in [(EDIT_PHOTO, json!({ "action": "delete", "resume": id })), (SAMPLE, json!({ "action": "clear" })), (EDIT, json!({ "action": "delete", "resume": id }))] {
        let card = tools::card(&app, tool, &args, "ko").unwrap();
        assert!(!card.to_string().contains("card."), "{card}");
        tools::call(&app, tool, &args, Some(&card["stamp"]), false).unwrap();
    }
    assert_eq!(call(&app, "state", json!({}))["list"], json!([]));
    assert!(tools::card(&app, EDIT, &json!({ "action": "undo", "resume": 1 }), "ko").is_err());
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
    let v = run(&app, EDIT, json!({ "action": "import_text", "text": "김하늘\na@example.com\n취미는 등산\n\n경력\n들꽃상점 2020.3 - 현재\n- 매출 3억 달성" }));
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
    let names = |outside: bool| tools::list(outside).iter().map(|t| t["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let reads = ["resume_list", "resume_get", "resume_choices", "resume_versions", "resume_export", "resume_from_job_applications", "resume_own_careers"];
    assert_eq!(names(false), [&reads[..], &[EDIT, EDIT_ENTRY, EDIT_LOOK, EDIT_VERSION, EDIT_PHOTO, SAMPLE]].concat());
    assert_eq!(names(true), [&reads[..], &[EDIT, EDIT_ENTRY, EDIT_LOOK, EDIT_VERSION, SAMPLE]].concat(), "a tool that only asks is not offered where nobody can answer");
    assert!(tools::list(true).iter().all(|t| t["ask"].is_null() && t["covers"].is_null() && !t.to_string().contains("approves it on a card")));
    let made = server.call(SAMPLE, &json!({ "action": "load" }));
    assert!(made["isError"].is_null());
    for (name, args) in [(SAMPLE, json!({ "action": "clear" })), (EDIT, json!({ "action": "delete", "resume": 1 })), (EDIT_PHOTO, json!({ "action": "delete", "resume": 1 })), ("resume_nothing", json!({}))] {
        assert_eq!(server.call(name, &args)["isError"], true, "{name}");
    }
    assert!(server.call("resume_list", &json!({}))["content"][0]["text"].as_str().unwrap().starts_with("1 resume"));
}

#[test]
fn every_part_of_the_screen_and_the_storage_is_declared() {
    let (told, list) = (tools::contract(), tools::list(false));
    let covered: Vec<&str> = list.iter().flat_map(|t| t["covers"].as_array().unwrap()).map(|m| m.as_str().unwrap()).collect();
    for m in METHODS {
        assert!(covered.contains(m) != told["left_out"][m].is_string(), "{m} is either covered or left out");
    }
    assert!(covered.iter().copied().chain(told["left_out"].as_object().unwrap().keys().map(String::as_str)).all(|m| METHODS.contains(&m)));
    assert_eq!(told["asks"], json!(["delete", "entry.delete", "photo.delete", "sample.clear"]));
    let app = App::test("ko");
    let tables = db::all(&app.db().unwrap(), "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name", [], |r| r.get::<_, String>(0)).unwrap();
    let mut named: Vec<&String> = told["data"].as_object().unwrap().keys().collect();
    named.sort();
    assert_eq!(named, tables.iter().collect::<Vec<_>>());
}

#[test]
fn drops_nothing_it_was_given_without_a_word() {
    let app = App::test("ko");
    let id = make(&app, "지원서");
    let entry = job(&app, id, "점장", "들꽃상점", "2020", &["그대로"]);
    let rev = get(&app, &json!(id))["sections"][1]["entries"][0]["rev"].clone();
    let before = get(&app, &json!(id));
    let new = |section: &str, e: Value| json!({ "action": "add", "resume": id, "section": section, "entries": [e] });
    let update = |more: Value| {
        let mut a = json!({ "action": "update", "resume": id, "section": "experience", "entry": entry, "rev": rev });
        a.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        a
    };
    let look = |v: Value| json!({ "action": "set", "resume": id, "look": v });
    for (tool, args, says) in [
        ("resume_list", json!({ "all": true }), "takes nothing, not `all`"),
        ("resume_get", json!({ "resume": id.to_string() }), "`resume` must be a whole number"),
        ("resume_get", json!({ "resume": id, "sections": ["experiences"] }), "`sections[0]` must be one of"),
        ("resume_versions", json!({ "resume": id, "id": 1 }), "does not take `id`"),
        ("resume_versions", json!({ "resume": id, "version": 99 }), "No such version"),
        ("resume_export", json!({ "resume": id, "kind": "doc" }), "`kind` must be one of: pdf, docx"),
        ("resume_export", json!({ "resume": id, "kind": "pdf", "allow_blanks": "false" }), "`allow_blanks` must be true or false"),
        (EDIT, json!({ "action": "add", "resume": id }), "`action` of resume_edit must be one of"),
        (EDIT, json!({ "action": "create", "name": "a", "level": 9 }), "`level` must be from 0 to 6"),
        (EDIT, json!({ "action": "create", "name": "a", "lang": "kr" }), "`lang` must be one of"),
        (EDIT, json!({ "action": "settings", "resume": id, "rev": 1 }), "needs one or more of `name`"),
        (EDIT, json!({ "action": "settings", "resume": id, "rev": 1, "target": { "job": "a" } }), "`target` does not take `job`"),
        (EDIT, json!({ "action": "contact", "resume": id, "rev": 1, "contact": { "mail": "a@b.c" } }), "`contact` does not take `mail`"),
        (EDIT, json!({ "action": "contact", "resume": id, "rev": 1, "contact": { "phone": 1012345678 } }), "`contact.phone` must be text"),
        (EDIT, json!({ "action": "contact", "resume": id, "rev": 1, "contact": {} }), "`contact` must hold what to change"),
        (EDIT, json!({ "action": "section", "resume": id, "section": "skills" }), "needs one or more of `title`"),
        (EDIT, json!({ "action": "section", "resume": id, "section": "skills", "by_date": true }), "no dates to sort by"),
        (EDIT, json!({ "action": "section", "resume": id, "section": "skills", "to": -1 }), "`to` must be 0 or more"),
        (EDIT_ENTRY, new("experience", json!({ "f": { "company": "a" }, "sentences": [] })), "`entries[0]` does not take `sentences`"),
        (EDIT_ENTRY, new("experience", json!({ "f": { "company": 7 } })), "`entries[0].f.company` must be text"),
        (EDIT_ENTRY, new("experience", json!({ "f": { "company": "a" }, "did": [1] })), "`entries[0].did[0]` must be text"),
        (EDIT_ENTRY, new("skills", json!({ "f": { "text": "엑셀" }, "did": ["표"] })), "have no sentences"),
        (EDIT_ENTRY, new("references", json!({ "f": { "name": "a", "email": "a@b.c", "relation": "친구" } })), "`relation` must be one of"),
        (EDIT_ENTRY, update(json!({})), "needs one or more of `f`"),
        (EDIT_ENTRY, update(json!({ "f": {} })), "needs one or more of `f`"),
        (EDIT_ENTRY, update(json!({ "f": { "prize": "상" } })), "no field `prize`"),
        (EDIT_ENTRY, json!({ "action": "hide", "resume": id, "section": "experience" }), "needs `ids`"),
        (EDIT_ENTRY, json!({ "action": "hide", "resume": id, "section": "experience", "ids": [entry.to_string()] }), "`ids[0]` must be a whole number"),
        (EDIT_ENTRY, json!({ "action": "delete", "resume": id, "section": "experience", "ids": [] }), "`ids` must hold 1 to 50"),
        (EDIT_LOOK, look(json!({ "size": 40 })), "`look.size` must be from 6"),
        (EDIT_LOOK, look(json!({ "size": "12" })), "`look.size` must be a number"),
        (EDIT_LOOK, look(json!({ "colour": "red" })), "`look` does not take `colour`"),
        (EDIT_LOOK, look(json!({})), "`look` must hold what to change"),
        (EDIT_LOOK, json!({ "action": "star", "templates": ["fancy"], "on": true }), "`templates[0]` must be one of"),
        (EDIT_VERSION, json!({ "action": "restore", "resume": id, "version": "1" }), "`version` must be a whole number"),
        (SAMPLE, json!({ "action": "load", "lang": "ko" }), "takes nothing, not `lang`"),
    ] {
        let said = refused(&app, tool, args.clone());
        assert!(said.contains(says), "{tool} {args}: {said}");
    }
    assert_eq!(get(&app, &json!(id)), before);
}

#[test]
fn reads_what_is_typed_the_versions_and_the_starred_templates() {
    let app = App::test("ko");
    let id = make(&app, "지원서");
    let entry = job(&app, id, "점장", "들꽃상점", "2020", &[]);
    call(&app, "draft.put", json!({ "id": id, "part": "summary", "base": 0, "body": { "text": "쓰는 중" } }));
    let seen = get(&app, &json!(id));
    assert_eq!((&seen["unsaved_in_the_form"], &seen["can_undo"], &seen["can_redo"]), (&json!({ "summary": { "text": "쓰는 중" } }), &json!(1), &json!(0)));
    assert_eq!(run(&app, "resume_versions", json!({ "resume": id }))["versions"], json!([]));
    run(&app, "resume_export", json!({ "resume": id, "kind": "pdf" }));
    let kept = run(&app, "resume_versions", json!({ "resume": id }))["versions"][0].clone();
    assert_eq!(kept["why"], "pdf");
    call(&app, "entry.delete", json!({ "id": id, "section": "experience", "entry": entry }));
    let was = run(&app, "resume_versions", json!({ "resume": id, "version": kept["id"] }))["was"].clone();
    assert_eq!((&was["about"]["name"], &was["sections"][1]["entries"][0]["f"]["company"]), (&json!("지원서"), &json!("들꽃상점")));
    run(&app, EDIT_VERSION, json!({ "action": "restore", "resume": id, "version": kept["id"] }));
    assert_eq!(jobs(&call(&app, "open", json!({ "id": id }))), ["들꽃상점"]);

    let rev = call(&app, "rev", json!({}))["rev"].as_i64().unwrap();
    run(&app, EDIT_LOOK, json!({ "action": "star", "templates": ["navy", "book"], "on": true }));
    assert_eq!(run(&app, EDIT_LOOK, json!({ "action": "star", "templates": ["navy"], "on": false }))["starred"], json!(["book"]));
    assert_eq!((&run(&app, "resume_choices", json!({}))["starred"], &call(&app, "state", json!({}))["starred"]), (&json!(["book"]), &json!(["book"])));
    assert_eq!(call(&app, "rev", json!({}))["rev"], rev + 2, "an open screen reads it again");
}

#[test]
fn the_widget_counts_what_the_screen_asks_before_a_file() {
    let app = App::test("ko");
    assert_eq!(call(&app, "glance", json!({}))["rows"], json!([]));
    let id = make(&app, "지원서");
    let row = || call(&app, "glance", json!({}))["rows"][0].clone();
    assert_eq!(row()["empty"], true);
    job(&app, id, "점장", "들꽃상점", "2020", &["매출 [__]% 개선", "[__]명과 일함"]);
    let typed = call(&app, "rev", json!({}));
    call(&app, "draft.put", json!({ "id": id, "part": "summary", "base": 0, "body": { "text": "쓰는 중" } }));
    let now = call(&app, "rev", json!({}));
    assert!(typed["rev"] == now["rev"] && typed["typed"] != now["typed"], "what is typed is seen without a save");
    let asked = call(&app, "export.check", json!({ "id": id }));
    let row = row();
    assert_eq!((&row["blanks"], &row["drafts"], &row["name_empty"], &row["pages"]), (&json!(asked["blanks"].as_array().unwrap().len()), &json!(asked["drafts"].as_array().unwrap().len()), &json!(true), &json!(1)));
    assert_eq!((&row["blanks"], &row["drafts"], &row["empty"]), (&json!(2), &json!(1), &json!(false)));
    let mut keys: Vec<&String> = row.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["blanks", "drafts", "empty", "id", "missing", "name", "name_empty", "over", "pages", "sample"], "no contact and no company");
}
