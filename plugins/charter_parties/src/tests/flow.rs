use super::*;

fn terms() -> Value {
    json!({ "vessel": "MV Morning Tide", "party": "Harbour Line", "delivery": { "act": "2026-11-01 00:00" }, "redelivery": { "est": "2027-01-30 00:00" }, "cycle": "15",
        "hire": [{ "id": "h1", "rate": "12500" }], "comms": [{ "id": "c1", "name": "Address", "address": true, "rate": "5" }] })
}

#[test]
fn changes_of_two_people_are_merged_and_the_same_field_is_asked_about() {
    let app = app();
    let v = make(&app, "tc", "in", terms());
    assert_eq!((&v["no"], &v["status"]), (&json!("MORN-I0001"), &json!("delivered")));
    let other = save(&app, &v, "area", json!("Pacific"));
    assert_eq!(other["doc"]["area"], "Pacific");
    let mine = save(&app, &v, "party", json!("Quay Line"));
    assert_eq!((&mine["doc"]["area"], &mine["doc"]["party"]), (&json!("Pacific"), &json!("Quay Line")));
    let clash = save(&app, &v, "area", json!("Atlantic"));
    assert_eq!(clash["conflict"], json!([{ "at": "area", "now": "Pacific", "mine": "Atlantic" }]));
    assert_eq!(call(&app, "open", json!({ "id": v["id"] }))["doc"]["area"], "Pacific");
    // The same value twice is no conflict.
    assert_eq!(save(&app, &v, "area", json!("Pacific"))["doc"]["area"], "Pacific");
    let rate = |old: &str, new: &str| call(&app, "save", json!({ "id": v["id"], "v": 1, "set": [{ "at": "hire/h1/rate", "old": old, "value": new }] }));
    assert_eq!(rate("12500.00", "12600")["doc"]["hire"][0]["rate"], "12600");
    call(&app, "save", json!({ "id": v["id"], "set": [{ "at": "comms/c1", "value": null }] }));
    let gone = call(&app, "save", json!({ "id": v["id"], "set": [{ "at": "comms/c1/rate", "old": "5", "value": "4" }] }));
    assert_eq!((&gone["conflict"][0]["at"], &gone["conflict"][0]["now"]), (&json!("comms/c1/rate"), &Value::Null));
    call(&app, "delete", json!({ "ids": [v["id"]] }));
    assert_eq!(save(&app, &v, "area", json!("x"))["gone"], true);
}

#[test]
fn rows_of_both_are_kept_and_an_overlap_is_refused() {
    let app = app();
    let v = make(&app, "tc", "in", terms());
    let add = |row: Value| call(&app, "save", json!({ "id": v["id"], "v": v["v"], "set": [{ "at": "extras/+", "value": row }] }));
    add(json!({ "id": "na", "name": "One", "amount": "1" }));
    let both = add(json!({ "id": "na", "name": "Two", "amount": "2" }));
    assert_eq!(both["doc"]["extras"].as_array().unwrap().len(), 2);
    let own = |id: &str, from: &str, to: &str| json!({ "at": "hire/+", "value": { "id": id, "rate": "1", "from": from, "to": to } });
    let bad = call(&app, "save", json!({ "id": v["id"], "set": [
        { "at": "hire/h1/from", "value": "2026-11-01 00:00" }, { "at": "hire/h1/to", "value": "2026-12-15 00:00" }, own("n2", "2026-12-01 00:00", "2027-01-30 00:00")] }));
    assert_eq!(bad["bad"], json!([{ "at": "hire/n2/from", "key": "overlap" }]));
    let ok = call(&app, "save", json!({ "id": v["id"], "set": [{ "at": "hire/h1/to", "value": "2026-12-15 00:00" }, own("n2", "2026-12-15 00:00", "2027-01-30 00:00"), { "at": "hire/=", "value": ["n2", "h1"] }] }));
    assert_eq!((&ok["doc"]["hire"][0]["id"], &ok["doc"]["hire"][0]["own_from"]), (&json!("n2"), &json!(true)));
}

#[test]
fn the_status_follows_the_times_that_came() {
    let app = app();
    let v = call(&app, "save", json!({ "id": null, "kind": "tc", "side": "in", "set": [{ "at": "vessel", "value": "Morning Tide" }] }));
    assert_eq!(v["status"], "subjects");
    let set = |at: &str, value: Value, fix: bool| call(&app, "save", json!({ "id": v["id"], "fix": fix, "set": [{ "at": at, "value": value }] }));
    assert_eq!(set("delivery/act", json!("2026-12-01 00:00"), false)["bad"], json!([{ "at": "delivery/act", "key": "subjects" }]));
    assert_eq!(set("redelivery/act", json!("2026-12-01 00:00"), false)["bad"][0]["key"], "need_delivery");
    assert_eq!(set("delivery/act", json!("2027-02-01 00:00"), true)["bad"][0]["key"], "future");
    assert_eq!(set("delivery/act", json!("2026-12-01 00:00"), true)["status"], "delivered");
    assert_eq!(set("redelivery/act", json!("2026-11-30 00:00"), false)["bad"][0]["key"], "order");
    assert_eq!(set("redelivery/act", json!("2026-12-20 00:00"), false)["status"], "redelivered");
    assert_eq!(set("redelivery/act", Value::Null, false)["status"], "delivered");
    assert_eq!(call(&app, "status", json!({ "id": v["id"], "status": "redelivered" }))["bad"][0]["at"], "redelivery/act");
    assert_eq!(set("delivery/act", Value::Null, false)["status"], "fixed");
}

#[test]
fn what_was_agreed_is_locked_until_it_is_opened_again() {
    let app = app();
    let v = make(&app, "voyage", "out", json!({ "cargo": "Coal", "qty": "50000", "laycan": { "from": "2027-01-10", "to": "2027-01-20" } }));
    assert_eq!(v["doc"]["laycan"]["to"], "2027-01-20 23:59");
    call(&app, "status", json!({ "id": v["id"], "status": "confirmed" }));
    assert_eq!(refused(&app, "save", json!({ "id": v["id"], "set": [{ "at": "qty", "value": "1" }] })), "error.locked");
    assert_eq!(save(&app, &v, "laycan/narrow_from", json!("2027-01-12 00:00"))["doc"]["laycan"]["narrow_from"], "2027-01-12 00:00");
    assert_eq!(save(&app, &v, "note", json!("x"))["doc"]["note"], "x");
    let back = call(&app, "status", json!({ "id": v["id"], "status": "offer" }));
    assert_eq!((&back["lock"], undo(&app, &back)["status"].as_str()), (&Value::Null, Some("confirmed")));
    call(&app, "cancel", json!({ "id": v["id"], "status": "withdrawn" }));
    assert_eq!(refused(&app, "save", json!({ "id": v["id"], "set": [{ "at": "note", "value": "y" }] })), "error.cancelled");
    assert_eq!(refused(&app, "status", json!({ "id": v["id"], "status": "offer" })), "error.cancelled");
    let copied = call(&app, "copy", json!({ "id": v["id"] }));
    assert_eq!((&copied["id"], &copied["status"], &copied["doc"]["qty"]), (&Value::Null, &json!("enquiry"), &json!("50000")));
}

#[test]
fn numbers_are_never_given_twice() {
    let app = app();
    let v = make(&app, "tc", "in", terms());
    call(&app, "delete", json!({ "ids": [v["id"]] }));
    let next = make(&app, "tc", "in", terms());
    assert_eq!(next["no"], "MORN-I0002");
    assert_eq!(refused(&app, "save", json!({ "id": next["id"], "no": "morn-i0001", "set": [] })), "error.number_used");
    assert_eq!(call(&app, "save", json!({ "id": next["id"], "no": "TC 7", "set": [] }))["no"], "TC 7");
    assert_eq!(call(&app, "save", json!({ "id": next["id"], "no": "MORN-I0002", "set": [] }))["no"], "MORN-I0002");
    assert_eq!(make(&app, "tc", "out", json!({ "vessel": "M/V Io" }))["no"], "IO-O0001");
}

#[test]
fn a_handled_installment_keeps_its_amount_and_the_difference_can_be_carried() {
    let app = app();
    let v = make(&app, "tc", "in", terms());
    let id = v["id"].clone();
    for n in 1..=3 {
        let seen = v["calc"]["hires"]["rows"][n - 1]["total"].clone();
        assert_eq!(seen, "178125.00");
        call(&app, "turn.mark", json!({ "id": id, "n": n, "state": "paid", "seen": seen }));
    }
    let v = save(&app, &v, "hire/0/rate", Value::Null);
    assert!(v["conflict"].is_array() || v["bad"].is_array());
    let v = call(&app, "save", json!({ "id": id, "set": [{ "at": "hire/h1/rate", "value": "12600" }] }));
    let t = &v["calc"]["hires"]["rows"];
    assert_eq!((&t[0]["total"], &t[0]["drift"], &t[3]["total"]), (&json!("178125.00"), &json!("1425.00"), &json!("179550.00")));
    let carried = call(&app, "turn.carry", json!({ "id": id }));
    let t = &carried["calc"]["hires"]["rows"];
    assert_eq!((&t[3]["total"], &t[3]["cut"], &t[0]["drift"]), (&json!("183825.00"), &json!("4275.00"), &Value::Null));
    assert_eq!(refused(&app, "turn.carry", json!({ "id": id })), "error.no_drift");
    assert_eq!(refused(&app, "turn.mark", json!({ "id": id, "n": 1, "state": null })), "error.carried_first");
    let back = undo(&app, &carried);
    assert_eq!(back["calc"]["hires"]["rows"][0]["drift"], "1425.00");
    assert_eq!(undo(&app, &back)["calc"]["hires"]["rows"][3]["total"], "183825.00");
}

#[test]
fn an_amount_that_moved_is_not_marked() {
    let app = app();
    let v = make(&app, "tc", "in", terms());
    let id = &v["id"];
    let cut = call(&app, "turn.cut", json!({ "id": id, "n": 1, "kind": "offhire", "amount": "1000", "why": "Engine" }));
    assert_eq!(cut["calc"]["hires"]["rows"][0]["total"], "177125.00");
    let m = call(&app, "turn.mark", json!({ "id": id, "n": 1, "state": "paid", "seen": "178125.00" }));
    assert_eq!((&m["changed"], &m["view"]["calc"]["hires"]["rows"][0]["marked"]), (&json!("177125.00"), &Value::Null));
    let m = call(&app, "turn.mark", json!({ "id": id, "n": 1, "state": "done", "seen": "177125" }));
    assert_eq!(m["calc"]["hires"]["rows"][0]["state"], "done");
    let p = call(&app, "turn.mark", json!({ "id": id, "n": 1, "state": "paid", "seen": "177125.00" }));
    assert_eq!(undo(&app, &p)["calc"]["hires"]["rows"][0]["state"], "done");
    assert_eq!(undo(&app, &m)["calc"]["hires"]["rows"][0]["marked"], Value::Null);
    let moved = call(&app, "turn.cut", json!({ "id": id, "cut": 1, "n": 2 }));
    assert_eq!((&moved["calc"]["hires"]["rows"][0]["cut"], &moved["calc"]["hires"]["rows"][1]["cut"]), (&Value::Null, &json!("-1000.00")));
    assert_eq!(undo(&app, &moved)["calc"]["hires"]["rows"][1]["cut"], Value::Null);
    let gone = call(&app, "turn.uncut", json!({ "id": id, "cut": 1 }));
    assert_eq!(undo(&app, &gone)["calc"]["hires"]["rows"][0]["cut"], "-1000.00");
    assert_eq!(refused(&app, "turn.cut", json!({ "id": id, "n": 1, "amount": "5" })), "error.why");
    assert_eq!(refused(&app, "turn.cut", json!({ "id": id, "n": 99, "amount": "5", "why": "x" })), "error.turn_gone");
}

#[test]
fn a_record_whose_installment_is_gone_stays_until_it_is_removed() {
    let app = app();
    let v = make(&app, "tc", "in", terms());
    let id = &v["id"];
    call(&app, "turn.mark", json!({ "id": id, "n": 6, "state": "done", "seen": v["calc"]["hires"]["rows"][5]["total"] }));
    assert_eq!(refused(&app, "turn.forget", json!({ "id": id, "n": 6 })), "error.turn_there");
    let short = call(&app, "save", json!({ "id": id, "set": [{ "at": "redelivery/est", "value": "2026-12-01 00:00" }] }));
    assert_eq!((&short["gone"][0]["n"], short["gone"].as_array().unwrap().len()), (&json!(6), 1));
    let clean = call(&app, "turn.forget", json!({ "id": id, "n": 6 }));
    assert_eq!(clean["gone"], json!([]));
    assert_eq!(undo(&app, &clean)["gone"][0]["n"], 6);
}

#[test]
fn an_option_that_is_exercised_and_taken_back() {
    let app = sampled();
    let look = call(&app, "option.look", json!({ "id": 1, "ext": "e1" }));
    assert_eq!((&look["can"], &look["first"], &look["last"]), (&json!(true), &json!("2027-11-03 06:00"), &json!("2027-12-03 06:00")));
    assert_eq!(look["cuts"], json!([{ "id": "h1", "from": "2026-11-18 06:00", "to": "2027-07-03 06:00", "new_to": "2027-06-18 06:00" }]));
    assert_eq!(look["adds"], json!({ "from": "2027-06-18 06:00", "to": "2027-12-03 06:00", "rate": "13000", "unit": "day" }));
    let before = call(&app, "open", json!({ "id": 1 }));
    let used = call(&app, "option.set", json!({ "id": 1, "ext": "e1", "state": "used", "told": "2026-12-30" }));
    assert_eq!((&used["calc"]["first"], &used["calc"]["last"], &used["doc"]["period"]["basis"]), (&json!("2027-11-03 06:00"), &json!("2027-12-03 06:00"), &json!("option")));
    assert_eq!((used["doc"]["hire"].as_array().unwrap().len(), &used["doc"]["extensions"][0]["told"]), (2, &json!("2026-12-30")));
    let back = undo(&app, &used);
    assert_eq!((&back["doc"], &back["calc"]), (&before["doc"], &before["calc"]));
    assert_eq!(call(&app, "options", json!({ "state": "open" }))["rows"][0]["left"], 5);
    let no = call(&app, "option.set", json!({ "id": 1, "ext": "e1", "state": "declined" }));
    assert_eq!((&no["doc"]["extensions"][0]["state"], &no["doc"]["extensions"][0]["told"]), (&json!("declined"), &json!("2026-12-31")));
    assert_eq!(undo(&app, &no)["doc"]["extensions"][0]["told"], Value::Null);
}

#[test]
fn an_option_with_a_paid_installment_cannot_be_taken_back() {
    let app = app();
    let v = make(&app, "tc", "in", json!({ "vessel": "Tide", "delivery": { "act": "2026-10-01 00:00" }, "period": { "min": "1", "max": "1" }, "hire": [{ "id": "h1", "rate": "100" }], "cycle": "month",
        "extensions": [{ "id": "e1", "n": "3", "unit": "month", "rate": null }, { "id": "e2", "n": "3", "unit": "month", "rate": "5" }] }));
    let id = &v["id"];
    assert_eq!(refused(&app, "option.set", json!({ "id": id, "ext": "e2", "state": "used" })), "error.option_order");
    let used = call(&app, "option.set", json!({ "id": id, "ext": "e1", "state": "used" }));
    let open = &used["calc"]["hires"]["rows"][1];
    assert_eq!((&open["total"], &open["warn"][0]["key"]), (&Value::Null, &json!("rate_open")));
    let ext = used["doc"]["hire"][1]["id"].as_str().unwrap().to_string();
    let v = call(&app, "save", json!({ "id": id, "set": [{ "at": format!("hire/{ext}/rate"), "value": "200" }] }));
    call(&app, "turn.mark", json!({ "id": id, "n": 2, "state": "done", "seen": v["calc"]["hires"]["rows"][1]["total"] }));
    assert_eq!(refused(&app, "option.set", json!({ "id": id, "ext": "e1", "state": "open" })), "error.option_paid");
}

#[test]
fn notices_are_made_sent_and_kept() {
    let app = app();
    let v = make(&app, "tc", "in", terms());
    let id = &v["id"];
    let made = call(&app, "notice.make", json!({ "id": id, "at": "redelivery", "text": "20/10/5" }));
    let n = made["doc"]["notices"].as_array().unwrap();
    assert_eq!((n.len(), &n[0]["send"]), (3, &json!(true)));
    assert_eq!(call(&app, "notice.make", json!({ "id": id, "at": "redelivery", "text": "20" }))["bad"][0]["key"], "same_days");
    assert_eq!(refused(&app, "notice.make", json!({ "id": id, "at": "redelivery", "text": "20/a" })), "error.notice_text");
    let first = n[0]["id"].clone();
    let sent = call(&app, "notice.sent", json!({ "id": id, "notice": first, "on": true }));
    assert_eq!(sent["doc"]["notices"][0]["sent"], "2026-12-31");
    let moved = call(&app, "save", json!({ "id": id, "set": [{ "at": "redelivery/est", "value": "2027-02-10 00:00" }] }));
    let day = |v: &Value, k: &str| v["calc"]["notices"][k]["date"].as_str().unwrap().to_string();
    let second = n[1]["id"].as_str().unwrap();
    assert_eq!((day(&moved, first.as_str().unwrap()), day(&moved, second)), ("2027-01-10".into(), "2027-01-31".into()));
    let off = call(&app, "save", json!({ "id": id, "set": [{ "at": "follow/redelivery", "value": "off" }] }));
    let later = call(&app, "save", json!({ "id": id, "set": [{ "at": "redelivery/est", "value": "2027-03-10 00:00" }] }));
    assert_eq!((day(&off, second), day(&later, second)), ("2027-01-31".into(), "2027-01-31".into()));
    let gone = undo(&app, &made);
    assert_eq!(gone["doc"]["notices"], json!([]));
}

#[test]
fn liftings_are_made_once_from_what_the_person_saw() {
    let app = app();
    let coa = make(&app, "coa", "out", json!({ "party": "Kiln Power", "cargo": "Coal", "qty": "100000", "start": "2027-01-01", "end": "2028-01-01", "firm": "5", "optional": "2",
        "ports": [{ "way": "load", "port": "Newcastle", "rate": "10000", "terms": "SHINC" }, { "way": "dis", "port": "Pohang" }], "freight": [{ "id": "r1", "rate": "20" }],
        "noms": [{ "id": "m1", "name": "Nominate", "due": -45, "start": -50 }] }));
    let id = &coa["id"];
    let p = call(&app, "plan", json!({ "id": id, "what": "liftings" }));
    let rows = p["rows"].as_array().unwrap();
    assert_eq!((rows.len(), &rows[1]["from"], &rows[6]["qty"], &rows[5]["firm"], &p["diff"]), (7, &json!("2027-02-22 03:25"), &json!("14285.716"), &json!(false), &Value::Null));
    let go = json!({ "id": id, "v": p["v"], "once": "a1", "what": "liftings", "rows": rows });
    let made = call(&app, "plan.make", go.clone());
    assert_eq!((&made["n"], made["view"]["liftings"]["rows"].as_array().unwrap().len()), (&json!(7), 7));
    assert_eq!(call(&app, "plan.make", go)["ids"], made["ids"]);
    assert_eq!(call(&app, "plan.make", json!({ "id": id, "v": p["v"], "once": "a2", "what": "liftings", "rows": rows }))["stale"], true);
    let l = call(&app, "open", json!({ "id": made["ids"][1] }));
    assert_eq!((&l["no"], &l["doc"]["ports"][0]["rate"], &l["tasks"][0]["date"], &l["calc"]["coa_freight"][0]["rate"]), (&json!("COA-O0001-02"), &json!("10000"), &json!("2027-01-08"), &json!("20")));
    let more = call(&app, "save", json!({ "id": id, "noms_too": true, "set": [{ "at": "noms/+", "value": { "id": "m2", "name": "Agents", "due": -10, "start": -12 } }] }));
    assert!(more["bad"].is_null());
    assert_eq!(call(&app, "open", json!({ "id": made["ids"][1] }))["tasks"].as_array().unwrap().len(), 2);
    let own = call(&app, "save", json!({ "id": l["id"], "set": [{ "at": "use_coa", "value": false }] }));
    assert_eq!(own["doc"]["freight"][0]["rate"], "20");
    call(&app, "status", json!({ "id": id, "status": "confirmed", "liftings": true }));
    assert_eq!(call(&app, "open", json!({ "id": id }))["calc"]["fixed"], "100000");
    let about = call(&app, "delete.about", json!({ "ids": [id] }));
    assert_eq!(about["liftings"], 7);
    assert_eq!(call(&app, "delete", json!({ "ids": [id], "liftings": "keep" }))["n"], 1);
    let left = call(&app, "open", json!({ "id": made["ids"][2] }));
    assert_eq!((&left["coa"], &left["doc"]["freight"][0]["rate"]), (&Value::Null, &json!("20")));
}

#[test]
fn tasks_follow_their_base_and_come_back() {
    let app = app();
    let v = make(&app, "voyage", "out", json!({ "cargo": "Coal", "laycan": { "from": "2027-03-20", "to": "2027-03-30" } }));
    let t = call(&app, "task.save", json!({ "contract": v["id"], "name": "Agents", "base": "laycan", "days": -45, "start_days": -50 }));
    assert_eq!((&t["task"]["date"], &t["task"]["start"]), (&json!("2027-02-03"), &json!("2027-01-29")));
    let id = &t["task"]["id"];
    let done = call(&app, "task.state", json!({ "task": id, "state": "done" }));
    save(&app, &v, "laycan/from", json!("2027-03-25 00:00"));
    let read = || call(&app, "open", json!({ "id": v["id"] }))["tasks"][0]["date"].clone();
    assert_eq!(read(), "2027-02-03");
    undo(&app, &done);
    assert_eq!(read(), "2027-02-08");
    let gone = call(&app, "task.delete", json!({ "task": id }));
    assert_eq!(undo(&app, &gone)["task"]["name"], "Agents");
    let waits = make(&app, "voyage", "out", json!({ "cargo": "Coal" }));
    assert_eq!(call(&app, "task.save", json!({ "contract": waits["id"], "name": "x", "base": "laycan", "days": -1 }))["task"]["waits"], true);
    assert_eq!(call(&app, "task.save", json!({ "name": "x", "date": "2027-01-01", "start": "2027-01-02" }))["bad"][0]["key"], "start_late");
}

#[test]
fn many_are_changed_at_once_and_the_locked_ones_are_told() {
    let app = sampled();
    let a = make(&app, "voyage", "out", json!({ "cargo": "Coal" }));
    let b = call(&app, "bulk", json!({ "ids": [a["id"], 3, 999], "set": { "coordinator": "Rowan", "status": "offer" } }));
    assert_eq!((&b["n"], b["skipped"].as_array().unwrap().len()), (&json!(1), 2));
    let open = || call(&app, "open", json!({ "id": a["id"] }));
    assert_eq!((&open()["doc"]["coordinator"], &open()["status"]), (&json!("Rowan"), &json!("offer")));
    undo(&app, &b);
    assert_eq!((&open()["doc"]["coordinator"], &open()["status"]), (&json!(""), &json!("enquiry")));
}

#[test]
fn templates_have_no_dates() {
    let app = sampled();
    let t = call(&app, "template.save", json!({ "id": 1, "name": "Short period" }));
    let v = call(&app, "new", json!({ "kind": "tc", "side": "in", "template": t["id"] }));
    let d = &v["doc"];
    assert_eq!((&d["delivery"]["act"], &d["cp_date"], &d["extensions"][0]["deadline"], &d["hire"][0]["rate"], &d["vessel"]), (&Value::Null, &Value::Null, &Value::Null, &json!("12500"), &json!("하루 브리즈")));
    assert_eq!(call(&app, "templates", json!({ "kind": "tc" }))["rows"].as_array().unwrap().len(), 1);
    assert_eq!(call(&app, "due", json!({}))["counts"]["all"], 34);
    let named = call(&app, "template.save", json!({ "template": t["id"], "name": "Other" }));
    assert_eq!(undo(&app, &named)["name"], "Short period");
    let edited = call(&app, "save", json!({ "id": t["id"], "set": [{ "at": "vessel", "value": "" }] }));
    assert_eq!((&edited["doc"]["vessel"], &edited["template"]), (&json!(""), &json!("Short period")));
    call(&app, "template.delete", json!({ "template": t["id"] }));
    assert_eq!(refused(&app, "template.delete", json!({ "template": 1 })), "error.template_gone");
}

#[test]
fn a_laycan_that_was_seen_comes_back_when_it_moves() {
    let app = sampled();
    let n = || call(&app, "due", json!({ "kind": "laycan" }))["rows"].as_array().unwrap().len();
    let ok = call(&app, "laycan.ok", json!({ "id": 3, "on": true }));
    assert_eq!(n(), 7);
    save(&app, &ok, "laycan/narrow_to", json!("2027-01-15 23:59"));
    assert_eq!(n(), 8);
}

#[test]
fn files_are_copied_renamed_and_removed() {
    let app = sampled();
    let sent = call(&app, "file.put", json!({ "name": "../../a b.pdf", "data": "YnVs", "last": false }));
    let sent = call(&app, "file.put", json!({ "token": sent["token"], "name": "x", "data": "a3M=", "last": true }));
    assert_eq!(sent["size"], 5);
    let v = call(&app, "file.add", json!({ "id": 1, "token": sent["token"] }));
    let f = &v["files"][0];
    assert_eq!((&f["name"], &f["size"], &f["kind"]), (&json!("a b.pdf"), &json!(5), &json!("pdf")));
    let out = call(&app, "file.out", json!({ "file": f["id"] }));
    assert_eq!(std::fs::read(app.env().data.join(out["file"].as_str().unwrap())).unwrap(), b"bulks");
    assert_eq!(call(&app, "file.rename", json!({ "file": f["id"], "name": "b/c.pdf" }))["files"][0]["name"], "b c.pdf");
    let kept = || std::fs::read_dir(app.env().data.join("files")).unwrap().count();
    assert_eq!(kept(), 1);
    call(&app, "file.delete", json!({ "file": f["id"] }));
    assert_eq!(kept(), 0);
    assert_eq!(refused(&app, "file.add", json!({ "id": 1, "url": "file:///etc/passwd", "name": "x" })), "error.address");
    assert_eq!(refused(&app, "file.add", json!({ "id": 1, "token": "../test" })), "error.file_gone");
    assert_eq!(call(&app, "file.add", json!({ "id": 1, "url": "https://example.com/a", "name": "Class" }))["files"][0]["kind"], "link");
}

#[test]
fn the_other_side_of_the_same_terms() {
    let app = sampled();
    let c = call(&app, "copy", json!({ "id": 1, "side": "other" }));
    assert_eq!((&c["side"], &c["doc"]["party"], &c["doc"]["notices"][0]["send"], &c["doc"]["delivery"]["act"]), (&json!("out"), &json!(""), &json!(false), &Value::Null));
    assert_eq!(c["doc"]["comms"].as_array().unwrap().len(), 1);
}

#[test]
fn settings_that_do_not_fit_are_told() {
    let app = app();
    let s = call(&app, "settings.save", json!({ "set": { "hire_days": 5, "cycle": "month", "currency": "krw", "clock": "sun", "x": 1 } }));
    assert_eq!((&s["settings"]["hire_days"], &s["settings"]["currency"], &s["refused"]), (&json!(5), &json!("KRW"), &json!(["clock", "x"])));
    let v = call(&app, "new", json!({ "kind": "tc", "side": "in" }));
    assert_eq!((&v["doc"]["currency"], &v["doc"]["cycle"]), (&json!("KRW"), &json!("month")));
}

#[test]
fn an_exercised_extension_stays_with_its_hire() {
    let app = app();
    let v = make(&app, "tc", "in", json!({ "vessel": "A", "delivery": { "est": "2027-01-20 00:00" }, "period": { "min": "5", "max": "7", "min_unit": "month", "max_unit": "month" }, "cycle": "15",
        "hire": [{ "id": "h1", "rate": "12000", "unit": "day" }], "extensions": [{ "id": "e1", "n": "5", "unit": "month", "rate": "13000", "rate_unit": "day" }] }));
    let used = call(&app, "option.set", json!({ "id": v["id"], "ext": "e1", "state": "used" }));
    let row = used["doc"]["extensions"][0].clone();
    let (mut other, mut noted) = (row.clone(), row.clone());
    other["rate"] = json!("15000");
    noted["note"] = json!("told by mail");
    for (at, value) in [("extensions/e1", Value::Null), ("extensions/e1", other), ("extensions/e1/rate", json!("15000")), ("extensions/e1/n", json!("6")), ("extensions/e1/end", json!("2028-01-01 00:00"))] {
        assert_eq!(refused(&app, "save", json!({ "id": v["id"], "set": [{ "at": at, "value": value }] })), "error.option_kept", "{at}");
    }
    let kept = call(&app, "save", json!({ "id": v["id"], "set": [{ "at": "extensions/e1", "value": noted }] }));
    assert_eq!((&kept["doc"]["extensions"][0]["note"], &kept["calc"]["hires"]["rows"]), (&json!("told by mail"), &used["calc"]["hires"]["rows"]));
    call(&app, "option.set", json!({ "id": v["id"], "ext": "e1", "state": "open" }));
    let gone = call(&app, "save", json!({ "id": v["id"], "set": [{ "at": "extensions/e1", "value": null }] }));
    assert_eq!((gone["doc"]["extensions"].as_array().unwrap().len(), gone["doc"]["hire"].as_array().unwrap().len()), (0, 1));
}

#[test]
fn a_narrowed_laycan_outside_the_first_is_stored_and_told() {
    let app = app();
    for (kind, name) in [("tc", "vessel"), ("voyage", "cargo")] {
        let v = make(&app, kind, "in", json!({ name: "A", "laycan": { "from": "2027-03-01 00:00", "to": "2027-03-10 23:59" } }));
        assert_eq!(v["calc"]["narrow_out"], false);
        let out = save(&app, &v, "laycan/narrow_from", json!("2027-02-01 00:00"));
        assert_eq!((&out["doc"]["laycan"]["narrow_from"], &out["calc"]["narrow_out"]), (&json!("2027-02-01 00:00"), &json!(true)));
        assert_eq!(save(&app, &out, "laycan/narrow_from", json!("2027-03-02 00:00"))["calc"]["narrow_out"], false);
    }
}
