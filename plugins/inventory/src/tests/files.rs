use super::*;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;

fn made(app: &App, answer: &Value) -> Vec<u8> {
    std::fs::read(app.env().data.join(answer["file"].as_str().unwrap())).unwrap()
}

fn read_back(app: &App, target: &str, answer: &Value) -> Value {
    call(app, "import.read", json!({ "target": target, "name": answer["name"], "b64": STANDARD.encode(made(app, answer)) }))
}

/// The rows of a table as cells by field, the way the screen sends them.
fn cells(table: &Value) -> Vec<Value> {
    let map = table["map"].as_object().unwrap();
    table["rows"].as_array().unwrap().iter().map(|r| map.iter().map(|(f, n)| (f.clone(), r[n.as_u64().unwrap() as usize].clone())).collect()).collect()
}

#[test]
fn takes_back_the_sheet_it_made() {
    let app = App::test("ko");
    call(&app, "item.save", json!({ "name": "=1+1", "sku": "007", "barcode": "2096069400453", "buy": 1200.5, "safety": 0.5, "initial": 3 }));
    call(&app, "sample.load", json!({}));
    let out = call(&app, "export", json!({ "what": "items" }));
    assert!(out["name"].as_str().unwrap().starts_with("재고_품목_20") && out["name"].as_str().unwrap().ends_with(".xlsx"));
    let table = read_back(&app, "update", &out);
    let first = cells(&table)[0].clone();
    assert_eq!([&first["name"], &first["sku"], &first["barcode"], &first["buy"], &first["safety"]], [&json!("=1+1"), &json!("007"), &json!("2096069400453"), &json!("1200.5"), &json!("0.5")]);
    let rows = cells(&table);
    assert_eq!(call(&app, "import.check", json!({ "target": "update", "rows": rows }))["bad"], 0);
    let before = call(&app, "state", json!({}))["items"].clone();
    assert_eq!(call(&app, "import.apply", json!({ "target": "update", "rows": rows })), json!({ "n": 13 }));
    assert_eq!(call(&app, "state", json!({}))["items"], before);
    for what in ["low", "summary", "history", "drafts", "partners"] {
        let table = read_back(&app, "items", &call(&app, "export", json!({ "what": what, "daily": true })));
        assert!(!table["rows"].as_array().unwrap().is_empty(), "{what}");
    }
    let one = call(&app, "state", json!({}))["items"][1]["id"].clone();
    for what in ["low", "summary"] {
        let rows = read_back(&app, "items", &call(&app, "export", json!({ "what": what, "ids": [one] })))["rows"].as_array().unwrap().len();
        assert_eq!(rows, if what == "low" { 1 } else { 2 }, "{what}");
    }
}

#[test]
fn reads_what_people_paste() {
    let app = App::test("ko");
    let read = |target: &str, text: &str| call(&app, "import.read", json!({ "target": target, "text": text }));
    let t = read("items", "이름\tSKU\t가격\n컵\t001\t1,200\n솔\t002\t3");
    assert_eq!((&t["table"], &t["cols"], &t["map"], &t["rows"][0]), (&json!(true), &json!(["이름", "SKU", "가격"]), &json!({ "name": 0, "sku": 1 }), &json!(["컵", "001", "1,200"])));
    let [name, code] = ["field.name", "field.barcode"].map(|k| app.env().texts.t("fr", k, &[]).to_uppercase());
    assert_eq!(read("items", &format!("{name};{code}\nCup;1\nMug;2"))["map"], json!({ "name": 0, "barcode": 1 }));
    assert_eq!(read("qty", "001\t5\n002\t6")["cols"], json!(["A", "B"]));
    assert_eq!(read("items", "종이컵 1,000개\n주방 세제"), json!({ "table": false, "cols": ["이름"], "rows": [["종이컵 1,000개"], ["주방 세제"]], "map": { "name": 0 } }));
    let file = |name: &str, data: &[u8]| app.call("import.read", &json!({ "target": "items", "name": name, "b64": STANDARD.encode(data) }));
    assert_eq!(file("a.pdf", b"%PDF-1.4").unwrap_err().1, "error.file_kind");
    assert_eq!(file("a.csv", "이름\n".as_bytes()).unwrap_err().1, "error.empty_file");
    assert_eq!(file("a.csv", ("n\n".to_string() + &"x\n".repeat(5001)).as_bytes()).unwrap_err().1, "error.too_many_rows");
    assert_eq!(file("a.csv", &vec![b'a'; 5 * 1024 * 1024 + 1]).unwrap_err().1, "error.file_big");
    assert_eq!(file("a.csv", &encoding_rs::EUC_KR.encode("이름,바코드\n컵,0012\n").0).unwrap()["rows"], json!([["컵", "0012"]]));
}

#[test]
fn points_at_wrong_rows() {
    let app = App::test("ko");
    call(&app, "item.save", json!({ "name": "컵", "sku": "A", "barcode": "1" }));
    call(&app, "item.save", json!({ "name": "컵", "sku": "B", "barcode": "1", "dup_ok": true }));
    let check = |target: &str, kind: &str, rows: Value| {
        let all = call(&app, "import.check", json!({ "target": target, "kind": kind, "rows": rows }));
        all["rows"].as_array().unwrap().iter().map(|r| r["errors"].clone()).collect::<Vec<_>>()
    };
    let rows = json!([{ "name": "a", "sku": "a" }, { "name": "", "sku": "x" }, { "name": "b", "sku": "X", "buy": "900원" }, { "name": "c", "barcode": "2.09607E+12" }, { "name": "d", "buy": "1,200" }]);
    assert_eq!(check("items", "", rows.clone()), [json!({ "sku": "bad.sku_taken" }), json!({ "name": "bad.name_empty" }), json!({ "sku": "bad.sku_twice", "buy": "bad.price" }), json!({ "barcode": "bad.barcode_broken" }), json!({})]);
    assert_eq!(wrong(&app, "import.apply", json!({ "target": "items", "rows": rows })), "error.bad_rows");
    assert_eq!(check("update", "", json!([{ "sku": "" }, { "sku": "z" }, { "sku": "a", "sell": "-1" }])), [json!({ "sku": "bad.key_empty" }), json!({ "sku": "bad.no_item" }), json!({ "sell": "bad.price" })]);
    let rows = json!([{ "barcode": "1", "qty": "1" }, { "barcode": "9", "qty": "1" }, { "sku": "new", "qty": "0" }, { "qty": "1" }]);
    assert_eq!(check("qty", "in", rows.clone()), [json!({ "barcode": "bad.many_items" }), json!({ "barcode": "bad.no_item" }), json!({ "qty": "bad.qty" }), json!({ "sku": "bad.key_empty" })]);
    assert_eq!(check("qty", "adjust", rows)[2], json!({}));
    assert_eq!(check("safety", "", json!([{ "sku": "A", "safety": "1" }, { "sku": "a", "safety": "2" }, { "sku": "B", "safety": "" }])), [json!({}), json!({ "sku": "bad.sku_twice" }), json!({})]);
}

#[test]
fn brings_quantities_into_the_form() {
    let app = App::test("ko");
    let id = call(&app, "item.save", json!({ "name": "컵", "sku": "A", "safety": 4 }))["id"].clone();
    let rows = json!([{ "sku": "a", "qty": "2" }, { "sku": "A", "qty": "3" }, { "sku": "N1", "qty": "1" }]);
    let apply = |more: Value| call(&app, "import.apply", with(json!({ "target": "qty", "rows": rows }), more));
    assert_eq!(apply(json!({ "kind": "in" }))["lines"], json!([{ "item": id, "qty": 5 }]));
    assert_eq!(apply(json!({ "kind": "adjust" }))["lines"], json!([{ "item": id, "qty": 3 }]));
    assert_eq!(apply(json!({ "kind": "in", "make_new": true }))["n"], 2);
    let s = call(&app, "state", json!({}));
    assert_eq!((&s["items"][1]["name"], &s["items"][0]["stock"], &s["counts"]["txs"]), (&json!("N1"), &json!(0), &json!(0)));
    assert_eq!(call(&app, "import.apply", json!({ "target": "safety", "rows": [{ "sku": "A", "safety": "" }, { "sku": "N1", "safety": "2" }] }))["n"], 1);
    assert_eq!(call(&app, "state", json!({}))["items"][0]["safety"], 4);
}

#[test]
fn gives_templates_it_can_read() {
    for lang in crate::LANGS {
        let app = App::test(lang);
        for (target, n) in [("items", 9), ("update", 8), ("qty", 4), ("safety", 4)] {
            let out = call(&app, "import.template", json!({ "target": target }));
            let rows = crate::sheet::read_file("a.xlsx", &made(&app, &out), lang).unwrap();
            let text = format!("{}\n{}", rows[0].join("\t"), vec!["1"; rows[0].len()].join("\t"));
            let map = call(&app, "import.read", json!({ "target": target, "text": text }))["map"].clone();
            assert_eq!(map.as_object().unwrap().len(), n, "{lang} {target}: {map}");
        }
    }
}

#[test]
fn makes_a_pdf_of_pictures() {
    let app = App::test("ko");
    let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0, 0xff, 0xc0, 0, 17, 8, 0, 200, 0, 100, 3, 1, 0x11, 0, 2, 0x11, 0, 3, 0x11, 0];
    jpeg.extend([0xff, 0xd9]);
    let page = STANDARD.encode(&jpeg);
    let id = record(&app, "in", item(&app, "컵", json!(0)), json!(1));
    let out = call(&app, "export.pdf", json!({ "id": id, "pages": [page, page] }));
    let pdf = made(&app, &out);
    let text = String::from_utf8_lossy(&pdf);
    assert!(out["name"].as_str().unwrap().ends_with(".pdf") && text.starts_with("%PDF-1.4") && text.contains("/Count 2") && text.contains("/Width 100 /Height 200"));
    let table: usize = text.lines().rev().nth(1).unwrap().parse().unwrap();
    assert!(pdf[table..].starts_with(b"xref"));
    assert_eq!(wrong(&app, "export.pdf", json!({ "id": id, "pages": ["AAAA"] })), "error.failed");
}

#[test]
fn keeps_files_that_are_used() {
    let app = App::test("ko");
    let add = |name: &str| call(&app, "files.add", json!({ "name": name, "mime": "text/plain", "b64": "aGk=" }))["id"].clone();
    let (used, loose) = (add("a/b.txt"), add("c.txt"));
    let id = item(&app, "컵", json!(0));
    let tx = call(&app, "tx.save", with(sheet("in", id, json!(1)), json!({ "files": [used] })))["id"].clone();
    assert_eq!(call(&app, "tx.get", json!({ "id": tx }))["files"][0]["name"], "a_b.txt");
    let out = call(&app, "file.save", json!({ "id": used }));
    assert_eq!(made(&app, &out), b"hi");
    assert_eq!(at(&app, clock::now(), crate::files::sweep), 0);
    assert_eq!(at(&app, clock::now() + 2 * DAY, crate::files::sweep), 1);
    assert!(!app.env().data.join(out["file"].as_str().unwrap()).exists());
    assert_eq!(call(&app, "file.data", json!({ "id": used }))["b64"], "aGk=");
    assert_eq!(wrong(&app, "file.data", json!({ "id": loose })), "error.gone");
    assert_eq!(wrong(&app, "files.add", json!({ "name": "x", "b64": "A".repeat(14 * 1024 * 1024) })), "bad.file_size");
}

#[test]
fn takes_only_files_that_were_dropped() {
    let app = App::test("ko");
    let data = app.env().data;
    let drop = |name: &str, text: &str| {
        std::fs::create_dir_all(data.join("drops/1")).unwrap();
        std::fs::write(data.join("drops/1").join(name), text).unwrap();
        data.join("drops/1").join(name)
    };
    let path = drop("목록.csv", "이름,SKU\n컵,1\n");
    assert_eq!(call(&app, "import.read", json!({ "target": "items", "path": path }))["rows"], json!([["컵", "1"]]));
    assert!(!path.exists());
    drop("a.txt", "hi");
    assert_eq!(call(&app, "files.add", json!({ "path": "drops/1/a.txt", "mime": "text/plain" }))["name"], "a.txt");
    drop("b.txt", "hi");
    for path in ["test.sqlite", "drops/../test.sqlite", "/etc/hosts", "drops/1/none"] {
        assert_eq!(wrong(&app, "files.add", json!({ "path": path })), "error.file_read", "{path}");
    }
    assert!(app.env().db.exists());
}

#[test]
fn takes_in_the_largest_sheet() {
    let app = App::test("ko");
    let rows: Vec<Value> = (0..5000).map(|n| json!({ "name": format!("품목 {n}"), "sku": format!("S{n}"), "initial": "3" })).collect();
    let start = std::time::Instant::now();
    assert_eq!(call(&app, "import.apply", json!({ "target": "items", "rows": rows })), json!({ "n": 5000 }));
    let update: Vec<Value> = (0..5000).map(|n| json!({ "sku": format!("s{n}"), "safety": "3" })).collect();
    assert_eq!(call(&app, "import.apply", json!({ "target": "update", "rows": update })), json!({ "n": 5000 }));
    eprintln!("5000 rows twice: {:?}", start.elapsed());
    assert_eq!(call(&app, "state", json!({}))["counts"]["low"], 5000);
}
