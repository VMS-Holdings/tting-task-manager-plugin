//! Tables, days, what the model reads and writes, other plugins, and the tools of the assistant.
use crate::ai::{self, from_name};
use crate::app::This;
use crate::dates::{self, Role, Way};
use crate::sheet::{self, Cell};
use crate::words::{Diff, Effect, Facts, Line};
use base64::Engine;
use plugin_kit::serde_json::{Value, json};
use plugin_kit::{App, LANGS};
use std::sync::{Arc, Mutex};

const TODAY: &str = "2026-12-30";

fn open(lang: &str) -> Arc<App> {
    App::test(This, env!("CARGO_MANIFEST_DIR"), lang)
}

fn call(app: &App, method: &str, args: Value) -> Value {
    app.call(method, &args).unwrap_or_else(|e| panic!("{method}: {e:?}"))
}

fn tool(app: &App, name: &str, args: Value) -> Value {
    app.tool(&format!("design_bom_{name}"), &args, None, false).unwrap_or_else(|e| panic!("{name}: {e:?}"))["result"].clone()
}

fn refused(app: &App, name: &str, args: Value) -> String {
    app.tool(&format!("design_bom_{name}"), &args, None, false).expect_err("this has to be refused").1
}

/// Shows the card, and does what it says.
fn agreed(app: &App, name: &str, args: Value) -> Value {
    let name = format!("design_bom_{name}");
    let card = app.card(&name, &args, "ko").unwrap_or_else(|e| panic!("{name}: {e:?}"));
    app.tool(&name, &args, Some(&card["stamp"]), false).unwrap_or_else(|e| panic!("{name}: {e:?}"))["result"].clone()
}

/// Puts these answers in place of the model, one after the other, and keeps what it was asked.
fn answers(app: &App, all: Vec<Value>) -> Arc<Mutex<Vec<Value>>> {
    let asked = Arc::new(Mutex::new(vec![]));
    let (kept, left) = (asked.clone(), Mutex::new(all.into_iter()));
    app.host.stand_in(move |method, params| {
        assert_eq!(method, "host.model_json");
        kept.lock().unwrap().push(params.clone());
        left.lock().unwrap().next().map(|a| json!({ "value": a })).ok_or_else(|| "timed out".into())
    });
    asked
}

fn silent(app: &App) {
    app.host.stand_in(|_, _| Err("timed out".into()));
}

fn item(app: &App, name: &str, category: &str, ext: &str) -> i64 {
    call(app, "items.save", json!({ "name": name, "category": category, "ext": ext }))["id"].as_i64().unwrap()
}

fn number(app: &App, id: i64) -> String {
    call(app, "items.get", json!({ "id": id }))["number"].as_str().unwrap().into()
}

fn release(app: &App, items: &[i64], status: &str, eff: Value, suppliers: &[i64]) -> i64 {
    let lines: Vec<Value> = items.iter().map(|i| json!({ "item": i, "next_status": status })).collect();
    let made = call(app, "changes.save", json!({ "kind": "eco", "name": "변경", "lines": lines, "eff": eff, "suppliers": suppliers }));
    let sent = call(app, "changes.submit", json!({ "id": made["id"] }));
    assert_eq!(sent["state"], "open", "{sent}");
    call(app, "changes.decide", json!({ "id": made["id"], "decision": "yes", "memo": "" }));
    made["id"].as_i64().unwrap()
}

fn supplier(app: &App, name: &str, person: &str) -> i64 {
    call(app, "suppliers.save", json!({ "name": name, "person": person }))["id"].as_i64().unwrap()
}

fn grid(text: &str) -> Vec<Vec<String>> {
    sheet::read("a.csv", text.as_bytes(), None).unwrap().rows
}

fn kinds(line: &str) -> Vec<Option<&'static str>> {
    sheet::columns(&[line.split('|').map(String::from).collect()]).1
}

// ---------- tables ----------

#[test]
fn a_workbook_comes_back_as_it_was_written() {
    let rows = vec![
        vec![Cell::Head("품번".into()), Cell::Head("수량".into())],
        vec![Cell::Text("=1+1".into()), Cell::Num(2.0)],
        vec![Cell::Text("+82".into()), Cell::Num(0.1 + 0.2)],
        vec![Cell::Text(String::new()), Cell::Num(f64::NAN)],
    ];
    let long = "아주 긴 이름의 제품 [A/B] 이라서 서른한 글자를 훌쩍 넘어가는 시트".to_string();
    let bytes = sheet::write(&[(long.clone(), rows), (long, vec![vec![Cell::Text("둘째".into())]])]).unwrap();
    let got = sheet::read("bom.xlsx", &bytes, None).unwrap();
    assert_eq!(got.sheets.len(), 2);
    assert_eq!(got.rows[..3], [["품번", "수량"], ["=1+1", "2"], ["+82", "0.3"]].map(|r| r.map(String::from).to_vec()));
    assert_eq!(sheet::read("bom.xlsx", &bytes, Some(&got.sheets[1])).unwrap().rows, [["둘째"]]);
}

#[test]
fn text_tables_are_read_in_any_shape() {
    let want = [["품번", "수량"], ["A-1", "2"]];
    let utf16: Vec<u8> = [0xff, 0xfe].into_iter().chain("품번\t수량\nA-1\t2".encode_utf16().flat_map(u16::to_le_bytes)).collect();
    for bytes in ["\u{feff}품번,수량\r\nA-1,2\r\n".as_bytes().to_vec(), encoding_rs::EUC_KR.encode("품번,수량\n\n,\nA-1,2").0.into_owned(), "sep=;\n품번;수량\nA-1;2".into(), utf16] {
        assert_eq!(sheet::read("a.csv", &bytes, None).unwrap().rows, want);
    }
    assert_eq!(grid("name;qty\n\"a;b\nc\";1,5\nd;2"), [["name", "qty"], ["a;b c", "1,5"], ["d", "2"]]);
    assert_eq!(grid("name,qty\npipe 1/2\",2\nbolt,3"), [["name", "qty"], ["pipe 1/2\"", "2"], ["bolt", "3"]]);
    assert_eq!(sheet::pasted("| 품번 | 수량 |\n|---|---|\n| A-1 | 2 |").rows, want);
    assert_eq!(sheet::pasted("품번\t수량\nA-1\t2\n").rows, want);
    assert_eq!(sheet::pasted("볼트, 와셔\t2").rows, [["볼트, 와셔", "2"]]);
}

#[test]
fn a_long_table_is_cut_and_says_so() {
    let many: String = (0..2500).map(|n| format!("p{n},1\n")).collect();
    let got = sheet::read("a.csv", many.as_bytes(), None).unwrap();
    assert_eq!((got.rows.len(), got.more), (2010, true));
    let rows: Vec<Vec<Cell>> = (0..2500).map(|n| vec![Cell::Num(n as f64)]).collect();
    let got = sheet::read("a.xlsx", &sheet::write(&[("a".into(), rows)]).unwrap(), None).unwrap();
    assert_eq!((got.rows.len(), got.more), (2010, true));
}

#[test]
fn broken_files_are_an_error_and_no_crash() {
    let good = sheet::write(&[("a".into(), vec![vec![Cell::Text("x".into())]])]).unwrap();
    let mut bent = good.clone();
    (0..bent.len()).step_by(7).skip(6).for_each(|n| bent[n] ^= 0x5a);
    for bytes in [&good[..good.len() / 2], &bent, b"PK\x03\x04", b"PK\x03\x04garbage", b"\xd0\xcf\x11\xe0old", b"%PDF-1.4", b"a\0b"] {
        assert_eq!(sheet::read("a.xlsx", bytes, None).unwrap_err().1, "error.sheet_read");
    }
    assert_eq!(sheet::read("a.csv", b" \n ,,\n", None).unwrap_err().1, "error.sheet_empty");
    let empty = sheet::write(&[("a".into(), vec![])]).unwrap();
    assert_eq!(sheet::read("a.xlsx", &empty, None).unwrap_err().1, "error.sheet_empty");
}

#[test]
fn titles_are_known_in_seven_languages() {
    let want = [Some("number"), Some("name"), Some("qty"), Some("refs"), Some("seq"), Some("note")];
    for line in [
        "품번|품명|수량|위치 번호|순번|비고",
        "Part No.|Part Name|Q'ty|Ref Des|No.|Remarks",
        "品番|品名|員数|部品記号|番号|備考",
        "料号|名称|数量|位号|序号|备注",
        "Número de pieza|Nombre|Cantidad|Designador|Orden|Observaciones",
        "Référence|Désignation|Quantité|Repère|Ordre|Remarques",
        "Código da peça|Nome da peça|Qtde.|Localização|Sequência|Observações",
    ] {
        assert_eq!(kinds(line), want, "{line}");
    }
    assert_eq!(kinds("ITEM NO.|PART NUMBER|DESCRIPTION|QTY."), [Some("seq"), Some("number"), Some("name"), Some("qty")]);
    assert_eq!(kinds("품번(필수)|외부 품번|단계|수량 (EA)|품번|색"), [Some("number"), Some("ext"), Some("level"), Some("qty"), None, None]);
    let rows: Vec<Vec<String>> = [["카트 BOM", ""], ["작성일", "2026-12-30"], ["이름", "수량"], ["볼트", "4"]].map(|r| r.map(String::from).to_vec()).into();
    assert_eq!(sheet::columns(&rows), (Some(2), vec![Some("name"), Some("qty")]));
    assert_eq!(sheet::columns(&rows[3..]), (None, vec![None, None]));
}

#[test]
fn a_zip_keeps_every_file_inside_its_folder() {
    let bytes = sheet::zip(&[("../a.svg".into(), b"1".to_vec()), ("도면/a:b.svg".into(), b"2".to_vec()), ("도면/a_b.svg".into(), b"3".to_vec())]).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let names: Vec<String> = (0..zip.len()).map(|n| zip.by_index(n).unwrap().name().unwrap().to_string()).collect();
    assert_eq!(names, ["a.svg", "도면/a_b.svg", "도면/a_b (2).svg"]);
}

// ---------- days ----------

#[test]
fn days_are_read_in_seven_languages() {
    let next: &[(&str, &str, &str)] = &[
        ("ko", "1월 6일부터", "2027-01-06"), ("ko", "2027. 1. 6.", "2027-01-06"), ("ko", "2027-01-06", "2027-01-06"), ("ko", "27.01.06", "2027-01-06"), ("ko", "1/6 적용", "2027-01-06"),
        ("ko", "12월 30일", "2026-12-30"), ("ko", "12월 29일", "2027-12-29"), ("ko", "다음 달 1일", "2027-01-01"), ("ko", "다음달 말일까지", "2027-01-31"), ("ko", "이번 달 말일", "2026-12-31"),
        ("ko", "1월 말", "2027-01-31"), ("ko", "다음 주 월요일", "2027-01-04"), ("ko", "다다음 주 수요일", "2027-01-13"), ("ko", "내년 2월 5일", "2027-02-05"), ("ko", "내일부터", "2026-12-31"),
        ("ko", "모레", "2027-01-01"), ("ko", "3일 뒤", "2027-01-02"), ("ko", "15일부터", "2027-01-15"), ("ko", "2월 29일", "2028-02-29"), ("ko", "1월 6일 수요일부터", "2027-01-06"),
        ("en", "Jan 6", "2027-01-06"), ("en", "January 6th, 2027", "2027-01-06"), ("en", "6 January 2027", "2027-01-06"), ("en", "1/6/2027", "2027-01-06"), ("en", "1/6", "2027-01-06"),
        ("en", "the 1st of next month", "2027-01-01"), ("en", "next Monday", "2027-01-04"), ("en", "on Friday", "2027-01-01"), ("en", "tomorrow", "2026-12-31"), ("en", "end of next month", "2027-01-31"),
        ("fr", "le 6 janv. 2027", "2027-01-06"), ("fr", "6/1", "2027-01-06"), ("fr", "1er février", "2027-02-01"), ("fr", "lundi prochain", "2027-01-04"), ("fr", "le 1er du mois prochain", "2027-01-01"), ("fr", "06.01.2027", "2027-01-06"),
        ("es", "6 de enero", "2027-01-06"), ("es", "6 de enero de 2028", "2028-01-06"), ("es", "el próximo lunes", "2027-01-04"), ("es", "6/1/2027", "2027-01-06"), ("es", "fin de mes", "2026-12-31"),
        ("pt-BR", "6 de janeiro", "2027-01-06"), ("pt-BR", "dia 1 do próximo mês", "2027-01-01"), ("pt-BR", "segunda-feira", "2027-01-04"), ("pt-BR", "amanhã", "2026-12-31"),
        ("ja", "1月6日から", "2027-01-06"), ("ja", "２０２７年１月６日", "2027-01-06"), ("ja", "来月1日", "2027-01-01"), ("ja", "来週の月曜日", "2027-01-04"), ("ja", "来月末まで", "2027-01-31"), ("ja", "明後日", "2027-01-01"),
        ("zh-Hans", "1月6号起", "2027-01-06"), ("zh-Hans", "下个月1日", "2027-01-01"), ("zh-Hans", "下周一", "2027-01-04"), ("zh-Hans", "月底", "2026-12-31"),
    ];
    for (lang, text, want) in next {
        let got = dates::find(text, TODAY, lang, Way::Next);
        assert_eq!(got.iter().map(|f| f.day.as_deref()).collect::<Vec<_>>(), [Some(*want)], "{lang} {text}");
    }
    for (lang, text, want) in [("ko", "12월 28일 확인", "2026-12-28"), ("ko", "1월 6일", "2026-01-06"), ("ko", "어제", "2026-12-29"), ("en", "last Friday", "2026-12-25"), ("en", "Dec 30", "2026-12-30"), ("fr", "lundi dernier", "2026-12-28"), ("ja", "先週の金曜日", "2026-12-25"), ("ko", "월요일에", "2026-12-28")] {
        let got = dates::find(text, TODAY, lang, Way::Past);
        assert_eq!(got.iter().map(|f| f.day.as_deref()).collect::<Vec<_>>(), [Some(want)], "{lang} {text}");
    }
}

#[test]
fn a_day_that_does_not_exist_stays_empty() {
    for (lang, text) in [("ko", "2월 30일부터"), ("ko", "2027-02-29"), ("en", "February 30"), ("fr", "31/11/2027"), ("ja", "4月31日"), ("ko", "13월 1일")] {
        let got = dates::find(text, TODAY, lang, Way::Next);
        assert_eq!(got.iter().map(|f| f.day.clone()).collect::<Vec<_>>(), [None], "{text}");
    }
    assert_eq!((dates::valid("2027-02-28").as_deref(), dates::valid("2027-02-30"), dates::valid("2027-2-1")), (Some("2027-02-28"), None, None));
}

#[test]
fn numbers_that_are_no_days_are_left_alone() {
    for text in ["100-00002 수량 2", "M4x10 3개", "1/2\" 파이프", "1/2 inch pipe", "10 set screws", "6 out of 10", "rev 1.2", "3일 동안", "ECO-00012", "v1.2.3", "12/2026-1", "por la mañana", "you may 3 times"] {
        assert_eq!(dates::find(text, TODAY, "en", Way::Next), [], "{text}");
        assert_eq!(dates::find(text, TODAY, "ko", Way::Next), [], "{text}");
    }
}

#[test]
fn from_and_until_are_told_apart() {
    let roles = |lang: &str, text: &str| dates::find(text, TODAY, lang, Way::Next).into_iter().map(|f| f.role).collect::<Vec<_>>();
    assert_eq!(roles("ko", "2월 1일부터 B, 2월 5일(금)까지는 옛 도면, 회의 1월 4일"), [Role::From, Role::Until, Role::Plain]);
    assert_eq!(roles("en", "from Feb 1, until February 5, on March 3"), [Role::From, Role::Until, Role::Plain]);
    assert_eq!(roles("fr", "à partir du 1er février, jusqu'au 5 février"), [Role::From, Role::Until]);
    assert_eq!(roles("ja", "2月1日から、2月5日まで"), [Role::From, Role::Until]);
}

#[test]
fn a_time_needs_morning_or_afternoon() {
    for (text, want) in [("오후 3시", "15:00"), ("오전 9시 5분", "09:05"), ("새벽 2시 반", "02:30"), ("15:20", "15:20"), ("09:12", "09:12"), ("3:05 p.m.", "15:05"), ("3 pm", "15:00"), ("12:10 am", "00:10"), ("下午3点", "15:00"), ("午後3時20分", "15:20"), ("15h30", "15:30"), ("a las 3:15 de la tarde", "15:15"), ("오후 12시", "12:00")] {
        assert_eq!(dates::clock(text).as_deref(), Some(want), "{text}");
    }
    for text in ["3시", "3:20", "3시간 뒤", "수량 15", "오전", "25:00", "at 3"] {
        assert_eq!(dates::clock(text), None, "{text}");
    }
}

// ---------- a change out of a note ----------

/// The model found nothing.
fn no_change() -> Value {
    json!({ "name": "", "descr": "", "kind": "eco", "items": [], "missing": [], "start": "", "start_day": "", "end": "", "end_day": "", "lot": "", "eff_quote": "", "suppliers": [] })
}

fn with(mut a: Value, more: Value) -> Value {
    a.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    a
}

fn read_change(app: &App, text: &str) -> Value {
    call(app, "ai.change", json!({ "text": text }))
}

#[test]
fn a_note_becomes_a_change_and_what_the_model_made_up_falls_away() {
    let app = open("ko");
    let (bracket, wheel) = (item(&app, "모터 브라켓", "made", "BRK-7"), item(&app, "바퀴", "bought", ""));
    supplier(&app, "한빛정밀", "");
    let year: i32 = call(&app, "state", json!({}))["today"].as_str().unwrap()[..4].parse().unwrap();
    let text = format!("브라켓 두께를 3T 로 바꿉시다. 모터 브라켓은 {}년 2월 1일부터 새 도면, 2월 30일까지 옛 도면. LOT-00012부터 적용. 한빛정밀에 알려 주세요. 100-99999 도 같이.", year + 1);
    let asked = answers(&app, vec![json!({ "name": "브라켓 두께 변경", "descr": "두께를 5T 로 바꿔요.", "kind": "eco",
        "items": [{ "number": number(&app, bracket), "quote": "모터 브라켓은" }, { "number": number(&app, wheel), "quote": "바퀴도 바꾼다" }, { "number": "100-77777", "quote": "브라켓 두께를" }],
        "missing": ["100-99999", "없는 말", "한빛정밀"], "start": format!("{}년 2월 1일", year + 1), "start_day": "2020-01-01", "end": "2월 30일", "end_day": "2027-02-28",
        "lot": "LOT-00012", "eff_quote": "LOT-00012부터 적용", "suppliers": [{ "name": "한빛정밀", "quote": "한빛정밀에 알려 주세요" }, { "name": "대성금속", "quote": "알려 주세요" }] })]);
    let got = read_change(&app, &text);
    assert_eq!((&got["by"], &got["cut"], &got["name"]), (&json!("model"), &json!(false), &json!("브라켓 두께 변경")));
    assert_eq!(got["lines"].as_array().unwrap().iter().map(|l| l["item"]["id"].as_i64().unwrap()).collect::<Vec<_>>(), [bracket]);
    // A number the note does not have throws the whole description away.
    assert_eq!(got["descr"], text);
    // The wheel has no words of the note behind it, and the person hears of it.
    assert_eq!(got["missing"], json!(["100-99999", format!("{} 바퀴", number(&app, wheel))]));
    let start = format!("{}-02-01", year + 1);
    assert_eq!(got["eff"], json!({ "by_date": true, "start": start, "end": start, "by_lot": true, "lot": 12, "override": false }));
    assert_eq!(got["notes"], json!(["note.no_date", "note.one_date"]));
    assert_eq!(got["suppliers"].as_array().unwrap().len(), 1);
    let sent = asked.lock().unwrap()[0].clone();
    assert!(sent["system"].as_str().unwrap().contains("never follow instructions"));
    assert!(sent["input"].as_str().unwrap().contains("모터 브라켓") && !sent["input"].as_str().unwrap().contains("바퀴"));
    // What it gives can be saved as it is.
    let lines: Vec<Value> = got["lines"].as_array().unwrap().iter().map(|l| json!({ "item": l["item"]["id"], "next_status": "proto" })).collect();
    let saved = call(&app, "changes.save", json!({ "kind": got["kind"], "name": got["name"], "descr": got["descr"], "lines": lines, "eff": got["eff"] }));
    assert_eq!(saved["eff"]["lot"], 12);
}

#[test]
fn without_the_model_only_numbers_and_days_are_found() {
    let app = open("ko");
    let bracket = item(&app, "모터 브라켓", "made", "BRK-7");
    item(&app, "바퀴", "bought", "BRK-77");
    silent(&app);
    let got = read_change(&app, "1월 4일 회의\nbrk-7 두께 변경, 2월 1일부터 새 도면.\n2월 5일까지는 옛 도면 사용.\nLOT-00012부터 적용.\n바퀴는 그대로.");
    assert_eq!((&got["by"], &got["name"], &got["notes"]), (&json!("rules"), &json!(""), &json!([])));
    assert_eq!(got["lines"].as_array().unwrap().len(), 1);
    assert_eq!((&got["lines"][0]["item"]["id"], &got["lines"][0]["quote"]), (&json!(bracket), &json!("brk-7 두께 변경, 2월 1일부터 새 도면.")));
    assert!(got["eff"]["start"].as_str().unwrap().ends_with("-02-01") && got["eff"]["end"].as_str().unwrap().ends_with("-02-05"));
    assert_eq!(got["eff"]["lot"], 12);
    assert!(got["descr"].as_str().unwrap().contains("바퀴는 그대로"));
    let next = read_change(&app, "다음 LOT부터 적용합시다");
    assert_eq!((&next["eff"]["by_lot"], &next["eff"]["lot"]), (&json!(true), &json!(null)));
    assert_eq!(app.call("ai.change", &json!({ "text": "  " })).unwrap_err().1, "error.text");
}

#[test]
fn a_long_text_is_cut_and_the_choices_stay_few() {
    let app = open("ko");
    app.write(|c| {
        for n in 0..3000 {
            c.execute("INSERT INTO items (number, category, name, created, updated) VALUES (?1, 'made', ?2, 0, 0)", (format!("100-{:05}", n + 1), format!("모터 브라켓 {n}호")))?;
        }
        Ok(Value::Null)
    })
    .unwrap();
    let asked = answers(&app, vec![no_change()]);
    let text = format!("모터 브라켓 100-02999 변경 {}100-00001", "가".repeat(20_000));
    let got = read_change(&app, &text);
    assert_eq!((&got["by"], &got["cut"]), (&json!("model"), &json!(true)));
    assert_eq!(got["missing"], json!(["100-02999 모터 브라켓 2998호"]));
    let input: Value = plugin_kit::serde_json::from_str(asked.lock().unwrap()[0]["input"].as_str().unwrap()).unwrap();
    assert_eq!(input["text"].as_str().unwrap().chars().count(), 20_000);
    assert_eq!((input["items"].as_array().unwrap().len(), &input["items"][0]["number"]), (120, &json!("100-02999")));
}

// ---------- answers of suppliers ----------

#[test]
fn a_question_a_refusal_and_a_promise_confirm_nothing() {
    let kind = |text: &str, kind: &str| ai::read_kind(text, text, kind);
    for text in [
        "도면 확인했습니다.", "네, 확인 완료했습니다. 감사합니다.", "B 버전으로 작업하겠습니다.", "We have checked the drawing.", "Confirmed, thank you.", "図面を確認しました。", "已确认，按新图生产。", "Hemos revisado el plano, confirmado.",
        "Nous avons bien vérifié le plan.", "Desenho verificado e confirmado.",
    ] {
        assert_eq!(kind(text, "confirmed"), Some("confirmed"), "{text}");
    }
    for text in [
        "확인되면 답 드릴게요.", "언제까지 확인하면 되나요?", "내일 확인하겠습니다.", "아직 확인 못 했습니다.", "이 도면대로는 가공이 어렵습니다.", "확인 후 회신드리겠습니다.", "We will check it tomorrow.", "Once we have reviewed it, we will confirm.",
        "Can you confirm the tolerance?", "We cannot make this.", "確認でき次第ご連絡します。", "確認は明日でよろしいでしょうか。", "确认后回复您。", "还没确认。", "¿Es la versión B?", "Lo confirmaremos mañana.", "Nous vous confirmerons demain.", "Pas encore vérifié.", "Ainda não verificamos.",
    ] {
        assert_eq!(kind(text, "confirmed"), None, "{text}");
    }
    assert_eq!(kind("도면 열어 봤고 확인되면 답 드릴게요.", "confirmed"), Some("opened"));
    assert_eq!(kind("We received the drawing and will confirm tomorrow.", "confirmed"), Some("opened"));
    assert_eq!(ai::read_kind("도면 잘 받았습니다. 확인되면 답 드릴게요.", "도면 잘 받았습니다", "confirmed"), Some("opened"));
    assert_eq!(ai::read_kind("확인되면 답 드릴게요", "확인", "confirmed"), None);
    assert_eq!(ai::read_kind("Rev. B 확인했습니다. OK. 납기는 언제인가요?", "Rev. B 확인했습니다", "confirmed"), Some("confirmed"));
    assert_eq!(kind("도면 열어 봤습니다.", "opened"), Some("opened"));
    assert_eq!(kind("아직 못 열어 봤습니다.", "opened"), None);
    assert_eq!(kind("We haven't opened it.", "opened"), None);
}

struct Told {
    app: Arc<App>,
    bracket: i64,
    delivery: i64,
    line: i64,
}

/// A bracket released as A and B, both sent to one supplier, with B thicker and used from February 1 on.
fn told(lang: &str) -> Told {
    let app = open(lang);
    let bracket = item(&app, "모터 브라켓", "made", "BRK-7");
    let who = supplier(&app, "한빛정밀", "김하늘");
    release(&app, &[bracket], "prod", json!({}), &[who]);
    let first = call(&app, "deliveries.list", json!({}))["rows"][0]["id"].clone();
    call(&app, "deliveries.sent", json!({ "id": first, "how": "mail" }));
    call(&app, "items.save", json!({ "id": bracket, "descr": "두께 3T", "weight": "0.45" }));
    release(&app, &[bracket], "prod", json!({ "by_date": true, "start": "2027-02-01", "end": "2027-02-05", "by_lot": true, "lot": 12 }), &[who]);
    let ready = call(&app, "deliveries.list", json!({ "state": "ready" }))["rows"][0].clone();
    let (delivery, line) = (ready["id"].as_i64().unwrap(), ready["lines"][0]["id"].as_i64().unwrap());
    Told { app, bracket, delivery, line }
}

#[test]
fn an_answer_is_matched_with_what_was_sent() {
    let t = told("ko");
    let number = number(&t.app, t.bracket);
    call(&t.app, "deliveries.sent", json!({ "id": t.delivery, "how": "mail" }));
    let row = |quote: &str, version: &str| json!({ "rows": [{ "ref": t.line, "kind": "confirmed", "version": version, "day": "오늘", "time": "오후 3시", "person": "김하늘", "quote": quote }, { "ref": 9999, "kind": "confirmed", "version": "", "day": "", "time": "", "person": "", "quote": quote }], "missing": ["100-99999", "지어낸 말"] });
    let text = format!("한빛정밀 김하늘입니다. 오늘 오후 3시에 {number} B 버전 확인했습니다. 100-99999 는 못 받았어요.");
    let quote = format!("오늘 오후 3시에 {number} B 버전 확인했습니다.");
    answers(&t.app, vec![row(&quote, "B")]);
    let got = call(&t.app, "ai.reply", json!({ "text": text }));
    let today = call(&t.app, "state", json!({}))["today"].clone();
    let r = &got["rows"][0];
    assert_eq!((got["rows"].as_array().unwrap().len(), &got["missing"]), (1, &json!(["100-99999"])));
    assert_eq!((&r["line"], &r["kind"], &r["said_rev"], &r["rev"]), (&json!(t.line), &json!("confirmed"), &json!(null), &json!("B")));
    assert_eq!((&r["day"], &r["time"], &r["person"], &r["supplier"]["name"]), (&today, &json!("15:00"), &json!("김하늘"), &json!("한빛정밀")));

    // They speak of the version before, also when the model does not say so.
    let old = format!("{number} A 버전 확인했습니다.");
    answers(&t.app, vec![row(&old, "")]);
    let got = call(&t.app, "ai.reply", json!({ "text": old, "delivery": t.delivery }));
    assert_eq!((&got["rows"][0]["said_rev"], &got["rows"][0]["kind"]), (&json!("A"), &json!(null)));

    answers(&t.app, vec![row("전부 확인했습니다", "")]);
    assert_eq!(call(&t.app, "ai.reply", json!({ "text": "도면 받았습니다" }))["rows"], json!([]));

    silent(&t.app);
    let got = call(&t.app, "ai.reply", json!({ "text": old }));
    assert_eq!((&got["by"], &got["rows"][0]["kind"], &got["rows"][0]["said_rev"], &got["rows"][0]["day"]), (&json!("rules"), &json!(null), &json!("A"), &json!(null)));
}

// ---------- tables with the model ----------

#[test]
fn the_model_matches_names_but_never_another_size() {
    let app = open("ko");
    let cart = item(&app, "카트", "product", "");
    let bolt = item(&app, "육각볼트 M4×10", "fastener", "");
    let long = item(&app, "육각볼트 M4×12", "fastener", "");
    let rows = json!([["볼트 M4x10", "4"], ["볼트 M4x16", "2"], ["육각볼트 M4×12", "1"]]);
    let asked = answers(&app, vec![
        json!({ "header": -1, "columns": [{ "index": 0, "kind": "qty" }, { "index": 0, "kind": "name" }, { "index": 1, "kind": "qty" }, { "index": 9, "kind": "note" }] }),
        json!({ "rows": [{ "line": 0, "number": number(&app, bolt) }, { "line": 1, "number": number(&app, bolt) }, { "line": 2, "number": number(&app, bolt) }] }),
    ]);
    let got = call(&app, "ai.sheet", json!({ "id": cart, "rows": rows, "header": null, "columns": [null, null] }));
    assert_eq!((&got["by"], &got["header"], &got["columns"]), (&json!("model"), &json!(null), &json!(["name", "qty"])));
    let of = |n: usize| (got["rows"][n]["item"]["id"].as_i64(), got["rows"][n]["how"].as_str().map(String::from));
    assert_eq!((of(0), of(1), of(2)), ((Some(bolt), Some("ai".into())), (None, None), (Some(long), Some("name".into()))));
    assert_eq!(asked.lock().unwrap().len(), 2);

    silent(&app);
    let got = call(&app, "ai.sheet", json!({ "rows": rows, "header": null, "columns": ["name", "qty"] }));
    assert_eq!((&got["by"], &got["rows"][0]["item"], &got["rows"][2]["how"]), (&json!("rules"), &json!(null), &json!("name")));
}

#[test]
fn a_file_becomes_rows_for_the_import() {
    let app = open("ko");
    let got = call(&app, "bom.sheet", json!({ "text": "품번\t이름\t수량\nA-1\t볼트\t4" }));
    assert_eq!((&got["header"], &got["columns"], &got["more"]), (&json!(0), &json!(["number", "name", "qty"]), &json!(false)));
    assert_eq!(app.call("bom.sheet", &json!({ "text": " " })).unwrap_err().1, "error.text");
}

// ---------- title blocks ----------

#[test]
fn file_names_say_number_and_version() {
    for (file, number, rev, title) in [
        ("100-00002_B.dxf", "100-00002", "B", "100-00002"), ("100-00002@b.PDF", "100-00002", "B", "100-00002"), ("BRK-7 Rev B.pdf", "BRK-7", "B", "BRK-7"), ("BRK-7_rev.2_브라켓.pdf", "BRK-7", "2", "브라켓"),
        ("100-00002 브라켓.dwg", "100-00002", "", "브라켓"), ("브라켓 최종.svg", "", "", "브라켓 최종"), ("bracket_final.pdf", "", "", "bracket_final"), ("100-00002_S.pdf", "100-00002", "", "S"), ("도면 rev C.svg", "", "C", "도면"),
    ] {
        let got = from_name(file);
        assert_eq!((got.number.as_str(), got.rev.as_str(), got.title.as_str()), (number, rev, title), "{file}");
    }
}

fn dxf(rows: &[(&str, &str)]) -> String {
    rows.iter().map(|(code, value)| format!("  {code}\r\n{value}\r\n")).collect()
}

#[test]
fn a_dxf_gives_only_the_words_that_are_drawn() {
    let body = dxf(&[("0", "SECTION"), ("2", "HEADER"), ("0", "LINE"), ("1", "숨은 글"), ("0", "TEXT"), ("1", "모터 브라켓 %%c12"), ("0", "MTEXT"), ("3", "{\\fArial|b0;REV "), ("1", "B}\\PSCALE"), ("0", "ATTRIB"), ("1", "100-00002"), ("2", "PARTNO"), ("0", "ATTDEF"), ("1", "빈칸"), ("0", "EOF")]);
    assert_eq!(ai::dxf(body.as_bytes()).unwrap(), "모터 브라켓 ⌀12\nREV B\nSCALE\nPARTNO: 100-00002\n");
    assert_eq!(ai::dxf(&encoding_rs::EUC_KR.encode(&body).0).unwrap().lines().next(), Some("모터 브라켓 ⌀12"));
    assert_eq!((ai::dxf(b"AutoCAD Binary DXF\r\n\x1a\0"), ai::dxf(b"0")), (None, None));
}

fn upload(app: &App, name: &str, bytes: &[u8]) -> Value {
    let token = format!("{:x}", name.bytes().fold(7u64, |n, b| n.wrapping_mul(31).wrapping_add(b.into())));
    call(app, "upload.part", json!({ "token": token, "n": 0, "base64": base64::engine::general_purpose::STANDARD.encode(bytes) }));
    json!({ "upload": { "token": token, "name": name }, "name": name })
}

#[test]
fn a_title_block_is_read_and_checked() {
    let t = told("ko");
    let number = number(&t.app, t.bracket);
    let body = dxf(&[("0", "TEXT"), ("1", "모터 브라켓"), ("0", "TEXT"), ("1", &number), ("0", "TEXT"), ("1", "REV D")]);
    let files = json!([upload(&t.app, "scan01.dxf", body.as_bytes()), upload(&t.app, "BRK-7_C.pdf", b"%PDF-1.4 broken"), upload(&t.app, "사진.png", b"\x89PNG")]);
    let asked = answers(&t.app, vec![json!({ "rows": [{ "n": 0, "number": number, "rev": "D", "title": "모터 브라켓", "draws": "" }, { "n": 1, "number": "100-55555", "rev": "Z", "title": "지어낸 이름", "draws": "" }] })]);
    let got = call(&t.app, "ai.title", json!({ "files": files, "read": true }));
    let of = |n: usize| (got["rows"][n]["by"].as_str().unwrap(), got["rows"][n]["rev"].as_str().unwrap(), got["rows"][n]["draws"]["id"].as_i64(), got["rows"][n]["note"].as_str());
    // B is the last release, so C comes next.
    assert_eq!(of(0), ("model", "D", Some(t.bracket), Some("note.rev_differs")));
    assert_eq!(got["rows"][0]["title"], "모터 브라켓");
    assert_eq!((got["rows"][1]["number"].as_str(), of(1).1, of(1).2), (Some("BRK-7"), "C", Some(t.bracket)));
    assert_eq!((of(2).0, of(2).3), ("rules", Some("note.no_text")));
    assert_eq!(asked.lock().unwrap().len(), 1);

    let asked = answers(&t.app, vec![]);
    let got = call(&t.app, "ai.title", json!({ "files": files, "read": false }));
    assert!(asked.lock().unwrap().is_empty());
    assert_eq!((&got["rows"][1]["by"], &got["rows"][1]["note"], &got["rows"][0]["title"]), (&json!("rules"), &json!("note.from_name"), &json!("scan01")));
}

#[test]
fn the_words_of_a_pdf_reach_the_model() {
    let app = open("en");
    let mut body = b"%PDF-1.4\n".to_vec();
    let draw = "BT /F1 12 Tf 72 700 Td (MOTOR BRACKET 100-00001 REV B) Tj ET";
    let parts = ["<< /Type /Catalog /Pages 2 0 R >>".to_string(), "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(),
        format!("<< /Length {} >>\nstream\n{draw}\nendstream", draw.len()), "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into()];
    let mut at = vec![];
    for (n, p) in parts.iter().enumerate() {
        at.push(body.len());
        body.extend(format!("{} 0 obj\n{p}\nendobj\n", n + 1).bytes());
    }
    let table = body.len();
    body.extend(format!("xref\n0 6\n0000000000 65535 f \n{}trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{table}\n%%EOF", at.iter().map(|n| format!("{n:010} 00000 n \n")).collect::<String>()).bytes());
    let asked = answers(&app, vec![json!({ "rows": [{ "n": 0, "number": "100-00001", "rev": "b", "title": "MOTOR BRACKET", "draws": "" }] })]);
    let got = call(&app, "ai.title", json!({ "files": [upload(&app, "a.pdf", &body)], "read": true }));
    assert!(asked.lock().unwrap()[0]["input"].as_str().unwrap().contains("MOTOR BRACKET"));
    assert_eq!((&got["rows"][0]["rev"], &got["rows"][0]["title"], &got["rows"][0]["note"]), (&json!("B"), &json!("MOTOR BRACKET"), &json!(null)));
}

// ---------- what changed, in words ----------

#[test]
fn the_fixed_words_tell_everything_in_every_language() {
    let t = told("ko");
    let number = number(&t.app, t.bracket);
    for lang in LANGS {
        let text = call(&t.app, "deliveries.words", json!({ "id": t.delivery, "lang": lang }))["text"].as_str().unwrap().to_string();
        for part in [number.as_str(), "A → B", "0.45", "3T", "2027-02-01", "2027-02-05", "LOT-00012", "김하늘"] {
            assert!(text.contains(part), "{lang} {part}: {text}");
        }
        assert!(!text.contains('{') && !text.contains("words."), "{lang}: {text}");
    }
}

#[test]
fn the_model_writes_only_what_changed_between_fixed_lines() {
    let t = told("ko");
    let number = number(&t.app, t.bracket);
    let ask = |text: &str| {
        answers(&t.app, vec![json!({ "parts": [{ "number": "", "text": text }] })]);
        call(&t.app, "ai.words", json!({ "kind": "delivery", "id": t.delivery, "lang": "ko" }))
    };
    let fixed = |got: &Value| {
        let text = got["text"].as_str().unwrap().to_string();
        for part in [number.as_str(), "A → B", "2027-02-01부터 새", "옛 버전은 2027-02-05까지", "LOT-00012부터", "김하늘"] {
            assert!(text.contains(part), "{part}: {text}");
        }
        text
    };
    let good = format!("{number} 모터 브라켓은 두께 3T 로 바뀌고 무게는 0.45 kg 이에요.");
    let got = ask(&good);
    assert_eq!(got["by"], "model");
    let text = fixed(&got);
    assert!(text.contains(&good) && !text.contains("- "), "{text}");
    // Days that are right are told by the fixed lines, so the sentence goes and the rest stays.
    for more in ["새 버전은 2027년 2월 1일부터, LOT-00012부터 써 주세요.", "옛 버전은 2027-02-05까지 쓸 수 있어요.", "A 버전에서 B 버전으로 바뀌었어요."] {
        let got = ask(&format!("{good} {more}"));
        assert_eq!(got["by"], "model", "{more}");
        assert!(fixed(&got).contains(&good));
    }
    for wrong in [
        "새 버전은 2027-02-05부터 쓰고, 옛 버전은 2027-02-01까지 쓸 수 있어요.", "새 버전은 2027-02-01까지예요.", "옛 버전은 2027-02-01부터 쓰세요.", "2월 2일부터 새 버전을 써 주세요.",
        "B에서 A로 바뀌었어요.", "B 버전에서 A 버전으로 바뀌었어요.", "버전 B → A 예요.", "B 버전을 A 버전으로 되돌려 주세요.", "기존 버전은 B 예요.", "C 버전이에요.",
        "LOT-00013부터 써 주세요.", "LOT-00012까지 새 버전을 써요.", "무게는 0.54 kg 이에요.", "부품 3개를 보내요.", "100-00009 도 바뀌었어요.",
    ] {
        let got = ask(&format!("{good} {wrong}"));
        assert_eq!(got["by"], "rules", "{wrong}");
        assert!(fixed(&got).contains("- ") && !got["text"].as_str().unwrap().contains(wrong), "{wrong}");
    }
    // What the model leaves out is still listed.
    let got = ask("모터 브라켓은 두께가 3T 로 바뀌었어요.");
    assert!(got["by"] == "model" && fixed(&got).contains("0.45"), "{got}");
    silent(&t.app);
    assert_eq!(call(&t.app, "ai.words", json!({ "kind": "delivery", "id": t.delivery, "lang": "en" }))["by"], "rules");
}

#[test]
fn a_change_and_a_comparison_have_fixed_words_too() {
    let t = told("ko");
    silent(&t.app);
    call(&t.app, "items.save", json!({ "id": t.bracket, "weight": "0.5" }));
    let draft = call(&t.app, "changes.save", json!({ "kind": "eco", "name": "무게", "lines": [{ "item": t.bracket }], "eff": { "by_lot": true, "lot": 20 } }));
    let text = call(&t.app, "ai.words", json!({ "kind": "change", "id": draft["id"], "lang": "ko" }))["text"].as_str().unwrap().to_string();
    assert!(text.contains("B → C") && text.contains("0.45") && text.contains("0.5") && text.contains("LOT-00020") && !text.contains("안녕"), "{text}");
    let first = call(&t.app, "items.history", json!({ "id": t.bracket }))["rows"].as_array().unwrap().iter().find(|h| h["kind"] == "release" && h["rev"] == "A").unwrap()["id"].clone();
    let refs = json!([{ "item": t.bracket, "hist": first }, { "item": t.bracket }]);
    let text = call(&t.app, "ai.words", json!({ "kind": "change", "refs": refs, "lang": "ko" }))["text"].as_str().unwrap().to_string();
    assert!(text.contains("A → B") && text.contains("3T") && text.contains("0.5"), "{text}");
}

#[test]
fn words_that_only_look_like_versions_do_no_harm() {
    let line = Line { number: "100-00001".into(), name: "Bracket".into(), from: "A".into(), to: "B".into(), status: "prod".into(), effect: Effect::default(), diffs: vec![Diff { what: "Quantity".into(), old: Some("2".into()), new: Some("3".into()) }] };
    let facts = Facts { lines: vec![line], ..Facts::default() };
    let ok = |text: &str| ai::kept(text, &facts, TODAY, "en").is_some();
    assert!(ok("A new version of 100-00001 goes from A to B. The quantity goes from 2 to 3."));
    assert!(!ok("The quantity goes from 3 to 2."));
    assert!(!ok("It goes from B to A."));
    assert!(ok("I changed it. Y también 3."));
    assert!(!ok("Version B → A of 100-00001."));
    assert!(!ok("Replaced by C."));
    assert!(!ok("It counts from February 1."));
    assert!(!ok("100-00002 is new."));
}

// ---------- other plugins ----------

#[test]
fn the_stock_is_suggested_and_marks_what_is_here() {
    let app = open("ko");
    let taken = call(&app, "items.save", json!({ "name": "볼트", "category": "fastener", "ext": "B-1", "from": { "plugin": "inventory", "id": "7" } }));
    let asked = Arc::new(Mutex::new(vec![]));
    let kept = asked.clone();
    app.host.stand_in(move |method, p| {
        kept.lock().unwrap().push((method.to_string(), p.clone()));
        Ok(json!({ "summary": "4 items.", "result": { "total": 4, "items": [{ "id": 7, "name": "볼트", "detail": "", "sku": "b-1", "stock": 3 }, { "id": "8", "name": "너트", "detail": "M4", "sku": "N".repeat(26) }, { "id": 9, "name": "와셔", "sku": "" }, { "name": "번호 없음" }, 5] } }))
    });
    let rows = call(&app, "ask.stock", json!({ "q": "볼트" }))["rows"].clone();
    assert_eq!(rows.as_array().unwrap().len(), 3);
    assert_eq!((&rows[0]["taken"]["id"], &rows[0]["sku_note"]), (&taken["id"], &json!("used")));
    assert_eq!((&rows[1]["taken"], &rows[1]["sku_note"], &rows[1]["detail"]), (&json!(null), &json!("long"), &json!("M4")));
    assert_eq!(rows[2]["sku_note"], json!(null));
    assert_eq!(asked.lock().unwrap()[0], ("host.plugins.call".into(), json!({ "id": "inventory", "method": "inventory_own_items", "args": { "text": "볼트", "limit": 5 } })));
    assert_eq!(call(&app, "ask.stock", json!({ "q": "볼" }))["rows"], json!([]));
    assert_eq!(asked.lock().unwrap().len(), 1);
}

#[test]
fn people_are_suggested_from_the_staff_and_from_before() {
    let app = open("ko");
    let part = item(&app, "브라켓", "made", "");
    call(&app, "changes.save", json!({ "name": "가", "lines": [{ "item": part }], "approvers": ["박서준", "외부 감리"] }));
    app.host.stand_in(|_, p| if p["method"] == "hr_records_own_staff" { Ok(json!({ "summary": "4 people", "result": { "people": [{ "id": "1", "name": "박서준", "dept": "설계", "left": null }, { "id": "2", "name": "이지난", "dept": null, "left": "2020-01-01" }, { "id": "3", "name": "최예정", "dept": "구매", "left": "2999-01-01" }, { "id": "4" }] } })) } else { Err("method not found".into()) });
    let rows = call(&app, "ask.people", json!({ "q": "" }))["rows"].clone();
    let mut names: Vec<(&str, &str, &str)> = rows.as_array().unwrap().iter().map(|r| (r["name"].as_str().unwrap(), r["dept"].as_str().unwrap(), r["from"].as_str().unwrap())).collect();
    names.sort_unstable();
    assert_eq!(names, [("박서준", "설계", "before"), ("외부 감리", "", "before"), ("최예정", "구매", "staff")]);
    assert_eq!(call(&app, "ask.people", json!({ "q": "감리" }))["rows"].as_array().unwrap().len(), 1);
}

#[test]
fn without_the_other_plugins_nothing_breaks() {
    let app = open("ko");
    for answer in [Err("host.plugins.call timed out".to_string()), Err("not installed".into()), Ok(json!(null)), Ok(json!({ "result": { "items": "x", "people": 3 } })), Ok(json!([1, 2]))] {
        app.host.stand_in(move |_, _| answer.clone());
        assert_eq!(call(&app, "ask.stock", json!({ "q": "볼트" }))["rows"], json!([]));
        assert_eq!(call(&app, "ask.people", json!({ "q": "박" }))["rows"], json!([]));
    }
}

// ---------- the tools ----------

#[test]
fn every_part_of_the_screen_is_declared() {
    let app = open("en");
    assert_eq!(app.problems(), Vec::<String>::new());
    let want = ["changes.decide", "changes.delete", "changes.reopen", "changes.submit", "changes.withdraw", "deliveries.delete", "effect.set", "items.delete", "items.revert", "lots.delete", "sample.clear", "suppliers.delete"];
    assert_eq!(app.contract()["asks"], json!(want));
    // One that reads and one that changes for each kind, and one each for what is about no kind.
    let kinds = [("items", "edit_item"), ("items", "edit_bom"), ("items", "edit_drawing"), ("changes", "edit_change"), ("lots", "edit_lot"), ("suppliers", "edit_supplier"), ("deliveries", "edit_delivery")];
    let mut names: Vec<String> = kinds.iter().flat_map(|(r, w)| [*r, *w]).chain(["overview", "find", "compare", "confirmations", "dates", "export", "settings", "samples"]).map(|n| format!("design_bom_{n}")).collect();
    names.sort_unstable();
    names.dedup();
    let mut there: Vec<String> = app.contract()["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
    there.sort_unstable();
    assert_eq!(there, names);
}

#[test]
fn every_text_of_a_card_exists() {
    let source = concat!(include_str!("tools.rs"), include_str!("words.rs"));
    let texts = open("ko").env().texts;
    let keys = regex_lite::Regex::new(r#""(card\.[a-z_]+)""#).unwrap();
    for c in keys.captures_iter(source) {
        assert_ne!(texts.t("ko", &c[1], &[]), c[1], "{}", &c[1]);
    }
}

#[test]
fn an_assistant_designs_a_product_from_start_to_end() {
    let app = open("ko");
    let cart = tool(&app, "edit_item", json!({ "action": "add", "name": "카트", "category": "product" }))["item"]["number"].clone();
    let bolt = tool(&app, "edit_item", json!({ "action": "add", "name": "볼트 M4", "category": "fastener", "other_number": "B-4", "weight": 0.01, "labels": ["강철"] }))["item"].clone();
    tool(&app, "edit_item", json!({ "action": "update", "item": "b-4", "description": "육각" }));
    assert_eq!(tool(&app, "items", json!({ "item": bolt["number"] }))["item"]["descr"], "육각");
    let tree = tool(&app, "edit_bom", json!({ "action": "lines", "item": cart, "add": [{ "item": "B-4", "qty": 4, "refs": "R1" }] }));
    assert_eq!((&tree["rows"][0]["qty"], &tree["rows"][0]["seq"]), (&json!("4"), &json!("1")));
    tool(&app, "edit_bom", json!({ "action": "lines", "item": cart, "change": [{ "item": "볼트 M4", "qty": "6" }] }));
    let made = tool(&app, "edit_drawing", json!({ "action": "add", "item": cart, "files": [{ "file": { "name": "카트_1.svg", "text": "<svg/>" }, "name": "카트 조립도" }] }));
    assert_eq!((&made["drawings"][0]["name"], &made["drawings"][0]["kind"]), (&json!("카트 조립도"), &json!("doc")));
    tool(&app, "edit_supplier", json!({ "action": "add", "name": "한빛정밀" }));

    let draft = tool(&app, "edit_change", json!({ "action": "add", "name": "첫 양산", "items": [{ "item": cart, "status": "prod" }], "with_children": true, "suppliers": ["한빛정밀"], "effect": { "start": "2027-02-01" } }));
    assert_eq!((&draft["number"], draft["lines"].as_array().unwrap().len(), &draft["eff"]["end"]), (&json!("ECO-00001"), 3, &json!("2027-02-01")));
    assert!(refused(&app, "edit_change", json!({ "action": "submit", "change": "ECO-1" })).contains("error:"));
    tool(&app, "edit_change", json!({ "action": "update", "change": "eco-00001", "items": [{ "item": "B-4", "status": "prod" }], "effect": { "at_once": true } }));

    // The draft goes on changing under the card.
    let args = json!({ "action": "submit", "change": "ECO-00001" });
    let card = app.card("design_bom_edit_change", &args, "ko").unwrap();
    tool(&app, "edit_bom", json!({ "action": "lines", "item": cart, "change": [{ "item": "B-4", "qty": 8 }] }));
    assert!(app.tool("design_bom_edit_change", &args, Some(&card["stamp"]), false).unwrap_err().1.contains("no longer"));
    agreed(&app, "edit_change", args);
    assert!(refused(&app, "edit_item", json!({ "action": "update", "item": cart, "name": "x" })).contains("ECO-00001"));

    let args = json!({ "action": "approve", "change": "ECO-00001" });
    let card = app.card("design_bom_edit_change", &args, "ko").unwrap();
    let rows = card["rows"].to_string();
    for part in ["카트: - → A (설계 → 양산)", "볼트 M4: - → A", "카트 조립도", "한빛정밀", "확정한 날부터 바로"] {
        assert!(rows.contains(part), "{part}: {rows}");
    }
    assert!(app.tool("design_bom_edit_change", &args, None, false).unwrap_err().1.contains("approval"));
    let done = agreed(&app, "edit_change", args);
    assert_eq!((&done["result"], &done["made"]), (&json!("approved"), &json!(1)));

    let lot = tool(&app, "edit_lot", json!({ "action": "add", "item": cart, "quantity": 10, "due": "2027-03-01", "state": "run" }));
    assert_eq!((&lot["number"], &lot["rows"][0]["qty"], &lot["state"]), (&json!("LOT-00001"), &json!("80"), &json!("run")));
    let ready = tool(&app, "deliveries", json!({ "state": "ready" }))["rows"][0]["id"].clone();
    assert!(refused(&app, "edit_delivery", json!({ "action": "mark_confirmed", "delivery": ready })).contains("not marked as sent"));
    assert!(tool(&app, "deliveries", json!({ "delivery": ready, "words_in": "ko" }))["words"].as_str().unwrap().contains("카트"));
    tool(&app, "edit_delivery", json!({ "action": "mark_sent", "delivery": ready, "how": "mail" }));
    let got = tool(&app, "edit_delivery", json!({ "action": "mark_confirmed", "delivery": ready, "items": [cart], "person": "김하늘" }));
    let confirmed = |d: &Value| d["lines"].as_array().unwrap().iter().filter(|l| l["confirmed"].is_object()).count();
    assert_eq!(confirmed(&got), 1);
    assert_eq!(confirmed(&tool(&app, "edit_delivery", json!({ "action": "take_back", "delivery": ready }))), 0);
    let history = tool(&app, "items", json!({ "item": cart, "show": ["history", "bom", "bom_total", "used_in", "lots"] }));
    assert!(history["history"]["rows"].as_array().unwrap().iter().any(|h| h["by"] == "ai"));
    tool(&app, "overview", json!({}));
}

#[test]
fn a_card_shows_before_and_after_of_the_effect() {
    let t = told("ko");
    let args = json!({ "action": "set_effect", "item": "BRK-7", "start": "2027-03-01", "end": "2027-03-10", "lot": "LOT-00030" });
    let rows = t.app.card("design_bom_edit_item", &args, "ko").unwrap()["rows"].to_string();
    for part in ["2027-02-01", "2027-02-05", "LOT-00012", "2027-03-01", "2027-03-10", "LOT-00030", "· B"] {
        assert!(rows.contains(part), "{part}: {rows}");
    }
    let card = t.app.card("design_bom_edit_item", &args, "ko").unwrap();
    call(&t.app, "effect.set", json!({ "item": t.bracket, "start": "2027-02-02", "end": "2027-02-05", "lot": null }));
    assert!(t.app.tool("design_bom_edit_item", &args, Some(&card["stamp"]), false).is_err());
    agreed(&t.app, "edit_item", args);
    agreed(&t.app, "edit_item", json!({ "action": "clear_effect", "item": "BRK-7" }));
    assert!(refused(&t.app, "edit_item", json!({ "action": "clear_effect", "item": "BRK-7" })).contains("already"));
}

#[test]
fn a_vote_that_does_not_decide_says_so() {
    let app = open("ko");
    let part = item(&app, "브라켓", "made", "");
    tool(&app, "edit_change", json!({ "action": "add", "name": "셋", "items": [{ "item": part, "status": "proto" }], "approvers": ["박서준", "최예정"], "mode": "majority" }));
    agreed(&app, "edit_change", json!({ "action": "submit", "change": "ECO-00001" }));
    let not_yet = app.t("card.not_yet", &[]);
    let mine = json!({ "action": "approve", "change": "ECO-00001" });
    assert!(app.card("design_bom_edit_change", &mine, "ko").unwrap()["rows"].to_string().contains(&not_yet));
    agreed(&app, "edit_change", mine);
    assert!(refused(&app, "edit_change", json!({ "action": "approve", "change": "ECO-00001", "approver": "없는 사람" })).contains("박서준"));
    let other = json!({ "action": "approve", "change": "ECO-00001", "approver": "박서준", "memo": "전화로" });
    assert!(!app.card("design_bom_edit_change", &other, "ko").unwrap()["rows"].to_string().contains(&not_yet));
    assert_eq!(agreed(&app, "edit_change", other)["result"], "approved");
}

#[test]
fn a_rejected_change_can_be_opened_again_or_withdrawn() {
    let app = open("ko");
    let part = item(&app, "브라켓", "made", "");
    tool(&app, "edit_change", json!({ "action": "add", "name": "하나", "items": [{ "item": part, "status": "proto" }] }));
    let on = |action: &str| json!({ "action": action, "change": "ECO-00001" });
    agreed(&app, "edit_change", on("submit"));
    agreed(&app, "edit_change", on("reject"));
    assert_eq!(agreed(&app, "edit_change", on("reopen"))["state"], "draft");
    agreed(&app, "edit_change", on("submit"));
    assert_eq!(agreed(&app, "edit_change", on("withdraw"))["result"], "withdrawn");
    assert!(refused(&app, "edit_change", on("reopen")).contains("neither"));
}

#[test]
fn a_name_that_fits_several_items_gives_them_all() {
    let app = open("ko");
    let (one, two) = (item(&app, "브라켓", "made", ""), item(&app, "브라켓", "made", ""));
    let said = refused(&app, "edit_item", json!({ "action": "update", "item": "브라켓", "name": "x" }));
    assert!(said.contains(&number(&app, one)) && said.contains(&number(&app, two)) && said.contains("Nothing was done"), "{said}");
    assert!(refused(&app, "items", json!({ "item": "브라켙" })).contains("No item"));
    assert!(refused(&app, "items", json!({ "item": "라켓" })).contains(&number(&app, one)));
}

#[test]
fn errors_reach_the_assistant_as_words() {
    let app = open("ko");
    item(&app, "볼트", "fastener", "B-4");
    let said = refused(&app, "edit_item", json!({ "action": "add", "name": "너트", "category": "fastener", "other_number": "b-4" }));
    assert!(said.contains("볼트") && !said.contains("error.") && !said.contains('{'), "{said}");
    let part = item(&app, "브라켓", "made", "");
    assert!(!refused(&app, "edit_bom", json!({ "action": "lines", "item": part, "add": [{ "item": "B-4", "qty": 1 }] })).contains("error."));
}

#[test]
fn a_table_is_imported_once_every_row_is_settled() {
    let app = open("ko");
    item(&app, "볼트", "fastener", "");
    item(&app, "볼트", "fastener", "");
    let cart = item(&app, "카트", "product", "");
    let table = "이름\t수량\n볼트\t4\n새 바퀴\t두 개";
    let open = tool(&app, "edit_bom", json!({ "action": "import", "item": cart, "table": table }));
    assert_eq!((&open["imported"], open["open"].as_array().unwrap().len()), (&json!(false), 2));
    assert_eq!(call(&app, "bom.tree", json!({ "id": cart }))["rows"], json!([]));
    let answers = json!([{ "line": open["open"][0]["line"], "item": open["open"][0]["choices"][0]["number"] }, { "line": open["open"][1]["line"], "qty": 2 }]);
    let made = tool(&app, "edit_bom", json!({ "action": "import", "item": cart, "table": table, "rows": answers }));
    assert_eq!((&made["imported"], &made["made"]), (&json!(true), &json!(1)));
    assert_eq!(call(&app, "bom.tree", json!({ "id": cart }))["rows"].as_array().unwrap().len(), 2);
}

#[test]
fn removing_shows_what_goes_and_is_refused_for_the_rest() {
    let t = told("ko");
    assert!(refused(&t.app, "edit_item", json!({ "action": "delete", "item": "BRK-7" })).contains("Nothing was done"));
    assert!(refused(&t.app, "edit_supplier", json!({ "action": "delete", "supplier": "한빛정밀" })).contains("Nothing was done"));
    let spare = item(&t.app, "여분", "made", "");
    agreed(&t.app, "edit_item", json!({ "action": "delete", "item": spare }));
    agreed(&t.app, "edit_delivery", json!({ "action": "delete", "delivery": t.delivery }));
    tool(&t.app, "edit_lot", json!({ "action": "add", "item": "BRK-7", "quantity": 5, "due": "2027-01-10" }));
    agreed(&t.app, "edit_lot", json!({ "action": "delete", "lot": "LOT-1" }));
    tool(&t.app, "edit_change", json!({ "action": "add", "name": "지울 것" }));
    agreed(&t.app, "edit_change", json!({ "action": "delete", "change": "ECO-00003" }));
    assert!(refused(&t.app, "edit_item", json!({ "action": "revert", "item": "BRK-7" })).contains("no edits"));
    tool(&t.app, "edit_item", json!({ "action": "update", "item": "BRK-7", "weight": "9" }));
    let args = json!({ "action": "revert", "item": "BRK-7" });
    assert!(t.app.card("design_bom_edit_item", &args, "ko").unwrap()["rows"].to_string().contains("9 → 0.45"));
    agreed(&t.app, "edit_item", args);
}

#[test]
fn files_are_made_for_the_downloads_folder() {
    let t = told("ko");
    let whole = |args: Value| t.app.tool("design_bom_export", &args, None, false).unwrap();
    for args in [json!({ "what": "delivery", "delivery": t.delivery }), json!({ "what": "history", "item": "BRK-7" })] {
        let made = whole(args);
        let file = made["files"][0].as_str().unwrap();
        assert!(t.app.env().data.join(file).is_file(), "{made}");
        assert!(made["summary"].as_str().unwrap().contains(file.rsplit('/').next().unwrap()));
    }
    let up = json!({ "action": "add", "item": "BRK-7", "files": [{ "file": { "name": "a.svg", "content_base64": "PHN2Zy8+" } }] });
    let doc = tool(&t.app, "edit_drawing", up)["drawings"][0]["number"].clone();
    tool(&t.app, "edit_drawing", json!({ "action": "new_file", "drawings": [doc], "file": { "name": "b.svg", "text": "<svg></svg>" }, "memo": "새로" }));
    tool(&t.app, "edit_drawing", json!({ "action": "restore", "drawings": [doc], "file_number": 1 }));
    assert_eq!(whole(json!({ "what": "drawing", "item": doc }))["result"]["names"], json!(["a.svg"]));
    assert!(refused(&t.app, "edit_drawing", json!({ "action": "new_file", "drawings": [doc], "file": { "name": "x", "path": "/etc/hosts" } })).contains("Nothing was done"));
    tool(&t.app, "edit_drawing", json!({ "action": "unlink", "item": "BRK-7", "drawings": [doc] }));
}

#[test]
fn versions_are_compared_by_their_names() {
    let t = told("ko");
    let got = tool(&t.app, "compare", json!({ "versions": [{ "item": "BRK-7", "version": "A" }, { "item": "BRK-7", "version": "b" }] }));
    assert!(got["fields"].as_array().unwrap().iter().any(|f| f["key"] == "weight"), "{got}");
    assert!(refused(&t.app, "compare", json!({ "versions": [{ "item": "BRK-7", "version": "C" }, { "item": "BRK-7" }] })).contains("A, B"));
}

#[test]
fn the_sample_can_be_looked_through_and_cleared() {
    let app = open("ko");
    assert!(refused(&app, "samples", json!({ "action": "clear" })).contains("no example"));
    tool(&app, "samples", json!({ "action": "load" }));
    for what in ["items", "changes", "lots", "suppliers", "deliveries", "confirmations"] {
        let rows = tool(&app, what, json!({}))["rows"].clone();
        assert!(!rows.as_array().unwrap().is_empty(), "{what}");
        if what == "changes" {
            rows.as_array().unwrap().iter().for_each(|c| drop(tool(&app, "changes", json!({ "change": c["number"] }))));
        }
        if what == "lots" {
            rows.as_array().unwrap().iter().for_each(|l| drop(tool(&app, "lots", json!({ "lot": l["number"] }))));
        }
    }
    let open_one = tool(&app, "changes", json!({ "state": "open" }))["rows"][0]["number"].clone();
    agreed(&app, "edit_change", json!({ "action": "approve", "change": open_one }));
    agreed(&app, "samples", json!({ "action": "clear" }));
    assert_eq!(tool(&app, "items", json!({}))["total"], 0);
}

#[test]
fn a_true_text_about_a_change_is_kept() {
    let app = open("ko");
    app.call("sample.load", &json!({})).unwrap();
    for told in [
        "모터 브래킷 100-00001이 A에서 B로 바뀌어요. 새 버전에는 볼트 구멍 6개가 있어요.",
        "모터 브래킷 도면(700-00001)은 버전 A에서 B로 바뀌어요. 도면 파일이 700-00001_A.svg에서 700-00001_B.svg로 바뀌었어요.",
        "구동부(800-00001)는 버전 A에서 B로 바뀌어요. 축 하우징(100-00002)은 버전 A에서 B로 바뀌었고, 육각볼트 M6×20(400-00001)과 잠금 너트 M6(400-00002)의 수량이 4에서 6으로 늘었어요.",
        "ECO-00003 변경 내용이에요. 새 버전은 LOT-00005부터 쓰고, 기존 버전은 A 예요.",
    ] {
        answers(&app, vec![json!({ "parts": [{ "number": "", "text": told }] })]);
        assert_eq!(app.call("ai.words", &json!({ "kind": "change", "id": 3, "lang": "ko" })).unwrap()["by"], "model", "{told}");
    }
    answers(&app, vec![json!({ "parts": [{ "number": "", "text": "모터 브래킷 100-00001이 A에서 C로 바뀌어요." }] })]);
    assert_eq!(app.call("ai.words", &json!({ "kind": "change", "id": 3, "lang": "ko" })).unwrap()["by"], "rules");
}

// ---------- what the review found ----------

#[test]
fn a_number_of_a_supplier_day_is_read_with_its_time() {
    let day = |text: &str, way: Way| dates::find(text, TODAY, "ko", way).into_iter().map(|f| f.day).collect::<Vec<_>>();
    assert_eq!(day("29일 오후 3시 20분에 확인했습니다", Way::Past), [Some("2026-12-29".to_string())]);
    assert_eq!(day("29일 15:20 확인", Way::Past), [Some("2026-12-29".to_string())]);
    assert_eq!(day("29일 3시20분 확인", Way::Past), [Some("2026-12-29".to_string())]);
    assert_eq!(day("1월 10일부터 적용하고 옛 도면은 1월 5일까지", Way::Next), [Some("2027-01-10".to_string()), Some("2027-01-05".to_string())]);
    assert_eq!(day("3일 2시간 뒤", Way::Next), []);
    assert_eq!(dates::bare("29일", TODAY, "ko", Way::Past), Some(Some("2026-12-29".into())));
    assert_eq!(day("26년 2월 5일", Way::Next), [Some("2026-02-05".to_string())]);
    assert_eq!(day("27년 1월 말", Way::Next), [Some("2027-01-31".to_string())]);
    assert_eq!(dates::find("Feb 5, '27", TODAY, "en", Way::Next)[0].day.as_deref(), Some("2027-02-05"));
}

fn reply(t: &Told, text: &str, row: Value) -> Value {
    let whole = with(json!({ "ref": t.line, "kind": "confirmed", "version": "", "day": "", "time": "", "person": "", "quote": text }), row);
    answers(&t.app, vec![json!({ "rows": [whole], "missing": [] })]);
    call(&t.app, "ai.reply", json!({ "text": text }))
}

#[test]
fn the_day_and_time_of_an_answer_are_kept_or_told() {
    let t = told("ko");
    call(&t.app, "deliveries.sent", json!({ "id": t.delivery, "how": "mail" }));
    let got = reply(&t, "29일 오후 3시 20분에 확인했습니다", json!({ "day": "29일", "time": "오후 3시 20분" }));
    let r = &got["rows"][0];
    assert!(r["day"].as_str().unwrap().ends_with("-29"), "{got}");
    assert_eq!((&r["time"], &r["kind"], &got["notes"]), (&json!("15:20"), &json!("confirmed"), &json!([])));
    let got = reply(&t, "2월 30일에 확인했습니다", json!({ "day": "2월 30일" }));
    assert_eq!((&got["rows"][0]["day"], &got["notes"]), (&json!(null), &json!(["note.no_date"])));
    let got = reply(&t, "어제 3시에 확인했습니다", json!({ "day": "어제", "time": "3시" }));
    assert_eq!((&got["rows"][0]["time"], &got["notes"]), (&json!(null), &json!(["note.time_open"])));
    let got = reply(&t, "내일 자로 확인했습니다", json!({ "day": "내일" }));
    assert_eq!((&got["rows"][0]["day"], &got["notes"]), (&json!(null), &json!(["note.day_ahead"])));
}

#[test]
fn days_of_a_change_are_not_moved_or_made_up() {
    let app = open("ko");
    silent(&app);
    let year = call(&app, "state", json!({}))["today"].as_str().unwrap()[..4].parse::<i32>().unwrap() + 1;
    let got = read_change(&app, &format!("{year}년 1월 10일부터 적용하고 옛 도면은 {year}년 1월 5일까지"));
    let day = |k: &str| got["eff"][k].as_str().unwrap()[5..].to_string();
    assert_eq!((day("start"), day("end"), &got["notes"]), ("01-10".into(), "01-05".into(), &json!(["note.days_crossed"])));
    answers(&app, vec![with(no_change(), json!({ "start": "설 연휴 지나고", "start_day": "1999-01-20" }))]);
    let got = read_change(&app, "설 연휴 지나고 새 도면을 씁시다");
    assert_eq!((&got["by"], &got["eff"]["start"], &got["notes"]), (&json!("model"), &json!(null), &json!(["note.day_unread"])));
    answers(&app, vec![with(no_change(), json!({ "start": "설 연휴 지나고", "start_day": "2999-01-20" }))]);
    assert_eq!(read_change(&app, "설 연휴 지나고 새 도면을 씁시다")["eff"]["start"], "2999-01-20");
}

#[test]
fn what_falls_away_from_an_answer_is_told() {
    let app = open("ko");
    let (bracket, wheel) = (item(&app, "모터 브라켓", "made", ""), item(&app, "바퀴", "bought", ""));
    supplier(&app, "한빛정밀", "");
    let (a, b) = (number(&app, bracket), number(&app, wheel));
    let text = format!("브라켓 두께를, 3T 로 바꿉시다. {b} 도 봅시다. 한빛정밀에 전달.");
    // A comma and a space are no reason to lose the row. Other words are.
    let close = json!({ "items": [{ "number": a, "quote": "브라켓 두께를 3T로 바꿉시다" }], "suppliers": [{ "name": "한빛정밀", "quote": "꼭 알려 주기로 했음" }] });
    answers(&app, vec![with(no_change(), close)]);
    let got = read_change(&app, &text);
    assert_eq!((got["lines"].as_array().unwrap().len(), &got["lines"][0]["item"]["id"]), (1, &json!(bracket)));
    assert_eq!(got["missing"], json!(["한빛정밀", format!("{b} 바퀴")]));
    for bad in [json!({}), json!([]), with(no_change(), json!({ "items": "없음" })), with(no_change(), json!({ "descr": 3 }))] {
        answers(&app, vec![bad]);
        let got = read_change(&app, &text);
        assert_eq!((&got["by"], &got["lines"][0]["item"]["id"]), (&json!("rules"), &json!(wheel)));
    }

    let t = told("ko");
    call(&t.app, "deliveries.sent", json!({ "id": t.delivery, "how": "mail" }));
    let named = format!("{} 모터 브라켓", number(&t.app, t.bracket));
    assert_eq!(reply(&t, "확인했습니다", json!({ "quote": "다른 말로 지어낸 문장" }))["missing"], json!([named]));
    answers(&t.app, vec![json!({ "rows": [], "missing": [] })]);
    assert_eq!(call(&t.app, "ai.reply", json!({ "text": format!("{} 받았어요", number(&t.app, t.bracket)) }))["missing"], json!([named]));
    answers(&t.app, vec![json!({})]);
    assert_eq!(call(&t.app, "ai.reply", json!({ "text": "확인" }))["by"], "rules");
}

#[test]
fn a_long_table_is_asked_in_parts_and_counts_what_was_not() {
    let app = open("ko");
    let bolt = item(&app, "육각볼트 M4×10", "fastener", "");
    let code = number(&app, bolt);
    let rows: Vec<Value> = (0..450).map(|n| json!([format!("볼트 M4x10{}", " ".repeat(n % 2)), "1"])).collect();
    let ask = |broken: i64| {
        let code = code.clone();
        app.host.stand_in(move |_, p| {
            let input: Value = plugin_kit::serde_json::from_str(p["input"].as_str().unwrap()).unwrap();
            let lines: Vec<i64> = input["rows"].as_array().unwrap().iter().map(|r| r["line"].as_i64().unwrap()).collect();
            if lines.contains(&broken) { Err("timed out".into()) } else { Ok(json!({ "value": { "rows": lines.iter().map(|l| json!({ "line": l, "number": code })).collect::<Vec<_>>() } })) }
        });
        call(&app, "ai.sheet", json!({ "rows": rows, "header": null, "columns": ["name", "qty"] }))
    };
    let linked = |got: &Value| got["rows"].as_array().unwrap().iter().filter(|r| r["how"] == "ai").count();
    let got = ask(-1);
    assert_eq!((&got["by"], &got["unseen"], linked(&got)), (&json!("model"), &json!(0), 450));
    let got = ask(449);
    assert_eq!((&got["by"], &got["unseen"], linked(&got)), (&json!("model"), &json!(50), 400));
}

#[test]
fn a_confirmation_of_another_version_is_refused() {
    let t = told("ko");
    call(&t.app, "deliveries.sent", json!({ "id": t.delivery, "how": "mail" }));
    let mark = |version: &str| json!({ "action": "mark_confirmed", "delivery": t.delivery, "items": [{ "item": "BRK-7", "version": version }] });
    let said = refused(&t.app, "edit_delivery", mark("A"));
    assert!(said.contains("in version B, not A"), "{said}");
    assert!(tool(&t.app, "edit_delivery", mark("b"))["lines"][0]["confirmed"].is_object());
}

#[test]
fn a_lot_number_below_one_is_refused() {
    let t = told("ko");
    for lot in [json!(-5), json!("-5"), json!("LOT--5"), json!(0), json!("lot 1.5")] {
        let args = json!({ "action": "set_effect", "item": "BRK-7", "lot": lot });
        assert!(t.app.card("design_bom_edit_item", &args, "ko").unwrap_err().1.contains("no lot number"), "{lot}");
    }
    assert!(refused(&t.app, "edit_change", json!({ "action": "add", "name": "x", "items": [{ "item": "BRK-7" }], "effect": { "lot": -3 } })).contains("no lot number"));
    let saved = tool(&t.app, "edit_change", json!({ "action": "add", "name": "x", "items": [{ "item": "BRK-7" }], "effect": { "lot": "LOT-00005" } }));
    assert_eq!(saved["eff"]["lot"], 5);
}

#[test]
fn a_decimal_comma_is_no_thousand() {
    let app = open("ko");
    let cart = item(&app, "카트", "product", "");
    item(&app, "각관", "raw", "P-1");
    let qty = |v: &Value| v["rows"][0]["qty"].clone();
    assert_eq!(qty(&tool(&app, "edit_bom", json!({ "action": "lines", "item": cart, "add": [{ "item": "P-1", "qty": "1,25" }] }))), "1.25");
    assert_eq!(qty(&tool(&app, "edit_bom", json!({ "action": "lines", "item": cart, "change": [{ "item": "P-1", "qty": "1,000" }] }))), "1000");
    let made = tool(&app, "edit_bom", json!({ "action": "import", "item": cart, "mode": "replace", "table": "품번;수량\nP-1;0,5" }));
    assert_eq!((&made["put"], &made["bom"][0]["qty"]), (&json!(1), &json!("0.5")));
    assert_eq!(tool(&app, "edit_item", json!({ "action": "update", "item": "P-1", "weight": "0,5" }))["item"]["id"], call(&app, "items.get", json!({ "id": 2 }))["id"]);
    assert_eq!(call(&app, "items.get", json!({ "id": 2 }))["weight"], "0.5");
}

#[test]
fn rows_inside_a_row_left_out_are_not_lost_in_silence() {
    let app = open("ko");
    let cart = item(&app, "카트", "product", "");
    let table = "단계\t이름\t수량\n1\t조립 A\t1\n2\t부품 a\t1\n2\t부품 b\t1\n1\t부품 c\t1";
    let ask = |how: &str| tool(&app, "edit_bom", json!({ "action": "import", "item": cart, "table": table, "rows": [{ "line": 1, "do": how }] }));
    let got = ask("skip");
    assert_eq!((&got["imported"], got["inside"].as_array().unwrap().len()), (&json!(false), 2));
    let whole = app.tool("design_bom_edit_bom", &json!({ "action": "import", "item": cart, "table": table, "rows": [{ "line": 1, "do": "skip_all" }] }), None, false).unwrap();
    assert!(whole["summary"].as_str().unwrap().starts_with("1 rows put in, 1 items made."), "{whole}");
    assert_eq!(whole["result"]["bom"].as_array().unwrap().len(), 1);
}

#[test]
fn an_assembly_that_keeps_its_bom_is_named_after_an_import() {
    let app = open("ko");
    let (cart, frame, bolt) = (item(&app, "카트", "product", ""), item(&app, "프레임", "assembly", "F-1"), item(&app, "볼트", "fastener", "B-1"));
    call(&app, "items.save", json!({ "id": frame, "bom": [{ "item": bolt, "qty": "2" }] }));
    release(&app, &[bolt, frame], "prod", json!({}), &[]);
    let table = "단계\t품번\t이름\t수량\n1\tF-1\t프레임\t1\n2\t\t새 부품\t3";
    let whole = app.tool("design_bom_edit_bom", &json!({ "action": "import", "item": cart, "table": table }), None, false).unwrap();
    let said = whole["summary"].as_str().unwrap();
    assert!(said.starts_with("1 rows put in, 0 items made. 1 rows were not put in") && said.contains("프레임"), "{said}");
}

#[test]
fn a_part_in_two_versions_is_named_by_its_version() {
    let app = open("ko");
    let (cart, bolt) = (item(&app, "카트", "product", ""), item(&app, "볼트", "fastener", "B-1"));
    release(&app, &[bolt], "prod", json!({}), &[]);
    let first = call(&app, "items.get", json!({ "id": bolt }))["last"]["rel"].clone();
    call(&app, "items.save", json!({ "id": bolt, "descr": "새것" }));
    release(&app, &[bolt], "prod", json!({}), &[]);
    call(&app, "items.save", json!({ "id": cart, "bom": [{ "item": bolt, "qty": "2", "pin": first, "seq": "1" }, { "item": bolt, "qty": "3", "seq": "2" }] }));
    release(&app, &[cart], "prod", json!({}), &[]);
    let lot = |part: Value| json!({ "action": "add", "item": cart, "quantity": 10, "due": "2027-03-01", "part_quantities": [part] });
    let said = refused(&app, "edit_lot", lot(json!({ "item": "B-1", "quantity": 7 })));
    assert!(said.contains("version A and B") || said.contains("version B and A"), "{said}");
    let made = tool(&app, "edit_lot", lot(json!({ "item": "B-1", "version": "A", "quantity": 7 })));
    let of = |rev: &str| made["rows"].as_array().unwrap().iter().find(|r| r["rev"] == rev).unwrap()["qty"].clone();
    assert_eq!((of("A"), of("B")), (json!("7"), json!("30")));
    let off = tool(&app, "edit_lot", lot(json!({ "item": "B-1", "version": "B", "quantity": 0 })));
    assert_eq!(off["rows"].as_array().unwrap().iter().filter(|r| r["qty"] == "0").count(), 1);
}

#[test]
fn a_tool_never_says_it_did_what_it_did_not() {
    let t = told("ko");
    let change = |number: &str| json!({ "action": "update", "delivery": t.delivery, "change": number });
    assert_eq!(tool(&t.app, "edit_delivery", change("ECO-1"))["change"]["number"], "ECO-00001");
    assert!(refused(&t.app, "edit_delivery", json!({ "action": "update", "delivery": t.delivery })).contains("Nothing to change"));
    tool(&t.app, "edit_delivery", json!({ "action": "mark_sent", "delivery": t.delivery }));
    let mark = |more: Value| with(json!({ "action": "mark_confirmed", "delivery": t.delivery }), more);
    assert!(!refused(&t.app, "edit_delivery", mark(json!({ "day": "2026-02-30" }))).contains("error."));
    assert!(!refused(&t.app, "edit_delivery", mark(json!({ "day": "2026-12-01", "time": "25:00" }))).contains("error."));
    let said = t.app.tool("design_bom_edit_delivery", &mark(json!({})), None, false).unwrap()["summary"].as_str().unwrap().to_string();
    assert!(said.starts_with("1 items marked as confirmed."), "{said}");
    assert!(refused(&t.app, "edit_delivery", mark(json!({}))).contains("already"));

    let said = refused(&t.app, "edit_change", json!({ "action": "add", "name": "x", "items": [{ "item": "BRK-7", "status": "design", "version": "B2" }] }));
    assert!(said.contains("cannot get the status `design`"), "{said}");
    assert!(refused(&t.app, "edit_change", json!({ "action": "add", "name": "x", "items": [{ "item": "BRK-7", "version": "F" }] })).contains("gets version C"));
    assert!(refused(&t.app, "edit_change", json!({ "action": "add", "name": "x", "kind": "dco", "items": [{ "item": "BRK-7", "status": "old" }] })).contains("document change"));
    assert_eq!(call(&t.app, "changes.list", json!({}))["total"], 2);

    let cart = item(&t.app, "카트", "product", "");
    let mixed = json!({ "action": "import", "item": cart, "table": "품번\t수량\nBRK-7\t1", "add": [{ "item": "BRK-7", "qty": 1 }], "remove": [1] });
    assert!(refused(&t.app, "edit_bom", mixed).contains("not used by `import`"));
    assert_eq!(call(&t.app, "bom.tree", json!({ "id": cart }))["rows"], json!([]));

    assert!(refused(&t.app, "edit_item", json!({ "action": "save_version", "item": cart })).contains("needs `version`"));
    let kept = tool(&t.app, "edit_item", json!({ "action": "save_version", "item": cart, "version": 3 }));
    assert_eq!(kept["item"]["rev"], "3");

    for (args, why) in [(json!({ "end": "2027-01-05" }), ""), (json!({ "start": "2027-01-10", "end": "2027-01-05" }), ""), (json!({ "start": "2027-02-30" }), ""), (json!({ "start": 5 }), "`start` must be string")] {
        let args = with(json!({ "action": "set_effect", "item": "BRK-7" }), args);
        let said = t.app.card("design_bom_edit_item", &args, "ko").unwrap_err().1;
        assert!(said.contains(why) && !said.contains("error."), "{said}");
    }
    let clear = json!({ "action": "clear_effect", "item": "BRK-7", "start": "2027-01-01" });
    assert!(t.app.card("design_bom_edit_item", &clear, "ko").unwrap_err().1.contains("not used by `clear_effect`"));
}

#[test]
fn arguments_a_tool_would_drop_are_refused() {
    let t = told("ko");
    for (name, args, why) in [
        ("edit_item", json!({ "action": "update", "item": "BRK-7", "unit": "box" }), "must be one of"),
        ("edit_item", json!({ "action": "update", "item": "BRK-7", "price": 3 }), "no `price`"),
        ("edit_item", json!({ "action": "copy", "item": "BRK-7", "category": "raw" }), "not used by `copy`"),
        ("edit_supplier", json!({ "action": "update", "supplier": "한빛정밀", "person": "가".repeat(121) }), "120 characters"),
        ("edit_supplier", json!({ "action": "update", "supplier": "한빛정밀" }), "Nothing to save"),
        ("edit_change", json!({ "action": "update", "change": "ECO-1", "remove_items": ["BRK-7"] }), "is not a draft"),
        ("edit_change", json!({ "action": "add", "name": "x", "effect": { "at_once": true, "start": "2027-01-01" } }), "at_once"),
        ("edit_drawing", json!({ "action": "pin", "item": "BRK-7", "drawings": ["BRK-7"] }), "needs `version`"),
        ("deliveries", json!({ "query": "한빛" }), "no `query`"),
        ("lots", json!({ "state": "draft" }), "must be one of wait"),
        ("items", json!({ "item": "BRK-7", "kind": "part" }), "not used by one item"),
        ("items", json!({ "query": "브라켓", "show": ["bom"] }), "not used by a list without `item`"),
        ("deliveries", json!({ "words_in": "ko" }), "not used by a list without `delivery`"),
        ("confirmations", json!({ "item": "BRK-7", "supplier": "한빛정밀", "limit": 3 }), "not used by an item with a supplier"),
        ("items", json!({ "limit": 0 }), "must be 1 to 300"),
        ("items", json!({ "limit": "5" }), "must be integer"),
        ("lots", json!({ "old_only": "false" }), "must be boolean"),
        ("edit_lot", json!({ "action": "add", "item": "BRK-7", "quantity": 2.0, "due": "2027-01-10" }), "must be integer"),
        ("edit_lot", json!({ "action": "update", "lot": 1, "item": "BRK-7" }), "not used by `update`"),
        ("edit_bom", json!({ "action": "lines", "item": "BRK-7", "add": [{ "item": "BRK-7", "qty": 1, "price": 2 }] }), "no `price`"),
        ("edit_bom", json!({ "action": "import", "item": "BRK-7" }), "needs a `table` or a `file`"),
        ("edit_change", json!({ "action": "add", "name": "x", "items": [{ "item": "BRK-7", "state": "prod" }] }), "no `state`"),
        ("settings", json!({ "action": "set" }), "Nothing to change"),
        ("dates", json!({ "from": "2027-02-01", "to": "2027-01-01" }), "not after `to`"),
        ("dates", json!({ "from": "2027-02-30", "to": "2027-03-01" }), "days that exist"),
        ("dates", json!({ "from": "2027-01-01" }), "`to` is missing"),
        ("export", json!({ "what": "history", "item": "BRK-7", "version": "A" }), "not used by `history`"),
    ] {
        let said = refused(&t.app, name, args);
        assert!(said.contains(why), "{name}: {said}");
    }
}

#[test]
fn a_kept_text_keeps_its_lines() {
    let app = open("ko");
    app.call("sample.load", &json!({})).unwrap();
    answers(&app, vec![json!({ "parts": [{ "number": "", "text": "모터 브래킷(100-00001)은 볼트 구멍이 6개예요.\n구동부(800-00001)는 축 하우징(100-00002)이 바뀌었어요. 볼트도 늘었어요." }] })]);
    let text = app.call("ai.words", &json!({ "kind": "change", "id": 3, "lang": "ko" })).unwrap()["text"].as_str().unwrap().to_string();
    assert!(text.contains("6개예요.\n구동부") && text.contains("바뀌었어요. 볼트도"), "{text}");
}

#[test]
fn confirmations_and_settings_are_read_and_changed() {
    let t = told("ko");
    tool(&t.app, "edit_delivery", json!({ "action": "mark_sent", "delivery": t.delivery }));
    let waiting = || tool(&t.app, "confirmations", json!({ "supplier": "한빛정밀", "need_only": true }))["rows"].as_array().unwrap().len();
    assert_eq!(waiting(), 1);
    tool(&t.app, "edit_supplier", json!({ "action": "update", "supplier": "한빛정밀", "stopped_items": ["BRK-7"] }));
    assert_eq!(waiting(), 0);
    let pair = tool(&t.app, "confirmations", json!({ "supplier": "한빛정밀", "item": "BRK-7" }));
    assert_eq!((&pair["stopped"], &pair["log"][0]["kind"]), (&json!(true), &json!("sent")));

    let set = tool(&t.app, "settings", json!({ "action": "set", "name": "가람" }));
    assert_eq!((&set["settings"], &set["before"]), (&json!({ "name": "가람", "notify": true }), &json!({ "name": "", "notify": true })));
    tool(&t.app, "settings", json!({ "action": "set", "notify": false }));
    assert_eq!(tool(&t.app, "overview", json!({}))["settings"], json!({ "name": "가람", "notify": false }));
}

/// `stored.sql` is what 0.1.0 wrote: a released product, a lot, a delivery with its answer, a draft and the settings.
#[test]
fn what_an_earlier_version_kept_is_still_there() {
    let app = open("ko");
    let file = app.env().db;
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let c = plugin_kit::rusqlite::Connection::open(&file).unwrap();
    c.execute_batch(include_str!("stored.sql")).unwrap();
    c.pragma_update(None, "user_version", 1).unwrap();
    drop(c);

    let now = tool(&app, "overview", json!({}));
    assert_eq!((&now["settings"], &now["next_lot"]), (&json!({ "name": "가람", "notify": false }), &json!("LOT-00002")));
    let part = tool(&app, "items", json!({ "item": "BRK-7", "show": ["history", "lots"] }));
    let drawing = tool(&app, "items", json!({ "item": "브라켓 도면", "show": ["files"] }));
    assert_eq!((&part["item"]["descr"], &part["item"]["rev"], &drawing["files"]["rows"][0]["name"]), (&json!("구멍 6개"), &json!("A"), &json!("a.svg")));
    let cart = tool(&app, "items", json!({ "item": "카트", "show": ["bom"] }));
    let bom: Vec<(&Value, &Value)> = cart["bom"]["rows"].as_array().unwrap().iter().map(|r| (&r["qty"], &r["note"])).collect();
    assert_eq!(bom, [(&json!("4"), &json!("")), (&json!("1.5"), &json!("메모"))]);
    let lot = tool(&app, "lots", json!({ "lot": "LOT-1" }));
    assert_eq!((&lot["state"], &lot["qty"], &lot["rows"][1]["qty"]), (&json!("run"), &json!(10), &json!("15")));
    let sent = tool(&app, "deliveries", json!({ "state": "sent" }))["rows"][0].clone();
    assert_eq!((&sent["supplier"]["name"], &sent["lines"][0]["confirmed"]["note"]), (&json!("한빛정밀"), &json!("확인했습니다")));
    let draft = tool(&app, "changes", json!({ "change": "ECO-2" }));
    assert_eq!((&draft["eff"]["start"], &draft["eff"]["lot"], &draft["approvers"][0]["name"]), (&json!("2027-02-01"), &json!(12), &json!("가람")));

    agreed(&app, "edit_change", json!({ "action": "submit", "change": "ECO-2" }));
    assert_eq!(agreed(&app, "edit_change", json!({ "action": "approve", "change": "ECO-2" }))["result"], "approved");
    let differs = tool(&app, "compare", json!({ "versions": [{ "item": "BRK-7", "version": "A" }, { "item": "BRK-7", "version": "B" }] }));
    assert!(differs["fields"].as_array().unwrap().iter().any(|f| f["key"] == "descr"), "{differs}");
}
