//! Reads a table out of a file or a pasted text. A file is known by what is in it, not by its name, and one that is broken is
//! answered with an error.
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use calamine::{Data, DataRef, ExcelDateTime, Reader, Xls, XlsError, Xlsx, XlsxError, open_workbook_from_rs};
use plugin_kit::rpc::{Out, lock, user};
use plugin_kit::serde_json::Value;
use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const BIG: usize = 10 * 1024 * 1024;
/// Rows of data in one table.
pub const ROWS: usize = 10_000;
/// The head of a table is looked for in this many first rows.
pub const HEAD: usize = 20;
const COLUMNS: usize = 100;
/// What an xlsx may unpack to.
const UNPACKED: u64 = 400 * 1024 * 1024;
const KEPT_FOR: Duration = Duration::from_secs(30 * 60);
const KEPT: usize = 4;

pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<String>>,
    /// There were more rows than can be read.
    pub long: bool,
}

/// Tables that were read and not saved yet. Only in memory: the file itself is never kept.
#[derive(Default)]
pub struct Files(Mutex<HashMap<String, Kept>>);
type Kept = (Instant, Arc<Vec<Sheet>>);

impl Files {
    pub fn put(&self, sheets: Vec<Sheet>) -> (String, Arc<Vec<Sheet>>) {
        let mut all = lock(&self.0);
        all.retain(|_, (at, _)| at.elapsed() < KEPT_FOR);
        while all.len() >= KEPT {
            let Some(oldest) = all.iter().min_by_key(|(_, (at, _))| *at).map(|(k, _)| k.clone()) else { break };
            all.remove(&oldest);
        }
        let (token, sheets) = (plugin_kit::unique(), Arc::new(sheets));
        all.insert(token.clone(), (Instant::now(), sheets.clone()));
        (token, sheets)
    }

    pub fn get(&self, token: &str) -> Out<Arc<Vec<Sheet>>> {
        lock(&self.0).get(token).filter(|(at, _)| at.elapsed() < KEPT_FOR).map(|(_, s)| s.clone()).ok_or_else(|| user("error.file_gone"))
    }
}

/// Takes a file the app put into the plugin's folder when it was dropped there. The copy does not stay.
fn take(data: &Path, path: &str) -> Out<Vec<u8>> {
    let bad = |_| user("error.file_type");
    let data = data.canonicalize().map_err(bad)?;
    let file = data.join(path).canonicalize().map_err(bad)?;
    if !file.starts_with(&data) || !file.is_file() || file.extension().is_some_and(|e| e.to_string_lossy().starts_with("sqlite")) {
        return Err(user("error.file_type"));
    }
    let big = std::fs::metadata(&file).is_ok_and(|m| m.len() > BIG as u64);
    let bytes = if big { Err(user("error.file_big")) } else { std::fs::read(&file).map_err(bad) };
    let _ = std::fs::remove_file(&file);
    bytes
}

/// `{ data }` in base64, `{ text }`, or `{ path }` of a dropped file.
pub fn read(folder: &Path, a: &Value) -> Out<Vec<Sheet>> {
    let mut sheets = if let Some(text) = a["text"].as_str() {
        if text.len() > BIG {
            return Err(user("error.file_big"));
        }
        vec![table(text)]
    } else if let Some(path) = a["path"].as_str() {
        bytes_to_sheets(take(folder, path)?)?
    } else {
        let data = a["data"].as_str().ok_or_else(|| user("error.file_type"))?;
        if data.len() / 4 * 3 > BIG + 3 {
            return Err(user("error.file_big"));
        }
        let bytes = STANDARD.decode(data.trim()).map_err(|_| user("error.file_type"))?;
        bytes_to_sheets(bytes)?
    };
    sheets.retain(|s| s.rows.iter().flatten().any(|c| !c.is_empty()));
    match sheets.first() {
        None => Err(user("error.file_empty")),
        Some(s) if s.long && sheets.len() == 1 => Err(user("error.file_rows")),
        _ => Ok(sheets),
    }
}

fn bytes_to_sheets(bytes: Vec<u8>) -> Out<Vec<Sheet>> {
    if bytes.len() > BIG {
        return Err(user("error.file_big"));
    }
    let zip = bytes.starts_with(b"PK\x03\x04");
    if !zip && !bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
        return Ok(vec![table(&text_of(&bytes)?)]);
    }
    if zip && unpacked(&bytes) > UNPACKED {
        return Err(user("error.file_big"));
    }
    // The reader is made for files that are whole. A broken one must not take the request down with it.
    catch_unwind(AssertUnwindSafe(|| if zip { xlsx(bytes) } else { xls(bytes) })).unwrap_or_else(|_| Err(user("error.file_type")))
}

/// The sum of the sizes the directory at the end of a zip names.
fn unpacked(b: &[u8]) -> u64 {
    let n = |at: usize, len: usize| b.get(at..at + len).map_or(0, |x| x.iter().rev().fold(0u64, |sum, v| (sum << 8) | u64::from(*v)));
    let Some(end) = b.windows(4).rposition(|w| w == b"PK\x05\x06") else { return 0 };
    let mut at = n(end + 16, 4) as usize;
    let mut sum = 0;
    while b.get(at..at + 4) == Some(b"PK\x01\x02") {
        sum += n(at + 24, 4);
        at += 46 + (n(at + 28, 2) + n(at + 30, 2) + n(at + 32, 2)) as usize;
    }
    sum
}

fn xlsx(bytes: Vec<u8>) -> Out<Vec<Sheet>> {
    let fault = |e: XlsxError| user(if matches!(e, XlsxError::Password) { "error.file_locked" } else { "error.file_type" });
    let mut book: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes)).map_err(fault)?;
    let mut out = vec![];
    for name in book.sheet_names() {
        // A sheet that is only a chart has no cells.
        let Ok(mut cells) = book.worksheet_cells_reader(&name) else { continue };
        let mut sheet = Sheet { name: name.clone(), rows: vec![], long: false };
        while let Some(cell) = cells.next_cell().map_err(fault)? {
            let text = match cell.get_value() {
                DataRef::Empty => continue,
                DataRef::Int(n) => n.to_string(),
                DataRef::Float(n) => number(*n),
                DataRef::String(s) | DataRef::DurationIso(s) => s.clone(),
                DataRef::SharedString(s) => s.to_string(),
                DataRef::Bool(b) => b.to_string(),
                DataRef::DateTime(d) => moment(d),
                DataRef::DateTimeIso(s) => s.replace('T', " "),
                DataRef::Error(e) => e.to_string(),
            };
            if !put(&mut sheet, cell.get_position(), text) {
                break;
            }
        }
        out.push(sheet);
    }
    Ok(out)
}

fn xls(bytes: Vec<u8>) -> Out<Vec<Sheet>> {
    let mut book: Xls<_> = match open_workbook_from_rs(Cursor::new(bytes.clone())) {
        Ok(book) => book,
        Err(XlsError::Password) => return Err(user("error.file_locked")),
        // An xlsx with a password is packed the way an xls is.
        Err(_) => return xlsx(bytes),
    };
    let mut out = vec![];
    for name in book.sheet_names() {
        let Ok(range) = book.worksheet_range(&name) else { continue };
        let (top, left) = range.start().unwrap_or_default();
        let mut sheet = Sheet { name: name.clone(), rows: vec![], long: false };
        for (r, c, v) in range.used_cells() {
            let text = match v {
                Data::Empty => continue,
                Data::Int(n) => n.to_string(),
                Data::Float(n) => number(*n),
                Data::String(s) | Data::DurationIso(s) => s.clone(),
                Data::Bool(b) => b.to_string(),
                Data::DateTime(d) => moment(d),
                Data::DateTimeIso(s) => s.replace('T', " "),
                Data::Error(e) => e.to_string(),
            };
            if !put(&mut sheet, (top + r as u32, left + c as u32), text) {
                break;
            }
        }
        out.push(sheet);
    }
    Ok(out)
}

/// False when the sheet is too long to go on.
fn put(sheet: &mut Sheet, (r, c): (u32, u32), text: String) -> bool {
    let (r, c, text) = (r as usize, c as usize, text.trim());
    if text.is_empty() || c >= COLUMNS {
        return true;
    }
    if r >= ROWS + HEAD {
        sheet.long = true;
        return false;
    }
    if sheet.rows.len() <= r {
        sheet.rows.resize(r + 1, vec![]);
    }
    let row = &mut sheet.rows[r];
    if row.len() <= c {
        row.resize(c + 1, String::new());
    }
    row[c] = text.to_string();
    true
}

fn number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 { format!("{}", n as i64) } else { n.to_string() }
}

fn moment(d: &ExcelDateTime) -> String {
    if d.is_duration() {
        let minutes = (d.as_f64() * 1440.0).round() as i64;
        return format!("{}:{:02}", minutes / 60, minutes % 60);
    }
    let (y, m, day, h, min, ..) = d.to_ymd_hms_milli();
    let time = format!("{h:02}:{min:02}");
    match (d.as_f64() < 1.0, time == "00:00") {
        (true, _) => time,
        (_, true) => format!("{y:04}-{m:02}-{day:02}"),
        _ => format!("{y:04}-{m:02}-{day:02} {time}"),
    }
}

// ---------- text ----------
fn text_of(b: &[u8]) -> Out<String> {
    let bad = || user("error.file_type");
    if let Some((encoding, _)) = encoding_rs::Encoding::for_bom(b) {
        return Ok(encoding.decode(b).0.into_owned());
    }
    if b.contains(&0) || b.starts_with(b"%PDF") {
        return Err(bad());
    }
    let text = match std::str::from_utf8(b) {
        Ok(t) => t.to_string(),
        Err(_) => {
            // CP949, as spreadsheets in Korean save a csv.
            let (t, _, broken) = encoding_rs::EUC_KR.decode(b);
            let lost = t.chars().filter(|c| *c == '\u{fffd}').count();
            if broken && lost * 50 > t.chars().count() {
                return Err(bad());
            }
            t.into_owned()
        }
    };
    let head: String = text.chars().take(2000).collect::<String>().to_lowercase();
    if head.contains("<html") || head.contains("<table") { Err(bad()) } else { Ok(text) }
}

fn table(text: &str) -> Sheet {
    let text = text.trim_start_matches('\u{feff}');
    let head: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).take(HEAD).collect();
    let n = |c: char| head.iter().map(|l| l.matches(c).count()).sum::<usize>();
    let gap = if n('\t') >= head.len().max(1) || (n('\t') > 0 && n(',') == 0) {
        '\t'
    } else if n(';') > n(',') {
        ';'
    } else {
        ','
    };
    let (rows, whole) = split(text, gap, true);
    // A quote that is never closed is only a character.
    let mut rows = if whole { rows } else { split(text, gap, false).0 };
    let long = rows.len() > ROWS + HEAD;
    rows.truncate(ROWS + HEAD);
    Sheet { name: String::new(), rows, long }
}

/// The cells of the lines, and whether every quote was closed.
fn split(text: &str, gap: char, quotes: bool) -> (Vec<Vec<String>>, bool) {
    let (mut rows, mut row, mut cell) = (vec![], vec![], String::new());
    let (mut inside, mut quoted) = (false, false);
    let mut chars = text.chars().peekable();
    let push = |row: &mut Vec<String>, cell: &mut String| {
        if row.len() < COLUMNS {
            row.push(cell.trim().to_string());
        }
        cell.clear();
    };
    while let Some(c) = chars.next() {
        if inside {
            match c {
                '"' if chars.peek() == Some(&'"') => cell.extend(chars.next()),
                '"' => inside = false,
                c => cell.push(c),
            }
            continue;
        }
        match c {
            '"' if quotes && !quoted && cell.trim().is_empty() => (inside, quoted) = (true, true),
            c if c == gap => {
                push(&mut row, &mut cell);
                quoted = false;
            }
            '\n' | '\r' => {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                push(&mut row, &mut cell);
                rows.push(std::mem::take(&mut row));
                quoted = false;
                if rows.len() > ROWS + HEAD {
                    return (rows, true);
                }
            }
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        push(&mut row, &mut cell);
        rows.push(row);
    }
    (rows, !inside)
}
