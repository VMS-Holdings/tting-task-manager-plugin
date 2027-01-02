//! Rows of cells become a spreadsheet, and a spreadsheet someone gives becomes lines of text.
use calamine::{Data, Reader};
use plugin_kit::rpc::{Out, user};
use rust_xlsxwriter::{ExcelDateTime, Format, FormatAlign, Workbook, XlsxError};
use std::io::Cursor;

#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    /// Always a text of the sheet and never a formula, also when it begins with `=`.
    Text(String),
    /// A whole number of 10^-places.
    Number(i64, u32),
    Day(String),
}

pub fn xlsx(name: &str, head: &[String], rows: &[Vec<Cell>]) -> Out<Vec<u8>> {
    let failed = |e: XlsxError| {
        eprintln!("xlsx: {e}");
        user("error.sheet_write")
    };
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    // What a sheet may not be called, and no more than 31 characters.
    let name: String = name.chars().filter(|c| !"[]:*?/\\'".contains(*c)).take(31).collect();
    if !name.trim().is_empty() {
        sheet.set_name(name).map_err(failed)?;
    }
    let (bold, usual, kept) = (Format::new().set_bold(), Format::new(), Format::new().set_quote_prefix());
    let day_format = Format::new().set_num_format("yyyy-mm-dd").set_align(FormatAlign::Left);
    // Chinese, Japanese and Korean characters are as wide as two others.
    let width = |t: &str| t.chars().map(|c| if c as u32 >= 0x1100 { 2 } else { 1 }).sum::<usize>();
    let mut wide: Vec<usize> = head.iter().map(|t| width(t).max(8)).collect();
    for (n, text) in head.iter().enumerate() {
        sheet.write_string_with_format(0, n as u16, text, &bold).map_err(failed)?;
    }
    for (r, row) in rows.iter().enumerate() {
        for (n, cell) in row.iter().enumerate() {
            let (r, col) = (r as u32 + 1, n as u16);
            let used = match cell {
                Cell::Text(t) | Cell::Day(t) if t.is_empty() => continue,
                Cell::Text(t) => {
                    // Without the mark a program would run `=…` once the person has been in the cell.
                    let format = if t.starts_with(['=', '+', '-', '@', '\t', '\r']) { &kept } else { &usual };
                    sheet.write_string_with_format(r, col, t.chars().take(32_000).collect::<String>(), format).map_err(failed)?;
                    width(t)
                }
                Cell::Number(v, places) => {
                    let format = Format::new().set_num_format(if *places == 0 { "#,##0".to_string() } else { format!("#,##0.{}", "0".repeat(*places as usize)) });
                    sheet.write_number_with_format(r, col, *v as f64 / 10_f64.powi(*places as i32), &format).map_err(failed)?;
                    super::words::amount(*v, *places).len()
                }
                Cell::Day(t) => {
                    match ExcelDateTime::parse_from_str(t) {
                        Ok(day) => sheet.write_datetime_with_format(r, col, &day, &day_format).map_err(failed)?,
                        Err(_) => sheet.write_string_with_format(r, col, t, &kept).map_err(failed)?,
                    };
                    10
                }
            };
            if let Some(w) = wide.get_mut(n) {
                *w = (*w).max(used);
            }
        }
    }
    for (n, wide) in wide.into_iter().enumerate() {
        sheet.set_column_width(n as u16, wide.min(50) as f64 + 2.0).map_err(failed)?;
    }
    sheet.set_freeze_panes(1, 0).map_err(failed)?;
    book.save_to_buffer().map_err(failed)
}

fn plain(n: f64) -> String {
    let text = format!("{n:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

fn said(cell: &Data, percent: bool) -> String {
    let day = |t: chrono::NaiveDateTime| t.format("%Y-%m-%d").to_string();
    let text = match cell {
        Data::Float(n) if percent => format!("{}%", plain(n * 100.0)),
        Data::Float(n) => plain(*n),
        Data::Int(n) => n.to_string(),
        Data::Empty | Data::Error(_) => String::new(),
        Data::DateTime(d) if d.is_datetime() => d.as_datetime().map(day).unwrap_or_default(),
        Data::DateTimeIso(t) => t.split('T').next().unwrap_or_default().to_string(),
        other => other.to_string(),
    };
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every row that is filled is a line, with tabs between the cells. It stops once there are `most` characters.
pub fn text(bytes: Vec<u8>, most: usize) -> Out<String> {
    let bad = |e: calamine::Error| {
        eprintln!("workbook: {e}");
        user("error.sheet_read")
    };
    let mut book = calamine::open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(bad)?;
    let mut out = String::new();
    for name in book.sheet_names() {
        let (sheet, styles) = (book.worksheet_range(&name).map_err(bad)?, book.worksheet_style(&name).map_err(bad)?);
        let (top, left) = sheet.start().unwrap_or_default();
        for (r, row) in sheet.rows().enumerate() {
            let percent = |n: usize| styles.get((top + r as u32, left + n as u32)).and_then(|s| s.number_format.as_ref()).is_some_and(|f| f.format_code.contains('%'));
            let line = row.iter().enumerate().map(|(n, c)| said(c, percent(n))).collect::<Vec<_>>().join("\t");
            if !line.trim().is_empty() {
                out += line.trim_end();
                out.push('\n');
            }
            if out.len() > most * 4 {
                return Ok(out);
            }
        }
    }
    Ok(out)
}
