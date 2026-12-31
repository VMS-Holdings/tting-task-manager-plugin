//! Pages of texts, lines and pictures as a PDF file. The letters are not embedded: Latin ones are Helvetica, which every reader has,
//! and for Korean, Japanese and Chinese the reader takes a font of its own for the named one.
use crate::widths;
use plugin_kit::rpc::{Out, user};
use plugin_kit::serde_json::{Value, json};
use std::fmt::Write;

pub const WIDTH: f64 = 595.0;
pub const HEIGHT: f64 = 842.0;
/// Pictures are shown small, so more dots than this only make the file large.
const MOST_DOTS: usize = 800;
const MOST_PIXELS: usize = 25_000_000;

#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// `x` and `y` are where the line of letters stands: its left end, middle or right end by `side`.
    Text { x: f64, y: f64, size: f64, bold: bool, side: char, text: String, color: &'static str },
    Line { x: f64, y: f64, x2: f64, y2: f64, width: f64, color: &'static str },
    Rect { x: f64, y: f64, w: f64, h: f64, color: &'static str },
    Pic { x: f64, y: f64, w: f64, h: f64, name: &'static str },
    Mark(String),
}

fn round(n: f64) -> f64 {
    (n * 100.0).round() / 100.0
}

impl Op {
    pub fn json(&self) -> Value {
        match self {
            Op::Text { x, y, size, bold, side, text, color } => json!({ "t": "text", "x": round(*x), "y": round(*y), "s": size, "b": bold, "a": side.to_string(), "v": text, "c": color }),
            Op::Line { x, y, x2, y2, width, color } => json!({ "t": "line", "x": round(*x), "y": round(*y), "x2": round(*x2), "y2": round(*y2), "w": width, "c": color }),
            Op::Rect { x, y, w, h, color } => json!({ "t": "rect", "x": round(*x), "y": round(*y), "w": round(*w), "h": round(*h), "c": color }),
            Op::Pic { x, y, w, h, name } => json!({ "t": "pic", "x": round(*x), "y": round(*y), "w": round(*w), "h": round(*h), "n": name }),
            Op::Mark(text) => json!({ "t": "mark", "v": text }),
        }
    }
}

// ---------- letters

#[derive(Debug, Clone, Copy, PartialEq)]
enum Font {
    Latin,
    Korean,
    Japanese,
    Chinese,
}

/// Codes 128 to 159 of WinAnsiEncoding.
const SPECIAL: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ";

fn latin(c: char) -> Option<u8> {
    match c {
        ' '..='~' | '\u{a0}'..='ÿ' => Some(c as u8),
        _ => SPECIAL.chars().position(|s| s == c).map(|n| n as u8 + 128),
    }
}

/// Chinese characters stand in the three languages: kana and the language of the statement tell which, else the other letters of the text.
fn font(c: char, text: &str, lang: &str) -> Font {
    let hangul = |c: char| matches!(c, '\u{1100}'..='\u{11ff}' | '\u{3130}'..='\u{318f}' | '\u{ac00}'..='\u{d7a3}');
    let kana = |c: char| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{ff66}'..='\u{ff9d}');
    if latin(c).is_some() {
        Font::Latin
    } else if hangul(c) {
        Font::Korean
    } else if kana(c) || text.chars().any(kana) || lang == "ja" {
        Font::Japanese
    } else if !lang.starts_with("zh") && (text.chars().any(hangul) || lang == "ko") {
        Font::Korean
    } else {
        Font::Chinese
    }
}

pub fn width(text: &str, size: f64, bold: bool) -> f64 {
    let table = if bold { &widths::BOLD } else { &widths::PLAIN };
    let sum: u32 = text.chars().map(|c| latin(c).map_or(1000, |b| u32::from(table[usize::from(b) - 32]))).sum();
    f64::from(sum) * size / 1000.0
}

/// Lines no wider than `wide`. Breaks at spaces, and inside a word that is too long or has no spaces.
pub fn wrap(text: &str, size: f64, bold: bool, wide: f64) -> Vec<String> {
    let mut out = vec![];
    for part in text.split('\n') {
        let mut line = String::new();
        for word in part.split_inclusive(' ') {
            if width(&format!("{line}{}", word.trim_end()), size, bold) <= wide {
                line.push_str(word);
                continue;
            }
            if !line.trim().is_empty() && width(word.trim_end(), size, bold) <= wide {
                out.push(std::mem::take(&mut line).trim_end().to_string());
                line.push_str(word);
                continue;
            }
            for c in word.chars() {
                if !line.is_empty() && c != ' ' && width(&format!("{line}{c}"), size, bold) > wide {
                    // A closing mark does not begin a line: it takes the letter before it along.
                    let last = if ")）]」』、。，．".contains(c) && line.chars().count() > 1 { line.pop() } else { None };
                    out.push(std::mem::take(&mut line).trim_end().to_string());
                    line.extend(last);
                }
                line.push(c);
            }
        }
        out.push(line.trim_end().to_string());
    }
    out
}

// ---------- pictures

pub struct Picture {
    pub w: usize,
    pub h: usize,
    color: &'static str,
    filter: String,
    data: Vec<u8>,
    /// How much of each dot shows, when some do not.
    alpha: Option<(String, Vec<u8>)>,
}

/// The dots as a PNG writer packs them, which a PDF reader can unpack.
fn pack(w: usize, h: usize, channels: usize, dots: &[u8]) -> Option<(String, Vec<u8>)> {
    let mut file = vec![];
    {
        let mut e = png::Encoder::new(&mut file, w as u32, h as u32);
        e.set_color(if channels == 3 { png::ColorType::Rgb } else { png::ColorType::Grayscale });
        e.set_depth(png::BitDepth::Eight);
        e.set_compression(png::Compression::Balanced);
        let mut writer = e.write_header().ok()?;
        writer.write_image_data(dots).ok()?;
    }
    let (mut at, mut data) = (8, vec![]);
    while at + 8 <= file.len() {
        let n = u32::from_be_bytes(file[at..at + 4].try_into().ok()?) as usize;
        if &file[at + 4..at + 8] == b"IDAT" {
            data.extend_from_slice(&file[at + 8..at + 8 + n]);
        }
        at += n + 12;
    }
    Some((format!("/Filter /FlateDecode /DecodeParms << /Predictor 15 /Colors {channels} /BitsPerComponent 8 /Columns {w} >>"), data))
}

fn from_png(body: &[u8]) -> Option<Picture> {
    let mut d = png::Decoder::new_with_limits(std::io::Cursor::new(body), png::Limits { bytes: MOST_PIXELS * 4 });
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = d.read_info().ok()?;
    let (w, h) = (r.info().width as usize, r.info().height as usize);
    if w == 0 || h == 0 || w.checked_mul(h)? > MOST_PIXELS {
        return None;
    }
    let mut dots = vec![0; r.output_buffer_size()?];
    let info = r.next_frame(&mut dots).ok()?;
    let n = info.color_type.samples();
    // Dots are put together by whole squares, weighed by how much they show.
    let by = w.max(h).div_ceil(MOST_DOTS).max(1);
    let (small_w, small_h) = (w.div_ceil(by), h.div_ceil(by));
    let colors = if n >= 3 { 3 } else { 1 };
    let (mut color, mut alpha) = (Vec::with_capacity(small_w * small_h * colors), Vec::with_capacity(small_w * small_h));
    for y in 0..small_h {
        for x in 0..small_w {
            let (mut sum, mut shown, mut count) = ([0_u64; 3], 0_u64, 0_u64);
            for yy in y * by..((y + 1) * by).min(h) {
                for xx in x * by..((x + 1) * by).min(w) {
                    let p = &dots[(yy * w + xx) * n..][..n];
                    let a = if n % 2 == 0 { u64::from(p[n - 1]) } else { 255 };
                    sum.iter_mut().zip(&p[..colors]).for_each(|(s, c)| *s += u64::from(*c) * a);
                    shown += a;
                    count += 1;
                }
            }
            color.extend(sum[..colors].iter().map(|s| s.checked_div(shown).unwrap_or(255) as u8));
            alpha.push((shown / count) as u8);
        }
    }
    let (filter, data) = pack(small_w, small_h, colors, &color)?;
    let alpha = if alpha.iter().any(|a| *a < 255) { Some(pack(small_w, small_h, 1, &alpha)?) } else { None };
    Some(Picture { w: small_w, h: small_h, color: if colors == 3 { "/DeviceRGB" } else { "/DeviceGray" }, filter, data, alpha })
}

fn from_jpg(body: &[u8]) -> Option<Picture> {
    let mut at = 2;
    loop {
        while *body.get(at)? != 0xff || matches!(*body.get(at + 1)?, 0xff) {
            at += 1;
        }
        let kind = *body.get(at + 1)?;
        let n = usize::from(u16::from_be_bytes([*body.get(at + 2)?, *body.get(at + 3)?]));
        if matches!(kind, 0xc0..=0xc3) {
            let two = |i: usize| Some(usize::from(u16::from_be_bytes([*body.get(at + i)?, *body.get(at + i + 1)?])));
            let (h, w) = (two(5)?, two(7)?);
            let color = match body.get(at + 9)? {
                1 => "/DeviceGray",
                3 => "/DeviceRGB",
                // Four colors are stored upside down.
                4 => "/DeviceCMYK /Decode [1 0 1 0 1 0 1 0]",
                _ => return None,
            };
            return (w > 0 && h > 0).then(|| Picture { w, h, color, filter: "/Filter /DCTDecode".into(), data: body.to_vec(), alpha: None });
        }
        if kind == 0xda || n < 2 {
            return None;
        }
        at += 2 + n;
    }
}

/// What the bytes are, whatever they were called.
pub fn mime(body: &[u8]) -> Option<&'static str> {
    match body {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        _ => None,
    }
}

pub fn picture(body: &[u8]) -> Out<Picture> {
    match mime(body) {
        Some("image/png") => from_png(body),
        Some(_) => from_jpg(body),
        None => None,
    }
    .ok_or_else(|| user("error.picture_type"))
}

// ---------- the file

fn color(c: &str) -> String {
    let part = |i: usize| c.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).map_or(0.0, |n| f64::from(n) / 255.0);
    format!("{:.3} {:.3} {:.3}", part(1), part(3), part(5))
}

/// The text from `x` on, in pieces of one font each.
fn letters(out: &mut String, text: &str, size: f64, bold: bool, edges: bool, lang: &str) {
    let mut runs: Vec<(Font, String)> = vec![];
    for c in text.chars().filter(|c| !c.is_control()) {
        let f = font(c, text, lang);
        let code = match latin(c) {
            Some(b) => format!("{b:02X}"),
            None => format!("{:04X}", if (c as u32) < 0x10000 { c as u32 } else { 0x3013 }),
        };
        match runs.last_mut() {
            Some(last) if last.0 == f => last.1.push_str(&code),
            _ => runs.push((f, code)),
        }
    }
    for (f, codes) in runs {
        let (name, stroke) = match f {
            Font::Latin if bold => ("B", false),
            Font::Latin => ("H", false),
            Font::Korean => ("K", bold && edges),
            Font::Japanese => ("J", bold && edges),
            Font::Chinese => ("C", bold && edges),
        };
        // There is no bold face to name for these, so the edges are drawn too. Pale letters would show both.
        let _ = write!(out, "/{name} {size} Tf {} Tr <{codes}> Tj ", if stroke { 2 } else { 0 });
    }
}

fn page(ops: &[Op], lang: &str) -> String {
    let mut out = String::new();
    let up = |y: f64| HEIGHT - y;
    for op in ops {
        let _ = match op {
            Op::Text { x, y, size, bold, side, text, color: c } => {
                let wide = width(text, *size, *bold);
                let x = match side {
                    'c' => x - wide / 2.0,
                    'r' => x - wide,
                    _ => *x,
                };
                let c = color(c);
                let _ = write!(out, "BT {c} rg {c} RG {:.2} w 1 0 0 1 {x:.2} {:.2} Tm ", size * 0.035, up(*y));
                letters(&mut out, text, *size, *bold, true, lang);
                writeln!(out, "ET")
            }
            Op::Line { x, y, x2, y2, width, color: c } => writeln!(out, "{} RG {width:.2} w {x:.2} {:.2} m {x2:.2} {:.2} l S", color(c), up(*y), up(*y2)),
            Op::Rect { x, y, w, h, color: c } => writeln!(out, "{} rg {x:.2} {:.2} {w:.2} {h:.2} re f", color(c), up(y + h)),
            Op::Pic { x, y, w, h, name } => writeln!(out, "q {w:.2} 0 0 {h:.2} {x:.2} {:.2} cm /{name} Do Q", up(y + h)),
            Op::Mark(text) => {
                let size = (WIDTH * 1.4 / text.chars().count().max(4) as f64).min(110.0);
                let (sin, cos) = 35_f64.to_radians().sin_cos();
                let half = width(text, size, true) / 2.0;
                let _ = write!(out, "q /Pale gs BT 0 g {cos:.4} {sin:.4} {:.4} {cos:.4} {:.2} {:.2} Tm ", -sin, WIDTH / 2.0 - half * cos, HEIGHT / 2.0 - half * sin);
                letters(&mut out, text, size, true, false, lang);
                writeln!(out, "ET Q")
            }
        };
    }
    out
}

struct File {
    body: Vec<u8>,
    at: Vec<usize>,
}

impl File {
    fn put(&mut self, dict: &str, stream: Option<&[u8]>) -> usize {
        self.at.push(self.body.len());
        let n = self.at.len();
        self.body.extend(format!("{n} 0 obj\n").as_bytes());
        match stream {
            Some(s) => {
                self.body.extend(format!("<< {dict} /Length {} >>\nstream\n", s.len()).as_bytes());
                self.body.extend(s);
                self.body.extend(b"\nendstream");
            }
            None => self.body.extend(dict.as_bytes()),
        }
        self.body.extend(b"\nendobj\n");
        n
    }
}

pub fn file(pages: &[Vec<Op>], pictures: &[(&str, &Picture)], title: &str, lang: &str) -> Vec<u8> {
    let mut f = File { body: b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec(), at: vec![] };
    // 1 and 2 are the catalog and the list of pages, whose numbers must be known before the pages are written.
    let first_page = 3;
    let after = first_page + pages.len() * 2;
    f.put(&format!("<< /Type /Catalog /Pages 2 0 R /Lang ({lang}) >>"), None);
    let kids: Vec<String> = (0..pages.len()).map(|n| format!("{} 0 R", first_page + n * 2)).collect();
    f.put(&format!("<< /Type /Pages /Count {} /Kids [{}] >>", pages.len(), kids.join(" ")), None);
    for (n, ops) in pages.iter().enumerate() {
        f.put(&format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {WIDTH} {HEIGHT}] /Resources {after} 0 R /Contents {} 0 R >>", first_page + n * 2 + 1), None);
        f.put("", Some(page(ops, lang).as_bytes()));
    }
    // The resources come first of what follows, so they name objects by counting on.
    let mut next = after + 1;
    let mut fonts = String::new();
    let mut later: Vec<String> = vec![];
    for (name, base) in [("H", "Helvetica"), ("B", "Helvetica-Bold")] {
        let _ = write!(fonts, "/{name} {next} 0 R ");
        later.push(format!("<< /Type /Font /Subtype /Type1 /BaseFont /{base} /Encoding /WinAnsiEncoding >>"));
        next += 1;
    }
    for (name, base, order, supplement, map) in [("K", "HYGoThic-Medium", "Korea1", 1, "UniKS-UCS2-H"), ("J", "HeiseiKakuGo-W5", "Japan1", 2, "UniJIS-UCS2-H"), ("C", "STSong-Light", "GB1", 2, "UniGB-UCS2-H")] {
        let _ = write!(fonts, "/{name} {next} 0 R ");
        later.push(format!("<< /Type /Font /Subtype /Type0 /BaseFont /{base} /Encoding /{map} /DescendantFonts [{} 0 R] >>", next + 1));
        later.push(format!("<< /Type /Font /Subtype /CIDFontType0 /BaseFont /{base} /CIDSystemInfo << /Registry (Adobe) /Ordering ({order}) /Supplement {supplement} >> /DW 1000 /FontDescriptor {} 0 R >>", next + 2));
        later.push(format!("<< /Type /FontDescriptor /FontName /{base} /Flags 4 /FontBBox [0 -200 1000 900] /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>"));
        next += 3;
    }
    let names: Vec<String> = pictures.iter().enumerate().map(|(n, (name, _))| format!("/{name} {} 0 R", next + n)).collect();
    f.put(&format!("<< /Font << {fonts}>> /XObject << {} >> /ExtGState << /Pale << /ca 0.08 /CA 0.08 >> >> >>", names.join(" ")), None);
    later.iter().for_each(|o| {
        f.put(o, None);
    });
    let mut mask = next + pictures.len();
    for (_, p) in pictures {
        let soft = p.alpha.as_ref().map(|_| format!("/SMask {mask} 0 R")).unwrap_or_default();
        mask += usize::from(p.alpha.is_some());
        f.put(&format!("/Type /XObject /Subtype /Image /Width {} /Height {} /BitsPerComponent 8 /ColorSpace {} {} {soft}", p.w, p.h, p.color, p.filter), Some(&p.data));
    }
    for (p, (filter, data)) in pictures.iter().filter_map(|(_, p)| Some((p, p.alpha.as_ref()?))) {
        f.put(&format!("/Type /XObject /Subtype /Image /Width {} /Height {} /BitsPerComponent 8 /ColorSpace /DeviceGray {filter}", p.w, p.h), Some(data));
    }
    let wide: String = title.encode_utf16().map(|u| format!("{u:04X}")).collect();
    let info = f.put(&format!("<< /Title <FEFF{wide}> >>"), None);
    let start = f.body.len();
    let table: String = f.at.iter().map(|at| format!("{at:010} 00000 n \n")).collect();
    f.body.extend(format!("xref\n0 {}\n0000000000 65535 f \n{table}trailer\n<< /Size {} /Root 1 0 R /Info {info} 0 R >>\nstartxref\n{start}\n%%EOF\n", f.at.len() + 1, f.at.len() + 1).as_bytes());
    f.body
}
