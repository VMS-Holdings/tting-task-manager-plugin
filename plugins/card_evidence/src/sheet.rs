//! Workbooks. What somebody wrote is always stored as text, so that it never runs as a formula.
use crate::money;
use plugin_kit::rpc::{Out, user};
use rust_xlsxwriter::{Format, FormatAlign, Workbook, XlsxError};

pub enum Cell {
    Text(String),
    Money(i64, String),
    Count(usize),
}

pub fn text(t: impl Into<String>) -> Cell {
    Cell::Text(t.into())
}

/// `above` stands over the table, one label and its values on each line. `wide` is the width of each column in characters.
pub fn book(
    name: &str,
    above: &[Vec<Cell>],
    heads: &[(String, u16)],
    rows: &[Vec<Cell>],
) -> Out<Vec<u8>> {
    write(name, above, heads, rows).map_err(|e| {
        eprintln!("xlsx: {e}");
        user("error.failed")
    })
}

fn write(
    name: &str,
    above: &[Vec<Cell>],
    heads: &[(String, u16)],
    rows: &[Vec<Cell>],
) -> Result<Vec<u8>, XlsxError> {
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    let name: String = name
        .chars()
        .filter(|c| !"[]:*?/\\'".contains(*c) && !c.is_control())
        .take(31)
        .collect();
    if !name.trim().is_empty() {
        sheet.set_name(name.trim())?;
    }
    let top = Format::new().set_align(FormatAlign::Top);
    let head = Format::new().set_bold().set_background_color(0x00F3_F0EC);
    let mut put = |at: u32, row: &[Cell]| -> Result<(), XlsxError> {
        for (n, cell) in row.iter().enumerate() {
            let n = n as u16;
            match cell {
                Cell::Text(t) if t.is_empty() => {}
                Cell::Text(t) => {
                    let t: String = t
                        .chars()
                        .filter(|c| !c.is_control() || *c == '\n')
                        .take(32_000)
                        .collect();
                    sheet.write_string_with_format(at, n, t, &top)?;
                }
                Cell::Count(c) => {
                    sheet.write_number_with_format(at, n, *c as f64, &top)?;
                }
                Cell::Money(m, currency) => {
                    let places = money::digits(currency).unwrap_or(2) as usize;
                    let look = if places == 0 {
                        "#,##0".to_string()
                    } else {
                        format!("#,##0.{}", "0".repeat(places))
                    };
                    sheet.write_number_with_format(
                        at,
                        n,
                        money::plain(*m, currency),
                        &Format::new()
                            .set_align(FormatAlign::Top)
                            .set_num_format(look),
                    )?;
                }
            }
        }
        Ok(())
    };
    for (n, row) in above.iter().enumerate() {
        put(n as u32, row)?;
    }
    let from = if above.is_empty() {
        0
    } else {
        above.len() as u32 + 1
    };
    for (n, row) in rows.iter().enumerate() {
        put(from + 1 + n as u32, row)?;
    }
    for (n, (label, wide)) in heads.iter().enumerate() {
        sheet.write_string_with_format(from, n as u16, label, &head)?;
        sheet.set_column_width(n as u16, *wide)?;
    }
    if above.is_empty() {
        sheet.set_freeze_panes(1, 0)?;
    }
    book.save_to_buffer()
}
