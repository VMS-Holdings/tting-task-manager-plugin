use crate::app::This;
use crate::common::{Cx, local};
use crate::{files, fonts};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use plugin_kit::App;
use plugin_kit::serde_json::{Value, json};
use std::sync::Arc;

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAADUlEQVR4nGP4zwAE/wEHAAH/4iOeWQAAAABJRU5ErkJggg==";

fn open(lang: &str) -> Arc<App> {
    App::test(This, env!("CARGO_MANIFEST_DIR"), lang)
}

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn put(app: &App, name: &str, data: &str) -> Value {
    call(app, "file.put", json!({ "name": name, "data": data, "done": true }))["file"].clone()
}

fn made(app: &App, out: &Value) -> Vec<u8> {
    std::fs::read(app.env().data.join(out["files"][0].as_str().unwrap())).unwrap()
}

#[test]
fn a_file_comes_in_pieces_and_goes_out_whole() {
    let app = open("ko");
    let up = call(&app, "file.put", json!({ "name": "../메모.txt", "data": STANDARD.encode("벨트 "), "done": false }))["up"].clone();
    let f = call(&app, "file.put", json!({ "up": up, "name": "../메모.txt", "data": STANDARD.encode("교체"), "done": true }))["file"].clone();
    assert_eq!(f["name"], "메모.txt");
    let got = call(&app, "file.get", json!({ "id": f["id"], "from": 0 }));
    assert_eq!((String::from_utf8(STANDARD.decode(got["data"].as_str().unwrap()).unwrap()).unwrap(), &got["next"]), ("벨트 교체".to_string(), &Value::Null));
    assert_eq!(made(&app, &call(&app, "file.get", json!({ "id": f["id"], "save": true }))), "벨트 교체".as_bytes());
    assert_eq!(app.call("file.put", &json!({ "name": "a.exe", "data": "", "done": true })).unwrap_err().1, "error.file_kind");
    assert!(app.call("file.put", &json!({ "up": "../../x", "name": "a.txt", "data": "", "done": true })).is_ok(), "a path is not taken as the name of a piece");
    let big = STANDARD.encode(vec![0_u8; 21 * 1024 * 1024]);
    assert_eq!(app.call("file.put", &json!({ "name": "a.pdf", "data": big, "done": false })).unwrap_err().1, "error.file_big");
}

#[test]
fn two_records_can_hold_one_file() {
    let app = open("en");
    let f = put(&app, "a.png", PNG);
    let env = app.env();
    let c = app.db().unwrap();
    let x = Cx { c: &c, env: &env, now: plugin_kit::now_ms() };
    files::attach(&x, "request", 1, &json!([f["id"]])).unwrap();
    files::attach(&x, "work", 1, &json!([f["id"]])).unwrap();
    assert_eq!(files::of(&x, "request", 1).unwrap().as_array().unwrap().len(), 1);
    let second = files::of(&x, "work", 1).unwrap()[0]["id"].clone();
    files::attach(&x, "request", 1, &json!([])).unwrap();
    assert!(app.call("file.get", &json!({ "id": second, "from": 0 })).is_ok());
    assert!(app.call("file.get", &json!({ "id": f["id"], "from": 0 })).is_err());
    files::attach(&x, "work", 1, &Value::Null).unwrap();
    assert_eq!(files::of(&x, "work", 1).unwrap().as_array().unwrap().len(), 1);
}

#[test]
fn a_work_becomes_a_pdf_in_every_language() {
    if !fonts::any() {
        return;
    }
    for lang in plugin_kit::LANGS {
        let app = open(lang);
        let photo = put(&app, "a.png", PNG);
        let part = call(&app, "part.save", json!({ "name": "벨트 ベルト 皮带", "stock": 5, "price": 12000, "location": call(&app, "state", json!({}))["names"]["locations"][0]["id"] }))["id"].clone();
        let long = "Le tapis n° 2 s'arrête — 皮带磨损，需要更换。ベルトの交換。 ".repeat(60);
        let work = call(&app, "work.save", json!({ "title": "=1+1 교체", "about": long, "files": [photo["id"]], "parts": [{ "part": part, "qty": 2 }] }))["id"].clone();
        call(&app, "work.time", json!({ "work": work, "kind": "work", "minutes": 50, "rate": 30000, "day": call(&app, "state", json!({}))["today"] }));
        let out = call(&app, "export.work", json!({ "id": work }));
        assert!(made(&app, &out).starts_with(b"%PDF"), "{lang}");
        let csv = String::from_utf8(made(&app, &call(&app, "export.works", json!({ "ids": [work] })))).unwrap();
        assert!(csv.starts_with('\u{feff}') && csv.contains("'=1+1"), "{csv}");
        let asset = call(&app, "asset.save", json!({ "name": "컨베이어 1호" }))["id"].clone();
        assert!(made(&app, &call(&app, "export.labels", json!({ "ids": [asset] }))).starts_with(b"%PDF"));
    }
}

#[test]
fn parts_come_in_from_a_table() {
    let app = open("ko");
    let table = "품명,품번,현재고,최소재고,단가,보관장소,적용설비,구매처\nV벨트 A40,B-40,4,2,\"12,000\",3공장,포장기 1호|포장기 2호,새봄상사\n오링,O-20,많음,1,10,,,\n,X,1,1,1,,,\nV벨트 A40,B-40,9,2,1,,,";
    let ask = json!({ "kind": "parts", "text": table });
    let read = call(&app, "import.read", ask.clone());
    assert_eq!((&read["map"]["name"], &read["map"]["stock"], &read["map"]["vendor"], &read["rows"]), (&json!(0), &json!(2), &json!(7), &json!(4)));
    let mut ask = json!({ "kind": "parts", "text": table, "map": read["map"], "same": "skip" });
    let plan = call(&app, "import.plan", ask.clone());
    assert_eq!((&plan["new"], plan["bad"].as_array().unwrap().iter().map(|b| (b["row"].as_i64().unwrap(), b["why"].as_str().unwrap())).collect::<Vec<_>>()), (&json!(1), vec![(3, "bad.stock"), (4, "bad.name"), (5, "bad.twice")]));
    assert_eq!(plan["makes"], json!({ "locations": ["3공장"], "types": [], "assets": ["포장기 1호", "포장기 2호"], "vendors": ["새봄상사"] }));
    assert_eq!(call(&app, "import.run", ask.clone())["added"], 1);
    let state = call(&app, "state", json!({}));
    let part = &state["parts"][0];
    assert_eq!((&part["name"], &part["stock"], &part["price"], part["assets"].as_array().unwrap().len()), (&json!("V벨트 A40"), &json!(4), &json!(12000), 2));
    let id = part["id"].clone();
    assert_eq!(call(&app, "detail", json!({ "kind": "part", "id": id }))["log"][0]["why"], "import");
    // Over again: what the file does not have stays.
    ask["text"] = json!("품명,품번,현재고\nV벨트 A40,B-40,7");
    ask["map"] = json!({ "name": 0, "code": 1, "stock": 2 });
    assert_eq!(call(&app, "import.run", ask.clone())["skipped"], 1);
    ask["same"] = json!("over");
    assert_eq!(call(&app, "import.run", ask)["changed"], 1);
    let part = call(&app, "detail", json!({ "kind": "part", "id": id }));
    assert_eq!((&part["stock"], &part["low"], &part["price"]), (&json!(7), &json!(2), &json!(12000)));
}

#[test]
fn machines_find_the_one_above_them_in_the_same_file() {
    let app = open("en");
    let out = call(&app, "import.run", json!({ "kind": "assets", "text": "name,parent,criticality\nDrive motor,Conveyor 1,critical\nConveyor 1,,", "map": { "name": 0, "parent": 1, "criticality": 2 }, "same": "skip" }));
    assert_eq!((&out["added"], &out["made"]), (&json!(2), &json!(0)));
    let state = call(&app, "state", json!({}));
    let assets = state["assets"].as_array().unwrap();
    let of = |name: &str| assets.iter().find(|a| a["name"] == name).unwrap();
    assert_eq!((&of("Drive motor")["parent"], &of("Drive motor")["criticality"]), (&of("Conveyor 1")["id"], &json!("critical")));
}

#[test]
fn readings_come_in_by_time_and_only_once() {
    let app = open("ko");
    let meter = call(&app, "meter.save", json!({ "name": "온도", "unit": "℃" }))["id"].clone();
    let table = "2026-03-02 10:00, 62.5\n2026-03-01, 61\n03/02, 5\n2199-01-01, 5\n2026-03-03, x";
    let read = call(&app, "import.read", json!({ "kind": "readings", "text": table }));
    assert_eq!((&read["map"], &read["dates"]), (&json!({ "at": 0, "value": 1 }), &json!("ok")));
    let ask = json!({ "kind": "readings", "text": table, "map": read["map"], "meter": meter });
    let plan = call(&app, "import.plan", ask.clone());
    assert_eq!(plan["bad"].as_array().unwrap().iter().map(|b| b["why"].as_str().unwrap()).collect::<Vec<_>>(), ["bad.date", "bad.at", "bad.value"]);
    assert_eq!(call(&app, "import.run", ask.clone())["added"], 2);
    let rows = call(&app, "readings", json!({ "meter": meter, "days": 0 }))["rows"].clone();
    assert_eq!((local(rows[0]["at"].as_i64().unwrap()).to_string(), &rows[1]["value"]), ("2026-03-01 12:00:00".to_string(), &json!(62.5)));
    assert_eq!(call(&app, "import.run", ask)["skipped"], 2);
    let read = call(&app, "import.read", json!({ "kind": "readings", "text": "date,value\n03/04/2026,1" }));
    assert_eq!(read["dates"], "ask");
}

fn plan(app: &App, kind: &str, text: &str, map: Value, more: Value) -> (Value, Value) {
    let mut ask = json!({ "kind": kind, "text": text, "map": map, "same": "skip" });
    for (k, v) in more.as_object().unwrap() {
        ask[k] = v.clone();
    }
    (call(app, "import.plan", ask.clone()), ask)
}

#[test]
fn two_codes_are_two_parts_under_one_name() {
    let app = open("en");
    let place = call(&app, "state", json!({}))["names"]["locations"][0]["id"].clone();
    call(&app, "part.save", json!({ "name": "Belt", "code": "Q-2", "stock": 1, "location": place }));
    let table = "name,code,stock\nBelt,Z-1,3\nBelt,Z-2,7";
    let (seen, ask) = plan(&app, "parts", table, json!({ "name": 0, "code": 1, "stock": 2 }), json!({ "same": "over" }));
    assert_eq!((&seen["new"], &seen["same"]), (&json!(2), &json!(0)));
    assert_eq!(call(&app, "import.run", ask)["added"], 2);
    let state = call(&app, "state", json!({}));
    let stock: Vec<_> = state["parts"].as_array().unwrap().iter().map(|p| (p["code"].as_str().unwrap(), p["stock"].as_i64().unwrap())).collect();
    assert!(stock.contains(&("Q-2", 1)) && stock.contains(&("Z-1", 3)) && stock.contains(&("Z-2", 7)), "{stock:?}");
    call(&app, "part.save", json!({ "name": "Bolt", "stock": 1, "location": place }));
    let (seen, _) = plan(&app, "parts", "name,code,stock\nBolt,B-1,3\nBolt,B-2,7", json!({ "name": 0, "code": 1, "stock": 2 }), json!({ "same": "over" }));
    assert_eq!((&seen["same"], &seen["bad"][0]["why"]), (&json!(1), &json!("bad.twice")), "one part without a code cannot take two lines");
}

#[test]
fn one_wrong_line_does_not_hold_up_the_others() {
    let app = open("en");
    let gone = call(&app, "asset.save", json!({ "name": "Old", "code": "OLD" }))["id"].clone();
    call(&app, "asset.delete", json!({ "ids": [gone] }));
    let table = format!("name,code,year,parent\nLong,{},,\nYoung,Y,19,\nOwn,O,,Own\nA,,,B\nB,,,A\nReuse,OLD,,\nChild,C,,Young\nL7,,,L6\nL6,,,L5\nL5,,,L4\nL4,,,L3\nL3,,,L2\nL2,,,L1\nL1,,,", "x".repeat(101));
    let map = json!({ "name": 0, "code": 1, "year": 2, "parent": 3 });
    let (seen, ask) = plan(&app, "assets", &table, map, json!({}));
    let why: Vec<(u64, &str)> = seen["bad"].as_array().unwrap().iter().map(|b| (b["row"].as_u64().unwrap(), b["why"].as_str().unwrap())).collect();
    assert_eq!(why, [(2, "bad.code"), (3, "bad.year"), (4, "bad.parent"), (5, "bad.parent"), (6, "bad.parent"), (7, "bad.code"), (8, "bad.parent"), (9, "bad.parent"), (10, "error.too_deep")]);
    assert_eq!((&seen["new"], &seen["makes"]["assets"]), (&json!(5), &json!([])));
    assert!(call(&app, "state", json!({}))["assets"].as_array().unwrap().is_empty(), "a look changes nothing");
    let out = call(&app, "import.run", ask);
    assert_eq!((&out["added"], out["bad"].as_array().unwrap().len()), (&json!(5), 9));
    let (seen, ask) = plan(&app, "parts", "name,unit,stock\nA,a unit far too long to keep,1\nB,pcs,1.239\nC,pcs,2", json!({ "name": 0, "unit": 1, "stock": 2 }), json!({}));
    assert_eq!((&seen["new"], &seen["bad"][0]["why"], &seen["bad"][1]["why"]), (&json!(1), &json!("bad.unit"), &json!("bad.stock")));
    assert_eq!(call(&app, "import.run", ask)["added"], 1);
    assert_eq!(app.call("import.plan", &json!({ "kind": "readings", "text": "2026-01-01,1", "map": { "at": 0, "value": 1 } })).unwrap_err().1, "bad.meter");
}

#[test]
fn empty_lines_do_not_cut_a_long_table() {
    let app = open("en");
    let table = |n: usize| format!("name\n{}", (0..n).map(|i| format!("Part {i}\n,\n")).collect::<String>());
    assert_eq!(call(&app, "import.read", json!({ "kind": "parts", "text": table(3000) }))["rows"], 3000);
    assert_eq!(app.call("import.read", &json!({ "kind": "parts", "text": table(5001) })).unwrap_err().1, "error.import_long");
    let (seen, _) = plan(&app, "parts", "name;price\nBelt;0,455\nOil;61,123", json!({ "name": 0, "price": 1 }), json!({}));
    assert_eq!((&seen["rows"][0]["read"]["price"], &seen["rows"][1]["read"]["price"]), (&json!(0.455), &json!(61.123)));
    let (seen, _) = plan(&app, "readings", "day,value\n03/04/2026,1", json!({ "at": 0, "value": 1 }), json!({ "meter": call(&app, "meter.save", json!({ "name": "m", "unit": "u" }))["id"] }));
    assert_eq!(seen["dates"], "ask");
}
