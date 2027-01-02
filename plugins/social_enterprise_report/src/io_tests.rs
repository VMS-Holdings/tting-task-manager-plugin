//! Files, materials, drafts, staff lists and what goes out.
use crate::app::This;
use crate::{calc, catalog, day, mask, plain, sample, store, upload, words};
use base64::Engine;
use calamine::Reader;
use plugin_kit::App;
use plugin_kit::rpc::Fault;
use plugin_kit::serde_json::{Value, json};
use rust_xlsxwriter::{ExcelDateTime, Format, Workbook};
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime};

fn open() -> Arc<App> {
    App::test(This, env!("CARGO_MANIFEST_DIR"), "ko")
}
fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}
fn fails(app: &App, method: &str, args: Value, key: &str) {
    match app.call(method, &args) {
        Err(e) => assert!(said(&e).contains(key), "{method}: {e:?} is not {key}"),
        Ok(v) => panic!("{method} gave {v}, not {key}"),
    }
}
fn said(e: &Fault) -> String {
    format!("{e:?}")
}
fn sample(app: &App) -> i64 {
    call(app, "sample.load", json!({}))["id"].as_i64().unwrap()
}
fn report(app: &App, id: i64) -> Value {
    call(app, "report", json!({ "id": id }))
}
fn new_report(app: &App) -> i64 {
    call(app, "create", json!({ "year": 2025, "carry": false }))["id"].as_i64().unwrap()
}
fn send(app: &App, name: &str, bytes: &[u8]) -> String {
    let mut token = Value::Null;
    let parts: Vec<&[u8]> = bytes.chunks(512 * 1024).collect();
    for (i, p) in parts.iter().enumerate() {
        let data = base64::engine::general_purpose::STANDARD.encode(p);
        token = call(app, "upload", json!({ "token": token, "name": name, "data": data, "last": i + 1 == parts.len() }))["token"].clone();
    }
    token.as_str().unwrap().to_string()
}
fn zip_of(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
    for (name, bytes) in parts {
        z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(bytes).unwrap();
    }
    z.finish().unwrap().into_inner()
}
fn workbook(rows: &[&[&str]]) -> Vec<u8> {
    let mut book = Workbook::new();
    let s = book.add_worksheet().set_name("명부").unwrap();
    for (r, row) in rows.iter().enumerate() {
        for (c, v) in row.iter().enumerate() {
            if !v.is_empty() { s.write_string(r as u32, c as u16, *v).unwrap(); }
        }
    }
    book.save_to_buffer().unwrap()
}
/// Every byte the plugin has on disk.
fn on_disk(dir: &Path) -> Vec<u8> {
    let mut out = vec![];
    for e in fs::read_dir(dir).unwrap().flatten() {
        if e.path().is_dir() { out.extend(on_disk(&e.path())) } else { out.extend(fs::read(e.path()).unwrap()) }
    }
    out
}
fn holds(bytes: &[u8], word: &str) -> bool {
    bytes.windows(word.len()).any(|w| w == word.as_bytes())
}
fn answers(app: &App, answer: Value) {
    app.host.stand_in(move |_, _| Ok(json!({ "value": answer })));
}

// ---------- masking ----------
#[test]
fn personal_numbers_are_masked_and_amounts_are_not() {
    for (text, want) in [
        ("주민 900101-1234567 임", "주민 [주민등록번호] 임"), ("9001011234567", "[주민등록번호]"), ("900101 - 1234567", "[주민등록번호]"), ("900101-1******", "[주민등록번호]"),
        ("전화 010-1234-5678.", "전화 [전화번호]."), ("01012345678", "[전화번호]"), ("02)123-4567", "[전화번호]"), ("031.123.4567", "[전화번호]"), ("+82 10-1234-5678", "[전화번호]"),
        ("메일 a.b@example.com로", "메일 [이메일]로"),
    ] {
        assert_eq!(mask::mask(text), want, "{text}");
    }
    for same in [
        "매출액 1,234,567,890,123원", "9001011234567원", "사업자 123-45-67890", "991301-1234567", "300000000", "2026-10-14", "2026. 10. 14.", "제2026-000호", "02 1,000,000", "계 010,000", "12345678901234567", "a@b", "3.5배",
        "20250401 20250630",
    ] {
        assert_eq!(mask::mask(same), same);
    }
}

// ---------- files ----------
const DOC: &str = r#"<w:document xmlns:w="w"><w:body><w:p><w:r><w:t>회의 &amp; 기록</w:t></w:r></w:p><w:tbl><w:tr><w:tc><w:p><w:r><w:t>이름</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>가온</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p><w:r><w:t>끝</w:t></w:r></w:p></w:body></w:document>"#;
const HWPX: &str = r#"<hs:sec xmlns:hs="s" xmlns:hp="p"><hp:p><hp:run><hp:t>첫 줄</hp:t></hp:run></hp:p><hp:p><hp:run><hp:tbl><hp:tr><hp:tc><hp:subList><hp:p><hp:run><hp:t>매출액</hp:t></hp:run></hp:p></hp:subList></hp:tc><hp:tc><hp:subList><hp:p><hp:run><hp:t>1,000</hp:t></hp:run></hp:p></hp:subList></hp:tc></hp:tr></hp:tbl></hp:run></hp:p></hs:sec>"#;

#[test]
fn every_kind_of_file_becomes_text() {
    let app = open();
    let read = |name: &str, bytes: &[u8]| call(&app, "upload.text", json!({ "token": send(&app, name, bytes) }))["text"].as_str().unwrap().to_string();
    assert_eq!(read("a.txt", "가나다\r\n라".as_bytes()), "가나다\n라");
    assert_eq!(read("a.txt", &encoding_rs::EUC_KR.encode("회의록 가온").0), "회의록 가온");
    assert_eq!(read("a.csv", "이름,금액\n가온,\"1,000\"\n".as_bytes()), "이름\t금액\n가온\t1,000");
    assert_eq!(read("a.xlsx", &workbook(&[&["계정", "금액"], &["매출액", "300"]])), "계정\t금액\n매출액\t300");
    assert_eq!(read("a.docx", &zip_of(&[("word/document.xml", DOC.as_bytes())])), "회의 & 기록\n이름\t가온\n끝");
    let hwpx = read("a.hwpx", &zip_of(&[("Contents/section0.xml", HWPX.as_bytes()), ("Contents/section1.xml", HWPX.as_bytes())]));
    assert_eq!(hwpx.lines().next(), Some("첫 줄"));
    assert_eq!(hwpx.matches("매출액\t1,000").count(), 2, "{hwpx}");
    assert_eq!(fs::read_dir(app.env().data.join("uploads")).unwrap().count(), 0, "a file that was read is gone");
}

#[test]
fn files_that_cannot_be_read_say_so() {
    let app = open();
    let bad = |name: &str, bytes: &[u8], key: &str| fails(&app, "upload.text", json!({ "token": send(&app, name, bytes) }), key);
    for name in ["a.pdf", "a.hwp", "a.jpg", "a"] {
        bad(name, b"%PDF", "error.file_kind");
    }
    bad("a.docx", b"no zip", "error.file_broken");
    bad("a.docx", &zip_of(&[("other.xml", b"<a/>")]), "error.file_broken");
    bad("a.xlsx", &zip_of(&[("other.xml", b"<a/>")]), "error.file_broken");
    let whole = workbook(&[&["가"]]);
    bad("a.xlsx", &whole[..whole.len() / 2], "error.file_broken");
    bad("a.xls", &[0xD0, 0xCF, 0x11, 0xE0, 1, 2, 3], "error.file_broken");
    bad("a.txt", &[0xff, 0x41, 0x80, 0x00], "error.file_broken");
    bad("a.txt", "가".repeat(20_001).as_bytes(), "error.too_long");
    bad("a.txt", b"  \n ", "error.nothing");
    bad("a.txt", &vec![b'a'; plain::FILE_TOP + 1], "error.file_big");
    fails(&app, "upload.text", json!({ "token": "../../x" }), "error.file_gone");
    fails(&app, "upload.text", json!({ "token": "abc" }), "error.file_gone");
}

#[test]
fn a_zip_that_unpacks_to_too_much_is_refused() {
    let bomb = zip_of(&[("word/document.xml", &vec![b' '; 21 * 1024 * 1024])]);
    assert!(bomb.len() < 1024 * 1024);
    assert!(said(&plain::read("a.docx", &bomb, 100).unwrap_err()).contains("error.file_big"));
}

#[test]
fn an_attached_file_is_kept_and_goes_with_its_report() {
    let app = open();
    let id = sample(&app);
    let token = send(&app, "../../사업/계획서:1.pdf", b"%PDF-1");
    let file = call(&app, "doc.attach", json!({ "id": id, "doc": "doc.plan", "token": token }))["file"].clone();
    let r = report(&app, id);
    assert_eq!(r["fields"]["doc.plan"]["v"], "ready");
    assert_eq!(r["files"][0]["name"], "계획서 1.pdf");
    let out = call(&app, "doc.out", json!({ "file": file }));
    let path = app.env().data.join(out["file"].as_str().unwrap());
    assert_eq!(fs::read(&path).unwrap(), b"%PDF-1");
    assert!(out["file"].as_str().unwrap().starts_with(&format!("files/{id}/")));
    call(&app, "doc.remove", json!({ "file": file }));
    assert!(!path.exists());
    assert_eq!(report(&app, id)["fields"]["doc.plan"]["v"], "todo");
    fails(&app, "doc.out", json!({ "file": file }), "error.file_gone");
    fails(&app, "doc.attach", json!({ "id": id, "doc": "company.name", "token": "a" }), "error.no_field");
    call(&app, "doc.attach", json!({ "id": id, "doc": "doc.plan", "token": send(&app, "b.pdf", b"%PDF") }));
    call(&app, "sample.clear", json!({}));
    assert!(!app.env().data.join(format!("files/{id}")).exists());
}

#[test]
fn only_kept_files_are_forgotten_and_only_old_ones_swept() {
    let app = open();
    let data = app.env().data;
    for f in ["files/1/x", "uploads/a", "exports/b.docx"] {
        fs::create_dir_all(data.join(f).parent().unwrap()).unwrap();
        fs::write(data.join(f), "x").unwrap();
    }
    upload::forget(&app, &json!(["uploads/a", "files/../uploads/a", "/etc/none", "files/1/x"]));
    assert!(data.join("uploads/a").exists() && !data.join("files/1").exists());
    upload::sweep(&data, SystemTime::now());
    assert!(data.join("uploads/a").exists());
    upload::sweep(&data, SystemTime::now() + Duration::from_secs(25 * 3600));
    assert!(!data.join("uploads/a").exists() && !data.join("exports/b.docx").exists());
}

// ---------- words ----------
#[test]
fn dates_are_found_however_they_are_written() {
    let days = |s: &str| words::dates(&s.chars().collect::<Vec<_>>(), 2025).into_iter().map(|d| (day::write(d.date), d.no_year)).collect::<Vec<_>>();
    for s in ["2025년 4월 10일", "2025. 4. 10.", "25.4.10.", "2025-04-10", "2025/4/10"] {
        assert_eq!(days(s), [("2025-04-10".to_string(), false)], "{s}");
    }
    assert_eq!(days("10월 14일 오후 2시"), [("2025-10-14".to_string(), true)]);
    assert_eq!(days("2025년 13월 1일, 1.2, 3.4.5.6 그리고 1,000.10.11"), []);
    for (s, want) in [("20250401", "2025-04-01"), ("2025.4.1", "2025-04-01"), ("45748", "2025-04-01")] {
        assert_eq!(words::cell_date(s).map(day::write).as_deref(), Some(want), "{s}");
    }
    assert_eq!((words::cell_date("20251301"), words::cell_date("입사")), (None, None));
}

#[test]
fn numbers_are_read_with_their_units() {
    let n = |s: &str| words::numbers_of(s).iter().map(|n| n.tenths).collect::<Vec<_>>();
    assert_eq!(n("1,234,567원"), [12_345_670]);
    assert_eq!(n("3백만원"), [30_000_000]);
    assert_eq!(n("3천만 원"), [300_000_000]);
    assert_eq!(n("1억 2천만원"), [1_200_000_000]);
    assert_eq!(n("1억 2,000만원"), [1_200_000_000]);
    assert_eq!(n("△500,000 (1,000) -20"), [-5_000_000, -10_000, -200]);
    assert_eq!(n("53.8% 3~6월"), [538, 30, 60]);
    assert_eq!(n("2천 3백원"), [23_000]);
}

// ---------- materials ----------
fn rules(app: &App, id: i64, kind: &str, text: &str) -> Value {
    call(app, "material.read", json!({ "id": id, "text": text, "type": kind, "ai": false }))
}

#[test]
fn the_sample_minutes_are_read_without_a_model_and_close_a_check() {
    let app = open();
    let id = sample(&app);
    let year = report(&app, id)["head"]["year"].as_i64().unwrap() as i32;
    let r = call(&app, "material.read", json!({ "id": id, "text": sample::minutes(year), "type": "auto", "ai": false }));
    assert_eq!((&r["by"], &r["why"], &r["type"]), (&json!("rules"), &json!(""), &json!("minutes")));
    let items = r["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!((&items[0]["date"], &items[0]["on"], &items[0]["flags"]), (&json!(format!("{year}-10-14")), &json!(true), &json!([])));
    let who: Vec<(&str, &str, &str)> = items[0]["people"].as_array().unwrap().iter().map(|p| (p["name"].as_str().unwrap(), p["role"].as_str().unwrap(), p["why"].as_str().unwrap())).collect();
    assert_eq!(who, [("가온", "exec", ""), ("나래", "worker", ""), ("다솜", "other", ""), ("라온", "skip", "auditor")]);
    let before = report(&app, id);
    assert_eq!(before["checks"].as_array().unwrap().len(), 5);
    let saved = call(&app, "material.save", json!({ "id": id, "name": "회의록", "type": "minutes", "text": r["text"], "items": items }));
    assert_eq!((&saved["n"], &saved["section"]), (&json!(1), &json!("meetings")));
    let after = report(&app, id);
    assert_eq!(after["checks"].as_array().unwrap().len(), 4);
    assert_eq!(after["materials"][0]["used"], 1);
    let again = rules(&app, id, "minutes", &sample::minutes(year));
    assert_eq!((&again["items"][0]["there"], &again["items"][0]["on"]), (&json!(true), &json!(false)));
    call(&app, "restore", json!({ "token": saved["token"] }));
    assert_eq!(report(&app, id)["checks"].as_array().unwrap().len(), 5);
}

#[test]
fn without_a_report_before_titles_give_the_roles() {
    let app = open();
    let id = new_report(&app);
    let text = "운영위원회 회의록\n1. 일시: 2025. 4. 10. 14시\n2. 참석자(5명)\n- 위원장 가온(대표이사)\n- 나래 (근로자대표)\n- 주민대표 다솜\n- 마루\n- 간사 라온\n3. 불참: 한결 이사\n4. 안건: 예산";
    let r = rules(&app, id, "auto", text);
    let m = &r["items"][0];
    assert_eq!((&r["type"], &m["body"], &m["date"]), (&json!("minutes"), &json!({ "kind": "other", "name": "운영위원회" }), &json!("2025-04-10")));
    let who: Vec<(&str, &str)> = m["people"].as_array().unwrap().iter().map(|p| (p["name"].as_str().unwrap(), p["role"].as_str().unwrap())).collect();
    assert_eq!(who, [("가온", "exec"), ("나래", "worker"), ("다솜", "local"), ("마루", "ask"), ("라온", "skip")]);
    assert_eq!((&m["flags"], &m["on"]), (&json!(["role"]), &json!(true)));
    let saved = call(&app, "material.save", json!({ "id": id, "name": "", "type": "minutes", "text": text, "items": r["items"] }));
    assert_eq!(saved["ids"].as_array().unwrap().len(), 2, "the body is made too");
    let lines = report(&app, id)["lines"].clone();
    assert_eq!((&lines["body"][0]["data"]["name"], &lines["body"][0]["data"]["main"]), (&json!("운영위원회"), &json!(true)));
}

#[test]
fn several_meetings_and_other_years_are_told_apart() {
    let app = open();
    let id = new_report(&app);
    let r = rules(&app, id, "minutes", "이사회 회의록\n일시: 2025년 3월 2일\n참석: 이사 가온, 근로자대표 나래\n일시: 2024년 9월 1일\n참석: 이사 가온\n일시: 11월 3일\n참석: 이사 가온");
    let got: Vec<(&str, &Value, bool)> = r["items"].as_array().unwrap().iter().map(|i| (i["date"].as_str().unwrap(), &i["flags"], i["on"] == true)).collect();
    let (none, year) = (json!([]), json!(["year"]));
    assert_eq!(got, [("2025-03-02", &none, true), ("2024-09-01", &year, false), ("2025-11-03", &year, false)]);
}

#[test]
fn a_second_date_without_a_label_begins_another_meeting() {
    let app = open();
    let id = new_report(&app);
    let read = |text: &str| {
        let r = rules(&app, id, "minutes", text);
        r["items"].as_array().unwrap().iter().map(|i| (i["date"].as_str().unwrap_or("").to_string(), i["people"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_string()).collect::<Vec<_>>().join(" "), i["on"] == true)).collect::<Vec<_>>()
    };
    let two = |on| vec![("2025-11-05".to_string(), "가온 나래".to_string(), true), ("2025-12-03".to_string(), "다솜 마루".to_string(), on)];
    assert_eq!(read("이사회 회의록\n일시: 2025년 11월 5일\n참석: 대표이사 가온, 근로자대표 나래\n2025년 12월 3일\n참석: 사외이사 다솜, 이사 마루"), two(true));
    assert_eq!(read("이사회 회의록\n일시: 2025년 11월 5일\n참석자\n대표이사 가온\n근로자대표 나래\n제2차 이사회 (2025년 12월 3일)\n참석자\n사외이사 다솜\n이사 마루"), two(true));
    assert_eq!(read("이사회 회의록\n2025년 11월 5일\n참석: 대표이사 가온, 근로자대표 나래\n2025년 12월 3일\n참석: 사외이사 다솜, 이사 마루"), two(true));
    assert_eq!(read("이사회 회의록\n일시: 2025년 11월 5일\n참석: 대표이사 가온, 근로자대표 나래\n안건으로 2025년 12월 3일 나눔 장터를 여는 일을 의논함\n참석: 사외이사 다솜, 이사 마루"), two(false), "a date in a sentence may be no meeting");
    assert_eq!(read("이사회 회의록\n일시: 2025년 11월 5일\n참석 이사: 가온, 나래\n2025년 11월 6일\n의장 가온").len(), 1, "the day it was signed");
}

#[test]
fn a_date_on_the_line_of_the_people_begins_another_meeting() {
    let app = open();
    let id = new_report(&app);
    let read = |second: &str| {
        let r = rules(&app, id, "minutes", &format!("이사회 회의록\n일시: 2025년 11월 5일\n참석: 대표이사 가온\n{second}"));
        r["items"].as_array().unwrap().iter().map(|i| {
            let people: Vec<&str> = i["people"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
            format!("{} {} {}", i["date"].as_str().unwrap_or("-"), people.join("+"), i["on"])
        }).collect::<Vec<_>>()
    };
    for second in [
        "운영위원회 회의록\n2025년 12월 3일 오전 10시, 참석: 근로자대표 나래", "2025년 12월 3일 참석: 근로자대표 나래", "2025년 12월 3일 이사회 참석: 근로자대표 나래", "2025년 12월 3일 10:30 참석: 근로자대표 나래",
        "날짜 2025년 12월 3일, 참석자 근로자대표 나래", "일시: 2025년 12월 3일 10:30, 참석: 근로자대표 나래", "참석자(2025년 12월 3일): 근로자대표 나래", "2025년 12월 3일 이사회 (참석: 근로자대표 나래)", "2025년 12월 3일 이사회 참석자\n근로자대표 나래",
    ] {
        assert_eq!(read(second), ["2025-11-05 가온 true", "2025-12-03 나래 true"], "{second}");
    }
    assert_eq!(read("안건으로 2025년 12월 3일 나눔 장터를 여는 일을 의논함 참석: 근로자대표 나래")[1], "2025-12-03 나래 false", "a date in a sentence may be no meeting");
    for same in ["안건: 2025년 12월 3일 나눔 장터에 참석하기로 함", "2025년 12월 3일 미참석: 이사 마루", "2025년 12월 3일 장터 참석자 명단을 확인함", "2025년 12월 3일 참석자 전원 찬성"] {
        assert_eq!(read(same), ["2025-11-05 가온 true"], "{same}");
    }
    assert_eq!(read("배석: 간사 다솜(2024년 3월 1일 위촉)").len(), 1, "the day someone was appointed");
    assert_eq!(read("2025년 12월 3일, 참석자 나래, 다솜")[1], "2025-12-03 나래+다솜 false");
    assert_eq!(read("참석: 2025년 12월 3일 근로자대표 나래")[1], "2025-12-03 나래 false");
    assert_eq!(read("배석: 간사 다솜, 불참: 이사 마루"), ["2025-11-05 가온+다솜 true"]);
    let r = rules(&app, id, "minutes", "2025년 11월 5일 참석: 대표이사 가온\n일시: 2025년 12월 3일\n참석: 근로자대표 나래");
    assert_eq!((&r["items"][0]["date"], &r["items"][1]["date"]), (&json!("2025-11-05"), &json!("2025-12-03")));
    let r = rules(&app, id, "minutes", "이사회 회의록\n일시: 2025년 11월 5일\n참석: 대표이사 가온\n운영위원회 회의록\n2025년 12월 3일 오전 10시, 참석: 근로자대표 나래");
    assert_eq!((&r["items"][0]["body"]["kind"], &r["items"][1]["body"]["kind"]), (&json!("board"), &json!("other")), "{r:#}");
}

#[test]
fn the_number_of_a_note_is_no_amount() {
    let app = open();
    let id = new_report(&app);
    let read = |unit: &str, line: &str| {
        let i = rules(&app, id, "finance", &format!("손익계산서 (단위: {unit})\n{line}"))["items"][0].clone();
        (i["account"].as_str().unwrap_or("").to_string(), i["amount"].as_i64().unwrap_or(-1), i["on"] == true)
    };
    for (line, account, amount) in [
        ("매출액 12 310,000 280,000", "매출액", 310_000), ("매출액\t12\t310,000\t280,000", "매출액", 310_000), ("급여 (주석 12) 70,000", "급여", 70_000), ("매출액(주석3) 310,000", "매출액", 310_000),
        ("매출액 12,13 310,000 280,000", "매출액", 310_000), ("급여 (주석 12, 13) 70", "급여", 70), ("급여 주석 12 70 65", "급여", 70), ("급여(주12) 70,000", "급여", 70_000), ("매출액 12 12,000 9,000", "매출액", 12_000),
        ("급여 70 65", "급여", 70), ("급여 90 110", "급여", 90), ("매출액 0", "매출액", 0), ("매출액 2000 1900", "매출액", 2000), ("매출액 310 280", "매출액", 310), ("수상한계정 12 310,000 280,000", "수상한계정", 310_000),
    ] {
        for (unit, times) in [("천원", 1_000), ("백만원", 1_000_000)] {
            let (a, n, on) = read(unit, line);
            assert_eq!((a.as_str(), n, on), (account, amount * times, account != "수상한계정"), "{unit} {line}");
        }
    }
    for (line, amount) in [("매출액 12 310,000", 310_000_000), ("매출액 12 310 280", 310_000), ("급여 12 95 80", 12_000), ("과목 주석 당기 전기\n급여 12 95", 12_000)] {
        assert_eq!((read("천원", line).1, read("천원", line).2), (amount, false), "{line}");
    }
    assert_eq!(read("천원", "과목 주석 당기 전기\n급여 12 95 80"), ("급여".into(), 95_000, true));
    assert_eq!(read("원", "매출액 12 310,000 280,000"), ("매출액".into(), 310_000, true));
}

#[test]
fn a_hidden_number_says_nothing_about_the_role() {
    let app = open();
    let id = new_report(&app);
    let r = rules(&app, id, "minutes", "이사회 회의록\n일시: 2025년 11월 5일\n참석: 대표이사 가온 900203-1234567, 나래(900203-2234567), 감사 다솜 010-1234-5678");
    let who: Vec<(&str, &str)> = r["items"][0]["people"].as_array().unwrap().iter().map(|p| (p["name"].as_str().unwrap(), p["role"].as_str().unwrap())).collect();
    assert_eq!(who, [("가온", "exec"), ("나래", "ask"), ("다솜", "skip")]);
}

const STATEMENT: &str = "손익계산서 (단위: 원)\n제3기 2025년 1월 1일부터 2025년 12월 31일까지\nⅠ. 매출액\t300,000,000\t280,000,000\n1. 제품매출\t300,000,000\nⅡ. 매출원가\t140,000,000\nⅣ. 판매비와관리비\t130,000,000\n1. 직원급여\t80,000,000\n2. 상여금\t8,000,000\n3. 잡급\t2,000,000\n4. 복리후생비\t4,000,000\n5. 퇴직급여\t6,000,000\n6. 지급수수료\t1,000,000\n7. 외주용역비\t3,000,000\n8. 수상한계정\t120,000\n당기순이익\t30,000,000\n원가명세서 (단위: 천원)\n노무비\t60,000\n임금\t60,000\n경비\t30,000";

#[test]
fn a_statement_is_sorted_into_its_fields_by_the_table_of_accounts() {
    let app = open();
    let id = new_report(&app);
    let r = rules(&app, id, "finance", STATEMENT);
    let items = r["items"].as_array().unwrap();
    let of = |name: &str| items.iter().find(|i| i["account"] == name).unwrap_or_else(|| panic!("{name} in {items:#?}"));
    for (name, field, amount, put, why) in [
        ("매출액", json!("finance.sales"), 300_000_000, true, ""), ("제품매출", json!("finance.sales"), 300_000_000, false, "in_total"), ("직원급여", json!("finance.staff_cost"), 80_000_000, true, ""),
        ("잡급", json!("finance.staff_cost"), 2_000_000, true, ""), ("복리후생비", json!("finance.staff_cost"), 4_000_000, false, "welfare"), ("퇴직급여", json!("finance.staff_cost"), 6_000_000, true, ""),
        ("지급수수료", json!("finance.staff_cost"), 1_000_000, false, "fee"), ("외주용역비", json!("finance.staff_cost"), 3_000_000, false, "outsourced"), ("수상한계정", Value::Null, 120_000, false, ""),
        ("노무비", json!("finance.labor"), 60_000_000, true, ""), ("임금", json!("finance.labor"), 60_000_000, false, "in_total"), ("경비", json!("finance.expenses"), 30_000_000, true, ""),
    ] {
        let i = of(name);
        assert_eq!((&i["field"], i["amount"].as_i64(), &i["put"], &i["why"]), (&field, Some(amount), &json!(put), &json!(why)), "{name}");
    }
    assert!(!items.iter().any(|i| i["account"].as_str().unwrap().contains("당기순이익") || i["account"].as_str().unwrap().contains('제') && i["amount"] == 2025));
    assert_eq!((&of("수상한계정")["flags"], &of("수상한계정")["on"]), (&json!(["field"]), &json!(false)));
    let on: Vec<&Value> = items.iter().filter(|i| i["on"] == true).collect();
    let saved = call(&app, "material.save", json!({ "id": id, "name": "재무", "type": "finance", "text": r["text"], "items": on }));
    assert_eq!((&saved["section"], &saved["token"]), (&json!("finance"), &saved["token"]));
    let f = report(&app, id)["fields"].clone();
    assert_eq!((&f["finance.staff_cost"]["v"], &f["finance.labor"]["v"], &f["finance.sales"]["v"]), (&json!(96_000_000), &json!(60_000_000), &json!(300_000_000)));
    let note = f["finance.staff_cost"]["note"].as_str().unwrap();
    assert!(note.contains("직원급여 80,000,000") && note.contains("뺌: 복리후생비 4,000,000"), "{note}");
    assert_eq!(f["finance.staff_cost"]["origin"], "material");
    call(&app, "field.set", json!({ "id": id, "key": "finance.sales", "value": 1 }));
    call(&app, "restore", json!({ "token": saved["token"] }));
    let f = report(&app, id)["fields"].clone();
    assert_eq!((&f["finance.staff_cost"]["v"], &f["finance.sales"]["v"]), (&Value::Null, &json!(1)), "what a person changed since stays");
}

#[test]
fn support_and_notes_are_read_line_by_line() {
    let app = open();
    let id = new_report(&app);
    let r = rules(&app, id, "support", "2025.3.2 가상나눔재단 후원금 3,000,000원\n사회보험료 지원 150만원\n합계 4,500,000원\n설명 줄");
    let items = r["items"].as_array().unwrap();
    assert_eq!(items.len(), 2, "{items:#?}");
    assert_eq!((&items[0]["data"], &items[0]["flags"]), (&json!({ "kind": null, "what": "가상나눔재단 후원금", "amount": 3_000_000 }), &json!(["field"])));
    assert_eq!((&items[1]["data"]["kind"], &items[1]["data"]["amount"]), (&json!("gov_insurance"), &json!(1_500_000)));
    for (line, amount) in [
        ("2025년 사회보험료 지원금 2,400,000원", 2_400_000), ("2025년 5월 후원금 가상나눔재단 3,000,000원", 3_000_000), ("2025 후원금 3,000,000", 3_000_000), ("2025.5 후원금 3000000", 3_000_000),
        ("교육생 1,200명 지원금 500,000원", 500_000), ("후원금 2000원", 2000),
    ] {
        assert_eq!(rules(&app, id, "support", line)["items"][0]["data"]["amount"], amount, "{line}");
    }
    assert_eq!(rules(&app, id, "finance", "매출액 2025년 300,000,000")["items"][0]["amount"], 300_000_000);
    let r = rules(&app, id, "plan", "공방을 한 곳 더 연다\n\n두 명을 뽑는다");
    assert_eq!(r["items"].as_array().unwrap().len(), 2);
    call(&app, "material.save", json!({ "id": id, "name": "메모", "type": "plan", "text": r["text"], "items": r["items"] }));
    assert_eq!(report(&app, id)["fields"]["plan.memo"]["v"], "공방을 한 곳 더 연다\n두 명을 뽑는다");
    assert_eq!(rules(&app, id, "service", "아무 글")["items"][0]["data"]["targets"], json!([]));
}

#[test]
fn a_partner_gets_the_amount_too_and_undo_takes_it_back() {
    let app = open();
    let id = sample(&app);
    let item = json!({ "what": "support", "data": { "kind": "priv_company", "what": "가상나눔재단 추가 후원", "amount": 500_000 }, "partner": { "kind": "company", "name": "가상 나눔재단", "col": "finance" }, "both": true, "quote": "가상나눔재단 500,000원" });
    let saved = call(&app, "material.save", json!({ "id": id, "name": "후원", "type": "support", "text": "가상나눔재단 500,000원", "items": [item] }));
    let partners = |r: &Value| r["lines"]["partner"].as_array().unwrap().iter().map(|l| l["data"]["finance"].as_i64().unwrap()).collect::<Vec<_>>();
    assert_eq!(partners(&report(&app, id)), [3_500_000]);
    call(&app, "restore", json!({ "token": saved["token"] }));
    let r = report(&app, id);
    assert_eq!((partners(&r), r["lines"]["support"].as_array().unwrap().len()), (vec![3_000_000], 2));
}

#[test]
fn what_the_model_says_is_checked_against_the_material() {
    let app = open();
    let id = new_report(&app);
    let text = "이사회 일시: 2025년 5월 2일 참석: 이사 가온, 감사 라온";
    let meeting = |date: &str, quote: &str, name: &str| json!({ "body_kind": "board", "body_name": null, "date": date, "quote": quote, "people": [{ "name": name, "role": "exec", "why": "" }] });
    answers(&app, json!({ "type": "minutes", "meetings": [
        meeting("2025-05-02", "참석: 이사 가온", "가온"), meeting("2025-05-02", "없는 구절", "가온"), meeting("2025-06-02", "참석: 이사 가온", "가온"), meeting("2024-05-02", "참석: 이사 가온", "가온"), meeting("2025-05-02", "참석: 이사 가온", "없는이"),
    ], "money": [{ "account": "x" }] }));
    let r = call(&app, "material.read", json!({ "id": id, "text": text, "type": "auto", "ai": true }));
    assert_eq!((&r["by"], &r["type"]), (&json!("model"), &json!("minutes")));
    let flags: Vec<&Value> = r["items"].as_array().unwrap().iter().map(|i| &i["flags"]).collect();
    assert_eq!(flags, [&json!([]), &json!(["quote"]), &json!(["number"]), &json!(["year", "number"]), &json!(["quote"])]);
    assert_eq!(r["items"].as_array().unwrap().iter().filter(|i| i["on"] == true).count(), 1);
}

#[test]
fn units_sums_and_known_accounts_are_not_left_to_the_model() {
    let app = open();
    let id = new_report(&app);
    let text = "손익계산서 (단위: 천원)\n급여 80,000\n복리후생비 4,000\n이자수익 500";
    let money = |account: &str, field: &str, amount: i64, quote: &str| json!({ "account": account, "field": field, "amount": amount, "put": true, "quote": quote });
    answers(&app, json!({ "type": "finance", "money": [
        money("급여", "finance.staff_cost", 80_000, "급여 80,000"), money("복리후생비", "finance.staff_cost", 4_000_000, "복리후생비 4,000"), money("이자수익", "finance.other_income", 700, "이자수익 500"), money("이자수익", "company.name", 500, "이자수익 500"),
    ] }));
    let r = call(&app, "material.read", json!({ "id": id, "text": text, "type": "finance" }));
    let got: Vec<(i64, bool, &str, &Value)> = r["items"].as_array().unwrap().iter().map(|i| (i["amount"].as_i64().unwrap(), i["put"] == true, i["why"].as_str().unwrap(), &i["flags"])).collect();
    let (none, number) = (json!([]), json!(["number"]));
    assert_eq!(got, [(80_000_000, true, "", &none), (4_000_000, false, "welfare", &none), (700_000, true, "", &number), (500_000, true, "", &none)]);
}

#[test]
fn a_service_is_multiplied_by_the_code() {
    let app = open();
    let id = new_report(&app);
    let service = |n: i64, to: &str| json!({ "name": "도시락", "types": ["welfare", "x"], "from": "2025-04-01", "to": to, "by": "months", "times": 99, "targets": [{ "who": "elder", "text": null, "n": n }], "quote": "어르신 12명 도시락 4~6월" });
    answers(&app, json!({ "type": "service", "services": [service(12, "2025-06-30"), service(13, "2025-06-30"), service(12, "2025-09-30")] }));
    let r = call(&app, "material.read", json!({ "id": id, "text": "2025년 어르신 12명 도시락 4~6월", "type": "service" }));
    let i = r["items"].as_array().unwrap();
    assert_eq!((&i[0]["data"]["times"], &i[0]["data"]["types"], &i[0]["flags"]), (&json!(3), &json!(["welfare"]), &json!([])));
    assert_eq!((&i[1]["flags"], &i[2]["flags"]), (&json!(["number"]), &json!(["number"])));
    call(&app, "material.save", json!({ "id": id, "name": "", "type": "service", "text": r["text"], "items": [i[0]] }));
    assert_eq!(report(&app, id)["calc"]["served_all"], 36);
}

#[test]
fn a_model_that_fails_or_is_late_gives_way_to_the_rules() {
    let app = open();
    let id = new_report(&app);
    for (error, why) in [("host.model_json timed out", "late"), ("no model", "failed")] {
        app.host.stand_in(move |_, _| Err(error.into()));
        let r = call(&app, "material.read", json!({ "id": id, "text": "이사회\n일시: 2025년 5월 2일\n참석: 이사 가온", "type": "minutes" }));
        assert_eq!((&r["by"], &r["why"], &r["items"][0]["date"]), (&json!("rules"), &json!(why), &json!("2025-05-02")));
    }
}

#[test]
fn the_model_never_gets_personal_numbers_or_a_staff_list() {
    let app = open();
    let id = new_report(&app);
    let sent = Arc::new(Mutex::new(String::new()));
    let keep = sent.clone();
    app.host.stand_in(move |_, p| { *keep.lock().unwrap() = p.to_string(); Err("no".into()) });
    let text = "회의 메모 900101-1234567 010-1234-5678 a@example.com\n성명\t입사일\t취약계층 유형\n별하나\t2020-01-01\t장애인\n\n다음 줄";
    let r = call(&app, "material.read", json!({ "id": id, "text": text, "type": "plan" }));
    let sent = sent.lock().unwrap().clone();
    assert!(sent.contains("회의 메모") && sent.contains("다음 줄"));
    for secret in ["1234567", "1234-5678", "a@example.com", "별하나", "장애인\\n"] {
        assert!(!sent.contains(secret), "{secret} in {sent}");
    }
    assert!(!r["text"].as_str().unwrap().contains("1234567"));
    call(&app, "material.save", json!({ "id": id, "name": "메모 010-1234-5678", "type": "plan", "text": text, "items": [{ "what": "memo", "text": "900101-1234567 메모", "quote": "900101-1234567" }] }));
    let c = app.db().unwrap();
    let kept: String = c.query_row("SELECT name || text || (SELECT value || quote FROM fields WHERE key = 'plan.memo') FROM materials", [], |r| r.get(0)).unwrap();
    assert!(!kept.contains("1234567") && !kept.contains("1234-5678") && kept.contains("[주민등록번호] 메모"), "{kept}");
}

#[test]
fn the_same_material_is_not_read_twice_at_once() {
    let app = open();
    let id = new_report(&app);
    let (started, wait) = mpsc::channel();
    let (go, hold) = mpsc::channel::<()>();
    let (started, hold) = (Mutex::new(started), Mutex::new(hold));
    app.host.stand_in(move |_, _| { started.lock().unwrap().send(()).unwrap(); hold.lock().unwrap().recv().unwrap(); Err("no".into()) });
    let args = json!({ "id": id, "text": "공방을 연다", "type": "plan" });
    let (one, first) = (app.clone(), args.clone());
    let running = std::thread::spawn(move || one.call("material.read", &first).is_ok());
    wait.recv().unwrap();
    fails(&app, "material.read", args.clone(), "error.busy");
    assert_eq!(rules(&app, id, "plan", "공방을 연다")["by"], "rules");
    go.send(()).unwrap();
    assert!(running.join().unwrap());
    go.send(()).unwrap();
    call(&app, "material.read", args);
}

#[test]
fn a_material_that_cannot_be_saved_leaves_nothing() {
    let app = open();
    let id = new_report(&app);
    fails(&app, "material.read", json!({ "id": id, "text": "가".repeat(20_001), "type": "plan" }), "error.too_long");
    fails(&app, "material.read", json!({ "id": id, "text": " ", "type": "plan" }), "error.nothing");
    fails(&app, "material.save", json!({ "id": id, "type": "plan", "text": "a", "items": [] }), "error.nothing_picked");
    let good = json!({ "what": "support", "data": { "kind": "priv_etc", "what": "이자", "amount": 1 }, "quote": "" });
    let bad = json!({ "what": "service", "data": { "name": "" }, "quote": "" });
    fails(&app, "material.save", json!({ "id": id, "type": "support", "text": "a", "items": [good, bad] }), "bad.service_name");
    let r = report(&app, id);
    assert_eq!((r["lines"]["support"].as_array().unwrap().len(), r["materials"].as_array().unwrap().len()), (0, 0));
    let saved = call(&app, "material.save", json!({ "id": id, "type": "support", "name": "이자", "text": "a", "items": [good] }));
    let m = report(&app, id)["materials"][0]["id"].clone();
    call(&app, "material.delete", json!({ "material": m }));
    let r = report(&app, id);
    assert_eq!((r["lines"]["support"].as_array().unwrap().len(), r["materials"].as_array().unwrap().len()), (1, 0));
    assert_eq!(saved["n"], 1);
}

// ---------- drafts ----------
#[test]
fn a_draft_gets_totals_only_and_what_it_adds_is_marked() {
    let app = open();
    let id = sample(&app);
    let sent = Arc::new(Mutex::new(String::new()));
    let keep = sent.clone();
    app.host.stand_in(move |_, p| {
        *keep.lock().unwrap() = p["input"].to_string();
        Ok(json!({ "value": { "text": "유급근로자 10명이 함께 일한다. 취약계층은 4명으로 40%다. 전국 최고의 공방이다. 이용자 77명을 만났다. 없는복지재단과 손잡았다." } }))
    });
    let r = call(&app, "draft", json!({ "id": id, "key": "company.purpose", "ai": true }));
    assert_eq!(r["unknown"], json!(["전국 최고의 공방이다.", "이용자 77명을 만났다.", "없는복지재단과 손잡았다."]));
    let sent = sent.lock().unwrap().clone();
    for secret in ["누리", "도담", "해솔", "장애인", "한부모", "저소득", "-04-02"] {
        assert!(!sent.contains(secret), "{secret} in {sent}");
    }
    let was = report(&app, id)["fields"]["company.purpose"]["v"].clone();
    fails(&app, "draft.accept", json!({ "id": id, "key": "reinvest.what", "text": "x", "unknown": [] }), "error.no_field");
    assert!(call(&app, "draft.accept", json!({ "id": id, "key": "company.purpose", "was": "다른 글", "text": r["text"], "unknown": r["unknown"] }))["clash"].is_string());
    let texts = |app: &App| report(app, id)["checks"].as_array().unwrap().iter().filter(|k| k["section"] == "texts").count();
    assert_eq!(texts(&app), 0);
    call(&app, "draft.accept", json!({ "id": id, "key": "company.purpose", "was": was, "text": r["text"], "unknown": r["unknown"] }));
    assert_eq!((texts(&app), &report(&app, id)["fields"]["company.purpose"]["origin"]), (3, &json!("ai")));
    call(&app, "draft.accept", json!({ "id": id, "key": "company.purpose", "text": "고친 글이다.", "unknown": [] }));
    assert_eq!(texts(&app), 0);
}

#[test]
fn a_draft_of_one_reinvestment_is_told_the_sum_of_all() {
    let app = open();
    let id = sample(&app);
    let sent = Arc::new(Mutex::new(String::new()));
    let keep = sent.clone();
    app.host.stand_in(move |_, p| {
        *keep.lock().unwrap() = p["input"].to_string();
        Ok(json!({ "value": { "text": "공방 도구를 샀다." } }))
    });
    let r = report(&app, id);
    let sum = crate::evidence::comma(r["calc"]["reinvest.sum"].as_i64().unwrap());
    for l in r["lines"]["reinvest"].as_array().unwrap() {
        call(&app, "draft", json!({ "id": id, "key": "reinvest.what", "line": l["id"], "ai": true }));
        let sent = sent.lock().unwrap().clone();
        assert!(sent.contains(&format!("{sum}원")), "{sum} in {sent}");
        assert_eq!(sent.matches(r#"\"재투자\""#).count(), 1, "only the line itself: {sent}");
    }
}

#[test]
fn without_a_model_a_draft_is_a_frame_of_facts() {
    let app = open();
    let id = sample(&app);
    app.host.stand_in(|_, _| Err("host.model_json timed out".into()));
    let r = call(&app, "draft", json!({ "id": id, "key": "plan.work", "ai": true }));
    assert_eq!((&r["by"], &r["why"], &r["unknown"]), (&json!("rules"), &json!("late"), &json!([])));
    let text = r["text"].as_str().unwrap();
    assert!(text.contains("유급근로자: 10명") && text.contains("매출액: 300,000,000원") && text.contains("메모: 목공 교실"), "{text}");
    let empty = new_report(&app);
    let text = call(&app, "draft", json!({ "id": empty, "key": "plan.mission", "ai": false }))["text"].as_str().unwrap().to_string();
    assert!(text.contains("(우리 기업은 왜 있나요?)"), "{text}");
    for key in ["local.text", "other.text", "plan.problem", "plan.strategy", "plan.reinvest", "plan.etc", "reinvest.what"] {
        assert_eq!(call(&app, "draft", json!({ "id": id, "key": key, "ai": false }))["by"], "rules");
    }
    fails(&app, "draft", json!({ "id": id, "key": "company.name", "ai": false }), "error.no_field");
}

#[test]
fn a_review_finds_what_is_missing_and_numbers_that_differ() {
    let app = open();
    let id = sample(&app);
    let set = |key: &str, v: Value| call(&app, "field.set", json!({ "id": id, "key": key, "value": v }));
    set("company.cert_type", json!("other"));
    set("other.text", json!("유급근로자 12명이 일한다. 취약계층 고용 비율은 40%다. 매출액은 3억 원이다. 지난달 교실에 33명이 왔다."));
    app.host.stand_in(|_, _| Err("no".into()));
    let r = call(&app, "review", json!({ "id": id, "key": "other.text" }));
    assert_eq!((&r["by"], &r["n"]), (&json!("rules"), &json!(1)));
    answers(&app, json!({ "missing": ["지역사회공헌", "없는 주제"], "numbers": [{ "quote": "교실에 33명", "total": "유급근로자" }, { "quote": "없는 글 5명", "total": "유급근로자" }, { "quote": "매출액은 3억 원", "total": "매출액" }] }));
    assert_eq!(call(&app, "review", json!({ "id": id, "key": "other.text" }))["n"], 3);
    assert_eq!(call(&app, "review", json!({ "id": id, "key": "other.text" }))["n"], 3);
    let checks = report(&app, id)["checks"].clone();
    let found: Vec<(&str, &str)> = checks.as_array().unwrap().iter().filter(|k| k["section"] == "texts").map(|k| (k["id"].as_str().unwrap(), k["vars"]["said"].as_str().unwrap())).collect();
    assert_eq!(found, [("text_missing", "지역사회공헌"), ("text_number", "유급근로자 10명"), ("text_number", "유급근로자 10명")]);
    fails(&app, "review", json!({ "id": id, "key": "local.text" }), "error.nothing");
}

// ---------- the staff list ----------
const RRN: &str = "900102-1234567";
fn list() -> Vec<u8> {
    workbook(&[
        &["2025년 직원 명부"], &["성명", "주민등록번호", "취약계층 유형", "입사일", "월급여(천원)", "근무시간", "직무", "고용형태", "퇴사일", "사회적일자리", "기타정부지원"],
        &["가람", RRN, "1003", "20210302", "2,150", "40", "목수", "1001", "", "해당없음", "N"], &["나래", "051301-4234567", "모름", "2021-03-02", "2,000,000원", "37.5시간", "이상한일", "계약직", "2025.12.31", "1001", "해당"], &[],
        &["합계", "", "", "", "4,150"],
    ])
}

#[test]
fn a_staff_list_is_read_and_the_registration_numbers_are_gone() {
    let app = open();
    let id = new_report(&app);
    let token = send(&app, "명부.xlsx", &list());
    let o = call(&app, "roster.open", json!({ "token": token }));
    assert_eq!((&o["head"], &o["sheets"], &o["rows"]), (&json!(1), &json!(["명부"]), &json!(3)));
    let map: serde::Map = o["columns"].as_array().unwrap().iter().filter(|c| !c["field"].is_null()).map(|c| (c["i"].to_string(), c["field"].clone())).collect();
    assert_eq!(map.len(), 11, "{map:?}");
    assert_eq!(o["jobs"], json!([{ "text": "목수", "job": "craft" }, { "text": "이상한일", "job": null }]));
    assert!(!o.to_string().contains("1234567") && !o.to_string().contains("900102") && !o.to_string().contains("4234567"), "{o}");
    let args = |dry: bool| json!({ "id": id, "token": token, "sheet": 0, "head": 1, "map": map, "jobs": { "이상한일": "service" }, "replace": false, "dry": dry });
    let dry = call(&app, "roster.save", args(true));
    assert_eq!((&dry["added"], &dry["token"]), (&json!(2), &Value::Null));
    assert_eq!(report(&app, id)["staff"], 0);
    let done = call(&app, "roster.save", args(false));
    assert_eq!(done["added"], 2);
    let unread: Vec<(i64, &str)> = done["unread"].as_array().unwrap().iter().map(|u| (u["row"].as_i64().unwrap(), u["field"].as_str().unwrap())).collect();
    assert_eq!(unread, [(4, "birth"), (4, "group")]);
    let rows = call(&app, "staff", json!({ "id": id, "q": "", "filter": "all", "from": 0 }))["rows"].clone();
    let (a, b) = (&rows[0]["data"], &rows[1]["data"]);
    for (k, want) in [("birth", json!("1990-01-02")), ("gender", json!("m")), ("group", json!("disabled")), ("joined", json!("2021-03-02")), ("wage", json!(2_150_000)), ("hours", json!(400)), ("job", json!("craft")), ("form", json!("regular")), ("social_job", json!("none")), ("other_support", json!("no"))] {
        assert_eq!(a[k], want, "{k}");
    }
    for (k, want) in [("birth", Value::Null), ("gender", Value::Null), ("group", Value::Null), ("wage", json!(2_000_000)), ("hours", json!(375)), ("job", json!("service")), ("form", json!("irregular")), ("left", json!("2026-01-01")), ("social_job", json!("jobs")), ("other_support", json!("yes"))] {
        assert_eq!(b[k], want, "{k}");
    }
    let disk = on_disk(&app.env().data);
    for secret in ["1234567", "900102", "4234567", "051301"] {
        assert!(!holds(&disk, secret), "{secret} is still on the disk");
        assert!(!done.to_string().contains(secret));
    }
    assert_eq!(fs::read_dir(app.env().data.join("uploads")).unwrap().count(), 0);
    call(&app, "restore", json!({ "token": done["token"] }));
    assert_eq!(report(&app, id)["staff"], 0);
}
mod serde {
    pub type Map = plugin_kit::serde_json::Map<String, plugin_kit::serde_json::Value>;
}

#[test]
fn a_registration_number_gives_birthday_and_gender_of_every_century() {
    for (seven, want) in [("9001021", Some(("1990-01-02", "m"))), ("0503014", Some(("2005-03-01", "f"))), ("9912319", Some(("1899-12-31", "m"))), ("0001015", Some(("1900-01-01", "m"))), ("0001018", Some(("2000-01-01", "f"))), ("9913011", None), ("900102", None)] {
        assert_eq!(mask::birth(seven).map(|(d, g)| (day::write(d), g)), want.map(|(d, g)| (d.to_string(), g)), "{seven}");
    }
}

#[test]
fn numbers_kept_as_numbers_and_excel_days_are_read() {
    let app = open();
    let id = new_report(&app);
    let mut book = Workbook::new();
    let s = book.add_worksheet();
    for (c, h) in ["이름", "주민번호", "입사일"].iter().enumerate() { s.write_string(0, c as u16, *h).unwrap(); }
    s.write_string(1, 0, "가람").unwrap();
    // 010203-3234567 without its first zero.
    s.write_number(1, 1, 102_033_234_567.0).unwrap();
    s.write_datetime_with_format(1, 2, ExcelDateTime::from_ymd(2024, 2, 29).unwrap(), &Format::new().set_num_format("yyyy-mm-dd")).unwrap();
    // One cell far away must not fill the memory.
    s.write_string(1_048_575, 16_383, "끝").unwrap();
    let token = send(&app, "a.xlsx", &book.save_to_buffer().unwrap());
    let o = call(&app, "roster.open", json!({ "token": token }));
    assert!(!o.to_string().contains("3234567"), "{o}");
    call(&app, "roster.save", json!({ "id": id, "token": token, "sheet": 0, "head": 0, "map": { "0": "name", "1": "rrn", "2": "joined" }, "jobs": {} }));
    let d = call(&app, "staff", json!({ "id": id, "q": "", "filter": "all", "from": 0 }))["rows"][0]["data"].clone();
    assert_eq!((&d["birth"], &d["gender"], &d["joined"]), (&json!("2001-02-03"), &json!("m"), &json!("2024-02-29")));
}

#[test]
fn a_korean_csv_with_empty_lines_keeps_its_row_numbers() {
    let app = open();
    let id = new_report(&app);
    let csv = encoding_rs::EUC_KR.encode("명부\r\n\r\n이름,입사일,직무,성별\r\n가람,98.3.2,경리,여\r\n나래,언젠가,청소,남\r\n").0.into_owned();
    let token = send(&app, "a.csv", &csv);
    let o = call(&app, "roster.open", json!({ "token": token }));
    assert_eq!(o["head"], 2);
    let r = call(&app, "roster.save", json!({ "id": id, "token": token, "sheet": 0, "head": 2, "map": { "0": "name", "1": "joined", "2": "job", "3": "gender" }, "jobs": {}, "dry": false }));
    assert_eq!(r["unread"], json!([{ "row": 5, "col": "입사일", "field": "joined" }]));
    let rows = call(&app, "staff", json!({ "id": id, "q": "", "filter": "all", "from": 0 }))["rows"].clone();
    assert_eq!((&rows[0]["data"]["joined"], &rows[0]["data"]["job"], &rows[1]["data"]["job"]), (&json!("1998-03-02"), &json!("office"), &json!("simple")));
}

#[test]
fn two_thousand_people_go_in_at_once_and_one_more_does_not() {
    let app = open();
    let id = new_report(&app);
    let csv = |n: usize| format!("성명,생년월일,입사일,월임금\n{}", (0..n).map(|i| format!("사람{i},1990-01-01,2020-01-01,2100000\n")).collect::<String>());
    let args = |token: &str| json!({ "id": id, "token": token, "sheet": 0, "head": 0, "map": { "0": "name", "1": "birth", "2": "joined", "3": "wage" }, "jobs": {}, "replace": false });
    fails(&app, "roster.save", args(&send(&app, "a.csv", csv(2001).as_bytes())), "error.roster_many");
    assert_eq!(report(&app, id)["staff"], 0);
    let token = send(&app, "a.csv", csv(2000).as_bytes());
    let mut dry = args(&token);
    dry["dry"] = json!(true);
    let from = Instant::now();
    assert_eq!(call(&app, "roster.save", dry)["added"], 2000);
    eprintln!("2,000 people, only counted: {:?}", from.elapsed());
    let from = Instant::now();
    assert_eq!(call(&app, "roster.save", args(&token))["added"], 2000);
    // The machine that runs the tests may be busy with others: this is a limit of the order of growth, not of the second.
    assert!(from.elapsed() < Duration::from_secs(10), "{:?}", from.elapsed());
    eprintln!("2,000 people: {:?}", from.elapsed());
    fails(&app, "roster.save", args(&send(&app, "a.csv", "성명,생년월일,입사일,월임금\n더,1990-01-01,2020-01-01,2100000".as_bytes())), "error.full");
}

#[test]
fn a_list_without_names_or_people_is_refused() {
    let app = open();
    let id = new_report(&app);
    let token = send(&app, "a.csv", "가,나\n1,2\n".as_bytes());
    let o = call(&app, "roster.open", json!({ "token": token }));
    assert_eq!((&o["head"], &o["columns"]), (&Value::Null, &json!([])));
    assert_eq!(o["first"], json!([["가", "나"], ["1", "2"]]));
    fails(&app, "roster.save", json!({ "id": id, "token": token, "sheet": 0, "head": 0, "map": { "0": "joined" } }), "error.roster_name");
    fails(&app, "roster.save", json!({ "id": id, "token": token, "sheet": 0, "head": 1, "map": { "0": "name" } }), "error.roster_empty");
    fails(&app, "roster.open", json!({ "token": send(&app, "a.pdf", b"%PDF") }), "error.file_kind");
}

#[test]
fn the_model_matches_headings_and_jobs_without_seeing_a_person() {
    let app = open();
    let token = send(&app, "명부.csv", "성명,입사일,고용형태,하는 것,담당업무\n별하나,2020-01-01,정규직,40,도예\n".as_bytes());
    let sent = Arc::new(Mutex::new(String::new()));
    let keep = sent.clone();
    app.host.stand_in(move |_, p| {
        *keep.lock().unwrap() = p["input"].to_string();
        Ok(json!({ "value": { "columns": [{ "i": 3, "field": "hours" }, { "i": 0, "field": "job" }, { "i": 99, "field": "wage" }], "jobs": [{ "text": "도예", "job": "craft" }, { "text": "없는 일", "job": "craft" }] } }))
    });
    let r = call(&app, "roster.match", json!({ "token": token, "sheet": 0, "head": 0 }));
    assert_eq!((&r["by"], &r["map"], &r["jobs"]), (&json!("model"), &json!({ "0": "name", "1": "joined", "2": "form", "3": "hours", "4": "job" }), &json!({ "도예": "craft" })));
    let sent = sent.lock().unwrap().clone();
    assert!(!sent.contains("별하나") && !sent.contains("2020-01-01") && sent.contains("도예"), "{sent}");
    app.host.stand_in(|_, _| Err("no".into()));
    assert_eq!(call(&app, "roster.match", json!({ "token": token, "sheet": 0, "head": 0 }))["by"], "rules");
}

// ---------- what goes out ----------
fn exported(app: &App, id: i64, what: &str) -> (String, Vec<u8>) {
    let r = call(app, "export", json!({ "id": id, "what": what }));
    let bytes = fs::read(app.env().data.join(r["file"].as_str().unwrap())).unwrap();
    (r["name"].as_str().unwrap().to_string(), bytes)
}
fn cells(bytes: &[u8], sheet: &str) -> Vec<Vec<String>> {
    let mut book = calamine::Xlsx::new(Cursor::new(bytes)).unwrap();
    book.worksheet_range(sheet).unwrap().rows().map(|r| r.iter().map(ToString::to_string).collect()).collect()
}

#[test]
fn the_paper_has_the_numbers_in_thousands_and_marks_blanks() {
    let app = open();
    let id = sample(&app);
    let p = call(&app, "paper", json!({ "id": id, "what": "report" }));
    let pages = p["pages"].as_array().unwrap();
    assert_eq!(pages.len(), 3);
    let all = p.to_string();
    for word in ["300,000", "120,000", "2,147", "36.4"] {
        assert!(all.contains(word), "{word}");
    }
    assert!(!all.contains("300,000,000") && !all.contains("⑧") && !all.contains("⑨") && all.contains("⑦") && all.contains("[√]"));
    let heads: Vec<&str> = pages.iter().flat_map(|p| p.as_array().unwrap()).filter(|b| b["t"] == "h").map(|b| &b["text"].as_str().unwrap()[..3]).collect();
    assert_eq!(heads, ["①", "②", "③", "④", "⑤", "⑥", "⑦", "⑩"]);
    let roster = pages[2].as_array().unwrap().iter().find(|b| b["t"] == "table").unwrap();
    assert_eq!(roster["rows"].as_array().unwrap().len(), 11);
    let empty = new_report(&app);
    let blank = call(&app, "paper", json!({ "id": empty, "what": "report" })).to_string();
    assert!(blank.contains("\"open\":true"));
    call(&app, "field.set", json!({ "id": id, "key": "company.cert_type", "value": "local_b" }));
    let all = call(&app, "paper", json!({ "id": id, "what": "report" })).to_string();
    assert!(all.contains("⑧") && all.contains("주된 목적 수입(천원)"));
    assert_eq!(call(&app, "paper", json!({ "id": id, "what": "plan" }))["pages"].as_array().unwrap().len(), 1);
    fails(&app, "paper", json!({ "id": id, "what": "x" }), "bad.choice");
}

#[test]
fn rows_of_every_paper_table_are_equally_wide() {
    let app = open();
    let id = sample(&app);
    for (id, what) in [(id, "report"), (new_report(&app), "report"), (id, "plan")] {
        for b in call(&app, "paper", json!({ "id": id, "what": what }))["pages"].as_array().unwrap().iter().flat_map(|p| p.as_array().unwrap()).filter(|b| b["t"] == "table") {
            let rows = b["rows"].as_array().unwrap();
            let mut wide = vec![0; rows.len()];
            for (i, r) in rows.iter().enumerate() {
                for c in r.as_array().unwrap() {
                    let (cols, down) = (c["cols"].as_u64().unwrap_or(1), c["rows"].as_u64().unwrap_or(1) as usize);
                    assert!(i + down <= rows.len(), "{c}");
                    wide[i..i + down].iter_mut().for_each(|w| *w += cols);
                }
            }
            assert!(wide.iter().all(|w| *w == wide[0]), "{wide:?} in {b}");
        }
    }
}

#[test]
fn the_word_files_open_again() {
    let app = open();
    let id = sample(&app);
    call(&app, "field.set", json!({ "id": id, "key": "company.name", "value": "../㈜가상/온마루 <예시> & 친구" }));
    let (name, bytes) = exported(&app, id, "report");
    let year = report(&app, id)["head"]["year"].as_i64().unwrap();
    assert_eq!(name, format!("사업보고서_{year}_초안_㈜가상 온마루 예시 & 친구.docx"));
    let mut z = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let mut xml = String::new();
    z.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    let mut r = quick_xml::Reader::from_str(&xml);
    while !matches!(r.read_event().unwrap(), quick_xml::events::Event::Eof) {}
    let text = plain::read("a.docx", &bytes, usize::MAX).unwrap();
    for word in ["⑤ 재정 성과", "㈜가상/온마루 <예시> & 친구", "어르신 집수리 방문 (8명×10개월)", "유급근로자 명부", "(서명 또는 인)"] {
        assert!(text.contains(word), "{word} in {text}");
    }
    let (name, bytes) = exported(&app, id, "plan");
    assert!(name.starts_with(&format!("사업계획서_{}_초안_", year + 1)), "{name}");
    assert!(plain::read("a.docx", &bytes, usize::MAX).unwrap().contains("이윤의 3분의 2 이상"));
    if let Ok(dir) = std::env::var("OUT_SAMPLE") {
        call(&app, "sample.clear", json!({}));
        let id = sample(&app);
        fs::create_dir_all(&dir).unwrap();
        for what in ["report", "plan", "evidence", "staff", "blank"] {
            let (name, bytes) = exported(&app, id, what);
            fs::write(Path::new(&dir).join(name), bytes).unwrap();
        }
    }
}

#[test]
fn the_workbook_of_numbers_shows_how_they_were_counted() {
    let app = open();
    let id = sample(&app);
    call(&app, "line.add", json!({ "id": id, "kind": "support", "data": { "kind": "priv_etc", "what": "=1+1", "amount": 5 } }));
    let (name, bytes) = exported(&app, id, "evidence");
    assert!(name.starts_with("집계근거_") && name.ends_with(".xlsx"));
    let book = calamine::Xlsx::new(Cursor::new(&bytes[..])).unwrap();
    assert_eq!(book.sheet_names(), ["요약", "고용", "회의", "서비스", "재투자", "지원과 연계", "재정", "확인할 것"]);
    let sum = cells(&bytes, "요약");
    let row = |name: &str| sum.iter().find(|r| r[0] == name).unwrap_or_else(|| panic!("{name} in {sum:?}")).clone();
    assert_eq!(row("취약계층 고용 비율")[1..3], ["40", "%"]);
    assert_eq!(row("취약계층 고용 비율")[4], "20% 이상");
    assert_eq!((row("당기순이익")[1].as_str(), row("평균 주 근로시간")[1].as_str()), ("30000000", "36.4"));
    assert!(!sum.iter().any(|r| r[0].contains("calc.")), "{sum:?}");
    assert!(cells(&bytes, "지원과 연계").iter().any(|r| r[2] == "=1+1"));
    let mut z = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    for i in 0..z.len() {
        let mut s = vec![];
        z.by_index(i).unwrap().read_to_end(&mut s).unwrap();
        assert!(!holds(&s, "<f>"), "a formula in the workbook");
    }
    let looks = cells(&bytes, "확인할 것");
    assert!(looks.len() > 5 && !looks.iter().any(|r| r.iter().any(|c| c.contains('{') || c.contains("checks."))), "{looks:?}");
}

#[test]
fn the_staff_workbook_has_codes_as_texts_and_reads_back_in() {
    let app = open();
    let id = sample(&app);
    let (_, bytes) = exported(&app, id, "staff");
    let rows = cells(&bytes, "명부");
    assert_eq!(rows.len(), 11);
    assert_eq!(rows[0].join(","), "주민등록번호,성명,성별,취약계층 유형,입사일,월입금액,주근로시간,고용형태,직종,사회적일자리,기타정부지원");
    let y = report(&app, id)["head"]["year"].as_i64().unwrap();
    assert_eq!(rows[3], ["", "누리", "M", "1003", &format!("{}0601", y - 4), "2150000", "40", "1001", "1008", "1001", "1002"]);
    let empty = new_report(&app);
    let token = send(&app, "명부.xlsx", &bytes);
    let o = call(&app, "roster.open", json!({ "token": token }));
    let map: serde::Map = o["columns"].as_array().unwrap().iter().map(|c| (c["i"].to_string(), c["field"].clone())).collect();
    let r = call(&app, "roster.save", json!({ "id": empty, "token": token, "sheet": 0, "head": 0, "map": map, "jobs": {} }));
    assert_eq!((&r["added"], &r["unread"]), (&json!(10), &json!([])));
    let (name, bytes) = exported(&app, empty, "blank");
    assert_eq!(name, "유급근로자명부_빈양식.xlsx");
    assert_eq!(cells(&bytes, "명부").len(), 1);
    let codes = cells(&bytes, "코드");
    for all in [catalog::GROUPS, catalog::JOBS] {
        assert!(all.iter().all(|c| codes.iter().any(|r| r[1] == c.1 && r[2] == c.2)));
    }
}

#[test]
fn the_files_hold_what_the_screen_counts() {
    let app = open();
    let id = sample(&app);
    let c = app.db().unwrap();
    let b = store::book(&c, id).unwrap();
    assert_eq!(calc::Calc::new(&b).staff().len(), cells(&exported(&app, id, "staff").1, "명부").len() - 1);
}
