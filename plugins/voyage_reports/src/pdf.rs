//! Draws the pages of `paper` into a PDF with letters that can be selected, and turns the pages of a PDF into pictures.
use crate::fonts;
use crate::paper::{
    self, Block, Cell, LINE, Look, MARGIN, NOTE, PAD, PAGE, Paper, ROW, Row, SMALL, Table, WIDE,
    wrap,
};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect, Transform};
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::surface::Surface;
use plugin_kit::rpc::{Out, user};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;
use std::time::Duration;

/// A4 on its side, in points; the paper is laid out in dots of 1/96 inch.
const SCALE: f32 = 0.75;
/// For one page, on a slow computer.
const PAGE_TIME: Duration = Duration::from_secs(120);
const INK: u32 = 0x001C_1B1A;
const SOFT: u32 = 0x005B_5855;
const EDGE: u32 = 0x008D_8A86;
const HEAD: u32 = 0x00E6_EFF0;
const COUNT: u32 = 0x00F3_F2EE;

struct Pen<'a, 'b> {
    on: &'a mut Surface<'b>,
    lang: &'a str,
}

fn fill(color: u32) -> Fill {
    let [_, r, g, b] = color.to_be_bytes();
    Fill {
        paint: rgb::Color::new(r, g, b).into(),
        ..Fill::default()
    }
}

#[derive(Clone, Copy)]
struct Type {
    size: f32,
    weight: u16,
    slanted: bool,
    color: u32,
}

const PLAIN: Type = Type {
    size: SMALL,
    weight: 400,
    slanted: false,
    color: INK,
};

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Left,
    Middle,
    Right,
}

impl Pen<'_, '_> {
    fn area(&mut self, x: f32, y: f32, w: f32, h: f32, color: u32) {
        let mut path = PathBuilder::new();
        if let Some(r) = Rect::from_xywh(x, y, w, h) {
            path.push_rect(r);
            self.on.set_fill(Some(fill(color)));
            if let Some(p) = path.finish() {
                self.on.draw_path(&p);
            }
        }
    }

    fn frame(&mut self, x: f32, y: f32, w: f32, h: f32, top: f32) {
        self.area(x, y - top / 2.0, w, top, if top > 1.0 { INK } else { EDGE });
        self.area(x, y + h - 0.5, w, 1.0, EDGE);
        self.area(x - 0.5, y, 1.0, h, EDGE);
        self.area(x + w - 0.5, y, 1.0, h, EDGE);
    }

    /// One line in a place `wide` dots wide; `y` is where the letters stand. A line that is too long gets smaller.
    fn line(&mut self, text: &str, x: f32, y: f32, wide: f32, side: Side, t: Type) {
        let full = fonts::width(self.lang, t.weight, t.size, text);
        let size = if full > wide && full > 0.0 {
            (t.size * wide / full).max(5.0)
        } else {
            t.size
        };
        let width = fonts::width(self.lang, t.weight, size, text);
        let mut at = match side {
            Side::Left => x,
            Side::Middle => x + (wide - width) / 2.0,
            Side::Right => x + wide - width,
        };
        self.on.set_fill(Some(fill(t.color)));
        for run in fonts::runs(self.lang, t.weight, text) {
            if t.slanted {
                // Fonts of East Asia have no slanted letters, so the plain ones lean.
                self.on
                    .push_transform(&Transform::from_row(1.0, 0.0, -0.2, 1.0, 0.2 * y, 0.0));
            }
            self.on.draw_glyphs(
                Point::from_xy(at, y),
                &run.glyphs,
                run.font,
                text,
                size,
                false,
            );
            if t.slanted {
                self.on.pop();
            }
            at += size * run.width;
        }
    }

    fn cell(&mut self, c: &Cell, total: bool, (x, y, w, h): (f32, f32, f32, f32)) {
        let color = match c.look {
            Look::Head => Some(HEAD),
            Look::Count => Some(COUNT),
            _ => None,
        };
        if let Some(color) = color {
            self.area(x, y, w, h, color);
        }
        self.frame(x, y, w, h, if total { 2.0 } else { 1.0 });
        let weight = paper::weight(c.look, total);
        let t = Type {
            weight,
            slanted: c.look == Look::Count,
            ..PLAIN
        };
        let (side, pad) = match c.look {
            Look::Head => (Side::Middle, 2.0),
            Look::Left => (Side::Left, PAD),
            _ => (Side::Right, PAD),
        };
        let numbers = matches!(c.look, Look::Plain | Look::Count);
        let lines = if numbers {
            vec![c.text.clone()]
        } else {
            wrap(
                self.lang,
                weight,
                SMALL,
                &c.text,
                w - 2.0 * PAD,
                c.look == Look::Head,
            )
        };
        let mut at = y + (h - lines.len() as f32 * LINE) / 2.0 + 11.0;
        for l in &lines {
            self.line(l, x + pad, at, w - 2.0 * pad, side, t);
            at += LINE;
        }
    }

    fn rows(&mut self, t: &Table, rows: &[Row], mut y: f32) -> f32 {
        let at = paper::places(rows, t.cols.len());
        for (i, (r, at)) in rows.iter().zip(at).enumerate() {
            for (c, from) in r.cells.iter().zip(at) {
                let x = MARGIN.0 + t.cols[..from].iter().sum::<f32>();
                let w: f32 = t.cols[from..from + c.wide].iter().sum();
                // A cell cut off by the end of the page is as tall as what is left of it.
                let h: f32 = rows[i..].iter().take(c.tall).map(|r| r.height).sum();
                self.cell(c, r.total, (x, y, w, h));
            }
            y += r.height;
        }
        y
    }

    fn pairs(&mut self, rows: &[(String, String)], x: f32, y: f32, wide: f32) {
        let (name, value) = (
            Type {
                size: NOTE,
                ..PLAIN
            },
            Type {
                size: NOTE,
                weight: 600,
                ..PLAIN
            },
        );
        let left = rows
            .iter()
            .map(|(k, _)| fonts::width(self.lang, 400, NOTE, k))
            .fold(0.0, f32::max)
            .min(wide * 0.6)
            + 12.0;
        for (i, (k, v)) in rows.iter().enumerate() {
            let y = y + i as f32 * paper::TOP_ROW + 13.0;
            self.line(k, x, y, left - 6.0, Side::Left, name);
            self.line(v, x + left, y, wide - left, Side::Left, value);
        }
    }

    fn block(&mut self, b: &Block, y: f32) {
        let x = MARGIN.0;
        match b {
            Block::Title(t) => self.line(
                t,
                x,
                y + 20.0,
                WIDE,
                Side::Middle,
                Type {
                    size: 20.0,
                    weight: 700,
                    ..PLAIN
                },
            ),
            Block::Top { left, mid, boxes } => {
                self.pairs(left, x, y, 230.0);
                self.pairs(
                    mid,
                    x + 250.0,
                    y,
                    WIDE - 250.0 - if boxes.is_empty() { 0.0 } else { 350.0 },
                );
                let w = 330.0 / boxes.len().max(1) as f32;
                for (i, name) in boxes.iter().enumerate() {
                    let at = x + WIDE - 330.0 + i as f32 * w;
                    self.cell(
                        &Cell {
                            text: name.clone(),
                            look: Look::Head,
                            wide: 1,
                            tall: 1,
                            report: None,
                            num: None,
                        },
                        false,
                        (at, y, w, ROW),
                    );
                    self.frame(at, y + ROW, w, 44.0, 1.0);
                }
            }
            Block::Caption(t) => self.line(
                t,
                x,
                y + 23.0,
                WIDE,
                Side::Left,
                Type {
                    size: 13.0,
                    weight: 700,
                    ..PLAIN
                },
            ),
            Block::Table(t) => {
                let y = self.rows(t, &t.head, y);
                self.rows(t, &t.rows, y);
            }
            Block::Note(lines) => {
                for (i, l) in lines.iter().enumerate() {
                    self.line(
                        l,
                        x,
                        y + 10.0 + i as f32 * (LINE + 3.0) + 11.0,
                        WIDE,
                        Side::Left,
                        Type {
                            size: NOTE,
                            ..PLAIN
                        },
                    );
                }
            }
            Block::Break => {}
        }
    }
}

/// Every word that would be drawn.
fn words(pages: &[Vec<Block>]) -> Vec<&str> {
    let pair = |p: &'_ [(String, String)]| -> Vec<(usize, bool)> {
        (0..p.len()).flat_map(|i| [(i, false), (i, true)]).collect()
    };
    let mut out: Vec<&str> = vec![];
    for b in pages.iter().flatten() {
        match b {
            Block::Title(t) | Block::Caption(t) => out.push(t),
            Block::Top { left, mid, boxes } => {
                for list in [left, mid] {
                    out.extend(pair(list).into_iter().map(|(i, second)| {
                        if second {
                            list[i].1.as_str()
                        } else {
                            list[i].0.as_str()
                        }
                    }));
                }
                out.extend(boxes.iter().map(String::as_str));
            }
            Block::Table(t) => out.extend(
                t.head
                    .iter()
                    .chain(&t.rows)
                    .flat_map(|r| &r.cells)
                    .map(|c| c.text.as_str()),
            ),
            Block::Note(lines) => out.extend(lines.iter().map(String::as_str)),
            Block::Break => {}
        }
    }
    out
}

pub fn write(lang: &str, paper: &Paper) -> Out<Vec<u8>> {
    let pages = paper.pages();
    // A paper with holes in it is worse than none.
    if words(&pages).iter().any(|w| fonts::lacks(lang, 400, w)) {
        return Err(user("error.font"));
    }
    let failed = |e: String| {
        eprintln!("pdf: {e}");
        user("error.failed")
    };
    let mut document = Document::new();
    for (i, blocks) in pages.iter().enumerate() {
        let size = PageSettings::from_wh(PAGE.0 * SCALE, PAGE.1 * SCALE)
            .ok_or_else(|| failed("page size".into()))?;
        let mut sheet = document.start_page_with(size);
        let mut on = sheet.surface();
        on.push_transform(&Transform::from_scale(SCALE, SCALE));
        let mut pen = Pen { on: &mut on, lang };
        let mut y = MARGIN.1;
        for b in blocks {
            pen.block(b, y);
            y += b.height();
        }
        pen.line(
            &paper.number(i + 1, pages.len()),
            MARGIN.0,
            PAGE.1 - MARGIN.1 + 2.0,
            WIDE,
            Side::Right,
            Type {
                size: 10.0,
                color: SOFT,
                ..PLAIN
            },
        );
        on.pop();
        on.finish();
        sheet.finish();
    }
    document.set_metadata(
        Metadata::new()
            .language(lang.to_string())
            .title(paper.title.clone()),
    );
    document.finish().map_err(|e| failed(format!("{e:?}")))
}

/// The first `most` pages as PNG. A file of another program may be anything, so what goes wrong in it stays in its thread.
pub fn pictures(bytes: &[u8], most: usize) -> Out<Vec<Vec<u8>>> {
    let bytes = bytes.to_vec();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let failed = tx.clone();
        let work = move || -> Option<()> {
            let pdf = Pdf::new(bytes).ok()?;
            for page in pdf.pages().iter().take(most) {
                let (w, h) = page.render_dimensions();
                // Letters of 8 points stay readable, and a page as long as a wall can still be drawn.
                let scale = (2246.0 / w.max(1.0)).min(8000.0 / h.max(1.0));
                let look = PixmapSettings {
                    x_scale: scale,
                    y_scale: scale,
                    bg_color: WHITE,
                };
                let png = render(
                    page,
                    &RenderCache::new(),
                    &InterpreterSettings::default(),
                    &RenderSettings::default(),
                    &look,
                )
                .into_png()
                .ok()?;
                tx.send(Some(png)).ok()?;
            }
            Some(())
        };
        if !matches!(catch_unwind(AssertUnwindSafe(work)), Ok(Some(()))) {
            let _ = failed.send(None);
        }
    });
    let mut out = vec![];
    loop {
        match rx.recv_timeout(PAGE_TIME) {
            Ok(Some(p)) => out.push(p),
            Err(mpsc::RecvTimeoutError::Disconnected) if !out.is_empty() => return Ok(out),
            _ => return Err(user("error.failed")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calc;
    use crate::paper::{abstract_of, reports};
    use crate::say::Say;
    use crate::say::tests::made;

    #[test]
    fn a_paper_has_a_page_and_a_picture_for_each_page() {
        let m = made("ko");
        let env = m.app.env();
        let c = m.app.db().unwrap();
        fonts::with_and_without(|| {
            // The name of the ship stays Korean in every language.
            for (lang, letters) in [("ko", "솔빛호 항해"), ("ja", "솔빛호 航海"), ("en", "솔빛호 Voyage")] {
                let paper = abstract_of(
                    &Say::paper(&env, lang),
                    &calc::voyage(&c, m.ids[0]).unwrap(),
                );
                match write(lang, &paper) {
                    Ok(bytes) => assert!(!fonts::lacks(lang, 400, letters) && bytes.starts_with(b"%PDF"), "{lang}"),
                    Err(e) => assert!(fonts::lacks(lang, 400, letters) && e.1 == "error.font", "{lang} {}", e.1),
                }
            }
            if fonts::lacks("ko", 400, "정오 보고") {
                return;
            }
            let all = crate::mail::reports(&c, &m.ids[..2]).unwrap();
            let bytes = write("ko", &reports(&Say::paper(&env, "ko"), &c, &all, None).unwrap()).unwrap();
            let shown = pictures(&bytes, 9).unwrap();
            assert!(
                shown.len() == 2
                    && shown
                        .iter()
                        .all(|p| p.starts_with(b"\x89PNG") && p.len() > 20_000)
            );
        });
        assert!(pictures(b"%PDF-1.4 nothing", 1).is_err());
    }
}
