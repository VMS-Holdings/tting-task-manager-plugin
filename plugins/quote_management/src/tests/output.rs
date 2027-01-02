use crate::app::This;
use crate::smtp::{Server, Trouble};
use crate::{docs, files, mail, mime, paper, pays, people, sheet, store};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use plugin_kit::rpc::Rpc;
use plugin_kit::{App, db, now_ms};
use plugin_kit::serde_json::{Value, json};
use std::sync::Arc;

fn app(lang: &str) -> Arc<App> {
    App::test(This, env!("CARGO_MANIFEST_DIR"), lang)
}

fn settings(app: &App, lang: &str) -> Value {
    let mut s = store::state(app, &Value::Null).unwrap()["settings"].take();
    s["company"]["lang"] = json!(lang);
    s["currency"]["code"] = json!("KRW");
    s
}

/// An invoice of 5,940,000 with 2,940,000 left, as `docs.get` gives it.
fn sold() -> Value {
    let line = |name: &str, qty: &str, price: &str, amount: i64| json!({ "part": false, "item": null, "name": name, "detail": "", "qty": qty, "unit": "개", "price": price, "discount_kind": "percent", "discount": "0", "tax": 1, "tax_name": "부가세", "tax_rate": "10", "amount": amount });
    json!({ "id": 18, "kind": "invoice", "number": "INV-0008", "customer": 3, "who": { "name": "모아건축", "tax_no": "", "bill_to": "솔길 8", "ship_to": "솔길 8, 2층" }, "date": "2026-12-22", "due": "2027-01-21", "terms": "30", "ref": "", "order_no": "", "staff_name": "",
        "tax_mode": "exclusive", "discount_place": "line", "discount_when": "before", "discount_kind": "percent", "discount": "0", "adjust_name": "", "lines": [line("책상", "8", "450000", 3_600_000), line("의자", "8", "180000", 1_440_000), line("설치", "1", "360000", 360_000)],
        "notes": "", "terms_text": "", "fields": {}, "files": [], "links": [], "paid": 3_000_000, "left": 2_940_000,
        "totals": { "subtotal": 5_400_000, "discount": 0, "taxes": [{ "name": "부가세", "rate": "10", "tax": 540_000 }], "tax": 540_000, "shipping": 0, "adjust": 0, "rounding": 0, "total": 5_940_000, "qty": "17" } })
}

/// Keeps what a test printed where a person can look at it.
fn look(app: &App, name: &str, path: &str) {
    if let Some(to) = std::env::var_os("LOOK_AT") {
        std::fs::copy(app.env().data.join(path), std::path::Path::new(&to).join(format!("{name}.pdf"))).unwrap();
    }
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut out = vec![];
    let mut e = Vec::new();
    for y in 0..h { e.push(0u8); for x in 0..w { e.extend([200, (x * 255 / w) as u8, (y * 255 / h) as u8]); } }
    let crc = |d: &[u8]| { let mut c = !0u32; for b in d { c ^= u32::from(*b); for _ in 0..8 { c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }; } } !c };
    let mut chunk = |kind: &[u8], d: &[u8]| { out.extend((d.len() as u32).to_be_bytes()); let all = [kind, d].concat(); out.extend(&all); out.extend(crc(&all).to_be_bytes()); };
    let head = [&w.to_be_bytes()[..], &h.to_be_bytes()[..], &[8, 2, 0, 0, 0]].concat();
    let mut z = vec![0x78, 1];
    for (n, part) in e.chunks(60000).enumerate() {
        z.push(u8::from((n + 1) * 60000 >= e.len()));
        z.extend((part.len() as u16).to_le_bytes()); z.extend((!(part.len() as u16)).to_le_bytes()); z.extend(part);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for v in &e { a = (a + u32::from(*v)) % 65521; b = (b + a) % 65521; }
    z.extend(((b << 16) | a).to_be_bytes());
    chunk(b"IHDR", &head); chunk(b"IDAT", &z); chunk(b"IEND", &[]);
    [&[0x89, b'P', b'N', b'G', 13, 10, 26, 10][..], &out].concat()
}

/// A red square of 8 by 8.
const JPEG: &str = "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDABsSFBcUERsXFhceHBsgKEIrKCUlKFE6PTBCYFVlZF9VXVtqeJmBanGQc1tdhbWGkJ6jq62rZ4C8ybqmx5moq6T/2wBDARweHigjKE4rK06kbl1upKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkpKT/wAARCAAIAAgDASIAAhEBAxEB/8QAFQABAQAAAAAAAAAAAAAAAAAAAAT/xAAUEAEAAAAAAAAAAAAAAAAAAAAA/8QAFQEBAQAAAAAAAAAAAAAAAAAABAX/xAAUEQEAAAAAAAAAAAAAAAAAAAAA/9oADAMBAAIRAxEAPwCEAdYf/9k=";

fn upload(app: &App, name: &str, bytes: &[u8]) -> Value {
    bytes.chunks(400_000).fold(Value::Null, |id, part| files::put(app, &json!({ "upload": id, "name": name, "data": BASE64.encode(part) })).unwrap()["upload"].clone())
}

fn error(r: Rpc) -> String {
    r.map(|v| v.to_string()).unwrap_err().1
}

/// A company that counts in won, with a customer and an invoice of 1,100 for it.
fn company() -> (Arc<App>, i64, i64) {
    let app = app("ko");
    store::state(&app, &Value::Null).unwrap();
    store::settings_save(&app, &json!({ "patch": { "company": { "name": "한들가구", "lang": "ko" } } })).unwrap();
    let customer = people::customer_save(&app, &json!({ "customer": { "kind": "company", "display": "모아건축", "email": "moa@example.com", "bill_to": "솔길 8" }, "once": "c" })).unwrap()["id"].as_i64().unwrap();
    let invoice = invoice(&app, customer, "INV-0001", "1000");
    (app, customer, invoice)
}

fn invoice(app: &App, customer: i64, number: &str, price: &str) -> i64 {
    let tax = store::state(app, &Value::Null).unwrap()["taxes"].as_array().unwrap().iter().find(|t| t["rate"] == "10").map_or(Value::Null, |t| t["id"].clone());
    let doc = json!({ "id": null, "kind": "invoice", "number": number, "customer": customer, "date": "2026-12-01", "terms": "own", "due": "2027-01-21", "tax_mode": "exclusive",
        "lines": [{ "part": false, "name": "의자", "detail": "", "qty": "1", "unit": "개", "price": price, "discount_kind": "percent", "discount": "0", "tax": tax }] });
    let saved = docs::save(app, &json!({ "doc": doc, "rev": 0, "once": number })).unwrap();
    assert_eq!(saved["ok"], true, "{saved}");
    saved["id"].as_i64().unwrap()
}

#[test]
fn a_delivery_note_shares_the_tax_out_exactly() {
    let app = app("ko");
    let mut doc = sold();
    for (l, amount) in [(0, 100), (1, 100), (2, 101)] {
        doc["lines"][l]["amount"] = json!(amount);
    }
    doc["totals"] = json!({ "subtotal": 301, "discount": 31, "taxes": [{ "name": "부가세", "rate": "10", "tax": 27 }], "tax": 27, "shipping": 0, "adjust": 0, "rounding": 0, "total": 297, "qty": "17" });
    doc["discount_place"] = json!("doc");
    let mut set = settings(&app, "ko");
    let p = paper::note_of_goods(&paper::Words::new(&app, &set), &set, &doc, false, None);
    let column = |key: &str| p["rows"].as_array().unwrap().iter().map(|r| r["cells"][key].as_str().unwrap().parse::<i64>().unwrap()).collect::<Vec<_>>();
    assert_eq!((column("supply").iter().sum::<i64>(), column("tax").iter().sum::<i64>()), (270, 27));
    let sum = |p: &Value, label: &str| p["sums"].as_array().unwrap().iter().find(|s| s["label"] == label).map(|s| s["value"].clone());
    assert_eq!((sum(&p, "공급가액"), sum(&p, "세액"), sum(&p, "합계")), (Some(json!("270")), Some(json!("27")), Some(json!("297원"))));

    doc["tax_mode"] = json!("inclusive");
    let p = paper::note_of_goods(&paper::Words::new(&app, &set), &set, &doc, false, None);
    assert_eq!((sum(&p, "공급가액"), sum(&p, "세액")), (Some(json!("243")), Some(json!("27"))));

    let off = |set: &mut Value, key: &str| for c in set["columns_delivery"].as_array_mut().unwrap().iter_mut().filter(|c| c["key"] == key) { c["on"] = json!(false); c["name"] = json!("개수"); };
    for key in ["price", "supply", "tax", "sign", "title", "qty"] {
        off(&mut set, key);
    }
    let p = paper::note_of_goods(&paper::Words::new(&app, &set), &set, &doc, false, Some(5));
    assert_eq!(p["columns"], json!([{ "key": "n", "label": "#", "num": false }, { "key": "item", "label": "품목", "num": false }, { "key": "qty", "label": "개수", "num": true }]), "the quantity cannot be switched off");
    assert_eq!((&p["title"], &p["sign_label"], p["sums"].as_array().unwrap().len()), (&json!(""), &Value::Null, 1));

    let packing = paper::note_of_goods(&paper::Words::new(&app, &set), &set, &doc, true, None).to_string();
    assert!(!packing.contains("297") && !packing.contains("원") && packing.contains("총수량"), "{packing}");
}

#[test]
fn an_invoice_says_what_is_left_and_not_what_was_written_off() {
    let app = app("en");
    let mut doc = sold();
    doc["left"] = json!(0);
    doc["lost"] = json!({ "date": "2026-12-30", "reason": "gone", "amount": 2_940_000 });
    let set = settings(&app, "en");
    let p = paper::own(&paper::Words::new(&app, &set), &set, &doc);
    assert_eq!(p["big"]["value"], "₩2,940,000");
    assert_eq!(p["facts"][0]["value"], "Dec 22, 2026");
    assert!(!p.to_string().contains("gone"));
}

#[test]
fn prints_files_the_app_can_hand_over() {
    let (app, customer, invoice) = company();
    let second = self::invoice(&app, customer, "INV-0002/가", "2000");
    let made = paper::pdf(&app, &json!({ "what": "docs", "ids": [invoice, second], "as": "own" })).unwrap();
    let names: Vec<String> = made["files"].as_array().unwrap().iter().map(|f| f.as_str().unwrap().rsplit('/').next().unwrap().to_string()).collect();
    assert_eq!(names, ["청구서 INV-0001.pdf", "청구서 INV-0002-가.pdf"]);
    let one = paper::pdf(&app, &json!({ "what": "docs", "ids": [invoice, second], "as": "delivery", "merged": true })).unwrap();
    assert!(one["files"].as_array().unwrap().len() == 1 && one["files"][0].as_str().unwrap().starts_with("out/"));
    assert!(std::fs::read(app.env().data.join(one["files"][0].as_str().unwrap())).unwrap().starts_with(b"%PDF"));
    assert_eq!(error(paper::pdf(&app, &json!({ "what": "docs", "ids": vec![1; 201] }))), "error.pdf_many");
    let size = |app: &App| { let f = paper::pdf(app, &json!({ "what": "docs", "ids": [invoice] })).unwrap()["files"][0].as_str().unwrap().to_string(); std::fs::metadata(app.env().data.join(f)).unwrap().len() };
    let before = size(&app);
    assert!(before < 100_000, "only the characters that are used are in the file");
    files::image_set(&app, &json!({ "which": "logo", "upload": upload(&app, "logo.png", &png(200, 100)) })).unwrap();
    assert!(size(&app) > before, "the logo is in it");
    let history = store::comment_list(&app, &json!({ "owner": "doc", "id": invoice })).unwrap().to_string();
    assert!(history.contains("\"what\":\"pdf\""));
}

#[test]
fn takes_files_in_pieces_and_keeps_the_limits() {
    let (app, _, invoice) = company();
    let first = files::put(&app, &json!({ "name": "../../a<b>.txt", "data": BASE64.encode("one "), "last": false })).unwrap();
    let whole = files::put(&app, &json!({ "upload": first["upload"], "name": "x", "data": BASE64.encode("two"), "last": true })).unwrap();
    assert_eq!(whole["size"], 7);
    let file = files::attach(&app, &json!({ "owner": "doc", "id": invoice, "upload": first["upload"] })).unwrap()["file"].take();
    assert_eq!((&file["name"], &file["size"]), (&json!("a_b_.txt"), &json!(7)));
    assert_eq!(files::read(&app, file["id"].as_i64().unwrap()).unwrap().1, b"one two");
    for _ in 0..2 {
        files::attach(&app, &json!({ "owner": "doc", "id": invoice, "upload": upload(&app, "b.txt", b"b") })).unwrap();
    }
    assert_eq!(error(files::attach(&app, &json!({ "owner": "doc", "id": invoice, "upload": upload(&app, "c.txt", b"c") }))), "error.file_many");
    let saved = files::save(&app, &json!({ "id": file["id"] })).unwrap();
    assert!(saved["files"][0].as_str().unwrap().ends_with("/a_b_.txt"));
    files::remove(&app, &json!({ "id": file["id"] })).unwrap();
    assert!(files::read(&app, file["id"].as_i64().unwrap()).is_err());
    for bad in ["../files", "", "a/b", "none"] {
        assert_eq!(error(files::text(&app, &json!({ "upload": bad }))), "error.file_gone", "{bad}");
    }

    let large = upload(&app, "large.bin", &[1; 400_000]);
    for _ in 0..13 {
        files::put(&app, &json!({ "upload": large, "name": "", "data": BASE64.encode([1; 400_000]) })).unwrap();
    }
    assert_eq!(error(files::attach(&app, &json!({ "owner": "payment", "id": 0, "upload": large }))), "error.file_five");
    files::attach(&app, &json!({ "owner": "doc", "id": 0, "upload": large })).unwrap();
}

#[test]
fn takes_only_what_was_dropped() {
    let (app, ..) = company();
    let data = app.env().data;
    std::fs::create_dir_all(data.join("drops/1")).unwrap();
    std::fs::write(data.join("drops/1/메일.txt"), "의자 2개").unwrap();
    let path = data.join("drops/1/메일.txt");
    for bad in [data.join("test.sqlite"), data.join("drops/../test.sqlite"), "/etc/hosts".into(), data.join("drops")] {
        assert_eq!(error(files::take(&app, &json!({ "path": bad, "name": "x" }))), "error.file_gone");
    }
    let took = files::take(&app, &json!({ "path": path, "name": "메일.txt" })).unwrap();
    assert_eq!(files::text(&app, &json!({ "upload": took["upload"] })).unwrap()["text"], "의자 2개");
    assert!(!path.exists());
}

#[test]
fn clears_what_nobody_came_back_for() {
    let (app, _, invoice) = company();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(25 * 60 * 60);
    let up = upload(&app, "a.txt", b"a");
    let folder = app.env().data.join("uploads").join(up.as_str().unwrap());
    let mine = files::attach(&app, &json!({ "owner": "doc", "id": invoice, "upload": upload(&app, "b.txt", b"b") })).unwrap()["file"]["id"].as_i64().unwrap();
    let nobody = files::attach(&app, &json!({ "owner": "doc", "id": 0, "upload": upload(&app, "c.txt", b"c") })).unwrap()["file"]["id"].as_i64().unwrap();
    files::sweep(&app).unwrap();
    assert!(folder.exists() && files::read(&app, nobody).is_ok());
    let paths: Vec<String> = db::all(&app.db().unwrap(), "SELECT path FROM files", [], |r| r.get(0)).unwrap();
    for path in paths.iter().map(|p| app.env().data.join(p)).chain([folder.clone()]) {
        std::fs::File::open(path).unwrap().set_modified(old).unwrap();
    }
    app.db().unwrap().execute("UPDATE files SET at = 0", []).unwrap();
    files::sweep(&app).unwrap();
    assert!(!folder.exists() && files::read(&app, nobody).is_err() && files::read(&app, mine).is_ok());
}

#[test]
fn takes_real_pictures_only() {
    let (app, ..) = company();
    let set = |bytes: &[u8]| files::image_set(&app, &json!({ "which": "logo", "upload": upload(&app, "logo.png", bytes) }));
    assert_eq!(error(set(b"GIF89a")), "error.picture");
    assert_eq!(error(set(b"\x89PNG broken")), "error.picture");
    assert_eq!(error(set(&png(700, 700))), "error.picture_large");
    set(&png(30, 20)).unwrap();
    assert!(files::image_get(&app, &json!({ "which": "logo" })).unwrap()["src"].as_str().unwrap().starts_with("data:image/png;base64,iVBOR"));
    assert_eq!(store::state(&app, &Value::Null).unwrap()["settings"]["company"]["logo"], true);
    files::image_set(&app, &json!({ "which": "logo", "upload": null })).unwrap();
    assert_eq!(files::image_get(&app, &json!({ "which": "logo" })).unwrap()["src"], Value::Null);
}

#[test]
fn reads_texts_of_other_programs() {
    let korean = "안녕하세요. 사무용 의자 8개 견적 부탁드립니다.";
    let japanese = "お世話になっております。椅子を8脚お願いします。";
    assert_eq!(files::decode(&encoding_rs::EUC_KR.encode(korean).0), korean);
    assert_eq!(files::decode(&encoding_rs::SHIFT_JIS.encode(japanese).0), japanese);
    let chinese = "您好，请报价办公椅八把，本月底前交货。";
    assert_eq!(files::decode(&encoding_rs::GBK.encode(chinese).0), chinese);
    assert_eq!(files::decode(b"Caf\xe9 cr\xe8me, 12 pi\xe8ces pour le bureau du premier"), "Café crème, 12 pièces pour le bureau du premier");

    let part = |kind: &str, how: &str, body: &str| format!("--=_1\r\nContent-Type: {kind}\r\nContent-Transfer-Encoding: {how}\r\n\r\n{body}\r\n");
    let eml = format!("From: =?UTF-8?B?7J207I+E?= <a@example.com>\r\nSubject: =?EUC-KR?B?{}?=\r\n =?EUC-KR?B?{}?=\r\nContent-Type: multipart/alternative; boundary=\"=_1\"\r\n\r\n{}{}--=_1--\r\n",
        BASE64.encode(encoding_rs::EUC_KR.encode("견적 ").0), BASE64.encode(encoding_rs::EUC_KR.encode("요청").0),
        part("text/html; charset=utf-8", "base64", &BASE64.encode("<p>다른 글</p>")), part("text/plain; charset=utf-8", "quoted-printable", "=EC=9D=98=EC=9E=90 8=\r\n=EA=B0=9C a=3Db"));
    let text = mime::read(eml.as_bytes());
    assert!(text.contains("Subject: 견적 요청") && text.ends_with("\n\n의자 8개 a=b"), "{text}");
    let page = "Content-Type: text/html; charset=utf-8\r\n\r\n<style>p{}</style><p>의자&nbsp;8개</p><table><tr><td>책상</td><td>2</td></tr></table>";
    assert_eq!(mime::read(page.as_bytes()).trim(), "의자 8개\n\n책상\t\t2");
}

fn read_out(app: &App, made: &Value) -> Vec<Vec<String>> {
    crate::table::read(&app.env().data.join(made["files"][0].as_str().unwrap())).unwrap().rows.into_iter().map(|r| r.into_iter().map(|g| g.text).collect()).collect()
}

#[test]
fn exports_what_it_can_read_back() {
    let (app, customer, _) = company();
    let doc = json!({ "id": null, "kind": "quote", "number": "EST-0009", "customer": customer, "date": "2026-12-31", "due": "2027-01-31", "ref": "=1+1", "tax_mode": "exclusive", "discount_place": "line", "notes": "-말",
        "lines": [{ "part": true, "name": "가구" }, { "name": "책상", "detail": "+흰색", "qty": "2.5", "unit": "개", "price": "1234.5", "discount_kind": "percent", "discount": "5", "tax": 1 }, { "name": "반품", "qty": "-1", "price": "100", "tax": null }] });
    assert_eq!(docs::save(&app, &json!({ "doc": doc, "rev": 0, "once": "q" })).unwrap()["ok"], true);
    for format in ["csv", "xlsx"] {
        let made = sheet::export(&app, &json!({ "what": "quote", "scope": "all", "format": format })).unwrap();
        let bytes = std::fs::read(app.env().data.join(made["files"][0].as_str().unwrap())).unwrap();
        if format == "csv" {
            let text = String::from_utf8(bytes).unwrap();
            assert!(text.starts_with('\u{feff}') && text.contains(",'=1+1,") && text.contains(",'+흰색,") && text.contains(",-1,"), "{text}");
        }
        let rows = read_out(&app, &made);
        assert_eq!(rows.len(), 4, "{rows:?}");
        let up = upload(&app, &format!("견적.{format}"), &std::fs::read(app.env().data.join(made["files"][0].as_str().unwrap())).unwrap());
        let opened = sheet::import_open(&app, &json!({ "upload": up, "what": "quote" })).unwrap();
        assert_eq!(opened["count"], 3);
        let twice = sheet::import_check(&app, &json!({ "token": opened["token"], "map": opened["map"] })).unwrap();
        assert_eq!((&twice["ready"], &twice["skipped"][0]["key"]), (&json!(0), &json!("bad.number_used")), "{twice}");
        let id: i64 = db::one(&app.db().unwrap(), "SELECT id FROM docs WHERE kind = 'quote'", [], |r| r.get(0)).unwrap().unwrap();
        let total = |app: &App| docs::list(app, &json!({ "kind": "quote" })).unwrap()["rows"][0]["total"].clone();
        let before = total(&app);
        docs::delete(&app, &json!({ "ids": [id] })).unwrap();
        app.db().unwrap().execute("DELETE FROM used_numbers", []).unwrap();
        let ran = sheet::import_run(&app, &json!({ "token": opened["token"], "map": opened["map"] })).unwrap();
        assert_eq!(ran["added"], 1);
        let back = docs::list(&app, &json!({ "kind": "quote" })).unwrap()["rows"][0].clone();
        assert_eq!((&back["number"], &back["ref"], &back["due"], total(&app)), (&json!("EST-0009"), &json!("=1+1"), &json!("2027-01-31"), before));
        let full = docs::get(&app, &json!({ "id": back["id"] })).unwrap();
        assert_eq!((&full["lines"][0]["part"], &full["lines"][1]["price"], &full["lines"][2]["qty"], &full["notes"]), (&json!(true), &json!("1234.5"), &json!("-1"), &json!("-말")));
    }
    assert_eq!(error(sheet::export(&app, &json!({ "what": "delivery", "scope": "all" }))), "error.sheet_none");
}

#[test]
fn imports_a_list_of_another_program_and_takes_it_back() {
    let (app, ..) = company();
    let list = "Report of 2026\n\nInvoice Number;Invoice Date;Due Date;Customer Name;Item Name;Quantity;Item Price;Item Tax;Mystery\nA-1;25/12/2026;20/01/2027;New Co;Chair;2;1.200,50;10%;x\nA-1;25/12/2026;;New Co;Table;1;300;;\nA-2;31/02/2026;;New Co;Bad day;1;300;;\nA-3;26/12/2026;;;Nobody;1;300;;\nA-4;26/12/2026;;New Co;Odd tax;1;300;77%;\n";
    let opened = sheet::import_open(&app, &json!({ "upload": upload(&app, "list.csv", list.as_bytes()), "what": "invoice" })).unwrap();
    assert_eq!((&opened["map"], &opened["left"]), (&json!({ "0": "number", "1": "date", "2": "due", "3": "customer", "4": "item", "5": "qty", "6": "price", "7": "tax" }), &json!([8])));
    let a = json!({ "token": opened["token"], "map": opened["map"] });
    let checked = sheet::import_check(&app, &a).unwrap();
    assert_eq!((&checked["ready"], &checked["unused"], &checked["sample"][0]["item"]), (&json!(1), &json!(["Mystery"]), &json!("Chair")));
    let why: Vec<(i64, &str)> = checked["skipped"].as_array().unwrap().iter().map(|s| (s["line"].as_i64().unwrap(), s["key"].as_str().unwrap())).collect();
    assert_eq!(why, [(6, "error.import_date"), (7, "error.import_customer"), (8, "error.import_tax")]);
    let counts = |app: &App| { let s = store::state(app, &Value::Null).unwrap()["counts"].clone(); (s["invoice"].as_i64().unwrap(), s["customer"].as_i64().unwrap()) };
    assert_eq!(counts(&app), (1, 1), "a check leaves nothing");
    let ran = sheet::import_run(&app, &a).unwrap();
    assert_eq!((&ran["added"], &ran["skipped"], counts(&app)), (&json!(1), &json!(3), (2, 2)));
    store::undo(&app, &json!({ "token": ran["undo"] })).unwrap();
    assert_eq!(counts(&app), (1, 1));

    let mapped = json!({ "token": opened["token"], "map": { "0": "number", "3": "customer", "8": "item", "6": "price" } });
    sheet::import_run(&app, &mapped).unwrap();
    let again = sheet::import_open(&app, &json!({ "upload": upload(&app, "list.csv", list.as_bytes()), "what": "invoice" })).unwrap();
    assert_eq!(again["map"]["8"], "item", "what the person chose is remembered");
    assert_eq!(error(sheet::import_check(&app, &json!({ "token": opened["token"], "map": {} }))), "error.import_map");
}

#[test]
fn imported_payments_go_to_their_invoices_and_back() {
    let (app, _, invoice) = company();
    docs::status(&app, &json!({ "ids": [invoice], "to": "sent" })).unwrap();
    let list = "입금일,입금자명,거래처,입금액,청구서번호\n2026-12-30,모아,모아건축,\"1,000\",INV-0001\n2026-12-30,모아,모아건축,500,INV-9999\n";
    let opened = sheet::import_open(&app, &json!({ "upload": upload(&app, "입금.csv", &encoding_rs::EUC_KR.encode(list).0), "what": "payment" })).unwrap();
    let ran = sheet::import_run(&app, &json!({ "token": opened["token"], "map": opened["map"] })).unwrap();
    assert_eq!((&ran["added"], &ran["skipped"]), (&json!(1), &json!(1)));
    let left = |app: &App| docs::get(app, &json!({ "id": invoice })).unwrap()["left"].as_i64().unwrap();
    assert_eq!(left(&app), 100);
    assert_eq!(pays::list(&app, &json!({})).unwrap()["total"], 1);
    store::undo(&app, &json!({ "token": ran["undo"] })).unwrap();
    assert_eq!((left(&app), pays::list(&app, &json!({})).unwrap()["total"].clone()), (1100, json!(0)));
}

/// What importing a file would do, and what it says about the rows it skips.
fn import(app: &App, what: &str, name: &str, bytes: &[u8]) -> (Value, Vec<(i64, String)>, Value) {
    let opened = sheet::import_open(app, &json!({ "upload": upload(app, name, bytes), "what": what })).unwrap();
    let a = json!({ "token": opened["token"], "map": opened["map"] });
    let skipped = sheet::import_check(app, &a).unwrap()["skipped"].as_array().unwrap().iter().map(|s| (s["line"].as_i64().unwrap(), s["key"].as_str().unwrap().to_string())).collect();
    (sheet::import_run(app, &a).unwrap(), skipped, a)
}

fn docs_of(app: &App, kind: &str) -> Vec<Value> {
    let mut rows = docs::list(app, &json!({ "kind": kind, "sort": "number" })).unwrap()["rows"].as_array().unwrap().clone();
    rows.sort_by_key(|r| r["number"].as_str().unwrap().to_string());
    rows
}

#[test]
fn numbers_of_a_workbook_are_taken_as_they_are() {
    use rust_xlsxwriter::{Format, Workbook};
    for lang in ["es", "ko"] {
        let app = app(lang);
        store::state(&app, &Value::Null).unwrap();
        store::list_save(&app, &json!({ "what": "tax", "name": "T", "rate": "10" })).unwrap();
        let mut book = Workbook::new();
        let page = book.add_worksheet();
        let percent = Format::new().set_num_format("0%");
        for (n, head) in ["number", "customer", "item", "quantity", "price", "discount", "tax"].iter().enumerate() {
            page.write_string(2, n as u16, *head).unwrap();
        }
        for (n, (number, qty, price)) in [("A-1", 0.125, 1000.0), ("A-2", 12.375, 1000.0), ("A-3", 1.0, 150_000.0)].into_iter().enumerate() {
            let row = 3 + n as u32;
            page.write_string(row, 0, number).unwrap();
            page.write_string(row, 1, "New Co").unwrap();
            page.write_string(row, 2, "Paper").unwrap();
            page.write_number(row, 3, qty).unwrap();
            page.write_number(row, 4, price).unwrap();
            page.write_number_with_format(row, 5, 0.05, &percent).unwrap();
            page.write_number_with_format(row, 6, 0.1, &percent).unwrap();
        }
        page.write_string(6, 1, "New Co").unwrap();
        page.write_string(6, 2, "No price").unwrap();
        page.write_string(6, 4, "?").unwrap();
        page.write_string(6, 0, "A-4").unwrap();
        let (_, skipped, _) = import(&app, "quote", "list.xlsx", &book.save_to_buffer().unwrap());
        assert_eq!(skipped, [(7, "error.import_number".into())], "{lang}: lines are counted as the sheet shows them");
        let full: Vec<Value> = docs_of(&app, "quote").iter().map(|d| docs::get(&app, &json!({ "id": d["id"] })).unwrap()["lines"][0].clone()).collect();
        let read: Vec<_> = full.iter().map(|l| (l["qty"].as_str().unwrap(), l["price"].as_str().unwrap(), l["discount_kind"].as_str().unwrap(), l["discount"].as_str().unwrap(), l["tax_rate"].as_str().unwrap())).collect();
        assert_eq!(read, [("0.125", "1000", "percent", "5", "10"), ("12.375", "1000", "percent", "5", "10"), ("1", "150000", "percent", "5", "10")], "{lang}");
    }
}

#[test]
fn a_number_that_can_be_read_two_ways_is_not_guessed() {
    let app = app("es");
    let list = |rows: &str| format!("name,price\n{rows}");
    let prices = |app: &App| { let mut all: Vec<(String, String)> = people::item_list(app, &json!({})).unwrap()["rows"].as_array().unwrap().iter().map(|i| (i["name"].as_str().unwrap().into(), i["price"].as_str().unwrap().into())).collect(); all.sort(); all };
    let (_, skipped, _) = import(&app, "item", "a.csv", list("A,2.125\nB,\"0,125\"\nC,1.5E+05\nD,3만5천\nE,\"1.234,5\"\n").as_bytes());
    assert_eq!(skipped, [(4, "error.import_number".into()), (5, "error.import_number".into())]);
    assert_eq!(prices(&app), [("A".into(), "2125".into()), ("B".into(), "0.125".into()), ("E".into(), "1234.5".into())], "the other rows of the column tell which sign it is");
    let (_, skipped, _) = import(&app, "item", "b.csv", list("F,2.125\nG,7\n").as_bytes());
    assert_eq!(skipped, [(2, "error.import_number".into())]);

    people::item_save(&app, &json!({ "item": { "kind": "goods", "name": "H", "price": "2.125" }, "once": "h" })).unwrap();
    let made = sheet::export(&app, &json!({ "what": "item", "scope": "all", "format": "csv" })).unwrap();
    let bytes = std::fs::read(app.env().data.join(made["files"][0].as_str().unwrap())).unwrap();
    let other = self::app("es");
    store::state(&other, &Value::Null).unwrap();
    assert_eq!(import(&other, "item", "c.csv", &bytes).1, []);
    assert_eq!(prices(&other), prices(&app), "what this plugin wrote is read back as it was");
}

#[test]
fn a_column_of_days_is_read_one_way() {
    let days = |lang: &str, column: &[&str]| {
        let app = app(lang);
        let list = std::iter::once("number;customer;item;price;date".to_string()).chain(column.iter().enumerate().map(|(n, d)| format!("A-{n};New Co;Chair;5;{d}"))).collect::<Vec<_>>().join("\n");
        let (_, skipped, _) = import(&app, "quote", "a.csv", list.as_bytes());
        assert!(skipped.iter().all(|(_, key)| key == "error.import_date"));
        docs_of(&app, "quote").iter().map(|d| d["date"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    for lang in ["ko", "en", "es", "fr", "pt-BR"] {
        assert_eq!(days(lang, &["31/12/26", "05/01/27", "21/01/27"]), ["2026-12-31", "2027-01-05", "2027-01-21"], "{lang}");
    }
    assert_eq!(days("es", &["21/01/27"]), ["2027-01-21"]);
    assert_eq!(days("ko", &["26/12/31", "27/01/05"]), ["2026-12-31", "2027-01-05"]);
    assert_eq!(days("ko", &["3/4/2027", "2027-01-05"]), ["2027-01-05"], "nothing tells the day from the month");
}

#[test]
fn rows_that_do_not_belong_together_are_not_made_one() {
    let (app, ..) = company();
    let list = "number,date,customer,item,qty,price\nA-1,2026-12-01,가,책상,1,1000\nA-1,2026-12-05,나,의자,2,5000\nA-2,2026-12-01,가,책상,1,1000\nA-2,2026-12-02,가,의자,1,1000\nA-3,2026-12-01,가,책상,1,1000\nA-3,,,의자,1,1000\n";
    let (ran, skipped, _) = import(&app, "quote", "a.csv", list.as_bytes());
    assert_eq!(skipped, [2, 3, 4, 5].map(|n| (n, "error.import_mixed".to_string())));
    assert_eq!((&ran["added"], docs_of(&app, "quote")[0]["total"].clone()), (&json!(1), json!(2000)));
}

#[test]
fn an_invoice_with_payments_is_not_imported_as_unpaid() {
    let (app, ..) = company();
    let list = "number,date,customer,item,price,status,total,balance\nP-1,2026-12-01,가,책상,1000,Paid,1000,0\nP-2,2026-12-01,가,책상,1000,일부 입금,1000,400\nP-3,2026-12-01,가,책상,1000,떼인 돈,1000,0\nP-4,2026-12-01,가,책상,1000,Overdue,1000,400\nP-5,2026-12-01,가,책상,1000,Overdue,1000,1000\nP-6,2026-12-01,가,책상,1000,보냄,1000,400\n";
    let (ran, skipped, _) = import(&app, "invoice", "a.csv", list.as_bytes());
    assert_eq!(skipped, [2, 3, 4, 5].map(|n| (n, "error.import_paid".to_string())));
    assert_eq!(ran["added"], 2);
}

#[test]
fn payments_can_be_imported_again_after_they_were_taken_back() {
    let (app, ..) = company();
    let list = "number,date,customer,amount\nR-1,2026-12-30,모아건축,500\nR-2,2026-12-30,모아건축,700\n";
    let (ran, _, a) = import(&app, "payment", "a.csv", list.as_bytes());
    store::undo(&app, &json!({ "token": ran["undo"] })).unwrap();
    let again = sheet::import_check(&app, &a).unwrap();
    assert_eq!((&again["ready"], &again["skipped"]), (&json!(2), &json!([])));
}

#[test]
fn refuses_a_picture_that_is_cut_off() {
    let (app, ..) = company();
    let whole = png(60, 40);
    for which in ["logo", "sign"] {
        for cut in [whole.len() / 2, 60] {
            assert_eq!(error(files::image_set(&app, &json!({ "which": which, "upload": upload(&app, "a.png", &whole[..cut]) }))), "error.picture");
        }
    }
    let jpeg = BASE64.decode(JPEG).unwrap();
    assert_eq!(error(files::image_set(&app, &json!({ "which": "logo", "upload": upload(&app, "a.jpg", &jpeg[..jpeg.len() - 20]) }))), "error.picture");
    files::image_set(&app, &json!({ "which": "logo", "upload": upload(&app, "a.jpg", &jpeg) })).unwrap();
}

#[test]
fn every_list_has_an_example_it_can_read() {
    let (app, ..) = company();
    for what in ["quote", "invoice", "delivery", "customer", "item", "payment"] {
        for format in ["csv", "xlsx"] {
            let made = sheet::import_template(&app, &json!({ "what": what, "format": format })).unwrap();
            let bytes = std::fs::read(app.env().data.join(made["files"][0].as_str().unwrap())).unwrap();
            let opened = sheet::import_open(&app, &json!({ "upload": upload(&app, &format!("a.{format}"), &bytes), "what": what })).unwrap();
            assert_eq!(opened["left"], json!([]), "{what}: {}", opened["headers"]);
            let checked = sheet::import_check(&app, &json!({ "token": opened["token"], "map": opened["map"] })).unwrap();
            assert!(checked["ready"].as_i64().unwrap() > 0 && checked["skipped"] == json!([]), "{what}: {checked}");
        }
    }
}

const PASSWORD: &str = "only-for-the-secret-store";

fn connected() -> (Arc<App>, i64, i64) {
    let made = company();
    made.0.host.stand_in(|method, _| if method == "host.secret" { Ok(json!({ "value": PASSWORD })) } else { Err("no model".into()) });
    made.0.write(|c| { store::put_pref(c, "mail", &json!({ "connected": true, "address": "me@example.com", "name": "한들 가구\r\nBcc: x@example.com", "host": "smtp.example.com", "port": 465 }))?; Ok(Value::Null) }).unwrap();
    made
}

fn letter(id: i64, more: &Value) -> Value {
    let mut a = json!({ "what": "doc", "id": id, "to": ["moa@example.com"], "cc": [], "bcc": ["hidden@example.com"], "subject": "청구서\r\nX-Bad: 1", "body": "본문", "attach": ["pdf"] });
    for (k, v) in more.as_object().unwrap() {
        a[k] = v.clone();
    }
    a
}

fn takes(server: &Server, from: &str, to: &[String], mail: &str) -> Result<(), Trouble> {
    assert_eq!((server.password.as_str(), from), (PASSWORD, "me@example.com"));
    assert_eq!(to, ["moa@example.com", "hidden@example.com"]);
    let head = mail.split("\r\n\r\n").next().unwrap();
    assert!(!mail.contains("hidden@example.com") && !head.contains("\r\nX-Bad") && !head.contains("\r\nBcc") && !mail.contains(PASSWORD), "{head}");
    assert!(head.contains("Subject: =?UTF-8?B?") && head.contains("From: =?UTF-8?B?") && mail.contains("Content-Type: application/pdf"));
    assert!(mail.split("\r\n").all(|l| l.len() < 998 && !l.contains('\n')));
    let read = mime::read(mail.as_bytes());
    assert!(read.contains("Subject: 청구서  X-Bad: 1") && read.ends_with("\n\n본문"), "{read}");
    Ok(())
}
fn refuses(_: &Server, _: &str, _: &[String], _: &str) -> Result<(), Trouble> {
    Err(Trouble::Login)
}
fn goes_silent(_: &Server, _: &str, _: &[String], _: &str) -> Result<(), Trouble> {
    Err(Trouble::Unsure)
}
fn never(_: &Server, _: &str, _: &[String], _: &str) -> Result<(), Trouble> {
    panic!("nothing is to be sent")
}

fn mails(app: &App) -> Vec<(String, String)> {
    mail::list(app, &json!({})).unwrap()["rows"].as_array().unwrap().iter().map(|m| (m["status"].as_str().unwrap().to_string(), m["error"].as_str().unwrap().to_string())).collect()
}

#[test]
fn a_mail_that_went_out_makes_the_draft_sent() {
    let (app, _, invoice) = connected();
    let status = |app: &App| docs::get(app, &json!({ "id": invoice })).unwrap()["raw"].clone();
    let out = mail::send_by(&app, &letter(invoice, &json!({})), refuses).unwrap();
    assert_eq!((&out["mail"]["status"], status(&app)), (&json!("failed"), json!("draft")));
    assert_eq!(mails(&app), [("failed".into(), "error.mail_login".into())]);
    assert_eq!(error(mail::retry_by(&app, &json!({ "id": out["mail"]["id"] }), goes_silent)), "error.mail_unsure");
    assert_eq!((mails(&app)[0].0.as_str(), status(&app)), ("unsure", json!("draft")));
    mail::retry_by(&app, &json!({ "id": out["mail"]["id"] }), takes).unwrap();
    assert_eq!((mails(&app)[0].0.as_str(), status(&app)), ("sent", json!("sent")));
    let history = store::comment_list(&app, &json!({ "owner": "doc", "id": invoice })).unwrap().to_string();
    assert!(history.contains("mailed") && history.contains("moa@example.com"));
    let body: String = db::one(&app.db().unwrap(), "SELECT body FROM mails", [], |r| r.get(0)).unwrap().unwrap();
    assert_eq!(body, "");
    assert_eq!(error(mail::cancel(&app, &json!({ "id": out["mail"]["id"] }))), "error.mail_going");
}

#[test]
fn a_mail_nobody_answered_for_is_not_called_sent() {
    let (app, _, invoice) = connected();
    assert_eq!(error(mail::send_by(&app, &letter(invoice, &json!({})), goes_silent)), "error.mail_unsure");
    assert_eq!(mails(&app)[0].0, "unsure");
    // What nobody tried again keeps what is known about it.
    let id: i64 = db::one(&app.db().unwrap(), "SELECT id FROM mails", [], |r| r.get(0)).unwrap().unwrap();
    app.host.stand_in(|_, _| Ok(json!({ "value": null })));
    mail::disconnect(&app, &json!({})).unwrap();
    assert_eq!(error(mail::retry_by(&app, &json!({ "id": id }), never)), "error.mail_off");
    assert_eq!(mails(&app)[0].0, "unsure");
}

#[test]
fn refuses_a_mail_that_cannot_go() {
    let (app, _, invoice) = connected();
    let send = |more: Value| error(mail::send_by(&app, &letter(invoice, &more), never));
    assert_eq!(send(json!({ "to": [] })), "error.mail_nobody");
    assert_eq!(send(json!({ "to": ["a@b.c\r\nRCPT TO:<x@y.z>"] })), "error.mail_address");
    assert_eq!(send(json!({ "cc": ["nobody"] })), "error.mail_address");
    assert_eq!(send(json!({ "subject": " " })), "error.mail_empty");
    assert_eq!(send(json!({ "body": "x".repeat(20_001) })), "error.mail_long");
    assert_eq!(send(json!({ "at": now_ms() - 1 })), "error.mail_past");
    assert_eq!(send(json!({ "attach": ["file:99"] })), "error.file_gone");
    assert_eq!(mails(&app), []);
    let (plain, _, invoice) = company();
    assert_eq!(error(mail::send_by(&plain, &letter(invoice, &json!({})), never)), "error.mail_off");
}

#[test]
fn a_tick_sends_what_is_due_once() {
    let (app, customer, invoice) = connected();
    let at = now_ms() + 60_000;
    let plan = |id: i64| mail::send_by(&app, &letter(id, &json!({ "at": at })), never).unwrap()["mail"]["id"].as_i64().unwrap();
    plan(invoice);
    mail::tick_by(&app, at - 1, never).unwrap();
    assert_eq!(mails(&app)[0].0, "scheduled");
    mail::tick_by(&app, at + 23 * 3_600_000, takes).unwrap();
    assert_eq!(mails(&app)[0].0, "sent");
    mail::tick_by(&app, at + 23 * 3_600_000, never).unwrap();

    plan(invoice);
    mail::tick_by(&app, at + 25 * 3_600_000, never).unwrap();
    assert_eq!(mails(&app)[0].0, "missed");

    let other = self::invoice(&app, customer, "INV-0002", "5");
    plan(other);
    app.db().unwrap().execute("UPDATE docs SET status = 'void' WHERE id = ?1", [other]).unwrap();
    mail::tick_by(&app, at, never).unwrap();
    assert_eq!(mails(&app).len(), 2, "the mail of a void document is gone");

    let again = db::one(&app.db().unwrap(), "SELECT id FROM mails WHERE status = 'missed'", [], |r| r.get::<_, i64>(0)).unwrap().unwrap();
    app.write(|c| mail::retry_in(c, &app.env(), &json!({ "id": again }))).unwrap();
    mail::tick_by(&app, now_ms(), takes).unwrap();
    assert!(mails(&app).iter().all(|m| m.0 == "sent"), "one that is tried again waits for the next tick");

    let cut = plan(invoice);
    app.db().unwrap().execute("UPDATE mails SET status = 'sending' WHERE id = ?1", [cut]).unwrap();
    mail::tick_by(&app, at, never).unwrap();
    assert_eq!(mails(&app).iter().filter(|m| m.0 == "unsure").count(), 1);
}

#[test]
fn a_draft_has_the_values_and_a_check_finds_others() {
    let (app, _, invoice) = company();
    let ask = json!({ "what": "doc", "id": invoice });
    let d = mail::draft(&app, &ask).unwrap();
    assert_eq!((&d["to"], &d["connected"], &d["attach"][0]["name"]), (&json!(["moa@example.com"]), &json!(false), &json!("청구서 INV-0001.pdf")));
    let body = d["body"].as_str().unwrap();
    assert!(body.contains("모아건축 담당자님께") && body.contains("1,100원") && !body.contains('{'), "{body}");
    let wrong = |body: &str| { let mut a = ask.clone(); a["body"] = json!(body); mail::check(&app, &a).unwrap()["wrong"].clone() };
    assert_eq!(wrong(body), json!([]));
    assert_eq!(wrong("INV-0001, 1,100원을 1월 21일까지. 세금 100원, 단가 1,000원. 30일 안에 연락 주세요."), json!([]));
    assert_eq!(wrong("INV-0002, 1,200원을 1월 22일까지"), json!(["INV-0002", "1월 22일", "1,200원"]));
    app.host.stand_in(|_, p| { assert!(!p.to_string().contains("moa@example.com")); Ok(json!({ "value": { "subject": "청구서 INV-0001", "body": "9,900원을 보내 주세요." } })) });
    let written = mail::write(&app, &json!({ "what": "doc", "id": invoice, "tone": "short", "ask": "" })).unwrap();
    assert_eq!(written["wrong"], json!(["9,900원"]));
    app.host.stand_in(|_, _| Err("busy".into()));
    assert_eq!(error(mail::write(&app, &ask)), "error.mail_ai");
}

#[test]
fn prints_every_kind_of_paper() {
    let app = app("ko");
    crate::sample::load(&app, &json!({})).unwrap();
    let id = |sql: &str| db::one(&app.db().unwrap(), sql, [], |r| r.get::<_, i64>(0)).unwrap().unwrap();
    let all = |kind: &str| db::all(&app.db().unwrap(), "SELECT id FROM docs WHERE kind = ?1", [kind], |r| r.get::<_, i64>(0)).unwrap();
    let customer = id("SELECT customer_id FROM payments GROUP BY customer_id ORDER BY count(*) DESC LIMIT 1");
    let year = json!({ "from": "2020-01-01", "to": "2099-12-31" });
    let mut asked = vec![
        ("quotes".to_string(), json!({ "what": "docs", "ids": all("quote"), "merged": true })),
        ("deliveries".into(), json!({ "what": "docs", "ids": all("delivery"), "merged": true })),
        ("invoices".into(), json!({ "what": "docs", "ids": all("invoice"), "merged": true })),
        ("packing".into(), json!({ "what": "docs", "ids": all("invoice"), "as": "packing", "merged": true })),
        ("receipt".into(), json!({ "what": "receipt", "ids": [id("SELECT id FROM payments ORDER BY amount DESC LIMIT 1")] })),
        ("statement".into(), json!({ "what": "statement", "id": customer, "params": year })),
    ];
    for name in ["aging", "aging_detail", "invoices", "quotes", "payments", "by_customer", "by_item", "by_staff"] {
        asked.push((format!("report-{name}"), json!({ "what": "report", "params": { "name": name, "params": year } })));
    }
    for (name, a) in asked {
        let texts = paper::papers(&app, &a).unwrap().iter().map(|(name, p)| format!("{name} {p}")).collect::<String>();
        assert!(["paper.", "col.", "report.", "st.", "{"].iter().all(|k| !texts.replace("{\"", "").replace("\":{", "").contains(&format!("\"{k}"))), "{name}: {texts}");
        let made = paper::pdf(&app, &a).unwrap();
        look(&app, &name, made["files"][0].as_str().unwrap());
        if a["what"] == "report" || a["what"] == "statement" {
            let mut params = a["params"].clone();
            if a["what"] == "statement" { params["customer"] = json!(customer); }
            for format in ["csv", "xlsx"] {
                let made = sheet::export(&app, &json!({ "what": a["what"], "params": params, "format": format })).unwrap();
                assert!(read_out(&app, &made).len() > 1, "{name}");
            }
        }
    }
}
