//! Turns the drawing of `paper.rs` into a PDF. No font is put into the file: Latin letters are in Helvetica, and Korean, Japanese and
//! Chinese ones in the fonts every reader has or stands in for.
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use plugin_kit::serde_json::Value;
use std::fmt::Write;
use std::io::Cursor;

/// Widths of the letters 32 to 255 of Windows-1252, in thousandths of the size.
#[rustfmt::skip]
const PLAIN: [u16; 224] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556,
    1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556,
    333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584, 0,
    744, 0, 222, 556, 333, 1000, 556, 556, 333, 1000, 667, 333, 1000, 0, 611, 0, 0, 222, 222, 333, 333, 350, 556, 1000, 333, 1000, 500, 333, 944, 0, 500, 667,
    278, 333, 556, 556, 556, 556, 260, 556, 333, 737, 370, 556, 584, 333, 737, 333, 400, 549, 333, 333, 333, 576, 537, 278, 333, 333, 365, 556, 834, 834, 834, 611,
    667, 667, 667, 667, 667, 667, 1000, 722, 667, 667, 667, 667, 278, 278, 278, 278, 722, 722, 778, 778, 778, 778, 778, 584, 778, 722, 722, 722, 722, 667, 667, 611,
    556, 556, 556, 556, 556, 556, 889, 500, 556, 556, 556, 556, 278, 278, 278, 278, 556, 556, 556, 556, 556, 556, 556, 549, 611, 556, 556, 556, 556, 500, 556, 500,
];
#[rustfmt::skip]
const BOLD: [u16; 224] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611,
    975, 722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 333, 278, 333, 584, 556,
    333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556, 278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584, 0,
    744, 0, 278, 556, 500, 1000, 556, 556, 333, 1000, 667, 333, 1000, 0, 611, 0, 0, 278, 278, 500, 500, 350, 556, 1000, 333, 1000, 556, 333, 944, 0, 500, 667,
    278, 333, 556, 556, 556, 556, 280, 556, 333, 737, 370, 556, 584, 333, 737, 333, 400, 549, 333, 333, 333, 576, 556, 278, 333, 333, 365, 556, 834, 834, 834, 611,
    722, 722, 722, 722, 722, 722, 1000, 722, 667, 667, 667, 667, 278, 278, 278, 278, 722, 722, 778, 778, 778, 778, 778, 584, 778, 722, 722, 722, 722, 667, 667, 611,
    556, 556, 556, 556, 556, 556, 889, 556, 556, 556, 556, 556, 278, 278, 278, 278, 611, 611, 611, 611, 611, 611, 611, 549, 611, 611, 611, 611, 611, 556, 611, 556,
];
const HIGH: &str = "\u{20ac}\u{81}\u{201a}\u{192}\u{201e}\u{2026}\u{2020}\u{2021}\u{2c6}\u{2030}\u{160}\u{2039}\u{152}\u{8d}\u{17d}\u{8f}\u{90}\u{2018}\u{2019}\u{201c}\u{201d}\u{2022}\u{2013}\u{2014}\u{2dc}\u{2122}\u{161}\u{203a}\u{153}\u{9d}\u{17e}\u{178}";
/// U+0100 to U+017F without their marks, for letters Helvetica of a PDF does not have.
const NO_MARKS: &str = "AaAaAaCcCcCcCcDdDdEeEeEeEeEeGgGgGgGgHhHhIiIiIiIiIiIiJjKkkLlLlLlLlLlNnNnNnnNnOoOoOoOoRrRrRrSsSsSsSsTtTtTtUuUuUuUuUuUuWwYyYZzZzZzs";
const LOGO_SIDE: u32 = 800;
const LOGO_MOST: u32 = 8000;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Font {
    Latin,
    Korean,
    Japanese,
    Chinese,
}

const EAST: [(Font, &str, &str, &str, u8); 3] = [
    (Font::Korean, "HYGoThic-Medium", "UniKS-UTF16-H", "Korea1", 2),
    (Font::Japanese, "HeiseiKakuGo-W5", "UniJIS-UTF16-H", "Japan1", 5),
    (Font::Chinese, "STSong-Light", "UniGB-UTF16-H", "GB1", 5),
];

fn latin(c: char) -> Option<u8> {
    match c as u32 {
        0x20..=0x7e | 0xa1..=0xff => Some(c as u8),
        0xa0 | 0x2000..=0x200a | 0x202f | 0x9 => Some(b' '),
        // The minus sign and the hyphens are drawn as an en dash.
        0x2212 | 0x2010..=0x2012 => Some(0x96),
        _ => HIGH.chars().position(|h| h == c).map(|i| 0x80 + i as u8).or_else(|| NO_MARKS.as_bytes().get((c as usize).checked_sub(0x100)?).copied()),
    }
}

pub fn hangul(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x11ff | 0x3130..=0x318f | 0xac00..=0xd7af)
}

fn kana(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30ff | 0x31f0..=0x31ff)
}

fn font_of(c: char, text: &str, lang: &str) -> Font {
    let han = matches!(c as u32, 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff);
    match () {
        () if latin(c).is_some() || c as u32 > 0xffff => Font::Latin,
        () if hangul(c) => Font::Korean,
        // Cyrillic and Greek are in the Japanese set too.
        () if kana(c) || matches!(c as u32, 0x370..=0x4ff) => Font::Japanese,
        () if lang == "ja" || text.chars().any(kana) => Font::Japanese,
        () if !han && (lang == "ko" || text.chars().any(hangul)) => Font::Korean,
        () => Font::Chinese,
    }
}

pub fn width(s: &str, size: f64, bold: bool) -> f64 {
    let table = if bold { &BOLD } else { &PLAIN };
    let of = |c: char| match latin(c) {
        Some(b) => f64::from(table[usize::from(b) - 32]),
        None if c as u32 > 0xffff => f64::from(table[usize::from(b'?') - 32]),
        None => 1000.0,
    };
    s.chars().map(of).sum::<f64>() * size / 1000.0
}

fn runs(s: &str, lang: &str) -> Vec<(Font, String)> {
    let mut out: Vec<(Font, String)> = vec![];
    for c in s.chars().filter(|c| !c.is_control() || *c == '\t') {
        let font = font_of(c, s, lang);
        match out.last_mut() {
            Some((f, run)) if *f == font => run.push(c),
            _ => out.push((font, c.into())),
        }
    }
    out
}

fn coded(font: Font, s: &str) -> String {
    let mut out = String::from("<");
    if font == Font::Latin {
        s.chars().for_each(|c| { let _ = write!(out, "{:02X}", latin(c).unwrap_or(b'?')); });
    } else {
        s.encode_utf16().for_each(|u| { let _ = write!(out, "{u:04X}"); });
    }
    out + ">"
}

fn color(v: &Value) -> Option<String> {
    let hex = v.as_str()?.strip_prefix('#').filter(|h| h.len() == 6 && h.is_ascii())?;
    let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok().map(|n| f64::from(n) / 255.0);
    Some(format!("{:.3} {:.3} {:.3}", part(0)?, part(2)?, part(4)?))
}

// ---------- the picture

struct Picture {
    w: u32,
    h: u32,
    rgb: Vec<u8>,
    alpha: Option<Vec<u8>>,
}

fn png_bytes(src: &str) -> Option<Vec<u8>> {
    BASE64_STANDARD.decode(src.strip_prefix("data:image/png;base64,")?.trim()).ok()
}

/// The sides of a PNG given as a data address. `None` when it cannot be drawn.
pub fn picture_size(src: &str) -> Option<(u32, u32)> {
    let reader = png::Decoder::new(Cursor::new(png_bytes(src)?)).read_info().ok()?;
    let (w, h) = (reader.info().width, reader.info().height);
    (w > 0 && h > 0 && w <= LOGO_MOST && h <= LOGO_MOST).then_some((w, h))
}

/// Draws a PNG smaller when it is far larger than the paper can show.
fn picture(src: &str) -> Option<Picture> {
    picture_size(src)?;
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes(src)?));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let n = info.color_type.samples();
    let (w, h) = (info.width, info.height);
    let at = |x: u32, y: u32| {
        let i = y as usize * info.line_size + x as usize * n;
        let p = &buf[i..i + n];
        match n {
            1 => [p[0], p[0], p[0], 255],
            2 => [p[0], p[0], p[0], p[1]],
            3 => [p[0], p[1], p[2], 255],
            _ => [p[0], p[1], p[2], p[3]],
        }
    };
    let step = f64::from(w.max(h)) / f64::from(LOGO_SIDE);
    let (nw, nh) = if step > 1.0 { ((f64::from(w) / step).max(1.0) as u32, (f64::from(h) / step).max(1.0) as u32) } else { (w, h) };
    let (mut rgb, mut alpha) = (Vec::with_capacity((nw * nh * 3) as usize), Vec::with_capacity((nw * nh) as usize));
    for y in 0..nh {
        for x in 0..nw {
            let span = |i: u32, of: u32, new: u32| (u64::from(i) * u64::from(of) / u64::from(new)) as u32..((u64::from(i) + 1) * u64::from(of)).div_ceil(u64::from(new)) as u32;
            let (mut sum, mut seen, mut count) = ([0u64; 3], 0u64, 0u64);
            for sy in span(y, h, nh) {
                for sx in span(x, w, nw) {
                    let p = at(sx, sy);
                    (0..3).for_each(|i| sum[i] += u64::from(p[i]) * u64::from(p[3]));
                    seen += u64::from(p[3]);
                    count += 1;
                }
            }
            rgb.extend(sum.map(|s| s.checked_div(seen).unwrap_or(255) as u8));
            alpha.push((seen / count.max(1)) as u8);
        }
    }
    Some(Picture { w: nw, h: nh, rgb, alpha: alpha.iter().any(|a| *a < 255).then_some(alpha) })
}

/// The packed rows of a PNG are also what a PDF reads, with the same way of guessing from the row above.
fn packed(kind: png::ColorType, w: u32, h: u32, data: &[u8]) -> Option<Vec<u8>> {
    let mut file = vec![];
    let mut encoder = png::Encoder::new(&mut file, w, h);
    encoder.set_color(kind);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(data).ok()?;
    writer.finish().ok()?;
    let (mut out, mut at) = (vec![], 8);
    while let Some(head) = file.get(at..at + 8) {
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        if &head[4..] == b"IDAT" {
            out.extend_from_slice(file.get(at + 8..at + 8 + len)?);
        }
        at += len + 12;
    }
    Some(out)
}

// ---------- the file

#[derive(Default)]
struct File {
    objects: Vec<Vec<u8>>,
}

impl File {
    /// Objects are numbered from 1 in the order they are added.
    fn add(&mut self, body: impl Into<Vec<u8>>) -> usize {
        self.objects.push(body.into());
        self.objects.len()
    }

    fn stream(&mut self, dict: &str, data: &[u8]) -> usize {
        let mut body = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
        body.extend_from_slice(data);
        body.extend_from_slice(b"\nendstream");
        self.add(body)
    }

    fn image(&mut self, p: &Picture) -> Option<usize> {
        let dict = |colors: u8, space: &str| {
            format!("/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /{space} /BitsPerComponent 8 /Filter /FlateDecode /DecodeParms << /Predictor 15 /Colors {colors} /BitsPerComponent 8 /Columns {} >>", p.w, p.h, p.w)
        };
        let mask = match &p.alpha {
            Some(a) => format!(" /SMask {} 0 R", self.stream(&dict(1, "DeviceGray"), &packed(png::ColorType::Grayscale, p.w, p.h, a)?)),
            None => String::new(),
        };
        Some(self.stream(&(dict(3, "DeviceRGB") + &mask), &packed(png::ColorType::Rgb, p.w, p.h, &p.rgb)?))
    }

    fn finish(self, root: usize, info: usize) -> Vec<u8> {
        let mut out = b"%PDF-1.5\n%\xe2\xe3\xcf\xd3\n".to_vec();
        let mut places = vec![];
        for (i, body) in self.objects.iter().enumerate() {
            places.push(out.len());
            out.extend(format!("{} 0 obj\n", i + 1).bytes());
            out.extend(body);
            out.extend(b"\nendobj\n");
        }
        let at = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", places.len() + 1).bytes());
        places.iter().for_each(|p| out.extend(format!("{p:010} 00000 n \n").bytes()));
        out.extend(format!("trailer\n<< /Size {} /Root {root} 0 R /Info {info} 0 R >>\nstartxref\n{at}\n%%EOF\n", places.len() + 1).bytes());
        out
    }
}

/// The drawing of one page. `pictures` are the addresses drawn so far, in the order of their names.
fn drawn(page: &Value, lang: &str, pictures: &mut Vec<String>) -> String {
    let high = page["h"].as_f64().unwrap_or(842.0);
    let mut out = String::new();
    for op in page["ops"].as_array().into_iter().flatten() {
        let n = |k: &str| op[k].as_f64().unwrap_or(0.0);
        match op["t"].as_str().unwrap_or_default() {
            "text" => {
                let (s, size, bold) = (op["s"].as_str().unwrap_or_default(), n("size"), op["bold"] == true);
                let wide = width(s, size, bold);
                let mut x = n("x") - match op["align"].as_str() { Some("r") => wide, Some("c") => wide / 2.0, _ => 0.0 };
                let ink = color(&op["color"]).unwrap_or_else(|| "0 0 0".into());
                for (font, run) in runs(s, lang) {
                    let name = match (font, bold) { (Font::Latin, false) => "F0", (Font::Latin, true) => "F1", (Font::Korean, _) => "F2", (Font::Japanese, _) => "F3", (Font::Chinese, _) => "F4" };
                    // The eastern fonts have no bold of their own: their outline is drawn too.
                    let heavy = if bold && font != Font::Latin { format!("2 Tr {:.2} w {ink} RG ", size * 0.035) } else { "0 Tr ".into() };
                    let _ = writeln!(out, "BT {ink} rg {heavy}/{name} {size:.2} Tf {x:.2} {:.2} Td {} Tj ET", high - n("y"), coded(font, &run));
                    x += width(&run, size, bold);
                }
            }
            "line" => {
                let _ = writeln!(out, "{} RG {:.2} w {:.2} {:.2} m {:.2} {:.2} l S", color(&op["color"]).unwrap_or_else(|| "0 0 0".into()), n("w"), n("x1"), high - n("y1"), n("x2"), high - n("y2"));
            }
            "rect" => {
                let (fill, stroke) = (color(&op["fill"]), color(&op["stroke"]));
                let paint = match (&fill, &stroke) { (Some(_), Some(_)) => "B", (Some(_), None) => "f", (None, Some(_)) => "S", _ => continue };
                let set = fill.map(|c| format!("{c} rg ")).unwrap_or_default() + &stroke.map(|c| format!("{c} RG 0.75 w ")).unwrap_or_default();
                let _ = writeln!(out, "{set}{:.2} {:.2} {:.2} {:.2} re {paint}", n("x"), high - n("y") - n("h"), n("w"), n("h"));
            }
            "pic" => {
                let src = op["src"].as_str().unwrap_or_default();
                let at = pictures.iter().position(|p| p == src).unwrap_or_else(|| {
                    pictures.push(src.into());
                    pictures.len() - 1
                });
                let _ = writeln!(out, "q {:.2} 0 0 {:.2} {:.2} {:.2} cm /P{at} Do Q", n("w"), n("h"), n("x"), high - n("y") - n("h"));
            }
            _ => {}
        }
    }
    out
}

fn wide_text(s: &str) -> String {
    s.encode_utf16().fold("<FEFF".to_string(), |out, u| out + &format!("{u:04X}")) + ">"
}

/// `pages` as `paper` gives them.
pub fn render(pages: &[Value], lang: &str, title: &str) -> Vec<u8> {
    let mut file = File::default();
    let mut pictures = vec![];
    let drawings: Vec<String> = pages.iter().map(|p| drawn(p, lang, &mut pictures)).collect();
    let mut fonts = String::new();
    for (i, name) in ["Helvetica", "Helvetica-Bold"].iter().enumerate() {
        let id = file.add(format!("<< /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >>"));
        let _ = write!(fonts, "/F{i} {id} 0 R ");
    }
    for (i, (_, name, map, order, more)) in EAST.iter().enumerate() {
        let tag = format!("/F{} ", i + 2);
        if !drawings.iter().any(|d| d.contains(&tag)) {
            continue;
        }
        let about = file.add(format!("<< /Type /FontDescriptor /FontName /{name} /Flags 4 /FontBBox [-25 -254 1000 880] /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 737 /StemV 80 >>"));
        let kin = file.add(format!("<< /Type /Font /Subtype /CIDFontType0 /BaseFont /{name} /CIDSystemInfo << /Registry (Adobe) /Ordering ({order}) /Supplement {more} >> /DW 1000 /FontDescriptor {about} 0 R >>"));
        let id = file.add(format!("<< /Type /Font /Subtype /Type0 /BaseFont /{name}-{map} /Encoding /{map} /DescendantFonts [{kin} 0 R] >>"));
        let _ = write!(fonts, "{tag}{id} 0 R ");
    }
    let mut shown = String::new();
    for (i, src) in pictures.iter().enumerate() {
        // A picture that cannot be read leaves its place empty.
        let id = picture(src).and_then(|p| file.image(&p)).unwrap_or_else(|| file.stream("/Type /XObject /Subtype /Form /BBox [0 0 1 1]", b""));
        let _ = write!(shown, "/P{i} {id} 0 R ");
    }
    let shared = file.add(format!("<< /Font << {fonts}>> /XObject << {shown}>> >>"));
    // The page tree comes right after its pages, two objects each.
    let tree = file.objects.len() + drawings.len() * 2 + 1;
    let mut kids = String::new();
    for (p, d) in pages.iter().zip(&drawings) {
        let content = file.stream("", d.as_bytes());
        let id = file.add(format!("<< /Type /Page /Parent {tree} 0 R /MediaBox [0 0 {} {}] /Resources {shared} 0 R /Contents {content} 0 R >>", p["w"], p["h"]));
        let _ = write!(kids, "{id} 0 R ");
    }
    let tree = file.add(format!("<< /Type /Pages /Count {} /Kids [{kids}] >>", pages.len()));
    let root = file.add(format!("<< /Type /Catalog /Pages {tree} 0 R /Lang ({lang}) /ViewerPreferences << /DisplayDocTitle true >> >>"));
    let info = file.add(format!("<< /Title {} >>", wide_text(title)));
    file.finish(root, info)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use plugin_kit::serde_json::json;

    /// A half transparent red square on nothing.
    pub fn logo(side: u32) -> String {
        let data: Vec<u8> = (0..side * side).flat_map(|i| if i % side < side / 2 { [200, 30, 30, 255] } else { [30, 30, 200, 90] }).collect();
        let mut file = vec![];
        let mut encoder = png::Encoder::new(&mut file, side, side);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().unwrap().write_image_data(&data).unwrap();
        format!("data:image/png;base64,{}", BASE64_STANDARD.encode(file))
    }

    #[test]
    fn picks_a_font_for_every_letter() {
        assert_eq!(NO_MARKS.len(), 128);
        assert_eq!((latin('ã'), latin('−'), latin('€'), latin('ł'), latin('한')), (Some(0xe3), Some(0x96), Some(0x80), Some(b'l'), None));
        let fonts = |s: &str, lang: &str| runs(s, lang).into_iter().map(|r| r.0).collect::<Vec<_>>();
        assert_eq!(fonts("São 한빛", "en"), [Font::Latin, Font::Korean]);
        assert_eq!((fonts("石炭", "ja"), fonts("石炭の", "en"), fonts("煤炭", "zh-Hans")), (vec![Font::Japanese], vec![Font::Japanese], vec![Font::Chinese]));
        assert!((width("10", 10.0, false) - 11.12).abs() < 1e-9 && (width("한빛", 10.0, true) - 20.0).abs() < 1e-9);
    }

    #[test]
    fn makes_a_whole_file() {
        let ops = json!([{ "t": "text", "x": 40, "y": 60, "s": "A (b) \\ 한\u{1f6a2}", "size": 12, "bold": true, "color": "#1b2a38", "align": "l", "w": 200 }, { "t": "pic", "x": 40, "y": 80, "w": 20, "h": 20, "src": logo(1200) }, { "t": "pic", "x": 80, "y": 80, "w": 20, "h": 20, "src": "data:image/png;base64,AAAA" }]);
        let file = render(&[json!({ "w": 595, "h": 842, "ops": ops })], "ko", "제목");
        let text = String::from_utf8_lossy(&file);
        assert!(text.starts_with("%PDF-1.5") && text.ends_with("%%EOF\n"));
        assert!(text.contains("/SMask") && text.contains("/Width 800") && text.contains("UniKS-UTF16-H") && !text.contains("UniGB"));
        let at: usize = text.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
        assert!(file[at..].starts_with(b"xref"));
    }
}
