use super::*;
use crate::voyage;
use std::collections::HashMap;

const DAY: i64 = 86_400_000;

fn started() -> (std::sync::Arc<App>, i64, String) {
    let (app, option, _) = own();
    let v = call(&app, "voyages.start", json!({ "option_id": option, "no": "2701" }));
    let id = v["voyage"]["id"].as_i64().unwrap();
    (app, id, format!("voyage:{id}"))
}

fn lines(v: &Value) -> HashMap<String, f64> {
    v["voyage"]["pnl"].as_array().unwrap().iter().map(|l| (l["key"].as_str().unwrap().to_string(), n(&l["gap"]))).collect()
}

#[test]
fn the_open_voyage_of_the_sample() {
    let s = sample();
    let v = call(&s.app, "voyages.get", json!({ "id": s.voyage }));
    let k = &v["calc"];
    near(&k["days"], 24.232);
    near(&k["expenses"]["bunker"], 219690.80);
    near(&k["opex"], 403077.38);
    near(&k["op_profit"], 394422.62);
    near(&k["hire"], 274099.27);
    near(&k["profit"], 120323.35);
    near(&k["daily"], 16277.24);
    near(&k["daily_off"], 16620.19);
    let gap = lines(&v);
    near(&json!(gap["bunker"]), 3667.29);
    near(&json!(gap["charge"]), 7300.0);
    near(&json!(gap["comms"]), 60.0);
    near(&json!(gap["hire"]), 13860.0);
    near(&json!(gap["offhire"]), -5775.0);
    near(&json!(gap["profit"]), -19112.30);
    let steps = v["voyage"]["steps"].as_array().unwrap();
    let sum: f64 = steps[..steps.len() - 1].iter().map(|s| n(&s["amount"])).sum();
    near(&json!(sum), n(&steps.last().unwrap()["amount"]));
    assert_eq!((&v["voyage"]["at"], &v["voyage"]["next"]), (&json!("l3"), &json!("arrived")));
    assert_eq!(v["voyage"]["milestones"].as_array().unwrap().len(), 1);
}

#[test]
fn the_parts_of_a_difference_add_up_to_it() {
    let s = sample();
    let v = call(&s.app, "voyages.get", json!({ "id": s.voyage }));
    for l in v["voyage"]["pnl"].as_array().unwrap().iter().flat_map(|l| std::iter::once(l).chain(l["rows"].as_array().into_iter().flatten())) {
        if l["qty_gap"].is_number() && l["price_gap"].is_number() {
            near(&json!(n(&l["qty_gap"]) + n(&l["price_gap"])), n(&l["gap"]));
        }
    }
}

#[test]
fn the_finished_voyage_of_the_sample() {
    let s = sample();
    let list = call(&s.app, "voyages.list", json!({ "state": "done" }));
    near(&list["rows"][0]["gap"], -6000.0);
    let id = list["rows"][0]["id"].clone();
    let v = call(&s.app, "voyages.get", json!({ "id": id }));
    assert_eq!((&v["readonly"], &v["voyage"]["left"]), (&json!(true), &json!([])));
    assert_eq!(fails(&s.app, "doc.set", json!({ "doc": v["doc"], "sets": sets(&[("hire", json!(1))]) })), "error.done_voyage");
    assert_eq!(call(&s.app, "voyages.reopen", json!({ "id": id }))["readonly"], false);
}

#[test]
fn the_first_estimate_never_changes() {
    let (app, _, doc) = started();
    let first = get(&app, &doc)["voyage"]["first"].clone();
    put(&app, &doc, &[("hire", json!(20000)), ("cargo/c1/rate", json!(1))]);
    let option = get(&app, &doc)["voyage"]["option_id"].clone();
    put(&app, &format!("option:{option}"), &[("hire", json!(1))]);
    let v = get(&app, &doc);
    assert_eq!(v["voyage"]["first"], first);
    near(&v["voyage"]["before"]["profit"], 139435.65);
}

#[test]
fn a_recorded_amount_counts_as_the_larger_until_it_is_done() {
    let (app, _, doc) = started();
    let cost = |amount: f64, state: Value| {
        let v = put(&app, &doc, &[("legs/l2/record/charge/amount", json!(amount)), ("legs/l2/record/charge/state", state)]);
        n(&v["calc"]["legs"]["l2"]["charge"])
    };
    // The estimate has 45,000 for this port.
    assert_eq!(cost(20000.0, Value::Null), 45000.0);
    assert_eq!(cost(52300.0, Value::Null), 52300.0);
    assert_eq!(cost(20000.0, json!("done")), 20000.0);
    assert_eq!(cost(0.0, json!("none")), 0.0);
}

#[test]
fn times_and_tanks_stay_in_order() {
    let (app, _, doc) = started();
    let v = get(&app, &doc);
    let start = v["body"]["start"].as_i64().unwrap();
    let bad = |all: &[(&str, Value)]| fails(&app, "doc.set", json!({ "doc": doc, "sets": sets(all) }));
    put(&app, &doc, &[("legs/l1/record/sailed", json!(start)), ("legs/l1/record/rob_out/VLSFO", json!(600))]);
    assert_eq!(bad(&[("legs/l2/record/arrived", json!(start - DAY))]), "bad.order");
    assert_eq!(bad(&[("legs/l2/record/rob_in/VLSFO", json!(601))]), "bad.rob_sea");
    put(&app, &doc, &[("legs/l2/record/rob_in/VLSFO", json!(520))]);
    assert_eq!(bad(&[("legs/l2/record/rob_out/VLSFO", json!(521))]), "bad.rob");
}

#[test]
fn stops_at_the_same_time_share_the_hour() {
    let (app, id, doc) = started();
    let start = get(&app, &doc)["body"]["start"].as_i64().unwrap();
    let stop = |from: f64, to: f64, pct: f64| json!({ "voyage_id": id, "id": null, "values": { "where": "sea", "leg": "l2", "from": start + (from * DAY as f64) as i64, "to": start + (to * DAY as f64) as i64, "pct": pct } });
    call(&app, "offhires.save", stop(1.0, 2.0, 60.0));
    assert_eq!(fails(&app, "offhires.save", stop(1.5, 2.5, 50.0)), "bad.overlap");
    let v = call(&app, "offhires.save", stop(1.5, 2.5, 40.0));
    near(&v["calc"]["off_days"], 1.0);
    near(&json!(-lines(&v)["offhire"]), 11550.0);
    assert_eq!(fails(&app, "offhires.save", stop(3.0, 3.0, 100.0)), "bad.period");
    let v = call(&app, "offhires.delete", json!({ "id": v["added"] }));
    near(&v["calc"]["off_days"], 0.6);
}

#[test]
fn a_milestone_is_a_copy() {
    let (app, id, doc) = started();
    let v = call(&app, "milestones.add", json!({ "voyage_id": id, "name": "Loaded" }));
    let stone = v["added"].clone();
    put(&app, &doc, &[("hire", json!(13000))]);
    let copy = format!("milestone:{stone}");
    near(&get(&app, &copy)["calc"]["profit"], 139435.65);
    put(&app, &copy, &[("hire", json!(11000))]);
    near(&get(&app, &doc)["body"]["hire"], 13000.0);
    let t = call(&app, "milestones.compare", json!({ "voyage_id": id, "ids": ["first", stone, "now"] }));
    assert_eq!(t["rows"].as_array().unwrap().len(), 3);
    near(&t["rows"][0]["profit"], 139435.65);
}

#[test]
fn finishing_needs_everything() {
    let (app, id, _) = started();
    assert_eq!(fails(&app, "voyages.finish", json!({ "id": id })), "error.has_left");
    let e = app.tool("voyage_estimate_edit_voyage", &json!({ "action": "finish", "id": id }), None, false).unwrap_err().1;
    assert!(e.contains("Left to enter") && e.contains("Gwangyang"), "{e}");
}

#[test]
fn starting_twice_is_told() {
    let (app, id, doc) = started();
    let option = get(&app, &doc)["voyage"]["option_id"].clone();
    let v = call(&app, "voyages.start", json!({ "option_id": option, "no": "2701" }));
    assert_eq!(v["same"], true);
    assert_ne!(v["voyage"]["id"], id);
}

#[test]
fn a_result_that_moves_far_is_told_once() {
    assert!(voyage::moved(100000.0, 109000.0, 10000.0).is_none());
    assert!(voyage::moved(100000.0, 89000.0, 10000.0).is_some());
    assert!(voyage::moved(100000.0, 0.0, 0.0).is_none(), "0 turns it off");
    let (app, id, doc) = started();
    let v = put(&app, &doc, &[("hire", json!(13000))]);
    assert!(v["voyage"]["alert"].is_object());
    near(&v["voyage"]["alert"]["from"], 139435.65);
    assert!(call(&app, "voyages.seen", json!({ "id": id }))["voyage"]["alert"].is_null());
    assert!(put(&app, &doc, &[("hold", json!(5001))])["voyage"]["alert"].is_null());
}

#[test]
fn past_costs_leave_the_sample_out() {
    let s = sample();
    let past = |port: &str| call(&s.app, "charges.past", json!({ "port": port }))["rows"].as_array().unwrap().clone();
    assert!(past("Gwangyang").is_empty());
    call(&s.app, "estimates.copy", json!({ "id": s.estimate, "name": "Own" }));
    let rows = past("gwangyang");
    near(&rows[0]["amount"], 85000.0);
    assert_eq!(rows[0]["done"], false);
}

#[test]
fn the_sample_loads_once_and_leaves_alone_what_is_mine() {
    let s = sample();
    let again = call(&s.app, "sample.load", json!({}));
    assert_eq!((&again["estimate_id"], &again["voyage_id"]), (&s.estimate, &s.voyage));
    let count = call(&s.app, "state", json!({}));
    assert_eq!(count["sample"], json!({ "n": 5, "changed": 0 }));
    call(&s.app, "estimates.copy", json!({ "id": s.estimate, "name": "Mine" }));
    put(&s.app, &s.docs[0], &[("hire", json!(1))]);
    assert_eq!(call(&s.app, "sample.clear", json!({}))["changed"], 1);
    call(&s.app, "sample.clear", json!({ "force": true }));
    let left = call(&s.app, "state", json!({}));
    assert_eq!(left["n"], json!({ "estimates": 1, "voyages": 0, "vessels": 0, "trash": 0 }));
}

/// 12000 and 12000.0 are the same amount.
fn floats(v: &Value) -> Value {
    match v {
        Value::Number(_) => json!(n(v)),
        Value::Array(a) => a.iter().map(floats).collect(),
        Value::Object(o) => json!(o.iter().map(|(k, v)| (k.clone(), floats(v))).collect::<HashMap<_, _>>()),
        _ => v.clone(),
    }
}

fn stop(app: &App, id: i64, values: Value) -> Value {
    call(app, "offhires.save", json!({ "voyage_id": id, "id": null, "values": values }))
}

#[test]
fn another_currency_reaches_what_the_voyage_keeps() {
    let (app, id, doc) = started();
    let start = get(&app, &doc)["body"]["start"].as_i64().unwrap();
    stop(&app, id, json!({ "where": "port", "leg": "l2", "from": start + DAY, "to": start + 2 * DAY, "fuel": { "v": 1000 } }));
    call(&app, "milestones.add", json!({ "voyage_id": id, "name": "Loaded" }));
    put(&app, &doc, &[("rates/EUR", json!({ "rate": 1.25 }))]);
    let was = get(&app, &doc);
    let marks = |app: &App| call(app, "milestones.compare", json!({ "voyage_id": id, "ids": ["first", was["voyage"]["milestones"][0]["id"], "now"] }))["rows"].as_array().unwrap().iter().map(|r| r["profit"].clone()).collect::<Vec<_>>();
    let before = marks(&app);
    for how in ["convert", "keep"] {
        let k = if how == "convert" { 0.8 } else { 1.0 };
        let v = call(&app, "doc.currency", json!({ "doc": doc, "to": "EUR", "how": how }));
        near(&v["voyage"]["before"]["profit"], 139435.65 * k);
        near(&v["voyage"]["offhires"][0]["fuel"]["v"], 1000.0 * k);
        near(&v["calc"]["profit"], n(&was["calc"]["profit"]) * k);
        near(&json!(lines(&v)["profit"]), lines(&was)["profit"] * k);
        for (a, b) in marks(&app).iter().zip(&before) {
            near(a, n(b) * k);
        }
        let v = call(&app, "doc.undo", json!({ "doc": doc }));
        for part in [|v: &Value| v["body"].clone(), |v: &Value| v["voyage"]["offhires"].clone(), |v: &Value| v["voyage"]["before"].clone()] {
            assert_eq!(floats(&part(&v)), floats(&part(&was)));
        }
        assert_eq!(marks(&app), before);
        near(&call(&app, "doc.redo", json!({ "doc": doc }))["voyage"]["before"]["profit"], 139435.65 * k);
        call(&app, "doc.undo", json!({ "doc": doc }));
    }
}

#[test]
fn what_came_after_a_currency_goes_back_with_it() {
    let (app, id, doc) = started();
    let start = get(&app, &doc)["body"]["start"].as_i64().unwrap();
    put(&app, &doc, &[("rates/EUR", json!({ "rate": 1.25 }))]);
    call(&app, "doc.currency", json!({ "doc": doc, "to": "EUR", "how": "convert" }));
    stop(&app, id, json!({ "where": "port", "leg": "l2", "from": start, "to": start + DAY, "extra": { "v": 800 } }));
    let v = call(&app, "doc.undo", json!({ "doc": doc }));
    assert_eq!(v["body"]["currency"], "USD");
    near(&v["voyage"]["offhires"][0]["extra"]["v"], 1000.0);
}

#[test]
fn a_missing_arrival_takes_no_time_away() {
    let (app, _, doc) = started();
    let v = get(&app, &doc);
    let (start, sails) = (v["body"]["start"].as_i64().unwrap(), v["body"]["start"].as_i64().unwrap() + 26 * 3_600_000);
    let v = put(&app, &doc, &[("legs/l1/record/sailed", json!(start)), ("legs/l2/record/sailed", json!(sails))]);
    for l in v["calc"]["legs"].as_object().unwrap().values() {
        assert!(["sea", "stay", "idle", "work"].iter().all(|k| n(&l[*k]) >= 0.0), "{l}");
    }
    assert!(v["checks"].to_string().contains("no_arrival"), "{}", v["checks"]);
    let v = put(&app, &doc, &[("legs/l2/record/arrived", json!(start + 20 * 3_600_000))]);
    assert!(!v["checks"].to_string().contains("no_arrival"));
}

#[test]
fn an_open_stop_is_named_when_it_keeps_a_voyage_open() {
    let s = sample();
    let list = call(&s.app, "voyages.list", json!({ "state": "done" }));
    let id = list["rows"][0]["id"].as_i64().unwrap();
    let v = call(&s.app, "voyages.reopen", json!({ "id": id }));
    let from = v["body"]["start"].as_i64().unwrap();
    stop(&s.app, id, json!({ "where": "port", "leg": v["body"]["legs"][1]["id"], "from": from }));
    assert_eq!(fails(&s.app, "voyages.finish", json!({ "id": id })), "error.offhire_open");
}

#[test]
fn a_milestone_has_its_own_stops() {
    let (app, id, doc) = started();
    let start = get(&app, &doc)["body"]["start"].as_i64().unwrap();
    let mark = format!("milestone:{}", call(&app, "milestones.add", json!({ "voyage_id": id, "name": "Loaded" }))["added"]);
    let values = json!({ "where": "port", "leg": "l2", "from": start, "to": start + DAY });
    let v = call(&app, "offhires.save", json!({ "doc": mark, "id": null, "values": values }));
    near(&v["calc"]["off_days"], 1.0);
    near(&get(&app, &doc)["calc"]["off_days"], 0.0);
    let stop = v["voyage"]["offhires"][0]["id"].clone();
    let v = call(&app, "offhires.save", json!({ "doc": mark, "id": stop, "values": { "pct": 50 } }));
    near(&v["calc"]["off_days"], 0.5);
    near(&call(&app, "offhires.delete", json!({ "doc": mark, "id": stop }))["calc"]["off_days"], 0.0);
}
