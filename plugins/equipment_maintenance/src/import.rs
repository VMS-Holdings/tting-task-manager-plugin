//! Puts in parts, machines and readings from a spreadsheet or pasted rows. `read` shows what is there, `plan` says row by row what
//! would happen, `run` does what `plan` said.
use crate::app;
use crate::common::{Cx, READING, id, local, moment, units};
use crate::{files, names};
use calamine::{Data, Reader};
use chrono::{NaiveDate, NaiveTime};
use plugin_kit::rpc::{Out, Rpc, s, user};
use plugin_kit::serde_json::{Map, Value, json};
use plugin_kit::{LANGS, db};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::Cursor;

const BYTES: usize = 10 * 1024 * 1024;
const ROWS: usize = 5000;

fn columns(kind: &str) -> Out<&'static [&'static str]> {
    match kind {
        "parts" => Ok(&["name", "code", "about", "price", "types", "location", "bin", "stock", "low", "high", "assets", "vendor", "vendor_code", "lead", "unit"]),
        "assets" => Ok(&["name", "code", "about", "location", "criticality", "serial", "year", "maker", "model", "types", "parent", "vendor"]),
        "readings" => Ok(&["at", "value"]),
        _ => Err(user("error.failed")),
    }
}

/// Heads people write besides the names of the columns on the screen, without spaces and in small letters.
fn known(column: &str) -> &'static [&'static str] {
    match column {
        "name" => &["품명", "부품명", "부품", "자재명", "설비명", "설비", "장비명", "장비", "partname", "part", "item", "assetname", "asset", "equipment", "machine", "品名", "部品名", "設備名", "设备名称", "备件名称", "nombre", "nom", "nome"],
        "code" => &["품번", "부품코드", "설비코드", "관리번호", "partnumber", "partno", "partid", "sku", "id", "barcode", "qrcode", "品番", "编号", "código", "codigo", "référence"],
        "about" => &["비고", "내용", "규격", "description", "details", "備考", "描述", "descripción", "descrição"],
        "price" => &["단가", "가격", "매입단가", "unitcost", "unitprice", "cost", "price", "averageunitcost", "単価", "单价", "precio", "prix", "preço"],
        "types" => &["분류", "구분", "type", "types", "category", "parttype", "assettype", "種類", "类型", "tipo", "type"],
        "location" => &["장소", "창고", "보관장소", "설치장소", "location", "site", "warehouse", "場所", "位置", "ubicación", "emplacement", "localização"],
        "bin" => &["선반", "칸", "위치상세", "bin", "area", "shelf", "棚", "库位"],
        "stock" => &["수량", "현재고", "재고수량", "보유수량", "quantity", "qty", "instock", "onhand", "available", "在庫", "在庫数", "库存", "cantidad", "quantité", "quantidade"],
        "low" => &["최소재고", "안전재고", "최소수량", "min", "minimum", "minimumquantity", "reorderpoint", "最小在庫", "最低库存"],
        "high" => &["최대재고", "최대수량", "max", "maximum", "maximumquantity", "最大在庫", "最高库存"],
        "assets" => &["적용설비", "사용설비", "assets", "asset", "usedby", "使用設備", "适用设备"],
        "vendor" => &["공급업체", "공급사", "구매처", "업체", "vendor", "supplier", "仕入先", "供应商", "proveedor", "fournisseur", "fornecedor"],
        "vendor_code" => &["공급사품번", "업체품번", "vendorpartnumber", "supplierpartnumber", "仕入先品番"],
        "lead" => &["납기", "리드타임", "소요일", "leadtime", "leadtimedays", "納期", "交货期"],
        "unit" => &["단위", "unit", "uom", "単位", "单位", "unidad", "unité", "unidade"],
        "criticality" => &["중요도", "등급", "criticality", "priority", "重要度"],
        "serial" => &["일련번호", "제조번호", "시리얼", "serialnumber", "serial", "sn", "製造番号", "序列号"],
        "year" => &["제조년도", "제작년도", "설치년도", "구입년도", "year", "製造年", "年份", "año", "année", "ano"],
        "maker" => &["제작사", "메이커", "manufacturer", "make", "maker", "メーカー", "制造商", "fabricante", "fabricant"],
        "model" => &["모델명", "형식", "model", "modelnumber", "型式", "型号", "modelo", "modèle"],
        "parent" => &["상위설비", "소속설비", "parent", "parentasset", "親設備", "上级设备"],
        "at" => &["날짜", "일시", "일자", "시각", "시간", "측정일시", "측정일", "date", "time", "datetime", "timestamp", "日時", "日付", "日期", "时间", "fecha", "data"],
        "value" => &["값", "측정값", "수치", "reading", "value", "値", "測定値", "数值", "valor", "valeur"],
        _ => &[],
    }
}

fn bare(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

// ---------- reading a table ----------
struct Table {
    sheets: Vec<String>,
    sheet: String,
    heads: Vec<String>,
    /// Cells were divided by `;`, as where a comma stands before the decimals.
    comma: bool,
    /// The number of the line a person sees, and its cells.
    rows: Vec<(usize, Vec<String>)>,
}

fn sheet_cell(c: &Data) -> String {
    match c {
        Data::Empty => String::new(),
        Data::DateTime(_) | Data::DateTimeIso(_) => {
            use calamine::DataType;
            c.as_datetime().map(|d| if d.time() == NaiveTime::MIN { d.format("%Y-%m-%d").to_string() } else { d.format("%Y-%m-%d %H:%M:%S").to_string() }).unwrap_or_else(|| c.to_string())
        }
        other => other.to_string().trim().to_string(),
    }
}

/// The number of a line and its cells. Empty lines are left out before they are counted.
type Rows = Vec<(usize, Vec<String>)>;

fn filled(rows: impl Iterator<Item = (usize, Vec<String>)>) -> Rows {
    rows.filter(|(_, r)| r.iter().any(|c| !c.is_empty())).take(ROWS + 2).collect()
}

fn from_excel(bytes: Vec<u8>, sheet: &str) -> Out<(Vec<String>, String, Rows)> {
    let broken = || user("error.file_broken");
    let mut book: calamine::Xlsx<_> = calamine::open_workbook_from_rs(Cursor::new(bytes)).map_err(|_| broken())?;
    let sheets = book.sheet_names();
    let name = sheets.iter().find(|n| *n == sheet).or(sheets.first()).cloned().ok_or_else(broken)?;
    let range = book.worksheet_range(&name).map_err(|_| broken())?;
    let top = range.start().map_or(1, |(row, _)| row as usize + 1);
    let rows = filled(range.rows().enumerate().map(|(n, r)| (n + top, r.iter().map(sheet_cell).collect())));
    Ok((sheets, name, rows))
}

/// UTF-8, or CP949 as Korean Excel saves it.
fn decode(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(t) => t.trim_start_matches('\u{feff}').to_string(),
        Err(_) => encoding_rs::EUC_KR.decode(bytes).0.into_owned(),
    }
}

/// The rows, and whether `;` divides the cells. A sign inside quotes divides nothing.
fn from_text(text: &str) -> (Rows, bool) {
    let mut quoted = false;
    let (mut tabs, mut semicolons, mut commas, mut lines) = (0, 0, 0, 0);
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            '\t' if !quoted => tabs += 1,
            ';' if !quoted => semicolons += 1,
            ',' if !quoted => commas += 1,
            '\n' if !quoted => lines += 1,
            _ => {}
        }
        if lines > 5 {
            break;
        }
    }
    let by = if tabs > 0 { b'\t' } else if semicolons > 0 && semicolons * 2 >= commas { b';' } else { b',' };
    let mut read = csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(by).trim(csv::Trim::All).from_reader(text.as_bytes());
    let rows = read.records().filter_map(Result::ok).map(|r| (r.position().map_or(0, |p| p.line() as usize), r.iter().map(String::from).collect()));
    (filled(rows), by == b';')
}

fn table(x: &Cx, a: &Value) -> Out<Table> {
    let kind = s(a, "kind");
    columns(&kind)?;
    let plain = |text: &str| {
        let (rows, comma) = from_text(text);
        (vec![], String::new(), rows, comma)
    };
    let (sheets, sheet, mut rows, comma) = if let Some(file) = a["file"].as_i64() {
        let (name, bytes) = files::bytes(x, file)?;
        let name = name.to_lowercase();
        if bytes.len() > BYTES {
            return Err(user("error.import_big"));
        }
        if name.ends_with(".xls") {
            return Err(user("error.old_excel"));
        }
        if name.ends_with(".xlsx") {
            let (sheets, sheet, rows) = from_excel(bytes, &s(a, "sheet"))?;
            (sheets, sheet, rows, false)
        } else {
            plain(&decode(&bytes))
        }
    } else {
        let text = a["text"].as_str().unwrap_or_default();
        if text.len() > BYTES {
            return Err(user("error.import_big"));
        }
        plain(text)
    };
    if rows.is_empty() {
        return Err(user("error.import_empty"));
    }
    let bare_values = kind == "readings" && rows[0].1.iter().any(|c| date(c, Some(true)).is_ok()) && rows[0].1.iter().any(|c| amount(c, comma).is_some());
    let wide = rows.iter().map(|(_, r)| r.len()).max().unwrap_or(0);
    let mut heads = if bare_values { vec![] } else { rows.remove(0).1 };
    heads.resize(wide, String::new());
    if rows.len() > ROWS {
        return Err(user("error.import_long"));
    }
    Ok(Table { sheets, sheet, heads, comma, rows })
}

fn guess(x: &Cx, kind: &str, t: &Table) -> Out<Map<String, Value>> {
    let mut map = Map::new();
    let mut taken = HashSet::new();
    for exact in [true, false] {
        for column in columns(kind)? {
            if map.contains_key(*column) {
                continue;
            }
            let own: Vec<String> = LANGS.iter().map(|l| bare(&x.env.texts.t(l, &format!("import.col_{column}"), &[]))).chain([column.replace('_', "")]).chain(known(column).iter().map(|w| bare(w))).collect();
            let fits = |h: &str| !h.is_empty() && own.iter().any(|w| if exact { h == w } else { w.chars().count() > 1 && h.starts_with(w.as_str()) });
            if let Some(i) = (0..t.heads.len()).find(|i| !taken.contains(i) && fits(&bare(&t.heads[*i]))) {
                taken.insert(i);
                map.insert(column.to_string(), json!(i));
            }
        }
    }
    if kind == "readings" && map.len() < 2 {
        // One bad line among the first must not hide the column.
        let most = |i: usize, test: &dyn Fn(&str) -> bool| { let first = t.rows.len().min(5); t.rows.iter().take(5).filter(|(_, r)| r.get(i).is_some_and(|c| test(c))).count() * 2 > first };
        let column = |test: &dyn Fn(&str) -> bool| (0..t.heads.len()).find(|i| most(*i, test));
        if let Some(at) = column(&|c| !matches!(date(c, Some(true)), Err("bad.date"))) {
            map.insert("at".into(), json!(at));
            if let Some(value) = (0..t.heads.len()).find(|i| *i != at && most(*i, &|c| amount(c, t.comma).is_some())) {
                map.insert("value".into(), json!(value));
            }
        }
    }
    Ok(map)
}

pub fn read(x: &Cx, a: &Value) -> Rpc {
    let t = table(x, a)?;
    let map = guess(x, &s(a, "kind"), &t)?;
    let dates = match map.get("at").and_then(Value::as_u64) {
        Some(i) => if day_first(&t, i as usize).is_err() { "ask" } else { "ok" },
        None => "none",
    };
    Ok(json!({ "sheets": t.sheets, "sheet": t.sheet, "columns": t.heads, "rows": t.rows.len(), "sample": t.rows.iter().take(5).map(|(_, r)| r).collect::<Vec<_>>(), "map": map, "dates": dates }))
}

// ---------- numbers and dates ----------
/// 1,234.5 · 1.234,5 · ₩12,000 · -3. None when it is no number. `comma_first`: a lone comma stands before the decimals.
fn amount(text: &str, comma_first: bool) -> Option<Value> {
    let mut t: String = text.chars().filter(|c| !c.is_whitespace() && !"₩￦$€¥£원円元".contains(*c)).collect();
    if let Some(cents) = t.strip_prefix("R") {
        t = cents.into();
    }
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || ".,-+'".contains(c)) {
        return None;
    }
    let (dot, comma) = (t.rfind('.'), t.rfind(','));
    let plain = match (dot, comma) {
        (Some(d), Some(c)) if c > d => t.replace('.', "").replace(',', "."),
        (Some(_), Some(_)) => t.replace(',', ""),
        // 1,234 counts thousands, 12,5 is a decimal.
        (None, Some(c)) if t.matches(',').count() == 1 && (comma_first || t.len() - c != 4 || t.trim_start_matches(['-', '+']).starts_with("0,")) => t.replace(',', "."),
        (None, Some(_)) => t.replace(',', ""),
        (Some(_), None) if t.matches('.').count() > 1 => t.replace('.', ""),
        _ => t,
    };
    plain.replace('\'', "").parse::<f64>().ok().filter(|n| n.is_finite()).map(|n| json!(n))
}

/// The moment a cell says. `Err("ask")` when day and month could be either.
fn date(text: &str, day_first: Option<bool>) -> Result<i64, &'static str> {
    let low = text.to_lowercase();
    let after = ["오후", "pm", "p.m", "午後", "下午"].iter().any(|w| low.contains(w));
    let before = ["오전", "am", "a.m", "午前", "上午"].iter().any(|w| low.contains(w));
    let numbers: Vec<(u32, usize)> = low.split(|c: char| !c.is_ascii_digit()).filter(|n| !n.is_empty()).filter_map(|n| Some((n.parse().ok()?, n.len()))).collect();
    if numbers.len() < 3 || text.contains(|c: char| c.is_ascii_digit()) && low.starts_with('-') {
        return Err("bad.date");
    }
    let (a, b, c) = (numbers[0], numbers[1], numbers[2]);
    let (y, m, d) = if a.1 == 4 {
        (a.0, b.0, c.0)
    } else if c.1 == 4 {
        match (a.0, b.0) {
            (d, m) if d > 12 => (c.0, m, d),
            (m, d) if d > 12 => (c.0, m, d),
            (same, other) if same == other => (c.0, same, same),
            (first, second) => match day_first {
                Some(true) => (c.0, second, first),
                Some(false) => (c.0, first, second),
                None => return Err("ask"),
            },
        }
    } else {
        return Err("bad.date");
    };
    let part = |i: usize| numbers.get(i).map(|n| n.0);
    let time = match part(3) {
        None => NaiveTime::from_hms_opt(12, 0, 0),
        Some(h) => {
            let h = if after && h < 12 { h + 12 } else if before && h == 12 { 0 } else { h };
            NaiveTime::from_hms_opt(h, part(4).unwrap_or(0), part(5).unwrap_or(0))
        }
    };
    let day = NaiveDate::from_ymd_opt(y as i32, m, d).filter(|_| (1970..2200).contains(&y));
    Ok(moment(day.ok_or("bad.date")?.and_time(time.ok_or("bad.date")?)))
}

/// Which of day and month comes first in a column: told by any date that can only be read one way.
fn day_first(t: &Table, column: usize) -> Result<Option<bool>, ()> {
    let mut open = false;
    for (_, r) in &t.rows {
        let Some(cell) = r.get(column) else { continue };
        if date(cell, None) == Err("ask") {
            open = true;
            continue;
        }
        let n: Vec<u32> = cell.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect();
        if n.len() >= 3 && n[0] < 32 && n[2] > 999 && n[0] != n[1] {
            return Ok(Some(n[0] > 12));
        }
    }
    if open { Err(()) } else { Ok(None) }
}

// ---------- lines ----------
struct Line {
    row: usize,
    name: String,
    /// The cells as they stand in the file, by column, to show with a mistake.
    cells: HashMap<&'static str, String>,
    /// The record it is the same as.
    same: Option<i64>,
    values: Map<String, Value>,
}

fn bad(row: usize, why: &str, text: &str) -> Value {
    json!({ "row": row, "why": why, "text": text })
}

fn several(text: &str) -> Vec<String> {
    text.split('|').map(str::trim).filter(|t| !t.is_empty()).map(String::from).collect()
}

fn level(x: &Cx, text: &str) -> Option<&'static str> {
    let word = bare(text);
    ["critical", "important", "normal"].into_iter().find(|k| word == *k || LANGS.iter().any(|l| bare(&x.env.texts.t(l, &format!("criticality.{k}"), &[])) == word))
}

fn cell(a: &Value, r: &[String], key: &str) -> Option<String> {
    a["map"][key].as_u64().and_then(|i| r.get(i as usize)).cloned()
}

/// Readings that can go in, those that are there already as `same`, and what cannot be read.
fn reading_lines(x: &Cx, a: &Value, t: &Table) -> Out<(Vec<Line>, Vec<Value>, bool)> {
    if !a["map"]["at"].is_u64() || !a["map"]["value"].is_u64() {
        return Err(user("bad.date"));
    }
    let meter = a["meter"].as_i64().unwrap_or(0);
    if db::count(x.c, "SELECT count(*) FROM meters WHERE id = ?1", [meter])? == 0 {
        return Err(user("bad.meter"));
    }
    let told = day_first(t, a["map"]["at"].as_u64().unwrap_or(0) as usize);
    let first = a["day_first"].as_bool().or(told.ok().flatten());
    let mut there: HashSet<i64> = db::all(x.c, "SELECT at FROM readings WHERE meter_id = ?1", [meter], |r| r.get(0))?.into_iter().collect();
    let (mut lines, mut wrong) = (vec![], vec![]);
    for (row, r) in &t.rows {
        let (at, value) = (cell(a, r, "at").unwrap_or_default(), cell(a, r, "value").unwrap_or_default());
        let read = date(&at, first).map_err(|e| (if e == "ask" { "bad.date_order" } else { e }, at.clone())).and_then(|ms| if ms > x.now { Err(("bad.at", at.clone())) } else { Ok(ms) });
        let number = amount(&value, t.comma).filter(|v| units(v, READING).is_some()).ok_or(("bad.value", value.clone()));
        match read.and_then(|at| Ok((at, number?))) {
            Err((why, text)) => wrong.push(bad(*row, why, &text)),
            Ok((ms, value)) => {
                let same = (!there.insert(ms)).then_some(0);
                let name = local(ms).format("%Y-%m-%d %H:%M").to_string();
                lines.push(Line { row: *row, name, cells: HashMap::new(), same, values: Map::from_iter([("at".into(), json!(ms)), ("value".into(), value)]) });
            }
        }
    }
    Ok((lines, wrong, told.is_err() && a["day_first"].is_null()))
}

/// Lines to put in, those with a mistake, and the small letters of the names of the latter.
fn record_lines(x: &Cx, a: &Value, t: &Table, kind: &str) -> Out<(Vec<Line>, Vec<Value>, HashSet<String>)> {
    if !a["map"]["name"].is_u64() {
        return Err(user("bad.name"));
    }
    let table = if kind == "parts" { "parts" } else { "assets" };
    let records = db::all(x.c, &format!("SELECT id, name, code FROM {table} WHERE deleted IS NULL ORDER BY id"), [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?.to_lowercase(), r.get::<_, String>(2)?.to_lowercase())))?;
    let by_code: HashMap<&str, i64> = records.iter().rev().filter(|r| !r.2.is_empty()).map(|r| (r.2.as_str(), r.0)).collect();
    let mut by_name: HashMap<&str, Vec<(i64, &str)>> = HashMap::new();
    for (id, name, code) in &records {
        by_name.entry(name).or_default().push((*id, code));
    }
    // Two codes that differ are two things, also under one name.
    let same_as = |name: &str, code: &str| by_code.get(code).copied().or_else(|| by_name.get(name)?.iter().find(|r| code.is_empty() || r.1.is_empty()).map(|r| r.0));
    let (mut lines, mut wrong) = (vec![], vec![]);
    let (mut seen, mut over, mut failed) = (HashSet::new(), HashSet::new(), HashSet::new());
    'rows: for (row, r) in &t.rows {
        let name = cell(a, r, "name").unwrap_or_default();
        if name.is_empty() {
            wrong.push(bad(*row, "bad.name", &r.join(" ")));
            continue;
        }
        let code = cell(a, r, "code").unwrap_or_default().to_lowercase();
        let same = same_as(&name.to_lowercase(), &code);
        if !seen.insert((name.to_lowercase(), code.clone())) || !code.is_empty() && !seen.insert((String::new(), code)) || a["same"] == "over" && same.is_some_and(|id| !over.insert(id)) {
            wrong.push(bad(*row, "bad.twice", &name));
            continue;
        }
        let mut values = Map::from_iter([("name".to_string(), json!(name))]);
        let mut cells = HashMap::from([("name", name.clone())]);
        for key in columns(kind)?.iter().skip(1).filter(|k| a["map"][**k].is_u64()) {
            let text = cell(a, r, key).unwrap_or_default();
            cells.insert(key, text.clone());
            let read = match *key {
                "price" | "stock" | "low" | "high" | "lead" | "year" if text.is_empty() => if *key == "stock" { continue } else { Some(Value::Null) },
                "lead" | "year" => amount(&text, t.comma).and_then(|n| n.as_f64()).filter(|n| n.fract() == 0.0).map(|n| json!(n as i64)),
                "price" | "stock" | "low" | "high" => amount(&text, t.comma),
                "criticality" if text.is_empty() => continue,
                "criticality" => level(x, &text).map(|l| json!(l)),
                "types" | "assets" => Some(json!(several(&text))),
                "code" if text.is_empty() => continue,
                _ => Some(json!(text)),
            };
            let Some(value) = read else {
                wrong.push(bad(*row, &format!("bad.{key}"), &text));
                failed.insert(name.to_lowercase());
                continue 'rows;
            };
            values.insert(key.to_string(), value);
        }
        lines.push(Line { row: *row, name, cells, same, values });
    }
    Ok((lines, wrong, failed))
}

// ---------- putting in ----------
/// The names a line may use, by their small letters. What a line makes is added only when the line itself went in.
struct Known {
    lists: HashMap<&'static str, HashMap<String, i64>>,
    fresh: Vec<(&'static str, String, i64)>,
}

impl Known {
    fn of(x: &Cx, is_part: bool) -> Out<Self> {
        let list = |name: &str| -> Out<HashMap<String, i64>> { Ok(names::all(x, name)?.into_iter().map(|(id, name)| (name.to_lowercase(), id)).collect()) };
        let rows = db::all(x.c, "SELECT id, name, code FROM assets WHERE deleted IS NULL ORDER BY id DESC", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
        let mut assets: HashMap<String, i64> = rows.iter().map(|(id, name, _)| (name.to_lowercase(), *id)).collect();
        assets.extend(rows.into_iter().map(|(id, _, code)| (code.to_lowercase(), id)));
        let types = list(if is_part { "part_types" } else { "asset_types" })?;
        Ok(Known { lists: HashMap::from([("locations", list("locations")?), ("vendors", list("vendors")?), ("types", types), ("assets", assets)]), fresh: vec![] })
    }

    fn get(&self, list: &str, name: &str) -> Option<i64> {
        let name = name.to_lowercase();
        self.lists[list].get(&name).copied().or_else(|| self.fresh.iter().find(|f| f.0 == list && f.1.to_lowercase() == name).map(|f| f.2))
    }

    fn get_or_make(&mut self, x: &Cx, list: &'static str, name: &str, is_part: bool) -> Out<i64> {
        if let Some(id) = self.get(list, name) {
            return Ok(id);
        }
        let made = match list {
            "assets" => id(&app::write(x, "asset.save", &json!({ "name": name }))?, "id")?,
            "types" => names::find_or_make(x, if is_part { "part_types" } else { "asset_types" }, name)?,
            _ => names::find_or_make(x, list, name)?,
        };
        self.fresh.push((list, name.to_string(), made));
        Ok(made)
    }
}

/// Where a part lies when nobody says.
pub fn storeroom(x: &Cx) -> Out<Option<i64>> {
    Ok(db::one(x.c, "SELECT id FROM names WHERE list = 'locations' ORDER BY seq, id LIMIT 1", [], |r| r.get(0))?)
}

fn save(x: &Cx, line: &Line, known: &mut Known, is_part: bool, storeroom: Option<i64>) -> Out<i64> {
    let mut v = line.values.clone();
    for (key, list) in [("location", "locations"), ("vendor", "vendors"), ("parent", "assets")] {
        if let Some(name) = line.values.get(key).and_then(Value::as_str) {
            v.insert(key.into(), if name.is_empty() { Value::Null } else { json!(known.get_or_make(x, list, name, is_part)?) });
        }
    }
    for list in ["types", "assets"] {
        if let Some(names) = line.values.get(list).and_then(Value::as_array) {
            let found = names.iter().filter_map(Value::as_str).map(|n| known.get_or_make(x, list, n, is_part)).collect::<Out<Vec<_>>>()?;
            v.insert(list.into(), json!(found));
        }
    }
    if is_part {
        if v.get("location").is_none_or(Value::is_null) {
            v.remove("location");
            if line.same.is_none() {
                v.insert("location".into(), json!(storeroom));
            }
        }
        v.insert("force_same".into(), json!(true));
        v.insert("why".into(), json!("import"));
    }
    if let Some(id) = line.same {
        v.insert("id".into(), json!(id));
        v.insert("force".into(), json!(true));
    }
    id(&app::write(x, if is_part { "part.save" } else { "asset.save" }, &Value::Object(v))?, "id")
}

#[derive(Default)]
struct Done {
    /// Lines that went in or were left out, with how: new, over or skip.
    lines: Vec<(Line, &'static str)>,
    bad: Vec<Value>,
    makes: HashMap<&'static str, BTreeSet<String>>,
    rules: Value,
    alert: Value,
    ask: bool,
}

impl Done {
    fn count(&self, how: &str) -> usize {
        self.lines.iter().filter(|l| l.1 == how).count()
    }
}

/// Puts every line in that can go in. A line with a mistake leaves nothing behind and does not hold up the others.
fn put_in(x: &Cx, a: &Value) -> Out<Done> {
    let kind = s(a, "kind");
    let t = table(x, a)?;
    let mut done = Done::default();
    if kind == "readings" {
        let (lines, wrong, ask) = reading_lines(x, a, &t)?;
        (done.bad, done.ask) = (wrong, ask);
        let rows: Vec<&Map<String, Value>> = lines.iter().filter(|l| l.same.is_none()).map(|l| &l.values).collect();
        if !rows.is_empty() {
            let out = app::write(x, "reading.add", &json!({ "meter": a["meter"], "rows": rows }))?;
            (done.rules, done.alert) = (out["made"].clone(), out["alert"].clone());
        }
        done.lines = lines.into_iter().map(|l| { let how = if l.same.is_none() { "new" } else { "skip" }; (l, how) }).collect();
        return Ok(done);
    }
    let is_part = kind == "parts";
    let (lines, wrong, mut failed) = record_lines(x, a, &t, &kind)?;
    done.bad = wrong;
    let (mut left, skipped): (Vec<Line>, Vec<Line>) = lines.into_iter().partition(|l| l.same.is_none() || a["same"] == "over");
    done.lines = skipped.into_iter().map(|l| (l, "skip")).collect();
    let (mut known, storeroom) = (Known::of(x, is_part)?, storeroom(x)?);
    let above = |l: &Line| l.values.get("parent").and_then(Value::as_str).unwrap_or_default().to_lowercase();
    let called = |l: &Line| [l.name.to_lowercase(), l.cells.get("code").cloned().unwrap_or_default().to_lowercase()];
    // A machine goes in after the one above it. What is left when nothing moves any more stands above itself.
    while !left.is_empty() {
        let waiting: HashSet<String> = left.iter().flat_map(called).filter(|n| !n.is_empty()).collect();
        let (now, later): (Vec<Line>, Vec<Line>) = std::mem::take(&mut left).into_iter().partition(|l| !waiting.contains(&above(l)));
        if now.is_empty() {
            done.bad.extend(later.iter().map(|l| bad(l.row, "bad.parent", &l.name)));
            break;
        }
        left = later;
        for line in now {
            let up = above(&line);
            let saved = if !up.is_empty() && failed.contains(&up) && known.get("assets", &up).is_none() {
                Err(user("bad.parent"))
            } else {
                x.c.execute_batch("SAVEPOINT line")?;
                let saved = save(x, &line, &mut known, is_part, storeroom);
                x.c.execute_batch(if saved.is_ok() { "RELEASE line" } else { "ROLLBACK TO line; RELEASE line" })?;
                saved
            };
            match saved {
                Ok(id) => {
                    for (list, name, made) in std::mem::take(&mut known.fresh) {
                        known.lists.entry(list).or_default().insert(name.to_lowercase(), made);
                        done.makes.entry(list).or_default().insert(name);
                    }
                    if !is_part {
                        let own = known.lists.entry("assets").or_default();
                        called(&line).into_iter().filter(|n| !n.is_empty()).for_each(|n| { own.insert(n, id); });
                    }
                    let how = if line.same.is_some() { "over" } else { "new" };
                    done.lines.push((line, how));
                }
                Err(e) if e.1.starts_with("bad.") || e.1 == "error.too_deep" => {
                    known.fresh.clear();
                    failed.extend(called(&line));
                    let text = e.1.strip_prefix("bad.").and_then(|k| line.cells.get(k)).unwrap_or(&line.name);
                    done.bad.push(bad(line.row, &e.1, text));
                }
                Err(e) => return Err(e),
            }
        }
    }
    done.bad.sort_by_key(|b| b["row"].as_u64());
    done.lines.sort_by_key(|l| l.0.row);
    Ok(done)
}

/// What `run` would do: it is done and taken back, so that both always say the same.
pub fn plan(x: &Cx, a: &Value) -> Rpc {
    x.c.execute_batch("SAVEPOINT plan")?;
    let done = put_in(x, a);
    x.c.execute_batch("ROLLBACK TO plan; RELEASE plan")?;
    let done = done?;
    let same = done.lines.iter().filter(|l| l.0.same.is_some()).count();
    let made = |k: &str| done.makes.get(k).cloned().unwrap_or_default();
    let read = |l: &Line| l.values.iter().filter(|(k, v)| v.is_number() && *k != "at").map(|(k, v)| (k.clone(), v.clone())).collect::<Map<String, Value>>();
    Ok(json!({ "new": done.count("new"), "same": same, "bad": done.bad, "dates": if done.ask { "ask" } else { "ok" },
        "rows": done.lines.iter().take(100).map(|(l, how)| json!({ "row": l.row, "name": l.name, "how": how, "read": read(l) })).collect::<Vec<_>>(),
        "makes": { "locations": made("locations"), "types": made("types"), "assets": made("assets"), "vendors": made("vendors") } }))
}

pub fn run(x: &Cx, a: &Value) -> Rpc {
    let done = put_in(x, a)?;
    let made: usize = done.makes.values().map(BTreeSet::len).sum();
    let rules = if done.rules.is_null() { json!([]) } else { done.rules.clone() };
    Ok(json!({ "added": done.count("new"), "changed": done.count("over"), "skipped": done.count("skip"), "made": made, "rules": rules, "alert": done.alert, "bad": done.bad }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_numbers_as_people_write_them() {
        for (text, n) in [("1,234.5", 1234.5), ("1.234,5", 1234.5), ("₩12,000", 12000.0), ("12,5", 12.5), ("-3", -3.0), ("1.234.567", 1_234_567.0)] {
            assert_eq!(amount(text, false), Some(json!(n)), "{text}");
        }
        assert_eq!((amount("0,125", false), amount("61,123", false), amount("61,123", true)), (Some(json!(0.125)), Some(json!(61_123.0)), Some(json!(61.123))));
        assert_eq!((amount("많음", false), amount("", false), amount("3개", false)), (None, None, None));
    }

    #[test]
    fn reads_dates_with_three_numbers_only() {
        let at = |t: &str, first| date(t, first).map(|ms| local(ms).format("%Y-%m-%d %H:%M").to_string());
        assert_eq!(at("2026-12-30 14:05", None).unwrap(), "2026-12-30 14:05");
        assert_eq!(at("2026/12/30", None).unwrap(), "2026-12-30 12:00");
        assert_eq!(at("12/30/2026", None).unwrap(), "2026-12-30 12:00");
        assert_eq!(at("2026. 3. 4. 오후 2:05", None).unwrap(), "2026-03-04 14:05");
        assert_eq!(at("03/04/2026", None), Err("ask"));
        assert_eq!(at("03/04/2026", Some(true)).unwrap(), "2026-04-03 12:00");
        assert_eq!(at("03/04/2026", Some(false)).unwrap(), "2026-03-04 12:00");
        assert_eq!((at("12/30", None), at("2026-02-30", None), at("12-30 14", None)), (Err("bad.date"), Err("bad.date"), Err("bad.date")));
    }

    #[test]
    fn reads_korean_excel_text() {
        let (bytes, ..) = encoding_rs::EUC_KR.encode("품명,재고\n벨트,3");
        assert_eq!(from_text(&decode(&bytes)).0[1], (2, vec!["벨트".to_string(), "3".into()]));
        assert_eq!(from_text(&decode("\u{feff}a\tb".as_bytes())).0[0].1, ["a", "b"]);
        assert_eq!(from_text("name,code,about,stock\nTabby,T-1,\"a\tb\",4").0[1].1, ["Tabby", "T-1", "a\tb", "4"]);
        assert!(from_text("a;b\n1,5;2").1);
    }

    #[test]
    fn a_day_alone_in_excel_is_noon_as_in_a_text() {
        let cell = |n: f64| sheet_cell(&Data::DateTime(calamine::ExcelDateTime::new(n, calamine::ExcelDateTimeType::DateTime, false)));
        assert_eq!((cell(46_376.0).as_str(), cell(46_376.25).as_str()), ("2026-12-20", "2026-12-20 06:00:00"));
        assert_eq!(date(&cell(46_376.0), None), date("2026-12-20", None));
    }
}
