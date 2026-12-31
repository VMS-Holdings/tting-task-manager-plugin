//! Draws the pages of `paper` into one PDF file, with letters that can be selected and searched.
use crate::fonts;
use crate::paper::{Op, Page, Picture};
use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::surface::Surface;

fn image(p: &Picture) -> Option<Image> {
    let data = || p.as_ref().clone().into();
    match p.get(..4)? {
        b"\x89PNG" => Image::from_png(data(), true).ok(),
        b"RIFF" => Image::from_webp(data(), true).ok(),
        _ => Image::from_jpeg(data(), true).ok(),
    }
}

/// None when the picture cannot be opened, so it is left out of the paper.
pub fn picture_size(p: &Picture) -> Option<(f32, f32)> {
    let (w, h) = image(p)?.size();
    (w > 0 && h > 0).then_some((w as f32, h as f32))
}

fn fill(hex: &str) -> Option<Fill> {
    let part = |i: usize| hex.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok()).unwrap_or(0);
    Some(Fill { paint: rgb::Color::new(part(1), part(3), part(5)).into(), ..Fill::default() })
}

fn draw(on: &mut Surface, lang: &str, op: &Op) -> Option<()> {
    match op {
        Op::Text { x, y, size, weight, color, words } => {
            on.set_fill(fill(color));
            let mut at = *x;
            for run in fonts::runs(lang, *weight, words) {
                on.draw_glyphs(Point::from_xy(at, *y), &run.glyphs, run.font, words, *size, false);
                at += size * run.width;
            }
        }
        Op::Rect { x, y, w, h, color } => {
            let mut path = PathBuilder::new();
            path.push_rect(Rect::from_xywh(*x, *y, *w, *h)?);
            on.set_fill(fill(color));
            on.draw_path(&path.finish()?);
        }
        Op::Image { x, y, w, h, picture } => {
            let (picture, size) = (image(picture)?, Size::from_wh(*w, *h)?);
            on.push_transform(&Transform::from_translate(*x, *y));
            on.draw_image(picture, size);
            on.pop();
        }
    }
    Some(())
}

/// Whether some of the words could not be read in the file, because this computer has no font for them.
pub fn unreadable(lang: &str, pages: &[Page]) -> bool {
    pages.iter().flat_map(|p| &p.ops).any(|op| matches!(op, Op::Text { weight, words, .. } if fonts::lacks(lang, *weight, words)))
}

pub fn write(lang: &str, title: &str, pages: &[Page]) -> Result<Vec<u8>, String> {
    let mut document = Document::new();
    for page in pages {
        let mut sheet = document.start_page_with(PageSettings::from_wh(page.size.0, page.size.1).ok_or("page size")?);
        let mut on = sheet.surface();
        for op in &page.ops {
            draw(&mut on, lang, op);
        }
        on.finish();
        sheet.finish();
    }
    document.set_metadata(Metadata::new().language(lang.to_string()).title(title.to_string()));
    document.finish().map_err(|e| format!("{e:?}"))
}
