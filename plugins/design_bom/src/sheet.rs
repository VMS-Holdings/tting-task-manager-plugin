//! Tables in and out: workbooks, delimited text and pasted tables become rows of text, and rows become a workbook or a zip.
use crate::docs;
use calamine::{DataRef, Reader, Xlsx};
use encoding_rs::{EUC_KR, Encoding};
use plugin_kit::App;
use plugin_kit::rpc::{Fault, Out, Rpc, user};
use plugin_kit::serde_json::{Value, json};
use rust_xlsxwriter::{Format, Workbook};
use std::collections::{BTreeMap, HashSet};
use std::io::{Cursor, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Lines of one import, and the lines above them where the titles may be.
const ROWS: usize = 2010;
const HEAD_WITHIN: usize = 10;
const COLUMNS: usize = 60;
const CELL_TOP: usize = 2000;
const UNPACKED_TOP: u64 = 512 << 20;
/// What a cell of a workbook can hold.
const XLSX_TEXT: usize = 32_767;

pub enum Cell {
    Text(String),
    Num(f64),
    Head(String),
}

#[derive(Debug, Default)]
pub struct Grid {
    pub sheets: Vec<String>,
    pub sheet: String,
    pub rows: Vec<Vec<String>>,
    pub more: bool,
}

fn unread(why: impl std::fmt::Display) -> Fault {
    eprintln!("sheet: {why}");
    user("error.sheet_read")
}

fn failed(why: impl std::fmt::Display) -> Fault {
    eprintln!("sheet: {why}");
    user("error.failed")
}

// ---------- out ----------

/// A name a workbook allows, unlike the ones before it.
fn sheet_name(name: &str, used: &mut HashSet<String>) -> String {
    let clean: String = name.chars().map(|c| if "[]:*?/\\".contains(c) || c.is_control() { ' ' } else { c }).collect();
    let clean = clean.trim().trim_matches('\'').trim();
    let base = if clean.is_empty() { "Sheet" } else { clean };
    (1..)
        .map(|n| {
            let end = if n == 1 { String::new() } else { format!(" {n}") };
            // The limit counts UTF-16 units.
            let mut kept = String::new();
            let mut size = end.len();
            for c in base.chars() {
                size += c.len_utf16();
                if size > 31 {
                    break;
                }
                kept.push(c);
            }
            kept + &end
        })
        .find(|n| used.insert(n.to_lowercase()))
        .unwrap_or_default()
}

pub fn write(sheets: &[(String, Vec<Vec<Cell>>)]) -> Out<Vec<u8>> {
    let mut book = Workbook::new();
    let bold = Format::new().set_bold();
    let mut used = HashSet::new();
    for (name, rows) in sheets {
        let page = book.add_worksheet();
        page.set_name(sheet_name(name, &mut used)).map_err(failed)?;
        for (r, row) in rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                let (r, c) = (r as u32, c as u16);
                // `write_string` never makes a formula of a text that starts with `=`.
                match cell {
                    Cell::Num(n) if n.is_finite() => page.write_number(r, c, *n),
                    Cell::Num(n) => page.write_string(r, c, n.to_string()),
                    Cell::Text(t) if t.is_empty() => continue,
                    Cell::Text(t) => page.write_string(r, c, clip(t, XLSX_TEXT)),
                    Cell::Head(t) => page.write_string_with_format(r, c, clip(t, XLSX_TEXT), &bold),
                }
                .map_err(failed)?;
            }
        }
        if rows.first().is_some_and(|r| matches!(r.first(), Some(Cell::Head(_)))) {
            page.set_freeze_panes(1, 0).map_err(failed)?;
        }
        page.autofit();
    }
    book.save_to_buffer().map_err(failed)
}

/// The path of a file inside the zip: no way out of the folder it is unpacked in, and no name Windows refuses.
fn inside(path: &str) -> String {
    let part = |p: &str| -> String {
        let p: String = p.chars().map(|c| if "<>:\"|?*\\".contains(c) || c.is_control() { '_' } else { c }).collect();
        p.trim().trim_end_matches('.').to_string()
    };
    let parts: Vec<String> = path.split('/').map(part).filter(|p| !p.is_empty()).collect();
    if parts.is_empty() { "file".into() } else { parts.join("/") }
}

pub fn zip(files: &[(String, Vec<u8>)]) -> Out<Vec<u8>> {
    let mut out = zip::ZipWriter::new(Cursor::new(vec![]));
    let how = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut used = HashSet::new();
    for (name, bytes) in files {
        let name = inside(name);
        let dot = name.rfind('.').filter(|d| *d > name.rfind('/').map_or(0, |s| s + 1)).unwrap_or(name.len());
        let free = (1..).map(|n| if n == 1 { name.clone() } else { format!("{} ({n}){}", &name[..dot], &name[dot..]) }).find(|n| used.insert(n.to_lowercase()));
        out.start_file(free.unwrap_or_default(), how).map_err(failed)?;
        out.write_all(bytes).map_err(failed)?;
    }
    Ok(out.finish().map_err(failed)?.into_inner())
}

// ---------- in ----------

fn clip(text: &str, top: usize) -> String {
    if text.len() <= top { text.to_string() } else { text.chars().take(top).collect() }
}

fn tidy(text: &str) -> String {
    clip(&text.split_whitespace().collect::<Vec<_>>().join(" "), CELL_TOP)
}

/// `2.0` as `2`, and `0.30000000000000004` as `0.3`.
fn number(n: f64) -> String {
    let near = (n * 1e9).round() / 1e9;
    let shown = if n.abs() < 1e6 && near.is_finite() { near } else { n };
    if shown == 0.0 { "0".into() } else { shown.to_string() }
}

fn value(v: &DataRef) -> String {
    match v {
        DataRef::Empty | DataRef::Error(_) => String::new(),
        DataRef::Int(n) => n.to_string(),
        DataRef::Float(n) => number(*n),
        DataRef::String(s) => tidy(s),
        DataRef::SharedString(s) => tidy(s),
        DataRef::Bool(b) => b.to_string(),
        DataRef::DateTime(d) => {
            let (y, m, day, ..) = d.to_ymd_hms_milli();
            format!("{y:04}-{m:02}-{day:02}")
        }
        DataRef::DateTimeIso(s) | DataRef::DurationIso(s) => s.strip_suffix("T00:00:00").unwrap_or(s).to_string(),
    }
}

/// Cell by cell: one stray cell far away must not cost the memory of all between.
fn workbook(bytes: &[u8], sheet: Option<&str>) -> Out<Grid> {
    let mut packed = zip::ZipArchive::new(Cursor::new(bytes)).map_err(unread)?;
    let mut size = 0u64;
    for i in 0..packed.len() {
        size = size.saturating_add(packed.by_index_raw(i).map_err(unread)?.size());
    }
    if size > UNPACKED_TOP {
        return Err(unread("too large when unpacked"));
    }
    let mut book: Xlsx<_> = Xlsx::new(Cursor::new(bytes)).map_err(unread)?;
    let sheets = book.sheet_names();
    let wanted = sheet.filter(|s| sheets.iter().any(|n| n == s)).map(String::from);
    let tries = wanted.map_or_else(|| sheets.clone(), |s| vec![s]);
    let mut out = Grid { sheet: tries.first().cloned().ok_or_else(|| user("error.sheet_empty"))?, sheets, ..Grid::default() };
    let mut read = false;
    for name in tries {
        // A sheet that holds a chart has no cells to read.
        let Ok(mut cells) = book.worksheet_cells_reader(&name) else { continue };
        read = true;
        let mut rows: BTreeMap<u32, Vec<String>> = BTreeMap::new();
        let mut more = false;
        while let Some(cell) = cells.next_cell().map_err(unread)? {
            let (r, c) = cell.get_position();
            let text = value(cell.get_value());
            if text.is_empty() || c as usize >= COLUMNS {
                continue;
            }
            if rows.len() >= ROWS && !rows.contains_key(&r) {
                more = true;
                break;
            }
            let row = rows.entry(r).or_default();
            if row.len() <= c as usize {
                row.resize(c as usize + 1, String::new());
            }
            row[c as usize] = text;
        }
        if !rows.is_empty() {
            return Ok(Grid { sheet: name, rows: even(rows.into_values().collect()), more, ..out });
        }
        out.sheet = out.sheets.first().cloned().unwrap_or_default();
    }
    if read { Err(user("error.sheet_empty")) } else { Err(unread("no sheet could be read")) }
}

/// Every row as wide as the widest, without the columns that are empty at the end.
fn even(mut rows: Vec<Vec<String>>) -> Vec<Vec<String>> {
    let wide = rows.iter().map(|r| r.iter().rposition(|c| !c.is_empty()).map_or(0, |n| n + 1)).max().unwrap_or(0);
    rows.iter_mut().for_each(|r| r.resize(wide, String::new()));
    rows
}

pub fn decode(bytes: &[u8]) -> Option<String> {
    if let Some((e, mark)) = Encoding::for_bom(bytes) {
        return Some(e.decode_without_bom_handling(&bytes[mark..]).0.into_owned());
    }
    if bytes.contains(&0) {
        return None;
    }
    Some(match std::str::from_utf8(bytes) {
        Ok(t) => t.to_string(),
        Err(_) => EUC_KR.decode(bytes).0.into_owned(),
    })
}

fn split(text: &str, mark: u8, top: usize) -> (Vec<Vec<String>>, bool) {
    // An inch sign such as `1/2"` would swallow the lines after it.
    let quoted = text.bytes().filter(|b| *b == b'"').count() % 2 == 0;
    let mut r = csv::ReaderBuilder::new().delimiter(mark).has_headers(false).flexible(true).quoting(quoted).from_reader(text.as_bytes());
    let mut rows = vec![];
    for record in r.records().filter_map(Result::ok) {
        let row: Vec<String> = record.iter().take(COLUMNS).map(tidy).collect();
        if row.iter().all(String::is_empty) {
            continue;
        }
        if rows.len() == top {
            return (rows, true);
        }
        rows.push(row);
    }
    (rows, false)
}

/// The mark that parts the most first lines into the same number of cells.
fn mark_of(text: &str) -> u8 {
    let head: String = text.lines().take(40).collect::<Vec<_>>().join("\n");
    let score = |mark: u8| {
        let (rows, _) = split(&head, mark, 20);
        let mut widths: BTreeMap<usize, usize> = BTreeMap::new();
        rows.iter().filter(|r| r.len() > 1).for_each(|r| *widths.entry(r.len()).or_default() += 1);
        widths.into_iter().map(|(wide, n)| (n, wide)).max().unwrap_or_default()
    };
    // Of equals the first stays: a tab is hardly ever part of a cell.
    b"\t,;|".iter().copied().map(|m| (score(m), m)).fold(((0, 0), b','), |best, now| if now.0 > best.0 { now } else { best }).1
}

fn delimited(text: &str, tabs_first: bool) -> Grid {
    let mut text = text.trim_start_matches('\u{feff}');
    let mut mark = None;
    if let Some(rest) = text.strip_prefix("sep=") {
        mark = rest.bytes().next().filter(|b| b"\t,;|".contains(b));
        text = text.split_once('\n').map_or("", |t| t.1);
    }
    if tabs_first && text.contains('\t') {
        mark = Some(b'\t');
    }
    let (mut rows, more) = split(text, mark.unwrap_or_else(|| mark_of(text)), ROWS);
    // A table of a chat or a wiki: a bar at both ends, and a line of dashes under the titles.
    if rows.len() > 1 && text.lines().filter(|l| !l.trim().is_empty()).all(|l| l.trim_start().starts_with('|')) {
        rows.retain(|r| !r.iter().all(|c| c.chars().all(|c| "-: ".contains(c))));
        rows.iter_mut().filter(|r| !r.is_empty()).for_each(|r| drop(r.remove(0)));
    }
    Grid { rows: even(rows), more, ..Grid::default() }
}

/// What a file is, its bytes say and not its name. Without `sheet`, the first one that holds something.
pub fn read(name: &str, bytes: &[u8], sheet: Option<&str>) -> Out<Grid> {
    let run = || -> Out<Grid> {
        if bytes.starts_with(b"PK\x03\x04") {
            return workbook(bytes, sheet);
        }
        if bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) || bytes.starts_with(b"%PDF") {
            return Err(unread(format!("{name}: not a table")));
        }
        let text = decode(bytes).ok_or_else(|| unread(format!("{name}: not text")))?;
        Ok(delimited(&text, false))
    };
    let grid = catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|_| Err(unread(format!("{name}: broken"))))?;
    if grid.rows.is_empty() { Err(user("error.sheet_empty")) } else { Ok(grid) }
}

pub fn pasted(text: &str) -> Grid {
    delimited(text, true)
}

// ---------- titles ----------

/// Words of the seven languages, written as [`plain`] leaves them.
const TITLES: &[(&str, &str)] = &[
    ("ext", "외부품번 외부품번호 외부코드 업체품번 고객품번 고객사품번 제조사품번 거래처품번 메이커품번 sku mpn externalpartnumber externalpartno externalnumber manufacturerpartnumber manufacturerpartno mfrpartnumber mfrpartno mfgpartnumber supplierpartnumber supplierpartno vendorpartnumber vendorpartno customerpartnumber 外部品番 メーカー品番 メーカ品番 メーカー型番 客先品番 仕入先品番 外部料号 供应商料号 厂家料号 客户料号 制造商料号 外部编号 numeroexterno referenciaexterna codigoexterno referenciadelproveedor referenciaproveedor referenciafabricante referenceexterne numeroexterne referencefournisseur reffournisseur referencefabricant codigodofornecedor referenciadofornecedor codigodofabricante"),
    ("number", "품번 품목번호 품목코드 부품번호 부품코드 부품품번 자재번호 자재코드 제품번호 제품코드 도번 도면번호 코드 partnumber partno part# partnum pn p/n partcode itemcode materialnumber code 品番 部品番号 部番 部品コード 品目番号 品目コード 図番 図面番号 料号 物料编码 物料编号 物料代码 物料号 零件号 零件编号 件号 图号 编码 numerodepieza numerodeparte ndepieza ndeparte codigo codigodepieza codigodearticulo referencia numerodepiece ndepiece referencepiece codearticle codepiece numerodapeca numerodepeca ndapeca codigodapeca codigodoitem partnumber"),
    ("name", "품명 이름 부품명 부품이름 품목명 품목 자재명 제품명 명칭 partname itemname name componentname component title productname 品名 部品名 部品名称 品目名 品目 名称 名前 物料名称 零件名称 部件名称 产品名称 nombre nombredepieza nombredelapieza denominacion articulo nom nomdelapiece nomdepiece designation libelle nome nomedapeca nomedoitem denominacao"),
    ("qty", "수량 소요량 소요수량 개수 원단위 사용량 필요수량 qty qnty quantity qtyper qtyperassembly quantityper pcs 数量 員数 個数 使用数 用量 数目 单机用量 cantidad cant ctd quantite qte quantidade qtd qtde quant"),
    ("refs", "위치번호 위치 참조번호 참조지정자 참조 refdes ref.des refdesignator referencedesignator referencedesignators references designator designators location locations 位置番号 位置 部品記号 回路記号 参照番号 リファレンス 位号 位置号 designador designadores ubicacion repere reperes emplacement designateur localizacao"),
    ("seq", "순번 순서 번호 연번 no nr n° seq sequence sequenceno sequencenumber findno findnumber lineno line # № position pos 番号 順番 順序 項番 連番 序号 项次 行号 orden secuencia posicion ordre sequence rang ordem sequencia posicao"),
    ("note", "비고 메모 참고 특이사항 note notes remark remarks comment comments memo 備考 メモ 摘要 注記 备注 注释 说明 nota notas observaciones observacion comentario comentarios remarque remarques commentaire commentaires observacao observacoes obs"),
    ("level", "단계 레벨 수준 level lvl lv bomlevel 階層 レベル 段階 层级 级别 层次 阶层 nivel niveau"),
    ("rev", "버전 리비전 개정 개정번호 rev revision version ver 版 版数 改訂 リビジョン バージョン 版本 版次 revisao versao indice"),
    ("unit", "단위 unit units uom unitofmeasure 単位 单位 unidad unidaddemedida unite unidade unidadedemedida um"),
];

/// Lower case, without accents, spaces and marks: `Part No.` and `PART NO` are one title.
fn plain(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter_map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => Some('a'),
            'é' | 'è' | 'ê' | 'ë' => Some('e'),
            'í' | 'î' | 'ï' => Some('i'),
            'ó' | 'ô' | 'õ' | 'ö' => Some('o'),
            'ú' | 'û' | 'ü' => Some('u'),
            'ç' => Some('c'),
            'º' => Some('°'),
            '.' | ',' | ':' | '_' | '-' | '\'' | '*' | '’' => None,
            c if c.is_whitespace() || c.is_control() => None,
            c => Some(c),
        })
        .collect()
}

fn title(cell: &str) -> Option<&'static str> {
    if cell.is_empty() || cell.chars().count() > 40 {
        return None;
    }
    // `n° de pièce`, `nº da peça`
    let find = |word: &str| {
        let bare = word.replace('°', "");
        let hit = |list: &str| list.split(' ').any(|w| w == word || (bare.len() > 2 && w == bare));
        TITLES.iter().find(|(_, list)| hit(list)).map(|(kind, _)| *kind)
    };
    let low = cell.to_lowercase();
    // In French and Portuguese a `référence` is the part number, in English it is the place on the board.
    match low.trim() {
        "référence" | "réf" | "réf." | "referência" => return Some("number"),
        "reference" | "ref" | "ref." => return Some("refs"),
        _ => {}
    }
    let whole = plain(cell);
    let before = plain(cell.split(['(', '（', '[', '/', '\n']).next().unwrap_or_default());
    find(&whole).or_else(|| find(&before)).or(match whole.as_str() {
        "itemno" | "itemnumber" | "item" | "description" | "part" | "partdescription" | "itemdescription" | "descripcion" | "descricao" => Some("?"),
        _ => None,
    })
}

/// What each column of a title row is. A kind is given once, to the first column.
fn kinds(row: &[String]) -> Vec<Option<&'static str>> {
    let mut out: Vec<Option<&'static str>> = row.iter().map(|c| title(c)).collect();
    let mut seen = HashSet::new();
    out.iter_mut().for_each(|k| {
        if k.is_some_and(|k| k != "?" && !seen.insert(k)) {
            *k = None;
        }
    });
    for n in 0..out.len() {
        if out[n] != Some("?") {
            continue;
        }
        let word = plain(&row[n]);
        // `Item` counts the lines where there is a part number, and `Description` is the name where there is no other.
        let choices: &[&'static str] = if word == "itemno" || word == "itemnumber" {
            if seen.contains("number") { &["seq"] } else { &["number"] }
        } else if word == "item" {
            if seen.contains("number") && seen.contains("name") { &["seq"] } else { &["name", "number"] }
        } else if word == "part" {
            &["name", "number"]
        } else {
            &["name", "note"]
        };
        out[n] = choices.iter().copied().find(|k| seen.insert(k));
    }
    out
}

/// The row of the titles, within the first ten, and what each column is.
pub fn columns(rows: &[Vec<String>]) -> (Option<usize>, Vec<Option<&'static str>>) {
    let score = |row: &Vec<String>| {
        let k = kinds(row);
        let n = k.iter().flatten().count();
        let names = k.iter().flatten().any(|k| ["number", "ext", "name"].contains(k));
        if names && (n > 1 || row.iter().filter(|c| !c.is_empty()).count() == 1) { n } else { 0 }
    };
    let best = rows.iter().take(HEAD_WITHIN).enumerate().map(|(n, r)| (score(r), n)).fold((0, 0), |best, now| if now.0 > best.0 { now } else { best });
    if best.0 == 0 {
        return (None, vec![None; rows.iter().map(Vec::len).max().unwrap_or(0)]);
    }
    (Some(best.1), kinds(&rows[best.1]))
}

/// `bom.sheet`: a file or a pasted table, with a first guess at its columns.
pub fn open(app: &App, a: &Value) -> Rpc {
    let (name, grid) = if a["upload"].is_object() {
        let (name, bytes) = docs::upload_bytes(&app.env(), &a["upload"])?;
        let grid = read(&name, &bytes, a["sheet"].as_str())?;
        (name, grid)
    } else {
        let text = a["text"].as_str().unwrap_or_default();
        if text.trim().is_empty() {
            return Err(user("error.text"));
        }
        (String::new(), pasted(text))
    };
    if grid.rows.is_empty() {
        return Err(user("error.sheet_empty"));
    }
    let (header, columns) = columns(&grid.rows);
    Ok(json!({ "name": name, "sheets": grid.sheets, "sheet": grid.sheet, "header": header, "rows": grid.rows, "more": grid.more, "columns": columns }))
}
