//! What is read out of a text: the right value, or a value left off, never a wrong one that is on.
use super::*;

/// The model gives these items: group, key, value, quote.
fn says(app: &App, items: &[(i64, &str, &str, &str)]) {
    let items: Value = items.iter().map(|(g, k, v, q)| json!({ "group": g, "key": k, "value": v, "quote": q, "fuel": "VLSFO", "name": "", "currency": "" })).collect();
    app.host.stand_in(move |_, _| Ok(json!({ "value": { "items": items } })));
}

fn read_doc(app: &App, kind: &str, doc: Option<&str>, text: &str) -> Value {
    call(app, "read", json!({ "kind": kind, "text": text, "doc": doc }))
}

/// Read by the rules alone.
fn ruled(kind: &str, text: &str) -> Value {
    let app = app();
    app.host.stand_in(|_, _| Err("no model".into()));
    let got = read_doc(&app, kind, None, text);
    assert_eq!(got["by"], "rule");
    got
}

/// Read with the model pointing at one value.
fn pointed(kind: &str, text: &str, item: (i64, &str, &str, &str)) -> Value {
    let app = app();
    says(&app, &[item]);
    read_doc(&app, kind, None, text)
}

fn all<'a>(got: &'a Value, key: &str) -> Vec<&'a Value> {
    got["items"].as_array().unwrap().iter().filter(|i| i["key"] == key).collect()
}

/// The value that is on, null when there is none.
fn on(got: &Value, key: &str) -> Value {
    all(got, key).iter().find(|i| i["on"] == true).map_or(Value::Null, |i| i["value"].clone())
}

fn off(got: &Value, key: &str) -> bool {
    !all(got, key).is_empty() && on(got, key).is_null()
}

#[track_caller]
fn is(got: &Value, want: &[(&str, Value)]) {
    for (key, want) in want {
        let v = on(got, key);
        let same = if want.is_number() { v.is_number() && (n(&v) - n(want)).abs() < 1e-6 } else { v == *want };
        assert!(same, "{key} is {v}, not {want}: {}", got["items"]);
    }
}

#[test]
fn read_times_with_their_distance_from_utc() {
    for (s, want) in [
        ("0600 hrs (GMT+9) 7 Jan 2027", json!("2027-01-06T21:00Z")), ("7 Jan 2027 06:00 UTC+9", json!("2027-01-06T21:00Z")), ("0600 GMT-5 7 Jan 2027", json!("2027-01-07T11:00Z")), ("0600LT (UTC +09:00) 7 Jan 2027", json!("2027-01-06T21:00Z")),
        ("2027-01-07T06:00+09:00", json!("2027-01-06T21:00Z")), ("0600 UTC+0530 7 Jan 2027", json!("2027-01-07T00:30Z")), ("0600 UTC−5 Jan 7, 2027", json!("2027-01-07T11:00Z")), ("7 Jan 2027 0600 KST", json!("2027-01-06T21:00Z")),
        // Not a distance: a dash before the day.
        ("0600 UTC - 7 Jan 2027", json!("2027-01-07T06:00Z")), ("0600 UTC-7 Jan 2027", json!("2027-01-07T06:00Z")), ("0600LT-7 Jan 2027", json!("2027-01-07T06:00")),
        ("0600 hrs LT 7 Jan 2027 (2100 UTC)", json!("2027-01-07T06:00")), ("0600 UTC 7 Jan 2027", json!("2027-01-07T06:00Z")),
        ("0600 hrs GMT+29 7 Jan 2027", Value::Null),
    ] {
        let text = format!("Arrival Gwangyang: {s}");
        is(&ruled("record", &text), &[("arrived", want.clone())]);
        is(&pointed("record", &text, (1, "arrived", "", s)), &[("arrived", want)]);
    }
    is(&ruled("record", "All times in UTC+9\nArrived Gwangyang 0600 7 Jan 2027"), &[("arrived", json!("2027-01-06T21:00Z"))]);
}

#[test]
fn read_quantities_in_short_forms() {
    for (s, q, want) in [("25k mt", "25", 25000.0), ("25k mt", "25000", 25000.0), ("27.5K mts", "27.5", 27500.0), ("25kmt", "25000", 25000.0), ("25.000 mt", "25000", 25000.0), ("25,000 mt", "25000", 25000.0)] {
        let text = format!("cargo {s} scrap, Kakinada to Abidjan, usd 31.50 pmt");
        is(&pointed("cargo", &text, (1, "qty", q, s)), &[("qty", json!(want))]);
        is(&ruled("cargo", &text), &[("qty", json!(want)), ("rate", json!(31.5)), ("currency", json!("USD"))]);
    }
    let got = pointed("cargo", "cargo 25k mt scrap", (1, "qty", "25", "cargo 25"));
    is(&got, &[("qty", json!(25000.0))]);
    is(&ruled("cargo", "Freight usd 1.2 mio lumpsum"), &[("total", json!(1.2e6))]);
    is(&ruled("cargo", "Freight usd 750k lumpsum"), &[("total", json!(750_000.0))]);
    let unsure = ruled("cargo", "cargo 25,000/30,000 mt scrap");
    assert!(off(&unsure, "qty"), "a span is no quantity: {unsure}");
}

#[test]
fn read_the_room_of_the_holds_in_its_unit() {
    let sure = [
        "Grain capacity: 2,507,000\n(all capacities in cbft)", "GRAIN 2,507,000 / BALE 2,430,000 CFT", "Grain (cu.ft): 2,507,000", "Capacities in cubic feet\nGrain 2,507,000", "grain 2,507,000 cuft / 70,990 cbm",
    ];
    for text in sure {
        is(&pointed("vessel", text, (0, "grain", "2507000", "2,507,000")), &[("grain", json!(70990.0))]);
        is(&ruled("vessel", text), &[("grain", json!(70990.0))]);
    }
    is(&ruled("vessel", "GRAIN/BALE 2,507,000/2,430,000 CFT"), &[("grain", json!(70990.0)), ("bale", json!(68810.0))]);
    is(&ruled("vessel", "Grain 71,000 cbm, bale 68,000 cbm"), &[("grain", json!(71000.0)), ("bale", json!(68000.0))]);
    is(&ruled("vessel", "58,000 dwt, grain 71,000, bale 68,000"), &[("grain", json!(71000.0)), ("bale", json!(68000.0))]);
    for text in ["Grain capacity: 2,507,000", "Grain 71,000"] {
        assert!(off(&ruled("vessel", text), "grain"), "{text}");
        assert!(off(&pointed("vessel", text, (0, "grain", if text.contains("71") { "71000" } else { "2507000" }, text)), "grain"), "{text}");
    }
}

#[test]
fn read_prices_of_fuel_in_the_money_of_the_voyage() {
    let s = sample();
    let id = call(&s.app, "estimates.copy", json!({ "id": s.estimate, "name": "Own" }))["option_id"].clone();
    let doc = format!("voyage:{}", call(&s.app, "voyages.start", json!({ "option_id": id, "no": "2701" }))["voyage"]["id"]);
    let text = "Taboneo: received VLSFO 400 mt at EUR 520 pmt";
    let port = get(&s.app, &doc)["body"]["legs"][1]["port"].as_str().unwrap().to_string();
    let text = text.replace("Taboneo", &port);
    let items = [(1, "port", port.as_str(), port.as_str()), (1, "took_qty", "400", "VLSFO 400 mt"), (1, "took_price", "520", "520 pmt")];
    says(&s.app, &items);
    let got = read_doc(&s.app, "record", Some(&doc), &text);
    assert_eq!((on(&got, "took_price/VLSFO"), &got["missed"]), (Value::Null, &json!(1)), "no rate, so it is left out and told");
    put(&s.app, &doc, &[("rates/EUR", json!({ "rate": 1.1, "date": "2026-12-30", "by": "hand" }))]);
    let got = read_doc(&s.app, "record", Some(&doc), &text);
    is(&got, &[("took_price/VLSFO", json!(572.0))]);
    let v = call(&s.app, "read.apply", json!({ "kind": "record", "doc": doc, "items": got["items"] }));
    near(&v["body"]["legs"][1]["record"]["took"]["VLSFO"]["price"], 572.0);
    let usd = read_doc(&s.app, "record", Some(&doc), &text.replace("EUR", "USD"));
    is(&usd, &[("took_price/VLSFO", json!(520.0))]);
    // Nobody has a rate for a price that is sent as it stands.
    let raw = json!([{ "group": "g1", "key": "took_price/VLSFO", "value": 520, "cur": "JPY", "leg": "l2", "on": true }]);
    assert_eq!(fails(&s.app, "read.apply", json!({ "kind": "record", "doc": doc, "items": raw })), "error.nothing_found");
}

#[test]
fn read_cargoes_that_do_not_share_a_currency_or_a_rate_of_work() {
    let app = app();
    let text = "A) coal 30,000 mt Taboneo/Gwangyang usd 14.50 pmt disch 20,000 pwwd\nB) ore 20,000 mt Taboneo/Gwangyang eur 55 pmt disch 8,000 pwwd";
    says(&app, &[
        (1, "name", "coal", "coal"), (1, "qty", "30000", "30,000 mt"), (1, "load", "Taboneo", "Taboneo"), (1, "discharge", "Gwangyang", "Gwangyang"), (1, "rate", "14.5", "usd 14.50"), (1, "currency", "usd", "usd 14.50"), (1, "discharge_rate", "20000", "20,000 pwwd"),
        (2, "name", "ore", "ore"), (2, "qty", "20000", "20,000 mt"), (2, "load", "Taboneo", "Taboneo"), (2, "discharge", "Gwangyang", "Gwangyang"), (2, "rate", "55", "eur 55"), (2, "currency", "eur", "eur 55"), (2, "discharge_rate", "8000", "8,000 pwwd"),
    ]);
    let got = read_doc(&app, "cargo", None, text);
    let of = |key: &str| all(&got, key).iter().map(|i| i["on"].clone()).collect::<Vec<_>>();
    assert_eq!((of("rate"), of("discharge_rate"), &got["missed"]), (vec![json!(true), json!(false)], vec![json!(true), json!(false)], &json!(2)));
    let made = |items: &Value| call(&app, "read.apply", json!({ "kind": "cargo", "estimate_id": null, "items": items }))["body"].clone();
    let b = made(&got["items"]);
    assert_eq!((&b["currency"], &b["cargo"][0]["rate"], &b["cargo"][1]["rate"]), (&json!("USD"), &json!(14.5), &Value::Null));
    // Turned on by hand, what has no cell is kept in the notes.
    let mut every = got["items"].clone();
    every.as_array_mut().unwrap().iter_mut().for_each(|i| i["on"] = json!(true));
    let b = made(&every);
    assert_eq!((&b["currency"], &b["cargo"][1]["rate"]), (&json!("USD"), &Value::Null));
    let note = b["note"].as_str().unwrap();
    assert!(note.contains("eur 55") && note.contains("8,000 pwwd"), "{note}");
}

#[test]
fn read_ports_by_rule() {
    let got = ruled("cargo", "25k mt scrap, Kakinada to Gwangyang");
    is(&got, &[("discharge", json!("Gwangyang")), ("load", Value::Null)]);
    is(&ruled("cargo", "coal from Taboneo to Gwangyang"), &[("load", json!("Taboneo")), ("discharge", json!("Gwangyang"))]);
    is(&ruled("cargo", "to Gwangyang from Taboneo"), &[("load", json!("Taboneo")), ("discharge", json!("Gwangyang"))]);
    is(&ruled("cargo", "Load port: Taboneo\nDisch port - Gwangyang"), &[("load", json!("Taboneo")), ("discharge", json!("Gwangyang"))]);
    is(&ruled("cargo", "coal Taboneo / Gwangyang"), &[("load", json!("Taboneo")), ("discharge", json!("Gwangyang"))]);
    assert!(off(&ruled("cargo", "25,000 mt scrap Gwangyang"), "load"), "one port alone can be either");
}

#[test]
fn read_commissions_by_rule() {
    for text in ["주소수수료 3.75%, 중개 1.25%", "3.75% adcom + 1.25% brokerage", "address commission 3.75% brokerage 1.25%", "adcom: 3.75%\nbrokerage: 1.25%", "3.75% address comm, 1.25% broker", "3,75% adcom 1,25% brokerage"] {
        is(&ruled("cargo", text), &[("address", json!(3.75)), ("broker", json!(1.25))]);
    }
    let got = ruled("cargo", "MOLOO 10%, 3.75% adcom");
    is(&got, &[("address", json!(3.75)), ("broker", Value::Null)]);
    assert!(on(&got, "note").as_str().unwrap().contains("10%"));
    assert!(on(&ruled("cargo", "5% total commission"), "broker").is_null());
}

#[test]
fn read_a_ship_by_rule() {
    is(&ruled("vessel", "Summer draft 39.5 ft"), &[("draft", json!(12.04))]);
    is(&ruled("vessel", "55,800 dwt on 41'06\""), &[("dwt", json!(55800.0))]);
    for text in ["draft 41'06\"", "draft 41' 06\"", "draft 41 ft 6 in", "draft (ft): 41.5"] {
        is(&ruled("vessel", text), &[("draft", json!(12.65))]);
    }
    is(&pointed("vessel", "Summer draft 39.5 ft", (0, "draft", "39.5", "Summer draft 39.5")), &[("draft", json!(12.04))]);
    is(&pointed("vessel", "55,800 dwt on 41'06\"", (0, "draft", "41'06\"", "41'06\"")), &[("draft", json!(12.65))]);
    assert_eq!(pointed("vessel", "55,800 dwt on 41'06\"", (0, "dwt", "4106", "41'06\""))["missed"], 1);
    let got = ruled("vessel", "dwt 58,000, draft 12.8, Grain tba, TPC 56");
    is(&got, &[("dwt", json!(58000.0)), ("draft", json!(12.8)), ("tpc", json!(56.0)), ("grain", Value::Null)]);
    assert!(all(&got, "grain").is_empty());
    is(&ruled("vessel", "DWT: 58,000\nDraft: 12.8 m\nTPC: 56\nBuilt: 2014\nGT: 32,500"), &[("dwt", json!(58000.0)), ("draft", json!(12.8)), ("tpc", json!(56.0)), ("built", json!(2014.0)), ("gt", json!(32500.0))]);
    is(&ruled("vessel", "58.000 dwt, 12.8 m draft, tpc 22"), &[("dwt", json!(58000.0)), ("draft", json!(12.8)), ("tpc", json!(22.0))]);
    assert!(off(&ruled("vessel", "draft 39.5"), "draft"), "no ship draws that in metres");
}

#[test]
fn read_a_port_account_by_rule() {
    let won = ruled("charge", "도선료 19,045,000원\n예선료 ₩8,000,000\n합계 27,045,000원");
    assert_eq!(won["items"].as_array().unwrap().iter().map(|i| i["cur"].clone()).collect::<Vec<_>>(), vec![json!("KRW"); 2]);
    assert_eq!(won["total"]["same"], true);
    is(&ruled("charge", "Pilotage EUR 8.200\nTowage EUR 12.500,50"), &[("pilot", json!(8200.0)), ("tug", json!(12500.5))]);
    let mixed = ruled("charge", "Pilotage USD 8.200\nTowage USD 12,500.50");
    assert!(off(&mixed, "pilot"), "{mixed}");
    let less = ruled("charge", "도선료 USD 5,000\n할인 −1,000\n합계 USD 4,000");
    is(&less, &[("pilot", json!(5000.0)), ("other", json!(-1000.0))]);
    assert_eq!(less["total"], json!({ "sum": 4000.0, "written": 4000.0, "same": true }));
    is(&ruled("charge", "Pilotage - 4,000.00\nTowage USD -500.00"), &[("pilot", json!(4000.0)), ("tug", json!(-500.0))]);
    assert!(off(&ruled("charge", "Discount 1,000.00"), "other"), "no sign is written");
    is(&pointed("charge", "Discount USD -1,000.00", (1, "other", "1000", "Discount USD -1,000.00")), &[("other", json!(-1000.0))]);
    assert_eq!(all(&pointed("charge", "도선료 19,045,000원", (1, "pilot", "19045000", "19,045,000")), "pilot")[0]["cur"], "KRW");
    // What is taken keeps its sign and its currency.
    let app = app();
    let c = call(&app, "read.apply", json!({ "kind": "charge", "items": less["items"] }))["charge"].clone();
    assert_eq!(c["items"][1]["amount"]["v"], -1000.0);
}

#[test]
fn read_an_account_without_a_total() {
    assert_eq!(ruled("charge", "Pilotage USD 4,000.00\nTowage USD 8,000.00")["total"], Value::Null);
    let app = app();
    says(&app, &[(1, "pilot", "4000", "4,000.00"), (1, "tug", "8000", "8,000.00")]);
    assert_eq!(read_doc(&app, "charge", None, "Pilotage 4,000.00\nTowage 8,000.00")["total"], Value::Null);
    assert_eq!(ruled("charge", "Pilotage USD 4,000.00\nTowage USD 8,000.00\nTotal USD 12,500.00")["total"]["same"], false);
}

#[test]
fn read_freight_in_other_money_by_rule() {
    is(&ruled("cargo", "운임 톤당 14,500원"), &[("rate", json!(14500.0)), ("currency", json!("KRW"))]);
    is(&ruled("cargo", "freight 14.50 usd/mt"), &[("rate", json!(14.5)), ("currency", json!("USD"))]);
    let two = ruled("cargo", "30,000 mt coal usd 14.50 pmt\n20,000 mt ore usd 15.50 pmt");
    is(&two, &[("qty", json!(30000.0)), ("rate", json!(14.5))]);
    assert_eq!(two["missed"], 2, "the rules read one cargo and say what they left");
}

#[test]
fn read_labels_and_numbers_that_stand_in_pairs() {
    is(&ruled("vessel", "GRT/NRT 32,500/18,200\nSCNT / PCNT 33,000 / 27,000"), &[("gt", json!(32500.0)), ("suez", json!(33000.0)), ("panama", json!(27000.0))]);
    is(&ruled("vessel", "58,000 dwt / draft 12.8"), &[("dwt", json!(58000.0)), ("draft", json!(12.8))]);
    assert!(off(&ruled("vessel", "GRAIN / BALE 71,000 CBM"), "bale"));
    is(&ruled("cargo", "Gwangyang 1 port, load Taboneo"), &[("load", json!("Taboneo")), ("discharge", json!("Gwangyang"))]);
}

#[test]
fn read_no_wrong_amount_out_of_dates_and_dear_freights() {
    let got = ruled("charge", "Date 12.03.2026\nPilotage USD 4,000.00\nAgency fee (USD 1,200.00)");
    assert!(all(&got, "other").is_empty() && off(&got, "agency"), "{got}");
    assert!(off(&ruled("cargo", "freight usd 2,500 pmt"), "rate"), "2.5 is not what is written");
    assert_eq!(ruled("cargo", "usd 1.2m lumpsum")["missed"], 1);
}
