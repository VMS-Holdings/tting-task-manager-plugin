//! Tables as files: rows of cells become CSV or XLSX, and a file someone gives becomes rows of texts.
use crate::files;
use calamine::{Data, Reader};
use plugin_kit::rpc::{Out, user};
use rust_xlsxwriter::{ExcelDateTime, Format, FormatAlign, Workbook, XlsxError};
use std::path::Path;

const MOST_ROWS: usize = 20_000;
const MOST_COLUMNS: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Empty,
    Text(String),
    /// A number as `money::text` writes it.
    Number(String),
    /// An amount with its places.
    Amount(String),
    Day(String),
}

impl Cell {
    pub fn text(text: impl Into<String>) -> Self {
        let text = text.into();
        if text.is_empty() { Cell::Empty } else { Cell::Text(text) }
    }

    pub fn day(day: impl Into<String>) -> Self {
        let day = day.into();
        if day.is_empty() { Cell::Empty } else { Cell::Day(day) }
    }
}

/// A spreadsheet takes a text that begins so for a formula, and runs it.
fn runs(text: &str) -> bool {
    text.starts_with(['=', '+', '-', '@', '\t', '\r'])
}

pub fn csv(head: &[String], rows: &[Vec<Cell>]) -> Out<Vec<u8>> {
    let failed = |e: String| {
        eprintln!("csv: {e}");
        user("error.sheet_write")
    };
    let safe = |t: &str| if runs(t) { format!("'{t}") } else { t.to_string() };
    let mut out = csv::Writer::from_writer(vec![0xEF, 0xBB, 0xBF]);
    out.write_record(head.iter().map(|t| safe(t))).map_err(|e| failed(e.to_string()))?;
    for row in rows {
        let texts = row.iter().map(|c| match c {
            Cell::Empty => String::new(),
            Cell::Text(t) => safe(t),
            // Three decimals could be taken for a group of thousands: `2.125` reads as 2125 in half the world.
            Cell::Number(t) | Cell::Amount(t) if t.split_once('.').is_some_and(|(_, rest)| rest.len() == 3) => format!("{t}0"),
            Cell::Number(t) | Cell::Amount(t) | Cell::Day(t) => t.clone(),
        });
        out.write_record(texts).map_err(|e| failed(e.to_string()))?;
    }
    out.into_inner().map_err(|e| failed(e.to_string()))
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
    let bold = Format::new().set_bold();
    let day_format = Format::new().set_num_format("yyyy-mm-dd").set_align(FormatAlign::Left);
    let mut wide = vec![8usize; head.len()];
    // Chinese, Japanese and Korean characters are as wide as two others.
    let width = |t: &str| t.chars().map(|c| if c as u32 >= 0x1100 { 2 } else { 1 }).sum::<usize>();
    for (n, text) in head.iter().enumerate() {
        sheet.write_string_with_format(0, n as u16, text, &bold).map_err(failed)?;
        wide[n] = wide[n].max(width(text));
    }
    for (r, row) in rows.iter().enumerate() {
        for (n, cell) in row.iter().enumerate() {
            let (r, col) = (r as u32 + 1, n as u16);
            let text = match cell {
                Cell::Empty => continue,
                Cell::Text(t) => {
                    let short: String = t.chars().take(32_000).collect();
                    sheet.write_string(r, col, short).map_err(failed)?;
                    t
                }
                Cell::Number(t) | Cell::Amount(t) => {
                    let places = t.split_once('.').map_or(0, |(_, rest)| rest.len());
                    let format = Format::new().set_num_format(if places == 0 { "#,##0".to_string() } else { format!("#,##0.{}", "0".repeat(places)) });
                    sheet.write_number_with_format(r, col, t.parse::<f64>().unwrap_or(0.0), &format).map_err(failed)?;
                    t
                }
                Cell::Day(t) => {
                    match ExcelDateTime::parse_from_str(t) {
                        Ok(day) => sheet.write_datetime_with_format(r, col, &day, &day_format).map_err(failed)?,
                        Err(_) => sheet.write_string(r, col, t).map_err(failed)?,
                    };
                    t
                }
            };
            wide[n] = wide[n].max(width(text));
        }
    }
    for (n, wide) in wide.into_iter().enumerate() {
        sheet.set_column_width(n as u16, wide.min(50) as f64 + 2.0).map_err(failed)?;
    }
    sheet.set_freeze_panes(1, 0).map_err(failed)?;
    book.save_to_buffer().map_err(failed)
}

/// A cell of a file someone gave.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Given {
    pub text: String,
    /// The text is a number of the file itself, with a point before the decimals. `5%` when the sheet shows it so.
    pub number: bool,
    /// The kind of file does not tell whether the number is shown in percent.
    pub maybe_percent: bool,
}

pub struct Rows {
    pub rows: Vec<Vec<Given>>,
    /// What stands between the columns, in a file of texts.
    pub between: Option<char>,
}

fn plain(n: f64, places: usize) -> String {
    let text = format!("{n:.places$}");
    let text = if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.') } else { &text };
    if text == "-0" { "0".into() } else { text.into() }
}

fn cell(cell: &Data, format: Option<&str>, tells_format: bool) -> Given {
    let day = |t: chrono::NaiveDateTime| t.format(if t.time() == chrono::NaiveTime::MIN { "%Y-%m-%d" } else { "%Y-%m-%d %H:%M" }).to_string();
    let number = |n: f64| {
        let percent = format.is_some_and(|f| f.contains('%'));
        let text = if percent { format!("{}%", plain(n * 100.0, 4)) } else { plain(n, 6) };
        Given { text, number: true, maybe_percent: !tells_format && n != 0.0 && n.abs() < 1.0 }
    };
    let text = match cell {
        Data::Float(n) => return number(*n),
        Data::Int(n) => return number(*n as f64),
        Data::Empty | Data::Error(_) => String::new(),
        Data::DateTime(d) if d.is_datetime() => d.as_datetime().map(day).unwrap_or_default(),
        Data::DateTimeIso(t) => t.trim_end_matches("T00:00:00").replace('T', " "),
        other => other.to_string(),
    };
    Given { text: text.trim().to_string(), ..Given::default() }
}

/// The sheets of a workbook. Rows and columns are where the sheet has them, also when the first ones are empty.
pub fn workbook(path: &Path) -> Out<Vec<Vec<Vec<Given>>>> {
    let bad = |e: calamine::Error| {
        eprintln!("workbook: {e}");
        user("error.sheet_read")
    };
    let mut book = calamine::open_workbook_auto(path).map_err(bad)?;
    let tells_format = matches!(book, calamine::Sheets::Xlsx(_));
    let mut out = vec![];
    for name in book.sheet_names() {
        let (sheet, styles) = (book.worksheet_range(&name).map_err(bad)?, book.worksheet_style(&name).map_err(bad)?);
        let (top, left) = sheet.start().unwrap_or_default();
        let mut rows = vec![vec![]; top as usize];
        for (r, row) in sheet.rows().enumerate() {
            rows.push(row.iter().enumerate().map(|(n, c)| {
                let format = styles.get((top + r as u32, left + n as u32)).and_then(|s| s.number_format.as_ref());
                cell(c, format.map(|f| f.format_code.as_str()), tells_format)
            }).collect());
        }
        out.push(rows);
    }
    Ok(out)
}

/// The rows of a file someone gave.
pub fn read(path: &Path) -> Out<Rows> {
    let end = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let (mut rows, between) = match end.as_str() {
        "xlsx" | "xls" | "xlsm" | "xlsb" | "ods" => {
            let sheets = workbook(path)?;
            let sheet = sheets.iter().find(|s| filled(s) > 1).or(sheets.first());
            (sheet.cloned().unwrap_or_default(), None)
        }
        "csv" | "tsv" | "txt" => {
            let (rows, between) = texts(&files::decode(&std::fs::read(path).map_err(|_| user("error.file_gone"))?))?;
            // What `csv` puts before a text that would run.
            let bare = |t: &str| t.strip_prefix('\'').filter(|rest| runs(rest)).unwrap_or(t).trim().to_string();
            (rows.iter().map(|r| r.iter().map(|t| Given { text: bare(t), ..Given::default() }).collect()).collect(), Some(between))
        }
        _ => return Err(user("error.sheet_read")),
    };
    for row in &mut rows {
        row.truncate(MOST_COLUMNS);
    }
    let filled = filled(&rows);
    if filled < 2 {
        return Err(user("error.sheet_empty"));
    }
    if filled > MOST_ROWS + 10 {
        return Err(user("error.sheet_long"));
    }
    Ok(Rows { rows, between })
}

fn filled(rows: &[Vec<Given>]) -> usize {
    rows.iter().filter(|r| r.iter().any(|c| !c.text.is_empty())).count()
}

/// One entry for each line of the file, so that a row can be named by its line. Lines without a row are empty.
/// Also gives what stands between the columns.
fn texts(text: &str) -> Out<(Vec<Vec<String>>, char)> {
    let begin: String = text.lines().take(20).collect::<Vec<_>>().join("\n");
    let split = |by: u8, text: &str| -> Result<Vec<Vec<String>>, csv::Error> {
        let mut reader = csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(by).from_reader(text.as_bytes());
        let mut out: Vec<Vec<String>> = vec![];
        for row in reader.records() {
            let row = row?;
            let line = row.position().map_or(0, |p| p.line() as usize);
            out.resize(out.len().max(line.saturating_sub(1)), vec![]);
            out.push(row.iter().map(String::from).collect());
        }
        Ok(out)
    };
    // The sign that cuts the first rows into the most pieces, and all of them into as many.
    let even = |by: u8| {
        let counts: Vec<usize> = split(by, &begin).unwrap_or_default().iter().map(Vec::len).collect();
        let most = counts.iter().copied().max().unwrap_or(0);
        counts.iter().filter(|n| **n == most && most > 1).count() * most
    };
    let by = (*b"|;\t,").into_iter().max_by_key(|by| even(*by)).unwrap_or(b',');
    split(by, text).map(|rows| (rows, by.into())).map_err(|e| {
        eprintln!("csv: {e}");
        user("error.sheet_read")
    })
}
