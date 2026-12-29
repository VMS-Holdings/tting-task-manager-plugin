//! Draws the pages of `paper` into one PDF file, with letters that can be selected and searched.
use crate::fonts;
use crate::rpc::s;
use base64::Engine;
use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::{Fill, Stroke};
use krilla::surface::Surface;
use serde_json::Value;
use std::path::Path;

/// A4 in points.
const A4: (f32, f32) = (595.276, 841.89);

/// A `data:` address of a PNG or JPG picture.
fn logo(url: &str) -> Option<Image> {
    let (_, body) = url.split_once(";base64,")?;
    let data = base64::engine::general_purpose::STANDARD.decode(body).ok()?;
    if data.starts_with(b"\x89PNG") { Image::from_png(data.into(), true).ok() } else { Image::from_jpeg(data.into(), true).ok() }
}

pub fn logo_size(url: &str) -> Option<(f32, f32)> {
    let (w, h) = logo(url)?.size();
    (w > 0 && h > 0).then_some((w as f32, h as f32))
}

fn color(hex: &str) -> rgb::Color {
    let part = |i: usize| hex.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok()).unwrap_or(0);
    rgb::Color::new(part(1), part(3), part(5))
}

fn fill(hex: &str) -> Option<Fill> {
    Some(Fill { paint: color(hex).into(), ..Fill::default() })
}

fn n(op: &Value, key: &str) -> f32 {
    op[key].as_f64().unwrap_or(0.0) as f32
}

fn text(on: &mut Surface, lang: &str, op: &Value) {
    let (words, size) = (op["s"].as_str().unwrap_or_default(), n(op, "size"));
    let weight = op["weight"].as_u64().unwrap_or(400) as u16;
    let runs = fonts::runs(lang, weight, words);
    let wide = size * runs.iter().map(|r| r.width).sum::<f32>();
    let (x, y) = (n(op, "x"), n(op, "y"));
    let turned = op["rot"].as_f64();
    if let Some(by) = turned {
        on.push_transform(&Transform::from_rotate_at(by as f32, x, y));
    }
    on.set_fill(fill(op["color"].as_str().unwrap_or_default()));
    let mut at = match op["anchor"].as_str() {
        Some("end") => x - wide,
        Some("middle") => x - wide / 2.0,
        _ => x,
    };
    for run in runs {
        // The slanted word behind the page is drawn as a shape, so it does not get mixed into text that is copied.
        on.draw_glyphs(Point::from_xy(at, y), &run.glyphs, run.font, words, size, turned.is_some());
        at += size * run.width;
    }
    if turned.is_some() {
        on.pop();
    }
}

fn draw(on: &mut Surface, lang: &str, op: &Value, logo: Option<&Image>) -> Option<()> {
    match op["t"].as_str()? {
        "text" => text(on, lang, op),
        "rect" => {
            let mut path = PathBuilder::new();
            path.push_rect(Rect::from_xywh(n(op, "x"), n(op, "y"), n(op, "w"), n(op, "h"))?);
            on.set_fill(fill(op["fill"].as_str()?));
            on.draw_path(&path.finish()?);
        }
        "line" => {
            let mut path = PathBuilder::new();
            path.move_to(n(op, "x1"), n(op, "y1"));
            path.line_to(n(op, "x2"), n(op, "y2"));
            on.set_fill(None);
            on.set_stroke(Some(Stroke { paint: color(op["color"].as_str()?).into(), width: n(op, "width"), ..Stroke::default() }));
            on.draw_path(&path.finish()?);
            on.set_stroke(None);
        }
        "image" => {
            on.push_transform(&Transform::from_translate(n(op, "x"), n(op, "y")));
            if let (Some(image), Some(size)) = (logo, Size::from_wh(n(op, "w"), n(op, "h"))) {
                on.draw_image(image.clone(), size);
            }
            on.pop();
        }
        _ => {}
    }
    Some(())
}

/// Every sheet, its pages and its logo, one after another in one file.
pub fn write(sheets: &[(Vec<Value>, String)], path: &Path) -> Result<(), String> {
    if !fonts::any() {
        return Err("no font on this computer".into());
    }
    let mut document = Document::new();
    for (pages, logo_url) in sheets {
        let logo = logo(logo_url);
        for page in pages {
            let mut sheet = document.start_page_with(PageSettings::from_wh(A4.0, A4.1).ok_or("page size")?);
            let mut on = sheet.surface();
            on.push_transform(&Transform::from_scale(A4.0 / n(page, "w"), A4.1 / n(page, "h")));
            let lang = s(page, "lang");
            for op in page["ops"].as_array().into_iter().flatten() {
                draw(&mut on, &lang, op, logo.as_ref());
            }
            on.pop();
            on.finish();
            sheet.finish();
        }
    }
    let lang = sheets.first().and_then(|(pages, _)| pages.first()).map(|p| s(p, "lang")).unwrap_or_default();
    document.set_metadata(Metadata::new().language(lang).title(path.file_stem().unwrap_or_default().to_string_lossy().into_owned()));
    let bytes = document.finish().map_err(|e| format!("{e:?}"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paper;
    use crate::text::Texts;
    use serde_json::json;

    /// A picture of 2 by 1.
    const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAADUlEQVR4nGP4zwAE/wEHAAH/4iOeWQAAAABJRU5ErkJggg==";

    #[test]
    fn a_logo_is_a_png_or_a_jpg() {
        assert_eq!(logo_size(PNG), Some((2.0, 1.0)));
        assert_eq!((logo_size(""), logo_size("data:image/png;base64,AAAA"), logo_size("data:image/png;base64,***")), (None, None, None));
    }

    #[test]
    fn every_page_of_every_sheet_is_in_the_file() {
        let texts = Texts::load(Path::new(env!("CARGO_MANIFEST_DIR")));
        let line = json!({ "kind": "item", "name": "메뉴판 디자인", "description": "A3 両面 双面 😀", "qty": "1", "rate": "700000", "amount": "700000" });
        let sheet = |lines: usize| {
            json!({ "kind": "invoice", "number": "INV-1", "date": "2026-12-08", "currency": "KRW", "void": true, "me": { "company": "윤슬 디자인" }, "to": { "name": "이한빛" },
                "look": { "style": "table", "color": "red" }, "lines": vec![line.clone(); lines], "totals": { "subtotal": "1", "total": "1" } })
        };
        let one = paper::pages(&texts, "ko", &sheet(1));
        let many = paper::pages(&texts, "ja", &sheet(60));
        assert!(one.len() == 1 && many.len() > 1);
        let count = one.len() + many.len();
        let path = std::env::temp_dir().join(format!("qi-pdf-{}", std::process::id())).join("out").join("a.pdf");
        let made = write(&[(one, PNG.into()), (many, String::new())], &path);
        if !fonts::any() {
            return assert!(made.is_err());
        }
        made.unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"%PDF"));
        let pages = bytes.windows(12).filter(|w| w.starts_with(b"/Type /Page") && w[11] != b's' || w.starts_with(b"/Type/Page") && w[10] != b's').count();
        assert_eq!(pages, count);
    }
}
