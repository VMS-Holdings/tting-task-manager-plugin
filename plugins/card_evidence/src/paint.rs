//! Pages with text, lines and pictures. Everything gets its place first and is drawn afterwards: only then is it known how many
//! pages there are.
use crate::fonts::{Drawn, Fonts, tidy};
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::surface::Surface;
use krilla::text::{GlyphId, KrillaGlyph};

pub type Color = (u8, u8, u8);
pub const INK: Color = (0x2a, 0x28, 0x26);
pub const QUIET: Color = (0x6a, 0x65, 0x61);
pub const LINE: Color = (0xde, 0xda, 0xd6);
pub const HEAD: Color = (0xf3, 0xf0, 0xec);

pub fn lead(size: f32) -> f32 {
    (size * 1.45).ceil()
}

enum Mark {
    Text {
        x: f32,
        y: f32,
        size: f32,
        bold: bool,
        color: Color,
        text: String,
    },
    Box {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: Color,
    },
    Picture {
        image: Image,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    },
}

pub struct Paper {
    fonts: Fonts,
    pub width: f32,
    pub height: f32,
    pages: Vec<Vec<Mark>>,
}

impl Paper {
    /// None when this computer has no font that can be read.
    pub fn new(lang: &str, width: f32, height: f32) -> Option<Self> {
        Some(Paper {
            fonts: Fonts::new(lang)?,
            width,
            height,
            pages: vec![vec![]],
        })
    }

    pub fn page(&mut self) {
        self.pages.push(vec![]);
    }

    fn mark(&mut self, mark: Mark) {
        if let Some(page) = self.pages.last_mut() {
            page.push(mark);
        }
    }

    pub fn wide(&self, text: &str, size: f32, bold: bool) -> f32 {
        self.fonts.width(text, size, bold)
    }

    pub fn wrap(&self, text: &str, size: f32, bold: bool, wide: f32) -> Vec<String> {
        wrap(&self.fonts, text, size, bold, wide)
    }

    /// One line. `y` is its upper edge.
    pub fn text(&mut self, x: f32, y: f32, text: &str, size: f32, bold: bool, color: Color) {
        self.mark(Mark::Text {
            x,
            y: y + size * 1.05,
            size,
            bold,
            color,
            text: tidy(text).replace('\n', " "),
        });
    }

    pub fn text_right(
        &mut self,
        right: f32,
        y: f32,
        text: &str,
        size: f32,
        bold: bool,
        color: Color,
    ) {
        self.text(
            right - self.wide(text, size, bold),
            y,
            text,
            size,
            bold,
            color,
        );
    }

    pub fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        self.mark(Mark::Box { x, y, w, h, color });
    }

    /// In the middle of the given place, never larger than it. False when the bytes are no JPEG or PNG.
    pub fn picture(&mut self, bytes: Vec<u8>, x: f32, y: f32, w: f32, h: f32) -> bool {
        let image = if bytes.starts_with(&[0xFF, 0xD8]) {
            Image::from_jpeg(bytes.into(), true)
        } else {
            Image::from_png(bytes.into(), true)
        };
        let Ok(image) = image else { return false };
        let (iw, ih) = image.size();
        let by = (w / iw.max(1) as f32).min(h / ih.max(1) as f32);
        let (iw, ih) = (iw as f32 * by, ih as f32 * by);
        self.mark(Mark::Picture {
            image,
            x: x + (w - iw) / 2.0,
            y: y + (h - ih) / 2.0,
            w: iw,
            h: ih,
        });
        true
    }

    /// Writes at the foot of every page what `of(page, pages)` says.
    pub fn feet(&mut self, y: f32, of: impl Fn(usize, usize) -> String) {
        let all = self.pages.len();
        for n in 0..all {
            let text = of(n + 1, all);
            let x = (self.width - self.wide(&text, 8.0, false)) / 2.0;
            self.pages[n].push(Mark::Text {
                x,
                y,
                size: 8.0,
                bold: false,
                color: QUIET,
                text,
            });
        }
    }

    /// Whether something written here has letters that no font of this computer has.
    pub fn lacks_letters(&self) -> bool {
        self.pages
            .iter()
            .flatten()
            .any(|m| matches!(m, Mark::Text { text, bold, .. } if self.fonts.lacks(text, *bold)))
    }

    pub fn print(self, title: &str, lang: &str) -> Option<Vec<u8>> {
        let mut document = krilla::Document::new();
        document.set_metadata(
            Metadata::new()
                .title(title.to_string())
                .language(lang.to_string()),
        );
        for marks in &self.pages {
            let mut page =
                document.start_page_with(PageSettings::from_wh(self.width, self.height)?);
            let mut surface = page.surface();
            for mark in marks {
                draw(&mut surface, &self.fonts, mark);
            }
            surface.finish();
            page.finish();
        }
        document
            .finish()
            .inspect_err(|e| eprintln!("pdf: {e:?}"))
            .ok()
    }
}

fn is_wide_script(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x2FFF | 0x3001..=0x30FF | 0x31F0..=0x31FF | 0x3400..=0x9FFF | 0xF900..=0xFAFF | 0xFF01..=0xFFEF | 0x20000..=0x3FFFF)
}

/// Marks that do not begin a line.
fn stays_behind(c: char) -> bool {
    "、。，．・：；？！」』）】〉》〕］｝ー々ぁぃぅぇぉっゃゅょァィゥェォッャュョ,.)]}!?:;%"
        .contains(c)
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
                if before == ' '
                    || ((is_wide_script(c) || is_wide_script(before))
                        && !stays_behind(c)
                        && !opens(before))
                {
                    cut = Some(at);
                }
            }
            let w = fonts.find(c, bold).wide * size;
            if used + w > wide + 0.01 && at > from && c != ' ' {
                let end = cut.take().unwrap_or(at);
                out.push(
                    chars[from..end]
                        .iter()
                        .collect::<String>()
                        .trim_end()
                        .to_string(),
                );
                from = end;
                used = fonts.width(&chars[from..at].iter().collect::<String>(), size, bold);
                continue;
            }
            used += w;
            at += 1;
        }
        out.push(
            chars[from..]
                .iter()
                .collect::<String>()
                .trim_end()
                .to_string(),
        );
    }
    while out.len() > 1 && out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    out
}

fn paint(surface: &mut Surface, color: Color) {
    surface.set_fill(Some(Fill {
        paint: rgb::Color::new(color.0, color.1, color.2).into(),
        ..Fill::default()
    }));
}

/// Neighbours of the same font go together, so that the text can be found and copied.
fn write(surface: &mut Surface, fonts: &Fonts, x: f32, y: f32, size: f32, bold: bool, text: &str) {
    let mut x = x;
    let mut run: (String, Vec<KrillaGlyph>, Option<Drawn>) = (String::new(), vec![], None);
    let mut flush = |run: &mut (String, Vec<KrillaGlyph>, Option<Drawn>)| {
        let (text, glyphs, of) = std::mem::take(run);
        if let Some(d) = of {
            surface.draw_glyphs(
                Point::from_xy(x, y),
                &glyphs,
                d.face.font.clone(),
                &text,
                size,
                false,
            );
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
        run.1.push(KrillaGlyph::new(
            GlyphId::new(d.glyph),
            d.wide,
            0.0,
            0.0,
            0.0,
            from..run.0.len(),
            None,
        ));
        run.2 = Some(d);
    }
    flush(&mut run);
}

fn draw(surface: &mut Surface, fonts: &Fonts, mark: &Mark) {
    match mark {
        Mark::Text {
            x,
            y,
            size,
            bold,
            color,
            text,
        } => {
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
        Mark::Picture { image, x, y, w, h } => {
            if let Some(size) = Size::from_wh(*w, *h) {
                surface.push_transform(&Transform::from_translate(*x, *y));
                surface.draw_image(image.clone(), size);
                surface.pop();
            }
        }
    }
}
