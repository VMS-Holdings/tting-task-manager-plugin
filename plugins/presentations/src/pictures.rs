//! The pictures of the decks: photos as files in the data folder, drawings as text.
use crate::photos::Photo;
use crate::scene::{PicInfo, Pics};
use crate::themes::theme;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::{FilterType, resize};
use image::{DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader, RgbaImage};
use plugin_kit::db::{all, one};
use plugin_kit::now_ms;
use plugin_kit::rpc::{Fault, Out, user};
use plugin_kit::rusqlite::{Connection, params};
use std::collections::HashSet;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

mod drawing;
#[cfg(test)]
mod tests;

pub const FILE_MAX: usize = 20 * 1024 * 1024;
const LONG_SIDE: u32 = 1920;
const SMALL_SIDE: u32 = 480;
/// More dots than this would take gigabytes to unpack.
const DOTS_MAX: u64 = 120_000_000;
const SIDE_MAX: u32 = 30_000;
const ALT_MAX: usize = 150;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// `<data>/pictures`.
pub fn folder(data: &Path) -> PathBuf {
    data.join("pictures")
}

/// Keeps a picture of the person: JPEG, PNG, WebP or the first frame of a GIF, made at most 1920 px long. Errors: `error.picture_type`, `error.picture_size`, `error.picture_broken`.
pub fn add_own(c: &Connection, folder: &Path, bytes: &[u8], alt: &str) -> Out<i64> {
    keep(c, folder, bytes, "own", &Photo { title: alt.into(), ..Photo::default() })
}

pub fn add_found(c: &Connection, folder: &Path, bytes: &[u8], photo: &Photo) -> Out<i64> {
    keep(c, folder, bytes, "found", photo)
}

/// Cleans a drawing and keeps it. `error.drawing` when fewer than 3 shapes are left.
pub fn add_drawing(c: &Connection, svg: &str, alt: &str, sample: bool) -> Out<i64> {
    let svg = drawing::clean(svg).ok_or_else(|| user("error.drawing"))?;
    let source = if sample { "sample" } else { "ai" };
    c.execute("INSERT INTO pictures (source, svg, w, h, alt, created) VALUES (?, ?, 400, 300, ?, ?)", params![source, svg, short(alt), now_ms()])?;
    Ok(c.last_insert_rowid())
}

/// What the scenes need of these pictures. One that is not there any more is left out.
pub fn info(c: &Connection, ids: &[i64]) -> Out<Pics> {
    let mut pics = Pics::default();
    for id in ids.iter().filter(|id| **id > 0) {
        if pics.contains_key(id) {
            continue;
        }
        let found = one(c, "SELECT w, h, svg, file, alt, source, author, license FROM pictures WHERE id = ?", [id], |r| {
            let credit = if r.get::<_, String>(5)? == "found" { credit(&r.get::<_, String>(6)?, &r.get::<_, String>(7)?) } else { String::new() };
            Ok(PicInfo { w: r.get(0)?, h: r.get(1)?, svg: r.get(2)?, file: r.get(3)?, alt: r.get(4)?, credit })
        })?;
        pics.extend(found.map(|p| (*id, p)));
    }
    Ok(pics)
}

/// A photo as a data address, `small` at most 480 px long. For the screen. A drawing comes in the colors of the first theme.
/// `error.picture_gone` when it is not there any more.
pub fn data_url(c: &Connection, folder: &Path, id: i64, small: bool) -> Out<String> {
    let gone = || user("error.picture_gone");
    let (file, svg) = one(c, "SELECT file, svg FROM pictures WHERE id = ?", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.ok_or_else(gone)?;
    if file.is_empty() {
        let svg = drawing::painted(&svg, theme("paper")).replacen("<svg ", "<svg xmlns=\"http://www.w3.org/2000/svg\" ", 1);
        return Ok(format!("data:image/svg+xml;base64,{}", STANDARD.encode(svg)));
    }
    let little = small.then(|| std::fs::read(folder.join(small_name(&file))).ok()).flatten();
    let bytes = little.map_or_else(|| std::fs::read(folder.join(&file)), Ok).map_err(|_| gone())?;
    let kind = if file.ends_with(".png") { "png" } else { "jpeg" };
    Ok(format!("data:image/{kind};base64,{}", STANDARD.encode(bytes)))
}

/// Removes every picture whose id is not in `used`, with its file, when it is older than a day.
pub fn sweep(c: &Connection, folder: &Path, used: &[i64]) -> Out<usize> {
    let used: HashSet<i64> = used.iter().copied().collect();
    let old = all(c, "SELECT id FROM pictures WHERE created < ?", [now_ms() - DAY.as_millis() as i64], |r| r.get::<_, i64>(0))?;
    let old: Vec<i64> = old.into_iter().filter(|id| !used.contains(id)).collect();
    for id in &old {
        c.execute("DELETE FROM pictures WHERE id = ?", [id])?;
    }
    let kept: HashSet<String> = all(c, "SELECT file FROM pictures WHERE file <> ''", [], |r| r.get::<_, String>(0))?.into_iter().flat_map(|f| [small_name(&f), f]).collect();
    for f in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let aged = f.metadata().ok().filter(|m| m.is_file()).and_then(|m| m.modified().ok()).and_then(|t| SystemTime::now().duration_since(t).ok()).is_some_and(|age| age > DAY);
        if aged && !kept.contains(&*f.file_name().to_string_lossy()) {
            let _ = std::fs::remove_file(f.path());
        }
    }
    Ok(old.len())
}

fn short(alt: &str) -> String {
    alt.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(ALT_MAX).collect()
}

/// The line that has to stand under a found photo. Without an author, one nobody has rights on needs none.
fn credit(author: &str, license: &str) -> String {
    let free = !license.to_uppercase().starts_with("CC BY") && !license.to_uppercase().starts_with("CC-BY");
    match author {
        "" if free => String::new(),
        "" => format!("Wikimedia Commons · {license}"),
        a => format!("{a} · {license}"),
    }
}

fn small_name(file: &str) -> String {
    file.rsplit_once('.').map_or_else(|| file.into(), |(name, end)| format!("{name}-s.{end}"))
}

fn keep(c: &Connection, folder: &Path, bytes: &[u8], source: &str, about: &Photo) -> Out<i64> {
    let picture = open(bytes)?;
    let big = fit(&picture, LONG_SIDE);
    let little = fit(&big, SMALL_SIDE);
    let clear = big.pixels().any(|p| p[3] < 255);
    let file = format!("{}.{}", plugin_kit::unique(), if clear { "png" } else { "jpg" });
    let paths = [folder.join(&file), folder.join(small_name(&file))];
    let kept = write(folder, &paths, [&big, &little], clear).and_then(|()| {
        let row = params![source, file, big.width(), big.height(), short(&about.title), about.author, about.license, about.page, now_ms()];
        c.execute("INSERT INTO pictures (source, file, w, h, alt, author, license, page, created) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)", row)?;
        Ok(c.last_insert_rowid())
    });
    if kept.is_err() {
        paths.iter().for_each(|p| drop(std::fs::remove_file(p)));
    }
    kept
}

fn write(folder: &Path, paths: &[PathBuf; 2], pictures: [&RgbaImage; 2], clear: bool) -> Out<()> {
    let failed = |e: std::io::Error| {
        eprintln!("pictures: {e}");
        user("error.storage")
    };
    std::fs::create_dir_all(folder).map_err(failed)?;
    for (path, picture) in paths.iter().zip(pictures) {
        std::fs::write(path, pack(picture, clear)?).map_err(failed)?;
    }
    Ok(())
}

fn pack(picture: &RgbaImage, clear: bool) -> Out<Vec<u8>> {
    let mut out = Cursor::new(vec![]);
    let done = if clear {
        picture.write_to(&mut out, ImageFormat::Png)
    } else {
        DynamicImage::ImageRgba8(picture.clone()).to_rgb8().write_with_encoder(JpegEncoder::new_with_quality(&mut out, 88))
    };
    done.map_err(broken)?;
    Ok(out.into_inner())
}

fn broken(e: ImageError) -> Fault {
    user(match e {
        ImageError::Limits(_) => "error.picture_size",
        ImageError::Unsupported(_) => "error.picture_type",
        _ => "error.picture_broken",
    })
}

fn open(bytes: &[u8]) -> Out<RgbaImage> {
    if bytes.len() > FILE_MAX {
        return Err(user("error.picture_size"));
    }
    let reader = || ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|_| user("error.picture_broken"));
    if !matches!(reader()?.format(), Some(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP | ImageFormat::Gif)) {
        return Err(user("error.picture_type"));
    }
    let (w, h) = reader()?.into_dimensions().map_err(broken)?;
    if w.max(h) > SIDE_MAX || u64::from(w) * u64::from(h) > DOTS_MAX {
        return Err(user("error.picture_size"));
    }
    if w == 0 || h == 0 {
        return Err(user("error.picture_broken"));
    }
    let mut reader = reader()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(DOTS_MAX * 8);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(broken)?;
    let turn = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut picture = DynamicImage::from_decoder(decoder).map_err(broken)?;
    picture.apply_orientation(turn);
    Ok(picture.into_rgba8())
}

/// Colors are weighted by how solid they are, or the unseen black around a cut-out logo leaves a dark edge.
fn fit(picture: &RgbaImage, side: u32) -> RgbaImage {
    let (w, h) = picture.dimensions();
    if w.max(h) <= side {
        return picture.clone();
    }
    let to = |n: u32| ((u64::from(n) * u64::from(side) + u64::from(w.max(h)) / 2) / u64::from(w.max(h))).max(1) as u32;
    let mut weighted = picture.clone();
    for p in weighted.pixels_mut().filter(|p| p[3] < 255) {
        for i in 0..3 {
            p[i] = (u16::from(p[i]) * u16::from(p[3]) / 255) as u8;
        }
    }
    let mut out = resize(&weighted, to(w), to(h), FilterType::CatmullRom);
    for p in out.pixels_mut().filter(|p| p[3] > 0 && p[3] < 255) {
        for i in 0..3 {
            p[i] = (u16::from(p[i]) * 255 / u16::from(p[3])).min(255) as u8;
        }
    }
    out
}
