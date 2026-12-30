use super::*;
use crate::rpc::Fault;
use std::io::Write as _;

const TODAY: &str = "2026-12-30";

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn desk(app: &App) -> Desk {
    Desk::at(app, day(TODAY))
}

fn call(app: &App, name: &str, args: Value) -> Rpc {
    call_on(app, &desk(app), name, &args)
}

/// Opens a table whose cells are cut at `|`.
fn opened(app: &App, file: &str, table: &str) -> Value {
    let text = table.trim().lines().map(|l| l.trim().split('|').map(str::trim).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n");
    file_with(app, file, text.as_bytes()).unwrap()
}

/// Puts a file where the screen puts those a person picks, and opens it.
fn file_with(app: &App, name: &str, bytes: &[u8]) -> Rpc {
    let id = files::key();
    let dir = app.env().data.join("files").join(&id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(name), bytes).unwrap();
    app.db()?.execute("INSERT INTO files (id, name, size, at) VALUES (?1, ?2, ?3, 0)", (&id, name, bytes.len() as i64))?;
    call(app, "import.open", json!({ "file": id }))
}

fn read_with(app: &App, open: &Value, plan: &Value, replace: bool) -> Value {
    call(app, "import.read", json!({ "key": open["key"], "sheet": 0, "plan": plan, "replace": replace })).unwrap()
}

fn read(app: &App, open: &Value) -> Value {
    read_with(app, open, &open["sheets"][0]["plan"], true)
}

fn save_view(app: &App, open: &Value, view: &Value) -> Value {
    call(app, "import.save", json!({ "key": open["key"], "sheet": 0, "plan": view["plan"], "replace": true, "counts": view["counts"] })).unwrap()
}

fn put(app: &App, file: &str, table: &str) -> Value {
    let open = opened(app, file, table);
    let view = read(app, &open);
    assert_eq!(view["stop"], Value::Null, "{view:#}");
    save_view(app, &open, &view)
}

fn number(app: &App, sql: &str) -> i64 {
    db::count(&app.db().unwrap(), sql, []).unwrap()
}

fn answers(app: &App, answer: Value) {
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| Ok(json!({ "value": answer })).map(|v: Value| v)));
}

fn days(view: &Value) -> Vec<String> {
    view["cols"].as_array().unwrap().iter().filter_map(|c| c["day"].as_str().map(String::from)).collect()
}

fn whys(view: &Value) -> Vec<&str> {
    view["cols"].as_array().unwrap().iter().map(|c| c["why"].as_str().unwrap_or("")).collect()
}

fn looks(view: &Value, row: usize) -> Vec<&str> {
    view["rows"][row]["looks"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect()
}

// Days

fn resolved(text: &str, today: &str) -> Day {
    dates::resolve(dates::parse(text, Order::Ymd).unwrap(), None, day(today))
}

#[test]
fn reads_days_in_every_form() {
    for text in ["2024-09-01", "2024.9.1", "2024. 9. 1.", "2024/9/1", "20240901", "24.9.1", "2024년 9월 1일", "2024年9月1日", "2024-09-01 (일)", "2024-09-01 19:30", "Sep 1, 2024", "1 septembre 2024", "1 de septiembre de 2024", "1 de setembro de 2024", "1er sept. 2024"] {
        assert_eq!(resolved(text, TODAY), Day::On(day("2024-09-01")), "{text}");
    }
    for text in ["9/1", "9월 1일", "9-1", "9.1", "9月1日", "9/1 (화)", "(화) 9/1", "9/1\n화", "화 9/1", "Sep 1", "9월 1일 화요일"] {
        assert_eq!(resolved(text, TODAY), Day::On(day("2026-09-01")), "{text}");
    }
    for (text, wd) in [("1", None), ("1일", None), ("1 (목)", Some(Weekday::Thu)), ("1(목)", Some(Weekday::Thu)), ("1\n목", Some(Weekday::Thu)), ("1 (木)", Some(Weekday::Thu)), ("1 (Thu)", Some(Weekday::Thu)), ("1 (jeu.)", Some(Weekday::Thu)), ("1 (周四)", Some(Weekday::Thu)), ("1 (四)", Some(Weekday::Thu))] {
        assert_eq!(dates::parse(text, Order::Ymd), Some(Raw { d: 1, wd, ..Raw::default() }), "{text}");
    }
    for text in ["", "이름", "0", "32", "13/40", "12월", "9月", "1회", "월말 평가", "85점", "1차", "12월 1주차", "2026-13-01", "총 3회"] {
        assert_eq!(dates::parse(text, Order::Ymd), None, "{text}");
    }
}

#[test]
fn finds_the_year_nobody_wrote() {
    assert_eq!(resolved("12/28", "2027-01-05"), Day::On(day("2026-12-28")));
    assert_eq!(resolved("12/1 (월)", TODAY), Day::On(day("2025-12-01")));
    assert_eq!(resolved("12/1", TODAY), Day::On(day("2026-12-01")));
    assert_eq!(resolved("2/29", TODAY), Day::On(day("2024-02-29")));
    assert_eq!(resolved("11월 31일", TODAY), Day::Missing);
    assert_eq!(resolved("2026-11-31", TODAY), Day::Missing);
    assert_eq!(resolved("2024-09-01 (목)", TODAY), Day::OtherWeekday(day("2024-09-01")));
}

#[test]
fn bare_days_go_on_to_the_next_month() {
    let run = |heads: &[&str], base| {
        let heads: Vec<(Raw, Option<Month>)> = heads.iter().map(|h| (dates::parse(h, Order::Ymd).unwrap(), None)).collect();
        dates::run(&heads, base, day("2027-02-01")).into_iter().map(|d| d.date().map_or("-".into(), |d| d.to_string())).collect::<Vec<_>>()
    };
    assert_eq!(run(&["27", "30", "2", "4"], Some((2026, 11))), ["2026-11-27", "2026-11-30", "2026-12-02", "2026-12-04"]);
    assert_eq!(run(&["30", "1"], Some((2026, 12))), ["2026-12-30", "2027-01-01"]);
    assert_eq!(run(&["31"], Some((2026, 11))), ["-"]);
    assert_eq!(run(&["1", "2"], None), ["-", "-"]);
    // The same day of the month and the same weekday: two lessons on one day.
    assert_eq!(run(&["2 (수)", "2 (수)", "4 (금)"], Some((2026, 12))), ["2026-12-02", "2026-12-02", "2026-12-04"]);
    assert_eq!(run(&["12/28", "12/30", "1/4"], None), ["2026-12-28", "2026-12-30", "2027-01-04"]);
}

#[test]
fn slashes_follow_the_language_and_the_sheet() {
    let read = |text: &str, order| dates::resolve(dates::parse(text, order).unwrap(), None, day(TODAY)).date().unwrap().to_string();
    assert_eq!(read("5/9", Order::Dmy), "2026-09-05");
    assert_eq!(read("05/09/2026", Order::Dmy), "2026-09-05");
    assert_eq!(read("05/09/2026", Order::Mdy), "2026-05-09");
    assert_eq!(read("13/9", Order::Mdy), "2026-09-13");
    assert_eq!(dates::order_of("en", ["5/9", "13/9"].into_iter()), Order::Dmy);
    assert_eq!(dates::order_of("fr", ["5/9"].into_iter()), Order::Dmy);
    assert_eq!(dates::order_of("fr", ["9/25"].into_iter()), Order::Mdy);
    assert_eq!(dates::order_of("ko", ["9/25"].into_iter()), Order::Ymd);
}

#[test]
fn finds_the_month_of_a_title() {
    let month = |text: &str| dates::month(text, Order::Ymd);
    for text in ["2024-09", "2024.9", "2024년 9월 출석부", "출석부_202409", "2024年9月", "September 2024", "2024-09-01 ~ 2024-09-30", "2024-09 출석부", "24년 9월"] {
        assert_eq!(month(text), Some((Some(2024), 9)), "{text}");
    }
    assert_eq!(month("과학반_출석부_11월"), Some((None, 11)));
    for text in ["2024-1학기", "2024년 1학기", "중등 A반 3학년", "Marketing 1", "시트1"] {
        assert_eq!(month(text), None, "{text}");
    }
    assert_eq!(dates::year_for(11, None, day(TODAY)), 2026);
    assert_eq!(dates::year_for(12, None, day("2027-01-05")), 2026);
}

// Words

#[test]
fn knows_the_signs_every_school_uses_the_same_way() {
    let app = App::test("ko");
    let words = desk(&app).words;
    let is = |code: Option<u8>, signs: &str| signs.split('|').for_each(|s| assert_eq!(words.state(&sheet::sign(s)), code, "{s}"));
    is(Some(sheet::PRESENT), "출석|출|○|O|o|◯|●|✓|✔|V|v|수업 종료|present|P|19:30 ~ 21:30|출석\n19:30 ~ 21:30|출석 19:30|出席|présent|presente|到");
    is(Some(sheet::LATE), "지각|지|late|L|출석(지각)|지각 10분|출석\u{ff08}지각\u{ff09}|遅刻|迟到|retard|tarde|atraso");
    is(Some(sheet::MAKEUP), "보강|보|makeup|출석(보강)|補講|补课");
    is(Some(sheet::EARLY), "조퇴|조|early leave|早退|départ anticipé");
    is(Some(sheet::ABSENT), "결석|결|×|X|x|absent|A|무단결석|병결|결석(병결)|欠席|缺席|falta|미출석");
    is(Some(sheet::NOTHING), "-|휴강");
    is(None, "△|/|1|0|공결|?|R|later");
    assert_eq!(sheet::sign("19:30 ~ 21:30"), sheet::TIME);
    let words = desk(&App::test("fr")).words;
    assert_eq!((words.state("R"), words.state("△")), (Some(sheet::LATE), None));
}

#[test]
fn every_language_reads_the_signs_it_writes() {
    for lang in crate::LANGS {
        let words = desk(&App::test(lang)).words;
        for code in sheet::PRESENT..=sheet::ABSENT {
            assert_eq!(words.state(sheet::short(lang, code)), Some(code), "{lang} {code}");
        }
    }
}

#[test]
fn reads_scores() {
    let words = desk(&App::test("ko")).words;
    for (text, want) in [("85", 850), ("85.5", 855), ("85,5", 855), ("85점", 850), ("18개", 180), ("85.56", 855), ("87.59점", 875), ("0", 0), ("８５", 850), ("85 pts", 850), ("1,000", 10000)] {
        assert_eq!(words.score(text), Score::Of(want, None), "{text}");
    }
    assert_eq!(words.score("18/20"), Score::Of(180, Some(20)));
    assert_eq!(words.score("18개 / 20개"), Score::Of(180, Some(20)));
    for text in ["", "-", "결시", "미응시", "불참", "absent", "欠席", "缺考"] {
        assert_eq!(words.score(text), Score::Missed, "{text}");
    }
    for text in ["-5", "-5점", "??", "8.5.1"] {
        assert_eq!(words.score(text), Score::Bad, "{text}");
    }
    assert_eq!(words.score("풀이가 꼼꼼해요"), Score::Text);
}

#[test]
fn reads_full_marks_out_of_a_head() {
    let words = desk(&App::test("ko")).words;
    let read = |text: &str| words.full(text).map(|(n, count, at)| (n, count, sheet::cut(text, at)));
    for (text, n, count, rest) in [
        ("단어 퀴즈(20점)", 20, false, "단어 퀴즈"),
        ("단어 퀴즈 /20", 20, false, "단어 퀴즈"),
        ("단어 퀴즈(/20)", 20, false, "단어 퀴즈"),
        ("월말 평가 만점 20", 20, false, "월말 평가"),
        ("월말 평가 (만점: 50)", 50, false, "월말 평가"),
        ("100점 만점 모의고사", 100, false, "모의고사"),
        ("쪽지 시험 (20개)", 20, true, "쪽지 시험"),
        ("Quiz (20 pts)", 20, false, "Quiz"),
        ("Quiz out of 20", 20, false, "Quiz"),
        ("Interro sur 20", 20, false, "Interro"),
        ("小テスト（20点満点）", 20, false, "小テスト"),
        ("单词测验 满分20", 20, false, "单词测验"),
    ] {
        assert_eq!(read(text), Some((n, count, rest.into())), "{text}");
    }
    for text in ["월말 평가", "단어 12/20", "3개 단원 평가", "1차", "평가 (2)"] {
        assert_eq!(read(text), None, "{text}");
    }
}

#[test]
fn tells_the_kind_of_an_exam_by_its_name() {
    let words = desk(&App::test("ko")).words;
    for (kind, names) in [
        ("achievement", "성취도 평가|6월 모의고사|단원 평가|Mock exam|Unit test"),
        ("monthly", "월말 평가|월간 시험|Monthly test"),
        ("weekly", "주간 테스트|3주차 시험|Weekly check"),
        ("quiz", "단어 퀴즈|쪽지 시험|Vocab quiz|小テスト"),
        ("other", "말하기 발표|기말고사|Unity"),
    ] {
        names.split('|').for_each(|n| assert_eq!(words.kind(n), kind, "{n}"));
    }
}

// Files

#[test]
fn opens_only_tables() {
    let app = App::test("ko");
    let fails = |name: &str, bytes: &[u8]| file_with(&app, name, bytes).unwrap_err().1;
    assert_eq!(fails("출석부.pdf", b"%PDF-1.7"), "error.file_kind");
    assert_eq!(fails("출석부.hwp", b"x"), "error.file_kind");
    assert_eq!(fails("출석부.csv", b"%PDF-1.7"), "error.file_kind");
    assert_eq!(fails("출석부.xlsx", b"not a workbook\0"), "error.file_broken");
    assert_eq!(fails("출석부.xlsx", b"PK\x03\x04 cut off"), "error.file_broken");
    assert_eq!(fails("출석부.xls", &[0xd0, 0xcf, 0x11, 0xe0, 1, 2, 3]), "error.file_broken");
    assert_eq!(fails("출석부.xls", b"<html><table></table></html>"), "error.file_broken");
    assert_eq!(fails("메모.txt", "표가 아닌 글\n두 번째 줄".as_bytes()), "error.file_empty");
    assert_eq!(fails("빈.csv", b""), "error.file_empty");
    assert_eq!(fails("큰.csv", &vec![b'a'; (10 << 20) + 1]), "error.file_big");
    assert_eq!(fails("긴.csv", "a,b\n".repeat(2001).as_bytes()), "error.file_rows");
    assert_eq!(fails("넓은.csv", format!("{}\nb,c", "a,".repeat(200) + "a").as_bytes()), "error.file_rows");
    assert_eq!(call(&app, "import.open", json!({ "text": "가\t".repeat(100_001) })).unwrap_err().1, "error.text_big");
    assert_eq!(call(&app, "import.open", json!({ "file": "nothing" })).unwrap_err().1, "error.import_gone");
    assert_eq!(call(&app, "import.read", json!({ "key": "nothing", "sheet": 0 })).unwrap_err().1, "error.import_gone");
}

/// The container a workbook with a password is packed in, with the one stream that tells it.
fn locked_file() -> Vec<u8> {
    let mut out = vec![0u8; 512 * 4];
    let mut at = |i: usize, bytes: &[u8]| out[i..i + bytes.len()].copy_from_slice(bytes);
    at(0, &[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
    at(24, &[0x3e, 0, 3, 0, 0xfe, 0xff, 9, 0, 6, 0]);
    at(44, &1u32.to_le_bytes());
    at(48, &1u32.to_le_bytes());
    at(56, &4096u32.to_le_bytes());
    at(60, &0xffff_fffeu32.to_le_bytes());
    at(68, &0xffff_fffeu32.to_le_bytes());
    at(76, &0u32.to_le_bytes());
    (1..109).for_each(|i| at(76 + i * 4, &0xffff_ffffu32.to_le_bytes()));
    at(512, &0xffff_fffdu32.to_le_bytes());
    at(516, &0xffff_fffeu32.to_le_bytes());
    (2..128).for_each(|i| at(512 + i * 4, &0xffff_ffffu32.to_le_bytes()));
    for (i, (name, kind, child)) in [("Root Entry", 5u8, 1u32), ("EncryptedPackage", 2, u32::MAX)].into_iter().enumerate() {
        let base = 1024 + i * 128;
        let wide: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        at(base, &wide);
        at(base + 64, &(wide.len() as u16 + 2).to_le_bytes());
        at(base + 66, &[kind, 1]);
        at(base + 68, &u32::MAX.to_le_bytes());
        at(base + 72, &u32::MAX.to_le_bytes());
        at(base + 76, &child.to_le_bytes());
        at(base + 116, &0xffff_fffeu32.to_le_bytes());
    }
    for i in 2..4 {
        (0..3).for_each(|k| at(1024 + i * 128 + 68 + k * 4, &u32::MAX.to_le_bytes()));
    }
    out
}

#[test]
fn says_that_a_file_has_a_password() {
    let app = App::test("ko");
    assert_eq!(file_with(&app, "출석부.xlsx", &locked_file()).unwrap_err(), Fault(crate::rpc::USER_ERROR, "error.file_locked".into()));
}

#[test]
fn reads_old_korean_text_files() {
    let app = App::test("en");
    let text = "이름,12/1,12/2\r\n김하늘,출석,결석\r\n박도윤,\"출석\n19:30 ~ 21:30\",지각\r\n";
    let (bytes, _, bad) = encoding_rs::EUC_KR.encode(text);
    assert!(!bad);
    let open = file_with(&app, "출석부.csv", &bytes).unwrap();
    let view = read(&app, &open);
    assert_eq!(view["rows"][0]["name"], "김하늘");
    assert_eq!(looks(&view, 1), ["", "present", "late"]);
    let utf16: Vec<u8> = [0xff, 0xfe].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
    assert_eq!(read(&app, &file_with(&app, "출석부.txt", &utf16).unwrap())["rows"][1]["name"], "박도윤");
}

fn workbook(fill: impl FnOnce(&mut rust_xlsxwriter::Workbook) -> Result<(), rust_xlsxwriter::XlsxError>) -> Vec<u8> {
    let mut book = rust_xlsxwriter::Workbook::new();
    fill(&mut book).unwrap();
    book.save_to_buffer().unwrap()
}

#[test]
fn reads_merged_cells_formulas_and_real_days() {
    use rust_xlsxwriter::{ExcelDateTime, Format, Formula};
    let app = App::test("ko");
    let bytes = workbook(|book| {
        let page = book.add_worksheet().set_name("점수")?;
        let plain = Format::new();
        page.merge_range(0, 0, 0, 3, "12월 성적표", &plain)?;
        for (c, head) in ["반", "이름", "월말 평가(50점)"].into_iter().enumerate() {
            page.write_string(1, c as u16, head)?;
        }
        page.write_datetime_with_format(1, 3, ExcelDateTime::from_ymd(2026, 12, 5)?, &Format::new().set_num_format("m/d"))?;
        page.merge_range(2, 0, 3, 0, "A반", &plain)?;
        page.write_string(2, 1, "김하늘")?.write_number(2, 2, 41)?.write_formula(2, 3, Formula::new("=C3*2").set_result("82"))?;
        page.write_string(3, 1, "박도윤")?.write_number(3, 2, 45.5)?.write_number(3, 3, 91)?;
        Ok(())
    });
    let open = file_with(&app, "12월.xlsx", &bytes).unwrap();
    let view = read(&app, &open);
    assert_eq!(view["plan"]["kind"], "scores", "{view:#}");
    assert_eq!((&view["rows"][0]["class"], &view["rows"][1]["class"]), (&json!("A반"), &json!("A반")));
    assert_eq!(view["rows"][0]["cells"][3], "82");
    assert_eq!(view["exams"][1]["day"], "2026-12-05");
    assert_eq!(view["exams"][0]["full"], 50);
}

/// An .xls with a merged title, real days, a merged sign and an empty second sheet, zipped.
const OLD_WORKBOOK: &str = "UEsDBBQAAAAIAAAAIVweIWkG/QIAAAAWAAABAAAAYe1YQUhUQRj+5r237iq67pobaSiLpJUJpUF00d3CsotiXbIISnMPYWgsXuqSpXsrCLpUeBHsEIhpQSmtohFZVBiaBFGwa3SpU1DQQX398++srabgggkb73vMPzP/P//M/2b++WfeezvpjvQM5kexDFXQsWCmIy2BJyilxysukNw0ZTGeOyiZFlIK6Q5ayDQbnmS9tss1lOsdhYYBY5woMEvpFC6grq014N1AHGQbGoW0oVIY5Hsauik5kcd25TA9y3QT0/vcNszUz5zrTCupbUScxKSvrnS/8uMGrYhlTqICj1nnA3PK4cEL6ceXb4hYWxsOBM81nk8xQaGRiV7QktYEWgNBWXfgLu1p1O6ujiCX1rkXP00v8CO+oce8Fn9j+QLE/7WUb1+FL1dvOf+mZgAdMM8I6cUh8uZ6Q0p0Mdd3YmZLOERB+hoHcEMcGfXi49OhqTk0cJyWKQuiAntQgX2oHvSS65fj3XMvut8UjHeMUJftE13DlFWPRvp0CH9/w8ytBwLiVTExB/oKxikbeymkzBN+9nDbRIY8HzieuJbEkyzeZZlEm5HNZTfvNRdZMXfv+1RtU73vNHM62K7YSVMs3w4mrkgNUnayxFikpayxi+lV7nUrl/OZ5tJGoLyk3qMKhzu5TRdLS2icvYxp3/aE8g4qh74dHSoMffbtpHJ/TfRSbv97Xw+K6ORrJn35dKJMlIk7tyWGffFcqJj0iWneX/HJobmU7aY6TrMxjwwuupmO0hyBZ0c+OmuIFTQEa0g6QmNKi3IwO60R/UpUU210NcuyF5nry3rRuBeKCKomxzUWaxrVbEpbX0FbZ227aq+zdhq/g4NqGo/9hWdEZ6mmvFZHlZaDR1z1J9wt1s93sKrv/EGq+Q7PGVaaMwsWLFiwYMGChWQhb5Gx22HsVm1T9y67+q8zT2nB+k3y3+IY2uhppy/LQ2ilPIiLSfnPZthEvC+xRp34/0KJ4zR6EC1oYjtakvZfujeLxPdZs6Jr/bZQsuMvJGPnPx7/N1BLAQIUAxQAAAAIAAAAIVweIWkG/QIAAAAWAAABAAAAAAAAAAAAAACAAQAAAABhUEsFBgAAAAABAAEALwAAABwDAAAAAA==";

#[test]
fn reads_old_workbooks() {
    use base64::Engine as _;
    use std::io::Read as _;
    let zipped = base64::engine::general_purpose::STANDARD.decode(OLD_WORKBOOK).unwrap();
    let mut bytes = vec![];
    zip::ZipArchive::new(std::io::Cursor::new(zipped)).unwrap().by_index(0).unwrap().read_to_end(&mut bytes).unwrap();
    let app = App::test("ko");
    let open = file_with(&app, "출석부.xls", &bytes).unwrap();
    assert_eq!(open["sheets"].as_array().unwrap().len(), 1);
    let view = read(&app, &open);
    assert_eq!((days(&view), &view["plan"]["class"]), (vec!["2026-11-02".to_string(), "2026-11-04".into()], &json!({ "name": "과학반" })));
    assert_eq!((looks(&view, 0), looks(&view, 1)), (vec!["", "present", "absent", "off"], vec!["", "late", "late", "off"]));
}

#[test]
fn a_workbook_has_at_most_twenty_sheets_and_empty_ones_are_left_out() {
    let app = App::test("ko");
    let many = |n: usize| {
        workbook(|book| {
            for i in 0..n {
                let page = book.add_worksheet().set_name(format!("{i}반"))?;
                if i != 1 {
                    page.write_string(0, 0, "이름")?.write_string(0, 1, "12/1")?.write_string(0, 2, "12/2")?.write_string(1, 0, "김하늘")?.write_string(1, 1, "○")?;
                }
            }
            Ok(())
        })
    };
    assert_eq!(file_with(&app, "반.xlsx", &many(21)).unwrap_err().1, "error.file_sheets");
    let open = file_with(&app, "반.xlsx", &many(3)).unwrap();
    let names: Vec<&str> = open["sheets"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["0반", "2반"]);
    assert_eq!(open["sheets"][1]["plan"]["class"], json!({ "name": "2반" }));
}

#[test]
fn letters_of_a_mac_file_name_come_together() {
    assert_eq!(sheet::compose("\u{1100}\u{116a}\u{1112}\u{1161}\u{11a8}반"), "과학반");
    assert_eq!(sheet::compose("か\u{3099}"), "が");
}

// Attendance

#[test]
fn reads_the_sheet_the_usual_app_exports() {
    let app = App::test("ko");
    let text = "학원명\t가상 학원\t2024-09\n학생명\t클래스명\t1 (목)\t3 (화)\n김하늘\t중등 A반\t\"출석\n19:30 ~ 21:30\"\t결석\n박도윤\t중등 A반\t\"지각\n19:50 ~ 21:30\"\t";
    let open = call(&app, "import.open", json!({ "text": text })).unwrap();
    assert_eq!(open["name"], "붙여 넣은 표");
    let view = read(&app, &open);
    assert_eq!((&view["plan"]["year"], &view["plan"]["month"], &view["plan"]["class"]), (&json!(2024), &json!(9), &Value::Null));
    assert_eq!(days(&view), ["2024-09-01", "2024-09-03"]);
    // The first of September 2024 was a Sunday. The day stands, and the screen says so.
    assert_eq!(whys(&view), ["", "", "weekday", ""]);
    assert_eq!(looks(&view, 0), ["", "", "present", "absent"]);
    assert_eq!(looks(&view, 1), ["", "", "late", ""]);
    assert_eq!(view["counts"], json!({ "new": 3, "changed": 0, "same": 0, "students": 2, "exams": 0 }));
    assert_eq!(view["stop"], Value::Null);
    let done = save_view(&app, &open, &view);
    assert_eq!((&done["students"], &done["marks"], &done["start"], &done["end"]), (&json!(2), &json!(3), &json!("2024-09-01"), &json!("2024-09-30")));
    assert_eq!(number(&app, "SELECT count(*) FROM marks WHERE state = 'present' AND tag = 'late'"), 1);
}

#[test]
fn asks_for_the_month_of_bare_days() {
    let app = App::test("ko");
    let open = opened(&app, "출석부.csv", "이름|27|30|2|4\n김하늘|○|○|×|○");
    let view = read(&app, &open);
    assert_eq!((&view["needs_month"], &view["stop"]["key"]), (&json!(true), &json!("import.stop.month")));
    let mut plan = view["plan"].clone();
    plan["month"] = json!(11);
    plan["class"] = json!({ "name": "A반" });
    let view = read_with(&app, &open, &plan, true);
    assert_eq!(days(&view), ["2026-11-27", "2026-11-30", "2026-12-02", "2026-12-04"]);
    assert_eq!((&view["plan"]["year"], &view["stop"]), (&json!(2026), &Value::Null));
    let done = save_view(&app, &open, &view);
    assert_eq!((&done["start"], &done["end"]), (&json!("2026-12-01"), &json!("2026-12-30")));
}

#[test]
fn takes_the_month_from_the_file_name_and_the_class_from_what_is_left() {
    let app = App::test("ko");
    let open = opened(&app, "과학반_출석부_11월.csv", "번호|이름|2|4|6|출석|비고\n1|김하늘|○|△|/|1|새로 옴\n|합계|1|0|0||");
    let view = read(&app, &open);
    assert_eq!(view["plan"]["class"], json!({ "name": "과학반" }));
    assert_eq!(days(&view), ["2026-11-02", "2026-11-04", "2026-11-06"]);
    let roles: Vec<&str> = view["plan"]["cols"].as_array().unwrap().iter().map(|c| c["role"].as_str().unwrap()).collect();
    assert_eq!(roles, ["none", "name", "day", "day", "day", "none", "none"]);
    assert_eq!(looks(&view, 0), ["off", "", "present", "ask", "ask", "off", "off"]);
    assert_eq!((&view["rows"][1]["person"], &view["rows"][1]["why"]), (&json!(false), &json!("skip")));
    assert_eq!(view["stop"], json!({ "key": "import.stop.signs", "n": 2 }));
    let mut plan = view["plan"].clone();
    plan["signs"]["△"] = json!({ "to": "early", "ask": false });
    plan["signs"]["/"] = json!({ "to": "none", "ask": false });
    let view = read_with(&app, &open, &plan, true);
    assert_eq!((&view["stop"], &view["total"]), (&Value::Null, &json!(2)));
}

#[test]
fn months_written_above_the_days_count() {
    let app = App::test("ko");
    let open = opened(&app, "A반.csv", "|11월||12월|\n이름|2|30|2|30\n김하늘|○|○|○|○");
    assert_eq!(days(&read(&app, &open)), ["2026-11-02", "2026-11-30", "2026-12-02", "2026-12-30"]);
}

#[test]
fn two_head_lines_and_an_empty_corner() {
    let app = App::test("ko");
    let open = opened(&app, "A반.csv", "이름|12/1|12/3\n|화|목\n김하늘|○|×");
    assert_eq!(open["sheets"][0]["plan"]["heads"], json!([0, 1]));
    assert_eq!(read(&app, &open)["total"], 2);
    let open = opened(&app, "A반.csv", "|12/1|12/3\n이름|화|목\n김하늘|○|×");
    assert_eq!((&open["sheets"][0]["plan"]["heads"], days(&read(&app, &open)).len()), (&json!([0, 1]), 2));
    let open = opened(&app, "A반.csv", "|12/1|12/3\n김하늘|○|×\n박도윤|○|○");
    assert_eq!(read(&app, &open)["total"], 4);
}

#[test]
fn leaves_out_days_that_cannot_be() {
    let app = App::test("ko");
    let open = opened(&app, "A반.csv", "이름|11/31|12/29|12/29|2026-12-31\n김하늘|○|○|×|○");
    let view = read(&app, &open);
    assert_eq!(whys(&view), ["", "nodate", "", "double", "future"]);
    assert_eq!(looks(&view, 0), ["", "off", "present", "off", "off"]);
    assert_eq!(view["total"], 1);
    // With the first of the two off, the second one counts.
    let mut plan = view["plan"].clone();
    plan["cols"][2]["on"] = json!(false);
    let view = read_with(&app, &open, &plan, true);
    assert_eq!(whys(&view), ["", "nodate", "", "", "future"]);
    assert_eq!(looks(&view, 0), ["", "off", "off", "absent", "off"]);
}

#[test]
fn a_name_that_comes_twice_is_nobody_until_it_is_corrected() {
    let app = App::test("ko");
    let open = opened(&app, "A반.csv", "이름|12/1|12/2\n김민지|○|○\n김민지|×|○\n이서아|○|○");
    let view = read(&app, &open);
    assert_eq!((&view["rows"][0]["why"], &view["rows"][1]["on"], &view["rows"][2]["on"]), (&json!("double"), &json!(false), &json!(true)));
    assert_eq!((&view["total"], &view["counts"]["students"]), (&json!(2), &json!(1)));
    let mut plan = view["plan"].clone();
    plan["names"] = json!({ "2": "김민지 2" });
    let fixed = read_with(&app, &open, &plan, true);
    assert_eq!((&fixed["total"], &fixed["counts"]["students"]), (&json!(6), &json!(3)));
    plan["names"] = json!({});
    plan["people"] = json!({ "2": "off" });
    assert_eq!(read_with(&app, &open, &plan, true)["total"], 4);
}

#[test]
fn a_long_sheet_has_a_line_for_each_record() {
    let app = App::test("ko");
    let open = opened(&app, "기록.csv", "날짜|반|이름|출결\n12/1|A반|김하늘|출석\n12/2|A반|김하늘|지각\n12/2|B반|김하늘|결석\n12/3|A반|박도윤|출석\n12/3|A반|박도윤|결석\n모름|A반|박도윤|출석");
    let view = read(&app, &open);
    assert_eq!((&view["plan"]["kind"], &view["plan"]["shape"], &view["plan"]["class"]), (&json!("attendance"), &json!("long"), &Value::Null));
    assert_eq!(view["counts"], json!({ "new": 3, "changed": 0, "same": 0, "students": 3, "exams": 0 }));
    assert_eq!(view["rows"][3]["why"], "double");
    assert_eq!(looks(&view, 5), ["bad", "", "", "off"]);
    let done = save_view(&app, &open, &view);
    assert_eq!(number(&app, "SELECT count(*) FROM classes"), 2);
    assert_eq!(done["class_id"], number(&app, "SELECT id FROM classes WHERE name = 'A반'"));
}

#[test]
fn matches_students_and_counts_what_changes() {
    let app = App::test("ko");
    put(&app, "A반.csv", "이름|12/1|12/2\n김하늘|○|○\n박도윤|○|×");
    // No class in the name of the file: the names tell it.
    let open = opened(&app, "12월.csv", "이름|12/1|12/2|12/3\n김하늘|○|×|○\n박 도윤|○|○|○\n박도윤||○|○");
    let view = read(&app, &open);
    assert_eq!(view["plan"]["class"], json!({ "id": 1 }));
    assert_eq!((&view["rows"][0]["student_id"], &view["rows"][0]["fresh"], &view["rows"][1]["fresh"]), (&json!(1), &json!(false), &json!(true)));
    // The blank cell takes nothing away.
    assert_eq!(view["counts"], json!({ "new": 5, "changed": 2, "same": 1, "students": 1, "exams": 0 }));
    let kept = read_with(&app, &open, &view["plan"], false);
    assert_eq!((&kept["total"], &kept["counts"]["changed"]), (&json!(5), &json!(2)));
    // The second spelling is the same person, whose line is then there twice.
    let mut plan = view["plan"].clone();
    plan["people"] = json!({ "2": 2, "3": "off" });
    let view = read_with(&app, &open, &plan, true);
    assert_eq!((&view["rows"][1]["student_id"], &view["counts"]["students"]), (&json!(2), &json!(0)));
    save_view(&app, &open, &view);
    assert_eq!(number(&app, "SELECT count(*) FROM marks WHERE state = 'absent'"), 1);
}

#[test]
fn a_person_can_say_what_a_table_is() {
    let app = App::test("ko");
    let open = opened(&app, "A반.csv", "누구|1교시|2교시\n김하늘|가|나\n박도윤|나|가");
    assert_eq!(open["sheets"][0]["plan"]["kind"], "none");
    let mut plan = open["sheets"][0]["plan"].clone();
    assert_eq!(read_with(&app, &open, &plan, true)["stop"]["key"], "import.stop.nothing");
    plan["kind"] = json!("scores");
    plan["cols"] = json!([{ "role": "name", "on": true }, { "role": "score", "on": true }, { "role": "none", "on": true }]);
    let view = read_with(&app, &open, &plan, true);
    assert_eq!((&view["exams"][0]["name"], &view["exams"][0]["graded"], &view["stop"]["key"]), (&json!("1교시"), &json!(false), &json!("import.stop.exam_day")));
    // From attendance to scores and back without losing the columns.
    let open = opened(&app, "A반.csv", "이름|12/1|12/2\n김하늘|1|0\n박도윤|0|1");
    let mut plan = read(&app, &open)["plan"].clone();
    assert_eq!(plan["kind"], "attendance");
    plan["kind"] = json!("scores");
    let view = read_with(&app, &open, &plan, true);
    assert_eq!((view["exams"].as_array().unwrap().len(), &view["exams"][0]["day"]), (2, &json!("2026-12-01")));
    let mut plan = view["plan"].clone();
    plan["kind"] = json!("attendance");
    assert_eq!(read_with(&app, &open, &plan, true)["stop"], json!({ "key": "import.stop.signs", "n": 2 }));
}

// Scores

#[test]
fn reads_a_wide_score_sheet() {
    let app = App::test("ko");
    let table = "이름|12월 월말 평가|단어 퀴즈(/20) 12/11|코멘트|말하기 발표 12/12|총점|석차
        만점|100|||||
        김하늘|88|18|좋아요|또박또박 말해요|106|1
        박도윤|92.55|22||목소리가 커요|112|2
        이서아|결시|0점||-|0|3
        정우진|-3|삼|||0|4
        평균|60|13|||73|";
    let open = opened(&app, "중등 A반.csv", table);
    let view = read(&app, &open);
    let exams = view["exams"].as_array().unwrap();
    assert_eq!(exams.len(), 3, "{view:#}");
    assert_eq!((&exams[0]["name"], &exams[0]["full"], &exams[0]["ask"], &exams[0]["day"], &exams[0]["kind"]), (&json!("12월 월말 평가"), &json!(100), &json!(false), &Value::Null, &json!("monthly")));
    assert_eq!((&exams[1]["name"], &exams[1]["full"], &exams[1]["day"], &exams[1]["kind"]), (&json!("단어 퀴즈"), &json!(20), &json!("2026-12-11"), &json!("quiz")));
    assert_eq!((&exams[2]["graded"], &exams[2]["n"]), (&json!(false), &json!(2)));
    assert_eq!((&exams[1]["over"], &exams[1]["n"]), (&json!(1), &json!(3)));
    assert_eq!(looks(&view, 2), ["", "", "over", "", "", "off", "off"]);
    assert_eq!(looks(&view, 4), ["", "bad", "bad", "", "", "off", "off"]);
    assert_eq!(view["stop"], json!({ "key": "import.stop.over", "n": 1 }));
    let mut plan = view["plan"].clone();
    plan["cells"] = json!({ "3:2": "20" });
    let view = read_with(&app, &open, &plan, true);
    assert_eq!((&view["stop"], &view["exams"][0]["needs"]), (&json!({ "key": "import.stop.exam_day", "n": 1 }), &json!(["day"])));
    let mut plan = view["plan"].clone();
    plan["exams"][0]["day"] = json!("2026-12-23");
    let view = read_with(&app, &open, &plan, true);
    assert_eq!((&view["stop"], &view["counts"]), (&Value::Null, &json!({ "new": 7, "changed": 0, "same": 0, "students": 4, "exams": 3 })));
    let done = save_view(&app, &open, &view);
    assert_eq!((&done["exams"], &done["scores"], &done["marks"]), (&json!(3), &json!(7), &json!(0)));
    let c = app.db().unwrap();
    let of = |name: &str, exam: &str| db::one(&c, "SELECT tenths, comment FROM scores JOIN students s ON s.id = student_id JOIN exams e ON e.id = exam_id WHERE s.name = ?1 AND e.name = ?2", (name, exam), |r| Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, String>(1)?))).unwrap();
    assert_eq!(of("박도윤", "12월 월말 평가"), Some((Some(925), "".into())));
    assert_eq!(of("이서아", "단어 퀴즈"), Some((Some(0), "".into())));
    assert_eq!(of("김하늘", "단어 퀴즈"), Some((Some(180), "좋아요".into())));
    assert_eq!(of("김하늘", "말하기 발표"), Some((None, "또박또박 말해요".into())));
    assert_eq!(of("이서아", "12월 월말 평가"), None);
}

#[test]
fn guesses_a_hundred_and_says_so() {
    let app = App::test("ko");
    let view = read(&app, &opened(&app, "A반.csv", "이름|기말고사 12/10|쪽지 시험 12/11\n김하늘|80|18/20\n박도윤|90|15/20"));
    assert_eq!((&view["exams"][0]["full"], &view["exams"][0]["needs"]), (&json!(100), &json!(["full"])));
    assert_eq!((&view["exams"][1]["full"], &view["exams"][1]["needs"]), (&json!(20), &json!([])));
    assert_eq!(view["stop"], Value::Null);
}

#[test]
fn days_over_numbers_are_exams() {
    let app = App::test("ko");
    let view = read(&app, &opened(&app, "A반.csv", "이름|12/5|12/12\n김하늘|80|90\n박도윤|70|100"));
    assert_eq!((&view["plan"]["kind"], &view["exams"][1]["day"], &view["exams"][1]["name"]), (&json!("scores"), &json!("2026-12-12"), &json!("12/12")));
}

#[test]
fn reads_a_long_score_sheet() {
    let app = App::test("ko");
    let table = "시험명|시험일|이름|점수|만점|코멘트
        월말 평가|2026-12-23|김하늘|88|100|잘했어요
        월말 평가|2026-12-23|박도윤|92|100|
        단어 퀴즈|2026-12-11|김하늘|18개|20|
        단어 퀴즈|2026-12-11|박도윤|결시|20|
        단어 퀴즈|2026-12-18|김하늘|19개|20|";
    let open = opened(&app, "A반.csv", table);
    let view = read(&app, &open);
    assert_eq!((&view["plan"]["kind"], &view["plan"]["shape"]), (&json!("scores"), &json!("long")));
    let exams = view["exams"].as_array().unwrap();
    assert_eq!(exams.iter().map(|e| (e["name"].as_str().unwrap(), e["full"].as_i64().unwrap(), e["unit"].as_str().unwrap(), e["n"].as_i64().unwrap())).collect::<Vec<_>>(), [("월말 평가", 100, "point", 2), ("단어 퀴즈", 20, "count", 1), ("단어 퀴즈", 20, "count", 1)]);
    assert_eq!((&view["stop"], &view["total"]), (&Value::Null, &json!(4)));
    save_view(&app, &open, &view);
    // The same file once more has nothing new.
    let again = read(&app, &opened(&app, "A반.csv", table));
    assert_eq!((&again["counts"]["same"], &again["stop"]["key"]), (&json!(4), &json!("import.stop.nothing")));
}

#[test]
fn an_exam_that_is_there_gets_the_new_scores() {
    let app = App::test("ko");
    put(&app, "A반.csv", "이름|월말 평가 (50점) 12/23\n김하늘|40\n박도윤|45");
    let open = opened(&app, "A반.csv", "이름|월말 평가 12/23\n김하늘|41\n박도윤|45\n이서아|50");
    let view = read(&app, &open);
    // The file does not say the full marks, the records do.
    assert_eq!((&view["exams"][0]["full"], &view["exams"][0]["id"], &view["exams"][0]["ask"]), (&json!(50), &json!(1), &json!(false)));
    assert_eq!(view["counts"], json!({ "new": 1, "changed": 1, "same": 1, "students": 1, "exams": 0 }));
    save_view(&app, &open, &view);
    assert_eq!((number(&app, "SELECT count(*) FROM exams"), number(&app, "SELECT rev FROM exams")), (1, 2));
    assert_eq!(number(&app, "SELECT tenths FROM scores WHERE student_id = 1"), 410);
    // Lower full marks do not fit the scores that stay.
    let view = read(&app, &opened(&app, "A반.csv", "이름|월말 평가 (45점) 12/23\n김하늘|42\n박도윤|44"));
    assert_eq!(view["stop"], json!({ "key": "import.stop.over", "n": 1 }));
}

// Saving and taking back

#[test]
fn counts_again_when_the_records_changed() {
    let app = App::test("ko");
    put(&app, "A반.csv", "이름|12/1\n김하늘|○");
    let open = opened(&app, "A반.csv", "이름|12/1|12/2\n김하늘|○|○");
    let view = read(&app, &open);
    app.db().unwrap().execute("INSERT INTO marks VALUES (1, '2026-12-02', 'absent', '')", []).unwrap();
    let args = json!({ "key": open["key"], "sheet": 0, "plan": view["plan"], "replace": true, "counts": view["counts"] });
    let again = call(&app, "import.save", args).unwrap()["recount"].clone();
    assert_eq!((&again["counts"]["new"], &again["counts"]["changed"]), (&json!(0), &json!(1)));
    assert_eq!(number(&app, "SELECT count(*) FROM marks WHERE state = 'absent'"), 1);
    assert_eq!(save_view(&app, &open, &again)["marks"], 1);
    assert_eq!(number(&app, "SELECT count(*) FROM marks WHERE state = 'absent'"), 0);
}

#[test]
fn takes_an_import_back() {
    let app = App::test("ko");
    let first = put(&app, "A반.csv", "이름|12/1|12/2\n김하늘|○|○");
    let rev = number(&app, "SELECT CAST(value AS INTEGER) FROM settings WHERE key = 'rev'");
    let second = put(&app, "A반.csv", "이름|12/1|12/2|12/3\n김하늘|×|○|지\n박도윤|○|○|○");
    assert_eq!((&second["marks"], &second["students"]), (&json!(5), &json!(1)));
    assert_eq!(number(&app, "SELECT CAST(value AS INTEGER) FROM settings WHERE key = 'rev'"), rev + 1);
    let rows = call(&app, "import.list", json!({})).unwrap()["rows"].clone();
    assert_eq!((&rows[0]["id"], &rows[0]["marks"], &rows[1]["name"]), (&second["id"], &json!(5), &json!("A반.csv")));
    assert_eq!(call(&app, "import.undo", json!({ "id": second["id"] })).unwrap(), json!({ "kept": 0 }));
    assert_eq!((number(&app, "SELECT count(*) FROM marks WHERE state = 'present' AND tag = ''"), number(&app, "SELECT count(*) FROM marks")), (2, 2));
    assert_eq!(number(&app, "SELECT count(*) FROM students"), 1);
    assert_eq!(call(&app, "import.undo", json!({ "id": second["id"] })).unwrap_err().1, "error.undo_gone");
    call(&app, "import.undo", json!({ "id": first["id"] })).unwrap();
    assert_eq!(number(&app, "SELECT (SELECT count(*) FROM classes) + (SELECT count(*) FROM students) + (SELECT count(*) FROM marks)"), 0);
}

#[test]
fn leaves_what_was_changed_after_the_import() {
    let app = App::test("ko");
    let done = put(&app, "A반.csv", "이름|12/1|12/2\n김하늘|○|○\n박도윤|○|○\n이서아|○|○");
    let c = app.db().unwrap();
    c.execute("UPDATE marks SET state = 'absent' WHERE student_id = 1 AND day = '2026-12-02'", []).unwrap();
    c.execute("INSERT INTO marks VALUES (2, '2026-12-05', 'present', '')", []).unwrap();
    // One mark was changed, and one student has a record of his own.
    assert_eq!(call(&app, "import.undo", json!({ "id": done["id"] })).unwrap(), json!({ "kept": 2 }));
    assert_eq!((number(&app, "SELECT count(*) FROM students"), number(&app, "SELECT count(*) FROM marks"), number(&app, "SELECT count(*) FROM classes")), (2, 2, 1));
}

#[test]
fn takes_scores_back() {
    let app = App::test("ko");
    let first = put(&app, "A반.csv", "이름|월말 평가 (50점) 12/23|코멘트\n김하늘|40|좋아요");
    let second = put(&app, "A반.csv", "이름|월말 평가 (100점) 12/23|단어 퀴즈 (20점) 12/11|쪽지 (10점) 12/12\n김하늘|80|18|5\n박도윤|90|19|6");
    let c = app.db().unwrap();
    assert_eq!(number(&app, "SELECT full FROM exams WHERE id = 1"), 100);
    c.execute("UPDATE scores SET tenths = 170 WHERE exam_id = 2 AND student_id = 1", []).unwrap();
    c.execute("UPDATE exams SET name = '쪽지 시험' WHERE id = 3", []).unwrap();
    // The corrected score keeps its exam, the renamed exam keeps its scores.
    assert_eq!(call(&app, "import.undo", json!({ "id": second["id"] })).unwrap(), json!({ "kept": 2 }));
    assert_eq!(number(&app, "SELECT full FROM exams WHERE id = 1"), 50);
    let old: (i64, String) = db::one(&c, "SELECT tenths, comment FROM scores WHERE exam_id = 1", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().unwrap();
    assert_eq!(old, (400, "좋아요".into()));
    assert_eq!((number(&app, "SELECT count(*) FROM exams"), number(&app, "SELECT count(*) FROM scores"), number(&app, "SELECT count(*) FROM students")), (3, 4, 2));
    call(&app, "import.undo", json!({ "id": first["id"] })).unwrap();
    assert_eq!(number(&app, "SELECT count(*) FROM exams"), 2);
}

#[test]
fn keeps_ten_imports() {
    let app = App::test("ko");
    (1..=12).for_each(|d| _ = put(&app, "A반.csv", &format!("이름|12/{d}\n김하늘|○")));
    assert_eq!(call(&app, "import.list", json!({})).unwrap()["rows"].as_array().unwrap().len(), 10);
    assert_eq!(number(&app, "SELECT count(*) FROM imports"), 10);
}

// The model

fn answer(kind: &str) -> Value {
    json!({ "kind": kind, "shape": "wide", "heads": [0], "name_col": 0, "class_col": null, "day_cols": [1, 2, 3], "state_col": null, "exam_col": null, "full_col": null, "year": null, "month": null, "signs": [], "exams": [] })
}

fn ask(app: &App, open: &Value, plan: &Value) -> Value {
    call(app, "import.ai", json!({ "key": open["key"], "sheet": 0, "plan": plan })).unwrap()["plan"].clone()
}

#[test]
fn the_model_reads_signs_and_a_person_has_the_last_word() {
    let app = App::test("ko");
    let open = opened(&app, "A반.csv", "이름|12/1|12/2|12/3\n김하늘|○|△|/\n박도윤|○|×|△");
    let mut said = answer("attendance");
    said["signs"] = json!([{ "sign": "△", "means": "early" }, { "sign": "×", "means": "late" }, { "sign": "☆", "means": "present" }, { "sign": "/", "means": "unknown" }]);
    answers(&app, said);
    let mut plan = open["sheets"][0]["plan"].clone();
    plan["names"] = json!({ "1": "김하늘 2" });
    plan["people"] = json!({ "2": "off" });
    plan["cells"] = json!({ "1:1": "지각" });
    plan["class"] = json!({ "name": "새 반" });
    let plan = ask(&app, &open, &plan);
    assert_eq!((&plan["by"], &plan["signs"]["△"], &plan["signs"]["/"]), (&json!("ai"), &json!({ "to": "early", "ask": true }), &json!({ "to": null, "ask": true })));
    // A sign everyone uses the same way is not the model's to change, and one that is not there is not added.
    assert_eq!(plan["signs"].get("☆"), None);
    assert_eq!((&plan["names"]["1"], &plan["people"]["2"], &plan["cells"]["1:1"], &plan["class"]["name"]), (&json!("김하늘 2"), &json!("off"), &json!("지각"), &json!("새 반")));
    let view = read_with(&app, &open, &plan, true);
    assert_eq!(looks(&view, 0), ["", "late", "early", "ask"]);
}

#[test]
fn an_answer_that_cannot_be_is_left_to_the_rules() {
    let app = App::test("ko");
    let open = opened(&app, "A반.csv", "이름|12/1|12/2|12/3\n김하늘|○|△|/\n박도윤|○|×|△");
    let plan = &open["sheets"][0]["plan"];
    for name in [json!(9), json!(null), json!(1)] {
        let mut said = answer("attendance");
        said["name_col"] = name;
        answers(&app, said);
        let mut kept = ask(&app, &open, plan);
        assert_eq!(kept["by"].take(), "unfit");
        kept["by"] = json!("rules");
        assert_eq!(kept, *plan);
    }
    *lock(&app.host.stand_in) = Some(Arc::new(|_| Err("timed out".into())));
    assert_eq!(ask(&app, &open, plan)["by"], "rules");
    answers(&app, json!("nonsense"));
    assert_eq!(ask(&app, &open, plan)["by"], "rules");
    // Columns that are not days do not become days.
    let open = opened(&app, "A반.csv", "이름|12/1|12/2|메모\n김하늘|○|○|안녕\n박도윤|○|×|네");
    answers(&app, answer("attendance"));
    assert_eq!(ask(&app, &open, &open["sheets"][0]["plan"])["cols"][3]["role"], "none");
}

#[test]
fn the_model_finds_exams_the_rules_do_not() {
    let app = App::test("ko");
    let open = opened(&app, "A반.csv", "누구|1차 (십이월 오일)|2차|회비|총점\n김하늘|18|80|30|98\n박도윤|20|130|30|100");
    assert_eq!(open["sheets"][0]["plan"]["kind"], "none");
    let mut said = answer("scores");
    said["day_cols"] = json!([]);
    said["exams"] = json!([
        { "col": 1, "name": "1차", "day": "2026-12-05", "full": 20, "kind": "weekly", "comment_col": null },
        { "col": 2, "name": "지어낸 이름", "day": "2026-13-05", "full": 100, "kind": "monthly", "comment_col": 77 },
        { "col": 0, "name": "이름", "day": null, "full": null, "kind": "other", "comment_col": null },
        { "col": 40, "name": "없는 칸", "day": null, "full": null, "kind": "other", "comment_col": null }
    ]);
    answers(&app, said);
    let plan = ask(&app, &open, &open["sheets"][0]["plan"]);
    let exams = plan["exams"].as_array().unwrap();
    assert_eq!(exams.len(), 2, "{plan:#}");
    assert_eq!((&exams[0]["name"], &exams[0]["day"], &exams[0]["full"], &exams[0]["ask"], &exams[0]["kind"]), (&json!("1차"), &json!("2026-12-05"), &json!(20), &json!(true), &json!("weekly")));
    // A name that is not in the head and a day that does not exist are not taken.
    assert_eq!((&exams[1]["name"], &exams[1]["day"], &exams[1]["ask"]), (&json!("2차"), &Value::Null, &json!(true)));
}

#[test]
fn a_month_the_model_makes_up_is_not_taken() {
    let app = App::test("ko");
    let mut said = answer("attendance");
    said["year"] = json!(2026);
    said["month"] = json!(12);
    answers(&app, said);
    let table = "이름|1|3|5\n김하늘|○|○|○\n박도윤|○|○|○";
    let open = opened(&app, "A반.csv", table);
    assert_eq!(ask(&app, &open, &open["sheets"][0]["plan"])["month"], Value::Null);
    let open = opened(&app, "A반 12 출석.csv", table);
    assert_eq!(ask(&app, &open, &open["sheets"][0]["plan"])["month"], 12);
}

#[test]
fn a_table_of_something_else_stays_out() {
    let app = App::test("ko");
    let open = opened(&app, "회비.csv", "이름|회비|낸 돈\n김하늘|300|300\n박도윤|300|0");
    answers(&app, answer("neither"));
    let plan = ask(&app, &open, &open["sheets"][0]["plan"]);
    assert_eq!((&plan["kind"], &plan["by"]), (&json!("none"), &json!("ai")));
    let open = opened(&app, "A반.csv", "이름|12/1|12/2\n김하늘|○|○\n박도윤|○|×");
    assert_eq!(ask(&app, &open, &open["sheets"][0]["plan"])["kind"], "attendance");
}

#[test]
fn the_model_gets_the_ends_of_the_table_only() {
    let app = App::test("ko");
    let table = (0..50).fold("이름|12/1|12/2".to_string(), |t, i| format!("{t}\n학생{}|○|△", char::from_u32('가' as u32 + i).unwrap()));
    let open = opened(&app, "A반.csv", &table);
    let asked = Arc::new(Mutex::new(Value::Null));
    let seen = asked.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |p| {
        *lock(&seen) = serde_json::from_str(p["input"].as_str().unwrap()).unwrap();
        Err("off".into())
    }));
    ask(&app, &open, &open["sheets"][0]["plan"]);
    let asked = lock(&asked);
    assert_eq!((asked["rows"].as_array().unwrap().len(), &asked["today"], &asked["language"]), (15, &json!(TODAY), &json!("ko")));
    assert_eq!(asked["signs"], json!([{ "sign": "△", "count": 50 }, { "sign": "○", "count": 50 }]));
}

// The sample, the templates and the tool

#[test]
fn the_sample_leaves_one_sign_open_in_every_language() {
    for lang in crate::LANGS {
        let app = App::test(lang);
        let open = call(&app, "import.open", json!({ "sample": true })).unwrap();
        let view = read(&app, &open);
        assert_eq!(view["stop"], json!({ "key": "import.stop.signs", "n": 1 }), "{lang} {:#}", view["signs"]);
        assert_eq!((view["rows"].as_array().unwrap().len(), &view["plan"]["month"], &view["signs"][0]["sign"]), (6, &json!(11), &json!("△")));
        assert_eq!(view["signs"].as_array().unwrap().len(), 5);
        let mut plan = view["plan"].clone();
        plan["signs"]["△"]["to"] = json!("early");
        let done = save_view(&app, &open, &read_with(&app, &open, &plan, true));
        assert_eq!((&done["students"], &done["start"], &done["end"]), (&json!(6), &json!("2026-11-01"), &json!("2026-11-30")));
        assert_eq!(number(&app, "SELECT (SELECT sum(sample) FROM classes) + (SELECT sum(sample) FROM students)"), 7);
    }
}

/// Opens a template, writes into its cells and gives it back as text, as a person's copy and paste would.
fn filled(app: &App, kind: &str, fill: impl Fn(&mut Vec<Vec<String>>)) -> Value {
    let file = call(app, "template", json!({ "kind": kind })).unwrap()["file"].as_str().unwrap().to_string();
    assert!(file.starts_with("out/") && file.ends_with(".xlsx"));
    let bytes = std::fs::read(app.env().data.join(&file)).unwrap();
    let as_is = file_with(app, "양식.xlsx", &bytes).unwrap();
    assert_eq!(read(app, &as_is)["stop"]["key"], "import.stop.nothing", "{kind}");
    if kind == "attendance" {
        assert_eq!(as_is["sheets"][1]["plan"]["kind"], "none");
    }
    let sheet = &sheet::from_file("양식.xlsx", &bytes, "ko").unwrap()[0];
    let mut rows: Vec<Vec<String>> = sheet.rows.iter().map(|r| r.iter().map(|c| c.text.clone()).collect()).collect();
    fill(&mut rows);
    let mut csv = csv::Writer::from_writer(vec![]);
    rows.iter().for_each(|r| csv.write_record(r).unwrap());
    let mut text = csv.into_inner().unwrap();
    text.flush().unwrap();
    file_with(app, "채운 양식.csv", &text).unwrap()
}

#[test]
fn a_filled_template_needs_no_question() {
    for lang in crate::LANGS {
        let app = App::test(lang);
        let open = filled(&app, "attendance", |rows| {
            assert_eq!((rows[0].len(), rows[0][2].as_str()), (33, "2026-12-01"));
            for (i, code) in (sheet::PRESENT..=sheet::ABSENT).enumerate() {
                rows[1][i + 2] = sheet::short(lang, code).into();
            }
            rows[2][2] = "○".into();
        });
        let view = read(&app, &open);
        assert_eq!((&view["stop"], &view["total"], &view["counts"]["students"]), (&Value::Null, &json!(6), &json!(2)), "{lang} {:#}", view["signs"]);
        assert_eq!(&looks(&view, 0)[2..7], ["present", "late", "makeup", "early", "absent"]);
        save_view(&app, &open, &view);
        let open = filled(&app, "scores", |rows| {
            rows[2][2] = "50".into();
            rows[3][2] = "45.5".into();
            rows[3][3] = "잘했어요".into();
            rows[4][2] = "38".into();
        });
        let view = read(&app, &open);
        assert_eq!((&view["stop"], &view["total"], &view["counts"]["students"]), (&Value::Null, &json!(2), &json!(0)), "{lang} {view:#}");
        assert_eq!((&view["exams"][0]["full"], &view["exams"][0]["day"], &view["exams"][0]["needs"]), (&json!(50), &json!(TODAY), &json!([])));
        save_view(&app, &open, &view);
        assert_eq!(number(&app, "SELECT count(*) FROM scores WHERE tenths = 455 AND comment = '잘했어요'"), 1);
    }
}

#[test]
fn the_tool_says_what_is_open_and_saves_only_what_is_clear() {
    let app = App::test("ko");
    let desk = desk(&app);
    let run = |text: &str, class: Option<&str>, save: bool, replace: bool, given: Value| text_on(&app, &desk, text, class, save, replace, &given).unwrap();
    let table = "이름,1,3\n김하늘,○,△\n박도윤,○,×";
    let out = run(table, None, true, false, json!({}));
    let open: Vec<&str> = out["decide"].as_array().unwrap().iter().map(|d| d["what"].as_str().unwrap()).collect();
    assert_eq!((&out["saved"], open), (&json!(false), vec!["month", "class", "signs"]));
    let given = json!({ "month": 12, "signs": { "△": "early" } });
    let out = run(table, Some("A반"), false, false, given.clone());
    assert_eq!((&out["saved"], &out["decide"], &out["counts"]["new"], &out["new_students"]), (&json!(false), &json!([]), &json!(4), &json!(["김하늘", "박도윤"])));
    assert_eq!(out["days"], json!({ "first": "2026-12-01", "last": "2026-12-03", "count": 2 }));
    assert_eq!(number(&app, "SELECT count(*) FROM classes"), 0);
    assert_eq!(run(table, Some("A반"), true, false, given.clone())["result"]["marks"], 4);
    let changed = table.replace('×', "○");
    let out = run(&changed, Some("A반"), true, false, given.clone());
    assert_eq!((&out["saved"], &out["would_change"]), (&json!(false), &json!(1)));
    assert_eq!(run(&changed, Some("A반"), true, true, given)["saved"], true);

    let table = "이름,월말 평가,쪽지 (20점)\n김하늘,88,18\n박도윤,92,25";
    let out = run(table, None, true, false, json!({ "exams": [{ "name": "월말 평가", "day": "2026-12-23", "full": 100 }] }));
    let what: Vec<&str> = out["decide"].as_array().unwrap().iter().map(|d| d["what"].as_str().unwrap()).collect();
    assert_eq!((what, &out["decide"][1]["cells"][0]["text"]), (vec!["exam_day", "exam_full"], &json!("25")));
    let out = run(table, None, true, false, json!({ "exams": [{ "name": "월말 평가", "day": "2026-12-23" }, { "name": "쪽지", "day": "2026-12-11", "full": 30 }] }));
    assert_eq!((&out["saved"], &out["result"]["scores"]), (&json!(true), &json!(4)));
}

#[test]
fn the_tool_saves_what_it_showed() {
    let app = App::test("ko");
    let times = Arc::new(Mutex::new(0));
    let seen = times.clone();
    *lock(&app.host.stand_in) = Some(Arc::new(move |_| {
        *lock(&seen) += 1;
        let mut said = answer("attendance");
        said["signs"] = json!([{ "sign": "△", "means": if *lock(&seen) == 1 { "early" } else { "late" } }]);
        Ok(json!({ "value": said }))
    }));
    let text = "이름,12/1,12/2\n김하늘,○,△";
    let look = from_text(&app, text, Some("A반"), false, false, &Value::Null).unwrap();
    assert_eq!((&look["read_by"], &look["stop"], &look["counts"]["new"]), (&json!("ai"), &Value::Null, &json!(2)));
    // What the model made of a sign is a guess: nothing goes in before the person says what it means.
    assert_eq!(look["decide"][0]["signs"], json!([{ "sign": "△", "times": 1, "guess": "early" }]));
    assert_eq!(from_text(&app, text, Some("A반"), true, false, &Value::Null).unwrap()["saved"], false);
    assert_eq!(from_text(&app, text, Some("A반"), true, false, &json!({ "signs": { "△": "early" } })).unwrap()["saved"], true);
    assert_eq!(number(&app, "SELECT count(*) FROM marks WHERE state = 'early'"), 1);
}

#[test]
fn a_big_table_is_read_fast() {
    let app = App::test("ko");
    let signs = ["○", "×", "지각", "출석\n19:30 ~ 21:30", ""];
    let mut rows = vec!["이름".to_string() + &(0..199).map(|i| format!("\t{}", day("2026-06-01") + chrono::Days::new(i))).collect::<String>()];
    rows.extend((0..1999).map(|r| format!("학생{}", char::from_u32('가' as u32 + r).unwrap()) + &(0..199).map(|c| format!("\t\"{}\"", signs[(r as usize + c) % 5])).collect::<String>()));
    let open = file_with(&app, "큰 반.tsv", rows.join("\n").as_bytes()).unwrap();
    let start = std::time::Instant::now();
    let view = read(&app, &open);
    let took = start.elapsed();
    assert_eq!((&view["total_rows"], view["rows"].as_array().unwrap().len(), &view["counts"]["students"]), (&json!(1999), 300, &json!(1999)));
    eprintln!("big table: {took:?}");
    assert!(took.as_secs() < 10, "{took:?}");
}

// Students in the columns

const ACROSS: &str = "시험명|시험일|구분|만점|김민지|김태현|김하윤|박소희
2단원 성취도 시험|2026-12-04|성취도|100|82|74|78|78
단어 퀴즈|2026-12-11|퀴즈|20|18|15|결시|14
12월 월간평가|2026-12-18|월간|100|91.5|80|77|69
듣기 평가|2026-12-23|기타|50|44|41|39|47";

fn with_class(app: &App) -> i64 {
    put(app, "중등 A반.csv", "이름|12/1\n김민지|○\n김태현|○\n김하윤|○\n박소희|○")["class_id"].as_i64().unwrap()
}

#[test]
fn reads_exams_in_lines_and_students_in_columns() {
    // Without a model, with one that says nothing useful, and in a new class.
    for (there, answer) in [(true, Value::Null), (false, Value::Null), (true, json!({ "kind": "neither" })), (true, json!({ "kind": "scores", "turned": true }))] {
        let app = App::test("ko");
        let class = there.then(|| with_class(&app));
        if !answer.is_null() {
            answers(&app, answer);
        }
        let open = opened(&app, "성적.csv", ACROSS);
        let mut plan = ask(&app, &open, &open["sheets"][0]["plan"]);
        assert_eq!((&plan["turned"], &plan["kind"]), (&json!(true), &json!("scores")), "{plan:#}");
        if class.is_none() {
            plan["class"] = json!({ "name": "중등 A반" });
        }
        let view = read_with(&app, &open, &plan, true);
        let cards: Vec<Value> = view["exams"].as_array().unwrap().iter().map(|e| json!([e["name"], e["day"], e["full"], e["kind"], e["n"]])).collect();
        assert_eq!(cards, [
            json!(["2단원 성취도 시험", "2026-12-04", 100, "achievement", 4]),
            json!(["단어 퀴즈", "2026-12-11", 20, "quiz", 3]),
            json!(["12월 월간평가", "2026-12-18", 100, "monthly", 4]),
            json!(["듣기 평가", "2026-12-23", 50, "other", 4]),
        ]);
        assert_eq!((&view["stop"], &view["counts"]["new"], &view["counts"]["students"]), (&Value::Null, &json!(15), &json!(if there { 0 } else { 4 })));
        let saved = save_view(&app, &open, &view);
        assert_eq!((&saved["exams"], &saved["scores"]), (&json!(4), &json!(15)));
        assert_eq!(number(&app, "SELECT tenths FROM scores s JOIN exams e ON e.id = s.exam_id JOIN students k ON k.id = s.student_id WHERE e.name = '12월 월간평가' AND k.name = '김민지'"), 915);
        assert_eq!(number(&app, "SELECT count(*) FROM scores s JOIN exams e ON e.id = s.exam_id JOIN students k ON k.id = s.student_id WHERE e.name = '단어 퀴즈' AND k.name = '김하윤'"), 0);
    }
}

#[test]
fn reads_days_in_lines_and_students_in_columns() {
    let app = App::test("ko");
    let table = "12월 출석부|||\n날짜|요일|김민지|김태현|비고\n1|화|○|지각|\n3|목|결석|○|눈\n4|금|○|△|";
    let open = opened(&app, "중등 B반.csv", table);
    let view = read(&app, &open);
    assert_eq!((&view["plan"]["turned"], &view["plan"]["kind"]), (&json!(true), &json!("attendance")), "{view:#}");
    assert_eq!(days(&view), ["2026-12-01", "2026-12-03", "2026-12-04"]);
    assert_eq!((&view["counts"]["students"], &view["total"], &view["stop"]), (&json!(2), &json!(5), &json!({ "key": "import.stop.signs", "n": 1 })));
    let people: Vec<&Value> = view["rows"].as_array().unwrap().iter().filter(|r| r["person"] == true).map(|r| &r["name"]).collect();
    assert_eq!(people, ["김민지", "김태현"]);
    let full = opened(&app, "중등 B반.csv", "|김민지|김태현\n12/1|1|0\n12/3|0|1");
    let view = read(&app, &full);
    assert_eq!(view["plan"]["kind"], "none", "nothing says that these are students");
}

#[test]
fn a_person_can_turn_a_table_and_turn_it_back() {
    let app = App::test("ko");
    let open = opened(&app, "성적.csv", "회차|김민지|김태현\n1회|82|74\n2회|90|65");
    let turn = |plan: &Value, turned: bool| read_with(&app, &open, &json!({ "kind": plan["kind"], "turned": turned, "fresh": true, "class": { "name": "새 반" } }), true);
    let view = turn(&open["sheets"][0]["plan"], true);
    assert_eq!((&view["plan"]["turned"], &view["counts"]["students"], view["exams"].as_array().unwrap().len()), (&json!(true), &json!(2), 2), "{view:#}");
    assert_eq!((&view["exams"][0]["name"], &view["plan"]["class"]["name"], view["plan"]["fresh"].is_null()), (&json!("1회"), &json!("새 반"), true));
    let back = turn(&view["plan"], false);
    assert_eq!(back["plan"]["turned"], false);
    assert_eq!(back["heads"][0][1], "김민지");
}

#[test]
fn tables_with_students_in_lines_are_not_turned() {
    let app = App::test("ko");
    with_class(&app);
    for table in ["이름|월말 평가|단어 퀴즈\n김민지|90|18\n김태현|80|17", "시험명|평균|최고점|응시인원\n월말 평가|80|95|8\n단어 퀴즈|15|20|8", "날짜|항목|수입|지출\n12/1|교재|30000|1000\n12/2|간식|0|5000",
        "시험명|국어|수학|영어\n중간고사|80|95|80\n기말고사|75|80|88", "이름|시험명|점수\n김민지|월말 평가|90\n김태현|월말 평가|80"] {
        assert_eq!(read(&app, &opened(&app, "표.csv", table))["plan"]["turned"], false, "{table}");
    }
}

#[test]
fn says_when_the_answer_was_of_no_use() {
    let app = App::test("ko");
    let open = opened(&app, "성적.csv", "이름|월말 평가\n김민지|90");
    answers(&app, json!({ "kind": "scores", "shape": "wide", "name_col": null }));
    assert_eq!(ask(&app, &open, &open["sheets"][0]["plan"])["by"], "unfit");
}

#[test]
fn the_tool_reads_students_in_columns() {
    let app = App::test("ko");
    with_class(&app);
    let text = ACROSS.replace('|', ",");
    let out = from_text(&app, &text, None, true, false, &Value::Null).unwrap();
    assert_eq!((&out["saved"], &out["students_in_columns"], &out["result"]["scores"]), (&json!(true), &json!(true), &json!(15)), "{out:#}");
}

#[test]
fn no_empty_brackets_stay_in_the_name_of_an_exam() {
    let app = App::test("ko");
    let view = read(&app, &opened(&app, "성적.csv", "이름|단어 퀴즈 (12/11, 20문항)|월말 평가 (12/18, 서술형, 100점)\n김민지|18|90"));
    assert_eq!((&view["exams"][0]["name"], &view["exams"][0]["full"], &view["exams"][0]["day"]), (&json!("단어 퀴즈"), &json!(20), &json!("2026-12-11")));
    assert_eq!(view["exams"][1]["name"], "월말 평가 (서술형)");
    for (text, tidy) in [("단어 퀴즈 ( , )", "단어 퀴즈"), ("[] 시험", "시험"), ("시험（、）", "시험"), ("A (b) c", "A (b) c"), ("(", "(")] {
        assert_eq!(sheet::tidy(text), tidy);
    }
}
