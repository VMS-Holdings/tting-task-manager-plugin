//! Proofs as pictures: pages of a PDF drawn, and large photos made small.
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, hayro_interpret::InterpreterSettings};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;
use std::time::Duration;

/// Pages of a PDF that are drawn.
pub const PAGES: usize = 5;
const WAIT: Duration = Duration::from_secs(20);
/// Pixels on the longer side of a page that is drawn.
const DRAWN: u32 = 1800;
/// A photo of a good telephone has 200 million pixels at most, and more does not fit into the memory.
const MEMORY: u64 = 700 * 1024 * 1024;

/// A file of somebody else can end the thread that reads it, or keep it for ever. It ends this one and not the plugin.
pub fn guard<T: Send + 'static>(work: impl FnOnce() -> Option<T> + Send + 'static) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(catch_unwind(AssertUnwindSafe(work)).ok().flatten());
    });
    rx.recv_timeout(WAIT).ok().flatten()
}

/// The kinds of file a proof can be, told from the first bytes.
pub fn mime(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(("image/png", "png"))
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(("image/jpeg", "jpg"))
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some(("image/webp", "webp"))
    } else if bytes
        .get(..1024.min(bytes.len()))
        .is_some_and(|b| b.windows(5).any(|w| w == b"%PDF-"))
    {
        Some(("application/pdf", "pdf"))
    } else {
        None
    }
}

fn photo(bytes: &[u8]) -> Option<DynamicImage> {
    let mut reader = ImageReader::with_format(
        Cursor::new(bytes),
        ImageFormat::from_mime_type(mime(bytes)?.0)?,
    );
    let mut limits = Limits::default();
    limits.max_alloc = Some(MEMORY);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let turned = decoder.orientation().ok()?;
    let mut out = DynamicImage::from_decoder(decoder).ok()?;
    out.apply_orientation(turned);
    Some(out)
}

/// A page drawn as a PNG, `most` pixels on its longer side.
fn page(bytes: &[u8], n: usize, most: u32) -> Option<Vec<u8>> {
    let pdf = Pdf::new(bytes.to_vec()).ok()?;
    let page = pdf.pages().get(n)?;
    let (w, h) = page.render_dimensions();
    let scale = most.min(DRAWN) as f32 / w.max(h).max(1.0);
    let look = PixmapSettings {
        x_scale: scale,
        y_scale: scale,
        bg_color: WHITE,
    };
    hayro::render(
        page,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &look,
    )
    .into_png()
    .ok()
}

/// How many pages can be looked at. 0 for a PDF that is locked or broken, `None` for a picture that cannot be read.
pub fn pages(bytes: &[u8]) -> Option<i64> {
    let own = bytes.to_vec();
    if mime(bytes)?.0 != "application/pdf" {
        return guard(move || photo(&own)).map(|_| 1);
    }
    let count = guard(move || Some(Pdf::new(own).ok()?.pages().len()));
    Some(count.unwrap_or(0).min(PAGES) as i64)
}

/// A page as a JPEG no longer than `most` on its longer side, turned by `turn` degrees to the right.
pub fn jpeg(bytes: Vec<u8>, n: usize, most: u32, turn: i64) -> Option<Vec<u8>> {
    guard(move || {
        let whole = if mime(&bytes)?.0 == "application/pdf" {
            image::load_from_memory_with_format(&page(&bytes, n, most)?, ImageFormat::Png).ok()?
        } else {
            photo(&bytes)?
        };
        let small = if whole.width().max(whole.height()) > most {
            whole.thumbnail(most, most)
        } else {
            whole
        };
        let turned = match turn.rem_euclid(360) {
            90 => small.rotate90(),
            180 => small.rotate180(),
            270 => small.rotate270(),
            _ => small,
        };
        // A JPEG has nothing that is see-through: what was empty is white, as paper is.
        let mut flat = image::RgbImage::from_pixel(
            turned.width(),
            turned.height(),
            image::Rgb([255, 255, 255]),
        );
        for (x, y, p) in turned.to_rgba8().enumerate_pixels() {
            let a = u16::from(p[3]);
            flat.put_pixel(
                x,
                y,
                image::Rgb(
                    [0, 1, 2].map(|i| ((u16::from(p[i]) * a + 255 * (255 - a)) / 255) as u8),
                ),
            );
        }
        let mut out = vec![];
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)
            .encode_image(&flat)
            .ok()?;
        Some(out)
    })
}

/// The first page as a PNG, for the receipts of the sample.
pub fn png(pdf: Vec<u8>) -> Option<Vec<u8>> {
    guard(move || page(&pdf, 0, 1200))
}
