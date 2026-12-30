//! What the screen asks for and changes, over a real file.
use crate::app::App;
use crate::store;
use crate::time;
use serde_json::{Value, json};
use std::sync::Arc;

const TODAY: &str = "2026-12-30";

fn app_at(day: &str, minute: i32) -> Arc<App> {
    time::fix(day, minute);
    App::test("ko")
}
fn app() -> Arc<App> {
    app_at(TODAY, 600)
}
fn sampled() -> Arc<App> {
    let a = app();
    ok(&a, "sample.load", json!({}));
    a
}
fn ok(a: &App, method: &str, args: Value) -> Value {
    a.call(method, &args).unwrap_or_else(|e| panic!("{method} {args}: {}", e.1))
}
fn bad(a: &App, method: &str, args: Value) -> String {
    a.call(method, &args).expect_err(method).1
}
/// The day `n` days from today.
fn on(n: i32) -> String {
    time::text(time::parse(TODAY).unwrap() + n)
}
fn week(day: Value) -> Value {
    json!(vec![day; 7])
}
/// One person on board from `start`, going by a schedule if there is one.
fn person(a: &App, start: &str, end: Option<&str>, plan: Option<Value>) -> i64 {
    let id = ok(a, "crew.save", json!({ "name": "가람", "dept": "deck", "assignment": { "rank": "갑판수", "start": start, "end": end, "watch": false, "may_vary": false, "note": "" } }))["id"].as_i64().unwrap();
    if let Some(day) = plan {
        ok(a, "schedule.save", json!({ "crew_id": id, "from": start, "week": week(day), "watch": false, "may_vary": false }));
    }
    id
}
fn day(a: &App, id: i64, date: &str) -> Value {
    ok(a, "sheet", json!({ "crew_id": id, "date": date }))["day"].clone()
}
fn spans(a: &App, id: i64, date: &str) -> Value {
    day(a, id, date)["spans"].clone()
}
fn save(id: i64, date: &str, spans: Value, rev: &Value) -> Value {
    json!({ "items": [{ "crew_id": id, "date": date, "spans": spans, "rev": rev }] })
}

// ---------- writing days ----------

#[test]
fn adds_what_runs_past_midnight_to_the_next_day() {
    let a = app();
    let id = person(&a, "2026-12-01", None, Some(json!([[32, 48]])));
    let out = ok(&a, "days.save", save(id, &on(0), json!([[88, 104]]), &day(&a, id, &on(0))["rev"]));
    assert_eq!((spans(&a, id, &on(0)), spans(&a, id, &on(1))), (json!([[88, 96]]), json!([[0, 8], [32, 48]])));
    assert_eq!((&out["n"], out["revs"].as_array().unwrap().len()), (&json!(2), 2));
    assert_eq!(out["revs"][1]["rev"], day(&a, id, &on(1))["rev"]);

    // Every day is replaced before anything is added to the one after it.
    let fill = json!({ "crew_id": id, "dates": [on(3), on(4)], "spans": [[88, 104]], "mode": "replace" });
    ok(&a, "days.fill", fill);
    assert_eq!([3, 4, 5].map(|n| spans(&a, id, &on(n))), [json!([[88, 96]]), json!([[0, 8], [88, 96]]), json!([[0, 8], [32, 48]])]);
}

#[test]
fn does_not_write_over_what_somebody_else_changed() {
    let a = app();
    let id = person(&a, "2026-12-01", None, Some(json!([[32, 48]])));
    let read = day(&a, id, &on(0))["rev"].clone();
    ok(&a, "days.save", save(id, &on(0), json!([[0, 4]]), &read));
    let mut mine = save(id, &on(0), json!([[4, 8]]), &read);
    assert_eq!(bad(&a, "days.save", mine.clone()), "error.changed");
    assert_eq!(spans(&a, id, &on(0)), json!([[0, 4]]));
    mine["force"] = json!(true);
    ok(&a, "days.save", mine);
    assert_eq!(spans(&a, id, &on(0)), json!([[4, 8]]));

    let untouched = day(&a, id, &on(1))["rev"].clone();
    let rev = ok(&a, "schedule", json!({ "crew_id": id }))["rev"].clone();
    ok(&a, "schedule.save", json!({ "crew_id": id, "from": on(0), "week": week(json!([[40, 48]])), "watch": false, "may_vary": false, "rev": rev }));
    assert_eq!(bad(&a, "days.save", save(id, &on(1), json!([]), &untouched)), "error.changed");

    let gone = json!({ "items": [{ "crew_id": 99, "date": on(0), "spans": [] }], "force": true });
    assert_eq!(bad(&a, "days.save", gone), "error.gone");
}

#[test]
fn a_draft_does_not_change_the_rev() {
    let a = app();
    let id = person(&a, "2026-12-01", None, Some(json!([[32, 48]])));
    let drafts = json!([{ "crew_id": id, "date": on(0), "spans": [[0, 100]] }]);
    let out = ok(&a, "sheet", json!({ "crew_id": id, "date": on(0), "drafts": drafts }));
    assert_eq!((&out["day"]["rev"], &out["day"]["work"]), (&day(&a, id, &on(0))["rev"], &json!(96)));
    assert_eq!(out["spill"][on(1)]["spans"], json!([[0, 4], [32, 48]]));
    assert_eq!(spans(&a, id, &on(0)), json!([[32, 48]]));
}

#[test]
fn takes_back_a_batch_unless_its_days_changed_again() {
    let a = app();
    let id = person(&a, "2026-12-01", None, Some(json!([[32, 48]])));
    let two = json!({ "crew_id": id, "dates": [on(-1), on(0)] });
    let batch = ok(&a, "days.clear", two.clone());
    assert_eq!((&batch["n"], spans(&a, id, &on(0))), (&json!(2), json!([])));
    assert!(day(&a, id, &on(0))["edited"] == true);
    let rev = day(&a, id, &on(0))["rev"].clone();
    assert_eq!(ok(&a, "undo", json!({ "batch": batch["batch"] })), json!({ "n": 2 }));
    assert_eq!((spans(&a, id, &on(0)), &day(&a, id, &on(0))["edited"]), (json!([[32, 48]]), &json!(false)));
    assert_ne!(day(&a, id, &on(0))["rev"], rev);
    assert_eq!(bad(&a, "undo", json!({ "batch": batch["batch"] })), "error.undo_changed");

    let first = ok(&a, "days.clear", two.clone())["batch"].clone();
    let back = ok(&a, "days.revert", two)["batch"].clone();
    assert_eq!(bad(&a, "undo", json!({ "batch": first })), "error.undo_changed");
    ok(&a, "undo", json!({ "batch": back }));
    assert_eq!(spans(&a, id, &on(-1)), json!([]));
    // Taking the later one back is a change too.
    assert_eq!(bad(&a, "undo", json!({ "batch": first })), "error.undo_changed");
}

#[test]
fn keeps_the_last_two_hundred_batches() {
    let a = app();
    let id = person(&a, "2026-12-01", None, None);
    let clear = |n: i32| ok(&a, "days.clear", json!({ "crew_id": id, "dates": [on(n)] }))["batch"].clone();
    let (oldest, second) = (clear(-1), clear(-2));
    for _ in 0..199 {
        clear(0);
    }
    assert_eq!(bad(&a, "undo", json!({ "batch": oldest })), "error.undo_changed");
    ok(&a, "undo", json!({ "batch": second }));
}

#[test]
fn takes_back_only_the_note_its_batch_wrote() {
    let a = app();
    let id = person(&a, "2026-12-01", None, None);
    ok(&a, "note.save", json!({ "crew_id": id, "date": on(0), "text": " 하나\n둘 " }));
    let batch = ok(&a, "days.clear", json!({ "crew_id": id, "dates": [on(-1), on(0)] }))["batch"].as_str().unwrap().to_string();
    let c = a.db().unwrap();
    for n in [-1, 0] {
        crate::edit::add_note(&c, &batch, id, time::parse(&on(n)).unwrap(), "도장").unwrap();
    }
    assert_eq!([-1, 0].map(|n| day(&a, id, &on(n))["note"].clone()), ["도장", "하나 둘"]);
    ok(&a, "undo", json!({ "batch": batch }));
    assert_eq!([-1, 0].map(|n| day(&a, id, &on(n))["note"].clone()), ["", "하나 둘"]);
}

#[test]
fn writes_only_on_board_and_up_to_a_month_ahead() {
    let a = app();
    let id = person(&a, "2026-12-01", None, None);
    assert_eq!(ok(&a, "boot", json!({}))["far"], "2027-01-30");
    ok(&a, "days.save", save(id, "2027-01-30", json!([[0, 4]]), &Value::Null));
    assert_eq!(bad(&a, "days.save", save(id, "2027-01-31", json!([[0, 4]]), &Value::Null)), "error.far");
    assert_eq!(bad(&a, "days.save", save(id, "2027-01-30", json!([[90, 100]]), &Value::Null)), "error.far");
    assert_eq!(bad(&a, "days.save", save(id, "2026-11-30", json!([[0, 4]]), &Value::Null)), "error.off");
    assert_eq!(day(&a, id, "2027-02-01")["state"], "far");

    let short = person(&a, "2026-12-01", Some(&on(1)), None);
    let last = json!({ "crew_id": short, "dates": [on(1)], "spans": [[90, 100]], "mode": "replace", "preview": true });
    assert_eq!(bad(&a, "days.fill", last), format!("error.spill_off {}", on(2)));
    // A person whose days are only partly allowed keeps them all as they were.
    let both = json!({ "items": [{ "crew_id": short, "date": on(0), "spans": [[0, 4]] }, { "crew_id": short, "date": on(5), "spans": [] }] });
    assert_eq!(bad(&a, "days.save", both), "error.off");
    assert_eq!(day(&a, short, &on(0))["edited"], false);
}

#[test]
fn shows_what_many_days_would_become_before_it_writes_them() {
    let a = app();
    let id = person(&a, "2026-12-01", None, Some(json!([[32, 48], [52, 68]])));
    let mut args = json!({ "crew_id": id, "dates": [on(1), on(2)], "spans": [[68, 100]], "mode": "add", "preview": true });
    let seen = ok(&a, "days.fill", args.clone());
    let line = |i: usize| (seen["days"][i]["date"].clone(), seen["days"][i]["after"].clone(), seen["days"][i]["spill"].clone());
    assert_eq!(line(0), (json!(on(1)), json!([[32, 48], [52, 96]]), json!(false)));
    assert_eq!(line(2), (json!(on(3)), json!([[0, 4], [32, 48], [52, 68]]), json!(true)));
    assert_eq!(seen["days"][0]["new_bad"], true);

    ok(&a, "days.clear", json!({ "crew_id": id, "dates": [on(3)] }));
    args["preview"] = json!(false);
    args["stamp"] = seen["stamp"].clone();
    let again = ok(&a, "days.fill", args.clone());
    assert_eq!((&again["changed"], &again["days"][2]["before"]), (&json!([on(3)]), &json!([])));
    assert_eq!(day(&a, id, &on(1))["edited"], false);
    args["stamp"] = again["stamp"].clone();
    let done = ok(&a, "days.fill", args);
    assert_eq!((&done["n"], &done["new_bad"]), (&json!(3), &again["new_bad"]));

    ok(&a, "days.fill", json!({ "crew_id": id, "dates": [on(5)], "spans": [[40, 56]], "mode": "rest" }));
    assert_eq!(spans(&a, id, &on(5)), json!([[32, 40], [56, 68]]));
    ok(&a, "days.fill", json!({ "crew_id": id, "dates": [on(5)], "spans": [], "mode": "rest_all" }));
    assert_eq!(spans(&a, id, &on(5)), json!([]));
}

#[test]
fn a_reason_needs_an_activity_and_one_of_its_actions() {
    let a = sampled();
    let cause = |activity: Value, action: Value| json!({ "crew_id": 5, "date": on(0), "activity": activity, "action": action, "remark": "" });
    assert_eq!(bad(&a, "cause.save", cause(json!("drill"), json!("relief"))), "error.cause");
    assert_eq!(bad(&a, "cause.save", cause(json!("dance"), json!(null))), "error.cause");
    ok(&a, "cause.save", cause(json!("drill"), json!(null)));
    assert_eq!(day(&a, 5, &on(0))["missing"], true);
    ok(&a, "cause.save", cause(json!("drill"), json!("comp_rest")));
    assert_eq!(day(&a, 5, &on(0))["missing"], false);
    // Hidden while nothing is wrong, and there again when something is.
    let cleared = ok(&a, "days.clear", json!({ "crew_id": 5, "dates": [on(0)] }));
    assert_eq!(day(&a, 5, &on(0))["cause"], json!(null));
    ok(&a, "undo", json!({ "batch": cleared["batch"] }));
    assert_eq!(day(&a, 5, &on(0))["cause"]["activity"], "drill");
}

// ---------- the clock ----------

#[test]
fn the_clock_widens_to_quarter_hours() {
    let a = app_at(TODAY, 8 * 60 + 7);
    let id = person(&a, "2026-12-01", None, None);
    ok(&a, "clock.start", json!({ "crew_id": id }));
    time::fix(TODAY, 10 * 60);
    let now = ok(&a, "sheet", json!({ "crew_id": id }));
    assert_eq!((&now["day"]["spans"], &now["now"]["state"]), (&json!([[32, 41]]), &json!("work")));
    assert_eq!(now["now"]["since"], json!(time::ms(time::parse(TODAY).unwrap(), 487)));
    time::fix(TODAY, 12 * 60 + 10);
    let out = ok(&a, "clock.stop", json!({ "crew_id": id }));
    assert_eq!((&out["from"], &out["to"], spans(&a, id, TODAY)), (&json!(32), &json!(49), json!([[32, 49]])));
    ok(&a, "undo", json!({ "batch": out["batch"] }));
    assert_eq!(spans(&a, id, TODAY), json!([]));

    ok(&a, "clock.start", json!({ "crew_id": id }));
    ok(&a, "clock.stop", json!({ "crew_id": id }));
    assert_eq!(spans(&a, id, TODAY), json!([[48, 49]]));
}

#[test]
fn ending_early_leaves_the_rest_of_the_watch_as_rest() {
    let a = app_at(TODAY, 3 * 60 + 50);
    let id = person(&a, "2026-12-01", None, Some(json!([[16, 32], [64, 80]])));
    ok(&a, "clock.start", json!({ "crew_id": id }));
    time::fix(TODAY, 7 * 60 + 40);
    ok(&a, "clock.stop", json!({ "crew_id": id }));
    assert_eq!(spans(&a, id, TODAY), json!([[15, 31], [64, 80]]));

    // Without a clock the watch of the schedule ends, and the rest begins in the middle of the quarter hour.
    time::fix(TODAY, 17 * 60 + 5);
    let state = |a: &App| ok(a, "sheet", json!({ "crew_id": id }))["now"]["state"].clone();
    let out = ok(&a, "clock.stop", json!({ "crew_id": id }));
    assert_eq!((&out["from"], &out["to"], spans(&a, id, TODAY)), (&json!(64), &json!(69), json!([[15, 31], [64, 69]])));
    assert_eq!((state(&a), bad(&a, "clock.stop", json!({ "crew_id": id })).as_str()), (json!("rest"), "error.clock_none"));
    ok(&a, "undo", json!({ "batch": out["batch"] }));
    assert_eq!(state(&a), json!("work"));
    ok(&a, "clock.stop", json!({ "crew_id": id }));
    time::fix(TODAY, 20 * 60);
    assert_eq!(bad(&a, "clock.stop", json!({ "crew_id": id })), "error.clock_none");
}

#[test]
fn a_watch_over_midnight_ends_on_both_days() {
    let a = app_at(TODAY, 21 * 60);
    let id = person(&a, "2026-12-01", None, Some(json!([[0, 16], [88, 96]])));
    ok(&a, "clock.start", json!({ "crew_id": id }));
    time::fix(TODAY, 23 * 60);
    let out = ok(&a, "clock.stop", json!({ "crew_id": id }));
    assert_eq!((spans(&a, id, TODAY), spans(&a, id, &on(1))), (json!([[0, 16], [84, 92]]), json!([[88, 96]])));
    ok(&a, "undo", json!({ "batch": out["batch"] }));

    ok(&a, "clock.start", json!({ "crew_id": id }));
    time::fix(&on(1), 60);
    let out = ok(&a, "clock.stop", json!({ "crew_id": id }));
    assert_eq!((&out["date"], &out["from"], &out["to"]), (&json!(TODAY), &json!(92), &json!(100)));
    assert_eq!((spans(&a, id, TODAY), spans(&a, id, &on(1))), (json!([[0, 16], [88, 96]]), json!([[0, 4], [88, 96]])));
}

#[test]
fn a_clock_left_on_asks_when_it_ended() {
    let a = app();
    let id = person(&a, "2026-12-01", None, None);
    let started = ok(&a, "clock.start", json!({ "crew_id": id }))["clock"].as_i64().unwrap();
    time::fix(&on(2), 600);
    assert_eq!(ok(&a, "clock.stop", json!({ "crew_id": id })), json!({ "ask": true, "started": started }));
    let stop = |at: i64| json!({ "crew_id": id, "at": at });
    for at in [started - 1, time::now().ms + 1] {
        assert_eq!(bad(&a, "clock.stop", stop(at)), "error.clock_time");
    }
    ok(&a, "clock.stop", stop(started + 3 * 3_600_000));
    assert_eq!(spans(&a, id, TODAY), json!([[40, 52]]));
    assert_eq!(ok(&a, "sheet", json!({ "crew_id": id }))["now"]["clock"], json!(null));

    ok(&a, "clock.start", json!({ "crew_id": id }));
    ok(&a, "clock.drop", json!({ "crew_id": id }));
    assert_eq!(spans(&a, id, &on(2)), json!([]));
}

#[test]
fn a_clock_stops_where_the_assignment_ends() {
    let a = app_at(TODAY, 22 * 60);
    let id = person(&a, "2026-12-01", Some(TODAY), None);
    ok(&a, "clock.start", json!({ "crew_id": id }));
    time::fix(&on(1), 300);
    let out = ok(&a, "clock.stop", json!({ "crew_id": id }));
    assert_eq!((&out["from"], &out["to"], spans(&a, id, TODAY)), (&json!(88), &json!(96), json!([[88, 96]])));
    assert_eq!(bad(&a, "clock.start", json!({ "crew_id": id })), "error.off");
}

// ---------- crew ----------

#[test]
fn says_what_is_lost_when_an_assignment_gets_shorter() {
    let a = app();
    let id = person(&a, "2026-12-01", None, Some(json!([[32, 48]])));
    ok(&a, "days.clear", json!({ "crew_id": id, "dates": ["2026-12-02", "2026-12-20"] }));
    ok(&a, "note.save", json!({ "crew_id": id, "date": "2026-12-20", "text": "메모" }));
    let get = || ok(&a, "crew", json!({ "id": id }))["assignments"][0].clone();
    let with = |k: &str, v: Value| {
        let mut x = get();
        x[k] = v;
        x
    };
    ok(&a, "assignment.save", with("end", json!("2026-12-25")));
    let mut short = with("end", json!("2026-12-10"));
    assert_eq!(ok(&a, "assignment.save", short.clone()), json!({ "lost": { "days": 1, "notes": 1, "causes": 0 } }));
    assert_eq!(get()["end"], "2026-12-25");
    short["confirm"] = json!(true);
    ok(&a, "assignment.save", short.clone());
    assert_eq!((&get()["days"], &get()["notes"]), (&json!(1), &json!(0)));
    assert_eq!(bad(&a, "assignment.save", short), "error.changed");
    ok(&a, "assignment.save", with("end", Value::Null));
    assert_eq!((&day(&a, id, "2026-12-20")["edited"], &day(&a, id, "2026-12-20")["note"]), (&json!(false), &json!("")));

    let gone = json!({ "id": get()["id"] });
    assert_eq!(ok(&a, "assignment.delete", gone.clone())["lost"]["days"], 1);
    ok(&a, "assignment.delete", json!({ "id": gone["id"], "confirm": true }));
    assert_eq!(ok(&a, "crew", json!({ "id": id }))["records"], 0);
}

#[test]
fn the_first_schedule_moves_with_the_assignment() {
    let a = app();
    let id = person(&a, "2026-12-10", None, Some(json!([[32, 48]])));
    let mut x = ok(&a, "crew", json!({ "id": id }))["assignments"][0].clone();
    x["start"] = json!("2026-12-01");
    ok(&a, "assignment.save", x);
    assert_eq!(spans(&a, id, "2026-12-01"), json!([[32, 48]]));
    ok(&a, "schedule.save", json!({ "crew_id": id, "from": on(0), "week": week(json!([])), "watch": true, "may_vary": false }));
    let mut x = ok(&a, "crew", json!({ "id": id }))["assignments"][0].clone();
    x["start"] = json!(on(2));
    ok(&a, "assignment.save", x);
    let s = ok(&a, "schedule", json!({ "crew_id": id }));
    assert_eq!((&s["current"]["from"], &s["current"]["week"][0], &s["past"], &s["next"]), (&json!(on(2)), &json!([]), &json!([]), &json!([])));
}

#[test]
fn names_ranks_in_every_language_and_keeps_periods_apart() {
    let a = app();
    let rank = |text: &str| crate::edit::rank_of(&a, text).map_err(|e| e.1);
    assert_eq!(rank(" 갑판수 "), Ok("#able_seaman".into()));
    assert_eq!((rank("#cadet"), rank("#captain 2"), rank("##")), (Ok("#cadet".into()), Ok("captain 2".into()), Err("error.rank".into())));
    let id = person(&a, "2026-12-01", Some("2026-12-10"), None);
    let more = |start: &str, end: &str| json!({ "crew_id": id, "rank": "용접사", "start": start, "end": end });
    assert_eq!(bad(&a, "assignment.save", more("2026-12-10", "")), "error.overlap");
    assert_eq!(bad(&a, "assignment.save", more("2026-12-12", "2026-12-11")), "error.dates");
    assert_eq!(bad(&a, "assignment.save", more("1989-12-31", "")), "error.dates");
    ok(&a, "assignment.save", more("2026-12-11", ""));
    let boot = ok(&a, "boot", json!({}));
    assert_eq!((boot["ranks"].as_array().unwrap().len(), &boot["ranks"][16]), (17, &json!({ "rank": "용접사", "dept": "deck" })));
    assert_eq!(boot["crew"][0]["rank"], "용접사");
    assert_eq!(bad(&a, "crew.save", json!({ "name": " \n", "dept": "deck" })), "error.name");
    assert_eq!(ok(&a, "crew.save", json!({ "name": "가람", "dept": "deck" }))["same_name"], true);
    ok(&a, "crew.delete", json!({ "id": id }));
    assert_eq!(bad(&a, "sheet", json!({ "crew_id": id })), "error.gone");
}

// ---------- schedules ----------

#[test]
fn a_schedule_that_breaks_a_rule_is_not_saved() {
    let a = app();
    let id = person(&a, "2026-12-01", None, Some(json!([[32, 48]])));
    ok(&a, "days.clear", json!({ "crew_id": id, "dates": [on(-1), on(1)] }));
    let long = json!([[24, 48], [52, 81]]);
    let seen = ok(&a, "schedule.check", json!({ "crew_id": id, "from": on(0), "week": week(long.clone()) }));
    assert_eq!((&seen["checks"][0]["n"], &seen["kept"]), (&json!(2), &json!(1)));
    let save = |from: &str, day: Value, rev: Value| json!({ "crew_id": id, "from": from, "week": week(day), "watch": true, "may_vary": true, "rev": rev });
    let rev = || ok(&a, "schedule", json!({ "crew_id": id }))["rev"].clone();
    let old = rev();
    assert_eq!(bad(&a, "schedule.save", save(&on(0), long, old.clone())), "error.schedule_bad");
    assert_eq!(bad(&a, "schedule.save", save(&on(-1), json!([]), old.clone())), "error.dates");

    ok(&a, "schedule.save", save(&on(5), json!([[0, 16]]), old.clone()));
    assert_eq!(bad(&a, "schedule.save", save(&on(0), json!([]), old)), "error.changed");
    ok(&a, "schedule.save", save(&on(0), json!([[40, 48]]), rev()));
    ok(&a, "schedule.save", save(&on(0), json!([[44, 48]]), rev()));
    let s = ok(&a, "schedule", json!({ "crew_id": id }));
    assert_eq!((&s["current"]["from"], &s["current"]["to"], &s["current"]["week"][3]), (&json!(on(0)), &json!(on(4)), &json!([[44, 48]])));
    assert_eq!((s["past"].as_array().unwrap().len(), &s["next"][0]["from"], &s["assignment"]["watch"]), (1, &json!(on(5)), &json!(true)));
    assert_eq!([-2, 0, 1, 2, 5].map(|n| spans(&a, id, &on(n))), [json!([[32, 48]]), json!([[44, 48]]), json!([]), json!([[44, 48]]), json!([[0, 16]])]);
}

#[test]
fn a_schedule_is_checked_with_the_same_week_before_it() {
    let a = app();
    let id = person(&a, "2026-12-01", None, None);
    // Only Sunday night and Monday morning together are too long.
    let mut days = vec![json!([]); 7];
    days[6] = json!([[48, 96]]);
    days[0] = json!([[0, 24]]);
    let n = |days: &[Value]| ok(&a, "schedule.check", json!({ "crew_id": id, "from": "2026-12-01", "week": days }))["checks"].as_array().unwrap().iter().map(|c| c["n"].as_i64().unwrap()).collect::<Vec<_>>();
    assert_eq!(n(&days), [1, 0, 0, 0, 0, 0, 0]);
    days[0] = json!([]);
    days[6] = json!([[48, 120]]);
    assert_eq!(n(&days), [1, 0, 0, 0, 0, 0, 0]);
}

// ---------- rules ----------

#[test]
fn tells_how_a_rule_changes_the_days_before_it_does() {
    let a = sampled();
    let rules = || ok(&a, "rules", json!({}));
    let mut own = json!({ "name": "회사 기준", "about": "", "basis": "rest", "cont": 24, "day": 40, "week": 308, "split": null, "opa": false });
    let id = ok(&a, "rule.save", json!({ "rule": own }))["id"].clone();
    let change = json!({ "rank": null, "rule_id": id, "from": on(-40), "preview": true });
    assert_eq!(ok(&a, "rule.apply", change.clone()), json!({ "bad_schedules": 0, "before": 7, "after": 7 }));
    let mut go = change;
    go["preview"] = json!(false);
    ok(&a, "rule.apply", go);
    assert_eq!((&rules()["use"]["rule_id"], &rules()["rules"][4]["people"], &rules()["rules"][4]["used"]), (&id, &json!(7), &json!(["ship"])));

    own["id"] = id.clone();
    own["day"] = json!(32);
    assert_eq!(ok(&a, "rule.check", json!({ "rule": own })), json!({ "before": 7, "after": 3, "people": 7 }));
    assert_eq!(bad(&a, "rule.delete", json!({ "id": id })), "error.rule_used");
    let strict = json!({ "rank": "#able_seaman", "rule_id": 4, "from": on(0), "preview": true });
    assert_eq!(ok(&a, "rule.apply", strict)["bad_schedules"], 0);
    let tight = ok(&a, "rule.save", json!({ "rule": { "name": "빡빡", "basis": "rest", "cont": 24, "day": 56 } }))["id"].clone();
    let seen = ok(&a, "rule.apply", json!({ "rank": null, "rule_id": tight, "from": on(0), "preview": true }));
    // Ten hours at most is less than the able seaman works, and the cook's two longest rests are 13 hours.
    assert_eq!(seen["bad_schedules"], 2);
    assert!(seen["after"].as_i64() > seen["before"].as_i64());
}

#[test]
fn a_rank_can_go_by_its_own_rule_and_back() {
    let a = sampled();
    let apply = |id: Value, from: &str| ok(&a, "rule.apply", json!({ "rank": "갑판수", "rule_id": id, "from": from }));
    apply(json!(3), &on(0));
    let ranks = || ok(&a, "rules", json!({}))["ranks"].clone();
    assert_eq!(ranks(), json!([{ "rank": "#able_seaman", "rule_id": 3, "from": on(0), "next": null }]));
    let row = |a: &App| ok(a, "now", json!({}))["rows"].as_array().unwrap().iter().find(|r| r["crew_id"] == 5).unwrap().clone();
    assert_eq!((&row(&a)["rank_rule"], &row(&a)["rule_id"], &day(&a, 5, &on(-1))["rule_id"]), (&json!(true), &json!(3), &json!(1)));
    apply(json!(null), &on(3));
    assert_eq!(ranks()[0]["next"], json!({ "rule_id": null, "from": on(3) }));
    apply(json!(null), &on(0));
    assert_eq!(ranks(), json!([]));
}

#[test]
fn takes_only_numbers_a_rule_can_have() {
    let a = app();
    let rule = |change: Value| {
        let mut r = json!({ "name": "가", "about": "", "basis": "rest", "cont": 24, "day": 40, "week": 308, "opa": false });
        r.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
        json!({ "rule": r })
    };
    for change in [json!({ "cont": 0 }), json!({ "cont": 96, "day": 96 }), json!({ "cont": 41 }), json!({ "day": -4 }), json!({ "day": 40.5 }), json!({ "week": 672 }), json!({ "week": "" }), json!({ "opa_day": 3 }), json!({ "opa_three": 289 }), json!({ "basis": "work", "day": 97 })] {
        assert_eq!(bad(&a, "rule.save", rule(change.clone())), "error.rule_number", "{change}");
    }
    assert_eq!(bad(&a, "rule.save", rule(json!({ "name": "" }))), "error.name");
    ok(&a, "rule.save", rule(json!({ "basis": "work", "day": 96, "week": 672, "split": null })));
    let mut stcw = ok(&a, "rules", json!({}))["rules"][0].clone();
    stcw["ex_day"] = json!(true);
    ok(&a, "rule.save", json!({ "rule": stcw }));
    assert_eq!(bad(&a, "rule.save", json!({ "rule": stcw })), "error.changed");
    stcw["day"] = json!(36);
    assert_eq!(bad(&a, "rule.save", json!({ "rule": stcw })), "error.rule_fixed");
    assert_eq!(bad(&a, "rule.delete", json!({ "id": 1 })), "error.rule_fixed");
    ok(&a, "rule.delete", json!({ "id": 5 }));
}

#[test]
fn keeps_the_ship() {
    let a = app();
    let ship = |imo: &str, rev: i64| json!({ "name": "바람호", "imo": imo, "flag": "", "rev": rev });
    assert_eq!(bad(&a, "ship.save", ship("123456", 0)), "error.imo");
    assert_eq!(ok(&a, "ship.save", ship("1234567", 0)), json!({ "rev": 1 }));
    assert_eq!(bad(&a, "ship.save", ship("", 0)), "error.changed");
}

// ---------- the sample ----------

#[test]
fn loads_the_sample_once_and_takes_it_away() {
    let a = app();
    assert_eq!(ok(&a, "sample.load", json!({})), json!({ "added": true }));
    assert_eq!(ok(&a, "sample.load", json!({})), json!({ "added": false }));
    let boot = ok(&a, "boot", json!({}));
    assert_eq!((&boot["ship"]["name"], &boot["sample"], boot["crew"].as_array().unwrap().len()), (&json!("새벽별호"), &json!(true), 7));
    let mine = person(&a, "2026-12-01", None, None);
    assert_eq!(ok(&a, "sample.clear", json!({})), json!({ "n": 7 }));
    let boot = ok(&a, "boot", json!({}));
    assert_eq!((&boot["ship"]["name"], &boot["sample"], &boot["crew"][0]["id"]), (&json!(""), &json!(false), &json!(mine)));

    ok(&a, "sample.load", json!({}));
    let rev = ok(&a, "boot", json!({}))["ship"]["rev"].clone();
    ok(&a, "ship.save", json!({ "name": "내 배", "imo": "", "flag": "", "rev": rev }));
    ok(&a, "sample.clear", json!({}));
    assert_eq!(ok(&a, "boot", json!({}))["ship"]["name"], "내 배");
}

#[test]
fn shows_the_sample_at_ten() {
    let a = sampled();
    let now = ok(&a, "now", json!({}));
    let said = |r: &Value| {
        let until = if r["work_until"].is_null() { &r["rest_until"] } else { &r["work_until"] };
        assert_eq!(until["date"], TODAY);
        (r["crew_id"].as_i64().unwrap(), r["status"].as_str().unwrap().to_string(), time::clock(until["cell"].as_i64().unwrap() as i32))
    };
    let rows: Vec<_> = now["rows"].as_array().unwrap().iter().map(said).collect();
    let want = [(5, "bad_work", "13:00"), (6, "bad_rest", "16:00"), (3, "ok", "18:00"), (2, "ok", "20:00"), (1, "ok", "20:00"), (7, "ok", "21:00"), (4, "ok", "22:00")];
    assert_eq!(rows, want.map(|(id, s, t)| (id, s.to_string(), t.to_string())));
    assert_eq!((&now["counts"], &now["next_bad"]), (&json!({ "ok": 5, "bad_work": 1, "bad_rest": 1 }), &json!({ "date": TODAY, "cell": 52 })));
    assert_eq!((&now["rows"][0]["left"], &now["rows"][0]["since"]), (&json!(180), &json!(time::ms(time::parse(TODAY).unwrap(), 360))));

    let seen = ok(&a, "violations", json!({ "from": "2026-11-20", "to": "2027-01-30" }));
    assert_eq!((&seen["people"], &seen["bad_people"], &seen["bad_days"], &seen["missing"]), (&json!(7), &json!(4), &json!(7), &json!(6)));
    let issues: Vec<(i64, String, String)> = seen["detail"].as_array().unwrap().iter().flat_map(|r| {
        r["day"]["issues"].as_array().unwrap().iter().map(|i| (r["crew_id"].as_i64().unwrap(), r["day"]["date"].as_str().unwrap()[8..].to_string(), format!("{} {}-{}", i["kind"].as_str().unwrap(), i["from"].as_i64().unwrap() / 4, i["to"].as_i64().unwrap() / 4)))
    }).collect();
    let want = [(5, "30", "rest24 6-12"), (5, "30", "rest24 13-19"), (6, "30", "rest24 2-6"), (5, "29", "rest24 22-23"), (5, "29", "split 21-22"), (2, "29", "cont 4-8"), (2, "28", "cont 22-24"), (4, "27", "rest24 8-12"), (4, "27", "rest24 13-17"), (4, "26", "rest24 23-24")];
    assert_eq!(issues, want.map(|(id, d, i)| (id, d.to_string(), i.to_string())));
}

#[test]
fn an_evening_erased_yesterday_mends_today() {
    let a = sampled();
    let sheet = ok(&a, "sheet", json!({ "crew_id": 5, "date": on(-1) }));
    assert_eq!((&sheet["day"]["red"], &sheet["missing"]["n"]), (&json!([[84, 92]]), &json!(2)));
    let out = ok(&a, "days.save", save(5, &on(-1), json!([[24, 48], [52, 76]]), &sheet["day"]["rev"]));
    assert_eq!(out["new_bad"], 0);
    assert_eq!([-1, 0].map(|n| day(&a, 5, &on(n))["red_q"].clone()), [0, 0]);
    assert_eq!(ok(&a, "now", json!({}))["counts"]["ok"], 6);
    ok(&a, "undo", json!({ "batch": out["batch"] }));
    assert_eq!(day(&a, 5, &on(0))["red_q"], 48);
}

// ---------- reading ----------

#[test]
fn trying_hours_saves_nothing_and_looks_a_week_ahead() {
    let a = sampled();
    let rev = ok(&a, "rev", json!({}));
    let out = ok(&a, "try", json!({ "crew": [5, 3], "drafts": [{ "crew_id": 5, "date": on(1), "spans": [[24, 48], [52, 76], [80, 88]] }] }));
    let row = &out["rows"][0];
    assert_eq!((&row["base"][1], &row["days"][1]["red"], &row["later"][0]), (&json!([[24, 48], [52, 76]]), &json!([[84, 88]]), &json!({ "date": on(2), "in": 2 })));
    assert_eq!((&out["rows"][1]["crew_id"], &out["rows"][1]["later"]), (&json!(3), &json!([])));
    assert_eq!(ok(&a, "rev", json!({})), rev);
}

#[test]
fn moves_between_months_within_the_assignment() {
    let a = app();
    let id = person(&a, "2026-11-20", Some("2027-02-10"), None);
    let look = |date: &str| {
        let s = ok(&a, "sheet", json!({ "crew_id": id, "date": date }));
        (s["date"].as_str().unwrap().to_string(), s["prev"].clone(), s["next"].clone())
    };
    assert_eq!(look("2026-12-15"), ("2026-12-15".into(), json!("2026-11-20"), json!("2027-01-15")));
    assert_eq!(look("2027-01-31"), ("2027-01-31".into(), json!("2026-12-31"), json!("2027-02-10")));
    assert_eq!(look("2026-01-01"), ("2026-11-20".into(), json!(null), json!("2026-12-20")));
    let days = ok(&a, "sheet", json!({ "crew_id": id, "date": "2027-02-01" }))["days"].as_array().unwrap().len();
    assert_eq!(days, 35);
}

#[test]
fn adds_up_the_last_day_week_and_month() {
    let a = app_at(TODAY, 16 * 60 + 28);
    let id = person(&a, "2026-12-01", None, Some(json!([[16, 44]])));
    let r = ok(&a, "recent", json!({ "crew_id": id }));
    assert_eq!((&r["day"], &r["week"]), (&json!({ "work": 28, "rest": 68 }), &json!({ "work": 196, "rest": 476 })));
    let r = ok(&a, "record", json!({ "crew_id": id, "month": "2026-12" }));
    assert_eq!((&r["work"], &r["rest"], &r["prev"], &r["next"]), (&json!(30 * 28), &json!(30 * 68), &json!(null), &json!("2027-01")));
    assert_eq!((&r["rows"][0]["min7"], &r["rows"][30]["future"]), (&json!(644), &json!(true)));
    let seen = ok(&a, "violations", json!({ "from": "2026-12-01", "to": "2026-12-31" }));
    assert_eq!(seen["summary"][0]["on"], 30);
    assert_eq!(bad(&a, "violations", json!({ "from": "2026-12-02", "to": "2026-12-01" })), "error.range");
    assert_eq!(bad(&a, "violations", json!({ "from": "2025-12-01", "to": "2026-12-02" })), "error.range");
}

#[test]
fn remembers_who_is_seen_together() {
    let a = sampled();
    assert_eq!(ok(&a, "team", json!({ "date": TODAY }))["crew"].as_array().unwrap().len(), 7);
    ok(&a, "team.pick", json!({ "crew": [5, 1, 99] }));
    let t = ok(&a, "team", json!({ "date": TODAY }));
    assert_eq!((&t["crew"], t["strip"].as_array().unwrap().len(), &t["strip"][14]), (&json!([5, 1]), 29, &json!({ "date": TODAY, "bad": true, "any": true })));
    assert_eq!(ok(&a, "boot", json!({}))["team"], json!([5, 1]));
}

#[test]
fn says_an_issue_in_words() {
    let a = sampled();
    let b = store::book(&a.db().unwrap(), 5).unwrap();
    let env = a.env();
    let issue = &b.check(time::parse(TODAY).unwrap()).issues[0];
    assert_eq!(crate::view::issue_text(&env.texts, "ko", issue), "휴식이 24시간에 10시간보다 적음");
}

#[test]
fn a_month_counts_violations_up_to_today_and_the_ones_ahead_apart() {
    let a = app();
    let id = person(&a, "2026-12-20", None, None);
    let rev = day(&a, id, TODAY)["rev"].clone();
    ok(&a, "days.save", save(id, TODAY, json!([[0, 80]]), &rev));
    let rev = day(&a, id, &on(1))["rev"].clone();
    ok(&a, "days.save", save(id, &on(1), json!([[0, 80]]), &rev));
    let s = ok(&a, "sheet", json!({ "crew_id": id, "date": TODAY }));
    assert_eq!((&s["counts"]["bad"], &s["month_bad"], &s["ahead_bad"]), (&json!(1), &json!(1), &json!(1)));
    // Work until 20:00 does not go on; work until midnight does.
    assert_eq!(s["day"]["into"], 0);
    let draft = json!([{ "crew_id": id, "date": TODAY, "spans": [[88, 104]] }]);
    assert_eq!(ok(&a, "sheet", json!({ "crew_id": id, "date": TODAY, "drafts": draft }))["day"]["into"], 80);
}
