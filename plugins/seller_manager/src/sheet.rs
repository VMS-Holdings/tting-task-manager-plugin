//! Tables in files: reads xlsx, xls and csv, writes xlsx.
use crate::rpc::{Out, user};
use calamine::{Data, Reader};
use rust_xlsxwriter::{Format, Workbook};
use std::io::Cursor;
use std::path::Path;

/// A year of a busy shop's orders is far below this.
const MAX_FILE: u64 = 20 << 20;
const MAX_CELLS: usize = 2_000_000;

pub type Rows = Vec<Vec<String>>;

/// Every sheet's rows, first sheet first. Titles above the header are still in them.
pub fn read(path: &Path) -> Out<Vec<Rows>> {
    let bad = || user("error.file");
    if std::fs::metadata(path).map_err(|_| bad())?.len() > MAX_FILE {
        return Err(user("error.file_big"));
    }
    parse(std::fs::read(path).map_err(|_| bad())?)
}

pub fn parse(bytes: Vec<u8>) -> Out<Vec<Rows>> {
    // Files are often named wrong, so only the content decides.
    if !bytes.starts_with(b"PK\x03\x04") && !bytes.starts_with(b"\xD0\xCF\x11\xE0") {
        return Ok(vec![csv_rows(&letters(&bytes))]);
    }
    let mut book = calamine::open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(|_| user("error.file"))?;
    let mut out = vec![];
    for name in book.sheet_names() {
        let Ok(range) = book.worksheet_range(&name) else { continue };
        if range.get_size().0 * range.get_size().1 > MAX_CELLS {
            return Err(user("error.file_big"));
        }
        out.push(range.rows().map(|r| r.iter().map(cell).collect()).collect());
    }
    Ok(out)
}

fn cell(d: &Data) -> String {
    match d {
        Data::Empty | Data::Error(_) => String::new(),
        // `f64` prints without an exponent, so long numbers stay whole.
        Data::Float(f) => f.to_string(),
        Data::DateTime(t) => t.as_datetime().map(|t| t.format("%Y-%m-%d").to_string()).unwrap_or_default(),
        other => other.to_string().trim().to_string(),
    }
}

fn letters(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) if bytes.starts_with(b"\xFF\xFE") => encoding_rs::UTF_16LE.decode(bytes).0.into_owned(),
        Err(_) => encoding_rs::EUC_KR.decode(bytes).0.into_owned(),
    }
}

fn csv_rows(text: &str) -> Rows {
    let first = text.lines().next().unwrap_or_default();
    let by = if first.matches('\t').count() > first.matches(',').count() { b'\t' } else { b',' };
    let mut read = csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(by).from_reader(text.as_bytes());
    // `="0123"` keeps Excel from turning text into a number.
    let plain = |s: &str| s.trim().trim_start_matches("=\"").trim_matches('"').trim().to_string();
    read.records().filter_map(Result::ok).map(|r| r.iter().map(plain).collect()).collect()
}

pub enum Cell {
    Text(String),
    Number(i64),
}

pub fn write(path: &Path, head: &[&str], rows: &[Vec<Cell>]) -> Out<()> {
    let mut book = Workbook::new();
    let (bold, text) = (Format::new().set_bold(), Format::new().set_num_format("@"));
    let sheet = book.add_worksheet();
    let mut put = || -> Result<(), rust_xlsxwriter::XlsxError> {
        for (c, h) in (0u16..).zip(head) {
            sheet.write_string_with_format(0, c, *h, &bold)?;
        }
        for (r, row) in (1u32..).zip(rows) {
            for (c, cell) in (0u16..).zip(row) {
                match cell {
                    Cell::Text(s) => sheet.write_string_with_format(r, c, s, &text)?,
                    Cell::Number(n) => sheet.write_number(r, c, *n as f64)?,
                };
            }
        }
        sheet.autofit();
        Ok(())
    };
    put().and_then(|()| book.save(path)).map_err(|e| {
        eprintln!("xlsx: {e}");
        user("error.storage")
    })
}
