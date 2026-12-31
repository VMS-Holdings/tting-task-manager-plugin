//! A file a person chose, or a table they pasted, as rows of text. Whatever is in it, this ends with rows or with one of the
//! errors `error.*`.
use crate::store::clip;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use calamine::{Data, DataRef, Dimensions, ExcelDateTime, Reader, Xls, XlsError, Xlsx, XlsxError};
use plugin_kit::rpc::{Fault, Out, user};
use plugin_kit::serde_json::Value;
use std::fs::{self, File};
use std::io::{Cursor, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

pub const BYTES: usize = 10 * 1024 * 1024;
/// Lines of a bank file in one go.
pub const LINES: usize = 20_000;
/// Titles and sums around them.
const ROWS: usize = LINES + 60;
const COLUMNS: usize = 200;
const CELL: usize = 2_000;
/// One long text can stand in very many cells of a small file, so what is kept has a limit of its own.
const KEPT: usize = 48 * 1024 * 1024;
const UNPACKED: u64 = 200 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// Its place in the file, from 0.
    pub at: usize,
    pub cells: Vec<String>,
}

/// The rows of one sheet that hold anything.
#[derive(Debug, Default)]
pub struct Sheet {
    pub name: String,
    pub rows: Vec<Row>,
    /// Merged cells: first row, first column, last row, last column, by place in the file.
    pub merged: Vec<[usize; 4]>,
}

pub enum Source {
    Sheets(Box<Book>),
    /// Read as it stands: it may be a table or a letter.
    Text(String),
}

pub enum Book {
    Xlsx(Xlsx<Cursor<Vec<u8>>>),
    Xls(Xls<Cursor<Vec<u8>>>),
}

fn unknown() -> Fault {
    user("error.unknown_file")
}

/// The bytes of `F` in contract.md: `{name, base64}`, `{name, path}` or `{text}`. `data` is the only folder a path may lead to.
fn bytes(f: &Value, data: &Path) -> Out<Vec<u8>> {
    if let Some(text) = f["text"].as_str() {
        return if text.len() > BYTES { Err(user("error.too_big")) } else { Ok(text.as_bytes().to_vec()) };
    }
    if let Some(b) = f["base64"].as_str() {
        if b.len() > BYTES / 3 * 4 + 8 {
            return Err(user("error.too_big"));
        }
        let out = STANDARD.decode(b.trim()).map_err(|_| unknown())?;
        return if out.len() > BYTES { Err(user("error.too_big")) } else { Ok(out) };
    }
    let path = f["path"].as_str().ok_or_else(|| user("error.nothing"))?;
    let home = fs::canonicalize(data).map_err(|_| unknown())?;
    // Follows links, so one that leads out of the folder is seen as what it leads to.
    let path = fs::canonicalize(home.join(path)).map_err(|_| unknown())?;
    if !path.starts_with(&home) {
        return Err(unknown());
    }
    let about = fs::metadata(&path).map_err(|_| unknown())?;
    if !about.is_file() {
        return Err(unknown());
    }
    if about.len() > BYTES as u64 {
        return Err(user("error.too_big"));
    }
    let mut out = Vec::with_capacity(about.len() as usize);
    File::open(&path).and_then(|f| f.take(BYTES as u64 + 1).read_to_end(&mut out)).map_err(|_| unknown())?;
    if out.len() > BYTES { Err(user("error.too_big")) } else { Ok(out) }
}

/// What the files in a zip say they hold unpacked. None when it is no whole zip.
fn unpacked(zip: &[u8]) -> Option<u64> {
    let u16_at = |at: usize| zip.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |at: usize| zip.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let tail = zip.len().saturating_sub(22 + 65_535);
    let end = tail + zip[tail..].windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let (count, mut at) = (u16_at(end + 10)?, u32_at(end + 16)? as usize);
    let mut sum = 0u64;
    for _ in 0..count {
        if u32_at(at)? != 0x0201_4b50 {
            return None;
        }
        sum += u64::from(u32_at(at + 24)?);
        at += 46 + usize::from(u16_at(at + 28)?) + usize::from(u16_at(at + 30)?) + usize::from(u16_at(at + 32)?);
    }
    Some(sum)
}

/// The libraries that read spreadsheets are given files from anywhere: a panic in one is a file that cannot be read.
fn guard<T>(work: impl FnOnce() -> Out<T>) -> Out<T> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err(unknown()))
}

pub fn open(f: &Value, data: &Path) -> Out<Source> {
    let raw = bytes(f, data)?;
    if raw.iter().all(u8::is_ascii_whitespace) {
        return Err(user("error.nothing"));
    }
    if raw.starts_with(b"PK\x03\x04") {
        if unpacked(&raw).ok_or_else(unknown)? > UNPACKED {
            return Err(user("error.too_big"));
        }
        return guard(|| match Xlsx::new(Cursor::new(raw)) {
            Ok(x) => Ok(Source::Sheets(Box::new(Book::Xlsx(x)))),
            Err(XlsxError::Password) => Err(user("error.locked_file")),
            Err(_) => Err(unknown()),
        });
    }
    if raw.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return guard(|| {
            // An .xlsx with a password is packed like an old .xls.
            if let Err(XlsxError::Password) = Xlsx::new(Cursor::new(raw.clone())) {
                return Err(user("error.locked_file"));
            }
            match Xls::new(Cursor::new(raw)) {
                Ok(x) => Ok(Source::Sheets(Box::new(Book::Xls(x)))),
                Err(XlsError::Password) => Err(user("error.locked_file")),
                Err(_) => Err(unknown()),
            }
        });
    }
    decode(&raw).map(Source::Text)
}

/// UTF-8, what a byte order mark says, or CP949.
fn decode(raw: &[u8]) -> Out<String> {
    if let Some((encoding, mark)) = encoding_rs::Encoding::for_bom(raw) {
        return Ok(encoding.decode_without_bom_handling(&raw[mark..]).0.into_owned());
    }
    if raw.starts_with(b"%PDF") || raw.contains(&0) {
        return Err(unknown());
    }
    let text = match std::str::from_utf8(raw) {
        Ok(t) => t.to_string(),
        Err(_) => match encoding_rs::EUC_KR.decode_without_bom_handling_and_without_replacement(raw) {
            Some(t) => t.into_owned(),
            None => return Err(unknown()),
        },
    };
    // Some banks give a web page the ending .xls.
    if text.trim_start().starts_with('<') { Err(unknown()) } else { Ok(text) }
}

// ---------- text ----------

fn delimiter(text: &str) -> char {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).take(40).collect();
    // Amounts have commas of their own, so a comma is only the last guess.
    ['\t', ';'].into_iter().find(|d| lines.iter().filter(|l| l.contains(*d)).count() * 2 >= lines.len().max(1)).unwrap_or(',')
}

struct Rows {
    rows: Vec<Row>,
    kept: usize,
}

impl Rows {
    fn push(&mut self, at: usize, mut cells: Vec<String>) -> Out<()> {
        while cells.last().is_some_and(String::is_empty) {
            cells.pop();
        }
        if cells.is_empty() {
            return Ok(());
        }
        if self.rows.len() >= ROWS {
            return Err(user("error.too_many"));
        }
        self.kept += cells.iter().map(|c| c.len() + 24).sum::<usize>();
        if self.kept > KEPT {
            return Err(user("error.too_big"));
        }
        self.rows.push(Row { at, cells });
        Ok(())
    }
}

fn split(text: &str, quotes: bool) -> Out<Option<Vec<Row>>> {
    let by = delimiter(text);
    let mut out = Rows { rows: vec![], kept: 0 };
    let (mut cells, mut cell, mut quoted, mut at) = (vec![], String::new(), false, 0);
    let mut chars = text.chars().peekable();
    let end_cell = |cells: &mut Vec<String>, cell: &mut String| {
        if cells.len() < COLUMNS {
            cells.push(clip(cell.trim(), CELL));
        }
        cell.clear();
    };
    while let Some(ch) = chars.next() {
        if quoted {
            match ch {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    cell.push('"');
                }
                '"' => quoted = false,
                _ => cell.push(ch),
            }
        } else if ch == '"' && quotes && cell.trim().is_empty() {
            cell.clear();
            quoted = true;
        } else if ch == by {
            end_cell(&mut cells, &mut cell);
        } else if ch == '\n' || ch == '\r' {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            end_cell(&mut cells, &mut cell);
            out.push(at, std::mem::take(&mut cells))?;
            at += 1;
        } else {
            cell.push(ch);
        }
    }
    if quoted {
        return Ok(None);
    }
    end_cell(&mut cells, &mut cell);
    out.push(at, cells)?;
    Ok(Some(out.rows))
}

/// The rows of a text. A quote that never ends is a character like any other.
pub fn rows_of(text: &str) -> Out<Vec<Row>> {
    match split(text, true) {
        Ok(Some(rows)) => Ok(rows),
        Err(e) if text.matches('"').count().is_multiple_of(2) => Err(e),
        _ => Ok(split(text, false)?.unwrap_or_default()),
    }
}

// ---------- spreadsheets ----------

fn moment(d: &ExcelDateTime) -> String {
    if !d.is_datetime() || (0.0..1.0).contains(&d.as_f64()) {
        let s = (d.as_f64().rem_euclid(1.0) * 86_400.0).round() as i64 % 86_400;
        return format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
    }
    match d.as_datetime() {
        Some(t) => t.format("%Y-%m-%d %H:%M:%S").to_string().trim_end_matches(" 00:00:00").to_string(),
        None => d.as_f64().to_string(),
    }
}

fn number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 9e15 { (n as i64).to_string() } else { n.to_string() }
}

fn cell(v: &DataRef) -> String {
    match v {
        DataRef::Int(n) => n.to_string(),
        DataRef::Float(n) => number(*n),
        DataRef::String(s) | DataRef::DateTimeIso(s) | DataRef::DurationIso(s) => clip(s.trim(), CELL),
        DataRef::SharedString(s) => clip(s.trim(), CELL),
        DataRef::DateTime(d) => moment(d),
        DataRef::Bool(_) | DataRef::Error(_) | DataRef::Empty => String::new(),
    }
}

fn plain(v: &Data) -> String {
    match v {
        Data::Int(n) => n.to_string(),
        Data::Float(n) => number(*n),
        Data::String(s) | Data::DateTimeIso(s) | Data::DurationIso(s) => clip(s.trim(), CELL),
        Data::DateTime(d) => moment(d),
        Data::Bool(_) | Data::Error(_) | Data::Empty => String::new(),
    }
}

fn boxes(found: Vec<Dimensions>) -> Vec<[usize; 4]> {
    found.iter().map(|d| [d.start.0 as usize, d.start.1 as usize, d.end.0 as usize, d.end.1 as usize]).collect()
}

impl Book {
    pub fn names(&self) -> Vec<String> {
        match self {
            Book::Xlsx(x) => x.sheet_names(),
            Book::Xls(x) => x.sheet_names(),
        }
    }

    pub fn sheet(&mut self, name: &str) -> Out<Sheet> {
        guard(|| {
            let mut out = Rows { rows: vec![], kept: 0 };
            let merged = match self {
                Book::Xlsx(x) => {
                    let merged = x.merge_cells_by_sheet_name(name).map(boxes).unwrap_or_default();
                    let mut cells = x.worksheet_cells_reader(name).map_err(|_| unknown())?;
                    let (mut at, mut row) = (0, vec![]);
                    // Read one by one, so that a small file which unpacks into millions of rows stops at the limit.
                    while let Some(found) = cells.next_cell().map_err(|_| unknown())? {
                        let (r, col) = found.get_position();
                        if r as usize != at {
                            out.push(at, std::mem::take(&mut row))?;
                            at = r as usize;
                        }
                        let text = cell(found.get_value());
                        if (col as usize) < COLUMNS && !text.is_empty() {
                            row.resize(row.len().max(col as usize + 1), String::new());
                            row[col as usize] = text;
                        }
                    }
                    out.push(at, row)?;
                    merged
                }
                Book::Xls(x) => {
                    let merged = x.merge_cells_by_sheet_name(name).map(boxes).unwrap_or_default();
                    let range = x.worksheet_range(name).map_err(|_| unknown())?;
                    let (top, left) = range.start().map_or((0, 0), |s| (s.0 as usize, s.1 as usize));
                    for (n, r) in range.rows().enumerate() {
                        let cells = std::iter::repeat_n(String::new(), left).chain(r.iter().map(plain)).take(COLUMNS).collect();
                        out.push(top + n, cells)?;
                    }
                    merged
                }
            };
            Ok(Sheet { name: name.into(), rows: out.rows, merged })
        })
    }
}

/// Every sheet's name, and the one that was asked for or else the first that `fits`, or the first with anything in it.
pub fn pick(source: Source, asked: Option<&str>, fits: impl Fn(&Sheet) -> bool) -> Out<(Vec<String>, Sheet)> {
    let empty = |s: &Sheet| s.rows.is_empty();
    let (names, sheet) = match source {
        Source::Text(t) => (vec![String::new()], Sheet { rows: rows_of(&t)?, ..Sheet::default() }),
        Source::Sheets(mut book) => {
            let names = book.names();
            if let Some(name) = asked.filter(|a| names.iter().any(|n| n == a)) {
                let sheet = book.sheet(name)?;
                (names, sheet)
            } else {
                let (mut first, mut found) = (None, None);
                for name in names.iter().take(20) {
                    let Ok(sheet) = book.sheet(name) else { continue };
                    if fits(&sheet) {
                        found = Some(sheet);
                        break;
                    }
                    if first.is_none() && !empty(&sheet) {
                        first = Some(sheet);
                    }
                }
                let sheet = match found.or(first) {
                    Some(s) => s,
                    // Says why the first one could not be read, such as too many rows.
                    None => book.sheet(names.first().ok_or_else(unknown)?)?,
                };
                (names, sheet)
            }
        }
    };
    if empty(&sheet) { Err(user("error.no_table")) } else { Ok((names, sheet)) }
}
