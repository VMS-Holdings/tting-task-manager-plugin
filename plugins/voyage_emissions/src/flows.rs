//! What the screen and the assistants do, end to end on a file of their own.
use crate::app::App;
use crate::rpc::{Fault, Rpc, digest, lock};
use crate::contract::{self, EDIT_FUEL, EDIT_REPORT, EDIT_SHIP, EDIT_STATEMENT, EDITS, EXPORT, ANNUAL, REPORTS, STATEMENTS, STATUS, VOYAGES};
use crate::{codes, csv, doc, format, parse, sample, store, time, tools};
use serde_json::{Value, json};
use std::sync::Arc;

const NOON: &str = "NOON REPORT 14 NOV 2026 1200LT (UTC+8)\nDIST 336 NM\nSTEAMING 24.0 HRS\nHFO ME 31.5 MT, MGO AE 1.2 MT\nROB HFO 812.4 MGO 96.0";

fn at(text: &str) -> i64 {
    let n: Vec<i64> = text.split(['-', ' ', ':']).map(|x| x.parse().unwrap()).collect();
    time::at(n[0], n[1], n[2], n[3], n[4]).unwrap()
}

#[track_caller]
fn near(v: &Value, want: f64, digits: i32) {
    let got = v.as_f64().unwrap_or(f64::NAN);
    assert!((got - want).abs() <= 0.5001 * 10f64.powi(-digits), "{got} is not {want}");
}

#[track_caller]
fn ok(app: &App, name: &str, args: Value) -> Value {
    let v = app.call(name, &args).unwrap_or_else(|Fault(_, e)| panic!("{name}: {e}"));
    assert_eq!(v["ok"], true, "{name}: {v}");
    v
}

#[track_caller]
fn ask(app: &App, name: &str, args: Value) -> Value {
    app.call(name, &args).unwrap_or_else(|Fault(_, e)| panic!("{name}: {e}"))
}

fn says(app: &App, f: impl Fn(&Value) -> Result<Value, String> + Send + Sync + 'static) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| f(p).map(|v| json!({ "value": v }))));
}

fn silent(app: &App) {
    says(app, |_| Err("off".into()));
}

fn port(code: &str) -> Value {
    crate::ports::Port::by_code(code).unwrap().json()
}

fn new_ship(app: &App, name: &str) -> i64 {
    ok(app, "ship.save", json!({ "ship": { "name": name, "kind": "bulk", "gt": 43_000, "dwt": 82_000, "ice": "", "lng_main": "", "lng_aux": "" } }))["id"].as_i64().unwrap()
}

fn report(ship: i64, when: &str, kind: &str, code: &str, dist: Option<f64>, used: &[(&str, &str, f64)]) -> Value {
    json!({ "ship": ship, "at": at(when), "kind": kind, "port": if code.is_empty() { Value::Null } else { port(code) }, "to_port": null, "purpose": "", "dist": dist, "cargo": null, "shore": null, "voyage_no": "", "note": "",
        "used": used.iter().map(|(f, m, t)| json!({ "fuel": f, "machine": m, "t": t })).collect::<Vec<_>>(), "rob": [], "taken": [] })
}

/// The voyage of the plan: A at sea, B in port, E kept out, and a charterer. Gives the ship and the party.
fn settled(app: &App, share: f64) -> (i64, i64) {
    let ship = new_ship(app, "Paper Finch");
    for r in [
        report(ship, "2026-08-01 00:00", "dep", "KRPUS", None, &[]),
        report(ship, "2026-08-16 00:00", "noon", "", Some(4680.0), &[("HFO", "main", 338.0), ("MGO", "aux", 2.0)]),
        report(ship, "2026-08-18 00:00", "noon", "", Some(208.0), &[("HFO", "main", 8.0), ("MGO", "aux", 16.0)]),
        report(ship, "2026-09-05 00:00", "arr", "NLRTM", Some(6100.0), &[("HFO", "main", 454.0), ("MGO", "aux", 2.0)]),
        report(ship, "2026-09-09 00:00", "dep", "NLRTM", None, &[("MGO", "aux", 15.0)]),
    ] {
        ok(app, "report.save", json!({ "report": r }));
    }
    ok(app, "offhire.save", json!({ "offhire": { "ship": ship, "start": at("2026-08-16 06:00"), "stop": at("2026-08-17 20:00"), "reason": "offhire", "used": [{ "fuel": "MGO", "machine": "aux", "t": 12.0 }], "note": "" } }));
    let party = ok(app, "party.save", json!({ "party": { "ship": ship, "name": "Amber Kite & <Sons>", "start": at("2026-08-01 00:00"), "stop": null, "share": share, "eu": true, "uk": false, "fueleu": true } }));
    (ship, party["id"].as_i64().unwrap())
}

fn voyage_ask(app: &App, ship: i64, party: i64) -> Value {
    let v = ask(app, "voyages", json!({ "ship": ship, "year": 2026, "q": "", "scope": "", "status": "", "sort": "date" }));
    let row = v["rows"].as_array().unwrap().iter().find(|r| r["to"]["code"] == "NLRTM").unwrap_or_else(|| panic!("{v}")).clone();
    json!({ "kind": "voyage", "voyage": row["id"], "party": party, "eua_price": 75, "uka_price": null, "lang": "ko" })
}

fn create(app: &App, a: &Value) -> Value {
    let mut a = a.clone();
    a["stamp"] = ask(app, "statement.preview", a.clone())["stamp"].clone();
    ok(app, "statement.create", a)
}

#[test]
fn settles_a_voyage_with_the_charterer() {
    let app = App::test("ko");
    let (ship, party) = settled(&app, 100.0);
    let a = voyage_ask(&app, ship, party);
    let p = ask(&app, "statement.preview", a.clone());
    near(&p["net"]["eua"], 1327.087, 3);
    near(&p["net"]["money_eur"], 99_531.52, 2);
    near(&p["net"]["fueleu"], -40.161, 3);
    near(&p["net"]["penalty"], 25_637.09, 2);
    assert_eq!(p["net"]["uka"], 0.0);
    let html = p["html"].as_str().unwrap();
    for part in ["1,327.087", "1,346.618", "€99,531.52", "91.6976", "Amber Kite &amp; &lt;Sons&gt;"] {
        assert!(html.contains(part), "{part}: {html}");
    }
    assert!(!html.contains("<Sons>") && !html.contains("<script"));
    let e = app.env();
    assert!(html.contains(&doc::escape(&e.texts.t("ko", "paper.unverified", &[]))));
    let (ship, party) = settled(&App::test("ko"), 60.0);
    let app = App::test("ko");
    assert_eq!((ship, party), settled(&app, 60.0));
    let p = ask(&app, "statement.preview", voyage_ask(&app, ship, party));
    near(&p["net"]["eua"], 796.252, 3);
    near(&p["net"]["money_eur"], 59_718.91, 2);
}

#[test]
fn a_statement_keeps_its_numbers_and_tells_when_the_reports_change() {
    let app = App::test("ko");
    let (ship, party) = settled(&app, 100.0);
    let a = voyage_ask(&app, ship, party);
    let made = create(&app, &a);
    assert!(made["no"].as_str().unwrap().ends_with("-001"));
    let id = made["id"].clone();
    let before = ask(&app, "statement", json!({ "id": id }));
    assert!(before["changed"].is_null());
    let r = ask(&app, "reports", json!({ "ship": ship }))["rows"][1].clone();
    let mut r2 = r.clone();
    r2["used"][0]["t"] = json!(354.0);
    ok(&app, "report.save", json!({ "report": r2 }));
    let after = ask(&app, "statement", json!({ "id": id }));
    assert_eq!(after["net"], before["net"]);
    assert_eq!(after["html"], before["html"]);
    near(&after["changed"]["was"], 1327.087, 3);
    assert!(after["changed"]["now"].as_f64().unwrap() < 1200.0);
    let new = ok(&app, "statement.renew", json!({ "id": id }));
    assert_eq!((new["version"].as_i64(), &new["no"]), (Some(2), &made["no"]));
    let old = ask(&app, "statement", json!({ "id": id }));
    assert_eq!(old["replaced_by"], new["id"]);
    assert!(ask(&app, "statement.renew", json!({ "id": id }))["errors"].is_array());
    ok(&app, "statement.delete", json!({ "id": new["id"] }));
    assert!(ask(&app, "statement", json!({ "id": id }))["replaced_by"].is_null());
    ok(&app, "statement.delete", json!({ "id": id }));
    assert!(create(&app, &a)["no"].as_str().unwrap().ends_with("-002"), "a number came back");
}

#[test]
fn another_price_or_name_is_no_change_of_the_data() {
    let app = App::test("ko");
    let (ship, party) = settled(&app, 100.0);
    let id = create(&app, &voyage_ask(&app, ship, party))["id"].clone();
    let mut s = ask(&app, "boot", json!({}))["ships"][0].clone();
    s["name"] = json!("Paper Finch II");
    ok(&app, "ship.save", json!({ "ship": s }));
    let k = ask(&app, "statement", json!({ "id": id }));
    assert!(k["changed"].is_null(), "{}", k["changed"]);
    assert!(k["html"].as_str().unwrap().contains("Paper Finch<"));
}

#[test]
fn no_statement_while_a_check_blocks_or_the_preview_is_old() {
    let app = App::test("ko");
    let (ship, party) = settled(&app, 100.0);
    let mut a = voyage_ask(&app, ship, party);
    a["stamp"] = ask(&app, "statement.preview", a.clone())["stamp"].clone();
    let r = ask(&app, "reports", json!({ "ship": ship }))["rows"][1].clone();
    let mut less = r.clone();
    less["used"][0]["t"] = json!(453.0);
    ok(&app, "report.save", json!({ "report": less }));
    assert!(ask(&app, "statement.create", a.clone())["changed"]["stamp"].is_string());
    let mut none = ask(&app, "report", json!({ "id": r["id"] }));
    none["dist"] = Value::Null;
    ok(&app, "report.save", json!({ "report": none }));
    let p = ask(&app, "statement.preview", a.clone());
    assert_eq!(p["blocks"][0]["kind"], "no_distance");
    a["stamp"] = p["stamp"].clone();
    assert_eq!(ask(&app, "statement.create", a)["blocks"].as_array().map(Vec::len), Some(1));
    assert_eq!(ask(&app, "statements", json!({}))["rows"], json!([]));
}

#[test]
fn a_ship_without_its_size_blocks() {
    let app = App::test("ko");
    let (ship, party) = settled(&app, 100.0);
    app.db().unwrap().execute("UPDATE ships SET gt = 0", []).unwrap();
    let p = ask(&app, "statement.preview", voyage_ask(&app, ship, party));
    assert_eq!(p["blocks"][0]["kind"], "no_gt");
    // Also for days long after the first report.
    let p = ask(&app, "statement.preview", json!({ "kind": "period", "ships": [ship], "from": at("2026-09-06 00:00"), "to": at("2026-09-08 00:00"), "party": null, "lang": "ko" }));
    assert_eq!(p["blocks"][0]["kind"], "no_gt");
}

#[test]
fn a_period_is_cut_by_time_and_split_between_its_parties() {
    let app = App::test("ko");
    let ship = new_ship(&app, "Paper Finch");
    for r in [report(ship, "2026-03-01 00:00", "dep", "NLRTM", None, &[]), report(ship, "2026-03-11 00:00", "arr", "DEHAM", Some(3000.0), &[("HFO", "main", 100.0)])] {
        ok(&app, "report.save", json!({ "report": r }));
    }
    for (from, to, share) in [("2026-03-01 00:00", Some("2026-03-06 00:00"), 100.0), ("2026-03-06 00:00", None, 50.0)] {
        ok(&app, "party.save", json!({ "party": { "ship": ship, "name": "Amber Kite", "start": at(from), "stop": to.map(at), "share": share, "eu": true, "uk": false, "fueleu": false } }));
    }
    let party = ask(&app, "ship", json!({ "ship": ship, "year": 2026 }))["parties"][0]["id"].clone();
    let p = ask(&app, "statement.preview", json!({ "kind": "period", "ships": [ship], "from": at("2026-03-01 00:00"), "to": at("2026-04-01 00:00"), "party": party, "eua_price": null, "lang": "ko" }));
    // 316.31 t in all: half of the time whole, half of it at 50%.
    near(&p["net"]["eua"], 316.31 * 0.75, 2);
    assert!(p["net"]["money_eur"].is_null() && p["net"]["fueleu"].is_null());
    let html = p["html"].as_str().unwrap();
    assert!(!html.contains('€') && html.contains(&app.env().texts.t("ko", "paper.split", &[])));
    assert_eq!(ask(&app, "statement.preview", json!({ "kind": "period", "ships": [ship], "from": at("2026-04-01 00:00"), "to": at("2026-03-01 00:00"), "lang": "ko" }))["errors"][0]["field"], "to");
}

#[test]
fn a_note_is_only_for_a_draft_and_two_windows_do_not_overwrite() {
    let app = App::test("ko");
    let (ship, party) = settled(&app, 100.0);
    let id = create(&app, &voyage_ask(&app, ship, party))["id"].clone();
    ok(&app, "statement.set", json!({ "id": id, "rev": 1, "note": "<b>x</b>" }));
    assert!(ask(&app, "statement", json!({ "id": id }))["html"].as_str().unwrap().contains("&lt;b&gt;x&lt;/b&gt;"));
    assert_eq!(ask(&app, "statement.set", json!({ "id": id, "rev": 1, "status": "sent" }))["conflict"]["rev"], 2);
    ok(&app, "statement.set", json!({ "id": id, "rev": 2, "status": "sent" }));
    assert_eq!(ask(&app, "statement.set", json!({ "id": id, "rev": 3, "note": "y" }))["errors"][0]["field"], "note");
}

#[test]
fn undo_is_refused_once_the_row_changed() {
    let app = App::test("ko");
    let ship = new_ship(&app, "Paper Finch");
    let made = ok(&app, "report.save", json!({ "report": report(ship, "2026-08-01 00:00", "dep", "KRPUS", None, &[]) }));
    let mut r = ask(&app, "report", json!({ "id": made["id"] }));
    r["note"] = json!("a");
    let first = ok(&app, "report.save", json!({ "report": r }));
    assert_eq!(ask(&app, "report.save", json!({ "report": r }))["conflict"]["note"], "a");
    r["note"] = json!("b");
    ok(&app, "report.save", json!({ "report": r, "force": true }));
    assert_eq!(ask(&app, "undo", json!({ "undo": first["undo"] }))["ok"], false);
    let gone = ok(&app, "report.delete", json!({ "id": made["id"] }));
    assert_eq!(ask(&app, "report.save", json!({ "report": r }))["gone"], true);
    assert_eq!(ask(&app, "undo", json!({ "undo": gone["undo"] }))["ok"], true);
    assert_eq!(ask(&app, "report", json!({ "id": made["id"] }))["note"], "b");
    assert_eq!(ask(&app, "undo", json!({ "undo": gone["undo"] }))["ok"], false);
    let again = report(ship, "2026-08-01 00:00", "dep", "KRPUS", None, &[]);
    assert_eq!(ask(&app, "report.save", json!({ "report": again }))["clash"]["id"], made["id"]);
}

#[test]
fn undo_brings_a_ship_back_whole() {
    let app = App::test("ko");
    let (ship, _) = settled(&app, 100.0);
    let before = ask(&app, "ship", json!({ "ship": ship, "year": 2026 }))["eu"]["eua"].clone();
    let gone = ok(&app, "ship.delete", json!({ "id": ship }));
    assert_eq!(ask(&app, "boot", json!({}))["ships"], json!([]));
    assert_eq!(ask(&app, "undo", json!({ "undo": gone["undo"] }))["ok"], true);
    assert_eq!(ask(&app, "ship", json!({ "ship": ship, "year": 2026 }))["eu"]["eua"], before);
}

#[test]
fn nonsense_is_answered_and_never_kept() {
    let app = App::test("ko");
    let ship = new_ship(&app, "Paper Finch");
    let base = report(ship, "2026-08-01 00:00", "noon", "", Some(100.0), &[("HFO", "main", 1.0)]);
    for (field, v) in [
        ("at", Value::Null), ("at", json!(i64::MAX)), ("at", json!("yesterday")), ("kind", json!("party")), ("dist", json!(-1)), ("dist", json!(1e300)), ("dist", json!("x")), ("cargo", json!(-5)), ("shore", json!(1e18)),
        ("note", json!("x".repeat(100_000))), ("used", json!([{ "fuel": "NOPE", "machine": "main", "t": 1 }])), ("used", json!([{ "fuel": "HFO", "machine": "main", "t": -1 }])), ("used", json!([{ "fuel": "HFO", "machine": "oar", "t": 1 }])),
    ] {
        let mut r = base.clone();
        r[field] = v.clone();
        let out = ask(&app, "report.save", json!({ "report": r }));
        assert!(out["errors"].as_array().is_some_and(|l| !l.is_empty()), "{field} {}: {out}", v.to_string().chars().take(40).collect::<String>());
    }
    let party = |share: f64, start: &str| json!({ "party": { "ship": ship, "name": "Amber Kite", "start": at(start), "stop": null, "share": share, "eu": true, "uk": false, "fueleu": false } });
    assert!(ask(&app, "party.save", party(100.5, "2026-01-01 00:00"))["errors"].is_array());
    ok(&app, "party.save", party(60.0, "2026-01-01 00:00"));
    assert_eq!(ask(&app, "party.save", party(50.0, "2026-05-01 00:00"))["errors"][0]["key"], "over_share");
    assert_eq!(ask(&app, "reports", json!({}))["total"], 0);
    // Whatever a method is given, it answers without a panic.
    for name in crate::app::METHODS {
        for args in [json!(null), json!([]), json!({}), json!({ "id": "x", "ship": -1, "year": 1e40, "rows": 3, "report": [], "voyage": "1:2:3:4", "token": {}, "map": 7, "undo": "x;'", "from": {}, "to": null, "key": "no_fuel:", "b64": "%%%", "text": "\u{0}" })] {
            if !matches!(*name, "sample.load" | "port.ask") {
                let missing = app.call(name, &args).is_err_and(|Fault(code, _)| code == crate::rpc::NOT_FOUND);
                assert!(!missing, "{name}");
            }
        }
    }
}

#[test]
fn reads_the_noon_report_with_and_without_ai() {
    let app = App::test("ko");
    let ship = new_ship(&app, "Paper Finch");
    let check = |v: &Value| {
        let r = &v["rows"][0]["report"];
        assert_eq!(v["rows"].as_array().unwrap().len(), 1, "{v}");
        assert_eq!((r["at"].as_i64(), &r["kind"]), (Some(at("2026-11-14 04:00")), &json!("noon")), "{v}");
        assert_eq!(r["dist"], 336.0);
        assert_eq!(r["used"], json!([{ "fuel": "HFO", "machine": "main", "t": 31.5 }, { "fuel": "MGO", "machine": "aux", "t": 1.2 }]));
        assert_eq!(r["rob"], json!([{ "fuel": "HFO", "t": 812.4 }, { "fuel": "MGO", "t": 96.0 }]));
    };
    silent(&app);
    let v = ask(&app, "read", json!({ "ship": ship, "text": NOON }));
    assert_eq!(v["by"], "rules");
    check(&v);
    // Mail programs join the lines.
    check(&ask(&app, "read", json!({ "ship": ship, "text": NOON.replace('\n', " ") })));
    let rows = vec![v["rows"][0]["report"].clone()];
    ok(&app, "rows.save", json!({ "ship": ship, "rows": rows }));
    let v = ask(&app, "read", json!({ "ship": ship, "text": NOON }));
    assert_eq!(v["rows"][0]["exists"]["dist"], 336.0);
    assert_eq!(v["rows"][0]["report"]["rev"], 1);
    // The report it would write over changes in between.
    let mut there = v["rows"][0]["exists"].clone();
    there["dist"] = json!(330.0);
    ok(&app, "report.save", json!({ "report": there }));
    assert!(ask(&app, "rows.save", json!({ "ship": ship, "rows": [v["rows"][0]["report"]] }))["changed"].is_array());
}

#[test]
fn reads_only_dates_that_exist() {
    let when = |text: &str| parse::when(text, parse::Order::Dmy);
    let read = |text: &str, year: i64| when(text).at(year);
    assert_eq!(read("14 NOV 2026 0600LT (UTC+9)", 2026), Some(at("2026-11-13 21:00")));
    assert_eq!(read("2026-11-14 2400", 2026), Some(at("2026-11-15 00:00")));
    assert_eq!(read("02 JAN 1200", 2027), Some(at("2027-01-02 12:00")));
    assert_eq!(read("2026-02-30 12:00", 2026), None);
    assert_eq!(parse::when("03/04/2026 12:00", parse::Order::Mdy).at(2026), Some(at("2026-03-04 12:00")));
    assert_eq!(read("03/04/2026 12:00", 2026), Some(at("2026-04-03 12:00")));
}

#[test]
fn a_date_without_a_year_is_the_one_next_to_the_last_report() {
    let app = App::test("ko");
    let ship = new_ship(&app, "Paper Finch");
    silent(&app);
    ok(&app, "report.save", json!({ "report": report(ship, "2026-12-30 00:00", "dep", "KRPUS", None, &[]) }));
    let v = ask(&app, "read", json!({ "ship": ship, "text": "NOON 02 JAN 1200 UTC DIST 300 NM HFO ME 20 MT" }));
    assert_eq!(v["rows"][0]["report"]["at"], at("2027-01-02 12:00"), "{v}");
    assert_eq!((v["rows"][0]["report"]["dist"].as_f64(), &v["rows"][0]["report"]["used"][0]["t"]), (Some(300.0), &json!(20.0)), "{v}");
}

#[test]
fn marks_what_the_model_made_up() {
    let app = App::test("ko");
    let ship = new_ship(&app, "Paper Finch");
    *lock(&app.host.stand_in) = None;
    let seen = Arc::new(std::sync::Mutex::new(Value::Null));
    let keep = seen.clone();
    says(&app, move |p| {
        *keep.lock().unwrap() = p["schema"].clone();
        // Fills every field the schema asks for from the text, but for one distance that is nowhere in it.
        let props = p["schema"]["properties"]["rows"]["items"]["properties"].as_object().unwrap();
        let mut row = serde_json::Map::new();
        for (k, kind) in props {
            let v = match k.as_str() {
                "kind" | "event" => json!("noon"),
                k if k.contains("dist") => json!(999.0),
                k if k.contains("date") => json!("14 NOV 2026"),
                k if k.contains("time") => json!("14 NOV 2026 1200LT (UTC+8)"),
                _ if kind["type"] == "array" => json!([]),
                _ if kind["type"].to_string().contains("null") => Value::Null,
                _ if kind["type"] == "string" => json!(""),
                _ => Value::Null,
            };
            row.insert(k.clone(), v);
        }
        Ok(json!({ "rows": [row] }))
    });
    let v = ask(&app, "read", json!({ "ship": ship, "text": NOON }));
    assert_eq!(v["by"], "model", "{} {v}", seen.lock().unwrap());
    let row = &v["rows"][0];
    assert_eq!(row["report"]["at"], at("2026-11-14 04:00"), "{} {v}", seen.lock().unwrap());
    assert_eq!(row["marks"]["dist"], "not_written", "{v}");
}

#[test]
fn a_mail_or_an_explanation_with_a_new_number_is_not_used() {
    let app = App::test("ko");
    ask(&app, "sample.load", json!({}));
    let c = app.db().unwrap();
    let ship = store::ships(&c).unwrap().into_iter().find(|s| s.kind == "tanker").unwrap().id;
    silent(&app);
    let rules = ask(&app, "mail", json!({ "ship": ship, "lang": "ko" }));
    assert_eq!(rules["by"], "rules");
    assert!(rules["text"].as_str().unwrap().contains("2. "), "{rules}");
    says(&app, |_| Ok(json!({ "mail": "거리가 7777해리가 맞나요?", "sentences": ["배출권은 7777개예요."] })));
    assert_eq!(ask(&app, "mail", json!({ "ship": ship, "lang": "ko" })), rules);
    says(&app, |_| Ok(json!({ "mail": "거리를 다시 확인해 주세요.", "sentences": ["배출권은 7777개예요.", "빼는 구간이 있어요."] })));
    assert_eq!(ask(&app, "mail", json!({ "ship": ship, "lang": "ko" }))["by"], "model");
    let app = App::test("ko");
    let (ship, party) = settled(&app, 100.0);
    let id = create(&app, &voyage_ask(&app, ship, party))["id"].clone();
    says(&app, |_| Ok(json!({ "sentences": ["배출권은 7777개예요.", "빼는 구간이 있어요."] })));
    assert_eq!(ask(&app, "statement.explain", json!({ "id": id })), json!({ "text": "빼는 구간이 있어요.", "by": "model" }));
    silent(&app);
    let v = ask(&app, "statement.explain", json!({ "id": id }));
    assert_eq!(v["by"], "rules");
    assert!(v["text"].as_str().unwrap().contains("1,327.087"));
    assert_eq!(ask(&app, "statement", json!({ "id": id }))["note"], "");
}

#[test]
fn a_port_from_the_model_needs_a_real_country() {
    let app = App::test("ko");
    says(&app, |_| Ok(json!({ "code": "XQABC", "name": "Nowhere" })));
    assert!(ask(&app, "port.ask", json!({ "name": "Qwxyz" }))["port"].is_null());
    says(&app, |_| Ok(json!({ "code": "FRXYZ", "name": "Port|Fictif" })));
    let p = ask(&app, "port.ask", json!({ "name": "Qwxyz" }))["port"].clone();
    assert_eq!((&p["region"], &p["name"]), (&json!("eu"), &json!("Port/Fictif")));
    silent(&app);
    assert!(ask(&app, "port.ask", json!({ "name": "Qwxyz" }))["port"].is_null());
    assert_eq!(ask(&app, "port.ask", json!({ "name": "Rotterdam" }))["port"]["code"], "NLRTM");
}

fn b64(bytes: &[u8]) -> String {
    const SET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - c.len()));
        (0..4).for_each(|k| out.push(if k <= c.len() { SET[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' }));
    }
    out
}

fn open(app: &App, bytes: &[u8]) -> Value {
    ask(app, "csv.open", json!({ "name": "x.csv", "b64": b64(bytes) }))
}

#[test]
fn a_written_file_reads_back_the_same() {
    let app = App::test("ko");
    silent(&app);
    ask(&app, "sample.load", json!({}));
    let c = app.db().unwrap();
    let ship = store::ships(&c).unwrap()[0].id;
    let mut r = store::reports(&c, ship).unwrap()[2].json();
    r["note"] = json!("=HYPERLINK(\"x\"), \"둘째\"\n줄");
    r["voyage_no"] = json!("-12");
    r["rob"] = json!([{ "fuel": "HFO", "t": 812.4 }]);
    r["taken"] = json!([{ "fuel": "MGO", "t": 0.125 }]);
    r["shore"] = json!(1234);
    ok(&app, "report.save", json!({ "report": r }));
    let text = csv::reports(&c, None, None).unwrap();
    assert!(text.starts_with('\u{feff}') && text.contains("'=HYPERLINK") && !text.contains(",=HYPERLINK"));
    let v = open(&app, text.as_bytes());
    let all = store::ships(&c).unwrap().iter().map(|s| store::reports(&c, s.id).unwrap().len()).sum::<usize>();
    assert_eq!((v["read"].as_u64(), v["same"].as_u64(), &v["new"], &v["over"], &v["bad"]), (Some(all as u64), Some(all as u64), &json!(0), &json!(0), &json!(0)), "{}", v["rows"][0]);
}

#[test]
fn reads_files_as_people_make_them() {
    let app = App::test("ko");
    silent(&app);
    let ship = new_ship(&app, "Paper Finch");
    let text = "ship;time_utc;event;port;distance_nm;HFO_main\r\nPaper Finch;2026-08-01 00:00;dep;KRPUS;;\r\nPaper Finch;2026-08-02 00:00;noon;;310,5;1.031,25\r\nPaper Finch;2026-02-30 00:00;noon;;1;1\r\n";
    let v = open(&app, text.as_bytes());
    assert_eq!((&v["new"], &v["bad"]), (&json!(2), &json!(1)), "{v}");
    let row = v["rows"].as_array().unwrap().iter().find(|r| r["line"] == 3).unwrap();
    assert_eq!((&row["report"]["dist"], &row["report"]["used"][0]["t"]), (&json!(310.5), &json!(1031.25)));
    let mut a = csv::choices(&v);
    assert_eq!(a["ships"]["Paper Finch"], ship);
    ok(&app, "report.save", json!({ "report": report(ship, "2026-08-02 00:00", "noon", "", Some(1.0), &[("HFO", "main", 1.0)]) }));
    let changed = ask(&app, "csv.save", a.clone());
    assert_eq!(changed["changed"]["over"], 1, "{changed}");
    a["stamp"] = changed["changed"]["stamp"].clone();
    let saved = ok(&app, "csv.save", a);
    assert_eq!(saved["n"], 2);
    assert_eq!(ask(&app, "undo", json!({ "undo": saved["undo"] }))["ok"], true);
    assert_eq!(ask(&app, "reports", json!({}))["rows"][0]["dist"], 1.0);
}

#[test]
fn reads_old_encodings() {
    assert_eq!(codes::read(&[0xB9, 0xE8, 0x20, 0xC0, 0xCC, 0xB8, 0xA7], "ko"), "배 이름");
    // Two syllables that only the extended Korean set has.
    assert_eq!(codes::read(&[0x8C, 0x63, 0x20, 0xB9, 0xE8], "ko"), "똠 배");
    assert_eq!(codes::read(&[0x91, 0x44, 0x96, 0xBC], "ja"), "船名");
    assert_eq!(codes::read(b"Traves\xEDa", "es"), "Travesía");
    assert_eq!(codes::read("배".as_bytes(), "en"), "배");
    assert_eq!(codes::base64("67Cw").as_deref(), Some("배".as_bytes()));
    assert_eq!(codes::base64("%%%"), None);
}

#[test]
fn writes_numbers_the_way_of_the_language() {
    let n = |l: &str| format::num(l, -1234567.8916, 3);
    assert_eq!((n("ko"), n("de")), ("−1,234,567.892".into(), "−1,234,567.892".into()));
    assert_eq!(n("es"), "−1.234.567,892");
    assert!(n("fr").ends_with(",892") && !n("fr").contains('.'));
    assert_eq!(format::num("ko", -0.0001, 3), "0.000");
    assert_eq!(format::num("ko", 1_346.617_499_999_999_8, 3), "1,346.618");
    assert_eq!(format::money("en", 99_531.515_3, "€"), "€99,531.52");
}

#[test]
fn quiets_formulas_but_not_numbers() {
    for t in ["=1+1", "+1", "-1", "@x", "\t=1"] {
        assert!(doc::quiet(t).starts_with('\''), "{t:?}");
        assert_eq!(doc::unquiet(&doc::quiet(t)), t);
    }
    let app = App::test("ko");
    let (ship, party) = settled(&app, 100.0);
    let id = create(&app, &voyage_ask(&app, ship, party))["id"].clone();
    let f = ask(&app, "export", json!({ "what": "statement", "id": id, "format": "csv" }));
    let text = std::fs::read_to_string(f["file"].as_str().unwrap()).unwrap();
    assert!(text.contains(",-19.531") && text.contains("1327.087") && text.contains("99531.52"), "{text}");
}

#[test]
fn a_written_page_needs_nothing_from_outside() {
    let app = App::test("ko");
    let (ship, party) = settled(&app, 100.0);
    let id = create(&app, &voyage_ask(&app, ship, party))["id"].clone();
    for a in [json!({ "what": "statement", "id": id, "format": "html" }), json!({ "what": "annual", "ship": ship, "year": 2026, "scheme": "mrv", "format": "html" }), json!({ "what": "annual", "ship": ship, "year": 2026, "scheme": "dcs", "format": "html" })] {
        let f = ask(&app, "export", a);
        let text = std::fs::read_to_string(f["file"].as_str().unwrap()).unwrap();
        assert!(text.contains(".paper {") && text.contains("@page"));
        for bad in ["http://", "https://", "<script", "url(", "@import", "<link"] {
            assert!(!text.contains(bad), "{bad}");
        }
        assert!(!f["name"].as_str().unwrap().contains(['/', '\\', ':']));
    }
}

#[test]
fn a_year_for_the_eu_leaves_other_voyages_out() {
    let app = App::test("ko");
    let (ship, _) = settled(&app, 100.0);
    for r in [report(ship, "2026-10-20 00:00", "arr", "KRPUS", Some(10_988.0), &[("HFO", "main", 700.0)]), report(ship, "2026-10-22 00:00", "dep", "KRPUS", None, &[("MGO", "aux", 5.0)]), report(ship, "2026-10-25 00:00", "arr", "CNSHA", Some(500.0), &[("HFO", "main", 40.0)])] {
        ok(&app, "report.save", json!({ "report": r }));
    }
    let page = |scheme: &str| ask(&app, "annual", json!({ "ship": ship, "year": 2026, "scheme": scheme }))["html"].as_str().unwrap().to_string();
    // HFO of the whole year against that of the two voyages that touch Rotterdam.
    assert!(page("dcs").contains("1,540.000") && page("mrv").contains("1,500.000") && !page("mrv").contains("1,540.000"));
}

// ---------- the assistant's tools ----------

fn tool(app: &App, name: &str, args: Value) -> Rpc {
    tools::call(app, name, &args, None, false)
}

#[track_caller]
fn use_tool(app: &App, name: &str, args: Value) -> Value {
    tool(app, name, args).unwrap_or_else(|Fault(_, e)| panic!("{e}"))["result"].clone()
}

/// The tool that has an action.
fn has(action: &Value) -> &'static str {
    let holds = |t: &&contract::Edit| t.json(false).is_some_and(|j| j["inputSchema"]["properties"]["action"]["enum"].as_array().unwrap().contains(action));
    EDITS.iter().find(holds).unwrap_or_else(|| panic!("no tool has {action}")).name
}

fn refusal(r: Rpc) -> String {
    r.err().map(|Fault(_, e)| e).unwrap_or_default()
}

#[test]
fn tools_add_reports_but_never_over_others() {
    let app = App::test("ko");
    use_tool(&app, EDIT_SHIP, json!({ "action": "add_ship", "name": "Paper Finch", "kind": "bulk", "gt": 43000 }));
    let rows = json!([{ "time_utc": "2026-08-01 00:00", "kind": "dep", "port": "KRPUS" }, { "time_utc": "2026-09-05 00:00", "kind": "arr", "port": "Rotterdam", "distance_nm": 10988, "used": [{ "fuel": "HFO", "machine": "main", "t": 800 }, { "fuel": "MGO", "machine": "aux", "t": 20 }] }]);
    let v = use_tool(&app, EDIT_REPORT, json!({ "action": "add_reports", "ship": "paper finch", "reports": rows }));
    assert_eq!(v["n"], 2);
    let why = refusal(tool(&app, EDIT_REPORT, json!({ "action": "add_reports", "ship": "Paper Finch", "reports": rows })));
    assert!(why.contains("2026-08-01 00:00") && why.contains("overwrite_reports"), "{why}");
    assert!(refusal(tool(&app, EDIT_REPORT, json!({ "action": "add_reports", "ship": 1, "reports": [{ "time_utc": "2026-02-30 00:00", "kind": "noon" }] }))).contains("0.at"));
    let v = use_tool(&app, VOYAGES, json!({ "ship": "Paper Finch", "year": 2026 }));
    near(&v["voyages"][0]["eua"], 1297.791, 3);
    assert_eq!(v["voyages"][0]["dep_utc"], "2026-08-01 00:00");
    assert!(use_tool(&app, STATUS, json!({ "year": 2026 }))["due_utc"]["eu"].as_str().unwrap().starts_with("2027-09-"));
}

#[test]
fn a_tool_that_overwrites_needs_the_card_of_the_same_data() {
    let app = App::test("ko");
    let (ship, party) = settled(&app, 100.0);
    let id = create(&app, &voyage_ask(&app, ship, party))["id"].clone();
    let mine = json!([{ "time_utc": "2026-09-05 00:00", "kind": "arr", "port": "NLRTM", "distance_nm": 1, "used": [{ "fuel": "HFO", "machine": "main", "t": 1 }] }]);
    for args in [
        json!({ "action": "delete_reports", "ship": ship, "from": "2026-08-01", "to": "2027-01-01" }),
        json!({ "action": "overwrite_reports", "ship": ship, "reports": mine }),
        json!({ "action": "delete_ship", "ship": ship }),
        json!({ "action": "delete_statement", "id": id }),
        json!({ "action": "set_status", "id": id, "status": "sent" }),
        json!({ "action": "delete_party", "id": party }),
    ] {
        let rev = ask(&app, "rev", json!({}));
        assert!(refusal(tool(&app, has(&args["action"]), args.clone())).contains("approval"), "{args}");
        assert!(refusal(tools::call(&app, has(&args["action"]), &args, Some(&json!("0")), false)).contains("no longer"), "{args}");
        assert!(refusal(tools::call(&app, has(&args["action"]), &args, None, true)).contains("inside the app"), "{args}");
        let card = tools::card(&app, has(&args["action"]), &args, "ko").unwrap_or_else(|Fault(_, e)| panic!("{e}"));
        assert!(card["rows"].as_array().is_some_and(|l| !l.is_empty()) && !card["title"].as_str().unwrap().starts_with("card."), "{card}");
        assert_eq!(ask(&app, "rev", json!({})), rev, "{args}");
    }
    let args = json!({ "action": "delete_reports", "ship": ship, "from": "2026-08-01", "to": "2027-01-01" });
    let stamp = tools::card(&app, has(&args["action"]), &args, "ko").ok().unwrap()["stamp"].clone();
    let mut r = ask(&app, "reports", json!({ "ship": ship }))["rows"][0].clone();
    r["note"] = json!("changed while the card was open");
    ok(&app, "report.save", json!({ "report": r }));
    assert!(refusal(tools::call(&app, has(&args["action"]), &args, Some(&stamp), false)).contains("no longer"));
    assert_eq!(ask(&app, "reports", json!({}))["total"], 5);
    let stamp = tools::card(&app, has(&args["action"]), &args, "ko").ok().unwrap()["stamp"].clone();
    tools::call(&app, has(&args["action"]), &args, Some(&stamp), false).ok().unwrap();
    assert_eq!(ask(&app, "reports", json!({}))["total"], 0);
}

#[test]
fn tools_make_the_same_statement_as_the_screen() {
    let app = App::test("ko");
    let (ship, party) = settled(&app, 100.0);
    let voyage = voyage_ask(&app, ship, party)["voyage"].clone();
    let a = json!({ "kind": "voyage", "voyage": voyage, "party": party, "eua_price": 75, "lang": "en" });
    let v = use_tool(&app, STATEMENTS, json!({ "preview": a }));
    near(&v["net"]["eua"], 1327.087, 3);
    let mut a = a;
    a["action"] = json!("create_statement");
    let id = use_tool(&app, EDIT_STATEMENT, a)["id"].clone();
    let v = use_tool(&app, STATEMENTS, json!({ "id": id }));
    assert!(v["content"].as_str().unwrap().contains("99531.52") && v["unverified"].as_str().unwrap().contains("not verified"));
    let v = use_tool(&app, ANNUAL, json!({ "ship": ship, "year": 2026, "scheme": "dcs" }));
    assert!(v["content"].as_str().unwrap().contains("800.000"));
}

#[test]
fn the_contract_reaches_every_method_and_every_asking_action_has_a_title() {
    let app = App::test("ko");
    let texts = app.env().texts;
    let (told, methods) = (contract::all(), json!(crate::app::METHODS));
    let names = |v: &Value| v.as_array().into_iter().flatten().map(|n| n.as_str().unwrap().to_string()).collect::<Vec<_>>();
    let tools = told["tools"].as_array().unwrap();
    let covered: Vec<String> = tools.iter().flat_map(|t| names(&t["covers"])).collect();
    for m in names(&methods) {
        assert!(covered.contains(&m) != told["left_out"][&m].is_string(), "{m}");
    }
    assert_eq!(names(&told["asks"]), ["check.confirm", "fuel.delete", "offhire.delete", "party.delete", "range.delete", "report.delete", "sample.clear", "ship.delete", "statement.delete", "statement.set"]);
    let outside = contract::list(true);
    for t in tools.iter().filter(|t| !t["ask"].is_null()) {
        let left = outside.iter().find(|o| o["name"] == t["name"]).unwrap();
        for a in names(&t["ask"]) {
            let key = format!("card.{a}");
            assert_ne!(texts.t("ko", &key, &[]), key);
            assert!(left["ask"].is_null() && !names(&left["inputSchema"]["properties"]["action"]["enum"]).contains(&a), "{a}");
        }
    }
    assert!(outside.iter().all(|t| t["covers"].is_null()));
    assert!(sample::PRICE > 0.0 && digest("a") != digest("b"));
}

#[test]
fn every_edit_action_does_what_it_says() {
    let app = App::test("ko");
    let done = std::cell::RefCell::new(std::collections::BTreeSet::new());
    let edit = |args: Value| {
        done.borrow_mut().insert(args["action"].as_str().unwrap().to_string());
        let name = has(&args["action"]);
        let stamp = tools::card(&app, name, &args, "ko").ok().map(|c| c["stamp"].clone());
        tools::call(&app, name, &args, stamp.as_ref(), false).unwrap_or_else(|Fault(_, e)| panic!("{args}: {e}"))["result"].clone()
    };
    let status = |ship: &str| use_tool(&app, STATUS, json!({ "ship": ship, "year": 2026 }));

    edit(json!({ "action": "load_sample" }));
    let checks = || use_tool(&app, REPORTS, json!({ "what": "checks" }))["checks"].as_array().unwrap().clone();
    let odd = checks().into_iter().find(|k| k["blocks_statements"] == false).unwrap();
    edit(json!({ "action": "fix_distance", "key": odd["key"] }));
    assert!(checks().iter().all(|k| k["key"] != odd["key"]));
    let r = use_tool(&app, REPORTS, json!({ "ship": "Saffron Tern" }))["reports"].as_array().unwrap().iter().find(|r| r["id"] == odd["report"]).unwrap().clone();
    near(&r["distance_nm"], odd["suggested_distance_nm"].as_f64().unwrap(), 1);
    edit(json!({ "action": "update_report", "id": odd["report"], "distance_nm": 3360 }));
    edit(json!({ "action": "confirm_check", "key": checks().iter().find(|k| k["report"] == odd["report"]).unwrap()["key"], "note": "asked the master" }));
    assert!(checks().iter().all(|k| k["report"] != odd["report"]));
    edit(json!({ "action": "clear_sample" }));

    let other = edit(json!({ "action": "add_ship", "name": "Quiet Heron", "kind": "bulk", "gt": 30000 }))["id"].clone();
    edit(json!({ "action": "add_reports", "ship": other, "reports": [{ "time_utc": "2026-08-01 00:00", "kind": "dep", "port": "KRPUS" }] }));
    edit(json!({ "action": "add_offhire", "ship": other, "start_utc": "2026-08-02", "stop_utc": "2026-08-03", "reason": "drydock" }));
    edit(json!({ "action": "add_party", "ship": other, "name": "Birch Quay Chartering", "start_utc": "2026-08-01", "share_percent": 40 }));
    let v = status("Quiet Heron");
    assert_eq!((v["offhires"].as_array().unwrap().len(), &v["parties"][0]["name"]), (1, &json!("Birch Quay Chartering")));
    edit(json!({ "action": "delete_ship", "ship": other }));
    let (ship, party) = settled(&app, 100.0);
    edit(json!({ "action": "update_ship", "ship": "Paper Finch", "dwt": 81000 }));
    edit(json!({ "action": "update_year", "ship": ship, "year": 2026, "carry_t": -120.5 }));
    edit(json!({ "action": "update_party", "id": party, "share_percent": 60 }));
    let v = status("Paper Finch");
    let span = v["offhires"][0]["id"].clone();
    edit(json!({ "action": "update_offhire", "id": span, "note": "engine" }));
    let v = status("Paper Finch");
    assert_eq!((&v["ship"]["dwt"], &v["offhires"][0]["note"]), (&json!(81000), &json!("engine")), "{v}");
    near(&v["parties"][0]["share_percent"], 60.0, 1);

    let mut a = voyage_ask(&app, ship, party);
    a["action"] = json!("create_statement");
    let id = edit(a)["id"].clone();
    edit(json!({ "action": "update_note", "id": id, "note": "for the charterer" }));
    edit(json!({ "action": "set_status", "id": id, "status": "sent" }));
    for args in [json!({ "what": "statement", "format": "csv", "id": id }), json!({ "what": "annual", "format": "csv", "ship": "Paper Finch", "year": 2026, "scheme": "mrv" }), json!({ "what": "reports", "ship": ship })] {
        let file = use_tool(&app, EXPORT, args)["file"].as_str().unwrap().to_string();
        assert!(std::fs::metadata(&file).is_ok_and(|m| m.len() > 0), "{file}");
        std::fs::remove_file(&file).unwrap();
    }
    let mine = json!([{ "time_utc": "2026-09-05 00:00", "kind": "arr", "port": "NLRTM", "distance_nm": 10988, "used": [{ "fuel": "HFO", "machine": "main", "t": 790 }] }]);
    edit(json!({ "action": "overwrite_reports", "ship": ship, "reports": mine }));
    let next = edit(json!({ "action": "new_version", "id": id }));
    assert_eq!(next["version"], 2);

    edit(json!({ "action": "delete_statement", "id": next["id"] }));
    edit(json!({ "action": "delete_party", "id": party }));
    edit(json!({ "action": "delete_offhire", "id": span }));
    let v = status("Paper Finch");
    assert!(v["parties"].as_array().unwrap().is_empty() && v["offhires"].as_array().unwrap().is_empty());
    edit(json!({ "action": "add_fuel", "name": "Blend", "class": "fossil", "co2": 3.1, "ch4": 0.00005, "n2o": 0.00018, "lcv": 0.0405, "e": 91.0 }));
    edit(json!({ "action": "update_fuel", "fuel": "blend", "co2": 3.2 }));
    edit(json!({ "action": "update_fuel", "fuel": "LPG_B", "slip": 0.01 }));
    let v = use_tool(&app, REPORTS, json!({ "what": "fuels" }))["fuels"].as_array().unwrap().clone();
    let fuel = |id: &str| v.iter().find(|f| f["name"] == id || f["id"] == id).unwrap().clone();
    assert_eq!((&fuel("Blend")["co2_t"], &fuel("Blend")["e"], &fuel("LPG_B")["slip"]), (&Value::Null, &json!(91.0), &json!(0.01)));
    assert_eq!(fuel("Blend")["co2"], 3.2);
    edit(json!({ "action": "delete_fuel", "fuel": "Blend" }));
    edit(json!({ "action": "delete_reports", "ship": ship, "from": "2026-01-01", "to": "2027-01-01" }));
    edit(json!({ "action": "delete_ship", "ship": ship }));
    assert_eq!(ask(&app, "boot", json!({}))["ships"], json!([]));

    let all = EDITS.iter().flat_map(|t| t.json(false).unwrap()["inputSchema"]["properties"]["action"]["enum"].as_array().unwrap().clone());
    let left: Vec<Value> = all.filter(|n| !done.borrow().contains(n.as_str().unwrap())).collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_null_is_no_value_and_what_is_emptied_is_named() {
    let app = App::test("ko");
    let (ship, party) = settled(&app, 100.0);
    use_tool(&app, EDIT_SHIP, json!({ "action": "update_ship", "ship": ship, "dwt": 81000 }));
    use_tool(&app, EDIT_SHIP, json!({ "action": "update_ship", "ship": ship, "gt": 44000, "dwt": null, "imo": null, "clear": null, "year": null }));
    let v = use_tool(&app, STATUS, json!({ "ship": ship }))["ship"].clone();
    assert_eq!((&v["gt"], &v["dwt"]), (&json!(44000), &json!(81000)));
    let arr = || use_tool(&app, REPORTS, json!({ "ship": ship }))["reports"].as_array().unwrap().iter().find(|r| r["port"]["code"] == "NLRTM").unwrap().clone();
    let was = arr();
    use_tool(&app, EDIT_REPORT, json!({ "action": "update_report", "id": was["id"], "note": "from the log", "distance_nm": null, "port": null, "used": null, "shore_kwh": null }));
    let now = arr();
    assert_eq!((&now["note"], &now["distance_nm"], &now["used"], &now["port"]), (&json!("from the log"), &was["distance_nm"], &was["used"], &was["port"]));
    use_tool(&app, EDIT_REPORT, json!({ "action": "update_report", "id": was["id"], "clear": ["distance_nm"] }));
    assert_eq!(arr()["distance_nm"], Value::Null);
    use_tool(&app, contract::EDIT_PARTY, json!({ "action": "update_party", "id": party, "stop_utc": "2026-12-01" }));
    use_tool(&app, contract::EDIT_PARTY, json!({ "action": "update_party", "id": party, "share_percent": 50, "stop_utc": null }));
    let p = || use_tool(&app, STATUS, json!({ "ship": ship }))["parties"][0].clone();
    assert_eq!(p()["stop_utc"], "2026-12-01 00:00");
    use_tool(&app, contract::EDIT_PARTY, json!({ "action": "update_party", "id": party, "clear": ["stop_utc"] }));
    assert!(p()["stop_utc"].is_null() && p()["stop"].is_null());
    let why = refusal(tool(&app, EDIT_REPORT, json!({ "action": "update_report", "id": was["id"], "distance_nm": null })));
    assert!(why.contains("nothing to change"), "{why}");
}

#[test]
fn what_a_tool_would_leave_aside_is_refused() {
    let app = App::test("ko");
    let (ship, party) = settled(&app, 100.0);
    let a = voyage_ask(&app, ship, party);
    for (name, args) in [
        (STATUS, json!({ "vessel": "Paper Finch" })),
        (VOYAGES, json!({ "scope": "75" })),
        (VOYAGES, json!({ "status": "late" })),
        (VOYAGES, json!({ "sort": "name" })),
        (VOYAGES, json!({ "id": a["voyage"], "year": 2020 })),
        (REPORTS, json!({ "what": "checks", "from": "2026-01-01" })),
        (REPORTS, json!({ "what": "fuels", "ship": ship })),
        (REPORTS, json!({ "year": 2026 })),
        (STATEMENTS, json!({ "party": party })),
        (STATEMENTS, json!({ "id": 1, "year": 2026 })),
        (STATEMENTS, json!({ "year": 2026, "preview": a })),
        (STATEMENTS, json!({ "preview": { "kind": "voyage", "voyage": a["voyage"], "from": "2026-01-01" } })),
        (EDIT_STATEMENT, json!({ "action": "create_statement", "kind": "voyage", "voyage": a["voyage"], "ships": [ship] })),
        (EXPORT, json!({ "what": "reports", "scheme": "dcs" })),
        (EXPORT, json!({ "what": "reports", "format": "html" })),
        (EXPORT, json!({ "what": "annual", "ship": ship, "year": 2026 })),
        (EXPORT, json!({ "what": "template", "ship": ship })),
        (EDIT_REPORT, json!({ "action": "delete_reports", "ids": [1], "ship": ship })),
    ] {
        let why = refusal(tool(&app, name, args.clone()));
        assert!(why.contains(name) || why.contains("must be one of"), "{name} {args}: {why}");
    }
    let page = use_tool(&app, REPORTS, json!({ "ship": ship, "offset": 3, "year": null }));
    assert_eq!((&page["found"], page["reports"].as_array().unwrap().len()), (&json!(5), 2));
}

#[test]
fn a_fuel_of_ones_own_is_not_called_like_a_built_in_one() {
    let app = App::test("ko");
    let add = |name: &str| tool(&app, EDIT_FUEL, json!({ "action": "add_fuel", "name": name, "class": "fossil", "co2": 3.1, "ch4": 0.00005, "n2o": 0.00018, "lcv": 0.0405, "e": 91.0 }));
    for name in ["MGO", "mdo", "HFO", "methanol", "LPG_B"] {
        assert!(refusal(add(name)).contains("there already"), "{name}");
    }
    add("Blend").ok().unwrap();
    for args in [json!({ "fuel": "HFO", "slip": 0.1 }), json!({ "fuel": "LPG_B", "co2": 1.0 }), json!({ "fuel": "LPG_B", "clear": ["e"] }), json!({ "fuel": "Blend", "name": "MGO" })] {
        let mut args = args;
        args["action"] = json!("update_fuel");
        assert!(!refusal(tool(&app, EDIT_FUEL, args.clone())).is_empty(), "{args}");
    }
}

#[test]
fn a_fuel_an_older_version_let_be_called_mgo_is_still_ones_own() {
    let app = App::test("ko");
    let fuel = json!({ "action": "add_fuel", "name": "Blend", "class": "fossil", "co2": 3.1, "ch4": 0.00005, "n2o": 0.00018, "lcv": 0.0405, "e": 91.0 });
    let id = use_tool(&app, EDIT_FUEL, fuel)["id"].clone();
    app.db().unwrap_or_else(|Fault(_, e)| panic!("{e}")).execute("UPDATE fuels SET name = 'MGO' WHERE id = ?1", [id.as_str().unwrap()]).unwrap();
    use_tool(&app, EDIT_FUEL, json!({ "action": "update_fuel", "fuel": "MGO", "co2": 3.3 }));
    let args = json!({ "action": "delete_fuel", "fuel": "mgo" });
    let stamp = tools::card(&app, EDIT_FUEL, &args, "ko").unwrap_or_else(|Fault(_, e)| panic!("{e}"))["stamp"].clone();
    let v = tools::call(&app, EDIT_FUEL, &args, Some(&stamp), false).unwrap_or_else(|Fault(_, e)| panic!("{e}"));
    assert_eq!(v["result"]["removed"], id);
    assert!(refusal(tools::card(&app, EDIT_FUEL, &args, "ko")).contains("no such fuel"));
}

#[test]
fn an_empty_port_or_list_is_no_value_either() {
    let app = App::test("ko");
    let (ship, _) = settled(&app, 100.0);
    let dep = || use_tool(&app, REPORTS, json!({ "ship": ship }))["reports"].as_array().unwrap().iter().find(|r| r["kind"] == "dep").unwrap().clone();
    let (id, port) = (dep()["id"].clone(), dep()["port"]["code"].clone());
    use_tool(&app, EDIT_REPORT, json!({ "action": "update_report", "id": id, "to_port": "NLRTM" }));
    use_tool(&app, EDIT_REPORT, json!({ "action": "update_report", "id": id, "note": "x", "port": " ", "to_port": "", "clear": [] }));
    assert_eq!((&dep()["port"]["code"], &dep()["to_port"]["code"]), (&port, &json!("NLRTM")));
    use_tool(&app, EDIT_FUEL, json!({ "action": "update_fuel", "fuel": "LPG_B", "slip": 0.01, "clear": [] }));
    for args in [json!({ "action": "update_report", "id": id, "clear": [] }), json!({ "action": "update_report", "id": id, "to_port": "" })] {
        let why = refusal(tool(&app, EDIT_REPORT, args.clone()));
        assert!(why.contains("nothing to change"), "{args}: {why}");
    }
}

#[test]
fn keeps_out_all_the_fuel_the_reports_say_but_not_twice() {
    let app = App::test("ko");
    let ship = new_ship(&app, "Paper Finch");
    for r in [
        report(ship, "2026-03-01 00:00", "dep", "KRPUS", None, &[]),
        report(ship, "2026-03-14 00:00", "noon", "", Some(3000.0), &[("MGO", "aux", 20.0)]),
        report(ship, "2026-03-15 00:00", "arr", "NLRTM", Some(300.0), &[("MGO", "aux", 4.0)]),
    ] {
        ok(&app, "report.save", json!({ "report": r }));
    }
    let span = |a: &str, z: &str, t: f64| ask(&app, "offhire.save", json!({ "offhire": { "ship": ship, "start": at(a), "stop": at(z), "reason": "offhire", "used": [{ "fuel": "MGO", "machine": "aux", "t": t }], "note": "" } }));
    assert_eq!(span("2026-03-10 00:00", "2026-03-12 00:00", 12.0)["ok"], true);
    assert_eq!(span("2026-03-14 06:00", "2026-03-14 18:00", 3.5)["ok"], true);
    let v = span("2026-03-05 00:00", "2026-03-06 00:00", 9.0);
    assert_eq!((&v["errors"][0]["key"], &v["errors"][0]["vars"]["n"]), (&json!("over_used"), &json!(8.0)), "{v}");
    let party = ok(&app, "party.save", json!({ "party": { "ship": ship, "name": "Reed", "start": at("2026-03-01 00:00"), "stop": null, "share": 100, "eu": true, "uk": false, "fueleu": true } }))["id"].clone();
    let v = ask(&app, "statement.preview", json!({ "kind": "period", "ships": [ship], "from": at("2026-03-14 06:00"), "to": at("2026-03-14 18:00"), "party": party, "lang": "ko" }));
    assert_eq!(v["net"]["eua"], 0.0, "{v}");
}

#[test]
fn a_statement_tells_other_parties_from_the_company() {
    let app = App::test("ko");
    let (ship, party) = settled(&app, 50.0);
    ok(&app, "party.save", json!({ "party": { "ship": ship, "name": "Reed", "start": at("2026-08-01 00:00"), "stop": null, "share": 30, "eu": true, "uk": false, "fueleu": true } }));
    let v = ask(&app, "statement.preview", voyage_ask(&app, ship, party));
    // 1327.087 is what is left to share after the span kept out of 1346.618.
    let html = v["html"].as_str().unwrap();
    for n in ["663.543", "398.126", "284.948", "1,346.618"] {
        assert!(html.contains(n), "{n}: {html}");
    }
    assert!(html.contains("다른 상대 몫") && !html.contains("Reed"));
}

#[test]
fn finds_ports_by_their_korean_names() {
    let app = App::test("ko");
    for (q, code) in [("부산", "KRPUS"), ("부산항", "KRPUS"), ("로테르담", "NLRTM"), ("싱가폴", "SGSIN"), ("포항", "KRKPO")] {
        let v = ask(&app, "ports", json!({ "q": q }));
        assert_eq!((&v["ports"][0]["code"], &v["ports"][0]["exact"]), (&json!(code), &json!(true)), "{q}: {v}");
    }
    assert_eq!(ask(&app, "ports", json!({ "q": "오클랜드" }))["ports"][0]["exact"], false);
    assert_eq!(ask(&app, "port.ask", json!({ "name": "로테르담" }))["port"]["name"], "Rotterdam");
}
