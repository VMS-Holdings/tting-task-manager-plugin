use super::{Rig, call, open, person, sample};
use crate::{sample as made_up, store, tools};
use plugin_kit::App;
use plugin_kit::serde_json::{Value, json};

fn name(short: &str) -> String {
    format!("social_enterprise_report_{short}")
}
fn ask(app: &App, short: &str, args: Value) -> Value {
    app.tool(&name(short), &args, None, false).unwrap_or_else(|e| panic!("{short} {args}: {e:?}"))["result"].clone()
}
fn refused(app: &App, short: &str, args: Value) -> String {
    app.tool(&name(short), &args, None, false).expect_err(short).1
}
fn approve(app: &App, short: &str, args: Value) -> Value {
    let card = app.card(&name(short), &args, "ko").unwrap();
    app.tool(&name(short), &args, Some(&card["stamp"]), false).unwrap()["result"].clone()
}

#[test]
fn everything_is_covered() {
    assert_eq!(open("en").problems(), Vec::<String>::new());
}

#[test]
fn says_when_another_plugin_has_to_be_updated() {
    let app = open("ko");
    sample(&app);
    app.host.stand_in(|_, _| Err("forbidden: hr_records does not provide hr_records_own_staff".into()));
    assert!(refused(&app, "staff", json!({ "from_hr": true })).contains("has to update"));
    assert!(ask(&app, "finance", json!({ "ledger": true }))["sales_ledger"].as_str().unwrap().contains("has to update"));
}

#[test]
fn reads_what_there_is() {
    let app = open("ko");
    assert!(refused(&app, "company", json!({})).contains("no report"));
    sample(&app);
    for t in tools::TOOLS.iter().filter(|t| t.reads && t.need.is_empty()) {
        let v = app.tool(t.name, &json!({ "report": "sample" }), None, false).unwrap_or_else(|e| panic!("{}: {e:?}", t.name));
        assert!(!v["summary"].as_str().unwrap().is_empty());
    }
    assert_eq!(ask(&app, "meetings", json!({}))["lines"].as_array().unwrap().len(), 2, "without `report`, the one there is");
    assert!(refused(&app, "company", json!({ "report": "1999" })).contains("1999"));
    let checks = ask(&app, "checks", json!({}));
    assert!(checks["checks"].as_array().unwrap().iter().all(|k| !k["title"].as_str().unwrap().contains("checks.")));
    assert_eq!((&checks["blank"], &checks["fix"], &checks["look"]), (&json!(2), &json!(2), &json!(1)));
}

#[test]
fn a_hundred_at_a_time() {
    let r = Rig::new();
    for i in 0..101 {
        r.add("owner", json!({ "name": format!("a{i}") }));
        r.add("staff", person(&format!("a{i}"), json!({})));
    }
    for (short, list) in [("owners", "lines"), ("staff", "people")] {
        let v = ask(&r.app, short, json!({}));
        assert_eq!((v[list].as_array().unwrap().len(), &v["more"]), (100, &json!(true)));
        let v = ask(&r.app, short, json!({ "from": 100 }));
        assert_eq!((v[list].as_array().unwrap().len(), &v["more"]), (1, &json!(false)));
    }
}

#[test]
fn fields() {
    let r = Rig::new();
    let rev = ask(&r.app, "finance", json!({}))["rev"].clone();
    let set = |rev: &Value, fields: Value| json!({ "action": "set", "report": "2025", "rev": rev, "fields": fields });
    let v = ask(&r.app, "edit_finance", set(&rev, json!({ "finance.sales": 10, "finance.mixed_support": 10 })));
    assert_eq!((&v["changed"], r.book().n("finance.sales")), (&json!(true), Some(10)));
    let old = ask(&r.app, "edit_finance", set(&rev, json!({ "finance.sales": 11 })));
    assert_eq!((&old["changed"], &old["fields"]["finance.sales"], r.book().n("finance.sales")), (&json!(false), &json!(10), Some(10)));
    let e = refused(&r.app, "edit_finance", set(&v["rev"], json!({ "finance.cogs": 5, "finance.sga": -1 })));
    assert!(e.contains("finance.sga") && e.contains("bad.negative") && e.contains("Nothing was changed"), "{e}");
    assert_eq!(r.book().n("finance.cogs"), None, "all or nothing");
    assert!(refused(&r.app, "edit_finance", set(&v["rev"], json!({ "company.name": "a" }))).contains("company.name"));
    let e = refused(&r.app, "edit_finance", set(&v["rev"], json!({ "finance.sales": 9 })));
    assert!(e.contains("finance.sales") && e.contains("bad.less_than_support"), "{e}");
    let v = ask(&r.app, "edit_finance", set(&v["rev"], json!({ "finance.sales": 9, "finance.mixed_support": 8 })));
    assert_eq!((&v["changed"], r.book().n("finance.mixed_support")), (&json!(true), Some(8)), "both go down together");
}

#[test]
fn lines() {
    let r = Rig::new();
    let v = ask(&r.app, "edit_support", json!({ "action": "add", "report": "2025", "fields": { "what": "a", "amount": 5 } }));
    let (id, rev) = (v["line"]["id"].clone(), v["line"]["rev"].clone());
    let change = |rev: &Value, n: i64| ask(&r.app, "edit_support", json!({ "action": "change", "id": id, "rev": rev, "fields": { "amount": n } }));
    let v = change(&rev, 6);
    assert_eq!((&v["line"]["what"], &v["line"]["amount"]), (&json!("a"), &json!(6)), "what is not given stays");
    let old = change(&rev, 7);
    assert_eq!((&old["changed"], &old["line"]["amount"]), (&json!(false), &json!(6)));
    assert!(refused(&r.app, "edit_owner", json!({ "action": "change", "id": id, "rev": 2, "fields": { "name": "a" } })).contains("no such line"));
    assert!(refused(&r.app, "edit_owner", json!({ "action": "delete", "ids": [id] })).contains("Nothing was deleted"));
    let gone = ask(&r.app, "edit_support", json!({ "action": "delete", "ids": [id] }));
    assert_eq!(r.book().lines.len(), 0);
    ask(&r.app, "edit_support", json!({ "action": "restore", "undo": gone["undo"] }));
    assert_eq!(r.book().lines.len(), 1);
}

#[test]
fn meetings() {
    let r = Rig::new();
    let meet = json!({ "action": "add", "report": "2025", "fields": { "date": "2025-02-01", "people": [{ "name": "a", "role": "exec" }] } });
    assert!(refused(&r.app, "edit_meeting", meet.clone()).contains("add_body"));
    let body = ask(&r.app, "edit_meeting", json!({ "action": "add_body", "report": "2025", "body": { "kind": "board" } }))["line"].clone();
    ask(&r.app, "edit_meeting", meet);
    let v = ask(&r.app, "edit_meeting", json!({ "action": "change_body", "id": body["id"], "rev": body["rev"], "body": { "name": "b" } }));
    assert_eq!((&v["line"]["kind"], &v["line"]["main"]), (&json!("board"), &json!(true)));
    assert_eq!(ask(&r.app, "edit_meeting", json!({ "action": "delete", "ids": [body["id"]] }))["deleted"], 2);
}

#[test]
fn birthdays_and_groups_stay_here() {
    let r = Rig::new();
    let add = json!({ "action": "add", "report": "2025", "fields": person("a", json!({ "birth": "1961-02-03", "group": "low_income", "group_since": "2025-04-05", "wage": null })) });
    let line = ask(&r.app, "edit_staff", add)["line"].clone();
    r.add("staff", person("b", json!({ "birth": "1962-02-03" })));
    r.add("staff", person("c", json!({ "birth": "1991-02-03", "group": "elder" })));
    assert_eq!((&line["birth"], &line["group"], &line["group_since"]), (&json!("filled"), &json!("filled"), &json!("filled")));
    let mut out = vec![line.clone(), ask(&r.app, "staff", json!({})), ask(&r.app, "checks", json!({ "passed": true }))];
    out.push(ask(&r.app, "edit_staff", json!({ "action": "change", "id": line["id"], "rev": 1, "fields": { "wage": 5 } })));
    out.push(ask(&r.app, "edit_staff", json!({ "action": "change", "id": line["id"], "rev": 1, "fields": { "wage": 6 } })));
    for key in r.calc().as_object().unwrap().keys().filter(|k| k.starts_with("staff.")) {
        if let Ok(v) = r.app.tool(&name("evidence"), &json!({ "key": key }), None, false) {
            if !key.starts_with("staff.all.") {
                assert_eq!((&v["result"]["used"], &v["result"]["left"]), (&json!([]), &json!([])), "{key}");
            }
            out.push(v);
        }
    }
    for v in &out {
        let text = v.to_string();
        for secret in ["1961", "1962", "1991", "2025-04-05", "low_income", "\"elder\"", "staff_elder", "staff_not_elder", "staff_low_income"] {
            assert!(!text.contains(secret), "{secret} in {text}");
        }
    }
    let hidden = &out[2]["checks"];
    assert!(hidden.as_array().unwrap().iter().any(|k| k["title"].as_str().unwrap().starts_with("3 people")), "{hidden}");
    let key = format!("staff_low_income:{}", line["id"]);
    assert!(refused(&r.app, "answer_check", json!({ "action": "pass", "report": "2025", "key": key, "memo": "" })).contains("on the screen"));
}

#[test]
fn cards() {
    let app = open("ko");
    sample(&app);
    let own = call(&app, "create", json!({ "year": 2024 }))["id"].as_i64().unwrap();
    let args = json!({ "action": "delete", "report": "2024" });
    refused(&app, "edit_report", args.clone());
    let card = app.card(&name("edit_report"), &args, "ko").unwrap();
    assert!(card["rows"].as_array().unwrap().iter().any(|r| r["value"] == "2024") && !card.to_string().contains("card."));
    call(&app, "field.set", json!({ "id": own, "key": "company.name", "value": "a" }));
    assert!(app.tool(&name("edit_report"), &args, Some(&card["stamp"]), false).is_err(), "the report changed after the card was shown");
    approve(&app, "edit_report", args.clone());
    assert!(store::of_year(&app.db().unwrap(), 2024).unwrap().is_none());
    assert!(refused(&app, "edit_report", json!({ "action": "delete" })).contains("report"));
    for what in ["staff", "evidence"] {
        refused(&app, "export", json!({ "action": what, "report": "sample" }));
        assert!(app.card(&name("export"), &json!({ "action": what, "report": "sample" }), "ko").is_ok());
    }
}

#[test]
fn the_sample() {
    let app = open("en");
    ask(&app, "sample", json!({ "action": "load" }));
    ask(&app, "sample", json!({ "action": "clear" }));
    assert_eq!(made_up::id(&app.db().unwrap()).unwrap(), None);
    let (id, _) = sample(&app);
    call(&app, "field.set", json!({ "id": id, "key": "company.fax", "value": "1" }));
    assert!(refused(&app, "sample", json!({ "action": "clear" })).contains("clear_changed"));
    approve(&app, "sample", json!({ "action": "clear_changed" }));
    assert_eq!(made_up::id(&app.db().unwrap()).unwrap(), None);
}

#[test]
fn deleting_files_and_materials() {
    let r = Rig::new();
    let (c, data) = (r.c(), r.app.env().data);
    std::fs::create_dir_all(data.join("files")).unwrap();
    std::fs::write(data.join("files/a.pdf"), "a").unwrap();
    c.execute("INSERT INTO files (id, report, doc, name, path, size, at) VALUES (1, ?1, 'doc.plan', 'a.pdf', 'files/a.pdf', 1, 0)", [r.id]).unwrap();
    let args = json!({ "action": "delete_file", "file": 1 });
    refused(&r.app, "edit_document", args.clone());
    assert!(data.join("files/a.pdf").exists());
    approve(&r.app, "edit_document", args.clone());
    assert!(!data.join("files/a.pdf").exists());
    assert!(r.app.card(&name("edit_document"), &args, "en").is_err());
}

#[test]
fn answers() {
    let r = Rig::new();
    let id = r.add("staff", person("a", json!({ "hours": 530 })));
    ask(&r.app, "answer_check", json!({ "action": "answer", "report": "2025", "question": "ask.cert_same", "answer": "yes" }));
    assert_eq!(r.book().s("ask.cert_same"), "yes");
    let has = || r.open().iter().any(|k| k.0 == "staff_hours");
    for (action, open) in [("pass", false), ("unpass", true)] {
        ask(&r.app, "answer_check", json!({ "action": action, "report": "2025", "key": format!("staff_hours:{id}"), "memo": "" }));
        assert_eq!(has(), open, "{action}");
    }
    refused(&r.app, "answer_check", json!({ "action": "pass", "report": "2025", "key": "no_owner", "memo": "" }));
}

#[test]
fn dates() {
    let r = Rig::new();
    sample(&r.app);
    let days = |from: &str, to: &str| call(&r.app, tools::DATES, json!({ "from": from, "to": to }))["result"]["dates"].as_array().unwrap().iter().map(|d| (d["kind"].as_str().unwrap().to_string(), d["date"].as_str().unwrap().to_string())).collect::<Vec<_>>();
    let all = || days("2000-01-01", "2100-01-01");
    let is = |kind: &str, date: &str| (kind.to_string(), date.to_string());
    r.add("article", json!({ "kind": "name", "changed": "2025-09-10" }));
    r.add("article", json!({ "kind": "name", "changed": "2025-09-11", "reported": true, "reported_on": "2025-09-12" }));
    assert_eq!(all(), [is("articles_due", "2025-09-24"), is("report_due", "2026-04-30")]);
    assert_eq!(days("2026-04-30", "2026-04-30").len(), 1);
    assert_eq!(days("2026-05-01", "2026-05-01").len(), 0);
    let set = |v: Value| call(&r.app, "report.set", json!({ "id": r.id, "set": v }));
    set(json!({ "submitted": "2026-04-01", "fix_asked": "2026-05-01", "fix_due": "2026-05-15" }));
    assert_eq!(all(), [is("articles_due", "2025-09-24"), is("fix_due", "2026-05-15")]);
    set(json!({ "fixed": "2026-05-10" }));
    assert_eq!(all().len(), 1);
    for bad in [json!({}), json!({ "from": "2026-01-01" }), json!({ "from": "2026-01-02", "to": "2026-01-01" }), json!({ "from": "2026-13-01", "to": "2027-01-01" })] {
        assert!(r.app.call(tools::DATES, &bad).is_err(), "{bad}");
    }
}

#[test]
fn at_most_five_hundred_dates() {
    let r = Rig::new();
    let c = r.c();
    for _ in 0..500 {
        store::insert_line(&c, r.id, "article", &json!({ "changed": "2025-01-01" }), &store::From::hand()).unwrap();
    }
    let v = call(&r.app, tools::DATES, json!({ "from": "2025-01-01", "to": "2026-12-31" }));
    assert_eq!((v["result"]["dates"].as_array().unwrap().len(), &v["result"]["more"]), (500, &json!(true)));
}
