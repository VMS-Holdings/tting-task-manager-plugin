use crate::app::App;
use crate::day::{self, shift};
use crate::mcp::Server;
use crate::model::{Action, Did, Found, FoundHabit, FoundRow, Loose, Set};
use crate::rpc::lock;
use crate::{draft, find_app_env, habits, remind, tools};
use chrono::NaiveDate;
use serde_json::{Value, json};
use std::sync::Arc;

const TUESDAY: &str = "2026-12-29T10:00";

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).unwrap_err().1
}

/// Puts `answer` in place of the app's model.
fn answers(app: &App, answer: Value) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer }))));
}

fn sample() -> Arc<App> {
    let app = App::test("ko", TUESDAY);
    call(&app, "sample.load", json!({}));
    app
}

fn set(name: &str) -> Value {
    Set::plain(name, day::read("2026-12-01").unwrap()).json()
}

fn with(mut v: Value, fields: Value) -> Value {
    for (k, x) in fields.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

fn make(app: &App, fields: Value) -> i64 {
    let made = call(app, "habit.save", json!({ "set": with(set("Read"), fields) }));
    made["id"].as_i64().unwrap_or_else(|| panic!("{made}"))
}

fn pages() -> Value {
    json!({ "name": "Read", "kind": "amount", "goal": 10, "unit": "pages", "step": 5 })
}

fn press(app: &App, id: i64, date: &str, op: &str) -> Value {
    call(app, "record", json!({ "habit_id": id, "date": date, "op": op }))
}

fn habit(app: &App, id: i64) -> Value {
    call(app, "habit", json!({ "id": id }))
}

fn week(v: &Value) -> [i64; 3] {
    ["d", "l", "left"].map(|k| v[k].as_i64().unwrap())
}

fn rows(state: &Value) -> Vec<Value> {
    state["groups"].as_array().unwrap().iter().flat_map(|g| g["rows"].as_array().unwrap().clone()).collect()
}

fn strip(state: &Value) -> Vec<i64> {
    state["strip"].as_array().unwrap().iter().map(|x| x["done"].as_i64().unwrap()).collect()
}

fn found(rows: Vec<FoundRow>) -> Found {
    Found { rows, ..Found::default() }
}

fn line(habit_id: i64, date: &str, action: Action, amount: Option<i64>) -> FoundRow {
    let quote = format!("{} {amount:?}", action.as_str());
    FoundRow { habit_id, date: day::read(date).unwrap(), action, amount: amount.map(|n| n * 100), note: String::new(), quote, guess: vec![], check: vec![], offer_yesterday: false }
}

fn offer(app: &App, found: &Found) -> Value {
    let c = app.db().unwrap();
    draft::offer(&c, &app.ctx(&c).unwrap(), found).unwrap()
}

/// Water 2 cups and a 30 minute walk today, 12 pages yesterday: the sample sentence.
fn sentence() -> Found {
    found(vec![line(1, "2026-12-29", Action::Add, Some(2)), line(4, "2026-12-29", Action::Add, Some(30)), line(2, "2026-12-28", Action::Add, Some(12))])
}

#[test]
fn the_sample_adds_up() {
    let app = sample();
    let want = [
        (1, (2, 4), 24, [1, 0, 6], (5, 7), Some(68)),
        (2, (0, 6), 28, [0, 1, 6], (6, 7), Some(86)),
        (3, (2, 4), 20, [2, 0, 3], (4, 5), Some(80)),
        (4, (2, 2), 14, [1, 0, 2], (3, 3), Some(92)),
        (5, (11, 11), 11, [0, 0, 2], (2, 2), Some(100)),
    ];
    let last = call(&app, "week", json!({ "from": "2026-12-24" }));
    for (id, streak, total, this, before, four) in want {
        let h = habit(&app, id);
        assert_eq!((h["streak"]["now"].as_i64(), h["streak"]["best"].as_i64()), (Some(streak.0), Some(streak.1)), "{id}");
        assert_eq!((h["total"].as_i64(), week(&h["week"]), h["four"].as_i64()), (Some(total), this, four), "{id}");
        let w = &last["rows"][id as usize - 1]["week"];
        assert_eq!((w["d"].as_i64(), w["t"].as_i64()), (Some(before.0), Some(before.1)), "{id}");
    }
    let s = call(&app, "state", json!({}));
    assert_eq!((week(&s["total"]), &s["total"]["rate"], &s["last_rate"]), ([4, 1, 19], &json!(80), &json!(83)));
    let w = call(&app, "week", json!({}));
    let eight: Vec<&Value> = w["eight"].as_array().unwrap().iter().rev().take(5).map(|x| &x["rate"]).collect();
    assert_eq!(eight, [80, 83, 80, 79, 83]);
    for (from, d, t) in [("2026-12-21", 20, 24), ("2026-12-14", 20, 25), ("2026-12-07", 19, 24), ("2026-11-30", 20, 24)] {
        let total = &call(&app, "week", json!({ "from": from }))["total"];
        assert_eq!((total["d"].as_i64(), total["t"].as_i64()), (Some(d), Some(t)), "{from}");
    }
    assert_eq!(strip(&s), [4, 3, 2, 3, 2, 3, 1]);
    assert_eq!((&s["longest"]["name"], &s["longest"]["now"]), (&json!("화분 돌보기"), &json!(11)));
    assert_eq!((&s["todo"], &s["done"], &s["active"]), (&json!(5), &json!(1), &json!(5)));
    assert_eq!(s["groups"].as_array().unwrap().iter().map(|g| g["slot"].as_str().unwrap()).collect::<Vec<_>>(), ["morning", "afternoon", "evening", "any"]);
    assert!(s["text"].as_str().unwrap().contains("12쪽"));
}

#[test]
fn saving_the_sample_sentence() {
    let app = sample();
    let read = offer(&app, &sentence());
    let look = |n: usize| read["rows"][n]["look"].clone();
    assert_eq!((&look(0)["was"]["amount"], &look(0)["now"]["amount"], &look(0)["now"]["goal"]), (&json!(2), &json!(4), &json!(8)));
    assert_eq!((&look(1)["was"]["amount"], &look(1)["now"]["state"]), (&json!(0), &json!("done")));
    assert_eq!((&look(2)["was"]["state"], &look(2)["now"]["amount"], &look(2)["streak_was"]["now"], &look(2)["streak"]["now"]), (&json!("empty"), &json!(12), &json!(0), &json!(7)));
    assert!(read["rows"].as_array().unwrap().iter().all(|r| r["on"] == true));

    let saved = call(&app, "read.save", json!({ "rows": read["rows"], "habits": [] }));
    assert_eq!((&saved["records"], &saved["best"]), (&json!(3), &json!({ "name": "책 읽기", "now": 7, "per": "day" })), "{saved}");
    let s = call(&app, "state", json!({}));
    assert_eq!((week(&s["total"]), &s["total"]["rate"], &s["text"]), ([6, 0, 18], &json!(100), &json!("")));
    assert_eq!(strip(&s)[5..], [4, 2]);
    let (book, walk) = (habit(&app, 2), habit(&app, 4));
    assert_eq!((&book["streak"], &book["total"]), (&json!({ "now": 7, "best": 7, "per": "day" }), &json!(29)));
    assert_eq!((&walk["total"], &walk["week"]["d"], &walk["week"]["t"]), (&json!(15), &json!(2), &json!(3)));

    assert_eq!(call(&app, "undo", json!({ "batch": saved["batch"] })), json!({ "undone": 3, "kept": 0 }));
    assert_eq!(week(&call(&app, "state", json!({}))["total"]), [4, 1, 19]);
}

#[test]
fn the_sample_holds_on_any_day() {
    for sunday in ["monday", "sunday"] {
        for n in 0..14 {
            let now = format!("{}T09:00", day::write(shift(day::read("2026-12-29").unwrap(), n)));
            let app = App::test("en", &now);
            call(&app, "week_start", json!({ "day": sunday }));
            call(&app, "sample.load", json!({}));
            let s = call(&app, "state", json!({}));
            assert_eq!((&s["active"], &s["longest"]["now"]), (&json!(5), &json!(11)), "{now} {sunday}");
            let [d, l, left] = week(&s["total"]);
            assert!(d >= 0 && l >= 0 && left >= 0 && s["total"]["t"] == d + l + left, "{now} {sunday}: {}", s["total"]);
            let stretch = habit(&app, 3)["streak"]["best"].as_i64().unwrap();
            assert!((4..=5).contains(&stretch), "{now} {sunday}");
            let review = call(&app, "review.run", json!({}));
            let cards = review["cards"].as_array().unwrap();
            assert_eq!(review["praise"]["habit_id"], 5, "{now} {sunday}");
            let water = cards.iter().find(|c| c["habit_id"] == 1).unwrap();
            assert_eq!((&water["fact"], &water["change"]["goal"]), (&json!("partial"), &json!(6)), "{now} {sunday}");
            let stretch = cards.iter().find(|c| c["habit_id"] == 3).unwrap();
            assert_eq!((&stretch["fact"], &stretch["change"]["day"]), (&json!("weekday"), &json!(4)), "{now} {sunday}");
        }
    }
}

#[test]
fn the_sample_goes_alone() {
    let app = sample();
    assert_eq!(fails(&app, "sample.load", json!({})), "error.sample_there");
    make(&app, json!({ "name": "내 것" }));
    assert_eq!(call(&app, "sample.clear", json!({}))["habits"], 5);
    let s = call(&app, "state", json!({}));
    assert_eq!((&s["active"], &s["sample"]["habits"], &s["text"]), (&json!(1), &json!(0), &json!("")));
    let app = App::test("ko", TUESDAY);
    call(&app, "text.keep", json!({ "text": "내 글" }));
    call(&app, "sample.load", json!({}));
    assert_eq!(call(&app, "state", json!({}))["text"], "내 글");
}

#[test]
fn presses_add_up_and_can_be_taken_back() {
    let app = App::test("en", TUESDAY);
    let id = make(&app, pages());
    let today = "2026-12-29";
    press(&app, id, today, "add");
    let done = press(&app, id, today, "add");
    assert_eq!((&done["record"]["amount"], &done["record"]["state"], &done["was"]["amount"], &done["streak"]["now"]), (&json!(10), &json!("done"), &json!(5), &json!(1)));
    let missed = call(&app, "record", json!({ "habit_id": id, "date": today, "op": "missed", "note": "tired" }));
    assert_eq!((&missed["record"]["amount"], &missed["record"]["mark"]), (&json!(0), &json!("missed")));
    assert_eq!(call(&app, "undo", json!({ "batch": missed["batch"] }))["undone"], 1);
    assert_eq!(rows(&call(&app, "state", json!({})))[0]["record"]["amount"], 10);
    assert_eq!(fails(&app, "undo", json!({ "batch": missed["batch"] })), "error.nothing_to_undo");

    let cleared = press(&app, id, today, "clear");
    press(&app, id, today, "add");
    assert_eq!(call(&app, "undo", json!({ "batch": cleared["batch"] })), json!({ "undone": 0, "kept": 1 }));

    call(&app, "record", json!({ "habit_id": id, "date": today, "op": "clear", "note": "why" }));
    let r = &rows(&call(&app, "state", json!({})))[0]["record"];
    assert_eq!((&r["state"], &r["note"]), (&json!("empty"), &json!("why")));
    assert_eq!(press(&app, id, today, "erase")["record"]["ver"], 0);
    assert_eq!(press(&app, id, today, "erase")["batch"], Value::Null);
}

#[test]
fn small_amounts_do_not_drift() {
    let app = App::test("en", TUESDAY);
    let id = make(&app, json!({ "kind": "amount", "goal": 0.3, "unit": "km", "step": 0.1 }));
    call(&app, "record", json!({ "habit_id": id, "date": "2026-12-29", "op": "add", "amount": 0.1 }));
    let r = call(&app, "record", json!({ "habit_id": id, "date": "2026-12-29", "op": "add", "amount": 0.2 }));
    assert_eq!((&r["record"]["amount"], &r["record"]["state"]), (&json!(0.3), &json!("done")));
    let top = json!({ "habit_id": id, "date": "2026-12-29", "op": "add", "amount": 1_000_000 });
    assert_eq!(fails(&app, "record", top), "error.too_much");
    assert_eq!(fails(&app, "record", json!({ "habit_id": id, "date": "2026-12-29", "op": "total", "amount": 0.123 })), "bad.amount");
}

#[test]
fn writes_from_ninety_days_ago_to_today() {
    let app = App::test("en", TUESDAY);
    let id = make(&app, json!({}));
    press(&app, id, "2026-09-30", "done");
    for (date, key) in [("2026-09-29", "bad.too_old"), ("2026-12-30", "bad.future"), ("2026-02-30", "bad.date")] {
        assert_eq!(fails(&app, "record", json!({ "habit_id": id, "date": date, "op": "done" })), key);
        let saved = call(&app, "day.save", json!({ "habit_id": id, "date": date, "state": "done", "note": "", "ver": 0 }));
        assert_eq!(saved["wrong"], json!([{ "field": "date", "key": key }]));
    }
    assert_eq!(fails(&app, "record", json!({ "habit_id": 99, "date": "2026-12-29", "op": "done" })), "error.habit_gone");
}

#[test]
fn a_day_changed_meanwhile_is_not_written_over() {
    let app = App::test("en", TUESDAY);
    let id = make(&app, pages());
    let args = |more: Value| with(json!({ "habit_id": id, "date": "2026-12-28", "state": "done", "amount": 7, "note": "n", "ver": 0 }), more);
    press(&app, id, "2026-12-28", "add");
    let refused = call(&app, "day.save", args(json!({})));
    assert_eq!((&refused["saved"], &refused["now"]["amount"]), (&json!(false), &json!(5)));
    let saved = call(&app, "day.save", args(json!({ "ver": refused["now"]["ver"] })));
    assert_eq!((&saved["saved"], &saved["record"]["amount"], &saved["record"]["state"]), (&json!(true), &json!(7), &json!("partial")));
    assert_eq!(call(&app, "day.save", args(json!({ "force": true, "amount": 10 })))["record"]["state"], "done");
    assert_eq!(call(&app, "day.save", args(json!({ "force": true, "amount": null })))["wrong"][0]["key"], "bad.no_amount");
    let empty = call(&app, "day.save", args(json!({ "force": true, "state": "empty" })));
    assert_eq!((&empty["record"]["state"], &empty["record"]["note"]), (&json!("empty"), &json!("n")));
}

#[test]
fn a_best_streak_is_told_once_it_grows() {
    let app = App::test("en", TUESDAY);
    let id = make(&app, json!({}));
    assert_eq!(press(&app, id, "2026-12-28", "done")["new_best"], false);
    assert_eq!(press(&app, id, "2026-12-29", "done")["new_best"], true);
    assert_eq!(press(&app, id, "2026-12-29", "done")["new_best"], false);
}

#[test]
fn tells_which_fields_are_wrong() {
    let app = App::test("en", TUESDAY);
    let wrong = |fields: Value| -> Vec<(String, String)> {
        let out = call(&app, "habit.save", json!({ "set": with(set("Read"), fields) }));
        out["wrong"].as_array().unwrap_or_else(|| panic!("{out}")).iter().map(|w| (w["field"].as_str().unwrap().into(), w["key"].as_str().unwrap().into())).collect()
    };
    for (fields, field, key) in [
        (json!({ "name": " " }), "name", "bad.name"),
        (json!({ "name": "가".repeat(41) }), "name", "bad.name_long"),
        (json!({ "motto": "a".repeat(61) }), "motto", "bad.motto_long"),
        (json!({ "emoji": "🐙" }), "emoji", "bad.emoji"),
        (with(pages(), json!({ "goal": 0 })), "goal", "bad.goal"),
        (with(pages(), json!({ "goal": 100_001 })), "goal", "bad.goal"),
        (with(pages(), json!({ "step": 11 })), "step", "bad.step"),
        (with(pages(), json!({ "unit": "custom" })), "unit_name", "bad.unit"),
        (json!({ "freq": { "type": "days", "days": [] } }), "freq", "bad.days"),
        (json!({ "freq": { "type": "weekly", "n": 7 } }), "freq", "bad.weekly"),
        (json!({ "freq": { "type": "interval", "n": 31 } }), "freq", "bad.interval"),
        (json!({ "start": "2026-09-29" }), "start", "bad.start"),
        (json!({ "reminders": ["25:00"] }), "reminders", "bad.reminders"),
        (json!({ "reminders": ["01:00", "02:00", "03:00", "04:00", "05:00"] }), "reminders", "bad.reminders"),
    ] {
        assert_eq!(wrong(fields), [(field.to_string(), key.to_string())]);
    }
    let id = make(&app, json!({ "reminders": ["08:00", "07:30", "08:00"], "start": "2027-12-29" }));
    assert_eq!(habit(&app, id)["habit"]["reminders"], json!(["07:30", "08:00"]));
}

#[test]
fn saves_a_habit_someone_else_changed_only_when_told() {
    let app = App::test("en", TUESDAY);
    let id = make(&app, pages());
    let opened = habit(&app, id)["habit"].clone();
    let save = |fields: Value, more: Value| call(&app, "habit.save", with(json!({ "id": id, "ver": opened["ver"], "set": with(opened.clone(), fields) }), more));
    assert_eq!(save(json!({ "goal": 20 }), json!({}))["saved"], true);
    let refused = save(json!({ "goal": 30 }), json!({}));
    assert_eq!((&refused["changed"], &refused["now"]["goal"]), (&json!(["goal"]), &json!(20)));
    assert_eq!(save(json!({ "goal": 30 }), json!({ "force": true }))["saved"], true);
    assert_eq!(call(&app, "habit.save", json!({ "set": set(" r E a d") })), json!({ "saved": false, "duplicate": true }));
    assert_eq!(call(&app, "habit.save", json!({ "set": set("read"), "allow_duplicate": true }))["saved"], true);
    press(&app, id, "2026-12-29", "add");
    let ver = habit(&app, id)["habit"]["ver"].clone();
    let locked = call(&app, "habit.save", json!({ "id": id, "ver": ver, "set": with(opened.clone(), json!({ "unit": "min" })) }));
    assert_eq!(locked["wrong"], json!([{ "field": "unit", "key": "bad.locked" }]));
    assert_eq!(call(&app, "habit.delete", json!({ "id": id })), json!({ "name": "Read", "records": 1 }));
    assert_eq!(save(json!({}), json!({})), json!({ "saved": false, "gone": true }));
}

#[test]
fn a_new_goal_counts_from_today() {
    let app = App::test("en", TUESDAY);
    let id = make(&app, json!({ "kind": "amount", "goal": 5, "unit": "times", "step": 5 }));
    let total = |date: &str, n: i64| call(&app, "record", json!({ "habit_id": id, "date": date, "op": "total", "amount": n }));
    total("2026-12-26", 3);
    let pressed = total("2026-12-29", 3);
    let h = habit(&app, id)["habit"].clone();
    let saved = call(&app, "habit.save", json!({ "id": id, "ver": h["ver"], "set": with(h.clone(), json!({ "goal": 3 })) }));
    assert_eq!(habit(&app, id)["habit"]["step"], 3);
    let state = |date: &str| {
        let w = call(&app, "week", json!({ "from": date }));
        w["rows"][0]["cells"].as_array().unwrap().iter().find(|c| c["date"] == date).unwrap()["state"].clone()
    };
    assert_eq!((state("2026-12-26"), state("2026-12-29")), (json!("partial"), json!("done")));
    assert_eq!(total("2026-12-25", 3)["record"]["state"], "done");
    assert_eq!(call(&app, "undo", json!({ "batch": saved["batch"] }))["undone"], 1);
    assert_eq!(state("2026-12-29"), "partial");
    assert_eq!(call(&app, "undo", json!({ "batch": pressed["batch"] }))["undone"], 1);
    assert_eq!(state("2026-12-29"), "empty");
}

#[test]
fn a_new_frequency_counts_from_this_week() {
    let app = App::test("en", TUESDAY);
    let id = make(&app, json!({}));
    for n in 0..28 {
        press(&app, id, &day::write(shift(day::read("2026-12-01").unwrap(), n)), "done");
    }
    let change = |freq: Value| {
        let h = habit(&app, id)["habit"].clone();
        call(&app, "habit.save", json!({ "id": id, "ver": h["ver"], "set": with(h, json!({ "freq": freq })) }))
    };
    let saved = change(json!({ "type": "weekly", "n": 4 }));
    let h = habit(&app, id);
    assert_eq!((&h["week"]["d"], &h["week"]["t"], &h["streak"]), (&json!(1), &json!(4), &json!({ "now": 0, "best": 0, "per": "week" })));
    let last = &call(&app, "week", json!({ "from": "2026-12-21" }))["rows"][0]["week"];
    assert_eq!((&last["d"], &last["t"]), (&json!(7), &json!(7)));
    change(json!({ "type": "days", "days": [0, 1] }));
    assert_eq!(habit(&app, id)["streak"], json!({ "now": 28, "best": 28, "per": "day" }));
    assert_eq!(call(&app, "undo", json!({ "batch": saved["batch"] })), json!({ "undone": 0, "kept": 1 }));
    let every = change(json!({ "type": "interval", "n": 2 }));
    let planned = |app: &App| -> Vec<bool> { call(app, "week", json!({}))["rows"][0]["cells"].as_array().unwrap().iter().map(|c| c["planned"] == true).collect() };
    assert_eq!(planned(&app), [false, true, false, true, false, true, false]);
    call(&app, "undo", json!({ "batch": every["batch"] }));
    assert_eq!(planned(&app), [true, true, false, false, false, false, false]);
}

#[test]
fn an_interval_follows_the_start_until_it_is_changed() {
    let app = App::test("en", TUESDAY);
    let id = make(&app, json!({ "freq": { "type": "interval", "n": 3 }, "start": "2026-12-28" }));
    let planned = || call(&app, "week", json!({}))["rows"][0]["cells"].as_array().unwrap().iter().filter(|c| c["planned"] == true).map(|c| c["date"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(planned(), ["2026-12-28", "2026-12-31", "2027-01-03"]);
    let h = habit(&app, id)["habit"].clone();
    call(&app, "habit.save", json!({ "id": id, "ver": h["ver"], "set": with(h, json!({ "start": "2026-12-29" })) }));
    assert_eq!(planned(), ["2026-12-29", "2027-01-01"]);
}

#[test]
fn an_archived_habit_rests() {
    let app = App::test("en", "2026-12-26T10:00");
    let id = make(&app, json!({}));
    press(&app, id, "2026-12-25", "done");
    call(&app, "habit.archive", json!({ "id": id }));
    let s = call(&app, "state", json!({}));
    assert_eq!((&s["active"], &s["archived"][0]["total"], &s["todo"]), (&json!(0), &json!(1), &json!(0)));
    app.set_now(TUESDAY);
    let restored = call(&app, "habit.restore", json!({ "id": id }));
    assert_eq!(habit(&app, id)["streak"]["now"], 1);
    assert_eq!(call(&app, "week", json!({}))["total"]["t"], 6);
    call(&app, "undo", json!({ "batch": restored["batch"] }));
    assert_eq!(call(&app, "state", json!({}))["archived_n"], 1);
    call(&app, "habit.restore", json!({ "id": id }));
    call(&app, "habit.archive", json!({ "id": id }));
    call(&app, "habit.restore", json!({ "id": id }));
    assert_eq!(call(&app, "week", json!({}))["total"]["t"], 6);
}

#[test]
fn fifty_in_use_and_two_hundred_in_all() {
    let app = App::test("en", TUESDAY);
    for n in 0..200 {
        let id = make(&app, json!({ "name": format!("h{n}") }));
        if n < 150 {
            call(&app, "habit.archive", json!({ "id": id }));
        }
        if n == 149 {
            for m in 0..50 {
                make(&app, json!({ "name": format!("x{m}") }));
            }
            break;
        }
    }
    assert_eq!(fails(&app, "habit.save", json!({ "set": set("more") })), "error.habits_full");
    assert_eq!(fails(&app, "habit.restore", json!({ "id": 1 })), "error.active_full");
    call(&app, "habit.delete", json!({ "id": 1 }));
    assert_eq!(fails(&app, "habit.save", json!({ "set": set("more") })), "error.active_full");
}

#[test]
fn a_day_has_things_to_do_and_things_at_rest() {
    let app = App::test("en", TUESDAY);
    let twice = make(&app, json!({ "name": "twice", "freq": { "type": "weekly", "n": 1 } }));
    let off = make(&app, json!({ "name": "off" }));
    let later = make(&app, json!({ "name": "later", "start": "2027-01-05" }));
    let friday = make(&app, json!({ "name": "friday", "freq": { "type": "days", "days": [4] } }));
    let daily = make(&app, json!({ "name": "daily", "slot": "morning" }));
    press(&app, twice, "2026-12-28", "done");
    press(&app, off, "2026-12-29", "skipped");
    let s = call(&app, "state", json!({}));
    let ids = |v: &Value| v.as_array().unwrap().iter().map(|r| r["habit"]["id"].as_i64().unwrap()).collect::<Vec<_>>();
    assert_eq!((ids(&s["full"]), ids(&s["resting"])), (vec![twice], vec![off, later, friday]));
    assert_eq!(rows(&s).len(), 1);
    assert_eq!((&rows(&s)[0]["habit"]["id"], &s["resting"][1]["starts"], &s["resting"][0]["starts"]), (&json!(daily), &json!("2027-01-05"), &Value::Null));
    let monday = call(&app, "state", json!({ "day": "2026-12-28" }));
    assert_eq!((&monday["todo"], &monday["done"], &monday["day"]), (&json!(3), &json!(1), &json!("2026-12-28")));
    assert_eq!(call(&app, "state", json!({ "day": "2027-01-01" }))["day"], "2026-12-29");
}

#[test]
fn shows_a_week_and_a_month() {
    let app = sample();
    let w = call(&app, "week", json!({}));
    assert_eq!((&w["from"], &w["to"], &w["prev"], &w["next"]), (&json!("2026-12-28"), &json!("2027-01-03"), &json!(true), &json!(false)));
    let first = call(&app, "week", json!({ "from": "2020-01-01" }));
    assert_eq!((&first["from"], &first["prev"], &first["next"]), (&json!("2026-11-23"), &json!(false), &json!(true)));
    let cell = &w["rows"][0]["cells"][2];
    assert_eq!((&cell["future"], &cell["editable"], &cell["planned"]), (&json!(true), &json!(false), &json!(true)));
    let m = habit(&app, 2)["month"].clone();
    assert_eq!((&m["ym"], &m["prev"], &m["next"], &m["first"], m["cells"].as_array().unwrap().len()), (&json!("2026-12"), &json!(true), &json!(false), &json!(1), 31));
    assert_eq!(m["notes"][0], json!({ "date": "2026-12-15", "state": "missed", "note": "야근하고 바로 잠" }));
    assert_eq!(call(&app, "habit", json!({ "id": 2, "month": "2026-11" }))["month"]["done"], 5);
    call(&app, "week_start", json!({ "day": "sunday" }));
    assert_eq!(call(&app, "week", json!({}))["from"], "2026-12-27");
    assert_eq!(habit(&app, 2)["month"]["first"], 2);
}

#[test]
fn puts_lines_of_the_same_day_together() {
    let app = sample();
    let today = "2026-12-29";
    let mut missed = line(4, today, Action::Missed, None);
    missed.note = "무릎".into();
    let read = offer(&app, &found(vec![
        line(1, today, Action::Add, Some(1)),
        line(1, today, Action::Add, Some(2)),
        line(2, today, Action::Total, Some(3)),
        line(2, today, Action::Add, Some(4)),
        line(2, today, Action::Total, Some(6)),
        missed,
        line(4, today, Action::Add, Some(30)),
    ]));
    let short: Vec<Value> = read["rows"].as_array().unwrap().iter().map(|r| json!([r["habit_id"], r["action"], r["amount"], r["note"], r["look"]["now"]["amount"]])).collect();
    assert_eq!(short, [json!([1, "add", 3, "", 5]), json!([2, "total", 6, "", 6]), json!([4, "add", 30, "무릎", 30])]);
}

#[test]
fn leaves_off_what_cannot_or_need_not_be_written() {
    let app = sample();
    let mut read = found(vec![
        line(3, "2026-12-29", Action::Done, None),
        line(1, "2026-12-29", Action::Total, Some(2)),
        line(1, "2026-12-30", Action::Add, Some(2)),
        line(1, "2026-01-03", Action::Add, Some(2)),
        line(2, "2026-12-29", Action::Add, None),
    ]);
    let start = day::read("2026-12-29").unwrap();
    read.habits = ["책  읽기", "새것"].map(|n| FoundHabit { set: Set::plain(n, start), quote: n.into(), guess: vec!["freq"], did: vec![] }).into();
    let read = offer(&app, &read);
    let short: Vec<Value> = read["rows"].as_array().unwrap().iter().map(|r| json!([r["on"], r["look"]["already"], r["look"]["blocked"]])).collect();
    assert_eq!(short, [json!([false, true, null]), json!([false, true, null]), json!([false, false, "future"]), json!([false, false, "too_old"]), json!([true, false, null])]);
    assert_eq!(read["habits"].as_array().unwrap().iter().map(|h| (h["exists"] == true, h["on"] == true)).collect::<Vec<_>>(), [(true, false), (false, true)]);
    let save = call(&app, "read.save", json!({ "rows": [read["rows"][4], read["rows"][2]], "habits": [with(read["habits"][1].clone(), json!({ "name": "" }))] }));
    let want = json!([{ "in": "rows", "at": 0, "field": "amount", "key": "bad.no_amount" }, { "in": "rows", "at": 1, "field": "date", "key": "bad.future" }, { "in": "habits", "at": 0, "field": "name", "key": "bad.name" }]);
    assert_eq!(save["wrong"], want);
}

#[test]
fn looks_again_at_lines_that_meet() {
    let app = sample();
    let mut rows = offer(&app, &sentence())["rows"].clone();
    rows[1] = with(rows[1].clone(), json!({ "habit_id": 1, "amount": 3 }));
    let look = |rows: &Value| call(&app, "read.look", json!({ "rows": rows }))["rows"].clone();
    let seen = look(&rows);
    assert_eq!((&seen[0]["now"]["amount"], &seen[1]["now"]["amount"]), (&json!(7), &json!(7)));
    rows[1]["on"] = json!(false);
    assert_eq!(look(&rows)[0]["now"]["amount"], 4);
    rows[1] = with(rows[1].clone(), json!({ "date": "", "amount": "-" }));
    assert_eq!(look(&rows).as_array().unwrap().len(), 3);
}

#[test]
fn saves_nothing_when_something_changed_meanwhile() {
    let app = sample();
    let read = offer(&app, &sentence());
    let save = |rows: &Value| call(&app, "read.save", json!({ "rows": rows, "habits": [] }));
    press(&app, 1, "2026-12-29", "add");
    let refused = save(&read["rows"]);
    assert_eq!(refused["changed"].as_array().unwrap().len(), 1);
    assert_eq!((&refused["changed"][0]["at"], &refused["changed"][0]["record"]["amount"]), (&json!(0), &json!(3)));
    assert_eq!(habit(&app, 2)["streak"]["now"], 0);

    call(&app, "habit.archive", json!({ "id": 4 }));
    let h = habit(&app, 2)["habit"].clone();
    call(&app, "habit.save", json!({ "id": 2, "ver": h["ver"], "set": with(h, json!({ "goal": 9 })) }));
    let changed = save(&read["rows"])["changed"].clone();
    assert_eq!((&changed[1]["gone"], &changed[2]["habit_changed"]), (&json!(true), &json!(true)));

    let mut rows = read["rows"].clone();
    let looks = call(&app, "read.look", json!({ "rows": rows }))["rows"].clone();
    assert_eq!(looks[1]["blocked"], "gone");
    for n in [0, 2] {
        (rows[n]["ver"], rows[n]["habit_ver"]) = (looks[n]["ver"].clone(), looks[n]["habit_ver"].clone());
    }
    assert_eq!(save(&json!([rows[0], rows[2]]))["records"], 2);
    assert_eq!(rows_amount(&app, 1), 5);
}

fn rows_amount(app: &App, id: i64) -> i64 {
    rows(&call(app, "state", json!({}))).iter().find(|r| r["habit"]["id"] == id).unwrap()["record"]["amount"].as_i64().unwrap()
}

#[test]
fn makes_habits_and_takes_back_the_unused() {
    let app = App::test("en", TUESDAY);
    let saved = call(&app, "read.save", json!({ "rows": [], "habits": [set("a"), set("b")] }));
    assert_eq!((&saved["habits"], &saved["records"]), (&json!(2), &json!(0)));
    press(&app, saved["touched"][0].as_i64().unwrap(), "2026-12-29", "done");
    assert_eq!(call(&app, "undo", json!({ "batch": saved["batch"] })), json!({ "undone": 1, "kept": 1 }));
    assert_eq!(call(&app, "state", json!({}))["active"], 1);
}

fn did(date: &str, amount: Option<i64>) -> Did {
    Did { date: day::read(date).unwrap(), amount: amount.map(|n| n * 100), guess: vec![], check: vec![], offer_yesterday: false }
}

#[test]
fn a_new_habit_comes_with_what_was_done() {
    let app = sample();
    let save = |habits: Value| call(&app, "read.save", json!({ "rows": [], "habits": habits }));
    let swim = with(set("수영"), json!({ "start": "2026-12-29", "did": [{ "date": "2026-12-28", "amount": null }] }));
    let look = call(&app, "read.look", json!({ "rows": [], "habits": [swim] }))["habits"][0].clone();
    assert_eq!(look, json!({ "did": [{ "state": "done", "blocked": null }], "streak": { "now": 1, "best": 1, "per": "day" } }));
    let saved = save(json!([swim]));
    assert_eq!((&saved["habits"], &saved["did"], &saved["records"], &saved["best"]), (&json!(1), &json!(1), &json!(0), &Value::Null));
    let id = saved["touched"][0].as_i64().unwrap();
    let h = habit(&app, id);
    assert_eq!((&h["habit"]["start"], &h["streak"]["now"], &h["total"]), (&json!("2026-12-28"), &json!(1), &json!(1)));
    assert_eq!(call(&app, "undo", json!({ "batch": saved["batch"] })), json!({ "undone": 1, "kept": 0 }));
    assert_eq!(call(&app, "state", json!({}))["active"], 5);

    let timed = |did: Value| with(set("수영"), json!({ "kind": "amount", "goal": 40, "unit": "min", "step": 40, "start": "2026-12-29", "did": did }));
    let twice = timed(json!([{ "date": "2026-12-29", "amount": 25 }, { "date": "2026-12-29", "amount": 15 }]));
    let saved = save(json!([twice]));
    let id = saved["touched"][0].as_i64().unwrap();
    assert_eq!((&saved["did"], &habit(&app, id)["amount_all"], &habit(&app, id)["streak"]["now"]), (&json!(1), &json!(40), &json!(1)));
    press(&app, id, "2026-12-27", "done");
    assert_eq!(call(&app, "undo", json!({ "batch": saved["batch"] })), json!({ "undone": 0, "kept": 1 }));
    assert_eq!(habit(&app, id)["total"], 2);

    let saved = save(json!([timed(json!([{ "date": "2026-12-29", "amount": 40 }]))]));
    let id = saved["touched"][0].as_i64().unwrap();
    press(&app, id, "2026-12-29", "add");
    assert_eq!(call(&app, "undo", json!({ "batch": saved["batch"] }))["kept"], 1);
    assert_eq!(habit(&app, id)["amount_all"], 80);

    let before = call(&app, "state", json!({}))["active"].clone();
    let bad = save(json!([timed(json!([{ "date": "2026-12-29", "amount": null }, { "date": "2026-12-30", "amount": 1 }]))]));
    assert_eq!(bad["wrong"], json!([{ "in": "habits", "at": 0, "did": 0, "field": "amount", "key": "bad.no_amount" }, { "in": "habits", "at": 0, "did": 1, "field": "date", "key": "bad.future" }]));
    assert_eq!(call(&app, "state", json!({}))["active"], before);
}

#[test]
fn what_was_done_of_a_habit_that_is_there_becomes_its_record() {
    let app = sample();
    let mut read = found(vec![]);
    let start = day::read("2026-12-29").unwrap();
    let new = |name: &str, did: Vec<Did>| FoundHabit { set: Set::plain(name, start), quote: name.into(), guess: vec![], did };
    read.habits = vec![new("화분돌보기", vec![did("2026-12-29", None)]), new("수영", vec![did("2026-12-28", None), did("2026-12-30", None)])];
    read.unmatched = vec![Loose {
        quote: "한 시간 했어".into(), name: "한 시간".into(), action: Some(Action::Add), date: start, amount: Some(100), unit: "hours".into(), unit_name: String::new(), guess: vec![], check: vec![], offer_yesterday: false,
    }];
    let read = offer(&app, &read);
    assert_eq!((&read["rows"][0]["habit_id"], &read["rows"][0]["action"], read["habits"].as_array().unwrap().len()), (&json!(5), &json!("done"), 1));
    let days: Vec<Value> = read["habits"][0]["did"].as_array().unwrap().iter().map(|d| json!([d["on"], d["blocked"]])).collect();
    assert_eq!(days, [json!([true, null]), json!([false, "future"])]);
    let pick = |id: i64| call(&app, "read.pick", json!({ "from": read["unmatched"][0], "habit_id": id }));
    let (walk, water, plant) = (pick(4), pick(1), pick(5));
    assert_eq!((&walk["amount"], &walk["look"]["now"]["state"], &walk["on"]), (&json!(60), &json!("done"), &json!(true)));
    assert_eq!((&water["amount"], &water["check"]), (&Value::Null, &json!(["amount"])));
    assert_eq!((&plant["action"], &plant["amount"]), (&json!("done"), &Value::Null));
}

#[test]
fn the_box_fills_and_empties_a_day() {
    let app = sample();
    let today = "2026-12-29";
    let filled = press(&app, 1, today, "done");
    assert_eq!((&filled["was"]["amount"], &filled["record"]["amount"]), (&json!(2), &json!(8)));
    call(&app, "undo", json!({ "batch": filled["batch"] }));
    assert_eq!(rows_amount(&app, 1), 2);
    call(&app, "record", json!({ "habit_id": 5, "date": today, "op": "missed", "note": "비" }));
    let done = press(&app, 5, today, "done");
    assert_eq!((&done["record"]["state"], &done["record"]["note"]), (&json!("done"), &json!("비")));
    call(&app, "undo", json!({ "batch": done["batch"] }));
    let row = |app: &App| rows(&call(app, "state", json!({}))).iter().find(|r| r["habit"]["id"] == 5).unwrap()["record"].clone();
    assert_eq!((&row(&app)["state"], &row(&app)["note"]), (&json!("missed"), &json!("비")));
    press(&app, 5, today, "done");
    press(&app, 5, today, "clear");
    assert_eq!((&row(&app)["state"], &row(&app)["note"]), (&json!("empty"), &json!("비")));
}

#[test]
fn refuses_an_empty_or_a_long_text() {
    let app = App::test("en", TUESDAY);
    assert_eq!(fails(&app, "read", json!({ "text": " " })), "error.nothing");
    assert_eq!(fails(&app, "read", json!({ "text": "a".repeat(2001) })), "error.too_long");
}

#[test]
fn looks_back_on_the_sample() {
    let app = sample();
    answers(&app, json!({
        "headline": "화분 돌보기를 11일째 이어 가고 있어요",
        "cards": [
            { "habit_id": 3, "sentence": "금요일 스트레칭은 늦잠으로 3번 빠졌어요", "reason": { "name": "늦잠", "dates": ["2026-12-25", "2026-12-18", "2026-12-11", "2026-12-04"] } },
            { "habit_id": 1, "sentence": "물을 9일은 덜 마셨고 99일은 잘했어요", "reason": { "name": "없음", "dates": ["2026-12-20"] } },
            { "habit_id": 2, "sentence": "책 읽기는 4일 빠졌어요", "reason": { "name": "야근", "dates": ["2026-12-12", "2026-12-15"] } },
            { "habit_id": 4, "sentence": "걷기는 좋아요", "reason": null },
        ],
    }));
    let r = call(&app, "review.run", json!({}));
    assert_eq!((&r["by"], &r["from"], &r["to"]), (&json!("model"), &json!("2026-11-30"), &json!("2026-12-27")));
    assert_eq!((&r["praise"]["fact"], &r["praise"]["habit_id"], &r["praise"]["now"], r["praise"]["sentence"].is_string()), (&json!("streak"), &json!(5), &json!(11), true));
    let c = r["cards"].as_array().unwrap();
    assert_eq!(c.iter().map(|x| x["habit_id"].as_i64().unwrap()).collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!((&c[0]["fact"], &c[0]["facts"], &c[0]["change"], &c[0]["now"], &c[0]["then"]), (&json!("partial"), &json!({ "days": 9, "near": 7 }), &json!({ "kind": "goal", "goal": 6 }), &json!(68), &json!(93)));
    assert_eq!((&c[0]["sentence"], &c[0]["reason"]), (&Value::Null, &Value::Null));
    assert_eq!((&c[1]["fact"], &c[1]["facts"]["missed"], &c[1]["change"], c[1]["reason"]["dates"].as_array().unwrap().len()), (&json!("reasons"), &json!(4), &Value::Null, 2));
    assert_eq!((&c[2]["fact"], &c[2]["facts"], &c[2]["change"]), (&json!("weekday"), &json!({ "day": 4, "planned": 4, "done": 0 }), &json!({ "kind": "drop_day", "day": 4 })));
    assert_eq!((&c[2]["now"], &c[2]["then"], c[2]["reason"]["dates"].as_array().unwrap().len(), c[2]["sentence"].is_string()), (&json!(80), &json!(100), 3, true));
    assert_eq!(call(&app, "review.get", json!({}))["result"], r);
}

#[test]
fn looks_back_without_the_model() {
    let app = sample();
    for answer in [None, Some(json!({ "cards": [] })), Some(json!("no"))] {
        if let Some(answer) = answer {
            answers(&app, answer);
        }
        let r = call(&app, "review.run", json!({}));
        assert_eq!((&r["by"], r["cards"].as_array().unwrap().len(), &r["cards"][2]["sentence"], &r["praise"]["sentence"]), (&json!("rules"), 3, &Value::Null, &Value::Null));
    }
}

#[test]
fn makes_a_change_only_while_it_fits() {
    let app = sample();
    call(&app, "review.run", json!({}));
    let card = |n: usize| call(&app, "review.get", json!({}))["result"]["cards"][n].clone();
    let applied = call(&app, "review.apply", json!({ "habit_id": 1 }));
    assert_eq!((&applied["applied"], &card(0)["applied"], habit(&app, 1)["habit"]["goal"].as_i64()), (&json!(true), &json!(true), Some(6)));
    call(&app, "undo", json!({ "batch": applied["batch"] }));
    assert_eq!((&card(0)["applied"], &card(0)["stale"]), (&json!(false), &json!(false)));
    let h = habit(&app, 1)["habit"].clone();
    call(&app, "habit.save", json!({ "id": 1, "ver": h["ver"], "set": with(h, json!({ "goal": 7 })) }));
    assert_eq!((call(&app, "review.apply", json!({ "habit_id": 1 })), &card(0)["stale"]), (json!({ "applied": false, "stale": true }), &json!(true)));
    call(&app, "review.apply", json!({ "habit_id": 3 }));
    assert_eq!(habit(&app, 3)["habit"]["freq"]["days"], json!([0, 1, 2, 3]));
    call(&app, "review.keep", json!({ "habit_id": 2 }));
    assert_eq!(card(1)["kept"], true);
    call(&app, "habit.delete", json!({ "id": 1 }));
    assert_eq!(card(0)["habit_id"], 2);
    call(&app, "habit.archive", json!({ "id": 5 }));
    assert_eq!(call(&app, "review.get", json!({}))["result"]["praise"]["habit_id"], 4);
    call(&app, "sample.clear", json!({}));
    assert_eq!(call(&app, "review.get", json!({})), json!({ "days": 0, "need": 7, "ready": false, "result": null }));
    assert_eq!(fails(&app, "review.run", json!({})), "error.too_few");
}

#[test]
fn a_stopped_review_is_not_kept() {
    let app = sample();
    let inner = app.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        // The model is asked with the database let go, so a press goes through meanwhile.
        press(&inner, 1, "2026-12-29", "add");
        call(&inner, "review.stop", json!({}));
        Err("late".into())
    }));
    call(&app, "review.run", json!({}));
    assert_eq!(call(&app, "review.get", json!({}))["result"], Value::Null);
}

#[test]
fn suggests_fewer_times_when_half_is_missed() {
    let app = App::test("en", TUESDAY);
    let id = make(&app, json!({ "start": "2026-11-01" }));
    for d in ["2026-12-01", "2026-12-03", "2026-12-08", "2026-12-10", "2026-12-15", "2026-12-17", "2026-12-22", "2026-12-24", "2026-12-26"] {
        press(&app, id, d, "done");
    }
    let r = call(&app, "review.run", json!({}));
    let c = &r["cards"][0];
    assert_eq!((&c["fact"], &c["facts"], &c["change"], &c["restarts"]), (&json!("low"), &json!({ "done": 9, "total": 28, "rate": 32 }), &json!({ "kind": "weekly", "n": 2 }), &json!(true)));
    assert_eq!((&c["now"], &c["then"], &r["praise"]["fact"]), (&json!(32), &json!(100), &json!("rate")));
}

#[test]
fn reminds_once_within_the_hour() {
    let app = App::test("en", "2026-12-29T07:29");
    let mine = json!({ "name": "Stretch", "reminders": ["07:30", "23:30"] });
    let id = make(&app, mine);
    let look = |now: &str| {
        app.set_now(now);
        remind::check(&app).unwrap()
    };
    assert_eq!(look("2026-12-29T07:29"), None);
    assert_eq!(look("2026-12-29T07:30"), Some(("notice.one", json!({ "name": "Stretch", "n": 0 }))));
    assert_eq!(look("2026-12-29T07:31"), None);
    assert_eq!(look("2026-12-30T00:10"), None);
    assert_eq!(look("2026-12-30T08:31"), None);
    make(&app, json!({ "name": "Walk", "reminders": ["07:45"], "freq": { "type": "weekly", "n": 3 } }));
    make(&app, json!({ "name": "Later", "reminders": ["07:45"], "start": "2027-02-01" }));
    assert_eq!(look("2026-12-31T08:30"), Some(("notice.many", json!({ "name": "Stretch", "n": 1 }))));
    press(&app, id, "2026-12-31", "skipped");
    assert_eq!(look("2026-12-31T23:40"), None);
}

#[test]
fn does_not_remind_of_a_share_that_is_done() {
    let app = App::test("en", TUESDAY);
    let id = make(&app, json!({ "name": "Walk", "reminders": ["09:50"], "freq": { "type": "weekly", "n": 1 } }));
    press(&app, id, "2026-12-28", "done");
    assert_eq!(remind::check(&app).unwrap(), None);
    press(&app, id, "2026-12-28", "clear");
    call(&app, "habit.archive", json!({ "id": id }));
    assert_eq!(remind::check(&app).unwrap(), None);
    call(&app, "habit.restore", json!({ "id": id }));
    assert!(remind::check(&app).unwrap().is_some());
}

fn tool(app: &App, name: &str, args: Value) -> Value {
    tools::call(app, name, &args, None, false).unwrap_or_else(|e| panic!("{name}: {e:?}"))["result"].clone()
}

fn refused(app: &App, name: &str, args: Value) -> String {
    tools::call(app, name, &args, None, false).unwrap_err().1
}

#[test]
fn tools_see_what_the_screen_sees() {
    let app = sample();
    let o = tool(&app, "habits_overview", json!({}));
    assert_eq!((&o["today"], &o["all_this_week"]["rate"], &o["sample"]["habits"]), (&json!("2026-12-29"), &json!(80), &json!(5)));
    assert_eq!((&o["habits"][4]["streak"]["now"], &o["habits"][0]["on_day"]["amount"], &o["habits"][0]["last_4_weeks_rate"]), (&json!(11), &json!(2), &json!(68)));
    let h = tool(&app, "habits_history", json!({ "habit_id": 2 }));
    assert_eq!((h["records"].as_array().unwrap().len(), h["weeks"].as_array().unwrap().len(), &h["more"]), (24, 5, &json!(false)));
    let r = tool(&app, "habits_review", json!({}));
    assert_eq!((&r["went_well"]["habit_id"], &r["habits"][0]["then"], &r["habits"][2]["change"]["day"]), (&json!(5), &json!(93), &json!(4)));
    assert!(refused(&app, "habits_history", json!({ "from": "2025-01-01" })).contains("366"));
    assert!(refused(&app, "habits_overview", json!({ "day": "2027-01-01" })).contains("2026-12-29"));
}

#[test]
fn tools_write_all_or_nothing() {
    let app = sample();
    let out = tool(&app, "habits_record", json!({ "records": [{ "habit_id": 1, "action": "add", "amount": 2 }, { "habit_id": 1, "action": "add" }, { "habit_id": 2, "date": "2026-12-28", "action": "done", "note": "late" }] }));
    assert_eq!((&out["records"][1]["was"]["amount"], &out["records"][1]["record"]["amount"], &out["records"][2]["streak"]["now"]), (&json!(4), &json!(5), &json!(7)));
    let said = refused(&app, "habits_record", json!({ "records": [{ "habit_id": 1, "action": "add", "amount": 1 }, { "habit_id": 1, "action": "add", "amount": -1 }] }));
    assert!(said.contains("record 2") && said.contains("1000000"), "{said}");
    assert_eq!(rows_amount(&app, 1), 5);
    assert!(refused(&app, "habits_record", json!({ "records": [{ "habit_id": 1, "action": "add", "date": "2026-12-30" }] })).contains("after today"));
    assert!(refused(&app, "habits_record", json!({ "records": [{ "habit_id": 77, "action": "add" }] })).contains("habits_overview"));
    assert!(refused(&app, "habits_record", json!({ "records": [] })).contains("1 to 30"));
}

#[test]
fn tools_make_and_change_habits() {
    let app = App::test("en", TUESDAY);
    let made = tool(&app, "habits_edit", json!({ "action": "add", "habits": [{ "name": "Read", "goal": 10, "unit": "pages" }, { "name": "Stretch", "freq": { "type": "days", "days": [0, 1, 2, 3, 4] }, "reminders": ["07:30"] }] }));
    assert_eq!((&made["added"][0]["kind"], &made["added"][0]["step"], &made["added"][1]["kind"]), (&json!("amount"), &json!(10), &json!("check")));
    let again = tool(&app, "habits_edit", json!({ "action": "add", "habits": [{ "name": "read" }] }));
    assert_eq!((again["added"].as_array().unwrap().len(), &again["already_there"][0]["name"]), (0, &json!("Read")));
    let changed = tool(&app, "habits_edit", json!({ "action": "update", "habit_id": 1, "set": { "goal": 6 } }));
    assert_eq!((&changed["changed"]["goal"], &changed["habit"]["step"], &changed["habit"]["unit"]), (&json!({ "was": 10, "now": 6 }), &json!(6), &json!("pages")));
    for (args, says) in [
        (json!({ "action": "update", "habit_id": 2, "set": { "goal": 6 } }), "`kind` amount"),
        (json!({ "action": "update", "habit_id": 2, "set": { "kind": "amount" } }), "needs a `goal`"),
        (json!({ "action": "update", "habit_id": 1, "set": { "color": "red" } }), "It takes: name"),
        (json!({ "action": "update", "habit_id": 1, "set": { "freq": { "type": "weekly", "n": 9 } } }), "1 to 6"),
        (json!({ "action": "update", "habit_id": 1 }), "needs `set`"),
        (json!({ "action": "set_week_start", "week_start": "friday" }), "monday or sunday"),
        (json!({ "action": "load_sample" }), "no habits"),
        (json!({ "action": "burn" }), "must be one of: add"),
    ] {
        let said = refused(&app, "habits_edit", args);
        assert!(said.contains(says), "{said}");
    }
    tool(&app, "habits_edit", json!({ "action": "archive", "habit_id": 1 }));
    assert!(refused(&app, "habits_record", json!({ "records": [{ "habit_id": 1, "action": "done" }] })).contains("Restore"));
    tool(&app, "habits_edit", json!({ "action": "restore", "habit_id": 1 }));
    assert_eq!(call(&app, "state", json!({}))["active"], 2);
}

#[test]
fn removes_only_what_the_card_showed() {
    let app = sample();
    let run = |args: &Value, stamp: &Value| tools::call(&app, "habits_edit", args, Some(stamp), false);
    let days = json!({ "action": "clear_record", "records": [{ "habit_id": 1, "date": "2026-12-29" }, { "habit_id": 2, "date": "2026-12-15" }] });
    assert!(refused(&app, "habits_edit", days.clone()).contains("approval"));
    let card = tools::card(&app, "habits_edit", &days, "ko").unwrap();
    assert_eq!(card["rows"][0]["value"], "물 마시기, 2026-12-29: 2잔\n책 읽기, 2026-12-15: 못 했어요, 메모 “야근하고 바로 잠”");
    press(&app, 1, "2026-12-29", "add");
    assert!(run(&days, &card["stamp"]).unwrap_err().1.contains("changed"));
    assert_eq!(rows_amount(&app, 1), 3);
    run(&days, &tools::card(&app, "habits_edit", &days, "en").unwrap()["stamp"]).unwrap();
    assert_eq!(rows_amount(&app, 1), 0);
    assert!(refused(&app, "habits_edit", days).contains("nothing is written"));

    let delete = json!({ "action": "delete", "habit_ids": [5, 5] });
    let card = tools::card(&app, "habits_edit", &delete, "ko").unwrap();
    assert_eq!(card["rows"][0]["value"], "화분 돌보기: 기록 11일");
    run(&delete, &card["stamp"]).unwrap();
    let clear = json!({ "action": "clear_sample" });
    let card = tools::card(&app, "habits_edit", &clear, "ko").unwrap();
    assert_eq!(card["rows"][0], json!({ "label": "습관", "value": "4개" }));
    run(&clear, &card["stamp"]).unwrap();
    assert_eq!(call(&app, "state", json!({}))["active"], 0);
    assert!(tools::card(&app, "habits_edit", &json!({ "action": "archive", "habit_id": 1 }), "ko").is_err());
}

#[test]
fn offers_everything_but_cards_outside_the_app() {
    let app = App::test("en", TUESDAY);
    let server = Server(app.clone());
    let init = server.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } })).unwrap();
    assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
    assert!(server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    assert!(tools::list(true).iter().all(|t| t["ask"].is_null() && !t.to_string().contains("clear_sample")));
    assert_eq!(tools::list(false)[4]["ask"], json!(["clear_record", "delete", "clear_sample"]));
    assert!(server.call("habits_edit", &json!({ "action": "load_sample" }))["isError"].is_null());
    assert_eq!(server.call("habits_edit", &json!({ "action": "clear_sample" }))["isError"], true);
    assert_eq!(server.call("habits_nothing", &json!({}))["isError"], true);
    assert_eq!(server.call("habits_overview", &Value::Null)["content"][0]["text"], "5 habits. 1 of 5 done on 2026-12-29.");
}

#[test]
fn every_change_is_seen() {
    let app = sample();
    let rev = || call(&app, "rev", json!({}))["rev"].as_i64().unwrap();
    let before = rev();
    tool(&app, "habits_record", json!({ "records": [{ "habit_id": 1, "action": "add" }] }));
    assert_eq!(rev(), before + 1);
    tool(&app, "habits_edit", json!({ "action": "set_week_start", "week_start": "sunday" }));
    assert_eq!(rev(), before + 2);
    call(&app, "text.keep", json!({ "text": "x" }));
    assert_eq!(rev(), before + 2);
}

#[test]
fn keeps_records_when_a_habit_is_read_alone() {
    let app = sample();
    let c = app.db().unwrap();
    let k = habits::one(&c, 2).unwrap().unwrap();
    let first: Option<&NaiveDate> = k.life.records.keys().next();
    assert_eq!((k.life.records.len(), first.copied()), (31, day::read("2026-11-25")));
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
