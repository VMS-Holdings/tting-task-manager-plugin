//! Lists as files for a spreadsheet: CSV and XLSX.
use rust_xlsxwriter::{Color, ExcelDateTime, Format, FormatAlign, Workbook, XlsxError};
use std::path::Path;

pub enum Cell {
    Text(String),
    /// Decimal text; empty leaves the cell empty.
    Number(String),
    /// "YYYY-MM-DD"; empty leaves the cell empty.
    Date(String),
}

/// A text that a spreadsheet would run as a formula gets a `'` in front.
fn harmless(text: &str) -> String {
    if text.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{text}") } else { text.to_string() }
}

fn quoted(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text.to_string() }
}

/// Opens in Excel with every language intact: UTF-8 with its mark in front, and CRLF lines.
pub fn csv(path: &Path, headers: &[String], rows: &[Vec<Cell>]) -> Result<(), String> {
    let line = |cells: Vec<String>| cells.join(",") + "\r\n";
    let mut out = String::from("\u{feff}");
    out += &line(headers.iter().map(|h| quoted(&harmless(h))).collect());
    for row in rows {
        let cell = |c: &Cell| match c {
            Cell::Text(t) => quoted(&harmless(t)),
            Cell::Number(v) | Cell::Date(v) => quoted(v),
        };
        out += &line(row.iter().map(cell).collect());
    }
    folder(path)?;
    std::fs::write(path, out).map_err(|e| e.to_string())
}

pub fn xlsx(path: &Path, headers: &[String], rows: &[Vec<Cell>]) -> Result<(), String> {
    folder(path)?;
    book(headers, rows).and_then(|mut b| b.save(path)).map_err(|e| e.to_string())
}

fn folder(path: &Path) -> Result<(), String> {
    path.parent().map_or(Ok(()), std::fs::create_dir_all).map_err(|e| e.to_string())
}

fn book(headers: &[String], rows: &[Vec<Cell>]) -> Result<Workbook, XlsxError> {
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    let head = Format::new().set_bold().set_background_color(Color::RGB(0xF1F2F5));
    let day = Format::new().set_num_format("yyyy-mm-dd").set_align(FormatAlign::Left);
    let whole = Format::new().set_num_format("#,##0");
    let part = Format::new().set_num_format("#,##0.00#");
    for (x, h) in headers.iter().enumerate() {
        sheet.write_string_with_format(0, x as u16, h, &head)?;
    }
    for (y, row) in rows.iter().enumerate() {
        for (x, cell) in row.iter().enumerate() {
            let (y, x) = (y as u32 + 1, x as u16);
            match cell {
                Cell::Text(t) | Cell::Number(t) | Cell::Date(t) if t.is_empty() => {}
                Cell::Text(t) => {
                    sheet.write_string(y, x, t)?;
                }
                Cell::Number(v) => match v.parse::<f64>() {
                    Ok(n) => {
                        sheet.write_number_with_format(y, x, n, if v.contains('.') { &part } else { &whole })?;
                    }
                    Err(_) => {
                        sheet.write_string(y, x, v)?;
                    }
                },
                Cell::Date(d) => match ExcelDateTime::parse_from_str(d) {
                    Ok(at) => {
                        sheet.write_datetime_with_format(y, x, &at, &day)?;
                    }
                    Err(_) => {
                        sheet.write_string(y, x, d)?;
                    }
                },
            }
        }
    }
    sheet.set_freeze_panes(1, 0)?;
    sheet.autofit();
    Ok(book)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> (Vec<String>, Vec<Vec<Cell>>) {
        let text = |s: &str| Cell::Text(s.into());
        let row = |t: &str, n: &str, d: &str| vec![text(t), Cell::Number(n.into()), Cell::Date(d.into())];
        (["고객", "금액", "날짜"].map(String::from).to_vec(), vec![row("=1+1", "-1250.50", "2026-12-29"), row("쉼표, \"따옴표\"\n두 줄", "1200000", ""), row("-@", "", "")])
    }

    #[test]
    fn csv_keeps_letters_and_disarms_formulas() {
        let path = std::env::temp_dir().join(format!("qi-sheet-{}", std::process::id())).join("a.csv");
        let (headers, rows) = rows();
        csv(&path, &headers, &rows).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, "\u{feff}고객,금액,날짜\r\n'=1+1,-1250.50,2026-12-29\r\n\"쉼표, \"\"따옴표\"\"\n두 줄\",1200000,\r\n'-@,,\r\n");
    }

    #[test]
    fn xlsx_is_a_zip_a_spreadsheet_opens() {
        let path = std::env::temp_dir().join(format!("qi-sheet-{}", std::process::id())).join("a.xlsx");
        let (headers, rows) = rows();
        xlsx(&path, &headers, &rows).unwrap();
        assert!(std::fs::read(&path).unwrap().starts_with(b"PK"));
    }
}
