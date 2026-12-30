//! What is read, written and handed out. The model is played by `answers` and `answer_by`.
use crate::app::App;
use crate::host::Host;
use crate::rpc::lock;
use crate::{export, extract, files, reader, writer};
use base64::Engine;
use chrono::{Datelike, Days, Local, NaiveDate};
use serde_json::{Value, json};
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn folder(app: &App) -> PathBuf {
    app.env().db.parent().unwrap().to_path_buf()
}

fn app() -> Arc<App> {
    static SEQ: AtomicUsize = AtomicUsize::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("class_surveys_ai-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let app = App::new(Host::new(false));
    let host =
        json!({ "data_dir": dir, "lang": "ko", "config": {}, "dir": env!("CARGO_MANIFEST_DIR") });
    app.handle("activate", &json!({ "host": host })).unwrap();
    app
}

fn sql(app: &App, text: &str) {
    app.db().unwrap().execute_batch(text).unwrap();
}

fn vessel(app: &App, id: i64, name: &str, imo: Option<&str>) {
    let c = app.db().unwrap();
    c.execute(
        "INSERT INTO vessels (id, created_at, updated_at, name, imo) VALUES (?1, '', '', ?2, ?3)",
        (id, name, imo),
    )
    .unwrap();
}

fn cert(app: &App, id: i64, vessel: Option<i64>, kind: &str, number: &str, expires: Option<&str>) {
    let c = app.db().unwrap();
    let sql = "INSERT INTO certs (id, created_at, updated_at, vessel_id, kind, number, expires) VALUES (?1, '', '', ?2, ?3, ?4, ?5)";
    c.execute(sql, (id, vessel, kind, number, expires)).unwrap();
}

fn answer_by(app: &App, f: impl Fn(&Value) -> Result<Value, String> + Send + Sync + 'static) {
    let play = move |p: &Value| {
        let input: Value = serde_json::from_str(p["input"].as_str().unwrap()).unwrap();
        f(&input).map(|v| json!({ "value": v }))
    };
    *lock(&app.host.stand_in) = Some(Arc::new(play));
}

fn answers(app: &App, answer: Value) {
    answer_by(app, move |_| Ok(answer.clone()));
}

fn wait(app: &Arc<App>, job: &Value) -> Value {
    for _ in 0..500 {
        let look = reader::look(app, job).unwrap();
        if look["state"] != "working" {
            return look;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the reading did not end");
}

fn read(app: &Arc<App>, args: Value) -> Value {
    let job = reader::start(app, &args).unwrap();
    wait(app, &job)
}

fn read_text(app: &Arc<App>, text: &str) -> Value {
    read(app, json!({ "text": text, "files": [], "vessel": null }))
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn ahead(days: u64) -> NaiveDate {
    today().checked_add_days(Days::new(days)).unwrap()
}

fn drop_file(app: &App, name: &str, bytes: &[u8]) -> Value {
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    files::put(app, &json!({ "name": name, "data": data })).unwrap()
}

// ---------- dates and times ----------

#[test]
fn reads_dates_in_seven_languages() {
    for text in [
        "15 June 2029",
        "15th of June, 2029",
        "JUN 15, 2029",
        "June 15th 2029",
        "15-JUN-2029",
        "15JUN2029",
        "15-Jun-29",
        "15 Jun '29",
        "2029-06-15",
        "2029/06/15",
        "2029. 6. 15.",
        "2029.06.15",
        "2029-JUN-15",
        "2029년 6월 15일",
        "2029년6월15일까지",
        "29년 6월 15일",
        "2029年6月15日",
        "令和11年6月15日",
        "15.06.2029",
        "15/06/2029",
        "06/15/2029",
        "15.06.29",
        "20290615",
        "15 de junio de 2029",
        "15 juin 2029",
        "15 de junho de 2029",
        "2029-06-15T10:00:00",
        "２０２９年６月１５日",
        "EXP:15/06/2029.",
    ] {
        let all = extract::dates(text);
        assert_eq!(all.len(), 1, "{text}: {all:?}");
        assert_eq!(
            all[0].date(None),
            NaiveDate::from_ymd_opt(2029, 6, 15).map(|d| (d, false)),
            "{text}"
        );
    }
}

#[test]
fn does_not_see_dates_in_other_numbers() {
    for text in [
        "EX-12-04-27",
        "EX-2024-04-02-17",
        "31/06/2029",
        "2029-02-30",
        "1.14",
        "2일간",
        "30일 이내",
        "10:30",
        "30542",
        "MARPOL 73/78",
        "192.168.10.20",
        "",
        "/-.",
        "년월일",
    ] {
        assert_eq!(extract::dates(text), [], "{text}");
    }
}

#[test]
fn follows_the_text_when_day_and_month_can_be_mixed_up() {
    let mixed = extract::dates("03/04/2027")[0];
    let day = |m, d| NaiveDate::from_ymd_opt(2027, m, d).unwrap();
    assert_eq!(mixed.date(None), Some((day(4, 3), true)));
    assert_eq!(
        mixed.date(extract::day_first("issued 12/31/2025")),
        Some((day(3, 4), false))
    );
    assert_eq!(
        mixed.date(extract::day_first("issued 31/12/2025")),
        Some((day(4, 3), false))
    );
    assert_eq!(extract::day_first("31/12/2025 and 12/31/2025"), None);
    assert_eq!(
        extract::dates("04/04/2027")[0].date(None),
        Some((day(4, 4), false))
    );
}

#[test]
fn reads_ranges_and_takes_the_year_from_the_end() {
    let on = |text: &str| {
        extract::dates(text)
            .iter()
            .map(|f| (f.y, f.m, f.d))
            .collect::<Vec<_>>()
    };
    let jan = |d| (Some(2027), Some(1), Some(d));
    assert_eq!(on("14-16 Jan 2027"), [jan(14), jan(16)]);
    assert_eq!(on("14 Jan - 16 Jan 2027"), [jan(14), jan(16)]);
    assert_eq!(on("Jan 14-16, 2027"), [jan(14), jan(16)]);
    assert_eq!(
        on("30 Dec - 2 Jan 2027"),
        [(Some(2026), Some(12), Some(30)), jan(2)]
    );
    assert_eq!(on("2027-01-14 ~ 16"), [jan(14), (None, None, Some(16))]);
    assert_eq!(
        on("1월 14일~16일"),
        [(None, Some(1), Some(14)), (None, None, Some(16))]
    );
    let mar = |d| (Some(2027), Some(3), Some(d));
    for text in [
        "2027/3/1-3/3",
        "2027/3/1 ~ 3/3",
        "2027.3.1-3.3",
        "2027-03-01~03-03",
        "2027-03-01 - 03-03",
    ] {
        assert_eq!(on(text), [mar(1), mar(3)], "{text}");
    }
    assert_eq!(
        on("2026/12/30-1/2"),
        [
            (Some(2026), Some(12), Some(30)),
            (Some(2027), Some(1), Some(2))
        ]
    );
    assert_eq!(on("2027-03-01-03-03"), []);
}

#[test]
fn knows_a_day_that_no_calendar_has() {
    for text in ["31 Feb 2028", "2028-02-31", "2027. 6. 31.", "2월 30일"] {
        assert!(extract::no_day(text), "{text}");
        assert!(extract::dates(text).iter().all(|f| f.date(None).is_none()));
    }
    for text in ["29 Feb 2028", "2월 29일", "No. 31-02-A"] {
        assert!(!extract::no_day(text), "{text}");
    }
}

#[test]
fn reads_times_only_when_they_can_be_told() {
    let sure = |t: &str| (Some(t.to_string()), false);
    for (text, want) in [
        ("14:00", sure("14:00")),
        ("at 09:30 LT", sure("09:30")),
        ("1400 LT", sure("14:00")),
        ("오후 3시", sure("15:00")),
        ("오전 9시 30분", sure("09:30")),
        ("3 pm", sure("15:00")),
        ("3:30 p.m.", sure("15:30")),
        ("12 am", sure("00:00")),
        ("15시", sure("15:00")),
        ("午後3時", sure("15:00")),
        ("2027-01-14 10:00", sure("10:00")),
        ("3시", (None, true)),
        ("3:30", (None, true)),
        ("25:00", (None, false)),
        ("3 surveyors", (None, false)),
    ] {
        assert_eq!(extract::clock(text), want, "{text}");
    }
    assert_eq!(
        ["2일간", "for 3 days", "5 jours", "2일"].map(extract::lasting),
        [Some(2), Some(3), Some(5), None]
    );
}

#[test]
fn survives_odd_input() {
    for text in [
        "é/é/é",
        "日日日",
        "1/",
        "15 de de de de de de de",
        "99999999999999999999/1/1",
        "\u{0}\u{1}",
        "12/",
        "Jan",
        "Jan 99",
        "ETA ETD",
        "년 2029년 13월 40일",
        "～～1～",
        "İ 15/06/2029",
    ] {
        let (_, _, _) = (
            extract::dates(text),
            extract::clock(text),
            extract::lasting(text),
        );
        extract::bare_day(text);
    }
}

// ---------- files ----------

#[test]
fn reads_old_encodings_and_mail_files() {
    let (ko, _, _) = encoding_rs::EUC_KR.encode("만재흘수선 증서");
    assert_eq!(extract::text(&ko, "ko").unwrap(), "만재흘수선 증서");
    assert_eq!(extract::text(&ko, "en").unwrap(), "만재흘수선 증서");
    let wide: Vec<u8> = "만료 2029-06-15"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(
        extract::text(&[&[0xff, 0xfe][..], &wide].concat(), "ko").unwrap(),
        "만료 2029-06-15"
    );
    assert_eq!(extract::text(&wide, "ko").unwrap(), "만료 2029-06-15");
    assert_eq!(
        extract::text(b"d\xe9livr\xe9 le", "fr").unwrap(),
        "délivré le"
    );
    let mail = "From: a\r\nTo: b\r\nSubject: =?utf-8?B?7J6F7ZWt?=\r\nMIME-Version: 1.0\r\nContent-Type: multipart/alternative; boundary=\"x\"\r\n\r\n--x\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nETA=\r\n 30 =EC=9A=B8=EC=82=B0\r\n--x\r\nContent-Type: text/html\r\n\r\n<p>ETA</p>\r\n--x--\r\n";
    let got = extract::text(mail.as_bytes(), "ko").unwrap();
    assert!(
        got.contains("subject: 입항") && got.contains("ETA 30 울산") && !got.contains("<p>"),
        "{got}"
    );
}

#[test]
fn says_when_a_file_has_no_words() {
    assert_eq!(
        extract::text(b"\x89PNG\r\n\x1a\n....", "ko"),
        Err(extract::PHOTO)
    );
    assert_eq!(extract::text(b"%PDF-1.7 broken", "ko"), Err(extract::BAD));
    assert_eq!(extract::text(b"PK\x03\x04broken", "ko"), Err(extract::BAD));
    assert_eq!(
        extract::text(&[1, 2, 3, 0, 5, 200, 7, 8], "ko"),
        Err(extract::BAD)
    );
}

/// A PDF of one page that shows `words`.
fn pdf(words: &str) -> Vec<u8> {
    let shown = format!("BT /F1 12 Tf 72 700 Td ({words}) Tj ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(),
        format!("<< /Length {} >>\nstream\n{shown}\nendstream", shown.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
    ];
    let (mut out, mut at) = (String::from("%PDF-1.4\n"), vec![]);
    for (n, o) in objects.iter().enumerate() {
        at.push(out.len());
        out.push_str(&format!("{} 0 obj\n{o}\nendobj\n", n + 1));
    }
    let start = out.len();
    out.push_str("xref\n0 6\n0000000000 65535 f \n");
    at.iter()
        .for_each(|a| out.push_str(&format!("{a:010} 00000 n \n")));
    out.push_str(&format!(
        "trailer << /Size 6 /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n"
    ));
    out.into_bytes()
}

#[test]
fn reads_a_pdf_and_tells_a_scan() {
    let got = extract::text(
        &pdf("Load Line Certificate No. EX-3094 valid until 15 June 2029"),
        "ko",
    )
    .unwrap();
    assert!(
        got.contains("EX-3094") && got.contains("15 June 2029"),
        "{got}"
    );
    assert_eq!(extract::text(&pdf("1"), "ko"), Err(extract::PHOTO));
    let app = app();
    let file = drop_file(&app, "scan.pdf", &pdf("1"));
    let look = read(&app, json!({ "text": "", "files": [file] }));
    assert_eq!(
        (&look["state"], &look["note"], &look["rows"]),
        (&json!("done"), &json!("read.photo_pdf"), &json!([]))
    );
}

/// A workbook with one sheet; `cells` is its XML.
fn workbook(cells: &str) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let head = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>";
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let pack = "http://schemas.openxmlformats.org/package/2006";
    for (name, text) in [
        (
            "[Content_Types].xml",
            format!(
                "{head}<Types xmlns=\"{pack}/content-types\"><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/></Types>"
            ),
        ),
        (
            "_rels/.rels",
            format!(
                "{head}<Relationships xmlns=\"{pack}/relationships\"><Relationship Id=\"rId1\" Type=\"{rel}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>"
            ),
        ),
        (
            "xl/workbook.xml",
            format!(
                "{head}<workbook xmlns=\"{main}\" xmlns:r=\"{rel}\"><sheets><sheet name=\"a\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>"
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            format!(
                "{head}<Relationships xmlns=\"{pack}/relationships\"><Relationship Id=\"rId1\" Type=\"{rel}/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"{rel}/styles\" Target=\"styles.xml\"/></Relationships>"
            ),
        ),
        (
            "xl/styles.xml",
            format!(
                "{head}<styleSheet xmlns=\"{main}\"><cellXfs count=\"2\"><xf numFmtId=\"0\"/><xf numFmtId=\"14\"/></cellXfs></styleSheet>"
            ),
        ),
        (
            "xl/worksheets/sheet1.xml",
            format!("{head}<worksheet xmlns=\"{main}\"><sheetData>{cells}</sheetData></worksheet>"),
        ),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut zip, text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn reads_day_cells_of_a_sheet_and_a_cell_in_the_last_corner() {
    let text = |r: &str, t: &str| format!("<c r=\"{r}\" t=\"inlineStr\"><is><t>{t}</t></is></c>");
    let cells = format!(
        "<row r=\"1\">{}<c r=\"B1\" s=\"1\"><v>47284</v></c><c r=\"C1\"><v>42</v></c></row><row r=\"1048576\">{}</row>",
        text("A1", "Load line"),
        text("XFD1048576", "end")
    );
    let got = extract::text(&workbook(&cells), "ko").unwrap();
    assert!(
        got.starts_with("Load line\t2029-06-15\t42\n") && got.ends_with("end"),
        "{got:?}"
    );
}

// ---------- what the model says ----------

const ONE: &str =
    "MV Example One\nIAPP certificate no. EX-7741, issued 2023-01-19, expires 2028-01-19";

fn said(quote: &str) -> Value {
    json!({ "type": "cert", "quotes": [quote], "vessel": "MV Example One", "kind": "iapp", "form": "full", "number": "EX-7741", "issued": "2023-01-19", "expires": "2028-01-19" })
}

fn with(mut row: Value, change: Value) -> Value {
    change
        .as_object()
        .unwrap()
        .iter()
        .for_each(|(k, v)| row[k] = v.clone());
    row
}

fn quote_of(text: &str) -> &str {
    text.lines().last().unwrap()
}

#[test]
fn keeps_a_row_the_text_bears_out() {
    let app = app();
    vessel(&app, 7, "Example  One", None);
    answers(
        &app,
        json!({ "rows": [said("IAPP certificate  no. EX-7741,\nissued 2023-01-19, expires 2028-01-19")] }),
    );
    let look = read_text(&app, ONE);
    assert_eq!(
        (
            &look["by"],
            &look["cut"],
            &look["many"],
            &look["of"],
            &look["done"]
        ),
        (
            &json!("model"),
            &Value::Null,
            &json!(false),
            &json!(1),
            &json!(1)
        )
    );
    let row = &look["rows"][0];
    assert_eq!(
        (
            &row["check"],
            &row["status"],
            &row["vessel"],
            &row["vessel_name"],
            &row["new_vessel"]
        ),
        (
            &json!(false),
            &json!("new"),
            &json!(7),
            &json!("Example  One"),
            &Value::Null
        )
    );
    assert_eq!(
        row["cert"],
        json!({ "kind": "iapp", "custom": null, "form": "full", "number": "EX-7741", "issuer": null, "issued": "2023-01-19", "expires": "2028-01-19" })
    );
}

#[test]
fn drops_a_row_whose_quote_is_not_in_the_text() {
    let app = app();
    answers(
        &app,
        json!({ "rows": [said("IAPP certificate no. EX-9999, expires 2030-01-19"), with(said(""), json!({ "quotes": [] })), said(".")] }),
    );
    assert_eq!(read_text(&app, ONE)["rows"], json!([]));
}

#[test]
fn empties_a_date_and_a_number_that_are_not_in_the_quote() {
    let app = app();
    answers(
        &app,
        json!({ "rows": [with(said(quote_of(ONE)), json!({ "expires": "2028-02-19", "number": "EX-1" }))] }),
    );
    let row = read_text(&app, ONE)["rows"][0].clone();
    assert_eq!(
        (
            &row["cert"]["expires"],
            &row["cert"]["number"],
            &row["cert"]["issued"],
            &row["check"]
        ),
        (
            &Value::Null,
            &Value::Null,
            &json!("2023-01-19"),
            &json!(true)
        )
    );
}

#[test]
fn reads_the_date_of_the_text_and_not_the_one_the_model_turned_it_into() {
    let app = app();
    let text = "MV Example One\nIAPP EX-7741 issued 03/04/2023 expires 19/01/2028";
    answers(
        &app,
        json!({ "rows": [with(said(quote_of(text)), json!({ "issued": "2023-03-04", "expires": "2028-01-19" }))] }),
    );
    let row = read_text(&app, text)["rows"][0].clone();
    assert_eq!(
        (
            &row["cert"]["issued"],
            &row["cert"]["expires"],
            &row["check"]
        ),
        (&json!("2023-04-03"), &json!("2028-01-19"), &json!(false))
    );
    let text = "MV Example One\nIAPP EX-7741 issued 03/04/2023 expires 2028-01-19";
    answers(
        &app,
        json!({ "rows": [with(said(quote_of(text)), json!({ "issued": "03/04/2023" }))] }),
    );
    let row = read_text(&app, text)["rows"][0].clone();
    assert_eq!(
        (&row["cert"]["issued"], &row["check"]),
        (&json!("2023-04-03"), &json!(true))
    );
}

#[test]
fn marks_a_kind_or_form_the_text_does_not_say() {
    let app = app();
    answers(
        &app,
        json!({ "rows": [with(said(quote_of(ONE)), json!({ "kind": "class" })), with(said(quote_of(ONE)), json!({ "form": "interim" }))] }),
    );
    let rows = read_text(&app, ONE)["rows"].clone();
    assert_eq!(
        (
            &rows[0]["check"],
            &rows[1]["check"],
            &rows[1]["cert"]["form"]
        ),
        (&json!(true), &json!(true), &json!("full"))
    );
}

#[test]
fn finds_the_ship_by_number_then_name() {
    let app = app();
    vessel(&app, 1, "Example One", Some("9074729"));
    vessel(&app, 2, "Example Two", None);
    vessel(&app, 3, "Twin", None);
    vessel(&app, 4, "TWIN", None);
    let line = "IAPP EX-7741 expires 2028-01-19";
    let text = format!("Renamed IMO 9074729\nm/v EXAMPLE TWO\nTwin\nBrand New\nM/T Other\n{line}");
    let row = |vessel: &str, imo: &str| {
        with(
            said(line),
            json!({ "vessel": vessel, "imo": imo, "issued": "" }),
        )
    };
    answers(
        &app,
        json!({ "rows": [row("Renamed", "9074729"), row("m/v EXAMPLE TWO", ""), row("Twin", ""), row("Brand New", ""), row("Made Up", ""), row("M/T Other", "1234567")] }),
    );
    let rows = read_text(&app, &text)["rows"].clone();
    let seen = |i: usize| {
        (
            rows[i]["vessel"].clone(),
            rows[i]["new_vessel"].clone(),
            rows[i]["check"].clone(),
        )
    };
    assert_eq!(seen(0), (json!(1), Value::Null, json!(false)));
    assert_eq!(seen(1), (json!(2), Value::Null, json!(false)));
    assert_eq!(seen(2), (Value::Null, Value::Null, json!(true)));
    assert_eq!(seen(3), (Value::Null, json!("Brand New"), json!(false)));
    assert_eq!(seen(4), (Value::Null, Value::Null, json!(true)));
    assert_eq!(
        (&rows[5]["new_vessel"], &rows[5]["check"]),
        (&json!("Other"), &json!(true))
    );
    let given = read(&app, json!({ "text": line, "vessel": 2 }));
    assert_eq!(given["rows"][0]["vessel"], 2, "{given}");
}

#[test]
fn tells_new_versions_from_what_is_there() {
    let app = app();
    vessel(&app, 1, "Example One", None);
    cert(&app, 10, Some(1), "iapp", "EX-7741", Some("2028-01-19"));
    cert(&app, 11, None, "doc", "C-1", Some("2028-05-01"));
    let row = |kind: &str, number: &str, expires: &str, company: bool| json!({ "type": "cert", "vessel": if company { None } else { Some(1) }, "company": company, "cert": { "kind": kind, "number": number, "expires": expires } });
    let rows = [
        row("iapp", "ex 7741", "2028-01-19", false),
        row("iapp", "EX-8", "2033-01-19", false),
        row("iapp", "EX-9", "2023-01-19", false),
        row("doc", "C-1", "2028-05-01", true),
        row("load_line", "L-1", "2028-05-01", false),
        row("load_line", "L-2", "2033-05-01", false),
    ];
    let c = app.db().unwrap();
    let got = reader::check(&c, &app.env().texts, "ko", &rows).unwrap();
    assert_eq!(
        got.iter()
            .map(|r| r["status"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["same", "version", "older", "same", "new", "version"]
    );
}

#[test]
fn finds_a_ship_again_that_was_added_since() {
    let app = app();
    vessel(&app, 5, "Brand New", None);
    let rows = [
        json!({ "type": "port", "vessel": null, "new_vessel": "M/V Brand new", "port": { "port": "울산", "arrive": "2027-03-04", "depart": "2027-03-05" } }),
        json!({ "type": "cert", "vessel": 99, "vessel_name": "Gone", "cert": {} }),
    ];
    let got = reader::check(&app.db().unwrap(), &app.env().texts, "ko", &rows).unwrap();
    assert_eq!(
        (&got[0]["vessel"], &got[0]["new_vessel"], &got[1]["vessel"]),
        (&json!(5), &Value::Null, &Value::Null)
    );
}

#[test]
fn fills_the_month_and_year_of_a_call() {
    let app = app();
    vessel(&app, 1, "Example One", None);
    let (year, next) = (today().year(), today().year() + 1);
    let port = |quote: &str, port: &str, arrive: &str, depart: &str| json!({ "type": "port", "quotes": [quote], "vessel": "Example One", "port": port, "arrive": arrive, "depart": depart });
    let read_one = |text: &str, row: Value| {
        answers(&app, json!({ "rows": [row] }));
        let r = read_text(&app, text)["rows"][0].clone();
        (
            r["port"]["arrive"].clone(),
            r["port"]["depart"].clone(),
            r["check"].clone(),
        )
    };
    let text = format!("Example One, schedule sent 20 Dec {year}\nUlsan ETA 30 / ETD 02");
    assert_eq!(
        read_one(&text, port("Ulsan ETA 30 / ETD 02", "Ulsan", "30", "02")),
        (
            json!(format!("{year}-12-30")),
            json!(format!("{next}-01-02")),
            json!(true)
        )
    );
    let text = format!("Example One\n{next}년 3월\n울산 ETA 04 / ETD 05");
    assert_eq!(
        read_one(
            &text,
            port("울산 ETA 04 / ETD 05", "울산", "ETA 04", "ETD 05")
        ),
        (
            json!(format!("{next}-03-04")),
            json!(format!("{next}-03-05")),
            json!(true)
        )
    );
    let soon = ahead(20);
    let text = format!(
        "Example One 부산 {}월 {}일부터 2일간",
        soon.month(),
        soon.day()
    );
    let arrive = format!("{}월 {}일", soon.month(), soon.day());
    assert_eq!(
        read_one(&text, port(&text, "부산", &arrive, "")),
        (
            json!(soon.to_string()),
            json!(ahead(21).to_string()),
            json!(true)
        )
    );
    let text = "Example One Busan 2027-01-14 to 2027-01-16";
    assert_eq!(
        read_one(text, port(text, "Busan", "2027-01-14", "2027-01-16")),
        (json!("2027-01-14"), json!("2027-01-16"), json!(false))
    );
    assert_eq!(
        read_one(text, port(text, "Busan", "2027-01-16", "2027-01-14")),
        (json!("2027-01-16"), Value::Null, json!(true))
    );
}

fn booking(app: &App, id: i64, vessel: i64) {
    sql(
        app,
        &format!(
            "INSERT INTO bookings (id, created_at, updated_at, vessel_id, status, office, attend) VALUES ({id}, '', '', {vessel}, 'requested', '부산 지부', '2027-01-21')"
        ),
    );
}

#[test]
fn puts_a_reply_on_its_request() {
    let app = app();
    vessel(&app, 1, "Example One", None);
    vessel(&app, 2, "Example Two", None);
    booking(&app, 5, 1);
    booking(&app, 6, 2);
    let text = "Example One: 2027-01-22부터 2일간 오후 3시에 울산 지부에서 입회합니다. 확정입니다.";
    let reply = json!({ "type": "reply", "quotes": [text], "vessel": "Example One", "booking": 2, "office": "울산 지부", "attend": "2027-01-22", "time": "3시", "status": "ongoing" });
    answer_by(&app, move |input| {
        assert_eq!(input["bookings"][1]["vessel"], "Example One");
        Ok(
            json!({ "rows": [reply.clone(), with(reply.clone(), json!({ "booking": 1 })), with(reply.clone(), json!({ "booking": 9, "time": "4시" }))] }),
        )
    });
    let look = read_text(&app, text);
    let row = &look["rows"][0];
    assert_eq!(
        row["reply"],
        json!({ "booking": 5, "office": "울산 지부", "attend": "2027-01-22", "attend_end": "2027-01-23", "time": "15:00", "status": "ongoing",
            "before": { "office": "부산 지부", "attend": "2027-01-21", "attend_end": null, "time": null, "status": "requested" } })
    );
    assert_eq!(
        (&row["status"], &row["check"], &row["vessel"]),
        (&json!("change"), &json!(false), &json!(1))
    );
    // The request of another ship, and one that is not in the list.
    assert_eq!(
        (
            &look["rows"][1]["reply"]["booking"],
            &look["rows"][1]["check"]
        ),
        (&Value::Null, &json!(true))
    );
    assert_eq!(
        (
            &look["rows"][2]["reply"]["booking"],
            &look["rows"][2]["reply"]["time"]
        ),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(
        look["bookings"][0],
        json!({ "id": 6, "vessel_name": "Example Two", "attend": "2027-01-21" })
    );
}

#[test]
fn leaves_a_time_empty_that_cannot_be_told() {
    let app = app();
    vessel(&app, 1, "Example One", None);
    booking(&app, 5, 1);
    let text = "Example One 2027-01-22 3시 입회";
    answers(
        &app,
        json!({ "rows": [{ "type": "reply", "quotes": [text], "vessel": "Example One", "booking": 1, "attend": "2027-01-22", "time": "3시" }] }),
    );
    let row = read_text(&app, text)["rows"][0].clone();
    assert_eq!(
        (&row["reply"]["time"], &row["check"]),
        (&Value::Null, &json!(true))
    );
}

#[test]
fn puts_a_survey_on_the_item_whose_window_holds_it() {
    let app = app();
    vessel(&app, 1, "Example One", None);
    cert(&app, 10, Some(1), "load_line", "", Some("2028-06-15"));
    sql(
        &app,
        "INSERT INTO items (id, created_at, updated_at, vessel_id, cert_id, kind, nth, opens, base, due, handled) VALUES
         (20, '', '', 1, 10, 'annual', 1, '2024-03-15', '2024-06-15', '2024-09-15', 'norecord'),
         (21, '', '', 1, 10, 'annual', 2, '2025-03-15', '2025-06-15', '2025-09-15', 'open')",
    );
    let text = "Example One Load Line annual survey 2 June 2025";
    let done = json!({ "type": "done", "quotes": [text], "vessel": "Example One", "kind": "load_line", "survey": "annual", "nth": 0, "done_on": "2 June 2025" });
    answers(&app, json!({ "rows": [done] }));
    let row = read_text(&app, text)["rows"][0].clone();
    assert_eq!(
        (&row["item"], &row["done_on"], &row["status"], &row["check"]),
        (
            &json!(21),
            &json!("2025-06-02"),
            &json!("new"),
            &json!(false)
        )
    );
    assert_eq!(
        (
            row["items"].as_array().unwrap().len(),
            &row["items"][1]["name"],
            &row["items"][1]["cert_name"]
        ),
        (2, &json!("2차 연차 검사"), &json!("만재흘수선"))
    );
    sql(
        &app,
        "UPDATE items SET handled = 'done', done_on = '2025-06-02' WHERE id = 21",
    );
    assert_eq!(read_text(&app, text)["rows"][0]["status"], "same");
}

#[test]
fn reads_long_text_in_five_parts_and_says_how_far() {
    let app = app();
    let line = "가나다라마바사아자차카타파하 0123456789 abcdefghij\n";
    let text = line.repeat(130_000 / line.chars().count());
    answer_by(&app, |input| {
        let n: usize = input["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["text"].as_str().unwrap().chars().count())
            .sum();
        assert!(
            n <= 20_000
                && input["parts"][0]["text"]
                    .as_str()
                    .unwrap()
                    .starts_with('가')
        );
        Ok(json!({ "rows": [] }))
    });
    let look = read_text(&app, &text);
    assert_eq!((&look["of"], &look["done"]), (&json!(5), &json!(5)));
    let cut = look["cut"].as_u64().unwrap();
    assert!((99_000..=100_000).contains(&cut), "{cut}");
    assert_eq!(read_text(&app, &"가".repeat(20_001))["of"], 2);
}

#[test]
fn shows_two_hundred_rows_and_no_row_twice() {
    let app = app();
    let text: String = (0..260)
        .map(|n| format!("IAPP EX-{n:04} expires 2028-01-19\n"))
        .collect();
    answer_by(&app, |input| {
        let rows = input["parts"][0]["text"]
            .as_str()
            .unwrap()
            .lines()
            .map(|l| {
                with(
                    said(l),
                    json!({ "vessel": "", "issued": "", "number": l.split(' ').nth(1) }),
                )
            });
        Ok(json!({ "rows": rows.clone().chain(rows).collect::<Vec<_>>() }))
    });
    let look = read_text(&app, &text);
    assert_eq!(
        (look["rows"].as_array().unwrap().len(), &look["many"]),
        (200, &json!(true))
    );
    let short: String = text.lines().take(3).map(|l| format!("{l}\n")).collect();
    assert_eq!(read_text(&app, &short)["rows"].as_array().unwrap().len(), 3);
}

#[test]
fn reads_only_the_failed_part_by_rules() {
    let app = app();
    let filler = "글\n".repeat(9_990);
    let text =
        format!("IAPP EX-0001 expires 2028-01-19\n{filler}IAPP EX-0002 expires 2029-01-19\n");
    answer_by(&app, |input| {
        let part = input["parts"][0]["text"].as_str().unwrap();
        if part.contains("EX-0002") {
            Err("no answer".into())
        } else {
            Ok(
                json!({ "rows": [with(said("IAPP EX-0001 expires 2028-01-19"), json!({ "vessel": "", "issued": "", "number": "EX-0001", "issuer": "" }))] }),
            )
        }
    });
    let look = read_text(&app, &text);
    assert_eq!((&look["by"], &look["of"]), (&json!("rules"), &json!(2)));
    let rows = look["rows"].as_array().unwrap();
    assert_eq!(
        rows.iter()
            .map(|r| r["cert"]["number"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["EX-0001", "EX-0002"]
    );
    assert!(rows.iter().all(|r| r["check"] == true));
}

#[test]
fn asks_nothing_more_after_the_stop() {
    let app = app();
    let calls = Arc::new(AtomicUsize::new(0));
    let (seen, (go, wait_go)) = (calls.clone(), std::sync::mpsc::channel::<()>());
    let gate = std::sync::Mutex::new(wait_go);
    answer_by(&app, move |_| {
        seen.fetch_add(1, Ordering::SeqCst);
        let _ = gate.lock().unwrap().recv_timeout(Duration::from_secs(5));
        Ok(json!({ "rows": [] }))
    });
    let job = reader::start(&app, &json!({ "text": "글\n".repeat(30_000) })).unwrap();
    while calls.load(Ordering::SeqCst) == 0 {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(reader::look(&app, &job).unwrap()["state"], "working");
    reader::stop(&app, &job).unwrap();
    go.send(()).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(
        (
            reader::look(&app, &job).unwrap()["state"].clone(),
            calls.load(Ordering::SeqCst)
        ),
        (json!("stopped"), 1)
    );
    assert_eq!(
        reader::look(&app, &json!({ "job": "none" })).unwrap_err().1,
        "error.gone"
    );
}

#[test]
fn starts_only_with_something_to_read() {
    let app = app();
    let fails = |args: Value| reader::start(&app, &args).unwrap_err().1;
    assert_eq!(fails(json!({ "text": " ", "files": [] })), "error.nothing");
    assert_eq!(
        fails(json!({ "files": [{ "path": "../x", "name": "x" }] })),
        "error.file"
    );
    assert_eq!(
        fails(json!({ "files": vec![json!({ "path": "x" }); 21] })),
        "bad.file_many"
    );
}

// ---------- without the model ----------

fn certs_of(look: &Value) -> Vec<(String, String, String, String)> {
    let text = |v: &Value| v.as_str().unwrap_or("-").to_string();
    let rows = look["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["type"] == "cert");
    rows.map(|r| {
        (
            text(&r["cert"]["kind"]),
            text(&r["cert"]["number"]),
            text(&r["cert"]["issued"]),
            text(&r["cert"]["expires"]),
        )
    })
    .collect()
}

fn row4(a: &str, b: &str, c: &str, d: &str) -> (String, String, String, String) {
    (a.into(), b.into(), c.into(), d.into())
}

#[test]
fn reads_a_certificate_by_rules() {
    let app = app();
    vessel(&app, 1, "Example One", None);
    let look = read_text(
        &app,
        "INTERNATIONAL LOAD LINE CERTIFICATE\nCertificate No. EX-30942\nName of ship: EXAMPLE ONE\nIMO Number: 9074729\nThis certificate is valid until 15 June 2029\nIssued at Busan\nDate of issue: 2 April 2024\nIssued by: Example Register\n\nENDORSEMENT FOR ANNUAL SURVEYS\n1st annual survey: 2 June 2025",
    );
    assert_eq!(look["by"], "rules");
    assert_eq!(
        certs_of(&look),
        [row4("load_line", "EX-30942", "2024-04-02", "2029-06-15")],
        "{look}"
    );
    let rows = look["rows"].as_array().unwrap();
    assert_eq!(
        (
            &rows[0]["vessel"],
            &rows[0]["cert"]["issuer"],
            &rows[0]["check"]
        ),
        (&json!(1), &json!("Example Register"), &json!(true))
    );
    let done = rows.iter().find(|r| r["type"] == "done").unwrap();
    assert_eq!(
        (&done["done_on"], &done["survey"]),
        (
            &json!("2025-06-02"),
            &json!({ "cert": "load_line", "kind": "annual", "nth": 1 })
        )
    );
}

#[test]
fn reads_a_list_of_certificates_by_rules() {
    let app = app();
    let look = read_text(
        &app,
        "선명: 보기 1호\n증서,번호,발급일,만료일\n선급 증서,EX-10542,2024-04-02,2029-06-15\n만재흘수선,EX-10942,2024-04-02,2029-06-15\nIOPP\tEX-10442\t02.04.2024\t15.06.2029\n국제톤수,EX-10742,2024-04-02,\n안전관리증서 번호 EX-55 만료 2028년 3월 1일",
    );
    assert_eq!(
        certs_of(&look),
        [
            row4("class", "EX-10542", "2024-04-02", "2029-06-15"),
            row4("load_line", "EX-10942", "2024-04-02", "2029-06-15"),
            row4("iopp", "EX-10442", "2024-04-02", "2029-06-15"),
            row4("tonnage", "EX-10742", "2024-04-02", "-"),
            row4("smc", "EX-55", "-", "2028-03-01")
        ],
        "{look:#}"
    );
    assert!(
        look["rows"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["new_vessel"] == "보기 1호" && r["check"] == true)
    );
}

#[test]
fn reads_tables_by_the_names_of_their_columns() {
    let app = app();
    let look = read_text(
        &app,
        "Expiry,Vessel,Certificate,Certificate No,Issued by,Issue date\n15/06/2029,Example One,Load Line,EX-1,\"Register, North\",02/04/2024\n01/03/2028,Example Two,Crane book,55,,\n,,,,,\nVessel\tPort\tETA\tETD\nExample Two\tUlsan\t2027-03-04\t2027-03-05",
    );
    assert_eq!(
        certs_of(&look),
        [
            row4("load_line", "EX-1", "2024-04-02", "2029-06-15"),
            row4("other", "55", "-", "2028-03-01")
        ],
        "{look:#}"
    );
    let rows = &look["rows"];
    assert_eq!(
        (&rows[0]["new_vessel"], &rows[0]["cert"]["issuer"]),
        (&json!("Example One"), &json!("Register, North"))
    );
    assert_eq!(
        (&rows[1]["new_vessel"], &rows[1]["cert"]["custom"]),
        (&json!("Example Two"), &json!("Crane book"))
    );
    assert_eq!(
        (&rows[2]["new_vessel"], &rows[2]["port"]),
        (
            &json!("Example Two"),
            &json!({ "port": "Ulsan", "arrive": "2027-03-04", "depart": "2027-03-05" })
        )
    );
}

#[test]
fn reads_mail_and_other_languages_by_rules() {
    let app = app();
    for (text, want) in [
        (
            "Certificates of MV Example One as of 1 March 2026.\n\nSafety Management Certificate, valid until 30 Nov 2027\nISSC expires 30-NOV-2027 (No. S-2231)\n\nBest regards,\n1 March 2026",
            vec![
                row4("smc", "-", "-", "2027-11-30"),
                row4("issc", "S-2231", "-", "2027-11-30"),
            ],
        ),
        (
            "船名: 見本丸\n満載喫水線証書 番号 A-123 発行日 2024年4月2日 有効期限 2029年6月15日\n安全管理証書 有効期限 2028年3月1日",
            vec![
                row4("load_line", "A-123", "2024-04-02", "2029-06-15"),
                row4("smc", "-", "-", "2028-03-01"),
            ],
        ),
        (
            "Certificado de líneas de carga n.º 334-A, expedido el 2 de abril de 2024, caduca el 15 de junio de 2029",
            vec![row4("load_line", "334-A", "2024-04-02", "2029-06-15")],
        ),
        (
            "만재흘수선 증서 (No. L-77)\n유효기간: 2024.04.02 ~ 2029.06.15",
            vec![row4("load_line", "L-77", "2024-04-02", "2029-06-15")],
        ),
        (
            "만재흘수선 증서 No. L-77\n2024.04.02 ~ 2029.06.15",
            vec![row4("load_line", "L-77", "2024-04-02", "2029-06-15")],
        ),
        (
            "| 증서 | 만료 |\n|---|---|\n| 선급 | 2029-06-15 |",
            vec![row4("class", "-", "-", "2029-06-15")],
        ),
        (
            "The invoice of 3 March 2026 for USD 1,200 is due 30 March 2026. Thanks.",
            vec![],
        ),
    ] {
        let look = read_text(&app, text);
        assert_eq!(certs_of(&look), want, "{text}");
        assert_eq!(look["rows"].as_array().unwrap().len(), want.len(), "{text}");
    }
}

#[test]
fn a_later_call_does_not_move_an_earlier_one_by_a_year() {
    let app = app();
    let (a, b, c) = (ahead(20), ahead(22), ahead(40));
    let text = format!(
        "1. Ulsan ETA {} ETD {}\nBusan {c}",
        a.format("%-d %b"),
        b.format("%-d %b")
    );
    let row = read_text(&app, &text)["rows"][0].clone();
    assert_eq!(
        row["port"],
        json!({ "port": "Ulsan", "arrive": a.to_string(), "depart": b.to_string() })
    );
}

#[test]
fn reads_calls_by_rules() {
    let app = app();
    vessel(&app, 1, "보기 1호", None);
    let look = read_text(
        &app,
        "싱가포르, 2027-01-14, 2027-01-16\n보기 1호, 부산, 2027-02-19, 2027-02-22\n안녕하세요, 반갑습니다\nRotterdam ETA 24 Apr 2027 / ETD 27 Apr 2027",
    );
    let rows = look["rows"].as_array().unwrap();
    let port = |i: usize| rows[i]["port"].clone();
    assert_eq!(rows.len(), 3, "{look:#}");
    assert_eq!(
        port(0),
        json!({ "port": "싱가포르", "arrive": "2027-01-14", "depart": "2027-01-16" })
    );
    assert_eq!(
        (port(1), &rows[1]["vessel"]),
        (
            json!({ "port": "부산", "arrive": "2027-02-19", "depart": "2027-02-22" }),
            &json!(1)
        )
    );
    assert_eq!(
        port(2),
        json!({ "port": "Rotterdam", "arrive": "2027-04-24", "depart": "2027-04-27" })
    );
}

#[test]
fn reads_a_reply_by_rules_and_leaves_the_request_open() {
    let app = app();
    vessel(&app, 1, "보기 1호", None);
    booking(&app, 5, 1);
    let look = read_text(
        &app,
        "안녕하세요. 울산 지부입니다.\n2027-01-22 10:00에 검사원이 입회합니다.",
    );
    let row = &look["rows"][0];
    assert_eq!(
        (
            &row["type"],
            &row["reply"]["office"],
            &row["reply"]["attend"],
            &row["reply"]["time"],
            &row["reply"]["booking"]
        ),
        (
            &json!("reply"),
            &json!("울산 지부"),
            &json!("2027-01-22"),
            &json!("10:00"),
            &Value::Null
        )
    );
    assert_eq!(look["bookings"].as_array().unwrap().len(), 1);
}

/// Two certificates of a ship nobody entered, one with a day that is none, and calls of which one is not settled.
const LEFT_OUT: &str = "Ship: Example Nine, container, B Class, GT 54,120\nLoad Line Certificate No. EX-1 valid until 15 June 2029\nIOPP Certificate No. EX-2 expires 31 Feb 2028\n부산 2027/3/1-3/3, 여수는 미정";

fn whys(row: &Value) -> Vec<(&str, &str)> {
    let list = row["why"].as_array().unwrap();
    list.iter()
        .map(|w| (w["field"].as_str().unwrap(), w["why"].as_str().unwrap()))
        .collect()
}

#[test]
fn leaves_nothing_out_silently_by_rules() {
    let look = read_text(&app(), LEFT_OUT);
    let rows = look["rows"].as_array().unwrap();
    assert_eq!(
        certs_of(&look),
        [
            row4("load_line", "EX-1", "-", "2029-06-15"),
            row4("iopp", "EX-2", "-", "-")
        ],
        "{look:#}"
    );
    assert!(whys(&rows[1]).contains(&("expires", "unread")), "{look:#}");
    assert_eq!(
        rows[2]["port"],
        json!({ "port": "부산", "arrive": "2027-03-01", "depart": "2027-03-03" }),
        "{look:#}"
    );
    assert_eq!(look["unread"], json!(["여수는 미정"]), "{look:#}");
    for r in rows {
        assert_eq!(
            r["ship"],
            json!({ "imo": null, "kind": "container", "class": "B Class", "flag": null, "gt": 54120 }),
            "{look:#}"
        );
    }
}

#[test]
fn leaves_nothing_out_silently_with_the_model() {
    let app = app();
    let ship = json!({ "vessel": "Example Nine", "ship_kind": "container", "class": "B Class", "gt": "54,120" });
    let row = |more: Value| with(ship.clone(), more);
    answers(
        &app,
        json!({ "rows": [
            row(json!({ "type": "cert", "quotes": ["Load Line Certificate No. EX-1 valid until 15 June 2029"], "kind": "load_line", "form": "full", "number": "EX-1", "expires": "15 June 2029" })),
            row(json!({ "type": "cert", "quotes": ["IOPP Certificate No. EX-2 expires 31 Feb 2028"], "kind": "iopp", "form": "full", "expires": "31 Feb 2028" })),
            row(json!({ "type": "port", "quotes": ["부산 2027/3/1-3/3"], "port": "부산", "arrive": "2027/3/1", "depart": "3/3" })),
        ] }),
    );
    let look = read_text(&app, LEFT_OUT);
    let rows = look["rows"].as_array().unwrap();
    assert_eq!((&look["by"], rows.len()), (&json!("model"), 3), "{look:#}");
    assert_eq!(rows[0]["check"], false);
    assert_eq!(
        (&rows[1]["cert"]["expires"], whys(&rows[1])),
        (&Value::Null, vec![("expires", "unread")])
    );
    assert_eq!(
        rows[2]["port"],
        json!({ "port": "부산", "arrive": "2027-03-01", "depart": "2027-03-03" })
    );
    assert_eq!(
        rows[2]["ship"],
        json!({ "imo": null, "kind": "container", "class": "B Class", "flag": null, "gt": 54120 })
    );
    assert_eq!(look["unread"], json!(["여수는 미정"]));
}

#[test]
fn rules_read_a_ship_from_the_line_of_its_certificate() {
    let look = read_text(
        &app(),
        "M/V Example Nine, container, B Class, GT 54,120. Class certificate No. BC-2210 issued 2022-02-12 expires 2027-02-11.",
    );
    assert_eq!(
        look["rows"][0]["ship"],
        json!({ "imo": null, "kind": "container", "class": "B Class", "flag": null, "gt": 54120 }),
        "{look:#}"
    );
}

#[test]
fn a_class_that_is_only_listed_is_found_when_the_model_leaves_it_out() {
    let app = app();
    let read = |ship: &str| {
        answers(
            &app,
            json!({ "rows": [with(json!({ "vessel": "Example Nine", "ship_kind": "container", "class": "", "gt": "54,120" }), json!({ "type": "cert",
                "quotes": ["Load Line Certificate No. EX-1 valid until 15 June 2029"], "kind": "load_line", "form": "full", "number": "EX-1", "expires": "15 June 2029" }))] }),
        );
        let text = format!("{ship}\nLoad Line Certificate No. EX-1 valid until 15 June 2029");
        read_text(&app, &text)["rows"][0].clone()
    };
    let row = read("Ship: Example Nine, container, B Class, GT 54,120");
    assert_eq!(row["ship"]["class"], "B Class", "{row:#}");
    assert_eq!(whys(&row), [("class", "unsure")]);
    let row =
        read("Other Eight, bulk carrier, C Class\nExample Nine, container, B Class, GT 54,120");
    assert_eq!(row["ship"]["class"], "B Class", "{row:#}");
    let row = read("Example Nine, container, GT 54,120\nOther Eight, bulk carrier, C Class");
    assert_eq!(row["ship"]["class"], Value::Null, "{row:#}");
    for line in [
        "M/V Example Nine, container, B Class, GT 54,120. Class certificate BC-2210 issued 2022-02-12 expires 2027-02-11.",
        "Example Nine (container, B Class, GT 54,120) IOPP certificate OP-5 issued 2024-01-10 by C Class, expires 2029-01-09",
        "Example Nine, container. B Class. GT 54,120. Class certificate BC-1 expires 2027-02-11",
        "Class certificate BC-1 of Example Nine, container, B Class, GT 54,120, expires 2027-02-11",
        "IOPP OP-5 of Other Eight, bulk carrier, C Class. Load line LL-1 of Example Nine, container, B Class",
    ] {
        let row = read(line);
        assert_eq!(row["ship"]["class"], "B Class", "{line}");
        assert_eq!(whys(&row), [("class", "unsure")], "{line}");
    }
    for line in [
        "Example Nine, container, GT 54,120. Class certificate BC-1, C Class, expires 2027-02-11",
        "Example Nine, container, issued by C Class, GT 54,120. Class certificate BC-1",
        "Example Nine, container, GT 54,120. Other Eight, bulk carrier, C Class. IOPP certificate OP-5",
        "IOPP | Example Nine | C Class | 2029-01-09",
        "Example Nine, container, in class, GT 54,120. Class certificate BC-1",
    ] {
        assert_eq!(read(line)["ship"]["class"], Value::Null, "{line}");
    }
    let row = read("Ship: Example Nine, container, Ice Class, GT 54,120");
    assert_eq!(row["ship"]["class"], Value::Null, "{row:#}");
    assert_eq!(row["check"], false);
}

// ---------- letters, lists, reasons ----------

fn facts() -> Value {
    json!({ "vessel": { "name": "보기 1호", "imo": "9074729", "kind": "bulk", "class": "예시 선급", "flag": null, "note": "비밀 메모" }, "company": "예시 해운",
        "items": [{ "cert_kind": "load_line", "custom": null, "kind": "annual", "nth": 3, "name": null, "opens": "2027-03-15", "due": "2027-09-15" }],
        "office": "부산 지부", "port": "부산", "arrive": "2027-04-01", "depart": "2027-04-03", "attend": "2027-04-02", "attend_end": null, "time": "10:00", "note": "" })
}

#[test]
fn writes_the_letter_from_fixed_words() {
    let app = app();
    let got = writer::letter(&app, &facts(), "ko");
    assert_eq!(
        (&got["subject"], &got["by"]),
        (&json!("[보기 1호] 검사 신청"), &json!("rules"))
    );
    let body = got["body"].as_str().unwrap();
    assert!(body.contains("- 만재흘수선 3차 연차 검사 (기간 2027-03-15 ~ 2027-09-15)\n\n지부: 부산 지부\n항구: 부산\n정박: 2027-04-01 ~ 2027-04-03\n바라는 입회일: 2027-04-02\n시각: 10:00\n\n고맙습니다."), "{body}");
    assert!(!body.contains("비밀 메모") && !body.contains("기국"));
    let company = writer::letter(&app, &with(facts(), json!({ "vessel": null })), "ko");
    assert_eq!(company["subject"], "[예시 해운] 검사 신청");
    writer::letter(&app, &json!({}), "xx");
}

#[test]
fn takes_a_letter_only_when_the_facts_bear_it_out() {
    let app = app();
    let good = "Dear Sirs,\nwe request the load line annual survey 3 of 보기 1호 (IMO 9074729), window 2027-03-15 to 15 September 2027, on 2 April 2027 at 10:00.\n1. Load line\nBest regards";
    let by = |body: &str| {
        answers(
            &app,
            json!({ "subject": "[보기 1호] Survey request", "body": body }),
        );
        writer::letter(&app, &facts(), "ko")["by"].clone()
    };
    assert_eq!(by(good), "model");
    for fine in ["Monsieur l'inspecteur", "검사원 성함을 알려 주십시오"] {
        assert_eq!(by(&format!("{good}\n{fine}")), "model", "{fine}");
    }
    for bad in [
        "on 2027-04-05",
        "by 5 April",
        "ref. 4471",
        "for USD",
        "[Your name]",
        "mail a@b.example",
        "for $",
        "10 만원",
    ] {
        assert_eq!(by(&format!("{good}\n{bad}")), "rules", "{bad}");
    }
    assert_eq!(by(""), "rules");
    answer_by(&app, |input| {
        assert!(!input.to_string().contains("비밀 메모"));
        Err("no answer".into())
    });
    writer::letter(&app, &facts(), "en");
}

#[test]
fn lists_what_to_prepare() {
    let app = app();
    let lines = |kind: &str, cert: &str| {
        let got = writer::prep(
            &app,
            &json!({ "vessel": null, "items": [{ "kind": kind, "cert_kind": cert }] }),
        );
        assert_eq!(got["by"], "rules");
        got["lines"].as_array().unwrap().len()
    };
    assert_eq!(
        [
            lines("annual", "class"),
            lines("intermediate", "class"),
            lines("audit_mid", "smc"),
            lines("periodical", "safety_radio"),
            lines("renewal", "bunker"),
            lines("other", "")
        ],
        [7, 10, 9, 7, 4, 4]
    );
    answers(
        &app,
        json!({ "lines": ["- 통로 치우기", "통로 치우기", "조명 켜기", "2029-01-01까지 끝내기", "기록 모으기", ""] }),
    );
    let got = writer::prep(&app, &facts());
    assert_eq!(
        (&got["by"], &got["lines"]),
        (
            &json!("model"),
            &json!([{ "text": "통로 치우기", "done": false }, { "text": "조명 켜기", "done": false }, { "text": "기록 모으기", "done": false }])
        )
    );
    answers(&app, json!({ "lines": ["하나"] }));
    assert_eq!(writer::prep(&app, &facts())["by"], "rules");
}

#[test]
fn takes_only_a_port_and_a_reason_that_are_there() {
    let app = app();
    let item = json!({ "cert_name": "만재흘수선", "name": "3차 연차 검사" });
    let port = |id: i64, name: &str, a: &str, d: &str, can: usize, miss: usize| json!({ "id": id, "port": name, "arrive": a, "depart": d, "can": vec![item.clone(); can], "miss": vec![item.clone(); miss] });
    let plan = json!({ "pick": 1, "ports": [port(1, "싱가포르", "2027-01-14", "2027-01-16", 2, 0), port(2, "부산", "2027-02-19", "2027-02-22", 1, 0), port(3, "울산", "2027-04-24", "2027-04-27", 0, 2)] });
    let say = |n: i64, why: &str| {
        answers(&app, json!({ "n": n, "why": why }));
        writer::advise(&app, &plan, "겨울 바다")
    };
    let fixed = "싱가포르에 들르는 2027-01-14 ~ 2027-01-16에 2건을 함께 받을 수 있어요. 그 전에 때를 놓치는 검사가 없어요.";
    assert_eq!(
        say(2, "2월 19일에 3일 동안 있어요."),
        json!({ "port": 2, "why": "2월 19일에 3일 동안 있어요.", "by": "model" })
    );
    assert_eq!(
        say(1, "2027-05-01 전에 끝나요."),
        json!({ "port": 1, "why": fixed, "by": "model" })
    );
    assert_eq!(say(1, "900달러를 아껴요.")["why"], fixed);
    for n in [0, 3, 9, -1] {
        assert_eq!(
            say(n, "좋아요."),
            json!({ "port": 1, "why": fixed, "by": "rules" }),
            "{n}"
        );
    }
    answer_by(&app, |_| Err("no answer".into()));
    let last = writer::advise(&app, &with(plan.clone(), json!({ "pick": 2 })), "");
    assert!(
        last["why"]
            .as_str()
            .unwrap()
            .ends_with("이 항구보다 늦으면 놓치는 검사가 생겨요."),
        "{last}"
    );
    assert_eq!(
        writer::advise(&app, &json!({ "pick": null, "ports": [] }), "")["port"],
        Value::Null
    );
}

// ---------- files in and out ----------

#[test]
fn keeps_paths_inside_the_data_folder() {
    let app = app();
    let dir = folder(&app);
    let outside = dir.with_extension("secret");
    std::fs::write(&outside, "s").unwrap();
    let file = drop_file(&app, "../../증서 1.pdf", b"abc");
    assert_eq!(
        (&file["name"], &file["size"]),
        (&json!("증서 1.pdf"), &json!(3))
    );
    let inner = file["path"].as_str().unwrap();
    assert!(files::inside(&app, inner).is_ok());
    assert!(files::inside(&app, &dir.join(inner).to_string_lossy()).is_ok());
    let up = format!("../{}", outside.file_name().unwrap().to_string_lossy());
    for bad in [
        "",
        "..",
        ".",
        "drops",
        "nothing.pdf",
        "class_surveys.sqlite",
        "a\0b",
        &up,
        &outside.to_string_lossy(),
    ] {
        assert_eq!(
            files::inside(&app, bad).unwrap_err().1,
            "error.file",
            "{bad}"
        );
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, dir.join("drops/link.pdf")).unwrap();
        assert!(files::inside(&app, "drops/link.pdf").is_err());
    }
    std::fs::remove_file(outside).unwrap();
}

#[test]
fn makes_file_names_safe() {
    for (name, safe) in [
        ("a/b\\c.pdf", "c.pdf"),
        ("..", "file"),
        ("", "file"),
        ("a:b?.pdf", "a_b_.pdf"),
        ("con.txt", "_con.txt"),
        ("LPT1", "_LPT1"),
        ("com\u{202e}fdp.exe", "comfdp.exe"),
        (" .숨김. ", "숨김"),
    ] {
        assert_eq!(files::safe_name(name), safe, "{name}");
    }
    let long = files::safe_name(&format!("{}.pdf", "가".repeat(300)));
    assert!(long.chars().count() == 120 && long.ends_with(".pdf"));
}

#[test]
fn refuses_files_that_are_too_big_or_broken() {
    let app = app();
    let fails = |data: &str| {
        files::put(&app, &json!({ "name": "a", "data": data }))
            .unwrap_err()
            .1
    };
    assert_eq!(
        (fails(""), fails("***")),
        ("error.file".into(), "error.file".into())
    );
    assert_eq!(
        fails(&"A".repeat((files::MAX as usize / 3 + 10) * 4)),
        "bad.file_big"
    );
    let file = std::fs::File::create(folder(&app).join("big.pdf")).unwrap();
    file.set_len(files::MAX + 1).unwrap();
    assert_eq!(
        files::keep(&app, "big.pdf", "big.pdf").unwrap_err().1,
        "bad.file_big"
    );
    let look = read(
        &app,
        json!({ "files": [{ "path": "big.pdf", "name": "big.pdf" }] }),
    );
    assert_eq!(look["note"], "bad.file_big");
}

#[test]
fn shows_only_pictures_and_sweeps_what_nobody_names() {
    let app = app();
    let page = drop_file(&app, "a.png", b"<svg onload=alert(1)>");
    assert!(files::view(&app, page["path"].as_str().unwrap()).is_err());
    let gif = drop_file(&app, "a.pdf", b"GIF89a...");
    assert!(
        files::view(&app, gif["path"].as_str().unwrap())
            .unwrap()
            .starts_with("data:image/gif;base64,")
    );
    let (one, size) = files::keep(&app, gif["path"].as_str().unwrap(), "a.gif").unwrap();
    let (two, _) = files::keep(&app, gif["path"].as_str().unwrap(), "a.gif").unwrap();
    assert!(one != two && size == 9);
    let out = files::out(&app, &one, "증서.gif").unwrap();
    assert!(out.starts_with("tmp/") && out.ends_with("/증서.gif"));
    files::sweep(&app, std::slice::from_ref(&one));
    assert!(
        files::inside(&app, &one).is_ok()
            && files::inside(&app, &two).is_err()
            && files::inside(&app, &out).is_ok()
    );
}

fn shown() -> Value {
    json!({ "id": 1, "vessel": 1, "vessel_name": "<b>보기</b> & \"1호\"", "name": "만재흘수선", "number": "=1+1", "issuer": "가, 나", "form": "full", "issued": "2024-04-02", "expires": "2029-06-15", "file_rows": [] })
}

#[test]
fn bundles_files_with_a_safe_list() {
    let app = app();
    let (a, _) = files::keep(
        &app,
        drop_file(&app, "x", b"one")["path"].as_str().unwrap(),
        "x",
    )
    .unwrap();
    let (b, _) = files::keep(
        &app,
        drop_file(&app, "x", b"two")["path"].as_str().unwrap(),
        "x",
    )
    .unwrap();
    let certs = [
        with(
            shown(),
            json!({ "file_rows": [{ "name": "증서 #1.pdf", "path": a }, { "name": "증서 #1.PDF", "path": b }] }),
        ),
        shown(),
        with(
            shown(),
            json!({ "vessel": null, "vessel_name": null, "form": "none", "expires": null, "file_rows": [{ "name": "gone.pdf", "path": "files/none/gone.pdf" }] }),
        ),
    ];
    let got = export::bundle(&app, &certs, "charterer", "<script>", "묶음/1").unwrap();
    assert_eq!(got["missing"], 2);
    let real = files::inside(&app, got["file"].as_str().unwrap()).unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(real).unwrap()).unwrap();
    let names: Vec<String> = zip.file_names().map(|n| n.unwrap().to_string()).collect();
    for name in [
        "files/증서 #1.pdf",
        "files/증서 #1 (2).PDF",
        "증서 목록.html",
        "증서 목록.csv",
    ] {
        assert!(names.contains(&name.to_string()), "{name}: {names:?}");
    }
    let mut html = String::new();
    zip.by_name("증서 목록.html")
        .unwrap()
        .read_to_string(&mut html)
        .unwrap();
    assert!(
        !html.contains("<script>")
            && !html.contains("<b>보기")
            && html.contains("&lt;b&gt;보기&lt;/b&gt; &amp; &quot;1호&quot;")
    );
    assert!(
        html.contains("href=\"files/%EC%A6%9D%EC%84%9C%20%231.pdf\"")
            && html.contains("파일 없음")
            && html.contains("만료 없음")
            && html.contains("용선주")
    );
}

#[test]
fn writes_csv_that_runs_no_formula() {
    let app = app();
    let row = with(
        shown(),
        json!({ "issuer": "가, \"나\"\n다", "vessel_name": "@x" }),
    );
    let got = export::csv(&app, &[row]).unwrap();
    let text = std::fs::read_to_string(files::inside(&app, got["file"].as_str().unwrap()).unwrap())
        .unwrap();
    assert!(
        text.starts_with("\u{feff}배,증서,형식,번호,발급처,발급일,만료일,파일\r\n"),
        "{text}"
    );
    assert!(
        text.ends_with(
            "'@x,만재흘수선,정식,'=1+1,\"가, \"\"나\"\"\n다\",2024-04-02,2029-06-15,0\r\n"
        ),
        "{text}"
    );
}
