use super::*;

#[track_caller]
fn ask(app: &App, name: &str, args: Value) -> Value {
    app.tool(name, &args, None, false).unwrap_or_else(|e| panic!("{name} {args}: {}", e.1))["result"].clone()
}

#[track_caller]
fn no(app: &App, name: &str, args: Value) -> String {
    match app.tool(name, &args, None, false) {
        Ok(v) => panic!("{name} worked: {v}"),
        Err(e) => {
            assert!(!e.1.starts_with("error.") && !e.1.starts_with("bad."), "{}", e.1);
            e.1
        }
    }
}

/// Shows the card and approves it.
#[track_caller]
fn approve(app: &App, name: &str, args: Value) -> (Value, Value) {
    assert!(no(app, name, args.clone()).contains("approval"));
    let card = app.card(name, &args, "ko").unwrap_or_else(|e| panic!("{}", e.1));
    let done = app.tool(name, &args, Some(&card["stamp"]), false).unwrap_or_else(|e| panic!("{}", e.1));
    (card, done["result"].clone())
}

fn tc(app: &App) -> i64 {
    let v = ask(app, "charter_parties_edit", json!({ "action": "add", "kind": "tc", "side": "in", "agreed": true, "changes": [
        { "at": "vessel", "value": "Solbaram Star" }, { "at": "party", "value": "Narae Maritime" }, { "at": "delivery/est", "value": "2027-01-10 06:00" },
        { "at": "period/min", "value": 4 }, { "at": "period/max", "value": 6 }, { "at": "hire/+", "value": { "id": "h1", "rate": "12500" } } ] }));
    assert_eq!((&v["status"], &v["kind"]), (&json!("fixed"), &json!("tc")));
    v["id"].as_i64().unwrap()
}

#[test]
fn everything_is_declared() {
    let app = app();
    assert_eq!(app.problems(), Vec::<String>::new());
    assert_eq!(app.contract()["asks"], json!(["cancel", "delete", "file.delete", "option.set", "sample.clear", "template.delete"]));
    let tools = app.contract()["tools"].clone();
    assert_eq!(tools.as_array().unwrap().len(), 30);
}

#[test]
fn a_charter_is_added_changed_and_called_off() {
    let app = app();
    let id = tc(&app);
    let v = ask(&app, "charter_parties_find", json!({ "id": id }));
    assert_eq!((&v["terms"]["hire"][0]["rate"], &v["log"][0]["who"]), (&json!("12500"), &json!("ai")));
    let v = ask(&app, "charter_parties_edit", json!({ "action": "change", "id": id, "changes": [{ "at": "hire/h1/rate", "value": 13000 }, { "at": "area", "value": "Far East" }] }));
    assert!(v["calc"]["hires"].get("rows").is_none());
    assert_eq!(ask(&app, "charter_parties_find", json!({ "q": "narae" }))["rows"][0]["rate"], "13000");
    let set = |at: &str, value: Value| json!({ "action": "change", "id": id, "changes": [{ "at": at, "value": value }] });
    assert!(no(&app, "charter_parties_edit", set("extensions/+", json!({}))).contains("charter_parties_edit_extension"));
    assert!(no(&app, "charter_parties_edit", set("nothing", json!(1))).len() > 10);
    assert!(no(&app, "charter_parties_edit", set("delivery/est", json!("tomorrow"))).contains("2027-01-15 06:00"));
    let mut stale = set("area", json!("West"));
    stale["changes"][0]["was"] = json!("Elsewhere");
    assert!(no(&app, "charter_parties_edit", stale).contains("Far East"));
    assert!(no(&app, "charter_parties_edit", json!({ "action": "status", "id": id, "status": "cancelled" })).contains("cancel"));
    assert!(no(&app, "charter_parties_edit", json!({ "action": "status", "id": id, "status": "delivered" })).contains("actual time"));

    let copy = ask(&app, "charter_parties_edit", json!({ "action": "copy", "id": id, "other_side": true }));
    assert_eq!((&copy["side"], copy.get("party")), (&json!("out"), None));
    let v = ask(&app, "charter_parties_edit", json!({ "action": "bulk", "ids": [id, copy["id"], 999], "area": "West" }));
    assert_eq!((&v["changed"], v["skipped"].as_array().unwrap().len()), (&json!(2), 1));

    let (card, v) = approve(&app, "charter_parties_edit", json!({ "action": "cancel", "id": id }));
    let words = card.to_string();
    assert!(words.contains("SOLB-I0001") && words.contains("Solbaram Star") && words.contains("Narae Maritime") && words.contains("취소"), "{words}");
    assert_eq!(v["status"], "cancelled");
    assert!(no(&app, "charter_parties_edit", set("area", json!("x"))).contains("cancelled"));
    let (card, v) = approve(&app, "charter_parties_edit", json!({ "action": "delete", "ids": [id, copy["id"]] }));
    assert_eq!((card["rows"][0]["label"].clone(), v["deleted"].clone()), (json!("SOLB-I0001"), json!(2)));
    assert_eq!(ask(&app, "charter_parties_find", json!({}))["total"], 0);
}

#[test]
fn an_approval_is_only_for_what_the_card_showed() {
    let app = app();
    let id = tc(&app);
    let args = json!({ "action": "delete", "ids": [id] });
    let stamp = app.card("charter_parties_edit", &args, "ko").unwrap()["stamp"].clone();
    ask(&app, "charter_parties_edit", json!({ "action": "change", "id": id, "changes": [{ "at": "area", "value": "West" }] }));
    assert!(app.tool("charter_parties_edit", &args, Some(&stamp), false).unwrap_err().1.contains("no longer"));
    assert!(app.tool("charter_parties_edit", &args, Some(&stamp), true).is_err());
}

#[test]
fn installments_and_deductions() {
    let app = app();
    let id = tc(&app);
    let v = ask(&app, "charter_parties_hires", json!({ "id": id, "limit": 1 }));
    assert_eq!((&v["rows"][0]["total"], v["rows"].as_array().unwrap().len()), (&json!("187500.00"), 1));
    let hire = |action: &str, more: Value| {
        let mut args = json!({ "action": action, "id": id });
        more.as_object().unwrap().iter().for_each(|(k, v)| args[k] = v.clone());
        args
    };
    let v = ask(&app, "charter_parties_edit_hire", hire("cut_add", json!({ "n": 1, "kind": "offhire", "amount": 2500.5, "why": "Crane" })));
    assert_eq!(v["installment"]["total"], "184999.50");
    let cut = v["installment"]["cuts"][0]["id"].clone();
    assert!(no(&app, "charter_parties_edit_hire", hire("paid", json!({ "n": 1, "seen": "187500.00" }))).contains("184999.50"));
    assert!(no(&app, "charter_parties_edit_hire", hire("paid", json!({ "n": 1 }))).contains("seen"));
    assert_eq!(ask(&app, "charter_parties_edit_hire", hire("cut_edit", json!({ "cut": cut, "amount": "500" })))["installment"]["total"], "187000.00");
    assert_eq!(ask(&app, "charter_parties_edit_hire", hire("cut_move", json!({ "cut": cut, "n": 2 })))["installment"]["n"], 2);
    ask(&app, "charter_parties_edit_hire", hire("cut_remove", json!({ "cut": cut })));
    assert_eq!(ask(&app, "charter_parties_edit_hire", hire("paid", json!({ "n": 1, "seen": "187500" })))["installment"]["state"], "paid");
    assert!(no(&app, "charter_parties_edit_hire", hire("carry", json!({}))).contains("No handled"));
    ask(&app, "charter_parties_edit", json!({ "action": "change", "id": id, "changes": [{ "at": "hire/h1/rate", "value": "12600" }] }));
    let v = ask(&app, "charter_parties_edit_hire", hire("carry", json!({})));
    assert_eq!((&v["installment"]["n"], &v["installment"]["cuts"][0]["amount"]), (&json!(2), &json!("-1500.00")));
    assert!(no(&app, "charter_parties_edit_hire", hire("reopen", json!({ "n": 1 }))).contains("cut_remove"));
    assert!(no(&app, "charter_parties_edit_hire", hire("forget", json!({ "n": 1 }))).contains("reopen"));
}

#[test]
fn notices_and_options() {
    let app = app();
    let id = tc(&app);
    let v = ask(&app, "charter_parties_edit_notice", json!({ "action": "make", "id": id, "at": "redelivery", "text": "20/10" }));
    assert_eq!((v["rows"].as_array().unwrap().len(), &v["rows"][0]["send"]), (2, &json!(true)));
    let notice = v["rows"][0]["notice"].clone();
    let v = ask(&app, "charter_parties_edit_notice", json!({ "action": "sent", "id": id, "notice": notice }));
    assert_eq!(v["rows"][0]["sent"], "2026-12-31");
    ask(&app, "charter_parties_edit_notice", json!({ "action": "edit", "id": id, "notice": notice, "name": "First" }));
    ask(&app, "charter_parties_edit_notice", json!({ "action": "follow", "id": id, "at": "redelivery", "follow": "off" }));
    ask(&app, "charter_parties_edit_notice", json!({ "action": "add", "id": id, "at": "delivery", "days": 5 }));
    let v = ask(&app, "charter_parties_edit_notice", json!({ "action": "delete", "id": id, "notice": notice }));
    assert_eq!((v["rows"].as_array().unwrap().len(), &v["follow"]["redelivery"]), (2, &json!("off")));
    assert!(no(&app, "charter_parties_edit_notice", json!({ "action": "make", "id": id, "at": "redelivery", "text": "soon" })).contains("20/10/5"));
    assert_eq!(ask(&app, "charter_parties_notices", json!({ "id": id }))["rows"].as_array().unwrap().len(), 2);

    let ext = |action: &str, more: Value| {
        let mut args = json!({ "action": action, "id": id });
        more.as_object().unwrap().iter().for_each(|(k, v)| args[k] = v.clone());
        args
    };
    let v = ask(&app, "charter_parties_edit_extension", ext("add", json!({ "n": 3, "unit": "month", "rate": 13500, "deadline": "2027-03-01" })));
    let row = json!({ "extension": v["rows"][0]["id"] });
    assert_eq!(ask(&app, "charter_parties_extensions", json!({ "id": id, "extension": row["extension"] }))["if_exercised"]["can"], true);
    let (card, v) = approve(&app, "charter_parties_edit_extension", ext("exercise", row.clone()));
    let words = card.to_string();
    assert!(words.contains("13,500") && words.contains("SOLB-I0001") && words.contains("→"), "{words}");
    assert_eq!(v["calc"]["hire"].as_object().unwrap().len(), 2);
    assert!(no(&app, "charter_parties_edit_extension", ext("decline", row.clone())).contains("take_back"));
    assert!(no(&app, "charter_parties_edit_extension", ext("delete", row.clone())).contains("take_back"));
    assert_eq!(ask(&app, "charter_parties_edit_extension", ext("take_back", row.clone()))["rows"][0]["state"], "open");
    ask(&app, "charter_parties_edit_extension", ext("edit", json!({ "extension": row["extension"], "rate": null })));
    ask(&app, "charter_parties_edit_extension", ext("decline", row.clone()));
    ask(&app, "charter_parties_edit_extension", ext("delete", row));

    let v = ask(&app, "charter_parties_edit_purchase", ext("add", json!({ "what": "right", "price": "21000000", "deadline": "2027-04-01" })));
    let row = json!({ "purchase": v["rows"][0]["id"] });
    for (action, state) in [("exercised", "used"), ("reopen", "open"), ("decline", "declined")] {
        assert_eq!(ask(&app, "charter_parties_edit_purchase", ext(action, row.clone()))["rows"][0]["state"], state);
    }
    assert_eq!(ask(&app, "charter_parties_purchases", json!({ "id": id }))["rows"][0]["price"], "21000000");
    ask(&app, "charter_parties_edit_purchase", ext("delete", row));
}

#[test]
fn liftings_nominations_and_tasks() {
    let app = app();
    let coa = ask(&app, "charter_parties_edit", json!({ "action": "add", "kind": "coa", "side": "out", "changes": [
        { "at": "cargo", "value": "Coal" }, { "at": "party", "value": "Areum Energy" }, { "at": "qty", "value": 120000 }, { "at": "ports/+", "value": { "way": "load", "port": "Pohang" } }, { "at": "ports/+", "value": { "way": "dis", "port": "Busan" } } ] }));
    let id = coa["id"].clone();
    let v = ask(&app, "charter_parties_edit_nomination", json!({ "action": "add", "id": id, "name": "Name the ship", "due": -20, "start": -25 }));
    let nom = v["rows"][0]["id"].clone();
    let plan = ask(&app, "charter_parties_plan", json!({ "id": id, "what": "liftings", "n": 3, "days": 90, "start": "2027-03-01 00:00" }));
    assert_eq!((&plan["qty"], plan["rows"].as_array().unwrap().len()), (&json!("120000"), 3));
    let make = json!({ "action": "make", "id": id, "v": plan["v"], "rows": plan["rows"] });
    let made = ask(&app, "charter_parties_edit", make.clone());
    assert_eq!(made["ids"].as_array().unwrap().len(), 3);
    assert!(no(&app, "charter_parties_edit", make).contains("charter_parties_plan"));
    let v = ask(&app, "charter_parties_tasks", json!({ "contract": made["ids"][0] }));
    assert_eq!((&v["rows"][0]["date"], &v["rows"][0]["from_nomination"]), (&json!("2027-02-09"), &json!(true)));
    ask(&app, "charter_parties_edit_nomination", json!({ "action": "edit", "id": id, "nomination": nom, "due": -10, "existing": true }));
    let task = ask(&app, "charter_parties_tasks", json!({ "contract": made["ids"][0] }))["rows"][0].clone();
    assert_eq!(task["date"], "2027-02-19");
    assert_eq!(ask(&app, "charter_parties_edit_task", json!({ "action": "state", "task": task["id"], "state": "done" }))["state"], "done");
    ask(&app, "charter_parties_edit_nomination", json!({ "action": "delete", "id": id, "nomination": nom }));
    assert_eq!(ask(&app, "charter_parties_nominations", json!({ "id": id }))["rows"], json!([]));

    assert!(no(&app, "charter_parties_edit_task", json!({ "action": "add", "name": "Call" })).contains("date"));
    let t = ask(&app, "charter_parties_edit_task", json!({ "action": "add", "name": "Call", "date": "2027-01-05" }));
    ask(&app, "charter_parties_edit_task", json!({ "action": "edit", "task": t["id"], "important": true }));
    let due = ask(&app, "charter_parties_due", json!({ "q": "call" }));
    assert_eq!((&due["rows"][0]["finish"]["args"]["task"], &due["rows"][0]["important"]), (&t["id"], &json!(true)));
    assert_eq!(ask(&app, "charter_parties_edit_task", json!({ "action": "delete", "task": t["id"] }))["deleted"]["name"], "Call");

    let (card, v) = approve(&app, "charter_parties_edit", json!({ "action": "cancel", "id": id, "liftings": true }));
    assert!(card.to_string().contains('3'));
    assert_eq!(v["status"], "cancelled");
    approve(&app, "charter_parties_edit", json!({ "action": "delete", "ids": [id], "liftings": true }));
    assert_eq!(ask(&app, "charter_parties_find", json!({}))["total"], 0);
}

#[test]
fn templates_files_and_views() {
    let app = app();
    let id = tc(&app);
    let t = ask(&app, "charter_parties_edit_template", json!({ "action": "save", "id": id, "name": "Usual" }))["template"].clone();
    ask(&app, "charter_parties_edit_template", json!({ "action": "edit", "template": t, "changes": [{ "at": "area", "value": "Far East" }] }));
    ask(&app, "charter_parties_edit_template", json!({ "action": "rename", "template": t, "name": "Usual terms" }));
    assert_eq!(ask(&app, "charter_parties_templates", json!({}))["rows"][0]["name"], "Usual terms");
    let v = ask(&app, "charter_parties_edit", json!({ "action": "add", "kind": "tc", "side": "in", "template": t, "changes": [{ "at": "vessel", "value": "Dalbit" }] }));
    let terms = ask(&app, "charter_parties_find", json!({ "id": v["id"] }))["terms"].clone();
    assert_eq!((&terms["vessel"], &terms["area"], &terms["hire"][0]["rate"]), (&json!("Dalbit"), &json!("Far East"), &json!("12500")));
    assert!(no(&app, "charter_parties_edit", json!({ "action": "delete", "ids": [t] })).contains("no charter"));
    let (card, _) = approve(&app, "charter_parties_edit_template", json!({ "action": "delete", "template": t }));
    assert!(card.to_string().contains("Usual terms"));

    assert!(no(&app, "charter_parties_edit_file", json!({ "action": "add_link", "id": id, "url": "file:///etc/hosts" })).contains("https://"));
    let v = ask(&app, "charter_parties_edit_file", json!({ "action": "add_link", "id": id, "url": "https://example.com/cp", "name": "CP" }));
    let file = v["files"][0]["id"].clone();
    ask(&app, "charter_parties_edit_file", json!({ "action": "rename", "file": file, "name": "Charter party" }));
    let (card, v) = approve(&app, "charter_parties_edit_file", json!({ "action": "delete", "file": file }));
    assert!(card.to_string().contains("Charter party") && v["files"] == json!([]));

    let v = ask(&app, "charter_parties_edit_view", json!({ "action": "save", "name": "In", "filter": { "side": "in" }, "sort": "party", "descending": true }));
    assert_eq!(v["rows"][0]["sort"], json!(["party", true]));
    let v = ask(&app, "charter_parties_edit_view", json!({ "action": "edit", "view": v["view"], "name": "Hired in" }));
    assert_eq!((&v["rows"][0]["name"], &v["rows"][0]["filter"]["side"]), (&json!("Hired in"), &json!("in")));
    assert_eq!(ask(&app, "charter_parties_find", json!({ "view": v["view"].to_string() }))["total"], 2);
    ask(&app, "charter_parties_edit_view", json!({ "action": "delete", "view": v["view"] }));
    assert_eq!(ask(&app, "charter_parties_views", json!({}))["rows"].as_array().unwrap().len(), 5);
}

#[test]
fn the_tools_without_a_kind() {
    let app = app();
    assert_eq!(ask(&app, "charter_parties_sample", json!({ "action": "load" }))["n"], 12);
    let v = ask(&app, "charter_parties_due", json!({ "hire_sums": true }));
    assert_eq!((&v["counts"]["all"], v["this_month"]["sums"].is_array()), (&json!(34), true));
    for d in v["rows"].as_array().unwrap() {
        let tool = d["finish"]["tool"].as_str().unwrap();
        assert!(app.contract()["tools"].as_array().unwrap().iter().any(|t| t["name"] == *tool));
    }
    for what in ["laycan", "hire", "vessels"] {
        assert!(!ask(&app, "charter_parties_schedule", json!({ "what": what }))["lanes"].as_array().unwrap().is_empty());
    }
    app.host.stand_in(|_, _| Err("timed out".into()));
    let read = ask(&app, "charter_parties_read_text", json!({ "text": crate::read::SAMPLE }));
    let v = ask(&app, "charter_parties_edit", json!({ "action": "add", "kind": read["kind"], "side": read["side"], "changes": read["changes"] }));
    assert_eq!((&v["title"], &v["missing"]), (&json!("SOLBARAM STAR"), &json!(["delivery/est", "redelivery/est"])));
    let text = ask(&app, "charter_parties_write_text", json!({ "id": 1, "what": "notice", "notice": "n1", "lang": "en" }));
    assert!(text["text"].as_str().unwrap().contains("30 DAYS REDELIVERY NOTICE"));
    for args in [json!({ "what": "list" }), json!({ "what": "report", "id": 1, "lang": "ko" })] {
        if args["what"] == "report" && !crate::fonts::draws("ko", 400, "가") {
            assert!(app.tool("charter_parties_export", &args, None, false).is_err());
            continue;
        }
        let v = app.tool("charter_parties_export", &args, None, false).unwrap();
        assert!(app.env().data.join(v["files"][0].as_str().unwrap()).is_file());
    }
    assert_eq!(ask(&app, "charter_parties_settings", json!({ "set": { "hire_days": 5 } }))["hire_days"], 5);
    let said = app.tool("charter_parties_settings", &json!({ "set": { "hire_days": -1 } }), None, false).unwrap();
    assert!(said["summary"].as_str().unwrap().contains("hire_days"));
    ask(&app, "charter_parties_sample", json!({ "action": "clear" }));
    assert_eq!(ask(&app, "charter_parties_find", json!({}))["total"], 1);
}

#[test]
fn what_other_plugins_may_take() {
    let app = sampled();
    let dates = |from: &str, to: &str| app.call("charter_parties_dates", &json!({ "from": from, "to": to }));
    assert_eq!(dates("2026-12-01", "2027-12-01").unwrap()["result"], json!({ "rows": [], "more": false }));
    assert_eq!(app.call("charter_parties_terms", &json!({})).unwrap()["result"]["rows"], json!([]));
    assert!(dates("2027-01-01", "2028-01-03").is_err() && dates("2027-01-02", "2027-01-01").is_err() && dates("x", "y").is_err());

    let id = tc(&app);
    ask(&app, "charter_parties_edit_task", json!({ "action": "add", "name": "Call", "date": "2027-06-05", "contract": id }));
    ask(&app, "charter_parties_edit_notice", json!({ "action": "make", "id": id, "at": "redelivery", "text": "20" }));
    let v = dates("2027-01-10", "2028-01-10").unwrap()["result"].clone();
    let rows = v["rows"].as_array().unwrap();
    let kinds: std::collections::HashSet<&str> = rows.iter().map(|r| r["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["hire", "notice", "task"].into());
    assert_eq!((&rows[0]["name"], &rows[0]["time"], &rows[0]["base"]), (&json!("Solbaram Star · 1회차 용선료 내기"), &json!("06:00"), &json!("utc")));
    assert!(rows.windows(2).all(|w| w[0]["date"].as_str() <= w[1]["date"].as_str()));
    assert!(!v.to_string().contains("Narae") && !v.to_string().contains("12500"));
    assert_eq!(rows[0].as_object().unwrap().len(), 6);

    let v = app.call("charter_parties_terms", &json!({ "q": "solbaram" })).unwrap()["result"]["rows"][0].clone();
    assert_eq!((&v["hire"], &v["freight"], &v["party"]), (&json!({ "unit": "day", "rate": "12500" }), &Value::Null, &json!("Narae Maritime")));
    let voyage = ask(&app, "charter_parties_edit", json!({ "action": "add", "kind": "voyage", "side": "out", "changes": [
        { "at": "cargo", "value": "Wheat" }, { "at": "party", "value": "Dure" }, { "at": "qty", "value": 50000 }, { "at": "tol_pct", "value": 10 }, { "at": "ports/+", "value": { "way": "load", "port": "Pohang", "rate": 10000, "terms": "SHINC" } },
        { "at": "freight/+", "value": { "unit": "ton", "rate": "28.5" } }, { "at": "dem/load_dem", "value": 18000 }, { "at": "comms/+", "value": { "name": "B", "rate": "2.5" } }, { "at": "comms/+", "value": { "name": "C", "rate": "1.25" } } ] }))["id"].clone();
    let terms = || app.call("charter_parties_terms", &json!({ "id": voyage })).unwrap()["result"]["rows"].clone();
    assert_eq!(terms(), json!([]));
    ask(&app, "charter_parties_edit", json!({ "action": "status", "id": voyage, "status": "confirmed" }));
    let v = terms()[0].clone();
    assert_eq!((&v["min"], &v["max"], &v["freight"]["rate"], &v["commission"], &v["load_dem"]), (&json!("45000"), &json!("55000"), &json!("28.5"), &json!("3.75"), &json!("18000")));
    assert_eq!(v["ports"], json!([{ "way": "load", "port": "Pohang", "qty": null, "rate": "10000", "terms": "SHINC" }]));
    assert_eq!(v.as_object().unwrap().len(), 25);
}

fn refusals() -> std::collections::BTreeSet<String> {
    let src = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap();
    let all: String = src.flatten().filter(|f| f.path().is_file()).map(|f| std::fs::read_to_string(f.path()).unwrap()).collect();
    all.split('"').filter(|k| k.starts_with("error.") && k.len() > 6 && k[6..].bytes().all(|b| b.is_ascii_lowercase() || b == b'_')).map(String::from).collect()
}

#[test]
fn every_refusal_is_told_to_an_assistant() {
    // The app itself says these, or only the screen can meet them.
    let others = ["error.failed", "error.file_big", "error.file_empty", "error.file_kind", "error.reading"];
    let missing: Vec<String> = refusals().into_iter().filter(|k| !crate::refuse::known(k) && !others.contains(&k.as_str())).collect();
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn every_refusal_has_words() {
    let app = app();
    let missing: Vec<String> = refusals().into_iter().filter(|k| app.t(k, &[]) == *k).collect();
    assert!(missing.is_empty(), "{missing:?}");
}
