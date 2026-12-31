//! Turns a file into text. Cells are parted by tabs; `[[p.N]]` and `[[sheet.name]]` lines say where the next lines come from.
use crate::parse::LONGEST;
use calamine::{Data, DataRef, ExcelDateTime, Reader, SheetVisible, Xls, Xlsx};
use plugin_kit::rpc::{Fault, Out, user};
use quick_xml::events::Event;
use std::io::{Cursor, Read};
use std::sync::mpsc;
use std::time::Duration;

const BIGGEST: usize = 10 * 1024 * 1024;
/// All parts of an archive together, once unpacked.
const UNPACKED: u64 = 100 * 1024 * 1024;
const PARTS: usize = 2_000;
/// A sheet with a longer gap ends there: a stray cell far below is not part of the table.
const GAP: usize = 1_000;
const COLUMNS: usize = 256;
const PDF_TIME: Duration = Duration::from_secs(60);

pub fn text(name: &str, bytes: &[u8]) -> Out<String> {
    if bytes.is_empty() {
        return Err(user("error.nothing"));
    }
    if bytes.len() > BIGGEST {
        return Err(user("error.file_big"));
    }
    let kind = name.rsplit_once('.').map(|n| n.1.to_lowercase()).unwrap_or_default();
    let text = match kind.as_str() {
        "txt" | "tsv" => decode(bytes).ok_or_else(unread)?,
        "csv" => csv_rows(&decode(bytes).ok_or_else(unread)?).iter().map(|r| r.join("\t")).collect::<Vec<_>>().join("\n"),
        "xlsx" => guarded(|| xlsx(bytes))?,
        "xls" => guarded(|| xls(bytes))?,
        "pdf" => pdf(bytes)?,
        "hwpx" => guarded(|| hwpx(bytes))?,
        "hwp" => return Err(user("error.file_hwp")),
        _ => return Err(user("error.file_kind")),
    };
    if !text.lines().any(|l| !l.starts_with("[[") && !l.trim().is_empty()) {
        return Err(user(if kind == "pdf" { "error.file_scan" } else { "error.file_unread" }));
    }
    if text.chars().count() > LONGEST {
        return Err(user("error.too_long"));
    }
    Ok(text)
}

fn unread() -> Fault {
    user("error.file_unread")
}

/// A broken file can make a reader panic. That is an unread file, not the end of the plugin.
fn guarded(read: impl FnOnce() -> Option<String>) -> Out<String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(read)).ok().flatten().ok_or_else(unread)
}

fn decode(bytes: &[u8]) -> Option<String> {
    if let Some((encoding, skip)) = encoding_rs::Encoding::for_bom(bytes) {
        return Some(encoding.decode_without_bom_handling(&bytes[skip..]).0.into_owned());
    }
    let zeros = |odd: usize| bytes.iter().take(400).skip(odd).step_by(2).filter(|b| **b == 0).count();
    if zeros(0) + zeros(1) > 0 {
        let encoding = if zeros(1) >= zeros(0) { encoding_rs::UTF_16LE } else { encoding_rs::UTF_16BE };
        return encoding.decode_without_bom_handling_and_without_replacement(bytes).map(|t| t.into_owned());
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => Some(text.to_string()),
        Err(_) => encoding_rs::EUC_KR.decode_without_bom_handling_and_without_replacement(bytes).map(|t| t.into_owned()),
    }
}

/// Rows of a comma-separated text. A quoted cell may hold commas and line ends.
pub fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (vec![], vec![], String::new(), false);
    let mut c = text.chars().peekable();
    while let Some(ch) = c.next() {
        match ch {
            '"' if quoted && c.peek() == Some(&'"') => {
                cell.push('"');
                c.next();
            }
            '"' if quoted || cell.trim().is_empty() => quoted = !quoted,
            ',' if !quoted => row.push(std::mem::take(&mut cell).trim().to_string()),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell).trim().to_string());
                rows.push(std::mem::take(&mut row));
            }
            '\n' | '\r' | '\t' => cell.push(' '),
            _ => cell.push(ch),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell.trim().to_string());
        rows.push(row);
    }
    rows
}

// ---- spreadsheets ----

/// Lines of a sheet, kept at the row and column they have in the file.
struct Sheet {
    text: String,
    row: usize,
    col: usize,
    ended: bool,
}

impl Sheet {
    fn new(name: &str) -> Sheet {
        Sheet { text: format!("[[sheet.{}]]\n", name.replace(['\n', '\r'], " ")), row: 0, col: 0, ended: false }
    }

    fn put(&mut self, row: usize, col: usize, value: &str) {
        self.ended |= row > self.row + GAP;
        if self.ended || value.is_empty() || col >= COLUMNS || row < self.row || (row == self.row && col < self.col) {
            return;
        }
        while self.row < row {
            self.text.push('\n');
            (self.row, self.col) = (self.row + 1, 0);
        }
        while self.col < col {
            self.text.push('\t');
            self.col += 1;
        }
        self.text.extend(value.chars().map(|c| if c.is_control() { ' ' } else { c }));
    }
}

fn float(n: f64) -> String {
    let n = (n * 1e6).round() / 1e6;
    if n == 0.0 { "0".into() } else { n.to_string() }
}

fn moment(d: &ExcelDateTime) -> String {
    let (y, m, day, h, min, ..) = d.to_ymd_hms_milli();
    if d.is_duration() || d.as_f64() < 1.0 {
        format!("{h:02}:{min:02}")
    } else if (h, min) == (0, 0) {
        format!("{y:04}-{m:02}-{day:02}")
    } else {
        format!("{y:04}-{m:02}-{day:02} {h:02}:{min:02}")
    }
}

/// Unpacks everything once and throws it away: the sizes an archive states cannot be trusted.
pub fn fits(bytes: &[u8], most: u64) -> Option<()> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
    if zip.len() > PARTS {
        return None;
    }
    let mut left = most;
    for i in 0..zip.len() {
        let n = std::io::copy(&mut zip.by_index(i).ok()?.take(left + 1), &mut std::io::sink()).ok()?;
        left = left.checked_sub(n)?;
    }
    Some(())
}

fn xlsx(bytes: &[u8]) -> Option<String> {
    fits(bytes, UNPACKED)?;
    let mut book: Xlsx<_> = calamine::open_workbook_from_rs(Cursor::new(bytes)).ok()?;
    let names: Vec<String> = book.sheets_metadata().iter().filter(|s| s.visible == SheetVisible::Visible).map(|s| s.name.clone()).collect();
    let mut out = String::new();
    for name in names {
        // Cell by cell: a whole range is as large as its farthest cell, however empty.
        let Ok(mut cells) = book.worksheet_cells_reader(&name) else { continue };
        let mut sheet = Sheet::new(&name);
        while let Some(cell) = cells.next_cell().ok()? {
            let value = match cell.get_value() {
                DataRef::Int(n) => n.to_string(),
                DataRef::Float(n) => float(*n),
                DataRef::String(s) | DataRef::DateTimeIso(s) | DataRef::DurationIso(s) => s.trim().to_string(),
                DataRef::SharedString(s) => s.trim().to_string(),
                DataRef::DateTime(d) => moment(d),
                DataRef::Bool(_) | DataRef::Error(_) | DataRef::Empty => String::new(),
            };
            let (row, col) = cell.get_position();
            sheet.put(row as usize, col as usize, &value);
            if sheet.ended || sheet.text.len() > LONGEST * 4 {
                break;
            }
        }
        out.push_str(&sheet.text);
        out.push('\n');
    }
    Some(out)
}

fn xls(bytes: &[u8]) -> Option<String> {
    let mut book: Xls<_> = calamine::open_workbook_from_rs(Cursor::new(bytes)).ok()?;
    let names: Vec<String> = book.sheets_metadata().iter().filter(|s| s.visible == SheetVisible::Visible).map(|s| s.name.clone()).collect();
    let mut out = String::new();
    for name in names {
        let Ok(range) = book.worksheet_range(&name) else { continue };
        let (top, left) = range.start().unwrap_or((0, 0));
        let mut sheet = Sheet::new(&name);
        for (row, col, value) in range.used_cells() {
            let value = match value {
                Data::Int(n) => n.to_string(),
                Data::Float(n) => float(*n),
                Data::String(s) | Data::DateTimeIso(s) | Data::DurationIso(s) => s.trim().to_string(),
                Data::DateTime(d) => moment(d),
                _ => String::new(),
            };
            sheet.put(top as usize + row, left as usize + col, &value);
        }
        out.push_str(&sheet.text);
        out.push('\n');
    }
    Some(out)
}

// ---- documents ----

fn pdf(bytes: &[u8]) -> Out<String> {
    let bytes = bytes.to_vec();
    let (tx, rx) = mpsc::channel();
    // A thread of its own: deeply nested pages need a large stack, and a page that never ends must not hold the call.
    let spawned = std::thread::Builder::new().stack_size(32 * 1024 * 1024).spawn(move || {
        let _ = tx.send(guarded(|| {
            let pages = pdf_extract::extract_text_from_mem_by_pages(&bytes).ok()?;
            let text: String = pages.iter().enumerate().map(|(n, page)| format!("[[p.{}]]\n{}\n", n + 1, page_lines(page))).collect();
            Some(part_cells(&text))
        }));
    });
    spawned.map_err(|_| unread())?;
    rx.recv_timeout(PDF_TIME).map_err(|_| unread())?
}

fn page_lines(page: &str) -> String {
    page.lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).map(|l| l.replace('\u{0}', "")).collect::<Vec<_>>().join("\n")
}

/// The PDF reader writes some documents with two spaces between words and one between cells. Turns that around, so that two
/// spaces always part cells.
pub fn part_cells(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let word = |c: Option<&char>| c.is_some_and(|c| ('가'..='힣').contains(c));
    let (mut one, mut two) = (0, 0);
    for i in 1..c.len().saturating_sub(1) {
        if c[i] == ' ' && word(c.get(i - 1)) {
            one += usize::from(word(c.get(i + 1)));
            two += usize::from(c[i + 1] == ' ' && word(c.get(i + 2)));
        }
    }
    if two <= one {
        return text.to_string();
    }
    text.lines()
        .map(|line| {
            let mut out = String::new();
            let mut gap = 0;
            for ch in line.trim().chars() {
                if ch == ' ' {
                    gap += 1;
                    continue;
                }
                out.push_str(if gap == 0 {
                    ""
                } else if gap == 2 {
                    " "
                } else {
                    "  "
                });
                gap = 0;
                out.push(ch);
            }
            out
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn hwpx(bytes: &[u8]) -> Option<String> {
    fits(bytes, UNPACKED)?;
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
    let number = |name: &str| name.strip_prefix("Contents/section")?.strip_suffix(".xml")?.parse::<u32>().ok();
    let mut parts: Vec<(u32, String)> = zip.file_names().filter_map(|n| n.ok().and_then(|n| Some((number(&n)?, n.into_owned())))).collect();
    parts.sort_unstable();
    let mut out = String::new();
    for (_, name) in parts {
        let mut xml = String::new();
        zip.by_name(&name).ok()?.take(UNPACKED).read_to_string(&mut xml).ok()?;
        section(&xml, &mut out)?;
    }
    Some(out)
}

/// The text of one section. A table inside a cell becomes part of that cell.
fn section(xml: &str, out: &mut String) -> Option<()> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let (mut depth, mut in_text) = (0_usize, false);
    let mut cell = String::new();
    let mut col: Option<usize> = None;
    let mut row: Vec<(usize, String)> = vec![];
    loop {
        let event = reader.read_event().ok()?;
        let target = if depth > 0 { &mut cell } else { &mut *out };
        match &event {
            Event::Start(e) | Event::Empty(e) => {
                let opens = matches!(event, Event::Start(_));
                match e.local_name().as_ref() {
                    "t" => in_text = opens,
                    "tc" if opens => {
                        depth += 1;
                        if depth == 1 {
                            (col, cell) = (None, String::new());
                        }
                    }
                    "cellAddr" if depth == 1 => {
                        col = e.try_get_attribute("colAddr").ok().flatten().and_then(|a| a.value.parse().ok());
                    }
                    "tab" => target.push(if depth > 0 { ' ' } else { '\t' }),
                    "lineBreak" => target.push(if depth > 0 { ' ' } else { '\n' }),
                    _ => {}
                }
            }
            Event::Text(t) if in_text => target.extend(t.xml10_content().chars().map(|c| if c.is_control() { ' ' } else { c })),
            Event::GeneralRef(r) if in_text => {
                let name = r.xml10_content();
                target.push(match name.as_ref() {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    other => other
                        .strip_prefix("#x")
                        .map_or_else(|| other.strip_prefix('#')?.parse().ok(), |h| u32::from_str_radix(h, 16).ok())
                        .and_then(char::from_u32)
                        .unwrap_or(' '),
                });
            }
            Event::End(e) => match e.local_name().as_ref() {
                "t" => in_text = false,
                "p" => target.push(if depth > 0 { ' ' } else { '\n' }),
                "tc" => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        let next = row.last().map_or(0, |r| r.0 + 1);
                        row.push((col.unwrap_or(next).clamp(next, next.max(COLUMNS)), cell.trim().to_string()));
                    }
                }
                "tr" if depth == 0 => {
                    let mut at = 0;
                    for (col, text) in row.drain(..) {
                        out.extend(std::iter::repeat_n('\t', col - at));
                        out.push_str(&text);
                        at = col;
                    }
                    out.push('\n');
                }
                _ => {}
            },
            Event::Eof => return Some(()),
            _ => {}
        }
    }
}
