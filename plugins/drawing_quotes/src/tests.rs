use crate::app::This;
use crate::{files, parts, sample, tools};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use plugin_kit::mcp::Server;
use plugin_kit::rusqlite::Connection;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, db};
use std::sync::Arc;
use std::time::{Duration, Instant};

const WON: i64 = 10_000;

fn open() -> Arc<App> {
    App::test(This, env!("CARGO_MANIFEST_DIR"), "ko")
}

#[track_caller]
fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

#[track_caller]
fn fails(app: &App, method: &str, args: Value) -> String {
    app.call(method, &args).expect_err(method).1
}

#[track_caller]
fn tool(app: &App, name: &str, args: Value) -> Value {
    app.tool(&format!("drawing_quotes_{name}"), &args, None, false).unwrap_or_else(|e| panic!("{name}: {e:?}"))["result"].clone()
}

#[track_caller]
fn approved(app: &App, name: &str, args: Value) -> (Value, Value) {
    let name = format!("drawing_quotes_{name}");
    let card = app.card(&name, &args, "ko").unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let done = app.tool(&name, &args, Some(&card["stamp"]), false).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    (card, done["result"].clone())
}

fn part(app: &App, id: &Value) -> Value {
    call(app, "part", json!({ "id": id }))["part"].clone()
}

/// A part with these fields.
#[track_caller]
fn made(app: &App, set: Value) -> Value {
    let p = call(app, "part.add", json!({}))["part"].clone();
    if set.as_object().unwrap().is_empty() { p } else { change(app, &p, set) }
}

#[track_caller]
fn change(app: &App, p: &Value, set: Value) -> Value {
    let v = call(app, "part.change", json!({ "id": p["id"], "rev": p["rev"], "set": set }));
    assert!(v["part"].is_object(), "{v}");
    v["part"].clone()
}

/// A bracket with one operation of 190 min and 14 min at 60,000 an hour.
#[track_caller]
fn bracket(app: &App) -> Value {
    let p = made(app, json!({ "number": "A-1", "name": "브래킷", "material": "알루미늄 6061", "x": 116, "y": 90, "z": 70, "yield_bp": 9500 }));
    let line = call(app, "operation.add", json!({ "part": p["id"], "name": "가공", "place": "inside" }));
    let set = json!({ "setup_cs": 1_140_000, "run_cs": 84_000, "setup_rate_e4": 60_000 * WON, "run_rate_e4": 60_000 * WON });
    call(app, "operation.change", json!({ "id": line["id"], "rev": 1, "set": set }))["part"].clone()
}

fn ids(v: &Value) -> Vec<i64> {
    v.as_array().unwrap().iter().map(|x| x["id"].as_i64().unwrap()).collect()
}

fn values(v: &Value) -> Vec<i64> {
    v.as_array().unwrap().iter().map(|a| a["v"].as_i64().unwrap()).collect()
}

#[test]
fn every_part_of_the_screen_is_declared() {
    let app = open();
    call(&app, "state", json!({}));
    assert_eq!(app.problems(), Vec::<String>::new());
    let asks = app.contract()["asks"].clone();
    for m in ["part.delete", "file.delete", "read.start", "price.confirm", "price.margin", "cost.copy", "import.add", "rule.delete", "process.delete", "stock.delete", "search.delete", "defaults.save", "sample.clear", "part.process", "process.save", "cost.undo"] {
        assert!(asks.as_array().unwrap().contains(&json!(m)), "{m}");
    }
}

#[test]
fn every_text_of_the_server_is_there() {
    let app = open();
    let (texts, contract) = (app.env().texts, app.contract());
    let app_methods: Vec<&str> = contract["methods"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    let code = concat!(include_str!("tools.rs"), include_str!("setup.rs"), include_str!("sample.rs"), include_str!("draft.rs"), include_str!("parts.rs"), include_str!("lines.rs"), include_str!("files.rs"), include_str!("check.rs"), include_str!("cost.rs"), include_str!("num.rs"), include_str!("similar.rs"), include_str!("history.rs"), include_str!("read.rs"), include_str!("finding.rs"), include_str!("actuals.rs"), include_str!("import.rs"));
    let keys = code.split('"').filter(|k| ["error.", "card.", "sample.", "draft."].iter().any(|p| k.starts_with(p)) && !k.contains(['{', ' ']) && !k.ends_with('.') && !app_methods.contains(k));
    for k in keys {
        assert_ne!(texts.t("ko", k, &[]), k);
    }
}

#[test]
fn starts_with_lists_but_no_made_up_prices() {
    let s = call(&open(), "state", json!({}));
    assert_eq!((s["materials"].as_array().unwrap().len(), s["processes"].as_array().unwrap().len()), (6, 3));
    assert!(s["materials"].as_array().unwrap().iter().all(|m| m["price_e4"].is_null() && m["density"].is_number()));
    assert_eq!(s["processes"][0]["operations"][0]["setup_rate_e4"], Value::Null);
    assert_eq!((&s["defaults"]["currency"], &s["defaults"]["drawing_unit"], &s["defaults"]["allowance"]), (&json!("KRW"), &json!("mm"), &json!(6)));
    let en = App::test(This, env!("CARGO_MANIFEST_DIR"), "en");
    let d = call(&en, "state", json!({}))["defaults"].clone();
    assert_eq!((&d["currency"], &d["drawing_unit"], &d["allowance"]), (&json!("USD"), &json!("in"), &json!(6.35)));
}

#[test]
fn the_sample_comes_to_the_promised_numbers() {
    let app = open();
    let mine = made(&app, json!({ "number": "MINE" }));
    let id = call(&app, "sample.load", json!({}))["part"].clone();
    assert_eq!(call(&app, "sample.load", json!({}))["part"], id);
    let s = call(&app, "state", json!({}));
    assert_eq!((&s["sample"], &s["counts"]["history"]), (&json!(7), &json!(6)));
    let p = part(&app, &id);
    assert_eq!((p["findings"].as_array().unwrap().len(), p["files"][0]["state"].clone(), p["files"][0]["page"][0]["w"].clone()), (28, json!("read"), json!(2202)));
    assert_eq!((p["customer"].clone(), p["assignee"].clone()), (json!(""), json!("")));
    assert_eq!(p["cost"]["operations"][0]["amounts"][0]["missing"], "rate");
    let found = call(&app, "similar", json!({ "part": id }));
    let past: Vec<(&Value, &Value)> = found["items"].as_array().unwrap().iter().map(|i| (&i["number"], &i["match_bp"])).collect();
    assert_eq!(past, [(&json!("BR-0978"), &json!(10_000)), (&json!("BR-0977"), &json!(9943))]);

    let d = call(&app, "draft", json!({ "part": id }))["draft"].clone();
    assert_eq!((&d["by"], &d["base"]["number"], &d["learned"]), (&json!("rules"), &json!("BR-0977"), &json!("안쪽 필렛에 맞는 공구를 따로 샀음")));
    let lines = d["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 4);
    assert_eq!((&lines[2]["action"], &lines[2]["now"]["setup_cs"], &lines[2]["to"]["setup_cs"], &lines[2]["to"]["run_cs"], &lines[2]["source"]["kind"]), (&json!("change"), &json!(1_080_000), &json!(1_140_000), &json!(84_000), &json!("actual")));
    let keys: Vec<&Value> = lines.iter().map(|l| &l["key"]).collect();
    call(&app, "draft.use", json!({ "part": id, "stamp": d["stamp"], "keys": keys }));
    let p = call(&app, "price.margin", json!({ "part": id, "bp": 2500 }))["part"].clone();
    assert_eq!(p["cost"]["sums"]["total"], json!([498_259, 818_926, 2_315_375]));
    assert_eq!(p["cost"]["price"]["unit_e4"], json!([664_345 * WON, 109_190 * WON, 61_743 * WON]));
    assert_eq!((&p["cost"]["missing"], &p["cost"]["last"]["number"]), (&json!(0), &json!("BR-0977")));
    let p = call(&app, "price.confirm", json!({ "part": id, "rev": p["rev"] }))["part"].clone();
    assert_eq!((&p["cost"]["price"]["total"][1], &p["status"]), (&json!(1_091_900), &json!("done")));

    let (card, _) = approved(&app, "sample", json!({ "action": "clear" }));
    assert_eq!(card["rows"][0]["value"], "7");
    let s = call(&app, "state", json!({}));
    assert_eq!((ids(&s["parts"]), s["processes"].as_array().unwrap().len(), s["materials"].as_array().unwrap().len()), (vec![mine["id"].as_i64().unwrap()], 3, 6));
}

#[test]
fn the_sample_has_prices_in_every_currency() {
    for currency in ["JPY", "CNY", "USD", "EUR", "BRL"] {
        let app = open();
        call(&app, "defaults.save", json!({ "currency": currency }));
        let id = call(&app, "sample.load", json!({}))["part"].clone();
        let d = call(&app, "draft", json!({ "part": id }))["draft"].clone();
        let keys: Vec<&Value> = d["lines"].as_array().unwrap().iter().map(|l| &l["key"]).collect();
        let p = call(&app, "draft.use", json!({ "part": id, "stamp": d["stamp"], "keys": keys }))["part"].clone();
        assert_eq!((&p["currency"], &p["cost"]["missing"]), (&json!(currency), &json!(0)));
        assert!(p["cost"]["sums"]["total"][0].as_i64().unwrap() > 0);
    }
}

#[test]
fn shows_the_drawings_of_the_sample() {
    let app = open();
    let id = call(&app, "sample.load", json!({}))["part"].clone();
    let file = part(&app, &id)["files"][0]["id"].clone();
    let page = call(&app, "page.image", json!({ "file": file, "n": 1 }));
    assert!(page["data"].as_str().unwrap().starts_with("data:image/png;base64,iVBOR") && page["texts"].as_array().unwrap().len() > 30);
    assert!(call(&app, "thumbs", json!({ "files": [file, 999] })).as_object().unwrap().len() == 1);
    assert!(STANDARD.decode(call(&app, "file.open", json!({ "file": file }))["data"].as_str().unwrap()).unwrap().starts_with(b"%PDF"));
    assert_eq!(fails(&app, "page.image", json!({ "file": file, "n": 2 })), "error.gone");
    assert_eq!(files::texts(&app.db().unwrap(), file.as_i64().unwrap(), 1).unwrap()[1].s, "MOUNT BRACKET");
}

#[test]
fn checks_the_fields_of_a_part() {
    let app = open();
    let p = made(&app, json!({ "x": 116, "y": 90, "z": 70, "volume": 124_488 }));
    assert_eq!(p["removal_bp"], 8297);
    let refuse = |set: Value| fails(&app, "part.change", json!({ "id": p["id"], "rev": p["rev"], "set": set }));
    for (set, error) in [
        (json!({ "x": 0 }), "bad_size"), (json!({ "x": -1 }), "bad_size"), (json!({ "x": 100_000.1 }), "bad_size"), (json!({ "volume": 730_801 }), "bad_volume"), (json!({ "z": 5 }), "bad_volume"),
        (json!({ "removal_bp": 10_000 }), "bad_rate"), (json!({ "yield_bp": 0 }), "bad_rate"), (json!({ "yield_bp": 10_100 }), "bad_rate"), (json!({ "quantities": [] }), "bad_quantity"),
        (json!({ "quantities": [1.5] }), "bad_quantity"), (json!({ "quantities": [1_000_001] }), "bad_quantity"), (json!({ "quantities": [1, 2, 3, 4, 5, 6, 7, 8, 9] }), "too_many"),
        (json!({ "number": "가".repeat(81) }), "too_long"), (json!({ "status": "done" }), "failed"), (json!({ "currency": "XXX" }), "failed"), (json!({ "wrong": 1 }), "failed"), (json!({}), "nothing"),
    ] {
        assert_eq!(refuse(set.clone()), format!("error.{error}"), "{set}");
    }
    let q = change(&app, &p, json!({ "quantities": [50, 1, 50, 10], "number": "가".repeat(80), "x": 100_000, "removal_bp": 5000 }));
    assert_eq!((&q["quantities"], &q["volume"], &q["x"]), (&json!([1, 10, 50]), &json!(315_000_000), &json!(100_000)));
    assert_eq!(change(&app, &q, json!({ "volume": null }))["removal_bp"], Value::Null);
}

#[test]
fn says_what_someone_else_changed() {
    let app = open();
    let p = made(&app, json!({ "number": "A" }));
    let other = change(&app, &p, json!({ "name": "축" }));
    // The number was not touched meanwhile, the name was.
    let q = call(&app, "part.change", json!({ "id": p["id"], "rev": p["rev"], "set": { "number": "B" } }))["part"].clone();
    assert_eq!((&q["number"], &q["name"]), (&json!("B"), &json!("축")));
    let no = call(&app, "part.change", json!({ "id": p["id"], "rev": p["rev"], "set": { "name": "판" } }));
    assert_eq!(no, json!({ "conflict": { "rev": q["rev"], "now": { "name": "축" } } }));
    assert_eq!(change(&app, &json!({ "id": p["id"], "rev": no["conflict"]["rev"] }), json!({ "name": "판" }))["name"], "판");
    assert_eq!(call(&app, "part.change", json!({ "id": 999, "rev": 1, "set": { "name": "x" } })), json!({ "gone": true }));
    assert!(other["rev"].as_i64() > p["rev"].as_i64());

    let b = bracket(&app);
    let line = &b["cost"]["operations"][0];
    let no = call(&app, "operation.change", json!({ "id": line["id"], "rev": 1, "set": { "run_cs": 1 } }));
    assert_eq!(no, json!({ "conflict": { "rev": 2, "now": { "run_cs": 84_000 } } }));
}

#[test]
fn keeps_what_was_computed_beside_what_the_person_wrote() {
    let app = open();
    let p = bracket(&app);
    assert_eq!(p["status"], "active");
    let l = p["cost"]["operations"][0].clone();
    assert_eq!((values(&l["amounts"]), &l["fields"]["setup_cs"]["own"]), (vec![218_000, 344_000, 932_000], &Value::Null));
    let set = |rev: i64, set: Value, clear: Value| call(&app, "operation.change", json!({ "id": l["id"], "rev": rev, "set": set, "clear": clear }))["part"]["cost"]["operations"][0].clone();
    let changed = set(2, json!({ "setup_cs": 600_000, "amounts": { "10": 5 } }), json!([]));
    assert_eq!((&changed["fields"]["setup_cs"]["calc"], &changed["fields"]["setup_cs"]["own"]), (&json!(1_140_000), &json!(600_000)));
    assert_eq!((values(&changed["amounts"]), &changed["amounts"][1]["own"]), (vec![128_000, 5, 842_000], &json!(true)));
    let back = set(3, json!({ "amounts": { "10": null } }), json!(["setup_cs"]));
    assert_eq!((values(&back["amounts"]), &back["fields"]["setup_cs"]["own"]), (vec![218_000, 344_000, 932_000], &Value::Null));
    let preview = call(&app, "cost.preview", json!({ "operation": l["id"], "set": { "run_cs": 0 }, "clear": [] }));
    assert_eq!(values(&preview["amounts"]), [190_000, 190_000, 190_000]);
    assert_eq!(part(&app, &p["id"])["cost"]["operations"][0]["fields"]["run_cs"]["calc"], 84_000);
    for (bad, error) in [(json!({ "setup_cs": -1 }), "bad_time"), (json!({ "setup_cs": 600_000_001 }), "bad_time"), (json!({ "efficiency_bp": 0 }), "bad_rate"), (json!({ "amounts": { "7": 1 } }), "bad_quantity"), (json!({ "x": 1 }), "failed")] {
        assert_eq!(fails(&app, "operation.change", json!({ "id": l["id"], "rev": 4, "set": bad })), format!("error.{error}"));
    }
    let huge = json!({ "id": l["id"], "rev": 4, "set": { "setup_rate_e4": 9_007_199_254_740_991_i64, "setup_cs": 600_000_000 } });
    assert_eq!(fails(&app, "operation.change", huge), "error.too_large");
    assert_eq!(part(&app, &p["id"])["cost"]["operations"][0]["rev"], 4);
}

#[test]
fn a_material_line_follows_the_part() {
    let app = open();
    let stock = call(&app, "state", json!({}))["materials"][0].clone();
    let saved = call(&app, "stock.save", json!({ "id": stock["id"], "rev": 1, "name": stock["name"], "family": stock["family"], "density": 2.7, "price_e4": 9000 * WON, "per": "kg" }));
    assert_eq!(saved["materials"][0]["currency"], "KRW");
    let p = bracket(&app);
    let v = call(&app, "material_line.add", json!({ "part": p["id"], "method": "block" }));
    let l = v["part"]["cost"]["materials"][0].clone();
    assert_eq!((values(&l["amounts"]), &l["weight"], &l["source"]["kind"]), (vec![43_259, 237_926, 1_146_375], &json!(2.4033), &json!("materials")));
    let q = change(&app, &v["part"], json!({ "x": 118 }));
    assert_eq!(q["cost"]["materials"][0]["fields"]["x"]["calc"], 118);
    let bar = call(&app, "material_line.change", json!({ "id": l["id"], "rev": 1, "set": { "method": "bar", "bar_length": 3000, "grip": 100, "bar_e4": 84_000 * WON } }))["part"]["cost"]["materials"][0].clone();
    assert_eq!((&bar["fields"]["part_length"]["calc"], &bar["pieces"], &bar["counts"]), (&json!(118), &json!(23), &json!([1, 1, 3])));
    let gone = call(&app, "material_line.delete", json!({ "id": l["id"] }));
    assert!(gone["part"]["cost"]["materials"].as_array().unwrap().is_empty());
    let back = call(&app, "material_line.restore", json!({ "removed": gone["removed"] }));
    assert_eq!(back["part"]["cost"]["materials"][0]["counts"], json!([1, 1, 3]));
    let mut bad = gone["removed"].clone();
    bad["base"]["bar_length"] = json!("x");
    assert_eq!(fails(&app, "material_line.restore", json!({ "removed": bad })), "error.bad_size");
}

#[test]
fn moves_removes_and_limits_operations() {
    let app = open();
    let p = made(&app, json!({}));
    for n in ["a", "b", "c"] {
        call(&app, "operation.add", json!({ "part": p["id"], "name": n, "place": "inside" }));
    }
    let names = |p: &Value| p["cost"]["operations"].as_array().unwrap().iter().map(|o| o["name"].as_str().unwrap().to_string()).collect::<String>();
    let ops = part(&app, &p["id"])["cost"]["operations"].clone();
    assert_eq!(names(&call(&app, "operation.move", json!({ "id": ops[2]["id"], "to": 0 }))["part"]), "cab");
    assert_eq!(names(&call(&app, "operation.move", json!({ "id": ops[2]["id"], "to": 9 }))["part"]), "abc");
    let gone = call(&app, "operation.delete", json!({ "id": ops[1]["id"] }));
    assert_eq!(names(&gone["part"]), "ac");
    assert_eq!(names(&call(&app, "operation.restore", json!({ "removed": gone["removed"] }))["part"]), "abc");
    for _ in 3..50 {
        call(&app, "operation.add", json!({ "part": p["id"], "name": "x", "place": "outside" }));
    }
    assert_eq!(fails(&app, "operation.add", json!({ "part": p["id"], "name": "x", "place": "inside" })), "error.too_many");
    assert_eq!(fails(&app, "operation.add", json!({ "part": p["id"], "name": " ", "place": "inside" })), "error.need_name");
}

#[test]
fn a_process_brings_its_lines_and_can_be_taken_back() {
    let app = open();
    let s = call(&app, "state", json!({}));
    let mill = &s["processes"][0];
    let saved = call(&app, "process.save", json!({ "id": mill["id"], "rev": 1, "name": "밀링", "yield_bp": 9000, "prices": [{ "name": "소재", "scope": "material", "mode": "markup", "bp": 1000 }],
        "operations": [{ "name": "가공", "place": "inside", "setup_cs": 6000, "setup_rate_e4": 60_000 * WON }] }));
    assert_eq!((&saved["processes"][0]["currency"], &saved["processes"][0]["operations"][0]["run_cs"]), (&json!("KRW"), &Value::Null));
    let p = bracket(&app);
    let before = p["cost"]["operations"].clone();
    let q = call(&app, "part.process", json!({ "id": p["id"], "rev": p["rev"], "process": mill["id"], "how": "keep" }))["part"].clone();
    assert_eq!((&q["process"], &q["cost"]["operations"], &q["yield_bp"]), (&json!("밀링"), &before, &json!(9500)));
    let q = call(&app, "part.process", json!({ "id": p["id"], "rev": q["rev"], "process": mill["id"], "how": "replace" }))["part"].clone();
    assert_eq!((&q["yield_bp"], &q["cost"]["operations"][0]["amounts"][0]["v"], q["cost"]["lines"].as_array().unwrap().len()), (&json!(9000), &json!(1000), 2));
    assert!(q["cost"]["lines"].as_array().unwrap().iter().filter(|l| l["fixed"] == true).count() == 1);
    let back = call(&app, "cost.undo", json!({ "part": p["id"] }))["part"].clone();
    assert_eq!((values(&back["cost"]["operations"][0]["amounts"]), &back["yield_bp"], &back["cost"]["undo"]), (vec![218_000, 344_000, 932_000], &json!(9500), &json!(false)));
    assert_eq!(fails(&app, "cost.undo", json!({ "part": p["id"] })), "error.nothing");
}

#[test]
fn keeps_rates_in_the_template_but_no_times() {
    let app = open();
    let p = bracket(&app);
    let line = p["cost"]["operations"][0]["id"].clone();
    assert_eq!(fails(&app, "line.keep", json!({ "operation": line })), "error.no_process");
    let mill = call(&app, "state", json!({}))["processes"][0]["id"].clone();
    call(&app, "part.process", json!({ "id": p["id"], "rev": p["rev"], "process": mill, "how": "keep" }));
    assert_eq!(call(&app, "line.keep", json!({ "operation": line }))["ok"], true);
    let kept = call(&app, "state", json!({}))["processes"][0].clone();
    let op = kept["operations"].as_array().unwrap().iter().find(|o| o["name"] == "가공").unwrap().clone();
    assert_eq!((&op["setup_rate_e4"], &op["setup_cs"], &kept["currency"]), (&json!(60_000 * WON), &Value::Null, &json!("KRW")));
    let new = call(&app, "operation.add", json!({ "part": p["id"], "name": "가공", "place": "inside" }));
    assert_eq!(new["part"]["cost"]["operations"][1]["fields"]["run_rate_e4"]["calc"], 60_000 * WON);
}

#[test]
fn the_person_sets_margins_and_unit_prices() {
    let app = open();
    let p = bracket(&app);
    let id = &p["id"];
    let preview = call(&app, "price.preview", json!({ "part": id, "bp": 2500 }));
    let set = call(&app, "price.margin", json!({ "part": id, "bp": 2500 }))["part"].clone();
    assert_eq!((&preview["price"], &preview["lines"][0]["added"]), (&set["cost"]["price"], &set["cost"]["lines"][0]["added"]));
    assert_eq!(set["cost"]["price"]["margin_bp"], json!([2500, 2500, 2500]));
    assert_eq!(fails(&app, "price.margin", json!({ "part": id, "bp": 9501 })), "error.bad_rate");
    let line = call(&app, "price.add", json!({ "part": id, "name": "외주 관리", "scope": "outside", "mode": "markup", "bp": 90_000 }));
    let up = call(&app, "price.rates", json!({ "part": id, "how": "up", "bp": 20_000, "quantities": [10], "own_too": false }));
    assert_eq!(up["clamped"], 2);
    let rates = |p: &Value, i: usize| p["cost"]["lines"][i]["rates"].as_array().unwrap().iter().map(|r| r["bp"].as_i64().unwrap()).collect::<Vec<_>>();
    assert_eq!((rates(&up["part"], 0), rates(&up["part"], 1)), (vec![2500, 9500, 2500], vec![90_000, 100_000, 90_000]));
    let kept = call(&app, "price.rates", json!({ "part": id, "how": "set", "bp": 1000, "quantities": [1, 10, 50], "own_too": false }))["part"].clone();
    assert_eq!(rates(&kept, 0), [1000, 9500, 1000]);
    let all = call(&app, "price.rates", json!({ "part": id, "how": "set", "bp": 1000, "quantities": [1, 10, 50], "own_too": true }))["part"].clone();
    assert_eq!((rates(&all, 0), &all["cost"]["lines"][0]["bp"], &all["cost"]["lines"][0]["rates"][1]["own"]), (vec![1000, 1000, 1000], &json!(1000), &json!(false)));
    let gone = call(&app, "price.delete", json!({ "id": line["id"] }));
    assert_eq!(call(&app, "price.restore", json!({ "removed": gone["removed"] }))["part"]["cost"]["lines"].as_array().unwrap().len(), 2);
    assert_eq!(fails(&app, "price.delete", json!({ "id": all["cost"]["lines"][0]["id"] })), "error.fixed_line");

    let own = call(&app, "price.unit", json!({ "part": id, "quantity": 10, "e4": 110_000 * WON }))["part"]["cost"]["price"].clone();
    assert_eq!((&own["total"][1], &own["profit"][1], &own["unit_own"]), (&json!(1_100_000), &json!(756_000), &json!([false, true, false])));
    assert_eq!(fails(&app, "price.unit", json!({ "part": id, "quantity": 10, "e4": 5000 })), "error.bad_number");
    call(&app, "price.decimals", json!({ "part": id, "digits": 2 }));
    call(&app, "price.unit", json!({ "part": id, "quantity": 10, "e4": 5000 }));
    let q = part(&app, id);
    assert_eq!((&q["cost"]["price"]["total"][1], &q["cost"]["price"]["below"][1]), (&json!(5), &json!(true)));
    // A quantity that goes takes what was written for it along.
    let less = change(&app, &q, json!({ "quantities": [1, 20] }));
    assert_eq!(change(&app, &less, json!({ "quantities": [1, 10] }))["cost"]["price"]["unit_own"], json!([false, false]));
}

#[test]
fn a_confirmed_part_is_locked_until_it_is_opened() {
    let app = open();
    let p = bracket(&app);
    let id = &p["id"];
    let stale = call(&app, "price.confirm", json!({ "part": id, "rev": p["rev"].as_i64().unwrap() - 1 }));
    assert!(stale["conflict"].is_object());
    let q = call(&app, "price.confirm", json!({ "part": id, "rev": p["rev"] }))["part"].clone();
    let line = q["cost"]["operations"][0].clone();
    for (method, args) in [
        ("part.change", json!({ "id": id, "rev": q["rev"], "set": { "name": "x" } })), ("operation.add", json!({ "part": id, "name": "x", "place": "inside" })), ("operation.change", json!({ "id": line["id"], "rev": line["rev"], "set": { "name": "x" } })),
        ("operation.delete", json!({ "id": line["id"] })), ("price.margin", json!({ "part": id, "bp": 1 })), ("price.unit", json!({ "part": id, "quantity": 1, "e4": 0 })), ("price.confirm", json!({ "part": id, "rev": q["rev"] })),
        ("cost.copy", json!({ "part": id, "from": id })), ("draft", json!({ "part": id })),
    ] {
        assert_eq!(fails(&app, method, args), "error.confirmed", "{method}");
    }
    let lines = json!([{ "id": line["id"], "setup_cs": 1_200_000, "run_cs": 90_000 }]);
    let done = call(&app, "actuals.save", json!({ "part": id, "rev": q["rev"], "lines": lines, "caution": "공구 조심", "outcome": "won" }))["part"].clone();
    assert_eq!((&done["caution"], &done["outcome"], &done["cost"]["operations"][0]["actual_run_cs"]), (&json!("공구 조심"), &json!("won"), &json!(90_000)));
    assert_eq!(done["cost"]["sums"], q["cost"]["sums"]);
    let job = call(&app, "job", json!({ "id": id }))["job"].clone();
    assert_eq!((&job["sums"]["total"], &job["operations"][0]["actual_setup_cs"]), (&json!([218_000, 344_000, 932_000]), &json!(1_200_000)));
    let row = call(&app, "history", json!({ "q": "a-1" }))["items"][0].clone();
    assert_eq!((&row["setup_cs"], &row["actual_setup_cs"], &row["searchable"]), (&json!(1_140_000), &json!(1_200_000), &json!(true)));
    assert_eq!(call(&app, "price.reopen", json!({ "part": id }))["part"]["status"], "active");
}

#[test]
fn finds_similar_work_as_the_original_does() {
    let app = open();
    let mill = call(&app, "state", json!({}))["processes"][0]["id"].clone();
    let sized = |x: i64, y: i64, z: i64, material: &str| {
        let p = made(&app, json!({ "number": format!("{x}-{y}-{z}"), "material": material, "x": x, "y": y, "z": z }));
        call(&app, "part.process", json!({ "id": p["id"], "rev": p["rev"], "process": mill, "how": "replace" }))["part"].clone()
    };
    let confirm = |p: &Value| call(&app, "price.confirm", json!({ "part": p["id"], "rev": p["rev"] }));
    for p in [sized(118, 90, 70, "알루미늄 6061"), sized(72, 110, 88, "알루미늄 7075"), sized(116, 90, 70, "스테인리스 304")] {
        confirm(&p);
    }
    sized(116, 90, 70, "알루미늄 6061");
    let now = sized(116, 90, 70, "알루미늄 6061");
    let ask = |pct: i64, material: &str| {
        let on = json!({ "on": true, "pct": pct });
        call(&app, "similar", json!({ "part": now["id"], "criteria": { "s": on, "m": on, "l": on, "material": material, "process": null } }))
    };
    let found = |v: &Value| v["items"].as_array().unwrap().iter().map(|i| i["match_bp"].as_i64().unwrap()).collect::<Vec<_>>();
    assert_eq!((found(&ask(5, "family")), ask(5, "family")["loose"].clone()), (vec![9943], json!(2)));
    assert_eq!(found(&ask(6, "family")), [9943, 9658]);
    assert_eq!(found(&ask(6, "exact")), [9943]);
    assert_eq!(found(&ask(6, "")), [10_000, 9943, 9658]);
    assert_eq!(now["similar"], 1);
    call(&app, "sample.load", json!({}));
    assert_eq!(part(&app, &now["id"])["similar"], 1, "made-up work is not compared with the person's");
    assert_eq!(ask(5, "family")["off"], json!({ "volume": "empty", "area": "empty" }));
    let on = json!({ "on": true, "pct": 26 });
    assert_eq!(fails(&app, "similar", json!({ "part": now["id"], "criteria": { "s": on } })), "error.bad_rate");
    let saved = call(&app, "search.add", json!({ "name": "크기만", "criteria": { "s": { "on": true, "pct": 7 } } }));
    assert_eq!(saved["searches"][0]["criteria"]["s"]["pct"], 7);
    assert_eq!(fails(&app, "search.add", json!({ "name": "크기만", "criteria": null })), "error.name_taken");
}

/// A past bracket and a new one with an operation of the same name.
fn past_and_new(app: &App) -> (Value, Value) {
    let mill = call(app, "state", json!({}))["processes"][0]["id"].clone();
    let with = |p: &Value| call(app, "part.process", json!({ "id": p["id"], "rev": p["rev"], "process": mill, "how": "keep" }))["part"].clone();
    let old = with(&bracket(app));
    call(app, "price.confirm", json!({ "part": old["id"], "rev": old["rev"] }));
    (old, with(&bracket(app)))
}

#[test]
fn a_draft_does_not_cover_what_the_person_wrote_without_asking() {
    let app = open();
    let (old, new) = past_and_new(&app);
    let actual = json!([{ "id": old["cost"]["operations"][0]["id"], "setup_cs": 1_200_000, "run_cs": null }]);
    call(&app, "actuals.save", json!({ "part": old["id"], "rev": part(&app, &old["id"])["rev"], "lines": actual }));
    let line = new["cost"]["operations"][0].clone();
    call(&app, "operation.change", json!({ "id": line["id"], "rev": line["rev"], "set": { "setup_cs": 60_000 } }));
    let d = call(&app, "draft", json!({ "part": new["id"] }))["draft"].clone();
    let l = d["lines"].as_array().unwrap().iter().find(|l| l["kind"] == "operation").unwrap().clone();
    assert_eq!((&l["own"], &l["on"], &l["to"]["setup_cs"], &l["now"]["setup_cs"]), (&json!(true), &json!(false), &json!(1_200_000), &json!(60_000)));
    assert!(l["to"]["run_cs"].is_null(), "the time is the same already");
    let args = json!({ "part": new["id"], "stamp": d["stamp"], "keys": [l["key"]] });
    let with = |action: &str| {
        let mut a = args.clone();
        a["action"] = json!(action);
        a
    };
    assert!(app.tool("drawing_quotes_use_draft", &with("apply"), None, false).unwrap_err().1.contains("apply_over"));
    let (card, _) = approved(&app, "use_draft", with("apply_over"));
    assert_eq!(card["rows"][2]["value"], "가공: 10분 + — → 200분 + —");
    let after = part(&app, &new["id"])["cost"]["operations"][0].clone();
    assert_eq!((&after["fields"]["setup_cs"], &after["source"]["kind"]), (&json!({ "calc": 1_200_000, "own": null, "at": null }), &json!("actual")));
    let back = tool(&app, "use_draft", json!({ "action": "undo", "part": new["id"] }));
    assert_eq!(back["operations"][0]["fields"]["setup_cs"]["own"], 60_000);
}

#[test]
fn a_draft_is_made_again_when_the_cost_has_changed() {
    let app = open();
    let (_, new) = past_and_new(&app);
    let line = new["cost"]["operations"][0].clone();
    let d = call(&app, "draft", json!({ "part": new["id"] }))["draft"].clone();
    call(&app, "operation.change", json!({ "id": line["id"], "rev": line["rev"], "set": { "setup_cs": 60_000 } }));
    let keys: Vec<&Value> = d["lines"].as_array().unwrap().iter().map(|l| &l["key"]).collect();
    let again = call(&app, "draft.use", json!({ "part": new["id"], "stamp": d["stamp"], "keys": keys }));
    assert_eq!((&again["changed"], again["draft"]["stamp"] == d["stamp"]), (&json!(true), false));
    let keys: Vec<&Value> = again["draft"]["lines"].as_array().unwrap().iter().map(|l| &l["key"]).collect();
    assert!(call(&app, "draft.use", json!({ "part": new["id"], "stamp": again["draft"]["stamp"], "keys": keys }))["part"].is_object());
}

#[test]
fn the_model_picks_a_past_part_but_makes_up_no_numbers() {
    let app = open();
    let id = call(&app, "sample.load", json!({}))["part"].clone();
    let other = call(&app, "similar", json!({ "part": id }))["items"][0]["id"].clone();
    app.host.stand_in(move |_, _| Ok(json!({ "value": { "base": other, "why": "크기가 같아요", "pairs": [{ "past": 1, "now": 999 }], "cautions": ["777분 걸려요", "필렛을 조심하세요"] } })));
    let d = call(&app, "draft", json!({ "part": id, "ai": true }))["draft"].clone();
    assert_eq!((&d["by"], &d["base"]["number"], &d["why"], &d["cautions"]), (&json!("ai"), &json!("BR-0978"), &json!("크기가 같아요"), &json!(["필렛을 조심하세요"])));
    app.host.stand_in(|_, _| Ok(json!({ "value": { "base": 4242, "why": "", "pairs": [], "cautions": [] } })));
    let d = call(&app, "draft", json!({ "part": id, "ai": true }))["draft"].clone();
    assert_eq!((&d["by"], &d["base"]["number"]), (&json!("rules"), &json!("BR-0977")));
    app.host.stand_in(|_, _| Err("no".into()));
    assert_eq!(call(&app, "draft", json!({ "part": id, "ai": true }))["draft"]["by"], "rules");
}

#[test]
fn a_draft_needs_a_size_and_a_process() {
    let app = open();
    let p = made(&app, json!({}));
    assert_eq!(call(&app, "draft", json!({ "part": p["id"] })), json!({ "off": "size" }));
    let p = change(&app, &p, json!({ "x": 1, "y": 2, "z": 3 }));
    assert_eq!(call(&app, "draft", json!({ "part": p["id"] })), json!({ "off": "process" }));
    let mill = call(&app, "state", json!({}))["processes"][0]["id"].clone();
    call(&app, "part.process", json!({ "id": p["id"], "rev": p["rev"], "process": mill, "how": "keep" }));
    let d = call(&app, "draft", json!({ "part": p["id"] }))["draft"].clone();
    assert_eq!((&d["base"], &d["why"], &d["lines"][0]["source"]["kind"], &d["lines"][0]["to"]["setup_cs"]), (&Value::Null, &json!("지난 작업이 없어서 시간은 비워 뒀어요."), &json!("process"), &Value::Null));
}

#[test]
fn copies_the_cost_of_past_work() {
    let app = open();
    let (old, _) = past_and_new(&app);
    let p = made(&app, json!({ "x": 10, "y": 20, "z": 30, "quantities": [2, 10] }));
    let q = call(&app, "cost.copy", json!({ "part": p["id"], "from": old["id"] }))["part"].clone();
    assert_eq!((&q["material"], &q["process"], &q["quantities"], &q["yield_bp"]), (&old["material"], &old["process"], &json!([2, 10]), &json!(9500)));
    assert_eq!((&q["cost"]["operations"][0]["amounts"][1]["v"], &q["x"]), (&json!(344_000), &json!(10)));
    assert!(call(&app, "cost.undo", json!({ "part": p["id"] }))["part"]["cost"]["operations"].as_array().unwrap().is_empty());
    let new = call(&app, "part.from_history", json!({ "id": old["id"] }))["part"].clone();
    assert_eq!((&new["status"], &new["source"], &new["twin"]["number"], &new["cost"]["sums"]["total"]), (&json!("new"), &json!("history"), &json!("A-1"), &json!([218_000, 344_000, 932_000])));
    // Of another currency only the times come.
    let usd = change(&app, &p, json!({ "currency": "USD" }));
    let q = call(&app, "cost.copy", json!({ "part": usd["id"], "from": old["id"] }))["part"].clone();
    assert_eq!((&q["cost"]["operations"][0]["fields"]["setup_cs"]["calc"], &q["cost"]["operations"][0]["fields"]["setup_rate_e4"]["calc"]), (&json!(1_140_000), &Value::Null));
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest";

fn upload(app: &App, bytes: &[u8], pages: i64, to: Value) -> plugin_kit::rpc::Rpc {
    let up = app.call("upload.start", &json!({ "name": "a.pdf", "kind": "pdf", "size": bytes.len(), "part": to }))?["upload"].clone();
    for piece in bytes.chunks(7) {
        app.call("upload.data", &json!({ "upload": up, "data": STANDARD.encode(piece) }))?;
    }
    for n in 1..=pages.min(10) {
        let thumb = (n == 1).then(|| STANDARD.encode(PNG));
        app.call("upload.page", &json!({ "upload": up, "n": n, "w": 100, "h": 50, "image": STANDARD.encode(PNG), "thumb": thumb, "texts": [{ "s": "Ø12", "box": [0.1, 0.2, 0.3, 0.4] }] }))?;
    }
    app.call("upload.finish", &json!({ "upload": up, "pages": pages }))
}

fn folders(app: &App, of: &str) -> usize {
    std::fs::read_dir(app.env().data.join(of)).map_or(0, Iterator::count)
}

#[test]
fn keeps_an_uploaded_drawing_until_its_part_is_gone() {
    let app = open();
    let up = upload(&app, b"%PDF-1.7 drawing", 12, Value::Null).unwrap();
    let p = part(&app, &up["part"]);
    assert_eq!((&p["source"], p["files"][0]["page"].as_array().unwrap().len(), &p["files"][0]["to_read"], &p["files"][0]["pages"]), (&json!("drawing"), 10, &json!(10), &json!(12)));
    let png = files::page_png(&app, up["file"].as_i64().unwrap(), 1).unwrap();
    assert_eq!((png, call(&app, "file.open", json!({ "file": up["file"] }))["data"].clone()), (PNG.to_vec(), json!(STANDARD.encode(b"%PDF-1.7 drawing"))));
    let second = upload(&app, b"%PDF-1.7 drawing", 1, up["part"].clone()).unwrap();
    assert_eq!((&second["part"], &second["same"]["id"]), (&up["part"], &up["part"]));
    let left = call(&app, "file.delete", json!({ "id": up["file"] }))["part"].clone();
    assert_eq!((ids(&left["files"]), &left["files"][0]["is_main"], folders(&app, "files")), (vec![second["file"].as_i64().unwrap()], &json!(true), 1));
    assert_eq!(fails(&app, "part.delete", json!({ "id": up["part"] })), "error.not_archived");
    call(&app, "part.archive", json!({ "id": up["part"], "on": true }));
    call(&app, "part.delete", json!({ "id": up["part"] }));
    assert_eq!((folders(&app, "files"), folders(&app, "uploads")), (0, 0));
    assert_eq!(call(&app, "part", json!({ "id": up["part"] })), json!({ "gone": true }));
    assert_eq!(db::count(&app.db().unwrap(), "SELECT count(*) FROM pages", []).unwrap(), 0);
}

#[test]
fn refuses_files_that_are_not_what_they_say() {
    let app = open();
    let error = |v: plugin_kit::rpc::Rpc| v.unwrap_err().1;
    assert_eq!(error(upload(&app, b"not a drawing", 1, Value::Null)), "error.bad_file");
    let start = |kind: &str, size: i64| fails(&app, "upload.start", json!({ "name": "a", "kind": kind, "size": size }));
    assert_eq!((start("exe", 1), start("pdf", 0), start("pdf", 30 * 1024 * 1024 + 1)), ("error.bad_file".into(), "error.bad_file".into(), "error.too_big".into()));
    let up = call(&app, "upload.start", json!({ "name": "a", "kind": "pdf", "size": 5 }))["upload"].clone();
    assert_eq!(fails(&app, "upload.data", json!({ "upload": up, "data": STANDARD.encode(b"%PDF-1") })), "error.bad_file");
    assert_eq!(fails(&app, "upload.data", json!({ "upload": up, "data": STANDARD.encode(vec![0; 1024 * 1024 + 60]) })), "error.too_big");
    assert_eq!(fails(&app, "upload.page", json!({ "upload": up, "n": 11, "w": 1, "h": 1, "image": STANDARD.encode(PNG) })), "error.bad_file");
    call(&app, "upload.data", json!({ "upload": up, "data": STANDARD.encode(b"%PDF-") }));
    assert_eq!(fails(&app, "upload.finish", json!({ "upload": up, "pages": 1 })), "error.bad_file");
    let outside = app.env().data.join("other");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("about.json"), "{}").unwrap();
    for id in ["../other", "", "a/b", "."] {
        assert_eq!(fails(&app, "upload.cancel", json!({ "upload": id })), "error.bad_file");
    }
    assert!(outside.join("about.json").exists());
    assert_eq!(db::count(&app.db().unwrap(), "SELECT count(*) FROM parts", []).unwrap(), 0);
    files::clean_uploads(&app.env());
    assert_eq!(folders(&app, "uploads"), 0);
}

#[test]
fn a_price_changes_only_with_the_card_that_showed_it() {
    let app = open();
    let p = bracket(&app);
    let args = json!({ "action": "set_margin", "part": p["id"], "bp": 2500 });
    assert!(app.tool("drawing_quotes_edit_price", &args, None, false).unwrap_err().1.contains("approval"));
    let card = app.card("drawing_quotes_edit_price", &args, "ko").unwrap();
    assert_eq!(card["rows"][2], json!({ "label": "수량 10", "value": "단가 ₩34,400, 이익률 0.00% → 단가 ₩45,866, 이익률 25.00%" }));
    assert_eq!(part(&app, &p["id"])["rev"], p["rev"], "a card changes nothing");
    call(&app, "price.margin", json!({ "part": p["id"], "bp": 100 }));
    assert!(app.tool("drawing_quotes_edit_price", &args, Some(&card["stamp"]), false).is_err());
    let (_, done) = approved(&app, "edit_price", args);
    assert_eq!(done["price"]["unit_e4"][1], 45_866 * WON);
    let (_, done) = approved(&app, "edit_price", json!({ "action": "confirm", "part": p["id"], "rev": done["rev"] }));
    assert!(done["confirmed_at"].is_number());
    approved(&app, "edit_price", json!({ "action": "reopen", "part": p["id"] }));
}

#[test]
fn every_action_that_asks_has_its_card() {
    let app = open();
    let id = call(&app, "sample.load", json!({}))["part"].clone();
    let p = part(&app, &id);
    let s = call(&app, "state", json!({}));
    let past = call(&app, "history", json!({}))["items"][0]["id"].clone();
    let line = p["cost"]["lines"][0].clone();
    call(&app, "search.add", json!({ "name": "a", "criteria": null }));
    let archived = made(&app, json!({}))["id"].clone();
    call(&app, "part.archive", json!({ "id": archived, "on": true }));
    let extra = call(&app, "price.add", json!({ "part": id, "name": "x", "scope": "all", "mode": "margin", "bp": 1 }))["id"].clone();
    let p = part(&app, &id);
    for (name, args) in [
        ("edit_part", json!({ "action": "delete", "part": archived })), ("edit_file", json!({ "action": "read", "file": p["files"][0]["id"], "again": true })), ("edit_file", json!({ "action": "delete", "file": p["files"][0]["id"] })),
        ("edit_price", json!({ "action": "add_line", "part": id, "name": "a", "scope": "all", "mode": "margin", "bp": 1 })), ("edit_price", json!({ "action": "change_line", "id": line["id"], "rev": line["rev"], "set": { "bp": 100 } })),
        ("edit_price", json!({ "action": "delete_line", "id": extra })), ("edit_price", json!({ "action": "set_rates", "part": id, "how": "up", "bp": 1, "quantities": [1], "own_too": true })),
        ("edit_price", json!({ "action": "set_unit_price", "part": id, "quantity": 1, "e4": WON })), ("edit_price", json!({ "action": "clear_unit_price", "part": id, "quantity": 1 })), ("edit_price", json!({ "action": "set_decimals", "part": id, "digits": 2 })),
        ("use_draft", json!({ "action": "copy_cost_over", "part": id, "from": past })), ("edit_search", json!({ "action": "delete", "id": 1 })), ("edit_template", json!({ "action": "delete", "id": s["processes"][0]["id"] })),
        ("edit_stock_material", json!({ "action": "delete", "id": s["materials"][0]["id"] })), ("edit_settings", json!({ "action": "read_at_once" })), ("sample", json!({ "action": "clear" })),
    ] {
        let card = app.card(&format!("drawing_quotes_{name}"), &args, "ko").unwrap_or_else(|e| panic!("{args}: {e:?}"));
        let shown = card.to_string();
        assert!(!shown.contains("card."), "{shown}");
        assert!(!card["rows"].as_array().unwrap().is_empty());
    }
    assert!(app.tool("drawing_quotes_edit_settings", &json!({ "action": "change", "set": { "read_at_once": true } }), None, false).is_err());
    assert_eq!(tool(&app, "edit_settings", json!({ "action": "change", "set": { "kerf": 2 } }))["defaults"]["kerf"], 2);
}

#[test]
fn an_assistant_does_what_the_screen_does() {
    let app = open();
    let id = tool(&app, "edit_part", json!({ "action": "add" }))["id"].clone();
    let rev = tool(&app, "parts", json!({ "part": id }))["rev"].clone();
    let p = tool(&app, "edit_part", json!({ "action": "change", "part": id, "rev": rev, "set": { "number": "Z-1", "x": 10, "y": 10, "z": 10 } }));
    let stale = app.tool("drawing_quotes_edit_part", &json!({ "action": "change", "part": id, "rev": rev, "set": { "number": "Z-2" } }), None, false).unwrap_err().1;
    assert!(stale.contains("Z-1"), "{stale}");
    let line = tool(&app, "edit_operation", json!({ "action": "add", "part": id, "name": "가공", "place": "inside" }));
    let set = json!({ "setup_cs": 6000, "setup_rate_e4": 60_000 * WON, "run_cs": 0 });
    let v = tool(&app, "edit_operation", json!({ "action": "change", "id": line["id"], "rev": 1, "set": set }));
    assert_eq!(v["inside"], json!([1000, 1000, 1000]));
    let v = tool(&app, "edit_operation", json!({ "action": "delete", "id": line["id"] }));
    assert_eq!(tool(&app, "edit_operation", json!({ "action": "restore", "removed": v["removed"] }))["operations"].as_array().unwrap().len(), 1);
    assert_eq!(tool(&app, "edit_material_cost", json!({ "action": "add", "part": id, "method": "direct" }))["materials"].as_array().unwrap().len(), 1);
    assert_eq!(tool(&app, "parts", json!({ "q": "z-1" }))["total"], 1);
    assert!(app.tool("drawing_quotes_parts", &json!({ "part": 999 }), None, false).unwrap_err().1.contains("No part 999"));
    let stock = tool(&app, "stock_materials", json!({}))["materials"][0].clone();
    let v = tool(&app, "edit_stock_material", json!({ "action": "change", "id": stock["id"], "rev": 1, "price_e4": 5 * WON }));
    assert_eq!((&v["materials"][0]["price_e4"], &v["materials"][0]["density"]), (&json!(5 * WON), &json!(2.7)));
    let t = tool(&app, "templates", json!({}))["templates"][0].clone();
    assert_eq!(tool(&app, "edit_template", json!({ "action": "change", "id": t["id"], "rev": 1, "name": "밀링" }))["processes"][0]["operations"], t["operations"]);
    assert_eq!(p["number"], "Z-1");
    assert!(Server(app.clone()).call("drawing_quotes_edit_price", &json!({ "action": "set_margin", "part": id, "bp": 1 }))["isError"] == true);
}

#[test]
fn gives_other_plugins_confirmed_prices_only() {
    let app = open();
    call(&app, "sample.load", json!({}));
    let p = bracket(&app);
    let p = change(&app, &p, json!({ "customer": "한빛정밀", "quote_number": "Q-1" }));
    let p = call(&app, "price.decimals", json!({ "part": p["id"], "digits": 2 }))["part"].clone();
    assert_eq!(call(&app, tools::CONFIRMED, json!({}))["result"], json!({ "total": 0, "items": [] }));
    call(&app, "price.confirm", json!({ "part": p["id"], "rev": p["rev"] }));
    let found = call(&app, tools::CONFIRMED, json!({ "q": "브래킷 a-1", "customer": "한빛정밀" }))["result"].clone();
    assert_eq!(found["total"], 1);
    let item = &found["items"][0];
    assert_eq!(item["prices"], json!([{ "qty": 1, "unit_price": "218000", "total": 218_000 }, { "qty": 10, "unit_price": "34400", "total": 344_000 }, { "qty": 50, "unit_price": "18640", "total": 932_000 }]));
    let mut keys: Vec<&String> = item.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["confirmed", "currency", "customer", "id", "name", "number", "prices", "quote_number", "revision"]);
    assert_eq!(call(&app, tools::CONFIRMED, json!({ "q": "축" }))["result"]["total"], 0);
    assert!(app.call(tools::CONFIRMED, &json!({ "cost": true })).is_err() && app.call(tools::CONFIRMED, &json!({ "limit": 51 })).is_err());
    call(&app, "part.archive", json!({ "id": p["id"], "on": true }));
    assert_eq!(call(&app, tools::CONFIRMED, json!({}))["result"]["total"], 0);
}

#[test]
fn offers_what_other_plugins_hold() {
    let app = open();
    app.host.stand_in(|_, p| {
        Ok(json!({ "result": match p["id"].as_str().unwrap() {
            "customer_management" => json!({ "companies": [{ "id": 7, "name": "한빛정밀", "from": [] }, { "id": 8, "name": "" }] }),
            "hr_records" => json!({ "people": [{ "id": "1", "name": "나", "left": null }, { "id": "2", "name": "가", "left": "2000-01-01" }, { "id": "3", "name": "다", "left": "2999-01-01" }] }),
            _ => json!({ "items": [{ "id": 1, "name": "환봉", "detail": "60", "sku": "", "price": 84_000.5 }, { "id": 2, "name": "환봉", "detail": "", "sku": "", "price": null }, { "id": 3, "name": "판", "detail": "", "sku": "", "price": 1 }] }),
        } }))
    });
    assert_eq!(call(&app, "others.customers", json!({ "q": "한" })), json!({ "items": [{ "id": "7", "name": "한빛정밀" }] }));
    assert_eq!(call(&app, "others.people", json!({})), json!({ "items": ["나", "다"] }));
    assert_eq!(call(&app, "others.prices", json!({ "q": "환봉" })), json!({ "items": [{ "id": "1", "name": "환봉", "detail": "60", "price_e4": 840_005_000 }] }));
    for error in ["host.plugins.call timed out", "is not running", "does not provide"] {
        app.host.stand_in(move |_, _| Err(error.into()));
        for method in ["others.customers", "others.people", "others.prices"] {
            assert_eq!(call(&app, method, json!({ "q": "" })), json!({ "items": [] }));
        }
    }
}

#[test]
fn a_status_says_what_is_in_the_way() {
    let app = open();
    let why = |id: &Value| call(&app, "state", json!({}))["parts"].as_array().unwrap().iter().find(|p| p["id"] == *id).unwrap()["why"]["key"].clone();
    let p = made(&app, json!({ "material": "POM", "x": 1, "y": 1, "z": 1 }));
    assert_eq!(why(&p["id"]), "no_info");
    call(&app, "part.change", json!({ "id": p["id"], "rev": p["rev"], "set": { "status": "hold" } }));
    assert_eq!(why(&p["id"]), "hold");
    assert_eq!(call(&app, "summary", json!({}))["open"], 0);
    let c = app.db().unwrap();
    let id = p["id"].as_i64().unwrap();
    parts::set_status(&c, id, "no_quote").unwrap();
    let before: String = c.query_row("SELECT status_before FROM parts WHERE id = ?1", [id], |r| r.get(0)).unwrap();
    assert_eq!(before, "hold");
}

fn many(c: &Connection) {
    c.execute_batch(
        "WITH RECURSIVE n (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 10000)
         INSERT INTO parts (number, name, customer, material, family, process, process_id, x, y, z, dim_s, dim_m, dim_l, currency, confirmed_at, has_actual, status, created_at, changed_at)
         SELECT 'P-' || i, 'part ' || i, 'customer ' || (i % 300), '알루미늄 6061', '알루미늄', 'CNC 밀링', 1, 116000000 + i * 10, 90000000, 70000000, 70000000, 90000000, 116000000 + i * 10, 'KRW', CASE WHEN i % 2 THEN i END, i % 2, CASE WHEN i % 2 THEN 'done' ELSE 'active' END, i, i FROM n;
         INSERT INTO price_lines (part_id, pos, name, scope, mode, bp, fixed) SELECT id, 0, 'all', 'all', 'margin', 2500, 1 FROM parts;
         INSERT INTO operations (part_id, pos, name, base) SELECT id, 0, 'CNC 밀링', '{\"setup_cs\":600000,\"run_cs\":6000,\"setup_rate_e4\":600000000,\"run_rate_e4\":600000000}' FROM parts;",
    )
    .unwrap();
}

#[test]
fn stays_quick_with_ten_thousand_parts() {
    let app = open();
    call(&app, "state", json!({}));
    many(&app.db().unwrap());
    let last = call(&app, "state", json!({}))["parts"][0]["id"].clone();
    for (method, args) in [("state", json!({})), ("state", json!({ "limit": 1000 })), ("state", json!({ "q": "99", "status": "active" })), ("similar", json!({ "part": last })), ("part", json!({ "id": last })), ("summary", json!({})), ("history", json!({ "q": "p-1" })), ("draft", json!({ "part": last })), ("rev", json!({}))] {
        let at = Instant::now();
        call(&app, method, args);
        let took = at.elapsed();
        eprintln!("{method}: {took:?}");
        assert!(took < Duration::from_millis(if cfg!(debug_assertions) { 1500 } else { 300 }), "{method} took {took:?}");
    }
}

#[test]
fn the_sample_has_every_drawing() {
    for id in ["br-1042", "br-0977", "br-0978", "sb-0412", "br-1103", "sh-2210", "pn-3308"] {
        assert!(["original", "1.png", "small.png"].iter().all(|w| sample::file(id, w).is_some()), "{id}");
    }
}

fn open_reviews(p: &Value) -> Vec<Value> {
    p["reviews"].as_array().unwrap().iter().filter(|r| r["state"] == "open").cloned().collect()
}

#[test]
fn the_sample_has_three_reviews_to_answer() {
    let app = open();
    let id = call(&app, "sample.load", json!({}))["part"].clone();
    let p = part(&app, &id);
    let all = open_reviews(&p);
    let names: Vec<&str> = all.iter().map(|r| r["name"].as_str().unwrap()).collect();
    assert_eq!(names.len(), 3, "{names:?}");
    assert_eq!((&all[2]["missing"], call(&app, "state", json!({}))["parts"][0]["why"].clone()), (&json!("finish"), json!({ "key": "reviews", "n": 3 })));
    let past = call(&app, "review.past", json!({ "id": all[0]["id"] }))["items"].clone();
    assert_eq!((&past[0]["number"], &past[0]["answer"]["key"]), (&json!("BR-0977"), &json!("ok")));

    let answer = |r: &Value, key: &str| call(&app, "review.answer", json!({ "id": r["id"], "rev": r["rev"], "key": key }))["part"].clone();
    answer(&all[0], "ok");
    let keys: Vec<&str> = all[1]["answers"].as_array().unwrap().iter().map(|a| a["key"].as_str().unwrap()).collect();
    let line = keys.iter().find(|k| **k != "na").unwrap();
    let q = answer(&all[1], line);
    let added = q["cost"]["operations"].as_array().unwrap().iter().find(|o| o["from_review"] == true).unwrap().clone();
    assert_eq!((&added["place"], &added["source"]["kind"]), (&json!("outside"), &json!("review")));
    let back = tool(&app, "edit_review", json!({ "action": "cancel", "id": all[1]["id"] }));
    assert!(back["reviews"].as_array().unwrap().iter().any(|r| r["id"] == all[1]["id"] && r["state"] == "open"));
    assert_eq!(part(&app, &id)["cost"]["operations"].as_array().unwrap().len(), 1);

    let rev = back["reviews"].as_array().unwrap().iter().find(|r| r["id"] == all[1]["id"]).unwrap()["rev"].clone();
    let q = answer(&json!({ "id": all[1]["id"], "rev": rev }), line);
    let added = q["cost"]["operations"].as_array().unwrap().iter().find(|o| o["from_review"] == true).unwrap().clone();
    call(&app, "operation.change", json!({ "id": added["id"], "rev": added["rev"], "set": { "min_e4": WON } }));
    call(&app, "review.cancel", json!({ "id": all[1]["id"] }));
    assert_eq!(part(&app, &id)["cost"]["operations"].as_array().unwrap().len(), 2, "a line the person changed stays");
}

#[test]
fn a_part_without_a_drawing_asks_for_what_it_lacks() {
    let app = open();
    let p = call(&app, "part.add", json!({}))["part"].clone();
    let missing = |p: &Value| open_reviews(p).iter().map(|r| r["missing"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(missing(&p).len(), 2);
    let p = change(&app, &p, json!({ "material": "POM", "x": 1, "y": 1, "z": 1 }));
    assert_eq!(missing(&p), Vec::<String>::new());
    let p = change(&app, &p, json!({ "x": 300 }));
    assert_eq!(open_reviews(&p).len(), 1);
}

#[test]
fn an_assistant_reads_drawings_and_brings_old_records() {
    let app = open();
    let dir = env!("CARGO_MANIFEST_DIR");
    app.handle("activate", &json!({ "host": { "data_dir": app.env().data, "db_path": app.env().db, "lang": "ko", "dir": dir, "config": {} } })).unwrap();
    app.host.stand_in(|_, _| Err("not here".into()));
    let up = upload(&app, b"%PDF-1.7 drawing", 1, Value::Null).unwrap();
    approved(&app, "edit_file", json!({ "action": "read", "file": up["file"], "again": false }));
    let until = Instant::now() + Duration::from_secs(10);
    let state = loop {
        let state = part(&app, &up["part"])["files"][0]["state"].clone();
        if state != "reading" || Instant::now() > until {
            break state;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(state, "read");
    assert_eq!(tool(&app, "files", json!({ "part": up["part"], "file": up["file"], "page": 1 }))["texts"], json!(["Ø12"]));
    tool(&app, "edit_file", json!({ "action": "stop", "file": up["file"] }));
    let found = tool(&app, "edit_finding", json!({ "action": "add", "part": up["part"], "group": "features", "kind": "thread", "value": { "grade": "M6", "through": false, "count": 1 } }));
    let count = |v: &Value| v["found"].as_i64().unwrap();
    let less = tool(&app, "edit_finding", json!({ "action": "delete", "ids": [found["id"]] }));
    assert_eq!(count(&less), count(&found) - 1);
    assert_eq!(count(&tool(&app, "edit_finding", json!({ "action": "restore", "ids": [found["id"]] }))), count(&found));

    let table = "품번\t가로\t세로\t높이\t공정\t준비\t가공\nB-1\t116\t90\t70\tCNC 밀링\t190\t14\nB-2\t1\t2\t3\tCNC 밀링\tx\t1";
    let seen = tool(&app, "import", json!({ "text": table }));
    let columns: Value = seen["columns"].as_array().unwrap().iter().map(|c| json!({ "field": c["field"], "unit": c["unit"] })).collect();
    assert_eq!((&seen["add"], &seen["bad"]), (&json!(1), &json!(1)), "{seen}");
    let (card, added) = approved(&app, "edit_import", json!({ "action": "add", "text": table, "columns": columns, "order": null }));
    assert_eq!((&card["rows"][0]["value"], &added["added"]), (&json!("1"), &json!(1)));
    let row = call(&app, "history", json!({}))["items"][0].clone();
    assert_eq!((&row["number"], &row["actual_setup_cs"], &row["setup_cs"], &row["searchable"]), (&json!("B-1"), &json!(1_140_000), &Value::Null, &json!(true)));
    assert!(call(&app, "state", json!({ "q": "B-1" }))["parts"].as_array().unwrap().is_empty());

    // An old record is what the next draft is made from.
    let mill = call(&app, "state", json!({}))["processes"][0]["id"].clone();
    let p = made(&app, json!({ "x": 116, "y": 90, "z": 70 }));
    call(&app, "part.process", json!({ "id": p["id"], "rev": p["rev"], "process": mill, "how": "replace" }));
    let d = call(&app, "draft", json!({ "part": p["id"] }))["draft"].clone();
    assert_eq!((&d["base"]["number"], &d["lines"][0]["to"]["run_cs"], &d["lines"][0]["action"]), (&json!("B-1"), &json!(84_000), &json!("change")));

    let undo = json!({ "action": "undo", "batch": added["batch"] });
    assert!(app.tool("drawing_quotes_edit_import", &undo, None, false).unwrap_err().1.contains("approval"));
    let (card, gone) = approved(&app, "edit_import", undo);
    assert_eq!((&card["rows"][0]["value"], &gone["n"]), (&json!("1"), &json!(1)));
    assert_eq!(call(&app, "history", json!({}))["total"], 0);
    approved(&app, "edit_settings", json!({ "action": "read_at_once" }));
    assert_eq!((call(&app, "state", json!({}))["defaults"]["read_at_once"].clone(), call(&app, "state", json!({}))["defaults"]["asked"].clone()), (json!(true), json!(true)));

    let rule = tool(&app, "rules", json!({}))["rules"][0].clone();
    let v = tool(&app, "edit_rule", json!({ "action": "change", "id": rule["id"], "rev": rule["rev"], "name": "공차" }));
    assert_eq!((&v["rules"][0]["name"], &v["rules"][0]["cases"]), (&json!("공차"), &rule["cases"]));
    assert_eq!(tool(&app, "edit_rule", json!({ "action": "off", "id": rule["id"] }))["rules"][0]["on"], false);
    approved(&app, "edit_rule", json!({ "action": "delete", "id": rule["id"] }));
    approved(&app, "edit_file", json!({ "action": "delete", "file": up["file"] }));
}

#[test]
fn takes_only_what_the_app_put_into_drops() {
    let app = open();
    let data = app.env().data;
    let dir = data.join("drops/abc");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.pdf"), "%PDF-1").unwrap();
    std::fs::write(data.join("private.txt"), "x").unwrap();
    let take = |path: &std::path::Path| app.call("upload.take", &json!({ "path": path }));
    assert!(take(&data.join("private.txt")).is_err() && take(&data.join("drops/../private.txt")).is_err() && take(&dir).is_err());
    let got = take(&dir.join("a.pdf")).unwrap();
    assert_eq!((&got["name"], &got["data"]), (&json!("a.pdf"), &json!("JVBERi0x")));
    assert!(take(&dir.join("a.pdf")).is_err());
}

/// Without a card: the error, which names the action that has one.
#[track_caller]
fn stopped(app: &App, name: &str, args: &Value, over: &str) {
    let e = app.tool(&format!("drawing_quotes_{name}"), args, None, false).expect_err(name).1;
    assert!(e.contains(&format!("`{over}`")), "{e}");
}

fn over(args: &Value, action: &str) -> Value {
    let mut args = args.clone();
    args["action"] = json!(action);
    args
}

fn card_text(card: &Value) -> String {
    card["rows"].as_array().unwrap().iter().map(|r| format!("{}={}", r["label"].as_str().unwrap(), r["value"].as_str().unwrap())).collect::<Vec<_>>().join("; ")
}

/// The first template with one operation and this margin.
fn mill_with(app: &App, bp: i64) -> Value {
    let t = call(app, "state", json!({}))["processes"][0].clone();
    let prices = json!([{ "name": "전체", "scope": "all", "mode": "margin", "bp": bp }]);
    call(app, "process.save", json!({ "id": t["id"], "rev": t["rev"], "name": t["name"], "yield_bp": 9500, "operations": t["operations"], "prices": prices }));
    t["id"].clone()
}

fn margins(app: &App, id: &Value) -> Value {
    part(app, id)["cost"]["lines"][0]["rates"].as_array().unwrap().iter().map(|r| r["bp"].clone()).collect()
}

#[test]
fn a_process_changes_a_margin_only_with_a_card() {
    let app = open();
    let mill = mill_with(&app, 0);
    let p = made(&app, json!({ "number": "A-1" }));
    let empty = json!({ "action": "set_process", "part": p["id"], "rev": p["rev"], "process": mill, "how": "replace" });
    tool(&app, "edit_part", empty);
    let p = call(&app, "price.margin", json!({ "part": p["id"], "bp": 2500 }))["part"].clone();
    let args = json!({ "action": "set_process", "part": p["id"], "rev": p["rev"], "process": mill, "how": "replace" });
    stopped(&app, "edit_part", &args, "set_process_over");
    assert_eq!((margins(&app, &p["id"]), &part(&app, &p["id"])["rev"]), (json!([2500, 2500, 2500]), &p["rev"]));
    tool(&app, "edit_part", json!({ "action": "set_process", "part": p["id"], "rev": p["rev"], "process": mill, "how": "keep" }));
    let args = json!({ "action": "set_process_over", "part": p["id"], "rev": part(&app, &p["id"])["rev"], "process": mill, "how": "replace" });
    let (card, _) = approved(&app, "edit_part", args);
    assert!(card_text(&card).contains("가격 줄=전체: 이익률 25.00% → 전체: 이익률 0.00%"), "{card}");
    assert_eq!(margins(&app, &p["id"]), json!([0, 0, 0]));
}

#[test]
fn a_process_does_not_cover_what_the_person_wrote_in_the_cost() {
    let app = open();
    let mill = mill_with(&app, 0);
    let p = bracket(&app);
    let args = json!({ "action": "set_process", "part": p["id"], "rev": p["rev"], "process": mill, "how": "replace" });
    stopped(&app, "edit_part", &args, "set_process_over");
    let (card, _) = approved(&app, "edit_part", over(&args, "set_process_over"));
    let text = card_text(&card);
    assert!(text.contains("직접 적은 값이 바뀌는 줄=가공") && text.contains("수량 10=단가 ₩34,400, 이익률 0.00% → 단가 ₩0"), "{text}");
}

#[test]
fn a_change_of_the_part_takes_no_written_price_along() {
    let app = open();
    let p = bracket(&app);
    let p = call(&app, "price.unit", json!({ "part": p["id"], "quantity": 10, "e4": 50_000 * WON }))["part"].clone();
    let set = |set: Value| json!({ "action": "change", "part": p["id"], "rev": p["rev"], "set": set });
    stopped(&app, "edit_part", &set(json!({ "quantities": [1, 50] })), "change_over");
    stopped(&app, "edit_part", &set(json!({ "currency": "USD" })), "change_over");
    assert_eq!(part(&app, &p["id"])["cost"]["price"]["unit_own"], json!([false, true, false]));
    let more = tool(&app, "edit_part", set(json!({ "quantities": [1, 10, 50, 100], "name": "판" })));
    let args = json!({ "action": "change_over", "part": p["id"], "rev": more["rev"], "set": { "quantities": [1, 50, 200] } });
    let (card, _) = approved(&app, "edit_part", args);
    let text = card_text(&card);
    assert!(text.contains("수량 10=단가 ₩50,000, 이익률 31.20% → 빠져요") && text.contains("수량 200=— → 단가"), "{text}");
    // Without anything written, quantities and currency are only fields.
    let q = made(&app, json!({ "number": "B" }));
    tool(&app, "edit_part", json!({ "action": "change", "part": q["id"], "rev": q["rev"], "set": { "quantities": [3], "currency": "USD" } }));
}

#[test]
fn a_template_gets_a_margin_only_with_a_card() {
    let app = open();
    let prices = |bp: i64| json!([{ "name": "전체", "scope": "all", "mode": "margin", "bp": bp }]);
    let add = json!({ "action": "add", "name": "연마", "yield_bp": 10_000, "operations": [], "prices": prices(4000) });
    stopped(&app, "edit_template", &add, "add_with_prices");
    let (card, made) = approved(&app, "edit_template", over(&add, "add_with_prices"));
    assert!(card_text(&card).contains("가격 줄=— → 전체: 이익률 40.00%"), "{card}");
    let id = made["id"].clone();
    let change = |rev: i64, more: Value| {
        let mut args = json!({ "action": "change", "id": id, "rev": rev });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        args
    };
    stopped(&app, "edit_template", &change(1, json!({ "prices": prices(1000) })), "change_with_prices");
    stopped(&app, "edit_template", &change(1, json!({ "prices": [] })), "change_with_prices");
    tool(&app, "edit_template", change(1, json!({ "name": "연삭" })));
    let (card, _) = approved(&app, "edit_template", over(&change(2, json!({ "prices": prices(1000) })), "change_with_prices"));
    assert!(card_text(&card).contains("이익률 40.00% → 전체: 이익률 10.00%"), "{card}");
    tool(&app, "edit_template", json!({ "action": "add", "name": "세척", "yield_bp": 10_000, "operations": [], "prices": prices(0) }));
}

#[test]
fn an_answer_changes_a_margin_only_with_a_card() {
    let app = open();
    let mill = mill_with(&app, 4000);
    let cases = json!([{ "all": [{ "see": "dim_l", "op": "ge", "value": 100, "value2": null, "unit": "mm", "count": null }] }]);
    let answers = json!([{ "key": "mill", "kind": "process", "text": "밀링", "process": mill }]);
    call(&app, "rule.save", json!({ "name": "큰 것", "about": "", "cases": cases, "answers": answers, "assignee": "", "on": true }));
    let p = made(&app, json!({ "material": "POM", "x": 200, "y": 1, "z": 1 }));
    let r = open_reviews(&p)[0].clone();
    let args = json!({ "action": "resolve", "id": r["id"], "rev": r["rev"], "key": "mill" });
    stopped(&app, "edit_review", &args, "resolve_over");
    assert_eq!(margins(&app, &p["id"]), json!([0, 0, 0]));
    approved(&app, "edit_review", over(&args, "resolve_over"));
    assert_eq!(margins(&app, &p["id"]), json!([4000, 4000, 4000]));
}

#[test]
fn undo_leaves_what_the_person_decided_since() {
    let app = open();
    let (old, new) = past_and_new(&app);
    let id = &new["id"];
    call(&app, "cost.copy", json!({ "part": id, "from": old["id"] }));
    call(&app, "price.margin", json!({ "part": id, "bp": 2500 }));
    tool(&app, "use_draft", json!({ "action": "undo", "part": id }));
    assert_eq!(margins(&app, id), json!([2500, 2500, 2500]), "copying did not change the margin, so undoing it does not");
    call(&app, "cost.copy", json!({ "part": id, "from": old["id"] }));
    let line = part(&app, id)["cost"]["operations"][0].clone();
    call(&app, "operation.change", json!({ "id": line["id"], "rev": line["rev"], "set": { "run_cs": 6000 } }));
    let args = json!({ "action": "undo", "part": id });
    stopped(&app, "use_draft", &args, "undo_over");
    approved(&app, "use_draft", over(&args, "undo_over"));

    // A process changes the prices, and undoing it changes them back.
    let mill = mill_with(&app, 0);
    call(&app, "part.process", json!({ "id": id, "rev": part(&app, id)["rev"], "process": mill, "how": "replace" }));
    stopped(&app, "use_draft", &args, "undo_over");
    approved(&app, "use_draft", over(&args, "undo_over"));
    assert_eq!(margins(&app, id), json!([2500, 2500, 2500]));
}

#[test]
fn amounts_keep_their_currency_until_another_is_chosen() {
    let app = open();
    let t = call(&app, "state", json!({}))["processes"][0].clone();
    let op = |name: &str, rate: i64| json!({ "name": name, "place": "inside", "setup_rate_e4": rate * WON, "run_rate_e4": rate * WON });
    let save = |rev: i64, operations: Value, more: Value| {
        let mut args = json!({ "id": t["id"], "rev": rev, "name": t["name"], "yield_bp": 9500, "operations": operations, "prices": [] });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        call(&app, "process.save", args)["processes"][0].clone()
    };
    assert_eq!(save(1, json!([op("a", 60_000), op("b", 60_000)]), json!({}))["currency"], "KRW");
    call(&app, "defaults.save", json!({ "currency": "USD" }));
    assert_eq!(save(2, json!([op("a", 65), op("b", 60_000)]), json!({}))["currency"], "KRW");
    assert_eq!(save(3, json!([op("a", 65)]), json!({ "currency": "KRW" }))["currency"], "KRW");
    let usd = save(4, json!([op("a", 65)]), json!({ "currency": "USD" }));
    assert_eq!((&usd["currency"], &usd["operations"][0]["run_rate_e4"]), (&json!("USD"), &Value::Null));
    assert_eq!(save(5, json!([op("a", 65)]), json!({}))["operations"][0]["run_rate_e4"], 65 * WON);

    let m = call(&app, "state", json!({}))["materials"][0].clone();
    let save = |rev: i64, price: i64, currency: Value| call(&app, "stock.save", json!({ "id": m["id"], "rev": rev, "name": m["name"], "family": "", "price_e4": price * WON, "per": "kg", "currency": currency }))["materials"][0].clone();
    assert_eq!(save(1, 7, json!("KRW"))["currency"], "KRW");
    assert_eq!(save(2, 8, Value::Null)["currency"], "KRW");
    let usd = save(3, 8, json!("USD"));
    assert_eq!((&usd["currency"], &usd["price_e4"]), (&json!("USD"), &Value::Null));
    assert_eq!(save(4, 9, Value::Null)["price_e4"], 9 * WON);
    assert_eq!(fails(&app, "stock.save", json!({ "id": m["id"], "rev": 5, "name": "x", "currency": "XXX" })), "error.failed");
}

#[test]
fn the_list_goes_on_after_two_hundred() {
    let app = open();
    call(&app, "state", json!({}));
    many(&app.db().unwrap());
    let ask = |args: Value| call(&app, "state", args);
    let first = ask(json!({}));
    assert_eq!((first["parts"].as_array().unwrap().len(), &first["more"]), (200, &json!(true)));
    let longer = ask(json!({ "limit": 400 }));
    assert_eq!(longer["parts"].as_array().unwrap().len(), 400);
    let next = ask(json!({ "offset": 200 }));
    assert_eq!(next["parts"][0], longer["parts"][200]);
    assert_eq!(ask(json!({ "offset": 9900 }))["more"], false);
    assert_eq!(ask(json!({ "limit": 5000 }))["parts"].as_array().unwrap().len(), 1000);
}

#[test]
fn a_line_the_person_touched_stays_after_undo_and_restore() {
    let app = open();
    let (old, _) = past_and_new(&app);
    let c = app.db().unwrap();
    let p = made(&app, json!({}));
    let id = p["id"].as_i64().unwrap();
    let line = |review: i64| {
        let op = crate::lines::add_from_review(&c, id, "검사", false, review).unwrap();
        call(&app, "operation.change", json!({ "id": op, "rev": 1, "set": { "setup_cs": 60_000 } }));
        op
    };
    let has = |op: i64| ids(&part(&app, &p["id"])["cost"]["operations"]).contains(&op);
    let first = line(501);
    call(&app, "cost.copy", json!({ "part": id, "from": old["id"] }));
    call(&app, "cost.undo", json!({ "part": id }));
    crate::lines::drop_untouched(&c, 501).unwrap();
    assert!(has(first));
    let gone = call(&app, "operation.delete", json!({ "id": first }));
    call(&app, "operation.restore", json!({ "removed": gone["removed"] }));
    crate::lines::drop_untouched(&c, 501).unwrap();
    assert_eq!(part(&app, &p["id"])["cost"]["operations"].as_array().unwrap().len(), 1);
    // Actual times are something written too.
    let timed = crate::lines::add_from_review(&c, id, "검사", false, 502).unwrap();
    let rev = part(&app, &p["id"])["rev"].clone();
    call(&app, "actuals.save", json!({ "part": id, "rev": rev, "lines": [{ "id": timed, "setup_cs": 1, "run_cs": 1 }] }));
    crate::lines::drop_untouched(&c, 502).unwrap();
    assert!(has(timed));
}

#[test]
fn actual_times_go_and_come_with_their_line() {
    let app = open();
    let (old, _) = past_and_new(&app);
    let mill = mill_with(&app, 0);
    let p = bracket(&app);
    let id = &p["id"];
    let c = app.db().unwrap();
    let has = || db::count(&c, "SELECT has_actual FROM parts WHERE id = ?1", [id.as_i64()]).unwrap() == 1;
    let op = p["cost"]["operations"][0]["id"].clone();
    call(&app, "actuals.save", json!({ "part": id, "rev": p["rev"], "lines": [{ "id": op, "setup_cs": 1, "run_cs": 1 }] }));
    let gone = call(&app, "operation.delete", json!({ "id": op }));
    assert!(!has());
    call(&app, "operation.restore", json!({ "removed": gone["removed"] }));
    assert!(has());
    call(&app, "cost.copy", json!({ "part": id, "from": old["id"] }));
    assert!(!has());
    call(&app, "cost.undo", json!({ "part": id }));
    assert!(has());
    call(&app, "part.process", json!({ "id": id, "rev": part(&app, id)["rev"], "process": mill, "how": "replace" }));
    assert!(!has());
}

#[test]
fn a_value_that_was_written_can_be_emptied() {
    let app = open();
    let p = made(&app, json!({}));
    let id = call(&app, "operation.add", json!({ "part": p["id"], "name": "도금", "place": "outside" }))["id"].clone();
    let set = |rev: i64, set: Value| call(&app, "operation.change", json!({ "id": id, "rev": rev, "set": set }))["part"]["cost"]["operations"][0].clone();
    set(1, json!({ "min_e4": WON, "area_rate_e4": 5 * WON }));
    assert_eq!(set(2, json!({ "area_rate_e4": 7 * WON }))["amounts"][0]["missing"], "area");
    // First what was put over it goes, and the value under it is back.
    let l = set(3, json!({ "area_rate_e4": null }));
    assert_eq!(l["fields"]["area_rate_e4"], json!({ "calc": 5 * WON, "own": null, "at": null }));
    let l = set(4, json!({ "area_rate_e4": null }));
    assert_eq!((&l["fields"]["area_rate_e4"], &l["amounts"][0]["v"]), (&json!({ "calc": null, "own": null, "at": null }), &json!(1)));
}

#[test]
fn taking_a_change_back_gives_the_calculated_value() {
    let app = open();
    let p = bracket(&app);
    let stock = call(&app, "stock.save", json!({ "name": "시험 알루미늄", "density": 2.7, "price_e4": 9000 * WON, "per": "kg" }))["id"].clone();
    let line = call(&app, "material_line.add", json!({ "part": p["id"], "method": "block", "material_id": stock }));
    let set = |rev: i64, v: Value| call(&app, "material_line.change", json!({ "id": line["id"], "rev": rev, "set": { "allowance": v } }))["part"]["cost"]["materials"][0].clone();
    let before = line["part"]["cost"]["materials"][0].clone();
    assert_ne!(set(1, json!(8))["amounts"], before["amounts"]);
    let back = set(2, Value::Null);
    assert_eq!((&back["fields"]["allowance"], &back["amounts"]), (&before["fields"]["allowance"], &before["amounts"]));
}
