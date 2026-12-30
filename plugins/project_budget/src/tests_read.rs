//! Reading: days, amounts, files, the model's answers, and the files made for the person.
use crate::app::App;
use crate::rpc::user;
use crate::{amounts, dates, table};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use calamine::{Data, Reader, Xlsx, open_workbook};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn year() -> (String, String) {
    dates::span(2026, 1)
}

#[test]
fn days_as_people_write_them() {
    let y = year();
    let read = |t: &str, lang: &str| dates::read(t, &y, None, lang);
    let day = |d: &str| (Some(d.to_string()), false);
    for (text, lang, want) in [
        ("2026-11-02", "ko", "2026-11-02"), ("2026.11.02.", "ko", "2026-11-02"), ("2026. 11. 2.(월)", "ko", "2026-11-02"), ("2026/11/2", "en", "2026-11-02"),
        ("20261102", "ko", "2026-11-02"), ("2026년 11월 2일", "ko", "2026-11-02"), ("11월 2일", "ko", "2026-11-02"), ("2026年11月2日", "ja", "2026-11-02"),
        ("令和8年3月1日", "ja", "2026-03-01"), ("26.11.02", "ko", "2026-11-02"), ("26-11-02", "ko", "2026-11-02"), ("02/11/26", "ko", "2002-11-26"),
        ("13/11/26", "fr", "2026-11-13"), ("11/13/26", "en", "2026-11-13"), ("Nov 2, 2026", "en", "2026-11-02"), ("2 Nov 2026", "en", "2026-11-02"),
        ("2 de noviembre de 2026", "es", "2026-11-02"), ("2 novembre 2026", "fr", "2026-11-02"), ("2 de novembro", "pt-BR", "2026-11-02"),
        ("03-01 00:10", "ko", "2026-03-01"), ("2026-11-02 23:59:59", "ko", "2026-11-02"), ("2026-11-02T00:10:00", "en", "2026-11-02"), ("오후 3:20 11/13", "ko", "2026-11-13"),
        ("２０２６／１１／０２", "ja", "2026-11-02"), ("03/03", "en", "2026-03-03"),
    ] {
        if text == "03-01 00:10" {
            assert_eq!(read(text, lang).0.as_deref(), Some(want), "{text}");
        } else {
            assert_eq!(read(text, lang), day(want), "{text}");
        }
    }
}

#[test]
fn days_that_do_not_exist_or_can_be_two() {
    let y = year();
    for text in ["2월 30일", "2026-02-29", "02-29", "2026-13-01", "사무용품", "1.5", "010-1234-5678", "2026-001"] {
        assert_eq!(dates::read(text, &y, None, "ko"), (None, true), "{text}");
    }
    assert_eq!(dates::read("2028-02-29", &y, None, "ko"), (Some("2028-02-29".into()), false));
    assert_eq!(dates::read("02-29", &dates::span(2027, 3), None, "ko").0.as_deref(), Some("2028-02-29"), "the leap day of the fiscal year from March 2027");
    assert_eq!(dates::read("03/04", &y, None, "en"), (Some("2026-03-04".into()), true));
    assert_eq!(dates::read("03/04", &y, None, "fr"), (Some("2026-04-03".into()), true));
    let column = ["03/04/2026", "25/04/2026"];
    let order = dates::order(column, "en");
    assert_eq!(order, Some(dates::Order::Day));
    assert_eq!(dates::read(column[0], &y, order, "en"), (Some("2026-04-03".into()), false));
    assert_eq!(dates::order(["03/04", "05/06"], "en"), None);
    let march = dates::span(2026, 3);
    assert_eq!(march, ("2026-03-01".into(), "2027-02-28".into()));
    assert_eq!(dates::span(2027, 3).1, "2028-02-29");
    assert_eq!(dates::read("2월 10일", &march, None, "ko"), (Some("2027-02-10".into()), false));
    assert!(dates::valid("2028-02-29") && !dates::valid("2026-02-29") && !dates::valid("2026-2-1") && !dates::valid(""));
    assert!(dates::valid(&dates::today()));
}

#[test]
fn amounts_as_people_write_them() {
    for (text, want) in [
        ("384,000", 384_000_00), ("384000원", 384_000_00), ("₩ 1,000", 1_000_00), ("30만 원", 300_000_00), ("1200만", 12_000_000_00), ("1.2억", 120_000_000_00),
        ("1억 2천만 원", 120_000_000_00), ("3백만원", 3_000_000_00), ("2천5백만 원", 25_000_000_00), ("1만2,500원", 12_500_00), ("12万円", 120_000_00), ("1.5万元", 15_000_00),
        ("1.234,56", 1_234_56), ("1.234.567", 1_234_567_00), ("1,234.56", 1_234_56), ("12,50 €", 12_50), ("1 234,50 €", 1_234_50), ("1\u{202f}234\u{202f}567", 1_234_567_00),
        ("1.234", 1_234_00), ("R$ 1.500,00", 1_500_00), ("$12.5", 12_50), ("15 mil euros", 15_000_00), ("2 millones", 2_000_000_00), ("1.5M", 1_500_000_00), ("3k", 3_000_00),
        ("-1,000", -1_000_00), ("−1,000", -1_000_00), ("△500,000", -500_000_00), ("▲ 500,000", -500_000_00), ("(1,000)", -1_000_00), ("(1000)", -1_000_00), ("-$20.00", -20_00), ("1,000-", -1_000_00),
        ("+3,000,000", 3_000_000_00), ("１，０００", 1_000_00), ("일금 5,000원정", 5_000_00), ("0", 0),
    ] {
        assert_eq!(amounts::read(text), Some(want), "{text}");
    }
    for text in ["", "현수막", "-", "2026-11-02", "12kg 원두 3봉"] {
        assert_eq!(amounts::read(text), None, "{text}");
    }
    let line = amounts::all("원두상회 384,000 원두 12kg");
    assert_eq!(line.iter().map(|f| (f.value, f.sure)).collect::<Vec<_>>(), [(384_000_00, true), (12_00, false)]);
    assert_eq!(&"원두상회 384,000 원두 12kg"[line[0].at.clone()], "384,000");
    for (text, by) in [("(단위: 천원)", 1000), ("단위 : 원", 1), ("単位：千円", 1000), ("单位：万元", 10_000), ("Amounts in thousands", 1000), ("원", 1)] {
        assert_eq!(amounts::scale(text), by, "{text}");
    }
    assert_eq!([amounts::show(-123_456_700, "ko"), amounts::show(123_456_50, "es"), amounts::show(100_00, "en")], ["-1,234,567", "123.456,50", "100"]);
}

// ---------- with a ledger ----------

/// The sample ledger and a model that is `f`.
fn ledger(lang: &str, f: impl Fn(&Value) -> Result<Value, String> + Send + Sync + 'static) -> Arc<App> {
    let app = App::test(lang);
    app.call("sample.load", &json!({})).unwrap();
    model(&app, f);
    app
}

fn model(app: &App, f: impl Fn(&Value) -> Result<Value, String> + Send + Sync + 'static) {
    *app.host.stand_in.lock().unwrap() = Some(Arc::new(move |p| f(p).map(|v| json!({ "value": v }))));
}

fn silent(_: &Value) -> Result<Value, String> {
    Err("no answer".into())
}

fn this_year(app: &App) -> i64 {
    app.call("state", &json!({})).unwrap()["year"].as_i64().unwrap()
}

/// The id of a project, an item or a fund.
fn id(app: &App, list: &str, name: &str) -> i64 {
    let state = app.call("state", &json!({})).unwrap();
    state[list].as_array().unwrap().iter().rfind(|x| x["name"] == name && x["side"] != "in").unwrap_or_else(|| panic!("{name}"))["id"].as_i64().unwrap()
}

fn read(app: &App, kind: &str, text: &str) -> Value {
    app.call("read", &json!({ "kind": kind, "text": text, "project": 0, "year": this_year(app) })).unwrap()
}

fn file(app: &App, kind: &str, name: &str, bytes: &[u8]) -> Value {
    app.call("read", &json!({ "kind": kind, "file": { "name": name, "b64": STANDARD.encode(bytes) }, "project": 0, "year": this_year(app) })).unwrap()
}

fn error(app: &App, args: Value) -> crate::rpc::Fault {
    app.call("read", &args).unwrap_err()
}

#[test]
fn broken_letters_in_four_ways() {
    use encoding_rs::{EUC_KR, GB18030, SHIFT_JIS};
    let ko = "날짜,거래처,적요,금액\n2026-11-02,원두상회,원두,384000\n";
    let ja = "日付,取引先,摘要,金額\n2026-11-02,さくら印刷,チラシ,38000\n";
    let zh = "日期,供应商,摘要,金额\n2026-11-02,青松印刷厂,宣传横幅制作,3800\n";
    assert_eq!(table::decode(ko.as_bytes()), ko);
    assert_eq!(table::decode(format!("\u{feff}{ko}").as_bytes()), ko);
    assert_eq!(table::decode(&EUC_KR.encode(ko).0), ko);
    assert_eq!(table::decode(&SHIFT_JIS.encode(ja).0), ja);
    assert_eq!(table::decode(&SHIFT_JIS.encode("日付,金額,取引先\n").0), "日付,金額,取引先\n");
    assert_eq!(table::decode(&GB18030.encode(zh).0), zh);
}

#[test]
fn titles_in_seven_languages() {
    for heads in ["날짜,거래처,적요,비목,재원,금액(원)", "Date,Vendor,Description,Budget item,Fund,Amount", "日付,取引先,摘要,費目,財源,金額", "日期,供应商,摘要,科目,资金来源,金额",
        "Fecha,Proveedor,Concepto,Partida,Fuente de financiación,Importe", "Date,Fournisseur,Libellé,Poste,Financement,Montant", "Data,Fornecedor,Descrição,Rubrica,Fonte de recursos,Valor"] {
        let grid = vec![heads.split(',').map(String::from).collect::<Vec<_>>(), vec!["2026-11-02".into(), "A".into(), "B".into(), "C".into(), "D".into(), "1,000".into()]];
        let (row, cols) = table::titles(&grid, &[]).unwrap_or_else(|| panic!("{heads}"));
        assert_eq!((row, cols.guess()), (0, json!({ "day": 0, "vendor": 1, "what": 2, "account": 3, "fund": 4, "amount": 5 })), "{heads}");
    }
    let bank = vec![["거래일시", "내용", "입금액", "출금액", "잔액"].map(String::from).to_vec()];
    assert_eq!(table::titles(&bank, &[]).unwrap().1.guess(), json!({ "day": 0, "what": 1, "amount": 3 }));
}

#[test]
fn a_table_by_rules_when_the_model_is_silent() {
    let app = ledger("ko", silent);
    let y = this_year(&app);
    let csv = format!("카드 이용 내역\n이용일,가맹점,적요,이용금액\n{y}-11-02 13:20,다온문구,복사용지,\"46,500\"\n{y}-11-03,처음가게,간식,12000\n{y}-11-03,처음가게,간식,12000\n{y}-02-30,다온문구,펜,3000\n합계,,,73500\n");
    let got = file(&app, "auto", "card.csv", csv.as_bytes());
    assert_eq!((&got["by"], &got["kind"], got["rows"].as_array().unwrap().len()), (&json!("rules"), &json!("spend"), 4), "{got}");
    let rows = &got["rows"];
    assert_eq!((&rows[0]["day"], &rows[0]["amount"], &rows[0]["why"], &rows[0]["on"]), (&json!(format!("{y}-11-02")), &json!(46_500_00), &json!("same_vendor"), &json!(true)));
    assert_eq!(rows[0]["account"], id(&app, "accounts", "사무용품"));
    assert_eq!((&rows[1]["account"], &rows[1]["why"], &rows[1]["on"]), (&Value::Null, &json!("none"), &json!(false)));
    assert_eq!((&rows[2]["note"], &rows[2]["on"]), (&json!("dup_here"), &json!(false)));
    assert_eq!((&rows[3]["day"], &rows[3]["check"], &rows[3]["on"]), (&Value::Null, &json!(["day"]), &json!(false)));

    let got = file(&app, "auto", "x.csv", "가,나,다\n1,2,3\n".as_bytes());
    assert_eq!((&got["need"], &got["head"]), (&json!("columns"), &json!(["가", "나", "다"])));
    let args = json!({ "kind": "spend", "file": { "name": "x.csv", "b64": STANDARD.encode(format!("가,나,다\n{y}-11-02,다온문구,3000\n")) }, "columns": { "day": 0, "vendor": 1, "amount": 2 }, "project": 0, "year": y });
    let got = app.call("read", &args).unwrap();
    assert_eq!((got["rows"].as_array().unwrap().len(), &got["rows"][0]["amount"]), (1, &json!(3000_00)));
    assert_eq!(error(&app, json!({ "text": " " })), user("error.nothing"));
    assert_eq!(error(&app, json!({ "text": "가".repeat(20_001) })), user("error.too_long"));
    assert_eq!(error(&app, json!({ "file": { "name": "a.pdf", "b64": "" } })), user("error.file_kind"));
    assert_eq!(error(&app, json!({ "file": { "name": "a.xlsx", "b64": STANDARD.encode("no") } })), user("error.file_bad"));
    assert_eq!(error(&app, json!({ "file": { "name": "a.csv", "b64": STANDARD.encode("a,1\n".repeat(2002)) } })), user("error.file_rows"));
    assert_eq!(error(&app, json!({ "file": { "name": "a.csv", "b64": "A".repeat(7_000_004) } })), user("error.file_big"));
}

#[test]
fn an_item_named_inside_a_vendor_is_not_written() {
    let app = ledger("es", silent);
    let text = format!("{}-11-02 Papelería Nubela 46.500 Papel", this_year(&app));
    let got = app.call("read", &json!({ "kind": "spend", "text": text, "project": 0, "year": this_year(&app) })).unwrap();
    let row = &got["rows"][0];
    assert_eq!((&row["account"], &row["why"], &row["on"]), (&json!(id(&app, "accounts", "Papelería")), &json!("same_vendor"), &json!(true)), "{got}");
    assert_eq!(row["project"], id(&app, "projects", "Café del barrio"));
}

#[test]
fn a_workbook_with_two_sheets() {
    use rust_xlsxwriter::{ExcelDateTime, Format, Workbook};
    let app = ledger("ko", silent);
    let y = this_year(&app);
    let mut book = Workbook::new();
    book.add_worksheet().set_name("안내").unwrap().write(0, 0, "읽어 주세요").unwrap();
    let sheet = book.add_worksheet().set_name("내역").unwrap();
    sheet.write_row(0, 0, ["지출일", "거래처", "금액"]).unwrap();
    let day = ExcelDateTime::from_ymd(y as u16, 11, 2).unwrap().and_hms(23, 30, 0).unwrap();
    sheet.write_with_format(1, 0, &day, &Format::new().set_num_format("yyyy-mm-dd hh:mm")).unwrap().write(1, 1, "다온문구").unwrap().write(1, 2, 46_500.5).unwrap();
    let bytes = book.save_to_buffer().unwrap();
    assert_eq!(file(&app, "spend", "a.xlsx", &bytes), json!({ "need": "sheet", "sheets": ["안내", "내역"] }));
    let got = app.call("read", &json!({ "kind": "spend", "file": { "name": "a.xlsx", "b64": STANDARD.encode(&bytes) }, "sheet": "내역", "project": 0, "year": y })).unwrap();
    assert_eq!((&got["rows"][0]["day"], &got["rows"][0]["amount"]), (&json!(format!("{y}-11-02")), &json!(46_500_50)), "{got}");
    assert_eq!((&got["rows"][0]["check"], &got["rows"][0]["on"]), (&json!(["amount"]), &json!(false)), "won has no smaller part");
}

#[test]
fn no_question_is_asked_when_the_time_is_up() {
    let app = ledger("ko", |_| panic!("asked"));
    let mut cx = crate::reader::Cx::new(&app, &app.db().unwrap(), &json!({ "project": 0, "year": 2026 })).unwrap();
    cx.until = std::time::Instant::now();
    assert_eq!(cx.ask("", &json!({}), &json!({}), 60), None);
}

#[test]
fn a_budget_with_items_and_funds_as_columns() {
    let app = ledger("ko", silent);
    let text = "마을 돌봄 예산서 (단위: 천원)\n관\t항\t목\t보조금\t새마을기금\t합계\n사업비\t프로그램비\t강사비\t24,000\t0\t24,000\n\t\t교재비\t1,500\t\t1,500\n\t소계\t\t25,500\t\t25,500\n";
    let got = read(&app, "budget", text);
    let rows = got["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{got}");
    assert_eq!((&rows[0]["amount"], &rows[0]["account"], &rows[0]["note"]), (&json!(24_000_000_00i64), &json!(id(&app, "accounts", "강사비")), &json!("dup")));
    assert_eq!(rows[1]["project"], id(&app, "projects", "마을 돌봄"), "named in the title");
    assert_eq!((&rows[1]["account"], &rows[1]["path"], &rows[1]["fund"]), (&Value::Null, &json!(["사업비", "프로그램비", "교재비"]), &json!(id(&app, "funds", "보조금"))));
}

#[test]
fn what_the_model_says_is_held_against_the_text() {
    let app = ledger("ko", silent);
    let y = this_year(&app);
    let (cafe, tools) = (id(&app, "projects", "동네 카페"), id(&app, "accounts", "사무용품"));
    let row = move |line: i64, amount: &str, vendor: &str, account: i64| json!({ "line": line, "project": cafe, "account": account, "fund": 999, "amount": amount, "day": "11/13", "vendor": vendor, "what": "물건", "refund": false });
    model(&app, move |_| Ok(json!({ "kind": "spend", "heads": [], "rows": [row(1, "30,000", "하늘상점", tools), row(2, "99,000", "바다상점", tools), row(3, "5,000", "없는상점", 999)] })));
    let got = read(&app, "spend", "11/13 하늘상점 30,000\n11/13 바다상점 70,000\n11/13 들꽃상점 5,000");
    let rows = &got["rows"];
    assert_eq!((&got["by"], &rows[0]["day"], &rows[0]["on"], &rows[0]["why"]), (&json!("model"), &json!(format!("{y}-11-13")), &json!(false), &json!("model")));
    assert_eq!((&rows[0]["fund"], &rows[0]["check"]), (&Value::Null, &json!(["account", "fund"])), "an id that is not there");
    assert_eq!((&rows[1]["check"][0], &rows[1]["on"]), (&json!("amount"), &json!(false)), "an amount that is not there");
    assert_eq!((&rows[2]["account"], &rows[2]["vendor"]), (&Value::Null, &json!("")));
}

#[test]
fn an_open_order_is_linked_once() {
    let app = ledger("ko", silent);
    let y = this_year(&app);
    let got = read(&app, "spend", &format!("{y}-11-05 가람인쇄 1,200,000 현수막 잔금\n{y}-11-06 가람인쇄 1,200,000 현수막 또"));
    let rows = &got["rows"];
    assert_eq!((&rows[0]["why"], &rows[0]["order_what"], &rows[0]["on"], &rows[0]["what"]), (&json!("open_order"), &json!("현수막"), &json!(true), &json!("현수막 잔금")), "{got}");
    assert_eq!(rows[0]["project"], id(&app, "projects", "마을 축제"));
    assert_eq!(rows[1]["order"], Value::Null);
    let saved = app.call("save_many", &json!({ "rows": [rows[0]], "heads": [], "project": 0, "year": y, "over_ok": true })).unwrap();
    assert_eq!(saved["n"], 1, "{saved}");
    let again = read(&app, "spend", &format!("{y}-11-05 가람인쇄 1,200,000 현수막 잔금"));
    assert_eq!((&again["rows"][0]["note"], &again["rows"][0]["on"]), (&json!("dup"), &json!(false)));
}

#[test]
fn only_the_part_that_failed_goes_by_rules() {
    let app = ledger("ko", silent);
    let y = this_year(&app);
    let (care, tools) = (id(&app, "projects", "마을 돌봄"), id(&app, "accounts", "사무용품"));
    let asked = Arc::new(AtomicUsize::new(0));
    let count = asked.clone();
    model(&app, move |p| {
        let input: Value = serde_json::from_str(p["input"].as_str().unwrap()).unwrap();
        let Some(items) = input["items"].as_array() else { return Err("the columns".into()) };
        count.fetch_add(1, Ordering::Relaxed);
        if items.iter().any(|i| i["n"] == 51) {
            return Err("late".into());
        }
        Ok(json!({ "picks": items.iter().map(|i| json!({ "n": i["n"], "project": care, "account": tools, "fund": 0 })).collect::<Vec<_>>() }))
    });
    // The first two rows look the same to the model and are asked once.
    let lines: String = (0..121).map(|i| format!("{y}-03-01,새가게{},물건,{}\n", i.max(1), 1000 + i)).collect();
    let got = file(&app, "spend", "a.csv", format!("날짜,거래처,적요,금액\n{lines}").as_bytes());
    assert_eq!(asked.load(Ordering::Relaxed), 3);
    assert_eq!((&got["by"], &got["by_rules"], got["rows"].as_array().unwrap().len()), (&json!("mixed"), &json!(50), 121));
    assert_eq!((&got["rows"][0]["account"], &got["rows"][60]["account"], &got["rows"][120]["account"]), (&json!(tools), &Value::Null, &json!(tools)));
    assert_eq!(got["rows"][0]["fund"], id(&app, "funds", "자부담금"), "the only fund with a budget there");
}

#[test]
fn a_change_always_waits() {
    let app = ledger("ko", silent);
    let y = this_year(&app);
    let (cafe, beans, tools, fund) = (id(&app, "projects", "동네 카페"), id(&app, "accounts", "재료비"), id(&app, "accounts", "사무용품"), id(&app, "funds", "수익사업"));
    model(&app, move |_| Ok(json!({ "kind": "change", "heads": [{ "title": "전용 승인", "reason": "소모품 부족", "approved": "5월 20일", "project": cafe, "move": true }],
        "rows": [{ "line": 3, "project": cafe, "account": beans, "fund": fund, "amount": "300,000", "before": "", "after": "", "down": true, "head": 0 },
                 { "line": 4, "project": cafe, "account": tools, "fund": fund, "amount": "", "before": "1,000,000", "after": "1,300,000", "down": false, "head": 0 }] })));
    let got = read(&app, "auto", "전용 승인\n승인일 5월 20일, 소모품 부족\n재료비 수익사업 △300,000\n사무용품 수익사업 1,000,000 → 1,300,000");
    assert_eq!(got["heads"][0], json!({ "kind": "move", "title": "전용 승인", "reason": "소모품 부족", "hint_on": format!("{y}-05-20"), "project": cafe, "year": y }));
    assert_eq!([&got["rows"][0]["amount"], &got["rows"][1]["amount"]], [&json!(-300_000_00), &json!(300_000_00)]);
    let saved = app.call("save_many", &json!({ "rows": got["rows"], "heads": got["heads"], "project": 0, "year": y, "over_ok": false })).unwrap();
    let change = app.call("change", &json!({ "id": saved["ids"][0] })).unwrap();
    assert_eq!((&change["status"], &change["hint_on"]), (&json!("wait"), &json!(format!("{y}-05-20"))));
}

#[test]
fn nothing_is_sent_when_reading_by_ai_is_off() {
    let app = ledger("ko", |_| panic!("asked"));
    app.handle("config_changed", &json!({ "config": { "ai": false } })).unwrap();
    let y = this_year(&app);
    assert_eq!(read(&app, "auto", &format!("{y}-11-02 다온문구 3,000 펜"))["by"], "off");
    assert_eq!(app.call("ask", &json!({ "text": "마을 축제 홍보비 30만 원", "project": 0, "year": y })).unwrap()["by"], "rules");
    assert_eq!(app.call("export.text", &json!({ "project": 0, "year": y, "by": "account" })).unwrap()["by"], "rules");
    let order = read(&app, "order", &format!("발주서\n발주일 {y}-11-02\n공급가액 1,000,000\n합계 1,100,000"));
    assert_eq!((&order["rows"][0]["amount"], &order["rows"][0]["day"]), (&json!(1_100_000_00), &json!(format!("{y}-11-02"))));
}

#[test]
fn can_this_be_bought() {
    let app = ledger("ko", silent);
    let y = this_year(&app);
    let (feast, promo, gift) = (id(&app, "projects", "마을 축제"), id(&app, "accounts", "홍보비"), id(&app, "funds", "후원금"));
    let said = move |amount: &str| json!({ "project": feast, "account": promo, "fund": gift, "amount": amount, "times": 1, "what": "홍보 현수막", "vendor": "" });
    let answer = said("30만 원");
    model(&app, move |_| Ok(answer.clone()));
    let args = json!({ "text": "홍보 현수막 30만 원, 마을 축제", "project": 0, "year": y });
    let got = app.call("ask", &args).unwrap();
    assert_eq!((&got["by"], &got["amount"], &got["before"], &got["after"]), (&json!("model"), &json!(300_000_00), &json!(-450_000_00), &json!(-750_000_00)));
    let answer = said("40만 원");
    model(&app, move |_| Ok(answer.clone()));
    let got = app.call("ask", &args).unwrap();
    assert_eq!((&got["amount"], &got["after"]), (&Value::Null, &Value::Null), "a made-up amount");
    let got = app.call("ask", &json!({ "project": feast, "account": promo, "fund": gift, "amount": 100_00, "year": y })).unwrap();
    assert_eq!(got["after"], -450_100_00);
}

#[test]
fn where_to_take_the_money_from() {
    let app = ledger("ko", silent);
    let y = this_year(&app);
    let (feast, care, promo, teach, run, gift) = (id(&app, "projects", "마을 축제"), id(&app, "projects", "마을 돌봄"), id(&app, "accounts", "홍보비"), id(&app, "accounts", "강사비"), id(&app, "accounts", "프로그램 운영"), id(&app, "funds", "후원금"));
    let fill = |project: i64, extra: i64| app.call("fill", &json!({ "project": project, "year": y, "account": promo, "fund": gift, "extra": extra })).unwrap();
    let got = fill(feast, 0);
    assert_eq!((&got["by"], &got["short"], &got["name"]), (&json!("only"), &json!(450_000_00), &json!("마을 축제 · 홍보비 · 후원금")));
    assert_eq!(got["plans"][0]["lines"], json!([{ "account": teach, "name": "강사비", "amount": 450_000_00, "left": 2_500_000_00 }]));
    assert_eq!(fill(feast, 3_000_000_00)["plans"][0]["rest"], 950_000_00, "what cannot be filled is told");
    assert_eq!(fill(care, 0)["plans"], json!([]));
    // A second item to choose from.
    app.call("budget.save", &json!({ "project": feast, "year": y, "cells": [{ "account": run, "fund": gift, "amount": 100_000_00, "was": 0 }] })).unwrap();
    model(&app, move |_| Ok(json!({ "plans": [{ "accounts": [run], "why": "남아요" }, { "accounts": [999, run, teach], "why": "두 비목에 남아 있어요" }, { "accounts": [teach], "why": "9,999,999이 남아 있어요" }] })));
    let got = fill(feast, 0);
    let plans = got["plans"].as_array().unwrap();
    assert_eq!((&got["by"], plans.len()), (&json!("model"), 1), "a plan that does not fill the gap or makes up a number is dropped");
    assert_eq!((&plans[0]["lines"][0]["amount"], &plans[0]["lines"][1]["amount"], &plans[0]["why"]), (&json!(100_000_00), &json!(350_000_00), &json!("두 비목에 남아 있어요")));
}

#[test]
fn a_story_with_a_made_up_number_is_dropped() {
    let app = ledger("ko", silent);
    let y = this_year(&app);
    let story = || app.call("export.text", &json!({ "project": 0, "year": y, "by": "account" })).unwrap();
    let rules = story();
    let text = rules["text"].as_str().unwrap();
    for part in ["108,800,000", "39,680,000", "54.8%", "마을 축제 · 홍보비 · 후원금", "450,000", "3,000,000"] {
        assert!(text.contains(part), "{part}: {text}");
    }
    let good = format!("{y}년 예산 108,800,000 가운데 59,620,000을 써서 집행률은 54.8%예요. 2차 후원금 증액 3,000,000은 승인을 기다려요.").replace("2차 ", "");
    let said = good.clone();
    model(&app, move |_| Ok(json!({ "text": said })));
    assert_eq!(story(), json!({ "by": "model", "text": good }));
    model(&app, move |_| Ok(json!({ "text": "예산의 약 61%인 60,000,000을 썼어요. 남은 금액은 넉넉해요." })));
    assert_eq!(story(), rules);
}

#[test]
fn the_excel_file_reads_back() {
    let app = ledger("ko", silent);
    let y = this_year(&app);
    let (cafe, tools, own) = (id(&app, "projects", "동네 카페"), id(&app, "accounts", "사무용품"), id(&app, "funds", "자부담금"));
    app.call("spend.save", &json!({ "day": format!("{y}-02-03"), "project": cafe, "account": tools, "fund": own, "amount": 1000_00, "refund": false, "what": "=1+1", "vendor": "@상점", "over_ok": true })).unwrap();
    app.call("project.save", &json!({ "id": cafe, "rev": app.call("state", &json!({})).unwrap()["projects"].as_array().unwrap().iter().find(|p| p["id"] == cafe).unwrap()["rev"], "name": "카페/동네:1*", "start": 1 })).unwrap();
    let old = app.env().data.join("out/old.xlsx");
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    std::fs::File::create(&old).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(7200)).unwrap();

    let got = app.call("export", &json!({ "project": cafe, "year": y, "by": "account", "text": "=설명 글" })).unwrap();
    assert_eq!(got["names"], json!([format!("사업별 예산 카페 동네 1 {y}.xlsx")]));
    assert!(!old.exists());
    let mut book: Xlsx<_> = open_workbook(app.env().data.join(got["files"][0].as_str().unwrap())).unwrap();
    assert_eq!(book.sheet_names(), ["실적표", "예산 변경", "발주", "지출"]);
    let report = book.worksheet_range("실적표").unwrap();
    let rows: Vec<&[Data]> = report.rows().collect();
    assert_eq!(rows[0][0], Data::String("=설명 글".into()));
    assert_eq!((rows[2].len(), &rows[2][1]), (6, &Data::String("승인된 예산".into())));
    let last = rows.last().unwrap();
    assert_eq!((&last[0], &last[1], &last[4]), (&Data::String("합계".into()), &Data::Float(36_000_000.0), &Data::Float(11_889_000.0)));
    let spends = book.worksheet_range("지출").unwrap();
    let row = spends.rows().find(|r| r[2] == Data::String("=1+1".into())).unwrap();
    assert_eq!((&row[3], &row[7]), (&Data::String("@상점".into()), &Data::Float(1000.0)));
    assert!(spends.rows().any(|r| r[7] == Data::Float(-300_000.0)), "a refund counts below zero");
    assert_eq!(book.worksheet_formula("지출").unwrap().used_cells().count(), 0);
    let sum: f64 = spends.rows().skip(1).filter_map(|r| if let Data::Float(f) = r[7] { Some(f) } else { None }).sum();
    assert_eq!(sum, 2.0 * 20_811_000.0, "the rows and their total");

    let got = app.call("export", &json!({ "project": cafe, "year": y, "by": "account", "spread": "left", "text": "글" })).unwrap();
    let mut book: Xlsx<_> = open_workbook(app.env().data.join(got["files"][0].as_str().unwrap())).unwrap();
    let report = book.worksheet_range("실적표").unwrap();
    let rows: Vec<&[Data]> = report.rows().collect();
    assert!(rows[2].len() > 7 && rows[2][6..].contains(&Data::String("자부담금\n더 쓸 수 있는 금액".into())), "{:?}", rows[2]);
    for r in &rows[3..] {
        let of = |c: &Data| if let Data::Float(f) = c { *f } else { panic!("{c:?}") };
        assert_eq!(r[6..].iter().map(of).sum::<f64>(), of(&r[4]), "the funds add up to the row");
    }
}
