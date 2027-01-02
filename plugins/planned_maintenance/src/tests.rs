use crate::app::{App, METHODS};
use crate::calc::{self, Base, Date, Facts, Interval, Reading, Stay, Unit, Warn};
use crate::find_app_env;
use crate::rpc::{Fault, user};
use chrono::NaiveTime;
use serde_json::{Value, json};
use std::sync::Arc;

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

// ---------- the formulas ----------

fn d(text: &str) -> Date {
    calc::day(text).unwrap_or_else(|| panic!("not a day: {text}"))
}

fn iv(v: Value) -> Vec<Interval> {
    Interval::list(&v).expect("intervals")
}

fn every(n: i64, unit: &str, base: &str) -> Value {
    json!({ "kind": "every", "n": n, "unit": unit, "base": base })
}

fn facts(intervals: &[Interval]) -> Facts<'_> {
    Facts {
        today: d("2026-12-30"),
        intervals,
        start: None,
        base: Base::default(),
        created: d("2026-12-30"),
        created_hours: None,
        moved_on: None,
        moved_hours: None,
        readings: None,
        condition: None,
        stays: &[],
    }
}

fn done(on: &str) -> Base {
    Base { on: Some(d(on)), ..Base::default() }
}

/// Finished on a day, due on another.
fn done_due(on: &str, due: &str) -> Base {
    Base { due: Some(d(due)), ..done(on) }
}

fn on(f: &Facts) -> Option<String> {
    calc::due(f).on.map(|d| d.to_string())
}

fn some(text: &str) -> Option<String> {
    Some(text.into())
}

fn counter(rows: &[(&str, f64)]) -> Vec<Reading> {
    rows.iter().map(|(on, hours)| Reading { on: d(on), hours: *hours }).collect()
}

/// 20 hours a day, 12,240 today.
fn engine() -> Vec<Reading> {
    counter(&[("2026-11-30", 11_640.0), ("2026-12-10", 11_840.0), ("2026-12-20", 12_040.0), ("2026-12-30", 12_240.0)])
}

#[test]
fn the_first_day_is_the_start_or_one_cycle_after_it_was_made() {
    let week = iv(json!([every(7, "day", "done")]));
    assert_eq!(on(&Facts { start: Some(d("2027-01-15")), ..facts(&week) }), some("2027-01-15"));
    assert_eq!(on(&facts(&week)), some("2027-01-06"));
    let late = calc::due(&Facts { start: Some(d("2026-12-01")), ..facts(&week) });
    assert!(late.over && late.on == Some(d("2026-12-01")));
    // The last time it was done wins over the start.
    assert_eq!(on(&Facts { start: Some(d("2026-12-01")), base: done("2026-12-28"), ..facts(&week) }), some("2027-01-04"));
}

#[test]
fn a_cycle_from_the_day_done() {
    for (last, n, unit, next) in [
        ("2026-12-30", 7, "day", "2027-01-06"), ("2026-12-03", 90, "day", "2027-03-03"), ("2027-01-31", 1, "month", "2027-02-28"), ("2028-01-31", 1, "month", "2028-02-29"),
        ("2028-02-29", 1, "year", "2029-02-28"), ("2026-12-30", 2, "week", "2027-01-13"),
    ] {
        let list = iv(json!([every(n, unit, "done")]));
        assert_eq!(on(&Facts { base: done_due(last, last), ..facts(&list) }), some(next), "{last} + {n} {unit}");
    }
}

#[test]
fn a_fixed_cycle_keeps_its_grid() {
    let list = iv(json!([every(30, "day", "fixed")]));
    for (finished, due, next) in [
        ("2026-12-20", "2026-12-01", "2026-12-31"), ("2026-11-28", "2026-12-01", "2026-12-31"), ("2027-02-05", "2026-12-01", "2027-03-01"), ("2026-12-31", "2026-12-31", "2027-01-30"),
    ] {
        let f = Facts { start: Some(d("2026-12-01")), base: done_due(finished, due), ..facts(&list) };
        assert_eq!(on(&f), some(next), "{finished}");
        // Without a start the grid begins one cycle after the day it was made.
        assert_eq!(on(&Facts { start: None, created: d("2026-11-01"), ..f }), some(next), "{finished}, no start");
    }
    let month = iv(json!([every(1, "month", "fixed")]));
    let f = Facts { start: Some(d("2027-01-31")), base: done_due("2027-03-02", "2027-02-28"), ..facts(&month) };
    assert_eq!(on(&f), some("2027-03-31"));
    assert_eq!(on(&Facts { base: done_due("2027-01-31", "2027-01-31"), ..f }), some("2027-02-28"));
    // Only told when it was last done: counted from that day.
    assert_eq!(on(&Facts { base: done("2026-12-10"), ..facts(&list) }), some("2027-01-09"));
}

#[test]
fn days_of_the_year_and_of_the_week() {
    let year = iv(json!([{ "kind": "yearly", "dates": ["09-30", "03-31"] }]));
    assert_eq!(on(&facts(&year)), some("2027-03-31"));
    assert_eq!(on(&Facts { base: done_due("2027-03-31", "2027-03-31"), ..facts(&year) }), some("2027-09-30"));
    // Done early, it does not come up again on the day it was done for.
    assert_eq!(on(&Facts { base: done_due("2027-03-20", "2027-03-31"), ..facts(&year) }), some("2027-09-30"));
    let leap = iv(json!([{ "kind": "yearly", "dates": ["02-29"] }]));
    assert_eq!(on(&facts(&leap)), some("2027-02-28"));
    assert_eq!(on(&Facts { base: done("2027-03-01"), ..facts(&leap) }), some("2028-02-29"));

    let week = iv(json!([{ "kind": "weekday", "days": [1, 4] }]));
    assert_eq!(on(&facts(&week)), some("2026-12-31"));
    let monday = iv(json!([{ "kind": "weekday", "days": [1] }]));
    assert_eq!(on(&Facts { base: done_due("2026-12-28", "2026-12-28"), ..facts(&monday) }), some("2027-01-04"));
}

#[test]
fn running_hours_and_the_day_they_run_out() {
    let list = iv(json!([{ "kind": "hours", "n": 2000 }]));
    let r = engine();
    let base = |hours: f64| Base { hours: Some(hours), ..done("2026-10-01") };
    let f = Facts { readings: Some(&r), base: base(10_500.0), ..facts(&list) };
    let due = calc::due(&f);
    assert_eq!((due.hours, due.left, due.on, due.forecast, due.over), (Some(12_500.0), Some(260.0), Some(d("2027-01-12")), true, false));
    assert_eq!(calc::per_day(&r), Some(20.0));

    let past = calc::due(&Facts { base: base(10_100.0), ..f.clone() });
    assert_eq!((past.left, past.on, past.over), (Some(-140.0), Some(d("2026-12-23")), true));
    let now = calc::due(&Facts { base: base(10_240.0), ..f.clone() });
    assert_eq!((now.left, now.on, now.over), (Some(0.0), Some(d("2026-12-30")), false));

    // Never done: from the value when it was made, else from the first reading.
    assert_eq!(calc::due(&Facts { base: Base::default(), created_hours: Some(12_000.0), ..f.clone() }).hours, Some(14_000.0));
    assert_eq!(calc::due(&Facts { base: Base::default(), ..f.clone() }).hours, Some(13_640.0));

    let one = counter(&[("2026-12-30", 12_240.0)]);
    let still = counter(&[("2026-12-01", 12_240.0), ("2026-12-30", 12_240.0)]);
    let slow = counter(&[("2026-12-01", 12_239.0), ("2026-12-30", 12_240.0)]);
    for (readings, problem) in [(None, "no_counter"), (Some(&one), "need_hours"), (Some(&still), "still"), (Some(&slow), "far")] {
        let got = calc::due(&Facts { readings: readings.map(Vec::as_slice), base: base(10_500.0), ..facts(&list) });
        assert_eq!((got.on, got.problem, got.over), (None, Some(problem), false));
    }
    // Past its hours though no day can be told: late, and nothing else to say.
    let blind = calc::due(&Facts { readings: Some(&one), base: base(10_100.0), ..facts(&list) });
    assert_eq!((blind.on, blind.over, blind.left, blind.problem), (None, true, Some(-140.0), None));
    // Only the last four readings tell the speed.
    let changed = counter(&[("2026-01-01", 0.0), ("2026-11-30", 11_640.0), ("2026-12-10", 11_840.0), ("2026-12-20", 12_040.0), ("2026-12-30", 12_240.0)]);
    assert_eq!(calc::per_day(&changed), Some(20.0));
}

#[test]
fn a_day_ten_years_away_is_still_a_day() {
    let list = iv(json!([{ "kind": "hours", "n": 3650 }]));
    let r = counter(&[("2026-12-20", 0.0), ("2026-12-30", 10.0)]);
    let due = |from: f64| calc::due(&Facts { readings: Some(&r), base: Base { hours: Some(from), ..done("2026-12-20") }, ..facts(&list) });
    assert_eq!(due(10.0).on, Some(calc::plus(d("2026-12-30"), 3650)));
    assert_eq!((due(11.0).on, due(11.0).problem), (None, Some("far")));
}

#[test]
fn the_state_of_the_part_starts_a_cycle() {
    let list = iv(json!([{ "kind": "condition", "at": "bad", "n": 14 }]));
    let f = Facts { condition: Some((2, d("2026-12-28"))), ..facts(&list) };
    assert_eq!(on(&f), some("2027-01-11"));
    assert_eq!(on(&Facts { base: done("2026-12-30"), ..f.clone() }), some("2027-01-13"));
    assert_eq!(on(&Facts { condition: Some((1, d("2026-12-28"))), ..f.clone() }), None);
    assert_eq!(on(&Facts { condition: None, ..f }), None);
    let fair = iv(json!([{ "kind": "condition", "at": "fair", "n": 0 }]));
    assert_eq!(on(&Facts { condition: Some((2, d("2026-12-28"))), ..facts(&fair) }), some("2026-12-28"));
}

#[test]
fn the_last_day_of_the_next_call() {
    let list = iv(json!([{ "kind": "call" }]));
    let stay = |from: &str, to: &str| Stay { id: 1, kind: "call".into(), place: String::new(), start: d(from), end: d(to) };
    let stays = [stay("2026-11-25", "2026-12-02"), stay("2027-01-10", "2027-01-12"), stay("2027-02-01", "2027-02-03")];
    let f = Facts { stays: &stays, base: done("2026-12-01"), ..facts(&list) };
    assert_eq!(on(&f), some("2027-01-12"));
    assert_eq!(on(&Facts { base: Base::default(), ..f.clone() }), some("2027-01-12"));
    // Made while the ship is in: this call still counts.
    assert_eq!(on(&Facts { base: Base::default(), created: d("2026-12-02"), ..f.clone() }), some("2026-12-02"));
    // Done on the day the ship came in: that call is used up.
    assert_eq!(on(&Facts { base: done("2027-01-10"), ..f.clone() }), some("2027-02-03"));
    let left = calc::due(&Facts { today: d("2027-01-13"), ..f.clone() });
    assert!(left.over && left.on == Some(d("2027-01-12")));
    assert_eq!(calc::due(&Facts { stays: &[], ..f }).problem, Some("no_call"));
}

#[test]
fn once_ends_and_the_earliest_of_several_counts() {
    let once = iv(json!([{ "kind": "once", "on": "2027-02-10" }]));
    assert_eq!(on(&facts(&once)), some("2027-02-10"));
    let over = calc::due(&Facts { base: done_due("2027-02-09", "2027-02-10"), ..facts(&once) });
    assert_eq!((over.on, over.ended, over.problem), (None, true, Some("ended")));

    let r = engine();
    let both = iv(json!([every(90, "day", "done"), { "kind": "hours", "n": 2000 }]));
    let f = Facts { base: Base { hours: Some(10_500.0), ..done("2026-12-03") }, ..facts(&both) };
    assert_eq!(on(&Facts { readings: Some(&r), ..f.clone() }), some("2027-01-12"));
    // Without a counter only the days are left.
    assert_eq!(on(&f), some("2027-03-03"));

    let mixed = iv(json!([{ "kind": "once", "on": "2027-01-02" }, every(7, "day", "done")]));
    assert_eq!(on(&Facts { base: done("2026-12-30"), ..facts(&mixed) }), some("2027-01-02"));
    let after = calc::due(&Facts { base: done_due("2027-01-02", "2027-01-02"), ..facts(&mixed) });
    assert_eq!((after.on, after.ended), (Some(d("2027-01-09")), false));
    let none = calc::due(&facts(&[]));
    assert_eq!((none.on, none.ended, none.problem), (None, false, None));
}

#[test]
fn when_a_job_counts_as_coming_up() {
    let list = iv(json!([{ "kind": "once", "on": "2027-01-02" }]));
    let near = |today: &str, n: f64, unit: Option<Unit>| calc::soon(&calc::due(&Facts { today: d(today), ..facts(&list) }), Warn { n, unit }, d(today));
    assert_eq!([near("2026-12-29", 3.0, Some(Unit::Day)), near("2026-12-30", 3.0, Some(Unit::Day))], [false, true]);
    assert_eq!([near("2027-01-01", 0.0, Some(Unit::Day)), near("2027-01-02", 0.0, Some(Unit::Day)), near("2027-01-03", 0.0, Some(Unit::Day))], [false, true, false]);
    let march = iv(json!([{ "kind": "once", "on": "2027-03-31" }]));
    let month = |today: &str| calc::soon(&calc::due(&Facts { today: d(today), ..facts(&march) }), Warn { n: 1.0, unit: Some(Unit::Month) }, d(today));
    assert_eq!([month("2027-02-27"), month("2027-02-28")], [false, true]);

    let (hours, r) = (iv(json!([{ "kind": "hours", "n": 2000 }])), engine());
    let due = calc::due(&Facts { readings: Some(&r), base: Base { hours: Some(10_500.0), ..done("2026-10-01") }, ..facts(&hours) });
    assert_eq!([259.9, 260.0].map(|n| calc::soon(&due, Warn { n, unit: None }, d("2026-12-30"))), [false, true]);
}

#[test]
fn a_moved_day_is_for_this_time_only() {
    let week = iv(json!([every(7, "day", "done")]));
    let f = Facts { base: done("2026-12-21"), moved_on: Some(d("2027-01-10")), ..facts(&week) };
    let due = calc::due(&f);
    assert_eq!((due.on, due.planned, due.over), (Some(d("2027-01-10")), Some(d("2026-12-28")), false));
    let over = |today: &str| calc::due(&Facts { today: d(today), ..f.clone() }).over;
    assert_eq!([over("2027-01-10"), over("2027-01-11")], [false, true]);
    assert_eq!(on(&Facts { base: done_due("2027-01-09", "2026-12-28"), moved_on: None, ..f }), some("2027-01-16"));
}

#[test]
fn how_often_a_job_comes_up() {
    let until = d("2027-01-31");
    let days = |f: &Facts| calc::ahead(f, until, 100).iter().map(|d| d.to_string()).collect::<Vec<_>>();
    let week = iv(json!([every(7, "day", "done")]));
    assert_eq!(days(&Facts { base: done_due("2026-12-30", "2026-12-30"), ..facts(&week) }), ["2027-01-06", "2027-01-13", "2027-01-20", "2027-01-27"]);
    // Late: once today, and then on.
    assert_eq!(days(&Facts { base: done("2026-12-01"), ..facts(&week) })[..2], ["2026-12-30", "2027-01-06"]);
    let bad = iv(json!([{ "kind": "condition", "at": "bad", "n": 3 }]));
    assert_eq!(days(&Facts { condition: Some((2, d("2026-12-30"))), ..facts(&bad) }), ["2027-01-02"]);
    let (hours, r) = (iv(json!([{ "kind": "hours", "n": 200 }])), engine());
    let f = Facts { readings: Some(&r), base: Base { hours: Some(12_240.0), ..done("2026-12-30") }, ..facts(&hours) };
    assert_eq!(days(&f), ["2027-01-09", "2027-01-19", "2027-01-29"]);
}

#[test]
fn weeks_of_a_month_and_their_colors() {
    let week = |day| calc::week(d(&format!("2027-01-{day:02}")));
    assert_eq!([1, 7, 8, 14, 15, 21, 22, 31].map(week), [0, 0, 1, 1, 2, 2, 3, 3]);
    assert_eq!([0, 3, 4, 5, 6].map(|n| calc::week_color(n, 96)), ["gray", "gray", "orange", "orange", "red"]);
    assert_eq!([2, 3, 5].map(|n| calc::week_color(n, 12)), ["gray", "orange", "red"]);
}

#[test]
fn teams_against_their_average() {
    assert_eq!(calc::team_colors(&[477.0, 338.0, 323.0, 198.0, 147.0]), ["red", "red", "red", "orange", "blue"]);
    assert_eq!(calc::team_colors(&[0.0, 0.0]), ["blue", "blue"]);
    assert!(calc::team_colors(&[]).is_empty());
}

#[test]
fn arrows_against_a_week_ago() {
    assert_eq!([calc::arrow(14, Some(11)), calc::arrow(11, Some(14)), calc::arrow(3, Some(3)), calc::arrow(3, None)], ["up", "down", "", ""]);
}

#[test]
fn running_hours_by_month() {
    let r = counter(&[("2026-11-20", 11_400.0), ("2026-12-10", 11_800.0), ("2026-12-30", 12_240.0)]);
    let months = calc::monthly(&r, 2026).unwrap();
    assert_eq!((months[9], months[10], months[11]), (None, Some(200.0), Some(640.0)));
    assert_eq!(calc::monthly(&r, 2027).unwrap(), vec![None; 12]);
    // A month between two readings is counted, also when it has none of its own.
    let gap = counter(&[("2026-01-31", 100.0), ("2026-04-30", 189.0)]);
    let months = calc::monthly(&gap, 2026).unwrap();
    assert_eq!((months[1].is_some(), months[2].is_some(), months[4]), (true, true, None));
    assert_eq!(calc::monthly(&r[..1], 2026), None);
}

#[test]
fn cycles_that_cannot_be() {
    for wrong in [
        every(0, "day", "done"), every(1001, "day", "done"), json!({ "kind": "every", "n": 1.5, "unit": "day" }), json!({ "kind": "hours", "n": 0 }), json!({ "kind": "hours", "n": 1_000_001 }),
        json!({ "kind": "yearly", "dates": ["02-30"] }), json!({ "kind": "yearly", "dates": [] }), json!({ "kind": "weekday", "days": [8] }), json!({ "kind": "condition", "at": "good", "n": 1 }), json!({ "kind": "x" }),
    ] {
        assert_eq!(Interval::read(&wrong), None, "{wrong}");
    }
    let one = every(1, "day", "done");
    assert!(Interval::list(&json!([one, one, one, one])).is_some() && Interval::list(&json!([one, one, one, one, one])).is_none());
    assert!(Interval::read(&json!({ "kind": "condition", "at": "bad", "n": 0 })).is_some() && Interval::read(&json!({ "kind": "hours", "n": 0.1 })).is_some());
}

// ---------- with what is saved ----------

struct Ship {
    app: Arc<App>,
    id: i64,
    engine: i64,
    piston: i64,
}

impl std::ops::Deref for Ship {
    type Target = App;
    fn deref(&self) -> &App {
        &self.app
    }
}

fn say(app: &App, name: &str, args: Value) -> Value {
    app.call(name, &args).unwrap_or_else(|e| panic!("{name} {args}: {e:?}"))
}

fn fails(app: &App, name: &str, args: Value) -> Fault {
    app.call(name, &args).expect_err(name)
}

/// What stands in the way, as `error field`.
fn bad(app: &App, name: &str, args: Value) -> String {
    let out = say(app, name, args);
    let line = &out["bad"][0];
    assert!(line.is_object(), "{name}: {out}");
    format!("{} {}", line["error"].as_str().unwrap_or_default(), line["field"].as_str().unwrap_or("-"))
}

fn num(v: &Value) -> i64 {
    v.as_i64().unwrap_or_else(|| panic!("not a number: {v}"))
}

fn go(app: &App, today: &str) {
    app.set_now(d(today), NaiveTime::from_hms_opt(12, 0, 0).unwrap());
}

fn counted(app: &App, sql: &str) -> i64 {
    crate::db::count(&app.db().unwrap(), sql, []).unwrap()
}

/// One vessel with an engine that counts and a piston below it.
fn ship() -> Ship {
    let app = App::test("ko");
    let id = num(&say(&app, "vessel.save", json!({ "set": { "name": "가", "kind": "bulk" } }))["id"]);
    let engine = num(&say(&app, "part.save", json!({ "set": { "vessel": id, "name": "엔진", "counter": true } }))["id"]);
    let piston = num(&say(&app, "part.save", json!({ "set": { "vessel": id, "parent": engine, "name": "피스톤" } }))["id"]);
    Ship { app, id, engine, piston }
}

impl Ship {
    fn job(&self, part: i64, intervals: Value, more: Value) -> i64 {
        let mut set = json!({ "component": part, "name": "점검", "intervals": intervals });
        set.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let def = num(&say(self, "def.save", json!({ "set": set }))["id"]);
        num(&say(self, "def.get", json!({ "id": def }))["job_list"][0]["id"])
    }

    /// Told that it was last done on a day.
    fn told(&self, job: i64, last: &str) {
        self.set(job, json!({ "last_on": last }));
    }

    fn set(&self, job: i64, set: Value) {
        let out = say(self, "job.save", json!({ "id": job, "set": set }));
        assert!(out["rev"].is_i64(), "{out}");
    }

    fn get(&self, job: i64) -> Value {
        say(self, "job.get", json!({ "id": job }))
    }

    /// Due day and state.
    fn due(&self, job: i64) -> String {
        let j = self.get(job);
        format!("{} {}", j["due"].as_str().unwrap_or("-"), j["state"].as_str().unwrap())
    }

    fn finish(&self, job: i64, on: &str) -> Value {
        let out = say(self, "complete", json!({ "rows": [{ "id": job, "done_on": on }] }));
        assert!(out["saved"].is_array(), "{out}");
        out["saved"][0].clone()
    }
}

#[test]
fn every_method_is_answered() {
    let app = App::test("ko");
    for name in METHODS.iter().filter(|m| !m.starts_with("read.") && !m.starts_with("file.")) {
        if let Err(Fault(code, why)) = app.call(name, &json!({})) {
            assert_eq!(code, crate::rpc::USER_ERROR, "{name}: {why}");
        }
    }
    assert_eq!(app.call("nothing", &json!({})).unwrap_err().0, crate::rpc::NOT_FOUND);
}

#[test]
fn ranks_come_with_the_words_of_the_language() {
    let app = App::test("ko");
    let state = say(&app, "state", json!({}));
    let ranks: Vec<_> = state["ranks"].as_array().unwrap().iter().map(|r| (r["abbr"].as_str().unwrap(), r["name"].as_str().unwrap())).collect();
    assert_eq!((ranks.len(), ranks[0], ranks[8]), (9, ("MAS", "선장"), ("ETO", "전기사")));
    assert_eq!(state["settings"], json!({ "me": "나", "approve_moves": true, "max_moves": 3, "currency": "KRW", "notify": true, "notify_at": "09:00" }));
    assert_eq!(counted(&app, "SELECT count(*) FROM ranks WHERE name <> ''"), 0);
    for (lang, currency) in [("ja", "JPY"), ("zh-Hans", "CNY"), ("es", "EUR"), ("fr", "EUR"), ("pt-BR", "BRL"), ("en", "USD")] {
        assert_eq!(say(&App::test(lang), "state", json!({}))["settings"]["currency"], currency);
    }
}

#[test]
fn a_rank_in_use_stays() {
    let s = ship();
    let ranks = say(&s, "state", json!({}))["ranks"].as_array().unwrap().clone();
    s.job(s.piston, json!([]), json!({ "rank": ranks[8]["id"] }));
    let error = fails(&s, "ranks.save", json!({ "rows": ranks[..8] }));
    assert_eq!(error, user("error.rank_used"));
    let mut rows = ranks[1..].to_vec();
    rows[7]["name"] = json!("전기 담당");
    rows.push(json!({ "name": "조리장", "abbr": "" }));
    say(&s, "ranks.save", json!({ "rows": rows }));
    let now = say(&s, "state", json!({}))["ranks"].clone();
    assert_eq!((now.as_array().unwrap().len(), &now[7]["name"], &now[7]["used"], &now[8]["abbr"]), (9, &json!("전기 담당"), &json!(true), &json!("조리장")));
    // Untouched names still follow the language.
    assert_eq!(counted(&s, "SELECT count(*) FROM ranks WHERE name <> ''"), 2);
    let depts = say(&s, "state", json!({}))["depts"].as_array().unwrap().clone();
    assert_eq!(fails(&s, "depts.save", json!({ "rows": depts[..1] })), user("error.dept_used"));
}

#[test]
fn a_day_that_cannot_be_the_day_done() {
    let s = ship();
    let job = s.job(s.piston, json!([every(7, "day", "done")]), json!({ "start_on": "2026-12-10" }));
    let try_on = |on: &str| bad(&s, "complete", json!({ "rows": [{ "id": job, "done_on": on }] }));
    assert_eq!([try_on("2026-12-31"), try_on("2026-12-09")], ["bad.future done_on", "bad.before_start done_on"]);
    assert_eq!(bad(&s, "complete", json!({ "rows": [{ "id": job, "done_on": "2026-12-10" }, { "id": job, "done_on": "2026-12-11" }] })), "bad.duplicate -");
    assert_eq!(bad(&s, "complete", json!({ "rows": [{ "id": job, "done_on": "2026-12-10", "cost": -1 }] })), "bad.negative cost");
    assert_eq!(counted(&s, "SELECT count(*) FROM completions"), 0);

    s.finish(job, "2026-12-20");
    assert_eq!(s.due(job), "2026-12-27 overdue");
    let p = say(&s, "complete.preview", json!({ "id": job, "done_on": "2026-12-15" }));
    assert_eq!((&p["late_entry"], &p["due"], &p["problem"]), (&json!(true), &json!("2026-12-27"), &Value::Null));
    assert_eq!(s.finish(job, "2026-12-15")["late_entry"], true);
    assert_eq!(s.due(job), "2026-12-27 overdue");
    let rows = say(&s, "history.list", json!({}))["rows"].clone();
    assert_eq!((&rows[0]["done_on"], &rows[0]["late"], &rows[0]["latest"]), (&json!("2026-12-20"), &json!(10), &json!(true)));
    assert_eq!((&rows[1]["late_entry"], &rows[1]["latest"]), (&json!(true), &json!(false)));
    // The answer before saving is the answer after it.
    let p = say(&s, "complete.preview", json!({ "id": job, "done_on": "2026-12-30" }));
    assert_eq!((&p["due"], &s.finish(job, "2026-12-30")["next"]["due"]), (&json!("2027-01-06"), &json!("2027-01-06")));
}

#[test]
fn a_finish_with_running_hours() {
    let s = ship();
    let job = s.job(s.piston, json!([{ "kind": "hours", "n": 2000 }]), json!({}));
    assert_eq!(s.get(job)["problem"], "need_hours");
    say(&s, "hours.save", json!({ "rows": [{ "component": s.engine, "on": "2026-11-30", "hours": 11640 }, { "component": s.engine, "on": "2026-12-20", "hours": 12040 }] }));
    let with = |on: &str, hours: Value| json!({ "rows": [{ "id": job, "done_on": on, "done_hours": hours }] });
    assert_eq!(bad(&s, "complete", with("2026-12-10", Value::Null)), "bad.need_hours done_hours");
    let out = say(&s, "complete", with("2026-12-10", json!(12041)));
    assert_eq!((&out["bad"][0]["error"], &out["bad"][0]["vars"]), (&json!("bad.hours_range"), &json!({ "min": 11640, "max": 12040 })));
    assert_eq!(bad(&s, "complete", with("2026-12-30", json!(12000))), "bad.hours_low done_hours");
    assert_eq!(bad(&s, "complete", with("2026-11-20", json!(12000))), "bad.hours_high done_hours");
    assert_eq!(bad(&s, "complete", with("2026-12-30", json!(-1))), "bad.negative done_hours");
    assert_eq!(bad(&s, "complete", with("2026-12-30", json!(99_999_999_999_i64))), "bad.too_big done_hours");

    // The value of the piston is the counter of the engine, and the day gets its reading.
    let done = say(&s, "complete", with("2026-12-30", json!(12240.04)));
    assert_eq!(done["saved"][0]["next"]["due_hours"], 14240);
    let rows = say(&s, "hours.get", json!({ "component": s.engine }))["rows"].clone();
    assert_eq!((&rows[0]["hours"], &rows[0]["more"], &rows[0]["per_day"]), (&json!(12240), &json!(200), &json!(20)));

    // Taking it back takes the reading too, unless one came after it.
    let id = done["saved"][0]["completion"].clone();
    say(&s, "completion.undo", json!({ "id": id }));
    assert_eq!(counted(&s, "SELECT count(*) FROM readings"), 2);
    let again = say(&s, "complete", with("2026-12-28", json!(12200)));
    say(&s, "hours.save", json!({ "rows": [{ "component": s.engine, "on": "2026-12-30", "hours": 12240 }] }));
    say(&s, "completion.undo", json!({ "id": again["saved"][0]["completion"] }));
    assert_eq!(counted(&s, "SELECT count(*) FROM readings"), 4);
}

#[test]
fn values_a_counter_cannot_show() {
    let s = ship();
    let save = |on: &str, hours: f64| json!({ "rows": [{ "component": s.engine, "on": on, "hours": hours }] });
    say(&s, "hours.save", save("2026-12-01", 1000.0));
    say(&s, "hours.save", save("2026-12-20", 1200.0));
    assert_eq!(bad(&s, "hours.save", save("2026-12-31", 1300.0)), "bad.future on");
    assert_eq!(bad(&s, "hours.save", save("2026-12-30", -1.0)), "bad.negative hours");
    assert_eq!(bad(&s, "hours.save", save("2026-12-30", 99_999_999_999.0)), "bad.too_big hours");
    assert_eq!(bad(&s, "hours.save", save("2026-12-30", 1199.9)), "bad.hours_low hours");
    assert_eq!(bad(&s, "hours.save", save("2026-11-30", 1000.1)), "bad.hours_high hours");
    assert_eq!(bad(&s, "hours.save", save("2026-12-10", 1200.1)), "bad.hours_range hours");
    // The same day is written over, against the days around it only.
    assert_eq!(say(&s, "hours.save", save("2026-12-20", 1100.0)), json!({ "saved": 1, "fast": [] }));
    // A counter that stood still is fine.
    assert_eq!(say(&s, "hours.check", save("2026-12-30", 1100.0))["bad"], json!([]));
    // 24 hours a day is as fast as it goes. Faster is told and saved.
    assert_eq!(say(&s, "hours.check", save("2026-12-30", 1340.0)), json!({ "bad": [], "fast": [] }));
    assert_eq!(say(&s, "hours.check", save("2026-12-30", 1340.1))["fast"], json!([s.engine]));
    assert_eq!(counted(&s, "SELECT count(*) FROM readings"), 2);
    assert_eq!(say(&s, "hours.save", save("2026-12-30", 1500.0))["fast"], json!([s.engine]));
    // Rows of one call are held against each other.
    let two = json!({ "rows": [{ "component": s.engine, "on": "2026-12-22", "hours": 1200 }, { "component": s.engine, "on": "2026-12-24", "hours": 1190 }] });
    assert_eq!((bad(&s, "hours.save", two.clone()).as_str(), num(&say(&s, "hours.check", two)["bad"][0]["i"])), ("bad.hours_range hours", 1));
    assert_eq!(bad(&s, "hours.save", json!({ "rows": [{ "component": s.job_less_part(), "on": "2026-12-30", "hours": 1 }] })), "due.no_counter hours");
}

impl Ship {
    fn job_less_part(&self) -> i64 {
        num(&say(self, "part.save", json!({ "set": { "vessel": self.id, "name": "갑판" } }))["id"])
    }
}

#[test]
fn deleting_a_reading_takes_the_later_ones_but_not_the_history() {
    let s = ship();
    let rows = [("2026-12-01", 100), ("2026-12-10", 200), ("2026-12-20", 300)].map(|(on, h)| json!({ "component": s.engine, "on": on, "hours": h }));
    say(&s, "hours.save", json!({ "rows": rows }));
    let job = s.job(s.engine, json!([{ "kind": "hours", "n": 500 }]), json!({}));
    say(&s, "complete", json!({ "rows": [{ "id": job, "done_on": "2026-12-20", "done_hours": 300 }] }));
    let second = say(&s, "hours.get", json!({ "component": s.engine }))["rows"][1]["id"].clone();
    assert_eq!(say(&s, "delete.preview", json!({ "what": "hours", "id": second }))["readings"], 2);
    assert_eq!(say(&s, "hours.delete", json!({ "id": second })), json!({ "n": 2 }));
    assert_eq!(counted(&s, "SELECT count(*) FROM readings"), 1);
    assert_eq!((&s.get(job)["history"][0]["done_hours"], &s.get(job)["due_hours"]), (&json!(300), &json!(800)));
    assert_eq!(say(&s, "hours.delete", json!({ "id": second })), json!({ "gone": true }));
}

#[test]
fn taking_a_finish_back_restores_the_job() {
    let s = ship();
    say(&s, "settings.save", json!({ "set": { "approve_moves": false } }));
    let job = s.job(s.piston, json!([every(7, "day", "fixed")]), json!({}));
    s.told(job, "2026-12-20");
    s.set(job, json!({ "visit_on": "2027-01-03", "visit_days": 2, "visit_ok": true, "vendor": "업체" }));
    say(&s, "move.ask", json!({ "rows": [{ "id": job, "on": "2027-01-04", "reason": "부품" }] }));
    let was = s.get(job);
    assert_eq!((&was["due"], &was["moves"], &was["move"]), (&json!("2027-01-04"), &json!(1), &json!("ok")));

    let first = s.finish(job, "2026-12-28")["completion"].clone();
    let after = s.get(job);
    // Counted from the day before the move, on the grid of the day it was last done.
    assert_eq!((&after["due"], &after["moves"], &after["move"], &after["visit_on"], &after["vendor"]), (&json!("2027-01-03"), &json!(0), &Value::Null, &Value::Null, &json!("업체")));
    let second = s.finish(job, "2026-12-30")["completion"].clone();
    assert_eq!(bad(&s, "completion.undo", json!({ "id": first })), "bad.not_latest -");
    say(&s, "completion.undo", json!({ "id": second }));
    say(&s, "completion.undo", json!({ "id": first }));
    let mut now = s.get(job);
    now["rev"] = was["rev"].clone();
    assert_eq!(now, was);
    assert_eq!(say(&s, "completion.undo", json!({ "id": first })), json!({ "gone": true }));
}

#[test]
fn a_finish_that_waits_for_approval() {
    let s = ship();
    let job = s.job(s.piston, json!([every(7, "day", "done")]), json!({ "flags": { "approval": true } }));
    s.told(job, "2026-12-10");
    assert_eq!(s.due(job), "2026-12-17 overdue");
    say(&s, "move.ask", json!({ "rows": [{ "id": job, "on": "2027-01-05", "reason": "부품" }] }));
    let done = s.finish(job, "2026-12-20");
    assert_eq!((&done["approval"], &done["next"]["due"]), (&json!("wait"), &json!("2026-12-27")));
    // The move that was asked for is closed, and the job is not late meanwhile.
    assert_eq!((&s.get(job)["state"], &s.get(job)["move_list"][0]["state"]), (&json!("waiting"), &json!("cancel")));
    assert_eq!(say(&s, "state", json!({}))["vessels"][0]["overdue"], 0);
    assert_eq!(bad(&s, "complete", json!({ "rows": [{ "id": job, "done_on": "2026-12-30" }] })), "bad.waiting -");
    assert_eq!(bad(&s, "move.ask", json!({ "rows": [{ "id": job, "on": "2027-01-05", "reason": "부품" }] })), "bad.waiting -");

    assert_eq!(fails(&s, "completion.back", json!({ "id": done["completion"], "reason": " " })), user("error.reason"));
    say(&s, "completion.back", json!({ "id": done["completion"], "reason": "사진이 없어요" }));
    assert_eq!(s.due(job), "2026-12-17 overdue");
    assert_eq!((&s.get(job)["returned"]["id"], &s.get(job)["returned"]["reason"]), (&done["completion"], &json!("사진이 없어요")));
    let back = say(&s, "completion.get", json!({ "id": done["completion"] }));
    assert_eq!((&back["approval"], &back["back_reason"], &back["latest"], &back["late"]), (&json!("back"), &json!("사진이 없어요"), &json!(false), &json!(0)));

    // Approved late, it still counts from the day it was done.
    let again = s.finish(job, "2026-12-20");
    assert_eq!(s.get(job)["returned"], Value::Null);
    assert_eq!(say(&s, "completion.approve", json!({ "ids": [again["completion"]] })), json!({ "n": 1 }));
    assert_eq!((s.due(job).as_str(), &s.get(job)["days"]), ("2026-12-27 overdue", &json!(-3)));
    let rev = say(&s, "rev", json!({}));
    assert_eq!(bad(&s, "completion.approve", json!({ "ids": [again["completion"]] })), "bad.already -");
    assert_eq!(bad(&s, "completion.back", json!({ "id": again["completion"], "reason": "x" })), "bad.already -");
    assert_eq!(say(&s, "rev", json!({})), rev);
    say(&s, "completion.undo", json!({ "id": again["completion"] }));
    assert_eq!(s.due(job), "2026-12-17 overdue");
}

#[test]
fn asking_for_another_day() {
    let s = ship();
    let job = s.job(s.piston, json!([every(7, "day", "done")]), json!({}));
    s.told(job, "2026-12-21");
    let ask = |on: &str| json!({ "rows": [{ "id": job, "on": on, "reason": "부품" }] });
    assert_eq!(fails(&s, "move.ask", json!({ "rows": [{ "id": job, "on": "2027-01-10" }] })), user("error.reason"));
    assert_eq!(bad(&s, "move.ask", ask("2026-12-29")), "bad.move_past on");
    let id = say(&s, "move.ask", ask("2027-01-10"))["moved"][0]["id"].clone();
    // Not moved until it is approved, but counted as moving.
    assert_eq!((s.due(job).as_str(), &say(&s, "state", json!({}))["vessels"][0]["moved"]), ("2026-12-28 overdue", &json!(1)));
    assert_eq!(bad(&s, "move.ask", ask("2027-01-11")), "bad.move_waiting -");
    say(&s, "move.decide", json!({ "id": id, "how": "no" }));
    assert_eq!((s.due(job).as_str(), &s.get(job)["moves"]), ("2026-12-28 overdue", &json!(0)));
    assert_eq!(bad(&s, "move.decide", json!({ "id": id, "how": "ok" })), "bad.already -");
    for (n, on) in ["2026-12-30", "2027-01-11", "2027-01-12"].iter().enumerate() {
        assert_eq!(say(&s, "move.preview", json!({ "id": job }))["nth"], n + 1);
        let id = say(&s, "move.ask", ask(on))["moved"][0]["id"].clone();
        say(&s, "move.decide", if n == 2 { json!({ "id": id, "how": "other", "on": "2027-01-15" }) } else { json!({ "id": id, "how": "ok" }) });
    }
    assert_eq!(s.due(job), "2027-01-15 planned");
    let full = say(&s, "move.ask", ask("2027-01-16"));
    assert_eq!((&full["bad"][0]["error"], &full["bad"][0]["vars"]), (&json!("bad.moves_full"), &json!({ "max": 3 })));
    say(&s, "settings.save", json!({ "set": { "max_moves": null } }));
    assert!(say(&s, "move.ask", ask("2027-01-16"))["moved"].is_array());

    // The example: due 12-28, moved, done on 1-09, a week from the day done.
    go(&s, "2027-01-09");
    s.finish(job, "2027-01-09");
    assert_eq!((s.due(job).as_str(), &s.get(job)["moves"]), ("2027-01-16 soon", &json!(0)));
    let none = s.job(s.piston, json!([]), json!({}));
    assert_eq!(bad(&s, "move.ask", json!({ "rows": [{ "id": none, "on": "2027-01-10", "reason": "x" }] })), "bad.no_due -");
}

#[test]
fn a_fixed_cycle_forgets_the_move() {
    let s = ship();
    say(&s, "settings.save", json!({ "set": { "approve_moves": false } }));
    let job = s.job(s.piston, json!([every(30, "day", "fixed")]), json!({ "start_on": "2026-12-01" }));
    say(&s, "move.ask", json!({ "rows": [{ "id": job, "on": "2027-01-10", "reason": "부품" }] }));
    go(&s, "2027-01-05");
    s.finish(job, "2026-12-20");
    assert_eq!(s.due(job), "2026-12-31 overdue");
}

#[test]
fn a_job_of_hours_moves_by_hours() {
    let s = ship();
    say(&s, "settings.save", json!({ "set": { "approve_moves": false } }));
    say(&s, "hours.save", json!({ "rows": [{ "component": s.engine, "on": "2026-12-20", "hours": 1000 }, { "component": s.engine, "on": "2026-12-30", "hours": 1200 }] }));
    let job = s.job(s.piston, json!([{ "kind": "hours", "n": 100 }]), json!({}));
    assert_eq!(say(&s, "move.preview", json!({ "id": job })), json!({ "from_on": "2027-01-04", "from_hours": 1300, "by_hours": true, "nth": 1, "max": 3 }));
    let ask = |hours: f64| json!({ "rows": [{ "id": job, "hours": hours, "reason": "부품" }] });
    assert_eq!(bad(&s, "move.ask", ask(1199.0)), "bad.hours_low hours");
    say(&s, "move.ask", ask(1400.0));
    assert_eq!((&s.get(job)["due_hours"], s.due(job).as_str()), (&json!(1400), "2027-01-09 planned"));
    let why = s.get(job)["why"].clone();
    assert_eq!(why[1], json!({ "kind": "moved_hours", "from": 1300, "to": 1400 }));
    let days = s.job(s.piston, json!([every(7, "day", "done")]), json!({}));
    assert_eq!(fails(&s, "move.ask", json!({ "rows": [{ "id": days, "hours": 1400, "reason": "x" }] })), user("error.date"));
}

#[test]
fn another_cycle_counts_at_once_and_keeps_the_move() {
    let s = ship();
    let job = s.job(s.piston, json!([every(7, "day", "done")]), json!({}));
    s.told(job, "2026-12-29");
    let def = s.get(job)["definition"].clone();
    let save = |intervals: Value| say(&s, "def.save", json!({ "id": def, "set": { "intervals": intervals } }));
    save(json!([every(1, "month", "done")]));
    assert_eq!(s.due(job), "2027-01-29 planned");
    say(&s, "settings.save", json!({ "set": { "approve_moves": false } }));
    say(&s, "move.ask", json!({ "rows": [{ "id": job, "on": "2027-01-20", "reason": "부품" }] }));
    save(json!([every(1, "week", "done")]));
    assert_eq!(s.due(job), "2027-01-20 planned");

    // Once is over when it is done. Another day brings it back.
    save(json!([{ "kind": "once", "on": "2026-12-30" }]));
    assert_eq!(s.finish(job, "2026-12-30")["next"]["ended"], true);
    assert_eq!(say(&s, "jobs.list", json!({}))["total"], 0);
    assert_eq!(say(&s, "history.list", json!({}))["total"], 1);
    assert_eq!(bad(&s, "complete", json!({ "rows": [{ "id": job, "done_on": "2026-12-30" }] })), "bad.already -");
    save(json!([{ "kind": "once", "on": "2027-02-10" }]));
    assert_eq!(s.due(job), "2027-02-10 planned");
}

#[test]
fn correcting_a_finish() {
    let s = ship();
    let job = s.job(s.piston, json!([every(7, "day", "done")]), json!({}));
    let first = s.finish(job, "2026-12-20")["completion"].clone();
    let second = s.finish(job, "2026-12-28")["completion"].clone();
    let edit = |id: &Value, set: Value| json!({ "id": id, "rev": 1, "set": set, "force": true });
    assert_eq!(bad(&s, "completion.edit", edit(&first, json!({ "done_on": "2026-12-21" }))), "bad.not_latest done_on");
    assert_eq!(bad(&s, "completion.edit", edit(&second, json!({ "done_on": "2026-12-19" }))), "bad.not_latest done_on");
    assert_eq!(bad(&s, "completion.edit", edit(&second, json!({ "done_on": "2026-12-31" }))), "bad.future done_on");
    say(&s, "completion.edit", edit(&second, json!({ "done_on": "2026-12-25", "memo": "패킹", "condition": "bad", "cost": 1200 })));
    assert_eq!(s.due(job), "2027-01-01 soon");
    assert_eq!(say(&s, "part.get", json!({ "id": s.piston }))["condition"], "bad");
    say(&s, "completion.edit", edit(&first, json!({ "memo": "옛 기록" })));
    // Fields that were left out keep what they were.
    let row = say(&s, "completion.get", json!({ "id": second }));
    assert_eq!((&row["memo"], &row["cost"], &row["by"]), (&json!("패킹"), &json!(1200), &json!("나")));
    say(&s, "completion.undo", json!({ "id": second }));
    assert_eq!((s.due(job).as_str(), &say(&s, "part.get", json!({ "id": s.piston }))["condition"]), ("2026-12-27 overdue", &json!("")));
}

#[test]
fn what_goes_with_a_part() {
    let s = ship();
    let job = s.job(s.piston, json!([every(7, "day", "done")]), json!({ "flags": { "approval": true } }));
    s.finish(job, "2026-12-30");
    say(&s, "comment.add", json!({ "job": job, "text": "글" }));
    say(&s, "hours.save", json!({ "rows": [{ "component": s.engine, "on": "2026-12-30", "hours": 1 }] }));
    let counts = json!({ "parts": 2, "jobs": 1, "history": 1, "readings": 1 });
    assert_eq!(say(&s, "delete.preview", json!({ "what": "part", "id": s.engine })), counts);
    assert_eq!(say(&s, "delete.preview", json!({ "what": "vessel", "id": s.id })), counts);
    say(&s, "part.delete", json!({ "id": s.engine }));
    let left = |table: &str| counted(&s, &format!("SELECT count(*) FROM {table}"));
    assert_eq!(["components", "definitions", "jobs", "comments", "readings", "completions"].map(left), [0, 0, 0, 0, 0, 1]);
    // The history keeps its names, and nothing waits for approval any more.
    let row = say(&s, "history.list", json!({ "vessel": s.id }))["rows"][0].clone();
    assert_eq!((&row["name"], &row["component_name"], &row["path"], &row["job"], &row["approval"]), (&json!("점검"), &json!("피스톤"), &json!(["엔진"]), &Value::Null, &json!("none")));
    assert_eq!(say(&s, "part.delete", json!({ "id": s.engine })), json!({ "gone": true }));
    say(&s, "vessel.delete", json!({ "id": s.id }));
    assert_eq!((left("completions"), left("daily")), (0, 0));
}

#[test]
fn two_people_at_the_same_thing() {
    let s = ship();
    let save = |rev: i64, set: Value, force: bool| say(&s, "part.save", json!({ "id": s.engine, "rev": rev, "set": set, "force": force }));
    assert_eq!(save(1, json!({ "maker": "가" }), false), json!({ "id": s.engine, "rev": 2 }));
    let clash = save(1, json!({ "location": "나", "maker": "다" }), false);
    assert_eq!(clash, json!({ "conflict": { "rev": 2, "now": { "location": "", "maker": "가" } } }));
    // Mine over theirs, but only where I wrote.
    save(1, json!({ "location": "나" }), true);
    let p = say(&s, "part.get", json!({ "id": s.engine }));
    assert_eq!((&p["maker"], &p["location"], &p["rev"]), (&json!("가"), &json!("나"), &json!(3)));

    let job = s.job(s.piston, json!([every(7, "day", "done")]), json!({}));
    let def = s.get(job)["definition"].clone();
    say(&s, "def.save", json!({ "id": def, "rev": 1, "set": { "name": "새 이름", "flags": { "critical": true } } }));
    let clash = say(&s, "def.save", json!({ "id": def, "rev": 1, "set": { "flags": { "env": true } } }));
    assert_eq!(clash["conflict"]["now"]["flags"]["critical"], true);
    say(&s, "def.save", json!({ "id": def, "rev": 1, "force": true, "set": { "flags": { "env": true } } }));
    assert_eq!(s.get(job)["flags"], json!({ "critical": true, "class": false, "safety": false, "env": true, "approval": false }));

    say(&s, "vessel.save", json!({ "id": s.id, "rev": 1, "set": { "team": "A" } }));
    assert_eq!(say(&s, "vessel.save", json!({ "id": s.id, "rev": 1, "set": { "team": "B" } }))["conflict"]["now"]["team"], "A");
    say(&s, "job.save", json!({ "id": job, "rev": 1, "set": { "vendor": "가" } }));
    assert_eq!(say(&s, "job.save", json!({ "id": job, "rev": 1, "set": { "vendor": "나" } }))["conflict"]["now"]["vendor"], "가");
    let rev = say(&s, "rev", json!({}))["rev"].clone();
    assert_eq!(fails(&s, "comment.add", json!({ "job": job, "text": "글", "_rev": num(&rev) - 1 })), user("error.changed"));
    assert_eq!(say(&s, "vessel.save", json!({ "id": 999, "set": { "name": "x" } })), json!({ "gone": true }));
}

#[test]
fn a_tree_that_cannot_be() {
    let s = ship();
    let under = |parent: i64| json!({ "set": { "vessel": s.id, "parent": parent, "name": "아래" } });
    assert_eq!(fails(&s, "part.move", json!({ "id": s.engine, "parent": s.piston })), user("error.inside_itself"));
    assert_eq!(fails(&s, "part.save", json!({ "id": s.engine, "set": { "parent": s.engine } })), user("error.inside_itself"));
    let mut last = s.piston;
    for _ in 3..=8 {
        last = num(&say(&s, "part.save", under(last))["id"]);
    }
    assert_eq!(fails(&s, "part.save", under(last)), user("error.too_deep"));
    // The whole branch has to fit, not only its top.
    let top = num(&say(&s, "part.save", json!({ "set": { "vessel": s.id, "name": "위" } }))["id"]);
    assert_eq!(fails(&s, "part.move", json!({ "id": s.engine, "parent": top })), user("error.too_deep"));
    say(&s, "part.move", json!({ "id": top, "parent": null, "before": s.engine }));
    let names: Vec<_> = say(&s, "parts.tree", json!({ "vessel": s.id }))["rows"].as_array().unwrap().iter().map(|r| r["name"].clone()).collect();
    assert_eq!(names[..3], ["위", "엔진", "피스톤"]);
    assert_eq!(fails(&s, "part.save", json!({ "set": { "vessel": s.id, "name": " " } })), user("error.name"));
}

/// A shared part with a definition for it.
fn fleet(s: &Ship, name: &str, intervals: Value, vessels: Value) -> Value {
    let part = say(s, "part.save", json!({ "set": { "vessel": null, "name": name } }))["id"].clone();
    say(s, "def.save", json!({ "set": { "component": part, "name": "공통 점검", "intervals": intervals }, "vessels": vessels }))
}

#[test]
fn a_shared_job_twice_is_one_job() {
    let s = ship();
    let other = num(&say(&s, "vessel.save", json!({ "name": "나" }))["id"]);
    let both = json!([{ "vessel": s.id }, { "vessel": other, "make": true }]);
    let made = fleet(&s, " 피스톤", json!([every(7, "day", "done")]), json!([{ "vessel": s.id }]));
    assert_eq!((&made["added"], &made["removed"]), (&json!(1), &json!(0)));
    let id = made["id"].clone();
    assert_eq!(say(&s, "apply.preview", json!({ "id": id, "vessels": both })), json!({ "jobs": 1, "skipped": 0, "removed": 0, "history": 0, "made": 1 }));
    assert_eq!(say(&s, "def.apply", json!({ "id": id, "vessels": both })), json!({ "added": 1, "skipped": 0, "removed": 0 }));
    assert_eq!(say(&s, "def.apply", json!({ "id": id, "vessels": both })), json!({ "added": 0, "skipped": 0, "removed": 0 }));
    assert_eq!(counted(&s, "SELECT count(*) FROM jobs"), 2);

    // A part linked to the shared one counts before those that only have its name.
    let shared = say(&s, "def.get", json!({ "id": id }))["component"].clone();
    let linked = num(&say(&s, "part.save", json!({ "set": { "vessel": s.id, "name": "다른 이름", "fleet_id": shared } }))["id"]);
    let apply = say(&s, "def.get", json!({ "id": id }))["apply"][0]["matches"].clone();
    assert_eq!((apply.as_array().unwrap().len(), &apply[0]["id"]), (1, &json!(linked)));

    // Taken off one vessel, its history stays.
    let job = num(&say(&s, "jobs.list", json!({ "vessel": s.id }))["rows"][0]["id"]);
    s.finish(job, "2026-12-30");
    let one = json!([{ "vessel": other }]);
    assert_eq!(say(&s, "apply.preview", json!({ "id": id, "vessels": one })), json!({ "jobs": 0, "skipped": 0, "removed": 1, "history": 1, "made": 0 }));
    say(&s, "def.apply", json!({ "id": id, "vessels": one }));
    assert_eq!((counted(&s, "SELECT count(*) FROM jobs"), &say(&s, "history.list", json!({}))["total"]), (1, &json!(1)));
}

#[test]
fn a_shared_job_goes_with_its_part() {
    let s = ship();
    let made = fleet(&s, "피스톤", json!([every(7, "day", "done")]), json!([{ "vessel": s.id }]));
    let other = say(&s, "part.save", json!({ "set": { "vessel": null, "name": "엔진" } }))["id"].clone();
    let out = say(&s, "def.save", json!({ "id": made["id"], "set": { "component": other } }));
    assert_eq!((&out["added"], &out["removed"]), (&json!(1), &json!(1)));
    let rows = say(&s, "jobs.list", json!({}))["rows"].clone();
    assert_eq!((rows.as_array().unwrap().len(), &rows[0]["component"]), (1, &json!(s.engine)));
}

#[test]
fn hours_on_a_part_without_a_counter_are_skipped() {
    let s = ship();
    let deck = s.job_less_part();
    let made = fleet(&s, "갑판", json!([{ "kind": "hours", "n": 100 }]), json!([{ "vessel": s.id }]));
    assert_eq!((&made["added"], &made["skipped"]), (&json!(0), &json!(1)));
    let apply = say(&s, "def.get", json!({ "id": made["id"] }))["apply"].clone();
    assert_eq!(apply, json!([{ "vessel": s.id, "applied": false, "start_on": null, "matches": [{ "id": deck, "name": "갑판", "counter": false }] }]));
}

#[test]
fn copying_parts_from_another_vessel() {
    let s = ship();
    s.job(s.piston, json!([every(7, "day", "done")]), json!({ "checklist": ["하나"] }));
    let to = num(&say(&s, "vessel.save", json!({ "name": "나" }))["id"]);
    let args = json!({ "from": s.id, "to": to, "parts": [s.engine, s.piston], "start_on": "2027-01-15" });
    assert_eq!(say(&s, "copy.preview", args.clone()), json!({ "parts": 2, "jobs": 1 }));
    assert_eq!(counted(&s, "SELECT count(*) FROM components"), 2);
    let first = say(&s, "jobs.list", json!({}))["rows"][0]["id"].clone();
    let done = say(&s, "complete", json!({ "rows": [{ "id": first, "done_on": "2026-12-30", "checks": [true] }] }))["saved"][0]["completion"].clone();
    assert_eq!(say(&s, "completion.get", json!({ "id": done }))["check_list"], json!([{ "text": "하나", "ok": true }]));
    let batch = say(&s, "copy.parts", args.clone());
    let rows = say(&s, "jobs.list", json!({ "vessel": to }))["rows"].clone();
    assert_eq!((&rows[0]["due"], &rows[0]["path"], &rows[0]["last_on"], &rows[0]["checklist"]), (&json!("2027-01-15"), &json!(["엔진"]), &Value::Null, &json!(1)));
    assert_eq!(say(&s, "copy.preview", args), json!({ "parts": 0, "jobs": 0 }));
    say(&s, "sheet.undo", json!({ "batch": batch["batch"] }));
    assert_eq!((counted(&s, "SELECT count(*) FROM components"), counted(&s, "SELECT count(*) FROM jobs")), (2, 1));
}

#[test]
fn a_sheet_and_a_logbook_in_one_go() {
    let s = ship();
    let row = |path: Value, name: &str| json!({ "path": path, "name": name, "intervals": [every(7, "day", "done")], "last_on": "2026-12-26", "critical": true, "minutes": 30, "checklist": ["하나"], "parts": [] });
    let sheet = say(&s, "sheet.save", json!({ "to": s.id, "rows": [row(json!(["엔진", "밸브"]), "청소"), row(json!(["엔진", "밸브"]), "시험")] }));
    assert_eq!((&sheet["parts"], &sheet["jobs"]), (&json!(1), &json!(2)));
    let jobs = say(&s, "jobs.list", json!({ "q": "밸브" }))["rows"].clone();
    assert_eq!((&jobs[0]["due"], &jobs[0]["flags"]["critical"], jobs.as_array().unwrap().len()), (&json!("2027-01-02"), &json!(true), 2));

    let log = json!({ "vessel": s.id, "rows": [
        { "kind": "hours", "component": s.engine, "done_on": "2026-12-28", "done_hours": 500 }, { "kind": "done", "job": jobs[0]["id"], "done_on": "2026-12-28", "memo": "새 패킹" }, { "kind": "done", "job": null, "done_on": "2026-12-28" }] });
    let out = say(&s, "log.save", log.clone());
    assert_eq!((&out["bad"][0]["error"], &out["bad"][0]["i"]), (&json!("bad.job"), &json!(2)));
    assert_eq!(counted(&s, "SELECT (SELECT count(*) FROM completions) + (SELECT count(*) FROM readings)"), 0);
    let two = json!({ "vessel": s.id, "rows": log["rows"].as_array().unwrap()[..2] });
    let out = say(&s, "log.save", two);
    assert_eq!((&out["completions"], &out["readings"]), (&json!(1), &json!(1)));
    let many: Vec<_> = (0..201).map(|n| row(json!(["x"]), &n.to_string())).collect();
    assert_eq!(fails(&s, "sheet.save", json!({ "to": "fleet", "rows": many })), user("error.sheet_many"));
    assert_eq!(say(&s, "sheet.undo", json!({ "batch": sheet["batch"] }))["n"], 3);
    assert_eq!(say(&s, "history.list", json!({}))["total"], 1);
}

#[test]
fn stays_and_comments_come_back() {
    let s = ship();
    let stay = |from: &str, to: &str| json!({ "set": { "vessel": s.id, "kind": "call", "place": "항구", "start_on": from, "end_on": to } });
    assert_eq!(bad(&s, "stay.save", stay("2027-01-12", "2027-01-11")), "bad.stay_order end_on");
    let id = say(&s, "stay.save", stay("2027-01-10", "2027-01-12"))["id"].clone();
    let before = say(&s, "stay.list", json!({}));
    let gone = say(&s, "stay.delete", json!({ "id": id }));
    assert_eq!(say(&s, "stay.list", json!({}))["rows"], json!([]));
    say(&s, "stay.restore", gone);
    assert_eq!(say(&s, "stay.list", json!({})), before);

    let job = s.job(s.piston, json!([{ "kind": "call" }]), json!({}));
    assert_eq!(s.due(job), "2027-01-12 planned");
    assert_eq!(fails(&s, "comment.add", json!({ "job": job, "text": " " })), user("error.nothing"));
    let id = say(&s, "comment.add", json!({ "job": job, "text": "글" }))["id"].clone();
    let before = s.get(job)["comment_list"].clone();
    let gone = say(&s, "comment.delete", json!({ "id": id }));
    assert_eq!(s.get(job)["comments"], 0);
    say(&s, "comment.restore", gone);
    assert_eq!(s.get(job)["comment_list"], before);
}

#[test]
fn money_below_zero_is_not_taken() {
    let s = ship();
    assert_eq!(bad(&s, "vessel.save", json!({ "id": s.id, "set": { "budget": -1 } })), "bad.negative budget");
    assert_eq!(bad(&s, "def.save", json!({ "set": { "component": s.piston, "name": "x", "cost": -1 } })), "bad.negative cost");
    let job = s.job(s.piston, json!([every(1, "month", "done")]), json!({ "cost": 3_200_000 }));
    s.told(job, "2026-12-30");
    let year = |budget: Value| {
        say(&s, "vessel.save", json!({ "id": s.id, "set": { "budget": budget } }));
        let row = say(&s, "plan.year", json!({ "year": 2027 }))["rows"][0].clone();
        (row["months"][0]["cost"].clone(), row["months"][0]["over"].clone(), row["n"].clone())
    };
    assert_eq!(year(json!(3_000_000)), (json!(3_200_000), json!(true), json!(12)));
    assert_eq!(year(json!(3_200_000)).1, json!(false));
    assert_eq!(year(Value::Null).1, json!(false));
}

#[test]
fn every_change_is_told_with_who_did_it() {
    let s = ship();
    say(&s, "settings.save", json!({ "set": { "me": "김선원" } }));
    let ranks = say(&s, "state", json!({}))["ranks"].clone();
    let job = s.job(s.piston, json!([every(7, "day", "done")]), json!({ "rank": ranks[5]["id"] }));
    let def = s.get(job)["definition"].clone();
    say(&s, "def.save", json!({ "id": def, "_ai": true, "set": { "rank": ranks[6]["id"], "warn_n": 3, "flags": { "class": true }, "intervals": [every(8, "day", "done")] } }));
    let rows = say(&s, "changes.list", json!({ "target": "def", "limit": 4 }))["rows"].as_array().unwrap().clone();
    let told = |field: &str| rows.iter().find(|r| r["field"] == field).unwrap_or_else(|| panic!("{field}: {rows:?}"));
    assert_eq!((&told("rank")["was"], &told("rank")["now"], &told("rank")["ai"], &told("rank")["by"]), (&ranks[5]["name"], &ranks[6]["name"], &json!(true), &json!("김선원")));
    assert_eq!((&told("warn")["was"], &told("warn")["now"], &told("class")["now"], &told("intervals")["now"][0]["n"]), (&json!("7 day"), &json!("3 day"), &json!(true), &json!(8)));
    // Every field has its word.
    let words: Value = serde_json::from_str(include_str!("../locales/ko.json")).unwrap();
    say(&s, "part.save", json!({ "id": s.piston, "set": { "name": "새", "parent": null, "critical": true, "class": true, "class_code": "1", "location": "2", "maker": "3", "serial": "4", "counter": true, "condition": "bad" } }));
    say(&s, "part.move", json!({ "id": s.piston, "parent": null, "before": s.engine }));
    say(&s, "vessel.save", json!({ "id": s.id, "set": { "no": 9, "kind": "gas", "team": "t", "budget": 1, "photo": "data:image/png;base64,AA" } }));
    s.set(job, json!({ "start_on": "2026-12-01", "last_on": "2026-12-20", "last_hours": 1, "vendor": "v", "visit_on": "2027-01-01", "visit_days": 1, "visit_ok": true }));
    let done = s.finish(job, "2026-12-30")["completion"].clone();
    say(&s, "completion.edit", json!({ "id": done, "set": { "memo": "m", "cost": 1, "by": "b", "condition": "good", "done_on": "2026-12-29" } }));
    say(&s, "completion.undo", json!({ "id": done }));
    say(&s, "move.ask", json!({ "rows": [{ "id": job, "on": "2027-01-10", "reason": "r" }] }));
    say(&s, "settings.save", json!({ "set": { "approve_moves": false, "max_moves": 5, "currency": "USD", "notify": false, "notify_at": "10:00" } }));
    for row in say(&s, "changes.list", json!({ "limit": 1000 }))["rows"].as_array().unwrap() {
        for (group, key) in [("change", &row["field"]), ("target", &row["target"])] {
            assert!(words[group][key.as_str().unwrap()].is_string(), "{group}.{key}");
        }
    }
}

#[test]
fn a_notice_once_a_day() {
    let s = ship();
    let at = |day: &str, h: u32| {
        s.set_now(d(day), NaiveTime::from_hms_opt(h, 0, 0).unwrap());
        say(&s, "notice.check", json!({}))["sent"] == true
    };
    assert!(!at("2026-12-30", 10), "nothing is due");
    let job = s.job(s.piston, json!([every(7, "day", "done")]), json!({}));
    s.told(job, "2026-12-01");
    let rev = say(&s, "rev", json!({}))["rev"].clone();
    assert_eq!([at("2026-12-30", 8), at("2026-12-30", 9), at("2026-12-30", 10)], [false, true, false]);
    // The clock was set back, and then right again.
    assert_eq!([at("2026-12-29", 10), at("2026-12-30", 11), at("2026-12-31", 15), at("2026-12-31", 16)], [false, false, true, false]);
    assert_eq!(say(&s, "rev", json!({}))["rev"], rev);
    say(&s, "settings.save", json!({ "set": { "notify": false } }));
    assert!(!at("2027-01-01", 15));
}

#[test]
fn another_day_counts_anew_and_keeps_its_numbers() {
    let s = ship();
    let job = s.job(s.piston, json!([every(1, "day", "done")]), json!({}));
    s.told(job, "2026-12-29");
    assert_eq!(s.due(job), "2026-12-30 soon");
    let late = |on: &str| counted(&s, &format!("SELECT coalesce(sum(overdue), -1) FROM daily WHERE day = '{on}'"));
    assert_eq!(late("2026-12-30"), 0);
    go(&s, "2026-12-31");
    assert_eq!((s.due(job).as_str(), late("2026-12-31")), ("2026-12-30 overdue", 1));
    // The last value of the day is the one that stays.
    s.finish(job, "2026-12-31");
    assert_eq!((late("2026-12-31"), late("2026-12-30")), (0, 0));
    go(&s, "2027-01-07");
    let trend = say(&s, "overview", json!({}))["trend"].clone();
    assert_eq!((trend.as_array().unwrap().len(), &trend[15]["overdue"], &trend[14]["overdue"]), (16, &json!(1), &Value::Null));
    assert_eq!(say(&s, "state", json!({}))["vessels"][0]["trend"], json!(["", "up", ""]));
}

#[test]
fn an_arrow_looks_a_week_back_or_further() {
    let s = ship();
    let job = s.job(s.piston, json!([every(7, "day", "done")]), json!({}));
    s.told(job, "2026-12-01");
    let c = s.app.db().unwrap();
    let arrow = || say(&s, "state", json!({}))["vessels"][0]["trend"][1].clone();
    assert_eq!(arrow(), "");
    for (day, late) in [("2026-12-22", 0), ("2026-12-23", 5), ("2026-12-24", 1)] {
        c.execute("INSERT INTO daily (day, vessel, moved, overdue, critical) VALUES (?1, ?2, 0, ?3, 0)", (day, s.id, late)).unwrap();
    }
    assert_eq!(arrow(), "down");
    c.execute("DELETE FROM daily WHERE day = '2026-12-23'", []).unwrap();
    assert_eq!(arrow(), "up");
}

// ---------- the made-up vessels ----------

fn sample(today: &str) -> Arc<App> {
    let app = App::test("ko");
    go(&app, today);
    assert_eq!(say(&app, "sample.load", json!({}))["added"], 4);
    app
}

#[test]
fn the_sample_has_its_numbers_on_any_day() {
    let days = ["2026-12-30", "2027-01-01", "2027-02-28", "2028-02-29", "2027-03-31", "2027-05-31", "2027-10-01", "2027-07-05", "2027-07-08", "2027-07-11"];
    for today in days {
        let app = sample(today);
        let state = say(&app, "state", json!({}));
        let v = state["vessels"].as_array().unwrap();
        let count = |k: &str| v.iter().map(|v| num(&v[k])).collect::<Vec<_>>();
        assert_eq!((count("overdue"), count("critical")), (vec![5, 2, 8, 0], vec![2, 0, 3, 0]), "{today}");
        assert!(count("soon").iter().all(|n| (2..=4).contains(n)), "{today}: {:?}", count("soon"));
        assert!(count("parts").iter().all(|n| (12..=20).contains(n)), "{:?}", count("parts"));
        assert_eq!(state["waiting"], json!({ "approvals": 2, "moves": 2 }), "{today}");

        let o = say(&app, "overview", json!({}));
        let len = |k: &str| o[k].as_array().unwrap().len();
        assert_eq!([len("approvals"), len("moves"), len("vendors"), len("comments"), len("conditions"), len("trend")], [2, 2, 2, 6, 5, 16], "{today}");
        assert_eq!(o["vendors"].as_array().unwrap().iter().filter(|x| x["ok"] == true).count(), 1);
        assert_eq!(o["conditions"].as_array().unwrap().iter().filter(|x| x["condition"] == "bad").count(), 2);
        assert!(o["trend"].as_array().unwrap().iter().all(|t| t["overdue"].is_i64()));
        assert_eq!(v.iter().map(|v| v["trend"].clone()).collect::<Vec<_>>()[0], json!(["up", "up", "down"]));

        let history = num(&say(&app, "history.list", json!({ "limit": 1 }))["total"]);
        let late = num(&say(&app, "history.list", json!({ "late": true, "limit": 1 }))["total"]);
        assert!((115..=125).contains(&history) && (13..=17).contains(&late), "{today}: {history}, {late} late");
        let stays = say(&app, "stay.list", json!({}))["rows"].as_array().unwrap().clone();
        assert_eq!((stays.iter().filter(|s| s["kind"] == "dock").count(), stays.len()), (2, 6));
        // Nothing was done in the future, or against the counters.
        assert_eq!(counted(&app, &format!("SELECT count(*) FROM completions WHERE done_on > '{today}'")), 0);
        let wrong = "SELECT count(*) FROM completions c JOIN readings r ON r.component IN (SELECT id FROM components WHERE vessel = c.vessel AND counter) AND r.component IN (c.component, (SELECT parent FROM components WHERE id = c.component),
            (SELECT parent FROM components WHERE id = (SELECT parent FROM components WHERE id = c.component))) WHERE (r.day < c.done_on AND r.hours > c.done_hours + 0.1) OR (r.day > c.done_on AND r.hours < c.done_hours - 0.1)";
        assert_eq!(counted(&app, wrong), 0, "{today}");
    }
}

#[test]
fn the_sample_shows_every_kind_of_cycle() {
    let app = sample("2026-12-30");
    let kinds: std::collections::HashSet<String> = say(&app, "defs.list", json!({}))["rows"].as_array().unwrap().iter().flat_map(|d| d["intervals"].as_array().unwrap().clone())
        .map(|i| format!("{} {}", i["kind"].as_str().unwrap(), i["base"].as_str().unwrap_or("")).trim().to_string()).collect();
    assert_eq!(kinds.len(), 8, "{kinds:?}");
    let count = |scope: &str| num(&say(&app, "defs.list", json!({ "scope": scope }))["total"]);
    assert_eq!((count("shared"), count("own")), (10, 8));
    // The words name the part and the job that belong together.
    let rows = say(&app, "jobs.list", json!({}))["rows"].as_array().unwrap().clone();
    for (job, part) in [("구명정 이탈 장치 점검", "구명정"), ("발전기 윤활유 교환", "발전기"), ("피스톤 링 마모 측정", "피스톤"), ("비상 배터리 방전 시험", "비상 배터리"), ("소화 펌프 시운전", "소화 펌프"),
        ("평형수 펌프 기밀 점검", "평형수 펌프"), ("화물창 덮개 고무 패킹 점검", "화물창 덮개"), ("기름 여과 장치 경보 시험", "기름 여과 장치"), ("공기 압축기 안전 밸브 시험", "공기 압축기"), ("자이로컴퍼스 오차 확인", "자이로컴퍼스")] {
        let some: Vec<_> = rows.iter().filter(|r| r["name"] == job).collect();
        assert!(!some.is_empty() && some.iter().all(|r| r["component_name"].as_str().unwrap().starts_with(part)), "{job}");
    }
    // A second time, and applying a shared one again, adds nothing.
    assert_eq!(say(&app, "sample.load", json!({})), json!({ "added": 0 }));
    let ids: Vec<Value> = say(&app, "state", json!({}))["vessels"].as_array().unwrap().iter().map(|v| json!({ "vessel": v["id"] })).collect();
    for def in say(&app, "defs.list", json!({ "scope": "shared" }))["rows"].as_array().unwrap() {
        assert_eq!(say(&app, "apply.preview", json!({ "id": def["id"], "vessels": ids })), json!({ "jobs": 0, "skipped": 0, "removed": 0, "history": 0, "made": 0 }), "{}", def["name"]);
    }
}

#[test]
fn a_finish_of_the_sample_can_be_taken_back() {
    let app = sample("2026-12-30");
    for row in say(&app, "history.list", json!({ "limit": 200 }))["rows"].as_array().unwrap().iter().filter(|r| r["latest"] == true) {
        let was = say(&app, "job.get", json!({ "id": row["job"] }));
        assert_eq!(say(&app, "completion.undo", json!({ "id": row["id"] }))["job"], row["job"]);
        assert_ne!(say(&app, "job.get", json!({ "id": row["job"] }))["history"], was["history"]);
    }
}

#[test]
fn the_sample_goes_and_what_is_mine_stays() {
    let app = sample("2026-12-30");
    let state = say(&app, "state", json!({}));
    let one = state["vessels"][0]["id"].clone();
    assert_eq!(say(&app, "sample.preview", json!({})), json!({ "vessels": 4, "added": 0 }));
    let part = say(&app, "part.save", json!({ "set": { "vessel": one, "name": "내 부품", "counter": true } }))["id"].clone();
    say(&app, "def.save", json!({ "set": { "component": part, "name": "내 작업" } }));
    let job = say(&app, "jobs.list", json!({ "vessel": one, "state": "soon" }))["rows"][0]["id"].clone();
    say(&app, "comment.add", json!({ "job": job, "text": "글" }));
    say(&app, "stay.save", json!({ "set": { "vessel": one, "kind": "call", "start_on": "2027-01-01", "end_on": "2027-01-02" } }));
    say(&app, "hours.save", json!({ "rows": [{ "component": part, "on": "2026-12-30", "hours": 1 }] }));
    say(&app, "complete", json!({ "rows": [{ "id": job, "done_on": "2026-12-30" }] }));
    assert_eq!(say(&app, "sample.preview", json!({}))["added"], 6);

    // A shared one put on my own vessel.
    let mine = say(&app, "vessel.save", json!({ "set": { "name": "내 배" } }))["id"].clone();
    let def = say(&app, "defs.list", json!({ "q": "구명정", "scope": "shared" }))["rows"][0]["id"].clone();
    let all: Vec<Value> = state["vessels"].as_array().unwrap().iter().map(|v| json!({ "vessel": v["id"] })).chain([json!({ "vessel": mine, "make": true })]).collect();
    assert_eq!(say(&app, "def.apply", json!({ "id": def, "vessels": all }))["added"], 1);
    assert_eq!(say(&app, "sample.clear", json!({})), json!({ "vessels": 4 }));
    let state = say(&app, "state", json!({}));
    assert_eq!((state["vessels"].as_array().unwrap().len(), &state["sample"]), (1, &json!(false)));
    let defs = say(&app, "defs.list", json!({}));
    assert_eq!((&defs["total"], &defs["rows"][0]["sample"], &defs["rows"][0]["jobs"]), (&json!(1), &json!(false), &json!(1)));
    // The deck and the lifeboat, shared and on my vessel.
    assert_eq!(counted(&app, "SELECT count(*) FROM components"), 4);
    for table in ["completions", "readings", "stays", "comments", "moves", "conditions"] {
        assert_eq!(counted(&app, &format!("SELECT count(*) FROM {table}")), 0, "{table}");
    }
    assert_eq!(say(&app, "sample.load", json!({}))["added"], 4);
}

#[test]
fn prices_of_the_sample_fit_the_money() {
    for (lang, least, most) in [("ko", 1_000_000.0, 9_000_000.0), ("en", 1_000.0, 6_000.0), ("ja", 100_000.0, 900_000.0)] {
        let app = App::test(lang);
        say(&app, "sample.load", json!({}));
        let top = say(&app, "defs.list", json!({}))["rows"].as_array().unwrap().iter().filter_map(|d| d["cost"].as_f64()).fold(0.0, f64::max);
        assert!((least..most).contains(&top), "{lang}: {top}");
    }
}

/// Run with `--nocapture` to see how long each takes.
#[test]
fn a_big_fleet_stays_quick() {
    let time = |app: &App, what: &str| {
        for (name, args) in [("state", json!({})), ("overview", json!({})), ("jobs.list", json!({ "tab": "active" })), ("plan.year", json!({ "year": 2027 })), ("parts.tree", json!({ "vessel": 1 })), ("history.list", json!({}))] {
            let run = |cold: bool| {
                if cold {
                    *crate::rpc::lock(&app.kept) = None;
                }
                let begun = std::time::Instant::now();
                say(app, name, args.clone());
                begun.elapsed().as_millis()
            };
            // A busy machine can hold one try up: the best of three counts.
            let cold = (0..3).map(|_| run(true)).find(|ms| *ms < 5000).unwrap_or(5000);
            let warm = run(false);
            println!("{what} {name}: {cold} ms, again {warm} ms");
            assert!(cold < 5000, "{what} {name}: three tries, each {cold} ms or more");
        }
    };
    time(&sample("2026-12-30"), "sample");
    let app = App::test("ko");
    let c = app.db().unwrap();
    c.execute_batch(
        "BEGIN;
        WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 20) INSERT INTO vessels (id, no, name) SELECT i, i, 'V' || i FROM n;
        WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < 9999)
            INSERT INTO components (id, vessel, parent, name, counter) SELECT i + 1, i / 500 + 1, CASE WHEN i % 500 = 0 THEN NULL ELSE i / 500 * 500 + (i % 500 - 1) / 5 + 1 END, 'P' || i, i % 500 < 6 FROM n;
        INSERT INTO definitions (id, component, name, intervals, cost) SELECT id, id, 'D' || id,
            CASE id % 4 WHEN 0 THEN '[{\"kind\":\"hours\",\"n\":500}]' WHEN 1 THEN '[{\"kind\":\"every\",\"n\":1,\"unit\":\"week\",\"base\":\"fixed\"}]' ELSE '[{\"kind\":\"every\",\"n\":3,\"unit\":\"month\",\"base\":\"done\"}]' END, 100
            FROM components WHERE id % 2 = 0 OR id % 4 = 1 LIMIT 5000;
        INSERT INTO jobs (definition, component, created_on, base_on) SELECT id, component, '2026-01-01', date('2026-12-30', '-' || (id % 90) || ' day') FROM definitions;
        INSERT INTO readings (component, day, hours, at) SELECT p.id, date('2026-12-30', '-' || (7 * r.id) || ' day'), 10000 - 140 * r.id, 0 FROM components p, components r WHERE p.counter AND r.id <= 26;
        INSERT INTO completions (job, component, vessel, name, component_name, done_on, due_on, at) SELECT j.id, j.component, p.vessel, 'D', 'P', date('2026-12-30', '-' || (k.id * 30 + j.id % 30) || ' day'), '2026-12-01', 0
            FROM jobs j JOIN components p ON p.id = j.component, components k WHERE k.id <= 4;
        COMMIT;",
    )
    .unwrap();
    assert_eq!(num(&say(&app, "jobs.list", json!({}))["total"]), 5000);
    time(&app, "20 vessels");
}

#[test]
fn definitions_come_in_the_order_of_the_screen() {
    let app = sample("2026-12-30");
    let rows = |args: Value| say(&app, "defs.list", args)["rows"].as_array().unwrap().clone();
    let parts: Vec<String> = rows(json!({ "group": "part" })).iter().map(|d| d["component_name"].as_str().unwrap().into()).collect();
    assert!(parts.is_sorted());
    let codes: Vec<String> = rows(json!({ "sort": "code" })).iter().map(|d| d["code"].as_str().unwrap_or_default().into()).collect();
    assert!(codes.iter().take_while(|c| !c.is_empty()).is_sorted() && codes.iter().skip_while(|c| !c.is_empty()).all(String::is_empty), "{codes:?}");
    let first: Vec<Value> = rows(json!({ "group": "interval" })).iter().map(|d| d["intervals"][0]["kind"].clone()).collect();
    assert_eq!(first[0], "every");
}
