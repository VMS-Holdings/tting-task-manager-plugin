//! The laid-out paper as a PDF: words that can be selected and searched, only the glyphs that are used, links that open.
use super::flow::{Item, PAGES_MAX};
use super::font;
use crate::doc::Doc;
use crate::rich;
use krilla::action::{Action, LinkAction};
use krilla::annotation::{Annotation, LinkAnnotation, Target};
use krilla::color::rgb;
use krilla::geom::{Path, PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule};
use krilla::surface::Surface;
use krilla::text::{GlyphId, KrillaGlyph};
use krilla::Document;

/// tan 12°: how far an upright glyph leans when there is no italic one. `ui/paper.js` leans it the same.
const LEAN: f32 = 0.212_556_56;

fn fill(hex: &str, rule: FillRule) -> Fill {
    let n = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    let c = rgb::Color::new((n >> 16) as u8, (n >> 8) as u8, n as u8);
    Fill { paint: c.into(), opacity: NormalizedF32::ONE, rule }
}

/// Absolute `M L C Z`, as the shapes of the layout are written.
fn shape(d: &str) -> Option<Path> {
    let mut b = PathBuilder::new();
    let mut rest = d;
    while let Some(cmd) = rest.chars().next() {
        let end = rest[1..].find(|c: char| c.is_ascii_alphabetic()).map_or(rest.len(), |n| n + 1);
        let v: Vec<f32> = rest[1..end].split_whitespace().filter_map(|n| n.parse().ok()).collect();
        match (cmd, v.as_slice()) {
            ('M', [x, y]) => b.move_to(*x, *y),
            ('L', [x, y]) => b.line_to(*x, *y),
            ('C', [a, b2, c, d, x, y]) => b.cubic_to(*a, *b2, *c, *d, *x, *y),
            ('Z', _) => b.close(),
            _ => return None,
        }
        rest = &rest[end..];
    }
    b.finish()
}

fn round_box(w: f32, h: f32, r: f32) -> Option<Path> {
    let k = r * 0.447_715;
    let mut b = PathBuilder::new();
    b.move_to(r, 0.0);
    b.line_to(w - r, 0.0);
    b.cubic_to(w - k, 0.0, w, k, w, r);
    b.line_to(w, h - r);
    b.cubic_to(w, h - k, w - k, h, w - r, h);
    b.line_to(r, h);
    b.cubic_to(k, h, 0.0, h - k, 0.0, h - r);
    b.line_to(0.0, r);
    b.cubic_to(0.0, k, k, 0.0, r, 0.0);
    b.close();
    b.finish()
}

fn words(s: &mut Surface, t: &str, at: (f64, f64), size: f64, face: usize, skew: bool) -> Result<(), String> {
    let krilla = font::krilla(face).ok_or("font")?;
    let glyphs: Vec<KrillaGlyph> = t
        .char_indices()
        .map(|(i, c)| {
            let (glyph, wide) = font::seek(face, c).unwrap_or((0, 0.0));
            KrillaGlyph::new(GlyphId::new(glyph), wide as f32, 0.0, 0.0, 0.0, i..i + c.len_utf8(), None)
        })
        .collect();
    let (x, y) = (at.0 as f32, at.1 as f32);
    if skew {
        s.push_transform(&Transform::from_row(1.0, 0.0, -LEAN, 1.0, LEAN * y, 0.0));
    }
    s.draw_glyphs(Point::from_xy(x, y), &glyphs, krilla, t, size as f32, false);
    if skew {
        s.pop();
    }
    Ok(())
}

pub fn pdf(doc: &Doc, photo: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let paper = super::lay(doc, PAGES_MAX);
    let image = match photo.filter(|_| doc.look.photo) {
        Some(jpg) => Some(Image::from_jpeg(jpg.to_vec().into(), true)?),
        None => None,
    };
    let mut out = Document::new();
    let person = doc.contact.name.trim();
    let mut meta = Metadata::new().title(doc.about.name.clone()).creator("resume".into()).producer("resume".into()).language(doc.about.lang.clone());
    if !person.is_empty() {
        meta = meta.authors(vec![person.to_string()]);
    }
    out.set_metadata(meta);
    for p in &paper.pages {
        let mut page = out.start_page_with(PageSettings::from_wh(paper.w as f32, paper.h as f32).ok_or("page")?);
        let mut links = vec![];
        let mut s = page.surface();
        for i in &p.items {
            match i {
                Item::Text { t, x, y, size, face, color, skew } => {
                    s.set_fill(Some(fill(color, FillRule::NonZero)));
                    words(&mut s, t, (*x, *y), *size, *face, *skew)?;
                }
                Item::Rect { x, y, w, h, color } => {
                    s.set_fill(Some(fill(color, FillRule::NonZero)));
                    let mut b = PathBuilder::new();
                    b.push_rect(Rect::from_xywh(*x as f32, *y as f32, *w as f32, *h as f32).ok_or("rect")?);
                    s.draw_path(&b.finish().ok_or("rect")?);
                }
                Item::Shape { x, y, size, color, d } => {
                    s.set_fill(Some(fill(color, FillRule::EvenOdd)));
                    let k = (*size / 24.0) as f32;
                    s.push_transform(&Transform::from_row(k, 0.0, 0.0, k, *x as f32, *y as f32));
                    s.draw_path(&shape(d).ok_or("shape")?);
                    s.pop();
                }
                Item::Photo { x, y, w, h } => {
                    let Some(image) = image.clone() else { continue };
                    let (w, h) = (*w as f32, *h as f32);
                    s.push_transform(&Transform::from_translate(*x as f32, *y as f32));
                    s.push_clip_path(&round_box(w, h, 4.5).ok_or("photo")?, &FillRule::NonZero);
                    s.draw_image(image, Size::from_wh(w, h).ok_or("photo")?);
                    s.pop();
                    s.pop();
                }
                Item::Link { x, y, w, h, url } => links.push((Rect::from_xywh(*x as f32, *y as f32, *w as f32, *h as f32), url)),
            }
        }
        s.finish();
        for (rect, url) in links {
            if let (Some(rect), Some(url)) = (rect, rich::link(url)) {
                let to = Target::Action(Action::Link(LinkAction::new(url)));
                page.add_annotation(Annotation::new_link(LinkAnnotation::new(rect, to), None));
            }
        }
        page.finish();
    }
    out.finish().map_err(|e| format!("{e:?}"))
}
