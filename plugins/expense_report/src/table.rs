//! Statements and tables: files of many makers read into texts, their columns found, and each text read into a value.
use crate::dates;
use crate::rpc::{Out, user};
use crate::words::fold;
use calamine::{Data, Dimensions, ExcelDateTime, Reader, SheetVisible, Sheets, Xls, XlsError, XlsxError};
use encoding_rs::{EUC_KR, Encoding, GB18030, SHIFT_JIS, WINDOWS_1252};
use std::collections::BTreeMap;
use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// One more than may be taken in, so the caller can tell that there were too many.
const ROWS: usize = 501;
const RAW_ROWS: usize = 3000;
const COLS: usize = 80;
const SHEETS: usize = 30;
const CELL: usize = 2000;
const BYTES: usize = 25 << 20;

type Grid = Vec<Vec<String>>;

/// A sheet as texts, without the lines above the heads and without the lines of sums.
#[derive(Debug)]
pub struct Sheet {
    pub sheets: Vec<String>,
    pub sheet: String,
    pub titles: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// xlsx, xls, an HTML table named xls, or CSV in UTF-8 or CP949 with commas, tabs or semicolons.
/// Fails with `error.file_type`, `error.file_locked`, `error.file_empty`, `error.file_big`.
pub fn read(_name: &str, bytes: &[u8], sheet: Option<&str>) -> Out<Sheet> {
    if bytes.len() > BYTES {
        return Err(user("error.file_big"));
    }
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Err(user("error.file_empty"));
    }
    // Banks name files `.xls` whatever is in them, so only the content decides. A broken workbook may make its reader panic.
    if bytes.starts_with(b"PK") || bytes.starts_with(b"\xD0\xCF\x11\xE0") {
        return catch_unwind(AssertUnwindSafe(|| workbook(bytes, sheet))).unwrap_or_else(|_| Err(user("error.file_type")));
    }
    let texts = decoded(bytes);
    if texts.is_empty() {
        return Err(user("error.file_type"));
    }
    let grids = texts.iter().flat_map(|t| if marked_up(t) { html(t) } else { [',', '\t', ';'].iter().map(|d| split(t, *d)).collect() });
    best(grids)
}

/// Pasted text: tabs, else commas.
pub fn paste(text: &str) -> Out<Sheet> {
    let text: String = text.chars().take(4_000_000).collect();
    if text.contains('\t') { best([split(&text, '\t')]) } else { best([split(&text, ','), split(&text, ';')]) }
}

/// The grid with the most heads that are known, and of equal ones the one with the most cells in lines of one length.
fn best(grids: impl IntoIterator<Item = Grid>) -> Out<Sheet> {
    let mut top: Option<((usize, usize), Table)> = None;
    for grid in grids {
        let mut lengths: BTreeMap<usize, usize> = BTreeMap::new();
        for row in grid.iter().filter(|r| r.len() > 1) {
            *lengths.entry(row.len()).or_default() += 1;
        }
        let even = lengths.iter().map(|(cells, lines)| (cells - 1) * lines).max().unwrap_or(0);
        let Some(table) = table(grid) else { continue };
        let score = (known(&table.0), even);
        if top.as_ref().is_none_or(|t| score > t.0) {
            top = Some((score, table));
        }
    }
    let (titles, rows) = top.ok_or(user("error.file_empty"))?.1;
    Ok(Sheet { sheets: vec![], sheet: String::new(), titles, rows })
}

// ---- files into cells

type Book<'a> = Sheets<Cursor<&'a [u8]>>;

fn workbook(bytes: &[u8], wanted: Option<&str>) -> Out<Sheet> {
    let locked = || user("error.file_locked");
    let mut book: Book<'_> = if bytes.starts_with(b"PK") {
        calamine::open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(|e| if matches!(e, calamine::Error::Xlsx(XlsxError::Password)) { locked() } else { user("error.file_type") })?
    } else {
        let package: Vec<u8> = "EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes).collect();
        if bytes.windows(package.len()).any(|w| w == package) {
            return Err(locked());
        }
        Sheets::Xls(Xls::new(Cursor::new(bytes)).map_err(|e| if matches!(e, XlsError::Password) { locked() } else { user("error.file_type") })?)
    };
    let names: Vec<String> = book.sheets_metadata().iter().filter(|s| s.visible == SheetVisible::Visible).map(|s| s.name.clone()).take(SHEETS).collect();
    let wanted = wanted.filter(|w| names.iter().any(|n| n == w));
    let mut found: Option<(usize, String, Table)> = None;
    for name in names.iter().filter(|n| wanted.is_none_or(|w| w == *n)) {
        let Some(table) = cells(&mut book, name).and_then(table) else { continue };
        let heads = known(&table.0);
        if found.as_ref().is_none_or(|f| heads > f.0) {
            found = Some((heads, name.clone(), table));
        }
    }
    let (_, sheet, (titles, rows)) = found.ok_or(user("error.file_empty"))?;
    Ok(Sheet { sheets: names, sheet, titles, rows })
}

fn cells(book: &mut Book<'_>, name: &str) -> Option<Grid> {
    let mut lines: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut put = |r: usize, c: usize, text: String| {
        if text.is_empty() || c >= COLS {
            return true;
        }
        if !lines.contains_key(&r) && lines.len() == RAW_ROWS {
            return false;
        }
        let row = lines.entry(r).or_default();
        if row.len() <= c {
            row.resize(c + 1, String::new());
        }
        row[c] = text;
        true
    };
    if let Sheets::Xlsx(x) = book {
        let mut reader = x.worksheet_cells_reader(name).ok()?;
        while let Some(cell) = reader.next_cell().ok()? {
            let (r, c) = cell.get_position();
            if !put(r as usize, c as usize, cell_text(&cell.get_value().clone().into())) {
                break;
            }
        }
    } else {
        let range = book.worksheet_range(name).ok()?;
        let (top, left) = range.start()?;
        for (r, c, d) in range.used_cells() {
            if !put(top as usize + r, left as usize + c, cell_text(d)) {
                break;
            }
        }
    }
    let merged: Vec<Dimensions> = match book {
        Sheets::Xls(b) => b.merge_cells_by_sheet_name(name).unwrap_or_default(),
        Sheets::Xlsx(b) => b.merge_cells_by_sheet_name(name).unwrap_or_default(),
        _ => vec![],
    };
    // A day written once for several lines belongs to each of them.
    for d in merged.iter().filter(|d| d.end.0 > d.start.0) {
        let (top, left) = (d.start.0 as usize, d.start.1 as usize);
        let Some(text) = lines.get(&top).and_then(|r| r.get(left)).filter(|t| !t.is_empty()).cloned() else { continue };
        for (_, row) in lines.range_mut(top + 1..=d.end.0 as usize) {
            if row.len() <= left {
                row.resize(left + 1, String::new());
            }
            row[left] = text.clone();
        }
    }
    Some(lines.into_values().collect())
}

fn cell_text(d: &Data) -> String {
    match d {
        Data::Empty | Data::Error(_) => String::new(),
        Data::Float(f) => number(*f),
        Data::DateTime(t) => dated(t),
        Data::DateTimeIso(s) => s.replace('T', " "),
        other => neat(&other.to_string().replace("_x000D_", "")),
    }
}

fn number(f: f64) -> String {
    let text = ((f * 1e6).round() / 1e6).to_string();
    // Three decimals would be read as thousands: `909.091`.
    if text.split_once('.').is_some_and(|(_, part)| part.len() == 3) { text + "0" } else { text }
}

fn dated(t: &ExcelDateTime) -> String {
    let v = t.as_f64();
    if !(0.0..2_958_466.0).contains(&v) {
        return String::new();
    }
    let (y, m, d, ..) = t.to_ymd_hms_milli();
    // 13:05 may be stored as a hair less than that.
    let minutes = (v.fract() * 1440.0 + 0.001) as u32 % 1440;
    let (h, min) = (minutes / 60, minutes % 60);
    if t.is_duration() || v < 1.0 {
        return format!("{h:02}:{min:02}");
    }
    if v.fract() < 1e-6 { format!("{y:04}-{m:02}-{d:02}") } else { format!("{y:04}-{m:02}-{d:02} {h:02}:{min:02}") }
}

/// One line, and without what keeps Excel from turning a text into a number: `="0123"`.
fn neat(text: &str) -> String {
    let text: String = text.chars().take(CELL).map(|c| if c.is_whitespace() || c.is_control() { ' ' } else { c }).collect();
    let text = text.trim_matches([' ', '\u{FEFF}', '\u{200B}']);
    let inner = text.strip_prefix("=\"").and_then(|t| t.strip_suffix('"')).unwrap_or(text);
    inner.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The text in every way its letters could be meant, the likeliest first. Empty when it is no text.
fn decoded(bytes: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    if let Some((enc, bom)) = Encoding::for_bom(bytes) {
        out.push(enc.decode_without_bom_handling(&bytes[bom..]).0.into_owned());
    } else if let Ok(s) = std::str::from_utf8(bytes) {
        out.push(s.to_string());
    } else {
        out.extend([EUC_KR, SHIFT_JIS, GB18030, WINDOWS_1252].iter().filter_map(|e| e.decode_without_bom_handling_and_without_replacement(bytes)).map(|t| t.into_owned()));
        if out.is_empty() {
            out.push(EUC_KR.decode_without_bom_handling(bytes).0.into_owned());
        }
    }
    out.retain(|t| !t.starts_with("%PDF") && !t.contains(|c: char| c.is_control() && !matches!(c, '\t' | '\r' | '\n' | '\u{c}' | '\u{80}'..='\u{9f}')));
    out
}

fn split(text: &str, by: char) -> Grid {
    let mut rows: Grid = vec![];
    let mut row: Vec<String> = vec![];
    let mut cell = String::new();
    let mut quoted = false;
    let mut it = text.chars().peekable();
    let close = |row: &mut Vec<String>, cell: &mut String| {
        row.push(neat(cell));
        cell.clear();
    };
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                it.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if cell.trim().is_empty() => {
                cell.clear();
                quoted = true;
            }
            _ if quoted => cell.push(c),
            _ if c == by => close(&mut row, &mut cell),
            '\r' | '\n' => {
                if c == '\r' && it.peek() == Some(&'\n') {
                    it.next();
                }
                close(&mut row, &mut cell);
                rows.push(std::mem::take(&mut row));
                if rows.len() == RAW_ROWS {
                    return rows;
                }
            }
            _ => cell.push(c),
        }
    }
    close(&mut row, &mut cell);
    rows.push(row);
    rows
}

fn marked_up(text: &str) -> bool {
    text.trim_start().starts_with('<') && text.to_ascii_lowercase().contains("<table")
}

#[derive(Default)]
struct Td {
    text: String,
    down: usize,
    across: usize,
}

/// Every table of a page, the inner ones before those around them.
fn html(page: &str) -> Vec<Grid> {
    let mut done = vec![];
    let mut open: Vec<Vec<Vec<Td>>> = vec![];
    let mut inside = false;
    let mut rest = page;
    while let Some(at) = rest.find('<') {
        if inside && let Some(td) = open.last_mut().and_then(|t| t.last_mut()?.last_mut()) {
            td.text.push_str(&rest[..at]);
        }
        rest = &rest[at..];
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map_or("", |e| &rest[e + 3..]);
            continue;
        }
        let Some(end) = rest.find('>') else { break };
        let tag = rest[1..end].to_ascii_lowercase();
        rest = &rest[end + 1..];
        match tag.split(|c: char| c.is_whitespace() || c == '/').find(|w| !w.is_empty()).map(|w| (tag.starts_with('/'), w)) {
            Some((false, "style" | "script")) => rest = rest.find("</").map_or("", |e| &rest[e..]),
            Some((false, "table")) => {
                open.push(vec![]);
                inside = false;
            }
            Some((true, "table")) => {
                done.extend(open.pop().map(lay_out));
                inside = false;
            }
            Some((false, "tr")) => {
                if let Some(t) = open.last_mut() {
                    t.push(vec![]);
                }
                inside = false;
            }
            Some((false, "td" | "th")) => {
                if let Some(t) = open.last_mut() {
                    if t.is_empty() {
                        t.push(vec![]);
                    }
                    let td = Td { text: String::new(), down: span(&tag, "rowspan"), across: span(&tag, "colspan") };
                    if let Some(row) = t.last_mut() {
                        row.push(td);
                    }
                    inside = true;
                }
            }
            Some((true, "td" | "th" | "tr")) => inside = false,
            Some((false, "br" | "p" | "div")) => {
                if inside && let Some(td) = open.last_mut().and_then(|t| t.last_mut()?.last_mut()) {
                    td.text.push(' ');
                }
            }
            _ => {}
        }
    }
    done.extend(open.into_iter().rev().map(lay_out));
    done
}

fn span(tag: &str, name: &str) -> usize {
    let value = tag.split_once(name).map_or("", |(_, v)| v.trim_start_matches([' ', '=', '"', '\'']));
    value.split(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse().ok()).unwrap_or(1).clamp(1, COLS)
}

/// A cell over several lines is written in each of them, one over several columns only in the first.
fn lay_out(rows: Vec<Vec<Td>>) -> Grid {
    let mut out: Grid = vec![];
    let mut hanging: BTreeMap<usize, (usize, String)> = BTreeMap::new();
    for row in rows.into_iter().take(RAW_ROWS) {
        let mut line: Vec<String> = vec![];
        let mut tds = row.into_iter();
        loop {
            let at = line.len();
            if at >= COLS {
                break;
            }
            if let Some((left, text)) = hanging.get_mut(&at) {
                line.push(text.clone());
                *left -= 1;
                if *left == 0 {
                    hanging.remove(&at);
                }
                continue;
            }
            let Some(td) = tds.next() else {
                if hanging.keys().any(|k| *k > at) {
                    line.push(String::new());
                    continue;
                }
                break;
            };
            let text = neat(&plain(&td.text));
            for i in 0..td.across {
                let text = if i == 0 { text.clone() } else { String::new() };
                if td.down > 1 {
                    hanging.insert(at + i, (td.down - 1, text.clone()));
                }
                line.push(text);
            }
        }
        out.push(line);
    }
    out
}

/// Without the `&…;` of HTML.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.char_indices().take(10).find(|(_, c)| *c == ';').map(|(i, _)| i);
        let found = end.and_then(|e| {
            let name = &rest[1..e];
            let code = |n: &str, radix| u32::from_str_radix(n, radix).ok().and_then(char::from_u32);
            match name {
                "nbsp" => Some(' '),
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => name.strip_prefix("#x").or(name.strip_prefix("#X")).map_or_else(|| name.strip_prefix('#').and_then(|n| code(n, 10)), |n| code(n, 16)),
            }
        });
        match (found, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

// ---- cells into a table

type Table = (Vec<String>, Vec<Vec<String>>);

fn table(mut grid: Grid) -> Option<Table> {
    grid.retain(|r| r.iter().any(|c| !c.is_empty()));
    let width = grid.iter().map(|r| r.iter().rposition(|c| !c.is_empty()).map_or(0, |i| i + 1)).max()?.min(COLS);
    grid.iter_mut().for_each(|r| r.resize(width, String::new()));
    let filled = |r: &[String]| r.iter().filter(|c| !c.is_empty()).count();
    let is_data = |r: &[String]| r.iter().any(|c| looks_like_date(c) || looks_like_money(c));

    let scores: Vec<usize> = grid.iter().take(60).map(|r| known(r)).collect();
    let most = scores.iter().copied().max().unwrap_or(0);
    let widest = grid.iter().map(|r| filled(r)).max().unwrap_or(0);
    let (top, has_heads) = if most >= 2 {
        (scores.iter().position(|s| *s == most)?, true)
    } else {
        // Nothing is known of the heads: the first full line that has no values, or no heads at all.
        let first = grid.iter().position(|r| filled(r) >= 2 && filled(r) * 5 >= widest * 3)?;
        (first, !is_data(&grid[first]))
    };
    let mut titles = vec![String::new(); width];
    let mut rows = grid;
    rows.drain(..top);
    if has_heads {
        titles = rows.remove(0);
        // Heads in two lines: `Amount` over `Domestic` and `Abroad`.
        let has_more = rows.len() > 1 && filled(&rows[0]) > 0 && !rows[0].iter().any(|c| c.contains(|c: char| c.is_ascii_digit())) && is_data(&rows[1]);
        if has_more {
            for (t, under) in titles.iter_mut().zip(rows.remove(0)) {
                if *t != under {
                    *t = format!("{t} {under}").trim().to_string();
                }
            }
        }
    }
    let of = columns(&titles, &rows);
    let day = of.iter().position(|c| c == "date");
    rows.retain(|r| *r != titles && !is_sum(r, day) && (width < 3 || filled(r) > 1));
    rows.truncate(ROWS);
    let used: Vec<bool> = (0..width).map(|c| !titles[c].is_empty() || rows.iter().any(|r| !r[c].is_empty())).collect();
    let keep = |r: Vec<String>| r.into_iter().zip(&used).filter(|(_, u)| **u).map(|(t, _)| t).collect::<Vec<_>>();
    let titles = keep(titles);
    (titles.len() > 1 && !rows.is_empty()).then(|| (titles, rows.into_iter().map(keep).collect()))
}

const SUMS: [&str; 26] = [
    "합계", "총합계", "총계", "소계", "누계", "계", "총액", "이용금액합계", "total", "totals", "subtotal", "grandtotal", "sum", "合計", "総合計", "小計", "総計", "合计", "总计", "小计", "总额", "totalgeneral", "suma", "soustotal", "somme", "totalgeral",
];

/// A line that adds up others. A shop may have such a name, so a line with a day is never one.
fn is_sum(row: &[String], day: Option<usize>) -> bool {
    let dated = match day {
        Some(c) => looks_like_date(&row[c]),
        None => row.iter().any(|c| looks_like_date(c)),
    };
    let says = |c: &String| {
        let text = compact(c);
        let name = text.trim_end_matches(|c: char| c.is_ascii_digit() || "건원件円笔元".contains(c));
        SUMS.contains(&name) || SUMS.contains(&text.as_str()) || (text.starts_with('총') && text.ends_with('건')) || (text.starts_with('共') && text.ends_with('笔'))
    };
    !dated && row.iter().any(says)
}

fn looks_like_date(text: &str) -> bool {
    text.contains(|c: char| c.is_ascii_digit()) && !text.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') && date(text, "en", "2026-12-31").is_some()
        || (text.len() == 8 && text.starts_with("20") && date(text, "en", "2026-12-31").is_some())
        || (text.split('.').count() == 3 && date(text, "ko", "2026-12-31").is_some())
}

fn looks_like_money(text: &str) -> bool {
    money(text, 2).is_some()
}

// ---- heads into names

/// `sure` words are taken before `good` ones, and those before `faint` ones, which other columns may be meant by too.
struct Field {
    name: &'static str,
    sure: &'static str,
    good: &'static str,
    faint: &'static str,
}

const fn field(name: &'static str, sure: &'static str, good: &'static str, faint: &'static str) -> Field {
    Field { name, sure, good, faint }
}

/// Without accents and in lower case, as `fold` leaves them. In the order of the choice between equals.
const FIELDS: [Field; 21] = [
    field(
        "date",
        "이용일자|이용일시|이용일|거래일자|거래일시|거래일|승인일자|승인일시|승인일|사용일자|사용일시|사용일|지출일자|지출일|날짜|transaction date|trans date|purchase date|expense date|date of purchase|利用日|ご利用日|利用年月日|ご利用年月日|取引日|支出日|交易日期|消费日期|fecha de compra|fecha de operacion|fecha operacion|fecha de la operacion|fecha de la transaccion|fecha de transaccion|date d achat|date d operation|date operation|date de l operation|date de transaction|date de la transaction|data da compra|data da transacao|data da operacao|dt compra",
        "일자|매출일자|매출일|구매일자|구매일|date|day|authorization date|日付|年月日|承認日|使用日|購入日|日期|fecha|data|dia|date de l achat",
        "결제일자|결제일|접수일자|접수일|매입일자|posting date|posted date|post date|booking date|value date|計上日|交易时间|消费时间|记账日期|入账日期|fecha valor|fecha de cargo|date comptable|date de valeur|data de lancamento|data do lancamento",
    ),
    field(
        "time",
        "이용시간|이용시각|거래시간|거래시각|승인시간|승인시각|사용시간|사용시각|시각|transaction time|time of purchase|利用時刻|利用時間|取引時刻|時刻|hora de operacion|hora de la operacion|hora de compra|heure de transaction|heure de l operation|heure d achat|hora da compra|hora da transacao",
        "시간|time|時間|时刻|hora|heure|horario",
        "交易时间|消费时间|时间",
    ),
    field(
        "approval_no",
        "승인번호|허가번호|approval number|approval no|approval code|authorization code|authorisation code|authorization number|auth code|auth no|承認番号|授权码|授权号|批准号|codigo de autorizacion|numero de autorizacion|n de autorizacion|code d autorisation|code autorisation|numero d autorisation|n autorisation|codigo de autorizacao|numero de autorizacao",
        "승인no|approval|autorizacion|autorisation|autorizacao",
        "",
    ),
    field(
        "biz_no",
        "사업자등록번호|사업자번호|가맹점사업자번호|가맹점사업자등록번호|business number|business registration number|business registration no|tax id|vat number|vat no|vat id|登録番号|事業者番号|事業者登録番号|インボイス番号|税号|纳税人识别号|统一社会信用代码|nif|cif|rfc|id fiscal|numero fiscal|identificacion fiscal|siret|siren|numero de tva|n tva|n de tva|cnpj|cpf cnpj|cnpj cpf",
        "",
        "ein",
    ),
    field(
        "last4",
        "카드번호|이용카드번호|승인카드번호|이용카드|카드끝네자리|카드번호끝네자리|카드번호끝4자리|카드번호뒤4자리|카드뒤4자리|card number|card no|card ending|card ending in|last4|last 4|last 4 digits|last four digits|card last 4|カード番号|ご利用カード|利用カード|下4桁|カード番号下4桁|卡号|卡号末四位|卡号后四位|末四位|尾号|numero de tarjeta|n de tarjeta|n tarjeta|numero de carte|numero de la carte|n de carte|n carte|numero do cartao|n do cartao|final do cartao|final cartao",
        "카드|card|カード|银行卡|tarjeta|carte|cartao",
        "",
    ),
    field(
        "issuer",
        "카드사|카드사명|카드회사|발급사|card issuer|issuer|card company|issuing bank|カード会社|カード会社名|発行会社|发卡行|发卡银行|emisor|entidad emisora|emetteur|banque emettrice|emissor|banco emissor",
        "은행|은행명|bank|銀行|银行|banco|banque",
        "매입사",
    ),
    field(
        "card_kind",
        "카드종류|카드구분|카드유형|card type|kind of card|カード種別|カード種類|カード区分|卡类型|卡种|卡片类型|tipo de tarjeta|type de carte|tipo de cartao|tipo do cartao",
        "",
        "",
    ),
    field(
        "supply",
        "공급가액|공급가|공급금액|과세금액|supply amount|net amount|amount before tax|amount excl tax|amount excluding tax|pretax amount|税抜金額|税抜|税抜価格|本体価格|本体金額|不含税金额|未税金额|不含税价|base imponible|importe neto|importe sin iva|montant ht|montant hors taxe|total ht|prix ht|valor liquido|valor sem imposto|base de calculo",
        "net|subtotal|neto|ht|liquido",
        "",
    ),
    field(
        "vat",
        "부가세|부가가치세|부가세액|세액|vat|vat amount|tax amount|sales tax|消費税|消費税額|内消費税|内消費税額|税額|税额|增值税|增值税额|iva|cuota iva|importe iva|importe del iva|tva|montant tva|montant de la tva|valor do imposto|valor do iva|imposto",
        "세금|tax|taxes|gst|hst|税金|impuesto|impuestos|taxe|taxes|impostos",
        "",
    ),
    field(
        "service",
        "봉사료|서비스료|service charge|tip|tips|gratuity|サービス料|チップ|服务费|小费|propina|pourboire|frais de service|gorjeta|taxa de servico",
        "service fee|servicio|service",
        "",
    ),
    field(
        "amount",
        "합계|합계금액|총금액|총액|총합계|total amount|total|gross amount|grand total|合計|合計金額|税込金額|支払総額|合计|总额|总金额|价税合计|importe total|monto total|total ttc|montant ttc|montant total|valor total",
        "금액|이용금액|승인금액|거래금액|사용금액|결제금액|매출금액|지출금액|국내이용금액|이용금액원|amount|transaction amount|purchase amount|amount charged|billed amount|金額|利用金額|ご利用金額|支払金額|お支払金額|取引金額|金额|交易金额|消费金额|支付金额|实付金额|importe|monto|cantidad|importe de la operacion|montant|montant de l operation|valor|montante|valor da compra|valor da transacao|valor em r",
        "청구금액|원금|charge|debit|price|cargo|prix",
    ),
    field(
        "currency",
        "통화|통화코드|거래통화|이용통화|화폐|currency|currency code|transaction currency|通貨|通貨コード|币种|货币|交易币种|moneda|divisa|devise|monnaie|moeda",
        "ccy|cur",
        "",
    ),
    field(
        "shop",
        "가맹점명|가맹점|이용가맹점|이용가맹점명|이용하신가맹점|이용하신곳|상호|상호명|이용처|사용처|merchant|merchant name|vendor|vendor name|payee|利用店名|ご利用店名|ご利用店名商品名|ご利用店舗|加盟店|加盟店名|店名|店舗名|利用先|ご利用先|支払先|商户名称|商户名|商户|交易商户|商家|comercio|nombre del comercio|establecimiento|commercant|nom du commercant|marchand|etablissement|enseigne|estabelecimento|nome do estabelecimento",
        "거래처|거래처명|업체명|판매처|store|store name|shop|shop name|supplier|取引先|お店|店铺|交易对方|供应商|tienda|proveedor|fournisseur|magasin|loja|fornecedor",
        "이용내역|이용내용|거래내용|적요|내용|description|transaction description|details|摘要|内容|交易描述|交易说明|concepto|descripcion|detalle|libelle|description de l operation|lancamento|descricao|historico",
    ),
    field(
        "kind",
        "업종|업종명|가맹점업종|업태|업종구분|merchant category|merchant type|type of business|mcc|業種|業種名|行业|商户类别|商户类型|rubro|giro|categoria del comercio|secteur d activite|categorie du commercant|ramo|ramo de atividade|categoria do estabelecimento",
        "industry|sector|secteur|activite|segmento",
        "category|categoria|categorie",
    ),
    field("address", "주소|가맹점주소|소재지|address|merchant address|住所|所在地|地址|商户地址|direccion|domicilio|adresse|endereco", "", ""),
    field(
        "method",
        "지출방법|결제수단|결제방법|지불방법|지급방법|지출수단|payment method|method of payment|paid by|paid with|支払方法|決済方法|支払手段|決済手段|支付方式|付款方式|metodo de pago|forma de pago|medio de pago|mode de paiement|moyen de paiement|forma de pagamento|meio de pagamento|metodo de pagamento",
        "method|payment type|metodo",
        "",
    ),
    field(
        "deductible",
        "공제여부|공제|공제구분|부가세공제|부가세공제여부|매입세액공제|공제가능여부|vat deductible|tax deductible|deductible|控除|控除対象|仕入税額控除|可抵扣|是否抵扣|抵扣|deducible|iva deducible|tva deductible|dedutivel",
        "",
        "",
    ),
    field("refund", "환급|환급여부|환급대상|reimbursable|reimburse|reimbursement|refundable|精算対象|立替|立替精算|报销|是否报销|reembolsable|reembolso|remboursable|remboursement|reembolsavel", "refund", ""),
    field(
        "memo",
        "메모|사용목적|지출목적|사용용도|memo|purpose|business purpose|メモ|目的|利用目的|事由|用途|proposito|motivo|motif|objet|commentaire|finalidade",
        "용도|사유|목적|note|notes|comment|comments|reason|说明|nota|notas|comentario|comentarios",
        "적요|내용|내역|摘要|内容",
    ),
    field("remark", "비고|비고란|remark|remarks|備考|备注|observaciones|observacion|remarque|remarques|observacoes|observacao|obs", "", ""),
    field(
        "person",
        "사용자|사용자명|이용자|이용자명|카드소지자|소지자|사용인|사원명|cardholder|card holder|cardholder name|card member|employee|employee name|利用者|利用者名|ご利用者|使用者|名義人|社員名|持卡人|使用人|员工|员工姓名|titular|titular de la tarjeta|empleado|titulaire|porteur|employe|portador|titular do cartao|funcionario",
        "성명|이름|직원|user|name|person|氏名|名前|姓名|usuario|nombre|utilisateur|nom|nome",
        "",
    ),
];
/// A head with one of these is about something else when only a part of it is known.
const ELSE: [&str; 38] = [
    "취소", "할인", "포인트", "잔액", "수수료", "할부", "한도", "적립", "결제예정", "회차", "순번", "외화", "cancel", "discount", "points", "balance", "fee", "limit", "remaining", "reward", "割引", "手数料", "残高", "ポイント", "余额", "手续费", "优惠", "积分", "saldo", "comision",
    "descuento", "solde", "frais", "remise", "desconto", "taxa", "pontos", "parcela",
];

/// Lower case letters and digits only.
fn compact(text: &str) -> String {
    fold(text).chars().filter(|c| c.is_alphanumeric()).collect()
}

fn spaced(text: &str) -> String {
    let folded = fold(text);
    format!(" {} ", folded.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "))
}

/// The names a head may have, with how sure that is: a tier, and the length of the word that was found.
fn guesses(title: &str) -> Vec<(usize, usize, usize)> {
    let outer: String = {
        let mut deep = 0;
        fold(title).chars().filter(|c| {
            deep += i32::from("([".contains(*c));
            let out = deep == 0;
            deep -= i32::from(")]".contains(*c) && deep > 0);
            out
        }).collect()
    };
    let (whole, outer, words) = (compact(title), compact(&outer), spaced(title));
    if whole.is_empty() || whole.chars().count() > 40 {
        return vec![];
    }
    let other = ELSE.iter().any(|e| whole.contains(e));
    let mut out = vec![];
    for (at, f) in FIELDS.iter().enumerate() {
        let mut top = (0, 0);
        for (tier, list) in [(6, f.sure), (5, f.good), (3, f.faint)] {
            for word in list.split('|').filter(|w| !w.is_empty()) {
                let close = word.replace(' ', "");
                let long = close.chars().count();
                let latin = word.as_bytes()[0].is_ascii();
                if whole == close || outer == close {
                    top = top.max((tier, long));
                } else if !other && tier > 3 && if latin { words.contains(&format!(" {word} ")) } else { long > 1 && whole.contains(&close) } {
                    top = top.max((tier - 4, long));
                }
            }
        }
        if top.0 > 0 {
            out.push((top.0, top.1, at));
        }
    }
    out
}

/// How many heads of a line are known word for word.
fn known(row: &[String]) -> usize {
    let mut names: Vec<usize> = row.iter().filter(|c| !c.is_empty()).filter_map(|c| guesses(c).into_iter().filter(|g| g.0 >= 3).max_by_key(|g| (g.0, g.1))).map(|g| g.2).collect();
    names.sort_unstable();
    names.dedup();
    names.len()
}

/// Whether the values of a column can be what its head says.
pub fn fits(name: &str, values: &[&str]) -> bool {
    if values.is_empty() {
        return true;
    }
    let some = |f: &dyn Fn(&str) -> bool| values.iter().filter(|v| f(v)).count() * 2 >= values.len();
    match name {
        "date" => some(&|v| date(v, "en", "2026-12-31").is_some() || date(v, "es", "2026-12-31").is_some()),
        "time" => some(&|v| time(v).is_some()),
        "amount" | "vat" | "supply" | "service" => some(&|v| money(v, 2).is_some()),
        "last4" => some(&|v| last4(v).is_some()),
        "shop" => some(&|v| v.contains(char::is_alphabetic)),
        // Statements say here in how many parts a purchase is paid.
        "method" => !some(&|v| ["일시불", "할부", "개월", "回", "リボ", "分期", "cuota", "parcela", "a vista", "installment"].iter().any(|w| fold(v).contains(w))),
        _ => true,
    }
}

/// A name from the contract's column list for each title, or "" when no rule knows it. No name is given twice.
pub fn columns(titles: &[String], rows: &[Vec<String>]) -> Vec<String> {
    let values = |c: usize| -> Vec<&str> { rows.iter().take(30).filter_map(|r| r.get(c)).map(String::as_str).filter(|v| !v.is_empty()).collect() };
    let mut out = vec![String::new(); titles.len()];
    if titles.iter().all(|t| t.is_empty()) {
        by_values(&mut out, &values);
        return out;
    }
    let mut all: Vec<(usize, usize, usize, usize)> = titles.iter().enumerate().flat_map(|(c, t)| guesses(t).into_iter().map(move |(tier, long, f)| (tier, long, f, c))).collect();
    // A longer word says more, but only when it was found inside of a longer head.
    all.sort_by_key(|&(tier, long, f, c)| (std::cmp::Reverse(tier), if tier < 3 { usize::MAX - long } else { 0 }, f, c));
    for (_, _, f, c) in all {
        let name = FIELDS[f].name;
        if out[c].is_empty() && !out.iter().any(|o| o == name) && fits(name, &values(c)) {
            out[c] = name.into();
        }
    }
    out
}

/// Without any heads, only what the values alone make plain.
fn by_values<'a>(out: &mut [String], values: &dyn Fn(usize) -> Vec<&'a str>) {
    let mut give = |name: &str, all: &dyn Fn(&str) -> bool| {
        let at = (0..out.len()).find(|c| out[*c].is_empty() && !values(*c).is_empty() && values(*c).iter().all(|v| all(v)));
        if let Some(c) = at {
            out[c] = name.into();
        }
    };
    give("date", &looks_like_date);
    give("time", &|v| v.contains(':') && time(v).is_some());
    give("last4", &|v| v.contains(['*', 'x', 'X']) && last4(v).is_some());
    give("currency", &|v| v.len() == 3 && v.bytes().all(|b| b.is_ascii_uppercase()));
    give("amount", &|v| looks_like_money(v) && !(v.starts_with('0') && v.len() > 1 && v.bytes().all(|b| b.is_ascii_digit())));
    give("shop", &|v| v.contains(char::is_alphabetic) && !looks_like_money(v));
}

// ---- texts into values

const MONTHS: [&str; 12] = ["jan|ene", "feb|fev", "mar", "apr|abr|avr", "may|mai", "jun|juin", "jul|juil", "aug|ago|aou", "sep|set", "oct|out", "nov", "dec|dic|dez"];
const MONTH_REST: [&str; 48] = [
    "january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december", "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre", "janvier", "fevrier", "mars", "avril", "mai", "juin",
    "juillet", "aout", "septembre", "octobre", "novembre", "decembre", "janeiro", "fevereiro", "marco", "maio", "junho", "julho", "setembro", "outubro", "novembro", "dezembro", "sept", "setiembre",
];
/// Words that may stand beside a day without changing it: weekdays, halves of the day and small words.
const BESIDE: [&str; 76] = [
    "mon", "monday", "tue", "tues", "tuesday", "wed", "wednesday", "thu", "thur", "thurs", "thursday", "fri", "friday", "sat", "saturday", "sun", "sunday", "lun", "lunes", "mar", "martes", "mie", "miercoles", "jue", "jueves", "vie", "viernes", "sab", "sabado", "dom", "domingo", "lundi", "mardi", "mercredi", "jeudi",
    "vendredi", "samedi", "dimanche", "seg", "segunda", "ter", "terca", "qua", "quarta", "qui", "quinta", "sex", "sexta", "feira", "st", "nd", "rd", "th", "er", "of", "de", "del", "le", "el", "a", "p", "m", "am", "pm", "오전", "오후", "午前", "午後", "上午", "下午", "晚上", "t", "z", "utc", "kst", "at",
];
const BESIDE_ONE: &str = "월화수목금토일년月火水木金土日年曜요号시분초時分秒时";

fn month(word: &str) -> Option<i64> {
    let at = MONTHS.iter().position(|names| names.split('|').any(|n| word.starts_with(n)))?;
    (MONTH_REST.contains(&word) || MONTHS[at].split('|').any(|n| n == word)).then_some(at as i64 + 1)
}

/// The month and the day out of two numbers in either order.
fn either(a: i64, b: i64, day_first: bool) -> (i64, i64) {
    if a > 12 || (day_first && b <= 12) { (b, a) } else { (a, b) }
}

/// `YYYY-MM-DD`. A date without a year is the nearest that is not after `today`; `03/04/2026` is read in the order of `lang`.
pub fn date(text: &str, lang: &str, today: &str) -> Option<String> {
    let text = fold(text.trim());
    if text.is_empty() || text.chars().count() > 60 {
        return None;
    }
    let real = |y: i64, m: i64, d: i64| {
        let day = format!("{y:04}-{m:02}-{d:02}");
        ((1900..=2200).contains(&y) && dates::parse(&day).is_some()).then_some(day)
    };
    let short_year = |y: i64| if y < 100 { 2000 + y } else { y };
    let day_first = matches!(lang.split('-').next(), Some("es" | "fr" | "pt"));
    let number = |s: &str| s.parse::<i64>().ok();

    let digits = text.split(['.', ' ']).next().unwrap_or("");
    if digits.bytes().all(|b| b.is_ascii_digit()) && (digits.len() == text.len() || matches!(digits.len(), 5 | 8)) {
        match digits.len() {
            8 | 12 | 14 => return real(number(&digits[..4])?, number(&digits[4..6])?, number(&digits[6..8])?),
            6 => return real(2000 + number(&digits[..2])?, number(&digits[2..4])?, number(&digits[4..])?),
            // The days of a workbook, counted from the end of 1899. A part of a day may follow.
            5 if text[5..].bytes().all(|b| b.is_ascii_digit() || b == b'.') => {
                let n = number(digits)?;
                return (20_000..80_000).contains(&n).then(|| dates::text(n - 25_569));
            }
            _ if digits.len() == text.len() => return None,
            _ => {}
        }
    }

    let mut groups: Vec<(i64, usize)> = vec![];
    // The month in letters, and whether it could be the Tuesday of Spanish and French.
    let mut named: Option<(i64, bool)> = None;
    let mut year_marked = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            let mut run = String::from(c);
            while let Some(d) = chars.next_if(char::is_ascii_digit) {
                run.push(d);
            }
            // From the first `13:05`, `13h05` or `13시` on it is the time of the day.
            if chars.peek().is_some_and(|n| matches!(n, ':' | 'h' | '시' | '時' | '时')) {
                break;
            }
            if groups.len() == 3 || run.len() > 4 {
                return None;
            }
            groups.push((number(&run)?, run.len()));
        } else if c.is_alphabetic() {
            let mut run = String::from(c);
            let ascii = c.is_ascii();
            while let Some(d) = chars.next_if(|n| n.is_alphabetic() && n.is_ascii() == ascii) {
                run.push(d);
            }
            if groups.len() == 1 && matches!(run.as_str(), "년" | "年") {
                year_marked = true;
            }
            match month(&run) {
                Some(m) if named.is_none_or(|n| n.1) => named = Some((m, run == "mar")),
                _ if BESIDE.contains(&run.as_str()) || run.chars().all(|c| BESIDE_ONE.contains(c)) => {}
                _ => return None,
            }
        } else if !(c.is_whitespace() || "-./,()".contains(c)) || (c == ',' && named.is_none() && (1..3).contains(&groups.len())) {
            return None;
        }
    }

    let without_year = |m: i64, d: i64| {
        let this: i64 = today.get(..4)?.parse().ok()?;
        (0..9).filter_map(|back| real(this - back, m, d)).find(|day| day.as_str() <= today)
    };
    if let Some((m, _)) = named.filter(|n| !(n.1 && groups.len() == 3)) {
        return match groups[..] {
            [(y, 4), (d, _)] | [(d, _), (y, 4)] => real(y, m, d),
            [(d, _), (y, 2)] => real(short_year(y), m, d),
            [(d, _)] => without_year(m, d),
            _ => None,
        };
    }
    match groups[..] {
        [(y, n), (m, _), (d, _)] if n == 4 || year_marked => real(short_year(y), m, d),
        [(a, _), (b, _), (y, 4)] => {
            let (m, d) = either(a, b, day_first);
            real(y, m, d)
        }
        [(a, _), (b, _), (c, _)] => {
            let (m, d) = either(a, b, day_first);
            let year_last = || real(short_year(c), m, d);
            let year_first = || real(short_year(a), b, c);
            if matches!(lang, "ko" | "ja" | "zh-Hans") || a > 31 { year_first().or_else(year_last) } else { year_last().or_else(year_first) }
        }
        [(a, x), (b, y)] if x < 3 && y < 3 => {
            let (m, d) = either(a, b, day_first && !text.contains(['월', '月']));
            without_year(m, d)
        }
        _ => None,
    }
}

/// `HH:MM`, also from `오후 1:05`, `1:05 PM`, `130512`.
pub fn time(text: &str) -> Option<String> {
    let text = fold(text.trim());
    if text.is_empty() || text.chars().count() > 60 {
        return None;
    }
    let clock = |h: u32, m: u32| (h < 24 && m < 60).then(|| format!("{h:02}:{m:02}"));
    if text.bytes().all(|b| b.is_ascii_digit()) {
        let (from, long) = match text.len() {
            12 | 14 => (8, 4),
            // A number has lost the zero in front.
            5 | 6 => (0, text.len() - 2),
            3 | 4 => (0, text.len()),
            _ => return None,
        };
        let n: u32 = text[from..from + long].parse().ok()?;
        let seconds = if (5..=6).contains(&text.len()) { text[long..].parse::<u32>().ok()? } else { 0 };
        return clock(n / 100, n % 100).filter(|_| seconds < 60);
    }
    if let Some(part) = text.strip_prefix("0.")
        && part.bytes().all(|b| b.is_ascii_digit())
    {
        let minutes = (text.parse::<f64>().ok()? * 1440.0).round() as u32;
        return clock(minutes / 60, minutes % 60);
    }
    let chars: Vec<char> = text.chars().collect();
    let at = (1..chars.len()).find(|&i| chars[i - 1].is_ascii_digit() && matches!(chars[i], ':' | 'h' | '시' | '時' | '时'))?;
    let from = chars[..at].iter().rposition(|c| !c.is_ascii_digit()).map_or(0, |i| i + 1);
    let run = |s: &[char]| s.iter().take_while(|c| c.is_ascii_digit()).collect::<String>();
    let hour = run(&chars[from..]);
    let after = &chars[at + 1..];
    let after = &after[after.iter().take_while(|c| c.is_whitespace()).count()..];
    let minute = run(after);
    let bare = minute.is_empty() && chars[at] != ':';
    if hour.len() > 2 || (minute.len() != 2 && !bare && chars[at] == ':') || minute.len() > 2 {
        return None;
    }
    let (mut h, m): (u32, u32) = (hour.parse().ok()?, if bare { 0 } else { minute.parse().ok()? });
    let close: String = text.chars().filter(|c| !c.is_whitespace() && *c != '.').collect();
    let says = |words: &[&str], latin: &str| words.iter().any(|w| close.contains(w)) || close.ends_with(latin) || close.starts_with(latin);
    if says(&["오후", "午後", "下午", "晚上"], "pm") {
        h += if h < 12 { 12 } else { 0 };
    } else if says(&["오전", "午前", "上午", "凌晨"], "am") && h == 12 {
        h = 0;
    }
    clock(h, m)
}

/// Words that may stand beside an amount.
const MONEY_WORDS: &str = "원|円|元|圆|원정|won|us|ca|au|nz|hk|nt|sg|mx|r|s|rs|rm|rp|kr|zl|kc|ft|lei|krw|usd|eur|jpy|cny|rmb|gbp|cad|aud|nzd|hkd|twd|sgd|chf|sek|nok|dkk|isk|pln|czk|huf|ron|bgn|try|brl|mxn|clp|cop|pen|ars|inr|idr|myr|php|thb|vnd|zar|ils|aed|sar|kwd|egp|mad|uah|kzt";

/// An integer of the smallest unit of a currency with `digits` decimals. Signs of money, commas, `(1,200)` and `-1,200` are read.
pub fn money(text: &str, digits: u32) -> Option<i64> {
    let text = fold(text.trim());
    if text.is_empty() || text.chars().count() > 40 {
        return None;
    }
    let mut number = String::new();
    let (mut minus, mut open, mut closed, mut ended) = (false, false, false, false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '0'..='9' | '.' | ',' | '\'' | '’' if !ended => number.push(c),
            '-' | '−' | '–' | '△' | '▲' if !minus => {
                minus = true;
                ended = !number.is_empty();
            }
            '+' if number.is_empty() => {}
            '(' if !open && number.is_empty() => open = true,
            ')' if open && !closed => closed = true,
            '$' | '€' | '£' | '¥' | '₩' | '￦' | '￥' | '\\' | '₫' | '฿' | '₹' | '₽' | '₱' | '₺' | '₪' => {}
            c if c.is_whitespace() => {
                // `1 234,56` in French. Other digits after a space are another number.
                let group = chars.clone().take_while(char::is_ascii_digit).count();
                if !number.is_empty() && group > 0 && group != 3 {
                    return None;
                }
                if group == 3 && number.ends_with(|c: char| c.is_ascii_digit()) {
                    number.push(' ');
                }
            }
            c if c.is_alphabetic() => {
                let mut word = String::from(c);
                while let Some(d) = chars.next_if(|n| n.is_alphabetic()) {
                    word.push(d);
                }
                if word == "cr" {
                    minus = true;
                } else if !MONEY_WORDS.split('|').any(|w| w == word) {
                    return None;
                }
                // As in `Rs. 50`.
                if number.is_empty() {
                    chars.next_if_eq(&'.');
                }
                ended = !number.is_empty();
            }
            _ => return None,
        }
    }
    if open != closed {
        return None;
    }
    let number = number.trim_end_matches(['.', ',', ' ']);
    let marks: Vec<(usize, char)> = number.char_indices().filter(|(_, c)| !c.is_ascii_digit()).collect();
    let point = marks.last().filter(|(at, last)| {
        let after = number.len() - at - last.len_utf8();
        let alone = marks.iter().filter(|(_, c)| c == last).count() == 1;
        let mixed = marks.iter().any(|(_, c)| c != last);
        let thousands = after == 3 && !mixed && (1..=3).contains(at) && !number.starts_with('0') && (*last == ',' || digits != 3);
        (*last == '.' || *last == ',') && alone && !thousands
    });
    let (whole, part) = point.map_or((number, ""), |(at, c)| (&number[..*at], &number[at + c.len_utf8()..]));
    // Between thousands the marks stand every three digits, or every two in India.
    let groups: Vec<&str> = whole.split(|c: char| !c.is_ascii_digit()).collect();
    if groups.len() > 1 && (groups.last().is_none_or(|g| g.len() != 3) || groups.iter().any(|g| g.is_empty() || g.len() > 3)) {
        return None;
    }
    let whole = groups.concat();
    if whole.is_empty() && part.is_empty() {
        return None;
    }
    let digits = digits.min(6) as usize;
    let kept: String = part.chars().chain(std::iter::repeat('0')).take(digits).collect();
    let up = part.as_bytes().get(digits).is_some_and(|b| *b >= b'5');
    let n = format!("0{whole}{kept}").parse::<i64>().ok()?.checked_add(i64::from(up))?;
    Some(if minus || open { -n } else { n })
}

/// The last four digits of a card number, also of `1234-****-****-4821` and of a number that has lost its zeros.
pub fn last4(text: &str) -> Option<String> {
    let marks: Vec<char> = fold(text).chars().filter(|c| c.is_alphanumeric() || matches!(c, '*' | '●' | '•')).collect();
    if (1..4).contains(&marks.len()) && marks.iter().all(char::is_ascii_digit) {
        return Some(format!("{:0>4}", String::from_iter(marks)));
    }
    let end = marks.len().checked_sub(4)?;
    marks[end..].iter().all(char::is_ascii_digit).then(|| marks[end..].iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_xlsxwriter::{ExcelDateTime as Day, Format, Workbook};

    fn texts(row: &[&str]) -> Vec<String> {
        row.iter().map(|t| t.to_string()).collect()
    }

    fn key<T>(out: Out<T>) -> String {
        out.err().expect("must fail").1
    }

    #[test]
    fn days_in_many_ways() {
        let today = "2026-12-30";
        for (text, lang, want) in [
            ("2026-12-05", "en", "2026-12-05"), ("2026.12.5", "ko", "2026-12-05"), ("2026. 12. 5.", "ko", "2026-12-05"), ("20261205", "en", "2026-12-05"), ("2026/12/05 13:05:22", "ko", "2026-12-05"), ("20261205130522", "ko", "2026-12-05"),
            ("2026-12-05T13:05:00Z", "en", "2026-12-05"), ("2026년 12월 5일", "ko", "2026-12-05"), ("2026年12月5日(土)", "ja", "2026-12-05"), ("26.12.05", "ko", "2026-12-05"), ("261205", "ko", "2026-12-05"), ("２０２６／１２／０５", "ja", "2026-12-05"),
            ("46361", "en", "2026-12-05"), ("46361.545", "en", "2026-12-05"), ("12/05", "ko", "2026-12-05"), ("12/05", "es", "2026-05-12"), ("12/31", "en", "2025-12-31"), ("12월 31일", "fr", "2025-12-31"), ("12/30", "en", "2026-12-30"), ("02/29", "en", "2024-02-29"),
            ("03/04/2026", "en", "2026-03-04"), ("03/04/2026", "es", "2026-04-03"), ("03/04/2026", "fr", "2026-04-03"), ("03/04/2026", "pt-BR", "2026-04-03"), ("25/12/2026", "en", "2026-12-25"), ("12/25/2026", "es", "2026-12-25"), ("12/05/26", "en", "2026-12-05"), ("5-12-26", "fr", "2026-12-05"),
            ("Dec 5, 2026", "en", "2026-12-05"), ("5 déc. 2026", "fr", "2026-12-05"), ("5 de diciembre de 2026", "es", "2026-12-05"), ("mar. 5 mai 2026", "fr", "2026-05-05"), ("mar 05/05/2026", "es", "2026-05-05"), ("3 Mar 2026", "en", "2026-03-03"), ("5th December 2026", "en", "2026-12-05"), ("Sat, 05 Dec 2026 13:05", "en", "2026-12-05"),
            ("5 dez", "pt-BR", "2026-12-05"), ("Dec 31", "en", "2025-12-31"), ("2026-12-05 오후 1:05", "ko", "2026-12-05"),
        ] {
            assert_eq!(date(text, lang, today).as_deref(), Some(want), "{text} {lang}");
        }
        for text in ["", "2026-02-30", "2026-13-01", "02/30", "합계", "2026-12-01 ~ 2026-12-31", "1,200", "12", "1205", "123-45-67890", "13:05", "2026", "2026-12", "99999999", "\u{0}", "5 cats 2026", "////", "1/2/3/4", "999999999999999999999"] {
            assert_eq!(date(text, "ko", today), None, "{text}");
        }
        assert_eq!(date("12/05", "ko", ""), None);
    }

    #[test]
    fn times_in_many_ways() {
        for (text, want) in [
            ("13:05", "13:05"), ("1:05", "01:05"), ("13:05:59", "13:05"), ("오후 1:05", "13:05"), ("오전 12:10", "00:10"), ("오후 12:10", "12:10"), ("1:05 PM", "13:05"), ("1:05 p. m.", "13:05"), ("12:00 am", "00:00"), ("午後1時5分", "13:05"), ("下午 1:05", "13:05"), ("13시 5분", "13:05"),
            ("13h05", "13:05"), ("13h", "13:00"), ("130512", "13:05"), ("90512", "09:05"), ("1305", "13:05"), ("905", "09:05"), ("2026-12-05 13:05", "13:05"), ("20261205130512", "13:05"), ("0.545138888", "13:05"), ("１３：０５", "13:05"),
        ] {
            assert_eq!(time(text).as_deref(), Some(want), "{text}");
        }
        for text in ["", "25:00", "24:00", "13:61", "136105", "2026-12-05", "abc", "1", "1:5", ":", "h", "0.x", "1.5", "123:45", "\u{FFFD}:00", "13:"] {
            assert_eq!(time(text), None, "{text}");
        }
    }

    #[test]
    fn amounts_in_many_ways() {
        for (text, digits, want) in [
            ("1,200", 0, 1200), ("₩1,200", 0, 1200), ("1,200원", 0, 1200), ("￦ １，２００", 0, 1200), ("\\1,200", 0, 1200), ("KRW 12,000", 0, 12000), ("(1,200)", 0, -1200), ("-1,200", 0, -1200), ("−1,200", 0, -1200), ("1,200-", 0, -1200), ("△1,200", 0, -1200), ("▲1,200", 0, -1200), ("+500", 0, 500), ("0", 0, 0),
            ("$12.50", 2, 1250), ("US$ 1,234.5", 2, 123_450), ("-$5.00", 2, -500), ("($5.00)", 2, -500), ("12.00 CR", 2, -1200), ("12", 2, 1200), (".5", 2, 50), ("0.125", 2, 13), ("Rs. 50", 2, 5000), ("1,23,456.00", 2, 12_345_600),
            ("1.234,56 €", 2, 123_456), ("R$ 1.234,56", 2, 123_456), ("1 234,56 €", 2, 123_456), ("1\u{202F}234,56", 2, 123_456), ("CHF 1'234.50", 2, 123_450), ("1.200", 2, 120_000), ("12,5", 2, 1250), ("1.234.567", 0, 1_234_567),
            ("12000.00", 0, 12000), ("1090.909", 0, 1091), ("909.0910", 0, 909), ("0.5", 0, 1), ("1.234", 3, 1234), ("999,999,999,999", 0, 999_999_999_999), ("1,200円", 0, 1200),
        ] {
            assert_eq!(money(text, digits), Some(want), "{text}");
        }
        for text in ["", "-", "abc", "12a", "1,2,3", "010-1234", "2026-12-05", "12 34", "10%", "(1,200", "1,,200", "99999999999999999999", ".", "$", "1:05", "\u{0}1", "5 cats", "1.2.3"] {
            assert_eq!(money(text, 2), None, "{text}");
        }
        assert_eq!(money("9223372036854775807", 2), None);
    }

    #[test]
    fn card_numbers_end_in_four_digits() {
        for (text, want) in [("1234-****-****-4821", "4821"), ("4821", "4821"), ("업무카드(4821)", "4821"), ("821", "0821"), ("**** **** **** 0007", "0007"), ("3782-******-*1005", "1005")] {
            assert_eq!(last4(text).as_deref(), Some(want), "{text}");
        }
        for text in ["", "****", "1234-5678-****", "업무카드", "482*", "x82"] {
            assert_eq!(last4(text), None, "{text}");
        }
    }

    #[test]
    fn heads_in_seven_languages() {
        for (titles, want) in [
            ("승인일자,승인시각,카드사,카드번호,승인번호,가맹점명,사업자번호,업종,공급가액,세액,봉사료,합계,비고", "date,time,issuer,last4,approval_no,shop,biz_no,kind,supply,vat,service,amount,remark"),
            ("이용일,이용카드,이용하신 가맹점,이용금액(원),할부개월,취소금액,적립 포인트", "date,last4,shop,amount,,,"),
            ("거래일시,거래처,금액,통화,결제수단,메모,환급 여부,주소,공제여부,카드구분,이용자명", "date,shop,amount,currency,method,memo,refund,address,deductible,card_kind,person"),
            ("Transaction Date,Posting Date,Merchant Name,Category,Amount (USD),Sales Tax,Card Last 4,Cardholder Name,Balance", "date,,shop,kind,amount,vat,last4,person,"),
            ("Date,Time,Description,Total,Currency,Payment Method,Notes,Auth Code", "date,time,shop,amount,currency,method,memo,approval_no"),
            ("ご利用日,ご利用店名（商品名）,ご利用者,ご利用金額,消費税額,備考", "date,shop,person,amount,vat,remark"),
            ("利用日,時刻,加盟店名,業種,税抜金額,合計金額,承認番号,カード番号", "date,time,shop,kind,supply,amount,approval_no,last4"),
            ("交易日期,交易时间,商户名称,交易金额,币种,税额,卡号末四位,授权码,备注", "date,time,shop,amount,currency,vat,last4,approval_no,remark"),
            ("交易时间,商户,金额", "date,shop,amount"),
            ("Fecha de operación,Hora,Comercio,Base imponible,IVA,Importe total,Moneda,Nº de tarjeta,Observaciones", "date,time,shop,supply,vat,amount,currency,last4,remark"),
            ("Date d'opération,Heure,Commerçant,Montant HT,TVA,Montant TTC,Devise,Code d'autorisation,Motif", "date,time,shop,supply,vat,amount,currency,approval_no,memo"),
            ("Data da compra,Horário,Estabelecimento,Ramo de atividade,CNPJ,Valor (R$),Moeda,Final do cartão,Titular", "date,time,shop,kind,biz_no,amount,currency,last4,person"),
            ("Fecha,Concepto,Importe", "date,shop,amount"),
            ("ｺﾞﾘﾖｳﾋﾞ,a,b", ",,"),
            ("날짜,날짜,금액,금액", "date,,amount,"),
        ] {
            let titles: Vec<String> = titles.split(',').map(String::from).collect();
            assert_eq!(columns(&titles, &[]).join(","), want, "{titles:?}");
        }
    }

    #[test]
    fn values_that_do_not_fit_take_the_name_away() {
        let titles = texts(&["이용일", "카드", "내용", "금액", "결제방법"]);
        let rows = vec![texts(&["2026-12-05", "업무카드", "한빛분식", "해당 없음", "일시불"])];
        assert_eq!(columns(&titles, &rows), ["date", "", "shop", "", ""]);
        let rows = vec![texts(&["2026-12-05", "13:05", "1234-****-****-4821", "한빛분식", "23,000"])];
        assert_eq!(columns(&texts(&["", "", "", "", ""]), &rows), ["date", "time", "last4", "shop", "amount"]);
        assert_eq!(columns(&[], &[]), Vec::<String>::new());
    }

    const STATEMENT: &str = "카드 이용내역\r\n조회기간,2026-12-01 ~ 2026-12-31,,\r\n카드번호,1234-****-****-4821,,\r\n\r\n이용일,이용시간,가맹점명,이용금액\r\n2026.12.05,13:05,\"한빛분식, 본점\",\"23,000\"\r\n,,,\r\n2026.12.06,09:10,합계상사,\"11,000\"\r\n합계 2건,,,\"34,000\"\r\n※ 이 자료는 참고용입니다,,,\r\n";

    #[test]
    fn a_statement_with_lines_above_and_a_sum_below() {
        let want = vec![texts(&["2026.12.05", "13:05", "한빛분식, 본점", "23,000"]), texts(&["2026.12.06", "09:10", "합계상사", "11,000"])];
        let cp949 = EUC_KR.encode(STATEMENT).0.into_owned();
        let bom = [b"\xEF\xBB\xBF", STATEMENT.as_bytes()].concat();
        let wide: Vec<u8> = [0xFF, 0xFE].into_iter().chain(STATEMENT.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        for bytes in [STATEMENT.as_bytes(), &cp949, &bom, &wide] {
            let s = read("a.csv", bytes, None).unwrap();
            assert_eq!(s.titles, ["이용일", "이용시간", "가맹점명", "이용금액"]);
            assert_eq!(s.rows, want);
            assert_eq!(columns(&s.titles, &s.rows), ["date", "time", "shop", "amount"]);
        }
    }

    #[test]
    fn letters_and_marks_of_other_countries() {
        let ja = SHIFT_JIS.encode("ご利用日,ご利用店名,ご利用金額\n2026/12/05,ひかり書店,1200\n").0.into_owned();
        assert_eq!(read("a.csv", &ja, None).unwrap().rows[0][1], "ひかり書店");
        let zh = GB18030.encode("交易日期,商户名称,交易金额\n2026-12-05,光明书店,12.00\n").0.into_owned();
        assert_eq!(read("a.csv", &zh, None).unwrap().rows[0][1], "光明书店");
        let fr = WINDOWS_1252.encode("Date;Commerçant;Montant TTC;Libellé\n05/12/2026;Café Lune;1 234,56 €;Déjeuner\n06/12/2026;Été;2,00 €;Thé\n").0.into_owned();
        let s = read("a.csv", &fr, None).unwrap();
        assert_eq!(s.rows[0], ["05/12/2026", "Café Lune", "1 234,56 €", "Déjeuner"]);
        let tabs = read("a.txt", "Date\tShop\tTotal\n2026-12-05\tMoon Books\t1,200\n".as_bytes(), None).unwrap();
        assert_eq!(tabs.rows[0][2], "1,200");
    }

    #[test]
    fn a_page_named_xls() {
        let page = "\r\n<html><head><style>td{a:b}</style></head><body><table><tr><td>메뉴</td></tr></table><!-- <table> --><table border=1><tr><th colspan=\"4\">승인내역&nbsp;조회</th></tr>\
            <tr><th rowspan=2>승인일자</th><th rowspan=2>가맹점명</th><th colspan=2>금액</th></tr><tr><th>국내</th><th>해외</th></tr>\
            <tr><td rowspan='2'>2026-12-05</td><td>한빛 &amp; 분식<br>본점</td><td>23,000</td><td></td></tr><tr><td>푸른서점 &#40;성수&#x29;</td><td>18,700</td><td>&bad;</td></tr>\
            <tr><td colspan=2>합 계</td><td>41,700</td><td></td></tr></table></body></html>";
        let cp949 = EUC_KR.encode(page).0.into_owned();
        for bytes in [page.as_bytes(), &cp949] {
            let s = read("a.xls", bytes, None).unwrap();
            assert_eq!(s.titles, ["승인일자", "가맹점명", "금액 국내", "해외"]);
            assert_eq!(s.rows, [texts(&["2026-12-05", "한빛 & 분식 본점", "23,000", ""]), texts(&["2026-12-05", "푸른서점 (성수)", "18,700", "&bad;"])]);
            assert_eq!(columns(&s.titles, &s.rows), ["date", "shop", "amount", ""]);
        }
    }

    fn book() -> Vec<u8> {
        let mut b = Workbook::new();
        let guide = b.add_worksheet().set_name("안내").unwrap();
        guide.write(0, 0, "이 파일은").unwrap();
        guide.write(1, 1, "안내입니다").unwrap();
        let s = b.add_worksheet().set_name("12월").unwrap();
        let day = Format::new().set_num_format("yyyy-mm-dd");
        let clock = Format::new().set_num_format("hh:mm");
        let both = Format::new().set_num_format("yyyy-mm-dd hh:mm");
        s.write(0, 0, "조회기간").unwrap();
        s.write(0, 1, "2026.12.01 ~ 2026.12.31").unwrap();
        for (c, t) in ["이용일자", "이용시각", "가맹점명", "승인일시", "이용금액", "세액", "승인번호"].iter().enumerate() {
            s.write(3, c as u16, *t).unwrap();
        }
        for r in [4, 6] {
            s.write_with_format(r, 0, Day::from_ymd(2026, 12, 5).unwrap(), &day).unwrap();
            s.write_with_format(r, 1, Day::from_hms(13, 5, 0).unwrap(), &clock).unwrap();
            s.write(r, 2, "한빛분식").unwrap();
            s.write_with_format(r, 3, Day::from_ymd(2026, 12, 5).unwrap().and_hms(13, 5, 0).unwrap(), &both).unwrap();
            s.write(r, 4, 23000).unwrap();
            s.write(r, 5, 909.091).unwrap();
            s.write(r, 6, 30012345).unwrap();
        }
        s.write(7, 0, "합계").unwrap();
        s.write(7, 4, 46000).unwrap();
        let other = b.add_worksheet().set_name("11월").unwrap();
        for (c, t) in ["날짜", "상호"].iter().enumerate() {
            other.write(0, c as u16, *t).unwrap();
            other.write(1, c as u16, "2026-11-05").unwrap();
        }
        b.add_worksheet().set_name("숨김").unwrap().set_hidden(true);
        b.save_to_buffer().unwrap()
    }

    #[test]
    fn a_workbook_with_days_and_several_sheets() {
        let s = read("a.xlsx", &book(), None).unwrap();
        assert_eq!((s.sheets, s.sheet.as_str()), (texts(&["안내", "12월", "11월"]), "12월"));
        assert_eq!(s.rows.len(), 2);
        assert_eq!(s.rows[0], ["2026-12-05", "13:05", "한빛분식", "2026-12-05 13:05", "23000", "909.0910", "30012345"]);
        assert_eq!(columns(&s.titles, &s.rows), ["date", "time", "shop", "", "amount", "vat", "approval_no"]);
        assert_eq!(money(&s.rows[0][5], 0), Some(909));
        let s = read("a.xls", &book(), Some("11월")).unwrap();
        assert_eq!((s.sheet.as_str(), s.titles), ("11월", texts(&["날짜", "상호"])));
        assert_eq!(read("a.xlsx", &book(), Some("없는 것")).unwrap().sheet, "12월");
    }

    #[test]
    fn files_that_cannot_be_read() {
        let mut locked = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1".to_vec();
        locked.resize(1024, 0);
        locked.extend("EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes));
        locked.resize(4096, 0);
        assert_eq!(key(read("a.xlsx", &locked, None)), "error.file_locked");
        let mut broken = book();
        broken.truncate(broken.len() / 2);
        for (bytes, want) in [
            (&b""[..], "error.file_empty"), (b" \r\n ", "error.file_empty"), (b"%PDF-1.4 a,b\n1,2", "error.file_type"), (b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR", "error.file_type"), (b"\xFF\xD8\xFF\xE0\0\x10JFIF", "error.file_type"),
            (b"PK\x03\x04 nothing", "error.file_type"), (b"\xD0\xCF\x11\xE0 nothing", "error.file_type"), (&broken, "error.file_type"), (b"only words here", "error.file_empty"), (b"a,b,c", "error.file_empty"), (b"<html><body>no table", "error.file_empty"), (b"<table><tr><td", "error.file_empty"),
        ] {
            assert_eq!(key(read("a", bytes, None)), want, "{:?}", String::from_utf8_lossy(&bytes[..bytes.len().min(20)]));
        }
    }

    #[test]
    fn pasted_cells() {
        let s = paste("상호\t날짜\t금액\n한빛분식\t2026-12-05\t23,000\n").unwrap();
        assert_eq!((s.titles, s.rows), (texts(&["상호", "날짜", "금액"]), vec![texts(&["한빛분식", "2026-12-05", "23,000"])]));
        let s = paste("한빛분식\t2026-12-05\t23,000\n푸른서점\t12/06\t18,700").unwrap();
        assert_eq!((s.titles.clone(), s.rows.len()), (texts(&["", "", ""]), 2));
        assert_eq!(columns(&s.titles, &s.rows), ["shop", "date", "amount"]);
        assert_eq!(paste("상호,날짜\n한빛,2026-12-05").unwrap().rows, [texts(&["한빛", "2026-12-05"])]);
        for odd in ["", "\t", "\n\n", "a\tb", "\"", "\u{0}\t\u{0}\n"] {
            assert_eq!(key(paste(odd)), "error.file_empty", "{odd:?}");
        }
    }

    #[test]
    fn one_line_too_many_is_told() {
        let mut text = String::from("상호,날짜,금액\n");
        (0..700).for_each(|i| text += &format!("한빛{i},2026-12-05,{i}\n"));
        assert_eq!(read("a.csv", text.as_bytes(), None).unwrap().rows.len(), 501);
    }

    /// `TABLES_FROM` holds files of other programs.
    #[test]
    #[ignore = "reads files given by hand"]
    fn to_look_at() {
        let dir = std::path::PathBuf::from(std::env::var("TABLES_FROM").unwrap());
        std::fs::write(dir.join("made.xlsx"), book()).unwrap();
        for f in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
            println!("{f:?}\n{:?}", read("a", &std::fs::read(&f).unwrap(), None));
        }
    }

    /// Bytes made by a simple random row, and good files with some of their bytes changed.
    #[test]
    fn odd_bytes_do_no_harm() {
        let mut seed = 7u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let book = book();
        for i in 0..400 {
            let long = next() as usize % 300;
            let mut noise: Vec<u8> = (0..long).map(|_| next() as u8).collect();
            let _ = read("a", &noise, None);
            let text = String::from_utf8_lossy(&noise).into_owned();
            let _ = (paste(&text), columns(std::slice::from_ref(&text), &[]));
            let few: String = noise.iter().map(|b| b"0123456789-./,:() T\tamph"[*b as usize % 23] as char).take(12).collect();
            let _ = (date(&few, "es", "2026-12-30"), time(&few), money(&few, i % 8), last4(&few));
            for start in [&b"PK\x03\x04"[..], b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1", b"<table><tr><td rowspan=9999 colspan=99999>"] {
                noise.splice(0..0, start.iter().copied());
                let _ = read("a", &noise, None);
                noise.drain(..start.len());
            }
            let mut changed = book.clone();
            for _ in 0..3 {
                let at = next() as usize % changed.len();
                changed[at] = next() as u8;
            }
            let _ = read("a.xlsx", &changed, None);
        }
    }
}
