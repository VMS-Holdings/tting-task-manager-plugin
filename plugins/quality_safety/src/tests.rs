//! What the example data and the rules must hold. Each part has its own tests beside it.
use crate::app::{self, This};
use crate::clock;
use crate::store::Cx;
use plugin_kit::App;
use plugin_kit::serde_json::{Value, json};
use std::sync::Arc;

fn open() -> Arc<App> {
    let app = App::test(This, env!("CARGO_MANIFEST_DIR"), "ko");
    app.host.stand_in(|_, _| Err("no model".into()));
    app
}

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn rows(app: &App, kind: &str) -> Vec<Value> {
    call(app, "list", json!({ "kind": kind, "limit": 500 }))["rows"].as_array().unwrap().clone()
}

fn count(rows: &[Value], key: &str, is: Value) -> usize {
    rows.iter().filter(|r| r[key] == is).count()
}

fn titled(app: &App, kind: &str, part: &str) -> Value {
    let row = rows(app, kind).into_iter().find(|r| r["title"].as_str().unwrap().contains(part)).unwrap_or_else(|| panic!("no {kind} {part}"));
    call(app, "get", json!({ "kind": kind, "id": row["id"] }))
}

// ---------- the sample ----------

#[test]
fn the_sample_tells_the_whole_story() {
    let app = open();
    assert_eq!(call(&app, "sample.load", json!({}))["added"], true);
    assert_eq!(call(&app, "sample.load", json!({}))["added"], false);
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["sample"], &state["empty"], state["people"].as_array().unwrap().len(), state["checklists"].as_array().unwrap().len()), (&json!(true), &json!(false), 7, 3));
    let inspections = rows(&app, "inspection");
    assert_eq!((inspections.len(), count(&inspections, "status", json!("open")), count(&inspections, "status", json!("approval"))), (5, 1, 1));
    let risks = call(&app, "list", json!({ "kind": "risk" }));
    assert_eq!((&risks["counts"]["over"], &risks["counts"]["draft"], rows(&app, "risk").len() + if risks["total"] == 8 { 0 } else { 1 }), (&json!(2), &json!(1), 8));
    let (actions, jobs, permits) = (rows(&app, "action"), rows(&app, "job"), rows(&app, "permit"));
    assert_eq!((actions.len(), count(&actions, "late", json!(true)), count(&actions, "status", json!("done"))), (9, 2, 3));
    assert_eq!((jobs.len(), count(&jobs, "status", json!("stopped")), rows(&app, "meeting").len()), (2, 1, 1));
    let mut now: Vec<&str> = permits.iter().map(|p| p["status"].as_str().unwrap()).collect();
    now.sort_unstable();
    assert_eq!(now, ["asked", "paused", "returned", "working"]);
    for r in [inspections, actions, jobs, permits, rows(&app, "control"), rows(&app, "risk")].concat() {
        assert!(r["no"].as_str().unwrap().starts_with("EX-") && r["sample"] == true, "{r}");
    }
    let today = call(&app, "today", json!({}));
    let whys: Vec<&str> = today["todo"].as_array().unwrap().iter().map(|t| t["why"].as_str().unwrap()).collect();
    assert_eq!(whys, ["todo.job_stopped", "todo.reading_late", "todo.action_late_who", "todo.action_late_who", "todo.approval", "todo.review"]);
    assert_eq!(today["tiles"], json!({ "pass": { "pct": 33, "n": 1, "of": 3 }, "handled": { "pct": 75, "n": 3, "of": 4 }, "permits": 3, "late": 2 }));
    assert_eq!((today["open"].as_array().unwrap().len(), today["jobs"].as_array().unwrap().len()), (1, 2));
    assert_eq!(state["nav"]["actions"], json!({ "n": 2, "hot": 2 }));
}

#[test]
fn the_sample_can_be_loaded_at_any_moment() {
    for now in ["2027-01-01T00:02", "2027-03-31T12:00", "2028-02-29T23:58", "2027-08-15T04:31"] {
        let app = open();
        let env = app.env();
        app.write(|c| {
            let cx = Cx { now: clock::typed(now).unwrap(), ..app::cx(c, &env, "")? };
            app::with(&cx, "sample.load", &json!({}))?;
            let whys = app::with(&cx, "today", &json!({}))?["todo"].as_array().unwrap().iter().map(|t| t["why"].clone()).collect::<Vec<_>>();
            assert_eq!(whys.len(), 6, "{now}: {whys:?}");
            Ok(Value::Null)
        })
        .unwrap_or_else(|e| panic!("{now}: {e:?}"));
    }
}

#[test]
fn one_minute_from_the_sample_to_an_action() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let id = call(&app, "today", json!({}))["open"][0]["id"].clone();
    let before = call(&app, "get", json!({ "kind": "inspection", "id": id }));
    let missing = before["missing"].as_array().unwrap().clone();
    assert_eq!(missing.len(), 2, "{missing:?}");
    let blocked = call(&app, "inspection.finish", json!({ "id": id }));
    assert_eq!(blocked["blocked"][0], json!({ "why": "block.items", "vars": { "n": 2 } }));
    call(&app, "inspection.answer", json!({ "id": id, "item": missing[0]["item"], "set": { "value": "y" } }));
    let after = call(&app, "inspection.answer", json!({ "id": id, "item": missing[1]["item"], "set": { "value": "n" } }))["record"].clone();
    assert!(after["score"]["got"].as_f64() > before["score"]["got"].as_f64());
    let done = call(&app, "inspection.finish", json!({ "id": id, "rev": after["rev"] }));
    assert_eq!((&done["record"]["status"], done["flags"].as_array().unwrap().len()), (&json!("done"), 2));
    let drafts = call(&app, "ai.actions", json!({ "id": id }));
    assert_eq!((&drafts["by"], drafts["rows"].as_array().unwrap().len()), (&json!("rules"), 2));
    let made = call(&app, "inspection.decide", json!({ "id": id, "make": drafts["rows"], "link": [], "skip": [] }));
    assert_eq!(made["made"].as_array().unwrap().len(), 2);
    let action = call(&app, "get", json!({ "kind": "action", "id": made["made"][0]["id"] }));
    let due = clock::iso(clock::plus_days(clock::day(plugin_kit::now_ms()), 7));
    assert_eq!((&action["due"], &action["source"]["id"], &action["sample"]), (&json!(due), &id, &json!(true)));
}

#[test]
fn clearing_the_sample_leaves_what_is_mine() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let someone = call(&app, "state", json!({}))["people"][0].clone();
    let control = rows(&app, "control")[0].clone();
    let risk = titled(&app, "risk", "프레스");
    let mine = call(&app, "risk.save", json!({ "set": { "register": risk["register"]["id"], "title": "내 위험", "likelihood": 4, "severity": 5, "owner": { "id": someone["id"], "name": someone["name"] } } }))["record"].clone();
    call(&app, "risk.link", json!({ "id": mine["id"], "control": control["id"], "set": { "weight": "high" } }));
    let action = call(&app, "action.save", json!({ "set": { "title": "내 조치", "assignee": { "id": someone["id"] } } }))["record"].clone();
    call(&app, "prefs.save", json!({ "set": { "me": { "id": someone["id"], "name": someone["name"] } } }));
    assert_eq!(call(&app, "today", json!({}))["tiles"]["late"], 0, "the sample counts no more once there is something of my own");
    call(&app, "sample.clear", json!({}));
    let state = call(&app, "state", json!({}));
    assert_eq!((&state["sample"], &state["people"], &state["me"]["name"]), (&json!(false), &json!([]), &someone["name"]));
    let mine = call(&app, "get", json!({ "kind": "risk", "id": mine["id"] }));
    assert_eq!((&mine["owner"], &mine["controls"][0]["title"], &mine["left"]["score"]), (&json!({ "id": null, "name": someone["name"] }), &control["title"], &json!(20)));
    assert_eq!((&mine["register"]["title"], state["registers"].as_array().unwrap().len()), (&risk["register"]["title"], 1));
    let action = call(&app, "get", json!({ "kind": "action", "id": action["id"] }));
    assert_eq!((&action["assignee"]["name"], &action["sample"]), (&someone["name"], &json!(false)));
    let files: i64 = app.db().unwrap().query_row("SELECT count(*) FROM files", [], |r| r.get(0)).unwrap();
    assert_eq!((files, rows(&app, "risk").len(), rows(&app, "action").len()), (0, 1, 1));
}

#[test]
fn what_is_made_from_an_example_is_an_example() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let tiles = call(&app, "today", json!({}))["tiles"].clone();
    let (risk, job, control, list) = (titled(&app, "risk", "프레스"), titled(&app, "job", "배관 교체"), titled(&app, "control", "양손"), rows(&app, "checklist")[0].clone());
    let new = json!({ "name": "처음 보는 이" });
    let set = |more: Value| {
        let mut set = json!({ "type": "high", "title": "허가", "start": "2030-01-01T09:00", "end": "12:00", "holder": new, "crew": [new], "extra": { "height": "3m", "fall": "안전대" } });
        set.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        json!({ "set": set })
    };
    for (method, args) in [
        ("action.save", json!({ "set": { "title": "가드 고치기", "assignee": new, "source": { "kind": "risk", "id": risk["id"] } } })),
        ("permit.save", set(json!({ "job": job["id"] }))),
        ("permit.save", set(json!({ "risks": [risk["id"]] }))),
        ("control.save", json!({ "set": { "title": "새 덮개", "owner": new }, "risk": risk["id"] })),
        ("job.save", json!({ "set": { "title": "프레스 정비", "lead": new, "risks": [risk["id"]] } })),
        ("meeting.save", json!({ "set": { "topic": "회의", "crew": [{ "who": new }], "jobs": [job["id"]] } })),
        ("inspection.start", json!({ "checklist": list["id"] })),
        ("inspection.start", json!({ "key": "five", "control": control["id"] })),
    ] {
        let made = call(&app, method, args)["record"].clone();
        assert_eq!(made["sample"], true, "{method}: {made}");
    }
    assert_eq!(call(&app, "today", json!({}))["tiles"]["pass"], tiles["pass"]);
    assert_eq!(call(&app, "today", json!({}))["tiles"]["handled"], tiles["handled"]);
    assert_eq!(call(&app, "today", json!({}))["tiles"]["permits"], 3);
    call(&app, "sample.clear", json!({}));
    assert_eq!(call(&app, "state", json!({}))["empty"], true);
    for kind in ["action", "permit", "control", "job", "meeting", "inspection", "person"] {
        assert_eq!(rows(&app, kind), Vec::<Value>::new(), "{kind}");
    }
}

// ---------- signatures ----------

const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 1];

fn drawn(app: &App) -> Value {
    use base64::Engine;
    call(app, "file.add", json!({ "name": "s.png", "kind": "sign", "data": base64::prelude::BASE64_STANDARD.encode(PNG) }))["id"].clone()
}

#[test]
fn a_tool_never_signs_for_anyone() {
    let app = open();
    let sign = drawn(&app);
    let agenda = json!([{ "key": "past", "answer": "no" }, { "key": "new", "answer": "no" }, { "key": "general", "answer": "no" }]);
    let set = json!({ "lead": { "name": "한도윤" }, "team": "1조", "topic": "추락", "notes": "안전대", "agenda": agenda, "crew": [{ "who": { "name": "정예린" }, "sign": sign }] });
    let first = call(&app, "meeting.save", json!({ "set": set }))["record"].clone();
    let forged = |crew: Value| {
        let mut m = set.clone();
        m["crew"] = crew;
        json!({ "action": "save_meeting", "meeting": m, "finish": true })
    };
    for s in [sign.clone(), drawn(&app), json!({ "file": sign }), json!({ "file": drawn(&app), "at": 1 })] {
        let why = refused(&app, "job", forged(json!([{ "who": { "name": "윤하람" }, "sign": s }])));
        assert!(why.contains("sign with their own hand"), "{why}");
    }
    assert_eq!(rows(&app, "meeting").len(), 1);
    // It does not take one away either, and what it leaves alone stays signed.
    let kept = tool(&app, "job", json!({ "action": "save_meeting", "id": first["id"], "meeting": { "notes": "안전대 확인", "crew": [{ "who": first["crew"][0]["who"], "sign": null }] } }));
    assert_eq!(kept["record"]["crew"], first["crew"]);

    let form = json!({ "pages": [{ "sections": [{ "items": [{ "id": "s", "ask": "서명", "type": "signature", "must": true }] }] }] });
    let list = call(&app, "checklist.save", json!({ "title": "틀", "form": form }))["record"]["id"].clone();
    let i = call(&app, "inspection.start", json!({ "checklist": list }))["record"]["id"].clone();
    for value in [json!({ "file": sign, "name": "정예린" }), json!({ "file": drawn(&app), "name": "정예린" })] {
        assert!(refused(&app, "inspection", json!({ "action": "answer", "id": i, "item": "s", "answer": { "value": value } })).contains("sign with their own hand"));
    }
    for (method, args) in [("job.sign", json!({})), ("inspection.approve", json!({}))] {
        assert!(app.contract()["asks"].is_array() && !crate::tools::EDITS.iter().flat_map(|e| e.acts).any(|a| a.covers.contains(&method)), "{method} {args}");
    }
}

#[test]
fn a_drawing_signs_one_record_once() {
    let app = open();
    let form = json!({ "approval": true, "pages": [{ "sections": [{ "items": [{ "id": "s", "ask": "서명", "type": "signature", "must": true }, { "id": "z", "ask": "다른 서명", "type": "signature" }] }] }] });
    let list = call(&app, "checklist.save", json!({ "title": "틀", "form": form }))["record"]["id"].clone();
    let start = || call(&app, "inspection.start", json!({ "checklist": list }))["record"]["id"].clone();
    let (a, b, sign) = (start(), start(), drawn(&app));
    app.write(|c| Ok(json!(c.execute("UPDATE files SET at = 1000", [])?))).unwrap();
    let answer = |id: &Value, item: &str, value: Value| app.call("inspection.answer", &json!({ "id": id, "item": item, "set": { "value": value } }));
    let value = json!({ "file": sign, "name": "박서진" });
    let signed = answer(&a, "s", value.clone()).unwrap()["record"]["answers"]["s"]["value"].clone();
    assert_eq!(signed["at"], 1000);
    // Saved again, and taken away and put back: the moment stays that of the drawing.
    assert_eq!(answer(&a, "s", signed.clone()).unwrap()["record"]["answers"]["s"]["value"], signed);
    assert_eq!(answer(&a, "s", Value::Null).unwrap()["record"]["answers"]["s"]["value"], Value::Null);
    assert_eq!(answer(&a, "s", value.clone()).unwrap()["record"]["answers"]["s"]["value"], signed);
    assert_eq!(answer(&b, "s", value.clone()).unwrap_err().1, "error.sign");
    assert_eq!(answer(&a, "z", value).unwrap_err().1, "error.sign");
    call(&app, "inspection.finish", json!({ "id": a }));
    let approve = |sign: &Value| app.call("inspection.approve", &json!({ "id": a, "by": { "name": "한도윤" }, "date": "2026-01-01", "sign": sign }));
    assert_eq!(approve(&sign).unwrap_err().1, "error.sign");
    let find = || rows(&app, "inspection").into_iter().find(|r| r["id"] == a).unwrap();
    assert_eq!(find()["approval"], false);
    approve(&drawn(&app)).unwrap();
    assert_eq!((&find()["approval"], &find()["approver"]["name"]), (&json!(true), &json!("한도윤")));

    let crew = |who: &str, sign: &Value| json!({ "who": { "name": who }, "sign": sign });
    assert_eq!(app.call("meeting.save", &json!({ "set": { "crew": [crew("정예린", &sign)] } })).unwrap_err().1, "error.sign");
    let own = drawn(&app);
    assert_eq!(app.call("meeting.save", &json!({ "set": { "crew": [crew("정예린", &own), crew("윤하람", &own)] } })).unwrap_err().1, "error.sign");
    let m = call(&app, "meeting.save", json!({ "set": { "crew": [crew("정예린", &own)] } }))["record"].clone();
    assert_eq!(call(&app, "meeting.save", json!({ "id": m["id"], "set": { "crew": m["crew"] } }))["record"]["crew"], m["crew"]);

    let job = call(&app, "job.save", json!({ "set": { "title": "배관", "lead": { "name": "한도윤" }, "crew": [{ "name": "정예린" }, { "name": "윤하람" }] } }))["record"].clone();
    call(&app, "job.plan", json!({ "id": job["id"], "steps": [{ "title": "자르기" }] }));
    let sign_job = |who: &Value, sign: &Value| app.call("job.sign", &json!({ "id": job["id"], "who": who, "sign": sign, "role": "crew" }));
    assert_eq!(sign_job(&job["crew"][0], &own).unwrap_err().1, "error.sign");
    let mine = drawn(&app);
    sign_job(&job["crew"][0], &mine).unwrap();
    assert_eq!(sign_job(&job["crew"][1], &mine).unwrap_err().1, "error.sign");
}

// ---------- files ----------

/// The PDF of every record. Where this computer has no Korean letters each one has to be refused, never made with words missing.
#[track_caller]
fn papers(app: &App, readable: bool) {
    let papers = ["inspection", "meeting", "job", "permit"].map(|kind| (kind, kind)).into_iter().chain([("tag", "permit")]);
    for (what, kind) in papers {
        for r in rows(app, kind) {
            let made = app.call("export", &json!({ "what": what, "id": r["id"], "as": "pdf" }));
            if !readable {
                assert_eq!(made.unwrap_err().1, "error.export_font", "{what}");
                continue;
            }
            let bytes = std::fs::read(app.env().data.join(made.unwrap()["file"].as_str().unwrap())).unwrap();
            // The letters can be searched, and read again from the file.
            let plain = |x: &str| x.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
            assert!(plain(&crate::sheet::pdf_text(&bytes).unwrap()).contains(&plain(r["title"].as_str().unwrap())), "{what}: {}", r["title"]);
        }
    }
}

#[test]
fn a_paper_is_refused_where_its_letters_have_no_font() {
    let app = open();
    call(&app, "sample.load", json!({}));
    crate::fonts::LATIN_ONLY.set(true);
    papers(&app, false);
}

#[test]
fn every_paper_and_every_list_becomes_a_file() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let bytes = |out: &Value| std::fs::read(app.env().data.join(out["file"].as_str().unwrap())).unwrap();
    // The computers that build for Linux have no Korean fonts.
    papers(&app, ![400, 600, 700].iter().any(|w| crate::fonts::lacks("ko", *w, "공정 품질 점검")));
    let done = titled(&app, "inspection", "가공동");
    let docx = bytes(&call(&app, "export", json!({ "what": "inspection", "id": done["id"], "as": "docx" })));
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(docx)).unwrap();
    let words = std::io::read_to_string(zip.by_name("word/document.xml").unwrap()).unwrap();
    // The order of the report: head, score, problems, answers, then the history at the end.
    let at = |key: &str| words.find(&format!(">{}<", app.t(key, &[]))).unwrap_or_else(|| panic!("{key} is not in the report"));
    assert!(at("paper.score") < at("paper.flagged") && at("paper.flagged") < at("common.history"));
    let csv = String::from_utf8(bytes(&call(&app, "export", json!({ "what": "inspection", "id": done["id"], "as": "csv" })))).unwrap();
    assert!(csv.starts_with('\u{feff}') && csv.contains("긁힘"));
    for (kind, n) in [("inspection", 5), ("checklist", 3), ("action", 9), ("control", 9), ("job", 2), ("meeting", 1), ("permit", 4), ("person", 7)] {
        let file = bytes(&call(&app, "export", json!({ "what": "list", "kind": kind, "as": "csv" })));
        let table = csv::ReaderBuilder::new().from_reader(&file[..]).records().count();
        assert_eq!(table, n, "{kind}");
        assert!(!String::from_utf8(file).unwrap().contains("paper."), "{kind}");
    }
    assert_eq!(app.call("export", &json!({ "what": "list", "kind": "nothing" })).unwrap_err().1, "error.invalid");
}

// ---------- tools ----------

fn tool(app: &App, name: &str, args: Value) -> Value {
    app.tool(&format!("quality_safety_{name}"), &args, None, false).unwrap_or_else(|e| panic!("{name}: {e:?}"))["result"].clone()
}

fn refused(app: &App, name: &str, args: Value) -> String {
    app.tool(&format!("quality_safety_{name}"), &args, None, false).unwrap_err().1
}

/// Shows the card and approves it.
fn approve(app: &App, name: &str, args: Value) -> (Value, Value) {
    let name = format!("quality_safety_{name}");
    let card = app.card(&name, &args, "ko").unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let out = app.tool(&name, &args, Some(&card["stamp"]), false).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    (card, out["result"].clone())
}

fn on_card(card: &Value) -> String {
    assert!(!card.to_string().contains("card."), "{card}");
    card["rows"].as_array().unwrap().iter().map(|r| format!("{}: {}\n", r["label"].as_str().unwrap(), r["value"].as_str().unwrap())).collect()
}

#[test]
fn every_part_of_the_screen_is_declared() {
    let app = open();
    assert_eq!(app.problems(), Vec::<String>::new());
    let asks = app.contract()["asks"].clone();
    for m in ["permit.issue", "permit.resume", "permit.extend", "permit.close", "permit.cancel", "risk.accept", "job.go", "inspection.sendback", "inspection.delete", "checklist.delete", "risk.delete", "control.delete", "action.delete", "job.delete", "meeting.delete", "sample.clear"] {
        assert!(asks.as_array().unwrap().contains(&json!(m)), "{m}");
    }
    assert_eq!(asks.as_array().unwrap().len(), 17);
}

#[test]
fn an_assistant_goes_the_whole_way_of_an_inspection() {
    let app = open();
    let started = tool(&app, "inspection", json!({ "action": "start", "key": "round" }))["record"].clone();
    let id = &started["id"];
    tool(&app, "inspection", json!({ "action": "edit", "id": id, "head": { "place": "가공동", "inspector": "박서진" } }));
    let why = refused(&app, "inspection", json!({ "action": "finish", "id": id }));
    assert!(why.starts_with("Nothing was changed.") && why.contains("block.items") && why.contains("`aisle`"), "{why}");
    for m in started["missing"].as_array().unwrap() {
        let value = if m["item"] == "exit" { "n" } else { "y" };
        tool(&app, "inspection", json!({ "action": "answer", "id": id, "item": m["item"], "answer": { "value": value } }));
    }
    let done = tool(&app, "inspection", json!({ "action": "finish", "id": id }));
    assert_eq!((&done["flags"][0]["item"], done["record"].get("form")), (&json!("exit"), None));
    let made = tool(&app, "inspection", json!({ "action": "decide", "id": id, "make": [{ "item": "exit", "title": "상자 치우기", "assignee": "정예린" }] }));
    let whole = tool(&app, "get", json!({ "kind": "inspection", "id": id }));
    assert_eq!((&whole["actions"][0]["id"], &whole["history"][0]["who"], &whole["inspector"]["name"]), (&made["made"][0]["id"], &json!("@ai"), &json!("박서진")));
    // The evidence is asked for here as on the screen.
    let action = &made["made"][0]["id"];
    assert!(refused(&app, "action", json!({ "action": "move", "id": action, "to": "done" })).contains("note"));
    assert_eq!(call(&app, "get", json!({ "kind": "action", "id": action }))["status"], "todo");
    tool(&app, "action", json!({ "action": "move", "id": action, "to": "done", "note": "치웠어요" }));
    assert!(refused(&app, "action", json!({ "action": "save", "id": action, "rev": 1, "item": { "title": "x" } })).contains("rev"));
    assert!(refused(&app, "get", json!({ "kind": "action", "id": 9999 })).contains("error.gone"));
    assert_eq!(tool(&app, "find", json!({ "kind": "action", "f": { "status": "done" } }))["total"], 1);
}

#[test]
fn the_card_of_a_permit_names_everything_that_is_confirmed() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let issuer = json!({ "id": titled(&app, "person", "한도윤")["id"] });
    let asked = titled(&app, "permit", "배관 용접");
    let args = json!({ "action": "issue_permit", "id": asked["id"], "by": issuer });
    let why = refused(&app, "authorize", args.clone());
    assert!(why.contains("approval"), "{why}");
    let card = app.card("quality_safety_authorize", &args, "ko").unwrap();
    let words = on_card(&card);
    for part in ["EX-P-0004 2호 보일러 배관 용접", "화기", "기계실", "윤하람", "한도윤", "✓ ", "없음"] {
        assert!(words.contains(part), "{part} is not on\n{words}");
    }
    // The holder cannot issue, so no card is shown.
    let own = json!({ "action": "issue_permit", "id": asked["id"], "by": asked["holder"] });
    assert!(app.card("quality_safety_authorize", &own, "ko").unwrap_err().1.contains("block.same_person"));
    // Changed while the card was open.
    call(&app, "permit.save", json!({ "id": asked["id"], "set": { "notes": "다른 배관이에요" } }));
    assert!(app.tool("quality_safety_authorize", &args, Some(&card["stamp"]), false).is_err());
    assert_eq!(titled(&app, "permit", "배관 용접")["status"], "asked");
    let (_, out) = approve(&app, "authorize", args);
    assert_eq!(out["record"]["status"], "working");
    // Pausing needs no card; resuming does.
    let paused = tool(&app, "permit", json!({ "action": "pause", "ids": [asked["id"]], "why": "연기가 나요" }));
    assert_eq!(paused["n"], 1);
    let (card, out) = approve(&app, "authorize", json!({ "action": "resume_permit", "id": asked["id"], "by": issuer }));
    assert!(on_card(&card).contains("연기가 나요") && out["record"]["status"] == "working");
    let tank = titled(&app, "permit", "내부 청소");
    let args = json!({ "action": "extend_permit", "id": tank["id"], "by": tank["issuer"], "end": clock::local(tank["end"].as_i64().unwrap() + 3_600_000).format("%Y-%m-%dT%H:%M").to_string() });
    let (card, out) = approve(&app, "authorize", args);
    assert!(on_card(&card).contains("V-12 유입 밸브") && out["record"]["extended"] == 1);
}

#[test]
fn jobs_and_risks_are_decided_on_cards() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let stopped = titled(&app, "job", "배관 교체");
    let why = app.card("quality_safety_authorize", &json!({ "action": "start_job", "id": stopped["id"] }), "ko").unwrap_err().1;
    assert!(why.contains("block.check_failed"), "{why}");
    let job = tool(&app, "job", json!({ "action": "save", "job": { "title": "선반 닦기", "lead": "박서진" } }))["record"].clone();
    let answers: Value = Value::Object(job["controls"].as_array().unwrap().iter().map(|c| (c["key"].as_str().unwrap().to_string(), json!(true))).collect());
    tool(&app, "job", json!({ "action": "check", "id": job["id"], "answers": answers, "differs": false, "by": "박서진" }));
    let (card, out) = approve(&app, "authorize", json!({ "action": "start_job", "id": job["id"] }));
    assert!(on_card(&card).contains("✓ 보호구가 맞다") && out["record"]["status"] == "working");
    approve(&app, "authorize", json!({ "action": "finish_job", "id": job["id"], "lesson": "걸레는 두 장" }));
    let next = tool(&app, "find", json!({ "kind": "lessons", "title": "선반 닦기" }));
    assert_eq!(next["rows"][0]["text"], "걸레는 두 장");

    let risk = titled(&app, "risk", "프레스");
    let until = clock::iso(clock::plus_days(clock::day(plugin_kit::now_ms()), 30));
    tool(&app, "risk", json!({ "action": "ask_acceptance", "id": risk["id"], "step": "ask", "why": "부품을 기다려요", "by": "한도윤", "until": until }));
    let (card, out) = approve(&app, "authorize", json!({ "action": "accept_risk", "id": risk["id"] }));
    let words = on_card(&card);
    assert!(words.contains("부품을 기다려요") && words.contains("한도윤") && words.contains(&until) && words.contains("20 매우 높음"), "{words}");
    assert_eq!((&out["record"]["over"], &out["record"]["accepted_until"]), (&json!(false), &json!(until)));
}

#[test]
fn deleting_says_what_changes_with_it() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let control = titled(&app, "control", "양손");
    let (card, out) = approve(&app, "delete", json!({ "action": "controls", "ids": [control["id"]] }));
    let words = on_card(&card);
    assert!(words.contains("EX-CTL-01 양손 조작 장치") && words.contains("EX-RSK-01") && out["n"] == 1, "{words}");
    let open_risk = titled(&app, "risk", "추락");
    assert!(app.card("quality_safety_delete", &json!({ "action": "risks", "ids": [open_risk["id"]] }), "ko").is_err());
    assert!(app.card("quality_safety_delete", &json!({ "action": "actions", "ids": [] }), "ko").unwrap_err().1.contains("nothing to delete"));
    let round = titled(&app, "inspection", "가공동");
    assert!(on_card(&approve(&app, "delete", json!({ "action": "inspections", "ids": [round["id"]] })).0).contains("되돌릴 수 없어요"));
    let working = titled(&app, "job", "배관 교체");
    approve(&app, "delete", json!({ "action": "jobs", "ids": [working["id"]] }));
    let (_, out) = approve(&app, "delete", json!({ "action": "clear_sample" }));
    assert!(out["n"].as_i64().unwrap() > 40);
    assert_eq!(call(&app, "state", json!({}))["empty"], true);
}

#[test]
fn a_tool_tells_what_it_did_not_do() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let why = refused(&app, "permit", json!({ "action": "pause", "ids": [9999], "why": "연기" }));
    assert!(why.starts_with("Nothing was changed.") && why.contains("9999"), "{why}");
    let working = rows(&app, "permit").into_iter().find(|p| p["status"] == "working").unwrap();
    let out = app.tool("quality_safety_permit", &json!({ "action": "pause", "ids": [working["id"], 9999], "why": "연기" }), None, false).unwrap();
    assert!(out["summary"].as_str().unwrap().contains("9999"), "{out}");
    assert_eq!(out["result"], json!({ "n": 1, "failed": [{ "id": 9999, "no": null, "gone": true }] }));
    for (method, kind) in [("permit.archive", "permit"), ("action.archive", "action"), ("inspection.archive", "inspection"), ("checklist.archive", "checklist")] {
        assert_eq!(call(&app, method, json!({ "ids": [9999] })), json!({ "n": 0, "failed": [{ "id": 9999, "no": null, "gone": true }] }), "{kind}");
        assert!(refused(&app, kind, json!({ "action": "archive", "ids": [9999] })).contains("9999"));
    }

    let risks = rows(&app, "risk");
    let of = |status: &str| risks.iter().find(|r| r["status"] == status).unwrap().clone();
    let (draft, open_one) = (of("draft"), of("open"));
    let both = json!({ "action": "risks", "ids": [draft["id"], open_one["id"]] });
    let why = app.card("quality_safety_delete", &both, "ko").unwrap_err().1;
    assert!(why.contains(open_one["no"].as_str().unwrap()) && !why.contains(draft["no"].as_str().unwrap()), "{why}");
    assert_eq!(rows(&app, "risk").len(), risks.len());
    let mixed = call(&app, "risk.delete", json!({ "ids": both["ids"] }));
    assert_eq!((&mixed["n"], &mixed["failed"][0]["no"]), (&json!(1), &open_one["no"]));

    let bad = json!({ "title": "추락", "likelihood": 9, "severity": "높음" });
    let why = refused(&app, "risk", json!({ "action": "add_risks", "rows": [bad] }));
    assert!(why.contains("추락") && why.contains("1 to 5"), "{why}");
    let out = app.tool("quality_safety_risk", &json!({ "action": "add_risks", "rows": [bad, { "title": "새 위험", "likelihood": 2 }] }), None, false).unwrap();
    assert!(out["result"]["n"] == 1 && out["summary"].as_str().unwrap().contains("추락"), "{out}");
}

#[test]
fn an_assistant_reads_and_saves_files() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let over = tool(&app, "overview", json!({}));
    assert_eq!((over["todo"].as_array().unwrap().len(), over["people"].as_array().unwrap().len()), (6, 7));
    let permit = titled(&app, "permit", "내부 청소");
    // A Word file comes out on every computer; the tag needs the letters of its language.
    let report = json!({ "what": "inspection", "id": titled(&app, "inspection", "가공동")["id"], "as": "docx" });
    let tag = json!({ "what": "tag", "id": permit["id"], "as": "pdf" });
    let has_letters = !crate::fonts::lacks("ko", 600, "폐수조 내부 청소");
    for (args, made) in [(report, true), (tag, has_letters)] {
        match app.tool("quality_safety_export", &args, None, false) {
            Ok(out) => assert!(made && app.env().data.join(out["files"][0].as_str().unwrap()).is_file(), "{args}"),
            Err(e) => assert!(!made && e.1.contains("no font"), "{args}: {}", e.1),
        }
    }
    assert_eq!(tool(&app, "find", json!({ "kind": "packs" }))["rows"].as_array().unwrap().len(), 4);
    assert_eq!(tool(&app, "find", json!({ "kind": "staff" }))["rows"], json!([]));
    assert!(tool(&app, "get", json!({ "kind": "ready", "key": "five" }))["form"].is_object());
    assert_eq!(tool(&app, "get", json!({ "kind": "again", "id": permit["id"] }))["set"]["type"], "confined");
}

#[test]
fn what_every_call_takes_is_checked_not_trusted() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let odd = [json!({}), json!({ "id": -1, "ids": [-1], "rev": -1, "set": [], "text": 5, "kind": 3, "form": 1, "rows": {}, "file": {}, "what": 1, "from": "x" }), json!({ "id": 1, "set": { "title": "가".repeat(300) } })];
    for m in app::METHODS.iter().filter(|m| !["sample.load", "sample.clear"].contains(m)) {
        for args in &odd {
            // An error is fine; a panic is not.
            let _ = app.call(m, args);
        }
    }
}
