use super::*;
use crate::fuel;

fn profit_with(cells: &[(&str, Value)]) -> f64 {
    let (app, _, doc) = own();
    n(&put(&app, &doc, cells)["calc"]["profit"])
}

#[track_caller]
fn is(got: f64, want: f64) {
    near(&json!(got), want);
}

#[test]
fn the_first_example() {
    let (app, _, doc) = own();
    let burn = |b: f64, l: f64, i: f64, w: f64, f: &str| json!({ "fuel": f, "ballast": b, "laden": l, "idle": i, "work": w });
    let aux = |s: f64, i: f64, w: f64| json!({ "fuel": "MGO", "sea": s, "idle": i, "work": w });
    let v = put(&app, &doc, &[
        ("vessel/sets/s1/ballast", json!(14)), ("vessel/sets/s1/laden", json!(14)),
        ("vessel/sets/s1/main", burn(26.0, 26.5, 2.5, 4.5, "VLSFO")), ("vessel/sets/s1/main_zone", burn(26.25, 28.25, 2.5, 4.9, "ULSFO")),
        ("vessel/sets/s1/aux", aux(0.1, 0.1, 0.1)), ("vessel/sets/s1/aux_zone", aux(0.05, 0.5, 0.5)),
        ("margin_sea", json!(0)), ("margin_port", json!(0)), ("hire", json!(9000)), ("hold", json!(4500)),
        ("comms/by", json!("sum")), ("comms/amount", json!(1795.5)),
        ("prices/VLSFO", json!(340)), ("prices/MGO", json!(380)), ("prices/ULSFO", json!(300)),
        ("cargo/c1/qty", json!(45000)), ("cargo/c1/rate", json!(24.5)),
        ("legs/l2/miles", json!(3186)), ("legs/l2/zone_miles", json!(1505)), ("legs/l3/miles", json!(4828)), ("legs/l3/zone_miles", json!(856)),
        ("legs/l2/weather", json!(0)), ("legs/l3/weather", json!(0)), ("legs/l2/zone_port", json!(true)), ("legs/l3/zone_port", json!(true)),
        ("legs/l2/rate", json!(7000)), ("legs/l3/rate", json!(7000)), ("legs/l2/idle", json!(0.5)),
        ("legs/l2/charge/one", json!(100000)), ("legs/l3/charge/one", json!(50000)), ("legs/l2/des", json!(5000)), ("legs/l3/des", json!(5999)),
    ]);
    let k = &v["calc"];
    near(&k["days"], 37.708);
    near(&k["zone_days"], 20.88);
    near(&k["expenses"]["bunker"], 230657.58);
    near(&k["opex"], 453077.08);
    near(&k["op_profit"], 649422.92);
    near(&k["hire"], 326648.44);
    near(&k["profit"], 322774.48);
    near(&k["daily"], 17222.27);
    let used = |f: &str| k["fuels"].as_array().unwrap().iter().find(|l| l["fuel"] == f).unwrap()["used"].clone();
    near(&used("VLSFO"), 443.35);
    near(&used("ULSFO"), 255.05);
    near(&used("MGO"), 8.96);
}

#[test]
fn the_sample_options() {
    let s = sample();
    let k: Vec<Value> = s.docs.iter().map(|d| get(&s.app, d)["calc"].take()).collect();
    near(&k[0]["days"], 23.032);
    near(&k[0]["expenses"]["bunker"], 216023.51);
    near(&k[0]["expenses"]["comms"], 1151.58);
    near(&k[0]["opex"], 392050.08);
    near(&k[0]["op_profit"], 405449.92);
    near(&k[0]["hire"], 266014.27);
    near(&k[0]["profit"], 139435.65);
    near(&k[0]["daily"], 17604.12);
    near(&k[0]["margin"], 17.48);
    near(&k[0]["ton_profit"], 2.54);
    near(&k[0]["loadable"]["tons"], 53190.0);
    assert_eq!(k[0]["loadable"]["by"], "draft");
    let tons: Vec<f64> = k[0]["loadable"]["rows"].as_array().unwrap().iter().map(|r| n(&r["tons"]).round()).collect();
    assert_eq!(tons, [54400.0, 56550.0, 53190.0]);
    near(&k[1]["profit"], 163895.73);
    near(&k[2]["profit"], 21793.75);
    assert!(k[2]["daily"].is_null());
    near(&k[3]["profit"], 5976.40);
    near(&k[3]["revenue"], 441000.0);
    near(&k[3]["opex"], 60803.60);
    near(&k[3]["daily"], 11734.46);
}

#[test]
fn a_rate_of_nothing_still_costs() {
    let (app, _, doc) = own();
    let k = put(&app, &doc, &[("cargo/c1/rate", json!(0))])["calc"].take();
    near(&k["daily"], -15290.99);
    assert!(k["margin"].is_null());
    is(profit_with(&[("cargo/c1/rate", json!(14))]), 113310.65);
    is(profit_with(&[("prices/VLSFO", json!(610))]), 120300.01);
}

#[test]
fn an_empty_sheet_has_no_daily_figures() {
    let app = app();
    let v = call(&app, "estimates.add", json!({ "name": "Blank", "kind": "voyage" }));
    let k = call(&app, "options.get", json!({ "id": v["option_id"] }))["calc"].take();
    near(&k["days"], 0.0);
    near(&k["profit"], 0.0);
    for key in ["daily", "margin", "ton_profit", "day_profit"] {
        assert!(k[key].is_null(), "{key}");
    }
}

#[test]
fn target_rates() {
    let s = sample();
    let ask = |a: Value| {
        let mut a = a;
        (a["doc"], a["what"], a["share"], a["fixed"]) = (json!(s.docs[0]), json!("target"), json!("same"), a["fixed"].clone());
        call(&s.app, "analyze", a)
    };
    for (a, rate) in [(json!({ "total": 0 }), 11.8314), (json!({ "total": 100000 }), 13.7453), (json!({ "daily": 3000 }), 13.1538)] {
        let got = ask(a);
        assert!((n(&got["rows"][0]["new_rate"]) - rate).abs() < 0.00006, "{got}");
        assert_eq!(got["sets"][0]["path"], "cargo/c1/rate");
    }
    let fixed = ask(json!({ "total": 0, "fixed": ["c1"] }));
    assert_eq!((&fixed["why"], &fixed["sets"]), (&json!("bad.all_fixed"), &Value::Null));
    assert_eq!(ask(json!({ "total": -9e6 }))["why"], "bad.negative");
}

#[test]
fn a_sum_shared_by_miles() {
    // Four cargoes on one route: what each pays a ton follows the miles between its ports.
    let (qty, miles) = ([15000.0, 10000.0, 10000.0, 15000.0], [9409.0, 8864.0, 12466.0, 12003.0]);
    let k = 1525000.0 / qty.iter().zip(miles).map(|(q, m)| q * m).sum::<f64>();
    is(k * miles[2], 35.57);
    is(k * miles[3], 34.25);
    let (app, _, doc) = own();
    let add = |list: &str, row: Value| call(&app, "doc.add", json!({ "doc": doc, "list": list, "after": null, "row": row }));
    add("legs", json!({ "type": "discharge", "port": "Busan", "miles": 100 }));
    let v = add("cargo", json!({ "name": "B", "load": "Taboneo", "discharge": "Busan", "qty": 10000, "rate": 10 }));
    let got = call(&app, "analyze", json!({ "doc": doc, "what": "target", "total": 100000, "share": "miles", "fixed": [] }));
    let r = &got["rows"];
    assert!(n(&r[1]["miles"]) > n(&r[0]["miles"]), "{v}");
    assert!((n(&r[0]["new_rate"]) / n(&r[1]["new_rate"]) - n(&r[0]["miles"]) / n(&r[1]["miles"])).abs() < 1e-9);
    near(&got["profit"], 100000.0);
}

#[test]
fn sensitivity_and_the_point_of_no_profit() {
    let s = sample();
    let ask = |a: Value| {
        let mut a = a;
        (a["doc"], a["what"]) = (json!(s.docs[0]), json!("sensitivity"));
        call(&s.app, "analyze", a)
    };
    let t = ask(json!({ "of": "rate", "step": 0.5 }));
    let at = |v: f64| t["rows"].as_array().unwrap().iter().find(|r| (n(&r["value"]) - v).abs() < 1e-9).unwrap()["profit"].clone();
    for (rate, profit) in [(13.5, 87185.65), (14.0, 113310.65), (14.5, 139435.65), (15.0, 165560.65), (15.5, 191685.65)] {
        near(&at(rate), profit);
    }
    assert!((n(&t["zero"]) - 11.8314).abs() < 0.00006);
    assert_eq!(t["rows"].as_array().unwrap().iter().filter(|r| r["now"] == true).count(), 1);
    near(&ask(json!({ "of": "hire" }))["zero"], 18289.99);
    let fuel = ask(json!({ "of": "fuel", "fuel": "VLSFO", "step": 50 }));
    near(&fuel["rows"].as_array().unwrap().iter().find(|r| r["value"] == 610.0).unwrap()["profit"], 120300.01);
    // Rows below nothing are left out.
    assert!(ask(json!({ "of": "rate", "step": 5 }))["rows"].as_array().unwrap().iter().all(|r| n(&r["value"]) >= 0.0));
}

#[test]
fn solving_for_one_of_four() {
    let s = sample();
    let ask = |a: Value| {
        let mut a = a;
        (a["doc"], a["what"]) = (json!(s.docs[0]), json!("solve"));
        call(&s.app, "analyze", a)
    };
    near(&ask(json!({ "find": "qty", "profit": 0 }))["value"], 42983.73);
    near(&ask(json!({ "find": "hire", "profit": 0 }))["value"], 18289.99);
    let p = ask(json!({ "find": "profit", "rate": 14 }));
    near(&p["value"], 113310.65);
    assert_eq!(p["over_loadable"], true);
    assert_eq!(ask(json!({ "find": "hire", "profit": 9e6 }))["why"], "bad.negative");
    assert_eq!(ask(json!({ "find": "qty", "profit": -9e6 }))["why"], "bad.no_answer");
}

#[test]
fn speed_pairs() {
    let s = sample();
    let got = call(&s.app, "analyze", json!({ "doc": s.docs[0], "what": "speed", "pick": ["s2", "s2"] }));
    let r = got["rows"].as_array().unwrap();
    assert_eq!((r.len(), &got["one_set"]), (4, &json!(false)));
    let of = |b: &str, l: &str| r.iter().find(|r| r["ballast"] == b && r["laden"] == l).unwrap()["profit"].clone();
    near(&of("s1", "s1"), 139435.65);
    near(&of("s2", "s2"), 163895.73);
    assert_eq!(r.iter().filter(|r| r["best"] == true).count(), 1);
    let applied = call(&s.app, "doc.set", json!({ "doc": s.docs[0], "sets": got["sets"] }));
    near(&applied["calc"]["profit"], 163895.73);
}

#[test]
fn a_locked_profit_moves_the_rate() {
    let (app, _, doc) = own();
    let v = put(&app, &doc, &[("lock", json!({ "what": "profit", "value": 139435.65 }))]);
    near(&v["calc"]["profit"], 139435.65);
    let v = put(&app, &doc, &[("prices/VLSFO", json!(610))]);
    assert!((n(&v["body"]["cargo"][0]["rate"]) - 14.8662).abs() < 0.00006);
    near(&v["calc"]["profit"], 139435.65);
    assert_eq!(fails(&app, "doc.set", json!({ "doc": doc, "sets": sets(&[("cargo/c1/rate", json!(15))]) })), "bad.locked");
    // An analysis that changes the rate opens the lock first.
    let got = call(&app, "analyze", json!({ "doc": doc, "what": "target", "total": 0, "share": "same", "fixed": [] }));
    assert_eq!(got["sets"][0]["path"], "lock");
    near(&call(&app, "doc.set", json!({ "doc": doc, "sets": got["sets"] }))["calc"]["profit"], 0.0);
}

#[test]
fn reaching_the_base() {
    let s = sample();
    let id = |i: usize| s.docs[i][7..].parse::<i64>().unwrap();
    let t = call(&s.app, "compare", json!({ "ids": [id(0), id(1), id(2), id(3)], "base": id(0), "by": "cargo" }));
    let c = &t["columns"];
    near(&c[1]["reach"], 13032.19);
    near(&c[1]["gaps"]["profit"], 24460.08);
    near(&json!(-n(&c[1]["gaps"]["bunker"])), 42892.65);
    assert_eq!((&c[0]["gaps"], &c[1]["best"], &c[2]["daily"], &c[3]["rate"]), (&Value::Null, &json!(true), &Value::Null, &Value::Null));
    assert_eq!(c[0]["ports"], "Taboneo → Gwangyang");
    assert!(!t["sentence"].as_str().unwrap().is_empty());
    let by_rate = call(&s.app, "compare", json!({ "ids": [id(0), id(1)], "base": id(0), "by": "vessel" }));
    let rate = by_rate["columns"][1]["reach"].clone();
    near(&put(&s.app, &s.docs[1], &[("cargo/c1/rate", rate)])["calc"]["profit"], 139435.65);
    put(&s.app, &s.docs[1], &[("rates/EUR/rate", json!(1.1))]);
    call(&s.app, "doc.currency", json!({ "doc": s.docs[1], "to": "EUR", "how": "convert" }));
    let mixed = call(&s.app, "compare", json!({ "ids": [id(0), id(1)], "base": id(0), "by": "cargo" }));
    assert_eq!((&mixed["currency_mixed"], &mixed["columns"][1]["gaps"]), (&json!(true), &Value::Null));
}

#[test]
fn a_canal_toll() {
    let (app, _, doc) = own();
    let v = call(&app, "doc.canal_row", json!({ "doc": doc, "leg": "l3", "canal": "suez" }));
    let leg = v["body"]["legs"].as_array().unwrap().iter().find(|l| l["type"] == "canal").unwrap()["id"].clone();
    let toll = json!({ "steps": [{ "to": 5000, "rate": 8 }, { "to": null, "rate": 5 }], "tons": 30000, "sdr": 1.35, "extra": 11000 });
    let got = call(&app, "analyze", json!({ "doc": doc, "what": "toll", "leg": leg, "toll": toll }));
    near(&got["total"], 233750.0);
    assert_eq!(got["tons_from"], "hand");
}

#[test]
fn a_month_of_messages_follows_the_calendar() {
    let (app, _, doc) = own();
    let v = put(&app, &doc, &[
        ("start", json!("2027-01-30T08:00")), ("comms/by", json!("calendar")), ("margin_sea", json!(3)), ("margin_port", json!(0)),
        ("legs/l2/miles", json!(0)), ("legs/l3/miles", json!(0)), ("legs/l2/work", json!(0)), ("legs/l3/work", json!(0)), ("legs/l2/idle", json!(0)), ("legs/l3/idle", json!(0)),
    ]);
    near(&v["calc"]["days"], 3.0);
    near(&v["calc"]["expenses"]["comms"], 150.35);
}

#[test]
fn stock_priced_three_ways() {
    let one = |how: &str, lots: [(f64, f64); 2], used: f64| {
        let (app, _, doc) = own();
        let own = n(&get(&app, &doc)["calc"]["fuels"][0]["used"]);
        // Bring the use to the wanted tons with the speed table, then buy the second lot at the load port.
        let k = used / own;
        let main: Value = json!({ "fuel": "VLSFO", "ballast": 24.0 * k, "laden": 27.0 * k, "idle": 3.0 * k, "work": 5.0 * k });
        let v = put(&app, &doc, &[
            ("vessel/sets/s1/main", main), ("stock/use", json!(true)), ("stock/how", json!(how)), ("prices/MGO", json!(0)),
            ("stock/start/VLSFO", json!({ "qty": lots[0].0, "price": lots[0].1 })), ("legs/l2/supply_in/VLSFO", json!({ "qty": lots[1].0, "price": lots[1].1 })),
        ]);
        v["calc"]["fuels"].as_array().unwrap().iter().find(|l| l["fuel"] == "VLSFO").unwrap()["amount"].clone()
    };
    let short = [(200.0, 500.0), (350.0, 550.0)];
    assert_eq!(fuel::WAYS.len(), 3);
    near(&one("supply_first", short, 657.57), 346285.00);
    near(&one("average", short, 657.57), 349707.68);
    near(&one("fifo", short, 657.57), 351663.50);
    let enough = [(1000.0, 400.0), (600.0, 500.0)];
    near(&one("average", enough, 700.0), 306250.0);
    near(&one("fifo", enough, 700.0), 280000.0);
}

#[test]
fn a_speed_between_two_sets() {
    let (app, _, doc) = own();
    put(&app, &doc, &[("vessel/sets/s1/ballast", json!(13)), ("vessel/sets/s1/main/ballast", json!(24))]);
    let v = get(&app, &doc);
    let (_, _, part) = fuel::between(&v["body"], 12.25, false).unwrap();
    is(16.5 + part * (24.0 - 16.5), 20.25);
    assert_eq!(fails(&app, "doc.set", json!({ "doc": doc, "sets": sets(&[("legs/l2/speed", json!(15))]) })), "bad.speed_between");
    assert_eq!(fails(&app, "doc.set", json!({ "doc": doc, "sets": sets(&[("legs/l2/speed", json!(0))]) })), "bad.range");
}

#[test]
fn linked_ports_share_the_stay() {
    let (app, _, doc) = own();
    call(&app, "doc.split", json!({ "doc": doc, "cargo": "c1", "port": "Busan", "qty": 25000 }));
    let v = get(&app, &doc);
    let legs: Vec<Value> = v["body"]["legs"].as_array().unwrap().iter().filter(|l| l["type"] == "discharge").map(|l| l["id"].clone()).collect();
    let v = call(&app, "doc.group", json!({ "doc": doc, "legs": legs, "on": true, "rate": 10000, "idle": 0 }));
    let work: Vec<f64> = legs.iter().map(|id| n(&v["calc"]["legs"][id.as_str().unwrap()]["work"])).collect();
    assert_eq!(work, [3.0, 2.5]);
}

#[test]
fn an_amount_in_another_currency() {
    let (app, _, doc) = own();
    let eur = json!({ "v": 10000, "cur": "EUR" });
    assert_eq!(fails(&app, "doc.set", json!({ "doc": doc, "sets": sets(&[("hold", eur.clone())]) })), "bad.no_currency");
    let v = put(&app, &doc, &[("rates/EUR/rate", json!(1.1)), ("hold", eur)]);
    near(&v["calc"]["expenses"]["hold"], 11000.0);
    assert_eq!(fails(&app, "doc.set", json!({ "doc": doc, "sets": sets(&[("rates/EUR/rate", json!(0))]) })), "bad.rate");
}
