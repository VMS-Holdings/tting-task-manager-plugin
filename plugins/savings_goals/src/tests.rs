use crate::app::App;
use crate::cal::Month;
use crate::goals::{Calc, Reach};
use crate::mcp::Server;
use crate::rpc::lock;
use crate::{find_app_env, tools};
use serde_json::{Value, json};
use std::sync::Arc;

const TODAY: &str = "2026-12-29";
const EDIT: &str = "savings_goals_edit";

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).expect_err(method).1
}

fn state(app: &App) -> Value {
    call(app, "state", json!({}))
}

fn sample() -> Arc<App> {
    let app = App::test("ko", TODAY);
    call(&app, "sample.load", json!({}));
    app
}

fn goal(app: &App, name: &str) -> Value {
    let s = state(app);
    s["goals"].as_array().unwrap().iter().find(|g| g["name"] == name).unwrap_or_else(|| panic!("{name}")).clone()
}

fn id(app: &App, name: &str) -> i64 {
    goal(app, name)["id"].as_i64().unwrap()
}

fn add(app: &App, name: &str, target: i64, due: Value, start: i64) -> i64 {
    call(app, "goals.add", json!({ "items": [{ "name": name, "target": target, "due": due, "start": start }] }))["ids"][0].as_i64().unwrap()
}

fn m(s: &str) -> Month {
    Month::read(s).unwrap()
}

fn calc(target: i64, due: Option<&str>, monthly: Option<i64>, held: i64, put: i64) -> Calc {
    Calc { now: m("2026-12"), target, due: due.map(m), monthly, held, put, paused: false }
}

/// Months and amounts after a new plan, by name.
fn planned(plan: &Value, name: &str) -> (Value, i64) {
    let r = plan["rows"].as_array().unwrap().iter().find(|r| r["name"] == name).unwrap();
    (if r["due"].is_null() { r["monthly"][1].clone() } else { r["due"][1].clone() }, r["need"][1].as_i64().unwrap())
}

fn order(app: &App, shift: Value) -> Value {
    let shift: Vec<Value> = shift.as_array().unwrap().iter().map(|s| json!({ "id": id(app, s[0].as_str().unwrap()), "reason": "", "month": s[1], "by": s[2] })).collect();
    json!({ "keep": [], "shift": shift, "summary": "" })
}

fn replan(app: &App, capacity: i64, shift: Value) -> Value {
    call(app, "replan.calc", json!({ "capacity": capacity, "order": order(app, shift), "hand": [] }))
}

#[test]
fn works_out_what_a_month_needs() {
    assert_eq!(calc(3_000_000, Some("2027-06"), None, 600_000, 0).need(), 342_858);
    assert_eq!(calc(1_000_000, Some("2027-08"), None, 0, 0).need(), 111_112);
    let put = calc(3_000_000, Some("2027-06"), None, 800_000, 200_000);
    assert_eq!((put.need(), put.more()), (342_858, 142_858));
    assert_eq!(calc(3_000_000, Some("2027-06"), None, 500_000, 0).need(), 357_143);
    assert_eq!(calc(1_000_000, Some("2026-12"), None, 500_000, -1_500_000).more(), 500_000);
    let late = calc(1_000_000, Some("2026-11"), None, 400_000, 0);
    assert_eq!((late.need(), late.more(), late.state()), (0, 0, "late"));
    assert_eq!(calc(1_000_000, Some("2026-12"), None, 400_000, 0).need(), 600_000);
    assert_eq!(calc(1_000_000, Some("2026-11"), None, 1_000_000, 0).state(), "done");
    assert_eq!((calc(100, None, Some(100_000), 0, 0).need(), calc(100, None, None, 0, 0).need()), (100, 0));
    assert_eq!((calc(300_000, None, None, 299_999, 0).percent(), calc(300_000, None, None, 350_000, 0).percent()), (99, 100));
    let slow = |monthly| calc(5_000_000, None, monthly, 1_500_000, 0).reach();
    assert_eq!((slow(Some(100_000)), slow(Some(50_000)), slow(Some(1)), slow(None)), (Some(Reach::At(m("2029-10"))), Some(Reach::At(m("2032-09"))), Some(Reach::Far), None));
    assert_eq!(calc(3_000_000, Some("2027-06"), None, 900_000, 0).after_pause(), Some(350_000));
    assert_eq!(calc(3_000_000, Some("2026-12"), None, 900_000, 0).after_pause(), None);
}

#[test]
fn counts_money_beyond_the_share_of_this_month() {
    let need = |k: Calc| (k.need(), k.more());
    assert_eq!(need(calc(300_000, Some("2027-05"), None, 300_000, 300_000)), (0, 0));
    assert_eq!(need(calc(100_000, None, Some(50_000), 100_000, 50_000)), (0, 0));
    assert_eq!(need(calc(5_000_000, Some("2027-08"), None, 4_440_000, 1_500_000)), (70_000, 0));
    // Up to the share nothing changes, and one more takes the rest over the months after this one.
    assert_eq!(need(calc(300_000, Some("2027-05"), None, 49_999, 49_999)), (50_000, 1));
    assert_eq!(need(calc(300_000, Some("2027-05"), None, 50_000, 50_000)), (50_000, 0));
    assert_eq!(need(calc(300_000, Some("2027-05"), None, 100_000, 100_000)), (40_000, 0));
    let slow = calc(1_000_000, None, Some(100_000), 940_000, 300_000);
    assert_eq!((need(slow), slow.reach()), ((60_000, 0), Some(Reach::At(m("2027-01")))));
    assert_eq!(calc(1_000_000, None, Some(100_000), 100_000, 100_000).reach(), Some(Reach::At(m("2027-09"))));
    assert_eq!(calc(1_000_000, None, Some(100_000), 500_000, 500_000).reach(), Some(Reach::At(m("2027-05"))));
}

#[test]
fn asks_for_no_new_months_when_enough_went_in_already() {
    let app = App::test("ko", TODAY);
    let trip = add(&app, "여행", 5_000_000, json!("2027-08"), 3_500_000);
    let (bill, desk) = (add(&app, "보험", 300_000, json!("2027-05"), 0), add(&app, "책상", 600_000, json!("2027-11"), 0));
    call(&app, "split.save", json!({ "token": call(&app, "split.plan", json!({}))["token"], "fresh": 1_600_000,
        "rows": [{ "id": trip, "amount": 1_500_000 }, { "id": bill, "amount": 50_000 }, { "id": desk, "amount": 50_000 }] }));
    assert_eq!(state(&app)["needed"], 100_000);
    assert_eq!(call(&app, "spend.preview", json!({ "id": trip, "amount": 560_000 }))["need"], 70_000);
    call(&app, "money.spend", json!({ "id": trip, "amount": 560_000, "then": "stay" }));
    call(&app, "capacity.set", json!({ "amount": 200_000 }));
    let s = state(&app);
    assert_eq!((&s["needed"], &s["short"], &goal(&app, "여행")["need"]), (&json!(170_000), &json!(-30_000), &json!(70_000)));
    assert_eq!(call(&app, "goal.preview", json!({ "id": trip, "target": 5_000_000, "due": "2027-08", "monthly": null, "start": 3_500_000 }))["need"], 70_000);
    assert_eq!(call(&app, "move.preview", json!({ "from": trip, "to": bill, "amount": 80_000 }))["from"]["need"], json!([70_000, 80_000]));
    assert_eq!(call(&app, "read.sum", json!({ "items": [] }))["before"], 170_000);
    let p = replan(&app, 200_000, json!([["여행"], ["책상"]]));
    assert_eq!((&p["result"], &p["before"], &p["changed"]), (&json!("nothing"), &json!(170_000), &json!(0)));
    let all = tools::call(&app, "savings_goals_overview", &json!({}), None, false).unwrap();
    assert_eq!((&all["result"]["needed_monthly"], &all["result"]["short"]), (&json!(170_000), &json!(0)));
    assert!(all["result"]["goals"].as_array().unwrap().iter().any(|g| g["id"] == trip && g["monthly_need"] == 70_000 && g["more_this_month"] == 0));
}

#[test]
fn loads_the_sample_as_it_is_written_down() {
    let app = sample();
    let s = state(&app);
    assert_eq!((&s["pool"], &s["saved"], &s["needed"], &s["short"], &s["capacity"]), (&json!(900_000), &json!(8_380_000), &json!(1_053_890), &json!(153_890), &json!(900_000)));
    for (name, held, need, percent) in [("가족 여행", 900_000, 300_000, 30), ("새 노트북", 800_000, 200_000, 44), ("부모님 생신 선물", 100_000, 66_667, 33), ("이사 보증금", 4_800_000, 325_000, 48), ("자동차 보험료", 280_000, 62_223, 33), ("비상금", 1_500_000, 100_000, 30)] {
        let g = goal(&app, name);
        assert_eq!((&g["held"], &g["need"], &g["percent"], &g["put"]), (&json!(held), &json!(need), &json!(percent), &json!(0)), "{name}");
    }
    assert_eq!(s["records"], 3);
    assert_eq!(fails(&app, "sample.load", json!({})), "error.sample_there");
    let en = App::test("en", TODAY);
    call(&en, "sample.load", json!({}));
    assert_eq!((&state(&en)["currency"], &state(&en)["pool"]), (&json!("USD"), &json!(90_000)));
}

#[test]
fn splits_the_soonest_first() {
    let app = sample();
    let plan = call(&app, "split.plan", json!({ "fresh": 0 }));
    let rows: Vec<(i64, i64)> = plan["rows"].as_array().unwrap().iter().map(|r| (r["amount"].as_i64().unwrap(), r["missing"].as_i64().unwrap())).collect();
    assert_eq!(rows, [(66_667, 0), (200_000, 0), (300_000, 0), (62_223, 0), (271_110, 53_890), (0, 100_000)]);
    assert_eq!((&plan["rest"], &plan["count"]), (&json!(0), &json!(5)));
    let hand = call(&app, "split.plan", json!({ "fresh": 100_000, "hand": [{ "id": id(&app, "비상금"), "amount": 1_200_000 }] }));
    assert_eq!((&hand["over"], &hand["sum"]), (&json!(200_000), &json!(1_200_000)));
    let saved = call(&app, "split.save", json!({ "token": plan["token"], "fresh": 0, "rows": plan["rows"] }));
    assert_eq!((&saved["count"], &state(&app)["pool"], &state(&app)["needed"]), (&json!(5), &json!(0), &json!(1_053_890)));
    assert_eq!(goal(&app, "이사 보증금")["more"], 53_890);
    assert_eq!(call(&app, "split.save", json!({ "token": plan["token"], "fresh": 0, "rows": [] }))["stale"], true);
    call(&app, "undo", json!({ "token": saved["undo"] }));
    assert_eq!((&state(&app)["pool"], &goal(&app, "가족 여행")["held"]), (&json!(900_000), &json!(900_000)));
    assert_eq!(fails(&app, "undo", json!({ "token": saved["undo"] })), "error.undo_late");
}

#[test]
fn moves_months_until_the_plan_fits() {
    let app = sample();
    let p = replan(&app, 900_000, json!([["새 노트북"], ["비상금"], ["이사 보증금"]]));
    assert_eq!((&p["before"], &p["after"], &p["result"], &p["changed"]), (&json!(1_053_890), &json!(894_800), &json!("fits"), &json!(2)));
    assert_eq!((planned(&p, "새 노트북"), planned(&p, "비상금")), ((json!("2027-10"), 90_910), (json!(50_000), 50_000)));
    let p = replan(&app, 900_000, json!([["새 노트북", "2027-07", true], ["비상금"], ["이사 보증금"]]));
    assert_eq!(p["after"], 892_779);
    assert_eq!((planned(&p, "새 노트북"), planned(&p, "이사 보증금")), ((json!("2027-07"), 125_000), (json!("2028-05"), 288_889)));
    let p = replan(&app, 900_000, json!([["가족 여행", "2027-08", false], ["새 노트북"], ["비상금"], ["이사 보증금"]]));
    assert_eq!((&p["after"], planned(&p, "가족 여행").1, planned(&p, "새 노트북")), (&json!(898_336), 233_334, (json!("2027-08"), 111_112)));
    let p = replan(&app, 900_000, json!([["새 노트북"], ["가족 여행"], ["비상금"], ["이사 보증금"]]));
    assert_eq!((&p["after"], planned(&p, "새 노트북").0, planned(&p, "가족 여행").0), (&json!(878_134), json!("2027-10"), json!("2027-08")));
    let p = replan(&app, 300_000, json!([["새 노트북"], ["비상금"], ["이사 보증금"]]));
    assert_eq!((&p["after"], &p["short"], &p["result"]), (&json!(673_429), &json!(373_429), &json!("short")));
    assert_eq!((planned(&p, "새 노트북").0, planned(&p, "이사 보증금").0, planned(&p, "비상금")), (json!("2028-04"), json!("2029-03"), (Value::Null, 0)));
    let p = replan(&app, 900_000, json!([]));
    assert_eq!((&p["result"], &p["short"], &p["changed"]), (&json!("all_kept"), &json!(153_890), &json!(0)));
    assert_eq!(replan(&app, 2_000_000, json!([["새 노트북"]]))["result"], "nothing");
}

#[test]
fn counts_an_overdue_goal_from_this_month() {
    let app = App::test("ko", "2026-10-05");
    let late = add(&app, "카메라", 1_000_000, json!("2026-10"), 400_000);
    add(&app, "보험료", 1_200_000, json!("2027-05"), 0);
    app.set_today(TODAY);
    assert_eq!((&state(&app)["late"], &state(&app)["needed"]), (&json!(1), &json!(200_000)));
    let p = replan(&app, 300_000, json!([["카메라"]]));
    assert_eq!((planned(&p, "카메라"), &p["after"], &p["late"]), ((json!("2027-05"), 100_000), &json!(300_000), &json!(true)));
    // The month that has passed may stay while something else is changed.
    call(&app, "goal.save", json!({ "id": late, "fields": { "memo": "중고도 괜찮음" }, "seen": { "memo": "" } }));
    let hand = json!([{ "id": late, "due": "2026-10", "monthly": null }]);
    assert_eq!(call(&app, "replan.calc", json!({ "capacity": 300_000, "order": {}, "hand": hand }))["after"], 200_000);
}

#[test]
fn saves_a_new_plan_and_then_splits_with_it() {
    let app = sample();
    let run = call(&app, "replan.run", json!({ "capacity": 900_000, "text": "여행은 꼭 제때 가야 해. 노트북은 급하지 않아" }));
    assert_eq!((&run["by"], &run["plan"]["after"]), (&json!("rules"), &json!(894_800)));
    let rows: Vec<Value> = run["plan"]["rows"].as_array().unwrap().iter().map(|r| json!({ "id": r["id"], "due": r["due"][1], "monthly": r["monthly"][1] })).collect();
    // One row changed by hand: the others stay where they are.
    let mut hand = rows.clone();
    let laptop = hand.iter_mut().find(|r| r["id"] == id(&app, "새 노트북")).unwrap();
    laptop["due"] = json!("2027-04");
    let again = call(&app, "replan.calc", json!({ "capacity": 900_000, "order": run["order"], "hand": hand }));
    assert_eq!((&again["after"], planned(&again, "비상금").1), (&json!(1_003_890), 50_000));
    let saved = call(&app, "replan.save", json!({ "token": run["plan"]["token"], "capacity": 900_000, "rows": rows }));
    assert_eq!((&saved["count"], &state(&app)["short"]), (&json!(2), &json!(-5_200)));
    let plan = call(&app, "split.plan", json!({ "fresh": 0 }));
    let after: Vec<i64> = plan["rows"].as_array().unwrap().iter().map(|r| r["after"].as_i64().unwrap()).collect();
    assert_eq!((&plan["rest"], after), (&json!(5_200), vec![55, 40, 40, 49, 51, 31]));
    call(&app, "undo", json!({ "token": saved["undo"] }));
    assert_eq!(state(&app)["short"], 153_890);
}

#[test]
fn keeps_every_place_at_zero_or_more() {
    let app = App::test("ko", TODAY);
    let a = add(&app, "여행", 1_000_000, json!("2027-06"), 300_000);
    let b = add(&app, "책상", 500_000, Value::Null, 0);
    assert_eq!(fails(&app, "money.move", json!({ "from": "pool", "to": a, "amount": 10 })), "error.pool_short {\"amount\":10}");
    assert_eq!(fails(&app, "money.move", json!({ "from": a, "to": b, "amount": 300_001 })), "error.held_short {\"amount\":1,\"held\":300000}");
    assert_eq!(fails(&app, "money.move", json!({ "from": a, "to": a, "amount": 1 })), "error.same_place");
    call(&app, "money.move", json!({ "from": a, "to": b, "amount": 200_000 }));
    assert_eq!(fails(&app, "goal.save", json!({ "id": a, "fields": { "start": 100_000 }, "seen": { "start": 300_000 } })), "bad.start_low");
    assert_eq!(call(&app, "goal.preview", json!({ "id": a, "target": 1_000_000, "due": "2027-06", "monthly": null, "start": 100_000 }))["bad"]["start"], "bad.start_low");
    let group = call(&app, "records", json!({ "limit": 10 }))["groups"][0].clone();
    assert_eq!((&group["cancel"], &group["sum"]), (&json!(true), &json!(200_000)));
    call(&app, "money.spend", json!({ "id": b, "amount": 150_000, "memo": "계약금", "then": "stay" }));
    assert_eq!(fails(&app, "record.cancel", json!({ "batch": group["batch"] })), "error.record_used");
    let spent = call(&app, "records", json!({ "limit": 1 }))["groups"][0]["batch"].clone();
    call(&app, "record.cancel", json!({ "batch": spent }));
    call(&app, "record.cancel", json!({ "batch": group["batch"] }));
    assert_eq!((&goal(&app, "여행")["held"], &goal(&app, "책상")["held"]), (&json!(300_000), &json!(0)));
    let first = call(&app, "records", json!({ "limit": 9 }));
    assert_eq!((&first["total"], &first["groups"][0]["cancel"]), (&json!(1), &json!(false)));
    assert_eq!(fails(&app, "record.cancel", json!({ "batch": first["groups"][0]["batch"] })), "error.record_start");
}

#[test]
fn spends_ends_and_starts_the_next_round() {
    let app = App::test("ko", TODAY);
    let a = add(&app, "보험료", 840_000, json!("2026-12"), 840_000);
    let seen = call(&app, "spend.preview", json!({ "id": a, "amount": 840_000 }));
    assert_eq!((&seen["again_due"], &seen["held"]), (&json!("2027-12"), &json!(0)));
    call(&app, "money.spend", json!({ "id": a, "amount": 800_000, "then": "again", "due": "2027-12" }));
    let g = goal(&app, "보험료");
    assert_eq!((&g["due"], &g["held"], &g["need"]), (&json!("2027-12"), &json!(40_000), &json!(61_539)));
    call(&app, "money.spend", json!({ "id": a, "amount": 10_000, "then": "end" }));
    let s = state(&app);
    assert_eq!((&s["pool"], &s["ended"][0]["ended_held"], &s["needed"]), (&json!(30_000), &json!(40_000), &json!(0)));
    call(&app, "goal.reopen", json!({ "id": a }));
    assert_eq!((&goal(&app, "보험료")["held"], &state(&app)["pool"]), (&json!(0), &json!(30_000)));
    call(&app, "goal.delete", json!({ "id": a, "keep": true }));
    assert_eq!(call(&app, "records", json!({ "limit": 1 }))["groups"][0]["moves"][0]["from"]["name"], "보험료");
}

#[test]
fn deletes_with_or_without_the_money() {
    let app = App::test("ko", TODAY);
    let (a, b) = (add(&app, "여행", 100, Value::Null, 70), add(&app, "책상", 100, Value::Null, 30));
    call(&app, "goal.delete", json!({ "id": a, "keep": true }));
    call(&app, "goal.delete", json!({ "id": b, "keep": false }));
    assert_eq!((&state(&app)["pool"], &state(&app)["empty"]), (&json!(70), &json!(false)));
    assert_eq!(fails(&app, "goal.end", json!({ "id": a })), "error.gone");
}

#[test]
fn starts_the_month_over_by_the_date_alone() {
    let app = sample();
    let a = id(&app, "가족 여행");
    call(&app, "goal.pause", json!({ "id": a, "on": true }));
    assert_eq!((&goal(&app, "가족 여행")["state"], &goal(&app, "가족 여행")["after_pause"]), (&json!("paused"), &json!(350_000)));
    call(&app, "money.move", json!({ "from": "pool", "to": a, "amount": 200_000 }));
    assert_eq!(goal(&app, "가족 여행")["put"], 200_000);
    app.set_today("2027-01-02");
    let g = goal(&app, "가족 여행");
    assert_eq!((&g["put"], &g["paused"], &g["held"], &g["need"]), (&json!(0), &json!(false), &json!(1_100_000), &json!(316_667)));
    assert_eq!(state(&app)["pool"], 700_000);
}

#[test]
fn tells_when_a_field_was_changed_elsewhere() {
    let app = sample();
    let a = id(&app, "가족 여행");
    call(&app, "goal.save", json!({ "id": a, "fields": { "target": 3_500_000 }, "seen": { "target": 3_000_000 } }));
    let mine = json!({ "id": a, "fields": { "target": 4_000_000, "memo": "제주" }, "seen": { "target": 3_000_000, "memo": "" } });
    assert_eq!(call(&app, "goal.save", mine)["conflict"], json!({ "target": 3_500_000 }));
    assert_eq!(goal(&app, "가족 여행")["memo"], "");
    call(&app, "goal.save", json!({ "id": a, "fields": { "target": 4_000_000 }, "seen": { "target": 3_500_000 } }));
    call(&app, "goal.save", json!({ "id": a, "fields": { "due": null, "monthly": 50_000 }, "seen": { "due": "2027-06", "monthly": null } }));
    assert_eq!(goal(&app, "가족 여행")["need"], 50_000);
    call(&app, "goal.save", json!({ "id": a, "fields": { "due": "2027-06" }, "seen": { "due": null } }));
    assert_eq!(goal(&app, "가족 여행")["monthly"], Value::Null);
    for (field, v, key) in [("target", json!(0), "bad.amount"), ("target", json!(1_000_000_000_001i64), "bad.amount_top"), ("due", json!("2026-11"), "bad.due_past"), ("due", json!("2077-01"), "bad.due_far"), ("name", json!("  "), "bad.name")] {
        assert_eq!(fails(&app, "goal.save", json!({ "id": a, "fields": { field: v }, "seen": goal(&app, "가족 여행") })), key);
    }
    call(&app, "goal.save", json!({ "id": a, "fields": { "due": "2076-12" }, "seen": { "due": "2027-06" } }));
}

#[test]
fn takes_back_only_what_nobody_touched_since() {
    let app = App::test("ko", TODAY);
    let added = call(&app, "goals.add", json!({ "items": [{ "name": "여행", "target": 100_000 }], "pool": 50_000, "capacity": 10_000 }));
    let a = added["ids"][0].clone();
    add(&app, "책상", 100_000, Value::Null, 0);
    let fill = call(&app, "money.move", json!({ "from": "pool", "to": a, "amount": 20_000 }));
    assert_eq!(fails(&app, "undo", json!({ "token": added["undo"] })), "error.undo_late");
    call(&app, "goal.save", json!({ "id": id(&app, "책상"), "fields": { "memo": "흰색" }, "seen": { "memo": "" } }));
    call(&app, "undo", json!({ "token": fill["undo"] }));
    call(&app, "undo", json!({ "token": added["undo"] }));
    let s = state(&app);
    assert_eq!((&s["pool"], &s["capacity"], s["goals"].as_array().unwrap().len()), (&json!(0), &Value::Null, 1));
}

#[test]
fn clears_the_sample_and_keeps_what_is_the_persons() {
    let app = sample();
    let mine = add(&app, "내 카메라", 1_000_000, Value::Null, 0);
    call(&app, "money.move", json!({ "from": id(&app, "비상금"), "to": mine, "amount": 100_000 }));
    call(&app, "money.move", json!({ "from": "pool", "to": mine, "amount": 300_000 }));
    call(&app, "money.out", json!({ "amount": 50_000 }));
    let plan = call(&app, "split.plan", json!({ "fresh": 200_000 }));
    call(&app, "split.save", json!({ "token": plan["token"], "fresh": 200_000, "rows": [{ "id": id(&app, "가족 여행"), "amount": 100_000 }] }));
    call(&app, "sample.clear", json!({}));
    let s = state(&app);
    let g = goal(&app, "내 카메라");
    // 200,000 came in from outside: 150,000 of the 300,000 is paid by it, with the 50,000 taken out.
    assert_eq!((&g["held"], &g["start"], &s["pool"]), (&json!(400_000), &json!(250_000), &json!(0)));
    assert_eq!((s["goals"].as_array().unwrap().len(), &s["capacity"], &s["sample"]), (1, &Value::Null, &json!({ "goals": 0, "records": 0 })));
    call(&app, "money.move", json!({ "from": mine, "to": "pool", "amount": 1_000 }));
    let last = call(&app, "records", json!({ "limit": 1 }))["groups"][0]["batch"].clone();
    call(&app, "record.cancel", json!({ "batch": last }));
}

#[test]
fn orders_goals_due_in_the_same_month() {
    let app = App::test("ko", TODAY);
    let a = add(&app, "가", 100, json!("2027-06"), 0);
    let _ = add(&app, "나", 100, json!("2027-07"), 0);
    let b = add(&app, "다", 100, json!("2027-06"), 0);
    assert_eq!((&goal(&app, "가")["can_up"], &goal(&app, "가")["can_down"], &goal(&app, "나")["can_down"]), (&json!(false), &json!(true), &json!(false)));
    call(&app, "goal.shift", json!({ "id": b, "by": -1 }));
    let ids: Vec<Value> = state(&app)["goals"].as_array().unwrap().iter().map(|g| g["id"].clone()).collect();
    assert_eq!(ids[..2], [json!(b), json!(a)]);
}

#[test]
fn keeps_the_currency_once_something_is_there() {
    let app = App::test("fr", TODAY);
    assert_eq!((&state(&app)["currency"], &state(&app)["empty"]), (&json!("EUR"), &json!(true)));
    call(&app, "currency.set", json!({ "currency": "USD" }));
    add(&app, "Vélo", 1_250, Value::Null, 0);
    assert_eq!(fails(&app, "currency.set", json!({ "currency": "EUR" })), "error.currency_kept");
    let tool = tools::call(&app, "savings_goals_overview", &json!({}), None, false).unwrap();
    assert_eq!((&tool["result"]["currency"], &tool["result"]["goals"][0]["target"]), (&json!("USD"), &json!(12.5)));
}

#[test]
fn drops_the_answer_of_a_reading_that_was_stopped() {
    let app = App::test("ko", TODAY);
    call(&app, "read", json!({ "text": "캠핑 60만원" }));
    assert_eq!(state(&app)["draft"]["text"], "캠핑 60만원");
    let held = app.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        held.call("read.stop", &json!({})).unwrap();
        Err("late".into())
    }));
    call(&app, "read", json!({ "text": "다른 글 10만원" }));
    assert_eq!(state(&app)["draft"]["text"], "캠핑 60만원");
}

#[test]
fn gives_an_assistant_the_same_numbers_and_checks() {
    let app = sample();
    let edit = |args: Value| tools::call(&app, EDIT, &args, None, false);
    let all = tools::call(&app, "savings_goals_overview", &json!({}), None, false).unwrap();
    assert_eq!((&all["result"]["needed_monthly"], &all["result"]["short"], &all["result"]["sample"]), (&json!(1_053_890), &json!(153_890), &json!(true)));
    let split = tools::call(&app, "savings_goals_plan", &json!({ "action": "split", "amount": 0 }), None, false).unwrap();
    assert_eq!(split["result"]["goals"][4]["amount"], 271_110);
    let ids = |names: &[&str]| names.iter().map(|n| id(&app, n)).collect::<Vec<_>>();
    let plan = tools::call(&app, "savings_goals_plan", &json!({ "action": "replan", "move_first": ids(&["새 노트북", "비상금"]) }), None, false).unwrap();
    assert_eq!((&plan["result"]["needed_after"], plan["result"]["changes"].as_array().unwrap().len()), (&json!(894_800), 2));
    let travel = id(&app, "가족 여행");
    let moved = edit(json!({ "action": "money", "transfers": [{ "from": "outside", "to": "unassigned", "amount": 100_000 }, { "from": "unassigned", "to": travel, "amount": 1_000_000 }] })).unwrap();
    assert_eq!((&moved["result"]["unassigned"], &goal(&app, "가족 여행")["held"]), (&json!(0), &json!(1_900_000)));
    let rev = state(&app)["rev"].clone();
    assert!(edit(json!({ "action": "money", "transfers": [{ "from": "outside", "to": travel, "amount": 5 }, { "from": "unassigned", "to": travel, "amount": 1 }] })).is_err());
    assert!(edit(json!({ "action": "add", "goals": [{ "name": "카메라", "target": 10 }, { "name": "가족여행", "target": 10 }] })).unwrap_err().1.contains("allow_duplicate"));
    assert!(edit(json!({ "action": "update", "goals": [{ "id": travel, "due": "2020-01" }] })).is_err());
    assert_eq!(state(&app)["rev"], rev);
    let changed = edit(json!({ "action": "update", "goals": [{ "id": travel, "due": "2027-08", "paused": true }] })).unwrap();
    assert_eq!((&changed["result"]["before"][0]["due"], &changed["result"]["after"][0]["state"]), (&json!("2027-06"), &json!("paused")));
    edit(json!({ "action": "undo", "undo": changed["result"]["undo"] })).unwrap();
    assert_eq!(goal(&app, "가족 여행")["due"], "2027-06");
    edit(json!({ "action": "set_capacity", "amount": null })).unwrap();
    assert!(edit(json!({ "action": "set_capacity" })).is_err());
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = sample();
    let travel = id(&app, "가족 여행");
    let args = json!({ "action": "delete", "ids": [travel] });
    assert!(tools::call(&app, EDIT, &args, None, false).unwrap_err().1.contains("approval"));
    let card = tools::card(&app, EDIT, &args, "ko").unwrap();
    assert!(card["rows"][0]["value"].as_str().unwrap().contains("가족 여행"));
    call(&app, "money.move", json!({ "from": "pool", "to": travel, "amount": 1 }));
    assert!(tools::call(&app, EDIT, &args, Some(&card["stamp"]), false).unwrap_err().1.contains("changed"));
    let card = tools::card(&app, EDIT, &args, "ko").unwrap();
    let out = tools::call(&app, EDIT, &args, Some(&card["stamp"]), false).unwrap();
    assert!(out["result"]["undo"].is_null() && out["undo"].is_null());
    assert_eq!(state(&app)["pool"], 1_800_000);
    let args = json!({ "action": "clear_sample" });
    let card = tools::card(&app, EDIT, &args, "ko").unwrap();
    tools::call(&app, EDIT, &args, Some(&card["stamp"]), false).unwrap();
    assert_eq!(state(&app)["empty"], true);
}

#[test]
fn cancels_a_record_from_a_card() {
    let app = sample();
    call(&app, "money.move", json!({ "from": "pool", "to": id(&app, "비상금"), "amount": 5_000 }));
    let all = tools::call(&app, "savings_goals_history", &json!({ "from": TODAY }), None, false).unwrap();
    let args = json!({ "action": "cancel_record", "record": all["result"]["records"][0]["record"] });
    let card = tools::card(&app, EDIT, &args, "ko").unwrap();
    assert_eq!(card["rows"][1]["value"], "안 나눈 돈 → 비상금 5,000원");
    tools::call(&app, EDIT, &args, Some(&card["stamp"]), false).unwrap();
    assert_eq!(state(&app)["pool"], 900_000);
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = App::test("en", TODAY);
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    assert!(tools::list(true).iter().all(|t| t["ask"].is_null()));
    assert_eq!(tools::list(false)[3]["ask"], json!(["delete", "cancel_record", "clear_sample"]));
    assert!(server.call(EDIT, &json!({ "action": "load_sample" }))["isError"].is_null());
    assert_eq!(server.call(EDIT, &json!({ "action": "clear_sample" }))["isError"], true);
    assert_eq!(server.call("savings_goals_nothing", &json!({}))["isError"], true);
}

#[test]
fn reads_the_variables_of_either_app() {
    for prefix in ["TTING_TASK_MANAGER_", "TTING_OS_"] {
        let read = |key: &str| (key == format!("{prefix}PLUGIN_DB")).then(|| prefix.into());
        assert_eq!(find_app_env("PLUGIN_DB", read).as_deref(), Some(prefix));
    }
    let empty_first = |key: &str| Some(if key.starts_with("TTING_OS_") { "os" } else { "" }.to_string());
    assert_eq!(find_app_env("PLUGIN_DB", empty_first).as_deref(), Some("os"));
    assert_eq!(find_app_env("PLUGIN_DB", |_| None), None);
}

/// The app answers with this for the other plugin.
fn household(app: &App, answer: Result<Value, String>) -> Value {
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        assert_eq!(*p, json!({ "id": "household_budget", "method": "share.month_total", "args": { "month": "2026-11" } }));
        answer.clone()
    }));
    call(app, "budget.read", json!({}))
}

#[test]
fn last_month_of_the_household_budget_is_only_suggested() {
    let app = sample();
    let before = state(&app)["capacity"].clone();
    let month = |income: i64, expense: i64, cur: &str| Ok(json!({ "month": "2026-11", "currency": cur, "income": income, "expense": expense }));
    let seen = household(&app, month(3_200_000, 2_450_000, "KRW"));
    assert_eq!(seen, json!({ "month": "2026-11", "income": 3_200_000, "expense": 2_450_000, "amount": 750_000, "read_on": null }));
    assert_eq!(state(&app)["capacity"], before, "reading saves nothing");
    let out = tools::call(&app, "savings_goals_overview", &json!({}), None, false).unwrap();
    assert_eq!(out["result"]["from_household_budget"]["left"], json!(750_000));
    for nothing in [month(2_000_000, 2_450_000, "KRW"), month(0, 0, "KRW"), month(3_200_000, 0, "KRW"), month(3_200, 2_450, "USD"), Ok(json!({ "value": 1 }))] {
        assert_eq!(household(&app, nothing.clone()), Value::Null, "{nothing:?}");
    }
}

#[test]
fn an_earlier_answer_stands_in_only_while_the_plugin_is_there() {
    let app = sample();
    let good = || Ok(json!({ "month": "2026-11", "currency": "KRW", "income": 3_200_000, "expense": 2_450_000 }));
    let late = || Err("host.plugins.call timed out".to_string());
    assert_eq!(household(&app, late()), Value::Null);
    household(&app, good());
    let seen = household(&app, late());
    assert_eq!((&seen["amount"], &seen["read_on"]), (&json!(750_000), &json!(TODAY)));
    for gone in ["plugin household_budget is not running", "forbidden: household_budget does not provide share.month_total", "forbidden: household_budget 0.2.0 is not in range \"^0.1\""] {
        household(&app, good());
        assert_eq!(household(&app, Err(gone.into())), Value::Null, "{gone}");
        assert_eq!(household(&app, late()), Value::Null, "nothing is kept after {gone}");
    }
}
