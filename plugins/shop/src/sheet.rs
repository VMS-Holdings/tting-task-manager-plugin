//! Tables in files: reading xlsx, xls and csv, and writing xlsx.
use crate::mall;
use calamine::{Data, DataRef, Dimensions, Reader, SheetVisible, Sheets, Xls, XlsError, XlsOptions, XlsxError};
use msoffice_crypto::{Error as Locked, Family, IntegrityPolicy};
use rust_xlsxwriter::{Format, Workbook, XlsxError as WriteError};
use std::io::{self, Cursor, Read};
use std::path::Path;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Table {
    pub head: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

const BAD: &str = "error.bad_file";
const EMPTY: &str = "error.empty_file";
const PASSWORD: &str = "error.file_password";
const BIG: &str = "error.big_file";

/// A small file can claim a table of any size. These hold a year of a busy shop's orders and keep the memory of this computer.
const MAX_FILE: u64 = 100 << 20;
const MAX_UNPACKED: u64 = 512 << 20;
const MAX_CELLS: usize = 5_000_000;

/// Excel locks workbooks that only have a protected structure with this password and opens them without asking.
const EXCEL_DEFAULT: &str = "VelvetSweatshop";

/// The first sheet with a header and rows. `password` opens a locked workbook.
/// Errors are locale keys: `error.file_password` (locked, or the password is wrong), `error.bad_file`, `error.empty_file`, `error.big_file`.
pub fn read(path: &Path, password: Option<&str>) -> Result<Table, String> {
    if std::fs::metadata(path).map_err(|_| BAD)?.len() > MAX_FILE {
        return Err(BIG.into());
    }
    let bytes = std::fs::read(path).map_err(|_| BAD)?;
    Ok(parse(bytes, password)?)
}

/// Shops name files `.xls` whatever is in them, so only the content decides.
fn parse(bytes: Vec<u8>, password: Option<&str>) -> Result<Table, &'static str> {
    if bytes.is_empty() {
        Err(EMPTY)
    } else if bytes.starts_with(b"PK\x03\x04") {
        workbook(bytes)
    } else if bytes.starts_with(b"\xD0\xCF\x11\xE0") {
        workbook(unlock(bytes, password)?)
    } else {
        // Nothing in the file says which country's letters it is in; the right ones give column names that are known.
        let mut best: Option<(usize, Result<Table, &'static str>)> = None;
        for text in texts(&bytes) {
            let t = written(&text);
            let known = t.as_ref().map_or(0, |t| mall::known(&t.head));
            if best.as_ref().is_none_or(|b| known > b.0 || (b.1.is_err() && t.is_ok())) {
                best = Some((known, t));
            }
        }
        best.map_or(Err(BAD), |b| b.1)
    }
}

fn written(text: &str) -> Result<Table, &'static str> {
    if !text.trim_start().starts_with('<') {
        return first_table([csv_grid(text)]);
    }
    let mut tables = html_tables(text)?;
    if tables.is_empty() {
        return Err(BAD);
    }
    // Layout tables around the real one are smaller.
    tables.sort_by_key(|g| std::cmp::Reverse(g.cells.iter().map(Vec::len).sum::<usize>()));
    first_table(tables.into_iter().map(Ok))
}

fn first_table(grids: impl IntoIterator<Item = Result<Grid, &'static str>>) -> Result<Table, &'static str> {
    let mut narrow = None;
    for g in grids {
        let Some(t) = g?.table()? else { continue };
        // A one-column sheet is mostly a guide next to the real one.
        if t.head.len() > 1 {
            return Ok(t);
        }
        narrow.get_or_insert(t);
    }
    narrow.ok_or(EMPTY)
}

fn unlock(bytes: Vec<u8>, password: Option<&str>) -> Result<Vec<u8>, &'static str> {
    let kind = msoffice_crypto::classify(&bytes);
    if !kind.is_encrypted() {
        return Ok(bytes);
    }
    let given = password.filter(|p| !p.is_empty());
    for p in given.into_iter().chain([EXCEL_DEFAULT]) {
        let opened = match kind.family {
            // Other programs write the integrity value differently or not at all; the zip has its own checksums.
            Family::Agile | Family::Standard => {
                msoffice_crypto::decrypt_ooxml_with_policy(&bytes, p, IntegrityPolicy::Skip)
                    .map(|d| d.package)
            }
            _ => msoffice_crypto::decrypt_binary_office(&bytes, p),
        };
        match opened {
            Ok(b) => return Ok(b),
            Err(Locked::WrongPassword) => {}
            Err(_) => return Err(BAD),
        }
    }
    Err(PASSWORD)
}

/// Cells as text, with the merged ranges `(first row, first column, last row, last column)`.
#[derive(Default)]
struct Grid {
    cells: Vec<Vec<String>>,
    merged: Vec<(usize, usize, usize, usize)>,
}

/// What is in the zip, whatever its list of sizes says.
fn fits(bytes: &[u8], max: u64) -> Result<(), &'static str> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| BAD)?;
    let mut left = max;
    for i in 0..zip.len() {
        let part = zip.by_index(i).map_err(|_| BAD)?;
        left -= io::copy(&mut part.take(left), &mut io::sink()).map_err(|_| BAD)?;
        if left == 0 {
            return Err(BIG);
        }
    }
    Ok(())
}

fn workbook(bytes: Vec<u8>) -> Result<Table, &'static str> {
    let mut book = if bytes.starts_with(b"PK") {
        fits(&bytes, MAX_UNPACKED)?;
        calamine::open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(|e| match e {
            calamine::Error::Xlsx(XlsxError::Password) => PASSWORD,
            _ => BAD,
        })?
    } else {
        let mut how = XlsOptions::default();
        how.max_cells = MAX_CELLS * 4;
        Sheets::Xls(Xls::new_with_options(Cursor::new(bytes), how).map_err(|e| match e {
            XlsError::Password => PASSWORD,
            XlsError::CellLimitExceeded { .. } => BIG,
            _ => BAD,
        })?)
    };
    let mut sheets = book.sheets_metadata().to_vec();
    sheets.sort_by_key(|s| s.visible != SheetVisible::Visible);
    let mut failed = false;
    let mut seen = false;
    let found = first_table(sheets.iter().filter_map(|s| match sheet(&mut book, &s.name) {
        Ok(g) => {
            seen = true;
            Some(Ok(g))
        }
        Err(BIG) => Some(Err(BIG)),
        Err(_) => {
            failed = true;
            None
        }
    }));
    if found == Err(EMPTY) && failed && !seen { Err(BAD) } else { found }
}

/// Puts cells where they stand and counts the places that takes.
#[derive(Default)]
struct Builder {
    cells: Vec<Vec<String>>,
    used: usize,
}

impl Builder {
    fn put(&mut self, r: u32, c: u32, d: &Data) -> Result<(), &'static str> {
        let text = cell_text(d);
        if text.is_empty() {
            return Ok(());
        }
        let (r, c) = (r as usize, c as usize);
        if self.cells.len() <= r {
            self.cells.resize(r + 1, vec![]);
        }
        let row = &mut self.cells[r];
        if row.len() <= c {
            self.used += c + 1 - row.len();
            if self.used > MAX_CELLS {
                return Err(BIG);
            }
            row.resize(c + 1, String::new());
        }
        row[c] = text;
        Ok(())
    }
}

fn sheet(book: &mut Sheets<Cursor<Vec<u8>>>, name: &str) -> Result<Grid, &'static str> {
    let mut b = Builder::default();
    match book {
        // Read cell by cell: two cells far apart would make a whole range of the size between them.
        Sheets::Xlsx(x) => {
            let mut cells = x.worksheet_cells_reader(name).map_err(|_| BAD)?;
            while let Some(cell) = cells.next_cell().map_err(|_| BAD)? {
                let (r, c) = cell.get_position();
                b.put(r, c, &from_ref(cell.get_value()))?;
            }
        }
        Sheets::Xlsb(x) => {
            let mut cells = x.worksheet_cells_reader(name).map_err(|_| BAD)?;
            while let Some(cell) = cells.next_cell().map_err(|_| BAD)? {
                let (r, c) = cell.get_position();
                b.put(r, c, &from_ref(cell.get_value()))?;
            }
        }
        _ => {
            let range = book.worksheet_range(name).map_err(|_| BAD)?;
            let (top, left) = range.start().unwrap_or_default();
            for (r, c, d) in range.used_cells() {
                b.put(top + r as u32, left + c as u32, d)?;
            }
        }
    }
    let top = b.cells.iter().position(|r| !r.is_empty()).unwrap_or(0);
    b.cells.drain(..top);
    let merged = merges(book, name)
        .into_iter()
        .filter(|d| d.start.0 as usize >= top)
        .map(|d| (d.start.0 as usize - top, d.start.1 as usize, d.end.0 as usize - top, d.end.1 as usize))
        .collect();
    Ok(Grid { cells: b.cells, merged })
}

fn from_ref(d: &DataRef<'_>) -> Data {
    d.clone().into()
}

fn merges(book: &mut Sheets<Cursor<Vec<u8>>>, name: &str) -> Vec<Dimensions> {
    match book {
        Sheets::Xls(b) => b.merge_cells_by_sheet_name(name).unwrap_or_default(),
        Sheets::Xlsx(b) => b.merge_cells_by_sheet_name(name).unwrap_or_default(),
        Sheets::Xlsb(b) => b.merge_cells_by_sheet_name(name).unwrap_or_default(),
        Sheets::Ods(_) => vec![],
    }
}

fn cell_text(d: &Data) -> String {
    match d {
        Data::Empty | Data::Error(_) => String::new(),
        // `f64` prints without an exponent, so order numbers kept as numbers stay whole.
        Data::Float(f) => f.to_string(),
        Data::DateTime(t) => {
            let Some(at) = t.as_datetime() else {
                return String::new();
            };
            let at = at + chrono::Duration::milliseconds(500);
            if t.is_duration() || t.as_f64() < 1.0 {
                at.format("%H:%M:%S").to_string()
            } else {
                let s = at.format("%Y-%m-%d %H:%M:%S").to_string();
                s.strip_suffix(" 00:00:00").unwrap_or(&s).to_string()
            }
        }
        Data::DateTimeIso(s) => s.replace('T', " "),
        other => other
            .to_string()
            .replace("_x000D_", "")
            .replace("\r\n", "\n")
            .trim()
            .to_string(),
    }
}

/// The text of a file, in every way its letters could be meant: the likeliest first.
fn texts(bytes: &[u8]) -> Vec<String> {
    use encoding_rs::{BIG5, EUC_KR, Encoding, GB18030, SHIFT_JIS, WINDOWS_1252};
    let binary = |c: char| c.is_control() && !matches!(c, '\t' | '\r' | '\n' | '\u{c}');
    let mut out = vec![];
    if let Some((enc, bom)) = Encoding::for_bom(bytes) {
        out.push(enc.decode_without_bom_handling(&bytes[bom..]).0.into_owned());
    } else if let Ok(s) = std::str::from_utf8(bytes) {
        out.push(s.to_string());
    } else {
        let start = String::from_utf8_lossy(&bytes[..bytes.len().min(2048)]).to_lowercase();
        let said = start.split_once("charset=").map(|(_, x)| x.trim_start_matches(['"', '\'']));
        let said = said.and_then(|x| Encoding::for_label(x.split(|c: char| !c.is_ascii_alphanumeric() && !"-_".contains(c)).next()?.as_bytes()));
        let ways = said.into_iter().chain([EUC_KR, SHIFT_JIS, GB18030, BIG5, WINDOWS_1252]);
        out.extend(ways.filter_map(|e| e.decode_without_bom_handling_and_without_replacement(bytes)).map(|t| t.into_owned()));
        if out.is_empty() {
            out.push(EUC_KR.decode_without_bom_handling(bytes).0.into_owned());
        }
    }
    out.retain(|t| !t.contains(binary));
    out
}

/// Undoes `="0123"` and `'0123`, which keep Excel from turning text into a number.
fn plain(s: &str) -> String {
    let s = s.trim();
    let inner = s
        .strip_prefix("=\"")
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| {
            s.strip_prefix('\'')
                .filter(|r| r.chars().all(|c| c.is_ascii_digit() || c == '-') && !r.is_empty())
        });
    inner.unwrap_or(s).trim().replace("\r\n", "\n")
}

fn csv_grid(text: &str) -> Result<Grid, &'static str> {
    let mut quoted = false;
    let mut lines = 0;
    let mut seen = [(b',', 0), (b'\t', 0), (b';', 0)];
    for b in text.bytes() {
        match b {
            b'"' => quoted = !quoted,
            b'\n' if !quoted => lines += 1,
            _ if !quoted => {
                if let Some(d) = seen.iter_mut().find(|d| d.0 == b) {
                    d.1 += 1;
                }
            }
            _ => {}
        }
        if lines == 30 {
            break;
        }
    }
    let most = seen.iter().map(|d| d.1).max().unwrap_or(0);
    let delimiter = seen.iter().find(|d| d.1 == most).map_or(b',', |d| d.0);
    let mut rows = csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(delimiter).from_reader(text.as_bytes());
    let mut cells: Vec<Vec<String>> = vec![];
    let mut used = 0;
    for r in rows.records().filter_map(Result::ok) {
        used += r.len();
        if used > MAX_CELLS {
            return Err(BIG);
        }
        cells.push(r.iter().map(plain).collect());
    }
    Ok(Grid { cells, merged: vec![] })
}

#[derive(Default)]
struct Td {
    text: String,
    down: usize,
    across: usize,
}

/// The tables of an HTML page, which many shops send as an `.xls` file.
fn html_tables(s: &str) -> Result<Vec<Grid>, &'static str> {
    let low = s.to_ascii_lowercase();
    let mut done = vec![];
    let mut open: Vec<Vec<Vec<Td>>> = vec![];
    // Whether text goes into the last cell of each open table.
    let mut inside: Vec<bool> = vec![];
    let mut rest = s;
    while !rest.is_empty() {
        let is_tag = rest.starts_with('<')
            && rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || "/!?".contains(c));
        if !is_tag {
            let next = rest.char_indices().skip(1).find(|(_, c)| *c == '<');
            let end = next.map_or(rest.len(), |(i, _)| i);
            let cell = inside
                .last()
                .filter(|i| **i)
                .and_then(|_| open.last_mut()?.last_mut()?.last_mut());
            if let Some(td) = cell {
                for c in unescape(&rest[..end]).chars() {
                    if !c.is_whitespace() {
                        td.text.push(c);
                    } else if !td.text.ends_with([' ', '\n']) {
                        td.text.push(' ');
                    }
                }
            }
            rest = &rest[end..];
            continue;
        }
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map_or("", |e| &rest[e + 3..]);
            continue;
        }
        let Some(end) = rest.find('>') else { break };
        let tag = rest[1..end].to_ascii_lowercase();
        rest = &rest[end + 1..];
        let name = tag.split(|c: char| c.is_whitespace()).next().unwrap_or("");
        match name.trim_end_matches('/') {
            n @ ("style" | "script") => {
                let close = format!("</{n}");
                rest = low[s.len() - rest.len()..].find(&close).map_or("", |e| &rest[e..]);
            }
            "table" => {
                open.push(vec![]);
                inside.push(false);
            }
            "/table" => {
                inside.pop();
                done.extend(open.pop().map(lay_out).transpose()?);
            }
            "tr" => {
                if let Some(t) = open.last_mut() {
                    t.push(vec![]);
                    inside.pop();
                    inside.push(false);
                }
            }
            "td" | "th" => {
                if let Some(row) = open.last_mut().and_then(|t| t.last_mut()) {
                    row.push(Td {
                        text: String::new(),
                        down: span(&tag, "rowspan"),
                        across: span(&tag, "colspan").min(200),
                    });
                    inside.pop();
                    inside.push(true);
                }
            }
            "/td" | "/th" => {
                if let Some(i) = inside.last_mut() {
                    *i = false;
                }
            }
            "br" => {
                if let Some(td) = open.last_mut().and_then(|t| t.last_mut()?.last_mut()) {
                    td.text.push('\n');
                }
            }
            _ => {}
        }
    }
    for t in open {
        done.push(lay_out(t)?);
    }
    done.retain(|g: &Grid| !g.cells.is_empty());
    Ok(done)
}

fn span(tag: &str, name: &str) -> usize {
    tag.split_once(name)
        .map(|(_, v)| v.trim_start_matches(|c: char| c.is_whitespace() || "=\"'".contains(c)))
        .and_then(|v| v.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok())
        .unwrap_or(1)
        .max(1)
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let known = rest.split_once(';').and_then(|(name, after)| {
            let c = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                _ => {
                    let n = name.strip_prefix('#')?;
                    let code = match n.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16),
                        None => n.parse(),
                    };
                    char::from_u32(code.ok()?)?
                }
            };
            Some((c, after))
        });
        match known {
            Some((c, after)) => {
                out.push(c);
                rest = after;
            }
            None => out.push('&'),
        }
    }
    out + rest
}

fn lay_out(rows: Vec<Vec<Td>>) -> Result<Grid, &'static str> {
    let height = rows.len();
    // The first row in which each column is free again.
    let mut free: Vec<usize> = vec![];
    let mut used = 0;
    let mut g = Grid::default();
    for (r, row) in rows.into_iter().enumerate() {
        let mut cells: Vec<String> = vec![];
        let mut c = 0;
        for td in row {
            while free.get(c).is_some_and(|f| *f > r) {
                c += 1;
            }
            let last = (r + td.down.min(height - r) - 1, c + td.across - 1);
            if free.len() <= last.1 {
                free.resize(last.1 + 1, 0);
            }
            free[c..=last.1].fill(last.0 + 1);
            if last != (r, c) {
                g.merged.push((r, c, last.0, last.1));
            }
            cells.resize(c, String::new());
            cells.push(plain(&td.text));
            c = last.1 + 1;
            used += td.across;
            if used + cells.len() > MAX_CELLS {
                return Err(BIG);
            }
        }
        used += cells.len();
        g.cells.push(cells);
    }
    Ok(g)
}

/// Columns whose value counts once for the merged cells. Repeating it on every row would multiply it.
const COUNTED_ONCE: [&str; 15] = [
    "금액",
    "합계",
    "배송비",
    "운임",
    "수량",
    "가격",
    "결제액",
    "할인",
    "수수료",
    "amount",
    "price",
    "total",
    "fee",
    "qty",
    "quantity",
];

impl Grid {
    fn at(&self, r: usize, c: usize) -> &str {
        self.cells
            .get(r)
            .and_then(|row| row.get(c))
            .map_or("", String::as_str)
    }

    /// Copies the text of cells merged downwards into the rows below, where `keep` allows the column.
    fn fill_down(&mut self, keep: impl Fn(usize) -> bool) {
        let mut left = MAX_CELLS;
        for (top, c, bottom, _) in std::mem::take(&mut self.merged) {
            let text = self.at(top, c).to_string();
            if text.is_empty() || !keep(c) {
                continue;
            }
            for r in top + 1..=bottom.min(self.cells.len().saturating_sub(1)) {
                if left <= c {
                    return;
                }
                left -= c + 1;
                let row = &mut self.cells[r];
                if row.len() <= c {
                    row.resize(c + 1, String::new());
                }
                row[c].clone_from(&text);
            }
        }
    }

    fn table(mut self) -> Result<Option<Table>, &'static str> {
        const LOOK: usize = 30;
        let mut top = Grid {
            cells: self.cells.iter().take(LOOK).cloned().collect(),
            merged: self.merged.iter().filter(|m| m.0 < LOOK).copied().collect(),
        };
        let merged = top.merged.clone();
        top.fill_down(|_| true);
        let scores: Vec<i64> = top
            .cells
            .iter()
            .map(|r| r.iter().map(|c| label(c)).sum())
            .collect();
        let best = scores.iter().copied().max().unwrap_or(0);
        let Some(mut h) = scores.iter().position(|s| *s > 0 && s * 4 > best * 3) else {
            return Ok(None);
        };
        // A header of two rows: the group names are above, the column names below.
        while let Some(m) = merged
            .iter()
            .find(|m| m.0 <= h && m.2 > h && label(top.at(m.0, m.1)) > 0)
        {
            h = m.2.min(top.cells.len() - 1);
            if h != m.2 {
                break;
            }
        }
        let mut head = top.cells[h].clone();
        let mut body = Grid {
            cells: self.cells.split_off(h + 1),
            merged: self
                .merged
                .iter()
                .filter(|m| m.0 > h)
                .map(|m| (m.0 - h - 1, m.1, m.2 - h - 1, m.3))
                .collect(),
        };
        body.fill_down(|c| {
            let name = head.get(c).map(|s| s.to_lowercase()).unwrap_or_default();
            !COUNTED_ONCE.iter().any(|w| name.contains(w))
        });
        let mut rows = body.cells;
        rows.retain(|r| r.iter().any(|c| !c.is_empty()));
        if rows.is_empty() {
            return Ok(None);
        }
        // A column without a name is one nobody can ask for.
        let width = head.iter().rposition(|c| !c.is_empty()).map_or(0, |i| i + 1);
        if rows.len().saturating_mul(width) > MAX_CELLS {
            return Err(BIG);
        }
        for r in rows.iter_mut().chain([&mut head]) {
            r.resize(width, String::new());
        }
        Ok(Some(Table { head, rows }))
    }
}

/// How much a cell looks like a column name: names count for it, numbers and dates against it.
fn label(s: &str) -> i64 {
    if s.is_empty() {
        0
    } else if !s.chars().any(char::is_alphabetic) {
        -1
    } else {
        i64::from(s.chars().count() <= 40 && !s.contains(':'))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Text(String),
    Number(f64),
}

/// One sheet with a bold header. Numbers stay numbers; everything else is text, so long numbers keep their digits.
/// Errors: `error.cell_too_long` when a text is over Excel's 32,767 characters, `error.write_file`.
pub fn write(path: &Path, sheet: &str, head: &[String], rows: &[Vec<Cell>]) -> Result<(), String> {
    save(path, sheet, head, rows).map_err(|e| match e {
        WriteError::MaxStringLengthExceeded => "error.cell_too_long".into(),
        _ => "error.write_file".into(),
    })
}

fn save(path: &Path, name: &str, head: &[String], rows: &[Vec<Cell>]) -> Result<(), WriteError> {
    let bold = Format::new().set_bold().set_num_format("@");
    let text = Format::new().set_num_format("@");
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    if !name.is_empty() {
        sheet.set_name(name)?;
    }
    let mut widths = vec![
        0;
        rows.iter()
            .map(Vec::len)
            .chain([head.len()])
            .max()
            .unwrap_or(0)
    ];
    for (c, h) in (0u16..).zip(head) {
        sheet.write_string_with_format(0, c, h, &bold)?;
        widths[usize::from(c)] = width(h) + 1;
    }
    for (r, row) in (1u32..).zip(rows) {
        for (c, cell) in (0u16..).zip(row) {
            let w = &mut widths[usize::from(c)];
            match cell {
                Cell::Text(s) => {
                    sheet.write_string_with_format(r, c, s, &text)?;
                    *w = width(s).max(*w);
                }
                Cell::Number(n) => {
                    sheet.write_number(r, c, *n)?;
                    *w = n.to_string().len().max(*w);
                }
            }
        }
    }
    for (c, w) in (0u16..).zip(widths) {
        sheet.set_column_width(c, (w.clamp(6, 58) + 2) as f64)?;
    }
    sheet.set_freeze_panes(1, 0)?;
    book.save(path)
}

/// Hangul, kana and Chinese characters take two columns.
fn width(s: &str) -> usize {
    let line = |l: &str| l.chars().map(|c| if c >= '\u{1100}' { 2 } else { 1 }).sum();
    s.lines().map(line).max().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// Writes with `write`, gives back the bytes.
    fn made(head: &[&str], rows: &[Vec<Cell>]) -> Vec<u8> {
        let dir = std::env::temp_dir().join(format!("shop-sheet-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.xlsx");
        write(&file, "발송처리", &strings(head), rows).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        bytes
    }

    fn text(s: &str) -> Cell {
        Cell::Text(s.into())
    }

    fn small() -> Vec<u8> {
        made(
            &["주문번호", "수취인명"],
            &[vec![text("2026122612345678"), text("홍길동")]],
        )
    }

    fn table(head: &[&str], rows: &[&[&str]]) -> Table {
        Table {
            head: strings(head),
            rows: rows.iter().map(|r| strings(r)).collect(),
        }
    }

    #[test]
    fn writes_and_reads_back() {
        let bytes = made(
            &["상품주문번호", "수량", "메모"],
            &[
                vec![text("2026122612345678901"), Cell::Number(2.0), text("=1+1")],
                vec![
                    text("0012"),
                    Cell::Number(14200.5),
                    text("+82 10-0000-1234"),
                ],
                vec![
                    text("-3"),
                    Cell::Number(2026122612345678.0),
                    text("@이름\n둘째 줄"),
                ],
            ],
        );
        let want = table(
            &["상품주문번호", "수량", "메모"],
            &[
                &["2026122612345678901", "2", "=1+1"],
                &["0012", "14200.5", "+82 10-0000-1234"],
                &["-3", "2026122612345678", "@이름\n둘째 줄"],
            ],
        );
        assert_eq!(parse(bytes.clone(), None), Ok(want));
        let mut book = calamine::open_workbook_auto_from_rs(Cursor::new(bytes)).unwrap();
        assert_eq!(book.sheet_names(), ["발송처리"]);
        assert!(book.worksheet_formula("발송처리").unwrap().is_empty());
    }

    #[test]
    fn says_why_it_cannot_write() {
        let file = std::env::temp_dir().join(format!("shop-{}.xlsx", uuid::Uuid::now_v7()));
        let long = [vec![text(&"가".repeat(32_768))]];
        assert_eq!(
            write(&file, "a", &[], &long),
            Err("error.cell_too_long".into())
        );
        assert_eq!(
            write(&file.join("no/such"), "a", &[], &[]),
            Err("error.write_file".into())
        );
        assert!(!file.exists());
    }

    #[test]
    fn opens_locked_workbooks() {
        use msoffice_crypto::{EncryptParams, HashAlgorithm};
        let plain = small();
        let old = EncryptParams {
            hash: HashAlgorithm::Sha1,
            key_data_key_bits: 128,
            password_key_bits: 128,
            ..EncryptParams::default()
        };
        for locked in [
            msoffice_crypto::encrypt_ooxml(&plain, "1234").unwrap(),
            msoffice_crypto::encrypt_ooxml_with_params(&plain, "1234", old).unwrap(),
            msoffice_crypto::encrypt_ooxml_standard(&plain, "1234").unwrap(),
        ] {
            assert_eq!(
                parse(locked.clone(), Some("1234")).unwrap().rows[0][1],
                "홍길동"
            );
            assert_eq!(parse(locked.clone(), Some("1235")), Err(PASSWORD));
            assert_eq!(parse(locked.clone(), Some("")), Err(PASSWORD));
            assert_eq!(parse(locked, None), Err(PASSWORD));
        }
        let silent = msoffice_crypto::encrypt_ooxml(&plain, EXCEL_DEFAULT).unwrap();
        assert_eq!(parse(silent, None).unwrap().rows.len(), 1);
        assert_eq!(parse(plain, Some("1234")).unwrap().rows.len(), 1);
    }

    #[test]
    fn finds_the_header_under_a_guide() {
        let mut book = Workbook::new();
        let guide = book.add_worksheet().set_name("작성 안내").unwrap();
        guide.write(0, 0, "안내").unwrap();
        guide.write(1, 0, "이 파일을 올리세요").unwrap();
        let hidden = book.add_worksheet().set_name("코드").unwrap();
        hidden.write_row(0, 0, ["코드", "이름"]).unwrap();
        hidden.write_row(1, 0, ["CH1", "택배"]).unwrap();
        hidden.set_hidden(true);
        let s = book.add_worksheet().set_name("발주발송관리").unwrap();
        let center = Format::new();
        let long = "◈ 다운로드 받은 파일로 '엑셀 일괄발송' 처리하는 방법 : 첫 줄을 지우고 저장한 뒤 올려 주세요.";
        s.merge_range(0, 0, 0, 4, long, &center).unwrap();
        s.write_row(
            1,
            0,
            ["상품주문번호", "주문번호", "상품명", "수량", "결제일"],
        )
        .unwrap();
        s.write_row(3, 0, ["2026122600000011", "2026122600000001", "머그컵"])
            .unwrap();
        s.write(3, 3, 2).unwrap();
        let when = rust_xlsxwriter::ExcelDateTime::parse_from_str("2026-12-26 10:41:02").unwrap();
        let date = Format::new().set_num_format("yyyy-mm-dd hh:mm:ss");
        s.write_with_format(3, 4, &when, &date).unwrap();
        s.write_blank(6, 6, &date).unwrap();
        let t = parse(book.save_to_buffer().unwrap(), None).unwrap();
        let want = table(
            &["상품주문번호", "주문번호", "상품명", "수량", "결제일"],
            &[&[
                "2026122600000011",
                "2026122600000001",
                "머그컵",
                "2",
                "2026-12-26 10:41:02",
            ]],
        );
        assert_eq!(t, want);
    }

    #[test]
    fn spreads_merged_cells() {
        let mut book = Workbook::new();
        let s = book.add_worksheet();
        let f = Format::new();
        s.merge_range(0, 0, 1, 0, "주문번호", &f).unwrap();
        s.merge_range(0, 1, 0, 2, "상품", &f).unwrap();
        s.merge_range(0, 3, 1, 3, "수취인명", &f).unwrap();
        s.merge_range(0, 4, 1, 4, "결제금액", &f).unwrap();
        s.merge_range(0, 5, 1, 5, "우편번호", &f).unwrap();
        s.merge_range(0, 6, 1, 6, "주소", &f).unwrap();
        s.write_row(1, 1, ["상품명", "수량"]).unwrap();
        s.merge_range(2, 0, 3, 0, "A-1", &f).unwrap();
        s.merge_range(2, 3, 3, 3, "홍길동", &f).unwrap();
        s.merge_range(2, 4, 3, 4, "30000", &f).unwrap();
        s.write_row(2, 1, ["머그컵", "1"]).unwrap();
        s.write_row(3, 1, ["접시", "2"]).unwrap();
        s.write_row(4, 0, ["A-2", "컵", "1", "김영희", "9000", "01234", "서울"])
            .unwrap();
        let t = parse(book.save_to_buffer().unwrap(), None).unwrap();
        let want = table(
            &[
                "주문번호",
                "상품명",
                "수량",
                "수취인명",
                "결제금액",
                "우편번호",
                "주소",
            ],
            &[
                &["A-1", "머그컵", "1", "홍길동", "30000", "", ""],
                &["A-1", "접시", "2", "홍길동", "", "", ""],
                &["A-2", "컵", "1", "김영희", "9000", "01234", "서울"],
            ],
        );
        assert_eq!(t, want);
    }

    #[test]
    fn reads_text_files() {
        let want = table(
            &["주문번호", "수취인명", "주소"],
            &[
                &["0012", "홍길동", "서울시 중구, 1층"],
                &["13", "김영희", ""],
            ],
        );
        let csv = "주문번호,수취인명,주소\r\n=\"0012\",홍길동,\"서울시 중구, 1층\"\r\n,,\r\n'13,김영희\r\n";
        let tsv = "주문번호\t수취인명\t주소\n0012\t홍길동\t서울시 중구, 1층\n13\t김영희\n";
        let cp949 = encoding_rs::EUC_KR.encode(csv).0.into_owned();
        let bom = [b"\xEF\xBB\xBF", csv.as_bytes()].concat();
        let utf16: Vec<u8> = "\u{feff}"
            .chars()
            .chain(tsv.chars())
            .flat_map(|c| (c as u16).to_le_bytes())
            .collect();
        for bytes in [csv.into(), cp949, bom, tsv.into(), utf16] {
            assert_eq!(parse(bytes, None).as_ref(), Ok(&want));
        }
    }

    #[test]
    fn reads_html_named_xls() {
        let page = "<html><head><meta charset=euc-kr><style>td > a {mso-number-format:'\\@'}</style></head>
            <body><!-- <table><tr><td>x</td></tr></table> --><table><tr><td>주문 목록</td></tr></table>
            <TABLE border=1><tr><th>주문번호</th><th>상품명</th><th>수량</th><th>수령인</th></tr>
            <tr><td rowspan=\"2\">2026-0001</td><td>머그컵 &amp; 접시<br>흰색</td><td>1</td>
            <td rowspan='2'>홍길동&nbsp;</td></tr><tr><td>컵 &#40;대&#x29;</td><td> 3 </td></tr>
            <tr><td colspan=2>2026-0002</td><td>4</td><td>김영희</td></tr></TABLE></body></html>";
        let want = table(
            &["주문번호", "상품명", "수량", "수령인"],
            &[
                &["2026-0001", "머그컵 & 접시\n흰색", "1", "홍길동"],
                &["2026-0001", "컵 (대)", "3", "홍길동"],
                &["2026-0002", "", "4", "김영희"],
            ],
        );
        let cp949 = encoding_rs::EUC_KR.encode(page).0.into_owned();
        assert_eq!(parse(cp949, None).as_ref(), Ok(&want));
        assert_eq!(parse(page.into(), None), Ok(want));
    }

    /// A workbook of Excel 97-2003 with one sheet, as the records of [MS-XLS].
    fn old_xls() -> Vec<u8> {
        let rec = |id: u16, data: &[u8]| {
            [
                &id.to_le_bytes()[..],
                &(data.len() as u16).to_le_bytes(),
                data,
            ]
            .concat()
        };
        let label = |r: u16, c: u16, s: &str| {
            let mut d: Vec<u8> = [r, c, 0].iter().flat_map(|n| n.to_le_bytes()).collect();
            d.extend((s.encode_utf16().count() as u16).to_le_bytes());
            d.push(1);
            d.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
            rec(0x0204, &d)
        };
        let number = |r: u16, c: u16, n: f64| {
            let mut d: Vec<u8> = [r, c, 0].iter().flat_map(|n| n.to_le_bytes()).collect();
            d.extend(n.to_le_bytes());
            rec(0x0203, &d)
        };
        let bof = |kind: u16| {
            let mut d: Vec<u8> = [0x0600, kind, 0x0DBB, 0x07CC]
                .iter()
                .flat_map(|n| n.to_le_bytes())
                .collect();
            d.extend([0; 8]);
            rec(0x0809, &d)
        };
        let end = rec(0x000A, &[]);
        let sheet = [
            bof(0x0010),
            label(0, 0, "주문번호"),
            label(0, 1, "운송장번호"),
            label(1, 0, "A-1"),
            number(1, 1, 688_012_345_678.0),
            number(2, 1, 688_012_345_679.0),
            rec(0x00E5, &[1, 0, 1, 0, 2, 0, 0, 0, 0, 0]),
            end.clone(),
        ]
        .concat();
        let start = bof(5).len() + 4 + 8 + 2 + end.len();
        let mut bound = (start as u32).to_le_bytes().to_vec();
        bound.extend([0, 0, 2, 0, b'S', b'1']);
        let book = [bof(5), rec(0x0085, &bound), end, sheet].concat();
        let mut file = cfb::CompoundFile::create(Cursor::new(vec![])).unwrap();
        file.create_stream("/Workbook")
            .unwrap()
            .write_all(&book)
            .unwrap();
        file.flush().unwrap();
        file.into_inner().into_inner()
    }

    #[test]
    fn reads_old_xls() {
        let want = table(
            &["주문번호", "운송장번호"],
            &[&["A-1", "688012345678"], &["A-1", "688012345679"]],
        );
        assert_eq!(parse(old_xls(), None), Ok(want));
    }

    #[test]
    fn reads_the_letters_of_each_country() {
        let ja = "注文番号,商品名,数量,お届け先名\nR-1,マグカップ,2,山田\n";
        let zh = "订单号,商品名称,数量,收件人\nR-1,杯子,2,王芳\n";
        let fr = "N° de commande;Nom du produit;Quantité;Destinataire\nR-1;Théière;2;Zoé\n";
        for (text, enc) in [(ja, encoding_rs::SHIFT_JIS), (zh, encoding_rs::GB18030), (fr, encoding_rs::WINDOWS_1252)] {
            let t = parse(enc.encode(text).0.into_owned(), None).unwrap();
            assert_eq!(t, parse(text.into(), None).unwrap(), "{}", enc.name());
        }
        let page = "<html><head><meta charset=\"Shift_JIS\"></head><table><tr><td>品</td><td>色</td></tr><tr><td>皿</td><td>白</td></tr></table>";
        let t = parse(encoding_rs::SHIFT_JIS.encode(page).0.into_owned(), None).unwrap();
        assert_eq!(t.head, ["品", "色"]);
    }

    #[test]
    fn a_small_file_cannot_ask_for_all_the_memory() {
        let mut book = Workbook::new();
        let s = book.add_worksheet();
        s.write_row(0, 0, ["주문번호", "상품명"]).unwrap();
        s.write_row(1, 0, ["A-1", "컵"]).unwrap();
        s.write(1_048_575, 16_383, "x").unwrap();
        let t = parse(book.save_to_buffer().unwrap(), None).unwrap();
        assert_eq!((t.head.len(), t.rows[0][0].as_str()), (2, "A-1"));

        let mut book = Workbook::new();
        let s = book.add_worksheet();
        s.write_row(0, 0, ["주문번호", "상품명"]).unwrap();
        for r in 1..2000 {
            s.write(r, 16_383, "x").unwrap();
        }
        assert_eq!(parse(book.save_to_buffer().unwrap(), None), Err(BIG));

        let tall = "<tr><td rowspan=60000 colspan=200>가</td></tr>".repeat(20_000);
        assert_eq!(parse(format!("<table>{tall}</table>").into(), None), Err(BIG));
        let bomb = "<script></script>".repeat(100_000);
        assert_eq!(parse(format!("<html>{bomb}").into(), None), Err(BAD));

        let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
        zip.start_file("xl/sharedStrings.xml", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(&vec![b' '; 1 << 20]).unwrap();
        let packed = zip.finish().unwrap().into_inner();
        assert!(packed.len() < 1 << 12);
        assert_eq!((fits(&packed, 1 << 21), fits(&packed, 1 << 19)), (Ok(()), Err(BIG)));
    }

    #[test]
    fn refuses_what_is_not_a_table() {
        assert_eq!(parse(vec![], None), Err(EMPTY));
        assert_eq!(
            parse(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec(), None),
            Err(BAD)
        );
        assert_eq!(parse(b"PK\x03\x04 cut short".to_vec(), None), Err(BAD));
        assert_eq!(
            parse(b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1".to_vec(), None),
            Err(BAD)
        );
        assert_eq!(
            parse(b"<html><body>log in</body></html>".to_vec(), None),
            Err(BAD)
        );
        assert_eq!(parse("주문번호,상품명\n".into(), None), Err(EMPTY));
        assert_eq!(parse(made(&["주문번호", "상품명"], &[]), None), Err(EMPTY));
        assert_eq!(read(Path::new("/no/such/file.xlsx"), None), Err(BAD.into()));
    }
}
