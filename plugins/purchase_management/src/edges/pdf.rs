//! Prints papers. First everything gets its place on pages, then the pages are drawn: only then is it known how many there are.
use super::fonts::{Drawn, Fonts, tidy};
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect};
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::surface::Surface;
use krilla::text::{GlyphId, KrillaGlyph};
use plugin_kit::rpc::{Out, user};

type Color = (u8, u8, u8);
const INK: Color = (0x26, 0x25, 0x24);
const QUIET: Color = (0x6b, 0x67, 0x63);
const LINE: Color = (0xd9, 0xd5, 0xd1);
const HEAD: Color = (0xf4, 0xf2, 0xef);

const LONG: f32 = 841.89;
const SHORT: f32 = 595.28;
const SIDE: f32 = 42.0;
const TOP: f32 = 42.0;
const BOTTOM: f32 = 50.0;
const TITLE: f32 = 19.0;
const LARGE: f32 = 11.5;
const BODY: f32 = 9.0;
/// Between the edge of a cell and its text.
const IN_X: f32 = 6.0;
const IN_Y: f32 = 5.0;
const HAIR: f32 = 0.6;

#[derive(Debug, Default)]
pub struct Paper {
    pub lang: String,
    /// Whose paper it is: the name, and lines under it.
    pub company: (String, Vec<String>),
    /// Side by side, each with its label.
    pub parties: Vec<(String, Vec<String>)>,
    pub title: String,
    pub number: String,
    pub facts: Vec<(String, String)>,
    pub columns: Vec<Column>,
    pub rows: Vec<Row>,
    /// The last one is the result.
    pub sums: Vec<(String, String)>,
    pub notes: Vec<(String, String)>,
    pub lying: bool,
}

#[derive(Debug)]
pub struct Column {
    pub label: String,
    pub number: bool,
}

#[derive(Debug)]
pub enum Row {
    /// The texts of the columns, and what stands small under the first.
    Cells(Vec<String>, String),
    Heading(String),
    Remark(String),
    Sum(Vec<String>),
}

fn lead(size: f32) -> f32 {
    (size * 1.45).ceil()
}

#[derive(Debug)]
enum Mark {
    Text { x: f32, y: f32, size: f32, bold: bool, color: Color, text: String },
    Box { x: f32, y: f32, w: f32, h: f32, color: Color },
}

fn is_wide_script(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x2FFF | 0x3001..=0x30FF | 0x31F0..=0x31FF | 0x3400..=0x9FFF | 0xF900..=0xFAFF | 0xFF01..=0xFFEF | 0x20000..=0x3FFFF)
}

/// Marks that do not begin a line.
fn stays_behind(c: char) -> bool {
    "、。，．・：；？！」』）】〉》〕］｝ー々ぁぃぅぇぉっゃゅょァィゥェォッャュョ,.)]}!?:;%".contains(c)
}

fn opens(c: char) -> bool {
    "「『（【〈《〔［｛([{".contains(c)
}

/// Lines no wider than `wide`. Breaks at spaces, between Chinese and Japanese characters, and inside a word only when it is longer
/// than a line.
fn wrap(fonts: &Fonts, text: &str, size: f32, bold: bool, wide: f32) -> Vec<String> {
    let mut out = vec![];
    for line in tidy(text).split('\n') {
        let chars: Vec<char> = line.trim_end().chars().collect();
        let (mut from, mut at, mut used, mut cut) = (0, 0, 0.0f32, None);
        while at < chars.len() {
            let c = chars[at];
            if at > from {
                let before = chars[at - 1];
                if before == ' ' || ((is_wide_script(c) || is_wide_script(before)) && !stays_behind(c) && !opens(before)) {
                    cut = Some(at);
                }
            }
            let w = fonts.find(c, bold).wide * size;
            if used + w > wide + 0.01 && at > from && c != ' ' {
                let end = cut.take().unwrap_or(at);
                out.push(chars[from..end].iter().collect::<String>().trim_end().to_string());
                from = end;
                used = fonts.width(&chars[from..at].iter().collect::<String>(), size, bold);
                continue;
            }
            used += w;
            at += 1;
        }
        out.push(chars[from..].iter().collect::<String>().trim_end().to_string());
    }
    while out.len() > 1 && out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    out
}

#[derive(Clone, Copy)]
struct Look {
    size: f32,
    bold: bool,
    color: Color,
}
const PLAIN: Look = Look { size: BODY, bold: false, color: INK };
const SOFT: Look = Look { size: BODY, bold: false, color: QUIET };
const STRONG: Look = Look { size: BODY, bold: true, color: INK };

struct Layout<'a> {
    fonts: &'a Fonts,
    pages: Vec<Vec<Mark>>,
    width: f32,
    height: f32,
    y: f32,
}

impl Layout<'_> {
    fn right(&self) -> f32 {
        self.width - SIDE
    }

    fn inside(&self) -> f32 {
        self.width - 2.0 * SIDE
    }

    fn end(&self) -> f32 {
        self.height - BOTTOM
    }

    fn mark(&mut self, mark: Mark) {
        if let Some(page) = self.pages.last_mut() {
            page.push(mark);
        }
    }

    fn page(&mut self) {
        self.pages.push(vec![]);
        self.y = TOP;
    }

    /// Goes on to the next page when less than `h` is left.
    fn room(&mut self, h: f32) {
        if self.y + h > self.end() && self.y > TOP {
            self.page();
        }
    }

    /// One line whose box begins at `y`.
    fn text(&mut self, x: f32, y: f32, text: &str, look: Look) {
        if !text.is_empty() {
            let y = y + (lead(look.size) - look.size) / 2.0 + look.size * 0.85;
            self.mark(Mark::Text { x, y, size: look.size, bold: look.bold, color: look.color, text: text.to_string() });
        }
    }

    fn text_right(&mut self, right: f32, y: f32, text: &str, look: Look) {
        let x = right - self.fonts.width(text, look.size, look.bold);
        self.text(x, y, text, look);
    }

    fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        self.mark(Mark::Box { x, y, w, h, color });
    }

    /// Lines under each other, broken at `wide`. Gives where they end.
    fn block(&mut self, x: f32, y: f32, wide: f32, text: &str, look: Look) -> f32 {
        let mut y = y;
        for line in wrap(self.fonts, text, look.size, look.bold, wide) {
            self.text(x, y, &line, look);
            y += lead(look.size);
        }
        y
    }
}

fn beginning(l: &mut Layout, p: &Paper) {
    let (name, lines) = &p.company;
    let wide = l.inside();
    if !name.is_empty() {
        l.y = l.block(SIDE, l.y, wide, name, Look { size: LARGE, ..STRONG });
    }
    for line in lines.iter().filter(|t| !t.is_empty()) {
        l.y = l.block(SIDE, l.y, wide, line, SOFT);
    }
    if l.y > TOP {
        l.y += 14.0;
    }
    let half = l.inside() / 2.0;
    let (from, mut end) = (l.y, l.y);
    for (n, (label, lines)) in p.parties.iter().enumerate() {
        let x = SIDE + n as f32 * half;
        let mut y = l.block(x, from, half - 16.0, label, SOFT);
        for (at, line) in lines.iter().filter(|t| !t.is_empty()).enumerate() {
            y = l.block(x, y, half - 16.0, line, if at == 0 { STRONG } else { PLAIN });
        }
        end = end.max(y);
    }
    l.y = end + if p.parties.is_empty() { 0.0 } else { 20.0 };
    let title = format!("{} {}", p.title, p.number);
    l.y = l.block(SIDE, l.y, wide, title.trim(), Look { size: TITLE, ..STRONG }) + 6.0;
    if p.facts.is_empty() {
        return;
    }
    let each = l.inside() / p.facts.len().max(4) as f32;
    let (from, mut end) = (l.y, l.y);
    for (n, (label, value)) in p.facts.iter().enumerate() {
        let x = SIDE + n as f32 * each;
        let y = l.block(x, from, each - 10.0, label, SOFT);
        end = end.max(l.block(x, y, each - 10.0, value, PLAIN));
    }
    l.y = end + 14.0;
}

struct Table<'a> {
    of: &'a [Column],
    /// Where each column begins and how wide it is.
    at: Vec<(f32, f32)>,
}

/// The columns side by side in `inside`. What is too much goes from the first column, then from all.
fn widths(fonts: &Fonts, p: &Paper, inside: f32) -> Vec<(f32, f32)> {
    let mut wide: Vec<f32> = p.columns.iter().map(|c| fonts.width(&c.label, BODY, true)).collect();
    for row in &p.rows {
        if let Row::Cells(cells, _) | Row::Sum(cells) = row {
            for (w, t) in wide.iter_mut().zip(cells) {
                *w = w.max(fonts.width(t, BODY, true));
            }
        }
    }
    wide.iter_mut().for_each(|w| *w += 2.0 * IN_X + 0.5);
    let others: f32 = wide.iter().skip(1).sum();
    if let Some(first) = wide.first_mut() {
        *first = (inside - others).max(first.min(130.0));
    }
    let by = inside / wide.iter().sum::<f32>();
    let mut x = SIDE;
    wide.into_iter().map(|w| {
        let w = if by < 1.0 { w * by } else { w };
        x += w;
        (x - w, w)
    }).collect()
}

impl Table<'_> {
    fn high(lines: usize) -> f32 {
        lines as f32 * lead(BODY) + 2.0 * IN_Y
    }

    fn cells(&self, l: &Layout, texts: &[String], bold: bool) -> Vec<Vec<String>> {
        texts.iter().zip(&self.at).map(|(t, (_, w))| wrap(l.fonts, t, BODY, bold, w - 2.0 * IN_X)).collect()
    }

    /// Lines `from` to `to` of a row of cells.
    fn put(&self, l: &mut Layout, cells: &[Vec<String>], from: usize, to: usize, look: impl Fn(usize) -> Look) {
        for ((c, (x, w)), lines) in self.of.iter().zip(&self.at).zip(cells) {
            for (n, line) in lines.iter().enumerate().take(to).skip(from) {
                let y = l.y + IN_Y + (n - from) as f32 * lead(BODY);
                if c.number { l.text_right(x + w - IN_X, y, line, look(n)) } else { l.text(x + IN_X, y, line, look(n)) }
            }
        }
    }

    fn head(&self, l: &mut Layout) {
        let labels: Vec<String> = self.of.iter().map(|c| c.label.clone()).collect();
        let cells = self.cells(l, &labels, true);
        let lines = cells.iter().map(Vec::len).max().unwrap_or(1);
        let (y, w) = (l.y, l.inside());
        l.fill(SIDE, y, w, Self::high(lines), HEAD);
        self.put(l, &cells, 0, lines, |_| STRONG);
        l.y += Self::high(lines);
    }

    fn next_page(&self, l: &mut Layout) {
        l.page();
        self.head(l);
    }

    fn line(l: &mut Layout, color: Color) {
        let (y, w) = (l.y, l.inside());
        l.fill(SIDE, y - HAIR, w, HAIR, color);
    }

    /// A row longer than a page goes on over the next one. `with`: how many lines have to stand under it on the same page.
    fn draw(&self, l: &mut Layout, row: &Row, with: usize) {
        let (cells, usual, look): (Vec<Vec<String>>, usize, Look) = match row {
            Row::Cells(texts, detail) => {
                let mut cells = self.cells(l, texts, false);
                let usual = cells.first().map_or(0, Vec::len);
                if let (Some(first), false) = (cells.first_mut(), detail.is_empty()) {
                    first.extend(wrap(l.fonts, detail, BODY, false, self.at[0].1 - 2.0 * IN_X));
                }
                (cells, usual, PLAIN)
            }
            Row::Sum(texts) => (self.cells(l, texts, true), usize::MAX, STRONG),
            Row::Heading(text) => (vec![wrap(l.fonts, text, BODY, true, l.inside() - 2.0 * IN_X)], usize::MAX, STRONG),
            Row::Remark(text) => (vec![wrap(l.fonts, text, BODY, false, l.inside() - 2.0 * IN_X)], usize::MAX, SOFT),
        };
        let count = cells.iter().map(Vec::len).max().unwrap_or(1);
        let whole = Self::high(count) + if with > 0 { Self::high(with) } else { 0.0 };
        let page = l.end() - TOP - 2.0 * Self::high(1);
        if l.y + whole > l.end() && (whole <= page || l.y + Self::high(3) > l.end()) {
            self.next_page(l);
        }
        let mut from = 0;
        while from < count {
            let fit = (((l.end() - l.y - 2.0 * IN_Y) / lead(BODY)).floor() as usize).max(1);
            let to = count.min(from + fit);
            let first = |n: usize| if n < usual { look } else { SOFT };
            if let Row::Heading(_) | Row::Remark(_) = row {
                for (n, line) in cells[0][from..to].iter().enumerate() {
                    l.text(SIDE + IN_X, l.y + IN_Y + n as f32 * lead(BODY), line, look);
                }
            } else {
                self.put(l, &cells[..1], from, to, first);
                let rest = Table { of: &self.of[1..], at: self.at[1..].to_vec() };
                rest.put(l, &cells[1..], from, to, |_| look);
            }
            l.y += Self::high(to - from);
            Self::line(l, LINE);
            from = to;
            if from < count {
                self.next_page(l);
            }
        }
    }
}

fn table(l: &mut Layout, p: &Paper) {
    if p.columns.is_empty() {
        return;
    }
    let t = Table { of: &p.columns, at: widths(l.fonts, p, l.inside()) };
    l.room(Table::high(1) * 3.0);
    t.head(l);
    for (n, row) in p.rows.iter().enumerate() {
        let under = matches!(row, Row::Heading(_)) && matches!(p.rows.get(n + 1), Some(Row::Cells(..)));
        t.draw(l, row, usize::from(under) * 2);
    }
}

fn sums(l: &mut Layout, p: &Paper) {
    let last = p.sums.len().saturating_sub(1);
    let look = |n: usize| if n == last { Look { size: LARGE, ..STRONG } } else { PLAIN };
    let wide = |f: &dyn Fn(usize) -> f32| (0..p.sums.len()).map(f).fold(0.0, f32::max);
    let values = wide(&|n| l.fonts.width(&p.sums[n].1, look(n).size, look(n).bold));
    let labels = wide(&|n| l.fonts.width(&p.sums[n].0, look(n).size, look(n).bold));
    let right = l.right() - IN_X;
    let x = (right - values - 28.0 - labels).max(SIDE);
    l.y += 10.0;
    l.room(p.sums.len() as f32 * (lead(BODY) + 3.0) + 14.0);
    for (n, (label, value)) in p.sums.iter().enumerate() {
        if n == last && n > 0 {
            let y = l.y + 2.0;
            l.fill(x, y, right - x, HAIR, LINE);
            l.y += 6.0;
        }
        let y = l.y;
        l.text(x, y, label, look(n));
        l.text_right(right, y, value, look(n));
        l.y += lead(look(n).size) + 3.0;
    }
}

/// Paragraphs may go on over pages. A label never stands alone at the end of one.
fn notes(l: &mut Layout, p: &Paper) {
    for (n, (label, text)) in p.notes.iter().filter(|(_, t)| !t.is_empty()).enumerate() {
        l.y += if n == 0 { 18.0 } else { 10.0 };
        let lines = wrap(l.fonts, text, BODY, false, l.inside());
        l.room(lead(BODY) * (1 + lines.len().min(2)) as f32);
        l.y = l.block(SIDE, l.y, l.inside(), label, SOFT);
        for line in lines {
            l.room(lead(BODY));
            let y = l.y;
            l.text(SIDE, y, &line, PLAIN);
            l.y += lead(BODY);
        }
    }
}

struct Printed {
    width: f32,
    height: f32,
    pages: Vec<Vec<Mark>>,
}

fn lay_out(fonts: &Fonts, p: &Paper) -> Printed {
    let (width, height) = if p.lying { (LONG, SHORT) } else { (SHORT, LONG) };
    let mut l = Layout { fonts, pages: vec![], width, height, y: 0.0 };
    l.page();
    beginning(&mut l, p);
    table(&mut l, p);
    if !p.sums.is_empty() {
        sums(&mut l, p);
    }
    notes(&mut l, p);
    let many = l.pages.len();
    for (n, page) in l.pages.iter_mut().enumerate() {
        let text = [p.number.clone(), format!("{} / {many}", n + 1)].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
        let x = (width - fonts.width(&text, 8.0, false)) / 2.0;
        page.push(Mark::Text { x, y: height - BOTTOM + 24.0, size: 8.0, bold: false, color: QUIET, text });
    }
    Printed { width, height, pages: l.pages }
}

fn paint(surface: &mut Surface, color: Color) {
    surface.set_fill(Some(Fill { paint: rgb::Color::new(color.0, color.1, color.2).into(), ..Fill::default() }));
}

/// Neighbours of the same font go together, so that the text can be found and copied.
fn write(surface: &mut Surface, fonts: &Fonts, x: f32, y: f32, size: f32, bold: bool, text: &str) {
    let mut x = x;
    let mut run: (String, Vec<KrillaGlyph>, Option<Drawn>) = (String::new(), vec![], None);
    let mut flush = |run: &mut (String, Vec<KrillaGlyph>, Option<Drawn>)| {
        let (text, glyphs, of) = std::mem::take(run);
        if let Some(d) = of {
            surface.draw_glyphs(Point::from_xy(x, y), &glyphs, d.face.font.clone(), &text, size, false);
            x += glyphs.iter().map(|g| g.x_advance).sum::<f32>() * size;
        }
    };
    for c in text.chars() {
        let d = fonts.find(c, bold);
        if run.2.is_some_and(|of| !std::ptr::eq(of.face, d.face)) {
            flush(&mut run);
        }
        let from = run.0.len();
        run.0.push(c);
        run.1.push(KrillaGlyph::new(GlyphId::new(d.glyph), d.wide, 0.0, 0.0, 0.0, from..run.0.len(), None));
        run.2 = Some(d);
    }
    flush(&mut run);
}

fn draw(surface: &mut Surface, fonts: &Fonts, mark: &Mark) {
    match mark {
        Mark::Text { x, y, size, bold, color, text } => {
            paint(surface, *color);
            write(surface, fonts, *x, *y, *size, *bold, text);
        }
        Mark::Box { x, y, w, h, color } => {
            paint(surface, *color);
            let mut path = PathBuilder::new();
            if let Some(rect) = Rect::from_xywh(*x, *y, *w, *h) {
                path.push_rect(rect);
            }
            if let Some(path) = path.finish() {
                surface.draw_path(&path);
            }
        }
    }
}

/// All papers in one file, each from a page of its own.
pub fn print(papers: &[Paper]) -> Out<Vec<u8>> {
    let mut document = krilla::Document::new();
    let failed = |e: String| {
        eprintln!("pdf: {e}");
        user("error.pdf")
    };
    if let Some(first) = papers.first() {
        document.set_metadata(Metadata::new().title(format!("{} {}", first.title, first.number).trim().to_string()).language(first.lang.clone()).authors(vec![first.company.0.clone()]));
    }
    for p in papers {
        let fonts = Fonts::new(&p.lang).ok_or_else(|| user("error.no_fonts"))?;
        let printed = lay_out(&fonts, p);
        for marks in &printed.pages {
            let settings = PageSettings::from_wh(printed.width, printed.height).ok_or_else(|| failed("size of the page".into()))?;
            let mut page = document.start_page_with(settings);
            let mut surface = page.surface();
            for mark in marks {
                draw(&mut surface, &fonts, mark);
            }
            surface.finish();
            page.finish();
        }
    }
    document.finish().map_err(|e| failed(format!("{e:?}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paper(rows: Vec<Row>) -> Paper {
        let column = |label: &str, number| Column { label: label.into(), number };
        Paper { lang: "ko".into(), title: "발주서".into(), number: "P00009".into(), company: ("바다길 카페".into(), vec!["주소".into()]), parties: vec![("받을 곳".into(), vec!["창고".into()]), ("공급처".into(), vec!["봄들 원두".into()])],
            facts: vec![("담당".into(), "김하나".into())], columns: vec![column("품목", false), column("수량", true), column("금액", true)], rows, sums: vec![("합계".into(), "₩1".into())], ..Paper::default() }
    }

    fn row(n: usize, detail: &str) -> Row {
        Row::Cells(vec![format!("원두{n}"), "1 kg".into(), "1,000".into()], detail.into())
    }

    fn pages(p: &Paper) -> Vec<Vec<String>> {
        let printed = lay_out(&Fonts::new("ko").unwrap(), p);
        printed.pages.iter().map(|marks| {
            marks.iter().filter_map(|m| if let Mark::Text { text, x, y, .. } = m {
                assert!(*x >= SIDE - 0.1 && *y < printed.height - 20.0, "{text} is outside");
                Some(text.clone())
            } else { None }).collect()
        }).collect()
    }

    fn has(page: &[String], text: &str) -> bool {
        page.iter().any(|t| t == text)
    }

    #[test]
    fn long_tables_repeat_their_head_and_number_the_pages() {
        let pages = pages(&paper((1..=90).map(|n| row(n, "")).collect()));
        assert!(pages.len() > 2);
        for (n, page) in pages.iter().enumerate() {
            assert!(has(page, "품목") && has(page, &format!("P00009 · {} / {}", n + 1, pages.len())), "page {n}");
        }
        assert_eq!(pages.iter().flatten().filter(|t| t.starts_with("원두")).count(), 90);
    }

    #[test]
    fn a_heading_stands_with_what_is_under_it() {
        for before in 10..40 {
            let mut rows: Vec<Row> = (1..=before).map(|n| row(n, "")).collect();
            rows.push(Row::Heading("소제목".into()));
            rows.extend((90..95).map(|n| row(n, "두 줄째")));
            assert!(pages(&paper(rows)).iter().any(|p| has(p, "소제목") && has(p, "원두90")), "after {before} rows");
        }
    }

    #[test]
    fn a_row_longer_than_a_page_goes_on() {
        let long = (0..200).map(|n| format!("줄{n}")).collect::<Vec<_>>().join("\n");
        let pages = pages(&paper(vec![row(1, "짧은 것"), row(2, &long), Row::Remark("끝".into())]));
        let all: Vec<&String> = pages.iter().flatten().filter(|t| t.starts_with('줄')).collect();
        assert_eq!((all.len(), all[199].as_str()), (200, "줄199"));
    }

    #[test]
    fn a_very_long_name_stays_in_its_column() {
        let mut p = paper(vec![Row::Cells(vec!["아주 긴 이름 ".repeat(30), "1,000,000 kg".into(), "9,007,199,254,740,991".into()], String::new())]);
        p.company.0 = "W".repeat(300);
        let printed = lay_out(&Fonts::new("ko").unwrap(), &p);
        let fonts = Fonts::new("ko").unwrap();
        for m in printed.pages.iter().flatten() {
            if let Mark::Text { x, text, size, bold, .. } = m {
                assert!(x + fonts.width(text, *size, *bold) <= SHORT - SIDE + 1.0, "{text}");
            }
        }
    }

    #[test]
    fn lines_break_where_a_reader_expects_it() {
        let fonts = Fonts::new("ko").unwrap();
        let wide = |t: &str| fonts.width(t, 10.0, false) + 0.5;
        assert_eq!(wrap(&fonts, "사무용 의자 여덟 개", 10.0, false, wide("사무용 의자 여")), ["사무용 의자", "여덟 개"]);
        assert_eq!(wrap(&fonts, "納品後七日以内。", 10.0, false, wide("納品後七日以内")), ["納品後七日以", "内。"]);
        assert_eq!(wrap(&fonts, "가\n\n나\n", 10.0, false, 100.0), ["가", "", "나"]);
    }
}
