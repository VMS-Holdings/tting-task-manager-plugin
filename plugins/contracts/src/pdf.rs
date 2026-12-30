//! PDF files: their words with the place of each letter, and pictures of their pages.
use crate::rpc::{Out, user};
use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache, InterpreterSettings, SoftMask, interpret_page};
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::kurbo::{BezPath, Point, Rect};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use pdf_extract::{Dictionary, Document, MediaBox, Object, OutputDev, OutputError, Transform, output_doc_page};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;
use std::time::Duration;
use unicode_normalization::UnicodeNormalization;

/// Some files keep a reader busy for ever.
const WAIT: Duration = Duration::from_secs(60);

/// `x` runs from `from` to `to`; `y` is the line it stands on, counted from the top of the page.
#[derive(Clone, Debug, PartialEq)]
pub struct Letter {
    pub x: String,
    pub from: f64,
    pub to: f64,
    pub y: f64,
    pub size: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line(pub Vec<Letter>);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub w: f64,
    pub h: f64,
    pub lines: Vec<Line>,
}

impl Line {
    pub fn y(&self) -> f64 {
        self.0.first().map_or(0.0, |l| l.y)
    }
    pub fn size(&self) -> f64 {
        self.0.iter().map(|l| l.size).fold(0.0, f64::max)
    }
    pub fn from(&self) -> f64 {
        self.words().map(|l| l.from).fold(f64::MAX, f64::min)
    }
    pub fn to(&self) -> f64 {
        self.words().map(|l| l.to).fold(0.0, f64::max)
    }
    fn words(&self) -> impl Iterator<Item = &Letter> {
        self.0.iter().filter(|l| !l.x.trim().is_empty())
    }

    /// A small gap between letters is a space, a wide one a tab.
    pub fn text(&self) -> String {
        let mut out = String::new();
        let mut end: Option<f64> = None;
        for l in &self.0 {
            let gap = end.map_or(0.0, |e| l.from - e);
            if gap > l.size * 2.0 {
                out.truncate(out.trim_end().len());
                out.push('\t');
            } else if gap > l.size * 0.15 && !l.x.starts_with(' ') && !out.ends_with([' ', '\t']) {
                out.push(' ');
            }
            out += &l.x;
            end = Some(l.to);
        }
        out
    }
}

impl Page {
    /// Letters come as they were drawn: mostly line by line, though a right edge may be drawn after the left one.
    fn put(&mut self, mut l: Letter) {
        l.x = plain(&l.x);
        if l.x.is_empty() || l.x.chars().all(|c| c.is_control()) {
            return;
        }
        match self.lines.last_mut() {
            Some(line) if (line.y() - l.y).abs() < line.size().max(l.size) * 0.5 => line.0.push(l),
            _ => self.lines.push(Line(vec![l])),
        }
    }

    fn end(&mut self) {
        for line in &mut self.lines {
            line.0.sort_by(|a, b| a.from.total_cmp(&b.from));
        }
        self.lines.retain(|l| l.words().next().is_some());
    }
}

/// Fonts often name 月 or 日 by the sign of the same look in a dictionary's index, and fi by one joined letter.
fn plain(x: &str) -> String {
    let same_look = |c: char| matches!(c, '\u{2e80}'..='\u{2fdf}' | '\u{f900}'..='\u{fb06}' | '\u{a0}' | '\u{3000}');
    x.chars().flat_map(|c| if same_look(c) { std::iter::once(c).nfkc().collect() } else { vec![c] }).collect()
}

fn guard<T: Send + 'static>(work: impl FnOnce() -> Out<T> + Send + 'static) -> Out<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err(user("error.file_broken"))));
    });
    rx.recv_timeout(WAIT).unwrap_or_else(|_| Err(user("error.file_broken")))
}

fn open(bytes: Vec<u8>) -> Out<Pdf> {
    let pdf = Pdf::new(bytes).map_err(|e| user(if matches!(e, LoadPdfError::Decryption(_)) { "error.file_locked" } else { "error.file_broken" }))?;
    if pdf.pages().is_empty() { Err(user("error.file_broken")) } else { Ok(pdf) }
}

pub fn pages(bytes: Vec<u8>) -> Out<usize> {
    guard(move || Ok(open(bytes)?.pages().len()))
}

// ---------- pictures ----------
/// One page (from 1) as PNG, `width` dots wide. Gives the picture, its size and how many pages there are.
pub fn picture(bytes: Vec<u8>, n: usize, width: f64) -> Out<(Vec<u8>, u32, u32, usize)> {
    guard(move || {
        let pdf = open(bytes)?;
        let page = pdf.pages().get(n.wrapping_sub(1)).ok_or_else(|| user("error.gone"))?;
        let (w, h) = page.render_dimensions();
        // A very long page keeps to a size that can still be drawn.
        let scale = (width as f32 / w.max(1.0)).min(8000.0 / h.max(1.0));
        let look = PixmapSettings { x_scale: scale, y_scale: scale, bg_color: WHITE };
        let map = render(page, &RenderCache::new(), &InterpreterSettings::default(), &RenderSettings::default(), &look);
        let (w, h) = (map.width() as u32, map.height() as u32);
        Ok((map.into_png().map_err(|_| user("error.file_broken"))?, w, h, pdf.pages().len()))
    })
}

// ---------- letters ----------
struct Letters(Page);

impl<'a> Device<'a> for Letters {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for g in run.glyphs() {
            let width = match &**g {
                Glyph::Outline(o) => o.advance_width(),
                Glyph::Type3(t) => t.advance_width(),
            };
            let x = match g.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(s)) => s,
                None => continue,
            };
            let at = props.transform * g.transform();
            let (from, to, top) = (at * Point::ZERO, at * Point::new(width.unwrap_or(500.0) as f64, 0.0), at * Point::new(0.0, 1000.0));
            self.0.put(Letter { x, from: from.x.min(to.x), to: from.x.max(to.x), y: from.y, size: (from - top).hypot().clamp(1.0, 400.0) });
        }
    }
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// Every page with the letters where they are drawn.
pub fn drawn(bytes: Vec<u8>) -> Out<Vec<Page>> {
    guard(move || {
        let pdf = open(bytes)?;
        let cache = InterpreterCache::new();
        let mut all = vec![];
        for p in pdf.pages().iter() {
            let (w, h) = p.render_dimensions();
            let (w, h) = (w as f64, h as f64);
            let mut out = Letters(Page { w, h, lines: vec![] });
            // What was read of a page before it went wrong still counts.
            let _ = catch_unwind(AssertUnwindSafe(|| {
                let start = p.initial_transform(true).to_kurbo();
                let mut cx = Context::new(start, Rect::new(0.0, 0.0, w, h), &cache, p.xref(), InterpreterSettings::default());
                interpret_page(p, &mut cx, &mut out);
            }));
            out.0.end();
            all.push(out.0);
        }
        Ok(all)
    })
}

// ---------- words ----------
#[derive(Default)]
struct Written(Page);

impl OutputDev for Written {
    fn begin_page(&mut self, _: u32, b: &MediaBox, _: Option<(f64, f64, f64, f64)>) -> Result<(), OutputError> {
        (self.0.w, self.0.h) = (b.urx - b.llx, b.ury - b.lly);
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn output_character(&mut self, at: &Transform, width: f64, _: f64, font_size: f64, c: &str) -> Result<(), OutputError> {
        let size = (at.m22 * font_size).abs().max(1.0);
        self.0.put(Letter { x: c.into(), from: at.m31, to: at.m31 + width * (at.m11 * font_size).abs(), y: self.0.h - at.m32, size });
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
}

/// The reader takes `first last width` of a font's widths for something else, and every letter lands on the one before.
/// `first [width …]` says the same and is read right.
fn spell_out_widths(doc: &mut Document) {
    let widths = |d: &Dictionary| -> Option<Vec<Object>> { d.get(b"W").ok().and_then(|w| doc.dereference(w).ok()).and_then(|(_, w)| w.as_array().ok()).cloned() };
    let spelled = |w: Vec<Object>| {
        let (mut out, mut i) = (vec![], 0);
        while i + 1 < w.len() {
            match (&w[i], &w[i + 1], w.get(i + 2)) {
                (first, list, _) if doc.dereference(list).is_ok_and(|(_, l)| l.as_array().is_ok()) => {
                    out.extend([first.clone(), doc.dereference(list).map_or(Object::Null, |(_, l)| l.clone())]);
                    i += 2;
                }
                (Object::Integer(a), Object::Integer(b), Some(width)) => {
                    let n = (b - a + 1).clamp(0, 65536) as usize;
                    out.extend([Object::Integer(*a), Object::Array(vec![width.clone(); n])]);
                    i += 3;
                }
                _ => break,
            }
        }
        out
    };
    let fixed: Vec<_> = doc.objects.iter().filter_map(|(id, o)| Some((*id, spelled(widths(o.as_dict().ok()?)?)))).collect();
    for (id, w) in fixed {
        if let Some(d) = doc.objects.get_mut(&id).and_then(|o| o.as_dict_mut().ok()) {
            d.set("W", w);
        }
    }
}

fn written(bytes: Vec<u8>) -> Out<Vec<Page>> {
    guard(move || {
        let mut doc = Document::load_mem(&bytes).map_err(|_| user("error.file_broken"))?;
        if doc.is_encrypted() && doc.decrypt("").is_err() {
            return Err(user("error.file_locked"));
        }
        spell_out_widths(&mut doc);
        let page = |n: u32| {
            let mut out = Written::default();
            let _ = catch_unwind(AssertUnwindSafe(|| output_doc_page(&doc, &mut out, n)));
            out.0.end();
            out.0
        };
        Ok(doc.get_pages().into_keys().map(page).collect())
    })
}

/// The words of a file. Some old Korean and Japanese files keep the names of their letters where only the second reader looks.
pub fn words(bytes: Vec<u8>) -> Out<Vec<Page>> {
    let letters = |all: &[Page]| all.iter().flat_map(|p| &p.lines).map(|l| l.words().count()).sum::<usize>();
    let first = drawn(bytes.clone())?;
    if letters(&first) >= 20 {
        return Ok(first);
    }
    Ok(written(bytes).ok().filter(|p| letters(p) > letters(&first)).unwrap_or(first))
}

const QUOTES: &str = "\"'“”‘’「」『』«»";

/// Where words stand on their page: the page (from 1) and a box for each line, as parts of the page's size. Spaces and the look of
/// quotation marks do not count.
pub fn find(pages: &[Page], quote: &str) -> Option<(usize, Vec<[f64; 4]>)> {
    let bare = |x: &str| x.chars().filter(|c| !c.is_whitespace() && !QUOTES.contains(*c)).collect::<Vec<_>>();
    let want = bare(quote);
    if want.is_empty() {
        return None;
    }
    pages.iter().enumerate().find_map(|(n, p)| {
        let all: Vec<(char, usize, &Letter)> = p.lines.iter().enumerate().flat_map(|(i, l)| l.0.iter().flat_map(move |x| bare(&x.x).into_iter().map(move |c| (c, i, x)))).collect();
        let at = all.windows(want.len()).position(|w| w.iter().zip(&want).all(|(a, b)| a.0 == *b))?;
        let mut boxes: Vec<(usize, f64, f64, f64, f64)> = vec![];
        for (_, line, l) in &all[at..at + want.len()] {
            match boxes.last_mut().filter(|b| b.0 == *line) {
                Some(b) => (b.1, b.2, b.4) = (b.1.min(l.from), b.2.max(l.to), b.4.max(l.size)),
                None => boxes.push((*line, l.from, l.to, l.y, l.size)),
            }
        }
        let part = |v: f64, of: f64| (v / of.max(1.0)).clamp(0.0, 1.0);
        Some((n + 1, boxes.into_iter().map(|(_, from, to, y, size)| [part(from, p.w), part(y - size, p.h), part(to - from, p.w), part(size * 1.3, p.h)]).collect()))
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A PDF of words at places, in a font that is not in the file: 12 points, Korean letters as wide as they are high.
    pub fn paper(pages: &[&[(i32, i32, &str)]]) -> Vec<u8> {
        let mut parts: Vec<String> = vec![String::new(); 6];
        let mut kids = vec![];
        for lines in pages {
            let body: String = lines.iter().map(|(x, y, t)| format!("BT /F1 12 Tf {x} {y} Td <{}> Tj ET\n", t.encode_utf16().map(|u| format!("{u:04X}")).collect::<String>())).collect();
            parts.push(format!("<< /Length {} >>\nstream\n{body}endstream", body.len()));
            parts.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>", parts.len() - 1));
            kids.push(format!("{} 0 R", parts.len() - 1));
        }
        parts[1] = "<< /Type /Catalog /Pages 2 0 R >>".into();
        parts[2] = format!("<< /Type /Pages /Count {} /Kids [{}] >>", kids.len(), kids.join(" "));
        parts[3] = "<< /Type /Font /Subtype /Type0 /BaseFont /Made /Encoding /Identity-H /DescendantFonts [4 0 R] /ToUnicode 5 0 R >>".into();
        parts[4] = "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Made /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 1000 /W [32 126 500] >>".into();
        let map = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /U def /CMapType 2 def\n1 begincodespacerange <0000> <FFFF> endcodespacerange\n1 beginbfrange <0000> <FFFF> <0000> endbfrange\nendcmap end end";
        parts[5] = format!("<< /Length {} >>\nstream\n{map}\nendstream", map.len());
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut at = vec![];
        for (n, p) in parts.iter().enumerate().skip(1) {
            at.push(out.len());
            out.extend(format!("{n} 0 obj\n{p}\nendobj\n").bytes());
        }
        let start = out.len();
        let rows: String = at.iter().map(|a| format!("{a:010} 00000 n \n")).collect();
        out.extend(format!("xref\n0 {0}\n0000000000 65535 f \n{rows}trailer << /Size {0} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF", parts.len()).bytes());
        out
    }

    #[test]
    fn reads_letters_with_their_places() {
        let pages = words(paper(&[&[(50, 700, "금액은 1,000원"), (400, 700, "2026"), (50, 680, "⽉⽇ ﬁ")]])).unwrap();
        let lines: Vec<String> = pages[0].lines.iter().map(Line::text).collect();
        assert_eq!(lines, ["금액은 1,000원\t2026", "月日 fi"]);
        let l = &pages[0].lines[0].0[1];
        assert_eq!((l.from.round(), l.to.round(), l.y.round(), l.size.round()), (62.0, 74.0, 142.0, 12.0));
        assert_eq!(find(&pages, "“금액은”  1,000").unwrap().0, 1);
        assert_eq!(find(&pages, "금액은 9"), None);
        assert_eq!(find(&pages, " "), None);
    }

    #[test]
    fn a_broken_file_is_told() {
        for b in [b"%PDF-1.7".to_vec(), vec![0; 10], paper(&[&[]])[..200].to_vec()] {
            assert_eq!(pages(b).unwrap_err().1, "error.file_broken");
        }
        let (png, w, h, n) = picture(paper(&[&[(50, 700, "글")], &[]]), 1, 300.0).unwrap();
        assert_eq!((&png[1..4], w, h, n), (&b"PNG"[..], 300, 424, 2));
    }


    /// Real files: `PDFS=<folder> cargo test real -- --nocapture` shows how they are read.
    #[test]
    fn real() {
        let Ok(dir) = std::env::var("PDFS") else { return };
        for f in std::fs::read_dir(dir).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "pdf")) {
            let b = std::fs::read(f.path()).unwrap();
            println!("#### {:?}\n{}", f.path(), crate::files::flow(&words(b).unwrap()));
        }
    }
}
