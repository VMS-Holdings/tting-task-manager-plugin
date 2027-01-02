//! What the example data and the rules must hold. Each part has its own tests beside it.
use crate::app::{self, This};
use crate::clock;
use crate::store::{self, Cx};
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
        json!({ "action": "save", "set": m, "finish": true })
    };
    // The method holds too, for whatever a tool would let through.
    let by_hand = |args: Value| app.write(|c| app::run(c, &app.env(), store::ASSISTANT, "meeting.save", &args)).unwrap_err().1;
    for s in [sign.clone(), drawn(&app), json!({ "file": sign }), json!({ "file": drawn(&app), "at": 1 })] {
        let args = forged(json!([{ "who": { "name": "윤하람" }, "sign": s }]));
        assert!(refused(&app, "edit_meeting", args.clone()).contains("There is no `set.crew[0].sign`"));
        assert!(by_hand(args).contains("sign with their own hand"));
    }
    assert_eq!(rows(&app, "meeting").len(), 1);
    // It does not take one away either, and what it leaves alone stays signed.
    let kept = tool(&app, "edit_meeting", json!({ "action": "save", "id": first["id"], "set": { "notes": "안전대 확인", "crew": [{ "who": first["crew"][0]["who"] }] } }));
    assert_eq!(kept["record"]["crew"], first["crew"]);

    let form = json!({ "pages": [{ "sections": [{ "items": [{ "id": "s", "ask": "서명", "type": "signature", "must": true }] }] }] });
    let list = call(&app, "checklist.save", json!({ "title": "틀", "form": form }))["record"]["id"].clone();
    let i = call(&app, "inspection.start", json!({ "checklist": list }))["record"]["id"].clone();
    for value in [json!({ "file": sign, "name": "정예린" }), json!({ "file": drawn(&app), "name": "정예린" })] {
        assert!(refused(&app, "edit_inspection", json!({ "action": "answer", "id": i, "item": "s", "answer": { "value": value } })).contains("sign with their own hand"));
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
    for m in ["permit.issue", "permit.resume", "permit.extend", "permit.close", "permit.cancel", "risk.accept", "job.go", "inspection.sendback", "inspection.delete", "checklist.delete", "risk.delete", "control.delete", "action.delete", "job.delete", "meeting.delete", "sample.clear", "inspection.reopen"] {
        assert!(asks.as_array().unwrap().contains(&json!(m)), "{m}");
    }
    assert_eq!(asks.as_array().unwrap().len(), 18);
}

#[test]
fn an_assistant_goes_the_whole_way_of_an_inspection() {
    let app = open();
    let started = tool(&app, "edit_inspection", json!({ "action": "start", "key": "round" }))["record"].clone();
    let id = &started["id"];
    tool(&app, "edit_inspection", json!({ "action": "edit", "id": id, "head": { "place": "가공동", "inspector": "박서진" } }));
    let why = refused(&app, "edit_inspection", json!({ "action": "finish", "id": id }));
    assert!(why.starts_with("Nothing was changed.") && why.contains("block.items") && why.contains("`aisle`"), "{why}");
    for m in started["missing"].as_array().unwrap() {
        let value = if m["item"] == "exit" { "n" } else { "y" };
        tool(&app, "edit_inspection", json!({ "action": "answer", "id": id, "item": m["item"], "answer": { "value": value } }));
    }
    let done = tool(&app, "edit_inspection", json!({ "action": "finish", "id": id }));
    assert_eq!((&done["flags"][0]["item"], done["record"].get("form")), (&json!("exit"), None));
    let made = tool(&app, "edit_inspection", json!({ "action": "decide", "id": id, "make": [{ "item": "exit", "title": "상자 치우기", "assignee": "정예린" }] }));
    let whole = tool(&app, "inspections", json!({ "id": id }));
    assert_eq!(whole["actions"][0]["assignee"]["name"], "정예린");
    assert_eq!((&whole["actions"][0]["id"], &whole["history"][0]["who"], &whole["inspector"]["name"]), (&made["made"][0]["id"], &json!("@ai"), &json!("박서진")));
    // The evidence is asked for here as on the screen.
    let action = &made["made"][0]["id"];
    assert!(refused(&app, "edit_action", json!({ "action": "move", "id": action, "to": "done" })).contains("note"));
    assert_eq!(call(&app, "get", json!({ "kind": "action", "id": action }))["status"], "todo");
    tool(&app, "edit_action", json!({ "action": "move", "id": action, "to": "done", "note": "치웠어요" }));
    assert!(refused(&app, "edit_action", json!({ "action": "save", "id": action, "rev": 1, "set": { "title": "x" } })).contains("rev"));
    assert!(refused(&app, "actions", json!({ "id": 9999 })).contains("error.gone"));
    assert_eq!(tool(&app, "actions", json!({ "status": "done" }))["total"], 1);
}

#[test]
fn the_card_of_a_permit_names_everything_that_is_confirmed() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let issuer = json!({ "id": titled(&app, "person", "한도윤")["id"] });
    let asked = titled(&app, "permit", "배관 용접");
    let args = json!({ "action": "issue", "id": asked["id"], "by": issuer });
    let why = refused(&app, "edit_permit", args.clone());
    assert!(why.contains("approval"), "{why}");
    let card = app.card("quality_safety_edit_permit", &args, "ko").unwrap();
    let words = on_card(&card);
    for part in ["EX-P-0004 2호 보일러 배관 용접", "화기", "기계실", "윤하람", "한도윤", "✓ ", "없음"] {
        assert!(words.contains(part), "{part} is not on\n{words}");
    }
    // The holder cannot issue, so no card is shown.
    let own = json!({ "action": "issue", "id": asked["id"], "by": asked["holder"] });
    assert!(app.card("quality_safety_edit_permit", &own, "ko").unwrap_err().1.contains("block.same_person"));
    // Changed while the card was open.
    call(&app, "permit.save", json!({ "id": asked["id"], "set": { "notes": "다른 배관이에요" } }));
    assert!(app.tool("quality_safety_edit_permit", &args, Some(&card["stamp"]), false).is_err());
    assert_eq!(titled(&app, "permit", "배관 용접")["status"], "asked");
    let (_, out) = approve(&app, "edit_permit", args);
    assert_eq!(out["record"]["status"], "working");
    // Pausing needs no card; resuming does.
    let paused = tool(&app, "edit_permit", json!({ "action": "pause", "ids": [asked["id"]], "why": "연기가 나요" }));
    assert_eq!(paused["n"], 1);
    let (card, out) = approve(&app, "edit_permit", json!({ "action": "resume", "id": asked["id"], "by": issuer }));
    assert!(on_card(&card).contains("연기가 나요") && out["record"]["status"] == "working");
    let tank = titled(&app, "permit", "내부 청소");
    let args = json!({ "action": "extend", "id": tank["id"], "by": tank["issuer"], "end": clock::local(tank["end"].as_i64().unwrap() + 3_600_000).format("%Y-%m-%dT%H:%M").to_string() });
    let (card, out) = approve(&app, "edit_permit", args);
    assert!(on_card(&card).contains("V-12 유입 밸브") && out["record"]["extended"] == 1);
}

#[test]
fn jobs_and_risks_are_decided_on_cards() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let stopped = titled(&app, "job", "배관 교체");
    let why = app.card("quality_safety_edit_job", &json!({ "action": "start", "id": stopped["id"] }), "ko").unwrap_err().1;
    assert!(why.contains("block.check_failed"), "{why}");
    let job = tool(&app, "edit_job", json!({ "action": "save", "set": { "title": "선반 닦기", "lead": "박서진" } }))["record"].clone();
    let answers: Value = Value::Object(job["controls"].as_array().unwrap().iter().map(|c| (c["key"].as_str().unwrap().to_string(), json!(true))).collect());
    tool(&app, "edit_job", json!({ "action": "check", "id": job["id"], "answers": answers, "differs": false, "by": "박서진" }));
    let (card, out) = approve(&app, "edit_job", json!({ "action": "start", "id": job["id"] }));
    assert!(on_card(&card).contains("✓ 보호구가 맞다") && out["record"]["status"] == "working");
    approve(&app, "edit_job", json!({ "action": "finish", "id": job["id"], "lesson": "걸레는 두 장" }));
    let next = tool(&app, "jobs", json!({ "lessons": { "title": "선반 닦기" } }));
    assert_eq!(next["rows"][0]["text"], "걸레는 두 장");

    let risk = titled(&app, "risk", "프레스");
    let until = clock::iso(clock::plus_days(clock::day(plugin_kit::now_ms()), 30));
    tool(&app, "edit_risk", json!({ "action": "ask_acceptance", "id": risk["id"], "step": "ask", "why": "부품을 기다려요", "by": "한도윤", "until": until }));
    let (card, out) = approve(&app, "edit_risk", json!({ "action": "accept", "id": risk["id"] }));
    let words = on_card(&card);
    assert!(words.contains("부품을 기다려요") && words.contains("한도윤") && words.contains(&until) && words.contains("20 매우 높음"), "{words}");
    assert_eq!((&out["record"]["over"], &out["record"]["accepted_until"]), (&json!(false), &json!(until)));
}

#[test]
fn deleting_says_what_changes_with_it() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let control = titled(&app, "control", "양손");
    let (card, out) = approve(&app, "edit_control", json!({ "action": "delete", "ids": [control["id"]] }));
    let words = on_card(&card);
    assert!(words.contains("EX-CTL-01 양손 조작 장치") && words.contains("EX-RSK-01") && out["n"] == 1, "{words}");
    let open_risk = titled(&app, "risk", "추락");
    assert!(app.card("quality_safety_edit_risk", &json!({ "action": "delete", "ids": [open_risk["id"]] }), "ko").is_err());
    assert!(app.card("quality_safety_edit_action", &json!({ "action": "delete", "ids": [] }), "ko").unwrap_err().1.contains("`ids` must be"));
    let round = titled(&app, "inspection", "가공동");
    assert!(on_card(&approve(&app, "edit_inspection", json!({ "action": "delete", "ids": [round["id"]] })).0).contains("되돌릴 수 없어요"));
    let working = titled(&app, "job", "배관 교체");
    approve(&app, "edit_job", json!({ "action": "delete", "ids": [working["id"]] }));
    let (_, out) = approve(&app, "sample", json!({ "action": "clear" }));
    assert!(out["n"].as_i64().unwrap() > 40);
    assert_eq!(call(&app, "state", json!({}))["empty"], true);
}

#[test]
fn a_tool_tells_what_it_did_not_do() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let why = refused(&app, "edit_permit", json!({ "action": "pause", "ids": [9999], "why": "연기" }));
    assert!(why.starts_with("Nothing was changed.") && why.contains("9999"), "{why}");
    let working = rows(&app, "permit").into_iter().find(|p| p["status"] == "working").unwrap();
    let out = app.tool("quality_safety_edit_permit", &json!({ "action": "pause", "ids": [working["id"], 9999], "why": "연기" }), None, false).unwrap();
    assert!(out["summary"].as_str().unwrap().contains("9999"), "{out}");
    assert_eq!(out["result"], json!({ "n": 1, "failed": [{ "id": 9999, "no": null, "gone": true }] }));
    for (method, kind) in [("permit.archive", "permit"), ("action.archive", "action"), ("inspection.archive", "inspection"), ("checklist.archive", "checklist")] {
        assert_eq!(call(&app, method, json!({ "ids": [9999] })), json!({ "n": 0, "failed": [{ "id": 9999, "no": null, "gone": true }] }), "{kind}");
        assert!(refused(&app, &format!("edit_{kind}"), json!({ "action": "archive", "ids": [9999] })).contains("9999"));
    }

    let risks = rows(&app, "risk");
    let of = |status: &str| risks.iter().find(|r| r["status"] == status).unwrap().clone();
    let (draft, open_one) = (of("draft"), of("open"));
    let both = json!({ "action": "delete", "ids": [draft["id"], open_one["id"]] });
    let why = app.card("quality_safety_edit_risk", &both, "ko").unwrap_err().1;
    assert!(why.contains(open_one["no"].as_str().unwrap()) && !why.contains(draft["no"].as_str().unwrap()), "{why}");
    assert_eq!(rows(&app, "risk").len(), risks.len());
    let mixed = call(&app, "risk.delete", json!({ "ids": both["ids"] }));
    assert_eq!((&mixed["n"], &mixed["failed"][0]["no"]), (&json!(1), &open_one["no"]));

    let bad = json!({ "title": "추락", "likelihood": 9, "severity": "높음" });
    let why = refused(&app, "edit_risk", json!({ "action": "add", "rows": [bad] }));
    assert!(why.contains("추락") && why.contains("1 to 5"), "{why}");
    let out = app.tool("quality_safety_edit_risk", &json!({ "action": "add", "rows": [bad, { "title": "새 위험", "likelihood": 2 }] }), None, false).unwrap();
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
    assert_eq!(tool(&app, "risks", json!({ "packs": true }))["rows"].as_array().unwrap().len(), 4);
    assert_eq!(tool(&app, "people", json!({ "staff": true }))["rows"], json!([]));
    assert!(tool(&app, "checklists", json!({ "key": "five" }))["form"].is_object());
    assert_eq!(tool(&app, "permits", json!({ "again": permit["id"] }))["set"]["type"], "confined");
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

/// Two kinds never share a tool that changes them, and what an assistant outside the app cannot do is not offered to it.
#[test]
fn each_kind_has_a_tool_that_reads_it_and_one_that_changes_it() {
    let app = open();
    call(&app, "sample.load", json!({}));
    for (many, one) in [("inspections", "inspection"), ("checklists", "checklist"), ("actions", "action"), ("registers", "register"), ("risks", "risk"), ("controls", "control"), ("jobs", "job"), ("meetings", "meeting"), ("permits", "permit"), ("people", "person")] {
        let page = tool(&app, many, json!({ "limit": 1 }));
        assert_eq!(page["rows"].as_array().unwrap().len(), 1, "{many}");
        assert_eq!(page["total"], call(&app, "list", json!({ "kind": one }))["total"], "{many}");
        let whole = tool(&app, many, json!({ "id": page["rows"][0]["id"] }));
        assert!(whole["kind"] == one && whole["history"].is_array(), "{many}: {whole}");
        assert!(refused(&app, &format!("edit_{one}"), json!({ "action": "nothing" })).contains("must be one of: "), "{one}");
        assert!(refused(&app, many, json!({ "id": 1, "text": "x" })).contains("stands alone"), "{many}");
        assert!(refused(&app, many, json!({ "nothing": 1 })).contains("There is no `nothing`"), "{many}");
    }
    let settings = tool(&app, "settings", json!({}));
    assert_eq!((&settings["due"]["high"], &settings["types"]["hot"]["max"]), (&json!(3), &json!(8)));
    tool(&app, "edit_settings", json!({ "action": "save", "set": { "due": { "high": 1 }, "types": { "hot": { "max": 6 } } } }));
    let settings = tool(&app, "settings", json!({}));
    assert_eq!((&settings["due"], &settings["types"]["hot"]["max"]), (&json!({ "high": 1, "medium": 7, "low": 14 }), &json!(6)));
    let over = tool(&app, "risks", json!({ "over": true }));
    assert!(over["rows"].as_array().unwrap().iter().all(|r| r["over"] == true) && over["total"].as_u64().unwrap() > 0);
    assert_eq!(tool(&app, "risks", json!({ "status": "draft" }))["total"], over["counts"]["draft"]);
    assert_eq!(tool(&app, "actions", json!({ "due": "late" }))["total"], over_late(&app));
}

fn over_late(app: &App) -> Value {
    json!(rows(app, "action").iter().filter(|r| r["late"] == true).count())
}

#[test]
fn nothing_an_assistant_sends_is_dropped_or_bent() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let (job, permit, risk) = (titled(&app, "job", "배관 교체"), titled(&app, "permit", "배관 용접"), titled(&app, "risk", "프레스"));
    let before = call(&app, "rev", json!({}));
    for (name, args, why) in [
        ("edit_action", json!({ "action": "save", "set": { "title": "x", "duedate": "2027-01-01" } }), "There is no `set.duedate`"),
        ("edit_action", json!({ "action": "save", "set": { "title": "x", "assignee": { "nme": "박서진" } } }), "There is no `set.assignee.nme`"),
        ("edit_action", json!({ "action": "save", "set": { "title": "x", "assignee": { "id": 9999 } } }), "no person 9999"),
        ("edit_action", json!({ "action": "save", "set": { "title": "x", "due": "내일" } }), "YYYY-MM-DD"),
        ("edit_action", json!({ "action": "save", "title": "x" }), "There is no `title`"),
        ("edit_action", json!({ "action": "move", "to": "done" }), "`id` is missing"),
        ("edit_action", json!({ "action": "move", "id": "3", "to": "done" }), "a whole number"),
        ("edit_risk", json!({ "action": "save", "id": risk["id"], "set": { "likelihood": "3" } }), "`set.likelihood` must be"),
        ("edit_risk", json!({ "action": "save", "id": risk["id"], "set": { "left": 1 } }), "There is no `set.left`"),
        ("edit_job", json!({ "action": "save", "set": { "title": "x", "risks": [9999] } }), "no risk 9999"),
        ("edit_job", json!({ "action": "check", "id": job["id"], "answers": { "c999": true }, "differs": false }), "`answers` has no `c999`"),
        ("edit_job", json!({ "action": "plan", "id": job["id"], "steps": [{ "title": "x", "hold": "true" }] }), "`steps[0].hold` must be true or false"),
        ("edit_permit", json!({ "action": "request", "id": permit["id"], "set": { "extra": { "wathc": "정예린" } } }), "`set.extra` has no `wathc`"),
        ("edit_permit", json!({ "action": "pause", "ids": [permit["id"]], "why": "x", "by": "정예린" }), "There is no `by`"),
        ("edit_permit", json!({ "action": "close", "id": permit["id"], "by": "정예린", "note": "x" }), "`passed` is missing"),
        ("edit_meeting", json!({ "action": "save", "set": { "crew": [{ "who": "정예린", "sign": "x" }] } }), "There is no `set.crew[0].sign`"),
        ("edit_checklist", json!({ "action": "save", "title": "x", "form": { "pages": [{ "sections": [{ "items": [{ "ask": "x", "type": "choice", "options": [{ "text": "a", "falg": true }] }] }] }] } }), "There is no `form.pages[0].sections[0].items[0].options[0].falg`"),
        ("edit_settings", json!({ "action": "save", "set": { "types": { "hott": {} } } }), "There is no `set.types.hott`"),
        ("inspections", json!({ "status": "finished" }), "must be one of"),
        ("inspections", json!({ "from": "January" }), "YYYY-MM-DD"),
        ("export", json!({ "what": "list", "kind": "action", "filter": { "state": "done" } }), "There is no `filter.state`"),
    ] {
        let said = refused(&app, name, args.clone());
        assert!(said.contains(why), "{name} {args}: {said}");
    }
    assert_eq!(call(&app, "rev", json!({})), before);
    // What a tool gives can be sent back to it.
    for r in rows(&app, "checklist") {
        let send_back = || {
            let whole = tool(&app, "checklists", json!({ "id": r["id"] }));
            tool(&app, "edit_checklist", json!({ "action": "save", "id": r["id"], "title": whole["title"], "form": whole["form"] }));
            whole["form"].clone()
        };
        send_back();
        assert!(send_back() == send_back(), "{}", r["title"]);
    }
    let again = tool(&app, "permits", json!({ "again": permit["id"] }))["set"].clone();
    tool(&app, "edit_permit", json!({ "action": "request", "set": again }));
}

#[test]
fn what_cannot_be_taken_back_shows_a_card() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let job = titled(&app, "job", "배관 교체");
    assert!(refused(&app, "edit_job", json!({ "action": "cancel", "id": job["id"] })).contains("approval on a card"));
    let done = rows(&app, "inspection").into_iter().find(|r| r["status"] == "done").unwrap();
    let args = json!({ "action": "reopen", "id": done["id"] });
    let approved = call(&app, "get", json!({ "kind": "inspection", "id": done["id"] }))["approval"].is_object();
    let (card, out) = approve(&app, "edit_inspection", args);
    assert_eq!((on_card(&card).contains("승인"), &out["record"]["status"]), (approved, &json!("open")));
    let outside = |name: &str| app.tool(&format!("quality_safety_{name}"), &json!({ "action": "clear" }), None, true).unwrap_err().1;
    assert!(outside("sample").contains("inside the app"));
}

#[test]
fn a_photo_can_be_taken_out_and_a_signature_cannot() {
    let app = open();
    let kept = |kind: &str| call(&app, "file.add", json!({ "name": "s.png", "kind": kind, "data": base64::Engine::encode(&base64::prelude::BASE64_STANDARD, PNG) }))["id"].clone();
    let (photo, sign) = (kept("photo"), kept("sign"));
    let file = app.tool("quality_safety_export", &json!({ "what": "photo", "photo": photo }), None, false).unwrap()["files"][0].as_str().unwrap().to_string();
    assert!(file.ends_with(".png") && app.env().data.join(file).is_file());
    assert!(refused(&app, "export", json!({ "what": "photo", "photo": sign })).contains("error.gone"));
}

/// A widget is read by whoever stands beside the screen.
#[test]
fn a_glance_names_no_people_and_no_problems() {
    let app = open();
    assert_eq!(call(&app, "glance", json!({}))["empty"], true);
    call(&app, "sample.load", json!({}));
    let (all, today) = (call(&app, "glance", json!({})), call(&app, "today", json!({})));
    assert_eq!((all["todo"].as_array().unwrap().len(), all["jobs"].as_array().unwrap().len()), (today["todo"].as_array().unwrap().len(), today["jobs"].as_array().unwrap().len()));
    let same_permits = || (call(&app, "glance", json!({}))["permits"].as_array().unwrap().len(), call(&app, "today", json!({}))["tiles"]["permits"].as_u64().unwrap() as usize);
    assert_eq!(same_permits(), (3, 3));
    let words = all.to_string();
    for p in rows(&app, "person") {
        assert!(!words.contains(p["title"].as_str().unwrap()), "{}", p["title"]);
    }
    for a in rows(&app, "action") {
        assert!(!words.contains(a["title"].as_str().unwrap()), "{}", a["title"]);
    }
    // As on the page of today, the examples count only until there is a record of the person's own.
    call(&app, "action.save", json!({ "set": { "title": "내 것" } }));
    assert_eq!(same_permits(), (0, 0));
}

/// A storage as version 0.1.0 left it: the rows are written by hand and not by the code of today.
#[test]
fn what_an_earlier_version_kept_still_opens() {
    use plugin_kit::rusqlite::{Connection, params};
    let app = open();
    let file = app.env().db;
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let c = Connection::open(&file).unwrap();
    c.execute_batch(include_str!("../migrations/0001_init.sql")).unwrap();
    c.pragma_update(None, "user_version", 1).unwrap();
    c.execute("INSERT INTO settings (key, value) VALUES ('prefs', ?1)", [json!({ "me": { "id": 1, "name": "박서진" }, "soon": 30, "types": { "hot": { "max": 6 } } }).to_string()]).unwrap();
    c.execute("INSERT INTO numbers (kind, last) VALUES ('action', 7)", []).unwrap();
    let action = json!({ "description": "덮개를 다시 달아요", "type": "repair", "priority": "high", "due": "2026-12-01", "time": "09:30", "assignee": { "id": 1, "name": "박서진" }, "place": "가공동", "labels": ["덮개"], "repeat": null,
        "need": { "doing": [], "done": ["note"], "cannot": [] }, "series": null, "first": null, "next": null, "closed": null, "effect": null, "feed": [{ "id": "a1", "at": 5, "who": "박서진", "text": "부품을 샀어요", "photos": ["f1"] }], "source": null });
    for (id, kind, no, title, status, data) in [(1, "person", "", "박서진", "", json!({ "dept": "품질팀", "from": null, "hidden": false })), (2, "action", "AC-0007", "덮개 고치기", "todo", action),
        (3, "register", "", "공장 등록부", "", json!({ "scope": "", "accept": 2, "cycle": 6 })), (4, "risk", "RSK-01", "끼임", "draft", json!({ "register": 3, "hazard": "", "description": "", "category": "기계", "place": "가공동", "owner": null, "likelihood": 4, "severity": 4, "target": null, "cycle": 6, "counted_from": null, "next_review": null, "reviews": [], "acceptance": null, "closed_why": null, "links": [] }))] {
        c.execute("INSERT INTO records (id, kind, no, title, status, created, updated, data) VALUES (?1, ?2, ?3, ?4, ?5, 5, 5, ?6)", params![id, kind, no, title, status, data.to_string()]).unwrap();
    }
    c.execute("INSERT INTO history (record, at, who, what, field, old, new) VALUES (2, 5, '박서진', 'did.changed', 'field.title', '덮개', '덮개 고치기')", []).unwrap();
    c.execute("INSERT INTO files (id, kind, name, mime, bytes, at) VALUES ('f1', 'photo', '덮개.png', 'image/png', ?1, 5)", [PNG]).unwrap();
    drop(c);

    let a = tool(&app, "actions", json!({ "id": 2 }));
    assert_eq!((&a["no"], &a["due"], &a["assignee"]["name"], &a["feed"][0]["text"], &a["history"][0]["old"]), (&json!("AC-0007"), &json!("2026-12-01"), &json!("박서진"), &json!("부품을 샀어요"), &json!("덮개")));
    assert_eq!(tool(&app, "risks", json!({ "id": 4 }))["now"]["score"], 16);
    let settings = tool(&app, "settings", json!({}));
    assert_eq!((&settings["soon"], &settings["review"], &settings["types"]["hot"]["max"], &settings["me"]["name"]), (&json!(30), &json!(14), &json!(6), &json!("박서진")));
    assert!(call(&app, "file.get", json!({ "id": "f1" }))["url"].as_str().unwrap().starts_with("data:image/png"));
    let next = tool(&app, "edit_action", json!({ "action": "save", "set": { "title": "다음 것" } }));
    assert_eq!(next["record"]["no"], "AC-0008");
    assert_eq!(call(&app, "glance", json!({}))["todo"][0]["why"], "todo.action_late_who");
}
