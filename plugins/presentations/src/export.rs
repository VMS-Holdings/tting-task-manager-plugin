//! The files a deck can be saved as.
mod pdf;
mod pptx;
#[cfg(test)]
mod tests;

use crate::fonts;
use crate::model::Deck;
use crate::paint;
use crate::scene::{self, Mode, Pics, Place, Scene};
use plugin_kit::rpc::{Out, lock, user};
use resvg::{tiny_skia, usvg};
use std::collections::HashMap;
use std::io::{Cursor, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Format {
    Pdf,
    Pptx,
    Png,
}

pub struct Order<'a> {
    pub deck: &'a Deck,
    /// Indexes into `deck.slides`, in their order.
    pub slides: &'a [usize],
    pub format: Format,
    /// 1 to 3: 1280, 1920 or 3840 px wide for PNG; the longest side of the pictures inside for the others.
    pub quality: u8,
    pub pics: &'a Pics,
    /// The folder of the picture files, each named by `PicInfo::file`.
    pub folder: &'a Path,
    /// Told after each slide. `false` stops.
    pub done: &'a (dyn Fn(usize) -> bool + Sync),
}

/// The bytes and the ending of the file: `pdf`, `pptx`, `png` or `zip`. `error.stopped` when `done` said so.
pub fn make(order: &Order) -> Out<(Vec<u8>, &'static str)> {
    let scenes = scenes(order);
    if scenes.is_empty() {
        return Err(user("error.no_slides"));
    }
    let limit = match order.quality {
        1 => 1280,
        2 => 1920,
        _ => u32::MAX,
    };
    match order.format {
        Format::Pdf => Ok((pdf::make(order, &scenes, &Files::new(order.pics, order.folder, limit))?, "pdf")),
        Format::Pptx => Ok((pptx::make(order, &scenes, &Files::new(order.pics, order.folder, limit))?, "pptx")),
        Format::Png => pngs(order, &scenes),
    }
}

fn scenes(order: &Order) -> Vec<Scene> {
    let all = &order.deck.slides;
    let shown: Vec<usize> = (0..all.len()).filter(|i| !all[*i].hidden).collect();
    order.slides.iter().filter_map(|i| {
        let slide = all.get(*i)?;
        let no = shown.iter().position(|n| n == i).map_or(0, |n| n + 1);
        let place = Place { no, first: no == 1, last: no != 0 && no == shown.len() };
        Some(scene::lay(slide, &order.deck.look, place, order.pics, Mode::File))
    }).collect()
}

/// The photos of a file, each read and made smaller once.
pub struct Files<'a> {
    pics: &'a Pics,
    folder: &'a Path,
    limit: u32,
    known: Mutex<HashMap<i64, Option<Photo>>>,
}

#[derive(Clone)]
pub struct Photo {
    pub bytes: Arc<Vec<u8>>,
    pub jpeg: bool,
}

impl<'a> Files<'a> {
    pub fn new(pics: &'a Pics, folder: &'a Path, limit: u32) -> Files<'a> {
        Files { pics, folder, limit, known: Mutex::default() }
    }

    pub fn photo(&self, id: i64) -> Option<Photo> {
        if let Some(known) = lock(&self.known).get(&id) {
            return known.clone();
        }
        let read = self.read(id);
        lock(&self.known).entry(id).or_insert(read).clone()
    }

    fn read(&self, id: i64) -> Option<Photo> {
        // Only a name: a picture never comes from outside of its folder.
        let name = Path::new(&self.pics.get(&id)?.file).file_name()?;
        let bytes = std::fs::read(self.folder.join(name)).ok()?;
        let kind = image::guess_format(&bytes).ok()?;
        let (w, h) = image::ImageReader::with_format(Cursor::new(&bytes), kind).into_dimensions().ok()?;
        let jpeg = kind == image::ImageFormat::Jpeg;
        if w.max(h) <= self.limit && (jpeg || kind == image::ImageFormat::Png) {
            return Some(Photo { bytes: Arc::new(bytes), jpeg });
        }
        let mut picture = image::load_from_memory_with_format(&bytes, kind).ok()?;
        if w.max(h) > self.limit {
            picture = picture.thumbnail(self.limit, self.limit);
        }
        let mut out = Cursor::new(vec![]);
        let clear = picture.color().has_alpha();
        if clear {
            picture.write_to(&mut out, image::ImageFormat::Png).ok()?;
        } else {
            picture.to_rgb8().write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88)).ok()?;
        }
        Some(Photo { bytes: Arc::new(out.into_inner()), jpeg: !clear })
    }

    /// Reads an SVG of ours, with its pictures from the folder.
    pub fn tree(&self, svg: &str) -> Out<usvg::Tree> {
        let find = move |href: &str, _: &usvg::Options| {
            let photo = self.photo(href.strip_prefix("pic:")?.parse().ok()?)?;
            Some(if photo.jpeg { usvg::ImageKind::JPEG(photo.bytes) } else { usvg::ImageKind::PNG(photo.bytes) })
        };
        let options = usvg::Options {
            fontdb: fonts::database(),
            image_href_resolver: usvg::ImageHrefResolver { resolve_data: Box::new(|_, _, _| None), resolve_string: Box::new(find) },
            ..usvg::Options::default()
        };
        usvg::Tree::from_str(svg, &options).map_err(|e| {
            eprintln!("export: {e}");
            user("error.export_failed")
        })
    }
}

/// Runs `one` for every index on the cores of the computer, and tells `done` how many are ready.
pub fn together<T: Send>(count: usize, done: &(dyn Fn(usize) -> bool + Sync), one: &(dyn Fn(usize) -> Out<T> + Sync)) -> Out<Vec<T>> {
    let (next, stopped) = (AtomicUsize::new(0), AtomicBool::new(false));
    let ready = Mutex::new(0_usize);
    let out: Mutex<Vec<Option<Out<T>>>> = Mutex::new((0..count).map(|_| None).collect());
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).min(8).min(count.max(1));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= count || stopped.load(Ordering::Relaxed) {
                        return;
                    }
                    // A slide nobody thought of must not take the whole plugin down.
                    let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| one(i))).unwrap_or_else(|_| Err(user("error.export_failed")));
                    let failed = made.is_err();
                    lock(&out)[i] = Some(made);
                    let mut ready = lock(&ready);
                    *ready += 1;
                    if failed || !done(*ready) {
                        stopped.store(true, Ordering::Relaxed);
                    }
                }
            });
        }
    });
    let mut all = Vec::with_capacity(count);
    let (mut missing, mut failed) = (false, None);
    for made in out.into_inner().unwrap_or_else(|e| e.into_inner()) {
        match made {
            Some(Ok(v)) => all.push(v),
            Some(Err(e)) => failed = failed.or(Some(e)),
            None => missing = true,
        }
    }
    match failed {
        Some(e) => Err(e),
        None if missing || stopped.load(Ordering::Relaxed) => Err(user("error.stopped")),
        None => Ok(all),
    }
}

fn pixels(files: &Files, svg: &str, w: f32, h: f32, wide: u32) -> Out<Vec<u8>> {
    let tree = files.tree(svg)?;
    // A slide that grew very long is drawn smaller rather than not at all.
    let k = (wide as f32 / w).min(16_000.0 / h);
    let (pw, ph) = ((w * k).round().max(1.0) as u32, (h * k).round().max(1.0) as u32);
    let mut map = tiny_skia::Pixmap::new(pw, ph).ok_or_else(|| user("error.export_failed"))?;
    let size = tree.size();
    resvg::render(&tree, tiny_skia::Transform::from_scale(pw as f32 / size.width(), ph as f32 / size.height()), &mut map.as_mut());
    map.encode_png().map_err(|_| user("error.export_failed"))
}

fn pngs(order: &Order, scenes: &[Scene]) -> Out<(Vec<u8>, &'static str)> {
    let wide = match order.quality {
        1 => 1280,
        2 => 1920,
        _ => 3840,
    };
    let files = Files::new(order.pics, order.folder, u32::MAX);
    let mut made = together(scenes.len(), order.done, &|i| pixels(&files, &paint::svg(&scenes[i]), scenes[i].w, scenes[i].h, wide))?;
    if made.len() == 1 {
        return Ok((made.remove(0), "png"));
    }
    let digits = scenes.len().to_string().len().max(2);
    let named: Vec<(String, Vec<u8>)> = made.into_iter().enumerate().map(|(i, b)| (format!("{:0digits$}.png", i + 1), b)).collect();
    Ok((zip(&named, false)?, "zip"))
}

pub fn zip(files: &[(String, Vec<u8>)], pack: bool) -> Out<Vec<u8>> {
    let how = |name: &str| {
        let small = pack && !name.ends_with(".png") && !name.ends_with(".jpeg");
        zip::write::SimpleFileOptions::default().compression_method(if small { zip::CompressionMethod::Deflated } else { zip::CompressionMethod::Stored })
    };
    let run = || -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut out = zip::ZipWriter::new(Cursor::new(vec![]));
        for (name, bytes) in files {
            out.start_file(name.as_str(), how(name))?;
            out.write_all(bytes)?;
        }
        Ok(out.finish()?.into_inner())
    };
    run().map_err(|e| {
        eprintln!("export: {e}");
        user("error.export_failed")
    })
}
