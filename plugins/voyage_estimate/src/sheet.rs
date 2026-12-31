//! The content of `paper.rs` as an Excel file: a sheet for each option, values instead of formulas, numbers as numbers.
use crate::paper::{Block, Cell, Doc, Table};
use crate::pdf::width;
use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook, Worksheet, XlsxError};

const NAME_MOST: usize = 31;
const MAIN: Color = Color::RGB(0x1f5f99);
const TINT: Color = Color::RGB(0xeef3f8);

/// Excel takes no `[]:*?/\` in the name of a sheet, no quote at its ends, and no name twice, whatever its case.
fn sheet_name(name: &str, taken: &[String]) -> String {
    let clean: String = name.chars().map(|c| if c.is_control() || "[]:*?/\\".contains(c) { ' ' } else { c }).collect();
    let clean = clean.trim_matches(|c: char| c == '\'' || c.is_whitespace());
    let clean = if clean.is_empty() || clean.eq_ignore_ascii_case("history") { "Sheet" } else { clean };
    let cut = |most: usize| {
        let mut units = 0;
        clean.chars().take_while(|c| { units += c.len_utf16(); units <= most }).collect::<String>().trim_end_matches(['\'', ' ']).to_string()
    };
    (1..).map(|n| if n == 1 { cut(NAME_MOST) } else { let end = format!(" ({n})"); cut(NAME_MOST - end.len()) + &end })
        .find(|n| !taken.iter().any(|t| t.to_lowercase() == n.to_lowercase())).unwrap_or_default()
}

struct Page<'a> {
    sheet: &'a mut Worksheet,
    row: u32,
    wide: Vec<f64>,
}

impl Page<'_> {
    /// Text is never read as a formula, whatever it begins with.
    fn text(&mut self, col: u16, s: &str, f: &Format) -> Result<(), XlsxError> {
        let f = if s.starts_with(['=', '+', '-', '@']) { f.clone().set_quote_prefix() } else { f.clone() };
        self.sheet.write_string_with_format(self.row, col, s.chars().take(32_000).collect::<String>(), &f).map(|_| ())
    }

    fn cell(&mut self, col: u16, c: &Cell, f: &Format) -> Result<(), XlsxError> {
        let long = match c {
            Cell::None => { self.sheet.write_blank(self.row, col, f)?; 0.0 }
            Cell::Text(s) => { self.text(col, s, f)?; width(s, 11.0, false) }
            Cell::Num(x, d, mark, good) => {
                let plain = if *d == 0 { "#,##0".to_string() } else { format!("#,##0.{}", "0".repeat(*d)) };
                let shape = if *mark { format!("{plain}\" *\"") } else { plain };
                let mut f = f.clone().set_num_format(shape).set_align(FormatAlign::Right);
                if *good == Some(false) { f = f.set_font_color(Color::RGB(0xb3372b)); }
                if *good == Some(true) { f = f.set_font_color(Color::RGB(0x1f7a4d)); }
                // As many digits as the paper shows, without the dust of the calculation.
                let m = 10f64.powi(*d as i32);
                let x = (x.abs() * m * (1.0 + f64::EPSILON)).round() / m * if *x < 0.0 { -1.0 } else { 1.0 };
                self.sheet.write_number_with_format(self.row, col, x + 0.0, &f)?;
                width(&format!("{x:.d$}"), 13.0, false)
            }
            Cell::Time(t, utc) => {
                let f = f.clone().set_num_format(if *utc { "yyyy-mm-dd hh:mm\" UTC\"" } else { "yyyy-mm-dd hh:mm" }).set_align(FormatAlign::Left);
                // Excel counts days from the end of 1899.
                let days = t.and_utc().timestamp() as f64 / 86_400.0 + 25_569.0;
                self.sheet.write_number_with_format(self.row, col, days, &f)?;
                100.0
            }
        };
        self.widen(col, long);
        Ok(())
    }

    fn widen(&mut self, col: u16, points: f64) {
        let at = usize::from(col);
        if self.wide.len() <= at {
            self.wide.resize(at + 1, 40.0);
        }
        self.wide[at] = self.wide[at].max(points.min(230.0));
    }

    fn table(&mut self, t: &Table) -> Result<(), XlsxError> {
        self.text(0, &t.title, &Format::new().set_bold().set_font_color(MAIN))?;
        self.row += 1;
        if t.cols.iter().any(|c| !c.0.is_empty()) {
            for (i, (head, right)) in t.cols.iter().enumerate() {
                let f = Format::new().set_background_color(TINT).set_border_bottom(FormatBorder::Thin).set_align(if *right { FormatAlign::Right } else { FormatAlign::Left });
                self.text(i as u16, head, &f)?;
                self.widen(i as u16, width(head, 11.0, false));
            }
            self.row += 1;
        }
        for r in &t.rows {
            let mut f = Format::new();
            if r.total {
                f = f.set_bold().set_border_top(FormatBorder::Thin);
            }
            for (i, c) in r.cells.iter().enumerate() {
                let f = if r.under && i == 0 { f.clone().set_indent(1) } else { f.clone() };
                self.cell(i as u16, c, &f)?;
            }
            self.row += 1;
        }
        self.row += 1;
        Ok(())
    }

    fn doc(&mut self, d: &Doc, sample: &str) -> Result<(), XlsxError> {
        self.text(0, &d.title, &Format::new().set_bold().set_font_size(16))?;
        self.row += 1;
        self.text(0, &d.name, &Format::new().set_bold())?;
        self.row += 1;
        self.text(0, &format!("{} · {}", d.date, d.currency), &Format::new())?;
        self.row += 1;
        if d.sample {
            self.text(0, sample, &Format::new().set_bold().set_font_color(Color::RGB(0xb3372b)))?;
            self.row += 1;
        }
        self.row += 1;
        for b in &d.blocks {
            match b {
                Block::Table(t) => self.table(t)?,
                Block::Side(all) => all.iter().try_for_each(|t| self.table(t))?,
                Block::Band(items) => {
                    for (name, c) in items {
                        self.cell(0, &Cell::Text(name.clone()), &Format::new().set_bold())?;
                        self.cell(1, c, &Format::new().set_bold())?;
                        self.row += 1;
                    }
                    self.row += 1;
                }
                Block::Words(title, s) => {
                    self.text(0, title, &Format::new().set_bold().set_font_color(MAIN))?;
                    self.row += 1;
                    for s in s.lines() {
                        self.text(0, s, &Format::new())?;
                        self.row += 1;
                    }
                    self.row += 1;
                }
                // Its numbers are in the table before it.
                Block::Bars(_) => {}
            }
        }
        for (i, points) in self.wide.iter().enumerate() {
            self.sheet.set_column_width(i as u16, points / 5.6 + 2.0)?;
        }
        Ok(())
    }
}

/// `sample`: the word that marks a sample.
pub fn file(docs: &[Doc], sample: &str) -> Result<Vec<u8>, XlsxError> {
    let mut book = Workbook::new();
    let mut names: Vec<String> = vec![];
    for d in docs {
        let name = sheet_name(&d.name, &names);
        let sheet = book.add_worksheet();
        sheet.set_name(&name)?;
        names.push(name);
        Page { sheet, row: 0, wide: vec![] }.doc(d, sample)?;
    }
    book.save_to_buffer()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_a_sheet_as_excel_allows() {
        let taken = vec!["A b".to_string()];
        assert_eq!(sheet_name("a/b", &taken), "a b (2)");
        assert_eq!(sheet_name("'[]'", &[]), "Sheet");
        let long = "가".repeat(40);
        let first = sheet_name(&long, &[]);
        let second = sheet_name(&long, std::slice::from_ref(&first));
        assert!(first.chars().count() == 31 && second.chars().count() == 31 && second.ends_with(" (2)"));
    }
}
