//! The paper: laid out once here, and drawn the same on the screen and in the PDF.
mod docx;
mod flow;
mod font;
mod layout;
pub mod looks;
mod pdf;
#[cfg(test)]
pub mod tests;
mod text;

pub use docx::docx;
pub use flow::Paper;
pub use layout::count as count_lines;
pub use pdf::pdf;

use crate::doc::Doc;
use crate::text::Texts;
use std::path::Path;
use std::sync::RwLock;

static TEXTS: RwLock<Option<Texts>> = RwLock::new(None);

/// Reads the fonts and the words of the paper from the plugin's folder.
pub fn init(dir: &Path) {
    font::look_in(dir.join("ui").join("fonts"));
    *TEXTS.write().unwrap_or_else(|e| e.into_inner()) = Some(Texts::load(dir));
}

fn texts() -> Texts {
    TEXTS.read().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

/// The whole resume laid out. At most `most` pages are kept, `n` counts all of them.
pub fn lay(doc: &Doc, most: usize) -> Paper {
    let mut missing = vec![];
    let rows = layout::rows(doc, &texts(), &mut missing);
    let mut paper = flow::paginate(rows, &layout::sheet(doc), most);
    paper.missing = missing;
    paper
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fit {
    pub size: f64,
    pub line: f64,
    pub gap: f64,
    pub pages: usize,
}

/// Grows the text until the page is full, never below 9 pt. Seniors may take a second page. `None` when it does not fit.
pub fn fit(doc: &Doc) -> Option<Fit> {
    let senior = doc.about.level >= 4;
    fill(|size, line, gap| {
        let mut d = doc.clone();
        (d.look.size, d.look.line, d.look.gap) = (size, line, gap);
        lay(&d, 1).extent
    }, senior)
}

/// `extent` tells how many pages the words take at a size, a line height and a gap.
fn fill(extent: impl Fn(f64, f64, f64) -> f64, senior: bool) -> Option<Fit> {
    let at = |half: u32, line: u32, gap: u32| (9.0 + f64::from(half) * 0.5, f64::from(150 + 5 * line) / 100.0, f64::from(100 + 5 * gap) / 100.0);
    let grow = |most: f64| {
        let fits = |h, l, g| {
            let (size, line, gap) = at(h, l, g);
            extent(size, line, gap) <= most + 1e-6
        };
        let (mut h, mut l, mut g) = (0, 0, 0);
        if !fits(h, l, g) {
            return None;
        }
        while h < 4 && fits(h + 1, l, g) {
            h += 1;
        }
        while l < 7 && fits(h, l + 1, g + 1) {
            l += 1;
            g += 1;
        }
        while g < 19 && fits(h, l, g + 1) {
            g += 1;
        }
        let (size, line, gap) = at(h, l, g);
        Some(Fit { size, line, gap, pages: if most > 1.0 { 2 } else { 1 } })
    };
    grow(1.0).or_else(|| if senior { grow(1.92) } else { None })
}
