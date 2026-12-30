//! Reads and writes spreadsheets. Codes keep their zeros in front and text is never taken for a formula.
use crate::num;
use crate::rpc::{Out, user};
use calamine::{Data, Reader, Xlsx};
use encoding_rs::{EUC_KR, Encoding, GB18030, SHIFT_JIS, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252};
use rust_xlsxwriter::{Format, Workbook};
use std::io::Cursor;

pub const FILE_TOP: usize = 5 * 1024 * 1024;
pub const ROWS_TOP: usize = 5000;
const COLS_TOP: usize = 200;

pub type Table = Vec<Vec<String>>;

pub enum Cell {
    Text(String),
    /// A whole number and how many of its digits are after the mark.
    Num(i64, u32),
}

impl From<&str> for Cell {
    fn from(s: &str) -> Cell {
        Cell::Text(s.into())
    }
}

impl From<String> for Cell {
    fn from(s: String) -> Cell {
        Cell::Text(s)
    }
}

pub fn write(sheet: &str, head: &[String], rows: &[Vec<Cell>]) -> Out<Vec<u8>> {
    let mut book = Workbook::new();
    let bold = Format::new().set_bold();
    let mut fill = || {
        let page = book.add_worksheet();
        let name: String = sheet.chars().filter(|c| !r"[]:*?/\'".contains(*c)).take(31).collect();
        page.set_name(if name.trim().is_empty() { "1".to_string() } else { name })?;
        for (x, h) in head.iter().enumerate() {
            page.write_string_with_format(0, x as u16, h, &bold)?;
        }
        for (y, row) in rows.iter().enumerate() {
            for (x, cell) in row.iter().enumerate() {
                let (y, x) = (y as u32 + 1, x as u16);
                match cell {
                    Cell::Text(t) if t.is_empty() => {}
                    // A cell holds 32,767 characters at most.
                    Cell::Text(t) => _ = page.write_string(y, x, t.chars().take(32_000).collect::<String>())?,
                    Cell::Num(n, digits) => _ = page.write_number(y, x, num::float(*n, *digits))?,
                }
            }
        }
        page.set_freeze_panes(1, 0)?;
        page.set_autofit_max_width(420);
        page.autofit();
        book.save_to_buffer()
    };
    fill().map_err(|e| {
        eprintln!("xlsx: {e}");
        user("error.failed")
    })
}

/// A number as a person writes it: 15 digits, no exponent.
fn number(f: f64, comma: bool) -> String {
    let f: f64 = format!("{f:.14e}").parse().unwrap_or(f);
    let text = f.to_string();
    if comma { text.replace('.', ",") } else { text }
}

fn cell(d: &Data, comma: bool) -> String {
    match d {
        Data::String(s) | Data::DateTimeIso(s) | Data::DurationIso(s) => s.trim().to_string(),
        Data::Int(n) => n.to_string(),
        Data::Float(f) => number(*f, comma),
        Data::Bool(b) => b.to_string().to_uppercase(),
        Data::DateTime(t) => {
            let (y, m, d, ..) = t.to_ymd_hms_milli();
            format!("{y:04}-{m:02}-{d:02}")
        }
        Data::Error(_) | Data::Empty => String::new(),
    }
}

/// Drops empty rows and the empty columns at the end. The first row left is the head.
fn neat(mut rows: Table) -> Out<Table> {
    rows.retain(|r| r.iter().any(|c| !c.trim().is_empty()));
    let width = rows.iter().filter_map(|r| r.iter().rposition(|c| !c.trim().is_empty())).max().map_or(0, |n| n + 1).min(COLS_TOP);
    if width == 0 {
        return Err(user("error.empty_file"));
    }
    if rows.len() > ROWS_TOP + 1 {
        return Err(user("error.too_many_rows"));
    }
    for r in &mut rows {
        r.resize(width, String::new());
        r.iter_mut().for_each(|c| *c = c.trim().to_string());
    }
    Ok(rows)
}

fn read_xlsx(data: &[u8], comma: bool) -> Out<Table> {
    let failed = |e: calamine::XlsxError| {
        eprintln!("xlsx: {e}");
        user("error.file_read")
    };
    let mut book: Xlsx<_> = Xlsx::new(Cursor::new(data)).map_err(failed)?;
    let range = book.worksheet_range_at(0).ok_or_else(|| user("error.empty_file"))?.map_err(failed)?;
    // Rows with only a format left in them do not count.
    let rows = range.rows().filter(|r| r.iter().any(|c| *c != Data::Empty)).take(ROWS_TOP * 2);
    neat(rows.map(|r| r.iter().take(COLS_TOP).map(|c| cell(c, comma)).collect()).collect())
}

pub fn read_file(name: &str, data: &[u8], lang: &str) -> Out<Table> {
    if data.len() > FILE_TOP {
        return Err(user("error.file_big"));
    }
    if data.is_empty() {
        return Err(user("error.empty_file"));
    }
    if data.starts_with(b"PK\x03\x04") {
        return read_xlsx(data, num::comma_decimal(lang));
    }
    let end = name.rsplit('.').next().unwrap_or_default().to_lowercase();
    let known = [&b"\xd0\xcf\x11\xe0"[..], b"%PDF", b"\x89PNG", b"\xff\xd8\xff", b"GIF8"].iter().any(|m| data.starts_with(m));
    if known || (name.contains('.') && !["csv", "tsv", "txt", "xlsx"].contains(&end.as_str())) {
        return Err(user("error.file_kind"));
    }
    let text = decode(data, lang);
    if text.chars().filter(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')).count() > 0 {
        return Err(user("error.file_kind"));
    }
    neat(split(&text, mark_of(&text).map_or(b',', |(m, _)| m)))
}

/// UTF-8 or UTF-16 when it says so, else the one of the older encodings whose letters look right.
pub fn decode(data: &[u8], lang: &str) -> String {
    if let Some((e, _)) = Encoding::for_bom(data) {
        return e.decode(data).0.into_owned();
    }
    let nul = |odd: usize| data.iter().skip(odd).step_by(2).filter(|b| **b == 0).count() * 5 > data.len();
    if data.len() > 3 && (nul(1) || nul(0)) {
        return (if nul(1) { UTF_16LE } else { UTF_16BE }).decode_without_bom_handling(data).0.into_owned();
    }
    if let Ok(t) = std::str::from_utf8(data) {
        return t.to_string();
    }
    // First bytes of letter pairs: Hangul sits at B0-C8, simplified Chinese goes on to F7, Japanese starts below A0.
    let (mut low, mut hangul, mut high, mut single) = (0, 0, 0, 0);
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        let next = data.get(i + 1).copied().unwrap_or(b' ');
        i += 1;
        match b {
            0..=0x7f => continue,
            0xa0.. if next < 0x80 => single += 1,
            0x81..=0x9f if next >= 0x40 => (low, i) = (low + 1, i + 1),
            0xb0..=0xc8 => (hangul, i) = (hangul + 1, i + 1),
            0xc9..=0xf7 => (high, i) = (high + 1, i + 1),
            _ => i += 1,
        }
    }
    let pairs = low + hangul + high;
    // Short Chinese text can fall into the Hangul rows whole, so the language of the screen has a say.
    let need = match lang {
        "ko" => 60,
        "zh-Hans" => 101,
        _ => 90,
    };
    let first = if single > pairs {
        WINDOWS_1252
    } else if low * 3 > pairs {
        SHIFT_JIS
    } else if hangul * 100 >= (hangul + high) * need {
        EUC_KR
    } else {
        GB18030
    };
    for e in [first, EUC_KR, SHIFT_JIS, GB18030] {
        let (text, wrong) = e.decode_without_bom_handling(data);
        if !wrong {
            return text.into_owned();
        }
    }
    (if single > pairs { WINDOWS_1252 } else { UTF_8 }).decode(data).0.into_owned()
}

fn split(text: &str, mark: u8) -> Table {
    let mut r = csv::ReaderBuilder::new().delimiter(mark).has_headers(false).flexible(true).from_reader(text.as_bytes());
    r.records().flatten().take(ROWS_TOP * 2).map(|r| r.iter().map(String::from).collect()).collect()
}

/// What parts the cells, and how many columns that makes: the mark that cuts nearly every line into as many cells as the first.
fn mark_of(text: &str) -> Option<(u8, usize)> {
    let head: String = text.lines().filter(|l| !l.trim().is_empty()).take(200).collect::<Vec<_>>().join("\n");
    let mut best: Option<(u8, usize)> = None;
    for mark in *b"\t,;" {
        let rows = split(&head, mark);
        let width = rows.first().map_or(0, Vec::len);
        let alike = rows.iter().filter(|r| r.len() == width).count();
        if width > 1 && alike * 10 >= rows.len() * 8 && best.is_none_or(|(_, w)| width > w) {
            best = Some((mark, width));
        }
        if mark == b'\t' && best.is_some() {
            break;
        }
    }
    best
}

/// Pasted cells, or None when it is plain writing.
pub fn read_paste(text: &str) -> Out<Option<Table>> {
    if text.len() > FILE_TOP {
        return Err(user("error.file_big"));
    }
    let Some((mark, _)) = mark_of(text) else { return Ok(None) };
    let rows = neat(split(text, mark))?;
    Ok(if mark != b'\t' && rows.len() < 2 { None } else { Some(rows) })
}
