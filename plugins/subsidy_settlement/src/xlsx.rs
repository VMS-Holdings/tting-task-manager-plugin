//! Writes the tables a person takes away. Text stays text: a cell that begins with `=` never becomes a formula.
use crate::parse::nfc;
use crate::rpc::{Fault, Out, user};
use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook, Worksheet, XlsxError};
use std::path::Path;

pub enum Cell {
    Text(String),
    Won(i64),
    /// A share of one: 0.92 shows as 92.0%.
    Rate(f64),
    Empty,
}

#[derive(Default)]
pub struct Sheet {
    pub name: String,
    pub head: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
    /// Rows such as totals.
    pub bold: Vec<usize>,
    /// Columns where equal neighbours become one cell, the outer one first.
    pub merge: Vec<usize>,
    pub notes: Vec<String>,
}

const NAME_MAX: usize = 31;
const CELL_MAX: usize = 32_767;
const FILE_MAX: usize = 200;
const WIDTH: (usize, usize) = (8, 60);

fn cut(s: &str, max: usize) -> String {
    let mut used = 0;
    s.chars()
        .take_while(|c| {
            used += c.len_utf16();
            used <= max
        })
        .collect()
}

fn clean(s: &str) -> String {
    let s: String = s.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
    cut(&s, CELL_MAX)
}

/// A name Excel takes and no other sheet has.
fn sheet_name(want: &str, taken: &[String]) -> String {
    let bare: String = want.chars().map(|c| if "[]:*?/\\".contains(c) || c.is_control() { ' ' } else { c }).collect();
    let bare = cut(bare.trim().trim_matches('\''), NAME_MAX).trim_end_matches(['\'', ' ']).to_string();
    // Excel keeps `History` for itself.
    let bare = if bare.is_empty() || bare.eq_ignore_ascii_case("history") { format!("{bare}_") } else { bare };
    let free = |n: &String| !taken.iter().any(|t| t.to_lowercase() == n.to_lowercase());
    let numbered = (2..).map(|n| {
        let tail = format!(" ({n})");
        cut(&bare, NAME_MAX - tail.len()).trim_end().to_string() + &tail
    });
    std::iter::once(bare.clone()).chain(numbered).find(free).unwrap_or_default()
}

/// Hangul and the like take two places.
fn width(s: &str) -> usize {
    s.lines().map(|l| l.chars().map(|c| if c as u32 >= 0x1100 { 2 } else { 1 }).sum()).max().unwrap_or(0)
}

fn cell_width(cell: &Cell) -> usize {
    match cell {
        Cell::Text(s) => width(s),
        Cell::Won(n) => {
            let len = n.unsigned_abs().to_string().len();
            len + (len - 1) / 3 + usize::from(*n < 0)
        }
        Cell::Rate(_) => 7,
        Cell::Empty => 0,
    }
}

struct Looks {
    text: Format,
    won: Format,
    rate: Format,
}

fn looks(base: &Format) -> Looks {
    Looks {
        text: base.clone().set_align(FormatAlign::VerticalCenter).set_text_wrap(),
        won: base.clone().set_align(FormatAlign::VerticalCenter).set_num_format("#,##0"),
        rate: base.clone().set_align(FormatAlign::VerticalCenter).set_num_format("0.0%"),
    }
}

fn put(ws: &mut Worksheet, row: u32, col: u16, cell: &Cell, look: &Looks) -> Result<(), XlsxError> {
    match cell {
        Cell::Text(s) if !s.is_empty() => ws.write_string_with_format(row, col, clean(s), &look.text)?,
        Cell::Won(n) => ws.write_number_with_format(row, col, *n as f64, &look.won)?,
        Cell::Rate(n) if n.is_finite() => ws.write_number_with_format(row, col, *n, &look.rate)?,
        _ => ws.write_blank(row, col, &look.text)?,
    };
    Ok(())
}

/// Runs of rows with the same text in this column and in the merged columns before it.
fn runs(sheet: &Sheet, nth: usize) -> Vec<(usize, usize)> {
    let text = |row: usize, col: usize| match sheet.rows[row].get(col) {
        Some(Cell::Text(s)) if !s.is_empty() => Some(s),
        _ => None,
    };
    let same = |a: usize, b: usize| {
        let plain = !sheet.bold.contains(&a) && !sheet.bold.contains(&b);
        plain && text(a, sheet.merge[nth]).is_some() && sheet.merge[..=nth].iter().all(|c| text(a, *c) == text(b, *c))
    };
    let (mut out, mut from) = (Vec::new(), 0);
    for row in 1..=sheet.rows.len() {
        if row == sheet.rows.len() || !same(from, row) {
            if row - from > 1 {
                out.push((from, row - 1));
            }
            from = row;
        }
    }
    out
}

fn fill(ws: &mut Worksheet, sheet: &Sheet) -> Result<(), XlsxError> {
    let line = Format::new().set_border(FormatBorder::Thin).set_border_color(Color::RGB(0xD5DBDB));
    let strong = line.clone().set_bold().set_background_color(Color::RGB(0xF1F5F5));
    let head = line.clone().set_bold().set_background_color(Color::RGB(0xDCEBEA)).set_align(FormatAlign::Center).set_align(FormatAlign::VerticalCenter);
    let (normal, strong) = (looks(&line), looks(&strong));
    let top = u32::from(!sheet.head.is_empty());
    for (col, title) in sheet.head.iter().enumerate() {
        ws.write_string_with_format(0, col as u16, clean(title), &head)?;
    }
    if top > 0 {
        ws.set_freeze_panes(1, 0)?;
        ws.set_repeat_rows(0, 0)?;
    }
    for (row, cells) in sheet.rows.iter().enumerate() {
        let look = if sheet.bold.contains(&row) { &strong } else { &normal };
        for (col, cell) in cells.iter().enumerate() {
            put(ws, row as u32 + top, col as u16, cell, look)?;
        }
    }
    for (nth, col) in sheet.merge.iter().enumerate() {
        for (from, to) in runs(sheet, nth) {
            if let Cell::Text(s) = &sheet.rows[from][*col] {
                ws.merge_range(from as u32 + top, *col as u16, to as u32 + top, *col as u16, &clean(s), &normal.text)?;
            }
        }
    }
    let cols = sheet.rows.iter().map(Vec::len).chain([sheet.head.len()]).max().unwrap_or(0);
    for col in 0..cols {
        let cells = sheet.rows.iter().filter_map(|r| r.get(col)).map(cell_width);
        let widest = cells.chain(sheet.head.get(col).map(|h| width(h))).max().unwrap_or(0);
        ws.set_column_width(col as u16, (widest + 2).clamp(WIDTH.0, WIDTH.1) as f64)?;
    }
    let below = top + sheet.rows.len() as u32 + 1;
    let note = Format::new().set_font_color(Color::RGB(0x5F6B6B));
    for (n, s) in sheet.notes.iter().filter(|s| !s.is_empty()).enumerate() {
        ws.write_string_with_format(below + n as u32, 0, clean(s), &note)?;
    }
    if cols > 6 {
        ws.set_landscape();
    }
    ws.set_print_fit_to_pages(1, 0);
    Ok(())
}

pub fn write(path: &Path, sheets: &[Sheet]) -> Out<()> {
    let fail = |e: XlsxError| -> Fault {
        eprintln!("xlsx: {e}");
        user("error.storage")
    };
    let mut book = Workbook::new();
    let mut taken: Vec<String> = Vec::new();
    for sheet in sheets {
        let name = sheet_name(&sheet.name, &taken);
        let ws = book.add_worksheet();
        ws.set_name(&name).map_err(fail)?;
        fill(ws, sheet).map_err(fail)?;
        taken.push(name);
    }
    book.save(path).map_err(fail)
}

/// A file name any system takes. Long names lose their middle, never the ending.
pub fn safe_name(s: &str) -> String {
    let name: String = nfc(s).chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { '_' } else { c }).collect();
    let name = name.trim().trim_start_matches('.').trim_end_matches(['.', ' ']);
    let (stem, end) = match name.rfind('.') {
        Some(at) if name.len() - at <= 6 => name.split_at(at),
        _ => (name, ""),
    };
    let mut stem = stem.to_string();
    while stem.len() + end.len() > FILE_MAX {
        stem.pop();
    }
    let device = ["CON", "PRN", "AUX", "NUL", "COM1", "LPT1"].contains(&stem.to_uppercase().as_str());
    if stem.is_empty() || device { format!("_{stem}{end}") } else { stem + end }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calamine::{Data, Reader, Xlsx, open_workbook};

    fn t(s: &str) -> Cell {
        Cell::Text(s.into())
    }

    #[test]
    fn what_is_written_reads_back() {
        let rows = vec![
            vec![t("운영비"), t("일반수용비"), Cell::Won(12_000_000), Cell::Rate(1.092)],
            vec![t("운영비"), t("임차료"), Cell::Won(-1_100_000), Cell::Empty],
            vec![t("여비"), t("=1+2"), Cell::Won(0), Cell::Rate(f64::NAN)],
            vec![t("합계"), t(""), Cell::Won(999_999_999_999), Cell::Rate(0.92)],
        ];
        let head = ["비목", "세목", "금액", "집행률"].map(String::from).to_vec();
        let sheets = [
            Sheet { name: "총괄/명세서".into(), head: head.clone(), rows, bold: vec![3], merge: vec![0], notes: vec!["업무 참고용입니다.".into(), "@둘째".into()] },
            Sheet { name: "총괄 명세서".into(), head, rows: vec![], ..Sheet::default() },
            Sheet { name: "".into(), rows: vec![vec![t("+1"), t("-1"), t("@a\u{1}")]], ..Sheet::default() },
        ];
        let dir = std::env::temp_dir().join(format!("subsidy_settlement-{}", crate::util::batch()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("표.xlsx");
        write(&path, &sheets).unwrap();
        let mut book: Xlsx<_> = open_workbook(&path).unwrap();
        assert_eq!(book.sheet_names(), ["총괄 명세서", "총괄 명세서 (2)", "_"]);
        let one = book.worksheet_range("총괄 명세서").unwrap();
        let at = |r, c| one.get_value((r, c)).cloned().unwrap_or_default();
        assert_eq!(at(0, 3), Data::String("집행률".into()));
        assert_eq!(at(1, 2), Data::Float(12_000_000.0));
        assert_eq!(at(1, 3), Data::Float(1.092));
        // The second row of a merged cell is blank.
        assert_eq!((at(1, 0), at(2, 0)), (Data::String("운영비".into()), Data::Empty));
        assert_eq!(at(3, 1), Data::String("=1+2".into()));
        assert_eq!(at(3, 3), Data::Empty);
        assert_eq!(at(4, 2), Data::Float(999_999_999_999.0));
        assert_eq!((at(6, 0), at(7, 0)), (Data::String("업무 참고용입니다.".into()), Data::String("@둘째".into())));
        assert_eq!(book.worksheet_formula("총괄 명세서").unwrap().used_cells().count(), 0);
        assert_eq!(book.merge_cells_by_sheet_name("총괄 명세서").unwrap().len(), 1);
        let last = book.worksheet_range("_").unwrap();
        assert_eq!(last.get_value((0, 2)), Some(&Data::String("@a".into())));
        // Our own reader sees the same table.
        assert_eq!(crate::extract::rows(&path, "표.xlsx").unwrap()[2], ["", "임차료", "-1100000", ""]);
        assert_eq!(write(Path::new("/nowhere/a.xlsx"), &sheets), Err(user("error.storage")));
        write(&dir.join("빈.xlsx"), &[]).unwrap();
    }

    #[test]
    fn an_inner_column_merges_within_the_outer_one() {
        let rows = [("가", "x"), ("가", "x"), ("나", "x"), ("나", ""), ("나", "")].map(|(a, b)| vec![t(a), t(b)]).into();
        let sheet = Sheet { rows, merge: vec![0, 1], ..Sheet::default() };
        assert_eq!(runs(&sheet, 0), [(0, 1), (2, 4)]);
        assert_eq!(runs(&sheet, 1), [(0, 1)]);
    }

    #[test]
    fn names_that_are_not_allowed() {
        let long = "가".repeat(40);
        let first = sheet_name(&long, &[]);
        assert_eq!(first.chars().count(), 31);
        let second = sheet_name(&long, std::slice::from_ref(&first));
        assert!(second.ends_with(" (2)") && second.chars().count() == 31);
        assert_eq!(sheet_name("'a:b'", &[]), "a b");
        assert_eq!(sheet_name("ABC", &["abc".into()]), "ABC (2)");
        assert_eq!(sheet_name("History", &[]), "History_");
        assert_eq!(safe_name("배움터/총괄:표?.xlsx"), "배움터_총괄_표_.xlsx");
        assert_eq!(safe_name("  ..a. "), "a");
        assert_eq!(safe_name(""), "_");
        let name = safe_name(&format!("{}_20261230.xlsx", "가".repeat(100)));
        assert!(name.len() <= FILE_MAX && name.ends_with(".xlsx"));
    }

    #[test]
    fn columns_fit_their_text() {
        assert_eq!(width("가나ab"), 6);
        assert_eq!(cell_width(&Cell::Won(-1_100_000)), 10);
        assert_eq!(cell_width(&Cell::Won(100)), 3);
    }
}
