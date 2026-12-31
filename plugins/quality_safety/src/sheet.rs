//! Tables from files and from the clipboard, and what of a table can become risks.
use crate::store::{self, Cx, TEXT_MAX, TITLE_MAX};
use calamine::{Data, DataType, Reader, Xlsx};
use encoding_rs::{EUC_KR, Encoding, GB18030, SHIFT_JIS, WINDOWS_1252};
use plugin_kit::rpc::{Out, Rpc, not_found, s, user};
use plugin_kit::serde_json::{Map, Value, json};
use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Risks added at once.
const ROWS: usize = 500;
/// What a small file may unpack into.
const UNPACKED: u64 = 200 * 1024 * 1024;
const CELLS: usize = 200_000;
/// How far down the names of the columns may stand.
const HEADS: usize = 10;

pub const FIELDS: [&str; 8] = ["title", "hazard", "description", "category", "place", "likelihood", "severity", "controls"];

/// What the columns are called in other people's tables. Only a name that is the same is taken.
const NAMES: [(&str, &[&str]); 8] = [
    ("title", &["제목", "위험", "위험명", "위험 이름", "위험 내용", "title", "risk", "risk title", "risk name", "リスク", "リスク名", "件名", "タイトル", "风险", "风险名称", "标题", "riesgo", "título", "risque", "titre", "risco"]),
    ("hazard", &["유해요인", "유해위험요인", "유해·위험요인", "위험요인", "hazard", "hazards", "危険源", "ハザード", "危険有害要因", "危险源", "危害因素", "peligro", "danger", "perigo"]),
    ("description", &["설명", "상세", "내용", "description", "details", "説明", "内容", "详情", "说明", "描述", "descripción", "description du risque", "descrição"]),
    ("category", &["분류", "구분", "category", "type", "分類", "区分", "カテゴリ", "分类", "类别", "categoría", "catégorie", "categoria"]),
    ("place", &["장소", "위치", "작업장소", "place", "location", "area", "場所", "位置", "地点", "场所", "lugar", "ubicación", "lieu", "emplacement", "local"]),
    ("likelihood", &["가능성", "빈도", "발생 가능성", "likelihood", "probability", "frequency", "可能性", "発生可能性", "頻度", "概率", "频率", "probabilidad", "probabilité", "probabilidade"]),
    ("severity", &["중대성", "강도", "심각도", "severity", "impact", "consequence", "重大性", "重篤度", "严重性", "严重度", "gravedad", "severidad", "gravité", "gravidade", "severidade"]),
    ("controls", &["대책", "감소대책", "안전대책", "현재 대책", "controls", "control", "control measures", "measures", "対策", "低減対策", "控制措施", "措施", "对策", "controles", "medidas", "mesures", "mesures de maîtrise"]),
];

pub fn fold(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// The columns whose name is that of a field, as `{field: index}`.
pub fn same_names(cx: &Cx, columns: &[String]) -> Map<String, Value> {
    let plain = |c: &str| fold(c.split(['(', '（', '[']).next().unwrap_or_default().trim_end_matches(['*', ' ', ':']));
    let mut out = Map::new();
    for (field, names) in NAMES {
        let own = fold(&cx.t(&format!("field.{field}"), &[]));
        let hit = columns.iter().enumerate().find(|(i, c)| {
            let c = plain(c);
            !c.is_empty() && (c == own || names.contains(&c.as_str())) && !out.values().any(|v| *v == json!(i))
        });
        if let Some((i, _)) = hit {
            out.insert(field.into(), json!(i));
        }
    }
    out
}

// ---------- reading ----------

/// UTF-8, a marked UTF-16, else the old encoding that reads it without a wrong letter, that of the person's language first.
pub fn decode(bytes: &[u8], lang: &str) -> String {
    if let Some((enc, _)) = Encoding::for_bom(bytes) {
        return enc.decode(bytes).0.into_owned();
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_string();
    }
    let order: &[&'static Encoding] = match lang {
        "ko" => &[EUC_KR, SHIFT_JIS, GB18030],
        "ja" => &[SHIFT_JIS, EUC_KR, GB18030],
        "zh-Hans" => &[GB18030, EUC_KR, SHIFT_JIS],
        _ => &[WINDOWS_1252],
    };
    let clean = order.iter().map(|e| e.decode(bytes)).find(|(_, _, wrong)| !wrong);
    clean.map_or_else(|| WINDOWS_1252.decode(bytes).0.into_owned(), |(text, ..)| text.into_owned())
}

/// Tab, semicolon or comma: the one that cuts the most lines alike. An empty line stays as an empty row, so that every row is where
/// the person sees it.
fn split(text: &str) -> Vec<Vec<String>> {
    let read = |by: u8| {
        let mut r = csv::ReaderBuilder::new().delimiter(by).has_headers(false).flexible(true).from_reader(text.as_bytes());
        let mut rows: Vec<Vec<String>> = vec![];
        for r in r.records().filter_map(Result::ok).take(CELLS) {
            // The reader steps over empty lines and says where it began to look, which may still be on the end of the line before.
            let from = r.position().map_or(0, |p| p.byte() as usize);
            let bytes = text.as_bytes();
            let ended = from == 0 || bytes[from - 1] == b'\n';
            let blank = bytes[from..].iter().take_while(|b| b"\r\n".contains(b)).filter(|b| **b == b'\n').count().saturating_sub(usize::from(!ended));
            rows.resize((rows.len() + blank).min(CELLS), vec![]);
            rows.push(r.iter().map(|c| c.trim().to_string()).collect());
        }
        rows
    };
    let alike = |rows: &Vec<Vec<String>>| {
        let wide: Vec<usize> = rows.iter().take(50).map(Vec::len).filter(|n| *n > 1).collect();
        wide.iter().map(|n| (wide.iter().filter(|x| *x == n).count(), *n)).max().unwrap_or((0, 0))
    };
    b",;\t".map(read).into_iter().max_by_key(alike).unwrap_or_default()
}

fn cell(d: &Data) -> String {
    match d {
        Data::Empty | Data::Error(_) => String::new(),
        Data::DateTime(t) => t.as_datetime().map(|t| t.format("%Y-%m-%d %H:%M").to_string().trim_end_matches(" 00:00").to_string()).unwrap_or_default(),
        d => d.as_string().unwrap_or_else(|| d.to_string()).trim().to_string(),
    }
}

#[derive(Default)]
pub struct Table {
    /// The first is line 1, also when it is empty.
    pub rows: Vec<Vec<String>>,
    /// The last lines of cells that were merged.
    merged: Vec<usize>,
}

/// The first sheet with something in it.
fn book(bytes: &[u8]) -> Out<Table> {
    let bad = || user("error.unread");
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| bad())?;
    let mut size = 0u64;
    for i in 0..zip.len() {
        size = size.saturating_add(zip.by_index_raw(i).map_err(|_| bad())?.size());
    }
    if size > UNPACKED {
        return Err(bad());
    }
    let mut book = Xlsx::new(Cursor::new(bytes)).map_err(|_| bad())?;
    for name in book.sheet_names() {
        // Cell by cell: a sheet with one cell in its last corner would claim a table of billions.
        let Ok(mut cells) = book.worksheet_cells_reader(&name) else { continue };
        let mut rows: Vec<Vec<String>> = vec![];
        let mut n = 0;
        while let Ok(Some(c)) = cells.next_cell() {
            let ((y, x), text) = (c.get_position(), cell(&Data::from(c.get_value().clone())));
            if text.is_empty() || x > 200 || y > 50_000 {
                continue;
            }
            rows.resize(rows.len().max(y as usize + 1), vec![]);
            let row = &mut rows[y as usize];
            row.resize(row.len().max(x as usize + 1), String::new());
            row[x as usize] = text;
            n += 1;
            if n >= CELLS {
                break;
            }
        }
        drop(cells);
        if n > 0 {
            let merged = book.merge_cells_by_sheet_name(&name).unwrap_or_default().iter().map(|d| d.end.0 as usize + 1).collect();
            return Ok(Table { rows, merged });
        }
    }
    Err(bad())
}

pub fn is_book(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04")
}

pub fn table_of(bytes: &[u8], lang: &str) -> Out<Table> {
    let table = if is_book(bytes) {
        book(bytes)?
    } else {
        let text = decode(bytes, lang);
        if text.chars().take(2000).any(|c| c == '\0' || c == '\u{fffd}') {
            return Err(user("error.unread"));
        }
        Table { rows: split(text.trim_start_matches('\u{feff}')), merged: vec![] }
    };
    if table.rows.iter().flatten().all(String::is_empty) { Err(user("error.unread")) } else { Ok(table) }
}

/// The words of a PDF, when it holds words and not only pictures of them.
pub fn pdf_text(bytes: &[u8]) -> Option<String> {
    // The reader panics on some broken files.
    let text = catch_unwind(AssertUnwindSafe(|| pdf_extract::extract_text_from_mem(bytes))).ok()?.ok()?;
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    (text.chars().filter(|c| c.is_alphanumeric()).count() >= 40).then(|| lines.join("\n"))
}

fn read(cx: &Cx, args: &Value) -> Rpc {
    let bytes = match args["file"]["data"].as_str() {
        Some(data) => store::decode(data)?,
        None => s(args, "text").into_bytes(),
    };
    if bytes.is_empty() {
        return Err(user("error.nothing"));
    }
    let table = table_of(&bytes, &cx.env.lang)?;
    let filled: Vec<(usize, &Vec<String>)> = table.rows.iter().enumerate().map(|(i, r)| (i + 1, r)).filter(|(_, r)| !r.iter().all(String::is_empty)).collect();
    let heads: Vec<Value> = filled.iter().filter(|(line, _)| *line <= HEADS.max(filled[0].0)).map(|(line, r)| json!({ "line": line, "text": in_one(r) })).collect();
    let head = match args["head"].as_u64().map(|n| n as usize) {
        Some(n) => filled.iter().position(|(line, _)| *line == n).ok_or_else(|| user("error.invalid"))?,
        None => head_of(cx, &filled[..heads.len()]),
    };
    let below = &filled[head + 1..];
    // A line below may go on further than the head does.
    let wide = filled[head..].iter().filter_map(|(_, r)| r.iter().rposition(|c| !c.is_empty())).max().map_or(0, |x| x + 1);
    let even = |r: &Vec<String>| (0..wide).map(|x| r.get(x).cloned().unwrap_or_default()).collect::<Vec<_>>();
    let columns = even(filled[head].1);
    let kept = &below[..below.len().min(ROWS)];
    let map = same_names(cx, &columns);
    Ok(json!({ "columns": columns, "rows": kept.iter().map(|(_, r)| even(r)).collect::<Vec<_>>(), "total": below.len(), "map": map, "head": filled[head].0, "heads": heads,
        "lines": kept.iter().map(|(line, _)| line).collect::<Vec<_>>(), "merged": table.merged.iter().any(|end| *end >= filled[head].0) }))
}

/// A line of the table in one text, to tell it from the others.
fn in_one(row: &[String]) -> String {
    row.iter().filter(|c| !c.is_empty()).map(|c| c.split_whitespace().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join(" · ").chars().take(TITLE_MAX).collect()
}

/// Which of the first lines names the columns: the one with the most known names, else the first that is about as wide as the table.
fn head_of(cx: &Cx, first: &[(usize, &Vec<String>)]) -> usize {
    let cells = |r: &[String]| r.iter().filter(|c| !c.is_empty()).count();
    let widest = first.iter().map(|(_, r)| cells(r)).max().unwrap_or(0);
    let enough = |r: &[String]| cells(r) * 2 >= widest && cells(r) >= widest.min(2);
    let known = |r: &Vec<String>| if enough(r) { same_names(cx, r).len() } else { 0 };
    let most = first.iter().map(|(_, r)| known(r)).max().unwrap_or(0);
    first.iter().position(|(_, r)| if most > 0 { known(r) == most } else { enough(r) }).unwrap_or(0)
}

// ---------- checking ----------

/// 1 to 5, or the name of the step. An empty cell is no score yet.
fn step(cell: &str, names: &[Vec<String>]) -> Result<Value, ()> {
    if cell.is_empty() {
        return Ok(Value::Null);
    }
    if let Ok(n) = cell.parse::<f64>() {
        return if n.fract() == 0.0 && (1.0..=5.0).contains(&n) { Ok(json!(n as i64)) } else { Err(()) };
    }
    names.iter().find_map(|n| n.iter().position(|x| fold(x) == fold(cell))).map(|i| json!(i + 1)).ok_or(())
}

fn names(cx: &Cx, scale: &str) -> Out<Vec<Vec<String>>> {
    let own = store::prefs(cx.c)?["levels"][scale].as_array().map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect::<Vec<_>>()).unwrap_or_default();
    Ok(vec![own, (1..=5).map(|n| cx.t(&format!("{scale}.{n}"), &[])).collect()])
}

fn check(cx: &Cx, args: &Value) -> Rpc {
    let rows = args["rows"].as_array().ok_or_else(|| user("error.invalid"))?;
    if rows.len() > ROWS {
        return Err(user("error.many"));
    }
    let register = args["register"].as_i64();
    let mut known: Vec<(String, String)> = store::all(cx.c, "risk")?
        .iter()
        .filter(|r| register.is_none_or(|id| r.data["register"] == id || r.data["register"]["id"] == id))
        .map(|r| (fold(&r.title), fold(r.text("place"))))
        .collect();
    let (likely, severe) = (names(cx, "likelihood")?, names(cx, "severity")?);
    let (mut good, mut bad, mut same) = (vec![], vec![], 0);
    for (i, row) in rows.iter().enumerate() {
        let at = |field: &str| args["map"][field].as_u64().and_then(|x| row[x as usize].as_str()).map(str::trim).unwrap_or_default();
        if FIELDS.iter().all(|f| at(f).is_empty()) {
            continue;
        }
        let long = |field: &str, max: usize| at(field).chars().count() > max;
        let (a, b) = (step(at("likelihood"), &likely), step(at("severity"), &severe));
        let why = if at("title").is_empty() {
            "no_title"
        } else if long("title", TITLE_MAX) || long("description", TEXT_MAX) || ["hazard", "category", "place"].iter().any(|f| long(f, TITLE_MAX)) {
            "long"
        } else if a.is_err() || b.is_err() {
            "scale"
        } else {
            ""
        };
        if !why.is_empty() {
            // Without `lines` the head was the first line and nothing was empty.
            let line = args["lines"][i].as_u64().unwrap_or(i as u64 + 2);
            bad.push(json!({ "line": line, "why": format!("sheet_bad.{why}") }));
            continue;
        }
        let key = (fold(at("title")), fold(at("place")));
        if known.contains(&key) {
            same += 1;
            continue;
        }
        known.push(key);
        let controls: Vec<Value> = at("controls").split([';', '\n', '；']).map(str::trim).filter(|c| !c.is_empty()).map(|c| json!({ "name": c.chars().take(TITLE_MAX).collect::<String>(), "type": "admin" })).collect();
        good.push(json!({ "title": at("title"), "hazard": at("hazard"), "description": at("description"), "category": at("category"), "place": at("place"),
            "likelihood": a.unwrap_or_default(), "severity": b.unwrap_or_default(), "controls": controls }));
    }
    Ok(json!({ "good": good, "bad": bad, "same": same }))
}

pub fn call(cx: &Cx, method: &str, args: &Value) -> Rpc {
    match method {
        "sheet.read" => read(cx, args),
        "sheet.check" => check(cx, args),
        _ => Err(not_found(method)),
    }
}

// ---------- writing ----------

/// A text that a spreadsheet would run as a formula gets a `'` in front. A number stays a number.
fn harmless(text: &str) -> String {
    if text.starts_with(['=', '+', '-', '@', '\t', '\r']) && text.parse::<f64>().is_err() { format!("'{text}") } else { text.to_string() }
}

/// UTF-8 with its mark in front, so that Excel reads every language.
pub fn csv(rows: &[Vec<String>]) -> Vec<u8> {
    let mut w = csv::WriterBuilder::new().flexible(true).terminator(csv::Terminator::CRLF).from_writer(b"\xef\xbb\xbf".to_vec());
    for row in rows {
        // Writing into memory does not fail.
        let _ = w.write_record(row.iter().map(|c| harmless(c)));
    }
    w.into_inner().unwrap_or_default()
}

/// The empty form for risks: the names of the columns and one line as an example.
pub fn form(cx: &Cx, as_csv: bool) -> Out<Vec<u8>> {
    let head: Vec<String> = FIELDS.iter().map(|f| cx.t(&format!("field.{f}"), &[])).collect();
    let mut line = cx.list("sample.form_line");
    line.resize(FIELDS.len(), String::new());
    if as_csv {
        return Ok(csv(&[head, line]));
    }
    let mut book = rust_xlsxwriter::Workbook::new();
    let sheet = book.add_worksheet();
    let bold = rust_xlsxwriter::Format::new().set_bold();
    let failed = |e: rust_xlsxwriter::XlsxError| {
        eprintln!("form: {e}");
        user("error.export")
    };
    for (x, (h, v)) in head.iter().zip(&line).enumerate() {
        sheet.write_string_with_format(0, x as u16, h, &bold).map_err(failed)?;
        match v.parse::<f64>() {
            Ok(n) => sheet.write_number(1, x as u16, n).map_err(failed)?,
            Err(_) => sheet.write_string(1, x as u16, v).map_err(failed)?,
        };
        sheet.set_column_width(x as u16, 20).map_err(failed)?;
    }
    sheet.set_freeze_panes(1, 0).map_err(failed)?;
    book.save_to_buffer().map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{self, This};
    use base64::Engine;
    use base64::prelude::BASE64_STANDARD;
    use plugin_kit::App;
    use std::sync::Arc;

    fn open() -> Arc<App> {
        App::test(This, env!("CARGO_MANIFEST_DIR"), "ko")
    }

    fn file(bytes: &[u8]) -> Value {
        json!({ "file": { "name": "a", "data": BASE64_STANDARD.encode(bytes) } })
    }

    #[test]
    fn a_table_is_read_from_every_kind_of_file() {
        let app = open();
        let text = "위험,장소,가능성,중대성,비고\n끼임,\"가공동, 1층\",4,5,x\n\n추락,옥상,9,5,\n";
        let want = json!({ "title": 0, "place": 1, "likelihood": 2, "severity": 3 });
        for args in [json!({ "text": text }), file(text.as_bytes()), file(&EUC_KR.encode(text).0), json!({ "text": text.replace("\"가공동, 1층\"", "가공동 1층").replace(',', "\t") })] {
            let r = app.call("sheet.read", &args).unwrap();
            assert_eq!((&r["map"], &r["rows"][0][0], &r["columns"][4]), (&want, &json!("끼임"), &json!("비고")));
        }
        assert_eq!(app.call("sheet.read", &json!({ "text": " " })).unwrap_err().1, "error.nothing");
        assert_eq!(app.call("sheet.read", &file(&[0x50, 0x4b, 3, 4, 0, 0])).unwrap_err().1, "error.unread");
        assert_eq!(app.call("sheet.read", &file(&[0xd0, 0xcf, 0x11, 0, 0, 1])).unwrap_err().1, "error.unread");
    }

    #[test]
    fn the_names_of_the_columns_may_stand_below_a_title() {
        let app = open();
        let text = "2026년 위험성 평가표\n\n위험,장소,가능성,중대성\n끼임,1동,4,5\n\n추락,옥상,9,5,비고\n감전,2동,2,3\n";
        let mut book = rust_xlsxwriter::Workbook::new();
        let sheet = book.add_worksheet();
        let plain = rust_xlsxwriter::Format::new();
        for (y, line) in text.lines().enumerate().skip(1) {
            for (x, c) in line.split(',').enumerate().filter(|(_, c)| !c.is_empty()) {
                sheet.write_string(y as u32, x as u16, c).unwrap();
            }
        }
        sheet.merge_range(0, 0, 0, 3, "2026년 위험성 평가표", &plain).unwrap();
        let titled = book.save_to_buffer().unwrap();
        for args in [json!({ "text": text }), json!({ "text": text.replace(',', "\t") }), json!({ "text": text.replace(',', ";") }), file(text.as_bytes()), file(text.replace('\n', "\r\n").as_bytes()), file(&titled)] {
            let r = app.call("sheet.read", &args).unwrap();
            assert_eq!((&r["head"], &r["columns"], &r["map"]), (&json!(3), &json!(["위험", "장소", "가능성", "중대성", ""]), &json!({ "title": 0, "place": 1, "likelihood": 2, "severity": 3 })));
            assert_eq!((&r["lines"], &r["total"], &r["merged"]), (&json!([4, 6, 7]), &json!(3), &json!(false)));
            assert_eq!((&r["heads"][0], &r["heads"][1]), (&json!({ "line": 1, "text": "2026년 위험성 평가표" }), &json!({ "line": 3, "text": "위험 · 장소 · 가능성 · 중대성" })));
            let checked = app.call("sheet.check", &r).unwrap();
            assert_eq!((checked["good"].as_array().unwrap().len(), &checked["bad"]), (2, &json!([{ "line": 6, "why": "sheet_bad.scale" }])));
            let mut other = args.clone();
            other["head"] = json!(4);
            let r = app.call("sheet.read", &other).unwrap();
            assert_eq!((&r["columns"][0], &r["lines"]), (&json!("끼임"), &json!([6, 7])));
            other["head"] = json!(2);
            assert_eq!(app.call("sheet.read", &other).unwrap_err().1, "error.invalid");
        }
        let mut book = rust_xlsxwriter::Workbook::new();
        let sheet = book.add_worksheet();
        for (x, c) in ["장소", "위험"].iter().enumerate() {
            sheet.write_string(0, x as u16, *c).unwrap();
        }
        sheet.merge_range(1, 0, 2, 0, "1동", &plain).unwrap();
        sheet.write_string(1, 1, "끼임").unwrap().write_string(2, 1, "추락").unwrap();
        let r = app.call("sheet.read", &file(&book.save_to_buffer().unwrap())).unwrap();
        assert_eq!((&r["merged"], &r["rows"]), (&json!(true), &json!([["1동", "끼임"], ["", "추락"]])));
        // Names that nobody knows: the first line as wide as the table.
        let r = app.call("sheet.read", &json!({ "text": "우리 표\n가,나,다\n1,2,3" })).unwrap();
        assert_eq!((&r["head"], &r["columns"]), (&json!(2), &json!(["가", "나", "다"])));
    }

    #[test]
    fn the_empty_form_comes_back_as_it_was_made() {
        let app = open();
        let env = app.env();
        let c = app.db().unwrap();
        let cx = app::cx(&c, &env, "").unwrap();
        for as_csv in [true, false] {
            let r = read(&cx, &file(&form(&cx, as_csv).unwrap())).unwrap();
            assert_eq!(r["map"], json!({ "title": 0, "hazard": 1, "description": 2, "category": 3, "place": 4, "likelihood": 5, "severity": 6, "controls": 7 }));
            let checked = check(&cx, &r).unwrap();
            assert_eq!((checked["good"].as_array().unwrap().len(), checked["bad"].clone()), (1, json!([])), "{checked}");
            assert!(!checked["good"][0]["controls"].as_array().unwrap().is_empty());
        }
    }

    #[test]
    fn lines_that_cannot_come_in_say_why() {
        let app = open();
        let rows = json!([["끼임", "4", "5"], ["", "1", "1"], ["추락", "9", "5"], ["감전", "", ""], ["끼임 ", "1", "1"], ["화재", "높음", "심각"], ["넘어짐", "2.5", "1"], ["", "", ""], ["가".repeat(201), "1", "1"]]);
        let r = app.call("sheet.check", &json!({ "columns": ["위험", "가능성", "중대성"], "rows": rows, "map": { "title": 0, "likelihood": 1, "severity": 2 } })).unwrap();
        assert_eq!(r["good"].as_array().unwrap().iter().map(|g| (g["title"].clone(), g["likelihood"].clone(), g["severity"].clone())).collect::<Vec<_>>(), [
            (json!("끼임"), json!(4), json!(5)), (json!("감전"), Value::Null, Value::Null), (json!("화재"), json!(4), json!(4))
        ]);
        assert_eq!(r["bad"], json!([{ "line": 3, "why": "sheet_bad.no_title" }, { "line": 4, "why": "sheet_bad.scale" }, { "line": 8, "why": "sheet_bad.scale" }, { "line": 10, "why": "sheet_bad.long" }]));
        assert_eq!(r["same"], 1);
    }

    #[test]
    fn formulas_are_disarmed_and_numbers_are_not() {
        let row = ["=1+1", "-5", "-a", "@x", "+82", "a,\"b\"\nc"].map(String::from).to_vec();
        assert_eq!(String::from_utf8(csv(&[row])).unwrap(), "\u{feff}'=1+1,-5,'-a,'@x,+82,\"a,\"\"b\"\"\nc\"\r\n");
    }
}
