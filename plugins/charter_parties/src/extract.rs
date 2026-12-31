//! The words of a file: PDF, Word, text. A picture, or a PDF of pictures, has none and goes to the model as it is.
use encoding_rs::{EUC_KR, Encoding, GBK, SHIFT_JIS, UTF_16BE, UTF_16LE};
use pdf_extract::{Dictionary, Document, MediaBox, Object, OutputDev, OutputError, Transform, output_doc_page};
use plugin_kit::rpc::{Out, user};
use std::io::{Cursor, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;
use std::time::Duration;

const PAGES: usize = 60;
/// A small file can unpack into a huge one.
const UNPACKED: u64 = 60 * 1024 * 1024;
const WAIT: Duration = Duration::from_secs(60);
const PDF: &str = "application/pdf";

pub enum Got {
    /// The words, and whether only the first pages were read.
    Text(String, bool),
    /// What kind of file the model has to look at.
    Look(&'static str),
}

pub fn read(name: &str, bytes: &[u8]) -> Out<Got> {
    if bytes.is_empty() {
        return Err(user("error.file_empty"));
    }
    let picture = match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    };
    if let Some(kind) = picture {
        return Ok(Got::Look(kind));
    }
    if bytes.starts_with(b"%PDF") {
        let (text, cut) = pdf(bytes.to_vec())?;
        return Ok(if text.chars().filter(|c| c.is_alphanumeric()).count() < 20 { Got::Look(PDF) } else { Got::Text(text, cut) });
    }
    let text = if bytes.starts_with(b"PK") {
        docx(bytes).ok_or_else(|| user("error.file_kind"))?
    } else {
        let ending = name.rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).unwrap_or_default();
        let known = matches!(ending.as_str(), "" | "txt" | "text" | "eml" | "md" | "csv" | "tsv" | "log");
        plain(bytes).filter(|_| known).ok_or_else(|| user("error.file_kind"))?
    };
    if text.trim().is_empty() { Err(user("error.file_empty")) } else { Ok(Got::Text(text, false)) }
}

fn plain(bytes: &[u8]) -> Option<String> {
    let fine = |t: &str| !t.chars().any(|c| c == '\u{fffd}' || (c.is_control() && !c.is_whitespace()));
    let with = |e: &'static Encoding| e.decode_without_bom_handling_and_without_replacement(bytes).map(|t| t.into_owned()).filter(|t| fine(t));
    if let Some((e, _)) = Encoding::for_bom(bytes) {
        return Some(e.decode(bytes).0.into_owned()).filter(|t| fine(t));
    }
    if bytes.contains(&0) {
        let zeros = |odd: usize| bytes.iter().skip(odd).step_by(2).filter(|b| **b == 0).count();
        return with(if zeros(1) >= zeros(0) { UTF_16LE } else { UTF_16BE });
    }
    std::str::from_utf8(bytes).ok().filter(|t| fine(t)).map(String::from).or_else(|| [EUC_KR, SHIFT_JIS, GBK].into_iter().find_map(with))
}

fn docx(bytes: &[u8]) -> Option<String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
    let mut raw = vec![];
    zip.by_name("word/document.xml").ok()?.take(UNPACKED + 1).read_to_end(&mut raw).ok()?;
    if raw.len() as u64 > UNPACKED {
        return None;
    }
    let raw = String::from_utf8_lossy(&raw);
    let look = roxmltree::ParsingOptions { allow_dtd: false, nodes_limit: 5_000_000, ..Default::default() };
    let xml = roxmltree::Document::parse_with_options(raw.trim_start_matches('\u{feff}'), look).ok()?;
    let mut out = String::new();
    for n in xml.descendants().filter(roxmltree::Node::is_element) {
        match n.tag_name().name() {
            "p" if n.ancestors().any(|a| a.tag_name().name() == "tc") => if !out.ends_with(['\n', '\t']) { out.push(' ') },
            "p" | "tr" | "br" | "cr" => if !out.is_empty() && !out.ends_with('\n') { out.push('\n') },
            "tc" => if !out.ends_with(['\n', '\t']) { out.push('\t') },
            // The tab stops of a paragraph have the same name as the tab itself.
            "tab" if n.parent().is_some_and(|p| p.tag_name().name() == "r") => out.push('\t'),
            "t" => out += n.text().unwrap_or_default(),
            _ => {}
        }
    }
    Some(out)
}

// ---------- PDF ----------
struct Letter {
    x: String,
    from: f64,
    to: f64,
    y: f64,
    size: f64,
}

#[derive(Default)]
struct Page {
    top: f64,
    letters: Vec<Letter>,
}

impl OutputDev for Page {
    fn begin_page(&mut self, _: u32, b: &MediaBox, _: Option<(f64, f64, f64, f64)>) -> Result<(), OutputError> {
        self.top = b.ury - b.lly;
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn output_character(&mut self, at: &Transform, width: f64, _: f64, size: f64, x: &str) -> Result<(), OutputError> {
        self.letters.push(Letter { x: x.into(), from: at.m31, to: at.m31 + width * (at.m11 * size).abs(), y: self.top - at.m32, size: (at.m22 * size).abs().max(1.0) });
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
}

impl Page {
    /// Letters come as they were drawn. Those at one height are a line; a wide gap in it is a tab.
    fn text(self) -> String {
        let mut lines: Vec<Vec<Letter>> = vec![];
        for l in self.letters {
            match lines.last_mut() {
                Some(line) if (line[0].y - l.y).abs() < line[0].size.max(l.size) * 0.5 => line.push(l),
                _ => lines.push(vec![l]),
            }
        }
        let mut out = String::new();
        for mut line in lines {
            line.sort_by(|a, b| a.from.total_cmp(&b.from));
            let mut end: Option<f64> = None;
            for l in &line {
                let gap = end.map_or(0.0, |e| l.from - e);
                if gap > l.size * 2.0 {
                    out.push('\t');
                } else if gap > l.size * 0.15 && !out.ends_with([' ', '\t']) {
                    out.push(' ');
                }
                out += &l.x;
                end = Some(l.to);
            }
            out.push('\n');
        }
        out
    }
}

/// The reader takes `first last width` of a font's widths for something else and puts letters on top of each other.
/// `first [width …]` says the same and is read right.
fn mend_fonts(doc: &mut Document) {
    let list = |o: &Object| -> Option<Vec<Object>> { doc.dereference(o).ok()?.1.as_array().ok().cloned() };
    let spelled = |d: &Dictionary| -> Option<Vec<Object>> {
        let w = list(d.get(b"W").ok()?)?;
        let (mut out, mut i) = (vec![], 0);
        while i + 1 < w.len() {
            if let Some(widths) = list(&w[i + 1]) {
                out.extend([w[i].clone(), Object::Array(widths)]);
                i += 2;
            } else if let (Object::Integer(a), Object::Integer(b), Some(width)) = (&w[i], &w[i + 1], w.get(i + 2)) {
                let n = b.saturating_sub(*a).saturating_add(1).clamp(0, 65_536) as usize;
                out.extend([Object::Integer(*a), Object::Array(vec![width.clone(); n])]);
                i += 3;
            } else {
                break;
            }
        }
        Some(out)
    };
    let fixed: Vec<_> = doc.objects.iter().filter_map(|(id, o)| Some((*id, spelled(o.as_dict().ok()?)?))).collect();
    for (id, w) in fixed {
        if let Some(d) = doc.objects.get_mut(&id).and_then(|o| o.as_dict_mut().ok()) {
            d.set("W", w);
        }
    }
    // A font that is not in the file may leave its descriptor out, and the reader gives up without one.
    for d in doc.objects.values_mut().filter_map(|o| o.as_dict_mut().ok()) {
        let inner = d.get(b"Subtype").and_then(Object::as_name).is_ok_and(|n| n.starts_with(b"CIDFontType"));
        if inner && !d.has(b"FontDescriptor") {
            d.set("FontDescriptor", Dictionary::new());
        }
    }
}

/// Some files break the reader or keep it busy for ever, so it works on a thread of its own.
fn pdf(bytes: Vec<u8>) -> Out<(String, bool)> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let work = || {
            let mut doc = Document::load_mem(&bytes).ok()?;
            if doc.is_encrypted() && doc.decrypt("").is_err() {
                return None;
            }
            mend_fonts(&mut doc);
            let pages: Vec<u32> = doc.get_pages().into_keys().collect();
            let mut out = String::new();
            for n in pages.iter().take(PAGES) {
                let mut page = Page::default();
                let _ = catch_unwind(AssertUnwindSafe(|| output_doc_page(&doc, &mut page, *n)));
                out += &page.text();
                out.push('\n');
            }
            Some((out, pages.len() > PAGES))
        };
        let _ = tx.send(catch_unwind(AssertUnwindSafe(work)).ok().flatten());
    });
    rx.recv_timeout(WAIT).ok().flatten().ok_or_else(|| user("error.file_kind"))
}
