use super::*;

fn rows(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap()
}

#[test]
fn a_time_charter_in() {
    let app = sampled();
    let v = call(&app, "open", json!({ "id": 1 }));
    let c = &v["calc"];
    assert_eq!((&c["start"], &c["first"], &c["last"], &c["est"]), (&json!("2026-11-18 06:00"), &json!("2027-04-03 06:00"), &json!("2027-07-03 06:00"), &json!("2027-05-18 18:00")));
    let t = rows(&c["hires"]["rows"]);
    assert_eq!((t.len(), &t[0]["total"], &t[3]["total"], &t[3]["due"], &t[12]["total"]), (13, &json!("592375.00"), &json!("178875.00"), &json!("2027-01-02 06:00"), &json!("-395612.51")));
    let amounts: Vec<&str> = t[3]["lines"].as_array().unwrap().iter().map(|l| l["amount"].as_str().unwrap()).collect();
    assert_eq!(amounts, ["187500.00", "-7031.25", "-2343.75", "750.00"]);
    assert_eq!((&c["hires"]["total"]["paid"], &c["hires"]["total"]["coming"]), (&json!("950125.00"), &json!("1214262.49")));
    assert_eq!((&c["exts"]["e1"]["start"], &c["exts"]["e1"]["end"]), (&json!("2027-06-18 06:00"), &json!("2027-11-18 06:00")));
    assert_eq!((&v["sample"], &t[0]["state"], &t[3]["state"], &t[4]["state"]), (&json!(true), &json!("paid"), &json!("soon"), &json!("plan")));
}

#[test]
fn a_time_charter_out_with_an_installment_that_is_late() {
    let app = sampled();
    let c = call(&app, "open", json!({ "id": 2 }))["calc"].clone();
    assert_eq!((&c["start"], &c["est"]), (&json!("2026-12-13 12:00"), &json!("2027-01-30 12:00")));
    let t = &c["hires"]["rows"][1];
    assert_eq!((&t["total"], &t["state"], &t["hire"], &t["comm"]), (&json!("207675.00"), &json!("late"), &json!("213000.00"), &json!("-5325.00")));
    assert_eq!(c["notices"]["n1"]["date"], "2026-12-31");
}

#[test]
fn a_cargo_and_a_contract_of_affreightment() {
    let app = sampled();
    let v = call(&app, "open", json!({ "id": 3 }));
    assert_eq!((&v["calc"]["min"], &v["calc"]["max"], &v["calc"]["freight"]["id"]), (&json!("45000"), &json!("55000"), &json!("r1")));
    assert_eq!((&v["lock"], v["locked"].as_array().unwrap().is_empty()), (&json!("confirmed"), false));
    let v = call(&app, "open", json!({ "id": 4 }));
    let c = &v["calc"];
    assert_eq!((&c["min"], &c["max"], &c["fixed"], &c["left"]), (&json!("324000"), &json!("396000"), &json!("135000"), &json!("225000")));
    let l = rows(&v["liftings"]["rows"]);
    assert_eq!((l.len(), &l[3]["from"], &l[6]["firm"], &l[0]["done"]), (8, &json!("2027-01-30 00:00"), &json!(false), &json!(true)));
    let fourth = call(&app, "open", json!({ "id": 8 }));
    assert_eq!((&fourth["tasks"][0]["date"], &fourth["tasks"][0]["start"]), (&json!("2027-01-10"), &json!("2027-01-05")));
    assert_eq!(fourth["calc"]["coa_freight"][0]["rate"], "19.8");
}

#[test]
fn what_is_due() {
    let app = sampled();
    let d = call(&app, "due", json!({}));
    assert_eq!(d["counts"], json!({ "all": 34, "hire": 7, "notice": 12, "option": 1, "nomination": 5, "laycan": 8, "task": 1 }));
    assert_eq!(call(&app, "state", json!({}))["badge"], 2);
    let first = &d["rows"][0];
    assert_eq!((&first["key"], &first["amount"], &first["left"], &first["place"]), (&json!("hire:2:2"), &json!("207675.00"), &json!(-3), &json!("contracts/2/turns")));
    let w = call(&app, "widget", json!({ "what": "hire" }));
    assert_eq!(w["sums"], json!([{ "currency": "USD", "in": { "paid": "357750.00", "left": "0.00" }, "out": { "paid": "207675.00", "left": "207675.00" }, "open": 0 }]));
    assert_eq!(call(&app, "widget", json!({ "what": "next" }))["upto"], 2);
}

#[test]
fn it_goes_as_it_came() {
    let app = sampled();
    let own = make(&app, "tc", "in", json!({ "vessel": "Morning Tide" }));
    assert_eq!(call(&app, "sample.load", json!({}))["n"], 12);
    assert_eq!(call(&app, "sample.clear", json!({}))["n"], 12);
    let l = call(&app, "list", json!({}));
    assert_eq!((&l["total"], &l["rows"][0]["id"]), (&json!(1), &own["id"]));
    assert_eq!(call(&app, "due", json!({}))["counts"]["all"], 0);
    sampled();
}
