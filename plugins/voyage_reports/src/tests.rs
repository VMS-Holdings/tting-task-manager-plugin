use crate::app::This;
use crate::check::Around;
use crate::data::{self, Report, Ship};
use crate::model::Kind;
use crate::store::{self, Change};
use crate::value::{self, DAY};
use crate::{bundle, calc, check, sample, view};
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn open(lang: &str) -> Arc<App> {
    App::test(This, env!("CARGO_MANIFEST_DIR"), lang)
}

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).expect_err(method).1
}

/// A ship with HFO only and a pitch of 5.8 m.
fn ship(app: &App) -> i64 {
    let made = call(app, "ship.save", json!({ "id": null, "changes": [{ "key": "name", "from": "", "to": "Test Star" }, { "key": "pitch", "from": "", "to": "5.8" }, { "key": "fuels", "to": ["HFO"] }] }));
    assert_eq!(made["errors"], json!({}));
    made["ship"]["id"].as_i64().unwrap()
}

fn changes(fields: &[(&str, &str)]) -> Vec<Value> {
    fields.iter().map(|(k, v)| json!({ "key": k, "to": v })).collect()
}

fn save(app: &App, ship: i64, kind: &str, fields: &[(&str, &str)]) -> Value {
    let out = call(app, "report.save", json!({ "id": null, "ship": ship, "kind": kind, "changes": changes(fields) }));
    assert_eq!(out["errors"], json!({}), "{kind}");
    out["report"].clone()
}

fn edit(app: &App, r: &Value, fields: &[(&str, &str)]) -> Value {
    let list: Vec<Value> = fields.iter().map(|(k, v)| json!({ "key": k, "to": v })).collect();
    let out = call(app, "report.save", json!({ "id": r["id"], "changes": list }));
    assert_eq!((&out["errors"], &out["conflicts"]), (&json!({}), &json!({})));
    out["report"].clone()
}

fn reopen(app: &App, r: &Value) -> Value {
    call(app, "report.open", json!({ "id": r["id"] }))
}

fn check_ids(r: &Value) -> Vec<String> {
    r["checks"].as_array().unwrap().iter().map(|c| c["id"].as_str().unwrap().to_string()).collect()
}

fn one_check(r: &Value, id: &str) -> Value {
    r["checks"].as_array().unwrap().iter().find(|c| c["id"] == id).unwrap_or_else(|| panic!("no {id} in {:?}", check_ids(r))).clone()
}

/// Days from today, by a clock in UTC.
fn day(n: i64) -> String {
    value::day_text(store::now_min().div_euclid(DAY) + n)
}

fn at(n: i64, clock: &str) -> String {
    format!("{} {clock}", day(n))
}

// ---------- the numbers ----------
#[test]
fn counts_the_examples_of_the_rules() {
    assert_eq!((calc::knots(13_690, 5_610), calc::knots(25_340, 183 * 60)), (Some(1464), Some(1385)));
    assert_eq!((calc::knots(13_980, 5_770), calc::knots(25_570, 189 * 60)), (Some(1454), Some(1353)));
    assert_eq!((calc::knots(3_360, 1_440), calc::knots(3_500, 1_500), calc::knots(18_690, 8_010)), (Some(1400), Some(1400), Some(1400)));
    assert_eq!(calc::engine_dist(5_800, 117_120), Some(36_679));
    assert_eq!((calc::slip(3_360, 5_800, 117_120), calc::slip(3_500, 5_800, 110_000)), (Some(839), Some(-160)));
    assert_eq!((calc::rpm(117_120, 1_440), calc::engine_speed(5_800, 117_120, 1_440)), (Some(8133), Some(1528)));
    assert_eq!(calc::sailing(1_790, 1_380), Some(12 * 60 + 58));
}

#[test]
fn counts_nothing_where_there_is_nothing_to_divide_by() {
    assert_eq!((calc::knots(100, 0), calc::knots(100, -5), calc::knots(0, 60)), (None, None, Some(0)));
    assert_eq!((calc::slip(100, 5_800, 0), calc::rpm(100, 0), calc::engine_speed(5_800, 100, 0)), (None, None, None));
    assert_eq!((calc::sailing(100, 0), calc::sailing(100, -1), calc::sailing(0, 1_000)), (None, None, Some(0)));
    assert_eq!(calc::slip(0, 5_800, 100), Some(10_000));
}

#[test]
fn measures_the_short_way_over_the_date_line() {
    assert!((calc::miles((0, 179 * 600), (0, -179 * 600)) - 120.0).abs() < 0.01);
    assert!((calc::miles((0, 0), (600, 0)) - 60.0).abs() < 0.01);
}

fn made(kind: Kind, id: i64, offset: i64, fields: Value) -> Report {
    let mut f = fields.as_object().unwrap().clone();
    f.insert("offset".into(), json!(offset));
    let base_at = store::base_of(kind, &f);
    Report {
        id,
        uuid: id.to_string(),
        ship_id: 1,
        number: String::new(),
        kind,
        fields: f,
        auto: vec![],
        accepted: Default::default(),
        base_at,
        base_day: base_at.map(|b| value::day_text((b + offset).div_euclid(DAY))),
        status: "sent".into(),
        edits: 1,
        created_at: 0,
        changed_at: 0,
        received_at: None,
        deleted_at: None,
        sample: false,
    }
}

fn star() -> Ship {
    let fuels = vec!["HFO".into()];
    Ship { id: 1, name: "Test Star".into(), short: "TS".into(), company: "".into(), imo: "".into(), own: true, pitch: Some(5_800), fuels, mail_to: "".into(), mail_lang: "en".into(), template_id: None, master: "".into(), chief: "".into(), author: "".into(), sample: false, numbering: crate::number::USUAL.into() }
}

/// Minutes of a day and a clock, in UTC.
fn t(day: i64, h: i64, m: i64) -> i64 {
    20_000 * DAY + day * DAY + h * 60 + m
}

#[test]
fn adds_up_a_leg() {
    // Four days and ten minutes: 93:30 under way and 2:40 at stand-by.
    let dep = made(Kind::Dep, 1, 0, json!({ "last_line": t(0, 14, 20), "full_away": t(0, 15, 20), "sb_dist": 120 }));
    let noon = made(Kind::Noon, 2, 0, json!({ "place": "sea", "at": t(1, 12, 0), "dist": 3_000 }));
    let arr = made(Kind::Arr, 3, 0, json!({ "standby": t(4, 12, 50), "first_line": t(4, 14, 30), "dist": 10_690, "sb_dist": 170, "last_port": true }));
    let before = made(Kind::Arr, 9, 0, json!({ "first_line": t(-3, 20, 50) }));
    let v = calc::assemble(star(), "1".into(), vec![dep.clone(), noon.clone(), arr.clone()], Some(before), &[]);
    let l = &v.legs[0];
    assert_eq!((l.port_min, l.sail_min, l.run_min, l.sb_min, l.anchor_min), (Some(65 * 60 + 30), Some(96 * 60 + 10), Some(93 * 60 + 30), Some(160), 0));
    assert_eq!((l.run_dist, l.sb_dist, l.run_speed, l.avg_speed), (Some(13_690), Some(290), Some(1464), Some(1454)));
    assert!(!v.running);
    // An empty distance empties the leg and names the report.
    let open = made(Kind::Noon, 2, 0, json!({ "place": "sea", "at": t(1, 12, 0) }));
    let v = calc::assemble(star(), "1".into(), vec![dep, open, arr], None, &[]);
    assert_eq!((v.legs[0].run_dist, v.legs[0].gap, v.legs[0].port_min, v.total.left_out.as_slice()), (None, Some(1), None, &[0][..]));
}

#[test]
fn takes_time_at_anchor_out_once() {
    let dep = made(Kind::Dep, 1, 540, json!({ "last_line": t(0, 0, 0), "full_away": t(0, 1, 30) }));
    let arr = |rows: Value| made(Kind::Arr, 2, 480, json!({ "standby": t(7, 16, 30), "first_line": t(7, 21, 0), "dist": 25_340, "sb_dist": 230, "anchorages": rows }));
    let leg = |rows: Value| calc::assemble(star(), "1".into(), vec![dep.clone(), arr(rows)], None, &[]).legs[0].clone();
    assert_eq!((leg(json!([])).run_min, leg(json!([])).sb_min), (Some(183 * 60), Some(6 * 60)));
    let row = |a: i64, b: Option<i64>| json!({ "place": "", "down": a, "up": b });
    assert_eq!(leg(json!([row(t(3, 0, 0), Some(t(3, 6, 0)))])).run_min, Some(177 * 60));
    // Overlapping, without its end, and half in the stand-by.
    assert_eq!(leg(json!([row(t(3, 0, 0), Some(t(3, 4, 0))), row(t(3, 2, 0), Some(t(3, 6, 0)))])).run_min, Some(177 * 60));
    assert_eq!(leg(json!([row(t(3, 0, 0), None)])).run_min, Some(183 * 60));
    let across = leg(json!([row(t(7, 15, 30), Some(t(7, 17, 30)))]));
    assert_eq!((across.run_min, across.sb_min, across.anchor_min), (Some(182 * 60), Some(5 * 60), 120));
}

#[test]
fn adds_up_the_last_line_from_whole_legs_only() {
    let leg = |n: i64, dist: Option<i64>, min: i64| {
        let start = t(n * 20, 0, 0);
        let mut a = json!({ "standby": start + min, "first_line": start + min, "sb_dist": 0 });
        if let Some(d) = dist {
            a["dist"] = json!(d);
        }
        [made(Kind::Dep, n * 2 + 1, 0, json!({ "last_line": start, "full_away": start, "sb_dist": 0 })), made(Kind::Arr, n * 2 + 2, 0, a)]
    };
    let all: Vec<Report> = [leg(0, Some(13_690), 5_610), leg(1, Some(5_000), 2_400), leg(2, None, 600)].into_iter().flatten().collect();
    let v = calc::assemble(star(), "1".into(), all, None, &[]);
    assert_eq!((v.total.run_dist, v.total.run_min, v.total.run_speed, v.total.left_out.clone()), (Some(18_690), Some(8_010), Some(1400), vec![2]));
    assert_eq!(v.total.sail_min, Some(8_610));
}

#[test]
fn counts_hours_across_clocks_and_the_date_line() {
    let noon = |id, offset: i64, local: i64| made(Kind::Noon, id, offset, json!({ "place": "sea", "at": local - offset }));
    let hours = |a: &Report, b: &Report| calc::since(b, Some(a));
    assert_eq!(hours(&noon(1, 540, t(0, 12, 0)), &noon(2, 480, t(1, 12, 0))), Some(25 * 60));
    let (west, east) = (noon(1, 720, t(0, 12, 0)), noon(2, -720, t(0, 12, 0)));
    assert_eq!((hours(&west, &east), calc::skipped(&east, Some(&west))), (Some(24 * 60), None));
    // The other way a day of the calendar never comes, unless a report is really missing.
    let (a, b, late) = (noon(1, -720, t(0, 12, 0)), noon(2, 720, t(2, 12, 0)), noon(3, 720, t(3, 12, 0)));
    assert_eq!((hours(&a, &b), calc::skipped(&b, Some(&a))), (Some(24 * 60), None));
    assert!(calc::skipped(&late, Some(&a)).is_some());
    assert_eq!(calc::since(&noon(2, 0, t(0, 12, 0)), Some(&made(Kind::Arr, 1, 0, json!({ "first_line": t(-1, 0, 0) })))), None);
}

// ---------- reports ----------
/// Off port yesterday morning, and today's noon but for its fuel.
fn passage(app: &App) -> (i64, Value) {
    let ship = ship(app);
    let dep = save(app, ship, "dep", &[("offset", "UTC+0"), ("voyage_no", "7"), ("port", "KRPUS"), ("next_port", "SGSIN"), ("last_line", &at(-3, "02:00")), ("full_away", &at(-3, "03:00")), ("fuel.HFO.rob", "812.4")]);
    (ship, dep)
}

#[test]
fn counts_the_fuel_that_should_be_left() {
    let app = open("ko");
    let (ship, _) = passage(&app);
    let noon = save(&app, ship, "noon", &[("at", &at(-3, "12:00")), ("place", "sea"), ("fuel.HFO.sea_me", "28.7"), ("fuel.HFO.sea_ge", "2.5"), ("fuel.HFO.sea_bl", "0.3")]);
    assert_eq!((&noon["expect"]["HFO"]["value"], &noon["expect"]["HFO"]["auto"], &noon["sums"]["HFO"]["sea"]), (&json!("780.9"), &json!("780.9"), &json!("31.5")));
    let noon = edit(&app, &noon, &[("fuel.HFO.sea_me", ""), ("fuel.HFO.sea_ge", ""), ("fuel.HFO.sea_bl", "")]);
    assert_eq!((&noon["expect"]["HFO"]["value"], &noon["expect"]["HFO"]["why"], &noon["sums"]["HFO"]["sea"]), (&json!(null), &json!("no_calc.used"), &json!(null)));
    let noon = edit(&app, &noon, &[("fuel.HFO.sea_me", "900")]);
    assert_eq!(noon["expect"]["HFO"]["value"], json!(null));
    assert!(check_ids(&noon).contains(&"overused:HFO".to_string()));
    // A day later with one noon missing.
    let late = save(&app, ship, "noon", &[("at", &at(-1, "12:00")), ("place", "sea"), ("fuel.HFO.sea_me", "20")]);
    assert_eq!(late["expect"]["HFO"]["why"], "no_calc.gap");
    assert_eq!(one_check(&late, "skipped")["level"], "look");
}

#[test]
fn finds_the_two_digits_that_were_swapped() {
    let app = open("ko");
    let (ship, dep) = passage(&app);
    edit(&app, &dep, &[("fuel.HFO.rob", "1057.8")]);
    let noon = save(&app, ship, "noon", &[("at", &at(-3, "12:00")), ("place", "sea"), ("fuel.HFO.sea_me", "26.4"), ("fuel.HFO.sea_ge", "2.5"), ("fuel.HFO.sea_bl", "0.3"), ("fuel.HFO.rob", "1082.6")]);
    assert_eq!((&noon["sums"]["HFO"]["all"], &noon["expect"]["HFO"]["value"]), (&json!("29.2"), &json!("1028.6")));
    let grew = one_check(&noon, "rob_grew:HFO");
    assert_eq!((&grew["level"], &grew["fixes"]), (&json!("stop"), &json!([{ "key": "fuel.HFO.rob", "to": "1028.6" }])));
    assert!(check_ids(&edit(&app, &noon, &[("fuel.HFO.rob", "1028.65")])).iter().all(|k| !k.starts_with("rob")));
    let off = edit(&app, &noon, &[("fuel.HFO.rob", "1028.4")]);
    assert_eq!(one_check(&off, "rob_off:HFO")["level"], "look");
}

#[test]
fn shows_speed_and_slip_of_a_noon() {
    let app = open("ko");
    let (ship, _) = passage(&app);
    save(&app, ship, "noon", &[("at", &at(-3, "12:00")), ("place", "sea")]);
    let noon = save(&app, ship, "noon", &[("at", &at(-2, "12:00")), ("place", "sea"), ("dist", "336"), ("revs", "117120"), ("to_go", "179"), ("plan_speed", "13.8")]);
    let calc = &noon["calc"];
    assert_eq!([&calc["hours"], &calc["speed"], &calc["slip"], &calc["rpm"], &calc["engine_speed"], &calc["engine_dist"]], [&json!(1440), &json!("14.00"), &json!("8.39"), &json!("81.33"), &json!("15.28"), &json!("366.79")]);
    assert_eq!((&noon["eta_hint"], &noon["values"]["hours"]), (&json!(at(-1, "00:58")), &json!("24:00")));
    assert!(noon["auto"].as_array().unwrap().contains(&json!("hours")));
    // A value by hand stays next to the counted one.
    let own = edit(&app, &noon, &[("hours", "25:00"), ("manual", "yes"), ("own_slip", "3")]);
    assert_eq!((&own["calc"]["speed"], &own["calc"]["slip"], &own["values"]["hours"]), (&json!("13.44"), &json!("8.39"), &json!("25:00")));
    assert_eq!(edit(&app, &own, &[("hours", "")])["values"]["hours"], "24:00");
}

#[test]
fn keeps_only_what_changed_and_says_what_moved() {
    let app = open("ko");
    let (_, dep) = passage(&app);
    let put = |from: &str, to: &str| call(&app, "report.save", json!({ "id": dep["id"], "changes": [{ "key": "voyage_no", "from": from, "to": to }, { "key": "ordered_speed", "from": "", "to": "x" }, { "key": "nope", "to": "1" }] }));
    let out = put("7", "8");
    assert_eq!((&out["report"]["values"]["voyage_no"], &out["errors"], &out["conflicts"]), (&json!("8"), &json!({ "ordered_speed": "bad.number", "nope": "bad.field" }), &json!({})));
    let out = put("7", "9");
    assert_eq!((&out["report"]["values"]["voyage_no"], &out["conflicts"]), (&json!("8"), &json!({ "voyage_no": "8" })));
    // The value that is there already is no conflict.
    assert_eq!(put("7", "8")["conflicts"], json!({}));
    assert_eq!(out["report"]["edits"], 2);
    // The port of a list comes back with a label. That is the same port.
    let port = dep["values"]["port"].clone();
    let out = call(&app, "report.save", json!({ "id": dep["id"], "changes": [{ "key": "port", "from": port, "to": { "code": "CNTAO", "name": "Qingdao" } }] }));
    assert_eq!((&out["conflicts"], &out["report"]["values"]["port"]["code"]), (&json!({}), &json!("CNTAO")));
}

#[test]
fn a_report_of_nothing_but_mistakes_is_not_made() {
    let app = open("ko");
    let ship = ship(&app);
    let out = call(&app, "report.save", json!({ "id": null, "ship": ship, "kind": "noon", "changes": [{ "key": "lat", "to": "99-00N" }] }));
    assert_eq!((&out["report"]["id"], &out["errors"]["lat"]), (&json!(null), &json!("bad.lat")));
    assert_eq!(call(&app, "list", json!({ "ship": ship }))["total"], 0);
}

#[test]
fn another_clock_keeps_the_times_as_written() {
    let app = open("ko");
    let (_, dep) = passage(&app);
    let id = dep["id"].as_i64().unwrap();
    let utc = |k: &str| data::report(&app.db().unwrap(), id).unwrap().num(k);
    let was = utc("last_line").unwrap();
    let moved = edit(&app, &dep, &[("offset", "UTC+9")]);
    assert_eq!(moved["values"]["last_line"], dep["values"]["last_line"]);
    assert_eq!((utc("last_line"), &moved["values"]["offset"]), (Some(was - 540), &json!("UTC+9")));
    // The clock of the next port is another one.
    let eta = edit(&app, &moved, &[("eta_offset", "UTC+8"), ("eta", &at(2, "08:00"))]);
    let before = utc("eta");
    let moved = edit(&app, &eta, &[("offset", "UTC+10")]);
    assert_eq!((utc("eta"), &moved["values"]["eta"]), (before, &json!(at(2, "08:00"))));
    let west = edit(&app, &moved, &[("eta_offset", "UTC+7")]);
    assert_eq!((utc("eta"), &west["values"]["eta"]), (before.map(|b| b + 60), &json!(at(2, "08:00"))));
}

#[test]
fn a_comma_is_a_thousand_or_nothing() {
    assert_eq!((value::number("1,057.8", 1), value::number("12,345,678", 0), value::number("-1,000", 0)), (Ok(10_578), Ok(12_345_678), Ok(-1_000)));
    for bad in ["26,4", "1057,8", "1,0578", ",5", "1,,000", "1,000,5"] {
        assert_eq!(value::number(bad, 3), Err("bad.number"), "{bad}");
    }
    assert_eq!((value::position("34-12,5N", true, false), value::position("34-12.5N", true, false)), (Some(20_525), Some(20_525)));
}

#[test]
fn a_new_report_shows_the_side_of_the_last_one() {
    let app = open("ko");
    let (ship, _) = passage(&app);
    let sides = || call(&app, "report.new", json!({ "ship": ship, "kind": "noon" }))["sides"].clone();
    let none = sides();
    assert!(none["lat"].is_null() && none["lon"].is_null(), "{none}");
    let noon = save(&app, ship, "noon", &[("at", &at(-2, "12:00")), ("lat", "05-10.0S"), ("lon", "105-10.0E")]);
    assert_eq!(sides(), json!({ "lat": "S", "lon": "E" }));
    assert_eq!(noon["voyage"], reopen(&app, &noon)["voyage"]);
    assert!(noon["voyage"].is_i64());
}

#[test]
fn a_time_without_a_day_follows_the_time_above_it() {
    let app = open("ko");
    let (ship, _) = passage(&app);
    let arr = save(&app, ship, "arr", &[("pilot_on", "01:00"), ("standby", &at(-1, "22:00")), ("first_line", "02:30")]);
    assert_eq!((&arr["values"]["standby"], &arr["values"]["first_line"]), (&json!(at(-1, "22:00")), &json!(at(0, "02:30"))));
    assert_eq!((&arr["locked"], &arr["dep_values"]["full_away"]), (&json!(["full_away"]), &json!(at(-3, "03:00"))));
    let out = call(&app, "report.save", json!({ "id": arr["id"], "changes": [{ "key": "full_away", "to": at(-2, "01:00") }] }));
    assert_eq!(out["errors"]["full_away"], "bad.field");
}

#[test]
fn starts_a_report_from_the_last_one() {
    let app = open("ko");
    let ship = ship(&app);
    let first = call(&app, "report.new", json!({ "ship": ship, "kind": "noon" }));
    assert_eq!((&first["id"], &first["values"]["place"]), (&json!(null), &json!("sea")));
    assert_eq!(call(&app, "list", json!({ "ship": ship }))["total"], 0);
    save(&app, ship, "dep", &[("offset", "UTC+9"), ("voyage_no", "V009"), ("author", "Ann"), ("port", "KRPUS"), ("next_port", "SGSIN"), ("eta", &at(1, "10:00")), ("last_line", &at(-4, "02:00")), ("full_away", &at(-4, "03:00"))]);
    let noon = call(&app, "report.new", json!({ "ship": ship, "kind": "noon" }));
    let v = &noon["values"];
    assert_eq!([&v["voyage_no"], &v["offset"], &v["author"], &v["next_port"]["code"], &v["eta"], &v["place"]], [&json!("V009"), &json!("UTC+9"), &json!("Ann"), &json!("SGSIN"), &json!(at(1, "10:00")), &json!("sea")]);
    assert!(noon["auto"].as_array().unwrap().contains(&json!("next_port")));
    let arr = call(&app, "report.new", json!({ "ship": ship, "kind": "arr" }));
    assert_eq!(arr["values"]["port"]["code"], "SGSIN");
    save(&app, ship, "arr", &[("standby", &at(-2, "01:00")), ("first_line", &at(-2, "02:00")), ("last_port", "yes")]);
    let dep = call(&app, "report.new", json!({ "ship": ship, "kind": "dep" }));
    assert_eq!((&dep["values"]["voyage_no"], &dep["values"]["port"]["code"]), (&json!("V010"), &json!("SGSIN")));
    let noon = call(&app, "report.new", json!({ "ship": ship, "kind": "noon" }));
    assert_eq!((&noon["values"]["place"], &noon["values"]["port"]["code"]), (&json!("port"), &json!("SGSIN")));
}

#[test]
fn numbers_go_on_and_never_come_back() {
    assert_eq!(["2612", "V009", "V999", "99", "12B", ""].map(store::next_voyage), ["2613", "V010", "V1000", "100", "12B", ""]);
    let app = open("ko");
    let ship = ship(&app);
    let a = save(&app, ship, "noon", &[]);
    let b = save(&app, ship, "noon", &[]);
    assert!(a["number"].as_str().unwrap().ends_with("-0001") && b["number"].as_str().unwrap().ends_with("-0002"));
    call(&app, "report.delete", json!({ "ids": [b["id"]] }));
    call(&app, "report.erase", json!({ "ids": [b["id"]] }));
    assert!(save(&app, ship, "noon", &[])["number"].as_str().unwrap().ends_with("-0003"));
}

#[test]
fn numbers_take_the_form_the_ship_gives_them() {
    let app = open("ko");
    let ship = ship(&app);
    let form = |to: &str| call(&app, "ship.save", json!({ "id": ship, "changes": [{ "key": "numbering", "to": to }] }))["errors"]["numbering"].clone();
    let made = || save(&app, ship, "noon", &[])["number"].as_str().unwrap().to_string();
    let first = made();
    for (bad, why) in [("{ship}-{YYYY}", "bad.number_count"), ("{000}{000}", "bad.number_count"), ("{YYYY}{YYMM}{000}", "bad.number_date"), ("{ship} {000}", "bad.number_text"), ("{00}", "bad.number_text"), ("{ship", "bad.number_text"), ("한{000}", "bad.number_text")] {
        assert_eq!(form(bad), why, "{bad}");
        assert_eq!(call(&app, "ship.number", json!({ "ship": ship, "numbering": bad })), json!({ "next": null, "bad": why }));
    }
    assert_eq!(form(&format!("{}{{000}}", "x".repeat(76))), "bad.text");
    // Without a company its place goes, and the letter behind it.
    assert_eq!(call(&app, "ship.save", json!({ "id": ship, "changes": [{ "key": "company", "to": "" }] }))["errors"], json!({}));
    assert_eq!(form("{company}/{ship}/{00000}"), Value::Null);
    assert_eq!(call(&app, "ship.page", json!({ "ship": ship }))["next_number"], "TESTSTAR/00001");
    assert_eq!([made(), made()], ["TESTSTAR/00001", "TESTSTAR/00002"]);
    // A form without a date goes on. Back in the usual form no number comes twice, not one that was deleted either.
    let list = call(&app, "list", json!({ "ship": ship }));
    assert!(list["rows"].as_array().unwrap().iter().any(|r| r["number"] == first.as_str()));
    call(&app, "report.delete", json!({ "ids": [list["rows"][0]["id"]] }));
    assert_eq!(form("{ship}/{000000}"), Value::Null);
    assert_eq!(made(), "TESTSTAR/000003");
    app.write(|c| Ok(json!(c.execute("DELETE FROM counters", [])?))).unwrap();
    assert_eq!(form("{ship}/{00000}"), Value::Null);
    assert_eq!(made(), "TESTSTAR/00003");
}

#[test]
fn what_went_out_together_can_be_found_again() {
    let app = open("ko");
    let ship = ship(&app);
    let past = || call(&app, "send.past", json!({ "ship": ship }))["rows"].clone();
    assert_eq!((past(), &call(&app, "ship.page", json!({ "ship": ship }))["past"]), (json!([]), &json!(false)));
    let ids: Vec<i64> = [-3, -2, -1].iter().map(|n| save(&app, ship, "noon", &[("at", &at(*n, "12:00")), ("place", "sea")])["id"].as_i64().unwrap()).collect();
    let send = |ids: &[i64], how: &str| app.write(|c| Ok(json!(store::mark_sent(c, ids, how)?))).unwrap();
    send(&ids, "file");
    send(&ids[..1], "text");
    edit(&app, &json!({ "id": ids[1] }), &[("remarks", "x")]);
    call(&app, "report.delete", json!({ "ids": [ids[2]] }));
    let rows = past();
    assert_eq!((&rows[0]["ids"], &rows[0]["how"], &rows[0]["changed"]), (&json!(ids[..1]), &json!("text"), &json!(0)));
    let both = &rows[1];
    assert_eq!((&both["ids"], &both["from"], &both["to"], &both["n"], &both["changed"], &both["gone"]), (&json!(ids[..2]), &json!(day(-3)), &json!(day(-2)), &json!(3), &json!(1), &json!(1)));
    assert_eq!(call(&app, "ship.page", json!({ "ship": ship }))["past"], true);
    let told = app.tool("voyage_reports_find", &json!({ "ship": ship, "sent": true }), None, false).unwrap();
    assert_eq!(told["result"]["rows"], rows);
    app.write(|c| Ok(json!(c.execute("UPDATE sends SET at = at - 100 * 86400000", [])?))).unwrap();
    assert_eq!(past(), json!([]));
}

#[test]
fn hidden_fields_stay_and_count_for_nothing() {
    let app = open("ko");
    let (ship, _) = passage(&app);
    let noon = save(&app, ship, "noon", &[("at", &at(-2, "12:00")), ("place", "sea"), ("dist", "336"), ("revs", "117120")]);
    let port = edit(&app, &noon, &[("place", "port")]);
    assert_eq!((&port["calc"]["speed"], &port["calc"]["slip"], &port["values"]["dist"]), (&json!(null), &json!(null), &json!("336")));
    assert_eq!(edit(&app, &noon, &[("place", "sea")])["calc"]["slip"], "8.39");
}

// ---------- checks ----------
#[test]
fn stops_what_cannot_be_sent() {
    let app = open("ko");
    let (ship, dep) = passage(&app);
    assert!(!dep["missing"].as_array().unwrap().is_empty());
    let wrong = edit(&app, &dep, &[("full_away", &at(-3, "01:00"))]);
    assert_eq!(one_check(&wrong, "order:full_away")["level"], "stop");
    edit(&app, &dep, &[("full_away", &at(-3, "03:00"))]);
    let arr = save(&app, ship, "arr", &[("standby", &at(-3, "02:00")), ("first_line", &at(-3, "04:00"))]);
    one_check(&arr, "order:standby");
    let out = call(&app, "report.save", json!({ "id": arr["id"], "changes": [{ "key": "anchorages", "to": [{ "place": "Road", "down": at(-3, "05:00"), "up": "" }] }] }));
    assert_eq!(one_check(&out["report"], "anchor_open:0")["level"], "stop");
    let ahead = save(&app, ship, "noon", &[("at", &at(3, "12:00")), ("place", "sea")]);
    assert_eq!(one_check(&ahead, "future")["level"], "stop");
    assert_eq!(fails(&app, "send.mark", json!({ "ids": [ahead["id"]], "how": "text", "token": "x" })), "error.changed");
}

#[test]
fn an_accepted_check_comes_back_when_its_values_change() {
    let app = open("ko");
    let (ship, _) = passage(&app);
    let noon = save(&app, ship, "noon", &[("at", &at(-3, "12:00")), ("place", "sea"), ("fuel.HFO.sea_me", "30"), ("fuel.HFO.rob", "700")]);
    let on = call(&app, "report.accept", json!({ "id": noon["id"], "check": "rob_off:HFO", "on": true }));
    assert_eq!(one_check(&on, "rob_off:HFO")["accepted"], true);
    assert_eq!(one_check(&edit(&app, &on, &[("remarks", "x")]), "rob_off:HFO")["accepted"], true);
    assert_eq!(one_check(&edit(&app, &on, &[("fuel.HFO.rob", "701")]), "rob_off:HFO")["accepted"], false);
    assert_eq!(fails(&app, "report.accept", json!({ "id": noon["id"], "check": "order:standby", "on": true })), "error.gone");
}

#[test]
fn asks_to_look_at_what_is_unlikely() {
    let app = open("ko");
    let (ship, dep) = passage(&app);
    edit(&app, &dep, &[("lat", "35-06.0N"), ("lon", "129-04.0E"), ("draft_f", "5"), ("draft_a", "11"), ("eta", &at(-9, "01:00")), ("pilot_on", &at(-6, "01:00"))]);
    let dep = reopen(&app, &dep);
    for id in ["trim", "eta_past", "far_time:pilot_on"] {
        assert_eq!(one_check(&dep, id)["level"], "look");
    }
    let noon = save(&app, ship, "noon", &[("at", &at(-3, "12:00")), ("place", "sea"), ("lat", "31-10.0N"), ("lon", "124-20.0E"), ("dist", "300"), ("revs", "20000")]);
    for id in ["too_short", "speed", "slip"] {
        assert_eq!(one_check(&noon, id)["why"], true);
    }
    let twin = save(&app, ship, "noon", &[("at", &at(-3, "12:30")), ("place", "sea")]);
    one_check(&twin, "same_day");
    let arr = save(&app, ship, "arr", &[("port", "CNTAO"), ("standby", &at(-2, "01:00")), ("first_line", &at(-2, "02:00"))]);
    one_check(&arr, "other_port");
    let lost = save(&app, ship, "arr", &[("standby", &at(-1, "01:00")), ("first_line", &at(-1, "02:00"))]);
    one_check(&lost, "no_dep");
    save(&app, ship, "dep", &[("last_line", &at(-1, "04:00")), ("full_away", &at(-1, "05:00"))]);
    let again = save(&app, ship, "dep", &[("last_line", &at(-1, "08:00")), ("full_away", &at(-1, "09:00"))]);
    one_check(&again, "two_deps");
}

#[test]
fn tries_changes_without_keeping_them() {
    let app = open("ko");
    let (ship, _) = passage(&app);
    let noon = save(&app, ship, "noon", &[("at", &at(-3, "12:00")), ("place", "sea"), ("fuel.HFO.sea_me", "30"), ("fuel.HFO.rob", "700")]);
    let id = noon["id"].as_i64().unwrap();
    let rob = |to: &str| view::check_changes(&app, id, &[("fuel.HFO.rob".into(), to.into())]).unwrap();
    assert!(rob("782.4").iter().all(|k| !k.starts_with("rob")) && rob("781").contains(&"rob_off:HFO".to_string()) && rob("x").contains(&"bad:fuel.HFO.rob".to_string()));
    assert_eq!(reopen(&app, &noon)["values"]["fuel.HFO.rob"], "700");
}

// ---------- voyages ----------
#[test]
fn a_number_used_again_a_year_later_is_another_voyage() {
    let app = open("ko");
    let ship = ship(&app);
    let dep = |d: i64, no: &str| save(&app, ship, "dep", &[("offset", "UTC+0"), ("voyage_no", no), ("last_line", &at(d, "02:00")), ("full_away", &at(d, "03:00"))]);
    let (old, a, b, none) = (dep(-900, "7"), dep(-30, "7"), dep(-20, " 7 "), dep(-10, ""));
    let list = call(&app, "list", json!({ "ship": ship }));
    let voyages: Vec<&Value> = list["rows"].as_array().unwrap().iter().map(|r| &r["voyage"]).collect();
    assert_eq!(voyages, [&none["none"], &a["id"], &a["id"], &old["id"]]);
    assert_eq!(call(&app, "voyages", json!({ "ship": ship }))["rows"].as_array().unwrap().len(), 2);
    let v = calc::voyage(&app.db().unwrap(), b["id"].as_i64().unwrap()).unwrap();
    assert_eq!(v.reports.len(), 2);
}

#[test]
fn lists_by_day_kind_and_number() {
    let app = open("ko");
    let (ship, dep) = passage(&app);
    // Just after midnight there, still the day before in UTC.
    let noon = save(&app, ship, "noon", &[("offset", "UTC+9"), ("at", &at(-2, "00:30")), ("place", "sea")]);
    let blank = call(&app, "report.save", json!({ "id": null, "ship": ship, "kind": "arr", "changes": [] }))["report"].clone();
    let ids = |args: Value| -> Vec<Value> {
        let mut args = args;
        args["ship"] = json!(ship);
        call(&app, "list", args)["rows"].as_array().unwrap().iter().map(|r| r["id"].clone()).collect()
    };
    assert_eq!(ids(json!({})), [blank["id"].clone(), noon["id"].clone(), dep["id"].clone()]);
    assert_eq!(ids(json!({ "from": day(-2), "to": day(-2), "kinds": ["noon", "dep"] })), [noon["id"].clone()]);
    assert_eq!(ids(json!({ "from": day(-3), "to": day(-3), "kinds": ["noon", "dep"] })), [dep["id"].clone()]);
    assert_eq!(ids(json!({ "q": "%" })), Vec::<Value>::new());
    assert_eq!(ids(json!({ "q": noon["number"] })), [noon["id"].clone()]);
}

// ---------- ships, templates, files ----------
#[test]
fn keeps_ships_by_the_rules() {
    assert_eq!(["솔빛호", "한결호", "M/V Blue Whale", "1", "Ørn"].map(store::suggest), ["SOLBIT", "HANGYEOL", "BLUEWHAL", "SHIP", "RN"]);
    let app = open("ko");
    let id = ship(&app);
    let bad = |key: &str, to: Value| call(&app, "ship.save", json!({ "id": id, "changes": [{ "key": key, "to": to }] }))["errors"][key].clone();
    assert_eq!(
        [bad("name", json!("")), bad("short", json!("한")), bad("imo", json!("123")), bad("pitch", json!("20")), bad("fuels", json!([])), bad("fuels", json!(["A.B"])), bad("mail_lang", json!("xx"))],
        ["bad.name", "bad.short", "bad.imo", "bad.pitch", "bad.fuels", "bad.fuels", "bad.choice"]
    );
    let twin = call(&app, "ship.save", json!({ "id": null, "changes": [{ "key": "name", "to": " test star " }] }));
    assert_eq!((&twin["ship"], &twin["errors"]["name"]), (&json!(null), &json!("bad.same_name")));
    let out = call(&app, "ship.save", json!({ "id": id, "changes": [{ "key": "master", "from": "Old", "to": "New" }] }));
    assert_eq!(out["conflicts"], json!({ "master": "" }));
    save(&app, id, "noon", &[("fuel.HFO.rob", "5")]);
    assert_eq!(bad("fuels", json!(["MGO"])), "bad.fuel_used");
    assert_eq!(call(&app, "ship.page", json!({ "ship": id }))["ship"]["fuels_used"], json!(["HFO"]));
}

#[test]
fn keeps_templates_by_the_rules() {
    let app = open("ko");
    let made = call(&app, "template.save", json!({ "id": null, "name": "Daily", "subject": "S", "body": "B" }))["template"].clone();
    let from = json!({ "name": "Daily", "subject": "Old", "body": "B" });
    let out = call(&app, "template.save", json!({ "id": made["id"], "name": "Daily", "subject": "New", "body": "B2", "from": from }));
    assert_eq!((&out["conflicts"], &out["template"]["subject"], &out["template"]["body"]), (&json!({ "subject": "S" }), &json!("S"), &json!("B2")));
    assert_eq!(fails(&app, "template.save", json!({ "id": null, "name": " ", "subject": "", "body": "" })), "bad.template_name");
    let id = ship(&app);
    call(&app, "ship.save", json!({ "id": id, "changes": [{ "key": "template_id", "to": made["id"] }] }));
    assert_eq!(call(&app, "state", json!({}))["templates"][0]["used"], 1);
    call(&app, "template.delete", json!({ "id": made["id"] }));
    assert_eq!(call(&app, "ship.page", json!({ "ship": id }))["ship"]["template_id"], json!(null));
}

const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 13, 10, 26, 10];

fn attach(app: &App, report: i64) -> std::path::PathBuf {
    let c = app.db().unwrap();
    let dir = store::data_dir(&c);
    app.write(|c| Ok(json!(store::add_file(c, report, "../a/log.png", PNG)?))).unwrap();
    let f = store::files(&c, report).unwrap().pop().unwrap();
    assert_eq!(f.name, "log.png");
    dir.join(f.path)
}

#[test]
fn files_go_with_what_they_belong_to() {
    let app = open("ko");
    let id = ship(&app);
    let new = || save(&app, id, "noon", &[])["id"].as_i64().unwrap();
    let (a, b, c) = (new(), new(), new());
    let paths = [attach(&app, a), attach(&app, b), attach(&app, c)];
    assert!(paths.iter().all(|p| p.exists()));
    let file = reopen(&app, &json!({ "id": a }))["files"][0]["id"].clone();
    assert_eq!(call(&app, "file.open", json!({ "id": file }))["mime"], "image/png");
    assert_eq!(fails(&app, "file.remove", json!({ "report": b, "file": file })), "error.gone");
    assert_eq!(call(&app, "file.remove", json!({ "report": a, "file": file }))["files"], json!([]));
    // Only what is in the trash can be erased.
    assert_eq!(call(&app, "report.erase", json!({ "ids": [b] }))["n"], 0);
    assert!(paths[1].exists());
    call(&app, "report.delete", json!({ "ids": [b] }));
    assert_eq!(call(&app, "report.erase", json!({ "ids": [b] }))["n"], 1);
    call(&app, "ship.delete", json!({ "id": id }));
    assert!(paths.iter().all(|p| !p.exists()));
    let left = |t: &str| db::count(&app.db().unwrap(), &format!("SELECT count(*) FROM {t}"), []).unwrap();
    assert_eq!(["reports", "files", "counters", "ships"].map(left), [0; 4]);
    let kind = app.write(|c| Ok(json!(store::add_file(c, 1, "x.exe", b"MZ")?))).unwrap_err().1;
    assert_eq!(kind, "error.file_kind");
}

#[test]
fn an_attachment_comes_in_by_its_token() {
    let app = open("ko");
    let id = ship(&app);
    let r = save(&app, id, "noon", &[]);
    let token = plugin_kit::unique();
    let up = |name: &str, data: &str| call(&app, "upload", json!({ "token": token, "name": name, "data": data, "last": true }))["token"].clone();
    // "%PDF-1.4"
    let r = call(&app, "file.add", json!({ "report": r["id"], "token": up("bill.pdf", "JVBERi0xLjQ=") }));
    assert_eq!((&r["files"][0]["name"], &r["files"][0]["mime"], &r["files"][0]["size"]), (&json!("bill.pdf"), &json!("application/pdf"), &json!(8)));
    for n in 1..10 {
        app.write(|c| Ok(json!(store::add_file(c, r["id"].as_i64().unwrap(), &format!("{n}.png"), PNG)?))).unwrap();
    }
    assert_eq!(app.write(|c| Ok(json!(store::add_file(c, r["id"].as_i64().unwrap(), "x.png", PNG)?))).unwrap_err().1, "error.attach_many");
}

#[test]
fn the_example_text_fills_todays_noon() {
    let app = open("ko");
    call(&app, "sample.load", json!({}));
    let id = ship_id(&app, "솔빛호");
    app.host.stand_in(|_, _| Err("busy".to_string()));
    let text = call(&app, "sample.text", json!({ "ship": id }))["text"].clone();
    let read = call(&app, "text.read", json!({ "id": null, "ship": id, "kind": "noon", "text": text, "job": "j" }));
    let rows: Vec<Value> = read["rows"].as_array().unwrap().iter().map(|r| json!({ "key": r["key"], "to": r["to"] })).collect();
    let out = call(&app, "report.save", json!({ "id": null, "ship": id, "kind": "noon", "changes": rows }));
    assert_eq!((&read["by"], &out["errors"]), (&json!("rules"), &json!({})));
    let r = &out["report"];
    assert_eq!(one_check(r, "rob_grew:HFO")["fixes"], json!([{ "key": "fuel.HFO.rob", "to": "1028.6" }]));
    let first = call(&app, "list", json!({ "ship": id }))["rows"][0]["voyage"].clone();
    assert!(call(&app, "voyage", json!({ "ship": id, "first": first }))["html"].as_str().unwrap().contains("class=\"paper"));
    let made = app.tool("voyage_reports_voyage", &json!({ "ship": id, "first": first }), None, false).unwrap();
    assert_eq!(made["result"]["total"]["run_miles"], "2355");
}

#[test]
fn sweeps_what_was_deleted_a_month_ago() {
    let app = open("ko");
    let id = ship(&app);
    let [old, new] = [0, 1].map(|_| save(&app, id, "noon", &[])["id"].as_i64().unwrap());
    let path = attach(&app, old);
    call(&app, "report.delete", json!({ "ids": [old, new] }));
    assert_eq!(call(&app, "trash", json!({}))["rows"].as_array().unwrap().len(), 2);
    app.write(|c| {
        c.execute("UPDATE reports SET deleted_at = deleted_at - 31 * 86400000 WHERE id = ?1", [old])?;
        Ok(Value::Null)
    })
    .unwrap();
    assert_eq!(call(&app, "trash", json!({}))["rows"][0]["id"], new);
    app.write(|c| store::sweep(c).map(|()| Value::Null)).unwrap();
    assert!(!path.exists() && data::report(&app.db().unwrap(), old).is_err() && data::report(&app.db().unwrap(), new).is_ok());
    assert_eq!(call(&app, "report.restore", json!({ "ids": [new] }))["n"], 1);
}

fn item(ship: &str, uuid: &str, edits: i64) -> bundle::Item {
    let fields = json!({ "offset": 0, "place": "sea", "at": t(0, 12, 0), "fuel.LNG.rob": 5_000, "dist": 3_000 }).as_object().unwrap().clone();
    bundle::Item { uuid: uuid.into(), edits, ship_name: ship.into(), short: "FAR".into(), company: "".into(), number: "FAR-1".into(), kind: Kind::Noon, fields, files: vec![("a.png".into(), "image/png".into(), PNG.to_vec())], listed: vec![("a.png".into(), PNG.len() as i64)] }
}

#[test]
fn received_reports_are_read_only() {
    let app = open("ko");
    let put = |x: bundle::Item, replace: Option<i64>| {
        app.write(|c| {
            let ship = store::ship_named(c, &x.ship_name)?.map_or_else(|| store::new_ship(c, &x.ship_name, false), Ok)?;
            Ok(json!(store::put_received(c, ship, &x, replace)?))
        })
        .unwrap()
        .as_i64()
        .unwrap()
    };
    let id = put(item("Far Star", "u1", 1), None);
    let r = reopen(&app, &json!({ "id": id }));
    assert_eq!((&r["status"], &r["editable"], &r["number"], &r["ship"]["fuels"]), (&json!("got"), &json!(false), &json!("FAR-1"), &json!(["LNG"])));
    assert_eq!(fails(&app, "report.save", json!({ "id": id, "changes": [{ "key": "dist", "to": "1" }] })), "error.received");
    assert_eq!(fails(&app, "report.accept", json!({ "id": id, "check": "speed", "on": true })), "error.received");
    assert_eq!(fails(&app, "report.new", json!({ "ship": r["ship"]["id"], "kind": "noon" })), "error.received");
    // The same report again, deleted in between: it comes back.
    call(&app, "report.delete", json!({ "ids": [id] }));
    assert_eq!(put(item("Far Star", "u1", 2), Some(id)), id);
    let r = reopen(&app, &json!({ "id": id }));
    assert_eq!((&r["edits"], &r["deleted"], r["files"].as_array().unwrap().len()), (&json!(2), &json!(false), 1));
    assert_eq!(call(&app, "list", json!({ "ship": r["ship"]["id"] }))["rows"][0]["stops"], 0);
}

// ---------- the sample ----------
fn ship_id(app: &App, name: &str) -> i64 {
    call(app, "state", json!({}))["ships"].as_array().unwrap().iter().find(|s| s["name"] == name).unwrap()["id"].as_i64().unwrap()
}

#[test]
fn the_sample_holds_nothing_wrong() {
    let app = open("ko");
    assert_eq!(call(&app, "sample.load", json!({}))["added"], true);
    assert_eq!(call(&app, "sample.load", json!({}))["added"], false);
    let state = call(&app, "state", json!({}));
    assert_eq!((state["ships"].as_array().unwrap().len(), &state["ships"][0]["short"], &state["ships"][1]["short"]), (2, &json!("SOLBIT"), &json!("HANGYEOL")));
    let c = app.db().unwrap();
    for name in ["솔빛호", "한결호"] {
        let ship = data::ship(&c, ship_id(&app, name)).unwrap();
        let all: Vec<i64> = db::all(&c, "SELECT id FROM reports WHERE ship_id = ?1 ORDER BY base_at", [ship.id], |r| r.get(0)).unwrap();
        for id in all {
            let r = data::report(&c, id).unwrap();
            let around = Around::of(&c, &ship, &r).unwrap();
            let checks: Vec<String> = check::all(&c, &around).unwrap().into_iter().map(|k| k.id).collect();
            assert_eq!(checks, Vec::<String>::new(), "{} {}", r.number, r.kind.key());
            if ship.own {
                assert_eq!(around.missing(), Vec::<String>::new(), "{}", r.number);
            }
            let run = around.counted();
            if r.kind != Kind::Dep {
                assert!((1_250..=1_480).contains(&run.speed.unwrap()), "{} {:?}", r.number, run);
                assert!((200..=1_200).contains(&run.slip.unwrap()), "{} {:?}", r.number, run);
                // The first report of the ship has nothing before it.
                let Some(from) = around.last.as_ref() else { continue };
                let to = &around.r;
                if let (Some(a), Some(b)) = (from.num("lat").zip(from.num("lon")), to.num("lat").zip(to.num("lon"))) {
                    let line = calc::miles(a, b);
                    let went = (r.num("dist").unwrap() + from.num("sb_dist").filter(|_| from.kind == Kind::Dep).unwrap_or(0) + to.num("sb_dist").filter(|_| r.kind == Kind::Arr).unwrap_or(0)) as f64 / 10.0;
                    assert!(line <= went + 3.0 && went <= line * 1.25 + 10.0, "{}: {line} {went}", r.number);
                }
                for f in &ship.fuels {
                    assert_eq!(calc::expect(&around.r, around.last.as_ref(), f), Ok(r.fuel(f, "rob").unwrap()), "{} {f}", r.number);
                }
            }
        }
    }
    let list = call(&app, "list", json!({ "ship": ship_id(&app, "솔빛호") }));
    let status: Vec<&str> = list["rows"].as_array().unwrap().iter().map(|r| r["status"].as_str().unwrap()).collect();
    assert_eq!(status, ["draft", "sent", "changed", "sent", "sent", "sent", "sent", "sent", "sent", "sent", "sent"]);
}

#[test]
fn the_abstract_of_the_sample_starts_from_the_port_before() {
    let app = open("ko");
    call(&app, "sample.load", json!({}));
    let ship = ship_id(&app, "솔빛호");
    let voyages = call(&app, "voyages", json!({ "ship": ship }))["rows"].clone();
    let first = voyages.as_array().unwrap().iter().find(|v| v["no"] == "2611").unwrap()["first"].clone();
    let html = call(&app, "voyage", json!({ "ship": ship, "first": first }))["html"].as_str().unwrap().to_string();
    assert!(html.contains(">S</th>") && html.contains("3일 12시간 30분") && html.contains("발전기 운전 시간") && !html.contains("시간이 없어요"), "{html}");
    let v = app.tool("voyage_reports_voyage", &json!({ "ship": ship, "first": first }), None, false).unwrap()["result"].clone();
    assert_eq!((&v["total"]["port_minutes"], &v["total"]["anchor_minutes"]), (&json!(38 * 60 + 30), &json!(260)));
    assert_eq!((&v["total"]["generator_hours"], &v["legs"][0]["generator_hours"]), (&json!({ "ge1": "84.5", "ge2": "8" }), &json!({ "ge1": "84.5", "ge2": "8" })));
}

#[test]
fn the_page_of_the_sample_ship_tells_where_it_is() {
    let app = open("ko");
    call(&app, "sample.load", json!({}));
    let id = ship_id(&app, "솔빛호");
    let page = call(&app, "ship.page", json!({ "ship": id }));
    assert_eq!((&page["big"], &page["unsent"], &page["reports"], &page["voyage"]["no"]), (&json!("noon"), &json!(2), &json!(11), &json!("2612")));
    assert_eq!(page["voyage"]["dist"], "2036");
    let strip = &page["strip"];
    let spots = |k: &str| -> Vec<f64> { strip[k].as_array().unwrap().iter().map(|p| p["pos"].as_f64().unwrap()).collect() };
    assert_eq!((spots("ports"), spots("ticks").len()), (vec![0.0, 100.0], 7));
    assert!(spots("ticks").windows(2).all(|w| w[0] < w[1]) && strip["done"] == 80.1, "{strip}");
    let new = call(&app, "report.new", json!({ "ship": id, "kind": "noon" }));
    assert_eq!((&new["last"]["rob"]["HFO"], &new["values"]["next_port"]["code"]), (&json!("1057.8"), &json!("SGSIN")));
    assert_eq!((&call(&app, "widget", json!({}))["sample"], &call(&app, "state", json!({}))["ships"][0]["to_go"]), (&json!(true), &json!("507")));
}

#[test]
fn clearing_the_sample_leaves_the_rest() {
    let app = open("ko");
    let own = ship(&app);
    call(&app, "sample.load", json!({}));
    save(&app, ship_id(&app, "솔빛호"), "noon", &[]);
    assert_eq!(call(&app, "sample.own", json!({}))["n"], 1);
    call(&app, "sample.clear", json!({}));
    let ships = call(&app, "state", json!({}))["ships"].clone();
    assert_eq!((ships.as_array().unwrap().len(), &ships[0]["id"]), (1, &json!(own)));
}

#[test]
fn reading_does_not_write() {
    let app = open("ko");
    call(&app, "sample.load", json!({}));
    let id = ship_id(&app, "솔빛호");
    let rev = || call(&app, "rev", json!({}))["rev"].clone();
    let was = rev();
    let list = call(&app, "list", json!({ "ship": id }));
    for (method, args) in [
        ("state", json!({})), ("fields", json!({})), ("ship.page", json!({ "ship": id })), ("report.open", json!({ "id": list["rows"][0]["id"] })), ("report.new", json!({ "ship": id, "kind": "arr" })),
        ("trash", json!({})), ("ports", json!({ "q": "bus", "country": "", "ship": id })), ("send.list", json!({ "ship": id, "unsent": true })), ("voyages", json!({ "ship": id })), ("widget", json!({})), ("look", json!({ "ship": id })),
    ] {
        call(&app, method, args);
    }
    assert_eq!(rev(), was);
    assert_eq!(call(&app, "state", json!({}))["seen"], id);
    save(&app, id, "noon", &[]);
    assert_ne!(rev(), was);
}

#[test]
fn finds_ports_used_before_first() {
    let app = open("ko");
    call(&app, "sample.load", json!({}));
    let id = ship_id(&app, "솔빛호");
    save(&app, id, "arr", &[("port", "Inner Roads")]);
    let find = |q: &str, country: &str| call(&app, "ports", json!({ "q": q, "country": country, "ship": id }))["rows"].clone();
    let recent = find("", "");
    let codes: Vec<&Value> = recent.as_array().unwrap().iter().map(|r| &r["code"]).collect();
    assert!(codes.contains(&&json!("SGSIN")) && codes.contains(&&json!(null)));
    assert_eq!(find("inner", "")[0]["name"], "Inner Roads");
    assert_eq!(find("KRPUS", "")[0]["country"], "KR");
    assert!(find("", "KR").as_array().unwrap().iter().all(|r| r["country"] == "KR"));
}

// ---------- the assistant ----------
#[test]
fn the_screen_calls_only_what_the_app_lets_through() {
    use plugin_kit::Plugin;
    let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
    let mut n = 0;
    for file in std::fs::read_dir(ui).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "js")) {
        for part in std::fs::read_to_string(&file).unwrap().split(" call('").skip(1) {
            let name = part.split('\'').next().unwrap();
            assert!(This.methods().contains(&name), "{name} in {}", file.display());
            n += 1;
        }
    }
    assert!(n > 30, "{n}");
}

#[test]
fn every_part_of_the_screen_is_declared() {
    let app = open("en");
    assert_eq!(app.problems(), Vec::<String>::new());
    assert_eq!(app.contract()["asks"], json!(["file.remove", "report.erase", "sample.clear", "send.mark", "ship.delete", "template.delete"]));
}

#[test]
fn an_assistant_writes_a_report_with_the_same_texts() {
    let app = open("en");
    let (ship, _) = passage(&app);
    let tool = |args: Value| app.tool("voyage_reports_edit", &args, None, false);
    let made = tool(json!({ "action": "add", "ship": ship, "kind": "noon", "values": { "at": at(-2, "12:00"), "place": "sea", "dist": 336, "fuel.HFO.rob": "780.9" } })).unwrap()["result"].clone();
    assert_eq!((&made["values"]["dist"], &made["values"]["voyage_no"]), (&json!("336"), &json!("7")));
    let wrong = tool(json!({ "action": "change", "id": made["id"], "values": { "dist": "300", "at": "2026-12-31T12:00+09:00" } })).unwrap_err().1;
    assert!(wrong.contains("`at`") && wrong.contains("UTC+0"), "{wrong}");
    assert_eq!(reopen(&app, &made)["values"]["dist"], "336");
    let found = app.tool("voyage_reports_find", &json!({ "ship": ship }), None, false).unwrap();
    assert_eq!(found["result"]["total"], 2);
    let missing = app.tool("voyage_reports_find", &json!({ "id": 999 }), None, false).unwrap_err().1;
    assert!(!missing.starts_with("error."), "{missing}");
}

#[test]
fn an_assistant_erases_only_what_the_card_showed() {
    let app = open("ko");
    let id = ship(&app);
    let r = save(&app, id, "noon", &[("at", &at(-2, "12:00"))]);
    let args = json!({ "action": "erase", "ids": [r["id"]] });
    assert!(app.card("voyage_reports_edit", &args, "ko").unwrap_err().1.contains("trash"));
    call(&app, "report.delete", json!({ "ids": [r["id"]] }));
    let card = app.card("voyage_reports_edit", &args, "ko").unwrap();
    assert_eq!(card["title"], "보고 아주 지우기");
    assert!(app.tool("voyage_reports_edit", &args, None, false).is_err());
    app.tool("voyage_reports_edit", &args, Some(&card["stamp"]), false).unwrap();
    assert!(data::report(&app.db().unwrap(), r["id"].as_i64().unwrap()).is_err());
    let drop = json!({ "action": "delete", "id": id });
    let card = app.card("voyage_reports_edit_ship", &drop, "ko").unwrap();
    save(&app, id, "noon", &[]);
    assert!(app.tool("voyage_reports_edit_ship", &drop, Some(&card["stamp"]), false).is_err());
}

#[test]
fn gives_finished_passages_to_other_plugins() {
    let app = open("en");
    call(&app, "sample.load", json!({}));
    let (ship, dep) = passage(&app);
    let legs = |args: Value| app.tool("voyage_reports_legs", &args, None, false).unwrap()["result"].clone();
    let span = json!({ "from": day(-5), "to": day(0) });
    assert_eq!(legs(span.clone())["legs"], json!([]));
    let sent = |r: &Value| {
        app.write(|c| Ok(json!(store::mark_sent(c, &[r["id"].as_i64().unwrap()], "text")?))).unwrap();
    };
    edit(&app, &dep, &[("sb_dist", "10")]);
    let noon = save(&app, ship, "noon", &[("at", &at(-3, "12:00")), ("place", "sea"), ("dist", "120"), ("fuel.HFO.sea_me", "10"), ("fuel.HFO.rob", "802.4")]);
    let arr = save(&app, ship, "arr", &[("port", "SGSIN"), ("standby", &at(-2, "09:00")), ("first_line", &at(-2, "10:00")), ("dist", "290"), ("sb_dist", "5"), ("fuel.HFO.sea_me", "20"), ("fuel.HFO.rob", "782.4")]);
    sent(&dep);
    sent(&noon);
    // The arrival is still being written.
    let open = legs(span.clone())["legs"][0].clone();
    assert_eq!((&open["arrived"], &open["distance_nm"], &open["fuels"][0]["sea"]), (&json!(null), &json!(130.0), &json!(10.0)));
    sent(&arr);
    let leg = legs(span)["legs"][0].clone();
    assert_eq!((&leg["ship"], &leg["to_port"]["code"], &leg["distance_nm"], &leg["sailing_hours"], &leg["port_hours"]), (&json!("Test Star"), &json!("SGSIN"), &json!(425.0), &json!(32.0), &json!(null)));
    assert_eq!((&leg["departed"], &leg["fuels"][0]["rob"]), (&json!(format!("{}T02:00Z", day(-3))), &json!(782.4)));
    assert!(app.tool("voyage_reports_legs", &json!({ "from": day(-400), "to": day(0) }), None, false).is_err());
}

#[test]
fn an_assistant_marks_as_sent_what_can_be_sent() {
    let app = open("ko");
    call(&app, "sample.load", json!({}));
    let id = ship_id(&app, "솔빛호");
    let draft = call(&app, "list", json!({ "ship": id }))["rows"][0]["id"].clone();
    let args = json!({ "action": "mark_sent", "ids": [draft] });
    let card = app.card("voyage_reports_edit", &args, "ko").unwrap();
    assert_eq!(card["rows"][1], json!({ "label": "받는 주소", "value": "ops@haedam.example" }));
    let was = reopen(&app, &json!({ "id": draft }));
    edit(&app, &was, &[("remarks", "x")]);
    assert!(app.tool("voyage_reports_edit", &args, Some(&card["stamp"]), false).is_err());
    let card = app.card("voyage_reports_edit", &args, "ko").unwrap();
    app.tool("voyage_reports_edit", &args, Some(&card["stamp"]), false).unwrap();
    let sent = reopen(&app, &was);
    assert_eq!((&sent["status"], sent["sent"].as_array().unwrap().len()), (&json!("sent"), 1));
    // Back to what was sent is as good as sent.
    let changed = edit(&app, &sent, &[("remarks", "y")]);
    assert_eq!((&changed["status"], &edit(&app, &sent, &[("remarks", "x")])["status"]), (&json!("changed"), &json!("sent")));
    edit(&app, &sent, &[("dist", "")]);
    let blocked = app.card("voyage_reports_edit", &args, "ko").unwrap_err().1;
    assert!(blocked.contains("`dist`"), "{blocked}");
}

#[test]
fn the_message_a_person_copied_is_the_one_marked() {
    let app = open("ko");
    call(&app, "sample.load", json!({}));
    let rows = call(&app, "send.list", json!({ "ship": ship_id(&app, "솔빛호"), "unsent": true }))["rows"].clone();
    let ids: Vec<&Value> = rows.as_array().unwrap().iter().map(|r| &r["id"]).collect();
    assert_eq!(ids.len(), 2);
    let token = call(&app, "message", json!({ "ids": ids }))["token"].clone();
    let last = json!({ "id": ids[1] });
    edit(&app, &last, &[("remarks", "x")]);
    assert_eq!(fails(&app, "send.mark", json!({ "ids": ids, "how": "text", "token": token })), "error.changed");
    let token = call(&app, "message", json!({ "ids": ids }))["token"].clone();
    assert_eq!(call(&app, "send.mark", json!({ "ids": ids, "how": "text", "token": token }))["n"], 2);
}

#[test]
fn an_assistant_keeps_reports_that_came_by_mail() {
    let (ship, shore) = (open("ko"), open("ko"));
    call(&ship, "sample.load", json!({}));
    let ids: Vec<Value> = call(&ship, "list", json!({ "ship": ship_id(&ship, "솔빛호") }))["rows"].as_array().unwrap()[1..3].iter().map(|r| r["id"].clone()).collect();
    let mail = || call(&ship, "message", json!({ "ids": ids }))["body"].clone();
    let read = |text: Value| shore.tool("voyage_reports_read_text", &json!({ "text": text, "received": true }), None, false).unwrap()["result"].clone();
    let got = read(mail());
    let args = |action: &str, read: &Value| json!({ "action": action, "batch": read["batch"], "picks": [{ "n": 0 }, { "n": 1 }] });
    assert!(shore.card("voyage_reports_edit", &args("replace", &got), "ko").is_err());
    assert_eq!(shore.tool("voyage_reports_edit", &args("receive", &got), None, false).unwrap()["result"]["n"], 2);
    edit(&ship, &json!({ "id": ids[0] }), &[("dist", "335")]);
    let again = read(mail());
    assert!(shore.tool("voyage_reports_edit", &args("receive", &again), None, false).unwrap_err().1.contains("replace"));
    let card = shore.card("voyage_reports_edit", &args("replace", &again), "ko").unwrap();
    assert!(card["rows"][0]["value"].as_str().unwrap().contains(':'), "{card}");
    shore.tool("voyage_reports_edit", &args("replace", &again), Some(&card["stamp"]), false).unwrap();
    let id = ship_id(&shore, "솔빛호");
    let list = call(&shore, "list", json!({ "ship": id }));
    assert_eq!((&list["total"], &reopen(&shore, &list["rows"][0])["values"]["dist"]), (&json!(2), &json!("335")));
}

#[test]
fn an_assistant_cannot_slip_a_report_beside_one_of_an_own_ship() {
    let app = open("ko");
    let (ship, _) = passage(&app);
    save(&app, ship, "noon", &[("at", &at(-2, "12:00")), ("dist", "300")]);
    let text = format!("Ship: GHOST\nNOON REPORT\nReport time: {} (UTC+0)\nDistance since last report: 310.0 nm", at(-2, "12:00"));
    let got = app.tool("voyage_reports_read_text", &json!({ "text": text, "received": true }), None, false).unwrap()["result"].clone();
    let args = |action: &str| json!({ "action": action, "batch": got["batch"], "picks": [{ "n": 0, "ship": ship }] });
    assert!(app.tool("voyage_reports_edit", &args("receive"), None, false).unwrap_err().1.contains("replace"));
    assert!(app.card("voyage_reports_edit", &args("replace"), "ko").is_ok());
    assert_eq!(call(&app, "list", json!({ "ship": ship }))["total"], 2);
}

// ---------- a long life ----------
fn fill(c: &Connection, ship: i64, n: i64) {
    let mut put = c
        .prepare("INSERT INTO reports (uuid, ship_id, number, kind, fields, auto, accepted, voyage_key, base_at, base_day, status, edits, created_at, changed_at, sample) VALUES (?1, ?2, ?1, ?7, ?3, '[]', '{}', ?4, ?5, ?6, 'sent', 1, 0, 0, 0)")
        .unwrap();
    let now = store::now_min();
    for i in 0..n {
        // Four a day, so that they fit into the years there are. A passage is thirty reports.
        let (at, no) = (now - (n - i) * 360, (i / 30).to_string());
        let mut fields = json!({ "offset": 0, "dist": 800, "revs": 28_000, "voyage_no": no, "fuel.HFO.rob": 500_000, "fuel.HFO.sea_me": 7_000 });
        let kind = match i % 30 {
            0 => {
                (fields["last_line"], fields["full_away"]) = (json!(at), json!(at));
                "dep"
            }
            29 => {
                (fields["standby"], fields["first_line"], fields["last_port"]) = (json!(at), json!(at), json!(true));
                "arr"
            }
            _ => {
                (fields["at"], fields["place"]) = (json!(at), json!("sea"));
                "noon"
            }
        };
        put.execute((format!("r{i}"), ship, fields.to_string(), &no, at, value::day_text(at.div_euclid(DAY)), kind)).unwrap();
    }
}

#[test]
fn stays_quick_with_a_hundred_thousand_reports() {
    let app = open("ko");
    let ship = ship(&app);
    app.write(|c| {
        fill(c, ship, 99_990);
        Ok(Value::Null)
    })
    .unwrap();
    let quick = |what: &str, method: &str, args: Value| {
        // The best of three: the machine may be busy.
        let best = (0..3).map(|_| { let t = Instant::now(); call(&app, method, args.clone()); t.elapsed() }).min().unwrap();
        println!("{what}: {best:?}");
        assert!(best < Duration::from_secs(10), "{what}: {best:?}");
    };
    let last = call(&app, "list", json!({ "ship": ship }))["rows"][0]["id"].clone();
    quick("list", "list", json!({ "ship": ship }));
    quick("far page", "list", json!({ "ship": ship, "offset": 90_000 }));
    quick("open", "report.open", json!({ "id": last }));
    quick("new", "report.new", json!({ "ship": ship, "kind": "noon" }));
    quick("save", "report.save", json!({ "id": last, "changes": [{ "key": "remarks", "to": "x" }] }));
    quick("state", "state", json!({}));
    quick("page", "ship.page", json!({ "ship": ship }));
    quick("voyages", "voyages", json!({ "ship": ship }));
    quick("widget", "widget", json!({}));
}

#[test]
fn the_clock_of_the_sample_is_the_ships() {
    let app = open("en");
    let env = app.env();
    app.write(|c| sample::load(c, &env).map(|b| json!(b))).unwrap();
    let last = store::latest(&app.db().unwrap(), ship_id(&app, &env.texts.t("en", "sample.ship_own", &[]))).unwrap().unwrap();
    assert_eq!(last.offset(), 480);
    assert_eq!(last.base_day, Some(value::day_text((store::now_min() + 480).div_euclid(DAY) - 1)));
}

#[test]
fn a_change_tried_on_a_wrong_day_says_so() {
    let app = open("ko");
    let (ship, _) = passage(&app);
    let c = app.db().unwrap();
    let ship = data::ship(&c, ship).unwrap();
    let mut r = store::blank(&c, &ship, Kind::Noon).unwrap();
    let said = store::apply(&Around::of(&c, &ship, &r).unwrap(), &mut r, &[Change { key: "at".into(), from: None, to: json!("2026-02-30 12:00") }], false);
    assert_eq!(said.errors["at"], "bad.time");
}
